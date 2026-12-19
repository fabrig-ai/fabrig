//! What a chat's copy shows of the work its accepted offers started: each row is a fact joined to the copy and the
//! view the copy then delivers, as a read and as its watch (`a_copy_watch_delivers_the_same_view_as_its_read`).
use super::*;
use temper_engine_domain_forge_change::{Gate, GateKind, State as ChangeState};

const WAY: &[u8] = b"change";
const GATE: u64 = 4;
/// A task number the engine has no row of.
const ABSENT: u64 = 1000;

/// The work a chat's accepted offer started: the fixture's change, its hold released, where `live`, else a task
/// number the engine has no row of.
fn started(domain: &mut Domain, env: &Env<RootLimits>, holder: u64, change: u64, live: bool) -> u64 {
    let work = if live {
        tasks::step(
            &mut test_access::core_mut(&mut domain.engine).tasks,
            &env.with(env.limits.tasks),
            tasks::Event::Release {
                reply_to: skein_lib::ReplyTo::new(Token::new(999)),
                by: tasks::Party::Person(1),
                operation: tasks::Release { task: change, revision: None, again: None, message: None },
            },
            &mut Queue::uncapped(),
        );
        change
    } else {
        ABSENT
    };
    let mut copy = domain.forge.copy(holder).expect("the holder's copy").clone();
    copy.older_offers =
        Box::new([forge::OlderOffer { number: 1, way: Some(WAY.into()), landing: false, started: Some(work) }]);
    copy.change = None;
    restore(domain, env, forge::Stored::Copy(Box::new(copy)));
    work
}

fn restore(domain: &mut Domain, env: &Env<RootLimits>, record: forge::Stored) {
    restore_forge(domain, &crate::translate::environment_forge(env), record);
}

fn change_of(work: u64, state: ChangeState, ending: Option<forge::Ending>) -> forge::ChangeRow {
    let mut row = change_row::change_row(Some(7));
    row.task = work;
    row.change.task = work;
    row.repository.forge = 1;
    row.change.state = state;
    row.change.gates = Box::new([Gate {
        number: GATE,
        kind: GateKind::Agent,
        blocking: true,
        freshness: temper_engine_domain_forge_change::Freshness::Exact,
        eager: false,
    }]);
    row.ending = ending;
    row
}

fn red_of(goal: u64) -> forge::Red {
    forge::Red {
        goal,
        key: b"missing-tests".as_slice().into(),
        head: Box::new([0xab; 20]),
        why: b"The tests fail".as_slice().into(),
        by: forge::Filer::Task(goal),
        at: 1,
        generation: 1,
    }
}

fn milestone_of(work: u64, done: u32, failed: u32, closed: u32) -> forge::MilestoneRow {
    forge::MilestoneRow {
        project: PROJECT,
        task: work,
        name: b"Ship it".as_slice().into(),
        last_landing: None,
        ended: Some(forge::MilestoneEnd {
            at: Wall::EPOCH,
            outcome: forge::MilestoneOutcome::Ended,
            done,
            failed,
            closed,
            spent: 0,
        }),
    }
}

/// The started work the copy of `holder` shows, read by a project observer.
fn shown(domain: &mut Domain, env: &Env<RootLimits>, holder: u64) -> Box<[forge::CopyStartedView]> {
    let scope = ApplicationScope::Project(PROJECT);
    let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::Copy(Some(copy)), .. } =
        read_forge(domain, env, READ_SIGN_IN, scope, crate::ForgeRead::Copy { task: holder })
    else {
        panic!("a project observer reads the copy");
    };
    copy.started
}

/// A fact joined to the copy, the work's own task being live or not, and the row the copy then shows for it.
struct Row {
    fact: &'static str,
    live: bool,
    facts: fn(u64) -> Box<[forge::Stored]>,
    state: &'static [u8],
    reds: usize,
    milestone: Option<(u32, u32)>,
}

fn change(work: u64, state: ChangeState, ending: Option<forge::Ending>) -> Box<[forge::Stored]> {
    Box::new([forge::Stored::Change(Box::new(change_of(work, state, ending)))])
}

#[test]
fn a_copy_shows_the_work_its_offer_started_by_the_fact_joined_to_it() {
    let rows = [
        Row {
            fact: "a change open into the landing branch",
            live: true,
            facts: |work| change(work, ChangeState::Producing { requested: false }, None),
            state: b"landing",
            reds: 0,
            milestone: None,
        },
        Row {
            fact: "that change asking a blocking review of its head",
            live: true,
            facts: |work| change(work, ChangeState::Gating { head: [1; 32], asked: Box::new([GATE]) }, None),
            state: b"in review",
            reds: 0,
            milestone: None,
        },
        Row {
            fact: "that change landed, its task gone",
            live: false,
            facts: |work| change(work, ChangeState::Ended, Some(forge::Ending::Landed)),
            state: b"landed",
            reds: 0,
            milestone: None,
        },
        Row {
            fact: "that change cancelled, its task gone",
            live: false,
            facts: |work| change(work, ChangeState::Ended, Some(forge::Ending::Cancelled)),
            state: b"cancelled",
            reds: 0,
            milestone: None,
        },
        Row {
            fact: "that change failed, its task gone",
            live: false,
            facts: |work| {
                change(work, ChangeState::Ended, Some(forge::Ending::Failed { line: b"hook".as_slice().into() }))
            },
            state: b"failed",
            reds: 0,
            milestone: None,
        },
        Row {
            fact: "a red its goal recorded",
            live: true,
            facts: |goal| Box::new([forge::Stored::Red(red_of(goal))]),
            state: b"working",
            reds: 1,
            milestone: None,
        },
        Row {
            fact: "no red, the goal having ended it",
            live: true,
            facts: |_| Box::default(),
            state: b"working",
            reds: 0,
            milestone: None,
        },
        Row {
            fact: "a milestone ended with one goal landed of three",
            live: false,
            facts: |work| Box::new([forge::Stored::Milestone(milestone_of(work, 1, 1, 1))]),
            state: b"ended",
            reds: 0,
            milestone: Some((3, 1)),
        },
    ];
    for row in rows {
        let (mut domain, env, holder, change) = paired(Some(Role::Observer), IMMEDIATE);
        let work = started(&mut domain, &env, holder, change, row.live);
        for fact in (row.facts)(work) {
            restore(&mut domain, &env, fact);
        }
        let shown = shown(&mut domain, &env, holder);
        let [view] = shown.as_ref() else { panic!("{}: one started offer: {shown:?}", row.fact) };
        assert_eq!((view.offer, view.task, view.way.as_ref()), (1, work, WAY), "{}", row.fact);
        assert_eq!(view.state.as_ref(), row.state, "{}", row.fact);
        assert_eq!(!view.title.is_empty(), row.live, "{}: the title of a task the engine still has", row.fact);
        assert_eq!(view.reds.len(), row.reds, "{}", row.fact);
        for red in &view.reds {
            assert_eq!((red.goal, red.key.as_ref()), (work, b"missing-tests".as_slice()), "{}", row.fact);
        }
        let milestone = match &view.milestone {
            Some(progress) => Some((progress.goals, progress.landed)),
            None => None,
        };
        assert_eq!(milestone, row.milestone, "{}", row.fact);
    }
}
