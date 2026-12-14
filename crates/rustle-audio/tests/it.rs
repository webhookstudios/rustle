use std::sync::Arc;

use rustle_audio::drums::DrumEngine;
use rustle_audio::export::{
    ExportLoudness, ExportRange, apply_export_loudness, export_audio, export_stems, render_offline,
};
use rustle_audio::fx::MasterBusDsp;
use rustle_audio::midi_in::{MidiEvent, parse_midi_message};
use rustle_audio::stretch::{StretchParams, sample_audio_stretched};
use rustle_audio::synth::PolySynth;
use rustle_audio::{ExportFormat, SongRenderer};
use rustle_core::io_wav::WavBitDepth;
use rustle_core::model::{
    AudioAsset, AutomationLane, AutomationParam, Clip, ClipContent, DRUM_ROWS, DrumKit,
    InstrumentPreset, MidiNote, Sf2Preset, Sf2PresetZone, Sf2Zone, Song, SoundFontBank, Track,
    TrackFx, TrackKind,
};
use rustle_core::templates::{self, TemplateId};

#[test]
fn offline_render_produces_bounded_nonzero_stereo() {
    let song = templates::build(TemplateId::MorningLoop);
    let pcm = render_offline(&song, ExportRange::LoopRegion, 44_100);
    assert!(pcm.len() > 44_100 * 2);
    let peak = pcm.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    assert!(peak > 0.05 && peak <= 1.0, "unexpected peak: {peak}");
    assert!(pcm.iter().all(|s| s.is_finite()));
}

#[test]
fn all_instruments_and_drum_kits_sound() {
    let fx = TrackFx::default();
    for preset in InstrumentPreset::ALL {
        let mut synth = PolySynth::new(44_100);
        synth.note_on(60, 108, preset);
        let mut energy = 0.0f32;
        for _ in 0..2000 {
            let [l, r] = synth.process_sample(&fx);
            energy += l.abs() + r.abs();
        }
        assert!(energy > 1.0, "silent preset {preset:?}");
    }

    for kit in DrumKit::ALL {
        for v in 0..DRUM_ROWS {
            let mut drums = DrumEngine::new(44_100);
            drums.trigger(v, 110, kit);
            let mut energy = 0.0f32;
            for _ in 0..1000 {
                let [l, r] = drums.process_sample();
                energy += l.abs() + r.abs();
            }
            assert!(energy > 0.1, "silent drum voice {v} in {kit:?}");
        }
    }
}

#[test]
fn mute_silences_output_and_wav_export_succeeds() {
    let mut song = templates::build(TemplateId::LoFiBeat);
    for t in &mut song.tracks {
        t.mute = true;
    }
    let mut renderer = SongRenderer::new(44_100, song.clone());
    renderer.set_playing(true);
    let mut buf = vec![0.0f32; 4096];
    renderer.render_block(&mut buf);
    assert!(buf.iter().all(|s| s.abs() < 1e-6));

    // Unmute and verify WAV export writes a valid RIFF file.
    for t in &mut song.tracks {
        t.mute = false;
    }
    let out = std::env::temp_dir().join(format!("rustle-export-test-{}.wav", std::process::id()));
    export_audio(&song, &out, ExportFormat::Wav16, ExportRange::LoopRegion).expect("export wav");
    let data = std::fs::read(&out).expect("read wav");
    let _ = std::fs::remove_file(&out);
    assert_eq!(&data[0..4], b"RIFF");
    assert!(data.len() > 44_100);
}

#[test]
fn automation_reverse_effects_and_sf2_render() {
    // 1. Track effects (Chorus, Compressor, Tape Lo-Fi) + Sf2Zone playback
    let fx = TrackFx {
        chorus: 0.7,
        compressor: 0.65,
        tape_lofi: 0.6,
        ..Default::default()
    };

    let zone = Arc::new(Sf2Zone {
        name: "TestSine".into(),
        sample_rate: 44_100,
        root_key: 60,
        loop_start: 16,
        loop_end: 160,
        looped: true,
        samples: (0..256)
            .map(|i| ((i as f32) * std::f32::consts::TAU / 64.0).sin() * 0.8)
            .collect(),
    });
    let mut synth = PolySynth::new(44_100);
    synth.note_on_sf2(64, 112, zone);
    let mut energy = 0.0f32;
    for _ in 0..2048 {
        let [l, r] = synth.process_sample(&fx);
        assert!(l.is_finite() && r.is_finite());
        energy += l.abs() + r.abs();
    }
    assert!(energy > 1.0, "expected audible sf2 + fx energy, got {energy}");

    // 2. Reversed audio clip & volume automation modulation
    let mut song = Song {
        bpm: 120.0,
        loop_end_beat: 2.0,
        ..Default::default()
    };

    // Asymmetric ramp audio: silent first half, loud second half.
    let mut pcm = Vec::with_capacity(44_100 * 2);
    for i in 0..44_100 {
        let v = if i < 22_050 { 0.0 } else { 0.6 };
        pcm.push(v);
        pcm.push(v);
    }
    let asset = AudioAsset::from_stereo("Ramp", 44_100, pcm);
    let aid = asset.id;
    song.audio_pool.insert(aid, asset);

    let mut tr = Track::new("Audio", TrackKind::Audio, 0);
    tr.clips.push(Clip {
        id: rustle_core::model::next_id(),
        name: "Reversed Ramp".into(),
        start_beat: 0.0,
        length_beats: 2.0,
        loop_content: false,
        content: ClipContent::AudioClip {
            asset_id: aid,
            trim_start_secs: 0.0,
            gain: 1.0,
            fade_in_secs: 0.0,
            fade_out_secs: 0.0,
            reversed: true,
            playback_rate: 1.0,
            pitch_semitones: 0.0,
            preserve_pitch: true,
        },
    });
    let mut vol_lane = AutomationLane::new(AutomationParam::Volume);
    vol_lane.upsert_point(0.0, 0.0);
    vol_lane.upsert_point(1.0, 1.0);
    tr.automation.push(vol_lane);
    song.tracks.push(tr);

    let mut renderer = SongRenderer::new(44_100, song);
    renderer.set_playing(true);
    let mut block = vec![0.0f32; 1024];
    renderer.render_block(&mut block);
    // Because volume is automated to ~0 at beat 0, initial samples stay very quiet.
    let early_peak = block[..64].iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    assert!(early_peak < 0.05, "expected volume automation near zero, got {early_peak}");
    // Advance ~0.6s into the reversed loud half.
    for _ in 0..24 {
        renderer.render_block(&mut block);
    }
    let late_peak = block.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    assert!(late_peak > 0.1, "expected reversed audio energy, got {late_peak}");
}

#[test]
fn custom_drum_sample_playback_rate_and_midi_parser() {
    // 1. MIDI parser covers NoteOn, NoteOn vel=0 -> NoteOff, NoteOff, and non-note bytes
    assert_eq!(
        parse_midi_message(&[0x92, 60, 100]),
        Some(MidiEvent::NoteOn {
            pitch: 60,
            velocity: 100
        })
    );
    assert_eq!(
        parse_midi_message(&[0x92, 60, 0]),
        Some(MidiEvent::NoteOff { pitch: 60 })
    );
    assert_eq!(
        parse_midi_message(&[0x80, 64, 40]),
        Some(MidiEvent::NoteOff { pitch: 64 })
    );
    assert_eq!(parse_midi_message(&[0xB0, 1, 64]), None);

    // 2. Custom drum pad sample plays cleanly in DrumEngine
    let pcm: Vec<f32> = (0..4410 * 2).map(|i| ((i as f32) * 0.08).sin() * 0.7).collect();
    let sample = Arc::new(AudioAsset::from_stereo("Snap", 44_100, pcm));
    let mut drums = DrumEngine::new(44_100);
    drums.trigger_sample(2, 120, DrumKit::Warm808, Some(sample));
    let mut energy = 0.0f32;
    for _ in 0..1000 {
        let [l, r] = drums.process_sample();
        energy += l.abs() + r.abs();
    }
    assert!(energy > 5.0, "expected custom drum sample energy, got {energy}");

    // 3. Playback rate 2.0x scans into second half of an asset twice as fast
    let mut ramp = Vec::with_capacity(44_100 * 2);
    for i in 0..44_100 {
        let v = if i < 22_050 { 0.0 } else { 0.7 };
        ramp.push(v);
        ramp.push(v);
    }
    let asset = AudioAsset::from_stereo("Fast", 44_100, ramp);
    let aid = asset.id;
    let mut song = Song {
        bpm: 120.0,
        loop_end_beat: 2.0,
        ..Default::default()
    };
    song.audio_pool.insert(aid, asset);
    let mut tr = Track::new("Audio", TrackKind::Audio, 0);
    tr.clips.push(Clip {
        id: rustle_core::model::next_id(),
        name: "Sped Up".into(),
        start_beat: 0.0,
        length_beats: 2.0,
        loop_content: false,
        content: ClipContent::AudioClip {
            asset_id: aid,
            trim_start_secs: 0.0,
            gain: 1.0,
            fade_in_secs: 0.0,
            fade_out_secs: 0.0,
            reversed: false,
            playback_rate: 2.0,
            pitch_semitones: 0.0,
            preserve_pitch: true,
        },
    });
    song.tracks.push(tr);

    let mut renderer = SongRenderer::new(44_100, song);
    renderer.set_playing(true);
    // Render ~0.31s (2.0x speed reaches ~0.62s into asset -> past 0.5s silent half).
    let mut block = vec![0.0f32; 1024];
    for _ in 0..27 {
        renderer.render_block(&mut block);
    }
    let peak = block.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    assert!(peak > 0.15, "expected 2x speed audio to reach loud half by 0.3s, got {peak}");
}

#[test]
fn stretch_master_bus_stems_loudness_and_sf2_presets() {
    // 1. Pitch shift +7 st with preserve_pitch at 0.75x speed
    let tone: Vec<f32> = (0..44_100)
        .flat_map(|i| {
            let v = ((i as f32) * 0.05).sin() * 0.6;
            [v, v]
        })
        .collect();
    let asset = AudioAsset::from_stereo("Tone", 44_100, tone);
    let mut energy = 0.0f32;
    for i in 0..2000 {
        let (l, r) = sample_audio_stretched(
            &asset,
            i as f64 / 44_100.0,
            StretchParams {
                trim_start_secs: 0.0,
                playback_rate: 0.75,
                pitch_semitones: 7.0,
                preserve_pitch: true,
                reversed: false,
            },
        );
        assert!(l.is_finite() && r.is_finite());
        energy += l.abs() + r.abs();
    }
    assert!(energy > 10.0, "expected stretched stereo energy, got {energy}");

    // 2. MasterBusDsp glue + limiter bounds hot signal cleanly
    let mut mbus = MasterBusDsp::new(44_100);
    for _ in 0..500 {
        let (l, r) = mbus.process(2.5, -2.5, true, true);
        assert!(l.abs() <= 1.0 && r.abs() <= 1.0);
    }

    // 3. Export loudness modes
    let mut norm_buf = vec![0.25f32, -0.25, 0.125, -0.125];
    apply_export_loudness(&mut norm_buf, ExportLoudness::PeakNormalize);
    let norm_peak = norm_buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    assert!((norm_peak - 0.89125).abs() < 0.01, "expected ~0.891 peak, got {norm_peak}");

    let mut lufs_buf = vec![0.05f32; 512];
    apply_export_loudness(&mut lufs_buf, ExportLoudness::LoudMinus14Lufs);
    assert!(lufs_buf.iter().all(|s| s.abs() <= 0.96 && *s > 0.1));

    // 4. Export stems writes one aligned WAV per audible track
    let song = templates::build(TemplateId::MorningLoop);
    let expected_tracks = song.tracks.len();
    let stems_dir = std::env::temp_dir().join(format!("rustle-stems-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&stems_dir);
    let paths = export_stems(
        &song,
        &stems_dir,
        WavBitDepth::Bits16,
        ExportRange::LoopRegion,
        ExportLoudness::PeakNormalize,
    )
    .expect("export stems");
    assert_eq!(paths.len(), expected_tracks);
    for p in &paths {
        assert!(p.exists());
    }
    let _ = std::fs::remove_dir_all(&stems_dir);

    // 5. SongRenderer plays SF2 preset regions with key/velocity filtering
    let zone = Sf2Zone {
        name: "PadSample".into(),
        sample_rate: 44_100,
        root_key: 60,
        loop_start: 16,
        loop_end: 200,
        looped: true,
        samples: (0..256)
            .map(|i| ((i as f32) * std::f32::consts::TAU / 32.0).sin() * 0.75)
            .collect(),
    };
    let bank = SoundFontBank {
        id: 999,
        name: "PresetBank".into(),
        path: None,
        zones: vec![zone],
        presets: vec![Sf2Preset {
            name: "Warm Keys".into(),
            bank: 0,
            program: 0,
            regions: vec![Sf2PresetZone {
                zone_index: 0,
                key_low: 48,
                key_high: 72,
                vel_low: 1,
                vel_high: 127,
                root_key_override: Some(60),
                tune_cents: 0,
                looped_override: Some(true),
            }],
        }],
    };
    let mut sf_song = Song {
        bpm: 120.0,
        loop_end_beat: 2.0,
        ..Default::default()
    };
    sf_song.soundfonts.insert(999, bank);
    let mut tr = Track::new("SF2 Keys", TrackKind::Instrument, 0);
    tr.soundfont_id = Some(999);
    tr.soundfont_preset = Some(0);
    let mut clip = Clip::new_midi_clip("Notes", 0.0, 2.0);
    clip.content = ClipContent::MidiNotes {
        pattern_beats: 2.0,
        notes: vec![MidiNote::new(60, 0.0, 1.0, 100)],
    };
    tr.clips.push(clip);
    sf_song.tracks.push(tr);

    let mut renderer = SongRenderer::new(44_100, sf_song);
    renderer.set_playing(true);
    let mut pcm = vec![0.0f32; 4096];
    renderer.render_block(&mut pcm);
    let sf_energy: f32 = pcm.iter().map(|s| s.abs()).sum();
    assert!(sf_energy > 2.0, "expected sf2 preset render energy, got {sf_energy}");
}

#[test]
fn preview_note_decays_and_does_not_stick() {
    let mut song = Song::default();
    let tr = Track::new("Lead", TrackKind::Instrument, 0);
    let tid = tr.id;
    song.tracks.push(tr);

    let mut renderer = SongRenderer::new(44_100, song);
    renderer.preview_note(Some(tid), 69, 100, 0.25);

    let mut initial = vec![0.0f32; 2048];
    renderer.render_block(&mut initial);
    let initial_peak = initial.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    assert!(initial_peak > 0.05, "expected audible preview note, got {initial_peak}");

    // Advance past 0.25s preview + release tail (~1.8s total)
    let mut tail = vec![0.0f32; 2048];
    for _ in 0..80 {
        renderer.render_block(&mut tail);
    }
    let tail_peak = tail.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    assert!(tail_peak < 0.01, "expected preview note to release cleanly, got {tail_peak}");
}

#[test]
fn loop_audition_renders_drums_and_instrument_and_stops() {
    let mut renderer = SongRenderer::new(44_100, Song::default());

    for id in ["drums-warm-boom", "melody-lead-hook"] {
        let item = rustle_core::loops::find_by_id(id).expect("loop exists");
        renderer.start_loop_audition(&item, 120.0, 0, 4.0);
        assert!(renderer.is_auditioning(), "expected audition active for {id}");
        let mut buf = vec![0.0f32; 4096];
        renderer.render_block(&mut buf);
        let peak = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak > 0.02, "expected audible audition for {id}, got {peak}");
        renderer.stop_loop_audition();
        assert!(!renderer.is_auditioning());
    }

    let item = rustle_core::loops::find_by_id("drums-trap-roll").expect("trap loop exists");
    renderer.start_loop_audition(&item, 140.0, 0, 4.0);
    assert!(renderer.is_auditioning());
    renderer.stop();
    assert!(!renderer.is_auditioning());
}
