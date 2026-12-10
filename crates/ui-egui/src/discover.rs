// SPDX-License-Identifier: MIT OR Apache-2.0
//! Discover: the page the launcher opens on. It answers three questions in order: what do I pick
//! up where I left it (the installed apps), what is new (the latest releases), and where do I start
//! (the suites). Numbered sections and hairline rules, like the website, instead of boxes.
//!
//! Invariants: nothing here is invented: every row is an app of the catalog with the version and
//! date its release really has; a click opens that app's page or the suite's list.

use egui::{FontId, Rect, RichText, Sense, Ui, vec2};
use nodalia_launcher_core::Suite;

use crate::app::LauncherUi;
use crate::settings::Filter;
use crate::theme::{self, Tokens};
use crate::widgets;

const ROW_H: f32 = 56.0;
const ICON: f32 = 36.0;
/// A release row: the name and version above, the first change below.
const NEWS_ROW_H: f32 = 64.0;
/// How many apps the "New releases" section lists.
const NEWEST: usize = 5;
impl LauncherUi {
    /// The apps whose newest release is the most recent, newest first.
    pub(crate) fn newest_releases(&self, limit: usize) -> Vec<&'static str> {
        // A release whose date is unknown is listed after the dated ones, never left out.
        let mut found: Vec<(i64, &'static str)> = self
            .entries
            .iter()
            .filter(|e| self.in_filter(e, Filter::All))
            .filter(|e| e.release().is_some())
            .map(|e| (e.release().and_then(|r| r.published_at).unwrap_or(i64::MIN), e.app.id))
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        found.into_iter().take(limit).map(|(_, id)| id).collect()
    }

    /// The installed apps, in the catalog's order.
    pub(crate) fn installed_ids(&self) -> Vec<&'static str> {
        self.entries.iter().filter(|e| self.in_filter(e, Filter::Installed)).map(|e| e.app.id).collect()
    }

    /// Draws the Discover page.
    pub(crate) fn discover(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        ui.add_space(4.0);
        ui.label(RichText::new(tl!("Discover")).font(FontId::new(30.0, theme::display())).color(t.ink_strong));
        ui.add_space(12.0);
        let updates = self.count(Filter::Updates);
        if updates > 0 {
            self.updates_strip(ui, &t, updates);
            ui.add_space(20.0);
        }
        let installed = self.installed_ids();
        self.section(ui, &t, tl!("Continue"));
        if installed.is_empty() {
            ui.label(RichText::new(tl!("Nothing installed yet")).size(14.0).color(t.muted));
        }
        self.rows_panel(ui, &t, |this, ui| {
            for id in installed {
                let detail = this.entry(id).and_then(|e| e.installed.as_ref()).and_then(|i| i.version.as_ref()).map(|v| v.to_string());
                this.app_row(ui, &t, id, detail.unwrap_or_default());
            }
        });
        ui.add_space(24.0);
        let newest = self.newest_releases(NEWEST);
        self.section(ui, &t, tl!("New releases"));
        self.rows_panel(ui, &t, |this, ui| {
            for id in newest {
                let detail = this.entry(id).and_then(|e| e.release()).map(|r| {
                    let version = r.version.as_ref().map_or_else(|| r.tag.clone(), |v| v.to_string());
                    match r.published_at {
                        Some(at) => format!("{version} · {}", crate::views::date_text(at)),
                        None => version,
                    }
                });
                this.app_row(ui, &t, id, detail.unwrap_or_default());
            }
        });
        ui.add_space(24.0);
        self.section(ui, &t, tl!("By discipline"));
        self.rows_panel(ui, &t, |this, ui| {
            for suite in Suite::ALL {
                if this.count_suite(suite) > 0 {
                    this.suite_row(ui, &t, suite);
                }
            }
        });
        ui.add_space(24.0);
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
        let code = crate::i18n::current().code();
        self.rows_panel(ui, &t, |this, ui| {
            for id in ids {
                let Some(r) = this.entry(id).and_then(|e| e.release()) else { continue };
                let version = r.version.as_ref().map_or_else(|| r.tag.clone(), |v| v.to_string());
                let detail = match r.published_at {
                    Some(at) => format!("{version} · {}", crate::views::date_text(at)),
                    None => version,
                };
                let excerpt = excerpt(&crate::notes::normalise(&r.notes, code));
                this.news_row(ui, &t, id, detail, excerpt);
            }
        });
        ui.add_space(24.0);
    }

    /// One release: the app's icon and name, its version and date, and what changed.
    fn news_row(&mut self, ui: &mut Ui, t: &Tokens, id: &'static str, detail: String, excerpt: String) {
        let Some(app) = self.entry(id).map(|e| e.app) else { return };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), NEWS_ROW_H), Sense::click());
        self.row_chrome(ui, t, rect, &resp);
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
        egui::Frame::new().fill(t.panel).stroke(t.hairline()).corner_radius(theme::R_PANEL).inner_margin(egui::Margin::symmetric(4, 4)).show(
            ui,
            |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                body(self, ui);
            },
        );
    }

    /// One app: its icon, its name and what is true of it here; a click opens its page.
    fn app_row(&mut self, ui: &mut Ui, t: &Tokens, id: &'static str, detail: String) {
        let Some(app) = self.entry(id).map(|e| e.app) else { return };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        self.row_chrome(ui, t, rect, &resp);
        let icon = Rect::from_center_size(egui::pos2(rect.left() + 12.0 + ICON / 2.0, rect.center().y), vec2(ICON, ICON));
        if let Some(image) = crate::icons::app_image(ui.ctx(), id, true) {
            image.paint_at(ui, icon);
        }
        let name = ui.painter().layout_no_wrap(app.name.to_string(), FontId::new(15.0, theme::semibold()), t.ink_strong);
        ui.painter().galley(egui::pos2(icon.right() + 14.0, rect.center().y - name.size().y / 2.0), name, t.ink_strong);
        if !detail.is_empty() {
            let galley = ui.painter().layout_no_wrap(detail, FontId::new(13.0, theme::medium()), t.muted);
            ui.painter().galley(egui::pos2(rect.right() - 12.0 - galley.size().x, rect.center().y - galley.size().y / 2.0), galley, t.muted);
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, app.name));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.detail = Some(id.to_string());
        }
    }

    /// One suite: its name, how many apps it holds and their icons; a click shows them.
    fn suite_row(&mut self, ui: &mut Ui, t: &Tokens, suite: Suite) {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        self.row_chrome(ui, t, rect, &resp);
        let label = Self::dest_label(crate::sidebar::Dest::Suite(suite));
        let name = ui.painter().layout_no_wrap(label.to_string(), FontId::new(15.0, theme::semibold()), t.ink_strong);
        let name_w = name.size().x;
        ui.painter().galley(egui::pos2(rect.left() + 12.0, rect.center().y - name.size().y / 2.0), name, t.ink_strong);
        let count = ui.painter().layout_no_wrap(self.count_suite(suite).to_string(), FontId::new(13.0, theme::medium()), t.faint);
        ui.painter().galley(egui::pos2(rect.left() + 12.0 + name_w + 10.0, rect.center().y - count.size().y / 2.0), count, t.faint);
        let ids: Vec<&'static str> =
            self.entries.iter().filter(|e| e.app.suite == suite && self.in_filter(e, Filter::All)).map(|e| e.app.id).collect();
        let mut x = rect.right() - 12.0;
        for id in ids.iter().rev() {
            let slot = Rect::from_center_size(egui::pos2(x - 14.0, rect.center().y), vec2(28.0, 28.0));
            if slot.left() < rect.left() + 12.0 + name_w + 60.0 {
                break;
            }
            if let Some(image) = crate::icons::app_image(ui.ctx(), id, true) {
                image.paint_at(ui, slot);
            }
            x -= 32.0;
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.go(crate::sidebar::Dest::Suite(suite));
        }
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

/// The first line of what changed: the first line of the notes that is not a heading, with the
/// list bullet and the Markdown marks taken off.
fn excerpt(notes: &str) -> String {
    notes
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('|') && !l.starts_with("Sumas"))
        .map(|l| l.trim_start_matches(['-', '*', ' ']).replace(['*', '`'], ""))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::excerpt;

    #[test]
    fn the_excerpt_skips_headings_and_marks() {
        assert_eq!(excerpt("### Fixes\n\n- **False \"running\".** The launcher `now` counts."), "False \"running\". The launcher now counts.");
        assert_eq!(excerpt(""), "");
        assert_eq!(excerpt("## Only a heading"), "");
    }
}
