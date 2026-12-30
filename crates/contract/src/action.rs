//! What the model may ask for. `Turn::schema` is the grammar given to the engine.

use crate::{Ref, Shape, WindowRef};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const MAX_STEPS: usize = 8;
/// Characters in one `type` step. llama-server silently ignores any limit above 2000.
pub const MAX_TYPED: u32 = 2000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    /// At most one short sentence for the person. Empty when there is nothing useful to say.
    pub say: String,
    pub steps: Vec<Step>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeMode {
    #[default]
    Insert,
    Replace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoneStatus {
    Complete,
    Partial,
    Blocked,
}

/// What the media keys of a keyboard do. None of them names an app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaAction {
    /// Starts what is paused and pauses what plays.
    PlayPause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    /// Turns the sound off, or on again.
    Mute,
}

/// What a wait is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cue {
    Appears,
    Gone,
    /// Anything in the window.
    Changes,
    Download,
}

/// What to do once it has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Then {
    Tell,
    Click,
    GoOn,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    Click {
        r: Ref,
    },
    DoubleClick {
        r: Ref,
    },
    RightClick {
        r: Ref,
    },
    Type {
        r: Ref,
        text: String,
        mode: TypeMode,
    },
    /// Text that the model has to make up, such as a story or a letter. It is written outside of this format, where no
    /// quotation marks and no limit for one step are in the way, and it appears while it is being written.
    Write {
        r: Ref,
        /// What to write, with everything that the person said about it.
        what: String,
    },
    /// For example `cmd+shift+s`.
    Key {
        keys: String,
    },
    Scroll {
        r: Ref,
        dir: Direction,
    },
    /// Pick up `r` and put it down on `to`, which is called `onto`.
    Drag {
        r: Ref,
        onto: String,
        to: Ref,
    },
    /// Mark words. Empty means all of it, `start … end` everything between.
    Select {
        r: Ref,
        text: String,
    },
    /// Set a slider, in percent of its way.
    Slide {
        r: Ref,
        to: u8,
    },
    /// Point at it and stay.
    Hover {
        r: Ref,
    },
    /// Menu bar path, outermost first.
    Menu {
        path: Vec<String>,
    },
    Open {
        app: String,
    },
    OpenUrl {
        url: String,
    },
    Focus {
        w: WindowRef,
    },
    /// Volume and playback, whatever is in front.
    Media {
        action: MediaAction,
    },
    /// Wait until this text is visible, at most a few seconds.
    WaitFor {
        text: String,
    },
    /// Search the full tree, including elements pruned from the prompt.
    Find {
        query: String,
    },
    /// Locate something by sight. The harness answers with a new ref, never with coordinates.
    Look {
        what: String,
    },
    /// Wait as long as it takes. The Mac and Tip are free meanwhile.
    Watch {
        until: Cue,
        text: String,
        then: Then,
    },
    /// Point something out to the person without acting.
    Show {
        r: Ref,
        mark: Shape,
        note: String,
    },
    Ask {
        question: String,
    },
    Done {
        status: DoneStatus,
        evidence: String,
    },
}

impl Step {
    /// These end a batch, because the next step depends on their answer.
    pub fn ends_batch(&self) -> bool {
        matches!(
            self,
            Step::Find { .. }
                | Step::Look { .. }
                | Step::Watch { .. }
                | Step::Ask { .. }
                | Step::Done { .. }
        )
    }

    /// The same step on another element. Steps without a target stay as they are.
    pub fn with_target(mut self, new: Ref) -> Step {
        if let Step::Click { r }
        | Step::DoubleClick { r }
        | Step::RightClick { r }
        | Step::Type { r, .. }
        | Step::Write { r, .. }
        | Step::Scroll { r, .. }
        | Step::Drag { r, .. }
        | Step::Select { r, .. }
        | Step::Slide { r, .. }
        | Step::Hover { r }
        | Step::Show { r, .. } = &mut self
        {
            *r = new;
        }
        self
    }

    pub fn target(&self) -> Option<Ref> {
        match self {
            Step::Click { r }
            | Step::DoubleClick { r }
            | Step::RightClick { r }
            | Step::Type { r, .. }
            | Step::Write { r, .. }
            | Step::Scroll { r, .. }
            | Step::Drag { r, .. }
            | Step::Select { r, .. }
            | Step::Slide { r, .. }
            | Step::Hover { r }
            | Step::Show { r, .. } => Some(*r),
            _ => None,
        }
    }
}

impl Turn {
    /// JSON schema for constrained output. Uses only keywords that both supported engines enforce.
    pub fn schema() -> Value {
        let r = json!({"type": "string", "pattern": "^r[0-9]{1,6}$"});
        let text = |max: u32| json!({"type": "string", "maxLength": max});
        let step = |op: &str, props: Value| {
            let mut p = serde_json::Map::from_iter([("op".to_string(), json!({"const": op}))]);
            p.extend(props.as_object().cloned().unwrap_or_default());
            let required: Vec<_> = p.keys().cloned().collect();
            json!({"type": "object", "additionalProperties": false, "required": required, "properties": p})
        };
        let steps = vec![
            step("click", json!({"r": r})),
            step("double_click", json!({"r": r})),
            step("right_click", json!({"r": r})),
            step(
                "type",
                json!({"r": r, "text": text(MAX_TYPED), "mode": {"enum": ["insert", "replace"]}}),
            ),
            step("write", json!({"r": r, "what": text(400)})),
            step(
                "key",
                json!({"keys": {"type": "string", "pattern": "^((cmd|shift|opt|ctrl)\\+){0,4}[a-z0-9_]{1,12}$"}}),
            ),
            step(
                "scroll",
                json!({"r": r, "dir": {"enum": ["up", "down", "left", "right"]}}),
            ),
            step("drag", json!({"r": r, "onto": text(50), "to": r})),
            step("select", json!({"r": r, "text": text(200)})),
            step(
                "slide",
                json!({"r": r, "to": {"type": "integer", "minimum": 0, "maximum": 100}}),
            ),
            step("hover", json!({"r": r})),
            step(
                "menu",
                json!({"path": {"type": "array", "minItems": 1, "maxItems": 5, "items": text(80)}}),
            ),
            step("open", json!({"app": text(80)})),
            step("open_url", json!({"url": text(2000)})),
            step(
                "focus",
                json!({"w": {"type": "string", "pattern": "^w[0-9]{1,6}$"}}),
            ),
            step(
                "media",
                json!({"action": {"enum": ["play_pause", "next", "previous", "volume_up", "volume_down", "mute"]}}),
            ),
            step("wait_for", json!({"text": text(200)})),
            step("find", json!({"query": text(120)})),
            step("look", json!({"what": text(160)})),
            step(
                "watch",
                json!({"until": {"enum": ["appears", "gone", "changes", "download"]}, "text": text(120), "then": {"enum": ["tell", "click", "go_on"]}}),
            ),
            step(
                "show",
                json!({"r": r, "mark": {"enum": ["circle", "arrow", "underline", "number"]}, "note": text(60)}),
            ),
            step("ask", json!({"question": text(240)})),
            step(
                "done",
                json!({"status": {"enum": ["complete", "partial", "blocked"]}, "evidence": text(240)}),
            ),
        ];
        json!({
            "type": "object", "additionalProperties": false, "required": ["say", "steps"],
            "properties": {
                "say": text(160),
                "steps": {"type": "array", "minItems": 1, "maxItems": MAX_STEPS, "items": {"anyOf": steps}}
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_schema_op_parses_and_nothing_extra_does() {
        let turn: Turn = serde_json::from_str(r#"{"say":"","steps":[{"op":"type","r":"r4","text":"hi","mode":"replace"},{"op":"done","status":"complete","evidence":"r4 shows hi"}]}"#).unwrap();
        assert_eq!(turn.steps[0].target(), Some(Ref(4)));
        assert!(turn.steps[1].ends_batch());
        assert!(
            serde_json::from_str::<Turn>(
                r#"{"say":"","steps":[{"op":"click","r":"r4","approved":true}]}"#
            )
            .is_err()
        );

        let ops = Turn::schema()["properties"]["steps"]["items"]["anyOf"]
            .as_array()
            .unwrap()
            .len();
        assert_eq!(ops, 23, "schema and Step must list the same operations");
    }

    /// An engine makes the model write keys in schema order. With another key first, the model could not even begin
    /// `{"op":"type"`, which is how the prompt shows it.
    #[test]
    fn every_step_starts_with_its_operation() {
        for step in Turn::schema()["properties"]["steps"]["items"]["anyOf"]
            .as_array()
            .unwrap()
        {
            assert_eq!(
                step["properties"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .next()
                    .unwrap(),
                "op",
                "{step}"
            );
            assert_eq!(step["required"][0], "op", "{step}");
        }
    }

    #[test]
    fn the_newer_steps_parse_and_name_their_target() {
        for (step, target, ends) in [
            (
                r#"{"op":"drag","r":"r3","onto":"Invoices","to":"r9"}"#,
                Some(3),
                false,
            ),
            (
                r#"{"op":"select","r":"r4","text":"Dear Sam … regards"}"#,
                Some(4),
                false,
            ),
            (r#"{"op":"slide","r":"r5","to":40}"#, Some(5), false),
            (r#"{"op":"hover","r":"r6"}"#, Some(6), false),
            (
                r#"{"op":"watch","until":"appears","text":"Join","then":"click"}"#,
                None,
                true,
            ),
            (
                r#"{"op":"show","r":"r7","mark":"circle","note":""}"#,
                Some(7),
                false,
            ),
        ] {
            let read: Step = serde_json::from_str(step).unwrap();
            assert_eq!(read.target(), target.map(Ref), "{step}");
            assert_eq!(read.ends_batch(), ends, "{step}");
            assert_eq!(serde_json::to_string(&read).unwrap(), step);
        }
    }

    #[test]
    fn text_to_be_made_up_is_asked_for_in_a_few_words() {
        let step: Step =
            serde_json::from_str(r#"{"op":"write","r":"r4","what":"a short story"}"#).unwrap();
        assert_eq!(step.target(), Some(Ref(4)));
        assert_eq!(step.clone().with_target(Ref(5)).target(), Some(Ref(5)));
        assert!(!step.ends_batch(), "done may follow in the same reply");
        assert!(Turn::schema().to_string().contains(r#"{"const":"write"}"#));
    }

    #[test]
    fn every_media_action_in_the_schema_parses() {
        let schema = Turn::schema();
        let steps = schema["properties"]["steps"]["items"]["anyOf"]
            .as_array()
            .unwrap();
        let media = steps
            .iter()
            .find(|s| s["properties"]["op"]["const"] == "media")
            .unwrap();
        let actions = media["properties"]["action"]["enum"].as_array().unwrap();
        assert_eq!(actions.len(), 6);
        for action in actions {
            assert!(
                serde_json::from_value::<Step>(json!({"op": "media", "action": action})).is_ok(),
                "{action}"
            );
        }
    }

    #[test]
    fn typed_text_stays_within_what_both_engines_enforce() {
        let schema = Turn::schema();
        let steps = schema["properties"]["steps"]["items"]["anyOf"]
            .as_array()
            .unwrap();
        let typing = steps
            .iter()
            .find(|s| s["properties"]["op"]["const"] == "type")
            .unwrap();
        assert_eq!(typing["properties"]["text"]["maxLength"], 2000);
    }
}
