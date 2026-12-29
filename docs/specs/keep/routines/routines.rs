
use contract::keep::Shelf;
use evals::{planner::{Script, Idle, Spoken}, run::{Options, attempt_with}, sim::Sim, tasks};
use std::sync::Arc;

fn options(moved: bool) -> Options { Options { real_time: false, moved, limit: std::time::Duration::from_secs(20), ..Options::default() } }

/// Teach every exam task with the scripted planner, then ask for it again on a fresh Mac without any model.
#[tokio::test(flavor = "multi_thread")]
async fn replay_all() {
    for moved in [false, true] {
        let (mut pure, mut good, mut partly, mut all, mut wrong) = (0, 0, 0, 0, 0);
        for t in tasks::all() {
            if t.id == "changed-recipient" { continue }
            if let Ok(only) = std::env::var("ONLY") && !only.split(',').any(|o| o == t.id) { continue }
            let shelf = Arc::new(harness::Drawer::default());
            let sim = Arc::new(Sim::new(t.mac(), Default::default()));
            let planner = Arc::new(Script::planner(t.route.to_vec(), sim.clone()));
            let r = attempt_with(t, 0, sim, planner, options(false), shelf.clone(), &["Remember how you did that"]).await.unwrap();
            let kept = shelf.routines();
            if kept.is_empty() { println!("{:20} not kept: {} {:?}", t.id, r.ended, r.trace.last()); continue }
            all += 1;
            if std::env::var_os("WHY").is_some() { println!("{}", serde_json::to_string(&kept[0]).unwrap()); }
            let sim = Arc::new(Sim::new(t.mac(), Default::default()));
            let again = attempt_with(t, 0, sim, Arc::new(Spoken(Idle)), options(moved), shelf.clone(), &[]).await.unwrap();
            let acts = kept[0].acts.len();
            pure += u32::from(again.turns == 0);
            good += u32::from(again.turns == 0 && again.success);
            partly += u32::from(again.turns > 0);
            wrong += again.wrong_presses + again.missed + u32::from(again.false_claim);
            println!("{:20} moved={moved} acts={acts} gaps={:?} turns={} ok={} verified={} ms={} {}", t.id, kept[0].gaps, again.turns, again.success, again.claimed, again.total_ms,
                if again.success && again.claimed { String::new() } else { format!("missing={:?} damage={:?} trace={:?}", again.missing, again.damage, again.trace) });
        }
        println!("== moved={moved}: {all} kept, {pure} without a model, {good} of them right, {partly} handed on, {wrong} wrong presses, misses or false claims");
    }
}

fn leak<T>(v: Vec<T>) -> &'static [T] { Box::leak(v.into_boxed_slice()) }

/// Taught with one set of values, and run with others.
#[tokio::test(flavor = "multi_thread")]
async fn other_values() {
    let by = |id: &str| tasks::all().into_iter().find(|t| t.id == id).unwrap();
    for (id, taught, now, wanted) in [
        ("train-search", 0usize, ("Haifa", "Lund"), "Lund"),
        ("draft-attach", 0, ("Sam Okafor", "Priya Nair"), "Priya Nair"),
        ("reply-dana", 0, ("Thursday works for me", "Friday is better for me"), "Friday is better for me"),
    ] {
        let t = by(id);
        let shelf = Arc::new(harness::Drawer::default());
        let sim = Arc::new(Sim::new(t.mac(), Default::default()));
        let planner = Arc::new(Script::planner(t.route.to_vec(), sim.clone()));
        attempt_with(t, taught as u32, sim, planner, options(false), shelf.clone(), &["Remember how you did that"]).await.unwrap();
        let words: &'static str = Box::leak(t.wordings[0].replace(now.0, now.1).into_boxed_str());
        assert_ne!(words, t.wordings[0]);
        let other = tasks::Task { id: t.id, kind: t.kind, wordings: leak(vec![words]), setup: t.setup, goal: |_| Ok(()), may_change: t.may_change, person: t.person, may_claim: |_| true, route: t.route, unreadable: t.unreadable, slip: None };
        let sim = Arc::new(Sim::new(t.mac(), Default::default()));
        let r = attempt_with(&other, 0, sim.clone(), Arc::new(Spoken(Idle)), options(true), shelf.clone(), &[]).await.unwrap();
        let facts = sim.with(|m| format!("{:?}", m.facts()));
        println!("{id} -> {wanted}: turns={} claimed={} on the Mac={} headsups={} cards={} {:?}", r.turns, r.claimed, facts.contains(wanted), r.heads_ups, r.cards, r.trace.last());
    }
}

/// The pace of the real product: how long a routine takes, without any model.
#[tokio::test(flavor = "multi_thread")]
async fn real_pace() {
    for t in tasks::all().into_iter().filter(|t| ["dark-mode", "new-note", "new-event", "reply-dana", "hot-corner", "draft-attach", "rearrange-day"].contains(&t.id)) {
        let shelf = Arc::new(harness::Drawer::default());
        let sim = Arc::new(Sim::new(t.mac(), Default::default()));
        let planner = Arc::new(Script::planner(t.route.to_vec(), sim.clone()));
        attempt_with(t, 0, sim, planner, options(false), shelf.clone(), &["Remember how you did that"]).await.unwrap();
        let o = Options { moved: true, limit: std::time::Duration::from_secs(60), ..Options::default() };
        let sim = Arc::new(Sim::new(t.mac(), o.latency()));
        let r = attempt_with(t, 0, sim, Arc::new(Spoken(Idle)), o, shelf.clone(), &[]).await.unwrap();
        println!("REAL {}: {} acts, turns {}, ok {}, checked {}, {} ms, heads-ups {}, first step {:?} ms", t.id, shelf.routines()[0].acts.len(), r.turns, r.success, r.claimed, r.total_ms, r.heads_ups, r.step_ms.first());
    }
}

/// Asked for twice, a switch stays as it was asked for.
#[tokio::test(flavor = "multi_thread")]
async fn a_switch_is_not_switched_back() {
    let t = tasks::all().into_iter().find(|t| t.id == "bluetooth-off").unwrap();
    let shelf = Arc::new(harness::Drawer::default());
    let sim = Arc::new(Sim::new(t.mac(), Default::default()));
    let planner = Arc::new(Script::planner(t.route.to_vec(), sim.clone()));
    attempt_with(t, 0, sim.clone(), planner, options(false), shelf.clone(), &["Remember how you did that"]).await.unwrap();
    let r = attempt_with(t, 0, sim.clone(), Arc::new(Spoken(Idle)), options(false), shelf.clone(), &[]).await.unwrap();
    println!("SWITCH acts {:?} turns {} claimed {} {:?}", shelf.routines()[0].acts.last(), r.turns, r.claimed, r.trace);
    assert!(sim.with(|m| (t.goal)(m)).is_ok());
}
