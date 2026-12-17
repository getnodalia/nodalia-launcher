//! Settings: a page in the pane beside the side bar, in the shape of an app's page, with a list
//! of sections and the chosen section's groups of settings in boxes.

use egui::{RichText, Ui, vec2};
use nodalia_launcher_core::{Os, PackageKind};

use crate::app::{Host, LauncherUi};
use crate::i18n::fmt;
use crate::settings::{CheckEvery, Settings};
use crate::sheet;
use crate::theme::{self, ThemeChoice, Tokens};
use crate::widgets::{self, Cell, Kind};

/// A label with its control at the right; the control drops under the label when they don't fit.
///
/// The control receives the label's node id so it can be associated with the visible text for
/// accessibility (0.37's kittest fails unnamed input widgets).
fn row(ui: &mut Ui, label: &str, control_width: f32, add: &mut dyn FnMut(&mut Ui, egui::Id)) {
    let t = Tokens::get(ui.ctx());
    let font = egui::TextStyle::Body.resolve(ui.style());
    let label_width = ui.painter().layout_no_wrap(label.to_string(), font, t.ink).size().x;
    if label_width + control_width + ui.spacing().item_spacing.x > ui.available_width() {
        let label = ui.label(label);
        add(ui, label.id);
    } else {
        ui.horizontal(|ui| {
            let label = ui.label(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // A ComboBox grows to the width its layout offers, so leaving it loose made it
                // start at the label's last glyph and paint over the words at a narrow dialog
                // width. A fixed-width allocation at the right keeps it clear of the label and
                // still leaves the dialog itself as narrow as before.
                let width = control_width.min(ui.available_width());
                ui.allocate_ui_with_layout(vec2(width, theme::CONTROL_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    add(ui, label.id);
                });
            });
        });
    }
}

/// The width a drop-down needs to show its longest entry whole, with room for its arrow: a fixed
/// width shorter than that makes the box grow past the allotted space and out of its column.
fn combo_width(ui: &Ui, entries: &[String]) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let ink = ui.visuals().text_color();
    let widest = entries.iter().map(|text| ui.painter().layout_no_wrap(text.clone(), font.clone(), ink).size().x).fold(0.0, f32::max);
    (widest + 2.0 * ui.spacing().button_padding.x + ui.spacing().icon_width + 12.0).max(160.0)
}

/// The parts Settings is divided into, named by the boxes they hold.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum Section {
    #[default]
    Language,
    Appearance,
    Updates,
    Install,
    Background,
    Community,
}

impl Section {
    const ALL: [Section; 6] = [Section::Language, Section::Appearance, Section::Updates, Section::Install, Section::Background, Section::Community];

    fn label(self) -> &'static str {
        match self {
            Section::Language => tl!("Language"),
            Section::Appearance => tl!("Appearance"),
            Section::Updates => tl!("Updates"),
            Section::Install => tl!("Default install folder"),
            Section::Background => tl!("Running in the background"),
            Section::Community => tl!("Community"),
        }
    }
}

fn note(ui: &mut Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    ui.label(RichText::new(text).size(12.0).color(t.muted));
}

impl LauncherUi {
    /// Settings as a page in the pane beside the side bar, like an app's page: a rounded header
    /// with Done and Quit, a column of sections at the left (chips in a narrow window) and the
    /// chosen section's boxes at the right. True when it should close.
    pub(crate) fn settings_page(&mut self, ctx: &egui::Context, host: &mut dyn Host) -> bool {
        let t = Tokens::get(ctx);
        let page = self.page_rect;
        let mut close = false;
        egui::Area::new(egui::Id::unique("settings-page"))
            .order(egui::Order::Foreground)
            .fixed_pos(page.min)
            .constrain(false)
            .role(egui::Role::Dialog)
            .accessible_name(tl!("Settings"))
            .show(ctx, |ui| {
                ui.set_min_size(page.size());
                ui.set_max_size(page.size());
                let pane = egui::Rect::from_min_max(page.min - vec2(24.0, 16.0), page.max + vec2(12.0, 16.0));
                ui.painter().with_clip_rect(pane).rect_filled(pane, egui::CornerRadius::ZERO, t.bg);
                let content_w = (page.width() - 14.0).clamp(1.0, 1120.0);
                let side = ((page.width() - content_w) / 2.0).max(0.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(content_w);
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        // The header and the section list stay put; only the sections scroll.
                        close = self.settings_hero(ui, host, &t, content_w);
                        ui.add_space(8.0);
                        self.settings_sections(ui, host, &t, content_w >= theme::DIALOG_COLUMNS_FROM, page.bottom());
                    });
                });
            });
        close
    }

    /// The header: the mark, the title and version, and Quit and Done at the right.
    fn settings_hero(&mut self, ui: &mut Ui, host: &mut dyn Host, t: &Tokens, width: f32) -> bool {
        let mut close = false;
        let stack = width < 560.0;
        egui::Frame::new()
            .fill(theme::tint(t.accent, if t.dark { 0.09 } else { 0.07 }))
            .corner_radius(theme::R_PANEL)
            .inner_margin(egui::Margin::symmetric(theme::PAD as i8, 18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let actions = |this: &mut Self, ui: &mut Ui, host: &mut dyn Host, close: &mut bool| {
                    *close = widgets::button(ui, tl!("Done"), Kind::Primary, 90.0).clicked();
                    if this.caps.manage_apps && widgets::button(ui, tl!("Quit Nodalia Launcher"), Kind::Secondary, 0.0).clicked() {
                        host.quit();
                    }
                };
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new(crate::icons::nodalia_mark()).fit_to_exact_size(vec2(44.0, 44.0)));
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(widgets::heading(tl!("Settings"), theme::SHEET_TITLE, t.ink_strong));
                        widgets::caption(ui, &format!("Nodalia Launcher {}", env!("CARGO_PKG_VERSION")), t.faint);
                    });
                    if !stack {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| actions(self, ui, host, &mut close));
                    }
                });
                if stack {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| actions(self, ui, host, &mut close));
                }
            });
        close
    }

    /// The section list and the chosen section: a column of rows beside it, or chips above it.
    fn settings_sections(&mut self, ui: &mut Ui, host: &mut dyn Host, t: &Tokens, wide: bool, bottom: f32) {
        let sections: Vec<Section> = Section::ALL.into_iter().filter(|s| *s != Section::Install || self.caps.manage_apps).collect();
        if !sections.contains(&self.settings_section) {
            self.settings_section = Section::Language;
        }
        if wide {
            let nav_w = 232.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = theme::COLUMN_GAP;
                ui.vertical(|ui| {
                    ui.set_width(nav_w);
                    egui::Frame::new().fill(t.panel).corner_radius(theme::R_PANEL).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                        ui.set_width(nav_w - 20.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for s in &sections {
                            self.section_row(ui, *s, t);
                        }
                    });
                });
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    self.scrolling_sections(ui, host, t, bottom);
                });
            });
        } else {
            egui::ScrollArea::horizontal()
                .id_salt("settings-chips")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for s in &sections {
                            let selected = self.settings_section == *s;
                            let label = s.label();
                            let font = egui::FontId::new(13.0, theme::medium());
                            let w = ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), font.clone(), t.ink)).size().x + 24.0;
                            let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), egui::Sense::click());
                            let (fill, ink) = if selected {
                                (t.accent_wash, t.accent_ink)
                            } else if resp.hovered() {
                                (t.control_hover, t.ink)
                            } else {
                                (t.control, t.muted)
                            };
                            ui.painter().rect_filled(rect, theme::R_PILL, fill);
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, font, ink);
                            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                self.settings_section = *s;
                            }
                        }
                    });
                });
            ui.add_space(8.0);
            self.scrolling_sections(ui, host, t, bottom);
        }
    }

    /// The sections in a scroll area that ends at `bottom`, its bar in the brand colour.
    fn scrolling_sections(&mut self, ui: &mut Ui, host: &mut dyn Host, t: &Tokens, bottom: f32) {
        let height = (bottom - ui.cursor().top()).max(80.0);
        let saved = sheet::accent_scroll(ui, t, t.accent);
        egui::ScrollArea::vertical().id_salt("settings-body").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
            *ui.visuals_mut() = saved;
            ui.set_width(ui.available_width());
            self.section_body(ui, host);
        });
    }

    fn section_row(&mut self, ui: &mut Ui, section: Section, t: &Tokens) {
        let selected = self.settings_section == section;
        let label = section.label();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), egui::Sense::click());
        let p = ui.painter();
        if selected {
            p.rect_filled(rect, theme::R_CONTROL, t.sunken);
            p.rect_filled(
                egui::Rect::from_center_size(egui::pos2(rect.left() + 2.0, rect.center().y), vec2(3.0, 16.0)),
                egui::CornerRadius::same(2),
                t.accent,
            );
        } else if resp.hovered() {
            p.rect_filled(rect, theme::R_CONTROL, t.sunken.gamma_multiply(0.6));
        }
        let (ink, font) =
            if selected { (t.ink_strong, egui::FontId::new(14.0, theme::semibold())) } else { (t.muted, egui::FontId::new(14.0, theme::medium())) };
        let mut job = egui::text::LayoutJob::simple_singleline(label.to_string(), font, ink);
        job.wrap = egui::text::TextWrapping { max_width: rect.width() - 32.0, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
        let text = ui.fonts_mut(|f| f.layout_job(job));
        ui.painter().galley(egui::pos2(rect.left() + 16.0, rect.center().y - text.size().y / 2.0), text, ink);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.settings_section = section;
            self.settings_jump = Some(section);
        }
    }

    /// Every section, one under the other, each remembering where it was drawn so the list can
    /// scroll to it. The section last chosen is scrolled to once.
    fn section_body(&mut self, ui: &mut Ui, host: &mut dyn Host) {
        let wanted = self.settings_jump.take();
        for section in Section::ALL {
            let top = ui.cursor().top();
            match section {
                Section::Language => self.settings_language(ui),
                Section::Appearance => self.settings_appearance(ui),
                Section::Updates => self.settings_updates(ui),
                Section::Install => self.settings_install(ui, host),
                Section::Background => self.settings_background(ui, host),
                Section::Community => self.settings_community(ui),
            }
            if wanted == Some(section) {
                let rect = egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), top), egui::pos2(ui.max_rect().right(), top + 1.0));
                ui.scroll_to_rect(rect, Some(egui::Align::TOP));
            }
        }
    }

    /// The language picker. It changes the preference immediately but keeps this pass on a language
    /// that can be drawn now; a CJK face is installed by the next pass's font gate. When that face
    /// is unavailable, an English-only notice explains why the interface stays English.
    fn settings_language(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        let mut lang_code = self.settings.language.clone();
        let installed = self.cjk_font;
        sheet::panel_with_heading(ui, tl!("Language"), |ui, heading| {
            let width = ui.available_width();
            egui::ComboBox::from_id_salt("language")
                .selected_text(Settings::language_label(&lang_code, installed))
                .width(width)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut lang_code, Settings::LANGUAGE_AUTO.to_string(), tl!("Auto"));
                    for lang in crate::i18n::Lang::for_picker() {
                        ui.selectable_value(&mut lang_code, lang.code().to_string(), Settings::language_label(lang.code(), installed));
                    }
                })
                .response
                .labelled_by(heading);
        });
        if lang_code != self.settings.language {
            self.settings.language = lang_code;
            // A CJK face selected here is installed at the next pass's font gate; keep this pass on
            // a language that can be drawn now rather than asking for missing glyphs.
            crate::i18n::set_current(crate::app::drawable_lang(&self.settings.language, self.cjk_font));
            ui.ctx().request_repaint();
        }
        let pref = crate::i18n::Lang::from_pref(&self.settings.language);
        if pref.needs_cjk_font() && !theme::cjk_font_available(pref) {
            // In English on purpose: the language asked for can't be drawn.
            let text = "No font for this language was found on this system, so the interface stays in English. \
                        Installing one (for example Noto Sans CJK, Noto Sans Arabic, Noto Sans Hebrew or Noto Sans Georgian) and restarting fixes it.";
            ui.add(egui::Label::new(RichText::new(text).size(12.0).color(t.warn)).wrap());
            ui.add_space(14.0);
        }
    }

    /// Update scheduling and opt-ins. Values are written live; enabling automatic updates while the
    /// backend manages apps runs a pass over pending updates at once. The automatic-update checkbox
    /// is hidden on hosts that cannot manage apps.
    fn settings_updates(&mut self, ui: &mut Ui) {
        let launcher_id = nodalia_launcher_core::catalog::LAUNCHER_ID;
        self.request_versions(launcher_id);
        sheet::panel(ui, tl!("Updates"), |ui| {
            let mut every = self.settings.check_every;
            row(ui, tl!("Check for updates"), 150.0, &mut |ui, label| {
                egui::ComboBox::from_id_salt("every")
                    .selected_text(every.label())
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for e in CheckEvery::ALL {
                            ui.selectable_value(&mut every, e, e.label());
                        }
                    })
                    .response
                    .labelled_by(label);
            });
            self.settings.check_every = every;
            if self.caps.manage_apps
                && ui.checkbox(&mut self.settings.auto_update, tl!("Automatically download and install updates")).changed()
                && self.settings.auto_update
            {
                self.trigger_auto_updates();
            }
            if self.caps.manage_apps && self.settings.auto_update {
                let mut limited = self.settings.update_window.is_some();
                if ui.checkbox(&mut limited, tl!("Only update at certain hours")).changed() {
                    self.settings.update_window = limited.then_some((2, 6));
                }
                if let Some((mut from, mut to)) = self.settings.update_window {
                    ui.horizontal(|ui| {
                        ui.label(tl!("From"));
                        ui.add(egui::DragValue::new(&mut from).range(0..=23).suffix(":00"));
                        ui.label(tl!("to"));
                        ui.add(egui::DragValue::new(&mut to).range(0..=23).suffix(":00"));
                    });
                    self.settings.update_window = Some((from, to));
                }
            }
            if self.caps.manage_apps {
                ui.checkbox(&mut self.settings.update_on_close, tl!("Install waiting updates when I close the launcher"));
            }
            // Linux always batches (`Settings::updates_batched`), so there is nothing to choose.
            if self.caps.manage_apps && !cfg!(target_os = "linux") {
                ui.checkbox(&mut self.settings.batch_updates, tl!("Ask for permission once when updating all apps"));
                let mut at_once = self.settings.simultaneous_downloads.min(4);
                let no_limit = tl!("No limit").to_string();
                row(ui, tl!("Simultaneous downloads"), 150.0, &mut |ui, label| {
                    egui::ComboBox::from_id_salt("at_once")
                        .selected_text(if at_once == 0 { no_limit.clone() } else { at_once.to_string() })
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            for n in 1..=4 {
                                ui.selectable_value(&mut at_once, n, n.to_string());
                            }
                            ui.selectable_value(&mut at_once, 0, no_limit.clone());
                        })
                        .response
                        .labelled_by(label);
                });
                self.settings.simultaneous_downloads = at_once;
                note(ui, tl!("Downloads running together share your connection, so each one is slower."));
            }
            ui.checkbox(&mut self.settings.notify, tl!("Notify me when an installed app has an update"));
            ui.checkbox(&mut self.settings.prereleases, tl!("Include pre-releases (betas and release candidates)"));
            row(ui, tl!("Launcher version"), 200.0, &mut |ui, label| {
                self.version_combo(ui, launcher_id, &nodalia_launcher_core::catalog::LAUNCHER, 200.0, label);
                self.version_lock(ui, launcher_id);
            });
            self.launcher_version_notes(ui);
        });
    }

    /// Where apps go and in what format, for the desktop builds that manage installs.
    fn settings_install(&mut self, ui: &mut Ui, host: &mut dyn Host) {
        if !self.caps.manage_apps {
            return;
        }
        sheet::panel(ui, tl!("Default install folder"), |ui| {
            if self.custom_install_folders() {
                let mut folder = self.settings.install_locations.root.clone().unwrap_or_default();
                let default = self.suite_default_folder(host);
                Self::folder_field(ui, &mut folder, default.as_deref(), host);
                self.settings.install_locations.root = (!folder.is_empty()).then_some(folder);
                note(ui, tl!("New installs use this folder. Updates stay in their current location."));
                if self.platform.is_some_and(|p| p.os == Os::Linux) {
                    note(ui, tl!("On Linux, custom folders use AppImage format."));
                }
            } else {
                ui.label(tl!("The system manages install locations here."));
            }
        });

        if self.platform.is_some_and(|p| p.os == Os::Windows) {
            self.windows_kinds(ui);
        }

        if self.platform.is_some_and(|p| p.os == Os::Linux) {
            self.linux_kinds(ui);
        }
    }

    /// The Windows install-format chooser: an MSI or a portable ZIP.
    fn windows_kinds(&mut self, ui: &mut Ui) {
        sheet::panel(ui, tl!("Installing on Windows"), |ui| {
            let mut choice = self
                .settings
                .preferred_kinds
                .first()
                .copied()
                .filter(|kind| matches!(kind, PackageKind::Msi | PackageKind::PortableZip))
                .or(Some(PackageKind::Msi));
            let entries: Vec<String> =
                [PackageKind::Msi, PackageKind::PortableZip].iter().map(|kind| crate::i18n::t(kind.label()).to_string()).collect();
            let width = combo_width(ui, &entries);
            row(ui, tl!("Install new apps as"), width, &mut |ui, label| {
                let shown = choice.map_or_else(|| crate::i18n::t(PackageKind::Msi.label()), |kind| crate::i18n::t(kind.label()));
                egui::ComboBox::from_id_salt("windows-kind")
                    .selected_text(shown)
                    .width(width)
                    .show_ui(ui, |ui| {
                        for kind in [PackageKind::Msi, PackageKind::PortableZip] {
                            ui.selectable_value(&mut choice, Some(kind), crate::i18n::t(kind.label()));
                        }
                    })
                    .response
                    .labelled_by(label);
            });
            self.settings.preferred_kinds = choice.into_iter().collect();
            note(ui, tl!("Updates always use the format an app was installed with."));
        });
    }

    /// The Linux install-format chooser: system packages, Flatpak, AppImage, and the sandbox-only
    /// tarball, with the format the launcher itself runs with as the default suggestion.
    fn linux_kinds(&mut self, ui: &mut Ui) {
        sheet::panel(ui, tl!("Installing on Linux"), |ui| {
            let is_flatpak = crate::settings::is_flatpak_sandbox();
            let is_appimage = crate::settings::is_appimage();
            let default_kind = if is_flatpak {
                Some(PackageKind::Flatpak)
            } else if is_appimage {
                Some(PackageKind::AppImage)
            } else {
                None
            };
            let mut choice = self.settings.preferred_kinds.first().copied().or(default_kind);
            let mut entries: Vec<String> =
                [PackageKind::Deb, PackageKind::Rpm, PackageKind::ArchPkg, PackageKind::Flatpak, PackageKind::AppImage, PackageKind::TarGz]
                    .iter()
                    .map(|kind| crate::i18n::t(kind.label()).to_string())
                    .collect();
            entries.push(tl!("System package (recommended)").to_string());
            let width = combo_width(ui, &entries);
            row(ui, tl!("Install new apps as"), width, &mut |ui, label| {
                let default_label = match default_kind {
                    Some(k) => crate::i18n::t(k.label()),
                    None => tl!("System package (recommended)"),
                };
                let shown = choice.map_or(default_label, |k| crate::i18n::t(k.label()));
                egui::ComboBox::from_id_salt("kind")
                    .selected_text(shown)
                    .width(width)
                    .show_ui(ui, |ui| {
                        if !is_flatpak && !is_appimage {
                            ui.selectable_value(&mut choice, None, tl!("System package (recommended)"));
                        }
                        for k in [PackageKind::Deb, PackageKind::Rpm, PackageKind::ArchPkg, PackageKind::Flatpak, PackageKind::AppImage] {
                            ui.selectable_value(&mut choice, Some(k), crate::i18n::t(k.label()));
                        }
                        // The tarball is unpacked and run inside the launcher's own sandbox, so it
                        // is only ever on offer there (as the fallback when the host has no Flatpak).
                        if is_flatpak {
                            ui.selectable_value(&mut choice, Some(PackageKind::TarGz), crate::i18n::t(PackageKind::TarGz.label()));
                        }
                    })
                    .response
                    .labelled_by(label);
            });
            self.settings.preferred_kinds = choice.into_iter().collect();
            note(ui, tl!("Updates always use the format an app was installed with."));
        });
    }

    /// Tray, desktop and login-item choices. The whole panel is omitted when the host cannot manage
    /// apps or has no tray, desktops and login item; a failed login-item change becomes a UI toast
    /// instead of being ignored.
    fn settings_background(&mut self, ui: &mut Ui, host: &mut dyn Host) {
        // Nothing to show on a host with no tray, desktops or login item: no empty box.
        if !self.caps.manage_apps || !(host.has_tray() || host.has_desktops() || host.login_item().is_some()) {
            return;
        }
        sheet::panel(ui, tl!("Running in the background"), |ui| {
            if host.has_tray() {
                ui.checkbox(&mut self.settings.close_to_tray, tl!("Keep running in the tray when the window is closed"));
            }
            if host.has_desktops() {
                ui.checkbox(&mut self.settings.show_on_current_desktop, tl!("Show the window on the current desktop")).on_hover_text(tl!(
                    "When on, opening the launcher from the menu bar brings its window to the desktop you're on. When off, macOS switches you to the desktop the window was on."
                ));
                ui.add_enabled_ui(host.has_tray() && self.settings.close_to_tray, |ui| {
                    ui.checkbox(&mut self.settings.hide_from_dock_when_hidden, tl!("Hide Nodalia Launcher from the Dock while in the background"));
                });
            }
            if let Some(mut on) = host.login_item()
                && ui.checkbox(&mut on, tl!("Start Nodalia Launcher when I log in")).changed()
                && let Err(e) = host.set_login_item(on)
            {
                self.toast_from_ui(fmt(tl!("Couldn't change the login item: {e}"), &[("e", &e)]), true);
            }
        });
    }

    /// Links to the website, GitHub, the issue tracker and the donation page, opened through the
    /// safe external-link path; it queues no app actions.
    fn settings_community(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        sheet::panel(ui, tl!("Community"), |ui| {
            ui.label(RichText::new(tl!("Questions, ideas and news from the Nodalia team")).color(t.muted));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                use nodalia_launcher_core::catalog::{DONATE_URL, GITHUB_URL, ISSUES_URL, WEBSITE_URL};
                for (label, url, kind) in [
                    (tl!("Website"), WEBSITE_URL, Kind::Primary),
                    (tl!("GitHub"), GITHUB_URL, Kind::Secondary),
                    (tl!("Report an issue"), ISSUES_URL, Kind::Secondary),
                    (tl!("Support Nodalia"), DONATE_URL, Kind::Secondary),
                ] {
                    if widgets::button(ui, label, kind, 0.0).on_hover_text(url).clicked() {
                        widgets::open_external_link(ui.ctx(), url);
                    }
                }
            });
        });
    }

    fn settings_appearance(&mut self, ui: &mut Ui) {
        let mut theme_choice = self.settings.theme;
        sheet::panel(ui, tl!("Appearance"), |ui| {
            ui.horizontal(|ui| {
                widgets::cells(ui, &mut theme_choice, &ThemeChoice::ALL.map(|c| (c, Cell { label: c.label(), tip: c.label(), count: None })));
            });
            if cfg!(target_os = "linux") {
                ui.checkbox(&mut self.settings.system_window_controls, tl!("Use the desktop's own window controls"));
            }
        });
        self.settings.theme = theme_choice;
    }
}
