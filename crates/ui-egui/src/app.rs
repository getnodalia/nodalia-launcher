//! [`LauncherUi`]: state, event handling and the page layout.

use std::rc::Rc;
use std::time::Duration;

use nodalia_launcher_core::protocol::{
    Backend, BackendOptions, CANCELLED, Capabilities, Command, Event, INSTALL_CANCELLED, JobPhase, LatestRelease, PAUSED, Source,
};
use nodalia_launcher_core::release::Release;
use nodalia_launcher_core::{Arch, PackageKind, Platform};

use crate::i18n::set_current;
use crate::model::AppEntry;
use crate::motion;
use crate::settings::{Filter, Settings, ViewMode};
use crate::theme::{self, Tokens};

/// Who draws the window's title bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TitleBar {
    /// Nothing to draw: the OS draws one, or there's no window (the web build).
    #[default]
    Native,
    /// The window has no OS title bar: the header is the title bar (drag it to move the window,
    /// double-click to maximize), with minimize, maximize and close at its right end, and the
    /// window's edges resize it.
    Custom,
    /// macOS: the header runs under a transparent title bar, with the traffic lights at its left.
    MacOs,
}

/// What only the shell can do. Every method has a do-nothing default (the web build).
pub trait Host {
    /// Who draws the title bar.
    fn title_bar(&self) -> TitleBar {
        TitleBar::Native
    }
    /// Shows a system notification.
    fn notify(&mut self, _title: &str, _body: &str) {}
    /// A tray (menu bar) icon exists, so closing the window can keep the launcher running.
    fn has_tray(&self) -> bool {
        false
    }
    /// The OS has desktops (macOS Spaces) the window can be shown on, so the "show on the current
    /// desktop" setting applies.
    fn has_desktops(&self) -> bool {
        false
    }
    /// `Some(enabled)` where starting at login is supported.
    fn login_item(&self) -> Option<bool> {
        None
    }
    fn set_login_item(&mut self, _on: bool) -> Result<(), String> {
        Err("not supported here".into())
    }
    /// The OS asks for fewer animations (Windows' "Animation effects" switched off, macOS'
    /// "Reduce motion"). Asked about once a second while the window draws, so it must be quick.
    fn reduce_motion(&self) -> bool {
        false
    }
    fn pick_folder(&mut self, _initial: Option<&str>) -> Option<String> {
        None
    }
    /// The folder a new install of this format goes inside when the person hasn't chosen one, so
    /// the install-folder field can show that folder instead of only saying "System default".
    /// `arch` is the package's architecture when the release names one. `None` when this host
    /// has no single answer (the web build; formats the system manages).
    fn default_install_folder(&mut self, _kind: PackageKind, _arch: Option<Arch>) -> Option<String> {
        None
    }
    /// Quit the launcher for real (not just hide to the tray).
    fn quit(&mut self) {}
}

pub(crate) struct Toast {
    pub text: String,
    pub error: bool,
    pub until: f64,
}

/// One user action collected while a UI pass draws, sent once when the pass finishes.
///
/// egui 0.37 may run `App::ui` (and therefore `LauncherUi::ui`) several times for one visible
/// frame after `request_discard`. Keeping the side effect out of the widget handler and comparing
/// it with what this frame already sent makes the same click idempotent across those passes, while
/// a new click in the next frame is still delivered.
///
/// The payload is not a widget identity: two different controls in one pass may legitimately ask
/// for the same command (for example the update button on a card and the launcher-update banner).
/// The queue is drained in draw order and equal actions are counted, so a repeated pass can only
/// repeat the actions it already produced, never collapse two distinct intents into one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum UiAction {
    Command(Command),
    /// [`Command::Launch`] with the app's launch flags, plus one launch-count increment.
    Launch(String),
    /// Re-run the manual update check, clearing the auto-update back-off.
    CheckNow,
    /// A message a UI interaction asked to show.
    Toast {
        text: String,
        error: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Dialog {
    Notes(String),
    ConfirmUninstall(String),
    UnlockVersion {
        app: String,
        tag: String,
    },
    Install {
        app: String,
        folder: String,
    },
    Replace {
        app: String,
        path: String,
    },
    Settings,
    LauncherUpdate(nodalia_launcher_core::Release),
    Versions(String),
    LaunchFlags {
        app: String,
        flags: String,
    },
    About,
    Shortcuts,
    /// The command palette: what was typed and which result is highlighted.
    Palette {
        query: String,
        selected: usize,
    },
}

impl Dialog {
    /// What sets this dialog apart from the others, for egui's memory: each one keeps its own
    /// size there, so a small prompt never opens at the height of the last dialog shown (#88).
    pub(crate) fn key(&self) -> (&'static str, &str) {
        match self {
            Dialog::Notes(id) => ("notes", id),
            Dialog::ConfirmUninstall(id) => ("uninstall", id),
            Dialog::UnlockVersion { app, .. } => ("unlock-version", app),
            Dialog::Install { app, .. } => ("install", app),
            Dialog::Replace { app, .. } => ("replace", app),
            Dialog::Settings => ("settings", ""),
            Dialog::LauncherUpdate(r) => ("launcher-update", &r.tag),
            Dialog::Versions(id) => ("versions", id),
            Dialog::LaunchFlags { app, .. } => ("launch-flags", app),
            Dialog::About => ("about", ""),
            Dialog::Shortcuts => ("shortcuts", ""),
            Dialog::Palette { .. } => ("palette", ""),
        }
    }
}

pub struct LauncherUi {
    pub(crate) backend: Box<dyn Backend>,
    pub settings: Settings,
    pub(crate) entries: Vec<Rc<AppEntry>>,
    pub(crate) controls: crate::nodui::Controls,
    pub(crate) excerpts: std::collections::HashMap<&'static str, (crate::i18n::Lang, String)>,
    pub(crate) catalog: crate::catalog::Catalog,
    pub(crate) caps: Capabilities,
    pub(crate) platform: Option<Platform>,
    pub(crate) checking: bool,
    pub(crate) last_source: Option<Source>,
    pub(crate) rate_limited_until: Option<i64>,
    pub(crate) launcher_update: Option<Release>,
    pub(crate) version_lists: std::collections::HashMap<String, Result<Vec<Release>, String>>,
    pub(crate) version_requests: std::collections::HashSet<String>,
    /// While the Choose version dialog is open: its app and the choice it had before, put back
    /// unless the dialog's Install keeps the new one.
    pub(crate) version_before: Option<(String, nodalia_launcher_core::protocol::VersionTrack)>,
    /// The launcher's own update, while it downloads and installs.
    pub(crate) launcher_job: Option<nodalia_launcher_core::protocol::JobPhase>,
    /// The new launcher is in place: quit so it can start.
    restart_requested: bool,
    pub(crate) search: String,
    /// The suite the side bar narrows the list to; `None` for every app. Not saved: a launch starts on all apps.
    pub(crate) suite: Option<nodalia_launcher_core::Suite>,
    pub(crate) toasts: Vec<Toast>,
    pub(crate) dialog: Option<Dialog>,
    /// Release-note text scale for this session, independent of the main UI zoom.
    pub(crate) notes_zoom: f32,
    /// Space kept clear above a card or dialog where the OS draws window controls over the content.
    pub(crate) top_inset: f32,
    /// The pane right of the side bar and below the header, where full pages (an app's, Settings) go.
    pub(crate) page_rect: egui::Rect,
    pub(crate) settings_section: crate::settings_dialog::Section,
    /// A section the list asked Settings to scroll to.
    pub(crate) settings_jump: Option<crate::settings_dialog::Section>,
    /// The app whose details drawer is open (or closing: see `detail_shown`).
    pub(crate) detail: Option<String>,
    /// Whether the Discover page is showing instead of a list.
    pub(crate) home: bool,
    /// Whether the What's new page is showing instead of a list.
    pub(crate) news: bool,
    /// Whether the Accounts page is showing instead of a list.
    pub(crate) accounts: bool,
    pub(crate) accounts_state: crate::accounts::Page,
    /// The app the drawer is drawn for: it outlives `detail` while the drawer slides out.
    pub(crate) detail_shown: Option<String>,
    /// Which screenshot the drawer shows.
    pub(crate) detail_shot: usize,
    /// The screenshot is enlarged over the whole window.
    pub(crate) detail_zoom: bool,
    /// The theme the drawer's pictures were asked for (dark or light): when the theme changes under an
    /// open drawer, the other versions are asked for.
    pub(crate) detail_dark: bool,
    /// The details pictures the backend has sent (or been asked for), by app and picture file stem.
    pub(crate) pictures: std::collections::HashMap<(String, String), crate::details::Picture>,
    started: bool,
    applied_theme: Option<theme::ThemeChoice>,
    /// The OS asks for fewer animations: what the host last said, and the context's time to ask
    /// it again at.
    pub(crate) reduce_motion: bool,
    motion_recheck: f64,
    /// What the context's styles were last set for.
    applied_motion: Option<bool>,
    /// Fonts registered with `set_fonts` only exist from the next frame on; drawing with the named
    /// weights before then would abort.
    fonts_ready: bool,
    /// The CJK language whose system font is installed, if any.
    /// Set when such a language comes into use, then kept for the session.
    pub(crate) cjk_font: Option<crate::i18n::Lang>,
    sent_options: Option<BackendOptions>,
    /// The apps on screen in their order, as last told to the backend (queued downloads go in it).
    sent_order: Vec<&'static str>,
    /// Unix seconds of the last look at what's installed (startup counts).
    last_detect: i64,
    /// Whether the window had focus last frame, to re-check when the user comes back to it.
    was_focused: bool,
    /// Versions of apps or the launcher already queued for auto-update during this session,
    /// preventing repeated install loops if an update fails or is in progress.
    window_minute: i64,
    pub(crate) auto_update_attempted: std::collections::BTreeSet<(String, String)>,
    /// Apps whose updates are running because the person closed the launcher with "Update when I
    /// close" on; the launcher quits when this empties. Empty while nothing is held.
    quit_waiting: std::collections::BTreeSet<String>,
    /// Closing is waiting on those updates.
    quit_held: bool,
    /// They are done: the close that follows goes through.
    quit_release: bool,
    /// UI actions drawn in this pass, not sent yet.
    pending: Vec<UiAction>,
    /// The `egui::Context::cumulative_frame_nr` those actions belong to.
    frame: Option<u64>,
    /// UI actions this visible frame has already sent, so a discarded pass cannot repeat them.
    flushed: Vec<UiAction>,
    /// Toasts created from logic (which may run with an old input time) or the UI. Their expiry is
    /// fixed when the next `ui` pass actually shows them.
    pending_toasts: Vec<(String, bool)>,
    /// While the user drags a pin handle: dragged catalog id and the pinned order at drag start
    /// (so Escape can restore it after live mid-drag reorders).
    pub(crate) pin_dragging: Option<(String, Vec<String>)>,
    /// The window's decorations as last sent to the viewport (Linux's window-controls setting).
    applied_decorations: Option<bool>,
    /// The header menu asked to quit; the next pass tells the host.
    pub(crate) quit_requested: bool,
}

/// The language to draw in: the preference, or English where it needs a CJK font the system
/// doesn't have (Settings says so), rather than boxes for every character. The only place the
/// CJK font gets loaded: when such a language is selected, or Auto resolves to it.
pub(crate) fn effective_lang(pref: &str) -> crate::i18n::Lang {
    let lang = crate::i18n::Lang::from_pref(pref);
    if lang.needs_cjk_font() && !theme::cjk_font_available(lang) { crate::i18n::Lang::EN } else { lang }
}

/// The language this frame may draw: a CJK preference only once its own face is installed in the
/// context, never merely because the system has one. Callers draw with the result, so a language
/// whose font becomes active only next pass cannot ask this pass for a missing glyph.
pub(crate) fn drawable_lang(pref: &str, installed: Option<crate::i18n::Lang>) -> crate::i18n::Lang {
    let lang = crate::i18n::Lang::from_pref(pref);
    if lang.needs_cjk_font() && installed != Some(lang) { crate::i18n::Lang::EN } else { lang }
}

/// How often to look again at what's installed, to notice apps installed or removed outside
/// the launcher. A detection pass lists packages and reads a few files: cheap, but not free.
const RESCAN_EVERY: i64 = 5 * 60;
/// Coming back to the window re-checks, but not more often than this.
const RESCAN_ON_FOCUS_AFTER: i64 = 30;

/// A periodic update check is due `every` seconds after the last one. The saved time is
/// hostile (an edited `app.ron`, a clock that ran fast and was later corrected): a time in
/// the future or a corrupted `i64::MIN` never postpones the check (#774).
fn update_check_due(last: Option<i64>, now: i64, every: i64) -> bool {
    last.is_none_or(|t| t > now || now.saturating_sub(t) >= every)
}

/// Lower-cases `text` and drops the accents of the Latin letters the app names and search terms
/// use, so Ágora sorts under A and "agora" finds it.
pub(crate) fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

impl LauncherUi {
    /// Builds the UI shell around `backend`: installs the bundled fonts and an available system
    /// CJK face when the effective language needs it, plus image loaders; snapshots capabilities and
    /// platform, and migrates the settings in memory. It does not save the migrated settings or
    /// send `Configure`; [`Self::logic`] sends the configuration and the shell owns persistence.
    /// `fonts_ready` starts false, so the first `ui` pass is a gate that draws nothing and flushes
    /// any action queued before it.
    pub fn new(ctx: &egui::Context, backend: Box<dyn Backend>, settings: Settings) -> Self {
        let lang = effective_lang(&settings.language);
        let cjk_font = lang.needs_cjk_font().then_some(lang);
        theme::install_fonts(ctx, cjk_font);
        egui_extras::install_image_loaders(ctx);
        let caps = backend.capabilities();
        let platform = backend.platform();
        let mut settings = settings;
        settings.migrate();
        Self {
            backend,
            settings,
            entries: nodalia_launcher_core::catalog::SUITE
                .iter()
                .filter(|a| platform.is_none_or(|p| a.runs_on(p.os)))
                .map(AppEntry::new)
                .map(Rc::new)
                .collect(),
            controls: Default::default(),
            excerpts: Default::default(),
            catalog: crate::catalog::Catalog::new(),
            caps,
            platform,
            checking: false,
            last_source: None,
            rate_limited_until: None,
            launcher_update: None,
            version_lists: std::collections::HashMap::new(),
            version_requests: std::collections::HashSet::new(),
            version_before: None,
            launcher_job: None,
            restart_requested: false,
            search: String::new(),
            suite: None,
            toasts: Vec::new(),
            dialog: None,
            notes_zoom: 1.0,
            top_inset: 0.0,
            page_rect: egui::Rect::NOTHING,
            settings_section: crate::settings_dialog::Section::default(),
            settings_jump: None,
            detail: None,
            home: false,
            news: false,
            accounts: false,
            accounts_state: Default::default(),
            detail_shown: None,
            detail_shot: 0,
            detail_zoom: false,
            detail_dark: false,
            pictures: std::collections::HashMap::new(),
            started: false,
            applied_theme: None,
            reduce_motion: false,
            motion_recheck: 0.0,
            applied_motion: None,
            fonts_ready: false,
            cjk_font,
            sent_options: None,
            sent_order: Vec::new(),
            last_detect: 0,
            was_focused: true,
            window_minute: 0,
            auto_update_attempted: std::collections::BTreeSet::new(),
            quit_waiting: std::collections::BTreeSet::new(),
            quit_held: false,
            quit_release: false,
            pending: Vec::new(),
            frame: None,
            flushed: Vec::new(),
            pending_toasts: Vec::new(),
            pin_dragging: None,
            applied_decorations: None,
            quit_requested: false,
        }
    }

    /// Moves the UI to another window's context: fonts, image loaders, the theme and the animation
    /// timings belong to a context, and toasts and the next look at the OS's animation setting are
    /// timed on its clock.
    pub fn attach(&mut self, ctx: &egui::Context) {
        theme::install_fonts(ctx, self.cjk_font);
        egui_extras::install_image_loaders(ctx);
        #[cfg(target_os = "linux")]
        crate::icons::load_nodalix_icons(ctx);
        self.fonts_ready = false;
        self.applied_theme = None;
        self.applied_motion = None;
        self.applied_decorations = None;
        self.motion_recheck = 0.0;
        self.toasts.clear();
        // Actions belong to the old context's frame; messages waiting to be shown do not.
        self.pending.clear();
        self.frame = None;
        self.flushed.clear();
    }

    /// Input on its way to egui (the shell's `raw_input_hook`): with fewer animations asked for,
    /// a mouse wheel scrolls at once instead of gliding.
    pub fn raw_input(&self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.reduce_motion {
            motion::unsmooth_wheel(ctx, raw);
        }
    }

    /// Installed apps with an update waiting (the tray shows the count). Hidden apps are left out,
    /// so the badge matches the Updates list.
    pub fn update_count(&self) -> usize {
        self.count(Filter::Updates)
    }

    /// Something is downloading or installing, the launcher's own update included: quitting now
    /// would cut it short.
    pub fn busy(&self) -> bool {
        self.launcher_job.is_some() || self.entries.iter().any(|e| e.job.is_some())
    }

    /// Closing is waiting for updates to finish (the footer says so).
    pub fn closing_for_updates(&self) -> bool {
        self.quit_held
    }

    /// Asked when the launcher is about to quit for real. With "Update when I close" on and
    /// updates waiting, it starts them and answers `true`: the shell cancels the close, and the
    /// launcher quits by itself once they are done. Closing again while it waits quits at once.
    pub fn hold_quit(&mut self) -> bool {
        if self.quit_release {
            return false;
        }
        if self.quit_held {
            self.quit_held = false;
            self.quit_waiting.clear();
            return false;
        }
        if !self.settings.update_on_close || !self.caps.manage_apps {
            return false;
        }
        let ids = self.queue_updates(true, false);
        if ids.is_empty() {
            return false;
        }
        self.quit_waiting = ids.into_iter().collect();
        self.quit_held = true;
        true
    }

    /// Looks for updates now (the tray's "Check for Updates").
    pub fn check_now(&mut self) {
        self.auto_update_attempted.clear();
        self.backend.send(Command::CheckForUpdates { force: true });
        self.backend.send(Command::Detect);
        self.last_detect = self.backend.now();
    }

    pub(crate) fn send(&mut self, command: Command) {
        self.backend.send(command);
    }

    /// The toolbar's check button. The side effects run once, when the pass flushes.
    pub(crate) fn check_now_from_ui(&mut self) {
        self.act(UiAction::CheckNow);
    }

    /// Queues one user action. Distinct controls may queue equal payloads in the same pass; the
    /// per-frame duplicate check happens in [`Self::flush_actions`] when the draw order is known.
    pub(crate) fn act(&mut self, action: UiAction) {
        self.pending.push(action);
    }

    /// Queues a backend command at this pass's action boundary. [`Self::flush_actions`] delivers it
    /// once per visible frame; equal commands queued by distinct controls in one pass are separate
    /// intents and are both kept.
    pub(crate) fn act_command(&mut self, command: Command) {
        self.act(UiAction::Command(command));
    }

    /// Starts a visible frame: only a completed `run_ui` advances the frame number, so all discarded
    /// passes of one frame share a `flushed` list.
    fn begin_ui_frame(&mut self, ctx: &egui::Context) {
        let frame = ctx.cumulative_frame_nr();
        if self.frame != Some(frame) {
            self.frame = Some(frame);
            self.flushed.clear();
        }
    }

    /// Sends the actions collected by this pass, exactly once per visible frame.
    ///
    /// Actions are compared by their `rank` among equal actions in this pass: the first Install in
    /// a pass is the first Install that frame, the second is the second. A re-run pass produces the
    /// same ranks in the same draw order, so anything at or below the number already sent is a
    /// repeat; a genuinely new second intent of the same kind still gets its own rank and is sent.
    fn flush_actions(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        for (index, action) in pending.iter().enumerate() {
            let rank = pending[..index].iter().filter(|earlier| *earlier == action).count();
            let already_sent = self.flushed.iter().filter(|sent| *sent == action).count();
            if rank < already_sent {
                // This action belongs to an earlier pass of the same visible frame.
                continue;
            }
            match action {
                UiAction::Command(command) => self.backend.send(command.clone()),
                UiAction::Launch(id) => {
                    let flags = self.settings.launch_flags.get(id).map_or("", String::as_str);
                    // The dialog only saves flags that split, but the settings file can be edited by hand.
                    let Ok(args) = nodalia_launcher_core::args::split(flags) else {
                        let name = self.entry(id).map_or(id.as_str(), |e| e.app.name).to_string();
                        let text = crate::i18n::fmt(tl!("{name} wasn't opened: a quote in its launch options isn't closed."), &[("name", &name)]);
                        self.queue_toast(text, true);
                        self.flushed.push(action.clone());
                        continue;
                    };
                    let opened = self.settings.launches.entry(id.clone()).or_insert(0);
                    *opened = opened.saturating_add(1);
                    self.backend.send(Command::Launch { app: id.clone(), args });
                }
                UiAction::CheckNow => {
                    self.auto_update_attempted.clear();
                    self.backend.send(Command::CheckForUpdates { force: true });
                    self.backend.send(Command::Detect);
                    self.last_detect = self.backend.now();
                }
                UiAction::Toast { text, error } => self.queue_toast(text.clone(), *error),
            }
            self.flushed.push(action.clone());
        }
    }

    /// Queues a message for the next pass that can actually draw. Its age is deliberately not
    /// part of the queue: a job that finished while the window was hidden is still news when the
    /// window first opens, so the countdown starts on display (see [`Self::draw_toasts`]).
    fn queue_toast(&mut self, text: String, error: bool) {
        self.pending_toasts.push((text, error));
        if self.pending_toasts.len() > 4 {
            self.pending_toasts.remove(0);
        }
    }

    /// Queues a programmatic message made outside the UI action boundary (logic, tray work). It is
    /// shown by the next pass that can draw, and its expiry starts then; a UI interaction must use
    /// [`Self::toast_from_ui`] so a discarded pass cannot queue it twice.
    pub(crate) fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.queue_toast(text.into(), error);
    }

    /// A toast caused by a UI interaction: guarded by the same per-frame action boundary as
    /// installs and launches, so a discarded pass cannot show it twice.
    pub(crate) fn toast_from_ui(&mut self, text: impl Into<String>, error: bool) {
        self.act(UiAction::Toast { text: text.into(), error });
    }

    pub(crate) fn entry(&self, id: &str) -> Option<&AppEntry> {
        self.entries.iter().find(|e| e.app.id == id).map(Rc::as_ref)
    }

    /// A frame can hold the entry while issuing an action, without copying the release and all its assets.
    pub(crate) fn snapshot(&self, id: &str) -> Option<Rc<AppEntry>> {
        self.entries.iter().find(|e| e.app.id == id).cloned()
    }

    fn entry_mut(&mut self, id: &str) -> Option<&mut AppEntry> {
        self.entries.iter_mut().find(|e| e.app.id == id).map(Rc::make_mut)
    }

    /// Sends the backend the settings it needs and, when it changed, the order of the apps on
    /// screen. Runs every frame; only changes are sent.
    pub(crate) fn configure(&mut self) {
        let s = &self.settings;
        if !self.sent_options.as_ref().is_some_and(|o| {
            o.kinds == s.preferred_kinds
                && o.prereleases == s.prereleases
                && o.versions == s.versions
                && o.launcher_version == s.launcher_version
                && o.simultaneous_downloads == s.simultaneous_downloads
                && o.install_locations == s.install_locations
        }) {
            let options = BackendOptions {
                kinds: self.settings.preferred_kinds.clone(),
                prereleases: self.settings.prereleases,
                versions: self.settings.versions.clone(),
                launcher_version: self.settings.launcher_version.clone(),
                simultaneous_downloads: self.settings.simultaneous_downloads,
                install_locations: self.settings.install_locations.clone(),
            };

            self.backend.send(Command::Configure(options.clone()));
            self.sent_options = Some(options);
        }
        // Only the apps on screen: the backend puts any other app after them, in suite order.
        let order = self.visible_order();
        if order.as_ref() != &self.sent_order {
            self.backend.send(Command::DownloadOrder(order.iter().map(|id| id.to_string()).collect()));
            self.sent_order = order.as_ref().clone();
        }
    }

    pub(crate) fn custom_install_folders(&self) -> bool {
        self.caps.manage_apps
            && self.platform.is_some_and(|p| {
                matches!(p.os, nodalia_launcher_core::Os::Windows | nodalia_launcher_core::Os::MacOs | nodalia_launcher_core::Os::Linux)
            })
            && !crate::settings::is_flatpak_sandbox()
    }

    pub(crate) fn request_versions(&mut self, id: &str) {
        if !self.version_lists.contains_key(id) && self.version_requests.insert(id.to_string()) {
            self.act_command(Command::ListVersions { app: id.to_string() });
        }
    }

    pub(crate) fn open_versions(&mut self, id: &str) {
        self.version_lists.remove(id);
        self.version_requests.remove(id);
        self.version_before = Some((id.to_string(), self.settings.versions.get(id).cloned().unwrap_or_default()));
        self.dialog = Some(Dialog::Versions(id.to_string()));
        self.request_versions(id);
    }

    /// Asks to install `id`. On a host that supports custom folders and for an app that is not
    /// installed, it opens the folder dialog and sends nothing until that is confirmed; otherwise
    /// it queues `Install` immediately, including for an already installed app (update/reinstall).
    pub(crate) fn install_app(&mut self, id: &str) {
        if !self.custom_install_folders() || self.entry(id).is_some_and(|e| e.installed.is_some()) {
            self.act_command(Command::Install { app: id.to_string() });
            return;
        }
        self.dialog =
            Some(Dialog::Install { app: id.to_string(), folder: self.settings.install_locations.per_app.get(id).cloned().unwrap_or_default() });
    }

    /// Non-drawing work: runs every frame and also while the window is hidden in the tray.
    pub fn logic(&mut self, ctx: &egui::Context, host: &mut dyn Host) {
        // Messages made here (toasts, alerts) are drawn later, so use the language the UI can
        // actually show: English where the system has no CJK face for the preference.
        set_current(effective_lang(&self.settings.language));
        self.configure();
        // A kept version's card notes a newer release; that needs the app's published list.
        self.request_pinned_lists();
        if !self.started {
            self.started = true;
            self.backend.send(Command::CheckForUpdates { force: false });
        }
        let now = self.backend.now();
        if self.last_detect == 0 {
            // The backend looks once at startup by itself.
            self.last_detect = now;
        }
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        let came_back = focused && !self.was_focused && now.saturating_sub(self.last_detect) >= RESCAN_ON_FOCUS_AFTER;
        self.was_focused = focused;
        if came_back || now.saturating_sub(self.last_detect) >= RESCAN_EVERY {
            self.last_detect = now;
            self.backend.send(Command::Detect);
        }
        if let Some(every) = self.settings.check_every.seconds()
            && !self.checking
            && update_check_due(self.settings.last_check, now, every)
        {
            self.backend.send(Command::CheckForUpdates { force: false });
        }
        let mut changed = false;
        for event in self.backend.poll() {
            changed |= self.handle(event);
        }
        if changed {
            self.announce_updates(host);
            if self.settings.auto_update {
                self.trigger_auto_updates();
            }
        }
        // A window that opens later starts what was held back; already queued versions are skipped.
        if self.settings.auto_update && self.settings.update_window.is_some() && self.window_minute != now / 60 {
            self.window_minute = now / 60;
            self.trigger_auto_updates();
        }
        if self.quit_held && self.quit_waiting.is_empty() {
            self.quit_held = false;
            self.quit_release = true;
            host.quit();
        }
        if self.restart_requested {
            // The helper is waiting for this process to exit before it starts the new launcher.
            self.restart_requested = false;
            host.quit();
        }
        // Wake up now and then for scheduled checks, even in the tray.
        ctx.request_repaint_after(Duration::from_secs(60));
    }

    /// Returns whether app state changed.
    fn handle(&mut self, event: Event) -> bool {
        // Only these events change visibility, order or status. LauncherUpdate can refresh capabilities.
        if matches!(event, Event::Latest { .. } | Event::Detected { .. } | Event::Installable { .. } | Event::LauncherUpdate(_)) {
            self.catalog.invalidate();
        }
        match event {
            Event::Latest { app, latest } => {
                self.on_latest(app, latest);
                true
            }
            Event::Versions { app, result } => {
                self.version_requests.remove(&app);
                self.version_lists.insert(app, result);
                false
            }
            Event::Screenshot { app, key, result } => {
                self.pictures.insert((app, key), crate::details::Picture::from_result(result));
                true
            }
            Event::Detected { app, installed } => {
                self.record_change(&app, installed.as_ref());
                if let Some(e) = self.entry_mut(&app) {
                    if installed.is_none() {
                        e.disk = None;
                    }
                    e.installed = installed;
                    e.detected = true;
                }
                true
            }
            Event::DiskUse { app, bytes } => {
                if let Some(e) = self.entry_mut(&app) {
                    e.disk = bytes;
                }
                true
            }
            Event::Progress { app, phase } => {
                self.on_progress(app, phase);
                false
            }
            Event::LauncherRestarting => {
                self.restart_requested = true;
                false
            }
            Event::Paused { app, download } => {
                if let Some(e) = self.entry_mut(&app) {
                    e.paused = download;
                }
                false
            }
            Event::ReadyToInstall { app, ready } => {
                if let Some(e) = self.entry_mut(&app) {
                    e.ready = ready;
                }
                false
            }
            // Can turn an update on or off, so updates are announced (or started) again.
            Event::Installable { app, installable } => {
                if let Some(e) = self.entry_mut(&app) {
                    e.installable = Some(installable);
                }
                true
            }
            Event::Occupied { app, path } => {
                self.dialog = Some(Dialog::Replace { app, path });
                false
            }
            Event::JobFinished { app, result } => {
                self.on_job_finished(app, result);
                true
            }
            Event::Notice { result, .. } => {
                self.on_notice(result);
                true
            }
            Event::LauncherUpdate(r) => self.on_launcher_update(r),
            Event::CheckStarted => {
                self.checking = true;
                false
            }
            Event::CheckFinished { at, source, rate_limited_until } => {
                self.checking = false;
                self.settings.last_check = Some(at);
                self.last_source = Some(source);
                self.rate_limited_until = rate_limited_until;
                true
            }
        }
    }

    // A failed check keeps the release we already know about (and where it came from).
    fn on_latest(&mut self, app: String, latest: LatestRelease) {
        if let Some(e) = self.entry_mut(&app)
            && !(matches!(latest, LatestRelease::Failed(_)) && matches!(e.latest, Some(LatestRelease::Found(_))))
        {
            e.latest = Some(latest);
            self.excerpts.remove(app.as_str());
        }
    }

    // Routes a job phase to the launcher's own slot or to the app card it belongs to.
    fn on_progress(&mut self, app: String, phase: JobPhase) {
        if app == nodalia_launcher_core::catalog::LAUNCHER_ID {
            self.launcher_job = Some(phase);
            if matches!(self.dialog, Some(Dialog::LauncherUpdate(_))) {
                self.dialog = None;
            }
        } else if let Some(e) = self.entry_mut(&app) {
            e.job = Some(phase);
        }
    }

    /// Summarizes a job's end as a toast; cancellations have their own messages.
    /// Notes a version change the launcher is seeing happen. The first detection after start-up only
    /// tells what was already there, so it is not a change.
    fn record_change(&mut self, app: &str, installed: Option<&nodalia_launcher_core::status::Installed>) {
        let Some(entry) = self.entry(app) else { return };
        if !entry.detected {
            return;
        }
        let before = entry.installed.as_ref().and_then(|i| i.version.as_ref()).map(ToString::to_string);
        let after = installed.and_then(|i| i.version.as_ref()).map(ToString::to_string);
        let Some(to) = after else { return };
        if before.as_ref() == Some(&to) {
            return;
        }
        let at = self.backend.now();
        let history = &mut self.settings.history;
        history.push(crate::settings::HistoryEntry { app: app.to_string(), from: before, to, at });
        let extra = history.len().saturating_sub(crate::settings::HISTORY_LIMIT);
        history.drain(..extra);
    }

    fn on_job_finished(&mut self, app: String, result: Result<String, String>) {
        let launcher = app == nodalia_launcher_core::catalog::LAUNCHER_ID;
        self.quit_waiting.remove(&app);
        // What the job was doing when it ended says what a cancellation called off.
        let last = if launcher { self.launcher_job.take() } else { self.entry(&app).and_then(|e| e.job) };
        if let Some(e) = self.entry_mut(&app) {
            e.job = None;
        }
        let kept = self.entry(&app).is_some_and(|e| e.ready);
        match result {
            Ok(msg) => self.toast(msg, false),
            // The paused card says it all.
            Err(e) if e == PAUSED => {}
            Err(e) if e == CANCELLED && launcher => self.toast(tl!("Update cancelled"), false),
            // An install's own cancellations end as INSTALL_CANCELLED, so past the
            // download this is a removal called off while it waited for the installer.
            Err(e) if e == CANCELLED && matches!(last, Some(JobPhase::Waiting | JobPhase::Removing)) => {
                self.toast(tl!("Uninstall cancelled"), false);
            }
            Err(e) if e == CANCELLED => self.toast(tl!("Download cancelled"), false),
            Err(e) if e == INSTALL_CANCELLED && kept => {
                self.toast(tl!("Install cancelled. The download is kept for the next try."), false);
            }
            Err(e) if e == INSTALL_CANCELLED => self.toast(tl!("Install cancelled"), false),
            // The Replace dialog says it all.
            Err(_) if matches!(&self.dialog, Some(Dialog::Replace { app: a, .. }) if *a == app) => {}
            Err(e) => self.toast(error_text(&e), true),
        }
    }

    /// Toast for a side action that never owned the app's job phase (desktop shortcut, etc.).
    fn on_notice(&mut self, result: Result<String, String>) {
        match result {
            Ok(msg) => self.toast(msg, false),
            Err(e) => self.toast(error_text(&e), true),
        }
    }

    /// Offers the launcher's own update once per new version, unless automatic updates install it.
    fn on_launcher_update(&mut self, r: Release) -> bool {
        // Whether the launcher can replace itself is only known once an update is found.
        self.caps = self.backend.capabilities();
        let fresh = self.launcher_update.as_ref().is_none_or(|cur| cur.version != r.version);
        self.launcher_update = Some(r.clone());
        let automatic = self.settings.auto_update && self.caps.self_update;
        if fresh && !automatic && self.dialog.is_none() && self.launcher_job.is_none() {
            self.dialog = Some(Dialog::LauncherUpdate(r));
        }
        fresh
    }

    /// One notification per new version of an installed app.
    fn announce_updates(&mut self, host: &mut dyn Host) {
        let mut fresh = Vec::new();
        for e in &self.entries {
            if !self.in_filter(e, Filter::Updates) {
                continue;
            }
            let Some(v) = e.latest_label() else { continue };
            if self.settings.notified.get(e.app.id) != Some(&v) {
                fresh.push((e.app.id, e.app.name, v));
            }
        }
        if fresh.is_empty() {
            return;
        }
        if self.settings.notify {
            let (title, body) = match fresh.as_slice() {
                [(_, name, v)] => {
                    let body: String = tl!("Open Nodalia Launcher to update.").to_string();
                    (crate::i18n::fmt(tl!("{name} {v} is available"), &[("name", name), ("v", v)]), body)
                }
                many => {
                    let body: String = many.iter().map(|(_, n, v)| format!("{n} {v}")).collect::<Vec<_>>().join(", ");
                    (crate::i18n::fmt(tl!("{count} updates are available"), &[("count", &many.len().to_string())]), body)
                }
            };
            host.notify(&title, &body);
        }
        for (id, _, version) in fresh {
            self.settings.notified.insert(id.to_string(), version);
        }
    }

    /// The user closed the window and it went away in the tray. The first time, a notification
    /// says so, with where to find it and how to quit: a window that vanishes with nothing to show
    /// for it looks hung (#45, #215).
    pub fn hidden_to_tray(&mut self, host: &mut dyn Host) {
        if self.settings.tray_hint_shown {
            return;
        }
        self.settings.tray_hint_shown = true;
        host.notify(
            tl!("Nodalia Launcher is still running"),
            tl!("It's in the tray: open it or quit it from the tray icon, or turn this off in the settings."),
        );
    }

    /// When auto-updates are enabled, automatically downloads and installs pending updates.
    pub(crate) fn trigger_auto_updates(&mut self) {
        if !self.settings.auto_update || !crate::settings::in_update_window(self.settings.update_window, crate::local_time::hour(self.backend.now()))
        {
            return;
        }
        self.queue_updates(false, true);
    }

    /// Queues the pending app updates, as one batch where the platform asks for one permission
    /// prompt. `again` also queues versions already tried this session (a close that waits on
    /// them must not skip one); `with_launcher` adds the launcher's own update. Returns the apps
    /// queued.
    fn queue_updates(&mut self, again: bool, with_launcher: bool) -> Vec<String> {
        if !self.caps.manage_apps {
            return Vec::new();
        }
        let to_update: Vec<(String, String)> = self
            .entries
            .iter()
            .filter(|e| self.in_filter(e, Filter::Updates) && e.job.is_none() && !e.ready)
            .filter_map(|e| {
                let v = e.latest_label()?;
                if !again && self.auto_update_attempted.contains(&(e.app.id.to_string(), v.clone())) { None } else { Some((e.app.id.to_string(), v)) }
            })
            .collect();
        let queued: Vec<String> = to_update.iter().map(|(id, _)| id.clone()).collect();
        if self.settings.updates_batched() && !to_update.is_empty() {
            log::info!("queuing {} updates together behind one prompt", to_update.len());
            for (id, version) in &to_update {
                self.auto_update_attempted.insert((id.clone(), version.clone()));
            }
            self.send(Command::InstallAll { apps: queued.clone() });
        } else {
            for (id, version) in to_update {
                log::info!("queuing update for {id} to {version}");
                self.auto_update_attempted.insert((id.clone(), version));
                self.send(Command::Install { app: id });
            }
        }
        if with_launcher
            && self.caps.self_update
            && let Some(r) = &self.launcher_update
            && self.launcher_job.is_none()
        {
            let id = nodalia_launcher_core::catalog::LAUNCHER_ID.to_string();
            let v = r.version_label();
            if !self.auto_update_attempted.contains(&(id.clone(), v.clone())) {
                log::info!("auto-update: queuing launcher self-update to {v}");
                self.auto_update_attempted.insert((id, v));
                self.send(Command::UpdateLauncher);
            }
        }
        queued
    }

    fn zoom_input(&mut self, ctx: &egui::Context) {
        use egui::gui_zoom::kb_shortcuts;
        let notes_open = matches!(self.dialog, Some(Dialog::Notes(_)));
        let (delta, zoom_in, zoom_out, reset) = ctx.input_mut(|i| {
            let delta = i.zoom_delta();
            let reset = notes_open && i.consume_shortcut(&kb_shortcuts::ZOOM_RESET);
            let zoom_in = notes_open && (i.consume_shortcut(&kb_shortcuts::ZOOM_IN) || i.consume_shortcut(&kb_shortcuts::ZOOM_IN_SECONDARY));
            let zoom_out = notes_open && i.consume_shortcut(&kb_shortcuts::ZOOM_OUT);
            (delta, zoom_in, zoom_out, reset)
        });
        let delta = if delta.is_finite() && delta > 0.0 { delta } else { 1.0 };
        if notes_open {
            let step = match (zoom_in, zoom_out) {
                (true, false) => 0.1,
                (false, true) => -0.1,
                _ => 0.0,
            };
            self.notes_zoom = if reset { 1.0 } else { ((self.notes_zoom + step) * delta).clamp(0.5, 3.0) };
        }
        // The interface has one size, the right one: no pinch or keyboard zoom of the whole window
        // (the notes dialog and the enlarged pictures zoom their own content).
        if ctx.zoom_factor() != 1.0 {
            ctx.set_zoom_factor(1.0);
        }
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
    }

    /// The launcher's keyboard shortcuts (listed in the Keyboard shortcuts dialog). They are not
    /// read while a dialog other than the shortcuts list has the focus of the window.
    fn shortcut_input(&mut self, ctx: &egui::Context, host: &mut dyn Host) {
        use egui::{Key, Modifiers};
        let (settings, check, shortcuts, quit, palette) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::Comma),
                i.consume_key(Modifiers::COMMAND, Key::R),
                i.consume_key(Modifiers::COMMAND, Key::Slash),
                i.consume_key(Modifiers::COMMAND, Key::Q),
                i.consume_key(Modifiers::COMMAND, Key::K),
            )
        });
        if palette {
            match self.dialog {
                None => self.dialog = Some(Dialog::Palette { query: String::new(), selected: 0 }),
                Some(Dialog::Palette { .. }) => self.dialog = None,
                Some(_) => {}
            }
        }
        if self.dialog.is_none() {
            if settings {
                self.dialog = Some(Dialog::Settings);
            }
            if shortcuts {
                self.dialog = Some(Dialog::Shortcuts);
            }
        }
        if check && self.caps.manage_apps {
            self.act(UiAction::CheckNow);
        }
        if quit && self.caps.manage_apps {
            host.quit();
        }
    }

    /// Draws the launcher.
    pub fn ui(&mut self, ui: &mut egui::Ui, host: &mut dyn Host) {
        let ctx = ui.ctx().clone();
        self.begin_ui_frame(&ctx);
        let bar = self.title_bar(&ctx, host);
        self.top_inset = if bar == TitleBar::MacOs { theme::MAC_TOP_INSET } else { 0.0 };
        if bar == TitleBar::MacOs && ctx.input_mut(|i| i.consume_key(egui::Modifiers::MAC_CMD, egui::Key::M)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        self.shortcut_input(&ctx, host);
        // `effective_lang` only picks a CJK language once the system's font has loaded; install
        // that face now, and draw nothing until the context has switched to it.
        let lang = effective_lang(&self.settings.language);
        if lang.needs_cjk_font() && self.cjk_font != Some(lang) {
            theme::install_fonts(&ctx, Some(lang));
            self.cjk_font = Some(lang);
            self.fonts_ready = false;
        }
        if !self.fonts_ready {
            self.fonts_ready = true;
            ctx.request_repaint();
            // A click cannot have produced an action on this pass (nothing was drawn), but a queued
            // action from an earlier pass must never be lost to the early return.
            self.flush_actions();
            return;
        }
        // Set the current language only after the font gate: a face installed by `set_fonts`
        // becomes active next pass, so drawing with it in the pass that installed it would panic.
        set_current(drawable_lang(&self.settings.language, self.cjk_font));
        self.zoom_input(&ctx);
        if self.applied_theme != Some(self.settings.theme) {
            theme::apply(&ctx, self.settings.theme);
            self.applied_theme = Some(self.settings.theme);
        }
        let now = ctx.input(|i| i.time);
        if now >= self.motion_recheck {
            self.reduce_motion = host.reduce_motion();
            self.motion_recheck = now + motion::RECHECK_EVERY;
        }
        if self.applied_motion != Some(self.reduce_motion) {
            motion::apply(&ctx, self.reduce_motion);
            self.applied_motion = Some(self.reduce_motion);
        }
        let tokens = Tokens::get(&ctx);
        let canvas = tokens.canvas();
        if self.entries.iter().any(|e| e.job.is_some()) || self.checking {
            ctx.request_repaint_after(Duration::from_millis(50));
        }

        // The bars' separator lines are the hairlines under the header and over the footer.
        egui::Panel::top("header")
            .frame(egui::Frame::new().fill(canvas))
            .exact_size(crate::views::HEADER_H)
            .resizable(false)
            .show(ui, |ui| self.header(ui, bar));
        egui::Panel::bottom("footer")
            .frame(egui::Frame::new().fill(canvas).inner_margin(egui::Margin::symmetric(20, 0)))
            .exact_size(crate::views::FOOTER_H)
            .resizable(false)
            .show(ui, |ui| self.footer(ui));
        let narrow = ui.available_width() < crate::sidebar::NARROW_BELOW;
        if !narrow {
            egui::Panel::left("sidebar")
                .frame(egui::Frame::new().fill(canvas).inner_margin(egui::Margin { left: 16, right: 0, top: 16, bottom: 16 }))
                .exact_size(crate::sidebar::SIDEBAR_W)
                .resizable(false)
                .show_separator_line(false)
                .show(ui, |ui| {
                    egui::Frame::new().fill(tokens.panel).corner_radius(theme::R_PANEL).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                        ui.set_min_height(ui.available_height());
                        self.sidebar(ui);
                    });
                });
        }
        // The page keeps the side bar's margins: its top and bottom edges line up with the side bar island.
        let page_rect = {
            let r = ui.available_rect_before_wrap();
            let min = r.min + egui::vec2(24.0, 16.0);
            egui::Rect::from_min_max(min, (r.max - egui::vec2(12.0, 16.0)).max(min + egui::vec2(1.0, 1.0)))
        };
        // The floating handle lives in the right gutter, clear of the cards and their menus.
        const GUTTER: i8 = 16;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(canvas).inner_margin(egui::Margin { left: 24, right: 24 - GUTTER, top: 18, bottom: 0 }))
            .show(ui, |ui| {
                let content_width = (ui.available_width() - f32::from(GUTTER)).max(1.0);
                let margin = egui::Margin { right: GUTTER, ..Default::default() };
                if self.home || self.news || self.accounts {
                    if narrow {
                        ui.scope(|ui| {
                            ui.set_width(content_width);
                            self.chips(ui);
                        });
                        ui.add_space(12.0);
                    }
                    let area = egui::ScrollArea::vertical().id_salt(("page", self.accounts, self.news));
                    crate::nodui::page(ui, area.content_margin(margin), self.dialog.is_none() && self.detail_shown.is_none(), |ui| {
                        if self.accounts {
                            self.accounts_page(ui, host);
                        } else if self.news {
                            self.news_page(ui);
                        } else {
                            self.discover(ui);
                        }
                    });
                    return;
                }
                let ids = self.visible_order();
                ui.scope(|ui| {
                    ui.set_width(content_width);
                    self.toolbar(ui, ids.len(), narrow);
                });
                ui.add_space(18.0);
                // The table is wider than a narrow window: let it scroll sideways too.
                let scroll = match self.settings.view {
                    ViewMode::Grid => egui::ScrollArea::vertical(),
                    ViewMode::Table => egui::ScrollArea::both(),
                };
                let scroll = scroll.id_salt(("catalog", self.settings.view == ViewMode::Table));
                crate::nodui::page(ui, scroll.content_margin(margin), self.dialog.is_none() && self.detail_shown.is_none(), |ui| {
                    // Escape must run even when search/filter leaves no rows (grid/table skipped).
                    self.clear_pin_drag_on_escape(ui);
                    if ids.is_empty() {
                        ui.add_space(52.0);
                        ui.vertical_centered(|ui| {
                            let (slot, _) = ui.allocate_exact_size(egui::vec2(56.0, 56.0), egui::Sense::hover());
                            ui.painter().circle_filled(slot.center(), 28.0, tokens.panel);
                            crate::icons::symbol(ui.painter(), slot.center(), 28.0, "search", tokens.muted, tokens.accent);
                            ui.add_space(6.0);
                            ui.label(crate::widgets::heading(tl!("No apps match"), 18.0, tokens.ink_strong));
                            if !self.search.is_empty() {
                                ui.add_space(6.0);
                                if crate::widgets::button(ui, tl!("Clear search"), crate::widgets::Kind::Primary, 0.0).clicked() {
                                    self.search.clear();
                                }
                            }
                        });
                    } else {
                        match self.settings.view {
                            ViewMode::Grid => self.grid(ui, &ids),
                            ViewMode::Table => self.table(ui, &ids),
                        }
                    }
                    ui.add_space(16.0);
                    // The drop targets have seen this frame's pointer: a released drag ends here.
                    if !ui.input(|i| i.pointer.primary_down()) {
                        self.pin_dragging = None;
                    }
                });
            });
        self.page_rect = page_rect;
        self.details_drawer(&ctx, page_rect);
        self.dialogs(&ctx, host);
        self.flush_actions();
        self.draw_toasts(&ctx);
        if bar == TitleBar::Custom {
            crate::widgets::window_edges(&ctx);
        }
        if std::mem::take(&mut self.quit_requested) {
            host.quit();
        }
    }

    /// Who draws the title bar now: the host's choice, except that on Linux the person may ask
    /// for the desktop's own title bar and window controls in Settings. The window's decorations
    /// follow that choice whenever it changes.
    fn title_bar(&mut self, ctx: &egui::Context, host: &dyn Host) -> TitleBar {
        let hosted = host.title_bar();
        let system = hosted == TitleBar::Custom && self.settings.system_window_controls;
        if hosted == TitleBar::Custom && self.applied_decorations != Some(system) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(system));
            self.applied_decorations = Some(system);
        }
        if system { TitleBar::Native } else { hosted }
    }

    /// Test hook for the filtered/sorted catalog ids currently shown.
    pub fn visible_ids_for_test(&self) -> Vec<&'static str> {
        self.visible_ids()
    }

    /// Test hook: start a pin drag as if the grip had just been grabbed (stores a restore snapshot).
    pub fn begin_pin_drag_for_test(&mut self, id: &str) {
        self.pin_dragging = Some((id.to_string(), self.settings.pinned.clone()));
    }

    /// Test hook: whether a pin reorder drag is in progress.
    pub fn pin_dragging_for_test(&self) -> bool {
        self.pin_dragging.is_some()
    }

    /// Opens the launcher on the Discover page, the way the app starts.
    pub fn show_discover(&mut self) {
        self.go(crate::sidebar::Dest::Discover);
    }

    /// Shows an app's page, as a `nodalia://app/<id>` link asks. Only catalog apps have one.
    pub fn open_app(&mut self, id: &str) {
        if let Some(app) = nodalia_launcher_core::SuiteApp::by_id(id) {
            self.detail = Some(app.id.to_string());
        }
    }

    /// Test hook: set the toolbar search string without driving the text field.
    pub fn set_search_for_test(&mut self, needle: &str) {
        self.search = needle.to_string();
    }

    /// Opens an app with its launch flags, and counts it for "Frequently used".
    pub(crate) fn launch_app(&mut self, id: &str) {
        self.act(UiAction::Launch(id.to_string()));
    }

    /// Whether the app on screen under `id` is installed on this computer.
    pub(crate) fn is_installed(&self, id: &str) -> bool {
        self.overview().status(id).is_some_and(|status| status.is_installed())
    }

    /// Whether `entry` belongs in `filter`. Hidden apps stay out of every list except Hidden.
    pub(crate) fn in_filter(&self, entry: &AppEntry, filter: Filter) -> bool {
        if !entry.offered_here(self.platform) {
            return false;
        }
        let hidden = self.settings.hidden.contains(entry.app.id);
        let status = entry.status(self.platform, self.caps.manage_apps);
        crate::catalog::includes(filter, hidden, &status)
    }

    /// Draws the toasts and dismisses a clicked one. Drains messages queued since the last drawing
    /// pass, starting each expiry on this pass, keeps at most four (dropping the oldest), removes
    /// expired ones, and asks for another frame while any remain; call it once per visible frame.
    fn draw_toasts(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        // Logic may have queued these while no UI ran, with an old input time. They start their
        // countdown only now, on the first pass that can actually show them.
        for (text, error) in std::mem::take(&mut self.pending_toasts) {
            self.toasts.push(Toast { text, error, until: now + if error { 8.0 } else { 4.5 } });
            if self.toasts.len() > 4 {
                self.toasts.remove(0);
            }
        }
        self.toasts.retain(|t| t.until > now);
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(250));
        let t = Tokens::get(ctx);
        let anchor = egui::vec2(-20.0, -(crate::views::FOOTER_H + 12.0));
        egui::Area::new(egui::Id::unique("toasts"))
            .role(egui::Role::Alert)
            .anchor(egui::Align2::RIGHT_BOTTOM, anchor)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                let mut dismiss = None;
                for (i, toast) in self.toasts.iter().enumerate() {
                    let accent = if toast.error { t.bad } else { t.good };
                    let r = egui::Frame::new().fill(t.bg).shadow(theme::shadow(&t)).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, accent);
                            ui.add(egui::Label::new(egui::RichText::new(crate::i18n::msg(&toast.text)).color(t.ink)).wrap());
                        });
                    });
                    if r.response.interact(egui::Sense::click()).clicked() {
                        dismiss = Some(i);
                    }
                    ui.add_space(6.0);
                }
                if let Some(i) = dismiss {
                    self.toasts.remove(i);
                }
            });
    }
}

/// An error from the install layer, in the interface language. Messages with a catalog row are
/// translated; any other one keeps its English text as the technical detail of a translated
/// sentence, so nothing reaches the user in a language they didn't pick without saying so.
pub(crate) fn error_text(raw: &str) -> String {
    error_text_in(crate::i18n::current(), raw)
}

fn error_text_in(lang: crate::i18n::Lang, raw: &str) -> String {
    if lang.code() == "en" {
        return raw.to_string();
    }
    let translated = crate::i18n::message(lang, raw);
    if translated != raw {
        return translated;
    }
    crate::i18n::fmt(crate::i18n::tr(lang, "Something went wrong: {detail}"), &[("detail", raw)])
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use egui_kittest::Harness;

    use super::*;

    struct NoHost;
    impl Host for NoHost {}

    #[test]
    fn install_errors_are_shown_in_the_interface_language_with_the_detail_kept() {
        use crate::i18n::Lang;
        let es = Lang::all().find(|l| l.code() == "es").expect("Spanish is registered");
        assert_eq!(error_text_in(Lang::EN, "Lienzo isn't installed"), "Lienzo isn't installed");
        assert_eq!(error_text_in(es, "Lienzo isn't installed"), "Lienzo no está instalada");
        // A message with no row is wrapped in a translated sentence and kept whole as the detail.
        assert_eq!(error_text_in(es, "the frobnicator exploded (code 9)"), "Algo salió mal: the frobnicator exploded (code 9)");
    }

    /// A backend that records commands and has no jobs, pictures or events.
    struct Recorder {
        sent: Rc<RefCell<Vec<Command>>>,
    }

    impl Backend for Recorder {
        /// Records the command so the test can assert what crossed the UI boundary.
        fn send(&mut self, command: Command) {
            self.sent.borrow_mut().push(command);
        }
        /// Always empty: the recorder has no events, jobs or pictures.
        fn poll(&mut self) -> Vec<Event> {
            Vec::new()
        }
        /// No install management, a neutral reveal label and no self-update, so UI paths needing them
        /// stay off.
        fn capabilities(&self) -> Capabilities {
            Capabilities { manage_apps: false, reveal_label: "Show", self_update: false, desktop_shortcuts: false }
        }
        /// Reports no platform, so the UI offers no OS-specific package format.
        fn platform(&self) -> Option<Platform> {
            None
        }
        /// A fixed zero clock; tests that need time drive their own backend.
        fn now(&self) -> i64 {
            0
        }
    }

    /// A UI and the context its fonts, theme and image loaders were installed into.
    fn launcher() -> (LauncherUi, Rc<RefCell<Vec<Command>>>, egui::Context) {
        let sent = Rc::new(RefCell::new(Vec::new()));
        let backend = Recorder { sent: sent.clone() };
        // A fixed language keeps `effective_lang` away from the machine's locale.
        let settings = Settings { language: "en".into(), notify: false, ..Settings::default() };
        let ctx = egui::Context::default();
        (LauncherUi::new(&ctx, Box::new(backend), settings), sent, ctx)
    }

    /// One `run_ui` pass at a chosen input time, exactly like the native shell's callback order.
    fn frame(launcher: &mut LauncherUi, ctx: &egui::Context, time: f64) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1180.0, 900.0))),
            time: Some(time),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| launcher.ui(ui, &mut NoHost));
        // This logic-only harness has no renderer to receive texture uploads.
        output.textures_delta.clear();
    }

    /// A copy of `lienzo` at `version`, as detection reports it.
    fn lienzo_at(version: &str) -> Option<nodalia_launcher_core::status::Installed> {
        use nodalia_launcher_core::status::{InstallSource, Installed};
        Some(Installed {
            version: nodalia_launcher_core::version::parse(version),
            source: InstallSource::MacApp,
            location: "/Applications/Lienzo.app".into(),
            package: None,
            externally_managed: false,
            origin: None,
            installation: None,
        })
    }

    #[test]
    fn catalog_reuses_progress_frames_and_tracks_the_entire_update_lifecycle() {
        let (mut ui, _, _) = launcher();
        ui.settings.filter = Filter::Updates;
        assert!(ui.visible_order().is_empty());
        ui.handle(Event::Detected { app: "lienzo".into(), installed: lienzo_at("0.5.0") });
        let latest = LatestRelease::Found(Release { version: nodalia_launcher_core::version::parse("0.6.0"), ..Release::default() });
        ui.handle(Event::Latest { app: "lienzo".into(), latest });
        ui.handle(Event::Installable { app: "lienzo".into(), installable: true });
        let (summary, order) = (ui.overview(), ui.visible_order());
        assert_eq!(summary.updates, ["lienzo"]);
        assert_eq!(summary.status("lienzo"), Some(&nodalia_launcher_core::AppStatus::UpdateAvailable));
        assert_eq!(order.as_slice(), ["lienzo"]);
        ui.handle(Event::Progress { app: "lienzo".into(), phase: JobPhase::Installing });
        assert!(Rc::ptr_eq(&summary, &ui.overview()));
        assert!(Rc::ptr_eq(&order, &ui.visible_order()));
        ui.search = "no such application".into();
        assert!(ui.visible_order().is_empty());
        assert!(Rc::ptr_eq(&summary, &ui.overview()));
        ui.search.clear();
        ui.settings.hidden.insert("lienzo".into());
        assert_eq!(ui.count(Filter::Hidden), 1);
        assert!(ui.visible_order().is_empty());
        assert!(ui.newest_releases(1).is_empty());
        ui.settings.hidden.clear();
        assert_eq!(ui.count(Filter::Updates), 1);
        ui.handle(Event::Detected { app: "lienzo".into(), installed: lienzo_at("0.6.0") });
        assert!(ui.visible_order().is_empty());
        assert_eq!(ui.count(Filter::Updates), 0);
        assert_eq!(ui.overview().status("lienzo"), Some(&nodalia_launcher_core::AppStatus::UpToDate));
    }

    #[test]
    fn release_summaries_follow_edits_to_the_same_tag() {
        let (mut ui, _, _) = launcher();
        let latest = |notes: &str| Event::Latest {
            app: "lienzo".into(),
            latest: LatestRelease::Found(Release { tag: "v1.0".into(), notes: notes.into(), ..Release::default() }),
        };
        ui.handle(latest("- First"));
        assert_eq!(ui.release_excerpt("lienzo"), "First");
        ui.handle(latest("- Corrected"));
        assert_eq!(ui.release_excerpt("lienzo"), "Corrected");
        ui.handle(Event::Latest { app: "lienzo".into(), latest: LatestRelease::None });
        assert!(ui.release_excerpt("lienzo").is_empty());
    }

    #[test]
    fn reversing_catalog_order_and_pinning_keep_the_queue_in_sync() {
        use crate::settings::SortKey;
        let (mut ui, _, _) = launcher();
        ui.settings.view = ViewMode::Table;
        ui.settings.sort = SortKey::Suite;
        ui.settings.sort_descending = false;
        let mut forward = ui.visible_ids();
        forward.reverse();
        ui.settings.sort_descending = true;
        assert_eq!(forward, ui.visible_ids());
        ui.settings.pinned.push("lienzo".into());
        assert_eq!(ui.visible_ids().first(), Some(&"lienzo"));
        ui.settings.pinned.clear();
        ui.settings.sort = SortKey::Frequent;
        ui.settings.launches.insert("letra".into(), 5);
        assert_eq!(ui.visible_ids().first(), Some(&"letra"));
        ui.settings.launches.insert("luz".into(), 6);
        assert_eq!(ui.visible_ids().first(), Some(&"luz"));
    }

    #[test]
    fn a_version_change_is_kept_in_the_history_but_the_first_detection_is_not() {
        let (mut ui, _sent, _ctx) = launcher();
        ui.handle(Event::Detected { app: "lienzo".into(), installed: lienzo_at("0.5.0") });
        assert!(ui.settings.history.is_empty(), "what was already installed is not a change");
        ui.handle(Event::Detected { app: "lienzo".into(), installed: lienzo_at("0.5.0") });
        assert!(ui.settings.history.is_empty(), "the same version again is not a change");
        ui.handle(Event::Detected { app: "lienzo".into(), installed: lienzo_at("0.6.0") });
        ui.handle(Event::Detected { app: "lienzo".into(), installed: None });
        let h = &ui.settings.history;
        assert_eq!(h.len(), 1, "an uninstall is not recorded: {h:?}");
        assert_eq!((h[0].app.as_str(), h[0].from.as_deref(), h[0].to.as_str()), ("lienzo", Some("0.5.0"), "0.6.0"));
    }

    #[test]
    fn a_held_close_goes_through_once_the_updates_finish_and_not_before() {
        struct QuitHost(bool);
        impl Host for QuitHost {
            fn quit(&mut self) {
                self.0 = true;
            }
        }
        let (mut ui, _sent, ctx) = launcher();
        ui.quit_held = true;
        ui.quit_waiting = ["lienzo".to_string(), "luz".to_string()].into();
        let mut host = QuitHost(false);
        ui.logic(&ctx, &mut host);
        assert!(!host.0 && ui.closing_for_updates());
        ui.handle(Event::JobFinished { app: "lienzo".into(), result: Ok("done".into()) });
        ui.logic(&ctx, &mut host);
        assert!(!host.0, "one app is still updating");
        ui.handle(Event::JobFinished { app: "luz".into(), result: Err("failed".into()) });
        ui.logic(&ctx, &mut host);
        assert!(host.0 && !ui.closing_for_updates(), "a failed update does not keep the launcher open");
        assert!(!ui.hold_quit(), "the close that follows is not held again");
    }

    /// Counts the `Install` commands in `sent`, ignoring every other command.
    fn installs(sent: &RefCell<Vec<Command>>) -> usize {
        sent.borrow().iter().filter(|command| matches!(command, Command::Install { .. })).count()
    }

    /// The last screen order sent to the backend for its download queue.
    fn last_order(sent: &RefCell<Vec<Command>>) -> Option<Vec<String>> {
        sent.borrow().iter().rev().find_map(|command| match command {
            Command::DownloadOrder(order) => Some(order.clone()),
            _ => None,
        })
    }

    #[test]
    /// Hidden apps are left out of the download order, so the backend puts them after the apps on
    /// screen, in suite order.
    fn the_download_order_leaves_out_hidden_apps() {
        let (mut launcher, sent, _ctx) = launcher();
        launcher.settings.hidden.extend(["letra".to_string(), "toma".to_string()]);
        launcher.configure();
        let order = last_order(&sent).expect("an order is sent");
        assert_eq!(order, launcher.visible_ids());
        assert_eq!(order.len(), launcher.entries.len() - 2);
        assert!(!order.iter().any(|id| id == "letra" || id == "toma"), "{order:?}");
    }

    #[test]
    /// Apps a search hides are left out of the download order, and come back once it is cleared.
    fn the_download_order_follows_the_search() {
        let (mut launcher, sent, _ctx) = launcher();
        launcher.search = "lienzo".into();
        launcher.configure();
        assert_eq!(last_order(&sent).expect("an order is sent"), ["lienzo"]);
        launcher.search.clear();
        launcher.configure();
        assert_eq!(last_order(&sent).expect("an order is sent"), launcher.visible_ids());
        assert_eq!(launcher.visible_ids().len(), launcher.entries.len());
    }

    #[test]
    /// A search finds an app by what it is for or by the product people know that job by.
    fn search_finds_apps_by_need_and_by_other_products() {
        let (mut launcher, _sent, _ctx) = launcher();
        for (term, id) in [("photoshop", "lienzo"), ("AutoCAD", "forja"), ("matlab", "abaco"), ("hoja de cálculo", "celdas")] {
            launcher.search = term.into();
            assert_eq!(launcher.visible_ids(), [id], "{term}");
        }
    }

    #[test]
    /// The number of downloads allowed at once reaches the backend, and settings saved before it
    /// existed allow one.
    fn simultaneous_downloads_reach_the_backend() {
        let old: Settings = serde_json::from_str(r#"{"prereleases":true}"#).unwrap();
        assert_eq!(old.simultaneous_downloads, 1);
        let (mut launcher, sent, _ctx) = launcher();
        launcher.settings.simultaneous_downloads = 3;
        launcher.configure();
        let configured = sent.borrow().iter().rev().find_map(|command| match command {
            Command::Configure(options) => Some(options.simultaneous_downloads),
            _ => None,
        });
        assert_eq!(configured, Some(3));
        launcher.settings.simultaneous_downloads = 0;
        launcher.configure();
        let configured = sent.borrow().iter().rev().find_map(|command| match command {
            Command::Configure(options) => Some(options.simultaneous_downloads),
            _ => None,
        });
        assert_eq!(configured, Some(0), "no limit is sent as 0");
    }

    /// A CJK preference is drawable only while that language's own face is installed: having the
    /// system font cached, or another script's face installed, is not enough.
    #[test]
    fn a_cjk_language_is_drawn_only_with_its_own_installed_face() {
        use crate::i18n::Lang;
        assert_eq!(drawable_lang("zh-CN", None), Lang::EN);
        assert_eq!(drawable_lang("zh-CN", Some(Lang::ZH_CN)), Lang::ZH_CN);
        assert_eq!(drawable_lang("zh-CN", Some(Lang::JA)), Lang::EN);
        assert_eq!(drawable_lang("ja", Some(Lang::ZH_CN)), Lang::EN);
        assert_eq!(drawable_lang("ja", Some(Lang::JA)), Lang::JA);
        assert_eq!(drawable_lang("fr", Some(Lang::ZH_CN)), Lang::FR);
    }

    #[test]
    /// Two controls queueing the same command in one pass are two gestures and must both reach the
    /// backend.
    fn two_distinct_intents_with_the_same_command_are_both_delivered() {
        let (mut launcher, sent, _ctx) = launcher();
        launcher.frame = Some(1);
        // Two different controls in one pass can ask for the same command (the card's Update and
        // the banner's Update, say). Their payload is equal, but they are not one gesture.
        launcher.act_command(Command::Install { app: "lienzo".into() });
        launcher.act_command(Command::Install { app: "lienzo".into() });
        launcher.flush_actions();
        assert_eq!(installs(&sent), 2, "both intents must reach the backend: {:?}", sent.borrow());
    }

    #[test]
    /// A later pass within one visible frame may add genuinely different actions without losing the
    /// earlier one.
    fn distinct_actions_in_a_later_pass_are_both_delivered() {
        let (mut launcher, sent, _ctx) = launcher();
        launcher.frame = Some(1);
        launcher.act_command(Command::Install { app: "lienzo".into() });
        launcher.flush_actions();
        // A second pass that finds two genuinely different actions must not lose either.
        launcher.act_command(Command::Install { app: "toma".into() });
        launcher.act_command(Command::Cancel { app: "luz".into() });
        launcher.flush_actions();
        assert_eq!(
            *sent.borrow(),
            [Command::Install { app: "lienzo".into() }, Command::Install { app: "toma".into() }, Command::Cancel { app: "luz".into() },]
        );
    }

    #[test]
    /// A discarded second pass over the same gesture sends nothing, while the next visible frame
    /// accepts it again.
    fn a_repeated_pass_sends_nothing_but_a_new_frame_sends_again() {
        let (mut launcher, sent, _ctx) = launcher();
        launcher.frame = Some(1);
        launcher.act_command(Command::Install { app: "lienzo".into() });
        launcher.flush_actions();
        // The discarded second pass redraws the same clicked widget.
        launcher.act_command(Command::Install { app: "lienzo".into() });
        launcher.flush_actions();
        assert_eq!(installs(&sent), 1, "a second pass over the same gesture must not repeat it: {:?}", sent.borrow());
        // The next visible frame is a new gesture.
        launcher.frame = Some(2);
        launcher.flushed.clear();
        launcher.act_command(Command::Install { app: "lienzo".into() });
        launcher.flush_actions();
        assert_eq!(installs(&sent), 2, "the next frame must accept the action again: {:?}", sent.borrow());
    }

    #[test]
    /// A launch increments the persisted counter and sends one `Launch` per visible frame, not per
    /// pass.
    fn a_launch_count_is_incremented_once_per_visible_frame() {
        let (mut launcher, sent, _ctx) = launcher();
        launcher.frame = Some(1);
        launcher.act(UiAction::Launch("lienzo".into()));
        launcher.flush_actions();
        launcher.act(UiAction::Launch("lienzo".into()));
        launcher.flush_actions();
        assert_eq!(launcher.settings.launches.get("lienzo"), Some(&1));
        let launches = sent.borrow().iter().filter(|command| matches!(command, Command::Launch { .. })).count();
        assert_eq!(launches, 1, "one gesture, one launch command: {:?}", sent.borrow());
    }

    #[test]
    /// The font-gate pass flushes an action queued before it exactly once, and the following pass
    /// does not repeat it.
    fn a_pending_action_survives_the_fonts_ready_early_return_exactly_once() {
        let (mut launcher, sent, ctx) = launcher();
        // `new` installed the fonts but the first pass cannot draw with them yet.
        assert!(!launcher.fonts_ready);
        launcher.act_command(Command::Install { app: "lienzo".into() });
        frame(&mut launcher, &ctx, 0.0);
        assert_eq!(installs(&sent), 1, "the early return must flush what was already pending: {:?}", sent.borrow());
        frame(&mut launcher, &ctx, 0.25);
        assert_eq!(installs(&sent), 1, "the following pass must not repeat it: {:?}", sent.borrow());
    }

    #[test]
    /// A toast raised through the UI is queued once even when the same visible frame is drawn twice.
    fn a_ui_toast_is_shown_once_across_passes() {
        let (mut launcher, _sent, _ctx) = launcher();
        launcher.frame = Some(1);
        launcher.toast_from_ui("Finished", false);
        launcher.flush_actions();
        launcher.toast_from_ui("Finished", false);
        launcher.flush_actions();
        assert_eq!(launcher.pending_toasts.len(), 1, "a repeated pass must not queue the toast twice");
    }

    #[test]
    /// A toast made while no UI ran starts its expiry on the first pass that draws it, not at the
    /// older logic time.
    fn a_hidden_result_gets_its_expiry_from_the_pass_that_shows_it() {
        let (mut launcher, _sent, ctx) = launcher();
        // The fonts gate pass draws nothing and shows no toast.
        frame(&mut launcher, &ctx, 0.0);
        // A job finished while the window was hidden, when `logic`'s input time was old (0).
        launcher.toast("Lienzo updated", false);
        frame(&mut launcher, &ctx, 1000.0);
        let toast = launcher.toasts.first().expect("the first drawing pass shows the pending toast");
        assert_eq!(toast.until, 1004.5, "expiry must be relative to the drawing pass, not the old logic time");
        // Past the stale (0 + 4.5) deadline this would already be gone; it is still fresh at 1000.
        frame(&mut launcher, &ctx, 1004.6);
        assert!(launcher.toasts.is_empty(), "the toast goes at its real expiry");
    }

    #[test]
    /// Moving to a new window preserves a queued toast that has not yet been shown.
    fn attaching_a_window_keeps_messages_still_waiting_to_be_shown() {
        let (mut launcher, _sent, ctx) = launcher();
        launcher.toast("Lienzo updated", false);
        launcher.attach(&ctx);
        assert_eq!(launcher.pending_toasts.len(), 1, "a message from logic is not tied to the old window");
    }

    /// A UI driven through the real toolbar → Settings → language picker path, with the test-only
    /// font seam, so the selected frame and the single font-gate pass can be inspected exactly.
    fn cjk_picker_harness() -> Harness<'static, Option<LauncherUi>> {
        let sent = Rc::new(RefCell::new(Vec::new()));
        let mut backend = Some(Recorder { sent });
        let settings = Settings { language: "en".into(), notify: false, ..Settings::default() };
        Harness::builder().with_size(egui::vec2(1180.0, 900.0)).with_theme(egui::Theme::Dark).build_ui_state(
            move |ui, state: &mut Option<LauncherUi>| {
                if state.is_none()
                    && let Some(backend) = backend.take()
                {
                    *state = Some(LauncherUi::new(ui.ctx(), Box::new(backend), settings.clone()));
                }
                if let Some(launcher) = state.as_mut() {
                    launcher.logic(&ui.ctx().clone(), &mut NoHost);
                    // The strict policy covers drawing passes only: translation is what asks the
                    // fonts for glyphs. Logic may set the current language ahead of the gate, but
                    // it draws nothing.
                    let _strict = crate::i18n::StrictCjkDrawing::on(launcher.cjk_font);
                    launcher.ui(ui, &mut NoHost);
                }
            },
            None,
        )
    }

    /// Opens Settings and its language combo through visible labels, leaving the picker open for a
    /// selection.
    fn open_language_picker(h: &mut Harness<'static, Option<LauncherUi>>) {
        use egui_kittest::kittest::Queryable;
        h.get_by_label("Main menu").click();
        h.run_steps(2);
        h.get_by_label("Settings").click();
        h.run_steps(3);
        h.get_by_value("English").click();
        h.run_steps(2);
    }

    /// Clicks Simplified Chinese and checks the very frame that records it: the frame must still
    /// draw English and must not have installed a CJK face yet.
    fn select_chinese_in_its_settings_frame(h: &mut Harness<'static, Option<LauncherUi>>) {
        use crate::i18n::Lang;
        use egui_kittest::kittest::Queryable;
        h.get_by_label("Simplified Chinese").click_accesskit();
        for _ in 0..4 {
            h.step();
            let launcher = h.state().as_ref().expect("harness state");
            if launcher.settings.language == "zh-CN" {
                assert_eq!(crate::i18n::current(), Lang::EN, "the selection frame must still draw English");
                assert_eq!(launcher.cjk_font, None, "the selection frame must not install a face yet");
                assert!(!crate::i18n::drew_cjk(), "the selection frame must not draw CJK text");
                return;
            }
        }
        panic!("the picker click must select Simplified Chinese");
    }

    /// Selecting Simplified Chinese must keep the selection frame itself in English: its face is
    /// installed at the next pass's font gate, and drawing the chosen language before then asks
    /// the bundled (CJK-free) fonts for Chinese glyphs. The old `effective_lang` selector sets the
    /// current language to Chinese inside this frame and fails the strict policy.
    #[test]
    fn selecting_chinese_keeps_the_selection_frame_english_until_the_font_gate() {
        use crate::i18n::Lang;
        use egui_kittest::kittest::Queryable;

        // Available: the system "has" a Chinese face. The seam's face is the real bundled Inter,
        // which has no CJK glyphs, so the gate can install a face without faking coverage.
        {
            let _fonts = crate::theme::CjkFontOverride::available(Lang::ZH_CN);
            let mut h = cjk_picker_harness();
            h.run_steps(8);
            open_language_picker(&mut h);
            select_chinese_in_its_settings_frame(&mut h);
            let marker = crate::theme::cjk_font(Lang::ZH_CN).expect("the seam answers with the bundled face");
            let inter: &[u8] = include_bytes!("../../../assets/fonts/Inter-Variable.ttf");
            assert_eq!(marker.bytes(), inter, "the available marker must be the real Inter face, not a CJK face");

            // Exactly one gate pass: it installs the face and draws nothing. We stop here and do
            // not run the following pass, which would panic on missing Chinese glyphs in the Inter stand-in.
            h.step();
            {
                let launcher = h.state().as_ref().expect("harness state");
                assert_eq!(launcher.cjk_font, Some(Lang::ZH_CN), "the gate must install the face");
            }
            assert!(!crate::i18n::drew_cjk(), "the gate pass must not draw CJK text");
        }

        // Unavailable: no face at all, so every frame stays English and the gate installs nothing.
        {
            let _fonts = crate::theme::CjkFontOverride::unavailable(Lang::ZH_CN);
            let mut h = cjk_picker_harness();
            h.run_steps(8);
            open_language_picker(&mut h);
            select_chinese_in_its_settings_frame(&mut h);
            h.run_steps(3);
            {
                let launcher = h.state().as_ref().expect("harness state");
                assert_eq!(crate::i18n::current(), Lang::EN, "without a face, frames stay English");
                assert_eq!(launcher.cjk_font, None, "without a face, the gate installs nothing");
            }
            h.get_by_label_contains("No font for this language was found");
        }
        arabic_hebrew_and_korean_wait_for_the_font_gate();
    }

    /// Arabic, Hebrew and Korean go through the same font gate as Chinese: the selection frame stays
    /// in English, the next pass installs the face when the system has one, and without one the
    /// interface stays in English with the notice. The picker names them in English meanwhile.
    /// Called from the Chinese test above, not a `#[test]` of its own: the UI language is
    /// process-wide, so two tests driving the font gate at once would see each other's language.
    fn arabic_hebrew_and_korean_wait_for_the_font_gate() {
        use crate::i18n::Lang;
        use egui_kittest::kittest::Queryable;

        for (lang, english) in [(Lang::AR, "Arabic"), (Lang::HE, "Hebrew"), (Lang::KO, "Korean")] {
            let select = |h: &mut Harness<'static, Option<LauncherUi>>| {
                h.get_by_label(english).click_accesskit();
                for _ in 0..4 {
                    h.step();
                    let launcher = h.state().as_ref().expect("harness state");
                    if launcher.settings.language == lang.code() {
                        assert_eq!(crate::i18n::current(), Lang::EN, "{english}: the selection frame must still draw English");
                        assert_eq!(launcher.cjk_font, None, "{english}: the selection frame must not install a face yet");
                        return;
                    }
                }
                panic!("the picker click must select {english}");
            };
            {
                let _fonts = crate::theme::CjkFontOverride::available(lang);
                let mut h = cjk_picker_harness();
                h.run_steps(8);
                open_language_picker(&mut h);
                select(&mut h);
                h.step();
                let launcher = h.state().as_ref().expect("harness state");
                assert_eq!(launcher.cjk_font, Some(lang), "{english}: the gate must install the face");
                assert!(!crate::i18n::drew_cjk(), "{english}: the gate pass must not draw its text");
            }
            {
                let _fonts = crate::theme::CjkFontOverride::unavailable(lang);
                let mut h = cjk_picker_harness();
                h.run_steps(8);
                open_language_picker(&mut h);
                select(&mut h);
                h.run_steps(3);
                let launcher = h.state().as_ref().expect("harness state");
                assert_eq!(crate::i18n::current(), Lang::EN, "{english}: without a face, frames stay English");
                assert_eq!(launcher.cjk_font, None, "{english}: without a face, the gate installs nothing");
                h.get_by_label_contains("No font for this language was found");
            }
        }
    }

    /// The strict policy the regression relies on really rejects CJK text without its face.
    #[test]
    #[should_panic(expected = "strict CJK drawing policy")]
    fn strict_drawing_policy_rejects_cjk_text_without_its_installed_face() {
        use crate::i18n::Lang;
        let _guard = crate::i18n::StrictCjkDrawing::on(None);
        let _ = crate::i18n::tr(Lang::ZH_CN, "Settings");
    }

    const NOW: i64 = 1_791_500_000;
    const EVERY: i64 = 24 * 60 * 60;

    #[test]
    fn a_check_is_due_after_its_interval() {
        assert!(update_check_due(None, NOW, EVERY));
        assert!(!update_check_due(Some(NOW - EVERY + 1), NOW, EVERY));
        assert!(update_check_due(Some(NOW - EVERY), NOW, EVERY));
    }

    #[test]
    fn a_saved_time_in_the_future_or_at_i64_min_never_postpones_a_check() {
        // A clock that ran fast and was later corrected, or an edited `app.ron` (#774): the
        // launcher would sit in the tray for weeks; `i64::MIN` panicked the subtraction.
        assert!(update_check_due(Some(NOW + 60), NOW, EVERY));
        assert!(update_check_due(Some(i64::MAX), NOW, EVERY));
        assert!(update_check_due(Some(i64::MIN), NOW, EVERY));
    }

    #[test]
    fn a_product_people_know_finds_the_nodalia_app() {
        let (l, _sent, _ctx) = launcher();
        for (term, id) in [("photoshop", "lienzo"), ("autocad", "forja"), ("matlab", "abaco"), ("excel", "celdas")] {
            let items = l.palette_items(term);
            assert!(items.iter().any(|(item, _)| *item == crate::palette::Item::App(id)), "{term} should find {id}: {items:?}");
        }
    }

    #[test]
    fn a_name_comes_before_other_matches() {
        let (l, _sent, _ctx) = launcher();
        assert_eq!(l.palette_items("lienzo").first().map(|(i, _)| *i), Some(crate::palette::Item::App("lienzo")));
    }

    #[test]
    fn nothing_typed_lists_places_then_apps_within_the_cap() {
        let (l, _sent, _ctx) = launcher();
        let items = l.palette_items("");
        assert!(items.len() <= 8);
        assert_eq!(items.first().map(|(i, _)| *i), Some(crate::palette::Item::Go(crate::sidebar::Dest::Discover)));
    }

    #[test]
    fn a_place_is_found_by_its_name() {
        let (l, _sent, _ctx) = launcher();
        assert!(
            l.palette_items("updates")
                .iter()
                .any(|(i, _)| *i == crate::palette::Item::Go(crate::sidebar::Dest::List(crate::settings::Filter::Updates)))
        );
    }

    #[test]
    fn whats_new_keeps_a_release_with_no_known_date_after_the_dated_ones() {
        use nodalia_launcher_core::Release;
        use nodalia_launcher_core::protocol::LatestRelease;
        let (mut l, _sent, _ctx) = launcher();
        let (a, b, c) = (l.entries[0].app.id, l.entries[1].app.id, l.entries[2].app.id);
        for (app, tag, published_at) in [(a, "v0.1.0", None), (b, "v0.2.0", Some(1_700_000_000)), (c, "v0.3.0", Some(1_800_000_000))] {
            let latest = LatestRelease::Found(Release { tag: tag.into(), published_at, ..Release::default() });
            l.handle(Event::Latest { app: app.into(), latest });
        }
        assert_eq!(l.newest_releases(usize::MAX), vec![c, b, a]);
    }

    #[test]
    fn an_app_with_no_package_for_this_system_is_not_listed() {
        use nodalia_launcher_core::protocol::LatestRelease;
        use nodalia_launcher_core::{Asset, Release};
        let (mut l, _sent, _ctx) = launcher();
        l.platform = Some(Platform { os: nodalia_launcher_core::Os::MacOs, arch: Arch::Arm64 });
        let (gone, kept) = ("lienzo", "letra");
        let mut release = Release { tag: "v1.0.0".into(), ..Release::default() };
        l.handle(Event::Latest { app: gone.into(), latest: LatestRelease::Found(release.clone()) });
        assert!(!l.visible_ids().contains(&gone));
        assert!(l.visible_ids().contains(&kept));
        // A subsequent event for the same tag can add a package for this platform.
        release.assets.push(Asset { name: "lienzo-1.0.0-macos-universal.dmg".into(), size: 1, url: "https://x/a".into(), sha256: None });
        l.handle(Event::Latest { app: gone.into(), latest: LatestRelease::Found(release) });
        assert!(l.visible_ids().contains(&gone));
    }

    #[test]
    fn a_link_opens_only_the_page_of_a_catalog_app() {
        let (mut l, _sent, _ctx) = launcher();
        l.open_app("lienzo");
        assert_eq!(l.detail.as_deref(), Some("lienzo"));
        l.detail = None;
        l.open_app("../etc/passwd");
        assert_eq!(l.detail, None);
    }
}
