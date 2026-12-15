//! Vertical channel-strip Mixer console view for tracks and master output.

use egui::{Align, Color32, CornerRadius, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use rustle_core::model::TrackKind;
use sedge_kit::{self as kit, Palette, icons};

use crate::state::{AppAction, StudioState};
use crate::theme_ext::{pill_toggle, track_color};

pub fn draw(ui: &mut Ui, st: &mut StudioState) {
    ui.set_max_width(ui.available_width());
    let p = kit::palette(ui.ctx());
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.label(kit::display("Mixer", 18.0));
        if ui.available_width() >= 640.0 {
            ui.label(
                RichText::new("Adjust track levels, pan, and space sends across your song.")
                    .small()
                    .color(p.muted),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(12.0);
            if ui.button(format!("{}  Back to Timeline", icons::ROWS)).clicked() {
                st.settings.show_mixer = false;
            }
        });
    });
    ui.add_space(6.0);
    ui.separator();

    let track_ids: Vec<u64> = st.song.tracks.iter().map(|t| t.id).collect();
    let peaks = st.engine.track_peaks.clone();

    ScrollArea::both()
        .id_salt("mixer-hscroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(10.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.add_space(8.0);

                for (idx, tid) in track_ids.into_iter().enumerate() {
                    let selected = st.selected_track_id == Some(tid);
                    let (
                        color_idx,
                        kind,
                        name,
                        preset,
                        mut vol,
                        mut pan,
                        mut mute,
                        mut solo,
                        mut armed,
                        mut rev,
                        mut delay,
                        has_auto,
                    ) = {
                        let t = &st.song.tracks[idx];
                        (
                            t.color_index,
                            t.kind,
                            t.name.clone(),
                            t.preset_label(),
                            t.volume,
                            t.pan,
                            t.mute,
                            t.solo,
                            t.armed,
                            t.fx.reverb_send,
                            t.fx.delay_send,
                            t.automation.iter().any(|l| l.enabled && !l.points.is_empty()),
                        )
                    };
                    let t_col = track_color(color_idx);
                    let peak = peaks.get(&tid).copied().unwrap_or(0.0);

                    let strip_frame = egui::Frame::new()
                        .fill(if selected {
                            kit::mix(p.card_bg, t_col, if p.dark { 0.14 } else { 0.08 })
                        } else {
                            p.card_bg
                        })
                        .corner_radius(CornerRadius::same(12))
                        .stroke(Stroke::new(if selected { 1.8 } else { 1.0 }, if selected { t_col } else { p.line }))
                        .inner_margin(Margin::same(10));

                    strip_frame.show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(136.0);
                            ui.set_min_height((ui.available_height() - 18.0).max(320.0));
                            ui.spacing_mut().interact_size = Vec2::new(15.0, 15.0);
                            ui.spacing_mut().slider_rail_height = 4.0;
                            ui.spacing_mut().button_padding = Vec2::new(6.0, 2.0);

                            // Top colored bar
                            let (bar_r, _) = ui.allocate_exact_size(Vec2::new(136.0, 5.0), Sense::hover());
                            ui.painter().rect_filled(bar_r, CornerRadius::same(3), t_col);
                            ui.add_space(4.0);

                            // Title & preset
                            let kind_icon = match kind {
                                TrackKind::Drums => icons::DISC,
                                TrackKind::Instrument => icons::PIANO_KEYS,
                                TrackKind::Audio => icons::MICROPHONE,
                            };
                            let hdr = ui.horizontal(|ui| {
                                ui.label(RichText::new(kind_icon).size(14.0).color(t_col));
                                ui.add(egui::Label::new(RichText::new(&name).strong().size(13.0)).truncate());
                            });
                            if hdr.response.interact(Sense::click()).clicked() {
                                st.select_track(tid);
                            }
                            ui.add(egui::Label::new(RichText::new(preset).small().color(p.muted)).truncate());
                            ui.add_space(6.0);

                            // M / S / R pills
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                if pill_toggle(ui, "M", mute, Color32::from_rgb(0x47, 0x7A, 0xA8), "Mute", &p).clicked() {
                                    mute = !mute;
                                    st.push_undo("Toggle Mute");
                                    if let Some(t) = st.song.find_track_mut(tid) {
                                        t.mute = mute;
                                    }
                                    st.actions.push(AppAction::SyncAudio);
                                }
                                if pill_toggle(ui, "S", solo, Color32::from_rgb(0xC9, 0x8B, 0x2E), "Solo", &p).clicked() {
                                    solo = !solo;
                                    st.push_undo("Toggle Solo");
                                    if let Some(t) = st.song.find_track_mut(tid) {
                                        t.solo = solo;
                                    }
                                    st.actions.push(AppAction::SyncAudio);
                                }
                                if pill_toggle(ui, "R", armed, Color32::from_rgb(0xD9, 0x45, 0x45), "Record Arm", &p).clicked() {
                                    armed = !armed;
                                    st.push_undo("Toggle Record Arm");
                                    for t in &mut st.song.tracks {
                                        if t.id == tid {
                                            t.armed = armed;
                                        } else if armed {
                                            t.armed = false;
                                        }
                                    }
                                }
                                if has_auto {
                                    kit::badge(ui, "A");
                                }
                            });
                            ui.add_space(8.0);

                            // Vertical fader + live meter side-by-side
                            let fader_h = (ui.available_height() - 182.0).clamp(92.0, 178.0);
                            ui.horizontal(|ui| {
                                ui.add_space(28.0);
                                let old_v = vol;
                                let fader = egui::Slider::new(&mut vol, 0.0..=1.2)
                                    .vertical()
                                    .show_value(false)
                                    .trailing_fill(true);
                                ui.spacing_mut().slider_width = fader_h;
                                let resp = ui.add(fader).on_hover_text(format!("{}%", (vol * 100.0).round()));
                                if (vol - old_v).abs() > 0.004 || resp.drag_stopped() {
                                    if let Some(t) = st.song.find_track_mut(tid) {
                                        t.volume = vol;
                                    }
                                    st.dirty = true;
                                    st.actions.push(AppAction::SyncAudio);
                                }
                                ui.add_space(10.0);
                                let (m_rect, _) = ui.allocate_exact_size(Vec2::new(14.0, fader_h), Sense::hover());
                                draw_vertical_meter(ui, m_rect, peak, &p);
                            });

                            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                                ui.label(RichText::new(format!("{}%", (vol * 100.0).round())).small().monospace());
                            });
                            ui.add_space(4.0);

                            // Pan & sends
                            ui.spacing_mut().slider_width = 74.0;
                            let old_p = pan;
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Pan").small().color(p.muted));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.add(egui::Slider::new(&mut pan, -1.0..=1.0).show_value(false)).changed()
                                        && (pan - old_p).abs() > 0.005
                                    {
                                        if let Some(t) = st.song.find_track_mut(tid) {
                                            t.pan = pan;
                                        }
                                        st.dirty = true;
                                        st.actions.push(AppAction::SyncAudio);
                                    }
                                });
                            });
                            let old_r = rev;
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Rev").small().color(p.muted));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.add(egui::Slider::new(&mut rev, 0.0..=1.0).show_value(false)).changed()
                                        && (rev - old_r).abs() > 0.005
                                    {
                                        if let Some(t) = st.song.find_track_mut(tid) {
                                            t.fx.reverb_send = rev;
                                        }
                                        st.dirty = true;
                                        st.actions.push(AppAction::SyncAudio);
                                    }
                                });
                            });
                            let old_d = delay;
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Echo").small().color(p.muted));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.add(egui::Slider::new(&mut delay, 0.0..=1.0).show_value(false)).changed()
                                        && (delay - old_d).abs() > 0.005
                                    {
                                        if let Some(t) = st.song.find_track_mut(tid) {
                                            t.fx.delay_send = delay;
                                        }
                                        st.dirty = true;
                                        st.actions.push(AppAction::SyncAudio);
                                    }
                                });
                            });
                        });
                    });
                }

                // Master Strip on the right
                let master_frame = egui::Frame::new()
                    .fill(p.sidebar_bg)
                    .corner_radius(CornerRadius::same(12))
                    .stroke(Stroke::new(1.5, p.accent_bg))
                    .inner_margin(Margin::same(10));

                master_frame.show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(148.0);
                        ui.set_min_height((ui.available_height() - 18.0).max(320.0));
                        ui.spacing_mut().interact_size = Vec2::new(15.0, 15.0);
                        ui.spacing_mut().slider_rail_height = 4.0;
                        ui.spacing_mut().button_padding = Vec2::new(6.0, 2.0);
                        let (bar_r, _) = ui.allocate_exact_size(Vec2::new(148.0, 5.0), Sense::hover());
                        ui.painter().rect_filled(bar_r, CornerRadius::same(3), p.accent_bg);
                        ui.add_space(4.0);
                        ui.label(kit::display("Master", 15.0));
                        ui.label(RichText::new("Stereo Output").small().color(p.muted));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if pill_toggle(
                                ui,
                                "Glue",
                                st.song.master_glue,
                                p.accent_bg,
                                "Gentle stereo bus glue compression",
                                &p,
                            )
                            .clicked()
                            {
                                st.push_undo("Toggle Master Glue");
                                st.song.master_glue = !st.song.master_glue;
                                st.actions.push(AppAction::SyncAudio);
                            }
                            if pill_toggle(
                                ui,
                                "Limit",
                                st.song.master_limiter,
                                Color32::from_rgb(0xC9, 0x8B, 0x2E),
                                "Brickwall ceiling limiter to prevent clipping",
                                &p,
                            )
                            .clicked()
                            {
                                st.push_undo("Toggle Master Limiter");
                                st.song.master_limiter = !st.song.master_limiter;
                                st.actions.push(AppAction::SyncAudio);
                            }
                        });
                        ui.add_space(6.0);

                        let fader_h = (ui.available_height() - 182.0).clamp(92.0, 178.0);
                        let mut mv = st.song.master_volume;
                        ui.horizontal(|ui| {
                            ui.add_space(24.0);
                            ui.spacing_mut().slider_width = fader_h;
                            let resp = ui.add(
                                egui::Slider::new(&mut mv, 0.0..=1.2)
                                    .vertical()
                                    .show_value(false)
                                    .trailing_fill(true),
                            );
                            if (mv - st.song.master_volume).abs() > 0.004 || resp.drag_stopped() {
                                st.song.master_volume = mv;
                                st.dirty = true;
                                st.actions.push(AppAction::SyncAudio);
                            }
                            ui.add_space(10.0);
                            let (l_rect, _) = ui.allocate_exact_size(Vec2::new(10.0, fader_h), Sense::hover());
                            draw_vertical_meter(ui, l_rect, st.engine.master_peaks[0], &p);
                            let (r_rect, _) = ui.allocate_exact_size(Vec2::new(10.0, fader_h), Sense::hover());
                            draw_vertical_meter(ui, r_rect, st.engine.master_peaks[1], &p);
                        });

                        ui.with_layout(Layout::top_down(Align::Center), |ui| {
                            ui.label(RichText::new(format!("{}%", (mv * 100.0).round())).small().monospace());
                        });
                        ui.add_space(4.0);

                        ui.spacing_mut().slider_width = 74.0;
                        let mut mrev = st.song.master_reverb;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Rev").small().color(p.muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add(egui::Slider::new(&mut mrev, 0.0..=1.0).show_value(false)).changed() {
                                    st.song.master_reverb = mrev;
                                    st.dirty = true;
                                    st.actions.push(AppAction::SyncAudio);
                                }
                            });
                        });
                        let mut sw = st.song.swing;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Swing").small().color(p.muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add(egui::Slider::new(&mut sw, 0.0..=0.5).show_value(false)).changed() {
                                    st.song.swing = sw;
                                    st.dirty = true;
                                    st.actions.push(AppAction::SyncAudio);
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new("Fade Out").small().color(p.muted));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            ui.spacing_mut().button_padding = Vec2::new(4.0, 2.0);
                            let bpb = st.song.beats_per_bar();
                            for (lbl, bars) in [("Off", 0.0), ("1B", 1.0), ("2B", 2.0), ("4B", 4.0)] {
                                let target = bars * bpb;
                                let on = (st.song.master_fade_out_beats - target).abs() < 0.05;
                                if ui.selectable_label(on, lbl).clicked() {
                                    st.push_undo("Master Fade-Out");
                                    st.song.master_fade_out_beats = target;
                                    st.actions.push(AppAction::SyncAudio);
                                }
                            }
                        });
                    });
                });

                ui.add_space(8.0);
            });
        });
}

fn draw_vertical_meter(ui: &mut Ui, rect: Rect, level: f32, p: &Palette) {
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(3),
        kit::mix(p.view_bg, p.fg, if p.dark { 0.08 } else { 0.06 }),
    );
    let c = level.clamp(0.0, 1.0);
    if c > 0.005 {
        let h = rect.height() * c;
        let fill_r = Rect::from_min_max(
            egui::pos2(rect.left(), rect.bottom() - h),
            rect.right_bottom(),
        );
        let col = if c > 0.90 {
            Color32::from_rgb(0xD9, 0x53, 0x4F)
        } else if c > 0.72 {
            Color32::from_rgb(0xD9, 0x9B, 0x2E)
        } else {
            p.accent_bg
        };
        painter.rect_filled(fill_r, CornerRadius::same(2), col);
    }
}
