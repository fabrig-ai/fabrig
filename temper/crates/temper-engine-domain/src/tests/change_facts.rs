//! Changes rows join live ancestry or bounded ended loads, without storing provenance
//! (client/forge/records.md, Where each row came from).
use super::{projection_settled::live_task, resume_fixture as fixture};
use crate::{
    Decision, Delivery, Domain, Event, Limits, PartyInput, PartyRequest, Record, Request, StoreInput, StoreRequest,
};
use jig_domain_core as core;
use jig_domain_core::test_access;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Token, Wall};
use temper_client_protocol_wire::v1 as w;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as change;

const PROJECT: u32 = 1;
const HELD_SINCE: Wall = Wall::from_nanos(123);
const REQUESTER: u64 = 1;
const OTHER_READER: u64 = 2;
const GOAL: u64 = 2;
const CHAT: u64 = 4;
const LONE: u64 = 5;

pub(super) fn lineage() -> [tasks::TaskRecord; 3] {
    let (root, _, task) = live_task(Some(1), tasks::Executor::Procedure { connector: 0, code: 1 });
    let mut milestone = test_access::core(&root.engine).tasks.task(task).unwrap().clone();
    milestone.number = 1;
    milestone.root = 1;
    milestone.spec.words = b"Store shape\nMilestone words".as_slice().into();
    milestone.part =
        tasks::ExecutorPart::new(tasks::Executor::Procedure { connector: core::RECURRING, code: core::GATHERING });
    milestone.flags.ended_by = tasks::EndedBy::Requester;
    milestone.delegates = Box::new([2]);
    let mut goal = milestone.clone();
    goal.number = 2;
    goal.requester = tasks::Party::Task(1);
    goal.depth = 1;
    goal.part = tasks::ExecutorPart::new(tasks::Executor::Procedure { connector: 0, code: 1 });
    goal.flags = tasks::Flags::PLAIN;
    goal.spec.words = b"Ship the store\nGoal words".as_slice().into();
    goal.delegates = Box::new([3]);
    let mut change = goal.clone();
    change.number = 3;
    change.requester = tasks::Party::Task(2);
    change.depth = 2;
    change.tracked = None;
    change.spec.words = b"Change".as_slice().into();
    change.delegates = Box::new([]);
    [milestone, goal, change]
}

fn ledger() -> Record {
    let (root, _, number) = live_task(None, tasks::Executor::Procedure { connector: 0, code: 1 });
    let row = test_access::core(&root.engine).tasks.task(number).unwrap();
    Record::Core(core::Record::Tasks(tasks::Stored::Ledger(
        *test_access::core(&root.engine).tasks.funding(row.funder).unwrap(),
    )))
}

fn root(rows: &[tasks::TaskRecord]) -> (Domain, Env<Limits>) {
    root_with(rows, &reader_records())
}

fn reader_records() -> [Record; 2] {
    [
        person_record(REQUESTER, b"drafter", b"Drafter"),
        Record::Core(core::Record::People(people::Stored::Roles {
            project: 1,
            holdings: Box::new([people::Holding { person: REQUESTER, role: people::Role::Owner }]),
        })),
    ]
}

fn provenance_limits() -> Limits {
    let mut limits = fixture::limits();
    limits.tasks.tasks = 4;
    limits.people.inbox_tasks = 8;
    limits.tasks.project_tasks = 4;
    limits.tasks.project_goals = 4;
    limits.tasks.tree_tasks = 4;
    limits.tasks.inbox_bytes = 256;
    limits.tasks.depth = 3;
    limits
}

pub(super) fn root_with(rows: &[tasks::TaskRecord], extra: &[Record]) -> (Domain, Env<Limits>) {
    let limits = provenance_limits();
    let mut records = List::uncapped();
    if !rows.is_empty() {
        records.push(ledger()).unwrap();
    }
    for row in rows {
        records.push(Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row.clone()))))).unwrap();
    }
    for record in extra {
        records.push(record.clone()).unwrap();
    }
    fixture::root_with_records(fixture::config(7), &limits, records.as_slice())
}

fn document(task: u64) -> forge::ChangesView {
    let landed = forge::ChangesLanded {
        work: None,
        goal: None,
        chat: None,
        milestone: None,
        signed: Box::new([]),
        task,
        title: b"Change".as_slice().into(),
        at: Wall::EPOCH,
        commit: [7; 32],
        default_branch: true,
    };
    forge::ChangesView {
        catching_up: None,
        project: 1,
        landing: b"main".as_slice().into(),
        more: 0,
        landed_more: 0,
        landed_default_more: 0,
        landed_signoffs: None,
        landed: Box::new([landed.clone()]),
        landed_default: Box::new([landed]),
        queues: Box::new([forge::ChangesQueue {
            batch: Box::new([]),
            waiting: 0,
            home: false,
            repository: b"owner/repo".as_slice().into(),
            branch: b"main".as_slice().into(),
            red: false,
            way: temper_engine_domain_forge_change::Way::Turn,
            changes: Box::new([forge::ChangesQueued {
                task,
                title: b"Change".as_slice().into(),
                ready_since: Wall::EPOCH,
                checks_since: None,
                goal: None,
                chat: None,
                milestone: None,
            }]),
            in_flight: Some(forge::TrainLanding {
                members: 0,
                since: Wall::EPOCH,
                task: 99,
                member: task,
                title: b"Change".as_slice().into(),
                round: 1,
                step: forge::LandingStep::Preparing,
                probe: None,
                ready_since: Wall::EPOCH,
                goal: None,
                chat: None,
                milestone: None,
            }),
        }]),
        attending: Box::new([]),
        attending_more: 0,
    }
}

fn fill(root: &mut Domain, env: &Env<Limits>, view: &mut forge::ChangesView) {
    let mut decision = Decision::decide(&mut root.journal, &env.limits.journal);
    crate::changes_from::fill(root, env, &mut decision, 1, view);
    assert!(decision.write_free(), "provenance and signer names are memory-only");
    crate::tests::accept_test_decision(root, &env.limits.journal, decision, false);
}

fn facts(view: &forge::ChangesView) -> [&forge::ChangesLanded; 2] {
    [&view.landed[0], &view.landed_default[0]]
}

fn named(view: &forge::ChangesView) {
    let queued = &view.queues[0].changes[0];
    let flight = view.queues[0].in_flight.as_ref().unwrap();
    for (goal, chat, milestone) in [
        (&queued.goal, &queued.chat, &queued.milestone),
        (&flight.goal, &flight.chat, &flight.milestone),
        (&view.landed[0].goal, &view.landed[0].chat, &view.landed[0].milestone),
        (&view.landed_default[0].goal, &view.landed_default[0].chat, &view.landed_default[0].milestone),
    ] {
        assert_eq!(goal, &Some(forge::ChangeFrom { task: 2, title: b"Ship the store".as_slice().into() }));
        assert_eq!(chat, &None);
        assert_eq!(milestone, &Some(forge::ChangeFrom { task: 1, title: b"Store shape".as_slice().into() }));
    }
}

#[test]
fn every_change_row_names_its_live_goal_and_milestone_by_chip_title() {
    let (mut root, env) = root(&lineage());
    let mut view = document(3);
    fill(&mut root, &env, &mut view);
    named(&view);
    assert!(root.archive_reads.is_empty());
}

fn waiter(root: &mut Domain, env: &Env<Limits>) -> (Token, u64) {
    use core::engine::store::{Out, Range};
    let mut found = None;
    let outputs = super::documents::settle_documents(root, env);
    for request in &outputs {
        if let Request::Store(StoreRequest::Engine(Out::Load { load, range: Range::Read(range) })) = request
            && let core::reads::Scope::Task { task } = range.scope
        {
            assert_eq!(range.party, REQUESTER, "the read uses the watcher's visibility");
            assert!(found.replace((*load, task)).is_none(), "all copies of a change share its read");
        }
    }
    let Some(found) = found else { panic!("one task read: {outputs:?}; {:?}", root.page_tasks) };
    found
}

fn answer(root: &mut Domain, env: &Env<Limits>, load: Token, row: Option<tasks::TaskRecord>, failed: bool) {
    use core::engine::store;
    let mut rows = List::uncapped();
    if let Some(mut row) = row {
        row.phase = tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: Box::new([]),
        }));
        row.ended_at = Some(Wall::EPOCH);
        row.delegates = Box::new([]);
        rows.push(core::reads::Row {
            value: core::Record::Tasks(tasks::Stored::Ended(Box::new(row))),
            owner: None,
            summary: None,
            ancestors: Box::new([]),
            related: None,
            unjoined: None,
            ended_read: None,
            linked: Box::new([]),
            inbox: None,
        })
        .unwrap();
    }
    let result = if failed {
        store::Answer::Failed(store::Failure::Busy)
    } else {
        store::Answer::Rows(store::Rows::Read { rows: rows.into_boxed(), next: None })
    };
    crate::try_step(root, env, Event::Store(StoreInput::Engine(store::In::Loaded { load, result }))).unwrap();
    super::documents::settle_documents(root, env);
    root.reclaim();
}

#[test]
fn cold_landed_rows_load_each_ended_ancestor_once_then_mark_the_project() {
    let (mut root, env) = root(&[]);
    let mut view = document(3);
    fill(&mut root, &env, &mut view);

    for row in facts(&view) {
        assert_eq!((&row.goal, &row.chat, &row.milestone, &row.work), (&None, &None, &None, &None));
    }
    fill(&mut root, &env, &mut view);
    let [mut milestone, mut piece, mut change] = lineage();
    for row in [&mut milestone, &mut piece] {
        row.work = row.number;
        row.kept_recipes = Some(Box::new(tasks::WorkRecipes {
            name: b"A retained way".as_slice().into(),
            shown: Box::new([]),
            source: Box::new([]),
            revision: 1,
        }));
    }
    change.work = piece.number;
    for row in [change, piece, milestone] {
        let (load, task) = waiter(&mut root, &env);
        assert_eq!(task, row.number);
        answer(&mut root, &env, load, Some(row), false);
        view = document(3);
        fill(&mut root, &env, &mut view);
    }
    fill(&mut root, &env, &mut view);
    named(&view);
    let work = Some(forge::WorkLanding {
        piece: forge::ChangeFrom { task: 2, title: b"Ship the store".as_slice().into() },
        inside: Some(forge::ChangeFrom { task: 1, title: b"Store shape".as_slice().into() }),
    });
    for row in facts(&view) {
        assert_eq!(row.work, work);
    }
    assert!(root.archive_reads.is_empty());
}

#[test]
fn missing_or_failed_ended_ancestors_leave_no_partial_names() {
    for failed in [false, true] {
        let (mut root, env) = root(&[]);
        let mut view = document(3);
        fill(&mut root, &env, &mut view);
        for row in [Some(lineage()[2].clone()), Some(lineage()[1].clone()), None] {
            let (load, _) = waiter(&mut root, &env);
            let failure = failed && row.is_none();
            answer(&mut root, &env, load, row, failure);
            fill(&mut root, &env, &mut view);
        }
        fill(&mut root, &env, &mut view);
        for row in facts(&view) {
            assert_eq!((&row.goal, &row.chat, &row.milestone), (&None, &None, &None));
        }
        assert!(root.archive_reads.is_empty(), "failed provenance is not retried on every document");
    }
}

fn with_chat_template(executor: people::TemplateExecutor) -> crate::Config {
    let mut config = fixture::config(7);
    config.core.defaults.templates = Box::new([core::Template {
        cadence: None,
        name: None,
        number: 1,
        shown: b"Chat".as_slice().into(),
        executor,
        contract: tasks::Contract::Report { words: 32 },
        shallower: 1,
        budget: people::TemplateBudget::Given,
        deadline: people::TemplateDeadline::Given,
        tracked: None,
        flags: tasks::Flags::PLAIN,
        label: 1,
        grace: None,
        llm: None,
        resources: Box::new([]),
    }]);
    config
}

fn own_task(task: u64, tracked: Option<u32>, executor: tasks::Executor) -> tasks::TaskRecord {
    let mut row = lineage()[2].clone();
    row.number = task;
    row.root = task;
    row.depth = 0;
    row.requester = tasks::Party::Person(REQUESTER);
    row.tracked = tracked;
    row.part = tasks::ExecutorPart::new(executor);
    row
}

fn held_row(task: u64) -> forge::ChangesAttending {
    forge::ChangesAttending {
        task,
        title: b"Change".as_slice().into(),
        since: HELD_SINCE,
        attention: w::Attention::ForgeHeld(w::AttentionForgeHeld {
            since: HELD_SINCE.as_nanos(),
            hold: w::Hold::Repairs,
        }),
    }
}

#[test]
fn attending_keeps_only_changes_without_goal_or_chat() {
    let config = with_chat_template(people::TemplateExecutor::Charter(1));
    let executor = tasks::Executor::Procedure { connector: 0, code: 1 };
    let rows = [
        own_task(GOAL, Some(1), executor),
        own_task(CHAT, None, tasks::Executor::Agent { charter: 1 }),
        own_task(LONE, None, executor),
    ];
    let [goal, chat, lone] = rows.map(|row| Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row)))));
    let (mut root, env) = fixture::root_with_records(
        config,
        &provenance_limits(),
        &[ledger(), reader_records()[0].clone(), reader_records()[1].clone(), goal, chat, lone],
    );
    let mut view = document(LONE);
    view.attending = Box::new([held_row(GOAL), held_row(CHAT), held_row(LONE)]);
    fill(&mut root, &env, &mut view);
    assert_eq!(view.attending.as_ref(), &[held_row(LONE)]);
    assert_eq!(view.attending_more, 0);
}

fn held_change_root(requester: tasks::Party) -> (Domain, Env<Limits>) {
    let repository = super::resume::repository();
    let mut change = super::change_row::change_row(None);
    change.repository = repository.provider;
    change.task = LONE;
    change.change.task = LONE;
    change.change.state = change::State::Held {
        was: Box::new(change.change.state),
        hold: change::Hold::new(change::Cause::Repairs, HELD_SINCE),
    };
    let task = tasks::TaskRecord {
        requester,
        ..own_task(
            LONE,
            None,
            tasks::Executor::Procedure { connector: 0, code: crate::route::forge_route::CHANGE_CODE },
        )
    };
    root_with(
        &[task],
        &[
            person_record(REQUESTER, b"drafter", b"Drafter"),
            person_record(OTHER_READER, b"reader", b"Reader"),
            sign_in(REQUESTER),
            sign_in(OTHER_READER),
            Record::Core(core::Record::People(people::Stored::Roles {
                project: PROJECT,
                holdings: Box::new([
                    people::Holding { person: REQUESTER, role: people::Role::Owner },
                    people::Holding { person: OTHER_READER, role: people::Role::Owner },
                ]),
            })),
            Record::Forge { row: Box::new(forge::Stored::Repository(repository)) },
            Record::Forge { row: Box::new(forge::Stored::Change(Box::new(change))) },
        ],
    )
}

fn sign_in(person: u64) -> Record {
    Record::Core(core::Record::People(people::Stored::SignIn {
        number: person,
        person,
        expires: Wall::from_nanos(100),
    }))
}

fn watch_changes(root: &mut Domain, env: &Env<Limits>, reader: u64) -> forge::ChangesView {
    let watcher = Token::new(reader);
    crate::try_step(
        root,
        env,
        Event::Party(PartyInput::Watch {
            watcher,
            sign_in: reader,
            subject: core::documents::Watched::Application {
                scope: people::ApplicationScope::Project(PROJECT),
                connector: root.config.forge_connector,
                subject: Token::new(forge::changes_subject(PROJECT)),
            },
            window: core::documents::Window { rows: 1, after: None },
        }),
    )
    .unwrap();
    for request in super::documents::settle_documents(root, env) {
        if let Request::Party(PartyRequest::Deliver(Delivery::ForgeDocument { watcher: due, document })) = request
            && due == watcher
            && let forge::Document::Changes(view) = *document
        {
            crate::try_step(root, env, Event::Party(PartyInput::Delivered { watcher })).unwrap();
            return view;
        }
    }
    panic!("project member receives the changes document");
}

#[test]
fn held_attending_is_the_same_for_every_reader() {
    let (mut root, env) = held_change_root(tasks::Party::Person(REQUESTER));
    let requester = watch_changes(&mut root, &env, REQUESTER);
    let other = watch_changes(&mut root, &env, OTHER_READER);
    assert_eq!(requester.attending.as_ref(), &[held_row(LONE)]);
    assert_eq!(other.attending, requester.attending);
    assert_eq!((requester.attending_more, other.attending_more), (0, 0));
}

#[test]
fn held_attending_includes_a_deployment_requested_change() {
    let (mut root, env) = held_change_root(tasks::Party::Deployment { project: PROJECT });
    let view = watch_changes(&mut root, &env, OTHER_READER);
    assert_eq!(view.attending.as_ref(), &[held_row(LONE)]);
    assert_eq!(view.attending_more, 0);
}

#[test]
fn attending_keeps_the_first_32_and_counts_the_rest() {
    const SHOWN: u64 = 32; // The ChangesPanel list bound.
    const EXTRA: u64 = 3;
    const LAST: u64 = LONE + SHOWN + EXTRA - 1;
    let (mut root, env) = root(&[]);
    let mut view = document(LONE);
    let mut rows = List::uncapped();
    for task in (LONE..=LAST).rev() {
        rows.push(forge::ChangesAttending {
            attention: w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci }),
            ..held_row(task)
        })
        .unwrap();
    }
    view.attending = rows.into_boxed();
    fill(&mut root, &env, &mut view);
    assert_eq!(view.attending.len(), usize::try_from(SHOWN).unwrap());
    for (row, expected) in view.attending.iter().zip((LAST - SHOWN + 1..=LAST).rev()) {
        assert_eq!(row.task, expected);
    }
    assert_eq!(u64::from(view.attending_more), EXTRA);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the test constructs a title cut inside a UTF-8 character")]
fn only_a_lineage_root_on_the_projects_chat_charter_names_a_chat() {
    for executor in [people::TemplateExecutor::Charter(1), people::TemplateExecutor::Chosen] {
        let config = with_chat_template(executor);
        let mut row = lineage()[2].clone();
        row.number = 2;
        row.root = 2;
        row.depth = 0;
        row.requester = tasks::Party::Deployment { project: 1 };
        row.part = tasks::ExecutorPart::new(tasks::Executor::Agent { charter: 1 });
        row.spec.words = format!("{}€\nChat words", "é".repeat(127)).into_bytes().into();
        row.delegates = Box::new([3]);
        let mut child = lineage()[2].clone();
        child.root = 2;
        child.requester = tasks::Party::Task(2);
        child.depth = 1;
        let mut limits = fixture::limits();
        limits.tasks.spec_bytes = 1024;
        limits.tasks.inbox_bytes = 256;
        let (mut root, env) = fixture::root_with_records(
            config,
            &limits,
            &[
                ledger(),
                reader_records()[0].clone(),
                reader_records()[1].clone(),
                Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row)))),
                Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(child)))),
            ],
        );
        let mut view = document(3);
        fill(&mut root, &env, &mut view);
        let row = &view.landed[0];
        assert_eq!((&row.goal, &row.milestone), (&None, &None));
        match executor {
            people::TemplateExecutor::Charter(_) => {
                assert_eq!(row.chat, Some(forge::ChangeFrom { task: 2, title: "é".repeat(127).into_bytes().into() }));
            }
            people::TemplateExecutor::Chosen => assert_eq!(row.chat, None),
        }
    }
}

fn person_record(person: u64, login: &[u8], name: &[u8]) -> Record {
    Record::Core(core::Record::People(people::Stored::Person {
        number: person,
        identity: people::Identity {
            key: people::IdentityKey { provider: 0, subject: person.to_be_bytes().into() },
            login: login.into(),
            name: name.into(),
        },
    }))
}

#[test]
fn signers_use_the_project_members_name_then_login_and_no_name_for_an_outsider() {
    let mut limits = fixture::limits();
    limits.people.people = 3;
    limits.people.holdings = 3;
    let mut rows = List::with_capacity(4);
    for (person, login, name) in
        [(1u64, b"one".as_slice(), b"First".as_slice()), (2, b"two", b""), (3, b"outside", b"Outside")]
    {
        rows.push(person_record(person, login, name)).unwrap();
    }
    rows.push(Record::Core(core::Record::People(people::Stored::Roles {
        project: 1,
        holdings: Box::new([
            people::Holding { person: 1, role: people::Role::Owner },
            people::Holding { person: 2, role: people::Role::Member },
        ]),
    })))
    .unwrap();
    let (mut root, env) = fixture::root_with_records(fixture::config(7), &limits, rows.as_slice());
    let mut view = document(999);
    let mut signed = List::with_capacity(3);
    for person in 1..=3 {
        signed.push(forge::ChangesSigned { person, head: [7; 32], at: Wall::EPOCH, name: None }).unwrap();
    }
    view.landed[0].signed = signed.into_boxed();
    fill(&mut root, &env, &mut view);
    for (sign, expected) in view.landed[0].signed.iter().zip([Some(b"First".as_slice()), Some(b"two".as_slice()), None])
    {
        assert_eq!(sign.name.as_deref(), expected);
    }
}
