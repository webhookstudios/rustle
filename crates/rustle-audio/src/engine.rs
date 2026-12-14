//! Real-time cross-platform cpal audio output, input device selection, live monitoring & recording.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustle_core::loops::LoopItem;
use rustle_core::model::{AudioAsset, DrumKit, Song};

use crate::midi_in::{MidiEvent, MidiInputManager};
use crate::render::SongRenderer;
use crate::tuner::{TunerReading, detect_pitch};

#[derive(Clone, Debug, Default)]
pub struct EngineSnapshot {
    pub playing: bool,
    pub count_in_beats_left: f64,
    pub playhead_beat: f64,
    pub master_peaks: [f32; 2],
    pub track_peaks: BTreeMap<u64, f32>,
    pub mic_peak: f32,
    pub live_rec_peaks: Vec<f32>,
    pub live_rec_duration: f64,
    pub tuner: Option<TunerReading>,
    pub auditioning_loop_id: Option<String>,
    pub output_error: Option<String>,
    pub input_device_name: Option<String>,
    pub sample_rate: u32,
}

pub struct RecordedTake {
    pub asset: AudioAsset,
}

struct MicState {
    recording: AtomicBool,
    monitoring: AtomicBool,
    tuner_enabled: AtomicBool,
    peak: AtomicU32,
    sample_rate: AtomicU32,
    samples: Mutex<Vec<f32>>,
    live_peaks: Mutex<Vec<f32>>,
    monitor_ring: Mutex<VecDeque<f32>>,
    tuner_ring: Mutex<VecDeque<f32>>,
}

pub struct AudioEngine {
    renderer: Arc<Mutex<SongRenderer>>,
    mic: Arc<MicState>,
    _out_stream: Option<cpal::Stream>,
    _in_stream: Option<cpal::Stream>,
    output_error: Option<String>,
    input_device_name: Option<String>,
    audition_id: Option<String>,
    midi_in: Mutex<MidiInputManager>,
}

impl AudioEngine {
    pub fn new(initial_song: Song) -> Self {
        let host = cpal::default_host();
        let out_dev = host.default_output_device();
        let out_cfg = out_dev.as_ref().and_then(|d| d.default_output_config().ok());
        let (out_rate, out_ch, out_fmt) = match &out_cfg {
            Some(c) => (c.sample_rate(), c.channels() as usize, Some(c.sample_format())),
            None => (44_100, 2, None),
        };

        let renderer = Arc::new(Mutex::new(SongRenderer::new(out_rate, initial_song)));
        let mic = Arc::new(MicState {
            recording: AtomicBool::new(false),
            monitoring: AtomicBool::new(false),
            tuner_enabled: AtomicBool::new(false),
            peak: AtomicU32::new(0.0f32.to_bits()),
            sample_rate: AtomicU32::new(44_100),
            samples: Mutex::new(Vec::new()),
            live_peaks: Mutex::new(Vec::new()),
            monitor_ring: Mutex::new(VecDeque::with_capacity(4096)),
            tuner_ring: Mutex::new(VecDeque::with_capacity(2048)),
        });

        let mut output_error = None;
        let out_stream = match (out_dev, out_cfg, out_fmt) {
            (Some(dev), Some(cfg), Some(fmt)) => {
                let sc: cpal::StreamConfig = cfg.config();
                let built = match fmt {
                    cpal::SampleFormat::F32 => {
                        build_out::<f32>(&dev, sc, out_ch, renderer.clone(), mic.clone())
                    }
                    cpal::SampleFormat::I16 => {
                        build_out::<i16>(&dev, sc, out_ch, renderer.clone(), mic.clone())
                    }
                    cpal::SampleFormat::U16 => {
                        build_out::<u16>(&dev, sc, out_ch, renderer.clone(), mic.clone())
                    }
                    cpal::SampleFormat::I32 => {
                        build_out::<i32>(&dev, sc, out_ch, renderer.clone(), mic.clone())
                    }
                    other => Err(format!("Unsupported audio output format: {other:?}")),
                };
                match built {
                    Ok(s) => {
                        let _ = s.play();
                        Some(s)
                    }
                    Err(e) => {
                        output_error = Some(e);
                        None
                    }
                }
            }
            _ => {
                output_error = Some("No audio output device found.".to_string());
                None
            }
        };

        let mut engine = Self {
            renderer,
            mic,
            _out_stream: out_stream,
            _in_stream: None,
            output_error,
            input_device_name: None,
            audition_id: None,
            midi_in: Mutex::new(MidiInputManager::new()),
        };
        let _ = engine.select_input_device(None);
        engine
    }

    pub fn list_input_devices(&self) -> Vec<String> {
        enumerate_input_devices()
    }

    pub fn select_input_device(&mut self, device_name: Option<&str>) -> Result<Option<String>, String> {
        self._in_stream = None;
        self.input_device_name = None;
        let host = cpal::default_host();
        let candidates = find_input_candidates(&host, device_name);
        let mut last_err: Option<String> = None;

        for dev in candidates {
            let name = dev
                .description()
                .ok()
                .map(|desc| desc.name().trim().to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "Audio Input".to_string());
            let Ok(cfg) = dev.default_input_config() else {
                continue;
            };
            self.mic.sample_rate.store(cfg.sample_rate(), Ordering::Relaxed);
            let fmt = cfg.sample_format();
            let ch = cfg.channels() as usize;
            let sc: cpal::StreamConfig = cfg.config();

            let built = match fmt {
                cpal::SampleFormat::F32 => build_in::<f32>(&dev, sc, ch, self.mic.clone()),
                cpal::SampleFormat::I16 => build_in::<i16>(&dev, sc, ch, self.mic.clone()),
                cpal::SampleFormat::U16 => build_in::<u16>(&dev, sc, ch, self.mic.clone()),
                cpal::SampleFormat::I32 => build_in::<i32>(&dev, sc, ch, self.mic.clone()),
                _ => Err("Unsupported input format".to_string()),
            };
            match built {
                Ok(stream) => {
                    let _ = stream.play();
                    self._in_stream = Some(stream);
                    self.input_device_name = Some(name.clone());
                    return Ok(Some(name));
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        if let Some(e) = last_err {
            Err(e)
        } else {
            Ok(None)
        }
    }

    pub fn set_input_monitoring(&self, enabled: bool) {
        self.mic.monitoring.store(enabled, Ordering::Relaxed);
        if !enabled && let Ok(mut ring) = self.mic.monitor_ring.lock() {
            ring.clear();
        }
    }

    pub fn set_tuner_enabled(&self, enabled: bool) {
        self.mic.tuner_enabled.store(enabled, Ordering::Relaxed);
        if !enabled && let Ok(mut ring) = self.mic.tuner_ring.lock() {
            ring.clear();
        }
    }

    pub fn sync_song(&self, song: &Song) {
        if let Ok(mut r) = self.renderer.lock() {
            r.sync_song(song.clone());
        }
    }

    pub fn play(&self) {
        if let Ok(mut r) = self.renderer.lock() {
            r.set_playing(true);
        }
    }

    pub fn pause(&self) {
        if let Ok(mut r) = self.renderer.lock() {
            r.set_playing(false);
        }
    }

    pub fn stop(&self) {
        if let Ok(mut r) = self.renderer.lock() {
            r.stop();
        }
    }

    pub fn seek_beat(&self, beat: f64) {
        if let Ok(mut r) = self.renderer.lock() {
            r.seek_beat(beat);
        }
    }

    pub fn set_metronome(&self, on: bool) {
        if let Ok(mut r) = self.renderer.lock() {
            r.set_metronome(on);
        }
    }

    pub fn start_count_in(&self, beats: f64) {
        if let Ok(mut r) = self.renderer.lock() {
            r.start_count_in(beats);
        }
    }

    pub fn live_note_on(&self, track_id: Option<u64>, pitch: u8, velocity: u8) {
        if let Ok(mut r) = self.renderer.lock() {
            r.live_note_on(track_id, pitch, velocity);
        }
    }

    pub fn live_note_off(&self, track_id: Option<u64>, pitch: u8) {
        if let Ok(mut r) = self.renderer.lock() {
            r.live_note_off(track_id, pitch);
        }
    }

    pub fn set_live_sustain(&self, track_id: Option<u64>, down: bool) {
        if let Ok(mut r) = self.renderer.lock() {
            r.set_live_sustain(track_id, down);
        }
    }

    pub fn set_live_pitch_bend(&self, track_id: Option<u64>, semis: f32) {
        if let Ok(mut r) = self.renderer.lock() {
            r.set_live_pitch_bend(track_id, semis);
        }
    }

    pub fn set_live_mod_wheel(&self, track_id: Option<u64>, amount: f32) {
        if let Ok(mut r) = self.renderer.lock() {
            r.set_live_mod_wheel(track_id, amount);
        }
    }

    pub fn preview_note(&self, track_id: Option<u64>, pitch: u8, velocity: u8, duration_secs: f32) {
        if let Ok(mut r) = self.renderer.lock() {
            r.preview_note(track_id, pitch, velocity, duration_secs);
        }
    }

    pub fn audition_drum(&self, kit: DrumKit, voice: usize, velocity: u8) {
        if let Ok(mut r) = self.renderer.lock() {
            r.audition_drum(kit, voice, velocity);
        }
    }

    pub fn audition_track_drum(&self, track_id: u64, kit: DrumKit, voice: usize, velocity: u8) {
        if let Ok(mut r) = self.renderer.lock() {
            r.audition_track_drum(track_id, kit, voice, velocity);
        }
    }

    pub fn list_midi_inputs(&self) -> Vec<String> {
        self.midi_in
            .lock()
            .map(|m| m.list_ports())
            .unwrap_or_default()
    }

    pub fn selected_midi_input(&self) -> Option<String> {
        self.midi_in
            .lock()
            .ok()
            .and_then(|m| m.selected_port())
    }

    pub fn select_midi_input(&self, name: Option<&str>) -> Result<(), String> {
        let mut guard = self
            .midi_in
            .lock()
            .map_err(|_| "MIDI manager busy".to_string())?;
        guard.select_port(name)
    }

    pub fn poll_midi_events(&self) -> Vec<MidiEvent> {
        self.midi_in
            .lock()
            .map(|mut m| m.poll_events())
            .unwrap_or_default()
    }

    pub fn toggle_loop_audition(&mut self, item: &LoopItem, bpm: f32, key_root: u8, beats_per_bar: f64) {
        let same = self.audition_id.as_deref() == Some(item.id);
        if same {
            self.stop_audition();
            return;
        }
        self.audition_id = Some(item.id.to_string());
        if let Ok(mut r) = self.renderer.lock() {
            r.start_loop_audition(item, bpm, key_root, beats_per_bar);
        }
    }

    pub fn stop_audition(&mut self) {
        self.audition_id = None;
        if let Ok(mut r) = self.renderer.lock() {
            r.stop_loop_audition();
        }
    }

    pub fn start_recording_mic(&self) -> bool {
        if self._in_stream.is_none() {
            return false;
        }
        if let Ok(mut buf) = self.mic.samples.lock() {
            buf.clear();
        }
        if let Ok(mut pk) = self.mic.live_peaks.lock() {
            pk.clear();
        }
        self.mic.recording.store(true, Ordering::SeqCst);
        true
    }

    pub fn stop_recording_mic(&self, take_name: &str) -> Option<RecordedTake> {
        self.mic.recording.store(false, Ordering::SeqCst);
        let samples = {
            let mut buf = self.mic.samples.lock().ok()?;
            std::mem::take(&mut *buf)
        };
        if let Ok(mut pk) = self.mic.live_peaks.lock() {
            pk.clear();
        }
        if samples.len() < 1024 {
            return None;
        }
        let rate = self.mic.sample_rate.load(Ordering::Relaxed);
        Some(RecordedTake {
            asset: AudioAsset::from_stereo(take_name, rate, samples),
        })
    }

    pub fn snapshot(&self) -> EngineSnapshot {
        let recording = self.mic.recording.load(Ordering::Relaxed);
        let (live_rec_peaks, live_rec_duration) = if recording {
            let peaks = self
                .mic
                .live_peaks
                .try_lock()
                .map(|v| v.clone())
                .unwrap_or_default();
            let rate = self.mic.sample_rate.load(Ordering::Relaxed).max(1) as f64;
            let dur = self
                .mic
                .samples
                .try_lock()
                .map(|b| (b.len() / 2) as f64 / rate)
                .unwrap_or_else(|_| (peaks.len() * 256) as f64 / rate);
            (peaks, dur)
        } else {
            (Vec::new(), 0.0)
        };
        let tuner = if self.mic.tuner_enabled.load(Ordering::Relaxed)
            && let Ok(ring) = self.mic.tuner_ring.try_lock()
            && ring.len() >= 1024
        {
            let buf: Vec<f32> = ring.iter().copied().collect();
            let rate = self.mic.sample_rate.load(Ordering::Relaxed);
            detect_pitch(&buf, rate)
        } else {
            None
        };
        let mut snap = EngineSnapshot {
            mic_peak: f32::from_bits(self.mic.peak.load(Ordering::Relaxed)),
            live_rec_peaks,
            live_rec_duration,
            tuner,
            auditioning_loop_id: self.audition_id.clone(),
            output_error: self.output_error.clone(),
            input_device_name: self.input_device_name.clone(),
            ..Default::default()
        };
        if let Ok(r) = self.renderer.lock() {
            snap.playing = r.is_playing();
            snap.count_in_beats_left = r.count_in_beats_left();
            snap.playhead_beat = r.playhead_beat();
            snap.master_peaks = r.master_peaks();
            snap.track_peaks = r.track_peaks();
            snap.sample_rate = r.sample_rate();
        }
        snap
    }
}

fn is_hidden_alsa_driver(driver: Option<&str>) -> bool {
    let Some(raw) = driver else {
        return false;
    };
    let d = raw.trim();
    if matches!(
        d,
        "null"
            | "default"
            | "pipewire"
            | "pulse"
            | "lavrate"
            | "samplerate"
            | "speexrate"
            | "speex"
            | "upmix"
            | "vdownmix"
            | "oss"
            | "jack"
    ) {
        return true;
    }
    const PREFIXES: &[&str] = &[
        "usbstream:",
        "surround",
        "iec958:",
        "spdif:",
        "modem:",
        "phoneline:",
        "rear:",
        "center_lfe:",
        "side:",
    ];
    PREFIXES.iter().any(|prefix| d.starts_with(prefix))
}

fn alsa_input_rank(driver: Option<&str>) -> u8 {
    let Some(raw) = driver else {
        return 0;
    };
    let d = raw.trim();
    if d.starts_with("sysdefault:") {
        0
    } else if d.starts_with("plughw:") {
        1
    } else if d.starts_with("dsnoop:") {
        2
    } else if d.starts_with("front:") {
        3
    } else if d.starts_with("hw:") {
        4
    } else {
        5
    }
}

pub fn dedup_device_names<I>(items: I) -> Vec<String>
where
    I: IntoIterator<Item = (String, Option<String>)>,
{
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (name, driver) in items {
        if is_hidden_alsa_driver(driver.as_deref()) {
            continue;
        }
        let trimmed = name.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn find_input_candidates(host: &cpal::Host, target: Option<&str>) -> Vec<cpal::Device> {
    let mut ranked = Vec::new();
    if let (Some(target_name), Ok(iter)) = (target, host.input_devices()) {
        let mut preferred = Vec::new();
        let mut hidden_fallback = Vec::new();
        for dev in iter {
            let Ok(desc) = dev.description() else {
                continue;
            };
            if desc.name().trim() != target_name.trim() {
                continue;
            }
            let drv = desc.driver().map(str::to_string);
            let r = alsa_input_rank(drv.as_deref());
            if is_hidden_alsa_driver(drv.as_deref()) {
                hidden_fallback.push((r, dev));
            } else {
                preferred.push((r, dev));
            }
        }
        if preferred.is_empty() {
            preferred = hidden_fallback;
        }
        preferred.sort_by_key(|(r, _)| *r);
        ranked.extend(preferred.into_iter().map(|(_, d)| d));
    }
    if let Some(def) = host.default_input_device() {
        ranked.push(def);
    }
    ranked
}

pub fn enumerate_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let raw: Vec<(String, Option<String>)> = host
        .input_devices()
        .map(|iter| {
            iter.filter_map(|d| {
                d.description()
                    .ok()
                    .map(|desc| (desc.name().to_string(), desc.driver().map(str::to_string)))
            })
            .collect()
        })
        .unwrap_or_default();
    dedup_device_names(raw)
}

fn build_out<T>(
    dev: &cpal::Device,
    cfg: cpal::StreamConfig,
    ch: usize,
    renderer: Arc<Mutex<SongRenderer>>,
    mic: Arc<MicState>,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let mut scratch: Vec<f32> = Vec::with_capacity(2048);
    dev.build_output_stream::<T, _, _>(
        cfg,
        move |data: &mut [T], _| {
            let silence = T::from_sample(0.0f32);
            let ch = ch.max(1);
            let frames = data.len() / ch;
            if frames == 0 {
                return;
            }
            scratch.resize(frames * 2, 0.0);
            if let Ok(mut r) = renderer.try_lock() {
                r.render_block(&mut scratch);
            } else {
                scratch.fill(0.0);
            }
            if mic.monitoring.load(Ordering::Relaxed)
                && let Ok(mut ring) = mic.monitor_ring.try_lock()
            {
                for f in 0..frames {
                    let ml = ring.pop_front().unwrap_or(0.0) * 0.75;
                    let mr = ring.pop_front().unwrap_or(ml) * 0.75;
                    scratch[f * 2] = (scratch[f * 2] + ml).clamp(-1.0, 1.0);
                    scratch[f * 2 + 1] = (scratch[f * 2 + 1] + mr).clamp(-1.0, 1.0);
                }
            }
            for f in 0..frames {
                let l = scratch[f * 2];
                let r = scratch[f * 2 + 1];
                if ch == 1 {
                    data[f] = T::from_sample(0.5 * (l + r));
                } else {
                    data[f * ch] = T::from_sample(l);
                    data[f * ch + 1] = T::from_sample(r);
                    for extra in 2..ch {
                        data[f * ch + extra] = silence;
                    }
                }
            }
        },
        |e| eprintln!("rustle: sound output error: {e}"),
        None,
    )
    .map_err(|e| format!("Could not open audio output: {e}"))
}

fn build_in<T>(
    dev: &cpal::Device,
    cfg: cpal::StreamConfig,
    ch: usize,
    mic: Arc<MicState>,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    let ch = ch.max(1);
    dev.build_input_stream::<T, _, _>(
        cfg,
        move |data: &[T], _| {
            let frames = data.len() / ch;
            let mut peak = 0.0f32;
            let rec = mic.recording.load(Ordering::Relaxed);
            let mon = mic.monitoring.load(Ordering::Relaxed);
            let tuner_on = mic.tuner_enabled.load(Ordering::Relaxed);

            if tuner_on && let Ok(mut ring) = mic.tuner_ring.try_lock() {
                for f in 0..frames {
                    let s = <f32 as cpal::FromSample<T>>::from_sample_(data[f * ch]);
                    if ring.len() >= 2048 {
                        ring.pop_front();
                    }
                    ring.push_back(s);
                }
            }

            if rec {
                let mut sub_pk = 0.0f32;
                let mut sub_cnt = 0usize;
                let mut new_peaks = Vec::with_capacity(frames.div_ceil(256) + 1);
                if let Ok(mut buf) = mic.samples.try_lock() {
                    buf.reserve(frames * 2);
                    for f in 0..frames {
                        let l = <f32 as cpal::FromSample<T>>::from_sample_(data[f * ch]);
                        let r = if ch >= 2 {
                            <f32 as cpal::FromSample<T>>::from_sample_(data[f * ch + 1])
                        } else {
                            l
                        };
                        let abs = l.abs().max(r.abs());
                        peak = peak.max(abs);
                        sub_pk = sub_pk.max(abs);
                        sub_cnt += 1;
                        if sub_cnt >= 256 || f + 1 == frames {
                            new_peaks.push(sub_pk.min(1.0));
                            sub_pk = 0.0;
                            sub_cnt = 0;
                        }
                        buf.push(l);
                        buf.push(r);
                    }
                }
                if !new_peaks.is_empty()
                    && let Ok(mut pk) = mic.live_peaks.try_lock()
                {
                    pk.extend_from_slice(&new_peaks);
                }
            } else {
                for &s in data {
                    let v = <f32 as cpal::FromSample<T>>::from_sample_(s);
                    peak = peak.max(v.abs());
                }
            }

            if mon && let Ok(mut ring) = mic.monitor_ring.try_lock() {
                for f in 0..frames {
                    let l = <f32 as cpal::FromSample<T>>::from_sample_(data[f * ch]);
                    let r = if ch >= 2 {
                        <f32 as cpal::FromSample<T>>::from_sample_(data[f * ch + 1])
                    } else {
                        l
                    };
                    if ring.len() >= 4096 {
                        ring.pop_front();
                        ring.pop_front();
                    }
                    ring.push_back(l);
                    ring.push_back(r);
                }
            }

            let prev = f32::from_bits(mic.peak.load(Ordering::Relaxed));
            let smoothed = (prev * 0.8).max(peak);
            mic.peak.store(smoothed.to_bits(), Ordering::Relaxed);
        },
        |e| eprintln!("rustle: microphone input error: {e}"),
        None,
    )
    .map_err(|e| format!("Could not open microphone input: {e}"))
}
