//! The shape the launcher's large dialogs (Settings, release notes) share, so they sit
//! beside the app page as one family: a card that nearly fills the window, a header with a wash of
//! the brand colour under a 2 px rule, a body that scrolls (the bar in the brand colour), and
//! sections laid out in two columns once there is room.
//!
//! Invariants: every colour comes from [`Tokens`]; nothing here owns state; the card is never
//! larger than the window, and a window too narrow for two columns gets one.

use egui::{Color32, Frame, Ui};

use crate::theme::{self, Tokens, tint};
use crate::widgets;

/// The modal's frame: no inner margin, so the header can run to the edges.
pub(crate) fn frame(t: &Tokens) -> Frame {
    Frame::new().fill(t.bg).corner_radius(theme::R_PANEL).shadow(crate::theme::shadow(t)).inner_margin(0)
}

/// The frame of a small prompt: a rounded NDL card.
pub(crate) fn small_frame(t: &Tokens) -> Frame {
    Frame::new().fill(t.bg).corner_radius(theme::R_PANEL).shadow(crate::theme::shadow(t)).inner_margin(theme::PAD as i8)
}

/// A solid scroll bar in `bar` (the brand colour, or an app's on its page) on a tint of it, so it
/// stands out from the page; egui's floating one is invisible until the pointer is over it.
/// Returns the visuals to put back inside the scroll area's contents (the bar's colours are for the
/// bar alone).
pub(crate) fn accent_scroll(ui: &mut Ui, t: &Tokens, bar: Color32) -> egui::Visuals {
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    ui.spacing_mut().scroll.bar_width = 10.0;
    let page = ui.visuals().clone();
    let v = ui.visuals_mut();
    v.extreme_bg_color = t.bg.blend(tint(bar, if t.dark { 0.14 } else { 0.10 }));
    v.widgets.inactive.bg_fill = bar.gamma_multiply(0.8);
    v.widgets.hovered.bg_fill = bar;
    v.widgets.active.bg_fill = bar;
    page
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
