//! What is drawn on one display. Everything keeps its layers while it moves, and gets new ones only for a new shape.

use super::{
    ink::{self, Stroke, Wobble},
    paint::{self, Ink, QUICK, Slip, Words},
};
use crate::coords;
use contract::{Anchor, Direction, Mark, Point, Rect, Shape, Sight, say};
use objc2::rc::Retained;
use objc2_core_foundation::CGPoint;
use objc2_quartz_core::CALayer;
use std::collections::HashMap;

/// One mark, where it belongs now. In global points.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub mark: Mark,
    pub sight: Sight,
    /// The other end, for something that is carried.
    pub to: Option<Rect>,
    /// The part of the window in which it can be seen.
    pub view: Rect,
    pub is_ticked: bool,
    /// It has not moved for a moment, so its words may look for a better place.
    pub is_still: bool,
}

impl Placed {
    /// The place that decides on which display it is drawn.
    pub(crate) fn middle(&self) -> Option<Point> {
        match self.sight {
            Sight::At(frame) => Some(frame.center()),
            Sight::Beyond(_) => Some(self.view.center()),
            Sight::Hidden | Sight::Gone => None,
        }
    }
}

/// Seconds for one line, and for all lines of one drawing.
const LINE: f64 = 0.42;
const ALL_LINES: f64 = 1.2;
/// The words follow when most of the line is there.
const WORDS_AFTER: f64 = 5.0 / 7.0;
/// Covered or scrolled away.
const COVERED: f64 = 0.08;
/// A step that is done stays a little, so that the tick is seen.
const DONE: f64 = 0.35;

/// What the drawing needs to know about its display. In points of the display.
pub(crate) struct Around<'a> {
    pub words: &'a Words,
    pub scale: f64,
    pub screen: Rect,
    /// Windows of ours, the menu bar and open menus.
    pub avoid: &'a [Rect],
    pub reduce_motion: bool,
}

/// A line that is being drawn now, for the mitt to follow.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pen {
    pub line: Vec<Point>,
    pub delay: f64,
    pub seconds: f64,
}

/// What a mark looks like at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    At { size: (f64, f64), to: Option<Rect> },
    Beyond(Direction, (f64, f64)),
}

struct Shown {
    /// Holds the lines and the slip. Only its position changes while a window moves.
    layer: Retained<CALayer>,
    ink: Option<Ink>,
    slip: Option<(Slip, Retained<CALayer>, Rect)>,
    look: Look,
    at: Point,
    /// Where the pen left, from `at`.
    end: Option<Point>,
    is_visible: bool,
    is_ticked: bool,
}

pub(crate) struct Sheet {
    root: Retained<CALayer>,
    shown: HashMap<u32, Shown>,
    /// Fading. Taken away with the next change.
    leaving: Vec<Retained<CALayer>>,
}

/// Where the lines and the words of one mark go.
struct Plan {
    strokes: Vec<Stroke>,
    slip: Option<Rect>,
    end: Option<Point>,
}

impl Sheet {
    pub fn new(root: Retained<CALayer>) -> Self {
        Self {
            root,
            shown: HashMap::new(),
            leaving: vec![],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    pub fn has(&self, id: u32) -> bool {
        self.shown.contains_key(&id)
    }

    /// Everything goes in the same screen update.
    pub fn clear(&mut self) {
        let shown = self.shown.drain().map(|(_, s)| s.layer);
        for layer in shown.chain(self.leaving.drain(..)) {
            layer.removeFromSuperlayer();
        }
    }

    /// `marks` in points of this display. `lead` tells how long the mitt takes to get to the first line. Returns the
    /// lines that are new, in the order in which they are drawn.
    pub fn show(
        &mut self,
        marks: &[Placed],
        around: &Around<'_>,
        lead: &dyn Fn(Point) -> f64,
    ) -> Vec<Pen> {
        for layer in self.leaving.drain(..) {
            layer.removeFromSuperlayer();
        }
        self.shown.retain(|id, shown| {
            let stays = marks.iter().any(|p| p.mark.id == *id);
            if !stays {
                paint::fade_out(&shown.layer, QUICK, 0.0);
                self.leaving.push(shown.layer.clone());
            }
            stays
        });
        // From the title of a menu to an item in it is a new place, and not the old one with another size.
        let is_new = |shown: Option<&Shown>, p: &Placed| match look_of(p) {
            Some((look @ Look::At { .. }, _)) => shown.is_none_or(|s| {
                !s.is_at() || matches!(p.mark.at, Anchor::Menu { .. }) && !s.look.is_like(look)
            }),
            _ => false,
        };
        let new = marks
            .iter()
            .filter(|p| is_new(self.shown.get(&p.mark.id), p))
            .count();
        let each = LINE.min(ALL_LINES / new.max(1) as f64);
        let mut pens: Vec<Pen> = vec![];
        let mut start = None;
        let mut taken: Vec<Rect> = marks
            .iter()
            .filter_map(|p| match p.sight {
                Sight::At(frame) => Some(frame),
                _ => None,
            })
            .chain(around.avoid.iter().copied())
            .collect();
        for placed in marks {
            let id = placed.mark.id;
            let Some((look, at)) = look_of(placed) else {
                if let Some(shown) = self.shown.get_mut(&id).filter(|s| s.is_visible) {
                    shown.is_visible = false;
                    paint::fade_out(&shown.layer, COVERED, 0.0);
                }
                continue;
            };
            let known = self.shown.get_mut(&id).filter(|s| s.look.is_like(look));
            if let Some(shown) = known {
                shown.move_to(at);
                if !shown.is_visible {
                    shown.is_visible = true;
                    paint::fade_in(&shown.layer, COVERED, 0.0);
                }
                if placed.is_ticked && !shown.is_ticked {
                    shown.tick(id, around.scale);
                }
                let slip = shown.slip_on_display();
                let fits = |s: Rect| coords::intersect(s, around.screen) == Some(s);
                if !placed.is_still || slip.is_none_or(fits) {
                    taken.extend(slip);
                    continue;
                }
            }
            let words = match look {
                Look::At { .. } => placed.mark.note.clone(),
                Look::Beyond(direction, _) => further(direction),
            };
            let slip = Slip::new(&words, placed.mark.number, around.words);
            let size = slip.as_ref().map(|s| s.size);
            let Some(plan) = plan(placed, size, &taken, around.screen) else {
                continue;
            };
            taken.extend(plan.slip);
            let is_first = is_new(self.shown.get(&id), placed);
            let mut shown = Shown::new(placed, look, at, &plan, slip, around);
            shown.is_ticked = placed.is_ticked;
            if let Some(old) = self.shown.remove(&id) {
                old.layer.removeFromSuperlayer();
            }
            self.root.addSublayer(&shown.layer);
            if is_first {
                let lead = *start.get_or_insert_with(|| {
                    let first = plan.strokes.first().and_then(|s| s.line.first());
                    first.or(plan.end.as_ref()).map_or(0.0, |p| lead(*p))
                });
                let delay = lead + each * pens.len() as f64;
                pens.push(shown.draw_on(&plan, each, delay, around.reduce_motion));
            }
            self.shown.insert(id, shown);
        }
        pens
    }

    /// Where the mitt rests beside this mark, if it can be seen.
    pub fn rest_at(&self, id: u32) -> Option<Point> {
        let shown = self.shown.get(&id).filter(|s| s.is_visible && s.is_at())?;
        let end = shown.end?;
        Some(Point {
            x: shown.at.x + end.x,
            y: shown.at.y + end.y,
        })
    }
}

impl Look {
    /// Close enough for the same lines.
    fn is_like(self, other: Self) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= 1.0;
        let same = |a: (f64, f64), b: (f64, f64)| near(a.0, b.0) && near(a.1, b.1);
        match (self, other) {
            (Self::At { size: a, to: ta }, Self::At { size: b, to: tb }) => {
                let ends = match (ta, tb) {
                    (Some(a), Some(b)) => {
                        same((a.x, a.y), (b.x, b.y)) && same((a.w, a.h), (b.w, b.h))
                    }
                    (a, b) => a.is_none() && b.is_none(),
                };
                same(a, b) && ends
            }
            (Self::Beyond(a, sa), Self::Beyond(b, sb)) => a == b && same(sa, sb),
            _ => false,
        }
    }
}

/// What it looks like, and the corner that everything is measured from. `None` when there is nothing to see.
fn look_of(p: &Placed) -> Option<(Look, Point)> {
    let corner = |r: Rect| Point { x: r.x, y: r.y };
    match p.sight {
        Sight::At(frame) => {
            let to = p.to.map(|to| Rect {
                x: to.x - frame.x,
                y: to.y - frame.y,
                ..to
            });
            let size = (frame.w, frame.h);
            Some((Look::At { size, to }, corner(frame)))
        }
        Sight::Beyond(way) => Some((Look::Beyond(way, (p.view.w, p.view.h)), corner(p.view))),
        Sight::Hidden | Sight::Gone => None,
    }
}

fn further(direction: Direction) -> String {
    match direction {
        Direction::Up => say!("Further up"),
        Direction::Down => say!("Further down"),
        Direction::Left => say!("Further left"),
        Direction::Right => say!("Further right"),
    }
}

impl Shown {
    fn new(
        placed: &Placed,
        look: Look,
        at: Point,
        plan: &Plan,
        slip: Option<Slip>,
        around: &Around<'_>,
    ) -> Self {
        let layer = CALayer::new();
        layer.setAnchorPoint(CGPoint::ZERO);
        layer.setPosition(CGPoint::new(at.x, at.y));
        let ink = (!plan.strokes.is_empty()).then(|| {
            let mut strokes = plan.strokes.clone();
            strokes.iter_mut().for_each(|s| s.moved(-at.x, -at.y));
            Ink::new(&strokes, around.scale)
        });
        if let Some(ink) = &ink {
            layer.addSublayer(&ink.layer);
        }
        let slip = slip.zip(plan.slip).map(|(slip, place)| {
            let rect = Rect {
                x: place.x - at.x,
                y: place.y - at.y,
                ..place
            };
            // Not the same hand as for the line, or both would wobble alike.
            let mut hand = Wobble::new(u64::from(placed.mark.id) + 0x5C1A);
            let corner = Point {
                x: rect.x,
                y: rect.y,
            };
            let paper = slip.layer(corner, around.words, &mut hand, around.scale);
            layer.addSublayer(&paper);
            (slip, paper, rect)
        });
        Self {
            layer,
            ink,
            slip,
            look,
            at,
            end: plan.end.map(|p| Point {
                x: p.x - at.x,
                y: p.y - at.y,
            }),
            is_visible: true,
            is_ticked: false,
        }
    }

    fn is_at(&self) -> bool {
        matches!(self.look, Look::At { .. })
    }

    fn move_to(&mut self, at: Point) {
        if at != self.at {
            self.at = at;
            self.layer.setPosition(CGPoint::new(at.x, at.y));
        }
    }

    fn slip_on_display(&self) -> Option<Rect> {
        self.slip.as_ref().map(|(_, _, r)| Rect {
            x: r.x + self.at.x,
            y: r.y + self.at.y,
            ..*r
        })
    }

    fn draw_on(&self, plan: &Plan, seconds: f64, delay: f64, reduce_motion: bool) -> Pen {
        if reduce_motion {
            paint::fade_in(&self.layer, QUICK, 0.0);
        } else {
            if let Some(ink) = &self.ink {
                let mut strokes = plan.strokes.clone();
                let (x, y) = (-self.at.x, -self.at.y);
                strokes.iter_mut().for_each(|s| s.moved(x, y));
                paint::draw_on(&ink.layer, &strokes, seconds, delay);
            }
            if let Some((_, paper, _)) = &self.slip {
                paint::fade_in(paper, QUICK, delay + seconds * WORDS_AFTER);
            }
        }
        let mut line: Vec<Point> = plan
            .strokes
            .iter()
            .flat_map(|s| s.line.iter().copied())
            .collect();
        if line.is_empty() {
            line.extend(plan.end);
        }
        Pen {
            line,
            delay,
            seconds,
        }
    }

    /// Fern and a tick, and then it goes.
    fn tick(&mut self, id: u32, scale: f64) {
        self.is_ticked = true;
        if let Some(ink) = &self.ink {
            ink.settle();
        }
        if let Some((slip, paper, _)) = self.slip.as_ref().filter(|(s, ..)| s.has_number()) {
            let mut hand = Wobble::new(u64::from(id) + 0x71C4);
            let done = paint::done(slip.badge(), &mut hand, scale);
            paper.addSublayer(&done);
            paint::fade_in(&done, QUICK, 0.0);
        }
        paint::fade_out(&self.layer, QUICK, DONE);
    }
}

/// `None` when there is no room for it.
fn plan(placed: &Placed, slip: Option<(f64, f64)>, taken: &[Rect], screen: Rect) -> Option<Plan> {
    let mark = &placed.mark;
    let mut hand = Wobble::new(u64::from(mark.id));
    let frame = match placed.sight {
        Sight::At(frame) => frame,
        Sight::Beyond(way) => return beyond(way, placed.view, slip?, taken, &mut hand),
        Sight::Hidden | Sight::Gone => return None,
    };
    let beside = |strokes: Vec<Stroke>, around: Rect, free: &[Rect]| {
        let end = strokes.last().and_then(|s| s.line.last()).copied();
        let mut avoid = [taken, free].concat();
        avoid.extend(end.filter(|_| mark.is_step).map(paint::resting));
        Plan {
            slip: slip.map(|size| paint::place_note(size, around, &avoid, screen)),
            strokes,
            end,
        }
    };
    let whole = |strokes: &[Stroke]| ink::bounds(strokes).unwrap_or(frame);
    Some(match (&mark.at, mark.shape, placed.to) {
        (Anchor::Window, ..) => at_the_foot(frame, slip?, screen),
        (Anchor::Way(..), _, Some(to)) => {
            let mut strokes = vec![ink::circle(frame, &mut hand)];
            let around = whole(&strokes);
            let (from, tip) = between(around, to);
            let arrow = ink::arrow(from, tip, &mut hand);
            // The words stay clear of the way and of its end.
            let mut free: Vec<Rect> = arrow[0].line.chunks(12).filter_map(ink::around).collect();
            free.push(to);
            strokes.extend(arrow);
            beside(strokes, around, &free)
        }
        (_, Shape::Arrow, _) => pointed_at(frame, slip, taken, screen, &mut hand),
        (_, Shape::Underline, _) => {
            let strokes = vec![ink::underline(frame, &mut hand)];
            let around = whole(&strokes);
            beside(strokes, join(frame, around), &[])
        }
        (_, Shape::Circle | Shape::Number, _) => {
            let mut strokes = vec![ink::circle(frame, &mut hand)];
            if is_cut_off(whole(&strokes), screen) {
                // As in the menu bar, where a loop would lie outside the display.
                strokes = vec![ink::underline(frame, &mut Wobble::new(u64::from(mark.id)))];
            }
            let around = join(frame, whole(&strokes));
            beside(strokes, around, &[])
        }
    })
}

fn is_cut_off(r: Rect, screen: Rect) -> bool {
    const MOST: f64 = 4.0;
    let room = ink::grown(screen, MOST);
    r.x < room.x || r.y < room.y || r.x + r.w > room.x + room.w || r.y + r.h > room.y + room.h
}

fn join(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect {
        x,
        y,
        w: (a.x + a.w).max(b.x + b.w) - x,
        h: (a.y + a.h).max(b.y + b.h) - y,
    }
}

/// From the edge of one thing to the edge of the other, along the line between their middles.
fn between(from: Rect, to: Rect) -> (Point, Point) {
    const GAP: f64 = 4.0;
    /// A shaft that is any shorter is only a head.
    const SHORTEST: f64 = 36.0;
    let (a, b) = (from.center(), to.center());
    let far = (b.x - a.x).hypot(b.y - a.y).max(1.0);
    let (dx, dy) = ((b.x - a.x) / far, (b.y - a.y) / far);
    let reach = |r: Rect| {
        let side = |half: f64, d: f64| {
            if d.abs() > 1e-6 {
                half / d.abs()
            } else {
                f64::MAX
            }
        };
        side(r.w / 2.0, dx).min(side(r.h / 2.0, dy))
    };
    let on = |p: Point, by: f64| Point {
        x: p.x + dx * by,
        y: p.y + dy * by,
    };
    let start = on(a, reach(from) + GAP);
    let edge = on(b, -(reach(to) + GAP));
    if far - reach(from) - reach(to) - 2.0 * GAP >= SHORTEST {
        (start, edge)
    } else {
        (start, b)
    }
}

/// An arrow whose tail comes out of the slip.
fn pointed_at(
    frame: Rect,
    slip: Option<(f64, f64)>,
    taken: &[Rect],
    screen: Rect,
    hand: &mut Wobble,
) -> Plan {
    const GAP: f64 = 5.0;
    const SHAFT: (f64, f64) = (58.0, 46.0);
    /// How far the tail is from the corner of the slip.
    const INSET: f64 = 22.0;
    let (w, h) = slip.unwrap_or_default();
    let c = frame.center();
    let ways = [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    let tries = ways.map(|(x, y): (f64, f64)| {
        let tip = Point {
            x: c.x + x * (frame.w / 2.0).min(14.0),
            y: c.y + y * (frame.h / 2.0 + GAP),
        };
        let tail = Point {
            x: tip.x + x * SHAFT.0,
            y: tip.y + y * SHAFT.1,
        };
        let note = Rect {
            x: if x > 0.0 {
                tail.x - INSET
            } else {
                tail.x + INSET - w
            },
            y: if y > 0.0 {
                tail.y + 3.0
            } else {
                tail.y - 3.0 - h
            },
            w,
            h,
        };
        let all = join(
            ink::grown(
                Rect {
                    x: tail.x,
                    y: tail.y,
                    w: 0.0,
                    h: 0.0,
                },
                4.0,
            ),
            note,
        );
        let inside = coords::intersect(all, screen).map_or(0.0, coords::area);
        let covered: f64 = taken
            .iter()
            .filter_map(|t| coords::intersect(all, *t))
            .map(coords::area)
            .sum();
        let cost = 4.0 * (coords::area(all) - inside) + covered;
        (cost, tail, tip, note)
    });
    let mut best = tries[0];
    for next in &tries[1..] {
        if next.0 < best.0 {
            best = *next;
        }
    }
    let (_, tail, tip, note) = best;
    Plan {
        strokes: ink::arrow(tail, tip, hand).into(),
        slip: slip.map(|_| note),
        end: Some(tip),
    }
}

/// Keys have no place of their own, so their slip lies at the lower edge of the window.
fn at_the_foot(window: Rect, (w, h): (f64, f64), screen: Rect) -> Plan {
    const ABOVE: f64 = 24.0;
    let seen = coords::intersect(window, screen).unwrap_or(window);
    let slip = Rect {
        x: seen.x + (seen.w - w) / 2.0,
        y: seen.y + seen.h - ABOVE - h,
        w,
        h,
    };
    Plan {
        strokes: vec![],
        end: Some(Point {
            x: slip.x + w - 4.0,
            y: slip.y + h * 0.6,
        }),
        slip: Some(slip),
    }
}

/// Words and a short arrow at the edge behind which the thing lies.
fn beyond(
    way: Direction,
    view: Rect,
    (w, h): (f64, f64),
    taken: &[Rect],
    hand: &mut Wobble,
) -> Option<Plan> {
    const EDGE: f64 = 14.0;
    const SHAFT: f64 = 38.0;
    const GAP: f64 = 6.0;
    let c = view.center();
    let (dx, dy) = match way {
        Direction::Up => (0.0, -1.0),
        Direction::Down => (0.0, 1.0),
        Direction::Left => (-1.0, 0.0),
        Direction::Right => (1.0, 0.0),
    };
    let tip = Point {
        x: c.x + dx * (view.w / 2.0 - EDGE),
        y: c.y + dy * (view.h / 2.0 - EDGE),
    };
    let tail = Point {
        x: tip.x - dx * SHAFT,
        y: tip.y - dy * SHAFT,
    };
    let slip = Rect {
        x: tail.x - w / 2.0 - dx * (GAP + w / 2.0),
        y: tail.y - h / 2.0 - dy * (GAP + h / 2.0),
        w,
        h,
    };
    // Two things below the same list need only one hint.
    if taken.iter().any(|t| coords::same_place(*t, slip)) {
        return None;
    }
    Some(Plan {
        strokes: ink::arrow(tail, tip, hand).into(),
        slip: Some(slip),
        end: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Ref;
    use objc2_quartz_core::CAMediaTiming;

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1200.0,
        h: 800.0,
    };

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    fn mark(id: u32, shape: Shape, at: Anchor, sight: Sight) -> Placed {
        Placed {
            mark: Mark {
                id,
                at,
                shape,
                note: "Old mail is here".into(),
                number: None,
                is_step: false,
            },
            sight,
            to: None,
            view: rect(100.0, 100.0, 600.0, 400.0),
            is_ticked: false,
            is_still: false,
        }
    }

    fn on(id: u32, shape: Shape, frame: Rect) -> Placed {
        mark(id, shape, Anchor::Element(Ref(id)), Sight::At(frame))
    }

    const SLIP: Option<(f64, f64)> = Some((150.0, 36.0));

    #[test]
    fn a_loop_near_the_edge_of_the_display_becomes_an_underline() {
        let lines = |frame| {
            plan(&on(1, Shape::Circle, frame), SLIP, &[], SCREEN)
                .unwrap()
                .strokes
        };
        let free = lines(rect(400.0, 300.0, 80.0, 28.0));
        assert!(free[0].line.iter().any(|p| p.y < 300.0));
        let title = rect(108.0, 2.0, 44.0, 22.0);
        assert!(
            lines(title)[0].line.iter().all(|p| p.y > 22.0),
            "below the title"
        );
    }

    #[test]
    fn an_arrow_ends_at_the_thing_and_begins_at_its_words() {
        for (x, y) in [
            (20.0, 20.0),
            (1160.0, 20.0),
            (20.0, 760.0),
            (1160.0, 760.0),
            (600.0, 400.0),
        ] {
            let thing = rect(x, y, 20.0, 20.0);
            let p = plan(&on(1, Shape::Arrow, thing), SLIP, &[thing], SCREEN).unwrap();
            let slip = p.slip.unwrap();
            assert_eq!(coords::intersect(slip, SCREEN), Some(slip), "{thing:?}");
            assert_eq!(coords::intersect(slip, thing), None, "{thing:?}");
            let shaft = &p.strokes[0].line;
            let near = |p: Point, r: Rect| ink::grown(r, 6.0).contains(p);
            assert!(
                near(shaft[shaft.len() - 1], thing) && near(shaft[0], slip),
                "{thing:?}"
            );
        }
    }

    #[test]
    fn a_way_is_a_loop_and_an_arrow_from_edge_to_edge() {
        let (file, folder) = (
            rect(100.0, 100.0, 80.0, 60.0),
            rect(600.0, 120.0, 90.0, 70.0),
        );
        let mut way = mark(
            1,
            Shape::Circle,
            Anchor::Way(Ref(1), Ref(2)),
            Sight::At(file),
        );
        way.to = Some(folder);
        let p = plan(&way, SLIP, &[file, folder], SCREEN).unwrap();
        assert_eq!(p.strokes.len(), 3);
        let shaft = &p.strokes[1].line;
        assert!(!file.contains(shaft[0]) && !folder.contains(shaft[shaft.len() - 1]));
        assert!(ink::grown(folder, 6.0).contains(shaft[shaft.len() - 1]));
        let slip = p.slip.unwrap();
        assert_eq!(coords::intersect(slip, folder), None);
        assert!(shaft.iter().all(|p| !slip.contains(*p)), "{slip:?}");
        // Side by side there is no room for a shaft, so it goes into the middle.
        let (_, end) = between(file, rect(190.0, 100.0, 80.0, 60.0));
        assert_eq!(end, Point { x: 230.0, y: 130.0 });
        // One on top of the other breaks nothing.
        let (a, b) = between(file, file);
        assert!([a.x, a.y, b.x, b.y].iter().all(|v| v.is_finite()));
    }

    #[test]
    fn what_is_scrolled_away_has_a_hint_at_that_edge() {
        let view = rect(100.0, 100.0, 600.0, 400.0);
        for (way, near) in [
            (Direction::Down, Point { x: 400.0, y: 486.0 }),
            (Direction::Up, Point { x: 400.0, y: 114.0 }),
            (Direction::Left, Point { x: 114.0, y: 300.0 }),
            (Direction::Right, Point { x: 686.0, y: 300.0 }),
        ] {
            let p = mark(
                1,
                Shape::Circle,
                Anchor::Element(Ref(1)),
                Sight::Beyond(way),
            );
            let first = plan(&p, SLIP, &[], SCREEN).unwrap();
            let tip = *first.strokes[0].line.last().unwrap();
            assert!(
                (tip.x - near.x).hypot(tip.y - near.y) < 0.5,
                "{way:?} {tip:?}"
            );
            let slip = first.slip.unwrap();
            assert_eq!(coords::intersect(slip, view), Some(slip));
            assert!(
                plan(&p, SLIP, &[slip], SCREEN).is_none(),
                "one hint is enough"
            );
        }
    }

    #[test]
    fn keys_have_their_slip_at_the_foot_of_the_window() {
        let window = rect(100.0, 100.0, 600.0, 900.0);
        let p = plan(
            &mark(1, Shape::Number, Anchor::Window, Sight::At(window)),
            SLIP,
            &[],
            SCREEN,
        )
        .unwrap();
        assert!(p.strokes.is_empty());
        assert_eq!(
            p.slip.unwrap(),
            rect(325.0, 740.0, 150.0, 36.0),
            "the part on the display"
        );
    }

    fn around(words: &Words) -> Around<'_> {
        Around {
            words,
            scale: 1.0,
            screen: SCREEN,
            avoid: &[],
            reduce_motion: false,
        }
    }

    #[test]
    fn lines_are_drawn_once_and_then_only_move() {
        let words = Words::new(b"", 1.0);
        let around = around(&words);
        let mut sheet = Sheet::new(CALayer::new());
        let frame = rect(400.0, 300.0, 80.0, 28.0);
        let marks = [
            on(1, Shape::Circle, frame),
            on(2, Shape::Underline, rect(400.0, 400.0, 80.0, 20.0)),
        ];
        let pens = sheet.show(&marks, &around, &|_| 0.2);
        assert_eq!(pens.len(), 2);
        assert_eq!((pens[0].delay, pens[0].seconds), (0.2, LINE));
        assert!(
            (pens[1].delay - (0.2 + LINE)).abs() < 1e-9,
            "one after the other"
        );
        let layer = sheet.shown[&1].layer.clone();

        let moved = rect(430.0, 280.0, 80.0, 28.0);
        let marks = [on(1, Shape::Circle, moved)];
        assert!(sheet.show(&marks, &around, &|_| 0.0).is_empty());
        assert_eq!(sheet.shown[&1].layer, layer, "the same layers");
        assert_eq!(layer.position(), CGPoint::new(430.0, 280.0));
        assert!(!sheet.has(2) && sheet.leaving.len() == 1);

        let larger = [on(1, Shape::Circle, rect(430.0, 280.0, 120.0, 28.0))];
        assert!(
            sheet.show(&larger, &around, &|_| 0.0).is_empty(),
            "not drawn again by hand"
        );
        assert_ne!(sheet.shown[&1].layer, layer);
        let last = sheet.shown[&1].layer.clone();
        sheet.clear();
        assert!(sheet.is_empty() && last.superlayer().is_none());
    }

    #[test]
    fn from_a_menu_to_its_item_the_line_is_drawn_again() {
        let words = Words::new(b"", 1.0);
        let around = around(&words);
        let mut sheet = Sheet::new(CALayer::new());
        let app = contract::AppInfo {
            bundle_id: "com.apple.Notes".into(),
            name: "Notes".into(),
            pid: 1,
        };
        let path = vec!["File".into(), "Print…".into()];
        let way = Anchor::Menu { app, path };
        let at = |frame| mark(1, Shape::Circle, way.clone(), Sight::At(frame));
        let title = at(rect(108.0, 2.0, 44.0, 22.0));
        let item = at(rect(110.0, 180.0, 220.0, 24.0));
        for (place, lines) in [(&title, 1), (&title, 0), (&item, 1), (&item, 0)] {
            let pens = sheet.show(std::slice::from_ref(place), &around, &|_| 0.0);
            assert_eq!(pens.len(), lines);
        }
    }

    #[test]
    fn many_lines_take_no_longer_than_a_moment() {
        let words = Words::new(b"", 1.0);
        let mut sheet = Sheet::new(CALayer::new());
        let marks: Vec<_> = (0..12)
            .map(|i| {
                on(
                    i,
                    Shape::Number,
                    rect(100.0, 40.0 + 60.0 * f64::from(i), 60.0, 20.0),
                )
            })
            .collect();
        let pens = sheet.show(&marks, &around(&words), &|_| 0.0);
        let end = pens.last().map(|p| p.delay + p.seconds).unwrap();
        assert!((end - ALL_LINES).abs() < 1e-9);
    }

    #[test]
    fn a_covered_mark_comes_back_as_it_was_and_the_mitt_does_not_rest_on_it() {
        let words = Words::new(b"", 1.0);
        let around = around(&words);
        let mut sheet = Sheet::new(CALayer::new());
        let frame = rect(400.0, 300.0, 80.0, 28.0);
        sheet.show(&[on(1, Shape::Circle, frame)], &around, &|_| 0.0);
        let layer = sheet.shown[&1].layer.clone();
        assert!(sheet.rest_at(1).is_some());
        let hidden = mark(1, Shape::Circle, Anchor::Element(Ref(1)), Sight::Hidden);
        sheet.show(std::slice::from_ref(&hidden), &around, &|_| 0.0);
        assert_eq!((layer.opacity(), sheet.rest_at(1)), (0.0, None));
        assert!(
            sheet
                .show(&[on(1, Shape::Circle, frame)], &around, &|_| 0.0)
                .is_empty()
        );
        assert_eq!((layer.opacity(), &sheet.shown[&1].layer), (1.0, &layer));
    }

    #[test]
    fn a_slip_looks_for_a_new_place_only_when_all_is_still() {
        let words = Words::new(b"", 1.0);
        let around = around(&words);
        let mut sheet = Sheet::new(CALayer::new());
        sheet.show(
            &[on(1, Shape::Circle, rect(400.0, 300.0, 80.0, 28.0))],
            &around,
            &|_| 0.0,
        );
        let at_edge = rect(1100.0, 300.0, 80.0, 28.0);
        let inside = |s: &Sheet| {
            let slip = s.shown[&1].slip_on_display().unwrap();
            coords::intersect(slip, SCREEN) == Some(slip)
        };
        sheet.show(&[on(1, Shape::Circle, at_edge)], &around, &|_| 0.0);
        assert!(!inside(&sheet), "it goes along while the window moves");
        let mut still = on(1, Shape::Circle, at_edge);
        still.is_still = true;
        sheet.show(&[still], &around, &|_| 0.0);
        assert!(inside(&sheet));
    }

    #[test]
    fn a_step_that_is_done_turns_fern_and_goes() {
        let words = Words::new(b"", 1.0);
        let around = around(&words);
        let mut sheet = Sheet::new(CALayer::new());
        let mut step = on(1, Shape::Circle, rect(400.0, 300.0, 80.0, 28.0));
        step.mark.number = Some(1);
        step.mark.is_step = true;
        sheet.show(std::slice::from_ref(&step), &around, &|_| 0.0);
        let layer = sheet.shown[&1].layer.clone();
        // Its time stands still, or on a busy Mac the animation could be over before it is looked for.
        layer.setSpeed(0.0);
        step.is_ticked = true;
        sheet.show(std::slice::from_ref(&step), &around, &|_| 0.0);
        assert!(sheet.shown[&1].is_ticked);
        assert_eq!(layer.opacity(), 0.0, "after the animation");
        assert!(
            layer
                .animationKeys()
                .is_some_and(|keys| keys.iter().any(|k| k.to_string() == "opacity"))
        );
        assert_eq!(sheet.shown[&1].layer, layer);
    }
}
