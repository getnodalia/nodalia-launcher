// SPDX-License-Identifier: MIT OR Apache-2.0
//! Discover: the page the launcher opens on. It answers three questions in order: what do I pick
//! up where I left it (the installed apps), what is new (the latest releases), and where do I start
//! (the suites). The newest release leads on a wide card; the rest are tiles on the same rounded
//! surface as the grid's cards.
//!
//! Invariants: nothing here is invented: every row is an app of the catalog with the version and
//! date its release really has. Only installed apps with no active job get a quick launch button.

use egui::{FontFamily, FontId, Rect, RichText, Sense, Ui, vec2};
use nodalia_launcher_core::Suite;

use crate::app::LauncherUi;
use crate::nodui::{Action, Controls};
use crate::settings::Filter;
use crate::theme::{self, Tokens};
use crate::widgets;

const ICON: f32 = 36.0;
/// The wide card of the newest release.
const LEAD_H: f32 = 236.0;
/// Tiles: an installed app, a release with what changed, a suite.
const APP_TILE_H: f32 = 72.0;
const NEWS_TILE_H: f32 = 88.0;
const SUITE_TILE_H: f32 = 104.0;
const TILE_ICON: f32 = 44.0;
const TILE_GAP: f32 = 12.0;
/// A release row: the name and version above, the first change below.
const NEWS_ROW_H: f32 = 64.0;
/// How many apps the "New releases" section lists.
const NEWEST: usize = 5;
impl LauncherUi {
    /// The apps whose newest release is the most recent, newest first.
    pub(crate) fn newest_releases(&self, limit: usize) -> Vec<&'static str> {
        self.overview().newest.iter().copied().take(limit).collect()
    }

    /// Draws the Discover page: the newest release on a wide card with its picture, then the
    /// installed apps, the latest releases and the suites as tiles.
    pub(crate) fn discover(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tl!("Discover")).font(FontId::new(30.0, theme::display())).color(t.ink_strong));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.available_width() >= 160.0 && palette_button(&mut self.controls, ui, &t) {
                    self.dialog = Some(crate::app::Dialog::Palette { query: String::new(), selected: 0 });
                }
            });
        });
        ui.add_space(12.0);
        let updates = self.count(Filter::Updates);
        if updates > 0 {
            self.updates_strip(ui, &t, updates);
            ui.add_space(16.0);
        }
        let newest = self.newest_releases(NEWEST + 1);
        if let Some(lead) = newest.first().copied() {
            self.lead_card(ui, &t, lead);
            ui.add_space(28.0);
        }
        let overview = self.overview();
        let installed = &overview.installed;
        self.section(ui, &t, tl!("Continue"));
        if installed.is_empty() {
            ui.label(RichText::new(tl!("Nothing installed yet")).size(14.0).color(t.muted));
        }
        tiles(ui, installed.len(), 210.0, APP_TILE_H, |ui, i, rect| {
            let id = installed[i];
            let detail = self.entry(id).and_then(|e| e.installed.as_ref()).and_then(|i| i.version.as_ref()).map(|v| v.to_string());
            self.app_tile(ui, &t, ("continue", id), rect, detail.unwrap_or_default(), String::new());
        });
        ui.add_space(28.0);
        self.section(ui, &t, tl!("New releases"));
        let rest = newest.get(1..).unwrap_or_default();
        tiles(ui, rest.len(), 330.0, NEWS_TILE_H, |ui, i, rect| {
            let id = rest[i];
            let detail = self.entry(id).and_then(|e| e.release()).map(release_line).unwrap_or_default();
            let mut what = self.release_excerpt(id);
            if what.is_empty()
                && let Some(entry) = self.entry(id)
            {
                what = crate::i18n::tr_ctx(crate::i18n::current(), id, entry.app.tagline).to_owned();
            }
            self.app_tile(ui, &t, ("news", id), rect, detail, what);
        });
        ui.add_space(28.0);
        self.section(ui, &t, tl!("By discipline"));
        let suites: Vec<Suite> = Suite::ALL.into_iter().filter(|s| self.count_suite(*s) > 0).collect();
        tiles(ui, suites.len(), 250.0, SUITE_TILE_H, |ui, i, rect| self.suite_tile(ui, &t, suites[i], rect));
        ui.add_space(24.0);
    }

    /// Reuse the localised summary between Discover and News. The next release event
    /// evicts it even if the publisher only changed the notes and kept the same tag.
    pub(crate) fn release_excerpt(&mut self, id: &'static str) -> String {
        let lang = crate::i18n::current();
        if let Some((cached, text)) = self.excerpts.get(id)
            && *cached == lang
        {
            return text.clone();
        }
        let Some(release) = self.entry(id).and_then(|e| e.release()) else { return String::new() };
        let text = excerpt(&crate::notes::normalise(&release.notes, lang.code()));
        self.excerpts.insert(id, (lang, text.clone()));
        text
    }

    /// The newest release, wide: the app's icon and name, the version and the first change, the
    /// app's own buttons, and its main picture where the window has the room. The card wears a flat
    /// wash of the app's colour.
    fn lead_card(&mut self, ui: &mut Ui, t: &Tokens, id: &'static str) {
        let Some(entry) = self.snapshot(id) else { return };
        let app = entry.app;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), LEAD_H), Sense::click());
        let colour = theme::rgb(app.color);
        let lift = ui.ctx().animate_bool_with_time(ui.scope_id().with("lead-hover"), resp.hovered(), if self.reduce_motion { 0.0 } else { 0.2 });
        ui.painter().rect_filled(rect, theme::R_PANEL, t.panel.lerp_to_gamma(colour, if t.dark { 0.14 } else { 0.10 } + 0.04 * lift));
        widgets::focus_ring(ui, &resp, theme::R_PANEL, t);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::fmt(tl!("{name} details"), &[("name", app.name)])));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.detail = Some(id.to_string());
        }
        // The picture, from the app's page: asked for once per appearance, never again on a failure
        // until the page is opened anew.
        let dark = t.dark;
        let shot = nodalia_launcher_core::details::AppDetails::by_id(id).and_then(|d| d.shots.first().map(|s| s.stem(dark)));
        let pad = 28.0;
        let mut text_right = rect.right() - pad;
        let mut show_inline_icon = true;
        if let Some(stem) = shot.filter(|_| rect.width() >= 760.0) {
            let asked = egui::Id::unique(("lead-picture", id, dark));
            if !ui.ctx().data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(asked), true)) {
                self.request_pictures(id, dark);
            }
            let h = rect.height() - 40.0;
            let pic = Rect::from_min_size(egui::pos2(rect.right() - 20.0 - h / 0.625, rect.top() + 20.0), vec2(h / 0.625, h));
            match self.picture_source(id, &stem) {
                Some(src) => {
                    egui::Image::new(src).corner_radius(theme::R_BOX).alt_text(app.name).paint_at(ui, pic);
                }
                None => {
                    if let Some(icon) = crate::icons::app_image(ui.ctx(), id, true) {
                        // One large product icon stands in for an unavailable preview.
                        icon.paint_at(ui, Rect::from_center_size(pic.center(), vec2(156.0, 156.0)));
                        show_inline_icon = false;
                    }
                }
            }
            text_right = pic.left() - 24.0;
        }
        let inner = Rect::from_min_max(rect.min + vec2(pad, 24.0), egui::pos2(text_right, rect.bottom() - 24.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(inner.expand(4.0).intersect(ui.clip_rect()));
        let ui = &mut child;
        ui.spacing_mut().item_spacing.y = 4.0;
        widgets::caption(ui, tl!("Newest release"), t.app_ink(app));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if show_inline_icon && let Some(icon) = crate::icons::app_image(ui.ctx(), id, true) {
                ui.add(icon.fit_to_exact_size(vec2(56.0, 56.0)));
                ui.add_space(6.0);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add(egui::Label::new(widgets::heading(app.name, 30.0, t.ink_strong)).selectable(false).truncate());
                let line = entry.release().map(release_line).unwrap_or_default();
                ui.add(egui::Label::new(RichText::new(line).size(13.5).family(theme::medium()).color(t.muted)).selectable(false).truncate());
            });
        });
        ui.add_space(8.0);
        let mut what = self.release_excerpt(id);
        if what.is_empty() {
            what = crate::i18n::tr_ctx(crate::i18n::current(), app.id, app.tagline).to_string();
        }
        crate::card_parts::blurb(ui, &what, t.ink, 2);
        let status = entry.status(self.platform, self.caps.manage_apps);
        let width = inner.width().min(380.0);
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.horizontal(|ui| self.actions_in(ui, &entry, &status, width, crate::views::Place::Card));
        });
    }

    /// One app on a tile: its icon, its name, `detail` (a version, a date) and, on a taller tile,
    /// `what` changed. A click opens its page.
    fn app_tile(&mut self, ui: &mut Ui, t: &Tokens, (section, id): (&'static str, &'static str), rect: Rect, detail: String, what: String) {
        let Some(entry) = self.entry(id) else { return };
        let app = entry.app;
        let quick = section == "continue" && self.caps.manage_apps && entry.installed.is_some() && entry.job.is_none() && rect.width() >= 176.0;
        let mut details = rect;
        if quick {
            details.set_right(rect.right() - 50.0);
        }
        let resp = ui.interact(details, ui.scope_id().with(("tile", section, id)), Sense::click());
        tile_chrome(ui, t, rect, &resp, Some(theme::rgb(app.color)));
        let icon = Rect::from_min_size(rect.min + vec2(14.0, (rect.height() - TILE_ICON) / 2.0), vec2(TILE_ICON, TILE_ICON));
        if let Some(image) = crate::icons::app_image(ui.ctx(), id, true) {
            image.paint_at(ui, icon);
        }
        let left = icon.right() + 12.0;
        let room = (details.right() - 10.0 - left).max(0.0);
        let rows: Vec<(String, FontId, egui::Color32)> = [
            Some((app.name.to_string(), FontId::new(15.0, theme::semibold()), t.ink_strong)),
            (!what.is_empty()).then(|| (what, FontId::new(13.0, FontFamily::Proportional), t.ink)),
            (!detail.is_empty()).then(|| (detail, FontId::new(12.5, theme::medium()), t.muted)),
        ]
        .into_iter()
        .flatten()
        .collect();
        let galleys: Vec<_> = rows.into_iter().map(|(text, font, ink)| (one_line(ui, text, font, ink, room), ink)).collect();
        let gap = 3.0;
        let total: f32 = galleys.iter().map(|(g, _)| g.size().y).sum::<f32>() + gap * (galleys.len().saturating_sub(1)) as f32;
        let mut y = rect.center().y - total / 2.0;
        for (galley, ink) in galleys {
            let h = galley.size().y;
            ui.painter().galley(egui::pos2(left, y), galley, ink);
            y += h + gap;
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, app.name));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.detail = Some(id.to_string());
        }
        if quick && quick_launch(&mut self.controls, ui, t, rect, app) {
            self.launch_app(id);
        }
    }

    /// One suite on a tile: its name, how many apps it holds and their icons; a click shows them.
    fn suite_tile(&mut self, ui: &mut Ui, t: &Tokens, suite: Suite, rect: Rect) {
        let resp = ui.interact(rect, ui.scope_id().with(("suite-tile", suite.label())), Sense::click());
        tile_chrome(ui, t, rect, &resp, None);
        let label = Self::dest_label(crate::sidebar::Dest::Suite(suite));
        let count = ui.painter().layout_no_wrap(self.count_suite(suite).to_string(), FontId::new(13.0, theme::medium()), t.faint);
        let count_w = count.size().x;
        ui.painter().galley(egui::pos2(rect.right() - 16.0 - count_w, rect.top() + 17.0), count, t.faint);
        let name = one_line(ui, label.to_string(), FontId::new(17.0, theme::display()), t.ink_strong, (rect.width() - 44.0 - count_w).max(0.0));
        ui.painter().galley(rect.min + vec2(16.0, 14.0), name, t.ink_strong);
        let overview = self.overview();
        let Some(ids) = overview.suites.get(&suite) else { return };
        let mut x = rect.left() + 16.0;
        for &id in ids {
            let slot = Rect::from_min_size(egui::pos2(x, rect.bottom() - 16.0 - 30.0), vec2(30.0, 30.0));
            if slot.right() > rect.right() - 16.0 {
                break;
            }
            if let Some(image) = crate::icons::app_image(ui.ctx(), id, true) {
                image.paint_at(ui, slot);
            }
            x += 36.0;
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.go(crate::sidebar::Dest::Suite(suite));
        }
    }

    /// The What's new page: the latest release of every app, newest first, each with the first
    /// line of what changed in the reader's language.
    pub(crate) fn news_page(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        ui.add_space(4.0);
        ui.label(RichText::new(Self::dest_label(crate::sidebar::Dest::News)).font(FontId::new(30.0, theme::display())).color(t.ink_strong));
        ui.add_space(12.0);
        let ids = self.newest_releases(usize::MAX);
        if ids.is_empty() {
            ui.label(RichText::new(tl!("No release published yet")).color(t.muted));
            return;
        }
        let keep = widgets::keep_offscreen(ui);
        self.rows_panel(ui, &t, |this, ui| {
            for id in ids {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), NEWS_ROW_H), Sense::click());
                if keep || ui.is_rect_visible(rect) {
                    this.news_row(ui, &t, id, rect, resp);
                }
            }
        });
        ui.add_space(24.0);
    }

    /// One release: the app's icon and name, its version and date, and what changed.
    fn news_row(&mut self, ui: &mut Ui, t: &Tokens, id: &'static str, rect: Rect, resp: egui::Response) {
        let Some(entry) = self.entry(id) else { return };
        let app = entry.app;
        let detail = entry.release().map(release_line).unwrap_or_default();
        let excerpt = self.release_excerpt(id);
        self.row_chrome(ui, t, rect, &resp);
        widgets::focus_ring(ui, &resp, theme::R_CONTROL, t);
        let icon = Rect::from_center_size(egui::pos2(rect.left() + 12.0 + ICON / 2.0, rect.center().y), vec2(ICON, ICON));
        if let Some(image) = crate::icons::app_image(ui.ctx(), id, true) {
            image.paint_at(ui, icon);
        }
        let left = icon.right() + 14.0;
        let version = ui.painter().layout_no_wrap(detail, FontId::new(13.0, theme::medium()), t.muted);
        let version_w = version.size().x;
        ui.painter().galley(egui::pos2(rect.right() - 12.0 - version_w, rect.top() + 12.0), version, t.muted);
        let mut name = egui::text::LayoutJob::simple_singleline(app.name.to_string(), FontId::new(15.0, theme::semibold()), t.ink_strong);
        name.wrap = egui::text::TextWrapping {
            max_width: (rect.right() - 24.0 - version_w - left).max(0.0),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        let name = ui.fonts_mut(|f| f.layout_job(name));
        ui.painter().galley(egui::pos2(left, rect.top() + 10.0), name, t.ink_strong);
        if !excerpt.is_empty() {
            let mut job = egui::text::LayoutJob::simple_singleline(excerpt, FontId::new(13.0, theme::medium()), t.muted);
            job.wrap = egui::text::TextWrapping {
                max_width: (rect.right() - 12.0 - left).max(0.0),
                max_rows: 1,
                break_anywhere: true,
                overflow_character: Some('…'),
            };
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            ui.painter().galley(egui::pos2(left, rect.top() + 34.0), galley, t.muted);
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, app.name));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.detail = Some(id.to_string());
        }
    }

    /// A section's heading: the same title the grid's sections wear.
    fn section(&self, ui: &mut Ui, t: &Tokens, title: &str) {
        widgets::section_title(ui, t, title);
    }

    /// A list of rows on one rounded panel, the surface the grid's cards and the table share.
    fn rows_panel(&mut self, ui: &mut Ui, t: &Tokens, body: impl FnOnce(&mut Self, &mut Ui)) {
        egui::Frame::new().fill(t.panel).corner_radius(theme::R_PANEL).inner_margin(egui::Margin::symmetric(4, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            body(self, ui);
        });
    }

    /// The hairline under a row and the wash under the pointer.
    fn row_chrome(&self, ui: &Ui, t: &Tokens, rect: Rect, resp: &egui::Response) {
        if resp.hovered() {
            ui.painter().rect_filled(rect, theme::R_CONTROL, t.sunken.gamma_multiply(0.6));
        }
        if rect.top() > ui.min_rect().top() + 1.0 {
            ui.painter().hline(rect.x_range().shrink(8.0), rect.top(), egui::Stroke::new(1.0, t.line));
        }
    }
}

/// The title bar shortcut also works on touch devices without a keyboard.
fn palette_button(controls: &mut Controls, ui: &mut Ui, t: &Tokens) -> bool {
    let label = tl!("Search apps and commands");
    let size = vec2(ui.available_width().min(326.0), theme::CONTROL_H);
    let (resp, clicked) = controls.show(ui, "", Action::Search, label, size);
    let rect = resp.rect;
    let p = ui.painter();
    crate::icons::fixed_symbol(p, rect.left_center() + vec2(18.0, 0.0), 18.0, "search", t.muted, t.accent);
    let shortcut = crate::platform_label("Ctrl+K", "⌘K");
    let key = p.layout_no_wrap(shortcut, FontId::new(12.0, theme::medium()), t.faint);
    let width = rect.width() - 62.0 - key.size().x;
    let key_rect = Rect::from_center_size(rect.right_center() - vec2(key.size().x * 0.5 + 14.0, 0.0), key.size() + vec2(12.0, 6.0));
    p.rect_filled(key_rect, theme::R_SMALL, t.control);
    p.galley(key_rect.center() - key.size() / 2.0, key, t.muted);
    let name = one_line(ui, label.to_owned(), FontId::proportional(13.5), t.muted, width);
    p.galley(rect.left_center() + vec2(34.0, -name.size().y * 0.5), name, t.muted);
    crate::nodui::hint(resp, label);
    clicked
}

/// Keep Open and Details disjoint. Both are reachable by keyboard and assistive technology.
fn quick_launch(controls: &mut Controls, ui: &mut Ui, t: &Tokens, tile: Rect, app: &nodalia_launcher_core::SuiteApp) -> bool {
    let c = tile.right_center() - vec2(28.0, 0.0);
    let hit = Rect::from_center_size(c, vec2(theme::CONTROL_H, theme::CONTROL_H));
    let label = format!("{} {}", tl!("Open"), app.name);
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("quick-launch", app.id)).max_rect(hit));
    let (resp, clicked) = controls.show(&mut child, app.id, Action::QuickLaunch, &label, hit.size());
    let ink = if resp.hovered() || resp.has_focus() { t.on_accent } else { t.accent_ink };
    crate::icons::symbol(ui.painter(), c, 18.0, "play", ink, ink);
    crate::nodui::hint(resp, &label);
    clicked
}

/// A release in one line: its version and the day it came out.
fn release_line(r: &nodalia_launcher_core::Release) -> String {
    let version = r.version.as_ref().map_or_else(|| r.tag.clone(), |v| v.to_string());
    match r.published_at {
        Some(at) => format!("{version} · {}", crate::views::date_text(at)),
        None => version,
    }
}

/// `text` on one line, cut with "…" at `width`.
fn one_line(ui: &Ui, text: String, font: FontId, ink: egui::Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text, font, ink);
    job.wrap = egui::text::TextWrapping { max_width: width, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Lays `n` tiles out in as many equal columns as fit at `min_w` each, `h` tall, and hands each
/// its rectangle.
fn tiles(ui: &mut Ui, n: usize, min_w: f32, h: f32, mut tile: impl FnMut(&mut Ui, usize, Rect)) {
    if n == 0 {
        return;
    }
    let width = ui.available_width();
    let cols = (((width + TILE_GAP) / (min_w + TILE_GAP)).floor() as usize).clamp(1, n.min(4));
    let w = (width - (cols as f32 - 1.0) * TILE_GAP) / cols as f32;
    let rows = n.div_ceil(cols);
    let (area, _) = ui.allocate_exact_size(vec2(width, rows as f32 * h + (rows as f32 - 1.0) * TILE_GAP), Sense::hover());
    let keep = widgets::keep_offscreen(ui);
    for i in 0..n {
        let min = area.min + vec2((i % cols) as f32 * (w + TILE_GAP), (i / cols) as f32 * (h + TILE_GAP));
        let rect = Rect::from_min_size(min, vec2(w, h));
        if keep || ui.is_rect_visible(rect) {
            tile(ui, i, rect);
        }
    }
}

/// A tile's surface: the cards' rounded panel, washed with `colour` (or lifted a shade) under the
/// pointer.
fn tile_chrome(ui: &Ui, t: &Tokens, rect: Rect, resp: &egui::Response, colour: Option<egui::Color32>) {
    let fill = match (resp.hovered(), colour) {
        (true, Some(c)) => t.panel.lerp_to_gamma(c, 0.10),
        (true, None) => t.panel.lerp_to_gamma(t.accent, 0.08),
        (false, _) => t.panel,
    };
    ui.painter().rect(rect, theme::R_PANEL, fill, t.hairline(), egui::StrokeKind::Inside);
    widgets::focus_ring(ui, resp, theme::R_PANEL, t);
}

/// The first line of what changed: the first line of the notes that is not a heading, with the
/// list bullet and the Markdown marks taken off.
fn excerpt(notes: &str) -> String {
    use crate::notes::{Line, classify};
    notes
        .lines()
        .find_map(|line| match classify(line) {
            Line::Bullet(text, _) | Line::Text(text) if !text.starts_with('|') && !text.starts_with("Sumas") => {
                Some(text.trim_start_matches(['-', '*', ' ']).replace(['*', '`'], ""))
            }
            _ => None,
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::excerpt;

    #[test]
    fn the_excerpt_skips_headings_and_marks() {
        assert_eq!(excerpt("### Fixes\n\n- **False \"running\".** The launcher `now` counts."), "False \"running\". The launcher now counts.");
        assert_eq!(excerpt("- Faster previews in https://github.com/getnodalia/x/pull/42"), "Faster previews");
        assert_eq!(excerpt(""), "");
        assert_eq!(excerpt("## Only a heading"), "");
    }
}
