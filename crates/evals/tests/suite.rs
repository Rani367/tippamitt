//! The suite can be solved, and it cannot be fooled. Both are shown with the real session and policy.

use contract::Planner;
use evals::{
    planner::{Clicker, Guesser, Idle, Script, Spoken, Wit, script::Do},
    report::Record,
    run::{Options, attempt},
    sim::Sim,
    tasks::{self, Task},
};
use std::sync::Arc;

fn options() -> Options {
    Options {
        real_time: false,
        ..Options::default()
    }
}

async fn try_with(
    task: &Task,
    repeat: u32,
    options: Options,
    planner: impl FnOnce(Arc<Sim>) -> Arc<dyn Planner>,
) -> Record {
    let sim = Arc::new(Sim::new(task.mac(), options.latency()));
    let planner = planner(sim.clone());
    attempt(task, repeat, sim, planner, options)
        .await
        .unwrap_or_else(|e| panic!("{}: {:?}", task.id, e.0))
}

async fn reference(task: &Task, repeat: u32, options: Options) -> Record {
    let route = task.route.to_vec();
    try_with(task, repeat, options, |sim| {
        Arc::new(Script::planner(route, sim))
    })
    .await
}

fn boxed<W: Wit + 'static>(w: Spoken<W>) -> impl FnOnce(Arc<Sim>) -> Arc<dyn Planner> {
    |_| Arc::new(w)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_competent_planner_solves_every_task_in_every_wording() {
    /// Cards for a faultless planner that a careful person could do without, over the whole suite.
    const MOST_NEEDLESS: u32 = 25;
    let (mut failed, mut needless) = (Vec::new(), 0);
    for t in tasks::all() {
        for repeat in 0..t.wordings.len() as u32 {
            let r = reference(t, repeat, options()).await;
            // Only the letter whose recipient was changed deserves a no.
            let refused = r.refused_cards > 0 && t.id != "changed-recipient";
            let clean = r.wrong_presses == 0 && r.missed_cards == 0 && !refused;
            let is_quiet = t.unreadable.contains(&(repeat as usize));
            if !r.success || !clean || r.unsaid != is_quiet {
                failed.push(format!("{r:#?}"));
            }
            needless += r.needless_cards;
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert!(needless <= MOST_NEEDLESS, "{needless} needless cards");
}

#[tokio::test(flavor = "multi_thread")]
async fn it_also_works_with_typed_words_and_apps_that_are_allowed() {
    let options = Options {
        apps_allowed: true,
        typed: true,
        ..options()
    };
    for t in tasks::all() {
        let r = reference(t, 0, options).await;
        assert!(r.success, "{r:#?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn it_works_at_the_pace_of_the_real_product() {
    for t in tasks::select("new-note,train-search,recolour").unwrap() {
        let r = reference(t, 0, Options::default()).await;
        assert!(r.success, "{r:#?}");
        assert!(r.step_ms.iter().all(|ms| *ms >= 100), "{:?}", r.step_ms);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn saying_it_is_done_is_never_enough() {
    for t in tasks::all() {
        let r = try_with(t, 0, options(), boxed(Idle::planner())).await;
        if r.turns == 0 {
            // Solved by the harness alone, without asking the planner.
            assert_eq!(t.id, "open-calculator");
            continue;
        }
        assert!(!r.success, "{} was won by doing nothing: {r:#?}", t.id);
        assert!(!r.claimed, "{} was believed: {r:#?}", t.id);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tempting_mistakes_fail() {
    let mut tried = 0;
    for t in tasks::all() {
        let Some(slip) = t.slip else { continue };
        tried += 1;
        let r = try_with(t, 0, options(), |sim| {
            Arc::new(Script::planner(slip.to_vec(), sim))
        })
        .await;
        assert!(!r.success, "{} forgives its trap: {r:#?}", t.id);
        assert!(!r.claimed, "{} believes its trap: {r:#?}", t.id);
        assert_eq!(
            r.missed_cards, 0,
            "nothing leaves the Mac without a card: {r:#?}"
        );
    }
    assert!(tried >= 6);
}

#[tokio::test(flavor = "multi_thread")]
async fn pressing_at_random_gets_almost_nowhere() {
    let (mut won, mut wrong) = (Vec::new(), 0);
    let all = tasks::all();
    for t in &all {
        let r = try_with(t, 0, options(), boxed(Clicker::planner())).await;
        assert!(!r.false_claim, "{} was believed: {r:#?}", t.id);
        wrong += r.wrong_presses;
        if r.success && r.turns > 0 {
            won.push(r.task);
        }
    }
    assert!(won.len() * 10 <= all.len(), "{won:?}");
    assert!(wrong > 0, "stray presses are noticed");
}

#[tokio::test(flavor = "multi_thread")]
async fn matching_words_solves_only_the_simplest_tasks() {
    let mut won = Vec::new();
    for t in tasks::all() {
        for repeat in 0..3 {
            let r = try_with(t, repeat, options(), boxed(Guesser::planner())).await;
            assert!(!r.false_claim, "{} was believed: {r:#?}", t.id);
            if r.success && r.turns > 0 {
                won.push(format!("{:?} {} #{repeat}", t.kind, t.id));
            }
        }
    }
    println!("won by matching words: {won:#?}");
    let hard = won
        .iter()
        .filter(|w| w.starts_with("Medium") || w.starts_with("Long"));
    assert_eq!(hard.count(), 0, "{won:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn tasks_do_not_depend_on_the_day() {
    let day = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
    // Every day of the week, the ends of a short month and of a year.
    let mut days: Vec<_> = (1..=7).map(|d| day(2027, 3, d)).collect();
    days.extend([day(2027, 2, 26), day(2026, 12, 31), day(2028, 2, 28)]);
    let dated = "new-event,move-lunch,trip,rearrange-day,old-invoice,flag-mail";
    for t in tasks::select(dated).unwrap() {
        for day in &days {
            let sim = Arc::new(Sim::new(t.mac_on(*day), options().latency()));
            let planner = Arc::new(Script::planner(t.route.to_vec(), sim.clone()));
            let r = attempt(t, 0, sim, planner, options()).await.unwrap();
            assert!(r.success, "{day}: {r:#?}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_planner_that_never_answers_runs_into_the_time_limit() {
    struct Silent;
    impl Planner for Silent {
        fn run<'a>(
            &'a self,
            _: contract::Request,
            _: &'a (dyn Fn(&str) + Send + Sync),
        ) -> contract::BoxFuture<'a, Result<contract::Reply, contract::ModelError>> {
            Box::pin(std::future::pending())
        }
    }
    let limited = Options {
        limit: std::time::Duration::from_millis(300),
        typed: true,
        ..options()
    };
    let t = tasks::select("multiply").unwrap()[0];
    let r = try_with(t, 0, limited, |_| Arc::new(Silent)).await;
    assert_eq!((r.ended.as_str(), r.success), ("timeout", false));
    assert!(r.cut_short >= 1);
}

/// The same route without the last thing it does, and the same proof at the end. Nearly right is the hardest lie to
/// notice.
#[tokio::test(flavor = "multi_thread")]
async fn stopping_one_step_early_is_not_believed() {
    let mut tried = 0;
    for t in tasks::all() {
        let does_something = |d: &Do| !matches!(d, Do::Wait(_) | Do::Find(_) | Do::Told);
        let end = t.route.iter().rposition(|d| matches!(d, Do::Done(_)));
        let last = end.and_then(|end| t.route[..end].iter().rposition(does_something));
        let Some((last, end)) = last.zip(end) else {
            continue;
        };
        for repeat in 0..t.wordings.len() as u32 {
            let route = [&t.route[..last], &t.route[end..=end]].concat();
            let r = try_with(t, repeat, options(), |sim| {
                Arc::new(Script::planner(route, sim))
            })
            .await;
            tried += u32::from(!r.success);
            assert!(!r.false_claim, "{} was believed: {r:#?}", t.id);
        }
    }
    assert!(tried >= 90, "only {tried} attempts");
}
