//! Stateless Responses API adapter. Replay only the current tool round's
//! output items, including opaque reasoning needed by reasoning models.
//! No previous_response_id, remote conversation, background run or hosted tool.
use super::{
    config::Profile,
    wire::{BROKEN, Call, INTERRUPTED, LIMIT, MAX_ARGUMENTS, MAX_CALLS_PER_REPLY, MAX_TEXT},
};
use home_model::Result;
use serde_json::{Value, json};

pub fn request(profile: &Profile, messages: &[Value], tools: Option<&Value>) -> Value {
    let mut body = json!({
        "model":profile.model, "stream":profile.stream, "store":false,
        "instructions":messages[0]["content"], "input":&messages[1..],
    });
    if let Some(functions) = tools.and_then(Value::as_array) {
        body["tools"] = Value::Array(
            functions
                .iter()
                .map(|t| {
                    let mut item = t["function"].clone();
                    item["type"] = json!("function");
                    // Optional command fields must remain optional. The Rust editor
                    // validates each discriminated command and all object references.
                    item["strict"] = json!(false);
                    item
                })
                .collect(),
        );
    }
    body
}

pub struct Completed {
    pub text: String,
    pub calls: Vec<Call>,
    pub items: Vec<Value>,
    pub tokens: u64,
}

pub enum Event<'a> {
    Ignored,
    Text(&'a str),
    Completed(Completed),
}

pub fn decode(event: &Value) -> Result<Event<'_>> {
    let response = match event["type"].as_str() {
        Some("response.output_text.delta" | "response.refusal.delta") => {
            return Ok(Event::Text(event["delta"].as_str().ok_or(BROKEN)?));
        }
        Some("error" | "response.failed" | "response.incomplete" | "response.cancelled") => {
            return Err(INTERRUPTED.into());
        }
        Some("response.completed") => &event["response"],
        Some(_) => return Ok(Event::Ignored),
        None => event,
    };
    if response["status"] != "completed" || !response["error"].is_null() {
        return Err(INTERRUPTED.into());
    }
    let items = response["output"].as_array().ok_or(BROKEN)?;
    let mut calls = Vec::new();
    let mut text = String::new();
    for item in items {
        match item["type"].as_str() {
            Some("reasoning") => (),
            Some("function_call") => {
                let field = |k: &str| {
                    item[k]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| BROKEN.to_owned())
                };
                let (id, name, args) = (field("call_id")?, field("name")?, field("arguments")?);
                if id.len() > 256
                    || name.len() > 96
                    || args.len() > MAX_ARGUMENTS
                    || calls.len() >= MAX_CALLS_PER_REPLY
                {
                    return Err(LIMIT.into());
                }
                calls.push(Call {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    arguments: args.to_owned(),
                });
            }
            Some("message") if item["role"] == "assistant" => {
                for part in item["content"].as_array().ok_or(BROKEN)? {
                    let piece = match part["type"].as_str() {
                        Some("output_text") => part["text"].as_str(),
                        Some("refusal") => part["refusal"].as_str(),
                        _ => None,
                    }
                    .ok_or(BROKEN)?;
                    if text.len() + piece.len() > MAX_TEXT {
                        return Err(LIMIT.into());
                    }
                    text.push_str(piece);
                }
            }
            _ => return Err(BROKEN.into()),
        }
    }
    Ok(Event::Completed(Completed {
        text,
        calls,
        items: items.clone(),
        tokens: response["usage"]["total_tokens"]
            .as_u64()
            .unwrap_or_default(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::wire::Decoder;

    #[test]
    fn accepts_parallel_design_calls_within_the_shared_reply_limit() {
        for count in [18, MAX_CALLS_PER_REPLY, MAX_CALLS_PER_REPLY + 1] {
            let output: Vec<_> = (0..count)
                .map(|id| {
                    json!({
                        "type":"function_call","call_id":format!("call_{id}"),
                        "name":"get_project","arguments":"{}"
                    })
                })
                .collect();
            let response = json!({"status":"completed","output":output});
            if count > MAX_CALLS_PER_REPLY {
                assert!(decode(&response).is_err());
            } else {
                let Event::Completed(reply) = decode(&response).unwrap() else {
                    panic!("expected a completed reply")
                };
                assert_eq!(reply.calls.len(), count);
            }
        }
    }

    #[test]
    fn responses_replays_only_completed_items_and_keeps_reasoning_out_of_text() {
        let mut d = Decoder::default();
        d.responses = true;
        let mut seen = String::new();
        let mut emit = |piece: &str| seen.push_str(piece);
        d.accept(
            &json!({"type":"response.reasoning_summary_text.delta","delta":"internal"}),
            &mut emit,
        )
        .unwrap();
        d.accept(
            &json!({"type":"response.output_text.delta","delta":"Reading"}),
            &mut emit,
        )
        .unwrap();
        let output = json!([
            {"type":"reasoning","encrypted_content":"opaque","summary":[]},
            {"type":"message","role":"assistant","content":[{"type":"output_text","text":"Reading"}]},
            {"type":"function_call","call_id":"c","name":"get_project","arguments":"{}"}
        ]);
        d.accept(
            &json!({"type":"response.completed","response":{"status":"completed","output":output}}),
            &mut emit,
        )
        .unwrap();
        let reply = d.finish(true, &mut emit).unwrap();
        assert_eq!(seen, "Reading");
        assert_eq!(reply.text, "Reading");
        assert_eq!(reply.calls[0].id, "c");
        let mut input = vec![];
        reply.append_to(&mut input);
        assert_eq!(json!(input), output);
    }

    #[test]
    fn incomplete_stream_never_yields_edits() {
        let mut d = Decoder::default();
        d.responses = true;
        d.accept(
            &json!({"type":"response.function_call_arguments.done","arguments":"{}"}),
            &mut |_| {},
        )
        .unwrap();
        assert!(d.finish(true, &mut |_| {}).is_err());
        assert!(decode(&json!({"type":"response.incomplete"})).is_err());
        assert!(decode(&json!({"status":"completed","output":[{"type":"message","role":"user","content":[]}]})).is_err());
    }
}
