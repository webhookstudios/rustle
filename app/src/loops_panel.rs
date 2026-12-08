//! Left collapsible Loop Browser with search, category filter, live audition, and one-click add.

use egui::{CornerRadius, Margin, RichText, ScrollArea, Stroke, TextEdit, Ui, Vec2};
use rustle_core::loops::{self, LoopCategory};
use rustle_core::model::NOTE_NAMES;
use sedge_kit::{self as kit, icons};

use crate::state::{AppAction, StudioState};

pub fn draw(ui: &mut Ui, st: &mut StudioState) {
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
            let card = kit::card(ui).inner_margin(Margin::symmetric(10, 8));
            let card_resp = card.show(ui, |ui| {
                ui.horizontal(|ui| {
                    let aud_icon = if is_aud { icons::STOP } else { icons::PLAY };
                    let aud_tip = if is_aud { "Stop preview" } else { "Preview loop" };
                    if kit::icon_button_sized(ui, aud_icon, aud_tip, 15.0, true, None).clicked() {
                        st.actions.push(AppAction::ToggleLoopAudition(item.id.to_string()));
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(item.name).strong().size(13.0));
                        ui.label(
                            RichText::new(format!(
                                "{} · {} bars · {} BPM",
                                item.category.label(),
                                item.bars,
                                item.native_bpm
                            ))
                            .small()
                            .color(p.muted),
                        );
                    });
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
            let drag_resp = ui
                .interact(
                    card_resp.response.rect,
                    ui.scope_id().with(("loop-drag", item.id)),
                    egui::Sense::drag(),
                )
                .on_hover_text("Drag onto any track and bar on the timeline");
            if drag_resp.drag_started() {
                st.dragging_loop_id = Some(item.id.to_string());
            }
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
