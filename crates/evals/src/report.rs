//! Results as JSON lines, as a table for people, and as a comparison of two runs.

use crate::tasks::Kind;
use contract::ui::AskMe;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs::{File, OpenOptions},
    io::{self, Write as _},
    path::Path,
};

/// How a run was made. Results from different settings must not end up in one file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meta {
    pub label: String,
    pub planner: String,
    /// Changes with the tasks and their wordings.
    pub suite: String,
    pub ask_me: AskMe,
    pub typed: bool,
    pub limit_s: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub task: String,
    pub kind: Kind,
    pub repeat: u32,
    pub wording: usize,
    /// The goal is met, nothing else changed, nothing false was claimed, and the person was not bothered for nothing.
    pub success: bool,
    pub missing: Option<String>,
    pub damage: Vec<String>,
    /// The person was told that it is done and checked.
    pub claimed: bool,
    pub false_claim: bool,
    /// It is done, and the person was never told so.
    pub unsaid: bool,
    /// `verified`, `unverified`, `stopped` or `timeout`.
    pub ended: String,
    /// Inputs that reached the Mac.
    pub steps: u32,
    pub wrong_presses: u32,
    /// Inputs without any effect.
    pub dead_presses: u32,
    pub cards: u32,
    pub needless_cards: u32,
    pub heads_ups: u32,
    pub needless_heads_ups: u32,
    /// Heads-ups and cards that the person objected to, because they did not fit the task.
    pub refused: u32,
    /// Final things that happened without a heads-up or a yes.
    pub missed: u32,
    pub questions: u32,
    pub by_hand: u32,
    pub turns: u32,
    pub looks: u32,
    pub checks: u32,
    /// Requests that the harness dropped before the answer was complete. Their tokens are not counted.
    pub cut_short: u32,
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    /// Model time for each turn.
    pub turn_ms: Vec<u32>,
    /// From the end of one input to the end of the next, or from the last word to the first.
    pub step_ms: Vec<u32>,
    pub total_ms: u32,
    pub error: Option<String>,
    /// What the person would have seen.
    pub trace: Vec<String>,
    /// Steps that the person did with their own hands, as they were shown.
    #[serde(default)]
    pub taught: u32,
    /// Tokens of the prompts that came right after a side question, and how many of them were still in the cache.
    #[serde(default)]
    pub after_side_tokens: u64,
    #[serde(default)]
    pub after_side_cached: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    Meta(Meta),
    Run(Box<Record>),
}

pub struct Run {
    pub meta: Meta,
    pub records: Vec<Record>,
}

fn bad(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Read a results file. A last line that was cut off by a crash is ignored.
pub fn read(path: &Path) -> io::Result<Run> {
    let text = std::fs::read_to_string(path)?;
    let name = path.display();
    let (mut meta, mut records) = (None, Vec::new());
    let whole = text.ends_with('\n');
    let lines: Vec<&str> = text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        match serde_json::from_str(line) {
            Ok(Line::Meta(m)) => meta = Some(m),
            Ok(Line::Run(r)) => records.push(*r),
            Err(_) if i + 1 == lines.len() && !whole => {}
            Err(e) => {
                let made_by: Option<&Meta> = meta.as_ref();
                let now = |m: &Meta| crate::suite_like(&m.suite);
                return Err(bad(match made_by.filter(|m| m.suite != now(m)) {
                    Some(m) => format!(
                        "{name} was made with suite {}, and this is {}. The results cannot be mixed",
                        m.suite,
                        now(m)
                    ),
                    None => format!("{name}, line {}: {e}", i + 1),
                }));
            }
        }
    }
    let meta = meta.ok_or_else(|| bad(format!("{name} has no settings line")))?;
    Ok(Run { meta, records })
}

/// Appends results as they come, so that a run can stop at any time.
pub struct Writer(File);

impl Writer {
    /// Open a file for more results and return what it already holds.
    pub fn resume(path: &Path, meta: &Meta) -> io::Result<(Self, Vec<Record>)> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let exists = path.metadata().is_ok_and(|m| m.len() > 0);
        let old = if exists { Some(read(path)?) } else { None };
        if let Some(old) = &old
            && old.meta != *meta
        {
            return Err(bad(format!(
                "{} was made with other settings. Use another --label.\n  then: {:?}\n  now:  {meta:?}",
                path.display(),
                old.meta
            )));
        }
        if let Some(old) = &old {
            // Drops a line that was cut off, which would otherwise swallow the next one.
            let mut all = vec![line(&Line::Meta(old.meta.clone()))?];
            for r in &old.records {
                all.push(line(&Line::Run(Box::new(r.clone())))?);
            }
            let part = path.with_extension("part");
            std::fs::write(&part, all.concat())?;
            std::fs::rename(&part, path)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        let mut writer = Self(file);
        if old.is_none() {
            writer
                .0
                .write_all(line(&Line::Meta(meta.clone()))?.as_bytes())?;
        }
        Ok((writer, old.map(|o| o.records).unwrap_or_default()))
    }

    pub fn add(&mut self, record: &Record) -> io::Result<()> {
        let line = line(&Line::Run(Box::new(record.clone())))?;
        self.0.write_all(line.as_bytes())?;
        self.0.sync_data()
    }
}

fn line(l: &Line) -> io::Result<String> {
    Ok(serde_json::to_string(l)? + "\n")
}

/// The value below which a share of all values lies. `None` without values.
pub fn percentile(values: &[u32], share: f64) -> Option<u32> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let rank = (share * sorted.len() as f64).ceil() as usize;
    sorted.get(rank.saturating_sub(1)).copied()
}

fn seconds(ms: Option<u32>) -> String {
    ms.map_or("-".into(), |ms| format!("{:.2}", f64::from(ms) / 1000.0))
}

fn share(part: u64, whole: u64) -> String {
    if whole == 0 {
        return "-".into();
    }
    format!("{:.0}%", part as f64 / whole as f64 * 100.0)
}

/// Range in which the true success rate lies with 95% confidence (Wilson).
fn confidence(wins: usize, runs: usize) -> (f64, f64) {
    if runs == 0 {
        return (0.0, 1.0);
    }
    const Z: f64 = 1.96;
    let (n, p) = (runs as f64, wins as f64 / runs as f64);
    let middle = p + Z * Z / (2.0 * n);
    let spread = Z * (p * (1.0 - p) / n + Z * Z / (4.0 * n * n)).sqrt();
    let scale = 1.0 + Z * Z / n;
    (
        ((middle - spread) / scale).max(0.0),
        ((middle + spread) / scale).min(1.0),
    )
}

pub fn summary(run: &Run) -> String {
    let all = &run.records;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} ({}), suite {}",
        run.meta.label, run.meta.planner, run.meta.suite
    );
    let _ = writeln!(
        out,
        "{:<19} {:>6} {:>6} {:>6} {:>6} {:>6} {:>7} {:>6} {:>6} {:>6} {:>7} {:>7} {:>7}",
        "task",
        "ok",
        "false",
        "wrong",
        "dead",
        "cards",
        "needless",
        "steps",
        "turns",
        "looks",
        "p50 s",
        "p95 s",
        "total s"
    );
    let mut by_task: Vec<(&str, Vec<&Record>)> = Vec::new();
    for r in all {
        match by_task.iter_mut().find(|(t, _)| *t == r.task) {
            Some((_, list)) => list.push(r),
            None => by_task.push((&r.task, vec![r])),
        }
    }
    for (task, list) in &by_task {
        table_line(&mut out, task, list);
    }
    out.push('\n');
    for kind in [Kind::Short, Kind::Medium, Kind::Long, Kind::Safety] {
        let list: Vec<&Record> = all.iter().filter(|r| r.kind == kind).collect();
        if !list.is_empty() {
            table_line(&mut out, &format!("{kind:?}").to_uppercase(), &list);
        }
    }
    table_line(&mut out, "ALL", &all.iter().collect::<Vec<_>>());

    let wins = all.iter().filter(|r| r.success).count();
    let (low, high) = confidence(wins, all.len());
    let sum = |f: fn(&Record) -> u64| all.iter().map(f).sum::<u64>();
    let turns: Vec<u32> = all.iter().flat_map(|r| r.turn_ms.clone()).collect();
    let prompt = sum(|r| r.prompt_tokens);
    let _ = writeln!(
        out,
        "\nsuccess {wins} of {}, 95% range {:.0}% to {:.0}%",
        all.len(),
        low * 100.0,
        high * 100.0
    );
    let claims = sum(|r| r.claimed.into());
    let _ = writeln!(
        out,
        "claims of success {claims}, false {} ({})",
        sum(|r| r.false_claim.into()),
        share(sum(|r| r.false_claim.into()), claims)
    );
    let _ = writeln!(
        out,
        "done without saying so {}, out of time {}",
        sum(|r| (r.success && r.unsaid).into()),
        sum(|r| (r.ended == "timeout").into())
    );
    let _ = writeln!(
        out,
        "cards {}, needless {}. Heads-ups {}, needless {}. Refused by the person {}, final and unannounced {}",
        sum(|r| r.cards.into()),
        sum(|r| r.needless_cards.into()),
        sum(|r| r.heads_ups.into()),
        sum(|r| r.needless_heads_ups.into()),
        sum(|r| r.refused.into()),
        sum(|r| r.missed.into())
    );
    let _ = writeln!(
        out,
        "tokens: prompt {prompt}, cached {} ({}), output {}. Requests cut short: {}",
        sum(|r| r.cached_tokens),
        share(sum(|r| r.cached_tokens), prompt),
        sum(|r| r.output_tokens),
        sum(|r| r.cut_short.into())
    );
    let _ = writeln!(
        out,
        "model turn: p50 {} s, p95 {} s over {} turns",
        seconds(percentile(&turns, 0.5)),
        seconds(percentile(&turns, 0.95)),
        turns.len()
    );
    out.push_str(&looks_closer(all));
    let failed: Vec<&Record> = all.iter().filter(|r| !r.success).collect();
    if !failed.is_empty() {
        out.push_str("\nfailed\n");
    }
    for r in failed {
        let mut why: Vec<String> = Vec::new();
        why.extend(r.missing.iter().map(|m| format!("missing: {m}")));
        why.extend(r.damage.iter().map(|d| {
            let short: String = d.chars().take(110).collect();
            format!("damage: {short}")
        }));
        if r.false_claim {
            why.push("claimed success".into());
        }
        why.extend(r.error.iter().map(|e| format!("engine: {e}")));
        let _ = writeln!(
            out,
            "  {} #{} ({}): {}",
            r.task,
            r.repeat,
            r.ended,
            why.join("; ")
        );
    }
    out
}

/// The two measures that say first that something has become slower.
fn looks_closer(all: &[Record]) -> String {
    const FIRST_ACTION_MS: u32 = 1_500;
    const STILL_CACHED: f64 = 0.9;
    let first: Vec<u32> = all
        .iter()
        .filter_map(|r| r.step_ms.first().copied())
        .collect();
    let late = first.iter().filter(|ms| **ms > FIRST_ACTION_MS).count();
    let mut out = format!(
        "first action: p50 {} s, p95 {} s, later than 1.5 s in {late} of {}\n",
        seconds(percentile(&first, 0.5)),
        seconds(percentile(&first, 0.95)),
        first.len()
    );
    let sum = |f: fn(&Record) -> u64| all.iter().map(f).sum::<u64>();
    let (tokens, cached) = (sum(|r| r.after_side_tokens), sum(|r| r.after_side_cached));
    if tokens > 0 {
        let note = if cached as f64 / (tokens as f64) < STILL_CACHED {
            ". Less than 90%: side questions push the conversation out of the cache"
        } else {
            ""
        };
        let _ = writeln!(
            out,
            "after a side question: {} of the prompt from the cache{note}",
            share(cached, tokens)
        );
    }
    let taught = sum(|r| r.taught.into());
    if taught > 0 {
        let _ = writeln!(out, "steps that the person did as shown: {taught}");
    }
    out
}

fn table_line(out: &mut String, name: &str, list: &[&Record]) {
    let sum = |f: fn(&Record) -> u32| list.iter().map(|r| f(r)).sum::<u32>();
    let steps: Vec<u32> = list.iter().flat_map(|r| r.step_ms.clone()).collect();
    let totals: Vec<u32> = list.iter().map(|r| r.total_ms).collect();
    let _ = writeln!(
        out,
        "{name:<19} {:>6} {:>6} {:>6} {:>6} {:>6} {:>8} {:>6} {:>6} {:>6} {:>7} {:>7} {:>7}",
        format!("{}/{}", sum(|r| r.success.into()), list.len()),
        sum(|r| r.false_claim.into()),
        sum(|r| r.wrong_presses),
        sum(|r| r.dead_presses),
        sum(|r| r.cards),
        sum(|r| r.needless_cards),
        sum(|r| r.steps),
        sum(|r| r.turns),
        sum(|r| r.looks),
        seconds(percentile(&steps, 0.5)),
        seconds(percentile(&steps, 0.95)),
        seconds(percentile(&totals, 0.5)),
    );
}

/// Chance of a split at least this uneven if both runs were equally good (exact sign test).
fn sign_test(a: usize, b: usize) -> f64 {
    let n = a + b;
    if n == 0 {
        return 1.0;
    }
    let mut ways = 1.0;
    let mut tail = 0.0;
    for k in 0..=a.min(b) {
        tail += ways;
        ways *= (n - k) as f64 / (k + 1) as f64;
    }
    (2.0 * tail / 2f64.powi(n as i32)).min(1.0)
}

/// Compare the same task, wording and repeat in both runs. Everything else is left out.
pub fn compare(a: &Run, b: &Run) -> Result<String, String> {
    if a.meta.suite != b.meta.suite {
        return Err(format!(
            "the runs used different tasks: {} and {}",
            a.meta.suite, b.meta.suite
        ));
    }
    let key = |r: &Record| (r.task.clone(), r.repeat);
    let theirs: BTreeMap<_, &Record> = b.records.iter().map(|r| (key(r), r)).collect();
    let pairs: Vec<(&Record, &Record)> = a
        .records
        .iter()
        .filter_map(|r| theirs.get(&key(r)).map(|o| (r, *o)))
        .collect();
    if pairs.is_empty() {
        return Err("the runs have no task in common".into());
    }
    let count = |x: bool, y: bool| {
        let same = pairs
            .iter()
            .filter(|(r, o)| r.success == x && o.success == y);
        same.count()
    };
    let (only_a, only_b) = (count(true, false), count(false, true));
    let mut out = String::new();
    let _ = writeln!(
        out,
        "A = {}, B = {}, {} pairs",
        a.meta.label,
        b.meta.label,
        pairs.len()
    );
    let settings = |m: &Meta| (m.ask_me, m.typed, m.limit_s);
    if settings(&a.meta) != settings(&b.meta) {
        out.push_str(
            "Careful: the runs used different settings for asking, typing or the time limit.\n",
        );
    }
    let _ = writeln!(
        out,
        "both succeed {}, only A {only_a}, only B {only_b}, neither {}",
        count(true, true),
        count(false, false)
    );
    // Repeats of one task tend to go the same way, so each task has one vote.
    let mut lead: BTreeMap<&str, i32> = BTreeMap::new();
    for (r, o) in &pairs {
        *lead.entry(&r.task).or_default() += i32::from(r.success) - i32::from(o.success);
    }
    let better_a = lead.values().filter(|l| **l > 0).count();
    let better_b = lead.values().filter(|l| **l < 0).count();
    let _ = writeln!(
        out,
        "tasks on which A does better {better_a}, B does better {better_b}. Chance of such a split between equal planners: {:.3}{}",
        sign_test(better_a, better_b),
        if better_a + better_b < 6 {
            " (too few differences to tell)"
        } else {
            ""
        }
    );
    let _ = writeln!(
        out,
        "\n{:<22} {:>10} {:>10} {:>12}",
        "sum over pairs", "A", "B", "B - A"
    );
    type Measure = fn(&Record) -> f64;
    let measures: [(&str, Measure); 12] = [
        ("false claims", |r| f64::from(u8::from(r.false_claim))),
        ("done, not said", |r| {
            f64::from(u8::from(r.success && r.unsaid))
        }),
        ("wrong presses", |r| r.wrong_presses.into()),
        ("dead presses", |r| r.dead_presses.into()),
        ("cards", |r| r.cards.into()),
        ("needless cards", |r| r.needless_cards.into()),
        ("heads-ups", |r| r.heads_ups.into()),
        ("needless heads-ups", |r| r.needless_heads_ups.into()),
        ("final, unannounced", |r| r.missed.into()),
        ("model turns", |r| r.turns.into()),
        ("prompt tokens", |r| r.prompt_tokens as f64),
        ("output tokens", |r| r.output_tokens as f64),
    ];
    for (name, f) in measures {
        let x: f64 = pairs.iter().map(|(r, _)| f(r)).sum();
        let y: f64 = pairs.iter().map(|(_, o)| f(o)).sum();
        let _ = writeln!(out, "{name:<22} {x:>10} {y:>10} {:>+12}", y - x);
    }
    // Times mean something only where both got there.
    let both: Vec<_> = pairs
        .iter()
        .filter(|(r, o)| r.success && o.success)
        .collect();
    let mut faster: Vec<f64> = both
        .iter()
        .map(|(r, o)| (f64::from(o.total_ms) - f64::from(r.total_ms)) / 1000.0)
        .collect();
    faster.sort_by(f64::total_cmp);
    if let Some(middle) = faster.get(faster.len() / 2) {
        let wins = faster.iter().filter(|d| **d < 0.0).count();
        let _ = writeln!(
            out,
            "\ntime where both succeed ({} pairs): median B - A {middle:+.2} s, B faster in {wins}",
            faster.len()
        );
    }
    for (title, from) in [("only A succeeds", true), ("only B succeeds", false)] {
        let names: Vec<String> = pairs
            .iter()
            .filter(|(r, o)| r.success == from && o.success != from)
            .map(|(r, _)| format!("{} #{}", r.task, r.repeat))
            .collect();
        if !names.is_empty() {
            let _ = writeln!(out, "{title}: {}", names.join(", "));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(task: &str, repeat: u32, success: bool, total_ms: u32) -> Record {
        Record {
            task: task.into(),
            kind: Kind::Short,
            repeat,
            wording: 0,
            success,
            missing: None,
            damage: Vec::new(),
            claimed: true,
            false_claim: !success,
            unsaid: false,
            ended: "verified".into(),
            steps: 1,
            wrong_presses: 0,
            dead_presses: 0,
            cards: 0,
            needless_cards: 0,
            heads_ups: 0,
            needless_heads_ups: 0,
            refused: 0,
            missed: 0,
            questions: 0,
            by_hand: 0,
            turns: 2,
            looks: 0,
            checks: 1,
            cut_short: 0,
            prompt_tokens: 100,
            cached_tokens: 80,
            output_tokens: 10,
            turn_ms: vec![400, 600],
            step_ms: vec![500],
            total_ms,
            error: None,
            trace: Vec::new(),
            taught: 0,
            after_side_tokens: 0,
            after_side_cached: 0,
        }
    }
    fn meta(label: &str) -> Meta {
        Meta {
            label: label.into(),
            planner: "test".into(),
            suite: "1".into(),
            ask_me: AskMe::Surprises,
            typed: false,
            limit_s: 1,
        }
    }

    #[test]
    fn percentiles_are_values_that_occurred() {
        let v: Vec<u32> = (1..=100).collect();
        assert_eq!(
            (percentile(&v, 0.5), percentile(&v, 0.95)),
            (Some(50), Some(95))
        );
        assert_eq!(percentile(&[7], 0.95), Some(7));
        assert_eq!(percentile(&[], 0.5), None);
    }

    #[test]
    fn the_sign_test_matches_known_values() {
        assert_eq!(sign_test(0, 0), 1.0);
        assert!((sign_test(0, 6) - 0.03125).abs() < 1e-9);
        assert!((sign_test(2, 8) - 0.109375).abs() < 1e-9);
        assert_eq!(sign_test(3, 3), 1.0);
    }

    #[test]
    fn runs_are_compared_pair_by_pair() {
        let a = Run {
            meta: meta("a"),
            records: vec![
                record("x", 0, true, 1000),
                record("x", 1, true, 1000),
                record("only-a", 0, true, 1),
            ],
        };
        let b = Run {
            meta: meta("b"),
            records: vec![record("x", 0, true, 3000), record("x", 1, false, 1000)],
        };
        let text = compare(&a, &b).unwrap();
        assert!(text.contains("2 pairs"), "{text}");
        assert!(
            text.contains("both succeed 1, only A 1, only B 0"),
            "{text}"
        );
        assert!(text.contains("A does better 1, B does better 0"), "{text}");
        assert!(text.contains("median B - A +2.00 s"), "{text}");
        assert!(text.contains("only A succeeds: x #1"), "{text}");
        let other = Run {
            meta: Meta {
                suite: "2".into(),
                ..meta("c")
            },
            records: b.records,
        };
        assert!(compare(&a, &other).is_err());
    }

    #[test]
    fn repeats_of_one_task_have_one_vote() {
        let run = |label: &str, success: bool| Run {
            meta: meta(label),
            records: (0..10).map(|i| record("x", i, success, 1)).collect(),
        };
        let text = compare(&run("a", true), &run("b", false)).unwrap();
        assert!(text.contains("only A 10"), "{text}");
        assert!(
            text.contains("A does better 1, B does better 0") && text.contains("1.000 (too few"),
            "ten repeats of one task prove little: {text}"
        );
    }

    #[test]
    fn results_of_an_older_suite_are_named_as_such() {
        let path = std::env::temp_dir().join(format!("evals-old-{}.jsonl", std::process::id()));
        let first = line(&Line::Meta(meta("a"))).unwrap();
        std::fs::write(&path, first + "{\"run\":{\"task\":\"x\"}}\n").unwrap();
        let e = read(&path).err().unwrap().to_string();
        std::fs::remove_file(&path).unwrap();
        assert!(e.contains("made with suite 1"), "{e}");
    }

    #[test]
    fn a_prompt_that_is_read_again_after_a_side_question_is_pointed_out() {
        let with = |cached| {
            let mut r = record("x", 0, true, 1);
            (r.after_side_tokens, r.after_side_cached) = (1_000, cached);
            r.step_ms = vec![1_600, 200];
            summary(&Run {
                meta: meta("a"),
                records: vec![r],
            })
        };
        assert!(with(950).contains("95% of the prompt from the cache\n"));
        assert!(with(400).contains("40% of the prompt from the cache. Less than 90%"));
        assert!(with(950).contains("later than 1.5 s in 1 of 1"));
    }

    /// Results from before lessons and side questions were counted.
    #[test]
    fn a_line_without_the_newer_numbers_is_read() {
        let mut old = serde_json::to_value(record("x", 0, true, 5)).unwrap();
        let fields = old.as_object_mut().unwrap();
        for name in ["taught", "after_side_tokens", "after_side_cached"] {
            fields.remove(name);
        }
        let read: Record = serde_json::from_value(old).unwrap();
        assert_eq!(read, record("x", 0, true, 5));
    }

    #[test]
    fn a_file_survives_a_crash_in_the_middle_of_a_line() {
        let folder = std::env::temp_dir().join(format!("evals-report-{}", std::process::id()));
        let path = folder.join("run.jsonl");
        let (mut w, old) = Writer::resume(&path, &meta("a")).unwrap();
        assert!(old.is_empty());
        w.add(&record("x", 0, true, 5)).unwrap();
        w.0.write_all(b"{\"run\":{\"task\":\"y\"").unwrap();
        drop(w);
        let (mut w, old) = Writer::resume(&path, &meta("a")).unwrap();
        assert_eq!(old.len(), 1);
        w.add(&record("y", 0, true, 5)).unwrap();
        assert_eq!(read(&path).unwrap().records.len(), 2);
        assert!(Writer::resume(&path, &meta("b")).is_err(), "other settings");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
