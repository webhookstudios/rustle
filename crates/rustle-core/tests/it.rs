use rustle_core::history::History;
use rustle_core::io_midi::{decode_midi_bytes, encode_song_midi};
use rustle_core::io_sf2::parse_sf2_bytes;
use rustle_core::io_wav::{WavBitDepth, decode_wav_bytes, encode_wav_bytes};
use rustle_core::loops;
use rustle_core::model::{
    AudioAsset, AutomationLane, AutomationParam, Clip, ClipContent, MidiNote, ScaleKind, Song,
    Track, TrackKind,
};
use rustle_core::project::{load_project, save_project};
use rustle_core::templates::{self, TemplateId};

#[test]
fn project_roundtrip_with_audio_asset() {
    let mut song = templates::build(TemplateId::MorningLoop);
    let pcm: Vec<f32> = (0..4410 * 2).map(|i| ((i as f32) * 0.03).sin() * 0.5).collect();
    let asset = AudioAsset::from_stereo("Test Tone", 44_100, pcm);
    let aid = asset.id;
    song.audio_pool.insert(aid, asset);
    let mut at = Track::new("Vocals", TrackKind::Audio, 3);
    at.clips.push(Clip {
        id: rustle_core::model::next_id(),
        name: "Take 1".into(),
        start_beat: 0.0,
        length_beats: 4.0,
        loop_content: false,
        content: ClipContent::AudioClip {
            asset_id: aid,
            trim_start_secs: 0.0,
            gain: 1.0,
            fade_in_secs: 0.01,
            fade_out_secs: 0.02,
            reversed: false,
            playback_rate: 1.0,
            pitch_semitones: 0.0,
            preserve_pitch: true,
            pitch_correction: 0.0,
        },
    });
    song.tracks.push(at);

    let path = std::env::temp_dir().join(format!("rustle-test-{}.rustle", std::process::id()));
    save_project(&song, &path).expect("save project");
    let loaded = load_project(&path).expect("load project");
    let _ = std::fs::remove_file(&path);

    assert_eq!(loaded.title, song.title);
    assert_eq!(loaded.tracks.len(), song.tracks.len());
    assert_eq!(loaded.audio_pool.get(&aid).unwrap().frames(), 4410);
}

#[test]
fn wav_16_and_24_bit_roundtrip() {
    let samples: Vec<f32> = (0..1024)
        .flat_map(|i| {
            let v = (i as f32 * 0.07).sin() * 0.6;
            [v, -v * 0.8]
        })
        .collect();

    for depth in [WavBitDepth::Bits16, WavBitDepth::Bits24] {
        let bytes = encode_wav_bytes(&samples, 48_000, depth);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        let back = decode_wav_bytes(&bytes, "test").expect("decode wav");
        assert_eq!(back.sample_rate, 48_000);
        assert_eq!(back.frames(), 1024);
        let max_err = samples
            .iter()
            .zip(back.samples.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_err < 0.001, "max_err too high: {max_err}");
    }
}

#[test]
fn midi_export_and_import_roundtrip() {
    let song = templates::build(TemplateId::SynthGroove);
    let mid = encode_song_midi(&song);
    assert_eq!(&mid[0..4], b"MThd");
    let imported = decode_midi_bytes(&mid).expect("decode midi");
    assert!((imported.bpm.unwrap() - song.bpm).abs() < 1.0);
    assert!(imported.tracks.iter().any(|t| t.kind == TrackKind::Drums));
    assert!(imported.tracks.iter().any(|t| t.kind == TrackKind::Instrument));
}

#[test]
fn undo_redo_history_and_clip_ops() {
    let mut song = Song::default();
    let mut tr = Track::new("Keys", TrackKind::Instrument, 0);
    let mut clip = Clip::new_midi_clip("Pattern", 0.0, 8.0);
    clip.content = ClipContent::MidiNotes {
        pattern_beats: 8.0,
        notes: vec![
            MidiNote::new(60, 0.13, 0.9, 100),
            MidiNote::new(64, 4.11, 0.8, 100),
        ],
    };
    let cid = clip.id;
    tr.clips.push(clip);
    let tid = tr.id;
    song.tracks.push(tr);

    let mut hist = History::new();
    hist.push("Quantize", song.clone());
    song.find_track_mut(tid).unwrap().find_clip_mut(cid).unwrap().quantize(0.5);
    if let ClipContent::MidiNotes { notes, .. } = &song.tracks[0].clips[0].content {
        assert!((notes[0].start_beat - 0.0).abs() < 1e-6);
        assert!((notes[1].start_beat - 4.0).abs() < 1e-6);
    }

    let dup_id = song.tracks[0].duplicate_clip(cid).unwrap();
    assert_eq!(song.tracks[0].clips.len(), 2);
    assert_eq!(song.tracks[0].find_clip(dup_id).unwrap().start_beat, 8.0);

    let split_id = song.split_clip_at(tid, cid, 4.0).unwrap();
    assert_eq!(song.tracks[0].clips.len(), 3);
    assert_eq!(song.tracks[0].find_clip(split_id).unwrap().start_beat, 4.0);

    song = hist.undo(song).unwrap();
    assert_eq!(song.tracks[0].clips.len(), 1);
    song = hist.redo(song).unwrap();
    assert_eq!(song.tracks[0].clips.len(), 3);
}

#[test]
fn loop_library_transposes_across_keys() {
    let all = loops::library();
    assert_eq!(all.len(), 110, "expected 110 loops, got {}", all.len());
    assert_eq!(
        all.iter().filter(|l| l.category == loops::LoopCategory::Drums).count(),
        30
    );
    assert_eq!(
        all.iter().filter(|l| l.category == loops::LoopCategory::Bass).count(),
        22
    );
    assert_eq!(
        all.iter().filter(|l| l.category == loops::LoopCategory::Keys).count(),
        20
    );
    assert_eq!(
        all.iter().filter(|l| l.category == loops::LoopCategory::Melody).count(),
        20
    );
    assert_eq!(
        all.iter().filter(|l| l.category == loops::LoopCategory::Pads).count(),
        18
    );
    let mut ids = std::collections::HashSet::new();
    for item in &all {
        assert!(ids.insert(item.id), "duplicate loop id: {}", item.id);
        let clip = item.to_clip(0.0, 0, 4.0);
        assert!(clip.length_beats >= 4.0);
    }
    let item = loops::find_by_id("melody-lead-hook").expect("loop exists");
    let c_clip = item.to_clip(0.0, 0, 4.0);
    let d_clip = item.to_clip(0.0, 2, 4.0);
    let (ClipContent::MidiNotes { notes: cn, .. }, ClipContent::MidiNotes { notes: dn, .. }) =
        (&c_clip.content, &d_clip.content)
    else {
        panic!("expected midi notes");
    };
    assert_eq!(dn[0].pitch, cn[0].pitch + 2);
}

#[test]
fn automation_lane_interpolates_and_normalizes_assets() {
    let mut lane = AutomationLane::new(AutomationParam::Volume);
    assert_eq!(lane.sample_at(2.0), None);
    lane.upsert_point(0.0, 0.2);
    lane.upsert_point(4.0, 0.8);
    assert!((lane.sample_at(2.0).unwrap() - 0.5).abs() < 1e-4);
    assert!((lane.sample_at(0.0).unwrap() - 0.2).abs() < 1e-4);
    assert!((lane.sample_at(8.0).unwrap() - 0.8).abs() < 1e-4);

    let quiet: Vec<f32> = (0..400).map(|i| ((i as f32) * 0.1).sin() * 0.15).collect();
    let mut asset = AudioAsset::from_stereo("Quiet", 44_100, quiet);
    asset.normalize();
    let peak = asset.samples.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    assert!((peak - 0.95).abs() < 0.02, "expected ~0.95 peak, got {peak}");

    let triad = ScaleKind::Major.chord_pitches(0, 60, false);
    assert_eq!(triad, vec![60, 64, 67]);
    let seventh = ScaleKind::Major.chord_pitches(0, 60, true);
    assert_eq!(seventh, vec![60, 64, 67, 71]);
}

#[test]
fn sf2_parser_reads_synthetic_bank() {
    // Build a minimal RIFF 'sfbk' with one 'smpl' (256 i16 frames) and one 'shdr' entry + 'EOS'.
    let mut smpl = Vec::new();
    for i in 0..256i16 {
        let v = (((i as f32) * 0.2).sin() * 16000.0) as i16;
        smpl.extend_from_slice(&v.to_le_bytes());
    }

    let mut shdr = Vec::new();
    let mut entry = [0u8; 46];
    entry[..5].copy_from_slice(b"Flute");
    entry[20..24].copy_from_slice(&0u32.to_le_bytes()); // start
    entry[24..28].copy_from_slice(&256u32.to_le_bytes()); // end
    entry[28..32].copy_from_slice(&32u32.to_le_bytes()); // loop start
    entry[32..36].copy_from_slice(&200u32.to_le_bytes()); // loop end
    entry[36..40].copy_from_slice(&44_100u32.to_le_bytes()); // rate
    entry[40] = 60; // root key
    entry[44..46].copy_from_slice(&1u16.to_le_bytes()); // monoSample
    shdr.extend_from_slice(&entry);

    let mut eos = [0u8; 46];
    eos[..3].copy_from_slice(b"EOS");
    shdr.extend_from_slice(&eos);

    let mut body = Vec::new();
    body.extend_from_slice(b"sfbk");
    body.extend_from_slice(b"smpl");
    body.extend_from_slice(&(smpl.len() as u32).to_le_bytes());
    body.extend_from_slice(&smpl);
    body.extend_from_slice(b"shdr");
    body.extend_from_slice(&(shdr.len() as u32).to_le_bytes());
    body.extend_from_slice(&shdr);

    let mut riff = Vec::new();
    riff.extend_from_slice(b"RIFF");
    riff.extend_from_slice(&(body.len() as u32).to_le_bytes());
    riff.extend_from_slice(&body);

    let bank = parse_sf2_bytes(&riff, "TestBank").expect("parse sf2");
    assert_eq!(bank.name, "TestBank");
    assert_eq!(bank.zones.len(), 1);
    assert_eq!(bank.zones[0].name, "Flute");
    assert_eq!(bank.zones[0].root_key, 60);
    assert!(bank.zones[0].looped);
    assert_eq!(bank.zones[0].samples.len(), 256);
}

#[test]
fn markers_fit_rate_and_custom_drum_samples_roundtrip() {
    let mut song = Song {
        bpm: 120.0,
        ..Default::default()
    };
    song.add_marker("Chorus", 16.0, 2);
    song.add_marker("Intro", 0.0, 0);
    song.add_marker("Bridge", 32.0, 4);

    assert_eq!(song.markers[0].name, "Intro");
    assert_eq!(song.markers[1].name, "Chorus");
    assert_eq!(song.section_span(18.0), (16.0, 32.0));

    // 4 seconds at 120 BPM (0.5s/beat) across 4 beats (2 seconds) -> 2.0x rate
    let pcm = vec![0.4f32; 44_100 * 4 * 2];
    let asset = AudioAsset::from_stereo("FourSec", 44_100, pcm);
    let aid = asset.id;
    let rate = asset.fit_rate_to_beats(4.0, song.seconds_per_beat());
    assert!((rate - 2.0).abs() < 0.02, "expected 2.0x rate, got {rate}");
    song.audio_pool.insert(aid, asset);

    let mut drums = Track::new("Kit", TrackKind::Drums, 0);
    drums.custom_drum_samples.insert(0, aid);
    song.tracks.push(drums);

    let path = std::env::temp_dir().join(format!("rustle-v12-test-{}.rustle", std::process::id()));
    save_project(&song, &path).expect("save v1.2 project");
    let loaded = load_project(&path).expect("load v1.2 project");
    let _ = std::fs::remove_file(&path);

    assert_eq!(loaded.markers.len(), 3);
    assert_eq!(loaded.markers[1].name, "Chorus");
    assert_eq!(loaded.tracks[0].custom_drum_samples.get(&0), Some(&aid));
}

#[test]
fn sf2_presets_slice_into_pads_and_master_bus_roundtrip() {
    // 1. Synthetic SF2 with phdr/pbag/pgen/inst/ibag/igen + smpl/shdr
    let mut smpl = Vec::new();
    for i in 0..256i16 {
        let v = (((i as f32) * 0.15).sin() * 14000.0) as i16;
        smpl.extend_from_slice(&v.to_le_bytes());
    }

    let mut shdr = Vec::new();
    let mut s0 = [0u8; 46];
    s0[..7].copy_from_slice(b"WarmPad");
    s0[24..28].copy_from_slice(&256u32.to_le_bytes());
    s0[36..40].copy_from_slice(&44_100u32.to_le_bytes());
    s0[40] = 60;
    s0[44..46].copy_from_slice(&1u16.to_le_bytes());
    shdr.extend_from_slice(&s0);
    let mut eos = [0u8; 46];
    eos[..3].copy_from_slice(b"EOS");
    shdr.extend_from_slice(&eos);

    // inst: "WarmPadInst" bag 0, "EOI" bag 1
    let mut inst = Vec::new();
    let mut i0 = [0u8; 22];
    i0[..11].copy_from_slice(b"WarmPadInst");
    i0[20..22].copy_from_slice(&0u16.to_le_bytes());
    inst.extend_from_slice(&i0);
    let mut eoi = [0u8; 22];
    eoi[..3].copy_from_slice(b"EOI");
    eoi[20..22].copy_from_slice(&1u16.to_le_bytes());
    inst.extend_from_slice(&eoi);

    // ibag: bag 0 -> gen 0, sentinel -> gen 3
    let mut ibag = Vec::new();
    ibag.extend_from_slice(&0u16.to_le_bytes());
    ibag.extend_from_slice(&0u16.to_le_bytes());
    ibag.extend_from_slice(&3u16.to_le_bytes());
    ibag.extend_from_slice(&0u16.to_le_bytes());

    // igen: keyRange(48..=72), coarseTune(+2), sampleID(0)
    let mut igen = Vec::new();
    igen.extend_from_slice(&43u16.to_le_bytes());
    igen.push(48);
    igen.push(72);
    igen.extend_from_slice(&51u16.to_le_bytes());
    igen.extend_from_slice(&2i16.to_le_bytes());
    igen.extend_from_slice(&53u16.to_le_bytes());
    igen.extend_from_slice(&0u16.to_le_bytes());

    // phdr: "Grand Warm" (bank 0, prog 5), bag 0; "EOP" bag 1
    let mut phdr = Vec::new();
    let mut p0 = [0u8; 38];
    p0[..10].copy_from_slice(b"Grand Warm");
    p0[20..22].copy_from_slice(&5u16.to_le_bytes()); // program
    p0[22..24].copy_from_slice(&0u16.to_le_bytes()); // bank
    p0[24..26].copy_from_slice(&0u16.to_le_bytes());
    phdr.extend_from_slice(&p0);
    let mut eop = [0u8; 38];
    eop[..3].copy_from_slice(b"EOP");
    eop[24..26].copy_from_slice(&1u16.to_le_bytes());
    phdr.extend_from_slice(&eop);

    // pbag: bag 0 -> gen 0, sentinel -> gen 2
    let mut pbag = Vec::new();
    pbag.extend_from_slice(&0u16.to_le_bytes());
    pbag.extend_from_slice(&0u16.to_le_bytes());
    pbag.extend_from_slice(&2u16.to_le_bytes());
    pbag.extend_from_slice(&0u16.to_le_bytes());

    // pgen: velRange(40..=120), instrument(0)
    let mut pgen = Vec::new();
    pgen.extend_from_slice(&44u16.to_le_bytes());
    pgen.push(40);
    pgen.push(120);
    pgen.extend_from_slice(&41u16.to_le_bytes());
    pgen.extend_from_slice(&0u16.to_le_bytes());

    let push_chunk = |dst: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]| {
        dst.extend_from_slice(tag);
        dst.extend_from_slice(&(data.len() as u32).to_le_bytes());
        dst.extend_from_slice(data);
        if data.len() % 2 == 1 {
            dst.push(0);
        }
    };
    let mut body = Vec::new();
    body.extend_from_slice(b"sfbk");
    push_chunk(&mut body, b"smpl", &smpl);
    push_chunk(&mut body, b"phdr", &phdr);
    push_chunk(&mut body, b"pbag", &pbag);
    push_chunk(&mut body, b"pgen", &pgen);
    push_chunk(&mut body, b"inst", &inst);
    push_chunk(&mut body, b"ibag", &ibag);
    push_chunk(&mut body, b"igen", &igen);
    push_chunk(&mut body, b"shdr", &shdr);

    let mut riff = Vec::new();
    riff.extend_from_slice(b"RIFF");
    riff.extend_from_slice(&(body.len() as u32).to_le_bytes());
    riff.extend_from_slice(&body);

    let bank = parse_sf2_bytes(&riff, "MultiBank").expect("parse preset sf2");
    assert_eq!(bank.presets.len(), 1);
    assert_eq!(bank.presets[0].name, "Grand Warm");
    assert_eq!(bank.presets[0].program, 5);
    assert_eq!(bank.presets[0].regions.len(), 1);
    let r = &bank.presets[0].regions[0];
    assert_eq!((r.key_low, r.key_high), (48, 72));
    assert_eq!((r.vel_low, r.vel_high), (40, 120));
    assert_eq!(r.tune_cents, 200);

    // 2. Slice to pads builds 8 non-empty stereo pads with smooth edge ramps
    let mut loop_pcm = Vec::with_capacity(44_100 * 2 * 2);
    for i in 0..44_100 * 2 {
        let hit = if i % 11_025 < 1000 { 0.8 } else { 0.05 };
        let v = ((i as f32) * 0.1).sin() * hit;
        loop_pcm.push(v);
        loop_pcm.push(v);
    }
    let asset = AudioAsset::from_stereo("Break", 44_100, loop_pcm);
    let pads = asset.slice_into_pads(8);
    assert_eq!(pads.len(), 8);
    assert!(pads.iter().all(|p| p.frames() > 100 && p.samples.iter().all(|s| s.is_finite())));

    // 3. master_glue & master_limiter roundtrip
    let song = Song {
        master_glue: true,
        master_limiter: false,
        ..Default::default()
    };
    let path = std::env::temp_dir().join(format!("rustle-v13-test-{}.rustle", std::process::id()));
    save_project(&song, &path).expect("save v1.3 project");
    let loaded = load_project(&path).expect("load v1.3 project");
    let _ = std::fs::remove_file(&path);
    assert!(loaded.master_glue);
    assert!(!loaded.master_limiter);
}

#[test]
fn virtual_drummer_sections_and_v14_project_roundtrip() {
    use rustle_core::drummer::{DrummerConfig, DrummerStyle, generate_drummer_clips};
    use rustle_core::model::AmpModel;

    // 1. Virtual Drummer generates section-aware clips & fills
    let mut song = Song {
        bpm: 112.0,
        master_fade_out_beats: 8.0,
        ..Default::default()
    };
    let m_intro = song.add_marker("Intro", 0.0, 0);
    let m_chorus = song.add_marker("Chorus", 8.0, 1);

    let mut ch_clip = Clip::new_midi_clip("Chorus Chords", 8.0, 8.0);
    ch_clip.content = ClipContent::MidiNotes {
        pattern_beats: 4.0,
        notes: vec![MidiNote::new(60, 0.0, 1.0, 100)],
    };
    let mut keys = Track::new("Keys", TrackKind::Instrument, 0);
    keys.clips.push(ch_clip);
    song.tracks.push(keys);

    let cfg = DrummerConfig {
        enabled: true,
        style: DrummerStyle::Rock,
        loudness: 0.8,
        complexity: 0.65,
        fills: 0.6,
        follow_sections: true,
        seed: 3,
    };
    let d_clips = generate_drummer_clips(&song, &cfg);
    assert!(d_clips.len() >= 3, "expected groove + fills across Intro & Chorus");
    assert!(d_clips.iter().any(|c| c.name.contains("Fill")));

    // 2. Duplicate, move, and delete sections cleanly move clips & markers together
    let dup_id = song.duplicate_section(m_chorus).expect("duplicate Chorus");
    assert_eq!(song.markers.len(), 3);
    assert_eq!(song.tracks[0].clips.len(), 2);
    assert!(song.tracks[0].clips.iter().any(|c| (c.start_beat - 16.0).abs() < 1e-4));

    assert!(song.move_section(dup_id, -1));
    assert!(song.delete_section_and_content(m_intro));
    assert_eq!(song.markers.len(), 2);

    // 3. v1.4.0 model fields roundtrip through .rustle save/load
    let mut audio_tr = Track::new("Guitar", TrackKind::Audio, 2);
    audio_tr.fx.amp_model = AmpModel::BritishCrunch;
    audio_tr.fx.amp_gain = 0.7;
    audio_tr.fx.noise_gate = 0.3;
    audio_tr.fx.pedal_overdrive = 0.4;
    audio_tr.fx.pedal_phaser = 0.25;
    audio_tr.fx.pedal_tremolo = 0.2;
    let mut drm_tr = Track::new("Virtual Drummer", TrackKind::Drums, 1);
    drm_tr.drummer = Some(cfg.clone());
    drm_tr.clips = d_clips;
    song.tracks.push(audio_tr);
    song.tracks.push(drm_tr);

    let path = std::env::temp_dir().join(format!("rustle-v14-test-{}.rustle", std::process::id()));
    save_project(&song, &path).expect("save v1.4 project");
    let loaded = load_project(&path).expect("load v1.4 project");
    let _ = std::fs::remove_file(&path);

    assert!((loaded.master_fade_out_beats - 8.0).abs() < 1e-4);
    let g_tr = loaded.tracks.iter().find(|t| t.name == "Guitar").unwrap();
    assert_eq!(g_tr.fx.amp_model, AmpModel::BritishCrunch);
    assert!((g_tr.fx.noise_gate - 0.3).abs() < 1e-4);
    assert!((g_tr.fx.pedal_phaser - 0.25).abs() < 1e-4);
    let d_tr = loaded.tracks.iter().find(|t| t.drummer.is_some()).unwrap();
    assert_eq!(d_tr.drummer.as_ref().unwrap().style, DrummerStyle::Rock);

    // Scale nearest pitch check
    let snapped = ScaleKind::Major.nearest_pitch(0, 61.1);
    assert!((snapped - 60.0).abs() < 1e-4 || (snapped - 62.0).abs() < 1e-4);
}
