//! The side bar: the lists the launcher can show (every app, the installed ones, the updates, the
//! ones not installed, the hidden ones) and the suites the apps belong to. In a window too narrow
//! for it the same destinations become a row of chips above the list.
//!
//! Invariants: one destination is selected at a time; choosing a list leaves the suite filter and
//! choosing a suite shows all of its apps; every number is the count the list would show.

use egui::{Color32, FontId, Rect, RichText, Sense, Ui, vec2};
use nodalia_launcher_core::Suite;

use crate::app::LauncherUi;
use crate::settings::Filter;
use crate::theme::{self, Tokens};

/// The side bar's width, margins included.
pub(crate) const SIDEBAR_W: f32 = 256.0;
/// Below this window width the side bar gives way to chips.
pub(crate) const NARROW_BELOW: f32 = 880.0;
const ROW_H: f32 = 38.0;

/// Where a side-bar row leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dest {
    /// The page the launcher opens on.
    Discover,
    /// The latest release of every app, newest first, with what changed.
    News,
    /// The cloud and AI assistant accounts every app shares.
    Accounts,
    List(Filter),
    Suite(Suite),
}

impl Dest {
    fn symbol(self) -> &'static str {
        match self {
            Self::Discover => "sparkle",
            Self::News => "file-text",
            Self::Accounts => "user",
            Self::List(Filter::All) => "grid-view",
            Self::List(Filter::Installed) => "check-square",
            Self::List(Filter::Updates) => "upload",
            Self::List(Filter::NotInstalled) => "download",
            Self::List(Filter::Hidden) => "eye-off",
            Self::Suite(Suite::Office) => "book",
            Self::Suite(Suite::Creator) => "palette",
            Self::Suite(Suite::Engineering) => "cube",
            Self::Suite(Suite::Enterprise) => "users",
            Self::Suite(Suite::Development) => "code",
            Self::Suite(Suite::Everyday) => "home",
        }
    }
}

/// The side bar's rows: the lists at the top, the suites under their heading, and the rows pinned
/// to the bottom of the island (the place for destinations that are not lists of apps).
pub(crate) struct Rows {
    lists: Vec<Dest>,
    suites: Vec<Dest>,
    pinned: Vec<Dest>,
}

impl LauncherUi {
    /// The destination the page shows now.
    pub(crate) fn dest(&self) -> Dest {
        if self.accounts {
            return Dest::Accounts;
        }
        if self.news {
            return Dest::News;
        }
        if self.home {
            return Dest::Discover;
        }
        match self.suite {
            Some(suite) => Dest::Suite(suite),
            None => Dest::List(self.settings.filter),
        }
    }

    /// Shows `dest`: a list clears the suite, a suite shows all of its apps.
    pub(crate) fn go(&mut self, dest: Dest) {
        self.detail = None;
        self.home = dest == Dest::Discover;
        self.news = dest == Dest::News;
        self.accounts = dest == Dest::Accounts;
        match dest {
            Dest::Discover | Dest::News | Dest::Accounts => {}
            Dest::List(filter) => {
                self.suite = None;
                self.settings.filter = filter;
            }
            Dest::Suite(suite) => {
                self.suite = Some(suite);
                self.settings.filter = Filter::All;
            }
        }
    }

    /// The row's label, already translated.
    pub(crate) fn dest_label(dest: Dest) -> &'static str {
        match dest {
            Dest::Discover => tl!("Discover"),
            Dest::News => tl!("What's new"),
            Dest::Accounts => tl!("Accounts"),
            Dest::List(Filter::All) => tl!("All apps"),
            Dest::List(Filter::Installed) => tl!("Installed apps"),
            Dest::List(Filter::Updates) => tl!("Updates"),
            Dest::List(Filter::NotInstalled) => tl!("Not installed"),
            Dest::List(Filter::Hidden) => tl!("Hidden Apps"),
            Dest::Suite(suite) => crate::i18n::tr_ctx(crate::i18n::current(), "suite", suite.label()),
        }
    }

    fn dest_count(&self, dest: Dest) -> usize {
        match dest {
            Dest::Discover | Dest::News | Dest::Accounts => 0,
            Dest::List(filter) => self.count(filter),
            Dest::Suite(suite) => self.count_suite(suite),
        }
    }

    /// Every row in order: the lists, then the suites, then the pinned rows. The hidden list is
    /// there only while an app is hidden, since it is the way back to it.
    fn destinations(&self) -> Rows {
        let mut lists = vec![
            Dest::Discover,
            Dest::List(Filter::All),
            Dest::List(Filter::Installed),
            Dest::List(Filter::Updates),
            Dest::News,
            Dest::List(Filter::NotInstalled),
        ];
        if !self.settings.hidden.is_empty() {
            lists.push(Dest::List(Filter::Hidden));
        }
        let suites = Suite::ALL.into_iter().filter(|s| self.count_suite(*s) > 0).map(Dest::Suite).collect();
        // The accounts are the desktop's: a browser has no keychain to keep them in.
        let pinned = if cfg!(target_arch = "wasm32") { Vec::new() } else { vec![Dest::Accounts] };
        Rows { lists, suites, pinned }
    }

    /// The side bar's contents, inside its island.
    pub(crate) fn sidebar(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        ui.spacing_mut().item_spacing.y = 2.0;
        let Rows { lists, suites, pinned } = self.destinations();
        // A short laptop window can lose the final suites below the fold. Reserve
        // the account action, and only scroll the navigation above it.
        let reserve = if pinned.is_empty() { 0.0 } else { ROW_H + 24.0 };
        egui::ScrollArea::vertical().id_salt("navigation").max_height((ui.available_height() - reserve).max(ROW_H)).auto_shrink([false, true]).show(
            ui,
            |ui| {
                for dest in lists {
                    self.sidebar_row(ui, dest, &t);
                }
                if !suites.is_empty() {
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        crate::widgets::caption(ui, tl!("Suites"), t.faint);
                    });
                    ui.add_space(4.0);
                    for dest in suites {
                        self.sidebar_row(ui, dest, &t);
                    }
                }
            },
        );
        if !pinned.is_empty() {
            // From the bottom up, so the rows keep to the island's foot whatever its height.
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                for dest in pinned.into_iter().rev() {
                    self.sidebar_row(ui, dest, &t);
                }
                ui.add_space(6.0);
                let y = ui.cursor().bottom();
                ui.painter().hline(ui.max_rect().x_range(), y, t.hairline());
                ui.add_space(6.0);
            });
        }
    }

    fn sidebar_row(&mut self, ui: &mut Ui, dest: Dest, t: &Tokens) {
        let label = Self::dest_label(dest);
        let count = self.dest_count(dest);
        let selected = self.dest() == dest;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        let p = ui.painter();
        if selected {
            p.rect_filled(rect, theme::R_CONTROL, t.accent_wash);
        } else if resp.hovered() {
            p.rect_filled(rect, theme::R_CONTROL, t.sunken.gamma_multiply(0.6));
        }
        crate::widgets::focus_ring(ui, &resp, theme::R_CONTROL, t);
        let ink = if selected { t.accent_ink } else { t.muted };
        crate::icons::fixed_symbol(p, rect.left_center() + vec2(22.0, 0.0), 20.0, dest.symbol(), ink, t.accent);
        let font = if selected { FontId::new(14.0, theme::semibold()) } else { FontId::new(14.0, theme::medium()) };
        // The number gets its own column on the right; the label takes what is left and is cut
        // with an ellipsis instead of running underneath it.
        let hot = matches!(dest, Dest::List(Filter::Updates)) && count > 0;
        let mut show_count =
            !matches!(dest, Dest::Discover | Dest::News | Dest::Accounts) && (count > 0 || !matches!(dest, Dest::List(Filter::Updates)));
        let mut label_right = rect.right() - 10.0;
        // A name that would be cut by its number keeps its whole width instead: the page heading
        // shows the same count. The updates badge stays, since it is what calls for attention.
        if show_count && !hot {
            let natural = ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), font.clone(), ink)).size().x;
            let number_w = ui.fonts_mut(|f| f.layout_no_wrap(count.to_string(), FontId::new(12.0, theme::semibold()), ink)).size().x;
            show_count = count_fits(natural, number_w, label_right - (rect.left() + 40.0));
        }
        if show_count {
            let (fill, ink_n) = if hot { (t.accent, t.on_accent) } else { (Color32::TRANSPARENT, t.faint) };
            let number = ui.fonts_mut(|f| f.layout_no_wrap(count.to_string(), FontId::new(12.0, theme::semibold()), ink_n));
            let w = (number.size().x + 14.0).max(22.0);
            let pill = Rect::from_center_size(egui::pos2(rect.right() - 10.0 - w / 2.0, rect.center().y), vec2(w, 20.0));
            if hot {
                p.rect_filled(pill, theme::R_PILL, fill);
            }
            p.galley(pill.center() - number.size() / 2.0, number, ink_n);
            label_right = pill.left() - 8.0;
        }
        let max_w = (label_right - (rect.left() + 40.0)).max(0.0);
        let mut job = egui::text::LayoutJob::simple_singleline(label.to_string(), font, ink);
        job.wrap = egui::text::TextWrapping { max_width: max_w, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
        let text = ui.fonts_mut(|f| f.layout_job(job));
        ui.painter().galley(egui::pos2(rect.left() + 40.0, rect.center().y - text.size().y / 2.0), text, ink);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.go(dest);
        }
    }

    /// The same destinations as a row of chips, for a window too narrow for the side bar.
    pub(crate) fn chips(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        let Rows { lists, suites, pinned } = self.destinations();
        egui::ScrollArea::horizontal().id_salt("chips").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for dest in lists.into_iter().chain(suites).chain(pinned) {
                    let selected = self.dest() == dest;
                    let label = Self::dest_label(dest);
                    let count = self.dest_count(dest);
                    let text =
                        if matches!(dest, Dest::Discover | Dest::News | Dest::Accounts) { label.to_string() } else { format!("{label}  {count}") };
                    let galley = ui.fonts_mut(|f| f.layout_delayed_color(text, FontId::new(13.0, theme::medium()), f32::INFINITY));
                    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 44.0, 30.0), Sense::click());
                    let (fill, ink) = if selected {
                        (t.accent_wash, t.accent_ink)
                    } else if resp.hovered() {
                        (t.control_hover, t.ink)
                    } else {
                        (t.control, t.muted)
                    };
                    ui.painter().rect_filled(rect, theme::R_PILL, fill);
                    crate::widgets::focus_ring(ui, &resp, theme::R_PILL, &t);
                    crate::icons::fixed_symbol(ui.painter(), rect.left_center() + vec2(17.0, 0.0), 16.0, dest.symbol(), ink, t.accent);
                    ui.painter().galley(rect.left_center() + vec2(31.0, -galley.size().y / 2.0), galley, ink);
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.go(dest);
                    }
                }
            });
        });
    }

    /// The page's heading: the destination's name and how many apps it shows.
    pub(crate) fn page_title(&self, ui: &mut Ui, t: &Tokens, shown: usize) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.label(RichText::new(Self::dest_label(self.dest())).font(FontId::new(24.0, theme::display())).color(t.ink_strong));
            egui::Frame::new().fill(t.accent_wash).corner_radius(theme::R_PILL).inner_margin(egui::Margin::symmetric(9, 3)).show(ui, |ui| {
                ui.spacing_mut().interact_size.y = 0.0;
                ui.label(RichText::new(shown.to_string()).font(FontId::new(13.0, theme::semibold())).color(t.accent_ink));
            });
        });
    }
}

/// Whether a row's number fits beside its whole name in `room` pixels (the pill is at least 22 wide
/// and 8 away from the name).
fn count_fits(name_w: f32, number_w: f32, room: f32) -> bool {
    name_w <= room - (number_w + 14.0).max(22.0) - 8.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_destination_has_a_distinct_system_drawing() {
        let fixed = [Dest::Discover, Dest::News, Dest::Accounts];
        let lists = [Filter::All, Filter::Installed, Filter::Updates, Filter::NotInstalled, Filter::Hidden];
        let ctx = egui::Context::default();
        let mut seen = std::collections::BTreeSet::new();
        for dest in fixed.into_iter().chain(lists.map(Dest::List)).chain(Suite::ALL.map(Dest::Suite)) {
            let name = dest.symbol();
            assert!(seen.insert(name), "{dest:?} repeats {name}");
            assert!(nodalia_theme::icons::suite::get(name).is_some(), "{name}");
            for size in [16.0, 20.0] {
                let mut frame = ctx.run_ui(Default::default(), |ui| {
                    let t = Tokens::get(ui.ctx());
                    crate::icons::fixed_symbol(ui.painter(), egui::pos2(32.0, 32.0), size, name, t.ink, t.accent);
                });
                frame.textures_delta.clear();
                assert!(frame.shapes.iter().any(|s| matches!(s.shape, egui::Shape::Mesh(_))), "{name} missing at {size}");
            }
        }
    }

    #[test]
    fn a_number_never_takes_the_room_its_name_needs() {
        // Room for the name alone, not for the name and the pill: the number goes.
        assert!(!count_fits(170.0, 12.0, 176.0));
        assert!(count_fits(100.0, 12.0, 176.0));
        assert!(!count_fits(150.0, 12.0, 176.0 - 5.0));
    }
}
