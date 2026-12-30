//! Writes a longer text into the document while the model is still making it up.

use super::{
    CutOff, Session,
    act::{Plan, Ran, label_of_writing},
    input::Interrupt,
    replay::NOTES_FOR_A_TEXT,
};
use crate::memory::standing;
use crate::scribe::{self, Brief, Scribe};
use crate::snapshot::quote;
use contract::{Effect, ModelError, Ref, Snapshot, Step, TypeMode, WindowRef, ui::UiEvent};
use std::sync::Arc;

/// One text that goes into the document in many pieces, and is one step for the person.
pub(super) struct Writing {
    pub label: String,
    /// The number of the step, once the first piece has been typed.
    pub index: Option<u32>,
    /// Everything that has arrived.
    pub text: String,
}

/// What came of it.
pub(super) struct Written {
    /// Everything that has arrived.
    pub text: String,
    /// Why it stopped early.
    pub trouble: Option<Trouble>,
    /// Each piece was read back.
    pub is_confirmed: bool,
}

pub(super) enum Trouble {
    /// A piece did not go through.
    Step(Ran),
    /// The model stopped in the middle.
    Model(ModelError),
}

impl Session {
    /// `screen` is the window that the target was chosen in.
    pub(super) async fn write_text(
        &mut self,
        r: Ref,
        what: &str,
        screen: &Arc<Snapshot>,
        expected: Option<WindowRef>,
    ) -> Result<Written, Interrupt> {
        let before = self.text_before(r, screen).await?;
        let place = screen.window.title.clone();
        let is_drawn = screen
            .elements
            .iter()
            .any(|e| e.r == r && e.role == "editor");
        let cut = self.task.cut_off.take();
        let is_rest = cut.is_some_and(|c| c.r == r || (c.is_drawn && is_drawn));
        // What cannot be read any more is still known.
        let before = match before.trim() {
            "" if is_rest => self.task.drawn_text.clone(),
            _ => before,
        };
        let (notes, _) = standing(&self.world.shelf.memory(), NOTES_FOR_A_TEXT);
        let request = scribe::request(&Brief {
            asked: &self.task.words,
            what,
            notes: &notes,
            before: &before,
            place: &place,
            is_rest,
        });
        self.writing = Some(Writing {
            label: label_of_writing(r, screen),
            index: None,
            text: String::new(),
        });
        let scribe = if is_rest {
            Scribe::for_the_rest()
        } else if before.trim().is_empty() {
            Scribe::default()
        } else {
            Scribe::behind(&before, &place)
        };
        let result = self.pour(r, request, expected, scribe).await;
        let writing = self.writing.take();
        if result.is_err()
            && let Some(cut) = writing.as_ref().filter(|w| w.index.is_some())
        {
            // The person spoke up or took over. The text stays where it is, and may be wanted whole.
            self.task.has_written = true;
            let told = format!(
                "write into {r} stopped in the middle, because the person did something. So far there are {}. The last words may be cut. If they still want this text, go on with write, which adds the rest and does not begin again",
                scribe::summary(&cut.text)
            );
            self.task.cut_off = Some(CutOff { r, is_drawn, told });
        }
        if let Ok(written) = &result
            && let Some((index, label)) = writing.and_then(|w| Some((w.index?, w.label)))
        {
            let ok = Some(written.trouble.is_none());
            self.send(UiEvent::Step { index, label, ok });
        }
        result
    }

    async fn pour(
        &mut self,
        r: Ref,
        request: contract::Request,
        expected: Option<WindowRef>,
        mut scribe: Scribe,
    ) -> Result<Written, Interrupt> {
        let mut generation = self.generate(request);
        let mut out = Written {
            text: String::new(),
            trouble: None,
            is_confirmed: true,
        };
        while let Some(delta) = self.during(generation.text.recv()).await? {
            for piece in scribe.feed(&delta) {
                if !self.put(r, piece, expected, &mut out).await? {
                    return Ok(out);
                }
            }
        }
        for piece in scribe.finish() {
            if !self.put(r, piece, expected, &mut out).await? {
                return Ok(out);
            }
        }
        let reply = self.during(generation.reply.join_next()).await?;
        out.trouble = match reply {
            Some(Ok(Ok(_))) => None,
            Some(Ok(Err(e))) => Some(Trouble::Model(e)),
            Some(Err(_)) | None => Some(Trouble::Model(ModelError::Crashed(
                "the request failed".into(),
            ))),
        };
        Ok(out)
    }

    /// One piece. `false` if the rest has nowhere to go.
    async fn put(
        &mut self,
        r: Ref,
        text: String,
        expected: Option<WindowRef>,
        out: &mut Written,
    ) -> Result<bool, Interrupt> {
        let step = Step::Type {
            r,
            text: text.clone(),
            mode: TypeMode::Insert,
        };
        let ran = self.carry_out(&Plan::Step(step), expected).await?;
        match ran {
            Ran::Effect { effect, .. } if effect != Effect::NoVisibleChange => {
                out.is_confirmed &= matches!(effect, Effect::Confirmed { .. });
                out.text.push_str(&text);
                if let Some(writing) = &mut self.writing {
                    writing.text.push_str(&text);
                }
                Ok(true)
            }
            // Nothing more is typed into something that does not take it.
            other => {
                out.trouble = Some(Trouble::Step(other));
                Ok(false)
            }
        }
    }

    /// What stands in front of the caret, as far as anybody can know.
    async fn text_before(&mut self, r: Ref, screen: &Arc<Snapshot>) -> Result<String, Interrupt> {
        let field = screen.elements.iter().find(|e| e.r == r && !e.secure);
        if let Some(value) = field.and_then(|e| e.value.clone()) {
            return Ok(value);
        }
        let is_editor = field.is_some_and(|e| e.role == "editor");
        let Some(place) = Self::drawn_part(screen).filter(|_| is_editor) else {
            return Ok(String::new());
        };
        let limit = self.config.pace.sight;
        let sight = self.see_drawn(place, false, limit).await?;
        Ok(sight.map(|s| s.lines.join("\n")).unwrap_or_default())
    }
}

/// How the end of a writing step is told to the planner.
pub(super) fn told(written: &Written, is_drawn: bool) -> String {
    let what = scribe::summary(&written.text);
    let how = if written.is_confirmed {
        "confirmed, the text is there: "
    } else if is_drawn {
        "typed at the caret. This page draws its text, so PICTURE shows it and SCREEN does not: "
    } else {
        "typed, and nothing tells whether it arrived. Look for it in SCREEN: "
    };
    match &written.trouble {
        None => format!("{how}{what}"),
        Some(Trouble::Model(ModelError::Truncated { .. })) => format!(
            "{how}{what}. It was cut off, because it got too long. Go on with write if more is needed"
        ),
        Some(Trouble::Model(e)) => format!(
            "stopped in the middle, because the model failed: {}. So far there are {what}",
            quote(&e.to_string(), 80)
        ),
        Some(Trouble::Step(_)) => format!("stopped in the middle. So far there are {what}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_read_back_is_called_confirmed() {
        let written = |is_confirmed| Written {
            text: "The Keeper".into(),
            trouble: None,
            is_confirmed,
        };
        assert!(told(&written(true), false).starts_with("confirmed"));
        for is_drawn in [false, true] {
            assert!(told(&written(false), is_drawn).starts_with("typed"));
        }
    }
}
