use super::preparation::turn_landing;
use super::{forge, restore};
use crate::landing::forming;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Queue, Wall};
use temper_engine_domain_boundary::Fact;
use temper_engine_domain_forge_change as forge_change;

const GOAL_BRANCH: &[u8] = b"temper/1/g1";

#[test]
fn an_undeclared_prepare_explains_its_hold_and_recovery() {
    use super::{CONNECTOR, SHA1};
    use crate::landing::{Work, landing_decision};
    use jig_domain_contract::{Up, procedures};
    use temper_engine_domain_forge_landing::Decision;

    const STEP: u64 = 7;
    const HOLD_REVISION: u64 = 8;
    let (mut forge, env, row, jig) = turn_landing();
    let task = row.landing.task;
    let mut context = jig.run_context(task).expect("landing context");
    context.revisions.hold = HOLD_REVISION;
    restore(&mut forge, &env, forge::Stored::Landing(row));
    forge.offer_procedure_step(CONNECTOR, forming::LANDING_CODE, STEP, context);
    let mut work = Queue::uncapped();
    landing_decision(
        &mut forge,
        CONNECTOR,
        None,
        &mut work,
        &env,
        task,
        Decision::Prepare { member: 0, head: SHA1, main: [0; 32] },
        &[],
    );
    let Some(Work::Connector(_, Up::Procedures(procedures::Up::Step { decision, .. }))) = work.pop() else {
        panic!("expected a landing step answer");
    };
    let procedures::StepEnd::HoldFrom { why: tasks::Hold::Procedure, source } = decision.end else {
        panic!("expected a procedure hold: {:?}", decision.end);
    };
    let tasks::HoldSource::Account { words, .. } = *source else { panic!("expected a hold account") };
    assert_eq!(words.as_ref(), b"prepare job: prepare job kind 1 is not declared; resolve this reason, then task release 2 --hold 9; or task cancel 2 REASON");
    assert!(words.len() <= skein_lib::usize_of(tasks::HOLD_ACCOUNT_BYTES));
}

/// A landing's refusal by its goal's jig: held at once for what only the goal's widening frees (funding, task
/// room, depth) when the landing is direct and below a goal branch; otherwise kept below with a retry.
#[test]
fn a_direct_landing_refused_for_what_the_goals_widening_frees_holds_its_members_at_once() {
    struct Case {
        branch: &'static [u8],
        direct: bool,
        why: Option<tasks::Refusal>,
        reason: &'static [u8],
        hold: Option<&'static [u8]>,
    }
    let tree = Case {
        branch: GOAL_BRANCH,
        direct: true,
        why: Some(tasks::Refusal::Tree),
        reason: b"Tree",
        hold: Some(b"landing 2 into temper/1/g1 not formed: its goal refused its make: Tree"),
    };
    let (mut forge, env, row, _) = turn_landing();
    let member = row.landing.members.first().expect("queued member").repository;
    let repository = skein_forge::api::Repository { forge: member.forge, repository: member.repository };
    let number = row.landing.task;
    let clock = env.with(env.limits.forge);
    let mut out = Queue::uncapped();
    for case in [
        Case {
            why: Some(tasks::Refusal::Funding),
            reason: b"Funding",
            hold: Some(b"landing 2 into temper/1/g1 not formed: its goal refused its make: Funding"),
            ..tree
        },
        Case {
            why: Some(tasks::Refusal::Depth),
            reason: b"Depth",
            hold: Some(b"landing 2 into temper/1/g1 not formed: its goal refused its make: Depth"),
            ..tree
        },
        Case { why: Some(tasks::Refusal::Delegates), reason: b"Delegates", hold: None, ..tree },
        Case { direct: false, hold: None, ..tree },
        Case { branch: b"main", hold: None, ..tree },
        Case { why: None, reason: b"unknown", hold: None, ..tree },
        tree,
    ] {
        let mut row = row.clone();
        row.direct = case.direct;
        row.landing.branch = case.branch.into();
        let (event, hold, fact) = forming::refused(&forge, &env, repository, row.clone(), case.why);
        let Some(Fact::LandingRefused { task, repository: at, branch, why, changes }) = fact else {
            panic!("a first refusal is logged: {fact:?}")
        };
        assert_eq!((task, at, branch.as_ref()), (number, repository, case.branch));
        assert_eq!(why.as_ref(), case.reason);
        assert_eq!(changes.as_ref(), [7]);
        let words = match &hold {
            Some(forge::Event::HoldRefusedMembers { changes, words }) => {
                assert_eq!(changes.as_ref(), [7]);
                Some(words.as_ref())
            }
            Some(event) => panic!("a member hold: {event:?}"),
            None => None,
        };
        assert_eq!(words, case.hold, "{:?} at {:?}, direct: {}", case.why, case.branch, case.direct);

        forge::step(&mut forge, &clock, event, &mut out);
        let (refusal, _) = forge.forming_refusal(repository, case.branch).expect("the refusal is kept");
        let forge::FormingRefusal::Jig { number: kept, why, retry } = &refusal.cause else {
            panic!("jig's refusal: {refusal:?}")
        };
        assert_eq!(*kept, number);
        assert_eq!(why.as_ref(), case.reason);
        assert_eq!(*retry, Wall::from_nanos(env.wall.as_nanos() + env.limits.forge.queue_window.as_nanos()));
        let (_, _, again) = forming::refused(&forge, &env, repository, row, case.why);
        assert!(again.is_none(), "the refusal is logged once");
        forge::step(
            &mut forge,
            &clock,
            forge::Event::TrainRefusal { repository, branch: case.branch.into(), cause: None },
            &mut out,
        );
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
