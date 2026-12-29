//! Renders speech to memory with the system voice. Nothing is played.
//!
//! macOS delivers the audio on the main thread, which the normal test harness blocks. So this test
//! has its own `main`, and runs a main run loop as an app would.

use std::ffi::c_void;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use voice::{AppleSynthesizer, Pcm, Synthesizer};

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: u8) -> i32;
}

fn main() {
    let test = std::thread::spawn(renders_audible_speech);
    while !test.is_finished() {
        // SAFETY: this is the main thread, and the mode is a constant of the framework.
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, 0) };
    }
    if let Err(e) = test.join() {
        std::panic::resume_unwind(e);
    }
    println!("system voice: ok");
}

fn renders_audible_speech() {
    let mut voice = AppleSynthesizer::new(1.0);
    voice.warm_up("en-US");
    let (first, _) = render(&mut voice, "Opening the report.");
    let (second, seconds) = render(&mut voice, "Opening the report.");
    println!("first audio after {first:?}, then {second:?}, for {seconds:.2} s of speech");

    // Queued texts must all be rendered, although the system drops audio when asked for two at once.
    let queued: Vec<_> = ["First.", "Second one.", "And a third sentence."]
        .map(|text| voice.render(text, "en-US").unwrap())
        .into();
    for audio in queued {
        collect(&audio, Instant::now());
    }

    // Stopping must not break what comes next.
    let abandoned = voice
        .render("This sentence is never needed by anybody.", "en-US")
        .unwrap();
    drop(abandoned);
    voice.stop();
    render(&mut voice, "Done.");
}

fn render(voice: &mut AppleSynthesizer, text: &str) -> (Duration, f64) {
    let started = Instant::now();
    collect(&voice.render(text, "en-US").unwrap(), started)
}

/// Returns the time to the first audio and the length of the speech.
fn collect(audio: &Receiver<Pcm>, started: Instant) -> (Duration, f64) {
    let (mut first, mut seconds, mut peak) = (None, 0.0, 0.0_f32);
    while let Pcm::Samples { mono, rate } = audio
        .recv_timeout(Duration::from_secs(10))
        .expect("the voice stopped without an end")
    {
        first.get_or_insert_with(|| started.elapsed());
        seconds += mono.len() as f64 / f64::from(rate);
        peak = mono.iter().fold(peak, |p, s| p.max(s.abs()));
    }
    assert!((0.2..5.0).contains(&seconds), "{seconds} s of speech");
    assert!((0.05..=1.0).contains(&peak), "peak {peak}");
    (first.unwrap_or_default(), seconds)
}
