use super::config::{Profile, Secret, endpoint, is_loopback};
use super::wire::{BROKEN, Decoder, LIMIT, Reply};
use home_model::Result;
use reqwest::{Client, Response, Url};
use serde_json::{Value, json};
use std::time::Duration;

pub struct Connection {
    client: Client,
    base: Url,
    key: Secret,
}

fn network_error(e: reqwest::Error) -> String {
    // Do not surface the URL, headers or a provider's untrusted response.
    if e.is_timeout() {
        "The provider timed out. Try again or choose a faster model."
    } else if e.is_connect() {
        "Could not connect. Check the URL, certificate and server. For Ollama, check that it is running."
    } else {
        "The connection was interrupted. Check your provider and try again."
    }.into()
}

fn status(code: u16, image: bool) -> String {
    let message = match code {
        400 | 415 | 422 if image => {
            "The provider rejected the image request. Choose a model that supports images and the selected tools."
        }
        400 | 422 => {
            "The provider rejected the request. Check the model, tool support and streaming settings."
        }
        401 | 403 => "Access denied. Check the API key and model permissions.",
        402 => "The provider requires credit for this request.",
        404 => "Model or endpoint not found. Check the API base URL and model ID.",
        405 => "This endpoint does not accept that request. Check the API base URL.",
        408 | 504 => "The provider timed out. Try again or choose a faster model.",
        413 => "This chat is too large for the provider. Start a new chat.",
        429 => "Rate or usage limit reached. Wait before retrying or check your provider quota.",
        300..=399 => "Redirect blocked. Enter the final API base URL in provider settings.",
        500..=599 => "The provider is unavailable. Try again later.",
        _ => "The provider could not complete the request.",
    };
    message.into()
}

impl Connection {
    pub async fn new(profile: &Profile, key: Option<Secret>) -> Result<Self> {
        profile.validate(false)?;
        let base = endpoint(&profile.base_url)?;
        let key = profile.key(key).await?;
        let mut builder = Client::builder()
            .connect_timeout(Duration::from_secs(12))
            .read_timeout(Duration::from_secs(120))
            .timeout(Duration::from_secs(300))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("Open-Home-3D/", env!("CARGO_PKG_VERSION")));
        if is_loopback(&base) {
            builder = builder.no_proxy();
        }
        let client = builder
            .build()
            .map_err(|_| "Could not start the HTTPS client.")?;
        Ok(Self { client, base, key })
    }
    async fn request(&self, path: &str, payload: Option<&Value>) -> Result<Response> {
        let url = format!("{}/{path}", self.base);
        let mut req = if let Some(body) = payload {
            self.client.post(url).json(body)
        } else {
            self.client.get(url).timeout(Duration::from_secs(30))
        };
        if !self.key.is_empty() {
            req = req.bearer_auth(self.key.as_str());
        }
        let response = req.send().await.map_err(network_error)?;
        let code = response.status();
        if !code.is_success() {
            if matches!(code.as_u16(), 400 | 415 | 422)
                && payload.is_some_and(|p| {
                    p.get("web_search_options").is_some() || p["tools"][0]["type"] == "web_search"
                })
            {
                return Err("Web search was rejected. Choose a search model and check the API in Assistant settings.".into());
            }
            let image = payload
                .and_then(|p| p.get("input").or_else(|| p.get("messages")))
                .and_then(Value::as_array)
                .is_some_and(|messages| {
                    messages
                        .iter()
                        .any(|m| m["role"] == "user" && m["content"].is_array())
                });
            return Err(status(code.as_u16(), image));
        }
        if response
            .content_length()
            .is_some_and(|size| size > 4 * 1024 * 1024)
        {
            return Err(LIMIT.into());
        }
        Ok(response)
    }

    pub(super) async fn request_json(&self, path: &str, payload: Option<&Value>) -> Result<Value> {
        let mut response = self.request(path, payload).await?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network_error)? {
            if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
                return Err(LIMIT.into());
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| BROKEN.into())
    }

    pub async fn models(&self) -> Result<Vec<String>> {
        let reply = self.request_json("models", None).await?;
        let mut models: Vec<String> = reply["data"]
            .as_array()
            .ok_or("Could not list models. Enter a model ID manually.")?
            .iter()
            .filter_map(|m| m["id"].as_str())
            .filter(|s| !s.trim().is_empty() && s.len() <= 256 && !s.contains(char::is_control))
            .take(4096)
            .map(str::to_string)
            .collect();
        models.sort_unstable();
        models.dedup();
        if models.is_empty() {
            return Err("No models were listed. Enter a model ID manually.".into());
        }
        Ok(models)
    }
    pub async fn complete(
        &self,
        profile: &Profile,
        messages: &[Value],
        tools: Option<&Value>,
        mut emit: impl FnMut(&str),
    ) -> Result<Reply> {
        let responses = profile.responses();
        let (path, payload) = if responses {
            (
                "responses",
                super::responses::request(profile, messages, tools),
            )
        } else {
            let mut payload =
                json!({"model":profile.model,"stream":profile.stream,"messages":messages});
            if let Some(tools) = tools {
                payload["tools"] = tools.clone();
            }
            ("chat/completions", payload)
        };
        let mut response = self.request(path, Some(&payload)).await?;
        let mut d = Decoder::default();
        d.responses = responses;
        let mut total = 0;
        let mut sse = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|s| s.to_ascii_lowercase().contains("text/event-stream"));
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network_error)? {
            total += chunk.len();
            if total > 4 * 1024 * 1024 {
                return Err(LIMIT.into());
            }
            if sse {
                d.feed(&chunk, &mut emit)?;
            } else {
                // Some compatible servers ignore stream or omit their content type.
                bytes.extend_from_slice(&chunk);
                let start = bytes.trim_ascii_start();
                if start.starts_with(b"data:")
                    || start.starts_with(b":")
                    || start.starts_with(b"event:")
                {
                    sse = true;
                    d.feed(&bytes, &mut emit)?;
                    bytes.clear();
                }
            }
            if d.done {
                break;
            }
        }
        if !sse {
            let reply: Value = serde_json::from_slice(&bytes).map_err(|_| BROKEN)?;
            d.accept(&reply, &mut emit)?;
        }
        d.finish(sse, &mut emit)
    }
}
