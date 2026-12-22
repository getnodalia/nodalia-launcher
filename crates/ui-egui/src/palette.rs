// SPDX-License-Identifier: MIT OR Apache-2.0
//! The command palette (Ctrl/Cmd+K): one field that finds an app (by name, by what it is for or
//! by the product people know the job by) or a place and an action of the launcher, and does it
//! from the keyboard. It reuses the app search and the sidebar's destinations; it invents nothing.

use egui::{Key, Modifiers, RichText, vec2};

use crate::app::{Dialog, LauncherUi, UiAction, fold};
use crate::settings::Filter;
use crate::sidebar::Dest;
use crate::theme::{self, Tokens};

/// How many results the palette lists.
const MAX_RESULTS: usize = 8;

/// What a result does when chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Go(Dest),
    App(&'static str),
    Settings,
    CheckNow,
    Shortcuts,
    About,
}

impl LauncherUi {
    /// The result list for `query`: the launcher's own places and actions first, then apps.
    pub(crate) fn palette_items(&self, query: &str) -> Vec<(Item, String)> {
        let needle = fold(query.trim());
        let mut out: Vec<(Item, String)> = Vec::new();
        let mut commands = vec![
            (Item::Go(Dest::Discover), Self::dest_label(Dest::Discover).to_string()),
            (Item::Go(Dest::List(Filter::All)), Self::dest_label(Dest::List(Filter::All)).to_string()),
            (Item::Go(Dest::List(Filter::Installed)), Self::dest_label(Dest::List(Filter::Installed)).to_string()),
            (Item::Go(Dest::List(Filter::Updates)), Self::dest_label(Dest::List(Filter::Updates)).to_string()),
            (Item::Go(Dest::News), Self::dest_label(Dest::News).to_string()),
            (Item::Go(Dest::List(Filter::NotInstalled)), Self::dest_label(Dest::List(Filter::NotInstalled)).to_string()),
            (Item::Settings, tl!("Settings").to_string()),
        ];
        #[cfg(not(target_arch = "wasm32"))]
        commands.push((Item::Go(Dest::Accounts), Self::dest_label(Dest::Accounts).to_string()));
        if self.caps.manage_apps {
            commands.push((Item::CheckNow, tl!("Check for updates").to_string()));
        }
        commands.push((Item::Shortcuts, tl!("Keyboard shortcuts").to_string()));
        commands.push((Item::About, tl!("About Nodalia Launcher").to_string()));
        let apps = self.entries.iter().filter(|e| self.platform.is_none_or(|p| e.app.runs_on(p.os)) && e.offered_here(self.platform)).filter(|e| {
            needle.is_empty()
                || fold(e.app.name).contains(&needle)
                || fold(e.app.tagline).contains(&needle)
                || nodalia_launcher_core::catalog::matches_search_words(e.app.id, &needle)
        });
        if needle.is_empty() {
            // Nothing typed: the places first, so the palette is also a map.
            out.extend(commands.into_iter().take(4));
            out.extend(apps.map(|e| (Item::App(e.app.id), e.app.name.to_string())));
        } else {
            // A name beats everything else a search matched; then the commands, then the rest.
            let (named, other): (Vec<_>, Vec<_>) = apps.partition(|e| fold(e.app.name).starts_with(&needle));
            out.extend(named.into_iter().map(|e| (Item::App(e.app.id), e.app.name.to_string())));
            out.extend(commands.into_iter().filter(|(_, label)| fold(label).contains(&needle)));
            out.extend(other.into_iter().map(|e| (Item::App(e.app.id), e.app.name.to_string())));
        }
        out.truncate(MAX_RESULTS);
        out
    }

    /// Does what a chosen result says.
    fn run_palette_item(&mut self, item: Item) {
        match item {
            Item::Go(dest) => self.go(dest),
            Item::App(id) => self.detail = Some(id.to_string()),
            Item::Settings => self.dialog = Some(Dialog::Settings),
            Item::CheckNow => self.act(UiAction::CheckNow),
            Item::Shortcuts => self.dialog = Some(Dialog::Shortcuts),
            Item::About => self.dialog = Some(Dialog::About),
        }
    }

    /// The palette window. Returns whether to close it. `query` and `selected` live in the dialog.
    pub(crate) fn palette_dialog(&mut self, ui: &mut egui::Ui, query: &mut String, selected: &mut usize) -> bool {
        let t = Tokens::get(ui.ctx());
        ui.set_width(460.0f32.min(ui.ctx().content_rect().width() - 80.0));
        let items = self.palette_items(query);
        let last = items.len().saturating_sub(1);
        let (down, up, enter) = ui.ctx().input_mut(|i| {
            (i.consume_key(Modifiers::NONE, Key::ArrowDown), i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::Enter))
        });
        if down {
            *selected = (*selected + 1).min(last);
        }
        if up {
            *selected = selected.saturating_sub(1);
        }
        *selected = (*selected).min(last);
        let field = ui
            .add(
                egui::TextEdit::singleline(query)
                    .hint_text(tl!("Search apps and commands"))
                    .desired_width(f32::INFINITY)
                    .min_size(vec2(0.0, theme::CONTROL_H))
                    .align(egui::Align2::LEFT_CENTER)
                    .margin(vec2(10.0, 0.0)),
            )
            .accessible_name(tl!("Search apps and commands"));
        field.request_focus();
        if field.changed() {
            *selected = 0;
        }
        ui.add_space(8.0);
        let mut chosen = enter.then(|| items.get(*selected).map(|(item, _)| *item)).flatten();
        if items.is_empty() {
            ui.label(RichText::new(tl!("No matches")).color(t.muted));
        }
        for (n, (item, label)) in items.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), egui::Sense::click());
            if resp.hovered() {
                *selected = n;
            }
            if n == *selected {
                ui.painter().rect_filled(rect, theme::R_CONTROL, t.sunken);
            }
            let hint = match item {
                Item::App(id) => self.entry(id).map(|e| e.app.tagline).unwrap_or(""),
                _ => "",
            };
            let ink = if n == *selected { t.ink_strong } else { t.muted };
            let name = ui.fonts_mut(|f| f.layout_no_wrap(label.clone(), egui::FontId::new(14.0, theme::medium()), ink));
            ui.painter().galley(egui::pos2(rect.left() + 12.0, rect.center().y - name.size().y / 2.0), name.clone(), ink);
            if !hint.is_empty() {
                let room = (rect.right() - 12.0 - (rect.left() + 24.0 + name.size().x)).max(0.0);
                let mut job = egui::text::LayoutJob::simple_singleline(hint.to_string(), egui::FontId::new(12.0, theme::medium()), t.faint);
                job.wrap = egui::text::TextWrapping { max_width: room, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                let hint = ui.fonts_mut(|f| f.layout_job(job));
                ui.painter().galley(egui::pos2(rect.left() + 24.0 + name.size().x, rect.center().y - hint.size().y / 2.0), hint, t.faint);
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                chosen = Some(*item);
            }
        }
        match chosen {
            Some(item) => {
                self.run_palette_item(item);
                // Settings, shortcuts and About replace the palette; anything else just closes it.
                !matches!(item, Item::Settings | Item::Shortcuts | Item::About)
            }
            None => false,
        }
    }
}
