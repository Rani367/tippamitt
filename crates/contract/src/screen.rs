//! What the agent can perceive.

use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// CoreGraphics global points: origin at the top-left of the main display, y pointing down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn center(&self) -> Point {
        Point {
            x: self.x + self.w / 2.0,
            y: self.y + self.h / 2.0,
        }
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }
}

/// Session-unique element reference, printed `r12`. Never reused and never redirected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ref(pub u32);

/// Session-unique window reference, printed `w3`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WindowRef(pub u32);

macro_rules! ref_type {
    ($t:ident, $prefix:literal) => {
        impl fmt::Display for $t {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($prefix, "{}"), self.0)
            }
        }
        impl FromStr for $t {
            type Err = String;
            fn from_str(s: &str) -> Result<Self, String> {
                s.strip_prefix($prefix)
                    .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|d| d.parse().ok())
                    .map($t)
                    .ok_or_else(|| format!("expected {}<number>, got {s:?}", $prefix))
            }
        }
        impl Serialize for $t {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.collect_str(self)
            }
        }
        impl<'de> Deserialize<'de> for $t {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                String::deserialize(d)?
                    .parse()
                    .map_err(serde::de::Error::custom)
            }
        }
    };
}
ref_type!(Ref, "r");
ref_type!(WindowRef, "w");

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AppInfo {
    pub bundle_id: String,
    pub name: String,
    pub pid: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub window: WindowRef,
    pub title: String,
    pub frame: Rect,
    pub modal: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Accessibility,
    Ocr,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct States {
    pub disabled: bool,
    pub focused: bool,
    pub selected: bool,
    pub checked: Option<bool>,
    pub expanded: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub r: Ref,
    /// Normalised lower-case role: button, field, text, row, link, checkbox, tab, menuitem... An `editor` is a page that
    /// draws itself, such as Google Docs. It takes typing where its caret is, and what it holds can mostly not be read.
    pub role: String,
    /// Developer-assigned identifier. Stable across languages, so policy prefers it over names.
    pub identifier: Option<String>,
    pub name: String,
    /// Always `None` when `secure` is true. Secure values are never read.
    pub value: Option<String>,
    pub states: States,
    pub frame: Option<Rect>,
    /// Nearest named container, for example `toolbar` or `list "Mailboxes"`.
    pub group: Option<String>,
    pub depth: u16,
    pub secure: bool,
    /// A field that holds several lines, so that Return adds one instead of submitting.
    pub multiline: bool,
    /// Where a link leads, as the app reports it.
    pub url: Option<String>,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: u64,
    pub app: AppInfo,
    pub window: WindowInfo,
    pub focus: Option<Ref>,
    pub elements: Vec<Element>,
    /// The deadline expired before the whole tree was read.
    pub partial: bool,
    /// 0..=1 share of the window covered by named actionable elements. Low means "use vision".
    pub coverage: f32,
}

/// A captured image plus the exact transform back to global points.
#[derive(Clone, Debug)]
pub struct Frame {
    pub id: u64,
    pub window: Option<WindowRef>,
    /// Region of the desktop, in global points, that the image shows.
    pub region: Rect,
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
}

impl Frame {
    /// Map a 0..=1000 model coordinate to a global point.
    pub fn to_global(&self, nx: u16, ny: u16) -> Point {
        Point {
            x: self.region.x + self.region.w * f64::from(nx.min(1000)) / 1000.0,
            y: self.region.y + self.region.h * f64::from(ny.min(1000)) / 1000.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refs_round_trip_and_reject_lookalikes() {
        assert_eq!("r12".parse::<Ref>().unwrap().to_string(), "r12");
        for bad in ["12", "w1", "r", "r-1", "r1x", "r+1", " r1"] {
            assert!(bad.parse::<Ref>().is_err(), "{bad}");
        }
    }

    #[test]
    fn frame_maps_to_displays_left_of_main() {
        let f = Frame {
            id: 1,
            window: None,
            region: Rect {
                x: -1000.0,
                y: 100.0,
                w: 500.0,
                h: 200.0,
            },
            width: 1000,
            height: 400,
            png: vec![],
        };
        assert_eq!(
            f.to_global(500, 500),
            Point {
                x: -750.0,
                y: 200.0
            }
        );
        assert_eq!(f.to_global(9999, 0).x, -500.0);
    }
}
