//! Offline key-locked vocal/melodic pitch correction using YIN pitch tracking + TD-PSOLA.

use std::f64::consts::TAU;

use rustle_core::model::{AudioAsset, ScaleKind};

use crate::tuner::detect_pitch;

#[derive(Clone, Copy)]
struct FrameInfo {
    freq_hz: f32,
    shift_semis: f32,
    voiced: bool,
}

/// Gently or firmly snap voiced pitches in `asset` toward the nearest scale degree of `(key_root, scale)`.
pub fn correct_audio_pitch(
    asset: &AudioAsset,
    key_root: u8,
    scale: ScaleKind,
    amount: f32,
) -> AudioAsset {
    let amt = amount.clamp(0.0, 1.0);
    let frames = asset.frames();
    if amt <= 0.01 || frames < 512 {
        return asset.clone();
    }

    let sr = asset.sample_rate.max(8000) as usize;
    let mut mono = Vec::with_capacity(frames);
    for f in 0..frames {
        mono.push(0.5 * (asset.samples[f * 2] + asset.samples[f * 2 + 1]));
    }

    let win = ((sr as f32 * 0.032) as usize).clamp(256, frames);
    let hop = ((sr as f32 * 0.010) as usize).max(64);
    let num_frames = frames.div_ceil(hop);

    let mut info = Vec::with_capacity(num_frames);
    for idx in 0..num_frames {
        let start = (idx * hop).min(frames.saturating_sub(win));
        let end = (start + win).min(frames);
        if let Some(r) = detect_pitch(&mono[start..end], sr as u32)
            && r.clarity >= 0.72
            && (75.0..=950.0).contains(&r.freq_hz)
        {
            let midi = 69.0 + 12.0 * (r.freq_hz / 440.0).log2();
            let target = scale.nearest_pitch(key_root, midi);
            let raw_shift = (target - midi).clamp(-3.0, 3.0) * amt;
            info.push(FrameInfo {
                freq_hz: r.freq_hz,
                shift_semis: raw_shift,
                voiced: true,
            });
        } else {
            info.push(FrameInfo {
                freq_hz: 120.0,
                shift_semis: 0.0,
                voiced: false,
            });
        }
    }

    // Smooth shift contour across voiced neighbors to avoid pitch warble.
    let raw = info.clone();
    for i in 0..num_frames {
        if !raw[i].voiced {
            continue;
        }
        let mut acc = raw[i].shift_semis * 0.5;
        let mut wsum = 0.5f32;
        if i > 0 && raw[i - 1].voiced {
            acc += raw[i - 1].shift_semis * 0.25;
            wsum += 0.25;
        }
        if i + 1 < num_frames && raw[i + 1].voiced {
            acc += raw[i + 1].shift_semis * 0.25;
            wsum += 0.25;
        }
        info[i].shift_semis = acc / wsum;
    }

    // 1. Place analysis marks locked to local waveform peaks (for voiced segments) or fixed hops.
    let default_period = (sr as f64) * 0.010;
    let mut ana_marks: Vec<(f64, f64)> = Vec::new(); // (sample_pos, ana_period)
    let mut p = 0.0f64;
    while (p as usize) < frames {
        let fi = ((p as usize) / hop).min(num_frames - 1);
        let inf = info[fi];
        let period = if inf.voiced {
            (sr as f64 / inf.freq_hz as f64).clamp(32.0, (sr as f64 / 65.0).max(64.0))
        } else {
            default_period
        };

        let mut mark = p;
        if inf.voiced {
            let search = (period * 0.22) as isize;
            let c = p.round() as isize;
            let lo = (c - search).max(0) as usize;
            let hi = (c + search).min((frames - 1) as isize) as usize;
            let mut best_i = lo;
            let mut best_v = f32::NEG_INFINITY;
            for (k, &v) in mono.iter().enumerate().take(hi + 1).skip(lo) {
                if v > best_v {
                    best_v = v;
                    best_i = k;
                }
            }
            if ana_marks.last().is_none_or(|&(prev, _)| (best_i as f64) - prev >= period * 0.5) {
                mark = best_i as f64;
            }
        }
        ana_marks.push((mark, period));
        p = mark + period;
    }

    if ana_marks.len() < 2 {
        return asset.clone();
    }

    // 2. Place synthesis marks at target shifted periods and overlap-add Hann-windowed periods.
    let mut out = vec![0.0f32; frames * 2];
    let mut norm = vec![0.0f32; frames];
    let mut t_syn = 0.0f64;
    let mut a_cursor = 0usize;

    while (t_syn as usize) < frames {
        while a_cursor + 1 < ana_marks.len()
            && (ana_marks[a_cursor + 1].0 - t_syn).abs() <= (ana_marks[a_cursor].0 - t_syn).abs()
        {
            a_cursor += 1;
        }
        let (t_ana, ana_period) = ana_marks[a_cursor];
        let fi = ((t_syn as usize) / hop).min(num_frames - 1);
        let inf = info[fi];
        let ratio = 2.0f64.powf(inf.shift_semis as f64 / 12.0);
        let syn_period = if inf.voiced {
            (ana_period / ratio).clamp(24.0, ana_period * 2.0)
        } else {
            ana_period
        };

        let half_w = ana_period.ceil() as isize;
        let full_w = (half_w * 2).max(2) as f64;
        let center_s = t_syn.round() as isize;
        let center_a = t_ana.round() as isize;

        for k in -half_w..=half_w {
            let out_i = center_s + k;
            let src_i = center_a + k;
            if out_i < 0 || (out_i as usize) >= frames || src_i < 0 || (src_i as usize) >= frames {
                continue;
            }
            let u = (k + half_w) as f64 / full_w;
            let w = (0.5 * (1.0 - (TAU * u).cos())) as f32;
            if w <= 1e-6 {
                continue;
            }
            let oi = out_i as usize;
            let si = src_i as usize;
            out[oi * 2] += asset.samples[si * 2] * w;
            out[oi * 2 + 1] += asset.samples[si * 2 + 1] * w;
            norm[oi] += w;
        }

        t_syn += syn_period;
    }

    for f in 0..frames {
        let d = norm[f];
        if d > 1e-3 {
            out[f * 2] = (out[f * 2] / d).clamp(-1.0, 1.0);
            out[f * 2 + 1] = (out[f * 2 + 1] / d).clamp(-1.0, 1.0);
        } else {
            out[f * 2] = asset.samples[f * 2];
            out[f * 2 + 1] = asset.samples[f * 2 + 1];
        }
    }

    AudioAsset::from_stereo(asset.name.clone(), asset.sample_rate, out)
}
