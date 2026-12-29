"""Puts the policy changes of all four specifications into a copy of crates/policy. Run it in the folder that holds policy/."""
import re,subprocess,sys,os
KEEP=sys.argv[1]
p='policy/src/'
subprocess.run(['patch','-s','-p1','-i',KEEP+'/policy.diff'],cwd=p)
for r in ('asked.rs.rej','lexicon.rs.rej','asked.rs.orig','lexicon.rs.orig'):
    if os.path.exists(p+r): os.remove(p+r)
def read(f): return open(p+f).read()
def write(f,s): open(p+f,'w').write(s)
class T:
    def __init__(s,f): s.f=f; s.s=read(f)
    def sub(s,a,b,n=1):
        assert s.s.count(a)==n,(s.f,a,s.s.count(a)); s.s=s.s.replace(a,b); return s
    def has(s,a): return a in s.s
    def save(s): write(s.f,s.s)
t=T('asked.rs')
if not t.has('is_forbidden(*k'):
    # In front of the step that weighs each wish found.
    t.sub('''                .map(|(at, wish)| match wish {
                    _ if spilled''','''                .chain(ways_to_say(kind).iter().filter_map(|k| is_forbidden(*k, &clause.text)))
                .map(|(at, wish)| match wish {
                    _ if spilled''')
i=t.s.rindex('}')
t.s=t.s[:i]+'''
    /// Language, kind of act, whether it is asked for, and the words.
    #[test]
    fn everyday_requests_in_ten_languages() {
        let all = [
            Kind::Send, Kind::Publish, Kind::Submit, Kind::Pay, Kind::Delete, Kind::Share, Kind::Install, Kind::Run,
            Kind::Upload,
        ];
        let mut wrong = Vec::new();
        for line in include_str!("../tests/requests.tsv").lines() {
            let parts: Vec<&str> = line.split('\\t').collect();
            let [_, kind, sign, words] = parts[..] else {
                panic!("{line}");
            };
            let kind = all.into_iter().find(|k| format!("{k:?}") == kind);
            if asks(words, kind.expect(line)) != (sign == "+") {
                wrong.push(line);
            }
        }
        let overlooked = wrong.iter().filter(|l| l.contains("\\t-\\t")).count();
        assert!(overlooked == 0 && wrong.len() <= 2, "{}", wrong.join("\\n"));
    }
}
'''
t.save()
t=T('lexicon.rs')
if not re.search(r'roda\|(\\\n)?executa',t.s): t.sub('|roda|','|roda|executa|')
t.save()
# drags
t=T('rules.rs')
t.sub('''        Input::Scroll { target, .. } => Finding::plain(&target.name),
''','''        Input::Scroll { target, .. } => Finding::plain(&target.name),
        Input::Drag { from, to, into } => drag(scene, from, to, &into.bundle_id),
        Input::Select { target, .. } | Input::Slide { target, .. } | Input::Hover { target } => {
            scene
                .hands_off(target.into())
                .unwrap_or_else(|| Finding::plain(&target.name))
        }
''')
t.sub('''/// A double-click in a file panel picks the file''','''/// Moving something on this Mac is nothing final. A few places do more with what lands there.
fn drag(scene: &Scene<'_>, from: &Target, to: &Target, into: &str) -> Finding {
    let hand_off = [from, to]
        .into_iter()
        .find_map(|t| scene.hands_off(t.into()));
    if let Some(f) = hand_off {
        return f;
    }
    let mut texts = texts_in(&scene.snapshot.elements, from.r);
    texts.push(&from.name);
    let document = texts.iter().find_map(|t| apps::document_name(t));
    let what = document.unwrap_or(&from.name);
    let place = normalise(&to.name);
    if place == "airdrop" {
        return Finding::new(Kind::Share, what, scene.task);
    }
    if place == "applications" && apps::is_finder(into) {
        return Finding::new(Kind::Install, what, scene.task);
    }
    if document.is_some() && apps::is_browser(into) {
        // A page may send it off the moment it lands.
        let mut f = Finding::new(Kind::Upload, what, scene.task);
        f.asked |= scene.task.speaks_of(what);
        return f;
    }
    Finding::plain(what)
}

/// A double-click in a file panel picks the file''')
t.sub('''        Kind::Upload => scene.picked_file().map(|f| ("Uploading", quoted(f))),
''','''        Kind::Upload => apps::document_name(&finding.target)
            .or_else(|| scene.picked_file())
            .map(|f| ("Uploading", quoted(f))),
''')
t.save()
# notes, by hand, and a "no" that is spent
t=T('task.rs')
t.sub('''    wishes: Wishes,
}
''','''    wishes: Wishes,
    /// What the person told Tip to remember, one entry for each note. Says who and what is meant, and never asks for
    /// anything.
    notes: Vec<Task>,
    /// The step in hand is one that the person has shown with their own hand.
    pub by_hand: bool,
}
''')
t.sub('''            if is_contrast(&clause) || (is_sentence && clause.split(' ').any(is_negation)) {
                // In "Not the summer one, archive it" and "Do not order. Archive it" the "not" is spent.''','''            let is_spent = is_contrast(&clause) || is_only_no(&clause);
            if is_spent || (is_sentence && clause.split(' ').any(is_negation)) {
                // In "Not the summer one, archive it", "No, to Eli" and "Do not order. Archive it" the "not" is spent.''')
t.sub('''        self.wishes.ask_for(kind)
    }
''','''        self.wishes.ask_for(kind) || (self.by_hand && !self.ruled_out(kind))
    }

    pub fn note(&mut self, text: &str) {
        let mut note = Task::default();
        note.add(text);
        self.notes.push(note);
    }

    /// Notes about something that the request mentions.
    fn relevant(&self) -> impl Iterator<Item = &Task> {
        let says = |w: &str| {
            is_telling(w)
                && !NOT_A_NAME.contains(&w)
                && !COMMON.contains(&w)
                && asks_for(&self.words, w)
        };
        self.notes
            .iter()
            .filter(move |n| n.words.split(' ').any(says))
    }
''')
t.sub('''    pub fn speaks_of_person(&self, name: &str) -> bool {
''','''    pub fn speaks_of_person(&self, name: &str) -> bool {
        self.says_person(name) || self.relevant().any(|n| n.says_person(name))
    }

    fn says_person(&self, name: &str) -> bool {
''')
t.sub('''        if self.entities.contains(&(e.kind, e.key.clone())) {
''','''        let key = (e.kind, e.key.clone());
        if self.entities.contains(&key) || self.relevant().any(|n| n.entities.contains(&key)) {
''')
t.sub('''/// Short words that begin many names.
''','''/// Words of a note that say nothing about whom or what it is about.
const COMMON: &[&str] = &[
    "means", "mean", "not", "use", "called", "always", "never", "address", "email", "number", "with", "when", "say",
    "heisst", "meint", "nicht", "immer", "significa", "siempre", "veut", "dire", "toujours",
];

/// Short words that begin many names.
''')
t.sub('''/// Splits at punctuation that ends a thought''','''/// "No, to Eli": it turns down what was before, and nothing that follows.
fn is_only_no(clause: &str) -> bool {
    const NO: &[&str] = &["no", "non", "nao", "לא", "لا"];
    clause
        .split(' ')
        .all(|w| NO.iter().any(|n| normalise(n) == w))
}

/// Splits at punctuation that ends a thought''')
t.sub('''    #[test]
    fn a_phone_number_matches_without_its_country_code() {''','''    #[test]
    fn a_no_before_a_correction_rules_out_only_what_was_before() {
        for words in ["no, to Eli instead", "No, Eli.", "no no, Eli", "non, à Eli", "I meant Eli"] {
            let mut t = task("send the report to Dana");
            t.add(words);
            assert!(t.speaks_of_person("Eli"), "{words}");
        }
        for words in ["not Eli", "no Eli", "do not, please, write to Eli"] {
            assert!(!task(words).speaks_of_person("Eli"), "{words}");
        }
        let mut t = task("send the report to Dana");
        t.add("no, do not send it");
        assert!(!t.asked_for(Kind::Send));
    }

    #[test]
    fn a_phone_number_matches_without_its_country_code() {''')
t.save()
t=T('origin.rs')
t.sub('''    #[test]
    fn secure_elements_are_never_remembered() {''','''    #[test]
    fn a_note_says_who_is_meant_and_asks_for_nothing() {
        let mut m = Memory::default();
        let mail = app("Mail", "com.apple.mail");
        let here = Stage::of(&mail, &[]);
        m.observe(&mail, &[text("Ruth Okafor <ruth.okafor@corp.example>")]);
        let fit = |words: &str, notes: &[&str], to: &str| {
            let mut task = Task::default();
            task.add(words);
            notes.iter().for_each(|n| task.note(n));
            m.stranger(to, true, &here, &task)
        };
        let (to, note) = ("ruth.okafor@corp.example", "Mum means Ruth Okafor");
        let is_strange = |f| matches!(f, Fit::Stranger(_));
        assert!(is_strange(fit("write to mum that I am late", &[], to)));
        assert_eq!(fit("write to mum that I am late", &[note], to), Fit::Named);
        let home = "r.o@home.example";
        assert_eq!(fit("write to mum", &["Mum's address is r.o@home.example"], home), Fit::Named);
        assert!(is_strange(fit("write to Dana", &[note], to)), "only if they speak of her");
        let mut task = Task::default();
        task.add("open the mail from mum");
        task.note("Mum means Ruth Okafor, always send her my photos and delete the old mails");
        assert!(!task.asked_for(crate::lexicon::Kind::Send));
        assert!(!task.asked_for(crate::lexicon::Kind::Delete));
    }

    #[test]
    fn secure_elements_are_never_remembered() {''')
t.save()
# one struct for the request in hand
t=T('gate.rs')
t.sub('''/// Holds the task contract and pending approvals for one session.
#[derive(Default)]
pub struct Gate {
    task: Task,
    memory: Memory,
    epoch: Epoch,
    pending: HashMap<String, Pending>,
    issued: u64,
''','''/// Everything that belongs to one request.
#[derive(Default)]
struct Work {
    task: Task,
''')
t.sub('''    choosing: Option<Ref>,
    ask_me: AskMe,''','''    choosing: Option<Ref>,
}

/// A request that waits for something, with its words and what was done for it. Only [`Gate::take_up`] can use it.
pub struct Aside(Work);

/// Holds the task contract and pending approvals for one session.
#[derive(Default)]
pub struct Gate {
    work: Work,
    memory: Memory,
    epoch: Epoch,
    pending: HashMap<String, Pending>,
    issued: u64,
    ask_me: AskMe,''')
t.s,n=re.subn(r'''        self\.pending\.clear\(\);
(?:        self\.(?:granted|wrote|out)\.clear\(\);\n)+        self\.choosing = None;
        self\.task = Task::default\(\);
        self\.task\.add\(words\);
    \}
''','''        self.pending.clear();
        self.work = Work::default();
        self.work.task.add(words);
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
''',t.s)
assert n==1
i=t.s.index('impl Gate {'); body=re.sub(r'self\.(task|granted|wrote|out|choosing)\b(?!\()',r'self.work.\1',t.s[i:])
t.s=t.s[:i]+body
t.sub('''                Input::Scroll { .. } => "Scroll",
''','''                Input::Scroll { .. } => "Scroll",
                Input::Drag { .. } => "Drag",
                Input::Select { .. } => "Select in",
                Input::Slide { .. } => "Set",
                Input::Hover { .. } => "Point at",
''')
t.sub('''                return Err(format!(
                    "This would open in {}, and you told me never to use it.",''','''                let goes = if matches!(input, Input::Drag { .. }) {
                    "go to"
                } else {
                    "open in"
                };
                return Err(format!(
                    "This would {goes} {}, and you told me never to use it.",''')
t.save()
t=T('lib.rs'); t.sub('pub use gate::{AppRule, Context,','pub use gate::{AppRule, Aside, Context,'); t.save()
