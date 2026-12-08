# Rustle

**Make music with loops, beats and instruments.**

Rustle is a multi-track music studio for Windows, Mac, and Linux, built in pure Rust in the Sedge style of the webhookstudios app family.

## Features

- **Multi-track timeline** for Drums, Software Instruments, and Audio / Microphone tracks, with clip arranging, resizing, splitting, duplicating, fade in/out handles, arrangement section markers (`Intro`/`Verse`/`Chorus`/`Bridge`/`Drop`), automation lanes (Volume, Pan, Brightness, Reverb), marquee selection, copy/paste, `Ctrl/Cmd+Scroll` zoom, and cycle looping.
- **Drum step sequencer** with 8 percussion voices, 16- or 32-step patterns, velocity accents, 4 built-in kits (Acoustic, Warm 808, Lo-Fi Dusty, Electronic), starter beat patterns, custom per-pad audio sample loading, and **Slice-to-Pads** from audio clips.
- **Piano roll** with scale highlighting, clickable keys, drag-editable velocity lane, note drawing/moving/resizing, **Smart Chords**, and grid quantization.
- **10 built-in software instruments + SoundFont (`.sf2`) picker** with full bank/program search, key/velocity-range mapping, tuning, and loop support alongside Soft Keys, Electric Piano, Warm Piano, Sub Bass, Pluck Bass, Warm Pad, Bright Lead, Acoustic Pluck, Drawbar Organ, and Warm Strings.
- **Built-in loop library** with search, category tabs, live preview, drag-and-drop timeline placement, and automatic key transposition.
- **Playable keyboard & cross-platform MIDI input** via on-screen keys, computer keyboard (`A`–`P`, `Z`/`X` octave shift), and hardware USB MIDI keyboards on Linux (ALSA), macOS (CoreMIDI), and Windows (WinMM).
- **Live microphone recording & audio tools** with input device picker, live monitoring, audio import (WAV, MP3, FLAC, OGG, M4A), Normalize, Reverse, **Pitch Shift** (`-12` to `+12` semitones), and **BPM-locked pitch-preserving Time-Stretch**.
- **Mixing & sound shaping** with a toggleable channel-strip **Mixer**, interactive **3-band EQ curve**, Quick Character presets, Stereo Chorus, Track Compressor, Lo-Fi Tape warmth, Tempo Echo, Reverb, Groove Swing, and **Master Bus Glue & Limiter**.
- **Export & projects** directly to 16-bit WAV, 24-bit WAV, MP3 (with FFmpeg installed), Standard MIDI (`.mid`), aligned **per-track Stems**, and **Export Loudness** targets (`Raw Mix`, `Peak -1 dB`, `Loud -14 LUFS`), plus self-contained `.rustle` projects.
- **Sedge look** with all 12 themes, 10 accent colors, Light / Dark / System mode, Recent Projects menu, and Quick Guide.

See [RELEASE-NOTES.md](RELEASE-NOTES.md) for version history and [the installers workflow](.github/workflows/installers.yml) for cross-platform builds (`.deb`, macOS universal `.dmg`, and Windows installer / portable zip).

## Building

```sh
cargo test --workspace
cargo build --release -p rustle
```
