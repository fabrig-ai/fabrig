//! A run reads as its person under the asking family (`jig/docs/design/domain/engine/executors-tools.md`, 1).
use crate::settings_support::{self as support, ask, run_configuration, settings_run_with_limits};
use jig_core_world::fixtures;
use jig_domain_authority as authority;
use jig_domain_contract as jig;
use jig_domain_contract::ops;
use jig_domain_core::engine::application;
use jig_domain_core::engine::host::Assemble;
use jig_domain_core::{self as core, reads};
use jig_domain_people as people;

#[test]
fn a_run_reads_as_its_person_only_with_the_asking_family() {
    let asking = core::ToolFamilies::JIG.ask.0;
    for asking_family in [true, false] {
        let (mut world, signed, task) = settings_run_with_limits(true, None, run_configuration().1);
        if asking_family {
            let mut granted = jig_test_profile::fixtures::people_member(b"Read as the person", 40).authority;
            granted.tools = 2047 | asking;
            let amendment = people::Amendment {
                authority: Some(granted),
                ..jig_test_profile::fixtures::person_unchanged(b"Read as the person")
            };
            let revision = fixtures::live_row(&world, task).revisions.spec;
            let reply = ask(
                &mut world,
                signed,
                102,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::Amend {
                        task,
                        revision,
                        change: jig_domain_contract::ops::Amending::People {
                            amendment: Box::new(amendment),
                            release: None,
                        },
                    },
                ),
            );
            assert!(matches!(reply, people::Reply::Outcome(people::Outcome::Amended { .. })), "{reply:?}");
        }
        let row = fixtures::live_row(&world, task);
        assert_eq!(row.requester, jig_domain_tasks::Party::Person(crate::settings_support::OWNER));
        assert_eq!(row.authority.tools.0 & asking != 0, asking_family);
        let project = row.project;
        let rows = world.store.rows.clone();
        let applied = world.store.applied;
        let mut first = None;
        for _ in 0..2 {
            let token = world.person_read(reads::Read::Project { project });
            let key = if asking_family {
                let (to, key, answer) = world.person_answers.pop().expect("person read answer");
                assert_eq!(to, token);
                assert_eq!(answer, support::read(&mut world, signed, reads::Read::Project { project }));
                assert_eq!(world.answers.len(), 0);
                key
            } else {
                let (to, key, part) = world.answers.pop().expect("asking family refusal");
                assert_eq!(to, token);
                assert_eq!(
                    part,
                    core::CallPart::ToolDenied {
                        answer: authority::Answer::Propose,
                        findings: Box::new([authority::Finding::Tool]),
                    }
                );
                assert_eq!(world.person_answers.len(), 0);
                key
            };
            assert_eq!(key.task, task);
            if let Some(first) = first {
                assert_eq!(key, first, "the same call name is answered again");
            } else {
                first = Some(key);
            }
            assert_eq!(world.store.rows, rows);
            assert_eq!(world.store.applied, applied, "reads commit nothing");
        }
        world.broken();
    }
}

use jig_core_world::world::{Boot, Setup, World};
use jig_domain_core::documents;
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Duration, List, Queue, ReplyTo, Token};

const PROJECT: u32 = fixtures::PROJECT;
const OTHER_PROJECT: u32 = 2;
const PERSON: u64 = support::OWNER;
const CONNECTOR: u16 = fixtures::CONNECTOR;
const TURN: u32 = 1;

struct ProjectTasks {
    project: u32,
    live: u64,
    ended: u64,
    attempt: u64,
    waiting: u64,
}

fn create(world: &mut World, signed: u64, project: u32, key: u8, person: bool) -> u64 {
    create_tracked(world, signed, project, key, person, Some(1))
}

fn create_tracked(world: &mut World, signed: u64, project: u32, key: u8, person: bool, tracked: Option<u32>) -> u64 {
    let mut goal = fixtures::chat(world, 1, b"Work to explain to the person".as_slice().into());
    let intent = &mut goal;
    intent.scope = people::ApplicationScope::Project(project);
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        (intent).ops.get_mut(0)
    else {
        panic!("goal")
    };
    let member = batch.first_mut().expect("one goal");
    member.flags.conversation = false;
    member.flags.listed = true;
    member.tracked = tracked;
    member.budget = people::Budget::Named;
    // Half funds the twenty-unit run while keeping the same read authority.
    member.authority.spend = 40;
    member.authority.tools = 2047 | core::ToolFamilies::JIG.ask.0;
    if person {
        member.executor = people::TaskExecutor::Person(people::PersonAddress::Person(PERSON));
        member.contract = people::Contract::Report { words: tasks::REPORT_FLOOR };
        member.authority.spend = 0;
    }
    let people::Reply::Outcome(people::Outcome::Created { first, .. }) = ask(world, signed, key, goal) else {
        panic!("goal admitted")
    };
    first
}

fn write_notes(world: &mut World, project: u32, task: u64) {
    for (completion, scope) in [(1, notes::Scope::Project { project }), (2, notes::Scope::Goal { project, goal: task })]
    {
        let key = world.call_key(completion);
        world.send(world.run_act(
            key,
            ReplyTo::new(Token::new(u64::from(completion))),
            ops::Op::Note {
                entry: notes::New {
                    name: 0,
                    scope,
                    description: b"Plan".as_slice().into(),
                    body: b"Explain this project's work".as_slice().into(),
                    references: List::with_capacity(0),
                    author: notes::Author::Task { task, attempt: key.attempt },
                },
                recalled: None,
                headline: None,
                records: Box::new([]),
            },
            None,
        ));
    }
}

fn project_world() -> (World, u64) {
    projects_with_rows(Setup::default().seed, None)
}

pub(super) fn projects_with_rows(seed: u64, rows: Option<u32>) -> (World, u64) {
    let (mut config, mut limits) = run_configuration();
    jig_test_profile::admit_person_reports(&mut limits, 0);
    // A role executor supplies work waiting on the same person in each project.
    let kinds: Box<[authority::Executor]> = Box::new([authority::Executor::Charter(1), authority::Executor::Role(0)]);
    config.core.defaults.rules.ceiling.delegation.kinds.clone_from(&kinds);
    let policy = &mut config.core.seed_projects.first_mut().expect("project").policy;
    policy.policy.ceiling.delegation.kinds.clone_from(&kinds);
    for role in &mut policy.policy.roles {
        role.authority.delegation.kinds.clone_from(&kinds);
    }
    let policy = policy.clone();
    config.core.seed_projects = Box::new([
        core::SeedProject { number: PROJECT, name: "Runs-project".into(), policy: policy.clone() },
        core::SeedProject { number: OTHER_PROJECT, name: "Persons-other-project".into(), policy },
    ]);
    limits.engine.authority.projects = 2;
    limits.engine.people.projects = 3; // The two projects and deployment roles.
    limits.engine.load_slots = 1; // The owner check and its page share one admission.
    if let Some(rows) = rows {
        limits.engine.documents.rows = rows;
    }
    jig_core_world::peers::journal(&mut limits);
    let mut world =
        World::new(Setup { seed, configuration: Some(config), limits, boot: Boot::Empty, ..Setup::default() });
    world.client_peer = Some(jig_core_world::client_peer::ClientPeer::default());
    let signed = support::sign_in(&mut world);
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::people_input(
        people::Event::Roles {
            project: OTHER_PROJECT,
            holdings: Box::new([people::Holding { person: PERSON, role: people::Role::Owner }]),
        },
    )));
    for project in [PROJECT, OTHER_PROJECT] {
        world.send(root::Event::Engine(jig_domain_core::Event::Application(application::In::Period {
            project,
            period: 1,
            budget: 100,
            next: None,
        })));
    }
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(Token::new(7)),
        jig_domain_core::engine::host::In::Hello {
            worker: 0,
            hello: jig_domain_link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: Duration::from_millis(1),
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    )));
    (world, signed)
}

pub(super) fn end_project_task(world: &mut World, signed: u64, project: u32, key: u8, tracked: bool) -> u64 {
    world.advance(Duration::from_secs(1));
    let task = create_tracked(world, signed, project, key, false, tracked.then_some(1));
    fixtures::finish_chat(world, 0, b"Work completed");
    task
}

#[test]
fn a_projects_inbox_needs_fill_a_page_past_another_projects_older_need() {
    let (mut world, signed) = projects_with_rows(870, Some(1));
    create(&mut world, signed, OTHER_PROJECT, 110, true);
    world.advance(Duration::from_secs(1));
    let task = create(&mut world, signed, PROJECT, 111, true);
    let reads::Answer::Page(page) = support::read(
        &mut world,
        signed,
        reads::Read::Inbox {
            group: reads::Group::Needs,
            filter: reads::Filter { project: Some(PROJECT), goal: None },
            from: None,
        },
    ) else {
        panic!("filtered inbox page")
    };
    let [reads::PageRow::Inbox(row)] = page.rows.as_slice() else { panic!("one kept need") };
    assert_eq!(row.project, Some(PROJECT));
    assert!(matches!(row.cursor, documents::Cursor::Inbox { task: selected, .. } if selected == task));
    assert_eq!(page.next, None);
    assert!(!page.cut);
}

fn two_projects() -> (World, u64, ProjectTasks, ProjectTasks) {
    let (mut world, signed) = project_world();
    let mut ended = Vec::new();
    for (project, key) in [(PROJECT, 110), (OTHER_PROJECT, 111)] {
        let task = create(&mut world, signed, project, key, false);
        let attempt = world.attempt();
        world.turn(TURN, 1, None, b"A retained turn explaining this project");
        write_notes(&mut world, project, task);
        fixtures::finish_chat(&mut world, 1, b"Work completed");
        ended.push((task, attempt));
    }
    let live = create(&mut world, signed, PROJECT, 112, false);
    world.turn(TURN, 1, None, b"The asking run's committed turn");
    let other = create(&mut world, signed, OTHER_PROJECT, 113, false);
    let waiting = create(&mut world, signed, PROJECT, 114, true);
    let other_waiting = create(&mut world, signed, OTHER_PROJECT, 115, true);
    let (ended_task, attempt) = ended[0];
    let (other_ended, other_attempt) = ended[1];
    (
        world,
        signed,
        ProjectTasks { project: PROJECT, live, ended: ended_task, attempt, waiting },
        ProjectTasks {
            project: OTHER_PROJECT,
            live: other,
            ended: other_ended,
            attempt: other_attempt,
            waiting: other_waiting,
        },
    )
}

pub(super) fn requester_world() -> (World, u64, u32) {
    let (world, signed, own, _) = two_projects();
    (world, signed, own.project)
}

fn project_tasks(project: u32, phase: Option<documents::PhaseClass>) -> reads::Read {
    reads::Read::Tasks {
        query: documents::TaskQuery {
            parts: List::with_capacity(0),
            project: Some(project),
            requester: None,
            root: None,
            parent: None,
            label: None,
            phase,
            executor: None,
            tracked: None,
            work_roots: false,
            order: documents::QueryOrder::Number,
        },
        live: None,
        ended: None,
    }
}

fn project_reads(project: &ProjectTasks) -> Vec<reads::Read> {
    let ProjectTasks { project, live, ended, attempt, waiting } = *project;
    vec![
        reads::Read::Project { project },
        reads::Read::Spend { project, from: None },
        project_tasks(project, None),
        reads::Read::Notes { project, from: None },
        reads::Read::ScopedNotes { scope: notes::Scope::Project { project }, description: None, from: None },
        reads::Read::ScopedNotes { scope: notes::Scope::Goal { project, goal: ended }, description: None, from: None },
        reads::Read::Inbox {
            group: reads::Group::Needs,
            filter: reads::Filter { project: Some(project), goal: None },
            from: None,
        },
        reads::Read::Task { task: live },
        reads::Read::Task { task: ended },
        reads::Read::TaskText { task: live, field: reads::TaskTextField::Specification, from: 0 },
        reads::Read::TaskText { task: ended, field: reads::TaskTextField::Result, from: 0 },
        reads::Read::Activity { task: ended, before: None },
        reads::Read::ActivityBeside { task: ended, position: 1, side: reads::Side::Later },
        reads::Read::Turn { task: ended, attempt, turn: TURN },
        reads::Read::EndedDelegates { task: ended, from: None },
        reads::Read::History { task: ended, subtree: true, from: None },
        reads::Read::Result { task: ended },
        reads::Read::PersonTask { task: waiting },
    ]
}

fn procedure_delegate(asking_family: bool) -> (World, u64, u64, u64, u64) {
    use jig::procedures::{Repair, SeedAsk, Up};

    const CODE: u32 = 1;
    let (mut world, signed) = project_world();
    world.hold_procedures = true;
    let retained = create(&mut world, signed, PROJECT, 110, false);
    let mut child = fixtures::member(&world, tasks::Executor::Agent { charter: 1 }, b"Read the person's project");
    child.authority.tools = tasks::Tools(if asking_family { core::ToolFamilies::JIG.ask.0 } else { 0 });
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    fixtures::finish_chat(&mut world, 1, b"Work completed");
    let live = create(&mut world, signed, PROJECT, 111, true);
    let env = world.env();
    let seed = jig_core_world::test_support::request_seed(
        world.domain.engine_mut(),
        &env.with(env.limits.engine),
        CONNECTOR,
        SeedAsk::Pool { project: PROJECT, person: PERSON },
    )
    .expect("the person's pool funds the procedure");
    let procedure = seed.number();
    world.send(root::Event::connector_up(
        CONNECTOR,
        jig::Up::Procedures(Up::Repair(Box::new(Repair {
            seed,
            executor: tasks::Executor::Procedure { connector: CONNECTOR, code: CODE },
            spec: tasks::Spec { words: b"Automatic work".as_slice().into(), ..child.spec.clone() },
            contract: child.contract.clone(),
            holdings: Box::new([]),
        }))),
    ));
    let (step, connector, code, _) = *world.procedure_inputs.last().expect("procedure is due");
    let decision = core::ProcedureStep {
        card: None,
        ops: Box::new([ops::Op::Create { batch: ops::Batch::Tasks(Box::new([child])) }]),
        ..core::ProcedureStep::new(core::StepEnd::Wait)
    };
    world.send(root::Event::connector_up(
        connector,
        jig::Up::Procedures(Up::Step { task: procedure, step, code: u32::from(code), decision }),
    ));
    let row = fixtures::live_row(&world, procedure);
    assert_eq!(row.requester, tasks::Party::Deployment { project: PROJECT });
    assert_eq!(row.funder, tasks::Funder::Pool { project: PROJECT, person: PERSON, period: 1 });
    let [delegate] = *row.delegates else { panic!("one procedure delegate, got {:?}", row.delegates) };
    let row = fixtures::live_row(&world, delegate);
    assert_eq!(row.requester, tasks::Party::Task(procedure));
    assert_eq!(row.funder, tasks::Funder::Task(procedure));
    assert_eq!(world.call_key(500).task, delegate);
    (world, signed, delegate, live, retained)
}

#[test]
fn a_procedure_delegate_reads_live_tasks_as_its_pools_person() {
    let (mut world, signed, delegate, live, _) = procedure_delegate(true);
    let stored = world.store.applied;
    for project in [PROJECT, OTHER_PROJECT] {
        let read = project_tasks(project, Some(documents::PhaseClass::Working));
        let party_answer = support::read(&mut world, signed, read.clone());
        let reads::Answer::Tasks(page) = &party_answer else { panic!("the person sees project {project}") };
        let expected = if project == PROJECT {
            assert!(page.live.iter().any(|line| line.chip.number == live));
            party_answer
        } else {
            reads::Answer::None(reads::Why::Unknown)
        };
        let token = world.person_read(read);
        let (to, key, answer) = world.person_answers.pop().expect("delegate's answer");
        assert_eq!((to, key.task, answer), (token, delegate, expected));
    }
    assert_eq!(world.store.applied, stored, "reads write nothing");
    world.broken();
}

#[test]
fn a_procedure_delegate_still_needs_the_asking_family() {
    let (mut world, _, delegate, _, _) = procedure_delegate(false);
    let token = world.person_read(project_tasks(PROJECT, Some(documents::PhaseClass::Working)));
    let (to, key, part) = world.answers.pop().expect("asking family refusal");
    assert_eq!((to, key.task), (token, delegate));
    assert_eq!(
        part,
        core::CallPart::ToolDenied {
            answer: authority::Answer::Propose,
            findings: Box::new([authority::Finding::Tool]),
        }
    );
    assert_eq!(world.person_answers, []);
    world.broken();
}

#[test]
fn a_procedure_delegates_stored_read_rechecks_the_pool_persons_role() {
    let (mut world, signed, delegate, _, retained) = procedure_delegate(true);
    let read = reads::Read::Task { task: retained };
    let expected = support::read(&mut world, signed, read.clone());
    assert!(matches!(expected, reads::Answer::Ended(_)), "{expected:?}");
    let mut parties = jig_core_world::reads::Parties::new(world.store.applied);
    parties.hold_loads = true;
    world.reads = Some(parties);
    for (completion, keep_role) in [(500, true), (501, false)] {
        let token = world.person_read_at(completion, read.clone());
        assert!(world.person_answers.is_empty(), "the read waits for the stored task");
        let expected = if keep_role {
            expected.clone()
        } else {
            world.send(root::test_support::drive(root::test_support::people_input(people::Event::Roles {
                project: PROJECT,
                holdings: Box::new([]),
            })));
            reads::Answer::None(reads::Why::Unknown)
        };
        jig_core_world::reads::complete(&mut world);
        let (to, key, answer) = world.person_answers.pop().expect("stored answer");
        assert_eq!((to, key.task, answer), (token, delegate, expected));
    }
    world.person_read_at(502, project_tasks(PROJECT, Some(documents::PhaseClass::Working)));
    assert_eq!(world.person_answers.pop().expect("role is gone").2, reads::Answer::None(reads::Why::Unknown));
    world.broken();
}

// A run's answer can join its transcript, so even its person's own turns are marked withheld.
fn withheld_turns(mut answer: reads::Answer) -> reads::Answer {
    if let reads::Answer::Ended(ended) = &mut answer
        && let reads::EndedValue::Turn(record) = &ended.value
    {
        ended.value = reads::EndedValue::WithheldTurn(record.clone());
    }
    if let reads::Answer::Page(page) = &mut answer {
        for row in page.rows.iter_mut() {
            if let reads::PageRow::Activity { turn: Some(turn), .. } = row
                && let reads::PageTurn::Carried(record) = turn
            {
                *turn = reads::PageTurn::Withheld(record.clone());
            }
        }
    }
    answer
}

#[test]
fn a_run_reads_its_project_as_its_person_and_no_other() {
    let (mut world, signed, own, other) = two_projects();
    let mut rows: Vec<_> = project_reads(&own).into_iter().map(|read| (read, None)).collect();
    rows.extend(project_reads(&other).into_iter().map(|read| (read, Some(reads::Answer::None(reads::Why::Unknown)))));
    let query = documents::TaskQuery {
        parts: List::with_capacity(0),
        project: None,
        requester: Some(tasks::Party::Person(PERSON)),
        root: None,
        parent: None,
        label: None,
        phase: None,
        executor: None,
        tracked: None,
        work_roots: false,
        order: documents::QueryOrder::Number,
    };
    rows.extend(
        [
            reads::Read::Tasks { query, live: None, ended: None },
            reads::Read::Inbox {
                group: reads::Group::Needs,
                filter: reads::Filter { project: None, goal: None },
                from: None,
            },
            reads::Read::Frame,
            reads::Read::Deployment,
            reads::Read::Settings,
            reads::Read::Spend { project: people::DEPLOYMENT, from: None },
            reads::Read::Proposal { proposer: people::Proposer::Party(PERSON), proposal: 1 },
        ]
        .into_iter()
        .map(|read| (read, Some(reads::Answer::None(reads::Why::Unknown)))),
    );
    for (read, refused) in rows {
        let stored = world.store.rows.clone();
        let applied = world.store.applied;
        let expected = withheld_turns(refused.unwrap_or_else(|| support::read(&mut world, signed, read.clone())));
        let token = world.person_read(read.clone());
        let (to, key, answer) = world.person_answers.pop().expect("person read answer");
        assert_eq!(to, token, "{read:?}");
        assert_eq!(key.task, own.live, "{read:?}");
        assert_eq!(answer, expected, "{read:?}");
        assert!(world.store.rows == stored, "rows unchanged: {read:?}");
        assert_eq!(world.store.applied, applied, "no call record or read position: {read:?}");
    }
    world.broken();
}

#[test]
fn person_application_reads_reach_the_connector_as_the_person() {
    let (mut world, _, own, _) = two_projects();
    for (project, allowed) in [(PROJECT, true), (OTHER_PROJECT, false)] {
        let key = world.call_key(500);
        let token = Token::new(500);
        let name = Token::new(600);
        let window = documents::Window { rows: 1, after: None };
        let stored = world.store.rows.clone();
        let env = world.env();
        let mut out = Queue::uncapped();
        jig_domain_core::engine::step(
            world.domain.engine_mut(),
            &env.with(env.limits.engine),
            jig_domain_core::Event::Hosting(jig_domain_core::engine::host::Hosting::Read {
                reader: reads::Reader::Run { to: ReplyTo::new(token), key, standing: reads::Standing::Requester },
                read: reads::Read::Application {
                    scope: people::ApplicationScope::Project(project),
                    connector: CONNECTOR,
                    read: name,
                    window,
                },
            }),
            &mut out,
        );
        let output = out.pop().expect("connector read or unknown");
        if allowed {
            let core::Request::Ask(
                jig::Connector(connector),
                jig::Ask::Parts(jig::parts::Ask::Read { reply, scope, read, party, window: received }),
            ) = output
            else {
                panic!("connector read: {output:?}")
            };
            assert_eq!(connector, CONNECTOR);
            assert_eq!(reply.into_token(), token);
            assert_eq!(scope, people::ApplicationScope::Project(own.project));
            assert_eq!(read, name);
            assert_eq!(party, PERSON);
            assert_eq!(received, window);
        } else {
            let core::Request::Now(core::engine::Peer::Hosting(Assemble::Read {
                kind: reads::RunReadKind::Requester,
                answer,
                ..
            })) = output
            else {
                panic!("person answer")
            };
            assert_eq!(*answer, reads::Answer::None(reads::Why::Unknown));
        }
        assert!(out.is_empty(), "connector answers admitted reads without a PersonAnswer");
        assert_eq!(world.store.rows, stored);
    }
    world.broken();
}

#[test]
fn side_by_side_person_reads_wait_in_turn_and_only_the_overflow_is_busy() {
    let (mut world, _, own, _) = two_projects();
    let mut parties = jig_core_world::reads::Parties::new(world.store.applied);
    parties.hold_loads = true;
    world.reads = Some(parties);
    let read = reads::Read::Task { task: own.ended };
    let first = world.person_read(read.clone());
    let second = world.person_read_at(501, read.clone());
    assert!(world.person_answers.is_empty(), "A loads and B waits, neither answers");
    let third = world.person_read_at(502, read);
    let (reply, _, answer) = world.person_answers.pop().expect("C is refused at once");
    assert_eq!((reply, answer), (third, reads::Answer::None(reads::Why::Busy)));
    assert_eq!(world.reads.as_ref().expect("parties").loads.len(), 1, "B and C have sent no load");

    jig_core_world::reads::complete(&mut world);
    let (reply, _, answer) = world.person_answers.pop().expect("A is answered first");
    assert_eq!(reply, first);
    assert!(matches!(answer, reads::Answer::Ended(_)));
    assert!(world.person_answers.is_empty(), "A gets a single answer and B awaits its store terminal");
    assert_eq!(world.reads.as_ref().expect("parties").loads.len(), 1, "B starts its load after A");
    jig_core_world::reads::complete(&mut world);
    assert_eq!(world.person_answers.len(), 1, "B gets a single answer");
    let (reply, _, answer) = world.person_answers.pop().expect("B is answered second");
    assert_eq!(reply, second);
    assert!(matches!(answer, reads::Answer::Ended(_)));
    world.broken();
}

#[test]
fn stored_person_reads_recheck_the_role_and_share_load_limits() {
    let (mut world, _, own, _) = two_projects();
    let mut parties = jig_core_world::reads::Parties::new(world.store.applied);
    parties.hold_loads = true;
    world.reads = Some(parties);
    let read = reads::Read::Task { task: own.ended };
    let stored = world.store.rows.clone();
    let first = world.person_read(read.clone());
    assert!(world.person_answers.is_empty(), "stored task waits for its load");
    let second = world.person_read_at(501, read);
    assert!(world.person_answers.is_empty(), "the second read waits for a slot");
    assert!(world.store.rows == stored, "loading and waiting change no durable row");
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::people_input(
        people::Event::Roles { project: PROJECT, holdings: Box::new([]) },
    )));
    let after_role = world.store.rows.clone();
    jig_core_world::reads::complete(&mut world);
    let mut answers = world.person_answers.drain(..);
    for expected in [first, second] {
        let (reply, _, answer) = answers.next().expect("role revoked");
        assert_eq!((reply, answer), (expected, reads::Answer::None(reads::Why::Unknown)));
    }
    assert!(answers.next().is_none());
    drop(answers);
    assert!(world.reads.as_ref().expect("parties").loads.is_empty(), "the second read lost its role before loading");
    assert!(world.store.rows == after_role, "read completion changes no durable row");
    world.broken();
}
