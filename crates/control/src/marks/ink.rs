//! Lines as a hand would draw them: never quite closed, never quite even, thicker where the pen presses. Pure geometry.

use contract::{Point, Rect};
use std::f64::consts::{PI, TAU};

pub fn grown(r: Rect, by: f64) -> Rect {
    Rect {
        x: r.x - by,
        y: r.y - by,
        w: r.w + 2.0 * by,
        h: r.h + 2.0 * by,
    }
}

/// The same number for the same mark, so that a line does not change its shape while it follows its window.
#[derive(Clone, Copy)]
pub struct Wobble(u64);
impl Wobble {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    /// From -1 to 1.
    pub fn swing(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

/// One movement of the pen: where it goes, and half the width of the line at each place.
#[derive(Clone, Debug)]
pub struct Stroke {
    pub line: Vec<Point>,
    pub half: Vec<f64>,
}

/// Half of the line at its thickest, in points.
const HALF: f64 = 2.5;

/// Soft at both ends. `lift` is how thin the line is where the pen leaves.
fn pressure(t: f64, lift: f64) -> f64 {
    let ramp = |x: f64| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let start = 0.62 + 0.38 * ramp(t / 0.16);
    let end = lift + (1.0 - lift) * ramp((1.0 - t) / 0.30);
    HALF * start.min(end) * (1.0 + 0.07 * (t * 9.0).sin())
}

fn stroke(points: Vec<Point>, lift: f64) -> Stroke {
    let n = points.len() as f64 - 1.0;
    let half = (0..points.len())
        .map(|i| pressure(i as f64 / n, lift))
        .collect();
    Stroke { line: points, half }
}

/// A loop around something. Wide things get a flat loop, so that it does not run over their neighbours.
pub fn circle(around: Rect, hand: &mut Wobble) -> Stroke {
    // Rows of a list lie close together, so there is less room above and below than at the sides.
    let pad = |side: f64, least: f64| (side * 0.16).clamp(least, 14.0);
    let (px, py) = (pad(around.w.min(2.0 * around.h), 7.0), pad(around.h, 5.0));
    let r = Rect {
        x: around.x - px,
        y: around.y - py,
        w: around.w + 2.0 * px,
        h: around.h + 2.0 * py,
    };
    let c = r.center();
    // A little more room still, because a hand swings out.
    let (a, b) = (r.w / 2.0 + 3.0, r.h / 2.0 + 2.0);
    // The roundest loop that leaves the corners alone. 2 is an ellipse, and from 10 on only the corners are round.
    let corner =
        |n: f64| ((around.w / 2.0 + 0.5) / a).powf(n) + ((around.h / 2.0 + 0.5) / b).powf(n);
    let square = (0..=60)
        .map(|i| 2.0 + f64::from(i) * 0.2)
        .find(|n| corner(*n) <= 1.0)
        .unwrap_or(14.0);
    let size = a.min(b);
    let (p1, p2, w1, w2) = (
        hand.swing() * 3.0,
        hand.swing() * 3.0,
        0.5 + hand.swing().abs() * 0.5,
        0.4 + hand.swing().abs() * 0.4,
    );
    // Begins and ends at the lower right, where the mitt is out of the way when it stops.
    let from = (24.0 + hand.swing() * 5.0f64).to_radians();
    // The ends run beside each other for a finger's width, however long the loop is.
    let sweep =
        (360.0 + 44.0 * (110.0 / (a + b)).clamp(0.45, 1.0) + hand.swing() * 4.0f64).to_radians();
    let give = (size * 0.04).clamp(0.7, 2.6);
    // How far the two ends stand off. They cross on the way, as in any loop drawn in one go.
    let cross = (size * 0.30).clamp(6.0, 10.0);
    let tilt = hand.swing() * (2.0 / a.max(b)).min(0.02);
    let n = ((a + b) * 3.4).clamp(200.0, 2400.0) as usize;
    let points = (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let angle = from + sweep * t;
            let (s, k) = angle.sin_cos();
            let e = 2.0 / square;
            let start = (1.0 - t / 0.15).max(0.0).powf(1.6);
            let last = 1.3 * (1.0 - TAU / sweep);
            let end = ((t - 1.0 + last) / last).max(0.0).powf(1.5);
            let out = cross * (0.62 * start + end)
                + give * (w1 * (2.0 * angle + p1).sin() + w2 * (3.0 * angle + p2).sin());
            let x = (a + out) * k.signum() * k.abs().powf(e);
            let y = (b + out) * s.signum() * s.abs().powf(e);
            Point {
                x: c.x + x - y * tilt,
                y: c.y + y + x * tilt,
            }
        })
        .collect();
    let mut s = stroke(even(points, 2.5), 0.34);
    s.smooth();
    s
}

/// Below something, a little bowed, and longer than it is.
pub fn underline(below: Rect, hand: &mut Wobble) -> Stroke {
    let (x0, x1) = (below.x - 5.0, below.x + below.w + 7.0);
    let y = below.y + below.h + 3.5;
    let bow = (below.w * 0.012).clamp(1.2, 4.0) * if hand.swing() > 0.0 { 1.0 } else { -1.0 };
    let (rise, phase) = (hand.swing() * 1.6 - 0.8, hand.swing() * 3.0);
    let n = (((x1 - x0) / 3.0) as usize).max(24);
    let points = (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            Point {
                x: x0 + (x1 - x0) * t,
                y: y + bow * (PI * t).sin() + rise * t + 0.7 * (t * 7.0 + phase).sin(),
            }
        })
        .collect();
    let mut s = stroke(points, 0.30);
    // Thinner than a loop, because the next line of text is close.
    s.half.iter_mut().for_each(|h| *h *= 0.84);
    s
}

/// A bent shaft, and a head in a second movement.
pub fn arrow(from: Point, to: Point, hand: &mut Wobble) -> [Stroke; 2] {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let far = dx.hypot(dy).max(1.0);
    // Bends upwards, as Tip glides.
    let side = if dx >= 0.0 { 1.0 } else { -1.0 };
    let bend = (far * (0.20 + 0.03 * hand.swing())).min(46.0) * side;
    let over = Point {
        x: (from.x + to.x) / 2.0 + dy / far * bend,
        y: (from.y + to.y) / 2.0 - dx / far * bend,
    };
    let n = ((far / 2.5) as usize).max(24);
    let at = |t: f64| {
        let u = 1.0 - t;
        Point {
            x: u * u * from.x + 2.0 * u * t * over.x + t * t * to.x,
            y: u * u * from.y + 2.0 * u * t * over.y + t * t * to.y,
        }
    };
    let shaft = stroke((0..=n).map(|i| at(i as f64 / n as f64)).collect(), 0.8);
    let back = (to.y - over.y).atan2(to.x - over.x) + PI;
    let long = (far * 0.26).clamp(15.0, 22.0);
    let barb = |angle: f64, k: f64| Point {
        x: to.x + (back + angle).cos() * long * k,
        y: to.y + (back + angle).sin() * long * k,
    };
    let (a, b) = (
        barb(0.62 + 0.05 * hand.swing(), 1.0),
        barb(-0.56 + 0.05 * hand.swing(), 0.94),
    );
    let m = 12;
    let mix = |p: Point, q: Point, t: f64| Point {
        x: p.x + (q.x - p.x) * t,
        y: p.y + (q.y - p.y) * t,
    };
    let mut head: Vec<Point> = (0..=m).map(|i| mix(a, to, i as f64 / m as f64)).collect();
    head.extend((1..=m).map(|i| mix(to, b, i as f64 / m as f64)));
    [shaft, stroke(head, 0.55)]
}

/// A tick, for what the person has done.
pub fn tick(at: Point, size: f64) -> Stroke {
    let p = |x: f64, y: f64| Point {
        x: at.x + x * size,
        y: at.y + y * size,
    };
    let (a, b, c) = (p(-0.42, 0.04), p(-0.12, 0.36), p(0.48, -0.40));
    let mut points: Vec<Point> = (0..=10)
        .map(|i| {
            let t = i as f64 / 10.0;
            Point {
                x: a.x + (b.x - a.x) * t,
                y: a.y + (b.y - a.y) * t + (t * PI).sin() * size * 0.02,
            }
        })
        .collect();
    points.extend((1..=18).map(|i| {
        let t = i as f64 / 18.0;
        Point {
            x: b.x + (c.x - b.x) * t,
            y: b.y + (c.y - b.y) * t - (t * PI).sin() * size * 0.05,
        }
    }));
    stroke(points, 0.6)
}

/// Points at equal distances, so that neither the width nor the pen's speed depends on the formula behind them.
fn even(points: Vec<Point>, gap: f64) -> Vec<Point> {
    let mut out = vec![points[0]];
    let mut left = gap;
    for w in points.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut d = (b.x - a.x).hypot(b.y - a.y);
        while d >= left {
            a = Point {
                x: a.x + (b.x - a.x) * left / d,
                y: a.y + (b.y - a.y) * left / d,
            };
            out.push(a);
            d -= left;
            left = gap;
        }
        left -= d;
    }
    out
}

/// Everything that the lines touch.
pub fn bounds(strokes: &[Stroke]) -> Option<Rect> {
    let points: Vec<Point> = strokes.iter().flat_map(|s| s.line.clone()).collect();
    around(&points)
}

/// The room that a line through these points takes.
pub fn around(points: &[Point]) -> Option<Rect> {
    let first = points.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for p in points {
        (x0, y0) = (x0.min(p.x), y0.min(p.y));
        (x1, y1) = (x1.max(p.x), y1.max(p.y));
    }
    let tight = Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    };
    Some(grown(tight, HALF))
}

impl Stroke {
    fn smooth(&mut self) {
        for _ in 0..3 {
            let l = self.line.clone();
            for i in 1..l.len() - 1 {
                self.line[i] = Point {
                    x: (l[i - 1].x + 2.0 * l[i].x + l[i + 1].x) / 4.0,
                    y: (l[i - 1].y + 2.0 * l[i].y + l[i + 1].y) / 4.0,
                };
            }
        }
    }
    pub fn moved(&mut self, x: f64, y: f64) {
        for p in &mut self.line {
            (p.x, p.y) = (p.x + x, p.y + y);
        }
    }

    pub fn length(&self) -> f64 {
        self.line
            .windows(2)
            .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
            .sum()
    }
    /// The edge of the inked line, `more` points fatter. Filled with the non-zero rule.
    pub fn outline(&self, more: f64) -> Vec<Point> {
        let n = self.line.len();
        let normal = |i: usize| {
            let (a, b) = (
                self.line[i.saturating_sub(1)],
                self.line[(i + 1).min(n - 1)],
            );
            let (x, y) = (b.x - a.x, b.y - a.y);
            let l = x.hypot(y).max(1e-6);
            (-y / l, x / l)
        };
        let side = |i: usize, s: f64| {
            let (nx, ny) = normal(i);
            let h = (self.half[i] + more) * s;
            Point {
                x: self.line[i].x + nx * h,
                y: self.line[i].y + ny * h,
            }
        };
        let cap = |i: usize, from: f64| {
            let (nx, ny) = normal(i);
            let base = ny.atan2(nx) + from;
            let (c, h) = (self.line[i], self.half[i] + more);
            (1..8).map(move |k| {
                let a = base - PI * k as f64 / 8.0;
                Point {
                    x: c.x + a.cos() * h,
                    y: c.y + a.sin() * h,
                }
            })
        };
        let mut out: Vec<Point> = (0..n).map(|i| side(i, 1.0)).collect();
        out.extend(cap(n - 1, 0.0));
        out.extend((0..n).rev().map(|i| side(i, -1.0)));
        out.extend(cap(0, PI));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SIZES: [(f64, f64); 7] = [
        (16.0, 16.0),
        (22.0, 22.0),
        (84.0, 28.0),
        (130.0, 26.0),
        (396.0, 34.0),
        (60.0, 300.0),
        (700.0, 420.0),
    ];

    #[test]
    fn a_loop_goes_around_and_stays_close() {
        for seed in 0..200 {
            for (w, h) in SIZES {
                let r = Rect {
                    x: 100.0,
                    y: 100.0,
                    w,
                    h,
                };
                for p in circle(r, &mut Wobble::new(seed)).line {
                    // It may graze a corner, where nothing is written.
                    let deep = (p.x - r.x)
                        .min(r.x + r.w - p.x)
                        .min(p.y - r.y)
                        .min(r.y + r.h - p.y);
                    assert!(
                        deep < 4.0,
                        "{w} x {h}, {seed}: the line is {deep:.1} points into the thing at {p:?}"
                    );
                    let far = (r.x - p.x)
                        .max(p.x - r.x - r.w)
                        .max(r.y - p.y)
                        .max(p.y - r.y - r.h);
                    assert!(far < 34.0, "{w} x {h}, {seed}: {far:.1} points away");
                }
            }
        }
    }
    #[test]
    fn the_same_mark_is_always_drawn_the_same_and_two_marks_are_not() {
        let r = Rect {
            x: 0.0,
            y: 0.0,
            w: 84.0,
            h: 28.0,
        };
        assert_eq!(
            circle(r, &mut Wobble::new(3)).line,
            circle(r, &mut Wobble::new(3)).line
        );
        assert_ne!(
            circle(r, &mut Wobble::new(3)).line,
            circle(r, &mut Wobble::new(4)).line
        );
    }
    #[test]
    fn nothing_breaks_for_what_has_no_size() {
        for (w, h) in [(0.0, 0.0), (0.5, 400.0), (3000.0, 1.0)] {
            let r = Rect {
                x: 5.0,
                y: 5.0,
                w,
                h,
            };
            for s in [
                circle(r, &mut Wobble::new(1)),
                underline(r, &mut Wobble::new(1)),
            ] {
                assert!(
                    s.outline(1.5)
                        .iter()
                        .all(|p| p.x.is_finite() && p.y.is_finite())
                );
            }
        }
        let p = Point { x: 5.0, y: 5.0 };
        assert!(
            arrow(p, p, &mut Wobble::new(1))
                .iter()
                .all(|s| s.outline(1.5).iter().all(|p| p.x.is_finite()))
        );
    }
}
