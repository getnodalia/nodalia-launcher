//! The Accounts page: where the person sets up their cloud and their AI assistant once, for every
//! Nodalia app. There is no protocol between the launcher and the apps; they share files: the
//! cloud accounts in `nodalia/cloud.json` (the passwords in the system keychain) and the assistant's
//! choices in `nodalia/assistant.json` (the keys in the keychain). An app that has its own
//! choice in its own preferences keeps it.
//!
//! Invariants: nothing here blocks the interface (the keychain and the network are asked on
//! their own threads); a password or a key is never shown again, written to a file or logged;
//! the page only exists in the desktop build, since a browser has neither a keychain nor sockets.

use egui::Ui;

use crate::app::{Host, LauncherUi};

/// What the Accounts page remembers between frames.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct Page {
    state: Option<native::State>,
}

/// A browser has no accounts to manage.
#[cfg(target_arch = "wasm32")]
#[derive(Default)]
pub(crate) struct Page;

impl LauncherUi {
    /// The Accounts page.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn accounts_page(&mut self, ui: &mut Ui, host: &mut dyn Host) {
        let ctx = ui.ctx().clone();
        self.accounts_state.state.get_or_insert_with(|| native::State::new(&ctx)).show(ui, host);
    }

    /// The Accounts page: none in a browser, and nothing leads here.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn accounts_page(&mut self, _ui: &mut Ui, _host: &mut dyn Host) {}
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::sync::mpsc::{Receiver, channel};

    use egui::{FontId, RichText, Ui};
    use nodalia_assistant::{Approval, KeyState, Keys, Provider, Settings};
    use nodalia_cloud::{Account, Accounts, AddressSafety, Kind as CloudKind, address_safety, secrets};

    use crate::app::Host;
    use crate::i18n::fmt;
    use crate::sheet;
    use crate::theme::{self, Tokens};
    use crate::widgets::{self, Cell, Kind};

    const ACCOUNT: &str = "https://cuenta.getnodalia.com/cuenta/";
    const CREATE: &str = "https://cuenta.getnodalia.com/cuenta/#crear";
    const DAV: &str = "https://cuenta.getnodalia.com/dav/";

    /// A line under a form: what happened, and whether it was bad.
    struct Notice {
        text: String,
        bad: bool,
    }

    /// An account being added or edited.
    struct Form {
        /// The account being edited; `None` for a new one.
        editing: Option<Account>,
        kind: CloudKind,
        name: String,
        address: String,
        user: String,
        /// Typed now; empty keeps what the keychain has.
        password: String,
    }

    impl Form {
        fn nodalia() -> Self {
            let mut form = Self::new(None);
            form.name = "Nodalia Cloud".into();
            form.address = DAV.into();
            form
        }

        fn new(account: Option<&Account>) -> Form {
            match account {
                Some(a) => Form {
                    editing: Some(a.clone()),
                    kind: a.kind,
                    name: a.name.clone(),
                    address: a.address.clone(),
                    user: a.user.clone(),
                    password: String::new(),
                },
                None => Form {
                    editing: None,
                    kind: CloudKind::WebDav,
                    name: String::new(),
                    address: String::new(),
                    user: String::new(),
                    password: String::new(),
                },
            }
        }

        /// The account the form describes, or why it is not one yet.
        fn account(&self) -> Result<Account, &'static str> {
            let address = self.address.trim();
            if address.is_empty() {
                return Err(match self.kind {
                    CloudKind::WebDav => tl!("Enter the server address."),
                    CloudKind::Folder => tl!("Choose the folder."),
                });
            }
            if self.kind == CloudKind::WebDav && address_safety(address) == AddressSafety::Refused {
                return Err(tl!("Use an https:// address. http:// works only for a server on your own network."));
            }
            if self.kind == CloudKind::WebDav && has_userinfo(address) {
                return Err(tl!("Put the user name and password in their own fields, not in the address."));
            }
            if let Some(old) = &self.editing
                && self.kind == CloudKind::WebDav
                && (old.address != address.trim_end_matches('/') || old.user != self.user.trim())
                && self.password.is_empty()
            {
                return Err(tl!("Password"));
            }
            let name = if self.name.trim().is_empty() { default_name(self.kind, address) } else { self.name.trim().to_string() };
            let user = if self.kind == CloudKind::WebDav { self.user.as_str() } else { "" };
            let mut account = Account::new(self.kind, &name, address, user);
            if let Some(old) = &self.editing {
                account.id = old.id.clone();
                account.root = old.root.clone();
            }
            Ok(account)
        }
    }

    /// True when a URL carries `user:password@` before the host.
    fn has_userinfo(address: &str) -> bool {
        let rest = address.split_once("://").map_or(address, |(_, r)| r);
        rest.split(['/', '?', '#']).next().is_some_and(|authority| authority.contains('@'))
    }

    /// A name for an account the person did not name: the server's host, or the folder's name.
    fn default_name(kind: CloudKind, address: &str) -> String {
        let trimmed = address.trim_end_matches(['/', '\\']);
        match kind {
            CloudKind::WebDav => trimmed.split("://").last().unwrap_or(trimmed).split('/').next().unwrap_or(trimmed).to_string(),
            CloudKind::Folder => trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).to_string(),
        }
    }

    /// Writes the assistant's choices over what the file already holds, so a key another program
    /// keeps there (which app manages it, the cloud choice) survives. The file holds no secret.
    fn save_assistant_file(settings: &Settings) -> std::io::Result<()> {
        let Some(path) = nodalia_assistant::settings::default_path() else { return Ok(()) };
        let mut file = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .filter(serde_json::Value::is_object)
            .unwrap_or_else(|| serde_json::json!({}));
        merge(&mut file, settings.to_json());
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = path.with_extension(format!("json.{}.{n}.tmp", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec_pretty(&file)?)?;
        std::fs::rename(&tmp, &path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    /// Puts every key of `new` into `old`, leaving the keys `new` does not have.
    fn merge(old: &mut serde_json::Value, new: serde_json::Value) {
        if let (Some(old), serde_json::Value::Object(new)) = (old.as_object_mut(), new) {
            old.extend(new);
        }
    }

    /// What a background thread found.
    enum Outcome {
        Tested(Result<(), String>),
        Connected(Result<Account, String>),
        Saved(Result<(), String>),
    }

    pub(super) struct State {
        accounts: Accounts,
        form: Option<Form>,
        notice: Option<Notice>,
        busy: Option<Receiver<Outcome>>,
        assistant: Settings,
        keys: Keys,
        /// The key being typed; applied with Save key.
        key_input: String,
        ctx: egui::Context,
    }

    impl State {
        pub(super) fn new(ctx: &egui::Context) -> State {
            let wake = ctx.clone();
            let mut keys = Keys::new(std::sync::Arc::new(move || wake.request_repaint()));
            let assistant = Settings::load();
            keys.ensure(assistant.provider);
            State { accounts: Accounts::load(), form: None, notice: None, busy: None, assistant, keys, key_input: String::new(), ctx: ctx.clone() }
        }

        pub(super) fn show(&mut self, ui: &mut Ui, host: &mut dyn Host) {
            self.poll();
            let t = Tokens::get(ui.ctx());
            ui.add_space(4.0);
            ui.label(RichText::new(tl!("Accounts")).font(FontId::new(30.0, theme::display())).color(t.ink_strong));
            ui.add_space(6.0);
            ui.label(RichText::new(tl!("Set up your cloud and your AI assistant here once and every Nodalia app uses them. An app can still choose its own in its preferences.")).color(t.muted));
            ui.add_space(14.0);
            sheet::panel(ui, tl!("Cloud"), |ui| self.cloud(ui, &t, host));
            sheet::panel(ui, tl!("AI assistant"), |ui| self.assistant(ui, &t));
            ui.add_space(10.0);
        }

        /// Applies what the background threads found.
        fn poll(&mut self) {
            if self.keys.poll() {
                self.ctx.request_repaint();
            }
            let Some(rx) = &self.busy else { return };
            match rx.try_recv() {
                Ok(Outcome::Connected(result)) => {
                    self.busy = None;
                    match result {
                        Err(detail) => self.notice = Some(Notice {
                            text: fmt(tl!("The connection failed: {detail}"), &[("detail", &detail)]),
                            bad: true,
                        }),
                        Ok(account) => {
                            let id = account.id.clone();
                            if self.change_accounts(move |a| {
                                if a.default_account().is_none() {
                                    a.default = Some(id);
                                }
                                a.upsert(account);
                            }) {
                                self.form = None;
                                self.notice = Some(Notice { text: tl!("The connection works.").into(), bad: false });
                            }
                        }
                    }
                }
                Ok(Outcome::Tested(result)) => {
                    self.notice = Some(match result {
                        Ok(()) => Notice { text: tl!("The connection works.").to_string(), bad: false },
                        Err(detail) => Notice { text: fmt(tl!("The connection failed: {detail}"), &[("detail", &detail)]), bad: true },
                    });
                    self.busy = None;
                }
                Ok(Outcome::Saved(result)) => {
                    if let Err(detail) = result {
                        self.notice = Some(Notice {
                            text: fmt(tl!("The password could not be kept in the keychain: {detail}"), &[("detail", &detail)]),
                            bad: true,
                        });
                    }
                    self.busy = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.busy = None,
            }
        }

        fn cloud(&mut self, ui: &mut Ui, t: &Tokens, host: &mut dyn Host) {
            if self.form.is_none() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Nodalia Cloud");
                    if widgets::button(ui, tl!("Sign in"), Kind::Secondary, 0.0).clicked() {
                        self.form = Some(Form::nodalia());
                        self.notice = None;
                        widgets::open_external_link(ui.ctx(), ACCOUNT);
                    }
                    widgets::caption_link(ui, tl!("Create account"), CREATE);
                });
                ui.add_space(10.0);
            }
            if self.accounts.accounts.is_empty() && self.form.is_none() {
                ui.label(
                    RichText::new(tl!(
                        "No cloud yet. Connect your own WebDAV server (Nextcloud, ownCloud, a NAS) or a folder that another program keeps in sync."
                    ))
                    .color(t.muted),
                );
                ui.add_space(10.0);
            }
            let mut make_default = None;
            let mut edit = None;
            let mut remove = None;
            let idle = self.busy.is_none();
            let default_id = self.accounts.default_account().map(|a| a.id.clone());
            for account in &self.accounts.accounts {
                let is_default = default_id.as_deref() == Some(account.id.as_str());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&account.name).font(FontId::new(14.0, theme::semibold())).color(t.ink_strong));
                            if is_default {
                                widgets::tag(ui, tl!("Default"), t.accent_wash, t.accent_ink);
                            }
                        });
                        let what = match account.kind {
                            CloudKind::WebDav => tl!("WebDAV server"),
                            CloudKind::Folder => tl!("Synced folder"),
                        };
                        widgets::caption_elided(ui, &format!("{what} · {}", account.address), t.faint, (ui.available_width() - 260.0).max(120.0));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(idle, |ui| {
                            if widgets::button(ui, tl!("Remove"), Kind::Secondary, 0.0).clicked() {
                                remove = Some(account.id.clone());
                            }
                            if widgets::button(ui, tl!("Edit"), Kind::Secondary, 0.0).clicked() {
                                edit = Some(account.clone());
                            }
                            if !is_default && widgets::button(ui, tl!("Make default"), Kind::Secondary, 0.0).clicked() {
                                make_default = Some(account.id.clone());
                            }
                        });
                    });
                });
                ui.add_space(8.0);
            }
            if let Some(id) = make_default {
                self.change_accounts(|a| a.default = Some(id));
            }
            if let Some(account) = edit {
                self.form = Some(Form::new(Some(&account)));
                self.notice = None;
            }
            if let Some(id) = remove {
                let removed = id.clone();
                // The list is saved first: a failed save must not leave an account without its password.
                if self.change_accounts(move |a| {
                    a.remove(&removed);
                }) {
                    // The keychain may ask, so not on this thread; a failure is reported when it lands.
                    let (tx, rx) = channel();
                    let ctx = self.ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(Outcome::Saved(secrets::forget(&id).map_err(|e| e.to_string())));
                        ctx.request_repaint();
                    });
                    self.busy = Some(rx);
                }
            }
            if self.form.is_some() {
                self.form_ui(ui, t, host);
            } else if widgets::button(ui, tl!("Add account"), Kind::Primary, 0.0).clicked() {
                self.form = Some(Form::new(None));
                self.notice = None;
            }
            self.show_notice(ui, t);
        }

        fn show_notice(&self, ui: &mut Ui, t: &Tokens) {
            if let Some(notice) = &self.notice {
                ui.add_space(8.0);
                ui.label(RichText::new(&notice.text).color(if notice.bad { t.bad } else { t.good }));
            }
        }

        fn form_ui(&mut self, ui: &mut Ui, t: &Tokens, host: &mut dyn Host) {
            let Some(form) = self.form.as_mut() else { return };
            if form.editing.is_none() {
                widgets::cells(
                    ui,
                    &mut form.kind,
                    &[
                        (CloudKind::WebDav, Cell { label: tl!("WebDAV server"), tip: tl!("WebDAV server"), count: None }),
                        (CloudKind::Folder, Cell { label: tl!("Synced folder"), tip: tl!("Synced folder"), count: None }),
                    ],
                );
                ui.add_space(10.0);
            }
            let field = |ui: &mut Ui, label: &str, value: &mut String, hint: &str, secret: bool| {
                let name = ui.label(label);
                ui.add(
                    egui::TextEdit::singleline(value)
                        .id_salt(label)
                        .password(secret)
                        .hint_text(hint)
                        .background_color(Tokens::get(ui.ctx()).control)
                        .margin(egui::Margin::symmetric(10, 8))
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(name.id);
                ui.add_space(6.0);
            };
            field(ui, tl!("Name"), &mut form.name, "", false);
            match form.kind {
                CloudKind::WebDav => {
                    field(ui, tl!("Server address"), &mut form.address, "https://cloud.example.com/remote.php/dav/files/ana", false);
                    if address_safety(form.address.trim()) == AddressSafety::LocalPlain {
                        ui.label(RichText::new(tl!("This server is not encrypted. Use it only on your own network.")).size(12.0).color(t.warn));
                    }
                    field(ui, tl!("User name"), &mut form.user, "", false);
                    let hint = if form.editing.is_some() { tl!("Leave empty to keep the saved password") } else { "" };
                    let key = if form.address.trim_end_matches('/') == DAV.trim_end_matches('/') {
                        tl!("Device key")
                    } else {
                        tl!("Password")
                    };
                    field(ui, key, &mut form.password, hint, true);
                    ui.label(RichText::new(tl!("The password stays in your system's keychain.")).size(12.0).color(t.muted));
                }
                CloudKind::Folder => {
                    field(ui, tl!("Folder"), &mut form.address, "", false);
                    if widgets::button(ui, tl!("Browse…"), Kind::Secondary, 100.0).clicked()
                        && let Some(folder) = host.pick_folder(if form.address.is_empty() { None } else { Some(form.address.as_str()) })
                    {
                        form.address = folder;
                    }
                }
            }
            ui.add_space(10.0);
            let (mut test, mut save, mut cancel) = (false, false, false);
            let waiting = self.busy.is_some();
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!waiting, |ui| {
                    save = widgets::button(ui, tl!("Save"), Kind::Primary, 90.0).clicked();
                });
                ui.add_enabled_ui(!waiting, |ui| {
                    test = widgets::button(ui, tl!("Test connection"), Kind::Secondary, 0.0).clicked();
                });
                cancel = widgets::button(ui, tl!("Cancel"), Kind::Secondary, 90.0).clicked();
            });
            if cancel {
                self.form = None;
                self.notice = None;
            } else if test {
                self.test();
            } else if save {
                self.save_form();
            }
        }

        /// Asks the server (or looks in the folder) on its own thread.
        fn test(&mut self) {
            let Some(form) = &self.form else { return };
            let account = match form.account() {
                Ok(account) => account,
                Err(why) => {
                    self.notice = Some(Notice { text: why.to_string(), bad: true });
                    return;
                }
            };
            let typed = form.password.clone();
            let editing = form.editing.is_some();
            let (tx, rx) = channel();
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                let result = (|| {
                    let password = if !typed.is_empty() {
                        Some(typed)
                    } else if editing && account.kind == CloudKind::WebDav {
                        secrets::password(&account.id).map_err(|e| e.to_string())?
                    } else {
                        None
                    };
                    let backend = account.connect(password.as_deref()).map_err(|e| e.to_string())?;
                    backend.list(&nodalia_cloud::CloudPath::root()).map(|_| ()).map_err(|e| e.to_string())
                })();
                let _ = tx.send(Outcome::Tested(result));
                ctx.request_repaint();
            });
            self.busy = Some(rx);
            self.notice = None;
        }

        fn save_form(&mut self) {
            let Some(form) = &self.form else { return };
            let account = match form.account() {
                Ok(account) => account,
                Err(why) => {
                    self.notice = Some(Notice { text: why.to_string(), bad: true });
                    return;
                }
            };
            let typed = form.password.clone();
            if form.kind == CloudKind::WebDav && form.editing.is_none()
                && account.address.trim_end_matches('/') == DAV.trim_end_matches('/')
            {
                let (tx, rx) = channel();
                let ctx = self.ctx.clone();
                std::thread::spawn(move || {
                    let result = (|| {
                        let backend = account.connect(Some(&typed)).map_err(|e| e.to_string())?;
                        backend.list(&nodalia_cloud::CloudPath::root()).map_err(|e| e.to_string())?;
                        secrets::set_password(&account.id, &typed).map_err(|e| e.to_string())?;
                        Ok(account)
                    })();
                    let _ = tx.send(Outcome::Connected(result));
                    ctx.request_repaint();
                });
                self.busy = Some(rx);
                return;
            }
            if form.kind == CloudKind::WebDav && !typed.is_empty() {
                let (tx, rx) = channel();
                let (id, ctx) = (account.id.clone(), self.ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(Outcome::Saved(secrets::set_password(&id, &typed).map_err(|e| e.to_string())));
                    ctx.request_repaint();
                });
                self.busy = Some(rx);
            }
            let id = account.id.clone();
            if self.change_accounts(move |a| {
                if a.default_account().is_none() {
                    a.default = Some(id);
                }
                a.upsert(account);
            }) {
                self.form = None;
                self.notice = None;
            }
        }

        /// Applies `change` to the list as the file holds it now (another program or window may have
        /// edited it) and saves. On failure the list on screen is what the file holds and the
        /// problem is shown. Returns whether it was saved.
        fn change_accounts(&mut self, change: impl FnOnce(&mut Accounts)) -> bool {
            let mut fresh = Accounts::load();
            change(&mut fresh);
            let saved = fresh.save();
            self.accounts = if saved.is_ok() { fresh } else { Accounts::load() };
            match saved {
                Ok(()) => true,
                Err(e) => {
                    self.notice = Some(Notice { text: fmt(tl!("Could not save: {detail}"), &[("detail", &e.to_string())]), bad: true });
                    false
                }
            }
        }

        fn save_assistant(&mut self) {
            if let Err(e) = save_assistant_file(&self.assistant) {
                self.notice = Some(Notice { text: fmt(tl!("Could not save: {detail}"), &[("detail", &e.to_string())]), bad: true });
            }
        }

        fn assistant(&mut self, ui: &mut Ui, t: &Tokens) {
            let before = self.assistant.clone();
            let mut on = self.assistant.enabled;
            if ui.checkbox(&mut on, tl!("Show the assistant in the apps")).changed() {
                self.assistant.enabled = on;
            }
            ui.add_space(8.0);
            let provider = self.assistant.provider;
            let name = ui.label(tl!("Provider"));
            egui::ComboBox::from_id_salt("assistant_provider")
                .selected_text(provider.name())
                .width(240.0)
                .show_ui(ui, |ui| {
                    for p in Provider::ALL {
                        ui.selectable_value(&mut self.assistant.provider, p, p.name());
                    }
                })
                .response
                .labelled_by(name.id);
            if self.assistant.provider != provider {
                self.keys.ensure(self.assistant.provider);
                self.key_input.clear();
            }
            let provider = self.assistant.provider;
            ui.add_space(8.0);
            let name = ui.label(tl!("Model"));
            let mut model = self.assistant.model();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut model)
                        .id_salt("assistant_model")
                        .background_color(t.control)
                        .margin(egui::Margin::symmetric(10, 8))
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(name.id)
                .changed()
            {
                self.assistant.set_model(&model);
            }
            if provider.custom_address() || provider == Provider::Ollama {
                ui.add_space(8.0);
                let name = ui.label(tl!("Server address"));
                let mut address = self.assistant.address();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut address)
                            .id_salt("assistant_address")
                            .background_color(t.control)
                            .margin(egui::Margin::symmetric(10, 8))
                            .desired_width(f32::INFINITY),
                    )
                    .labelled_by(name.id)
                    .changed()
                {
                    self.assistant.set_address(&address);
                }
            }
            if provider.needs_key() || provider == Provider::Custom {
                ui.add_space(8.0);
                let name = ui.label(tl!("API key"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.key_input)
                        .id_salt("assistant_key")
                        .password(true)
                        .background_color(t.control)
                        .margin(egui::Margin::symmetric(10, 8))
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(name.id);
                let (state, color) = match self.keys.state(provider) {
                    KeyState::Loading => (tl!("Checking the keychain…"), t.muted),
                    KeyState::Missing => (tl!("No key saved"), t.muted),
                    KeyState::Stored => (tl!("A key is saved in the keychain"), t.good),
                    KeyState::SessionOnly => (tl!("The keychain is not available: the key lasts until the launcher closes"), t.warn),
                };
                ui.label(RichText::new(state).size(12.0).color(color));
                if let Some(problem) = &self.keys.problem {
                    ui.label(RichText::new(problem).size(12.0).color(t.bad));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if widgets::button(ui, tl!("Save key"), Kind::Secondary, 0.0).clicked() && !self.key_input.trim().is_empty() {
                        self.keys.set(provider, &self.key_input);
                        self.key_input.clear();
                    }
                    if self.keys.state(provider) != KeyState::Missing && widgets::button(ui, tl!("Remove key"), Kind::Secondary, 0.0).clicked() {
                        self.keys.set(provider, "");
                        self.key_input.clear();
                    }
                });
            }
            ui.add_space(10.0);
            ui.label(tl!("Changes to the document"));
            let mut approval = self.assistant.approval;
            ui.horizontal(|ui| {
                widgets::cells(
                    ui,
                    &mut approval,
                    &[
                        (Approval::Ask, Cell { label: tl!("Ask first"), tip: tl!("Ask first"), count: None }),
                        (Approval::Auto, Cell { label: tl!("Apply as it goes"), tip: tl!("Apply as it goes"), count: None }),
                    ],
                );
            });
            self.assistant.approval = approval;
            if self.assistant != before {
                self.save_assistant();
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn form(kind: CloudKind, address: &str) -> Form {
            Form { editing: None, kind, name: String::new(), address: address.into(), user: "ana".into(), password: String::new() }
        }

        #[test]
        fn hosted_account_is_explicit_and_never_retargets_a_saved_key() {
            let a = Form::nodalia().account().unwrap();
            assert_eq!(a.address, DAV.trim_end_matches('/'));
            let mut edit = Form::new(Some(&a));
            edit.address = "https://private.example/dav/".into();
            assert!(edit.account().is_err());
            assert!(Form::new(None).address.is_empty());
        }

        #[test]
        fn a_form_without_an_address_is_not_an_account() {
            assert!(form(CloudKind::WebDav, "  ").account().is_err());
            assert!(form(CloudKind::Folder, "").account().is_err());
        }

        #[test]
        fn a_password_is_never_offered_to_an_insecure_address() {
            assert!(form(CloudKind::WebDav, "http://example.com/dav").account().is_err());
            assert!(form(CloudKind::WebDav, "http://192.168.1.4/dav").account().is_ok());
            assert!(form(CloudKind::WebDav, "https://cloud.example.com/dav").account().is_ok());
        }

        #[test]
        fn an_unnamed_account_takes_the_host_or_the_folder_name() {
            let a = form(CloudKind::WebDav, "https://cloud.example.com/remote.php/dav").account().unwrap();
            assert_eq!(a.name, "cloud.example.com");
            let b = form(CloudKind::Folder, "/home/ana/Nextcloud/").account().unwrap();
            assert_eq!(b.name, "Nextcloud");
            assert_eq!(b.user, "", "a folder has no user name");
        }

        #[test]
        fn saving_the_assistant_keeps_keys_it_does_not_know() {
            let mut file = serde_json::json!({ "managed_by": "office", "provider": "openai", "cloud": false });
            merge(&mut file, Settings::default().to_json());
            assert_eq!(file["managed_by"], "office");
            assert_eq!(file["cloud"], false);
            assert_eq!(file["provider"], "claude", "what the person chose here wins");
        }

        #[test]
        fn an_address_with_credentials_in_it_is_refused() {
            assert!(has_userinfo("https://ana:secret@cloud.example.com/dav"));
            assert!(!has_userinfo("https://cloud.example.com/dav?next=a@b"));
            assert!(form(CloudKind::WebDav, "https://ana:pw@cloud.example.com/dav").account().is_err());
            assert!(form(CloudKind::Folder, "/home/ana/me@work").account().is_ok());
        }

        #[test]
        fn editing_keeps_the_account_id_and_root() {
            let old = Account::new(CloudKind::WebDav, "Home", "https://nas.lan/dav", "ana");
            let mut f = Form::new(Some(&old));
            f.name = "Home NAS".into();
            let new = f.account().unwrap();
            assert_eq!((new.id.as_str(), new.name.as_str()), (old.id.as_str(), "Home NAS"));
            assert_eq!(new.root, old.root);
        }
    }
}
