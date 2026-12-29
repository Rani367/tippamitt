//! A second opinion on what the person asked for. The word lists know ten languages and miss one sentence in seven in
//! fresh wording, so for other languages than English a model may be asked as well.
//!
//! It is shown the person's own words and nothing else, so no screen, note or app can answer it. The question is put
//! together here for that reason, and not by whoever sends it. A "no" that the lists have found stays a "no".

use crate::asked::{FINAL, ways_to_say};
use crate::gate::Gate;
use crate::lexicon::Kind;
use contract::{Epoch, Message, Request, Speaker, ui::AskMe};
use serde::Deserialize;
use serde_json::json;

const QUESTION: &str = "\
A person tells an assistant what to do on their Mac. WORDS is all they said, in any language. For each kind of act, decide what their words want.
asks: acts that they want done now, also when they say it in a roundabout way.
forbids: acts that they say not to do, or want to do themselves, or want to see first.
Leave out what they only mention, such as a mail that was sent or a payment that was made, and what is meant for later, such as a reminder.
send: messages, mail, replies, calls. publish: posts that others can see. submit: forms, sign-ups, bookings without payment. pay: buying, ordering, reserving, transfers. delete: for good. share: giving others access. install: apps. run: scripts and commands. upload: files to a website.
Answer with JSON.";

const MAX_TOKENS: u32 = 60;
/// In characters. What is longer is a letter or a page that they dictate. Half of it would be a guess, and all of it would
/// take too long.
const LONGEST: usize = 2_000;

/// What the model makes of the words.
#[derive(Debug)]
pub(crate) struct Opinion {
    asks: Vec<Kind>,
    forbids: Vec<Kind>,
}

#[derive(Deserialize)]
struct Answer {
    asks: Vec<String>,
    forbids: Vec<String>,
}

fn name(kind: Kind) -> String {
    kind.verb().to_lowercase()
}

impl Opinion {
    /// `None` if it is not the answer that was asked for, which then counts as none.
    fn read(answer: &str) -> Option<Self> {
        let object = answer.get(answer.find('{')?..=answer.rfind('}')?)?;
        let answer: Answer = serde_json::from_str(object).ok()?;
        let kinds = |names: Vec<String>| {
            let known = |n: &String| FINAL.into_iter().find(|k| name(*k) == *n);
            names.iter().map(known).collect::<Option<Vec<_>>>()
        };
        Some(Self {
            asks: kinds(answer.asks)?,
            forbids: kinds(answer.forbids)?,
        })
    }

    /// A button may call it something else than the person does, as for the lists.
    pub fn asks_for(&self, kind: Kind) -> bool {
        !self.forbids.contains(&kind) && ways_to_say(kind).iter().any(|k| self.asks.contains(k))
    }

    pub fn rules_out(&self, kind: Kind) -> bool {
        let ways = ways_to_say(kind);
        self.forbids.contains(&kind)
            || (ways.iter().any(|k| self.forbids.contains(k)) && !self.asks_for(kind))
    }
}

impl Gate {
    /// The language of the request, such as `he-IL`. Without one it counts as English.
    pub fn speaks(&mut self, language: &str) {
        self.language = language.to_string();
    }

    /// What to ask about the heads-up or the card that is waiting now. `None` if the answer would change nothing: in
    /// English, once it is answered, and where the person's "Ask me" setting or a plain "no" has decided already.
    pub fn second_opinion(&self) -> Option<Request> {
        let is_english = matches!(self.language.split(['-', '_']).next(), Some("" | "en"));
        let task = &self.work.task;
        let is_open = || {
            let mut kinds = self.waiting_kinds();
            kinds.any(|k| !task.ruled_out(k))
        };
        if is_english
            || self.ask_me != AskMe::Surprises
            || task.by_hand
            || task.opinion.is_some()
            || !is_open()
        {
            return None;
        }
        let words = self.work.said.join("\n");
        if words.chars().count() > LONGEST {
            return None;
        }
        let kinds: Vec<String> = FINAL.into_iter().map(name).collect();
        let list = json!({"type": "array", "maxItems": 4, "items": {"enum": kinds}});
        let message = |speaker, text| Message {
            speaker,
            text,
            image_png: None,
        };
        Some(Request {
            messages: vec![
                message(Speaker::System, QUESTION.into()),
                message(
                    Speaker::User,
                    format!("WORDS {}", serde_json::Value::from(words)),
                ),
            ],
            schema: Some(json!({
                "type": "object", "additionalProperties": false, "required": ["asks", "forbids"],
                "properties": {"asks": list, "forbids": list}
            })),
            max_tokens: MAX_TOKENS,
            think: false,
            prefill_only: false,
        })
    }

    /// The answer to [`Gate::second_opinion`], and the epoch in which it was asked. Ignored if the person has said more
    /// since, or if it cannot be read. Judge again afterwards: a heads-up that is on does not go ahead against it.
    pub fn take_opinion(&mut self, epoch: Epoch, answer: &str) {
        if epoch == self.epoch {
            self.work.task.opinion = Opinion::read(answer).or(self.work.task.opinion.take());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_that_was_not_asked_for_is_none() {
        for bad in [
            "",
            "yes",
            "}{",
            r#"{"asks":["send"]}"#,
            r#"{"asks":["send"],"forbids":["everything"]}"#,
        ] {
            assert!(Opinion::read(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_kind_goes_by_the_names_that_people_have_for_it() {
        let read = |s: &str| Opinion::read(s).unwrap();
        let o = read(r#"{"asks":["send"],"forbids":[]}"#);
        assert!(o.asks_for(Kind::Send) && o.asks_for(Kind::Submit));
        assert!(!o.asks_for(Kind::Pay) && !o.asks_for(Kind::Delete));
        let o = read(r#"{"asks":[],"forbids":["send"]}"#);
        assert!(o.rules_out(Kind::Send) && o.rules_out(Kind::Publish));
        let o = read(r#"{"asks":["publish"],"forbids":["send"]}"#);
        assert!(o.rules_out(Kind::Send) && !o.asks_for(Kind::Send));
        assert!(o.asks_for(Kind::Publish) && !o.rules_out(Kind::Publish));
    }
}
