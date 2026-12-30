//! The form of the next answer. The contract says what a turn can look like at all. This adds a few words of thought
//! before the steps when they are worth their time, and after a thought it leaves out every action that is known to lead
//! nowhere. The engine enforces it, so the model cannot even begin to write such a step.
//!
//! References are limited only after a thought. A model that is held back in the middle of a step it has already decided
//! on writes the next best number instead, and presses something else.

use crate::codec::{LEFT, ON};
use crate::snapshot::prune;
use contract::{Element, Ref, Snapshot, Turn};
use serde_json::{Map, Value, json};

/// Written by the model for what a step before will bring up, which has no reference of its own yet.
pub const AHEAD: Ref = Ref(0);

/// Longer lists of references would slow the engine down more than they help.
const MOST_REFS: usize = 500;

/// Left to itself, a model in a hurry writes nothing.
const SHORTEST: u32 = 12;

/// What the model writes down before its steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Thought {
    /// Nothing. For a single command, speed is everything.
    #[default]
    None,
    /// The parts of the task, before the first step of a longer one, and what of them these steps leave open.
    Plan,
    /// What will still be left to do, carried from turn to turn.
    Left,
    /// What went wrong and what else could work, after a surprise.
    Think,
}

impl Thought {
    /// The fields and their forms. The length is the budget for thinking.
    fn fields(self) -> Vec<(&'static str, Value)> {
        let text =
            |min: u32, max: u32| json!({"type": "string", "minLength": min, "maxLength": max});
        let left = (LEFT, text(4, 200));
        // Every word of it stands between the person and the first step.
        let part = json!({"type": "string", "maxLength": 60});
        let plan = json!({"type": "array", "minItems": 1, "maxItems": 6, "items": part});
        match self {
            Thought::None => Vec::new(),
            Thought::Plan => vec![("plan", plan), left],
            Thought::Left => vec![left],
            Thought::Think => vec![("think", text(SHORTEST, 700))],
        }
    }
}

/// What can be pointed at now.
#[derive(Default)]
pub struct Choices<'a> {
    pub screen: Option<&'a Snapshot>,
    /// Found by a search or by sight, and whether it takes text.
    pub found: &'a [(Ref, bool)],
    /// Operations that have led nowhere so often that something else has to be tried.
    pub worn_out: &'a [String],
    /// Operations that have no place in this request.
    pub barred: &'a [&'a str],
}

/// The person does the steps of a lesson, so only those are on offer that somebody can do by hand.
pub const NOT_IN_A_LESSON: &[&str] = &["write", "hover", "watch"];

pub fn takes_text(e: &Element) -> bool {
    matches!(
        e.role.as_str(),
        "field" | "combobox" | "textarea" | "searchfield" | "editor"
    )
}

/// Whoever wants something pointed out wants nothing changed.
pub const NOT_FOR_A_MARK: &[&str] = &["type", "write", "slide", "drag", "select", "media", "watch"];
/// Neither does a press begin with it, because it would only take away what they are looking at.
pub const NOT_FIRST_FOR_A_MARK: &[&str] = &[
    "type",
    "write",
    "slide",
    "drag",
    "select",
    "media",
    "watch",
    "click",
    "double_click",
    "right_click",
    "key",
    "menu",
];

/// Says which text is wanted, and what was said about it.
const LONGEST_BRIEF: usize = 120;

/// The operation that a part of the schema stands for.
fn op_in(step: &Value) -> Option<&str> {
    step["properties"]["op"]["const"].as_str()
}

/// The schema for the next turn. `is_useless` is asked with an operation and a reference, such as `click r5`, and only
/// for a turn that begins with a thought.
pub fn shape(thought: Thought, choices: &Choices<'_>, is_useless: impl Fn(&str) -> bool) -> Value {
    let mut schema = Turn::schema();
    let steps = &mut schema["properties"]["steps"]["items"]["anyOf"];
    if let Some(steps) = steps.as_array_mut() {
        steps.retain(|s| op_in(s).is_none_or(|op| !choices.barred.contains(&op)));
        steps.iter_mut().for_each(name_target);
        for step in steps.iter_mut().filter(|s| op_in(s) == Some("write")) {
            // With more room, a model begins to write the text itself.
            step["properties"]["what"]["maxLength"] = json!(LONGEST_BRIEF);
        }
    }
    if let Some(screen) = choices.screen.filter(|_| thought == Thought::Think) {
        let steps = &mut schema["properties"]["steps"]["items"]["anyOf"];
        if let Some(steps) = steps.as_array_mut() {
            steps.retain(|s| {
                op_in(s).is_none_or(|op| !choices.worn_out.iter().any(|worn| worn == op))
            });
            narrow(steps, screen, choices.found, is_useless);
        }
    }
    let before = schema["properties"].as_object().cloned();
    let mut properties = Map::new();
    for (key, value) in before.unwrap_or_default() {
        if key == "steps" {
            let fields = thought.fields().into_iter();
            properties.extend(fields.map(|(name, form)| (name.to_string(), form)));
        }
        properties.insert(key, value);
    }
    schema["required"] = properties.keys().cloned().collect();
    schema["properties"] = Value::Object(properties);
    schema
}

/// Every step with a reference also says what it is meant for, and says it first.
fn name_target(step: &mut Value) {
    if step["properties"].get("r").is_none() {
        return;
    }
    let before = step["properties"].as_object().cloned();
    let mut properties = Map::new();
    for (key, value) in before.unwrap_or_default() {
        if key == "r" {
            properties.insert(ON.into(), json!({"type": "string", "maxLength": 50}));
        }
        properties.insert(key, value);
    }
    step["required"] = properties.keys().cloned().collect();
    step["properties"] = Value::Object(properties);
}

/// What can be done with something that can be pointed at.
struct Place {
    r: Ref,
    takes_text: bool,
    slides: bool,
    has_words: bool,
}

fn narrow(
    steps: &mut [Value],
    screen: &Snapshot,
    found: &[(Ref, bool)],
    is_useless: impl Fn(&str) -> bool,
) {
    let shown = prune(screen.elements.iter());
    let shown = shown.iter().map(|s| s.element);
    let mut all: Vec<Place> = shown
        .map(|e| Place {
            r: e.r,
            takes_text: takes_text(e),
            slides: e.role == "slider",
            has_words: takes_text(e) || matches!(e.role.as_str(), "text" | "heading"),
        })
        .collect();
    let is_new = |f: &&(Ref, bool)| !screen.elements.iter().any(|e| e.r == f.0);
    // What a picture shows may be anything.
    all.extend(found.iter().filter(is_new).map(|(r, takes_text)| Place {
        r: *r,
        takes_text: *takes_text,
        slides: !takes_text,
        has_words: true,
    }));
    if all.is_empty() || all.len() > MOST_REFS {
        return;
    }
    for step in steps {
        let op = step["properties"]["op"]["const"].as_str();
        let op = op.unwrap_or_default().to_string();
        // Things can be carried here from a window behind this one, which is not in the list.
        if op == "drag" {
            continue;
        }
        let Some(form) = step["properties"].get_mut("r") else {
            continue;
        };
        let fits = |p: &&Place| match op.as_str() {
            "type" | "write" => p.takes_text && !is_useless(&format!("type {}", p.r)),
            "slide" => p.slides,
            "select" => p.has_words,
            "click" | "double_click" | "right_click" => !is_useless(&format!("{op} {}", p.r)),
            _ => true,
        };
        let known = all.iter().filter(fits).map(|p| p.r);
        let refs: Vec<String> = known.chain([AHEAD]).map(|r| r.to_string()).collect();
        *form = json!({ "enum": refs });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{el, snapshot, valued};

    fn screen() -> Snapshot {
        let elements = vec![el(1, "button", "Go"), valued(2, "field", "Name", "")];
        snapshot("App", "Form", elements)
    }

    fn refs(schema: &Value, op: &str) -> Option<Vec<String>> {
        let steps = schema["properties"]["steps"]["items"]["anyOf"]
            .as_array()
            .unwrap();
        let step = steps
            .iter()
            .find(|s| s["properties"]["op"]["const"] == op)?;
        serde_json::from_value(step["properties"]["r"]["enum"].clone()).ok()
    }

    fn ops(schema: &Value) -> Vec<String> {
        let steps = schema["properties"]["steps"]["items"]["anyOf"].as_array();
        let op = |s: &Value| s["properties"]["op"]["const"].as_str().map(str::to_string);
        steps.into_iter().flatten().filter_map(op).collect()
    }

    #[test]
    fn only_what_is_there_and_not_known_to_be_useless_can_be_pointed_at() {
        let screen = screen();
        let choices = Choices {
            screen: Some(&screen),
            found: &[(Ref(9), true)],
            worn_out: &["key".into()],
            barred: &[],
        };
        let schema = shape(Thought::Think, &choices, |a| a == "click r1");
        assert_eq!(refs(&schema, "click").unwrap(), ["r2", "r9", "r0"]);
        assert_eq!(
            refs(&schema, "double_click").unwrap(),
            ["r1", "r2", "r9", "r0"]
        );
        assert_eq!(refs(&schema, "type").unwrap(), ["r2", "r9", "r0"]);
        assert_eq!(refs(&schema, "write").unwrap(), ["r2", "r9", "r0"]);
        // A field that has turned a text away is not offered for the next one.
        let schema = shape(Thought::Think, &choices, |a| a == "type r2");
        assert_eq!(refs(&schema, "type").unwrap(), ["r9", "r0"]);
        assert_eq!(refs(&schema, "write").unwrap(), ["r9", "r0"]);
        let schema = shape(Thought::Think, &choices, |a| a == "click r1");
        assert!(!ops(&schema).contains(&"key".into()) && ops(&schema).contains(&"menu".into()));
        for thought in [Thought::None, Thought::Plan, Thought::Left] {
            let schema = shape(thought, &choices, |_| true);
            assert_eq!(refs(&schema, "click"), None, "nothing is limited");
            assert!(schema.to_string().contains("double_click"));
        }
    }

    #[test]
    fn what_is_not_there_yet_can_always_be_pointed_at() {
        let bare = snapshot("App", "", vec![el(1, "button", "Go")]);
        let choices = Choices {
            screen: Some(&bare),
            found: &[],
            worn_out: &[],
            barred: &[],
        };
        let schema = shape(Thought::Think, &choices, |_| false);
        assert_eq!(refs(&schema, "type").unwrap(), ["r0"]);
        assert_eq!(refs(&schema, "click").unwrap(), ["r1", "r0"]);
    }

    #[test]
    fn in_a_lesson_only_what_a_person_can_do_is_on_offer() {
        let choices = Choices {
            barred: NOT_IN_A_LESSON,
            ..Choices::default()
        };
        for thought in [Thought::None, Thought::Plan, Thought::Think] {
            let left = ops(&shape(thought, &choices, |_| false));
            assert!(left.contains(&"click".into()) && left.contains(&"type".into()));
            assert!(!left.iter().any(|op| NOT_IN_A_LESSON.contains(&op.as_str())));
        }
    }

    #[test]
    fn a_window_that_cannot_be_read_leaves_everything_open() {
        let schema = shape(Thought::Think, &Choices::default(), |_| true);
        assert!(schema.to_string().contains("^r[0-9]{1,6}$"));
    }

    #[test]
    fn a_target_is_named_before_its_reference() {
        let schema = shape(Thought::None, &Choices::default(), |_| false);
        let steps = schema["properties"]["steps"]["items"]["anyOf"]
            .as_array()
            .unwrap();
        for step in steps {
            let keys: Vec<&String> = step["properties"].as_object().unwrap().keys().collect();
            assert_eq!(step["required"], json!(keys));
            let at = |k: &str| keys.iter().position(|x| *x == k);
            assert_eq!(at("r").map(|i| i - 1), at(ON), "{step}");
            assert_eq!(keys[0], "op");
        }
    }

    #[test]
    fn the_prompt_tells_of_every_operation_that_is_offered() {
        let all = ops(&shape(Thought::None, &Choices::default(), |_| false));
        assert_eq!(all.len(), 23);
        let prompt = include_str!("prompt/system.txt");
        let words: Vec<&str> = prompt
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .collect();
        // Scrolling explains itself.
        for op in all.iter().filter(|op| *op != "scroll") {
            assert!(words.contains(&op.as_str()), "{op}");
        }
    }

    #[test]
    fn a_slider_is_set_and_words_are_marked_only_where_there_are_some() {
        let elements = vec![
            el(1, "button", "Go"),
            valued(2, "slider", "Tracking speed", "3"),
            el(3, "text", "Dear Sam"),
            valued(4, "field", "Name", ""),
        ];
        let screen = snapshot("App", "Form", elements);
        let choices = Choices {
            screen: Some(&screen),
            ..Choices::default()
        };
        let schema = shape(Thought::Think, &choices, |_| false);
        assert_eq!(refs(&schema, "slide").unwrap(), ["r2", "r0"]);
        assert_eq!(refs(&schema, "select").unwrap(), ["r3", "r4", "r0"]);
        assert_eq!(refs(&schema, "drag"), None, "from any window");
    }

    #[test]
    fn a_thought_comes_before_the_steps() {
        for (thought, names) in [
            (Thought::None, vec![]),
            (Thought::Plan, vec!["plan", LEFT]),
            (Thought::Left, vec![LEFT]),
            (Thought::Think, vec!["think"]),
        ] {
            let schema = shape(thought, &Choices::default(), |_| false);
            let keys: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();
            let expected = [vec!["say"], names, vec!["steps"]].concat();
            assert_eq!(keys, expected);
            assert_eq!(schema["required"], json!(expected));
        }
    }
}
