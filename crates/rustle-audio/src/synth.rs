//! 32-voice polyphonic software instrument synthesizer with 10 presets, Karplus-Strong
//! physical string pluck, and SoundFont (.sf2) sample zone playback.

use std::f32::consts::TAU;
use std::sync::Arc;

use rustle_core::model::{InstrumentPreset, Sf2Zone, TrackFx};

const MAX_VOICES: usize = 32;
const MAX_KS_LEN: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnvStage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone)]
struct Voice {
    active: bool,
    released: bool,
    sustained: bool,
    stage: EnvStage,
    pitch: u8,
    freq: f32,
    vel: f32,
    preset: InstrumentPreset,
    phase_a: f32,
    phase_b: f32,
    phase_c: f32,
    trem_phase: f32,
    env: f32,
    svf_low: f32,
    svf_band: f32,
    age: u64,
    pluck_lp: f32,
    noise_seed: u32,
    // Karplus-Strong physical string delay line
    ks_buf: Vec<f32>,
    ks_len: usize,
    ks_idx: usize,
    ks_prev: f32,
    // SoundFont (.sf2) sample zone state
    sf2_zone: Option<Arc<Sf2Zone>>,
    sf2_pos: f64,
    sf2_step: f64,
    sf2_looped: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sf2PlayParams {
    pub root_key_override: Option<u8>,
    pub tune_cents: i32,
    pub looped_override: Option<bool>,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            active: false,
            released: false,
            sustained: false,
            stage: EnvStage::Idle,
            pitch: 60,
            freq: 261.63,
            vel: 0.8,
            preset: InstrumentPreset::SoftKeys,
            phase_a: 0.0,
            phase_b: 0.25,
            phase_c: 0.5,
            trem_phase: 0.0,
            env: 0.0,
            svf_low: 0.0,
            svf_band: 0.0,
            age: 0,
            pluck_lp: 0.0,
            noise_seed: 0x1234_5678,
            ks_buf: vec![0.0; MAX_KS_LEN],
            ks_len: 128,
            ks_idx: 0,
            ks_prev: 0.0,
            sf2_zone: None,
            sf2_pos: 0.0,
            sf2_step: 1.0,
            sf2_looped: false,
        }
    }
}

impl Voice {
    fn next_noise(&mut self) -> f32 {
        self.noise_seed = self.noise_seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.noise_seed >> 9) as f32 / 8_388_608.0) * 2.0 - 1.0
    }

    fn seed_karplus(&mut self, sr: f32) {
        let len = ((sr / self.freq.max(20.0)).round() as usize).clamp(8, MAX_KS_LEN);
        self.ks_len = len;
        self.ks_idx = 0;
        self.ks_prev = 0.0;
        let mut lp = 0.0f32;
        for i in 0..len {
            let n = self.next_noise();
            lp += (n - lp) * 0.48;
            let body = ((i as f32 / len as f32) * TAU).sin() * 0.35;
            self.ks_buf[i] = (lp * 0.85 + body).clamp(-1.0, 1.0);
        }
    }
}

pub struct PolySynth {
    sample_rate: f32,
    voices: Vec<Voice>,
    clock: u64,
    sustain_pedal: bool,
    pitch_bend_semis: f32,
    mod_wheel: f32,
    vib_phase: f32,
}

impl PolySynth {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8000) as f32,
            voices: vec![Voice::default(); MAX_VOICES],
            clock: 1,
            sustain_pedal: false,
            pitch_bend_semis: 0.0,
            mod_wheel: 0.0,
            vib_phase: 0.0,
        }
    }

    pub fn set_sustain(&mut self, down: bool) {
        let prev = self.sustain_pedal;
        self.sustain_pedal = down;
        if prev && !down {
            for v in &mut self.voices {
                if v.active && v.sustained && !v.released {
                    v.sustained = false;
                    v.released = true;
                    v.stage = EnvStage::Release;
                }
            }
        }
    }

    pub fn set_pitch_bend(&mut self, semis: f32) {
        self.pitch_bend_semis = semis.clamp(-2.0, 2.0);
    }

    pub fn set_mod_wheel(&mut self, amount: f32) {
        self.mod_wheel = amount.clamp(0.0, 1.0);
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        self.sample_rate = sample_rate.max(8000) as f32;
    }

    fn alloc_voice(&mut self, pitch: u8) -> usize {
        self.clock += 1;
        self.voices
            .iter()
            .position(|v| v.active && v.pitch == pitch)
            .or_else(|| self.voices.iter().position(|v| !v.active))
            .unwrap_or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| v.age)
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            })
    }

    pub fn note_on(&mut self, pitch: u8, velocity: u8, preset: InstrumentPreset) {
        let idx = self.alloc_voice(pitch);
        let freq = 440.0 * 2.0f32.powf((pitch as f32 - 69.0) / 12.0);
        let sr = self.sample_rate;
        let v = &mut self.voices[idx];
        v.active = true;
        v.released = false;
        v.sustained = false;
        v.stage = EnvStage::Attack;
        v.pitch = pitch;
        v.freq = freq;
        v.vel = (velocity.clamp(1, 127) as f32) / 127.0;
        v.preset = preset;
        v.phase_a = 0.0;
        v.phase_b = 0.25;
        v.phase_c = 0.5;
        v.trem_phase = 0.0;
        v.env = 0.0001;
        v.svf_low = 0.0;
        v.svf_band = 0.0;
        v.pluck_lp = 0.0;
        v.sf2_zone = None;
        v.age = self.clock;
        if matches!(preset, InstrumentPreset::AcousticPluck | InstrumentPreset::WarmPiano) {
            v.seed_karplus(sr);
        }
    }

    pub fn note_on_sf2(&mut self, pitch: u8, velocity: u8, zone: Arc<Sf2Zone>) {
        self.note_on_sf2_with_params(pitch, velocity, zone, Sf2PlayParams::default());
    }

    pub fn note_on_sf2_with_params(
        &mut self,
        pitch: u8,
        velocity: u8,
        zone: Arc<Sf2Zone>,
        params: Sf2PlayParams,
    ) {
        let idx = self.alloc_voice(pitch);
        let freq = 440.0 * 2.0f32.powf((pitch as f32 - 69.0) / 12.0);
        let root = params.root_key_override.unwrap_or(zone.root_key);
        let semis = (pitch as f64 - root as f64) + (params.tune_cents as f64 / 100.0);
        let pitch_ratio = 2.0f64.powf(semis / 12.0);
        let sr_ratio = zone.sample_rate as f64 / self.sample_rate as f64;
        let looped = params.looped_override.unwrap_or(zone.looped);
        let v = &mut self.voices[idx];
        v.active = true;
        v.released = false;
        v.sustained = false;
        v.stage = EnvStage::Attack;
        v.pitch = pitch;
        v.freq = freq;
        v.vel = (velocity.clamp(1, 127) as f32) / 127.0;
        v.preset = InstrumentPreset::SoftKeys;
        v.env = 0.0001;
        v.svf_low = 0.0;
        v.svf_band = 0.0;
        v.sf2_pos = 0.0;
        v.sf2_step = (pitch_ratio * sr_ratio).clamp(0.05, 8.0);
        v.sf2_looped = looped;
        v.sf2_zone = Some(zone);
        v.age = self.clock;
    }

    pub fn note_off(&mut self, pitch: u8) {
        for v in &mut self.voices {
            if v.active && v.pitch == pitch && !v.released {
                if self.sustain_pedal {
                    v.sustained = true;
                } else {
                    v.released = true;
                    v.stage = EnvStage::Release;
                }
            }
        }
    }

    pub fn all_notes_off(&mut self) {
        for v in &mut self.voices {
            if v.active {
                v.sustained = false;
                v.released = true;
                v.stage = EnvStage::Release;
            }
        }
    }

    pub fn panic(&mut self) {
        self.sustain_pedal = false;
        for v in &mut self.voices {
            v.active = false;
            v.sustained = false;
            v.env = 0.0;
            v.stage = EnvStage::Idle;
        }
    }

    pub fn process_sample(&mut self, fx: &TrackFx) -> [f32; 2] {
        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        let sr = self.sample_rate;
        self.vib_phase = (self.vib_phase + 5.5 / sr).fract();
        let total_bend_semis =
            self.pitch_bend_semis + (self.vib_phase * TAU).sin() * self.mod_wheel * 0.35;
        let bend_ratio = 2.0f32.powf(total_bend_semis / 12.0);
        let mod_bright = self.mod_wheel * 0.14;

        for v in &mut self.voices {
            if !v.active {
                continue;
            }
            let (base_atk, base_dec, base_sus, base_rel, base_cut) = if v.sf2_zone.is_some() {
                (0.004, 0.4, 0.85, 0.25, 0.18)
            } else {
                preset_params(v.preset)
            };
            let atk = (base_atk * (0.3 + fx.attack * 2.8)).max(0.0015);
            let dec = base_dec;
            let sus = base_sus;
            let rel = (base_rel * (0.3 + fx.release * 2.5)).max(0.01);

            match v.stage {
                EnvStage::Idle => {
                    v.active = false;
                    continue;
                }
                EnvStage::Attack => {
                    v.env += 1.0 / (atk * sr);
                    if v.env >= 1.0 {
                        v.env = 1.0;
                        v.stage = EnvStage::Decay;
                    }
                }
                EnvStage::Decay => {
                    let rate = 1.0 - (-1.0 / (dec * sr)).exp();
                    v.env += (sus - v.env) * rate;
                    if (v.env - sus).abs() < 0.002 {
                        v.env = sus;
                        v.stage = EnvStage::Sustain;
                    }
                }
                EnvStage::Sustain => {
                    if sus <= 0.001 {
                        v.env *= (-1.0 / (0.15 * sr)).exp();
                        if v.env < 0.0005 {
                            v.active = false;
                            continue;
                        }
                    }
                }
                EnvStage::Release => {
                    v.env *= (-3.2 / (rel * sr)).exp();
                    if v.env < 0.0004 {
                        v.active = false;
                        v.stage = EnvStage::Idle;
                        continue;
                    }
                }
            }

            let (raw_l, raw_r) = if v.sf2_zone.is_some() {
                sample_sf2_voice(v, bend_ratio)
            } else {
                let inc = (v.freq * bend_ratio) / sr;
                synth_osc(v, inc, sr)
            };

            let cutoff_hz = (180.0
                * (58.0f32).powf(
                    (fx.tone * 0.75 + v.env * 0.25 * v.vel + base_cut + mod_bright).clamp(0.05, 1.0),
                ))
            .min(sr * 0.42);
            let f = 2.0 * (std::f32::consts::PI * cutoff_hz / sr).sin();
            let q = (1.0 - fx.resonance * 0.85).clamp(0.12, 1.0);

            let mono = 0.5 * (raw_l + raw_r);
            let hp = mono - v.svf_low - q * v.svf_band;
            v.svf_band += f * hp;
            v.svf_low += f * v.svf_band;

            let width = raw_l - raw_r;
            let filt_l = v.svf_low + width * 0.35;
            let filt_r = v.svf_low - width * 0.35;

            let amp = v.env * v.vel * 0.38;
            out_l += filt_l * amp;
            out_r += filt_r * amp;
        }

        [out_l, out_r]
    }
}

fn sample_sf2_voice(v: &mut Voice, bend_ratio: f32) -> (f32, f32) {
    let Some(zone) = &v.sf2_zone else {
        return (0.0, 0.0);
    };
    let len = zone.samples.len();
    if len < 2 {
        v.active = false;
        return (0.0, 0.0);
    }
    if v.sf2_pos >= (len - 1) as f64 {
        v.active = false;
        return (0.0, 0.0);
    }
    let idx = v.sf2_pos as usize;
    let frac = (v.sf2_pos - idx as f64) as f32;
    let s0 = zone.samples[idx];
    let s1 = zone.samples[(idx + 1).min(len - 1)];
    let sample = s0 + (s1 - s0) * frac;

    v.sf2_pos += v.sf2_step * bend_ratio as f64;
    if v.sf2_looped && !v.released {
        let ls = zone.loop_start as f64;
        let le = (zone.loop_end as f64).min((len - 1) as f64);
        if le > ls + 2.0 && v.sf2_pos >= le {
            v.sf2_pos = ls + (v.sf2_pos - ls) % (le - ls);
        }
    }
    (sample, sample)
}

fn preset_params(p: InstrumentPreset) -> (f32, f32, f32, f32, f32) {
    match p {
        InstrumentPreset::SoftKeys => (0.010, 0.55, 0.45, 0.38, 0.08),
        InstrumentPreset::ElectricPiano => (0.005, 0.85, 0.32, 0.45, 0.12),
        InstrumentPreset::WarmPiano => (0.004, 1.10, 0.20, 0.36, 0.15),
        InstrumentPreset::SubBass => (0.008, 0.30, 0.82, 0.18, -0.18),
        InstrumentPreset::PluckBass => (0.003, 0.32, 0.22, 0.16, 0.06),
        InstrumentPreset::WarmPad => (0.280, 0.90, 0.85, 0.85, 0.02),
        InstrumentPreset::BrightLead => (0.012, 0.25, 0.72, 0.24, 0.20),
        InstrumentPreset::AcousticPluck => (0.002, 0.85, 0.16, 0.30, 0.16),
        InstrumentPreset::Organ => (0.010, 0.10, 0.94, 0.12, 0.10),
        InstrumentPreset::Strings => (0.220, 0.70, 0.88, 0.65, 0.08),
    }
}

fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

fn saw_blep(p: f32, dt: f32) -> f32 {
    (2.0 * p - 1.0) - poly_blep(p, dt)
}

fn step_karplus(v: &mut Voice, damping: f32) -> f32 {
    let cur = v.ks_buf[v.ks_idx];
    let avg = 0.5 * (cur + v.ks_prev) * damping;
    v.ks_prev = cur;
    v.ks_buf[v.ks_idx] = avg;
    v.ks_idx = (v.ks_idx + 1) % v.ks_len;
    cur
}

fn synth_osc(v: &mut Voice, inc: f32, sr: f32) -> (f32, f32) {
    v.phase_a = (v.phase_a + inc).fract();
    let p = v.phase_a;
    match v.preset {
        InstrumentPreset::SoftKeys => {
            v.phase_b = (v.phase_b + inc * 1.003).fract();
            v.phase_c = (v.phase_c + inc * 2.0).fract();
            let tri = 1.0 - 4.0 * (p - 0.5).abs();
            let sine = (v.phase_b * TAU).sin();
            let bell = (v.phase_c * TAU).sin() * 0.24 * v.env;
            (tri * 0.55 + sine * 0.45 + bell, tri * 0.45 + sine * 0.55 + bell * 0.9)
        }
        InstrumentPreset::ElectricPiano => {
            v.phase_b = (v.phase_b + inc * 14.0).fract();
            v.trem_phase = (v.trem_phase + 4.2 / sr).fract();
            let trem = 0.88 + 0.12 * (v.trem_phase * TAU).sin();
            let tine = (v.phase_b * TAU).sin() * 0.35 * (v.env * v.env);
            let body = (p * TAU + tine).sin();
            let over = (p * 2.0 * TAU).sin() * 0.18;
            let l = (body + over) * trem;
            let r = (body * 0.96 + over * 1.04) * (1.76 - trem);
            (l, r)
        }
        InstrumentPreset::WarmPiano => {
            v.phase_b = (v.phase_b + inc * 1.002).fract();
            v.phase_c = (v.phase_c + inc * 0.998).fract();
            let ks = step_karplus(v, 0.996) * 0.28;
            let s1 = (p * TAU).sin() * 0.50 + saw_blep(v.phase_b, inc) * 0.22 + ks;
            let s2 = (v.phase_c * TAU).sin() * 0.50 + saw_blep(v.phase_c, inc) * 0.22 + ks * 0.95;
            let hammer = v.next_noise() * 0.06 * (v.env * v.env * v.env);
            (s1 + hammer, s2 + hammer)
        }
        InstrumentPreset::SubBass => {
            v.phase_b = (v.phase_b + inc * 2.0).fract();
            let sub = (p * TAU).sin() * 0.82;
            let tri = (1.0 - 4.0 * (v.phase_b - 0.5).abs()) * 0.22;
            let sat = (sub + tri).tanh();
            (sat, sat)
        }
        InstrumentPreset::PluckBass => {
            v.phase_b = (v.phase_b + inc * 0.997).fract();
            let s = saw_blep(p, inc) * 0.55 + (v.phase_b * TAU).sin() * 0.55;
            (s, s * 0.97)
        }
        InstrumentPreset::WarmPad => {
            v.phase_b = (v.phase_b + inc * 1.0045).fract();
            v.phase_c = (v.phase_c + inc * 0.9955).fract();
            let l = saw_blep(p, inc) * 0.4 + saw_blep(v.phase_b, inc) * 0.45;
            let r = saw_blep(p, inc) * 0.4 + saw_blep(v.phase_c, inc) * 0.45;
            (l, r)
        }
        InstrumentPreset::BrightLead => {
            v.phase_b = (v.phase_b + inc * 1.003).fract();
            let sq = if p < 0.38 { 0.65 } else { -0.65 };
            let l = saw_blep(p, inc) * 0.55 + sq * 0.35;
            let r = saw_blep(v.phase_b, inc) * 0.55 + sq * 0.35;
            (l, r)
        }
        InstrumentPreset::AcousticPluck => {
            // Karplus-Strong physical string body + subtle warm fundamental
            let ks = step_karplus(v, 0.9975);
            let fund = (p * TAU).sin() * 0.24 * v.env;
            let sig = ks * 0.85 + fund;
            (sig, sig * 0.94 + v.pluck_lp * 0.06)
        }
        InstrumentPreset::Organ => {
            let d1 = (p * TAU).sin() * 0.45;
            let d2 = ((p * 2.0).fract() * TAU).sin() * 0.35;
            let d3 = ((p * 3.0).fract() * TAU).sin() * 0.22;
            let d4 = ((p * 4.0).fract() * TAU).sin() * 0.16;
            let sum = (d1 + d2 + d3 + d4) * 0.85;
            (sum, sum)
        }
        InstrumentPreset::Strings => {
            v.phase_b = (v.phase_b + inc * 1.006).fract();
            v.phase_c = (v.phase_c + inc * 0.994).fract();
            let l = saw_blep(p, inc) * 0.35 + saw_blep(v.phase_b, inc) * 0.45 + (p * TAU).sin() * 0.2;
            let r = saw_blep(p, inc) * 0.35 + saw_blep(v.phase_c, inc) * 0.45 + (p * TAU).sin() * 0.2;
            (l, r)
        }
    }
}
