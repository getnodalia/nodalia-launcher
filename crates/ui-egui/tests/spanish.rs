//! The Spanish UI, in its own test binary: the UI language is process-wide, so it can't share one
//! with the English UI tests. `NODALIA_LAUNCHER_SNAPSHOTS=<dir>` also saves screenshots (run with
//! `-- --test-threads=1`, see `ui.rs`).

use std::cell::Cell;
use std::rc::Rc;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use nodalia_launcher_core::protocol::{Backend, Capabilities, Command, Event, JobPhase, LatestRelease, Source};
use nodalia_launcher_core::release::{Asset, Release};
use nodalia_launcher_core::status::InstallSource;
use nodalia_launcher_core::{Arch, Installed, Os, Platform, SUITE, version};
use nodalia_launcher_ui_egui::settings::ViewMode;
use nodalia_launcher_ui_egui::{Host, LauncherUi, Settings};

const NOW: i64 = 1_791_500_000;

struct Fake {
    events: Vec<Event>,
    clock: Rc<Cell<i64>>,
}

impl Backend for Fake {
    fn send(&mut self, _command: Command) {}
    fn poll(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities { manage_apps: true, reveal_label: "Show in Finder", self_update: true, desktop_shortcuts: false }
    }
    fn platform(&self) -> Option<Platform> {
        Some(Platform { os: Os::MacOs, arch: Arch::Arm64 })
    }
    fn now(&self) -> i64 {
        self.clock.get()
    }
}

struct NoHost;
impl Host for NoHost {}

fn release(id: &str, v: &str, at: i64) -> Release {
    let name = format!("{id}-{v}-macos-universal.dmg");
    Release {
        tag: format!("v{v}"),
        version: version::parse(v),
        name: format!("v{v}"),
        published_at: Some(at),
        html_url: format!("https://github.com/getnodalia/{id}/releases/tag/v{v}"),
        notes: String::new(),
        prerelease: false,
        assets: vec![Asset {
            name: name.clone(),
            size: 150 << 20,
            url: format!("https://github.com/getnodalia/{id}/releases/download/v{v}/{name}"),
            sha256: None,
        }],
    }
}

fn events() -> Vec<Event> {
    let mut ev = Vec::new();
    for (i, app) in SUITE.iter().enumerate() {
        let latest = LatestRelease::Found(release(app.id, "0.5.0", NOW - 40 * 86_400 - i as i64 * 600));
        ev.push(Event::Latest { app: app.id.into(), latest });
        let installed = matches!(app.id, "lienzo" | "luz").then(|| Installed {
            version: version::parse(if app.id == "lienzo" { "0.4.1" } else { "0.5.0" }),
            source: InstallSource::MacApp,
            location: format!("/Applications/{}.app", app.name),
            package: None,
            externally_managed: false,
            origin: None,
            installation: None,
        });
        ev.push(Event::Detected { app: app.id.into(), installed });
    }
    ev.push(Event::Progress { app: "toma".into(), phase: JobPhase::Verifying });
    ev.push(Event::CheckFinished { at: NOW - 180, source: Source::GitHubApi, rate_limited_until: None });
    // A backend message, translated through its `@msg` template where it's shown.
    ev.push(Event::JobFinished { app: "luz".into(), result: Ok("Luz updated to 0.5.0".into()) });
    ev
}

fn harness(view: ViewMode) -> Harness<'static, Option<LauncherUi>> {
    harness_wide(view, 1180.0)
}

fn harness_wide(view: ViewMode, width: f32) -> Harness<'static, Option<LauncherUi>> {
    nodalia_launcher_ui_egui::i18n::set_test_lang(nodalia_launcher_ui_egui::i18n::Lang::EN);
    let mut backend = Some(Fake { events: events(), clock: Rc::new(Cell::new(NOW)) });
    let settings =
        Settings { view, notify: false, language: "es".into(), theme: nodalia_launcher_ui_egui::theme::ThemeChoice::Dark, ..Settings::default() };
    Harness::builder().with_size(egui::vec2(width, 900.0)).with_theme(egui::Theme::Dark).build_ui_state(
        move |ui, state: &mut Option<LauncherUi>| {
            if state.is_none()
                && let Some(b) = backend.take()
            {
                *state = Some(LauncherUi::new(ui.ctx(), Box::new(b), settings.clone()));
            }
            if let Some(l) = state.as_mut() {
                l.logic(&ui.ctx().clone(), &mut NoHost);
                l.ui(ui, &mut NoHost);
            }
        },
        None,
    )
}

fn snapshot(h: &mut Harness<'_, Option<LauncherUi>>, name: &str) {
    let Some(dir) = std::env::var_os("NODALIA_LAUNCHER_SNAPSHOTS") else { return };
    let img = h.render().unwrap();
    img.save(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
}

// One test: the UI language is process-wide.
#[test]
fn spanish_ui_translates_labels_dates_and_messages() {
    let mut h = harness(ViewMode::Grid);
    h.run_steps(8);
    snapshot(&mut h, "grid-es-dark");
    // Product names stay in English.
    assert!(h.query_by_label("Launcher").is_none());
    h.get_by_label("Nodalia apps");
    h.get_by_label("Edición de imágenes");
    h.get_by_label("Actualizar a 0.5.0");
    h.get_by_label_contains("Verificando la suma de comprobación…");
    h.get_by_label_contains("Comprobado hace 3 min");
    h.get_by_label("Luz actualizada a 0.5.0");

    let mut table = harness(ViewMode::Table);
    table.run_steps(8);
    snapshot(&mut table, "table-es-dark");
    table.get_by_label("Instalada");
    assert!(table.query_all_by_label_contains("ago. 2026").count() >= 1);
}

#[test]
fn the_app_count_never_hides_under_the_check_button() {
    for width in [820.0, 900.0, 1000.0, 1180.0] {
        let mut h = harness_wide(ViewMode::Grid, width);
        h.run_steps(8);
        h.get_by_label("Aplicaciones instaladas").click();
        h.run_steps(6);
        snapshot(&mut h, &format!("count-{width}"));
        // The heading's count sits in the toolbar row, above the first card: it must clear the check button.
        let check = h.get_by_label("Buscar actualizaciones").rect();
        for count in h.get_all_by_label("2").filter(|n| n.rect().top() < 110.0 && n.rect().left() > 260.0) {
            assert!(!count.rect().intersects(check), "at {width} px the count {:?} is under the check button {check:?}", count.rect());
        }
    }
}
