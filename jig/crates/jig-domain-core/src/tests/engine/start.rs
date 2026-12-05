//! Restart through the engine ports, with a paged store and a journal release boundary
//! (`jig/docs/design/domain/engine/vocabulary.md`, 2.6).

mod call_facts;
mod efforts;

use super::{Engine, Event, Request, SEED, config, engine, environment, fresh_engine};
use crate::engine::Class;
use crate::test_access;
use crate::{
    Core, CoreRecord, Counters, Key, Limits, Output, Record,
    documents::StoreCensus,
    effects::resources::Key as ResourceKey,
    engine::{Peer, Resume, application, store},
    start::{ApplicationWhy, Failure, Linked, Phase, RestoreRange},
    tests::{empty_declarations, finish_start, fixtures, make_task, new_row, people, tasks},
};
use jig_domain_contract::{Ask, Connector, Up, lifecycle, procedures, requests, resources, settings};
use skein_lib::{Env, List, Map, Queue, Token, Wall};

const FIRST: Connector = Connector(1);
const SECOND: Connector = Connector(2);
const COMMITS: u64 = 18;
const STARTED_AT: Wall = Wall::from_nanos(12);
// The fixture rules' period spend, independent of either project's policy.
const DEPLOYMENT_SPEND: u64 = 1_000;

struct Store {
    rows: Map<Key, Record>,
    bound: u32,
}

impl Store {
    fn new(rows: Box<[Record]>, bound: u32) -> Self {
        let mut ordered = Map::with_capacity(u32::try_from(rows.len()).expect("fixture rows"));
        for row in rows {
            assert!(ordered.insert(row.key(), row).expect("fixture store room").is_none());
        }
        Self { rows: ordered, bound }
    }

    fn load(&self, load: Token, range: store::Range) -> Event {
        let store::Range::Start { ranges, after } = range else { panic!("only start pages") };
        // The fake's cursor is the number of rows read in the full walk, including across ranges.
        let mut skip = match after {
            Some(after) => {
                assert_eq!(after.after.as_ref(), b"store cursor");
                after.interval
            }
            None => 0,
        };
        let start = skip;
        let mut items = List::with_capacity(self.bound);
        let mut next = None;
        'walk: for range in ranges {
            for (key, row) in &self.rows {
                if !range.admits(key) {
                    continue;
                }
                if let Some(before) = skip.checked_sub(1) {
                    skip = before;
                    continue;
                }
                if items.len() == self.bound {
                    next = Some(cursor(start.checked_add(items.len()).expect("fixture row count")));
                    break 'walk;
                }
                items.push(store::Item::Record(row.clone())).expect("room for one page");
            }
        }
        Event::Store(store::In::Loaded {
            load,
            result: store::Answer::Rows(store::Rows::Start { items: items.into_boxed(), next }),
        })
    }
}

struct OpenedFunding {
    policies: List<(u32, Option<u64>)>,
    periods: List<(u32, application::FundingPeriod)>,
}

struct World {
    engine: Engine,
    env: Env<Limits>,
    out: Queue<Request>,
    store: Store,
}

impl World {
    fn new(rows: Box<[Record]>, bound: u32) -> Self {
        Self::with_env(environment(), rows, bound)
    }

    fn with_env(mut env: Env<Limits>, rows: Box<[Record]>, bound: u32) -> Self {
        env.wall = STARTED_AT;
        Self { engine: fresh_engine(&env.limits), env, out: Queue::uncapped(), store: Store::new(rows, bound) }
    }

    fn step(&mut self, input: Event) {
        assert!(self.out.is_empty(), "inspect each decision before giving its answer: {:?}", self.out);
        engine::step(&mut self.engine, &self.env, input, &mut self.out);
    }

    fn open(&mut self) {
        self.step(Event::Store(store::In::Opened { pending: false }));
    }

    fn startup_settings(output: &Request) -> bool {
        if let Request::Now(Peer::Application(
            application::Out::Workers(_)
            | application::Out::Providers(_)
            | application::Out::Catalogue { .. }
            | application::Out::SettingsRestored { .. }
            | application::Out::SettingsBrought(_),
        )) = output
        {
            return true;
        }
        false
    }

    fn phase(&mut self, expected: Phase) {
        while let Some(output) = self.out.iter().next() {
            if !Self::startup_settings(output) {
                break;
            }
            drop(self.out.pop());
        }
        let output = self.out.pop();
        let Some(Request::Now(Peer::Application(application::Out::Start { phase: Some(phase) }))) = output else {
            panic!("expected {expected:?}, got {output:?}");
        };
        assert_eq!(phase, expected);
    }

    fn load(&mut self) -> (Token, store::Range) {
        let Some(Request::Held(Peer::Store(store::Out::Load { load, range }))) = self.out.pop() else {
            panic!("expected a held store load: {:?}", self.out);
        };
        (load, range)
    }

    fn page(&mut self) {
        let (load, range) = self.load();
        self.step(self.store.load(load, range));
    }

    fn restore(&mut self, expected: Connector) {
        self.phase(Phase::RestoreConnector { connector: expected.0 });
        let Some(Request::Ask(number, Ask::Lifecycle(lifecycle::Ask::Restore { .. }))) = self.out.pop() else {
            panic!("unexpected start output")
        };
        assert_eq!(number, expected);
        assert!(self.out.is_empty());
    }

    fn continuation(&mut self) -> Resume {
        let mut resume = None;
        while let Some(output) = self.out.pop() {
            match output {
                Request::AskApplication(_) => unreachable!("this fixture does not judge party acts"),
                Request::Write(_) => {}
                report @ Request::Now(_) if Self::startup_settings(&report) => {}
                Request::Held(Peer::Resume(value)) => {
                    assert!(resume.replace(value).is_none());
                    assert!(self.out.is_empty(), "continuation closes the decision");
                }
                other @ (Request::Now(_)
                | Request::Ask(..)
                | Request::AskDecided(..)
                | Request::Held(
                    Peer::Account(_)
                    | Peer::Application(_)
                    | Peer::Party(_)
                    | Peer::Connector(..)
                    | Peer::Store(_)
                    | Peer::Host(..)
                    | Peer::Hosting(_),
                )) => {
                    panic!("not a start commit: {other:?}");
                }
            }
        }
        resume.expect("the commit holds the start continuation")
    }

    fn release(&mut self) {
        let resume = self.continuation();
        self.step(Event::Resume(resume));
    }

    /// Arrive at the first connector's restore, from an empty store.
    fn reach_restore(&mut self) {
        self.open();
        self.phase(Phase::LoadCore);
        self.page();
        self.release(); // First-start writes before the inbox.
        self.phase(Phase::LoadInbox);
        self.page();
        self.restore(FIRST);
    }

    fn reach_loaded_restore(&mut self) {
        self.load_to_restore();
        self.restore(FIRST);
    }

    fn load_to_restore(&mut self) {
        self.open();
        self.phase(Phase::LoadCore);
        self.page();
        let Some(Request::Now(Peer::Application(application::Out::Numbered { .. }))) = self.out.pop() else {
            panic!("restoring the deployment reports its numbering");
        };
        while let Some(Request::Held(Peer::Store(store::Out::Load { .. }))) = self.out.iter().next() {
            self.page();
        }
        self.phase(Phase::LoadInbox);
        self.page();
    }

    fn reach_sweep(&mut self) {
        self.step(restored(FIRST));
        self.restore(SECOND);
        self.step(restored(SECOND));
        self.linked();
    }

    fn linked(&mut self) {
        self.phase(Phase::Link);
        let mut held = false;
        for output in &self.out {
            if let Request::Held(Peer::Resume(_)) = output {
                held = true;
            }
        }
        if held {
            self.release();
        }
        self.phase(Phase::Sweep);
    }

    fn switch(&mut self) {
        self.phase(Phase::Switch);
        let Some(Request::Held(Peer::Store(store::Out::Switch))) = self.out.pop() else {
            panic!("switch is held even with no pending generation")
        };
        assert!(!test_access::core(&self.engine).start_opened());
        self.step(Event::Store(store::In::Switched));
        self.phase(Phase::Wires);
        let Some(Request::Write(store::Write::Wires)) = self.out.pop() else { panic!("Wires commits its mark") };
        assert!(!test_access::core(&self.engine).start_opened());
    }

    fn reach_loaded_open(&mut self) -> OpenedFunding {
        self.reach_loaded_restore();
        self.reach_sweep();
        self.page();
        self.switch();
        self.release();
        self.opened()
    }

    fn opened(&mut self) -> OpenedFunding {
        self.phase(Phase::AdoptRuns);
        self.opened_after_adopt()
    }

    fn opened_after_adopt(&mut self) -> OpenedFunding {
        while let Some(Request::Write(_) | Request::Now(Peer::Account(_))) = self.out.iter().next() {
            drop(self.out.pop());
        }
        self.phase(Phase::Open);
        let Some(Request::Now(Peer::Application(application::Out::SettingsBrought(brought)))) = self.out.pop() else {
            panic!("Open reports what it brought");
        };
        assert_eq!(*brought, crate::settings::Brought::default(), "this fixture has no brought delegation");
        let Some(Request::Now(Peer::Application(application::Out::SoleOwner { .. }))) = self.out.pop() else {
            panic!("Open tells the application the sole owner");
        };
        let mut funding = OpenedFunding {
            policies: List::with_capacity(self.env.limits.people.projects),
            periods: List::with_capacity(self.env.limits.authority.projects),
        };
        while let Some(output) = self.out.iter().next() {
            match output {
                Request::AskApplication(_) => unreachable!("this fixture does not judge party acts"),
                Request::Now(Peer::Application(application::Out::FundingPolicy { project, period_spend })) => {
                    funding.policies.push((*project, *period_spend)).expect("one spend per project");
                }
                Request::Now(Peer::Application(application::Out::FundingPeriod { project, period })) => {
                    funding.periods.push((*project, *period)).expect("one period per project");
                }
                Request::Write(_) | Request::Ask(..) | Request::AskDecided(..) | Request::Held(_) | Request::Now(_) => {
                    break;
                }
            }
            drop(self.out.pop());
        }
        for expected in [FIRST, SECOND] {
            let Some(Request::Ask(number, Ask::Lifecycle(lifecycle::Ask::CatchUp))) = self.out.pop() else {
                panic!("unexpected start output")
            };
            assert_eq!(number, expected);
        }
        let Some(Request::Now(Peer::Application(application::Out::Start { phase: None }))) = self.out.pop() else {
            panic!("unexpected start output")
        };
        assert!(self.out.is_empty() && test_access::core(&self.engine).start_opened());
        funding
    }
}

fn restored(connector: Connector) -> Event {
    Event::Connector(connector, Up::Lifecycle(lifecycle::Up::Done { stage: lifecycle::RestartStage::Restored }))
}

fn cursor(rows: u32) -> store::Cursor {
    store::Cursor { interval: rows, after: b"store cursor".as_slice().into() }
}

fn header() -> Record {
    let mut header = Counters::bootstrap([3; 16], crate::settings::Budgets::On).deployment;
    header.commits = COMMITS;
    header.projects = 1;
    header.tasks = 1;
    header.people = 1;
    header.sign_ins = 11;
    Record::Core(CoreRecord::Deployment(header))
}

fn live_rows() -> Box<[Record]> {
    live_rows_with_executors(&environment(), config(SEED), &[])
}

fn live_rows_with_executors(
    env: &Env<Limits>,
    fixture: crate::Config,
    executors: &[(u64, tasks::Executor)],
) -> Box<[Record]> {
    live_rows_with_tasks(env, fixture, executors, None)
}

fn live_rows_with_tasks(
    env: &Env<Limits>,
    fixture: crate::Config,
    executors: &[(u64, tasks::Executor)],
    delegate: Option<(u64, tasks::Contract)>,
) -> Box<[Record]> {
    let declarations = empty_declarations(&fixture);
    let mut core = Core::new(fixture, &declarations, &env.limits).expect("fixture configuration");
    let mut first = finish_start(&mut core, env);
    let mut policy = None;
    for _ in 0..first.len() {
        if let Some(Output::Port(Request::Write(store::Write::Save(
            record @ Record::People(people::Stored::Policy { .. }),
        )))) = first.pop()
        {
            policy = Some(record);
        }
    }
    make_task(&mut core, &env.limits, 1);
    let task = core.tasks.task(1).expect("saved task").clone();
    let mut deployment = header();
    let count = 5_u32.checked_add(u32::try_from(executors.len()).unwrap()).unwrap();
    let mut rows = List::with_capacity(count);
    for row in [
        policy.expect("first start saves the seeded project"),
        Record::People(people::Stored::Person { number: 1, identity: fixtures::newcomer() }),
    ] {
        rows.push(row).expect("fixture row room");
    }
    for &(number, executor) in executors {
        let mut new = new_row(&core, number, task.funder, None);
        new.executor = executor;
        let requester = match &delegate {
            Some((child, contract)) if *child == number => {
                new.funder = tasks::Funder::Task(1);
                new.contract = contract.clone();
                tasks::Party::Task(1)
            }
            _ => tasks::Party::Person(1),
        };
        fixtures::make_batch(&mut core, &env.limits, requester, Box::new([new]));
        let row = core.tasks.task(number).expect("made task");
        rows.push(Record::Tasks(tasks::Stored::Live(Box::new(row.clone())))).expect("fixture row room");
    }
    if let Some(&(number, _)) = executors.last() {
        let Record::Core(CoreRecord::Deployment(header)) = &mut deployment else { panic!("deployment header") };
        header.tasks = number;
    }
    let parent = core.tasks.task(1).expect("saved parent after creating delegates");
    rows.push(Record::Tasks(tasks::Stored::Live(Box::new(parent.clone())))).expect("fixture row room");
    rows.push(deployment).expect("fixture row room");
    rows.push(Record::Tasks(tasks::Stored::Ledger(*core.tasks.funding(task.funder).expect("saved funding"))))
        .expect("fixture row room");
    rows.into_boxed()
}

#[test]
fn each_live_charter_holder_is_told_once_before_the_restore_acknowledgement() {
    use jig_domain_contract::effects;
    const PROJECT: u32 = 1;
    const CHARTER: u32 = 1;
    const LOWEST: u64 = 2;
    const SAME_LABEL: u64 = 3;
    const OTHER: u64 = 4;
    const LABEL: u32 = 12;
    const OTHER_LABEL: u32 = 27;
    let mut env = environment();
    env.limits.tasks.tasks = 4;
    env.limits.tasks.project_tasks = 4;
    let members = [LOWEST, SAME_LABEL, OTHER].map(|task| (task, tasks::Executor::Agent { charter: CHARTER }));
    let mut rows = live_rows_with_executors(&env, config(SEED), &members);
    for row in &mut rows {
        if let Record::Tasks(tasks::Stored::Live(task)) = row
            && task.number >= LOWEST
        {
            task.label = if task.number == OTHER { OTHER_LABEL } else { LABEL };
        }
    }
    let mut world = World::with_env(env, rows, 8);
    world.engine = Engine::new(config(SEED), &super::connectors::declarations(), &world.env.limits).unwrap();
    world.load_to_restore();
    world.phase(Phase::RestoreConnector { connector: FIRST.0 });
    let Some(Request::Ask(FIRST, Ask::Lifecycle(lifecycle::Ask::Restore { .. }))) = world.out.pop() else {
        panic!("expected restore before its notices");
    };
    for (expected_label, expected_task) in [(0, 1), (LABEL, LOWEST), (OTHER_LABEL, OTHER)] {
        let notice = world.out.pop();
        let Some(Request::Ask(connector, Ask::Effects(effects::Ask::CharterHolder { project, charter, label, task }))) =
            notice
        else {
            panic!("expected a charter holder at restoration: {notice:?}");
        };
        assert_eq!(
            (connector, project, charter, label, task),
            (FIRST, PROJECT, CHARTER, expected_label, Some(expected_task))
        );
    }
    assert!(world.out.is_empty(), "the higher task with the same label is not reported");
    world.step(restored(FIRST));
    world.restore(SECOND);
}

#[test]
fn each_connector_is_told_its_live_procedures_after_restore_and_before_catch_up() {
    let mut env = environment();
    env.limits.tasks.tasks = 4;
    env.limits.tasks.project_tasks = 4;
    let members = [
        (2, tasks::Executor::Procedure { connector: FIRST.0, code: 1 }),
        (3, tasks::Executor::Procedure { connector: FIRST.0, code: 1 }),
        (4, tasks::Executor::Procedure { connector: SECOND.0, code: 1 }),
    ];
    let rows = live_rows_with_executors(&env, config(SEED), &members);
    let mut world = World::with_env(env, rows, 8);
    world.open();
    world.phase(Phase::LoadCore);
    world.page();
    let Some(Request::Now(Peer::Application(application::Out::Numbered { .. }))) = world.out.pop() else {
        panic!("numbering before the inbox")
    };
    world.phase(Phase::LoadInbox);
    world.page();
    world.restore(FIRST);
    world.step(restored(SECOND));
    assert!(world.out.is_empty(), "an unsolicited Done sends no contexts");
    world.step(restored(FIRST));
    restored_contexts(&mut world, FIRST, &[2, 3]);
    world.restore(SECOND);
    world.step(restored(SECOND));
    restored_contexts(&mut world, SECOND, &[4]);
    world.linked();
    world.page();
    world.switch();
    world.release();
    world.opened(); // CatchUp for each; no further restored contexts.
}

#[test]
fn a_restored_procedure_context_names_the_person_owning_its_placed_hold() {
    const TASK: u64 = 2;
    const PERSON: u64 = 1;
    const PLACED: u64 = 7;
    let env = environment();
    let executor = tasks::Executor::Procedure { connector: FIRST.0, code: 1 };
    let mut rows = List::uncapped();
    for mut row in live_rows_with_executors(&env, config(SEED), &[(TASK, executor)]) {
        if let Record::Tasks(tasks::Stored::Live(task)) = &mut row
            && task.number == TASK
        {
            task.phase = tasks::Phase::Held {
                was: tasks::Was::Active(tasks::Active::Due),
                why: tasks::Hold::Placed { hold: PLACED },
                source: None,
            };
            task.placed = Some(PLACED);
            task.held_since = Some(task.phase_since);
            task.revisions.hold = 1;
        }
        rows.push(row).expect("fixture row room");
    }
    rows.push(Record::Tasks(tasks::Stored::PlacedHold(Box::new(tasks::PlacedHold {
        number: PLACED,
        project: 1,
        owner: tasks::Owner::Party { person: PERSON },
        scope: tasks::Scope::Subtree { task: TASK },
        mode: tasks::Mode::Stop,
        reason: b"stop this subtree".as_slice().into(),
        revision: 1,
        placed_at: 0,
        lifted: false,
        exempt: Box::new([]),
    }))))
    .expect("fixture row room");
    let mut world = World::with_env(env, rows.into_boxed(), 8);
    world.reach_loaded_restore();
    world.step(restored(FIRST));
    let Some(Request::Ask(FIRST, Ask::Procedures(procedures::Ask::Restored { context }))) = world.out.pop() else {
        panic!("the connector hears the restored procedure context");
    };
    assert_eq!((context.task, context.placed, context.placed_person), (TASK, Some(PLACED), Some(PERSON)));
    world.restore(SECOND);
    world.step(restored(SECOND));
    world.linked();
}

fn restored_contexts(world: &mut World, owner: Connector, tasks: &[u64]) {
    for &task in tasks {
        let Some(Request::Ask(connector, Ask::Procedures(procedures::Ask::Restored { context }))) = world.out.pop()
        else {
            panic!("restored context for {task}, before another ask")
        };
        assert_eq!((connector, context.task, context.root), (owner, task, task));
        assert_eq!(context.executor, tasks::Executor::Procedure { connector: owner.0, code: 1 });
        assert_eq!(context.phase, tasks::Phase::Active(tasks::Active::Due));
    }
}

fn census(commit: u64) -> Event {
    Event::Store(store::In::Census(Box::new(StoreCensus { commit, since: 1, keyspaces: List::with_capacity(0) })))
}

#[test]
fn empty_store_opens_through_every_phase() {
    let mut world = World::new(Box::new([]), 2);
    world.reach_restore();
    world.reach_sweep();
    world.page();
    world.switch();
    let resume = world.continuation();
    world.step(Event::Resume(Resume(Token::new(u64::MAX))));
    assert!(
        world.out.is_empty() && !test_access::core(&world.engine).start_opened(),
        "an unknown continuation opens nothing"
    );
    world.step(Event::Resume(resume));
    world.opened();
    world.step(Event::Resume(resume));
    assert!(world.out.is_empty(), "a released continuation is not taken twice");
}

#[test]
fn connector_catches_up_once_both_halves_have_reported() {
    use lifecycle::RestartStage::{ReadAfresh, Settled};

    let mut world = World::new(Box::new([]), 2);
    world.reach_restore();
    world.reach_sweep();
    world.page();
    world.switch();
    world.release();
    world.opened();

    let done = |connector, stage| Event::Connector(connector, Up::Lifecycle(lifecycle::Up::Done { stage }));
    for (connector, stage) in [(FIRST, ReadAfresh), (SECOND, Settled), (FIRST, ReadAfresh)] {
        world.step(done(connector, stage));
        assert!(world.out.is_empty(), "one half per connector does not suffice");
    }
    for (connector, stage) in [(SECOND, ReadAfresh), (FIRST, Settled)] {
        world.step(done(connector, stage));
        let Some(Request::Now(Peer::Application(application::Out::CaughtUp { connector: found }))) = world.out.pop()
        else {
            panic!("the second report completes catch-up");
        };
        assert_eq!(found, connector.0);
        assert!(world.out.is_empty());
        world.step(done(connector, stage));
        assert!(world.out.is_empty(), "a duplicate report does not catch up a second time");
    }
}

#[test]
fn missing_charter_refuses_on_the_application_port_at_link() {
    const MISSING: u32 = 2;
    let mut rows = live_rows();
    for row in &mut rows {
        if let Record::Tasks(tasks::Stored::Live(task)) = row {
            task.part = tasks::ExecutorPart::new(tasks::Executor::Agent { charter: MISSING });
        }
    }
    let mut world = World::new(rows, 2);
    world.reach_loaded_restore();
    world.step(restored(FIRST));
    world.restore(SECOND);
    world.step(restored(SECOND));
    world.phase(Phase::Link);
    let Some(Request::Now(Peer::Application(application::Out::Refused { phase: Phase::Link, failure }))) =
        world.out.pop()
    else {
        panic!("the missing charter refuses the start at Link");
    };
    assert_eq!(
        failure,
        Failure::Link {
            record: Key::Tasks(tasks::Key::Live(1)),
            linked: Linked::Charter { charter: MISSING, revision: 1 },
        }
    );
    assert!(world.out.is_empty(), "the refused start asks for no next phase");
}

const FIRST_PROJECT: u32 = 1;
const SECOND_PROJECT: u32 = 2;
const FIRST_PERIOD: application::FundingPeriod = application::FundingPeriod {
    number: 4,
    began: Wall::from_nanos(2),
    next: Some(Wall::from_nanos(17)),
    period_spend: 800,
};
const SECOND_PERIOD: application::FundingPeriod =
    application::FundingPeriod { number: 7, began: Wall::from_nanos(5), next: None, period_spend: 900 };

fn funding_world(second: Option<application::FundingPeriod>) -> World {
    let Record::Core(CoreRecord::Deployment(mut deployment)) = header() else { panic!("deployment fixture") };
    deployment.projects = 2;
    let mut rows = List::with_capacity(5);
    rows.push(Record::Core(CoreRecord::Deployment(deployment))).expect("header");
    let configured = config(SEED);
    for (project, name, spend, period) in [
        (FIRST_PROJECT, "First", FIRST_PERIOD.period_spend, Some(FIRST_PERIOD)),
        (SECOND_PROJECT, "Second", SECOND_PERIOD.period_spend, second),
    ] {
        let mut given = configured.seed_projects.first().expect("seed project").policy.clone();
        given.policy.period_spend = spend;
        let value = crate::admission::policy::snapshot(&given.policy, &given.permissions, &given.templates)
            .expect("recorded project policy");
        rows.push(Record::People(people::Stored::Policy { project, name: name.into(), value }))
            .expect("project policy");
        if let Some(period) = period {
            rows.push(Record::Tasks(tasks::Stored::Ledger(tasks::FundingRecord {
                funder: tasks::Funder::Period { project, period: period.number },
                parent: None,
                period: Some(tasks::PeriodTimes { began: period.began, next: period.next }),
                numbers: tasks::Numbers { budget: 600, spent: 0, spent_below: 0, reserved: 0 },
                made: 0,
                closed: false,
            })))
            .expect("project period");
        }
    }
    let mut env = environment();
    env.wall = STARTED_AT;
    env.limits.authority.projects = 2;
    env.limits.people.projects = 3;
    World { engine: fresh_engine(&env.limits), env, out: Queue::uncapped(), store: Store::new(rows.into_boxed(), 2) }
}

#[test]
fn opening_reports_each_restored_project_period() {
    let funding = funding_world(Some(SECOND_PERIOD)).reach_loaded_open();
    assert_eq!(funding.periods.as_slice(), &[(FIRST_PROJECT, FIRST_PERIOD), (SECOND_PROJECT, SECOND_PERIOD)]);
}

#[test]
fn opening_reports_policy_without_an_open_funding_period() {
    let funding = funding_world(None).reach_loaded_open();
    assert_eq!(funding.periods.as_slice(), &[(FIRST_PROJECT, FIRST_PERIOD)]);
    assert_eq!(
        funding.policies.as_slice(),
        &[
            (people::DEPLOYMENT, Some(DEPLOYMENT_SPEND)),
            (FIRST_PROJECT, Some(FIRST_PERIOD.period_spend)),
            (SECOND_PROJECT, Some(SECOND_PERIOD.period_spend)),
        ]
    );
}

#[test]
fn a_loaded_clean_header_is_not_pending() {
    let mut world = World::new(live_rows(), 2);
    world.reach_loaded_open();
    super::application_port::assert_header_pending(&mut world.engine, &world.env, false);
}

#[test]
fn header_reports_numbering_in_its_page_decision() {
    let mut world = World::new(live_rows(), 2);
    world.open();
    world.phase(Phase::LoadCore);
    world.page();
    let Some(Request::Now(Peer::Application(application::Out::Numbered { commits: COMMITS }))) = world.out.pop() else {
        panic!("unexpected start output")
    };
    let Some(Request::Held(Peer::Store(store::Out::Load {
        range: store::Range::Start { after: Some(_), .. }, ..
    }))) = world.out.pop()
    else {
        panic!("unexpected start output")
    };
    assert!(world.out.is_empty());
}

#[test]
fn live_pages_echo_the_cursor_and_restore_the_project_and_task() {
    let mut world = World::new(live_rows(), 2);
    world.open();
    world.phase(Phase::LoadCore);
    let mut before = None;
    for after in [None, Some(cursor(2)), Some(cursor(4))] {
        let (load, range) = world.load();
        assert_eq!(range, store::Range::Start { ranges: Box::new(RestoreRange::LIVE), after });
        assert_ne!(before, Some(load));
        let input = world.store.load(load, range);
        world.step(input);
        if before.is_none() {
            let Some(Request::Now(Peer::Application(application::Out::Numbered { .. }))) = world.out.pop() else {
                panic!("unexpected start output")
            };
        }
        before = Some(load);
    }
    world.phase(Phase::LoadInbox);
    world.page();
    world.restore(FIRST);
    world.reach_sweep();
    world.page();
    world.switch();
    world.release();
    world.opened();
    assert!(test_access::core(&world.engine).projects.numbers().as_slice().contains(&1));
    assert_eq!(test_access::core(&world.engine).tasks.task(1).expect("restored task").project, 1);
}

#[test]
fn sweep_waits_for_each_erase_and_keeps_the_open_wall_time() {
    let mut rows = List::with_capacity(8);
    for row in live_rows() {
        rows.push(row).expect("room for live rows");
    }
    for number in [9, 10, 11] {
        rows.push(Record::People(people::Stored::SignIn { number, person: 1, expires: Wall::from_nanos(number) }))
            .expect("room for expired sign-ins");
    }
    let mut world = World::new(rows.into_boxed(), 2);
    world.open();
    world.phase(Phase::LoadCore);
    world.page();
    let Some(Request::Now(Peer::Application(application::Out::Numbered { .. }))) = world.out.pop() else {
        panic!("unexpected start output")
    };
    for _ in 0_u8..3 {
        world.page();
    }
    world.phase(Phase::LoadInbox);
    world.page();
    world.restore(FIRST);
    world.reach_sweep();
    world.env.wall = Wall::EPOCH;
    // Consume each page until the first expiry. Each erase is the only write of its decision,
    // and comes before its held release, never alongside a further load or phase.
    let mut pages = 0_u8;
    for number in [9, 10, 11] {
        while let Some(Request::Held(Peer::Store(store::Out::Load { .. }))) = world.out.iter().next() {
            world.page();
            pages = pages.checked_add(1).expect("fixture pages");
        }
        let Some(Request::Write(store::Write::Erase(Key::People(people::Key::SignIn(found))))) = world.out.pop() else {
            panic!("unexpected start output")
        };
        assert_eq!(found, number);
        let Some(Request::Held(Peer::Resume(resume))) = world.out.pop() else { panic!("each erase holds its release") };
        assert!(world.out.is_empty(), "nothing follows the erase until release");
        world.step(Event::Resume(resume));
    }
    assert_eq!(pages, 2, "three expiries span two pages");
    let (load, range) = world.load();
    assert_eq!(range, store::Range::Start { ranges: Box::new([RestoreRange::People]), after: Some(cursor(4)) });
    world.step(world.store.load(load, range));
    world.switch();
    world.release();
    world.opened();
}

#[test]
fn only_the_current_connector_finishes_restore_and_roles_decide_nothing() {
    let mut world = World::new(Box::new([]), 2);
    world.reach_restore();
    world.step(restored(SECOND));
    assert!(world.out.is_empty(), "the second connector has not been asked");
    let name = resources::Name { connector: FIRST.0, path: Box::new([b"resource".as_slice().into()]) };
    let report = || {
        Up::Resources(resources::Up::Resource {
            project: 1,
            name: name.clone(),
            role: resources::ResourceRole::Context,
            hold: resources::HoldKind::Exclusive { wait: true },
        })
    };
    let key = ResourceKey { project: 1, name: name.clone() };
    world.step(Event::Connector(SECOND, report()));
    assert!(test_access::core(&world.engine).effects.resource_roles().get(&key).is_none());
    world.step(Event::Connector(FIRST, report()));
    assert!(world.out.is_empty(), "restored roles do not decide the reported hold");
    assert_eq!(
        test_access::core(&world.engine).effects.resource_roles().get(&key),
        Some(&resources::ResourceRole::Context)
    );
    world.step(restored(FIRST));
    world.restore(SECOND);
    world.step(restored(FIRST));
    assert!(world.out.is_empty(), "a stale report cannot complete the next connector");
}

fn restored_task_contexts(world: &mut World, connector: Connector, tasks: Box<[u64]>) -> Box<[requests::NamedTask]> {
    const REQUEST: Token = Token::new(91);
    world.step(Event::Connector(connector, Up::Resources(resources::Up::TaskContexts { request: REQUEST, tasks })));
    let Some(Request::Ask(answerer, Ask::Resources(resources::Ask::TaskContexts { request: REQUEST, tasks }))) =
        world.out.pop()
    else {
        panic!("the exchange answers during restore");
    };
    assert_eq!(answerer, connector);
    assert!(world.out.is_empty(), "the exchange does not advance startup");
    tasks
}

const RESTORED_AGENT: u64 = 1;
const NO_REFERENCES: u32 = 0;

fn restoring_live_tasks(references: u32) -> World {
    const ROWS: u32 = 5; // The live fixture fits in one page.
    let mut env = environment();
    env.limits.tasks.references = references;
    let mut world = World::with_env(env, live_rows(), ROWS);
    world.reach_loaded_restore();
    world
}

#[test]
fn a_restoring_connector_can_read_one_task_without_references() {
    let mut world = restoring_live_tasks(NO_REFERENCES);
    let answers = restored_task_contexts(&mut world, FIRST, Box::new([RESTORED_AGENT]));
    let [
        requests::NamedTask {
            task: RESTORED_AGENT,
            context: Some(agent),
            handed_down: Some(_),
            live_conversation_requester: Some(1),
        },
    ] = answers.as_ref()
    else {
        panic!("expected one live agent with context: {answers:?}");
    };
    assert_eq!((agent.task, agent.executor), (RESTORED_AGENT, tasks::Executor::Agent { charter: 1 }));
}

#[test]
fn oversized_restore_batches_return_no_rows() {
    const FIXTURE_REFERENCES: u32 = 2;
    const UNKNOWN: u64 = 2;
    const ANOTHER_UNKNOWN: u64 = 3;
    for (references, tasks) in [
        (NO_REFERENCES, [RESTORED_AGENT, UNKNOWN].as_slice()),
        (FIXTURE_REFERENCES, [RESTORED_AGENT, UNKNOWN, ANOTHER_UNKNOWN].as_slice()),
    ] {
        let mut world = restoring_live_tasks(references);
        let answers = restored_task_contexts(&mut world, FIRST, tasks.into());
        assert!(answers.is_empty(), "oversized batch with {references} references: {answers:?}");
    }
}

#[test]
fn only_the_restoring_connector_can_read_live_nonholders() {
    const ENDED: u64 = 2;
    const ROWS: u32 = 6; // The five live fixture rows and one archived task.
    let mut rows = List::with_capacity(ROWS);
    let ended = fixtures::ended_report(ENDED, tasks::Party::Person(1));
    rows.push(Record::Tasks(tasks::Stored::Ended(Box::new(ended)))).unwrap();
    for mut row in live_rows() {
        if let Record::Core(CoreRecord::Deployment(header)) = &mut row {
            header.tasks = ENDED;
        }
        rows.push(row).unwrap();
    }
    let mut world = World::new(rows.into_boxed(), ROWS);
    world.reach_loaded_restore();
    let answers = restored_task_contexts(&mut world, FIRST, Box::new([ENDED, RESTORED_AGENT]));
    let [
        requests::NamedTask { task: ENDED, context: None, handed_down: None, live_conversation_requester: None },
        requests::NamedTask {
            task: RESTORED_AGENT,
            context: Some(agent),
            handed_down: Some(_),
            live_conversation_requester: Some(1),
        },
    ] = answers.as_ref()
    else {
        panic!("only the live agent has facts, and rows are in request order: {answers:?}");
    };
    assert_eq!((agent.task, agent.executor), (RESTORED_AGENT, tasks::Executor::Agent { charter: 1 }));
    let absent = [requests::NamedTask {
        task: RESTORED_AGENT,
        context: None,
        handed_down: None,
        live_conversation_requester: None,
    }];
    assert_eq!(restored_task_contexts(&mut world, SECOND, Box::new([RESTORED_AGENT])).as_ref(), &absent);
    world.step(restored(FIRST));
    world.restore(SECOND);
    assert_eq!(restored_task_contexts(&mut world, FIRST, Box::new([RESTORED_AGENT])).as_ref(), &absent);
}

#[test]
fn a_connector_learns_its_standing_holds_and_writers_immediately_after_restore() {
    let run_resource = resources::Name { connector: FIRST.0, path: Box::new([b"a run".as_slice().into()]) };
    let effect_resource = resources::Name { connector: FIRST.0, path: Box::new([b"an effect".as_slice().into()]) };
    let run = resources::Writer::Run { task: 1, attempt: 1 };
    let effect = resources::Writer::Effect { entry: 1 };
    let mut rows = List::with_capacity(7);
    for mut row in live_rows() {
        if let Record::Tasks(tasks::Stored::Live(task)) = &mut row {
            task.holds_taken = true;
            task.holdings = Box::new([
                resources::Holding::Write { resource: run_resource.clone(), kind: 1, idle_bound: None },
                resources::Holding::Write { resource: effect_resource.clone(), kind: 1, idle_bound: None },
            ]);
        }
        rows.push(row).unwrap();
    }
    for (number, resource, writer) in [(1, &run_resource, run), (2, &effect_resource, effect)] {
        rows.push(Record::Tasks(tasks::Stored::Writer(tasks::WriterSlot {
            number,
            resource: resource.clone(),
            writer,
            lost: writer == run,
        })))
        .unwrap();
    }
    let mut world = World::new(rows.into_boxed(), 7);
    world.reach_loaded_restore();
    for name in [&run_resource, &effect_resource] {
        world.step(Event::Connector(
            FIRST,
            Up::Resources(resources::Up::Resource {
                project: 1,
                name: name.clone(),
                role: resources::ResourceRole::Owned,
                hold: resources::HoldKind::Exclusive { wait: true },
            }),
        ));
        assert!(world.out.is_empty());
    }
    world.step(restored(FIRST));
    for name in [&run_resource, &effect_resource] {
        let Some(Request::Ask(FIRST, Ask::Resources(resources::Ask::HoldTaken { task: 1, resource, context }))) =
            world.out.pop()
        else {
            panic!("expected the standing hold for {name:?}");
        };
        assert_eq!(&resource, name);
        assert_eq!((context.task, context.executor), (1, tasks::Executor::Agent { charter: 1 }));
    }
    for expected in [
        resources::Ask::WriterTaken { task: Some(1), resource: run_resource, writer: run },
        resources::Ask::WriterTaken { task: None, resource: effect_resource, writer: effect },
    ] {
        let Some(Request::Ask(connector, Ask::Resources(ask))) = world.out.pop() else {
            panic!("expected standing resource notification {expected:?}");
        };
        assert_eq!((connector, ask), (FIRST, expected));
    }
    world.restore(SECOND);
    world.step(restored(SECOND));
    world.phase(Phase::Link); // No standing resources were told to the second connector.
}

#[test]
fn a_connector_learns_its_pending_claim_after_restore() {
    const TASK: u64 = 1;
    let resource = resources::Name { connector: FIRST.0, path: Box::new([b"claimed".as_slice().into()]) };
    let mut rows = live_rows();
    for row in &mut rows {
        if let Record::Tasks(tasks::Stored::Live(task)) = row {
            task.holds_taken = false;
            task.holdings =
                Box::new([resources::Holding::Write { resource: resource.clone(), kind: 1, idle_bound: None }]);
        }
    }
    let mut world = World::new(rows, 5);
    world.reach_loaded_restore();
    world.step(Event::Connector(
        FIRST,
        Up::Resources(resources::Up::Resource {
            project: 1,
            name: resource.clone(),
            role: resources::ResourceRole::Owned,
            hold: resources::HoldKind::Exclusive { wait: true },
        }),
    ));
    world.step(restored(FIRST));
    let Some(Request::Ask(
        FIRST,
        Ask::Resources(resources::Ask::HoldClaimed { task: TASK, resource: claimed, context }),
    )) = world.out.pop()
    else {
        panic!("expected a pending claim with context");
    };
    assert_eq!(claimed, resource);
    assert_eq!((context.task, context.executor), (TASK, tasks::Executor::Agent { charter: 1 }));
    world.restore(SECOND);
    world.step(restored(SECOND));
    world.phase(Phase::Link);
}

#[test]
fn a_restored_gathering_hold_tells_its_recipe_and_executor() {
    const TASK: u64 = 1;
    const RECIPE: &[u8] = b"gather";
    const ROWS: u32 = 6; // The five live fixture rows plus the gathering's work.
    use crate::{GATHERING, RECURRING};
    let executor = tasks::Executor::Procedure { connector: RECURRING, code: GATHERING };
    let flags = tasks::Flags { ended_by: tasks::EndedBy::Requester, ..tasks::Flags::PLAIN };
    let resource = resources::Name { connector: FIRST.0, path: Box::new([b"owned".as_slice().into()]) };
    let mut recipe = crate::tests::request_context::recipe(
        RECIPE,
        tasks::RecipeExecutor::Procedure { connector: RECURRING, code: GATHERING },
        Box::new([]),
    );
    recipe.template.flags = flags;
    recipe.parameters = Box::new([jig_domain_contract::ops::Parameter::Number { name: 1, value: 42 }]);
    let recipes = tasks::Recipes {
        origin: None,
        name: b"sample".as_slice().into(),
        shown: Box::new([]),
        source: Box::new([]),
        revision: 2,
        parameters: Box::new([]),
        recipes: Box::new([recipe]),
    };
    let mut rows = List::with_capacity(ROWS);
    for mut row in live_rows() {
        if let Record::Tasks(tasks::Stored::Live(task)) = &mut row {
            task.part = tasks::ExecutorPart::new(executor);
            task.flags = flags;
            task.work = TASK;
            task.recipe = Some(RECIPE.into());
            task.holds_taken = true;
            task.holdings =
                Box::new([resources::Holding::Write { resource: resource.clone(), kind: 1, idle_bound: None }]);
        }
        rows.push(row).unwrap();
    }
    rows.push(Record::Tasks(tasks::Stored::Work(Box::new(tasks::WorkRecord {
        root: TASK,
        project: 1,
        charters: 0,
        start: RECIPE.into(),
        recipes: Box::new(recipes.clone()),
    }))))
    .unwrap();
    let mut world = World::new(rows.into_boxed(), ROWS);
    world.reach_loaded_restore();
    world.step(Event::Connector(
        FIRST,
        Up::Resources(resources::Up::Resource {
            project: 1,
            name: resource.clone(),
            role: resources::ResourceRole::Owned,
            hold: resources::HoldKind::Exclusive { wait: true },
        }),
    ));
    world.step(restored(FIRST));
    let Some(Request::Ask(FIRST, Ask::Resources(resources::Ask::HoldTaken { task: TASK, resource: held, context }))) =
        world.out.pop()
    else {
        panic!("expected the restored gathering's hold: {:?}", world.out);
    };
    assert_eq!(held, resource);
    assert_eq!(
        (context.task, context.executor, context.recipe.as_deref(), context.recipes.as_deref()),
        (TASK, executor, Some(RECIPE), Some(&recipes))
    );
    world.restore(SECOND);
}

#[test]
fn account_hold_restores_before_its_owning_connectors_procedure_context() {
    const TASK: u64 = 2;
    const WORDS: &[u8] = b"no room in the account";
    let env = environment();
    let executor = tasks::Executor::Procedure { connector: FIRST.0, code: 1 };
    let rows = live_rows_with_executors(&env, config(SEED), &[(TASK, executor)]);
    let mut world = World::with_env(env, rows, 8);
    world.reach_loaded_restore();
    world.step(restored(FIRST));
    restored_contexts(&mut world, FIRST, &[TASK]);
    world.restore(SECOND);
    world.step(restored(SECOND));
    world.linked();
    world.page();
    world.switch();
    world.release();
    world.opened();

    let why = tasks::Hold::ResourceUnavailable;
    let source = Box::new(tasks::HoldSource::Account { connector: FIRST.0, entry: None, words: WORDS.into() });
    world.step(Event::Connector(
        FIRST,
        Up::Resources(resources::Up::Hold { task: TASK, why, source: Some(source), fence: None }),
    ));
    let revision = test_access::core(&world.engine).tasks.task(TASK).expect("held task").revisions.hold;
    let mut records = Map::with_capacity(world.store.rows.len().checked_add(world.out.len()).unwrap());
    for (key, record) in &world.store.rows {
        assert!(records.insert(key.clone(), record.clone()).unwrap().is_none());
    }
    while let Some(request) = world.out.pop() {
        if let Request::Write(store::Write::Erase(key)) = &request {
            drop(records.remove(key));
        } else if let Request::Write(store::Write::Save(record)) = request {
            drop(records.insert(record.key(), record).expect("room for decision's saves"));
        }
    }
    let Some(Record::Tasks(tasks::Stored::Live(row))) = records.get(&Key::Tasks(tasks::Key::Live(TASK))) else {
        panic!("the store retains the live task");
    };
    let tasks::Phase::Held { why: saved, .. } = row.phase else { panic!("the store retained the hold") };
    assert_eq!((row.revisions.hold, saved), (revision, why));

    let mut restarted = World {
        engine: fresh_engine(&world.env.limits),
        env: world.env,
        out: Queue::uncapped(),
        store: Store { rows: records, bound: world.store.bound },
    };
    restarted.reach_loaded_restore();
    restarted.step(restored(FIRST));
    let expected = resources::Ask::TaskHold {
        task: TASK,
        project: 1,
        revision,
        held: Some(resources::TaskHold { why, entry: None, words: WORDS.into() }),
    };
    let Some(Request::Ask(connector, Ask::Resources(ask))) = restarted.out.pop() else {
        panic!("standing account hold comes first after Restore");
    };
    assert_eq!((connector, ask), (FIRST, expected));
    let Some(Request::Ask(connector, Ask::Procedures(procedures::Ask::Restored { context }))) = restarted.out.pop()
    else {
        panic!("the hold precedes the procedure context");
    };
    assert_eq!((connector, context.task, context.revisions.hold), (FIRST, TASK, revision));
    restarted.restore(SECOND);
    restarted.step(restored(FIRST));
    assert!(restarted.out.is_empty(), "a repeated Restored does not repeat the hold");
    restarted.step(restored(SECOND));
    restarted.linked();
    restarted.page();
    restarted.switch();
    restarted.release();
    restarted.opened(); // Catch-up follows without repeating the hold.
}

#[test]
fn unfit_refuses_once_in_the_owning_connector_phase() {
    let mut world = World::new(Box::new([]), 2);
    world.reach_restore();
    let unfit =
        |connector| Event::Connector(connector, Up::Settings(settings::Up::Unfit { kind: 3, scope: 5, number: 7 }));
    world.step(unfit(SECOND));
    assert!(world.out.is_empty());
    world.step(unfit(FIRST));
    let Some(Request::Now(Peer::Application(application::Out::Refused {
        phase: Phase::RestoreConnector { connector: 1 },
        failure: Failure::Application { kind: 3, scope: 5, number: 7, why: ApplicationWhy::Shape },
    }))) = world.out.pop()
    else {
        panic!("unexpected start output")
    };
    world.step(unfit(FIRST));
    world.step(restored(FIRST));
    assert!(world.out.is_empty(), "a refused start neither speaks again nor advances");
}

#[test]
fn missing_owner_refuses_at_link_once() {
    let mut world = World::new(Box::new([]), 2);
    world.open();
    world.phase(Phase::LoadCore);
    world.page();
    world.release();
    world.phase(Phase::LoadInbox);
    let (load, _) = world.load();
    let record = Key::People(people::Key::EndedRead { task: 1, party: 1 });
    let target = Key::Tasks(tasks::Key::Ended(1));
    world.step(Event::Store(store::In::Loaded {
        load,
        result: store::Answer::Rows(store::Rows::Start {
            items: Box::new([store::Item::Missing { record: record.clone(), target: target.clone() }]),
            next: None,
        }),
    }));
    world.restore(FIRST);
    world.step(restored(FIRST));
    world.restore(SECOND);
    world.step(restored(SECOND));
    world.phase(Phase::Link);
    let Some(Request::Now(Peer::Application(application::Out::Refused {
        phase: Phase::Link,
        failure: Failure::Link { record: found, linked: Linked::Record(linked) },
    }))) = world.out.pop()
    else {
        panic!("unexpected start output")
    };
    assert_eq!(found, record);
    assert_eq!(linked, target);
    world.step(restored(SECOND));
    assert!(world.out.is_empty());
}

#[test]
fn failed_or_wrong_start_page_keeps_its_phase() {
    for result in [
        store::Answer::Failed(store::Failure::Failed),
        store::Answer::Rows(store::Rows::Records { records: Box::new([]), more: false }),
    ] {
        let mut world = World::new(Box::new([]), 2);
        world.open();
        world.phase(Phase::LoadCore);
        let (load, range) = world.load();
        world.step(Event::Store(store::In::Loaded { load, result }));
        assert!(world.out.is_empty(), "a failed page does not ask or refuse a new phase");
        world.step(world.store.load(load, range));
        assert!(world.out.is_empty());
        assert_eq!(test_access::core(&world.engine).start_phase(), Some(Phase::LoadCore));
    }
}

#[test]
fn store_reports_wait_for_adoption_and_then_apply_immediately() {
    let mut world = World::new(Box::new([]), 2);
    world.open();
    world.phase(Phase::LoadCore);
    let (load, range) = world.load();
    for seen in [5, 6] {
        world.step(Event::Store(store::In::Fill { bytes: seen }));
        world.step(census(seen));
    }
    assert_eq!(test_access::core(&world.engine).store.fill(), 0);
    assert!(test_access::core(&world.engine).store.census().is_none());
    world.step(world.store.load(load, range));
    world.release();
    world.phase(Phase::LoadInbox);
    world.page();
    world.restore(FIRST);
    world.reach_sweep();
    world.page();
    world.switch();
    assert!(test_access::core(&world.engine).store.census().is_none(), "reports stay buffered through the Wires write");
    world.release();
    world.opened();
    assert_eq!(test_access::core(&world.engine).store.census().expect("latest census applied").commit, 6);
    assert_eq!(test_access::core(&world.engine).store.fill(), 6);
    world.step(census(7));
    assert_eq!(test_access::core(&world.engine).store.census().expect("latest census applied").commit, 7);
    world.step(Event::Store(store::In::Fill { bytes: 7 }));
    assert_eq!(test_access::core(&world.engine).store.fill(), 7);
}

#[test]
fn stopping_drops_an_outstanding_start_page() {
    let mut world = World::new(live_rows(), 2);
    world.open();
    world.phase(Phase::LoadCore);
    let (load, range) = world.load();
    world.step(Event::Application(application::In::Stopping));
    let Some(Request::Held(Peer::Application(application::Out::Drained))) = world.out.pop() else {
        panic!("stopping drains")
    };
    world.step(world.store.load(load, range));
    assert!(world.out.is_empty(), "a page delivered after stopping cannot number or load again");
    assert_eq!(test_access::core(&world.engine).start_phase(), Some(Phase::LoadCore));
}

#[test]
fn stopping_drops_the_held_wires_flight() {
    let mut world = World::new(Box::new([]), 2);
    world.reach_restore();
    world.reach_sweep();
    world.page();
    world.switch();
    let resume = world.continuation();
    let core = test_access::core(&world.engine);
    let (_, token, kind, owner) = core.inspection_flight(0).expect("the held Wires flight is inspected");
    assert_eq!((token, kind, owner), (resume.0, "start resume", None));

    world.step(Event::Application(application::In::Stopping));
    let Some(Request::Held(Peer::Application(application::Out::Drained))) = world.out.pop() else {
        panic!("stopping drains the start");
    };
    assert!(test_access::core(&world.engine).inspection_flight(0).is_none());
    world.step(Event::Resume(resume));
    assert!(world.out.is_empty(), "the halted start's Resume is stale");
    let core = test_access::core(&world.engine);
    assert_eq!(core.start_phase(), Some(Phase::Wires));
    assert!(!core.start_opened());
}

#[test]
fn every_store_input_and_resume_bypass_the_watermark() {
    for input in [
        Event::Store(store::In::Opened { pending: false }),
        Event::Store(store::In::Loaded { load: Token::new(1), result: store::Answer::Failed(store::Failure::Busy) }),
        Event::Store(store::In::Switched),
        Event::Store(store::In::Fill { bytes: 0 }),
        census(1),
        Event::Resume(Resume(Token::new(1))),
    ] {
        assert_eq!(engine::class(&input), Class::Taken, "{input:?} must be taken when new work waits");
    }
}

#[test]
fn link_tells_the_charter_facts_before_the_open_revision() {
    let env = Env { wall: STARTED_AT, ..environment() };
    let engine = super::engine_with_settings_notices(&env.limits, true, true);
    let mut start = World { engine, env, out: Queue::uncapped(), store: Store::new(Box::new([]), 2) };
    let charter = start.engine.core.settings.current().charter(1).unwrap().clone();
    start.reach_restore();
    start.step(restored(FIRST));
    start.restore(SECOND);
    start.step(restored(SECOND));
    let mut reported = false;
    for request in &start.out {
        if let Request::Now(Peer::Application(application::Out::SettingsRestored { charters, .. })) = request {
            assert!(!reported);
            let [facts] = charters.as_ref() else { panic!("one configured charter: {charters:?}") };
            assert_eq!(facts.made, charter);
            assert_eq!(facts.offered.as_deref(), Some(&charter));
            reported = true;
        }
        if let Request::Ask(_, Ask::Settings(settings::Ask::Revision { .. })) = request {
            panic!("the connector revision waits until Open");
        }
    }
    assert!(reported && !start.engine.core.start_opened());
}
