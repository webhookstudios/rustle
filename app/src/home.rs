//! Sedge Start Screen: Hero quick actions, starter song templates with icon tiles,
//! and clean full-row recent projects.

use egui::{
    Align, Align2, CornerRadius, FontId, Layout, Margin, Pos2, Rect, Response, RichText,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};
use rustle_core::templates::{TEMPLATES, TemplateId, TemplateInfo};
use sedge_kit::{self as kit, icons};

use crate::state::{AppAction, StudioState};

pub fn draw(ui: &mut Ui, st: &mut StudioState, icon: Option<&egui::TextureHandle>) {
    let ctx = ui.ctx().clone();
    let p = kit::palette(&ctx);

    ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(32.0);
        let avail = ui.available_width();
        let col_w = (avail - 32.0).clamp(300.0, 980.0);
        let pad = ((avail - col_w) * 0.5).max(16.0);

        ui.horizontal(|ui| {
            ui.add_space(pad);
            ui.vertical(|ui| {
                ui.set_width(col_w);

                // Hero row: icon + title/subtitle on left, action buttons on right (or stacked on narrow windows)
                let hero_btns = |ui: &mut Ui, st: &mut StudioState| {
                    if kit::suggested_button(ui, &format!("{}  New blank song", icons::PLUS))
                        .clicked()
                    {
                        st.actions.push(AppAction::NewTemplate(TemplateId::EmptySong));
                    }
                    if ui
                        .button(format!("{}  Open project…", icons::FOLDER_OPEN))
                        .clicked()
                    {
                        st.actions.push(AppAction::OpenProjectDialog);
                    }
                    if st.has_session && ui.button("Back to studio").clicked() {
                        st.actions.push(AppAction::ResumeStudio);
                    }
                };
                if col_w >= 680.0 {
                    let actions_w = if st.has_session { 410.0 } else { 290.0 };
                    let left_w = (col_w - actions_w - 16.0).max(240.0);
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(left_w, 64.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                if let Some(tex) = icon {
                                    ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::splat(54.0)));
                                    ui.add_space(12.0);
                                }
                                ui.vertical(|ui| {
                                    ui.label(kit::display("Rustle", 34.0));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(
                                                "Make music with loops, beats and instruments on your own computer.",
                                            )
                                            .color(p.muted),
                                        )
                                        .wrap(),
                                    );
                                });
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            hero_btns(ui, st);
                        });
                    });
                } else {
                    ui.horizontal(|ui| {
                        if let Some(tex) = icon {
                            ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::splat(48.0)));
                            ui.add_space(10.0);
                        }
                        ui.vertical(|ui| {
                            ui.label(kit::display("Rustle", 30.0));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        "Make music with loops, beats and instruments on your own computer.",
                                    )
                                    .color(p.muted),
                                )
                                .wrap(),
                            );
                        });
                    });
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                        hero_btns(ui, st);
                    });
                }

                ui.add_space(28.0);

                // Starter templates
                ui.label(kit::display("Start a song", 22.0));
                ui.add_space(10.0);
                let cols = if col_w >= 760.0 { 2 } else { 1 };
                let card_w = (col_w - (cols as f32 - 1.0) * 12.0) / cols as f32;

                let starter_tmpls: Vec<_> = TEMPLATES
                    .iter()
                    .copied()
                    .filter(|t| t.id != TemplateId::EmptySong)
                    .collect();
                let blank_tmpl = TEMPLATES
                    .iter()
                    .copied()
                    .find(|t| t.id == TemplateId::EmptySong);

                egui::Grid::new("home-templates")
                    .spacing(Vec2::splat(12.0))
                    .show(ui, |ui| {
                        for (i, tmpl) in starter_tmpls.iter().enumerate() {
                            if template_card(ui, tmpl, card_w, 94.0, &p).clicked() {
                                st.actions.push(AppAction::NewTemplate(tmpl.id));
                            }
                            if i % cols == cols - 1 {
                                ui.end_row();
                            }
                        }
                    });

                if let Some(blank) = blank_tmpl {
                    ui.add_space(12.0);
                    if template_card(ui, &blank, col_w, 76.0, &p).clicked() {
                        st.actions.push(AppAction::NewTemplate(blank.id));
                    }
                }

                ui.add_space(26.0);

                // Recent projects
                ui.label(kit::display("Recent projects", 22.0));
                ui.add_space(10.0);
                if st.settings.recent_files.is_empty() {
                    kit::card(ui).inner_margin(Margin::same(18)).show(ui, |ui| {
                        ui.set_width((col_w - 38.0).max(200.0));
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "No recent projects yet. Pick a starter song above, or drop any .rustle, .mid, or audio file anywhere to open it.",
                                )
                                .color(p.muted),
                            )
                            .wrap(),
                        );
                    });
                } else {
                    let recents = st.settings.recent_files.clone();
                    kit::card(ui).inner_margin(Margin::same(6)).show(ui, |ui| {
                        for path in recents {
                            let name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("Song");
                            let dir = path
                                .parent()
                                .map(|d| d.display().to_string())
                                .unwrap_or_default();
                            let row_w = ui.available_width();
                            let (r, resp) =
                                ui.allocate_exact_size(Vec2::new(row_w, 36.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(r, CornerRadius::same(8), p.hover);
                            }
                            ui.painter().text(
                                Pos2::new(r.left() + 12.0, r.center().y),
                                Align2::LEFT_CENTER,
                                icons::MUSIC_NOTES,
                                FontId::proportional(15.0),
                                p.accent,
                            );

                            let name_left = r.left() + 36.0;
                            let split_x = r.left() + row_w * 0.48;
                            let name_clip = Rect::from_min_max(
                                Pos2::new(name_left, r.top()),
                                Pos2::new(split_x, r.bottom()),
                            );
                            ui.painter()
                                .with_clip_rect(ui.clip_rect().intersect(name_clip))
                                .text(
                                    Pos2::new(name_left, r.center().y),
                                    Align2::LEFT_CENTER,
                                    name,
                                    FontId::proportional(13.5),
                                    p.fg,
                                );

                            let dir_clip = Rect::from_min_max(
                                Pos2::new(r.left() + row_w * 0.50, r.top()),
                                Pos2::new(r.right() - 12.0, r.bottom()),
                            );
                            ui.painter()
                                .with_clip_rect(ui.clip_rect().intersect(dir_clip))
                                .text(
                                    Pos2::new(r.right() - 12.0, r.center().y),
                                    Align2::RIGHT_CENTER,
                                    dir,
                                    FontId::proportional(11.5),
                                    p.muted,
                                );

                            let row_tip = path.display().to_string();
                            if resp.on_hover_text(row_tip).clicked() {
                                st.actions.push(AppAction::OpenRecentProject(path));
                            }
                        }
                    });
                }

                ui.add_space(28.0);
            });
        });
    });
}

fn template_card(
    ui: &mut Ui,
    tmpl: &TemplateInfo,
    width: f32,
    height: f32,
    p: &kit::Palette,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let fill = if resp.hovered() { p.hover } else { p.card_bg };
    let stroke_col = if resp.hovered() { p.accent } else { p.line };
    ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, stroke_col),
        egui::StrokeKind::Inside,
    );

    let tile_r = Rect::from_min_size(
        Pos2::new(rect.left() + 16.0, rect.center().y - 21.0),
        Vec2::splat(42.0),
    );
    ui.painter().rect_filled(
        tile_r,
        CornerRadius::same(10),
        kit::mix(p.card_bg, p.accent_bg, if p.dark { 0.24 } else { 0.14 }),
    );

    let icon = match tmpl.id {
        TemplateId::MorningLoop => icons::MUSIC_NOTES,
        TemplateId::LoFiBeat => icons::DISC,
        TemplateId::AcousticSketch => icons::MICROPHONE_STAGE,
        TemplateId::SynthGroove => icons::WAVE_SINE,
        TemplateId::EmptySong => icons::SLIDERS_HORIZONTAL,
    };
    ui.painter().text(
        tile_r.center(),
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(20.0),
        p.accent,
    );

    let text_left = tile_r.right() + 14.0;
    let text_right = rect.right() - 16.0;
    let text_w = (text_right - text_left).max(80.0);
    let title_y = if height < 84.0 {
        rect.top() + 25.0
    } else {
        rect.top() + 26.0
    };

    let meta = format!("{} BPM · {}", tmpl.bpm, tmpl.key);
    let meta_galley = ui.painter().layout_no_wrap(
        meta,
        FontId::proportional(11.5),
        p.muted,
    );
    let meta_w = meta_galley.size().x;
    let title_clip = Rect::from_min_max(
        Pos2::new(text_left, rect.top()),
        Pos2::new((text_right - meta_w - 10.0).max(text_left + 40.0), rect.bottom()),
    );
    ui.painter()
        .with_clip_rect(ui.clip_rect().intersect(title_clip))
        .text(
            Pos2::new(text_left, title_y),
            Align2::LEFT_CENTER,
            tmpl.name,
            FontId::proportional(15.5),
            p.fg,
        );
    ui.painter().galley(
        Pos2::new(text_right - meta_w, title_y - meta_galley.size().y * 0.5),
        meta_galley,
        p.muted,
    );

    let desc_galley = ui.painter().layout(
        tmpl.description.to_string(),
        FontId::proportional(12.5),
        p.muted,
        text_w,
    );
    let desc_y = title_y + 15.0;
    ui.painter()
        .with_clip_rect(ui.clip_rect().intersect(rect))
        .galley(Pos2::new(text_left, desc_y), desc_galley, p.muted);

    resp
}
