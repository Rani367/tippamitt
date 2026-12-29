//! Setting a slider: by its value where the app allows it, and by its knob otherwise.

use super::{failed, place, prepare, refuse_prompts_at, route_to};
use crate::{
    ax::{
        element::Element,
        session::{Resolved, Session},
    },
    control::Control,
    hand::{Hand, Leg, Way},
    refs::Spot,
};
use contract::{ControlError, Effect, Point, Rect, Target};
use std::time::Duration;

/// `to` is in percent of its way.
pub(crate) fn slide(
    control: &Control,
    hand: Hand,
    target: Target,
    to: u8,
) -> Result<Effect, ControlError> {
    control.act_on(
        target,
        hand,
        move |s, hand, _, target| {
            let live = prepare(s, hand, target)?;
            set(s, hand, &live, f64::from(to.min(100)) / 100.0)
        },
        |_, _, _, spot: &Spot| {
            Err(failed(format!(
                "\"{}\" is only a picture, so nobody can say how far it is. Use drag on its knob",
                spot.name
            )))
        },
    )
}

/// The share of its way that is nearest to a place on the screen.
pub(super) fn share_at(live: &Resolved, p: Point) -> Result<f64, ControlError> {
    let (scale, frame) = facts(live)?;
    let now = scale.share(value(&live.element).unwrap_or(scale.low));
    Ok(Track::of(&live.element, frame, now).0.share_at(p))
}

fn value(slider: &Element) -> Option<f64> {
    slider.number("AXValue")
}

fn facts(live: &Resolved) -> Result<(Scale, Rect), ControlError> {
    let e = &live.element;
    let scale = Scale::new(
        e.number("AXMinValue"),
        e.number("AXMaxValue"),
        e.numbers("AXAllowedValues"),
    );
    scale.zip(live.item.frame).ok_or_else(|| {
        failed(format!(
            "\"{}\" is not a slider that can be read",
            live.item.name
        ))
    })
}

/// `share` is from 0 to 1.
pub(super) fn set(
    s: &Session,
    hand: &Hand,
    live: &Resolved,
    share: f64,
) -> Result<Effect, ControlError> {
    let slider = &live.element;
    let (scale, frame) = facts(live)?;
    let before = value(slider).ok_or_else(|| failed("the slider does not say where it is"))?;
    let wanted = scale.at(share);
    if scale.is_near(before, wanted) {
        return Ok(confirmed(&scale, before));
    }
    if slider.is_settable("AXValue") {
        // An answer proves little either way, so the slider itself decides.
        let _ = hand.set_number(slider, "AXValue", wanted)?;
        if let Some(now) = settled(hand, slider, &scale, wanted)? {
            return Ok(confirmed(&scale, now));
        }
    }

    let now = value(slider).unwrap_or(before);
    let (track, knob) = Track::of(slider, frame, scale.share(now));
    let way = Way {
        from: knob,
        to: track.point(scale.share(wanted), knob),
        home: knob,
        grip: Duration::from_millis(40),
        dwell: Duration::from_millis(60),
    };
    let place = place(s, live.window)?;
    for p in [way.from, way.to] {
        refuse_prompts_at(&place.windows, p)?;
    }
    let route = route_to(s, &place, way.from);
    let still_there = || super::is_uncovered(s, live, way.from);
    still_there()?;
    hand.drag(way, route, &still_there, &|_: Leg| Ok(()))?;
    if let Some(now) = settled(hand, slider, &scale, wanted)? {
        return Ok(confirmed(&scale, now));
    }
    Ok(match value(slider) {
        // The number says where it is, which is not where it was meant to be.
        Some(now) if now != before => confirmed(&scale, now),
        Some(_) => Effect::NoVisibleChange,
        None => Effect::Unknown,
    })
}

/// Waits until it is there, and looks once more, because some sliders jump back.
fn settled(
    hand: &Hand,
    slider: &Element,
    scale: &Scale,
    wanted: f64,
) -> Result<Option<f64>, ControlError> {
    let there = || value(slider).filter(|now| scale.is_near(*now, wanted));
    for _ in 0..5 {
        hand.rest(Duration::from_millis(30))?;
        if there().is_some() {
            hand.rest(Duration::from_millis(60))?;
            return Ok(there());
        }
    }
    Ok(None)
}

fn confirmed(scale: &Scale, now: f64) -> Effect {
    Effect::Confirmed {
        detail: format!("it now shows {:.0}%", scale.share(now) * 100.0),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Scale {
    low: f64,
    high: f64,
    /// The only places where it can stand, if there are such.
    stops: Vec<f64>,
}

impl Scale {
    fn new(low: Option<f64>, high: Option<f64>, stops: Vec<f64>) -> Option<Self> {
        let (low, high) = low.zip(high)?;
        (low < high && (high - low).is_finite()).then_some(Self { low, high, stops })
    }

    fn at(&self, share: f64) -> f64 {
        let exact = self.low + (self.high - self.low) * share.clamp(0.0, 1.0);
        let far = |v: &f64| (v - exact).abs();
        let stop = self.stops.iter().copied();
        stop.min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or(exact)
    }

    fn share(&self, value: f64) -> f64 {
        ((value - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
    }

    fn is_near(&self, a: f64, b: f64) -> bool {
        (a - b).abs() <= (self.high - self.low) * 0.02
    }
}

/// The way of the middle of the knob, which is shorter than the slider by one knob.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Track {
    is_upright: bool,
    start: f64,
    length: f64,
    /// The highest value is at the start, as in upright sliders and where people read from right to left.
    from_the_end: bool,
}

impl Track {
    /// The track, and the middle of the knob. `share` is where the slider stands now.
    fn of(slider: &Element, frame: Rect, share: f64) -> (Self, Point) {
        let children = slider.list("AXChildren", 20).unwrap_or_default();
        let knob = children
            .iter()
            .find(|c| c.text("AXRole").as_deref() == Some("AXValueIndicator"))
            .and_then(Element::frame);
        let upright = match slider.text("AXOrientation").as_deref() {
            Some("AXVerticalOrientation") => true,
            Some("AXHorizontalOrientation") => false,
            _ => frame.h > frame.w,
        };
        Self::new(frame, knob, upright, share)
    }

    fn new(frame: Rect, knob: Option<Rect>, is_upright: bool, share: f64) -> (Self, Point) {
        let along = |r: Rect| {
            if is_upright { (r.y, r.h) } else { (r.x, r.w) }
        };
        let (start, whole) = along(frame);
        let knob = knob.filter(|k| k.w > 0.0 && k.h > 0.0);
        // Pages often do not tell where the knob is. Most are as wide as the slider is high.
        let size = knob
            .map_or(frame.w.min(frame.h).min(20.0), |k| along(k).1)
            .min(whole / 2.0);
        let mut track = Self {
            is_upright,
            start: start + size / 2.0,
            length: whole - size,
            from_the_end: is_upright,
        };
        if let Some(knob) = knob {
            let seen = track.along(knob.center());
            let far = |shown: f64| (seen - shown).abs();
            let expected = if is_upright { 1.0 - share } else { share };
            if far(1.0 - expected) + 0.1 < far(expected) {
                track.from_the_end = !track.from_the_end;
            }
        }
        let middle = knob.unwrap_or(frame).center();
        let at = if knob.is_some() {
            middle
        } else {
            track.point(share, middle)
        };
        (track, at)
    }

    fn along(&self, p: Point) -> f64 {
        let at = if self.is_upright { p.y } else { p.x };
        ((at - self.start) / self.length.max(1.0)).clamp(0.0, 1.0)
    }

    fn share_at(&self, p: Point) -> f64 {
        let along = self.along(p);
        if self.from_the_end {
            1.0 - along
        } else {
            along
        }
    }

    /// Where the knob stands for a share, on a line through `beside`.
    fn point(&self, share: f64, beside: Point) -> Point {
        let along = if self.from_the_end {
            1.0 - share
        } else {
            share
        };
        let at = self.start + self.length * along;
        if self.is_upright {
            Point { y: at, ..beside }
        } else {
            Point { x: at, ..beside }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Rect = Rect {
        x: 100.0,
        y: 50.0,
        w: 220.0,
        h: 20.0,
    };

    fn knob(x: f64) -> Option<Rect> {
        Some(Rect {
            x,
            y: 50.0,
            w: 20.0,
            h: 20.0,
        })
    }

    #[test]
    fn the_knob_travels_one_knob_less_than_the_slider() {
        let (track, at) = Track::new(FRAME, knob(100.0), false, 0.0);
        assert_eq!(at, Point { x: 110.0, y: 60.0 });
        assert_eq!(track.point(1.0, at), Point { x: 310.0, y: 60.0 });
        assert_eq!(track.point(0.4, at), Point { x: 190.0, y: 60.0 });
        assert_eq!(track.share_at(Point { x: 210.0, y: 0.0 }), 0.5);
        assert_eq!(track.share_at(Point { x: 900.0, y: 0.0 }), 1.0);
    }

    #[test]
    fn upright_and_mirrored_sliders_go_the_other_way() {
        let tall = Rect {
            x: 0.0,
            y: 0.0,
            w: 20.0,
            h: 220.0,
        };
        let top = Rect {
            x: 0.0,
            y: 0.0,
            w: 20.0,
            h: 20.0,
        };
        let (track, at) = Track::new(tall, Some(top), true, 1.0);
        assert_eq!(track.point(0.0, at), Point { x: 10.0, y: 210.0 });
        // A quarter of the way, and the knob stands at three quarters: this one begins on the right.
        let (track, at) = Track::new(FRAME, knob(250.0), false, 0.25);
        assert!(track.from_the_end);
        assert_eq!(track.point(1.0, at).x, 110.0);
        // In the middle nobody can tell, and nothing is guessed.
        assert!(!Track::new(FRAME, knob(200.0), false, 0.5).0.from_the_end);
    }

    #[test]
    fn a_slider_without_a_knob_is_pressed_where_it_should_be() {
        let (_, at) = Track::new(FRAME, None, false, 0.5);
        assert_eq!(at, Point { x: 210.0, y: 60.0 });
        let none = Rect::default();
        let (track, at) = Track::new(none, None, false, 0.5);
        assert!(track.point(1.0, at).x.is_finite());
    }

    #[test]
    fn percent_is_a_share_of_the_scale_and_lands_on_a_stop() {
        let scale = Scale::new(Some(-10.0), Some(10.0), vec![]).unwrap();
        assert_eq!(scale.at(0.4), -2.0);
        assert_eq!(scale.share(-2.0), 0.4);
        assert!(scale.is_near(-2.0, -1.7) && !scale.is_near(-2.0, -1.0));
        let stops = Scale::new(Some(0.0), Some(4.0), vec![0.0, 1.0, 2.0, 4.0]).unwrap();
        assert_eq!(stops.at(0.4), 2.0);
        assert_eq!(stops.at(0.3), 1.0);
        for (low, high) in [(None, Some(1.0)), (Some(1.0), Some(1.0)), (Some(2.0), None)] {
            assert_eq!(Scale::new(low, high, vec![]), None);
        }
    }

    #[test]
    fn what_it_shows_is_what_is_reported() {
        let scale = Scale::new(Some(0.0), Some(5.0), vec![]).unwrap();
        let Effect::Confirmed { detail } = confirmed(&scale, 2.0) else {
            panic!("a number that was read");
        };
        assert_eq!(detail, "it now shows 40%");
    }
}
