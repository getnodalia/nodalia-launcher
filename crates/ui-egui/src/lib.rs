//! Nodalia Launcher's interface: the Nodalia apps as a grid of cards or a table, with
//! install, update, open and remove, shared by the desktop and web builds.
//!
//! The UI is thin: it draws [`model::AppEntry`]s and sends
//! [`Command`](nodalia_launcher_core::protocol::Command)s to a
//! [`Backend`](nodalia_launcher_core::protocol::Backend). The shell supplies a [`Host`] for the
//! things only it can do (notifications, the tray, quitting).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

/// Translate an English UI string into the current language (see [`i18n`]).
#[macro_export]
macro_rules! tl {
    ($s:literal) => {
        $crate::i18n::t($s)
    };
}

mod accounts;
mod app;
mod bar;
mod card_parts;
mod catalog;
#[cfg(not(target_arch = "wasm32"))]
mod cjk_font;
mod details;
mod dialogs;
mod discover;
pub mod i18n;
pub mod icons;
mod install_target;
mod local_time;
pub mod menu;
pub mod model;
mod motion;
mod nodui;
mod notes;
mod palette;
pub mod settings;
mod settings_dialog;
mod sheet;
mod sidebar;
pub mod theme;
mod versions;
mod views;
mod widgets;

pub use app::{Host, LauncherUi, TitleBar};
pub use i18n::{
    Lang, LangInfo, current, detect_system_lang_in_background, fmt, has, lang_from_tag, message, msg, set_current, set_system_locales, system_lang,
    t, t_id, tn, tr, tr_ctx, tr_id, trn,
};
pub use menu::{MenuCommand, MenuEntry};
pub use settings::Settings;

/// A shortcut as the platform writes it: `mac` on macOS, `other` everywhere else.
pub(crate) fn platform_label(other: &str, mac: &str) -> String {
    if cfg!(target_os = "macos") { mac } else { other }.to_string()
}
