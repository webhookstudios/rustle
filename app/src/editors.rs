//! Bottom collapsible editor drawer: Drum Step Sequencer, Piano Roll + Velocity Lane, Audio Clip editor.

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, Ui, Vec2,
};
use rustle_core::model::{
    ClipContent, DRUM_ROWS, DRUM_VOICE_NAMES, DrumKit, InstrumentPreset, MAX_DRUM_STEPS, MidiNote,
    note_name,
};
use sedge_kit::{self as kit, Palette, icons};

use crate::state::{AppAction, StudioState};
use crate::theme_ext::{FlowWrap, draw_mono_meter, step_pad, toggle_chip, track_color};

const PIANO_LOW: u8 = 36; // C2
const PIANO_HIGH: u8 = 84; // C6
const NOTE_ROW_H: f32 = 15.0;
const KEY_COL_W: f32 = 52.0;
const VEL_LANE_H: f32 = 52.0;

#[derive(Clone, Copy)]
struct ClipRef {
    tid: u64,
    cid: u64,
    tr_idx: usize,
    c_idx: usize,
    color: Color32,
}

#[derive(Clone, Copy)]
enum NoteDrag {
    Move { note_id: u64, orig_beat: f64, orig_pitch: u8, grab_beat: f64, grab_pitch: i32 },
    Resize { note_id: u64, orig_dur: f64, grab_beat: f64 },
}

pub fn draw(ui: &mut Ui, st: &mut StudioState) {
    ui.set_max_width(ui.available_width());
    ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
    let p = kit::palette(ui.ctx());
    let Some(tid) = st.selected_track_id else {
        empty_editor(ui, &p);
        return;
    };
    let Some(tr_idx) = st.song.tracks.iter().position(|t| t.id == tid) else {
        empty_editor(ui, &p);
        return;
    };
    let clip_id = st
        .selected_clip_id
        .filter(|cid| st.song.tracks[tr_idx].clips.iter().any(|c| c.id == *cid))
        .or_else(|| st.song.tracks[tr_idx].clips.first().map(|c| c.id));
    st.selected_clip_id = clip_id;

    let Some(cid) = clip_id else {
        let tr = &st.song.tracks[tr_idx];
        let tr_name = tr.name.clone();
        let tr_kind = tr.kind;
        let title_w = (ui.available_width() - 34.0).max(80.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(title_w, 26.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(kit::display(format!("{tr_name} — No Clip Selected"), 15.5))
                            .truncate(),
                    );
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if kit::icon_button(ui, icons::CARET_DOWN, "Hide editor").clicked() {
                    st.settings.show_editor = false;
                }
            });
        });
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            if kit::suggested_button(ui, "Create 2-Bar Clip at Playhead").clicked() {
                st.actions.push(AppAction::CreateClip {
                    track_id: tid,
                    start_beat: st.snap(st.engine.playhead_beat),
                });
            }
            if tr_kind == rustle_core::model::TrackKind::Audio {
                if ui.button(format!("{}  Import Audio File…", icons::MUSIC_NOTES_PLUS)).clicked() {
                    st.actions.push(AppAction::ImportAudioFile(Some(tid)));
                }
                if ui.button(format!("{}  Record from Microphone", icons::MICROPHONE)).clicked() {
                    st.actions.push(AppAction::ToggleRecord);
                }
            }
        });
        return;
    };

    let c_idx = st.song.tracks[tr_idx]
        .clips
        .iter()
        .position(|c| c.id == cid)
        .unwrap();
    let clip_name = st.song.tracks[tr_idx].clips[c_idx].name.clone();
    let color_idx = st.song.tracks[tr_idx].color_index;
    let t_col = track_color(color_idx);

    let avail_w = ui.available_width();
    let kit_cur = st.song.tracks[tr_idx].drum_kit;
    let inst_cur = st.song.tracks[tr_idx].instrument;
    let (mode_label, steps_cur, is_midi) = match st.song.tracks[tr_idx].clips[c_idx].content {
        ClipContent::DrumPattern { steps_per_bar, .. } => ("Drum Sequencer", Some(steps_per_bar), false),
        ClipContent::MidiNotes { .. } => ("Piano Roll", None, true),
        ClipContent::AudioClip { .. } => ("Audio Clip", None, false),
    };

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.allocate_ui_with_layout(
            Vec2::new((avail_w - 34.0).max(80.0), 0.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                ui.spacing_mut().button_padding = Vec2::new(7.0, 3.0);
                ui.spacing_mut().interact_size.y = 24.0;

                let mut flow = FlowWrap::new(ui, 6.0, 4.0, 26.0);
                flow.item(ui, "ed-title", 200.0, |ui| {
                    ui.add(
                        egui::Label::new(kit::display(format!("{clip_name} · {mode_label}"), 15.0))
                            .truncate(),
                    );
                });

                if let Some(steps_val) = steps_cur {
                    flow.item(ui, "ed-kit", 118.0, |ui| {
                        egui::ComboBox::from_id_salt("ed-drum-kit")
                            .selected_text(kit_cur.label())
                            .show_ui(ui, |ui| {
                                for k in DrumKit::ALL {
                                    if ui.selectable_label(kit_cur == k, k.label()).clicked() {
                                        st.actions.push(AppAction::SetTrackDrumKit(tid, k));
                                    }
                                }
                            });
                    });
                    flow.item(ui, "ed-steps", 118.0, |ui| {
                        for n in [16u8, 32u8] {
                            if ui.selectable_label(steps_val == n, format!("{n} Steps")).clicked() {
                                if let ClipContent::DrumPattern { steps_per_bar, .. } =
                                    &mut st.song.tracks[tr_idx].clips[c_idx].content
                                {
                                    *steps_per_bar = n;
                                }
                                st.dirty = true;
                                st.actions.push(AppAction::SyncAudio);
                            }
                        }
                    });
                    flow.item(ui, "ed-pat", 84.0, |ui| {
                        let pat_btn = ui
                            .button(format!("{}  Patterns", icons::SPARKLE))
                            .on_hover_text("Load a starter drum pattern into this clip");
                        egui::Popup::menu(&pat_btn).show(|ui| {
                            for pat_name in ["4-on-Floor", "Hip-Hop", "Breakbeat", "Lo-Fi Swing"] {
                                if ui.button(pat_name).clicked() {
                                    st.push_undo(format!("{pat_name} Pattern"));
                                    if let ClipContent::DrumPattern { rows: r, .. } =
                                        &mut st.song.tracks[tr_idx].clips[c_idx].content
                                    {
                                        **r = drum_preset_rows(pat_name);
                                    }
                                    st.actions.push(AppAction::SyncAudio);
                                    ui.close();
                                }
                            }
                        });
                    });
                    flow.item(ui, "ed-clear-drum", 50.0, |ui| {
                        if ui.button("Clear").on_hover_text("Clear all drum steps").clicked() {
                            st.push_undo("Clear Drum Pattern");
                            if let ClipContent::DrumPattern { rows: r, .. } =
                                &mut st.song.tracks[tr_idx].clips[c_idx].content
                            {
                                **r = [[0; MAX_DRUM_STEPS]; DRUM_ROWS];
                            }
                            st.actions.push(AppAction::SyncAudio);
                        }
                    });
                } else if is_midi {
                    flow.item(ui, "ed-inst", 118.0, |ui| {
                        egui::ComboBox::from_id_salt("ed-inst")
                            .selected_text(inst_cur.label())
                            .show_ui(ui, |ui| {
                                for inst in InstrumentPreset::ALL {
                                    if ui.selectable_label(inst_cur == inst, inst.label()).clicked() {
                                        st.actions.push(AppAction::SetTrackInstrument(tid, inst));
                                    }
                                }
                            });
                    });
                    flow.item(ui, "ed-quant", 82.0, |ui| {
                        if ui
                            .button(format!("{}  Quantize", icons::GRID_FOUR))
                            .on_hover_text("Snap all notes in this clip to the current grid")
                            .clicked()
                        {
                            st.actions.push(AppAction::QuantizeClip {
                                track_id: tid,
                                clip_id: cid,
                            });
                        }
                    });
                    flow.item(ui, "ed-del", 58.0, |ui| {
                        if ui
                            .add_enabled(!st.selected_notes.is_empty(), egui::Button::new("Delete"))
                            .on_hover_text("Delete selected note(s) (Del / Backspace)")
                            .clicked()
                        {
                            st.actions.push(AppAction::DeleteSelectedNotes);
                        }
                    });
                    flow.item(ui, "ed-clear-midi", 50.0, |ui| {
                        if ui
                            .button("Clear")
                            .on_hover_text("Clear all notes in this clip")
                            .clicked()
                        {
                            st.actions.push(AppAction::ClearMidiClip {
                                track_id: tid,
                                clip_id: cid,
                            });
                        }
                    });
                    if avail_w > 900.0 {
                        flow.item(ui, "ed-hint", 300.0, |ui| {
                            ui.label(
                                RichText::new("Click empty to add · Right-click, double-click, or Del to remove")
                                    .small()
                                    .color(p.muted),
                            );
                        });
                    }
                }
                flow.finish(ui);
            },
        );
        ui.allocate_ui_with_layout(
            Vec2::new(30.0, 26.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                if kit::icon_button(ui, icons::CARET_DOWN, "Hide editor").clicked() {
                    st.settings.show_editor = false;
                }
            },
        );
    });
    ui.separator();

    let clip_kind = match st.song.tracks[tr_idx].clips[c_idx].content {
        ClipContent::DrumPattern { .. } => 0,
        ClipContent::MidiNotes { .. } => 1,
        ClipContent::AudioClip { .. } => 2,
    };
    let cref = ClipRef {
        tid,
        cid,
        tr_idx,
        c_idx,
        color: t_col,
    };
    match clip_kind {
        0 => draw_drum_sequencer(ui, st, cref, &p),
        1 => draw_piano_roll(ui, st, cref, &p),
        _ => draw_audio_editor(ui, st, cref, &p),
    }
}

fn empty_editor(ui: &mut Ui, p: &Palette) {
    ui.centered_and_justified(|ui| {
        ui.label(
            RichText::new("Select a clip on the timeline to edit beats, notes, or audio.")
                .color(p.muted),
        );
    });
}

fn draw_drum_sequencer(ui: &mut Ui, st: &mut StudioState, cref: ClipRef, p: &Palette) {
    let tid = cref.tid;
    let tr_idx = cref.tr_idx;
    let c_idx = cref.c_idx;
    let t_col = cref.color;
    let kit = st.song.tracks[tr_idx].drum_kit;
    let clip = &st.song.tracks[tr_idx].clips[c_idx];
    let clip_start = clip.start_beat;
    let clip_end = clip.end_beat();
    let (steps_per_bar, mut rows) = match &clip.content {
        ClipContent::DrumPattern { steps_per_bar, rows } => {
            ((*steps_per_bar).clamp(16, MAX_DRUM_STEPS as u8) as usize, **rows)
        }
        _ => return,
    };

    let bpb = st.song.beats_per_bar().max(1.0);
    let custom_samples = st.song.tracks[tr_idx].custom_drum_samples.clone();
    let ph = st.engine.playhead_beat;
    let active_step = if st.engine.playing && ph >= clip_start && ph < clip_end {
        let rel = ph - clip_start;
        let step_beats = bpb / steps_per_bar as f64;
        Some(((rel / step_beats).floor() as usize) % steps_per_bar)
    } else {
        None
    };

    let mut changed = false;
    let avail_w = ui.available_width();
    let label_w = 122.0;
    let grid_w = (avail_w - label_w - 16.0).max(320.0);
    let pad_w = ((grid_w / steps_per_bar as f32) - 3.0).max(14.0);
    let row_h = 18.0;

    ScrollArea::both()
        .id_salt("drum-seq-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
        for (v_idx, voice_name) in DRUM_VOICE_NAMES.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let has_custom = custom_samples.contains_key(&v_idx);
                let lbl_text = if has_custom {
                    format!("● {voice_name}")
                } else {
                    (*voice_name).to_string()
                };
                let lbl_btn = ui
                    .add_sized(
                        [label_w - 22.0, row_h],
                        egui::Button::new(
                            RichText::new(lbl_text)
                                .size(11.5)
                                .color(if has_custom { p.accent } else { p.fg }),
                        )
                        .fill(p.card_bg)
                        .corner_radius(CornerRadius::same(5)),
                    )
                    .on_hover_text("Click to hear · Right-click to load a custom .wav sample");
                if lbl_btn.clicked() {
                    st.actions.push(AppAction::AuditionTrackDrum {
                        track_id: tid,
                        kit,
                        voice: v_idx,
                        velocity: 112,
                    });
                }
                lbl_btn.context_menu(|ui| {
                    if ui
                        .button(format!("{}  Load Custom Sample…", icons::FOLDER_OPEN))
                        .clicked()
                    {
                        st.actions.push(AppAction::LoadCustomDrumSample {
                            track_id: tid,
                            voice: v_idx,
                        });
                        ui.close();
                    }
                    if has_custom
                        && ui
                            .button(format!("{}  Reset to Kit Sound", icons::ARROW_COUNTER_CLOCKWISE))
                            .clicked()
                        {
                            st.actions.push(AppAction::ClearCustomDrumSample {
                                track_id: tid,
                                voice: v_idx,
                            });
                            ui.close();
                        }
                });
                let pad_sample_btn = ui
                    .add_sized(
                        [19.0, row_h],
                        egui::Button::new(RichText::new(icons::FOLDER_OPEN).size(11.0))
                            .fill(p.card_bg)
                            .corner_radius(CornerRadius::same(5)),
                    )
                    .on_hover_text("Load custom .wav sample for this pad");
                if pad_sample_btn.clicked() {
                    st.actions.push(AppAction::LoadCustomDrumSample {
                        track_id: tid,
                        voice: v_idx,
                    });
                }

                for (s, step_vel) in rows[v_idx].iter_mut().enumerate().take(steps_per_bar) {
                    let (_, rect) = ui.allocate_space(Vec2::new(pad_w, row_h));
                    let group_alt = (s / 4) % 2 == 1;
                    let is_ph = active_step == Some(s);
                    let resp = step_pad(ui, rect, *step_vel, is_ph, group_alt, t_col, p);
                    let shift = ui.input(|i| i.modifiers.shift);
                    if resp.clicked() {
                        st.push_undo("Toggle Drum Step");
                        let cur = *step_vel;
                        *step_vel = if shift {
                            match cur {
                                0 => 127,
                                120..=127 => 96,
                                60..=119 => 52,
                                _ => 0,
                            }
                        } else if cur == 0 {
                            104
                        } else {
                            0
                        };
                        if *step_vel > 0 {
                            st.actions.push(AppAction::AuditionTrackDrum {
                                track_id: tid,
                                kit,
                                voice: v_idx,
                                velocity: *step_vel,
                            });
                        }
                        changed = true;
                    } else if resp.secondary_clicked() {
                        st.push_undo("Adjust Drum Accent");
                        *step_vel = match *step_vel {
                            0 => 127,
                            120..=127 => 96,
                            60..=119 => 52,
                            _ => 0,
                        };
                        changed = true;
                    }
                }
            });
        }
    });

    if changed {
        if let Some(tr) = st.song.find_track_mut(tid)
            && let Some(c) = tr.clips.get_mut(c_idx)
            && let ClipContent::DrumPattern { rows: r, .. } = &mut c.content
        {
            **r = rows;
        }
        st.actions.push(AppAction::SyncAudio);
    }
}

fn draw_piano_roll(ui: &mut Ui, st: &mut StudioState, cref: ClipRef, p: &Palette) {
    let tid = cref.tid;
    let cid = cref.cid;
    let tr_idx = cref.tr_idx;
    let c_idx = cref.c_idx;
    let t_col = cref.color;
    let key_root = st.song.key_root;
    let scale = st.song.scale;
    let clip_start = st.song.tracks[tr_idx].clips[c_idx].start_beat;
    let clip_len = st.song.tracks[tr_idx].clips[c_idx].length_beats;
    let (pattern_beats, mut notes) = match &st.song.tracks[tr_idx].clips[c_idx].content {
        ClipContent::MidiNotes { pattern_beats, notes } => (*pattern_beats, notes.clone()),
        _ => return,
    };
    let span_beats = pattern_beats.max(clip_len).max(4.0);
    let num_rows = (PIANO_HIGH - PIANO_LOW + 1) as usize;
    let total_h = num_rows as f32 * NOTE_ROW_H;
    let avail_w = ui.available_width();
    let grid_w = (avail_w - KEY_COL_W - 18.0).max(360.0);
    let px_beat = grid_w / span_beats as f32;

    let mut changed = false;

    // Reserve space at bottom for the Velocity Lane
    let scroll_h = (ui.available_height() - VEL_LANE_H - 18.0).max(80.0);
    ScrollArea::horizontal()
        .id_salt("piano-roll-hscroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("piano-roll-vscroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
            let (full_rect, _) =
                ui.allocate_exact_size(Vec2::new(KEY_COL_W + grid_w, total_h), Sense::hover());
            let keys_rect = Rect::from_min_size(full_rect.min, Vec2::new(KEY_COL_W, total_h));
            let grid_rect = Rect::from_min_size(
                Pos2::new(full_rect.left() + KEY_COL_W, full_rect.top()),
                Vec2::new(grid_w, total_h),
            );
            let painter = ui.painter();

            for row in 0..num_rows {
                let pitch = PIANO_HIGH - row as u8;
                let y = full_rect.top() + row as f32 * NOTE_ROW_H;
                let is_black = matches!(pitch % 12, 1 | 3 | 6 | 8 | 10);
                let in_scale = scale.contains(pitch, key_root);

                let key_r = Rect::from_min_size(Pos2::new(keys_rect.left(), y), Vec2::new(KEY_COL_W, NOTE_ROW_H));
                let key_bg = if is_black {
                    Color32::from_rgb(0x23, 0x29, 0x26)
                } else {
                    Color32::from_rgb(0xF3, 0xF5, 0xF1)
                };
                let key_fg = if is_black { Color32::WHITE } else { Color32::from_rgb(0x1E, 0x2B, 0x26) };
                painter.rect_filled(key_r, CornerRadius::ZERO, key_bg);
                painter.line_segment([key_r.left_bottom(), key_r.right_bottom()], Stroke::new(0.5, p.line));
                if pitch.is_multiple_of(12) || !is_black {
                    painter.text(
                        Pos2::new(key_r.left() + 6.0, key_r.center().y),
                        Align2::LEFT_CENTER,
                        note_name(pitch),
                        FontId::proportional(9.5),
                        key_fg,
                    );
                }
                let k_resp = ui.interact(key_r, ui.scope_id().with(("pr-key", pitch)), Sense::click_and_drag());
                if k_resp.drag_started() {
                    st.actions.push(AppAction::LiveNoteOn { pitch, velocity: st.play_velocity });
                } else if k_resp.drag_stopped() {
                    st.actions.push(AppAction::LiveNoteOff { pitch });
                } else if k_resp.clicked() {
                    st.actions.push(AppAction::PreviewNote {
                        pitch,
                        velocity: st.play_velocity,
                        duration_secs: 0.28,
                    });
                }

                let lane_r = Rect::from_min_size(Pos2::new(grid_rect.left(), y), Vec2::new(grid_w, NOTE_ROW_H));
                let row_bg = if in_scale {
                    kit::mix(p.view_bg, p.fg, if p.dark { 0.03 } else { 0.015 })
                } else {
                    kit::mix(p.view_bg, Color32::BLACK, if p.dark { 0.14 } else { 0.04 })
                };
                painter.rect_filled(lane_r, CornerRadius::ZERO, row_bg);
                painter.line_segment([lane_r.left_bottom(), lane_r.right_bottom()], Stroke::new(0.5, p.line));
            }

            let snap = st.snap_beats.clamp(0.25, 1.0);
            let mut b = 0.0;
            while b <= span_beats {
                let x = grid_rect.left() + b as f32 * px_beat;
                let is_beat = (b - b.round()).abs() < 0.001;
                let col = if is_beat { p.line } else { kit::mix(p.line, p.view_bg, 0.6) };
                painter.line_segment([Pos2::new(x, grid_rect.top()), Pos2::new(x, grid_rect.bottom())], Stroke::new(1.0, col));
                b += snap;
            }

            let drag_id = ui.scope_id().with(("pr-note-drag", cid));
            let mut delete_id: Option<u64> = None;
            let notes_copy = notes.clone();
            for n in notes_copy {
                if n.pitch < PIANO_LOW || n.pitch > PIANO_HIGH {
                    continue;
                }
                let row = (PIANO_HIGH - n.pitch) as f32;
                let x0 = grid_rect.left() + n.start_beat as f32 * px_beat;
                let w = (n.duration_beats as f32 * px_beat).max(8.0);
                let y0 = grid_rect.top() + row * NOTE_ROW_H + 1.0;
                let nr = Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(w, NOTE_ROW_H - 2.0));
                let is_sel = st.selected_notes.contains(&n.id);
                let fill = kit::mix(t_col, Color32::WHITE, (n.velocity as f32 / 127.0) * 0.25);
                painter.rect_filled(nr, CornerRadius::same(3), fill);
                let border = if is_sel {
                    Stroke::new(2.0, p.fg)
                } else {
                    Stroke::new(1.0, kit::mix(t_col, p.fg, 0.35))
                };
                painter.rect_stroke(nr, CornerRadius::same(3), border, egui::StrokeKind::Inside);

                let res_r = Rect::from_min_max(
                    Pos2::new((nr.right() - 6.0).max(nr.left()), nr.top()),
                    nr.right_bottom(),
                );
                let res_resp = ui.interact(res_r, ui.scope_id().with(("pr-nres", n.id)), Sense::click_and_drag());
                if res_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                let n_resp = ui.interact(nr, ui.scope_id().with(("pr-note", n.id)), Sense::click_and_drag());

                if n_resp.secondary_clicked() || n_resp.double_clicked() {
                    delete_id = Some(n.id);
                } else if n_resp.clicked() {
                    if ui.input(|i| i.modifiers.shift) {
                        if !st.selected_notes.remove(&n.id) {
                            st.selected_notes.insert(n.id);
                        }
                    } else {
                        st.selected_notes.clear();
                        st.selected_notes.insert(n.id);
                    }
                } else if res_resp.drag_started()
                    && let Some(pos) = res_resp.interact_pointer_pos()
                {
                    st.push_undo("Resize Note");
                    let gb = ((pos.x - grid_rect.left()) / px_beat) as f64;
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(
                            drag_id,
                            NoteDrag::Resize {
                                note_id: n.id,
                                orig_dur: n.duration_beats,
                                grab_beat: gb,
                            },
                        );
                    });
                } else if n_resp.drag_started()
                    && let Some(pos) = n_resp.interact_pointer_pos()
                {
                    st.push_undo("Move Note");
                    let gb = ((pos.x - grid_rect.left()) / px_beat) as f64;
                    let gp = PIANO_HIGH as i32 - ((pos.y - grid_rect.top()) / NOTE_ROW_H).floor() as i32;
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(
                            drag_id,
                            NoteDrag::Move {
                                note_id: n.id,
                                orig_beat: n.start_beat,
                                orig_pitch: n.pitch,
                                grab_beat: gb,
                                grab_pitch: gp,
                            },
                        );
                    });
                }
            }

            if let Some(del_id) = delete_id {
                st.push_undo("Delete Note");
                notes.retain(|n| n.id != del_id);
                st.selected_notes.remove(&del_id);
                changed = true;
            }

            if ui.input(|i| i.pointer.primary_down()) {
                if let (Some(pos), Some(drag)) = (
                    ui.input(|i| i.pointer.interact_pos()),
                    ui.ctx().data(|d| d.get_temp::<NoteDrag>(drag_id)),
                ) {
                    let cur_b = ((pos.x - grid_rect.left()) / px_beat) as f64;
                    let cur_p = PIANO_HIGH as i32 - ((pos.y - grid_rect.top()) / NOTE_ROW_H).floor() as i32;
                    match drag {
                        NoteDrag::Move { note_id, orig_beat, orig_pitch, grab_beat, grab_pitch } => {
                            if let Some(note) = notes.iter_mut().find(|n| n.id == note_id) {
                                let nb = st.snap((orig_beat + (cur_b - grab_beat)).max(0.0));
                                let np = (orig_pitch as i32 + (cur_p - grab_pitch))
                                    .clamp(PIANO_LOW as i32, PIANO_HIGH as i32) as u8;
                                if (note.start_beat - nb).abs() > 0.001 || note.pitch != np {
                                    note.start_beat = nb;
                                    note.pitch = np;
                                    changed = true;
                                }
                            }
                        }
                        NoteDrag::Resize { note_id, orig_dur, grab_beat } => {
                            if let Some(note) = notes.iter_mut().find(|n| n.id == note_id) {
                                let nd = st.snap((orig_dur + (cur_b - grab_beat)).max(snap)).max(snap);
                                if (note.duration_beats - nd).abs() > 0.001 {
                                    note.duration_beats = nd;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            } else {
                ui.ctx().data_mut(|d| d.remove::<NoteDrag>(drag_id));
            }

            let grid_resp = ui.interact(grid_rect, ui.scope_id().with(("pr-grid", cid)), Sense::click());
            if grid_resp.clicked()
                && let Some(pos) = grid_resp.interact_pointer_pos()
            {
                let rel_b = ((pos.x - grid_rect.left()) / px_beat).max(0.0) as f64;
                let snapped = ((rel_b / snap).floor() * snap).max(0.0);
                let pitch = (PIANO_HIGH as i32 - ((pos.y - grid_rect.top()) / NOTE_ROW_H).floor() as i32)
                    .clamp(PIANO_LOW as i32, PIANO_HIGH as i32) as u8;
                st.push_undo("Add Note");
                let note = MidiNote::new(pitch, snapped, snap.max(0.5), st.play_velocity);
                st.selected_notes.clear();
                st.selected_notes.insert(note.id);
                notes.push(note);
                st.actions.push(AppAction::PreviewNote {
                    pitch,
                    velocity: st.play_velocity,
                    duration_secs: 0.25,
                });
                changed = true;
            }

            let ph = st.engine.playhead_beat;
            if ph >= clip_start {
                let rel = (ph - clip_start) % pattern_beats.max(1.0);
                let x = grid_rect.left() + rel as f32 * px_beat;
                painter.line_segment(
                    [Pos2::new(x, grid_rect.top()), Pos2::new(x, grid_rect.bottom())],
                    Stroke::new(2.0, p.accent),
                );
            }
        });

    // Velocity Lane docked below the piano roll
    ui.add_space(4.0);
    let (vel_full, _) = ui.allocate_exact_size(Vec2::new(KEY_COL_W + grid_w, VEL_LANE_H), Sense::hover());
    let vel_lbl_r = Rect::from_min_size(vel_full.min, Vec2::new(KEY_COL_W, VEL_LANE_H));
    let vel_grid_r = Rect::from_min_size(
        Pos2::new(vel_full.left() + KEY_COL_W, vel_full.top()),
        Vec2::new(grid_w, VEL_LANE_H),
    );
    let painter = ui.painter();
    painter.rect_filled(vel_lbl_r, CornerRadius::same(4), p.sidebar_bg);
    painter.text(
        vel_lbl_r.center(),
        Align2::CENTER_CENTER,
        "Velocity",
        FontId::proportional(11.0),
        p.muted,
    );
    painter.rect_filled(vel_grid_r, CornerRadius::same(4), p.view_bg);
    painter.rect_stroke(vel_grid_r, CornerRadius::same(4), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);

    for n in &notes {
        let x = vel_grid_r.left() + n.start_beat as f32 * px_beat + 4.0;
        let norm = (n.velocity as f32 / 127.0).clamp(0.05, 1.0);
        let y_top = vel_grid_r.bottom() - 4.0 - norm * (VEL_LANE_H - 10.0);
        let stem_col = if st.selected_notes.contains(&n.id) {
            p.accent
        } else {
            t_col
        };
        painter.line_segment(
            [Pos2::new(x, vel_grid_r.bottom() - 3.0), Pos2::new(x, y_top)],
            Stroke::new(3.0, stem_col),
        );
        painter.circle_filled(Pos2::new(x, y_top), 3.8, stem_col);
    }

    let vel_resp = ui.interact(vel_grid_r, ui.scope_id().with(("pr-vel-lane", cid)), Sense::click_and_drag());
    if vel_resp.drag_started() {
        st.push_undo("Edit Note Velocity");
    }
    if (vel_resp.clicked() || vel_resp.dragged())
        && let Some(pos) = vel_resp.interact_pointer_pos()
    {
        let target_beat = ((pos.x - vel_grid_r.left()) / px_beat) as f64;
        let new_vel = (((vel_grid_r.bottom() - 4.0 - pos.y) / (VEL_LANE_H - 10.0)).clamp(0.08, 1.0) * 127.0)
            .round() as u8;
        if let Some(nearest) = notes
            .iter_mut()
            .min_by(|a, b| (a.start_beat - target_beat).abs().total_cmp(&(b.start_beat - target_beat).abs()))
            && (nearest.start_beat - target_beat).abs() < 0.75
            && nearest.velocity != new_vel
        {
            nearest.velocity = new_vel;
            changed = true;
        }
    }
    });

    if changed {
        if let Some(tr) = st.song.find_track_mut(tid)
            && let Some(c) = tr.clips.get_mut(c_idx)
            && let ClipContent::MidiNotes { notes: dst, .. } = &mut c.content
        {
            *dst = notes;
        }
        st.actions.push(AppAction::SyncAudio);
    }
}

fn draw_audio_editor(ui: &mut Ui, st: &mut StudioState, cref: ClipRef, p: &Palette) {
    let tid = cref.tid;
    let cid = cref.cid;
    let tr_idx = cref.tr_idx;
    let c_idx = cref.c_idx;
    let t_col = cref.color;
    let (
        asset_id,
        mut trim_start,
        mut gain,
        mut fade_in,
        mut fade_out,
        reversed,
        mut playback_rate,
        mut pitch_semitones,
        mut preserve_pitch,
        mut pitch_correction,
    ) = match st.song.tracks[tr_idx].clips[c_idx].content {
        ClipContent::AudioClip {
            asset_id,
            trim_start_secs,
            gain,
            fade_in_secs,
            fade_out_secs,
            reversed,
            playback_rate,
            pitch_semitones,
            preserve_pitch,
            pitch_correction,
        } => (
            asset_id,
            trim_start_secs,
            gain,
            fade_in_secs,
            fade_out_secs,
            reversed,
            playback_rate,
            pitch_semitones,
            preserve_pitch,
            pitch_correction,
        ),
        _ => return,
    };

    let (asset_name, dur_secs, peaks) = st
        .song
        .audio_pool
        .get(&asset_id)
        .map(|a| (a.name.clone(), a.duration_secs(), a.peaks.clone()))
        .unwrap_or_else(|| ("Missing Audio".to_string(), 0.0, Vec::new()));

    let wave_h = (ui.available_height() * 0.32).clamp(44.0, 72.0);
    let (wave_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), wave_h), Sense::hover());
    ui.painter().rect_filled(wave_rect, CornerRadius::same(8), p.view_bg);
    ui.painter()
        .rect_stroke(wave_rect, CornerRadius::same(8), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    if !peaks.is_empty() {
        let cy = wave_rect.center().y;
        let half = wave_rect.height() * 0.42;
        let n = peaks.len();
        for i in 0..n {
            let idx = if reversed { n - 1 - i } else { i };
            let pk = peaks[idx];
            let x = wave_rect.left() + 8.0 + (i as f32 / n as f32) * (wave_rect.width() - 16.0);
            let h = (pk * gain).clamp(0.0, 1.0) * half;
            ui.painter().line_segment(
                [Pos2::new(x, cy - h), Pos2::new(x, cy + h)],
                Stroke::new(2.0, t_col),
            );
        }
    }
    ui.painter().text(
        Pos2::new(wave_rect.left() + 10.0, wave_rect.top() + 6.0),
        Align2::LEFT_TOP,
        format!("{asset_name} · {:.1} s{}", dur_secs, if reversed { " · Reversed" } else { "" }),
        FontId::proportional(11.5),
        p.muted,
    );

    ui.add_space(6.0);
    let mut changed = false;
    let key_tag = format!(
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
    let mic_peak = st.engine.mic_peak;
    let monitor_on = st.settings.monitor_input;

    ScrollArea::vertical()
        .id_salt("audio-ed-controls")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            ui.spacing_mut().interact_size.y = 15.0;
            ui.spacing_mut().slider_rail_height = 4.0;
            ui.spacing_mut().slider_width = 74.0;
            ui.spacing_mut().button_padding = Vec2::new(6.0, 2.0);

            let mut flow = FlowWrap::new(ui, 10.0, 6.0, 26.0);
            flow.item(ui, "ae-gain", 165.0, |ui| {
                let old_g = gain;
                ui.label(RichText::new("Gain").small());
                if ui
                    .add(
                        egui::Slider::new(&mut gain, 0.0..=2.0)
                            .fixed_decimals(2)
                            .trailing_fill(true),
                    )
                    .changed()
                    && (gain - old_g).abs() > 0.005
                {
                    changed = true;
                }
            });
            flow.item(ui, "ae-trim", 196.0, |ui| {
                let old_t = trim_start;
                ui.label(RichText::new("Trim Start").small());
                if ui
                    .add(
                        egui::Slider::new(&mut trim_start, 0.0..=dur_secs.max(0.1))
                            .suffix(" s")
                            .fixed_decimals(2)
                            .trailing_fill(true),
                    )
                    .changed()
                    && (trim_start - old_t).abs() > 0.005
                {
                    changed = true;
                }
            });
            flow.item(ui, "ae-fi", 184.0, |ui| {
                let old_fi = fade_in;
                ui.label(RichText::new("Fade In").small());
                if ui
                    .add(
                        egui::Slider::new(&mut fade_in, 0.0..=4.0)
                            .suffix(" s")
                            .fixed_decimals(2)
                            .trailing_fill(true),
                    )
                    .changed()
                    && (fade_in - old_fi).abs() > 0.005
                {
                    changed = true;
                }
            });
            flow.item(ui, "ae-fo", 192.0, |ui| {
                let old_fo = fade_out;
                ui.label(RichText::new("Fade Out").small());
                if ui
                    .add(
                        egui::Slider::new(&mut fade_out, 0.0..=4.0)
                            .suffix(" s")
                            .fixed_decimals(2)
                            .trailing_fill(true),
                    )
                    .changed()
                    && (fade_out - old_fo).abs() > 0.005
                {
                    changed = true;
                }
            });
            flow.item(ui, "ae-spd", 178.0, |ui| {
                let old_rate = playback_rate;
                ui.label(RichText::new("Speed").small());
                if ui
                    .add(
                        egui::Slider::new(&mut playback_rate, 0.5..=2.0)
                            .suffix("x")
                            .fixed_decimals(2)
                            .trailing_fill(true),
                    )
                    .changed()
                    && (playback_rate - old_rate).abs() > 0.005
                {
                    changed = true;
                }
            });
            flow.item(ui, "ae-fit", 92.0, |ui| {
                if ui
                    .button(format!("{}  Fit to Clip", icons::ARROWS_IN_LINE_HORIZONTAL))
                    .on_hover_text("Match audio speed to fit this clip length at current BPM")
                    .clicked()
                {
                    st.actions.push(AppAction::FitAudioClipToBars {
                        track_id: tid,
                        clip_id: cid,
                    });
                }
            });
            flow.item(ui, "ae-pitch", 176.0, |ui| {
                let old_pitch = pitch_semitones;
                ui.label(RichText::new("Pitch").small());
                if ui
                    .add(
                        egui::Slider::new(&mut pitch_semitones, -12.0..=12.0)
                            .step_by(0.5)
                            .suffix(" st")
                            .fixed_decimals(1)
                            .trailing_fill(true),
                    )
                    .changed()
                    && (pitch_semitones - old_pitch).abs() > 0.05
                {
                    changed = true;
                }
            });
            flow.item(ui, "ae-keep", 96.0, |ui| {
                if toggle_chip(
                    ui,
                    icons::LOCK_SIMPLE,
                    "Keep Pitch",
                    preserve_pitch,
                    "Preserve pitch when changing playback speed",
                    p,
                )
                .clicked()
                {
                    preserve_pitch = !preserve_pitch;
                    changed = true;
                }
            });
            flow.item(ui, "ae-tune", 218.0, |ui| {
                let mut tune_pct = pitch_correction * 100.0;
                let old_tune = tune_pct;
                ui.label(RichText::new(format!("Vocal Tune ({key_tag})")).small())
                    .on_hover_text("Snap vocal/melodic pitch cleanly into the song key");
                if ui
                    .add(
                        egui::Slider::new(&mut tune_pct, 0.0..=100.0)
                            .suffix("%")
                            .fixed_decimals(0)
                            .trailing_fill(true),
                    )
                    .changed()
                    && (tune_pct - old_tune).abs() > 0.5
                {
                    pitch_correction = (tune_pct / 100.0).clamp(0.0, 1.0);
                    changed = true;
                }
            });
            flow.item(ui, "ae-slice", 106.0, |ui| {
                if ui
                    .button(format!("{}  Slice to Pads", icons::SQUARES_FOUR))
                    .on_hover_text("Chop this audio clip into 8 drum pads on a new Drums track")
                    .clicked()
                {
                    st.actions.push(AppAction::SliceAudioToPads {
                        track_id: tid,
                        clip_id: cid,
                    });
                }
            });
            flow.item(ui, "ae-norm", 94.0, |ui| {
                if ui
                    .button(format!("{}  Normalize", icons::WAVEFORM))
                    .on_hover_text("Raise peak level cleanly to 95%")
                    .clicked()
                {
                    st.actions.push(AppAction::NormalizeAudioClip {
                        track_id: tid,
                        clip_id: cid,
                    });
                }
            });
            flow.item(ui, "ae-rev", 84.0, |ui| {
                if toggle_chip(
                    ui,
                    icons::ARROWS_LEFT_RIGHT,
                    "Reverse",
                    reversed,
                    "Play this audio clip backwards",
                    p,
                )
                .clicked()
                {
                    st.actions.push(AppAction::ToggleReverseAudioClip {
                        track_id: tid,
                        clip_id: cid,
                    });
                }
            });
            flow.item(ui, "ae-mic", 164.0, |ui| {
                ui.label(RichText::new("Mic").small());
                let (m_rect, _) = ui.allocate_exact_size(Vec2::new(52.0, 10.0), Sense::hover());
                draw_mono_meter(ui, m_rect, mic_peak, p);
                if toggle_chip(
                    ui,
                    icons::HEADPHONES,
                    "Monitor",
                    monitor_on,
                    "Hear live microphone input",
                    p,
                )
                .clicked()
                {
                    st.actions.push(AppAction::SetInputMonitoring(!monitor_on));
                }
            });
            flow.item(ui, "ae-imp", 114.0, |ui| {
                if ui
                    .button(format!("{}  Import Audio…", icons::MUSIC_NOTES_PLUS))
                    .clicked()
                {
                    st.actions.push(AppAction::ImportAudioFile(Some(tid)));
                }
            });
            flow.finish(ui);
        });

    if changed {
        if let Some(tr) = st.song.find_track_mut(tid)
            && let Some(c) = tr.clips.get_mut(c_idx)
        {
            c.content = ClipContent::AudioClip {
                asset_id,
                trim_start_secs: trim_start,
                gain,
                fade_in_secs: fade_in,
                fade_out_secs: fade_out,
                reversed,
                playback_rate,
                pitch_semitones,
                preserve_pitch,
                pitch_correction,
            };
        }
        st.dirty = true;
        st.actions.push(AppAction::SyncAudio);
    }
}

fn drum_preset_rows(name: &str) -> [[u8; MAX_DRUM_STEPS]; DRUM_ROWS] {
    let mut rows = [[0u8; MAX_DRUM_STEPS]; DRUM_ROWS];
    match name {
        "4-on-Floor" => {
            for s in [0, 4, 8, 12] {
                rows[0][s] = 116;
            }
            for s in [4, 12] {
                rows[2][s] = 104;
            }
            for s in [2, 6, 10, 14] {
                rows[4][s] = 92;
            }
            for s in [0, 4, 8, 12] {
                rows[3][s] = 74;
            }
        }
        "Hip-Hop" => {
            for s in [0, 3, 7, 10] {
                rows[0][s] = 118;
            }
            for s in [4, 12] {
                rows[1][s] = 112;
            }
            for s in (0..16).step_by(2) {
                rows[3][s] = 88;
            }
            rows[3][15] = 68;
        }
        "Breakbeat" => {
            for s in [0, 6, 10] {
                rows[0][s] = 118;
            }
            for s in [4, 12] {
                rows[1][s] = 112;
            }
            rows[1][9] = 62;
            rows[1][15] = 66;
            for (s, cell) in rows[3].iter_mut().enumerate().take(16) {
                if s != 14 {
                    *cell = if s.is_multiple_of(2) { 92 } else { 68 };
                }
            }
            rows[4][14] = 86;
        }
        _ => {
            // Lo-Fi Swing
            for s in [0, 7, 10] {
                rows[0][s] = 106;
            }
            for s in [4, 12] {
                rows[1][s] = 96;
                rows[2][s] = 72;
            }
            for s in (0..16).step_by(2) {
                rows[3][s] = 76;
            }
            rows[6][3] = 64;
            rows[6][11] = 68;
        }
    }
    rows
}
