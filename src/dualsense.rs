//! DualSense / DualSense Edge / DualShock 4 driver over HID (USB and Bluetooth).
//! Clean-room implementation from the publicly documented protocol
//! (Linux hid-playstation driver and community notes). No Sony code is used.
//! Items marked GUESS are best effort and should be confirmed on hardware.

use crate::orientation::Orientation;
use hidapi::{BusType, HidApi, HidDevice};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const VID_SONY: u16 = 0x054c;
pub const PID_DUALSENSE: u16 = 0x0ce6;
pub const PID_EDGE: u16 = 0x0df2;
pub const PID_DS4_V1: u16 = 0x05c4;
pub const PID_DS4_V2: u16 = 0x09cc;
pub const PID_DS4_DONGLE: u16 = 0x0ba0;

/// Which controller family the tester is working with.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum PadKind { #[default] DualSense, DualShock4, XboxSeries, XboxOne, XboxElite, SwitchPro }

impl PadKind {
    pub fn name(self) -> &'static str {
        match self {
            PadKind::DualSense => "DualSense", PadKind::DualShock4 => "DualShock 4",
            PadKind::XboxSeries => "Xbox Series X|S controller", PadKind::XboxOne => "Xbox One controller", PadKind::XboxElite => "Xbox Elite controller",
            PadKind::SwitchPro => "Switch Pro Controller",
        }
    }
    pub fn console(self) -> &'static str { match self { PadKind::DualSense => "PS5", PadKind::DualShock4 => "PS4", PadKind::SwitchPro => "Switch", _ => "Xbox" } }
    /// touchpad height in sensor units (both are 1920 wide)
    pub fn touch_h(self) -> f32 { match self { PadKind::DualShock4 => 942.0, _ => 1080.0 } }
    pub fn pids(self) -> &'static [u16] { match self { PadKind::DualSense => &[PID_DUALSENSE, PID_EDGE], PadKind::DualShock4 => &[PID_DS4_V1, PID_DS4_V2, PID_DS4_DONGLE], _ => &[] } }
    pub fn ds4(self) -> bool { self == PadKind::DualShock4 }
    pub fn dualsense(self) -> bool { self == PadKind::DualSense }
    pub fn xbox(self) -> bool { matches!(self, PadKind::XboxSeries | PadKind::XboxOne | PadKind::XboxElite) }
    pub fn elite(self) -> bool { self == PadKind::XboxElite }
    pub fn switch(self) -> bool { self == PadKind::SwitchPro }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Btn {
    Cross, Circle, Square, Triangle,
    Up, Down, Left, Right,
    L1, R1, L2, R2, L3, R3,
    Create, Options, Ps, Touchpad, Mute,
    FnL, FnR, BackL, BackR,
}

impl Btn {
    pub const ALL: [Btn; 23] = [
        Btn::Cross, Btn::Circle, Btn::Square, Btn::Triangle,
        Btn::Up, Btn::Down, Btn::Left, Btn::Right,
        Btn::L1, Btn::R1, Btn::L2, Btn::R2, Btn::L3, Btn::R3,
        Btn::Create, Btn::Options, Btn::Ps, Btn::Touchpad, Btn::Mute,
        Btn::FnL, Btn::FnR, Btn::BackL, Btn::BackR,
    ];
    pub fn idx(self) -> usize { self as usize }
    pub fn label(self) -> &'static str {
        match self {
            Btn::Cross => "Cross", Btn::Circle => "Circle", Btn::Square => "Square", Btn::Triangle => "Triangle",
            Btn::Up => "D-pad Up", Btn::Down => "D-pad Down", Btn::Left => "D-pad Left", Btn::Right => "D-pad Right",
            Btn::L1 => "L1", Btn::R1 => "R1", Btn::L2 => "L2 (digital)", Btn::R2 => "R2 (digital)",
            Btn::L3 => "L3 (stick click)", Btn::R3 => "R3 (stick click)",
            Btn::Create => "Create", Btn::Options => "Options", Btn::Ps => "PS button",
            Btn::Touchpad => "Touchpad click", Btn::Mute => "Mute button",
            Btn::FnL => "Fn left (Edge)", Btn::FnR => "Fn right (Edge)",
            Btn::BackL => "Back paddle left (Edge)", Btn::BackR => "Back paddle right (Edge)",
        }
    }
    pub fn edge_only(self) -> bool { matches!(self, Btn::FnL | Btn::FnR | Btn::BackL | Btn::BackR) }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Touch { pub active: bool, pub id: u8, pub x: u16, pub y: u16 }

pub const TOUCH_W: f32 = 1920.0;
pub const TOUCH_H: f32 = 1080.0;

#[derive(Clone)]
pub struct InputState {
    pub connected: bool,
    pub lx: u8, pub ly: u8, pub rx: u8, pub ry: u8, pub l2: u8, pub r2: u8,
    pub buttons: [bool; 23],
    pub gyro_raw: [i16; 3], pub accel_raw: [i16; 3],
    pub gyro: [f32; 3],  // deg/s (pitch, yaw, roll)
    pub accel: [f32; 3], // g
    pub sensor_ts: u32,
    pub touches: [Touch; 2],
    pub battery_level: u8,
    pub battery_status: &'static str,
    pub battery_valid: bool,
    pub charging: bool,
    pub headphones: bool,
    pub headset_mic: bool,
    pub trig_state_l: u8, pub trig_state_r: u8,
    pub seq: u8,
    pub report_rate: u32,
    pub report_count: u64,
    pub raw: Vec<u8>,
    /// buttons seen pressed since the UI last collected them (catches taps shorter than one frame)
    pub latched: [bool; 23],
    /// Bluetooth input reports dropped for a bad CRC
    pub crc_errors: u32,
    pub orientation: Orientation,
    pub full_reports: bool,
    pub kind: PadKind,
    /// DualShock 4: last 16-bit sensor timestamp, to extend it into the 32-bit DualSense-style clock
    pub ts16: Option<u16>,
    /// Xbox: Windows.Gaming.Input is attached (paddles, trigger motors, battery %)
    pub ext_api: bool,
    /// Xbox: what Windows did with the last trigger-motor command (shown on the Haptics page)
    pub vib_note: String,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            connected: false, lx: 128, ly: 128, rx: 128, ry: 128, l2: 0, r2: 0,
            buttons: [false; 23], gyro_raw: [0; 3], accel_raw: [0; 3], gyro: [0.0; 3], accel: [0.0; 3],
            sensor_ts: 0, touches: [Touch::default(); 2], battery_level: 0, battery_status: "Unknown", battery_valid: false, latched: [false; 23], crc_errors: 0,
            charging: false, headphones: false, headset_mic: false, trig_state_l: 0, trig_state_r: 0,
            seq: 0, report_rate: 0, report_count: 0, raw: Vec::new(), orientation: Orientation::new(),
            full_reports: false, kind: PadKind::DualSense, ts16: None, ext_api: false, vib_note: String::new(),
        }
    }
}

impl InputState {
    pub fn btn(&self, b: Btn) -> bool { self.buttons[b.idx()] }
    pub fn stick(&self, left: bool) -> (f32, f32) {
        let n = |v: u8| (v as f32 - 127.5) / 127.5;
        if left { (n(self.lx), n(self.ly)) } else { (n(self.rx), n(self.ry)) }
    }
}

/// Adaptive trigger effects (11 bytes each). Legacy, widely documented modes. GUESS on exact force scaling.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TriggerEffect {
    Off,
    Resistance { start: u8, force: u8 },
    Section { start: u8, end: u8, force: u8 },
    Vibration { freq: u8, strength: u8, start: u8 },
    HardStop { start: u8 },
}

fn zone(v: u8) -> u8 { ((v as u32 * 10) / 256) as u8 }
fn strength(v: u8) -> u8 { (1 + (v as u32 * 8) / 256).clamp(1, 8) as u8 }
/// "Feedback"-style zone encoding shared by effect 0x21 and 0x26: one active bit and a 3-bit strength per zone (0-9).
fn zones(b: &mut [u8; 11], from: u8, st: u8) {
    let (mut active, mut forces) = (0u16, 0u32);
    for i in from.min(9)..10 { active |= 1 << i; forces |= ((st - 1) as u32 & 7) << (3 * i as u32); }
    b[1..3].copy_from_slice(&active.to_le_bytes());
    b[3..7].copy_from_slice(&forces.to_le_bytes());
}

impl TriggerEffect {
    /// Encode with the current DualSense effect formats (0x05 off, 0x21 feedback, 0x25 weapon, 0x26 vibration).
    pub fn bytes(&self) -> [u8; 11] {
        let mut b = [0u8; 11];
        match *self {
            TriggerEffect::Off => b[0] = 0x05,
            TriggerEffect::Resistance { start, force } => { b[0] = 0x21; zones(&mut b, zone(start), strength(force)); }
            TriggerEffect::HardStop { start } => { b[0] = 0x21; zones(&mut b, zone(start), 8); }
            TriggerEffect::Section { start, end, force } => {
                let s0 = zone(start).clamp(2, 7);
                let e0 = zone(end).clamp(s0 + 1, 8);
                let z: u16 = (1 << s0) | (1 << e0);
                b[0] = 0x25; b[1..3].copy_from_slice(&z.to_le_bytes()); b[3] = strength(force) - 1;
            }
            TriggerEffect::Vibration { freq, strength: st, start } => { b[0] = 0x26; zones(&mut b, zone(start), strength(st)); b[9] = freq; }
        }
        b
    }
    pub fn name(&self) -> &'static str {
        match self {
            TriggerEffect::Off => "Off",
            TriggerEffect::Resistance { .. } => "Continuous resistance",
            TriggerEffect::Section { .. } => "Section (click wall)",
            TriggerEffect::Vibration { .. } => "Vibration",
            TriggerEffect::HardStop { .. } => "Hard stop",
        }
    }
}

#[derive(Clone, Debug)]
pub struct OutState {
    pub motor_left: u8, pub motor_right: u8,
    pub lightbar: [u8; 3],
    pub player_leds: u8, pub led_brightness: u8,
    pub mute_led: u8, // 0 off, 1 on, 2 pulse
    pub trig_l: TriggerEffect, pub trig_r: TriggerEffect,
    pub headphone_volume: u8, pub speaker_volume: u8, pub mic_volume: u8,
    pub mic_select: u8,  // 0 auto, 1 internal mics, 2 headset jack mic
    pub output_path: u8, // 0 headphones L/R, 1 headphone L only, 2 headphone L + speaker (GUESS), 3 speaker only (GUESS)
    pub preamp_gain: u8,
    /// Xbox impulse-trigger motors (left, right), 0-255
    pub imp_l: u8, pub imp_r: u8,
    /// Switch Pro: Home button ring light brightness 0-15
    pub home_led: u8,
    pub power_save: u8,  // bit4 mic mute, bit5 speaker mute (GUESS), bit6 headphone mute (GUESS), bit7 haptics mute (GUESS)
}

impl Default for OutState {
    fn default() -> Self {
        Self {
            motor_left: 0, motor_right: 0, lightbar: [0, 60, 255], player_leds: 0b00100, led_brightness: 0,
            mute_led: 0, trig_l: TriggerEffect::Off, trig_r: TriggerEffect::Off,
            headphone_volume: 0x7c, speaker_volume: 0x64, mic_volume: 0x40, mic_select: 0, output_path: 0,
            preamp_gain: 2, imp_l: 0, imp_r: 0, home_led: 0, power_save: 0,
        }
    }
}

pub mod dirty {
    pub const RUMBLE: u32 = 1;
    pub const TRIG_L: u32 = 2;
    pub const TRIG_R: u32 = 4;
    pub const AUDIO: u32 = 8;
    pub const MUTE_LED: u32 = 16;
    pub const LIGHTBAR: u32 = 32;
    pub const PLAYER: u32 = 64;
    pub const LIGHTBAR_SETUP: u32 = 128;
    pub const ALL: u32 = 0xff;
    pub const IMPULSE: u32 = 0x100;
    pub const HOME: u32 = 0x200;
}

#[derive(Clone, Default, Debug)]
pub struct DeviceInfo {
    pub name: String,
    pub kind: PadKind,
    pub edge: bool,
    pub bluetooth: bool,
    pub mac: Option<String>,
    pub firmware: Option<String>,
    pub hardware: Option<String>,
    pub update_version: Option<u16>,
    pub build_date: Option<String>,
    pub serial: Option<String>,
    pub path: String,
    pub calibrated: bool,
    /// Xbox: the Share button could be found in the raw controller reading
    pub share: bool,
    /// Xbox: read through Windows.Gaming.Input (paddles, impulse triggers, battery) rather than XInput only
    pub wgi: bool,
}

#[derive(Clone, Copy, Debug)]
struct Calib { gyro: [(f32, f32); 3], accel: [(f32, f32); 3] }

pub struct FeatureReq { pub set: Option<Vec<u8>>, pub get: Option<u8>, pub reply: Sender<Result<Vec<u8>, String>> }

pub struct Controller {
    pub info: DeviceInfo,
    pub input: Arc<Mutex<InputState>>,
    pub out: OutState,
    dirty: u32,
    bt_seq: u8,
    vibration_v2: bool,
    tx: Sender<Vec<u8>>,
    ftx: Sender<FeatureReq>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn le16s(b: &[u8], o: usize) -> i16 { i16::from_le_bytes([b[o], b[o + 1]]) }

fn crc32(data: &[u8]) -> u32 {
    let mut c: u32 = 0xffff_ffff;
    for &byte in data {
        c ^= byte as u32;
        for _ in 0..8 { c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }; }
    }
    !c
}

pub fn find_controllers(api: &HidApi, kind: PadKind) -> Vec<hidapi::DeviceInfo> {
    let mut v: Vec<hidapi::DeviceInfo> = api
        .device_list()
        .filter(|d| d.vendor_id() == VID_SONY && kind.pids().contains(&d.product_id()))
        .cloned()
        .collect();
    v.dedup_by(|a, b| a.path() == b.path());
    v
}

impl Controller {
    pub fn open(api: &HidApi, di: &hidapi::DeviceInfo) -> Result<Controller, String> {
        let dev = di.open_device(api).map_err(|e| format!("Could not open controller: {e}"))?;
        let edge = di.product_id() == PID_EDGE;
        let kind = if PadKind::DualShock4.pids().contains(&di.product_id()) { PadKind::DualShock4 } else { PadKind::DualSense };
        let bluetooth = matches!(di.bus_type(), BusType::Bluetooth);
        let mut info = DeviceInfo {
            name: match di.product_id() {
                PID_EDGE => "DualSense Edge".into(),
                PID_DS4_V1 => "DualShock 4 (CUH-ZCT1)".into(),
                PID_DS4_V2 => "DualShock 4 (CUH-ZCT2)".into(),
                PID_DS4_DONGLE => "DualShock 4 (wireless adapter)".into(),
                _ => "DualSense".into(),
            },
            kind, edge, bluetooth,
            serial: di.serial_number().map(|s| s.to_string()).filter(|s| !s.is_empty()),
            path: di.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        let calib = if kind.ds4() { read_features_ds4(&dev, &mut info, bluetooth, di.product_id() == PID_DS4_DONGLE) } else { read_features(&dev, &mut info) };
        info.calibrated = calib.is_some();
        let vibration_v2 = info.update_version.map(|v| v >= 0x0215).unwrap_or(false);
        let input = Arc::new(Mutex::new(InputState { connected: true, kind, ..Default::default() }));
        let (tx, rx) = channel::<Vec<u8>>();
        let (ftx, frx) = channel::<FeatureReq>();
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let input = input.clone();
            let stop = stop.clone();
            std::thread::Builder::new()
                .name("dualsense-io".into())
                .spawn(move || io_thread(dev, input, rx, frx, stop, calib, bluetooth, kind))
                .map_err(|e| e.to_string())?
        };
        let mut c = Controller { info, input, out: OutState::default(), dirty: 0, bt_seq: 0, vibration_v2, tx, ftx, stop, thread: Some(thread) };
        // release the lightbar from the boot animation first, on its own, then send the real state
        c.dirty = dirty::LIGHTBAR_SETUP;
        c.flush();
        std::thread::sleep(std::time::Duration::from_millis(20));
        // also put audio routing / mic and the haptics mode into a known state (another app may have changed them)
        c.dirty = dirty::LIGHTBAR | dirty::PLAYER | dirty::TRIG_L | dirty::TRIG_R | dirty::MUTE_LED | dirty::AUDIO | dirty::RUMBLE;
        c.flush();
        Ok(c)
    }

    /// Send a feature report and/or read one back, on the I/O thread (which owns the device handle).
    pub fn feature(&self, set: Option<Vec<u8>>, get: Option<u8>) -> Result<Vec<u8>, String> {
        let (rtx, rrx) = channel();
        self.ftx.send(FeatureReq { set, get, reply: rtx }).map_err(|_| "controller I/O stopped".to_string())?;
        rrx.recv_timeout(Duration::from_millis(1500)).map_err(|_| "controller did not answer".to_string())?
    }

    pub fn is_alive(&self) -> bool { self.input.lock().map(|s| s.connected).unwrap_or(false) }

    pub fn snapshot(&self) -> InputState { self.input.lock().unwrap_or_else(|e| e.into_inner()).clone() }

    /// Collect and clear the buttons latched by the I/O thread.
    pub fn take_latched(&self) -> [bool; 23] { self.input.lock().map(|mut s| std::mem::replace(&mut s.latched, [false; 23])).unwrap_or([false; 23]) }

    pub fn recenter(&self) { if let Ok(mut s) = self.input.lock() { s.orientation.recenter(); } }
    pub fn set_gyro_invert(&self, inv: [bool; 3]) { if let Ok(mut s) = self.input.lock() { s.orientation.invert = inv; } }

    // ----- setters (call flush() afterwards, or once per frame) -----
    pub fn set_rumble(&mut self, left: u8, right: u8) {
        if self.out.motor_left != left || self.out.motor_right != right {
            self.out.motor_left = left; self.out.motor_right = right; self.dirty |= dirty::RUMBLE;
        }
    }
    pub fn set_lightbar(&mut self, rgb: [u8; 3]) {
        if self.out.lightbar != rgb { self.out.lightbar = rgb; self.dirty |= dirty::LIGHTBAR; }
    }
    pub fn set_player_leds(&mut self, mask: u8, brightness: u8) {
        if self.out.player_leds != mask || self.out.led_brightness != brightness {
            self.out.player_leds = mask & 0x1f; self.out.led_brightness = brightness.min(2); self.dirty |= dirty::PLAYER;
        }
    }
    pub fn set_mute_led(&mut self, mode: u8) {
        if self.out.mute_led != mode { self.out.mute_led = mode; self.dirty |= dirty::MUTE_LED; }
    }
    pub fn set_trigger(&mut self, left: bool, e: TriggerEffect) {
        if left { self.out.trig_l = e; self.dirty |= dirty::TRIG_L; } else { self.out.trig_r = e; self.dirty |= dirty::TRIG_R; }
    }
    pub fn set_audio(&mut self, path: u8, mic_select: u8, mic_muted: bool, speaker_muted: bool) {
        let mut ps = self.out.power_save & !0x30;
        if mic_muted { ps |= 0x10; }
        if speaker_muted { ps |= 0x20; }
        if self.out.output_path != path || self.out.mic_select != mic_select || self.out.power_save != ps {
            self.out.output_path = path & 3; self.out.mic_select = mic_select & 3; self.out.power_save = ps;
            self.dirty |= dirty::AUDIO;
        }
    }
    pub fn set_volumes(&mut self, headphone: u8, speaker: u8, mic: u8) {
        if (self.out.headphone_volume, self.out.speaker_volume, self.out.mic_volume) != (headphone, speaker, mic) {
            self.out.headphone_volume = headphone; self.out.speaker_volume = speaker; self.out.mic_volume = mic;
            self.dirty |= dirty::AUDIO;
        }
    }
    /// Hand the actuators back to USB audio (after any rumble test).
    pub fn set_home_led(&mut self, level: u8) {
        if self.out.home_led != level { self.out.home_led = level; self.dirty |= dirty::HOME; }
    }
    pub fn set_impulse(&mut self, left: u8, right: u8) {
        if self.out.imp_l != left || self.out.imp_r != right { self.out.imp_l = left; self.out.imp_r = right; self.dirty |= dirty::IMPULSE; }
    }
    /// Xbox controllers: built around a polling thread instead of a HID handle (see xbox.rs).
    pub(crate) fn from_parts(info: DeviceInfo, input: Arc<Mutex<InputState>>, tx: Sender<Vec<u8>>, ftx: Sender<FeatureReq>, stop: Arc<AtomicBool>, thread: JoinHandle<()>) -> Controller {
        Controller { info, input, out: OutState::default(), dirty: 0, bt_seq: 0, vibration_v2: false, tx, ftx, stop, thread: Some(thread) }
    }
    pub fn release_rumble(&mut self) { self.out.motor_left = 0; self.out.motor_right = 0; self.dirty |= dirty::RUMBLE; self.flush(); }
    pub fn force_all(&mut self) { self.dirty |= dirty::ALL & !dirty::LIGHTBAR_SETUP; }

    fn build_common(&self) -> [u8; 47] {
        let o = &self.out;
        let d = self.dirty;
        let mut c = [0u8; 47];
        let (mut f0, mut f1, mut f2) = (0u8, 0u8, 0u8);
        if d & dirty::RUMBLE != 0 {
            if o.motor_left == 0 && o.motor_right == 0 {
                // motors off: leave classic-rumble mode so the voice-coil actuators follow USB audio channels 3/4 again
                f0 |= 0x01;
            } else {
                f0 |= 0x02; // haptics select: classic rumble emulation
                if self.vibration_v2 { f2 |= 0x04 } else { f0 |= 0x01 }
            }
        }
        if d & dirty::TRIG_R != 0 { f0 |= 0x04; }
        if d & dirty::TRIG_L != 0 { f0 |= 0x08; }
        if d & dirty::AUDIO != 0 { f0 |= 0x10 | 0x20 | 0x40 | 0x80; f1 |= 0x02 | 0x80; }
        if d & dirty::MUTE_LED != 0 { f1 |= 0x01; }
        if d & dirty::LIGHTBAR != 0 { f1 |= 0x04; }
        if d & dirty::PLAYER != 0 { f1 |= 0x10; f2 |= 0x01; }
        if d & dirty::LIGHTBAR_SETUP != 0 { f2 |= 0x02; }
        c[0] = f0; c[1] = f1;
        c[2] = o.motor_right; c[3] = o.motor_left;
        c[4] = o.headphone_volume; c[5] = o.speaker_volume; c[6] = o.mic_volume;
        c[7] = (o.mic_select & 3) | ((o.output_path & 3) << 4);
        c[8] = o.mute_led;
        c[9] = o.power_save;
        c[10..21].copy_from_slice(&o.trig_r.bytes());
        c[21..32].copy_from_slice(&o.trig_l.bytes());
        c[37] = o.preamp_gain & 7;
        c[38] = f2;
        c[41] = if d & dirty::LIGHTBAR_SETUP != 0 { 0x02 } else { 0 };
        c[42] = o.led_brightness;
        c[43] = o.player_leds;
        c[44] = o.lightbar[0]; c[45] = o.lightbar[1]; c[46] = o.lightbar[2];
        c
    }

    /// DualShock 4 output: USB report 0x05 (32 bytes) or Bluetooth 0x11 (78 bytes with CRC32).
    /// Layout from the Linux hid-playstation driver: flags, reserved, weak (right) motor, strong (left) motor, RGB, blink.
    fn build_ds4(&self) -> Vec<u8> {
        let o = &self.out;
        let mut common = [0u8; 10];
        // motors + lightbar valid, plus the four volume bits (headphone L/R, mic, speaker). The DS4 applies the volume
        // bytes from every report, so they must always carry real values or the headset and mic go silent.
        common[0] = 0x01 | 0x02 | 0x10 | 0x20 | 0x40 | 0x80;
        common[3] = o.motor_right; common[4] = o.motor_left;
        common[5] = o.lightbar[0]; common[6] = o.lightbar[1]; common[7] = o.lightbar[2];
        if self.info.bluetooth {
            let mut buf = vec![0u8; 78];
            buf[0] = 0x11; buf[1] = 0xC0; buf[2] = 0x00;
            buf[3..13].copy_from_slice(&common);
            self.ds4_volumes(&mut buf[21..25]);
            let mut pre = Vec::with_capacity(75);
            pre.push(0xa2);
            pre.extend_from_slice(&buf[0..74]);
            let crc = crc32(&pre);
            buf[74..78].copy_from_slice(&crc.to_le_bytes());
            buf
        } else {
            let mut buf = vec![0u8; 32];
            buf[0] = 0x05;
            buf[1..11].copy_from_slice(&common);
            self.ds4_volumes(&mut buf[19..23]);
            buf
        }
    }

    /// DS4 volume bytes: headphone left, headphone right, mic, speaker. GUESS on the exact ranges (community docs
    /// give 0-0x7F for headphones/speaker and 0-0x40 for the mic); the app's sliders are mapped into those.
    fn ds4_volumes(&self, v: &mut [u8]) {
        let o = &self.out;
        let hp = o.headphone_volume.min(0x7f);
        v[0] = hp; v[1] = hp;
        v[2] = o.mic_volume.min(0x40);
        v[3] = ((o.speaker_volume as u32 * 0x7f) / 0x64).min(0x7f) as u8;
    }

    /// Send pending output changes.
    pub fn flush(&mut self) {
        if self.dirty == 0 { return; }
        if self.info.kind.switch() {
            // Switch Pro: [0xA0, left, right] rumble, [0xA1, mask] player lights, [0xA2, level] Home light
            let o = &self.out;
            if self.dirty & dirty::RUMBLE != 0 { let _ = self.tx.send(vec![0xA0, o.motor_left, o.motor_right]); }
            if self.dirty & dirty::PLAYER != 0 { let _ = self.tx.send(vec![0xA1, o.player_leds & 0x0f]); }
            if self.dirty & dirty::HOME != 0 { let _ = self.tx.send(vec![0xA2, o.home_led.min(15)]); }
            self.dirty = 0;
            return;
        }
        if self.info.kind.xbox() {
            // only motors exist; [left, right, left trigger, right trigger]
            if self.dirty & (dirty::RUMBLE | dirty::IMPULSE) != 0 { let o = &self.out; let _ = self.tx.send(vec![o.motor_left, o.motor_right, o.imp_l, o.imp_r]); }
            self.dirty = 0;
            return;
        }
        if self.info.kind.ds4() { let r = self.build_ds4(); self.dirty = 0; let _ = self.tx.send(r); return; }
        let common = self.build_common();
        self.dirty = 0;
        let report = if self.info.bluetooth {
            let mut buf = vec![0u8; 78];
            buf[0] = 0x31;
            buf[1] = (self.bt_seq << 4) & 0xf0;
            self.bt_seq = (self.bt_seq + 1) & 0x0f;
            buf[2] = 0x10;
            buf[3..50].copy_from_slice(&common);
            let mut pre = Vec::with_capacity(75);
            pre.push(0xa2);
            pre.extend_from_slice(&buf[0..74]);
            let crc = crc32(&pre);
            buf[74..78].copy_from_slice(&crc.to_le_bytes());
            buf
        } else {
            let mut buf = vec![0u8; 48];
            buf[0] = 0x02;
            buf[1..48].copy_from_slice(&common);
            buf
        };
        let _ = self.tx.send(report);
    }

    pub fn close(&mut self) {
        self.out.motor_left = 0; self.out.motor_right = 0;
        self.out.trig_l = TriggerEffect::Off; self.out.trig_r = TriggerEffect::Off;
        self.out.imp_l = 0; self.out.imp_r = 0;
        self.dirty |= dirty::RUMBLE | dirty::TRIG_L | dirty::TRIG_R | dirty::IMPULSE;
        self.flush();
        std::thread::sleep(Duration::from_millis(30));
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

impl Drop for Controller {
    fn drop(&mut self) { if self.thread.is_some() { self.close(); } }
}

fn read_feature(dev: &HidDevice, id: u8, len: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; len];
    buf[0] = id;
    match dev.get_feature_report(&mut buf) {
        Ok(n) if n > 1 => {
            buf.truncate(n);
            if buf[0] != id { buf.insert(0, id); }
            Some(buf)
        }
        _ => None,
    }
}

fn read_features(dev: &HidDevice, info: &mut DeviceInfo) -> Option<Calib> {
    // 0x05 calibration; reading it also switches Bluetooth into full input reports.
    let mut calib = None;
    if let Some(c) = read_feature(dev, 0x05, 41) {
        if c.len() >= 35 {
            let pitch_bias = le16s(&c, 1) as f32; let yaw_bias = le16s(&c, 3) as f32; let roll_bias = le16s(&c, 5) as f32;
            let (pp, pm) = (le16s(&c, 7) as f32, le16s(&c, 9) as f32);
            let (yp, ym) = (le16s(&c, 11) as f32, le16s(&c, 13) as f32);
            let (rp, rm) = (le16s(&c, 15) as f32, le16s(&c, 17) as f32);
            let speed2x = le16s(&c, 19) as f32 + le16s(&c, 21) as f32;
            let g = |bias: f32, plus: f32, minus: f32| {
                let denom = (plus - bias).abs() + (minus - bias).abs();
                (0.0f32, if denom > 0.0 && speed2x > 0.0 { speed2x / denom } else { 1.0 / 16.4 })
            };
            let mut acc = [(0.0f32, 1.0 / 8192.0); 3];
            for (i, a) in acc.iter_mut().enumerate() {
                let plus = le16s(&c, 23 + i * 4) as f32;
                let minus = le16s(&c, 25 + i * 4) as f32;
                let range = plus - minus;
                if range.abs() > 1.0 { *a = (plus - range / 2.0, 2.0 / range); }
            }
            let cal = Calib { gyro: [g(pitch_bias, pp, pm), g(yaw_bias, yp, ym), g(roll_bias, rp, rm)], accel: acc };
            let ok = cal.gyro.iter().all(|(_, s)| s.is_finite() && *s > 0.0 && *s < 1.0)
                && cal.accel.iter().all(|(_, s)| s.is_finite() && *s > 0.0);
            if ok { calib = Some(cal); }
        }
    }
    // 0x09 pairing info: MAC (little endian at bytes 1..7)
    if let Some(p) = read_feature(dev, 0x09, 20) {
        if p.len() >= 7 {
            info.mac = Some((1..7).rev().map(|i| format!("{:02X}", p[i])).collect::<Vec<_>>().join(":"));
        }
    }
    // 0x20 firmware info
    if let Some(f) = read_feature(dev, 0x20, 64) {
        if f.len() >= 46 {
            let txt = |o: usize, n: usize| f[o..o + n].iter().filter(|c| (32..127).contains(*c)).map(|&c| c as char).collect::<String>();
            info.build_date = Some(format!("{} {}", txt(1, 11).trim(), txt(12, 8).trim()).trim().to_string());
            info.hardware = Some(format!("0x{:08X}", u32::from_le_bytes([f[24], f[25], f[26], f[27]])));
            info.firmware = Some(format!("0x{:08X}", u32::from_le_bytes([f[28], f[29], f[30], f[31]])));
            info.update_version = Some(u16::from_le_bytes([f[44], f[45]]));
        }
    }
    calib
}

fn io_thread(dev: HidDevice, input: Arc<Mutex<InputState>>, rx: Receiver<Vec<u8>>, frx: Receiver<FeatureReq>, stop: Arc<AtomicBool>, calib: Option<Calib>, bluetooth: bool, kind: PadKind) {
    let mut buf = [0u8; 100];
    let mut rate_t0 = Instant::now();
    let mut rate_n = 0u32;
    let mut errors = 0;
    while !stop.load(Ordering::SeqCst) {
        while let Ok(out) = rx.try_recv() {
            if dev.write(&out).is_err() { errors += 1; }
        }
        while let Ok(req) = frx.try_recv() {
            let mut res: Result<Vec<u8>, String> = Ok(vec![]);
            if let Some(set) = &req.set {
                if let Err(e) = dev.send_feature_report(set) { res = Err(format!("send 0x{:02X}: {e}", set[0])); }
            }
            if res.is_ok() {
                if let Some(id) = req.get {
                    std::thread::sleep(Duration::from_millis(15));
                    res = read_feature(&dev, id, 64).ok_or_else(|| format!("read 0x{id:02X} failed"));
                }
            }
            let _ = req.reply.send(res);
        }
        match dev.read_timeout(&mut buf, 4) {
            Ok(0) => {}
            Ok(n) => {
                errors = 0;
                let mut s = input.lock().unwrap_or_else(|e| e.into_inner());
                let ok = if kind.ds4() { parse_report_ds4(&buf[..n], &mut s, calib.as_ref()) } else { parse_report(&buf[..n], &mut s, calib.as_ref(), bluetooth) };
                if ok {
                    s.report_count += 1;
                    rate_n += 1;
                    let el = rate_t0.elapsed();
                    if el >= Duration::from_secs(1) {
                        s.report_rate = (rate_n as f32 / el.as_secs_f32()).round() as u32;
                        rate_n = 0; rate_t0 = Instant::now();
                    }
                }
            }
            Err(_) => { errors += 1; std::thread::sleep(Duration::from_millis(20)); }
        }
        if errors > 25 { break; }
    }
    if let Ok(mut s) = input.lock() { s.connected = false; }
}

fn parse_buttons(s: &mut InputState, b0: u8, b1: u8, b2: u8) {
    const DPAD: [[bool; 4]; 9] = [
        [true, false, false, false], [true, true, false, false], [false, true, false, false], [false, true, true, false],
        [false, false, true, false], [false, false, true, true], [false, false, false, true], [true, false, false, true],
        [false, false, false, false],
    ];
    let d = DPAD[((b0 & 0x0f) as usize).min(8)];
    let b = &mut s.buttons;
    b[Btn::Up.idx()] = d[0]; b[Btn::Right.idx()] = d[1]; b[Btn::Down.idx()] = d[2]; b[Btn::Left.idx()] = d[3];
    b[Btn::Square.idx()] = b0 & 0x10 != 0; b[Btn::Cross.idx()] = b0 & 0x20 != 0;
    b[Btn::Circle.idx()] = b0 & 0x40 != 0; b[Btn::Triangle.idx()] = b0 & 0x80 != 0;
    b[Btn::L1.idx()] = b1 & 0x01 != 0; b[Btn::R1.idx()] = b1 & 0x02 != 0;
    b[Btn::L2.idx()] = b1 & 0x04 != 0; b[Btn::R2.idx()] = b1 & 0x08 != 0;
    b[Btn::Create.idx()] = b1 & 0x10 != 0; b[Btn::Options.idx()] = b1 & 0x20 != 0;
    b[Btn::L3.idx()] = b1 & 0x40 != 0; b[Btn::R3.idx()] = b1 & 0x80 != 0;
    b[Btn::Ps.idx()] = b2 & 0x01 != 0; b[Btn::Touchpad.idx()] = b2 & 0x02 != 0; b[Btn::Mute.idx()] = b2 & 0x04 != 0;
    b[Btn::FnL.idx()] = b2 & 0x10 != 0; b[Btn::FnR.idx()] = b2 & 0x20 != 0;
    b[Btn::BackL.idx()] = b2 & 0x40 != 0; b[Btn::BackR.idx()] = b2 & 0x80 != 0;
}

/// Parse one input report (buffer starts with the report ID). Returns true when recognised.
pub fn parse_report(r: &[u8], s: &mut InputState, calib: Option<&Calib>, bluetooth: bool) -> bool {
    if r.is_empty() { return false; }
    s.raw.clear();
    s.raw.extend_from_slice(r);
    let id = r[0];
    if id == 0x01 && (bluetooth || r.len() < 60) {
        if r.len() < 10 { return false; }
        s.lx = r[1]; s.ly = r[2]; s.rx = r[3]; s.ry = r[4];
        parse_buttons(s, r[5], r[6], r[7]);
        for i in 0..23 { s.latched[i] |= s.buttons[i]; }
        s.l2 = r[8]; s.r2 = r[9];
        s.full_reports = false;
        return true;
    }
    let o = match id { 0x01 => 1, 0x31 => 2, _ => return false };
    if r.len() < o + 54 { return false; }
    if id == 0x31 && r.len() >= 78 {
        // Bluetooth input CRC32 over 0xA1 + bytes 0..74, stored little-endian in 74..78
        let mut buf = Vec::with_capacity(75);
        buf.push(0xA1); buf.extend_from_slice(&r[..74]);
        if crc32(&buf) != u32::from_le_bytes([r[74], r[75], r[76], r[77]]) { s.crc_errors += 1; return false; }
    }
    s.full_reports = true;
    s.lx = r[o]; s.ly = r[o + 1]; s.rx = r[o + 2]; s.ry = r[o + 3];
    s.l2 = r[o + 4]; s.r2 = r[o + 5];
    s.seq = r[o + 6];
    parse_buttons(s, r[o + 7], r[o + 8], r[o + 9]);
    for i in 0..23 { s.latched[i] |= s.buttons[i]; }
    for i in 0..3 {
        s.gyro_raw[i] = le16s(r, o + 15 + i * 2);
        s.accel_raw[i] = le16s(r, o + 21 + i * 2);
        match calib {
            Some(c) => {
                s.gyro[i] = (s.gyro_raw[i] as f32 - c.gyro[i].0) * c.gyro[i].1;
                s.accel[i] = (s.accel_raw[i] as f32 - c.accel[i].0) * c.accel[i].1;
            }
            None => {
                s.gyro[i] = s.gyro_raw[i] as f32 / 16.4;
                s.accel[i] = s.accel_raw[i] as f32 / 8192.0;
            }
        }
    }
    s.sensor_ts = u32::from_le_bytes([r[o + 27], r[o + 28], r[o + 29], r[o + 30]]);
    for t in 0..2 {
        let b = o + 32 + t * 4;
        let c = r[b];
        s.touches[t] = Touch {
            active: c & 0x80 == 0,
            id: c & 0x7f,
            x: r[b + 1] as u16 | (((r[b + 2] & 0x0f) as u16) << 8),
            y: ((r[b + 2] >> 4) as u16) | ((r[b + 3] as u16) << 4),
        };
    }
    // trigger status: low nibble = stop location, high nibble = effect state (community-documented, 0x29/0x2A incl. report id)
    s.trig_state_r = r[o + 40];
    s.trig_state_l = r[o + 41];
    let st = r[o + 52];
    let level = (st & 0x0f).min(10);
    let chg = (st >> 4) & 0x0f;
    s.battery_status = match chg {
        0 => "Discharging", 1 => "Charging", 2 => "Full", 0x0a | 0x0b => "Temperature/voltage fault", 0x0f => "Charging error", _ => "Unknown",
    };
    s.charging = chg == 1;
    s.battery_valid = matches!(chg, 0 | 1 | 2) && (st & 0x0f) <= 10;
    s.battery_level = if chg == 2 { 100 } else { (level * 10 + 5).min(100) };
    let plug = r[o + 53];
    s.headphones = plug & 0x01 != 0;
    s.headset_mic = plug & 0x02 != 0;
    let (g, a, ts) = (s.gyro, s.accel, s.sensor_ts);
    s.orientation.update(g, a, ts);
    true
}

/// DualShock 4 calibration (USB 0x02, Bluetooth 0x05), firmware (0xA3) and MAC (USB 0x12). Layout per hid-playstation.
fn read_features_ds4(dev: &HidDevice, info: &mut DeviceInfo, bluetooth: bool, dongle: bool) -> Option<Calib> {
    let mut calib = None;
    let c = if bluetooth { read_feature(dev, 0x05, 41) } else { read_feature(dev, 0x02, 37) };
    if let Some(c) = c {
        if c.len() >= 35 {
            let (pb, yb, rb) = (le16s(&c, 1) as f32, le16s(&c, 3) as f32, le16s(&c, 5) as f32);
            // hid-playstation: USB interleaves plus/minus per axis (7,9 / 11,13 / 15,17); Bluetooth and the wireless
            // adapter list the three plus values first (7,9,11) then the minus values (13,15,17). Older drivers disagree,
            // so prefer the documented layout but switch if only the other one gives plus > bias > minus on every axis.
            let interleaved = (le16s(&c, 7), le16s(&c, 11), le16s(&c, 15), le16s(&c, 9), le16s(&c, 13), le16s(&c, 17));
            let grouped = (le16s(&c, 7), le16s(&c, 9), le16s(&c, 11), le16s(&c, 13), le16s(&c, 15), le16s(&c, 17));
            let sane = |l: (i16, i16, i16, i16, i16, i16)| (l.0 as f32) > pb && (l.3 as f32) < pb && (l.1 as f32) > yb && (l.4 as f32) < yb && (l.2 as f32) > rb && (l.5 as f32) < rb;
            let usb_layout = !bluetooth && !dongle;
            let (first, second) = if usb_layout { (interleaved, grouped) } else { (grouped, interleaved) };
            let (pp, yp, rp, pm, ym, rm) = if !sane(first) && sane(second) { second } else { first };
            let speed2x = le16s(&c, 19) as f32 + le16s(&c, 21) as f32;
            let g = |bias: f32, plus: i16, minus: i16| {
                let denom = (plus as f32 - bias).abs() + (minus as f32 - bias).abs();
                (bias, if denom > 0.0 && speed2x > 0.0 { speed2x / denom } else { 1.0 / 16.0 })
            };
            let mut acc = [(0.0f32, 1.0 / 8192.0); 3];
            for (i, a) in acc.iter_mut().enumerate() {
                let plus = le16s(&c, 23 + i * 4) as f32;
                let minus = le16s(&c, 25 + i * 4) as f32;
                let range = plus - minus;
                if range.abs() > 1.0 { *a = (plus - range / 2.0, 2.0 / range); }
            }
            let cal = Calib { gyro: [g(pb, pp, pm), g(yb, yp, ym), g(rb, rp, rm)], accel: acc };
            let ok = cal.gyro.iter().all(|(_, s)| s.is_finite() && *s > 0.0 && *s < 1.0)
                && cal.accel.iter().all(|(_, s)| s.is_finite() && *s > 0.0);
            if ok { calib = Some(cal); }
        }
    }
    if !bluetooth {
        if let Some(p) = read_feature(dev, 0x12, 16) {
            if p.len() >= 7 { info.mac = Some((1..7).rev().map(|i| format!("{:02X}", p[i])).collect::<Vec<_>>().join(":")); }
        }
    }
    if let Some(f) = read_feature(dev, 0xa3, 49) {
        if f.len() >= 43 {
            let txt = |o: usize, n: usize| f[o..o + n].iter().filter(|c| (32..127).contains(*c)).map(|&c| c as char).collect::<String>();
            info.build_date = Some(format!("{} {}", txt(1, 16).trim(), txt(17, 16).trim()).trim().to_string());
            info.hardware = Some(format!("0x{:04X}", u16::from_le_bytes([f[35], f[36]])));
            info.firmware = Some(format!("0x{:04X}", u16::from_le_bytes([f[41], f[42]])));
        }
    }
    calib
}

/// DualShock 4 input: USB 0x01 (64 bytes) or Bluetooth 0x11 (78 bytes, CRC32). Before calibration is read,
/// Bluetooth sends a short 0x01 report with sticks, buttons and triggers only.
pub fn parse_report_ds4(r: &[u8], s: &mut InputState, calib: Option<&Calib>) -> bool {
    if r.is_empty() { return false; }
    s.raw.clear();
    s.raw.extend_from_slice(r);
    let o = match r[0] { 0x01 => 1, 0x11 => 3, _ => return false };
    if r.len() < o + 9 { return false; }
    if r[0] == 0x11 {
        if r.len() < 78 { return false; }
        let mut buf = Vec::with_capacity(75);
        buf.push(0xA1); buf.extend_from_slice(&r[..74]);
        if crc32(&buf) != u32::from_le_bytes([r[74], r[75], r[76], r[77]]) { s.crc_errors += 1; return false; }
    }
    s.lx = r[o]; s.ly = r[o + 1]; s.rx = r[o + 2]; s.ry = r[o + 3];
    // same bit layout as the DualSense; byte 3's upper six bits are a frame counter on the DS4
    parse_buttons(s, r[o + 4], r[o + 5], r[o + 6] & 0x03);
    for i in 0..23 { s.latched[i] |= s.buttons[i]; }
    s.l2 = r[o + 7]; s.r2 = r[o + 8];
    if r.len() < o + 42 { s.full_reports = false; return true; }
    s.full_reports = true;
    s.seq = r[o + 6] >> 2;
    let ts = u16::from_le_bytes([r[o + 9], r[o + 10]]);
    // 1 DS4 tick = 5.33 us = 16 DualSense ticks
    let d = s.ts16.map(|p| ts.wrapping_sub(p) as u32).unwrap_or(0);
    s.ts16 = Some(ts);
    s.sensor_ts = s.sensor_ts.wrapping_add(d * 16);
    for i in 0..3 {
        s.gyro_raw[i] = le16s(r, o + 12 + i * 2);
        s.accel_raw[i] = le16s(r, o + 18 + i * 2);
        match calib {
            Some(c) => {
                s.gyro[i] = (s.gyro_raw[i] as f32 - c.gyro[i].0) * c.gyro[i].1;
                s.accel[i] = (s.accel_raw[i] as f32 - c.accel[i].0) * c.accel[i].1;
            }
            None => {
                s.gyro[i] = s.gyro_raw[i] as f32 / 16.0;
                s.accel[i] = s.accel_raw[i] as f32 / 8192.0;
            }
        }
    }
    let st = r[o + 29];
    let level = st & 0x0f;
    let cable = st & 0x10 != 0;
    s.headphones = st & 0x20 != 0;
    s.headset_mic = st & 0x40 != 0;
    if cable {
        s.charging = level < 11;
        s.battery_status = if level >= 11 { "Full" } else { "Charging" };
        s.battery_level = if level >= 11 { 100 } else { (level as u32 * 10 + 5).min(100) as u8 };
        s.battery_valid = level <= 11;
    } else {
        s.charging = false;
        s.battery_status = "Discharging";
        s.battery_level = (level.min(10) as u32 * 10 + 5).min(100) as u8;
        s.battery_valid = level <= 10;
    }
    for t in 0..2 {
        let b = o + 34 + t * 4;
        let c = r[b];
        s.touches[t] = Touch {
            active: c & 0x80 == 0,
            id: c & 0x7f,
            x: r[b + 1] as u16 | (((r[b + 2] & 0x0f) as u16) << 8),
            y: ((r[b + 2] >> 4) as u16) | ((r[b + 3] as u16) << 4),
        };
    }
    s.trig_state_l = 0; s.trig_state_r = 0;
    let (g, a, ts) = (s.gyro, s.accel, s.sensor_ts);
    s.orientation.update(g, a, ts);
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn ds4_usb_report() {
        let mut r = vec![0u8; 64];
        r[0] = 0x01; r[1] = 10; r[2] = 20; r[3] = 30; r[4] = 40;
        r[5] = 0x08 | 0x20;      // d-pad released, cross
        r[6] = 0x10 | 0x40;      // share, L3
        r[7] = 0x01 | 0x02 | 0xfc; // PS, touchpad click, counter bits set
        r[8] = 200; r[9] = 50;
        r[30] = 0x10 | 0x20 | 5; // cable, headphones, level 5
        r[35] = 0x05; r[36] = 0x34; r[37] = 0x12; r[38] = 0x40; // touch 0 active id 5, x 0x234, y 0x401
        r[39] = 0x80;            // touch 1 inactive
        let mut s = super::InputState::default();
        assert!(super::parse_report_ds4(&r, &mut s, None));
        assert_eq!((s.lx, s.ly, s.rx, s.ry, s.l2, s.r2), (10, 20, 30, 40, 200, 50));
        assert!(s.btn(super::Btn::Cross) && s.btn(super::Btn::Create) && s.btn(super::Btn::L3));
        assert!(s.btn(super::Btn::Ps) && s.btn(super::Btn::Touchpad) && !s.btn(super::Btn::Mute));
        assert!(!s.btn(super::Btn::Up));
        assert!(s.headphones && !s.headset_mic && s.charging && s.battery_level == 55);
        assert!(s.touches[0].active && s.touches[0].id == 5 && s.touches[0].x == 0x234 && s.touches[0].y == 0x401);
        assert!(!s.touches[1].active);
    }

    #[test]
    fn bt_input_crc() {
        let mut r = vec![0u8; 78];
        r[0] = 0x31; r[2] = 128; r[3] = 128; r[4] = 128; r[5] = 128; r[2 + 7] = 0x08;
        let mut b = vec![0xA1]; b.extend_from_slice(&r[..74]);
        let c = super::crc32(&b).to_le_bytes(); r[74..78].copy_from_slice(&c);
        let mut s = super::InputState::default();
        assert!(super::parse_report(&r, &mut s, None, true));
        r[10] ^= 0xff;
        assert!(!super::parse_report(&r, &mut s, None, true));
        assert_eq!(s.crc_errors, 1);
    }
    #[test]
    fn trigger_encodings() {
        let b = super::TriggerEffect::Resistance { start: 128, force: 255 }.bytes();
        assert_eq!(b[0], 0x21);
        assert_eq!(u16::from_le_bytes([b[1], b[2]]), 0b11_1110_0000);
        assert_eq!((u32::from_le_bytes([b[3], b[4], b[5], b[6]]) >> 15) & 7, 7);
        let w = super::TriggerEffect::Section { start: 60, end: 160, force: 200 }.bytes();
        assert_eq!(w[0], 0x25);
        assert_eq!(u16::from_le_bytes([w[1], w[2]]), (1 << 2) | (1 << 6));
        let v = super::TriggerEffect::Vibration { freq: 40, strength: 255, start: 0 }.bytes();
        assert_eq!((v[0], v[9]), (0x26, 40));
    }

    use super::*;
    #[test]
    fn crc_known_value() { assert_eq!(crc32(b"123456789"), 0xCBF4_3926); }

    #[test]
    fn parses_usb_report() {
        let mut r = vec![0u8; 64];
        r[0] = 0x01;
        r[1] = 255; r[2] = 0; r[5] = 200; // lx right, ly up, l2
        r[8] = 0x20 | 0x02; // cross + dpad right
        r[9] = 0x01; r[10] = 0x04; // L1, mute
        r[1 + 32] = 0x01; // touch 0 active id 1
        r[1 + 33] = 0x80; r[1 + 34] = 0x37; r[1 + 35] = 0x21; // x=0x780, y=0x213
        r[1 + 36] = 0x80; // touch 1 inactive
        r[1 + 52] = 0x15; // charging, level 5
        let mut s = InputState::default();
        assert!(parse_report(&r, &mut s, None, false));
        assert_eq!(s.lx, 255);
        assert_eq!(s.l2, 200);
        assert!(s.btn(Btn::Cross) && s.btn(Btn::Right) && s.btn(Btn::L1) && s.btn(Btn::Mute));
        assert!(!s.btn(Btn::Left));
        assert!(s.touches[0].active && s.touches[0].x == 0x780 && s.touches[0].y == 0x213);
        assert!(!s.touches[1].active);
        assert_eq!(s.battery_level, 55);
        assert!(s.charging);
    }
}
