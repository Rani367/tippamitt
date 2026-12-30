//! For somebody who only types no microphone is opened, whatever is asked for.

use super::*;

fn switch(rig: &mut Rig, on: bool) {
    rig.engine.hearing.set(on);
}

#[test]
fn nothing_opens_the_microphone_and_nobody_calls_that_a_failure() {
    let mut rig = Rig::new(&["open", "notes"]);
    switch(&mut rig, false);
    rig.engine.warm_up();
    assert!(!rig.get(|w| w.is_loaded), "nobody is going to speak");
    for mode in [Mode::PushToTalk, Mode::HandsFree] {
        rig.start(mode);
        rig.speak(300);
        rig.engine.join(mode, rig.now);
        rig.engine.hold(rig.now);
        rig.speak(300);
        rig.finish();
        rig.quiet(1_000);
    }
    rig.engine
        .wait_for_name(Some(Box::new(FakeCheck(rig.world.clone()))));
    rig.quiet(2_000);
    assert_eq!(rig.get(|w| w.opens), 0);
    let ended = VoiceEvent::Ended {
        reason: EndedReason::Stopped,
    };
    assert_eq!(rig.take_events(), vec![ended; 4]);
    assert!(rig.is_idle());
}

#[test]
fn an_open_microphone_closes_at_once_and_half_a_sentence_leads_to_nothing() {
    for mode in [Mode::PushToTalk, Mode::HandsFree] {
        let mut rig = Rig::new(&["delete", "all", "my", "files"]);
        rig.engine.warm_up();
        assert!(rig.get(|w| w.is_loaded));
        rig.start(mode);
        rig.speak(700);
        assert!(rig.is_open());
        rig.take_events();
        switch(&mut rig, false);
        rig.speak(10);
        assert!(!rig.is_open(), "with the next look, {mode:?}");
        assert!(!rig.get(|w| w.is_loaded));
        rig.speak(1_000);
        let events = rig.take_events();
        let ended = VoiceEvent::Ended {
            reason: EndedReason::Stopped,
        };
        assert_eq!(events.last(), Some(&ended));
        assert!(events.contains(&closed()));
        let is_known = |e: &VoiceEvent| {
            matches!(
                e,
                VoiceEvent::Final { .. } | VoiceEvent::Failed { .. } | VoiceEvent::Paused { .. }
            )
        };
        assert!(!events.iter().any(is_known), "{events:?}");
    }
}

#[test]
fn a_sentence_that_is_still_being_worked_out_is_dropped_as_well() {
    let mut rig = Rig::new(&["delete", "all", "my", "files"]);
    rig.set(|w| w.never_final = true);
    rig.start(Mode::PushToTalk);
    rig.speak(900);
    rig.finish();
    rig.quiet(300);
    assert!(!rig.is_open());
    rig.take_events();
    switch(&mut rig, false);
    rig.engine.stop_hearing(rig.now);
    rig.set(|w| w.never_final = false);
    rig.quiet(1_000);
    let ended = VoiceEvent::Ended {
        reason: EndedReason::Stopped,
    };
    assert_eq!(rig.take_events(), [ended]);
}

/// Opening takes a moment, in which the person may choose otherwise.
#[test]
fn a_microphone_that_was_just_opening_does_not_stay() {
    struct Slow(FakeInput, Hearing);
    impl AudioInput for Slow {
        fn open(&mut self, leave: Leave) -> Result<InputFormat, VoiceError> {
            let format = self.0.open(leave);
            self.1.set(false);
            format
        }
        fn read(&mut self, out: &mut Vec<f32>) -> Result<(), VoiceError> {
            self.0.read(out)
        }
        fn moved(&mut self) -> bool {
            false
        }
        fn close(&mut self) -> Result<(), VoiceError> {
            self.0.close()
        }
        fn is_open(&self) -> bool {
            self.0.is_open()
        }
    }
    let mut rig = Rig::new(&["hello"]);
    let slow = Slow(FakeInput(rig.world.clone()), rig.engine.hearing.clone());
    rig.engine.parts.input = Box::new(slow);
    rig.start(Mode::HandsFree);
    assert!(!rig.is_open());
    rig.quiet(100);
    let ended = VoiceEvent::Ended {
        reason: EndedReason::Stopped,
    };
    assert_eq!(rig.take_events(), [ended], "nobody saw it open");
}

#[test]
fn whoever_speaks_again_is_heard_again() {
    let mut rig = Rig::new(&["open", "notes"]);
    switch(&mut rig, false);
    rig.start(Mode::HandsFree);
    rig.quiet(100);
    switch(&mut rig, true);
    rig.engine.prepare_to_hear();
    assert!(rig.get(|w| w.is_loaded));
    rig.take_events();
    rig.start(Mode::PushToTalk);
    rig.speak(600);
    rig.finish();
    rig.quiet(500);
    let said = VoiceEvent::Final {
        text: "open notes".into(),
    };
    assert!(rig.take_events().contains(&said));
}

/// Through the front door, with its own thread.
#[test]
fn the_session_follows_the_switch() {
    let world = Shared::default();
    let hearing = Hearing::new(true);
    let session = VoiceSession::spawn(
        parts(&world),
        hearing.clone(),
        SessionConfig::default(),
        sink(&world),
    )
    .unwrap();
    let wait_until = |what: &str, test: &dyn Fn(&World) -> bool| {
        let began = Instant::now();
        while !test(&world.lock().unwrap()) {
            assert!(began.elapsed() < Duration::from_secs(5), "never: {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    session.start(Mode::HandsFree).unwrap();
    wait_until("open", &|w| w.open);
    hearing.set(false);
    session.follow_hearing().unwrap();
    wait_until("closed", &|w| !w.open);
    session.start(Mode::HandsFree).unwrap();
    session.wait_for_name(true).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(world.lock().unwrap().opens, 1);
    hearing.set(true);
    session.follow_hearing().unwrap();
    wait_until("loaded", &|w| w.is_loaded);
}
