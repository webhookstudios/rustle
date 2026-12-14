//! Top Sedge header bar: file & undo tools, transport + LCD readout, drawer toggles, main menu.

use egui::{Align, Color32, CornerRadius, DragValue, Key, Layout, Margin, RichText, Stroke, TextEdit, Ui, Vec2};
use sedge_kit::{self as kit, icons};

use crate::state::{AppAction, Dialog, Screen, StudioState};
use crate::theme_ext::{cmd_key, draw_stereo_meter, play_pause_button, toggle_chip};

pub fn draw(ui: &mut Ui, st: &mut StudioState, icon: Option<&egui::TextureHandle>) {
    if st.screen == Screen::Home {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if let Some(tex) = icon {
                ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::splat(24.0)));
            }
            ui.label(kit::display("Rustle", 16.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let menu_btn = kit::icon_button(ui, icons::LIST, "Main menu");
                main_menu(&menu_btn, st);
            });
        });
        return;
    }

    let p = kit::palette(ui.ctx());
    let playing = st.engine.playing;
    let recording = st.record_session.is_some();

    let avail_w = ui.available_width();
    let row_h = ui.available_height().max(34.0);
    let show_drawer_labels = avail_w >= 1360.0;
    let show_clock = avail_w >= 1260.0;
    let show_count_in_label = avail_w >= 1400.0;
    let right_w = if show_drawer_labels { 326.0 } else { 156.0 };
    let left_w = (avail_w - right_w - 6.0).max(160.0);

    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.spacing_mut().slider_width = 58.0;

        ui.allocate_ui_with_layout(
            Vec2::new(left_w, row_h),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                egui::ScrollArea::horizontal()
                    .id_salt("hdr-left-hscroll")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            ui.spacing_mut().slider_width = 58.0;

                // Left: Start screen button + App mark + project title + File & Undo controls
                if kit::icon_button(ui, icons::HOUSE, "Start screen").clicked() {
                    st.actions.push(AppAction::GoHome);
                }
                if let Some(tex) = icon {
                    ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::splat(24.0)));
                }
                let title_max_w = if avail_w >= 1280.0 { 116.0 } else { 90.0 };
                if let Some(mut buf) = st.renaming_song.take() {
                    let te = ui.add(
                        TextEdit::singleline(&mut buf)
                            .desired_width(title_max_w)
                            .font(egui::FontId::new(14.5, kit::display_family())),
                    );
                    let cancel = ui.input(|i| i.key_pressed(Key::Escape));
                    let commit = ui.input(|i| i.key_pressed(Key::Enter)) || te.lost_focus();
                    if commit && !cancel {
                        let clean = buf.trim();
                        if !clean.is_empty() && clean != st.song.title {
                            st.push_undo("Rename Song");
                            st.song.title = clean.to_string();
                        }
                    } else if !cancel {
                        st.renaming_song = Some(buf);
                    }
                } else {
                    let title_label = if st.dirty {
                        format!("{} •", st.song.title)
                    } else {
                        st.song.title.clone()
                    };
                    let title_resp = ui
                        .allocate_ui_with_layout(
                            Vec2::new(title_max_w, 26.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(kit::display(title_label, 15.0))
                                        .truncate()
                                        .sense(egui::Sense::click()),
                                )
                            },
                        )
                        .inner
                        .on_hover_text("Click to rename song");
                    if title_resp.clicked() {
                        st.renaming_song = Some(st.song.title.clone());
                    }
                }
                ui.separator();

                if kit::icon_button(ui, icons::FILE_PLUS, &format!("New from template ({})", cmd_key("N"))).clicked()
                {
                    st.actions.push(AppAction::OpenDialog(Dialog::Templates));
                }
                if kit::icon_button(ui, icons::FOLDER_OPEN, &format!("Open project ({})", cmd_key("O"))).clicked()
                {
                    st.actions.push(AppAction::OpenProjectDialog);
                }
                if kit::icon_button(ui, icons::FLOPPY_DISK, &format!("Save project ({})", cmd_key("S"))).clicked() {
                    st.actions.push(AppAction::SaveProject);
                }
                if kit::icon_button(ui, icons::EXPORT, &format!("Export song ({})", cmd_key("E"))).clicked()
                {
                    st.actions.push(AppAction::OpenDialog(Dialog::Export));
                }

                ui.separator();
                let undo_tip = st
                    .history
                    .undo_label()
                    .map(|l| format!("Undo {l} ({})", cmd_key("Z")))
                    .unwrap_or_else(|| "Undo".to_string());
                if kit::icon_button_sized(
                    ui,
                    icons::ARROW_COUNTER_CLOCKWISE,
                    &undo_tip,
                    18.0,
                    st.history.can_undo(),
                    Some("make a change first"),
                )
                .clicked()
                {
                    st.actions.push(AppAction::Undo);
                }
                let redo_tip = st
                    .history
                    .redo_label()
                    .map(|l| format!("Redo {l} ({})", cmd_key("Shift+Z")))
                    .unwrap_or_else(|| "Redo".to_string());
                if kit::icon_button_sized(
                    ui,
                    icons::ARROW_CLOCKWISE,
                    &redo_tip,
                    18.0,
                    st.history.can_redo(),
                    Some("undo something first"),
                )
                .clicked()
                {
                    st.actions.push(AppAction::Redo);
                }

                ui.separator();

                // Transport controls
                if kit::icon_button(ui, icons::SKIP_BACK, "Rewind to start (Home)").clicked() {
                    st.actions.push(AppAction::Rewind);
                }
                let play_tip = if playing { "Pause (Space)" } else { "Play (Space)" };
                if play_pause_button(ui, playing, play_tip, 34.0, &p).clicked() {
                    st.actions.push(AppAction::PlayPause);
                }
                if kit::icon_button(ui, icons::STOP, "Stop and return to start").clicked() {
                    st.actions.push(AppAction::Stop);
                }

                // Record button
                let rec_col = if recording {
                    Color32::from_rgb(0xD9, 0x45, 0x45)
                } else {
                    p.fg
                };
                let rec_tip = if recording {
                    "Stop recording (R)"
                } else {
                    "Record onto selected track (R)"
                };
                let (rec_rect, rec_resp) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
                if ui.is_rect_visible(rec_rect) {
                    if rec_resp.hovered() || recording {
                        let bg = if recording {
                            kit::mix(p.header_bg, Color32::from_rgb(0xD9, 0x45, 0x45), 0.25)
                        } else {
                            p.hover
                        };
                        ui.painter().circle_filled(rec_rect.center(), 14.0, bg);
                    }
                    ui.painter().circle_filled(rec_rect.center(), 6.5, rec_col);
                }
                if rec_resp.on_hover_text(rec_tip).clicked() {
                    st.actions.push(AppAction::ToggleRecord);
                }

                // Loop toggle
                let loop_btn = toggle_chip(
                    ui,
                    icons::REPEAT,
                    "",
                    st.song.loop_enabled,
                    "Cycle loop region (L)",
                    &p,
                );
                if loop_btn.clicked() {
                    st.push_undo("Toggle Loop");
                    st.song.loop_enabled = !st.song.loop_enabled;
                    st.actions.push(AppAction::SyncAudio);
                }

                // LCD Readout Capsule: Bar.Beat | Time | BPM | Key | Metronome
                egui::Frame::new()
                    .fill(p.view_bg)
                    .corner_radius(CornerRadius::same(10))
                    .stroke(Stroke::new(1.0, p.line))
                    .inner_margin(Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.spacing_mut().button_padding = Vec2::new(5.0, 2.0);
                        ui.spacing_mut().interact_size.y = 24.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let beat = st.engine.playhead_beat;
                            let bar_tip = format!("Bar . Beat . Step ({})", st.song.format_time(beat));
                            if st.engine.count_in_beats_left > 0.0 {
                                let left = st.engine.count_in_beats_left.ceil() as u32;
                                ui.label(
                                    RichText::new(format!("Count {left}"))
                                        .monospace()
                                        .strong()
                                        .color(p.accent),
                                );
                            } else {
                                ui.label(
                                    RichText::new(st.song.format_bar_beat(beat))
                                        .monospace()
                                        .strong()
                                        .size(13.0),
                                )
                                .on_hover_text(bar_tip);
                            }
                            if show_clock {
                                ui.label(
                                    RichText::new(st.song.format_time(beat))
                                        .monospace()
                                        .size(12.0)
                                        .color(p.muted),
                                );
                            }
                            ui.separator();

                            // BPM
                            let old_bpm = st.song.bpm;
                            let bpm_resp = ui
                                .add(
                                    DragValue::new(&mut st.song.bpm)
                                        .range(40.0..=220.0)
                                        .speed(0.4)
                                        .suffix(" BPM")
                                        .fixed_decimals(0),
                                )
                                .on_hover_text("Drag or click to change tempo (40–220 BPM)");
                            if (st.song.bpm - old_bpm).abs() > 0.01 || bpm_resp.drag_stopped() {
                                st.dirty = true;
                                st.actions.push(AppAction::SyncAudio);
                            }

                            // Key & Scale popup
                            let key_label = format!(
                                "{} {}",
                                rustle_core::model::NOTE_NAMES[st.song.key_root as usize % 12],
                                match st.song.scale {
                                    rustle_core::model::ScaleKind::Major => "Maj",
                                    rustle_core::model::ScaleKind::Minor => "Min",
                                    rustle_core::model::ScaleKind::PentatonicMajor => "Maj5",
                                    rustle_core::model::ScaleKind::PentatonicMinor => "Min5",
                                    rustle_core::model::ScaleKind::Dorian => "Dor",
                                    rustle_core::model::ScaleKind::Mixolydian => "Mix",
                                }
                            );
                            let key_btn = ui
                                .button(RichText::new(key_label).size(12.0))
                                .on_hover_text("Song key and scale");
                            egui::Popup::menu(&key_btn).show(|ui| {
                                ui.label(RichText::new("Key").small().color(p.muted));
                                ui.horizontal_wrapped(|ui| {
                                    ui.set_max_width(210.0);
                                    for (idx, name) in rustle_core::model::NOTE_NAMES.iter().enumerate() {
                                        let on = st.song.key_root as usize == idx;
                                        if ui.selectable_label(on, *name).clicked() {
                                            st.push_undo("Change Key");
                                            st.song.key_root = idx as u8;
                                            st.actions.push(AppAction::SyncAudio);
                                        }
                                    }
                                });
                                ui.separator();
                                ui.label(RichText::new("Scale").small().color(p.muted));
                                for sc in rustle_core::model::ScaleKind::ALL {
                                    if ui.selectable_label(st.song.scale == sc, sc.label()).clicked() {
                                        st.push_undo("Change Scale");
                                        st.song.scale = sc;
                                        st.actions.push(AppAction::SyncAudio);
                                    }
                                }
                            });

                            // Time Signature
                            let ts_label = format!("{}/{}", st.song.time_sig_num, st.song.time_sig_den);
                            let ts_btn = ui
                                .button(RichText::new(ts_label).size(12.0))
                                .on_hover_text("Time signature");
                            egui::Popup::menu(&ts_btn).show(|ui| {
                                ui.label(RichText::new("Time Signature").small().color(p.muted));
                                for (num, den, name) in [
                                    (4u8, 4u8, "4/4 (Common)"),
                                    (3, 4, "3/4 (Waltz)"),
                                    (6, 8, "6/8 (Compound)"),
                                    (5, 4, "5/4 (Odd)"),
                                ] {
                                    let on = st.song.time_sig_num == num && st.song.time_sig_den == den;
                                    if ui.selectable_label(on, name).clicked() {
                                        st.push_undo("Change Time Signature");
                                        st.song.time_sig_num = num;
                                        st.song.time_sig_den = den;
                                        st.actions.push(AppAction::SyncAudio);
                                        ui.close();
                                    }
                                }
                            });

                            // Metronome & Count-in
                            if toggle_chip(
                                ui,
                                icons::METRONOME,
                                "",
                                st.metronome,
                                "Metronome click (M)",
                                &p,
                            )
                            .clicked()
                            {
                                st.metronome = !st.metronome;
                                st.actions.push(AppAction::SyncAudio);
                            }
                            if toggle_chip(
                                ui,
                                icons::TIMER,
                                if show_count_in_label { "1·2" } else { "" },
                                st.count_in,
                                "1-bar count-in before recording",
                                &p,
                            )
                            .clicked()
                            {
                                st.count_in = !st.count_in;
                            }
                        });
                    });

                // Master output meter
                let (m_rect, m_resp) = ui.allocate_exact_size(Vec2::new(34.0, 14.0), egui::Sense::hover());
                draw_stereo_meter(
                    ui,
                    m_rect,
                    st.engine.master_peaks[0],
                    st.engine.master_peaks[1],
                    &p,
                );
                m_resp.on_hover_text("Master output level (adjust Master Volume in Sound)");
                        });
                    });
            },
        );

        // Right-aligned Drawer Toggles + Main Menu in fixed right slot
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, row_h),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let menu_btn = kit::icon_button(ui, icons::LIST, "Main menu");
                main_menu(&menu_btn, st);

                if toggle_chip(
                    ui,
                    icons::SLIDERS_HORIZONTAL,
                    if show_drawer_labels { "Sound" } else { "" },
                    st.settings.show_inspector,
                    "Show or hide the Sound & Effects panel",
                    &p,
                )
                .clicked()
                {
                    st.settings.show_inspector = !st.settings.show_inspector;
                    st.settings.save(&st.settings_path);
                }
                if toggle_chip(
                    ui,
                    icons::FADERS,
                    if show_drawer_labels { "Mix" } else { "" },
                    st.settings.show_mixer,
                    "Switch between Timeline and Mixer console",
                    &p,
                )
                .clicked()
                {
                    st.actions.push(AppAction::ToggleMixer);
                }
                if toggle_chip(
                    ui,
                    icons::PIANO_KEYS,
                    if show_drawer_labels { "Keys" } else { "" },
                    st.settings.show_keyboard,
                    "Show or hide the musical typing keyboard",
                    &p,
                )
                .clicked()
                {
                    st.settings.show_keyboard = !st.settings.show_keyboard;
                    st.settings.save(&st.settings_path);
                }
                if toggle_chip(
                    ui,
                    icons::WAVEFORM,
                    if show_drawer_labels { "Loops" } else { "" },
                    st.settings.show_loops,
                    "Show or hide the built-in loop browser",
                    &p,
                )
                .clicked()
                {
                    st.settings.show_loops = !st.settings.show_loops;
                    st.settings.save(&st.settings_path);
                }
            },
        );
    });
}

fn main_menu(button: &egui::Response, st: &mut StudioState) {
    egui::Popup::menu(button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            egui::CollapsingHeader::new(format!("{}  Theme & appearance", icons::PALETTE))
                .default_open(false)
                .show(ui, |ui| {
                    if kit::theme_picker(
                        ui,
                        &mut st.settings.theme,
                        &mut st.settings.scheme,
                        &mut st.settings.accent,
                    )
                    .changed
                    {
                        st.settings.save(&st.settings_path);
                    }
                });
        ui.separator();
        if ui
            .button(format!("{}  New from Template…", icons::FILE_PLUS))
            .clicked()
        {
            st.actions.push(AppAction::OpenDialog(Dialog::Templates));
            ui.close();
        }
        if ui
            .button(format!("{}  Open Project or MIDI…", icons::FOLDER_OPEN))
            .clicked()
        {
            st.actions.push(AppAction::OpenProjectDialog);
            ui.close();
        }
        if st.screen == Screen::Editor {
            if ui
                .button(format!("{}  Save Project", icons::FLOPPY_DISK))
                .clicked()
            {
                st.actions.push(AppAction::SaveProject);
                ui.close();
            }
            if ui
                .button(format!("{}  Save As…", icons::FLOPPY_DISK_BACK))
                .clicked()
            {
                st.actions.push(AppAction::SaveProjectAs);
                ui.close();
            }
            if ui
                .button(format!("{}  Export WAV / MP3 / MIDI…", icons::EXPORT))
                .clicked()
            {
                st.actions.push(AppAction::OpenDialog(Dialog::Export));
                ui.close();
            }
            ui.separator();
            if ui
                .button(format!("{}  Import Audio File…", icons::MUSIC_NOTES_PLUS))
                .clicked()
            {
                st.actions.push(AppAction::ImportAudioFile(None));
                ui.close();
            }
        }
        if !st.settings.recent_files.is_empty() {
            ui.separator();
            ui.label(RichText::new("Recent Projects").small().color(kit::palette(ui.ctx()).muted));
            let recents: Vec<_> = st.settings.recent_files.iter().take(5).cloned().collect();
            for rp in recents {
                let name = rp
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Song")
                    .to_string();
                if ui.button(format!("{}  {name}", icons::MUSIC_NOTES)).clicked() {
                    st.actions.push(AppAction::OpenRecentProject(rp));
                    ui.close();
                }
            }
        }
        ui.separator();
        for (icon, label, d) in [
            (icons::COMPASS, "Quick Guide", Dialog::Guide),
            (icons::KEYBOARD, "Keyboard Shortcuts", Dialog::Shortcuts),
            (icons::SCALES, "Legal & Privacy", Dialog::Legal),
            (icons::INFO, "About Rustle", Dialog::About),
        ] {
            if ui.button(format!("{icon}  {label}")).clicked() {
                st.actions.push(AppAction::OpenDialog(d));
                ui.close();
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            ui.separator();
            if ui.button(format!("{}  Quit", icons::SIGN_OUT)).clicked() {
                st.actions.push(AppAction::Quit);
                ui.close();
            }
        }
    });
}
