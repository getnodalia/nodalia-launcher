//! The shape the launcher's large dialogs (Settings, release notes) share, so they sit
//! beside the app page as one family: a card that nearly fills the window, a header with a wash of
//! the brand colour under a 2 px rule, a scrollable body, and
//! sections laid out in two columns once there is room.
//!
//! Invariants: every colour comes from [`Tokens`]; nothing here owns state; the card is never
//! larger than the window, and a window too narrow for two columns gets one.

use egui::{Frame, Ui};

use crate::theme::{self, Tokens};
use crate::widgets;

/// The modal's frame: no inner margin, so the header can run to the edges.
pub(crate) fn frame(t: &Tokens) -> Frame {
    Frame::new().fill(t.bg).corner_radius(theme::R_PANEL).shadow(crate::theme::shadow(t)).inner_margin(0)
}

/// The frame of a small prompt: a rounded NDL card.
pub(crate) fn small_frame(t: &Tokens) -> Frame {
    Frame::new().fill(t.bg).corner_radius(theme::R_PANEL).shadow(crate::theme::shadow(t)).inner_margin(theme::PAD as i8)
}

/// Keep the suite capsule clear of the last control in each row. Preserve the
/// current motion policy, including when it changes while the sheet is open.
pub(crate) fn scroll(ui: &mut Ui, area: egui::ScrollArea, active: bool, draw: impl FnOnce(&mut Ui)) {
    let mut style = nodalia_theme::for_egui::capsule_scroll_style();
    style.kinetic = ui.spacing().scroll.kinetic;
    let margin = egui::Margin { right: (style.bar_width + style.bar_outer_margin + ui.spacing().item_spacing.y) as i8, ..Default::default() };
    ui.spacing_mut().scroll = style;
    crate::nodui::page(ui, area.content_margin(margin), active, draw);
}

/// A titled box: a rounded surface with a small heading, for one group of settings.
pub(crate) fn panel(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    let t = Tokens::get(ui.ctx());
    Frame::new().fill(t.panel).corner_radius(theme::R_BOX).inner_margin(theme::BOX_MARGIN).show(ui, |ui| {
        ui.set_width(ui.available_width());
        widgets::caption(ui, title, t.faint);
        ui.add_space(8.0);
        body(ui);
    });
    ui.add_space(14.0);
}

/// [`panel`], but the body also receives the heading's id so its control can be named by that
/// visible heading (egui 0.37's `Response::labelled_by`), without adding a second identical label.
pub(crate) fn panel_with_heading(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui, egui::Id)) {
    let t = Tokens::get(ui.ctx());
    Frame::new().fill(t.panel).corner_radius(theme::R_BOX).inner_margin(theme::BOX_MARGIN).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let heading = widgets::caption(ui, title, t.faint);
        ui.add_space(8.0);
        body(ui, heading.id);
    });
    ui.add_space(14.0);
}
