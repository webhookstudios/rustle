//! Offline mixdown and export to WAV (16/24-bit), MP3 (via system FFmpeg), MIDI, and track stems.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use rustle_core::io_midi::export_song_midi;
use rustle_core::io_wav::{WavBitDepth, write_wav_file};
use rustle_core::model::Song;

use crate::fx::soft_limit;
use crate::render::SongRenderer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Wav16,
    Wav24,
    Mp3,
    Midi,
}

impl ExportFormat {
    pub const ALL: [Self; 4] = [Self::Wav16, Self::Wav24, Self::Mp3, Self::Midi];

    pub fn label(self) -> &'static str {
        match self {
            Self::Wav16 => "WAV (16-bit)",
            Self::Wav24 => "WAV (24-bit)",
            Self::Mp3 => "MP3 (192 kbps)",
            Self::Midi => "MIDI (.mid)",
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Self::Wav16 | Self::Wav24 => "wav",
            Self::Mp3 => "mp3",
            Self::Midi => "mid",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportRange {
    WholeSong,
    LoopRegion,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExportLoudness {
    #[default]
    RawMix,
    PeakNormalize,
    LoudMinus14Lufs,
}

impl ExportLoudness {
    pub const ALL: [Self; 3] = [Self::RawMix, Self::PeakNormalize, Self::LoudMinus14Lufs];

    pub fn label(self) -> &'static str {
        match self {
            Self::RawMix => "Raw Mix",
            Self::PeakNormalize => "Peak -1 dB",
            Self::LoudMinus14Lufs => "Loud -14 LUFS",
        }
    }
}

/// Apply peak normalization or target streaming loudness scaling with safe ceiling limiting.
pub fn apply_export_loudness(pcm: &mut [f32], mode: ExportLoudness) {
    if pcm.is_empty() || mode == ExportLoudness::RawMix {
        return;
    }
    let peak = pcm.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    if peak < 1e-5 {
        return;
    }
    match mode {
        ExportLoudness::RawMix => {}
        ExportLoudness::PeakNormalize => {
            let gain = 0.89125 / peak;
            for s in pcm {
                *s = (*s * gain).clamp(-0.98, 0.98);
            }
        }
        ExportLoudness::LoudMinus14Lufs => {
            let mean_sq = pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len() as f32;
            let rms = mean_sq.sqrt().max(1e-5);
            // -14 dBFS RMS target (~0.1995 linear) capped to avoid excessive noise-floor boost.
            let desired_gain = (0.1995 / rms).min(6.0);
            for s in pcm {
                *s = soft_limit((*s * desired_gain).clamp(-1.25, 1.25)).clamp(-0.95, 0.95);
            }
        }
    }
}

/// Render a song offline to an interleaved stereo buffer at `sample_rate`.
pub fn render_offline(song: &Song, range: ExportRange, sample_rate: u32) -> Vec<f32> {
    let mut render_song = song.clone();
    // Avoid infinite wrapping during offline mixdown; render exact span + 1.5s reverb tail.
    render_song.loop_enabled = false;

    let (start_beat, end_beat) = match range {
        ExportRange::LoopRegion if song.loop_end_beat > song.loop_start_beat => {
            (song.loop_start_beat, song.loop_end_beat)
        }
        _ => {
            let mut max_b = song.beats_per_bar() * 4.0;
            for t in &song.tracks {
                for c in &t.clips {
                    max_b = max_b.max(c.end_beat());
                }
            }
            (0.0, max_b)
        }
    };

    let dur_secs = song.beat_to_secs(end_beat - start_beat).max(0.5);
    let tail_secs = 1.5;
    let total_frames = ((dur_secs + tail_secs) * sample_rate as f64).round() as usize;

    let mut renderer = SongRenderer::new(sample_rate, render_song);
    renderer.seek_beat(start_beat);
    renderer.set_playing(true);

    let mut out = vec![0.0f32; total_frames * 2];
    let block_frames = 512usize;
    let mut done = 0usize;
    while done < total_frames {
        let take = (total_frames - done).min(block_frames);
        let slice = &mut out[done * 2..(done + take) * 2];
        renderer.render_block(slice);
        done += take;
    }
    out
}

pub fn export_audio(
    song: &Song,
    path: &Path,
    format: ExportFormat,
    range: ExportRange,
) -> Result<(), String> {
    export_audio_with_loudness(song, path, format, range, ExportLoudness::RawMix)
}

pub fn export_audio_with_loudness(
    song: &Song,
    path: &Path,
    format: ExportFormat,
    range: ExportRange,
    loudness: ExportLoudness,
) -> Result<(), String> {
    match format {
        ExportFormat::Midi => export_song_midi(song, path),
        ExportFormat::Wav16 => {
            let mut pcm = render_offline(song, range, 44_100);
            apply_export_loudness(&mut pcm, loudness);
            write_wav_file(path, &pcm, 44_100, WavBitDepth::Bits16)
        }
        ExportFormat::Wav24 => {
            let mut pcm = render_offline(song, range, 44_100);
            apply_export_loudness(&mut pcm, loudness);
            write_wav_file(path, &pcm, 44_100, WavBitDepth::Bits24)
        }
        ExportFormat::Mp3 => {
            let mut pcm = render_offline(song, range, 44_100);
            apply_export_loudness(&mut pcm, loudness);
            let tmp_wav =
                std::env::temp_dir().join(format!("rustle-export-{}.wav", std::process::id()));
            write_wav_file(&tmp_wav, &pcm, 44_100, WavBitDepth::Bits16)?;
            let status = Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-i"])
                .arg(&tmp_wav)
                .args(["-b:a", "192k"])
                .arg(path)
                .status();
            let _ = fs::remove_file(&tmp_wav);
            match status {
                Ok(s) if s.success() => Ok(()),
                Ok(_) => Err("FFmpeg could not convert the audio to MP3.".to_string()),
                Err(_) => Err(
                    "MP3 export needs FFmpeg installed. You can export as WAV right away."
                        .to_string(),
                ),
            }
        }
    }
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "Track".to_string()
    } else {
        cleaned
    }
}

/// Bounce each audible track individually as an aligned WAV file inside `out_dir`.
pub fn export_stems(
    song: &Song,
    out_dir: &Path,
    depth: WavBitDepth,
    range: ExportRange,
    loudness: ExportLoudness,
) -> Result<Vec<PathBuf>, String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("Could not create stems folder: {e}"))?;

    let mut written = Vec::new();
    for (idx, tr) in song.tracks.iter().enumerate() {
        if !song.is_track_audible(tr) {
            continue;
        }
        let mut isolated = song.clone();
        for (j, other) in isolated.tracks.iter_mut().enumerate() {
            other.solo = false;
            other.mute = j != idx;
        }
        let mut pcm = render_offline(&isolated, range, 44_100);
        apply_export_loudness(&mut pcm, loudness);

        let file_name = format!("{:02}_{}.wav", idx + 1, sanitize_filename(&tr.name));
        let dest = out_dir.join(file_name);
        write_wav_file(&dest, &pcm, 44_100, depth)?;
        written.push(dest);
    }

    if written.is_empty() {
        return Err("No audible tracks to export as stems.".to_string());
    }
    Ok(written)
}
