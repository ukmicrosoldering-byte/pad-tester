#![cfg_attr(windows, windows_subsystem = "windows")]
//! Pad Tester for PC: a DualSense / DualSense Edge test station.

#[cfg(any(windows, target_os = "macos"))]
mod audio;
#[cfg(not(any(windows, target_os = "macos")))]
#[path = "audio_stub.rs"]
mod audio;
mod calib;
mod dualsense;
mod geom;
mod model;
mod orientation;
mod tests;
mod ui;
mod xbox;
#[cfg(windows)]
mod winclip;
mod shortcut;
mod switchpro;
mod contact;

use dualsense::{Btn, Controller, InputState, OutState, TriggerEffect};
use eframe::egui;
use model::{RenderParams, Scene3D, View};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tests::{Status, TestId, Tests};

thread_local! {
    static SCENE: RefCell<Option<Scene3D>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen { Splash(Instant), Select, Tester, Contact }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab { Overview, Buttons, Sticks, Triggers, Touchpad, Motion, Haptics, Lights, Audio, Calibrate, Report, Raw }

impl Tab {
    pub const ALL: [Tab; 12] = [Tab::Overview, Tab::Buttons, Tab::Sticks, Tab::Triggers, Tab::Touchpad, Tab::Motion, Tab::Haptics, Tab::Lights, Tab::Audio, Tab::Calibrate, Tab::Report, Tab::Raw];
    pub fn label(self) -> &'static str {
        match self {
            Tab::Overview => "Overview", Tab::Buttons => "Buttons", Tab::Sticks => "Sticks", Tab::Triggers => "Triggers",
            Tab::Touchpad => "Touchpad", Tab::Motion => "Motion", Tab::Haptics => "Haptics", Tab::Lights => "Lights",
            Tab::Audio => "Audio", Tab::Calibrate => "Calibrate", Tab::Report => "Report", Tab::Raw => "Raw data",
        }
    }
    /// Xbox: the Haptics page holds the rumble and impulse-trigger motors, the Audio page the headset.
    pub fn label_for(self, kind: dualsense::PadKind) -> &'static str {
        match (kind.xbox(), self) {
            (true, Tab::Haptics) => "Rumble", (true, Tab::Audio) => "Headset",
            (false, Tab::Haptics) if kind.switch() => "HD Rumble",
            _ => self.label(),
        }
    }
    /// Pages that exist for a controller family (Xbox pads have no touchpad, motion sensors or lights to drive,
    /// and do not accept calibration commands).
    pub fn shown(kind: dualsense::PadKind) -> Vec<Tab> {
        Tab::ALL.iter().copied().filter(|t| {
            if kind.xbox() { return !matches!(t, Tab::Touchpad | Tab::Motion | Tab::Lights | Tab::Calibrate); }
            // Switch Pro: no touchpad or audio, and stick calibration is done from a Switch console
            if kind.switch() { return !matches!(t, Tab::Touchpad | Tab::Audio | Tab::Calibrate); }
            true
        }).collect()
    }
}

/// Guided "test everything" run: one test at a time, Pass / Fail / Skip, summary at the end.
pub struct Wizard {
    pub step: usize,
    pub finished: bool,
    /// when the current step passed automatically (advance shortly after, so the user sees it)
    pub auto_passed_at: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CalStep { Idle, Countdown(Instant), Center { n: usize }, Range }

pub struct CalState {
    pub step: CalStep,
    pub four_step: bool,
    pub permanent: bool,
    pub confirm_permanent: bool,
    /// a permanent calibration finished but storage has not been locked (saved) yet
    pub unsaved: bool,
    pub log: Vec<String>,
    pub msg: String,
    pub ok: bool,
    /// circularity error % and centre offset per stick, measured before the last calibration
    pub before: [(Option<f32>, Option<f32>); 2],
    pub nvs: String,
    pub done_kind: &'static str,
    /// when the last sample was taken (brief on-screen confirmation)
    pub flash: Option<Instant>,
    /// stick measurements taken just before the last calibration (for the before/after view)
    pub before_sticks: Vec<StickTest>,
    /// Calibrate page: show before/after for the left [0] or right [1] stick instead of the live view
    pub cmp: [bool; 2],
}

impl Default for CalState {
    fn default() -> Self { Self { step: CalStep::Idle, four_step: false, permanent: true, confirm_permanent: false, unsaved: false, log: vec![], msg: String::new(), ok: false, before: [(None, None); 2], nvs: String::new(), done_kind: "", flash: None, before_sticks: vec![], cmp: [false; 2] } }
}

#[derive(Clone)]
pub struct StickTest {
    pub buckets: [f32; 72],
    pub trace: VecDeque<(f32, f32)>,
    pub center_samples: Vec<(f32, f32)>,
    pub measuring_since: Option<Instant>,
    pub center: Option<(f32, f32, f32)>, // dx, dy, noise
    /// automatic centre capture: samples while the stick is released and still
    pub rest: Vec<(f32, f32)>,
    pub rest_since: Option<Instant>,
    pub raw_min: (f32, f32),
    pub raw_max: (f32, f32),
    /// "Measure drift" length in seconds (5 / 10 / 15 / 30)
    pub measure_secs: f32,
    /// detailed result of the last timed drift measurement
    pub drift: Option<DriftReport>,
}

/// A timed hands-off drift measurement (stick units: -1..1 on each axis).
#[derive(Clone, Debug)]
pub struct DriftReport {
    pub secs: f32,
    pub samples: usize,
    pub mean: (f32, f32),
    /// distance of the average rest position from dead centre
    pub offset: f32,
    /// RMS jitter around the average
    pub noise: f32,
    /// furthest single reading from the average
    pub peak: f32,
    /// how far the average moved from the first second to the last (slow creep)
    pub creep: f32,
    pub x_range: (f32, f32),
    pub y_range: (f32, f32),
}

impl Default for StickTest {
    fn default() -> Self { Self { buckets: [0.0; 72], trace: VecDeque::new(), center_samples: vec![], measuring_since: None, center: None, rest: vec![], rest_since: None, raw_min: (0.0, 0.0), raw_max: (0.0, 0.0), measure_secs: 5.0, drift: None } }
}

impl StickTest {
    pub fn feed(&mut self, x: f32, y: f32) {
        let r = (x * x + y * y).sqrt();
        if r > 0.35 {
            let a = y.atan2(x);
            let i = (((a + std::f32::consts::PI) / std::f32::consts::TAU) * 72.0) as usize % 72;
            self.buckets[i] = self.buckets[i].max(r);
        }
        self.raw_min = (self.raw_min.0.min(x), self.raw_min.1.min(y));
        self.raw_max = (self.raw_max.0.max(x), self.raw_max.1.max(y));
        // automatic drift measurement: whenever the stick sits released for 1 s, record centre offset and noise
        if r < 0.2 && self.measuring_since.is_none() {
            // only the released zone gates the sample window, so a noisy stick still gets measured (and fails)
            let t0 = *self.rest_since.get_or_insert_with(Instant::now);
            // skip the first 150 ms of each rest window so the stick's return swing is not counted as noise
            if t0.elapsed() > Duration::from_millis(150) { self.rest.push((x, y)); }
            if t0.elapsed() > Duration::from_millis(1150) && self.rest.len() > 50 {
                let n = self.rest.len() as f32;
                let mx = self.rest.iter().map(|p| p.0).sum::<f32>() / n;
                let my = self.rest.iter().map(|p| p.1).sum::<f32>() / n;
                let noise = self.rest.iter().map(|p| (p.0 - mx).powi(2) + (p.1 - my).powi(2)).sum::<f32>(); let noise = (noise / n).sqrt(); // RMS
                self.center = Some((mx, my, noise));
                self.rest.clear(); self.rest_since = None;
            }
        } else { self.rest.clear(); self.rest_since = None; }
        self.trace.push_back((x, y));
        while self.trace.len() > 400 { self.trace.pop_front(); }
        if let Some(t0) = self.measuring_since {
            self.center_samples.push((x, y));
            if t0.elapsed().as_secs_f32() > self.measure_secs.max(1.0) {
                let v = &self.center_samples;
                let n = v.len().max(1) as f32;
                let mx = v.iter().map(|p| p.0).sum::<f32>() / n;
                let my = v.iter().map(|p| p.1).sum::<f32>() / n;
                let noise = v.iter().map(|p| (p.0 - mx).powi(2) + (p.1 - my).powi(2)).sum::<f32>(); let noise = (noise / n).sqrt(); // RMS
                let peak = v.iter().map(|p| ((p.0 - mx).powi(2) + (p.1 - my).powi(2)).sqrt()).fold(0.0, f32::max);
                // creep: mean of the first fifth against the last fifth of the window
                let k = (v.len() / 5).max(1);
                let avg = |s: &[(f32, f32)]| { let m = s.len().max(1) as f32; (s.iter().map(|p| p.0).sum::<f32>() / m, s.iter().map(|p| p.1).sum::<f32>() / m) };
                let (a, b) = (avg(&v[..k.min(v.len())]), avg(&v[v.len().saturating_sub(k)..]));
                let creep = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
                let rng = |f: fn(&(f32, f32)) -> f32| (v.iter().map(f).fold(f32::MAX, f32::min), v.iter().map(f).fold(f32::MIN, f32::max));
                self.drift = Some(DriftReport { secs: self.measure_secs, samples: v.len(), mean: (mx, my), offset: (mx * mx + my * my).sqrt(), noise, peak, creep,
                    x_range: rng(|p| p.0), y_range: rng(|p| p.1) });
                self.center = Some((mx, my, noise));
                self.measuring_since = None;
                self.center_samples.clear();
            }
        }
    }
    pub fn coverage(&self) -> f32 { self.buckets.iter().filter(|&&r| r > 0.7).count() as f32 / 72.0 }
    pub fn circularity_error(&self) -> Option<f32> {
        let v: Vec<f32> = self.buckets.iter().copied().filter(|&r| r > 0.7).collect();
        if v.len() < 8 { return None; }
        // DualSense sticks reach the square's corners a bit; compare with the outer circle
        // RMS deviation from the ideal outer circle (a DualSense reaches slightly past r=1 toward the corners)
        Some((v.iter().map(|r| (r.min(1.42) - 1.0).powi(2)).sum::<f32>() / v.len() as f32).sqrt() * 100.0)
    }
    /// Lowest maximum reach in any 5-degree sector (a dead spot shows here)
    pub fn weakest(&self) -> f32 { let v = self.buckets.iter().copied().filter(|&r| r > 0.7).fold(f32::MAX, f32::min); if v == f32::MAX { 0.0 } else { v } }
    pub fn passed(&self) -> bool {
        self.coverage() >= 0.95
            && self.weakest() >= 0.9
            && self.circularity_error().map(|e| e < 12.0).unwrap_or(false)
            && self.center.map(|(x, y, n)| (x * x + y * y).sqrt() < 0.06 && n < 0.03).unwrap_or(false)
    }
}

pub struct TouchTest {
    pub grid: [[bool; 16]; 8],
    pub trails: [VecDeque<(f32, f32)>; 2],
    pub two_finger: bool,
    pub click: bool,
}
impl Default for TouchTest {
    fn default() -> Self { Self { grid: [[false; 16]; 8], trails: [VecDeque::new(), VecDeque::new()], two_finger: false, click: false } }
}
impl TouchTest {
    pub fn coverage(&self) -> f32 { self.grid.iter().flatten().filter(|&&b| b).count() as f32 / 128.0 }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RumblePattern { None, Left, Right, Ramp, Heartbeat, Alternate, TrigLeft, TrigRight, TrigBoth, TrigRamp, TrigAlternate }

pub struct App {
    pub api: Option<hidapi::HidApi>,
    pub ctrl: Option<Controller>,
    pub last_scan: Instant,
    pub conn_msg: String,
    pub snap: InputState,
    pub view: View,
    pub user_yaw: f32,
    pub user_pitch: f32,
    pub zoom: f32,
    pub tab: Tab,
    pub tests: Tests,
    pub btn_seen: [bool; 23],
    pub sticks: [StickTest; 2],
    pub trig_min: [u8; 2],
    pub trig_max: [u8; 2],
    pub trig_digital: [bool; 2],
    pub trig_effect: [TriggerEffect; 2],
    pub trig_params: [[u8; 3]; 2],
    pub trig_mode: [usize; 2],
    pub touch: TouchTest,
    pub hist: VecDeque<([f32; 3], [f32; 3])>,
    pub gyro_peak: [f32; 3],
    pub accel_rest_ok: bool,
    /// gyro axis seen turning both ways [axis][0 = negative, 1 = positive]
    pub gyro_dir: [[bool; 2]; 3],
    /// accelerometer resting on each face: +X, -X, +Y, -Y, +Z, -Z reading 1 g on that axis alone
    pub accel_face: [bool; 6],
    /// each built-in mic seen clearly louder (6 dB) than the other, proving two separate channels
    pub mic_solo: [bool; 2],
    /// headset mic: quietest level seen (noise floor) and loudest
    pub hs_floor: f32,
    pub hs_peak: f32,
    /// controller reported a non-zero trigger feedback state while an effect was applied
    pub trig_fb_seen: [bool; 2],
    pub trig_fb_idle: [u8; 2],
    pub hs_frames: u32,
    pub hs_since: Option<Instant>,
    pub hs_samples: Vec<f32>,
    pub rumble: [u8; 2],
    /// Xbox impulse-trigger motor levels set by the sliders
    pub impulse: [u8; 2],
    pub pattern: RumblePattern,
    pub pattern_t0: Instant,
    /// when a manual rumble / impulse slider value started (Xbox auto-stop after 5 s)
    pub manual_rumble_since: Option<Instant>,
    pub lightbar: [u8; 3],
    pub rainbow: bool,
    pub player_mask: u8,
    pub led_bright: u8,
    pub mute_mode: u8,
    /// Switch Pro Home ring light brightness 0..15
    pub home_light: u8,
    pub led_sequence: bool,
    pub audio: audio::Audio,
    pub audio_msg: String,
    pub mic_source: u8,
    pub route: u8,
    pub volumes: [u8; 3],
    pub mic_seen: [f32; 4],
    pub invert: [bool; 3],
    pub demo: bool,
    /// Xbox: headset plugged state last frame (a change re-scans the audio devices)
    pub last_headset: bool,
    /// one-time Desktop / Start menu shortcut question (Windows)
    pub shortcut_ask: bool,
    pub start: Instant,
    pub screenshot: Option<(String, u32)>,
    pub report_msg: String,
    pub last_out: OutState,
    /// 0 = follow Windows, 1 = light, 2 = dark
    pub theme_pref: u8,
    pub applied_dark: Option<bool>,
    pub wizard: Option<Wizard>,
    /// stick view: 0 live, 1 circularity, 2 10x zoom, 3 values
    pub stick_view: usize,
    pub cal: CalState,
    pub last_tab: Tab,
    /// Pass/Fail/Skip button rects of the guided card (used by the stress test)
    pub wiz_btns: Vec<egui::Rect>,
    pub kind: dualsense::PadKind,
    pub screen: Screen,
    /// controller card on the select page that was clicked but is not available yet
    pub coming_soon: Option<usize>,
    pub contact: contact::ContactForm,
    /// where the contact page's Back link returns to
    pub contact_back: Screen,
    pub pad_tex: Vec<egui::TextureHandle>,
    pub logo_tex: Vec<egui::TextureHandle>,
    /// smoothed mic levels (dBFS) for the meters and the mic test
    pub mic_db: Vec<f32>,
    pub audio_page: usize,
    pub audio_page_for: Option<TestId>,
    pub mic_t: Instant,
    /// guided mic test: 0 = mic 1, 1 = mic 2, 2 = both, 3 = done
    pub mic_step: usize,
    pub mic_res: [Status; 3],
    pub mic_hold: f32,
    pub mic_best: [[f32; 2]; 3],
    pub mic_auto_at: Option<Instant>,
    pub mic_clip: bool,
    pub stress: Option<Stress>,
}

pub struct Stress { pub frame: u64, pub clicks: usize, pub cycles: usize, pub max_ms: f64, pub last: Instant, pub log: Vec<String> }

/// Anything quieter than this is treated as background noise.
pub const MIC_GATE: f32 = -35.0;

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        ui::setup_fonts(&cc.egui_ctx);
        let demo = std::env::var("PADTESTER_DEMO").is_ok();
        let screenshot = std::env::var("PADTESTER_SCREENSHOT").ok().map(|p| (p, 0));
        let view = match std::env::var("PADTESTER_VIEW").as_deref() { Ok("rear") => View::Rear, Ok("free") => View::Free, _ => View::Front };
        let tab = std::env::var("PADTESTER_TAB").ok()
            .and_then(|t| Tab::ALL.iter().copied().find(|x| x.label().eq_ignore_ascii_case(&t) || format!("{x:?}").eq_ignore_ascii_case(&t)))
            .unwrap_or(Tab::Overview);
        let mut a = App {
            api: hidapi::HidApi::new().ok(),
            ctrl: None, last_scan: Instant::now() - Duration::from_secs(5), conn_msg: "Looking for a controller...".into(),
            snap: InputState::default(), view, user_yaw: 0.0, user_pitch: 0.0, zoom: 1.0, tab,
            tests: Tests::new(), btn_seen: [false; 23], sticks: [StickTest::default(), StickTest::default()],
            trig_min: [255; 2], trig_max: [0; 2], trig_digital: [false; 2],
            trig_effect: [TriggerEffect::Off; 2], trig_params: [[3, 6, 30], [3, 6, 30]], trig_mode: [0; 2],
            touch: TouchTest::default(), hist: VecDeque::new(), gyro_peak: [0.0; 3], accel_rest_ok: false, gyro_dir: [[false; 2]; 3], accel_face: [false; 6], mic_solo: [false; 2], hs_floor: 1.0, hs_peak: 0.0, trig_fb_seen: [false; 2], trig_fb_idle: [0; 2], hs_frames: 0, hs_since: None, hs_samples: vec![],
            rumble: [0; 2], impulse: [0; 2], pattern: RumblePattern::None, pattern_t0: Instant::now(), manual_rumble_since: None,
            lightbar: [0, 60, 255], rainbow: false, player_mask: 0b00100, led_bright: 0, mute_mode: 0, home_light: 0, led_sequence: false,
            audio: audio::Audio::new(), audio_msg: String::new(), mic_source: 1, route: 3, volumes: [0x7c, 0x64, 0x40],
            mic_seen: [0.0; 4], invert: [false; 3], demo, last_headset: false, shortcut_ask: (!demo && screenshot.is_none() && shortcut::startup() == shortcut::State::Ask) || std::env::var("PADTESTER_SHORTCUT").is_ok(), start: Instant::now(), screenshot, report_msg: String::new(),
            last_out: OutState::default(),
            theme_pref: 0, applied_dark: None, wizard: None, stick_view: 1, cal: CalState::default(), last_tab: if std::env::var("PADTESTER_AUTOCAM").is_ok() { Tab::Overview } else { tab },
            wiz_btns: vec![], stress: None, kind: dualsense::PadKind::DualSense, coming_soon: None, contact: contact::ContactForm::new(), contact_back: Screen::Select, pad_tex: vec![], logo_tex: vec![],
            screen: if std::env::var("PADTESTER_SCREENSHOT").is_ok() || std::env::var("PADTESTER_STRESS").is_ok() { Screen::Tester } else { Screen::Splash(Instant::now()) },
            mic_db: vec![], audio_page: std::env::var("PADTESTER_AUDIOPAGE").ok().and_then(|v| v.parse().ok()).unwrap_or(0), audio_page_for: None, mic_t: Instant::now(), mic_step: 0, mic_res: [Status::Pending; 3], mic_hold: 0.0, mic_best: [[-90.0; 2]; 3], mic_auto_at: None, mic_clip: false,
        };
        if std::env::var("PADTESTER_STRESS").is_ok() {
            a.wizard = Some(Wizard { step: 0, finished: false, auto_passed_at: None });
            a.stress = Some(Stress { frame: 0, clicks: 0, cycles: 0, max_ms: 0.0, last: Instant::now(), log: vec![] });
        }
        if let Ok(t) = std::env::var("PADTESTER_THEME") { a.theme_pref = if t == "light" { 1 } else if t == "dark" { 2 } else { 0 }; }
        if let Ok(v) = std::env::var("PADTESTER_CALSTEP") {
            a.cal.step = match v.as_str() { "range" => CalStep::Range, "four" => { a.cal.four_step = true; CalStep::Center { n: 1 } } _ => CalStep::Countdown(Instant::now()) };
        }
        if let Ok(v) = std::env::var("PADTESTER_MICSTEP") {
            let n: usize = v.parse().unwrap_or(0);
            a.mic_step = n.min(3);
            for i in 0..n.min(3) { a.mic_res[i] = Status::Pass; a.mic_best[i] = [[-18.0, -31.0], [-30.0, -17.0], [-21.0, -20.0]][i]; }
        }
        let env_kind = match std::env::var("PADTESTER_KIND").unwrap_or_default().as_str() {
            "ds4" => Some(dualsense::PadKind::DualShock4), "xsx" => Some(dualsense::PadKind::XboxSeries),
            "xone" => Some(dualsense::PadKind::XboxOne), "elite" => Some(dualsense::PadKind::XboxElite),
            "pro" => Some(dualsense::PadKind::SwitchPro), _ => None,
        };
        if let Some(k) = env_kind {
            a.kind = k; a.snap.kind = a.kind; a.tests = Tests::for_kind(a.kind); a.mic_source = 2;
            if k.xbox() { a.audio_page = 1; }
        }
        if let Ok(v) = std::env::var("PADTESTER_SCREEN") { a.screen = if v == "splash" { Screen::Splash(Instant::now()) } else if v == "contact" { Screen::Contact } else { Screen::Select };
            if let Ok(k) = std::env::var("PADTESTER_CONTACT") { a.contact.kind = k.parse().unwrap_or(0).min(2); }
            if std::env::var("PADTESTER_CONTACT_FILL").is_ok() { a.contact.body = "Right stick reads 3% off centre after reconnecting over Bluetooth.".into(); a.contact.model = "8BitDo Ultimate".into(); a.contact.link = "https://example.com/model.zip".into(); a.contact.rights = true; a.contact.title = "Stick offset after reconnect".into(); } }
        if std::env::var("PADTESTER_CALCMP").is_ok() { a.cal.ok = true; a.cal.msg = "Centre calibration done (screenshot test)".into(); a.cal.before_sticks = a.sticks.to_vec(); a.cal.cmp = [true, false]; }
        if let Ok(v) = std::env::var("PADTESTER_STICKVIEW") { a.stick_view = v.parse().unwrap_or(1); }
        if let Ok(v) = std::env::var("PADTESTER_WIZARD") {
            let step: usize = v.parse().unwrap_or(0);
            let n = a.tests.ids().len();
            a.wizard = Some(Wizard { step: step.min(n), finished: step >= n, auto_passed_at: None });
            if step >= n {
                for (i, t) in a.tests.ids().iter().enumerate() { a.tests.set(*t, [tests::Status::Pass, tests::Status::Pass, tests::Status::Pass, tests::Status::Skipped, tests::Status::Pass, tests::Status::Fail][i % 6]); }
            }
        }
        if a.demo { a.conn_msg = "Demo mode (simulated controller)".into(); }
        if let Ok(y) = std::env::var("PADTESTER_YAW") { a.user_yaw = y.parse().unwrap_or(0.0); }
        if let Ok(y) = std::env::var("PADTESTER_PITCH") { a.user_pitch = y.parse().unwrap_or(0.0); }
        if let Ok(y) = std::env::var("PADTESTER_ZOOM") { a.zoom = y.parse().unwrap_or(1.0); }
        a
    }

    pub fn connected(&self) -> bool { self.ctrl.is_some() || self.demo }
    pub fn is_edge(&self) -> bool { self.ctrl.as_ref().map(|c| c.info.edge).unwrap_or(false) }

    fn poll_connection(&mut self) {
        if let Some(c) = &self.ctrl {
            if !c.is_alive() {
                // unplugged before Save: nothing was confirmed, so never show "Saved"
                if self.cal.unsaved {
                    self.cal.ok = false;
                    self.cal.msg = "The controller was unplugged before Save, so the calibration wasn't confirmed as saved. Plug it back in, check the sticks, and calibrate again if needed.".into();
                    self.cal.nvs.clear();
                }
                self.ctrl = None; self.cal.unsaved = false;
                self.conn_msg = "Controller disconnected. Waiting for it to come back...".into();
            }
        }
        if self.ctrl.is_none() && !self.demo && self.screen == Screen::Tester && self.kind.xbox() && self.last_scan.elapsed() > Duration::from_millis(700) {
            self.last_scan = Instant::now();
            match xbox::open(self.kind) {
                Ok(c) => {
                    self.conn_msg = format!("{} connected{}", c.info.name, if c.info.bluetooth { " (wireless)" } else { "" });
                    self.ctrl = Some(c);
                    self.audio.refresh();
                }
                Err(e) => self.conn_msg = e,
            }
            return;
        }
        if self.ctrl.is_none() && !self.demo && self.screen == Screen::Tester && self.kind.switch() && self.last_scan.elapsed() > Duration::from_millis(1500) {
            self.last_scan = Instant::now();
            if let Some(api) = self.api.as_mut() {
                let _ = api.refresh_devices();
                let list = switchpro::find(api);
                if let Some(d) = list.first() {
                    match switchpro::open(api, d) {
                        Ok(mut c) => {
                            self.conn_msg = format!("{} connected over {}", c.info.name, if c.info.bluetooth { "Bluetooth" } else { "USB" });
                            c.set_player_leds(self.player_mask & 0x0f, 0);
                            c.flush();
                            self.ctrl = Some(c);
                        }
                        Err(e) => self.conn_msg = e,
                    }
                } else {
                    self.conn_msg = "No Switch Pro Controller found. Plug it in with a USB data cable, or pair it over Bluetooth (hold the sync button on top).".into();
                }
            } else {
                self.conn_msg = "HID system unavailable".into();
            }
            return;
        }
        if self.ctrl.is_none() && !self.demo && self.screen == Screen::Tester && !self.kind.xbox() && !self.kind.switch() && self.last_scan.elapsed() > Duration::from_millis(1500) {
            self.last_scan = Instant::now();
            if let Some(api) = self.api.as_mut() {
                let _ = api.refresh_devices();
                let list = dualsense::find_controllers(api, self.kind);
                if let Some(d) = list.first() {
                    match Controller::open(api, d) {
                        Ok(mut c) => {
                            self.conn_msg = format!("{} connected over {}", c.info.name, if c.info.bluetooth { "Bluetooth" } else { "USB" });
                            c.set_gyro_invert(self.invert);
                            c.set_lightbar(self.lightbar);
                            c.set_player_leds(self.player_mask, self.led_bright);
                            c.flush();
                            self.ctrl = Some(c);
                            self.audio.refresh();
                            // a fresh connection starts the Calibrate page clean (no stale "Save failed" from before)
                            if self.cal.step == CalStep::Idle && !self.cal.unsaved { let perm = self.cal.permanent; self.cal = CalState::default(); self.cal.permanent = perm; }
                        }
                        Err(e) => self.conn_msg = e,
                    }
                } else {
                    self.conn_msg = format!("No {} found. Plug it in with a USB data cable or pair it over Bluetooth.", self.kind.name());
                }
            } else {
                self.conn_msg = "HID system unavailable".into();
            }
        }
    }

    fn demo_state(&mut self) {
        let t = self.start.elapsed().as_secs_f32();
        let s = &mut self.snap;
        s.connected = true;
        s.full_reports = true;
        s.kind = self.kind;
        let a = t * 1.3;
        s.lx = (128.0 + 127.0 * a.cos()) as u8; s.ly = (128.0 + 127.0 * a.sin()) as u8;
        s.rx = (128.0 + 100.0 * (a * 0.7).sin()) as u8; s.ry = (128.0 + 100.0 * (a * 1.1).cos()) as u8;
        s.l2 = ((t * 1.7).sin().max(0.0) * 255.0) as u8; s.r2 = ((t * 1.2 + 1.0).sin().max(0.0) * 255.0) as u8;
        s.buttons = [false; 23];
        let pool: Vec<Btn> = if self.kind.xbox() {
            Btn::ALL.iter().copied().filter(|b| !matches!(b, Btn::Touchpad | Btn::Mute | Btn::L2 | Btn::R2) && (self.kind.elite() || !b.edge_only())).collect()
        } else if self.kind.switch() {
            Btn::ALL.iter().copied().filter(|b| !matches!(b, Btn::Touchpad | Btn::L2 | Btn::R2) && !b.edge_only()).collect()
        } else { Btn::ALL[..19].to_vec() };
        let idx = ((t * 2.0) as usize) % pool.len();
        s.buttons[pool[idx].idx()] = true;
        s.buttons[Btn::L2.idx()] = s.l2 > 200; s.buttons[Btn::R2.idx()] = s.r2 > 200;
        let has_touch = !self.kind.xbox() && !self.kind.switch();
        if self.kind.switch() { s.l2 = if s.l2 > 128 { 255 } else { 0 }; s.r2 = if s.r2 > 128 { 255 } else { 0 }; }
        s.touches[0] = dualsense::Touch { active: has_touch, id: 1, x: (960.0 + 800.0 * (t * 0.9).cos()) as u16, y: (540.0 + 400.0 * (t * 1.4).sin()) as u16 };
        s.touches[1] = dualsense::Touch { active: has_touch && (t * 0.5).sin() > 0.0, id: 2, x: (960.0 + 600.0 * (t * 0.6).sin()) as u16, y: (540.0 + 300.0 * (t * 0.8).cos()) as u16 };
        s.gyro = if self.kind.xbox() { [0.0; 3] } else { [40.0 * (t * 0.8).sin(), 60.0 * (t * 0.5).cos(), 30.0 * (t * 0.9).sin()] };
        s.ext_api = true;
        s.accel = [0.1 * (t * 0.8).sin(), 0.98, 0.1 * (t * 0.5).cos()];
        s.battery_level = 75; s.battery_status = "Discharging";
        s.report_rate = 250; s.report_count += 1;
        let q = { use three_d::Rotation3; three_d::Quat::from_angle_y(three_d::Rad(0.6 * (t * 0.4).sin())) * three_d::Quat::from_angle_x(three_d::Rad(-0.9 + 0.25 * (t * 0.6).sin())) };
        s.orientation.q = q;
        s.orientation.reference = three_d::Quat::new(1.0, 0.0, 0.0, 0.0);
        if self.screenshot.is_some() {
            // static, readable pose for screenshots
            s.lx = 210; s.ly = 60; s.rx = 128; s.ry = 128; s.l2 = 0; s.r2 = 255;
            s.buttons = [false; 23];
            s.buttons[Btn::Cross.idx()] = true; s.buttons[Btn::Up.idx()] = true; s.buttons[Btn::R1.idx()] = true; s.buttons[Btn::R2.idx()] = true;
            s.touches[1].active = has_touch;
            if self.kind.elite() { s.buttons[Btn::BackR.idx()] = true; }
            self.lightbar = [255, 40, 140];
            self.player_mask = 0b01010;
            if self.kind.switch() { self.home_light = 15; }
            self.mute_mode = 1;
            for b in Btn::ALL.iter().take(12) { self.btn_seen[b.idx()] = true; }
            // plausible stick history so the circularity and zoom views have something to show
            for (k, st) in self.sticks.iter_mut().enumerate() {
                for i in 0..72 {
                    let ang = i as f32 / 72.0 * std::f32::consts::TAU;
                    st.buckets[i] = 1.0 + 0.07 * (2.0 * ang + k as f32).sin() + 0.03 * (5.0 * ang).cos() - if k == 1 && (20..26).contains(&i) { 0.12 } else { 0.0 };
                }
                if st.center.is_none() { st.center = Some(if k == 0 { (0.012, -0.008, 0.006) } else { (0.071, 0.034, 0.011) }); }
                if st.trace.len() < 60 {
                    let (cx, cy) = if k == 0 { (0.012, -0.008) } else { (0.071, 0.034) };
                    for j in 0..60 { let f = j as f32; st.trace.push_back((cx + 0.006 * (f * 1.7).sin(), cy + 0.006 * (f * 2.3).cos())); }
                }
            }
        }
        let s = &mut self.snap;
        {
            // well-formed USB input report 0x01 built from the simulated state
            let mut r = vec![0u8; 64];
            s.seq = ((t * 250.0) as u32 & 0xFF) as u8;
            r[0] = 0x01; r[1] = s.lx; r[2] = s.ly; r[3] = s.rx; r[4] = s.ry; r[5] = s.l2; r[6] = s.r2; r[7] = s.seq; 
            let bit = |b: Btn| s.buttons[b.idx()];
            let dpad = match (bit(Btn::Up), bit(Btn::Right), bit(Btn::Down), bit(Btn::Left)) {
                (true, false, _, false) => 0, (true, true, ..) => 1, (false, true, false, _) => 2, (_, true, true, _) => 3,
                (false, false, true, false) => 4, (_, false, true, true) => 5, (false, _, false, true) => 6, (true, _, _, true) => 7, _ => 8 };
            r[8] = dpad | (bit(Btn::Square) as u8) << 4 | (bit(Btn::Cross) as u8) << 5 | (bit(Btn::Circle) as u8) << 6 | (bit(Btn::Triangle) as u8) << 7;
            r[9] = (bit(Btn::L1) as u8) | (bit(Btn::R1) as u8) << 1 | (bit(Btn::L2) as u8) << 2 | (bit(Btn::R2) as u8) << 3
                | (bit(Btn::Create) as u8) << 4 | (bit(Btn::Options) as u8) << 5 | (bit(Btn::L3) as u8) << 6 | (bit(Btn::R3) as u8) << 7;
            r[10] = (bit(Btn::Ps) as u8) | (bit(Btn::Touchpad) as u8) << 1 | (bit(Btn::Mute) as u8) << 2;
            for i in 0..3 {
                s.gyro_raw[i] = (s.gyro[i] * 16.4) as i16; s.accel_raw[i] = (s.accel[i] * 8192.0) as i16;
                r[16 + i * 2..18 + i * 2].copy_from_slice(&s.gyro_raw[i].to_le_bytes());
                r[22 + i * 2..24 + i * 2].copy_from_slice(&s.accel_raw[i].to_le_bytes());
            }
            s.sensor_ts = (t as f64 * 3.0e6) as u64 as u32; r[28..32].copy_from_slice(&s.sensor_ts.to_le_bytes());
            r[33] = 0x80; r[37] = 0x80;
            r[53] = 0x07;
            s.raw = r;
        }
    }

    fn update_tests(&mut self) {
        let s = self.snap.clone();
        if !s.connected { return; }
        for b in Btn::ALL { if s.btn(b) { self.btn_seen[b.idx()] = true; } }
        if let Some(c) = &self.ctrl { for (i, l) in c.take_latched().iter().enumerate() { if *l { self.btn_seen[i] = true; } } }
        let (lx, ly) = s.stick(true); self.sticks[0].feed(lx, ly);
        let (rx, ry) = s.stick(false); self.sticks[1].feed(rx, ry);
        for (i, v) in [s.l2, s.r2].iter().enumerate() {
            self.trig_min[i] = self.trig_min[i].min(*v);
            self.trig_max[i] = self.trig_max[i].max(*v);
        }
        if s.btn(Btn::L2) { self.trig_digital[0] = true; }
        if s.btn(Btn::R2) { self.trig_digital[1] = true; }
        let mut n_active = 0;
        for (i, t) in s.touches.iter().enumerate() {
            if t.active {
                n_active += 1;
                let u = (t.x as f32 / dualsense::TOUCH_W).clamp(0.0, 0.999);
                let v = (t.y as f32 / self.kind.touch_h()).clamp(0.0, 0.999);
                self.touch.grid[(v * 8.0) as usize][(u * 16.0) as usize] = true;
                self.touch.trails[i].push_back((u, v));
                while self.touch.trails[i].len() > 120 { self.touch.trails[i].pop_front(); }
            } else if !self.touch.trails[i].is_empty() {
                self.touch.trails[i].pop_front();
            }
        }
        if n_active == 2 { self.touch.two_finger = true; }
        if s.btn(Btn::Touchpad) { self.touch.click = true; }
        self.hist.push_back((s.gyro, s.accel));
        while self.hist.len() > 360 { self.hist.pop_front(); }
        for i in 0..3 { self.gyro_peak[i] = self.gyro_peak[i].max(s.gyro[i].abs()); }
        let mag = (s.accel[0].powi(2) + s.accel[1].powi(2) + s.accel[2].powi(2)).sqrt();
        for i in 0..3 { if s.gyro[i] > 90.0 { self.gyro_dir[i][1] = true; } if s.gyro[i] < -90.0 { self.gyro_dir[i][0] = true; } }
        if s.gyro.iter().all(|g| g.abs() < 5.0) && (mag - 1.0).abs() < 0.08 {
            self.accel_rest_ok = true;
            for i in 0..3 {
                let others = (0..3).filter(|&j| j != i).all(|j| s.accel[j].abs() < 0.2);
                if others && (s.accel[i] - 1.0).abs() < 0.12 { self.accel_face[i * 2] = true; }
                if others && (s.accel[i] + 1.0).abs() < 0.12 { self.accel_face[i * 2 + 1] = true; }
            }
        }
        self.update_mic_test();
        for (i, p) in self.audio.mic_peaks().iter().enumerate().take(4) { self.mic_seen[i] = self.mic_seen[i].max(*p); }

        // automatic verdicts
        let edge = self.is_edge();
        let _ = edge;
        let need: Vec<Btn> = Btn::ALL.iter().copied().filter(|b| self.btn_applies(*b)).collect();
        if need.iter().all(|b| self.btn_seen[b.idx()]) { self.tests.auto(TestId::Buttons, true); }
        if self.sticks[0].passed() { self.tests.auto(TestId::LeftStick, true); }
        if self.sticks[1].passed() { self.tests.auto(TestId::RightStick, true); }
        if self.trig_min[0] <= 3 && self.trig_max[0] >= 250 && self.trig_digital[0] { self.tests.auto(TestId::L2, true); }
        if self.trig_min[1] <= 3 && self.trig_max[1] >= 250 && self.trig_digital[1] { self.tests.auto(TestId::R2, true); }
        if self.touch.coverage() >= 0.9 && self.touch.two_finger && self.touch.click { self.tests.auto(TestId::Touchpad, true); }
        if self.gyro_dir.iter().all(|d| d[0] && d[1]) && self.accel_face.iter().all(|&f| f) { self.tests.auto(TestId::Motion, true); }
        if s.full_reports && s.battery_valid && s.battery_level > 0 { self.tests.auto(TestId::Battery, true); }
        if s.report_rate >= 100 { self.tests.auto(TestId::Connection, true); }
        let mics = self.audio.mic_peaks().len();
        let _ = mics;
        if self.mic_res.iter().all(|r| *r != Status::Pending) && self.tests.get(TestId::Mics) == Status::Pending {
            if self.mic_res.contains(&Status::Fail) { self.tests.set(TestId::Mics, Status::Fail); }
            else if self.mic_res.contains(&Status::Pass) { self.tests.auto(TestId::Mics, true); }
        }
        if self.mic_source != 2 || !s.headset_mic || !self.audio.mic_running() {
            self.hs_since = None; self.hs_floor = 1.0; self.hs_peak = 0.0; self.hs_frames = 0; self.hs_samples.clear();
        }
        if self.mic_source == 2 && s.headset_mic {
            if let Some(&p) = self.audio.mic_peaks().first() {
                let now = Instant::now();
                let t0 = *self.hs_since.get_or_insert(now);
                // noise floor: median level over the first second of listening (ask the user to stay quiet)
                if now.duration_since(t0) <= Duration::from_secs(1) {
                    self.hs_samples.push(p);
                    self.hs_frames = 0;
                } else if self.hs_frames == 0 {
                    let mut v = self.hs_samples.clone();
                    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    self.hs_floor = v.get(v.len() / 2).copied().unwrap_or(0.01).max(0.002);
                    self.hs_peak = 0.0;
                    self.hs_frames = 61;
                }
                if self.hs_frames > 60 { self.hs_peak = self.hs_peak.max(p); }
                // speech clearly above the jack's own noise floor (12 dB)
                if self.hs_frames > 60 && self.hs_peak > 0.1 && self.hs_peak > 4.0 * self.hs_floor { self.tests.auto(TestId::HeadsetMic, true); }
            }
        }
        // firmware acknowledgement only (not proof the motor works): status nibble changes while an effect is applied
        for i in 0..2 {
            let fb = (if i == 0 { s.trig_state_l } else { s.trig_state_r }) >> 4;
            if self.trig_effect[i] == TriggerEffect::Off { self.trig_fb_idle[i] = fb; }
            else if fb != self.trig_fb_idle[i] { self.trig_fb_seen[i] = true; }
        }
    }

    fn drive_outputs(&mut self) {
        let t = self.start.elapsed().as_secs_f32();
        let pt = self.pattern_t0.elapsed().as_secs_f32();
        let rumble = match self.pattern {
            RumblePattern::None => self.rumble,
            RumblePattern::Left => [200, 0],
            RumblePattern::Right => [0, 200],
            RumblePattern::Ramp => { let v = ((pt % 3.0) / 3.0 * 255.0) as u8; [v, v] }
            RumblePattern::Heartbeat => { let ph = pt % 1.0; let v = if ph < 0.12 || (0.25..0.37).contains(&ph) { 230 } else { 0 }; [v, v / 2] }
            RumblePattern::Alternate => if (pt * 2.0) as u32 % 2 == 0 { [220, 0] } else { [0, 220] },
            _ => [0, 0],
        };
        // Xbox impulse triggers (the small motors behind LT and RT)
        let impulse = match self.pattern {
            RumblePattern::TrigLeft => [210, 0],
            RumblePattern::TrigRight => [0, 210],
            RumblePattern::TrigBoth => { let on = (pt * 6.0) as u32 % 2 == 0; if on { [230, 230] } else { [0, 0] } }
            RumblePattern::TrigRamp => { let v = ((pt % 3.0) / 3.0 * 255.0) as u8; [v, v] }
            RumblePattern::TrigAlternate => if (pt * 2.0) as u32 % 2 == 0 { [220, 0] } else { [0, 220] },
            RumblePattern::None => self.impulse,
            _ => [0, 0],
        };
        let limit = if self.kind.xbox() { 5.0 } else { 6.0 };
        if self.pattern != RumblePattern::None && pt > limit { self.pattern = RumblePattern::None; self.rumble = [0, 0]; self.impulse = [0, 0]; }
        // Xbox: manual slider rumble also stops on its own after 5 s
        let manual = self.pattern == RumblePattern::None && (self.rumble != [0, 0] || self.impulse != [0, 0]);
        if self.kind.xbox() && manual {
            let since = *self.manual_rumble_since.get_or_insert_with(Instant::now);
            if since.elapsed().as_secs_f32() > 5.0 { self.rumble = [0, 0]; self.impulse = [0, 0]; self.manual_rumble_since = None; }
        } else { self.manual_rumble_since = None; }
        let lightbar = if self.rainbow {
            let h = (t * 0.25).fract();
            let c = egui::ecolor::Hsva::new(h, 1.0, 1.0, 1.0).to_srgb();
            [c[0], c[1], c[2]]
        } else { self.lightbar };
        let player = if self.led_sequence { 1u8 << (((t * 3.0) as u32) % if self.kind.switch() { 4 } else { 5 }) } else { self.player_mask };
        let mut out = self.last_out.clone();
        out.motor_left = rumble[0]; out.motor_right = rumble[1]; out.home_led = self.home_light;
        out.imp_l = impulse[0]; out.imp_r = impulse[1];
        out.lightbar = lightbar; out.player_leds = player; out.led_brightness = self.led_bright; out.mute_led = self.mute_mode;
        out.trig_l = self.trig_effect[0]; out.trig_r = self.trig_effect[1];
        if let Some(c) = self.ctrl.as_mut() {
            c.set_rumble(rumble[0], rumble[1]);
            c.set_impulse(impulse[0], impulse[1]);
            if self.kind.xbox() { xbox::ui_vibrate([rumble[0], rumble[1], impulse[0], impulse[1]]); }
            c.set_home_led(self.home_light);
            c.set_lightbar(lightbar);
            c.set_player_leds(player, self.led_bright);
            c.set_mute_led(self.mute_mode);
            if c.out.trig_l != self.trig_effect[0] { c.set_trigger(true, self.trig_effect[0]); }
            if c.out.trig_r != self.trig_effect[1] { c.set_trigger(false, self.trig_effect[1]); }
            // mic select 0 = automatic (built-in array, or the headset mic when one is plugged in); forcing a source
            // can silence the other one, so the source picker in the UI only changes which test is scored
            c.set_audio(self.route, 0, false, false);
            c.set_volumes(self.volumes[0], self.volumes[1], self.volumes[2]);
            c.flush();
            out = c.out.clone();
        }
        self.last_out = out;
    }

    /// Smooths the mic meters (fast rise, slow fall) and runs the mic 1 / mic 2 / both sequence.
    fn update_mic_test(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.mic_t).as_secs_f32().min(0.1);
        self.mic_t = now;
        let raw: Vec<f32> = if self.demo {
            let t = self.start.elapsed().as_secs_f32();
            let w = |f: f32| -36.0 + 20.0 * ((t * f).sin() * 0.5 + 0.5) * (((t * 0.7).sin() * 0.5 + 0.5));
            match self.mic_step { 0 => vec![w(5.0) + 6.0, w(3.0) - 14.0], 1 => vec![w(3.0) - 14.0, w(5.0) + 6.0], _ => vec![w(4.0), w(4.3)] }
        } else { self.audio.mic_levels_db() };
        if raw.len() != self.mic_db.len() { self.mic_db = vec![-90.0; raw.len()]; }
        for (cur, &target) in self.mic_db.iter_mut().zip(raw.iter()) {
            let target = target.max(-90.0);
            if target > *cur { *cur += (target - *cur) * (1.0 - (-dt / 0.04).exp()); } // ~40 ms attack
            else { *cur = (*cur - 30.0 * dt).max(target); } // falls at 30 dB per second
        }
        if self.mic_step >= 3 || self.mic_source != 1 || self.mic_db.is_empty() { self.mic_hold = 0.0; return; }
        let step = self.mic_step;
        if self.mic_res[step] != Status::Pending {
            // auto-passed: show the tick for a moment, then go on to the next mic
            if self.mic_auto_at.map(|t| t.elapsed().as_secs_f32() > 1.2).unwrap_or(false) { self.mic_auto_at = None; self.mic_goto(step + 1); }
            return;
        }
        let a = self.mic_db[0];
        let two = self.mic_db.len() >= 2;
        let b = if two { self.mic_db[1] } else { a };
        for (k, v) in [a, b].into_iter().enumerate() { self.mic_best[step][k] = self.mic_best[step][k].max(v); }
        // record this step's clip from the first sound, so "Hear it back" has the tap in it
        if !self.mic_clip && (a > MIC_GATE || b > MIC_GATE) {
            self.mic_clip = true;
            if !self.demo { if let Err(e) = self.audio.start_recording(4.0) { self.audio_msg = e; } }
        }
        // one mixed channel can't prove which mic is which: steps 1 and 2 then wait for the user's Pass / Fail
        let hit = match step {
            0 => two && a > MIC_GATE && a - b >= 3.0,
            1 => two && b > MIC_GATE && b - a >= 3.0,
            _ => a > MIC_GATE && b > MIC_GATE,
        };
        if hit { self.mic_hold += dt; }
        if self.screenshot.is_some() { self.mic_hold = self.mic_hold.min(0.25); } else { self.mic_hold = (self.mic_hold - dt * 0.5).max(0.0); }
        if self.mic_hold >= 0.4 { self.mic_res[step] = Status::Pass; self.mic_auto_at = Some(now); self.mic_hold = 0.0; }
    }

    /// Move the mic sequence to a step and start a fresh 4 s clip for it (so it can be played back).
    pub fn mic_goto(&mut self, step: usize) {
        self.mic_step = step.min(3);
        self.mic_hold = 0.0;
        self.mic_auto_at = None;
        if self.mic_step < 3 {
            self.mic_res[self.mic_step] = Status::Pending;
            self.mic_best[self.mic_step] = [-90.0; 2];
            self.mic_clip = false;
        }
    }

    pub fn reset_tests(&mut self) {
        self.tests = Tests::for_kind(self.kind);
        self.btn_seen = [false; 23];
        self.sticks = [StickTest::default(), StickTest::default()];
        self.trig_min = [255; 2]; self.trig_max = [0; 2]; self.trig_digital = [false; 2];
        self.touch = TouchTest::default();
        self.gyro_peak = [0.0; 3]; self.accel_rest_ok = false; self.mic_seen = [0.0; 4];
        self.gyro_dir = [[false; 2]; 3]; self.accel_face = [false; 6]; self.mic_solo = [false; 2];
        self.mic_step = 0; self.mic_res = [Status::Pending; 3]; self.mic_hold = 0.0; self.mic_best = [[-90.0; 2]; 3]; self.mic_auto_at = None;
        self.trig_fb_seen = [false; 2]; self.trig_fb_idle = [0; 2];
        self.hs_since = None; self.hs_floor = 1.0; self.hs_peak = 0.0; self.hs_frames = 0; self.hs_samples.clear();
        if let Some(c) = &self.ctrl { let _ = c.take_latched(); }
    }

    pub fn next_button(&self) -> Option<Btn> {
        Btn::ALL.iter().copied().find(|b| self.btn_applies(*b) && !self.btn_seen[b.idx()])
    }

    /// Buttons this controller has: no mute button on a DualShock 4, Fn and paddles only on an Edge.
    pub fn btn_applies(&self, b: Btn) -> bool {
        if self.kind.xbox() {
            return match b {
                Btn::Touchpad => false,
                // Share (Series X|S only): counted only when Windows exposes it
                Btn::Mute => self.kind == dualsense::PadKind::XboxSeries && self.ctrl.as_ref().map(|c| c.info.share).unwrap_or(false),
                // paddles only report through Windows.Gaming.Input
                _ if b.edge_only() => self.kind.elite() && (self.demo || self.snap.ext_api),
                _ => true,
            };
        }
        if self.kind.switch() {
            // Capture is shown in the Mute slot; no touchpad click, no Edge extras
            return !matches!(b, Btn::Touchpad) && !b.edge_only();
        }
        if b.edge_only() { return self.is_edge(); }
        !(self.kind.ds4() && b == Btn::Mute)
    }

    /// Switch the tester to another controller family (from the select page).
    pub fn set_kind(&mut self, kind: dualsense::PadKind) {
        ui::cal_autosave(self);
        self.cal.unsaved = false;
        if self.kind != kind { if let Some(mut c) = self.ctrl.take() { c.close(); } }
        self.kind = kind;
        self.snap.kind = kind;
        self.reset_tests();
        self.wizard = None;
        self.tab = Tab::Overview;
        self.audio_page = if kind.dualsense() { 0 } else { 1 };
        self.mic_source = if kind.dualsense() { 1 } else { 2 };
        self.pattern = RumblePattern::None;
        self.last_scan = Instant::now() - Duration::from_secs(5);
        self.conn_msg = "Looking for a controller...".into();
        self.screen = Screen::Tester;
    }

    pub fn go_select(&mut self) {
        ui::cal_autosave(self);
        self.audio.stop_all();
        if self.audio.mic_running() { self.audio.stop_mic(); }
        if let Some(mut c) = self.ctrl.take() { c.close(); }
        self.wizard = None;
        self.coming_soon = None;
        self.screen = Screen::Select;
    }

    pub fn render_params(&self) -> RenderParams {

        let lv = self.audio.output_levels();
        let speaker = if self.route >= 2 { lv[0].max(lv[1]) } else { 0.0 };
        let pb = self.audio.playback.lock().map(|p| p.level).unwrap_or(0.0);
        let _ = pb;
        RenderParams {
            kind: self.kind,
            state: if self.connected() { Some(self.snap.clone()) } else { None },
            out: self.last_out.clone(),
            view: self.view,
            user_yaw: self.user_yaw,
            user_pitch: self.user_pitch,
            zoom: self.zoom,
            model_rot: if self.kind.xbox() { three_d::Quat::new(1.0, 0.0, 0.0, 0.0) } else { self.snap.orientation.model_rotation() },
            edge: self.is_edge(),
            mic_levels: { let f = |d: Option<&f32>| d.map(|d| ((d - MIC_GATE) / -MIC_GATE).clamp(0.0, 1.0)).unwrap_or(0.0); [f(self.mic_db.first()), f(self.mic_db.get(1).or(self.mic_db.first()))] },
            speaker_level: speaker,
            haptic_levels: [lv[2], lv[3]],
            time: self.start.elapsed().as_secs_f32(),
            highlight: if self.tab == Tab::Buttons || (self.tab == Tab::Overview && !self.kind.switch()) { self.next_button() } else { None },
        }
    }

    pub fn viewport_3d(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        ui::paint_backdrop(ui.painter(), rect);
        if resp.dragged() {
            let d = resp.drag_delta();
            self.user_yaw += d.x * 0.008;
            self.user_pitch = (self.user_pitch + d.y * 0.008).clamp(-1.4, 1.4);
        }
        if resp.double_clicked() {
            self.user_yaw = 0.0; self.user_pitch = 0.0;
            if let Some(c) = &self.ctrl { c.recenter(); }
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 { self.zoom = (self.zoom * (1.0 - scroll * 0.001)).clamp(0.55, 1.8); }
        }
        let params = self.render_params();
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            SCENE.with(|cell| {
                let mut slot = cell.borrow_mut();
                if slot.is_none() {
                    match three_d::Context::from_gl_context(painter.gl().clone()) {
                        Ok(ctx) => *slot = Some(Scene3D::new(ctx, params.kind)),
                        Err(e) => { eprintln!("3D init failed: {e:?}"); return; }
                    }
                }
                if slot.as_ref().map(|s| s.kind != params.kind).unwrap_or(false) {
                    let ctx = slot.as_ref().unwrap().context().clone();
                    *slot = Some(Scene3D::new(ctx, params.kind));
                }
                let scene = slot.as_mut().unwrap();
                let vp = info.viewport_in_pixels();
                let clip = info.clip_rect_in_pixels();
                let viewport = three_d::Viewport { x: vp.left_px, y: vp.from_bottom_px, width: vp.width_px.max(1) as u32, height: vp.height_px.max(1) as u32 };
                let scissor = three_d::ScissorBox { x: clip.left_px, y: clip.from_bottom_px, width: clip.width_px.max(0) as u32, height: clip.height_px.max(0) as u32 };
                let [w, h] = info.screen_size_px;
                let ctx = scene.context().clone();
                let target = match painter.intermediate_fbo() {
                    Some(fbo) => three_d::RenderTarget::from_framebuffer(&ctx, w, h, fbo),
                    None => three_d::RenderTarget::screen(&ctx, w, h),
                };
                scene.render(&target, viewport, scissor, &params);
                let _ = target.into_framebuffer();
            });
        });
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(cb) });
        ui::viewport_overlay(self, ui, rect);
    }
}

static HEARTBEAT: AtomicU64 = AtomicU64::new(0);
static MINIMIZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn epoch_ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) }
fn log_path(name: &str) -> std::path::PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(name))).unwrap_or_else(|| name.into())
}

/// Writes a crash log next to the exe on a panic, and a hang log if the window stops updating for 8 s.
fn install_guards() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let _ = std::fs::write(log_path("PadTester-crash.log"), format!("PadTester {} crashed\n{info}\n\n{bt}\n", env!("CARGO_PKG_VERSION")));
        prev(info);
    }));
    std::thread::Builder::new().name("watchdog".into()).spawn(|| {
        let mut reported = false;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let hb = HEARTBEAT.load(Ordering::Relaxed);
            if hb == 0 || MINIMIZED.load(Ordering::Relaxed) { continue; }
            let stalled = epoch_ms().saturating_sub(hb);
            if stalled > 8000 && !reported {
                reported = true;
                let _ = std::fs::write(log_path("PadTester-hang.log"), format!("PadTester window stopped updating for {} s\n", stalled / 1000));
                eprintln!("watchdog: UI stalled {stalled} ms");
            } else if stalled < 2000 { reported = false; }
        }
    }).ok();
}

impl App {
    /// PADTESTER_STRESS: clicks Pass / Fail / Skip on the guided card every few frames, through real pointer events.
    fn stress_frame(&mut self, ctx: &egui::Context) {
        let Some(st) = self.stress.as_mut() else { return };
        if st.cycles >= 4 { return; }
        let ms = st.last.elapsed().as_secs_f64() * 1000.0;
        st.last = Instant::now();
        if st.frame > 5 && ms > st.max_ms { st.max_ms = ms; }
        st.frame += 1;
        if self.wizard.as_ref().map(|w| w.finished).unwrap_or(true) {
            st.cycles += 1;
            st.log.push(format!("cycle {} done after {} clicks, slowest frame {:.1} ms, tab {:?}", st.cycles, st.clicks, st.max_ms, self.tab));
            if st.cycles >= 4 {
                for l in &st.log { println!("{l}"); }
                println!("STRESS OK: {} clicks, slowest frame {:.1} ms", st.clicks, st.max_ms);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.reset_tests();
            self.tab = Tab::Overview;
            self.wizard = Some(Wizard { step: 0, finished: false, auto_passed_at: None });
        }
        ctx.request_repaint();
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        // Windows: Ctrl+V with no paste from egui's clipboard -> read the Win32 clipboard ourselves
        #[cfg(windows)]
        {
            let ctrl_v = raw.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::V, pressed: true, modifiers, .. } if modifiers.command));
            let pasted = raw.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
            if ctrl_v && !pasted { if let Some(t) = winclip::get_text() { if !t.is_empty() { raw.events.push(egui::Event::Paste(t)); } } }
        }
        let Some(st) = self.stress.as_mut() else { return };
        // cycle 1: Pass every step; 2: Fail; 3: Skip; 4: mixed. Fast: a click every 4 frames.
        let phase = st.frame % 4;
        let which = match st.cycles { 0 => 0, 1 => 1, 2 => 2, _ => st.clicks % 3 };
        if let Some(r) = self.wiz_btns.get(which) {
            let pos = r.center();
            if phase == 0 {
                raw.events.push(egui::Event::PointerMoved(pos));
                raw.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
            } else if phase == 1 {
                raw.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
                st.clicks += 1;
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        HEARTBEAT.store(epoch_ms(), Ordering::Relaxed);
        MINIMIZED.store(ctx.input(|i| i.viewport().minimized.unwrap_or(false)), Ordering::Relaxed);
        if self.shortcut_ask {
            // first launch on Windows: only the shortcut question until it's answered, then the app starts
            ui::shortcut_prompt(self, &ctx);
            egui::CentralPanel::no_frame().show(ui, |ui| { let r = ui.max_rect(); ui.painter().rect_filled(r, 0.0, ui::pal().bg); });
            if !self.shortcut_ask { self.last_scan = Instant::now() - Duration::from_secs(5); }
            ctx.request_repaint_after(Duration::from_millis(16));
            self.screenshot_tick(&ctx);
            return;
        }
        self.stress_frame(&ctx);
        self.audio.sync();
        self.poll_connection();
        if let Some(c) = &self.ctrl { self.snap = c.snapshot(); }
        else if self.demo { self.demo_state(); }
        else { self.snap.connected = false; }
        if self.kind.xbox() && self.ctrl.is_some() && self.snap.headphones != self.last_headset {
            // Windows adds or removes the headset's sound devices a moment after it is plugged: look again
            self.last_headset = self.snap.headphones;
            self.audio.refresh(); self.audio_msg.clear();
        }
        self.update_tests();
        self.drive_outputs();
        ui::draw(self, ui);
        // Windows: also put anything copied this frame (Copy buttons, Ctrl+C on selected text) on the Win32 clipboard
        #[cfg(windows)]
        {
            let copied: Vec<String> = ctx.output(|o| o.commands.iter().filter_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }).collect());
            if let Some(t) = copied.last() { winclip::set_text(t); }
        }
        if self.cal.unsaved && self.tab != Tab::Calibrate { ui::cal_autosave(self); }
        // the before/after view resets whenever you leave the Calibrate page
        if self.tab != Tab::Calibrate || self.screen != Screen::Tester { self.cal.cmp = [false; 2]; }
        ctx.request_repaint_after(Duration::from_millis(8));

        self.screenshot_tick(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        ui::cal_autosave(self);
        if let Some(mut c) = self.ctrl.take() { c.close(); }
        self.audio.stop_all();
    }
}

impl App {
    fn screenshot_tick(&mut self, ctx: &egui::Context) {
        // automated screenshots (used for the build check)
        if let Some((path, frames)) = self.screenshot.clone() {
            let frames = frames + 1;
            self.screenshot = Some((path.clone(), frames));
            if frames == 40 {
                let path2 = path.clone();
                let ctx2 = ctx.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                    let _ = ui::save_png(&path2, &img);
                    ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
                    ctx2.request_repaint();
                })));
            }
            if frames > 400 { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
        }
    }
}

fn native_options(msaa: u16) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Pad Tester")
            .with_inner_size(std::env::var("PADTESTER_WINSIZE").ok().and_then(|v| { let (a, b) = v.split_once('x')?; Some([a.parse::<f32>().ok()?, b.parse::<f32>().ok()?]) }).unwrap_or([1480.0, 900.0]))
            .with_min_inner_size([1000.0, 640.0])
            .with_icon(ui::app_icon())
            // opens maximised (full screen with the title bar and taskbar kept) unless a size was asked for
            .with_maximized(std::env::var("PADTESTER_WINSIZE").is_err() && std::env::var("PADTESTER_SCREENSHOT").is_err())
            // winit's drag-and-drop puts the UI thread into single-threaded COM, which breaks WASAPI (cpal) audio on that thread
            .with_drag_and_drop(false),
        renderer: eframe::Renderer::Glow,
        depth_buffer: 24,
        multisampling: msaa,
        ..Default::default()
    }
}

fn main() -> eframe::Result<()> {
    install_guards();
    // Prefer 4x MSAA; fall back to no MSAA on GPUs/drivers that refuse it.
    let first = eframe::run_native("Pad Tester", native_options(4), Box::new(|cc| Ok(Box::new(App::new(cc)))));
    match first {
        Err(e) if format!("{e:?}").contains("Glutin") || format!("{e:?}").contains("Config") => {
            eprintln!("Retrying without multisampling: {e:?}");
            eframe::run_native("Pad Tester", native_options(0), Box::new(|cc| Ok(Box::new(App::new(cc)))))
        }
        r => r,
    }
}
