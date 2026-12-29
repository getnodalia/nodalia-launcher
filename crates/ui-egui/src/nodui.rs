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

/// Keep the horizontal handle below the chips, clear of their click targets.
pub(crate) fn strip(ui: &mut Ui, id: &'static str, draw: impl FnOnce(&mut Ui)) {
    let style = ui.spacing().scroll;
    let margin = egui::Margin { bottom: (style.bar_width + style.bar_outer_margin) as i8, ..Default::default() };
    egui::ScrollArea::horizontal().id_salt(id).content_margin(margin).show(ui, draw);
}

/// Page the frontmost surface only. Let NodUI handle the wheel, touch, momentum and
/// bar drag. Keyboard requests use the same animation policy as a section jump.
pub(crate) fn page(ui: &mut Ui, area: egui::ScrollArea, active: bool, draw: impl FnOnce(&mut Ui)) {
    use egui::{Key, Modifiers};
    area.animated(ui.style().animation_time > 0.0).auto_shrink(false).show_viewport(ui, |ui, viewport| {
        draw(ui);
        let keys = [Key::PageDown, Key::PageUp, Key::Home, Key::End];
        if !active || !ui.input(|i| keys.iter().any(|key| i.key_pressed(*key))) || ui.ctx().text_edit_focused() || ui.ctx().any_popup_open() {
            return;
        }
        let step = viewport.height() * 0.9;
        let delta = ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::PageDown) {
                -step
            } else if i.consume_key(Modifiers::NONE, Key::PageUp) {
                step
            } else if i.consume_key(Modifiers::NONE, Key::Home) {
                viewport.top()
            } else if i.consume_key(Modifiers::NONE, Key::End) {
                viewport.bottom() - ui.min_size().y.max(viewport.bottom())
            } else {
                0.0
            }
        });
        if delta != 0.0 {
            ui.scroll_with_delta(vec2(0.0, delta));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_front_page_moves_and_its_capsule_can_be_dragged() {
        use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect};
        let ctx = egui::Context::default();
        crate::motion::apply(&ctx, true);
        let frame = |active, events| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320.0, 200.0))), events, ..Default::default() };
            let mut offset = 0.0;
            let mut handle = Pos2::ZERO;
            ctx.run_ui(input, |ui| {
                let rect = ui.available_rect_before_wrap();
                let style = nodalia_theme::for_egui::capsule_scroll_style();
                handle = rect.right_top() + vec2(-style.bar_outer_margin - style.bar_width / 2.0, 14.0);
                crate::sheet::scroll(ui, egui::ScrollArea::vertical(), active, |ui| {
                    offset = rect.top() - ui.cursor().top();
                    assert!(!ui.spacing().scroll.kinetic.rubber_band);
                    assert!(ui.max_rect().right() < handle.x);
                    ui.set_min_height(1000.0);
                });
            })
            .drop_without_applying_deltas();
            (offset, handle)
        };
        let key = |key| vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }];
        let idle = || frame(true, vec![]);
        idle();
        frame(false, key(Key::PageDown));
        assert_eq!(idle().0, 0.0);
        frame(true, key(Key::PageDown));
        let page = idle().0;
        assert!(page > 100.0 && page < 200.0);
        frame(true, key(Key::End));
        assert!(idle().0 >= 800.0);
        frame(true, key(Key::Home));
        let (top, start) = idle();
        assert_eq!(top, 0.0);
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let end = start + vec2(0.0, 90.0);
        frame(true, vec![Event::PointerMoved(start), button(start, true)]);
        frame(true, vec![Event::PointerMoved(end)]);
        frame(true, vec![button(end, false)]);
        let dragged = idle().0;
        assert!(dragged > page);
        frame(true, key(Key::PageUp));
        assert_eq!(idle().0, dragged - page);
    }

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
