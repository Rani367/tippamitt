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

/// Whether somebody wants things gone or put in order, in whatever words, so that something that went was no slip. Judged
/// generously: whoever hears "bring it back" about what they wanted gone is worse off than whoever is not warned.
pub fn wants_things_gone(words: &str) -> bool {
    const STEMS: &str = "clear clean empt rid throw toss cancel cross drop tidy archiv unsubscrib swap replac undo forget \
wipe purge prune leere raum raeum aufraum absag stornier streich weg vaci limpi quit cancel tach orden vide nettoi annul \
jette svuot pulis riordin togl butta esvazi limp tirar arrum";
    const PHRASES: &[&str] = &[
        "call off",
        "called off",
        "calls off",
        "not needed",
        "no longer",
        "never mind",
    ];
    const WITHIN: &[&str] = &[
        "片付",
        "空に",
        "取り消",
        "整理",
        "清空",
        "取消",
        "נקה",
        "רוקן",
        "בטל",
        "أفرغ",
        "نظف",
        "ألغ",
    ];
    let normal = normalise(words);
    policy::asks_to_remove(words)
        || normal
            .split(' ')
            .any(|w| STEMS.split_whitespace().any(|s| w.starts_with(s)))
        || PHRASES.iter().any(|p| normal.contains(p))
        || WITHIN.iter().any(|w| words.contains(w))
}

/// Whether a request is about each of several things, so that opening one after the other is the way to do it, as in "add up
/// all my bills".
pub fn is_about_each(request: &str) -> bool {
    const EACH: &str = "all every each everything both total sum add compare through alle allen jede jeden jedes beide summe \
vergleiche todos todas cada ambos suma compara tous toutes chaque somme compare tutti tutte ogni somma confronta soma";
    const WITHIN: &[&str] = &[
        "全部",
        "すべて",
        "全て",
        "合計",
        "每",
        "所有",
        "合计",
        "כל",
        "סך",
        "جميع",
        "مجموع",
    ];
    let is_said = normalise(request)
        .split(' ')
        .any(|w| EACH.split_whitespace().any(|e| e == w));
    is_said || how_many(request).is_some() || WITHIN.iter().any(|w| request.contains(w))
}

/// How many things of one name a request is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// Nothing speaks of more than one.
    One,
    Exactly(u32),
    /// More than one, and nobody can tell from the words how many.
    Several,
}

/// How many things that are called `name` somebody wants. Whoever says nothing about it wants one.
pub fn wanted(request: &str, name: &str) -> Wanted {
    const SEVERAL: &str = "twice both daily weekly monthly copies zweimal beide beiden taglich wochentlich ambos ambas veces \
fois entrambi entrambe volte vezes diariamente";
    /// "On each list" asks for more than one, and "with a line for each guest" does not.
    const EACH: &str = "each every jede jeden jedes jeder cada chaque ogni";
    const PLACES: &str = "day week month morning evening list folder calendar tag woche monat liste ordner kalender dia semana mes \
lista carpeta calendario jour semaine mois dossier calendrier giorno settimana mese cartella pasta";
    const WITHIN: &[&str] = &[
        "二回",
        "2回",
        "毎",
        "両方",
        "两次",
        "兩次",
        "每",
        "פעמיים",
        "مرتين",
    ];
    let normal = normalise(request);
    let name = normalise(name);
    let is_in = |w: &str, list: &str| list.split_whitespace().any(|l| l == w);
    let said: Vec<&str> = normal.split(' ').collect();
    let own = parts_about(request, &name);
    let is_several = said.iter().any(|w| is_in(w, SEVERAL))
        || said
            .windows(2)
            .any(|w| is_in(w[0], EACH) && (is_in(w[1], PLACES) || crate::days::is_weekday(w[1])))
        || WITHIN.iter().any(|w| request.contains(w))
        || crate::days::names_several(&own)
        || crate::times::names_several(&own);
    if is_several {
        return Wanted::Several;
    }
    number_of(request, &name).map_or(Wanted::One, Wanted::Exactly)
}

/// Lead over to another thing, or to another day for the same one.
const AND: &str = "and und y et e";

/// Whether a part of a sentence only says more about the part before it, as "on Thursday" and "at 20:00" do.
fn goes_on(part: &str) -> bool {
    const SMALL: &str = "the el la le il a one once again also then too einmal noch auch una uno";
    const LINKS: &str = "on at in to for from by with until till before after every as um am im bei mit fur zu ab von bis nach \
en para con por hasta desde las dans pour avec vers per alle da na em com";
    let is_in = |w: &str, list: &str| list.split_whitespace().any(|l| l == w);
    let is_number = |w: &str| w.bytes().all(|b| b.is_ascii_digit());
    let normal = normalise(part);
    let mut said = normal.split(' ').skip_while(|w| is_in(w, SMALL));
    let (first, second) = (said.next().unwrap_or_default(), said.next());
    let begins: Vec<&str> = part.split_whitespace().take(2).collect();
    if is_number(first) {
        // "20:00", "14 March" and "14/3/2027", and not "2 lamps".
        return !crate::times::times(&begins.join(" ")).is_empty()
            || !crate::days::dates(&begins.join(" ")).is_empty()
            || second.is_some_and(|w| crate::days::is_day_word(w) && !is_number(w));
    }
    is_in(first, LINKS) || crate::days::is_day_word(first)
}

/// What a request says about the thing of this name, without the days and times of the others, as in "Dentist on Monday and
/// gym on Thursday". All of it if nobody can tell.
fn parts_about(request: &str, name: &str) -> String {
    /// These speak once more of something that was named before.
    const AGAIN: &str = "it them same another more again too also es sie gleiche selbe nochmal lo mismo otra encore meme autre \
stesso altra mesmo outra";
    let mut said = request.replace(" & ", ", ");
    for and in AND.split(' ') {
        said = said.replace(&format!(" {and} "), ", ");
    }
    let said = said.replace(['\n', '、', '，'], ", ").replace(". ", ", ");
    let mut parts: Vec<String> = Vec::new();
    for part in said.split([',', ';']) {
        // Inside of "1,5" nothing ends.
        let is_inside = part.starts_with(|c: char| c.is_ascii_digit())
            && parts
                .last()
                .is_some_and(|p| p.ends_with(|c: char| c.is_ascii_digit()));
        match parts.last_mut() {
            Some(last) if is_inside => {
                last.push('.');
                last.push_str(part);
            }
            Some(last) if goes_on(part) => {
                last.push_str(", ");
                last.push_str(part.trim());
            }
            _ if part.trim().is_empty() => {}
            _ => parts.push(part.trim_start().to_string()),
        }
    }
    let says_when = |p: &String| crate::days::says_when(p);
    let is_own = |p: &String| place_of(&words_of(p), name).is_some();
    let speaks_again = |p: &String| {
        let normal = normalise(p);
        says_when(p) && normal.split(' ').any(|w| AGAIN.split(' ').any(|a| a == w))
    };
    let is_only_when = |p: &String| p.split_whitespace().all(goes_on);
    let Some(at) = parts.iter().position(is_own) else {
        return request.to_string();
    };
    // "Dentist and gym on Monday and Thursday" says it for both.
    let has_none = !parts.iter().any(|p| is_own(p) && says_when(p));
    let next = (at + 1..parts.len()).find(|i| has_none && says_when(&parts[*i]));
    let about = parts
        .iter()
        .enumerate()
        .filter(|(i, p)| is_own(p) || is_only_when(p) || speaks_again(p) || Some(*i) == next);
    let about: Vec<&str> = about.map(|(_, p)| p.trim_end()).collect();
    about.join(", ")
}

/// What stands between a word and the one before it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gap {
    None,
    Comma,
    And,
    End,
}

/// The words of a request, each with what stands in front of it.
fn words_of(request: &str) -> Vec<(String, Gap)> {
    let mut out: Vec<(String, Gap)> = Vec::new();
    let mut gap = Gap::None;
    for raw in request.split_whitespace() {
        for word in normalise(raw).split(' ').filter(|w| !w.is_empty()) {
            let is_and = AND.split(' ').any(|a| a == word);
            let before = if is_and { Gap::None } else { gap };
            gap = if is_and { Gap::And } else { Gap::None };
            out.push((word.to_string(), before));
        }
        let end = raw.trim_end_matches(['"', '”', '“', '’', '\'', ')']);
        gap = match end.chars().last() {
            Some(',' | ';' | ':') => Gap::Comma,
            Some('.' | '!' | '?') => Gap::End,
            Some('&') => Gap::And,
            _ => gap,
        };
    }
    out
}

/// Where a name begins. "2 lamps" speaks of a lamp, and "steam" not of tea.
fn place_of(words: &[(String, Gap)], name: &str) -> Option<usize> {
    let name: Vec<&str> = name.split(' ').collect();
    let find = |is_last: &dyn Fn(&str, &str) -> bool| {
        words.windows(name.len()).position(|w| {
            let mut pairs = w.iter().zip(&name).enumerate();
            pairs.all(|(i, ((said, _), wanted))| {
                said == wanted
                    || (i + 1 == name.len() && is_last(said, wanted))
                    || (wanted.contains(joins_words) && said.contains(wanted))
            })
        })
    };
    let is_plural = |said: &str, wanted: &str| {
        said.strip_prefix(wanted)
            .is_some_and(|rest| matches!(rest, "s" | "es" | "n" | "en" | "e" | "er"))
    };
    find(&|_, _| false).or_else(|| find(&is_plural))
}

/// How many things of this name a number asks for, as in "two entries called Tennis". In "3 things: eggs, milk and bread" it
/// counts all of them together, and each is wanted once.
fn number_of(request: &str, name: &str) -> Option<u32> {
    const NUMBERS: &[(&str, &str)] = &[
        ("2", "two zwei dos deux due dois duas"),
        ("3", "three drei tres trois tre"),
        ("4", "four vier cuatro quatre quattro quatro"),
        ("5", "five funf cinco cinq cinque"),
        ("6", "six sechs seis sei"),
    ];
    /// A number stands before the kind of thing, and its name comes soon after.
    const BEFORE: usize = 6;
    const NAMES: &str = "called named titled each namens genannt jeweils llamado llamada llamados llamadas appele appelee \
nomme chiamato chiamata chamado chamada";
    let mut words = words_of(request);
    let at = place_of(&words, name)?;
    for (w, _) in &mut words[..at] {
        // "Due tomorrow" is no Italian.
        let is_word = w == "due" && crate::verify::is_english(request);
        let digit = NUMBERS
            .iter()
            .find(|(_, all)| !is_word && all.split(' ').any(|n| n == w));
        if let Some((digit, _)) = digit {
            *w = digit.to_string();
        }
    }
    let text = |from: usize, to: usize| -> String {
        let some = words[from..to.min(words.len())].iter();
        some.map(|(w, _)| w.as_str()).collect::<Vec<_>>().join(" ")
    };
    let counts = |i: &usize| {
        let number = words[*i].0.parse().ok().filter(|n| *n > 1)?;
        let near = amounts(&text(i.saturating_sub(1), i + 2));
        near.contains(&number).then_some((*i, number))
    };
    let (from, number) = (at.saturating_sub(BEFORE)..at)
        .rev()
        .find_map(|i| counts(&i))?;
    // Another thing begins here, and not only more about the one before.
    let is_next = |i: &usize| {
        let (word, gap) = &words[*i];
        let names_them = matches!(word.as_str(), "call" | "name")
            && matches!(text(i + 1, i + 2).as_str(), "them" | "it" | "both");
        *gap != Gap::None
            && !names_them
            && !NAMES.split_whitespace().any(|n| n == word)
            && !goes_on(&text(*i, i + 3))
    };
    let Some(first) = (from + 1..=at).find(is_next) else {
        return Some(number);
    };
    let ends = |i: &usize| words[*i].1 == Gap::End;
    let end = (first + 1..words.len()).find(ends).unwrap_or(words.len());
    let is_list = words[first].1 != Gap::Comma || (first + 1..end).any(|i| is_next(&i));
    (!is_list).then_some(number)
}

/// Whether a name that Tip is about to write down is only the word that the person had for something they did not know,
/// as "something" in "put down what Lee asked me to bring". Then it still has to be read where Lee has said it. Not if the
/// person has said that the name is just this.
pub fn is_unread(text: &str, request: &str) -> bool {
    const VAGUE: &str = "something someone somebody somewhere whatever etwas irgendwas jemand algo alguien \
quelqu qualcosa qualcuno alguem";
    const WITHIN: &[&str] = &[
        "何か",
        "誰か",
        "某",
        "什么",
        "甚麼",
        "משהו",
        "מישהו",
        "شيء ما",
        "شخص ما",
    ];
    /// Somebody else has said it, and it stands where they did.
    const SAID: &str = "text texted message messages messaged wrote written mail mailed email emailed chat sent \
said told asked wants wanted schrieb geschrieben nachricht gesagt gemailt escribio mensaje correo dijo pidio \
ecrit dit demande scritto messaggio detto chiesto escreveu mensagem disse pediu";
    const SAID_WITHIN: &[&str] = &[
        "メッセージ",
        "メール",
        "言っ",
        "短信",
        "消息",
        "邮件",
        "郵件",
        "כתב",
        "הודעה",
        "אמר",
        "كتب",
        "رسالة",
        "قال",
    ];
    let (wrote, said) = (normalise(text), normalise(request));
    let is_vague = wrote.split(' ').any(|w| VAGUE.split(' ').any(|v| v == w))
        || WITHIN.iter().any(|w| text.contains(w));
    let is_given = given_names(request).iter().any(|name| name.is(text));
    let was_told = said
        .split(' ')
        .any(|w| SAID.split_whitespace().any(|s| s == w))
        || SAID_WITHIN.iter().any(|w| request.contains(w));
    is_vague && was_told && !is_given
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

/// Whether somebody wants to have something before them, as in "open my downloads" or "take me to the calendar". Not if a
/// thing is to be made to show something, which changes it.
pub fn asks_to_look(words: &str) -> bool {
    const LOOKS: &str = "open opens show see look view go goto take bring switch find display read play tab window next previous \
back scroll pull check watch jump where front launch start offne offnen aufmachen zeig zeige zeigen geh gehe wechsel wechsle finde finden anzeigen \
spiel spiele lies lesen schau suche abre abrir abreme muestra muestrame mostrar ver ve ir cambia encuentra busca buscar lee leer \
ouvre ouvrir montre montrer affiche afficher voir va aller trouve trouver lis lire apri aprire mostra mostrami mostrare vai vedi vedere \
trova trovare leggi leggere mostre abra encontre encontrar leia starte starten lance lancer demarre lanza inicia avvia avviare";
    /// Whoever needs what they have wants it before them.
    const NEEDS: &[&str] = &[
        "i need my",
        "i need the",
        "i want my",
        "i want the",
        "ich brauche",
        "necesito mi",
        "necesito el",
        "necesito la",
        "j ai besoin",
        "mi serve",
        "preciso do",
        "preciso da",
    ];
    const WITHIN: &[&str] = &[
        "開い",
        "開け",
        "開く",
        "見せ",
        "見て",
        "表示",
        "探し",
        "打开",
        "打開",
        "显示",
        "顯示",
        "看",
        "找",
        "פתח",
        "הראה",
        "תראה",
        "הצג",
        "מצא",
        "עבור ל",
        "افتح",
        "أظهر",
        "اعرض",
        "اذهب",
        "ابحث",
    ];
    const MAKES: &str = "make set mach stell stelle haz fais fai faz";
    let normal = normalise(words);
    let has = |list: &str| {
        normal
            .split(' ')
            .any(|w| list.split_whitespace().any(|l| l == w))
    };
    let needs = NEEDS.iter().any(|n| normal.starts_with(n));
    !has(MAKES) && (has(LOOKS) || needs || WITHIN.iter().any(|w| words.contains(w)))
}

/// Whether somebody wants a search and what it brings up.
pub fn asks_to_search(words: &str) -> bool {
    begins_or_holds(
        words,
        "search filter google suche busca cherch recherch cerca procur pesquis",
        "検索 探 搜 查 חפש ابحث",
    )
}

/// Where a part of a sentence ends.
const ENDS: [char; 8] = [',', '.', ';', '?', '!', '،', '。', '？'];

/// Said before a question, or as a part of it.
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

fn without_lead(normal: &str) -> &str {
    let mut rest = normal;
    while let Some(next) = TELL
        .iter()
        .find_map(|t| rest.strip_prefix(t)?.strip_prefix(' '))
    {
        rest = next;
    }
    rest
}

/// Whether a question wants a name, a day or a place, and not a yes or a no. Then the answer has to say more than the
/// question did.
pub fn asks_which(words: &str) -> bool {
    /// Without the German "was", which is an English word as well.
    const WHICH: &str = "what whats which who whos whose where when welche welcher welches wer wann wo que cual cuales quien \
donde cuando quel quelle quels quelles qui ou quand quale quali chi dove quando qual quais quem onde \
מה מתי איפה מי איזה איזו ما ماذا متى أين اين من";
    const WITHIN: &[&str] = &[
        "何時",
        "いつ",
        "どこ",
        "誰",
        "何です",
        "何が",
        "什么",
        "什麼",
        "哪",
        "谁",
        "几点",
        "幾點",
    ];
    let begins = |clause: &str| {
        let normal = normalise(clause);
        let first = without_lead(&normal).split(' ').next().unwrap_or_default();
        WHICH.split_whitespace().any(|w| w == first)
    };
    words.split(ENDS).any(begins) || WITHIN.iter().any(|w| words.contains(w))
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
        "من", "كم", "هل",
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
        "قل لي",
        "أخبرني",
    ];
    if policy::asks_for_a_change(words)
        || policy::asks_to_reach_others(words)
        || asks_to_move(words)
    {
        return false;
    }
    let begins = |clause: &str| {
        let normal = normalise(clause);
        let rest = without_lead(&normal);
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
    const OPENS: &str = "open show go switch bring launch start play offne oeffne zeig abre abra muestra ouvre \
montre apri mostra";
    const SOFTLY: &str = "just please then can could would you and so now";
    const IF: &str = "if wenn falls si se";
    let is_soft = |w: &str| SOFTLY.split(' ').any(|s| s == w);
    let is_order = |clause: &str| {
        let normal = normalise(clause);
        let first = normal.split(' ').find(|w| !is_soft(w));
        first.is_some_and(|f| OPENS.split(' ').any(|o| o == f))
    };
    if words.split(ENDS).any(is_order) {
        return false;
    }
    /// These ask how something is done, or for it to be done.
    const WAYS: &[&str] = &[
        "how do",
        "how can",
        "how could",
        "how to",
        "how would",
        "how should",
        "wie",
        "is it possible to",
        "is there a way to",
        "are you able to",
        "do you mind",
    ];
    const THEN: &[&str] = &[
        " and ", " then ", " und ", " dann ", " y ", " luego ", " et ", " puis ", " e ", " poi ",
    ];
    let sets = |text: &str| asks_to_set(text) || asks_to_select(text);
    // "Mark" and "activities" are no orders in a question. What follows it can be one, as in "and select it".
    let is_wish = |clause: &str| {
        /// "Without changing anything" rules it out from the start, while "if not, turn it on" does not.
        const NOT: &str = "without don dont ohne sin sans senza sem";
        let normal = normalise(clause);
        let first = normal.split(' ').find(|w| !is_soft(w)).unwrap_or_default();
        let is_ruled_out =
            first == "do" && normal.contains("do not ") || NOT.split(' ').any(|n| n == first);
        if !sets(clause) || is_ruled_out && policy::rules_something_out(clause) {
            return false;
        }
        let normal = normalise(clause);
        let rest = without_lead(&normal);
        let is_way = WAYS.iter().any(|w| rest.starts_with(&format!("{w} ")));
        if is_way || clause.contains(joins_words) || !begins(clause) {
            return true;
        }
        let mut parts = vec![clause];
        for then in THEN {
            parts = parts.iter().flat_map(|p| p.split(then)).collect();
        }
        let begins_with_it = |part: &&str| {
            let first = part.split_whitespace().find(|w| !is_soft(&normalise(w)));
            // "And if not, turn it on" has its order further on.
            if first.is_some_and(|w| IF.split(' ').any(|i| i == normalise(w))) {
                return sets(part);
            }
            // Somebody who is called Mark is written with a capital letter.
            first.is_some_and(|w| !w.starts_with(char::is_uppercase) && sets(w))
        };
        parts[1..].iter().any(begins_with_it)
    };
    if words.split(ENDS).any(is_wish) {
        return false;
    }
    /// "Tell me the chip and the version" names what they want to hear, without a word that begins a question.
    const TOLD: &[&str] = &[
        "tell me",
        "let me know",
        "sag mir",
        "dime",
        "dis moi",
        "dimmi",
        "diz me",
    ];
    /// "Tell me once it is done" is about a moment, and not about something to read.
    const MOMENT: &str = "when whenever once if as after until wenn sobald ob falls cuando si quand lorsque quando se";
    let wants_to_hear = |clause: &str| {
        let normal = format!(" {} ", normalise(clause));
        TOLD.iter().any(|t| {
            let rest = normal
                .split_once(&format!(" {t} "))
                .map(|(_, rest)| rest.trim());
            rest.is_some_and(|rest| {
                let first = rest.split(' ').next().unwrap_or_default();
                !MOMENT.split(' ').any(|m| m == first) && (!rest.is_empty() || asks_to_look(words))
            })
        })
    };
    words.split(ENDS).any(begins)
        || WITHIN.iter().chain(TELL_WITHIN).any(|w| words.contains(w))
        || (!policy::asks_to_create(words) && words.split(ENDS).any(wants_to_hear))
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

/// A name as the person said it, if all that is missing are the small words between the others: "Return library books" for
/// "return the library books". `None` if nothing is missing.
pub fn in_full(name: &str, request: &str) -> Option<String> {
    const SMALL: &str = "the a an der die das den dem ein eine einen el la los las un una le les une il lo gli os as um uma";
    let plain = |w: &str| normalise(w);
    let is_small = |w: &str| SMALL.split(' ').any(|s| s == plain(w));
    let ends = |w: &str| w.ends_with([',', '.', ';', ':', '!', '?']);
    let wrote: Vec<&str> = name.split_whitespace().collect();
    let said: Vec<&str> = request.split_whitespace().collect();
    if name.contains('\n') || wrote.len() < 2 || wrote.iter().any(|w| plain(w).is_empty()) {
        return None;
    }
    (0..said.len()).find_map(|from| {
        let (mut out, mut at) = (Vec::new(), from);
        for w in &wrote {
            while at < said.len() && plain(said[at]) != plain(w) {
                let goes_on = !out.is_empty() && !ends(said[at - 1]) && is_small(said[at]);
                if !goes_on {
                    return None;
                }
                out.push(said[at]);
                at += 1;
            }
            // The words of a name stand in one piece.
            if at >= said.len() || (!out.is_empty() && ends(said[at - 1])) {
                return None;
            }
            out.push(w);
            at += 1;
        }
        (out.len() > wrote.len()).then(|| out.join(" "))
    })
}

/// The part of a name that the person said, if words were added behind it that they never spoke, as in "Lee arrives Harbour
/// Central" for "Lee arrives". `None` if they said all of it, or only its first word, which can be an accident.
pub fn longer_than_said(name: &str, request: &str) -> Option<String> {
    const SHORTEST: usize = 2;
    let words: Vec<&str> = name.split_whitespace().collect();
    let said = format!(" {} ", normalise(request));
    let is_said = |n: usize| said.contains(&format!(" {} ", normalise(&words[..n].join(" "))));
    let most = (SHORTEST..=words.len()).rev().find(|n| is_said(*n))?;
    let more = telling(&words[most..].join(" "));
    let asked = telling(request);
    let is_added = !more.is_empty() && !more.iter().any(|w| asked.iter().any(|a| same(a, w)));
    is_added.then(|| words[..most].join(" "))
}

/// Whether a name was given to a place for things, such as a list or a folder, and not to a thing. Says which kind.
pub fn is_name_of_a_place(name: &str, request: &str) -> Option<&'static str> {
    const PLACES: &[&str] = &[
        "list", "folder", "album", "playlist", "notebook", "liste", "ordner", "lista", "carpeta",
        "dossier", "cartella", "pasta",
    ];
    /// These may stand between the kind and the name.
    const LINKS: &str = "called named titled call name it the in my title reminders notes finder photos music namens genannt \
nenn sie ihn llamada llamado llamala appelee appele appelle la le chiamata chiamala chiamato chamada chamado";
    let (said, name) = (normalise(request), normalise(name));
    if name.is_empty() || !policy::asks_to_create(request) {
        return None;
    }
    said.match_indices(&name).find_map(|(at, _)| {
        let is_link = |w: &&str| LINKS.split_whitespace().any(|l| l == *w);
        let last = said[..at].split_whitespace().rev().find(|w| !is_link(w))?;
        PLACES.iter().find(|p| **p == last).copied()
    })
}

/// Whether a button only puts a mark on something, such as a flag or a star, and nobody has spoken of that.
pub fn is_unasked_mark(label: &str, request: &str) -> bool {
    const MARKS: &[(&str, &str)] = &[
        (
            "flag",
            "flag flagged important follow mark markier marca marque",
        ),
        ("star", "star starred important favorite favourite mark"),
        ("pin", "pin pinned top fix"),
        ("like", "like heart love react"),
        ("favorite", "favorite favourite star like heart"),
        ("favourite", "favorite favourite star like heart"),
        ("archive", "archive archived away clean clear"),
        ("mark as unread", "unread later"),
        ("mark as read", "read seen"),
        ("move to junk", "junk spam"),
        ("junk", "junk spam"),
        ("report spam", "junk spam"),
        ("snooze", "snooze later"),
        ("markieren", "markier markiere markieren wichtig"),
        ("archivieren", "archiv archiviere archivieren"),
        ("archivar", "archiva archivar"),
        ("archiver", "archive archiver"),
    ];
    let label = normalise(label);
    let Some((_, words)) = MARKS.iter().find(|(mark, _)| *mark == label) else {
        return false;
    };
    // In another language, nobody here knows whether they spoke of it.
    let request = normalise(request);
    let is_said = |w: &str| words.split(' ').any(|o| same(o, w));
    crate::verify::is_english(&request) && !request.split(' ').any(is_said)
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
    const VERBS: &str = "circle encircle number point kreise nummeriere entoure numerote rodea numera cerchia \
circule numere";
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
    const LEADS: &str = "please ok okay so hey tip um uh can could would you bitte kannst du puedes por favor \
peux tu puoi pode";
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
    fn a_name_with_words_that_nobody_said_is_too_long() {
        let request = "add Lee arrives to my calendar on Friday, with the station as its place";
        let is = |name: &str| longer_than_said(name, request);
        assert_eq!(
            is("Lee arrives Harbour Central").as_deref(),
            Some("Lee arrives")
        );
        assert_eq!(is("Lee arrives"), None);
        assert_eq!(is("Lee arrives Friday"), None, "they said that");
        assert_eq!(
            is("Tennis Harbour Central"),
            None,
            "nobody knows where this is from"
        );
    }

    #[test]
    fn a_list_is_told_from_what_is_on_it() {
        for (name, request, kind) in [
            (
                "Garden",
                "make a new list called Garden with two entries",
                Some("list"),
            ),
            (
                "Garden",
                "make me a list in reminders, call it Garden",
                Some("list"),
            ),
            (
                "Garden",
                "create a folder, Garden, in my documents",
                Some("folder"),
            ),
            ("Rake", "make a list called Garden and put Rake on it", None),
            ("Rake", "make a list with Rake and Spade", None),
            ("Rake", "add Rake to the Garden list", None),
        ] {
            assert_eq!(is_name_of_a_place(name, request), kind, "{request}");
        }
    }

    #[test]
    fn a_mark_that_nobody_wanted_is_known() {
        assert!(is_unasked_mark("Flag", "save the bill that Lee mailed me"));
        assert!(!is_unasked_mark("Flag", "flag the mail from Lee"));
        assert!(!is_unasked_mark(
            "Flag",
            "mark the mail from Lee as important"
        ));
        assert!(!is_unasked_mark("Reply", "save the bill"));
    }

    #[test]
    fn a_name_keeps_the_small_words_that_they_said() {
        let request = "remind me to return the library books, the blue ones, and call Lee";
        assert_eq!(
            in_full("Return library books", request).as_deref(),
            Some("Return the library books")
        );
        assert_eq!(in_full("Return the library books", request), None);
        assert_eq!(
            in_full("library books blue ones", request),
            None,
            "that is not one piece"
        );
        assert_eq!(
            in_full("Return books", request),
            None,
            "somebody has left out more than that on purpose"
        );
        assert_eq!(in_full("Call Lee", request), None);
    }

    #[test]
    fn whoever_wants_things_gone_says_so_in_many_words() {
        for words in [
            "clear my reading list",
            "throw out the drafts",
            "get rid of the old scans",
            "call off everything tomorrow",
            "räum meinen Schreibtisch auf",
            "vacía la cesta",
            "swap the lamp for a bigger one",
        ] {
            assert!(wants_things_gone(words), "{words}");
        }
        for words in [
            "add Tennis to the Sport list",
            "move lunch to one",
            "book the hall",
        ] {
            assert!(!wants_things_gone(words), "{words}");
        }
    }

    #[test]
    fn one_thing_is_wanted_unless_the_words_speak_of_more() {
        use Wanted::*;
        for (words, wants) in [
            ("add Tennis to the Sport list", One),
            ("add Tennis at 12 for 30 minutes", One),
            ("make a list called Tennis with a line for each player", One),
            ("add Tennis, call it Tennis", One),
            ("add two entries called Tennis", Exactly(2)),
            ("add 3 matches called Tennis", Exactly(3)),
            ("drei Termine namens Tennis", Exactly(3)),
            ("add Tennis twice", Several),
            ("put Tennis on both lists", Several),
            ("add Tennis every Tuesday", Several),
            ("add Tennis on Monday and on Thursday", Several),
            ("add Tennis at 8:00 and at 20:00", Several),
            ("Tennis um 8 und um 20 Uhr", Several),
            ("move lunch to 13:00 and add Tennis at 18:00", One),
            ("add Tennis from 18:00 to 19:30, and 2 lamps", One),
            ("On Monday and Thursday add Tennis", Several),
            ("On Monday and on Thursday, add Tennis and golf", Several),
            ("add Tennis and golf on Monday and Thursday", Several),
            ("add Tennis on Monday, and the same on Thursday", Several),
            ("add Tennis on Monday and golf on Thursday", One),
            ("add Tennis on 1/3/2027 and 5/3/2027", Several),
            ("add Tennis on 1.3.2027, 5.3.2027", Several),
            ("add Tennis on 1.3.2027 and golf on 5.3.2027", One),
            ("golf at 8:00, Tennis at 9:30 and lunch at 13:00", One),
            ("add two entries, called Tennis", Exactly(2)),
            ("add two entries and call them Tennis", Exactly(2)),
            ("add two reminders: Tennis", Exactly(2)),
            ("add 2 lamps, a chair and Tennis", One),
            ("add 2 lamps and Tennis", One),
            ("add 3 table tennismatches", One),
            ("add a reminder due tomorrow called Tennis", One),
        ] {
            assert_eq!(wanted(words, "Tennis"), wants, "{words}");
        }
    }

    /// These are the requests in which something is made twice.
    #[test]
    fn a_number_before_a_list_counts_all_of_it_together() {
        use Wanted::*;
        let list = "Add 3 things to my list: eggs, milk and bread";
        let two = "Add two reminders: call mum and buy milk";
        let days = "Dentist on Monday and gym on Thursday";
        for (words, name) in [
            (list, "Eggs"),
            (list, "Milk"),
            (list, "Bread"),
            (two, "Call mum"),
            (two, "Buy milk"),
            (days, "Dentist"),
            (days, "Gym"),
        ] {
            assert_eq!(wanted(words, name), One, "{name} in {words}");
        }
        assert_eq!(wanted("add 2 lamps and a chair", "Lamp"), Exactly(2));
    }

    #[test]
    fn a_word_for_what_nobody_has_read_is_no_name() {
        let told = "Lee texted me that I should buy something, put that on my list";
        assert!(is_unread("Buy something", told));
        assert!(!is_unread("Buy a lamp", told));
        assert!(!is_unread(
            "Buy something for Lee",
            "remind me to buy something for Lee"
        ));
        assert!(is_unread(
            "Etwas mitbringen",
            "Lee hat geschrieben, dass ich etwas mitbringen soll"
        ));
    }

    #[test]
    fn whoever_wants_to_see_something_wants_no_change() {
        for words in [
            "open my downloads",
            "take me to the calendar",
            "zeig mir die Notizen",
            "פתח את היומן",
            "launch the calculator",
            "I need my calendar",
        ] {
            assert!(asks_to_look(words), "{words}");
        }
        for words in [
            "mach es lauter",
            "תזיז את הפגישה",
            "rename the scan",
            "the list needs tape",
            "make it show the hour",
        ] {
            assert!(!asks_to_look(words), "{words}");
        }
    }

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
            "what is Anderson's number?",
            "what activities are on Saturday?",
            "what has changed in the budget?",
            "when is my meeting with Mark?",
            "when is my meeting with Anna and Mark tomorrow",
            "when is the marketing meeting",
            "who always comes late",
            "when do I pick up the kids",
            "Without changing anything, look in System Settings under General and About for the chip and the macOS version, then under Displays for the name of the display. Tell me all four.",
            "tell me the chip and the macOS version",
            "look up my IP address and tell me",
            "find the total of the October invoice and tell me",
            "Without changing anything, tell me which display is connected",
            "don't change anything, just tell me the name of the network",
            "sag mir die Version von macOS",
            "dime la versión de macOS",
            "dis-moi le nom de l'écran",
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
            "which one is the cheapest and select it",
            "which one is the cheapest, then please mark it",
            "welcher ist der günstigste und wähle ihn aus",
            "is Bluetooth on? Turn it on",
            "is Bluetooth on and if not turn it on",
            "how do I turn on Bluetooth",
            "is it possible to switch off the light",
            "is there a way to turn on dark mode",
            "Mark, select all of it",
            "make a note called Rent and tell me its title",
            "tell me when the download is done",
            "tell me once it has arrived",
            "book the table and let me know",
            "sag mir Bescheid, wenn der Download fertig ist",
            "without closing the window, turn on Bluetooth and tell me",
        ] {
            assert!(!asks_to_know(words), "{words}");
        }
        for words in [
            "what day is it",
            "tell me who wrote",
            "wann ist der Termin",
            "מתי הפגישה",
        ] {
            assert!(asks_which(words), "{words}");
        }
        for words in [
            "is it on Friday?",
            "did Sam reply",
            "how much is it",
            "was he there",
        ] {
            assert!(!asks_which(words), "{words}");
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
