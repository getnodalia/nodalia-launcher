// SPDX-License-Identifier: MIT OR Apache-2.0
//! The launcher's shared NodUI model. Input events invalidate the catalog once per batch.
//! Scrolling, download progress and typing in the search field never re-scan release assets.

use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use nodalia_launcher_core::{AppStatus, Suite, version::Version};
use nodui_core::reactive::{Memo, Signal};

use crate::app::{LauncherUi, fold};
use crate::model::status_rank;
use crate::settings::{Filter, SortKey, ViewMode};

type Id = &'static str;
type Hidden = BTreeSet<String>;

/// Keep only what affects the lists. No release notes, screenshots or download payloads.
#[derive(PartialEq)]
struct Row {
    position: usize,
    label: &'static str,
    id: Id,
    suite: Suite,
    name: String,
    tagline: String,
    status: AppStatus,
    installed: Option<Version>,
    latest: Option<Version>,
    published: Option<i64>,
    released: bool,
}

impl Row {
    fn matches(&self, needle: &str) -> bool {
        needle.is_empty()
            || self.name.contains(needle)
            || self.tagline.contains(needle)
            || nodalia_launcher_core::catalog::matches_search_words(self.id, needle)
    }
}

pub(crate) fn includes(filter: Filter, hidden: bool, status: &AppStatus) -> bool {
    match filter {
        Filter::Hidden => hidden,
        Filter::All => !hidden,
        Filter::Installed => !hidden && status.is_installed(),
        Filter::Updates => !hidden && *status == AppStatus::UpdateAvailable,
        Filter::NotInstalled => !hidden && !status.is_installed(),
    }
}

#[derive(Default, PartialEq)]
pub(crate) struct Overview {
    status: HashMap<Id, AppStatus>,
    all: usize,
    hidden: usize,
    pub(crate) installed: Vec<Id>,
    pub(crate) updates: Vec<Id>,
    pub(crate) newest: Vec<Id>,
    pub(crate) suites: HashMap<Suite, Vec<Id>>,
}

impl Overview {
    fn build(rows: &[Row], hidden: &Hidden) -> Self {
        let mut result = Self::default();
        let mut releases = Vec::new();
        for row in rows {
            result.status.insert(row.id, row.status.clone());
            if hidden.contains(row.id) {
                result.hidden += 1;
                continue;
            }
            result.all += 1;
            result.suites.entry(row.suite).or_default().push(row.id);
            if row.status.is_installed() {
                result.installed.push(row.id);
            }
            if row.status == AppStatus::UpdateAvailable {
                result.updates.push(row.id);
            }
            if row.released {
                releases.push((std::cmp::Reverse(row.published), row.id));
            }
        }
        releases.sort_unstable();
        result.newest = releases.into_iter().map(|(_, id)| id).collect();
        result
    }

    /// The same platform and version decision used for the filters and counters.
    /// Rows outside the current catalog (e.g. open details) can still ask the model.
    pub(crate) fn status(&self, id: &str) -> Option<&AppStatus> {
        self.status.get(id)
    }

    fn count(&self, filter: Filter) -> usize {
        match filter {
            Filter::All => self.all,
            Filter::Hidden => self.hidden,
            Filter::Installed => self.installed.len(),
            Filter::Updates => self.updates.len(),
            Filter::NotInstalled => self.all - self.installed.len(),
        }
    }
}

#[derive(Default, PartialEq)]
struct Query {
    search: String,
    suite: Option<Suite>,
    filter: Filter,
    grid: bool,
    sort: SortKey,
    descending: bool,
    pinned: Vec<String>,
    launches: BTreeMap<String, u32>,
}

impl Query {
    fn order(&self, rows: &[Row], hidden: &Hidden) -> Vec<Id> {
        let needle = fold(self.search.trim());
        let mut list: Vec<_> = rows
            .iter()
            .filter(|r| {
                includes(self.filter, hidden.contains(r.id), &r.status) && self.suite.is_none_or(|suite| r.suite == suite) && r.matches(&needle)
            })
            .map(|r| (r, self.pinned.iter().position(|id| id == r.id).unwrap_or(usize::MAX)))
            .collect();
        // Stable ties retain catalog order. The grid groups installed apps only below the pins.
        list.sort_by(|(a, pin_a), (b, pin_b)| {
            pin_a
                .cmp(pin_b)
                .then_with(|| if self.grid { b.status.is_installed().cmp(&a.status.is_installed()) } else { Ordering::Equal })
                .then_with(|| self.compare(a, b))
        });
        list.into_iter().map(|(row, _)| row.id).collect()
    }

    fn compare(&self, a: &Row, b: &Row) -> Ordering {
        let dir = |order: Ordering| if self.descending { order.reverse() } else { order };
        let launches = |id: Id| self.launches.get(id).copied().unwrap_or(0);
        match self.sort {
            SortKey::Suite => dir(a.position.cmp(&b.position)),
            SortKey::Name => dir(a.name.cmp(&b.name)),
            SortKey::Status => dir(status_rank(&a.status).cmp(&status_rank(&b.status))),
            SortKey::Installed => known_first(&a.installed, &b.installed, |x, y| dir(x.cmp_precedence(y))),
            SortKey::Latest => known_first(&a.latest, &b.latest, |x, y| dir(x.cmp_precedence(y))),
            SortKey::Frequent => dir(launches(a.id).cmp(&launches(b.id))),
            SortKey::Released => known_first(&a.published, &b.published, |x, y| dir(x.cmp(y))),
        }
    }
}

/// Empty cells stay last in both directions.
fn known_first<T>(a: &Option<T>, b: &Option<T>, compare: impl FnOnce(&T, &T) -> Ordering) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => compare(a, b),
        _ => b.is_some().cmp(&a.is_some()),
    }
}

pub(crate) struct Catalog {
    dirty: Cell<bool>,
    rows: Signal<Vec<Row>>,
    hidden: Signal<Hidden>,
    query: Signal<Query>,
    overview: Memo<Rc<Overview>>,
    order: Memo<Rc<Vec<Id>>>,
}

impl Catalog {
    pub(crate) fn new() -> Self {
        let rows = Signal::new(Vec::<Row>::new());
        let hidden = Signal::new(Hidden::new());
        let query = Signal::new(Query::default());
        let overview = Memo::new({
            let (rows, hidden) = (rows.clone(), hidden.clone());
            move || rows.with(|rows| hidden.with(|hidden| Rc::new(Overview::build(rows, hidden))))
        });
        let order = Memo::new({
            let (rows, hidden, query) = (rows.clone(), hidden.clone(), query.clone());
            move || query.with(|q| rows.with(|rows| hidden.with(|hidden| Rc::new(q.order(rows, hidden)))))
        });
        Self { dirty: Cell::new(true), rows, hidden, query, overview, order }
    }

    pub(crate) fn invalidate(&self) {
        self.dirty.set(true);
    }
}

impl LauncherUi {
    fn catalog(&self) -> &Catalog {
        let catalog = &self.catalog;
        if catalog.dirty.replace(false) {
            let rows = self
                .entries
                .iter()
                .filter(|e| e.offered_here(self.platform))
                .enumerate()
                .map(|(position, e)| {
                    let release = e.release();
                    Row {
                        position,
                        label: e.app.name,
                        id: e.app.id,
                        suite: e.app.suite,
                        name: fold(e.app.name),
                        tagline: fold(e.app.tagline),
                        status: e.status(self.platform, self.caps.manage_apps),
                        installed: e.installed.as_ref().and_then(|i| i.version.clone()),
                        latest: release.and_then(|r| r.version.clone()),
                        published: release.and_then(|r| r.published_at),
                        released: release.is_some(),
                    }
                })
                .collect();
            catalog.rows.set(rows);
        }
        if catalog.hidden.with(|h| *h != self.settings.hidden) {
            catalog.hidden.replace(self.settings.hidden.clone());
        }
        catalog
    }

    /// Match the same folded labels as the list. The palette also finds hidden apps.
    pub(crate) fn palette_matches(&self, needle: &str) -> Vec<(Id, &'static str, bool)> {
        self.catalog()
            .rows
            .with(|rows| rows.iter().filter(|row| row.matches(needle)).map(|row| (row.id, row.label, row.name.starts_with(needle))).collect())
    }

    pub(crate) fn overview(&self) -> Rc<Overview> {
        self.catalog().overview.get()
    }

    pub(crate) fn count(&self, filter: Filter) -> usize {
        self.overview().count(filter)
    }

    pub(crate) fn count_suite(&self, suite: Suite) -> usize {
        self.overview().suites.get(&suite).map_or(0, Vec::len)
    }

    pub(crate) fn visible_order(&self) -> Rc<Vec<Id>> {
        let catalog = self.catalog();
        let s = &self.settings;
        let grid = s.view == ViewMode::Grid;
        let (sort, descending) = if grid { crate::views::grid_sort_now(s) } else { (s.sort, s.sort_descending) };
        if catalog.query.with(|q| {
            q.grid != grid
                || q.filter != s.filter
                || q.suite != self.suite
                || q.search != self.search
                || q.sort != sort
                || q.descending != descending
                || q.pinned != s.pinned
                || (sort == SortKey::Frequent && q.launches != s.launches)
        }) {
            catalog.query.replace(Query {
                grid,
                filter: s.filter,
                suite: self.suite,
                search: self.search.clone(),
                sort,
                descending,
                pinned: s.pinned.clone(),
                launches: if sort == SortKey::Frequent { s.launches.clone() } else { BTreeMap::new() },
            });
        }
        catalog.order.get()
    }

    pub(crate) fn visible_ids(&self) -> Vec<Id> {
        self.visible_order().as_ref().clone()
    }
}
