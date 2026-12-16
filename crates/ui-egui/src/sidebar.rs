//! The side bar: the lists the launcher can show (every app, the installed ones, the updates, the
//! ones not installed, the hidden ones) and the suites the apps belong to. In a window too narrow
//! for it the same destinations become a row of chips above the list.
//!
//! Invariants: one destination is selected at a time; choosing a list leaves the suite filter and
//! choosing a suite shows all of its apps; every number is the count the list would show.

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, vec2};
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

/// The drawn symbol before a row (shapes, so no font has to carry them).
#[derive(Clone, Copy)]
enum Icon {
    Discover,
    News,
    Accounts,
    Apps,
    Installed,
    Updates,
    Download,
    Hidden,
    Suite(Suite),
}

/// One sidebar row: where it goes and its icon.
type Row = (Dest, Icon);

/// The side bar's rows: the lists at the top, the suites under their heading, and the rows pinned
/// to the bottom of the island (the place for destinations that are not lists of apps).
pub(crate) struct Rows {
    lists: Vec<Row>,
    suites: Vec<Row>,
    pinned: Vec<Row>,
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
            (Dest::Discover, Icon::Discover),
            (Dest::List(Filter::All), Icon::Apps),
            (Dest::List(Filter::Installed), Icon::Installed),
            (Dest::List(Filter::Updates), Icon::Updates),
            (Dest::News, Icon::News),
            (Dest::List(Filter::NotInstalled), Icon::Download),
        ];
        if !self.settings.hidden.is_empty() {
            lists.push((Dest::List(Filter::Hidden), Icon::Hidden));
        }
        let suites = Suite::ALL.into_iter().filter(|s| self.count_suite(*s) > 0).map(|s| (Dest::Suite(s), Icon::Suite(s))).collect();
        // The accounts are the desktop's: a browser has no keychain to keep them in.
        let pinned = if cfg!(target_arch = "wasm32") { Vec::new() } else { vec![(Dest::Accounts, Icon::Accounts)] };
        Rows { lists, suites, pinned }
    }

    /// The side bar's contents, inside its island.
    pub(crate) fn sidebar(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        ui.spacing_mut().item_spacing.y = 2.0;
        let Rows { lists, suites, pinned } = self.destinations();
        for (dest, icon) in lists {
            self.sidebar_row(ui, dest, icon, &t);
        }
        if !suites.is_empty() {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                crate::widgets::caption(ui, tl!("Suites"), t.faint);
            });
            ui.add_space(4.0);
            for (dest, icon) in suites {
                self.sidebar_row(ui, dest, icon, &t);
            }
        }
        if !pinned.is_empty() {
            // From the bottom up, so the rows keep to the island's foot whatever its height.
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                for (dest, icon) in pinned.into_iter().rev() {
                    self.sidebar_row(ui, dest, icon, &t);
                }
                ui.add_space(6.0);
                let y = ui.cursor().bottom();
                ui.painter().hline(ui.max_rect().x_range(), y, t.hairline());
                ui.add_space(6.0);
            });
        }
    }

    fn sidebar_row(&mut self, ui: &mut Ui, dest: Dest, icon: Icon, t: &Tokens) {
        let label = Self::dest_label(dest);
        let count = self.dest_count(dest);
        let selected = self.dest() == dest;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        let p = ui.painter();
        if selected {
            p.rect_filled(rect, theme::R_CONTROL, t.sunken);
            // The accent marks where you are: a short bar on the row's edge.
            p.rect_filled(Rect::from_center_size(egui::pos2(rect.left() + 2.0, rect.center().y), vec2(3.0, 16.0)), CornerRadius::same(2), t.accent);
        } else if resp.hovered() {
            p.rect_filled(rect, theme::R_CONTROL, t.sunken.gamma_multiply(0.6));
        }
        let ink = if selected { t.ink_strong } else { t.muted };
        paint_icon(
            p,
            Rect::from_center_size(egui::pos2(rect.left() + 22.0, rect.center().y), vec2(18.0, 18.0)),
            icon,
            if selected { t.accent_ink } else { ink },
        );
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
                for (dest, _) in lists.into_iter().chain(suites).chain(pinned) {
                    let selected = self.dest() == dest;
                    let label = Self::dest_label(dest);
                    let count = self.dest_count(dest);
                    let text =
                        if matches!(dest, Dest::Discover | Dest::News | Dest::Accounts) { label.to_string() } else { format!("{label}  {count}") };
                    let galley = ui.fonts_mut(|f| f.layout_no_wrap(text, FontId::new(13.0, theme::medium()), t.ink));
                    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 24.0, 30.0), Sense::click());
                    let (fill, ink) = if selected {
                        (t.accent_wash, t.accent_ink)
                    } else if resp.hovered() {
                        (t.control_hover, t.ink)
                    } else {
                        (t.control, t.muted)
                    };
                    ui.painter().rect_filled(rect, theme::R_PILL, fill);
                    let galley = ui.fonts_mut(|f| {
                        f.layout_no_wrap(
                            if matches!(dest, Dest::Discover | Dest::News | Dest::Accounts) {
                                label.to_string()
                            } else {
                                format!("{label}  {count}")
                            },
                            FontId::new(13.0, theme::medium()),
                            ink,
                        )
                    });
                    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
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
            ui.label(RichText::new(shown.to_string()).size(14.0).color(t.faint));
        });
    }
}

/// Whether a row's number fits beside its whole name in `room` pixels (the pill is at least 22 wide
/// and 8 away from the name).
fn count_fits(name_w: f32, number_w: f32, room: f32) -> bool {
    name_w <= room - (number_w + 14.0).max(22.0) - 8.0
}

/// Paints `icon` centred in `rect`.
fn paint_icon(p: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let m = rect.center();
    let stroke = Stroke::new(1.6, color);
    match icon {
        Icon::Discover => {
            // A four-pointed star: a place to start.
            let r = 7.5;
            let pts = [(0.0, -r), (1.8, -1.8), (r, 0.0), (1.8, 1.8), (0.0, r), (-1.8, 1.8), (-r, 0.0), (-1.8, -1.8)];
            let mut path: Vec<Pos2> = pts.iter().map(|(x, y)| m + vec2(*x, *y)).collect();
            path.push(path[0]);
            p.add(egui::Shape::line(path, stroke));
        }
        Icon::News => {
            // A page with lines of text.
            p.rect_stroke(Rect::from_center_size(m, vec2(14.0, 16.0)), CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            for dy in [-3.5, 0.0, 3.5] {
                p.line_segment([m + vec2(-3.6, dy), m + vec2(3.6, dy)], stroke);
            }
        }
        Icon::Accounts => {
            // A person: head and shoulders.
            p.circle_stroke(m + vec2(0.0, -2.8), 3.6, stroke);
            p.add(egui::Shape::line(
                vec![m + vec2(-6.8, 7.0), m + vec2(-6.0, 3.0), m + vec2(0.0, 1.6), m + vec2(6.0, 3.0), m + vec2(6.8, 7.0)],
                stroke,
            ));
        }
        Icon::Apps => {
            for (dx, dy) in [(-4.2, -4.2), (4.2, -4.2), (-4.2, 4.2), (4.2, 4.2)] {
                p.rect_filled(Rect::from_center_size(m + vec2(dx, dy), vec2(6.0, 6.0)), CornerRadius::same(2), color);
            }
        }
        Icon::Installed => {
            p.circle_stroke(m, 7.5, stroke);
            p.add(egui::Shape::line(vec![m + vec2(-3.4, 0.2), m + vec2(-0.8, 2.8), m + vec2(3.6, -2.6)], stroke));
        }
        Icon::Updates => {
            p.circle_stroke(m, 7.5, stroke);
            p.add(egui::Shape::line(vec![m + vec2(-3.2, -0.4), m + vec2(0.0, -3.6), m + vec2(3.2, -0.4)], stroke));
            p.line_segment([m + vec2(0.0, -3.4), m + vec2(0.0, 3.8)], stroke);
        }
        Icon::Download => {
            p.add(egui::Shape::line(vec![m + vec2(-7.0, 1.0), m + vec2(-7.0, 6.0), m + vec2(7.0, 6.0), m + vec2(7.0, 1.0)], stroke));
            p.add(egui::Shape::line(vec![m + vec2(-3.4, -1.6), m + vec2(0.0, 2.0), m + vec2(3.4, -1.6)], stroke));
            p.line_segment([m + vec2(0.0, -7.0), m + vec2(0.0, 1.6)], stroke);
        }
        Icon::Hidden => {
            let eye: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let x = -8.0 + 16.0 * i as f32 / 16.0;
                    let y = -4.2 * (1.0 - (x / 8.0) * (x / 8.0));
                    m + vec2(x, y)
                })
                .collect();
            let lower: Vec<Pos2> = eye.iter().map(|q| egui::pos2(q.x, 2.0 * m.y - q.y)).collect();
            p.add(egui::Shape::line(eye, stroke));
            p.add(egui::Shape::line(lower, stroke));
            p.line_segment([m + vec2(-6.0, 6.0), m + vec2(6.0, -6.0)], stroke);
        }
        Icon::Suite(Suite::Office) => {
            // A sheet ruled into cells.
            p.rect_stroke(Rect::from_center_size(m, vec2(15.0, 14.0)), CornerRadius::same(3), stroke, egui::StrokeKind::Inside);
            p.line_segment([m + vec2(-6.6, -1.6), m + vec2(6.6, -1.6)], stroke);
            p.line_segment([m + vec2(-1.6, -1.6), m + vec2(-1.6, 6.2)], stroke);
        }
        Icon::Suite(Suite::Creator) => {
            // A pen at work: the stroke and the mark it leaves.
            p.line_segment([m + vec2(-2.0, 2.0), m + vec2(6.2, -6.2)], Stroke::new(2.6, color));
            p.add(egui::Shape::convex_polygon(vec![m + vec2(-6.6, 6.6), m + vec2(-4.6, 1.4), m + vec2(-1.4, 4.6)], color, Stroke::NONE));
        }
        Icon::Suite(Suite::Engineering) => {
            // A set square.
            p.add(egui::Shape::closed_line(vec![m + vec2(-6.6, -6.6), m + vec2(-6.6, 6.6), m + vec2(6.6, 6.6)], stroke));
            p.add(egui::Shape::closed_line(vec![m + vec2(-3.2, 0.2), m + vec2(-3.2, 3.2), m + vec2(-0.2, 3.2)], Stroke::new(1.2, color)));
        }
        Icon::Suite(Suite::Enterprise) => {
            // A briefcase.
            p.rect_stroke(Rect::from_center_size(m + vec2(0.0, 1.6), vec2(15.0, 10.4)), CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            p.add(egui::Shape::line(vec![m + vec2(-2.8, -3.6), m + vec2(-2.8, -6.4), m + vec2(2.8, -6.4), m + vec2(2.8, -3.6)], stroke));
            p.line_segment([m + vec2(-6.6, 1.2), m + vec2(6.6, 1.2)], Stroke::new(1.2, color));
        }
        Icon::Suite(Suite::Development) => {
            // Angle brackets.
            p.add(egui::Shape::line(vec![m + vec2(-2.6, -5.0), m + vec2(-7.2, 0.0), m + vec2(-2.6, 5.0)], stroke));
            p.add(egui::Shape::line(vec![m + vec2(2.6, -5.0), m + vec2(7.2, 0.0), m + vec2(2.6, 5.0)], stroke));
        }
        Icon::Suite(Suite::Everyday) => {
            // A house.
            p.add(egui::Shape::line(vec![m + vec2(-7.4, -0.4), m + vec2(0.0, -7.0), m + vec2(7.4, -0.4)], stroke));
            p.add(egui::Shape::line(vec![m + vec2(-5.2, -1.6), m + vec2(-5.2, 6.6), m + vec2(5.2, 6.6), m + vec2(5.2, -1.6)], stroke));
        }
    }
}

#[cfg(test)]
mod count_tests {
    use super::count_fits;

    #[test]
    fn a_number_never_takes_the_room_its_name_needs() {
        // Room for the name alone, not for the name and the pill: the number goes.
        assert!(!count_fits(170.0, 12.0, 176.0));
        assert!(count_fits(100.0, 12.0, 176.0));
        assert!(!count_fits(150.0, 12.0, 176.0 - 5.0));
    }
}
