//! The shapes the web pages see, named exactly as in `ui/src/shared/bridge.ts`.
//! Events and commands come from [`contract::ui`]; the rest of the bridge is here.

use contract::keep::{Last, Phrase};
pub use contract::{keep::Memory, ui::Permission as PermissionKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionState {
    Unknown,
    Denied,
    SomeApps,
    Granted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permissions {
    pub microphone: PermissionState,
    pub screen: PermissionState,
    pub control: PermissionState,
    /// What this macOS version calls the control permission.
    pub control_name: String,
    /// True on macOS 27.3 and later, where single apps can be chosen instead of the whole Mac.
    pub per_app_control: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hardware {
    pub chip: String,
    pub memory_gb: u32,
    pub free_disk_gb: u32,
    pub macos: String,
    pub supported: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelState {
    Available,
    Queued,
    Downloading,
    Paused,
    Checking,
    Ready,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    /// Thinks. One of them is in use.
    Agent,
    /// Helps with listening. Used once it is here.
    Voice,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub kind: ModelKind,
    pub name: String,
    pub source: String,
    pub license: String,
    pub download_bytes: u64,
    /// How much more room the rest of it needs on this disk, next to what macOS keeps for itself.
    pub missing_bytes: u64,
    pub memory_gb: f32,
    pub recommended: bool,
    pub fits: bool,
    pub note: String,
    pub state: ModelState,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub id: String,
    pub state: ModelState,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub bytes_per_second: u64,
    /// Why nothing arrives, while that is so.
    pub trouble: Option<Trouble>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    /// The disk is. It goes on as soon as there is room.
    Full,
    /// Goes on when the internet is back.
    Offline,
    /// Something arrived damaged and is fetched again.
    Broken,
    /// Did not work, for a reason that nobody can do anything about. Tried again later.
    Refused,
    /// This copy of the app is, and has to be installed again.
    Damaged,
    /// Only a phone or a plan that counts leads to the internet. Goes on with a better connection, or with a yes.
    Costly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineState {
    NoModel,
    /// The usual state at rest. A model is chosen, and starts as soon as somebody turns to Tip.
    Stopped,
    Starting,
    Ready,
    Failed,
    /// Its old process hangs inside macOS and holds the memory. Only a restart of the Mac helps.
    Stuck,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineStatus {
    pub state: EngineState,
    pub name: String,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppRule {
    Ask,
    #[default]
    Allow,
    Never,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppEntry {
    pub bundle_id: String,
    pub name: String,
    pub icon_png_base64: Option<String>,
    pub rule: AppRule,
    pub allowed_by_macos: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Done,
    Unverified,
    Stopped,
    Stuck,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryStep {
    pub label: String,
    pub ok: bool,
    pub approved: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryItem {
    pub id: String,
    /// Unix seconds.
    pub at: u64,
    pub request: String,
    pub summary: String,
    pub outcome: Outcome,
    pub steps: Vec<HistoryStep>,
    pub seconds: f32,
}

/// When a routine runs by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    /// Monday is 0.
    pub days: Vec<u8>,
    /// Such as `16:00`.
    pub at: String,
    /// One for each gap.
    pub values: Vec<String>,
}

/// A routine as the page shows it. [`contract::keep::Routine`] holds how it is done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routine {
    pub id: String,
    pub name: String,
    pub say: Phrase,
    /// What stood in each gap last time.
    pub gaps: Vec<String>,
    /// For the person to read.
    pub steps: Vec<String>,
    pub schedule: Option<Schedule>,
    /// Unix seconds of the next run by itself.
    pub next: Option<u64>,
    pub last: Option<Last>,
    /// The step at which Tip had to find another way last time. The first one is 1.
    pub stumbled: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechState {
    Ready,
    /// macOS does not have it yet.
    Missing,
    /// On its way from Apple.
    Adding,
}

/// A language that Tip can hear.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechLanguage {
    pub code: String,
    pub name: String,
    pub state: SpeechState,
}

/// Size of the physical notch in points.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notch {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    #[default]
    Activity,
    Routines,
    Memory,
    Apps,
    Settings,
    /// Settings, with the box about Tippamitt open.
    About,
    /// The same with the technical details, for whoever helps somebody.
    Support,
}

impl Page {
    pub fn name(self) -> &'static str {
        match self {
            Page::Activity => "activity",
            Page::Routines => "routines",
            Page::Memory => "memory",
            Page::Apps => "apps",
            Page::Settings => "settings",
            Page::About => "about",
            Page::Support => "support",
        }
    }
}

/// Live voice. All values are 0 to 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Signal {
    pub level: f32,
    pub speaking: bool,
    pub bands: Vec<f32>,
}

impl Signal {
    /// Little-endian 32-bit floats: level, speaking (0 or 1), then the bands.
    /// The page reads it as `new Float32Array(buffer)`, without parsing text 60 times a second.
    pub fn to_bytes(&self) -> Vec<u8> {
        let head = [self.level, f32::from(u8::from(self.speaking))];
        head.iter()
            .chain(&self.bands)
            .flat_map(|v| v.to_le_bytes())
            .collect()
    }
}

/// Something went wrong. The text is shown to the person, so it says what happened and what to do next.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Fault(pub String);

impl Fault {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl Serialize for Fault {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::TextSize;
    use contract::ui::{Approval, AskMe, NameOff, Phase, Risk, UiCommand, UiEvent, Wait};
    use contract::{
        Point, Rect,
        keep::{End, Note},
        words::Tongue,
    };
    use serde_json::{Value, json};
    use std::collections::BTreeSet;

    const BRIDGE: &str = include_str!("../../../ui/src/shared/bridge.ts");

    /// Field names of `export interface <name> { ... }`, on one line or many.
    fn fields(name: &str) -> BTreeSet<String> {
        let start = BRIDGE
            .find(&format!("export interface {name} {{"))
            .unwrap_or_else(|| panic!("{name} is missing from bridge.ts"));
        let body = &BRIDGE[start..];
        let mut depth = 0;
        let mut top = String::new();
        for c in body[body.find('{').unwrap()..].chars() {
            match c {
                '{' | '(' | '[' => depth += 1,
                '}' | ')' | ']' => depth -= 1,
                _ if depth == 1 => top.push(c),
                _ => {}
            }
            if depth == 0 {
                break;
            }
        }
        let mut code = top.as_str();
        let mut clean = String::new();
        while let Some(at) = code.find("/**") {
            clean.push_str(&code[..at]);
            code = &code[at + code[at..].find("*/").unwrap() + 2..];
        }
        clean.push_str(code);
        clean
            .split([';', '\n'])
            .filter_map(|l| l.split_once(':'))
            .map(|(k, _)| k.trim().trim_end_matches('?').to_owned())
            .collect()
    }

    fn keys(value: &impl Serialize) -> BTreeSet<String> {
        serde_json::to_value(value)
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    }

    #[test]
    fn every_shape_has_the_fields_the_web_side_reads() {
        let model = Model {
            id: "".into(),
            kind: ModelKind::Agent,
            name: "".into(),
            source: "".into(),
            license: "".into(),
            download_bytes: 0,
            missing_bytes: 0,
            memory_gb: 0.0,
            recommended: false,
            fits: true,
            note: "".into(),
            state: ModelState::Ready,
            active: false,
        };
        assert_eq!(keys(&model), fields("Model"));
        let permissions = Permissions {
            microphone: PermissionState::Unknown,
            screen: PermissionState::Denied,
            control: PermissionState::SomeApps,
            control_name: "".into(),
            per_app_control: true,
        };
        assert_eq!(keys(&permissions), fields("Permissions"));
        assert_eq!(
            keys(&Hardware {
                chip: "".into(),
                memory_gb: 0,
                free_disk_gb: 0,
                macos: "".into(),
                supported: true,
            }),
            fields("Hardware")
        );
        assert_eq!(
            keys(&DownloadProgress {
                id: "".into(),
                state: ModelState::Queued,
                done_bytes: 0,
                total_bytes: 0,
                bytes_per_second: 0,
                trouble: None
            }),
            fields("DownloadProgress")
        );
        assert_eq!(
            keys(&EngineStatus {
                state: EngineState::Ready,
                name: "".into(),
                detail: "".into()
            }),
            fields("EngineStatus")
        );
        assert_eq!(
            keys(&AppEntry {
                bundle_id: "".into(),
                name: "".into(),
                icon_png_base64: None,
                rule: AppRule::Ask,
                allowed_by_macos: false
            }),
            fields("AppEntry")
        );
        assert_eq!(
            keys(&HistoryItem {
                id: "".into(),
                at: 0,
                request: "".into(),
                summary: "".into(),
                outcome: Outcome::Done,
                steps: vec![],
                seconds: 0.0
            }),
            fields("HistoryItem")
        );
        let note = Note {
            id: "".into(),
            text: "".into(),
            at: 0,
        };
        assert_eq!(keys(&note), fields("Note"));
        assert_eq!(keys(&Memory::default()), fields("Memory"));
        let schedule = Schedule {
            days: vec![],
            at: "".into(),
            values: vec![],
        };
        assert_eq!(keys(&schedule), fields("Schedule"));
        let last = Last {
            at: 0,
            end: End::NotChecked,
        };
        assert_eq!(json!(last), json!({ "at": 0, "end": "not_checked" }));
        let routine = Routine {
            id: "".into(),
            name: "".into(),
            say: vec![],
            gaps: vec![],
            steps: vec![],
            schedule: Some(schedule),
            next: None,
            last: Some(last),
            stumbled: None,
        };
        assert_eq!(keys(&routine), fields("Routine"));
        let language = SpeechLanguage {
            code: "".into(),
            name: "".into(),
            state: SpeechState::Missing,
        };
        assert_eq!(keys(&language), fields("SpeechLanguage"));
        assert_eq!(
            keys(&Wait {
                id: "".into(),
                words: "".into()
            }),
            fields("Wait")
        );
        assert_eq!(
            keys(&Notch {
                width: 0.0,
                height: 0.0
            }),
            fields("Notch")
        );
        assert_eq!(
            keys(&crate::settings::Settings::default()),
            fields("Settings")
        );
        let approval = Approval {
            id: "".into(),
            risk: Risk::External,
            app: "".into(),
            verb: "".into(),
            target: "".into(),
            details: vec![],
            reason: "".into(),
            from_screen: None,
        };
        assert_eq!(keys(&approval), fields("Approval"));
    }

    /// `{ type: "x"; a: T; b: T }` in the union called `name`, as type name and fields.
    fn variants(name: &str) -> Vec<(String, BTreeSet<String>)> {
        let start = BRIDGE.find(&format!("export type {name} =")).unwrap();
        let body = &BRIDGE[start..];
        let body: String = body[..body.find("};").unwrap()]
            .lines()
            .filter(|l| !l.trim_start().starts_with("/**"))
            .collect();
        body.split("| {")
            .skip(1)
            .map(|v| {
                let names = v
                    .split(';')
                    .filter_map(|f| f.split_once(':'))
                    .map(|(k, _)| k.trim().to_owned())
                    .collect();
                (v.split('"').nth(1).unwrap().to_owned(), names)
            })
            .collect()
    }

    fn described(values: Vec<Value>) -> Vec<(String, BTreeSet<String>)> {
        values
            .into_iter()
            .map(|v| (v["type"].as_str().unwrap().to_owned(), keys(&v)))
            .collect()
    }

    #[test]
    fn events_and_commands_match_the_web_side_one_for_one() {
        let approval = Approval {
            id: "".into(),
            risk: Risk::HandOff,
            app: "".into(),
            verb: "".into(),
            target: "".into(),
            details: vec![],
            reason: "".into(),
            from_screen: None,
        };
        let s = String::new;
        let events = [
            UiEvent::Phase {
                phase: Phase::Resting,
                epoch: 1,
            },
            UiEvent::Transcript {
                committed: s(),
                tentative: s(),
                done: false,
            },
            UiEvent::Say { text: s() },
            UiEvent::Aim {
                label: s(),
                at: Point { x: 1.0, y: 2.0 },
                frame: Some(Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                }),
                to: Some(Point { x: 3.0, y: 4.0 }),
            },
            UiEvent::Landed { ok: true },
            UiEvent::Step {
                index: 0,
                label: s(),
                ok: None,
            },
            UiEvent::ApprovalNeeded { approval },
            UiEvent::ApprovalClosed { id: s() },
            UiEvent::HeadsUp {
                id: s(),
                verb: s(),
                target: s(),
                app: s(),
                seconds: 2.0,
            },
            UiEvent::HeadsUpOver {
                id: s(),
                went_ahead: true,
            },
            UiEvent::Question { id: s(), text: s() },
            UiEvent::Hello,
            UiEvent::Finished {
                summary: s(),
                verified: true,
                seconds: 1.0,
                steps: 2,
            },
            UiEvent::Problem {
                title: s(),
                fix: s(),
                permission: Some(PermissionKind::Screen),
            },
            UiEvent::HandOff {
                id: s(),
                reason: s(),
            },
            UiEvent::AppNotAllowed {
                bundle_id: s(),
                name: s(),
            },
            UiEvent::Microphone { open: true },
            UiEvent::Practice {
                listening: true,
                committed: s(),
                tentative: s(),
                done: false,
            },
            UiEvent::Waits { items: vec![] },
            UiEvent::Happened { request: s() },
            UiEvent::Drawing { on: true },
            UiEvent::Lesson { on: true },
            UiEvent::YourTurn {
                id: s(),
                number: 1,
                text: s(),
            },
            UiEvent::Learning {
                steps: 1,
                last: s(),
            },
            UiEvent::Offer { id: s(), text: s() },
            UiEvent::Playing { on: true },
            UiEvent::NameWatch {
                on: false,
                off: Some(NameOff::Locked),
            },
        ];
        assert_eq!(
            described(
                events
                    .iter()
                    .map(|e| serde_json::to_value(e).unwrap())
                    .collect()
            ),
            variants("UiEvent")
        );
        let commands = [
            UiCommand::StartListening,
            UiCommand::StopListening,
            UiCommand::Microphone { on: true },
            UiCommand::Field {
                has_keyboard: true,
                has_words: true,
            },
            UiCommand::Submit { text: s() },
            UiCommand::DoItForMe,
            UiCommand::Approve { id: s() },
            UiCommand::Decline { id: s() },
            UiCommand::Answer { id: s(), text: s() },
            UiCommand::Resume,
            UiCommand::Stop,
            UiCommand::Dismiss,
            UiCommand::Practice { on: true },
            UiCommand::StopWaiting { id: s() },
            UiCommand::Remember { id: s() },
            UiCommand::Run {
                routine: s(),
                values: vec![],
            },
        ];
        assert_eq!(
            described(
                commands
                    .iter()
                    .map(|c| serde_json::to_value(c).unwrap())
                    .collect()
            ),
            variants("UiCommand")
        );
    }

    const PAGES: [Page; 7] = [
        Page::Activity,
        Page::Routines,
        Page::Memory,
        Page::Apps,
        Page::Settings,
        Page::About,
        Page::Support,
    ];

    #[test]
    fn words_in_unions_match() {
        for (line, words) in [
            ("Tongue", json!(Tongue::ALL)),
            (
                "NameOff",
                json!([
                    NameOff::InUse,
                    NameOff::Locked,
                    NameOff::Power,
                    NameOff::Bluetooth,
                    NameOff::NoAccess
                ]),
            ),
            (
                "PermissionState",
                json!([
                    PermissionState::Unknown,
                    PermissionState::Denied,
                    PermissionState::SomeApps,
                    PermissionState::Granted
                ]),
            ),
            (
                "PermissionKind",
                json!([
                    PermissionKind::Microphone,
                    PermissionKind::Screen,
                    PermissionKind::Control
                ]),
            ),
            (
                "EngineState",
                json!([
                    EngineState::NoModel,
                    EngineState::Stopped,
                    EngineState::Starting,
                    EngineState::Ready,
                    EngineState::Failed,
                    EngineState::Stuck
                ]),
            ),
            (
                "AppRule",
                json!([AppRule::Ask, AppRule::Allow, AppRule::Never]),
            ),
            (
                "AskMe",
                json!([AskMe::Never, AskMe::Surprises, AskMe::Always]),
            ),
            (
                "TextSize",
                json!([TextSize::Normal, TextSize::Large, TextSize::Larger]),
            ),
            ("Page", json!(PAGES)),
            (
                "Phase",
                json!([
                    Phase::Resting,
                    Phase::Listening,
                    Phase::Thinking,
                    Phase::Driving,
                    Phase::Asking,
                    Phase::Yielded,
                    Phase::Done,
                    Phase::Stuck
                ]),
            ),
            (
                "Risk",
                json!([
                    Risk::Observe,
                    Risk::Reversible,
                    Risk::Recoverable,
                    Risk::External,
                    Risk::HandOff,
                    Risk::Refuse
                ]),
            ),
        ] {
            let start = BRIDGE.find(&format!("export type {line} =")).unwrap();
            let text = BRIDGE[start..].split(';').next().unwrap();
            let theirs: Vec<&str> = text.split('"').skip(1).step_by(2).collect();
            assert_eq!(json!(theirs), words, "{line}");
        }
        for page in PAGES {
            assert_eq!(json!(page), json!(page.name()));
        }
        assert!(BRIDGE.contains("kind: \"agent\" | \"voice\";"));
        assert_eq!(
            json!([ModelKind::Agent, ModelKind::Voice]),
            json!(["agent", "voice"])
        );
        let troubles = [
            Trouble::Full,
            Trouble::Offline,
            Trouble::Broken,
            Trouble::Refused,
            Trouble::Damaged,
            Trouble::Costly,
        ];
        let troubles = troubles.map(|t| json!(t).to_string()).join(" | ");
        assert!(BRIDGE.contains(&format!("trouble: {troubles} | null")));
        assert!(BRIDGE.contains("state: \"ready\" | \"missing\" | \"adding\""));
        assert_eq!(
            json!([
                SpeechState::Ready,
                SpeechState::Missing,
                SpeechState::Adding
            ]),
            json!(["ready", "missing", "adding"])
        );
        let ends = [
            End::Checked,
            End::NotChecked,
            End::Stopped,
            End::Stuck,
            End::Missed,
        ];
        let ends = ends.map(|e| json!(e).to_string()).join(" | ");
        assert!(BRIDGE.contains(&format!("end: {ends} }}")));
    }

    #[test]
    fn a_signal_is_level_speaking_then_bands() {
        let bytes = Signal {
            level: 0.5,
            speaking: true,
            bands: vec![0.25, 1.0],
        }
        .to_bytes();
        let floats: Vec<f32> = bytes
            .chunks(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        assert_eq!(floats, [0.5, 1.0, 0.25, 1.0]);
        assert!(
            Signal {
                bands: vec![0.0; 32],
                ..Signal::default()
            }
            .to_bytes()
            .len()
                < 1024,
            "stays on Tauri's fast path"
        );
    }
}
