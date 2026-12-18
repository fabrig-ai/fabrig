//! The milestone part reads the whole delegate ask, not just its lines.
use super::*;
use crate::parts::{Notes, d};
use jig_domain_contract::parts::{EndedCounts, RelatedTask};
use jig_domain_core::Core;
use jig_domain_people as people;
use jig_domain_tasks as task_domain;
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_closer as closer;
use temper_engine_step_kit::{
    assignment::{funded_task, held_assignment},
    change_row::change_row,
    project_charters::owned_repository,
};

pub(in crate::parts) const MILESTONE: u64 = 1;
const FIRST_GOAL: u64 = 2;
const CLOSER_OFFSET: u64 = 100; // Separate the closer task numbers from their goals.
pub(in crate::parts) const ALL_GOALS: usize = DELEGATE_LINES + 1;
const PROJECT: u32 = 1;
const PARTY: u64 = 1;
const NOW: Wall = Wall::from_nanos(20);
const GATHERING: tasks::Executor =
    tasks::Executor::Procedure { connector: jig_domain_core::RECURRING, code: jig_domain_core::GATHERING };
const AGENT: tasks::Executor = tasks::Executor::Agent { charter: 1 };
const MOVING: (bool, Option<TaskHold>) = (false, None);
pub(in crate::parts) const WAITING: (bool, Option<TaskHold>) = (true, None);
const PLACED: (bool, Option<TaskHold>) = (false, Some(TaskHold { why: tasks::Hold::Placed { hold: 1 }, since: NOW }));
const CORE_HELD: (bool, Option<TaskHold>) = (false, Some(TaskHold { why: tasks::Hold::EffectFailed, since: NOW }));

pub(in crate::parts) fn lines() -> (TaskLine, TaskLine) {
    let limits = jig_test_profile::limits().engine;
    let config = jig_test_profile::config(7);
    let declarations = config.declarations();
    let mut core = Core::new(config.core, &declarations, &limits).expect("milestone fixture core");
    let env = Env { now: Time::ZERO, wall: NOW, limits: limits.tasks };
    people::step(
        &mut core.people,
        &env.with(limits.people),
        people::Event::Roles {
            project: PROJECT,
            holdings: Box::new([people::Holding { person: PARTY, role: people::Role::Owner }]),
        },
        &mut Queue::uncapped(),
    );
    let mut out = Queue::uncapped();
    let authority = held_assignment().run.authority;
    let mut milestone = funded_task(MILESTONE, PROJECT, GATHERING, authority.clone());
    milestone.flags.ended_by = tasks::EndedBy::Requester;
    for event in [
        task_domain::Event::Check,
        task_domain::Event::Restored,
        task_domain::Event::OpenPeriod {
            reply_to: ReplyTo::new(Token::new(1)),
            project: PROJECT,
            period: 1,
            budget: 2,
        },
    ] {
        task_domain::step(&mut core.tasks, &env, event, &mut out);
    }
    for new in [milestone, funded_task(FIRST_GOAL, PROJECT, AGENT, authority)] {
        task_domain::step(
            &mut core.tasks,
            &env,
            task_domain::Event::Make {
                reads_project: false,
                maker: None,
                places: Box::new([]),
                reply_to: ReplyTo::new(Token::new(new.number)),
                creator: tasks::Party::Person(PARTY),
                batch: Box::new([new]),
            },
            &mut out,
        );
    }
    let line = |number| {
        let Some(row) = core.tasks.task(number) else { panic!("missing fixture task {number}: {out:?}") };
        d::task_line(&core, &limits, PARTY, row, None).expect("visible fixture task")
    };
    (line(MILESTONE), line(FIRST_GOAL))
}

pub(in crate::parts) fn facts(
    live_delegates: u32,
    template: &TaskLine,
    states: &[(bool, Option<TaskHold>)],
) -> (Memory, TaskFacts) {
    let count = u32::try_from(states.len()).expect("delegate fixture count");
    let mut memory = Memory::new();
    let mut delegates = List::with_capacity(count);
    let mut delegate_lines = List::with_capacity(count);
    for (offset, &(waiting, hold)) in states.iter().enumerate() {
        let number = FIRST_GOAL.checked_add(u64::try_from(offset).unwrap()).unwrap();
        delegates
            .push(RelatedTask {
                number,
                title: template.chip.title.clone(),
                executor: AGENT,
                tracked: Some(u32::try_from(offset).unwrap()),
                waiting,
                application_delegate: false,
                hold,
                ended_at: None,
                status: None,
            })
            .unwrap();
        if offset < DELEGATE_LINES {
            let mut line = template.clone();
            line.chip.number = number;
            line.requester = tasks::Party::Task(MILESTONE);
            delegate_lines.push(line).unwrap();
            memory.entry(PROJECT, number).notes = Some(Notes { report: None, document: None });
        }
    }
    (
        memory,
        TaskFacts {
            work_origin_title: None,
            task: MILESTONE,
            root: Some(MILESTONE),
            executor: GATHERING,
            hold: None,
            hold_words: None,
            requester_name: None,
            requester_chain: List::with_capacity(0),
            question: None,
            requester_numbers: Box::new([]),
            goal: None,
            live_goal: None,
            milestone: Some(MILESTONE),
            concluded_at: None,
            pending: Box::new([]),
            delegates,
            delegate_lines,
            delegates_cut: false,
            live_delegates,
            ended: EndedCounts { done: 0, failed: 0, cancelled: Some(0) },
            spent: 0,
            descendants: List::with_capacity(0),
        },
    )
}

pub(in crate::parts) fn forge() -> (forge::Domain, Env<forge::Limits>) {
    let mut limits = temper_engine_step_kit::start::limits().forge;
    limits.tasks = u32::try_from(ALL_GOALS).unwrap();
    limits.changes = limits.changes.max(limits.tasks);
    let forge = forge::Domain::new(
        &limits,
        7,
        forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) },
        &[],
        &temper_limits_fixtures::start_forge::configured_forges(),
        false,
    )
    .expect("milestone fixture forge");
    (forge, Env { now: Time::ZERO, wall: NOW, limits })
}

pub(in crate::parts) fn set_closer(forge: &mut forge::Domain, env: &Env<forge::Limits>, goal: u64, step: closer::Step) {
    let mut row = closer_row(goal);
    row.making = Some(step);
    forge::step(forge, env, forge::Event::Closer { row }, &mut Queue::uncapped());
}

fn closer_row(goal: u64) -> forge::CloserRow {
    forge::CloserRow {
        task: goal.checked_add(CLOSER_OFFSET).unwrap(),
        goal,
        closer: closer::Closer::new(),
        making: None,
        close_changes: Box::new([]),
        catch_up_changes: Box::new([]),
        superseded: Box::new([]),
        landing_changes: Box::new([]),
        done: false,
        relay: closer::relay::Relay::new(),
    }
}

const HEAD: [u8; 32] = [3; 32];
const BASE: [u8; 32] = [4; 32];
const QUEUED: change::State = change::State::Queued { head: HEAD, ready_since: NOW };

fn land_delegates(last: u64, last_state: &change::State) -> forge::Domain {
    let (mut forge, env) = forge();
    let mut repo = owned_repository(1);
    repo.project = PROJECT;
    let mut out = Queue::uncapped();
    let repository = repo.provider;
    forge.restore_begin(env.wall);
    forge::step(&mut forge, &env, forge::Event::Restore { record: forge::Stored::Repository(repo) }, &mut out);
    for number in FIRST_GOAL..=last {
        let mut row = closer_row(number);
        let land = row.task.checked_add(CLOSER_OFFSET).unwrap();
        let mut change = change_row(None);
        change.task = land;
        change.change.task = land;
        change.repository = repository;
        change.branch = skein_lib::bytes::concat(&[b"temper/", skein_lib::Decimal::of(land).as_bytes()]);
        change.change.state = if number == last { last_state.clone() } else { QUEUED };
        if let change::State::Queued { head, .. } = change.change.state {
            change.change.last_head = Some(head);
            row.closer.acceptance.stands = closer::AcceptanceStands::Passed;
            row.closer.acceptance.head = Some(head);
        }
        if let change::State::Queued { .. } | change::State::Resolving { .. } = change.change.state {
            change.change.ready_since = Some(NOW);
        }
        forge::step(&mut forge, &env, forge::Event::Change { row: change }, &mut out);
        row.closer.landing = Some(land);
        forge::step(&mut forge, &env, forge::Event::Closer { row }, &mut out);
    }
    forge
}

fn part(memory: &mut Memory, forge: &forge::Domain, row: &TaskLine, facts: &TaskFacts) -> w::MilestonePart {
    let Making::Made(d::MadePart::Made(bytes)) = milestone(memory, forge, row, facts) else {
        unreachable!("milestone part from the supplied lines and cached notes")
    };
    assert!(bytes.len() <= usize::try_from(wire::MILESTONE_PART_BYTES).unwrap());
    wire::decode_milestone_part(&bytes, &w::CEILINGS).expect("encoded milestone part")
}

#[test]
fn landing_uses_the_goal_beyond_the_delegate_line_limit() {
    let last = FIRST_GOAL.checked_add(u64::try_from(DELEGATE_LINES).unwrap()).unwrap();
    let (row, goal) = lines();
    let (mut memory, facts) = facts(u32::try_from(ALL_GOALS).unwrap(), &goal, &[MOVING; ALL_GOALS]);
    for (state, expected) in [
        (QUEUED, Some(MilestoneLiveGoals::Landing)),
        (change::State::Opening { requested: true }, None),
        (change::State::Resolving { requested: true, base: BASE }, None),
    ] {
        let forge = land_delegates(last, &state);
        let part = part(&mut memory, &forge, &row, &facts);
        assert_eq!(usize::try_from(part.goals.len()).unwrap(), DELEGATE_LINES);
        assert_eq!(part.more, 1, "the last goal has no drawn line");
        assert_eq!(part.live_goals, expected);
    }
}

#[test]
fn waiting_needs_dependencies_or_a_placed_hold_on_every_goal() {
    let (row, goal) = lines();
    let (forge, _) = forge();
    for (other, expected) in [(PLACED, Some(MilestoneLiveGoals::Waiting)), (CORE_HELD, None), (MOVING, None)] {
        let (mut memory, facts) = facts(2, &goal, &[WAITING, other]);
        assert_eq!(part(&mut memory, &forge, &row, &facts).live_goals, expected);
    }
}

#[test]
fn only_complete_nonempty_party_goals_supply_the_live_figure() {
    let (row, goal) = lines();
    let (forge, _) = forge();
    for (live, states, application_last, expected) in [
        (0, &[][..], false, None),
        (2, &[WAITING][..], false, None),
        (1, &[WAITING][..], true, None),
        (1, &[WAITING, MOVING][..], true, Some(MilestoneLiveGoals::Waiting)),
    ] {
        let (mut memory, mut facts) = facts(live, &goal, states);
        if application_last {
            facts.delegates.get_mut(facts.delegates.len().checked_sub(1).unwrap()).unwrap().application_delegate = true;
        }
        assert_eq!(part(&mut memory, &forge, &row, &facts).live_goals, expected);
    }
}

#[test]
fn landing_takes_precedence_when_all_goals_also_qualify_as_waiting() {
    let (row, goal) = lines();
    let (mut memory, facts) = facts(1, &goal, &[PLACED]);
    let forge = land_delegates(FIRST_GOAL, &QUEUED);
    assert_eq!(part(&mut memory, &forge, &row, &facts).live_goals, Some(MilestoneLiveGoals::Landing));
}

#[test]
fn waiting_counts_include_goals_beyond_the_drawn_lines() {
    let (row, goal) = lines();
    let (forge, _) = forge();
    let mut states = [MOVING; ALL_GOALS];
    *states.last_mut().unwrap() = WAITING;
    let (mut memory, facts) = facts(u32::try_from(ALL_GOALS).unwrap(), &goal, &states);
    let part = part(&mut memory, &forge, &row, &facts);
    assert_eq!(part.more, 1, "the only waiting goal is beyond the line bound");
    assert_eq!(part.waiting_goals, Some(1));
}

#[test]
fn attention_names_the_oldest_failed_goals_end() {
    const FIRST_END: Wall = Wall::from_nanos(101);
    const SECOND_END: Wall = Wall::from_nanos(102);
    let (row, goal) = lines();
    let (forge, _) = forge();
    for ends in [[FIRST_END, SECOND_END], [SECOND_END, FIRST_END]] {
        let (mut memory, mut facts) = facts(2, &goal, &[MOVING, MOVING]);
        for (delegate, end) in facts.delegates.iter_mut().zip(ends) {
            delegate.status = Some(tasks::Status::Failed);
            delegate.ended_at = Some(end);
        }
        facts.ended = EndedCounts { done: 0, failed: 2, cancelled: Some(0) };
        assert_eq!(
            part(&mut memory, &forge, &row, &facts).attention,
            Some(w::Attention::Failed(w::AttentionFailed { at: Some(FIRST_END.as_nanos()) }))
        );
    }
}

#[test]
fn a_task_that_is_no_milestone_has_no_milestone_part() {
    let (_, goal) = lines();
    let (forge, _) = forge();
    let (mut memory, mut facts) = facts(0, &goal, &[]);
    facts.executor = AGENT;
    assert!(matches!(milestone(&mut memory, &forge, &goal, &facts), Making::Made(d::MadePart::Nothing)));
}

#[test]
fn the_part_keeps_a_sixteen_goal_prefix_within_its_bytes() {
    let (_, goal) = lines();
    let totals = forge::MilestoneTotals {
        task: 99,
        done: 0,
        failed: 0,
        closed: 0,
        live: 17,
        ended: None,
        last_landing: None,
        spent: 0,
        reds: 0,
    };
    let decode = |bytes: &[u8]| wire::decode_milestone_part(bytes, &w::CEILINGS).expect("encoded milestone part");
    let mut line = goal;
    let encoded = forge::parts::milestone(None, &totals, &vec![(line.clone(), None); 17], None, None, None)
        .expect("a milestone part");
    let part = decode(&encoded);
    assert_eq!((part.goals.len(), part.more), (16, 1));
    line.chip.title.bytes = vec![b'x'; 8000].into_boxed_slice();
    let encoded =
        forge::parts::milestone(None, &totals, &vec![(line, None); 17], None, None, None).expect("a milestone part");
    let part = decode(&encoded);
    assert!(encoded.len() <= usize::try_from(wire::MILESTONE_PART_BYTES).unwrap());
    assert!(!part.goals.is_empty() && part.goals.len() < 16);
    assert_eq!(part.goals.len() + part.more, 17);
}
