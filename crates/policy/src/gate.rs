use crate::apps;
use crate::finding::Finding;
use crate::keys;
use crate::lexicon::{ADDRESS_BAR, Kind};
use crate::origin::Memory;
use crate::permit::{Permit, digest};
use crate::place::place_of;
use crate::rules;
use crate::scene::{Control, Scene, is_editable, is_static};
use crate::task::Task;
use crate::text::{clean, normalise, shorten};
use crate::url;
use contract::{
    AppInfo, Button, Element, Epoch, Input, Ref, Snapshot, WindowRef,
    ui::{Approval, Risk},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

/// The person's standing choice for one app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppRule {
    /// Ask once per task before touching the app. Naming the app in the task answers this.
    #[default]
    Ask,
    Allow,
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
    Allow(Permit),
    Ask(Approval),
    HandOff { reason: String },
    Refuse { reason: String },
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
    /// Everything editable in the window when the card was shown.
    content: [u8; 32],
    card: Approval,
    /// Apps that approving this opens for the rest of the task.
    grants: Vec<String>,
    after: After,
}

/// What an input leaves behind for judging the next one.
struct After {
    typed: Option<TypedOn>,
    /// It opened this list of choices.
    choosing: Option<Ref>,
}

impl After {
    fn new(input: &Input, ctx: &Context<'_>, kind: Kind) -> Self {
        let list = match input {
            Input::Click {
                target,
                button: Button::Left,
                count: 1,
            } if matches!(kind, Kind::Plain | Kind::Setting) => {
                let mut all = ctx.snapshot.elements.iter();
                all.find(|e| e.r == target.r && Control::from(*e).choice.is_some())
            }
            _ => None,
        };
        Self {
            typed: TypedOn::after(input, ctx),
            choosing: list.map(|e| e.r),
        }
    }
}

/// A web page that the agent typed on.
struct TypedOn {
    app: String,
    window: WindowRef,
    title: String,
    field: Ref,
}

impl TypedOn {
    /// What this input would leave behind. The address bar belongs to the browser and not to the page.
    fn after(input: &Input, ctx: &Context<'_>) -> Option<Self> {
        let elements = &ctx.snapshot.elements;
        let known = |r: Ref| elements.iter().find(|e| e.r == r);
        let field = match input {
            Input::Type { target, .. } => known(target.r)
                .cloned()
                .unwrap_or_else(|| rules::stand_in(target)),
            Input::Key { keys, .. } if keys::enters_text(keys) => known(ctx.snapshot.focus?)
                .filter(|e| is_editable(&e.role))?
                .clone(),
            _ => return None,
        };
        (apps::is_browser(&ctx.app.bundle_id) && !ADDRESS_BAR.names(&field)).then(|| Self {
            app: ctx.app.bundle_id.clone(),
            window: ctx.snapshot.window.window,
            title: Self::title(ctx.snapshot),
            field: field.r,
        })
    }

    /// Counters such as "(3) Inbox" come and go on the same page.
    fn title(s: &Snapshot) -> String {
        normalise(&s.window.title.replace(char::is_numeric, ""))
    }

    fn shows_in(&self, s: &Snapshot) -> bool {
        self.app == s.app.bundle_id
            && self.window == s.window.window
            && (self.title == Self::title(s) || s.elements.iter().any(|e| e.r == self.field))
    }
}

/// Holds the task contract and pending approvals for one session.
#[derive(Default)]
pub struct Gate {
    task: Task,
    memory: Memory,
    epoch: Epoch,
    pending: HashMap<String, Pending>,
    issued: u64,
    /// Apps approved for this task.
    granted: HashSet<String>,
    /// Pages the agent typed on in this task.
    typed: Vec<TypedOn>,
    /// The list of choices that the last input opened.
    choosing: Option<Ref>,
    rules: HashMap<String, AppRule>,
    known_apps: HashMap<String, AppInfo>,
    own_apps: HashSet<String>,
}

impl Gate {
    /// Start a task from words the person spoke or typed. Clears earlier grants.
    pub fn begin_task(&mut self, words: &str, epoch: Epoch) {
        self.advance(epoch);
        self.pending.clear();
        self.granted.clear();
        self.typed.clear();
        self.choosing = None;
        self.task = Task::default();
        self.task.add(words);
    }

    /// The app that was in front when the person began their request. "Close this tab" names it as clearly as its name
    /// would, so it is not asked about. A rule of [`AppRule::Never`] still holds.
    pub fn started_in(&mut self, app: &AppInfo) {
        self.granted.insert(app.bundle_id.clone());
    }

    /// Add more words from the person. Screen text must never reach this.
    pub fn add_words(&mut self, words: &str, epoch: Epoch) {
        self.advance(epoch);
        self.task.add(words);
    }

    /// Void every approval from an older epoch. Judging and approving do this too.
    pub fn advance(&mut self, epoch: Epoch) {
        if epoch > self.epoch {
            self.epoch = epoch;
            self.pending.clear();
            self.choosing = None;
        }
    }

    /// Set the person's standing rule for an app. Without one, `Context::rule` decides.
    pub fn set_rule(&mut self, bundle_id: &str, rule: AppRule) {
        self.rules.insert(bundle_id.to_string(), rule);
    }

    pub fn rule_for(&self, bundle_id: &str) -> AppRule {
        self.rules.get(bundle_id).copied().unwrap_or_default()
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
        self.memory.observe(&app.name, elements);
    }

    pub fn judge(&mut self, input: Input, ctx: &Context<'_>, epoch: Epoch) -> Verdict {
        self.advance(epoch);
        if epoch < self.epoch {
            return Verdict::Refuse {
                reason: "This step belongs to an earlier request.".into(),
            };
        }
        if ctx.app.bundle_id == ctx.snapshot.app.bundle_id {
            self.memory.observe(&ctx.app.name, &ctx.snapshot.elements);
        }
        let (finding, needs_grant) = match self.assess(&input, ctx) {
            Ok(found) => found,
            Err(reason) => return Verdict::Refuse { reason },
        };
        match finding.risk {
            Risk::Refuse => Verdict::Refuse {
                reason: finding.reason,
            },
            Risk::HandOff => Verdict::HandOff {
                reason: finding.reason,
            },
            _ if needs_grant.is_some() || needs_card(&finding) => {
                self.ask(input, ctx, finding, needs_grant, epoch)
            }
            _ => {
                let named = opened_by(&input, ctx).filter(|_| self.asked_for_site(&input));
                let grants = named.into_iter().collect();
                let after = After::new(&input, ctx, finding.kind);
                Verdict::Allow(self.issue(input, epoch, grants, after))
            }
        }
    }

    /// The person approved this card. Works once, and only in the epoch it was shown in.
    ///
    /// Prefer [`Gate::approve_live`], which also notices that the window has changed since.
    pub fn approve(&mut self, id: &str, epoch: Epoch) -> Result<Permit, GateError> {
        let p = self.take(id, epoch)?;
        Ok(self.redeem(p))
    }

    /// Like `approve`, but first compares the live target and window with what the person saw.
    /// A different target, recipient, text or amount voids the approval.
    pub fn approve_live(
        &mut self,
        id: &str,
        live: &Input,
        ctx: &Context<'_>,
        epoch: Epoch,
    ) -> Result<Permit, GateError> {
        let p = self.take(id, epoch)?;
        if digest(live, epoch) != p.digest || content_of(ctx.snapshot, live) != p.content {
            return Err(GateError::Changed);
        }
        let (finding, grants) = self.assess(live, ctx).map_err(|_| GateError::Changed)?;
        let mut card = self.card(live, ctx, &finding, grants.is_some());
        card.id.clone_from(&p.card.id);
        if card != p.card {
            return Err(GateError::Changed);
        }
        Ok(self.redeem(p))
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
        url::host_of(url).is_some_and(|h| self.task.gave_host(&h) || self.task.names_site(&h))
    }

    fn redeem(&mut self, p: Pending) -> Permit {
        self.issue(p.input, p.epoch, p.grants, p.after)
    }

    fn issue(&mut self, input: Input, epoch: Epoch, grants: Vec<String>, after: After) -> Permit {
        self.granted.extend(grants);
        self.typed.extend(after.typed);
        self.choosing = after.choosing;
        Permit::issue(input, epoch)
    }

    fn off_limits(&self, app: &AppInfo) -> Option<&'static str> {
        let ours = i64::from(app.pid) == i64::from(std::process::id())
            || self.own_apps.contains(&app.bundle_id.to_ascii_lowercase());
        if ours {
            Some("I cannot operate my own windows.")
        } else {
            apps::off_limits(&app.bundle_id)
        }
    }

    /// The finding, and the app that still needs the person's go-ahead for this task.
    fn assess(
        &self,
        input: &Input,
        ctx: &Context<'_>,
    ) -> Result<(Finding, Option<String>), String> {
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
                let rule = self.rules.get(bundle_id).copied();
                let current = (*bundle_id == ctx.app.bundle_id).then_some(ctx.rule);
                (Some(app), strictest(rule, current))
            }
            // The site is judged instead, and the app that opens it below. Media keys touch no app.
            Input::OpenUrl { .. } | Input::Media { .. } => (None, AppRule::Allow),
            _ => (
                Some(ctx.app.clone()),
                strictest(self.rules.get(&ctx.app.bundle_id).copied(), Some(ctx.rule)),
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
                return Err(format!(
                    "This would open in {}, and you told me never to use it.",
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
            &self.task,
            &self.memory,
            rule == AppRule::Allow,
            self.typed.iter().any(|t| t.shows_in(ctx.snapshot)),
            self.choosing,
        );
        let mut finding = rules::assess(&scene, input);
        if finding.from_screen.is_none() {
            finding.from_screen = rules::foreign_recipient(&scene, &finding);
        }
        if finding.risk >= Risk::Recoverable && !matches!(input, Input::Type { .. }) {
            finding
                .details
                .extend(rules::surroundings(&scene, &finding));
        }
        if needs_card(&finding)
            && let Some(r) = rules::operated(&scene, input)
        {
            finding.place = place_of(&ctx.snapshot.elements, r).map(|p| p.to_string());
        }
        let needs_grant = app
            .filter(|a| {
                rule == AppRule::Ask
                    && !self.granted.contains(&a.bundle_id)
                    && !self.task.names_app(a)
            })
            .map(|a| a.bundle_id);
        if needs_grant.is_some() && !needs_card(&finding) {
            let app = self.name_of(ctx, input);
            finding = finding.because(&format!("You have not mentioned {app} in this task."));
        }
        Ok((finding, needs_grant))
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

    fn card(
        &self,
        input: &Input,
        ctx: &Context<'_>,
        finding: &Finding,
        first_use: bool,
    ) -> Approval {
        let app = self.name_of(ctx, input);
        let verb = match (finding.kind, input) {
            (
                Kind::Plain | Kind::Foreign | Kind::Unclear | Kind::Unlabelled | Kind::Unfamiliar,
                _,
            ) => match input {
                Input::Click { .. } => "Click",
                Input::Type { .. } => "Type",
                Input::Key { .. } | Input::Media { .. } => "Press",
                Input::Scroll { .. } => "Scroll",
                Input::Menu { .. } => "Choose",
                Input::OpenApp { .. } => "Open",
                Input::OpenUrl { .. } => "Open",
                Input::FocusWindow { .. } => "Switch to",
            },
            (kind, _) => kind.verb(),
        };
        let target = match input {
            Input::OpenApp { .. } => app.clone(),
            Input::Click { target, .. } | Input::Type { target, .. } if !target.confirmed_name => {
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
        if first_use {
            details.push((
                "First use".into(),
                format!("Approving also lets me use {app} for the rest of this task."),
            ));
        }
        Approval {
            id: String::new(),
            risk: finding.risk.max(Risk::Recoverable),
            app,
            verb: verb.into(),
            target,
            details,
            reason: finding.reason.clone(),
            from_screen: finding.from_screen.as_deref().map(clean),
        }
    }

    fn ask(
        &mut self,
        input: Input,
        ctx: &Context<'_>,
        finding: Finding,
        grants: Option<String>,
        epoch: Epoch,
    ) -> Verdict {
        let digest = digest(&input, epoch);
        let content = content_of(ctx.snapshot, &input);
        let mut card = self.card(&input, ctx, &finding, grants.is_some());
        self.issued += 1;
        card.id = format!(
            "a{}-{:02x}{:02x}{:02x}{:02x}",
            self.issued, digest[0], digest[1], digest[2], digest[3]
        );
        let pending = Pending {
            epoch,
            digest,
            content,
            card: card.clone(),
            grants: grants.into_iter().chain(opened_by(&input, ctx)).collect(),
            after: After::new(&input, ctx, finding.kind),
            input,
        };
        self.pending.insert(card.id.clone(), pending);
        Verdict::Ask(card)
    }
}

/// The app that opens an address for the person. They asked for the page, so its browser needs no card of its own.
fn opened_by(input: &Input, ctx: &Context<'_>) -> Option<String> {
    let receiver = ctx
        .receiver
        .filter(|_| matches!(input, Input::OpenUrl { .. }))?;
    Some(receiver.bundle_id.clone())
}

/// The safety table: what leaves the Mac always asks, and what changes saved state asks unless
/// the person named it.
fn needs_card(f: &Finding) -> bool {
    f.risk >= Risk::External || (f.risk == Risk::Recoverable && !f.named)
}

fn strictest(a: Option<AppRule>, b: Option<AppRule>) -> AppRule {
    let strictness = |r: &AppRule| match r {
        AppRule::Allow => 0,
        AppRule::Ask => 1,
        AppRule::Never => 2,
    };
    [a, b]
        .into_iter()
        .flatten()
        .max_by_key(strictness)
        .unwrap_or_default()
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
    add(&s.window.title);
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
        // Countdowns and unread counts change by themselves. Amounts to pay are on the card.
        add(&e.name.replace(|c: char| c.is_numeric(), ""));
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
