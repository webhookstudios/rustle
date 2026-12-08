//! Song, track, clip, note, drum pattern, and audio asset data model.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

pub fn ensure_id_above(id: u64) {
    let mut cur = NEXT_ID.load(Ordering::Relaxed);
    while id >= cur {
        match NEXT_ID.compare_exchange_weak(cur, id + 1, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => break,
            Err(v) => cur = v,
        }
    }
}

pub const DRUM_ROWS: usize = 8;
pub const MAX_DRUM_STEPS: usize = 32;

pub const DRUM_VOICE_NAMES: [&str; DRUM_ROWS] = [
    "Kick",
    "Snare",
    "Clap",
    "Closed Hat",
    "Open Hat",
    "Tom",
    "Perc",
    "Crash",
];

pub const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

pub fn note_name(pitch: u8) -> String {
    let pc = (pitch % 12) as usize;
    let oct = (pitch as i32 / 12) - 1;
    format!("{}{}", NOTE_NAMES[pc], oct)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScaleKind {
    Major,
    Minor,
    PentatonicMajor,
    PentatonicMinor,
    Dorian,
    Mixolydian,
}

impl ScaleKind {
    pub const ALL: [Self; 6] = [
        Self::Major,
        Self::Minor,
        Self::PentatonicMajor,
        Self::PentatonicMinor,
        Self::Dorian,
        Self::Mixolydian,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Major => "Major",
            Self::Minor => "Minor",
            Self::PentatonicMajor => "Major Pentatonic",
            Self::PentatonicMinor => "Minor Pentatonic",
            Self::Dorian => "Dorian",
            Self::Mixolydian => "Mixolydian",
        }
    }

    pub fn intervals(self) -> &'static [u8] {
        match self {
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Self::PentatonicMajor => &[0, 2, 4, 7, 9],
            Self::PentatonicMinor => &[0, 3, 5, 7, 10],
            Self::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Self::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
        }
    }

    pub fn contains(self, pitch: u8, root: u8) -> bool {
        let rel = (pitch + 12 - (root % 12)) % 12;
        self.intervals().contains(&rel)
    }

    /// Build a diatonic triad or 7th chord inside this scale starting near `base_pitch`.
    pub fn chord_pitches(self, root: u8, base_pitch: u8, seventh: bool) -> Vec<u8> {
        let intervals = self.intervals();
        let root_pc = (root % 12) as i32;
        // Snap base_pitch to the nearest note in the scale.
        let mut best_pitch = base_pitch as i32;
        let mut best_dist = 99;
        for cand in (base_pitch as i32 - 3)..=(base_pitch as i32 + 3) {
            let rel = ((cand - root_pc).rem_euclid(12)) as u8;
            if intervals.contains(&rel) {
                let d = (cand - base_pitch as i32).abs();
                if d < best_dist {
                    best_dist = d;
                    best_pitch = cand;
                }
            }
        }

        // Collect ascending scale notes over two octaves starting at best_pitch.
        let mut scale_up = Vec::new();
        for off in 0..=24 {
            let p = best_pitch + off;
            let rel = ((p - root_pc).rem_euclid(12)) as u8;
            if intervals.contains(&rel) {
                scale_up.push(p);
            }
        }
        let degrees: &[usize] = if seventh { &[0, 2, 4, 6] } else { &[0, 2, 4] };
        degrees
            .iter()
            .filter_map(|&deg| scale_up.get(deg).copied())
            .map(|p| p.clamp(24, 96) as u8)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackKind {
    Drums,
    Instrument,
    Audio,
}

impl TrackKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Drums => "Drums",
            Self::Instrument => "Instrument",
            Self::Audio => "Audio",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstrumentPreset {
    SoftKeys,
    ElectricPiano,
    WarmPiano,
    SubBass,
    PluckBass,
    WarmPad,
    BrightLead,
    AcousticPluck,
    Organ,
    Strings,
}

impl InstrumentPreset {
    pub const ALL: [Self; 10] = [
        Self::SoftKeys,
        Self::ElectricPiano,
        Self::WarmPiano,
        Self::SubBass,
        Self::PluckBass,
        Self::WarmPad,
        Self::BrightLead,
        Self::AcousticPluck,
        Self::Organ,
        Self::Strings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::SoftKeys => "Soft Keys",
            Self::ElectricPiano => "Electric Piano",
            Self::WarmPiano => "Warm Piano",
            Self::SubBass => "Sub Bass",
            Self::PluckBass => "Pluck Bass",
            Self::WarmPad => "Warm Pad",
            Self::BrightLead => "Bright Lead",
            Self::AcousticPluck => "Acoustic Pluck",
            Self::Organ => "Drawbar Organ",
            Self::Strings => "Warm Strings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrumKit {
    AcousticKit,
    Warm808,
    LoFiKit,
    ElectronicKit,
}

impl DrumKit {
    pub const ALL: [Self; 4] = [
        Self::AcousticKit,
        Self::Warm808,
        Self::LoFiKit,
        Self::ElectronicKit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AcousticKit => "Acoustic Kit",
            Self::Warm808 => "Warm 808",
            Self::LoFiKit => "Lo-Fi Dusty",
            Self::ElectronicKit => "Electronic",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DelaySubdiv {
    Eighth,
    DottedEighth,
    Quarter,
}

impl DelaySubdiv {
    pub const ALL: [Self; 3] = [Self::Eighth, Self::DottedEighth, Self::Quarter];

    pub fn label(self) -> &'static str {
        match self {
            Self::Eighth => "1/8",
            Self::DottedEighth => "1/8.",
            Self::Quarter => "1/4",
        }
    }

    pub fn beats(self) -> f64 {
        match self {
            Self::Eighth => 0.5,
            Self::DottedEighth => 0.75,
            Self::Quarter => 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackFx {
    pub tone: f32,
    pub resonance: f32,
    pub attack: f32,
    pub release: f32,
    pub drive: f32,
    pub reverb_send: f32,
    pub delay_send: f32,
    pub delay_subdiv: DelaySubdiv,
    pub eq_low: f32,
    pub eq_mid: f32,
    pub eq_high: f32,
    pub chorus: f32,
    pub compressor: f32,
    pub tape_lofi: f32,
}

impl Default for TrackFx {
    fn default() -> Self {
        Self {
            tone: 0.72,
            resonance: 0.16,
            attack: 0.08,
            release: 0.32,
            drive: 0.08,
            reverb_send: 0.22,
            delay_send: 0.0,
            delay_subdiv: DelaySubdiv::DottedEighth,
            eq_low: 0.0,
            eq_mid: 0.0,
            eq_high: 0.0,
            chorus: 0.0,
            compressor: 0.0,
            tape_lofi: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomationParam {
    #[default]
    Volume,
    Pan,
    Tone,
    Reverb,
}

impl AutomationParam {
    pub const ALL: [Self; 4] = [Self::Volume, Self::Pan, Self::Tone, Self::Reverb];

    pub fn label(self) -> &'static str {
        match self {
            Self::Volume => "Volume",
            Self::Pan => "Pan",
            Self::Tone => "Brightness",
            Self::Reverb => "Reverb",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutomationPoint {
    pub beat: f64,
    pub value: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutomationLane {
    pub param: AutomationParam,
    pub enabled: bool,
    pub points: Vec<AutomationPoint>,
}

impl AutomationLane {
    pub fn new(param: AutomationParam) -> Self {
        Self {
            param,
            enabled: true,
            points: Vec::new(),
        }
    }

    pub fn sample_at(&self, beat: f64) -> Option<f32> {
        if !self.enabled || self.points.is_empty() {
            return None;
        }
        if self.points.len() == 1 || beat <= self.points[0].beat {
            return Some(self.points[0].value.clamp(0.0, 1.0));
        }
        let last = &self.points[self.points.len() - 1];
        if beat >= last.beat {
            return Some(last.value.clamp(0.0, 1.0));
        }
        for w in self.points.windows(2) {
            let a = &w[0];
            let b = &w[1];
            if beat >= a.beat && beat <= b.beat {
                let span = (b.beat - a.beat).max(1e-6);
                let t = ((beat - a.beat) / span) as f32;
                return Some((a.value + (b.value - a.value) * t).clamp(0.0, 1.0));
            }
        }
        Some(last.value.clamp(0.0, 1.0))
    }

    pub fn upsert_point(&mut self, beat: f64, value: f32) {
        let beat = beat.max(0.0);
        let value = value.clamp(0.0, 1.0);
        self.enabled = true;
        if let Some(p) = self.points.iter_mut().find(|p| (p.beat - beat).abs() < 0.08) {
            p.beat = beat;
            p.value = value;
        } else {
            self.points.push(AutomationPoint { beat, value });
        }
        self.points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sf2Zone {
    pub name: String,
    pub sample_rate: u32,
    pub root_key: u8,
    pub loop_start: u32,
    pub loop_end: u32,
    pub looped: bool,
    pub samples: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sf2PresetZone {
    pub zone_index: usize,
    pub key_low: u8,
    pub key_high: u8,
    pub vel_low: u8,
    pub vel_high: u8,
    pub root_key_override: Option<u8>,
    pub tune_cents: i32,
    pub looped_override: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sf2Preset {
    pub name: String,
    pub bank: u16,
    pub program: u16,
    pub regions: Vec<Sf2PresetZone>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundFontBank {
    pub id: u64,
    pub name: String,
    pub path: Option<String>,
    pub zones: Vec<Sf2Zone>,
    pub presets: Vec<Sf2Preset>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MidiNote {
    pub id: u64,
    pub pitch: u8,
    pub start_beat: f64,
    pub duration_beats: f64,
    pub velocity: u8,
}

impl MidiNote {
    pub fn new(pitch: u8, start_beat: f64, duration_beats: f64, velocity: u8) -> Self {
        Self {
            id: next_id(),
            pitch: pitch.clamp(24, 96),
            start_beat: start_beat.max(0.0),
            duration_beats: duration_beats.max(0.0625),
            velocity: velocity.clamp(1, 127),
        }
    }
}

fn default_one() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SectionMarker {
    pub id: u64,
    pub name: String,
    pub beat: f64,
    pub color_index: usize,
}

impl SectionMarker {
    pub fn new(name: impl Into<String>, beat: f64, color_index: usize) -> Self {
        Self {
            id: next_id(),
            name: name.into(),
            beat: beat.max(0.0),
            color_index,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClipContent {
    DrumPattern {
        steps_per_bar: u8,
        rows: Box<[[u8; MAX_DRUM_STEPS]; DRUM_ROWS]>,
    },
    MidiNotes {
        pattern_beats: f64,
        notes: Vec<MidiNote>,
    },
    AudioClip {
        asset_id: u64,
        trim_start_secs: f64,
        gain: f32,
        fade_in_secs: f64,
        fade_out_secs: f64,
        #[serde(default)]
        reversed: bool,
        #[serde(default = "default_one")]
        playback_rate: f32,
        #[serde(default)]
        pitch_semitones: f32,
        #[serde(default = "default_true")]
        preserve_pitch: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: u64,
    pub name: String,
    pub start_beat: f64,
    pub length_beats: f64,
    pub loop_content: bool,
    pub content: ClipContent,
}

impl Clip {
    pub fn end_beat(&self) -> f64 {
        self.start_beat + self.length_beats
    }

    pub fn quantize(&mut self, grid_beats: f64) {
        if grid_beats <= 0.0 {
            return;
        }
        if let ClipContent::MidiNotes { notes, .. } = &mut self.content {
            for n in notes {
                n.start_beat = ((n.start_beat / grid_beats).round() * grid_beats).max(0.0);
                n.duration_beats = (n.duration_beats / grid_beats).round().max(1.0) * grid_beats;
            }
        }
    }

    pub fn new_drum_clip(name: impl Into<String>, start_beat: f64, length_beats: f64) -> Self {
        Self {
            id: next_id(),
            name: name.into(),
            start_beat: start_beat.max(0.0),
            length_beats: length_beats.max(1.0),
            loop_content: true,
            content: ClipContent::DrumPattern {
                steps_per_bar: 16,
                rows: Box::new([[0; MAX_DRUM_STEPS]; DRUM_ROWS]),
            },
        }
    }

    pub fn new_midi_clip(name: impl Into<String>, start_beat: f64, length_beats: f64) -> Self {
        let len = length_beats.max(1.0);
        Self {
            id: next_id(),
            name: name.into(),
            start_beat: start_beat.max(0.0),
            length_beats: len,
            loop_content: true,
            content: ClipContent::MidiNotes {
                pattern_beats: len.min(8.0),
                notes: Vec::new(),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub id: u64,
    pub name: String,
    pub kind: TrackKind,
    pub color_index: usize,
    pub instrument: InstrumentPreset,
    pub drum_kit: DrumKit,
    pub volume: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub armed: bool,
    pub fx: TrackFx,
    pub clips: Vec<Clip>,
    pub automation: Vec<AutomationLane>,
    pub show_automation: bool,
    pub active_automation: AutomationParam,
    pub soundfont_id: Option<u64>,
    pub soundfont_zone: Option<usize>,
    #[serde(default)]
    pub soundfont_preset: Option<usize>,
    #[serde(default)]
    pub custom_drum_samples: BTreeMap<usize, u64>,
}

impl Default for Track {
    fn default() -> Self {
        Self::new("Track", TrackKind::Instrument, 0)
    }
}

impl Track {
    pub fn new(name: impl Into<String>, kind: TrackKind, color_index: usize) -> Self {
        let mut fx = TrackFx::default();
        if kind == TrackKind::Drums {
            fx.reverb_send = 0.12;
            fx.tone = 0.85;
        } else if kind == TrackKind::Audio {
            fx.reverb_send = 0.18;
        }
        Self {
            id: next_id(),
            name: name.into(),
            kind,
            color_index,
            instrument: InstrumentPreset::SoftKeys,
            drum_kit: DrumKit::Warm808,
            volume: 0.8,
            pan: 0.0,
            mute: false,
            solo: false,
            armed: false,
            fx,
            clips: Vec::new(),
            automation: Vec::new(),
            show_automation: false,
            active_automation: AutomationParam::Volume,
            soundfont_id: None,
            soundfont_zone: None,
            soundfont_preset: None,
            custom_drum_samples: BTreeMap::new(),
        }
    }

    pub fn automation_value(&self, param: AutomationParam, beat: f64) -> Option<f32> {
        self.automation
            .iter()
            .find(|l| l.param == param)
            .and_then(|l| l.sample_at(beat))
    }

    pub fn lane_mut(&mut self, param: AutomationParam) -> &mut AutomationLane {
        if let Some(pos) = self.automation.iter().position(|l| l.param == param) {
            return &mut self.automation[pos];
        }
        self.automation.push(AutomationLane::new(param));
        let last = self.automation.len() - 1;
        &mut self.automation[last]
    }

    pub fn preset_label(&self) -> &'static str {
        match self.kind {
            TrackKind::Drums => self.drum_kit.label(),
            TrackKind::Instrument => self.instrument.label(),
            TrackKind::Audio => "Audio / Mic",
        }
    }

    pub fn find_clip(&self, id: u64) -> Option<&Clip> {
        self.clips.iter().find(|c| c.id == id)
    }

    pub fn find_clip_mut(&mut self, id: u64) -> Option<&mut Clip> {
        self.clips.iter_mut().find(|c| c.id == id)
    }

    pub fn duplicate_clip(&mut self, clip_id: u64) -> Option<u64> {
        let idx = self.clips.iter().position(|c| c.id == clip_id)?;
        let mut copy = self.clips[idx].clone();
        copy.id = next_id();
        copy.start_beat = self.clips[idx].end_beat();
        if let ClipContent::MidiNotes { notes, .. } = &mut copy.content {
            for n in notes {
                n.id = next_id();
            }
        }
        let new_id = copy.id;
        self.clips.push(copy);
        self.sort_clips();
        Some(new_id)
    }

    pub fn split_clip_at(&mut self, clip_id: u64, beat: f64) -> Option<u64> {
        let idx = self.clips.iter().position(|c| c.id == clip_id)?;
        let orig = self.clips[idx].clone();
        if beat <= orig.start_beat + 0.125 || beat >= orig.end_beat() - 0.125 {
            return None;
        }
        let left_len = beat - orig.start_beat;
        let right_len = orig.end_beat() - beat;

        let mut left = orig.clone();
        left.length_beats = left_len;

        let mut right = orig;
        right.id = next_id();
        right.start_beat = beat;
        right.length_beats = right_len;
        right.name = format!("{} (2)", right.name);

        match (&mut left.content, &mut right.content) {
            (
                ClipContent::MidiNotes { notes: l_notes, pattern_beats: l_pat },
                ClipContent::MidiNotes { notes: r_notes, pattern_beats: r_pat },
            ) => {
                // Keep notes falling inside each split half.
                let l_filtered: Vec<MidiNote> = l_notes
                    .iter()
                    .filter(|n| n.start_beat < left_len)
                    .map(|n| {
                        let mut c = n.clone();
                        c.duration_beats = c.duration_beats.min(left_len - c.start_beat).max(0.0625);
                        c
                    })
                    .collect();
                let r_filtered: Vec<MidiNote> = r_notes
                    .iter()
                    .filter(|n| n.start_beat + n.duration_beats > left_len)
                    .map(|n| {
                        let mut c = n.clone();
                        c.id = next_id();
                        let s = (c.start_beat - left_len).max(0.0);
                        let end = (c.start_beat + c.duration_beats - left_len).min(right_len);
                        c.start_beat = s;
                        c.duration_beats = (end - s).max(0.0625);
                        c
                    })
                    .collect();
                *l_notes = l_filtered;
                *l_pat = (*l_pat).min(left_len).max(1.0);
                *r_notes = r_filtered;
                *r_pat = (*r_pat).min(right_len).max(1.0);
            }
            (
                ClipContent::AudioClip { .. },
                ClipContent::AudioClip { trim_start_secs, .. },
            ) => {
                // Caller adjusts trim_start_secs if BPM is known, or via Song::split_clip_at.
                let _ = trim_start_secs;
            }
            _ => {}
        }

        let new_id = right.id;
        self.clips[idx] = left;
        self.clips.push(right);
        self.sort_clips();
        Some(new_id)
    }

    pub fn sort_clips(&mut self) {
        self.clips.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
    }
}

/// Decoded interleaved stereo audio stored in memory for playback and waveform preview.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioAsset {
    pub id: u64,
    pub name: String,
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved stereo samples (length = frames * 2).
    pub samples: Vec<f32>,
    /// Downsampled amplitude peaks in [0.0, 1.0] for fast waveform rendering.
    pub peaks: Vec<f32>,
}

impl AudioAsset {
    pub fn from_stereo(name: impl Into<String>, sample_rate: u32, samples: Vec<f32>) -> Self {
        let peaks = compute_peaks(&samples, 2, 240);
        Self {
            id: next_id(),
            name: name.into(),
            sample_rate: sample_rate.max(8000),
            channels: 2,
            samples,
            peaks,
        }
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }

    pub fn duration_secs(&self) -> f64 {
        self.frames() as f64 / self.sample_rate.max(1) as f64
    }

    pub fn fit_rate_to_beats(&self, target_beats: f64, seconds_per_beat: f64) -> f32 {
        let target_secs = target_beats.max(0.25) * seconds_per_beat.max(0.05);
        ((self.duration_secs() / target_secs) as f32).clamp(0.25, 4.0)
    }

    pub fn normalize(&mut self) {
        let peak = self.samples.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        if peak > 1e-5 {
            let scale = 0.95 / peak;
            for s in &mut self.samples {
                *s *= scale;
            }
            self.peaks = compute_peaks(&self.samples, 2, 240);
        }
    }

    /// Chop this audio asset into `count` drum-pad slices using transient onset detection
    /// with even fallback spacing and gentle anti-click edge ramps.
    pub fn slice_into_pads(&self, count: usize) -> Vec<AudioAsset> {
        let n = count.clamp(1, 16);
        let frames = self.frames();
        if frames < 16 {
            return Vec::new();
        }
        let sr = self.sample_rate.max(8000);
        let win = ((sr as f64 * 0.010) as usize).clamp(32, frames.max(32));
        let num_wins = frames.div_ceil(win);
        let mut rms = Vec::with_capacity(num_wins);
        for w in 0..num_wins {
            let s = w * win;
            let e = ((w + 1) * win).min(frames);
            let mut acc = 0.0f32;
            for f in s..e {
                let l = self.samples[f * 2];
                let r = self.samples[f * 2 + 1];
                acc += 0.5 * (l * l + r * r);
            }
            rms.push((acc / (e - s).max(1) as f32).sqrt());
        }

        let min_gap = (frames / (n * 2).max(2)).max(win);
        let mut onset_scores: Vec<(usize, f32)> = Vec::new();
        for w in 1..rms.len() {
            let diff = rms[w] - rms[w - 1];
            if diff > 0.015 {
                onset_scores.push((w * win, diff));
            }
        }
        onset_scores.sort_by(|a, b| b.1.total_cmp(&a.1));

        let mut cuts: Vec<usize> = vec![0];
        for (pos, _) in onset_scores {
            if cuts.len() >= n {
                break;
            }
            if pos + min_gap <= frames && cuts.iter().all(|&c| pos.abs_diff(c) >= min_gap) {
                cuts.push(pos);
            }
        }
        cuts.sort_unstable();

        // Fill remaining cuts evenly across longest spans.
        while cuts.len() < n {
            let mut best_span = 0usize;
            let mut best_pos = frames / 2;
            let mut bounds = cuts.clone();
            bounds.push(frames);
            for w in bounds.windows(2) {
                let span = w[1].saturating_sub(w[0]);
                if span > best_span {
                    best_span = span;
                    best_pos = w[0] + span / 2;
                }
            }
            if best_span < 8 {
                break;
            }
            cuts.push(best_pos);
            cuts.sort_unstable();
        }
        cuts.push(frames);

        let fi = ((sr as f64 * 0.002) as usize).max(1);
        let fo = ((sr as f64 * 0.004) as usize).max(1);
        let mut slices = Vec::with_capacity(cuts.len().saturating_sub(1));
        for (i, w) in cuts.windows(2).enumerate() {
            let start = w[0];
            let end = w[1].max(start + 1).min(frames);
            let len = end - start;
            let mut pcm = Vec::with_capacity(len * 2);
            for f in 0..len {
                let src = start + f;
                let mut g = 1.0f32;
                if f < fi {
                    g *= f as f32 / fi as f32;
                }
                let rem = len.saturating_sub(1 + f);
                if rem < fo {
                    g *= rem as f32 / fo as f32;
                }
                pcm.push(self.samples[src * 2] * g);
                pcm.push(self.samples[src * 2 + 1] * g);
            }
            slices.push(AudioAsset::from_stereo(
                format!("{} #{}", self.name, i + 1),
                self.sample_rate,
                pcm,
            ));
        }
        slices
    }
}

pub fn compute_peaks(interleaved: &[f32], channels: usize, buckets: usize) -> Vec<f32> {
    let ch = channels.max(1);
    let frames = interleaved.len() / ch;
    if frames == 0 || buckets == 0 {
        return Vec::new();
    }
    let count = buckets.min(frames);
    let mut out = Vec::with_capacity(count);
    for b in 0..count {
        let start = b * frames / count;
        let end = ((b + 1) * frames / count).max(start + 1).min(frames);
        let mut peak = 0.0f32;
        for f in start..end {
            let mut m = 0.0f32;
            for c in 0..ch {
                m = m.max(interleaved[f * ch + c].abs());
            }
            peak = peak.max(m);
        }
        out.push(peak.min(1.0));
    }
    out
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Song {
    pub title: String,
    pub bpm: f32,
    pub time_sig_num: u8,
    pub time_sig_den: u8,
    pub key_root: u8,
    pub scale: ScaleKind,
    pub swing: f32,
    pub loop_enabled: bool,
    pub loop_start_beat: f64,
    pub loop_end_beat: f64,
    pub master_volume: f32,
    pub master_reverb: f32,
    #[serde(default)]
    pub master_glue: bool,
    #[serde(default = "default_true")]
    pub master_limiter: bool,
    pub tracks: Vec<Track>,
    pub audio_pool: BTreeMap<u64, AudioAsset>,
    #[serde(skip)]
    pub soundfonts: BTreeMap<u64, SoundFontBank>,
    pub soundfont_paths: BTreeMap<u64, String>,
    #[serde(default)]
    pub markers: Vec<SectionMarker>,
}

impl Default for Song {
    fn default() -> Self {
        Self {
            title: "Untitled Song".to_string(),
            bpm: 92.0,
            time_sig_num: 4,
            time_sig_den: 4,
            key_root: 0,
            scale: ScaleKind::Major,
            swing: 0.0,
            loop_enabled: true,
            loop_start_beat: 0.0,
            loop_end_beat: 16.0,
            master_volume: 0.85,
            master_reverb: 0.28,
            master_glue: false,
            master_limiter: true,
            tracks: Vec::new(),
            audio_pool: BTreeMap::new(),
            soundfonts: BTreeMap::new(),
            soundfont_paths: BTreeMap::new(),
            markers: Vec::new(),
        }
    }
}

impl Song {
    pub fn beats_per_bar(&self) -> f64 {
        (self.time_sig_num.max(1) as f64) * (4.0 / self.time_sig_den.max(1) as f64)
    }

    pub fn seconds_per_beat(&self) -> f64 {
        60.0 / self.bpm.clamp(40.0, 220.0) as f64
    }

    pub fn beat_to_secs(&self, beat: f64) -> f64 {
        beat.max(0.0) * self.seconds_per_beat()
    }

    pub fn secs_to_beat(&self, secs: f64) -> f64 {
        secs.max(0.0) / self.seconds_per_beat()
    }

    pub fn total_beats(&self) -> f64 {
        let min_bars = 8.0 * self.beats_per_bar();
        let mut max_end = min_bars;
        if self.loop_enabled {
            max_end = max_end.max(self.loop_end_beat);
        }
        for t in &self.tracks {
            for c in &t.clips {
                max_end = max_end.max(c.end_beat());
            }
        }
        max_end
    }

    pub fn has_any_solo(&self) -> bool {
        self.tracks.iter().any(|t| t.solo)
    }

    pub fn is_track_audible(&self, track: &Track) -> bool {
        if self.has_any_solo() {
            track.solo && !track.mute
        } else {
            !track.mute
        }
    }

    pub fn find_track(&self, id: u64) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn find_track_mut(&mut self, id: u64) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    pub fn split_clip_at(&mut self, track_id: u64, clip_id: u64, beat: f64) -> Option<u64> {
        let spb = self.seconds_per_beat();
        let track = self.find_track_mut(track_id)?;
        let idx = track.clips.iter().position(|c| c.id == clip_id)?;
        let orig_start = track.clips[idx].start_beat;
        let new_id = track.split_clip_at(clip_id, beat)?;
        let delta_secs = (beat - orig_start) * spb;
        if let Some(right) = track.find_clip_mut(new_id)
            && let ClipContent::AudioClip { trim_start_secs, .. } = &mut right.content
        {
            *trim_start_secs += delta_secs;
        }
        Some(new_id)
    }

    pub fn format_bar_beat(&self, beat: f64) -> String {
        let bpb = self.beats_per_bar().max(1.0);
        let beat = beat.max(0.0);
        let bar = (beat / bpb).floor() as u32 + 1;
        let rem = beat % bpb;
        let b = rem.floor() as u32 + 1;
        let sub = ((rem - rem.floor()) * 4.0).floor() as u32 + 1;
        format!("{bar}.{b}.{sub}")
    }

    pub fn format_time(&self, beat: f64) -> String {
        let secs = self.beat_to_secs(beat).max(0.0);
        let mins = (secs / 60.0).floor() as u32;
        let s = (secs % 60.0).floor() as u32;
        let tenths = ((secs * 10.0) as u32) % 10;
        format!("{mins:02}:{s:02}.{tenths}")
    }

    pub fn reseed_ids(&self) {
        for t in &self.tracks {
            ensure_id_above(t.id);
            for c in &t.clips {
                ensure_id_above(c.id);
                if let ClipContent::MidiNotes { notes, .. } = &c.content {
                    for n in notes {
                        ensure_id_above(n.id);
                    }
                }
            }
        }
        for id in self.audio_pool.keys() {
            ensure_id_above(*id);
        }
        for m in &self.markers {
            ensure_id_above(m.id);
        }
    }

    pub fn add_marker(&mut self, name: impl Into<String>, beat: f64, color_index: usize) -> u64 {
        let marker = SectionMarker::new(name, beat, color_index);
        let id = marker.id;
        self.markers.push(marker);
        self.markers.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        id
    }

    pub fn remove_marker(&mut self, id: u64) {
        self.markers.retain(|m| m.id != id);
    }

    pub fn section_span(&self, beat: f64) -> (f64, f64) {
        let mut sorted: Vec<&SectionMarker> = self.markers.iter().collect();
        sorted.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        if let Some(pos) = sorted.iter().rposition(|m| m.beat <= beat + 0.001) {
            let start = sorted[pos].beat;
            let end = sorted
                .get(pos + 1)
                .map(|m| m.beat)
                .unwrap_or_else(|| self.total_beats().max(start + self.beats_per_bar()));
            (start, end.max(start + 1.0))
        } else {
            let bpb = self.beats_per_bar();
            let start = (beat / bpb).floor().max(0.0) * bpb;
            (start, start + bpb * 2.0)
        }
    }
}
