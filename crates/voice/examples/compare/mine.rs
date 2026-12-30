//! Records the sentences for a test with a real voice. Only a developer runs this, in a terminal.

use crate::audio::write_wav;
use std::io::{BufRead, Write, stdin, stdout};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;
use voice::{
    Access, AudioInput, Hearing, Microphone, RATE, Take, microphone_access, request_microphone,
};

/// Git ignores everything in `.bench` apart from scripts.
const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.bench/my-voice");

/// Shows each sentence and records it, unless it is there already. Returns the folder.
pub fn record<'a>(sentences: impl ExactSizeIterator<Item = &'a str>) -> PathBuf {
    let folder = PathBuf::from(FOLDER);
    std::fs::create_dir_all(&folder).expect("the folder for the recordings");
    let missing = |i: usize| !folder.join(format!("{i:02}.wav")).is_file();
    let count = sentences.len();
    if !(0..count).any(missing) {
        println!(
            "Using the recordings in {}. Delete the folder to record again.",
            folder.display()
        );
        return folder;
    }
    allow_microphone();
    println!(
        "{count} sentences. Speak as you would to somebody beside you. The dots are pauses to think."
    );
    println!("Return starts and ends each one. \"r\" and Return repeats the one before.\n");
    let sentences: Vec<&str> = sentences.collect();
    let mut i = 0;
    while i < count {
        let path = folder.join(format!("{i:02}.wav"));
        if path.is_file() {
            i += 1;
            continue;
        }
        println!("{} of {count}:  {}", i + 1, sentences[i]);
        if ask("   Return to start ") == "r" && i > 0 {
            i -= 1;
            let _ = std::fs::remove_file(folder.join(format!("{i:02}.wav")));
            continue;
        }
        let samples = listen();
        let loudest = samples.iter().fold(0.0_f32, |most, s| most.max(s.abs()));
        if samples.len() < RATE as usize / 5 || loudest < 0.01 {
            println!("   That was silent. Once more, please.");
            continue;
        }
        write_wav(&path, &samples);
        i += 1;
    }
    println!("\nThe recordings are in {}.\n", folder.display());
    folder
}

fn ask(prompt: &str) -> String {
    print!("{prompt}");
    let _ = stdout().flush();
    let mut line = String::new();
    stdin().lock().read_line(&mut line).expect("a terminal");
    line.trim().to_owned()
}

fn allow_microphone() {
    if microphone_access() == Access::Undecided {
        request_microphone();
    }
    assert!(
        microphone_access() == Access::Granted,
        "The terminal may not use the microphone. Allow it in System Settings, Privacy & Security, Microphone."
    );
}

/// Records until Return is pressed.
fn listen() -> Vec<f32> {
    let leave = Hearing::new(true).leave().expect("somebody who speaks");
    let mut microphone = Microphone::default();
    let format = microphone.open(leave).expect("the microphone");
    let mut take = Take::new(format).expect("a format that can be converted");
    let (sender, ended) = channel();
    std::thread::spawn(move || {
        ask("   Speak now. Return when you are done ");
        let _ = sender.send(());
    });
    while ended.recv_timeout(Duration::from_millis(20)).is_err() {
        take.read(&mut microphone).expect("the microphone");
    }
    take.read(&mut microphone).expect("the microphone");
    microphone.close().expect("the microphone closes");
    take.samples
}
