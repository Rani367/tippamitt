//! What the person wants kept: memory and routines, in two private files.

use super::{
    clock, lock,
    notes::{Kept, Places},
};
use crate::types::{self, Fault};
use chrono::Local;
use contract::{
    keep::{Last, Memory, Note, Piece, Routine, Schedule, Shelf},
    say,
};
use harness::{LONGEST_INSTRUCTIONS, LONGEST_NOTE, fill, label, refusal};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::Notify;

const MOST_NOTES: usize = 200;
const LONGEST_NAME: usize = 60;
/// How many erased routines can be brought back.
const MOST_ERASED: usize = 20;

/// `routines.json`. Entries that this version cannot read, for example from a newer one, are carried along unchanged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "OnDisk", into = "OnDisk")]
struct RoutineFile {
    routines: Arc<Vec<Routine>>,
    others: Vec<Value>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct OnDisk {
    routines: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Entry {
    Known(Box<Routine>),
    Other(Value),
}

impl From<OnDisk> for RoutineFile {
    fn from(file: OnDisk) -> Self {
        let (mut routines, mut others) = (Vec::new(), Vec::new());
        for entry in file.routines {
            match entry {
                Entry::Known(routine) => routines.push(*routine),
                Entry::Other(value) => others.push(value),
            }
        }
        if !others.is_empty() {
            tracing::warn!("{} routines cannot be read and are kept", others.len());
        }
        Self {
            routines: Arc::new(routines),
            others,
        }
    }
}

impl From<RoutineFile> for OnDisk {
    fn from(file: RoutineFile) -> Self {
        let known = Arc::unwrap_or_clone(file.routines).into_iter();
        Self {
            routines: known
                .map(|r| Entry::Known(Box::new(r)))
                .chain(file.others.into_iter().map(Entry::Other))
                .collect(),
        }
    }
}

pub struct Files {
    memory: Kept<Memory>,
    routines: Kept<RoutineFile>,
    changed: Notify,
    /// Routines that were erased on the page, with their places, until the app ends.
    erased: Mutex<Vec<(usize, Routine)>>,
}

fn unix(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn gone() -> Fault {
    Fault::new(say!("This routine is gone."))
}

impl Files {
    pub fn open(places: &Places) -> Self {
        Self {
            memory: Kept::open(places.memory.clone()),
            routines: Kept::open(places.routines.clone()),
            changed: Notify::new(),
            erased: Mutex::default(),
        }
    }

    /// While Tippamitt is being removed, so that a task that is cut short does not bring the files back.
    pub fn close(&self, closed: bool) {
        self.memory.close(closed);
        self.routines.close(closed);
    }

    /// Resolves after the routines have changed.
    pub async fn changed(&self) {
        self.changed.notified().await;
    }

    /// The only way to change the routines. A time that is new begins now, whoever set it, so nothing runs for the past.
    fn change<R>(
        &self,
        change: impl FnOnce(&mut Vec<Routine>) -> Result<R, Fault>,
    ) -> Result<R, Fault> {
        let result = self.routines.try_change(|file| {
            let mut next = (*file.routines).clone();
            let result = change(&mut next)?;
            begin_new_times(&file.routines, &mut next, unix(SystemTime::now()));
            file.routines = Arc::new(next);
            Ok(result)
        })?;
        self.changed.notify_one();
        Ok(result)
    }

    // For the pages.

    pub fn save_memory(&self, memory: Memory) -> Result<Memory, Fault> {
        self.memory.try_change(|now| {
            *now = checked(memory, now, SystemTime::now())?;
            Ok(now.clone())
        })
    }

    pub fn shown(&self) -> Vec<types::Routine> {
        self.routines().iter().map(shown).collect()
    }

    pub fn save_routine(
        &self,
        id: &str,
        name: &str,
        schedule: Option<types::Schedule>,
    ) -> Result<types::Routine, Fault> {
        let name = policy::clean(name);
        if name.is_empty() {
            return Err(Fault::new(say!("A routine needs a name.")));
        }
        if name.chars().count() > LONGEST_NAME {
            return Err(Fault::new(say!(
                "That name is too long. Use at most {n} letters.",
                n = LONGEST_NAME
            )));
        }
        self.change(|list| {
            let routine = list.iter_mut().find(|r| r.id == id).ok_or_else(gone)?;
            if routine.name != name {
                // What was shown by hand has no words of its own but its name.
                if routine.by_hand {
                    routine.say = vec![Piece::Text(name.clone())];
                }
                routine.name = name;
            }
            routine.schedule = match schedule {
                Some(schedule) if !schedule.days.is_empty() => Some(timed(schedule, routine)?),
                _ => None,
            };
            Ok(shown(routine))
        })
    }

    pub fn remove_routine(&self, id: &str) -> Result<(), Fault> {
        self.change(|list| {
            let at = list.iter().position(|r| r.id == id).ok_or_else(gone)?;
            Ok((at, list.remove(at)))
        })
        .map(|removed| {
            let mut erased = lock(&self.erased);
            erased.push(removed);
            let extra = erased.len().saturating_sub(MOST_ERASED);
            erased.drain(..extra);
        })
    }

    /// Takes back [`Self::remove_routine`]. Its time begins again now, so nothing runs for the past.
    pub fn restore_routine(&self, id: &str) -> Result<types::Routine, Fault> {
        let last = {
            let erased = lock(&self.erased);
            let at = erased.iter().rposition(|(_, r)| r.id == id);
            at.map(|at| erased[at].clone()).ok_or_else(gone)?
        };
        let (at, routine) = last;
        let back = self.change(|list| {
            // Taught again meanwhile.
            if !list.iter().any(|r| r.id == id) {
                list.insert(at.min(list.len()), routine);
            }
            list.iter().find(|r| r.id == id).map(shown).ok_or_else(gone)
        })?;
        lock(&self.erased).retain(|(_, r)| r.id != id);
        Ok(back)
    }

    // For the clock.

    /// The time of this routine is dealt with up to `handled`, and `last` tells how, if it did not run.
    pub fn handle(&self, id: &str, handled: u64, last: Option<Last>) -> Result<(), Fault> {
        self.change(|list| {
            // Erased a moment ago, and then nothing is left to do.
            let Some(routine) = list.iter_mut().find(|r| r.id == id) else {
                return Ok(());
            };
            if let Some(schedule) = &mut routine.schedule {
                schedule.handled = handled;
            }
            if last.is_some() {
                routine.last = last;
            }
            Ok(())
        })
    }
}

impl Shelf for Files {
    fn memory(&self) -> Arc<Memory> {
        self.memory.share()
    }

    fn routines(&self) -> Arc<Vec<Routine>> {
        self.routines.share().routines.clone()
    }

    fn set_memory(&self, memory: Memory) -> Result<(), String> {
        self.memory.change(|now| *now = memory).map_err(|f| f.0)
    }

    fn set_routines(&self, routines: Vec<Routine>) -> Result<(), String> {
        self.change(|now| {
            *now = routines;
            Ok(())
        })
        .map_err(|f| f.0)
    }
}

/// What the person wrote on the page, tidied up. Only new words are looked at closely, so that something old never
/// stands in the way of a change elsewhere.
fn checked(memory: Memory, before: &Memory, now: SystemTime) -> Result<Memory, Fault> {
    // The same words are refused when they are spoken. Only the length is put in another way here.
    let not_secret = |text: &str| match refusal(text, usize::MAX) {
        Some(why) => Err(Fault::new(why)),
        None => Ok(()),
    };
    if memory.instructions != before.instructions {
        if memory.instructions.chars().count() > LONGEST_INSTRUCTIONS {
            return Err(Fault::new(say!(
                "That is too long for me. Use at most {n} letters.",
                n = LONGEST_INSTRUCTIONS
            )));
        }
        not_secret(&memory.instructions)?;
    }
    let mut notes: Vec<Note> = Vec::with_capacity(memory.notes.len());
    let mut ids = HashSet::new();
    for (i, mut note) in memory.notes.into_iter().enumerate() {
        if !before.notes.iter().any(|n| n.text == note.text) {
            note.text = policy::clean(&note.text);
            if note.text.chars().count() > LONGEST_NOTE {
                return Err(Fault::new(say!(
                    "That is a lot to remember. Put it in one sentence of at most {n} letters.",
                    n = LONGEST_NOTE
                )));
            }
            not_secret(&note.text)?;
        }
        if note.text.is_empty() {
            continue;
        }
        if note.id.is_empty() || ids.contains(&note.id) {
            let micros = now.duration_since(UNIX_EPOCH).unwrap_or_default();
            note.id = format!("m{:x}-{i}", micros.as_micros());
        }
        if note.at == 0 {
            note.at = unix(now);
        }
        ids.insert(note.id.clone());
        // Said again, it takes the place of the old one.
        let words = policy::normalise(&note.text);
        notes.retain(|n| policy::normalise(&n.text) != words);
        notes.push(note);
    }
    if notes.len() > MOST_NOTES && notes.len() > before.notes.len() {
        return Err(Fault::new(say!(
            "My memory is full. Erase something first."
        )));
    }
    Ok(Memory {
        instructions: memory.instructions,
        notes,
    })
}

fn timed(schedule: types::Schedule, routine: &Routine) -> Result<Schedule, Fault> {
    let at = clock::time(&schedule.at)
        .ok_or_else(|| Fault::new(say!("That is no time of day. Write it like 16:00.")))?;
    let mut days = schedule.days;
    days.sort_unstable();
    days.dedup();
    if days.iter().any(|d| *d > 6) {
        return Err(Fault::new(say!("Choose days of the week.")));
    }
    let values: Vec<String> = schedule.values.iter().map(|v| policy::clean(v)).collect();
    // Nobody is there to answer when the time comes.
    if values.len() != routine.gaps.len() || values.iter().any(String::is_empty) {
        return Err(Fault::new(say!(
            "Fill in every gap first, because I cannot ask you when the time comes."
        )));
    }
    Ok(Schedule {
        days,
        at: at.format("%H:%M").to_string(),
        values,
        handled: 0,
    })
}

fn begin_new_times(before: &[Routine], after: &mut [Routine], now: u64) {
    for routine in after {
        let old = before.iter().find(|r| r.id == routine.id);
        let old = old.and_then(|r| r.schedule.as_ref());
        if let Some(new) = &mut routine.schedule {
            let same = old.filter(|o| o.days == new.days && o.at == new.at);
            // Somebody may still hold the list from before the last run.
            new.handled = new.handled.max(same.map_or(now, |o| o.handled));
        }
    }
}

/// How the page shows it.
fn shown(routine: &Routine) -> types::Routine {
    types::Routine {
        id: routine.id.clone(),
        name: routine.name.clone(),
        say: routine.say.clone(),
        gaps: routine.gaps.clone(),
        steps: routine
            .acts
            .iter()
            .map(|act| label(act, &routine.gaps))
            .collect(),
        schedule: routine.schedule.as_ref().map(|s| types::Schedule {
            days: s.days.clone(),
            at: s.at.clone(),
            values: s.values.clone(),
        }),
        next: clock::next(routine, &Local::now()),
        last: routine.last,
        stumbled: routine.stumbled.map(|step| step + 1),
    }
}

/// Names that the person is likely to say because they have told Tip about them: routines, what stood in their gaps, and
/// the words of notes that begin with a capital.
pub fn names(shelf: &dyn Shelf) -> Vec<String> {
    let mut names = Vec::new();
    for routine in shelf.routines().iter() {
        names.push(routine.name.clone());
        names.extend(routine.gaps.iter().cloned());
    }
    for note in &shelf.memory().notes {
        let words = note
            .text
            .split(|c: char| !c.is_alphanumeric() && !"-'’".contains(c));
        names.extend(
            words
                .filter(|w| w.starts_with(char::is_uppercase))
                .map(str::to_owned),
        );
    }
    names
}

/// The sentence that asks for this routine with these values. `None` if a value is missing.
pub fn request(routine: &Routine, values: &[String]) -> Option<String> {
    let is_whole =
        values.len() == routine.gaps.len() && values.iter().all(|v| !v.trim().is_empty());
    is_whole.then(|| fill(&routine.say, values))
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::keep::{Act, End};
    use std::{fs, path::Path};

    fn note(id: &str, text: &str) -> Note {
        Note {
            id: id.into(),
            text: text.into(),
            at: 5,
        }
    }

    fn routine(id: &str) -> Routine {
        Routine {
            id: id.into(),
            name: "Weekly report".into(),
            say: vec![Piece::Text("send the report to ".into()), Piece::Gap(0)],
            gaps: vec!["Sam".into()],
            acts: vec![Act::Key {
                keys: "cmd+n".into(),
            }],
            proofs: vec![],
            done: vec![],
            by_hand: false,
            made: String::new(),
            stumbled: None,
            schedule: None,
            last: None,
        }
    }

    fn fridays(value: &str) -> types::Schedule {
        types::Schedule {
            days: vec![4],
            at: "16:00".into(),
            values: vec![value.into()],
        }
    }

    fn open(dir: &Path) -> Files {
        Files::open(&Places::new(dir))
    }

    fn handled(files: &Files) -> u64 {
        let routines = files.routines();
        routines[0].schedule.as_ref().unwrap().handled
    }

    #[test]
    fn an_erased_routine_comes_back_in_its_place_and_runs_for_nothing_past() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::open(&Places::new(dir.path()));
        let mut first = routine("k1");
        first.stumbled = Some(0);
        files
            .set_routines(vec![first, routine("k2"), routine("k3")])
            .unwrap();
        files
            .save_routine("k1", "Weekly report", Some(fridays("Sam")))
            .unwrap();
        let handled = |files: &Files| {
            let schedule = files.routines()[0].schedule.clone();
            schedule.unwrap().handled
        };
        let before = handled(&files);
        files.remove_routine("k1").unwrap();
        assert_eq!(files.routines().len(), 2);
        assert!(files.restore_routine("k2").is_err(), "it was never erased");
        let back = files.restore_routine("k1").unwrap();
        assert_eq!(
            (back.stumbled, files.routines()[0].id.as_str()),
            (Some(1), "k1")
        );
        assert!(handled(&files) >= before);
        assert!(files.restore_routine("k1").is_err(), "once is enough");
        assert_eq!(files.routines().len(), 3);
        // It is on disk again as well.
        assert_eq!(Files::open(&Places::new(dir.path())).routines().len(), 3);
    }

    #[test]
    fn both_lists_survive_a_restart_and_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let files = open(dir.path());
        let memory = Memory {
            instructions: "Keep mails short.".into(),
            notes: vec![note("m1", "Sam means Sam Okafor")],
        };
        files.set_memory(memory.clone()).unwrap();
        files.set_routines(vec![routine("k1")]).unwrap();
        let again = open(dir.path());
        assert_eq!(*again.memory(), memory);
        assert_eq!(*again.routines(), [routine("k1")]);
        for name in ["memory.json", "routines.json"] {
            let mode = fs::metadata(dir.path().join(name)).unwrap().permissions();
            assert_eq!(mode.mode() & 0o777, 0o600, "{name}");
        }
    }

    #[test]
    fn an_entry_from_a_newer_version_is_carried_along_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("routines.json");
        let mut newer = serde_json::to_value(routine("k2")).unwrap();
        newer["acts"] = serde_json::json!([{ "op": "teleport", "to": [1, { "deep": null }] }]);
        let list = serde_json::json!({ "routines": [newer, routine("k1")] });
        fs::write(&path, list.to_string()).unwrap();

        let files = open(dir.path());
        assert_eq!(*files.routines(), [routine("k1")]);
        files.save_routine("k1", "Other", None).unwrap();
        files.set_routines(vec![]).unwrap();
        let left: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(left, serde_json::json!({ "routines": [newer] }));
    }

    #[test]
    fn a_full_disk_says_so_and_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("file"), "").unwrap();
        let files = open(&dir.path().join("file"));
        let why = files.set_routines(vec![routine("k1")]).unwrap_err();
        assert!(why.contains("Check that the disk is not full"), "{why}");
        assert!(files.routines().is_empty());
    }

    #[test]
    fn nothing_comes_back_once_it_is_closed() {
        let dir = tempfile::tempdir().unwrap();
        let files = open(dir.path());
        files.close(true);
        assert!(files.set_routines(vec![routine("k1")]).is_err());
        assert!(
            files
                .save_memory(Memory {
                    instructions: "x".into(),
                    notes: vec![]
                })
                .is_err()
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn the_page_cannot_keep_secrets_or_novels() {
        let dir = tempfile::tempdir().unwrap();
        let files = open(dir.path());
        let with = |instructions: &str, notes: Vec<Note>| Memory {
            instructions: instructions.into(),
            notes,
        };
        for bad in [
            with("My password is hunter2", vec![]),
            with(&"x".repeat(LONGEST_INSTRUCTIONS + 1), vec![]),
            with("", vec![note("", "The password for the bank is tulip")]),
            with("", vec![note("", &"x".repeat(LONGEST_NOTE + 1))]),
            with(
                "",
                (0..=MOST_NOTES)
                    .map(|i| note("", &format!("Fact {i}")))
                    .collect(),
            ),
        ] {
            assert!(files.save_memory(bad).is_err());
        }
        assert_eq!(*files.memory(), Memory::default());
        // An old one does not stand in the way of the rest.
        let old = with("", vec![note("m1", "My password manager is good")]);
        files.set_memory(old.clone()).unwrap();
        let mut next = old;
        next.instructions = "Keep mails short.".into();
        assert_eq!(files.save_memory(next.clone()), Ok(next));
    }

    #[test]
    fn new_notes_get_an_id_and_a_date_and_the_same_words_stand_there_once() {
        let dir = tempfile::tempdir().unwrap();
        let files = open(dir.path());
        let mut fresh = note("", "  Mum means\nRuth Okafor ");
        fresh.at = 0;
        let saved = files
            .save_memory(Memory {
                instructions: String::new(),
                notes: vec![
                    note("m1", "I use Spark"),
                    fresh.clone(),
                    note("m1", "Sam is my brother"),
                    note("m4", " "),
                    note("m5", "i use spark."),
                ],
            })
            .unwrap();
        let texts: Vec<&str> = saved.notes.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(
            texts,
            ["Mum means Ruth Okafor", "Sam is my brother", "i use spark."]
        );
        let ids: HashSet<&str> = saved.notes.iter().map(|n| n.id.as_str()).collect();
        assert!(ids.len() == 3 && !ids.contains(""));
        assert!(saved.notes[0].at > 0);
    }

    #[test]
    fn a_time_begins_when_it_is_set_whoever_sets_it() {
        let dir = tempfile::tempdir().unwrap();
        let files = open(dir.path());
        let start = unix(SystemTime::now());
        let mut taught = routine("k1");
        taught.schedule = Some(Schedule {
            days: vec![0],
            at: "08:00".into(),
            values: vec!["Sam".into()],
            handled: 0,
        });
        files.set_routines(vec![taught.clone()]).unwrap();
        assert!(handled(&files) >= start, "said to Tip");

        files.handle("k1", start + 900, None).unwrap();
        files.set_routines(vec![taught]).unwrap();
        assert_eq!(handled(&files), start + 900, "from an older list");

        let saved = files
            .save_routine("k1", "Report", Some(fridays("Dana")))
            .unwrap();
        assert!(handled(&files) < start + 900 && handled(&files) >= start);
        assert!(saved.next.is_some_and(|next| next > start));
        files.handle("k1", start + 900, None).unwrap();
        files
            .save_routine("k1", "Report", Some(fridays("Eli")))
            .unwrap();
        assert_eq!(handled(&files), start + 900, "only another value");
    }

    #[test]
    fn a_schedule_has_to_be_whole() {
        let dir = tempfile::tempdir().unwrap();
        let files = open(dir.path());
        files.set_routines(vec![routine("k1")]).unwrap();
        let with = |change: fn(&mut types::Schedule)| {
            let mut schedule = fridays("Dana");
            change(&mut schedule);
            files.save_routine("k1", "Report", Some(schedule))
        };
        assert!(with(|s| s.at = "25:00".into()).is_err());
        assert!(with(|s| s.days = vec![7]).is_err());
        assert!(with(|s| s.values = vec![" ".into()]).is_err());
        assert!(with(|s| s.values = vec![]).is_err());
        assert!(files.save_routine("k1", " ", None).is_err());
        assert!(files.save_routine("k9", "Report", None).is_err());
        assert_eq!(*files.routines(), [routine("k1")], "nothing was half done");
        // No day is the same as never.
        assert_eq!(with(|s| s.days = vec![]).unwrap().schedule, None);
        let tidy = with(|s| (s.days, s.at) = (vec![4, 0, 4], "9:05".into())).unwrap();
        let schedule = tidy.schedule.unwrap();
        assert_eq!((schedule.days, schedule.at.as_str()), (vec![0, 4], "09:05"));
    }

    #[test]
    fn what_was_shown_by_hand_is_asked_for_by_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let files = open(dir.path());
        let mut shown = routine("k1");
        (shown.by_hand, shown.gaps) = (true, vec![]);
        shown.say = vec![Piece::Text("Mail on 29 December".into())];
        files.set_routines(vec![shown, routine("k2")]).unwrap();
        files.save_routine("k1", "Tidy up", None).unwrap();
        files.save_routine("k2", "Report", None).unwrap();
        let routines = files.routines();
        assert_eq!(routines[0].say, [Piece::Text("Tidy up".into())]);
        assert_eq!(routines[1].say, routine("k2").say, "learnt from words");
    }

    #[test]
    fn an_erased_routine_is_gone_from_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let files = open(dir.path());
        files
            .set_routines(["a", "b"].map(routine).to_vec())
            .unwrap();
        files.remove_routine("a").unwrap();
        assert!(files.remove_routine("a").is_err());
        assert_eq!(*open(dir.path()).routines(), [routine("b")]);
    }

    #[test]
    fn a_missed_time_is_noted_on_the_routine() {
        let dir = tempfile::tempdir().unwrap();
        let files = open(dir.path());
        files.set_routines(vec![routine("k1")]).unwrap();
        files
            .save_routine("k1", "Report", Some(fridays("Dana")))
            .unwrap();
        let last = Last {
            at: 7,
            end: End::Missed,
        };
        files.handle("k1", u64::MAX, Some(last)).unwrap();
        assert_eq!(files.shown()[0].last, Some(last));
        files.handle("erased meanwhile", 1, None).unwrap();
    }

    #[test]
    fn the_recogniser_hears_of_routines_and_of_names_in_notes() {
        let dir = tempfile::tempdir().unwrap();
        let files = open(dir.path());
        files.set_routines(vec![routine("k1")]).unwrap();
        files
            .set_memory(Memory {
                instructions: String::new(),
                notes: vec![note("m1", "mum means Ruth Okafor, my mother")],
            })
            .unwrap();
        assert_eq!(names(&files), ["Weekly report", "Sam", "Ruth", "Okafor"]);
    }
}
