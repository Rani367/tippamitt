//! A request that waits keeps its own words, and gains none from what runs meanwhile.

mod common;
use common::*;
use contract::*;
use policy::{AppRule, Context, Gate, Verdict};

fn press_send(gate: &mut Gate, epoch: u64) -> Verdict {
    let mail = window(
        &app("com.apple.mail", "Mail"),
        "Report",
        vec![el(1, "button", "Send")],
    );
    let input = Input::Click {
        target: target(&mail.elements[0]),
        button: Button::Left,
        count: 1,
    };
    let facts = Context {
        app: &mail.app,
        rule: AppRule::Allow,
        snapshot: &mail,
        receiver: None,
    };
    gate.judge(input, &facts, Epoch(epoch))
}

#[test]
fn two_requests_do_not_share_their_words() {
    let mut gate = Gate::default();
    gate.begin_task("when the export is done, send the mail to Dana", Epoch(1));
    let waits = gate.set_aside();
    gate.begin_task("make a note called Milk", Epoch(2));
    assert!(matches!(press_send(&mut gate, 2), Verdict::Ask(_)));
    gate.take_up(waits, Epoch(3));
    assert!(matches!(press_send(&mut gate, 3), Verdict::HeadsUp(_)));
    let waits = gate.set_aside();
    assert!(
        matches!(press_send(&mut gate, 4), Verdict::Ask(_)),
        "nothing is in hand"
    );
    drop(waits);
}

#[test]
fn what_was_shown_by_hand_gets_a_line_and_a_no_still_counts() {
    let mut gate = Gate::default();
    gate.begin_task("Weekly report", Epoch(1));
    assert!(matches!(press_send(&mut gate, 1), Verdict::Ask(_)));
    gate.repeats_their_hand(true);
    assert!(matches!(press_send(&mut gate, 1), Verdict::HeadsUp(_)));
    gate.repeats_their_hand(false);
    assert!(matches!(press_send(&mut gate, 1), Verdict::Ask(_)));
    gate.begin_task("Weekly report, but do not send it", Epoch(2));
    gate.repeats_their_hand(true);
    assert!(matches!(press_send(&mut gate, 2), Verdict::Ask(_)));
}
