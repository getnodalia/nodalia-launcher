//! Controls for the toolbar row: the grid/table switch drawn as two icons, and the refresh button.
//!
//! Invariants: every colour comes from [`Tokens`]; the icons are drawn with the painter, so no
//! font or image has to carry them; nothing here owns state, the caller passes the value in.

use egui::{CornerRadius, Rect, Sense, Ui, vec2};

use crate::settings::ViewMode;
use crate::theme::{self, Tokens};

/// Grid and table as two icons on one pill-shaped track; the chosen one is a pill in the accent's
/// wash. In a right-to-left parent they still read grid, then table.
pub fn view_toggle(ui: &mut Ui, view: &mut ViewMode, tips: [&str; 2]) {
    let t = Tokens::get(ui.ctx());
    // One block painted left to right: grid, then table, in any layout direction.
    let modes = [(ViewMode::Grid, tips[0]), (ViewMode::Table, tips[1])];
    let track_w = 2.0 * theme::CONTROL_H + 6.0;
    let (track, _) = ui.allocate_exact_size(vec2(track_w, theme::CONTROL_H), Sense::hover());
    ui.painter().rect_filled(track, theme::R_PILL, t.control);
    for (i, (mode, tip)) in modes.into_iter().enumerate() {
        let on = *view == mode;
        let cell = Rect::from_min_size(track.min + vec2(3.0 + i as f32 * theme::CONTROL_H, 3.0), vec2(theme::CONTROL_H, theme::CONTROL_H - 6.0));
        let resp = ui.interact(cell, ui.scope_id().with(("view", i)), Sense::click());
        let (fill, ink) = match (on, resp.hovered()) {
            (true, _) => (t.accent_wash, t.accent_ink),
            (false, true) => (t.control_hover, t.ink_strong),
            (false, false) => (egui::Color32::TRANSPARENT, t.muted),
        };
        let p = ui.painter();
        p.rect_filled(cell, theme::R_PILL, fill);
        let c = cell.center();
        match mode {
            ViewMode::Grid => {
                for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    p.rect_filled(Rect::from_center_size(c + vec2(dx * 3.5, dy * 3.5), vec2(5.5, 5.5)), CornerRadius::same(2), ink);
                }
            }
            ViewMode::Table => {
                for dy in [-4.5, 0.0, 4.5] {
                    p.rect_filled(Rect::from_center_size(c + vec2(0.0, dy), vec2(14.0, 2.0)), CornerRadius::same(1), ink);
                }
            }
        }
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, tip));
        if resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *view = mode;
        }
    }
}

/// The refresh control: a round button on the same quiet fill as the grid/table switch. While
/// `busy` it shows a spinner and ignores clicks.
pub fn refresh_button(ui: &mut Ui, tip: &str, busy: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(theme::CONTROL_H, theme::CONTROL_H), if busy { Sense::hover() } else { Sense::click() });
    let hovered = resp.hovered() && !busy;
    let p = ui.painter();
    p.rect_filled(rect, theme::R_PILL, if hovered { t.control_hover } else { t.control });
    if busy {
        egui::Spinner::new().size(16.0).color(t.muted).paint_at(ui, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)));
    } else {
        crate::widgets::paint_glyph(p, rect, crate::widgets::Glyph::Refresh, if hovered { t.ink_strong } else { t.muted });
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !busy, tip));
    let resp = resp.on_hover_text(tip);
    if busy { resp } else { resp.on_hover_cursor(egui::CursorIcon::PointingHand) }
}
