//! Jig tells the forge its task and resource facts through the root's connector port.
use alloc::boxed::Box;
use jig_domain_contract::{Ask, Connector, Up, effects, ops::Op, procedures, resources};
use jig_domain_core::{self as core, test_access};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Token};

use crate::{Decision, Domain, Event, Limits, Record, route};

const PROJECT: u32 = 1;
const PERSON_NUMBER: u64 = 1;
const PERSON: tasks::Party = tasks::Party::Person(PERSON_NUMBER);
const CODE: u32 = 40; // Fixture procedure, with no special route in the forge.
const FIRST_STEP: u64 = 1;
const SECOND_STEP: u64 = 2;
const ENTRY: u64 = 1;
const BRANCH_KIND: u16 = 1;
const PERIOD_BUDGET: u64 = 100;

struct Story {
    root: Domain,
    env: Env<Limits>,
    connector: Connector,
    task: u64,
}

impl Story {
    fn new() -> Self {
        let (mut root, env) = super::resume_fixture::root();
        super::restore_people(&mut root, &env, [requester()], None);
        let connector = Connector(root.config.forge_connector);
        let task = crate::fresh(&mut test_access::core_mut(&mut root.engine).counters, crate::Family::Task).unwrap();
        let mut story = Self { root, env, connector, task };
        let requests = story.task_event(tasks::Event::OpenPeriod {
            reply_to: reply(),
            project: PROJECT,
            period: 1,
            budget: PERIOD_BUDGET,
        });
        story.route(requests);
        story
    }

    fn with_writer() -> (Self, resources::Name) {
        let mut story = Self::new();
        let resource = story.resource();
        let made = story.make(Some(&resource));
        story.route(made);
        let taken = story.take_writer(&resource);
        story.route(taken);
        (story, resource)
    }

    fn with_first_offer() -> Self {
        let mut story = Self::new();
        let made = story.make(None);
        story.route(made);
        let started = story.activate();
        story.route(started);
        story
    }

    fn make(&mut self, resource: Option<&resources::Name>) -> Queue<core::Request> {
        let executor = tasks::Executor::Procedure { connector: self.connector.0, code: CODE };
        let mut task = super::funded_task(self.task, PROJECT, executor, super::held_assignment().run.authority);
        if let Some(resource) = resource {
            let report = self.up(Up::Resources(resources::Up::Resource {
                project: PROJECT,
                name: resource.clone(),
                role: resources::ResourceRole::Owned,
                hold: resources::HoldKind::Exclusive { wait: true },
            }));
            self.route(report);
            task.holdings =
                Box::new([tasks::Holding::Write { resource: resource.clone(), kind: BRANCH_KIND, idle_bound: None }]);
        }
        self.task_event(super::plain_task_batch(reply(), PERSON, Box::new([task])))
    }

    fn task_event(&mut self, event: tasks::Event) -> Queue<core::Request> {
        let mut out = Queue::uncapped();
        test_access::step_core(
            &mut self.root.engine,
            &crate::limits::environment_core(&self.env),
            test_access::CoreEvent::Tasks(event),
            &mut out,
        );
        out
    }

    fn up(&mut self, up: Up) -> Queue<core::Request> {
        crate::engine::step(&mut self.root.engine, &self.env, core::Event::Connector(self.connector, up))
    }

    fn answer(&mut self, step: u64, decision: procedures::ProcedureStep) -> Queue<core::Request> {
        self.up(Up::Procedures(procedures::Up::Step { task: self.task, step, code: CODE, decision }))
    }

    fn activate(&mut self) -> Queue<core::Request> {
        let mut out = Queue::uncapped();
        core::engine::fire(
            &mut self.root.engine,
            &crate::limits::environment_core(&self.env),
            core::Timer::Activate,
            &mut out,
        );
        out
    }

    fn hold(&mut self) -> Queue<core::Request> {
        self.task_event(tasks::Event::HoldTask { task: self.task, why: tasks::Hold::Budget })
    }

    fn cancel(&mut self) -> Queue<core::Request> {
        self.task_event(tasks::Event::Cancel {
            reply_to: reply(),
            by: PERSON,
            operation: tasks::Cancel { task: self.task, reason: Box::new([]), grace: None, message: None },
        })
    }

    fn route(&mut self, out: Queue<core::Request>) {
        let mut decision = Decision::decide(&mut self.root.journal, &self.env.limits.journal);
        route::route_engine_requests(&mut self.root, &self.env, &mut decision, out);
        route::route_into(&mut self.root, &self.env, &mut decision);
        super::accept_step(&mut self.root, &self.env, decision);
    }

    fn check_contexts(&mut self, mut out: Queue<core::Request>) -> u32 {
        let mut seen = 0_u32;
        let mut decision = Decision::decide(&mut self.root.journal, &self.env.limits.journal);
        while let Some(output) = out.pop() {
            let mut kept = None;
            if let core::Request::Ask(_, Ask::Procedures(ask)) = &output {
                match ask {
                    procedures::Ask::Start { context, .. }
                    | procedures::Ask::Made { context }
                    | procedures::Ask::Messaged { context, .. }
                    | procedures::Ask::Held { context }
                    | procedures::Ask::Released { context }
                    | procedures::Ask::DelegateMoved { context, .. }
                    | procedures::Ask::Closing { context }
                    | procedures::Ask::Restored { context } => kept = Some(Some(context.clone())),
                    procedures::Ask::Ended { .. } => kept = Some(None),
                    procedures::Ask::Seeded { .. }
                    | procedures::Ask::PersonSeeded { .. }
                    | procedures::Ask::StepMade { .. }
                    | procedures::Ask::StepRefused { .. }
                    | procedures::Ask::PersonQuestionMade { .. }
                    | procedures::Ask::WaitsChanged { .. }
                    | procedures::Ask::WaitsRefused { .. } => {}
                }
            }
            let mut single = Queue::with_capacity(1);
            single.push(output);
            route::route_engine_requests(&mut self.root, &self.env, &mut decision, single);
            if let Some(expected) = kept {
                assert_eq!(self.root.forge.procedure_context(self.task), expected.as_deref());
                seen = seen.checked_add(1).unwrap();
            }
        }
        route::route_into(&mut self.root, &self.env, &mut decision);
        super::accept_step(&mut self.root, &self.env, decision);
        seen
    }

    fn assert_offer(&self, step: Option<u64>) {
        let expected = match step {
            Some(step) => Some((self.connector.0, CODE, step)),
            None => None,
        };
        assert_eq!(self.root.forge.offered_step(self.task), expected);
        assert_eq!(self.root.forge.procedure_pending(self.task), step.is_some());
    }

    fn resource(&self) -> resources::Name {
        resources::Name { connector: self.connector.0, path: Box::new([b"fixture branch".as_slice().into()]) }
    }

    fn take_writer(&mut self, resource: &resources::Name) -> Queue<core::Request> {
        self.up(Up::Resources(resources::Up::Writer {
            reply: reply(),
            task: self.task,
            resource: resource.clone(),
            entry: ENTRY,
        }))
    }

    fn restart_rows(&self, resource: &resources::Name) -> [Record; 4] {
        let row = test_access::core(&self.root.engine).tasks.task(self.task).unwrap();
        let funding = *test_access::core(&self.root.engine).tasks.funding(row.funder).unwrap();
        let slot = test_access::core(&self.root.engine).tasks.writer(resource).unwrap();
        [
            Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row.clone())))),
            Record::Core(core::Record::Tasks(tasks::Stored::Ledger(funding))),
            Record::Core(core::Record::Tasks(tasks::Stored::Writer(slot.clone()))),
            Record::Core(core::Record::People(requester())),
        ]
    }
}

fn requester() -> people::Stored {
    people::Stored::Person {
        number: PERSON_NUMBER,
        identity: people::Identity {
            key: people::IdentityKey { provider: 0, subject: b"requester".as_slice().into() },
            login: Box::new([]),
            name: Box::new([]),
        },
    }
}

fn reply() -> ReplyTo {
    ReplyTo::new(Token::new(u64::MAX))
}

#[test]
fn forge_keeps_each_context_until_the_procedure_ends() {
    const ONE_NOTICE: u32 = 1;
    const MESSAGE: u64 = 1;
    let mut story = Story::new();
    let made = story.make(None);
    assert_eq!(story.check_contexts(made), ONE_NOTICE);
    let started = story.activate();
    assert_eq!(story.check_contexts(started), ONE_NOTICE);
    let word = tasks::Word {
        forced: false,
        each: false,
        number: MESSAGE,
        from: PERSON,
        kind: tasks::MessageKind::Words,
        words: b"about the work".as_slice().into(),
        at: story.env.wall,
        hits: 1,
        eligible: true,
        passed: None,
    };
    let sent = story.task_event(tasks::Event::Message {
        reply_to: reply(),
        project: PROJECT,
        operation: tasks::Message { task: story.task, word },
    });
    assert_eq!(story.check_contexts(sent), ONE_NOTICE);
    let held = story.hold();
    assert_eq!(story.check_contexts(held), ONE_NOTICE);
    let released = story.task_event(tasks::Event::Release {
        reply_to: reply(),
        by: PERSON,
        operation: tasks::Release { task: story.task, revision: None, again: None, message: None },
    });
    assert_eq!(story.check_contexts(released), ONE_NOTICE);
    let closing = story.cancel();
    assert_eq!(story.check_contexts(closing), ONE_NOTICE);
    assert_eq!(story.root.forge.procedure_context(story.task), None);
}

#[test]
fn forge_retires_an_offer_when_answered_or_held() {
    let mut story = Story::with_first_offer();
    story.assert_offer(Some(FIRST_STEP));
    let answered = story.answer(FIRST_STEP, procedures::ProcedureStep::new(procedures::StepEnd::Wait));
    story.route(answered);
    story.assert_offer(None);
    let woke = story.up(Up::Procedures(procedures::Up::Wake { task: story.task }));
    story.route(woke);
    let started = story.activate();
    story.route(started);
    story.assert_offer(Some(SECOND_STEP));
    let held = story.hold();
    story.route(held);
    story.assert_offer(None);
}

#[test]
fn forge_retires_an_offer_when_jig_refuses_it() {
    let mut story = Story::with_first_offer();
    let mut step = procedures::ProcedureStep::new(procedures::StepEnd::Wait);
    // A procedure cannot send ordinary words to itself without a reference.
    step.ops = Box::new([Op::Message {
        task: story.task,
        kind: tasks::MessageKind::Words,
        words: b"not a reference".as_slice().into(),
    }]);
    let refused = story.answer(FIRST_STEP, step);
    story.route(refused);
    story.assert_offer(None);
}

#[test]
fn forge_keeps_the_resource_holder_and_writer_until_released() {
    let mut story = Story::new();
    let resource = story.resource();
    let made = story.make(Some(&resource));
    story.route(made);
    assert_eq!(story.root.forge.resource_holder(&resource), Some(story.task));
    let taken = story.take_writer(&resource);
    story.route(taken);
    let writer = resources::Writer::Effect { entry: ENTRY };
    assert_eq!(story.root.forge.writer_slot(&resource), Some((writer, Some(story.task))));
    let freed = story.up(Up::Resources(resources::Up::WriterFreed { resource: resource.clone(), entry: ENTRY }));
    story.route(freed);
    assert_eq!(story.root.forge.writer_slot(&resource), None);
    assert_eq!(story.root.forge.resource_holder(&resource), Some(story.task));
    let ended = story.cancel();
    story.route(ended);
    assert_eq!(story.root.forge.resource_holder(&resource), None);
}

#[test]
fn forge_reads_a_holder_context_and_standing_task_from_the_roots_notices() {
    const CHARTER: u32 = 14;
    const STANDING: u64 = 47;
    let mut story = Story::new();
    let resource = story.resource();
    let mut notices = story.make(Some(&resource));
    let mut expected = None;
    for request in &notices {
        if let core::Request::Ask(
            _,
            Ask::Resources(resources::Ask::Hold { context, .. } | resources::Ask::HoldTaken { context, .. }),
        ) = request
        {
            expected = Some(context.clone());
            break;
        }
    }
    let expected = expected.expect("jig told the forge the holding task's context");
    notices.push(core::Request::Ask(
        story.connector,
        Ask::Effects(effects::Ask::CharterHolder {
            project: PROJECT,
            charter: CHARTER,
            label: 3,
            task: Some(STANDING),
        }),
    ));
    story.route(notices);
    assert_eq!(story.root.forge.resource_holder_context(&resource), Some(expected.as_ref()));
    assert_eq!(story.root.forge.standing_task(PROJECT, CHARTER), Some(STANDING));
}

#[test]
fn step_fixture_routes_restoration_notices_to_the_forge() {
    let (story, resource) = Story::with_writer();
    let (restored, _) = super::resume_fixture::root_with_records(
        super::resume_fixture::config(7),
        &story.env.limits,
        &story.restart_rows(&resource),
    );
    let context = restored.forge.procedure_context(story.task).expect("restored procedure context");
    assert_eq!(context.executor, tasks::Executor::Procedure { connector: story.connector.0, code: CODE });
    assert_eq!(restored.forge.resource_holder(&resource), Some(story.task));
    assert_eq!(restored.forge.writer_slot(&resource), Some((resources::Writer::Effect { entry: ENTRY }, None)));
}

#[test]
fn step_fixture_hands_charter_holder_and_hold_notices_in_order() {
    const CHARTER: u32 = 1;
    const LABEL: u32 = 3;
    let (story, resource) = Story::with_writer();
    let [mut agent, ledger, writer, person] = story.restart_rows(&resource);
    let Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) = &mut agent else {
        panic!("expected a live resource holder");
    };
    row.part = tasks::ExecutorPart::new(tasks::Executor::Agent { charter: CHARTER });
    row.label = LABEL;
    let (_, _, _, mut notices) = super::resume_fixture::start_core_with_records(
        super::resume_fixture::config(7),
        &story.env.limits,
        &[agent, ledger, writer, person],
    );
    let notice = notices.pop();
    let Some(core::Request::Ask(
        connector,
        Ask::Effects(effects::Ask::CharterHolder { project, charter, label, task }),
    )) = notice
    else {
        panic!("expected the charter holder first, got {notice:?}");
    };
    assert_eq!(
        (connector, project, charter, label, task),
        (story.connector, PROJECT, CHARTER, LABEL, Some(story.task))
    );
    let notice = notices.pop();
    let Some(core::Request::Ask(connector, Ask::Resources(resources::Ask::HoldTaken { task, resource: held, .. }))) =
        notice
    else {
        panic!("expected the resource hold next, got {notice:?}");
    };
    assert_eq!((connector, task, &held), (story.connector, story.task, &resource));
    let notice = notices.pop();
    let Some(core::Request::Ask(
        connector,
        Ask::Resources(resources::Ask::WriterTaken { task, resource: written, writer }),
    )) = notice
    else {
        panic!("expected the writer after the resource hold, got {notice:?}");
    };
    assert_eq!(
        (connector, task, written, writer),
        (story.connector, None, resource, resources::Writer::Effect { entry: ENTRY })
    );
    let notice = notices.pop();
    let Some(core::Request::Now(core::engine::Peer::Application(core::engine::application::Out::SettingsRestored {
        ..
    }))) = notice
    else {
        panic!("expected restored settings before the forge judges its trees, got {notice:?}");
    };
    assert!(notices.is_empty(), "no duplicate notices: {notices:?}");
}

#[test]
fn a_restart_rebuilds_forge_facts_from_core_rows() {
    let (mut story, resource) = Story::with_writer();
    let started = story.activate();
    story.route(started);

    let (mut durable, _) = super::resume::restored_start_store();
    let before = &story.root;
    for row in story.restart_rows(&resource) {
        durable.keep(row);
    }
    let deployment = super::resume::stored_deployment(&mut durable);
    deployment.tasks = story.task;
    deployment.people = PERSON_NUMBER;
    let mut after = Domain::new(super::resume_fixture::config(7), &story.env.limits).unwrap();
    crate::step(&mut after, &story.env, Event::Restart { pending: false });
    durable.run(&mut after, &story.env, false);
    let original = before.forge.procedure_context(story.task).expect("live procedure");
    let mut unoffered = original.clone();
    unoffered.procedure_pending = false;
    unoffered.procedure_offered = None;
    assert_eq!(after.forge.procedure_context(story.task), Some(&unoffered));
    assert_eq!(after.forge.offered_step(story.task), None);

    // An offer is not a saved fact. Activation re-offers it once the root opens.
    let mut refreshed = Queue::uncapped();
    core::engine::fire(
        &mut after.engine,
        &crate::limits::environment_core(&story.env),
        core::Timer::Activate,
        &mut refreshed,
    );
    let mut decision = Decision::decide(&mut after.journal, &story.env.limits.journal);
    route::route_engine_requests(&mut after, &story.env, &mut decision, refreshed);
    assert_eq!(after.forge.procedure_context(story.task), Some(original));
    assert_eq!(after.forge.offered_step(story.task), before.forge.offered_step(story.task));
    assert_eq!(after.forge.resource_holder(&resource), before.forge.resource_holder(&resource));
    let (writer, _) = before.forge.writer_slot(&resource).expect("live writer");
    assert_eq!(after.forge.writer_slot(&resource), Some((writer, None)));
}
