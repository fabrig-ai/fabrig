//! Charter documents bind before gathering and retain their titles through completion.

use super::resume_fixture;
use crate::boundary::Work;
use crate::{BriefBody, BriefKind, Decision, Domain, ForgeBriefKind, Limits};
use alloc::boxed::Box;
use jig_domain_brief as brief;
use jig_domain_contract::{Ask, Connector, Up, parts, procedures};
use jig_domain_core as core;
use jig_domain_core::engine::host::Assemble;
use jig_domain_core::engine::{Peer, store};
use jig_domain_core::test_access;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_reporting::briefs::DOCUMENT_KINDS;

mod exits;

fn document(heading: Option<&[u8]>) -> parts::Document {
    parts::Document {
        connector: 0,
        name: jig_domain_authority::Name {
            segments: Box::new([
                Box::from(b"forge".as_slice()),
                Box::from(b"forge.example".as_slice()),
                Box::from(b"org".as_slice()),
                Box::from(b"rules".as_slice()),
                Box::from(b"branch".as_slice()),
                Box::from(b"guides".as_slice()),
                Box::from(b"main".as_slice()),
            ]),
        },
        path: b"docs/rules.md".as_slice().into(),
        heading: match heading {
            Some(heading) => Some(Box::from(heading)),
            None => None,
        },
    }
}

const BUILD: &str = "1a2b3c4d5e6f";

fn root(sections: u32, documents: Box<[parts::Document]>) -> (Domain, Env<Limits>) {
    root_with_spec_room(sections, documents, 0)
}

fn root_with_spec_room(sections: u32, documents: Box<[parts::Document]>, spec_bytes: u32) -> (Domain, Env<Limits>) {
    use jig_domain_accounts as accounts;
    use jig_domain_people as people;

    let mut limits = resume_fixture::limits();
    limits.tasks.spec_bytes = limits.tasks.spec_bytes.max(spec_bytes);
    limits.brief.sections = sections;
    limits.forge.brief_sections =
        limits.brief.briefs.checked_mul(limits.brief.sections).unwrap().checked_mul(2).unwrap();
    let mut config = resume_fixture::config(7);
    config.core.build = BUILD.into();
    config.core.defaults.charters[0].documents = documents;
    resume_fixture::root_with_records(
        config,
        &limits,
        &[
            crate::Record::Core(core::Record::People(people::Stored::Person {
                number: 1,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 0, subject: 7_u64.to_be_bytes().into() },
                    login: Box::new([]),
                    name: Box::new([]),
                },
            })),
            crate::Record::Core(core::Record::People(people::Stored::Roles {
                project: 1,
                holdings: Box::new([people::Holding { person: 1, role: people::Role::Maintainer }]),
            })),
            crate::Record::Core(core::Record::Accounts(accounts::Stored::Account {
                number: 1,
                provider: 1,
                holder: accounts::Holder::Deployment,
                place: 0,
                uses: None,
                subject: Box::new([]),
                display: Box::new([]),
                list: None,
            })),
            crate::Record::Core(core::Record::Accounts(accounts::Stored::Source {
                account: 1,
                number: 1,
                place: 0,
                kind: accounts::Kind::None,
                name: Box::new([]),
                held: None,
            })),
            crate::Record::Core(core::Record::Accounts(accounts::Stored::Next { number: 2 })),
        ],
    )
}

fn route(domain: &mut Domain, env: &Env<Limits>, out: Queue<core::Request>) {
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::route_engine_requests(domain, env, &mut decision, out);
    super::accept_step(domain, env, decision);
}

fn ask(domain: &mut Domain, env: &Env<Limits>, ask: parts::Ask) {
    let mut out = Queue::with_capacity(1);
    out.push(core::Request::Ask(Connector(domain.config.forge_connector), Ask::Parts(ask)));
    route(domain, env, out);
}

fn ask_plan(domain: &mut Domain, env: &Env<Limits>, requester: tasks::Party, documents: Box<[parts::Document]>) {
    let mut plan = super::brief_plan(env, 8, requester, 7, Box::new([]));
    plan.documents = documents;
    ask(domain, env, parts::Ask::Plan(Box::new(plan)));
}

fn take_plan(domain: &mut Domain, task: u64) -> Box<[parts::Section]> {
    while let Some(work) = domain.work.pop() {
        if let Work::Connector(_, Up::Parts(parts::Up::Planned { task: owner, sections, .. })) = work {
            assert_eq!(owner, task);
            return sections;
        }
    }
    panic!("forge brief plan")
}

fn plan_document_run(sections: u32, documents: Box<[parts::Document]>) -> (Domain, Env<Limits>, parts::Preparation) {
    let (mut domain, env) = root(sections, documents);
    let task = make_agent(&mut domain, &env, tasks::Party::Deployment { project: 1 });
    let plan = plan_from_engine(&mut domain, &env, task);
    (domain, env, plan)
}

#[test]
fn two_documents_are_planned_on_the_forge_with_their_own_limits() {
    let (mut domain, env, plan) = plan_document_run(8, Box::new([document(None), document(Some(b"Safety"))]));
    let task = plan.task;
    ask(&mut domain, &env, parts::Ask::Plan(Box::new(plan)));
    let mut tokens = List::with_capacity(2);
    for heading in [None, Some(Box::from(b"Safety".as_slice()))] {
        let Some(Work::Forge(forge::Event::PlanDocument { section, document })) = domain.work.pop() else {
            panic!("documents registered before the plan")
        };
        assert_eq!(
            document.as_ref(),
            &forge::BriefDocument {
                host: b"forge.example".as_slice().into(),
                owner: b"org".as_slice().into(),
                name: b"rules".as_slice().into(),
                branch: b"guides/main".as_slice().into(),
                path: b"docs/rules.md".as_slice().into(),
                heading,
            }
        );
        tokens.push(section).unwrap();
    }
    let sections = take_plan(&mut domain, task);
    assert!(domain.work.is_empty());
    assert_eq!(sections.len(), 2);
    let titles = domain.brief_document_titles.get(&task).unwrap();
    assert_eq!(titles.len(), 2);
    for (index, section) in sections.iter().enumerate() {
        let index = u16::try_from(index).unwrap();
        assert_eq!(section.kind, DOCUMENT_KINDS + index);
        assert_eq!(section.document, Some(index));
        assert_eq!(section.token, *tokens.get(u32::from(index)).unwrap());
        assert_eq!(section.limit, 4096);
        assert_eq!(section.priority, parts::DOCUMENT_PRIORITY);
        assert!(!section.required);
    }
    assert_eq!(titles[0].as_ref(), b"org/rules docs/rules.md");
    assert_eq!(titles[1].as_ref(), b"org/rules docs/rules.md, \"Safety\"");
}

#[test]
fn a_missing_document_section_is_titled_with_its_document() {
    let (mut domain, env, plan) = plan_document_run(8, Box::new([document(None), document(Some(b"Safety"))]));
    // Titles still belong to this preparation after the connector is told to drop its sections.
    let task = plan.task;
    ask(&mut domain, &env, parts::Ask::Plan(Box::new(plan)));
    let Some(Work::Forge(forge::Event::PlanDocument { section: first, .. })) = domain.work.pop() else {
        panic!("first document planned")
    };
    let Some(Work::Forge(forge::Event::PlanDocument { section: second, .. })) = domain.work.pop() else {
        panic!("second document planned")
    };
    let Some(Work::Connector(..)) = domain.work.pop() else { panic!("documents offered to the engine") };
    for section in [first, second] {
        ask(&mut domain, &env, parts::Ask::Drop { task, part: section });
    }
    let completed = crate::assemble::take_sections(
        &mut domain,
        task,
        Box::new([
            brief::GatherPlaced::Missing { connector: 0, kind: DOCUMENT_KINDS, why: brief::GatherMissing::Failed },
            brief::GatherPlaced::Missing { connector: 0, kind: DOCUMENT_KINDS + 1, why: brief::GatherMissing::Late },
        ]),
        false,
    );
    for (section, (title, why)) in completed.iter().zip([
        (b"org/rules docs/rules.md".as_slice(), brief::GatherMissing::Failed),
        (b"org/rules docs/rules.md, \"Safety\"".as_slice(), brief::GatherMissing::Late),
    ]) {
        assert_eq!(section.kind, BriefKind::Forge(ForgeBriefKind::Document(title.into())));
        assert_eq!(section.body, BriefBody::Missing(why));
    }
    assert_eq!(crate::budget::gathered_text_bytes(&completed), 0);
    assert!(domain.brief_document_titles.is_empty());
    domain.reclaim();
    assert!(domain.brief_connectors.is_empty());
}

#[test]
fn a_name_that_is_no_forge_branch_is_missing_without_asking_the_forge() {
    let (mut domain, env) = root(8, Box::new([]));
    let mut document = document(Some(b"unused heading"));
    document.name.segments = Box::new([Box::from(b"other".as_slice())]);
    ask_plan(&mut domain, &env, tasks::Party::Person(1), Box::new([document]));
    let Some(Work::Connector(_, Up::Parts(parts::Up::Planned { task: 8, sections, .. }))) = domain.work.pop() else {
        panic!("no forge request for an invalid document")
    };
    assert!(domain.work.is_empty());
    let [parts::Section { token, .. }] = sections.as_ref() else { panic!("planned document") };
    ask(
        &mut domain,
        &env,
        parts::Ask::Gather {
            task: 8,
            section: *token,
            budget: 4096,
            deadline: env.now.saturating_add(env.limits.brief.gather),
        },
    );
    let Some(Work::Connector(_, Up::Parts(parts::Up::Failed { task: 8, section, failure }))) = domain.work.pop() else {
        panic!("missing document")
    };
    assert_eq!(section, *token);
    assert_eq!(failure.fate, parts::Fate::Permanent);
    assert_eq!(failure.words.as_ref(), b"the connector cannot hold this section");
    assert!(domain.work.is_empty());
}

#[test]
fn abandonment_drops_every_document_row_and_its_titles() {
    let (mut domain, env, plan) = plan_document_run(8, Box::new([document(None), document(None)]));
    let task = plan.task;
    let (section_plans, answer) = forge_plan(&mut domain, &env, plan);
    let gathered = step(&mut domain, &env, answer);
    assert_eq!(gathered.len(), 2);
    let connector = Connector(domain.config.forge_connector);
    let abandoned = step(
        &mut domain,
        &env,
        core::Event::Connector(
            connector,
            Up::Resources(jig_domain_contract::resources::Up::Hold {
                fence: None,
                task,
                why: tasks::Hold::Effects,
                source: None,
            }),
        ),
    );
    route(&mut domain, &env, abandoned);
    assert_drops(&mut domain, &env, &section_plans);
}

#[test]
fn releasing_a_restored_close_change_cancels_its_held_job() {
    use jig_domain_tasks as tasks;
    const FAILURE: &[u8] = b"could not prepare the close job";
    let (source, _, change_task) = super::live_task(None, tasks::Executor::Procedure { connector: 0, code: 2 });
    let mut parent = test_access::core(&source.engine).tasks.task(change_task).unwrap().clone();
    let child_number = change_task + 1;
    parent.delegates = Box::new([child_number]);
    parent.phase = tasks::Phase::Active(tasks::Active::Due);
    parent.due_reason = tasks::Why::Released;
    parent.revisions.hold = 1;
    let mut child = parent.clone();
    child.number = child_number;
    child.requester = tasks::Party::Task(change_task);
    child.depth = 1;
    child.delegates = Box::new([]);
    child.part = tasks::ExecutorPart::new(tasks::Executor::Job { kind: forge::CLOSE_KIND });
    child.contract = tasks::Contract::Job { bytes: 1 };
    child.spec.words = Box::new([]);
    child.spec.job = Some(Box::new(tasks::JobSpec {
        bytes: b"close".as_slice().into(),
        deadline: skein_lib::Duration::from_secs(600),
        worker: None,
    }));
    child.phase = tasks::Phase::Held {
        was: tasks::Was::Active(tasks::Active::Preparing),
        why: tasks::Hold::Failures(tasks::Class::Permanent),
        source: Some(Box::new(tasks::HoldSource::Preparation { words: FAILURE.into() })),
    };
    let (mut domain, env) = root(8, Box::new([]));
    test_access::core_mut(&mut domain.engine).tasks = tasks::Domain::new(
        &env.limits.tasks,
        tasks::Kept { revisions: env.limits.settings.revisions, versions: env.limits.settings.versions },
        7,
        test_access::core(&source.engine).tasks.newest(),
        test_access::core(&source.engine).tasks.charters().into(),
        Box::new([tasks::CatalogueModel { name: b"model-0".as_slice().into(), efforts: tasks::EffortLevels::empty() }]),
    );
    let mut restored = Queue::uncapped();
    for row in [parent, child] {
        tasks::step(
            &mut test_access::core_mut(&mut domain.engine).tasks,
            &env.with(env.limits.tasks),
            tasks::Event::Restore { record: tasks::Stored::Live(Box::new(row)) },
            &mut restored,
        );
    }
    for request in &restored {
        if let tasks::Request::RestoreRefused { .. } = request {
            panic!("fixture restored: {request:?}; {:?}", test_access::core(&domain.engine).tasks.restore_failure());
        }
    }
    let mut row = super::change_row::change_row(Some(7));
    row.repository.forge = 1;
    row.change.last_head = Some([1; 32]);
    row.task = change_task;
    row.change.task = change_task;
    row.change.state = change::State::Held {
        was: Box::new(change::State::Producing { requested: true }),
        hold: change::Hold::new(change::Cause::Failed, skein_lib::Wall::EPOCH),
    };
    row.close = Some(b"close request".as_slice().into());
    row.delegate = Some((child_number, change::Delegate::Close));
    row.delegate_status = change::Status::Failed;
    row.producer_failure = Some(FAILURE.into());
    restore_forge_change(&mut domain, &env, row);
    let context = test_access::core(&domain.engine).tasks.run_context(change_task).expect("released procedure");
    test_access::core_mut(&mut domain.engine).tasks.offer_procedure(&context);
    super::fixture_procedure(&mut domain, change_task);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert!(!crate::route::forge_route::delegate_record::start(&mut domain, &env, &mut decision, &context));
    let row = domain.forge.change(change_task).unwrap();
    assert_eq!(row.change.released, None);
    assert_eq!(row.change.state, change::State::Producing { requested: false });
    assert_eq!(row.delegate, None);
    assert_eq!(row.delegate_status, change::Status::Failed);
    assert_eq!(row.producer_failure.as_deref(), Some(FAILURE));
    let Some(Work::Connector(
        connector,
        Up::Procedures(procedures::Up::Control { by, control: procedures::Control::Cancel(operation), .. }),
    )) = domain.work.pop()
    else {
        panic!("release must cancel the restored job before the change steps")
    };
    assert_eq!(connector.0, domain.config.forge_connector);
    assert_eq!(by, tasks::Party::Task(change_task));
    assert_eq!(operation.task, child_number);
    assert_eq!(operation.reason.as_ref(), b"its change was released");
}

fn restore_change(domain: &mut Domain, env: &Env<Limits>, mut row: forge::ChangeRow, parent: u64, task: u64) {
    row.task = parent;
    row.change.task = parent;
    row.repository.forge = 1;
    row.change.last_head = Some([1; 32]);
    row.delegate = Some((task, change::Delegate::Repair(change::Repair::Ci)));
    restore_forge_change(domain, env, row);
}

fn restore_forge_change(domain: &mut Domain, env: &Env<Limits>, row: forge::ChangeRow) {
    domain.forge.restore_begin(env.wall);
    forge::step(
        &mut domain.forge,
        &crate::translate::environment_forge(env),
        forge::Event::Restore { record: forge::Stored::Change(Box::new(row)) },
        &mut Queue::uncapped(),
    );
}

#[test]
fn a_completed_changes_delegate_plans_no_forge_sections() {
    for state in [change::State::Landed { since: skein_lib::Wall::EPOCH, merge: [2; 32] }, change::State::Ended] {
        let (mut domain, env) = root(8, Box::new([]));
        let mut row = super::change_row::change_row(Some(7));
        row.change.state = state;
        restore_change(&mut domain, &env, row, 7, 8);
        ask_plan(&mut domain, &env, tasks::Party::Task(7), Box::new([]));
        assert!(take_plan(&mut domain, 8).is_empty(), "no pull or reason for completed work");
        assert!(domain.work.is_empty(), "no forge section registration");
    }
}

#[test]
fn a_direct_delegates_plan_uses_a_change_section_even_for_a_persons_gate() {
    const PARENT: u64 = 7;
    const TASK: u64 = 8;
    const HEAD: [u8; 32] = [1; 32];
    const BASE: [u8; 32] = [2; 32];
    const GATE: u64 = 9;
    let gate = change::Delegate::Gate { number: GATE, head: HEAD };
    for (delegate, executor, base, reason) in [
        (gate.clone(), tasks::Executor::Agent { charter: 1 }, Some(forge::BriefCommit(BASE)), None),
        (gate, tasks::Executor::Person(tasks::PersonAddress::Role(1)), Some(forge::BriefCommit(BASE)), None),
        (
            change::Delegate::Repair(change::Repair::Gate(GATE)),
            tasks::Executor::Agent { charter: 1 },
            None,
            Some(forge::BriefSource::ChangeReviews { task: PARENT, head: forge::BriefCommit(HEAD) }),
        ),
        (change::Delegate::Resolve { base: BASE }, tasks::Executor::Agent { charter: 1 }, None, None),
    ] {
        let (mut domain, env) = root(8, Box::new([]));
        let mut row = super::change_row::change_row(None);
        row.direct = true;
        row.task = PARENT;
        row.change.task = PARENT;
        row.change.last_head = Some(HEAD);
        row.delegate = Some((TASK, delegate));
        restore_forge_change(&mut domain, &env, row);
        let mut plan = super::brief_plan(&env, TASK, tasks::Party::Task(PARENT), PARENT, Box::new([]));
        plan.executor = executor;
        if let Some(base) = base {
            plan.spec.parameters = Box::new([tasks::Parameter::Bytes {
                name: forge::change_words::REVIEW_BASE_PARAMETER,
                value: forge::commit_text(&base.0),
            }]);
        }
        ask(&mut domain, &env, parts::Ask::Plan(Box::new(plan)));
        let partner = if let Some(expected) = reason {
            let Some(Work::Forge(forge::Event::PlanBrief { section, source, partner: None })) = domain.work.pop()
            else {
                panic!("a gate repair's reason is planned first");
            };
            assert_eq!(source, expected);
            Some(section)
        } else {
            None
        };
        let (section, source, paired) = match domain.work.pop() {
            Some(Work::Forge(forge::Event::PlanBrief { section, source, partner })) => (section, source, partner),
            work => panic!("a change section is registered before the plan: {work:?}"),
        };
        assert_eq!(paired, partner);
        assert_eq!(source, forge::BriefSource::Change { task: PARENT, head: forge::BriefCommit(HEAD), base });
        let sections = take_plan(&mut domain, TASK);
        let mut change = None;
        for candidate in &sections {
            if candidate.token == section {
                change = Some(candidate);
                break;
            }
        }
        let change = change.unwrap();
        assert_eq!(change.name, b"change");
        assert!(change.required);
        assert_eq!(change.limit, env.limits.brief.budgets.pull);
    }
}

fn make_agent(domain: &mut Domain, env: &Env<Limits>, requester: tasks::Party) -> u64 {
    make_agent_with_words(domain, env, requester, b"live goal")
}

fn make_agent_with_words(domain: &mut Domain, env: &Env<Limits>, requester: tasks::Party, words: &[u8]) -> u64 {
    use jig_domain_link as link;
    use skein_lib::{Duration, ReplyTo};

    let mut authority = super::held_assignment().run.authority;
    authority.budget.spend = 99;
    authority.models = tasks::Models::All;
    let task = crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, crate::Family::Task).unwrap();
    let mut new = super::funded_task(task, 1, tasks::Executor::Agent { charter: 1 }, authority);
    new.numbers.budget = 99;
    new.spec.words = words.into();
    super::projection_settled::start_task(
        domain,
        env,
        requester,
        [ReplyTo::new(Token::new(2)), ReplyTo::new(Token::new(3))],
        true,
        new,
    );
    jig_domain_fleet::step(
        &mut test_access::core_mut(&mut domain.engine).fleet,
        &env.with(env.limits.fleet),
        jig_domain_fleet::Event::Hello {
            worker: 0,
            channel: Token::new(7),
            hello: link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
        &mut Queue::uncapped(),
    );
    jig_domain_fleet::step(
        &mut test_access::core_mut(&mut domain.engine).fleet,
        &env.with(env.limits.fleet),
        jig_domain_fleet::Event::Logins { channel: Token::new(7), logins: Box::new([]) },
        &mut Queue::uncapped(),
    );
    task
}

fn step(domain: &mut Domain, env: &Env<Limits>, input: core::Event) -> Queue<core::Request> {
    crate::engine::step(&mut domain.engine, env, input)
}

fn plan_from_engine(domain: &mut Domain, env: &Env<Limits>, task: u64) -> parts::Preparation {
    assert!(
        test_access::core(&domain.engine).run_choice(task).is_ok(),
        "fixture run choice: {:?}",
        test_access::core(&domain.engine).run_choice(task).err()
    );
    // The task fixture inserts directly in the child. Let its preparation
    // wait through the engine so the engine receives the activation request.
    tasks::step(
        &mut test_access::core_mut(&mut domain.engine).tasks,
        &env.with(env.limits.tasks),
        tasks::Event::Prepare { task, reply_to: skein_lib::ReplyTo::new(Token::new(task)) },
        &mut Queue::uncapped(),
    );
    drop(super::drive_task(domain, env, tasks::Event::PreparationWaiting { task }));
    let mut out = crate::engine::fire(&mut domain.engine, env, core::Timer::Activate);
    for _ in 0..=env.limits.notes.scopes {
        let mut next = None;
        while let Some(output) = out.pop() {
            if let core::Request::Ask(Connector(connector), Ask::Parts(parts::Ask::Plan(plan))) = output {
                assert_eq!(connector, domain.config.forge_connector);
                assert_eq!(plan.task, task);
                return *plan;
            } else if let core::Request::Held(Peer::Store(store::Out::Load { load, range: store::Range::Notes(_) })) =
                output
            {
                next = Some(load);
            } else if let core::Request::Write(_) = output {
            } else {
                panic!("expected a note load or plan, got {output:?}");
            }
        }
        let Some(load) = next else {
            panic!("no notes load or forge plan, task: {:?}", test_access::core(&domain.engine).tasks.task(task));
        };
        out = step(
            domain,
            env,
            core::Event::Store(store::In::Loaded {
                load,
                result: store::Answer::Rows(store::Rows::Records { records: Box::new([]), more: false }),
            }),
        );
    }
    panic!("engine asks the forge to plan after the notes index")
}

fn forge_plan(
    domain: &mut Domain,
    env: &Env<Limits>,
    plan: parts::Preparation,
) -> (Box<[parts::Section]>, core::Event) {
    ask(domain, env, parts::Ask::Plan(Box::new(plan)));
    while let Some(work) = domain.work.pop() {
        if let Work::Forge(event) = work {
            let mut out = Queue::uncapped();
            forge::step(&mut domain.forge, &crate::translate::environment_forge(env), event, &mut out);
            assert!(out.is_empty(), "registering sections emits nothing");
        } else if let Work::Connector(connector, Up::Parts(parts::Up::Planned { task, sections, workspace })) = work {
            let answer = core::Event::Connector(
                connector,
                Up::Parts(parts::Up::Planned { task, sections: sections.clone(), workspace }),
            );
            return (sections, answer);
        } else {
            panic!("unexpected forge plan work: {work:?}");
        }
    }
    panic!("forge answers the plan")
}

fn repair_fixture(sections: u32) -> (Domain, Env<Limits>, u64) {
    let (mut domain, env) = root(sections, Box::new([document(None), document(None)]));
    let parent = super::projection_settled::make_task(
        &mut domain,
        &env,
        None,
        tasks::Executor::Procedure { connector: 0, code: 2 },
        tasks::Party::Deployment { project: 1 },
    );
    let task = make_agent(&mut domain, &env, tasks::Party::Task(parent));
    restore_change(&mut domain, &env, super::change_row::change_row(Some(7)), parent, task);
    (domain, env, task)
}

#[test]
fn a_repair_replaces_optional_core_sections_and_keeps_both_documents() {
    let (mut domain, env, task) = repair_fixture(5);
    let plan = plan_from_engine(&mut domain, &env, task);
    assert_eq!((plan.core.len(), plan.slots), (2, 1));
    assert!(plan.core[0].required);
    assert!(!plan.core[1].required);
    let (sections, answer) = forge_plan(&mut domain, &env, plan);
    let out = step(&mut domain, &env, answer);
    let asks = out.into_boxed();
    assert_eq!(asks.len(), 4);
    let mut ready = Queue::uncapped();
    for (output, (section, kind)) in asks.iter().zip(sections.iter().zip([DOCUMENT_KINDS, DOCUMENT_KINDS + 1, 1, 3])) {
        let core::Request::Ask(
            Connector(connector),
            Ask::Parts(parts::Ask::Gather { task: owner, section: token, .. }),
        ) = output
        else {
            panic!("five slots fit the task, both documents and the required repair sections: {asks:?}");
        };
        assert_eq!((*owner, *token, section.kind), (task, section.token, kind));
        ready = step(
            &mut domain,
            &env,
            core::Event::Connector(
                Connector(*connector),
                Up::Parts(parts::Up::Sized { task, section: *token, size: 1 }),
            ),
        );
    }
    let Some(core::Request::Ask(connector, Ask::Parts(parts::Ask::Claim { request, part, .. }))) = ready.pop() else {
        panic!("the completed brief asks for the workspace judgement");
    };
    let mut ready = step(
        &mut domain,
        &env,
        core::Event::Connector(connector, Up::Parts(parts::Up::Claim { request, part, taken: true })),
    );
    while let Some(output) = ready.pop() {
        if let core::Request::Held(Peer::Hosting(Assemble::Claimed(claimed))) = output
            && let core::ClaimedRun::Agent { assignment, .. } = claimed.run
        {
            let [brief::GatherPlaced::Core { kind: brief::Core::Task, .. }, sections @ ..] = assignment.brief.as_ref()
            else {
                panic!("only optional core context is displaced")
            };
            assert_eq!(sections.len(), 4);
            for (placed, expected) in sections.iter().zip([DOCUMENT_KINDS, DOCUMENT_KINDS + 1, 1, 3]) {
                let brief::GatherPlaced::Connector { kind, .. } = placed else { panic!("kept forge section") };
                assert_eq!(*kind, expected);
            }
            return;
        }
    }
    panic!("run prepared with the placed brief");
}

#[test]
fn a_forge_name_refusal_pauses_the_preparation_without_claiming() {
    let (mut domain, mut env, plan) = plan_document_run(6, Box::new([]));
    let parts::Preparation { task, attempt, .. } = plan;
    let parts::PartRef { connector, part, size } = super::keep_run_workspace(
        &mut domain,
        task,
        Token::new(7),
        Box::new([forge::Name { forge: 1, repository: 1, what: forge::What::Repository }]),
    );
    let connector = Connector(connector);
    // The workspace was planned, but the forge cannot take another task's name.
    env.limits.forge.tasks = 0;
    let ask = step(
        &mut domain,
        &env,
        core::Event::Connector(
            connector,
            Up::Parts(parts::Up::Planned {
                task,
                sections: Box::new([]),
                workspace: parts::Workspace::Items(parts::Items {
                    optional: Box::new([]),
                    guide_limit: 0,
                    token: part,
                    size,
                    writes: Box::new([]),
                    holds: Box::new([]),
                    credentials: Box::new([]),
                }),
            }),
        ),
    );
    let mut request = None;
    for output in &ask {
        if let core::Request::Ask(
            source,
            Ask::Parts(parts::Ask::Claim { request: token, task: owner, attempt: named, part: item, .. }),
        ) = output
        {
            assert_eq!((*source, *owner, *named, *item), (connector, task, attempt, part));
            assert!(request.replace(*token).is_none());
        }
    }
    let request = request.expect("the forge is asked to judge the claim");
    route(&mut domain, &env, ask);
    let Some(Work::Connector(source, Up::Parts(parts::Up::Claim { request: echoed, part: token, taken }))) =
        domain.work.pop()
    else {
        panic!("forge answers its judgement")
    };
    assert_eq!((source, echoed, token), (connector, request, part));
    assert!(!taken);
    assert!(domain.work.is_empty(), "the refusal skips the ordinary hold route");
    let answer = step(
        &mut domain,
        &env,
        core::Event::Connector(source, Up::Parts(parts::Up::Claim { request: echoed, part: token, taken })),
    );
    route(&mut domain, &env, answer);
    let row = test_access::core(&domain.engine).tasks.task(task).unwrap();
    let tasks::Phase::Active(tasks::Active::BackingOff { .. }) = row.phase else { panic!("preparation paused") };
    let Some(tasks::RetryNotice::Refused { reason: Some(reason), .. }) =
        &row.run().expect("hosted fixture").retry_notice
    else {
        panic!("claim refused")
    };
    assert_eq!(reason.as_ref(), b"claim: refused");
    assert_eq!(row.attempt, 0);
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert!(domain.run_workspaces.is_empty());
    assert!(!domain.assignment_parts.contains_key(&task));
    assert!(test_access::core(&domain.engine).runs.proof(task).is_none());
}

#[test]
fn required_forge_context_without_optional_core_room_abandons_the_documents() {
    let (mut domain, env, task) = repair_fixture(4);
    let plan = plan_from_engine(&mut domain, &env, task);
    assert_eq!(plan.slots, 0);
    let (sections, answer) = forge_plan(&mut domain, &env, plan);
    let out = step(&mut domain, &env, answer);
    assert_eq!(sections.len(), 4);
    route(&mut domain, &env, out);
    let Some(crate::Fact::BriefFailed { task: failed, counts, reason }) = domain.pop_fact() else {
        panic!("required sections cannot displace documents or required core context")
    };
    assert_eq!(
        (failed, counts, reason.as_ref()),
        (task, "permanent", b"brief: no room for its required sections".as_slice())
    );
    assert_drops(&mut domain, &env, &sections);
}

fn finding_for(goal: u64) -> forge::Finding {
    forge::Finding {
        project: 1,
        number: 1,
        kind: forge::FindingKind::Qa,
        severity: forge::Severity::High,
        state: forge::FindingState::Routed,
        title: b"Broken test".as_slice().into(),
        body: Box::default(),
        filer: forge::Filer::Party(1),
        at: skein_lib::Wall::EPOCH,
        area: None,
        why: None,
        hander: None,
        goal: Some(goal),
        reason: None,
        signature: None,
        seen: None,
        blame: None,
        repair: None,
        cleared: None,
        escalation: None,
        holding: None,
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
    }
}

#[test]
fn a_goals_routed_finding_is_a_required_section_the_brief_cannot_drop() {
    // A one-section brief has room for no finding, and a refusal is for good; a second section makes room.
    for (sections, routed, failed) in [(1, false, false), (1, true, true), (2, true, false)] {
        let (mut domain, env, plan) = plan_document_run(sections, Box::new([]));
        let task = plan.task;
        if routed {
            domain.forge.restore_begin(env.wall);
            forge::step(
                &mut domain.forge,
                &crate::translate::environment_forge(&env),
                forge::Event::Restore { record: forge::Stored::Finding(finding_for(task)) },
                &mut Queue::uncapped(),
            );
        }
        let (planned, answer) = forge_plan(&mut domain, &env, plan);
        assert_eq!(planned.len(), usize::from(routed), "the finding is the only forge section");
        let out = step(&mut domain, &env, answer);
        route(&mut domain, &env, out);
        let fact = domain.pop_fact();
        if failed {
            let Some(crate::Fact::BriefFailed { task: refused, counts, reason }) = fact else {
                panic!("a finding with no room refuses the brief for good: {fact:?}")
            };
            assert_eq!(
                (refused, counts, reason.as_ref()),
                (task, "permanent", b"brief: no room for its required sections".as_slice())
            );
        } else {
            assert!(fact.is_none(), "{sections} sections, routed {routed}: {fact:?}");
        }
    }
}

fn assert_drops(domain: &mut Domain, env: &Env<Limits>, sections: &[parts::Section]) {
    let mut out = Queue::uncapped();
    for planned in sections {
        let Some(Work::Forge(forge::Event::DropBrief { section })) = domain.work.pop() else {
            panic!("every planned section is dropped")
        };
        assert_eq!(section, planned.token);
        forge::step(
            &mut domain.forge,
            &crate::translate::environment_forge(env),
            forge::Event::DropBrief { section },
            &mut out,
        );
    }
    assert!(out.is_empty());
    assert!(domain.forge.briefs_idle());
    assert!(domain.work.is_empty(), "only the planned sections are dropped");
    assert!(domain.brief_document_titles.is_empty());
    domain.reclaim();
    assert!(domain.brief_connectors.is_empty());
}

const CHARTER_TASK_WORDS: &[u8] = &[b'x'; 128];
const CLAIM_PASSES: u32 = 32;

struct CharterClaim {
    domain: Domain,
    env: Env<Limits>,
    task: u64,
    attempt: u64,
    requests: Queue<core::Request>,
}

fn charter_claim() -> CharterClaim {
    let (mut domain, env) = root_with_spec_room(1, Box::new([]), CHARTER_TASK_WORDS.len().try_into().unwrap());
    let task = make_agent_with_words(&mut domain, &env, tasks::Party::Deployment { project: 1 }, CHARTER_TASK_WORDS);
    let plan = plan_from_engine(&mut domain, &env, task);
    let attempt = plan.attempt;
    let (sections, planned) = forge_plan(&mut domain, &env, plan);
    assert!(sections.is_empty());
    let out = step(&mut domain, &env, planned);
    route(&mut domain, &env, out);
    let Some(Work::Connector(connector, claim @ Up::Parts(parts::Up::Claim { taken: true, .. }))) = domain.work.pop()
    else {
        panic!("the workspace was claimed");
    };
    let requests = step(&mut domain, &env, core::Event::Connector(connector, claim));
    CharterClaim { domain, env, task, attempt, requests }
}

struct CharterOutcome {
    worker: Box<[crate::WorkerRequest]>,
    terminal: Option<core::TerminalRecord>,
}

fn finish_charter_claim(claim: &mut CharterClaim, allowance: u64) -> CharterOutcome {
    use crate::{Event, Request, StoreInput, StoreRequest};

    let CharterClaim { domain, env, task, attempt, requests } = claim;
    env.limits.assignment.charter_bytes = allowance;
    domain.limits.assignment.charter_bytes = allowance;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::route_engine_requests(domain, env, &mut decision, ::core::mem::replace(requests, Queue::uncapped()));
    super::accept_test_decision(domain, &env.limits.journal, decision, true);

    let mut out = Queue::uncapped();
    let mut worker = List::uncapped();
    let mut terminal = None;
    let mut claim_committed = false;
    // Each iteration releases the door and then the journal at a fixed clock.
    for _ in 0..CLAIM_PASSES {
        crate::release(domain, env, &mut out);
        crate::release(domain, env, &mut out);
        while let Some(request) = out.pop() {
            if let Request::Store(StoreRequest::Commit { number, writes }) = request {
                for write in writes {
                    if !claim_committed
                        && let crate::Write::Save(crate::Record::Core(core::Record::Tasks(tasks::Stored::Attempt(row)))) =
                            &write
                        && (row.task, row.attempt) == (*task, *attempt)
                    {
                        crate::release(domain, env, &mut out);
                        assert!(out.is_empty(), "the claim cannot leave before its commit");
                        claim_committed = true;
                    }
                    if let crate::Write::Save(crate::Record::Core(core::Record::Core(core::CoreRecord::Terminal(
                        row,
                    )))) = write
                    {
                        assert!(claim_committed, "the failure follows the claim's commit");
                        assert!(terminal.replace(row).is_none(), "one terminal receipt");
                    }
                }
                crate::try_step(domain, env, Event::Store(StoreInput::Committed { number, fill: 0 })).unwrap();
            } else if let Request::ToChild(released) = request {
                crate::try_step(domain, env, Event::Released(released)).unwrap();
            } else if let Request::Worker(request) = request {
                worker.push(request).unwrap();
            } else {
                panic!("unexpected claim output: {request:?}");
            }
        }
        crate::try_step(domain, env, Event::Resume).unwrap();
    }
    assert!(claim_committed, "the attempt was durably claimed");
    assert!(!domain.journal.stopped());
    assert!(
        domain.assignment_parts.is_empty(),
        "assignment still held: {:?} {:?} {:?}",
        test_access::core(&domain.engine).fleet.attempt_views(),
        test_access::core(&domain.engine).runs.proof(*task),
        worker
    );
    assert!(domain.run_workspaces.is_empty());
    assert_eq!(domain.held_bytes(), 0, "no assignment bytes remain after the decision settles");
    CharterOutcome { worker: worker.into_boxed(), terminal }
}

fn delivered_charter(outcome: CharterOutcome, claim: &CharterClaim) -> Box<crate::FittedCharter> {
    assert_eq!(outcome.worker.len(), 1, "one worker assignment: {:?}", outcome.worker);
    let Some(crate::WorkerRequest::Deliver(crate::Delivery::Assigned { channel, assignment, fitted })) =
        outcome.worker.into_iter().next()
    else {
        panic!("expected a worker assignment");
    };
    assert_eq!((channel, assignment.task, assignment.attempt), (Token::new(7), claim.task, claim.attempt));
    assert!(outcome.terminal.is_none(), "assignment is not a terminal");
    fitted
}

fn charter_wire_bytes(charter: &smith_domain_run::Charter) -> u64 {
    use smith_protocol_translate::{Endpoint, Endpoints, encode_charter};

    let mut entries = List::with_capacity(1);
    entries.push(Endpoint { number: 1, dialect: 3, name: b"endpoint".as_slice().into() }).unwrap();
    let encoded = encode_charter(charter, &smith_charter::v5::CEILINGS, &Endpoints::new(entries)).unwrap();
    skein_lib::len_u64(encoded.len())
}

#[test]
fn a_claim_reaches_the_worker_with_its_brief_already_cut() {
    const CUT_BYTES: u64 = 24;
    // Give the same claim room for everything first, to price the uncut brief.
    let mut roomy = charter_claim();
    let roomy_result = finish_charter_claim(&mut roomy, u64::MAX);
    let mut whole = delivered_charter(roomy_result, &roomy);
    let allowance = whole.charter.owned_bytes().unwrap().max(charter_wire_bytes(&whole.charter)) - CUT_BYTES;

    let mut tight = charter_claim();
    let tight_result = finish_charter_claim(&mut tight, allowance);
    let mut fitted = delivered_charter(tight_result, &tight);
    let [section] = fitted.charter.brief.sections.as_ref() else {
        panic!("the fitted Task section: {:?}; whole: {:?}", fitted.charter.brief, whole.charter.brief);
    };
    assert_eq!(section.title.as_ref(), b"Task");
    assert!(section.text.starts_with(b"xxxx"));
    assert!(skein_lib::bytes::find(&section.text, b"[cut ").is_some());
    assert!(section.text.ends_with(b" bytes; whole: the task's activity]\n"));
    let [original] = whole.charter.brief.sections.as_ref() else { panic!("the whole Task section") };
    assert!(section.text.len() < original.text.len());
    assert_eq!(fitted.gathered_text_bytes, skein_lib::len_u64(original.text.len()));
    assert!(fitted.charter.owned_bytes().unwrap() <= allowance);
    assert!(charter_wire_bytes(&fitted.charter) <= allowance);
    assert_eq!(fitted.charter.llm.context_reference, None);
    assert_eq!(fitted.routes, whole.routes);
    fitted.charter.brief.sections = Box::new([]);
    whole.charter.brief.sections = Box::new([]);
    assert_eq!(fitted.charter, whole.charter, "fitting only changes the brief");
}

#[test]
fn a_claim_whose_fixed_charter_cannot_fit_is_settled_by_the_engine() {
    let mut roomy = charter_claim();
    let roomy_result = finish_charter_claim(&mut roomy, u64::MAX);
    let mut fitted = delivered_charter(roomy_result, &roomy);
    fitted.charter.brief.sections = Box::new([]);
    let fixed = fitted.charter.owned_bytes().unwrap();
    let bound = fixed - 1;
    let reason = skein_lib::bytes::concat(&[
        b"charter.fixed_owned: ",
        skein_lib::Decimal::of(fixed).as_bytes(),
        b" bytes, bound ",
        skein_lib::Decimal::of(bound).as_bytes(),
    ]);
    let mut refused = charter_claim();
    let spent = test_access::core(&refused.domain.engine).tasks.task(refused.task).unwrap().numbers.spent;
    let outcome = finish_charter_claim(&mut refused, bound);

    assert!(outcome.worker.is_empty(), "no worker participated: {:?}", outcome.worker);
    assert!(refused.domain.claimed_runs.is_empty());
    let core = test_access::core(&refused.domain.engine);
    assert!(core.fleet.attempt_views().is_empty());
    let receipt = outcome.terminal.expect("jig committed a terminal receipt");
    assert_eq!((receipt.task, receipt.attempt, receipt.cumulative), (refused.task, refused.attempt, 0));
    let why = reason.as_ref();
    let class = tasks::Class::Permanent;
    assert_eq!(receipt.end, tasks::End::FailedWithReason { class, reason: why.into() });
    let task = core.tasks.task(refused.task).expect("settled task");
    assert_eq!((task.last_answer(), task.numbers.spent), (Some(refused.attempt), spent));
    assert_eq!(
        task.retry_notice(),
        Some(&tasks::RetryNotice::Failed {
            class,
            count: 1,
            allowance: refused.env.limits.tasks.retries.permanent.retries,
            reason: Some(why.into()),
        })
    );
}

enum DocumentHandoff {
    Held,
    Lost,
    DifferentSize,
}

fn prepared_document(
    handoff: DocumentHandoff,
) -> (crate::Assignment, Box<crate::FittedCharter>, u32, Box<[tasks::AttemptRow]>) {
    let (mut domain, env, plan) = plan_document_run(8, Box::new([document(Some(b"Safety"))]));
    let task = plan.task;
    let (sections, answer) = forge_plan(&mut domain, &env, plan);
    let [section] = sections.as_ref() else { panic!("one document") };
    assert_eq!(section.kind, DOCUMENT_KINDS);
    let gathered = step(&mut domain, &env, answer);
    route(&mut domain, &env, gathered);
    let Some(Work::Forge(event @ forge::Event::GatherPlanned { section: token, .. })) = domain.work.pop() else {
        panic!("forge gather")
    };
    assert_eq!(token, section.token);
    let mut out = Queue::uncapped();
    forge::step(&mut domain.forge, &crate::translate::environment_forge(&env), event, &mut out);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::forge_route::outputs(&mut domain, &env, &mut decision, &mut out);
    super::accept_step(&mut domain, &env, decision);
    let Some(Work::Connector(connector, Up::Parts(parts::Up::Sized { task: owner, section, size }))) =
        domain.work.pop()
    else {
        panic!("forge sized the document")
    };
    assert_eq!((owner, section), (task, token));
    let reported = match handoff {
        DocumentHandoff::Held => size,
        DocumentHandoff::Lost => {
            assert!(domain.forge.take_brief(token).is_some());
            size
        }
        DocumentHandoff::DifferentSize => size.checked_add(1).unwrap(),
    };
    let completed = step(
        &mut domain,
        &env,
        core::Event::Connector(connector, Up::Parts(parts::Up::Sized { task, section, size: reported })),
    );
    assert!(domain.brief_document_titles.contains_key(&task));
    assert_eq!(domain.held_bytes(), 0, "gathered text is not yet charged to the assignment");
    route(&mut domain, &env, completed);
    let Some(Work::Connector(source, answer @ Up::Parts(parts::Up::Claim { taken: true, .. }))) = domain.work.pop()
    else {
        panic!("forge takes its workspace");
    };
    let claimed = step(&mut domain, &env, core::Event::Connector(source, answer));
    let mut writes = List::uncapped();
    let mut outputs = Queue::uncapped();
    let mut claimed = claimed;
    while let Some(output) = claimed.pop() {
        if let core::Request::Write(core::Write::Save(core::Record::Tasks(tasks::Stored::Attempt(row)))) = &output {
            writes.push(row.clone()).unwrap();
        }
        outputs.push(output);
    }
    route(&mut domain, &env, outputs);
    let prepared = super::prepared_assignment(&mut domain, &env.limits.journal);
    let (assignment, fitted) = crate::link::assignment(&mut domain, *prepared);
    assert_eq!(domain.held_bytes(), crate::budget::assignment_bytes(&assignment, &fitted));
    assert!(domain.brief_document_titles.is_empty());
    domain.reclaim();
    assert!(domain.brief_connectors.is_empty());
    assert!(domain.forge.briefs_idle());
    (assignment, fitted, size, writes.into_boxed())
}

fn titled_document(fitted: &crate::FittedCharter) -> &smith_domain_run::Section {
    let section = fitted.charter.brief.sections.last().expect("document follows core text");
    assert_eq!(section.title.as_ref(), b"Document org/rules docs/rules.md, \"Safety\"");
    section
}

#[test]
fn a_gathered_document_keeps_its_kind_and_frees_the_binding_when_prepared() {
    let (_, fitted, size, _) = prepared_document(DocumentHandoff::Held);
    let section = titled_document(&fitted);
    assert_eq!(section.text.as_ref(), b"Repository org/rules on forge.example is not adopted.");
    assert_eq!(skein_lib::len_u64(section.text.len()), u64::from(size));
}

#[test]
fn an_unavailable_gathered_document_goes_into_the_prepared_run_as_missing() {
    for handoff in [DocumentHandoff::Lost, DocumentHandoff::DifferentSize] {
        let (_, fitted, _, _) = prepared_document(handoff);
        let section = titled_document(&fitted);
        assert_eq!(section.text.as_ref(), b"[read failed]");
    }
}

// Own-scope application documents.
fn dismissal_root() -> (Domain, Env<Limits>) {
    use jig_domain_people as people;
    let mut config = resume_fixture::config_with_project_room(1, 2);
    let seed = config.core.seed_projects.first().unwrap();
    let second = jig_domain_core::SeedProject { number: 2, name: "Second".into(), policy: seed.policy.clone() };
    let first =
        jig_domain_core::SeedProject { number: seed.number, name: seed.name.clone(), policy: seed.policy.clone() };
    config.core.seed_projects = Box::new([first, second]);
    let mut limits = resume_fixture::limits();
    limits.authority.projects = 2;
    limits.people.projects = 3;
    let mut records = List::uncapped();
    for (party, subject) in [(1, b"first".as_slice()), (2, b"second".as_slice())] {
        for row in [
            people::Stored::Person {
                number: party,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 0, subject: subject.into() },
                    login: Box::new([]),
                    name: Box::new([]),
                },
            },
            people::Stored::SignIn {
                number: party.checked_mul(10).unwrap(),
                person: party,
                expires: skein_lib::Wall::from_nanos(100),
            },
        ] {
            records.push(crate::Record::Core(jig_domain_core::Record::People(row))).unwrap();
        }
    }
    records
        .push(crate::Record::Core(jig_domain_core::Record::People(people::Stored::Roles {
            project: 1,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Observer }]),
        })))
        .unwrap();
    records
        .push(crate::Record::Forge {
            row: Box::new(forge::Stored::Dismissed { party: 2, what: forge::PersonFact::ToBegin { project: 2 } }),
        })
        .unwrap();
    resume_fixture::root_with_records(config, &limits, records.as_slice())
}

pub(crate) fn settle_documents(domain: &mut Domain, env: &Env<Limits>) -> Box<[crate::Request]> {
    let mut out = Queue::uncapped();
    let mut requests = List::uncapped();
    for _ in 0_u32..32 {
        crate::release(domain, env, &mut out);
        crate::release(domain, env, &mut out);
        while let Some(request) = out.pop() {
            if let crate::Request::Store(crate::StoreRequest::Commit { number, .. }) = request {
                crate::try_step(domain, env, crate::Event::Store(crate::StoreInput::Committed { number, fill: 0 }))
                    .unwrap();
            } else if let crate::Request::ToChild(released) = request {
                crate::try_step(domain, env, crate::Event::Released(released)).unwrap();
            } else {
                requests.push(request).unwrap();
            }
        }
        crate::try_step(domain, env, crate::Event::Resume).unwrap();
    }
    requests.into_boxed()
}

fn dismissal_document(watcher: Token, projects: &[u32]) -> crate::Request {
    let mut rows = List::with_capacity(u32::try_from(projects.len()).unwrap());
    for project in projects {
        rows.push(forge::PersonFact::ToBegin { project: *project }).unwrap();
    }
    crate::Request::Party(crate::PartyRequest::Deliver(crate::Delivery::ForgeDocument {
        watcher,
        document: Box::new(forge::Document::Dismissals(rows.into_boxed())),
    }))
}

fn watch_dismissals(domain: &mut Domain, env: &Env<Limits>, party: u64) -> Token {
    let watcher = Token::new(100_u64.checked_add(party).unwrap());
    crate::try_step(
        domain,
        env,
        crate::Event::Party(crate::PartyInput::Watch {
            watcher,
            sign_in: party.checked_mul(10).unwrap(),
            subject: jig_domain_core::documents::Watched::Application {
                scope: jig_domain_people::ApplicationScope::Own,
                connector: 0,
                subject: Token::new(forge::DISMISSED_SUBJECT),
            },
            window: jig_domain_core::documents::Window { rows: 1, after: None },
        }),
    )
    .unwrap();
    let projects: &[u32] = if party == 1 { &[] } else { &[2] };
    assert_eq!(settle_documents(domain, env).as_ref(), [dismissal_document(watcher, projects)]);
    crate::try_step(domain, env, crate::Event::Party(crate::PartyInput::Delivered { watcher })).unwrap();
    watcher
}

fn commit_dismissal(domain: &mut Domain, env: &Env<Limits>) -> Box<[crate::Request]> {
    crate::try_step(
        domain,
        env,
        crate::Event::Party(crate::PartyInput::Application {
            scope: jig_domain_people::ApplicationScope::Project(1),
            reply_to: skein_lib::ReplyTo::new(Token::new(90)),
            sign_in: 10,
            key: [1; 16],
            digest: [1; 32],
            carried: None,
            request: crate::Application::Dismiss { what: forge::PersonFact::ToBegin { project: 1 } },
        }),
    )
    .unwrap();
    let mut out = Queue::uncapped();
    let mut commit = None;
    for _ in 0_u32..8 {
        crate::release(domain, env, &mut out);
        while let Some(request) = out.pop() {
            let crate::Request::Store(crate::StoreRequest::Commit { number, writes }) = request else {
                panic!("dismissal delivered before commit: {request:?}");
            };
            assert!(writes.contains(&crate::Write::Save(crate::Record::Forge {
                row: Box::new(forge::Stored::Dismissed { party: 1, what: forge::PersonFact::ToBegin { project: 1 } })
            })));
            assert!(commit.replace(number).is_none());
        }
    }
    crate::try_step(
        domain,
        env,
        crate::Event::Store(crate::StoreInput::Committed { number: commit.expect("dismissal commit"), fill: 0 }),
    )
    .unwrap();
    settle_documents(domain, env)
}

fn dismissal_answer() -> crate::Request {
    crate::Request::Party(crate::PartyRequest::Deliver(crate::Delivery::Application {
        to: skein_lib::ReplyTo::new(Token::new(90)),
        outcome: Some(crate::ApplicationAnswer::Dismiss(forge::DismissAnswer::Dismissed)),
    }))
}

#[test]
fn a_dismissal_makes_the_watchers_document_again() {
    let (mut domain, env) = dismissal_root();
    let watcher = watch_dismissals(&mut domain, &env, 1);
    let got = commit_dismissal(&mut domain, &env);
    assert_eq!(got.len(), 2, "one answer and one document: {got:?}");
    assert!(got.contains(&dismissal_answer()));
    assert!(got.contains(&dismissal_document(watcher, &[1])));
}

#[test]
fn connector_marks_remake_a_watched_application_subject_once_per_decision() {
    let (mut domain, env) = dismissal_root();
    let watcher = watch_dismissals(&mut domain, &env, 1);
    let mut requests = Queue::uncapped();
    for _ in 0_u32..2 {
        requests.push(forge::Request::Marked { tasks: Box::new([forge::DISMISSED_SUBJECT]) });
    }
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::forge_route::outputs(&mut domain, &env, &mut decision, &mut requests);
    let mut out = Queue::uncapped();
    let _empty = crate::domain::close(&mut domain, &env, decision, &mut out);
    assert!(out.is_empty());
    assert_eq!(settle_documents(&mut domain, &env).as_ref(), [dismissal_document(watcher, &[])]);
}

#[test]
fn two_parties_watching_dismissed_get_their_own_documents() {
    let (mut domain, env) = dismissal_root();
    let first = watch_dismissals(&mut domain, &env, 1);
    let second = watch_dismissals(&mut domain, &env, 2);
    let got = commit_dismissal(&mut domain, &env);
    assert_eq!(got.len(), 3, "one answer and two documents: {got:?}");
    assert!(got.contains(&dismissal_answer()));
    assert!(got.contains(&dismissal_document(first, &[1])));
    assert!(got.contains(&dismissal_document(second, &[2])));
}

#[test]
fn a_root_build_is_kept_on_the_claimed_attempt() {
    let (assignment, _, _, rows) = prepared_document(DocumentHandoff::Held);
    for row in rows {
        if (row.task, row.attempt) == (assignment.task, assignment.attempt) {
            assert_eq!(row.sources.as_ref().expect("claim sources").build.as_ref(), BUILD);
            return;
        }
    }
    panic!("claim did not write its attempt");
}

fn watch_panel(
    domain: &mut Domain,
    env: &Env<Limits>,
    watcher: Token,
    subject: u64,
    window: jig_domain_core::documents::Window,
) -> Box<[crate::Request]> {
    crate::try_step(
        domain,
        env,
        crate::Event::Party(crate::PartyInput::Watch {
            watcher,
            sign_in: 1,
            subject: jig_domain_core::documents::Watched::Application {
                scope: jig_domain_people::ApplicationScope::Project(1),
                connector: domain.config.forge_connector,
                subject: Token::new(subject),
            },
            window,
        }),
    )
    .unwrap();
    settle_documents(domain, env)
}

fn first_window() -> jig_domain_core::documents::Window {
    jig_domain_core::documents::Window { rows: 1, after: None }
}

fn ended_gone(watcher: Token) -> crate::Request {
    crate::Request::Party(crate::PartyRequest::Deliver(crate::Delivery::WatchEnded {
        watcher,
        why: jig_domain_core_vocabulary::views::End::Gone,
    }))
}

/// The one whole panel delivered to the watcher, and nothing else.
fn panel_of(requests: &[crate::Request], watcher: Token) -> &forge::Panel {
    let [crate::Request::Party(crate::PartyRequest::Deliver(crate::Delivery::Panel { watcher: due, panel }))] =
        requests
    else {
        panic!("one whole panel: {requests:?}")
    };
    assert_eq!(*due, watcher);
    panel
}

#[test]
fn a_panel_subject_the_forge_cannot_make_ends_the_watch_gone_and_a_later_change_does_not_revive_it() {
    let (mut domain, env) = super::change_facts::held_change_root(tasks::Party::Person(1));
    // An unknown task, another project's subjects, and a retired subject tag are all without a document.
    let retired = (1_u64 << 62_u32) | (1_u64 << 39_u32) | 1;
    let subjects = [
        (Token::new(200), 999),
        (Token::new(201), forge::changes_subject(2)),
        (Token::new(202), forge::status_subject(2)),
        (Token::new(203), retired),
    ];
    for (watcher, subject) in subjects {
        let got = watch_panel(&mut domain, &env, watcher, subject, first_window());
        assert_eq!(got.as_ref(), [ended_gone(watcher)], "subject {subject:#x}");
    }
    // The change arrives after the first watch ended: only a fresh watch reads it.
    let early = Token::new(200);
    let mut row = super::change_row::change_row(None);
    row.repository = super::resume::repository().provider;
    row.task = 999;
    row.change.task = 999;
    crate::try_step(&mut domain, &env, crate::Event::Forge(Box::new(forge::Event::Change { row }))).unwrap();
    for request in settle_documents(&mut domain, &env) {
        if let crate::Request::Party(crate::PartyRequest::Deliver(
            crate::Delivery::Panel { watcher, .. } | crate::Delivery::WatchEnded { watcher, .. },
        )) = &request
        {
            assert_ne!(*watcher, early, "the ended watch stays ended: {request:?}");
        }
    }
    let late = Token::new(210);
    let got = watch_panel(&mut domain, &env, late, 999, first_window());
    let panel = panel_of(&got, late);
    assert_eq!((panel.task, panel.step.clone()), (999, forge::PanelStep::Producing));
}

#[test]
fn a_watch_window_never_slices_a_whole_panel() {
    use jig_domain_core::documents::{Cursor, Window};
    let (mut domain, env) = super::change_facts::held_change_root(tasks::Party::Person(1));
    let windows = [
        (Token::new(300), Window { rows: 0, after: None }),
        (Token::new(301), first_window()),
        (Token::new(302), Window { rows: 1, after: Some(Cursor::Number { number: u64::MAX }) }),
    ];
    let mut whole = None;
    for (watcher, window) in windows {
        let got = watch_panel(&mut domain, &env, watcher, 5, window);
        let panel = panel_of(&got, watcher);
        assert_eq!((panel.task, panel.hold), (5, Some(change::Cause::Repairs)));
        // Every window draws the very panel the first one did.
        match &whole {
            None => whole = Some(panel.clone()),
            Some(first) => assert_eq!(first, panel),
        }
    }
}
