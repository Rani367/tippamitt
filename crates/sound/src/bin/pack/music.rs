//! What the composer hands over: the files, and the numbers from their notes in `notes.json`.

use crate::{FOR_MUSIC, Fallible, Source};
use serde::Deserialize;
use sound::{Frame, LEAP_PIECE, Measure, RATE, STOPS, read_frames};
use std::{collections::BTreeMap, fs, path::Path};

/// Two files on one grid may be apart by so much, which nobody hears: 1 ms.
const LOOSE: f64 = 48.0;

/// For example
///
/// ```json
/// {
///   "tempo": 66,
///   "beats": 4,
///   "loops": { "tour-1": [0, 1396364] },
///   "lifts": { "lift-1": 2 },
///   "lands": 96000
/// }
/// ```
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notes {
    /// Beats a minute, the same everywhere.
    tempo: f64,
    /// Beats in a bar.
    beats: f64,
    /// The first sample of a loop and the one after its last. Without it a loop is the whole file.
    #[serde(default)]
    loops: BTreeMap<String, [usize; 2]>,
    /// Bars of a lift, after which the next loop begins. Without it, as many as fit. What follows rings on.
    #[serde(default)]
    lifts: BTreeMap<String, u32>,
    /// The sample of `leap.wav` at which Tip lands.
    lands: usize,
}

/// Nothing if there is no such folder.
pub fn sources(folder: &Path) -> Fallible<Vec<Source>> {
    if !folder.is_dir() {
        println!("There is no music in {}", folder.display());
        return Ok(Vec::new());
    }
    let path = folder.join("notes.json");
    let text = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let notes: Notes =
        serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let bar = f64::from(RATE) * 60.0 * notes.beats / notes.tempo;
    if !(bar.is_finite() && bar >= 1.0) {
        return Err("notes.json: tempo and beats make no bar".into());
    }
    let read = |name: &str| read_frames::<f32>(&folder.join(format!("{name}.wav")), 0, None);
    let mut out = Vec::new();
    for stop in 1..=STOPS {
        let name = format!("tour-{stop}");
        let frames = part(&name, read(&name)?, notes.loops.get(&name).copied())?;
        let measure = whole_bars(&name, frames.len(), bar)?;
        out.push(piece(name, frames, true, measure));
    }
    for number in 1..STOPS {
        let name = format!("lift-{number}");
        let frames = read(&name)?;
        let fit = ((frames.len() as f64 + LOOSE) / bar) as u32;
        let bars = notes.lifts.get(&name).copied().unwrap_or(fit);
        if bars == 0 || bars > fit {
            return Err(format!("{name} is shorter than the bars it should have").into());
        }
        let measure = Measure {
            bar,
            bars,
            lands: None,
        };
        out.push(piece(name, frames, false, measure));
    }
    let frames = read("leap")?;
    if notes.lands >= frames.len() {
        return Err("leap is over before Tip lands".into());
    }
    let measure = Measure {
        bar,
        bars: 1,
        lands: Some(notes.lands),
    };
    out.push(piece(LEAP_PIECE.into(), frames, false, measure));
    if folder.join("signature.wav").exists() {
        println!("signature.wav is left out, because nothing in the app plays it yet");
    }
    Ok(out)
}

fn piece(name: String, frames: Vec<Frame<f32>>, loops: bool, measure: Measure) -> Source {
    Source {
        name,
        frames,
        loops,
        rate: FOR_MUSIC,
        music: Some(measure),
    }
}

fn part(
    name: &str,
    mut frames: Vec<Frame<f32>>,
    points: Option<[usize; 2]>,
) -> Fallible<Vec<Frame<f32>>> {
    if let Some([from, to]) = points {
        if from >= to || to > frames.len() {
            return Err(format!("{name} has no samples {from} to {to}").into());
        }
        frames.truncate(to);
        frames.drain(..from);
    }
    Ok(frames)
}

/// The bars of a loop, so that the last one ends exactly where the loop does.
fn whole_bars(name: &str, length: usize, bar: f64) -> Fallible<Measure> {
    let bars = (length as f64 / bar).round();
    if bars < 1.0 || (length as f64 - bars * bar).abs() > LOOSE {
        return Err(format!(
            "{name} has {:.3} bars of {bar:.1} samples, and a loop needs whole ones",
            length as f64 / bar
        )
        .into());
    }
    Ok(Measure {
        bar: length as f64 / bars,
        bars: bars as u32,
        lands: None,
    })
}
