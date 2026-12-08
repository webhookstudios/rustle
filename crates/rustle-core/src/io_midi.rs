//! Pure-Rust Standard MIDI File (SMF format 1) exporter and importer.

use std::fs;
use std::path::Path;

use crate::model::{
    Clip, ClipContent, DRUM_ROWS, DrumKit, MAX_DRUM_STEPS, MidiNote, Song, Track, TrackKind,
};

const TICKS_PER_BEAT: u16 = 480;

/// General MIDI drum map for Rustle's 8 drum voices.
const DRUM_GM_NOTES: [u8; DRUM_ROWS] = [
    36, // Kick
    38, // Snare
    39, // Clap
    42, // Closed Hat
    46, // Open Hat
    45, // Tom
    56, // Perc / Rim / Cowbell
    49, // Crash
];

fn gm_to_drum_voice(note: u8) -> Option<usize> {
    match note {
        35 | 36 => Some(0),
        38 | 40 => Some(1),
        39 => Some(2),
        42 | 44 => Some(3),
        46 => Some(4),
        41 | 43 | 45 | 47 | 48 | 50 => Some(5),
        37 | 54 | 56 | 60..=79 => Some(6),
        49 | 51 | 52 | 55 | 57 | 59 => Some(7),
        _ => None,
    }
}

fn push_vlq(out: &mut Vec<u8>, mut val: u32) {
    let mut buf = [0u8; 5];
    let mut len = 0;
    loop {
        buf[len] = (val & 0x7F) as u8;
        len += 1;
        val >>= 7;
        if val == 0 {
            break;
        }
    }
    for i in (0..len).rev() {
        let mut b = buf[i];
        if i > 0 {
            b |= 0x80;
        }
        out.push(b);
    }
}

fn wrap_track_chunk(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"MTrk");
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(body);
    out
}

pub fn encode_song_midi(song: &Song) -> Vec<u8> {
    let mut track_chunks: Vec<Vec<u8>> = Vec::new();

    // Tempo & time-signature meta track (track 0).
    let mut meta = Vec::new();
    // Tempo meta event
    let us_per_beat = (60_000_000.0 / song.bpm.clamp(40.0, 220.0)).round() as u32;
    meta.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03]);
    meta.push(((us_per_beat >> 16) & 0xFF) as u8);
    meta.push(((us_per_beat >> 8) & 0xFF) as u8);
    meta.push((us_per_beat & 0xFF) as u8);
    // Time signature meta event
    let den_pow = (song.time_sig_den.max(1) as f32).log2().round().max(0.0) as u8;
    meta.extend_from_slice(&[0x00, 0xFF, 0x58, 0x04, song.time_sig_num.max(1), den_pow, 24, 8]);
    // End of track
    meta.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    track_chunks.push(wrap_track_chunk(&meta));

    let mut next_melodic_ch = 0u8;
    for track in &song.tracks {
        if track.kind == TrackKind::Audio {
            continue;
        }
        let ch = if track.kind == TrackKind::Drums {
            9 // MIDI channel 10 (0-indexed 9)
        } else {
            let c = next_melodic_ch;
            next_melodic_ch = (next_melodic_ch + 1) % 16;
            if next_melodic_ch == 9 {
                next_melodic_ch = 10;
            }
            c
        };

        #[derive(Clone, Copy)]
        struct Ev {
            tick: u32,
            order: u8,
            status: u8,
            d1: u8,
            d2: u8,
        }
        let mut events: Vec<Ev> = Vec::new();
        let bpb = song.beats_per_bar();

        for clip in &track.clips {
            match &clip.content {
                ClipContent::MidiNotes { pattern_beats, notes } => {
                    let pat = pattern_beats.max(0.25);
                    let reps = if clip.loop_content {
                        (clip.length_beats / pat).ceil().max(1.0) as usize
                    } else {
                        1
                    };
                    for r in 0..reps {
                        let rep_off = r as f64 * pat;
                        for n in notes {
                            let s = rep_off + n.start_beat;
                            if s >= clip.length_beats {
                                continue;
                            }
                            let e = (s + n.duration_beats).min(clip.length_beats);
                            let t_on = ((clip.start_beat + s) * TICKS_PER_BEAT as f64).round() as u32;
                            let t_off = ((clip.start_beat + e) * TICKS_PER_BEAT as f64)
                                .round()
                                .max(t_on as f64 + 1.0) as u32;
                            events.push(Ev {
                                tick: t_on,
                                order: 1,
                                status: 0x90 | ch,
                                d1: n.pitch & 0x7F,
                                d2: n.velocity.clamp(1, 127),
                            });
                            events.push(Ev {
                                tick: t_off,
                                order: 0,
                                status: 0x80 | ch,
                                d1: n.pitch & 0x7F,
                                d2: 0,
                            });
                        }
                    }
                }
                ClipContent::DrumPattern { steps_per_bar, rows } => {
                    let steps = (*steps_per_bar as usize).clamp(16, MAX_DRUM_STEPS);
                    let step_beats = bpb / steps as f64;
                    let total_steps = (clip.length_beats / step_beats).round().max(1.0) as usize;
                    for s_idx in 0..total_steps {
                        let pat_step = if clip.loop_content {
                            s_idx % steps
                        } else if s_idx < steps {
                            s_idx
                        } else {
                            break;
                        };
                        let beat = clip.start_beat + s_idx as f64 * step_beats;
                        let t_on = (beat * TICKS_PER_BEAT as f64).round() as u32;
                        let t_off = ((beat + step_beats * 0.5) * TICKS_PER_BEAT as f64).round() as u32;
                        for (voice, row) in rows.iter().enumerate() {
                            let vel = row[pat_step];
                            if vel > 0 {
                                let note = DRUM_GM_NOTES[voice];
                                events.push(Ev {
                                    tick: t_on,
                                    order: 1,
                                    status: 0x90 | ch,
                                    d1: note,
                                    d2: vel.clamp(1, 127),
                                });
                                events.push(Ev {
                                    tick: t_off.max(t_on + 10),
                                    order: 0,
                                    status: 0x80 | ch,
                                    d1: note,
                                    d2: 0,
                                });
                            }
                        }
                    }
                }
                ClipContent::AudioClip { .. } => {}
            }
        }

        events.sort_by_key(|e| (e.tick, e.order, e.d1));

        let mut body = Vec::new();
        // Track name meta event
        let name_bytes = track.name.as_bytes();
        body.extend_from_slice(&[0x00, 0xFF, 0x03]);
        push_vlq(&mut body, name_bytes.len() as u32);
        body.extend_from_slice(name_bytes);

        let mut last_tick = 0u32;
        for ev in events {
            let delta = ev.tick.saturating_sub(last_tick);
            last_tick = ev.tick;
            push_vlq(&mut body, delta);
            body.push(ev.status);
            body.push(ev.d1);
            body.push(ev.d2);
        }
        body.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
        track_chunks.push(wrap_track_chunk(&body));
    }

    let mut out = Vec::new();
    out.extend_from_slice(b"MThd");
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes()); // Format 1
    out.extend_from_slice(&(track_chunks.len() as u16).to_be_bytes());
    out.extend_from_slice(&TICKS_PER_BEAT.to_be_bytes());
    for chunk in track_chunks {
        out.extend_from_slice(&chunk);
    }
    out
}

pub fn export_song_midi(song: &Song, path: &Path) -> Result<(), String> {
    let bytes = encode_song_midi(song);
    fs::write(path, bytes).map_err(|e| format!("Could not save MIDI file: {e}"))
}

fn read_vlq(data: &[u8], pos: &mut usize) -> Result<u32, String> {
    let mut val = 0u32;
    for _ in 0..4 {
        if *pos >= data.len() {
            return Err("Unexpected end of MIDI file.".to_string());
        }
        let b = data[*pos];
        *pos += 1;
        val = (val << 7) | (b & 0x7F) as u32;
        if b & 0x80 == 0 {
            return Ok(val);
        }
    }
    Ok(val)
}

#[derive(Clone, Debug)]
pub struct ImportedMidi {
    pub bpm: Option<f32>,
    pub tracks: Vec<Track>,
}

pub fn decode_midi_bytes(data: &[u8]) -> Result<ImportedMidi, String> {
    if data.len() < 14 || &data[0..4] != b"MThd" {
        return Err("Not a valid MIDI file.".to_string());
    }
    let header_len = u32::from_be_bytes(data[4..8].try_into().unwrap()) as usize;
    let track_count = u16::from_be_bytes(data[10..12].try_into().unwrap()) as usize;
    let division = u16::from_be_bytes(data[12..14].try_into().unwrap());
    if division & 0x8000 != 0 || division == 0 {
        return Err("SMPTE timecode MIDI files are not supported.".to_string());
    }
    let tpq = division as f64;
    let mut pos = 8 + header_len;
    let mut bpm = None;
    let mut out_tracks = Vec::new();

    for ti in 0..track_count {
        if pos + 8 > data.len() {
            break;
        }
        if &data[pos..pos + 4] != b"MTrk" {
            return Err("Invalid MIDI track header.".to_string());
        }
        let len = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let start = pos + 8;
        let end = (start + len).min(data.len());
        let chunk = &data[start..end];
        pos = end;

        let mut cp = 0usize;
        let mut tick = 0u64;
        let mut running_status = 0u8;
        let mut track_name: Option<String> = None;
        let mut active: Vec<(u8, u64, u8)> = Vec::new();
        let mut notes: Vec<MidiNote> = Vec::new();
        let mut drum_hits: Vec<(usize, f64, u8)> = Vec::new();
        let mut saw_drum_ch = false;

        while cp < chunk.len() {
            let delta = read_vlq(chunk, &mut cp)? as u64;
            tick += delta;
            if cp >= chunk.len() {
                break;
            }
            let status_or_data = chunk[cp];
            let status = if status_or_data & 0x80 != 0 {
                cp += 1;
                if status_or_data < 0xF0 {
                    running_status = status_or_data;
                }
                status_or_data
            } else {
                running_status
            };

            if status == 0xFF {
                if cp >= chunk.len() {
                    break;
                }
                let meta_type = chunk[cp];
                cp += 1;
                let mlen = read_vlq(chunk, &mut cp)? as usize;
                let mend = (cp + mlen).min(chunk.len());
                let payload = &chunk[cp..mend];
                cp = mend;
                if meta_type == 0x51 && payload.len() == 3 && bpm.is_none() {
                    let us = ((payload[0] as u32) << 16)
                        | ((payload[1] as u32) << 8)
                        | (payload[2] as u32);
                    if us > 0 {
                        bpm = Some((60_000_000.0 / us as f32).clamp(40.0, 220.0));
                    }
                } else if meta_type == 0x03 && track_name.is_none() {
                    let s = String::from_utf8_lossy(payload).trim().to_string();
                    if !s.is_empty() {
                        track_name = Some(s);
                    }
                }
            } else if status == 0xF0 || status == 0xF7 {
                let slen = read_vlq(chunk, &mut cp)? as usize;
                cp = (cp + slen).min(chunk.len());
            } else {
                let kind = status & 0xF0;
                let ch = status & 0x0F;
                let d1 = if cp < chunk.len() {
                    let v = chunk[cp];
                    cp += 1;
                    v
                } else {
                    break;
                };
                let d2 = if kind != 0xC0 && kind != 0xD0 {
                    if cp < chunk.len() {
                        let v = chunk[cp];
                        cp += 1;
                        v
                    } else {
                        break;
                    }
                } else {
                    0
                };

                if kind == 0x90 && d2 > 0 {
                    if ch == 9 {
                        saw_drum_ch = true;
                        if let Some(voice) = gm_to_drum_voice(d1) {
                            drum_hits.push((voice, tick as f64 / tpq, d2));
                        }
                    } else {
                        active.push((d1, tick, d2));
                    }
                } else if (kind == 0x80 || (kind == 0x90 && d2 == 0))
                    && ch != 9
                    && let Some(idx) = active.iter().position(|(p, _, _)| *p == d1)
                {
                    let (pitch, start_tick, vel) = active.remove(idx);
                    let s_beat = start_tick as f64 / tpq;
                    let dur = ((tick.saturating_sub(start_tick)) as f64 / tpq).max(0.125);
                    notes.push(MidiNote::new(pitch, s_beat, dur, vel));
                }
            }
        }

        if saw_drum_ch && !drum_hits.is_empty() {
            let mut tr = Track::new(
                track_name.unwrap_or_else(|| format!("Drums {}", ti + 1)),
                TrackKind::Drums,
                out_tracks.len() % 8,
            );
            tr.drum_kit = DrumKit::AcousticKit;
            let max_beat = drum_hits.iter().map(|(_, b, _)| *b).fold(0.0, f64::max);
            let bars = ((max_beat / 4.0).floor() as usize + 1).max(1);
            for bar in 0..bars.min(16) {
                let mut rows = [[0u8; MAX_DRUM_STEPS]; DRUM_ROWS];
                let mut any = false;
                for &(voice, beat, vel) in &drum_hits {
                    let rel = beat - bar as f64 * 4.0;
                    if (0.0..4.0).contains(&rel) {
                        let step = ((rel * 4.0).round() as usize).min(15);
                        rows[voice][step] = vel.clamp(1, 127);
                        any = true;
                    }
                }
                if any {
                    let mut clip = Clip::new_drum_clip(format!("Beat {}", bar + 1), bar as f64 * 4.0, 4.0);
                    clip.loop_content = false;
                    clip.content = ClipContent::DrumPattern {
                        steps_per_bar: 16,
                        rows: Box::new(rows),
                    };
                    tr.clips.push(clip);
                }
            }
            if !tr.clips.is_empty() {
                out_tracks.push(tr);
            }
        } else if !notes.is_empty() {
            let max_end = notes
                .iter()
                .map(|n| n.start_beat + n.duration_beats)
                .fold(4.0, f64::max);
            let len_beats = (max_end / 4.0).ceil().max(1.0) * 4.0;
            let mut tr = Track::new(
                track_name.unwrap_or_else(|| format!("MIDI {}", ti + 1)),
                TrackKind::Instrument,
                out_tracks.len() % 8,
            );
            let mut clip = Clip::new_midi_clip(tr.name.clone(), 0.0, len_beats);
            clip.loop_content = false;
            clip.content = ClipContent::MidiNotes {
                pattern_beats: len_beats,
                notes,
            };
            tr.clips.push(clip);
            out_tracks.push(tr);
        }
    }

    if out_tracks.is_empty() {
        return Err("No playable notes found in MIDI file.".to_string());
    }
    Ok(ImportedMidi {
        bpm,
        tracks: out_tracks,
    })
}

pub fn import_midi_file(path: &Path) -> Result<ImportedMidi, String> {
    let bytes = fs::read(path).map_err(|e| format!("Could not read MIDI file: {e}"))?;
    decode_midi_bytes(&bytes)
}
