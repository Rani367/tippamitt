//! For whoever works on Tip: what the model would be shown now, and requests from a command line, so that a real Mac can
//! be tried without a microphone. Only there with the feature `dev`, which releases do not have.
//!
//! The screen text comes out of an ordinary session, with a planner that keeps the question and an executor that does
//! nothing. So it is the real text and not a copy of the code that makes it.

use crate::{Config, World, spawn};
use contract::{
    BoxFuture, ControlError, Effect, Epoch, Guard, ModelError, NoDraw, Perceive, Planner, Reply,
    Request, Speaker, Timing,
    keep::{Drawer, Shelf},
    ui::{Phase, UiCommand, UiEvent},
};
use policy::{Execute, Permit};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering::SeqCst},
    },
    time::Duration,
};
use tokio::time::timeout;

pub const HELP: &str = "\
  --dev-screen          print what the model would be shown of the window in front, and quit
  --dev-picture FILE    the same, and save the picture that goes with it as a PNG
  --dev-say WORDS       carry out a request as if it had been typed, and print what happens
  --dev-wait SECONDS    time to bring the right window to the front first (default 3)
";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Screen { picture: Option<PathBuf> },
    Say(String),
}

/// What the command line asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub what: What,
    pub wait: Duration,
}

impl Order {
    /// `Ok(None)` if nothing here is about development.
    pub fn read(args: impl IntoIterator<Item = String>) -> Result<Option<Self>, String> {
        let mut args = args.into_iter();
        let (mut what, mut wait) = (None, Duration::from_secs(3));
        while let Some(arg) = args.next() {
            let mut value = || {
                let value = args.next().filter(|v| !v.starts_with("--dev-"));
                value.ok_or(format!("{arg} needs a value\n{HELP}"))
            };
            match arg.as_str() {
                "--dev-screen" => what = what.or(Some(What::Screen { picture: None })),
                "--dev-picture" => {
                    let picture = Some(value()?.into());
                    what = Some(What::Screen { picture });
                }
                "--dev-say" => what = Some(What::Say(value()?)),
                "--dev-wait" => {
                    let seconds = value()?;
                    let seconds = seconds.parse().map_err(|_| format!("{seconds}: {HELP}"))?;
                    wait = Duration::from_secs(seconds);
                }
                other if other.starts_with("--dev-") => {
                    return Err(format!("{other} is not known\n{HELP}"));
                }
                _ => {}
            }
        }
        Ok(what.map(|what| Order { what, wait }))
    }
}

/// The question that the model would get.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    /// Everything after the instructions, word for word.
    pub text: String,
    /// The picture that goes with it, if the page draws itself.
    pub png: Option<Vec<u8>>,
}

/// What the model would be shown if the person said this now. Presses and types nothing, and needs no model.
pub async fn look(
    perceive: Arc<dyn Perceive>,
    shelf: &dyn Shelf,
    config: Config,
    words: &str,
) -> Result<Shown, String> {
    const LONGEST: Duration = Duration::from_secs(20);
    let peek = Arc::new(Peek::default());
    // A copy, so that nothing is changed. The model is told of all of it.
    let drawer = Drawer::default();
    drawer.set_memory((*shelf.memory()).clone())?;
    drawer.set_routines((*shelf.routines()).clone())?;
    let world = World {
        perceive,
        execute: Arc::new(Still),
        guard: Arc::new(Counter::default()),
        planner: peek.clone(),
        draw: Arc::new(NoDraw),
        shelf: Arc::new(drawer),
    };
    let (handle, mut events) = spawn(world, config);
    handle.command(UiCommand::Submit { text: words.into() });
    let mut trouble = String::from("the model would not be asked about this");
    let ends = async {
        while let Some(event) = events.recv().await {
            match event {
                UiEvent::Finished { .. } => break,
                UiEvent::Problem { title, fix, .. } => trouble = format!("{title}: {fix}"),
                UiEvent::AppNotAllowed { name, .. } => {
                    trouble = format!("macOS does not let Tip read {name}");
                }
                _ => {}
            }
        }
    };
    if timeout(LONGEST, ends).await.is_err() {
        return Err("the window could not be read in time".into());
    }
    let shown = peek.0.lock().unwrap_or_else(PoisonError::into_inner);
    shown.clone().ok_or(trouble)
}

/// One line for each thing that the person would notice. `None` for what is only for the eye.
pub fn line(event: &UiEvent) -> Option<String> {
    Some(match event {
        UiEvent::Step {
            label,
            ok: Some(ok),
            ..
        } => format!("{} {label}", if *ok { "did" } else { "failed" }),
        UiEvent::Say { text } => format!("says {text}"),
        UiEvent::HeadsUp { verb, target, .. } => format!("heads-up: {verb} {target}"),
        UiEvent::ApprovalNeeded { approval } => {
            format!(
                "asks: {} {}? {}",
                approval.verb, approval.target, approval.reason
            )
        }
        UiEvent::Question { text, .. } => format!("asks: {text}"),
        UiEvent::HandOff { reason, .. } => format!("hands over: {reason}"),
        UiEvent::Problem { title, fix, .. } => format!("problem: {title}: {fix}"),
        UiEvent::AppNotAllowed { name, .. } => format!("problem: {name} is not allowed yet"),
        UiEvent::Finished {
            summary,
            verified,
            seconds,
            steps,
        } => {
            let word = if *verified { "checked" } else { "not checked" };
            format!("finished, {word}, {steps} steps, {seconds:.1} s: {summary}")
        }
        UiEvent::Phase {
            phase: Phase::Stuck,
            ..
        } => "is stuck".into(),
        _ => return None,
    })
}

/// Keeps the first question and gives up.
#[derive(Default)]
struct Peek(Mutex<Option<Shown>>);

impl Planner for Peek {
    fn run<'a>(
        &'a self,
        request: Request,
        on_text: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>> {
        const GIVE_UP: &str =
            r#"{"say":"","steps":[{"op":"done","status":"blocked","evidence":"only looking"}]}"#;
        Box::pin(async move {
            if !request.prefill_only {
                let told = || {
                    let all = request.messages.iter();
                    all.filter(|m| m.speaker != Speaker::System)
                };
                let shown = Shown {
                    text: told().map(|m| m.text.as_str()).collect(),
                    png: told().rev().find_map(|m| m.image_png.clone()),
                };
                let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
                kept.get_or_insert(shown);
            }
            on_text(GIVE_UP);
            Ok(Reply {
                text: GIVE_UP.into(),
                timing: Timing::default(),
            })
        })
    }
}

/// Touches nothing.
struct Still;

impl Execute for Still {
    fn execute(&self, _: Permit) -> Result<Effect, ControlError> {
        Err(ControlError::Failed {
            message: "this only looks".into(),
        })
    }
    fn release_all(&self) {}
}

/// An epoch counter of its own, so that looking does not end what Tip is doing.
#[derive(Default)]
struct Counter(AtomicU64);

impl Guard for Counter {
    fn begin(&self) -> Epoch {
        Epoch(self.0.fetch_add(1, SeqCst) + 1)
    }
    fn stop(&self) -> Epoch {
        self.begin()
    }
    fn check(&self, epoch: Epoch) -> Result<(), ControlError> {
        if epoch.0 == self.0.load(SeqCst) {
            Ok(())
        } else {
            Err(ControlError::Cancelled)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str]) -> Result<Option<Order>, String> {
        Order::read(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn the_command_line_says_what_to_do() {
        let secs = Duration::from_secs;
        assert_eq!(read(&["tippamitt"]), Ok(None));
        assert_eq!(
            read(&["tippamitt", "--dev-screen", "--dev-wait", "0"]),
            Ok(Some(Order {
                what: What::Screen { picture: None },
                wait: secs(0)
            }))
        );
        assert_eq!(
            read(&["--dev-say", "write a short story here"]),
            Ok(Some(Order {
                what: What::Say("write a short story here".into()),
                wait: secs(3)
            }))
        );
        let picture = Some("a.png".into());
        let order = read(&["--dev-picture", "a.png", "--dev-screen"]).unwrap();
        assert_eq!(order.unwrap().what, What::Screen { picture });
        for bad in [&["--dev-say"][..], &["--dev-wait", "x"], &["--dev-scren"]] {
            assert!(read(bad).is_err(), "{bad:?}");
        }
    }
}
