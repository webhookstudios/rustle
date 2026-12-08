//! Pure-Rust RIFF WAV writer (16-bit & 24-bit stereo PCM) and Symphonia audio file decoder.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

use crate::model::AudioAsset;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WavBitDepth {
    Bits16,
    Bits24,
}

/// Encode interleaved stereo `f32` samples into RIFF WAV bytes in memory.
pub fn encode_wav_bytes(
    interleaved_stereo: &[f32],
    sample_rate: u32,
    depth: WavBitDepth,
) -> Vec<u8> {
    let channels: u16 = 2;
    let bytes_per_sample: u16 = match depth {
        WavBitDepth::Bits16 => 2,
        WavBitDepth::Bits24 => 3,
    };
    let bits_per_sample = bytes_per_sample * 8;
    let block_align = channels * bytes_per_sample;
    let byte_rate = sample_rate * block_align as u32;
    let data_bytes = (interleaved_stereo.len() * bytes_per_sample as usize) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    match depth {
        WavBitDepth::Bits16 => {
            for &s in interleaved_stereo {
                let q = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                out.extend_from_slice(&q.to_le_bytes());
            }
        }
        WavBitDepth::Bits24 => {
            for &s in interleaved_stereo {
                let q = (s.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32;
                let b = q.to_le_bytes();
                out.extend_from_slice(&b[0..3]);
            }
        }
    }
    out
}

pub fn write_wav_file(
    path: &Path,
    interleaved_stereo: &[f32],
    sample_rate: u32,
    depth: WavBitDepth,
) -> Result<(), String> {
    let bytes = encode_wav_bytes(interleaved_stereo, sample_rate, depth);
    let file = File::create(path).map_err(|e| format!("Could not create WAV file: {e}"))?;
    let mut w = BufWriter::new(file);
    w.write_all(&bytes)
        .map_err(|e| format!("Could not write WAV file: {e}"))?;
    w.flush()
        .map_err(|e| format!("Could not finish WAV file: {e}"))?;
    Ok(())
}

/// Decode an audio file (WAV, MP3, FLAC, OGG, M4A, AAC) into an interleaved stereo `AudioAsset`.
pub fn decode_audio_file(path: &Path) -> Result<AudioAsset, String> {
    let file = File::open(path).map_err(|e| format!("Could not open audio file: {e}"))?;
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(&ext.to_ascii_lowercase());
    }
    let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| format!("Could not read audio format: {e}"))?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "No audio track found in file.".to_string())?
        .clone();
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| "Missing audio stream details.".to_string())?
        .clone();

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|_| "Rustle cannot decode this audio format.".to_string())?;

    let mut sample_rate = params.sample_rate.unwrap_or(44_100);
    let mut stereo: Vec<f32> = Vec::new();
    let mut decoded: Vec<f32> = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::ResetRequired) => {
                if let Ok(t) = format.default_track(TrackType::Audio).ok_or(())
                    && let Some(ap) = t.codec_params.as_ref().and_then(|p| p.audio())
                    && let Ok(d) = symphonia::default::get_codecs()
                        .make_audio_decoder(ap, &AudioDecoderOptions::default())
                {
                    decoder = d;
                    continue;
                }
                break;
            }
            Err(SymError::IoError(_)) => break,
            Err(e) => return Err(format!("Could not read audio packet: {e}")),
        };
        if packet.track_id != track.id {
            continue;
        }
        let buf = match decoder.decode(&packet) {
            Ok(b) => b,
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("Could not decode audio: {e}")),
        };
        sample_rate = buf.spec().rate();
        let ch = buf.spec().channels().count().max(1);
        buf.copy_to_vec_interleaved::<f32>(&mut decoded);
        if ch == 1 {
            stereo.reserve(decoded.len() * 2);
            for &s in &decoded {
                stereo.push(s);
                stereo.push(s);
            }
        } else {
            let frames = decoded.len() / ch;
            stereo.reserve(frames * 2);
            for f in 0..frames {
                stereo.push(decoded[f * ch]);
                stereo.push(decoded[f * ch + 1]);
            }
        }
    }

    if stereo.is_empty() {
        return Err("The audio file contains no sound.".to_string());
    }
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Audio")
        .to_string();
    Ok(AudioAsset::from_stereo(name, sample_rate, stereo))
}

/// Decode RIFF PCM WAV bytes directly (used for fast self-contained `.rustle` project loading).
pub fn decode_wav_bytes(bytes: &[u8], name: impl Into<String>) -> Result<AudioAsset, String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Not a valid WAV stream.".to_string());
    }
    let mut pos = 12usize;
    let mut channels = 2u16;
    let mut sample_rate = 44_100u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body_start = pos + 8;
        let body_end = (body_start + size).min(bytes.len());
        if id == b"fmt " && body_end - body_start >= 16 {
            let fmt = &bytes[body_start..body_end];
            channels = u16::from_le_bytes(fmt[2..4].try_into().unwrap()).max(1);
            sample_rate = u32::from_le_bytes(fmt[4..8].try_into().unwrap()).max(8000);
            bits_per_sample = u16::from_le_bytes(fmt[14..16].try_into().unwrap());
        } else if id == b"data" {
            data_slice = Some(&bytes[body_start..body_end]);
        }
        pos = body_start + size + (size & 1);
    }

    let raw = data_slice.ok_or_else(|| "WAV data chunk missing.".to_string())?;
    let mut stereo = Vec::new();
    match bits_per_sample {
        16 => {
            let step = channels as usize * 2;
            let frames = raw.len() / step;
            stereo.reserve(frames * 2);
            for f in 0..frames {
                let off = f * step;
                let l = i16::from_le_bytes([raw[off], raw[off + 1]]) as f32 / 32768.0;
                let r = if channels >= 2 {
                    i16::from_le_bytes([raw[off + 2], raw[off + 3]]) as f32 / 32768.0
                } else {
                    l
                };
                stereo.push(l);
                stereo.push(r);
            }
        }
        24 => {
            let step = channels as usize * 3;
            let frames = raw.len() / step;
            stereo.reserve(frames * 2);
            let read24 = |b: &[u8]| -> f32 {
                let sign = if b[2] & 0x80 != 0 { 0xFF } else { 0x00 };
                let v = i32::from_le_bytes([b[0], b[1], b[2], sign]);
                v as f32 / 8_388_608.0
            };
            for f in 0..frames {
                let off = f * step;
                let l = read24(&raw[off..off + 3]);
                let r = if channels >= 2 {
                    read24(&raw[off + 3..off + 6])
                } else {
                    l
                };
                stereo.push(l);
                stereo.push(r);
            }
        }
        other => return Err(format!("Unsupported WAV bit depth: {other}")),
    }

    Ok(AudioAsset::from_stereo(name, sample_rate, stereo))
}
