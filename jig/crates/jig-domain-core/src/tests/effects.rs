//! Effects tests.
use crate::{Output, engine::Request};
use jig_domain_contract as contract;
pub(in crate::tests) mod deployment_connectors;
pub(in crate::tests) mod hold_origin;

#[test]
fn saved_lifecycle_projections_take_holds_and_ended_positions_but_not_attempts() {
    use crate::{CoreRecord, MilestoneId, ProjectionRecord, Record, Write};
    use jig_domain_tasks as tasks;
    use skein_lib::{Env, List, Queue, Time, Wall};
    let (mut core, limits) = super::make_tree();
    let mut ended = core.tasks.task(2).unwrap().clone();
    ended.phase = tasks::Phase::Ended(tasks::Ending::Failed { reason: Box::new([]) });
    ended.milestone = 29;
    ended.ended_at = Some(Wall::from_nanos(17));
    let held = tasks::Held {
        was: tasks::Was::Active(tasks::Active::Running { attempt: 3 }),
        why: tasks::Hold::Stopped,
        source: None,
    };
    let phase = tasks::Phase::Held { was: held.was.clone(), why: held.why, source: None };
    let rows = [
        tasks::Stored::Attempt(tasks::AttemptRow {
            sources: None,
            task: 2,
            attempt: 3,
            claimed: None,
            started: None,
            ended: None,
            end: None,
            phases: None,
        }),
        tasks::Stored::Hold(tasks::HoldRow { task: 2, position: 23, at: Wall::from_nanos(11), held }),
        tasks::Stored::Ended(Box::new(ended.clone())),
    ];
    let before = core.effects.projections().get(&1).unwrap().milestones.len();
    let mut feeds = List::with_capacity(2);
    for (index, row) in rows.into_iter().enumerate() {
        let mut saved = Queue::uncapped();
        saved.push(tasks::Request::Save { record: row });
        let out = crate::routing::task::tag_task_outputs(
            &mut core,
            &Env { now: Time::ZERO, wall: Wall::from_nanos(19), limits },
            saved,
        );
        for request in &out {
            if let Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Projection(
                ProjectionRecord::Milestone { milestone, .. },
            ))))) = request
            {
                feeds.push(milestone.clone()).unwrap();
            }
        }
        if index == 0 {
            assert!(feeds.is_empty());
            assert_eq!(core.effects.projections().get(&1).unwrap().milestones.len(), before);
        }
    }
    assert_eq!(feeds.len(), 2);
    assert_eq!(feeds.get(0).unwrap().identity, MilestoneId::Lifecycle { task: 2, position: 23 });
    assert_eq!(feeds.get(0).unwrap().phase, Some(phase));
    assert_eq!(feeds.get(1).unwrap().identity, MilestoneId::Lifecycle { task: 2, position: ended.milestone });
    assert_eq!(feeds.get(1).unwrap().phase, Some(ended.phase));
}

#[test]
fn saving_a_projection_preserves_neighbours_when_updating_or_appending() {
    use crate::{ProjectionTask, effects::projections};
    use jig_domain_tasks as tasks;
    use skein_lib::{List, Queue};

    let (mut core, limits) = super::make_tree();
    let mut row = core.tasks.task(2).unwrap().clone();
    row.spec.words = b"Changed task".as_slice().into();
    row.phase = tasks::Phase::Waiting;
    for number in [2, 5] {
        row.number = number;
        let next = ProjectionTask {
            number,
            requester: row.requester,
            words: row.spec.words.clone(),
            phase: row.phase.clone(),
        };
        let state = core.effects.projection_mut(1).unwrap();
        state.changed = false;
        let mut expected = List::with_capacity(limits.tasks.tree_tasks);
        let mut retained = List::with_capacity(limits.tasks.tree_tasks);
        let mut found = false;
        for (index, old) in state.plan.iter().enumerate() {
            if old.number == number {
                expected.push(next.clone()).unwrap();
                found = true;
            } else {
                expected.push(old.clone()).unwrap();
                retained.push((index, old.words.as_ptr())).unwrap();
            }
        }
        if !found {
            expected.push(next.clone()).unwrap();
        }
        let mut out = Queue::uncapped();
        projections::save(&mut core, &limits, &row, &mut out);
        let state = core.effects.projections().get(&1).unwrap();
        assert_eq!(state.plan.as_ref(), expected.as_slice(), "task {number}");
        assert!(state.changed, "task {number} changed its projection");
        for (index, words) in &retained {
            let neighbour = state.plan.get(*index).unwrap();
            assert_eq!(neighbour.words.as_ptr(), *words, "task {number} copied neighbour {}", neighbour.number);
        }
        while out.pop().is_some() {}
        core.effects.projection_mut(1).unwrap().changed = false;
        projections::save(&mut core, &limits, &row, &mut out);
        assert!(!core.effects.projections().get(&1).unwrap().changed, "identical save leaves task {number} unchanged");
        assert!(out.is_empty());
    }
}

fn projection_puts(out: &mut skein_lib::Queue<Output>) -> Box<[crate::ProjectionRecord]> {
    let mut rows = skein_lib::List::uncapped();
    while let Some(request) = out.pop() {
        let Output::Port(Request::Write(crate::Write::Save(crate::Record::Core(crate::CoreRecord::Projection(row))))) =
            request
        else {
            panic!("only projection puts: {request:?}")
        };
        rows.push(row).expect("uncapped test rows");
    }
    rows.into_boxed()
}

fn projection_keys(rows: &[crate::ProjectionRecord]) -> Box<[crate::ProjectionKey]> {
    let mut keys = skein_lib::List::uncapped();
    for row in rows {
        keys.push(row.key()).expect("uncapped test keys");
    }
    keys.into_boxed()
}

#[test]
fn projection_saves_put_only_new_or_changed_parts() {
    use crate::{ProjectionKey as K, ProjectionRecord as R, effects::projections};
    use jig_domain_tasks as tasks;
    use skein_lib::Queue;
    let (mut core, limits) = super::make_tree();
    let goal = core.tasks.task(1).unwrap().clone();
    core.effects.take_projection(1).unwrap();
    let mut out = Queue::uncapped();
    projections::save(&mut core, &limits, &goal, &mut out);
    let rows = projection_puts(&mut out);
    assert_eq!(
        projection_keys(&rows).as_ref(),
        [K::GoalWords(1), K::Task { goal: 1, task: 1 }, K::TaskWords { goal: 1, task: 1 }, K::Goal(1)]
    );
    let R::GoalWords { words, .. } = &rows[0] else { panic!("goal words") };
    assert_eq!(words, &goal.spec.words);
    let R::GoalHot { goal: hot, changed, .. } = &rows[3] else { panic!("hot header") };
    assert!(*changed);
    assert_eq!(hot, &core.effects.projections().get(&1).unwrap().goal.hot());

    let mut task = core.tasks.task(2).unwrap().clone();
    task.number = 9;
    core.effects.projection_mut(1).unwrap().changed = false;
    projections::save(&mut core, &limits, &task, &mut out);
    let rows = projection_puts(&mut out);
    assert_eq!(
        projection_keys(&rows).as_ref(),
        [K::Task { goal: 1, task: 9 }, K::TaskWords { goal: 1, task: 9 }, K::Goal(1)]
    );
    let R::TaskWords { words, .. } = &rows[1] else { panic!("task words") };
    assert_eq!(words, &task.spec.words);
    projections::save(&mut core, &limits, &task, &mut out);
    assert!(out.is_empty(), "a save with no projected change puts nothing");

    task.phase = tasks::Phase::Active(tasks::Active::Claimed { attempt: 7 });
    projections::save(&mut core, &limits, &task, &mut out);
    let rows = projection_puts(&mut out);
    assert_eq!(rows.len(), 1);
    let R::TaskHot { goal: 1, task: hot } = &rows[0] else { panic!("hot task") };
    assert_eq!(hot.number, 9);
    assert_eq!(hot.phase, task.phase);
    core.effects.projection_mut(1).unwrap().changed = false;
    task.phase = tasks::Phase::Waiting;
    projections::save(&mut core, &limits, &task, &mut out);
    assert_eq!(projection_keys(&projection_puts(&mut out)).as_ref(), [K::Task { goal: 1, task: 9 }, K::Goal(1)]);

    task.spec.words = b"amended words".as_slice().into();
    projections::save(&mut core, &limits, &task, &mut out);
    assert_eq!(
        projection_puts(&mut out).as_ref(),
        &[R::TaskWords { goal: 1, task: 9, words: task.spec.words.clone() }]
    );
    projections::save(&mut core, &limits, &task, &mut out);
    assert!(out.is_empty());
}

#[test]
fn projection_feed_writes_hot_header_and_last_settlement_erases_every_part() {
    use crate::{
        CoreKey, CoreRecord, Key, MilestoneId, Output, ProjectionKey as K, ProjectionMilestone, ProjectionRecord as R,
        Record, Write, effects::projections,
    };
    use jig_domain_tasks as tasks;
    use skein_lib::{Env, Queue, Time, Wall};
    let (core, limits) = super::tree_core_with_capabilities(Box::new([]), Box::new([]), &[], &[1]);
    let (mut core, limits) = (super::make_tree_in(core, &limits), limits);
    let mut out = Queue::uncapped();
    let milestone = ProjectionMilestone {
        identity: MilestoneId::Lifecycle { task: 2, position: 900 },
        phase: None,
        change: None,
        words: b"history".as_slice().into(),
    };
    projections::history(&mut core, &limits, 2, milestone.clone(), &mut out);
    while out.pop().is_some() {}
    let state = core.effects.projection_mut(1).unwrap();
    state.goal.phase = tasks::Phase::Ended(tasks::Ending::Failed { reason: Box::new([]) });
    state.fed_at = None;
    let plan = state.plan.clone();
    let history_key = projections::milestone_key(1, milestone.identity);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = projections::finish_decision(&mut core, &env);
    let mut keys = skein_lib::List::uncapped();
    let mut feeds = 0_u32;
    while let Some(request) = out.pop() {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Write(Write::Erase(Key::Core(CoreKey::Projection(key))))) => {
                assert_eq!(key, history_key);
            }
            Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Projection(row))))) => {
                let R::GoalHot { changed: false, fed_at: Some(_), .. } = &row else { panic!("fed hot header") };
                keys.push(row.key()).expect("uncapped test keys");
            }
            Output::Port(Request::Ask(
                contract::Connector(connector),
                contract::Ask::Projections(contract::projections::Ask::Project { feed, .. }),
            )) => {
                assert_eq!(connector, 1);
                assert_eq!(feed.plan, plan);
                assert_eq!(feed.milestones.as_ref(), core::slice::from_ref(&milestone));
                assert!(feed.closing);
                feeds += 1;
            }
            other @ (Output::Port(
                Request::Write(_) | Request::Ask(..) | Request::AskDecided(..) | Request::Held(_) | Request::Now(_),
            )
            | Output::Host(_)) => {
                panic!("feed decision: {other:?}")
            }
        }
    }
    assert_eq!(keys.as_slice(), &[K::Goal(1)]);
    assert_eq!(feeds, 1);
    projections::settled(&mut core, 1, 2, &mut out);
    assert!(out.is_empty(), "connector without a projection cannot settle one");
    projections::settled(&mut core, 1, 1, &mut out);
    assert!(!core.effects.projections().contains_key(&1));
    let mut erased = skein_lib::List::uncapped();
    while let Some(request) = out.pop() {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Write(Write::Erase(Key::Core(CoreKey::Projection(key))))) => {
                erased.push(key).expect("uncapped test erasures");
            }
            Output::Port(Request::Ask(
                contract::Connector(1),
                contract::Ask::Projections(contract::projections::Ask::Forget { goal: 1 }),
            )) => {}
            other @ (Output::Port(
                Request::Write(_) | Request::Ask(..) | Request::AskDecided(..) | Request::Held(_) | Request::Now(_),
            )
            | Output::Host(_)) => {
                panic!("last settlement: {other:?}")
            }
        }
    }
    let mut expected = skein_lib::List::uncapped();
    expected.push(K::Goal(1)).unwrap();
    expected.push(K::GoalWords(1)).unwrap();
    for task in &plan {
        expected.push(K::Task { goal: 1, task: task.number }).unwrap();
        expected.push(K::TaskWords { goal: 1, task: task.number }).unwrap();
    }
    let mut expected = expected.into_boxed();
    let mut erased = erased.into_boxed();
    expected.sort();
    erased.sort();
    assert_eq!(erased, expected);
    assert!(!core.effects.projections().contains_key(&1));
}

const GOAL: u64 = 1;
const PERSON: super::tasks::Party = super::tasks::Party::Person(1);
const GATHERING: super::tasks::Executor =
    super::tasks::Executor::Procedure { connector: crate::RECURRING, code: crate::GATHERING };

fn projected_goal(
    core: &mut crate::Core,
    env: &skein_lib::Env<crate::Limits>,
) -> (contract::projections::ProjectionFeed, contract::projections::ProjectionGoalContext) {
    let mut out = crate::effects::projections::finish_decision(core, env);
    let mut projected = None;
    while let Some(request) = out.pop() {
        if let Output::Port(Request::Ask(
            contract::Connector(1),
            contract::Ask::Projections(contract::projections::Ask::Project { feed, context }),
        )) = request
        {
            assert_eq!(feed.goal.number, GOAL);
            let context = context.expect("this decision still knows the projected goal");
            assert_eq!(context.phase, feed.goal.phase);
            assert!(projected.replace((*feed, *context)).is_none(), "one feed per goal");
        }
    }
    projected.expect("the decision projects the goal")
}

#[test]
fn a_live_projection_names_the_goals_executor() {
    use super::{Env, Time, Wall, fixtures, new_row, tasks, tree_core_with_capabilities};
    for executor in [GATHERING, tasks::Executor::Agent { charter: 1 }] {
        let (mut core, limits) = tree_core_with_capabilities(Box::new([]), Box::new([]), &[], &[1]);
        let period = tasks::Funder::Period { project: 1, period: 1 };
        let mut goal = new_row(&core, GOAL, period, Some(1));
        goal.executor = executor;
        if executor == GATHERING {
            goal.flags.ended_by = tasks::EndedBy::Requester;
        }
        fixtures::make_batch(&mut core, &limits, PERSON, Box::new([goal]));
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let (feed, context) = projected_goal(&mut core, &env);
        assert!(!feed.closing);
        assert_eq!(context.executor, executor);
    }
}

#[test]
fn a_gatherings_closing_feed_carries_its_ended_context() {
    use super::{CoreEvent, Env, Record, ReplyTo, Time, Token, Wall, Write, fixtures, new_row, step, tasks};
    const CHILD: u64 = 2;
    const AT: Wall = Wall::from_nanos(31);
    const COUNTS: tasks::Endings = tasks::Endings { done: 0, failed: 0, cancelled: 1 };
    let (mut core, limits) = super::tree_core_with_capabilities(Box::new([]), Box::new([]), &[], &[1]);
    let mut goal = new_row(&core, GOAL, tasks::Funder::Period { project: 1, period: 1 }, Some(1));
    goal.executor = GATHERING;
    goal.flags.ended_by = tasks::EndedBy::Requester;
    fixtures::make_batch(&mut core, &limits, PERSON, Box::new([goal]));
    let child = new_row(&core, CHILD, tasks::Funder::Task(GOAL), None);
    super::send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: true,
            maker: Some(1),
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(1)),
            creator: tasks::Party::Task(GOAL),
            batch: Box::new([child]),
        },
    );
    assert!(core.tasks.task(CHILD).is_some(), "the gathering's delegate was made");
    let env = Env { now: Time::ZERO, wall: AT, limits };
    drop(step(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(1)),
            by: tasks::Party::Task(GOAL),
            operation: tasks::Cancel { task: CHILD, reason: Box::new([]), grace: None, message: None },
        }),
    ));
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Conclude { reply_to: ReplyTo::new(Token::new(2)), by: 1, task: GOAL }),
    );
    let mut ended = None;
    while let Some(request) = out.pop() {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Ended(row))))) = request {
            assert_eq!(row.number, GOAL);
            assert!(ended.replace(row).is_none());
        }
    }
    let ended = ended.expect("the gathering ended in the decision");
    assert!(core.tasks.task(GOAL).is_none());
    let (feed, context) = projected_goal(&mut core, &env);
    assert!(feed.closing);
    assert_eq!(context.phase, ended.phase);
    assert_eq!((context.executor, context.phase_since, context.ended_delegates), (GATHERING, AT, COUNTS));
    assert_eq!(context.numbers, ended.numbers);
}
