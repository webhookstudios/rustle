//! Multi-track arrangement timeline: track headers, automation lanes, marquee select, loop drop.

use std::collections::BTreeMap;

use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    TextEdit, Ui, Vec2,
};
use rustle_core::loops;
use rustle_core::model::{AutomationParam, Clip, ClipContent, DRUM_ROWS, MAX_DRUM_STEPS, TrackKind};
use sedge_kit::{self as kit, Palette, icons};

use crate::state::{AppAction, StudioState};
use crate::theme_ext::{clip_fill, clip_stroke, draw_mono_meter, pill_toggle, track_color};

const HEADER_W: f32 = 248.0;
const RULER_H: f32 = 30.0;
const MARKER_H: f32 = 26.0;
const ROW_H: f32 = 92.0;
const AUTO_H: f32 = 58.0;

#[derive(Clone, Copy)]
enum DragMode {
    Move { orig_start: f64, grab_beat: f64 },
    Resize { orig_len: f64, grab_beat: f64 },
}

pub fn draw(ui: &mut Ui, st: &mut StudioState) {
    ui.set_max_width(ui.available_width());
    let p = kit::palette(ui.ctx());
    let avail = ui.available_rect_before_wrap();
    let header_w = if avail.width() < 520.0 {
        206.0
    } else {
        HEADER_W
    }
    .min((avail.width() * 0.54).max(168.0));

    let top_rect = Rect::from_min_size(avail.min, Vec2::new(avail.width(), RULER_H));
    let left_top = Rect::from_min_size(top_rect.min, Vec2::new(header_w, RULER_H));
    let right_top = Rect::from_min_max(
        Pos2::new(top_rect.left() + header_w, top_rect.top()),
        top_rect.right_bottom(),
    );

    ui.painter().rect_filled(left_top, CornerRadius::ZERO, p.sidebar_bg);
    ui.painter().line_segment(
        [left_top.left_bottom(), left_top.right_bottom()],
        Stroke::new(1.0, p.line),
    );
    ui.painter().line_segment(
        [left_top.right_top(), left_top.right_bottom()],
        Stroke::new(1.0, p.line),
    );
    let mut left_top_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left_top.shrink2(Vec2::new(6.0, 2.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    left_top_ui.set_clip_rect(left_top_ui.clip_rect().intersect(left_top));
    draw_track_toolbar(&mut left_top_ui, st, &p);

    ui.painter().rect_filled(right_top, CornerRadius::ZERO, p.header_bg);
    ui.painter().line_segment(
        [right_top.left_bottom(), right_top.right_bottom()],
        Stroke::new(1.0, p.line),
    );
    draw_ruler(ui, right_top, st, &p);

    // Arrangement Section Marker strip directly under the ruler
    let marker_row_rect = Rect::from_min_size(
        Pos2::new(avail.left(), top_rect.bottom()),
        Vec2::new(avail.width(), MARKER_H),
    );
    let left_marker = Rect::from_min_size(marker_row_rect.min, Vec2::new(header_w, MARKER_H));
    let right_marker = Rect::from_min_max(
        Pos2::new(marker_row_rect.left() + header_w, marker_row_rect.top()),
        marker_row_rect.right_bottom(),
    );
    ui.painter().rect_filled(left_marker, CornerRadius::ZERO, p.sidebar_bg);
    ui.painter().line_segment(
        [left_marker.left_bottom(), left_marker.right_bottom()],
        Stroke::new(1.0, p.line),
    );
    ui.painter().line_segment(
        [left_marker.right_top(), left_marker.right_bottom()],
        Stroke::new(1.0, p.line),
    );
    let mut left_m_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left_marker.shrink2(Vec2::new(8.0, 2.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    left_m_ui.set_clip_rect(left_m_ui.clip_rect().intersect(left_marker));
    left_m_ui.spacing_mut().button_padding = Vec2::new(6.0, 2.0);
    left_m_ui.spacing_mut().interact_size.y = 20.0;
    left_m_ui.label(RichText::new("Sections").small().color(p.muted));
    left_m_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui
            .add(
                egui::Button::new(RichText::new(format!("{} Section", icons::PLUS)).size(11.0))
                    .corner_radius(CornerRadius::same(5))
                    .min_size(Vec2::new(0.0, 18.0)),
            )
            .on_hover_text("Add a song section marker at playhead")
            .clicked()
        {
            st.actions.push(AppAction::AddSectionMarker {
                beat: st.snap(st.engine.playhead_beat),
                name: "Section".to_string(),
            });
        }
    });

    ui.painter()
        .rect_filled(right_marker, CornerRadius::ZERO, kit::mix(p.header_bg, p.view_bg, 0.35));
    ui.painter().line_segment(
        [right_marker.left_bottom(), right_marker.right_bottom()],
        Stroke::new(1.0, p.line),
    );
    draw_marker_strip(ui, right_marker, st, &p);

    let body_rect = Rect::from_min_max(
        Pos2::new(avail.left(), marker_row_rect.bottom()),
        avail.right_bottom(),
    );
    // Cmd/Ctrl + Scroll wheel zooms timeline horizontally when hovering lanes.
    if ui.rect_contains_pointer(body_rect) {
        let zoom_delta = ui.input(|i| {
            if i.modifiers.command || i.modifiers.ctrl {
                i.smooth_scroll_delta.y
            } else {
                0.0
            }
        });
        if zoom_delta.abs() > 0.5 {
            let factor = if zoom_delta > 0.0 { 1.08 } else { 1.0 / 1.08 };
            st.px_per_beat = (st.px_per_beat * factor).clamp(22.0, 140.0);
        }
    }
    let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body_rect));

    let rec_end = match st.record_session {
        Some(crate::state::RecordSession::Audio { start_beat, .. }) => {
            start_beat
                + st.song
                    .secs_to_beat(st.engine.live_rec_duration)
                    .max((st.engine.playhead_beat - start_beat).max(0.0))
                + 8.0
        }
        _ => 0.0,
    };
    let total_beats = (st.song.total_beats().max(rec_end) + 16.0).max(32.0);
    let canvas_w = (total_beats as f32 * st.px_per_beat).max(right_top.width());

    // Precompute vertical offsets for each track (accounting for expanded automation sub-lanes)
    let mut track_tops = Vec::with_capacity(st.song.tracks.len());
    let mut y_acc = 0.0f32;
    for t in &st.song.tracks {
        track_tops.push((t.id, y_acc, t.show_automation));
        y_acc += ROW_H + if t.show_automation { AUTO_H } else { 0.0 };
    }
    let total_h = (y_acc + 32.0).max(body_rect.height());

    ScrollArea::vertical()
        .id_salt("timeline-vscroll")
        .auto_shrink([false, false])
        .show(&mut body_ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;

                let (headers_rect, _) =
                    ui.allocate_exact_size(Vec2::new(header_w, total_h), Sense::hover());
                ui.painter().rect_filled(headers_rect, CornerRadius::ZERO, p.sidebar_bg);
                ui.painter().line_segment(
                    [headers_rect.right_top(), headers_rect.right_bottom()],
                    Stroke::new(1.0, p.line),
                );
                draw_track_headers(ui, headers_rect, &track_tops, st, &p);

                let lanes_avail_w = (body_rect.width() - header_w).max(24.0);
                let lanes_box_rect = Rect::from_min_size(
                    headers_rect.right_top(),
                    Vec2::new(lanes_avail_w, total_h),
                );
                let mut lanes_box = ui.new_child(
                    egui::UiBuilder::new().max_rect(lanes_box_rect),
                );
                lanes_box.set_clip_rect(lanes_box.clip_rect().intersect(lanes_box_rect));
                let h_out = ScrollArea::horizontal()
                    .id_salt("timeline-hscroll")
                    .auto_shrink([false, false])
                    .show(&mut lanes_box, |ui| {
                        let (canvas_rect, _) =
                            ui.allocate_exact_size(Vec2::new(canvas_w, total_h), Sense::hover());
                        draw_lanes(ui, canvas_rect, &track_tops, total_beats, st, &p);
                    });
                st.timeline_scroll_x = h_out.state.clamped_offset().x;
            });
        });
}

fn draw_track_toolbar(ui: &mut Ui, st: &mut StudioState, p: &Palette) {
    let compact = ui.available_width() < 192.0;
    ui.spacing_mut().item_spacing.x = if compact { 2.0 } else { 4.0 };
    if compact {
        ui.spacing_mut().button_padding = Vec2::new(4.0, 2.0);
    }
    let track_lbl = if compact {
        format!("{} Trk", icons::PLUS)
    } else {
        format!("{} Track", icons::PLUS)
    };
    let add_btn = ui
        .add(
            egui::Button::new(RichText::new(track_lbl).size(if compact { 11.5 } else { 12.0 }).strong().color(p.accent_fg))
                .fill(p.accent_bg)
                .corner_radius(CornerRadius::same(7))
                .min_size(Vec2::new(if compact { 0.0 } else { 66.0 }, 22.0)),
        )
        .on_hover_text("Add a Drums, Instrument, or Audio track");
    egui::Popup::menu(&add_btn).show(|ui| {
        if ui.button(format!("{}  Virtual Drummer", icons::SPARKLE)).clicked() {
            st.actions.push(AppAction::AddDrummerTrack);
            ui.close();
        }
        if ui.button(format!("{}  Drum Kit Track", icons::DISC)).clicked() {
            st.actions.push(AppAction::AddTrack(TrackKind::Drums));
            ui.close();
        }
        if ui.button(format!("{}  Software Instrument", icons::PIANO_KEYS)).clicked() {
            st.actions.push(AppAction::AddTrack(TrackKind::Instrument));
            ui.close();
        }
        if ui.button(format!("{}  Audio / Microphone", icons::MICROPHONE)).clicked() {
            st.actions.push(AppAction::AddTrack(TrackKind::Audio));
            ui.close();
        }
    });

    let snap_label = if (st.snap_beats - 0.25).abs() < 0.01 {
        "1/16"
    } else if (st.snap_beats - 0.5).abs() < 0.01 {
        "1/8"
    } else if (st.snap_beats - 1.0).abs() < 0.01 {
        "1/4"
    } else {
        "Bar"
    };
    let snap_btn = ui
        .add(
            egui::Button::new(RichText::new(format!("{} {snap_label}", icons::MAGNET)).size(if compact { 11.0 } else { 11.5 }))
                .corner_radius(CornerRadius::same(6))
                .min_size(Vec2::new(if compact { 0.0 } else { 48.0 }, 22.0)),
        )
        .on_hover_text("Grid snap size");
    egui::Popup::menu(&snap_btn).show(|ui| {
        for (val, name) in [
            (0.25, "1/16 beat"),
            (0.5, "1/8 beat"),
            (1.0, "1/4 (1 beat)"),
            (4.0, "1 Bar"),
        ] {
            if ui.selectable_label((st.snap_beats - val).abs() < 0.01, name).clicked() {
                st.snap_beats = val;
                ui.close();
            }
        }
    });

    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if kit::icon_button_sized(
            ui,
            icons::MAGNIFYING_GLASS_PLUS,
            "Zoom in timeline",
            13.0,
            st.px_per_beat < 140.0,
            Some("maximum zoom"),
        )
        .clicked()
        {
            st.px_per_beat = (st.px_per_beat * 1.2).min(140.0);
        }
        if kit::icon_button_sized(
            ui,
            icons::MAGNIFYING_GLASS_MINUS,
            "Zoom out timeline",
            13.0,
            st.px_per_beat > 22.0,
            Some("minimum zoom"),
        )
        .clicked()
        {
            st.px_per_beat = (st.px_per_beat / 1.2).max(22.0);
        }
    });
}

fn draw_ruler(ui: &mut Ui, rect: Rect, st: &mut StudioState, p: &Palette) {
    let painter = ui.painter().with_clip_rect(rect);
    let scroll_x = st.timeline_scroll_x;
    let px = st.px_per_beat;
    let bpb = st.song.beats_per_bar().max(1.0);

    if st.song.loop_enabled && st.song.loop_end_beat > st.song.loop_start_beat {
        let lx0 = rect.left() + st.song.loop_start_beat as f32 * px - scroll_x;
        let lx1 = rect.left() + st.song.loop_end_beat as f32 * px - scroll_x;
        let loop_rect = Rect::from_min_max(
            Pos2::new(lx0.max(rect.left()), rect.top() + 2.0),
            Pos2::new(lx1.min(rect.right()), rect.top() + 10.0),
        );
        if loop_rect.width() > 2.0 {
            painter.rect_filled(loop_rect, CornerRadius::same(3), p.accent_bg);
        }
    }

    if st.song.master_fade_out_beats > 0.01 {
        let end_b = st.song.content_end_beat();
        let start_b = (end_b - st.song.master_fade_out_beats).max(0.0);
        let fx0 = rect.left() + start_b as f32 * px - scroll_x;
        let fx1 = rect.left() + end_b as f32 * px - scroll_x;
        if fx1 > rect.left() && fx0 < rect.right() {
            let tri = vec![
                Pos2::new(fx0, rect.top() + 10.0),
                Pos2::new(fx1, rect.bottom()),
                Pos2::new(fx0, rect.bottom()),
            ];
            painter.add(egui::Shape::convex_polygon(
                tri,
                kit::mix(p.header_bg, p.accent, 0.22),
                Stroke::NONE,
            ));
            painter.line_segment(
                [Pos2::new(fx0, rect.top() + 10.0), Pos2::new(fx1, rect.bottom())],
                Stroke::new(1.2, p.accent),
            );
        }
    }

    let start_beat = (scroll_x / px).floor().max(0.0) as f64;
    let end_beat = ((scroll_x + rect.width()) / px).ceil() as f64 + 1.0;
    let mut b = start_beat;
    while b <= end_beat {
        let x = rect.left() + b as f32 * px - scroll_x;
        let is_bar = (b % bpb).abs() < 0.001;
        if is_bar {
            let bar_num = (b / bpb).round() as u32 + 1;
            painter.line_segment(
                [Pos2::new(x, rect.top() + 10.0), Pos2::new(x, rect.bottom())],
                Stroke::new(1.0, p.muted),
            );
            painter.text(
                Pos2::new(x + 4.0, rect.top() + 12.0),
                Align2::LEFT_TOP,
                format!("{bar_num}"),
                FontId::proportional(11.0),
                p.fg,
            );
        } else if px >= 28.0 {
            painter.line_segment(
                [Pos2::new(x, rect.bottom() - 7.0), Pos2::new(x, rect.bottom())],
                Stroke::new(1.0, p.line),
            );
        }
        b += 1.0;
    }

    let ph_x = rect.left() + st.engine.playhead_beat as f32 * px - scroll_x;
    if ph_x >= rect.left() - 6.0 && ph_x <= rect.right() + 6.0 {
        let tri = vec![
            Pos2::new(ph_x - 5.0, rect.top() + 10.0),
            Pos2::new(ph_x + 5.0, rect.top() + 10.0),
            Pos2::new(ph_x, rect.bottom()),
        ];
        painter.add(egui::Shape::convex_polygon(tri, p.accent, Stroke::NONE));
    }

    let resp = ui.interact(rect, ui.scope_id().with("ruler-seek"), Sense::click_and_drag());
    if (resp.clicked() || resp.dragged_by(egui::PointerButton::Primary))
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let beat = ((pos.x - rect.left() + scroll_x) / px).max(0.0) as f64;
        let snapped = st.snap(beat);
        st.actions.push(AppAction::SeekBeat(snapped));
    }
    if resp.dragged_by(egui::PointerButton::Secondary)
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let beat = st.snap(((pos.x - rect.left() + scroll_x) / px).max(0.0) as f64);
        let origin_id = ui.scope_id().with("loop-drag-origin");
        let origin: f64 = if resp.drag_started() {
            ui.ctx().data_mut(|d| d.insert_temp(origin_id, beat));
            beat
        } else {
            ui.ctx().data(|d| d.get_temp(origin_id)).unwrap_or(beat)
        };
        let (s, e) = if beat >= origin { (origin, beat) } else { (beat, origin) };
        if e - s >= 1.0 {
            st.song.loop_enabled = true;
            st.song.loop_start_beat = s;
            st.song.loop_end_beat = e;
            st.actions.push(AppAction::SyncAudio);
        }
    }
}

fn draw_track_headers(
    ui: &mut Ui,
    col_rect: Rect,
    track_tops: &[(u64, f32, bool)],
    st: &mut StudioState,
    p: &Palette,
) {
    let track_peaks: BTreeMap<u64, f32> = st.engine.track_peaks.clone();

    for (idx, &(tid, top_off, show_auto)) in track_tops.iter().enumerate() {
        let row_rect = Rect::from_min_size(
            Pos2::new(col_rect.left(), col_rect.top() + top_off),
            Vec2::new(col_rect.width(), ROW_H),
        );
        let selected = st.selected_track_id == Some(tid);
        let (color_idx, kind, name, preset_lbl, mut vol, mut pan, mut mute, mut solo, mut armed, mut active_param) =
        {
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
                t.active_automation,
            )
        };
        let t_col = track_color(color_idx);

        let bg = if selected {
            kit::mix(p.sidebar_bg, t_col, if p.dark { 0.16 } else { 0.10 })
        } else {
            p.sidebar_bg
        };
        ui.painter().rect_filled(row_rect, CornerRadius::ZERO, bg);
        ui.painter().rect_filled(
            Rect::from_min_size(row_rect.min, Vec2::new(5.0, ROW_H - 1.0)),
            CornerRadius::ZERO,
            t_col,
        );
        ui.painter().line_segment(
            [row_rect.left_bottom(), row_rect.right_bottom()],
            Stroke::new(1.0, p.line),
        );

        let click_resp = ui.interact(
            row_rect,
            ui.scope_id().with(("track-hdr", tid)),
            Sense::click(),
        );
        if click_resp.clicked() {
            st.select_track(tid);
        }
        click_resp.context_menu(|ui| {
            if ui.button(format!("{}  Rename Track", icons::PENCIL_SIMPLE)).clicked() {
                st.renaming_track = Some((tid, name.clone()));
                ui.close();
            }
            if ui.button(format!("{}  Duplicate Track", icons::COPY)).clicked() {
                st.actions.push(AppAction::DuplicateTrack(tid));
                ui.close();
            }
            ui.separator();
            let can_del = st.song.tracks.len() > 1;
            if ui
                .add_enabled(can_del, egui::Button::new(format!("{}  Delete Track", icons::TRASH)))
                .on_disabled_hover_text("Keep at least one track")
                .clicked()
            {
                st.actions.push(AppAction::DeleteTrack(tid));
                ui.close();
            }
        });

        let inner = Rect::from_min_max(
            row_rect.min + Vec2::new(12.0, 5.0),
            row_rect.max - Vec2::new(10.0, 5.0),
        );
        let mut cell = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        cell.set_clip_rect(cell.clip_rect().intersect(row_rect));
        cell.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
        cell.spacing_mut().interact_size.y = 16.0;
        cell.spacing_mut().slider_rail_height = 4.0;
        cell.spacing_mut().button_padding = Vec2::new(6.0, 2.0);
        cell.spacing_mut().slider_width = (inner.width() - 98.0).clamp(48.0, 108.0);

        // Row 1: Icon + Name (bounded) + M/S/R/A pills
        let row1_h = 22.0;
        let pills_w = 4.0 * 22.0 + 3.0 * 3.0 + 6.0;
        let name_area_w = (inner.width() - pills_w).max(60.0);
        cell.horizontal(|ui| {
            ui.set_height(row1_h);
            ui.allocate_ui_with_layout(
                Vec2::new(name_area_w, row1_h),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                    let kind_icon = match kind {
                        TrackKind::Drums => icons::DISC,
                        TrackKind::Instrument => icons::PIANO_KEYS,
                        TrackKind::Audio => icons::MICROPHONE,
                    };
                    ui.label(RichText::new(kind_icon).size(14.0).color(t_col));

                    let is_renaming = st.renaming_track.as_ref().is_some_and(|(id, _)| *id == tid);
                    if is_renaming {
                        if let Some((_, buf)) = &mut st.renaming_track {
                            let r = ui.add(
                                TextEdit::singleline(buf)
                                    .desired_width((name_area_w - 26.0).max(50.0)),
                            );
                            r.request_focus();
                            if r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                let new_name = buf.trim().to_string();
                                st.renaming_track = None;
                                if !new_name.is_empty() && new_name != name {
                                    st.push_undo("Rename Track");
                                    if let Some(t) = st.song.find_track_mut(tid) {
                                        t.name = new_name;
                                    }
                                }
                            }
                        }
                    } else {
                        let lbl = ui
                            .add(
                                egui::Label::new(RichText::new(&name).strong().size(13.0))
                                    .truncate()
                                    .sense(Sense::click()),
                            )
                            .on_hover_text("Double-click to rename track");
                        if lbl.double_clicked() {
                            st.renaming_track = Some((tid, name.clone()));
                        } else if lbl.clicked() {
                            st.select_track(tid);
                        }
                    }
                },
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if pill_toggle(
                    ui,
                    "A",
                    show_auto,
                    p.accent_bg,
                    "Show or hide automation curves",
                    p,
                )
                .clicked()
                    && let Some(t) = st.song.find_track_mut(tid)
                {
                    t.show_automation = !t.show_automation;
                }
                if pill_toggle(
                    ui,
                    "R",
                    armed,
                    Color32::from_rgb(0xD9, 0x45, 0x45),
                    "Arm track for recording",
                    p,
                )
                .clicked()
                {
                    armed = !armed;
                    st.push_undo("Toggle Record Arm");
                    for t in &mut st.song.tracks {
                        if t.id == tid {
                            t.armed = armed;
                        } else if armed {
                            t.armed = false;
                        }
                    }
                    st.select_track(tid);
                }
                if pill_toggle(
                    ui,
                    "S",
                    solo,
                    Color32::from_rgb(0xC9, 0x8B, 0x2E),
                    "Solo this track",
                    p,
                )
                .clicked()
                {
                    solo = !solo;
                    st.push_undo("Toggle Solo");
                    if let Some(t) = st.song.find_track_mut(tid) {
                        t.solo = solo;
                    }
                    st.actions.push(AppAction::SyncAudio);
                }
                if pill_toggle(
                    ui,
                    "M",
                    mute,
                    Color32::from_rgb(0x47, 0x7A, 0xA8),
                    "Mute this track",
                    p,
                )
                .clicked()
                {
                    mute = !mute;
                    st.push_undo("Toggle Mute");
                    if let Some(t) = st.song.find_track_mut(tid) {
                        t.mute = mute;
                    }
                    st.actions.push(AppAction::SyncAudio);
                }
            });
        });

        // Row 2: Preset subtitle (bounded) + meter
        let sub_w = (inner.width() - 74.0).max(60.0);
        cell.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(sub_w, 16.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add(egui::Label::new(RichText::new(preset_lbl).small().color(p.muted)).truncate());
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let peak = track_peaks.get(&tid).copied().unwrap_or(0.0);
                let (m_rect, _) = ui.allocate_exact_size(Vec2::new(66.0, 6.0), Sense::hover());
                draw_mono_meter(ui, m_rect, peak, p);
            });
        });

        // Row 3: Volume & Pan sliders
        cell.horizontal(|ui| {
            ui.label(RichText::new(icons::SPEAKER_HIGH).size(12.0).color(p.muted));
            let old_v = vol;
            let vr = ui
                .add(
                    egui::Slider::new(&mut vol, 0.0..=1.2)
                        .show_value(false)
                        .trailing_fill(true),
                )
                .on_hover_text(format!("Track volume: {}%", (vol * 100.0).round()));
            if (vol - old_v).abs() > 0.004 || vr.drag_stopped() {
                if let Some(t) = st.song.find_track_mut(tid) {
                    t.volume = vol;
                }
                st.dirty = true;
                st.actions.push(AppAction::SyncAudio);
            }
            let old_p = pan;
            let pr = ui
                .add(
                    egui::DragValue::new(&mut pan)
                        .range(-1.0..=1.0)
                        .speed(0.03)
                        .fixed_decimals(1)
                        .prefix("Pan "),
                )
                .on_hover_text("Stereo balance (-1.0 Left to +1.0 Right)");
            if (pan - old_p).abs() > 0.01 || pr.drag_stopped() {
                if let Some(t) = st.song.find_track_mut(tid) {
                    t.pan = pan;
                }
                st.dirty = true;
                st.actions.push(AppAction::SyncAudio);
            }
        });

        // Optional Automation sub-header
        if show_auto {
            let auto_rect = Rect::from_min_size(
                Pos2::new(col_rect.left(), row_rect.bottom()),
                Vec2::new(col_rect.width(), AUTO_H),
            );
            ui.painter().rect_filled(
                auto_rect,
                CornerRadius::ZERO,
                kit::mix(p.sidebar_bg, p.view_bg, 0.35),
            );
            ui.painter().line_segment(
                [auto_rect.left_bottom(), auto_rect.right_bottom()],
                Stroke::new(1.0, p.line),
            );
            let mut aui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(auto_rect.shrink2(Vec2::new(12.0, 6.0)))
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            aui.set_clip_rect(aui.clip_rect().intersect(auto_rect));
            aui.horizontal(|ui| {
                ui.label(RichText::new("Curve").small().color(p.muted));
                egui::ComboBox::from_id_salt(("auto-param", tid))
                    .width((auto_rect.width() - 110.0).clamp(64.0, 96.0))
                    .selected_text(active_param.label())
                    .show_ui(ui, |ui| {
                        for param in AutomationParam::ALL {
                            if ui.selectable_label(active_param == param, param.label()).clicked() {
                                active_param = param;
                                if let Some(t) = st.song.find_track_mut(tid) {
                                    t.active_automation = param;
                                }
                            }
                        }
                    });
                if ui.small_button("Clear").on_hover_text("Clear automation points").clicked() {
                    st.push_undo("Clear Automation");
                    if let Some(t) = st.song.find_track_mut(tid) {
                        t.lane_mut(active_param).points.clear();
                    }
                    st.actions.push(AppAction::SyncAudio);
                }
            });
            aui.add(
                egui::Label::new(
                    RichText::new("Click lane to add points · Right-click to remove")
                        .size(10.0)
                        .color(p.muted),
                )
                .truncate(),
            );
        }
    }
}

fn draw_lanes(
    ui: &mut Ui,
    canvas: Rect,
    track_tops: &[(u64, f32, bool)],
    total_beats: f64,
    st: &mut StudioState,
    p: &Palette,
) {
    let painter = ui.painter();
    let px = st.px_per_beat;
    let bpb = st.song.beats_per_bar().max(1.0);

    painter.rect_filled(canvas, CornerRadius::ZERO, p.view_bg);

    if st.song.loop_enabled && st.song.loop_end_beat > st.song.loop_start_beat {
        let lx0 = canvas.left() + st.song.loop_start_beat as f32 * px;
        let lx1 = canvas.left() + st.song.loop_end_beat as f32 * px;
        let r = Rect::from_min_max(
            Pos2::new(lx0, canvas.top()),
            Pos2::new(lx1, canvas.bottom()),
        );
        painter.rect_filled(
            r,
            CornerRadius::ZERO,
            kit::mix(p.view_bg, p.accent_bg, if p.dark { 0.06 } else { 0.04 }),
        );
    }

    // Track lanes + double-click to create clip + marquee selection
    let marquee_id = ui.scope_id().with("tl-marquee-start");
    let mut lane_rects: Vec<(u64, Rect)> = Vec::with_capacity(track_tops.len());
    for (idx, &(tid, top_off, show_auto)) in track_tops.iter().enumerate() {
        let lane_rect = Rect::from_min_size(
            Pos2::new(canvas.left(), canvas.top() + top_off),
            Vec2::new(canvas.width(), ROW_H),
        );
        lane_rects.push((tid, lane_rect));
        let selected = st.selected_track_id == Some(tid);
        if selected {
            ui.painter().rect_filled(
                lane_rect,
                CornerRadius::ZERO,
                kit::mix(p.view_bg, p.fg, if p.dark { 0.03 } else { 0.025 }),
            );
        }
        ui.painter().line_segment(
            [lane_rect.left_bottom(), lane_rect.right_bottom()],
            Stroke::new(1.0, p.line),
        );

        let lane_resp = ui.interact(
            lane_rect,
            ui.scope_id().with(("lane", tid)),
            Sense::click_and_drag(),
        );
        if lane_resp.double_clicked()
            && let Some(pos) = lane_resp.interact_pointer_pos()
        {
            let beat = st.snap(((pos.x - canvas.left()) / px).max(0.0) as f64);
            st.actions.push(AppAction::CreateClip {
                track_id: tid,
                start_beat: beat,
            });
        } else if lane_resp.clicked() {
            st.select_track(tid);
        } else if lane_resp.drag_started()
            && let Some(pos) = lane_resp.interact_pointer_pos()
        {
            ui.ctx().data_mut(|d| d.insert_temp(marquee_id, pos));
        }

        if show_auto {
            let auto_rect = Rect::from_min_size(
                Pos2::new(canvas.left(), lane_rect.bottom()),
                Vec2::new(canvas.width(), AUTO_H),
            );
            draw_automation_lane(ui, auto_rect, idx, tid, st, p);
        }
    }

    let painter = ui.painter();

    // Marquee selection across clips
    if let Some(start_pos) = ui.ctx().data(|d| d.get_temp::<Pos2>(marquee_id)) {
        if ui.input(|i| i.pointer.primary_down())
            && let Some(cur_pos) = ui.input(|i| i.pointer.interact_pos())
        {
            let mrect = Rect::from_two_pos(start_pos, cur_pos);
            painter.rect_filled(
                mrect,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(p.accent_bg.r(), p.accent_bg.g(), p.accent_bg.b(), 40),
            );
            painter.rect_stroke(mrect, CornerRadius::same(4), Stroke::new(1.5, p.accent), egui::StrokeKind::Inside);
            st.selected_clips.clear();
            for (t_idx, &(tid, top_off, _)) in track_tops.iter().enumerate() {
                let lane_top = canvas.top() + top_off;
                for c in &st.song.tracks[t_idx].clips {
                    let cr = Rect::from_min_size(
                        Pos2::new(canvas.left() + c.start_beat as f32 * px, lane_top + 6.0),
                        Vec2::new((c.length_beats as f32 * px).max(16.0), ROW_H - 12.0),
                    );
                    if mrect.intersects(cr) {
                        st.selected_clips.insert((tid, c.id));
                        st.selected_track_id = Some(tid);
                        st.selected_clip_id = Some(c.id);
                    }
                }
            }
        } else {
            ui.ctx().data_mut(|d| d.remove::<Pos2>(marquee_id));
        }
    }

    // Loop drag-and-drop preview & drop commit
    if let Some(drag_loop_id) = st.dragging_loop_id.clone()
        && let Some(ptr) = ui.ctx().pointer_interact_pos()
        && canvas.contains(ptr)
    {
        let drop_beat = st.snap(((ptr.x - canvas.left()) / px).max(0.0) as f64);
        let hovered_tid = lane_rects
            .iter()
            .find(|(_, r)| ptr.y >= r.top() && ptr.y <= r.bottom())
            .map(|(id, _)| *id);
        let bars = loops::find_by_id(&drag_loop_id).map(|l| l.bars as f64).unwrap_or(2.0);
        let ghost_w = (bars * bpb) as f32 * px;
        let ghost_top = hovered_tid
            .and_then(|id| lane_rects.iter().find(|(tid, _)| *tid == id))
            .map(|(_, r)| r.top() + 6.0)
            .unwrap_or(canvas.top() + 6.0);
        let ghost = Rect::from_min_size(
            Pos2::new(canvas.left() + drop_beat as f32 * px, ghost_top),
            Vec2::new(ghost_w, ROW_H - 12.0),
        );
        painter.rect_filled(
            ghost,
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(p.accent_bg.r(), p.accent_bg.g(), p.accent_bg.b(), 65),
        );
        painter.rect_stroke(ghost, CornerRadius::same(8), Stroke::new(2.0, p.accent), egui::StrokeKind::Inside);

        if !ui.input(|i| i.pointer.primary_down()) {
            st.dragging_loop_id = None;
            st.actions.push(AppAction::DropLoopAt {
                loop_id: drag_loop_id,
                track_id: hovered_tid,
                start_beat: drop_beat,
            });
        }
    }

    // Vertical bar/beat gridlines
    let mut b = 0.0;
    while b <= total_beats {
        let x = canvas.left() + b as f32 * px;
        let is_bar = (b % bpb).abs() < 0.001;
        let col = if is_bar {
            p.line
        } else {
            kit::mix(p.line, p.view_bg, 0.55)
        };
        if is_bar || px >= 32.0 {
            painter.line_segment(
                [Pos2::new(x, canvas.top()), Pos2::new(x, canvas.bottom())],
                Stroke::new(1.0, col),
            );
        }
        b += 1.0;
    }

    // Clips
    let spb = st.song.seconds_per_beat();
    for (t_idx, &(tid, top_off, _)) in track_tops.iter().enumerate() {
        let lane_top = canvas.top() + top_off;
        let color_idx = st.song.tracks[t_idx].color_index;
        let clips_snapshot: Vec<Clip> = st.song.tracks[t_idx].clips.clone();

        for clip in clips_snapshot {
            let x0 = canvas.left() + clip.start_beat as f32 * px;
            let w = (clip.length_beats as f32 * px).max(16.0);
            let clip_rect = Rect::from_min_size(
                Pos2::new(x0, lane_top + 6.0),
                Vec2::new(w, ROW_H - 12.0),
            );
            let is_sel = st.selected_clip_id == Some(clip.id)
                || st.selected_clips.contains(&(tid, clip.id));

            let fill = clip_fill(color_idx, is_sel, p);
            let stroke = clip_stroke(color_idx, is_sel, p);
            let t_col = track_color(color_idx);
            let painter = ui.painter();

            painter.rect_filled(clip_rect, CornerRadius::same(8), fill);
            let hdr_rect = Rect::from_min_size(clip_rect.min, Vec2::new(clip_rect.width(), 18.0));
            painter.rect_filled(
                hdr_rect,
                CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 },
                kit::mix(fill, t_col, 0.45),
            );
            let header_text = match &clip.content {
                ClipContent::AudioClip {
                    reversed,
                    playback_rate,
                    pitch_semitones,
                    ..
                } => {
                    let mut tags = String::new();
                    if *reversed {
                        tags.push_str(" · REV");
                    }
                    if (*playback_rate - 1.0).abs() > 0.02 {
                        tags.push_str(&format!(" · {:.2}x", playback_rate));
                    }
                    if pitch_semitones.abs() >= 0.1 {
                        tags.push_str(&format!(" · {:+.1} st", pitch_semitones));
                    }
                    format!("{}{tags}", clip.name)
                }
                _ => clip.name.clone(),
            };
            painter.text(
                Pos2::new(clip_rect.left() + 7.0, clip_rect.top() + 3.0),
                Align2::LEFT_TOP,
                &header_text,
                FontId::proportional(11.0),
                p.fg,
            );

            let body_rect = Rect::from_min_max(
                Pos2::new(clip_rect.left() + 4.0, clip_rect.top() + 20.0),
                Pos2::new(clip_rect.right() - 4.0, clip_rect.bottom() - 4.0),
            );
            draw_clip_preview(painter, body_rect, &clip, t_col, &st.song, p);

            // Subtle loop repeat dividers
            if clip.loop_content {
                let pat = match &clip.content {
                    ClipContent::MidiNotes { pattern_beats, .. } => (*pattern_beats).max(1.0),
                    ClipContent::DrumPattern { .. } => bpb,
                    ClipContent::AudioClip { .. } => clip.length_beats + 1.0,
                };
                let mut rep = pat;
                while rep < clip.length_beats - 0.01 {
                    let rx = clip_rect.left() + rep as f32 * px;
                    painter.line_segment(
                        [Pos2::new(rx, clip_rect.top() + 18.0), Pos2::new(rx, clip_rect.bottom() - 2.0)],
                        Stroke::new(1.0, kit::mix(t_col, p.view_bg, 0.5)),
                    );
                    rep += pat;
                }
            }

            // Translucent AudioClip fade overlays
            if let ClipContent::AudioClip { fade_in_secs, fade_out_secs, .. } = &clip.content {
                let fi_w = (((fade_in_secs / spb) as f32) * px).clamp(0.0, clip_rect.width() * 0.48);
                let fo_w = (((fade_out_secs / spb) as f32) * px).clamp(0.0, clip_rect.width() * 0.48);
                let fade_shade = Color32::from_rgba_unmultiplied(0, 0, 0, if p.dark { 75 } else { 42 });
                if fi_w > 3.0 {
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            Pos2::new(clip_rect.left(), clip_rect.top() + 18.0),
                            Pos2::new(clip_rect.left() + fi_w, clip_rect.top() + 18.0),
                            Pos2::new(clip_rect.left(), clip_rect.bottom()),
                        ],
                        fade_shade,
                        Stroke::NONE,
                    ));
                }
                if fo_w > 3.0 {
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            Pos2::new(clip_rect.right(), clip_rect.top() + 18.0),
                            Pos2::new(clip_rect.right() - fo_w, clip_rect.top() + 18.0),
                            Pos2::new(clip_rect.right(), clip_rect.bottom()),
                        ],
                        fade_shade,
                        Stroke::NONE,
                    ));
                }
            }

            painter.rect_stroke(clip_rect, CornerRadius::same(8), stroke, egui::StrokeKind::Inside);

            // Draggable Fade In / Fade Out handles for the selected AudioClip
            if is_sel && let ClipContent::AudioClip { fade_in_secs, fade_out_secs, .. } = clip.content {
                let fi_x = (clip_rect.left() + ((fade_in_secs / spb) as f32) * px)
                    .clamp(clip_rect.left() + 6.0, clip_rect.center().x - 8.0);
                let fo_x = (clip_rect.right() - ((fade_out_secs / spb) as f32) * px)
                    .clamp(clip_rect.center().x + 8.0, clip_rect.right() - 10.0);
                let fi_pos = Pos2::new(fi_x, clip_rect.top() + 21.0);
                let fo_pos = Pos2::new(fo_x, clip_rect.top() + 21.0);

                let fi_resp = ui
                    .interact(
                        Rect::from_center_size(fi_pos, Vec2::splat(14.0)),
                        ui.scope_id().with(("fade-in", clip.id)),
                        Sense::drag(),
                    )
                    .on_hover_text("Drag to adjust Fade In");
                let fo_resp = ui
                    .interact(
                        Rect::from_center_size(fo_pos, Vec2::splat(14.0)),
                        ui.scope_id().with(("fade-out", clip.id)),
                        Sense::drag(),
                    )
                    .on_hover_text("Drag to adjust Fade Out");

                ui.painter().circle_filled(fi_pos, 4.5, p.accent);
                ui.painter().circle_stroke(fi_pos, 4.5, Stroke::new(1.0, p.accent_fg));
                ui.painter().circle_filled(fo_pos, 4.5, p.accent);
                ui.painter().circle_stroke(fo_pos, 4.5, Stroke::new(1.0, p.accent_fg));

                if fi_resp.dragged()
                    && let Some(pos) = fi_resp.interact_pointer_pos()
                {
                    let new_fi = (((pos.x - clip_rect.left()).max(0.0) / px) as f64 * spb)
                        .clamp(0.0, (clip.length_beats * spb * 0.48).min(4.0));
                    if let Some(tr) = st.song.find_track_mut(tid)
                        && let Some(c) = tr.find_clip_mut(clip.id)
                        && let ClipContent::AudioClip { fade_in_secs: fi, .. } = &mut c.content
                    {
                        *fi = new_fi;
                    }
                    st.dirty = true;
                    st.actions.push(AppAction::SyncAudio);
                }
                if fo_resp.dragged()
                    && let Some(pos) = fo_resp.interact_pointer_pos()
                {
                    let new_fo = (((clip_rect.right() - pos.x).max(0.0) / px) as f64 * spb)
                        .clamp(0.0, (clip.length_beats * spb * 0.48).min(4.0));
                    if let Some(tr) = st.song.find_track_mut(tid)
                        && let Some(c) = tr.find_clip_mut(clip.id)
                        && let ClipContent::AudioClip { fade_out_secs: fo, .. } = &mut c.content
                    {
                        *fo = new_fo;
                    }
                    st.dirty = true;
                    st.actions.push(AppAction::SyncAudio);
                }
            }

            let resize_rect = Rect::from_min_max(
                Pos2::new((clip_rect.right() - 8.0).max(clip_rect.left()), clip_rect.top()),
                clip_rect.right_bottom(),
            );
            let r_resp = ui.interact(
                resize_rect,
                ui.scope_id().with(("clip-resize", clip.id)),
                Sense::click_and_drag(),
            );
            if r_resp.hovered() || r_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }

            let c_resp = ui.interact(
                clip_rect,
                ui.scope_id().with(("clip", clip.id)),
                Sense::click_and_drag(),
            );

            let drag_state_id = ui.scope_id().with(("clip-drag", clip.id));
            if r_resp.drag_started() {
                if let Some(pos) = r_resp.interact_pointer_pos() {
                    st.push_undo("Resize Clip");
                    st.select_clip(tid, clip.id);
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(
                            drag_state_id,
                            DragMode::Resize {
                                orig_len: clip.length_beats,
                                grab_beat: ((pos.x - canvas.left()) / px) as f64,
                            },
                        );
                    });
                }
            } else if r_resp.dragged() {
                if let (Some(pos), Some(DragMode::Resize { orig_len, grab_beat })) = (
                    r_resp.interact_pointer_pos(),
                    ui.ctx().data(|d| d.get_temp::<DragMode>(drag_state_id)),
                ) {
                    let cur_beat = ((pos.x - canvas.left()) / px) as f64;
                    let new_len = st.snap(orig_len + (cur_beat - grab_beat)).max(1.0);
                    if let Some(tr) = st.song.find_track_mut(tid)
                        && let Some(c) = tr.find_clip_mut(clip.id)
                    {
                        c.length_beats = new_len;
                    }
                    st.actions.push(AppAction::SyncAudio);
                }
            } else if c_resp.drag_started() {
                if let Some(pos) = c_resp.interact_pointer_pos() {
                    st.push_undo("Move Clip");
                    st.select_clip(tid, clip.id);
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(
                            drag_state_id,
                            DragMode::Move {
                                orig_start: clip.start_beat,
                                grab_beat: ((pos.x - canvas.left()) / px) as f64,
                            },
                        );
                    });
                }
            } else if c_resp.dragged() {
                if let (Some(pos), Some(DragMode::Move { orig_start, grab_beat })) = (
                    c_resp.interact_pointer_pos(),
                    ui.ctx().data(|d| d.get_temp::<DragMode>(drag_state_id)),
                ) {
                    let cur_beat = ((pos.x - canvas.left()) / px) as f64;
                    let new_start = st.snap((orig_start + (cur_beat - grab_beat)).max(0.0));
                    if let Some(tr) = st.song.find_track_mut(tid)
                        && let Some(c) = tr.find_clip_mut(clip.id)
                    {
                        c.start_beat = new_start;
                    }
                    st.actions.push(AppAction::SyncAudio);
                }
            } else if c_resp.clicked() || c_resp.double_clicked() {
                if ui.input(|i| i.modifiers.shift) {
                    st.toggle_clip_selection(tid, clip.id);
                } else {
                    st.select_clip(tid, clip.id);
                }
            }

            c_resp.context_menu(|ui| {
                if ui.button(format!("{}  Duplicate Clip", icons::COPY)).clicked() {
                    st.actions.push(AppAction::DuplicateClip {
                        track_id: tid,
                        clip_id: clip.id,
                    });
                    ui.close();
                }
                if ui.button(format!("{}  Split at Playhead", icons::SCISSORS)).clicked() {
                    st.actions.push(AppAction::SplitClipAtPlayhead {
                        track_id: tid,
                        clip_id: clip.id,
                    });
                    ui.close();
                }
                let loop_lbl = if clip.loop_content {
                    "Stop Repeating Pattern"
                } else {
                    "Repeat Pattern to Clip Length"
                };
                if ui.button(format!("{}  {loop_lbl}", icons::REPEAT)).clicked() {
                    st.actions.push(AppAction::ToggleClipLoop {
                        track_id: tid,
                        clip_id: clip.id,
                    });
                    ui.close();
                }
                if matches!(clip.content, ClipContent::MidiNotes { .. })
                    && ui.button(format!("{}  Quantize Notes to Grid", icons::GRID_FOUR)).clicked()
                {
                    st.actions.push(AppAction::QuantizeClip {
                        track_id: tid,
                        clip_id: clip.id,
                    });
                    ui.close();
                }
                if matches!(clip.content, ClipContent::AudioClip { .. })
                    && ui.button(format!("{}  Slice to Drum Pads", icons::SQUARES_FOUR)).clicked()
                {
                    st.actions.push(AppAction::SliceAudioToPads {
                        track_id: tid,
                        clip_id: clip.id,
                    });
                    ui.close();
                }
                ui.separator();
                if ui.button(format!("{}  Delete Clip", icons::TRASH)).clicked() {
                    st.actions.push(AppAction::DeleteClip {
                        track_id: tid,
                        clip_id: clip.id,
                    });
                    ui.close();
                }
            });
        }
    }

    // Live microphone recording clip & waveform preview
    if let Some(crate::state::RecordSession::Audio {
        track_id,
        start_beat,
    }) = st.record_session
        && let Some((_, top_off, _)) = track_tops.iter().find(|(id, _, _)| *id == track_id)
    {
        let lane_top = canvas.top() + top_off;
        let dur_beats = st
            .song
            .secs_to_beat(st.engine.live_rec_duration)
            .max((st.engine.playhead_beat - start_beat).max(0.15));
        let x0 = canvas.left() + start_beat as f32 * px;
        let w = (dur_beats as f32 * px).max(16.0);
        let rec_rect = Rect::from_min_size(Pos2::new(x0, lane_top + 6.0), Vec2::new(w, ROW_H - 12.0));
        let red = Color32::from_rgb(0xD9, 0x45, 0x45);
        let painter = ui.painter();

        painter.rect_filled(rec_rect, CornerRadius::same(8), kit::mix(p.card_bg, red, 0.22));
        let hdr_rect = Rect::from_min_size(rec_rect.min, Vec2::new(rec_rect.width(), 18.0));
        painter.rect_filled(
            hdr_rect,
            CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 },
            kit::mix(p.card_bg, red, 0.45),
        );
        painter.with_clip_rect(ui.clip_rect().intersect(hdr_rect)).text(
            Pos2::new(rec_rect.left() + 7.0, rec_rect.top() + 3.0),
            Align2::LEFT_TOP,
            format!("● Recording {:.1}s", st.engine.live_rec_duration),
            FontId::proportional(11.0),
            Color32::WHITE,
        );

        let body_rect = Rect::from_min_max(
            Pos2::new(rec_rect.left() + 4.0, rec_rect.top() + 20.0),
            Pos2::new(rec_rect.right() - 4.0, rec_rect.bottom() - 4.0),
        );
        let peaks = &st.engine.live_rec_peaks;
        if !peaks.is_empty() && body_rect.width() > 2.0 {
            let cy = body_rect.center().y;
            let hh = body_rect.height() * 0.46;
            let cols = (body_rect.width() as usize).max(1);
            let full_w = body_rect.width().max(1.0);
            for c in 0..cols {
                let x = body_rect.left() + c as f32;
                let frac0 = (c as f32 / full_w).clamp(0.0, 0.9999);
                let frac1 = ((c as f32 + 1.0) / full_w).clamp(frac0, 1.0);
                let p0 = ((frac0 * peaks.len() as f32).floor() as usize).min(peaks.len() - 1);
                let p1 = ((frac1 * peaks.len() as f32).ceil() as usize).clamp(p0 + 1, peaks.len());
                let raw_pk = peaks[p0..p1].iter().copied().fold(0.0f32, f32::max);
                let amp = (raw_pk.clamp(0.0, 1.0).powf(0.8) * hh).max(1.5);
                painter.line_segment([Pos2::new(x, cy - amp), Pos2::new(x, cy + amp)], Stroke::new(1.0, red));
            }
        }
        painter.rect_stroke(rec_rect, CornerRadius::same(8), Stroke::new(1.8, red), egui::StrokeKind::Inside);
    }

    // Playhead vertical line
    let ph_x = canvas.left() + st.engine.playhead_beat as f32 * px;
    let ph_col = if st.record_session.is_some() {
        Color32::from_rgb(0xD9, 0x45, 0x45)
    } else {
        p.accent
    };
    ui.painter().line_segment(
        [Pos2::new(ph_x, canvas.top()), Pos2::new(ph_x, canvas.bottom())],
        Stroke::new(2.0, ph_col),
    );
}

fn draw_marker_strip(ui: &mut Ui, rect: Rect, st: &mut StudioState, p: &Palette) {
    let scroll_x = st.timeline_scroll_x;
    let px = st.px_per_beat;
    let mut markers = st.song.markers.clone();
    markers.sort_by(|a, b| a.beat.total_cmp(&b.beat));

    let strip_resp = ui.interact(rect, ui.scope_id().with("marker-strip"), Sense::click());
    if strip_resp.double_clicked()
        && let Some(pos) = strip_resp.interact_pointer_pos()
    {
        let beat = st.snap(((pos.x - rect.left() + scroll_x) / px).max(0.0) as f64);
        st.actions.push(AppAction::AddSectionMarker {
            beat,
            name: "Section".to_string(),
        });
    }

    for (idx, m) in markers.iter().enumerate() {
        let x0 = rect.left() + m.beat as f32 * px - scroll_x;
        let next_x = markers
            .get(idx + 1)
            .map(|n| rect.left() + n.beat as f32 * px - scroll_x)
            .unwrap_or(rect.right());
        let pill_w = (next_x - x0 - 4.0).clamp(52.0, 124.0);
        if x0 + pill_w < rect.left() || x0 > rect.right() {
            continue;
        }
        let pill = Rect::from_min_size(Pos2::new(x0.max(rect.left()), rect.top() + 2.0), Vec2::new(pill_w, MARKER_H - 4.0));
        let col = track_color(m.color_index);
        let fill = kit::mix(p.card_bg, col, if p.dark { 0.34 } else { 0.22 });
        let m_resp = ui
            .interact(pill, ui.scope_id().with(("sec-marker", m.id)), Sense::click_and_drag())
            .on_hover_text("Click to jump · Drag horizontally to reorder · Shift+Click to loop · Right-click for menu");

        {
            let painter = ui.painter().with_clip_rect(rect);
            painter.rect_filled(pill, CornerRadius::same(6), fill);
            painter.rect_stroke(
                pill,
                CornerRadius::same(6),
                Stroke::new(
                    if m_resp.dragged() { 2.0 } else { 1.0 },
                    if m_resp.dragged() { p.accent } else { kit::mix(p.line, col, 0.55) },
                ),
                egui::StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(pill.left() + 7.0, pill.center().y),
                Align2::LEFT_CENTER,
                &m.name,
                FontId::proportional(11.0),
                p.fg,
            );
        }

        if m_resp.drag_stopped() {
            let dx = m_resp.drag_delta().x;
            // Use total translation from drag start to swap across sections cleanly.
            let total_dx = ui
                .input(|i| i.pointer.interact_pos().zip(i.pointer.press_origin()).map(|(a, b)| a.x - b.x))
                .unwrap_or(dx);
            if total_dx <= -42.0 && idx > 0 {
                st.actions.push(AppAction::MoveSection {
                    marker_id: m.id,
                    delta: -1,
                });
            } else if total_dx >= 42.0 && idx + 1 < markers.len() {
                st.actions.push(AppAction::MoveSection {
                    marker_id: m.id,
                    delta: 1,
                });
            }
        } else if m_resp.clicked() {
            if ui.input(|i| i.modifiers.shift) {
                let (s, e) = st.song.section_span(m.beat);
                st.push_undo("Loop Section");
                st.song.loop_enabled = true;
                st.song.loop_start_beat = s;
                st.song.loop_end_beat = e;
                st.actions.push(AppAction::SyncAudio);
            } else {
                st.actions.push(AppAction::SeekBeat(m.beat));
            }
        }
        m_resp.context_menu(|ui| {
            ui.label(RichText::new("Section Name").small().color(p.muted));
            let mut draft = st
                .editing_marker
                .as_ref()
                .filter(|(id, _)| *id == m.id)
                .map(|(_, s)| s.clone())
                .unwrap_or_else(|| m.name.clone());
            let te = ui.text_edit_singleline(&mut draft);
            if te.changed() {
                st.editing_marker = Some((m.id, draft.clone()));
            }
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let clean = draft.trim().to_string();
                if !clean.is_empty()
                    && let Some(target) = st.song.markers.iter_mut().find(|x| x.id == m.id)
                {
                    target.name = clean;
                    st.dirty = true;
                }
                st.editing_marker = None;
                ui.close();
            }
            ui.horizontal_wrapped(|ui| {
                ui.set_max_width(210.0);
                for preset in ["Intro", "Verse", "Pre-Chorus", "Chorus", "Bridge", "Drop", "Outro"] {
                    if ui.small_button(preset).clicked() {
                        st.push_undo("Rename Section");
                        if let Some(target) = st.song.markers.iter_mut().find(|x| x.id == m.id) {
                            target.name = preset.to_string();
                        }
                        st.editing_marker = None;
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui.button(format!("{}  Duplicate Section", icons::COPY)).clicked() {
                st.actions.push(AppAction::DuplicateSection(m.id));
                ui.close();
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(idx > 0, egui::Button::new(format!("{} Move Left", icons::CARET_LEFT)))
                    .clicked()
                {
                    st.actions.push(AppAction::MoveSection {
                        marker_id: m.id,
                        delta: -1,
                    });
                    ui.close();
                }
                if ui
                    .add_enabled(
                        idx + 1 < markers.len(),
                        egui::Button::new(format!("Move Right {}", icons::CARET_RIGHT)),
                    )
                    .clicked()
                {
                    st.actions.push(AppAction::MoveSection {
                        marker_id: m.id,
                        delta: 1,
                    });
                    ui.close();
                }
            });
            ui.separator();
            if ui.button(format!("{}  Delete Section & Contents", icons::TRASH)).clicked() {
                st.actions.push(AppAction::DeleteSectionAndContent(m.id));
                ui.close();
            }
            if ui.button("Remove Marker Only").clicked() {
                st.actions.push(AppAction::DeleteSectionMarker(m.id));
                ui.close();
            }
        });
    }
}

fn draw_automation_lane(
    ui: &mut Ui,
    rect: Rect,
    t_idx: usize,
    tid: u64,
    st: &mut StudioState,
    p: &Palette,
) {
    let painter = ui.painter();
    let px = st.px_per_beat;
    let param = st.song.tracks[t_idx].active_automation;
    let t_col = track_color(st.song.tracks[t_idx].color_index);

    painter.rect_filled(
        rect,
        CornerRadius::ZERO,
        kit::mix(p.view_bg, p.card_bg, 0.55),
    );
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, p.line),
    );

    let mut points = st.song.tracks[t_idx]
        .automation
        .iter()
        .find(|l| l.param == param)
        .map(|l| l.points.clone())
        .unwrap_or_default();

    let pad_y = 6.0;
    let inner_h = (rect.height() - pad_y * 2.0).max(10.0);
    let to_pos = |beat: f64, val: f32| -> Pos2 {
        Pos2::new(
            rect.left() + beat as f32 * px,
            rect.bottom() - pad_y - val.clamp(0.0, 1.0) * inner_h,
        )
    };
    let snap_beats = st.snap_beats;
    let from_pos = |pos: Pos2| -> (f64, f32) {
        let raw = ((pos.x - rect.left()) / px).max(0.0) as f64;
        let beat = if snap_beats <= 0.0 {
            raw
        } else {
            ((raw / snap_beats).round() * snap_beats).max(0.0)
        };
        let val = ((rect.bottom() - pad_y - pos.y) / inner_h).clamp(0.0, 1.0);
        (beat, val)
    };

    if !points.is_empty() {
        let mut line_pts = Vec::with_capacity(points.len() + 2);
        let first_p = to_pos(points[0].beat, points[0].value);
        if first_p.x > rect.left() {
            line_pts.push(Pos2::new(rect.left(), first_p.y));
        }
        for pt in &points {
            line_pts.push(to_pos(pt.beat, pt.value));
        }
        let last_p = to_pos(points[points.len() - 1].beat, points[points.len() - 1].value);
        if last_p.x < rect.right() {
            line_pts.push(Pos2::new(rect.right(), last_p.y));
        }
        painter.add(egui::Shape::line(line_pts, Stroke::new(2.0, t_col)));
    } else {
        // Dotted baseline at default 0.7
        let y = rect.bottom() - pad_y - 0.65 * inner_h;
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0, kit::mix(p.line, t_col, 0.35)),
        );
    }

    let mut changed = false;
    let mut del_idx: Option<usize> = None;
    let drag_idx_id = ui.scope_id().with(("auto-drag", tid));

    for (idx, pt) in points.iter().enumerate() {
        let cp = to_pos(pt.beat, pt.value);
        let hr = Rect::from_center_size(cp, Vec2::splat(14.0));
        let h_resp = ui.interact(
            hr,
            ui.scope_id().with(("auto-pt", tid, idx)),
            Sense::click_and_drag(),
        );
        let radius = if h_resp.hovered() || h_resp.dragged() { 5.5 } else { 4.0 };
        painter.circle_filled(cp, radius, t_col);
        painter.circle_stroke(cp, radius, Stroke::new(1.2, p.fg));

        if h_resp.secondary_clicked() {
            del_idx = Some(idx);
        } else if h_resp.drag_started() {
            st.push_undo("Edit Automation");
            ui.ctx().data_mut(|d| d.insert_temp(drag_idx_id, idx));
        }
    }

    if let Some(di) = del_idx {
        st.push_undo("Remove Automation Point");
        points.remove(di);
        changed = true;
    } else if ui.input(|i| i.pointer.primary_down()) {
        if let (Some(pos), Some(di)) = (
            ui.input(|i| i.pointer.interact_pos()),
            ui.ctx().data(|d| d.get_temp::<usize>(drag_idx_id)),
        ) && let Some(pt) = points.get_mut(di)
        {
            let (nb, nv) = from_pos(pos);
            if (pt.beat - nb).abs() > 0.001 || (pt.value - nv).abs() > 0.002 {
                pt.beat = nb;
                pt.value = nv;
                changed = true;
            }
        }
    } else {
        ui.ctx().data_mut(|d| d.remove::<usize>(drag_idx_id));
    }

    let lane_resp = ui.interact(rect, ui.scope_id().with(("auto-lane", tid)), Sense::click());
    if lane_resp.clicked()
        && let Some(pos) = lane_resp.interact_pointer_pos()
    {
        let (nb, nv) = from_pos(pos);
        st.push_undo("Add Automation Point");
        points.push(rustle_core::model::AutomationPoint { beat: nb, value: nv });
        points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        changed = true;
    }

    if changed {
        points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        if let Some(tr) = st.song.find_track_mut(tid) {
            let lane = tr.lane_mut(param);
            lane.enabled = true;
            lane.points = points;
        }
        st.dirty = true;
        st.actions.push(AppAction::SyncAudio);
    }
}

fn draw_clip_preview(
    painter: &egui::Painter,
    rect: Rect,
    clip: &Clip,
    t_col: Color32,
    song: &rustle_core::model::Song,
    p: &Palette,
) {
    if rect.width() < 10.0 || rect.height() < 8.0 {
        return;
    }
    let ink = kit::mix(t_col, p.fg, if p.dark { 0.45 } else { 0.25 });
    match &clip.content {
        ClipContent::DrumPattern { steps_per_bar, rows } => {
            let steps = (*steps_per_bar as usize).clamp(16, MAX_DRUM_STEPS);
            let dx = rect.width() / steps as f32;
            let dy = rect.height() / DRUM_ROWS as f32;
            for (r, row) in rows.iter().enumerate() {
                for (s, &vel) in row.iter().take(steps).enumerate() {
                    if vel > 0 {
                        let dot = Rect::from_min_size(
                            Pos2::new(rect.left() + s as f32 * dx + 0.5, rect.top() + r as f32 * dy + 0.5),
                            Vec2::new((dx - 1.0).max(2.0), (dy - 1.0).max(2.0)),
                        );
                        painter.rect_filled(dot, CornerRadius::same(1), ink);
                    }
                }
            }
        }
        ClipContent::MidiNotes { pattern_beats, notes } => {
            if notes.is_empty() {
                return;
            }
            let min_p = notes.iter().map(|n| n.pitch).min().unwrap_or(48);
            let max_p = notes.iter().map(|n| n.pitch).max().unwrap_or(72).max(min_p + 6);
            let span_p = (max_p - min_p) as f32;
            let pat = pattern_beats.max(1.0);
            let reps = if clip.loop_content {
                (clip.length_beats / pat).ceil().max(1.0) as usize
            } else {
                1
            };
            for rep in 0..reps {
                let off = rep as f64 * pat;
                for n in notes {
                    let s = off + n.start_beat;
                    if s >= clip.length_beats {
                        continue;
                    }
                    let e = (s + n.duration_beats).min(clip.length_beats);
                    let x0 = rect.left() + (s / clip.length_beats) as f32 * rect.width();
                    let x1 = rect.left() + (e / clip.length_beats) as f32 * rect.width();
                    let norm_y = 1.0 - ((n.pitch - min_p) as f32 / span_p);
                    let y = rect.top() + norm_y * (rect.height() - 4.0);
                    let bar = Rect::from_min_max(
                        Pos2::new(x0, y),
                        Pos2::new(x1.max(x0 + 2.0), y + 3.0),
                    );
                    painter.rect_filled(bar, CornerRadius::same(1), ink);
                }
            }
        }
        ClipContent::AudioClip { asset_id, reversed, .. } => {
            if let Some(asset) = song.audio_pool.get(asset_id) {
                if asset.peaks.is_empty() {
                    return;
                }
                let cy = rect.center().y;
                let half = rect.height() * 0.45;
                let bars = (rect.width() / 3.0).floor().max(4.0) as usize;
                for i in 0..bars {
                    let p_idx = (i * asset.peaks.len() / bars).min(asset.peaks.len() - 1);
                    let idx = if *reversed {
                        asset.peaks.len() - 1 - p_idx
                    } else {
                        p_idx
                    };
                    let amp = asset.peaks[idx] * half;
                    let x = rect.left() + (i as f32 / bars as f32) * rect.width();
                    painter.line_segment(
                        [Pos2::new(x, cy - amp), Pos2::new(x, cy + amp)],
                        Stroke::new(1.5, ink),
                    );
                }
            }
        }
    }
}
