//! Real event delivery.
//!
//! Which event fields a window needs, and the SkyLight route for apps that are not in front, are
//! taken from cua-driver's `platform-macos` crate (MIT, Copyright (c) 2026 Cua AI, Inc.,
//! github.com/trycua/cua).

use super::{MediaKey, Mods, Route, Sink, Stroke};
use crate::{lock, permissions, sys};
use contract::{Button, ControlError, Point, Rect};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{
    CGAssociateMouseAndMouseCursorPosition, CGEvent, CGEventField, CGEventFlags, CGEventSource,
    CGEventSourceStateID, CGEventTapLocation, CGEventType, CGMouseButton, CGScrollEventUnit,
    CGWarpMouseCursorPosition,
};
use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

/// Marks our events, so that other tools and our own checks can tell them apart.
pub(crate) const TAG: i64 = 0x4C6F_6361;

/// When we last posted system-wide. Those events look like hardware input to the takeover watch.
#[derive(Debug, Default)]
pub(crate) struct OwnPosts(Mutex<[Option<(Instant, Instant)>; 4]>);

/// Kept apart, because typing or clicking of ours must not hide what the person does with another device meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Key,
    Button,
    Wheel,
    Move,
}

impl Kind {
    fn of(stroke: &Stroke) -> Self {
        match stroke {
            Stroke::Key { .. } | Stroke::Media { .. } => Self::Key,
            Stroke::Button { .. } => Self::Button,
            Stroke::Wheel { .. } => Self::Wheel,
            Stroke::Move { .. } | Stroke::Drag { .. } | Stroke::Restore { .. } => Self::Move,
        }
    }
}

impl OwnPosts {
    /// Posts this close together are one action.
    const SAME_ACTION: Duration = Duration::from_millis(200);
    const SETTLE: Duration = Duration::from_millis(60);

    pub fn record(&self, now: Instant, kind: Kind) {
        let window = &mut lock(&self.0)[kind as usize];
        *window = Some(match *window {
            Some((start, end)) if now.saturating_duration_since(end) < Self::SAME_ACTION => {
                (start, now)
            }
            _ => (now, now),
        });
    }

    /// Whether an event of this kind at this moment was ours.
    pub fn explains(&self, kind: Kind, event: Instant) -> bool {
        lock(&self.0)[kind as usize].is_some_and(|(start, end)| {
            event + Duration::from_millis(10) >= start && event <= end + Self::SETTLE
        })
    }
}

/// Fields that `CGEventField` does not name.
mod field {
    pub const WINDOW_NUMBER: u32 = 51;
}

type PostToPid = unsafe extern "C" fn(i32, NonNull<CGEvent>);
type SetWindowLocation = unsafe extern "C" fn(NonNull<CGEvent>, CGPoint);

fn post_in_background() -> Option<PostToPid> {
    static POST: OnceLock<Option<PostToPid>> = OnceLock::new();
    // SAFETY: private function with a signature unchanged since it appeared.
    *POST.get_or_init(|| {
        sys::skylight_symbol(c"SLEventPostToPid")
            .map(|p| unsafe { std::mem::transmute::<NonNull<c_void>, PostToPid>(p) })
    })
}

fn set_window_location() -> Option<SetWindowLocation> {
    static SET: OnceLock<Option<SetWindowLocation>> = OnceLock::new();
    // SAFETY: as above.
    *SET.get_or_init(|| {
        sys::skylight_symbol(c"CGEventSetWindowLocation")
            .map(|p| unsafe { std::mem::transmute::<NonNull<c_void>, SetWindowLocation>(p) })
    })
}

pub(crate) struct Quartz {
    own_posts: std::sync::Arc<OwnPosts>,
}

impl Quartz {
    pub fn new(own_posts: std::sync::Arc<OwnPosts>) -> Self {
        Self { own_posts }
    }
}

impl Sink for Quartz {
    fn post(&self, stroke: &Stroke, route: Route) -> Result<(), ControlError> {
        if let Stroke::Restore { at } = stroke {
            self.own_posts.record(Instant::now(), Kind::of(stroke));
            CGWarpMouseCursorPosition(CGPoint::new(at.x, at.y));
            CGAssociateMouseAndMouseCursorPosition(true);
            return Ok(());
        }
        let event = build(stroke).ok_or_else(|| ControlError::Failed {
            message: "macOS could not create the input event".into(),
        })?;
        match route {
            Route::System => {
                self.own_posts.record(Instant::now(), Kind::of(stroke));
                CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
            }
            Route::App {
                pid,
                window,
                in_front,
            } => {
                if let (Some((id, frame)), Some(at)) = (window, position(stroke)) {
                    stamp_window(&event, id, frame, at);
                }
                match post_in_background().filter(|_| !in_front) {
                    // SAFETY: `event` is alive, and the function only reads it.
                    Some(post) => unsafe { post(pid, CFRetained::as_ptr(&event)) },
                    None => CGEvent::post_to_pid(pid, Some(&event)),
                }
            }
        }
        Ok(())
    }

    fn pointer(&self) -> Option<Point> {
        pointer()
    }
}

/// Where the pointer is. Needs no permission.
pub(crate) fn pointer() -> Option<Point> {
    let at = CGEvent::location(Some(&*CGEvent::new(None)?));
    Some(Point { x: at.x, y: at.y })
}

fn position(stroke: &Stroke) -> Option<Point> {
    match stroke {
        Stroke::Move { at }
        | Stroke::Drag { at, .. }
        | Stroke::Button { at, .. }
        | Stroke::Wheel { at, .. } => Some(*at),
        Stroke::Key { .. } | Stroke::Media { .. } | Stroke::Restore { .. } => None,
    }
}

fn build(stroke: &Stroke) -> Option<CFRetained<CGEvent>> {
    // A private source, so that keys the person is holding do not leak into our events.
    let source = CGEventSource::new(CGEventSourceStateID::Private)?;
    let source = Some(&*source);
    let mouse = |kind, at: &Point, button| {
        CGEvent::new_mouse_event(source, kind, CGPoint::new(at.x, at.y), button)
    };
    let event = match stroke {
        Stroke::Key {
            code,
            mods,
            text,
            down,
        } => {
            let event = CGEvent::new_keyboard_event(source, *code, *down)?;
            CGEvent::set_flags(Some(&event), flags(*mods, *code));
            if let Some(c) = text {
                let mut buffer = [0u16; 2];
                let units = c.encode_utf16(&mut buffer);
                // SAFETY: the pointer and length describe `units`, which the event copies.
                unsafe {
                    CGEvent::keyboard_set_unicode_string(
                        Some(&event),
                        units.len() as _,
                        units.as_ptr(),
                    )
                };
            }
            event
        }
        Stroke::Move { at } => mouse(CGEventType::MouseMoved, at, CGMouseButton::Left)?,
        Stroke::Drag { at, by } => {
            let event = mouse(CGEventType::LeftMouseDragged, at, CGMouseButton::Left)?;
            for (field, value) in [
                (CGEventField::MouseEventDeltaX, by.0.round() as i64),
                (CGEventField::MouseEventDeltaY, by.1.round() as i64),
                (CGEventField::MouseEventClickState, 1),
            ] {
                CGEvent::set_integer_value_field(Some(&event), field, value);
            }
            event
        }
        Stroke::Button {
            button,
            at,
            count,
            down,
            ..
        } => {
            let (kind, number) = match (button, down) {
                (Button::Left, true) => (CGEventType::LeftMouseDown, CGMouseButton::Left),
                (Button::Left, false) => (CGEventType::LeftMouseUp, CGMouseButton::Left),
                (Button::Right, true) => (CGEventType::RightMouseDown, CGMouseButton::Right),
                (Button::Right, false) => (CGEventType::RightMouseUp, CGMouseButton::Right),
            };
            let event = mouse(kind, at, number)?;
            CGEvent::set_integer_value_field(
                Some(&event),
                CGEventField::MouseEventClickState,
                i64::from(*count),
            );
            event
        }
        Stroke::Wheel { at, dx, dy } => {
            let event =
                CGEvent::new_scroll_wheel_event2(source, CGScrollEventUnit::Line, 2, *dy, *dx, 0)?;
            CGEvent::set_location(Some(&event), CGPoint::new(at.x, at.y));
            event
        }
        Stroke::Media { key, down } => media_event(*key, *down)?,
        Stroke::Restore { .. } => return None,
    };
    match stroke {
        Stroke::Key { .. } | Stroke::Media { .. } => {}
        Stroke::Button { mods, .. } => CGEvent::set_flags(Some(&event), modifiers(*mods)),
        _ => CGEvent::set_flags(Some(&event), CGEventFlags::empty()),
    }
    CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, TAG);
    Some(event)
}

/// Media keys have no key code. They are system events of this subtype, with key and state packed into one number.
fn media_event(key: MediaKey, down: bool) -> Option<CFRetained<CGEvent>> {
    const AUX_CONTROL_BUTTONS: i16 = 8;
    // `NX_KEYTYPE_*` and `NX_KEYDOWN`, `NX_KEYUP` from IOKit's ev_keymap.h and IOLLEvent.h.
    let code = match key {
        MediaKey::PlayPause => 16,
        MediaKey::Next => 17,
        MediaKey::Previous => 18,
    };
    let state = if down { 0xA } else { 0xB };
    let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::SystemDefined,
        CGPoint::ZERO,
        NSEventModifierFlags(state << 8),
        0.0,
        0,
        None,
        AUX_CONTROL_BUTTONS,
        (code << 16) | ((state as isize) << 8),
        -1,
    )?;
    event.CGEvent().map(Into::into)
}

fn modifiers(mods: Mods) -> CGEventFlags {
    let mut flags = CGEventFlags::empty();
    for (on, flag) in [
        (mods.cmd, CGEventFlags::MaskCommand),
        (mods.shift, CGEventFlags::MaskShift),
        (mods.opt, CGEventFlags::MaskAlternate),
        (mods.ctrl, CGEventFlags::MaskControl),
        (mods.globe, CGEventFlags::MaskSecondaryFn),
    ] {
        flags.set(flag, on);
    }
    flags
}

fn flags(mods: Mods, code: u16) -> CGEventFlags {
    let mut flags = modifiers(mods);
    // Real arrow and function keys carry these, and some apps check.
    match code {
        123..=126 => flags |= CGEventFlags::MaskSecondaryFn | CGEventFlags::MaskNumericPad,
        96..=122 => flags |= CGEventFlags::MaskSecondaryFn,
        _ => {}
    }
    flags
}

/// Address an event to one window. Without this, AppKit hit-tests the screen position and finds
/// whatever window is on top there.
fn stamp_window(event: &CFRetained<CGEvent>, id: u32, frame: Rect, at: Point) {
    for field in [
        CGEventField(field::WINDOW_NUMBER),
        CGEventField::MouseEventWindowUnderMousePointer,
        CGEventField::MouseEventWindowUnderMousePointerThatCanHandleThisEvent,
    ] {
        CGEvent::set_integer_value_field(Some(event), field, i64::from(id));
    }
    // macOS 27 expects the position inside the window. Earlier versions expect the screen position.
    let local = if permissions::os_version().0 >= 27 {
        CGPoint::new(at.x - frame.x, at.y - frame.y)
    } else {
        CGPoint::new(at.x, at.y)
    };
    if let Some(set) = set_window_location() {
        // SAFETY: `event` is alive and mutable by design of the CGEvent interface.
        unsafe { set(CFRetained::as_ptr(event), local) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // These build events and read them back. Nothing is posted.

    fn number(e: &CGEvent, field: CGEventField) -> i64 {
        CGEvent::integer_value_field(Some(e), field)
    }

    #[test]
    fn events_carry_our_tag_and_no_leaked_modifiers() {
        let at = Point { x: -20.0, y: 30.0 };
        let click = build(&Stroke::Button {
            button: Button::Left,
            at,
            count: 2,
            mods: Mods::default(),
            down: true,
        })
        .unwrap();
        assert_eq!(number(&click, CGEventField::EventSourceUserData), TAG);
        assert_eq!(number(&click, CGEventField::MouseEventClickState), 2);
        assert_eq!(CGEvent::location(Some(&click)), CGPoint::new(-20.0, 30.0));
        assert_eq!(CGEvent::flags(Some(&click)), CGEventFlags::empty());
        let extended = build(&Stroke::Button {
            button: Button::Left,
            at,
            count: 1,
            mods: Mods {
                shift: true,
                ..Mods::default()
            },
            down: true,
        })
        .unwrap();
        assert_eq!(CGEvent::flags(Some(&extended)), CGEventFlags::MaskShift);
        let drag = build(&Stroke::Drag {
            at,
            by: (3.4, -7.0),
        })
        .unwrap();
        assert_eq!(CGEvent::r#type(Some(&drag)), CGEventType::LeftMouseDragged);
        assert_eq!(number(&drag, CGEventField::MouseEventDeltaX), 3);
        assert_eq!(number(&drag, CGEventField::MouseEventDeltaY), -7);
        assert_eq!(CGEvent::flags(Some(&drag)), CGEventFlags::empty());

        let key = build(&Stroke::Key {
            code: 1,
            mods: Mods {
                cmd: true,
                ..Mods::default()
            },
            text: None,
            down: true,
        })
        .unwrap();
        assert_eq!(CGEvent::flags(Some(&key)), CGEventFlags::MaskCommand);
        assert_eq!(number(&key, CGEventField::KeyboardEventKeycode), 1);
        let arrow = build(&Stroke::Key {
            code: 123,
            mods: Mods::default(),
            text: None,
            down: true,
        })
        .unwrap();
        assert!(CGEvent::flags(Some(&arrow)).contains(CGEventFlags::MaskNumericPad));
    }

    #[test]
    fn media_keys_are_built_as_macos_expects_them() {
        for (key, code) in [
            (MediaKey::PlayPause, 16),
            (MediaKey::Next, 17),
            (MediaKey::Previous, 18),
        ] {
            for (down, state) in [(true, 0xA), (false, 0xB)] {
                let event = build(&Stroke::Media { key, down }).unwrap();
                assert_eq!(number(&event, CGEventField::EventSourceUserData), TAG);
                let read = NSEvent::eventWithCGEvent(&event).unwrap();
                assert_eq!(read.r#type(), NSEventType::SystemDefined);
                assert_eq!(read.data1(), (code << 16) | (state << 8), "{key:?}");
            }
        }
    }

    #[test]
    fn typed_characters_survive_outside_the_basic_plane() {
        for c in ['é', 'ש', '🪂'] {
            let event = build(&Stroke::Key {
                code: 0,
                mods: Mods::default(),
                text: Some(c),
                down: true,
            })
            .unwrap();
            let (mut length, mut out) = (0, [0u16; 4]);
            // SAFETY: `out` holds four units and `length` is a valid out pointer.
            unsafe {
                CGEvent::keyboard_get_unicode_string(Some(&event), 4, &mut length, out.as_mut_ptr())
            };
            assert_eq!(
                String::from_utf16(&out[..length as usize]).unwrap(),
                c.to_string()
            );
        }
    }

    #[test]
    fn our_own_system_wide_posts_are_not_the_person() {
        let posts = OwnPosts::default();
        let explains = |t| posts.explains(Kind::Button, t);
        let t = Instant::now() + Duration::from_secs(10);
        assert!(!explains(t));
        posts.record(t, Kind::Button);
        posts.record(t + Duration::from_millis(100), Kind::Button);
        assert!(
            explains(t + Duration::from_millis(50)) && explains(t + Duration::from_millis(150))
        );
        assert!(
            !posts.explains(Kind::Key, t + Duration::from_millis(50)),
            "a key during our click is theirs"
        );
        assert!(!explains(t + Duration::from_millis(200)));
        posts.record(t + Duration::from_secs(5), Kind::Button);
        assert!(
            !explains(t + Duration::from_secs(2)),
            "separate actions leave a gap"
        );
    }
}
