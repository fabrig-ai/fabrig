use super::preparation::turn_landing;
use super::{forge, restore};
use crate::landing::forming;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Queue, Wall};
use temper_engine_domain_forge_change as forge_change;

const GOAL_BRANCH: &[u8] = b"temper/1/g1";

/// A landing's refusal by its goal's jig: held at once for what only the goal's widening frees (funding, task
/// room, depth) when the landing is direct and below a goal branch; otherwise kept below with a retry.
#[test]
fn a_direct_landing_refused_for_what_the_goals_widening_frees_holds_its_members_at_once() {
    let held = |branch: &[u8], direct, why| {
        let (mut forge, env, mut row, _) = turn_landing();
        row.direct = direct;
        row.landing.branch = branch.into();
        let member = row.landing.members[0].repository;
        let repository = skein_forge::api::Repository { forge: member.forge, repository: member.repository };
        let number = row.landing.task;
        let (event, hold, fact) = forming::refused(&forge, &env, repository, row.clone(), why);
        forge::step(&mut forge, &env.with(env.limits.forge), event, &mut Queue::uncapped());
        let (refusal, _) = forge.forming_refusal(repository, branch).expect("the refusal is kept");
        let forge::FormingRefusal::Jig { number: kept, why: words, retry } = &refusal.cause else {
            panic!("jig's refusal: {refusal:?}")
        };
        assert_eq!(*kept, number);
        assert_eq!(words.as_ref(), crate::landing::refusal_words(why));
        assert_eq!(*retry, Wall::from_nanos(env.wall.as_nanos() + env.limits.forge.queue_window.as_nanos()));
        assert!(fact.is_some(), "a first refusal is logged");
        // The same refusal again is not logged twice.
        let (_, _, again) = forming::refused(&forge, &env, repository, row, why);
        assert!(again.is_none(), "the refusal is logged once");
        let hold = hold?;
        let forge::Event::HoldRefusedMembers { changes, words } = hold else { panic!("a hold: {hold:?}") };
        assert_eq!(changes.as_ref(), [7]);
        Some(words)
    };
    let cases: &[(tasks::Refusal, &[u8])] = &[
        (tasks::Refusal::Tree, b"landing 2 into temper/1/g1 not formed: its goal refused its make: Tree"),
        (tasks::Refusal::Funding, b"landing 2 into temper/1/g1 not formed: its goal refused its make: Funding"),
        (tasks::Refusal::Depth, b"landing 2 into temper/1/g1 not formed: its goal refused its make: Depth"),
    ];
    for &(why, expected) in cases {
        let words = held(GOAL_BRANCH, true, Some(why)).expect("held at once");
        assert_eq!(words.as_ref(), expected, "{why:?}");
    }
    for (branch, direct, why, case) in [
        (GOAL_BRANCH, true, Some(tasks::Refusal::Delegates), "what its widening does not free"),
        (GOAL_BRANCH, false, Some(tasks::Refusal::Tree), "not a direct landing"),
        (b"main".as_slice(), true, Some(tasks::Refusal::Tree), "not below a goal"),
        (GOAL_BRANCH, true, None, "no named refusal"),
    ] {
        assert_eq!(held(branch, direct, why), None, "{case}");
    }
}

/// The hold names its words on a member that waits ready, and a change that is not waiting is left alone.
#[test]
fn a_refused_train_holds_only_the_members_that_wait_ready() {
    let (mut forge, env, _, _) = turn_landing();
    let change = forge.change(7).expect("the member").clone();
    for (state, held) in [
        (forge_change::State::Ready { head: [1; 32], ready_since: Wall::EPOCH }, true),
        (forge_change::State::Producing { requested: true }, false),
    ] {
        let mut member = change.clone();
        member.change.state = state.clone();
        restore(&mut forge, &env, forge::Stored::Change(Box::new(member)));
        let words: Box<[u8]> =
            b"landing 2 into temper/1/g1 not formed: its goal refused its make: Tree".as_slice().into();
        let event = forge::Event::HoldRefusedMembers { changes: Box::new([7]), words: words.clone() };
        forge::step(&mut forge, &env.with(env.limits.forge), event, &mut Queue::uncapped());
        let now = forge.change(7).expect("the member").change.state.clone();
        match (now, held) {
            (forge_change::State::Held { hold, .. }, true) => {
                assert_eq!(hold.words, words);
                assert_eq!(hold.cause, forge_change::Cause::Stalled);
            }
            (now, false) => assert_eq!(now, state),
            (now, true) => panic!("held: {now:?}"),
        }
    }
}
