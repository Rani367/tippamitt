//! The OpenAI-style chat format, as both engines speak it.

use crate::EngineKind;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use contract::{ModelError, Request, Speaker};
use serde::Deserialize;
use serde_json::{Value, json};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// Engine messages can quote the request, so keep only the start.
const MAX_MESSAGE: usize = 300;
/// For text that is made up. At 0, the same request would give the same story every time, and long texts begin to
/// repeat themselves. Words that hardly fit are left out, because a small model does not find its way back from one.
const TEMPERATURE: f32 = 0.8;
const LEAST_LIKELY: f32 = 0.05;

pub fn request_body(request: &Request, model: &str) -> Result<Vec<u8>, ModelError> {
    let messages = request
        .messages
        .iter()
        .map(message)
        .collect::<Result<Vec<_>, _>>()?;
    let mut body = json!({
        "model": model,
        "stream": true,
        "stream_options": {"include_usage": true},
        "temperature": 0,
        "max_tokens": if request.prefill_only { 1 } else { request.max_tokens },
        "messages": messages,
        // Both engines understand this one. An effort of "off" alone makes llama-server fail.
        "chat_template_kwargs": {"enable_thinking": request.think && !request.prefill_only},
    });
    match &request.schema {
        _ if request.prefill_only => {}
        Some(schema) => {
            body["response_format"] = json!({"type": "json_schema", "json_schema": {"name": "reply", "strict": true, "schema": schema}});
        }
        // Whatever has no form is a text for a person. Everything else is a decision, and has one best answer.
        None => {
            body["temperature"] = json!(TEMPERATURE);
            body["min_p"] = json!(LEAST_LIKELY);
        }
    }
    serde_json::to_vec(&body).map_err(|e| ModelError::Rejected(e.to_string()))
}

fn message(message: &contract::Message) -> Result<Value, ModelError> {
    let role = match message.speaker {
        Speaker::System => "system",
        Speaker::User => "user",
        Speaker::Assistant => "assistant",
    };
    let Some(png) = &message.image_png else {
        return Ok(json!({"role": role, "content": message.text}));
    };
    if !png.starts_with(PNG) {
        return Err(ModelError::Rejected("the image is not a PNG".into()));
    }
    let mut parts = vec![
        json!({"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png))}}),
    ];
    if !message.text.is_empty() {
        parts.push(json!({"type": "text", "text": message.text}));
    }
    Ok(json!({"role": role, "content": parts}))
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<Usage>,
    timings: Option<Timings>,
    error: Option<EngineFault>,
}

#[derive(Deserialize)]
struct Choice {
    #[serde(default)]
    delta: Delta,
    finish_reason: Option<String>,
}

#[derive(Default, Deserialize)]
struct Delta {
    content: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Usage {
    prompt_tokens: u32,
    completion_tokens: u32,
    prompt_tokens_details: Option<PromptDetails>,
}

#[derive(Deserialize)]
struct PromptDetails {
    cached_tokens: Option<u32>,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(default)]
struct Timings {
    prompt_n: u32,
    cache_n: u32,
    predicted_n: u32,
}

#[derive(Deserialize)]
struct EngineFault {
    #[serde(default)]
    message: String,
    #[serde(default, rename = "type")]
    kind: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tokens {
    pub prompt: u32,
    pub cached: u32,
    pub output: u32,
}

/// Collects a streamed reply.
pub struct Assembly {
    engine: EngineKind,
    pub text: String,
    usage: Option<Usage>,
    timings: Option<Timings>,
    finish: Option<String>,
    pub done: bool,
}

impl Assembly {
    pub fn new(engine: EngineKind) -> Self {
        Self {
            engine,
            text: String::new(),
            usage: None,
            timings: None,
            finish: None,
            done: false,
        }
    }

    /// Take one event and return the text it adds.
    pub fn event(&mut self, data: &str) -> Result<Option<String>, ModelError> {
        if data.trim() == "[DONE]" {
            self.done = true;
            return Ok(None);
        }
        let chunk: Chunk = serde_json::from_str(data)
            .map_err(|_| ModelError::Crashed("it sent an unreadable event".into()))?;
        if let Some(fault) = chunk.error {
            let message = shorten(&fault.message);
            return Err(if fault.kind == "server_error" {
                ModelError::Crashed(message)
            } else {
                ModelError::Rejected(message)
            });
        }
        self.usage = chunk.usage.or(self.usage.take());
        self.timings = chunk.timings.or(self.timings);
        let mut added = String::new();
        for choice in chunk.choices {
            self.finish = choice.finish_reason.or(self.finish.take());
            added.push_str(choice.delta.content.as_deref().unwrap_or_default());
        }
        self.text.push_str(&added);
        Ok((!added.is_empty()).then_some(added))
    }

    /// The whole answer arrived, even if the closing `[DONE]` did not.
    pub fn complete(&self) -> bool {
        self.done || self.finish.is_some()
    }

    pub fn cut_off(&self) -> bool {
        self.finish.as_deref() == Some("length")
    }

    pub fn tokens(&self) -> Tokens {
        let timings = self.timings.unwrap_or_default();
        match &self.usage {
            Some(u) => Tokens {
                prompt: u.prompt_tokens,
                cached: u
                    .prompt_tokens_details
                    .as_ref()
                    .and_then(|d| d.cached_tokens)
                    .unwrap_or(timings.cache_n)
                    .min(u.prompt_tokens),
                output: u.completion_tokens,
            },
            // `prompt_n` is the whole prompt in Splash, but only its uncached part in llama-server.
            None => Tokens {
                prompt: if self.engine == EngineKind::Llama {
                    timings.prompt_n + timings.cache_n
                } else {
                    timings.prompt_n
                },
                cached: timings.cache_n,
                output: timings.predicted_n,
            },
        }
    }
}

/// Turn an HTTP error into the contract's terms.
pub fn http_error(status: u16, body: &[u8]) -> ModelError {
    #[derive(Deserialize)]
    struct Envelope {
        error: EngineFault,
    }
    match status {
        503 => ModelError::NotReady,
        504 => ModelError::Timeout,
        _ => {
            let message = serde_json::from_slice::<Envelope>(body)
                .map(|e| e.error.message)
                .unwrap_or_default();
            ModelError::Rejected(if message.is_empty() {
                format!("HTTP {status}")
            } else {
                shorten(&message)
            })
        }
    }
}

fn shorten(message: &str) -> String {
    message.chars().take(MAX_MESSAGE).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Message;

    fn request() -> Request {
        Request {
            messages: vec![
                Message {
                    speaker: Speaker::System,
                    text: "rules".into(),
                    image_png: None,
                },
                Message {
                    speaker: Speaker::User,
                    text: "look".into(),
                    image_png: Some([PNG, b"rest"].concat()),
                },
            ],
            schema: Some(json!({"type": "object"})),
            max_tokens: 200,
            think: false,
            prefill_only: false,
        }
    }

    fn body(request: &Request) -> Value {
        serde_json::from_slice(&request_body(request, "m").unwrap()).unwrap()
    }

    #[test]
    fn a_step_sends_schema_image_and_no_thinking() {
        let b = body(&request());
        assert_eq!(b["chat_template_kwargs"]["enable_thinking"], false);
        assert_eq!(
            b["response_format"]["json_schema"]["schema"],
            json!({"type": "object"})
        );
        assert_eq!(b["response_format"]["json_schema"]["strict"], true);
        assert_eq!(b["messages"][0]["content"], "rules");
        let url = b["messages"][1]["content"][0]["image_url"]["url"]
            .as_str()
            .unwrap();
        let png = BASE64_STANDARD
            .decode(url.strip_prefix("data:image/png;base64,").unwrap())
            .unwrap();
        assert!(png.ends_with(b"rest"));
        assert_eq!(b["messages"][1]["content"][1]["text"], "look");
    }

    /// Both engines make the model write an object's keys in the order the schema lists them. If a step did not
    /// start with `op`, as it does in the prompt, `{"op":"type"` would be refused, and so would key, scroll and
    /// done: the model could never type or finish.
    #[test]
    fn a_step_starts_with_its_operation_as_the_prompt_shows_it() {
        let request = Request {
            schema: Some(contract::Turn::schema()),
            ..request()
        };
        let sent = String::from_utf8(request_body(&request, "m").unwrap()).unwrap();
        let steps = body(&request)["response_format"]["json_schema"]["schema"]["properties"]
            ["steps"]["items"]["anyOf"]
            .as_array()
            .unwrap()
            .len();
        assert!(steps > 10);
        assert_eq!(
            sent.matches(r#""properties":{"op":{"const":"#).count(),
            steps
        );
        let position = |key: &str| sent.find(&format!(r#""{key}":{{"#)).unwrap();
        assert!(position("say") < position("steps"));
    }

    #[test]
    fn only_a_text_that_is_made_up_leaves_something_to_chance() {
        let step = body(&request());
        assert_eq!(step["temperature"], 0);
        assert!(step.get("min_p").is_none());
        let story = Request {
            schema: None,
            ..request()
        };
        let b = body(&story);
        assert!((0.6..=1.0).contains(&b["temperature"].as_f64().unwrap()));
        assert!(b.get("response_format").is_none() && b.get("min_p").is_some());
        let warm = body(&Request {
            prefill_only: true,
            ..story
        });
        assert_eq!(warm["temperature"], 0, "only the cache is warmed");
    }

    #[test]
    fn prefill_keeps_the_messages_and_asks_for_one_token() {
        let full = body(&request());
        let b = body(&Request {
            prefill_only: true,
            think: true,
            ..request()
        });
        assert_eq!(
            b["messages"], full["messages"],
            "a different prompt would warm the wrong cache"
        );
        assert_eq!(b["chat_template_kwargs"], full["chat_template_kwargs"]);
        assert_eq!(b["max_tokens"], 1);
        assert!(b.get("response_format").is_none());
    }

    #[test]
    fn other_image_formats_are_refused_before_sending() {
        let mut r = request();
        r.messages[1].image_png = Some(b"\xff\xd8\xffJPEG".to_vec());
        assert!(matches!(
            request_body(&r, "m"),
            Err(ModelError::Rejected(_))
        ));
    }

    #[test]
    fn cached_tokens_are_counted_the_same_for_both_engines() {
        let expect = Tokens {
            prompt: 4062,
            cached: 3441,
            output: 85,
        };
        let count = |engine, data: &str| {
            let mut a = Assembly::new(engine);
            a.event(data).unwrap();
            a.tokens()
        };
        let usage = r#"{"choices":[],"usage":{"prompt_tokens":4062,"completion_tokens":85,"prompt_tokens_details":{"cached_tokens":3441}}}"#;
        assert_eq!(count(EngineKind::Splash, usage), expect);
        assert_eq!(count(EngineKind::Llama, usage), expect);
        let bare = r#"{"choices":[],"usage":{"prompt_tokens":4062,"completion_tokens":85},"timings":{"cache_n":3441,"prompt_n":621}}"#;
        assert_eq!(count(EngineKind::Llama, bare), expect);
        assert_eq!(
            count(
                EngineKind::Llama,
                r#"{"timings":{"cache_n":3441,"prompt_n":621,"predicted_n":85}}"#
            ),
            expect
        );
        assert_eq!(
            count(
                EngineKind::Splash,
                r#"{"timings":{"cache_n":3441,"prompt_n":4062,"predicted_n":85}}"#
            ),
            expect
        );
    }

    #[test]
    fn hidden_reasoning_is_not_part_of_the_reply() {
        let mut a = Assembly::new(EngineKind::Splash);
        assert_eq!(
            a.event(r#"{"choices":[{"delta":{"reasoning_content":"hmm"}}]}"#),
            Ok(None)
        );
        assert_eq!(
            a.event(r#"{"choices":[{"delta":{"content":"hi"},"finish_reason":null}]}"#),
            Ok(Some("hi".into()))
        );
        assert_eq!(a.text, "hi");
        assert!(!a.complete());
    }

    #[test]
    fn errors_keep_their_meaning_and_stay_short() {
        assert_eq!(http_error(503, b""), ModelError::NotReady);
        assert_eq!(
            http_error(
                400,
                br#"{"error":{"message":"bad schema","type":"invalid_request_error"}}"#
            ),
            ModelError::Rejected("bad schema".into())
        );
        assert_eq!(
            http_error(500, b"<html>"),
            ModelError::Rejected("HTTP 500".into())
        );
        let long = format!(r#"{{"error":{{"message":"{}"}}}}"#, "x".repeat(9000));
        assert!(
            matches!(http_error(400, long.as_bytes()), ModelError::Rejected(m) if m.len() == MAX_MESSAGE)
        );
    }
}
