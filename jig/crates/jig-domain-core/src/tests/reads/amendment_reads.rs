//! Loaded-place admission and its transient reads, scripted by an ordinary Rust parent.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::wildcard_enum_match_arm,
    reason = "unit tests build fixtures and inspect selected child events"
)]
use crate::engine::host::Assemble;
use crate::{
    routing::party::amendment_reads::{Evidence, missing},
    tests::*,
};
use jig_domain_contract::ops;

const PROJECT: u32 = 1;
const AMENDER: u64 = 1;
const TARGET: u64 = 2;
const LIVE_ANCESTOR: u64 = 4;
const DEPENDENCY: u64 = 12;
const ENDED_PARENT: u64 = 13;
const OTHER_ROOT: u64 = 14;
const PERSON: u64 = 99;

fn place(number: u64, requester: tasks::Party, root: u64, depth: u32) -> tasks::DependencyPlace {
    tasks::DependencyPlace { number, project: PROJECT, requester, root, depth, status: tasks::Status::Done }
}

fn loaded_places(limits: &Limits, places: &[tasks::DependencyPlace]) -> Evidence {
    let mut evidence = Evidence::new(&limits.tasks);
    for &row in places {
        evidence.loaded.push(row.number).unwrap();
        evidence.places.push(row).unwrap();
    }
    evidence
}

fn tree_without_project_reading() -> (Core, Limits) {
    let (mut core, limits) = make_tree();
    // The root requester is the fixture's only project role holder.
    people::step(
        &mut core.people,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
        people::Event::Roles { project: PROJECT, holdings: Box::new([]) },
        &mut Queue::uncapped(),
    );
    (core, limits)
}

#[test]
fn amendment_loads_stop_at_the_amenders_tree_boundary() {
    let (core, limits) = tree_without_project_reading();
    let delegate = place(DEPENDENCY, tasks::Party::Task(AMENDER), AMENDER, 1);
    let descendant = place(DEPENDENCY, tasks::Party::Task(ENDED_PARENT), AMENDER, 2);
    for (label, places, expected) in [
        ("first load", vec![], Some(DEPENDENCY)),
        ("former delegate", vec![delegate], None),
        ("ended requester", vec![descendant], Some(ENDED_PARENT)),
        ("complete chain", vec![descendant, place(ENDED_PARENT, tasks::Party::Task(AMENDER), AMENDER, 1)], None),
        ("first live ancestor", vec![place(DEPENDENCY, tasks::Party::Task(LIVE_ANCESTOR), AMENDER, 2)], None),
        ("different root", vec![tasks::DependencyPlace { root: OTHER_ROOT, ..descendant }], None),
        ("above depth", vec![tasks::DependencyPlace { depth: 0, ..descendant }], None),
        ("requester at amender depth", vec![tasks::DependencyPlace { depth: 1, ..descendant }], None),
    ] {
        let evidence = loaded_places(&limits, &places);
        assert_eq!(
            missing(&core, &limits.tasks, tasks::Party::Task(AMENDER), TARGET, Some(&[DEPENDENCY]), &evidence),
            expected,
            "{label}"
        );
    }
}

#[test]
fn project_reading_skips_the_ended_requester_load() {
    let (core, limits) = make_tree();
    let descendant = place(DEPENDENCY, tasks::Party::Task(ENDED_PARENT), AMENDER, 2);
    let evidence = loaded_places(&limits, &[descendant]);
    assert_eq!(
        missing(&core, &limits.tasks, tasks::Party::Task(AMENDER), TARGET, Some(&[DEPENDENCY]), &evidence),
        None
    );
}

#[test]
fn a_persons_load_uses_its_row_or_its_root() {
    let (core, limits) = make_tree();
    let ended = place(DEPENDENCY, tasks::Party::Task(ENDED_PARENT), OTHER_ROOT, 2);
    for (label, places, expected) in [
        ("own request", vec![tasks::DependencyPlace { requester: tasks::Party::Person(PERSON), ..ended }], None),
        ("live root", vec![tasks::DependencyPlace { root: AMENDER, ..ended }], None),
        ("ended root", vec![ended], Some(OTHER_ROOT)),
        ("root loaded", vec![ended, place(OTHER_ROOT, tasks::Party::Person(PERSON), OTHER_ROOT, 0)], None),
        ("row is root", vec![tasks::DependencyPlace { root: DEPENDENCY, ..ended }], None),
    ] {
        let evidence = loaded_places(&limits, &places);
        assert_eq!(
            missing(&core, &limits.tasks, tasks::Party::Person(PERSON), TARGET, Some(&[DEPENDENCY]), &evidence),
            expected,
            "{label}"
        );
    }
}

const ATTEMPT: u64 = 7;
const CALL: CallKey = CallKey { task: AMENDER, attempt: ATTEMPT, completion: 1, position: 0 };
const TOKEN: Token = Token::new(77);

fn agent_read(core: &mut Core, limits: &Limits) -> Token {
    core.proofs
        .insert(AMENDER, RunProof::claimed(AMENDER, ATTEMPT, ATTEMPT, None, jig_domain_fleet::HostKind::Worker))
        .unwrap();
    let mut edit = fixtures::unchanged(b"dependency");
    edit.dependencies = Some(Box::new([DEPENDENCY]));
    let out = watch_outputs(
        core,
        limits,
        Event::run_act(
            CALL,
            ReplyTo::new(TOKEN),
            1,
            ops::Op::Amend {
                task: TARGET,
                revision: 0,
                change: ops::Amending::Tasks { amendment: Box::new(edit), keep_parameters: false },
            },
            None,
        ),
    );
    runs::result_reads::requested(&out, DEPENDENCY)
}

#[test]
fn busy_and_stale_amendment_loads_leave_the_target_unchanged() {
    for (label, busy, pending, proof, expected_answer) in [
        ("store busy", true, true, true, true),
        ("call gone", false, false, true, false),
        ("run gone", false, true, false, false),
    ] {
        let (mut core, limits) = make_tree();
        let before = core.tasks.task(TARGET).unwrap().clone();
        let request = agent_read(&mut core, &limits);
        if !pending {
            core.pending_calls.remove(&CALL);
        }
        if !proof {
            core.proofs.remove(&AMENDER);
        }
        let out = watch_store_outputs(&mut core, &limits, ended_answer(request, None, busy));
        let answer = out.iter().find_map(|request| match request {
            Request::Held(held) => match held.as_ref() {
                Held::Hosting(Assemble::Answer { part, .. }) => Some(part),
                _ => None,
            },
            _ => None,
        });
        assert_eq!(answer.is_some(), expected_answer, "{label}");
        if let Some(answer) = answer {
            assert_eq!(
                answer,
                &CallPart::ControlRefused(tasks::Problem::new(Some(TARGET), tasks::Refusal::Busy)),
                "{label}"
            );
        }
        assert_eq!(core.tasks.task(TARGET), Some(&before), "{label}");
        assert!((core.result_read_flights() == 0), "{label}");
    }
}

#[test]
fn owner_cleanup_drops_all_waiting_amendments_and_late_answers() {
    let (mut core, limits) = make_tree();
    let request = agent_read(&mut core, &limits);
    // Use the same owner cleanup as preparation and run departure.
    crate::routing::run::results::clear(&mut core, AMENDER);
    assert_eq!(core.result_read_flights(), 0);
    assert!(!core.pending_calls.contains_key(&CALL));
    let out = watch_store_outputs(&mut core, &limits, ended_answer(request, None, false));
    assert!(out.is_empty());
    assert!(!core.call_parts.contains_key(&CALL));
}

#[test]
fn a_replay_loads_an_ancestor_that_has_ended_meanwhile() {
    let (mut core, limits) = tree_without_project_reading();
    let descendant = place(DEPENDENCY, tasks::Party::Task(LIVE_ANCESTOR), AMENDER, 2);
    let evidence = loaded_places(&limits, &[descendant]);
    assert_eq!(
        missing(&core, &limits.tasks, tasks::Party::Task(AMENDER), TARGET, Some(&[DEPENDENCY]), &evidence),
        None
    );
    let rows = [AMENDER, TARGET].map(|number| core.tasks.task(number).unwrap().clone());
    fixtures::restore(&mut core, &limits, Box::new(rows));
    assert_eq!(
        missing(&core, &limits.tasks, tasks::Party::Task(AMENDER), TARGET, Some(&[DEPENDENCY]), &evidence),
        Some(LIVE_ANCESTOR)
    );
}
