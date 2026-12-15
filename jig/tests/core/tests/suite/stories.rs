use jig_core_world::fixtures::{
    CONNECTOR as FIRST_CONNECTOR, PARTY as OWNER, ask, delegate, live_row, member, sign_in as signin,
};
pub(crate) use jig_core_world::fixtures::{ask_as, configure_resources, resource_member};
use jig_core_world::world::Setup;
use jig_core_world::world::{World, fixture};
use jig_domain_authority as authority;
use jig_domain_contract as jig;
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_core::engine::application;
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use jig_test_domain as root;
use skein_lib::{List, Queue, ReplyTo, Token};

#[path = "../stories/address.rs"]
mod address;
#[path = "../stories/note_room.rs"]
mod note_room;
#[path = "../stories/person_offers.rs"]
mod person_offers;
#[path = "../stories/widening_funds.rs"]
mod widening_funds;

const SECOND_CONNECTOR: u16 = 2;

fn action(world: &mut World, completion: u32, action: ops::Op) {
    world.send(world.run_act(
        world.call_key(completion),
        ReplyTo::new(Token::new(7000 + u64::from(completion))),
        action,
        None,
    ));
}

pub(crate) fn running(world: &World, task: u64) -> (u64, u64) {
    *world.assignments.iter().rev().find(|(number, _)| *number == task).expect("task assigned")
}

pub(crate) fn finish(world: &mut World, run: (u64, u64), words: &[u8]) {
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: run.0,
        attempt: run.1,
        cumulative: 0,
        end: tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: words.into() },
            cancel_delegates: false,
        },
    });
}

pub(crate) fn plan_world(seed: u64) -> World {
    let (configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() })
}

fn report_plan_world(seed: u64) -> World {
    let (configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    World::new(crate::parking::report_setup(Setup {
        seed,
        configuration: Some(configuration),
        limits,
        ..Setup::default()
    }))
}

#[test]
fn a_plan_of_reports_and_a_procedure_is_revised_midway_and_done() {
    let mut world = report_plan_world(124);
    let parent = world.assignments[0];
    let mut report = member(&world, tasks::Executor::Agent { charter: 1 }, b"first report");
    report.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let report = delegate(&mut world, parent, 1, report);
    let report_run = running(&world, report);
    world.send(world.run_act(
        core::CallKey { task: parent.0, attempt: parent.1, completion: 2, position: 0 },
        ReplyTo::new(Token::new(9101)),
        ops::Op::Amend {
            task: report,
            revision: 0,
            change: ops::Amending::Tasks {
                amendment: Box::new(tasks::Amendment {
                    spec: Some(tasks::Spec {
                        job: None,
                        asks: false,
                        words: b"revised report".as_slice().into(),
                        parameters: Box::new([]),
                        inputs: Box::new([]),
                    }),
                    ..jig_test_profile::fixtures::unchanged(b"new evidence")
                }),
                keep_parameters: false,
            },
        },
        None,
    ));
    assert!(world.inbound.iter().any(
        |word| matches!(word.kind, tasks::MessageKind::Amendment { .. }) && word.words.as_ref() == b"new evidence"
    ));
    finish(&mut world, report_run, b"revised result");
    let mut second = member(&world, tasks::Executor::Agent { charter: 1 }, b"second report");
    second.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let second = delegate(&mut world, parent, 3, second);
    let second_run = running(&world, second);
    finish(&mut world, second_run, b"alternative result");
    let mut choice = member(&world, tasks::Executor::Agent { charter: 1 }, b"choose between the reports");
    choice.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    choice.contract = tasks::Contract::Verdict {
        choices: Box::new([tasks::Verdict { fields: Box::new([]), code: 1, words: 128, followups: 0 }]),
    };
    let choice = delegate(&mut world, parent, 4, choice);
    let choice_run = running(&world, choice);
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: choice_run.0,
        attempt: choice_run.1,
        cumulative: 0,
        end: tasks::End::Finished {
            result: tasks::TaskResult::Verdict {
                raised: Box::new([]),
                fields: Box::new([]),
                code: 1,
                words: b"choose the revised report".as_slice().into(),
            },
            cancel_delegates: false,
        },
    });
    let mut procedure =
        member(&world, tasks::Executor::Procedure { connector: FIRST_CONNECTOR, code: 1 }, b"carry out the choice");
    procedure.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let procedure = delegate(&mut world, parent, 5, procedure);
    assert!(world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(procedure)))));
    finish(&mut world, parent, b"plan done");
    for task in [report, second, choice, procedure, parent.0] {
        assert!(world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))));
    }
    assert!(world.store.rows.values().any(|row| matches!(row, root::Record::Core(core::Record::Tasks(tasks::Stored::History(history))) if history.task==report && history.change==tasks::Change::Amended)));
}

#[test]
fn a_recurring_task_creates_one_batch_per_period_after_the_reset() {
    let mut world = plan_world(125);
    world.end(tasks::End::Parked, 0);
    let mut authority = member(&world, tasks::Executor::Agent { charter: 1 }, b"template").authority;
    authority.budget.spend = 30;
    let mut member_authority = authority.clone();
    member_authority.budget.spend = 10;
    member_authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    world.send(root::Event::Engine(jig_domain_core::Event::Application(application::In::StartRecurring {
        project: 1,
        authority,
        template: tasks::RecurringTemplate {
            key: 1,
            overlap: tasks::RecurringOverlap::Skip,
            batch: Box::new([tasks::New {
                wake_mark: false,
                recipe: None,
                recipes: None,
                symbols: Box::new([]),
                charter: None,
                cadence: None,
                charter_scope: tasks::CharterScope::Project,
                deadline: jig_domain_tasks::Deadline::Named,
                label: 0,
                flags: jig_domain_tasks::Flags::PLAIN,
                number: 1,
                project: 1,
                executor: tasks::Executor::Agent { charter: 1 },
                llm: None,
                spec: tasks::Spec {
                    job: None,
                    asks: false,
                    words: b"period work".as_slice().into(),
                    parameters: Box::new([]),
                    inputs: Box::new([]),
                },
                contract: tasks::Contract::Report { words: 128 },
                authority: member_authority,
                numbers: tasks::Numbers { budget: 10, spent: 0, spent_below: 0, reserved: 0 },
                funder: tasks::Funder::Period { project: 1, period: 0 },
                dependencies: Box::new([]),
                holdings: Box::new([]),
                wake: tasks::WakePolicy::DEFAULT,
                recurring: None,
                tracked: None,
            }]),
        },
    })));
    let first = *world.assignments.last().expect("first period run");
    assert_ne!(first.0, world.assignments[0].0);
    finish(&mut world, first, b"first period done");
    world.send(root::Event::Engine(jig_domain_core::Event::Application(application::In::Period {
        project: 1,
        period: 2,
        budget: 1000,
        next: None,
    })));
    let second = *world.assignments.last().expect("second period run");
    assert_ne!(second.0, first.0);
    assert!(
        matches!(world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(second.0)))), Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) if matches!(row.funder, tasks::Funder::Recurring { period: 2, .. }))
    );
    let count = world.assignments.len();
    world.send(root::Event::Engine(jig_domain_core::Event::Application(application::In::Period {
        project: 1,
        period: 2,
        budget: 1000,
        next: None,
    })));
    assert_eq!(world.assignments.len(), count);
}

fn narrowed_policy_world() -> (World, u64, (u64, u64)) {
    let (configuration, mut limits) = fixture(126, true);
    limits.engine.call_records = 8;
    limits.engine.people.amendment_bytes = 256;
    limits.engine.people.inbox_recipients = 16;
    jig_core_world::peers::journal(&mut limits);
    let mut world = World::new(Setup {
        seed: 126,
        requirement: true,
        configuration: Some(configuration),
        limits,
        ..Setup::default()
    });
    world.call(1, 9200);
    world.observed(13);
    world.hold_writes = true;
    world.call(1, 9201);
    assert_eq!(world.pending_writes.len(), 1);
    let proposal = world.propose(2);
    let run = world.assignments[0];
    ask(
        &mut world,
        43,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::ChangePolicy {
                change: people::PolicyChange::Requirements {
                    requirements: Box::new([people::Requirement {
                        connector: FIRST_CONNECTOR,
                        kind: 5,
                        pattern: people::Pattern { segments: Box::new([]), last: people::Last::Open(Box::new([])) },
                        judge: people::Judge { connector: 2, requirement: 9, parameters: 0 },
                        guard: people::Guard::Guarded,
                        must_be_guarded: true,
                    }]),
                },
            },
        ),
    );
    (world, proposal, run)
}

#[test]
fn a_policy_narrowed_while_a_proposal_waits_keeps_the_committed_entry_and_checks_the_live_run() {
    let (mut world, proposal, run) = narrowed_policy_world();
    assert!(
        world
            .people_answers
            .iter()
            .any(|reply| matches!(reply, people::Reply::Outcome(people::Outcome::PolicyChanged { project: 1 })))
    );
    world.release_writes();
    assert_eq!(world.systems[0].observed().iter().filter(|row| row.applied).count(), 1);
    world.decide_proposal(proposal, true, 44);
    assert!(world.store.rows.contains_key(&root::Key::Connector {
        number: FIRST_CONNECTOR,
        key: connector::RecordKey::Proposal(proposal)
    }));
    world.call(3, 9203);
    assert!(matches!(
        world.answers.last(),
        Some((_, _, core::CallPart::EffectDenied { answer: authority::Answer::Refuse, .. }))
    ));
    assert_eq!(world.systems[0].observed().iter().filter(|row| row.applied).count(), 1);
    assert_eq!(world.cancellations.len(), 0);
    assert_eq!(*world.assignments.last().expect("run remains live"), run);
    assert_eq!(world.spent(), 3);
}

#[test]
fn drift_holds_a_task_and_the_client_reads_why_it_needs_a_decision() {
    let mut world = World::new(Setup { seed: 127, ..Setup::default() });
    let task = world.call_key(1).task;
    let resource = jig_test_connector_kit::path(1, 1);
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::Adopt { project: 1, resource: resource.clone(), role: connector::ResourceRole::Owned },
    });
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::Names { task, project: 1, resources: Box::new([resource.clone()]) },
    });
    for state in [10, 11] {
        world.systems[0].other_hand(&resource, state);
        report_observation(&mut world, FIRST_CONNECTOR, resource.clone(), state);
    }
    assert_eq!(
        super::visible_escalation(&world.domain, 1, task).expect("client held-task context").why,
        tasks::Hold::Drift
    );
    assert!(super::visible_escalation(&world.domain, 99, task).is_none(), "another party cannot read the held reason");
    assert!(
        matches!(world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)))), Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) if matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Drift, .. }))
    );
    assert_eq!(world.cancellations, [world.assignments[0]]);
}

#[test]
fn a_goal_cancelled_with_live_runs_and_an_effect_in_flight_closes_deepest_first() {
    let mut world = plan_world(128);
    let parent = world.assignments[0];
    let mut child = member(&world, tasks::Executor::Agent { charter: 1 }, b"child");
    child.authority.budget.spend = 40;
    let child = delegate(&mut world, parent, 1, child);
    let child_run = running(&world, child);
    let mut grandchild = member(&world, tasks::Executor::Agent { charter: 1 }, b"grandchild");
    grandchild.authority.budget.spend = 15;
    grandchild.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let grandchild = delegate(&mut world, child_run, 1, grandchild);
    let grandchild_run = running(&world, grandchild);
    world.hold_writes = true;
    world.call(1, 9301);
    assert_eq!(world.pending_writes.len(), 1, "the effect is committed and in flight");
    assert_eq!(world.call_key(1).task, grandchild);
    ask(
        &mut world,
        45,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel {
                task: child,
                reason: b"goal withdrawn".as_slice().into(),
                grace: None,
            },
        ),
    );
    assert_eq!(world.cancellations, [grandchild_run, child_run]);
    for run in [grandchild_run, child_run] {
        world.send(root::Event::Answer {
            read: None,
            refused: Box::new([]),
            channel: Token::new(7),
            task: run.0,
            attempt: run.1,
            cumulative: 0,
            end: tasks::End::Parked,
        });
    }
    assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(grandchild)))));
    assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(child)))));
    world.release_writes();
    let ended: Vec<_> = world
        .commits
        .iter()
        .flatten()
        .filter_map(|write| match write {
            root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row)))) => Some(row.number),
            root::Write::Save(_)
            | root::Write::DropHistory { .. }
            | root::Write::Output { .. }
            | root::Write::DropTranscript { .. }
            | root::Write::Wires
            | root::Write::Erase(_)
            | root::Write::CopySettingsRevision(_) => None,
        })
        .collect();
    assert_eq!(ended, [grandchild, child]);
    assert_eq!(world.systems[0].observed().iter().filter(|row| row.applied).count(), 1);
}

fn note_setup(seed: u64) -> Setup {
    note_setup_scopes(seed, authority::Scopes::PROJECT)
}

fn note_setup_scopes(seed: u64, scopes: authority::Scopes) -> Setup {
    let (mut configuration, limits) = fixture(seed, false);
    let mut rules = configuration.core.defaults.rules.clone();
    rules.ceiling.notes = scopes;
    let mut policy = configuration.core.seed_projects[0].policy.policy.clone();
    policy.ceiling.notes = scopes;
    policy.roles[0].authority.notes = scopes;
    let mut checked = authority::Domain::new(rules, limits.engine.authority).expect("bounded note policy");
    let mut out = Queue::uncapped();
    authority::step(&mut checked, authority::Event::Policy { project: 1, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    configuration.core.seed_projects[0].policy.policy = checked.policy(1).expect("checked seed policy").clone();
    configuration.core.defaults.rules = (jig_domain_authority::Domain::new(checked.rules().clone(), *checked.limits())
        .expect("checked rules"))
    .rules()
    .clone();

    Setup { seed, configuration: Some(configuration), limits, ..Setup::default() }
}

pub(super) fn note_world(seed: u64, scopes: authority::Scopes) -> World {
    let mut setup = note_setup_scopes(seed, scopes);
    let configuration = setup.configuration.as_ref().expect("note configuration");
    let creating = jig_test_profile::fixtures::Creating::new(&configuration.core, setup.limits.engine.tasks.tree_tasks);
    let mut initial = jig_test_profile::fixtures::create_chat(&creating, 1, 0, b"write a draft".as_slice().into());
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        initial.ops.get_mut(0)
    else {
        panic!("chat creation")
    };
    batch.first_mut().expect("one chat").flags.ended_by = people::EndedBy::Requester;
    setup.initial = Some(initial);
    World::new(setup)
}

#[test]
fn a_note_written_corrected_by_a_person_and_recalled_keeps_the_corrected_body() {
    let mut world = note_world(121, authority::Scopes::PROJECT);
    let key = world.call_key(1);
    action(
        &mut world,
        1,
        ops::Op::Note {
            entry: notes::New {
                name: 0,
                scope: notes::Scope::Project { project: 1 },
                description: b"original".as_slice().into(),
                body: b"first body".as_slice().into(),
                references: List::with_capacity(1),
                author: notes::Author::Task { task: key.task, attempt: key.attempt },
            },
            recalled: None,
            headline: None,
            records: Box::new([]),
        },
    );
    let core::CallPart::NoteWritten { name, revision: 1, .. } = world.answers.last().expect("written answer").2 else {
        panic!("note write was not admitted");
    };
    ask(
        &mut world,
        41,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::EditNote {
                name,
                change: Box::new(people::NoteChange::Correct {
                    description: b"corrected".as_slice().into(),
                    body: b"second body".as_slice().into(),
                    references: Box::new([]),
                    recalled: 1,
                }),
                place: Box::new(jig_domain_contract::ops::NotePlace::People(people::NoteScope::Project)),
            },
        ),
    );
    assert!(world.people_answers.iter().any(
        |reply| matches!(reply, people::Reply::Outcome(people::Outcome::NoteEdited { name: found }) if *found==name)
    ));
    world.run_read_at(
        2,
        core::reads::Standing::Itself,
        core::reads::Read::Recall { by: notes::Recall::Name { name }, page: 0 },
    );
    assert!(
        matches!(world.answers.last(), Some((_, _, core::CallPart::NoteRecalled { entries, more: false })) if entries.len()==1 && entries[0].revision==2 && entries[0].body.as_ref()==b"second body")
    );
    assert!(
        matches!(world.store.rows.get(&root::Key::Core(core::Key::Notes(notes::Key::Entry { name }))), Some(root::Record::Core(core::Record::Notes(notes::Record::Entry(entry)))) if entry.revision==2 && entry.author==notes::Author::Party { party: OWNER })
    );
}

#[test]
fn another_partys_scope_is_refused_to_runs_and_unknown_to_parties() {
    use core::reads::{Answer, Read, Why};
    use jig_core_world::reads::{Parties, ask as read, latest};

    let mut world = note_world(126, authority::Scopes(7));
    let key = world.call_key(1);
    let scope = notes::Scope::Party { party: OWNER + 1 };
    let before: Vec<_> = world
        .store
        .rows
        .iter()
        .filter(|(key, _)| matches!(key, root::Key::Core(core::Key::Notes(_))))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    action(
        &mut world,
        1,
        ops::Op::Note {
            entry: notes::New {
                name: 0,
                scope: scope.clone(),
                description: b"a preference".as_slice().into(),
                body: Box::new([]),
                references: List::with_capacity(0),
                author: notes::Author::Task { task: key.task, attempt: key.attempt },
            },
            recalled: None,
            headline: None,
            records: Box::new([]),
        },
    );
    assert_eq!(
        world.answers.last().expect("refused write").2,
        core::CallPart::ToolDenied {
            answer: authority::Answer::Refuse,
            findings: Box::new([authority::Finding::Scope { source: authority::Source::Task }]),
        },
    );
    let after: Vec<_> = world
        .store
        .rows
        .iter()
        .filter(|(key, _)| matches!(key, root::Key::Core(core::Key::Notes(_))))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    assert_eq!(after, before, "a refused write leaves the notes store unchanged");
    let before = world.store.rows.clone();
    world.reads = Some(Parties::new(world.store.applied));
    read(&mut world, 1, Read::ScopedNotes { scope, description: None, from: None });
    assert_eq!(latest(&world), &Answer::None(Why::Unknown));
    assert_eq!(world.store.rows, before, "an unknown read leaves the store unchanged");
}

#[test]
fn a_chat_writes_its_own_scope_and_a_party_reads_it() {
    use core::reads::{Answer, PageRow, Read, Why};
    use jig_core_world::reads::{ask as read, latest};
    const PROJECT: u32 = 1;

    let mut world = note_world(125, authority::Scopes(authority::Scopes::GOAL.0 | authority::Scopes::PROJECT.0));
    let key = world.call_key(1);
    let scope = notes::Scope::Goal { project: PROJECT, goal: key.task };
    for (completion, scope, description) in [
        (1, notes::Scope::Project { project: PROJECT }, b"project note".as_slice()),
        (2, scope.clone(), b"chat draft".as_slice()),
    ] {
        world.turn(completion, 0, None, b"write a note");
        action(
            &mut world,
            completion,
            ops::Op::Note {
                entry: notes::New {
                    name: 0,
                    scope,
                    description: description.into(),
                    body: b"# Draft".as_slice().into(),
                    references: List::with_capacity(0),
                    author: notes::Author::Task { task: key.task, attempt: key.attempt },
                },
                recalled: None,
                headline: None,
                records: Box::new([]),
            },
        );
    }
    let core::CallPart::NoteWritten { name, revision: 1, .. } = world.answers.last().expect("written answer").2 else {
        panic!("chat note admitted")
    };
    world.turn(3, 0, None, b"recall the draft");
    world.run_read_at(
        3,
        core::reads::Standing::Itself,
        core::reads::Read::Recall { by: notes::Recall::Name { name }, page: 0 },
    );
    let core::CallPart::NoteRecalled { entries, more: false } = &world.answers.last().expect("chat recall").2 else {
        panic!("chat recalls its own note")
    };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].body.as_ref(), b"# Draft");
    let owner = world.sign_in;
    let reader = jig_core_world::fixtures::second_party(&mut world, b"draft-reader", people::Role::Member);
    world.sign_in = Some(reader);
    let query = Read::ScopedNotes { scope: scope.clone(), description: None, from: None };
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    read(&mut world, 1, query.clone());
    let Answer::Page(page) = latest(&world) else { panic!("notes page") };
    let [PageRow::Note(note)] = page.rows.as_slice() else { panic!("one chat note") };
    assert_eq!(note.number, name);
    assert_eq!(note.body.bytes.as_ref(), b"# Draft");
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::people_input(
        people::Event::Roles {
            project: PROJECT,
            holdings: Box::new([people::Holding { person: OWNER, role: people::Role::Owner }]),
        },
    )));
    read(&mut world, 2, query);
    assert_eq!(latest(&world), &Answer::None(Why::Unknown));
    world.sign_in = owner;
    world.end(
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"draft written".as_slice().into() },
            cancel_delegates: false,
        },
        0,
    );
    world.say(43);
    let assignment = world.assigned.as_ref().expect("chat next run");
    assert_eq!(assignment.task, key.task);
    assert_ne!(assignment.attempt, key.attempt);
    let index = assignment
        .brief
        .iter()
        .find_map(|section| match section {
            jig_domain_brief::GatherPlaced::Core { kind: jig_domain_brief::Core::NotesIndex, text } => Some(text),
            _ => None,
        })
        .expect("notes index");
    assert_eq!(index.as_ref(), format!("{name} r1: chat draft\n[more: 1]\n").as_bytes());
}

#[test]
fn a_persons_whole_words_reach_a_running_run_and_retire_only_with_its_committed_read() {
    let mut world = World::new(Setup { seed: 122, ..Setup::default() });
    let message = world.say(42);
    let inbound = world.inbound.last().expect("running run received words");
    assert_eq!(inbound.number, message);
    assert_eq!(inbound.words.as_ref(), [42]);
    assert!(matches!(inbound.kind, tasks::MessageKind::Words));
    let task = world.call_key(1).task;
    assert!(
        matches!(world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)))), Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) if row.inbox.iter().any(|word| word.number==message))
    );
    world.turn(1, 1, Some(message), b"read the person's complete words");
    assert!(
        matches!(world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)))), Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) if row.inbox.is_empty())
    );
    assert!(world.store.rows.values().any(|row| matches!(row, root::Record::Core(core::Record::Core(core::CoreRecord::Turn(turn))) if turn.read==Some(message))));
}

fn report_observation(world: &mut World, number: u16, resource: connector::Path, state: u64) {
    let fact = connector::Fact { state: Some(state), observed: world.wall_time(), pending: false };
    world.send_all(vec![
        root::Event::Connector {
            number,
            event: connector::Event::System(connector::SystemEvent::Fact {
                resource: resource.clone(),
                fact,
                origin: connector::Origin::Other,
            }),
        },
        root::Event::Connector { number, event: connector::Event::System(connector::SystemEvent::Drift { resource }) },
    ]);
}

#[test]
fn a_judges_observed_facts_may_change_after_a_verdict_but_new_effects_use_the_new_facts() {
    let mut world = World::new(Setup { seed: 123, requirement: true, ..Setup::default() });
    world.call(1, 8000);
    world.observed(13);
    world.hold_writes = true;
    world.call(1, 8001);
    assert_eq!(world.pending_writes.len(), 1);
    let committed = world.store.applied;
    world.systems[1].other_hand(&jig_test_connector_kit::path(1, 1), 14);
    report_observation(&mut world, 2, jig_test_connector_kit::path(1, 1), 14);
    assert_eq!(world.store.applied, committed, "a new observation does not rewrite the committed entry");
    world.release_writes();
    assert_eq!(world.systems[0].observed().iter().filter(|entry| entry.applied).count(), 1);
    world.call(2, 8002);
    assert!(matches!(
        world.answers.last(),
        Some((_, _, core::CallPart::EffectDenied { answer: authority::Answer::Refuse, .. }))
    ));
    assert_eq!(world.systems[0].observed().iter().filter(|entry| entry.applied).count(), 1);
    assert_eq!(world.spent(), 3);
}

fn exhausted_delegate(seed: u64) -> (World, (u64, u64), u64) {
    let (configuration, mut limits) = jig_core_world::faults::plan_fixture(seed);
    limits.engine.people.words = 128;
    limits.engine.tasks.message_bytes = 128;
    jig_core_world::peers::journal(&mut limits);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    let parent = world.assignments[0];
    let mut child = member(&world, tasks::Executor::Agent { charter: 1 }, b"retry this delegate");
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let child = delegate(&mut world, parent, 1, child);
    for index in 0..2 {
        let run = running(&world, child);
        world.send(root::Event::Answer {
            read: None,
            refused: Box::new([]),
            channel: Token::new(7),
            task: run.0,
            attempt: run.1,
            cumulative: 0,
            end: tasks::End::Failed(tasks::Class::Run),
        });
        if index == 0 {
            world.advance(skein_lib::Duration::from_secs(2));
            assert!(running(&world, child).1 > run.1);
        }
    }
    assert!(matches!(world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(child)))),
        Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))))
            if matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Run), .. })));
    (world, parent, child)
}

fn passed_up_delegate(seed: u64) -> (World, (u64, u64), u64, u64) {
    let (mut world, parent, child) = exhausted_delegate(seed);
    let revision = match world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(child)))) {
        Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) => match row.escalation {
            tasks::Escalation::Waiting { revision, .. } => revision,
            tasks::Escalation::Unheld { .. }
            | tasks::Escalation::Routing { .. }
            | tasks::Escalation::Rejected { .. } => panic!("escalation not routed"),
        },
        row => panic!("held child missing: {row:?}"),
    };
    world.send(world.run_act(
        core::CallKey { task: parent.0, attempt: parent.1, completion: 2, position: 0 },
        ReplyTo::new(Token::new(9300)),
        ops::Op::DecideEscalation { task: child, revision, decision: ops::party::EscalationDecision::Pass },
        None,
    ));
    let revision = match world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(child)))) {
        Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) => match row.escalation {
            tasks::Escalation::Waiting { revision, holder: tasks::EscalationHolder::Person(_), .. } => revision,
            ref escalation @ (tasks::Escalation::Unheld { .. }
            | tasks::Escalation::Routing { .. }
            | tasks::Escalation::Waiting { .. }
            | tasks::Escalation::Rejected { .. }) => panic!("not passed to a person: {escalation:?}"),
        },
        row => panic!("held child missing: {row:?}"),
    };
    (world, parent, child, revision)
}

#[test]
fn an_exhausted_delegate_escalates_to_a_person_who_releases_it_to_finish() {
    let (mut world, parent, child, revision) = passed_up_delegate(128);
    ask(
        &mut world,
        44,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::DecideEscalation {
                task: child,
                revision,
                decision: people::EscalationDecision::Release,
            },
        ),
    );
    assert!(
        world
            .people_answers
            .iter()
            .any(|reply| matches!(reply, people::Reply::Outcome(people::Outcome::EscalationDecided { .. })))
    );
    let released = running(&world, child);
    finish(&mut world, released, b"delegate recovered");
    finish(&mut world, parent, b"parent done");
    crate::parking::close(&mut world, parent, 59);
    for task in [child, parent.0] {
        assert!(world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))));
    }
}

const LEAVE_REASON: &[u8] =
    b"design-listed: docs/design/formats.md is not named in docs/INDEX.txt, the project's list of designs";

#[test]
fn a_persons_leave_reason_reaches_the_goal_that_passed_up_the_escalation() {
    let (mut world, parent, child, revision) = passed_up_delegate(341);
    let decide = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::DecideEscalation {
            task: child,
            revision,
            decision: people::EscalationDecision::Reject { reason: LEAVE_REASON.into() },
        },
    );
    world.store.fault(jig_core_world::Fault::Hold { commits: 1 });
    ask(&mut world, 44, decide.clone());
    assert!(
        !world.inbound.iter().any(|word| word.words.as_ref() == LEAVE_REASON),
        "leave words wait for the decision's commit"
    );
    world.release_commits();
    assert_leave_commit(&world, child);
    assert!(
        world.people_answers.iter().any(|reply| matches!(
            reply,
            people::Reply::Outcome(people::Outcome::EscalationDecided {
                choice: people::EscalationChoice::Rejected,
                ..
            })
        )),
        "{:?}",
        world.people_answers
    );
    assert_leave_delivered(&world, parent.0, child);
    assert!(
        world.inbound.iter().any(|word| word.words.as_ref() == LEAVE_REASON),
        "the goal's live run hears the person's exact leave reason"
    );
    ask(&mut world, 44, decide.clone());
    ask(&mut world, 45, decide.clone());
    assert_leave_delivered(&world, parent.0, child);
    world.restart_with(jig_core_world::faults::plan_fixture(341).0);
    ask(&mut world, 44, decide.clone());
    ask(&mut world, 46, decide);
    assert_leave_delivered(&world, parent.0, child);
}

fn assert_leave_commit(world: &World, child: u64) {
    let commit = world
        .commits
        .iter()
        .find(|writes| {
            writes.iter().any(|write| {
                matches!(write,
        root::Write::Save(root::Record::Core(core::Record::Core(core::CoreRecord::EscalationDecision(row))))
            if row.task == child && matches!(row.decision, people::EscalationDecision::Reject { .. }))
            })
        })
        .expect("decision archived");
    assert!(
        commit.iter().any(|write| matches!(write,
        root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))))
            if row.inbox.iter().any(|word| word.words.as_ref() == LEAVE_REASON))),
        "the notification commits with the decision"
    );
    assert!(
        commit.iter().any(|write| matches!(write,
        root::Write::Save(root::Record::Core(core::Record::People(people::Stored::Answer { key, .. })))
            if key.key == [44; 16])),
        "the keyed answer commits with the notification"
    );
}

fn assert_leave_delivered(world: &World, parent: u64, child: u64) {
    let delegate = live_row(world, child);
    assert!(matches!(delegate.phase, tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Run), .. }));
    assert!(
        matches!(&delegate.escalation, tasks::Escalation::Rejected { reason, .. }
        if reason.as_ref() == LEAVE_REASON),
        "the escalation leaves the person's inbox"
    );
    let words: Vec<_> =
        live_row(world, parent).inbox.iter().filter(|word| word.words.as_ref() == LEAVE_REASON).collect();
    assert_eq!(words.len(), 1, "the coordinating goal receives exactly one leave reason");
    assert_eq!(words[0].from, tasks::Party::Person(OWNER));
}

fn pool_size(world: &mut World, slots: u32) {
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::System(connector::SystemEvent::Pool {
            path: jig_test_connector_kit::path(1, 2),
            slots,
            lost: Box::new([]),
        }),
    });
}

#[test]
fn two_tasks_waiting_for_the_last_pool_slot_take_it_one_at_a_time() {
    let mut world = plan_world(129);
    configure_resources(&mut world);
    pool_size(&mut world, 1);
    let parent = world.assignments[0];
    let mut children = Vec::new();
    for completion in 1..=3 {
        let spec = resource_member(&world, 2, b"pool work");
        children.push(delegate(&mut world, parent, completion, spec));
    }
    assert_eq!(world.assignments.len(), 2, "one pool holder and the parent");
    for (index, child) in children.iter().enumerate() {
        let run = running(&world, *child);
        assert_eq!(world.assignments.len(), index + 2);
        finish(&mut world, run, b"pool slot released");
    }
    finish(&mut world, parent, b"all pool work done");
}

#[test]
fn a_shrinking_pool_keeps_its_holders_and_the_waiter_waits_until_it_drains() {
    let mut world = plan_world(130);
    configure_resources(&mut world);
    pool_size(&mut world, 2);
    let parent = world.assignments[0];
    let mut children = Vec::new();
    for completion in 1..=3 {
        let spec = resource_member(&world, 2, b"pool work");
        children.push(delegate(&mut world, parent, completion, spec));
    }
    assert_eq!(world.assignments.len(), 3);
    pool_size(&mut world, 1);
    let first = running(&world, children[0]);
    finish(&mut world, first, b"first done");
    assert_eq!(world.assignments.len(), 3, "the second holder still occupies the sole remaining slot");
    let second = running(&world, children[1]);
    finish(&mut world, second, b"second done");
    assert_eq!(world.assignments.len(), 4);
    let third = running(&world, children[2]);
    finish(&mut world, third, b"waiter done");
    finish(&mut world, parent, b"pool drained");
}

#[test]
fn a_run_hands_a_resource_to_a_procedure_while_retaining_its_writer_slot() {
    let mut world = plan_world(131);
    configure_resources(&mut world);
    let parent = world.assignments[0];
    let mut holder = resource_member(&world, 1, b"hold the write resource");
    holder.authority.budget.spend = 20;
    holder.authority.delegation =
        tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Procedure(1)]), tasks: 1, depth: 1 };
    let holder = delegate(&mut world, parent, 1, holder);
    let holder_run = running(&world, holder);
    let mut procedure = resource_member(&world, 1, b"carry out the write");
    procedure.executor = tasks::Executor::Procedure { connector: FIRST_CONNECTOR, code: 1 };
    procedure.authority.budget.spend = 5;
    let procedure = delegate(&mut world, holder_run, 1, procedure);
    let row = |task| match world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)))) {
        Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) => row,
        row => panic!("live task missing: {row:?}"),
    };
    assert!(row(holder).holdings.is_empty(), "the task hold was handed to the procedure");
    assert!(row(procedure).holds_taken);
    assert!(world.store.rows.values().any(|row| matches!(row,
        root::Record::Core(core::Record::Tasks(tasks::Stored::Writer(slot)))
            if slot.writer == tasks::Writer::Run { task: holder, attempt: holder_run.1 })));
    assert!(world.systems[0].observed().is_empty(), "the procedure's effect waits for the writer");
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: holder,
        attempt: holder_run.1,
        cumulative: 0,
        end: tasks::End::Parked,
    });
    world.advance(skein_lib::Duration::from_secs(2));
    assert_eq!(world.systems[0].observed().iter().filter(|row| row.applied).count(), 1);
    assert!(world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(procedure)))));
    let holder_run = running(&world, holder);
    finish(&mut world, holder_run, b"handoff done");
    finish(&mut world, parent, b"parent done");
}

#[test]
fn a_lost_writer_is_read_afresh_only_after_its_loss_is_committed() {
    let mut world = plan_world(132);
    configure_resources(&mut world);
    let parent = world.assignments[0];
    let spec = resource_member(&world, 1, b"writer that disappears");
    let child = delegate(&mut world, parent, 1, spec);
    let run = running(&world, child);
    let reads = world.systems[0].reads().len();
    world.store.fault(jig_core_world::Fault::Hold { commits: 1 });
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(Token::new(7)),
        jig_domain_core::engine::host::In::Lost,
    )));
    world.advance(skein_lib::Duration::from_secs(6));
    assert_eq!(world.systems[0].reads().len(), reads, "fresh reads wait for the loss commit's completion");
    world.release_commits();
    world.advance(skein_lib::Duration::from_secs(1));
    assert_eq!(world.systems[0].reads().len(), reads + 1);
    assert!(!world.store.rows.values().any(|row| matches!(row,
        root::Record::Core(core::Record::Tasks(tasks::Stored::Writer(slot)))
            if slot.writer == tasks::Writer::Run { task: child, attempt: run.1 })));
}

#[test]
fn a_procedures_effect_writer_survives_a_cold_restart_and_frees_after_settlement() {
    let mut world = plan_world(133);
    configure_resources(&mut world);
    let parent = world.assignments[0];
    let mut procedure = resource_member(&world, 1, b"durable write flight");
    procedure.executor = tasks::Executor::Procedure { connector: FIRST_CONNECTOR, code: 1 };
    procedure.authority.budget.spend = 5;
    world.hold_writes = true;
    let procedure = delegate(&mut world, parent, 1, procedure);
    assert_eq!(world.pending_writes.len(), 1);
    assert!(world.store.rows.values().any(|row| matches!(row,
        root::Record::Core(core::Record::Tasks(tasks::Stored::Writer(slot)))
            if matches!(slot.writer, tasks::Writer::Effect { .. }))));
    world.restart_with(jig_core_world::faults::plan_fixture(133).0);
    world.release_writes();
    assert!(world.domain.ready(), "restart trace: {:#?}", world.trace.iter().rev().take(16).collect::<Vec<_>>());
    world.advance(skein_lib::Duration::from_secs(2));
    world.send(root::Event::ConnectorTimer { number: FIRST_CONNECTOR });
    assert_eq!(world.systems[0].observed().iter().filter(|row| row.applied).count(), 1);
    assert!(!world.store.rows.values().any(|row| matches!(row,
        root::Record::Core(core::Record::Tasks(tasks::Stored::Writer(slot)))
            if matches!(slot.writer, tasks::Writer::Effect { .. }))));
    assert!(world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(procedure)))));
}

#[test]
fn an_exclusive_resource_that_refuses_waiting_refuses_the_second_batch() {
    let seed = 151;
    let (mut configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    configuration.first.resources[0].hold = connector::Hold::Exclusive { mode: connector::HoldMode::Refuse };
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    // The kind default waits: the individual connector report must override it.
    configure_resources(&mut world);
    let parent = world.assignments[0];
    let child = resource_member(&world, 1, b"first holder");
    let first = delegate(&mut world, parent, 1, child);
    let before = world.assignments.len();
    let child = resource_member(&world, 1, b"second holder");
    world.send(world.run_act(
        core::CallKey { task: parent.0, attempt: parent.1, completion: 2, position: 0 },
        ReplyTo::new(Token::new(9152)),
        ops::Op::Create { batch: ops::Batch::Tasks(Box::new([child])) },
        None,
    ));
    assert_eq!(world.assignments.len(), before);
    assert!(matches!(
        world.answers.last().expect("second batch answer").2,
        core::CallPart::DelegationRefused(ref problem) if problem.why == tasks::Refusal::HoldTaken && problem.blocked_by.as_deref() == Some(&[first])
    ));
    let run = running(&world, first);
    finish(&mut world, run, b"first done");
    finish(&mut world, parent, b"exclusive work done");
}

#[test]
fn a_batch_waits_without_creating_a_task_or_reserving_funding_until_its_resource_is_reported() {
    let mut world = plan_world(152);
    let parent = world.assignments[0];
    let resource = jig_test_connector_kit::path(1, 1);
    let before = match world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(parent.0)))) {
        Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) => row.numbers,
        row => panic!("parent row: {row:?}"),
    };
    let member = resource_member(&world, 1, b"wait for its report");
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply: Some(ReplyTo::new(Token::new(u64::MAX - 3))),
            creator: tasks::Party::Task(parent.0),
            batch: Box::new([tasks::New {
                wake_mark: false,
                recipe: None,
                recipes: None,
                symbols: Box::new([]),
                charter: None,
                cadence: None,
                charter_scope: tasks::CharterScope::Project,
                deadline: jig_domain_tasks::Deadline::Named,
                label: 0,
                flags: jig_domain_tasks::Flags::PLAIN,
                number: 100,
                project: 1,
                executor: member.executor,
                llm: None,
                spec: member.spec,
                contract: member.contract,
                numbers: tasks::Numbers { budget: 10, spent: 0, spent_below: 0, reserved: 0 },
                authority: member.authority,
                funder: tasks::Funder::Task(parent.0),
                dependencies: Box::new([]),
                holdings: Box::new([tasks::Holding::Write {
                    resource: tasks::Name { connector: FIRST_CONNECTOR, path: resource.segments().into() },
                    kind: 1,
                    idle_bound: None,
                }]),
                wake: tasks::WakePolicy::DEFAULT,
                recurring: None,
                tracked: None,
            }]),
        }),
    )));
    let key = root::Key::Core(core::Key::Tasks(tasks::Key::Live(100)));
    assert!(!world.store.rows.contains_key(&key));
    assert_eq!(world.assignments.len(), 1);
    let row = world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(parent.0)))).expect("parent row");
    assert!(matches!(row, root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) if row.numbers == before));
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::Adopt { project: 1, resource: resource.clone(), role: connector::ResourceRole::Owned },
    });
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::Names { task: 100, project: 1, resources: Box::new([resource]) },
    });
    assert!(world.store.rows.contains_key(&key), "a connector report resumes the whole batch");
    assert_eq!(world.assignments.len(), 2);
    let run = running(&world, 100);
    finish(&mut world, run, b"reported work done");
    finish(&mut world, parent, b"done");
}

#[test]
fn re_adopting_a_resource_as_context_refuses_the_existing_tasks_next_effect() {
    let mut world = World::new(Setup { seed: 153, ..Setup::default() });
    let resource = jig_test_connector_kit::path(1, 1);
    let task = world.call_key(1).task;
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::Adopt { project: 1, resource: resource.clone(), role: connector::ResourceRole::Owned },
    });
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::Names { task, project: 1, resources: Box::new([resource.clone()]) },
    });
    world.send(root::Event::connector_up(
        FIRST_CONNECTOR,
        jig::Up::Resources(jig::resources::Up::Resource {
            project: 2,
            name: tasks::Name { connector: FIRST_CONNECTOR, path: resource.segments().into() },
            role: core::effects::connector::ResourceRole::Context,
            hold: core::effects::connector::HoldKind::Exclusive { wait: true },
        }),
    ));
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::Adopt {
            project: 1,
            resource: resource.clone(),
            role: connector::ResourceRole::Participating,
        },
    });
    world.call(1, 8153);
    assert_eq!(world.systems[0].observed().iter().filter(|entry| entry.applied).count(), 1);
    let spent = world.spent();
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::Adopt { project: 1, resource, role: connector::ResourceRole::Context },
    });
    let mut context_effect = World::effect();
    context_effect.purpose = 21;
    world.send(root::Event::EffectCall {
        to: ReplyTo::new(Token::new(8155)),
        key: world.call_key(2),
        number: 1,
        effect: context_effect,
        deadline: skein_lib::Wall::from_nanos(1_000_000_000),
        proposal: None,
    });
    assert!(matches!(world.answers.last(), Some((_, _, core::CallPart::EffectDenied {
        answer: authority::Answer::Refuse, findings,
    })) if findings.contains(&authority::Finding::ResourceAccess)));
    assert_eq!(world.systems[0].observed().iter().filter(|entry| entry.applied).count(), 1);
    assert_eq!(world.spent(), spent);
}

#[test]
fn a_resource_becoming_unavailable_holds_its_waiter_and_refuses_a_new_hold() {
    let mut world = plan_world(154);
    configure_resources(&mut world);
    let parent = world.assignments[0];
    let spec = resource_member(&world, 1, b"hold the resource");
    let first = delegate(&mut world, parent, 1, spec);
    let spec = resource_member(&world, 1, b"wait for the resource");
    let waiting = delegate(&mut world, parent, 2, spec);
    assert_eq!(world.assignments.len(), 2);
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::System(connector::SystemEvent::Unavailable {
            project: 1,
            resource: jig_test_connector_kit::path(1, 1),
        }),
    });
    for task in [first, waiting] {
        assert!(matches!(world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)))),
            Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))))
                if matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::ResourceUnavailable, .. })));
    }
    assert_eq!(world.assignments.len(), 2, "an unavailable waiter is not assigned");
    let spec = resource_member(&world, 1, b"new hold on unavailable resource");
    world.send(world.run_act(
        core::CallKey { task: parent.0, attempt: parent.1, completion: 3, position: 0 },
        ReplyTo::new(Token::new(9155)),
        ops::Op::Create { batch: ops::Batch::Tasks(Box::new([spec])) },
        None,
    ));
    assert!(matches!(world.answers.last().expect("unavailable batch answer").2,
        core::CallPart::DelegationRefused(ref problem) if problem.why == tasks::Refusal::ResourceUnavailable));
}

#[test]
fn re_adopting_a_running_workspace_as_context_stops_its_writer() {
    let mut world = plan_world(155);
    configure_resources(&mut world);
    let parent = world.assignments[0];
    let spec = resource_member(&world, 1, b"write this resource");
    let child = delegate(&mut world, parent, 1, spec);
    assert_eq!(world.assignments.len(), 2);
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::Adopt {
            project: 1,
            resource: jig_test_connector_kit::path(1, 1),
            role: connector::ResourceRole::Context,
        },
    });
    assert!(matches!(world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(child)))),
        Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))))
            if matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::ResourceAccess, .. })));
    assert_eq!(world.assignments.len(), 2);
}

#[test]
fn a_context_adoption_still_refuses_effects_after_a_cold_restart() {
    let mut world = World::new(Setup { seed: 156, ..Setup::default() });
    world.send(root::Event::Connector {
        number: FIRST_CONNECTOR,
        event: connector::Event::Adopt {
            project: 1,
            resource: jig_test_connector_kit::path(1, 1),
            role: connector::ResourceRole::Context,
        },
    });
    world.restart_with(fixture(156, false).0);
    world.call(1, 8156);
    assert!(matches!(world.answers.last(), Some((_, _, core::CallPart::EffectDenied {
        answer: authority::Answer::Refuse, findings,
    })) if findings.contains(&authority::Finding::ResourceAccess)));
    assert_eq!((world.systems[0].observed()).len(), 0);
}

pub(crate) fn amendment(words: &[u8]) -> people::Amendment {
    people::Amendment {
        spec: Some(people::Spec { asks: false, words: words.into(), parameters: Box::new([]), inputs: Box::new([]) }),
        ..jig_test_profile::fixtures::person_unchanged(b"new evidence")
    }
}

#[test]
fn a_release_naming_an_old_hold_is_refused_as_moved_saying_what_holds_it_now() {
    let mut world = World::new(Setup { seed: 150, ..Setup::default() });
    let task = world.call_key(1).task;
    ask(
        &mut world,
        50,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Stop { task, reason: Box::from(b"Parking the task".as_slice()) },
        ),
    );
    let revision = live_row(&world, task).revisions.hold;
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Resources(jig_domain_contract::resources::Up::Hold {
            fence: None,
            task,
            why: tasks::Hold::Budget,
            source: None,
        }),
    )));
    ask(
        &mut world,
        51,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task, revision, again: None },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Moved {
            now: people::Moved::Hold { revision: revision + 1, reason: people::HoldReason::Budget }
        })))
    );
    assert!(matches!(live_row(&world, task).phase, tasks::Phase::Held { why: tasks::Hold::Budget, .. }));
    let refusal = world.people_answers.last().cloned();
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Resources(jig_domain_contract::resources::Up::Hold {
            fence: None,
            task,
            why: tasks::Hold::Deadline,
            source: None,
        }),
    )));
    ask(
        &mut world,
        51,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task, revision, again: None },
        ),
    );
    assert_eq!(world.people_answers.last().cloned(), refusal, "replay retains the refused decision's facts");
}

#[test]
fn a_release_after_a_pass_up_keeps_the_hold_revision_and_uses_the_partys_tree() {
    let mut world = World::new(Setup { seed: 151, ..Setup::default() });
    let task = world.call_key(1).task;
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Resources(jig_domain_contract::resources::Up::Hold {
            fence: None,
            task,
            why: tasks::Hold::Stalled,
            source: None,
        }),
    )));
    world.end(tasks::End::Parked, 0);
    let revision = live_row(&world, task).revisions.hold;
    ask(
        &mut world,
        53,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::DecideEscalation {
                task,
                revision,
                decision: people::EscalationDecision::Pass,
            },
        ),
    );
    assert!(matches!(
        world.people_answers.last(),
        Some(people::Reply::Outcome(people::Outcome::EscalationDecided {
            choice: people::EscalationChoice::Passed,
            ..
        }))
    ));
    assert_eq!(live_row(&world, task).revisions.hold, revision);
    ask(
        &mut world,
        54,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task, revision, again: None },
        ),
    );
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::Released { task })));
    assert!(!matches!(live_row(&world, task).phase, tasks::Phase::Held { .. }));
}

#[test]
fn an_owner_funds_only_the_increase_that_the_task_document_offered_as_made() {
    use crate::amendment_funding as funding;
    use jig_client_domain::contract as c;
    let mut world = World::new(Setup { seed: 8290, ..Setup::default() });
    let task = world.call_key(1).task;
    assert_eq!(live_row(&world, task).funder, tasks::Funder::Pool { project: 1, person: 1, period: 1 });
    let doc = funding::document(&mut world, task);
    let mut before = doc.authority.whole().expect("whole task authority");
    before.spend = 100;
    funding::request(&mut world, task, &before, 99);
    ask(
        &mut world,
        100,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::SetPool { person: 1, budget: 130 },
        ),
    );
    let doc = funding::document(&mut world, task);
    let mut after = doc.authority.whole().expect("whole task authority");
    assert_eq!(after.spend, 100);
    after.spend = 120;
    assert_eq!(funding::offer(&doc, &funding::change(after.clone())), c::Admission::Allowed);
    funding::request(&mut world, task, &after, 101);
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Amended { task, released: false }))
    );
    assert_eq!(live_row(&world, task).numbers.budget, 120);
}

#[test]
fn amending_offers_and_direct_requests_agree_at_funding_seeds() {
    for seed in [0, 1] {
        crate::amendment_funding::sweep(seed);
    }
}

#[test]
fn an_amendment_and_a_release_are_one_decision() {
    let (configuration, limits) = amendment_world_fixture(152);
    let mut world = World::new(Setup { seed: 152, configuration: Some(configuration), limits, ..Setup::default() });
    let task = world.call_key(1).task;
    ask(
        &mut world,
        54,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Stop { task, reason: Box::from(b"Parking the task".as_slice()) },
        ),
    );
    world.end(tasks::End::Parked, 0);
    let hold = live_row(&world, task).revisions.hold;
    let revision = live_row(&world, task).revisions.spec;
    let answers = world.people_answers.len();
    world.store.fault(jig_core_world::Fault::Hold { commits: 1 });
    ask(
        &mut world,
        55,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Amend {
                task,
                revision,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(amendment(b"first change")),
                    release: Some(hold),
                },
            },
        ),
    );
    assert_eq!(world.people_answers.len(), answers, "the combined outcome waits for durability");
    world.release_commits();
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Amended { task, released: true }))
    );
    assert!(!matches!(live_row(&world, task).phase, tasks::Phase::Held { .. }));
    ask(
        &mut world,
        56,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Amend {
                task,
                revision,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(amendment(b"stale change")),
                    release: None,
                },
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Moved {
            now: people::Moved::Spec { revision: revision + 1 }
        })))
    );
    assert_eq!(live_row(&world, task).spec.words.as_ref(), b"first change");
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Resources(jig_domain_contract::resources::Up::Hold {
            fence: None,
            task,
            why: tasks::Hold::Budget,
            source: None,
        }),
    )));
    let now = live_row(&world, task).revisions.hold;
    ask(
        &mut world,
        79,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Amend {
                task,
                revision: revision + 1,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(amendment(b"must not land")),
                    release: Some(hold),
                },
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Moved {
            now: people::Moved::Hold { revision: now, reason: people::HoldReason::Budget }
        })))
    );
    assert_eq!(live_row(&world, task).spec.words.as_ref(), b"first change");
    world.end(tasks::End::Parked, 0);
    a_widening_amendment_with_release_is_proposed_and_released_on_acceptance(&mut world, 152);
}

#[test]
fn a_party_deciding_a_cancelled_task_hears_who_cancelled_it_and_when() {
    let mut world = World::new(Setup { seed: 154, ..Setup::default() });
    let task = world.call_key(1).task;
    let person = match live_row(&world, task).requester {
        tasks::Party::Person(person) => person,
        tasks::Party::Task(_) | tasks::Party::Deployment { .. } => panic!("person's chat"),
    };
    ask(
        &mut world,
        58,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel { task, reason: b"finished".as_slice().into(), grace: None },
        ),
    );
    let tasks::Phase::Closing(tasks::Closing { ending: tasks::Ending::Cancelled { at, .. }, .. }) =
        &live_row(&world, task).phase
    else {
        panic!("durable cancellation is closing")
    };
    let at = *at;
    assert!(at > skein_lib::Wall::EPOCH, "cancellation uses the advanced world clock");
    ask(
        &mut world,
        59,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task, revision: 0, again: None },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Ended {
            how: people::Ending::Cancelled { by: people::Party::Person(person), at },
        })))
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the same story checks admission, effects and replay through the scoped acts"
)]
fn a_person_answering_a_person_task_whose_inputs_changed_is_refused_as_moved() {
    let (configuration, limits) = person_world_fixture(160);
    let mut world = World::new(Setup { seed: 160, configuration: Some(configuration), limits, ..Setup::default() });
    let parent = world.assignments[0];
    let mut input = member(&world, tasks::Executor::Agent { charter: 1 }, b"input report");
    input.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let input = delegate(&mut world, parent, 1, input);
    let input_run = running(&world, input);
    let mut choice = member(&world, tasks::Executor::Person(tasks::PersonAddress::Role(0)), b"answer with the input");
    choice.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    choice.dependencies = Box::new([core::Dependency::Existing(input)]);
    let choice = delegate(&mut world, parent, 2, choice);
    let revision = live_row(&world, choice).revisions.person;
    assert_eq!(live_row(&world, choice).person_wait(), None);
    finish(&mut world, input_run, b"input arrived");
    let waiting = live_row(&world, choice).person_wait().expect("dependency completion starts the person wait");
    assert_eq!(waiting.stall, limits.engine.tasks.person_stall);
    world.advance(skein_lib::Duration::from_secs(2));
    let notice =
        live_row(&world, choice).person_wait().expect("retained wait").notice.expect("root numbers stall news");
    let news =
        live_row(&world, parent.0).inbox.iter().find(|word| word.number == notice.message).expect("committed news");
    assert_eq!(news.kind, tasks::MessageKind::PersonStalled { task: choice });
    assert_eq!(news.from, tasks::Party::Task(choice));
    assert_eq!(news.at, notice.at);
    let now = live_row(&world, choice).revisions.person;
    assert_eq!(now, revision + 1);
    ask(
        &mut world,
        62,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::AnswerPerson {
                task: choice,
                revision,
                result: people::PersonResult::Report { words: b"old observation".as_slice().into() },
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Moved {
            now: people::Moved::Person { revision: now },
        })))
    );
    assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(choice)))));
    let first_sign_in = world.sign_in.expect("first party signed in");
    let first_person = match live_row(&world, parent.0).requester {
        tasks::Party::Person(person) => person,
        tasks::Party::Task(_) | tasks::Party::Deployment { .. } => panic!("person's chat"),
    };
    world.send(signin(Token::new(6100), 0, &8_u64.to_be_bytes(), b"second", b"second holder"));
    let second_sign_in = world.sign_in.expect("second party signed in");
    let Some(people::Reply::SignedIn { person: second_person, .. }) = world.people_answers.last().cloned() else {
        panic!("second sign-in")
    };
    world.sign_in = Some(first_sign_in);
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::people_input(
        people::Event::Roles {
            project: 1,
            holdings: Box::new([
                people::Holding { person: first_person, role: people::Role::Owner },
                people::Holding { person: second_person, role: people::Role::Owner },
            ]),
        },
    )));
    ask(
        &mut world,
        63,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::TakePerson { task: choice },
        ),
    );
    ask_as(
        &mut world,
        second_sign_in,
        65,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::TakePerson { task: choice },
        ),
    );
    let taken = people::Reply::Outcome(people::Outcome::refused(people::Refusal::Taken { by: first_person }));
    assert_eq!(world.people_answers.last(), Some(&taken));
    let answer = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::AnswerPerson {
            task: choice,
            revision: now,
            result: people::PersonResult::Report { words: b"current observation".as_slice().into() },
        },
    );
    ask_as(&mut world, second_sign_in, 66, answer.clone());
    assert_eq!(world.people_answers.last(), Some(&taken));
    assert_eq!(live_row(&world, choice).taken_by(), Some(first_person));
    ask(
        &mut world,
        67,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::HandBackPerson { task: choice },
        ),
    );
    assert_eq!(live_row(&world, choice).taken_by(), None);
    let waiting = live_row(&world, choice).person_wait();
    world.restart_with(person_world_fixture(160).0);
    assert_eq!(
        live_row(&world, choice).person_wait(),
        waiting,
        "handoff and restart preserve the same wait and notice"
    );
    ask_as(
        &mut world,
        second_sign_in,
        68,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::TakePerson { task: choice },
        ),
    );
    ask(&mut world, 69, answer.clone());
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Taken { by: second_person })))
    );
    ask_as(&mut world, second_sign_in, 70, answer.clone());
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::PersonAnswered { task: choice }))
    );
    assert!(world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(choice)))));
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row))) =
        &world.store.rows[&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(choice)))]
    else {
        panic!("ended person task")
    };
    let winner = row.person_answer().expect("retained first answer");
    assert_eq!(winner.by, second_person);
    let ended = people::Reply::Outcome(people::Outcome::refused(people::Refusal::Ended {
        how: people::Ending::Decided { by: winner.by, at: winner.at },
    }));
    ask(&mut world, 71, answer.clone());
    assert_eq!(world.people_answers.last(), Some(&ended), "the ended owner row identifies who answered");
    world.restart_with(person_world_fixture(160).0);
    ask(&mut world, 69, answer.clone());
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Taken { by: second_person })))
    );
    ask(&mut world, 72, answer);
    assert_eq!(world.people_answers.last(), Some(&ended), "first answer survives cold restoration");
}

#[path = "../stories/watches.rs"]
mod watches;

fn amendment_world_fixture(seed: u64) -> (root::Config, root::Limits) {
    let (mut configuration, limits) = fixture(seed, false);
    let rules = configuration.core.defaults.rules.clone();
    let mut policy = configuration.core.seed_projects[0].policy.policy.clone();
    policy.roles[0].period_spend = 1000;

    let mut authority_domain =
        authority::Domain::new(rules, limits.engine.authority).expect("bounded amendment policy");
    let mut out = Queue::uncapped();
    authority::step(&mut authority_domain, authority::Event::Policy { project: 1, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    configuration.core.seed_projects[0].policy.policy =
        authority_domain.policy(1).expect("checked seed policy").clone();
    configuration.core.defaults.rules =
        (jig_domain_authority::Domain::new(authority_domain.rules().clone(), *authority_domain.limits())
            .expect("checked rules"))
        .rules()
        .clone();
    (configuration, limits)
}

#[expect(
    clippy::too_many_lines,
    reason = "the same story checks admission, effects and replay through the scoped acts"
)]
fn a_widening_amendment_with_release_is_proposed_and_released_on_acceptance(world: &mut World, seed: u64) {
    let task = world.call_key(1).task;
    let hold = live_row(world, task).revisions.hold;
    let revision = live_row(world, task).revisions.spec;

    let mut change = amendment(b"widened task");
    let mut widened_authority = people::Authority {
        tools: 1023,
        models: None,
        grants: Box::new([people::Grant {
            connector: FIRST_CONNECTOR,
            kind: 5,
            pattern: people::Pattern { segments: Box::new([]), last: people::Last::Open(Box::new([])) },
        }]),
        delegation: people::Delegation {
            kinds: Box::new([people::Executor::Charter(1), people::Executor::Procedure(1)]),
            tasks: 2,
            depth: 2,
        },
        spend: 600,
        deadline: None,
        notes: 0,
        note_resources: Box::new([]),
    };
    change.authority = Some(widened_authority.clone());

    ask(
        world,
        81,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Propose {
                reason: b"widen task".as_slice().into(),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Amend { task, revision, amendment: Box::new(change) },
            },
        ),
    );
    let Some(people::Reply::Outcome(people::Outcome::Proposed { proposal, to: 0 })) =
        world.people_answers.last().cloned()
    else {
        panic!("widening proposed: {:?}", world.people_answers)
    };
    assert_eq!(live_row(world, task).revisions.spec, revision);
    assert!(matches!(live_row(world, task).phase, tasks::Phase::Held { .. }));
    let (restored_configuration, _) = amendment_world_fixture(seed);
    world.restart_with(restored_configuration);
    let proposal_key = root::Key::Core(core::Key::Tasks(tasks::Key::PersonProposal(proposal)));
    let Some(root::Record::Core(core::Record::Tasks(tasks::Stored::PersonProposal(row)))) =
        world.store.rows.get(&proposal_key)
    else {
        panic!("retained party amendment")
    };
    assert_eq!(row.proposer, 1);
    assert!(
        matches!(&row.action, tasks::PersonAction::Amend { task: target, amendment, .. } if *target == task && amendment.release.is_none())
    );

    widened_authority.spend = 1000;
    ask(
        world,
        83,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::ChangePolicy {
                change: people::PolicyChange::Role(people::PolicyRole {
                    number: 0,
                    authority: widened_authority,
                    period_spend: 1000,
                    requests: authority::Requests::ALL.0,
                    decides: authority::Proposals::ALL.0,
                }),
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::PolicyChanged { project: 1 }))
    );
    let answers = world.people_answers.len();
    world.store.fault(jig_core_world::Fault::Hold { commits: 1 });
    ask(
        world,
        82,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Party(1),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: None,
            },
        ),
    );
    assert_eq!(world.people_answers.len(), answers);
    world.release_commits();
    assert!(
        matches!(
            world.people_answers.last(),
            Some(people::Reply::Outcome(people::Outcome::ProposalDecided {
                choice: people::ProposalChoice::Accepted,
                ..
            }))
        ),
        "acceptance: {:?}",
        world.people_answers
    );
    ask(
        world,
        84,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task, revision: hold, again: None },
        ),
    );
    assert_eq!(live_row(world, task).spec.words.as_ref(), b"widened task");
    assert_eq!(live_row(world, task).numbers.budget, 600);
    assert!(!matches!(live_row(world, task).phase, tasks::Phase::Held { .. }));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the same story checks admission, effects and replay through the scoped acts"
)]
fn a_goal_with_a_deadline_is_held_past_it() {
    let (configuration, limits) = amendment_world_fixture(161);
    let mut world = World::new(Setup { seed: 161, configuration: Some(configuration), limits, ..Setup::default() });
    let deadline = skein_lib::Wall::from_nanos(1_000_000_000);
    let proposed_goal = jig_core_world::fixtures::goal(
        &world,
        1,
        b"finish before the deadline".as_slice().into(),
        people::TaskExecutor::Agent { charter: 1 },
        jig_test_profile::fixtures::Goal { budget: 600, deadline: Some(deadline), ..Default::default() },
    );
    ask(&mut world, 90, jig_test_profile::fixtures::propose_goal(proposed_goal));
    let Some(people::Reply::Outcome(people::Outcome::Proposed { proposal, to: 0 })) =
        world.people_answers.last().cloned()
    else {
        panic!("goal proposed: {:?}", world.people_answers)
    };
    let proposal_key = root::Key::Core(core::Key::Tasks(tasks::Key::PersonProposal(proposal)));
    let Some(root::Record::Core(core::Record::Tasks(tasks::Stored::PersonProposal(row)))) =
        world.store.rows.get(&proposal_key)
    else {
        panic!("durable goal proposal")
    };
    let goal = row.batch().first().expect("proposed member").number;
    let proposer = people::Proposer::Party(row.proposer);
    assert_eq!(row.batch().first().expect("proposed member").authority.budget.deadline, Some(deadline));
    world.hold_accounts = true;
    world.restart_with(amendment_world_fixture(161).0);
    let Some(root::Record::Core(core::Record::Tasks(tasks::Stored::PersonProposal(row)))) =
        world.store.rows.get(&proposal_key)
    else {
        panic!("restored goal proposal")
    };
    assert_eq!(row.batch().first().expect("proposed member").authority.budget.deadline, Some(deadline));
    ask(
        &mut world,
        91,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::ChangePolicy {
                change: people::PolicyChange::Role(people::PolicyRole {
                    number: 0,
                    authority: people::Authority {
                        tools: 1023,
                        models: None,
                        grants: Box::new([people::Grant {
                            connector: FIRST_CONNECTOR,
                            kind: 5,
                            pattern: people::Pattern { segments: Box::new([]), last: people::Last::Open(Box::new([])) },
                        }]),
                        delegation: people::Delegation {
                            kinds: Box::new([people::Executor::Charter(1), people::Executor::Procedure(1)]),
                            tasks: 2,
                            depth: 2,
                        },
                        spend: 1000,
                        deadline: None,
                        notes: 0,
                        note_resources: Box::new([]),
                    },
                    period_spend: 1000,
                    requests: authority::Requests::ALL.0,
                    decides: authority::Proposals::ALL.0,
                }),
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::PolicyChanged { project: 1 }))
    );
    ask(
        &mut world,
        92,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer,
                proposal,
                decision: people::ProposalDecision::Accept,
                running: None,
            },
        ),
    );
    assert!(
        matches!(
            world.people_answers.last(),
            Some(people::Reply::Outcome(people::Outcome::ProposalDecided {
                choice: people::ProposalChoice::Accepted,
                ..
            }))
        ),
        "acceptance: {:?}",
        world.people_answers
    );
    assert_eq!(live_row(&world, goal).authority.budget.deadline, Some(deadline));
    world.advance(skein_lib::Duration::from_secs(2));
    world.grant_account(1);
    let chat = world.assignments[0];
    finish(&mut world, chat, b"chat finished");
    assert!(
        matches!(live_row(&world, goal).phase, tasks::Phase::Held { why: tasks::Hold::Deadline, .. }),
        "deadline hold: {:?}",
        live_row(&world, goal).phase
    );
}

#[path = "../stories/offers.rs"]
mod offers;

fn approval_world(seed: u64) -> (World, u64, u64, u64) {
    let (configuration, limits) = person_world_fixture(seed);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    let parent = world.assignments[0];
    let mut approval = member(&world, tasks::Executor::Person(tasks::PersonAddress::Role(0)), b"approve shown state");
    approval.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    approval.contract = tasks::Contract::Approval {
        state: Box::from(&b"state\x00\xff"[..]),
        part: tasks::Part {
            connector: FIRST_CONNECTOR,
            kind: tasks::PartKind::Resource,
            key: tasks::PartKey::Number(45),
        },
    };
    let task = delegate(&mut world, parent, 1, approval);
    ask(
        &mut world,
        81,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::TakePerson { task },
        ),
    );
    let revision = live_row(&world, task).revisions.person;
    (world, parent.0, task, revision)
}

#[test]
fn a_person_approves_the_exact_state_and_its_delegate_result_waits_for_commit() {
    let (mut world, parent, task, revision) = approval_world(451);
    world.people_answers.clear();
    world.store.fault(jig_core_world::Fault::Hold { commits: 1 });
    ask(
        &mut world,
        82,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::AnswerPerson {
                task,
                revision,
                result: people::PersonResult::Approved {
                    state: Box::from(&b"state\x00\xff"[..]),
                    words: Some(Box::from(&b"looks correct"[..])),
                },
            },
        ),
    );
    assert!(world.people_answers.is_empty(), "the reply waits for the approval transaction");
    assert!(
        !world
            .inbound
            .iter()
            .any(|message| matches!(message.kind, tasks::MessageKind::Result(tasks::ResultKind::Approved { .. })))
    );
    let number = world.store.release_held().expect("withheld approval completion");
    world.send(root::Event::Committed { number, fill: 0 });
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::PersonAnswered { task })));
    let message = live_row(&world, parent)
        .inbox
        .iter()
        .find(|message| message.from == tasks::Party::Task(task))
        .expect("delegate result delivered");
    assert_eq!(
        message.kind,
        tasks::MessageKind::Result(tasks::ResultKind::Approved {
            state: Box::from(&b"state\x00\xff"[..]),
            words_present: true
        })
    );
    assert_eq!(message.words.as_ref(), b"looks correct");
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row))) =
        &world.store.rows[&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))]
    else {
        panic!("ended approval owner");
    };
    assert_eq!(
        row.phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Approved {
            state: Box::from(&b"state\x00\xff"[..]),
            words: Some(Box::from(&b"looks correct"[..]))
        }))
    );
    world.restart_with(person_world_fixture(451).0);
    let message = live_row(&world, parent)
        .inbox
        .iter()
        .find(|message| message.from == tasks::Party::Task(task))
        .expect("result survives cold restore");
    assert_eq!(
        message.kind,
        tasks::MessageKind::Result(tasks::ResultKind::Approved {
            state: Box::from(&b"state\x00\xff"[..]),
            words_present: true
        })
    );
    assert_eq!(message.words.as_ref(), b"looks correct");
}

#[test]
fn a_person_approving_a_different_state_or_wrong_revision_is_refused_as_moved() {
    let (mut world, _, task, revision) = approval_world(452);
    for (request, named, state) in
        [(82, revision, b"other state".as_slice()), (83, revision + 1, b"state\x00\xff".as_slice())]
    {
        ask(
            &mut world,
            request,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::AnswerPerson {
                    task,
                    revision: named,
                    result: people::PersonResult::Approved { state: state.into(), words: None },
                },
            ),
        );
        assert_eq!(
            world.people_answers.last(),
            Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Moved {
                now: people::Moved::Person { revision }
            })))
        );
        assert_eq!(live_row(&world, task).person_answer(), None);
        assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))));
    }
    ask(
        &mut world,
        84,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::AnswerPerson {
                task,
                revision,
                result: people::PersonResult::Approved { state: Box::from(&b"state\x00\xff"[..]), words: None },
            },
        ),
    );
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::PersonAnswered { task })));
}

#[test]
fn a_person_declines_an_approval_with_the_existing_cannot_do_result() {
    let (mut world, parent, task, revision) = approval_world(453);
    ask(
        &mut world,
        82,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::AnswerPerson {
                task,
                revision,
                result: people::PersonResult::Failure { reason: Box::from(&b"the shown state is unsuitable"[..]) },
            },
        ),
    );
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::PersonAnswered { task })));
    let message = live_row(&world, parent)
        .inbox
        .iter()
        .find(|message| message.from == tasks::Party::Task(task))
        .expect("declined result delivered");
    assert_eq!(message.kind, tasks::MessageKind::Result(tasks::ResultKind::Failed));
    assert_eq!(message.words.as_ref(), b"the shown state is unsuitable");
}

#[test]
fn approval_delegate_results_preserve_absent_and_explicitly_empty_explanations() {
    for (seed, words, present) in [(454, None, false), (455, Some(Box::<[u8]>::from([])), true)] {
        let (mut world, parent, task, revision) = approval_world(seed);
        ask(
            &mut world,
            82,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::AnswerPerson {
                    task,
                    revision,
                    result: people::PersonResult::Approved { state: Box::from(&b"state\x00\xff"[..]), words },
                },
            ),
        );
        let message = live_row(&world, parent)
            .inbox
            .iter()
            .find(|message| message.from == tasks::Party::Task(task))
            .expect("approval result delivered");
        assert_eq!(
            message.kind,
            tasks::MessageKind::Result(tasks::ResultKind::Approved {
                state: Box::from(&b"state\x00\xff"[..]),
                words_present: present
            })
        );
        assert!(message.words.is_empty());
        assert!(
            world.inbound.iter().any(|delivered| delivered == message),
            "typed result reaches the independent host"
        );
    }
}

#[test]
fn an_approval_reaches_its_asking_procedure_connector_as_the_whole_durable_input() {
    let (mut world, parent) = procedure_world(456, FIRST_CONNECTOR);
    let (step, connector, code, context) = world.procedure_inputs.last().expect("first procedure input");
    assert_eq!(context.task, parent);
    let mut child = member(&world, tasks::Executor::Person(tasks::PersonAddress::Role(0)), b"approve this state");
    child.authority.budget.spend = 5;
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    child.contract = tasks::Contract::Approval {
        state: Box::from(&b"procedure\x00\xff"[..]),
        part: tasks::Part {
            connector: FIRST_CONNECTOR,
            kind: tasks::PartKind::Resource,
            key: tasks::PartKey::Number(45),
        },
    };
    world.send(root::Event::connector_up(
        *connector,
        jig::Up::Procedures(jig::procedures::Up::Step {
            task: parent,
            step: *step,
            code: u32::from(*code),
            decision: core::ProcedureStep {
                card: None,
                ops: Box::new([jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::Tasks(Box::new([child])),
                }]),
                ..core::ProcedureStep::new(core::StepEnd::Wait)
            },
        }),
    ));
    let task = *live_row(&world, parent).delegates.first().expect("person delegate");
    ask(
        &mut world,
        81,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::TakePerson { task },
        ),
    );
    let revision = live_row(&world, task).revisions.person;
    let before = world.procedure_inputs.len();
    world.store.fault(jig_core_world::Fault::Hold { commits: 1 });
    ask(
        &mut world,
        82,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::AnswerPerson {
                task,
                revision,
                result: people::PersonResult::Approved {
                    state: Box::from(&b"procedure\x00\xff"[..]),
                    words: Some(Box::new([])),
                },
            },
        ),
    );
    assert_eq!(world.procedure_inputs.len(), before, "connector cannot receive an unacknowledged commit");
    let number = world.store.release_held().expect("approval transaction held");
    world.send(root::Event::Committed { number, fill: 0 });
    let (_, connector, _, context) = world.procedure_inputs.last().expect("procedure receives approval");
    assert_eq!(*connector, 1);
    assert_eq!(context.task, parent);
    let result =
        context.inbox.iter().find(|message| message.from == tasks::Party::Task(task)).expect("whole result input");
    assert_eq!(
        result.kind,
        tasks::MessageKind::Result(tasks::ResultKind::Approved {
            state: Box::from(&b"procedure\x00\xff"[..]),
            words_present: true
        })
    );
    assert!(result.words.is_empty());
    assert_eq!(world.procedure_inputs.len(), before + 1);
}

#[test]
fn approval_state_and_explanation_share_the_person_answer_byte_bound() {
    let (mut world, parent, task, revision) = approval_world(457);
    let bound = skein_lib::length::usize_of(person_world_fixture(457).1.engine.people.words);
    let state = b"state\x00\xff";
    ask(
        &mut world,
        82,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::AnswerPerson {
                task,
                revision,
                result: people::PersonResult::Approved {
                    state: state.as_slice().into(),
                    words: Some(vec![7; bound - state.len() + 1].into_boxed_slice()),
                },
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Refused(people::Refusal::Limit { which: people::LimitKind::Words }))
    );
    assert_eq!(live_row(&world, task).person_answer(), None);
    assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))));
    ask(
        &mut world,
        83,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::AnswerPerson {
                task,
                revision,
                result: people::PersonResult::Approved {
                    state: state.as_slice().into(),
                    words: Some(vec![7; bound - state.len()].into_boxed_slice()),
                },
            },
        ),
    );
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::PersonAnswered { task })));
    let message = live_row(&world, parent)
        .inbox
        .iter()
        .find(|message| message.from == tasks::Party::Task(task))
        .expect("bounded result");
    assert_eq!(tasks::word_payload_bytes(message), Some(bound));
}

#[test]
fn a_verdicts_machine_fields_reach_its_requester_whole_after_commit_and_restart() {
    let mut world = plan_world(461);
    let parent = world.assignments[0];
    let mut triage = member(&world, tasks::Executor::Agent { charter: 1 }, b"return named machine fields");
    triage.contract = tasks::Contract::Verdict {
        choices: Box::new([tasks::Verdict {
            code: 2,
            words: 4,
            followups: 0,
            fields: Box::new([tasks::FieldRule { name: b"state".as_slice().into(), max: 8 }]),
        }]),
    };
    let child = delegate(&mut world, parent, 1, triage);
    let run = running(&world, child);
    let fields: Box<[tasks::ResultField]> =
        Box::new([tasks::ResultField { name: b"state".as_slice().into(), value: b"\x00\xff".as_slice().into() }]);
    let before = world.inbound.len();
    world.store.fault(jig_core_world::Fault::Hold { commits: 1 });
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: run.0,
        attempt: run.1,
        cumulative: 0,
        end: tasks::End::Finished {
            result: tasks::TaskResult::Verdict {
                raised: Box::new([]),
                code: 2,
                words: b"why".as_slice().into(),
                fields: fields.clone(),
            },
            cancel_delegates: false,
        },
    });
    assert_eq!(world.inbound.len(), before, "result waits for its commit completion");
    let number = world.store.release_held().expect("held verdict transaction");
    world.send(root::Event::Committed { number, fill: 0 });
    let expected = tasks::MessageKind::Result(tasks::ResultKind::Verdict {
        raised: Box::new([]),
        code: 2,
        fields: fields.clone(),
    });
    assert!(world.inbound.iter().any(|message| message.from == tasks::Party::Task(child)
        && message.kind == expected
        && message.words.as_ref() == b"why"));
    let message = live_row(&world, parent.0)
        .inbox
        .iter()
        .find(|message| message.from == tasks::Party::Task(child))
        .expect("durable delegate message");
    assert_eq!(message.kind, expected);
    assert_eq!(tasks::word_payload_bytes(message), Some(10));
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row))) =
        &world.store.rows[&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(child)))]
    else {
        panic!("durable ended owner");
    };
    assert_eq!(
        row.phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 2,
            words: b"why".as_slice().into(),
            fields
        }))
    );
    world.restart_with(jig_core_world::faults::plan_fixture(461).0);
    let message = live_row(&world, parent.0)
        .inbox
        .iter()
        .find(|message| message.from == tasks::Party::Task(child))
        .expect("restored delegate message");
    assert_eq!(message.kind, expected);
    assert_eq!(message.words.as_ref(), b"why");
}

fn procedure_world(seed: u64, number: u16) -> (World, u64) {
    let (configuration, mut limits) = procedure_configuration(seed);
    jig_test_profile::admit_person_reports(&mut limits, 1);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    world.hold_procedures = true;
    let root_run = world.assignments[0];
    let mut procedure = member(&world, tasks::Executor::Procedure { connector: number, code: 1 }, b"ask for approval");
    procedure.authority.delegation.kinds = Box::new([tasks::AuthorityExecutor::Role(0)]);
    let parent = delegate(&mut world, root_run, 1, procedure);
    (world, parent)
}

#[test]
fn a_procedure_delegate_identity_is_committed_with_its_child_by_the_actual_connector() {
    let (mut world, parent) = procedure_world(458, SECOND_CONNECTOR);
    let (step, number, code, _) = world.procedure_inputs.last().expect("procedure input");
    let (step, number, code) = (*step, *number, *code);
    let mut child = member(&world, tasks::Executor::Person(tasks::PersonAddress::Role(0)), b"child");
    child.authority.budget.spend = 5;
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    world.store.fault(jig_core_world::Fault::Hold { commits: 1 });
    world.send(root::Event::connector_up(
        number,
        jig::Up::Procedures(jig::procedures::Up::Step {
            task: parent,
            step,

            code: u32::from(code),
            decision: core::ProcedureStep {
                card: None,
                ops: Box::new([jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::Tasks(Box::new([child])),
                }]),
                ..core::ProcedureStep::new(core::StepEnd::Wait)
            },
        }),
    ));
    let child = *live_row(&world, parent).delegates.first().expect("committed child");
    let record = connector::Record::ProcedureDelegateOutcome {
        task: parent,
        step,
        child: Some(child),
        revisions: Box::new([(child, 0)]),
    };
    assert_eq!(
        world.store.rows.get(&root::Key::Connector { number: 2, key: record.key() }),
        Some(&root::Record::Connector { number: 2, record: record.clone() })
    );
    assert!(!world.store.rows.contains_key(&root::Key::Connector { number: FIRST_CONNECTOR, key: record.key() }));
    assert!(world.commits.iter().any(|writes| {
        writes.iter().any(|write| matches!(write, root::Write::Save(root::Record::Connector { number: 2, record: saved }) if saved == &record))
            && writes.iter().any(|write| matches!(write, root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(saved)))) if saved.number == child))
    }), "child and connector identity share one durable decision");
    world.restart_with(procedure_configuration(458).0);
    assert_eq!(
        world.store.rows.get(&root::Key::Connector { number: 2, key: record.key() }),
        Some(&root::Record::Connector { number: 2, record })
    );
}

#[test]
fn a_refused_procedure_delegation_retains_the_exact_none_outcome() {
    let (mut world, parent) = procedure_world(459, SECOND_CONNECTOR);
    let (step, number, code, _) = world.procedure_inputs.last().expect("procedure input");
    let (step, number, code) = (*step, *number, *code);
    let mut child = member(&world, tasks::Executor::Person(tasks::PersonAddress::Role(0)), b"over budget");
    child.authority.budget.spend = u64::MAX;
    world.send(root::Event::connector_up(
        number,
        jig::Up::Procedures(jig::procedures::Up::Step {
            task: parent,
            step,

            code: u32::from(code),
            decision: core::ProcedureStep {
                card: None,
                ops: Box::new([jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::Tasks(Box::new([child])),
                }]),
                ..core::ProcedureStep::new(core::StepEnd::Wait)
            },
        }),
    ));
    assert!(live_row(&world, parent).delegates.is_empty());
    let record =
        connector::Record::ProcedureDelegateOutcome { task: parent, step, child: None, revisions: Box::new([]) };
    assert_eq!(
        world.store.rows.get(&root::Key::Connector { number: 2, key: record.key() }),
        Some(&root::Record::Connector { number: 2, record })
    );
}

fn procedure_configuration(seed: u64) -> (root::Config, root::Limits) {
    let (mut configuration, mut limits) = person_world_fixture(seed);
    limits.engine.authority.executors = 3;
    limits.engine.documents.executors = 3;
    limits.engine.tasks.executor_kinds = 3;
    let kinds: Box<[authority::Executor]> =
        Box::new([authority::Executor::Charter(1), authority::Executor::Role(0), authority::Executor::Procedure(1)]);

    let mut rules = configuration.core.defaults.rules.clone();
    rules.ceiling.delegation.kinds.clone_from(&kinds);
    let mut policy = configuration.core.seed_projects[0].policy.policy.clone();
    policy.ceiling.delegation.kinds.clone_from(&kinds);
    policy.roles[0].authority.delegation.kinds = kinds;
    let mut domain = authority::Domain::new(rules, limits.engine.authority).expect("procedure policy");
    let mut out = Queue::uncapped();
    authority::step(&mut domain, authority::Event::Policy { project: 1, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    configuration.core.seed_projects[0].policy.policy = domain.policy(1).expect("checked seed policy").clone();
    configuration.core.defaults.rules = (jig_domain_authority::Domain::new(domain.rules().clone(), *domain.limits())
        .expect("checked rules"))
    .rules()
    .clone();
    (configuration, limits)
}

#[test]
fn procedure_delegate_outcomes_without_a_live_procedure_owner_are_not_routed() {
    let (configuration, limits) = person_world_fixture(460);
    let mut world = World::new(Setup { seed: 460, configuration: Some(configuration), limits, ..Setup::default() });
    let agent = world.assignments[0].0;
    for task in [agent, u64::MAX] {
        world.send(root::Event::connector_up(
            2,
            jig::Up::Procedures(jig::procedures::Up::Step {
                task,
                step: u64::MAX,

                code: 1,
                decision: core::ProcedureStep { card: None, ..core::ProcedureStep::new(core::StepEnd::Wait) },
            }),
        ));
    }
    assert!(!world.store.rows.values().any(|row| matches!(
        row,
        root::Record::Connector { record: connector::Record::ProcedureDelegateOutcome { .. }, .. }
    )));
    assert!(!world.commits.iter().flatten().any(|write| matches!(
        write,
        root::Write::Save(root::Record::Connector { record: connector::Record::ProcedureDelegateOutcome { .. }, .. })
    )));
}

#[path = "../stories/procedure_goals.rs"]
mod procedure_goals;

#[path = "../stories/ended.rs"]
mod ended;

#[path = "../stories/dependencies.rs"]
mod dependencies;

#[path = "../stories/kept.rs"]
mod kept;

#[test]
fn a_held_chats_delegate_waits_for_its_person_without_a_stall() {
    let (configuration, limits) = jig_core_world::faults::plan_fixture(129);
    let creating = jig_test_profile::fixtures::Creating::new(&configuration.core, limits.engine.tasks.tree_tasks);
    let intent = jig_test_profile::fixtures::create_chat(&creating, 1, 0, b"chat".as_slice().into());
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("chat creation")
    };
    batch[0].flags.ended_by = people::EndedBy::Requester;
    let mut world = World::new(Setup {
        seed: 129,
        configuration: Some(configuration),
        limits,
        initial: Some(jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        )),
        ..Setup::default()
    });
    let parent = world.assignments[0];
    assert_eq!(live_row(&world, parent.0).flags.ended_by, tasks::EndedBy::Requester);
    let child = member(&world, tasks::Executor::Agent { charter: 1 }, b"held delegate");
    let child = delegate(&mut world, parent, 1, child);
    let run = running(&world, child);
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: run.0,
        attempt: run.1,
        cumulative: 0,
        end: tasks::End::Exceeded(tasks::Exceeded { bound: tasks::Bound::Reasoning, value: 2048 }),
    });
    assert!(matches!(
        live_row(&world, child).escalation,
        tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Person(OWNER), .. }
    ));
}

#[path = "../stories/brief_failure.rs"]
mod brief_failure;

pub(crate) use crate::person_support::person_world_fixture;
