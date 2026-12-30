//! Packs the real sounds, and music that is made up here, with the same program as the app's build, and looks at what the
//! app gets.

use sound::{BED, Cue, LEAP_PIECE, Library, RATE, STOPS, read_frames};
use std::{
    f32::consts::TAU,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/sound");
/// At 96 beats a minute, in fours.
const BAR: usize = 120_000;

type Frames = Vec<[f32; 2]>;

fn pack(assets: &Path, out: &Path) -> Result<String, String> {
    let done = Command::new(env!("CARGO_BIN_EXE_sound-pack"))
        .args([assets, out])
        .output()
        .unwrap();
    let say = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if done.status.success() {
        Ok(say(&done.stdout))
    } else {
        Err(say(&done.stderr))
    }
}

fn write(path: &Path, frames: &[[f32; 2]]) {
    let bytes = (frames.len() * 8) as u32;
    let mut out = Vec::from(*b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16_u32.to_le_bytes());
    out.extend([3, 0, 2, 0]);
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 8).to_le_bytes());
    out.extend([8, 0, 32, 0]);
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    out.extend(frames.iter().flatten().flat_map(|s| s.to_le_bytes()));
    fs::write(path, out).unwrap();
}

/// A chord that is loud everywhere, also at both ends, and goes on without a corner if it is played again.
fn chord(length: usize, note: f32) -> Frames {
    let whole = |hz: f32| (hz * length as f32 / RATE as f32).round() * TAU / length as f32;
    let tones = [1.0, 1.26, 1.5, 4.0].map(|n| whole(note * n));
    (0..length)
        .map(|i| {
            let s = tones
                .iter()
                .map(|w| 0.09 * (w * i as f32 + 0.7).sin())
                .sum();
            [s, s * 0.8]
        })
        .collect()
}

/// A folder like `assets/sound`, with music.
fn with_music() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music");
    fs::create_dir(&music).unwrap();
    std::os::unix::fs::symlink(
        Path::new(ASSETS).join("effects"),
        dir.path().join("effects"),
    )
    .unwrap();
    let file = |name: String| music.join(format!("{name}.wav"));
    for n in 1..=STOPS {
        write(
            &file(format!("tour-{n}")),
            &chord(2 * BAR, 110.0 * n as f32),
        );
    }
    for n in 1..STOPS {
        write(
            &file(format!("lift-{n}")),
            &chord(BAR + 9_000, 150.0 * n as f32),
        );
    }
    write(&file("leap".into()), &chord(2 * BAR, 440.0));
    write(&file("signature".into()), &chord(BAR, 440.0));
    let notes =
        r#"{ "tempo": 96, "beats": 4, "lands": 72000, "loops": { "tour-2": [0, 240000] } }"#;
    fs::write(music.join("notes.json"), notes).unwrap();
    dir
}

fn plain(folder: &str, name: &str) -> Frames {
    let path: PathBuf = [ASSETS, folder, &format!("{name}.wav")].iter().collect();
    read_frames(&path, 0, None).unwrap()
}

/// The packed file as the app gets it, in floats.
fn packed(folder: &Path, library: &Library, name: &str) -> Frames {
    let entry = library.entry(name).unwrap();
    let path = folder.join(format!("{name}.m4a"));
    read_frames(&path, entry.skip, Some(entry.length)).unwrap()
}

/// The largest bend from sample to sample. A click is one that stands out.
fn bend(frames: &[[f32; 2]]) -> f32 {
    let bends = frames
        .windows(3)
        .map(|w| (w[0][0] - 2.0 * w[1][0] + w[2][0]).abs());
    bends.fold(0.0, f32::max)
}

fn seam(frames: &Frames) -> Frames {
    [&frames[frames.len() - 100..], &frames[..100]].concat()
}

#[test]
fn every_sound_arrives_whole_and_in_time() {
    let out = tempfile::tempdir().unwrap();
    let told = pack(Path::new(ASSETS), out.path()).unwrap();
    assert!(told.contains("Packed 44 sounds"), "{told}");
    let library = Library::open(out.path()).unwrap();
    assert_eq!(library.names().count(), 44 + told_music(&told));
    for name in Cue::ALL.iter().flat_map(|c| c.takes()) {
        let (before, after) = (plain("effects", name), packed(out.path(), &library, name));
        assert_eq!(before.len(), after.len(), "{name}");
        // Nobody waits for the packing: what can be heard of it comes when it always did.
        let loudest = |f: &Frames| f.iter().flatten().fold(0.0_f32, |m, s| m.max(s.abs()));
        let begins = |f: &Frames| {
            let least = loudest(f) / 100.0;
            f.iter()
                .position(|f| f[0].abs().max(f[1].abs()) > least)
                .unwrap()
        };
        assert!(
            begins(&after) < RATE as usize * 3 / 1_000,
            "{name}: {}",
            begins(&after)
        );
        assert!(
            (loudest(&after) / loudest(&before) - 1.0).abs() < 0.12,
            "{name}"
        );
        assert_eq!(library.load(name).unwrap().len(), before.len());
    }
    // The forest goes round. Its seam is as smooth as the rest of it.
    let forest = packed(out.path(), &library, BED);
    assert_eq!(forest.len(), 2_304_000);
    assert!(bend(&seam(&forest)) < bend(&forest) / 3.0);
}

fn told_music(told: &str) -> usize {
    let words: Vec<&str> = told.split_whitespace().collect();
    let place = words.iter().position(|w| *w == "pieces").unwrap();
    words[place - 1].parse().unwrap()
}

#[test]
fn a_loop_has_no_seam_after_packing_either() {
    let (assets, out) = (with_music(), tempfile::tempdir().unwrap());
    let told = pack(assets.path(), out.path()).unwrap();
    assert!(told.contains("12 pieces of music") && told.contains("signature.wav is left out"));
    let library = Library::open(out.path()).unwrap();
    for n in 1..=STOPS {
        let name = format!("tour-{n}");
        let entry = library.entry(&name).unwrap();
        let measure = entry.music.unwrap();
        assert_eq!(
            (entry.length, measure.bar, measure.bars),
            (2 * BAR, BAR as f64, 2)
        );
        let frames = packed(out.path(), &library, &name);
        // As smooth as the middle of it, where nothing was ever cut.
        let middle = &frames[BAR..BAR + 200];
        assert!(bend(&seam(&frames)) < 1.2 * bend(middle) + 0.001, "{name}");
    }
    let lift = library.entry("lift-3").unwrap();
    assert_eq!((lift.length, lift.music.unwrap().bars), (BAR + 9_000, 1));
    let leap = library.entry(LEAP_PIECE).unwrap();
    assert_eq!(leap.music.unwrap().lands, Some(72_000));
    assert!(
        library.entry("leap").unwrap().music.is_none(),
        "the sound of the same name"
    );
}

#[test]
fn music_that_would_stumble_does_not_get_into_the_app() {
    let out = tempfile::tempdir().unwrap();
    let refused = |change: &dyn Fn(&Path)| {
        let assets = with_music();
        change(&assets.path().join("music"));
        pack(assets.path(), out.path()).unwrap_err()
    };
    let off_the_grid = refused(&|m| write(&m.join("tour-4.wav"), &chord(2 * BAR + 500, 200.0)));
    assert!(
        off_the_grid.contains("tour-4 has 2.004 bars"),
        "{off_the_grid}"
    );
    let too_short = refused(&|m| write(&m.join("lift-2.wav"), &chord(BAR / 2, 200.0)));
    assert!(too_short.contains("lift-2 is shorter"), "{too_short}");
    let missing = refused(&|m| fs::remove_file(m.join("lift-5.wav")).unwrap());
    assert!(missing.contains("lift-5.wav"), "{missing}");
    let no_notes = refused(&|m| fs::remove_file(m.join("notes.json")).unwrap());
    assert!(no_notes.contains("notes.json"), "{no_notes}");
}
