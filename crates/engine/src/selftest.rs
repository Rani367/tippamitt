//! One small request that uses everything a real step needs: an image, a schema and an answer that can be wrong.

use crate::{Client, ModelPaths};
use contract::{BoxFuture, Message, Planner, Request, Speaker};
use serde_json::{Value, json};
use std::sync::Arc;

/// A plain red square.
const PICTURE: &[u8] = include_bytes!("../data/selftest.png");

/// Runs once after the first start. An error text means "do not use this engine".
pub type SelfTest = Arc<dyn Fn(Client) -> BoxFuture<'static, Result<(), String>> + Send + Sync>;

pub fn standard(model: &ModelPaths) -> SelfTest {
    let sees = model.projector.is_some();
    Arc::new(move |client| Box::pin(async move { check(&client, sees).await }))
}

async fn check(client: &Client, sees: bool) -> Result<(), String> {
    let (text, image_png) = if sees {
        ("Which colour is this square?", Some(PICTURE.to_vec()))
    } else {
        ("Which colour is a ripe tomato?", None)
    };
    let request = Request {
        messages: vec![Message {
            speaker: Speaker::User,
            text: format!("{text} Reply as JSON with the key \"colour\"."),
            image_png,
        }],
        schema: Some(json!({
            "type": "object", "additionalProperties": false, "required": ["colour"],
            "properties": {"colour": {"enum": ["blue", "green", "red", "yellow"]}}
        })),
        max_tokens: 40,
        think: false,
        prefill_only: false,
    };
    let reply = client
        .run(request, &|_| {})
        .await
        .map_err(|e| e.to_string())?;
    let answer: Value = serde_json::from_str(&reply.text)
        .map_err(|_| "it ignored the required reply format".to_owned())?;
    match answer["colour"].as_str() {
        Some("red") => Ok(()),
        Some(other) => Err(format!("it saw {other} instead of red")),
        None => Err("it ignored the required reply format".into()),
    }
}
