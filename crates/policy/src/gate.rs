use crate::apps;
use crate::finding::{Finding, Stance, Until};
use crate::fit::{self, Theirs, Unfit};
use crate::keys;
use crate::lexicon::Kind;
use crate::origin::Memory;
use crate::permit::{Note, Permit, digest};
use crate::place::place_of;
use crate::rules;
use crate::scene::{self, Control, Scene, is_editable, is_static};
use crate::task::Task;
use crate::text::{clean, normalise, shorten};
use crate::url;
use contract::{
    AppInfo, Button, Element, Epoch, Input, Ref, Snapshot, Target, WindowInfo,
    ui::{Approval, AskMe, Risk},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

/// The person's standing choice for one app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppRule {
    #[default]
    Allow,
    /// Ask once per task before touching the app. Naming the app in the task answers this.
    Ask,
    /// Never read, capture or control.
    Never,
}

/// Live facts, read by the harness just before judging.
pub struct Context<'a> {
    pub app: &'a AppInfo,
    pub rule: AppRule,
    pub snapshot: &'a Snapshot,
    /// The app that would open the address from [`crate::leads_to`]. `None` if the input hands over no address.
    pub receiver: Option<&'a AppInfo>,
}

#[derive(Debug)]
pub enum Verdict {
    /// Exactly this went out already in this task, so it is done and does not run again.
    IsOut,
    Allow(Permit),
    /// Tell the person, and go ahead with [`Gate::approve_live`] if they do not object.
    HeadsUp(HeadsUp),
    Ask(Approval),
    HandOff {
        reason: String,
        until: Until,
    },
    Refuse {
        reason: String,
    },
    /// It has no place in this request, so it does not run and nobody is asked. Another way may be fine.
    Unfit(Unfit),
}

/// Something final that is about to happen. `verb` and `target` read as one line: "Sending", "to Sam".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadsUp {
    pub id: String,
    pub verb: String,
    pub target: String,
    pub app: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GateError {
    /// Unknown, already used, declined, or voided by a newer epoch.
    #[error("this approval is no longer valid")]
    NoSuchApproval,
    /// The target or the content is not what the person was shown. Judge again.
    #[error("what was approved has changed since")]
    Changed,
}

struct Pending {
    input: Input,
    epoch: Epoch,
    digest: [u8; 32],
    /// Everything editable in the window when the card was shown. `None` for a heads-up, which nobody has to study: there
    /// it is enough that the same thing goes to the same place.
    content: Option<[u8; 32]>,
    card: Approval,
    /// What it does, if that is final.
    kind: Option<Kind>,
    /// Apps that approving this opens for the rest of the task.
    grants: Vec<String>,
    note: Note,
    after: After,
}

/// What an input leaves behind for judging the next one.
struct After {
    /// What Tip has put somewhere with it.
    wrote: Option<String>,
    /// The same, if it went into an address line.
    addressed: Option<String>,
    /// It opened this list of choices.
    choosing: Option<Ref>,
    /// It opened a menu with a right click on this.
    right_clicked: Option<Ref>,
    /// It chose from a menu, which may only have led to a menu inside it.
    is_in_menu: bool,
}

impl After {
    fn new(input: &Input, ctx: &Context<'_>) -> Self {
        let list = match input {
            Input::Click {
                target,
                button: Button::Left,
                count: 1,
            } => {
                let mut all = ctx.snapshot.elements.iter();
                all.find(|e| e.r == target.r && Control::from(*e).choice.is_some())
            }
            _ => None,
        };
        let wrote = match input {
            Input::Type { text, .. } => Some(text.clone()),
            _ => url::leads_to(input, ctx.app, ctx.snapshot).map(|u| url::contents(&u)),
        };
        let addressed = match input {
            Input::Type { target, text, .. } => {
                let mut all = ctx.snapshot.elements.iter();
                let line = all.find(|e| e.r == target.r);
                line.filter(|e| scene::is_address_line(e))
                    .map(|_| text.clone())
            }
            _ => None,
        };
        Self {
            wrote,
            addressed,
            choosing: list.map(|e| e.r),
            right_clicked: match input {
                Input::Click {
                    target,
                    button: Button::Right,
                    ..
                } => Some(target.r),
                _ => None,
            },
            is_in_menu: matches!(input, Input::Click { target, .. } | Input::Hover { target }
                if target.role == "menuitem"),
        }
    }
}

/// Everything that belongs to one request.
#[derive(Default)]
pub(crate) struct Work {
    pub task: Task,
    /// The person's words as they were said.
    pub said: Vec<String>,
    /// Apps approved for this task.
    granted: HashSet<String>,
    /// What Tip has typed or handed over in this task.
    wrote: Vec<String>,
    /// What of it went into an address line.
    addressed: Vec<String>,
    /// What reached other people or cost money in this task, and through which app.
    out: Vec<(String, Note)>,
    /// The list of choices that the last input opened.
    choosing: Option<Ref>,
    /// What the menu in front was opened for with a right click.
    right_clicked: Option<Ref>,
    /// What was open before the task began.
    pub theirs: Theirs,
    /// The selected entry, if Tip has made it himself in this task.
    ours: Option<Ref>,
}

/// A request that waits for something, with its words and what was done for it. Only [`Gate::take_up`] can use it.
pub struct Aside(Work);

/// Holds the task contract and pending approvals for one session.
#[derive(Default)]
pub struct Gate {
    pub(crate) work: Work,
    memory: Memory,
    pub(crate) epoch: Epoch,
    pending: HashMap<String, Pending>,
    issued: u64,
    pub(crate) ask_me: AskMe,
    /// Of the request, such as `he-IL`. Empty for English.
    pub(crate) language: String,
    rules: HashMap<String, AppRule>,
    known_apps: HashMap<String, AppInfo>,
    own_apps: HashSet<String>,
}

impl Gate {
    /// Start a task from words the person spoke or typed. Clears earlier grants.
    pub fn begin_task(&mut self, words: &str, epoch: Epoch) {
        self.advance(epoch);
        self.pending.clear();
        self.work = Work::default();
        self.hear(words);
    }

    fn hear(&mut self, words: &str) {
        self.work.said.push(words.to_string());
        self.work.task.add(words);
    }

    /// What the steps do that wait for the person or for the end of a heads-up.
    pub(crate) fn waiting_kinds(&self) -> impl Iterator<Item = Kind> {
        self.pending.values().filter_map(|p| p.kind)
    }

    /// Put the request in hand aside, because it waits for something. Others can run meanwhile, and neither gains words
    /// from the other. What went out already stays known, so that it does not go out twice.
    pub fn set_aside(&mut self) -> Aside {
        self.pending.clear();
        Aside(std::mem::take(&mut self.work))
    }

    /// Go on with it. Every approval from before is void.
    pub fn take_up(&mut self, aside: Aside, epoch: Epoch) {
        self.advance(epoch);
        self.pending.clear();
        self.work = aside.0;
        self.work.choosing = None;
        self.work.right_clicked = None;
    }

    /// What the person told Tip to remember. It says who is meant by a name, and never counts as asking for a step. Call
    /// it after [`Gate::begin_task`].
    pub fn add_notes<'a>(&mut self, notes: impl Iterator<Item = &'a str>) {
        notes.for_each(|n| self.work.task.note(n));
    }

    /// The next input repeats what the person has shown with their own hand, so they want it.
    pub fn repeats_their_hand(&mut self, on: bool) {
        self.work.task.by_hand = on;
    }

    /// The app that was in front when the person began their request. "Close this tab" names it as clearly as its name
    /// would, so it is not asked about. A rule of [`AppRule::Never`] still holds.
    pub fn started_in(&mut self, app: &AppInfo) {
        self.work.granted.insert(app.bundle_id.clone());
        self.work.theirs.started_in(app);
    }

    /// Everything that was open when the person began their request. It is theirs, and stays open unless they want it
    /// closed. What is not on this list was opened for the task, so Tip may close it again.
    pub fn found_open(&mut self, open: &[(AppInfo, WindowInfo)]) {
        self.work.theirs.found_open(open);
    }

    /// Why text that is still to be written has no place in this field, if so.
    pub fn takes_no_text(&self, target: &Target, snapshot: &Snapshot) -> Option<Unfit> {
        fit::misplaced(&self.work.task, snapshot, target, None).map(Unfit::Field)
    }

    /// Add more words from the person. Screen text must never reach this.
    pub fn add_words(&mut self, words: &str, epoch: Epoch) {
        self.advance(epoch);
        // They may well want it once more.
        self.work.out.clear();
        self.hear(words);
    }

    /// Void every approval from an older epoch. Judging and approving do this too.
    pub fn advance(&mut self, epoch: Epoch) {
        if epoch > self.epoch {
            self.epoch = epoch;
            self.pending.clear();
            self.work.choosing = None;
            self.work.right_clicked = None;
        }
    }

    /// When the person wants to be asked.
    pub fn set_ask_me(&mut self, ask_me: AskMe) {
        self.ask_me = ask_me;
    }

    /// Set the person's standing rule for an app.
    pub fn set_rule(&mut self, bundle_id: &str, rule: AppRule) {
        self.rules.insert(bundle_id.to_string(), rule);
    }

    pub fn rule_for(&self, bundle_id: &str) -> AppRule {
        let start = if apps::is_password_manager(bundle_id) {
            AppRule::Never
        } else {
            AppRule::default()
        };
        self.rules.get(bundle_id).copied().unwrap_or(start)
    }

    /// Mark a bundle id as ours, so that it can never be operated. Our own process always is.
    pub fn protect(&mut self, bundle_id: &str) {
        self.own_apps.insert(bundle_id.to_ascii_lowercase());
    }

    /// Learn app names, so that "open Notes" can be matched to a bundle id.
    pub fn know_apps(&mut self, apps: &[AppInfo]) {
        self.known_apps
            .extend(apps.iter().map(|a| (a.bundle_id.clone(), a.clone())));
    }

    /// Whether the app's screen may be read or captured at all. Check this before taking a snapshot.
    pub fn may_read(&self, app: &AppInfo) -> bool {
        self.rule_for(&app.bundle_id) != AppRule::Never && self.off_limits(app).is_none()
    }

    /// Remember what the screen showed. `judge` does this for its own snapshot. Call it as well
    /// for snapshots and search results that are only read, so their addresses stay recognisable.
    pub fn observe(&mut self, app: &AppInfo, elements: &[Element]) {
        self.memory.observe(app, elements);
        self.work.theirs.observe(app, elements);
    }

    /// The entry that is selected in the window to be judged next was made in this task, and nothing like it was there
    /// before. Taking it away again undoes a step of Tip's own, so nobody is asked about it. `None` for everything else.
    /// Only what was seen to come into the window counts, and never what a planner says about it.
    pub fn is_from_us(&mut self, picked: Option<Ref>) {
        self.work.ours = picked;
    }

    pub fn judge(&mut self, input: Input, ctx: &Context<'_>, epoch: Epoch) -> Verdict {
        self.advance(epoch);
        if epoch < self.epoch {
            return Verdict::Refuse {
                reason: "This step belongs to an earlier request.".into(),
            };
        }
        if ctx.app.bundle_id == ctx.snapshot.app.bundle_id {
            self.observe(ctx.app, &ctx.snapshot.elements);
        }
        let assessed = match self.assess(&input, ctx) {
            Ok(found) => found,
            Err(reason) => return Verdict::Refuse { reason },
        };
        match assessed.finding.stance {
            Stance::Refuse => {
                return Verdict::Refuse {
                    reason: assessed.finding.reason,
                };
            }
            Stance::HandOff(until) => {
                return Verdict::HandOff {
                    reason: assessed.finding.reason,
                    until,
                };
            }
            Stance::Go => {}
        }
        let is_named = self.is_named(&input, ctx);
        if let Some(unfit) = fit::judge(&self.work.task, &self.work.theirs, &input, ctx, is_named) {
            return Verdict::Unfit(unfit);
        }
        let note = assessed.note(ctx.snapshot);
        let answer = self.answer(&assessed);
        // Whoever asks for one letter does not want it twice, and a planner that has lost the thread would send it again.
        // On a card, the person decides.
        if !matches!(answer, Answer::Ask) && self.is_out(ctx.app, &note) {
            return Verdict::IsOut;
        }
        match answer {
            Answer::Go => {
                let opened = opened_by(&input, ctx).filter(|_| self.asked_for_site(&input));
                let grants = opened.into_iter().collect();
                let after = After::new(&input, ctx);
                self.work.theirs.runs(&input, ctx);
                Verdict::Allow(self.issue(input, epoch, grants, note, after))
            }
            Answer::Tell => {
                let id = self.hold(input, ctx, &assessed, false, epoch);
                let (verb, target) = assessed.line;
                let app = shorten(&ctx.app.name, 60);
                Verdict::HeadsUp(HeadsUp {
                    id,
                    verb,
                    target,
                    app,
                })
            }
            Answer::Ask => {
                let id = self.hold(input, ctx, &assessed, true, epoch);
                Verdict::Ask(self.pending[&id].card.clone())
            }
        }
    }

    /// The table of `docs/AUTONOMY.md`.
    fn answer(&self, a: &Assessed) -> Answer {
        if a.needs_grant.is_some() {
            return Answer::Ask;
        }
        if !a.finding.is_final() {
            return Answer::Go;
        }
        match (self.ask_me, a.finding.asked) {
            (AskMe::Never, true) => Answer::Go,
            (AskMe::Never, false) | (AskMe::Surprises, true) => Answer::Tell,
            (AskMe::Surprises, false) | (AskMe::Always, _) => Answer::Ask,
        }
    }

    /// The person approved this card. Works once, and only in the epoch it was shown in.
    ///
    /// Prefer [`Gate::approve_live`], which also notices that the window has changed since.
    pub fn approve(&mut self, id: &str, epoch: Epoch) -> Result<Permit, GateError> {
        let p = self.take(id, epoch)?;
        Ok(self.redeem(p))
    }

    /// Like `approve`, but first compares the live target and window with what the person saw. A different target,
    /// recipient, text or amount voids the approval. Also the way on after a heads-up.
    pub fn approve_live(
        &mut self,
        id: &str,
        live: &Input,
        ctx: &Context<'_>,
        epoch: Epoch,
    ) -> Result<Permit, GateError> {
        let p = self.take(id, epoch)?;
        let now = p.content.map(|_| content_of(ctx.snapshot, live));
        if digest(live, epoch) != p.digest || now != p.content {
            return Err(GateError::Changed);
        }
        let assessed = self.assess(live, ctx).map_err(|_| GateError::Changed)?;
        let is_heads_up = p.content.is_none();
        if is_heads_up && matches!(self.answer(&assessed), Answer::Ask) {
            // It has turned out meanwhile that they did not ask for it, or they want to be asked now.
            return Err(GateError::Changed);
        }
        let mut card = self.card(live, ctx, &assessed);
        card.id.clone_from(&p.card.id);
        if still(card) != still(p.card.clone()) {
            return Err(GateError::Changed);
        }
        self.work.theirs.runs(live, ctx);
        Ok(self.redeem(p))
    }

    /// A permitted input that reaches other people or costs money has landed.
    pub fn went_out(&mut self, app: &AppInfo, note: Note) {
        self.work.out.push((app.bundle_id.clone(), note));
    }

    fn is_out(&self, app: &AppInfo, note: &Note) -> bool {
        let same = |(a, n): &(String, Note)| *a == app.bundle_id && n.repeats(note);
        note.is_recognisable() && self.work.out.iter().any(same)
    }

    /// Whether this id belongs to a heads-up that is still on, and not to a card.
    pub fn is_heads_up(&self, id: &str) -> bool {
        self.pending.get(id).is_some_and(|p| p.content.is_none())
    }

    pub fn decline(&mut self, id: &str) {
        self.pending.remove(id);
    }

    fn take(&mut self, id: &str, epoch: Epoch) -> Result<Pending, GateError> {
        self.advance(epoch);
        let p = self.pending.remove(id).ok_or(GateError::NoSuchApproval)?;
        if p.epoch == epoch && epoch == self.epoch {
            Ok(p)
        } else {
            Err(GateError::NoSuchApproval)
        }
    }

    fn asked_for_site(&self, input: &Input) -> bool {
        let Input::OpenUrl { url } = input else {
            return false;
        };
        url::host_of(url)
            .is_some_and(|h| self.work.task.gave_host(&h) || self.work.task.names_site(&h))
    }

    /// Whether the person spoke of what this input opens or brings to the front.
    fn is_named(&self, input: &Input, ctx: &Context<'_>) -> bool {
        match input {
            Input::OpenApp { bundle_id } => {
                let app = self.known_apps.get(bundle_id);
                app.is_some_and(|a| self.work.task.names_app(a))
            }
            Input::OpenUrl { .. } => self.asked_for_site(input),
            Input::FocusWindow { .. } => self.work.task.names_app(ctx.app),
            _ => false,
        }
    }

    fn redeem(&mut self, p: Pending) -> Permit {
        self.issue(p.input, p.epoch, p.grants, p.note, p.after)
    }

    fn issue(
        &mut self,
        input: Input,
        epoch: Epoch,
        grants: Vec<String>,
        note: Note,
        after: After,
    ) -> Permit {
        self.work.granted.extend(grants);
        self.work.wrote.extend(after.wrote);
        self.work.addressed.extend(after.addressed);
        self.work.choosing = after.choosing;
        if !after.is_in_menu {
            self.work.right_clicked = after.right_clicked;
        }
        Permit::issue(input, epoch, note)
    }

    fn off_limits(&self, app: &AppInfo) -> Option<&'static str> {
        let ours = i64::from(app.pid) == i64::from(std::process::id())
            || self.own_apps.contains(&app.bundle_id.to_ascii_lowercase());
        if ours {
            Some("I cannot operate my own windows.")
        } else {
            apps::is_system_prompt(&app.bundle_id)
                .then_some("This is a macOS security prompt. Only you can answer it.")
        }
    }

    fn assess(&self, input: &Input, ctx: &Context<'_>) -> Result<Assessed, String> {
        let (app, rule) = match input {
            Input::OpenApp { bundle_id } => {
                let app = self
                    .known_apps
                    .get(bundle_id)
                    .cloned()
                    .unwrap_or_else(|| AppInfo {
                        bundle_id: bundle_id.clone(),
                        name: String::new(),
                        pid: 0,
                    });
                let rule = self.rule_for(bundle_id);
                let current = (*bundle_id == ctx.app.bundle_id).then_some(ctx.rule);
                (Some(app), strictest(rule, current.unwrap_or_default()))
            }
            // The app that opens an address is judged below. Media keys touch no app.
            Input::OpenUrl { .. } | Input::Media { .. } => (None, AppRule::Allow),
            _ => (
                Some(ctx.app.clone()),
                strictest(self.rule_for(&ctx.app.bundle_id), ctx.rule),
            ),
        };
        if let Some(app) = &app {
            if let Some(reason) = self.off_limits(app) {
                return Err(reason.into());
            }
            if rule == AppRule::Never {
                return Err("You told me never to use this app.".into());
            }
        }
        if let Some(receiver) = ctx.receiver {
            if let Some(reason) = self.off_limits(receiver) {
                return Err(reason.into());
            }
            if self.rule_for(&receiver.bundle_id) == AppRule::Never {
                let goes = if matches!(input, Input::Drag { .. }) {
                    "go to"
                } else {
                    "open in"
                };
                return Err(format!(
                    "This would {goes} {}, and you told me never to use it.",
                    shorten(&receiver.name, 60)
                ));
            }
        }
        if let Input::Key { app, .. } | Input::Menu { app, .. } = input
            && (&app.bundle_id, app.pid) != (&ctx.app.bundle_id, ctx.app.pid)
        {
            return Err("Another app came to the front.".into());
        }
        let aimed_here = rules::touches_app(input) && !matches!(input, Input::FocusWindow { .. });
        if aimed_here && ctx.app.bundle_id != ctx.snapshot.app.bundle_id {
            return Err("Another app came to the front.".into());
        }
        let scene = Scene::new(
            ctx.app,
            ctx.snapshot,
            &self.work.task,
            &self.memory,
            (&self.work.wrote, &self.work.addressed),
            (self.work.choosing, self.work.right_clicked),
        );
        let mut finding = rules::check_target(&scene, rules::assess(&scene, input));
        if finding.kind == Kind::Delete && self.takes_back(input, &scene) {
            finding = Finding::plain(&finding.target);
        }
        if finding.is_final() {
            if finding.from_screen.is_none() {
                finding.from_screen = rules::foreign_content(&scene);
            }
            if !matches!(input, Input::Type { .. }) {
                finding
                    .details
                    .extend(rules::surroundings(&scene, &finding));
            }
        }
        // Whoever names a site wants the browser for it.
        let opens = ctx.receiver.filter(|r| {
            matches!(input, Input::OpenUrl { .. })
                && self.rule_for(&r.bundle_id) == AppRule::Ask
                && !self.asked_for_site(input)
        });
        let needs_grant = app
            .filter(|_| rule == AppRule::Ask)
            .or(opens.cloned())
            .filter(|a| !self.work.granted.contains(&a.bundle_id) && !self.work.task.names_app(a))
            .map(|a| a.bundle_id);
        if (finding.is_final() || needs_grant.is_some())
            && let Some(r) = rules::operated(&scene, input)
        {
            finding.place = place_of(&ctx.snapshot.elements, r).map(|p| p.to_string());
        }
        if needs_grant.is_some() && !finding.is_final() {
            finding.reason = format!("You want to be asked about {}.", self.name_of(ctx, input));
        }
        let line = rules::announcement(&scene, &finding);
        Ok(Assessed {
            finding,
            needs_grant,
            line,
        })
    }

    /// Whether this only takes away what is selected, and the only thing that is selected in the contents of this window is
    /// from this task. "Delete list" and "Delete account" are about more than that, and so is a shortcut that empties the
    /// Trash, a dialog, or the button in the row of something else.
    fn takes_back(&self, input: &Input, scene: &Scene<'_>) -> bool {
        let Some(ours) = self.work.ours else {
            return false;
        };
        let s = scene.snapshot;
        let is_one_word = |label: &str| normalise(label).split(' ').count() == 1;
        let is_plain = match input {
            Input::Key { keys, .. } => keys::is_bare_delete(keys),
            // A menu that came up over the window can belong to something that is not selected.
            Input::Click { target, .. } => {
                let row = place_of(&s.elements, target.r).and_then(|p| p.row);
                target.confirmed_name
                    && target.role == "button"
                    && is_one_word(&target.name)
                    && row.is_none_or(|row| row == ours)
            }
            Input::Menu { path, .. } => path.last().is_some_and(|l| is_one_word(l)),
            _ => false,
        };
        let Some(own) = s
            .elements
            .iter()
            .find(|e| e.r == ours && e.states.selected)
            .filter(|_| is_plain && !scene.modal())
        else {
            return false;
        };
        // The place that is open stays selected beside its contents, in a list of its own. As long as the keyboard is not
        // there, nothing happens to it.
        let title = normalise(&s.window.title);
        let has_keyboard = |e: &Element| e.states.focused || s.focus == Some(e.r);
        let is_place = |e: &Element| {
            let group = e.group.as_deref().unwrap_or_default();
            let name = normalise(&e.name);
            group.to_lowercase().contains("sidebar")
                || matches!(e.role.as_str(), "tab" | "radio")
                || (e.group != own.group && !name.is_empty() && title.starts_with(&name))
        };
        let mut others = s
            .elements
            .iter()
            .filter(|e| e.r != ours && e.states.selected);
        others.all(|e| is_place(e) && !has_keyboard(e))
    }

    fn name_of(&self, ctx: &Context<'_>, input: &Input) -> String {
        let id = match input {
            Input::OpenApp { bundle_id } if *bundle_id != ctx.app.bundle_id => bundle_id,
            Input::OpenUrl { .. } => {
                return shorten(&ctx.receiver.unwrap_or(ctx.app).name, 60);
            }
            _ => return shorten(&ctx.app.name, 60),
        };
        self.known_apps
            .get(id)
            .map_or_else(|| shorten(id, 80), |a| shorten(&a.name, 60))
    }

    fn card(&self, input: &Input, ctx: &Context<'_>, assessed: &Assessed) -> Approval {
        let finding = &assessed.finding;
        let app = self.name_of(ctx, input);
        let verb = if finding.is_final() {
            finding.kind.verb()
        } else {
            match input {
                Input::Click { .. } => "Click",
                Input::Type { .. } => "Type",
                Input::Key { .. } | Input::Media { .. } => "Press",
                Input::Scroll { .. } => "Scroll",
                Input::Drag { .. } => "Drag",
                Input::Select { .. } => "Select in",
                Input::Slide { .. } => "Set",
                Input::Hover { .. } => "Point at",
                Input::Menu { .. } => "Choose",
                Input::OpenApp { .. } | Input::OpenUrl { .. } => "Open",
                Input::FocusWindow { .. } => "Switch to",
            }
        };
        let target = match input {
            Input::OpenApp { .. } => app.clone(),
            Input::Click { target, .. }
            | Input::Type { target, .. }
            | Input::Drag { from: target, .. }
            | Input::Select { target, .. }
            | Input::Slide { target, .. }
            | Input::Hover { target }
                if !target.confirmed_name =>
            {
                // The model's wording must not pass for a label.
                format!(
                    "a place found by sight, which I took for “{}”",
                    shorten(&target.name, 80)
                )
            }
            _ => {
                let name = match finding.target.trim() {
                    "" => "an unlabelled control".into(),
                    name => shorten(name, 200),
                };
                match &finding.place {
                    Some(place) => format!("{name}, {place}"),
                    None => name,
                }
            }
        };
        let mut details = finding.details.clone();
        if assessed.needs_grant.is_some() {
            details.push((
                "First use".into(),
                format!("Approving also lets me use {app} for the rest of this task."),
            ));
        }
        Approval {
            id: String::new(),
            risk: if finding.is_final() {
                Risk::External
            } else {
                Risk::Recoverable
            },
            app,
            verb: verb.into(),
            target,
            details,
            reason: finding.reason.clone(),
            from_screen: finding.from_screen.as_deref().map(clean),
        }
    }

    /// Keep an input until the person has answered, or has let the heads-up pass.
    fn hold(
        &mut self,
        input: Input,
        ctx: &Context<'_>,
        assessed: &Assessed,
        is_card: bool,
        epoch: Epoch,
    ) -> String {
        let digest = digest(&input, epoch);
        let mut card = self.card(&input, ctx, assessed);
        self.issued += 1;
        let id = format!(
            "{}{}-{:02x}{:02x}{:02x}{:02x}",
            if is_card { "a" } else { "u" },
            self.issued,
            digest[0],
            digest[1],
            digest[2],
            digest[3]
        );
        card.id.clone_from(&id);
        let granted = assessed.needs_grant.clone();
        let pending = Pending {
            epoch,
            digest,
            content: is_card.then(|| content_of(ctx.snapshot, &input)),
            card,
            kind: assessed.finding.is_final().then_some(assessed.finding.kind),
            grants: granted.into_iter().chain(opened_by(&input, ctx)).collect(),
            note: assessed.note(ctx.snapshot),
            after: After::new(&input, ctx),
            input,
        };
        self.pending.insert(id.clone(), pending);
        id
    }
}

/// Everything known about one input.
struct Assessed {
    finding: Finding,
    /// The app that still needs the person's go-ahead for this task, because they want to be asked about it.
    needs_grant: Option<String>,
    /// How a heads-up would put it.
    line: (String, String),
}

impl Assessed {
    fn note(&self, s: &Snapshot) -> Note {
        let is_content = |e: &Element| {
            is_editable(&e.role)
                && !is_static(&e.role)
                && !scene::finds(e)
                && e.value.as_deref().is_some_and(|v| !v.trim().is_empty())
        };
        let has_file = self.finding.details.iter().any(|(k, _)| k == "File");
        Note {
            is_one_of_a_kind: self.finding.kind != Kind::Publish
                || has_file
                || s.elements.iter().any(is_content),
            is_letter: self.finding.kind == Kind::Send,
            goes_out: self.finding.kind.goes_out(),
            details: self.finding.details.clone(),
        }
    }
}

enum Answer {
    Go,
    /// Say it, and go ahead.
    Tell,
    Ask,
}

/// The app that opens an address for the person. They asked for the page, so its browser needs no card of its own.
fn opened_by(input: &Input, ctx: &Context<'_>) -> Option<String> {
    let receiver = ctx
        .receiver
        .filter(|_| matches!(input, Input::OpenUrl { .. }))?;
    Some(receiver.bundle_id.clone())
}

fn strictest(a: AppRule, b: AppRule) -> AppRule {
    let strictness = |r: &AppRule| match r {
        AppRule::Allow => 0,
        AppRule::Ask => 1,
        AppRule::Never => 2,
    };
    std::cmp::max_by_key(a, b, strictness)
}

/// Countdowns and unread counts change by themselves. Amounts to pay are on the card.
fn without_digits(s: &str) -> String {
    s.replace(|c: char| c.is_numeric(), "")
}

/// A card without what ticks in the title of its window.
fn still(mut card: Approval) -> Approval {
    for (label, value) in &mut card.details {
        if label == "Window" {
            *value = without_digits(value);
        }
    }
    card
}

/// Hash of everything the person could have read before approving: fields, choices, title and
/// headings, and in a dialog every word. A key also depends on what has the focus, and a click on where a link leads.
fn content_of(s: &Snapshot, input: &Input) -> [u8; 32] {
    let mut h = Sha256::new();
    let mut add = |part: &str| {
        h.update((part.len() as u64).to_le_bytes());
        h.update(part.as_bytes());
    };
    add(&s.app.bundle_id);
    add(&s.window.window.to_string());
    add(&without_digits(&s.window.title));
    if let (Input::Key { .. }, Some(focus)) = (input, s.focus) {
        add(&focus.to_string());
    }
    if let Input::Click { target, .. } = input
        && let Some(url) = s
            .elements
            .iter()
            .find(|e| e.r == target.r)
            .and_then(|e| e.url.as_deref())
    {
        add(url);
    }
    let is_modal = s.window.modal
        || s.elements
            .iter()
            .any(|e| matches!(e.role.as_str(), "sheet" | "dialog" | "alert"));
    for e in s
        .elements
        .iter()
        .filter(|e| !e.secure && (e.role == "heading" || (is_modal && is_static(&e.role))))
    {
        add(&without_digits(&e.name));
    }
    for e in s.elements.iter().filter(|e| {
        // Plain text has no value. It is left out, because clocks and counters change by themselves.
        let holds_value = e.value.is_some()
            && (is_editable(&e.role) || matches!(e.role.as_str(), "popup" | "slider" | "stepper"));
        !e.secure && (holds_value || e.states.checked.is_some() || e.states.selected)
    }) {
        add(&e.r.to_string());
        add(&e.name);
        add(e.value.as_deref().unwrap_or_default());
        add(match (e.states.checked, e.states.selected) {
            (Some(true), _) => "on",
            (Some(false), _) => "off",
            (None, true) => "selected",
            (None, false) => "",
        });
    }
    h.finalize().into()
}
