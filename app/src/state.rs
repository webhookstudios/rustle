//! Shared application state and deferred action model.

use std::collections::HashSet;
use std::path::PathBuf;

use rustle_audio::{EngineSnapshot, ExportFormat, ExportLoudness, ExportRange};
use rustle_core::history::History;
use rustle_core::loops::LoopCategory;
use rustle_core::model::{Clip, DrumKit, InstrumentPreset, MidiNote, Song, TrackKind};
use rustle_core::project::Settings;
use rustle_core::templates::TemplateId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Editor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    Templates,
    Export,
    Shortcuts,
    Guide,
    Legal,
    About,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArpMode {
    #[default]
    Off,
    Up,
    Down,
    UpDown,
    Random,
}

impl ArpMode {
    pub const ALL: [Self; 5] = [Self::Off, Self::Up, Self::Down, Self::UpDown, Self::Random];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Up => "Up",
            Self::Down => "Down",
            Self::UpDown => "Up/Dn",
            Self::Random => "Rand",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArpRate {
    #[default]
    Eighth,
    Sixteenth,
    Triplet,
}

impl ArpRate {
    pub fn label(self) -> &'static str {
        match self {
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
            Self::Triplet => "1/8T",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Eighth => Self::Sixteenth,
            Self::Sixteenth => Self::Triplet,
            Self::Triplet => Self::Eighth,
        }
    }

    pub fn beats(self) -> f64 {
        match self {
            Self::Eighth => 0.5,
            Self::Sixteenth => 0.25,
            Self::Triplet => 1.0 / 3.0,
        }
    }
}

#[derive(Clone, Debug)]
pub enum RecordSession {
    Audio {
        track_id: u64,
        start_beat: f64,
    },
    Midi {
        track_id: u64,
        clip_id: u64,
        start_beat: f64,
        /// (pitch, start_beat_relative_to_clip, velocity)
        open_notes: Vec<(u8, f64, u8)>,
    },
}

#[derive(Clone, Debug)]
pub enum AppAction {
    NewTemplate(TemplateId),
    OpenProjectDialog,
    OpenRecentProject(PathBuf),
    SaveProject,
    SaveProjectAs,
    ImportAudioFile(Option<u64>),
    ImportPaths(Vec<PathBuf>),
    LoadSoundFontDialog(u64),
    ClearSoundFont(u64),
    RunExport,
    RunStemExport,
    SliceAudioToPads {
        track_id: u64,
        clip_id: u64,
    },
    Undo,
    Redo,
    CopySelection,
    PasteAtPlayhead,
    PlayPause,
    Stop,
    Rewind,
    ToggleRecord,
    SeekBeat(f64),
    AddSectionMarker {
        beat: f64,
        name: String,
    },
    DeleteSectionMarker(u64),
    DuplicateSection(u64),
    MoveSection {
        marker_id: u64,
        delta: isize,
    },
    DeleteSectionAndContent(u64),
    AddTrack(TrackKind),
    AddDrummerTrack,
    RegenerateDrummer(u64),
    DeleteTrack(u64),
    DuplicateTrack(u64),
    SetTrackInstrument(u64, InstrumentPreset),
    SetTrackDrumKit(u64, DrumKit),
    AddLoop {
        loop_id: String,
    },
    DropLoopAt {
        loop_id: String,
        track_id: Option<u64>,
        start_beat: f64,
    },
    ToggleLoopAudition(String),
    CreateClip {
        track_id: u64,
        start_beat: f64,
    },
    DuplicateClip {
        track_id: u64,
        clip_id: u64,
    },
    SplitClipAtPlayhead {
        track_id: u64,
        clip_id: u64,
    },
    DeleteClip {
        track_id: u64,
        clip_id: u64,
    },
    ToggleClipLoop {
        track_id: u64,
        clip_id: u64,
    },
    QuantizeClip {
        track_id: u64,
        clip_id: u64,
    },
    NormalizeAudioClip {
        track_id: u64,
        clip_id: u64,
    },
    ToggleReverseAudioClip {
        track_id: u64,
        clip_id: u64,
    },
    FitAudioClipToBars {
        track_id: u64,
        clip_id: u64,
    },
    AuditionTrackDrum {
        track_id: u64,
        kit: DrumKit,
        voice: usize,
        velocity: u8,
    },
    LoadCustomDrumSample {
        track_id: u64,
        voice: usize,
    },
    ClearCustomDrumSample {
        track_id: u64,
        voice: usize,
    },
    LiveNoteOn {
        pitch: u8,
        velocity: u8,
    },
    LiveNoteOff {
        pitch: u8,
    },
    PreviewNote {
        pitch: u8,
        velocity: u8,
        duration_secs: f32,
    },
    DeleteSelectedNotes,
    ClearMidiClip {
        track_id: u64,
        clip_id: u64,
    },
    SelectInputDevice(Option<String>),
    SetInputMonitoring(bool),
    SetTunerEnabled(bool),
    SelectMidiDevice(Option<String>),
    RefreshMidiDevices,
    SetSustainPedal(bool),
    SetPitchBend(f32),
    SetModWheel(f32),
    SyncAudio,
    ToggleMixer,
    GoHome,
    ResumeStudio,
    OpenDialog(Dialog),
    CloseDialog,
    OpenUrl(String),
    ShowInFolder(PathBuf),
    Quit,
}

pub struct StudioState {
    pub screen: Screen,
    pub has_session: bool,
    pub song: Song,
    pub history: History<Song>,
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub project_path: Option<PathBuf>,
    pub dirty: bool,

    pub selected_track_id: Option<u64>,
    pub selected_clip_id: Option<u64>,
    pub selected_clips: HashSet<(u64, u64)>,
    pub clipboard_clips: Vec<(TrackKind, Clip)>,
    pub selected_notes: HashSet<u64>,
    pub clipboard_notes: Vec<MidiNote>,
    pub renaming_track: Option<(u64, String)>,
    pub renaming_song: Option<String>,
    pub editing_marker: Option<(u64, String)>,

    pub snap_beats: f64,
    pub px_per_beat: f32,
    pub timeline_scroll_x: f32,

    pub metronome: bool,
    pub count_in: bool,
    pub record_session: Option<RecordSession>,

    pub loop_search: String,
    pub loop_category: LoopCategory,
    pub dragging_loop_id: Option<String>,
    pub sf2_search: String,

    pub piano_octave: i32,
    pub play_velocity: u8,
    pub held_notes: HashSet<u8>,
    pub arp_mode: ArpMode,
    pub arp_rate: ArpRate,
    pub arp_octaves: u8,
    pub sustain_pedal: bool,
    pub pitch_bend: f32,
    pub mod_wheel: f32,
    pub tuner_enabled: bool,

    pub input_devices: Vec<String>,
    pub midi_devices: Vec<String>,
    pub selected_midi_device: Option<String>,

    pub dialog: Option<Dialog>,
    pub export_format: ExportFormat,
    pub export_range: ExportRange,
    pub export_loudness: ExportLoudness,
    pub exporting: bool,

    pub engine: EngineSnapshot,
    pub actions: Vec<AppAction>,
    /// Keeps Rustle in the shared Sedge look (webhookstudios/theme.json).
    pub follower: sedge_kit::shared::Follower,
}

impl StudioState {
    pub fn push_undo(&mut self, label: impl Into<String>) {
        self.history.push(label, self.song.clone());
        self.dirty = true;
    }

    pub fn select_track(&mut self, track_id: u64) {
        self.selected_track_id = Some(track_id);
        if let Some(tr) = self.song.find_track(track_id) {
            let keep = self
                .selected_clip_id
                .is_some_and(|cid| tr.clips.iter().any(|c| c.id == cid));
            if !keep {
                self.selected_clip_id = tr.clips.first().map(|c| c.id);
                self.selected_clips.clear();
                if let Some(cid) = self.selected_clip_id {
                    self.selected_clips.insert((track_id, cid));
                }
            }
        }
    }

    pub fn select_clip(&mut self, track_id: u64, clip_id: u64) {
        self.selected_track_id = Some(track_id);
        self.selected_clip_id = Some(clip_id);
        self.selected_clips.clear();
        self.selected_clips.insert((track_id, clip_id));
        self.selected_notes.clear();
        self.settings.show_editor = true;
    }

    pub fn toggle_clip_selection(&mut self, track_id: u64, clip_id: u64) {
        self.selected_track_id = Some(track_id);
        self.selected_clip_id = Some(clip_id);
        if !self.selected_clips.remove(&(track_id, clip_id)) {
            self.selected_clips.insert((track_id, clip_id));
        }
    }

    pub fn snap(&self, beat: f64) -> f64 {
        if self.snap_beats <= 0.0 {
            beat.max(0.0)
        } else {
            ((beat / self.snap_beats).round() * self.snap_beats).max(0.0)
        }
    }
}
