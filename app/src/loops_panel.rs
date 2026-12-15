//! Left collapsible Loop Browser with search, category filter, live audition, and one-click add.

use egui::{CornerRadius, Margin, RichText, ScrollArea, Stroke, TextEdit, Ui, Vec2};
use rustle_core::loops::{self, LoopCategory};
use rustle_core::model::NOTE_NAMES;
use sedge_kit::{self as kit, icons};

use crate::state::{AppAction, StudioState};

pub fn draw(ui: &mut Ui, st: &mut StudioState) {
    ui.set_max_width(ui.available_width());
    let p = kit::palette(ui.ctx());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(kit::display("Loops", 18.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let key_txt = NOTE_NAMES[st.song.key_root as usize % 12];
            kit::badge(ui, &format!("Key {key_txt}"));
        });
    });
    ui.label(
        RichText::new("Preview or drop onto your song at the playhead.")
            .small()
            .color(p.muted),
    );
    ui.add_space(6.0);

    // Search field
    ui.add(
        TextEdit::singleline(&mut st.loop_search)
            .hint_text("Search loops…")
            .desired_width(f32::INFINITY),
    );
    ui.add_space(6.0);

    // Category filter chips
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        for cat in LoopCategory::TABS {
            let on = st.loop_category == cat;
            let fill = if on { p.accent_bg } else { p.card_bg };
            let fg = if on { p.accent_fg } else { p.fg };
            let b = egui::Button::new(RichText::new(cat.label()).size(11.5).color(fg))
                .fill(fill)
                .stroke(Stroke::new(1.0, if on { p.accent_bg } else { p.line }))
                .corner_radius(CornerRadius::same(10));
            if ui.add(b).clicked() {
                st.loop_category = cat;
            }
        }
    });
    ui.add_space(6.0);
    ui.separator();

    let query = st.loop_search.trim().to_ascii_lowercase();
    let all = loops::library();

    ScrollArea::vertical().id_salt("loops-scroll").show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let mut shown = 0usize;
        for item in all {
            if st.loop_category != LoopCategory::All && item.category != st.loop_category {
                continue;
            }
            if !query.is_empty()
                && !item.name.to_ascii_lowercase().contains(&query)
                && !item.category.label().to_ascii_lowercase().contains(&query)
            {
                continue;
            }
            shown += 1;
            let is_aud = st.engine.auditioning_loop_id.as_deref() == Some(item.id);
            let card = kit::card(ui).inner_margin(Margin::symmetric(8, 8));
            card.show(ui, |ui| {
                let inner_w = ui.available_width();
                let text_w = (inner_w - 68.0).max(50.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Left Play/Stop preview button (not covered by card drag)
                    let aud_tip = if is_aud { "Stop preview" } else { "Preview loop sound" };
                    let (btn_rect, btn_resp) =
                        ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
                    if ui.is_rect_visible(btn_rect) {
                        let c = btn_rect.center();
                        let bg = if is_aud {
                            if btn_resp.hovered() {
                                kit::mix(p.accent_bg, p.fg, 0.14)
                            } else {
                                p.accent_bg
                            }
                        } else if btn_resp.hovered() {
                            p.hover
                        } else {
                            kit::mix(p.card_bg, p.fg, if p.dark { 0.08 } else { 0.05 })
                        };
                        ui.painter().circle_filled(c, 13.5, bg);
                        if is_aud {
                            let sq = egui::Rect::from_center_size(c, Vec2::splat(9.0));
                            ui.painter().rect_filled(sq, CornerRadius::same(2), p.accent_fg);
                        } else {
                            let cx = c.x + 1.2;
                            let r = 6.2;
                            let tri = vec![
                                egui::pos2(cx - r * 0.72, c.y - r * 0.90),
                                egui::pos2(cx + r * 1.02, c.y),
                                egui::pos2(cx - r * 0.72, c.y + r * 0.90),
                            ];
                            ui.painter()
                                .add(egui::Shape::convex_polygon(tri, p.fg, Stroke::NONE));
                        }
                    }
                    if btn_resp.on_hover_text(aud_tip).clicked() {
                        st.actions.push(AppAction::ToggleLoopAudition(item.id.to_string()));
                    }

                    // Middle text area (draggable onto timeline)
                    let mid = ui.allocate_ui_with_layout(
                        Vec2::new(text_w, 32.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add(egui::Label::new(RichText::new(item.name).strong().size(13.0)).truncate());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{} · {} bars · {} BPM",
                                        item.category.label(),
                                        item.bars,
                                        item.native_bpm
                                    ))
                                    .small()
                                    .color(p.muted),
                                )
                                .truncate(),
                            );
                        },
                    );
                    let drag_resp = ui
                        .interact(
                            mid.response.rect,
                            ui.scope_id().with(("loop-drag", item.id)),
                            egui::Sense::drag(),
                        )
                        .on_hover_text("Drag onto any track and bar on the timeline");
                    if drag_resp.drag_started() {
                        st.dragging_loop_id = Some(item.id.to_string());
                    }

                    // Right "+" button
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::icon_button_sized(
                            ui,
                            icons::PLUS,
                            "Add loop at playhead",
                            15.0,
                            true,
                            None,
                        )
                        .clicked()
                        {
                            st.actions.push(AppAction::AddLoop {
                                loop_id: item.id.to_string(),
                            });
                        }
                    });
                });
            });
        }
        if shown == 0 {
            ui.add_space(20.0);
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("No matching loops.").color(p.muted));
            });
        }
    });

    // Floating drag pill near pointer while dragging a loop
    if let Some(drag_id) = st.dragging_loop_id.clone()
        && let Some(pos) = ui.ctx().pointer_interact_pos()
        && let Some(item) = loops::find_by_id(&drag_id)
    {
        egui::Area::new(egui::Id::unique("loop-drag-ghost"))
            .fixed_pos(pos + Vec2::new(14.0, 14.0))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(p.accent_bg)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{}  {}", icons::WAVEFORM, item.name))
                                .strong()
                                .color(p.accent_fg),
                        );
                    });
            });
    }
}
