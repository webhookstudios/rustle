//! Per-track 3-band EQ, warmth saturation, tempo-synced stereo ping-pong delay,
//! master stereo Schroeder reverb, and soft limiter.

use std::f32::consts::PI;

use rustle_core::model::{AmpModel, DelaySubdiv, TrackFx};

#[derive(Clone, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
}

impl Biquad {
    fn set_peaking(&mut self, sr: f32, freq: f32, q: f32, db: f32) {
        let a = 10.0f32.powf(db / 40.0);
        let w0 = 2.0 * PI * (freq / sr).clamp(0.001, 0.45);
        let cos_w = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.2));
        let a0 = 1.0 + alpha / a;
        self.b0 = (1.0 + alpha * a) / a0;
        self.b1 = (-2.0 * cos_w) / a0;
        self.b2 = (1.0 - alpha * a) / a0;
        self.a1 = (-2.0 * cos_w) / a0;
        self.a2 = (1.0 - alpha / a) / a0;
    }

    fn set_low_shelf(&mut self, sr: f32, freq: f32, db: f32) {
        let a = 10.0f32.powf(db / 40.0);
        let w0 = 2.0 * PI * (freq / sr).clamp(0.001, 0.45);
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let beta = (a.sqrt() * 2.0).sqrt() * sin_w * 0.5;
        let a0 = (a + 1.0) + (a - 1.0) * cos_w + beta;
        self.b0 = (a * ((a + 1.0) - (a - 1.0) * cos_w + beta)) / a0;
        self.b1 = (2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w)) / a0;
        self.b2 = (a * ((a + 1.0) - (a - 1.0) * cos_w - beta)) / a0;
        self.a1 = (-2.0 * ((a - 1.0) + (a + 1.0) * cos_w)) / a0;
        self.a2 = ((a + 1.0) + (a - 1.0) * cos_w - beta) / a0;
    }

    fn set_high_shelf(&mut self, sr: f32, freq: f32, db: f32) {
        let a = 10.0f32.powf(db / 40.0);
        let w0 = 2.0 * PI * (freq / sr).clamp(0.001, 0.45);
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let beta = (a.sqrt() * 2.0).sqrt() * sin_w * 0.5;
        let a0 = (a + 1.0) - (a - 1.0) * cos_w + beta;
        self.b0 = (a * ((a + 1.0) + (a - 1.0) * cos_w + beta)) / a0;
        self.b1 = (-2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w)) / a0;
        self.b2 = (a * ((a + 1.0) + (a - 1.0) * cos_w - beta)) / a0;
        self.a1 = (2.0 * ((a - 1.0) - (a + 1.0) * cos_w)) / a0;
        self.a2 = ((a + 1.0) - (a - 1.0) * cos_w - beta) / a0;
    }

    fn set_lowpass(&mut self, sr: f32, freq: f32, q: f32) {
        let w0 = 2.0 * PI * (freq / sr).clamp(0.001, 0.45);
        let cos_w = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.2));
        let a0 = 1.0 + alpha;
        self.b0 = ((1.0 - cos_w) * 0.5) / a0;
        self.b1 = (1.0 - cos_w) / a0;
        self.b2 = ((1.0 - cos_w) * 0.5) / a0;
        self.a1 = (-2.0 * cos_w) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let yl = self.b0 * l + self.z1_l;
        self.z1_l = self.b1 * l - self.a1 * yl + self.z2_l;
        self.z2_l = self.b2 * l - self.a2 * yl;

        let yr = self.b0 * r + self.z1_r;
        self.z1_r = self.b1 * r - self.a1 * yr + self.z2_r;
        self.z2_r = self.b2 * r - self.a2 * yr;
        (yl, yr)
    }
}

pub struct TrackDsp {
    sr: f32,
    eq_low: Biquad,
    eq_mid: Biquad,
    eq_high: Biquad,
    last_eq: (f32, f32, f32),
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    delay_pos: usize,
    // Chorus & tape modulation lines
    mod_l: Vec<f32>,
    mod_r: Vec<f32>,
    mod_pos: usize,
    chorus_phase: f32,
    tape_phase: f32,
    tape_lp_l: f32,
    tape_lp_r: f32,
    comp_env: f32,
    gate_env: f32,
    gate_gain: f32,
    cab_lp: Biquad,
    cab_body: Biquad,
    last_amp: AmpModel,
    phaser_phase: f32,
    phaser_z_l: [f32; 4],
    phaser_z_r: [f32; 4],
    trem_phase: f32,
}

impl TrackDsp {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8000) as f32;
        let max_delay = (sr * 2.0) as usize;
        let mod_len = ((sr * 0.05) as usize).max(256);
        let mut dsp = Self {
            sr,
            eq_low: Biquad::default(),
            eq_mid: Biquad::default(),
            eq_high: Biquad::default(),
            last_eq: (999.0, 999.0, 999.0),
            delay_l: vec![0.0; max_delay],
            delay_r: vec![0.0; max_delay],
            delay_pos: 0,
            mod_l: vec![0.0; mod_len],
            mod_r: vec![0.0; mod_len],
            mod_pos: 0,
            chorus_phase: 0.0,
            tape_phase: 0.0,
            tape_lp_l: 0.0,
            tape_lp_r: 0.0,
            comp_env: 0.0,
            gate_env: 0.0,
            gate_gain: 1.0,
            cab_lp: Biquad::default(),
            cab_body: Biquad::default(),
            last_amp: AmpModel::Off,
            phaser_phase: 0.0,
            phaser_z_l: [0.0; 4],
            phaser_z_r: [0.0; 4],
            trem_phase: 0.0,
        };
        dsp.update_eq(0.0, 0.0, 0.0);
        dsp.cab_lp.set_lowpass(sr, 4600.0, 0.75);
        dsp.cab_body.set_peaking(sr, 180.0, 1.0, 3.0);
        dsp
    }

    fn update_cab(&mut self, amp: AmpModel) {
        if amp == self.last_amp {
            return;
        }
        self.last_amp = amp;
        match amp {
            AmpModel::Off => {}
            AmpModel::CleanTwin => {
                self.cab_body.set_peaking(self.sr, 260.0, 0.9, 2.5);
                self.cab_lp.set_lowpass(self.sr, 5200.0, 0.72);
            }
            AmpModel::WarmTweed => {
                self.cab_body.set_peaking(self.sr, 420.0, 0.85, 3.8);
                self.cab_lp.set_lowpass(self.sr, 4200.0, 0.78);
            }
            AmpModel::BritishCrunch => {
                self.cab_body.set_peaking(self.sr, 780.0, 1.0, 4.2);
                self.cab_lp.set_lowpass(self.sr, 3800.0, 0.82);
            }
            AmpModel::HighGain => {
                self.cab_body.set_peaking(self.sr, 160.0, 1.0, 4.5);
                self.cab_lp.set_lowpass(self.sr, 3400.0, 0.88);
            }
            AmpModel::BassRig => {
                self.cab_body.set_peaking(self.sr, 110.0, 0.9, 5.0);
                self.cab_lp.set_lowpass(self.sr, 2400.0, 0.75);
            }
        }
    }

    fn update_eq(&mut self, low: f32, mid: f32, high: f32) {
        if (low - self.last_eq.0).abs() > 0.05 {
            self.eq_low.set_low_shelf(self.sr, 140.0, low.clamp(-12.0, 12.0));
            self.last_eq.0 = low;
        }
        if (mid - self.last_eq.1).abs() > 0.05 {
            self.eq_mid.set_peaking(self.sr, 1000.0, 0.9, mid.clamp(-12.0, 12.0));
            self.last_eq.1 = mid;
        }
        if (high - self.last_eq.2).abs() > 0.05 {
            self.eq_high.set_high_shelf(self.sr, 4800.0, high.clamp(-12.0, 12.0));
            self.last_eq.2 = high;
        }
    }

    pub fn process(&mut self, mut l: f32, mut r: f32, fx: &TrackFx, bpm: f32) -> (f32, f32) {
        // 1. Noise Gate
        if fx.noise_gate > 0.01 {
            let level = l.abs().max(r.abs());
            let atk = 1.0 - (-1.0 / (0.002 * self.sr)).exp();
            let rel = 1.0 - (-1.0 / (0.065 * self.sr)).exp();
            let coeff = if level > self.gate_env { atk } else { rel };
            self.gate_env += (level - self.gate_env) * coeff;

            let thresh = 0.002 + fx.noise_gate.clamp(0.0, 1.0).powi(2) * 0.09;
            let target_gain = if self.gate_env >= thresh { 1.0 } else { 0.02 };
            let g_rate = if target_gain > self.gate_gain { 0.08 } else { 0.004 };
            self.gate_gain += (target_gain - self.gate_gain) * g_rate;
            l *= self.gate_gain;
            r *= self.gate_gain;
        }

        // 2. Overdrive Pedal
        if fx.pedal_overdrive > 0.01 {
            let drv = 1.0 + fx.pedal_overdrive.clamp(0.0, 1.0) * 9.0;
            let asym = |x: f32| {
                let s = x * drv;
                if s >= 0.0 {
                    (s * 1.15).tanh()
                } else {
                    (s * 0.85).tanh()
                }
            };
            let norm = (drv * 0.45).max(1.0).sqrt();
            l = asym(l) / norm;
            r = asym(r) / norm;
        }

        // 3. Guitar / Bass Amp + Cabinet Simulator
        if fx.amp_model != AmpModel::Off {
            self.update_cab(fx.amp_model);
            let gain_amt = fx.amp_gain.clamp(0.0, 1.0);
            let (pre, bias, trim) = match fx.amp_model {
                AmpModel::Off => (1.0, 0.0, 1.0),
                AmpModel::CleanTwin => (1.0 + gain_amt * 2.2, 0.02, 0.92),
                AmpModel::WarmTweed => (1.4 + gain_amt * 4.5, 0.08, 0.82),
                AmpModel::BritishCrunch => (1.8 + gain_amt * 8.0, 0.12, 0.72),
                AmpModel::HighGain => (2.6 + gain_amt * 14.0, 0.16, 0.62),
                AmpModel::BassRig => (1.3 + gain_amt * 3.8, 0.05, 0.88),
            };
            l = ((l * pre + bias).tanh() - bias.tanh()) * trim;
            r = ((r * pre + bias).tanh() - bias.tanh()) * trim;
            let (bl, br) = self.cab_body.process(l, r);
            (l, r) = self.cab_lp.process(bl, br);
        }

        // 4. 4-stage Allpass Phaser
        if fx.pedal_phaser > 0.01 {
            self.phaser_phase = (self.phaser_phase + 0.42 / self.sr).fract();
            let lfo = 0.5 + 0.5 * (self.phaser_phase * std::f32::consts::TAU).sin();
            let center_hz = 220.0 + lfo * 2180.0;
            let k = (PI * (center_hz / self.sr).clamp(0.001, 0.45)).tan();
            let a = (k - 1.0) / (k + 1.0);
            let mut pl = l;
            let mut pr = r;
            for i in 0..4 {
                let yl = a * pl + self.phaser_z_l[i];
                self.phaser_z_l[i] = pl - a * yl;
                pl = yl;
                let yr = a * pr + self.phaser_z_r[i];
                self.phaser_z_r[i] = pr - a * yr;
                pr = yr;
            }
            let mix = fx.pedal_phaser.clamp(0.0, 1.0) * 0.55;
            l = l * (1.0 - mix * 0.4) + pl * mix;
            r = r * (1.0 - mix * 0.4) + pr * mix;
        }

        // 5. Tempo-synced Tremolo Pedal (1/8 note rate)
        if fx.pedal_tremolo > 0.01 {
            let hz = (bpm.clamp(40.0, 220.0) / 60.0) * 2.0;
            self.trem_phase = (self.trem_phase + hz / self.sr).fract();
            let depth = fx.pedal_tremolo.clamp(0.0, 1.0) * 0.72;
            let mod_gain = 1.0 - depth * (0.5 + 0.5 * (self.trem_phase * std::f32::consts::TAU).sin());
            l *= mod_gain;
            r *= mod_gain;
        }

        // Warmth saturation
        if fx.drive > 0.01 {
            let g = 1.0 + fx.drive * 4.5;
            l = (l * g).tanh() / g.sqrt();
            r = (r * g).tanh() / g.sqrt();
        }

        // 3-band EQ
        if fx.eq_low.abs() > 0.1 || fx.eq_mid.abs() > 0.1 || fx.eq_high.abs() > 0.1 {
            self.update_eq(fx.eq_low, fx.eq_mid, fx.eq_high);
            let (l1, r1) = self.eq_low.process(l, r);
            let (l2, r2) = self.eq_mid.process(l1, r1);
            (l, r) = self.eq_high.process(l2, r2);
        }

        // Stereo Chorus & Lo-Fi Tape modulation
        let mod_len = self.mod_l.len();
        if mod_len > 4 {
            self.mod_l[self.mod_pos] = l;
            self.mod_r[self.mod_pos] = r;

            if fx.chorus > 0.005 {
                self.chorus_phase = (self.chorus_phase + 0.65 / self.sr).fract();
                let lfo_l = (self.chorus_phase * std::f32::consts::TAU).sin();
                let lfo_r = (self.chorus_phase * std::f32::consts::TAU).cos();
                let tap_l = (0.012 + 0.004 * lfo_l) * self.sr;
                let tap_r = (0.013 + 0.004 * lfo_r) * self.sr;
                let wet_l = read_interp(&self.mod_l, self.mod_pos, tap_l);
                let wet_r = read_interp(&self.mod_r, self.mod_pos, tap_r);
                let mix = fx.chorus.clamp(0.0, 1.0) * 0.45;
                l = l * (1.0 - mix * 0.35) + wet_l * mix;
                r = r * (1.0 - mix * 0.35) + wet_r * mix;
            }

            if fx.tape_lofi > 0.005 {
                self.tape_phase = (self.tape_phase + 0.95 / self.sr).fract();
                let wobble = (self.tape_phase * std::f32::consts::TAU).sin() * 0.0022 * fx.tape_lofi;
                let tap = (0.004 + wobble.abs()) * self.sr;
                let wl = read_interp(&self.mod_l, self.mod_pos, tap);
                let wr = read_interp(&self.mod_r, self.mod_pos, tap);
                let sat_l = (wl * (1.0 + fx.tape_lofi * 1.8) + 0.03 * fx.tape_lofi).tanh();
                let sat_r = (wr * (1.0 + fx.tape_lofi * 1.8) + 0.03 * fx.tape_lofi).tanh();
                let alpha = (1.0 - fx.tape_lofi * 0.65).clamp(0.15, 1.0);
                self.tape_lp_l += (sat_l - self.tape_lp_l) * alpha;
                self.tape_lp_r += (sat_r - self.tape_lp_r) * alpha;
                let blend = fx.tape_lofi.clamp(0.0, 1.0) * 0.85;
                l = l * (1.0 - blend) + self.tape_lp_l * blend;
                r = r * (1.0 - blend) + self.tape_lp_r * blend;
            }

            self.mod_pos = (self.mod_pos + 1) % mod_len;
        }

        // Track Compressor (smooth peak follower + 4:1 soft knee + makeup)
        if fx.compressor > 0.01 {
            let level = l.abs().max(r.abs());
            let atk = 1.0 - (-1.0 / (0.006 * self.sr)).exp();
            let rel = 1.0 - (-1.0 / (0.090 * self.sr)).exp();
            let coeff = if level > self.comp_env { atk } else { rel };
            self.comp_env += (level - self.comp_env) * coeff;

            let thresh = 0.65 - fx.compressor.clamp(0.0, 1.0) * 0.45;
            let gain = if self.comp_env > thresh {
                let over = self.comp_env - thresh;
                (thresh + over * 0.25) / self.comp_env.max(1e-5)
            } else {
                1.0
            };
            let makeup = 1.0 + fx.compressor.clamp(0.0, 1.0) * 0.42;
            l *= gain * makeup;
            r *= gain * makeup;
        }

        // Tempo-synced ping-pong stereo delay
        let buf_len = self.delay_l.len();
        if buf_len > 0 {
            let beat_secs = 60.0 / bpm.clamp(40.0, 220.0);
            let delay_secs = beat_secs
                * match fx.delay_subdiv {
                    DelaySubdiv::Eighth => 0.5,
                    DelaySubdiv::DottedEighth => 0.75,
                    DelaySubdiv::Quarter => 1.0,
                };
            let tap = ((delay_secs * self.sr) as usize).clamp(1, buf_len - 1);
            let read_idx = (self.delay_pos + buf_len - tap) % buf_len;
            let dl = self.delay_l[read_idx];
            let dr = self.delay_r[read_idx];
            let fb = 0.36;
            self.delay_l[self.delay_pos] = l * 0.7 + dr * fb;
            self.delay_r[self.delay_pos] = r * 0.7 + dl * fb;
            self.delay_pos = (self.delay_pos + 1) % buf_len;

            if fx.delay_send > 0.005 {
                let wet = fx.delay_send * 0.55;
                l += dl * wet;
                r += dr * wet;
            }
        }

        (l, r)
    }
}

struct Comb {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
            filter_store: 0.0,
        }
    }

    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        self.filter_store = out * (1.0 - damp) + self.filter_store * damp;
        self.buf[self.idx] = input + self.filter_store * feedback;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

struct Allpass {
    buf: Vec<f32>,
    idx: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        let bufout = self.buf[self.idx];
        let out = -input + bufout;
        self.buf[self.idx] = input + bufout * 0.5;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

/// Lush stereo Freeverb-style master reverb.
pub struct StereoReverb {
    combs_l: Vec<Comb>,
    combs_r: Vec<Comb>,
    allpass_l: Vec<Allpass>,
    allpass_r: Vec<Allpass>,
}

impl StereoReverb {
    pub fn new(sample_rate: u32) -> Self {
        let scale = sample_rate.max(8000) as f32 / 44_100.0;
        let comb_lens = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        let ap_lens = [556, 441, 341, 225];
        let spread = 23usize;
        Self {
            combs_l: comb_lens
                .iter()
                .map(|&n| Comb::new((n as f32 * scale) as usize))
                .collect(),
            combs_r: comb_lens
                .iter()
                .map(|&n| Comb::new(((n + spread) as f32 * scale) as usize))
                .collect(),
            allpass_l: ap_lens
                .iter()
                .map(|&n| Allpass::new((n as f32 * scale) as usize))
                .collect(),
            allpass_r: ap_lens
                .iter()
                .map(|&n| Allpass::new(((n + spread) as f32 * scale) as usize))
                .collect(),
        }
    }

    pub fn process(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let mono = (in_l + in_r) * 0.015;
        let feedback = 0.80;
        let damp = 0.28;
        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        for c in &mut self.combs_l {
            out_l += c.process(mono, feedback, damp);
        }
        for c in &mut self.combs_r {
            out_r += c.process(mono, feedback, damp);
        }
        for ap in &mut self.allpass_l {
            out_l = ap.process(out_l);
        }
        for ap in &mut self.allpass_r {
            out_r = ap.process(out_r);
        }
        (out_l, out_r)
    }
}

pub struct MasterBusDsp {
    sr: f32,
    glue_env: f32,
    lim_env: f32,
}

impl MasterBusDsp {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sr: sample_rate.max(8000) as f32,
            glue_env: 0.0,
            lim_env: 0.0,
        }
    }

    pub fn process(&mut self, mut l: f32, mut r: f32, glue: bool, limiter: bool) -> (f32, f32) {
        if glue {
            let level = l.abs().max(r.abs());
            let atk = 1.0 - (-1.0 / (0.012 * self.sr)).exp();
            let rel = 1.0 - (-1.0 / (0.110 * self.sr)).exp();
            let coeff = if level > self.glue_env { atk } else { rel };
            self.glue_env += (level - self.glue_env) * coeff;

            let thresh = 0.45;
            let gain = if self.glue_env > thresh {
                let over = self.glue_env - thresh;
                (thresh + over / 2.2) / self.glue_env.max(1e-5)
            } else {
                1.0
            };
            let makeup = 1.14;
            l *= gain * makeup;
            r *= gain * makeup;
        }

        if limiter {
            let peak = l.abs().max(r.abs());
            let atk = 1.0 - (-1.0 / (0.0005 * self.sr)).exp();
            let rel = 1.0 - (-1.0 / (0.065 * self.sr)).exp();
            let coeff = if peak > self.lim_env { atk } else { rel };
            self.lim_env += (peak - self.lim_env) * coeff;

            let ceiling = 0.95;
            if self.lim_env > ceiling {
                let scale = ceiling / self.lim_env.max(1e-5);
                l *= scale;
                r *= scale;
            }
            l = l.clamp(-0.98, 0.98);
            r = r.clamp(-0.98, 0.98);
        }

        (soft_limit(l), soft_limit(r))
    }
}

pub fn soft_limit(s: f32) -> f32 {
    if s.abs() <= 0.85 {
        s
    } else {
        let sign = s.signum();
        let excess = (s.abs() - 0.85) / 0.15;
        sign * (0.85 + 0.145 * excess.tanh())
    }
}

fn read_interp(buf: &[f32], write_pos: usize, delay_samples: f32) -> f32 {
    let len = buf.len();
    if len == 0 {
        return 0.0;
    }
    let d = delay_samples.clamp(0.0, (len - 2) as f32);
    let idx0 = d.floor() as usize;
    let frac = d - idx0 as f32;
    let p0 = (write_pos + len - idx0) % len;
    let p1 = (write_pos + len - (idx0 + 1)) % len;
    buf[p0] + (buf[p1] - buf[p0]) * frac
}
