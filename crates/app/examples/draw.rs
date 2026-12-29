//! Draws an SVG file to PNG. Used to make the disk image background, and to look at the menu bar poses.
//!
//!     cargo run -p app --example draw -- crates/app/dmg/background.svg crates/app/dmg/background.png 660

use resvg::{tiny_skia, usvg};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [source, target, width] = args.as_slice() else {
        eprintln!("usage: draw <in.svg> <out.png> <width in pixels>");
        std::process::exit(2);
    };
    let svg = std::fs::read(source).expect("read the SVG file");
    let tree = usvg::Tree::from_data(&svg, &usvg::Options::default()).expect("parse the SVG file");
    let scale = width.parse::<f32>().expect("width is a number") / tree.size().width();
    let mut canvas = tiny_skia::Pixmap::new(
        (tree.size().width() * scale).round() as u32,
        (tree.size().height() * scale).round() as u32,
    )
    .expect("canvas");
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut canvas.as_mut(),
    );
    canvas.save_png(target).expect("write the PNG file");
}
