//! Compares what the person said with what the Mac shows, word by word.

use crate::snapshot::unbroken;
use policy::normalise;
use std::collections::HashSet;

/// Words that hold a sentence together and say nothing about its subject. Words that never turn up on screen are left
/// out anyway, so this list only has to cover what is written everywhere.
const EVERYWHERE: &str = "\
the and for with you your can are one that this from into please was its not but all new now then them they have has had \
will would could should just like some any out off get got put let how what when where which who why there here more open \
que los las del una uno por para con como esta este sus mas todo todos abre abrir \
les des une est pour avec dans sur pas mon mes ses qui tout tous plus ouvre ouvrir \
der die das den dem des ein eine einen einem und oder mit von auf ist nicht auch noch alle mein meine offne offnen \
uma dos das nos nas com seu sua mais tudo todos \
gli del della dei delle una uno per con che non piu tutto tutti apri aprire";

/// Two characters of a script without spaces already say something. Others need three letters, or two if one is a digit.
fn is_telling(word: &str) -> bool {
    let length = word.chars().count();
    let shortest = if word.chars().any(|c| c.is_ascii_digit()) {
        2
    } else {
        3
    };
    length >= shortest && !EVERYWHERE.split(' ').any(|w| w == word)
}

fn is_unspaced(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{0E00}'..='\u{0E7F}')
}

/// The words to look for one by one if nothing has them all in one piece, the longest first.
pub fn apart(query: &str) -> Vec<String> {
    const MOST: usize = 3;
    let mut words: Vec<String> = telling(query).into_iter().collect();
    words.sort_by_key(|w| (std::cmp::Reverse(w.chars().count()), w.clone()));
    words.truncate(MOST);
    words
}

/// Scripts in which words follow each other without a space, or stand behind a prefix.
pub fn joins_words(c: char) -> bool {
    is_unspaced(c) || matches!(c, '\u{0590}'..='\u{06FF}')
}

/// The words of a text that say something. Text without spaces is cut into pairs of characters.
pub fn telling(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for word in normalise(&unbroken(text)).split(' ') {
        let letters: Vec<char> = word.chars().collect();
        if letters.iter().any(|c| is_unspaced(*c)) {
            let pairs = letters
                .windows(2)
                .filter(|p| p.iter().all(|c| is_unspaced(*c)));
            out.extend(pairs.map(|p| p.iter().collect::<String>()));
        } else if is_telling(word) {
            out.insert(word.to_string());
        }
    }
    out
}

/// Whether the request has a word that begins like this, or contains this in a script that joins words.
fn begins_or_holds(words: &str, stems: &str, within: &str) -> bool {
    let normal = normalise(words);
    let mut said = normal.split(' ');
    said.any(|w| stems.split_whitespace().any(|s| w.starts_with(s)))
        || within.split_whitespace().any(|w| words.contains(w))
}

/// Whether somebody wants a thing to be selected and no more than that.
pub fn asks_to_select(words: &str) -> bool {
    begins_or_holds(
        words,
        "select highlight mark click choos pick auswahl wahl markier klick seleccion elige marca pincha choisi cliqu \
        seleziona scegli clicca evidenzia escolh",
        "選 选 クリック בחר סמן לחץ اختر حدد انقر",
    )
}

/// Whether somebody wants something to be set, and not only shown. "Switch to the next tab" and "change to the list" are
/// about what to look at.
pub fn asks_to_set(words: &str) -> bool {
    let looks = ["switch to", "change to", "turn to", "set up"];
    let normal = format!(" {} ", normalise(words));
    let normal = looks
        .iter()
        .fold(normal, |n, l| n.replace(&format!(" {l} "), " "));
    // Whole words, because "settings" and "Turner" begin with them, too.
    normal
        .split(' ')
        .any(|w| matches!(w, "set" | "turn" | "pon" | "mets"))
        || begins_or_holds(
            &normal,
            "switch chang enabl disabl activat deactivat always never einstell schalt ander aktivier activ desactiv cambia         pon apag encien allum etein mets imposta attiva disattiva cambi",
            "設定して オンに オフに 设为 設為 关闭 關閉 改成 שנה הדלק כבה غير شغل أطفئ",
        )
}

/// The number of things that these words are about, as in "3 lamps". Times, days and larger numbers mean something else.
pub fn how_many(words: &str) -> Option<u32> {
    amounts(words).into_iter().find(|n| *n > 1)
}

/// Every number of things in a text, such as 2 and 1 in "2 lamps and 1 chair".
pub fn amounts(words: &str) -> Vec<u32> {
    const UNITS: &[&str] = &[
        "am",
        "pm",
        "o",
        "min",
        "mins",
        "minute",
        "minutes",
        "hour",
        "hours",
        "h",
        "uhr",
        "minuten",
        "stunden",
        "day",
        "days",
        "week",
        "weeks",
        "percent",
        "jan",
        "january",
        "feb",
        "february",
        "mar",
        "march",
        "apr",
        "april",
        "may",
        "jun",
        "june",
        "jul",
        "july",
        "aug",
        "august",
        "sep",
        "september",
        "oct",
        "october",
        "nov",
        "november",
        "dec",
        "december",
    ];
    const BEFORE: &[&str] = &[
        "at", "by", "until", "um", "bis", "las", "room", "platform", "seat", "page", "step",
    ];
    let said: Vec<&str> = words.split_whitespace().collect();
    let all = said.iter().enumerate().filter_map(|(at, w)| {
        let number: u32 = w.parse().ok().filter(|n| (1..=20).contains(n))?;
        let next = normalise(said.get(at + 1)?);
        let before = at.checked_sub(1).map(|i| normalise(said[i]));
        let is_date =
            before.is_some_and(|b| BEFORE.contains(&b.as_str()) || UNITS.contains(&b.as_str()));
        let is_word = next.chars().next().is_some_and(char::is_alphabetic);
        (is_word && !is_date && !UNITS.contains(&next.as_str())).then_some(number)
    });
    all.collect()
}

/// Whether somebody wants a thing to be in another place, and not in both.
pub fn asks_to_move(words: &str) -> bool {
    let goes = ["go in", "goes in", "go into", "go to", "go there"];
    let normal = format!(" {} ", normalise(words));
    // "Go to the calendar" is about where to look, and "these go in Taxes" about where things belong.
    const LEADS: &str = "please now then and can could you ok okay so just";
    let first = normal
        .split_whitespace()
        .find(|w| !LEADS.split(' ').any(|l| l == *w));
    let is_to_go = first != Some("go") && goes.iter().any(|g| normal.contains(&format!(" {g} ")));
    let is_move = begins_or_holds(
        words,
        "move moving belong verschieb beweg mueve mover traslad deplace sposta",
        "移 העבר תעביר انقل",
    );
    // "Put it from the desktop into the pictures" leaves nothing on the desktop.
    let carries = begins_or_holds(words, "put take bring get", "");
    let is_carried = carries
        && [" from ", " off "].iter().any(|f| normal.contains(f))
        && [" into ", " in ", " to ", " onto "]
            .iter()
            .any(|t| normal.contains(t));
    (is_move || is_to_go || is_carried)
        && !begins_or_holds(
            words,
            "copy copies duplicat kopier copia copie",
            "复制 複製 コピー העתק انسخ",
        )
}

/// Whether the part of a request that is about this thing wants it moved or made, while another part wants something else
/// gone. In "delete the review and move lunch to one", lunch stays.
pub fn is_to_stay(name: &str, request: &str) -> bool {
    let about: HashSet<String> = telling(name)
        .into_iter()
        .filter(|w| !w.chars().any(|c| c.is_ascii_digit()))
        .collect();
    let clauses = request.split([',', '.', ';']);
    let clauses = clauses
        .flat_map(|c| c.split(" and "))
        .flat_map(|c| c.split(" then "));
    let mut own = clauses
        .filter(|c| telling(c).iter().any(|w| about.contains(w)))
        .peekable();
    let stays = |c: &str| (asks_to_move(c) || policy::asks_to_create(c)) && !policy::takes_away(c);
    own.peek().is_some() && own.all(stays)
}

/// Whether somebody wants a search and what it brings up.
pub fn asks_to_search(words: &str) -> bool {
    begins_or_holds(
        words,
        "search filter google suche busca cherch recherch cerca procur pesquis",
        "検索 探 搜 查 חפש ابحث",
    )
}

/// Whether somebody only wants to be told something, as in "what is my first meeting tomorrow?" Then the answer is all
/// there is to do, and what was on screen all along can be the proof of it.
pub fn asks_to_know(words: &str) -> bool {
    /// Such a word begins a question. "When" also begins a condition, so it needs its verb, or a question mark.
    const BEGINS: &str = "what what s whats which who who s whose where how is are does do did was were \
was welche welcher welches wer wann wo wie wieviel ist sind hat que cual cuales quien donde cuanto cuanta cuantos \
cuantas es hay quel quelle quels quelles qui ou combien est che quale quali chi dove quanto quanta quanti \
quante qual quais quem onde ha";
    const WHEN: &[&str] = &[
        "when is",
        "when s",
        "when are",
        "when does",
        "when do",
        "when did",
        "when was",
        "when will",
    ];
    /// Said before the question, or as a part of it.
    const TELL: &[&str] = &[
        "tell me",
        "let me know",
        "sag mir",
        "dime",
        "dis moi",
        "dimmi",
        "diz me",
        "do you know",
        "can you see",
        "i want to know",
        "and",
        "so",
        "hey",
        "tip",
        "ok",
        "please",
    ];
    /// In scripts that join words or put the question last.
    const WITHIN: &[&str] = &[
        "何時",
        "いつ",
        "どこ",
        "誰",
        "いくら",
        "いくつ",
        "何です",
        "何が",
        "ですか",
        "ますか",
        "教えて",
        "什么",
        "什麼",
        "哪",
        "谁",
        "誰",
        "几点",
        "幾點",
        "多少",
        "吗",
        "嗎",
        "告诉我",
        "告訴我",
    ];
    const FIRST: &[&str] = &[
        "מה", "מתי", "איפה", "מי", "כמה", "האם", "איזה", "איזו", "ما", "ماذا", "متى", "أين", "اين",
        "من", "كم", "هل", "تגיד",
    ];
    /// To be read aloud, which is also something to hear.
    const READ: &[&str] = &[
        "read me",
        "read it to me",
        "read that to me",
        "read this to me",
        "read out",
        "read aloud",
        "lies mir",
        "lies vor",
        "leeme",
        "lis moi",
        "leggimi",
        "le para mim",
        "le me",
    ];
    /// "Tell me" and "read me" in one word.
    const TELL_WITHIN: &[&str] = &[
        "תקרא לי",
        "תקריא לי",
        "תקראי לי",
        "הקרא לי",
        "اقرأ لي",
        "読んで",
        "念给我",
        "读给我",
        "תגיד לי",
        "תגידי לי",
        "קל لي",
        "قل لي",
        "أخبرني",
    ];
    if policy::asks_for_a_change(words)
        || policy::asks_to_reach_others(words)
        || asks_to_set(words)
        || asks_to_move(words)
        || asks_to_select(words)
    {
        return false;
    }
    let begins = |clause: &str| {
        let normal = normalise(clause);
        let mut rest = normal.as_str();
        while let Some(next) = TELL
            .iter()
            .find_map(|t| rest.strip_prefix(t)?.strip_prefix(' '))
        {
            rest = next;
        }
        let mut each = rest.split(' ');
        let first = each.next().unwrap_or_default();
        // "Do you know", and not "do just what I said".
        let is_order = first == "do"
            && !matches!(
                each.next(),
                Some("i" | "you" | "we" | "they" | "my" | "these" | "those" | "any")
            );
        if ["what about", "how about"]
            .iter()
            .any(|p| rest.starts_with(p))
        {
            // Something they propose.
            return false;
        }
        let is_asked = matches!(first, "cuando" | "quand" | "quando") && words.contains('?');
        is_asked
            || (!is_order && BEGINS.split_whitespace().any(|b| b == first))
            || FIRST.contains(&first)
            || WHEN.iter().chain(READ).any(|w| rest.starts_with(w))
    };
    // "Where are my pictures, just open the folder" ends in an order, and then the answer is not enough.
    const OPENS: &str = "open show go switch bring launch start play offne oeffne zeig abre abra muestra ouvre montre apri mostra";
    const SOFTLY: &str = "just please then can could would you and so now";
    let is_order = |clause: &str| {
        let normal = normalise(clause);
        let first = normal
            .split(' ')
            .find(|w| !SOFTLY.split(' ').any(|s| s == *w));
        first.is_some_and(|f| OPENS.split(' ').any(|o| o == f))
    };
    if words.split([',', '.', ';']).any(is_order) {
        return false;
    }
    words.split([',', '.', ';', '،', '。']).any(begins)
        || WITHIN.iter().chain(TELL_WITHIN).any(|w| words.contains(w))
}

/// Whether somebody wants a text that has to be made up, and that is longer than a line or two. "Write a title for this
/// story" is about a line, and "make it longer" is about the text from before.
pub fn asks_for_a_text(words: &str) -> bool {
    let normal = normalise(words);
    let all: Vec<&str> = normal.split(' ').collect();
    let has = |list: &str| all.iter().any(|w| list.split_whitespace().any(|l| l == *w));
    let is_text = has(
        "story stories tale poem essay article report speech letter chapter novel fairytale blog review biography summary \
        geschichte gedicht aufsatz artikel bericht rede marchen kapitel erzahlung cuento historia poema ensayo articulo informe \
        discurso capitulo histoire conte poeme redaction rapport discours chapitre storia racconto poesia saggio articolo \
        relazione discorso conto redacao relatorio song lyrics paragraph paragraphs absatz parrafo paragraphe paragrafo \
        longer langer",
    ) || "物語 小説 作文 故事 小说 小說 文章 قصة مقال סיפור שיר מאמר"
        .split_whitespace()
        .any(|w| words.contains(w));
    let is_line = has(
        "title titles heading headline sentence line name caption word titel uberschrift satz zeile titulo frase linea titre \
        phrase ligne titolo riga linha",
    );
    // "Is the report ready?" makes up nothing.
    let is_made = has(
        "write writing compose draft make create invent tell continue finish add put give do go type schreib schreibe \
        verfasse erfinde dichte setz setze mach escribe escribeme redacta inventa crea pon continua ecris redige invente ajoute \
        continue scrivi componi inventa aggiungi escreve escreva cria",
    ) || "書い 書き 写 寫 اكتب כתוב תכתוב"
        .split_whitespace()
        .any(|w| words.contains(w));
    // "Write something nice about penguins". A note, a mail or a reminder about something is short, and so is an answer.
    let is_open = has("write schreib schreibe escribe ecris scrivi")
        && has("about uber sobre sur")
        && !has(
            "note notes reminder mail email message comment list back answer reply notiz nachricht zuruck antwort nota mensaje \
            respuesta message rappel reponse risposta messaggio resposta",
        );
    ((is_text && is_made) || is_open) && !is_line
}

/// Whether somebody wants to have something open before them, as in "show me the invoices". Marking the way there is not
/// what they mean.
pub fn asks_to_see(words: &str) -> bool {
    const SHOW: &[&str] = &[
        "show me",
        "let me see",
        "can i see",
        "zeig mir",
        "zeige mir",
        "muestrame",
        "ensename",
        "montre moi",
        "mostrami",
        "fammi vedere",
        "mostra me",
        "me mostra",
    ];
    let n = format!(" {} ", normalise(words));
    SHOW.iter().any(|s| n.contains(&format!(" {s} "))) && !asks_to_mark(words, false)
}

/// Text for a document without a last "here" that says where it goes, as in "write see you at six here". In "I am here" and
/// "come over here" it is a part of the text.
pub fn without_place<'a>(text: &'a str, request: &str) -> &'a str {
    const HERE: &[&str] = &[
        "here",
        "in here",
        "in this document",
        "in this doc",
        "into this document",
        "hier",
        "aqui",
        "ici",
        "qui",
        "כאן",
        "פה",
    ];
    const BELONGS: &str = "am is are was were be been s re m get got come coming stay live work right over from out up down near around \
bin bist ist sind komm komme estoy esta estan ven suis est sommes viens sono e vieni estou vem";
    let said = normalise(request);
    let normal = normalise(text);
    if !said.ends_with(&normal) || said == normal {
        return text;
    }
    let place = HERE
        .iter()
        .filter(|h| normal.ends_with(&format!(" {h}")))
        .max_by_key(|h| h.len());
    let Some(place) = place else {
        return text;
    };
    let rest = normal[..normal.len() - place.len()].trim_end();
    let last = rest.rsplit(' ').next().unwrap_or_default();
    if BELONGS.split_whitespace().any(|b| b == last) || !rest.contains(' ') {
        return text;
    }
    let mut out = text.trim_end();
    for _ in place.split(' ') {
        out = out
            .rsplit_once(char::is_whitespace)
            .map_or("", |(before, _)| before.trim_end());
    }
    out.trim_end_matches([',', ':'])
}

/// The words to select without a label in front that only says what they are, if the request names them by it: "copy the
/// address" means what stands behind "Address:".
pub fn without_label<'a>(text: &'a str, request: &str) -> &'a str {
    let Some((label, value)) = text.split_once(':') else {
        return text;
    };
    let (label, said) = (telling(label), telling(request));
    let is_named = !label.is_empty() && label.iter().all(|l| said.iter().any(|s| same(l, s)));
    let value = value.trim_start();
    if is_named && !value.is_empty() && !text.contains('\n') {
        value
    } else {
        text
    }
}

/// Whether somebody wants no more than a part of something, as in "copy only the address".
pub fn asks_for_a_part(words: &str) -> bool {
    const ONLY: &str =
        "only just nur bloss solo solamente seulement soltanto apenas somente alleen";
    const WITHIN: &[&str] = &["だけ", "只", "فقط", "רק"];
    let n = normalise(words);
    n.split(' ').any(|w| ONLY.split(' ').any(|o| o == w))
        || WITHIN.iter().any(|w| words.contains(w))
}

/// Whether a sentence about the end of a task admits that it did not work. What the person wanted to have said is no such
/// thing, as in "Sam knows that you could not come".
pub fn says_it_failed(evidence: &str, request: &str) -> bool {
    const FAILED: &[&str] = &[
        "not sent",
        "could not",
        "couldn t",
        "couldnt",
        "cannot",
        "can not",
        "can t be",
        "cant be",
        "unable to",
        "not possible",
        "not found",
        "does not exist",
        "doesn t exist",
        "doesnt exist",
        "was blocked",
        "failed to",
        "did not work",
        "konnte nicht",
        "nicht gefunden",
        "no se pudo",
        "no encontrado",
        "impossible de",
        "introuvable",
        "non trovato",
        "impossibile",
        "nao foi possivel",
        "nao encontrado",
    ];
    const WITHIN: &[&str] = &[
        "できません",
        "見つかりません",
        "无法",
        "找不到",
        "無法",
        "تعذر",
        "לא ניתן",
        "לא נמצא",
        "לא הצלחתי",
    ];
    /// Leads over to what somebody was told.
    const THAT: &[&str] = &["that", "dass", "que", "che"];
    let n = format!(" {} ", normalise(evidence));
    let said = telling(request);
    // What comes after it, up to the end of the sentence, is what did not work.
    let is_theirs = |rest: &str| {
        let what = telling(rest);
        let known = what.iter().filter(|w| said.iter().any(|s| same(w, s)));
        !what.is_empty() && known.count() == what.len()
    };
    let failed = FAILED.iter().any(|f| {
        let at = n.find(&format!(" {f} "));
        at.is_some_and(|at| {
            let is_reported = THAT.iter().any(|t| n[..at].contains(&format!(" {t} ")));
            !(is_reported && is_theirs(&n[at + f.len() + 1..]))
        })
    });
    failed || WITHIN.iter().any(|w| evidence.contains(w))
}

/// The mark that a request asks for by its name.
pub fn wanted_mark(words: &str) -> Option<contract::Shape> {
    use contract::Shape;
    const MARKS: &[(Shape, &[&str])] = &[
        (
            Shape::Number,
            &[
                "number",
                "numbers",
                "put a 1",
                "nummeriere",
                "numeriere",
                "numerote",
                "numera",
                "numere",
            ],
        ),
        (
            Shape::Underline,
            &[
                "underline",
                "line under",
                "unterstreiche",
                "unterstreich",
                "souligne",
                "subraya",
                "sottolinea",
                "sublinhe",
            ],
        ),
        (
            Shape::Arrow,
            &["arrow", "pfeil", "fleche", "flecha", "freccia", "seta"],
        ),
        (
            Shape::Circle,
            &[
                "circle", "encircle", "kreise", "entoure", "rodea", "cerchia", "circule",
            ],
        ),
    ];
    let n = format!(" {} ", normalise(words));
    let mut named = MARKS
        .iter()
        .filter(|(_, all)| all.iter().any(|w| n.contains(&format!(" {w} "))));
    named
        .next()
        .filter(|_| named.next().is_none())
        .map(|(shape, _)| *shape)
}

/// Whether a look is meant to tell if something is so, and not where something is.
pub fn asks_to_check(what: &str) -> bool {
    const CHECK: &str = "check verify confirm whether if see make";
    let n = normalise(what);
    n.split(' ')
        .next()
        .is_some_and(|w| CHECK.split(' ').any(|c| c == w))
}

/// Whether somebody wants something on the screen pointed out to them, as in "circle the button" or "where is the total?"
/// An underline can also be a kind of letters, so whoever has a text in hand has to look at `is_writing` first.
pub fn asks_to_mark(words: &str, is_writing: bool) -> bool {
    /// Said first, after a greeting or a "can you".
    const VERBS: &str = "circle encircle number point kreise nummeriere entoure numerote rodea numera cerchia circule numere";
    const LINES: &str = "underline unterstreiche unterstreich souligne subraya sottolinea sublinhe";
    const PHRASES: &[&str] = &[
        "point at",
        "point to it",
        "point it out",
        "point out",
        "draw a circle",
        "draw an arrow",
        "draw a line under",
        "put a circle",
        "put an arrow",
        "put a number",
        "put numbers",
        "put a 1",
        "where is the",
        "where are the",
        "where is my",
        "where do i",
        "where can i",
        "which button",
        "wo ist der",
        "wo ist die",
        "wo ist das",
        "wo finde ich",
        "welcher knopf",
        "ou est",
        "ou se trouve",
        "quel bouton",
        "donde esta el",
        "donde esta la",
        "que boton",
        "dove e il",
        "dove si trova",
        "quale pulsante",
        "onde fica",
        "onde esta",
        "qual botao",
        "maak een cirkel",
        "waar is de",
    ];
    const WITHIN: &[&str] = &[
        "丸で囲",
        "どこにあ",
        "圈出",
        "在哪里",
        "在哪裡",
        "ضع دائرة",
        "أين زر",
        "תקיף",
        "הקף",
        "איפה הכפתור",
    ];
    const LEADS: &str = "please ok okay so hey tip um uh can could would you bitte kannst du puedes por favor peux tu puoi pode";
    let n = normalise(words);
    let first = n.split(' ').find(|w| !LEADS.split(' ').any(|l| l == *w));
    let begins = |list: &str| first.is_some_and(|f| list.split(' ').any(|v| v == f));
    let clauses = words.split([',', '.', ';']).map(normalise);
    let has_line = clauses.clone().any(|c| {
        let mut said = c.split(' ').filter(|w| !LEADS.split(' ').any(|l| l == *w));
        said.next()
            .is_some_and(|f| LINES.split(' ').any(|v| v == f))
    });
    let padded = format!(" {n} ");
    let says = |p: &&str| padded.contains(&format!(" {p} "));
    let is_line = |p: &&&str| **p == "draw a line under";
    begins(VERBS)
        || PHRASES
            .iter()
            .filter(|p| !(is_writing && is_line(p)))
            .any(says)
        || WITHIN.iter().any(|w| words.contains(w))
        || (has_line && !is_writing)
}

/// Whether somebody wants a text to go on from where it ends, wherever the caret is.
pub fn asks_to_go_on(words: &str) -> bool {
    let normal = format!(" {} ", normalise(words));
    let is_end = [
        "at the end",
        "to the end",
        "am ende",
        "al final",
        "a la fin",
        "alla fine",
    ];
    is_end.iter().any(|e| normal.contains(&format!(" {e} ")))
        || begins_or_holds(
            words,
            "continue continuing finish append extend weiterschreib fortsetz erganz continua continue termina poursui prolong",
            "続き 続け 续写 继续写 繼續寫 أكمل המשך תמשיך",
        )
}

/// Whether most of this was said by the person, so that nobody has to make it up.
pub fn was_said(text: &str, request: &str) -> bool {
    let (wanted, said) = (telling(text), telling(request));
    let known = wanted.iter().filter(|w| said.iter().any(|s| same(w, s)));
    known.count() * 3 >= wanted.len() * 2
}

/// Whether words that come in the middle of a task put something in the place of what was asked before, as in "no, the
/// other one". "And also" adds to it.
pub fn replaces(words: &str) -> bool {
    const INSTEAD: &str = "instead other another rather wrong meant mean actually undo \
stattdessen lieber falsch andere anderen anderes otro otra mejor autre plutot altro altra invece outro outra";
    /// "Just that, and nothing else" takes nothing back.
    const NO_MORE: &[&str] = &[
        "nothing else",
        "nothing more",
        "nichts anderes",
        "sonst nichts",
        "nada mas",
        "rien d autre",
        "nient altro",
        "nada mais",
    ];
    let mut normal = normalise(words);
    if NO_MORE.iter().any(|n| normal.contains(n)) {
        for n in NO_MORE {
            normal = normal.replace(n, "");
        }
        return replaces(&normal);
    }
    policy::rules_something_out(words)
        || normal
            .split(' ')
            .any(|w| INSTEAD.split(' ').any(|i| i == w))
}

/// The same word, or a form of it: "invoice" and "invoices", or an Arabic or Hebrew word behind its prefix.
pub fn same(a: &str, b: &str) -> bool {
    const STEM: usize = 4;
    const ENDING: usize = 3;
    if a == b {
        return true;
    }
    if a.chars().chain(b.chars()).any(|c| c.is_ascii_digit()) {
        return false;
    }
    let shared = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let (la, lb) = (a.chars().count(), b.chars().count());
    let inflected = shared >= STEM.min(la).min(lb).max(3) && la.max(lb) - shared <= ENDING;
    let has_prefixes = |w: &str| w.chars().any(|c| ('\u{0590}'..='\u{06FF}').contains(&c));
    let prefixed = has_prefixes(a) && la.min(lb) >= 3 && (a.ends_with(b) || b.ends_with(a));
    inflected && la.min(lb) >= STEM || prefixed
}

/// The last word of every file name with its ending, as "report" in "Q3 report.pdf".
fn files(words: &str) -> impl Iterator<Item = String> + '_ {
    const ENDINGS: &[&str] = &[
        "pdf", "csv", "txt", "md", "rtf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "key",
        "pages", "numbers", "png", "jpg", "jpeg", "heic", "gif", "svg", "mov", "mp4", "mp3", "wav",
        "m4a", "zip", "dmg", "html", "json",
    ];
    words.split_whitespace().filter_map(|w| {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        let (stem, ending) = w.rsplit_once('.')?;
        let is_file = ENDINGS.contains(&ending.to_lowercase().as_str());
        let stem = normalise(stem);
        let last = stem.rsplit(' ').next().filter(|_| is_file)?;
        (!last.is_empty()).then(|| last.to_string())
    })
}

/// Numbers, codes and file names that the person gave, which have to turn up again exactly. Short numbers are left out,
/// because "3 pm" may be written as 15:00.
pub fn exact(words: &str) -> HashSet<String> {
    const SHORTEST: usize = 3;
    let said = normalise(words);
    let digits = |w: &&str| w.chars().filter(char::is_ascii_digit).count() >= SHORTEST;
    let mut out: HashSet<String> = said.split(' ').filter(digits).map(str::to_string).collect();
    out.extend(files(words));
    out.extend(
        spoken_numbers(&said)
            .into_iter()
            .map(|n| n.to_string())
            .filter(|n| n.len() >= 2),
    );
    out
}

/// A name that the person gave to something they want, as in "a note called Haifa trip with the code".
#[derive(Debug, PartialEq, Eq)]
pub struct Given {
    /// What they said from the name on. Nobody can tell where it ends.
    from_here: String,
    /// The part that is the name for certain.
    pub at_least: String,
}

impl Given {
    /// Whether a title is this name, and not longer or shorter than it can be.
    pub fn is(&self, title: &str) -> bool {
        let title = normalise(title);
        let starts =
            |a: &str, b: &str| a == b || a.strip_prefix(b).is_some_and(|r| r.starts_with(' '));
        starts(&self.from_here, &title) && starts(&title, &self.at_least)
    }
}

/// Names that come after words such as "called". Only what is written like a name counts.
pub fn given_names(words: &str) -> Vec<Given> {
    const CALLED: &[&str] = &[
        "called", "named", "titled", "namens", "genannt", "llamada", "llamado", "llamalo",
        "appele", "appelee", "nomme", "intitule", "chiamata", "chiamato", "chamada", "chamado",
    ];
    const LINKS: &[&str] = &[
        "to", "at", "of", "the", "and", "for", "de", "du", "la", "von", "und", "fur", "y", "e",
        "da", "di",
    ];
    let said: Vec<&str> = words.split_whitespace().collect();
    let own: Vec<String> = said.iter().map(|w| normalise(w)).collect();
    let is_capital = |w: &str| {
        let first = w
            .trim_start_matches(|c: char| !c.is_alphanumeric())
            .chars()
            .next();
        first.is_some_and(|c| c.is_uppercase() || c.is_numeric())
    };
    let ends = |w: &str| w.ends_with([',', '.', ';', ':', '!', '?', '"', '”', '“']);
    let mut out = Vec::new();
    for at in 0..said.len() {
        let is_call = CALLED.contains(&own[at].as_str());
        let calls_it = at > 0
            && matches!(
                (own[at - 1].as_str(), own[at].as_str()),
                ("call" | "name" | "title", "it")
            );
        let start = at + 1;
        if !(is_call || calls_it)
            || ends(said[at])
            || !said.get(start).is_some_and(|w| is_capital(w))
        {
            continue;
        }
        let clause = said[start..]
            .iter()
            .position(|w| ends(w))
            .map_or(said.len(), |i| start + i + 1);
        // In "Notes for Lee" the small word belongs to the name.
        let mut last = start;
        for i in start + 1..clause {
            let is_link = LINKS.contains(&own[i].as_str());
            if is_capital(said[i]) {
                last = i;
            } else if !is_link || i > last + 1 {
                break;
            }
        }
        out.push(Given {
            from_here: own[start..clause].join(" "),
            at_least: own[start..=last].join(" "),
        });
    }
    out
}

/// A code that somebody spelled out, such as "zero zero four two". `None` if there is none.
pub fn spoken_digits(said: &str) -> Option<String> {
    const DIGITS: &[&str] = &[
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    const SHORTEST: usize = 3;
    let mut code = String::new();
    for w in normalise(said).split(' ').chain([""]) {
        if let Some(d) = DIGITS.iter().position(|x| *x == w) {
            code.push_str(&d.to_string());
        } else if code.len() >= SHORTEST {
            return Some(code);
        } else {
            code.clear();
        }
    }
    None
}

/// English numbers in words, as some speech recognisers write them: "a hundred and twenty eight".
fn spoken_numbers(said: &str) -> Vec<u32> {
    const ONES: &[&str] = &[
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: &[&str] = &[
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    let at = |list: &[&str], w: &str| list.iter().position(|x| *x == w).map(|i| i as u32);
    let mut found = Vec::new();
    // Thousands that are complete, and the part below them.
    let (mut total, mut part, mut begun) = (0u32, 0u32, false);
    for w in said.split(' ').chain([""]) {
        let one = at(ONES, w);
        let ten = at(TENS, w).map(|n| 20 + 10 * n);
        // A year: "twenty twenty seven", "twenty twelve", "nineteen eighty four". With other numbers it may be a time.
        let is_year = |n: u32| match part {
            20 => (10..=20).contains(&n),
            18 | 19 => n >= 60,
            _ => false,
        };
        if let Some(n) = one.or(ten).filter(|n| begun && total == 0 && is_year(*n)) {
            part = part * 100 + n;
        } else if let Some(n) = one
            .filter(|n| *n < 10 || part % 100 == 0)
            .filter(|_| part % 10 == 0 && (part % 100 == 0 || part % 100 >= 20))
        {
            part += n;
        } else if let Some(n) = ten.filter(|_| part % 100 == 0) {
            part += n;
        } else if w == "hundred" && part < 10 {
            part = part.max(1) * 100;
        } else if w == "thousand" && part > 0 && total == 0 {
            (total, part) = (part * 1000, 0);
        } else if w == "and" && begun {
            continue;
        } else {
            if begun {
                found.push(total + part);
            }
            total = 0;
            // This word may begin the next number.
            let first = at(ONES, w).or_else(|| at(TENS, w).map(|n| 20 + 10 * n));
            begun = first.is_some();
            part = first.unwrap_or_default();
            continue;
        }
        begun = true;
    }
    found
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_text_to_be_made_up_is_told_from_a_line() {
        for words in [
            "write a short story here",
            "Schreib eine kurze Geschichte in dieses Dokument",
            "écris un poème ici",
            "短い物語をここに書いて",
            "write something funny about my cat in the doc that's open",
            "write a paragraph about dogs",
            "write it again but longer",
        ] {
            assert!(super::asks_for_a_text(words), "{words}");
        }
        for words in [
            "add a heading and a list",
            "write a title for this story",
            "type hello",
            "write a note about milk",
            "write a reminder about the meeting",
            "dana wants to know about thursday, write back that Thursday works for me",
        ] {
            assert!(!super::asks_for_a_text(words), "{words}");
        }
        assert!(super::was_said(
            "Dear Sam, I'm late",
            "write a letter: Dear Sam, I'm late"
        ));
        assert!(!super::was_said(
            "The keeper counted ships.",
            "write a short story here"
        ));
    }

    use super::*;

    #[test]
    fn going_on_is_told_from_beginning() {
        for words in [
            "continue this text",
            "finish the story",
            "add a paragraph at the end",
            "schreib am Ende noch einen Gruß",
        ] {
            assert!(asks_to_go_on(words), "{words}");
        }
        for words in [
            "write a story here",
            "put a title at the top",
            "never ending story",
        ] {
            assert!(!asks_to_go_on(words), "{words}");
        }
    }

    #[test]
    fn setting_something_is_told_from_looking_at_it() {
        for words in [
            "set the scroll bars to always",
            "turn on dark mode",
            "schalte Bluetooth aus",
            "把蓝牙设为关闭",
        ] {
            assert!(asks_to_set(words), "{words}");
        }
        for words in [
            "open the Wi-Fi settings",
            "switch to the next tab",
            "show me Turner's note",
            "read the page",
        ] {
            assert!(!asks_to_set(words), "{words}");
        }
    }

    #[test]
    fn a_question_is_told_from_something_to_do() {
        for words in [
            "what's my first meeting tomorrow?",
            "tell me how much the invoice is",
            "when is the dentist",
            "hey tip, who sent the last mail",
            "is Bluetooth on?",
            "wie viel kostet der Kessel",
            "dime cuánto cuesta",
            "quel est le prix de la bouilloire ?",
            "מה הפגישה הראשונה מחר?",
            "תגיד לי מה הדבר הראשון שיש לי מחר ביומן",
            "אה, מתי מתחיל לי מחר, מה הפגישה הראשונה",
            "明日の最初の予定は何ですか",
            "كم سعر الغلاية؟",
        ] {
            assert!(asks_to_know(words), "{words}");
        }
        for words in [
            "open the October invoice",
            "delete whatever is in the Trash, is that ok?",
            "turn on Bluetooth",
            "when the download is done, open it",
            "tell Dana what time works",
            "send Sam the file, what was it called",
            "cuando termine la descarga, avísame",
            "what about Bluetooth",
            "move the haircut to Friday",
            "make a note",
            "que el jueves me va bien, dile a Dana",
        ] {
            assert!(!asks_to_know(words), "{words}");
        }
    }

    #[test]
    fn words_are_compared_by_their_stem() {
        for (a, b) in [
            ("invoice", "invoices"),
            ("archive", "archived"),
            ("rechnung", "rechnungen"),
            ("حذف", "احذف"),
            ("קטלוג", "הקטלוג"),
        ] {
            assert!(same(a, b) && same(b, a), "{a} {b}");
        }
        for (a, b) in [
            ("card", "cart"),
            ("2026", "2027"),
            ("sam", "samira"),
            ("milk", "eggs"),
        ] {
            assert!(!same(a, b) && !same(b, a), "{a} {b}");
        }
    }

    #[test]
    fn filler_says_nothing_and_unspaced_text_is_cut() {
        let words = telling("Can you open the Q3 report for me, please");
        assert_eq!(words, ["q3", "report"].map(String::from).into());
        assert!(telling("牛乳を買う").contains("牛乳"));
    }

    #[test]
    fn a_number_of_things_is_told_from_times_and_days() {
        assert_eq!(how_many("Add 3 lamps, green, to the basket"), Some(3));
        for none in [
            "at 3 pm",
            "on 14 March",
            "for 15 minutes",
            "a lamp",
            "128 lamps",
            "seat 12 please",
            "Q3 numbers",
        ] {
            assert_eq!(how_many(none), None, "{none}");
        }
    }

    #[test]
    fn a_name_that_was_given_is_exact() {
        let is = |request: &str, title: &str| {
            let names = given_names(request);
            assert_eq!(names.len(), 1, "{request}");
            names[0].is(title)
        };
        let party = "put it in the calendar, call it Party at Lee, with the address";
        assert!(is(party, "Party at Lee") && !is(party, "Party"));
        assert!(!is(party, "Party at Lee with the address"));
        assert!(!is(party, "Party at Lee, 12 Harbour Street"));
        let list = "a note called Garden list with roses and a hedge";
        assert!(is(list, "Garden list") && is(list, "garden"));
        assert!(!is(list, "Garden list roses") && !is(list, "List"));
        let year = "make a folder called March 2027 inside Documents";
        assert!(is(year, "March 2027") && !is(year, "March 2027 copy"));
        for none in [
            "i called sam",
            "call it a day",
            "what is it called?",
            "a mail to Sam",
        ] {
            assert!(given_names(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn a_code_that_was_spelled_out_is_found_in_digits() {
        let code = |s: &str| spoken_digits(s);
        assert_eq!(
            code("the scan, zero zero four two, please").as_deref(),
            Some("0042")
        );
        assert_eq!(code("ends in seven one nine").as_deref(), Some("719"));
        assert_eq!(code("one or two of them"), None);
    }

    #[test]
    fn a_correction_is_told_from_an_addition() {
        for w in [
            "no, the red one",
            "make it five instead",
            "nein, der andere",
            "不是这个",
        ] {
            assert!(replaces(w), "{w}");
        }
        for w in [
            "and also the red one",
            "make it quick",
            "danke, und Brot",
            "just that, and nothing else",
        ] {
            assert!(!replaces(w), "{w}");
        }
    }

    #[test]
    fn a_file_name_has_to_turn_up_as_well() {
        let all = |s: &str| exact(s).into_iter().collect::<Vec<_>>();
        assert_eq!(all("select participants.csv, please"), ["participants"]);
        assert_eq!(all("attach \"Q3 report.pdf\"."), ["report"]);
        assert!(all("look at railways.example at 3.30").is_empty());
    }

    #[test]
    fn numbers_are_found_as_digits_and_as_words() {
        let all = |s: &str| {
            let mut v: Vec<_> = exact(s).into_iter().collect();
            v.sort();
            v
        };
        assert_eq!(all("128 times 37"), ["128"]);
        assert_eq!(
            all("a hundred and twenty eight times thirty seven"),
            ["128", "37"]
        );
        assert_eq!(all("two thousand and twelve"), ["2012"]);
        assert_eq!(all("the budget for twenty twenty-seven"), ["2027"]);
        assert_eq!(
            all("twenty twenty two, and twenty twelve"),
            ["2012", "2022"]
        );
        assert_eq!(all("the summer of nineteen eighty four"), ["1984"]);
        assert_eq!(all("at nineteen thirty"), ["19", "30"], "a time");
        assert_eq!(all("a hundred and twelve"), ["112"]);
        assert_eq!(all("scan0042 and HX-48213-K"), ["48213", "scan0042"]);
        assert_eq!(all("at 3 pm for a while"), Vec::<String>::new());
        assert_eq!(all("one of them"), Vec::<String>::new());
    }

    #[test]
    fn pointing_something_out_is_told_from_changing_it() {
        for w in [
            "Circle the button for a new folder",
            "can you point at the volume slider",
            "please number the three tabs",
            "where is the search field?",
            "draw an arrow to the clock",
            "this page here, can you underline the price",
            "Unterstreiche die Summe",
            "¿dónde está el botón de guardar?",
        ] {
            assert!(asks_to_mark(w, false), "{w}");
        }
        for w in [
            "mark this mail as read",
            "open Mail",
            "what number does Tom have",
            "show me the photos folder",
            "write that the point is clear",
        ] {
            assert!(!asks_to_mark(w, false), "{w}");
        }
        // In a text, a line under a word is a kind of letters.
        assert!(!asks_to_mark("underline the first word", true));
        assert!(asks_to_mark("circle the bold button", true));
        assert_eq!(
            wanted_mark("number the three tabs"),
            Some(contract::Shape::Number)
        );
        assert_eq!(wanted_mark("where is the clock"), None);
        assert!(asks_to_see("show me the photos folder") && !asks_to_see("open the photos folder"));
    }

    #[test]
    fn here_says_where_and_is_no_part_of_the_text() {
        for (text, request, wanted) in [
            (
                "Buy more paint here",
                "write Buy more paint here",
                "Buy more paint",
            ),
            (
                "Buy more paint, in here.",
                "type: Buy more paint, in here",
                "Buy more paint",
            ),
            ("I am here", "write I am here", "I am here"),
            (
                "Please come over here",
                "type please come over here",
                "Please come over here",
            ),
            ("Hello here", "write hello here", "Hello here"),
            (
                "the end is here now",
                "write the end is here now",
                "the end is here now",
            ),
            (
                "Buy more paint",
                "write Buy more paint here",
                "Buy more paint",
            ),
            (
                "Mehr Farbe kaufen hier",
                "schreib mehr Farbe kaufen hier",
                "Mehr Farbe kaufen",
            ),
        ] {
            assert_eq!(without_place(text, request), wanted, "{request}");
        }
    }

    #[test]
    fn a_label_is_no_part_of_what_it_names() {
        let ask = "copy only the phone number of the shop";
        assert_eq!(without_label("Phone: 04 555 0111", ask), "04 555 0111");
        assert_eq!(without_label("Phone number: 04 555", ask), "04 555");
        assert_eq!(without_label("Fax: 04 555 0112", ask), "Fax: 04 555 0112");
        assert_eq!(without_label("Phone: 1\nFax: 2", ask), "Phone: 1\nFax: 2");
        assert!(asks_for_a_part(ask) && !asks_for_a_part("copy the note"));
    }

    #[test]
    fn an_order_that_begins_with_do_is_no_question() {
        assert!(asks_to_know("do I have a meeting tomorrow?"));
        assert!(asks_to_know("read me the last message"));
        assert!(!asks_to_know("open the note. Do just what I said"));
        assert!(!asks_to_know("where are my pictures, just open the folder"));
        assert!(asks_to_know("what does the open note say?"));
        assert!(asks_to_check("verify that it is there") && !asks_to_check("the round button"));
    }

    #[test]
    fn carrying_something_from_here_to_there_is_moving_it() {
        assert!(asks_to_move(
            "put the letter from the desktop into the archive"
        ));
        assert!(!asks_to_move("put the red cup into the basket"));
        assert!(!asks_to_move(
            "copy the letter from the desktop into the archive"
        ));
    }

    #[test]
    fn what_is_to_move_is_told_from_what_is_to_go() {
        let ask = "remove the choir, move the dentist to 4 pm and write to Tom";
        assert!(is_to_stay("Dentist, 14:00 to 15:00", ask));
        assert!(!is_to_stay("Choir, 09:00 to 10:00", ask));
        assert!(!is_to_stay("Lunch, 12:00 to 13:00", ask));
        assert!(!is_to_stay("Dentist, 14:00", "delete the dentist"));
        assert!(is_to_stay("Lunch, 12:30 to 13:30", "add lunch at noon"));
        assert!(
            !asks_to_move("go to the page with the choir") && asks_to_move("these go in Taxes")
        );
    }

    #[test]
    fn a_failure_is_known_by_its_words() {
        for w in [
            "The letter was not sent",
            "The folder does not exist here",
            "I could not open it",
            "Die Datei wurde nicht gefunden",
        ] {
            assert!(says_it_failed(w, "tidy up"), "{w}");
        }
        for w in [
            "The letter is sent",
            "Nothing else was changed",
            "The note says: not today",
        ] {
            assert!(!says_it_failed(w, "tidy up"), "{w}");
        }
        let ask = "write Sam a mail that I could not open the shop";
        assert!(!says_it_failed(
            "Sam got a mail that you could not open the shop",
            ask
        ));
        for w in [
            "I could not open Mail",
            "The mail that you could not come was not sent",
        ] {
            assert!(says_it_failed(w, ask), "{w}");
        }
    }
}
