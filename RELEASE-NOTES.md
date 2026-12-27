# Rustle 1.4.3

- **New: AppImage for Linux.** One file that runs without installing.

- **Easier to read in light themes:** the words on selected buttons and in text boxes now stand out.

## Installing

| System | File |
| --- | --- |
| Linux (Ubuntu 22.04 or newer) | `rustle_1.4.3_amd64.deb`, or `Rustle-1.4.3-linux-x86_64.AppImage` |
| Windows 10 and 11 | `Rustle-1.4.3-windows-setup.exe`, or the portable `.zip` |
| Mac | `Rustle-1.4.3-macos-universal.dmg` |

The Windows and Mac files aren't signed with a paid certificate. On Windows choose **More info**, then **Run anyway**. On a Mac, open the app once, then choose **Open Anyway** under System Settings › Privacy & Security.

# Rustle 1.4.1

Rustle now shares one theme with the other webhookstudios apps.

- **Apply to all apps:** the theme picker has a new switch, on by default. Pick a theme in any webhookstudios app and every app that follows it changes too, even ones that are already open. Turn it off and Rustle keeps its own look.
- **Grove's Appearance page** sets the theme for all your apps at once and shows which ones follow it. **Manage in Grove** opens it.
- **Themes fold away:** the themes sit under a header that shows the one you're using, like **Themes · Ember**, and stay closed until you open it.
- **Dark-only and light-only themes** now say so ("Ember is a dark theme") instead of showing System, Light and Dark buttons.
- Updating doesn't change your look: if Rustle had a theme of its own, it keeps it. An app you open for the first time starts in the theme you already picked.


# Rustle 1.4.0

- **Virtual Drummer**: adaptive section-aware drummer track (`Pop Studio`, `Indie Rock`, `Lo-Fi Chill`, `Hip-Hop`, `Electronic`, `Pocket Funk`) with an X/Y `Simple ↔ Complex` × `Soft ↔ Loud` groove pad, automatic turnaround fills, and `Follow song sections` dynamics
- **Amp, Pedalboard & Live Chromatic Tuner**: 5 guitar & bass amp/cabinet models (`Clean Twin`, `Warm Tweed`, `British Crunch`, `Modern Hi-Gain`, `Bass Rig`), Overdrive, 4-stage Phaser, tempo-synced Tremolo, Noise Gate, and a live YIN chromatic pitch tuner in the Sound panel
- **Vocal Pitch Correction**: key- and scale-locked `Vocal Tune` slider in the Audio Clip editor that snaps sung/monophonic notes smoothly into the current song key across playback and export
- **Live MIDI Arpeggiator & Expression**: tempo-synced chord arpeggiator (`Up`, `Down`, `Up/Down`, `Random`, `1/8`, `1/16`, `1/8T`, `1–2 Oct`) plus Sustain Pedal (`Tab` or MIDI CC64), Pitch Bend (`±2 st`), and Mod Wheel vibrato/brightness (`CC1`) across software & `.sf2` instruments
- **Arrangement Sections & Master Fade-Out**: drag section pills horizontally or use the section menu to duplicate, reorder, and ripple-delete song sections together with their clips & automation, plus a smooth `Master Fade Out` (`Off / 1B / 2B / 4B`) in Mixer, Sound, and Ruler
- **Clean mic picker, live recording waveform & responsive UI polish**: deduplicated ALSA/PipeWire microphone entries so each physical input appears once, draws the live microphone waveform onto the timeline clip while recording, and adds flow-wrapped toolbars, resizable side panels, bounded clip/piano-roll drawers, and narrow-window header/control responsiveness

# Rustle 1.3.1

- **Start screen (Home page)**: Rustle now opens to a Sedge Start screen where you can jump into starter song templates, start a blank studio, open files or drop projects/MIDI/audio straight in, browse recent projects, and return to an active studio session anytime from the header Home button
- **110 premade loops & working audio preview**: doubled the built-in loop library in every category (`30` Drums, `22` Bass, `20` Keys, `20` Melody, `18` Pads) and fixed loop card click handling so the Play/Stop button previews loops directly before dragging them in
- **Piano Roll fixes & note deletion**: fixed stuck sustained notes when clicking notes or piano keys (timed auto-releasing previews + full Stop silence), and added `Delete`/`Clear` toolbar buttons plus right-click, double-click, and `Del`/`Backspace` note removal
- **UI & Mixer polish**: fixed Mixer vertical channel strips, eliminated overlapping text/buttons across the Top Header bar, Track Headers, Keyboard bar, and `Start a Song` dialog, refined slider handle sizes and panel margins, optically centered a geometric Play/Pause button, and collapsed `Theme & appearance` inside the main menu by default

# Rustle 1.3.0

- **Full SoundFont (`.sf2`) preset picker**: parses `phdr`/`pbag`/`pgen`/`inst`/`ibag`/`igen` banks so large multi-instrument SoundFonts let you search and pick presets by bank/program with true key-range, velocity-range, tuning, and loop mapping
- **Cross-platform hardware MIDI keyboard input**: adds pure-Rust macOS CoreMIDI and Windows WinMM MIDI input backends alongside Linux ALSA sequencer support
- **Audio pitch-shifting & time-stretch**: transpose audio clips (`-12` to `+12` semitones) and toggle **Keep Pitch** for BPM-locked granular time-stretching
- **Slice audio to drum pads**: automatically chop any audio clip into 8 onset-detected drum pads on a new Drums track
- **Stem export & master bus processing**: bounce every audible track as an aligned `.wav` stem, pick export loudness (`Raw Mix`, `Peak -1 dB`, `Loud -14 LUFS`), and toggle Master **Glue** compression & ceiling **Limiter** in the Mixer and Sound panel

# Rustle 1.2.0

- **Arrangement section markers**: color-coded section pills (`Intro`, `Verse`, `Chorus`, `Bridge`, `Drop`) under the ruler to jump or `Shift+Click` to loop whole sections
- **Hardware MIDI keyboard support**: live USB MIDI keyboard input (Linux ALSA sequencer) directly from the playable Keyboard bar
- **Timeline fade handles & speed sync**: drag Fade In/Out handles right on audio clips, tune playback speed (`0.5x–2.0x`), or `Fit to Clip` to match tempo
- **Custom drum pad samples & beat patterns**: load your own `.wav`/audio sample onto any drum pad and drop instant starter beat patterns (`4-on-Floor`, `Hip-Hop`, `Breakbeat`, `Lo-Fi Swing`)
- **Interactive 3-band EQ curve & Quick Character**: drag Low, Mid, and High nodes visually in the Sound panel or pick one-click `Clean`, `Warm`, `Crisp`, `Dreamy`, and `Lo-Fi` presets
- **Sedge UI polish**: inline song renaming in the header bar, time signature picker, `Ctrl/Cmd+Scroll` timeline zoom, Recent Projects menu, and Quick Guide

# Rustle 1.1.0

- **Mixer console**: toggleable channel-strip mixer with per-track faders, meters, pan, sends, and master mix controls
- **Track automation lanes**: draw volume, pan, brightness, and reverb curves over time
- **SoundFont (`.sf2`) instruments**: load `.sf2` instrument banks alongside upgraded physical-string pluck & piano synths
- **Expanded effects rack**: Stereo Chorus, Track Compressor, and Lo-Fi Tape warmth
- **Piano roll velocity lane & multi-select**: drag velocity bars per note and `Ctrl/Cmd+C`/`V` copy-paste for clips and notes
- **Drag-and-drop loops & marquee selection**: drag loops straight onto any track and bar, or box-select multiple clips
- **Smart Chords**: play diatonic triads or 7th chords from a single key on the playable keyboard
- **Audio upgrades**: input device picker, live mic monitoring, Normalize, and Reverse
