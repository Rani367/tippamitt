//! Tip at work in a loud room: a real voice session with the real recogniser hears a pretended room, and the real harness
//! works through a list meanwhile. Nothing plays a sound, no microphone opens and no model thinks.

#[path = "../../harness/tests/common/mod.rs"]
mod mac;
mod room;

use contract::ui::{Phase, UiCommand, UiEvent};
use harness::{JournalEvent, Pace};
use mac::{el, rig_with, steps};
use room::{Around, Ears, around, lines_of, person_says, seconds, spoken};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};

/// Nobody in the room has this voice.
const PERSON: &str = "Samantha";
/// When the room gets loud. Their request is over by then.
const LOUD_FROM: f32 = 4.0;

/// What somebody would have seen and what it cost.
struct Work {
    requests: usize,
    cancelled: u32,
    clicks: usize,
    /// Everything that broke into the work, with its second.
    broke_in: Vec<(f32, String)>,
    /// What went to the model as a correction.
    corrections: Vec<(f32, String)>,
}

/// The person asks for something, the room gets loud, and he works in it for as long as it lasts. A task that was stopped
/// begins again, and one that was held goes on.
async fn work(
    ears: &Ears,
    request: &[f32],
    loud: &[f32],
    speaks_up: Option<(f32, &[f32], f32)>,
) -> Work {
    let mut sound = vec![0.0; (LOUD_FROM * voice::RATE as f32) as usize];
    sound.extend(loud);
    person_says(&mut sound, 0.5, request, 0.0);
    if let Some((from, words, louder)) = speaks_up {
        person_says(&mut sound, from, words, louder);
    }
    let until = Duration::from_secs_f32(seconds(sound.len()) + 3.0);
    let mut rig = rig_with(
        |m| _ = m.open("Notes", "List", vec![el("button", "Page 1")]),
        |c| {
            let quick = c.pace;
            c.pace = Pace {
                settle: quick.settle,
                poll: quick.poll,
                ..Pace::default()
            };
            c.limits.turns = 10_000;
        },
    );
    let created = Instant::now();
    // Every page leads to the next one, so he gets on and never has a reason to ask.
    let page = AtomicUsize::new(1);
    rig.mac.on(move |_, m| {
        m.window().elements[0].name = format!("Page {}", page.fetch_add(1, SeqCst) + 1);
        None
    });
    // About a second for each answer, as a real one takes.
    *rig.model.pace.lock().unwrap() = Duration::from_millis(300);
    rig.always(|v| {
        let shows = |l: &&str| {
            let l = l.trim_start_matches(['+', '~', ' ']);
            l.starts_with('r') && l.contains(" button \"Page ")
        };
        let line = v.all.lines().rev().find(shows).unwrap();
        let page = line.split('"').nth(1).unwrap();
        steps(&[format!(
            r#"{{"op":"click","on":"{page}","r":"{}"}}"#,
            v.r(page)
        )])
    });
    let (ears, handle) = (ears.clone(), rig.handle.clone());
    let (session, began) = tokio::task::spawn_blocking(move || {
        handle.command(UiCommand::StartListening);
        ears.listen(sound, Box::new(move |event| handle.voice(event)))
    })
    .await
    .unwrap();
    let end = tokio::time::Instant::from_std(began + until);
    let mut has_begun = false;
    while let Ok(Some(event)) = tokio::time::timeout_at(end, rig.events.recv()).await {
        match event {
            UiEvent::Phase {
                phase: Phase::Thinking,
                ..
            } => has_begun = true,
            UiEvent::Phase {
                phase: Phase::Resting,
                ..
            } if has_begun => rig.say("go through the list"),
            UiEvent::Phase {
                phase: Phase::Yielded,
                ..
            } => rig.handle.command(UiCommand::Resume),
            _ => {}
        }
    }
    assert!(
        has_begun,
        "the request was not heard:\n{}",
        rig.handle.export_journal()
    );
    drop(session);
    let since = began.duration_since(created).as_secs_f32();
    let journal = rig.handle.journal();
    let of = |wanted: JournalEvent| -> Vec<(f32, String)> {
        let entries = journal
            .iter()
            .filter(|e| e.event == wanted && !e.text.contains("cut short"));
        entries
            .map(|e| (e.at_ms as f32 / 1_000.0 - since, e.text.clone()))
            .collect()
    };
    Work {
        requests: rig.model.turn_count(),
        cancelled: rig.model.cancelled.load(SeqCst),
        clicks: rig.mac.inputs(),
        broke_in: of(JournalEvent::Interrupted),
        corrections: of(JournalEvent::Words),
    }
}

/// A television beside him changes nothing, and the person is heard as ever once it is quiet.
#[tokio::test(flavor = "multi_thread")]
async fn a_television_costs_nothing_and_the_person_is_heard() {
    let Some(ears) = Ears::of_this_mac() else {
        return;
    };
    let length = 18 * voice::RATE as usize;
    let mut news = around(Around::News, &lines_of(Around::News, 4), -6.0);
    news.resize(length, 0.0);
    let quiet = vec![0.0; length];
    let request = spoken(PERSON, "Go through the list.");
    let (stop, correction) = (
        spoken(PERSON, "Stop!"),
        spoken(PERSON, "No, the other one."),
    );
    let at = LOUD_FROM + 6.0;
    let (in_quiet, beside_the_news, stopped, corrected) = tokio::join!(
        work(&ears, &request, &quiet, None),
        work(&ears, &request, &news, None),
        work(&ears, &request, &quiet, Some((at, &stop, 0.0))),
        work(&ears, &request, &quiet, Some((at, &correction, 0.0))),
    );
    assert!(in_quiet.broke_in.is_empty(), "{:?}", in_quiet.broke_in);
    let news = beside_the_news;
    assert!(
        news.broke_in.is_empty() && news.corrections.is_empty(),
        "{:?}",
        news.broke_in
    );
    // Two computers would not count the same either.
    let few = in_quiet.requests / 10 + 1;
    assert!(
        news.requests.abs_diff(in_quiet.requests) <= few,
        "{} {}",
        news.requests,
        in_quiet.requests
    );
    assert!(news.clicks.abs_diff(in_quiet.clicks) <= few);

    let over = at + seconds(stop.len());
    let (when, _) = stopped
        .broke_in
        .iter()
        .find(|(_, w)| w == "stopped")
        .expect("a stop");
    // The recogniser may have more to do beside other tests. Alone it takes a third of a second.
    assert!((at..over + 1.5).contains(when), "{when} after {over}");
    let (_, words) = corrected.corrections.first().expect("a correction");
    assert!(words.contains("other one"), "{words}");
}

/// Prints what the documents say about loud rooms. Takes some minutes:
/// `cargo test -p integration --test loud_room -- --ignored --nocapture`, with `ROOM=film`, `news`, `chat`, `crowd` or `song`
/// and `LEVELS=-12,-6,0` in decibels against a person half a metre away.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement"]
async fn how_often_the_room_breaks_in_and_the_person_is_missed() {
    let Some(ears) = Ears::of_this_mac() else {
        return;
    };
    let what = match std::env::var("ROOM").as_deref() {
        Ok("news") => Around::News,
        Ok("chat") => Around::Chat,
        Ok("crowd") => Around::Crowd,
        Ok("song") => Around::Song,
        Ok("quiet") => Around::Quiet,
        _ => Around::Film,
    };
    let levels = std::env::var("LEVELS").unwrap_or("-6".into());
    let levels: Vec<f32> = levels.split(',').map(|l| l.parse().unwrap()).collect();
    let request = Arc::new(spoken(PERSON, "Go through the list."));
    let lines = lines_of(what, usize::MAX);
    for level in levels {
        let mut loud = around(what, &lines, level);
        if loud.is_empty() {
            loud = vec![0.0; 100 * voice::RATE as usize];
        }
        // The room alone, in parts that run beside each other.
        let parts: Vec<Vec<f32>> = loud
            .chunks(50 * voice::RATE as usize)
            .map(<[f32]>::to_vec)
            .collect();
        let mut all = Vec::new();
        for some in parts.chunks(5) {
            let jobs: Vec<_> = some
                .iter()
                .map(|part| {
                    let (ears, request, part) = (ears.clone(), request.clone(), part.clone());
                    tokio::spawn(async move { work(&ears, &request, &part, None).await })
                })
                .collect();
            for job in jobs {
                all.push(job.await.unwrap());
            }
        }
        let minutes = seconds(loud.len()) / 60.0;
        let sum = |f: fn(&Work) -> usize| all.iter().map(f).sum::<usize>();
        println!(
            "{what:?} {level:+} dB, {minutes:.1} min alone: broke in {} times ({:.1} in ten minutes), {} corrections, {} requests, {} cancelled, {} clicks",
            sum(|w| w.broke_in.len()),
            sum(|w| w.broke_in.len()) as f32 * 10.0 / minutes,
            sum(|w| w.corrections.len()),
            sum(|w| w.requests),
            sum(|w| w.cancelled as usize),
            sum(|w| w.clicks),
        );
        for w in &all {
            w.broke_in
                .iter()
                .chain(&w.corrections)
                .for_each(|(at, what)| println!("    {at:5.1} {what}"));
        }
        // The person in it.
        let voices = [PERSON, "Aman", "Kathy", "Junior", "Eddy (English (UK))"];
        let mut jobs = Vec::new();
        for (v, voice) in voices.into_iter().enumerate() {
            for (w, words) in ["Stop.", "No, the other one.", "To Friday, not Thursday."]
                .into_iter()
                .enumerate()
            {
                let own = Arc::new(spoken(voice, "Go through the list."));
                let said = spoken(voice, words);
                let from = (v * 3 + w) * 23 * voice::RATE as usize
                    % (loud.len() - 14 * voice::RATE as usize);
                let part = loud[from..from + 14 * voice::RATE as usize].to_vec();
                // Nobody is always equally loud.
                let louder = [0.0, 3.0, -3.0][(v + w) % 3];
                let at = LOUD_FROM + 7.0;
                let over = at + seconds(said.len());
                jobs.push((
                    voice,
                    words,
                    over,
                    ears.clone(),
                    own,
                    part,
                    said,
                    louder,
                    at,
                ));
            }
        }
        let (mut missed, mut late) = ([0; 2], [Vec::new(), Vec::new()]);
        while !jobs.is_empty() {
            let some: Vec<_> = jobs.drain(..jobs.len().min(5)).collect();
            let some =
                some.into_iter()
                    .map(|(voice, words, over, ears, own, part, said, louder, at)| {
                        tokio::spawn(async move {
                            (
                                voice,
                                words,
                                over,
                                at,
                                work(&ears, &own, &part, Some((at, &said, louder))).await,
                            )
                        })
                    });
            for job in some.collect::<Vec<_>>() {
                let (voice, words, over, at, work) = job.await.unwrap();
                let is_stop = words == "Stop.";
                let after = |t: f32| (at + 0.1..over + 3.0).contains(&t);
                let acted = if is_stop {
                    work.broke_in
                        .iter()
                        .find(|(t, w)| after(*t) && w == "stopped")
                        .map(|(t, _)| *t)
                } else {
                    let key = if words.contains("other") {
                        "other"
                    } else {
                        "riday"
                    };
                    let arrived = work
                        .corrections
                        .iter()
                        .any(|(t, w)| after(*t - 2.0) && w.contains(key));
                    let began = work
                        .broke_in
                        .iter()
                        .find(|(t, _)| after(*t))
                        .map(|(t, _)| *t);
                    began.filter(|_| arrived)
                };
                match acted {
                    Some(t) => late[usize::from(!is_stop)].push(t - over),
                    None => missed[usize::from(!is_stop)] += 1,
                }
                println!(
                    "    {voice} {words} {:?} {:?} {:?}",
                    acted.map(|t| t - over),
                    work.broke_in,
                    work.corrections
                );
            }
        }
        late.iter_mut().for_each(|l| l.sort_by(f32::total_cmp));
        println!(
            "{what:?} {level:+} dB, somebody speaks up: stop missed {} of 5, after {:.2?} s; correction missed {} of 10, after {:.2?} s",
            missed[0], late[0], missed[1], late[1]
        );
    }
}
