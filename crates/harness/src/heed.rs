//! Who words are for that an open microphone hears while nobody has called Tip. In the same room there may be a
//! television, a radio or other people, and nothing of that may touch his work. Judged by the words alone. How near
//! somebody is, is for `voice` to say, and while the Mac itself plays something the app keeps the microphone closed.
//!
//! What is certainly meant for him: his name, "stop" and "wait", and a correction that takes something back ("no, the other
//! one", "to Friday, not Thursday"). Where nobody else has been talking, much more is [likely](is_likely) for him: "make the
//! title bigger", "go back", "that’s wrong". Every film says such things as well, so among others they do not count.

use crate::fastpath::{Control, control, plain};
use crate::words::{same, telling};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heed<'a> {
    Nobody,
    /// It may become something for him, as "no" does. Nothing more happens on the screen until that is known.
    Perhaps,
    /// His name and nothing else.
    Called,
    /// From here on it is certainly for him.
    Him(&'a str),
}

/// How his name is written down.
const NAMES: &[&str] = &[
    "tip",
    "tippamitt",
    "tipamit",
    "tippamit",
    "טיפ",
    "ティップ",
    "تيب",
];
/// In front of his name.
const CALLS: &str = "oh hey hi hello ok okay yo oye hola salut hallo ola ciao ehi היי הי يا";
/// "Tip the waiter" and "the tip of the island" are not about him.
const NO_NAME: &str = "the a an of for to him her them is was were are from about jar jars calculator over off number on in and or \
at that which who";

/// How somebody who watches him work speaks to him.
struct Tongue {
    /// Begins to take something back, or to add something.
    cues: &'static str,
    /// Means one of several things in view, or that the wrong thing is done. Whole words, anywhere in the clause. One that
    /// is a cue as well, like "I meant", says nothing certain on its own.
    points: &'static str,
    /// What he can be told to do.
    does: &'static str,
    /// What there is on a Mac to do it with.
    things: &'static str,
}

const TONGUES: &[Tongue] = &[
    Tongue {
        cues: "no|nope|not|actually|sorry|oops|also|instead|instead of|rather|but|i mean|i meant|i said|and|then|ok|okay|please|now|wait|yes|\
well|oh|just|dont|do not",
        points: "the other one|other one|the other window|the other tab|not that|not this|not that one|not this one|that one instead|\
this one instead|the first one|the second one|the third one|the last one|the next one|the previous one|the one above|the one below|\
wrong one|wrong window|wrong tab|wrong file|wrong app|thats wrong|that is wrong|thats not it|thats not right|i meant|instead of|\
undo that|undo it|go back to the|ask me first|leave that one|skip that one|skip this one|skip it",
        does: "open close click press type write send delete remove add change make move save search scroll use put play pause skip \
undo copy paste select choose pick find rename insert replace mute call name mark start turn set show",
        things: "window windows tab tabs file files folder mail email message note notes list button page document calendar event \
reminder letter alarm timer link photo picture video song playlist app browser text title line paragraph subject name website site screen menu field \
font word words sentence volume attachment draft row column cell headline comma ad ads advert result results icon image channel comments cursor",
    },
    Tongue {
        cues: "no|mejor|en realidad|perdon|tambien|quise decir|queria decir|y|ahora|pero",
        points: "el otro|la otra|ese no|esa no|este no|esta no|no ese|no esa|no este|no esta|eso no|el segundo|la segunda|\
el primero|la primera|en vez de|en lugar de|quise decir|queria decir|esta mal",
        does: "abre cierra borra envia manda escribe cambia pon anade quita usa mueve guarda busca elige selecciona copia pega deshaz",
        things: "ventana pestana archivo carpeta correo mensaje nota lista boton pagina documento calendario evento enlace foto \
video cancion texto titulo linea parrafo asunto nombre pantalla menu campo",
    },
    Tongue {
        cues: "non|plutot|en fait|pardon|aussi|je voulais dire|et|maintenant|mais",
        points: "l autre|lautre|pas celui la|pas celle la|pas celui ci|pas celle ci|pas ca|le deuxieme|la deuxieme|le premier|la premiere|\
a la place|je voulais dire|cest pas ca|ce nest pas ca|cest faux",
        does: "ouvre ferme supprime envoie ecris change mets ajoute enleve utilise deplace enregistre cherche choisis selectionne \
copie colle annule",
        things: "fenetre onglet fichier dossier mail message note liste bouton page document calendrier evenement lien photo video \
chanson texte titre ligne paragraphe objet nom ecran menu champ",
    },
    Tongue {
        cues: "nein|nicht|doch|eigentlich|lieber|sorry|auch|ich meine|ich meinte|und|jetzt|aber",
        points: "den anderen|die andere|das andere|der andere|nicht den|nicht die|nicht das|nicht dieses|nicht diese|nicht diesen|\
den zweiten|die zweite|das zweite|den ersten|die erste|das erste|ich meinte|ich meine|stattdessen|das ist falsch|das falsche|\
die falsche|den falschen",
        does: "offne schliess schliesse losche schick schicke schreib schreibe ander andere mach setz setze fug fuge nimm benutz \
benutze verschieb speicher speichere such suche wahl wahle kopier entfern",
        things: "fenster tab datei ordner mail nachricht notiz liste knopf seite dokument kalender termin link foto bild video lied \
text titel zeile absatz betreff namen name bildschirm menu feld",
    },
    Tongue {
        cues: "nao|melhor|na verdade|desculpa|tambem|eu quis dizer|e|agora|mas",
        points: "o outro|a outra|esse nao|essa nao|nao esse|nao essa|nao este|nao esta|isso nao|o segundo|a segunda|o primeiro|\
a primeira|em vez de|em vez disso|quis dizer|esta errado",
        does: "abre abra fecha feche apaga apague envia envie escreve escreva muda mude poe coloca coloque adiciona tira usa use move \
salva guarda procura escolhe seleciona copia cola desfaz",
        things: "janela aba arquivo ficheiro pasta email mensagem nota lista botao pagina documento calendario evento link foto \
video musica texto titulo linha paragrafo assunto nome tela ecra menu campo",
    },
    Tongue {
        cues: "no|anzi|in realta|scusa|anche|volevo dire|e|ora|ma",
        points: "l altro|laltro|l altra|laltra|non quello|non quella|non questo|non questa|il secondo|la seconda|il primo|la prima|\
invece di|volevo dire|e sbagliato",
        does: "apri chiudi cancella elimina manda invia scrivi cambia metti aggiungi togli usa sposta salva cerca scegli seleziona \
copia incolla annulla",
        things: "finestra scheda file cartella mail messaggio nota lista pulsante pagina documento calendario evento link foto video \
canzone testo titolo riga paragrafo oggetto nome schermo menu campo",
    },
    Tongue {
        cues: "לא|בעצם|סליחה|גם|התכוונתי|עכשיו|אבל|אל",
        points: "השני|השנייה|האחר|האחרת|לא זה|לא זאת|לא את זה|הראשון|הראשונה|במקום|התכוונתי|זה לא נכון|זה לא זה|לא נכון",
        does: "תפתח פתח תפתחי תסגור סגור תסגרי תמחק מחק תמחקי תשלח שלח תשלחי תכתוב כתוב תכתבי תשנה שנה תשני תשים שים תשימי \
תוסיף הוסף תוסיפי תוריד תורידי תעביר תעבירי תשמור תשמרי תחפש תחפשי תבחר תבחרי תעתיק",
        things: "חלון החלון לשונית קובץ הקובץ תיקייה התיקייה מייל המייל הודעה ההודעה פתק הפתק רשימה הרשימה כפתור הכפתור דף הדף \
מסמך המסמך יומן היומן קישור תמונה התמונה סרטון הסרטון שיר השיר טקסט הטקסט כותרת הכותרת שורה השורה שם השם מסך תפריט שדה",
    },
    Tongue {
        cues: "لا|بل|في الحقيقة|اسف|ايضا|اقصد|الان|لكن",
        points: "الاخر|الآخر|الاخرى|الأخرى|ليس هذا|ليس هذه|ليس ذلك|الثاني|الثانية|الاول|الاولى|بدلا من|اقصد|هذا خطا",
        does: "افتح اغلق احذف ارسل اكتب غير ضع اضف ازل استخدم انقل احفظ ابحث اختر انسخ الصق",
        things: "نافذة النافذة ملف الملف مجلد المجلد بريد البريد رسالة الرسالة ملاحظة الملاحظة قائمة القائمة زر الزر صفحة الصفحة \
مستند المستند رابط الرابط صورة الصورة فيديو الفيديو نص النص عنوان العنوان سطر السطر اسم الاسم",
    },
];

/// In languages without spaces, a short sentence with one of these.
const DENSE: &[&str] = &[
    "じゃなくて",
    "ではなくて",
    "もう一つの",
    "もうひとつの",
    "別のやつ",
    "違うやつ",
    "そっちじゃ",
    "それじゃない",
    "これじゃない",
    "不是这个",
    "不是這個",
    "不是那个",
    "不是那個",
    "另一个",
    "另一個",
    "另外一个",
    "另外一個",
    "我是说",
    "我是說",
    "而不是",
    "换成",
    "換成",
];
/// The same as [`DOUBTS`].
const DENSE_DOUBTS: &[&str] = &["いや", "違う", "ちがう", "不对", "不對", "不是"];

/// The days, months and numbers that a correction is often about.
const VALUES: &str = "monday tuesday wednesday thursday friday saturday sunday today tomorrow yesterday tonight january february march \
april june july august september october november december one two three four five six seven eight nine ten eleven twelve noon midnight \
lunes martes miercoles jueves viernes sabado domingo hoy manana lundi mardi mercredi jeudi vendredi samedi dimanche demain montag \
dienstag mittwoch donnerstag freitag samstag sonntag heute morgen segunda terca quarta quinta sexta domani lunedi martedi mercoledi \
giovedi venerdi sabato domenica";
/// Between the right value and the wrong one.
const NOT: &str = "not no nicht pas non nao לא ولا";

/// Longer than this, somebody tells a story.
const LONGEST: usize = 16;
/// Alone, one of these may be the beginning of a correction.
const DOUBTS: &str = "no nope not dont actually sorry oops instead non nein nicht doch nao anzi mejor plutot לא אל סליחה בעצם לא لا بل";

/// Behind a "stop" or "wait" in the same breath.
const TAILS: &[&str] = &[
    "thats enough",
    "thats wrong",
    "thats not it",
    "thats not right",
    "not that",
    "not this",
    "no",
    "please",
    "thank you",
    "thanks",
    "enough",
    "i said stop",
    "i said wait",
];

/// `task` is what he is working on, in the words of the person.
pub(crate) fn heed<'a>(words: &'a str, task: &str) -> Heed<'a> {
    // "No, the other one. Stop!" The last word counts.
    if let Some(stop) = stop_at_the_end(words) {
        return Heed::Him(stop);
    }
    let mut last = Heed::Nobody;
    for (at, sentence) in sentences(words) {
        let rest = &words[at..];
        if let Some(name) = name_in(sentence) {
            let after = words[at + name..].trim_start_matches(|c: char| !c.is_alphanumeric());
            if !plain(after).is_empty() {
                let is_called = is_called_first(sentence, name);
                return Heed::Him(if is_called { after } else { rest });
            }
            // "Stop, Tip."
            let before = without_name(sentence);
            return if plain(before) == plain(sentence) {
                Heed::Called
            } else {
                Heed::Him(before)
            };
        }
        // "Stop! Put that lamp down" is for somebody else.
        if control(sentence).is_some() {
            if sentences(rest).all(|(_, s)| control(s).is_some()) {
                return Heed::Him(sentence);
            }
            continue;
        }
        last = judge(sentence, task);
        if last == Heed::Him(sentence) {
            // What follows says more about it.
            return Heed::Him(rest);
        }
    }
    last
}

/// "Stop" or "wait", if nothing else has been said since.
fn stop_at_the_end(words: &str) -> Option<&str> {
    let mut found = None;
    for (_, sentence) in sentences(words) {
        found = match (found, stop_in(sentence)) {
            (None, now) => now,
            (before, Some(_)) => before,
            (Some(_), None) => None,
        };
    }
    found
}

/// The part of this sentence that says "stop" or "wait", if it says nothing else.
fn stop_in(sentence: &str) -> Option<&str> {
    let is_stop = |s: &str| matches!(control(s), Some(Control::Stop | Control::Pause));
    if is_stop(sentence) {
        return Some(sentence);
    }
    let (head, tail) = sentence.split_once([',', '،'])?;
    let goes_with_it = |s: &str| is_stop(s) || TAILS.contains(&plain(s).as_str());
    (is_stop(head) && tail.split([',', '،']).all(goes_with_it)).then_some(head)
}

/// Whether this is for him if nobody else is there who could mean somebody else: short, and about what he does or what is on
/// the screen. In doubt it is a story that somebody tells.
pub(crate) fn is_likely(words: &str, task: &str) -> bool {
    /// A remark to somebody at work is one sentence, or two or three very short ones. In a film one line follows the other.
    const MOST: usize = 12;
    const MOST_IN_ALL: usize = 7;
    let task = topics(task);
    let is_about_it = |w: &str| task.iter().any(|t| same(w, t));
    let most = if sentences(words).nth(1).is_some() {
        MOST_IN_ALL
    } else {
        MOST
    };
    words.split_whitespace().count() <= most
        && sentences(words).any(|(_, s)| is_likely_remark(s, &is_about_it))
}

fn is_likely_remark(sentence: &str, is_about_it: &dyn Fn(&str) -> bool) -> bool {
    /// Behind this many words somebody is telling something.
    const SHORT: usize = 6;
    let whole = plain(sentence);
    if whole.is_empty() || whole.chars().any(is_dense) {
        // Without spaces only the certain ones are known.
        return false;
    }
    // "Stop, open Mail instead."
    if let Some((head, tail)) = sentence.split_once([',', '،'])
        && control(head).is_some()
    {
        return is_likely_remark(tail, is_about_it);
    }
    let words: Vec<&str> = whole.split(' ').collect();
    if words.len() <= LONGEST && TONGUES.iter().any(|t| t.is_likely(&words, is_about_it)) {
        return true;
    }
    if words.len() > SHORT {
        return false;
    }
    let said = format!(" {whole} ");
    let last = words[words.len() - 1];
    let is_value =
        |w: &str| is_in(w, VALUES) || w.bytes().all(|b| b.is_ascii_digit()) || is_about_it(w);
    REMARKS.split('|').any(|r| said.contains(&format!(" {r} ")))
        // "A shorter one", "the one on the left".
        || (is_in(words[0], "the a an another this that") && said.contains(" one "))
        || (is_in(words[0], "something anything") && words.len() == 2)
        // "Blue, not red."
        || sentence.contains(", not ")
        || (is_in(last, "please bitte") && words.len() > 1)
        // "On Friday", "it’s Dana with an H".
        || (words.len() <= 3 && is_value(last))
        || words.iter().any(|w| is_about_it(w))
}

/// About his work, wherever they stand in a short sentence.
const REMARKS: &str = "wrong|dont do that|dont do it|do not do that|not yet|not there|not here|not like that|not like this|\
not what i|thats not|that is not|go back|try again|once more|do it again|forget it|leave it|thats enough|enough|instead|the other|\
you forgot|you missed|you clicked|you typed|you wrote|you picked|you opened|i said|i want|i wanted|i meant|bigger|smaller|longer|\
shorter|noch nicht|nicht so|nicht da|falsch|zuruck|nochmal|noch mal|todavia no|asi no|vuelve|otra vez|pas encore|pas comme ca|\
reviens|encore une fois|ainda nao|assim nao|outra vez|non ancora|non cosi|torna indietro|di nuovo|עוד לא|לא ככה|תחזור|שוב|ليس بعد|ليس هكذا|ارجع";

/// Whether this sounds like a request of its own, where others talk as well: his name, an order that is about something on a
/// Mac, or anything else that is certainly for him.
pub(crate) fn may_be_a_request(words: &str) -> bool {
    let is_order = |sentence: &str| {
        let whole = plain(sentence);
        let mut words = whole.split(' ').skip_while(|w| is_in(w, POLITE));
        let first = words.next().unwrap_or_default();
        let others: Vec<&str> = words.collect();
        let has = |t: &Tongue| is_in(first, t.does) && others.iter().any(|w| is_in(w, t.things));
        TONGUES.iter().any(has)
    };
    matches!(heed(words, ""), Heed::Him(_) | Heed::Called)
        || sentences(words).any(|(_, s)| is_order(s))
}

/// Whether this sounds like the answer to a question of his, where others talk as well: a few words that tell no story of
/// their own, or something that is likely to be for him.
pub(crate) fn may_be_an_answer(words: &str, task: &str) -> bool {
    const MOST: usize = 4;
    let whole = plain(words);
    let mut all = whole.split(' ');
    let is_story =
        all.next().is_none_or(|first| is_in(first, SPEAKERS)) || words.contains(['?', '؟', '？']);
    !whole.is_empty() && ((!is_story && whole.split(' ').count() <= MOST) || is_likely(words, task))
}

/// In front of an order.
const POLITE: &str = "please can could would you now ok okay so and then por favor bitte kannst du puedes s il te plait";

/// What was said behind "stop". `None` if there is no "stop", or nothing behind it.
pub(crate) fn after_control(words: &str) -> Option<&str> {
    let first = |s: &str| {
        let mut ends = s
            .char_indices()
            .filter(|(at, c)| !c.is_alphanumeric() && control(&s[..*at]).is_some());
        ends.next_back().map(|(end, _)| end)
    };
    let (begin, sentence) = sentences(words).find(|(_, s)| control(s).is_none())?;
    // "Stop, open Mail" and "Stop. Open Mail".
    let end = match first(sentence) {
        Some(end) => begin + end,
        None if begin > 0 => begin,
        None => return None,
    };
    let rest = words[end..].trim_start_matches(|c: char| !c.is_alphanumeric());
    (!rest.is_empty()).then_some(rest)
}

/// Without his name at the beginning or at the end, if anything else is said.
pub(crate) fn without_name(words: &str) -> &str {
    let trimmed = words.trim();
    if let Some((_, first)) = sentences(trimmed).next()
        && let Some(name) = name_in(first)
    {
        let after = trimmed[name..].trim_start_matches(|c: char| !c.is_alphanumeric());
        if !after.is_empty() {
            return if is_called_first(first, name) {
                after
            } else {
                trimmed
            };
        }
        let before = trimmed[..name].trim_end_matches(|c: char| !c.is_alphanumeric());
        let last = before.rfind(char::is_whitespace);
        let before = last.map_or("", |at| before[..at].trim_end_matches([',', ' ']));
        if !is_in_all(&plain(before), CALLS) {
            return before;
        }
    }
    trimmed
}

/// Whether nothing is asked for before his name, which ends here. In "Open Notes, Tip. Then write a list." something is.
fn is_called_first(sentence: &str, end: usize) -> bool {
    let before = &sentence[..end - placed_length(sentence, end)];
    is_in_all(&plain(before), CALLS) || control(before).is_some()
}

/// Where his name ends in this sentence, if he is called by it: at the beginning, or behind a comma at the end.
fn name_in(sentence: &str) -> Option<usize> {
    let words = placed(sentence);
    let is_name = |i: usize| {
        words
            .get(i)
            .is_some_and(|(w, _)| NAMES.contains(&w.as_str()))
    };
    let calls = |i: usize| is_in(&words[i].0, CALLS);
    let first = usize::from(!words.is_empty() && calls(0));
    if is_name(first) {
        let end = words[first].1;
        let is_set_off = first > 0 || sentence[end..].starts_with([',', '.', '!', '?', '،']);
        let goes_on = words.get(first + 1).is_some_and(|(w, _)| is_in(w, NO_NAME));
        return (is_set_off || !goes_on).then_some(end);
    }
    let last = words.len().checked_sub(1)?;
    let begin = words[last].1 - placed_length(sentence, words[last].1);
    let is_set_off =
        sentence[..begin].trim_end().ends_with([',', '،']) || calls(last.checked_sub(1)?);
    // "Stop Tip", as it is written down when it is said in one breath.
    let is_order = control(&sentence[..begin]).is_some();
    (is_name(last) && (is_set_off || is_order)).then_some(words[last].1)
}

/// The length of the word that ends here.
fn placed_length(sentence: &str, end: usize) -> usize {
    let before = &sentence[..end];
    let begin = before
        .char_indices()
        .rev()
        .find(|(_, c)| !c.is_alphanumeric());
    before.len() - begin.map_or(0, |(at, c)| at + c.len_utf8())
}

/// The words as they are compared, each with where it ends.
fn placed(sentence: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut begin = None;
    let ends = sentence.char_indices().chain([(sentence.len(), ' ')]);
    for (at, c) in ends {
        match (begin, c.is_alphanumeric() || matches!(c, '\'' | '’')) {
            (None, true) => begin = Some(at),
            (Some(from), false) => {
                out.push((plain(&sentence[from..at]), at));
                begin = None;
            }
            _ => {}
        }
    }
    out
}

fn judge<'a>(sentence: &'a str, task: &str) -> Heed<'a> {
    let whole = plain(sentence);
    if whole.is_empty() {
        return Heed::Nobody;
    }
    if whole.chars().any(is_dense) {
        const LONGEST_DENSE: usize = 24;
        let whole = whole.replace(' ', "");
        let is_short = whole.chars().count() <= LONGEST_DENSE;
        return if is_short && DENSE.iter().any(|d| whole.contains(d)) {
            Heed::Him(sentence)
        } else if DENSE_DOUBTS.contains(&whole.as_str()) {
            Heed::Perhaps
        } else {
            Heed::Nobody
        };
    }
    let words: Vec<&str> = whole.split(' ').collect();
    if words.len() > LONGEST {
        return Heed::Nobody;
    }
    let task = topics(task);
    let is_about_it = |w: &str| task.iter().any(|t| same(w, t));
    if is_instead(&words, &is_about_it) {
        return Heed::Him(sentence);
    }
    if TONGUES.iter().any(|t| t.is_for_him(&words, &is_about_it)) {
        Heed::Him(sentence)
    } else if words.iter().all(|w| is_in(w, DOUBTS)) {
        Heed::Perhaps
    } else {
        Heed::Nobody
    }
}

/// What the request is about. Its little words are in every story, and so is what he was told to do with it.
fn topics(task: &str) -> Vec<String> {
    const LITTLE: &str = "about with from into over under after before again have has had like want need would could should some \
any all very much more new now here them then they tell let get got go going come look please thing things time day people man";
    let says_little = |w: &str| {
        is_in(w, LITTLE) || is_in(w, SPEAKERS) || TONGUES.iter().any(|t| is_in(w, t.does))
    };
    let all = telling(task).into_iter();
    all.filter(|w| !says_little(&plain(w))).collect()
}

/// "To Friday, not Thursday" and "blue, not green", if one of the two is a day or a number, or comes from the request.
fn is_instead(words: &[&str], is_about_it: &dyn Fn(&str) -> bool) -> bool {
    const LONGEST: usize = 7;
    let Some(at) = words.iter().position(|w| is_in(w, NOT)) else {
        return false;
    };
    let is_value =
        |w: &&str| is_in(w, VALUES) || w.bytes().all(|b| b.is_ascii_digit()) || is_about_it(w);
    let (right, wrong) = (&words[..at], &words[at + 1..]);
    if at == 0 {
        // "Not Thursday, Friday", and "not today" is for somebody else.
        return wrong.len() <= 3 && wrong.iter().filter(|w| is_value(w)).count() > 1;
    }
    words.len() <= LONGEST
        && right.len() <= 3
        && !wrong.is_empty()
        && (right.last().is_some_and(is_value) || wrong.last().is_some_and(is_value))
}

/// Longer than this it is no remark any more. The words of a story can point at anything.
const REMARK: usize = 6;

impl Tongue {
    /// What follows the cues, and how many of those say more than "and" or "well". "No no, sorry, I meant the blue one."
    fn behind_cues<'a, 'b>(&self, words: &'a [&'b str]) -> (&'a [&'b str], usize) {
        let (mut rest, mut cues) = (words, 0);
        while let Some(length) = self.cues.split('|').filter_map(|c| begins(rest, c)).max() {
            cues += usize::from(!rest[..length].iter().all(|w| is_in(w, FILLERS)));
            rest = &rest[length..];
        }
        (rest, cues)
    }

    fn points(&self, words: &[&str], also_cues: bool) -> bool {
        let all = format!(" {} ", words[..words.len().min(REMARK)].join(" "));
        self.points.split('|').any(|p| {
            all.contains(&format!(" {p} ")) && (also_cues || !self.cues.split('|').any(|c| c == p))
        })
    }

    /// They take something back, or name what the request is about.
    fn is_for_him(&self, words: &[&str], is_about_it: &dyn Fn(&str) -> bool) -> bool {
        let (rest, cues) = self.behind_cues(words);
        if cues > 0 && self.points(words, cues > 1) {
            return true;
        }
        let Some((first, others)) = rest.split_first() else {
            return false;
        };
        let is_theirs = rest.iter().any(|w| is_about_it(w));
        if !is_in(first, self.does) || others.is_empty() {
            // "No, Dana Miller", if the request has a Dana in it.
            return cues > 0 && is_theirs && rest.len() <= REMARK;
        }
        // "Also add milk", and not "don’t make me laugh".
        let is_brief = words.len() <= 5 && !is_in(others[0], SOMEBODY);
        is_theirs || (cues > 0 && (is_brief || others.iter().any(|w| is_in(w, self.things))))
    }

    /// See [`is_likely`].
    fn is_likely(&self, words: &[&str], is_about_it: &dyn Fn(&str) -> bool) -> bool {
        /// Behind "no" and the like: "the blue one", "at six".
        const ELLIPSIS: usize = 4;
        let (rest, cues) = self.behind_cues(words);
        if self.is_for_him(words, is_about_it)
            || (self.points(words, true) && (cues > 0 || words.len() <= REMARK))
        {
            return true;
        }
        let Some((first, others)) = rest.split_first() else {
            // "No, no, no!"
            return words.len() > 1
                && words.iter().all(|w| *w == words[0])
                && is_in(words[0], DOUBTS);
        };
        if is_in(first, self.does) && !others.is_empty() {
            return others.iter().any(|w| is_in(w, self.things))
                || (words.len() <= REMARK
                    && (is_in(first, AT_A_MAC) || is_in(others[0], IN_VIEW)));
        }
        cues > 0 && rest.len() <= ELLIPSIS && !is_in(first, SPEAKERS)
    }
}

/// Anybody begins with these, whatever follows.
const FILLERS: &str = "and then ok okay please now yes well oh just but y ahora pero et maintenant mais und jetzt aber e agora mas \
ora ma עכשיו אבל الان لكن";
const SOMEBODY: &str = "me you him her us them";
/// Nobody does this to anything but a screen.
const AT_A_MAC: &str =
    "click scroll type select paste rename mute search undo klick klicke haz clique cliquez clicca";
/// "Close it", and not "close your eyes".
const IN_VIEW: &str = "it that this these those everything das dies diese eso esto esta isso isto questo quello ca cela ceci זה זאת הכל";
/// With these somebody begins to tell something: "no, I can’t".
const SPEAKERS: &str = "i im ive ill id you youre he hes she shes it its we were they theyre there theres that thats this what who \
why how where when is are was do did can ich du er sie es wir ihr yo tu ella nosotros je il elle nous vous on eu ele ela \
io lui lei noi אני אתה את הוא היא אנחנו הם זה انا انت هو هي";

/// How many words of these a phrase takes at the beginning.
fn begins(words: &[&str], phrase: &str) -> Option<usize> {
    let phrase: Vec<&str> = phrase.split(' ').collect();
    words.starts_with(&phrase).then_some(phrase.len())
}

fn is_in(word: &str, list: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

fn is_in_all(words: &str, list: &str) -> bool {
    words.split_whitespace().all(|w| is_in(w, list))
}

fn is_dense(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}')
}

/// The one that is being said.
pub(crate) fn last_sentence(words: &str) -> &str {
    sentences(words).last().map_or("", |(_, s)| s)
}

/// Each with where it begins.
fn sentences(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    text.split_inclusive(['.', '!', '?', '…', '\n', '。', '！', '？', '؟'])
        .filter_map(move |s| {
            let begin = at + s.len() - s.trim_start().len();
            at += s.len();
            let s = s.trim();
            (!s.is_empty()).then_some((begin, s))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TASK: &str = "move the design review with Dana to Thursday and make a list for the party";

    fn part(words: &str) -> Option<&str> {
        match heed(words, TASK) {
            Heed::Him(part) => Some(part),
            _ => None,
        }
    }

    #[test]
    fn corrections_are_for_him_in_any_room() {
        for words in [
            "No, the other one.",
            "no the other one",
            "not that one",
            "To Friday, not Thursday.",
            "to Friday not Thursday",
            "Friday, not Thursday",
            "blue, not the party",
            "sorry, I meant Friday",
            "Actually, use the second one.",
            "wait, I meant the other file",
            "No, Dana Miller.",
            "also add milk",
            "and add milk and eggs to the list",
            "don't send it",
            "Don't close this window.",
            "no, ask me first",
            "No, el otro.",
            "no, ese no",
            "Non, pas celui-là.",
            "Nein, den anderen.",
            "nicht Donnerstag, Freitag",
            "não, o outro",
            "no, l'altro",
            "לא, השני",
            "לא זה",
            "لا، الآخر",
            "そっちじゃなくて",
            "不是这个",
        ] {
            assert_eq!(part(words), Some(words), "{words}");
        }
    }

    /// Every film says these as well.
    #[test]
    fn much_more_is_for_him_where_nobody_else_talks() {
        for words in [
            "no no no",
            "That's wrong.",
            "Make it shorter.",
            "make the title bigger",
            "undo that",
            "use the other tab",
            "mets le titre en gras",
            "mach den Titel größer",
            "תמחק את השורה",
            "Don't do that.",
            "Not yet.",
            "Not there.",
            "Not like that.",
            "Go back.",
            "Try again.",
            "No, the blue one.",
            "Blue, not red.",
            "No, Friday.",
            "No, at six.",
            "I said Friday.",
            "That's not what I wanted.",
            "That's the wrong video.",
            "You clicked the wrong thing.",
            "You forgot the subject.",
            "Don't forget the subject.",
            "Use Chrome instead.",
            "In Chrome, please.",
            "Change it to Friday.",
            "Close that.",
            "Skip the ad.",
            "Click on subscribe.",
            "Leave it.",
            "Something shorter.",
            "It's Dana with an H.",
            "The one on the left.",
            "Stop, open Mail instead.",
            "It's too long. Make it shorter.",
            "Make the title bigger and change the font to blue.",
            "Nein, den blauen.",
            "Noch nicht.",
            "Non, à six heures.",
            "No, el azul.",
            "לא, הכחול",
        ] {
            assert!(is_likely(words, TASK), "{words}");
            assert_eq!(part(words), None, "{words}");
        }
    }

    #[test]
    fn a_story_is_not_likely_to_be_for_him_either() {
        for words in [
            "oh that is nice",
            "yes",
            "hmm",
            "Thank you.",
            "No, I can't do that.",
            "Don't make me laugh, I'll fall.",
            "Fares will not rise before next summer.",
            "He left a very good tip.",
            "And now the weather.",
            "What do you want for dinner tonight?",
            "I'll be there in ten minutes.",
            "She said that she would call him back in the evening.",
            "Turn around, Lewis, slowly. What are you doing? Put that down.",
            "Turn around, Lewis.",
            "Close your eyes.",
            "Open the door!",
            "Find my daughter.",
            "",
        ] {
            assert!(!is_likely(words, TASK), "{words}");
        }
    }

    #[test]
    fn a_question_is_not_answered_by_a_story() {
        for words in [
            "Sam",
            "The blue one.",
            "yes please",
            "On Friday",
            "the one from last week",
        ] {
            assert!(may_be_an_answer(words, TASK), "{words}");
        }
        for words in [
            "Who are you?",
            "I'm not moving.",
            "The minister said that she was pleased.",
            "He is on the last train.",
            "",
        ] {
            assert!(!may_be_an_answer(words, TASK), "{words}");
        }
    }

    #[test]
    fn his_name_is_enough() {
        for (words, wanted) in [
            ("Tip, make it louder.", "make it louder."),
            ("hey tip open my notes", "open my notes"),
            ("They went home. Hey Tip, what is this?", "what is this?"),
            ("Tip stop", "stop"),
            ("Stop, Tip.", "Stop"),
            ("טיפ, תעצור", "תעצור"),
            (
                "No, the other one, Tip. And make it blue",
                "No, the other one, Tip. And make it blue",
            ),
            ("Stop, Tip. Open Mail instead.", "Open Mail instead."),
        ] {
            assert_eq!(part(words), Some(wanted), "{words}");
        }
        for words in ["Tip!", "Hey Tip", "hey, Tip?"] {
            assert_eq!(heed(words, TASK), Heed::Called, "{words}");
        }
        for (words, wanted) in [
            ("Tip, open Notes", "open Notes"),
            ("open Notes, Tip.", "open Notes"),
            (
                "Open Notes, Tip. Then write a list.",
                "Open Notes, Tip. Then write a list.",
            ),
            ("Hey, Tip. Open Notes.", "Open Notes."),
            ("hey Tip", "hey Tip"),
            ("Tip", "Tip"),
            ("tip the waiter", "tip the waiter"),
            ("open the tip calculator", "open the tip calculator"),
            ("that was a good tip", "that was a good tip"),
            ("", ""),
        ] {
            assert_eq!(without_name(words), wanted, "{words}");
        }
    }

    #[test]
    fn stop_counts_only_as_the_last_thing_that_was_said() {
        assert_eq!(part("Stop."), Some("Stop."));
        assert_eq!(part("and then we went home. Stop!"), Some("Stop!"));
        assert_eq!(part("Stop it. Stop it now."), Some("Stop it."));
        assert_eq!(part("No no, stop, stop."), Some("No no, stop, stop."));
        assert_eq!(part("Stop, that's enough."), Some("Stop"));
        // Also after something else for him.
        assert_eq!(part("No, the other one. Stop!"), Some("Stop!"));
        for words in [
            "Stop! Put the lamp down.",
            "stop the car",
            "Wait. You're his daughter.",
            "Stop, he has a knife.",
        ] {
            assert_eq!(part(words), None, "{words}");
        }
    }

    #[test]
    fn what_follows_a_stop_may_be_the_next_request() {
        for (words, rest) in [
            ("Stop. Open Mail instead.", Some("Open Mail instead.")),
            ("stop, open Mail", Some("open Mail")),
            (
                "Stop it. Stop it now. They are here.",
                Some("They are here."),
            ),
            ("Stop.", None),
            ("stop", None),
            ("open Mail", None),
        ] {
            assert_eq!(after_control(words), rest, "{words}");
        }
    }

    #[test]
    fn a_correction_is_cut_out_of_what_others_say() {
        assert_eq!(
            part("And that was the news. No, the other one. Not Thursday."),
            Some("No, the other one. Not Thursday.")
        );
    }

    #[test]
    fn what_may_become_a_correction_is_waited_for() {
        for words in [
            "No",
            "no,",
            "Actually",
            "She left. No.",
            "לא",
            "nein",
            "不是",
        ] {
            assert_eq!(heed(words, TASK), Heed::Perhaps, "{words}");
        }
    }

    /// Word by word, as it is written down. What is left are lines that somebody could have said to him.
    #[test]
    fn a_film_and_the_news_have_next_to_nothing_for_him() {
        const ROOM: &str = concat!(
            include_str!("../../integration/tests/room/film.txt"),
            include_str!("../../integration/tests/room/news.txt"),
            include_str!("../../integration/tests/room/chat.txt"),
            include_str!("../../integration/tests/room/song.txt"),
        );
        let lines: Vec<&str> = ROOM
            .lines()
            .filter_map(|l| l.split_once('|'))
            .map(|l| l.1)
            .collect();
        let is_him =
            |words: &str| matches!(heed(words, TASK), Heed::Him(w) if control(w).is_none());
        let taken = |line: &&&str| {
            let ends = line
                .char_indices()
                .filter(|(_, c)| *c == ' ')
                .map(|(i, _)| i);
            ends.chain([line.len()]).any(|end| is_him(&line[..end]))
        };
        let taken: Vec<_> = lines.iter().filter(taken).collect();
        assert!(lines.len() > 150);
        assert_eq!(
            taken,
            [
                &"There, behind the second buoy. No, not that one. The other one.",
                &"They're in the drawer. No, the other one.",
            ]
        );
    }

    /// What people in films say to each other all the time.
    #[test]
    fn among_others_an_order_and_a_question_are_for_somebody_else() {
        for words in [
            "Who are you?",
            "That's wrong and you know it.",
            "Turn the page.",
            "Copy that.",
            "Make it quick.",
            "No, no, no, no!",
            "She took the second one.",
            "The other one is dead.",
            "I meant what I said.",
            "Instead of going home, he went to the bar.",
            "Close the window, it's freezing.",
            "And put it on my tab.",
            "Don't talk about my mother.",
        ] {
            let task = &format!("{TASK}, and find a video about cats");
            assert!(!matches!(heed(words, task), Heed::Him(_)), "{words}");
        }
        for words in [
            "Open the door!",
            "Put the gun down.",
            "Play it, Sam.",
            "Make it stop!",
        ] {
            assert!(!may_be_a_request(words), "{words}");
        }
        for words in [
            "open my mail",
            "Please write a letter to Dana.",
            "Tip, what is this?",
        ] {
            assert!(may_be_a_request(words), "{words}");
        }
    }

    #[test]
    fn what_people_say_to_each_other_is_not_for_him() {
        for words in [
            "oh that is nice",
            "Don't make me laugh, I'll fall.",
            "No, I can't do that.",
            "No, she told reporters, there had never been any danger of a strike.",
            "Fares will not rise before next summer.",
            "Not at this hour.",
            "Give me the glasses.",
            "Close it behind you, and don't turn on the light.",
            "He left a very good tip.",
            "Tip of the day: drink water.",
            "yes",
            "hmm",
            "And now the weather.",
            "But you said that it went down in the spring.",
            "",
        ] {
            assert_eq!(heed(words, TASK), Heed::Nobody, "{words}");
        }
    }
}
