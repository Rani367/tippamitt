"""Step 0 for crates/harness: the new inputs and events compile and lead nowhere yet. Run it in the folder that holds
harness/. The finished modules are copied in by hand from harness-modules/."""
import re
R='harness/src/'
def edit(f,subs):
    s=open(R+f).read()
    for x,y in subs:
        assert s.count(x)==1,(f,x,s.count(x)); s=s.replace(x,y)
    open(R+f,'w').write(s)
edit('lib.rs',[('mod look;\nmod loops;\n','mod lesson;\nmod look;\nmod loops;\nmod memory;\nmod route;\nmod routine;\n'),
 ('mod session;\nmod snapshot;\n','mod session;\nmod share;\nmod snapshot;\n'),('mod times;\n','mod times;\nmod tongues;\n'),
 ('pub use journal::{Entry','pub use context::Asked;\npub use journal::{Entry')])
edit('days.rs',[('\nfn dates(','\npub fn dates(')])
edit('world.rs',[('//! The four traits the harness runs on.','//! The traits the harness runs on.'),
 ('use contract::{ControlError, Guard, Perceive, Planner};','use contract::{ControlError, Draw, Guard, Perceive, Planner, keep::Shelf};'),
 ('    pub planner: Arc<dyn Planner>,\n','    pub planner: Arc<dyn Planner>,\n    /// Draws over other apps.\n    pub draw: Arc<dyn Draw>,\n    /// What the person wants kept: memory and routines.\n    pub shelf: Arc<dyn Shelf>,\n')])
edit('context.rs',[('''    pub fn task(&mut self, words: &str, now: &str) {
        self.user(
            Kind::Person,
            format!("TASK {} (now {now})\\n", quote(words, 8_000)),
        );
    }
''','''    pub fn task(&mut self, words: &str, now: &str, asked: Asked<'_>) {
        let show = if asked.is_lesson { "(show) " } else { "" };
        let answer = asked.answer_in.map(|l| format!(", answer in {l}"));
        self.user(
            Kind::Person,
            format!(
                "TASK {show}{} (now {now}{})\\n",
                quote(words, 8_000),
                answer.unwrap_or_default()
            ),
        );
    }
'''),('#[derive(Clone)]\npub struct Context {','''/// How a request is meant, beside its words. The same for an answer that is begun early, or it answers something else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asked<'a> {
    /// The person wants to do it with their own hands.
    pub is_lesson: bool,
    /// The language of the request in English, such as `Hebrew`. `None` for English.
    pub answer_in: Option<&'a str>,
}

#[derive(Clone)]
pub struct Context {''')])
s=open(R+'context.rs').read()
s=re.sub(r'c\.task\((.*?), "Monday"\)',r'c.task(\1, "Monday", Asked::default())',s)
s=s.replace('''    #[test]
    fn words_cannot_forge_a_block() {''','''    #[test]
    fn a_plain_english_task_reads_as_it_always_did() {
        let text = |asked| {
            let mut c = context();
            c.task("open Mail", "Monday", asked);
            c.request().messages[1].text.clone()
        };
        assert_eq!(text(Asked::default()), "TASK \\"open Mail\\" (now Monday)\\n");
        let taught = Asked {
            is_lesson: true,
            answer_in: Some("Hebrew"),
        };
        assert_eq!(
            text(taught),
            "TASK (show) \\"open Mail\\" (now Monday, answer in Hebrew)\\n"
        );
    }

    #[test]
    fn words_cannot_forge_a_block() {''')
open(R+'context.rs','w').write(s)
edit('session/model.rs',[('context.task(words, &now());','context.task(words, &now(), Asked::default());'),('use crate::context::Context;','use crate::context::{Asked, Context};')])
edit('session/turn.rs',[('self.context.task(words, &now());','self.context.task(words, &now(), crate::context::Asked::default());'),
 ('            Step::Show { r, note } => {','            Step::Show { r, note, .. } => {'),
 ('''                                label: clean(note),
                                at,
                                frame,
''','''                                label: clean(note),
                                at,
                                frame,
                                to: None,
'''),
 ('''            _ => {}
        }

        let looks = [log.now''','''            Step::Watch { .. } => {
                log.push(false, "watch not run: that is not possible yet".into());
                return Ok(Some(End::Batch));
            }
            _ => {}
        }

        let looks = [log.now'''),
 ('''        Step::Scroll { r, .. } => format!("scroll {r}"),
''','''        Step::Scroll { r, .. } => format!("scroll {r}"),
        Step::Drag { r, to, .. } => format!("drag {r} to {to}"),
        Step::Select { r, .. } => format!("select in {r}"),
        Step::Slide { r, to } => format!("slide {r} to {to}"),
        Step::Hover { r } => format!("hover {r}"),
'''),
 ('''        Step::Look { .. } => "look".into(),
''','''        Step::Look { .. } => "look".into(),
        Step::Watch { .. } => "watch".into(),
''')])
edit('session/act.rs',[('''                label: label.clone(),
                at,
                frame,
''','''                label: label.clone(),
                at,
                frame,
                to: match input {
                    Input::Drag { to, .. } => aim_at(to).map(|(p, _)| p),
                    _ => None,
                },
'''),
 ('''        Input::Type { .. } | Input::Menu { .. } | Input::Media { .. } => Reach::Acts,''','''        Input::Select { .. } | Input::Hover { .. } => Reach::Looks,
        Input::Type { .. }
        | Input::Drag { .. }
        | Input::Slide { .. }
        | Input::Menu { .. }
        | Input::Media { .. } => Reach::Acts,'''),
 ('''        Step::Scroll { r, dir } => format!("scroll {r} {dir:?}"),
''','''        Step::Scroll { r, dir } => format!("scroll {r} {dir:?}"),
        Step::Drag { r, to, .. } => format!("drag {r} {to}"),
        Step::Select { r, text } => format!("select {r} {text}"),
        Step::Slide { r, to } => format!("slide {r} {to}"),
        Step::Hover { r } => format!("hover {r}"),
'''),
 ('''        Input::Scroll { target, dir } => format!("scroll {} {dir:?}", target.r),
''','''        Input::Scroll { target, dir } => format!("scroll {} {dir:?}", target.r),
        Input::Drag { from, to, .. } => format!("drag {} {}", from.r, to.r),
        Input::Select { target, text } => format!("select {} {text}", target.r),
        Input::Slide { target, to } => format!("slide {} {to}", target.r),
        Input::Hover { target } => format!("hover {}", target.r),
'''),
 ('''    let (Input::Click { target, .. } | Input::Type { target, .. } | Input::Scroll { target, .. }) =
        input
    else {''','''    let (Input::Click { target, .. }
    | Input::Type { target, .. }
    | Input::Scroll { target, .. }
    | Input::Drag { from: target, .. }
    | Input::Select { target, .. }
    | Input::Slide { target, .. }
    | Input::Hover { target }) = input
    else {'''),
 ('''        Input::Menu { path, .. } => format!("Choose {}",''','''        Input::Drag { from, to, .. } => format!("Drag {} to {}", name(from), name(to)),
        Input::Select { target, text } if text.is_empty() => format!("Select {}", name(target)),
        Input::Select { target, text } => {
            format!("Select {} in {}", quote(text, 40), name(target))
        }
        Input::Slide { target, to } => format!("Set {} to {to}%", name(target)),
        Input::Hover { target } => format!("Point at {}", name(target)),
        Input::Menu { path, .. } => format!("Choose {}",''')])
new='''| VoiceEvent::NameWatch { .. }
                | VoiceEvent::Called
                | VoiceEvent::Language { .. }
                '''
edit('session/mod.rs',[('VoiceEvent::Mic { .. } | VoiceEvent::BargeIn | VoiceEvent::Talking','VoiceEvent::Mic { .. }\n                | VoiceEvent::BargeIn\n                '+new+'| VoiceEvent::Talking')])
edit('session/input.rs',[('''                | VoiceEvent::Resumed
                | VoiceEvent::Talking''','''                | VoiceEvent::Resumed
                '''+new+'| VoiceEvent::Talking')])
# The model is offered an operation from the day on which it works.
edit('grammar.rs',[('''/// Longer lists of references would slow''','''/// Known to the contract and not built yet. Whoever builds one takes it out.
const NOT_YET: [&str; 5] = ["drag", "select", "slide", "hover", "watch"];

/// Longer lists of references would slow'''),
 ('''    let steps = &mut schema["properties"]["steps"]["items"]["anyOf"];
    steps
        .as_array_mut()
        .into_iter()
        .flatten()
        .for_each(name_target);
''','''    let steps = &mut schema["properties"]["steps"]["items"]["anyOf"];
    if let Some(steps) = steps.as_array_mut() {
        steps.retain(|s| {
            let op = s["properties"]["op"]["const"].as_str().unwrap_or_default();
            !NOT_YET.contains(&op)
        });
        steps.iter_mut().for_each(name_target);
    }
''')])
s=open(R+'fastpath.rs').read()
i=s.index('/// Lower-case, without punctuation, accents on Latin letters'); j=s.index('/// "Stop", "wait" and "continue" on their own')
s=s[:i]+'''/// One lower-case letter as it is compared, without its accent. `None` for everything that is no letter or digit.
pub(crate) fn plain_char(c: char) -> Option<char> {
    let c = c.to_lowercase().next().unwrap_or(c);
    let c = match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' => 'a',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    };
    c.is_alphanumeric().then_some(c)
}

/// Lower-case, without punctuation, accents on Latin letters or doubled spaces.
pub(crate) fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if let Some(c) = plain_char(c) {
            out.push(c);
        } else if c != '\\'' && c != '’' && !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

'''+s[j:]
k=s.index('/// ',s.rindex('\n\n',0,s.index('pub fn workplace(')))
s=s[:k]+'''/// The same in the person's other languages, given as `he-IL`. English always works.
pub(crate) fn parse_in(
    words: &str,
    apps: &[AppInfo],
    search_url: &str,
    languages: &[String],
) -> Option<Match> {
    use crate::tongues::{Said, of};
    parse(words, apps, search_url).or_else(|| {
        let command = of(languages).find_map(|t| match t.read(words.trim(), plain_char)? {
            Said::Id(id) => whole(id.english(), apps, search_url),
            Said::Open(name) => find_app(&name, apps)
                .map(Command::Open)
                .or_else(|| spoken_url(&name).map(Command::Url)),
            Said::Quit(name) => find_app(&name, apps).map(|a| Command::Quit(Some(a))),
            Said::Write(text) => Some(Command::Type(text)),
            Said::Search(query) => Some(Command::Url(search_url.replace("{}", &encode(&query)))),
        })?;
        Some(Match {
            command,
            rest: None,
        })
    })
}

'''+s[k:]
open(R+'fastpath.rs','w').write(s)
def tests(f,subs):
    global R
    R='harness/tests/'; edit(f,subs); R='harness/src/'
tests('common/mod.rs',[('use harness::{Config, Handle, Pace, World, spawn};','use contract::{NoDraw, keep::Drawer};\nuse harness::{Config, Handle, Pace, World, spawn};'),
 ('        planner: model.clone(),\n    };','        planner: model.clone(),\n        draw: Arc::new(NoDraw),\n        shelf: Arc::<Drawer>::default(),\n    };'),
 ('            since_touch: Duration::from_secs(600),\n        };','            since_touch: Duration::from_secs(600),\n            ..Entry::default()\n        };')])
tests('session.rs',[('            since_touch: ms(60_000),\n','            since_touch: ms(60_000),\n            ..Entry::default()\n')])
