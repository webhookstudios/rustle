//! Granular overlap-add time-stretch and independent pitch-shifting for AudioClips.

use std::f64::consts::TAU;

use rustle_core::model::AudioAsset;

const GRAIN_SECS: f64 = 0.048;

#[derive(Clone, Copy, Debug)]
pub struct StretchParams {
    pub trim_start_secs: f64,
    pub playback_rate: f32,
    pub pitch_semitones: f32,
    pub preserve_pitch: bool,
    pub reversed: bool,
}

impl Default for StretchParams {
    fn default() -> Self {
        Self {
            trim_start_secs: 0.0,
            playback_rate: 1.0,
            pitch_semitones: 0.0,
            preserve_pitch: true,
            reversed: false,
        }
    }
}

fn read_stereo_linear(asset: &AudioAsset, secs: f64) -> (f32, f32) {
    let frames = asset.frames();
    if frames < 2 {
        return (0.0, 0.0);
    }
    let f_pos = secs * asset.sample_rate as f64;
    if f_pos < 0.0 || f_pos >= (frames - 1) as f64 {
        return (0.0, 0.0);
    }
    let idx = f_pos as usize;
    let frac = (f_pos - idx as f64) as f32;
    let l0 = asset.samples[idx * 2];
    let r0 = asset.samples[idx * 2 + 1];
    let l1 = asset.samples[(idx + 1) * 2];
    let r1 = asset.samples[(idx + 1) * 2 + 1];
    (l0 + (l1 - l0) * frac, r0 + (r1 - r0) * frac)
}

/// Sample `asset` at `elapsed_secs` with optional reverse, speed scaling, and independent pitch shift.
pub fn sample_audio_stretched(
    asset: &AudioAsset,
    elapsed_secs: f64,
    params: StretchParams,
) -> (f32, f32) {
    if asset.frames() < 2 || elapsed_secs < 0.0 {
        return (0.0, 0.0);
    }
    let total_secs = asset.duration_secs();
    let trim = params.trim_start_secs.max(0.0);
    let rate = (params.playback_rate.clamp(0.25, 4.0)) as f64;
    let semis = params.pitch_semitones.clamp(-12.0, 12.0) as f64;
    let pitch_ratio = 2.0f64.powf(semis / 12.0);

    let map_asset_secs = |t: f64| -> f64 {
        if params.reversed {
            total_secs - trim - t
        } else {
            trim + t
        }
    };

    // Zero-overhead linear fast path when neither time-stretch nor pitch-shift is active.
    if (!params.preserve_pitch || (rate - 1.0).abs() < 0.005) && semis.abs() < 0.01 {
        return read_stereo_linear(asset, map_asset_secs(elapsed_secs * rate));
    }

    // Two 50%-overlapping Hann grains (weights sum identically to 1.0).
    let dir = if params.reversed { -1.0 } else { 1.0 };
    let inner_rate = if params.preserve_pitch {
        pitch_ratio
    } else {
        rate * pitch_ratio
    };

    let mut out_l = 0.0f32;
    let mut out_r = 0.0f32;
    for k in 0..2 {
        let phase_offset = (k as f64) * 0.5;
        let u = (elapsed_secs / GRAIN_SECS) + phase_offset;
        let grain_idx = u.floor();
        let phi = u - grain_idx; // 0..1 across this grain
        let weight = (0.5 * (1.0 - (TAU * phi).cos())) as f32;
        if weight <= 1e-5 {
            continue;
        }
        let grain_start_elapsed = (grain_idx - phase_offset) * GRAIN_SECS;
        let anchor_src = map_asset_secs(grain_start_elapsed * rate);
        let sample_t = anchor_src + dir * (phi * GRAIN_SECS) * inner_rate;
        let (gl, gr) = read_stereo_linear(asset, sample_t);
        out_l += gl * weight;
        out_r += gr * weight;
    }

    (out_l, out_r)
}
