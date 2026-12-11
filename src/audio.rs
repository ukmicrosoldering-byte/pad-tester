//! Audio tests through the controller's USB audio interface (WASAPI via cpal).
//! Output channels on the DualSense USB audio device: 1/2 = headphone jack / speaker (routed by the
//! controller's audio path setting), 3/4 = left / right voice-coil haptic actuators.
//! Input: built-in microphone array (2 mics) or the headset-jack mic, selected by the controller.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    Off,
    Sine(f32),
    Sweep { from: f32, to: f32 },
    Pulse(f32),
    Noise,
    Melody,
    /// the last microphone recording (Gen::sample), played on the controller's own speaker
    Sample,
}

pub struct Gen {
    pub tone: Tone,
    pub mask: u32,
    pub gain: f32,
    pub duration: f32,
    t: f64,
    phase: f64,
    sr: f64,
    pub levels: [f32; 8],
    noise: u32,
    pub sample: Vec<f32>,
    pub sample_sr: f64,
}

impl Gen {
    fn new() -> Self { Self { tone: Tone::Off, mask: 0, gain: 0.5, duration: 0.0, t: 0.0, phase: 0.0, sr: 48000.0, levels: [0.0; 8], noise: 22222, sample: vec![], sample_sr: 48000.0 } }
    fn next(&mut self) -> f32 {
        if self.tone == Tone::Off { return 0.0; }
        let dur = self.duration.max(0.01) as f64;
        if self.t >= dur { self.tone = Tone::Off; return 0.0; }
        if self.tone == Tone::Sample {
            let i = (self.t * self.sample_sr) as usize;
            self.t += 1.0 / self.sr;
            return self.sample.get(i).copied().unwrap_or(0.0) * self.gain;
        }
        let p = self.t / dur;
        let env = ((self.t / 0.02).min(1.0) * ((dur - self.t) / 0.02).min(1.0)) as f32;
        let freq = match self.tone {
            Tone::Sine(f) | Tone::Pulse(f) => f as f64,
            Tone::Sweep { from, to } => from as f64 * ((to as f64 / from as f64).powf(p)),
            Tone::Melody => [523.25, 659.25, 783.99, 1046.5][((p * 4.0) as usize).min(3)],
            _ => 440.0,
        };
        self.phase = (self.phase + freq / self.sr).fract();
        let s = match self.tone {
            Tone::Noise => { self.noise ^= self.noise << 13; self.noise ^= self.noise >> 17; self.noise ^= self.noise << 5; (self.noise as f32 / u32::MAX as f32) * 2.0 - 1.0 }
            Tone::Pulse(_) => { let gate = ((self.t * 4.0).fract() < 0.35) as i32 as f32; (self.phase * std::f64::consts::TAU).sin() as f32 * gate }
            _ => (self.phase * std::f64::consts::TAU).sin() as f32,
        };
        self.t += 1.0 / self.sr;
        s * env * self.gain
    }
    pub fn playing(&self) -> bool { self.tone != Tone::Off }
}

pub struct MicState {
    pub peaks: Vec<f32>,
    /// RMS level per channel over the last callback block (steadier than peaks)
    pub rms: Vec<f32>,
    pub rec_secs: f32,
    pub recording: bool,
    pub rec: Vec<f32>,
    pub rec_channels: usize,
    pub rec_rate: u32,
    pub rec_limit: usize,
}

pub struct PlaybackState { pub data: Vec<f32>, pub pos: usize, pub level: f32 }

#[derive(Clone)]
pub struct AudioDevInfo { pub name: String, pub channels: u16, pub rate: u32 }

/// Commands for the audio thread. All WASAPI work happens on that one thread: the UI thread's COM
/// apartment (set up by the window system, accessibility and clipboard code) can stop WASAPI there.
enum Cmd {
    Refresh(Option<String>, Option<String>),
    Play,
    StopAll,
    StartMic,
    StopMic,
    PlayRec(Option<usize>),
}

#[derive(Default)]
struct Shared {
    out_info: Option<AudioDevInfo>,
    in_info: Option<AudioDevInfo>,
    status: String,
    all_outputs: Vec<String>,
    all_inputs: Vec<String>,
    log: Vec<String>,
    mic_running: bool,
}

pub struct Audio {
    tx: std::sync::mpsc::Sender<Cmd>,
    shared: Arc<Mutex<Shared>>,
    pub gen: Arc<Mutex<Gen>>,
    pub mic: Arc<Mutex<MicState>>,
    pub playback: Arc<Mutex<PlaybackState>>,
    pub out_info: Option<AudioDevInfo>,
    pub in_info: Option<AudioDevInfo>,
    pub status: String,
    pub all_outputs: Vec<String>,
    pub all_inputs: Vec<String>,
    /// user-chosen endpoints when automatic detection picks the wrong one (or none)
    pub out_override: Option<String>,
    pub in_override: Option<String>,
    /// last error reported by the audio thread or a running stream
    pub stream_error: Arc<Mutex<String>>,
    /// step-by-step diagnostics (shown in the Audio tab, copyable)
    pub log: Vec<String>,
    mic_on: bool,
    pub mic_since: Option<std::time::Instant>,
}

fn dev_name(d: &cpal::Device) -> String { d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| "?".into()) }

/// Every name Windows has for the endpoint (friendly name, device description, interface name)
fn dev_names(d: &cpal::Device) -> String {
    match d.description() {
        Ok(x) => {
            let mut v = vec![x.name().to_string()];
            if let Some(m) = x.manufacturer() { v.push(m.to_string()); }
            if let Some(m) = x.driver() { v.push(m.to_string()); }
            v.extend(x.extended().map(|s| s.to_string()));
            v.join(" | ")
        }
        Err(_) => "?".into(),
    }
}

fn is_pad(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("wireless controller") || n.contains("dualsense") || n.contains("xbox controller")
}

impl Audio {
    pub fn new() -> Self {
        let shared = Arc::new(Mutex::new(Shared { status: "Looking for controller audio...".into(), ..Default::default() }));
        let gen = Arc::new(Mutex::new(Gen::new()));
        let mic = Arc::new(Mutex::new(MicState { peaks: vec![], rms: vec![], rec_secs: 4.0, recording: false, rec: vec![], rec_channels: 1, rec_rate: 48000, rec_limit: 0 }));
        let playback = Arc::new(Mutex::new(PlaybackState { data: vec![], pos: 0, level: 0.0 }));
        let err = Arc::new(Mutex::new(String::new()));
        let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
        {
            let (shared, gen, mic, playback, err) = (shared.clone(), gen.clone(), mic.clone(), playback.clone(), err.clone());
            let _ = std::thread::Builder::new().name("audio".into()).spawn(move || worker(rx, shared, gen, mic, playback, err));
        }
        let a = Audio {
            tx, shared, gen, mic, playback, out_info: None, in_info: None, status: String::new(), all_outputs: vec![], all_inputs: vec![],
            out_override: None, in_override: None, stream_error: err, log: vec![], mic_on: false, mic_since: None,
        };
        let _ = a.tx.send(Cmd::Refresh(None, None));
        a
    }

    /// Copy the audio thread's state into the fields the UI reads. Call once per frame.
    pub fn sync(&mut self) {
        if let Ok(s) = self.shared.lock() {
            self.out_info = s.out_info.clone();
            self.in_info = s.in_info.clone();
            self.status = s.status.clone();
            self.all_outputs = s.all_outputs.clone();
            self.all_inputs = s.all_inputs.clone();
            self.log = s.log.clone();
            self.mic_on = s.mic_running;
        }
        if !self.mic_on { self.mic_since = None; }
    }

    pub fn refresh(&mut self) {
        // a rescan starts clean: old errors belonged to the devices that were there before
        if let Ok(mut e) = self.stream_error.lock() { e.clear(); }
        let _ = self.tx.send(Cmd::Refresh(self.out_override.clone(), self.in_override.clone()));
    }

    pub fn has_output(&self) -> bool { self.out_info.is_some() }
    pub fn has_input(&self) -> bool { self.in_info.is_some() }

    pub fn stop_all(&mut self) {
        if let Ok(mut g) = self.gen.lock() { g.tone = Tone::Off; }
        let _ = self.tx.send(Cmd::StopAll);
    }

    /// Play a test signal on the given output channels of the controller (bit mask, bit0 = channel 1).
    pub fn play(&mut self, tone: Tone, mask: u32, gain: f32, duration: f32) -> Result<(), String> {
        if self.out_info.is_none() { return Err("Controller audio output not found (USB required). Pick it under Audio devices if it is listed.".into()); }
        if let Ok(mut e) = self.stream_error.lock() { e.clear(); }
        {
            let mut g = self.gen.lock().unwrap_or_else(|e| e.into_inner());
            g.tone = tone; g.mask = mask; g.gain = gain; g.duration = duration; g.t = 0.0; g.phase = 0.0;
        }
        self.tx.send(Cmd::Play).map_err(|_| "audio thread stopped".to_string())
    }

    pub fn output_levels(&self) -> [f32; 8] { self.gen.lock().map(|g| g.levels).unwrap_or([0.0; 8]) }
    pub fn tone_playing(&self) -> bool { self.gen.lock().map(|g| g.playing()).unwrap_or(false) }

    pub fn start_mic(&mut self) -> Result<(), String> {
        if self.in_info.is_none() { return Err("Controller microphone not found (USB required). Pick it under Audio devices if it is listed.".into()); }
        if let Ok(mut e) = self.stream_error.lock() { e.clear(); }
        self.mic_on = true;
        self.mic_since.get_or_insert_with(std::time::Instant::now);
        self.tx.send(Cmd::StartMic).map_err(|_| "audio thread stopped".to_string())
    }

    pub fn stop_mic(&mut self) { self.mic_on = false; self.mic_since = None; let _ = self.tx.send(Cmd::StopMic); }
    pub fn mic_running(&self) -> bool { self.mic_on }

    /// Per-channel RMS level in dBFS (empty when not listening).
    pub fn mic_levels_db(&self) -> Vec<f32> { if self.mic_on { self.mic.lock().map(|m| m.rms.iter().map(|v| 20.0 * v.max(1e-6).log10()).collect()).unwrap_or_default() } else { vec![] } }
    pub fn mic_peaks(&self) -> Vec<f32> { if self.mic_on { self.mic.lock().map(|m| m.peaks.clone()).unwrap_or_default() } else { vec![] } }

    pub fn start_recording(&mut self, seconds: f32) -> Result<(), String> {
        self.start_mic()?;
        let mut m = self.mic.lock().unwrap_or_else(|e| e.into_inner());
        m.rec.clear();
        m.rec_secs = seconds;
        m.rec_limit = (seconds * m.rec_rate as f32) as usize * m.rec_channels.max(1);
        m.recording = true;
        Ok(())
    }
    pub fn recording(&self) -> bool { self.mic.lock().map(|m| m.recording).unwrap_or(false) }
    pub fn recorded_seconds(&self) -> f32 {
        self.mic.lock().map(|m| m.rec.len() as f32 / (m.rec_channels.max(1) as f32 * m.rec_rate.max(1) as f32)).unwrap_or(0.0)
    }

    /// The last recording as one channel (None = both mics mixed), normalised, at its own sample rate.
    fn recording_mono(&self, channel: Option<usize>) -> (Vec<f32>, u32) {
        let m = self.mic.lock().unwrap_or_else(|e| e.into_inner());
        let ch = m.rec_channels.max(1);
        let mut v: Vec<f32> = m.rec.chunks(ch).map(|f| match channel { Some(i) if i < f.len() => f[i], _ => f.iter().sum::<f32>() / f.len() as f32 }).collect();
        let peak = v.iter().fold(0.0f32, |a, &b| a.max(b.abs())).max(1e-4);
        let g = (0.8 / peak).min(20.0);
        for s in v.iter_mut() { *s *= g; }
        (v, m.rec_rate)
    }

    /// Play back the recording on the controller's own speaker (output channels 1/2; the caller routes the
    /// controller's audio path to the speaker). The microphone is stopped first so the speaker can't feed back.
    pub fn play_recording_on_pad(&mut self, channel: Option<usize>) -> Result<(), String> {
        if self.mic.lock().map(|m| m.rec.is_empty()).unwrap_or(true) { return Err("Nothing recorded yet".into()); }
        if self.out_info.is_none() { return Err("Controller audio output not found (USB required).".into()); }
        if self.mic_on { self.stop_mic(); }
        let (mono, rate) = self.recording_mono(channel);
        if let Ok(mut e) = self.stream_error.lock() { e.clear(); }
        {
            let mut g = self.gen.lock().unwrap_or_else(|e| e.into_inner());
            // played at the recording's own rate whatever rate the output stream opens with
            g.sample_sr = rate.max(8000) as f64;
            g.duration = mono.len() as f32 / g.sample_sr as f32 + 0.05;
            g.sample = mono;
            g.tone = Tone::Sample; g.mask = 0b0011; g.gain = 0.9; g.t = 0.0; g.phase = 0.0;
        }
        self.tx.send(Cmd::Play).map_err(|_| "audio thread stopped".to_string())
    }

    /// Play back the recording on the PC's default speakers. channel: None = mix, Some(i) = only mic i.
    pub fn play_recording(&mut self, channel: Option<usize>) -> Result<(), String> {
        if self.mic.lock().map(|m| m.rec.is_empty()).unwrap_or(true) { return Err("Nothing recorded yet".into()); }
        self.tx.send(Cmd::PlayRec(channel)).map_err(|_| "audio thread stopped".to_string())
    }
}

fn worker(rx: std::sync::mpsc::Receiver<Cmd>, shared: Arc<Mutex<Shared>>, gen: Arc<Mutex<Gen>>, mic: Arc<Mutex<MicState>>, playback: Arc<Mutex<PlaybackState>>, err: Arc<Mutex<String>>) {
    let host = cpal::default_host();
    let mut out_dev: Option<cpal::Device> = None;
    let mut in_dev: Option<cpal::Device> = None;
    let mut out_stream: Option<Stream> = None;
    let mut in_stream: Option<Stream> = None;
    let mut play_stream: Option<Stream> = None;
    let log = |shared: &Arc<Mutex<Shared>>, s: String| { if let Ok(mut x) = shared.lock() { x.log.push(s); let n = x.log.len(); if n > 60 { x.log.drain(0..n - 60); } } };
    let set_err = |s: &str| { if let Ok(mut e) = err.lock() { *e = s.to_string(); } };
    log(&shared, format!("audio host: {:?}", host.id()));
    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Refresh(o_ov, i_ov) => {
                out_stream = None; in_stream = None; play_stream = None;
                out_dev = None; in_dev = None;
                let (mut outs, mut ins) = (vec![], vec![]);
                let (mut out_info, mut in_info) = (None, None);
                match host.output_devices() {
                    Ok(devs) => for d in devs {
                        let n = dev_name(&d);
                        let hit = match &o_ov { Some(o) => *o == n, None => is_pad(&dev_names(&d)) };
                        if out_dev.is_none() && hit {
                            let (ch, rate) = d.default_output_config().map(|c| (c.channels(), c.sample_rate())).unwrap_or((0, 0));
                            out_info = Some(AudioDevInfo { name: n.clone(), channels: ch, rate });
                            log(&shared, format!("output: {} ({} ch, {} Hz default)", dev_names(&d), ch, rate));
                            out_dev = Some(d);
                        }
                        outs.push(n);
                    },
                    Err(e) => log(&shared, format!("cannot list outputs: {e}")),
                }
                match host.input_devices() {
                    Ok(devs) => for d in devs {
                        let n = dev_name(&d);
                        let hit = match &i_ov { Some(o) => *o == n, None => is_pad(&dev_names(&d)) };
                        if in_dev.is_none() && hit {
                            let (ch, rate) = d.default_input_config().map(|c| (c.channels(), c.sample_rate())).unwrap_or((0, 0));
                            in_info = Some(AudioDevInfo { name: n.clone(), channels: ch, rate });
                            log(&shared, format!("input: {} ({} ch, {} Hz default)", dev_names(&d), ch, rate));
                            in_dev = Some(d);
                        }
                        ins.push(n);
                    },
                    Err(e) => log(&shared, format!("cannot list inputs: {e}")),
                }
                // the actuators need 4 output channels: report the widest the endpoint accepts
                if let (Some(d), Some(info)) = (&out_dev, out_info.as_mut()) {
                    if let Ok(r) = d.supported_output_configs() { for c in r { info.channels = info.channels.max(c.channels()); } }
                }
                let status = match (&out_info, &in_info) {
                    (Some(_), Some(_)) => "Controller audio found",
                    (Some(_), None) => "Controller speaker found, microphone not found",
                    (None, Some(_)) => "Controller microphone found, speaker not found",
                    (None, None) => "No controller audio device. Connect the controller with a USB cable (Windows has no controller audio over Bluetooth).",
                };
                if let Ok(mut s) = shared.lock() {
                    s.out_info = out_info; s.in_info = in_info; s.all_outputs = outs; s.all_inputs = ins;
                    s.status = status.into(); s.mic_running = false;
                }
            }
            Cmd::Play => {
                if err.lock().map(|e| !e.is_empty()).unwrap_or(false) { out_stream = None; }
                if out_stream.is_none() {
                    let Some(dev) = out_dev.as_ref() else { set_err("Controller audio output not found"); continue };
                    let mut last = String::new();
                    for (cfg, fmt) in output_candidates(dev) {
                        let desc = format!("{} ch {:?} {} Hz", cfg.channels, fmt, cfg.sample_rate);
                        if let Ok(mut g) = gen.lock() { g.sr = cfg.sample_rate as f64; }
                        let r = match fmt {
                            SampleFormat::F32 => build_gen_stream::<f32>(dev, cfg.clone(), gen.clone(), err.clone()),
                            SampleFormat::I16 => build_gen_stream::<i16>(dev, cfg.clone(), gen.clone(), err.clone()),
                            SampleFormat::I32 => build_gen_stream::<i32>(dev, cfg.clone(), gen.clone(), err.clone()),
                            SampleFormat::U8 => build_gen_stream::<u8>(dev, cfg.clone(), gen.clone(), err.clone()),
                            f => Err(format!("unsupported format {f:?}")),
                        };
                        match r.and_then(|s| s.play().map(|_| s).map_err(|e| e.to_string())) {
                            Ok(s) => {
                                log(&shared, format!("output stream open: {desc}"));
                                if let Ok(mut x) = shared.lock() { if let Some(i) = x.out_info.as_mut() { i.channels = cfg.channels; i.rate = cfg.sample_rate; } }
                                out_stream = Some(s);
                                break;
                            }
                            Err(e) => { log(&shared, format!("output {desc} failed: {e}")); last = e; }
                        }
                    }
                    if out_stream.is_none() { set_err(&format!("Could not open the controller's audio output: {last}")); }
                }
            }
            Cmd::StopAll => { out_stream = None; play_stream = None; }
            Cmd::StartMic => {
                if in_stream.is_some() { continue; }
                let Some(dev) = in_dev.as_ref() else { set_err("Controller microphone not found"); continue };
                let mut last = String::new();
                for (cfg, fmt) in input_candidates(dev) {
                    let desc = format!("{} ch {:?} {} Hz", cfg.channels, fmt, cfg.sample_rate);
                    if let Ok(mut m) = mic.lock() { m.peaks = vec![0.0; cfg.channels as usize]; m.rec_channels = cfg.channels as usize; m.rec_rate = cfg.sample_rate; }
                    let r = match fmt {
                        SampleFormat::F32 => build_mic_stream::<f32>(dev, cfg.clone(), mic.clone(), err.clone()),
                        SampleFormat::I16 => build_mic_stream::<i16>(dev, cfg.clone(), mic.clone(), err.clone()),
                        SampleFormat::I32 => build_mic_stream::<i32>(dev, cfg.clone(), mic.clone(), err.clone()),
                        SampleFormat::U8 => build_mic_stream::<u8>(dev, cfg.clone(), mic.clone(), err.clone()),
                        f => Err(format!("unsupported format {f:?}")),
                    };
                    match r.and_then(|s| s.play().map(|_| s).map_err(|e| e.to_string())) {
                        Ok(s) => { log(&shared, format!("mic stream open: {desc}")); in_stream = Some(s); break; }
                        Err(e) => { log(&shared, format!("mic {desc} failed: {e}")); last = e; }
                    }
                }
                let ok = in_stream.is_some();
                if !ok { set_err(&format!("Could not open the controller microphone: {last}")); }
                if let Ok(mut s) = shared.lock() { s.mic_running = ok; }
            }
            Cmd::StopMic => { in_stream = None; if let Ok(mut s) = shared.lock() { s.mic_running = false; } if let Ok(mut m) = mic.lock() { m.recording = false; } }
            Cmd::PlayRec(channel) => {
                let (mono, rate) = {
                    let m = mic.lock().unwrap_or_else(|e| e.into_inner());
                    let ch = m.rec_channels.max(1);
                    let mut v: Vec<f32> = m.rec.chunks(ch).map(|f| match channel {
                        Some(i) if i < f.len() => f[i],
                        _ => f.iter().sum::<f32>() / f.len() as f32,
                    }).collect();
                    let peak = v.iter().fold(0.0f32, |a, &b| a.max(b.abs())).max(1e-4);
                    let g = (0.8 / peak).min(20.0);
                    for s in v.iter_mut() { *s *= g; }
                    (v, m.rec_rate)
                };
                if mono.is_empty() { continue; }
                let Some(dev) = host.default_output_device() else { set_err("No PC speakers found"); continue };
                let Ok(def) = dev.default_output_config() else { set_err("PC speakers have no usable format"); continue };
                let config = def.config();
                let ratio = rate as f64 / config.sample_rate as f64;
                let n = (mono.len() as f64 / ratio) as usize;
                let data: Vec<f32> = (0..n).map(|i| mono[((i as f64 * ratio) as usize).min(mono.len() - 1)]).collect();
                if let Ok(mut p) = playback.lock() { p.data = data; p.pos = 0; }
                let channels = config.channels as usize;
                let r = match def.sample_format() {
                    SampleFormat::F32 => build_play_stream::<f32>(&dev, config, playback.clone(), channels),
                    SampleFormat::I16 => build_play_stream::<i16>(&dev, config, playback.clone(), channels),
                    SampleFormat::I32 => build_play_stream::<i32>(&dev, config, playback.clone(), channels),
                    f => Err(format!("Unsupported sample format {f:?}")),
                };
                match r.and_then(|s| s.play().map(|_| s).map_err(|e| e.to_string())) {
                    Ok(s) => play_stream = Some(s),
                    Err(e) => set_err(&format!("Playback failed: {e}")),
                }
            }
        }
    }
}

/// Output formats to try, best first: 4 channels (speaker/headphones + both actuators) at 48 kHz, then the
/// endpoint's own mix format, then 4 channels at the mix format's rate.
fn output_candidates(dev: &cpal::Device) -> Vec<(StreamConfig, SampleFormat)> {
    let mut v: Vec<(StreamConfig, SampleFormat)> = vec![];
    let def = dev.default_output_config().ok();
    if let Ok(ranges) = dev.supported_output_configs() {
        let mut r: Vec<_> = ranges.filter(|r| r.channels() >= 4 && r.min_sample_rate() <= 48000 && r.max_sample_rate() >= 48000).collect();
        r.sort_by_key(|c| (c.channels() != 4, c.sample_format() != SampleFormat::F32));
        for c in r { let c = c.with_sample_rate(48000); v.push((c.config(), c.sample_format())); }
    }
    if let Some(d) = &def {
        v.push((d.config(), d.sample_format()));
        if d.channels() < 4 { v.push((StreamConfig { channels: 4, sample_rate: d.sample_rate(), buffer_size: cpal::BufferSize::Default }, d.sample_format())); }
    }
    // last resort (DualShock 4: stereo only, usually 32 kHz): every format the endpoint lists, at its own rate
    if let Ok(ranges) = dev.supported_output_configs() {
        for c in ranges { let r = if c.min_sample_rate() <= 48000 && c.max_sample_rate() >= 48000 { 48000 } else { c.max_sample_rate() }; let c = c.with_sample_rate(r); v.push((c.config(), c.sample_format())); }
    }
    let mut seen = vec![];
    v.retain(|(c, f)| { let k = (c.channels, c.sample_rate, *f); if seen.contains(&k) { false } else { seen.push(k); true } });
    v
}

/// Input formats to try: the endpoint's mix format first, then 2-channel, then anything at 48 kHz.
fn input_candidates(dev: &cpal::Device) -> Vec<(StreamConfig, SampleFormat)> {
    let mut v: Vec<(StreamConfig, SampleFormat)> = vec![];
    let def = dev.default_input_config().ok();
    if let Some(d) = &def { v.push((d.config(), d.sample_format())); }
    if let Ok(ranges) = dev.supported_input_configs() {
        let rate = def.as_ref().map(|d| d.sample_rate()).unwrap_or(48000);
        let mut r: Vec<_> = ranges.filter(|r| r.min_sample_rate() <= rate && r.max_sample_rate() >= rate).collect();
        r.sort_by_key(|c| (c.channels() != 2, c.sample_format() != SampleFormat::F32));
        for c in r { let c = c.with_sample_rate(rate); v.push((c.config(), c.sample_format())); }
    }
    // last resort (DualShock 4 headset mic: mono, usually 16 kHz): every format the endpoint lists, at its own rate
    if let Ok(ranges) = dev.supported_input_configs() {
        for c in ranges { let r = c.max_sample_rate(); let c = c.with_sample_rate(r); v.push((c.config(), c.sample_format())); }
    }
    let mut seen = vec![];
    v.retain(|(c, f)| { let k = (c.channels, c.sample_rate, *f); if seen.contains(&k) { false } else { seen.push(k); true } });
    v
}

fn build_gen_stream<T>(dev: &cpal::Device, config: StreamConfig, gen: Arc<Mutex<Gen>>, err: Arc<Mutex<String>>) -> Result<Stream, String>
where T: SizedSample + FromSample<f32> {
    let ch = config.channels as usize;
    dev.build_output_stream::<T, _, _>(
        config,
        move |data: &mut [T], _| {
            let mut g = gen.lock().unwrap_or_else(|e| e.into_inner());
            let mut peak = [0.0f32; 8];
            for frame in data.chunks_mut(ch) {
                let s = g.next();
                for (c, out) in frame.iter_mut().enumerate() {
                    let v = if g.mask & (1 << c) != 0 { s } else { 0.0 };
                    if c < 8 { peak[c] = peak[c].max(v.abs()); }
                    *out = T::from_sample(v);
                }
            }
            for c in 0..8 { g.levels[c] = g.levels[c] * 0.6 + peak[c] * 0.4; }
        },
        move |e| { let t = e.to_string(); if is_xrun(&t) { return; } if let Ok(mut x) = err.lock() { *x = format!("Output stream error: {t}"); } },
        None,
    ).map_err(|e| e.to_string())
}

/// A buffer underrun/overrun ("xrun") is a momentary glitch: Windows hands the app audio a little late or early
/// (common with Xbox headsets over the wireless adapter). Sound carries on, so it isn't shown as an error.
fn is_xrun(t: &str) -> bool { let t = t.to_lowercase(); t.contains("underrun") || t.contains("overrun") || t.contains("xrun") || t.contains("glitch") }

fn build_mic_stream<T>(dev: &cpal::Device, config: StreamConfig, mic: Arc<Mutex<MicState>>, err: Arc<Mutex<String>>) -> Result<Stream, String>
where T: SizedSample, f32: FromSample<T> {
    let ch = config.channels as usize;
    dev.build_input_stream::<T, _, _>(
        config,
        move |data: &[T], _| {
            let mut m = mic.lock().unwrap_or_else(|e| e.into_inner());
            let mut peak = vec![0.0f32; ch];
            let mut sq = vec![0.0f32; ch];
            for frame in data.chunks(ch) {
                for (c, s) in frame.iter().enumerate() {
                    let v: f32 = <f32 as FromSample<T>>::from_sample_(*s);
                    peak[c] = peak[c].max(v.abs());
                    sq[c] += v * v;
                    if m.recording { m.rec.push(v); }
                }
            }
            // the limit follows the format the stream actually opened with
            let limit = (m.rec_secs * m.rec_rate.max(8000) as f32) as usize * ch;
            if m.recording && m.rec.len() >= limit { m.recording = false; }
            if m.peaks.len() != ch { m.peaks = vec![0.0; ch]; }
            if m.rms.len() != ch { m.rms = vec![0.0; ch]; }
            let frames = (data.len() / ch.max(1)).max(1) as f32;
            for c in 0..ch { m.peaks[c] = (m.peaks[c] * 0.85).max(peak[c]); m.rms[c] = (sq[c] / frames).sqrt(); }
        },
        move |e| { let t = e.to_string(); if is_xrun(&t) { return; } if let Ok(mut x) = err.lock() { *x = format!("Microphone stream error: {t}"); } },
        None,
    ).map_err(|e| e.to_string())
}

fn build_play_stream<T>(dev: &cpal::Device, config: StreamConfig, pb: Arc<Mutex<PlaybackState>>, ch: usize) -> Result<Stream, String>
where T: SizedSample + FromSample<f32> {
    dev.build_output_stream::<T, _, _>(
        config,
        move |data: &mut [T], _| {
            let mut p = pb.lock().unwrap_or_else(|e| e.into_inner());
            let mut peak = 0.0f32;
            for frame in data.chunks_mut(ch) {
                let s = if p.pos < p.data.len() { let v = p.data[p.pos]; p.pos += 1; v } else { 0.0 };
                peak = peak.max(s.abs());
                for out in frame.iter_mut() { *out = T::from_sample(s); }
            }
            p.level = peak;
        },
        |e| eprintln!("playback error: {e}"),
        None,
    ).map_err(|e| e.to_string())
}
