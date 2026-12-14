//! Built-in musical loop library across Drums, Bass, Keys, Melody, and Pads.

use crate::model::{
    Clip, ClipContent, DRUM_ROWS, DrumKit, InstrumentPreset, MAX_DRUM_STEPS, MidiNote, TrackKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopCategory {
    All,
    Drums,
    Bass,
    Keys,
    Melody,
    Pads,
}

impl LoopCategory {
    pub const TABS: [Self; 6] = [
        Self::All,
        Self::Drums,
        Self::Bass,
        Self::Keys,
        Self::Melody,
        Self::Pads,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Drums => "Drums",
            Self::Bass => "Bass",
            Self::Keys => "Keys",
            Self::Melody => "Melody",
            Self::Pads => "Pads",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LoopNote {
    /// Pitch in C (transposed by `song.key_root` when placed).
    pub pitch: u8,
    pub start_beat: f64,
    pub duration_beats: f64,
    pub velocity: u8,
}

#[derive(Clone, Debug)]
pub enum LoopContent {
    Drums {
        kit: DrumKit,
        steps_per_bar: u8,
        rows: Box<[[u8; MAX_DRUM_STEPS]; DRUM_ROWS]>,
    },
    Notes {
        instrument: InstrumentPreset,
        notes: Vec<LoopNote>,
    },
}

#[derive(Clone, Debug)]
pub struct LoopItem {
    pub id: &'static str,
    pub name: &'static str,
    pub category: LoopCategory,
    pub bars: u8,
    pub native_bpm: u16,
    pub content: LoopContent,
}

impl LoopItem {
    pub fn track_kind(&self) -> TrackKind {
        match self.content {
            LoopContent::Drums { .. } => TrackKind::Drums,
            LoopContent::Notes { .. } => TrackKind::Instrument,
        }
    }

    pub fn default_instrument(&self) -> Option<InstrumentPreset> {
        match self.content {
            LoopContent::Notes { instrument, .. } => Some(instrument),
            _ => None,
        }
    }

    pub fn default_drum_kit(&self) -> Option<DrumKit> {
        match self.content {
            LoopContent::Drums { kit, .. } => Some(kit),
            _ => None,
        }
    }

    /// Build a Clip transposed to `key_root` (0 = C .. 11 = B) starting at `start_beat`.
    pub fn to_clip(&self, start_beat: f64, key_root: u8, beats_per_bar: f64) -> Clip {
        let len = (self.bars as f64 * beats_per_bar).max(1.0);
        let shift = if key_root > 6 {
            key_root as i8 - 12
        } else {
            key_root as i8
        };
        match &self.content {
            LoopContent::Drums { steps_per_bar, rows, .. } => {
                let mut clip = Clip::new_drum_clip(self.name, start_beat, len);
                clip.content = ClipContent::DrumPattern {
                    steps_per_bar: *steps_per_bar,
                    rows: rows.clone(),
                };
                clip
            }
            LoopContent::Notes { notes, .. } => {
                let transposed = notes
                    .iter()
                    .map(|n| {
                        let p = (n.pitch as i16 + shift as i16).clamp(24, 96) as u8;
                        MidiNote::new(p, n.start_beat, n.duration_beats, n.velocity)
                    })
                    .collect();
                let mut clip = Clip::new_midi_clip(self.name, start_beat, len);
                let pat_beats = notes
                    .iter()
                    .map(|n| n.start_beat + n.duration_beats)
                    .fold(beats_per_bar, f64::max)
                    .ceil()
                    .max(beats_per_bar);
                clip.content = ClipContent::MidiNotes {
                    pattern_beats: pat_beats,
                    notes: transposed,
                };
                clip
            }
        }
    }
}

fn drum_rows(spec: &[(usize, &[usize], u8)]) -> Box<[[u8; MAX_DRUM_STEPS]; DRUM_ROWS]> {
    let mut rows = Box::new([[0u8; MAX_DRUM_STEPS]; DRUM_ROWS]);
    for &(voice, steps, vel) in spec {
        if voice < DRUM_ROWS {
            for &s in steps {
                if s < MAX_DRUM_STEPS {
                    rows[voice][s] = vel;
                }
            }
        }
    }
    rows
}

fn n(pitch: u8, start: f64, dur: f64, vel: u8) -> LoopNote {
    LoopNote {
        pitch,
        start_beat: start,
        duration_beats: dur,
        velocity: vel,
    }
}

fn chord(notes: &mut Vec<LoopNote>, pitches: &[u8], start: f64, dur: f64, vel: u8) {
    for &p in pitches {
        notes.push(n(p, start, dur, vel));
    }
}

pub fn library() -> Vec<LoopItem> {
    let mut items = Vec::new();

    // ---- Drums (8 loops) ---------------------------------------------------------------
    items.push(LoopItem {
        id: "drums-warm-boom",
        name: "Warm Boom Bap",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 90,
        content: LoopContent::Drums {
            kit: DrumKit::LoFiKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 3, 7, 10], 118),
                (1, &[4, 12], 112),
                (1, &[9, 15], 54),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 88),
                (4, &[14], 76),
                (6, &[11], 68),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-crisp-pop",
        name: "Crisp Pop Groove",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 112,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 6, 8, 14], 118),
                (1, &[4, 12], 115),
                (2, &[12], 78),
                (3, &[0, 2, 4, 6, 8, 10, 12], 95),
                (4, &[14], 84),
                (7, &[0], 72),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-lofi-dusty",
        name: "Dusty Tape Beat",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 78,
        content: LoopContent::Drums {
            kit: DrumKit::LoFiKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 5, 10], 112),
                (1, &[4, 12], 102),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 76),
                (6, &[2, 14], 64),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-four-floor",
        name: "Four on the Floor",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 120,
        content: LoopContent::Drums {
            kit: DrumKit::ElectronicKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 4, 8, 12], 122),
                (2, &[4, 12], 108),
                (3, &[0, 1, 4, 5, 8, 9, 12, 13], 64),
                (4, &[2, 6, 10, 14], 94),
                (6, &[7, 15], 72),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-warm-808",
        name: "Midnight 808 Pocket",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 92,
        content: LoopContent::Drums {
            kit: DrumKit::Warm808,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 6, 10], 122),
                (1, &[4, 12], 104),
                (2, &[4, 12], 82),
                (3, &[0, 2, 4, 5, 6, 8, 10, 11, 12, 14], 84),
                (4, &[15], 72),
                (5, &[13, 14], 88),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-acoustic-brush",
        name: "Acoustic Folk Pulse",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 106,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 8, 11], 112),
                (1, &[4, 12], 96),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 80),
                (6, &[3, 7, 15], 68),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-double-time",
        name: "Crisp 32-Step Hats",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 124,
        content: LoopContent::Drums {
            kit: DrumKit::Warm808,
            steps_per_bar: 32,
            rows: drum_rows(&[
                (0, &[0, 10, 16, 22], 124),
                (1, &[8, 24], 110),
                (2, &[8, 24], 86),
                (3, &[0, 2, 4, 6, 8, 10, 12, 13, 14, 15, 16, 18, 20, 22, 24, 26, 28, 30], 86),
                (4, &[29], 74),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-bossa",
        name: "Bossa Timber Clave",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 108,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 3, 4, 7, 8, 11, 12, 15], 102),
                (6, &[0, 3, 6, 10, 12], 96),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 72),
            ]),
        },
    });

    // ---- Bass (5 loops) ----------------------------------------------------------------
    items.push(LoopItem {
        id: "bass-sub-pulse",
        name: "Sub Pulse Bass",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 92,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SubBass,
            notes: vec![
                n(36, 0.0, 1.5, 112),
                n(36, 1.75, 0.75, 96),
                n(43, 3.0, 1.0, 104),
                n(41, 4.0, 1.5, 110),
                n(41, 5.75, 0.75, 96),
                n(43, 7.0, 0.75, 100),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-funky-pluck",
        name: "Funky Pluck Bass",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 108,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::PluckBass,
            notes: vec![
                n(36, 0.0, 0.5, 114),
                n(48, 0.75, 0.5, 96),
                n(36, 1.5, 0.5, 106),
                n(39, 2.5, 0.5, 100),
                n(41, 3.0, 0.75, 108),
                n(43, 4.0, 0.75, 112),
                n(48, 5.0, 0.5, 96),
                n(46, 6.0, 0.75, 104),
                n(43, 7.0, 0.75, 100),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-walking-warm",
        name: "Walking Warm Bass",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 98,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::PluckBass,
            notes: vec![
                n(36, 0.0, 0.9, 108),
                n(40, 1.0, 0.9, 98),
                n(43, 2.0, 0.9, 102),
                n(45, 3.0, 0.9, 98),
                n(41, 4.0, 0.9, 110),
                n(43, 5.0, 0.9, 100),
                n(40, 6.0, 0.9, 100),
                n(38, 7.0, 0.9, 96),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-deep-octave",
        name: "Deep Octave Drive",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 118,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SubBass,
            notes: (0..8)
                .flat_map(|b| {
                    let root = if b < 4 { 36 } else if b < 6 { 41 } else { 43 };
                    vec![
                        n(root, b as f64, 0.45, 112),
                        n(root + 12, b as f64 + 0.5, 0.45, 92),
                    ]
                })
                .collect(),
        },
    });

    items.push(LoopItem {
        id: "bass-lofi-root",
        name: "Mellow Root Fifth",
        category: LoopCategory::Bass,
        bars: 4,
        native_bpm: 80,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SubBass,
            notes: vec![
                n(36, 0.0, 3.5, 106),
                n(43, 3.5, 0.5, 92),
                n(45, 4.0, 3.5, 104),
                n(43, 7.5, 0.5, 90),
                n(41, 8.0, 3.5, 106),
                n(40, 11.5, 0.5, 92),
                n(43, 12.0, 3.5, 108),
                n(38, 15.5, 0.5, 90),
            ],
        },
    });

    // ---- Keys (5 loops) ----------------------------------------------------------------
    let mut rhodes = Vec::new();
    chord(&mut rhodes, &[60, 64, 67, 71], 0.0, 3.5, 90);
    chord(&mut rhodes, &[57, 60, 64, 67], 4.0, 3.5, 86);
    chord(&mut rhodes, &[53, 57, 60, 64], 8.0, 3.5, 88);
    chord(&mut rhodes, &[55, 59, 62, 65], 12.0, 3.5, 88);
    items.push(LoopItem {
        id: "keys-morning-rhodes",
        name: "Morning Electric Chords",
        category: LoopCategory::Keys,
        bars: 4,
        native_bpm: 92,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::ElectricPiano,
            notes: rhodes,
        },
    });

    let mut pop_piano = Vec::new();
    for (bar, ch) in [
        [60, 64, 67],
        [55, 59, 62],
        [57, 60, 64],
        [53, 57, 60],
    ]
    .iter()
    .enumerate()
    {
        let s = bar as f64 * 4.0;
        chord(&mut pop_piano, ch, s, 1.4, 98);
        chord(&mut pop_piano, ch, s + 1.5, 1.4, 90);
        chord(&mut pop_piano, ch, s + 3.0, 0.9, 94);
    }
    items.push(LoopItem {
        id: "keys-bright-pop",
        name: "Bright Pop Piano",
        category: LoopCategory::Keys,
        bars: 4,
        native_bpm: 112,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPiano,
            notes: pop_piano,
        },
    });

    let mut soft_stabs = Vec::new();
    chord(&mut soft_stabs, &[60, 64, 67, 71], 0.5, 1.0, 92);
    chord(&mut soft_stabs, &[60, 64, 67, 71], 2.5, 0.75, 84);
    chord(&mut soft_stabs, &[57, 60, 64, 67], 4.5, 1.0, 90);
    chord(&mut soft_stabs, &[55, 59, 62, 67], 6.5, 1.0, 88);
    items.push(LoopItem {
        id: "keys-soft-stabs",
        name: "Jazzy Soft Keys",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 90,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SoftKeys,
            notes: soft_stabs,
        },
    });

    let mut acoustic_strum = Vec::new();
    for (bar, ch) in [[55, 60, 64, 67], [53, 57, 60, 65]].iter().enumerate() {
        let s = bar as f64 * 4.0;
        for (idx, &p) in ch.iter().enumerate() {
            acoustic_strum.push(n(p, s + idx as f64 * 0.06, 1.8, 92));
            acoustic_strum.push(n(p, s + 2.0 + idx as f64 * 0.05, 1.8, 86));
        }
    }
    items.push(LoopItem {
        id: "keys-acoustic-strum",
        name: "Acoustic Strum Chords",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 106,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::AcousticPluck,
            notes: acoustic_strum,
        },
    });

    let mut organ_gospel = Vec::new();
    chord(&mut organ_gospel, &[60, 64, 67], 0.0, 1.9, 94);
    chord(&mut organ_gospel, &[60, 65, 69], 2.0, 1.9, 92);
    chord(&mut organ_gospel, &[60, 64, 67], 4.0, 3.8, 96);
    items.push(LoopItem {
        id: "keys-organ-swell",
        name: "Warm Drawbar Groove",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 96,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Organ,
            notes: organ_gospel,
        },
    });

    // ---- Melody (5 loops) --------------------------------------------------------------
    items.push(LoopItem {
        id: "melody-sunlit-arp",
        name: "Sunlit Arp",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 112,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::BrightLead,
            notes: vec![
                n(60, 0.0, 0.45, 96),
                n(64, 0.5, 0.45, 88),
                n(67, 1.0, 0.45, 92),
                n(72, 1.5, 0.45, 98),
                n(67, 2.0, 0.45, 90),
                n(64, 2.5, 0.45, 86),
                n(62, 3.0, 0.9, 94),
                n(60, 4.0, 0.45, 96),
                n(64, 4.5, 0.45, 88),
                n(69, 5.0, 0.45, 94),
                n(72, 5.5, 0.45, 100),
                n(71, 6.0, 0.9, 94),
                n(67, 7.0, 0.9, 88),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-pluck-riff",
        name: "Pluck Guitar Riff",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 106,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::AcousticPluck,
            notes: vec![
                n(64, 0.0, 0.75, 102),
                n(67, 0.75, 0.75, 96),
                n(72, 1.5, 1.0, 108),
                n(71, 2.5, 0.5, 94),
                n(67, 3.0, 1.0, 98),
                n(65, 4.0, 0.75, 100),
                n(64, 4.75, 0.75, 96),
                n(62, 5.5, 1.0, 94),
                n(60, 6.5, 1.5, 104),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-lead-hook",
        name: "Bright Lead Hook",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 92,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::BrightLead,
            notes: vec![
                n(72, 0.0, 0.75, 102),
                n(74, 0.75, 0.5, 96),
                n(76, 1.5, 1.25, 106),
                n(72, 3.0, 0.75, 94),
                n(69, 4.0, 1.5, 100),
                n(67, 5.5, 1.0, 94),
                n(72, 6.5, 1.25, 102),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-pentatonic-bells",
        name: "Pentatonic Bell Line",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 84,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SoftKeys,
            notes: vec![
                n(72, 0.0, 1.0, 88),
                n(76, 1.0, 0.5, 82),
                n(79, 1.5, 1.0, 92),
                n(76, 3.0, 1.0, 84),
                n(74, 4.0, 1.0, 86),
                n(72, 5.0, 0.5, 82),
                n(67, 5.5, 2.0, 88),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-piano-ostinato",
        name: "Piano Pulse Motif",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 118,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPiano,
            notes: (0..16)
                .map(|i| {
                    let pat = [60, 67, 64, 67, 60, 67, 65, 67];
                    n(pat[i % 8], i as f64 * 0.5, 0.45, if i % 2 == 0 { 96 } else { 82 })
                })
                .collect(),
        },
    });

    // ---- Pads (4 loops) ----------------------------------------------------------------
    let mut pad7 = Vec::new();
    chord(&mut pad7, &[60, 64, 67, 71], 0.0, 7.8, 80);
    chord(&mut pad7, &[57, 60, 64, 69], 8.0, 7.8, 78);
    items.push(LoopItem {
        id: "pads-dreamy-seventh",
        name: "Dreamy Seventh Pad",
        category: LoopCategory::Pads,
        bars: 4,
        native_bpm: 86,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPad,
            notes: pad7,
        },
    });

    let mut strings_swell = Vec::new();
    chord(&mut strings_swell, &[60, 67, 72], 0.0, 3.8, 84);
    chord(&mut strings_swell, &[59, 67, 74], 4.0, 3.8, 82);
    chord(&mut strings_swell, &[57, 64, 72], 8.0, 3.8, 84);
    chord(&mut strings_swell, &[53, 65, 69], 12.0, 3.8, 82);
    items.push(LoopItem {
        id: "pads-warm-strings",
        name: "Warm Strings Swell",
        category: LoopCategory::Pads,
        bars: 4,
        native_bpm: 92,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Strings,
            notes: strings_swell,
        },
    });

    let mut drone = Vec::new();
    chord(&mut drone, &[48, 55, 60, 67], 0.0, 7.8, 76);
    items.push(LoopItem {
        id: "pads-ambient-organ",
        name: "Ambient Organ Drone",
        category: LoopCategory::Pads,
        bars: 2,
        native_bpm: 78,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Organ,
            notes: drone,
        },
    });

    let mut glass_pad = Vec::new();
    chord(&mut glass_pad, &[64, 67, 71, 74], 0.0, 7.8, 74);
    chord(&mut glass_pad, &[60, 64, 67, 74], 8.0, 7.8, 74);
    items.push(LoopItem {
        id: "pads-horizon-wash",
        name: "Horizon Wash",
        category: LoopCategory::Pads,
        bars: 4,
        native_bpm: 90,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPad,
            notes: glass_pad,
        },
    });

    // ---- Extra Drums (+7 -> 15 total) --------------------------------------------------
    items.push(LoopItem {
        id: "drums-trap-roll",
        name: "Trap Hi-Hat Roll",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 140,
        content: LoopContent::Drums {
            kit: DrumKit::Warm808,
            steps_per_bar: 32,
            rows: drum_rows(&[
                (0, &[0, 6, 14, 18, 28], 124),
                (1, &[8, 24], 116),
                (2, &[8, 24], 88),
                (3, &[0, 2, 4, 6, 8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 25, 26, 27, 28, 30], 92),
                (4, &[30], 78),
                (5, &[13, 29], 82),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-afrobeat-bounce",
        name: "Afrobeat Bounce",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 104,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 4, 8, 12], 118),
                (5, &[3, 6, 10, 14], 102),
                (3, &[0, 2, 5, 7, 8, 10, 13, 15], 84),
                (6, &[1, 9], 74),
                (7, &[0, 6, 12], 88),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-synthwave-drive",
        name: "Synthwave Drive",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 118,
        content: LoopContent::Drums {
            kit: DrumKit::ElectronicKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 4, 8, 12], 122),
                (1, &[4, 12], 118),
                (2, &[4, 12], 82),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 88),
                (6, &[14, 15], 94),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-reggaeton-dembow",
        name: "Reggaeton Dembow",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 96,
        content: LoopContent::Drums {
            kit: DrumKit::Warm808,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 4, 8, 12], 122),
                (1, &[3, 6, 11, 14], 110),
                (5, &[3, 11], 92),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 78),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-jazz-brush",
        name: "Jazz Brush Swing",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 116,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 8], 92),
                (1, &[4, 12], 80),
                (3, &[0, 3, 4, 7, 8, 11, 12, 15], 96),
                (4, &[7, 15], 68),
                (5, &[6, 14], 64),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-uk-garage",
        name: "UK Garage 2-Step",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 130,
        content: LoopContent::Drums {
            kit: DrumKit::ElectronicKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 7, 10], 118),
                (1, &[4, 12], 110),
                (5, &[3, 9, 14], 78),
                (3, &[2, 4, 6, 10, 12, 14], 86),
                (4, &[6, 14], 76),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-indie-rock",
        name: "Indie Rock Drive",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 128,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 2, 8, 10], 120),
                (1, &[4, 12], 118),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 98),
                (4, &[0, 8], 84),
                (7, &[0], 80),
            ]),
        },
    });

    // ---- Extra Bass (+6 -> 11 total) ---------------------------------------------------
    items.push(LoopItem {
        id: "bass-808-glide",
        name: "808 Glide Bounce",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 140,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SubBass,
            notes: vec![
                n(36, 0.0, 1.25, 118),
                n(36, 1.5, 0.75, 112),
                n(43, 3.0, 0.75, 108),
                n(36, 4.0, 1.5, 118),
                n(41, 6.0, 0.75, 110),
                n(39, 7.0, 0.85, 112),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-disco-octave",
        name: "Disco Octave Pump",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 122,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::PluckBass,
            notes: (0..16)
                .map(|i| {
                    let root = if i < 8 { 36 } else if i < 12 { 41 } else { 43 };
                    let pitch = if i % 2 == 0 { root } else { root + 12 };
                    n(pitch, i as f64 * 0.5, 0.4, if i % 2 == 0 { 112 } else { 98 })
                })
                .collect(),
        },
    });

    items.push(LoopItem {
        id: "bass-synthwave-chug",
        name: "Synthwave Chug",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 118,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::PluckBass,
            notes: (0..16)
                .map(|i| {
                    let pitch = match i / 4 {
                        0 => 36,
                        1 => 44,
                        2 => 41,
                        _ => 43,
                    };
                    n(pitch, i as f64 * 0.5, 0.42, if i % 2 == 0 { 110 } else { 92 })
                })
                .collect(),
        },
    });

    items.push(LoopItem {
        id: "bass-dub-reggae",
        name: "Dub Reggae Drop",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 84,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SubBass,
            notes: vec![
                n(36, 0.0, 1.0, 114),
                n(43, 1.5, 0.5, 100),
                n(36, 2.5, 1.0, 112),
                n(41, 4.0, 1.25, 110),
                n(39, 5.5, 0.75, 104),
                n(43, 6.5, 1.0, 108),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-neo-soul",
        name: "Neo-Soul Walk",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 88,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::PluckBass,
            notes: vec![
                n(36, 0.0, 0.9, 108),
                n(40, 1.25, 0.5, 96),
                n(43, 2.0, 0.75, 104),
                n(45, 3.0, 0.75, 102),
                n(41, 4.0, 1.25, 108),
                n(43, 5.75, 0.5, 96),
                n(40, 6.5, 0.75, 100),
                n(38, 7.25, 0.65, 98),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-acid-pulse",
        name: "Acid House Pulse",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 126,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SubBass,
            notes: [36, 36, 48, 36, 43, 36, 46, 43, 36, 36, 48, 41, 39, 43, 36, 48]
                .iter()
                .enumerate()
                .map(|(i, &p)| n(p, i as f64 * 0.5, 0.35, if i % 4 == 0 { 116 } else { 94 }))
                .collect(),
        },
    });

    // ---- Extra Keys (+5 -> 10 total) ---------------------------------------------------
    let mut neosoul = Vec::new();
    chord(&mut neosoul, &[60, 64, 67, 71, 74], 0.0, 1.75, 86);
    chord(&mut neosoul, &[57, 60, 64, 67, 71], 2.0, 1.75, 82);
    chord(&mut neosoul, &[62, 65, 69, 72, 76], 4.0, 1.75, 86);
    chord(&mut neosoul, &[55, 59, 62, 65, 69], 6.0, 1.75, 84);
    items.push(LoopItem {
        id: "keys-neo-soul-9ths",
        name: "Neo-Soul 9ths",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 86,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::ElectricPiano,
            notes: neosoul,
        },
    });

    let mut gospel = Vec::new();
    chord(&mut gospel, &[55, 60, 64, 67], 0.0, 3.5, 88);
    chord(&mut gospel, &[57, 62, 65, 69], 3.5, 0.5, 92);
    chord(&mut gospel, &[60, 65, 69, 72], 4.0, 2.0, 90);
    chord(&mut gospel, &[59, 62, 67, 71], 6.0, 1.85, 88);
    items.push(LoopItem {
        id: "keys-gospel-organ",
        name: "Gospel Organ Swell",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 92,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Organ,
            notes: gospel,
        },
    });

    let mut house_p = Vec::new();
    for &(beat, ch) in &[
        (0.0, [60u8, 63, 67]),
        (0.75, [60, 63, 67]),
        (1.5, [60, 63, 67]),
        (2.5, [58, 62, 67]),
        (3.5, [58, 62, 67]),
        (4.0, [56, 60, 63]),
        (4.75, [56, 60, 63]),
        (5.5, [56, 60, 63]),
        (6.5, [55, 58, 62]),
        (7.5, [55, 58, 62]),
    ] {
        chord(&mut house_p, &ch, beat, 0.45, 106);
    }
    items.push(LoopItem {
        id: "keys-house-stabs",
        name: "House Piano Stabs",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 124,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPiano,
            notes: house_p,
        },
    });

    items.push(LoopItem {
        id: "keys-acoustic-fingerpick",
        name: "Acoustic Fingerpick",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 102,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::AcousticPluck,
            notes: [48, 60, 64, 67, 48, 60, 64, 67, 53, 60, 65, 69, 55, 59, 62, 67]
                .iter()
                .enumerate()
                .map(|(i, &p)| n(p, i as f64 * 0.5, 0.48, if i % 4 == 0 { 102 } else { 86 }))
                .collect(),
        },
    });

    let mut bossa_c = Vec::new();
    for &(beat, dur, ch) in &[
        (0.0, 1.0, [60u8, 64, 67, 71]),
        (1.5, 0.75, [60, 64, 67, 71]),
        (3.0, 0.75, [60, 64, 67, 71]),
        (4.0, 1.0, [57, 62, 65, 69]),
        (5.5, 0.75, [55, 59, 62, 65]),
        (7.0, 0.75, [55, 59, 62, 65]),
    ] {
        chord(&mut bossa_c, &ch, beat, dur, 88);
    }
    items.push(LoopItem {
        id: "keys-bossa-comp",
        name: "Bossa Comp Chords",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 108,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SoftKeys,
            notes: bossa_c,
        },
    });

    // ---- Extra Melody (+5 -> 10 total) -------------------------------------------------
    items.push(LoopItem {
        id: "melody-synthwave-arp",
        name: "Synthwave Arp",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 118,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::BrightLead,
            notes: (0..16)
                .map(|i| {
                    let seq = [60, 64, 67, 72, 67, 64, 60, 67];
                    let shift = if i >= 8 { 5 } else { 0 };
                    n(seq[i % 8] + shift, i as f64 * 0.5, 0.4, if i % 4 == 0 { 104 } else { 88 })
                })
                .collect(),
        },
    });

    items.push(LoopItem {
        id: "melody-kalimba-pluck",
        name: "Chill Kalimba Pluck",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 86,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::AcousticPluck,
            notes: vec![
                n(72, 0.0, 0.75, 96),
                n(76, 1.0, 0.75, 92),
                n(74, 2.0, 0.5, 90),
                n(71, 2.75, 1.0, 94),
                n(72, 4.0, 0.75, 98),
                n(79, 5.0, 1.0, 100),
                n(76, 6.25, 0.75, 92),
                n(74, 7.0, 0.9, 88),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-rnb-bell",
        name: "R&B Bell Riff",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 92,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SoftKeys,
            notes: vec![
                n(79, 0.0, 0.75, 96),
                n(76, 0.75, 0.5, 88),
                n(74, 1.5, 1.0, 92),
                n(72, 3.0, 0.75, 90),
                n(74, 4.0, 0.75, 94),
                n(76, 5.0, 0.5, 90),
                n(72, 5.75, 1.75, 96),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-indie-line",
        name: "Indie Lead Line",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 124,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::BrightLead,
            notes: vec![
                n(72, 0.0, 0.5, 102),
                n(72, 0.5, 0.5, 94),
                n(74, 1.0, 0.5, 100),
                n(76, 1.5, 1.0, 104),
                n(74, 3.0, 0.75, 96),
                n(72, 4.0, 0.5, 102),
                n(69, 4.5, 1.0, 98),
                n(71, 6.0, 0.5, 96),
                n(72, 6.5, 1.25, 104),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-lofi-nostalgia",
        name: "Lofi Nostalgia Top",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 78,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::ElectricPiano,
            notes: vec![
                n(76, 0.0, 1.5, 86),
                n(74, 1.5, 0.5, 80),
                n(72, 2.0, 1.75, 88),
                n(67, 4.0, 1.0, 82),
                n(71, 5.0, 1.25, 86),
                n(72, 6.5, 1.25, 84),
            ],
        },
    });

    // ---- Extra Pads (+5 -> 9 total) ----------------------------------------------------
    let mut cine_s = Vec::new();
    chord(&mut cine_s, &[48, 60, 67, 72], 0.0, 7.8, 86);
    chord(&mut cine_s, &[53, 60, 69, 77], 8.0, 7.8, 88);
    items.push(LoopItem {
        id: "pads-cinematic-swell",
        name: "Cinematic String Swell",
        category: LoopCategory::Pads,
        bars: 4,
        native_bpm: 90,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Strings,
            notes: cine_s,
        },
    });

    let mut shimmer_b = Vec::new();
    chord(&mut shimmer_b, &[60, 67, 71, 76], 0.0, 7.8, 76);
    chord(&mut shimmer_b, &[57, 64, 67, 74], 8.0, 7.8, 76);
    items.push(LoopItem {
        id: "pads-dreamy-shimmer",
        name: "Dreamy Shimmer Bed",
        category: LoopCategory::Pads,
        bars: 4,
        native_bpm: 104,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPad,
            notes: shimmer_b,
        },
    });

    let mut dark_t = Vec::new();
    chord(&mut dark_t, &[48, 55, 63], 0.0, 7.8, 80);
    items.push(LoopItem {
        id: "pads-dark-tension",
        name: "Dark Tension Drone",
        category: LoopCategory::Pads,
        bars: 2,
        native_bpm: 120,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPad,
            notes: dark_t,
        },
    });

    let mut cath_o = Vec::new();
    chord(&mut cath_o, &[48, 60, 64, 67], 0.0, 3.8, 84);
    chord(&mut cath_o, &[53, 60, 65, 69], 4.0, 3.8, 84);
    items.push(LoopItem {
        id: "pads-cathedral-organ",
        name: "Cathedral Organ Pad",
        category: LoopCategory::Pads,
        bars: 2,
        native_bpm: 82,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Organ,
            notes: cath_o,
        },
    });

    let mut sunset_w = Vec::new();
    chord(&mut sunset_w, &[57, 64, 69, 72], 0.0, 7.8, 82);
    chord(&mut sunset_w, &[55, 62, 67, 71], 8.0, 7.8, 80);
    items.push(LoopItem {
        id: "pads-sunset-wash",
        name: "Sunset Synth Wash",
        category: LoopCategory::Pads,
        bars: 4,
        native_bpm: 114,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Strings,
            notes: sunset_w,
        },
    });

    // ---- Second Doubling: Drums (+15 -> 30 total) --------------------------------------
    items.push(LoopItem {
        id: "drums-dnb-liquid",
        name: "Drum & Bass Liquid",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 172,
        content: LoopContent::Drums {
            kit: DrumKit::ElectronicKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 10], 122),
                (1, &[4, 12], 118),
                (1, &[7, 9, 15], 58),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 90),
                (4, &[6, 14], 76),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-drill-hats",
        name: "Drill Sliding Hats",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 142,
        content: LoopContent::Drums {
            kit: DrumKit::Warm808,
            steps_per_bar: 32,
            rows: drum_rows(&[
                (0, &[0, 14, 20, 28], 124),
                (1, &[8, 26], 116),
                (2, &[8, 26], 82),
                (3, &[0, 3, 6, 9, 12, 14, 15, 18, 21, 24, 27, 29, 30, 31], 92),
                (5, &[12, 24], 76),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-disco-four",
        name: "Disco Four-Step",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 122,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 4, 8, 12], 120),
                (1, &[4, 12], 112),
                (2, &[4, 12], 96),
                (3, &[0, 4, 8, 12], 74),
                (4, &[2, 6, 10, 14], 96),
                (6, &[14], 78),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-funk-pocket",
        name: "Funk Pocket Break",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 104,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 2, 10, 11], 118),
                (1, &[4, 12], 116),
                (1, &[7, 9, 15], 56),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 88),
                (4, &[14], 82),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-dancehall-riddim",
        name: "Dancehall Riddim",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 100,
        content: LoopContent::Drums {
            kit: DrumKit::Warm808,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 3, 6, 8, 11], 120),
                (1, &[6, 14], 110),
                (5, &[3, 10], 86),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 80),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-halftime-chill",
        name: "Halftime Chill",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 140,
        content: LoopContent::Drums {
            kit: DrumKit::LoFiKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 6, 10], 118),
                (1, &[8], 112),
                (2, &[8], 78),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 76),
                (6, &[13], 66),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-salsa-cascara",
        name: "Salsa Cascara",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 90,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[3, 6, 11, 14], 108),
                (5, &[0, 3, 6, 10, 12], 96),
                (3, &[0, 2, 4, 5, 7, 8, 10, 12, 13, 15], 84),
                (6, &[6, 14], 88),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-motown-tamla",
        name: "Motown Tamla",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 124,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 6, 8, 14], 116),
                (1, &[0, 4, 8, 12], 110),
                (2, &[4, 12], 96),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 88),
                (7, &[0], 78),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-electro-funk",
        name: "Electro 808 Funk",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 116,
        content: LoopContent::Drums {
            kit: DrumKit::ElectronicKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 3, 6, 10], 122),
                (1, &[4, 12], 114),
                (2, &[4, 12], 92),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 82),
                (5, &[7, 15], 84),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-deep-house",
        name: "Deep House Shuffle",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 122,
        content: LoopContent::Drums {
            kit: DrumKit::ElectronicKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 4, 8, 12], 118),
                (2, &[4, 12], 86),
                (3, &[1, 3, 5, 7, 9, 11, 13, 15], 70),
                (4, &[2, 6, 10, 14], 88),
                (5, &[7, 15], 68),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-punk-fast",
        name: "Punk Fast Beat",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 168,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 6, 8, 10], 122),
                (1, &[4, 12], 120),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 98),
                (7, &[0, 8], 88),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-blues-shuffle",
        name: "Blues Shuffle",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 96,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 8], 112),
                (1, &[4, 12], 106),
                (3, &[0, 3, 4, 7, 8, 11, 12, 15], 90),
                (6, &[14], 66),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-ambient-click",
        name: "Ambient Click Pulse",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 84,
        content: LoopContent::Drums {
            kit: DrumKit::LoFiKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 10], 96),
                (5, &[4, 12], 82),
                (3, &[2, 6, 8, 14], 66),
                (4, &[15], 60),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-future-bass",
        name: "Future Bass Bounce",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 150,
        content: LoopContent::Drums {
            kit: DrumKit::ElectronicKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 3, 6, 11], 124),
                (1, &[8], 118),
                (2, &[8], 106),
                (3, &[0, 2, 4, 6, 8, 10, 12, 14], 84),
                (4, &[14], 86),
                (7, &[0], 82),
            ]),
        },
    });

    items.push(LoopItem {
        id: "drums-samba-batucada",
        name: "Samba Batucada",
        category: LoopCategory::Drums,
        bars: 2,
        native_bpm: 102,
        content: LoopContent::Drums {
            kit: DrumKit::AcousticKit,
            steps_per_bar: 16,
            rows: drum_rows(&[
                (0, &[0, 4, 8, 12], 118),
                (5, &[0, 3, 6, 8, 11, 14], 94),
                (6, &[2, 6, 10, 14], 84),
                (3, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15], 72),
            ]),
        },
    });

    // ---- Second Doubling: Bass (+11 -> 22 total) ---------------------------------------
    items.push(LoopItem {
        id: "bass-dnb-reese",
        name: "Drum & Bass Reese",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 172,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SubBass,
            notes: vec![
                n(36, 0.0, 2.0, 116),
                n(43, 2.0, 2.0, 112),
                n(41, 4.0, 2.0, 114),
                n(39, 6.0, 1.85, 110),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-drill-slide",
        name: "Drill 808 Slide",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 142,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SubBass,
            notes: vec![
                n(36, 0.0, 1.5, 120),
                n(48, 1.5, 0.5, 110),
                n(43, 2.0, 1.25, 112),
                n(36, 4.0, 1.25, 118),
                n(44, 5.5, 0.75, 112),
                n(43, 6.5, 1.25, 114),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-motown-walk",
        name: "Motown Soul Walk",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 124,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::PluckBass,
            notes: [36, 40, 43, 45, 43, 40, 41, 43, 36, 40, 43, 48, 45, 43, 40, 38]
                .iter()
                .enumerate()
                .map(|(i, &p)| n(p, i as f64 * 0.5, 0.45, 106))
                .collect(),
        },
    });

    items.push(LoopItem {
        id: "bass-deep-house",
        name: "Deep House Sub",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 122,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SubBass,
            notes: vec![
                n(36, 0.0, 0.75, 116),
                n(36, 0.75, 0.75, 108),
                n(39, 2.0, 0.75, 112),
                n(43, 3.0, 0.75, 108),
                n(36, 4.0, 0.75, 116),
                n(36, 4.75, 0.75, 108),
                n(41, 6.0, 0.75, 112),
                n(39, 7.0, 0.75, 108),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-future-sub",
        name: "Future Bass Saw Sub",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 150,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SubBass,
            notes: vec![
                n(36, 0.0, 1.75, 118),
                n(41, 2.0, 1.75, 114),
                n(45, 4.0, 1.75, 116),
                n(43, 6.0, 1.75, 114),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-synthpop-8ths",
        name: "Synthpop Driving 8ths",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 116,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::PluckBass,
            notes: (0..16)
                .map(|i| {
                    let pitch = match i / 4 {
                        0 => 36,
                        1 => 43,
                        2 => 45,
                        _ => 41,
                    };
                    n(pitch, i as f64 * 0.5, 0.42, 106)
                })
                .collect(),
        },
    });

    items.push(LoopItem {
        id: "bass-bossa-root",
        name: "Bossa Root Fifth",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 108,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::PluckBass,
            notes: vec![
                n(36, 0.0, 1.5, 106),
                n(43, 1.5, 0.5, 96),
                n(36, 2.0, 1.5, 104),
                n(43, 3.5, 0.5, 96),
                n(41, 4.0, 1.5, 106),
                n(48, 5.5, 0.5, 96),
                n(43, 6.0, 1.5, 104),
                n(38, 7.5, 0.5, 96),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-blues-walk",
        name: "Blues Walking 12-Bar",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 96,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::PluckBass,
            notes: [36, 40, 43, 45, 46, 45, 43, 40]
                .iter()
                .enumerate()
                .map(|(i, &p)| n(p, i as f64, 0.9, 104))
                .collect(),
        },
    });

    items.push(LoopItem {
        id: "bass-afrobeat-log",
        name: "Afrobeat Log Bass",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 104,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SubBass,
            notes: vec![
                n(36, 0.0, 0.75, 114),
                n(43, 1.5, 0.5, 104),
                n(36, 2.5, 0.75, 112),
                n(41, 4.0, 0.75, 114),
                n(43, 5.5, 0.5, 106),
                n(39, 6.5, 0.75, 108),
            ],
        },
    });

    items.push(LoopItem {
        id: "bass-jazz-upright",
        name: "Jazz Upright Pluck",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 116,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::AcousticPluck,
            notes: [36, 40, 43, 47, 45, 43, 41, 43]
                .iter()
                .enumerate()
                .map(|(i, &p)| n(p, i as f64, 0.85, 102))
                .collect(),
        },
    });

    items.push(LoopItem {
        id: "bass-indie-riff",
        name: "Indie Root Riff",
        category: LoopCategory::Bass,
        bars: 2,
        native_bpm: 128,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::PluckBass,
            notes: vec![
                n(36, 0.0, 0.75, 112),
                n(36, 1.0, 0.75, 104),
                n(43, 2.0, 0.75, 110),
                n(45, 3.0, 0.75, 108),
                n(41, 4.0, 1.5, 112),
                n(43, 6.0, 0.75, 108),
                n(40, 7.0, 0.75, 104),
            ],
        },
    });

    // ---- Second Doubling: Keys (+10 -> 20 total) --------------------------------------
    let mut lofi_9 = Vec::new();
    chord(&mut lofi_9, &[57, 60, 64, 67, 71], 0.0, 3.8, 82);
    chord(&mut lofi_9, &[53, 57, 60, 64, 69], 4.0, 3.8, 80);
    items.push(LoopItem {
        id: "keys-lofi-minor-9ths",
        name: "Lo-Fi Minor 9ths",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 76,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::ElectricPiano,
            notes: lofi_9,
        },
    });

    let mut sp_brass = Vec::new();
    chord(&mut sp_brass, &[60, 64, 67], 0.0, 1.5, 100);
    chord(&mut sp_brass, &[60, 64, 67], 2.0, 0.75, 96);
    chord(&mut sp_brass, &[55, 59, 62], 3.0, 0.75, 96);
    chord(&mut sp_brass, &[57, 60, 64], 4.0, 1.5, 100);
    chord(&mut sp_brass, &[53, 57, 60], 6.0, 1.75, 98);
    items.push(LoopItem {
        id: "keys-synthpop-chords",
        name: "Synthpop Brass Chords",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 116,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SoftKeys,
            notes: sp_brass,
        },
    });

    let mut jazz_251 = Vec::new();
    chord(&mut jazz_251, &[62, 65, 69, 72], 0.0, 1.75, 88);
    chord(&mut jazz_251, &[55, 59, 62, 65], 2.0, 1.75, 86);
    chord(&mut jazz_251, &[60, 64, 67, 71], 4.0, 3.5, 90);
    items.push(LoopItem {
        id: "keys-jazz-251",
        name: "Jazz Comping II-V-I",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 116,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::ElectricPiano,
            notes: jazz_251,
        },
    });

    let mut fb_saw = Vec::new();
    for &(beat, dur, ch) in &[
        (0.0, 1.5, [60u8, 64, 67, 72]),
        (2.0, 1.5, [57, 60, 64, 69]),
        (4.0, 1.5, [53, 57, 60, 65]),
        (6.0, 1.5, [55, 59, 62, 67]),
    ] {
        chord(&mut fb_saw, &ch, beat, dur, 102);
    }
    items.push(LoopItem {
        id: "keys-future-supersaw",
        name: "Future Bass Supersaw",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 150,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPad,
            notes: fb_saw,
        },
    });

    let mut skank = Vec::new();
    for beat in [0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5] {
        let ch = if beat < 4.0 { [60u8, 63, 67] } else { [58, 62, 65] };
        chord(&mut skank, &ch, beat, 0.35, 96);
    }
    items.push(LoopItem {
        id: "keys-reggae-skank",
        name: "Reggae Skank Organ",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 84,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Organ,
            notes: skank,
        },
    });

    items.push(LoopItem {
        id: "keys-classical-arp",
        name: "Classical Arpeggio",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 100,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPiano,
            notes: [48, 55, 60, 64, 60, 55, 48, 55, 53, 60, 65, 69, 65, 60, 55, 59]
                .iter()
                .enumerate()
                .map(|(i, &p)| n(p, i as f64 * 0.5, 0.45, 90))
                .collect(),
        },
    });

    let mut dh_ch = Vec::new();
    chord(&mut dh_ch, &[60, 63, 67, 70], 0.0, 2.5, 88);
    chord(&mut dh_ch, &[58, 62, 65, 68], 3.0, 1.0, 84);
    chord(&mut dh_ch, &[56, 60, 63, 67], 4.0, 2.5, 88);
    chord(&mut dh_ch, &[55, 58, 62, 65], 7.0, 0.9, 82);
    items.push(LoopItem {
        id: "keys-deep-house-min",
        name: "Deep House Minor Chords",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 122,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::ElectricPiano,
            notes: dh_ch,
        },
    });

    let mut country_s = Vec::new();
    for &(beat, dur, ch) in &[
        (0.0, 1.0, &[48u8, 55, 60, 64][..]),
        (1.0, 0.5, &[55, 60, 64]),
        (2.0, 1.0, &[53, 60, 65, 69]),
        (4.0, 1.0, &[55, 59, 62, 67]),
        (5.5, 0.5, &[55, 59, 62]),
        (6.0, 1.5, &[48, 55, 60, 64]),
    ] {
        chord(&mut country_s, ch, beat, dur, 92);
    }
    items.push(LoopItem {
        id: "keys-country-strum",
        name: "Country Acoustic Strum",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 112,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::AcousticPluck,
            notes: country_s,
        },
    });

    items.push(LoopItem {
        id: "keys-ambient-felt",
        name: "Ambient Felt Piano",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 72,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SoftKeys,
            notes: vec![
                n(60, 0.0, 1.9, 78),
                n(67, 1.0, 1.8, 74),
                n(64, 2.0, 1.9, 76),
                n(72, 3.0, 1.8, 72),
                n(65, 4.0, 1.9, 78),
                n(69, 5.0, 1.8, 74),
                n(67, 6.0, 1.9, 76),
            ],
        },
    });

    let mut clav = Vec::new();
    for &(beat, ch) in &[
        (0.0, [60u8, 64, 67]),
        (0.75, [60, 64, 67]),
        (1.75, [62, 65, 69]),
        (3.0, [60, 64, 67]),
        (4.0, [57, 60, 64]),
        (4.75, [57, 60, 64]),
        (6.25, [55, 59, 62]),
        (7.5, [60, 64, 67]),
    ] {
        chord(&mut clav, &ch, beat, 0.35, 102);
    }
    items.push(LoopItem {
        id: "keys-funk-clav",
        name: "Funk Clav Stabs",
        category: LoopCategory::Keys,
        bars: 2,
        native_bpm: 106,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::ElectricPiano,
            notes: clav,
        },
    });

    // ---- Second Doubling: Melody (+10 -> 20 total) ------------------------------------
    items.push(LoopItem {
        id: "melody-trap-flute",
        name: "Trap Flute Hook",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 140,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPad,
            notes: vec![
                n(72, 0.0, 1.0, 96),
                n(75, 1.0, 0.5, 92),
                n(74, 1.5, 1.5, 94),
                n(72, 4.0, 1.0, 96),
                n(79, 5.0, 0.75, 100),
                n(75, 6.0, 1.5, 92),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-afrobeat-marimba",
        name: "Afrobeat Marimba",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 104,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::AcousticPluck,
            notes: vec![
                n(72, 0.0, 0.5, 100),
                n(76, 0.75, 0.5, 94),
                n(79, 1.5, 0.5, 98),
                n(76, 2.25, 0.5, 92),
                n(74, 3.0, 0.75, 96),
                n(72, 4.0, 0.5, 100),
                n(74, 4.75, 0.5, 94),
                n(76, 5.5, 0.75, 98),
                n(72, 6.5, 1.0, 96),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-disco-strings",
        name: "Disco String Riff",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 122,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Strings,
            notes: vec![
                n(72, 0.0, 0.5, 104),
                n(74, 0.5, 0.5, 98),
                n(76, 1.0, 1.0, 106),
                n(79, 2.0, 1.5, 108),
                n(76, 4.0, 0.5, 102),
                n(74, 4.5, 0.5, 98),
                n(72, 5.0, 2.5, 104),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-house-pluck",
        name: "House Pluck Lead",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 124,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::AcousticPluck,
            notes: [72, 76, 79, 76, 72, 76, 81, 79, 74, 77, 81, 77, 74, 79, 76, 72]
                .iter()
                .enumerate()
                .map(|(i, &p)| n(p, i as f64 * 0.5, 0.38, 100))
                .collect(),
        },
    });

    items.push(LoopItem {
        id: "melody-blues-lick",
        name: "Blues Pentatonic Lick",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 96,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::ElectricPiano,
            notes: vec![
                n(67, 0.0, 0.75, 98),
                n(70, 0.75, 0.75, 94),
                n(72, 1.5, 1.0, 102),
                n(75, 2.75, 0.5, 96),
                n(74, 3.25, 0.75, 94),
                n(72, 4.5, 1.5, 100),
                n(67, 6.25, 1.25, 92),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-dreampop-guitar",
        name: "Dream Pop Guitar",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 112,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::AcousticPluck,
            notes: vec![
                n(76, 0.0, 0.9, 92),
                n(79, 1.0, 0.9, 90),
                n(83, 2.0, 1.8, 96),
                n(79, 4.0, 0.9, 92),
                n(76, 5.0, 0.9, 88),
                n(74, 6.0, 1.8, 90),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-tropical-arp",
        name: "Tropical Steel Arp",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 102,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SoftKeys,
            notes: [72, 76, 79, 84, 79, 76, 74, 77, 81, 84, 81, 77, 72, 76, 79, 74]
                .iter()
                .enumerate()
                .map(|(i, &p)| n(p, i as f64 * 0.5, 0.42, 94))
                .collect(),
        },
    });

    items.push(LoopItem {
        id: "melody-chiptune-run",
        name: "Chiptune Square Run",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 134,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::BrightLead,
            notes: [72, 76, 79, 84, 79, 84, 76, 79, 74, 77, 81, 86, 83, 79, 74, 72]
                .iter()
                .enumerate()
                .map(|(i, &p)| n(p, i as f64 * 0.5, 0.32, 104))
                .collect(),
        },
    });

    items.push(LoopItem {
        id: "melody-soul-horn",
        name: "Soul Horn Line",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 98,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Organ,
            notes: vec![
                n(67, 0.0, 0.5, 102),
                n(69, 0.5, 0.5, 98),
                n(72, 1.0, 1.5, 108),
                n(74, 3.0, 0.75, 102),
                n(72, 4.0, 1.75, 106),
                n(67, 6.0, 1.5, 98),
            ],
        },
    });

    items.push(LoopItem {
        id: "melody-cinematic-piano",
        name: "Cinematic Piano Theme",
        category: LoopCategory::Melody,
        bars: 2,
        native_bpm: 84,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPiano,
            notes: vec![
                n(72, 0.0, 1.5, 90),
                n(74, 1.5, 0.5, 84),
                n(76, 2.0, 1.75, 94),
                n(79, 4.0, 1.5, 96),
                n(76, 5.5, 0.5, 88),
                n(74, 6.0, 1.85, 90),
            ],
        },
    });

    // ---- Second Doubling: Pads (+9 -> 18 total) ---------------------------------------
    let mut lofi_tape = Vec::new();
    chord(&mut lofi_tape, &[60, 64, 67, 71], 0.0, 3.8, 76);
    chord(&mut lofi_tape, &[57, 60, 64, 69], 4.0, 3.8, 74);
    items.push(LoopItem {
        id: "pads-lofi-tape-warmth",
        name: "Lo-Fi Tape Warmth",
        category: LoopCategory::Pads,
        bars: 2,
        native_bpm: 78,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::ElectricPiano,
            notes: lofi_tape,
        },
    });

    let mut deep_sp = Vec::new();
    chord(&mut deep_sp, &[48, 55, 62, 67], 0.0, 7.8, 74);
    items.push(LoopItem {
        id: "pads-deep-space",
        name: "Deep Space Drone",
        category: LoopCategory::Pads,
        bars: 2,
        native_bpm: 70,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPad,
            notes: deep_sp,
        },
    });

    let mut trance_p = Vec::new();
    chord(&mut trance_p, &[57, 64, 69, 72], 0.0, 3.8, 90);
    chord(&mut trance_p, &[53, 60, 65, 69], 4.0, 3.8, 90);
    chord(&mut trance_p, &[48, 55, 60, 64], 8.0, 3.8, 92);
    chord(&mut trance_p, &[55, 62, 67, 71], 12.0, 3.8, 90);
    items.push(LoopItem {
        id: "pads-uplifting-trance",
        name: "Uplifting Trance Pad",
        category: LoopCategory::Pads,
        bars: 4,
        native_bpm: 134,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPad,
            notes: trance_p,
        },
    });

    let mut chamber_s = Vec::new();
    chord(&mut chamber_s, &[48, 60, 64, 67], 0.0, 3.8, 82);
    chord(&mut chamber_s, &[50, 57, 65, 69], 4.0, 3.8, 82);
    chord(&mut chamber_s, &[55, 59, 62, 67], 8.0, 3.8, 84);
    chord(&mut chamber_s, &[48, 60, 64, 72], 12.0, 3.8, 84);
    items.push(LoopItem {
        id: "pads-chamber-strings",
        name: "Chamber Strings Quartet",
        category: LoopCategory::Pads,
        bars: 4,
        native_bpm: 96,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Strings,
            notes: chamber_s,
        },
    });

    let mut golden_r = Vec::new();
    chord(&mut golden_r, &[60, 64, 67, 71, 74], 0.0, 3.8, 78);
    chord(&mut golden_r, &[53, 57, 60, 64, 69], 4.0, 3.8, 78);
    items.push(LoopItem {
        id: "pads-golden-rhodes",
        name: "Golden Hour Rhodes Pad",
        category: LoopCategory::Pads,
        bars: 2,
        native_bpm: 90,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::ElectricPiano,
            notes: golden_r,
        },
    });

    let mut misty_f = Vec::new();
    chord(&mut misty_f, &[60, 67, 72, 74], 0.0, 7.8, 72);
    chord(&mut misty_f, &[57, 64, 71, 76], 8.0, 7.8, 72);
    items.push(LoopItem {
        id: "pads-misty-forest",
        name: "Misty Forest Air",
        category: LoopCategory::Pads,
        bars: 4,
        native_bpm: 82,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::WarmPad,
            notes: misty_f,
        },
    });

    let mut neosoul_b = Vec::new();
    chord(&mut neosoul_b, &[57, 60, 64, 67, 71], 0.0, 3.8, 80);
    chord(&mut neosoul_b, &[55, 59, 62, 65, 69], 4.0, 3.8, 80);
    items.push(LoopItem {
        id: "pads-neosoul-bed",
        name: "Neo-Soul Lush Bed",
        category: LoopCategory::Pads,
        bars: 2,
        native_bpm: 88,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::SoftKeys,
            notes: neosoul_b,
        },
    });

    let mut retro_b = Vec::new();
    chord(&mut retro_b, &[48, 60, 63, 67], 0.0, 7.8, 86);
    chord(&mut retro_b, &[56, 63, 68, 72], 8.0, 7.8, 86);
    items.push(LoopItem {
        id: "pads-retro-brass",
        name: "Retro Analog Brass",
        category: LoopCategory::Pads,
        bars: 4,
        native_bpm: 118,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Strings,
            notes: retro_b,
        },
    });

    let mut dawn_c = Vec::new();
    chord(&mut dawn_c, &[60, 64, 67, 72], 0.0, 7.8, 78);
    chord(&mut dawn_c, &[55, 62, 67, 71], 8.0, 7.8, 78);
    items.push(LoopItem {
        id: "pads-dawn-choir",
        name: "Dawn Choir Wash",
        category: LoopCategory::Pads,
        bars: 4,
        native_bpm: 86,
        content: LoopContent::Notes {
            instrument: InstrumentPreset::Organ,
            notes: dawn_c,
        },
    });

    items
}

pub fn find_by_id(id: &str) -> Option<LoopItem> {
    library().into_iter().find(|l| l.id == id)
}
