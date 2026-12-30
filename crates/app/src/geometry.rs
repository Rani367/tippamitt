//! Where the hollow hangs. Pure arithmetic on AppKit screen coordinates: points, origin at the bottom left of
//! the primary display, y upwards.

use crate::types::Notch;
use contract::Point;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Area {
    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn top(&self) -> f64 {
        self.y + self.h
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.top()).contains(&y)
    }
}

/// The panel for the hollow. It never changes while it is on screen, so it is as wide as the widest card with the largest
/// text, and as high as the longest card, or as the display. It is clear, and clicks go through wherever it is empty.
pub const PANEL: (f64, f64) = (720.0, 1200.0);

/// Whether the hollow is no bigger than the notch, or than nothing where there is no notch.
pub fn is_closed((width, height): (f64, f64), notch: Option<Notch>) -> bool {
    let limit = notch.map_or(1.0, |n| n.height.ceil().max(1.0));
    height <= limit || width < 1.0
}

/// What AppKit says about one display.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Display {
    pub id: u32,
    pub frame: Area,
    /// Pixels per point.
    pub scale: f64,
    /// `safeAreaInsets.top`: the height of the notch, or 0.
    pub inset_top: f64,
    /// The parts of the menu bar beside the notch.
    pub beside_left: Option<Area>,
    pub beside_right: Option<Area>,
    /// The display of the window that has the keyboard.
    pub has_keyboard: bool,
}

impl Display {
    /// The gap between the two usable parts of the menu bar, as (left edge, width).
    fn gap(&self) -> Option<(f64, f64)> {
        let (left, right) = (self.beside_left?, self.beside_right?);
        let width = right.x - left.right();
        (self.inset_top > 0.0 && width > 0.0).then_some((left.right(), width))
    }

    pub fn notch(&self) -> Option<Notch> {
        self.gap().map(|(_, width)| Notch {
            width,
            height: self.inset_top,
        })
    }

    /// The hollow hangs from the middle of the notch, or from the middle of the top edge.
    fn middle(&self) -> f64 {
        self.gap()
            .map_or(self.frame.x + self.frame.w / 2.0, |(x, width)| {
                x + width / 2.0
            })
    }

    /// The way home on this display from a window whose page lies there.
    pub fn way(&self, page: Area) -> Way {
        let Notch { width, height } = self.notch().unwrap_or(NO_NOTCH);
        Way {
            width: self.frame.w,
            height: self.frame.h,
            window: Corner {
                x: page.x - self.frame.x,
                y: self.frame.top() - page.top(),
                width: page.w,
            },
            notch: Home {
                x: self.middle() - self.frame.x,
                width,
                height,
            },
        }
    }

    fn whole_pixels(&self, value: f64) -> f64 {
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        (value * scale).round() / scale
    }

    /// The window for a hollow of this size. `None` means there is nothing to show.
    pub fn hang(&self, width: f64, height: f64) -> Option<Area> {
        if !(width.is_finite() && height.is_finite() && width >= 1.0 && height >= 1.0) {
            return None;
        }
        let w = self.whole_pixels(width).min(self.frame.w);
        let h = self.whole_pixels(height).min(self.frame.h);
        let x = self
            .whole_pixels(self.middle() - w / 2.0)
            .clamp(self.frame.x, self.frame.right() - w);
        Some(Area {
            x,
            y: self.frame.top() - h,
            w,
            h,
        })
    }
}

/// What Tip needs to know about the display on his flight, `Way` in `ui/src/flight/flight.ts`. From its upper left corner,
/// y downwards.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Way {
    pub width: f64,
    pub height: f64,
    /// The upper left corner of the window that he comes from, and how wide it is.
    pub window: Corner,
    pub notch: Home,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Corner {
    pub x: f64,
    pub y: f64,
    pub width: f64,
}
/// The middle of the notch, or of the place where the hollow hangs without one, and its size.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Home {
    pub x: f64,
    pub width: f64,
    pub height: f64,
}
/// The hollow while it is closed on a display without a notch, as in `ui/src/companion/companion.ts`.
const NO_NOTCH: Notch = Notch {
    width: 150.0,
    height: 0.0,
};

/// The display where the person is working, or else the one with the notch, or else the first.
pub fn choose(displays: &[Display]) -> Option<&Display> {
    displays
        .iter()
        .find(|d| d.has_keyboard)
        .or_else(|| displays.iter().find(|d| d.notch().is_some()))
        .or(displays.first())
}

/// Whether a point, seen from the upper left corner of this display, is on another one.
pub fn is_elsewhere(displays: &[Display], here: &Display, x: f64, y: f64) -> bool {
    let (x, y) = (here.frame.x + x, here.frame.top() - y);
    !here.frame.contains(x, y) && displays.iter().any(|d| d.frame.contains(x, y))
}

/// The part of the panel that the hollow fills. It hangs from the middle of the upper edge.
pub fn hollow(panel: &Area, (w, h): (f64, f64)) -> Area {
    Area {
        x: panel.x + (panel.w - w) / 2.0,
        y: panel.top() - h,
        w,
        h,
    }
}

/// Whether a point about to be clicked lies under the window. Agent points have their origin at the top left
/// of the primary display, y downwards.
pub fn covers(window: &Area, primary_height: f64, at: Point) -> bool {
    window.contains(at.x, primary_height - at.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 14-inch MacBook Pro at its default scale. The menu bar parts are as AppKit reports them.
    fn built_in() -> Display {
        Display {
            id: 1,
            frame: Area {
                x: 0.0,
                y: 0.0,
                w: 1512.0,
                h: 982.0,
            },
            scale: 2.0,
            inset_top: 32.0,
            beside_left: Some(Area {
                x: 0.0,
                y: 950.0,
                w: 663.5,
                h: 32.0,
            }),
            beside_right: Some(Area {
                x: 848.5,
                y: 950.0,
                w: 663.5,
                h: 32.0,
            }),
            has_keyboard: false,
        }
    }

    /// A display to the left and higher up, without a notch.
    fn external() -> Display {
        Display {
            id: 2,
            frame: Area {
                x: -2560.0,
                y: 300.0,
                w: 2560.0,
                h: 1440.0,
            },
            scale: 1.0,
            ..Display::default()
        }
    }

    #[test]
    fn the_hollow_is_centred_on_the_notch_and_touches_the_top_edge() {
        let screen = built_in();
        assert_eq!(
            screen.notch(),
            Some(Notch {
                width: 185.0,
                height: 32.0
            })
        );
        let area = screen.hang(420.0, 160.0).unwrap();
        assert_eq!(
            area,
            Area {
                x: 546.0,
                y: 822.0,
                w: 420.0,
                h: 160.0
            }
        );
        assert_eq!(area.top(), screen.frame.top());
        assert_eq!(area.x + area.w / 2.0, 663.5 + 185.0 / 2.0);
    }

    #[test]
    fn a_notch_that_is_not_in_the_middle_is_still_followed() {
        let mut screen = built_in();
        screen.beside_left = Some(Area {
            x: 0.0,
            y: 950.0,
            w: 600.0,
            h: 32.0,
        });
        screen.beside_right = Some(Area {
            x: 780.0,
            y: 950.0,
            w: 732.0,
            h: 32.0,
        });
        let area = screen.hang(300.0, 100.0).unwrap();
        assert_eq!(area.x + area.w / 2.0, 690.0);
    }

    #[test]
    fn without_a_notch_it_hangs_from_the_top_edge() {
        let screen = external();
        assert_eq!(screen.notch(), None);
        assert_eq!(
            screen.hang(400.0, 120.0),
            Some(Area {
                x: -1480.0,
                y: 1620.0,
                w: 400.0,
                h: 120.0
            })
        );
    }

    #[test]
    fn half_known_notches_count_as_none() {
        let inset_only = Display {
            beside_left: None,
            beside_right: None,
            ..built_in()
        };
        assert_eq!(inset_only.notch(), None);
        assert!(inset_only.hang(200.0, 50.0).is_some());
        let no_inset = Display {
            inset_top: 0.0,
            ..built_in()
        };
        assert_eq!(no_inset.notch(), None);
    }

    #[test]
    fn it_never_leaves_its_display() {
        for screen in [built_in(), external()] {
            let area = screen.hang(9_000.0, 9_000.0).unwrap();
            assert_eq!(area, screen.frame);
        }
        let mut edge = built_in();
        edge.beside_left = Some(Area {
            x: 0.0,
            y: 950.0,
            w: 10.0,
            h: 32.0,
        });
        edge.beside_right = Some(Area {
            x: 100.0,
            y: 950.0,
            w: 1412.0,
            h: 32.0,
        });
        assert_eq!(edge.hang(400.0, 100.0).unwrap().x, 0.0);
    }

    #[test]
    fn edges_land_on_whole_pixels() {
        let one = external().hang(401.4, 99.6).unwrap();
        assert_eq!((one.x.fract(), one.w, one.h), (0.0, 401.0, 100.0));
        let two = built_in().hang(301.3, 99.75).unwrap();
        assert_eq!(
            (
                (two.x * 2.0).fract(),
                (two.w * 2.0).fract(),
                (two.y * 2.0).fract()
            ),
            (0.0, 0.0, 0.0)
        );
    }

    #[test]
    fn nonsense_sizes_show_nothing() {
        for (w, h) in [
            (0.0, 0.0),
            (0.0, 40.0),
            (-5.0, 40.0),
            (f64::NAN, 40.0),
            (40.0, f64::INFINITY),
        ] {
            assert_eq!(built_in().hang(w, h), None);
        }
    }

    #[test]
    fn it_opens_where_the_person_is_working() {
        let on = |id: u32, displays: &[Display]| assert_eq!(choose(displays).unwrap().id, id);
        on(
            2,
            &[
                built_in(),
                Display {
                    has_keyboard: true,
                    ..external()
                },
            ],
        );
        on(1, &[external(), built_in()]);
        on(2, &[external()]);
        assert_eq!(choose(&[]), None);
    }

    #[test]
    fn the_panel_holds_every_card_and_stays_on_its_display() {
        // The widest card is 440 points, at one and a half times the size, with the shadow on both sides.
        assert!(PANEL.0 >= 440.0 * 1.5 + 60.0);
        let small = built_in().hang(PANEL.0, PANEL.1).unwrap();
        assert_eq!((small.y, small.h, small.w), (0.0, 982.0, 720.0));
        let large = external().hang(PANEL.0, PANEL.1).unwrap();
        assert_eq!((large.top(), large.h), (1740.0, 1200.0));
    }

    #[test]
    fn only_the_hollow_takes_the_mouse() {
        let screen = built_in();
        let panel = screen.hang(PANEL.0, PANEL.1).unwrap();
        // The strip while he works, and the longest that he shows.
        for (w, h) in [(301.0, 62.0), (440.0, 480.0)] {
            let hole = hollow(&panel, (w, h));
            assert_eq!(hole.top(), screen.frame.top());
            assert!(hole.contains(756.0 - w / 2.0 + 1.0, 982.0 - h + 1.0));
            // Right below it, and the menus and status items right beside it.
            for (x, y) in [
                (756.0, 982.0 - h - 1.0),
                (756.0 - w / 2.0 - 1.0, 970.0),
                (756.0 + w / 2.0 + 1.0, 970.0),
            ] {
                assert!(panel.contains(x, y) && !hole.contains(x, y));
            }
        }
    }

    #[test]
    fn the_way_home_is_measured_from_the_corner_of_the_display() {
        let window = Area {
            x: 216.0,
            y: 131.0,
            w: 1080.0,
            h: 720.0,
        };
        let way = built_in().way(window);
        assert_eq!((way.width, way.height), (1512.0, 982.0));
        assert_eq!(
            way.window,
            Corner {
                x: 216.0,
                y: 131.0,
                width: 1080.0
            }
        );
        assert_eq!(
            way.notch,
            Home {
                x: 756.0,
                width: 185.0,
                height: 32.0
            }
        );
        // Another display, further left and higher up, and a window that hangs over its left edge.
        let way = external().way(Area {
            x: -2600.0,
            y: 900.0,
            ..window
        });
        assert_eq!(
            way.window,
            Corner {
                x: -40.0,
                y: 120.0,
                width: 1080.0
            }
        );
        assert_eq!((way.notch.x, way.notch.height), (1280.0, 0.0));
        // Whoever is out of sight below the edge is still on his display, and whoever is on the other one is not.
        let both = [built_in(), external()];
        assert!(!is_elsewhere(&both, &built_in(), 900.0, 500.0));
        assert!(!is_elsewhere(&both, &built_in(), 900.0, 1100.0));
        assert!(is_elsewhere(&both, &built_in(), -300.0, 500.0));
    }

    #[test]
    fn a_hollow_as_big_as_the_notch_is_closed() {
        let notch = built_in().notch();
        assert!(is_closed((185.0, 32.0), notch) && is_closed((150.0, 1.0), None));
        assert!(!is_closed((301.0, 62.0), notch) && !is_closed((300.0, 34.0), None));
    }

    #[test]
    fn clicks_under_the_window_are_noticed() {
        let window = built_in().hang(400.0, 100.0).unwrap();
        assert!(covers(&window, 982.0, Point { x: 756.0, y: 50.0 }));
        assert!(!covers(&window, 982.0, Point { x: 756.0, y: 140.0 }));
        assert!(!covers(&window, 982.0, Point { x: 100.0, y: 50.0 }));
        let far = external().hang(400.0, 100.0).unwrap();
        assert!(covers(
            &far,
            982.0,
            Point {
                x: -1280.0,
                y: -750.0
            }
        ));
    }
}
