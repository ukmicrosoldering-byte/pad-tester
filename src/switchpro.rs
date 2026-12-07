//! Nintendo Switch Pro Controller over HID (USB and Bluetooth).
//! Clean-room implementation from the public community reverse-engineering notes (dekuNukem
//! "Nintendo_Switch_Reverse_Engineering", Linux hid-nintendo). Items marked GUESS should be confirmed on hardware.
//!
//! - Input: standard full report 0x30 (buttons, 12-bit sticks, battery, 3 IMU frames).
//! - Output: 0x01 (rumble + subcommand), 0x10 (rumble only). Replies to subcommands arrive as report 0x21.
//! - USB needs a handshake (0x80 0x02 / 0x03 / 0x02 / 0x04) before it sends input reports.
//! - SPI flash (read only here): serial 0x6000, IMU factory calibration 0x6020, stick factory calibration
//!   0x603D / 0x6046, user stick calibration 0x8010 / 0x801B, colours 0x6050.

use crate::dualsense::{Btn, Controller, DeviceInfo, FeatureReq, InputState, PadKind};
use hidapi::{BusType, HidApi, HidDevice};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const VID_NINTENDO: u16 = 0x057e;
pub const PID_PRO: u16 = 0x2009;

pub fn find(api: &HidApi) -> Vec<hidapi::DeviceInfo> {
    let mut v: Vec<hidapi::DeviceInfo> = api.device_list().filter(|d| d.vendor_id() == VID_NINTENDO && d.product_id() == PID_PRO).cloned().collect();
    v.dedup_by(|a, b| a.path() == b.path());
    v
}

/// Stick calibration: centre and reach in each direction (raw 12-bit units).
#[derive(Clone, Copy, Debug)]
pub struct StickCal { pub cx: u16, pub cy: u16, pub x_min: u16, pub x_max: u16, pub y_min: u16, pub y_max: u16 }
impl Default for StickCal { fn default() -> Self { StickCal { cx: 2048, cy: 2048, x_min: 1400, x_max: 1400, y_min: 1400, y_max: 1400 } } }

fn u12_pair(d: &[u8]) -> (u16, u16) { (((d[1] as u16 & 0x0f) << 8) | d[0] as u16, ((d[2] as u16) << 4) | (d[1] as u16 >> 4)) }

/// Left: max-above, centre, min-below. Right: centre, min-below, max-above.
pub fn decode_stick_cal(d: &[u8], left: bool) -> Option<StickCal> {
    if d.len() < 9 || d.iter().take(9).all(|b| *b == 0xff) { return None; }
    let (a, b, c) = (u12_pair(&d[0..3]), u12_pair(&d[3..6]), u12_pair(&d[6..9]));
    let (max, ctr, min) = if left { (a, b, c) } else { (c, a, b) };
    let cal = StickCal { cx: ctr.0, cy: ctr.1, x_min: min.0, x_max: max.0, y_min: min.1, y_max: max.1 };
    // sanity: implausible values mean an erased or corrupt block
    if cal.cx < 1000 || cal.cx > 3100 || cal.x_min < 300 || cal.x_max < 300 { return None; }
    Some(cal)
}

/// Map a raw 12-bit axis to 0..255 with 128 at the calibrated centre.
pub fn axis(v: u16, c: u16, below: u16, above: u16) -> u8 {
    let f = if v >= c { (v - c) as f32 / above.max(1) as f32 } else { -((c - v) as f32 / below.max(1) as f32) };
    (127.5 + f.clamp(-1.0, 1.0) * 127.5).round().clamp(0.0, 255.0) as u8
}

/// HD rumble: one actuator, 4 bytes. Amplitude 0..1 on both bands (160 Hz low, 320 Hz high).
pub fn rumble_bytes(amp: f32) -> [u8; 4] {
    if amp <= 0.01 { return [0x00, 0x01, 0x40, 0x40]; }
    let a = amp.clamp(0.0, 1.0);
    let enc_amp: u32 = if a > 0.23 { ((a * 8.7).log2() * 32.0).round() as u32 } else if a > 0.12 { ((a * 17.0).log2() * 16.0).round() as u32 } else { 1 };
    let ef = |f: f32| (f / 10.0).log2() * 32.0;
    let hf = (((ef(320.0).round() as i32) - 0x60) * 4) as u16;
    let lf = ((ef(160.0).round() as i32) - 0x40) as u8;
    let hf_amp = (enc_amp * 2).min(0xfe) as u8;
    let lf_amp = (enc_amp / 2 + 64) as u16;
    [(hf & 0xff) as u8, hf_amp.wrapping_add(((hf >> 8) & 0xff) as u8), lf.wrapping_add(((lf_amp >> 8) & 0xff) as u8), (lf_amp & 0xff) as u8]
}

/// Parse a full input report 0x30 (also the header of 0x21 replies).
pub fn parse(r: &[u8], s: &mut InputState, cal: &[StickCal; 2], imu: Option<&[f32; 9]>) -> bool {
    if r.len() < 13 || (r[0] != 0x30 && r[0] != 0x21) { return false; }
    let (b_r, b_s, b_l) = (r[3], r[4], r[5]);
    let bit = |v: u8, m: u8| v & m != 0;
    s.buttons = [false; 23];
    let set = [
        (Btn::Square, bit(b_r, 0x01)), (Btn::Triangle, bit(b_r, 0x02)), (Btn::Cross, bit(b_r, 0x04)), (Btn::Circle, bit(b_r, 0x08)),
        (Btn::R1, bit(b_r, 0x40)), (Btn::R2, bit(b_r, 0x80)),
        (Btn::Create, bit(b_s, 0x01)), (Btn::Options, bit(b_s, 0x02)), (Btn::R3, bit(b_s, 0x04)), (Btn::L3, bit(b_s, 0x08)),
        (Btn::Ps, bit(b_s, 0x10)), (Btn::Mute, bit(b_s, 0x20)),
        (Btn::Down, bit(b_l, 0x01)), (Btn::Up, bit(b_l, 0x02)), (Btn::Right, bit(b_l, 0x04)), (Btn::Left, bit(b_l, 0x08)),
        (Btn::L1, bit(b_l, 0x40)), (Btn::L2, bit(b_l, 0x80)),
    ];
    for (b, on) in set { if on { s.buttons[b.idx()] = true; } }
    for i in 0..23 { s.latched[i] |= s.buttons[i]; }
    // ZL / ZR are digital: show them as full travel
    s.l2 = if s.buttons[Btn::L2.idx()] { 255 } else { 0 };
    s.r2 = if s.buttons[Btn::R2.idx()] { 255 } else { 0 };
    let (lx, ly) = u12_pair(&r[6..9]);
    let (rx, ry) = u12_pair(&r[9..12]);
    let (l, rr) = (cal[0], cal[1]);
    s.lx = axis(lx, l.cx, l.x_min, l.x_max); s.ly = 255 - axis(ly, l.cy, l.y_min, l.y_max);
    s.rx = axis(rx, rr.cx, rr.x_min, rr.x_max); s.ry = 255 - axis(ry, rr.cy, rr.y_min, rr.y_max);
    // battery: high nibble of byte 2 = level 0..8 (even), bit 4 = charging
    let bat = r[2] >> 4;
    s.charging = bat & 1 == 1;
    let lvl = (bat & 0x0e) >> 1;
    s.battery_level = [0u8, 25, 50, 75, 100][lvl.min(4) as usize];
    let usb_power = r[2] & 0x01 != 0;
    s.battery_status = match (s.charging, usb_power, lvl) {
        (true, _, 4) => "Full", (true, _, _) => "Charging", (false, true, 4) => "Full · USB powered", (false, true, _) => "USB powered",
        (false, false, 0) => "Empty", (false, false, 1) => "Low", _ => "On battery",
    };
    s.battery_valid = true;
    s.seq = r[1];
    if r[0] == 0x30 && r.len() >= 49 {
        if let Some(k) = imu {
            // newest of the three IMU frames; axes turned into the DualSense convention the 3D view uses (GUESS on signs)
            let f = 13 + 24;
            let g = |o: usize| i16::from_le_bytes([r[f + o], r[f + o + 1]]);
            let (ax, ay, az) = (g(0), g(2), g(4));
            let (gx, gy, gz) = (g(6), g(8), g(10));
            s.accel_raw = [ax, ay, az];
            s.gyro_raw = [gx, gy, gz];
            let acc = |v: i16, i: usize| v as f32 * k[i];
            let gyr = |v: i16, i: usize| (v as f32 - k[3 + i]) * k[6 + i];
            s.accel = [-acc(ay, 1), acc(az, 2), -acc(ax, 0)];
            s.gyro = [-gyr(gy, 1), gyr(gz, 2), -gyr(gx, 0)];
        }
        s.full_reports = true;
    }
    s.raw.clear();
    s.raw.extend_from_slice(&r[..r.len().min(64)]);
    true
}


struct Dev { dev: HidDevice, usb: bool, counter: u8 }

impl Dev {
    fn write(&mut self, data: &[u8]) -> bool {
        let mut buf = data.to_vec();
        if self.usb { buf.resize(64, 0); } else if buf.len() < 49 { buf.resize(49, 0); }
        self.dev.write(&buf).is_ok()
    }
    fn send_subcmd(&mut self, id: u8, args: &[u8], rumble: [u8; 8]) -> bool {
        let mut b = vec![0x01, self.counter & 0x0f];
        self.counter = self.counter.wrapping_add(1);
        b.extend_from_slice(&rumble);
        b.push(id);
        b.extend_from_slice(args);
        self.write(&b)
    }
    fn subcmd(&mut self, id: u8, args: &[u8], rumble: [u8; 8]) -> Option<Vec<u8>> {
        if !self.send_subcmd(id, args, rumble) { return None; }
        let t0 = Instant::now();
        let mut buf = [0u8; 64];
        while t0.elapsed() < Duration::from_millis(300) {
            match self.dev.read_timeout(&mut buf, 20) {
                Ok(n) if n > 15 && buf[0] == 0x21 && buf[14] == id => return Some(buf[..n].to_vec()),
                _ => {}
            }
        }
        None
    }
    fn spi(&mut self, addr: u32, len: u8) -> Option<Vec<u8>> {
        let mut a = addr.to_le_bytes().to_vec();
        a.push(len);
        let r = self.subcmd(0x10, &a, NEUTRAL)?;
        if r.len() < 20 + len as usize { return None; }
        Some(r[20..20 + len as usize].to_vec())
    }
}

const NEUTRAL: [u8; 8] = [0x00, 0x01, 0x40, 0x40, 0x00, 0x01, 0x40, 0x40];

pub fn open(api: &HidApi, di: &hidapi::DeviceInfo) -> Result<Controller, String> {
    let dev = di.open_device(api).map_err(|e| format!("Could not open the Switch Pro Controller: {e}"))?;
    let usb = !matches!(di.bus_type(), BusType::Bluetooth);
    let mut d = Dev { dev, usb, counter: 0 };
    if usb {
        // USB: handshake, then keep the controller talking USB HID (no Bluetooth timeout)
        let mut buf = [0u8; 64];
        for cmd in [[0x80u8, 0x02], [0x80, 0x03], [0x80, 0x02], [0x80, 0x04]] {
            d.write(&cmd);
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_millis(120) { if let Ok(n) = d.dev.read_timeout(&mut buf, 20) { if n > 1 && buf[0] == 0x81 { break; } } }
        }
    }
    let mut info = DeviceInfo { name: "Switch Pro Controller".into(), kind: PadKind::SwitchPro, bluetooth: !usb, path: di.path().to_string_lossy().into_owned(), ..Default::default() };
    if let Some(r) = d.subcmd(0x02, &[], NEUTRAL) {
        if r.len() >= 25 {
            info.firmware = Some(format!("{}.{:02}", r[15], r[16]));
            info.mac = Some(r[19..25].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":"));
            if r[17] != 3 { info.hardware = Some(format!("Not a genuine Pro Controller? It reports device type {} (a Nintendo Pro Controller reports 3)", r[17])); }
        }
    }
    if let Some(sn) = d.spi(0x6000, 16) {
        let s: String = sn.iter().filter(|b| b.is_ascii_graphic()).map(|b| *b as char).collect();
        if !s.is_empty() { info.serial = Some(s); }
    }
    if let Some(c) = d.spi(0x6050, 6) {
        info.hardware = Some(format!("{}body #{:02X}{:02X}{:02X}, buttons #{:02X}{:02X}{:02X}", info.hardware.clone().map(|h| h + " · ").unwrap_or_default(), c[0], c[1], c[2], c[3], c[4], c[5]));
    }
    // stick calibration: user calibration (set on a Switch) wins over the factory one
    let mut cal = [StickCal::default(); 2];
    let mut cal_src = "default";
    if let Some(f) = d.spi(0x603d, 18) {
        if let Some(c) = decode_stick_cal(&f[0..9], true) { cal[0] = c; cal_src = "factory"; }
        if let Some(c) = decode_stick_cal(&f[9..18], false) { cal[1] = c; }
    }
    if let Some(u) = d.spi(0x8010, 22) {
        if u[0] == 0xb2 && u[1] == 0xa1 { if let Some(c) = decode_stick_cal(&u[2..11], true) { cal[0] = c; cal_src = "user (set on a Switch)"; } }
        if u[11] == 0xb2 && u[12] == 0xa1 { if let Some(c) = decode_stick_cal(&u[13..22], false) { cal[1] = c; cal_src = "user (set on a Switch)"; } }
    }
    // [accel scale x3, gyro origin x3, gyro scale x3]; defaults are the typical +-8 g / +-2000 dps values
    let mut imu = [4.0 / 16384.0f32, 4.0 / 16384.0, 4.0 / 16384.0, 0.0, 0.0, 0.0, 936.0 / 13371.0, 936.0 / 13371.0, 936.0 / 13371.0];
    if let Some(c) = d.spi(0x6020, 24) {
        let w = |i: usize| i16::from_le_bytes([c[i * 2], c[i * 2 + 1]]) as f32;
        for i in 0..3 {
            let (ao, ak) = (w(i), w(3 + i));
            if (ak - ao).abs() > 1000.0 { imu[i] = 4.0 / (ak - ao); }
            let (go, gk) = (w(6 + i), w(9 + i));
            if (gk - go).abs() > 1000.0 { imu[3 + i] = go; imu[6 + i] = 936.0 / (gk - go); }
        }
        info.calibrated = true;
    }
    // user IMU calibration (set on a Switch), marker B2 A1 then the same 24-byte layout
    if let Some(u) = d.spi(0x8026, 26) {
        if u[0] == 0xb2 && u[1] == 0xa1 {
            let w = |i: usize| i16::from_le_bytes([u[2 + i * 2], u[3 + i * 2]]) as f32;
            for i in 0..3 {
                let (ao, ak) = (w(i), w(3 + i));
                if (ak - ao).abs() > 1000.0 { imu[i] = 4.0 / (ak - ao); }
                let (go, gk) = (w(6 + i), w(9 + i));
                if (gk - go).abs() > 1000.0 { imu[3 + i] = go; imu[6 + i] = 936.0 / (gk - go); }
            }
        }
    }
    info.update_version = None;
    info.build_date = Some(format!("stick calibration: {cal_src}"));
    // full reports, IMU and vibration on, player 1 light
    d.subcmd(0x03, &[0x30], NEUTRAL);
    d.subcmd(0x40, &[0x01], NEUTRAL);
    d.subcmd(0x48, &[0x01], NEUTRAL);
    d.subcmd(0x30, &[0x01], NEUTRAL);
    let input = Arc::new(Mutex::new(InputState { connected: true, kind: PadKind::SwitchPro, ..Default::default() }));
    let (tx, rx) = channel::<Vec<u8>>();
    let (ftx, frx) = channel::<FeatureReq>();
    let stop = Arc::new(AtomicBool::new(false));
    let thread = {
        let (input, stop) = (input.clone(), stop.clone());
        std::thread::Builder::new().name("switchpro-io".into()).spawn(move || io_thread(d, input, rx, frx, stop, cal, imu)).map_err(|e| e.to_string())?
    };
    Ok(Controller::from_parts(info, input, tx, ftx, stop, thread))
}

fn io_thread(mut d: Dev, input: Arc<Mutex<InputState>>, rx: Receiver<Vec<u8>>, frx: Receiver<FeatureReq>, stop: Arc<AtomicBool>, cal: [StickCal; 2], imu: [f32; 9]) {
    let mut buf = [0u8; 64];
    let mut rumble = [0u8; 2];
    let mut last_rumble = Instant::now();
    let t0 = Instant::now();
    let (mut rate_n, mut rate_t) = (0u32, Instant::now());
    let mut fails = 0u32;
    // latest player-light and Home-light request (older ones are superseded)
    let (mut want_player, mut want_home): (Option<u8>, Option<u8>) = (None, None);
    while !stop.load(Ordering::Relaxed) {
        while let Ok(m) = rx.try_recv() {
            match m.first() {
                Some(0xA0) if m.len() >= 3 => { rumble = [m[1], m[2]]; last_rumble = Instant::now() - Duration::from_secs(1); }
                Some(0xA1) if m.len() >= 2 => want_player = Some(m[1] & 0x0f),
                Some(0xA2) if m.len() >= 2 => want_home = Some(m[1] & 0x0f),
                _ => {}
            }
        }
        while let Ok(req) = frx.try_recv() { let _ = req.reply.send(Err("The Switch Pro Controller has no PlayStation-style feature reports".into())); }
        let rb = { let l = rumble_bytes(rumble[0] as f32 / 255.0); let r = rumble_bytes(rumble[1] as f32 / 255.0); [l[0], l[1], l[2], l[3], r[0], r[1], r[2], r[3]] };
        // lights are sent without waiting for the controller's reply, so input keeps flowing (a chase pattern
        // sends one every third of a second); the reply arrives as a 0x21 report and is parsed like an input report
        if let Some(mask) = want_player.take() { d.send_subcmd(0x30, &[mask], rb); }
        else if let Some(b) = want_home.take() {
            // Home ring light: one steady cycle at the given brightness (layout from hid-nintendo; GUESS)
            d.send_subcmd(0x38, &[0x01, b << 4, b | (b << 4), 0x11, 0x11], rb);
        }
        // rumble fades on its own after a moment, so keep refreshing it while it runs
        if last_rumble.elapsed() > Duration::from_millis(50) && (rumble != [0, 0] || last_rumble.elapsed() < Duration::from_millis(1200)) {
            let mut b = vec![0x10, d.counter & 0x0f];
            d.counter = d.counter.wrapping_add(1);
            b.extend_from_slice(&rb);
            d.write(&b);
            if rumble != [0, 0] { last_rumble = Instant::now(); } else { last_rumble = Instant::now() - Duration::from_secs(5); }
        }
        match d.dev.read_timeout(&mut buf, 8) {
            Ok(n) if n > 12 => {
                fails = 0;
                if let Ok(mut s) = input.lock() {
                    if parse(&buf[..n], &mut s, &cal, Some(&imu)) {
                        s.sensor_ts = (t0.elapsed().as_micros() as u64 * 3) as u32;
                        let (g, a, ts) = (s.gyro, s.accel, s.sensor_ts);
                        s.orientation.update(g, a, ts);
                        s.report_count += 1;
                        rate_n += 1;
                        let el = rate_t.elapsed();
                        if el >= Duration::from_secs(1) { s.report_rate = (rate_n as f32 / el.as_secs_f32()).round() as u32; rate_n = 0; rate_t = Instant::now(); }
                    }
                }
            }
            Ok(_) => {}
            Err(_) => { fails += 1; if fails > 20 { break; } }
        }
    }
    let _ = d.write(&{ let mut b = vec![0x10, 0]; b.extend_from_slice(&NEUTRAL); b });
    if let Ok(mut s) = input.lock() { s.connected = false; }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rumble_neutral_and_full() {
        assert_eq!(rumble_bytes(0.0), [0x00, 0x01, 0x40, 0x40]);
        let b = rumble_bytes(1.0);
        assert_ne!(b, [0x00, 0x01, 0x40, 0x40]);
    }
    #[test]
    fn stick_axis_centre() {
        assert_eq!(axis(2048, 2048, 1400, 1400), 128);
        assert_eq!(axis(2048 + 1400, 2048, 1400, 1400), 255);
        assert_eq!(axis(2048 - 1400, 2048, 1400, 1400), 0);
    }
    #[test]
    fn parse_buttons() {
        let mut r = vec![0u8; 49];
        r[0] = 0x30; r[2] = 0x91; r[3] = 0x08; r[4] = 0x10; r[5] = 0x80;
        r[6] = 0x00; r[7] = 0x08; r[8] = 0x80; r[9] = 0x00; r[10] = 0x08; r[11] = 0x80;
        let mut s = InputState::default();
        assert!(parse(&r, &mut s, &[StickCal::default(); 2], None));
        assert!(s.buttons[Btn::Circle.idx()] && s.buttons[Btn::Ps.idx()] && s.buttons[Btn::L2.idx()]);
        assert_eq!(s.l2, 255);
        assert!(s.charging);
    }
}
