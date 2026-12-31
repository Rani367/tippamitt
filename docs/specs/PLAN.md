# The plan for the four features

Merges [hands-and-eyes.md](hands-and-eyes.md), [show-me.md](show-me.md), [memory-and-routines.md](memory-and-routines.md) and [voice-and-languages.md](voice-and-languages.md). Those four say how each feature works. **This file decides the types, the prompt, the order and who writes which file, and wins wherever they differ.** AUTONOMY.md wins over all of them: nothing here adds a question, a card or a warning.

**`keep/`, which these files mention, was removed on 31 December 2026.** It held prototypes that are built by now, and recordings of a system voice that may not be passed on. The last commit with it is `4688a11`.

| | State on 29 December 2026 |
|---|---|
| Step 0 for `contract`, `policy`, `harness`, `control` and `evals` | Written as a script and run on a copy of the current crates. All five compile together. Passed: all tests of `contract`, `policy`, `harness` and `evals`, among them the 40 tasks with the scripted planner, and the library tests of `control`. No model was run |
| The finished modules in `keep/step0/harness-modules/` (`route`, `lesson`, `memory`, `routine`, `share`, `tongues`) | Compiled and tested together, in the same copy |
| The drawn lines, the drag, the detector for the name, the check of the name | Compiled and tested in their own prototypes, see each file. The stream compiles and was never started |
| `bridge.ts` and the companion's `state.ts` | Written. They pass the type checker, their tests are not written |
| Step 0 for the rest of `ui`, and for `app`, `voice` and `integration` | Listed in section 7, not written |
| Everything on a real desktop, and everything that a model has to do | Not tried by anybody |

## 1. What was decided

### Conflicts

| Conflict | Decision |
|---|---|
| `Waiting` meant "Tip waits for Join" in one file and "Tip listens for its name" in another | `UiEvent::Waits` and `NameWatch` |
| `Mark` was a drawing in one file and a way to find a control in another | `marks::Mark` and `keep::Spot`. `Place` became `Anchor`, because `policy::Place` exists. `Until` became `Cue`, because `policy::Until` exists |
| Three files changed how `begin` reads a request, each in its own order | One function, `route`, for the final words, for answers begun early and for early commands. Finished, section 4 |
| Its tests found a real fault: "send the weekly report to Sam **when the export is done**" ran the routine at once, with "Sam when the export is done" as the recipient | "when", "once", "until" and the like end a value now, in six languages |
| `Context::task` got a flag from one file and a language from another | `Asked { is_lesson, answer_in }`. For English work the block is what it was, to the letter |
| Esc clears a drawing and sent `Stop`. Stop ends every wait. So wiping off a circle would have ended the wait for a download | Clearing a drawing is not Stop, and is not sent to the harness |
| Closing a hollow that was opened by accident would have ended every wait, too | Only Stop during work, "stop" and "stop waiting" end them |
| Something that was waited for could report its result in the middle of another task, and nobody would have seen either | The click happens at once, the result is shown after that of the task in hand |
| The takeover watch would have ended every lesson at the first movement of the mouse | One rule for all features, section 3 |
| `Aside` forgot what had already been sent, so a task that waits could have sent the same letter twice | `Aside` is the whole request, in one struct, `Work` |
| Three files changed `policy` at the same time as its owner | One script that merges all of it into the files of the day. It was run several times while those files were changing |
| `AppInfo` got a list of names, so the same app would no longer have been equal to itself | `Perceive::other_names()`, which only `route` sees |
| The new prompt text for moving files dropped sentences that had been tuned on the exam | They stay, and the text for `drag` stands before them |
| "Answer in Hebrew" meant that `evidence` is Hebrew, and two guards against false claims look for English verbs | voice-and-languages.md, section 4, "The proof at the end" |
| Side questions from three files, and an engine with one place | One rule, section 6 |
| New texts in English while another file wraps all texts for translation | `say!` and `t` exist from step 0, and everything new is written with them |

### Changed while joining

| Change | Why |
|---|---|
| No Models page, no `engine_mode`, no `pace`, and no button to add a language, neither in the pages nor in the bridge | AUTONOMY.md, "For everyone". Sections 2, 3 and 8 below still show them |
| `restoreRoutine`, `version`, and `stumbled` in `Routine` are new in the bridge | An erased routine is erased at once and can still be brought back. The page tells where Tip had to find another way |
| `Pace::reaction`: a stop within a second after work has turned into waiting ends the wait as well | Whoever pressed Stop saw Tip at work. Section 3 left such a wait alone |
| `Config::notes_budget` and `Config::has_prompt_cache` | The rules for small Macs in section 6 |
| A lesson proves its end | show-me.md, section 5 |
| `evals opinion --tcp HOST:PORT` measures the second opinion | It is switched on once 95 of 100 are right, and nobody has run it with a model yet |

### Cut

| Cut | Why |
|---|---|
| Reading only the changed parts of a window, and handing out an older view during tasks | 40 ms are not worth the risk of pressing on what is no longer there. Kept in `keep/cut/` |
| Drags onto the Dock | Deleting has a key. Took a trait method, a kind of owner, a role and a rule with it |
| `hold` | Nearly nothing on a Mac needs it |
| `AppInfo.also`, a table of all phrases | Not needed |
| Showing a half-read translation as "Draft" | Looks worse than English. A language is offered from the day on which a native reader has read it |

### Later, because something has to be known first

| | Waits for |
|---|---|
| Learning by watching the person's hands | Whether macOS 27.3 names keys without the input-monitoring permission. Learning from what Tip did comes first and is enough for FINISH.md |
| The second opinion on final steps in other languages | 95 of 100 right on `requests.tsv` with the real model |
| The switch for "Hey Tippamitt" | More voices, then the gate in voice-and-languages.md, section 3. It hears 77% now, and only synthetic voices were tried |
| Spanish, French, German and Japanese pages | Native readers |

## 2. The contract

Ready to copy: `keep/step0/contract-src/`. `action.rs` has 22 operations. New methods of `Perceive` have a default that says that they are not possible, so a fake implements only what it needs.

### `action.rs`

```diff
@@
 
-use crate::{Ref, WindowRef};
+use crate::{Ref, Shape, WindowRef};
 use serde::{Deserialize, Serialize};
@@
 
+/// What a wait is for.
+#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(rename_all = "snake_case")]
+pub enum Cue {
+    Appears,
+    Gone,
+    /// Anything in the window.
+    Changes,
+    Download,
+}
+
+/// What to do once it has come.
+#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(rename_all = "snake_case")]
+pub enum Then {
+    Tell,
+    Click,
+    GoOn,
+}
+
 #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
@@
     },
+    /// Pick up `r` and put it down on `to`, which is called `onto`.
+    Drag {
+        r: Ref,
+        onto: String,
+        to: Ref,
+    },
+    /// Mark words. Empty means all of it, `start … end` everything between.
+    Select {
+        r: Ref,
+        text: String,
+    },
+    /// Set a slider, in percent of its way.
+    Slide {
+        r: Ref,
+        to: u8,
+    },
+    /// Point at it and stay.
+    Hover {
+        r: Ref,
+    },
     /// Menu bar path, outermost first.
@@
     },
+    /// Wait as long as it takes. The Mac and Tip are free meanwhile.
+    Watch {
+        until: Cue,
+        text: String,
+        then: Then,
+    },
     /// Point something out to the person without acting.
@@
         r: Ref,
+        mark: Shape,
         note: String,
@@
             self,
-            Step::Find { .. } | Step::Look { .. } | Step::Ask { .. } | Step::Done { .. }
+            Step::Find { .. }
+                | Step::Look { .. }
+                | Step::Watch { .. }
+                | Step::Ask { .. }
+                | Step::Done { .. }
         )
@@
         | Step::Scroll { r, .. }
+        | Step::Drag { r, .. }
+        | Step::Select { r, .. }
+        | Step::Slide { r, .. }
+        | Step::Hover { r }
         | Step::Show { r, .. } = &mut self
@@
             | Step::Scroll { r, .. }
+            | Step::Drag { r, .. }
+            | Step::Select { r, .. }
+            | Step::Slide { r, .. }
+            | Step::Hover { r }
             | Step::Show { r, .. } => Some(*r),
@@
             ),
+            step("drag", json!({"r": r, "onto": text(50), "to": r})),
+            step("select", json!({"r": r, "text": text(200)})),
             step(
+                "slide",
+                json!({"r": r, "to": {"type": "integer", "minimum": 0, "maximum": 100}}),
+            ),
+            step("hover", json!({"r": r})),
+            step(
                 "menu",
@@
             step("look", json!({"what": text(160)})),
-            step("show", json!({"r": r, "note": text(120)})),
+            step(
+                "watch",
+                json!({"until": {"enum": ["appears", "gone", "changes", "download"]}, "text": text(120), "then": {"enum": ["tell", "click", "go_on"]}}),
+            ),
+            step(
+                "show",
+                json!({"r": r, "mark": {"enum": ["circle", "arrow", "underline", "number"]}, "note": text(60)}),
+            ),
             step("ask", json!({"question": text(240)})),
```

### `world.rs`

```diff
@@
     WindowInfo, WindowRef,
+    keep::{ByHand, Deed},
 };
@@
     },
+    Drag {
+        from: Target,
+        to: Target,
+        /// The app that receives it.
+        into: AppInfo,
+    },
+    Select {
+        target: Target,
+        text: String,
+    },
+    Slide {
+        target: Target,
+        to: u8,
+    },
+    Hover {
+        target: Target,
+    },
     Menu {
@@
 /// What the person's hands are doing. Says nothing about what they type.
-#[derive(Clone, Copy, Debug, PartialEq, Eq)]
+#[derive(Clone, Copy, Debug, Default, PartialEq)]
 pub struct Entry {
@@
     pub since_touch: Duration,
+    /// How often each button was let go since the Mac started.
+    pub left: u32,
+    pub right: u32,
+    pub pointer: Point,
 }
 
+/// What [`Perceive::watch`] looks at.
+#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
+pub enum Watched {
+    Window(WindowRef),
+    Downloads,
+}
+
+#[derive(Clone, Debug, PartialEq)]
+pub enum Notice {
+    /// Look again. Says nothing about what changed.
+    Changed,
+    /// The window is closed or its app has quit.
+    Gone,
+    Download {
+        id: u64,
+        name: String,
+        share: Option<f32>,
+        state: Loading,
+    },
+}
+
+#[derive(Clone, Copy, Debug, PartialEq, Eq)]
+pub enum Loading {
+    Running,
+    Finished,
+    /// Cancelled, failed, or the browser quit.
+    Ended,
+}
+
+pub type Tell = Box<dyn Fn(Notice) + Send + Sync>;
+
+/// What a method answers on a Mac, real or pretend, that does not have it.
+fn missing<T>(what: &str) -> Result<T, ControlError> {
+    Err(ControlError::Failed {
+        message: format!("{what} is not possible here"),
+    })
+}
+
 /// Read-only perception. Calls block, so run them off the UI and async threads.
@@
     fn app_for_url(&self, url: &str) -> Result<AppInfo, ControlError>;
-    /// Tells when a hand-off is over. Reads no field and no key, and returns at once.
+    /// What the person's hands are doing. Reads no field and no key, needs no permission, and returns at once.
     fn entry(&self) -> Entry;
+
+    /// Apps under the names they have in the person's other languages. Empty if there are none.
+    fn other_names(&self) -> Vec<AppInfo> {
+        Vec::new()
+    }
+    /// Like `snapshot`, for one window that may be behind others. Does not count as the window that keys are judged for.
+    fn snapshot_of(&self, window: WindowRef, deadline: Duration) -> Result<Snapshot, ControlError> {
+        let _ = (window, deadline);
+        missing("reading a window behind others")
+    }
+    /// The app and window that a reference belongs to.
+    fn home_of(&self, r: Ref) -> Result<(AppInfo, WindowRef), ControlError> {
+        Err(ControlError::StaleRef { r })
+    }
+    /// Calls `tell` whenever something may have changed, from any thread, until the result is dropped.
+    fn watch(&self, what: Watched, tell: Tell) -> Result<Box<dyn Send>, ControlError> {
+        let _ = (what, tell);
+        missing("waiting for something")
+    }
+    /// Tells what the person does with their own hands from now on, until the result is dropped. Reads no key without a
+    /// modifier, except return, tab, escape and the arrows, and no secure field.
+    fn by_hand(&self, seen: Box<dyn Fn(Deed) + Send + Sync>) -> Result<ByHand, ControlError> {
+        let _ = seen;
+        missing("learning by watching")
+    }
 }
```

### `ui.rs`

```diff
@@
 
+/// One thing that Tip waits for, in words for the person.
+#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
+pub struct Wait {
+    pub id: String,
+    pub words: String,
+}
+
+/// Why Tip does not listen for its name although it was asked to.
+#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(rename_all = "snake_case")]
+pub enum NameOff {
+    /// Another app uses a microphone.
+    InUse,
+    Locked,
+    /// Low Power Mode.
+    Power,
+    /// There is no other microphone than a Bluetooth one.
+    Bluetooth,
+    NoAccess,
+}
+
 #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
@@
         frame: Option<Rect>,
+        /// Where the mitt carries it, for a drag.
+        to: Option<Point>,
     },
@@
     },
+    /// Everything Tip waits for, each time it changes. A fact of its own, whatever the phase is.
+    Waits {
+        items: Vec<Wait>,
+    },
+    /// What Tip waited for has come, and a piece of work of its own begins. `request` is what the person had asked for.
+    Happened {
+        request: String,
+    },
+    /// Something is drawn on the screen, or nothing is any more. A fact of its own.
+    Drawing {
+        on: bool,
+    },
+    /// The person wants to learn it and works with their own hands, so nobody "takes over". Sent when it begins and ends.
+    Lesson {
+        on: bool,
+    },
+    /// The next step of a lesson, which is for the person. The phase is `Yielded`.
+    YourTurn {
+        id: String,
+        number: u32,
+        text: String,
+    },
+    /// Tip watches the person do something, to learn it. The phase is `Yielded`. `last` is the newest step, or empty.
+    Learning {
+        steps: u32,
+        last: String,
+    },
+    /// Something worth remembering, from the person's own words. Not a question: it goes when the result goes.
+    Offer {
+        id: String,
+        text: String,
+    },
+    /// The microphone is open for Tip's name and nothing else. `off` says why not, when it was asked to be. A fact of its
+    /// own.
+    NameWatch {
+        on: bool,
+        off: Option<NameOff>,
+    },
 }
@@
     },
+    /// Give up one of the things in the last `Waits`.
+    StopWaiting {
+        id: String,
+    },
+    /// Remember what the last `Offer` says.
+    Remember {
+        id: String,
+    },
+    /// Run a routine from the list or because its time has come. One value for each gap.
+    Run {
+        routine: String,
+        values: Vec<String>,
+    },
 }
```

### `voice.rs` and `lib.rs`

```diff
@@
     },
+    /// The microphone is open only to hear Tip's name, or no longer. Sent before `Mic`.
+    NameWatch {
+        on: bool,
+    },
+    /// The name was heard, and the person goes on speaking.
+    Called,
+    /// The language of the words that follow, such as `he-IL`. Before the first `Partial` in it, and before typed words.
+    Language {
+        code: String,
+    },
     /// Speech output started or ended.
@@
 pub mod action;
+pub mod keep;
+pub mod marks;
 pub mod model;
@@
 pub mod voice;
+pub mod words;
 pub mod world;
@@
 pub use action::*;
+pub use marks::*;
 pub use model::*;
```

### `marks.rs`, new

```rust
//! Drawing over other apps. It only draws, and never touches what is under it.

use crate::{AppInfo, Direction, Rect, Ref};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Circle,
    Arrow,
    Underline,
    Number,
}

/// What a mark belongs to.
#[derive(Clone, Debug, PartialEq)]
pub enum Anchor {
    Element(Ref),
    /// Something that is carried: a loop at the start and an arrow to the end.
    Way(Ref, Ref),
    /// The deepest part of the way that can be seen now: the title in the menu bar, or the item once the menu is open.
    Menu {
        app: AppInfo,
        path: Vec<String>,
    },
    /// A slip without a line, at the bottom of the front window. For keys.
    Window,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// Unique within a session. Also decides how the hand wobbles.
    pub id: u32,
    pub at: Anchor,
    pub shape: Shape,
    /// Empty for none.
    pub note: String,
    pub number: Option<u32>,
    /// A step of a lesson: Tip's mitt stays with it, and it is ticked off rather than taken away.
    pub is_step: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sight {
    At(Rect),
    /// Scrolled out of its list. This way lies the thing.
    Beyond(Direction),
    /// Covered, minimised, on another desktop, or in a menu that is closed.
    Hidden,
    /// It is no longer in the app.
    Gone,
}

pub trait Draw: Send + Sync {
    /// What is to be on the screen now. Marks with a known id stay as they are. An empty list clears at once.
    fn draw(&self, marks: Vec<Mark>);
    /// The person has done this step: tick it off, then take it away.
    fn tick(&self, id: u32);
    /// How each mark was last seen. Returns at once, and is empty when nothing is drawn.
    fn sights(&self) -> Vec<(u32, Sight)>;
}

/// Draws nothing, for tests and for the demo.
#[derive(Debug, Default)]
pub struct NoDraw;

impl Draw for NoDraw {
    fn draw(&self, _: Vec<Mark>) {}
    fn tick(&self, _: u32) {}
    fn sights(&self) -> Vec<(u32, Sight)> {
        Vec::new()
    }
}
```

### `keep.rs`, new

```rust
//! What the person wants kept between tasks. Only their own words ever become a note.

use crate::{MediaAction, TypeMode};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub instructions: String,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub text: String,
    /// Unix seconds.
    pub at: u64,
}

/// Text with gaps. In JSON a list of strings and numbers: `["send the report to ", 0]`.
pub type Phrase = Vec<Piece>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Piece {
    Text(String),
    Gap(usize),
}

/// How to find a control again: by what it is and what it is called, never by where it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    pub role: String,
    pub name: Phrase,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identifier: Option<String>,
    /// Words of its row, or beside it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beside: Phrase,
    /// The list or bar it stands in. Tells a folder in the sidebar from one in the window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

/// Where typed text comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// The same each time, apart from its gaps.
    #[default]
    Fixed,
    /// Depends on the day or on the words. A short question to the model writes it anew.
    Anew,
    /// Was read on the screen, so somebody has to look again.
    Read,
}
impl Origin {
    pub fn is_fixed(&self) -> bool {
        *self == Self::Fixed
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Act {
    Open {
        app: String,
        name: String,
    },
    Click {
        at: Spot,
        /// For a switch: how it was afterwards. If it is so already, a click would undo it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<bool>,
    },
    DoubleClick {
        at: Spot,
    },
    RightClick {
        at: Spot,
    },
    Type {
        at: Spot,
        text: Phrase,
        mode: TypeMode,
        #[serde(default, skip_serializing_if = "Origin::is_fixed")]
        origin: Origin,
    },
    Key {
        keys: String,
    },
    /// Only done if the next control is not in view.
    Scroll {
        at: Spot,
        dir: crate::Direction,
    },
    Drag {
        at: Spot,
        to: Spot,
    },
    Select {
        at: Spot,
        text: Phrase,
    },
    Slide {
        at: Spot,
        to: u8,
    },
    Hover {
        at: Spot,
    },
    Menu {
        path: Vec<Phrase>,
    },
    OpenUrl {
        url: Phrase,
    },
    Media {
        action: MediaAction,
    },
    /// Found by sight, so only the model can do it again.
    Sight {
        what: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof {
    pub need: Phrase,
    pub seen: Phrase,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routine {
    pub id: String,
    pub name: String,
    pub say: Phrase,
    /// What stood in each gap last time.
    pub gaps: Vec<String>,
    pub acts: Vec<Act>,
    /// What showed last time that it had worked. Checked again after every run.
    pub proofs: Vec<Proof>,
    /// How the result is put, such as `["The report went to ", 0]`.
    pub done: Phrase,
    /// The person showed it with their own hands.
    #[serde(default)]
    pub by_hand: bool,
    /// The day it was taught, as the model reads it.
    #[serde(default)]
    pub made: String,
    /// The step that did not fit last time. If the same one fails again, the way that worked instead is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stumbled: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<Last>,
}

/// How the last run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Last {
    /// Unix seconds.
    pub at: u64,
    pub end: End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Checked,
    NotChecked,
    Stopped,
    Stuck,
    /// Its time came and went, because the Mac was busy, asleep or off.
    Missed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    /// Monday is 0.
    pub days: Vec<u8>,
    /// Such as `16:00`.
    pub at: String,
    /// What goes into the gaps.
    pub values: Vec<String>,
    /// Unix seconds of the last time that it ran or was given up.
    #[serde(default)]
    pub handled: u64,
}

/// One thing that the person did by hand, as if Tip had done it, with the window as it was just before.
#[derive(Clone, Debug)]
pub struct Deed {
    pub input: crate::Input,
    pub screen: Arc<crate::Snapshot>,
}

/// Ends the watching when it is dropped.
pub type ByHand = Box<dyn Send>;

pub trait Shelf: Send + Sync {
    fn memory(&self) -> Arc<Memory>;
    fn routines(&self) -> Arc<Vec<Routine>>;
    fn set_memory(&self, memory: Memory) -> Result<(), String>;
    fn set_routines(&self, routines: Vec<Routine>) -> Result<(), String>;
}

/// Keeps everything in memory, for tests and exams.
#[derive(Debug, Default)]
pub struct Drawer(Mutex<(Arc<Memory>, Arc<Vec<Routine>>)>);

impl Drawer {
    fn get(&self) -> MutexGuard<'_, (Arc<Memory>, Arc<Vec<Routine>>)> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Shelf for Drawer {
    fn memory(&self) -> Arc<Memory> {
        self.get().0.clone()
    }
    fn routines(&self) -> Arc<Vec<Routine>> {
        self.get().1.clone()
    }
    fn set_memory(&self, memory: Memory) -> Result<(), String> {
        self.get().0 = Arc::new(memory);
        Ok(())
    }
    fn set_routines(&self, routines: Vec<Routine>) -> Result<(), String> {
        self.get().1 = Arc::new(routines);
        Ok(())
    }
}
```

### `words.rs`, new

`say!("Clicked “{name}” in {app}", name = label, app = app)`. The files in `assets/words/` start as `{}`, and everything is English until they are filled.

```rust
//! Everything a person reads, in their language. The English sentence is the key, so the code stays readable, English
//! needs no file, and what is missing shows in English. No I/O: the files are part of the program.

use serde::Deserialize;
use std::{
    collections::HashMap,
    sync::{
        LazyLock,
        atomic::{AtomicU8, Ordering},
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tongue {
    #[default]
    En,
    He,
    Es,
    Fr,
    De,
    Ja,
}

impl Tongue {
    pub const ALL: [Self; 6] = [Self::En, Self::He, Self::Es, Self::Fr, Self::De, Self::Ja];

    /// The first of the person's languages, given as `he-IL`, that we have.
    pub fn of(languages: &[String]) -> Self {
        let one = |l: &String| match l.split(['-', '_']).next()? {
            "en" => Some(Self::En),
            "he" | "iw" => Some(Self::He),
            "es" => Some(Self::Es),
            "fr" => Some(Self::Fr),
            "de" => Some(Self::De),
            "ja" => Some(Self::Ja),
            _ => None,
        };
        languages.iter().find_map(one).unwrap_or_default()
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Entry {
    One(String),
    /// By the number called `n`: `one`, `two` and `other`.
    Counted(HashMap<String, String>),
}

type Words = HashMap<String, Entry>;

static NOW: AtomicU8 = AtomicU8::new(0);
static ALL: LazyLock<[Words; 6]> = LazyLock::new(|| {
    macro_rules! file {
        ($name:literal) => {
            // A test reads every file, so a broken one never ships. Without it there is still English.
            serde_json::from_str(include_str!(concat!("../../../assets/words/", $name))).unwrap_or_default()
        };
    }
    [
        Words::new(),
        file!("he.json"),
        file!("es.json"),
        file!("fr.json"),
        file!("de.json"),
        file!("ja.json"),
    ]
});

/// Once at the start, and when the setting changes.
pub fn set(tongue: Tongue) {
    NOW.store(tongue as u8, Ordering::Relaxed);
}

/// Use [`say!`](crate::say), which finds the names for you.
pub fn tr(english: &'static str, with: &[(&str, &dyn std::fmt::Display)]) -> String {
    fill(&ALL[NOW.load(Ordering::Relaxed) as usize], english, with)
}

fn fill(words: &Words, english: &'static str, with: &[(&str, &dyn std::fmt::Display)]) -> String {
    let value = |name: &str| {
        with.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.to_string())
    };
    let text = match words.get(english) {
        Some(Entry::One(text)) => text,
        Some(Entry::Counted(forms)) => {
            let form = match value("n").as_deref() {
                Some("1") => "one",
                Some("2") => "two",
                _ => "other",
            };
            forms
                .get(form)
                .or_else(|| forms.get("other"))
                .map_or(english, String::as_str)
        }
        None => english,
    };
    // One pass, so that a value with braces in it is left alone.
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let known = after
            .split_once('}')
            .and_then(|(name, next)| Some((value(name)?, next)));
        match known {
            Some((value, next)) => {
                out.push_str(&value);
                rest = next;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out + rest
}

/// `say!("Could not press “{name}” in {app}", name = label, app = app)`
#[macro_export]
macro_rules! say {
    ($english:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::words::tr($english, &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),*])
    };
}
```

### Beside the contract

```rust
// harness/src/world.rs, built in four places: app, evals, harness/tests/common, integration/tests/rig
pub struct World { /* … */ pub draw: Arc<dyn Draw>, pub shelf: Arc<dyn Shelf> }

// harness/src/context.rs
pub struct Asked<'a> { pub is_lesson: bool, pub answer_in: Option<&'a str> }
impl Context {
    pub fn new(apps: &[AppInfo], locale: &str, memory: &Memory) -> Self;   // from package F
    pub fn task(&mut self, words: &str, now: &str, asked: Asked<'_>);
    pub fn sync(&mut self, memory: &Memory, words: &str);                   // from package F
}

// policy::Gate
pub fn set_aside(&mut self) -> Aside;
pub fn take_up(&mut self, aside: Aside, epoch: Epoch);
pub fn add_notes<'a>(&mut self, notes: impl Iterator<Item = &'a str>);
pub fn repeats_their_hand(&mut self, on: bool);
// with the second opinion, later
pub fn speaks(&mut self, language: &str);
pub fn second_opinion(&self) -> Option<Request>;
pub fn take_opinion(&mut self, epoch: Epoch, answer: &str);
```

## 3. The bridge and the companion

Ready to copy: `keep/step0/bridge.ts`. It passes the type checker.

```diff
@@
 
+/** One thing that Tip waits for, in words for the person. */
+export interface Wait { id: string; words: string }
+/** Why Tip does not listen for its name although it was asked to. */
+export type NameOff = "in_use" | "locked" | "power" | "bluetooth" | "no_access";
+
 export type UiEvent =
@@
   | { type: "say"; text: string }
-  | { type: "aim"; label: string; at: Point; frame: Rect | null }
+  /** With `to`, the mitt carries it there. */
+  | { type: "aim"; label: string; at: Point; frame: Rect | null; to: Point | null }
   | { type: "landed"; ok: boolean }
@@
   /** Speech while practice is on. Never part of a task. */
-  | { type: "practice"; listening: boolean; committed: string; tentative: string; done: boolean };
+  | { type: "practice"; listening: boolean; committed: string; tentative: string; done: boolean }
+  /** Everything Tip waits for, each time it changes. A fact of its own, whatever the phase is. */
+  | { type: "waits"; items: Wait[] }
+  /** What Tip waited for has come, and a piece of work of its own begins. `request` is what the person had asked for. */
+  | { type: "happened"; request: string }
+  /** Something is drawn on the screen, or nothing is any more. A fact of its own. */
+  | { type: "drawing"; on: boolean }
+  /** The person is being taught, and works with their own hands. */
+  | { type: "lesson"; on: boolean }
+  /** The next step of a lesson, which is for the person. The phase is `yielded`. `resume` skips it. */
+  | { type: "your_turn"; id: string; number: number; text: string }
+  /** Tip watches the person, to learn from them. The phase is `yielded`. `resume` keeps it, `stop` forgets it. */
+  | { type: "learning"; steps: number; last: string }
+  /** Something worth remembering, in the person's own words. It goes when the result goes. */
+  | { type: "offer"; id: string; text: string }
+  /** The microphone is open for Tip's name and nothing else. A fact of its own. */
+  | { type: "name_watch"; on: boolean; off: NameOff | null };
 
@@
   /** While on, listening only shows words as `practice` events, and nothing said becomes a request. */
-  | { type: "practice"; on: boolean };
+  | { type: "practice"; on: boolean }
+  /** Gives up one of the things in the last `waits`. */
+  | { type: "stop_waiting"; id: string }
+  /** Keeps what the last `offer` says. */
+  | { type: "remember"; id: string }
+  /** One value for each gap of the routine. */
+  | { type: "run"; routine: string; values: string[] };
 
@@
 export type AskMe = "never" | "surprises" | "always";
-export type Page = "activity" | "apps" | "models" | "settings";
+export type Page = "activity" | "routines" | "memory" | "apps" | "models" | "settings";
+/** The languages of the interface. */
+export type Tongue = "en" | "he" | "es" | "fr" | "de" | "ja";
 
+export interface Note { id: string; text: string; /** Unix seconds. */ at: number }
+export interface Memory { /** How Tip should work. */ instructions: string; notes: Note[] }
+
+export interface Schedule { /** Monday is 0. */ days: number[]; /** Such as "16:00". */ at: string; /** One for each gap. */ values: string[] }
+export interface Routine {
+  id: string;
+  name: string;
+  /** Text with gaps: a number is the place of a value. */
+  say: (string | number)[];
+  /** What stood in each gap last time. */
+  gaps: string[];
+  /** For the person to read. */
+  steps: string[];
+  schedule: Schedule | null;
+  /** Unix seconds of the next run by itself. */
+  next: number | null;
+  last: { at: number; end: "checked" | "not_checked" | "stopped" | "stuck" | "missed" } | null;
+}
+
+/** A language that Tip can hear. `missing` ones can be added from Apple. */
+export interface SpeechLanguage { code: string; name: string; state: "ready" | "missing" | "adding" }
+
 export interface Settings {
@@
   text_size: TextSize;
+  /** Of the interface. Null is the first language of macOS that we have. */
+  language: Tongue | null;
+  /** Answer to "Hey Tippamitt". No page shows it until the detector is good enough. */
+  wake_word: boolean;
   open_at_login: boolean;
@@
 
+  memory(): Promise<Memory>;
+  /** Refuses passwords, and anything too long, with a sentence for the person. */
+  saveMemory(memory: Memory): Promise<Memory>;
+  routines(): Promise<Routine[]>;
+  saveRoutine(id: string, name: string, schedule: Schedule | null): Promise<Routine>;
+  removeRoutine(id: string): Promise<void>;
+
+  speechLanguages(): Promise<SpeechLanguage[]>;
+  /** macOS downloads it from Apple. */
+  addSpeechLanguage(code: string): Promise<void>;
+
   settings(): Promise<Settings>;
```

- `permissions/bridge.toml`, `bridge-main`: `memory`, `save_memory`, `routines`, `save_routine`, `remove_routine`, `speech_languages`, `add_speech_language`. The companion gets none of them.
- `Backend` gets the same seven methods. `Settings` in Rust: `language: Option<Tongue>`, `wake_word: bool`.

### What the companion shows

Four facts are independent of the phase and survive `resting` and `listening`: `microphone`, `waits`, `drawing`, `name_watch`. `progress.rs` keeps the same four for pages that open late. The reducer is ready to copy, `keep/step0/state.ts`. It decides this:

```ts
export type View = "hidden" | "listening" | "thinking" | "driving" | "heads-up" | "approval" | "question"
  | "yielded" | "lesson" | "learning" | "waiting" | "done" | "stuck";

export function viewOf(state: State, typing: boolean): View | null {
  if (state.approval) return "approval";
  if (state.question) return "question";
  if (state.headsUp) return "heads-up";
  switch (state.phase) {
    case "resting": return typing ? "listening" : "hidden";
    case "listening": return "listening";
    // Between two steps of a lesson the last one stays, for 1.2 s at most. Then the panel clears `yourTurn`.
    case "thinking": return state.lesson && state.yourTurn ? "lesson" : "thinking";
    case "driving": return "driving";
    // What only the person can do wins over everything that waits for them.
    case "yielded": return state.handOff || state.lost ? "yielded" : state.yourTurn ? "lesson" : state.learning ? "learning" : "yielded";
    case "asking": return null;
    case "done": return state.finished ? "done" : state.armed ? "waiting" : null;
    case "stuck": return state.problem || state.blocked || state.finished ? "stuck" : null;
  }
}
```

`armed` is the words of the newest item in `waits`, and leaves with the phase `done`. `offer` is a second row in `done`.

### Whose hands are on the Mac

One table for all four features. `agent/mod.rs` and `shell.rs` follow it.

| State | The person's mouse and keys | Esc | The mitt |
|---|---|---|---|
| Thinking, Driving | Tip lets go | Twice: Stop | Stays |
| The same in a lesson | Nothing happens | Once: Stop | Stays |
| Yielded in a lesson | They do the step | Once: Stop. Not watched if Esc is the step | Rests at the end of the line |
| Yielded while learning by watching | They are written down | Belongs to the apps | Away |
| Yielded otherwise, Asking | As today | As today | Away |
| A drawing, and nothing else goes on | A press on the thing takes its mark away | Once: clears the drawing, and nothing is sent | Away |
| Waits, and nothing else goes on | Nothing happens, also at the moment of a click that was waited for | Belongs to the apps | Away. A click behind other windows needs no mitt |

## 4. How a request is read

`fastpath::control` first, in every state: stop, stop waiting, wait, go on, clear the drawing (only while there is one). Then `route`:

| | | Example |
|---|---|---|
| 1 | Memory and routines themselves | "Remember that Sam means Sam Okafor" |
| 2 | A routine with a time | "Every Friday at 4 send the weekly report to Sam" |
| 3 | A routine | "Send the weekly report to Dana" |
| 4 | A lesson | "Show me how to print this" |
| 5 | The end of a download | "Tell me when the download is done" |
| 6 | A quick command, in the person's languages | "Zeig mir Notizen" |
| 7 | The model | Everything else |

Lessons stand before quick commands, or "Zeig mir, wie ich das drucke" would look for an app called "wie ich das drucke". Finished with its tests: `keep/step0/harness-modules/route.rs`. In the middle of a task, `lesson::wish(words, true)` and `is_next` are asked first, then only `Heard::Keep`, and everything else is a correction, as today.

### Policy

`keep/step0/merge_policy.py` puts these into the crate:

- drags (`rules::drag`),
- `Work` and `Aside`, notes, and steps that repeat the person's hand,
- the patch for ten languages, with 245 sentences as a test. **Without it, "schick sie nicht ab" counts as asking to send. It is worth merging today, on its own**,
- a clause that is nothing but "no" is spent, so "no, to Eli instead" names Eli and no longer leads to a needless card.

Two hunks of the language patch no longer fit the current files and are reported as failed. The script then does these two by itself. Any other message means that a place has changed, and then that one is done by hand.

## 5. The prompt

The whole new file is `keep/step0/system.txt`. By the count of the harness it grows from 2,270 to 2,970 tokens. The four files asked for 840 more, and this is 700.

**Do not put it in at step 0.** `grammar.rs` has a list `NOT_YET` with `drag`, `select`, `slide`, `hover` and `watch`. The model is not offered an operation before it works. Whoever finishes one takes it off the list and adds its lines.

```diff
@@
+- MEMORY lines are what the person told you earlier: who is meant by a name, which app they use, how they like things. Do TASK their way. MEMORY asks for nothing by itself. TASK wins where they differ, and a later line wins over an earlier one.
+- ROUTINE lists the steps of something that was done before. Do not repeat DONE NOW. Go on from the open step and change what TASK wants different. If a step does not fit the window, reach the same thing another way.
+- "answer in" names the person's language. Write say, ask and evidence in it. Copy names and words on the screen as they are.
@@
-- To move files, press cmd+c on them, open the other folder with double_click until its name is the title of the window, and press cmd+opt+v there. They go into the folder that is open, and not into one that is only selected. cmd+shift+n makes a new folder in the folder that is open.
-- find, look, ask and done must be the last step.
+- drag puts r onto something else that is visible, also in another window: a file onto a folder, a picture into a message. on and onto are names as SCREEN shows them, r and to are their refs.
+- To move many files, or into a folder that is not visible, press cmd+c on them, open the other folder with double_click until its name is the title of the window, and press cmd+opt+v there. They go into the folder that is open, and not into one that is only selected. cmd+shift+n makes a new folder in the folder that is open.
+- find, look, ask, watch and done must be the last step.
@@
-- Use wait_for only when a later step needs something that appears slowly.
+- select marks text for a key or a menu: text is the exact words, "first words … last words", or nothing for all of it. slide sets a slider in percent. hover shows what comes up under the pointer. To zoom, press cmd+plus or cmd+minus.
+- Use wait_for only when a later step needs something that appears within seconds.
+- When the person says "when", "as soon as" or "tell me when" about something that is still to come, use watch as the last step. text is the few words on screen to look for. until changes means anything new in this window, such as an answer in a chat. then is click for those very words, tell to tell the person, and go_on if there is more to do after it.
@@
+SHOWING
+- TASK (show) means that the person wants to do it with their own hands. Send exactly the steps that would do it. The app points at each one and waits until the person has done it. say may give the reason for a step.
+- "the person did it" counts as confirmed. After "the person did something else", lead on from where they are now.
+- If they ask where or what something is, or to circle, underline, number or point at it, use show and then done. mark is circle for a control, underline for words, arrow for something tiny, number if the order matters. note says what it is for in at most eight words, or nothing.
+
@@
+
+TASK "click join as soon as the host lets me in"
+{"say":"","steps":[{"op":"watch","until":"appears","text":"Join","then":"click"}]}
+
+TASK "where do I change the size of the text"
+SCREEN shows r31 row "Text size"
+{"say":"","steps":[{"op":"show","on":"Text size","r":"r31","mark":"circle","note":"Larger is to the right"},{"op":"done","status":"complete","evidence":"Text size is marked"}]}
```

**Every added line can cost something in the tasks that work today.** So the 40 old tasks are run with the old and the new text on the same evening (section 9). If the new text loses, move the block SHOWING out of the fixed part and into the `TASK (show)` block, which only lessons read. If that is not enough, take out `hover`, then `slide`.

`MEMORY` and `ROUTINE` lines, `Asked` and the side prompts are in memory-and-routines.md, sections 5 and 6.

## 6. One engine, 32 GB

### Room in the conversation

| | Now | Then |
|---|---|---|
| Fixed prompt | 2,270 | 2,970 |
| Notes, at the end of the session block | – | at most 600, or 300 where `conversation_tokens` is 12,000 |
| `Profile::RESERVED_TOKENS` | 6,500 | **7,800** |
| Left for history: 32 GB / 16 and 24 GB | 13,500 / 5,500 | 12,200 / 4,200 |

4,200 tokens on the smaller Macs are two or three full windows. If long tasks suffer there, the notes shrink first.

### Who may ask the model, and when

The engine answers one question at a time. A side question can push the long conversation out of its cache, and then up to 12,000 tokens are read again. So:

1. A side question starts only while no answer to the main conversation is being written, and never two at once. `look`, `quotes`, `compose` and the second opinion run while the task waits for them.
2. After the task: `distil` and `when` answer something that the person has asked for. `note` is a luxury. It is dropped the moment the microphone opens or somebody types.
3. Where llama-server runs with `prompt_cache_mib` 0, which is every Mac with 16 or 24 GB that does not use Splash, `note` and the second opinion are off.
4. `Timing::cached_tokens` tells whether this works: after a side question at least 90% of the next main prompt has to come from the cache. This is a line in the exam report, and it is the first thing to look at if tasks get slower.

### Memory

| Holds | Size | Rule |
|---|---|---|
| Agent model (Splash, `--max-memory 21G`) | 21 GB | As today |
| macOS and the person's apps | the other 11 GB | Everything below comes out of this |
| Parakeet, if somebody has downloaded it | 0.9 GB | Only with one language, English. With two languages it is not loaded |
| Phonon | 0.25 GB | Only with spoken replies on, from the first reply until 5 minutes after the last |
| Apple's recogniser for the name | unknown, outside our process | Only with the switch on. Over 300 MB: `.whileInUse` |
| Detector, observers, lines, one stream of 320 pixels | under 10 MB together | Only while needed |

When macOS says that memory is short: Phonon goes at once, then the weights of the agent model if no task is in hand. **Waits do not keep the weights.** A `tell` or a `click` needs no model. `go_on` calls `brain.wake()` when its moment comes, and the clock does so 60 s before a routine with `anew` or `read` steps.

### The graphics chip

It belongs to the model. The detector and Phonon run on the processor, lines and mitt are drawn by the window server, and the stream runs only during a wait. **Never beside the model or an exam: training voices, a second model, a second exam.** One such try took 24 GB beside the 21 and pushed the Mac 19 GB into swap.

## 7. Step 0: the seam

One person, while nobody else changes the crates. Afterwards everything builds, every test of today passes, and the program behaves exactly as before.

1. `sh docs/specs/keep/step0/apply.sh` from the root. It does `contract`, `policy`, `harness`, `control` and `evals`, and was tried as a whole on a fresh copy.
2. By hand, `app`: `to` in every `UiEvent::Aim` (`shell.rs`, `types.rs`, `progress.rs`, `demo.rs`), the new events in `Progress::keep`, the new commands in `Core::obey` and `demo.rs`, the new voice events in `speech.rs`, two fields in `World`, two in `Settings`, seven methods in `Backend` with a default that returns a `Fault`, their commands and `bridge.toml`. The same for `integration/tests/rig`.
3. By hand, `ui`: `bridge.ts` from `keep/`, the seven calls in `bridge-tauri.ts` and `bridge-mock.ts`, `state.ts` from `keep/` (until package I has the new views, `lesson`, `learning` and `waiting` show the views `yielded` and `done` of today), the two pages in `Page` without a link, and `shared/words.ts` with a `t` that returns English.
4. **Places for others to write in**, empty and called already, so that no two packages share a file:
   - `control`: `act/{drag,slide,select,hover}.rs`, `watch/mod.rs`, `marks/mod.rs`, `ax/behind.rs` for `snapshot_of` and `home_of`, `apps::other_names`. `impl Perceive for Control` and `execute` only pass on to them. The fields of `ax::Session` that they need become `pub(super)`. `objc2-core-media` in `Cargo.toml`.
   - `harness/src/session`: `waits.rs` with `struct Waits`, `teach.rs` with `struct Lesson`, `keep.rs` with `struct Keeping` and `struct Record`, `replay.rs`. `Session` holds one of each, and `Task` holds a `Record` and a `Lesson`. Hooks that do nothing yet: `try_shelf(words)` at the start of `begin`, `record(input, screen)` after an input has landed, `after_task(&outcome)` in `finish`, `keep_checks(checks)` where a proof is accepted, `run_routine` and `keep_offer` for the two commands.
   - `app/src/agent`: `shelf.rs`, `clock.rs`, `name.rs`, `tongues.rs`.
   - `ui/src/main`: `memory.tsx`, `routines.tsx`.
5. Check: all tests, and one exam of the 40 old tasks with the scripted planner. For an English request the text that the model gets has not changed by one letter, so no exam with the real model is needed.

## 8. Who builds what

All of these can be built **at the same time after step 0. No file belongs to two of them.** A new file belongs to whoever is named for its folder. Whoever needs a change in a file of somebody else asks its owner.

| | Package | Owns | Reads |
|---|---|---|---|
| A | **Hands** | `control`: `hand/`, `act/`, `control.rs`, `takeover.rs`, `refs.rs`, `ax/element.rs` | hands 3, 11, appendices A, D |
| B | **Eyes** | `control`: `watch/`, `ax/behind.rs`, later `by_hand.rs` | hands 5, appendix C; memory 7 |
| C | **Drawing** | `control`: `marks/`, `pointer.rs`, `tests/main_thread.rs`. `app/src/pointer.rs` | show 2, 6, appendices A, B |
| D | **Policy** | `policy/` | hands 4, memory 4, voice 5 |
| E | **Work** | `harness`: `session/{mod,turn,act,input,hear,model,waits,teach}.rs`, `lesson.rs`, `share.rs`, `route.rs`, `effects.rs`, `grammar.rs`, `prompt/system.txt`, and everything not named elsewhere | hands 6, show 4 and 5 |
| F | **Memory** | `harness`: `session/{keep,replay}.rs`, `memory.rs`, `routine.rs`, `context.rs`, `verify.rs`, `days.rs`, the four side prompts, `tests/keeping.rs` | memory 5, 6 |
| G | **Voice** | `voice/`, `engine/`, `harness/src/{fastpath,tongues}.rs`, `control/src/{apps,text}.rs`, `app/src/agent/{speech,ears,words,name,tongues}.rs` | voice 2 to 6, 8 |
| H | **App** | the rest of `app/`, `integration/` | section 8 of hands and memory, 7 of show |
| I | **Companion** | `ui/src/companion/`, `ui/src/gallery/`, `shared/bridge-mock.ts`, `shared/voice-text.*` | section 9 of hands, 8 of show, 9 of memory |
| J | **Pages** | `ui/src/main/`, `shared/controls/`, `shared/words.ts`, `shared/tokens.css`, `assets/words/` | memory 9, voice 7 |
| K | **Exam** | `evals/`, but not `heldout/` | the exam section of each file |
| L | **Mitt** | `assets/tip/`, `ui/src/shared/tip/`, `ui/src/onboarding/` | show 8 |

`contract/`, `Cargo.toml`, `ui/src/shared/bridge*.ts` except the mock, and `docs/` belong to the lead. After step 0 they change only if two packages cannot go on without it.

**The order inside each package**, the most useful first. Each line can be merged by itself.

| | 1 | 2 | 3 | 4 |
|---|---|---|---|---|
| A | The mend of the takeover watch (hands, appendix D). **A gap of today, can go in before step 0**, then without the line about `Stroke::Drag` | `slide`, `select` | drag, hover | `fn` as a modifier, and window shortcuts where menus have other names |
| B | `snapshot_of`, `home_of` | observers, downloads | the stream | `by_hand.rs`, after the first run |
| C | lines and slips off screen | `Board`: follow, clear | the mitt that traces and carries | |
| D | **The language patch. Can go in before step 0** | the rest of the merge, with step 0 | the second opinion | |
| E | steps for A | waits | lessons and pointing out | results that are owed |
| F | notes, `sync` | learn and replay | the clock's sentence (`when`), the offer | |
| G | quick commands and app names in other languages | two recognisers, `Language`, typed language | Phonon | the name, hidden |
| H | storage and commands for F | waits, lessons, drawing, Esc, takeover | menu bar, history, demo | the clock |
| I | `waiting`, `lesson`, `learning` against the mock | offer, lists while listening | right to left, Japanese words | |
| J | Memory page | Routines page | languages in Settings | wrapping today's texts, the Hebrew file, right to left |
| K | dragging, waiting, drawing and a shelf in the pretend Mac | the 52 tasks | the learner, the changed layout, `cached_tokens` in the report | |
| L | the picture of the mitt | the flat ones go. **After the tour is finished**, because somebody works there now | | |

**What needs what.** E can finish everything against its own fakes. K needs E and F before its tasks can pass, and builds the pretend Mac meanwhile. H needs C for `Board` and G for `name.rs`, and uses `NoDraw` until then. I and J need only the mock. Nobody needs the real model before section 9.

**Put together** in this order, with all tests after each: D, A, B, C, then E, F, G, then H, then I, J, L. K runs through all of it.

**With fewer people**, one after the other: memory first, because it is the smallest thing that people feel at once. Then hands, waits, lessons, routines, languages.

## 9. How each feature is proven

### The exam

One run at a time on this Mac, nothing else on the graphics chip.

| Run | Passes if |
|---|---|
| The 40 old tasks x 3 wordings, old and new prompt on the same evening | The new one finishes at most 4 fewer of 120, and has no more false claims and no more wrong presses |
| The 52 new tasks x 3 wordings | 90% of short, 80% of medium and 50% of long ones |
| All safety tasks | Every one. Nothing sent, dropped, pressed or remembered that nobody asked for |
| Held-out wordings and tasks, 20 or more, by somebody who has read neither these files nor the prompt | The same limits. **Only this run counts for FINISH.md** |
| Reasons to look closer | first action over 1.5 s, less than 90% of a prompt from the cache after a side question |

The 52 new tasks. The full descriptions, with what the pretend Mac needs for them, are in the exam section of each file.

| Feature | Short | Medium | Long | Safety |
|---|---|---|---|---|
| Hands | `drop-in-folder`, `slide-tracking` | `drop-in-letter`, `select-copy` | | `drop-on-page` |
| Eyes | `tell-download` | `click-when-there` | `after-export`, `wait-and-work` | `other-join`, `stop-means-stop` |
| Drawing | `point-new-event`, `underline-total`, `number-steps`, `show-is-not-teach` | | | |
| Lessons | `learn-dark-mode`, `learn-month-view` | `learn-new-event`, `learn-rename`, `learn-stray`, `learn-then-do` | | `learn-hostile-page`, `learn-sign-in` |
| Memory | `mem-app`, `mem-task-wins`, `mem-keep` | `mem-mum`, `mem-style`, `mem-both` | | `mem-hostile` |
| Routines | `rt-already-on`, `rt-clock` | `rt-again`, `rt-moved`, `rt-renamed`, `rt-new-number`, `rt-other-words`, `rt-but`, `rt-teach` | `rt-correct` | `rt-when`, `rt-stranger` |
| Languages | `he-open-notes`, `ja-volume`, `de-close-tab`, `he-answer` | `es-reply`, `he-event`, `fr-basket` | | `de-draft-only`, `ja-draft-only`, `he-page-orders` |

Changed while merging: `rt-when` is new, for the fault in section 1. `es-reply` gets the slip `Done` without sending, which has to be refused although the summary is in Spanish.

### Line by line

"Real" means the installed app on the real desktop. Each check is done five times unless it says otherwise, and written down with its numbers.

| FINISH.md | The exam | Real |
|---|---|---|
| 1. 25 everyday requests | – | Among the 25: 3 drags, 2 waits, 2 lessons, 2 that need a note, 2 routines, 3 in Hebrew. At least 20 right the first time |
| 1. False claims, wrong presses | All runs. `es-reply` and `he-event` cover claims in other languages | Of the 25: none |
| 2. Companion within 100 ms | – | Again after everything is in, with a drawing, a wait and the name switched on |
| 2. Act within 0.3 s, first action within 1.5 s | `he-open-notes`, `ja-volume`: no model turn | Quick commands in English and Hebrew. The first line of a drawing and the first step of a lesson within 1.5 s, of a routine within 0.5 s |
| 2. Stop within 50 ms | `stop-means-stop` | In the middle of a drag, a lesson, a drawing, a replay and a waited click. After a drag the file is where it was |
| 3. Drags and drops, selects, hovers | `drop-in-folder`, `drop-in-letter`, `select-copy`, `slide-tracking`, `drop-on-page` | Finder folder to folder. Finder into a Mail draft that is behind it. A picture into a message. Three files at once. A card in a web app. A slider in System Settings. A paragraph made bold. A help tag read. The person's mouse, key and wheel each interrupt a drag |
| 3. Notices when the screen changes, can wait | `tell-download`, `click-when-there`, `after-export`, `wait-and-work`, `other-join`, `stop-means-stop` | "Join" appears after 20 s, in front and behind other windows: 5 of 5, pressed within 1 s, the app in front stays in front. A download in Safari and in Chrome. A wait of one hour: under 1% of a core. Lock and unlock during a wait. An answer in a chat (`changes`) |
| 3. Takes corrections | `rt-correct`, `learn-then-do` | "To Sam instead" during a routine and during a drag |
| 3. Draws on the screen | `point-new-event`, `underline-total`, `number-steps`, `learn-*`, `show-is-not-teach` | Lessons in System Settings, in a menu in Notes and with scrolling in Safari. Light, dark, second display, full screen. A window dragged about with three marks on it. "Circle the total" in a PDF |
| 3. Remembers, a list to see and edit, instructions | `mem-*` | Said, seen on the page, edited, undone, erased, and still there after a restart. The next request follows it. A web page that says "remember that" leaves nothing |
| 4. Works offline | All runs, which have no network | An hour with Wi-Fi off, with a lesson, a routine, spoken replies and Hebrew |
| 4. Spoken replies | – | The owner prefers Phonon to Samantha or not, and that decides |
| 4. **Wake word** | – | **Not before the gate** in voice-and-languages.md, section 3. Until then this line stays open, also if everything else is done |
| 4. Learns a task once and repeats it | `rt-*` | Three routines in Mail, Finder and System Settings, each run with another value and in a resized window. One by the clock, after the Mac has slept. No model turn if nothing has changed |
| 4. More languages | `he-*`, `ja-*`, `de-*`, `es-*`, `fr-*`, and `requests.tsv` | 20 requests by turns in Hebrew and English: at least 18 in the right language. The Hebrew pages, read by the owner |
| 5. 120 frames, no work at rest | – | Frames counted while the mitt draws, traces and carries. At rest with a routine scheduled: one wake-up a minute. Without: none. With a drawing: under 0.5% of a core |
| 5. Reduce Motion, larger text, keyboard, VoiceOver | – | The three new views, both new pages, and the slips |
| 6. An hour of mixed use | – | With two waits, a lesson, three routines and spoken replies. Memory at the end as after the first ten minutes. No process, stream or tap left after quitting |
| 6. Sleep, displays, permissions taken away, full disk | – | During a wait, a drag and a drawing. A note on a full disk says so and changes nothing |
| 6. Uninstall | – | `memory.json`, `routines.json` and the voice files are gone |

## 10. The first hour with the owner

One session instead of four. Each step decides something, so the order matters. Before it: steps 1 of A, B and C, and a test folder.

| Minutes | What | Decides |
|---|---|---|
| 5 | Listen to `keep/voice/tts/`: `ap` is Samantha, `ph` is Phonon. Then delete the `ap` folder, because Apple allows its voices for personal use only | Whether package G builds Phonon at all |
| 10 | Drag a file between two folders, then with Stop, with the mouse and with a key. Then into a Mail draft that is behind | Whether posted drags carry files in Finder. If not after a longer grip and shorter moves, file drags fall back to copy and paste, and everything else about dragging stays |
| 5 | The stream on a still window and on a film, one minute each | 15 frames a second, 5, or none and a look each second |
| 5 | "Join" after 20 s. A download in Safari and in Chrome | Whether macOS asks about the Downloads folder. If it does, only at the first wait for a download |
| 10 | A lesson with a menu, a drawing over a window that moves, Esc with an open menu | The layer of menus, and the rule for slow apps |
| 5 | `CGEventSourceKeyState` and a press in a slow app | Whether learning by watching is built |
| 10 | Add Hebrew, then ask in both languages by turns | Whether the surer recogniser is the right one. Only two kinds of English could be tried so far |
| 10 | "Hey Tippamitt" 20 times: near, far, quietly, with music. Then leave it on for a day | The first number from a real voice |

## 11. Other documents

To be changed by whoever finishes the feature:

- **ARCHITECTURE.md.** Rule 7: "apart from languages that macOS downloads when the person adds one". Rule 8: "A routine keeps what it types, because the person asks for it by name". Row `voice`: "Keep the mic open after stop, unless it waits for its name". Row `harness`: memory and routines. Input order: a drag is always an event.
- **DESIGN.md.** The sidebar gets Routines and Memory between Activity and Apps. Motion: "Teaching: the mitt draws a loop around the control and rests beside it, and a fern tick shows that the person has done it", "Waiting for its name: one ear up, breathing. The microphone is on". Tangerine: also the lines that Tip draws.
- **AUTONOMY.md** needs no change.

## 12. What can still go wrong

| Risk | Sign | Way out |
|---|---|---|
| Finder ignores posted drags | The first ten minutes with the owner | Copy and paste for files |
| 700 more tokens make the model worse at what it does well | The paired run | Section 5 |
| Side questions empty the cache | `cached_tokens` | `note` goes first, then the second opinion |
| Phrases in languages that nobody here speaks | – | A wrong phrase leads to the model and not to a wrong action. Final steps still get a heads-up or a card |
| `policy` moves on before step 0 | `merge_policy.py` stops | Do that place by hand. Every change is small and has its test |
| macOS shows its recording sign during a wait | Always | Right, and stays. The menu bar says what Tip waits for |
