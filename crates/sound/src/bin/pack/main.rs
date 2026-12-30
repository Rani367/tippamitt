//! Packs the sounds for the app: small files, the list beside them, and a check of every single one.
//!
//!     sound-pack ASSETS OUT
//!
//! `ASSETS` is `assets/sound`. Its folder `effects` has to be there. The folder `music` may be missing, and then the app
//! plays none. If it is there, it has to be complete, with `notes.json` beside the files, see [`music::Notes`]. macOS does
//! the packing, with `afconvert`.

mod music;

use sound::{BED, Clip, Cue, Entry, Frame, LIST, RATE, read_frames};
use std::{
    collections::BTreeMap,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

type Fallible<T = ()> = Result<T, Box<dyn Error>>;

/// Bits a second.
const FOR_SOUNDS: u32 = 192_000;
const FOR_MUSIC: u32 = 256_000;
/// All files of the app together.
const MOST: u64 = 25_000_000;
/// What a loop gets before and after itself. A few blocks of the packer, which is all that it can look back and ahead.
const AROUND: usize = 4_096;
/// The packed sound may differ from the original by this share of its power: 20 dB below it, and far less in most.
const DIFFERENCE: f64 = 0.01;

/// One sound, unpacked.
struct Source {
    name: String,
    frames: Vec<Frame<f32>>,
    loops: bool,
    rate: u32,
    music: Option<sound::Measure>,
}

fn main() -> ExitCode {
    let arguments: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [assets, out] = arguments.as_slice() else {
        eprintln!("usage: sound-pack ASSETS OUT");
        return ExitCode::from(2);
    };
    match pack(assets, out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("sound-pack: {e}");
            ExitCode::FAILURE
        }
    }
}

fn pack(assets: &Path, out: &Path) -> Fallible {
    let _ = fs::remove_dir_all(out);
    fs::create_dir_all(out)?;
    let mut list = BTreeMap::new();
    for source in sounds(&assets.join("effects"))? {
        list.insert(source.name.clone(), source.pack(out)?);
    }
    let sounds = list.len();
    for source in music::sources(&assets.join("music"))? {
        list.insert(source.name.clone(), source.pack(out)?);
    }
    fs::write(out.join(LIST), serde_json::to_vec_pretty(&list)?)?;
    let mut bytes = 0;
    for file in fs::read_dir(out)? {
        bytes += file?.metadata()?.len();
    }
    println!(
        "Packed {sounds} sounds and {} pieces of music, {:.1} MB",
        list.len() - sounds,
        bytes as f64 / 1e6
    );
    if bytes > MOST {
        return Err(format!("that is more than {} MB", MOST / 1_000_000).into());
    }
    Ok(())
}

fn sounds(folder: &Path) -> Fallible<Vec<Source>> {
    let takes = Cue::ALL.iter().flat_map(|c| c.takes()).chain(&[BED]);
    takes
        .map(|name| {
            Ok(Source {
                name: name.to_string(),
                frames: read_frames(&folder.join(format!("{name}.wav")), 0, None)?,
                loops: *name == BED,
                rate: FOR_SOUNDS,
                music: None,
            })
        })
        .collect()
}

impl Source {
    fn pack(&self, out: &Path) -> Fallible<Entry> {
        let (name, length) = (&self.name, self.frames.len());
        let around = if self.loops { AROUND } else { 0 };
        if length <= around {
            return Err(format!("{name} is too short").into());
        }
        let plain = out.join(format!("{name}.wav"));
        let before = &self.frames[length - around..];
        let after = &self.frames[..around];
        write_wav(&plain, &[before, &self.frames, after])?;
        let packed = out.join(format!("{name}.m4a"));
        let rate = self.rate.to_string();
        let done = Command::new("/usr/bin/afconvert")
            .args([
                "-f", "m4af", "-d", "aac", "-s", "2", "-q", "127", "-b", &rate,
            ])
            .arg(&plain)
            .arg(&packed)
            .status()?;
        if !done.success() {
            return Err(format!("afconvert did not pack {name}").into());
        }
        fs::remove_file(&plain)?;
        let entry = Entry {
            length,
            skip: around,
            heard: heard(&self.frames),
            music: self.music,
        };
        // As the app reads it: the right number of samples, each in its place.
        Clip::read(&packed, entry.skip, entry.length)?;
        let again = read_frames::<f32>(&packed, entry.skip, Some(entry.length))?;
        let difference = difference(&self.frames, &again);
        if difference > DIFFERENCE {
            return Err(format!("{name} does not sound like the original: {difference}").into());
        }
        Ok(entry)
    }
}

fn power(frames: impl Iterator<Item = [f32; 2]>) -> f64 {
    frames.flatten().map(|s| f64::from(s) * f64::from(s)).sum()
}

fn difference(one: &[Frame<f32>], other: &[Frame<f32>]) -> f64 {
    let apart = one
        .iter()
        .zip(other)
        .map(|(a, b)| [a[0] - b[0], a[1] - b[1]]);
    power(apart) / power(one.iter().copied()).max(f64::MIN_POSITIVE)
}

/// Samples until it is 30 dB below its loudest place for good.
fn heard(frames: &[Frame<f32>]) -> usize {
    const WINDOW: usize = RATE as usize / 1_000;
    let peak = |frames: &[Frame<f32>]| frames.iter().flatten().fold(0.0_f32, |m, s| m.max(s.abs()));
    let least = peak(frames) * 10_f32.powf(-30.0 / 20.0);
    let last = frames.chunks(WINDOW).rposition(|w| peak(w) > least);
    last.map_or(0, |i| ((i + 1) * WINDOW).min(frames.len()))
}

/// Floats, so that nothing is lost on the way.
fn write_wav(path: &Path, parts: &[&[Frame<f32>]]) -> std::io::Result<()> {
    const FRAME: u32 = 8;
    let bytes = parts.iter().map(|p| p.len() as u32).sum::<u32>() * FRAME;
    let mut out = BufWriter::new(File::create(path)?);
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + bytes).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16_u32.to_le_bytes())?;
    // Floats, two channels.
    out.write_all(&[3, 0, 2, 0])?;
    out.write_all(&RATE.to_le_bytes())?;
    out.write_all(&(RATE * FRAME).to_le_bytes())?;
    out.write_all(&[FRAME as u8, 0, 32, 0])?;
    out.write_all(b"data")?;
    out.write_all(&bytes.to_le_bytes())?;
    for sample in parts.iter().flat_map(|p| p.iter()).flatten() {
        out.write_all(&sample.to_le_bytes())?;
    }
    out.flush()
}
