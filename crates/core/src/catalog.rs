//! The Nodalia apps: bundled data.
//!
//! The list is data (`catalog.toml`, compiled by `build.rs`): [`SUITE`] is the built-in copy.
//!
//! Text here is English, the source the UI translates from: each `tagline` has a catalog row
//! keyed by the app id (`tr_ctx(app.id, app.tagline)` in `ui-egui`).

use crate::platform::Os;

/// The family an app belongs to; the launcher groups and filters by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Suite {
    Office,
    Creator,
    Engineering,
    /// Business apps: team chat, work tracking and the tools to come for customers, resources and finance.
    Enterprise,
    /// Code editors and tools for building software.
    Development,
    /// Everyday apps that belong to none of the work suites.
    Everyday,
}

impl Suite {
    pub const ALL: [Suite; 6] = [Self::Office, Self::Creator, Self::Engineering, Self::Enterprise, Self::Development, Self::Everyday];

    /// English name; the UI translates it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Office => "Office",
            Self::Creator => "Creator",
            Self::Engineering => "Engineering",
            Self::Enterprise => "Enterprise",
            Self::Development => "Development",
            Self::Everyday => "Everyday",
        }
    }
}

/// How far along an app is, as the website's status says it. Never a promise of what comes next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Early versions: they can be downloaded and tried, but features are missing and bugs likely.
    Early,
    /// Published often and used every day.
    Active,
}

/// One app in the suite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuiteApp {
    /// Machine name: repo, binary, package and asset stem (`lienzo`).
    pub id: &'static str,
    /// Display name (`Lámina`).
    pub name: &'static str,
    pub suite: Suite,
    /// What it's for, in a few words (English; the UI translates it by app id).
    pub tagline: &'static str,
    /// The app's accent colour (sRGB), for surfaces: its NDL accent.
    pub color: [u8; 3],
    /// The accent for text on a light background.
    pub ink_light: [u8; 3],
    /// The accent for text on a dark background.
    pub ink_dark: [u8; 3],
    /// GitHub `owner/repo`.
    pub repo: &'static str,
    /// The macOS bundle id, Flatpak id and Linux desktop-file id (`dev.danielmiguelt.Lamina`).
    pub bundle: &'static str,
    /// The `.app` bundle stem on macOS (`Lamina`, `Vinilo Nodalia`).
    pub mac_bundle_name: &'static str,
    /// How far along the app is.
    pub stage: Stage,
    /// The systems it is built for; empty means all of them.
    pub systems: &'static [Os],
}

impl SuiteApp {
    pub fn bundle_id(&self) -> String {
        self.bundle.to_string()
    }

    pub fn releases_url(&self) -> String {
        format!("https://github.com/{}/releases", self.repo)
    }

    pub fn repo_url(&self) -> String {
        format!("https://github.com/{}", self.repo)
    }

    /// The app's page on getnodalia.com.
    pub fn website(&self) -> String {
        format!("{WEBSITE_URL}/{}", self.id)
    }

    /// Whether the launcher installs this app from a `kind` package.
    pub fn installs(&self, _kind: crate::PackageKind) -> bool {
        true
    }

    /// Whether this app is built for the given operating system.
    pub fn runs_on(&self, os: Os) -> bool {
        self.systems.is_empty() || self.systems.contains(&os)
    }

    /// Bundle ids this app may be installed under.
    pub fn bundle_ids(&self) -> impl Iterator<Item = String> + '_ {
        std::iter::once(self.bundle_id())
    }

    /// Asset stems this app's releases use.
    pub fn stems(&self) -> impl Iterator<Item = &'static str> + '_ {
        std::iter::once(self.id)
    }

    /// Display names this app's installers register.
    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        std::iter::once(self.name)
    }

    /// The `.app` bundle stem on macOS.
    pub fn mac_bundle_name(&self) -> &'static str {
        self.mac_bundle_name
    }

    /// Bundle stems a macOS `.app` may carry, release name first.
    pub fn mac_bundle_names(&self) -> impl Iterator<Item = &'static str> + '_ {
        let primary = self.mac_bundle_name;
        std::iter::once(primary).chain(std::iter::once(self.name).filter(move |&n| n != primary))
    }

    pub fn by_id(id: &str) -> Option<&'static SuiteApp> {
        SUITE.iter().find(|a| a.id == id)
    }
}

// The bundled suite, in display order: Office, Creator, Engineering, Enterprise, Development, Everyday.
include!(concat!(env!("OUT_DIR"), "/catalog.rs"));

/// The name every Nodalia installer registers as its publisher (the Windows Installer's
/// `Manufacturer`, a package's `Maintainer`).
pub const PUBLISHER: &str = "Nodalia";

/// The folder under `Program Files` (and the per-user `Programs` folder) that the apps' MSI
/// packages install into, `<folder>\<App>`. A path on disk that the apps' installers fix, not a
/// product name: detection and the default install folder must match it.
pub const MSI_SUITE_FOLDER: &str = "Nodalia";

/// Suite folders earlier releases of some apps installed into, still searched when looking for an
/// installed app (never offered as a default).
pub const MSI_LEGACY_SUITE_FOLDERS: &[&str] = &["ArtCraft"];

/// Nodalia's website.
pub const WEBSITE_URL: &str = "https://getnodalia.com";
/// The GitHub account every Nodalia app's repository lives under. Downloads must come from a
/// repository under it.
pub const GITHUB_OWNER: &str = "getnodalia";
/// Nodalia on GitHub: every app's source.
pub const GITHUB_URL: &str = "https://github.com/getnodalia";
/// Where bugs and ideas about the launcher go.
pub const ISSUES_URL: &str = "https://github.com/getnodalia/nodalia-launcher/issues";
/// Where to support the project.
pub const DONATE_URL: &str = "https://buymeacoffee.com/danielmigueltejedor";

/// Nodalia Launcher itself, described like an app so it can update itself with the same
/// machinery (asset names `nodalia-launcher-<ver>-…`, bundle id `dev.danielmiguelt.NodaliaLauncher`,
/// `Nodalia Launcher.app`). Not part of [`SUITE`].
pub const LAUNCHER: SuiteApp = SuiteApp {
    id: "nodalia-launcher",
    name: "Nodalia Launcher",
    suite: Suite::Everyday,
    tagline: "Installs and updates the Nodalia apps",
    color: [10, 130, 144],
    ink_light: [8, 103, 112],
    ink_dark: [44, 197, 211],
    repo: "getnodalia/nodalia-launcher",
    bundle: "dev.danielmiguelt.NodaliaLauncher",
    mac_bundle_name: "Nodalia Launcher",
    stage: Stage::Early,
    systems: &[],
};

/// The launcher's own repo, checked so it can say when a newer launcher is out.
pub const LAUNCHER_REPO: &str = "getnodalia/nodalia-launcher";
/// The launcher's own asset stem.
pub const LAUNCHER_ID: &str = "nodalia-launcher";

include!(concat!(env!("OUT_DIR"), "/app_icons.rs"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_app_has_its_icon() {
        for app in &SUITE {
            let png = app_icon_png(app.id).unwrap_or_else(|| panic!("no icon for {}", app.id));
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "{} icon isn't a PNG", app.id);
        }
        assert!(app_icon_png("notanapp").is_none());
    }

    #[test]
    fn only_vinilo_is_marked_active() {
        let active: Vec<_> = SUITE.iter().filter(|a| a.stage == Stage::Active).map(|a| a.id).collect();
        assert_eq!(active, ["vinilo"]);
    }

    #[test]
    fn suite_has_twenty_six_apps_with_unique_ids() {
        assert_eq!(SUITE.len(), 26);
        let mut ids: Vec<_> = SUITE.iter().map(|a| a.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), SUITE.len());
        for a in &SUITE {
            assert_eq!(a.repo, format!("getnodalia/{}", a.id));
            assert!(a.bundle.starts_with("dev.danielmiguelt."), "{}", a.id);
            assert!(a.mac_bundle_name.is_ascii(), "{}", a.id);
        }
    }

    #[test]
    fn the_suites_group_the_apps() {
        let in_suite = |suite| SUITE.iter().filter(|a| a.suite == suite).map(|a| a.id).collect::<Vec<_>>();
        assert_eq!(in_suite(Suite::Engineering), ["forja", "torno", "vortia", "circuito", "abaco"]);
        assert_eq!(in_suite(Suite::Enterprise), ["agora", "hito"]);
        assert_eq!(in_suite(Suite::Development), ["codigo"]);
        assert_eq!(in_suite(Suite::Everyday), ["vinilo", "brujula"]);
        assert_eq!(SUITE.iter().filter(|a| a.suite == Suite::Office).count(), 5);
        assert_eq!(SUITE.iter().filter(|a| a.suite == Suite::Creator).count(), 11);
    }

    #[test]
    fn bundle_ids_and_websites() {
        let app = SuiteApp::by_id("lamina").unwrap();
        assert_eq!(app.name, "Lámina");
        assert_eq!(app.bundle_id(), "dev.danielmiguelt.Lamina");
        assert_eq!(app.website(), "https://getnodalia.com/lamina");
        assert_eq!(app.releases_url(), "https://github.com/getnodalia/lamina/releases");
        assert_eq!(LAUNCHER.bundle_id(), "dev.danielmiguelt.NodaliaLauncher");
    }

    #[test]
    fn vinilo_ships_as_the_nodalia_edition_on_mac() {
        let vinilo = SuiteApp::by_id("vinilo").unwrap();
        assert_eq!(vinilo.mac_bundle_name(), "Vinilo Nodalia");
        assert_eq!(vinilo.mac_bundle_names().collect::<Vec<_>>(), ["Vinilo Nodalia", "Vinilo"]);
        assert_eq!(vinilo.bundle_id(), "dev.danielmiguelt.Vinilo");
    }

    #[test]
    fn platform_support_follows_the_catalog() {
        let lienzo = SuiteApp::by_id("lienzo").unwrap();
        assert!([Os::Windows, Os::MacOs, Os::Linux, Os::FreeBsd].iter().all(|os| lienzo.runs_on(*os)));
        let brujula = SuiteApp::by_id("brujula").unwrap();
        assert!(brujula.runs_on(Os::Linux) && !brujula.runs_on(Os::MacOs) && !brujula.runs_on(Os::Windows));
        assert!(!SuiteApp::by_id("vinilo").unwrap().runs_on(Os::Windows));
    }
}

/// Words people type when they know what they need but not the app's name, in English and
/// Spanish. Other products' names appear only here, as search terms: nothing in the UI says an
/// app matches or replaces them. The website keeps the same list (`intents` in nodalia-web).
pub fn search_words(id: &str) -> &'static str {
    match id {
        "lienzo" => "photo editor retouch image paint layers editar fotos retoque imagen pintar capas photoshop gimp",
        "pluma" => "vector illustration logo ilustracion vectorial logotipo illustrator inkscape",
        "luz" => "photography raw develop catalog photos fotografia revelado catalogo lightroom",
        "toma" => "video editor editing timeline editar video montaje premiere davinci",
        "anima" => "animation drawing frame by frame animacion dibujo fotograma",
        "trama" => "interface design prototype mockups diseno de interfaces prototipo maquetas figma",
        "pliego" => "page layout magazine book publishing maquetacion revista libro publicacion indesign",
        "pulso" => "motion graphics effects compositing efectos composicion after effects",
        "relieve" => "3d modeling sculpting materials render textures modelado 3d escultura materiales renderizado texturas blender",
        "onda" => "daw audio music recording mixing midi produccion musical grabar mezclar ableton logic pro tools reaper cubase",
        "orbe" => "game engine video games motor de juegos videojuegos godot unity 2d 3d",
        "letra" => "word processor documents letters writing procesador de textos documentos escribir cartas word docx",
        "celdas" => "spreadsheet tables formulas hoja de calculo tablas excel xlsx",
        "lamina" => "presentations slides presentaciones diapositivas powerpoint pptx keynote",
        "papel" => "pdf sign forms firmar documentos formularios acrobat",
        "torno" => "3d modeling cad mechanical parts modelado piezas mecanicas fusion inventor solidworks",
        "forja" => "2d drafting technical drawing plans dibujo tecnico planos autocad dwg dxf",
        "vortia" => "fluid simulation cfd aerodynamics simulacion fluidos aerodinamica fem structures ansys",
        "circuito" => "electronics schematics pcb spice circuit simulation electronica esquemas circuitos kicad",
        "abaco" => "mathematics matlab simulink scripts numerical computing calculo matematicas",
        "agora" => "team chat messaging encrypted chat equipo mensajeria cifrada slack teams",
        "hito" => "project management tasks planning gestion de proyectos tareas planificacion jira asana",
        "codigo" => "code editor ide programming programar editor de codigo vscode",
        "vinilo" => "music player apple music musica reproductor",
        "buzon" => "email mail client correo gmail outlook thunderbird",
        "brujula" => "web browser internet navegador",
        _ => "",
    }
}

/// Whether `needle` (already lower-cased and accent-free) names something `id` is for: a search
/// word it starts, or a phrase the words contain. A single letter never matches a word's middle.
pub fn matches_search_words(id: &str, needle: &str) -> bool {
    let words = search_words(id);
    if needle.contains(' ') { words.contains(needle) } else { words.split(' ').any(|w| w.starts_with(needle)) }
}

#[cfg(test)]
mod search_words_tests {
    use super::*;

    fn finds(term: &str) -> Vec<&'static str> {
        SUITE.iter().filter(|a| search_words(a.id).split(' ').any(|w| w == term)).map(|a| a.id).collect()
    }

    #[test]
    fn other_products_lead_to_the_matching_app() {
        for (term, id) in [
            ("photoshop", "lienzo"),
            ("autocad", "forja"),
            ("matlab", "abaco"),
            ("blender", "relieve"),
            ("reaper", "onda"),
            ("excel", "celdas"),
            ("cfd", "vortia"),
            ("jira", "hito"),
            ("fusion", "torno"),
        ] {
            assert_eq!(finds(term), [id], "{term}");
        }
    }

    #[test]
    fn matching_is_by_word_start_or_phrase() {
        assert!(matches_search_words("lienzo", "photo"));
        assert!(matches_search_words("torno", "3d mod"));
        assert!(!matches_search_words("forja", "cad"), "autocad is matched by its start, not its middle");
        assert!(matches_search_words("forja", "autocad"));
    }

    #[test]
    fn every_catalog_app_has_search_words() {
        for app in SUITE {
            assert!(!search_words(app.id).is_empty(), "{} has no search words", app.id);
        }
    }

    #[test]
    fn words_are_lowercase_and_accent_free_so_they_fold_like_the_query() {
        for app in SUITE {
            let w = search_words(app.id);
            assert_eq!(w, w.to_lowercase());
            assert!(w.is_ascii(), "{}", app.id);
        }
    }
}
