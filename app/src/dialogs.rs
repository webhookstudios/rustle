//! Sedge modal dialogs: Starter Templates, Export Song, Keyboard Shortcuts, Legal & Privacy, About.

use egui::{Align, CornerRadius, Layout, Margin, RichText, Stroke, Ui, Vec2};
use rustle_audio::{ExportFormat, ExportLoudness, ExportRange};
use rustle_core::templates::TEMPLATES;
use sedge_kit::{self as kit, icons};

use crate::state::{AppAction, Dialog, StudioState};
use crate::theme_ext::cmd_key;

pub fn draw(ctx: &egui::Context, st: &mut StudioState, icon: Option<&egui::TextureHandle>) {
    let Some(dialog) = st.dialog else {
        return;
    };
    let p = kit::palette(ctx);
    let mut open = true;

    let title = match dialog {
        Dialog::Templates => "Start a Song",
        Dialog::Export => "Export Song",
        Dialog::Shortcuts => "Keyboard Shortcuts",
        Dialog::Guide => "Quick Guide",
        Dialog::Legal => "Legal & Privacy",
        Dialog::About => "About Rustle",
    };

    let width: f32 = match dialog {
        Dialog::Templates => 540.0,
        Dialog::Export => 440.0,
        Dialog::Shortcuts => 460.0,
        Dialog::Guide => 520.0,
        Dialog::Legal => 480.0,
        Dialog::About => 380.0,
    };

    let screen_r = ctx.content_rect();
    let max_dlg_w = width.min((screen_r.width() - 32.0).max(280.0));
    let max_dlg_h = (screen_r.height() - 100.0).max(200.0);

    egui::Window::new(title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(max_dlg_w)
        .max_width(max_dlg_w)
        .frame(
            egui::Frame::window(&ctx.global_style())
                .fill(p.popover_bg)
                .stroke(Stroke::new(1.0, p.line))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(18)),
        )
        .show(ctx, |ui| {
            ui.set_min_width((max_dlg_w - 36.0).max(240.0));
            egui::ScrollArea::vertical()
                .id_salt(("dlg-scroll", title))
                .max_height(max_dlg_h)
                .show(ui, |ui| match dialog {
                    Dialog::Templates => draw_templates(ui, st, &p),
                    Dialog::Export => draw_export(ui, st, &p),
                    Dialog::Shortcuts => draw_shortcuts(ui, &p),
                    Dialog::Guide => draw_guide(ui, st, &p),
                    Dialog::Legal => draw_legal(ui, &p),
                    Dialog::About => draw_about(ui, st, icon, &p),
                });
        });

    if !open {
        st.actions.push(AppAction::CloseDialog);
    }
}

fn draw_templates(ui: &mut Ui, st: &mut StudioState, p: &kit::Palette) {
    ui.label(
        RichText::new("Pick a starter song or begin with a blank studio.")
            .color(p.muted),
    );
    ui.add_space(12.0);
    for t in TEMPLATES {
        kit::card(ui)
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                let btn_w = 78.0;
                let text_w = (ui.available_width() - btn_w - 16.0).max(120.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(kit::display(t.name, 16.0));
                                kit::badge(ui, &format!("{} BPM", t.bpm));
                                kit::badge(ui, t.key);
                            });
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(RichText::new(t.description).small().color(p.muted))
                                    .wrap(),
                            );
                        },
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(btn_w, 36.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            if kit::suggested_button(ui, "Open").clicked() {
                                st.actions.push(AppAction::NewTemplate(t.id));
                                st.actions.push(AppAction::CloseDialog);
                            }
                        },
                    );
                });
            });
        ui.add_space(8.0);
    }
}

fn draw_export(ui: &mut Ui, st: &mut StudioState, p: &kit::Palette) {
    ui.label(
        RichText::new("Mix down your song right on your own computer.")
            .color(p.muted),
    );
    ui.add_space(10.0);

    ui.label(RichText::new("Format").small().color(p.muted));
    ui.horizontal_wrapped(|ui| {
        for fmt in ExportFormat::ALL {
            let on = st.export_format == fmt;
            if ui.selectable_label(on, fmt.label()).clicked() {
                st.export_format = fmt;
            }
        }
    });
    if st.export_format == ExportFormat::Mp3 {
        ui.label(
            RichText::new("MP3 export uses FFmpeg if installed on your system.")
                .small()
                .color(p.muted),
        );
    }

    ui.add_space(8.0);
    ui.label(RichText::new("Length").small().color(p.muted));
    ui.horizontal(|ui| {
        if ui
            .selectable_label(st.export_range == ExportRange::WholeSong, "Whole Song")
            .clicked()
        {
            st.export_range = ExportRange::WholeSong;
        }
        if ui
            .selectable_label(st.export_range == ExportRange::LoopRegion, "Loop Region")
            .clicked()
        {
            st.export_range = ExportRange::LoopRegion;
        }
    });

    if st.export_format != ExportFormat::Midi {
        ui.add_space(8.0);
        ui.label(RichText::new("Loudness").small().color(p.muted));
        ui.horizontal_wrapped(|ui| {
            for mode in ExportLoudness::ALL {
                if ui
                    .selectable_label(st.export_loudness == mode, mode.label())
                    .clicked()
                {
                    st.export_loudness = mode;
                }
            }
        });
    }

    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let btn = ui.add_enabled(
                !st.exporting,
                egui::Button::new(
                    RichText::new(if st.exporting { "Exporting…" } else { "Export File…" })
                        .color(p.accent_fg)
                        .strong(),
                )
                .fill(p.accent_bg)
                .corner_radius(CornerRadius::same(10)),
            );
            if btn.clicked() {
                st.actions.push(AppAction::RunExport);
            }
            let stems_btn = ui
                .add_enabled(
                    !st.exporting,
                    egui::Button::new("Export Stems…").corner_radius(CornerRadius::same(10)),
                )
                .on_hover_text("Export each audible track as an aligned WAV file into a folder");
            if stems_btn.clicked() {
                st.actions.push(AppAction::RunStemExport);
            }
            if ui.button("Cancel").clicked() {
                st.actions.push(AppAction::CloseDialog);
            }
        });
    });
}

fn draw_shortcuts(ui: &mut Ui, p: &kit::Palette) {
    let rows = [
        ("Play / Pause", "Space"),
        ("Record / Stop Recording", "R"),
        ("Rewind to Start", "Home"),
        ("Toggle Loop Region", "L"),
        ("Toggle Metronome", "M"),
        ("Play Musical Notes", "A – P (when Keyboard is active)"),
        ("Octave Down / Up", "Z / X"),
        ("New Song from Template", &cmd_key("N")),
        ("Open Project or MIDI", &cmd_key("O")),
        ("Save Project", &cmd_key("S")),
        ("Export Song", &cmd_key("E")),
        ("Undo / Redo", &format!("{} / {}", cmd_key("Z"), cmd_key("Shift+Z"))),
        ("Copy / Paste Clips or Notes", &format!("{} / {}", cmd_key("C"), cmd_key("V"))),
        ("Loop Section Marker", "Shift + Click Marker"),
        ("Zoom Timeline", &format!("{} + Scroll", cmd_key("Wheel"))),
        ("Delete Selected Clip", "Delete / Backspace"),
    ];
    egui::Grid::new("shortcuts-grid")
        .num_columns(2)
        .spacing(Vec2::new(24.0, 6.0))
        .show(ui, |ui| {
            for (action, keys) in rows {
                ui.label(action);
                ui.label(RichText::new(keys).monospace().color(p.accent));
                ui.end_row();
            }
        });
}

fn draw_guide(ui: &mut Ui, st: &mut StudioState, p: &kit::Palette) {
    ui.label(
        RichText::new("Everything you need to sketch, mix, and export your music.")
            .color(p.muted),
    );
    ui.add_space(10.0);

    let cards = [
        (
            icons::ROWS,
            "Timeline & Sections",
            "Double-click any track lane to create a clip, or drag audio, MIDI, and SoundFont (.sf2) files right onto the timeline. Click section markers below the ruler to jump, or Shift+Click a marker to loop that section.",
        ),
        (
            icons::WAVEFORM,
            "Loops, Beats & Samples",
            "Audition built-in loops on the left and drag them onto any bar. In the Drum Sequencer, try built-in Patterns or right-click any drum name to load your own .wav sample.",
        ),
        (
            icons::PIANO_KEYS,
            "Keys, Smart Chords & MIDI",
            "Play notes live with keys A–P or connect a USB MIDI keyboard in the Keys bar. Turn on Smart Chords to trigger full in-key triads or 7th chords with one finger.",
        ),
        (
            icons::FADERS,
            "Sound, EQ & Export",
            "Shape tracks in the Sound panel with Quick Character presets, the 3-band EQ curve, Chorus, Compressor, and Lo-Fi Tape. Switch to Mix for console faders, then Export to WAV, MP3, or MIDI.",
        ),
    ];

    for (ic, heading, body) in cards {
        kit::card(ui).inner_margin(Margin::same(11)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(ic).size(16.0).color(p.accent));
                ui.label(kit::display(heading, 15.0));
            });
            ui.add_space(2.0);
            ui.label(RichText::new(body).small().color(p.muted));
        });
        ui.add_space(6.0);
    }

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if kit::suggested_button(ui, "Got It").clicked() {
                st.actions.push(AppAction::CloseDialog);
            }
        });
    });
}

fn draw_legal(ui: &mut Ui, p: &kit::Palette) {
    ui.label(kit::display("Privacy", 15.0));
    ui.label(
        RichText::new(
            "Rustle works completely offline on your computer. Your songs, recordings, and audio files are never uploaded or tracked.",
        )
        .color(p.muted),
    );
    ui.add_space(10.0);
    ui.label(kit::display("Credits & Licenses", 15.0));
    ui.label(
        RichText::new(
            "• Rustle — Copyright 2026 Kaleb Schuster (webhookstudios), MIT License.\n\
             • Young Serif & Public Sans fonts — SIL Open Font License 1.1.\n\
             • Phosphor Icons — MIT License.\n\
             • Built in pure Rust with egui, eframe, cpal, symphonia, and rfd.",
        )
        .small()
        .color(p.muted),
    );
}

fn draw_about(
    ui: &mut Ui,
    st: &mut StudioState,
    icon: Option<&egui::TextureHandle>,
    p: &kit::Palette,
) {
    ui.vertical_centered(|ui| {
        if let Some(tex) = icon {
            ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::splat(96.0)));
        }
        ui.add_space(8.0);
        ui.label(kit::display("Rustle", 24.0));
        ui.label(
            RichText::new(format!("Version {}", rustle_core::VERSION))
                .small()
                .color(p.muted),
        );
        ui.add_space(6.0);
        ui.label("Make music with loops, beats and instruments.");
        ui.add_space(4.0);
        ui.label(
            RichText::new("Part of the Sedge family of webhookstudios apps.")
                .small()
                .color(p.muted),
        );
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button(format!("{}  Website", icons::GLOBE)).clicked() {
                st.actions.push(AppAction::OpenUrl(
                    "https://webhookstudioapps.netlify.app".to_string(),
                ));
            }
            if ui.button(format!("{}  Source & Issues", icons::CODE)).clicked() {
                st.actions.push(AppAction::OpenUrl(
                    "https://github.com/webhookstudios/rustle".to_string(),
                ));
            }
        });
    });
}
