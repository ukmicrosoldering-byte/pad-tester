//! Xbox controllers (Series X|S, Xbox One, Elite Series 1 and 2) on Windows.
//!
//! Wired and wireless-adapter Xbox pads use Microsoft's GIP driver and are not HID devices, so they are read through
//! two public Windows APIs instead of hidapi:
//! - XInput (xinput1_4.dll) for buttons, sticks and triggers. It keeps working while the window is in the background,
//!   and its undocumented-but-stable `XInputGetStateEx` (ordinal 100) also reports the Xbox (Guide) button.
//! - Windows.Gaming.Input (WGI) for what XInput can't reach: the Elite back paddles, the impulse-trigger motors,
//!   a real battery percentage, headset detection and the product id (which tells the three models apart).
//!   WGI only delivers input and vibration while this app's window is in the foreground (a Windows rule).
//! The Series X|S Share button is not part of either gamepad API. It is read from the raw controller view (a button
//! labelled "Share", or an extra button with no standard Xbox label), and over Bluetooth also from the pad's own
//! HID report (byte 16 bit 0, the layout SDL uses; unconfirmed on hardware here).
//! Over Bluetooth the impulse triggers are also driven through that HID interface (output report 0x03, SDL's format).

use crate::dualsense::{Btn, Controller, InputState, PadKind};
#[cfg(windows)]
use crate::dualsense::DeviceInfo;

pub const VID_MICROSOFT: u16 = 0x045e;

/// Product ids (USB, Bluetooth and wireless-adapter variants) by family.
pub fn family(pid: u16) -> Option<PadKind> {
    match pid {
        0x02d1 | 0x02dd | 0x02ea | 0x02fd | 0x0b20 => Some(PadKind::XboxOne),
        0x02e3 | 0x0b00 | 0x0b05 | 0x0b22 => Some(PadKind::XboxElite),
        0x0b12 | 0x0b13 => Some(PadKind::XboxSeries),
        _ => None,
    }
}

pub fn model_name(pid: u16) -> &'static str {
    match pid {
        0x02d1 => "Xbox One controller (2013)",
        0x02dd => "Xbox One controller (2015)",
        0x02ea | 0x02fd | 0x0b20 => "Xbox One S controller",
        0x02ff => "Xbox controller (wireless adapter)",
        0x02e3 => "Xbox Elite controller (Series 1)",
        0x0b00 | 0x0b05 | 0x0b22 => "Xbox Elite controller Series 2",
        0x0b12 | 0x0b13 => "Xbox Series X|S controller",
        _ => "Xbox controller",
    }
}

#[cfg(not(windows))]
pub fn open(_kind: PadKind) -> Result<Controller, String> { Err("Xbox controllers are read through Windows APIs; this build can't reach them.".into()) }

#[cfg(windows)]
pub fn open(kind: PadKind) -> Result<Controller, String> { imp::open(kind) }

/// Which thread sends the Windows.Gaming.Input motor command: true = the window's own thread (the default, like
/// SDL), false = the controller's background thread (the v23/v24 way). A switch on the Haptics page flips it.
pub static ROUTE_UI: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Called every frame from the window's thread with [left motor, right motor, LT motor, RT motor].
#[cfg(windows)]
pub fn ui_vibrate(v: [u8; 4]) { imp::ui_vibrate(v) }
#[cfg(not(windows))]
pub fn ui_vibrate(_v: [u8; 4]) {}

/// What Windows did with the last motor command sent from the window's thread.
pub fn ui_note() -> String { UI_NOTE.lock().map(|s| s.clone()).unwrap_or_default() }
static UI_NOTE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Fill an InputState from one combined reading (shared by the Windows backend and the demo).
#[allow(clippy::too_many_arguments)]
pub fn apply(s: &mut InputState, lx: f32, ly: f32, rx: f32, ry: f32, lt: f32, rt: f32, btns: &[(Btn, bool)]) {
    let ax = |v: f32| (((v.clamp(-1.0, 1.0) + 1.0) * 0.5) * 255.0).round() as u8;
    // Pad Tester convention (DualSense): 0 = up / left
    s.lx = ax(lx); s.ly = ax(-ly); s.rx = ax(rx); s.ry = ax(-ry);
    s.l2 = (lt.clamp(0.0, 1.0) * 255.0).round() as u8;
    s.r2 = (rt.clamp(0.0, 1.0) * 255.0).round() as u8;
    s.buttons = [false; 23];
    for (b, on) in btns { if *on { s.buttons[b.idx()] = true; s.latched[b.idx()] = true; } }
    // the triggers have no click; count a firm pull (XInput's own threshold is 30/255) as the digital press
    s.buttons[Btn::L2.idx()] = s.l2 > 30;
    s.buttons[Btn::R2.idx()] = s.r2 > 30;
    if s.buttons[Btn::L2.idx()] { s.latched[Btn::L2.idx()] = true; }
    if s.buttons[Btn::R2.idx()] { s.latched[Btn::R2.idx()] = true; }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::dualsense::FeatureReq;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use windows::core::{w, PCSTR};
    use windows::Gaming::Input::{GameControllerButtonLabel, GameControllerSwitchPosition, Gamepad, GamepadButtons, GamepadVibration, RawGameController};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    /// GameInput (System32\GameInput.dll, the v0 API in Windows 10/11): the other Windows route to the trigger
    /// motors. Raw COM through the vtable layout of the Windows SDK's GameInput.h (10.0.26100).
    struct Gi { gi: *mut std::ffi::c_void, dev: *mut std::ffi::c_void, motors: u32, vid: u16, pid: u16 }
    unsafe impl Send for Gi {}
    type GiCreate = unsafe extern "system" fn(*mut *mut std::ffi::c_void) -> i32;
    unsafe fn vt(obj: *mut std::ffi::c_void, i: usize) -> *const std::ffi::c_void { unsafe { *(*(obj as *const *const *const std::ffi::c_void)).add(i) } }
    unsafe fn release(obj: *mut std::ffi::c_void) {
        if obj.is_null() { return; }
        let f: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 = unsafe { std::mem::transmute(vt(obj, 2)) };
        unsafe { f(obj); }
    }
    impl Gi {
        fn create() -> Result<Gi, String> {
            unsafe {
                let h = LoadLibraryW(w!("GameInput.dll")).map_err(|_| "GameInput.dll not found".to_string())?;
                let c = GetProcAddress(h, PCSTR(c"GameInputCreate".as_ptr() as *const u8)).ok_or("GameInputCreate missing")?;
                let c: GiCreate = std::mem::transmute(c);
                let mut gi = std::ptr::null_mut();
                let hr = c(&mut gi);
                if hr < 0 || gi.is_null() { return Err(format!("GameInputCreate failed (0x{:08X})", hr as u32)); }
                Ok(Gi { gi, dev: std::ptr::null_mut(), motors: 0, vid: 0, pid: 0 })
            }
        }
        /// Find the Xbox pad from its latest gamepad reading (GameInput only knows a device once it has sent input)
        fn find_device(&mut self) -> bool {
            if !self.dev.is_null() { return true; }
            unsafe {
                // IGameInput::GetCurrentReading (slot 4), GameInputKindGamepad
                let f: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *mut std::ffi::c_void, *mut *mut std::ffi::c_void) -> i32 = std::mem::transmute(vt(self.gi, 4));
                let mut rd = std::ptr::null_mut();
                if f(self.gi, 0x0004_0000, std::ptr::null_mut(), &mut rd) < 0 || rd.is_null() { return false; }
                // IGameInputReading::GetDevice (slot 6)
                let g: unsafe extern "system" fn(*mut std::ffi::c_void, *mut *mut std::ffi::c_void) = std::mem::transmute(vt(rd, 6));
                let mut dev = std::ptr::null_mut();
                g(rd, &mut dev);
                release(rd);
                if dev.is_null() { return false; }
                // IGameInputDevice::GetDeviceInfo (slot 3): vendor/product id and the rumble motors it reports
                let gi_info: unsafe extern "system" fn(*mut std::ffi::c_void) -> *const u8 = std::mem::transmute(vt(dev, 3));
                let info = gi_info(dev);
                if !info.is_null() {
                    let size = (info as *const u32).read_unaligned();
                    self.vid = (info.add(4) as *const u16).read_unaligned();
                    self.pid = (info.add(6) as *const u16).read_unaligned();
                    if size >= 112 { self.motors = (info.add(108) as *const u32).read_unaligned(); }
                }
                if self.vid != VID_MICROSOFT { release(dev); self.vid = 0; return false; }
                self.dev = dev;
                true
            }
        }
        fn rumble(&self, v: [u8; 4]) {
            if self.dev.is_null() { return; }
            let f = |b: u8| b as f32 / 255.0;
            // GameInputRumbleParams is low, high, left trigger, right trigger (SDK header). Tested on Ging's pads: the
            // Series X|S follows that order, but the Elite Series 2 takes the trigger pair first.
            let elite = matches!(self.pid, 0x0b00 | 0x0b05 | 0x0b22 | 0x02e3);
            let p: [f32; 4] = if elite { [f(v[2]), f(v[3]), f(v[0]), f(v[1])] } else { [f(v[0]), f(v[1]), f(v[2]), f(v[3])] };
            unsafe {
                // IGameInputDevice::SetRumbleState (slot 10)
                let s: unsafe extern "system" fn(*mut std::ffi::c_void, *const [f32; 4]) = std::mem::transmute(vt(self.dev, 10));
                s(self.dev, &p);
            }
        }
    }
    impl Drop for Gi {
        fn drop(&mut self) { unsafe { if !self.dev.is_null() { self.rumble([0; 4]); release(self.dev); } release(self.gi); } }
    }
    /// GameInput has the pad and is driving the motors (the WGI routes then stay quiet so they can't override it)
    static GI_ACTIVE: AtomicBool = AtomicBool::new(false);

    /// The attached WGI gamepad, shared so the window's thread can send vibration itself
    static SHARED_GP: Mutex<Option<Gamepad>> = Mutex::new(None);
    static UI_LAST: Mutex<Option<([u8; 4], Instant)>> = Mutex::new(None);

    pub fn ui_vibrate(v: [u8; 4]) {
        if !super::ROUTE_UI.load(Ordering::Relaxed) || GI_ACTIVE.load(Ordering::Relaxed) { return; }
        let Ok(gp) = SHARED_GP.lock() else { return };
        let Some(g) = gp.as_ref() else { return };
        let Ok(mut last) = UI_LAST.lock() else { return };
        // send on change, and every 250 ms while anything runs (Windows drops vibration on focus changes)
        let due = match *last { Some((lv, t)) => lv != v || (v != [0; 4] && t.elapsed() > Duration::from_millis(250)), None => v != [0; 4] };
        if !due { return; }
        *last = Some((v, Instant::now()));
        let f = |b: u8| b as f64 / 255.0;
        let r = g.SetVibration(GamepadVibration { LeftMotor: f(v[0]), RightMotor: f(v[1]), LeftTrigger: f(v[2]), RightTrigger: f(v[3]) });
        if v[2] != 0 || v[3] != 0 {
            let note = match r {
                Ok(()) if in_front() => "Trigger motors: sent through Windows.Gaming.Input from the window's thread".to_string(),
                Ok(()) => "Trigger motors: sent, but Windows holds them while this window isn't in front. Click this window.".into(),
                Err(e) => format!("Trigger motors: Windows.Gaming.Input refused the command ({e})"),
            };
            if let Ok(mut n) = super::UI_NOTE.lock() { *n = note; }
        }
    }

    #[repr(C)] #[derive(Clone, Copy, Default)]
    struct XGamepad { buttons: u16, lt: u8, rt: u8, lx: i16, ly: i16, rx: i16, ry: i16 }
    #[repr(C)] #[derive(Clone, Copy, Default)]
    struct XState { packet: u32, pad: XGamepad }
    #[repr(C)] #[derive(Clone, Copy, Default)]
    struct XVibration { l: u16, r: u16 }
    #[repr(C)] #[derive(Clone, Copy, Default)]
    struct XBattery { kind: u8, level: u8 }
    #[repr(C)] #[derive(Clone, Copy, Default)]
    struct XCapsEx { kind: u8, sub: u8, flags: u16, pad: XGamepad, vib: XVibration, vid: u16, pid: u16, ver: u16, _a: u16, _b: u32 }

    type GetState = unsafe extern "system" fn(u32, *mut XState) -> u32;
    type SetState = unsafe extern "system" fn(u32, *mut XVibration) -> u32;
    type GetBattery = unsafe extern "system" fn(u32, u8, *mut XBattery) -> u32;
    type GetCapsEx = unsafe extern "system" fn(u32, u32, u32, *mut XCapsEx) -> u32;

    #[derive(Clone, Copy)]
    struct XInput { get: GetState, set: SetState, battery: Option<GetBattery>, caps_ex: Option<GetCapsEx> }

    fn xinput() -> Option<XInput> {
        unsafe {
            let h = LoadLibraryW(w!("xinput1_4.dll")).ok()?;
            let ord = |n: usize| PCSTR(n as *const u8);
            let get = GetProcAddress(h, ord(100)).or_else(|| GetProcAddress(h, PCSTR(c"XInputGetState".as_ptr() as *const u8)))?;
            let set = GetProcAddress(h, PCSTR(c"XInputSetState".as_ptr() as *const u8))?;
            let battery = GetProcAddress(h, PCSTR(c"XInputGetBatteryInformation".as_ptr() as *const u8));
            let caps_ex = GetProcAddress(h, ord(108));
            Some(XInput {
                get: std::mem::transmute::<_, GetState>(get),
                set: std::mem::transmute::<_, SetState>(set),
                battery: battery.map(|f| std::mem::transmute::<_, GetBattery>(f)),
                caps_ex: caps_ex.map(|f| std::mem::transmute::<_, GetCapsEx>(f)),
            })
        }
    }

    fn slot_pid(x: &XInput, i: u32) -> Option<u16> {
        let f = x.caps_ex?;
        let mut c = XCapsEx::default();
        (unsafe { f(1, i, 0, &mut c) } == 0).then_some(c.pid)
    }

    /// First connected XInput slot, preferring one whose product id matches the WGI controller (so input, rumble
    /// and paddles come from the same pad when several are plugged in, or a virtual pad from Steam/DS4Windows exists).
    fn first_xinput_slot(x: &XInput, want_pid: u16) -> Option<u32> {
        let live: Vec<u32> = (0..4u32).filter(|&i| { let mut st = XState::default(); unsafe { (x.get)(i, &mut st) == 0 } }).collect();
        if want_pid != 0 { if let Some(&i) = live.iter().find(|&&i| slot_pid(x, i) == Some(want_pid)) { return Some(i); } }
        // otherwise prefer a genuine Microsoft pad over virtual ones
        live.iter().copied().find(|&i| matches!(slot_pid(x, i), Some(p) if super::family(p).is_some())).or(live.first().copied())
    }

    fn first_gamepad() -> Option<Gamepad> {
        let v = Gamepad::Gamepads().ok()?;
        if v.Size().unwrap_or(0) > 0 { v.GetAt(0).ok() } else { None }
    }

    /// Scans where WGI's list was empty while XInput had a pad: WGI fills its list a moment after first use, so
    /// only fall back to XInput-only after a few tries.
    static WGI_EMPTY_SCANS: AtomicU32 = AtomicU32::new(0);

    pub fn open(kind: PadKind) -> Result<Controller, String> {
        let x = xinput();
        let gp = first_gamepad();
        let gp_pid = gp.as_ref().and_then(|g| RawGameController::FromGameController(g).ok()).and_then(|r| r.HardwareProductId().ok()).unwrap_or(0);
        let slot = x.as_ref().and_then(|x| first_xinput_slot(x, gp_pid));
        if gp.is_none() {
            if slot.is_none() { WGI_EMPTY_SCANS.store(0, Ordering::Relaxed); return Err(not_found(kind)); }
            if WGI_EMPTY_SCANS.fetch_add(1, Ordering::Relaxed) < 2 { return Err("Xbox controller found, reading its details...".into()); }
        }
        WGI_EMPTY_SCANS.store(0, Ordering::Relaxed);
        let raw = gp.as_ref().and_then(|g| RawGameController::FromGameController(g).ok());
        let mut pid = raw.as_ref().and_then(|r| r.HardwareProductId().ok()).unwrap_or(0);
        if pid == 0 {
            if let (Some(x), Some(s)) = (x.as_ref(), slot) {
                if let Some(f) = x.caps_ex { let mut c = XCapsEx::default(); if unsafe { f(1, s, 0, &mut c) } == 0 && c.vid == VID_MICROSOFT { pid = c.pid; } }
            }
        }
        let wireless = gp.as_ref().and_then(|g| g.IsWireless().ok()).unwrap_or(false);
        // the raw view's Share button, if Windows labels one
        let share_idx = raw.as_ref().and_then(share_button);
        // Every Xbox pad reads the same through Windows, so any one works under whichever Xbox card was picked.
        // The card picked wins: product ids overlap between families (Bluetooth, wireless adapter, firmware
        // updates), so the id only names the model when it agrees with the card.
        let detected = super::family(pid);
        let mut name = if pid != 0 && detected == Some(kind) { super::model_name(pid).to_string() } else { kind.name().to_string() };
        if let Some(r) = raw.as_ref() { if let Ok(d) = r.DisplayName() { let d = d.to_string(); if !d.is_empty() && pid == 0 { name = d; } } }
        let info = DeviceInfo {
            name, kind, edge: false, bluetooth: wireless,
            hardware: if pid != 0 { Some(format!("VID 045E · PID {pid:04X}")) } else { None },
            path: format!("xbox:{}", slot.map(|s| s.to_string()).unwrap_or_else(|| "wgi".into())),
            // Share is countable when the raw view has it, over Bluetooth (HID report), or once WGI attaches late
            share: share_idx.is_some() || wireless || gp.is_none(), wgi: gp.is_some(),
            ..Default::default()
        };
        let input = Arc::new(Mutex::new(InputState { connected: true, kind, full_reports: true, ext_api: gp.is_some(), ..Default::default() }));
        let (tx, rx) = channel::<Vec<u8>>();
        let (ftx, frx) = channel::<FeatureReq>();
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (input, stop) = (input.clone(), stop.clone());
            std::thread::Builder::new().name("xbox-io".into())
                .spawn(move || io_thread(x, slot, gp, raw, share_idx, input, rx, frx, stop))
                .map_err(|e| e.to_string())?
        };
        Ok(Controller::from_parts(info, input, tx, ftx, stop, thread))
    }

    /// The raw view's Share button: the one Windows labels Share, else the first button without a standard Xbox label
    /// (Series X|S pads report Share as an extra, unlabelled button on some Windows builds).
    fn share_button(r: &RawGameController) -> Option<i32> {
        let n = r.ButtonCount().ok()?;
        let label = |i: i32| r.GetButtonLabel(i).unwrap_or(GameControllerButtonLabel::None);
        if let Some(i) = (0..n).find(|&i| label(i) == GameControllerButtonLabel::Share) { return Some(i); }
        // standard Xbox labels are XboxBack (1) .. XboxPaddle4 (22)
        (0..n).find(|&i| { let l = label(i).0; !(1..=22).contains(&l) })
    }

    /// Bluetooth product ids: over Bluetooth an Xbox pad is a plain HID device that hidapi can open
    const BT_PIDS: [u16; 6] = [0x02e0, 0x02fd, 0x0b05, 0x0b13, 0x0b20, 0x0b22];

    fn open_bt_hid() -> Option<hidapi::HidDevice> {
        let api = hidapi::HidApi::new().ok()?;
        let d = api.device_list().find(|d| d.vendor_id() == VID_MICROSOFT && BT_PIDS.contains(&d.product_id()) && d.usage_page() == 1 && d.usage() == 5)?;
        let dev = d.open_device(&api).ok()?;
        let _ = dev.set_blocking_mode(false);
        Some(dev)
    }

    /// This app's window is the foreground window (Windows only delivers gamepad vibration to that app)
    fn in_front() -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        let mut pid = 0u32;
        unsafe { let h = GetForegroundWindow(); if h.0.is_null() { return false; } GetWindowThreadProcessId(h, Some(&mut pid)); }
        pid == std::process::id()
    }

    fn not_found(kind: PadKind) -> String {
        format!("No {} found. Plug it in with a USB data cable, or pair it over Bluetooth or the Xbox Wireless Adapter.", kind.name())
    }

    #[allow(clippy::too_many_arguments)]
    fn io_thread(x: Option<XInput>, mut slot: Option<u32>, mut gp: Option<Gamepad>, mut raw: Option<RawGameController>, mut share_idx: Option<i32>,
                 input: Arc<Mutex<InputState>>, rx: Receiver<Vec<u8>>, frx: Receiver<FeatureReq>, stop: Arc<AtomicBool>) {
        let mut last_attach = Instant::now();
        let (mut nb, mut ns, mut na) = raw.as_ref().map(|r| (r.ButtonCount().unwrap_or(0).max(0) as usize, r.SwitchCount().unwrap_or(0).max(0) as usize, r.AxisCount().unwrap_or(0).max(0) as usize)).unwrap_or((0, 0, 0));
        let mut rb = vec![false; nb];
        let mut rs = vec![GameControllerSwitchPosition::Center; ns];
        let mut ra = vec![0f64; na];
        let _ = (&mut nb, &mut ns, &mut na);
        let mut count_t0 = Instant::now();
        let mut count = 0u32;
        let mut last_battery = Instant::now() - Duration::from_secs(10);
        let mut last_presence = Instant::now();
        let mut last_vib: Option<[u8; 4]> = None;
        let mut vib_sent = Instant::now();
        let mut misses = 0u32;
        if let (Some(g), Ok(mut sg)) = (gp.as_ref(), SHARED_GP.lock()) { *sg = Some(g.clone()); }
        let mut gi: Option<Gi> = None;
        let mut gi_err = String::new();
        let mut gi_try = Instant::now() - Duration::from_secs(10);
        // Bluetooth: the pad's own HID interface, for Share and the trigger motors
        let mut bt: Option<hidapi::HidDevice> = None;
        let mut bt_try = Instant::now() - Duration::from_secs(10);
        let mut bt_share = false;
        let mut share_ok: Option<bool> = None; // raw Share candidate held down at connect = not a real button, ignore it
        while !stop.load(Ordering::Relaxed) {
            if gi.as_ref().map(|g| g.dev.is_null()).unwrap_or(true) && gi_try.elapsed() > Duration::from_millis(500) {
                gi_try = Instant::now();
                if gi.is_none() { match Gi::create() { Ok(g) => gi = Some(g), Err(e) => gi_err = e } }
                if let Some(g) = gi.as_mut() {
                    if g.find_device() {
                        GI_ACTIVE.store(true, Ordering::Relaxed);
                        // the window-thread WGI route must stop its own vibration or it would fight GameInput
                        if let Ok(sg) = SHARED_GP.lock() { if let Some(w) = sg.as_ref() { let _ = w.SetVibration(GamepadVibration::default()); } }
                        vib_sent = Instant::now() - Duration::from_secs(1);
                    }
                }
                if gi.is_none() || gi.as_ref().map(|g| g.dev.is_null()).unwrap_or(true) {
                    if let Ok(mut s) = input.lock() { if s.vib_note.is_empty() && !gi_err.is_empty() { s.vib_note = format!("GameInput: {gi_err}"); } }
                }
            }
            let wireless = gp.as_ref().and_then(|g| g.IsWireless().ok()).unwrap_or(false);
            if bt.is_none() && wireless && bt_try.elapsed() > Duration::from_secs(3) { bt_try = Instant::now(); bt = open_bt_hid(); }
            if let Some(d) = bt.as_ref() {
                let mut buf = [0u8; 64];
                let mut gone = false;
                loop {
                    match d.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => { if buf[0] == 0x01 && n >= 17 { bt_share = buf[16] & 0x01 != 0; } }
                        Err(_) => { gone = true; break; }
                    }
                }
                if gone { bt = None; bt_share = false; }
            }
            // Windows.Gaming.Input often fills its list a moment after XInput sees the pad: attach it late
            if gp.is_none() && last_attach.elapsed() > Duration::from_secs(1) {
                last_attach = Instant::now();
                if let Some(g) = first_gamepad() {
                    raw = RawGameController::FromGameController(&g).ok();
                    if let Some(r) = raw.as_ref() {
                        nb = r.ButtonCount().unwrap_or(0).max(0) as usize; ns = r.SwitchCount().unwrap_or(0).max(0) as usize; na = r.AxisCount().unwrap_or(0).max(0) as usize;
                        rb = vec![false; nb]; rs = vec![GameControllerSwitchPosition::Center; ns]; ra = vec![0f64; na];
                        share_idx = share_button(r);
                    }
                    if let Ok(mut sg) = SHARED_GP.lock() { *sg = Some(g.clone()); }
                    gp = Some(g);
                    if let Ok(mut s) = input.lock() { s.ext_api = true; }
                    vib_sent = Instant::now() - Duration::from_secs(1);
                }
            }
            // outputs: keep only the newest motor state; WGI vibration is re-sent every 250 ms because Windows drops
            // it whenever the window loses and regains focus
            while let Ok(v) = rx.try_recv() { if v.len() >= 4 { last_vib = Some([v[0], v[1], v[2], v[3]]); vib_sent = Instant::now() - Duration::from_secs(1); } }
            if let Some(v) = last_vib {
                if vib_sent.elapsed() > Duration::from_millis(250) {
                    vib_sent = Instant::now();
                    let f = |b: u8| b as f64 / 255.0;
                    let triggers = v[2] != 0 || v[3] != 0;
                    let front = in_front();
                    let mut note = String::new();
                    let ui_route = super::ROUTE_UI.load(Ordering::Relaxed);
                    if gi.as_ref().map(|g| !g.dev.is_null()).unwrap_or(false) {
                        let g = gi.as_ref().unwrap();
                        g.rumble(v);
                        let has_trig = g.motors & 0x0C != 0;
                        note = format!("Trigger motors: sent through GameInput (pad {:04X}:{:04X}, {})", g.vid, g.pid,
                            if has_trig { "reports trigger motors" } else { "Windows says this pad has no trigger motors" });
                    } else if gp.is_some() && ui_route {
                        // the window's thread sends it (ui_vibrate)
                    } else if let Some(g) = gp.as_ref() {
                        // Windows.Gaming.Input is the only Windows route to the trigger motors. Once it is attached, every
                        // motor goes through it alone: an XInput rumble from the same app takes the motors over and
                        // silences the trigger motors (so the main rumble now also pauses when this window isn't in front)
                        let r = g.SetVibration(GamepadVibration { LeftMotor: f(v[0]), RightMotor: f(v[1]), LeftTrigger: f(v[2]), RightTrigger: f(v[3]) });
                        note = match r {
                            Ok(()) if front => "Trigger motors: sent through Windows.Gaming.Input".into(),
                            Ok(()) => "Trigger motors: sent, but Windows holds them while this window isn't in front. Click this window.".into(),
                            Err(e) => format!("Trigger motors: Windows.Gaming.Input refused the command ({e})"),
                        };
                    } else if let (Some(x), Some(s)) = (x.as_ref(), slot) {
                        let mut xv = XVibration { l: v[0] as u16 * 257, r: v[1] as u16 * 257 }; unsafe { (x.set)(s, &mut xv); }
                        if triggers { note = "Trigger motors: Windows.Gaming.Input isn't attached, and XInput has no trigger motors".into(); }
                    }
                    // Bluetooth: the same four motors straight to the pad (levels 0-100, as SDL sends them)
                    if let Some(d) = bt.as_ref() {
                        let m = |b: u8| (b as u16 * 100 / 255) as u8;
                        let r = d.write(&[0x03, 0x0F, m(v[2]), m(v[3]), m(v[0]), m(v[1]), 0xFF, 0x00, 0xEB]);
                        note += match r { Ok(_) => " · also sent over Bluetooth", Err(_) => " · Bluetooth direct send refused" };
                    }
                    if triggers || v == [0; 4] { if let Ok(mut s) = input.lock() { if triggers { s.vib_note = note; } } }
                    if v == [0; 4] { last_vib = None; }
                }
            }
            while let Ok(req) = frx.try_recv() { let _ = req.reply.send(Err("Xbox controllers don't accept configuration commands from a PC app".into())); }

            // inputs
            let xs = match (x.as_ref(), slot) {
                (Some(x), Some(s)) => { let mut st = XState::default(); if unsafe { (x.get)(s, &mut st) } == 0 { Some(st) } else { None } }
                _ => None,
            };
            let wr = gp.as_ref().and_then(|g| g.GetCurrentReading().ok());
            if xs.is_none() && slot.is_some() {
                // the pad may have moved to another XInput slot (reconnects)
                let want = raw.as_ref().and_then(|r| r.HardwareProductId().ok()).unwrap_or(0);
                slot = x.as_ref().and_then(|x| first_xinput_slot(x, want));
            }
            let raw_share = match (raw.as_ref(), share_idx) {
                (Some(r), Some(i)) if r.GetCurrentReading(&mut rb, &mut rs, &mut ra).is_ok() => rb.get(i as usize).copied().unwrap_or(false),
                _ => false,
            };
            if share_idx.is_some() && share_ok.is_none() { share_ok = Some(!raw_share); }
            let share = (raw_share && share_ok == Some(true)) || bt_share;
            // presence: XInput says not connected and (if WGI is used) the pad left the WGI list
            if last_presence.elapsed() > Duration::from_millis(700) {
                last_presence = Instant::now();
                let in_wgi = gp.as_ref().map(|g| Gamepad::Gamepads().ok().map(|v| { let mut ix = 0u32; v.IndexOf(g, &mut ix).unwrap_or(true) }).unwrap_or(true));
                let gone = match (in_wgi, xs.is_some()) { (Some(false), false) => true, (None, false) => true, _ => false };
                misses = if gone { misses + 1 } else { 0 };
                if misses >= 2 { if let Ok(mut s) = input.lock() { s.connected = false; } return; }
            }
            if let Ok(mut s) = input.lock() {
                let wb = wr.map(|r| r.Buttons).unwrap_or(GamepadButtons::None);
                let has = |b: GamepadButtons| wb.contains(b);
                let (lx, ly, rx_, ry, lt, rt, xb) = if let Some(st) = xs {
                    let n = |v: i16| if v < 0 { v as f32 / 32768.0 } else { v as f32 / 32767.0 };
                    (n(st.pad.lx), n(st.pad.ly), n(st.pad.rx), n(st.pad.ry), st.pad.lt as f32 / 255.0, st.pad.rt as f32 / 255.0, st.pad.buttons)
                } else if let Some(r) = wr {
                    // WGI only (no XInput slot): map its buttons into XInput's layout
                    let mut xb = 0u16;
                    for (g, bit) in [(GamepadButtons::DPadUp, 0x1), (GamepadButtons::DPadDown, 0x2), (GamepadButtons::DPadLeft, 0x4), (GamepadButtons::DPadRight, 0x8),
                        (GamepadButtons::Menu, 0x10), (GamepadButtons::View, 0x20), (GamepadButtons::LeftThumbstick, 0x40), (GamepadButtons::RightThumbstick, 0x80),
                        (GamepadButtons::LeftShoulder, 0x100), (GamepadButtons::RightShoulder, 0x200), (GamepadButtons::A, 0x1000), (GamepadButtons::B, 0x2000),
                        (GamepadButtons::X, 0x4000), (GamepadButtons::Y, 0x8000)] { if has(g) { xb |= bit; } }
                    (r.LeftThumbstickX as f32, r.LeftThumbstickY as f32, r.RightThumbstickX as f32, r.RightThumbstickY as f32, r.LeftTrigger as f32, r.RightTrigger as f32, xb)
                } else { (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0) };
                let xh = |bit: u16| xb & bit != 0;
                let btns = [
                    (Btn::Up, xh(0x1)), (Btn::Down, xh(0x2)), (Btn::Left, xh(0x4)), (Btn::Right, xh(0x8)),
                    (Btn::Options, xh(0x10)), (Btn::Create, xh(0x20)), (Btn::L3, xh(0x40)), (Btn::R3, xh(0x80)),
                    (Btn::L1, xh(0x100)), (Btn::R1, xh(0x200)), (Btn::Ps, xh(0x400)),
                    (Btn::Cross, xh(0x1000)), (Btn::Circle, xh(0x2000)), (Btn::Square, xh(0x4000)), (Btn::Triangle, xh(0x8000)),
                    (Btn::Mute, share),
                    // Elite paddles: P1 upper right, P2 lower right, P3 upper left, P4 lower left
                    (Btn::BackR, has(GamepadButtons::Paddle1)), (Btn::FnR, has(GamepadButtons::Paddle2)),
                    (Btn::BackL, has(GamepadButtons::Paddle3)), (Btn::FnL, has(GamepadButtons::Paddle4)),
                ];
                super::apply(&mut s, lx, ly, rx_, ry, lt, rt, &btns);
                s.report_count += 1;
                s.seq = s.seq.wrapping_add(1);
                let mut raw_bytes = Vec::with_capacity(20);
                if let Some(st) = xs {
                    raw_bytes.extend_from_slice(&st.packet.to_le_bytes());
                    raw_bytes.extend_from_slice(&st.pad.buttons.to_le_bytes());
                    raw_bytes.push(st.pad.lt); raw_bytes.push(st.pad.rt);
                    for v in [st.pad.lx, st.pad.ly, st.pad.rx, st.pad.ry] { raw_bytes.extend_from_slice(&v.to_le_bytes()); }
                }
                raw_bytes.extend_from_slice(&wb.0.to_le_bytes());
                s.raw = raw_bytes;
                count += 1;
                if count_t0.elapsed() >= Duration::from_secs(1) {
                    s.report_rate = (count as f32 / count_t0.elapsed().as_secs_f32()).round() as u32;
                    count = 0; count_t0 = Instant::now();
                }
                if last_battery.elapsed() > Duration::from_secs(2) {
                    last_battery = Instant::now();
                    battery(&mut s, gp.as_ref(), x.as_ref(), slot);
                    let hs = gp.as_ref().map(|g| g.Headset().is_ok()).unwrap_or(false);
                    s.headphones = hs; s.headset_mic = hs;
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        // stop motors on the way out
        if let Ok(mut sg) = SHARED_GP.lock() { *sg = None; }
        GI_ACTIVE.store(false, Ordering::Relaxed);
        drop(gi);
        if let Ok(mut l) = UI_LAST.lock() { *l = None; }
        if let Some(g) = gp.as_ref() { let _ = g.SetVibration(GamepadVibration::default()); }
        if let (Some(x), Some(s)) = (x.as_ref(), slot) { let mut v = XVibration::default(); unsafe { (x.set)(s, &mut v); } }
        if let Some(d) = bt.as_ref() { let _ = d.write(&[0x03, 0x0F, 0, 0, 0, 0, 0, 0, 0]); }
    }

    fn battery(s: &mut InputState, gp: Option<&Gamepad>, x: Option<&XInput>, slot: Option<u32>) {
        use windows::System::Power::BatteryStatus;
        if let Some(rep) = gp.and_then(|g| g.TryGetBatteryReport().ok()) {
            let full = rep.FullChargeCapacityInMilliwattHours().ok().and_then(|r| r.Value().ok());
            let rem = rep.RemainingCapacityInMilliwattHours().ok().and_then(|r| r.Value().ok());
            let st = rep.Status().unwrap_or(BatteryStatus::NotPresent);
            s.charging = st == BatteryStatus::Charging;
            s.battery_status = match st {
                BatteryStatus::Charging => "Charging",
                BatteryStatus::Discharging => "On battery",
                BatteryStatus::Idle => "Full / idle",
                _ => "No battery (powered by USB)",
            };
            if let (Some(f), Some(r)) = (full, rem) {
                if f > 0 { s.battery_level = ((r as f32 / f as f32) * 100.0).round().clamp(0.0, 100.0) as u8; s.battery_valid = true; return; }
            }
            if st == BatteryStatus::NotPresent { s.battery_valid = false; return; }
        }
        // XInput only reports four coarse levels
        if let (Some(f), Some(sl)) = (x.and_then(|x| x.battery), slot) {
            let mut b = XBattery::default();
            if unsafe { f(sl, 0, &mut b) } == 0 {
                match b.kind {
                    1 => { s.battery_status = "Wired (no battery level)"; s.battery_valid = false; }
                    0 => { s.battery_status = "Unknown"; s.battery_valid = false; }
                    _ => {
                        s.battery_level = [5u8, 30, 65, 100][b.level.min(3) as usize];
                        s.battery_status = ["Empty (approx.)", "Low (approx.)", "Medium (approx.)", "Full (approx.)"][b.level.min(3) as usize];
                        s.battery_valid = true;
                    }
                }
            }
        }
    }
}
