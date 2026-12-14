//! Core music model, built-in loops, starter templates, WAV/MIDI/SF2/project I/O, and undo history.

pub mod drummer;
pub mod history;
pub mod io_midi;
pub mod io_sf2;
pub mod io_wav;
pub mod loops;
pub mod model;
pub mod project;
pub mod templates;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
