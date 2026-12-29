//! Short side questions to the model, each in its own fresh conversation.

use contract::{Message, ModelError, Planner, Request, Speaker};
use serde::de::DeserializeOwned;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AskError {
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error("the model's answer could not be read: {0}")]
    Unreadable(String),
}

pub(crate) async fn ask<T: DeserializeOwned>(
    planner: &dyn Planner,
    system: &str,
    question: String,
    image_png: Option<Vec<u8>>,
    schema: Value,
    max_tokens: u32,
) -> Result<T, AskError> {
    let request = Request {
        messages: vec![
            Message {
                speaker: Speaker::System,
                text: system.into(),
                image_png: None,
            },
            Message {
                speaker: Speaker::User,
                text: question,
                image_png,
            },
        ],
        schema: Some(schema),
        max_tokens,
        think: false,
        prefill_only: false,
    };
    let reply = planner.run(request, &|_| {}).await?;
    let text = reply.text.rsplit("</think>").next().unwrap_or_default();
    let object = text
        .find('{')
        .zip(text.rfind('}'))
        .filter(|(a, b)| a < b)
        .map(|(a, b)| &text[a..=b]);
    let object = object.ok_or_else(|| AskError::Unreadable("no object".into()))?;
    serde_json::from_str(object).map_err(|e| AskError::Unreadable(e.to_string()))
}
