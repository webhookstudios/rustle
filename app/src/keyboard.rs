//! Playable on-screen and computer-typing musical keyboard bar.

use egui::{Align, Align2, Color32, CornerRadius, FontId, Key, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use rustle_core::model::note_name;
use sedge_kit::{self as kit, icons};

use crate::state::{AppAction, ArpMode, StudioState};
use crate::theme_ext::{FlowWrap, toggle_chip};

/// QWERTY key mapping across 1.5 octaves (starting at `piano_octave * 12 + 12`).
pub const KEY_MAP: &[(Key, i32, &str)] = &[
    (Key::A, 0, "A"),
    (Key::W, 1, "W"),
    (Key::S, 2, "S"),
    (Key::E, 3, "E"),
    (Key::D, 4, "D"),
    (Key::F, 5, "F"),
    (Key::T, 6, "T"),
    (Key::G, 7, "G"),
    (Key::Y, 8, "Y"),
    (Key::H, 9, "H"),
    (Key::U, 10, "U"),
    (Key::J, 11, "J"),
    (Key::K, 12, "K"),
    (Key::O, 13, "O"),
    (Key::L, 14, "L"),
    (Key::P, 15, "P"),
];

pub fn draw(ui: &mut Ui, st: &mut StudioState) {
    ui.set_max_width(ui.available_width());
    let p = kit::palette(ui.ctx());
    ui.spacing_mut().item_spacing.y = 4.0;
    let avail_w = ui.available_width();
    let show_keys_hint = avail_w >= 840.0;
    let chords_lbl = if avail_w < 700.0 { "Chords" } else { "Smart Chords" };

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.allocate_ui_with_layout(
            Vec2::new((avail_w - 34.0).max(120.0), 0.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                ui.spacing_mut().interact_size.y = 15.0;
                ui.spacing_mut().slider_rail_height = 4.0;
                ui.spacing_mut().button_padding = Vec2::new(5.0, 2.0);

                let mut flow = FlowWrap::new(ui, 8.0, 4.0, 26.0);
                        flow.item(ui, "kb-oct", 142.0, |ui| {
                            ui.label(kit::display("Keyboard", 14.5));
                            if kit::icon_button_sized(
                                ui,
                                icons::CARET_LEFT,
                                "Octave down (Z)",
                                14.0,
                                st.piano_octave > 1,
                                Some("lowest octave reached"),
                            )
                            .clicked()
                            {
                                st.piano_octave = (st.piano_octave - 1).max(1);
                            }
                            ui.label(RichText::new(format!("C{}", st.piano_octave)).small())
                                .on_hover_text(format!("Octave C{} (Z / X)", st.piano_octave));
                            if kit::icon_button_sized(
                                ui,
                                icons::CARET_RIGHT,
                                "Octave up (X)",
                                14.0,
                                st.piano_octave < 6,
                                Some("highest octave reached"),
                            )
                            .clicked()
                            {
                                st.piano_octave = (st.piano_octave + 1).min(6);
                            }
                        });
                        flow.item(ui, "kb-vel", 122.0, |ui| {
                            ui.spacing_mut().slider_width = 62.0;
                            ui.label(RichText::new("Vel").small().color(p.muted))
                                .on_hover_text("Play velocity");
                            let mut vel = st.play_velocity as i32;
                            if ui.add(egui::Slider::new(&mut vel, 20..=127)).changed() {
                                st.play_velocity = vel as u8;
                            }
                        });
                        flow.item(ui, "kb-chords", 150.0, |ui| {
                            if toggle_chip(
                                ui,
                                icons::MUSIC_NOTES,
                                chords_lbl,
                                st.settings.smart_chords,
                                "Play full in-key chords from a single key",
                                &p,
                            )
                            .clicked()
                            {
                                st.settings.smart_chords = !st.settings.smart_chords;
                                st.settings.save(&st.settings_path);
                            }
                            if st.settings.smart_chords {
                                let lbl = if st.settings.smart_chords_7th { "7th" } else { "Triad" };
                                if ui
                                    .button(lbl)
                                    .on_hover_text("Switch between 3-note triads and 4-note 7th chords")
                                    .clicked()
                                {
                                    st.settings.smart_chords_7th = !st.settings.smart_chords_7th;
                                    st.settings.save(&st.settings_path);
                                }
                            }
                        });
                        flow.item(ui, "kb-midi", 168.0, |ui| {
                            ui.label(RichText::new("MIDI").small().color(p.muted))
                                .on_hover_text("Hardware MIDI keyboard input");
                            let midi_label = st
                                .selected_midi_device
                                .as_deref()
                                .unwrap_or("Typing Only");
                            let midi_ports = st.midi_devices.clone();
                            egui::ComboBox::from_id_salt("kb-midi-in")
                                .width(104.0)
                                .selected_text(midi_label)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(st.selected_midi_device.is_none(), "Typing Only")
                                        .clicked()
                                    {
                                        st.actions.push(AppAction::SelectMidiDevice(None));
                                    }
                                    for port in midi_ports {
                                        let on = st.selected_midi_device.as_deref() == Some(port.as_str());
                                        if ui.selectable_label(on, &port).clicked() {
                                            st.actions.push(AppAction::SelectMidiDevice(Some(port)));
                                        }
                                    }
                                });
                            if kit::icon_button_sized(
                                ui,
                                icons::ARROWS_CLOCKWISE,
                                "Scan connected MIDI keyboards",
                                14.0,
                                true,
                                None,
                            )
                            .clicked()
                            {
                                st.actions.push(AppAction::RefreshMidiDevices);
                            }
                        });
                        flow.item(ui, "kb-arp", 170.0, |ui| {
                            ui.label(RichText::new("Arp").small().color(p.muted));
                            egui::ComboBox::from_id_salt("kb-arp-mode")
                                .width(64.0)
                                .selected_text(st.arp_mode.label())
                                .show_ui(ui, |ui| {
                                    for mode in ArpMode::ALL {
                                        if ui.selectable_label(st.arp_mode == mode, mode.label()).clicked() {
                                            st.arp_mode = mode;
                                        }
                                    }
                                });
                            if st.arp_mode != ArpMode::Off {
                                if ui
                                    .button(st.arp_rate.label())
                                    .on_hover_text("Cycle arpeggiator timing (1/8, 1/16, Triplet)")
                                    .clicked()
                                {
                                    st.arp_rate = st.arp_rate.next();
                                }
                                let oct_lbl = if st.arp_octaves > 1 { "2 Oct" } else { "1 Oct" };
                                if ui
                                    .button(oct_lbl)
                                    .on_hover_text("Toggle 1 or 2 octave arpeggio range")
                                    .clicked()
                                {
                                    st.arp_octaves = if st.arp_octaves > 1 { 1 } else { 2 };
                                }
                            }
                        });
                        flow.item(ui, "kb-sus", 58.0, |ui| {
                            if toggle_chip(
                                ui,
                                icons::ARROW_CLOCKWISE,
                                "Sus",
                                st.sustain_pedal,
                                "Sustain pedal (Tab or MIDI CC64)",
                                &p,
                            )
                            .clicked()
                            {
                                st.actions.push(AppAction::SetSustainPedal(!st.sustain_pedal));
                            }
                        });
                        flow.item(ui, "kb-bend", 86.0, |ui| {
                            ui.label(RichText::new("Bend").small().color(p.muted))
                                .on_hover_text("Drag to pitch bend ±2 semitones (springs back on release)");
                            let mut bend_st = st.pitch_bend * 2.0;
                            let bend_resp = ui.add(
                                egui::DragValue::new(&mut bend_st)
                                    .range(-2.0..=2.0)
                                    .speed(0.06)
                                    .suffix(" st")
                                    .fixed_decimals(1),
                            );
                            if bend_resp.changed() {
                                st.actions.push(AppAction::SetPitchBend((bend_st / 2.0).clamp(-1.0, 1.0)));
                            } else if bend_resp.drag_stopped() {
                                st.actions.push(AppAction::SetPitchBend(0.0));
                            }
                        });
                        flow.item(ui, "kb-mod", 94.0, |ui| {
                            ui.spacing_mut().slider_width = 56.0;
                            ui.label(RichText::new("Mod").small().color(p.muted))
                                .on_hover_text("Mod wheel vibrato & brightness (MIDI CC1)");
                            let mut mod_pct = st.mod_wheel * 100.0;
                            if ui
                                .add(
                                    egui::Slider::new(&mut mod_pct, 0.0..=100.0)
                                        .show_value(false)
                                        .trailing_fill(true),
                                )
                                .changed()
                            {
                                st.actions.push(AppAction::SetModWheel((mod_pct / 100.0).clamp(0.0, 1.0)));
                            }
                        });
                        if show_keys_hint {
                            flow.item(ui, "kb-hint", 68.0, |ui| {
                                ui.label(RichText::new("Keys A–P").small().color(p.muted));
                            });
                        }
                        flow.finish(ui);
            },
        );
        ui.allocate_ui_with_layout(
            Vec2::new(30.0, 26.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                if kit::icon_button(ui, icons::CARET_DOWN, "Hide keyboard").clicked() {
                    st.settings.show_keyboard = false;
                }
            },
        );
    });

    ui.add_space(2.0);
    let base_pitch = ((st.piano_octave + 1) * 12).clamp(24, 84) as u8;
    let white_offsets = [0u8, 2, 4, 5, 7, 9, 11, 12, 14, 16, 17, 19, 21, 23, 24, 26, 28];
    let black_slots: &[(usize, u8)] = &[
        (0, 1),
        (1, 3),
        (3, 6),
        (4, 8),
        (5, 10),
        (7, 13),
        (8, 15),
        (10, 18),
        (11, 20),
        (12, 22),
        (14, 25),
        (15, 27),
    ];

    let kb_h = 66.0;
    let (kb_rect, kb_resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width().max(120.0), kb_h), Sense::click_and_drag());
    let painter = ui.painter();
    let white_w = kb_rect.width() / white_offsets.len() as f32;
    let black_w = white_w * 0.62;
    let black_h = kb_h * 0.56;

    let label_for = |offset: u8| -> Option<&'static str> {
        KEY_MAP
            .iter()
            .find(|(_, off, _)| *off == offset as i32)
            .map(|(_, _, lbl)| *lbl)
    };

    // Draw white keys first
    let mut key_rects: Vec<(u8, Rect, bool)> = Vec::new();
    for (i, &off) in white_offsets.iter().enumerate() {
        let pitch = base_pitch + off;
        let r = Rect::from_min_size(
            Pos2::new(kb_rect.left() + i as f32 * white_w + 1.0, kb_rect.top()),
            Vec2::new(white_w - 2.0, kb_h),
        );
        let held = st.held_notes.contains(&pitch);
        let fill = if held {
            p.accent_bg
        } else {
            Color32::from_rgb(0xF6, 0xF7, 0xF3)
        };
        let fg = if held {
            p.accent_fg
        } else {
            Color32::from_rgb(0x1E, 0x2B, 0x26)
        };
        painter.rect_filled(r, CornerRadius { nw: 2, ne: 2, sw: 6, se: 6 }, fill);
        painter.rect_stroke(
            r,
            CornerRadius { nw: 2, ne: 2, sw: 6, se: 6 },
            Stroke::new(1.0, p.line),
            egui::StrokeKind::Inside,
        );
        if let Some(lbl) = label_for(off) {
            painter.text(
                Pos2::new(r.center().x, r.bottom() - 22.0),
                Align2::CENTER_CENTER,
                lbl,
                FontId::proportional(11.0),
                kit::mix(fg, p.accent, 0.35),
            );
        }
        if off % 12 == 0 {
            painter.text(
                Pos2::new(r.center().x, r.bottom() - 8.0),
                Align2::CENTER_CENTER,
                note_name(pitch),
                FontId::proportional(9.5),
                fg,
            );
        }
        key_rects.push((pitch, r, false));
    }

    // Draw black keys on top
    for &(w_idx, off) in black_slots {
        let pitch = base_pitch + off;
        let cx = kb_rect.left() + (w_idx as f32 + 1.0) * white_w;
        let r = Rect::from_min_size(
            Pos2::new(cx - black_w * 0.5, kb_rect.top()),
            Vec2::new(black_w, black_h),
        );
        let held = st.held_notes.contains(&pitch);
        let fill = if held {
            p.accent_bg
        } else {
            Color32::from_rgb(0x21, 0x28, 0x25)
        };
        painter.rect_filled(r, CornerRadius { nw: 1, ne: 1, sw: 5, se: 5 }, fill);
        painter.rect_stroke(
            r,
            CornerRadius { nw: 1, ne: 1, sw: 5, se: 5 },
            Stroke::new(1.0, Color32::BLACK),
            egui::StrokeKind::Inside,
        );
        if let Some(lbl) = label_for(off) {
            painter.text(
                Pos2::new(r.center().x, r.bottom() - 12.0),
                Align2::CENTER_CENTER,
                lbl,
                FontId::proportional(10.0),
                Color32::WHITE,
            );
        }
        key_rects.push((pitch, r, true));
    }

    // Mouse glissando / click handling (black keys take priority over white keys)
    let mouse_pitch_id = ui.scope_id().with("kb-mouse-pitch");
    let prev_mouse_pitch: Option<u8> = ui.ctx().data(|d| d.get_temp(mouse_pitch_id));
    let mut now_pitch: Option<u8> = None;

    if (kb_resp.is_pointer_button_down_on()
        || (kb_resp.dragged() && ui.input(|i| i.pointer.primary_down())))
        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
    {
        now_pitch = key_rects
            .iter()
            .rev()
            .find(|(_, r, _)| r.contains(pos))
            .map(|(p, _, _)| *p);
    }

    if now_pitch != prev_mouse_pitch {
        if let Some(old_p) = prev_mouse_pitch {
            st.held_notes.remove(&old_p);
            st.actions.push(AppAction::LiveNoteOff { pitch: old_p });
        }
        if let Some(new_p) = now_pitch {
            st.held_notes.insert(new_p);
            st.actions.push(AppAction::LiveNoteOn {
                pitch: new_p,
                velocity: st.play_velocity,
            });
        }
        ui.ctx().data_mut(|d| {
            if let Some(np) = now_pitch {
                d.insert_temp(mouse_pitch_id, np);
            } else {
                d.remove::<u8>(mouse_pitch_id);
            }
        });
    }
}
