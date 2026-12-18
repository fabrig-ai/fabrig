//! A settings proposal's review groups what temper enforces apart from what the person's agents follow, and
//! explains what the change does to running work. The world's
//! `proposal_review_groups_changes_and_explains_running_work` keeps its client side here.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "ordinary Rust fixtures and printed-text assertions"
)]
use crate::tests::fixtures;
use jig_client::contract as c;
use skein_lib::{Duration, List, Wall};

fn list<T, I: IntoIterator<Item = T>>(values: I) -> List<T> {
    let values: Vec<T> = values.into_iter().collect();
    let mut out = List::with_capacity(u32::try_from(values.len()).expect("fixture length"));
    for value in values {
        assert!(out.push(value).is_ok(), "fixture capacity");
    }
    out
}

fn words(text: &str) -> c::Text {
    c::Text::new(text.as_bytes().into(), 1_048_576).expect("fixture text")
}

fn charter(number: u32, instructions: &str, waiting: u64) -> c::SettingValue {
    c::SettingValue::Charter(Box::new(c::Charter {
        subagents: None,
        later: None,
        name: None,
        parts: List::with_capacity(0),
        rest: false,
        documents: List::with_capacity(0),
        number,
        instructions: words(instructions),
        waiting: Duration::from_secs(waiting),
        resume: true,
        turns: 8,
        time: Duration::from_secs(2),
        reserve_turns: 1,
        reserve_time: Duration::from_secs(1),
        model: c::SettingModel {
            provider: 1,
            dialect: 1,
            endpoint: 2,
            program: None,
            name: words("model"),
            window: 4096,
            output: 1024,
            input_price: 1,
            cached_price: 2,
            cache_write_price: None,
            output_price: 4,
            price_unit: 1000,
            efforts: List::with_capacity(0),
            effort: None,
            speeds: List::with_capacity(0),
            speed: None,
        },
        alternatives: List::with_capacity(0),
        inspect: true,
        modify: true,
        shell: false,
        agents: false,
        call_timeout: Duration::from_secs(3),
        tools: 1536,
        hosts: c::SettingHosts::Both,
        spend: 900,
        wake: c::WakePolicy {
            words: c::WakeRule::Immediate,
            notices: c::WakeRule::Immediate,
            news: c::WakeRule::Immediate,
            results: c::ResultsWake::LastOrFailure,
            questions: true,
            answers: true,
            timers: true,
        },
    }))
}

fn item(setting: c::Setting, now: c::ReviewValue, would_be: c::ReviewValue) -> c::ReviewItem {
    c::ReviewItem {
        setting,
        edit: c::RevisionItemEdit::Set,
        now,
        origin: c::SettingOrigin::Default(c::OriginRevision { revision: 1 }),
        would_be,
        application: None,
    }
}

fn set(value: c::SettingValue) -> c::ReviewValue {
    c::ReviewValue::Value(c::SettingSet { value })
}

fn charter_item(number: u32, now: (&str, u64), would_be: (&str, u64)) -> c::ReviewItem {
    item(
        c::Setting::Charter(c::SettingNumber { number }),
        set(charter(number, now.0, now.1)),
        set(charter(number, would_be.0, would_be.1)),
    )
}

fn show(json: bool) -> String {
    let c::ReadValue::Proposal(mut proposal) = fixtures::proposal(c::Proposer::Party(73), &[c::ActKind::Accept]) else {
        panic!("owner proposal")
    };
    proposal.key.number = 7;
    // Charter 1 changes its waiting and its instructions, charter 11 its instructions alone, and the rules too.
    let items = list([
        charter_item(1, ("Old words.", 1), ("New words.", 2)),
        item(c::Setting::Rules, c::ReviewValue::None, c::ReviewValue::None),
        charter_item(11, ("Old words.", 1), ("New words.", 1)),
    ]);
    proposal.action = c::ProposalAction::Settings(Box::new(c::ProposalActionSettings {
        against: 1,
        items: list([c::RevisionItemHead { setting: c::Setting::Rules, edit: c::RevisionItemEdit::Reset }]),
        review: Some(c::SettingsReview { key: None, newest: 1, cut: false, items }),
        made: None,
    }));
    let mut root = fixtures::signed_in(fixtures::PARTY);
    let mut argv = vec!["proposal", "show", "p73/7"];
    if json {
        argv.push("--json");
    }
    let call = root.submit(&argv);
    root.serve(call, c::ReadResult::Value(c::ReadValue::Proposal(proposal)));
    let held = c::HeldRevision {
        head: c::RevisionHead {
            number: 1,
            against: 0,
            at: Wall::EPOCH,
            by: c::RevisionDecider::Release,
            proposal: None,
            moved: false,
        },
        holders: 1,
    };
    root.serve(
        call,
        c::ReadResult::Value(c::ReadValue::Settings(Box::new(c::SettingsDocument {
            newest: 1,
            settings: list([]),
            pending: list([]),
            held: list([held]),
        }))),
    );
    let printed = root.answer(call).expect("the review");
    assert_eq!(printed.status, 0, "{printed:?}");
    String::from_utf8(printed.stdout.into_vec()).expect("review UTF-8")
}

const EFFECT: [&str; 8] = [
    "New work follows this from the moment it is accepted. Nothing restarts.",
    "--running stays",
    "--running moves",
    "Conversations move at their next run",
    "charter is removed",
    "model is no longer allowed",
    "revision 1: 1 live task",
    "Authority remains current",
];

#[test]
fn a_review_groups_what_temper_enforces_apart_from_what_the_agents_follow() {
    let text = show(false);
    let (_, enforced) = text.split_once("temper enforces\n").expect("the enforced group");
    let (enforced, followed) = enforced.split_once("your agents follow\n").expect("the followed group");
    let followed = followed.split_once("Effect\n").expect("the effect").0;
    assert!(enforced.contains("charter 1 ·") && enforced.contains("rules"), "{text}");
    assert!(!enforced.contains("charter 11 ·"), "instructions alone are followed: {text}");
    assert!(followed.contains("charter 1 ·") && followed.contains("charter 11 ·"), "{text}");
    assert!(followed.contains("instructions") && !followed.contains("rules"), "{text}");
    for words in EFFECT {
        assert!(text.contains(words), "missing {words}: {text}");
    }
}

#[test]
fn the_json_review_carries_the_same_groups_and_the_effect() {
    let json = show(true);
    let enforced = json.split_once("\"enforces\":[").expect("the enforced array").1;
    let (enforced, followed) = enforced.split_once("\"your_agents_follow\":[").expect("the followed array");
    let followed = followed.split_once("\"effect\":").expect("the effect object").0;
    assert!(enforced.contains("\"kind\":\"rules\"") && enforced.contains("\"number\":1}"), "{json}");
    assert!(!enforced.contains("\"number\":11}"), "{json}");
    assert!(followed.contains("\"number\":1}") && followed.contains("\"number\":11}"), "{json}");
    assert!(!followed.contains("\"kind\":\"rules\""), "{json}");
    for fact in [
        "\"held_revisions\":[{\"revision\":1,\"live_tasks\":1}]",
        "\"restarts\":false",
        "\"authority\":\"current\"",
        "\"running_choices\":[\"stays\",\"moves\"]",
    ] {
        assert!(json.contains(fact), "missing {fact}: {json}");
    }
}
