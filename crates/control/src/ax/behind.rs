//! Windows that may be behind others.

use super::session::{Look, Session};
use crate::{apps, control::Control, refs::Owner};
use contract::{AppInfo, ControlError, Ref, Snapshot, WindowRef};
use std::time::{Duration, Instant};

const HOME_TIME: Duration = Duration::from_millis(500);

/// Reads one window. Shortcuts and menus are not judged against it.
pub(crate) fn snapshot_of(
    control: &Control,
    window: WindowRef,
    time: Duration,
) -> Result<Snapshot, ControlError> {
    let deadline = Instant::now() + time;
    let id = control.windows.lookup(window)?;
    let gone = || ControlError::NotFound {
        what: format!("window {window}"),
    };
    let app = control.reachable(apps::info(id.process.pid).ok_or_else(gone)?)?;
    // As for the window in front, a little time stays for the reads around it.
    let walk_until = deadline - time.mul_f32(0.15);
    let look = control.call(&app, time, move |s| s.look_at(id.id, walk_until))?;
    let mut look = look.or_hung(&app.name)?;
    control.add_text_by_sight(&app, &mut look, deadline);
    Ok(control.numbered(app, look))
}

impl Session {
    /// Without an id only the app is known, and its front window is all there is to read.
    fn look_at(&mut self, id: Option<u32>, deadline: Instant) -> Result<Look, ControlError> {
        let (window, frame, walk) = self.read(id, deadline, true)?;
        // The keyboard may be in another window of the same app, and is no part of this one.
        let is_front = self.front_window().is_ok_and(|front| front == window);
        let focus = self.focused().filter(|_| is_front);
        Ok(self.describe_all(&window, frame, &walk, focus.as_ref()))
    }
}

/// The app and window that a reference belongs to.
pub(crate) fn home_of(control: &Control, r: Ref) -> Result<(AppInfo, WindowRef), ControlError> {
    match control.owner(r)? {
        // Remembered from when it was read, so the app itself is not asked.
        Owner::App(app, _) => {
            let window = control.on_app(&app, HOME_TIME, move |s, _| {
                let entry = s.entries.get(&r).ok_or(ControlError::StaleRef { r })?;
                Ok(entry.window)
            })?;
            Ok((app, window))
        }
        Owner::Spot(spot) => Ok((spot.app.clone(), spot.window)),
    }
}
