//! Draws the menu bar poses from their SVG files, makes the sounds, and picks the web pages to embed.

use resvg::{tiny_skia, usvg};
use std::{env, fs, path::Path};

#[allow(dead_code)] // The app's tests use the rest of it.
#[path = "src/taps.rs"]
mod taps;

const POSES: [&str; 4] = ["perched", "listening", "gliding", "mitts-up"];
/// 18 points at 2x, the size macOS gives a menu bar picture.
const POSE_PIXELS: u32 = 36;

fn main() {
    let out = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    for pose in POSES {
        let source = format!("../../assets/tip/export/tray/{pose}.svg");
        println!("cargo:rerun-if-changed={source}");
        fs::write(
            Path::new(&out).join(format!("{pose}.rgba")),
            draw(&source, POSE_PIXELS),
        )
        .expect("write menu bar pose");
    }

    println!("cargo:rerun-if-changed=src/taps.rs");
    for tap in taps::Tap::ALL {
        fs::write(
            Path::new(&out).join(format!("{}.wav", tap.name())),
            tap.wav(),
        )
        .expect("write sound");
    }
    // The speech bridge finds Swift's concurrency library through the run path. See the build script of `voice`.
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");

    choose_pages();
    tauri_build::build();
}

/// Straight RGBA. A template picture only uses the alpha channel, but Tauri wants all four.
fn draw(path: &str, side: u32) -> Vec<u8> {
    let svg = fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let tree = usvg::Tree::from_data(&svg, &usvg::Options::default())
        .unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut canvas = tiny_skia::Pixmap::new(side, side).expect("canvas");
    let size = tree.size();
    let scale =
        tiny_skia::Transform::from_scale(side as f32 / size.width(), side as f32 / size.height());
    resvg::render(&tree, scale, &mut canvas.as_mut());
    canvas
        .pixels()
        .iter()
        .map(|p| p.demultiply())
        .flat_map(|p| [p.red(), p.green(), p.blue(), p.alpha()])
        .collect()
}

/// Uses `ui/dist` when it has been built, and the placeholder pages when it has not. A folder named in
/// `TAURI_CONFIG` comes first.
fn choose_pages() {
    let built = Path::new("../../ui/dist");
    println!("cargo:rerun-if-changed={}", built.display());
    println!("cargo:rerun-if-changed=placeholder");
    let mut config: serde_json::Value = env::var("TAURI_CONFIG")
        .ok()
        .and_then(|c| serde_json::from_str(&c).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    let chosen = config["build"]["frontendDist"].is_string();
    if chosen
        || ["index.html", "companion.html"]
            .iter()
            .all(|page| built.join(page).is_file())
    {
        return;
    }
    if env::var("PROFILE").as_deref() == Ok("release") {
        println!(
            "cargo:warning=ui/dist is missing, so this build shows the placeholder pages. Run `npm run build` in ui/ first."
        );
    }
    // Tauri merges this variable into tauri.conf.json, both here and in `generate_context!`.
    config["build"]["frontendDist"] = "placeholder".into();
    let config = config.to_string();
    println!("cargo:rustc-env=TAURI_CONFIG={config}");
    // SAFETY: a build script has one thread at this point.
    unsafe { env::set_var("TAURI_CONFIG", config) };
}
