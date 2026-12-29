//! Where things are now, asked in a few short questions and without reading the window again.

use super::follow::{Answer, Found, Full, Hands, Home, Look, Question, Reply, What};
use crate::{
    act::menu,
    ax::session::Session,
    control::Control,
    coords,
    hand::pointer,
    protected,
    refs::Owner,
    takeover,
    windows::{self, Listed},
};
use contract::{AppInfo, ControlError, Rect, Ref};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// The real Mac.
pub(super) struct Desk(pub Arc<Control>);

/// Reading an element together with its row.
const CHECK_TIME: Duration = Duration::from_millis(400);

impl Look for Desk {
    fn windows(&self) -> Vec<Listed> {
        windows::on_screen()
    }

    fn hands(&self) -> Hands {
        let since = takeover::since();
        Hands {
            pointer: pointer().unwrap_or_default(),
            left: takeover::let_go(false),
            is_pressed: takeover::is_pressed(),
            since_wheel: since.wheel,
            since_button: since.button,
            since_key: since.key,
            since_move: since.moved,
        }
    }

    fn is_watched(&self) -> bool {
        !protected::screen_is_locked()
    }

    fn displays(&self) -> Vec<Rect> {
        coords::displays()
    }

    fn ask(&self, question: Question, reply: Reply) {
        let Question { of, what, is_full } = question;
        let at_once = |found| {
            Some(Answer {
                of,
                found,
                took: Duration::ZERO,
            })
        };
        let app = match &what {
            What::Menu(app, _) => app.clone(),
            What::Element(r) => match self.0.owner(*r) {
                Ok(Owner::App(app, _)) => app,
                Ok(Owner::Spot(spot)) => {
                    let id = self.0.windows.lookup(spot.window).ok();
                    let found = id.and_then(|id| Some((id.process.pid, id.id?))).map_or(
                        Found::Gone,
                        |(pid, window)| {
                            let home = Home { pid, window };
                            Found::BySight(spot.frame.unwrap_or_else(|| around(spot.at)), home)
                        },
                    );
                    at_once(found).map(reply);
                    return;
                }
                Err(_) => {
                    at_once(Found::Gone).map(reply);
                    return;
                }
            },
        };
        // If its thread cannot take the question, the answer is lost, and it is asked again later.
        let asked = self.0.post(&app, move |s| {
            let started = Instant::now();
            let found = match what {
                What::Element(r) => s.whereabouts(r, is_full),
                What::Menu(_, path) => s.menu_spot(&path).map_or(Found::Hidden, Found::InMenu),
            };
            reply(Answer {
                of,
                found,
                took: started.elapsed(),
            });
        });
        if let Err(error) = asked {
            tracing::debug!(%error, "no place for a mark");
        }
    }
}

/// A place without a frame, as large as a small button.
fn around(at: contract::Point) -> Rect {
    const SIDE: f64 = 28.0;
    Rect {
        x: at.x - SIDE / 2.0,
        y: at.y - SIDE / 2.0,
        w: SIDE,
        h: SIDE,
    }
}

impl Session {
    /// Where a remembered element is now. The full answer also tells whether it is still the same thing, because lists
    /// use one element for different rows.
    fn whereabouts(&self, r: Ref, is_full: bool) -> Found {
        let Some(entry) = self.entries.get(&r) else {
            return Found::Gone;
        };
        if !is_full {
            return entry
                .element
                .frame()
                .map_or(Found::Unknown, |frame| Found::At { frame, full: None });
        }
        let live = match self.resolve(r, Instant::now() + CHECK_TIME) {
            Ok(live) => live,
            Err(ControlError::StaleRef { .. }) => return Found::Gone,
            Err(_) => return Found::Unknown,
        };
        let id = self.window_id(live.window).ok().flatten();
        let Some((frame, window)) = live.item.frame.zip(id) else {
            return Found::Hidden;
        };
        let view = crate::act::scroll_area(&live.element).and_then(|a| a.frame());
        Found::At {
            frame,
            full: Some(Full {
                home: Home {
                    pid: self.app.pid,
                    window,
                },
                view,
                is_covered: !self.is_at(&live.element, frame.center()),
            }),
        }
    }

    /// The deepest part of a menu path that can be seen now.
    fn menu_spot(&self, path: &[String]) -> Option<Rect> {
        // The menu bar shows the menus of one app only.
        if self.root.flag("AXFrontmost") != Some(true) {
            return None;
        }
        let mut at = self.root.element("AXMenuBar").ok()?;
        let open = open_menus(&self.app);
        let mut spot = None;
        for (depth, label) in path.iter().enumerate() {
            // Asking a closed menu for its items would make the app build it.
            if depth > 0 && open.is_empty() {
                break;
            }
            let Ok(item) = menu::pick_child(&self.app, &at, label, &path[..depth]) else {
                break;
            };
            let Some(frame) = item.frame() else {
                break;
            };
            // The places of items in a closed menu mean nothing.
            if depth > 0 && !open.iter().any(|m| m.contains(frame.center())) {
                break;
            }
            spot = Some(frame);
            match menu::submenu(&item) {
                Some(next) => at = next,
                None => break,
            }
        }
        spot
    }
}

fn open_menus(app: &AppInfo) -> Vec<Rect> {
    let windows = windows::on_screen().into_iter();
    windows
        .filter(|w| w.pid == app.pid && w.layer == crate::act::MENU_LAYER)
        .map(|w| w.frame)
        .collect()
}
