//! Jobs kept across a build switch (temper/docs/design/protocol/wires.md, 11).
use super::{goal_closer, landing, *};
use jig_domain_core::{self as jig, engine::store as engine_store};
use jig_domain_link::JobBound;
use jig_protocol_store::{Owner, OwnerSets};
use skein_codec::{
    layout::{Mode, Plan, Workspace},
    schema,
};
use skein_lib::{Buffer, Reader};
use temper_engine_service_vocabulary::{limits::close_bound, store::OWNER_SETS};
use temper_protocol_worker_wire::{
    v1::{self, Record as _},
    wire,
};

const CHANNEL: Token = Token::new(7);
const SLOTS: u32 = 4;
const STEPS: u32 = 600;
const OUTDATED: &str = " droppable outdated: bool = false";
const FIND: &str = " droppable find: bool = false";
// Even the first length is incomplete at either layout.
const MALFORMED: &[u8] = &[0, 0, 0];

#[derive(Clone, Copy)]
enum Before {
    WithoutOutdated,
    WithFind,
}

impl Before {
    fn text(self) -> &'static str {
        let earlier = match self {
            Self::WithoutOutdated => wire::TEXT.replacen(OUTDATED, "", 1),
            Self::WithFind => wire::TEXT.replacen(&format!("{OUTDATED} }}"), &format!("{OUTDATED}{FIND} }}"), 1),
        };
        assert_ne!(earlier, wire::TEXT, "the earlier layout edits JobSpec");
        Box::leak(earlier.into_boxed_str())
    }
}

#[test]
fn a_prepare_and_a_close_job_made_before_a_field_was_added_run_after_the_switch() {
    run_kept_jobs(Before::WithoutOutdated, false);
}

#[test]
fn a_prepare_and_a_close_job_made_before_a_field_was_dropped_run_after_the_switch() {
    run_kept_jobs(Before::WithFind, false);
}

#[test]
fn a_spec_that_decodes_at_no_layout_is_assigned_as_it_was_stored() {
    run_kept_jobs(Before::WithoutOutdated, true);
}

fn owner_sets_with_text(text: &'static str) -> OwnerSets {
    let mut owners = OWNER_SETS.sets.to_vec();
    let app = owners.iter_mut().find(|set| set.owner == Owner::Application).expect("temper owner");
    let mut families = app.families.to_vec();
    let family = families.iter_mut().find(|family| family.name == wire::FAMILY).expect("worker wire family");
    assert_eq!(family.current, wire::TEXT);
    family.current = text;
    app.families = Box::leak(families.into_boxed_slice());
    OwnerSets { sets: Box::leak(owners.into_boxed_slice()) }
}

fn plan(from: &str, to: &str) -> Plan {
    let from = schema::parse(from.as_bytes()).expect("source text");
    let to = schema::parse(to.as_bytes()).expect("destination text");
    let spec = |text: &schema::Schema| text.root(b"JobSpec", None).expect("JobSpec root");
    Plan::between(Mode::Keep, &from, spec(&from), &[], &to, spec(&to), &[]).expect("derived JobSpec plan")
}

fn scratch(plan: &Plan) -> Workspace {
    let mut work = Workspace::new();
    assert!(work.fit(plan));
    work
}

fn hello(jobs: Box<[JobBound]>) -> engine::Event {
    let mut event = protocol::hello_slots(CHANNEL, SLOTS, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("scripted worker hello")
    };
    hello.jobs = jobs;
    event
}

fn due_job(world: &World, kind: u32) -> &tasks::TaskRecord {
    let row = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Core(jig::Record::Tasks(tasks::Stored::Live(row)))
                if row.executor() == (tasks::Executor::Job { kind }) =>
            {
                Some(row.as_ref())
            }
            _ => None,
        })
        .expect("job made before the switch");
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
    row
}

fn stored_spec(world: &mut World, number: u64) -> Box<[u8]> {
    let answer = world.store.load(engine_store::Range::Record(jig::Key::Tasks(tasks::Key::Live(number))));
    let engine_store::Answer::Rows(engine_store::Rows::Records { records, more: false }) = answer else {
        panic!("read kept job: {answer:?}");
    };
    let [jig::Record::Tasks(tasks::Stored::Live(row))] = records.as_ref() else { panic!("kept job row") };
    row.spec.job.as_ref().expect("spec on kept job").bytes.clone()
}

fn decode(bytes: &[u8]) -> v1::JobSpec {
    let mut reader = Reader::new(bytes);
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut reader).expect("assigned spec at the current layout");
    assert!(reader.is_empty(), "the worker consumes the whole spec");
    spec
}

fn before_world(text: &'static str, malformed_close: bool) -> (World, u64) {
    let write = plan(wire::TEXT, text);
    let mut work = scratch(&write);
    let limits = StoryLimits {
        turn: true,
        close_kind: Some(true),
        goal_closer: true,
        scripted_ways: true,
        slots: Some(SLOTS),
        tasks: Some(32),
        tree_tasks: Some(64),
        task_delegates: Some(16),
        authority_batch: Some(8),
        tasks_batch: Some(8),
        inbox_messages: Some(16),
        inbox_bytes: Some(16_384),
        result_bytes: Some(4096),
        forge_branches: Some(16),
        ..StoryLimits::default()
    };
    let mut world = landing::turn_world(&limits, false).with_owner_sets(owner_sets_with_text(text));
    world.manual_prepare_jobs();
    let mut out = Buffer::with_capacity(world.env.limits.tasks.spec_bytes + 1);
    world.store.write_job_specs_as(move |bytes| {
        if malformed_close && decode(bytes).refusal {
            return MALFORMED.into();
        }
        write.convert(bytes, &mut out, &mut work).expect("write at the earlier layout");
        out.as_slice().into()
    });
    // The setup worker can run people and their delegates, but no jobs.
    landing::produced_with_worker_and_files(
        world,
        hello(Box::new([])),
        &[
            (b".temper/ways.toml", b"offer = ['coordinate', 'goal']\n[defaults]\nquestions = 'up'\n"),
            (b".temper/ways/goal.toml", super::goal_branch::SCRIPTED_GOAL),
            super::goal_branch::COORDINATOR,
            super::goal_branch::BUILDER,
        ],
        Some(100),
    )
}

fn run_kept_jobs(before: Before, malformed_close: bool) {
    let text = before.text();
    let (mut world, change) = before_world(text, malformed_close);
    let (goal, branch) = goal_closer::start_goal_in(&mut world, 94, true, b"Status\n\nSettle the goal.");
    let parked = world.protocol.answer(CHANNEL, goal.task, goal.attempt, 0, tasks::End::Parked, engine::Parts::none());
    world.send(parked);
    world.oracle_settle();
    assert!(world.jobs.is_empty(), "the setup worker runs neither kind");

    let landing = landing::landing_rows(&world).first().expect("landing formed").landing.task;
    let prepare = due_job(&world, forge_top::PREPARE_KIND);
    assert_eq!(prepare.requester, tasks::Party::Task(landing));
    let (prepare, expected_prepare) = (prepare.number, decode(&prepare.spec.job.as_ref().expect("prepare spec").bytes));
    let close = due_job(&world, forge_top::CLOSE_KIND);
    let tasks::Party::Task(close_change) = close.requester else { panic!("the closer's change made the job") };
    let (close, mut expected_close) = (close.number, decode(&close.spec.job.as_ref().expect("close spec").bytes));
    assert!(expected_close.outdated, "the current engine asks for its outdated finding");
    expected_close.outdated = matches!(before, Before::WithFind);
    if malformed_close {
        assert_eq!(stored_spec(&mut world, close).as_ref(), MALFORMED);
        assert!(v1::JobSpec::decode(&v1::CEILINGS, &mut Reader::new(MALFORMED)).is_err());
        let read = plan(text, wire::TEXT);
        assert!(read.convert(MALFORMED, &mut Buffer::with_capacity(64), &mut scratch(&read)).is_err());
    }

    world.restart_with_owner_sets(OWNER_SETS);
    world.until(Until::Ready);
    assert!(world.jobs.is_empty(), "neither kept job is claimed until the new worker opens");
    world.send(protocol::lost(CHANNEL));
    world.send(hello(Box::new([protocol::prepare_bound(), close_bound()])));
    for _ in 0..STEPS {
        if world.jobs.len() >= 2 {
            break;
        }
        world.tick();
    }
    assert_eq!(world.jobs.len(), 2, "both kept jobs are assigned");
    let index = world.jobs.iter().position(|job| job.kind.0 == forge_top::CLOSE_KIND).expect("close assigned");
    let closing = world.jobs.remove(index);
    assert_eq!(closing.run.raw(), close);
    if malformed_close {
        assert_eq!(closing.spec.as_ref(), MALFORMED, "the unreadable spec is passed through untouched");
    } else {
        assert_eq!(decode(&closing.spec), expected_close);
    }
    // In the malformed case the valid prepare is the control: it must convert over the same switch.
    let prepared = world.jobs.first().expect("prepare assigned");
    assert_eq!(prepared.kind.0, forge_top::PREPARE_KIND);
    assert_eq!(prepared.run.raw(), prepare);
    assert_eq!(decode(&prepared.spec), expected_prepare);
    if malformed_close {
        return;
    }
    goal_closer::finish_close(&mut world, close_change, &branch, &closing);
    world.automatic_prepare_jobs();
    goal_closer::wait_ended(&mut world, landing);
    goal_closer::wait_ended(&mut world, change);
    assert!(matches!(
        landing::task_row(&world, landing).expect("kept landing").phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { .. }))
    ));
    assert!(matches!(
        landing::task_row(&world, change).expect("landed change").phase,
        tasks::Phase::Ended(tasks::Ending::Done(_))
    ));
    assert!(world.merges > 0, "prepare led to a merge");
    goal_closer::wait_ended(&mut world, close);
    assert!(matches!(
        landing::task_row(&world, close).expect("kept close job").phase,
        tasks::Phase::Ended(tasks::Ending::Done(_))
    ));
}
