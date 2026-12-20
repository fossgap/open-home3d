//! Provider settings are separate from homes, recovery files and transcripts.
//! Only a reference to a credential can be serialized.
use home_model::{Result, storage};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use zeroize::Zeroizing;

pub const OPENAI: &str = "https://api.openai.com/v1";
#[cfg(any(feature = "desktop", test))]
pub const OLLAMA: &str = "http://localhost:11434/v1";
pub type Secret = Zeroizing<String>;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Auth {
    #[default]
    None,
    Session,
    Keyring,
    Environment,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Api {
    #[default]
    Auto,
    Chat,
    Responses,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub auth: Auth,
    pub api: Api,
    pub stream: bool,
    pub tools: bool,
    pub instructions: String,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "OpenAI".into(),
            base_url: OPENAI.into(),
            model: String::new(),
            auth: Auth::None,
            api: Api::Auto,
            stream: true,
            tools: true,
            instructions: String::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Providers {
    pub profiles: Vec<Profile>,
    pub active: usize,
}

fn path() -> Result<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("open-home3d/providers.json"))
        .ok_or("Missing configuration folder".into())
}
fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

fn from_env() -> Profile {
    let own = env("OH3D_AI_BASE_URL").is_some() || env("OH3D_AI_API_KEY").is_some();
    let base_url = env(if own {
        "OH3D_AI_BASE_URL"
    } else {
        "OPENAI_BASE_URL"
    })
    .unwrap_or_else(|| OPENAI.into());
    let name = match endpoint(&base_url).ok() {
        Some(ref u) if u.as_str() == OPENAI => "OpenAI".to_owned(),
        Some(ref u) if is_loopback(u) && u.port() == Some(11434) => "Ollama".to_owned(),
        _ => "Custom".to_owned(),
    };
    let model = env("OH3D_AI_MODEL")
        .or_else(|| env("OPENAI_MODEL"))
        .unwrap_or_default();
    let auth = if env_key(&base_url).is_some() {
        Auth::Environment
    } else {
        Auth::None
    };
    Profile {
        name,
        base_url,
        model,
        auth,
        api: match env("OH3D_AI_API").as_deref() {
            Some("chat") => Api::Chat,
            Some("responses") => Api::Responses,
            _ => Api::Auto,
        },
        ..Profile::default()
    }
}

impl Default for Providers {
    fn default() -> Self {
        Self {
            active: 0,
            profiles: vec![from_env()],
        }
    }
}

impl Providers {
    pub fn load() -> Result<Self> {
        let file = path()?;
        if !file.try_exists().map_err(storage::err)? {
            return Ok(Self::default());
        }
        let settings: Self = serde_json::from_slice(&storage::read_bytes(&file, 256 * 1024)?)
            .map_err(|_| "Could not read the provider settings. Check providers.json.")?;
        settings.check()?;
        Ok(settings)
    }
    pub fn check(&self) -> Result<()> {
        if self.active >= self.profiles.len() || self.profiles.len() > 16 {
            return Err("Choose one of up to 16 providers.".into());
        }
        for (i, p) in self.profiles.iter().enumerate() {
            p.validate(false)?;
            if self.profiles[..i]
                .iter()
                .any(|q| q.name.eq_ignore_ascii_case(&p.name))
            {
                return Err("Give each provider a different name.".into());
            }
        }
        Ok(())
    }
    pub fn current(&self) -> &Profile {
        &self.profiles[self.active]
    }
    #[cfg(feature = "desktop")]
    pub fn save(&self) -> Result<()> {
        self.check()?;
        let file = path()?;
        std::fs::create_dir_all(storage::parent(&file)).map_err(storage::err)?;
        let bytes = serde_json::to_vec_pretty(self).map_err(storage::err)?;
        if bytes.len() > 256 * 1024 {
            return Err("Shorten the provider settings.".into());
        }
        storage::atomic_write(&file, &bytes)
    }
}

pub fn is_loopback(url: &Url) -> bool {
    url.host_str().is_some_and(|host| {
        host == "localhost"
            || host
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
    })
}

pub fn endpoint(base: &str) -> Result<Url> {
    let invalid = "Enter an API base URL without a password, query or fragment.";
    let mut url = Url::parse(base.trim()).map_err(|_| invalid)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || base.len() > 2048
        || base.contains(['\n', '\r', '\t', '\\'])
    {
        return Err(invalid.into());
    }
    if url.scheme() == "http" && !is_loopback(&url) {
        return Err("Use HTTPS for remote providers. HTTP is available on localhost.".into());
    }
    let path = url.path().trim_end_matches('/');
    let path = path
        .strip_suffix("/chat/completions")
        .or_else(|| path.strip_suffix("/responses"))
        .unwrap_or(path)
        .trim_end_matches('/')
        .to_owned();
    url.set_path(if path.is_empty() { "/v1" } else { &path });
    Ok(url)
}

fn env_key(base: &str) -> Option<Secret> {
    let target = endpoint(base).ok()?;
    // A user editing an address must never redirect another provider's credential.
    for prefix in ["OH3D_AI", "OPENAI"] {
        let address = env(&format!("{prefix}_BASE_URL")).unwrap_or_else(|| OPENAI.into());
        if endpoint(&address).ok().as_ref() == Some(&target)
            && let Some(key) = env(&format!("{prefix}_API_KEY"))
        {
            return Some(Secret::new(key));
        }
    }
    None
}

impl Profile {
    // Astra rejects Chat Completions tools with reasoning enabled. Do not
    // change the wire format of third-party servers based on the model name.
    pub fn responses(&self) -> bool {
        match self.api {
            Api::Responses => true,
            Api::Chat => false,
            Api::Auto => {
                endpoint(&self.base_url).is_ok_and(|base| base.as_str() == OPENAI)
                    && self
                        .model
                        .strip_prefix("gpt-")
                        .and_then(|id| id.split(['.', '-']).next()?.parse::<u32>().ok())
                        .is_some_and(|major| major >= 5)
            }
        }
    }
    pub fn validate(&self, require_model: bool) -> Result<()> {
        endpoint(&self.base_url)?;
        if self.name.trim().is_empty()
            || self.name.len() > 128
            || self.name.contains(char::is_control)
        {
            return Err("Enter a short provider name.".into());
        }
        if require_model && self.model.trim().is_empty() {
            return Err("Choose a model or enter its ID.".into());
        }
        if self.model.len() > 256
            || self.model.contains(char::is_control)
            || self.instructions.len() > 4096
        {
            return Err("Use a shorter model ID or instructions.".into());
        }
        Ok(())
    }
    #[cfg(feature = "desktop")]
    pub fn normalize(&mut self) -> Result<()> {
        self.name = self.name.trim().to_owned();
        self.model = self.model.trim().to_owned();
        self.base_url = endpoint(&self.base_url)?.to_string();
        self.instructions = self.instructions.trim().to_owned();
        self.validate(true)
    }
    #[cfg(feature = "desktop")]
    pub fn has_environment_key(&self) -> bool {
        env_key(&self.base_url).is_some()
    }
    pub async fn key(&self, session: Option<Secret>) -> Result<Secret> {
        let key = match self.auth {
            Auth::None => return Ok(Secret::default()),
            Auth::Session => {
                session.ok_or("Enter an API key for this session in provider settings.")?
            }
            Auth::Environment => env_key(&self.base_url)
                .ok_or("No environment key matches this provider address.")?,
            Auth::Keyring => super::credentials::load(self).await?,
        };
        check_key(&key)?;
        Ok(key)
    }
    pub fn from_cli_for_models(settings: Providers) -> Self {
        let mut p = settings.current().clone();
        if env("OH3D_AI_BASE_URL").is_some() || env("OPENAI_BASE_URL").is_some() {
            let from_shell = from_env();
            // Repeating the active address must not turn editor access back
            // on for a chat-only profile. Never carry preferences to a new host.
            if endpoint(&p.base_url).ok() != endpoint(&from_shell.base_url).ok() {
                p = from_shell;
            }
        }
        if let Some(model) = env("OH3D_AI_MODEL").or_else(|| env("OPENAI_MODEL")) {
            p.model = model;
        }
        if env_key(&p.base_url).is_some() {
            p.auth = Auth::Environment
        }
        p
    }
    pub fn from_cli() -> Result<Self> {
        let mut p = Self::from_cli_for_models(Providers::load()?);
        if let Some(api) = env("OH3D_AI_API") {
            p.api = match api.as_str() {
                "chat" => Api::Chat,
                "responses" => Api::Responses,
                "auto" => Api::Auto,
                _ => return Err("Choose auto, chat or responses for OH3D_AI_API.".into()),
            };
        }
        p.validate(true)?;
        Ok(p)
    }
}
pub fn check_key(key: &str) -> Result<()> {
    if key.is_empty() || key.len() > 8192 || !key.bytes().all(|c| c.is_ascii_graphic()) {
        return Err("Check the API key for spaces or missing characters.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_selects_responses_only_for_newer_models_on_the_official_endpoint() {
        let mut p = Profile {
            model: "gpt-6-astra".into(),
            ..Profile::default()
        };
        assert!(p.responses());
        p.api = Api::Chat;
        assert!(!p.responses());
        p.api = Api::Auto;
        p.model = "gpt-5.2".into();
        assert!(p.responses());
        p.model = "gpt-4.1-mini".into();
        assert!(!p.responses());
        p.model = "gpt-6-astra".into();
        p.base_url = "https://api.openai.com.example.net/v1".into();
        assert!(!p.responses());
        p.api = Api::Responses;
        assert!(p.responses());
    }

    #[test]
    fn addresses_normalize_without_crossing_provider_boundaries() {
        assert_eq!(endpoint("http://localhost:11434").unwrap().as_str(), OLLAMA);
        assert_eq!(
            endpoint("http://[::1]:11434/v1/chat/completions/")
                .unwrap()
                .as_str(),
            "http://[::1]:11434/v1"
        );
        assert_eq!(
            endpoint("https://HOST.example/custom/v1/")
                .unwrap()
                .as_str(),
            "https://host.example/custom/v1"
        );
        assert_eq!(
            endpoint("https://api.openai.com/v1/responses/")
                .unwrap()
                .as_str(),
            OPENAI
        );
        for bad in [
            "file:///tmp/x",
            "http://example.org/v1",
            "http://localhost.test",
            "https://key@host",
            "https://secret:key@example.org/v1",
            "https://a/b?key=secret",
            "https://a/v1#foo",
            "localhost",
        ] {
            assert!(endpoint(bad).is_err(), "{bad}");
        }
        assert!(check_key("bad\nvalue").is_err());
    }
}
