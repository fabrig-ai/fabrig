use super::{Attention, Times, Waits, Words, reason, w, word};
use crate::words::{Shell, Word};
use jig_client::contract::Budgets;
use jig_client_protocol_wire::{self as jig, Record as _};
use skein_lib::{Wall, bytes};

const MINUTE: u64 = 60_000_000_000;
const NOW: Wall = Wall::from_nanos(13 * 60 * MINUTE); // 13:00 UTC.
const BROWSER_ZONE: i32 = 120; // 15:00 at the wall above.
const FAILED_AT: u64 = (12 * 60 + 20) * MINUTE; // 14:20 in the browser's zone.
const THREE_HOURS_AGO: u64 = 10 * 60 * MINUTE;
const FORTY_MINUTES_AGO: u64 = (12 * 60 + 20) * MINUTE;
const HELD_TASK: u64 = 36;
const DEPENDENCY: u64 = 41;
const BLOCKING_GATE: u64 = 7;
const TEXT: u32 = 256; // Ordinary text input bound of this fixture's phrasebook.
const AUTHORITY_BYTES: usize = 512; // Wire ceiling for AuthorityHold.reason.

fn english(shell: Shell) -> Words {
    let mut words = Words::english(temper_client_protocol_wire::FORGE, TEXT, shell).expect("English");
    if shell == Shell::Browser {
        words.set_zone_minutes(BROWSER_ZONE);
    }
    words
}

struct Line {
    attention: Attention,
    browser: &'static [u8],
    terminal: &'static [u8],
}

fn both(attention: w::Attention, expected: &'static [u8]) -> Line {
    Line { attention: Attention::Part(attention), browser: expected, terminal: expected }
}

fn check(lines: &[Line]) {
    for shell in [Shell::Browser, Shell::Terminal] {
        let words = english(shell);
        for line in lines {
            let expected = match shell {
                Shell::Browser => line.browser,
                Shell::Terminal => line.terminal,
            };
            let said = reason(&line.attention, &words, &mut Times::new(NOW), Budgets::On).expect("worded attention");
            assert_eq!(said.as_ref(), expected, "{shell:?}");
        }
    }
}

fn task_hold(category: jig::HoldCategory) -> w::AttentionHeld {
    w::AttentionHeld {
        task: HELD_TASK,
        since: THREE_HOURS_AGO,
        hold: category.encode(&jig::CEILINGS).expect("jig hold category"),
    }
}

fn held(category: jig::HoldCategory) -> w::Attention {
    w::Attention::Held(task_hold(category))
}

fn forge_held(hold: w::Hold) -> w::Attention {
    w::Attention::ForgeHeld(w::AttentionForgeHeld { since: FORTY_MINUTES_AGO, hold })
}

#[test]
fn holds_word_the_short_span_and_the_existing_cause() {
    check(&[
        both(held(jig::HoldCategory::EffectFailed), b"Held 3 h: An effect failed permanently."),
        both(
            held(jig::HoldCategory::Dependency(jig::HoldCategoryDependency { task: DEPENDENCY })),
            b"Held 3 h: Dependency task 41.",
        ),
        both(forge_held(w::Hold::Repairs), b"Held 40 min: its repairs are spent."),
        both(forge_held(w::Hold::Runner), b"Held 40 min: CI's runner kept failing."),
        both(forge_held(w::Hold::RedStands), b"Held 40 min: a red stands after a repair that changed nothing."),
        both(forge_held(w::Hold::CloseRefused), b"Held 40 min: the close check refused the branch."),
        both(forge_held(w::Hold::Copy), b"Held 40 min: its copy is responsible for the repair."),
        both(forge_held(w::Hold::GoalBase), b"Held 40 min: the landing base gained .goal/."),
    ]);
}

#[test]
fn held_attention_keeps_its_span_but_hides_the_budget_reason() {
    let attention = Attention::Part(held(jig::HoldCategory::Budget));
    for shell in [Shell::Terminal, Shell::Browser] {
        let words = english(shell);
        for (budgets, prefix) in
            [(Budgets::On, b"Held 3 h: Insufficient activation budget.".as_slice()), (Budgets::Off, b"Held 3 h.")]
        {
            let said = reason(&attention, &words, &mut Times::new(NOW), budgets).unwrap();
            assert!(said.starts_with(prefix), "{said:?}");
        }
    }
}

#[test]
fn repairing_holds_use_their_own_causes_without_age() {
    for (fact, expected) in [
        (
            w::Attention::HeldRepairing(task_hold(jig::HoldCategory::Dependency(jig::HoldCategoryDependency {
                task: DEPENDENCY,
            }))),
            b"Dependency task 41".as_slice(),
        ),
        (
            w::Attention::ForgeHeldRepairing(w::AttentionForgeHeld { since: FORTY_MINUTES_AGO, hold: w::Hold::Failed }),
            b"a change stopped: a delegate or forge effect failed",
        ),
    ] {
        let line = both(fact, expected);
        assert_eq!(word(&line.attention), Word::HomeProgressRepairing);
        check(&[line]);
    }
}

#[test]
fn a_hidden_budget_cause_still_reads_as_repairing() {
    let fact = Attention::Part(w::Attention::HeldRepairing(task_hold(jig::HoldCategory::Budget)));
    for shell in [Shell::Terminal, Shell::Browser] {
        let words = english(shell);
        let said = reason(&fact, &words, &mut Times::new(NOW), Budgets::Off).expect("repairing attention");
        assert_eq!(said.as_ref(), b"repairing", "{shell:?}");
    }
}

#[test]
fn a_forge_hold_keeps_the_full_authority_reason() {
    let authority = [b'x'; AUTHORITY_BYTES];
    let fact = forge_held(w::Hold::Authority(w::AuthorityHold { reason: authority.as_slice().into() }));
    let expected = bytes::concat(&[b"Held 40 min: ", &authority, b"."]);
    assert_eq!(
        reason(&Attention::Part(fact), &english(Shell::Browser), &mut Times::new(NOW), Budgets::On),
        Some(expected)
    );
}

#[test]
fn a_malformed_hold_category_has_no_attention_line() {
    let words = english(Shell::Browser);
    let good = jig::HoldCategory::EffectFailed.encode(&jig::CEILINGS).expect("jig hold category");
    for hold in [Box::<[u8]>::default(), bytes::concat(&[&good, &[0]])] {
        let fact = w::Attention::Held(w::AttentionHeld { task: HELD_TASK, since: THREE_HOURS_AGO, hold });
        assert_eq!(reason(&Attention::Part(fact), &words, &mut Times::new(NOW), Budgets::On), None);
    }
}

#[test]
fn goal_failure_uses_the_shells_clock_only_when_known() {
    check(&[
        Line {
            attention: Attention::Part(w::Attention::Failed(w::AttentionFailed { at: Some(FAILED_AT) })),
            browser: b"A goal failed at 14:20.",
            terminal: b"A goal failed at 12:20.",
        },
        both(w::Attention::Failed(w::AttentionFailed { at: None }), b"A goal failed."),
    ]);
}

#[test]
fn repairs_word_ci_and_name_the_gate() {
    check(&[
        both(
            w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci }),
            b"Repairing: CI failed at its head.",
        ),
        both(
            w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Semantic }),
            b"Repairing: CI failed at its updated head.",
        ),
        both(
            w::Attention::Repairing(w::AttentionRepairing {
                why: w::Reason::Gate(w::GateReason { gate: BLOCKING_GATE }),
            }),
            b"Repairing: gate 7 asked for changes.",
        ),
    ]);
}

#[test]
fn red_counts_use_words_below_ten_and_then_digits() {
    // Singular, the word range's ends, its first decimal, and the example above it (parts.md, 5).
    let counts: [(u32, &[u8]); 5] = [
        (1, b"One red after landing owed."),
        (2, b"Two reds after landing owed."),
        (9, b"Nine reds after landing owed."),
        (10, b"10 reds after landing owed."),
        (12, b"12 reds after landing owed."),
    ];
    check(&counts.map(|(owed, expected)| both(w::Attention::Reds(w::AttentionReds { owed }), expected)));
}

#[test]
fn waits_word_one_or_many_questions_or_needs() {
    let counts: [(u32, bool, &[u8]); 5] = [
        (1, true, b"Waits on you: one question."),
        (2, true, b"Waits on you: two questions."),
        (1, false, b"Waits on you: one need."),
        (3, false, b"Waits on you: three needs."),
        (12, true, b"Waits on you: 12 questions."),
    ];
    check(&counts.map(|(needs, questions, expected)| Line {
        attention: Attention::Waits(Waits { needs, questions, since: Wall::from_nanos(THREE_HOURS_AGO) }),
        browser: expected,
        terminal: expected,
    }));
}

#[test]
fn close_repair_words_distinguish_a_refusal_from_preparation() {
    use skein_lib::List;
    let names = List::from_boxed(Box::new([b"F1".as_slice().into(), b"F2".as_slice().into()]));
    for (refusal, expected) in [
        (
            Some(w::CloseFailures { names, more: 3 }),
            b"Repairing: the close check refused the branch: F1, F2 and 3 more.".as_slice(),
        ),
        (
            Some(w::CloseFailures { names: List::with_capacity(0), more: 3 }),
            b"Repairing: the close check refused the branch: 3 more.",
        ),
        (
            Some(w::CloseFailures { names: List::with_capacity(0), more: 0 }),
            b"Repairing: the close check refused the branch.",
        ),
        (None, b"Repairing: preparing to check the branch again."),
    ] {
        check(&[both(w::Attention::CloseRepairing(Box::new(w::AttentionClose { refusal })), expected)]);
    }
}
