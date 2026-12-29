//! An app that quits without dropping its voice session first must still end in order.
//!
//! The model library aborts at exit while a model is on the GPU, which macOS reports as a crash. The
//! test starts itself again, because only the end of a whole process shows this.

mod common;

use std::process::Command;
use voice::{ParakeetRecognizer, Recognizer, SileroVad, SmartTurn};

fn main() {
    let how = std::env::args()
        .skip(1)
        .find(|a| a == "idle" || a == "busy");
    if let Some(how) = how {
        quit(&how);
    }
    if common::models().is_none() {
        return;
    }
    for how in ["idle", "busy"] {
        let this = std::env::current_exe().unwrap();
        let output = Command::new(this).arg(how).output().unwrap();
        let complaints = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(3), "{how}: {complaints}");
        assert_eq!(complaints, "", "the library talks to the terminal");
    }
    println!("exit: ok");
}

fn quit(how: &str) -> ! {
    let models = common::models().unwrap();
    let _vad = SileroVad::load(&models.activity).unwrap();
    let _turn = SmartTurn::load(&models.turn).unwrap();
    let mut recognizer = ParakeetRecognizer::new(models.recognizer);
    recognizer.prepare().unwrap();
    let mut utterance = recognizer.begin(&[]).unwrap();
    if how == "busy" {
        utterance.feed(&common::noise(0.01, 50.0));
        utterance.finish();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::process::exit(3)
}
