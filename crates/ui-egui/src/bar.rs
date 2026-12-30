//! Controls for the toolbar row: the grid/table switch drawn as two icons, and the refresh button.
//!
//! Invariants: every colour comes from [`Tokens`]; the icons are drawn with the painter, so no
//! font or image has to carry them; nothing here owns state, the caller passes the value in.

use egui::{Rect, Sense, Ui, vec2};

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
        crate::widgets::focus_ring(ui, &resp, theme::R_PILL, &t);
        let icon = match mode {
            ViewMode::Grid => "grid-view",
            ViewMode::Table => "list-view",
        };
        crate::icons::fixed_symbol(p, cell.center(), 19.0, icon, ink, t.accent);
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
    crate::widgets::focus_ring(ui, &resp, theme::R_PILL, &t);
    let resp = resp.on_hover_text(tip);
    if busy { resp } else { resp.on_hover_cursor(egui::CursorIcon::PointingHand) }
}

/// Keep the text inset fixed while typing. The clear target occupies the trailing
/// margin, so it never covers a character or makes the caret jump.
pub(crate) fn search_field(ui: &mut Ui, query: &mut String, width: f32, t: &Tokens) {
    let trailing = if query.is_empty() { 12 } else { 32 };
    let field = ui.add(
        egui::TextEdit::singleline(query)
            .hint_text(tl!("Search apps"))
            .desired_width(width)
            .min_size(vec2(0.0, theme::CONTROL_H))
            .align(egui::Align2::LEFT_CENTER)
            .margin(egui::Margin { left: 34, right: trailing, top: 0, bottom: 0 }),
    );
    let rect = field.rect;
    let ink = if field.has_focus() { t.accent_ink } else { t.muted };
    crate::icons::fixed_symbol(ui.painter(), rect.left_center() + vec2(17.0, 0.0), 17.0, "search", ink, t.accent);
    if !query.is_empty() {
        let centre = rect.right_center() - vec2(17.0, 0.0);
        let hit = Rect::from_center_size(centre, vec2(28.0, 28.0));
        let clear = ui.interact(hit, field.id.with("clear"), Sense::click());
        if clear.hovered() {
            ui.painter().circle_filled(centre, 11.0, t.panel);
        }
        let label = tl!("Clear search");
        crate::icons::fixed_symbol(ui.painter(), centre, 15.0, "close", t.ink, t.accent);
        crate::widgets::focus_ring(ui, &clear, theme::R_PILL, t);
        clear.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if clear.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label).clicked() {
            query.clear();
            field.request_focus();
        }
    }
    field.accessible_name(tl!("Search apps"));
}
