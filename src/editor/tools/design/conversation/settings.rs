//! A key is scoped to one saved provider and URL. Editing an address never
//! tries an existing key against the new address, even during discovery.
use super::*;
use crate::chat::config::{self, Api, Auth, OLLAMA, OPENAI, Providers};
use crate::chat::credentials;

pub(super) struct Settings {
    providers: Providers,
    keys: HashMap<(String, String), Secret>,
    form: Option<Form>,
    pub forget_chats: Option<(String, bool)>,
    pub(super) error: String,
}

struct Form {
    original: Option<Profile>,
    profile: Profile,
    key: Secret,
    keep: bool,
    remove: bool,
    error: String,
    models: Vec<String>,
    filter: String,
    job: Option<Task<Update>>,
    listing: bool,
}

enum Update {
    Listed(Vec<String>),
    Saved(Providers, Option<Secret>),
    Removed(Providers),
    Forgotten,
}

fn identity(profile: &Profile) -> (String, String) {
    (profile.name.clone(), profile.base_url.clone())
}

fn keyring_available() -> bool {
    !std::path::Path::new("/.flatpak-info").exists()
}

impl Default for Settings {
    fn default() -> Self {
        let (providers, error) = match Providers::load() {
            Ok(p) => (p, String::new()),
            Err(e) => (Providers::default(), e),
        };
        let mut settings = Self {
            providers,
            keys: HashMap::new(),
            form: None,
            forget_chats: None,
            error,
        };
        if settings.needs_setup() || !settings.error.is_empty() {
            settings.edit();
        }
        settings
    }
}

impl Settings {
    pub fn profile(&self) -> &Profile {
        self.providers.current()
    }
    pub fn key(&self) -> Option<Secret> {
        self.keys.get(&identity(self.profile())).cloned()
    }
    pub fn editing(&self) -> bool {
        self.form.is_some()
    }
    pub(super) fn has_pending_changes(&self) -> bool {
        let Some(form) = &self.form else {
            return false;
        };
        // A missing session key opens the form automatically and resets its
        // authentication choice. Simply viewing that form is safe to leave.
        let mut initial = form.original.clone().unwrap_or_default();
        if form.original.is_some() && self.missing_key() {
            initial.auth = Auth::None;
        }
        form.job.is_some() || !form.key.is_empty() || form.profile != initial
    }
    fn missing_key(&self) -> bool {
        let p = self.profile();
        match p.auth {
            Auth::Session => !self.keys.contains_key(&identity(p)),
            Auth::Environment => !p.has_environment_key(),
            Auth::Keyring => !keyring_available(),
            Auth::None => config::endpoint(&p.base_url).is_ok_and(|base| base.as_str() == OPENAI),
        }
    }
    pub(super) fn needs_setup(&self) -> bool {
        self.profile().model.is_empty() || self.missing_key()
    }
    fn edit(&mut self) {
        let mut form = Form::new(Some(self.profile().clone()));
        // A GUI launch may lack the shell's environment. Keep the saved
        // profile unchanged until the user actually chooses a replacement.
        if self.missing_key() {
            form.reset_key();
        }
        self.form = Some(form);
    }
    pub fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let mut active = self.providers.active;
            let name = self.profile().name.clone();
            let button = tr("Settings");
            let button_width = ui
                .painter()
                .layout_no_wrap(
                    button.into(),
                    egui::TextStyle::Button.resolve(ui.style()),
                    INK,
                )
                .size()
                .x
                + 25.;
            egui::ComboBox::from_id_salt("provider-switch")
                .selected_text(format!("{}  ·  {}", name, self.profile().model))
                .width(
                    (ui.available_width() - button_width - ui.spacing().item_spacing.x).max(125.),
                )
                .truncate()
                .show_ui(ui, |ui| {
                    ui.set_max_width(320.);
                    for (n, p) in self.providers.profiles.iter().enumerate() {
                        ui.selectable_value(&mut active, n, format!("{}  ·  {}", p.name, p.model));
                    }
                    ui.separator();
                    if ui.button(tr("Add provider…")).clicked() {
                        ui.close();
                        self.form = Some(Form::new(None));
                    }
                })
                .response
                .on_hover_text(&self.profile().base_url);
            if active != self.providers.active {
                let mut next = self.providers.clone();
                next.active = active;
                match next.save() {
                    Ok(()) => {
                        self.providers = next;
                        self.error.clear();
                        if self.needs_setup() {
                            self.edit();
                        }
                    }
                    Err(e) => self.error = e,
                }
            }
            if ui.button(button).clicked() {
                self.edit();
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(RED, locale::notice(&self.error));
        }
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        let Some(mut form) = self.form.take() else {
            return;
        };
        let old_key = self.key();
        let initial = self.profile().model.is_empty();
        if let Some(result) = form.job.as_mut().and_then(|j| j.poll(ui.ctx())) {
            form.job = None;
            form.listing = false;
            match result {
                Err(e) => form.error = e,
                Ok(Update::Listed(list)) => {
                    form.models = list;
                    form.filter.clear();
                    if form.models.len() == 1 && form.profile.model.is_empty() {
                        form.profile.model = form.models[0].clone();
                    }
                }
                Ok(Update::Saved(updated, key)) => {
                    if let Some(old) = &form.original {
                        let replacing_key = !form.key.is_empty() && !self.missing_key();
                        self.keys.remove(&identity(old));
                        if identity(old) != identity(updated.current())
                            || old.auth != updated.current().auth
                            || replacing_key
                        {
                            self.forget_chats = Some((old.name.clone(), false));
                        }
                    }
                    if let Some(key) = key {
                        self.keys.insert(identity(updated.current()), key);
                    }
                    self.providers = updated;
                    self.error.clear();
                    return;
                }
                Ok(Update::Removed(updated)) => {
                    self.forget_chats = Some((self.profile().name.clone(), true));
                    self.keys.remove(&identity(self.profile()));
                    self.providers = updated;
                    self.error.clear();
                    if self.needs_setup() {
                        self.edit();
                    }
                    return;
                }
                Ok(Update::Forgotten) => {
                    self.forget_chats = Some((self.profile().name.clone(), false));
                    self.keys.remove(&identity(self.profile()));
                    self.providers.profiles[self.providers.active].auth = Auth::None;
                    if let Some(old) = &mut form.original {
                        old.auth = Auth::None;
                    }
                    form.profile.auth = Auth::None;
                    form.keep = false;
                    form.key = Secret::default();
                }
            }
        }
        let busy = form.job.is_some();
        let mut cancel = false;
        ui.horizontal(|ui| {
            ui.label(title(if initial || form.original.is_none() {
                "Connect a model"
            } else {
                "Provider settings"
            }));
            if !initial && !busy {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    cancel = ui.button(tr("Cancel")).clicked();
                });
            }
        });
        if cancel {
            return;
        }
        if !self.error.is_empty() {
            ui.colored_label(RED, locale::notice(&self.error));
        }
        let mut result = Ok(());
        let action_height = if !form.error.is_empty() { 122. } else { 60. };
        egui::ScrollArea::vertical()
            .id_salt("provider-editor")
            .max_height((ui.available_height() - action_height).max(100.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    result = form.fields(ui, old_key.as_ref(), &self.providers, initial);
                });
            });
        ui.separator();
        if let Err(e) = result {
            form.error = e;
        }
        if !form.error.is_empty() {
            ui.colored_label(RED, locale::notice(&form.error));
        }
        if form.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                if !form.listing {
                    ui.label(sub("Saving settings…"));
                }
                if form.listing && ui.button(tr("Stop")).clicked() {
                    form.job = None;
                    form.listing = false;
                }
            });
            ui.ctx().request_repaint_after(Duration::from_millis(32));
        } else if form.remove {
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Remove provider")).clicked()
                    && let Err(e) = form.delete(&self.providers)
                {
                    form.error = e;
                }
                if ui.button(tr("Cancel")).clicked() {
                    form.remove = false;
                    form.error.clear();
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                if primary(
                    ui,
                    if initial || form.original.is_none() {
                        "Use model"
                    } else {
                        "Save settings"
                    },
                )
                .clicked()
                    && let Err(e) = form.save(&self.providers, old_key.as_ref())
                {
                    form.error = e;
                }
                if !initial && form.original.is_some() && ui.button(tr("Remove…")).clicked() {
                    form.remove = true;
                    form.error =
                        tr("Remove this provider, its key and all its saved chats?").to_string();
                }
            });
        }
        self.form = Some(form);
    }
}

impl Form {
    fn new(original: Option<Profile>) -> Self {
        let profile = original.clone().unwrap_or_default();
        Self {
            original,
            keep: profile.auth == Auth::Keyring,
            profile,
            key: Secret::default(),
            remove: false,
            error: String::new(),
            models: Vec::new(),
            filter: String::new(),
            job: None,
            listing: false,
        }
    }
    fn bound(&self) -> bool {
        self.original.as_ref().is_some_and(|p| {
            p.name == self.profile.name
                && config::endpoint(&p.base_url).ok()
                    == config::endpoint(&self.profile.base_url).ok()
        })
    }

    fn reset_key(&mut self) {
        self.key = Secret::default();
        self.keep = false;
        self.profile.auth = Auth::None;
        self.models.clear();
        self.error.clear();
    }

    fn candidate(
        &self,
        old_key: Option<&Secret>,
        require_model: bool,
    ) -> Result<(Profile, Option<Secret>)> {
        let mut profile = self.profile.clone();
        if require_model {
            profile.normalize()?;
        } else {
            profile.validate(false)?;
        }
        let key = if !self.key.is_empty() {
            config::check_key(&self.key)?;
            profile.auth = Auth::Session;
            Some(self.key.clone())
        } else if matches!(profile.auth, Auth::Keyring | Auth::Session) {
            if !self.bound() {
                return Err("Enter a key for the new provider.".into());
            }
            if profile.auth == Auth::Session {
                Some(
                    old_key
                        .cloned()
                        .ok_or("Enter an API key for this session in provider settings.")?,
                )
            } else {
                None
            }
        } else {
            None
        };
        if profile.auth == Auth::None && config::endpoint(&profile.base_url)?.as_str() == OPENAI {
            return Err("Enter your OpenAI API key.".into());
        }
        Ok((profile, key))
    }

    fn list(&mut self, old_key: Option<&Secret>) -> Result<()> {
        self.error.clear();
        let (profile, key) = self.candidate(old_key, false)?;
        self.listing = true;
        self.job = Some(Task::spawn(move |stop| {
            chat::models(&profile, key, stop).map(Update::Listed)
        })?);
        Ok(())
    }

    fn save(&mut self, providers: &Providers, old_key: Option<&Secret>) -> Result<()> {
        self.error.clear();
        let (mut profile, key) = self.candidate(old_key, true)?;
        if self.keep && key.is_some() {
            profile.auth = Auth::Keyring;
        }
        let mut next = providers.clone();
        if self.original.is_none() {
            next.active = next.profiles.len();
            next.profiles.push(profile);
        } else {
            next.profiles[next.active] = profile;
        }
        next.check()?;
        let previous = self.original.clone();
        self.job = Some(Task::spawn(move |stop| {
            let new = next.current();
            if new.auth == Auth::Keyring
                && let Some(key) = &key
            {
                chat::run(stop, credentials::store(new, key))?;
            }
            if let Some(old) = previous
                && old.auth == Auth::Keyring
                && keyring_available()
                && (identity(&old) != identity(new) || new.auth != Auth::Keyring)
            {
                chat::run(stop, credentials::forget(&old))?;
            }
            next.save()?;
            let session = key.filter(|_| new.auth == Auth::Session);
            Ok(Update::Saved(next, session))
        })?);
        Ok(())
    }

    fn forget(&mut self, providers: &Providers) -> Result<()> {
        let mut next = providers.clone();
        let profile = next.current().clone();
        next.profiles[next.active].auth = Auth::None;
        self.job = Some(Task::spawn(move |stop| {
            if profile.auth == Auth::Keyring {
                chat::run(stop, credentials::forget(&profile))?;
            }
            next.save()?;
            Ok(Update::Forgotten)
        })?);
        Ok(())
    }

    fn delete(&mut self, providers: &Providers) -> Result<()> {
        let mut next = providers.clone();
        let old = next.profiles.remove(next.active);
        next.active = 0;
        if next.profiles.is_empty() {
            next = Providers::default();
        }
        self.job = Some(Task::spawn(move |stop| {
            if old.auth == Auth::Keyring && keyring_available() {
                chat::run(stop, credentials::forget(&old))?;
            }
            next.save()?;
            Ok(Update::Removed(next))
        })?);
        Ok(())
    }

    fn fields(
        &mut self,
        ui: &mut Ui,
        old_key: Option<&Secret>,
        providers: &Providers,
        initial: bool,
    ) -> Result<()> {
        ui.spacing_mut().item_spacing.y = 6.;
        let mut preset = if self.profile.base_url == OPENAI {
            0
        } else if self.profile.base_url == OLLAMA {
            1
        } else {
            2
        };
        let prev = preset;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut preset, 0, "OpenAI");
            ui.selectable_value(&mut preset, 1, "Ollama");
            ui.selectable_value(&mut preset, 2, tr("Custom"));
        });
        if prev != preset {
            self.reset_key();
            let (name, url) = [("OpenAI", OPENAI), ("Ollama", OLLAMA), (tr("Custom"), "")][preset];
            self.profile.name = name.into();
            self.profile.base_url = url.into();
            self.profile.model.clear();
            if self.profile.has_environment_key() {
                self.profile.auth = Auth::Environment;
            }
        }
        let custom = preset == 2;
        if custom || !initial {
            field(ui, "Provider name", &mut self.profile.name, "", 128);
        }
        if custom {
            if field(
                ui,
                "API base URL",
                &mut self.profile.base_url,
                "https://…/v1",
                2048,
            ) {
                self.reset_key();
            }
            ui.label(sub(
                "OpenAI-compatible Chat Completions. Use HTTPS or localhost.",
            ));
        } else {
            ui.label(sub(&self.profile.base_url));
        }
        if !self.bound() && matches!(self.profile.auth, Auth::Session | Auth::Keyring) {
            self.reset_key();
        }
        if self.profile.has_environment_key() {
            let mut env = self.profile.auth == Auth::Environment;
            if ui
                .checkbox(&mut env, tr("Use key from environment"))
                .changed()
            {
                self.reset_key();
                if env {
                    self.profile.auth = Auth::Environment;
                }
            }
        }
        if preset == 1 {
            ui.label(sub("Choose a model already installed in Ollama. Use a model with tool support to edit."));
        }
        if self.profile.auth != Auth::Environment && preset != 1 {
            let saved = self.profile.auth == Auth::Keyring
                || (self.profile.auth == Auth::Session && old_key.is_some());
            let label = ui.label(tr("API key"));
            let edit = egui::TextEdit::singleline(&mut *self.key)
                .id_salt("provider-key")
                .password(true)
                .char_limit(8192)
                .hint_text(
                    RichText::new(tr(if saved {
                        "Leave blank to keep this key"
                    } else if preset == 0 {
                        "Enter API key"
                    } else {
                        "Optional"
                    }))
                    .color(MUTED),
                )
                .desired_width(f32::INFINITY);
            let mut field = edit.show(ui);
            // The default text undoer would otherwise retain copies of a
            // password and could restore one after switching providers.
            field.state.clear_undoer();
            field.state.store(ui.ctx(), field.response.id);
            field.response.labelled_by(label.id);
            if saved && self.key.is_empty() {
                ui.horizontal_wrapped(|ui| -> Result<()> {
                    ui.label(sub(if self.profile.auth == Auth::Keyring {
                        "Saved in keyring"
                    } else {
                        "In memory this session"
                    }));
                    if ui.button(tr("Forget key")).clicked() {
                        self.forget(providers)?;
                    }
                    Ok(())
                })
                .inner?;
            } else if keyring_available() {
                ui.checkbox(&mut self.keep, tr("Remember in Linux keyring"))
                    .on_hover_text(tr(
                        "Otherwise the key is kept only until you close the app.",
                    ));
            } else {
                ui.label(sub("In memory this session"));
            }
        }
        ui.add_space(3.);
        let label = ui.label(tr("Model ID"));
        ui.horizontal(|ui| -> Result<()> {
            let button = tr("List models");
            let w = ui
                .painter()
                .layout_no_wrap(
                    button.into(),
                    egui::TextStyle::Button.resolve(ui.style()),
                    INK,
                )
                .size()
                .x
                + 34.;
            ui.add(
                egui::TextEdit::singleline(&mut self.profile.model)
                    .desired_width((ui.available_width() - w).max(88.))
                    .char_limit(256)
                    .hint_text(
                        RichText::new(match preset {
                            0 => "gpt-6-astra",
                            1 => "qwen3:8b",
                            _ => "model-id",
                        })
                        .color(MUTED),
                    ),
            )
            .labelled_by(label.id);
            if ui.button(button).clicked() {
                self.list(old_key)?;
            }
            Ok(())
        })
        .inner?;
        if !self.models.is_empty() {
            if self.models.len() > 6 {
                ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .hint_text(sub("Search models"))
                        .desired_width(f32::INFINITY),
                );
            }
            let filter = self.filter.to_lowercase();
            let mut chosen = None;
            egui::ScrollArea::vertical()
                .id_salt("models-list")
                .max_height(136.)
                .show(ui, |ui| {
                    for item in self
                        .models
                        .iter()
                        .filter(|m| m.to_lowercase().contains(&filter))
                    {
                        if ui
                            .selectable_label(*item == self.profile.model, item)
                            .clicked()
                        {
                            chosen = Some(item.clone());
                        }
                    }
                });
            if let Some(chosen) = chosen {
                self.profile.model = chosen;
                self.models.clear();
            }
        }
        ui.add_space(4.);
        ui.checkbox(&mut self.profile.tools, tr("Enable editor tools"));
        ui.label(sub(if self.profile.tools {
            "The model can read design details, prices and images you attach. You approve each preview."
        } else {
            "Your provider receives your messages, attached images and preferences. Editor tools are off."
        }));
        ui.collapsing(tr("More settings"), |ui| {
            ui.checkbox(&mut self.profile.stream, tr("Stream responses"));
            ui.horizontal(|ui| {
                ui.label("API");
                egui::ComboBox::from_id_salt("provider-api")
                    .selected_text(match self.profile.api {
                        Api::Auto => tr("Automatic"),
                        Api::Responses => "Responses",
                        Api::Chat => "Chat Completions",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.profile.api, Api::Auto, tr("Automatic"));
                        ui.selectable_value(&mut self.profile.api, Api::Chat, "Chat Completions");
                        ui.selectable_value(&mut self.profile.api, Api::Responses, "Responses");
                    });
            });
            let label = ui.label(tr("Instructions for this model"));
            ui.add(
                egui::TextEdit::multiline(&mut self.profile.instructions)
                    .desired_width(f32::INFINITY)
                    .desired_rows(3)
                    .char_limit(4096)
                    .hint_text(sub("Preferred styles, budget or units")),
            )
            .labelled_by(label.id);
        });
        Ok(())
    }
}

fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str, limit: usize) -> bool {
    let label = ui.label(tr(label));
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(RichText::new(hint).color(MUTED))
            .char_limit(limit)
            .desired_width(f32::INFINITY),
    )
    .labelled_by(label.id)
    .changed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(auth: Auth) -> Settings {
        Settings {
            providers: Providers {
                active: 0,
                profiles: vec![Profile {
                    name: "Example".into(),
                    base_url: "https://provider.example.invalid/v1".into(),
                    model: "test-model".into(),
                    auth,
                    ..Profile::default()
                }],
            },
            keys: HashMap::new(),
            form: None,
            forget_chats: None,
            error: String::new(),
        }
    }

    #[test]
    fn untouched_setup_does_not_block_restart_but_unsaved_input_does() {
        let mut s = settings(Auth::Session);
        s.edit();
        assert!(s.editing() && !s.has_pending_changes());
        s.form.as_mut().unwrap().key = Secret::new("temporary-test-value".into());
        assert!(s.has_pending_changes());
        s.form = Some(Form::new(None));
        assert!(!s.has_pending_changes());
        s.form.as_mut().unwrap().profile.model = "another-model".into();
        assert!(s.has_pending_changes());
    }

    #[test]
    fn unavailable_keys_can_be_replaced_without_changing_the_provider() {
        for auth in [Auth::Session, Auth::Environment] {
            let mut s = settings(auth);
            assert!(s.needs_setup());
            s.edit();
            let form = s.form.as_mut().unwrap();
            assert!(form.bound() && form.profile.auth == Auth::None);
            form.key = Secret::new("temporary-test-value".into());
            let (new, key) = form.candidate(None, true).unwrap();
            assert!(new.auth == Auth::Session && key.is_some());
            assert!(s.profile().auth == auth);
            assert_eq!(identity(&new), identity(s.profile()));
        }
    }

    #[test]
    fn changing_the_endpoint_cannot_reuse_the_current_key() {
        let mut s = settings(Auth::Session);
        s.keys.insert(
            identity(s.profile()),
            Secret::new("temporary-test-value".into()),
        );
        assert!(!s.needs_setup());
        s.edit();
        let old_key = s.key();
        let form = s.form.as_mut().unwrap();
        assert!(form.candidate(old_key.as_ref(), true).unwrap().1.is_some());
        form.profile.base_url = "https://another.example.invalid/v1".into();
        assert!(form.candidate(old_key.as_ref(), true).is_err());
        form.reset_key();
        assert!(form.candidate(old_key.as_ref(), true).unwrap().1.is_none());
    }
}
