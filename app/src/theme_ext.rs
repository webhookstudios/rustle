//! Sedge track colors, meters, pill toggles, and cross-platform shortcut formatting.

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Response, RichText, Sense, Stroke, Ui, Vec2};
use sedge_kit::{self as kit, Palette};

pub const TRACK_COLORS: [Color32; 8] = [
    Color32::from_rgb(0x2A, 0x8F, 0x82), // Sedge Teal
    Color32::from_rgb(0x4E, 0x8A, 0x4E), // Pine
    Color32::from_rgb(0xC9, 0x8B, 0x2E), // Ochre
    Color32::from_rgb(0xC4, 0x5D, 0x47), // Terracotta
    Color32::from_rgb(0x47, 0x7A, 0xA8), // Slate Blue
    Color32::from_rgb(0x6D, 0x8C, 0x62), // Sage
    Color32::from_rgb(0x8E, 0x61, 0x99), // Plum
    Color32::from_rgb(0xB8, 0x71, 0x42), // Copper
];

pub fn track_color(index: usize) -> Color32 {
    TRACK_COLORS[index % TRACK_COLORS.len()]
}

pub fn clip_fill(index: usize, selected: bool, p: &Palette) -> Color32 {
    let base = track_color(index);
    let mix_amt = if p.dark {
        if selected { 0.42 } else { 0.28 }
    } else if selected {
        0.34
    } else {
        0.22
    };
    kit::mix(p.card_bg, base, mix_amt)
}

pub fn clip_stroke(index: usize, selected: bool, p: &Palette) -> Stroke {
    let base = track_color(index);
    if selected {
        Stroke::new(2.0, if p.dark { kit::mix(base, Color32::WHITE, 0.35) } else { base })
    } else {
        Stroke::new(1.0, kit::mix(p.line, base, 0.55))
    }
}

pub fn cmd_key(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘+{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

pub fn pill_toggle(
    ui: &mut Ui,
    label: &str,
    active: bool,
    active_bg: Color32,
    tip: &str,
    p: &Palette,
) -> Response {
    let fill = if active {
        active_bg
    } else {
        kit::mix(p.card_bg, p.fg, if p.dark { 0.08 } else { 0.05 })
    };
    let fg = if active {
        Color32::WHITE
    } else {
        p.muted
    };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::new(4.0, 2.0);
        ui.spacing_mut().interact_size = Vec2::new(22.0, 20.0);
        let btn = egui::Button::new(RichText::new(label).size(11.0).strong().color(fg))
            .fill(fill)
            .stroke(Stroke::new(1.0, if active { active_bg } else { p.line }))
            .corner_radius(CornerRadius::same(6))
            .min_size(Vec2::new(22.0, 20.0));
        ui.add(btn).on_hover_text(tip)
    })
    .inner
}

pub fn play_pause_button(
    ui: &mut Ui,
    playing: bool,
    tip: &str,
    side: f32,
    p: &Palette,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill = if resp.hovered() {
            kit::mix(p.accent_bg, p.fg, 0.12)
        } else {
            p.accent_bg
        };
        let c = rect.center();
        painter.circle_filled(c, side / 2.0, fill);
        if playing {
            let bar_w = side * 0.13;
            let bar_h = side * 0.40;
            let gap = side * 0.11;
            let y0 = c.y - bar_h * 0.5;
            let left = Rect::from_min_size(egui::pos2(c.x - gap * 0.5 - bar_w, y0), Vec2::new(bar_w, bar_h));
            let right = Rect::from_min_size(egui::pos2(c.x + gap * 0.5, y0), Vec2::new(bar_w, bar_h));
            painter.rect_filled(left, CornerRadius::same(2), p.accent_fg);
            painter.rect_filled(right, CornerRadius::same(2), p.accent_fg);
        } else {
            let cx = c.x + side * 0.045;
            let r = side * 0.25;
            let tri = vec![
                egui::pos2(cx - r * 0.72, c.y - r * 0.90),
                egui::pos2(cx + r * 1.02, c.y),
                egui::pos2(cx - r * 0.72, c.y + r * 0.90),
            ];
            painter.add(egui::Shape::convex_polygon(tri, p.accent_fg, Stroke::NONE));
        }
    }
    resp.on_hover_text(tip)
}

pub fn draw_stereo_meter(ui: &mut Ui, rect: Rect, left: f32, right: f32, p: &Palette) {
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(3),
        kit::mix(p.view_bg, p.fg, if p.dark { 0.08 } else { 0.06 }),
    );
    let half_h = (rect.height() - 1.0) * 0.5;
    for (idx, level) in [left, right].into_iter().enumerate() {
        let clamped = level.clamp(0.0, 1.0);
        if clamped <= 0.005 {
            continue;
        }
        let y0 = rect.top() + idx as f32 * (half_h + 1.0);
        let bar = Rect::from_min_size(
            egui::pos2(rect.left(), y0),
            Vec2::new(rect.width() * clamped, half_h.max(2.0)),
        );
        let col = if clamped > 0.90 {
            Color32::from_rgb(0xD9, 0x53, 0x4F)
        } else if clamped > 0.72 {
            Color32::from_rgb(0xD9, 0x9B, 0x2E)
        } else {
            p.accent_bg
        };
        painter.rect_filled(bar, CornerRadius::same(2), col);
    }
}

pub fn draw_mono_meter(ui: &mut Ui, rect: Rect, level: f32, p: &Palette) {
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(3),
        kit::mix(p.view_bg, p.fg, if p.dark { 0.08 } else { 0.06 }),
    );
    let clamped = level.clamp(0.0, 1.0);
    if clamped > 0.005 {
        let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width() * clamped, rect.height()));
        let col = if clamped > 0.90 {
            Color32::from_rgb(0xD9, 0x53, 0x4F)
        } else if clamped > 0.72 {
            Color32::from_rgb(0xD9, 0x9B, 0x2E)
        } else {
            p.accent_bg
        };
        painter.rect_filled(bar, CornerRadius::same(2), col);
    }
}

pub fn toggle_chip(ui: &mut Ui, icon: &str, label: &str, on: bool, tip: &str, p: &Palette) -> Response {
    let fill = if on {
        kit::mix(p.window_bg, p.accent_bg, if p.dark { 0.35 } else { 0.18 })
    } else {
        Color32::TRANSPARENT
    };
    let text_col = if on { p.accent } else { p.fg };
    let stroke = if on {
        Stroke::new(1.0, p.accent_bg)
    } else {
        Stroke::new(1.0, p.line)
    };
    let text = if label.is_empty() {
        icon.to_string()
    } else {
        format!("{icon} {label}")
    };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = if label.is_empty() {
            Vec2::new(5.0, 3.0)
        } else {
            Vec2::new(8.0, 3.0)
        };
        ui.spacing_mut().interact_size.y = 26.0;
        let min_w = if label.is_empty() { 26.0 } else { 0.0 };
        let b = egui::Button::new(RichText::new(text).size(12.5).color(text_col))
            .wrap_mode(egui::TextWrapMode::Extend)
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(min_w, 26.0));
        ui.add(b).on_hover_text(tip)
    })
    .inner
}

pub fn step_pad(
    ui: &mut Ui,
    rect: Rect,
    vel: u8,
    is_playhead: bool,
    group_alt: bool,
    track_col: Color32,
    p: &Palette,
) -> Response {
    let resp = ui.allocate_rect(rect, Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let off_bg = if group_alt {
            kit::mix(p.card_bg, p.fg, if p.dark { 0.08 } else { 0.05 })
        } else {
            kit::mix(p.card_bg, p.fg, if p.dark { 0.03 } else { 0.02 })
        };
        let fill = if vel > 0 {
            let intensity = (vel as f32 / 127.0).clamp(0.35, 1.0);
            kit::mix(off_bg, track_col, intensity * 0.85)
        } else if resp.hovered() {
            kit::mix(off_bg, track_col, 0.25)
        } else {
            off_bg
        };
        painter.rect_filled(rect, CornerRadius::same(5), fill);
        if vel > 0 {
            let h = (rect.height() - 6.0) * (vel as f32 / 127.0);
            let bar = Rect::from_min_max(
                egui::pos2(rect.left() + 4.0, rect.bottom() - 3.0 - h),
                egui::pos2(rect.right() - 4.0, rect.bottom() - 3.0),
            );
            painter.rect_filled(bar, CornerRadius::same(2), kit::mix(track_col, Color32::WHITE, 0.35));
        }
        let stroke = if is_playhead {
            Stroke::new(2.0, p.accent)
        } else if vel > 0 {
            Stroke::new(1.0, track_col)
        } else {
            Stroke::new(1.0, p.line)
        };
        painter.rect_stroke(rect, CornerRadius::same(5), stroke, egui::StrokeKind::Inside);
    }
    let _ = FontId::proportional(11.0);
    resp
}

/// Immediate-mode horizontal flow-wrap helper for keeping multi-widget groups
/// together on the current row while space remains, wrapping onto new rows as needed.
pub struct FlowWrap {
    origin: Pos2,
    avail_w: f32,
    gap_x: f32,
    gap_y: f32,
    row_min_h: f32,
    cursor_x: f32,
    cursor_y: f32,
    row_h: f32,
}

impl FlowWrap {
    pub fn new(ui: &Ui, gap_x: f32, gap_y: f32, row_min_h: f32) -> Self {
        let avail = ui.available_rect_before_wrap();
        Self {
            origin: avail.min,
            avail_w: avail.width().max(60.0),
            gap_x,
            gap_y,
            row_min_h,
            cursor_x: 0.0,
            cursor_y: 0.0,
            row_h: 0.0,
        }
    }

    pub fn item(
        &mut self,
        ui: &mut Ui,
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        fallback_w: f32,
        add_contents: impl FnOnce(&mut Ui),
    ) {
        let mem_id = ui.scope_id().with(&id_salt);
        let est_w = ui
            .ctx()
            .data(|d| d.get_temp::<f32>(mem_id))
            .unwrap_or(fallback_w);

        if self.cursor_x > 0.0 && self.cursor_x + self.gap_x + est_w > self.avail_w {
            self.cursor_x = 0.0;
            self.cursor_y += self.row_h.max(self.row_min_h) + self.gap_y;
            self.row_h = 0.0;
        }

        let x_rel = if self.cursor_x > 0.0 {
            self.cursor_x + self.gap_x
        } else {
            0.0
        };
        let x = self.origin.x + x_rel;
        let y = self.origin.y + self.cursor_y;

        let mut child_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(&id_salt)
                .max_rect(Rect::from_min_size(
                    Pos2::new(x, y),
                    Vec2::new((self.avail_w - x_rel).max(40.0), self.row_min_h),
                ))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child_ui.set_clip_rect(ui.clip_rect().intersect(Rect::from_min_max(
            self.origin,
            Pos2::new(self.origin.x + self.avail_w, ui.clip_rect().bottom()),
        )));
        add_contents(&mut child_ui);

        let used = child_ui.min_rect().size();
        let actual_w = used.x.ceil().max(1.0);
        let actual_h = used.y.max(self.row_min_h);
        if (actual_w - est_w).abs() > 2.0 {
            ui.ctx().data_mut(|d| d.insert_temp(mem_id, actual_w));
            ui.ctx().request_repaint();
        }
        self.cursor_x = (x - self.origin.x) + actual_w;
        self.row_h = self.row_h.max(actual_h);
    }

    pub fn finish(self, ui: &mut Ui) -> f32 {
        let total_h = if self.cursor_x > 0.0 || self.cursor_y > 0.0 {
            self.cursor_y + self.row_h.max(self.row_min_h)
        } else {
            0.0
        };
        ui.allocate_space(Vec2::new(self.avail_w, total_h));
        total_h
    }
}
