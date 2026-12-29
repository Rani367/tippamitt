//! Reading text from pictures with Vision, on this Mac.

use crate::{capture::Image, coords, text};
use contract::{ControlError, Rect};
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSArray, NSDictionary};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub text: String,
    /// Global points.
    pub frame: Rect,
    pub confidence: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    /// About 8 ms for a crop. Latin scripts only.
    Fast,
    /// About 55 ms for a crop.
    Accurate,
}

/// Below this average the fast result is not worth keeping.
const TRUSTED: f32 = 0.5;

/// Lines of text in `image`, top to bottom. Gives up at `deadline`, although Vision itself then
/// finishes in the background: its very first run on a Mac can take more than 20 seconds.
pub(crate) fn read(
    image: Image,
    region: Rect,
    deadline: Instant,
) -> Result<Vec<Line>, ControlError> {
    let (send, receive) = mpsc::sync_channel(1);
    let work = move || {
        let _ = send.try_send(autoreleasepool(|_| read_now(&image.0, region)));
    };
    std::thread::Builder::new()
        .name("ocr".into())
        .spawn(work)
        .map_err(|_| failed())?;
    receive
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| failed())?
}

fn failed() -> ControlError {
    ControlError::Failed {
        message: "text recognition did not finish".into(),
    }
}

fn read_now(image: &CGImage, region: Rect) -> Result<Vec<Line>, ControlError> {
    let fast = recognize(image, region, Level::Fast)?;
    let average = fast.iter().map(|l| l.confidence).sum::<f32>() / fast.len().max(1) as f32;
    let fragments = if average >= TRUSTED {
        fast
    } else {
        recognize(image, region, Level::Accurate)?
    };
    Ok(merge(fragments))
}

fn recognize(image: &CGImage, region: Rect, level: Level) -> Result<Vec<Line>, ControlError> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(match level {
        Level::Fast => VNRequestTextRecognitionLevel::Fast,
        Level::Accurate => VNRequestTextRecognitionLevel::Accurate,
    });
    // Correction would "fix" file names, codes and button labels.
    request.setUsesLanguageCorrection(false);
    request.setAutomaticallyDetectsLanguage(level == Level::Accurate);
    // SAFETY: the image is alive for the whole call and the options are empty.
    let handler = unsafe {
        VNImageRequestHandler::initWithCGImage_options(
            VNImageRequestHandler::alloc(),
            image,
            &NSDictionary::new(),
        )
    };
    let requests: &VNRequest = &request;
    handler
        .performRequests_error(&NSArray::from_slice(&[requests]))
        .map_err(|_| failed())?;
    let Some(results) = request.results() else {
        return Ok(vec![]);
    };
    let lines = results.iter().filter_map(|found| {
        let best = found.topCandidates(1).firstObject()?;
        // SAFETY: plain property read on a live object.
        let frame = coords::from_vision(unsafe { found.boundingBox() }, region);
        let text = text::line(&best.string().to_string(), text::MAX_NAME);
        (!text.is_empty()).then(|| Line {
            text,
            frame,
            confidence: best.confidence(),
        })
    });
    Ok(lines.collect())
}

/// Fast mode splits lines into pieces. Join neighbours on the same baseline, but keep columns
/// and separate buttons apart.
pub(crate) fn merge(mut pieces: Vec<Line>) -> Vec<Line> {
    pieces.sort_by(|a, b| a.frame.x.total_cmp(&b.frame.x));
    let mut lines: Vec<Line> = vec![];
    for piece in pieces {
        match lines.iter_mut().find(|l| continues(l.frame, piece.frame)) {
            Some(line) => {
                let (a, b) = (line.frame, piece.frame);
                let (y, bottom, right) = (
                    a.y.min(b.y),
                    (a.y + a.h).max(b.y + b.h),
                    (a.x + a.w).max(b.x + b.w),
                );
                line.frame = Rect {
                    x: a.x,
                    y,
                    w: right - a.x,
                    h: bottom - y,
                };
                line.text = format!("{} {}", line.text, piece.text);
                line.confidence = line.confidence.min(piece.confidence);
            }
            None => lines.push(piece),
        }
    }
    lines.sort_by(|a, b| {
        a.frame
            .y
            .total_cmp(&b.frame.y)
            .then(a.frame.x.total_cmp(&b.frame.x))
    });
    lines
}

fn continues(line: Rect, next: Rect) -> bool {
    let height = line.h.min(next.h);
    let overlap = (line.y + line.h).min(next.y + next.h) - line.y.max(next.y);
    let gap = next.x - (line.x + line.w);
    height > 0.0
        && overlap > 0.6 * height
        && line.h.max(next.h) < 1.6 * height
        && gap > -0.5 * height
        && gap < 0.7 * height
}

/// Same words, allowing one misread letter in every eight. Short labels and digits must match
/// exactly, or "Item 1" would pass for "Item 2" and "Login" for "Logic".
pub(crate) fn same_text(a: &str, b: &str) -> bool {
    let letters = |s: &str| {
        text::fold(s)
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<Vec<_>>()
    };
    let (a, b) = (letters(a), letters(b));
    let digits = |s: &[char]| {
        s.iter()
            .copied()
            .filter(|c| c.is_numeric())
            .collect::<String>()
    };
    let longest = a.len().max(b.len());
    // Without letters or digits there is nothing to compare, so nothing is confirmed.
    longest > 0 && digits(&a) == digits(&b) && distance(&a, &b) <= longest / 8
}

fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (corner + usize::from(x != y))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
}

/// Run both modes once, so that macOS prepares its models during setup and not in the middle of
/// a task. Blocks, for up to half a minute the first time.
pub fn warm_up() -> Result<(), ControlError> {
    let paint = |c: &objc2_core_graphics::CGContext, _: CGRect| {
        objc2_core_graphics::CGContext::set_rgb_fill_color(Some(c), 0.0, 0.0, 0.0, 1.0);
        objc2_core_graphics::CGContext::fill_rect(
            Some(c),
            CGRect::new(CGPoint::new(20.0, 20.0), CGSize::new(4.0, 24.0)),
        );
    };
    let (_, image) = crate::pixels::draw(128, 64, paint).ok_or_else(failed)?;
    let started = Instant::now();
    for level in [Level::Fast, Level::Accurate] {
        autoreleasepool(|_| {
            recognize(
                &image,
                Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 128.0,
                    h: 64.0,
                },
                level,
            )
        })?;
    }
    if started.elapsed() > Duration::from_secs(2) {
        tracing::info!(
            seconds = started.elapsed().as_secs(),
            "text recognition models were prepared"
        );
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use objc2_core_foundation::{CFAttributedString, CFDictionary, CFRetained, CFString, CFType};
    use objc2_core_graphics::CGContext;
    use objc2_core_text::{CTFont, CTLine, kCTFontAttributeName};

    fn line(text: &str, x: f64, y: f64, w: f64, h: f64) -> Line {
        Line {
            text: text.into(),
            frame: Rect { x, y, w, h },
            confidence: 1.0,
        }
    }

    /// A white image with text at positions measured from the top left, in pixels.
    pub(crate) fn picture(
        width: usize,
        height: usize,
        words: &[(&str, f64, f64, f64)],
    ) -> CFRetained<CGImage> {
        let paint = |c: &CGContext, _: CGRect| {
            for (text, x, top, size) in words {
                // SAFETY: valid font name, size and attribute types, all alive during drawing.
                unsafe {
                    let font = CTFont::with_name(
                        &CFString::from_static_str("Helvetica"),
                        *size,
                        std::ptr::null(),
                    );
                    let attributes = CFDictionary::<CFString, CFType>::from_slices(
                        &[kCTFontAttributeName],
                        &[&font],
                    );
                    let styled = CFAttributedString::new(
                        None,
                        Some(&CFString::from_str(text)),
                        Some((*attributes).as_ref()),
                    )
                    .unwrap();
                    CGContext::set_text_position(Some(c), *x, height as f64 - top - size);
                    CTLine::with_attributed_string(&styled).draw(c);
                }
            }
        };
        crate::pixels::draw(width, height, paint).unwrap().1
    }

    #[test]
    fn pieces_of_a_line_join_and_columns_stay_apart() {
        let merged = merge(vec![
            line("later", 125.0, 11.0, 40.0, 20.0),
            line("Remind", 0.0, 10.0, 70.0, 20.0),
            line("me", 78.0, 10.0, 38.0, 20.0),
            line("Cancel", 300.0, 10.0, 60.0, 20.0),
            line("Below", 0.0, 40.0, 60.0, 20.0),
        ]);
        assert_eq!(
            merged.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
            ["Remind me later", "Cancel", "Below"]
        );
        assert_eq!(
            merged[0].frame,
            Rect {
                x: 0.0,
                y: 10.0,
                w: 165.0,
                h: 21.0
            }
        );
    }

    #[test]
    fn a_heading_does_not_swallow_small_text_beside_it() {
        assert_eq!(
            merge(vec![
                line("Title", 0.0, 0.0, 100.0, 40.0),
                line("beta", 105.0, 10.0, 30.0, 14.0)
            ])
            .len(),
            2
        );
    }

    #[test]
    fn small_misreadings_match_and_different_labels_do_not() {
        assert!(same_text("Save changes", "Save chanqes"));
        assert!(same_text("OK", "ok"));
        assert!(!same_text("Login", "Logic"));
        assert!(!same_text("Subscribe", "Unsubscribe"));
        assert!(!same_text("Allow", "Deny"));
        assert!(!same_text("Item 1", "Item 2"));
        assert!(!same_text("", ""));
        assert!(!same_text("***", "---"));
    }

    #[test]
    fn vision_reads_a_synthetic_window_at_the_right_place() {
        // 2x pixels of a 400 x 200 point window on a display left of the main one.
        let image = picture(
            800,
            400,
            &[
                ("Subscribe now", 100.0, 60.0, 40.0),
                ("Total 42", 500.0, 300.0, 32.0),
            ],
        );
        let region = Rect {
            x: -900.0,
            y: 100.0,
            w: 400.0,
            h: 200.0,
        };
        let lines = read(
            Image(image),
            region,
            Instant::now() + Duration::from_secs(50),
        )
        .unwrap();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            same_text(&lines[0].text, "Subscribe now") && same_text(&lines[1].text, "Total 42"),
            "{lines:?}"
        );
        let at = lines[0].frame;
        assert!(
            (at.x - -850.0).abs() < 5.0 && (at.y - 133.0).abs() < 8.0,
            "{at:?}"
        );
    }

    #[test]
    fn a_missed_deadline_is_an_error_and_not_a_wait() {
        let started = Instant::now();
        assert!(
            read(
                Image(picture(400, 200, &[("Late", 10.0, 10.0, 30.0)])),
                Rect::default(),
                started
            )
            .is_err()
        );
        assert!(started.elapsed() < Duration::from_millis(500));
    }
}
