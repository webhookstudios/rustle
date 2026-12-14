//! Live chromatic YIN pitch detector for guitar/bass/vocal tuning & vocal pitch analysis.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TunerReading {
    pub freq_hz: f32,
    pub midi_note: u8,
    pub cents: f32,
    pub clarity: f32,
}

/// Detect fundamental pitch of mono audio samples using the YIN algorithm (`65 Hz..1100 Hz`).
pub fn detect_pitch(samples: &[f32], sample_rate: u32) -> Option<TunerReading> {
    let n = samples.len();
    let sr = sample_rate.max(8000) as f32;
    let min_lag = ((sr / 1100.0).floor() as usize).max(4);
    let max_lag = ((sr / 65.0).ceil() as usize).min(n / 2);
    if n < 256 || max_lag <= min_lag + 2 {
        return None;
    }

    let rms = (samples.iter().map(|&s| s * s).sum::<f32>() / n as f32).sqrt();
    if rms < 0.008 {
        return None;
    }

    let win = n - max_lag;
    if win < 64 {
        return None;
    }

    let mut diff = vec![0.0f32; max_lag + 1];
    for tau in 1..=max_lag {
        let mut sum = 0.0f32;
        for j in 0..win {
            let d = samples[j] - samples[j + tau];
            sum += d * d;
        }
        diff[tau] = sum;
    }

    let mut cmnd = vec![1.0f32; max_lag + 1];
    let mut running_sum = 0.0f32;
    for tau in 1..=max_lag {
        running_sum += diff[tau];
        if running_sum > 1e-12 {
            cmnd[tau] = diff[tau] * (tau as f32) / running_sum;
        }
    }

    let mut chosen_tau = None;
    let mut min_val = f32::INFINITY;
    let mut min_tau = min_lag;

    for (tau, &val) in cmnd.iter().enumerate().take(max_lag + 1).skip(min_lag) {
        if val < min_val {
            min_val = val;
            min_tau = tau;
        }
        if val < 0.18 {
            let mut t = tau;
            while t < max_lag && cmnd[t + 1] < cmnd[t] {
                t += 1;
            }
            chosen_tau = Some((t, cmnd[t]));
            break;
        }
    }

    let (tau, val) = chosen_tau.unwrap_or((min_tau, min_val));
    if val >= 0.25 {
        return None;
    }

    // Parabolic interpolation around tau for sub-sample frequency precision.
    let refined_tau = if tau > min_lag && tau < max_lag {
        let s0 = cmnd[tau - 1];
        let s1 = cmnd[tau];
        let s2 = cmnd[tau + 1];
        let denom = 2.0 * (2.0 * s1 - s2 - s0);
        if denom.abs() > 1e-9 {
            tau as f32 + ((s2 - s0) / denom).clamp(-0.5, 0.5)
        } else {
            tau as f32
        }
    } else {
        tau as f32
    };

    let freq_hz = sr / refined_tau.max(1.0);
    if !(60.0..=1150.0).contains(&freq_hz) || !freq_hz.is_finite() {
        return None;
    }

    let midi_f = 69.0 + 12.0 * (freq_hz / 440.0).log2();
    let midi_rounded = midi_f.round();
    let cents = ((midi_f - midi_rounded) * 100.0).clamp(-50.0, 50.0);
    let midi_note = midi_rounded.clamp(0.0, 127.0) as u8;
    let clarity = (1.0 - val).clamp(0.0, 1.0);

    Some(TunerReading {
        freq_hz,
        midi_note,
        cents,
        clarity,
    })
}
