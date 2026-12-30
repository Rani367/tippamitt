//! Trying Tip out on a real Mac from a command line, see [`harness::dev`]. Only there with the feature `dev`, which
//! releases do not have.
//!
//! macOS asks who started a program before it lets it see the screen, so the app has to be started like an app:
//!
//! ```sh
//! open -n -W -a Tippamitt --stdout "$(tty)" --stderr "$(tty)" --args --dev-screen
//! ```
//!
//! Started from Terminal directly, it would have the permissions of Terminal. Another copy must not be running.

use super::Core;
use crate::{
    backend::Origin,
    types::{EngineState, Fault},
};
use contract::ui::{Phase, UiCommand, UiEvent};
use harness::dev::{Order, What, line, look};
use std::{
    path::Path,
    sync::{Arc, atomic::Ordering::SeqCst},
    time::Duration,
};
use tokio::time::{Instant, sleep};

/// Any request serves, because only what surrounds it is of interest.
const NOTHING_SPECIAL: &str = "what is in this window";
/// The first start of a model may take most of a minute.
const ENGINE: Duration = Duration::from_secs(180);
const POLL: Duration = Duration::from_millis(100);

/// What the command line asks for. A mistake in it is explained, and then the app quits.
pub(super) fn order() -> Result<Option<Order>, Fault> {
    Order::read(std::env::args().skip(1)).map_err(|why| {
        eprintln!("{why}");
        leave();
        Fault::new(why)
    })
}

/// Quits the way `kill` does, so that nothing we started stays behind.
fn leave() {
    // SAFETY: a signal to this very process, for which the shell waits.
    unsafe { libc::kill(libc::getpid(), libc::SIGTERM) };
}

/// Does what was asked for, beside everything that the app does anyway.
pub(super) fn carry_out(core: &Arc<Core>, order: Order, config: harness::Config) {
    let core = core.clone();
    core.runtime.clone().spawn(async move {
        let seconds = order.wait.as_secs();
        match order.what {
            What::Screen { picture } => {
                println!("Bring the window to the front. Looking in {seconds} s.");
                sleep(order.wait).await;
                match screen(&core, config, picture.as_deref()).await {
                    Ok(text) => println!("{text}"),
                    Err(why) => eprintln!("{why}"),
                }
                leave();
            }
            What::Say(text) => {
                if !engine_is_ready(&core).await {
                    eprintln!("The model did not start. {}", core.brain.status().detail);
                    return leave();
                }
                println!("Bring the window to the front. Starting in {seconds} s.");
                sleep(order.wait).await;
                core.tried.store(true, SeqCst);
                if let Err(why) = core.obey(UiCommand::Submit { text }, Origin::Page) {
                    eprintln!("{why}");
                    leave();
                }
            }
        }
    });
}

async fn screen(
    core: &Core,
    config: harness::Config,
    picture: Option<&Path>,
) -> Result<String, String> {
    let shown = look(core.perceive.clone(), &*core.shelf, config, NOTHING_SPECIAL).await?;
    let mut out = shown.text;
    if let Some(path) = picture {
        out.push_str(&match shown.png {
            None => "\nNo picture goes with it, because this window can be read as text.".into(),
            Some(png) => {
                std::fs::write(path, png).map_err(|e| format!("{}: {e}", path.display()))?;
                format!("\nThe picture is in {}", path.display())
            }
        });
    }
    Ok(out)
}

async fn engine_is_ready(core: &Core) -> bool {
    core.brain.wake();
    let began = Instant::now();
    while began.elapsed() < ENGINE {
        match core.brain.status().state {
            EngineState::Ready => return true,
            EngineState::Starting => sleep(POLL).await,
            _ => return false,
        }
    }
    false
}

/// Prints what the person would notice. Once the request is over, also everything that was done for it, and then the app
/// quits.
pub(super) fn tell(core: &Core, event: &UiEvent) {
    if !core.tried.load(SeqCst) {
        return;
    }
    if let Some(line) = line(event) {
        println!("{line}");
    }
    let has_stopped = matches!(
        event,
        UiEvent::Phase {
            phase: Phase::Resting,
            ..
        }
    );
    if has_stopped || matches!(event, UiEvent::Finished { .. }) {
        core.tried.store(false, SeqCst);
        println!("\n{}", core.harness.export_journal());
        leave();
    }
}
