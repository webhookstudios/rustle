//! Cross-platform real-time and offline audio engine for Rustle.

pub mod drums;
pub mod engine;
pub mod export;
pub mod fx;
pub mod midi_in;
pub mod render;
pub mod stretch;
pub mod synth;

pub use engine::{AudioEngine, EngineSnapshot, RecordedTake};
pub use export::{
    ExportFormat, ExportLoudness, ExportRange, export_audio, export_audio_with_loudness,
    export_stems,
};
pub use midi_in::{MidiEvent, MidiInputManager};
pub use render::SongRenderer;
