//! Images as plain RGB, PNG in and out, and a small fingerprint of how a place looks.

use contract::{ControlError, Point, Rect};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImage,
    CGImageAlphaInfo, kCGColorSpaceSRGB,
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pixels {
    pub width: usize,
    pub height: usize,
    /// Three bytes per pixel, top row first.
    pub rgb: Vec<u8>,
}

fn failed(what: &str) -> ControlError {
    ControlError::Failed {
        message: format!("could not {what} the captured image"),
    }
}

/// Draw into a bitmap that we own. `paint` sees a white canvas with a bottom-left origin.
pub(crate) fn draw(
    width: usize,
    height: usize,
    paint: impl FnOnce(&CGContext, CGRect),
) -> Option<(Vec<u8>, CFRetained<CGImage>)> {
    let mut rgba = vec![0u8; width.checked_mul(height)?.checked_mul(4)?];
    // SAFETY: an immutable constant exported by CoreGraphics.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    // SAFETY: `rgba` holds `height` rows of `width * 4` bytes and outlives the context, which is
    // dropped at the end of this function.
    let context = unsafe {
        CGBitmapContextCreate(
            rgba.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }?;
    let bounds = CGRect::new(CGPoint::ZERO, CGSize::new(width as f64, height as f64));
    CGContext::set_rgb_fill_color(Some(&context), 1.0, 1.0, 1.0, 1.0);
    CGContext::fill_rect(Some(&context), bounds);
    paint(&context, bounds);
    let image = CGBitmapContextCreateImage(Some(&context))?;
    drop(context);
    Some((rgba, image))
}

fn drop_alpha(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[r, g, b, _]| [*r, *g, *b])
        .collect()
}

impl Pixels {
    /// Transparent corners become white.
    pub fn from_image(image: &CGImage) -> Result<Self, ControlError> {
        Self::within(image, usize::MAX)
    }

    /// Made smaller where one side is longer than `longest`.
    pub fn within(image: &CGImage, longest: usize) -> Result<Self, ControlError> {
        let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
        if width == 0 || height == 0 {
            return Err(failed("read"));
        }
        let scale = (longest as f64 / width.max(height) as f64).min(1.0);
        let shorter = |side: usize| ((side as f64 * scale).round() as usize).max(1);
        let (width, height) = (shorter(width), shorter(height));
        let (rgba, _) = draw(width, height, |context, bounds| {
            CGContext::draw_image(Some(context), bounds, Some(image))
        })
        .ok_or_else(|| failed("read"))?;
        let rgb = drop_alpha(&rgba);
        Ok(Self { width, height, rgb })
    }

    pub fn to_png(&self) -> Result<Vec<u8>, ControlError> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder
            .write_header()
            .and_then(|mut w| w.write_image_data(&self.rgb))
            .map_err(|_| failed("encode"))?;
        Ok(out)
    }

    pub fn from_png(png: &[u8]) -> Result<Self, ControlError> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|_| failed("decode"))?;
        let mut data = vec![
            0;
            reader
                .output_buffer_size()
                .ok_or_else(|| failed("decode"))?
        ];
        let info = reader.next_frame(&mut data).map_err(|_| failed("decode"))?;
        data.truncate(info.buffer_size());
        let rgb = match info.color_type {
            png::ColorType::Rgb => data,
            png::ColorType::Rgba => drop_alpha(&data),
            _ => return Err(failed("decode")),
        };
        Ok(Self {
            width: info.width as usize,
            height: info.height as usize,
            rgb,
        })
    }

    fn luma(&self, x: usize, y: usize) -> f32 {
        let i = (y * self.width + x) * 3;
        let [r, g, b] = [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]].map(f32::from);
        0.299 * r + 0.587 * g + 0.114 * b
    }
}

/// How the surroundings of a point look: average brightness on a 12 by 12 grid.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Patch([f32; Patch::N * Patch::N]);

impl Patch {
    const N: usize = 12;
    /// Points on each side of the target that count.
    const REACH: f64 = 24.0;
    /// Mean difference, out of 255, that hover effects and a blinking caret stay under.
    const TOLERANCE: f32 = 14.0;

    /// `region` is the part of the desktop that `image` shows.
    pub fn around(image: &Pixels, region: Rect, p: Point) -> Option<Self> {
        if !region.contains(p)
            || region.w <= 0.0
            || region.h <= 0.0
            || image.width == 0
            || image.height == 0
        {
            return None;
        }
        let mut grid = [0.0; Self::N * Self::N];
        // Samples per grid cell and axis. Averaging hides one-pixel shifts and antialiasing.
        const SAMPLES: usize = 4;
        let steps = Self::N * SAMPLES;
        let pixel = |offset: f64, size: f64, pixels: usize| {
            ((offset / size * pixels as f64).max(0.0) as usize).min(pixels - 1)
        };
        for row in 0..steps {
            for column in 0..steps {
                let offset =
                    |i: usize| (i as f64 + 0.5) / steps as f64 * 2.0 * Self::REACH - Self::REACH;
                let x = pixel(p.x + offset(column) - region.x, region.w, image.width);
                let y = pixel(p.y + offset(row) - region.y, region.h, image.height);
                grid[row / SAMPLES * Self::N + column / SAMPLES] +=
                    image.luma(x, y) / (SAMPLES * SAMPLES) as f32;
            }
        }
        Some(Self(grid))
    }

    pub fn looks_like(&self, other: &Self) -> bool {
        let total: f32 = self
            .0
            .iter()
            .zip(&other.0)
            .map(|(a, b)| (a - b).abs())
            .sum();
        total / (self.0.len() as f32) < Self::TOLERANCE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker(shift: usize) -> Pixels {
        let (width, height) = (200, 100);
        let rgb = (0..height)
            .flat_map(|y| {
                (0..width).flat_map(move |x| {
                    [if ((x + shift) / 20 + y / 20).is_multiple_of(2) {
                        230
                    } else {
                        20
                    }; 3]
                })
            })
            .collect();
        Pixels { width, height, rgb }
    }

    #[test]
    fn png_round_trip_is_exact() {
        let image = checker(0);
        assert_eq!(Pixels::from_png(&image.to_png().unwrap()).unwrap(), image);
        assert!(Pixels::from_png(b"not a png").is_err());
    }

    #[test]
    fn drawing_keeps_the_top_row_first() {
        let (_, image) = draw(4, 4, |c, _| {
            CGContext::set_rgb_fill_color(Some(c), 0.0, 0.0, 0.0, 1.0);
            // Bottom half in CoreGraphics coordinates.
            CGContext::fill_rect(Some(c), CGRect::new(CGPoint::ZERO, CGSize::new(4.0, 2.0)));
        })
        .unwrap();
        let pixels = Pixels::from_image(&image).unwrap();
        assert_eq!((pixels.luma(0, 0).round(), pixels.luma(0, 3)), (255.0, 0.0));
    }

    #[test]
    fn a_glimpse_is_smaller_and_never_larger() {
        let (_, image) = draw(40, 20, |_, _| {}).unwrap();
        let size = |longest| {
            let p = Pixels::within(&image, longest).unwrap();
            assert_eq!(p.rgb.len(), p.width * p.height * 3);
            (p.width, p.height)
        };
        assert_eq!(size(10), (10, 5));
        assert_eq!(size(100), (40, 20));
    }

    #[test]
    fn a_patch_notices_that_something_else_is_there_now() {
        // A Retina capture of a window on a display left of the main one.
        let region = Rect {
            x: -100.0,
            y: 0.0,
            w: 100.0,
            h: 50.0,
        };
        let p = Point { x: -50.0, y: 25.0 };
        let before = Patch::around(&checker(0), region, p).unwrap();
        assert!(before.looks_like(&Patch::around(&checker(0), region, p).unwrap()));
        assert!(!before.looks_like(&Patch::around(&checker(20), region, p).unwrap()));
        assert!(Patch::around(&checker(0), region, Point { x: 5.0, y: 25.0 }).is_none());
        // Near the corner, samples outside the window repeat its edge.
        assert!(Patch::around(&checker(0), region, Point { x: -99.0, y: 1.0 }).is_some());
    }
}
