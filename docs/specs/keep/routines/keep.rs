//! What outlives a task: notes, routines, and how they come about.

use super::{Outcome, Session, input::Interrupt, model::now};
use crate::ask::ask;
use crate::fastpath::{Control, control};
use crate::memory::{self, Heard};
use crate::routine::{called, cut, fill, has_gap, label, plain_gaps, tell, with_gaps, write_down};
use crate::snapshot::quote;
use crate::verify::Check;
use contract::keep::{Act, Deed, Note, Origin, Proof, Routine};
use contract::{
    Input, Snapshot,
    ui::{Phase, UiCommand, UiEvent},
    voice::VoiceEvent,
};
use serde::Deserialize;
use serde_json::json;
use tokio::{sync::mpsc::unbounded_channel, time::sleep};

const MOST_NOTES: usize = 200;
const MOST_ACTS: usize = 60;

const DISTIL: &str = include_str!("../prompt/distil.txt");
const NOTE: &str = include_str!("../prompt/note.txt");
const OVER: &[&str] = &[
    "thats it",
    "that s it",
    "thats all",
    "that s all",
    "done",
    "i am done",
    "im done",
    "finished",
    "all done",
    "fertig",
    "das wars",
    "das war s",
    "listo",
    "ya esta",
    "voila",
    "c est tout",
    "ecco",
    "fatto",
    "pronto",
    "e isso",
    "以上",
    "できた",
    "好了",
];

/// The last task that worked, until the next one.
pub(super) struct Lesson {
    /// The request, and what the person said after it.
    pub words: Vec<String>,
    pub acts: Vec<Act>,
    pub checks: Vec<Check>,
    pub summary: String,
    /// They changed their mind on the way, so some steps were for nothing.
    pub is_corrected: bool,
    pub by_hand: bool,
}

#[derive(Deserialize)]
struct Distilled {
    name: String,
    gaps: Vec<String>,
    fresh: Vec<usize>,
    drop: Vec<usize>,
}

fn stuck(summary: &str) -> Outcome {
    Outcome::Stuck {
        summary: summary.into(),
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Never used twice, also after something was erased.
fn new_id(prefix: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{prefix}{:x}", now.as_micros())
}

impl Session {
    /// Memory and routines, before anything else looks at the words. The inner error is what is left for a task.
    pub(super) async fn try_shelf(
        &mut self,
        words: &str,
    ) -> Result<Result<Outcome, String>, Interrupt> {
        let done = |summary: String| Outcome::Done {
            summary,
            verified: true,
        };
        let shelf = self.world.shelf.clone();
        let offer = self.offer.take();
        let just_kept = self.just_kept.take();
        Ok(Ok(match memory::heard(words) {
            Some(Heard::Keep { text, rest }) => match self.keep_note(&text) {
                Ok(()) if rest.is_empty() => done(format!("I’ll remember: {text}")),
                Ok(()) => return Ok(Err(rest)),
                Err(why) => stuck(&why),
            },
            Some(Heard::KeepOffer) => match offer {
                Some((_, text)) => match self.keep_note(&text) {
                    Ok(()) => done(format!("I’ll remember: {text}")),
                    Err(why) => stuck(&why),
                },
                None => stuck(
                    "Remember what? Say it in one sentence, such as “Remember that I use Safari”.",
                ),
            },
            Some(Heard::Forget { what }) => self.forget_one(&what),
            Some(Heard::ForgetAll) => {
                let id = self.next_id("m");
                self.phase(Phase::Driving);
                let seconds = self.config.pace.heads_up;
                self.send(UiEvent::HeadsUp {
                    id: id.clone(),
                    verb: "Erasing".into(),
                    target: "everything I remember about you".into(),
                    app: "Tippamitt".into(),
                    seconds: seconds.as_secs_f32(),
                });
                let objection = self.during(sleep(seconds)).await.err();
                self.send(UiEvent::HeadsUpOver {
                    id,
                    went_ahead: objection.is_none(),
                });
                if let Some(objection) = objection {
                    return Err(objection);
                }
                match shelf.set_memory(Default::default()) {
                    Ok(()) => done("Forgotten. I remember nothing about you now".into()),
                    Err(why) => stuck(&why),
                }
            }
            Some(Heard::Name { name }) if just_kept.is_some() => {
                let mut all = (*shelf.routines()).clone();
                let Some(r) = all.iter_mut().find(|r| Some(&r.id) == just_kept.as_ref()) else {
                    return Ok(Err(words.into()));
                };
                if r.by_hand {
                    r.say = cut(&name, &[]);
                }
                r.name.clone_from(&name);
                match shelf.set_routines(all) {
                    Ok(()) => done(format!("It is called “{name}” now")),
                    Err(why) => stuck(&why),
                }
            }
            Some(Heard::KeepRoutine { name }) => match self.last.take() {
                Some(lesson) => self.keep_routine(&lesson, name).await?,
                None => stuck(
                    "There is nothing to keep yet. Ask me for something, and tell me afterwards.",
                ),
            },
            Some(Heard::Watch { name }) => self.watch(name).await?,
            Some(Heard::Name { .. }) | None => {
                let routines = shelf.routines();
                let run = self.to_run.take().and_then(|(id, values)| {
                    let r = routines.iter().find(|r| r.id == id)?;
                    (values.len() == r.gaps.len())
                        .then(|| (r, values.into_iter().map(Some).collect()))
                });
                let Some((routine, values)) = run.or_else(|| called(words, &routines)) else {
                    return Ok(Err(words.into()));
                };
                // "Mum" has to be looked up in the memory first, and then the model does it with the routine as a hint.
                let memory = shelf.memory();
                let is_explained = |v: &str| {
                    let v = crate::words::telling(v);
                    memory
                        .notes
                        .iter()
                        .any(|n| crate::words::telling(&n.text).iter().any(|w| v.contains(w)))
                };
                let is_new = |(v, last): (&Option<String>, &String)| {
                    v.as_deref().is_some_and(|v| {
                        policy::normalise(v) != policy::normalise(last) && is_explained(v)
                    })
                };
                if values.iter().zip(&routine.gaps).any(is_new) {
                    return Ok(Err(words.into()));
                }
                self.replay(words, routine, values).await?
            }
        }))
    }

    pub(super) fn keep_note(&mut self, text: &str) -> Result<(), String> {
        let text = policy::clean(text);
        if policy::names_secret(&text) {
            return Err("I never keep passwords, codes or card numbers. A password manager does that better.".into());
        }
        if text.chars().count() > memory::LONGEST_NOTE {
            return Err(
                "That is a lot to remember. Say it in one sentence, or write it under Memory."
                    .into(),
            );
        }
        let mut m = (*self.world.shelf.memory()).clone();
        m.notes
            .retain(|n| policy::normalise(&n.text) != policy::normalise(&text));
        if m.notes.len() >= MOST_NOTES {
            return Err("My memory is full. Erase something under Memory first.".into());
        }
        m.notes.push(Note {
            id: new_id("m"),
            text: text.clone(),
            at: unix_now(),
        });
        self.world.shelf.set_memory(m)
    }

    fn forget_one(&mut self, what: &str) -> Outcome {
        let shelf = self.world.shelf.clone();
        let routines = shelf.routines();
        if let Some(id) = called(what, &routines).map(|(r, _)| r.id.clone()) {
            let (gone, rest): (Vec<Routine>, Vec<Routine>) =
                routines.iter().cloned().partition(|r| r.id == id);
            let name = gone.first().map(|r| r.name.clone()).unwrap_or_default();
            return match shelf.set_routines(rest) {
                Ok(()) => Outcome::Done {
                    summary: format!("Forgotten: the routine “{name}”"),
                    verified: true,
                },
                Err(why) => stuck(&why),
            };
        }
        let mut m = (*shelf.memory()).clone();
        match memory::meant(what, &m).as_slice() {
            [] => stuck("I have nothing like that in my memory."),
            [i] => {
                let gone = m.notes.remove(*i);
                if let Err(why) = shelf.set_memory(m) {
                    return stuck(&why);
                }
                Outcome::Done {
                    summary: format!("Forgotten: {}", gone.text),
                    verified: true,
                }
            }
            _ => stuck("Several things fit. Pick the one to erase under Memory."),
        }
    }

    // ---- Learning ----

    /// Add an input that landed to what may become a routine.
    pub(super) fn record(&mut self, input: &Input, screen: &Snapshot) {
        let name = |id: &str| {
            self.apps
                .iter()
                .find(|a| a.bundle_id == id)
                .map_or(id.into(), |a| a.name.clone())
        };
        let said = self.task.words.join(" ");
        let Some(mut act) = write_down(input, screen, &said, name) else {
            return;
        };
        let is_free = matches!(
            act,
            Act::Open { .. } | Act::OpenUrl { .. } | Act::Media { .. }
        );
        if !is_free && self.task.trace_app != screen.app.bundle_id {
            self.task.trace.push(Act::Open {
                app: screen.app.bundle_id.clone(),
                name: screen.app.name.clone(),
            });
            self.task.trace_app.clone_from(&screen.app.bundle_id);
        }
        match (&mut act, input) {
            (Act::Open { app, .. }, _) => self.task.trace_app.clone_from(app),
            (Act::Type { origin, .. }, Input::Type { text, .. }) => {
                if crate::routine::was_read(text, &said, &self.task.witness, origin.is_fixed()) {
                    *origin = Origin::Read;
                }
            }
            _ => {}
        }
        self.task.trace.push(act);
    }

    async fn keep_routine(
        &mut self,
        lesson: &Lesson,
        name: Option<String>,
    ) -> Result<Outcome, Interrupt> {
        let name_is_missing = name.is_none();
        let Some(routine) = self.learn(lesson, name).await? else {
            return Ok(stuck(
                "You changed your mind on the way, so I am not sure which steps count. Ask me for it once more, and then tell me to remember it.",
            ));
        };
        let summary = format!(
            "I’ll do it the same way when you say “{}”",
            fill(&routine.say, &routine.gaps)
        );
        let summary = if lesson.by_hand && name_is_missing {
            format!("{summary}. Say “call it” and a better name if you like")
        } else {
            summary
        };
        let id = routine.id.clone();
        let mut all = (*self.world.shelf.routines()).clone();
        // Taught again, it takes the place of the old one.
        let is_same = |r: &Routine| {
            policy::normalise(&fill(&r.say, &vec!["…".into(); r.gaps.len()]))
                == policy::normalise(&fill(&routine.say, &vec!["…".into(); routine.gaps.len()]))
        };
        all.retain(|r| !is_same(r));
        all.push(routine);
        Ok(match self.world.shelf.set_routines(all) {
            Ok(()) => {
                self.just_kept = Some(id);
                Outcome::Done {
                    summary,
                    verified: true,
                }
            }
            Err(why) => stuck(&why),
        })
    }

    /// Turn what was done into something that can be done again. Without an answer from the model it is kept as it was,
    /// or not at all if some of the steps were a mistake.
    async fn learn(
        &mut self,
        l: &Lesson,
        name: Option<String>,
    ) -> Result<Option<Routine>, Interrupt> {
        let request = l.words.join(". ");
        let listed: String = l
            .acts
            .iter()
            .enumerate()
            .map(|(i, a)| format!("{} {}\n", i + 1, tell(a, &[])))
            .collect();
        let numbers = json!({"type": "array", "maxItems": 30, "items": {"type": "integer", "minimum": 1, "maximum": l.acts.len().max(1)}});
        let schema = json!({
            "type": "object", "additionalProperties": false, "required": ["name", "gaps", "fresh", "drop"],
            "properties": {
                "name": {"type": "string", "maxLength": 60},
                "gaps": {"type": "array", "maxItems": 4, "items": {"type": "string", "maxLength": 120}},
                "fresh": numbers, "drop": numbers
            }
        });
        let question = format!("ASKED {}\nSTEPS\n{listed}", quote(&request, 1_000));
        let planner = self.world.planner.clone();
        let answer = self
            .during(ask::<Distilled>(
                &*planner, DISTIL, question, None, schema, 300,
            ))
            .await?;
        let mut d = match answer {
            Ok(d) => d,
            Err(_) if l.is_corrected => return Ok(None),
            Err(_) => Distilled {
                name: String::new(),
                gaps: plain_gaps(&request, &l.acts),
                fresh: vec![],
                drop: vec![],
            },
        };
        let mut acts = l.acts.clone();
        for i in &d.fresh {
            if let Some(Act::Type {
                origin: o @ Origin::Fixed,
                ..
            }) = acts.get_mut(i.wrapping_sub(1))
            {
                *o = Origin::Anew;
            }
        }
        // Never the last one, which is what it was all for.
        d.drop.retain(|i| *i < acts.len());
        let mut n = 0;
        acts.retain(|_| {
            n += 1;
            !d.drop.contains(&n)
        });
        let typed = |a: &Act| {
            if let Act::Type { text, .. } = a {
                fill(text, &[])
            } else {
                String::new()
            }
        };
        let is_anew = |a: &Act| {
            matches!(
                a,
                Act::Type {
                    origin: Origin::Anew,
                    ..
                }
            )
        };
        let mut gaps: Vec<String> = Vec::new();
        for g in d.gaps {
            let one = vec![g.clone()];
            let was_said = has_gap(&cut(&request, &one), 0)
                || (l.by_hand && l.acts.iter().any(|a| typed(a) == g));
            // A gap that no step uses would be ignored in silence.
            let is_used =
                acts.iter().any(is_anew) || with_gaps(&acts, &one) != with_gaps(&acts, &[]);
            if !g.trim().is_empty() && was_said && is_used && !gaps.contains(&g) {
                gaps.push(g);
            }
        }
        let first = l.words.first().cloned().unwrap_or_default();
        // A name that a model made up from labels on the screen would later count as the person's words. After watching,
        // it is the app and the day until the person says better.
        let made_up = Some(d.name).filter(|n| !l.by_hand && !n.trim().is_empty());
        let name = name.or(made_up).unwrap_or_else(|| {
            let app = l.acts.iter().find_map(|a| {
                if let Act::Open { name, .. } = a {
                    Some(name)
                } else {
                    None
                }
            });
            match app.filter(|_| l.by_hand) {
                Some(app) => format!("{app} on {}", chrono::Local::now().format("%-d %B")),
                None => policy::shorten(&request, 60),
            }
        });
        let mut routine = Routine {
            id: new_id("k"),
            say: phrase(&first, &name, &gaps, l.by_hand),
            name,
            gaps,
            acts,
            proofs: Vec::new(),
            done: Vec::new(),
            by_hand: l.by_hand,
            made: now(),
            stumbled: None,
            schedule: None,
        };
        // "Send … to …" would fit almost anything, so at least two words that say something have to stay. What does not
        // know its own words again can still be called by its name.
        let is_vague = |r: &Routine| {
            crate::words::telling(&fill(&r.say, &vec![" ".into(); r.gaps.len()])).len() < 2
        };
        let knows_itself = |r: &Routine| {
            let words = fill(&r.say, &r.gaps);
            let itself: Vec<String> = r.gaps.iter().map(|g| policy::normalise(g)).collect();
            called(&words, std::slice::from_ref(r)).is_some_and(|(_, v)| {
                v.iter()
                    .map(|v| policy::normalise(v.as_deref().unwrap_or_default()))
                    .eq(itself)
            })
        };
        while !routine.gaps.is_empty() && (is_vague(&routine) || !knows_itself(&routine)) {
            routine.gaps.pop();
            routine.say = phrase(&first, &routine.name, &routine.gaps, l.by_hand);
        }
        routine.acts = with_gaps(&routine.acts, &routine.gaps);
        routine.proofs = l
            .checks
            .iter()
            .map(|c| Proof {
                need: cut(&c.need, &routine.gaps),
                seen: cut(&c.seen, &routine.gaps),
            })
            .collect();
        routine.done = cut(&l.summary, &routine.gaps);
        Ok(Some(routine))
    }

    /// The person does it, and Tip writes down what they do. It ends with "that's it", a name, or the button.
    async fn watch(&mut self, mut name: Option<String>) -> Result<Outcome, Interrupt> {
        let (tell, mut deeds) = unbounded_channel::<Deed>();
        let watching = self
            .read(move |p| p.watch(Box::new(move |deed| _ = tell.send(deed))))
            .await?;
        let Ok(watching) = watching else {
            return Ok(stuck(
                "I cannot watch here. macOS has to let me use the whole Mac first.",
            ));
        };
        self.task.trace.clear();
        self.task.words.clear();
        self.phase(Phase::Yielded);
        self.send(UiEvent::Watching {
            steps: 0,
            last: String::new(),
        });
        while self.task.trace.len() < MOST_ACTS {
            let input = tokio::select! {
                biased;
                input = self.inputs.recv() => input,
                Some(deed) = deeds.recv() => {
                    if self.gate.may_read(&deed.screen.app) {
                        self.record(&deed.input, &deed.screen);
                        let last = self.task.trace.last().map(|a| label(a, &[])).unwrap_or_default();
                        self.send(UiEvent::Watching { steps: self.task.trace.len() as u32, last });
                    }
                    continue;
                }
            };
            use super::input::Inbound;
            match &input {
                Some(Inbound::Ui(UiCommand::Resume)) => break,
                Some(
                    Inbound::Ui(UiCommand::Submit { text })
                    | Inbound::Voice(VoiceEvent::Final { text }),
                ) => {
                    let text = text.trim();
                    if let Some(Heard::Name { name: given }) = memory::heard(text) {
                        name = Some(given);
                        break;
                    }
                    if OVER.contains(&policy::normalise(text).as_str()) {
                        break;
                    }
                    if control(text) == Some(Control::Stop) {
                        return Err(self.halt());
                    }
                    // What they say meanwhile explains what they do.
                    self.task.words.push(text.into());
                    self.phase(Phase::Yielded);
                    continue;
                }
                _ => {}
            }
            match self.sort(input) {
                Some(Interrupt::Speech | Interrupt::Held) | None => {}
                Some(other) => return Err(other),
            }
        }
        drop(watching);
        self.renew()?;
        if self.task.trace.is_empty() {
            return Ok(stuck("I saw nothing that I could do again."));
        }
        self.phase(Phase::Thinking);
        let mut words = std::mem::take(&mut self.task.words);
        words.insert(0, name.clone().unwrap_or_default());
        let lesson = Lesson {
            words,
            acts: std::mem::take(&mut self.task.trace),
            checks: vec![],
            summary: String::new(),
            is_corrected: false,
            by_hand: true,
        };
        self.keep_routine(&lesson, name).await
    }

    // ---- Offers ----

    /// After a correction: is there something in it for next time? Asked while the result is on screen.
    pub(super) fn look_for_an_offer(&mut self) {
        if !self.task.is_corrected || self.phase != Phase::Done {
            return;
        }
        let words = self.task.words.clone();
        let asked: String = words
            .iter()
            .map(|w| format!("{}\n", quote(w, 500)))
            .collect();
        let planner = self.world.planner.clone();
        self.offering.spawn(async move {
            #[derive(Deserialize)]
            struct Fact { fact: String }
            let schema = json!({"type": "object", "additionalProperties": false, "required": ["fact"], "properties": {"fact": {"type": "string", "maxLength": 120}}});
            let answer = ask::<Fact>(&*planner, NOTE, format!("SAID, in this order\n{asked}"), None, schema, 80).await.ok()?;
            let fact = policy::clean(&answer.fact);
            (memory::is_theirs(&fact, &words) && !policy::names_secret(&fact)).then_some(fact)
        });
    }

    pub(super) fn make_offer(&mut self, text: String) {
        let is_known = self
            .world
            .shelf
            .memory()
            .notes
            .iter()
            .any(|n| policy::normalise(&n.text) == policy::normalise(&text));
        if self.phase == Phase::Done && !is_known {
            let id = self.next_id("o");
            self.offer = Some((id.clone(), text.clone()));
            self.send(UiEvent::Offer { id, text });
        }
    }

    /// The button beside the offer.
    pub(super) fn accept_offer(&mut self, wanted: &str) {
        if let Some((_, text)) = self.offer.take_if(|(id, _)| id == wanted) {
            let said = match self.keep_note(&text) {
                Ok(()) => format!("I’ll remember: {text}"),
                Err(why) => why,
            };
            self.send(UiEvent::Say { text: said });
        }
    }
}

/// How a routine is called. What was shown by hand has only its name, and the gaps follow it.
fn phrase(request: &str, name: &str, gaps: &[String], by_hand: bool) -> contract::keep::Phrase {
    if !by_hand {
        return cut(request, gaps);
    }
    use contract::keep::Piece;
    let mut out = vec![Piece::Text(name.into())];
    for i in 0..gaps.len() {
        out.extend([Piece::Text(" ".into()), Piece::Gap(i)]);
    }
    out
}
