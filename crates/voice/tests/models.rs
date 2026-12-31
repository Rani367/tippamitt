//! The downloaded models with real speech, spoken into files by the `say` command.

mod common;

use common::{models, noise, spoken};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use voice::{
    AppleRecognizer, FRAME, Hearing, Pair, ParakeetRecognizer, RATE, Recognizer, SessionConfig,
    SileroVad, SmartTurn, SpeechModels, Stage, Transcript, TurnModel, Update, Utterance,
    VoiceActivity, VoiceSession,
};

/// Waits for the end and returns what came before it too.
fn finish(utterance: &mut dyn Utterance) -> (Vec<Transcript>, String) {
    let (started, mut heard) = (Instant::now(), Vec::new());
    loop {
        match utterance.poll() {
            Some(Update::Heard(text)) => heard.push(text),
            Some(Update::Done(text)) => return (heard, text),
            Some(Update::Failed(e)) => panic!("{e}"),
            Some(Update::Language(_)) => {}
            None => std::thread::sleep(Duration::from_millis(2)),
        }
        assert!(started.elapsed() < Duration::from_secs(20), "no text");
    }
}

fn read(recognizer: &mut ParakeetRecognizer, words: &[String], audio: &[f32]) -> String {
    let mut utterance = recognizer.begin(words).unwrap();
    utterance.feed(audio);
    utterance.finish();
    finish(utterance.as_mut()).1
}

#[test]
fn parakeet_reads_along_and_uses_the_vocabulary() {
    let Some(models) = models() else { return };
    let mut recognizer = ParakeetRecognizer::new(models.recognizer);
    recognizer.prepare().unwrap();

    let audio = spoken("Send it to Annelise and close the window.", "live", RATE);
    let names = ["Trello".into(), "Annelise".into()];
    let mut utterance = recognizer.begin(&names).unwrap();
    let hear = |utterance: &mut dyn Utterance| {
        let asked = Instant::now();
        loop {
            match utterance.poll() {
                Some(Update::Heard(text)) => return text,
                Some(end) => panic!("{end:?}"),
                None => std::thread::sleep(Duration::from_millis(2)),
            }
            assert!(asked.elapsed() < Duration::from_secs(10), "no text");
        }
    };
    // Every 0.4 s of speech is followed by a reading.
    let (blocks, rest) = audio.as_chunks::<{ RATE as usize * 4 / 10 }>();
    let heard: Vec<Transcript> = blocks
        .iter()
        .map(|block| {
            utterance.feed(block);
            hear(utterance.as_mut())
        })
        .collect();
    assert!(
        heard
            .iter()
            .any(|t| !t.committed.is_empty() && !t.tentative.is_empty()),
        "{heard:?}"
    );

    // A pause is answered too, although little is new.
    assert!(utterance.answers_pauses());
    utterance.feed(rest);
    utterance.paused();
    let answer = hear(utterance.as_mut()).full();
    assert!(answer.contains("window"), "{answer}");

    utterance.finish();
    let text = finish(utterance.as_mut()).1;
    assert!(text.contains("Annelise"), "{text}");
    let without = read(&mut recognizer, &[], &audio);
    assert!(
        without.contains("window") && !without.contains("Annelise"),
        "{without}"
    );
}

#[test]
fn both_recognisers_together_find_the_names_on_the_screen() {
    let Some(models) = models() else { return };
    let mut apple = AppleRecognizer::new(vec!["en-US".into()]);
    if apple.prepare().is_err() {
        eprintln!("skipped: no English speech recognition on this Mac");
        return;
    }
    let careful = ParakeetRecognizer::new(models.recognizer).at_pauses();
    let mut pair = Pair::new(Some(Box::new(careful)), Box::new(apple), true);
    pair.prepare().unwrap();
    let names = ["Finder", "Save", "Documents", "WhatsApp", "Kateryna"].map(String::from);
    let audio = spoken(
        "Open the last chat in WhatsApp, but don't send it to Kateryna.",
        "pair-names",
        RATE,
    );
    let mut utterance = pair.begin(&names).unwrap();
    assert!(utterance.answers_pauses());
    for block in audio.chunks(1_600) {
        utterance.feed(block);
        let _ = utterance.poll();
    }
    utterance.finish();
    let text = finish(utterance.as_mut()).1;
    for word in ["WhatsApp", "don't send", "Kateryna"] {
        assert!(text.contains(word), "{word}: {text}");
    }
}

#[test]
fn parakeet_copes_with_odd_turns() {
    let Some(models) = models() else { return };
    let mut recognizer = ParakeetRecognizer::new(models.recognizer);
    for length in [0, 1, 1_601, 3_000, 8_000, 32_000] {
        assert_eq!(
            read(&mut recognizer, &[], &vec![0.0; length]),
            "",
            "{length} samples"
        );
    }
    for level in [0.001, 0.01, 0.05] {
        for seconds in [0.2, 0.6, 1.0, 3.0] {
            let text = read(&mut recognizer, &[], &noise(level, seconds));
            assert_eq!(text, "", "{seconds} s of noise at {level}");
        }
    }
    let odd = [
        "Safari\n\0Notes".into(),
        String::new(),
        " ".into(),
        "\u{1F600} 漢字".into(),
    ];
    for _ in 0..5 {
        recognizer.begin(&odd).unwrap().feed(&noise(0.1, 2.0));
    }
    // Two at once, as when a new turn starts before the last one is worked out.
    let audio = spoken("Close the window.", "pair", RATE);
    let mut first = recognizer.begin(&odd).unwrap();
    let mut second = recognizer.begin(&[]).unwrap();
    second.feed(&audio);
    first.feed(&audio);
    first.finish();
    second.finish();
    for utterance in [&mut first, &mut second] {
        let text = finish(utterance.as_mut()).1.to_lowercase();
        assert!(text.contains("close the window"), "{text}");
    }
    // The model must not be gone while an utterance still wants its text.
    let mut late = recognizer.begin(&[]).unwrap();
    drop(recognizer);
    late.finish();
    assert!(matches!(late.poll(), Some(Update::Failed(_))));
}

#[test]
fn silero_tells_speech_from_other_sounds() {
    let Some(models) = models() else { return };
    let mut vad = SileroVad::load(&models.activity).unwrap();
    let share = |vad: &mut SileroVad, audio: &[f32]| {
        vad.reset();
        let frames = audio.as_chunks::<FRAME>().0;
        let speech = frames.iter().filter(|f| vad.probability(*f) >= 0.5).count();
        speech as f32 / frames.len() as f32
    };
    let mut speech = spoken("Open the calendar and show me the meetings.", "vad", RATE);
    let noise = noise(0.02, 4.0);
    for (sample, noise) in speech.iter_mut().zip(noise.iter().cycle()) {
        *sample += noise;
    }
    // Starts and stops like speech, which is all that loudness can tell.
    let beeps: Vec<f32> = (0..4 * RATE as usize)
        .map(|i| {
            let on = i / 6_000 % 2 == 0;
            f32::from(on) * 0.2 * (i as f32 * 0.35).sin()
        })
        .collect();
    let (noise, beeps) = (share(&mut vad, &noise), share(&mut vad, &beeps));
    assert!(vad.heard_nobody());
    let speech = share(&mut vad, &speech);
    assert!(!vad.heard_nobody());
    vad.reset();
    assert!(vad.heard_nobody());
    assert!(
        speech > 0.6 && noise < 0.02 && beeps < 0.05,
        "{speech} {noise} {beeps}"
    );
}

#[test]
fn silero_ignores_people_in_the_background() {
    let Some(models) = models() else { return };
    let mut vad = SileroVad::load(&models.activity).unwrap();
    let talk = spoken(
        "The train was late again, so we took the car and stayed another night at the lake.",
        "background",
        RATE,
    );
    let length = 9 * RATE as usize;
    // Several at once, so that there are no gaps.
    let mut audio: Vec<f32> = (0..length)
        .map(|i| {
            let voices = [0, 11_000, 23_000, 37_000].map(|shift| talk[(i + shift) % talk.len()]);
            0.1 * voices.iter().sum::<f32>()
        })
        .collect();
    let request = spoken("Open the calendar and show me the meetings.", "front", RATE);
    let begin = 3 * RATE as usize;
    for (sample, speech) in audio[begin..].iter_mut().zip(&request) {
        *sample += speech;
    }
    let mut share = |audio: &[f32]| {
        let frames = audio.as_chunks::<FRAME>().0;
        let speech = frames.iter().filter(|f| vad.probability(*f) >= 0.5).count();
        speech as f32 / frames.len() as f32
    };
    share(&audio[..begin]);
    let during = share(&audio[begin..begin + request.len()]);
    let after = share(&audio[begin + request.len()..]);
    assert!(during > 0.5 && after < 0.2, "{during} {after}");
}

#[test]
fn smart_turn_wants_both_the_voice_and_the_words_to_sound_finished() {
    let Some(models) = models() else { return };
    let mut model = SmartTurn::load(&models.turn).unwrap();
    let mut verdict = |audio: &[f32], text: &str| {
        model.begin();
        for frame in audio.chunks(FRAME) {
            model.hear(frame);
        }
        model.pause(true);
        assert_eq!(model.finished(text), 0.0, "it cannot know yet");
        let asked = Instant::now();
        while model.finished("Open Safari") == 0.0 && asked.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(2));
        }
        let verdict = model.finished(text);
        // The person goes on, so what it thought about the pause no longer counts.
        model.pause(false);
        model.pause(true);
        (verdict, model.finished(text))
    };
    let whole = spoken(
        "Open the calendar and show me the meetings for tomorrow. [[slnc 300]]",
        "turn",
        RATE,
    );
    let (finished, again) = verdict(
        &whole,
        "Open the calendar and show me the meetings for tomorrow",
    );
    assert!(finished > 0.5, "{finished}");
    assert_eq!(again, 0.0);
    assert!(
        verdict(&whole, "Open the calendar and").0 < 0.5,
        "the words sound open"
    );
    // Cut off in the middle of a word.
    let (open, _) = verdict(&whole[..RATE as usize * 9 / 10], "Open the calendar");
    assert!(open < 0.5, "{open}");
}

/// Links to the models, so that a test can take one away.
struct Folder {
    root: PathBuf,
    models: SpeechModels,
}

impl Folder {
    fn new(name: &str, from: &SpeechModels) -> Self {
        let root = std::env::temp_dir().join(format!("voice-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let models = SpeechModels::at(|file| root.join(file.path));
        let link = |from: &Path, to: &Path| std::os::unix::fs::symlink(from, to).unwrap();
        link(&from.recognizer, &models.recognizer);
        link(&from.activity, &models.activity);
        link(&from.turn, &models.turn);
        Self { root, models }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn wait_for(session: &VoiceSession, stages: &[Stage]) {
    let started = Instant::now();
    while session.downloaded_stages() != stages {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "still {:?}, not {stages:?}",
            session.downloaded_stages()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The session never listens here, so the microphone stays closed.
#[test]
fn a_session_uses_each_model_while_its_file_is_there() {
    let Some(real) = models() else { return };
    let session = |locale| {
        VoiceSession::system(
            locale,
            Hearing::new(true),
            SessionConfig::default(),
            Box::new(|_| ()),
        )
        .unwrap()
    };
    let look = |session: &VoiceSession, folder: &Folder| {
        session.use_models(Some(folder.models.clone())).unwrap();
    };
    let folder = Folder::new("switch", &real);
    let english = session("en-US");
    assert_eq!(english.downloaded_stages(), []);
    // Only half of it has arrived.
    std::fs::remove_file(&folder.models.recognizer).unwrap();
    std::fs::write(&folder.models.recognizer, vec![0; 1_000]).unwrap();
    look(&english, &folder);
    wait_for(&english, &[Stage::Activity, Stage::Turn]);

    std::fs::remove_file(&folder.models.recognizer).unwrap();
    std::os::unix::fs::symlink(&real.recognizer, &folder.models.recognizer).unwrap();
    look(&english, &folder);
    wait_for(&english, &Stage::ALL);

    // It would load, but it is not the file that was asked for.
    let mut other = std::fs::read(&real.activity).unwrap();
    other.push(0);
    std::fs::remove_file(&folder.models.activity).unwrap();
    std::fs::write(&folder.models.activity, other).unwrap();
    look(&english, &folder);
    wait_for(&english, &[Stage::Recognizer, Stage::Turn]);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        english.downloaded_stages(),
        [Stage::Recognizer, Stage::Turn]
    );
    english.use_models(None).unwrap();
    wait_for(&english, &[]);
    let left = std::fs::read_dir(&folder.root).unwrap().count();
    assert_eq!(left, 3, "loading leaves nothing behind");

    // Parakeet only knows English.
    let german = session("de-DE");
    let folder = Folder::new("german", &real);
    look(&german, &folder);
    wait_for(&german, &[Stage::Activity, Stage::Turn]);
}

/// They take up a gigabyte, so none is loaded for somebody who only types. Whoever types one request may speak the next, and
/// the button has to work at once, so what is loaded stays until Tip rests.
#[test]
fn a_session_loads_no_model_while_the_person_only_types_and_keeps_what_it_has() {
    let Some(real) = models() else { return };
    let folder = Folder::new("typing", &real);
    let hearing = Hearing::new(false);
    let session = VoiceSession::system(
        "en-US",
        hearing.clone(),
        SessionConfig::default(),
        Box::new(|_| ()),
    )
    .unwrap();
    session.use_models(Some(folder.models.clone())).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(session.downloaded_stages(), []);
    let turn = |on| {
        hearing.set(on);
        session.follow_hearing().unwrap();
    };
    turn(true);
    wait_for(&session, &Stage::ALL);
    turn(false);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(session.downloaded_stages(), Stage::ALL);
    let left = std::fs::read_dir(&folder.root).unwrap().count();
    assert_eq!(left, 3, "loading leaves nothing behind");
}

#[test]
fn a_damaged_model_changes_nothing() {
    let Some(real) = models() else { return };
    let folder = Folder::new("damaged", &real);
    for path in [&folder.models.recognizer, &folder.models.activity] {
        let size = std::fs::metadata(path).unwrap().len();
        std::fs::remove_file(path).unwrap();
        // Right size, wrong content, and no space on the disk.
        std::fs::File::create(path).unwrap().set_len(size).unwrap();
    }
    let session = VoiceSession::system(
        "en-US",
        Hearing::new(true),
        SessionConfig::default(),
        Box::new(|_| ()),
    )
    .unwrap();
    session.use_models(Some(folder.models.clone())).unwrap();
    wait_for(&session, &[Stage::Turn]);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(session.downloaded_stages(), [Stage::Turn]);
    drop(session);
    assert_eq!(std::fs::read_dir(&folder.root).unwrap().count(), 3);
}
