//! OpenAI Chat Completions, including tool arguments split across SSE events.
//! No tool runs until the *entire* message has arrived.
use home_model::Result;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

pub const BROKEN: &str =
    "The provider returned an invalid chat response. Check the API base URL and model.";
pub const INTERRUPTED: &str = "The response stopped early. No changes were made.";
pub const LIMIT: &str = "The response was too large. Try a smaller request.";
pub const MAX_TEXT: usize = 64 * 1024;
pub const MAX_ARGUMENTS: usize = 128 * 1024;
pub const MAX_CALLS_PER_REPLY: usize = 32;

#[derive(Default)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub arguments: String,
}
impl Call {
    fn message(&self) -> Value {
        json!({"id":self.id,"type":"function","function":{"name":self.name,"arguments":self.arguments}})
    }
}
pub struct Reply {
    pub text: String,
    pub calls: Vec<Call>,
    // Some compatible providers require a per-call reasoning field on the
    // next request. Keep it only for that round, never for chat history.
    continuation: String,
    items: Vec<Value>,
    pub tokens: u64,
}
impl Reply {
    pub fn append_to(&self, messages: &mut Vec<Value>) {
        if self.items.is_empty() {
            messages.push(self.message());
        } else {
            messages.extend(self.items.iter().cloned());
        }
    }
    fn message(&self) -> Value {
        let mut v = json!({"role":"assistant","content":self.text});
        if !self.calls.is_empty() {
            v["tool_calls"] = Value::Array(self.calls.iter().map(Call::message).collect());
            if !self.continuation.is_empty() {
                v["reasoning_content"] = Value::String(self.continuation.clone());
            }
        }
        v
    }
}
#[derive(Default)]
pub struct Decoder {
    pub responses: bool,
    items: Vec<Value>,
    buffer: Vec<u8>,
    event: Vec<u8>,
    text: String,
    continuation: String,
    calls: BTreeMap<usize, Call>,
    finish: Option<String>,
    pub done: bool,
    tokens: u64,
}

fn push(target: &mut String, s: &str, max: usize) -> Result<()> {
    if target.len() + s.len() > max {
        return Err(LIMIT.into());
    }
    target.push_str(s);
    Ok(())
}

impl Decoder {
    pub fn feed(&mut self, chunk: &[u8], emit: &mut dyn FnMut(&str)) -> Result<()> {
        for piece in chunk.split_inclusive(|c| *c == b'\n') {
            if self.done {
                break;
            }
            if self.buffer.len() + piece.len() > 1024 * 1024 {
                return Err(LIMIT.into());
            }
            self.buffer.extend_from_slice(piece);
            if self.buffer.last() == Some(&b'\n') {
                self.buffer.pop();
                self.line(emit)?;
            }
        }
        Ok(())
    }
    fn line(&mut self, emit: &mut dyn FnMut(&str)) -> Result<()> {
        let line = std::mem::take(&mut self.buffer);
        let line = line.strip_suffix(b"\r").unwrap_or(&line);
        let line = line.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(line);
        if line.is_empty() {
            if !self.event.is_empty() {
                let event = std::mem::take(&mut self.event);
                if event.trim_ascii() == b"[DONE]" {
                    self.done = true;
                    return Ok(());
                }
                let value: Value = serde_json::from_slice(&event).map_err(|_| BROKEN)?;
                self.accept(&value, emit)?;
            }
        } else if let Some(data) = line.strip_prefix(b"data:") {
            if !self.event.is_empty() {
                self.event.push(b'\n');
            }
            self.event
                .extend_from_slice(data.strip_prefix(b" ").unwrap_or(data));
        }
        Ok(())
    }
    fn accept_response(&mut self, value: &Value, emit: &mut dyn FnMut(&str)) -> Result<()> {
        use super::responses::{Event, decode};
        match decode(value)? {
            Event::Ignored => (),
            Event::Text(piece) => {
                push(&mut self.text, piece, MAX_TEXT)?;
                emit(piece);
            }
            Event::Completed(completed) => {
                if self.done {
                    return Err(BROKEN.into());
                }
                let remaining = completed.text.strip_prefix(&self.text).ok_or(BROKEN)?;
                if !remaining.is_empty() {
                    emit(remaining);
                }
                self.text = completed.text;
                self.calls = completed.calls.into_iter().enumerate().collect();
                self.items = completed.items;
                self.tokens = completed.tokens;
                self.finish = Some(
                    if self.calls.is_empty() {
                        "stop"
                    } else {
                        "tool_calls"
                    }
                    .into(),
                );
                self.done = true;
            }
        }
        Ok(())
    }
    pub fn accept(&mut self, value: &Value, emit: &mut dyn FnMut(&str)) -> Result<()> {
        if self.responses {
            return self.accept_response(value, emit);
        }
        if !value["error"].is_null() {
            return Err(
                "The provider reported an error while replying. Check the model and tool support."
                    .into(),
            );
        }
        if let Some(tokens) = value["usage"]["total_tokens"].as_u64() {
            self.tokens = tokens;
        }
        let choices = value["choices"].as_array().ok_or(BROKEN)?;
        let Some(choice) = choices
            .iter()
            .find(|q| q["index"].as_u64().unwrap_or(0) == 0)
        else {
            return Ok(());
        };
        let m = choice
            .get("delta")
            .or_else(|| choice.get("message"))
            .ok_or(BROKEN)?;
        if !m["function_call"].is_null() {
            return Err(
                "This provider uses legacy function calls. Choose a model with tool calling."
                    .into(),
            );
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            match reason {
                "stop" | "tool_calls" => self.finish = Some(reason.into()),
                "length" | "max_tokens" => {
                    return Err(
                        "The model ran out of space. Try a shorter request or a new chat.".into(),
                    );
                }
                "content_filter" => return Err("The provider declined this request.".into()),
                _ => return Err(INTERRUPTED.into()),
            }
        }
        if let Some(s) = m["reasoning_content"].as_str() {
            push(&mut self.continuation, s, MAX_ARGUMENTS)?;
        }
        if let Some(s) = m["content"].as_str().or_else(|| m["refusal"].as_str()) {
            push(&mut self.text, s, MAX_TEXT)?;
            if !s.is_empty() {
                emit(s);
            }
        } else if let Some(parts) = m["content"].as_array() {
            for part in parts {
                if let Some(s) = part["text"].as_str() {
                    push(&mut self.text, s, MAX_TEXT)?;
                    emit(s);
                }
            }
        }
        if !m["tool_calls"].is_null() {
            for (position, v) in m["tool_calls"].as_array().ok_or(BROKEN)?.iter().enumerate() {
                if v["type"].as_str().is_some_and(|t| t != "function") {
                    return Err(BROKEN.into());
                }
                let index = v["index"].as_u64().unwrap_or(position as u64) as usize;
                if index >= MAX_CALLS_PER_REPLY {
                    return Err("Too many tool calls in a single reply.".into());
                }
                let call = self.calls.entry(index).or_default();
                if let Some(id) = v["id"].as_str()
                    && !id.is_empty()
                    && call.id != id
                {
                    push(&mut call.id, id, 256)?;
                }
                let f = &v["function"];
                if let Some(n) = f["name"].as_str()
                    && n != call.name
                {
                    push(&mut call.name, n, 96)?;
                }
                match &f["arguments"] {
                    Value::Null => (),
                    Value::String(s) => push(&mut call.arguments, s, MAX_ARGUMENTS)?,
                    a if a.is_object() => push(&mut call.arguments, &a.to_string(), MAX_ARGUMENTS)?,
                    _ => return Err(BROKEN.into()),
                }
            }
        }
        Ok(())
    }
    pub fn finish(mut self, stream: bool, emit: &mut dyn FnMut(&str)) -> Result<Reply> {
        if stream && !self.done {
            if !self.buffer.is_empty() {
                self.line(emit)?;
            }
            self.line(emit)?;
            if !self.done && self.finish.is_none() {
                return Err(INTERRUPTED.into());
            }
        }
        if self.responses && self.finish.is_none() {
            return Err(INTERRUPTED.into());
        }
        if self.finish.as_deref() == Some("tool_calls") && self.calls.is_empty() {
            return Err(BROKEN.into());
        }
        let mut ids = HashSet::new();
        for (n, (index, call)) in self.calls.iter_mut().enumerate() {
            if n != *index || call.name.is_empty() || call.name.contains(char::is_control) {
                return Err(BROKEN.into());
            }
            if call.id.is_empty() {
                call.id = format!("call_{index}");
            }
            if call.id.contains(char::is_control) || !ids.insert(call.id.clone()) {
                return Err(BROKEN.into());
            }
            if call.arguments.is_empty() {
                call.arguments = "{}".into();
            }
        }
        if self.calls.is_empty() && self.text.trim().is_empty() {
            return Err(BROKEN.into());
        }
        Ok(Reply {
            text: self.text,
            calls: self.calls.into_values().collect(),
            continuation: self.continuation,
            items: self.items,
            tokens: self.tokens,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interleaved_calls_split_at_every_byte() {
        let mut stream = ": keep-alive\r\n\r\n".as_bytes().to_vec();
        let delta = |d: Value| {
            format!(
                "data: {}\r\n\r\n",
                json!({"choices":[{"index":0,"delta":d}]})
            )
        };
        for part in [
            json!({"content":"Séjour"}),
            json!({"tool_calls":[{"index":0,"id":"a","function":{"name":"get_","arguments":"{"}},{"index":1,"id":"b","function":{"name":"list_catalog","arguments":"{\"query\":"}}]}),
            json!({"tool_calls":[{"index":1,"function":{"arguments":"\"bed\"}"}},{"index":0,"function":{"name":"project","arguments":"}"}}]}),
        ] {
            stream.extend_from_slice(delta(part).as_bytes());
        }
        stream.extend_from_slice(b"data: [DONE]\n\n");
        let mut d = Decoder::default();
        let mut seen = String::new();
        for c in stream {
            d.feed(&[c], &mut |text| seen.push_str(text)).unwrap();
        }
        let reply = d.finish(true, &mut |_| {}).unwrap();
        assert_eq!(seen, "Séjour");
        assert_eq!(reply.calls[0].name, "get_project");
        assert_eq!(reply.calls[1].arguments, r#"{"query":"bed"}"#);
        assert_eq!(reply.message()["tool_calls"][1]["id"], "b");
    }
    #[test]
    fn never_executes_a_truncated_or_ambiguous_request() {
        let mut d = Decoder::default();
        d.accept(
            &json!({"choices":[{"delta":{"content":"Unfinished"}}]}),
            &mut |_| {},
        )
        .unwrap();
        assert!(d.finish(true, &mut |_| {}).is_err());
        let c = json!({"id":"same","function":{"name":"get_project","arguments":"{}"}});
        let mut d = Decoder::default();
        d.accept(
            &json!({"choices":[{"message":{"tool_calls":[c,c]}}]}),
            &mut |_| {},
        )
        .unwrap();
        assert!(d.finish(false, &mut |_| {}).is_err());
    }
}
