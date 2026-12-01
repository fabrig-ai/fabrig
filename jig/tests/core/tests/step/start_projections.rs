//! Direct started-start projection rows become ordinary serving feeds.
use jig_core_kit::fixtures::start::{Exchange, Start};
use jig_domain_contract as jig;
use jig_domain_core::test_access;
use jig_domain_core::{
    self as core,
    engine::{self, Engine, Peer, application},
    start::Phase,
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, Time, Wall};

fn start() -> Start {
    let limits = jig_test_profile::limits().engine;
    let configuration = jig_test_profile::config(411);
    let declarations = configuration.declarations();
    let engine = Engine::new(configuration.core, &declarations, &limits).expect("configured projection connectors");
    let mut h = Start::new(engine, Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, false);
    let mut header = test_access::core(&h.engine).counters.deployment();
    header.commits = 1;
    h.deployment(header);
    h
}

fn row(h: &mut Start, row: core::ProjectionRecord) {
    h.record(core::Record::Core(core::CoreRecord::Projection(row)));
    assert!(h.next.is_some(), "row is kept");
}

fn link(h: &mut Start) {
    h.link();
    for _ in 0..h.out.len() {
        let output = h.out.pop().expect("start output");
        if !matches!(
            output,
            core::Request::Now(Peer::Application(
                application::Out::Workers(_)
                    | application::Out::Providers(_)
                    | application::Out::SettingsRestored { .. }
                    | application::Out::SettingsBrought(_),
            ))
        ) {
            h.out.push(output);
        }
    }
}

fn closing() -> tasks::Phase {
    tasks::Phase::Closing(tasks::Closing {
        stage: tasks::Stage::Effects,
        ending: tasks::Ending::Failed { reason: Box::new([]) },
    })
}
fn goal(pending: Box<[u16]>) -> core::ProjectionRecord {
    core::ProjectionRecord::GoalHot {
        goal: core::ProjectionGoalHot { number: 17, project: people::DEPLOYMENT, priority: 3, phase: closing() },
        pending,
        changed: true,
        fed_at: None,
    }
}
fn piece() -> core::ProjectionRecord {
    core::ProjectionRecord::TaskHot {
        goal: 17,
        task: core::ProjectionTaskHot { number: 18, requester: tasks::Party::Task(17), phase: closing() },
    }
}

#[test]
fn early_pieces_and_pending_closing_header_become_a_serving_feed() {
    let mut h = start();
    let task = piece();
    let milestone = core::ProjectionMilestone {
        identity: core::MilestoneId::Lifecycle { task: 18, position: 0 },
        phase: None,
        change: None,
        words: b"stored milestone".as_slice().into(),
    };
    row(&mut h, task.clone());
    row(&mut h, core::ProjectionRecord::TaskWords { goal: 17, task: 18, words: b"child".as_slice().into() });
    row(&mut h, core::ProjectionRecord::Milestone { goal: 17, milestone: milestone.clone() });
    let pending = Box::<[u16]>::from(test_access::core(&h.engine).config.connectors());
    let header = goal(pending.clone());
    row(&mut h, header.clone());
    row(&mut h, core::ProjectionRecord::GoalWords { goal: 17, task: 17, words: b"goal".as_slice().into() });
    assert_eq!(test_access::core(&h.engine).start_failure(), None);
    link(&mut h);
    h.assert_phase(Phase::Sweep);
    assert!(h.out.is_empty());
    h.advance();
    h.assert_phase(Phase::Switch);
    h.advance();
    h.assert_phase(Phase::Wires);
    assert!(matches!(h.next, Some(Exchange::Commit(_))), "Wires waits for release");
    h.advance();
    assert!(h.phases.contains(&Some(Phase::AdoptRuns)));
    let mut output = Queue::uncapped();
    engine::finish(&mut h.engine, &h.env, &mut output);
    let mut feeds = 0;
    while let Some(request) = output.pop() {
        if let core::Request::Ask(
            jig_domain_contract::Connector(connector),
            jig::Ask::Projections(jig::projections::Ask::Project { feed, .. }),
        ) = request
        {
            assert!(pending.contains(&connector));
            let core::ProjectionRecord::GoalHot { goal, .. } = &header else { unreachable!() };
            let core::ProjectionRecord::TaskHot { task, .. } = &task else { unreachable!() };
            assert_eq!(feed.goal, goal.clone().join(b"goal".as_slice().into()));
            assert_eq!(feed.plan.as_ref(), &[task.clone().join(b"child".as_slice().into())]);
            assert_eq!(feed.milestones.as_ref(), std::slice::from_ref(&milestone));
            feeds += 1;
        }
    }
    assert_eq!(feeds, pending.len());
}

#[test]
fn an_orphan_stays_loaded_until_the_link_step() {
    let mut h = start();
    row(&mut h, piece());
    assert_eq!(test_access::core(&h.engine).start_failure(), None);
    let expected = core::start::Failure::Link {
        record: core::Key::Core(core::CoreKey::Projection(core::ProjectionKey::Task { goal: 17, task: 18 })),
        linked: core::Linked::Record(core::Key::Core(core::CoreKey::Projection(core::ProjectionKey::Goal(17)))),
    };
    link(&mut h);
    h.refused(Phase::Link, &expected);
    assert_eq!(test_access::core(&h.engine).start_failure(), Some(expected));
    assert_eq!(test_access::core(&h.engine).start_phase(), Some(Phase::Link));
    assert!(h.out.is_empty());
}

#[test]
fn a_fit_refusal_names_the_stored_projection_key() {
    let mut h = start();
    let limit = h.env.limits.tasks.spec_bytes;
    let row = core::ProjectionRecord::GoalWords {
        goal: 17,
        task: 17,
        words: vec![b'x'; skein_lib::length::usize_of(limit + 1)].into_boxed_slice(),
    };
    let key = core::Key::Core(core::CoreKey::Projection(row.key()));
    h.record(core::Record::Core(core::CoreRecord::Projection(row)));
    assert!(h.next.is_none(), "row was refused");
    let expected = core::start::Failure::LiveSet {
        set: core::start::LiveSet::Projections,
        key,
        held: u64::from(limit) + 1,
        limit: u64::from(limit),
    };
    assert_eq!(test_access::core(&h.engine).start_failure(), Some(expected.clone()));
    h.refused(Phase::LoadCore, &expected);
}
