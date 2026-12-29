// SPDX-License-Identifier: MIT OR Apache-2.0
//! Retained NodUI controls. Keep the tree, focus and press state for each app, even
//! when the grid is reordered. The host supplies the Arco faces and the window.
//! Only the launcher action queue may send a command to the backend.

use std::{cell::Cell, collections::HashMap, rc::Rc};

use crate::views::Place;
use egui::{Color32, Response, Ui, Vec2, vec2};
use nodui_core::{
    geometry::Point,
    reactive::Signal,
    scene::Color,
    view::{self, FrameStyle},
};
use nodui_host::Host;

use crate::{
    theme::{self, Tokens},
    widgets,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Action {
    Open(Place),
    Install(Place),
    Download(Place),
    QuickLaunch,
    Search,
}

#[derive(Default)]
pub(crate) struct Controls {
    // A card and its open details can coexist. Give each its own focus and press state.
    // The set is bounded by the static catalog and the finite set of actions and places.
    buttons: HashMap<(&'static str, Action), Button>,
}

struct Button {
    host: Host,
    label: Signal<String>,
    colors: Signal<(Color32, Color32)>,
    triggered: Rc<Cell<bool>>,
}

fn color(ink: Color32) -> Color {
    let [r, g, b, a] = ink.to_srgba_unmultiplied();
    Color::rgba(r, g, b, a)
}

impl Button {
    fn new(label: &str, colors: (Color32, Color32)) -> Self {
        let triggered = Rc::new(Cell::new(false));
        let press = Rc::clone(&triggered);
        let label = Signal::new(label.to_owned());
        let colors = Signal::new(colors);
        let fill = colors.clone();
        let tree = view::button(
            label.clone(),
            move || press.set(true),
            move |state| {
                view::frame(
                    Point::ZERO,
                    move || {
                        let (normal, active) = fill.get();
                        let hot = state.hovered.get() || state.pressed.get() || state.focused.get();
                        FrameStyle { fill: color(if hot { active } else { normal }), radius: theme::CONTROL_H / 2.0, ..Default::default() }
                    },
                    view::empty(),
                )
            },
        );
        Self { host: Host::new(tree), label, colors, triggered }
    }
}

impl Controls {
    /// NodUI handles layout, hover, keyboard, touch and accessibility. Paint the
    /// label separately to use the same Arco semibold and truncation as split actions.
    pub(crate) fn show(&mut self, ui: &mut Ui, id: &'static str, action: Action, label: &str, size: Vec2) -> (Response, bool) {
        let t = Tokens::get(ui.ctx());
        let colors = match action {
            Action::Open(_) => (t.control, t.control_hover),
            Action::Install(_) | Action::Download(_) => (t.accent, t.accent.gamma_multiply(0.85)),
            Action::QuickLaunch => (t.accent_wash, t.accent),
            Action::Search => (t.panel, t.control_hover),
        };
        let button = self.buttons.entry((id, action)).or_insert_with(|| Button::new(label, colors));
        if button.label.with(|old| old != label) {
            button.label.replace(label.to_owned());
        }
        button.colors.set(colors);
        let resp = button.host.show(ui, size).on_hover_cursor(egui::CursorIcon::PointingHand);
        // A retained button is an accessibility child of the host. NodUI handles
        // focus and clicks on that child, but only the outer scroll area can move it.
        if ui.input(|input| {
            input.events.iter().any(|e| matches!(e, egui::Event::AccessKitActionRequest(r) if r.action == egui::accesskit::Action::ScrollIntoView))
        }) {
            for node in button.host.core().semantics() {
                let child = resp.id.with(node.id.to_u64());
                if ui.input(|i| i.has_accesskit_action_request(child, egui::accesskit::Action::ScrollIntoView)) {
                    resp.scroll_to_me_animation(Some(egui::Align::Center), egui::style::ScrollAnimation::none());
                    break;
                }
            }
        }
        let active = button.triggered.replace(false) && ui.is_enabled() && !ui.is_sizing_pass();
        widgets::focus_ring(ui, &resp, theme::R_PILL, &t);
        (resp, active)
    }

    pub(crate) fn primary(&mut self, ui: &mut Ui, id: &'static str, action: Action, label: &str, width: f32) -> (Response, bool) {
        let t = Tokens::get(ui.ctx());
        let ink = if matches!(action, Action::Open(_)) { t.ink } else { t.on_accent };
        let galley = widgets::text_galley(ui, label, theme::BUTTON_SIZE, theme::semibold(), 0.0, ink);
        let size = vec2(width.max(galley.size().x + 36.0), theme::CONTROL_H);
        let (resp, active) = self.show(ui, id, action, label, size);
        ui.painter().galley(resp.rect.center() - galley.size() / 2.0, galley, ink);
        (resp, active)
    }
}

/// The host is an unnamed group around the actual accessible button. Keep
/// tooltip text as a description without giving the group a second button name.
pub(crate) fn hint(response: Response, text: &str) -> Response {
    if response.ctx.has_accesskit_node(response.id) {
        response.ctx.accesskit_node_builder(response.id, |node| node.set_description(text));
    }
    response.on_hover_ui(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.label(text);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_idle_control_reuses_its_tree_and_only_activates_when_enabled() {
        let ctx = egui::Context::default();
        let mut controls = Controls::default();
        let draw = |controls: &mut Controls, enabled, events| {
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(320.0, 100.0))), events, ..Default::default() };
            let mut fired = false;
            let mut center = egui::Pos2::ZERO;
            let mut out = ctx.run_ui(input, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    let (resp, active) = controls.primary(ui, "letra", Action::Open(Place::Card), "Open", 180.0);
                    center = resp.rect.center();
                    fired |= active;
                });
            });
            out.textures_delta.clear();
            (center, fired)
        };
        draw(&mut controls, true, vec![]);
        let (pos, fired) = draw(&mut controls, true, vec![]);
        assert!(!fired);
        let work = controls.buttons[&("letra", Action::Open(Place::Card))].host.work();
        assert_eq!((work.measured, work.painted), (0, 0));
        let press = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for enabled in [true, false] {
            draw(&mut controls, enabled, vec![egui::Event::PointerMoved(pos)]);
            assert!(!draw(&mut controls, enabled, vec![press(true)]).1);
            assert_eq!(draw(&mut controls, enabled, vec![press(false)]).1, enabled);
            assert!(!draw(&mut controls, enabled, vec![]).1);
        }
        assert_eq!(controls.buttons.len(), 1);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let _ = controls.primary(ui, "letra", Action::Open(Place::Details), "Open", 180.0);
        });
        out.textures_delta.clear();
        assert_eq!(controls.buttons.len(), 2);
    }
}
