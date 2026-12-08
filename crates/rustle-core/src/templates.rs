//! Five starter song templates for quick creation and first launch.

use crate::loops;
use crate::model::{
    Clip, DelaySubdiv, DrumKit, InstrumentPreset, ScaleKind, Song, Track, TrackKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateId {
    MorningLoop,
    LoFiBeat,
    AcousticSketch,
    SynthGroove,
    EmptySong,
}

#[derive(Clone, Copy, Debug)]
pub struct TemplateInfo {
    pub id: TemplateId,
    pub name: &'static str,
    pub description: &'static str,
    pub bpm: u16,
    pub key: &'static str,
}

pub const TEMPLATES: [TemplateInfo; 5] = [
    TemplateInfo {
        id: TemplateId::MorningLoop,
        name: "Morning Loop",
        description: "Warm drums, soft keys chords, pluck bass, and a sunlit lead hook.",
        bpm: 92,
        key: "C Major",
    },
    TemplateInfo {
        id: TemplateId::LoFiBeat,
        name: "Lo-Fi Beat",
        description: "Dusty tape drums, mellow electric piano, and deep sub bass.",
        bpm: 78,
        key: "A Minor",
    },
    TemplateInfo {
        id: TemplateId::AcousticSketch,
        name: "Acoustic Sketch",
        description: "Acoustic kit, strummed guitar, warm piano, and an armed Mic track.",
        bpm: 106,
        key: "G Major",
    },
    TemplateInfo {
        id: TemplateId::SynthGroove,
        name: "Synth Groove",
        description: "Four-on-the-floor beat, octave bass, warm pad, and bright arp.",
        bpm: 118,
        key: "D Minor",
    },
    TemplateInfo {
        id: TemplateId::EmptySong,
        name: "Blank Studio",
        description: "Clean slate with one drum track, one soft keys track, and one audio track.",
        bpm: 100,
        key: "C Major",
    },
];

fn add_loop_clip(track: &mut Track, loop_id: &str, start_beat: f64, len_beats: f64, key_root: u8) {
    if let Some(item) = loops::find_by_id(loop_id) {
        let mut clip = item.to_clip(start_beat, key_root, 4.0);
        clip.length_beats = len_beats;
        track.clips.push(clip);
    }
}

pub fn build(id: TemplateId) -> Song {
    match id {
        TemplateId::MorningLoop => {
            let mut song = Song {
                title: "Morning Loop".to_string(),
                bpm: 92.0,
                key_root: 0,
                scale: ScaleKind::Major,
                swing: 0.14,
                loop_enabled: true,
                loop_start_beat: 0.0,
                loop_end_beat: 16.0,
                master_volume: 0.85,
                master_reverb: 0.30,
                ..Default::default()
            };

            let mut drums = Track::new("Drums", TrackKind::Drums, 0);
            drums.drum_kit = DrumKit::Warm808;
            drums.volume = 0.82;
            add_loop_clip(&mut drums, "drums-warm-808", 0.0, 16.0, 0);

            let mut keys = Track::new("Soft Keys", TrackKind::Instrument, 2);
            keys.instrument = InstrumentPreset::SoftKeys;
            keys.volume = 0.74;
            keys.fx.reverb_send = 0.32;
            add_loop_clip(&mut keys, "keys-morning-rhodes", 0.0, 16.0, 0);

            let mut bass = Track::new("Bass", TrackKind::Instrument, 1);
            bass.instrument = InstrumentPreset::PluckBass;
            bass.volume = 0.78;
            bass.fx.reverb_send = 0.05;
            add_loop_clip(&mut bass, "bass-sub-pulse", 0.0, 16.0, 0);

            let mut lead = Track::new("Lead Hook", TrackKind::Instrument, 4);
            lead.instrument = InstrumentPreset::BrightLead;
            lead.volume = 0.62;
            lead.pan = 0.15;
            lead.fx.delay_send = 0.28;
            lead.fx.delay_subdiv = DelaySubdiv::DottedEighth;
            lead.fx.reverb_send = 0.35;
            add_loop_clip(&mut lead, "melody-lead-hook", 8.0, 8.0, 0);

            song.tracks = vec![drums, keys, bass, lead];
            song.add_marker("Intro", 0.0, 0);
            song.add_marker("Groove", 8.0, 2);
            song.add_marker("Chorus", 16.0, 4);
            song
        }
        TemplateId::LoFiBeat => {
            let mut song = Song {
                title: "Lo-Fi Beat".to_string(),
                bpm: 78.0,
                key_root: 9,
                scale: ScaleKind::Minor,
                swing: 0.22,
                loop_enabled: true,
                loop_start_beat: 0.0,
                loop_end_beat: 16.0,
                master_reverb: 0.38,
                ..Default::default()
            };

            let mut drums = Track::new("Tape Drums", TrackKind::Drums, 3);
            drums.drum_kit = DrumKit::LoFiKit;
            drums.fx.tone = 0.62;
            add_loop_clip(&mut drums, "drums-lofi-dusty", 0.0, 16.0, 9);

            let mut ep = Track::new("Electric Piano", TrackKind::Instrument, 2);
            ep.instrument = InstrumentPreset::ElectricPiano;
            ep.volume = 0.75;
            ep.fx.tone = 0.66;
            ep.fx.reverb_send = 0.36;
            add_loop_clip(&mut ep, "keys-soft-stabs", 0.0, 16.0, 9);

            let mut bass = Track::new("Sub Bass", TrackKind::Instrument, 0);
            bass.instrument = InstrumentPreset::SubBass;
            bass.volume = 0.80;
            bass.fx.reverb_send = 0.02;
            add_loop_clip(&mut bass, "bass-lofi-root", 0.0, 16.0, 9);

            song.tracks = vec![drums, ep, bass];
            song.add_marker("Intro", 0.0, 3);
            song.add_marker("Verse", 8.0, 2);
            song
        }
        TemplateId::AcousticSketch => {
            let mut song = Song {
                title: "Acoustic Sketch".to_string(),
                bpm: 106.0,
                key_root: 7,
                scale: ScaleKind::Major,
                swing: 0.05,
                loop_enabled: true,
                loop_start_beat: 0.0,
                loop_end_beat: 16.0,
                master_reverb: 0.32,
                ..Default::default()
            };

            let mut drums = Track::new("Acoustic Kit", TrackKind::Drums, 1);
            drums.drum_kit = DrumKit::AcousticKit;
            add_loop_clip(&mut drums, "drums-acoustic-brush", 0.0, 16.0, 7);

            let mut guitar = Track::new("Acoustic Guitar", TrackKind::Instrument, 2);
            guitar.instrument = InstrumentPreset::AcousticPluck;
            guitar.pan = -0.18;
            add_loop_clip(&mut guitar, "keys-acoustic-strum", 0.0, 16.0, 7);

            let mut piano = Track::new("Warm Piano", TrackKind::Instrument, 4);
            piano.instrument = InstrumentPreset::WarmPiano;
            piano.pan = 0.18;
            piano.volume = 0.70;
            add_loop_clip(&mut piano, "melody-pluck-riff", 0.0, 16.0, 7);

            let mut vocal = Track::new("Vocals / Mic", TrackKind::Audio, 3);
            vocal.armed = true;

            song.tracks = vec![drums, guitar, piano, vocal];
            song.add_marker("Intro", 0.0, 1);
            song.add_marker("Chorus", 8.0, 2);
            song
        }
        TemplateId::SynthGroove => {
            let mut song = Song {
                title: "Synth Groove".to_string(),
                bpm: 118.0,
                key_root: 2,
                scale: ScaleKind::Minor,
                swing: 0.0,
                loop_enabled: true,
                loop_start_beat: 0.0,
                loop_end_beat: 16.0,
                master_reverb: 0.36,
                ..Default::default()
            };

            let mut drums = Track::new("Electronic Beat", TrackKind::Drums, 6);
            drums.drum_kit = DrumKit::ElectronicKit;
            add_loop_clip(&mut drums, "drums-four-floor", 0.0, 16.0, 2);

            let mut bass = Track::new("Octave Bass", TrackKind::Instrument, 0);
            bass.instrument = InstrumentPreset::SubBass;
            bass.fx.drive = 0.25;
            add_loop_clip(&mut bass, "bass-deep-octave", 0.0, 16.0, 2);

            let mut pad = Track::new("Warm Pad", TrackKind::Instrument, 5);
            pad.instrument = InstrumentPreset::WarmPad;
            pad.volume = 0.65;
            pad.fx.reverb_send = 0.45;
            add_loop_clip(&mut pad, "pads-dreamy-seventh", 0.0, 16.0, 2);

            let mut arp = Track::new("Sunlit Arp", TrackKind::Instrument, 2);
            arp.instrument = InstrumentPreset::BrightLead;
            arp.volume = 0.62;
            arp.fx.delay_send = 0.32;
            add_loop_clip(&mut arp, "melody-sunlit-arp", 0.0, 16.0, 2);

            song.tracks = vec![drums, bass, pad, arp];
            song.add_marker("Build", 0.0, 6);
            song.add_marker("Drop", 8.0, 0);
            song.add_marker("Break", 16.0, 5);
            song
        }
        TemplateId::EmptySong => {
            let mut song = Song {
                title: "Untitled Song".to_string(),
                bpm: 100.0,
                key_root: 0,
                scale: ScaleKind::Major,
                loop_enabled: true,
                loop_start_beat: 0.0,
                loop_end_beat: 16.0,
                ..Default::default()
            };

            let mut drums = Track::new("Drums", TrackKind::Drums, 0);
            drums.drum_kit = DrumKit::AcousticKit;
            drums.clips.push(Clip::new_drum_clip("Beat 1", 0.0, 8.0));

            let mut keys = Track::new("Soft Keys", TrackKind::Instrument, 2);
            keys.instrument = InstrumentPreset::SoftKeys;
            keys.clips.push(Clip::new_midi_clip("Chords 1", 0.0, 8.0));

            let audio = Track::new("Audio", TrackKind::Audio, 3);

            song.tracks = vec![drums, keys, audio];
            song
        }
    }
}
