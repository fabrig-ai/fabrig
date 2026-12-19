//! Projection and priority commands after the root binds a goal's topics.
use alloc::boxed::Box;
use forge::routing::{decimal, goal_phase, projection_phase};
use jig_domain_contract::{Connector, Up, projections};
use jig_domain_core::ProjectionFeed;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, List, Queue};
use temper_engine_domain_boundary::routing::Work;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_forge_issues as forge_issues;
use temper_engine_domain_limits::Limits;

#[expect(clippy::disallowed_methods, reason = "projection renders already validated task text")]
pub fn project(
    forge: &mut forge::Domain,
    connector_number: u16,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    feed: &ProjectionFeed,
) -> Option<(skein_forge::api::Repository, forge_issues::GoalView)> {
    let goal = &feed.goal;
    let Some(repository) = forge.home(goal.project) else {
        if feed.closing {
            work.push(Work::Connector(
                Connector(connector_number),
                Up::Projections(projections::Up::Settled { goal: goal.number }),
            ));
        }
        return None;
    };
    let provider = repository.provider;
    let Some(text) = core::str::from_utf8(&goal.words).ok() else {
        fail_projection_feed(work, provider, feed);
        return None;
    };
    let title = text.lines().next().unwrap_or(text);
    let bound = skein_lib::usize_of(env.limits.forge.issue_policy.plan_items);
    let children = feed.plan.iter().filter(|child| child.number != goal.number).count();
    let mut plan = List::with_capacity(env.limits.forge.issue_policy.plan_items);
    let individual = if children > bound { bound.saturating_sub(1) } else { children };
    let mut seen = 0usize;
    let mut live = false;
    for child in &feed.plan {
        if child.number == goal.number {
            continue;
        }
        let Some(words) = core::str::from_utf8(&child.words).ok() else {
            fail_projection_feed(work, provider, feed);
            return None;
        };
        if seen < individual {
            plan.push(forge_issues::PlanItem { text: Box::from(words), phase: projection_phase(&child.phase) })
                .expect("bounded prefix");
        } else {
            match child.phase {
                tasks::Phase::Ended(_) => {}
                tasks::Phase::Waiting
                | tasks::Phase::Active(_)
                | tasks::Phase::Closing(_)
                | tasks::Phase::Held { .. } => live = true,
            }
        }
        seen = seen.checked_add(1).expect("bounded plan");
    }
    if children > bound && bound > 0 {
        let count = children.checked_sub(individual).expect("folded children");
        let digits = decimal(u64::try_from(count).expect("bounded plan"));
        let mut words = List::with_capacity(31); // Twenty decimal digits and " more tasks".
        for byte in digits.iter().chain(b" more tasks") {
            words.push(*byte).expect("counted task line");
        }
        let words = words.into_boxed();
        let words = Box::<str>::from(core::str::from_utf8(&words).expect("ASCII summary"));
        plan.push(forge_issues::PlanItem {
            text: words,
            phase: if live { forge_issues::Phase::Active } else { forge_issues::Phase::Done },
        })
        .expect("last summary item");
    }
    let mut milestones = List::with_capacity(u32::try_from(feed.milestones.len()).expect("bounded feed"));
    for milestone in &feed.milestones {
        let kept = match &milestone.phase {
            Some(tasks::Phase::Ended(_) | tasks::Phase::Held { .. }) => true,
            Some(tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_)) | None => false,
        };
        if !kept && milestone.change.is_none() {
            continue;
        }
        let key = match milestone.identity {
            jig_domain_core::MilestoneId::Lifecycle { task, position } => {
                forge_issues::MilestoneKey::Lifecycle { task, position }
            }
            jig_domain_core::MilestoneId::Revision { task, revision } => {
                forge_issues::MilestoneKey::TaskRevision { task, revision }
            }
        };
        let words = core::str::from_utf8(&milestone.words).unwrap_or("Task milestone");
        let words = if words.is_empty() { "Task milestone" } else { words };
        milestones.push(forge_issues::Milestone { key, text: Box::from(words) }).expect("feed capacity");
    }
    let view = forge_issues::GoalView {
        phase: goal_phase(&goal.phase),
        goal: goal.number,
        repository: u64::from(provider.repository),
        title: Box::from(title),
        goal_text: Box::from(text),
        plan: plan.into_boxed(),
        milestones: milestones.into_boxed(),
        finished: if feed.closing { Some(Box::from("Goal finished")) } else { None },
    };
    Some((provider, view))
}

/// Move live changes that follow their goal, independently of its issue projection.
pub fn goal_priorities(forge: &forge::Domain, work: &mut Queue<Work>, feed: &ProjectionFeed) {
    if forge.changes().next().is_none() {
        return;
    }
    let priority = i32::try_from(feed.goal.priority).unwrap_or(i32::MAX);
    for task in &feed.plan {
        let Some(row) = forge.change(task.number) else { continue };
        if row.priority == priority {
            continue;
        }
        if let Some(policy) = &row.way_policy
            && policy.priority.is_some()
        {
            continue;
        }
        match row.change.state {
            forge_change::State::Landed { .. }
            | forge_change::State::Red { .. }
            | forge_change::State::Cleared { .. }
            | forge_change::State::Uncleared { .. }
            | forge_change::State::NoChange { .. }
            | forge_change::State::Ended => continue,
            forge_change::State::Taking { .. }
            | forge_change::State::Producing { .. }
            | forge_change::State::Opening { .. }
            | forge_change::State::Recreating { .. }
            | forge_change::State::Reopening { .. }
            | forge_change::State::Checking { .. }
            | forge_change::State::Judging { .. }
            | forge_change::State::Gating { .. }
            | forge_change::State::CancellingGates { .. }
            | forge_change::State::Ready { .. }
            | forge_change::State::Preparing { .. }
            | forge_change::State::Queued { .. }
            | forge_change::State::First { .. }
            | forge_change::State::Updating { .. }
            | forge_change::State::WaitingProducer { .. }
            | forge_change::State::Resolving { .. }
            | forge_change::State::Repairing { .. }
            | forge_change::State::WaitingCopy { .. }
            | forge_change::State::Landing { .. }
            | forge_change::State::Held { .. } => {}
        }
        work.push(Work::Forge(forge::Event::Priority { task: task.number, priority }));
    }
}

fn fail_projection_feed(work: &mut Queue<Work>, repository: skein_forge::api::Repository, feed: &ProjectionFeed) {
    work.push(Work::Forge(forge::Event::FailProjection { goal: feed.goal.number, repository, closing: feed.closing }));
}

pub fn projection_failed(
    forge: &mut forge::Domain,
    connector_number: u16,
    work: &mut Queue<Work>,
    goal: u64,
    closing: bool,
) {
    if closing {
        forge.projection_settled(goal);
        work.push(Work::Connector(Connector(connector_number), Up::Projections(projections::Up::Settled { goal })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jig_domain_contract::ops::{Active, Party, Phase};
    use jig_domain_contract::projections::{ProjectionGoal, ProjectionTask};
    use skein_lib::{Time, Wall};
    use temper_engine_step_kit::{change_row::change_row, project_charters::owned_repository, start::limits};

    const GOAL: u64 = 5;
    const PRIORITY: i32 = 24;

    fn way(priority: Option<u32>) -> Box<forge::change_way::ChangeWay> {
        use forge::change_way::{ChangeWay, WayRequirements};
        Box::new(ChangeWay {
            producer: None,
            producer_recipe: None,
            producer_doing: None,
            landing: WayRequirements { ci: false, up_to_date: false, approvals: Box::new([]) },
            gates: Box::new([]),
            rules: Box::new([]),
            way: None,
            priority,
            share: None,
        })
    }

    fn feed(plan: &[u64]) -> ProjectionFeed {
        let phase = Phase::Active(Active::Idle);
        let mut tasks = List::with_capacity(8);
        for number in plan {
            let task = ProjectionTask {
                number: *number,
                requester: Party::Task(GOAL),
                words: b"A change".as_slice().into(),
                phase: phase.clone(),
            };
            tasks.push(task).expect("room for the plan");
        }
        ProjectionFeed {
            goal: ProjectionGoal {
                number: GOAL,
                project: 5,
                priority: u32::try_from(PRIORITY).expect("a priority"),
                words: b"A goal".as_slice().into(),
                phase,
            },
            plan: tasks.into_boxed(),
            milestones: Box::new([]),
            closing: false,
        }
    }

    /// One change of the goal's plan: its own priority, the priority its way names, its state, and whether the goal moves it.
    struct Plan {
        task: u64,
        priority: i32,
        own: Option<u32>,
        state: forge_change::State,
        moved: bool,
    }

    fn restore(forge: &mut forge::Domain, env: &Env<Limits>, record: forge::Stored) {
        forge::step(forge, &env.with(env.limits.forge), forge::Event::Restore { record }, &mut Queue::uncapped());
    }

    #[test]
    fn a_goals_priority_moves_the_live_changes_that_follow_it_and_no_other() {
        use forge_change::State;
        let queued = State::Queued { head: [1; 32], ready_since: Wall::EPOCH };
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
        let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
        let mut forge =
            forge::Domain::new(&env.limits.forge, 7, config, &[], &[], false).expect("bounded forge fixture");
        forge.restore_begin(env.wall);
        let plans = [
            // A change that follows its goal moves with it, queued or still checking.
            Plan { task: 10, priority: 0, own: None, state: queued.clone(), moved: true },
            Plan { task: 11, priority: 0, own: None, state: State::Checking { head: [1; 32] }, moved: true },
            // One whose way names its own priority keeps it.
            Plan { task: 12, priority: 19, own: Some(19), state: queued.clone(), moved: false },
            // One already at the goal's priority needs no move.
            Plan { task: 13, priority: PRIORITY, own: None, state: queued, moved: false },
            // A change that has landed, or ended, is left alone.
            Plan {
                task: 14,
                priority: 0,
                own: None,
                state: State::Landed { merge: [1; 32], since: Wall::EPOCH },
                moved: false,
            },
            Plan { task: 15, priority: 0, own: None, state: State::Ended, moved: false },
        ];
        restore(&mut forge, &env, forge::Stored::Repository(owned_repository(1)));
        let mut numbers = List::with_capacity(8);
        for plan in &plans {
            let mut row = change_row(None);
            row.task = plan.task;
            row.change.task = plan.task;
            row.priority = plan.priority;
            row.way_policy = Some(way(plan.own));
            row.change.state = plan.state.clone();
            restore(&mut forge, &env, forge::Stored::Change(Box::new(row)));
            numbers.push(plan.task).expect("room for the plan");
        }
        let restored = forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic };
        forge::step(&mut forge, &env.with(env.limits.forge), restored, &mut Queue::uncapped());
        // A task of the plan with no change is passed by.
        numbers.push(99).expect("room for the plan");
        let mut work = Queue::uncapped();
        goal_priorities(&forge, &mut work, &feed(numbers.as_slice()));
        for plan in &plans {
            if plan.moved {
                let Some(Work::Forge(forge::Event::Priority { task, priority })) = work.pop() else {
                    panic!("the goal moves task {}", plan.task)
                };
                assert_eq!((task, priority), (plan.task, PRIORITY));
            }
        }
        assert!(work.is_empty());
    }
}
