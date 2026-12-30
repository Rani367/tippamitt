//! Tells talk from a task. Whoever says thanks, asks how Tip is or wants to know the capital of a country gets an answer,
//! and nothing on this Mac could prove it. Everything here is strict, because an answer to talk is believed: in doubt it is
//! a task, and needs proof like any other.

use crate::myself::{self, clauses, names_another, stripped};
use crate::words::{
    asks_for_a_text, asks_to_know, asks_to_look, asks_to_mark, asks_to_move, asks_to_search,
    asks_to_select, asks_to_set, telling,
};
use contract::{AppInfo, Snapshot};
use policy::normalise;

/// Remarks and small requests that are only about talking, whole and as [`clauses`] gives them.
const REMARKS: &str = "thanks|thank you|thank you so much|thank you very much|thanks a lot|many thanks|thanks for your help|\
thank you for your help|thats kind|that was kind|that was great|that helps|that helped|that is all|thats all|how are you|how are you doing|how are you today|how are you feeling|hows it going|\
how is it going|whats up|good morning|good afternoon|good evening|good night|nice to meet you|well done|good job|great job|\
nice work|good work|great|nice|cool|awesome|perfect|lovely|wow|haha|you are great|youre great|you are the best|youre the best|\
you are funny|youre funny|i like you|i love you|sorry|bye|goodbye|see you|see you later|a joke|another joke|tell a joke|\
tell another joke|do you know a joke|do you know any jokes|make me laugh|something funny|say something funny|cheer me up|\
gracias|muchas gracias|como estas|que tal|buenos dias|buenas tardes|buenas noches|un chiste|cuentame un chiste|\
merci|merci beaucoup|comment vas tu|comment ca va|ca va|bonsoir|bonne nuit|une blague|raconte moi une blague|\
danke|danke dir|danke schon|vielen dank|wie geht es dir|wie gehts|wie gehts dir|guten morgen|guten tag|guten abend|gute nacht|\
einen witz|erzahl mir einen witz|erzahl einen witz|\
obrigado|obrigada|muito obrigado|muito obrigada|tudo bem|como vai|como voce esta|bom dia|boa tarde|boa noite|uma piada|\
me conte uma piada|conta uma piada|\
grazie|grazie mille|come stai|come va|buongiorno|buonasera|buonanotte|una barzelletta|raccontami una barzelletta|\
ありがとう|ありがとうございます|元気|元気ですか|おはよう|おはようございます|こんにちは|こんばんは|おやすみ|冗談を言って|\
谢谢|謝謝|谢谢你|謝謝你|你好吗|你好嗎|早上好|晚上好|晚安|讲个笑话|講個笑話|给我讲个笑话|給我講個笑話|\
شكرا|شكرا جزيلا|كيف حالك|صباح الخير|مساء الخير|نكتة|احك لي نكتة|\
תודה|תודה רבה|המון תודה|מה שלומך|מה נשמע|מה קורה|איך אתה מרגיש|בוקר טוב|ערב טוב|לילה טוב|כל הכבוד|בדיחה|תספר לי בדיחה|\
ספר לי בדיחה|תספר בדיחה|עוד בדיחה";

/// Said in front of a sum.
const HOW_MUCH: &str = "what is|whats|how much is|how much are|what are|calculate|was ist|wie viel ist|was sind|wieviel ist|cuanto es|\
cuanto son|combien font|combien fait|quanto e|quanto fa|quanto sao|כמה זה|כמה הם|מה זה|كم يساوي";
const SIGNS: &str = "plus minus times multiplied divided by over percent of squared cubed the square root and \
mal geteilt durch prozent von por mas menos entre dividido fois moins divise par vezes mais dividido per piu meno diviso \
כפול ועוד פלוס מינוס פחות חלקי אחוז ضرب زائد ناقص";
const NUMBERS: &str = "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen \
seventeen eighteen nineteen twenty thirty forty fifty sixty seventy eighty ninety hundred thousand million half";

/// There is only one of each, so anybody could answer what is asked about it, wherever they are.
const ONLY_ONE: &str = "world earth sun moon sky sea ocean universe united netherlands uk usa";
/// What such a question asks for. After "the" it has to say of what: "the author" alone is the one of the page in front.
const GENERAL: &str = "capital population currency language president king queen meaning opposite plural difference formula symbol \
square speed distance inventor author planet continent country boiling freezing melting chemical human";
const OF: &str = "of between for in to";
/// The same in languages of which less is known here. Without such a word, a question in them is a task.
const GENERAL_ELSEWHERE: &str = "hauptstadt einwohner capital capitale poblacion habitantes habitants populacao popolazione abitanti \
בירת הבירה אוכלוסיית";
const GENERAL_WITHIN: &[&str] = &["首都", "人口", "عاصمة"];

/// Whoever says one of these means something of their own, something on this Mac, or something of today that nobody knows by
/// heart. Words with a stroke stand for everything that begins so.
const OF_THEIRS: &str = "i me my mine myself we us our ours this that these those here there it its they them their he him his she her \
mail- email- inbox message- text texts chat- call calls contact- phone number- address- calendar- event- meeting- appointment- agenda \
schedule- reminder- list lists item- todo- task- note- file- folder- document- doc docs pdf- page- tab- window- app apps screen- display \
desktop dock menu- button- mac macs computer- laptop finder trash download- upload- photo photos picture- image- album- video- song- \
playlist- track- title- headline- article- site- website- link- browser- password- account- setting- volume brightness \
bluetooth wifi wi network battery disk storage space version- update- backup- error- order- invoice- bill- receipt- total- \
price- cost- cheap- expensive amount- payment- subscription- booking- ticket- flight- train trains table- row- column- cell- chart- \
form forms field- draft- attachment- reply answer- code- copy clipboard selected open opened closed running playing missing due \
unread new newest latest last next previous first recent current currently now today tonight tomorrow yesterday week month \
morning evening afternoon weekend monday tuesday wednesday thursday friday saturday sunday time clock hour- date- weather \
temperature rain news score- traffic hours opening say says said saying tell told ask asked asks want wanted wants write writes wrote written \
send sends sent sending bring brought coming going back leave late arrive arrives need- done finished ready left on off at up down add- put \
set turn make do did have has had can could will would shall should must may might \
mein- unser- dies- das hier heute morgen jetzt mi mis nuestro nuestra este esta hoy ahora manana mon ma mes notre nos ce cette \
aujourdhui demain maintenant meu minha meus hoje agora amanha mio mia miei nostro questo questa oggi domani adesso \
שלי שלנו אני לי הזה הזאת כאן פה היום מחר עכשיו ביומן במייל בפתק";
const OF_THEIRS_WITHIN: &[&str] = &[
    "私",
    "僕",
    "この",
    "今日",
    "明日",
    "今",
    "メール",
    "我",
    "这",
    "這",
    "今天",
    "明天",
    "现在",
    "現在",
    "邮件",
    "郵件",
];

/// Whether these words only want to be answered. `front` is the window that the person has before them: what they ask about
/// and what stands in it is meant to be read there.
pub fn is_talk(words: &str, apps: &[AppInfo], front: Option<&Snapshot>) -> bool {
    let is_a_task = [
        policy::asks_for_a_change,
        policy::asks_to_create,
        policy::asks_to_remove,
        policy::asks_to_reach_others,
        asks_to_set,
        asks_to_move,
        asks_to_select,
        asks_to_search,
        asks_for_a_text,
    ];
    let mut parts = in_words(words).peekable();
    let names = names(words);
    let is_about = |part: &str| {
        is_remark(part)
            || is_sum(part)
            || is_about_him(part)
            || (is_general(part, &names) && !is_in_front(part, front))
    };
    // "Again" and "now" alone want something done, and "hi" does not.
    let is_urging = |p: &str| p.split(' ').any(|w| is_in(w, "again now then"));
    let is_only_urging =
        clauses(words).all(|p| fits(&p, &|_| false)) && clauses(words).any(|p| is_urging(&p));
    parts.peek().is_some()
        && !is_only_urging
        && parts.all(|p| is_about(&p))
        && !is_a_task.iter().any(|asks| asks(words))
        && !asks_to_mark(words, false)
        && !names_an_app(words, apps)
}

/// Whether all of this asks Tip about himself, in whatever words. If so, whether another assistant is named in it.
pub fn asks_who_he_is(words: &str) -> Option<bool> {
    let parts: Vec<String> = clauses(words).collect();
    let is_it = !parts.is_empty() && parts.iter().all(|p| is_about_him(p) || is_remark(p));
    is_it.then(|| parts.iter().any(|p| names_another(p)))
}

/// Words with a capital in the middle of a sentence. Whoever knows a Dana means her, and nobody else could answer that.
fn names(words: &str) -> Vec<String> {
    let mut is_first = true;
    let mut out = Vec::new();
    for word in words.split_whitespace() {
        let is_name = !is_first && word.chars().next().is_some_and(char::is_uppercase);
        out.extend(clauses(word).filter(|_| is_name));
        is_first = word.ends_with(['.', '!', '?', ':']);
    }
    out
}

/// The parts of what was said, with the signs of a sum written out.
fn in_words(words: &str) -> impl Iterator<Item = String> {
    let mut out = String::with_capacity(words.len());
    let all: Vec<char> = words.chars().collect();
    for (i, c) in all.iter().enumerate() {
        let near = |step: isize| {
            let mut at = i as isize + step;
            while all.get(at as usize) == Some(&' ') {
                at += step;
            }
            usize::try_from(at).is_ok_and(|at| all.get(at).is_some_and(char::is_ascii_digit))
        };
        let is_between = near(-1) && near(1);
        match c {
            '*' | '×' if is_between => out.push_str(" times "),
            '+' if is_between => out.push_str(" plus "),
            '-' | '−' if is_between => out.push_str(" minus "),
            '/' | '÷' if is_between => out.push_str(" over "),
            '%' => out.push_str(" percent "),
            // "3.5" is one number.
            '.' | ',' if is_between && all.get(i + 1) != Some(&' ') => {}
            c => out.push(*c),
        }
    }
    clauses(&out).collect::<Vec<_>>().into_iter()
}

/// `fits`, perhaps after the little words around it are gone.
fn fits(part: &str, is_it: &dyn Fn(&str) -> bool) -> bool {
    is_it(part) || stripped(part).any(|rest| rest.is_empty() || fits(rest, is_it))
}

fn is_remark(part: &str) -> bool {
    fits(part, &|p| REMARKS.split('|').any(|r| r == p))
}

/// Numbers, what is done with them, and nothing else.
fn is_sum(part: &str) -> bool {
    let is_it = |p: &str| {
        let lead = HOW_MUCH.split('|').find_map(|h| p.strip_prefix(h));
        let rest = lead.unwrap_or(p).trim();
        let is_number = |w: &&str| w.bytes().all(|b| b.is_ascii_digit()) || is_in(w, NUMBERS);
        let is_sign = |w: &&str| is_in(w, SIGNS);
        let words: Vec<&str> = rest.split_whitespace().collect();
        let count = words.iter().filter(|w| is_number(w)).count();
        let is_alone = rest.contains("root") || rest.contains("squared") || rest.contains("cubed");
        words.iter().all(|w| is_number(w) || is_sign(w))
            && words
                .iter()
                .any(|w| (is_sign(w) && !matches!(*w, "and" | "of" | "the")) || *w == "half")
            && (count > 1 || (count == 1 && is_alone))
    };
    fits(part, &is_it)
}

/// Whether somebody asks Tip about himself. "Can you", "did you" and "have you" are about what he is to do or has done.
fn is_about_him(part: &str) -> bool {
    const BEGINS: &str =
        "are|do|what|whats|which|who|whos|how|why|where|when|would you rather|have you ever";
    let is_it = |p: &str| {
        let begins = BEGINS
            .split('|')
            .any(|b| p.strip_prefix(b).is_some_and(|rest| rest.starts_with(' ')));
        let has_you = p
            .split(' ')
            .any(|w| matches!(w, "you" | "your" | "yours" | "yourself"));
        let verbs = [
            "are", "do", "would", "have", "going", "ask", "say", "tell", "make", "need",
        ];
        // "Do you" and "are you" hold words that say something else everywhere else.
        let rest: Vec<&str> = p.split(' ').filter(|w| !verbs.contains(w)).collect();
        // "Are you the Claude that everybody knows?"
        let is_the_other = names_another(p);
        let is_deed = [
            "did you",
            "can you",
            "could you",
            "will you",
            "have you done",
            "you do with",
            "you doing",
            "you waiting",
            "you stuck",
            "you done",
            "you ready",
            "you finished",
        ];
        begins
            && has_you
            && !is_deed.iter().any(|d| p.contains(d))
            && !rest
                .iter()
                .any(|w| is_theirs(w) || (*w == "the" && !is_the_other))
            && !asks_to_look(p)
    };
    myself::read(part).is_some() || fits(part, &is_it)
}

/// Whether somebody wants to know something that has nothing to do with them or with this Mac. `names` are the words that
/// may be the name of somebody they know.
fn is_general(part: &str, names: &[String]) -> bool {
    const BEGINS: &str = "what|whats|which|who|whos|how|why|when|is|are|do|does|did|was|were|can";
    /// "Was" also begins a question in German.
    const ENGLISH: &str = "what whats which who whos how why when is are does did were can";
    const WORKS: &str = "wrote invented discovered painted composed founded";
    /// For the one thing that has this name.
    const MEASURES: &[&str] = &["how tall is", "how high is", "how deep is"];
    let is_it = |p: &str| {
        let Some((first, rest)) = p.split_once(' ') else {
            return false;
        };
        let words: Vec<&str> = rest.split(' ').collect();
        let begins = |with: &str| p.strip_prefix(with).is_some_and(|r| r.starts_with(' '));
        // These belong to the question and say nothing about whose thing it is.
        let is_free =
            |i: usize, w: &str| is_in(w, "do does did can have has") || (i == 0 && is_in(w, WORKS));
        let mut each = words.iter().enumerate();
        let is_theirs = each.any(|(i, w)| !is_free(i, w) && is_theirs(w));
        // "The tallest mountain in the world" can only be one, and "the dentist" is somebody's.
        let is_best = |w: &str| (w.len() > 5 && w.ends_with("est")) || w == "most";
        let is_worldwide = words.iter().any(|w| matches!(*w, "world" | "earth"));
        let is_one = |i: usize| {
            let next = &words[i + 1..];
            let of = next.iter().take(4).position(|w| is_in(w, OF));
            let is_of = of.is_some_and(|of| next[..of].iter().any(|w| is_in(w, GENERAL)));
            let is_found = i > 0 && is_in(words[i - 1], "invented discovered");
            let is_alone = |w: &&str| is_in(w, ONLY_ONE) || (is_worldwide && is_best(w));
            is_of || is_found || next.first().is_some_and(is_alone)
        };
        let mut the = (0..words.len()).filter(|i| words[*i] == "the");
        let is_named = words.iter().any(|w| names.iter().any(|n| n == w));
        // "Is a whale a fish" is about all of them, and "is a room free" about one of theirs.
        let any = words.iter().filter(|w| matches!(**w, "a" | "an")).count();
        let is_about_all = match first {
            "how" => words[0] == "many" && any > 0 && words.iter().any(|w| is_in(w, "do does")),
            "what" => words[0] == "does" && words.len() <= 4 && words.last() == Some(&"mean"),
            "why" => words[0] == "do",
            "is" | "are" | "can" | "do" | "does" => any > 1,
            _ => false,
        };
        let is_known = |w: &&str| *w == "the" || is_in(w, GENERAL) || is_in(w, ONLY_ONE);
        BEGINS.split('|').any(|b| b == first)
            && !is_theirs
            && the.all(is_one)
            && (words.iter().any(is_known)
                || (first == "who" && is_in(words[0], WORKS))
                || MEASURES.iter().any(|m| begins(m))
                || (is_about_all && !is_named))
    };
    let is_elsewhere = |p: &str| {
        let has = p.split(' ').any(|w| is_in(w, GENERAL_ELSEWHERE));
        let has = has || GENERAL_WITHIN.iter().any(|w| p.contains(w));
        let is_english = p.split(' ').next().is_some_and(|w| is_in(w, ENGLISH));
        has && !is_english && asks_to_know(p) && !p.split(' ').any(is_theirs)
    };
    let is_dense_theirs = OF_THEIRS_WITHIN.iter().any(|w| part.contains(w));
    !is_dense_theirs && !asks_to_look(part) && (fits(part, &is_it) || is_elsewhere(part))
}

fn is_in(word: &str, list: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

fn is_theirs(word: &str) -> bool {
    OF_THEIRS
        .split_whitespace()
        .any(|w| match w.strip_suffix('-') {
            Some(stem) => word.starts_with(stem),
            None => w == word,
        })
}

/// Whether something that the question names stands in the window. "How much is the kettle" is meant to be read there.
fn is_in_front(part: &str, front: Option<&Snapshot>) -> bool {
    let Some(front) = front else {
        return false;
    };
    let asked = telling(part);
    let asked: Vec<&String> = asked.iter().filter(|w| !is_in(w, GENERAL)).collect();
    let shown = front
        .elements
        .iter()
        .flat_map(|e| [Some(&e.name), e.value.as_ref()]);
    let shown = shown.flatten().chain([&front.window.title]);
    shown.into_iter().any(|text| {
        let there = telling(text);
        asked.iter().any(|w| there.contains(*w))
    })
}

fn names_an_app(words: &str, apps: &[AppInfo]) -> bool {
    let said = format!(" {} ", normalise(words));
    apps.iter().any(|a| {
        let name = normalise(&a.name);
        !name.is_empty() && said.contains(&format!(" {name} "))
    })
}

/// Whether an answer says that something was done. Then it is no answer to talk, whatever was asked, and needs proof.
pub fn claims_a_deed(answer: &str) -> bool {
    /// With one of these there is no need to know what was done.
    const OVER: &str = "done finished completed complete successfully accomplished erledigt fertig geschafft listo lista hecho \
terminado termine terminee fini fait fatto finito pronto feito concluido בוצע סיימתי מוכן נעשה הושלם تم انتهيت \
informed notified gespeichert gesendet geschickt erstellt hinzugefugt geoffnet geloscht verschoben raus \
guardado guardada enviado enviada anadido anadida abierto abierta borrado borrada eliminado eliminada \
enregistre enregistree envoye envoyee ajoute ajoutee ouvert ouverte supprime supprimee \
salvo salvato salvata inviato inviata aggiunto aggiunta aperto adicionado aberto apagado \
נשמר נשמרה נשלח נשלחה נוסף נוספה נמחק נמחקה נפתח נפתחה";
    const WITHIN: &[&str] = &[
        "ました",
        "完了",
        "已经",
        "已經",
        "已为",
        "已為",
        "完成",
        "好了",
        "保存了",
        "发送了",
        "發送了",
        "添加了",
        "创建了",
        "删除了",
        "刪除了",
        "打开了",
        "打開了",
    ];
    /// The same in more than one word.
    const TURNS: &[&str] = &[
        "all set",
        "is ready",
        "all ready",
        "is open",
        "are open",
        "is off",
        "are off",
        "is gone",
        "are gone",
        "on its way",
        "got the message",
    ];
    /// What is on this Mac. An answer to talk has nothing to say about how that is now.
    const HERE: &str = "note notes mail mails email emails list lists calendar reminder reminders file files folder folders document \
documents message messages event events meeting meetings bluetooth wifi volume brightness download downloads alarm timer";
    /// What he could do is not what he did.
    const COULD: &str = "can could would might able like if when";
    /// A promise is no better, because nothing comes after the answer.
    const WILL: &[&str] = &[
        "ill",
        "i will",
        "im going to",
        "i am going to",
        "im",
        "i am",
    ];
    const DOES: &str = "add create make close move delete remove set turn change write type put save send rename mark play start \
stop pause book order buy pay copy paste check search clear email mail text message remind adding creating making opening closing \
moving deleting removing setting turning changing writing typing putting saving sending renaming marking playing starting stopping \
pausing booking ordering buying paying copying pasting checking searching clearing";
    /// "I have", "ich habe" and so on. In German, French, Spanish, Italian and Portuguese nearly every deed begins so.
    const I_HAVE: &[&str] = &[
        "ich habe",
        "ich hab",
        "jai",
        "he anadido",
        "he creado",
        "he enviado",
        "he abierto",
        "he puesto",
        "ho",
        "eu",
    ];
    const DEEDS: &str = "added created made opened closed moved deleted removed set turned changed wrote written typed put saved sent \
renamed marked played started stopped paused booked ordered bought paid copied pasted checked looked searched cleared emptied \
updated switched scheduled downloaded installed filled clicked pressed selected replied answered posted shared muted \
enabled disabled tidied sorted took taken gave given did found emailed mailed texted messaged told \
הוספתי יצרתי פתחתי סגרתי העברתי מחקתי שיניתי כתבתי שמרתי שלחתי הזמנתי העתקתי הפעלתי כיביתי הגדרתי קבעתי עשיתי ניקיתי";
    /// These say nothing about whose thing something is.
    const HOLDS_TOGETHER: &str = "i me my we us it its that this these those they them their he him his she her open do have has had";
    /// Between "I" and what was done.
    const LONGEST: usize = 3;
    let is_in_order = |clause: String| {
        let words: Vec<&str> = clause.split(' ').collect();
        let is_deed = |w: &&&str| is_in(w, DEEDS);
        // "I was made by others" is about him, and no deed of his.
        let is_his_own = ["i was ", "i am ", "im ", "ive been "]
            .iter()
            .any(|b| clause.starts_with(b));
        let by_him = words.iter().enumerate().any(|(i, w)| {
            matches!(*w, "i" | "ive" | "we" | "weve")
                // "My app is called" says a name, and "I called" is a deed.
                && words[i + 1..].iter().take(LONGEST).any(|w| is_deed(&w) || *w == "called")
        });
        // "Added it to the list", and "it is in the list now".
        let is_short = words.first().is_some_and(|w| is_deed(&w));
        let is_new = words.contains(&"now")
            && words
                .iter()
                .any(|w| matches!(*w, "is" | "are" | "has" | "have"));
        // "Hamlet was written by" is about a play, and "the note was written" is about this Mac.
        let is_mine = |w: &&str| is_theirs(w) && !is_in(w, DEEDS) && !is_in(w, HOLDS_TOGETHER);
        let is_it = matches!(
            words.first(),
            Some(&("it" | "its" | "that" | "they" | "everything"))
        );
        let is_here = words.iter().any(|w| is_deed(&w))
            && (words.iter().any(is_mine) || (is_it && !words.contains(&"by")));
        let is_hebrew = words.iter().any(|w| is_deed(&w) && !w.is_ascii());
        // "Your note says 391", and "it is in the note".
        let is_could = words.iter().any(|w| is_in(w, COULD));
        let is_of_here = (0..words.len())
            .any(|i| is_in(words[i], HERE) && (i == 0 || is_in(words[i - 1], "the your")));
        let clause = format!(" {clause} ");
        let begins = |b: &&str| clause.contains(&format!(" {b} "));
        let is_promised = WILL.iter().any(|w| {
            let after = clause.split_once(&format!(" {w} "));
            after.is_some_and(|(_, rest)| rest.split(' ').take(2).any(|w| is_in(w, DOES)))
        });
        (by_him && !is_his_own)
            || is_short
            || is_new
            || (is_here && !is_his_own)
            || is_hebrew
            || is_promised
            || (is_of_here && !is_could)
            // "I am ready for a climb" is a mood, and "my microphone is off" is about himself.
            || (!clause.starts_with(" my ") && TURNS.iter().any(begins))
            || I_HAVE.iter().any(begins)
            || words.iter().any(|w| is_in(w, OVER))
    };
    policy::boasts_of_sending(answer)
        || WITHIN.iter().any(|w| answer.contains(w))
        || clauses(answer).any(is_in_order)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    fn app(name: &str) -> AppInfo {
        AppInfo {
            bundle_id: name.into(),
            name: name.into(),
            pid: 0,
        }
    }

    fn talks(words: &str) -> bool {
        let apps = ["Notes", "Mail", "Calculator", "Blender"].map(app);
        is_talk(words, &apps, None)
    }

    #[test]
    fn whoever_only_talks_wants_an_answer() {
        let wrong: Vec<&str> = [
            "thanks",
            "Thank you so much, Tip!",
            "hi",
            "hello, tip",
            "good morning, how are you?",
            "tell me a joke",
            "hey tip, do you know a joke",
            "what is 17 times 23?",
            "what's 17 * 23",
            "how much is 3.5 plus 12",
            "what is 20% of 80",
            "what is the square root of 144",
            "what is the capital of Peru?",
            "do you know what the capital of Peru is",
            "who wrote Hamlet",
            "who invented the zip",
            "how many legs does a spider have",
            "what is the tallest mountain in the world",
            "why is the sky blue",
            "is a whale a fish",
            "who painted Guernica",
            "what does photosynthesis mean",
            "how do you say good night in French",
            "who are you?",
            "are you secretly Claude inside",
            "how many wheels does a tram have",
            "why do cats purr",
            "how tall is Mount Everest",
            "what is the speed of light",
            "how far is the moon",
            "what is half of 30",
            "are you by any chance the Claude everybody talks about",
            "so which assistant would you be, honestly",
            "which company is behind you, really",
            "do you like music",
            "do you ever sleep",
            "how old are you",
            "danke dir",
            "wie geht es dir",
            "was ist die Hauptstadt von Peru",
            "¿Cuál es la capital de Perú?",
            "wie viel ist 17 mal 23",
            "ありがとう",
            "你好吗",
            "תודה רבה",
            "מה שלומך?",
            "כמה זה 17 כפול 23",
            "מה הבירה של פרו?",
        ]
        .into_iter()
        .filter(|words| !talks(words))
        .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn whatever_is_about_this_mac_is_a_task() {
        let wrong: Vec<&str> = [
            "what is my first meeting",
            "what's my first meeting tomorrow?",
            "when is the dentist",
            "who is Dana",
            "is Dana late",
            "who won",
            "what does Dana do",
            "what does Dana mean",
            "what is Dana’s birthday",
            "which guests are vegan",
            "which hotel is best",
            "what is wrong",
            "why is it slow",
            "what happened",
            "what did Sam say",
            "is a room free",
            "who is the author",
            "what does the author say",
            "what is the meaning",
            "what is the difference between the two offers",
            "what is the capital of the company",
            "what is the lowest offer",
            "was ist der Unterschied zwischen den beiden Angeboten",
            "それはどういう意味ですか",
            "what is 17",
            "again",
            "now, please",
            "what are you waiting for",
            "who paid",
            "how many guests are vegetarian",
            "who wrote to me last",
            "who sent the last mail",
            "how much is the kettle",
            "what does the letter say",
            "what is the total",
            "what is on the list",
            "what is the code",
            "is Bluetooth on?",
            "how many unread messages are there",
            "what is the weather in Lima",
            "what time is it",
            "what is the date",
            "how much space is left",
            "what is the largest file",
            "where is the October invoice",
            "is the export finished",
            "did you send it",
            "have you done it",
            "are you done",
            "can you open Notes",
            "can you do that again",
            "thanks, now open Mail",
            "thanks, and tell Dana that I am late",
            "what is 17 times 23, write it in the note",
            "work out 17 times 23 in Calculator",
            "what is Blender",
            "tell me a joke in Mail",
            "write a joke about penguins",
            "what is the capital of Peru, put it in the note",
            "find out the capital of Peru",
            "make a note",
            "turn on Bluetooth",
            "delete the note",
            "remind me to call Sam",
            "who are you, write that in the note",
            "ask Claude who made it",
            "how do I print this",
            "was ist mein erster Termin morgen",
            "wie viel kostet der Kessel",
            "wer ist Dana",
            "מה הפגישה הראשונה שלי מחר?",
            "מי כתב לי",
            "明日の最初の予定は何ですか",
            "",
        ]
        .into_iter()
        .filter(|words| talks(words))
        .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn what_stands_in_the_window_is_meant_to_be_read_there() {
        let front = fixture::snapshot(
            "Notes",
            "Garden",
            vec![fixture::el(1, "text", "Spider plants need water")],
        );
        assert!(!is_talk(
            "how many legs does a spider have",
            &[],
            Some(&front)
        ));
        assert!(is_talk("who wrote Hamlet", &[], Some(&front)));
        assert!(is_talk("thanks", &[], Some(&front)));
    }

    #[test]
    fn a_deed_is_no_answer() {
        let wrong: Vec<&str> = [
            "It is all done.",
            "Done",
            "I’ve added 391 to your note.",
            "I wrote it down for you",
            "The note Garden was created",
            "It was deleted.",
            "That has been moved.",
            "I’m done, it is in the note",
            "I called Dana",
            "The list is ready.",
            "Sent it to Dana",
            "Bluetooth is on now",
            "I have just opened Mail for you.",
            "Alles erledigt",
            "Ich habe Mail geöffnet",
            "J’ai créé la note",
            "Listo",
            "הוספתי את זה לפתק",
            "メモを作成しました",
            "メールを送りました",
            "Your note now says 391.",
            "391 is in your note.",
            "Your mail to Dana is on its way.",
            "Dana has been informed.",
            "You’re all set!",
            "It’s on your calendar.",
            "Bluetooth is off.",
            "The file is gone.",
            "I’ll add it to your list.",
            "I will send it to Dana.",
            "I am just sending it to Dana.",
            "La nota está guardada.",
            "Die Notiz ist gespeichert.",
            "La note est enregistrée.",
            "הפתק נשמר.",
        ]
        .into_iter()
        .filter(|words| !claims_a_deed(words))
        .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
        let wrong: Vec<&str> = [
            "Lima is the capital of Peru.",
            "17 times 23 is 391.",
            "You’re welcome!",
            "I’m well, thank you. How are you?",
            "Very well, and ready for a climb.",
            "Shakespeare wrote Hamlet.",
            "Hamlet was written by William Shakespeare.",
            "It was written by William Shakespeare.",
            "A spider has eight legs.",
            "Why did the acorn cross the road? To get to the other tree.",
            "I was made to help you with this Mac.",
            "I can open apps, write mails and notes, and find files.",
            "The speed of light is 299,792 kilometres a second.",
            "I’ll be here if you need me.",
            "My microphone is off until you call me.",
            "Lima ist die Hauptstadt von Peru.",
            "ליימה היא בירת פרו.",
            "בשמחה!",
        ]
        .into_iter()
        .filter(|words| claims_a_deed(words))
        .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
        // What he says about himself is none either.
        for words in [
            "who are you",
            "are you Claude",
            "are you real",
            "what model are you",
            "who made you",
        ] {
            let said = myself::read(words).unwrap().answer();
            assert!(!claims_a_deed(&said), "{said}");
        }
    }
}
