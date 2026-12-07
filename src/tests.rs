//! Test checklist: automatic and operator-confirmed verdicts.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status { Pending, Pass, Fail, Skipped }

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum TestId {
    Connection, Battery, Buttons, LeftStick, RightStick, L2, R2, AdaptiveTriggers, Touchpad, Motion,
    Rumble, HapticActuators, Lightbar, PlayerLeds, MuteLed, Speaker, HeadphoneJack, Mics, HeadsetMic,
}

impl TestId {
    pub const ALL: [TestId; 19] = [
        TestId::Connection, TestId::Battery, TestId::Buttons, TestId::LeftStick, TestId::RightStick, TestId::L2, TestId::R2,
        TestId::AdaptiveTriggers, TestId::Touchpad, TestId::Motion, TestId::Rumble, TestId::HapticActuators,
        TestId::Lightbar, TestId::PlayerLeds, TestId::MuteLed, TestId::Speaker, TestId::HeadphoneJack, TestId::Mics, TestId::HeadsetMic,
    ];
    /// The checks that apply to a controller family, in guided-run order.
    pub fn for_kind(kind: crate::dualsense::PadKind) -> Vec<TestId> {
        TestId::ALL.iter().copied().filter(|t| {
            if kind.xbox() {
                // HapticActuators is the Xbox impulse-trigger motor check
                matches!(t, TestId::Connection | TestId::Battery | TestId::Buttons | TestId::LeftStick | TestId::RightStick | TestId::L2 | TestId::R2
                    | TestId::Rumble | TestId::HapticActuators | TestId::HeadphoneJack | TestId::HeadsetMic)
            } else if kind.switch() {
                // MuteLed is the Home ring light on a Switch Pro
                matches!(t, TestId::Connection | TestId::Battery | TestId::Buttons | TestId::LeftStick | TestId::RightStick | TestId::L2 | TestId::R2
                    | TestId::Motion | TestId::Rumble | TestId::PlayerLeds | TestId::MuteLed)
            } else {
                !kind.ds4() || !matches!(t, TestId::AdaptiveTriggers | TestId::HapticActuators | TestId::PlayerLeds | TestId::MuteLed | TestId::Mics)
            }
        }).collect()
    }
    /// Name as shown for a controller family (Xbox uses LT/RT, impulse triggers and headset wording).
    pub fn label(self, kind: crate::dualsense::PadKind) -> &'static str {
        if kind.xbox() {
            match self {
                TestId::L2 => return "LT trigger travel",
                TestId::R2 => return "RT trigger travel",
                TestId::Rumble => return "Rumble motors (left / right)",
                TestId::HapticActuators => return "Impulse trigger motors (LT / RT)",
                TestId::HeadphoneJack => return "Headset audio output",
                TestId::HeadsetMic => return "Headset microphone",
                TestId::Connection => return "Connection & poll rate",
                _ => {}
            }
        }
        if kind.switch() {
            match self {
                TestId::L2 => return "ZL button",
                TestId::R2 => return "ZR button",
                TestId::Rumble => return "HD Rumble (left / right)",
                TestId::PlayerLeds => return "Player LEDs (4)",
                TestId::MuteLed => return "Home button ring light",
                _ => {}
            }
        }
        self.name()
    }
    pub fn name(self) -> &'static str {
        match self {
            TestId::Connection => "Connection & report rate",
            TestId::Battery => "Battery & charging",
            TestId::Buttons => "All buttons",
            TestId::LeftStick => "Left stick (range, circularity, drift)",
            TestId::RightStick => "Right stick (range, circularity, drift)",
            TestId::L2 => "L2 trigger travel",
            TestId::R2 => "R2 trigger travel",
            TestId::AdaptiveTriggers => "Adaptive trigger motors",
            TestId::Touchpad => "Touchpad (coverage, 2 fingers, click)",
            TestId::Motion => "Gyroscope & accelerometer",
            TestId::Rumble => "Rumble (left / right)",
            TestId::HapticActuators => "Voice-coil haptic actuators",
            TestId::Lightbar => "Lightbar RGB",
            TestId::PlayerLeds => "Player indicator LEDs",
            TestId::MuteLed => "Mute button LED",
            TestId::Speaker => "Built-in speaker",
            TestId::HeadphoneJack => "3.5 mm headphone output",
            TestId::Mics => "Built-in microphones (both)",
            TestId::HeadsetMic => "Headset jack microphone",
        }
    }
    pub fn automatic(self) -> bool {
        matches!(self, TestId::Connection | TestId::Battery | TestId::Buttons | TestId::LeftStick | TestId::RightStick
            | TestId::L2 | TestId::R2 | TestId::Touchpad | TestId::Motion | TestId::Mics | TestId::HeadsetMic)
    }
}

pub struct Tests { pub status: Vec<(TestId, Status)> }

impl Tests {
    pub fn new() -> Self { Self::for_kind(crate::dualsense::PadKind::DualSense) }
    pub fn for_kind(kind: crate::dualsense::PadKind) -> Self { Self { status: TestId::for_kind(kind).into_iter().map(|t| (t, Status::Pending)).collect() } }
    pub fn ids(&self) -> Vec<TestId> { self.status.iter().map(|x| x.0).collect() }
    pub fn get(&self, id: TestId) -> Status { self.status.iter().find(|x| x.0 == id).map(|x| x.1).unwrap_or(Status::Pending) }
    pub fn set(&mut self, id: TestId, s: Status) { if let Some(x) = self.status.iter_mut().find(|x| x.0 == id) { x.1 = s; } }
    /// automatic pass: never overrides an operator's Fail
    pub fn auto(&mut self, id: TestId, pass: bool) {
        if pass && self.get(id) == Status::Pending { self.set(id, Status::Pass); }
    }
    pub fn skipped(&self) -> usize { self.status.iter().filter(|x| x.1 == Status::Skipped).count() }
    pub fn counts(&self) -> (usize, usize, usize) {
        let p = self.status.iter().filter(|x| x.1 == Status::Pass).count();
        let f = self.status.iter().filter(|x| x.1 == Status::Fail).count();
        (p, f, self.status.len())
    }
}
