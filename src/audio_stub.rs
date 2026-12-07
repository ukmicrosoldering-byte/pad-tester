//! Non-Windows stand-in for the audio module (used only for headless rendering checks on Linux).
#![allow(dead_code)]
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone { Off, Sine(f32), Sweep { from: f32, to: f32 }, Pulse(f32), Noise, Melody }
pub struct PlaybackState { pub data: Vec<f32>, pub pos: usize, pub level: f32 }
#[derive(Clone)]
pub struct AudioDevInfo { pub name: String, pub channels: u16, pub rate: u32 }

pub struct Audio {
    pub out_info: Option<AudioDevInfo>,
    pub in_info: Option<AudioDevInfo>,
    pub playback: Arc<Mutex<PlaybackState>>,
    pub status: String,
    pub all_outputs: Vec<String>,
    pub all_inputs: Vec<String>,
    pub out_override: Option<String>,
    pub in_override: Option<String>,
    pub stream_error: Arc<Mutex<String>>,
    pub log: Vec<String>,
    pub mic_since: Option<std::time::Instant>,
}

impl Audio {
    pub fn new() -> Self {
        Self { out_info: None, in_info: None, playback: Arc::new(Mutex::new(PlaybackState { data: vec![], pos: 0, level: 0.0 })),
            status: "Audio tests aren't in the Linux beta yet (Windows and Mac only): mark them Skip".into(), all_outputs: vec![], all_inputs: vec![], out_override: None, in_override: None, stream_error: Arc::new(Mutex::new(String::new())), log: vec![], mic_since: None }
    }
    pub fn refresh(&mut self) {}
    pub fn sync(&mut self) {}
    pub fn has_output(&self) -> bool { false }
    pub fn has_input(&self) -> bool { false }
    pub fn stop_all(&mut self) {}
    pub fn play(&mut self, _t: Tone, _m: u32, _g: f32, _d: f32) -> Result<(), String> { Err("Audio tests aren't in the Linux beta yet (Windows and Mac only): mark them Skip".into()) }
    pub fn output_levels(&self) -> [f32; 8] { [0.0; 8] }
    pub fn tone_playing(&self) -> bool { false }
    pub fn start_mic(&mut self) -> Result<(), String> { Err("Audio tests aren't in the Linux beta yet (Windows and Mac only): mark them Skip".into()) }
    pub fn stop_mic(&mut self) {}
    pub fn mic_running(&self) -> bool { false }
    pub fn mic_peaks(&self) -> Vec<f32> { vec![] }
    pub fn mic_levels_db(&self) -> Vec<f32> { vec![] }
    pub fn start_recording(&mut self, _s: f32) -> Result<(), String> { Err("Audio tests aren't in the Linux beta yet (Windows and Mac only): mark them Skip".into()) }
    pub fn recording(&self) -> bool { false }
    pub fn recorded_seconds(&self) -> f32 { 0.0 }
    pub fn play_recording(&mut self, _c: Option<usize>) -> Result<(), String> { Err("Audio tests aren't in the Linux beta yet (Windows and Mac only): mark them Skip".into()) }
    pub fn play_recording_on_pad(&mut self, _c: Option<usize>) -> Result<(), String> { Err("Audio tests aren't in the Linux beta yet (Windows and Mac only): mark them Skip".into()) }
}
