//! Reads a turn while the model is still writing it, so that each step can run as soon as its
//! closing brace arrives.

use contract::{MAX_STEPS, Step};
use serde_json::Value;

/// The field for what will still be left to do after the steps of a reply.
pub const LEFT: &str = "rest";

/// The field of a step that names its target. The model writes it before the reference, which it then copies far more
/// reliably than from memory.
pub const ON: &str = "on";

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Say(String),
    /// What the model says will still be to do after its steps.
    Left(String),
    /// What the next step is meant for, in the words of the screen.
    On(String),
    Step(Step),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CodecError {
    #[error("step {index} is not valid: {message}")]
    BadStep { index: usize, message: String },
    #[error("step {index} comes after a step that must be last")]
    AfterLast { index: usize },
    #[error("more than {MAX_STEPS} steps")]
    TooMany,
    #[error("the answer ended early")]
    Truncated,
    #[error(
        "the answer was too long and its end is missing. Send fewer steps, or less text in each"
    )]
    TooLong,
    #[error("the answer has no steps")]
    Empty,
    #[error("the answer is not the expected JSON: {0}")]
    Malformed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// Before the opening brace. Some engines send white space or a thinking block first.
    Before,
    Inside,
    After,
}

/// Incremental reader for one [`contract::Turn`].
#[derive(Debug)]
pub struct TurnReader {
    text: String,
    /// Next byte to look at.
    at: usize,
    mode: Mode,
    depth: u32,
    in_string: bool,
    escaped: bool,
    /// Start of the string or step being read.
    start: usize,
    key: Option<String>,
    /// The last string read at the top level, until we know whether it was a key.
    word: Option<String>,
    in_steps: bool,
    steps: usize,
    /// The name that came with the last step.
    on: Option<String>,
    closed: bool,
    /// End of the last step that was handed out.
    accepted: usize,
}

impl Default for TurnReader {
    fn default() -> Self {
        Self {
            text: String::new(),
            at: 0,
            mode: Mode::Before,
            depth: 0,
            in_string: false,
            escaped: false,
            start: 0,
            key: None,
            word: None,
            in_steps: false,
            steps: 0,
            on: None,
            closed: false,
            accepted: 0,
        }
    }
}

impl TurnReader {
    pub fn feed(&mut self, delta: &str) -> Result<Vec<Piece>, CodecError> {
        self.text.push_str(delta);
        let mut out = Vec::new();
        while self.at < self.text.len() {
            // All structural characters are ASCII, so bytes of longer characters pass through.
            let b = self.text.as_bytes()[self.at];
            self.at += 1;
            match self.mode {
                Mode::Before => self.begin(b),
                Mode::Inside => {
                    if let Some(piece) = self.inside(b)? {
                        out.extend(self.on.take().map(Piece::On));
                        out.push(piece);
                    }
                }
                Mode::After => {}
            }
        }
        Ok(out)
    }

    fn begin(&mut self, b: u8) {
        if b != b'{' {
            return;
        }
        let before = &self.text[..self.at];
        if before.contains("<think>") && !before.contains("</think>") {
            return;
        }
        self.mode = Mode::Inside;
        self.depth = 1;
    }

    fn inside(&mut self, b: u8) -> Result<Option<Piece>, CodecError> {
        if self.in_string {
            match b {
                _ if self.escaped => self.escaped = false,
                b'\\' => self.escaped = true,
                b'"' => {
                    self.in_string = false;
                    if self.depth == 1 {
                        return self.top_level_string();
                    }
                }
                _ => {}
            }
            return Ok(None);
        }
        match b {
            b'"' => {
                self.in_string = true;
                if self.depth == 1 {
                    self.start = self.at - 1;
                }
            }
            b':' if self.depth == 1 => self.key = self.word.take(),
            b',' if self.depth == 1 => {
                self.key = None;
                self.word = None;
            }
            b'{' | b'[' => {
                self.depth += 1;
                if b == b'[' && self.depth == 2 && self.key.as_deref() == Some("steps") {
                    self.in_steps = true;
                } else if b == b'{' && self.depth == 3 && self.in_steps {
                    self.start = self.at - 1;
                }
            }
            b'}' | b']' => {
                self.depth = self.depth.saturating_sub(1);
                if self.depth == 2 && self.in_steps && b == b'}' {
                    return self.step().map(Some);
                }
                if self.depth == 1 {
                    self.in_steps = false;
                }
                if self.depth == 0 {
                    self.mode = Mode::After;
                }
            }
            _ => {}
        }
        Ok(None)
    }

    fn top_level_string(&mut self) -> Result<Option<Piece>, CodecError> {
        let raw = &self.text[self.start..self.at];
        let s: String =
            serde_json::from_str(raw).map_err(|e| CodecError::Malformed(e.to_string()))?;
        match self.key.as_deref() {
            Some("say") => return Ok(Some(Piece::Say(s))),
            Some(LEFT) => return Ok(Some(Piece::Left(s))),
            _ => {}
        }
        self.word = Some(s);
        Ok(None)
    }

    fn step(&mut self) -> Result<Piece, CodecError> {
        self.steps += 1;
        let index = self.steps;
        if index > MAX_STEPS {
            return Err(CodecError::TooMany);
        }
        if self.closed {
            return Err(CodecError::AfterLast { index });
        }
        let bad = |e: serde_json::Error| CodecError::BadStep {
            index,
            message: e.to_string(),
        };
        let mut step: Value = serde_json::from_str(&self.text[self.start..self.at]).map_err(bad)?;
        // Not part of the action itself. It is compared with the real target before anything happens.
        let on = step.as_object_mut().and_then(|s| s.shift_remove(ON));
        self.on = on.and_then(|v| v.as_str().map(str::to_string));
        let step: Step = serde_json::from_value(step).map_err(bad)?;
        self.closed = step.ends_batch();
        self.accepted = self.at;
        Ok(Piece::Step(step))
    }

    /// Call when the model has stopped. Fails unless a whole turn arrived.
    pub fn finish(&self) -> Result<(), CodecError> {
        match self.mode {
            Mode::Before if self.text.trim().is_empty() => Err(CodecError::Empty),
            Mode::Before => Err(CodecError::Malformed("no object found".into())),
            Mode::Inside => Err(CodecError::Truncated),
            Mode::After if self.steps == 0 => Err(CodecError::Empty),
            Mode::After => Ok(()),
        }
    }

    /// What to keep in the conversation: the model's own words up to the last step that was handed
    /// out, closed properly. Keeping them unchanged lets the engine reuse its cache.
    pub fn transcript(&self) -> Option<String> {
        if self.accepted == 0 {
            return None;
        }
        let begin = self.text.find('{').unwrap_or(0);
        let begin = self.text[..self.accepted]
            .find("</think>")
            .and_then(|t| self.text[t..].find('{').map(|i| t + i))
            .unwrap_or(begin);
        if self.mode == Mode::After {
            let end = self.text.rfind('}').map_or(self.accepted, |i| i + 1);
            return Some(self.text[begin..end].to_string());
        }
        Some(format!("{}]}}", &self.text[begin..self.accepted]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{Ref, Turn};

    const TURN: &str = r#"{"say":"On it \"now\" {ok}","steps":[{"op":"type","r":"r4","text":"a } ] \\ \" é","mode":"insert"},{"op":"menu","path":["File","Save"]},{"op":"find","query":"x"}]}"#;

    #[test]
    fn steps_arrive_at_their_closing_brace_whatever_the_chunks() {
        let whole: Turn = serde_json::from_str(TURN).unwrap();
        for size in 1..12 {
            let mut reader = TurnReader::default();
            let mut pieces = Vec::new();
            let chars: Vec<char> = TURN.chars().collect();
            for chunk in chars.chunks(size) {
                pieces.extend(reader.feed(&chunk.iter().collect::<String>()).unwrap());
            }
            let expected: Vec<Piece> = [Piece::Say(whole.say.clone())]
                .into_iter()
                .chain(whole.steps.iter().cloned().map(Piece::Step))
                .collect();
            assert_eq!(pieces, expected, "chunks of {size}");
            assert_eq!(reader.finish(), Ok(()));
            assert_eq!(reader.transcript().as_deref(), Some(TURN));
        }
    }

    #[test]
    fn a_step_is_ready_before_the_turn_ends() {
        let mut r = TurnReader::default();
        let got = r
            .feed(r#"{"say":"","steps":[{"op":"click","r":"r1"}"#)
            .unwrap();
        assert_eq!(
            got,
            [
                Piece::Say(String::new()),
                Piece::Step(Step::Click { r: Ref(1) })
            ]
        );
        assert_eq!(r.finish(), Err(CodecError::Truncated));
        let kept: Turn = serde_json::from_str(&r.transcript().unwrap()).unwrap();
        assert_eq!(kept.steps.len(), 1);
    }

    #[test]
    fn a_step_can_name_what_it_is_meant_for() {
        let mut r = TurnReader::default();
        let text = r#"{"say":"","steps":[{"op":"click","on":"Go \"on\"","r":"r1"},{"op":"key","keys":"a"}]}"#;
        assert_eq!(
            r.feed(text).unwrap(),
            [
                Piece::Say(String::new()),
                Piece::On("Go \"on\"".into()),
                Piece::Step(Step::Click { r: Ref(1) }),
                Piece::Step(Step::Key { keys: "a".into() })
            ]
        );
        assert_eq!(r.transcript().as_deref(), Some(text));
    }

    #[test]
    fn a_half_written_step_is_not_kept() {
        let mut r = TurnReader::default();
        r.feed(r#"{"say":"","steps":[{"op":"click","r":"r1"},{"op":"click","r":"#)
            .unwrap();
        let kept: Turn = serde_json::from_str(&r.transcript().unwrap()).unwrap();
        assert_eq!(kept.steps, [Step::Click { r: Ref(1) }]);
    }

    #[test]
    fn bad_turns_are_rejected() {
        let feed = |s: &str| {
            let mut r = TurnReader::default();
            r.feed(s).and_then(|_| r.finish())
        };
        assert!(matches!(
            feed(r#"{"say":"","steps":[{"op":"click","r":"12"}]}"#),
            Err(CodecError::BadStep { index: 1, .. })
        ));
        assert!(matches!(
            feed(r#"{"say":"","steps":[{"op":"click","r":"r1","approved":true}]}"#),
            Err(CodecError::BadStep { .. })
        ));
        assert_eq!(
            feed(r#"{"say":"","steps":[{"op":"find","query":"x"},{"op":"key","keys":"a"}]}"#),
            Err(CodecError::AfterLast { index: 2 })
        );
        assert_eq!(feed(r#"{"say":"hi","steps":[]}"#), Err(CodecError::Empty));
        assert_eq!(feed("  "), Err(CodecError::Empty));
        assert!(matches!(
            feed("Sure, I will do that."),
            Err(CodecError::Malformed(_))
        ));
        let many = [r#"{"op":"key","keys":"a"}"#; MAX_STEPS + 1].join(",");
        assert_eq!(
            feed(&format!(r#"{{"say":"","steps":[{many}]}}"#)),
            Err(CodecError::TooMany)
        );
    }

    #[test]
    fn a_thinking_block_is_skipped() {
        let mut r = TurnReader::default();
        let text = format!("<think>maybe {{\"steps\":[]}}</think>\n{TURN}");
        assert_eq!(r.feed(&text).unwrap().len(), 4);
        assert_eq!(r.transcript().as_deref(), Some(TURN));
    }
}
