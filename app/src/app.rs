//! Main Rustle studio application: layout, actions, shortcuts, drag-and-drop, recording, toasts.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use egui::{Align2, CornerRadius, Key, KeyboardShortcut, Margin, Modifiers, RichText, Stroke, Ui, Vec2};
use rustle_audio::{
    AudioEngine, ExportFormat, ExportLoudness, export_audio_with_loudness, export_stems,
};
use rustle_core::drummer::{DrummerConfig, generate_drummer_clips};
use rustle_core::io_midi::import_midi_file;
use rustle_core::io_sf2::load_sf2_file;
use rustle_core::io_wav::{WavBitDepth, decode_audio_file};
use rustle_core::loops;
use rustle_core::model::{
    AudioAsset, Clip, ClipContent, DRUM_ROWS, MAX_DRUM_STEPS, MidiNote, Song, SoundFontBank, Track,
    TrackKind,
};
use rustle_core::project::{Settings, load_project, save_project};
use rustle_core::templates::{self, TemplateId};
use sedge_kit as kit;

use crate::dialogs;
use crate::editors;
use crate::header;
use crate::home;
use crate::inspector;
use crate::keyboard;
use crate::loops_panel;
use crate::mixer;
use crate::state::{AppAction, ArpMode, ArpRate, Dialog, RecordSession, Screen, StudioState};
use crate::timeline;

pub const APP_ID: &str = "io.github.webhookstudios.Rustle";

enum BgMsg {
    OpenedProject(PathBuf, Result<Song, String>),
    SavedProject(PathBuf, Result<(), String>),
    ImportedAudio(Option<u64>, Result<AudioAsset, String>),
    LoadedDrumSample(u64, usize, Result<AudioAsset, String>),
    ImportedMidi(Result<rustle_core::io_midi::ImportedMidi, String>),
    LoadedSoundFont(u64, Result<SoundFontBank, String>),
    ExportFinished(PathBuf, Result<(), String>),
    StemsFinished(PathBuf, Result<usize, String>),
    DevicesLoaded(Vec<String>, Vec<String>),
}

struct Toast {
    text: String,
    folder: Option<PathBuf>,
    until: Instant,
}

pub struct RustleApp {
    state: StudioState,
    audio: AudioEngine,
    look: (String, String, String, bool),
    icon: Option<egui::TextureHandle>,
    tx: Sender<BgMsg>,
    rx: Receiver<BgMsg>,
    toast: Option<Toast>,
    ctx: egui::Context,
    shot: Option<(PathBuf, Instant, bool)>,
    active_chords: BTreeMap<u8, Vec<u8>>,
    arp_notes: Vec<(u8, u8)>,
    arp_step: usize,
    arp_last_tick: Instant,
    arp_sounding: Option<u8>,
}

impl RustleApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_file: Option<PathBuf>) -> Self {
        kit::install_fonts(&cc.egui_ctx);
        let settings_path = Settings::config_path();
        let existed = settings_path.exists();
        let mut settings = Settings::load(&settings_path);
        let follower = kit::shared::Follower::new(
            "io.github.webhookstudios.Rustle",
            "Rustle",
            &mut settings.theme,
            &mut settings.scheme,
            &mut settings.accent,
            existed,
        );

        let mut song = templates::build(TemplateId::MorningLoop);
        let mut project_path = None;
        if let Some(p) = initial_file
            && let Ok(loaded) = load_project(&p)
        {
            song = loaded;
            settings.push_recent(&p);
            project_path = Some(p);
        }

        let mut selected_track_id = song.tracks.first().map(|t| t.id);
        let mut selected_clip_id = song
            .tracks
            .first()
            .and_then(|t| t.clips.first().map(|c| c.id));

        let mut initial_screen = Screen::Home;
        let mut has_session = project_path.is_some();
        if has_session {
            initial_screen = Screen::Editor;
        }
        if let Ok(view) = std::env::var("RUSTLE_SHOT_VIEW") {
            match view.as_str() {
                "home" => {
                    initial_screen = Screen::Home;
                }
                "timeline" => {
                    settings.show_mixer = false;
                    initial_screen = Screen::Editor;
                    has_session = true;
                }
                "mixer" => {
                    settings.show_mixer = true;
                    initial_screen = Screen::Editor;
                    has_session = true;
                }
                "keyboard" => {
                    settings.show_mixer = false;
                    settings.show_keyboard = true;
                    initial_screen = Screen::Editor;
                    has_session = true;
                }
                "audio" => {
                    song = templates::build(TemplateId::AcousticSketch);
                    let samples: Vec<f32> = (0..(44_100 * 2))
                        .flat_map(|i| {
                            let t = i as f32 / 44_100.0;
                            let v = (t * 440.0 * std::f32::consts::TAU).sin() * 0.45 * (t * 2.0).sin().abs();
                            [v, v]
                        })
                        .collect();
                    let asset = AudioAsset::from_stereo("Vocal Take", 44_100, samples);
                    let asset_id = asset.id;
                    song.audio_pool.insert(asset_id, asset);
                    if let Some(tr) = song.tracks.iter_mut().find(|t| t.kind == TrackKind::Audio) {
                        let clip = Clip {
                            id: rustle_core::model::next_id(),
                            name: "Vocal Take".to_string(),
                            start_beat: 0.0,
                            length_beats: 4.0,
                            loop_content: false,
                            content: ClipContent::AudioClip {
                                asset_id,
                                trim_start_secs: 0.0,
                                gain: 1.0,
                                fade_in_secs: 0.02,
                                fade_out_secs: 0.04,
                                reversed: false,
                                playback_rate: 1.0,
                                pitch_semitones: 0.0,
                                preserve_pitch: true,
                                pitch_correction: 0.0,
                            },
                        };
                        selected_track_id = Some(tr.id);
                        selected_clip_id = Some(clip.id);
                        tr.clips.push(clip);
                    }
                    settings.show_editor = true;
                    settings.show_mixer = false;
                    settings.show_keyboard = false;
                    initial_screen = Screen::Editor;
                    has_session = true;
                }
                "narrow-drums" => {
                    settings.show_loops = true;
                    settings.show_inspector = true;
                    settings.show_editor = true;
                    settings.show_mixer = false;
                    settings.show_keyboard = false;
                    initial_screen = Screen::Editor;
                    has_session = true;
                }
                _ => {}
            }
        }

        let mut audio = AudioEngine::new(song.clone());
        let input_devices = Vec::new();
        if let Some(pref) = &settings.preferred_input_device {
            let _ = audio.select_input_device(Some(pref));
        }
        audio.set_input_monitoring(settings.monitor_input);

        let midi_devices = Vec::new();
        if let Some(m_pref) = &settings.preferred_midi_device {
            let _ = audio.select_midi_input(Some(m_pref));
        }
        let selected_midi_device = audio.selected_midi_input();
        let (tx, rx) = channel();
        {
            let tx_dev = tx.clone();
            let ctx_dev = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let inputs = rustle_audio::engine::enumerate_input_devices();
                let midis = rustle_audio::MidiInputManager::new().list_ports();
                let _ = tx_dev.send(BgMsg::DevicesLoaded(inputs, midis));
                ctx_dev.request_repaint();
            });
        }

        let icon = image::load_from_memory(include_bytes!("../assets/rustle-256.png"))
            .ok()
            .map(|i| {
                let i = i.to_rgba8();
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [i.width() as usize, i.height() as usize],
                    i.as_raw(),
                );
                cc.egui_ctx
                    .load_texture("rustle-icon", img, egui::TextureOptions::LINEAR)
            });

        let shot = std::env::var_os("RUSTLE_SHOT").map(|p| (PathBuf::from(p), Instant::now(), false));

        let mut selected_clips = HashSet::new();
        if let (Some(tid), Some(cid)) = (selected_track_id, selected_clip_id) {
            selected_clips.insert((tid, cid));
        }

        let state = StudioState {
            screen: initial_screen,
            has_session,
            song,
            history: Default::default(),
            settings,
            settings_path,
            project_path,
            dirty: false,
            selected_track_id,
            selected_clip_id,
            selected_clips,
            clipboard_clips: Vec::new(),
            selected_notes: HashSet::new(),
            clipboard_notes: Vec::new(),
            renaming_track: None,
            renaming_song: None,
            editing_marker: None,
            snap_beats: 0.5,
            px_per_beat: 48.0,
            timeline_scroll_x: 0.0,
            metronome: false,
            count_in: false,
            record_session: None,
            loop_search: String::new(),
            loop_category: rustle_core::loops::LoopCategory::All,
            dragging_loop_id: None,
            sf2_search: String::new(),
            piano_octave: 4,
            play_velocity: 100,
            held_notes: Default::default(),
            arp_mode: ArpMode::Off,
            arp_rate: ArpRate::Eighth,
            arp_octaves: 1,
            sustain_pedal: false,
            pitch_bend: 0.0,
            mod_wheel: 0.0,
            tuner_enabled: false,
            input_devices,
            midi_devices,
            selected_midi_device,
            dialog: None,
            export_format: ExportFormat::Wav16,
            export_range: rustle_audio::ExportRange::WholeSong,
            export_loudness: ExportLoudness::RawMix,
            exporting: false,
            engine: audio.snapshot(),
            actions: Vec::new(),
            follower,
        };

        Self {
            state,
            audio,
            look: Default::default(),
            icon,
            tx,
            rx,
            toast: None,
            ctx: cc.egui_ctx.clone(),
            shot,
            active_chords: BTreeMap::new(),
            arp_notes: Vec::new(),
            arp_step: 0,
            arp_last_tick: Instant::now(),
            arp_sounding: None,
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.frame_start(&ctx);
        let p = kit::palette(&ctx);

        // Top Header Bar
        egui::Panel::top("rustle-header")
            .resizable(false)
            .min_size(48.0)
            .frame(
                egui::Frame::new()
                    .fill(p.header_bg)
                    .inner_margin(Margin::symmetric(12, 6))
                    .stroke(Stroke::new(1.0, p.line)),
            )
            .show(ui, |ui| header::draw(ui, &mut self.state, self.icon.as_ref()));

        if self.state.screen == Screen::Home {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(p.window_bg))
                .show(ui, |ui| {
                    home::draw(ui, &mut self.state, self.icon.as_ref());
                    if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                        let r = ui.max_rect().shrink(8.0);
                        ui.painter().rect_stroke(
                            r,
                            CornerRadius::same(14),
                            Stroke::new(3.0, p.accent),
                            egui::StrokeKind::Inside,
                        );
                    }
                });
        } else {
            // Left Loop Browser
            if self.state.settings.show_loops {
                egui::Panel::left("rustle-loops")
                    .resizable(true)
                    .default_size(256.0)
                    .min_size(204.0)
                    .max_size(340.0)
                    .frame(
                        egui::Frame::new()
                            .fill(p.sidebar_bg)
                            .inner_margin(Margin {
                                left: 14,
                                right: 12,
                                top: 10,
                                bottom: 10,
                            })
                            .stroke(Stroke::new(1.0, p.line)),
                    )
                    .show(ui, |ui| loops_panel::draw(ui, &mut self.state));
            }

            // Right Sound & Effects Inspector
            if self.state.settings.show_inspector {
                egui::Panel::right("rustle-inspector")
                    .resizable(true)
                    .default_size(274.0)
                    .min_size(226.0)
                    .max_size(360.0)
                    .frame(
                        egui::Frame::new()
                            .fill(p.sidebar_bg)
                            .inner_margin(Margin {
                                left: 16,
                                right: 14,
                                top: 10,
                                bottom: 10,
                            })
                            .stroke(Stroke::new(1.0, p.line)),
                    )
                    .show(ui, |ui| inspector::draw(ui, &mut self.state));
            }

            // Bottom On-Screen Keyboard (if open)
            if self.state.settings.show_keyboard {
                egui::Panel::bottom("rustle-keyboard")
                    .resizable(false)
                    .min_size(104.0)
                    .frame(
                        egui::Frame::new()
                            .fill(p.header_bg)
                            .inner_margin(Margin::symmetric(12, 8))
                            .stroke(Stroke::new(1.0, p.line)),
                    )
                    .show(ui, |ui| keyboard::draw(ui, &mut self.state));
            }

            // Bottom Clip Editor Drawer (if open and not in Mixer view)
            if self.state.settings.show_editor && !self.state.settings.show_mixer {
                egui::Panel::bottom("rustle-editor")
                    .resizable(true)
                    .default_size(256.0)
                    .min_size(170.0)
                    .max_size(380.0)
                    .frame(
                        egui::Frame::new()
                            .fill(p.card_bg)
                            .inner_margin(Margin::symmetric(12, 8))
                            .stroke(Stroke::new(1.0, p.line)),
                    )
                    .show(ui, |ui| editors::draw(ui, &mut self.state));
            }

            // Center Timeline or Mixer Console
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(p.view_bg))
                .show(ui, |ui| {
                    if self.state.settings.show_mixer {
                        mixer::draw(ui, &mut self.state);
                    } else {
                        timeline::draw(ui, &mut self.state);
                    }
                    if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                        let r = ui.max_rect().shrink(8.0);
                        ui.painter().rect_stroke(
                            r,
                            CornerRadius::same(14),
                            Stroke::new(3.0, p.accent),
                            egui::StrokeKind::Inside,
                        );
                    }
                });
        }

        if !ctx.input(|i| i.pointer.primary_down()) {
            self.state.dragging_loop_id = None;
        }

        dialogs::draw(&ctx, &mut self.state, self.icon.as_ref());
        self.toast_ui(&ctx);
        let st = &mut self.state;
        if kit::shared::overlays(&ctx, &mut st.follower, &mut st.settings.theme, &mut st.settings.scheme, &mut st.settings.accent).changed {
            st.settings.save(&st.settings_path);
        }
        self.apply_actions(&ctx);
        self.take_shot(&ctx);
    }

    pub fn on_exit(&mut self, ctx: &egui::Context) {
        self.audio.stop();
        if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
            let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            if !max && r.width() > 300.0 {
                self.state.settings.width = r.width();
                self.state.settings.height = r.height();
            }
        }
        if self.shot.is_none() {
            self.state.settings.save(&self.state.settings_path);
        }
    }

    fn frame_start(&mut self, ctx: &egui::Context) {
        let st = &mut self.state;
        if st.follower.poll(ctx, &mut st.settings.theme, &mut st.settings.scheme, &mut st.settings.accent) && self.shot.is_none() {
            st.settings.save(&st.settings_path);
        }
        let sys_dark = crate::desktop_dark()
            .unwrap_or_else(|| ctx.system_theme().map(|t| t == egui::Theme::Dark).unwrap_or(true));
        let look = (
            self.state.settings.theme.clone(),
            self.state.settings.scheme.clone(),
            self.state.settings.accent.clone(),
            sys_dark,
        );
        if look != self.look {
            let pal = kit::Palette::resolve(&look.0, &look.1, &look.2, look.3);
            kit::apply(ctx, &pal);
            self.look = look;
        }

        // Refresh audio engine snapshot and keep repainting smoothly during playback/audition/recording
        self.state.engine = self.audio.snapshot();
        if self.state.engine.playing
            || self.state.engine.auditioning_loop_id.is_some()
            || self.state.record_session.is_some()
            || self.state.tuner_enabled
            || (self.state.arp_mode != ArpMode::Off && !self.arp_notes.is_empty())
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        // Poll hardware MIDI keyboard input
        let midi_evs = self.audio.poll_midi_events();
        if !midi_evs.is_empty() {
            for ev in midi_evs {
                match ev {
                    rustle_audio::MidiEvent::NoteOn { pitch, velocity } => {
                        self.state.held_notes.insert(pitch);
                        self.state.actions.push(AppAction::LiveNoteOn { pitch, velocity });
                    }
                    rustle_audio::MidiEvent::NoteOff { pitch } => {
                        self.state.held_notes.remove(&pitch);
                        self.state.actions.push(AppAction::LiveNoteOff { pitch });
                    }
                    rustle_audio::MidiEvent::Sustain { down } => {
                        self.state.actions.push(AppAction::SetSustainPedal(down));
                    }
                    rustle_audio::MidiEvent::ModWheel { value } => {
                        self.state
                            .actions
                            .push(AppAction::SetModWheel(value as f32 / 127.0));
                    }
                    rustle_audio::MidiEvent::PitchBend { value } => {
                        self.state
                            .actions
                            .push(AppAction::SetPitchBend((value as f32 / 8192.0).clamp(-1.0, 1.0)));
                    }
                }
            }
            ctx.request_repaint();
        } else if self.state.selected_midi_device.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        self.tick_arpeggiator();

        // Handle dropped files
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        if !dropped.is_empty() {
            self.state.actions.push(AppAction::ImportPaths(dropped));
        }

        // Handle background thread results
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                BgMsg::OpenedProject(path, res) => match res {
                    Ok(song) => {
                        self.state.settings.push_recent(&path);
                        if self.shot.is_none() {
                            self.state.settings.save(&self.state.settings_path);
                        }
                        self.load_song(song, Some(path.clone()));
                        self.toast(
                            format!(
                                "Opened {}",
                                path.file_name().and_then(|s| s.to_str()).unwrap_or("song")
                            ),
                            None,
                        );
                    }
                    Err(e) => self.toast(e, None),
                },
                BgMsg::SavedProject(path, res) => match res {
                    Ok(()) => {
                        self.state.project_path = Some(path.clone());
                        self.state.dirty = false;
                        self.state.settings.push_recent(&path);
                        self.state.settings.save(&self.state.settings_path);
                        self.toast(
                            format!(
                                "Saved {}",
                                path.file_name().and_then(|s| s.to_str()).unwrap_or("project")
                            ),
                            path.parent().map(Path::to_path_buf),
                        );
                    }
                    Err(e) => self.toast(e, None),
                },
                BgMsg::ImportedAudio(target_tid, res) => match res {
                    Ok(asset) => {
                        if !self.state.has_session {
                            self.state.song = Song {
                                title: asset.name.clone(),
                                ..Default::default()
                            };
                            self.state.project_path = None;
                            self.state.history.clear();
                            self.state.selected_clips.clear();
                            self.state.selected_track_id = None;
                            self.state.selected_clip_id = None;
                            self.state.screen = Screen::Editor;
                            self.state.has_session = true;
                        }
                        self.place_imported_audio(target_tid, asset);
                    }
                    Err(e) => self.toast(e, None),
                },
                BgMsg::LoadedDrumSample(tid, voice, res) => match res {
                    Ok(asset) => {
                        self.state.push_undo("Load Custom Drum Sample");
                        let name = asset.name.clone();
                        let aid = asset.id;
                        self.state.song.audio_pool.insert(aid, asset);
                        if let Some(tr) = self.state.song.find_track_mut(tid) {
                            tr.custom_drum_samples.insert(voice, aid);
                        }
                        self.audio.sync_song(&self.state.song);
                        self.toast(format!("Loaded pad sample {name}"), None);
                    }
                    Err(e) => self.toast(e, None),
                },
                BgMsg::ImportedMidi(res) => match res {
                    Ok(imp) => {
                        if !self.state.has_session {
                            self.state.song = Song::default();
                            self.state.project_path = None;
                            self.state.history.clear();
                            self.state.selected_clips.clear();
                            self.state.selected_track_id = None;
                            self.state.selected_clip_id = None;
                        }
                        self.state.push_undo("Import MIDI");
                        if let Some(b) = imp.bpm {
                            self.state.song.bpm = b;
                        }
                        let mut first_new = None;
                        for mut tr in imp.tracks {
                            tr.color_index = self.state.song.tracks.len() % 8;
                            if first_new.is_none() {
                                first_new = Some(tr.id);
                            }
                            self.state.song.tracks.push(tr);
                        }
                        if let Some(tid) = first_new {
                            self.state.select_track(tid);
                        }
                        self.state.screen = Screen::Editor;
                        self.state.has_session = true;
                        self.audio.sync_song(&self.state.song);
                        self.toast("Imported MIDI tracks", None);
                    }
                    Err(e) => self.toast(e, None),
                },
                BgMsg::LoadedSoundFont(tid, res) => match res {
                    Ok(bank) => {
                        self.state.push_undo("Load SoundFont");
                        let name = bank.name.clone();
                        let preset_count = bank.presets.len();
                        let sf_id = bank.id;
                        if let Some(path) = &bank.path {
                            self.state.song.soundfont_paths.insert(sf_id, path.clone());
                        }
                        self.state.song.soundfonts.insert(sf_id, bank);
                        if let Some(tr) = self.state.song.find_track_mut(tid) {
                            tr.soundfont_id = Some(sf_id);
                            tr.soundfont_preset = (preset_count > 0).then_some(0);
                            tr.soundfont_zone = None;
                        }
                        self.state.sf2_search.clear();
                        self.audio.sync_song(&self.state.song);
                        if preset_count > 0 {
                            self.toast(
                                format!("Loaded SoundFont {name} ({preset_count} presets)"),
                                None,
                            );
                        } else {
                            self.toast(format!("Loaded SoundFont {name}"), None);
                        }
                    }
                    Err(e) => self.toast(e, None),
                },
                BgMsg::ExportFinished(path, res) => {
                    self.state.exporting = false;
                    match res {
                        Ok(()) => {
                            self.state.dialog = None;
                            self.toast(
                                format!(
                                    "Exported {}",
                                    path.file_name().and_then(|s| s.to_str()).unwrap_or("song")
                                ),
                                Some(path),
                            );
                        }
                        Err(e) => self.toast(e, None),
                    }
                }
                BgMsg::StemsFinished(dir, res) => {
                    self.state.exporting = false;
                    match res {
                        Ok(count) => {
                            self.state.dialog = None;
                            self.toast(format!("Exported {count} track stems"), Some(dir));
                        }
                        Err(e) => self.toast(e, None),
                    }
                }
                BgMsg::DevicesLoaded(inputs, midis) => {
                    self.state.input_devices = inputs;
                    self.state.midi_devices = midis;
                }
            }
        }

        if self.toast.as_ref().is_some_and(|t| Instant::now() > t.until) {
            self.toast = None;
        }
        if let Some(t) = &self.toast {
            ctx.request_repaint_after(t.until.saturating_duration_since(Instant::now()));
        }

        self.handle_keys(ctx);
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let cmd = Modifiers::COMMAND;
        let sc = |m, k| KeyboardShortcut::new(m, k);
        let wants_kb = ctx.egui_wants_keyboard_input();
        let in_editor = self.state.screen == Screen::Editor;

        let mut acts = Vec::new();
        ctx.input_mut(|i| {
            if i.consume_shortcut(&sc(cmd, Key::N)) {
                acts.push(AppAction::OpenDialog(Dialog::Templates));
            }
            if i.consume_shortcut(&sc(cmd, Key::O)) {
                acts.push(AppAction::OpenProjectDialog);
            }
            if in_editor && i.consume_shortcut(&sc(cmd, Key::S)) {
                acts.push(AppAction::SaveProject);
            }
            if in_editor && i.consume_shortcut(&sc(cmd, Key::E)) {
                acts.push(AppAction::OpenDialog(Dialog::Export));
            }
            if in_editor
                && (i.consume_shortcut(&sc(cmd | Modifiers::SHIFT, Key::Z))
                    || i.consume_shortcut(&sc(cmd, Key::Y)))
            {
                acts.push(AppAction::Redo);
            } else if in_editor && i.consume_shortcut(&sc(cmd, Key::Z)) {
                acts.push(AppAction::Undo);
            }
            if i.consume_shortcut(&sc(cmd, Key::Q)) {
                acts.push(AppAction::Quit);
            }
            if in_editor && !wants_kb {
                if i.consume_shortcut(&sc(cmd, Key::C)) {
                    acts.push(AppAction::CopySelection);
                }
                if i.consume_shortcut(&sc(cmd, Key::V)) {
                    acts.push(AppAction::PasteAtPlayhead);
                }
            }
        });

        // Single-key shortcuts and musical typing only when in the editor and no text box has focus
        if in_editor && !wants_kb {
            let no_mods = ctx.input(|i| !i.modifiers.ctrl && !i.modifiers.command && !i.modifiers.alt);
            if no_mods {
                if ctx.input(|i| i.key_pressed(Key::Space)) {
                    acts.push(AppAction::PlayPause);
                }
                if ctx.input(|i| i.key_pressed(Key::Home)) {
                    acts.push(AppAction::Rewind);
                }
                if ctx.input(|i| i.key_pressed(Key::R)) {
                    acts.push(AppAction::ToggleRecord);
                }
                if ctx.input(|i| i.key_pressed(Key::L)) {
                    self.state.push_undo("Toggle Loop");
                    self.state.song.loop_enabled = !self.state.song.loop_enabled;
                    acts.push(AppAction::SyncAudio);
                }
                if ctx.input(|i| i.key_pressed(Key::M)) {
                    self.state.metronome = !self.state.metronome;
                    acts.push(AppAction::SyncAudio);
                }
                if ctx.input(|i| i.key_pressed(Key::Tab)) {
                    acts.push(AppAction::SetSustainPedal(!self.state.sustain_pedal));
                }
                if ctx.input(|i| i.key_pressed(Key::Z)) {
                    self.state.piano_octave = (self.state.piano_octave - 1).max(1);
                }
                if ctx.input(|i| i.key_pressed(Key::X)) {
                    self.state.piano_octave = (self.state.piano_octave + 1).min(6);
                }
                if ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
                    let is_midi_editor = self.state.settings.show_editor
                        && !self.state.settings.show_mixer
                        && !self.state.selected_notes.is_empty()
                        && self
                            .state
                            .selected_track_id
                            .zip(self.state.selected_clip_id)
                            .is_some_and(|(tid, cid)| {
                                self.state
                                    .song
                                    .find_track(tid)
                                    .and_then(|t| t.find_clip(cid))
                                    .is_some_and(|c| matches!(c.content, ClipContent::MidiNotes { .. }))
                            });
                    if is_midi_editor {
                        acts.push(AppAction::DeleteSelectedNotes);
                    } else if let (Some(tid), Some(cid)) =
                        (self.state.selected_track_id, self.state.selected_clip_id)
                    {
                        acts.push(AppAction::DeleteClip {
                            track_id: tid,
                            clip_id: cid,
                        });
                    }
                }

                // Musical typing keys (A-P)
                let base_pitch = ((self.state.piano_octave + 1) * 12).clamp(24, 84);
                for &(k, off, _) in keyboard::KEY_MAP {
                    let pitch = (base_pitch + off).clamp(24, 96) as u8;
                    if ctx.input(|i| i.key_pressed(k)) && !self.state.held_notes.contains(&pitch) {
                        self.state.held_notes.insert(pitch);
                        acts.push(AppAction::LiveNoteOn {
                            pitch,
                            velocity: self.state.play_velocity,
                        });
                    }
                    if ctx.input(|i| i.key_released(k)) && self.state.held_notes.remove(&pitch) {
                        acts.push(AppAction::LiveNoteOff { pitch });
                    }
                }
            }
        }

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.state.dialog.is_some() {
                self.state.dialog = None;
            } else if self.state.record_session.is_some() {
                acts.push(AppAction::ToggleRecord);
            }
        }

        self.state.actions.extend(acts);
    }

    fn apply_actions(&mut self, ctx: &egui::Context) {
        for act in std::mem::take(&mut self.state.actions) {
            match act {
                AppAction::NewTemplate(id) => {
                    let song = templates::build(id);
                    self.load_song(song, None);
                    self.toast("Started new song from template", None);
                }
                AppAction::OpenProjectDialog => self.pick_open_file(),
                AppAction::OpenRecentProject(p) => self.spawn_open_project(p),
                AppAction::SaveProject => {
                    if let Some(p) = self.state.project_path.clone() {
                        self.spawn_save_project(p);
                    } else {
                        self.pick_save_file();
                    }
                }
                AppAction::SaveProjectAs => self.pick_save_file(),
                AppAction::ImportAudioFile(tid) => self.pick_import_audio(tid),
                AppAction::ImportPaths(paths) => self.import_paths(paths),
                AppAction::LoadSoundFontDialog(tid) => self.pick_soundfont(tid),
                AppAction::ClearSoundFont(tid) => {
                    self.state.push_undo("Use Built-In Instrument");
                    if let Some(t) = self.state.song.find_track_mut(tid) {
                        t.soundfont_id = None;
                        t.soundfont_zone = None;
                        t.soundfont_preset = None;
                    }
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::RunExport => self.pick_and_run_export(),
                AppAction::RunStemExport => self.pick_and_run_stem_export(),
                AppAction::SliceAudioToPads { track_id, clip_id } => {
                    let info = self
                        .state
                        .song
                        .find_track(track_id)
                        .and_then(|t| t.find_clip(clip_id))
                        .and_then(|c| match c.content {
                            ClipContent::AudioClip { asset_id, .. } => self
                                .state
                                .song
                                .audio_pool
                                .get(&asset_id)
                                .map(|a| (c.name.clone(), c.start_beat, a.clone())),
                            _ => None,
                        });
                    if let Some((clip_name, clip_start, asset)) = info {
                        let slices = asset.slice_into_pads(DRUM_ROWS);
                        if slices.is_empty() {
                            self.toast("Audio clip is too short to slice into pads", None);
                        } else {
                            self.state.push_undo("Slice Audio to Drum Pads");
                            let idx = self.state.song.tracks.len();
                            let mut tr = Track::new(format!("{clip_name} Slices"), TrackKind::Drums, idx % 8);
                            let slice_count = slices.len().min(DRUM_ROWS);
                            for (i, s) in slices.into_iter().take(DRUM_ROWS).enumerate() {
                                let aid = s.id;
                                self.state.song.audio_pool.insert(aid, s);
                                tr.custom_drum_samples.insert(i, aid);
                            }
                            let mut rows = Box::new([[0u8; MAX_DRUM_STEPS]; DRUM_ROWS]);
                            for pad in 0..slice_count {
                                let step = pad * 2;
                                if step < MAX_DRUM_STEPS {
                                    rows[pad][step] = 112;
                                }
                            }
                            let clip = Clip {
                                id: rustle_core::model::next_id(),
                                name: format!("{clip_name} Chop"),
                                start_beat: clip_start,
                                length_beats: self.state.song.beats_per_bar() * 2.0,
                                loop_content: true,
                                content: ClipContent::DrumPattern {
                                    steps_per_bar: 16,
                                    rows,
                                },
                            };
                            let cid = clip.id;
                            let tid = tr.id;
                            tr.clips.push(clip);
                            self.state.song.tracks.push(tr);
                            self.state.select_clip(tid, cid);
                            self.audio.sync_song(&self.state.song);
                            self.toast(format!("Sliced into {slice_count} drum pads"), None);
                        }
                    }
                }
                AppAction::ToggleMixer => {
                    self.state.settings.show_mixer = !self.state.settings.show_mixer;
                    self.state.settings.save(&self.state.settings_path);
                }
                AppAction::GoHome => {
                    if self.state.record_session.is_some() {
                        self.finish_recording();
                    }
                    self.stop_arpeggiator();
                    self.audio.stop();
                    self.state.held_notes.clear();
                    self.active_chords.clear();
                    self.state.screen = Screen::Home;
                }
                AppAction::ResumeStudio => {
                    self.state.screen = Screen::Editor;
                }
                AppAction::CopySelection => self.copy_selection(),
                AppAction::PasteAtPlayhead => self.paste_at_playhead(),
                AppAction::Undo => {
                    if let Some(prev) = self.state.history.undo(self.state.song.clone()) {
                        self.state.song = prev;
                        self.state.dirty = true;
                        self.audio.sync_song(&self.state.song);
                    }
                }
                AppAction::Redo => {
                    if let Some(next) = self.state.history.redo(self.state.song.clone()) {
                        self.state.song = next;
                        self.state.dirty = true;
                        self.audio.sync_song(&self.state.song);
                    }
                }
                AppAction::PlayPause => {
                    if self.state.engine.playing {
                        self.audio.pause();
                        if self.state.record_session.is_some() {
                            self.finish_recording();
                        }
                    } else {
                        self.audio.set_metronome(self.state.metronome);
                        self.audio.sync_song(&self.state.song);
                        self.audio.play();
                    }
                }
                AppAction::Stop => {
                    if self.state.record_session.is_some() {
                        self.finish_recording();
                    }
                    self.audio.stop();
                }
                AppAction::Rewind => {
                    self.audio.seek_beat(0.0);
                }
                AppAction::ToggleRecord => {
                    if self.state.record_session.is_some() {
                        self.finish_recording();
                        self.audio.pause();
                    } else {
                        self.start_recording();
                    }
                }
                AppAction::SeekBeat(b) => {
                    self.audio.seek_beat(b);
                }
                AppAction::AddSectionMarker { beat, name } => {
                    self.state.push_undo("Add Section");
                    let color_idx = self.state.song.markers.len() % 8;
                    self.state.song.add_marker(name, beat, color_idx);
                    self.refresh_section_following_drummers();
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::DeleteSectionMarker(id) => {
                    self.state.push_undo("Delete Section");
                    self.state.song.remove_marker(id);
                    self.refresh_section_following_drummers();
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::DuplicateSection(id) => {
                    self.state.push_undo("Duplicate Section");
                    if self.state.song.duplicate_section(id).is_some() {
                        self.refresh_section_following_drummers();
                        self.audio.sync_song(&self.state.song);
                        self.toast("Duplicated song section", None);
                    }
                }
                AppAction::MoveSection { marker_id, delta } => {
                    self.state.push_undo("Reorder Section");
                    if self.state.song.move_section(marker_id, delta) {
                        self.refresh_section_following_drummers();
                        self.audio.sync_song(&self.state.song);
                    }
                }
                AppAction::DeleteSectionAndContent(id) => {
                    self.state.push_undo("Delete Section & Contents");
                    if self.state.song.delete_section_and_content(id) {
                        self.refresh_section_following_drummers();
                        self.audio.sync_song(&self.state.song);
                        self.toast("Removed section and its clips", None);
                    }
                }
                AppAction::AddTrack(kind) => {
                    self.state.push_undo("Add Track");
                    let n = self.state.song.tracks.len() + 1;
                    let name = match kind {
                        TrackKind::Drums => format!("Drums {n}"),
                        TrackKind::Instrument => format!("Keys {n}"),
                        TrackKind::Audio => format!("Audio {n}"),
                    };
                    let mut tr = Track::new(name, kind, (n - 1) % 8);
                    if kind == TrackKind::Drums {
                        tr.clips.push(Clip::new_drum_clip("Beat 1", 0.0, 8.0));
                    } else if kind == TrackKind::Instrument {
                        tr.clips.push(Clip::new_midi_clip("Idea 1", 0.0, 8.0));
                    }
                    let tid = tr.id;
                    let cid = tr.clips.first().map(|c| c.id);
                    self.state.song.tracks.push(tr);
                    self.state.selected_track_id = Some(tid);
                    self.state.selected_clip_id = cid;
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::AddDrummerTrack => {
                    self.state.push_undo("Add Virtual Drummer");
                    let idx = self.state.song.tracks.len();
                    let cfg = DrummerConfig::default();
                    let mut tr = Track::new("Virtual Drummer", TrackKind::Drums, idx % 8);
                    tr.drum_kit = cfg.style.default_kit();
                    tr.clips = generate_drummer_clips(&self.state.song, &cfg);
                    tr.drummer = Some(cfg);
                    let tid = tr.id;
                    let cid = tr.clips.first().map(|c| c.id);
                    self.state.song.tracks.push(tr);
                    self.state.selected_track_id = Some(tid);
                    self.state.selected_clip_id = cid;
                    self.state.selected_clips.clear();
                    if let Some(c) = cid {
                        self.state.selected_clips.insert((tid, c));
                    }
                    self.audio.sync_song(&self.state.song);
                    self.toast("Added adaptive Virtual Drummer track", None);
                }
                AppAction::RegenerateDrummer(tid) => {
                    let song_snap = self.state.song.clone();
                    if let Some(cfg) = self
                        .state
                        .song
                        .find_track(tid)
                        .and_then(|t| t.drummer.clone())
                    {
                        self.state.push_undo("Update Drummer Groove");
                        if let Some(tr) = self.state.song.find_track_mut(tid) {
                            tr.clips = generate_drummer_clips(&song_snap, &cfg);
                            tr.sort_clips();
                            let first_cid = tr.clips.first().map(|c| c.id);
                            self.state.selected_clip_id = first_cid;
                        }
                        self.audio.sync_song(&self.state.song);
                    }
                }
                AppAction::DeleteTrack(tid) => {
                    if self.state.song.tracks.len() > 1 {
                        self.state.push_undo("Delete Track");
                        self.state.song.tracks.retain(|t| t.id != tid);
                        if self.state.selected_track_id == Some(tid) {
                            self.state.selected_track_id = self.state.song.tracks.first().map(|t| t.id);
                            self.state.selected_clip_id = self
                                .state
                                .song
                                .tracks
                                .first()
                                .and_then(|t| t.clips.first().map(|c| c.id));
                        }
                        self.audio.sync_song(&self.state.song);
                    }
                }
                AppAction::DuplicateTrack(tid) => {
                    if let Some(pos) = self.state.song.tracks.iter().position(|t| t.id == tid) {
                        self.state.push_undo("Duplicate Track");
                        let mut copy = self.state.song.tracks[pos].clone();
                        copy.id = rustle_core::model::next_id();
                        copy.name = format!("{} Copy", copy.name);
                        copy.color_index = (copy.color_index + 1) % 8;
                        for c in &mut copy.clips {
                            c.id = rustle_core::model::next_id();
                            if let ClipContent::MidiNotes { notes, .. } = &mut c.content {
                                for n in notes {
                                    n.id = rustle_core::model::next_id();
                                }
                            }
                        }
                        let new_tid = copy.id;
                        self.state.song.tracks.insert(pos + 1, copy);
                        self.state.select_track(new_tid);
                        self.audio.sync_song(&self.state.song);
                    }
                }
                AppAction::SetTrackInstrument(tid, inst) => {
                    self.state.push_undo("Change Instrument");
                    if let Some(t) = self.state.song.find_track_mut(tid) {
                        t.instrument = inst;
                    }
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::SetTrackDrumKit(tid, kit) => {
                    self.state.push_undo("Change Drum Kit");
                    if let Some(t) = self.state.song.find_track_mut(tid) {
                        t.drum_kit = kit;
                    }
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::AddLoop { loop_id } => {
                    if let Some(item) = loops::find_by_id(&loop_id) {
                        self.state.push_undo(format!("Add {}", item.name));
                        let bpb = self.state.song.beats_per_bar();
                        let start = self.state.snap(self.state.engine.playhead_beat);
                        let clip = item.to_clip(start, self.state.song.key_root, bpb);
                        let cid = clip.id;
                        let target_kind = item.track_kind();

                        let chosen_tid = self
                            .state
                            .selected_track_id
                            .and_then(|id| self.state.song.find_track(id))
                            .filter(|t| t.kind == target_kind)
                            .map(|t| t.id);

                        let tid = if let Some(id) = chosen_tid {
                            if let Some(t) = self.state.song.find_track_mut(id) {
                                t.clips.push(clip);
                                t.sort_clips();
                            }
                            id
                        } else {
                            let idx = self.state.song.tracks.len();
                            let mut tr = Track::new(item.name, target_kind, idx % 8);
                            if let Some(inst) = item.default_instrument() {
                                tr.instrument = inst;
                            }
                            if let Some(kit) = item.default_drum_kit() {
                                tr.drum_kit = kit;
                            }
                            tr.clips.push(clip);
                            let id = tr.id;
                            self.state.song.tracks.push(tr);
                            id
                        };

                        self.state.select_clip(tid, cid);
                        self.audio.sync_song(&self.state.song);
                    }
                }
                AppAction::DropLoopAt {
                    loop_id,
                    track_id,
                    start_beat,
                } => {
                    if let Some(item) = loops::find_by_id(&loop_id) {
                        self.state.push_undo(format!("Drop {}", item.name));
                        let bpb = self.state.song.beats_per_bar();
                        let beat = self.state.snap(start_beat.max(0.0));
                        let clip = item.to_clip(beat, self.state.song.key_root, bpb);
                        let cid = clip.id;
                        let target_kind = item.track_kind();

                        let chosen_tid = track_id
                            .and_then(|id| self.state.song.find_track(id))
                            .filter(|t| t.kind == target_kind)
                            .map(|t| t.id)
                            .or_else(|| {
                                self.state
                                    .song
                                    .tracks
                                    .iter()
                                    .find(|t| t.kind == target_kind)
                                    .map(|t| t.id)
                            });

                        let tid = if let Some(id) = chosen_tid {
                            if let Some(t) = self.state.song.find_track_mut(id) {
                                t.clips.push(clip);
                                t.sort_clips();
                            }
                            id
                        } else {
                            let idx = self.state.song.tracks.len();
                            let mut tr = Track::new(item.name, target_kind, idx % 8);
                            if let Some(inst) = item.default_instrument() {
                                tr.instrument = inst;
                            }
                            if let Some(kit) = item.default_drum_kit() {
                                tr.drum_kit = kit;
                            }
                            tr.clips.push(clip);
                            let id = tr.id;
                            self.state.song.tracks.push(tr);
                            id
                        };

                        self.state.select_clip(tid, cid);
                        self.audio.sync_song(&self.state.song);
                    }
                }
                AppAction::ToggleLoopAudition(id) => {
                    if let Some(item) = loops::find_by_id(&id) {
                        self.audio.toggle_loop_audition(
                            &item,
                            self.state.song.bpm,
                            self.state.song.key_root,
                            self.state.song.beats_per_bar(),
                        );
                    }
                }
                AppAction::CreateClip { track_id, start_beat } => {
                    let kind = self.state.song.find_track(track_id).map(|t| t.kind);
                    let Some(kind) = kind else { continue };
                    if kind == TrackKind::Audio {
                        self.pick_import_audio(Some(track_id));
                        continue;
                    }
                    self.state.push_undo("Create Clip");
                    let len = self.state.song.beats_per_bar() * 2.0;
                    let clip = match kind {
                        TrackKind::Drums => Clip::new_drum_clip("New Beat", start_beat, len),
                        TrackKind::Instrument => Clip::new_midi_clip("New Pattern", start_beat, len),
                        TrackKind::Audio => unreachable!(),
                    };
                    let cid = clip.id;
                    if let Some(tr) = self.state.song.find_track_mut(track_id) {
                        tr.clips.push(clip);
                        tr.sort_clips();
                    }
                    self.state.select_clip(track_id, cid);
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::DuplicateClip { track_id, clip_id } => {
                    self.state.push_undo("Duplicate Clip");
                    if let Some(tr) = self.state.song.find_track_mut(track_id)
                        && let Some(new_id) = tr.duplicate_clip(clip_id)
                    {
                        self.state.select_clip(track_id, new_id);
                    }
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::SplitClipAtPlayhead { track_id, clip_id } => {
                    let beat = self.state.engine.playhead_beat;
                    self.state.push_undo("Split Clip");
                    if let Some(new_id) = self.state.song.split_clip_at(track_id, clip_id, beat) {
                        self.state.select_clip(track_id, new_id);
                    } else {
                        self.toast("Move the playhead inside the clip first", None);
                    }
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::DeleteClip { track_id, clip_id } => {
                    self.state.push_undo("Delete Clip");
                    if let Some(tr) = self.state.song.find_track_mut(track_id) {
                        tr.clips.retain(|c| c.id != clip_id);
                        self.state.selected_clips.remove(&(track_id, clip_id));
                        if self.state.selected_clip_id == Some(clip_id) {
                            self.state.selected_clip_id = tr.clips.first().map(|c| c.id);
                            if let Some(cid) = self.state.selected_clip_id {
                                self.state.selected_clips.insert((track_id, cid));
                            }
                        }
                    }
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::ToggleClipLoop { track_id, clip_id } => {
                    self.state.push_undo("Toggle Clip Repeat");
                    if let Some(tr) = self.state.song.find_track_mut(track_id)
                        && let Some(c) = tr.find_clip_mut(clip_id)
                    {
                        c.loop_content = !c.loop_content;
                    }
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::QuantizeClip { track_id, clip_id } => {
                    let grid = self.state.snap_beats.max(0.25);
                    self.state.push_undo("Quantize Notes");
                    if let Some(tr) = self.state.song.find_track_mut(track_id)
                        && let Some(c) = tr.find_clip_mut(clip_id)
                    {
                        c.quantize(grid);
                    }
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::NormalizeAudioClip { track_id, clip_id } => {
                    let asset_id = self
                        .state
                        .song
                        .find_track(track_id)
                        .and_then(|t| t.find_clip(clip_id))
                        .and_then(|c| match c.content {
                            ClipContent::AudioClip { asset_id, .. } => Some(asset_id),
                            _ => None,
                        });
                    if let Some(aid) = asset_id {
                        self.state.push_undo("Normalize Audio");
                        if let Some(asset) = self.state.song.audio_pool.get_mut(&aid) {
                            asset.normalize();
                        }
                        self.audio.sync_song(&self.state.song);
                    }
                }
                AppAction::ToggleReverseAudioClip { track_id, clip_id } => {
                    self.state.push_undo("Reverse Audio");
                    if let Some(tr) = self.state.song.find_track_mut(track_id)
                        && let Some(c) = tr.find_clip_mut(clip_id)
                        && let ClipContent::AudioClip { reversed, .. } = &mut c.content
                    {
                        *reversed = !*reversed;
                    }
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::FitAudioClipToBars { track_id, clip_id } => {
                    let spb = self.state.song.seconds_per_beat();
                    let new_rate = self
                        .state
                        .song
                        .find_track(track_id)
                        .and_then(|t| t.find_clip(clip_id))
                        .and_then(|c| match c.content {
                            ClipContent::AudioClip { asset_id, .. } => self
                                .state
                                .song
                                .audio_pool
                                .get(&asset_id)
                                .map(|a| a.fit_rate_to_beats(c.length_beats, spb)),
                            _ => None,
                        });
                    if let Some(rate) = new_rate {
                        self.state.push_undo("Sync Audio Speed");
                        if let Some(tr) = self.state.song.find_track_mut(track_id)
                            && let Some(c) = tr.find_clip_mut(clip_id)
                            && let ClipContent::AudioClip { playback_rate, .. } = &mut c.content
                        {
                            *playback_rate = rate;
                        }
                        self.audio.sync_song(&self.state.song);
                        self.toast(format!("Matched audio speed to {rate:.2}x"), None);
                    }
                }
                AppAction::SelectInputDevice(name) => {
                    self.state.settings.preferred_input_device = name.clone();
                    self.state.settings.save(&self.state.settings_path);
                    if let Err(e) = self.audio.select_input_device(name.as_deref()) {
                        self.toast(e, None);
                    }
                }
                AppAction::SetInputMonitoring(on) => {
                    self.state.settings.monitor_input = on;
                    self.state.settings.save(&self.state.settings_path);
                    self.audio.set_input_monitoring(on);
                }
                AppAction::SetTunerEnabled(on) => {
                    self.state.tuner_enabled = on;
                    self.audio.set_tuner_enabled(on);
                }
                AppAction::SetSustainPedal(down) => {
                    self.state.sustain_pedal = down;
                    self.audio.set_live_sustain(self.state.selected_track_id, down);
                }
                AppAction::SetPitchBend(norm) => {
                    let v = norm.clamp(-1.0, 1.0);
                    self.state.pitch_bend = v;
                    self.audio.set_live_pitch_bend(self.state.selected_track_id, v * 2.0);
                }
                AppAction::SetModWheel(amt) => {
                    let v = amt.clamp(0.0, 1.0);
                    self.state.mod_wheel = v;
                    self.audio.set_live_mod_wheel(self.state.selected_track_id, v);
                }
                AppAction::SelectMidiDevice(name) => {
                    match self.audio.select_midi_input(name.as_deref()) {
                        Ok(()) => {
                            self.state.selected_midi_device = self.audio.selected_midi_input();
                            self.state.settings.preferred_midi_device = name;
                            self.state.settings.save(&self.state.settings_path);
                        }
                        Err(e) => self.toast(e, None),
                    }
                }
                AppAction::RefreshMidiDevices => {
                    self.state.midi_devices = self.audio.list_midi_inputs();
                    self.state.selected_midi_device = self.audio.selected_midi_input();
                    self.toast(
                        if self.state.midi_devices.is_empty() {
                            "No MIDI keyboards found".to_string()
                        } else {
                            format!("Found {} MIDI port(s)", self.state.midi_devices.len())
                        },
                        None,
                    );
                }
                AppAction::AuditionTrackDrum {
                    track_id,
                    kit,
                    voice,
                    velocity,
                } => {
                    self.audio.audition_track_drum(track_id, kit, voice, velocity);
                }
                AppAction::LoadCustomDrumSample { track_id, voice } => {
                    self.pick_drum_sample(track_id, voice);
                }
                AppAction::ClearCustomDrumSample { track_id, voice } => {
                    self.state.push_undo("Reset Drum Pad Sample");
                    if let Some(tr) = self.state.song.find_track_mut(track_id) {
                        tr.custom_drum_samples.remove(&voice);
                    }
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::LiveNoteOn { pitch, velocity } => {
                    let Some(tid) = self.state.selected_track_id else {
                        continue;
                    };
                    let pitches = if self.state.settings.smart_chords {
                        self.state.song.scale.chord_pitches(
                            self.state.song.key_root,
                            pitch,
                            self.state.settings.smart_chords_7th,
                        )
                    } else {
                        vec![pitch]
                    };
                    if self.state.arp_mode != ArpMode::Off {
                        let was_empty = self.arp_notes.is_empty();
                        for &p in &pitches {
                            self.state.held_notes.insert(p);
                            if !self.arp_notes.iter().any(|&(np, _)| np == p) {
                                self.arp_notes.push((p, velocity));
                            }
                        }
                        self.active_chords.insert(pitch, pitches);
                        if was_empty && !self.arp_notes.is_empty() {
                            self.arp_step = 0;
                            self.arp_last_tick = Instant::now() - Duration::from_secs(5);
                            self.tick_arpeggiator();
                        }
                    } else {
                        for &p in &pitches {
                            self.state.held_notes.insert(p);
                            self.audio.live_note_on(Some(tid), p, velocity);
                            self.record_live_note_on(p, velocity);
                        }
                        self.active_chords.insert(pitch, pitches);
                    }
                }
                AppAction::LiveNoteOff { pitch } => {
                    let Some(tid) = self.state.selected_track_id else {
                        continue;
                    };
                    let pitches = self
                        .active_chords
                        .remove(&pitch)
                        .unwrap_or_else(|| vec![pitch]);
                    for p in pitches {
                        self.state.held_notes.remove(&p);
                        if self.state.arp_mode != ArpMode::Off {
                            self.arp_notes.retain(|&(np, _)| np != p);
                            if self.arp_notes.is_empty() {
                                self.stop_arpeggiator();
                            }
                        } else {
                            self.audio.live_note_off(Some(tid), p);
                            self.record_live_note_off(p);
                        }
                    }
                }
                AppAction::PreviewNote {
                    pitch,
                    velocity,
                    duration_secs,
                } => {
                    self.audio.preview_note(
                        self.state.selected_track_id,
                        pitch,
                        velocity,
                        duration_secs,
                    );
                }
                AppAction::DeleteSelectedNotes => {
                    if !self.state.selected_notes.is_empty()
                        && let (Some(tid), Some(cid)) =
                            (self.state.selected_track_id, self.state.selected_clip_id)
                    {
                        self.state.push_undo("Delete Notes");
                        if let Some(tr) = self.state.song.find_track_mut(tid)
                            && let Some(c) = tr.find_clip_mut(cid)
                            && let ClipContent::MidiNotes { notes, .. } = &mut c.content
                        {
                            notes.retain(|n| !self.state.selected_notes.contains(&n.id));
                        }
                        self.state.selected_notes.clear();
                        self.audio.sync_song(&self.state.song);
                    }
                }
                AppAction::ClearMidiClip { track_id, clip_id } => {
                    self.state.push_undo("Clear Notes");
                    if let Some(tr) = self.state.song.find_track_mut(track_id)
                        && let Some(c) = tr.find_clip_mut(clip_id)
                        && let ClipContent::MidiNotes { notes, .. } = &mut c.content
                    {
                        notes.clear();
                    }
                    self.state.selected_notes.clear();
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::SyncAudio => {
                    self.audio.set_metronome(self.state.metronome);
                    self.audio.sync_song(&self.state.song);
                }
                AppAction::OpenDialog(d) => {
                    self.state.dialog = Some(d);
                }
                AppAction::CloseDialog => {
                    self.state.dialog = None;
                }
                AppAction::OpenUrl(u) => {
                    let _ = open::that_detached(u);
                }
                AppAction::ShowInFolder(p) => self.show_in_folder(&p),
                AppAction::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
    }

    fn load_song(&mut self, song: Song, path: Option<PathBuf>) {
        self.stop_arpeggiator();
        self.arp_notes.clear();
        self.audio.stop();
        self.state.record_session = None;
        self.state.history.clear();
        self.active_chords.clear();
        self.state.held_notes.clear();
        self.state.selected_notes.clear();
        self.state.selected_track_id = song.tracks.first().map(|t| t.id);
        self.state.selected_clip_id = song
            .tracks
            .first()
            .and_then(|t| t.clips.first().map(|c| c.id));
        self.state.selected_clips.clear();
        if let (Some(tid), Some(cid)) = (self.state.selected_track_id, self.state.selected_clip_id) {
            self.state.selected_clips.insert((tid, cid));
        }
        self.state.song = song;
        self.state.project_path = path;
        self.state.dirty = false;
        self.state.screen = Screen::Editor;
        self.state.has_session = true;
        self.audio.sync_song(&self.state.song);
    }

    fn refresh_section_following_drummers(&mut self) {
        let snap = self.state.song.clone();
        for t in &mut self.state.song.tracks {
            if let Some(cfg) = &t.drummer
                && cfg.enabled
                && cfg.follow_sections
            {
                t.clips = generate_drummer_clips(&snap, cfg);
                t.sort_clips();
            }
        }
    }

    fn record_live_note_on(&mut self, p: u8, velocity: u8) {
        if let Some(RecordSession::Midi {
            start_beat,
            open_notes,
            ..
        }) = &mut self.state.record_session
            && self.state.engine.count_in_beats_left <= 0.0
        {
            let rel = (self.state.engine.playhead_beat - *start_beat).max(0.0);
            open_notes.push((p, rel, velocity));
        }
    }

    fn record_live_note_off(&mut self, p: u8) {
        if let Some(RecordSession::Midi {
            track_id,
            clip_id,
            start_beat,
            open_notes,
        }) = &mut self.state.record_session
            && let Some(pos) = open_notes.iter().position(|(np, _, _)| *np == p)
        {
            let (_, ns, vel) = open_notes.remove(pos);
            let cur_rel = (self.state.engine.playhead_beat - *start_beat).max(ns + 0.125);
            let dur = (cur_rel - ns).max(0.125);
            let tid = *track_id;
            let cid = *clip_id;
            if let Some(tr) = self.state.song.find_track_mut(tid)
                && let Some(c) = tr.find_clip_mut(cid)
            {
                c.length_beats = c.length_beats.max(cur_rel + 1.0);
                if let ClipContent::MidiNotes {
                    pattern_beats,
                    notes,
                } = &mut c.content
                {
                    *pattern_beats = (*pattern_beats).max(c.length_beats);
                    notes.push(MidiNote::new(p, ns, dur, vel));
                }
            }
            self.audio.sync_song(&self.state.song);
        }
    }

    fn stop_arpeggiator(&mut self) {
        if let Some(prev) = self.arp_sounding.take() {
            self.audio.live_note_off(self.state.selected_track_id, prev);
            self.record_live_note_off(prev);
        }
        self.arp_step = 0;
    }

    fn tick_arpeggiator(&mut self) {
        if self.state.arp_mode == ArpMode::Off || self.arp_notes.is_empty() {
            if self.arp_sounding.is_some() {
                self.stop_arpeggiator();
            }
            if self.state.arp_mode == ArpMode::Off {
                self.arp_notes.clear();
            }
            return;
        }
        let step_secs = self.state.song.beat_to_secs(self.state.arp_rate.beats());
        if self.arp_last_tick.elapsed().as_secs_f64() < step_secs {
            return;
        }
        self.arp_last_tick = Instant::now();

        let mut base = self.arp_notes.clone();
        base.sort_by_key(|&(p, _)| p);
        let octs = self.state.arp_octaves.clamp(1, 2);
        let mut seq: Vec<(u8, u8)> = Vec::with_capacity(base.len() * octs as usize * 2);
        for oct in 0..octs {
            for &(p, vel) in &base {
                let np = (p as i32 + oct as i32 * 12).clamp(24, 96) as u8;
                seq.push((np, vel));
            }
        }
        if seq.is_empty() {
            return;
        }

        let next_idx = match self.state.arp_mode {
            ArpMode::Off => return,
            ArpMode::Up => self.arp_step % seq.len(),
            ArpMode::Down => (seq.len() - 1) - (self.arp_step % seq.len()),
            ArpMode::UpDown => {
                if seq.len() <= 1 {
                    0
                } else {
                    let span = (seq.len() - 1) * 2;
                    let m = self.arp_step % span;
                    if m < seq.len() { m } else { span - m }
                }
            }
            ArpMode::Random => {
                let mut h = (self.arp_step as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    ^ (seq.len() as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
                h ^= h >> 30;
                h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
                (h as usize) % seq.len()
            }
        };
        let (next_p, next_vel) = seq[next_idx];
        self.arp_step = self.arp_step.wrapping_add(1);

        if let Some(prev) = self.arp_sounding.take() {
            self.audio.live_note_off(self.state.selected_track_id, prev);
            self.record_live_note_off(prev);
        }
        self.audio
            .live_note_on(self.state.selected_track_id, next_p, next_vel);
        self.record_live_note_on(next_p, next_vel);
        self.arp_sounding = Some(next_p);
    }

    fn copy_selection(&mut self) {
        if !self.state.selected_notes.is_empty()
            && let (Some(tid), Some(cid)) =
                (self.state.selected_track_id, self.state.selected_clip_id)
            && let Some(tr) = self.state.song.find_track(tid)
            && let Some(clip) = tr.find_clip(cid)
            && let ClipContent::MidiNotes { notes, .. } = &clip.content
        {
            let chosen: Vec<MidiNote> = notes
                .iter()
                .filter(|n| self.state.selected_notes.contains(&n.id))
                .cloned()
                .collect();
            if !chosen.is_empty() {
                self.state.clipboard_notes = chosen;
                self.toast(
                    format!("Copied {} note(s)", self.state.clipboard_notes.len()),
                    None,
                );
                return;
            }
        }

        let mut picked = Vec::new();
        for t in &self.state.song.tracks {
            for c in &t.clips {
                if self.state.selected_clips.contains(&(t.id, c.id))
                    || (self.state.selected_clips.is_empty()
                        && self.state.selected_track_id == Some(t.id)
                        && self.state.selected_clip_id == Some(c.id))
                {
                    picked.push((t.kind, c.clone()));
                }
            }
        }
        if !picked.is_empty() {
            let count = picked.len();
            self.state.clipboard_clips = picked;
            self.toast(format!("Copied {count} clip(s)"), None);
        } else {
            self.toast("Select a clip or note to copy first", None);
        }
    }

    fn paste_at_playhead(&mut self) {
        if !self.state.clipboard_notes.is_empty()
            && self.state.settings.show_editor
            && let (Some(tid), Some(cid)) =
                (self.state.selected_track_id, self.state.selected_clip_id)
            && let Some(clip_start) = self
                .state
                .song
                .find_track(tid)
                .and_then(|t| t.find_clip(cid))
                .map(|c| c.start_beat)
        {
            let min_start = self
                .state
                .clipboard_notes
                .iter()
                .map(|n| n.start_beat)
                .fold(f64::INFINITY, f64::min);
            let rel_playhead = (self.state.engine.playhead_beat - clip_start).max(0.0);
            let shift = if rel_playhead > 0.0 {
                rel_playhead - min_start
            } else {
                1.0
            };
            let copies = self.state.clipboard_notes.clone();
            self.state.push_undo("Paste Notes");
            self.state.selected_notes.clear();
            if let Some(tr) = self.state.song.find_track_mut(tid)
                && let Some(c) = tr.find_clip_mut(cid)
                && let ClipContent::MidiNotes { notes, pattern_beats } = &mut c.content
            {
                for mut n in copies {
                    n.id = rustle_core::model::next_id();
                    n.start_beat = (n.start_beat + shift).max(0.0);
                    *pattern_beats = (*pattern_beats).max(n.start_beat + n.duration_beats);
                    self.state.selected_notes.insert(n.id);
                    notes.push(n);
                }
            }
            self.audio.sync_song(&self.state.song);
            return;
        }

        if self.state.clipboard_clips.is_empty() {
            self.toast("Nothing copied to paste yet", None);
            return;
        }
        let min_beat = self
            .state
            .clipboard_clips
            .iter()
            .map(|(_, c)| c.start_beat)
            .fold(f64::INFINITY, f64::min);
        let dest_beat = self.state.snap(self.state.engine.playhead_beat);
        let items = self.state.clipboard_clips.clone();
        self.state.push_undo("Paste Clips");
        self.state.selected_clips.clear();
        for (kind, mut c) in items {
            c.id = rustle_core::model::next_id();
            c.start_beat = (dest_beat + (c.start_beat - min_beat)).max(0.0);
            if let ClipContent::MidiNotes { notes, .. } = &mut c.content {
                for n in notes {
                    n.id = rustle_core::model::next_id();
                }
            }
            let target_tid = self
                .state
                .selected_track_id
                .filter(|id| {
                    self.state
                        .song
                        .find_track(*id)
                        .is_some_and(|t| t.kind == kind)
                })
                .or_else(|| {
                    self.state
                        .song
                        .tracks
                        .iter()
                        .find(|t| t.kind == kind)
                        .map(|t| t.id)
                });
            if let Some(tid) = target_tid
                && let Some(tr) = self.state.song.find_track_mut(tid)
            {
                let cid = c.id;
                tr.clips.push(c);
                tr.sort_clips();
                self.state.selected_track_id = Some(tid);
                self.state.selected_clip_id = Some(cid);
                self.state.selected_clips.insert((tid, cid));
            }
        }
        self.audio.sync_song(&self.state.song);
    }

    fn start_recording(&mut self) {
        let tid = self
            .state
            .song
            .tracks
            .iter()
            .find(|t| t.armed)
            .map(|t| t.id)
            .or(self.state.selected_track_id)
            .or_else(|| self.state.song.tracks.first().map(|t| t.id));
        let Some(tid) = tid else { return };
        let Some(kind) = self.state.song.find_track(tid).map(|t| t.kind) else {
            return;
        };

        let start_beat = self.state.engine.playhead_beat;
        self.audio.set_metronome(true);
        if self.state.count_in {
            self.audio.start_count_in(self.state.song.beats_per_bar());
        }

        match kind {
            TrackKind::Audio => {
                if !self.audio.start_recording_mic() {
                    self.toast("No microphone input is available", None);
                    return;
                }
                self.state.record_session = Some(RecordSession::Audio {
                    track_id: tid,
                    start_beat,
                });
                self.audio.play();
                self.toast("Recording from microphone…", None);
            }
            TrackKind::Instrument | TrackKind::Drums => {
                self.state.push_undo("Record Notes");
                let mut clip = Clip::new_midi_clip("Recorded Take", start_beat, 8.0);
                clip.loop_content = false;
                let cid = clip.id;
                if let Some(tr) = self.state.song.find_track_mut(tid) {
                    tr.clips.push(clip);
                    tr.sort_clips();
                }
                self.state.select_clip(tid, cid);
                self.state.settings.show_keyboard = true;
                self.state.record_session = Some(RecordSession::Midi {
                    track_id: tid,
                    clip_id: cid,
                    start_beat,
                    open_notes: Vec::new(),
                });
                self.audio.sync_song(&self.state.song);
                self.audio.play();
                self.toast("Recording notes — play keys A–P or click the keyboard", None);
            }
        }
    }

    fn finish_recording(&mut self) {
        let Some(session) = self.state.record_session.take() else {
            return;
        };
        self.audio.set_metronome(self.state.metronome);
        match session {
            RecordSession::Audio { track_id, start_beat } => {
                if let Some(take) = self.audio.stop_recording_mic("Mic Take") {
                    self.state.push_undo("Record Audio");
                    let len_beats = self
                        .state
                        .song
                        .secs_to_beat(take.asset.duration_secs())
                        .max(1.0);
                    let asset_id = take.asset.id;
                    let name = take.asset.name.clone();
                    self.state.song.audio_pool.insert(asset_id, take.asset);
                    let clip = Clip {
                        id: rustle_core::model::next_id(),
                        name,
                        start_beat,
                        length_beats: len_beats,
                        loop_content: false,
                        content: ClipContent::AudioClip {
                            asset_id,
                            trim_start_secs: 0.0,
                            gain: 1.0,
                            fade_in_secs: 0.02,
                            fade_out_secs: 0.04,
                            reversed: false,
                            playback_rate: 1.0,
                            pitch_semitones: 0.0,
                            preserve_pitch: true,
                            pitch_correction: 0.0,
                        },
                    };
                    let cid = clip.id;
                    if let Some(tr) = self.state.song.find_track_mut(track_id) {
                        tr.clips.push(clip);
                        tr.sort_clips();
                    }
                    self.state.select_clip(track_id, cid);
                    self.audio.sync_song(&self.state.song);
                    self.toast("Saved microphone recording", None);
                } else {
                    self.toast("Recording was too short to keep", None);
                }
            }
            RecordSession::Midi {
                track_id,
                clip_id,
                start_beat,
                open_notes,
            } => {
                let end_beat = self.state.engine.playhead_beat;
                if let Some(tr) = self.state.song.find_track_mut(track_id)
                    && let Some(c) = tr.find_clip_mut(clip_id)
                {
                    for (p, ns, vel) in open_notes {
                        let cur_rel = (end_beat - start_beat).max(ns + 0.25);
                        if let ClipContent::MidiNotes { notes, .. } = &mut c.content {
                            notes.push(MidiNote::new(p, ns, cur_rel - ns, vel));
                        }
                    }
                    if let ClipContent::MidiNotes { notes, pattern_beats } = &mut c.content {
                        let max_e = notes
                            .iter()
                            .map(|n| n.start_beat + n.duration_beats)
                            .fold(4.0, f64::max);
                        c.length_beats = (max_e / 4.0).ceil().max(1.0) * 4.0;
                        *pattern_beats = c.length_beats;
                    }
                }
                self.audio.sync_song(&self.state.song);
            }
        }
    }

    fn place_imported_audio(&mut self, target_tid: Option<u64>, asset: AudioAsset) {
        self.state.push_undo("Import Audio");
        let len_beats = self.state.song.secs_to_beat(asset.duration_secs()).max(1.0);
        let asset_id = asset.id;
        let name = asset.name.clone();
        self.state.song.audio_pool.insert(asset_id, asset);

        let tid = target_tid
            .and_then(|id| self.state.song.find_track(id))
            .filter(|t| t.kind == TrackKind::Audio)
            .map(|t| t.id)
            .or_else(|| {
                self.state
                    .song
                    .tracks
                    .iter()
                    .find(|t| t.kind == TrackKind::Audio)
                    .map(|t| t.id)
            });

        let start = self.state.snap(self.state.engine.playhead_beat);
        let clip = Clip {
            id: rustle_core::model::next_id(),
            name: name.clone(),
            start_beat: start,
            length_beats: len_beats,
            loop_content: false,
            content: ClipContent::AudioClip {
                asset_id,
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
        };
        let cid = clip.id;

        let final_tid = if let Some(id) = tid {
            if let Some(tr) = self.state.song.find_track_mut(id) {
                tr.clips.push(clip);
                tr.sort_clips();
            }
            id
        } else {
            let idx = self.state.song.tracks.len();
            let mut tr = Track::new(name.clone(), TrackKind::Audio, idx % 8);
            tr.clips.push(clip);
            let id = tr.id;
            self.state.song.tracks.push(tr);
            id
        };

        self.state.select_clip(final_tid, cid);
        self.audio.sync_song(&self.state.song);
        self.toast(format!("Imported {name}"), None);
    }

    fn import_paths(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "rustle" {
                self.spawn_open_project(p);
                break;
            } else if ext == "mid" || ext == "midi" {
                let tx = self.tx.clone();
                let ctx = self.ctx.clone();
                std::thread::spawn(move || {
                    let res = import_midi_file(&p);
                    let _ = tx.send(BgMsg::ImportedMidi(res));
                    ctx.request_repaint();
                });
            } else if ext == "sf2" {
                let tx = self.tx.clone();
                let ctx = self.ctx.clone();
                let tid = self.state.selected_track_id.unwrap_or(0);
                std::thread::spawn(move || {
                    let res = load_sf2_file(&p);
                    let _ = tx.send(BgMsg::LoadedSoundFont(tid, res));
                    ctx.request_repaint();
                });
            } else if matches!(ext.as_str(), "wav" | "mp3" | "flac" | "ogg" | "m4a" | "aac") {
                let tx = self.tx.clone();
                let ctx = self.ctx.clone();
                let tid = self.state.selected_track_id;
                std::thread::spawn(move || {
                    let res = decode_audio_file(&p);
                    let _ = tx.send(BgMsg::ImportedAudio(tid, res));
                    ctx.request_repaint();
                });
            }
        }
    }

    fn pick_open_file(&self) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let start_dir = self.state.settings.last_dir.clone();
        std::thread::spawn(move || {
            let mut dlg = rfd::AsyncFileDialog::new()
                .set_title("Open Rustle Song or MIDI")
                .add_filter("Songs & MIDI", &["rustle", "mid", "midi"]);
            if let Some(d) = start_dir {
                dlg = dlg.set_directory(d);
            }
            if let Some(handle) = pollster::block_on(dlg.pick_file()) {
                let p = handle.path().to_path_buf();
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if ext == "mid" || ext == "midi" {
                    let _ = tx.send(BgMsg::ImportedMidi(import_midi_file(&p)));
                } else {
                    let res = load_project(&p);
                    let _ = tx.send(BgMsg::OpenedProject(p, res));
                }
                ctx.request_repaint();
            }
        });
    }

    fn pick_save_file(&mut self) {
        let song = self.state.song.clone();
        let default_name = format!("{}.rustle", song.title.replace('/', "-"));
        let start_dir = self.state.settings.last_dir.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let mut dlg = rfd::AsyncFileDialog::new()
                .set_title("Save Rustle Project")
                .set_file_name(&default_name)
                .add_filter("Rustle Song", &["rustle"]);
            if let Some(d) = start_dir {
                dlg = dlg.set_directory(d);
            }
            if let Some(handle) = pollster::block_on(dlg.save_file()) {
                let mut p = handle.path().to_path_buf();
                if p.extension().is_none() {
                    p.set_extension("rustle");
                }
                let res = save_project(&song, &p);
                let _ = tx.send(BgMsg::SavedProject(p, res));
                ctx.request_repaint();
            }
        });
    }

    fn spawn_open_project(&self, path: PathBuf) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = load_project(&path);
            let _ = tx.send(BgMsg::OpenedProject(path, res));
            ctx.request_repaint();
        });
    }

    fn spawn_save_project(&self, path: PathBuf) {
        let song = self.state.song.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = save_project(&song, &path);
            let _ = tx.send(BgMsg::SavedProject(path, res));
            ctx.request_repaint();
        });
    }

    fn pick_import_audio(&self, target_tid: Option<u64>) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let start_dir = self.state.settings.last_dir.clone();
        std::thread::spawn(move || {
            let mut dlg = rfd::AsyncFileDialog::new()
                .set_title("Import Audio File")
                .add_filter("Audio Files", &["wav", "mp3", "flac", "ogg", "m4a", "aac"]);
            if let Some(d) = start_dir {
                dlg = dlg.set_directory(d);
            }
            if let Some(handle) = pollster::block_on(dlg.pick_file()) {
                let res = decode_audio_file(handle.path());
                let _ = tx.send(BgMsg::ImportedAudio(target_tid, res));
                ctx.request_repaint();
            }
        });
    }

    fn pick_soundfont(&self, tid: u64) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let start_dir = self.state.settings.last_dir.clone();
        std::thread::spawn(move || {
            let mut dlg = rfd::AsyncFileDialog::new()
                .set_title("Load SoundFont (.sf2)")
                .add_filter("SoundFont 2", &["sf2"]);
            if let Some(d) = start_dir {
                dlg = dlg.set_directory(d);
            }
            if let Some(handle) = pollster::block_on(dlg.pick_file()) {
                let res = load_sf2_file(handle.path());
                let _ = tx.send(BgMsg::LoadedSoundFont(tid, res));
                ctx.request_repaint();
            }
        });
    }

    fn pick_drum_sample(&self, tid: u64, voice: usize) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let start_dir = self.state.settings.last_dir.clone();
        std::thread::spawn(move || {
            let mut dlg = rfd::AsyncFileDialog::new()
                .set_title("Load Drum Pad Sample")
                .add_filter("Audio Files", &["wav", "mp3", "flac", "ogg", "m4a", "aac"]);
            if let Some(d) = start_dir {
                dlg = dlg.set_directory(d);
            }
            if let Some(handle) = pollster::block_on(dlg.pick_file()) {
                let res = decode_audio_file(handle.path());
                let _ = tx.send(BgMsg::LoadedDrumSample(tid, voice, res));
                ctx.request_repaint();
            }
        });
    }

    fn pick_and_run_export(&mut self) {
        let fmt = self.state.export_format;
        let range = self.state.export_range;
        let loudness = self.state.export_loudness;
        let song = self.state.song.clone();
        let default_name = format!("{}.{}", song.title.replace('/', "-"), fmt.ext());
        let start_dir = self.state.settings.last_dir.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.state.exporting = true;

        std::thread::spawn(move || {
            let mut dlg = rfd::AsyncFileDialog::new()
                .set_title("Export Song")
                .set_file_name(&default_name)
                .add_filter(fmt.label(), &[fmt.ext()]);
            if let Some(d) = start_dir {
                dlg = dlg.set_directory(d);
            }
            if let Some(handle) = pollster::block_on(dlg.save_file()) {
                let mut p = handle.path().to_path_buf();
                if p.extension().is_none() {
                    p.set_extension(fmt.ext());
                }
                let res = export_audio_with_loudness(&song, &p, fmt, range, loudness);
                let _ = tx.send(BgMsg::ExportFinished(p, res));
            } else {
                let _ = tx.send(BgMsg::ExportFinished(
                    PathBuf::new(),
                    Err("Export cancelled".to_string()),
                ));
            }
            ctx.request_repaint();
        });
    }

    fn pick_and_run_stem_export(&mut self) {
        let range = self.state.export_range;
        let loudness = self.state.export_loudness;
        let depth = if self.state.export_format == ExportFormat::Wav24 {
            WavBitDepth::Bits24
        } else {
            WavBitDepth::Bits16
        };
        let song = self.state.song.clone();
        let start_dir = self.state.settings.last_dir.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.state.exporting = true;

        std::thread::spawn(move || {
            let mut dlg = rfd::AsyncFileDialog::new().set_title("Choose Folder for Stem Export");
            if let Some(d) = start_dir {
                dlg = dlg.set_directory(d);
            }
            if let Some(handle) = pollster::block_on(dlg.pick_folder()) {
                let dir = handle.path().to_path_buf();
                let res = export_stems(&song, &dir, depth, range, loudness).map(|v| v.len());
                let _ = tx.send(BgMsg::StemsFinished(dir, res));
            } else {
                let _ = tx.send(BgMsg::StemsFinished(
                    PathBuf::new(),
                    Err("Stem export cancelled".to_string()),
                ));
            }
            ctx.request_repaint();
        });
    }

    fn toast(&mut self, text: impl Into<String>, folder: Option<PathBuf>) {
        let secs = if folder.is_some() { 7 } else { 4 };
        self.toast = Some(Toast {
            text: text.into(),
            folder,
            until: Instant::now() + Duration::from_secs(secs),
        });
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.toast else { return };
        let text = t.text.clone();
        let folder = t.folder.clone();
        let p = kit::palette(ctx);

        egui::Area::new(egui::Id::unique("rustle-toast"))
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 62.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(p.popover_bg)
                    .stroke(Stroke::new(1.0, p.line))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(text).color(p.fg));
                            if let Some(path) = folder
                                && ui.small_button("Show in Folder").clicked()
                            {
                                self.state.actions.push(AppAction::ShowInFolder(path));
                            }
                        });
                    });
            });
    }

    fn show_in_folder(&mut self, p: &Path) {
        let shown = if cfg!(target_os = "macos") {
            std::process::Command::new("open")
                .arg("-R")
                .arg(p)
                .spawn()
                .is_ok()
        } else if cfg!(windows) {
            let mut arg = std::ffi::OsString::from("/select,");
            arg.push(p);
            std::process::Command::new("explorer")
                .arg(arg)
                .spawn()
                .is_ok()
        } else {
            let dir = if p.is_dir() {
                p
            } else {
                p.parent().unwrap_or(p)
            };
            open::that_detached(dir).is_ok()
        };
        if !shown
            && let Some(dir) = p.parent()
        {
            let _ = open::that_detached(dir);
        }
    }

    fn take_shot(&mut self, ctx: &egui::Context) {
        let Some((path, started, requested)) = &mut self.shot else {
            return;
        };
        ctx.request_repaint();
        if started.elapsed() >= Duration::from_secs(5) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if *requested {
            return;
        }
        if started.elapsed() >= Duration::from_millis(450) {
            *requested = true;
            let path = path.clone();
            let c = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                let raw: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
                let _ = image::save_buffer(
                    &path,
                    &raw,
                    img.width() as u32,
                    img.height() as u32,
                    image::ColorType::Rgba8,
                );
                c.send_viewport_cmd(egui::ViewportCommand::Close);
            })));
        }
    }
}
