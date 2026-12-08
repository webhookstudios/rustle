//! Synthesized multi-kit drum engine with 8 percussion voices, custom sample support, and hi-hat choke.

use std::f32::consts::TAU;
use std::sync::Arc;

use rustle_core::model::{AudioAsset, DRUM_ROWS, DrumKit};

#[derive(Clone)]
struct DrumVoice {
    active: bool,
    kind: usize,
    kit: DrumKit,
    age_secs: f32,
    phase: f32,
    phase2: f32,
    amp: f32,
    lp: f32,
    hp_prev_in: f32,
    hp_prev_out: f32,
    noise_seed: u32,
    custom_sample: Option<Arc<AudioAsset>>,
    sample_pos: f64,
}

impl Default for DrumVoice {
    fn default() -> Self {
        Self {
            active: false,
            kind: 0,
            kit: DrumKit::Warm808,
            age_secs: 0.0,
            phase: 0.0,
            phase2: 0.0,
            amp: 0.0,
            lp: 0.0,
            hp_prev_in: 0.0,
            hp_prev_out: 0.0,
            noise_seed: 0x9E37_79B9,
            custom_sample: None,
            sample_pos: 0.0,
        }
    }
}

impl DrumVoice {
    fn noise(&mut self) -> f32 {
        self.noise_seed = self.noise_seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.noise_seed >> 9) as f32 / 8_388_608.0) * 2.0 - 1.0
    }
}

pub struct DrumEngine {
    sample_rate: f32,
    voices: Vec<DrumVoice>,
}

impl DrumEngine {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8000) as f32,
            voices: vec![DrumVoice::default(); 24],
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        self.sample_rate = sample_rate.max(8000) as f32;
    }

    pub fn trigger(&mut self, voice_idx: usize, velocity: u8, kit: DrumKit) {
        self.trigger_sample(voice_idx, velocity, kit, None);
    }

    pub fn trigger_sample(
        &mut self,
        voice_idx: usize,
        velocity: u8,
        kit: DrumKit,
        sample: Option<Arc<AudioAsset>>,
    ) {
        if voice_idx >= DRUM_ROWS || velocity == 0 {
            return;
        }
        // Closed Hat (3) chokes Open Hat (4).
        if voice_idx == 3 {
            for v in &mut self.voices {
                if v.active && v.kind == 4 {
                    v.active = false;
                }
            }
        }
        let slot = self
            .voices
            .iter()
            .position(|v| !v.active)
            .unwrap_or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| a.age_secs.total_cmp(&b.age_secs))
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            });

        let v = &mut self.voices[slot];
        v.active = true;
        v.kind = voice_idx;
        v.kit = kit;
        v.age_secs = 0.0;
        v.phase = 0.0;
        v.phase2 = 0.0;
        v.amp = (velocity.clamp(1, 127) as f32 / 127.0) * 0.78;
        v.lp = 0.0;
        v.hp_prev_in = 0.0;
        v.hp_prev_out = 0.0;
        v.noise_seed ^= (voice_idx as u32 + 1).wrapping_mul(0x045d_9f3b);
        v.custom_sample = sample;
        v.sample_pos = 0.0;
    }

    pub fn panic(&mut self) {
        for v in &mut self.voices {
            v.active = false;
            v.custom_sample = None;
        }
    }

    pub fn process_sample(&mut self) -> [f32; 2] {
        let mut l = 0.0f32;
        let mut r = 0.0f32;
        let dt = 1.0 / self.sample_rate;
        let out_sr = self.sample_rate as f64;

        for v in &mut self.voices {
            if !v.active {
                continue;
            }
            v.age_secs += dt;
            let (sl, sr) = if let Some(asset) = &v.custom_sample {
                let frames = asset.frames();
                if frames < 2 || v.sample_pos >= (frames - 1) as f64 {
                    v.active = false;
                    v.custom_sample = None;
                    (0.0, 0.0)
                } else {
                    let idx = v.sample_pos as usize;
                    let frac = (v.sample_pos - idx as f64) as f32;
                    let l0 = asset.samples[idx * 2];
                    let r0 = asset.samples[idx * 2 + 1];
                    let l1 = asset.samples[(idx + 1) * 2];
                    let r1 = asset.samples[(idx + 1) * 2 + 1];
                    v.sample_pos += asset.sample_rate.max(8000) as f64 / out_sr;
                    (l0 + (l1 - l0) * frac, r0 + (r1 - r0) * frac)
                }
            } else {
                let t = v.age_secs;
                render_drum_voice(v, t, dt)
            };
            l += sl * v.amp;
            r += sr * v.amp;
        }

        [l, r]
    }
}

fn render_drum_voice(v: &mut DrumVoice, t: f32, dt: f32) -> (f32, f32) {
    match v.kind {
        // 0: Kick
        0 => {
            let (f_start, f_end, decay, click_amt) = match v.kit {
                DrumKit::AcousticKit => (145.0, 52.0, 0.24, 0.35),
                DrumKit::Warm808 => (165.0, 44.0, 0.48, 0.22),
                DrumKit::LoFiKit => (135.0, 50.0, 0.28, 0.16),
                DrumKit::ElectronicKit => (190.0, 48.0, 0.32, 0.38),
            };
            if t > decay * 3.5 {
                v.active = false;
                return (0.0, 0.0);
            }
            let freq = f_end + (f_start - f_end) * (-t * 28.0).exp();
            v.phase = (v.phase + freq * dt).fract();
            let env = (-t / decay).exp();
            let click = v.noise() * (-t * 180.0).exp() * click_amt;
            let body = (v.phase * TAU).sin() * env;
            let sig = (body * 1.15 + click).tanh();
            (sig, sig)
        }
        // 1: Snare
        1 => {
            let (tone_hz, decay, crisp) = match v.kit {
                DrumKit::AcousticKit => (195.0, 0.19, 0.68),
                DrumKit::Warm808 => (175.0, 0.22, 0.62),
                DrumKit::LoFiKit => (168.0, 0.17, 0.45),
                DrumKit::ElectronicKit => (210.0, 0.21, 0.78),
            };
            if t > decay * 4.0 {
                v.active = false;
                return (0.0, 0.0);
            }
            let f = tone_hz * (1.0 + 0.5 * (-t * 45.0).exp());
            v.phase = (v.phase + f * dt).fract();
            let body = (v.phase * TAU).sin() * (-t / (decay * 0.55)).exp() * 0.55;
            let n = v.noise();
            let hp = 0.85 * (v.hp_prev_out + n - v.hp_prev_in);
            v.hp_prev_in = n;
            v.hp_prev_out = hp;
            let snap = hp * (-t / decay).exp() * crisp;
            let sig = (body + snap).tanh();
            (sig * 0.96, sig * 1.04)
        }
        // 2: Clap
        2 => {
            if t > 0.35 {
                v.active = false;
                return (0.0, 0.0);
            }
            let burst = if t < 0.011 {
                1.0
            } else if t < 0.022 {
                0.75
            } else if t < 0.034 {
                0.88
            } else {
                (-((t - 0.034) / 0.095)).exp()
            };
            let n = v.noise();
            v.lp += (n - v.lp) * 0.32;
            let bp = n - v.lp * 0.75;
            let sig = bp * burst * 0.85;
            (sig * 0.92, sig * 1.08)
        }
        // 3: Closed Hat
        3 => {
            let decay = match v.kit {
                DrumKit::LoFiKit => 0.048,
                DrumKit::AcousticKit => 0.055,
                _ => 0.042,
            };
            if t > decay * 4.0 {
                v.active = false;
                return (0.0, 0.0);
            }
            let n = v.noise();
            let hp = 0.9 * (v.hp_prev_out + n - v.hp_prev_in);
            v.hp_prev_in = n;
            v.hp_prev_out = hp;
            v.phase = (v.phase + 420.0 * dt).fract();
            v.phase2 = (v.phase2 + 695.0 * dt).fract();
            let metal = ((v.phase * TAU).sin() * (v.phase2 * TAU).sin()) * 0.25;
            let sig = (hp * 0.78 + metal) * (-t / decay).exp();
            (sig * 1.05, sig * 0.95)
        }
        // 4: Open Hat
        4 => {
            let decay = match v.kit {
                DrumKit::LoFiKit => 0.22,
                _ => 0.30,
            };
            if t > decay * 4.0 {
                v.active = false;
                return (0.0, 0.0);
            }
            let n = v.noise();
            let hp = 0.9 * (v.hp_prev_out + n - v.hp_prev_in);
            v.hp_prev_in = n;
            v.hp_prev_out = hp;
            v.phase = (v.phase + 445.0 * dt).fract();
            v.phase2 = (v.phase2 + 731.0 * dt).fract();
            let metal = ((v.phase * TAU).sin() * (v.phase2 * TAU).sin()) * 0.28;
            let sig = (hp * 0.72 + metal) * (-t / decay).exp();
            (sig * 0.94, sig * 1.06)
        }
        // 5: Tom
        5 => {
            if t > 0.36 {
                v.active = false;
                return (0.0, 0.0);
            }
            let f = 92.0 + 95.0 * (-t * 18.0).exp();
            v.phase = (v.phase + f * dt).fract();
            let sig = (v.phase * TAU).sin() * (-t / 0.16).exp();
            (sig * 1.06, sig * 0.94)
        }
        // 6: Perc / Rim
        6 => {
            if t > 0.14 {
                v.active = false;
                return (0.0, 0.0);
            }
            let f = match v.kit {
                DrumKit::AcousticKit => 680.0,
                DrumKit::Warm808 => 820.0,
                DrumKit::LoFiKit => 560.0,
                DrumKit::ElectronicKit => 940.0,
            };
            v.phase = (v.phase + f * dt).fract();
            v.phase2 = (v.phase2 + f * 1.48 * dt).fract();
            let sig = ((v.phase * TAU).sin() * 0.65 + (v.phase2 * TAU).sin() * 0.35)
                * (-t / 0.045).exp();
            (sig * 0.9, sig * 1.1)
        }
        // 7: Crash
        _ => {
            if t > 0.85 {
                v.active = false;
                return (0.0, 0.0);
            }
            let n = v.noise();
            let hp = 0.88 * (v.hp_prev_out + n - v.hp_prev_in);
            v.hp_prev_in = n;
            v.hp_prev_out = hp;
            v.phase = (v.phase + 510.0 * dt).fract();
            v.phase2 = (v.phase2 + 812.0 * dt).fract();
            let metal = ((v.phase * TAU).sin() * (v.phase2 * TAU).sin()) * 0.24;
            let sig = (hp * 0.68 + metal) * (-t / 0.34).exp();
            (sig * 1.05, sig * 0.95)
        }
    }
}
