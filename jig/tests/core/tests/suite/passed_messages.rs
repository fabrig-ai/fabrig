use crate::parties::delegation::question_world;
use jig_core_world::fixtures::{PARTY, PROJECT, ask_as, finish_chat, live_row};
use jig_core_world::world::World;
use jig_domain_contract::{ops, requests::ApplicationScope};
use jig_domain_core as core;
use jig_domain_people::PartyIntent;
use jig_domain_tasks::{MessageKind, Party, Passed};
use skein_lib::{ReplyTo, Token};

const G: u64 = 2;
const A: u64 = 3;

pub(crate) fn send(world: &mut World, task: u64, position: u32, kind: MessageKind, words: &[u8]) {
    run_op(world, position, ops::Op::Message { task, kind, words: words.into() });
}

fn run_op(world: &mut World, position: u32, op: ops::Op) {
    let run = world.assigned.as_ref().expect("sender run");
    run_op_from(world, run.task, position, op);
}

pub(crate) fn run_op_from(world: &mut World, sender: u64, position: u32, op: ops::Op) {
    let attempt = live_row(world, sender).attempt;
    world.send(world.run_act(
        core::CallKey { task: sender, attempt, completion: 1, position },
        ReplyTo::new(Token::new(40_020 + u64::from(position))),
        op,
        None,
    ));
}

pub(crate) fn sent(world: &World) -> u64 {
    let Some((_, _, core::CallPart::Sent { message, .. })) = world.answers.last() else {
        panic!("expected a sent message, got {:?}", world.answers.last());
    };
    *message
}

#[test]
fn a_gatherings_delegate_passes_words_to_its_person() {
    let mut world = question_world(396, true);
    finish_chat(&mut world, 0, b"");
    let gathering = live_row(&world, G);
    assert!(gathering.run().is_none());
    let phase = gathering.phase.clone();
    send(&mut world, G, 0, MessageKind::Words, b"ready");
    let message = sent(&world);
    let row = live_row(&world, G);
    let item = row.inbox.iter().find(|word| word.number == message).expect("held word");
    assert_eq!(item.from, Party::Task(A));
    assert_eq!(item.passed, Some(Passed { task: G, requester: true }));
    assert!(row.run().is_none());
    assert_eq!(row.phase, phase);
    assert_eq!(
        receipt(&world),
        Some(core::MessagePass { addressed: G, reader: Party::Person(PARTY), question: false })
    );
    let rendered = jig_protocol_tools::render(&world.answers.last().expect("sent answer").2);
    assert_eq!(
        rendered.text.as_ref(),
        format!("Sent message {message}; task {G} reads no words, so it went to person {PARTY}'s inbox").as_bytes()
    );
}

#[test]
fn a_gatherings_delegate_passes_a_question_to_its_person_even_without_person_answers() {
    for person_answers in [true, false] {
        let mut world = question_world(397, person_answers);
        finish_chat(&mut world, 0, b"");
        send(&mut world, G, 0, MessageKind::Question, b"proceed?");
        let question = sent(&world);
        assert_eq!(live_row(&world, A).questions[0].answerer, Party::Person(PARTY));
        assert!(!world.domain.core().tasks.question_answer_reference(A, G, question));
        assert!(live_row(&world, G).inbox.is_empty());
        assert_eq!(live_row(&world, G).question_lines[0].message, question);
        assert_eq!(
            receipt(&world),
            Some(core::MessagePass { addressed: G, reader: Party::Person(PARTY), question: true })
        );
        let sign_in = world.sign_in.expect("signed in");
        ask_as(
            &mut world,
            sign_in,
            119,
            PartyIntent::one(
                ApplicationScope::Project(PROJECT),
                ops::Op::Message {
                    task: G,
                    kind: MessageKind::Answer { question },
                    words: b"proceed".as_slice().into(),
                },
            ),
        );
        assert!(live_row(&world, A).questions.is_empty(), "{:?}", world.people_answers.last());
        assert!(live_row(&world, A).inbox.iter().any(|word| word.from == Party::Task(G)
            && word.kind == MessageKind::Answer { question }
            && word.words.as_ref() == b"proceed"));
    }
}

pub(crate) fn receipt(world: &World) -> Option<core::MessagePass> {
    let core::CallPart::Sent { passed, deferred: false, .. } = world.answers.last().expect("sender's answer").2 else {
        panic!("sent: {:?}", world.answers.last());
    };
    passed
}

#[test]
fn restart_keeps_a_gatherings_passed_words_and_question() {
    let seed = 398;
    let mut world = question_world(seed, false);
    finish_chat(&mut world, 0, b"");
    send(&mut world, G, 0, MessageKind::Words, b"one word");
    let item_number = sent(&world);
    send(&mut world, G, 1, MessageKind::Question, b"one question?");
    let question = sent(&world);
    world.restart(seed, false);
    assert!(
        live_row(&world, G)
            .inbox
            .iter()
            .any(|item| item.number == item_number && item.passed == Some(Passed { task: G, requester: true }))
    );
    assert_eq!(live_row(&world, G).question_lines[0].message, question);
    assert_eq!(live_row(&world, A).questions[0].answerer, Party::Person(PARTY));
    let sign_in = world.sign_in.expect("signed in");
    assert_eq!(
        jig_core_world::fixtures::inbox_objects(&mut world, sign_in, core::reads::Group::Questions),
        [core::documents::InboxObject::Question { message: question }],
    );
}

use jig_core_world::fixtures::{CONNECTOR, member};
use jig_core_world::world::Setup;
use jig_domain_authority as authority;
use jig_domain_contract as jig;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;

pub(crate) const AGENT: tasks::Executor = tasks::Executor::Agent { charter: 1 };
const PROCEDURE: tasks::Executor = tasks::Executor::Procedure { connector: CONNECTOR, code: 1 };
pub(crate) const GATHERING: tasks::Executor =
    tasks::Executor::Procedure { connector: core::RECURRING, code: core::GATHERING };
const NEITHER: tasks::ProcedureTakes =
    tasks::ProcedureTakes { connector: CONNECTOR, code: 1, words: false, questions: false };

pub(crate) fn configured(
    seed: u64,
    takes: &[tasks::ProcedureTakes],
    room: u32,
    words_part: Option<bool>,
) -> (root::Config, root::Limits) {
    let (mut config, mut limits) = if words_part.is_some() {
        let setup = jig_core_world::stories::per_wake::setup(seed, true);
        (setup.configuration.expect("per-wake fixture"), setup.limits)
    } else {
        jig_core_world::faults::plan_fixture(seed)
    };
    let mut kinds = vec![authority::Executor::Charter(1), authority::Executor::Procedure(core::GATHERING)];
    for declaration in takes {
        let kind = authority::Executor::Procedure(declaration.code);
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    let default_procedure = authority::Executor::Procedure(1);
    if !kinds.contains(&default_procedure) {
        kinds.push(default_procedure);
    }
    if words_part.is_some() {
        kinds.push(authority::Executor::Charter(2));
    }
    let count = u32::try_from(kinds.len()).expect("bounded executor declarations");
    limits.engine.authority.executors = count;
    limits.engine.tasks.executor_kinds = count;
    limits.engine.documents.executors = count;
    limits.engine.fleet.slots = 1;
    limits.engine.tasks.tasks = 8;
    limits.engine.tasks.project_tasks = 8;
    limits.engine.tasks.tree_tasks = 8;
    limits.engine.tasks.depth = 5;
    limits.engine.tasks.inbox_messages = room;
    limits.engine.tasks.run_inbox = room;
    limits.engine.tasks.inbox_bytes = 4_096;
    let delegation = authority::Delegation { kinds: kinds.into_boxed_slice(), tasks: 7, depth: 5 };
    config.core.defaults.rules.ceiling.delegation = delegation.clone();
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation = delegation.clone();
    policy.roles[0].authority.delegation = delegation;
    config.core.procedure_takes = takes.into();
    limits.connector.procedures = 6;
    let first = config.first.procedures[0].clone();
    config.first.procedures =
        (1..=6).map(|number| jig_test_connector::ProcedureSpec { number, ..first.clone() }).collect();
    if let Some(words) = words_part {
        let charter = &mut config.core.defaults.charters[1];
        charter.parts = Box::new([core::CharterPart {
            on: if words { tasks::Reasons::FIRST.union(tasks::Reasons::WORDS) } else { tasks::Reasons::FIRST },
            instructions: b"First run instructions.".as_slice().into(),
        }]);
    }
    jig_core_world::peers::journal(&mut limits);
    (config, limits)
}

pub(crate) fn world(seed: u64, config: root::Config, limits: &root::Limits) -> World {
    let mut world = World::new(Setup { seed, configuration: Some(config), limits: *limits, ..Setup::default() });
    world.hold_procedures = true;
    world
}

pub(crate) fn party_make(
    world: &mut World,
    parent: Option<u64>,
    executor: tasks::Executor,
    depth: u32,
    key: u8,
) -> u64 {
    party_make_with_dependency(world, parent, executor, depth, key, None)
}

fn party_make_with_dependency(
    world: &mut World,
    parent: Option<u64>,
    executor: tasks::Executor,
    depth: u32,
    key: u8,
    dependency: Option<u64>,
) -> u64 {
    let mut name = jig_test_profile::fixtures::people_member(b"test a reader", 10 + 10 * u64::from(depth));
    name.authority.tools = core::ToolFamilies::JIG.message.0 | core::ToolFamilies::JIG.delegate.0;
    name.executor = match executor {
        tasks::Executor::Agent { charter } => people::TaskExecutor::Agent { charter },
        tasks::Executor::Procedure { connector, code } => people::TaskExecutor::Procedure { connector, code },
        tasks::Executor::Person(_) | tasks::Executor::Job { .. } => panic!("not a fixture reader"),
    };
    if executor == GATHERING {
        name.flags.ended_by = people::EndedBy::Requester;
    }
    if depth != 0 {
        name.authority.delegation = people::Delegation {
            kinds: world
                .domain
                .core()
                .authority
                .policy(PROJECT)
                .expect("project policy")
                .ceiling
                .delegation
                .kinds
                .iter()
                .map(|kind| match *kind {
                    authority::Executor::Charter(number) => people::Executor::Charter(number),
                    authority::Executor::Procedure(number) => people::Executor::Procedure(number),
                    authority::Executor::Job(number) => people::Executor::Job(number),
                    authority::Executor::Role(number) => people::Executor::Role(number),
                })
                .collect(),
            tasks: depth,
            depth,
        };
    }
    if let Some(dependency) = dependency {
        name.dependencies = Box::new([people::Dependency::Existing(dependency)]);
    }
    let batch = Box::new([name]);
    let op = match parent {
        Some(task) => ops::Op::Delegate { task, batch },
        None => ops::Op::Create { batch: ops::Batch::People(batch) },
    };
    ask_as(world, world.sign_in.expect("signed in"), key, PartyIntent::one(ApplicationScope::Project(PROJECT), op));
    let Some(people::Reply::Outcome(people::Outcome::Created { first, last, .. })) = world.people_answers.last() else {
        panic!("created {executor:?}: {:?}", world.people_answers.last());
    };
    assert_eq!(first, last);
    *first
}

pub(crate) fn decide(world: &mut World, task: u64, ops: Box<[ops::Op]>) {
    let &(step, connector, code, _) =
        world.procedure_inputs.iter().rev().find(|(_, _, _, context)| context.task == task).expect("procedure input");
    world.send(root::Event::connector_up(
        connector,
        jig::Up::Procedures(jig::procedures::Up::Step {
            task,
            step,
            code: u32::from(code),
            decision: core::ProcedureStep { card: None, ops, ..core::ProcedureStep::new(core::StepEnd::Wait) },
        }),
    ));
}

pub(crate) fn park(world: &mut World) {
    let run = world.assigned.as_ref().expect("run to park");
    jig_core_world::stories::per_wake::park(world, (run.task, run.attempt), None);
}

fn create(child: core::Delegate) -> ops::Op {
    ops::Op::Create { batch: ops::Batch::Tasks(Box::new([child])) }
}

fn child(world: &World, executor: tasks::Executor) -> core::Delegate {
    let mut child = member(world, executor, b"delegate");
    child.authority.budget.spend = 3;
    child.authority.tools.0 = core::ToolFamilies::JIG.message.0;
    child.authority.grants = Box::new([]);
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    child
}

#[test]
fn ordinary_words_stay_at_an_agent_or_undeclared_procedure() {
    for executor in [AGENT, PROCEDURE] {
        let (config, limits) = configured(403, &[], 12, None);
        let mut world = world(403, config, &limits);
        let parent = party_make(&mut world, None, executor, 1, 90);
        let sender = party_make(&mut world, Some(parent), AGENT, 0, 91);
        finish_chat(&mut world, 0, b"");
        if executor == AGENT {
            park(&mut world);
        }
        assert_eq!(world.assigned.as_ref().expect("sender").task, sender);
        send(&mut world, parent, 0, MessageKind::Words, b"for the reader");
        let message = sent(&world);
        assert_eq!(receipt(&world), None);
        let item = live_row(&world, parent).inbox.iter().find(|word| word.number == message).expect("ordinary word");
        assert_eq!((item.from, item.passed), (Party::Task(sender), None));
        assert_eq!(
            jig_protocol_tools::render(&world.answers.last().expect("sent").2).text.as_ref(),
            format!("Sent message {message}").as_bytes()
        );
    }
}

pub(crate) fn non_reading_procedure_chain(seed: u64) -> (World, u64, u64, u64) {
    let (config, limits) = configured(seed, &[NEITHER], 12, None);
    let mut world = world(seed, config, &limits);
    let gathering = party_make(&mut world, None, GATHERING, 2, 90);
    let procedure = party_make(&mut world, Some(gathering), PROCEDURE, 1, 91);
    let delegate = child(&world, AGENT);
    decide(&mut world, procedure, Box::new([create(delegate)]));
    let sender = *live_row(&world, procedure).delegates.first().unwrap_or_else(|| {
        panic!(
            "procedure delegated: {:?}",
            world.store.rows.values().filter(|r| matches!(r, root::Record::Connector { .. })).collect::<Vec<_>>()
        )
    });
    finish_chat(&mut world, 0, b"");
    assert_eq!(world.assigned.as_ref().expect("delegate").task, sender);
    (world, gathering, procedure, sender)
}

#[test]
fn a_procedure_and_its_gathering_both_pass_up_the_delegates_words() {
    let (mut world, gathering, procedure, sender) = non_reading_procedure_chain(404);
    send(&mut world, procedure, 0, MessageKind::Words, b"for the gathering's person");
    let message = sent(&world);
    assert_eq!(
        receipt(&world),
        Some(core::MessagePass { addressed: procedure, reader: Party::Person(PARTY), question: false })
    );
    assert!(live_row(&world, procedure).inbox.is_empty());
    let item = &live_row(&world, gathering).inbox[0];
    assert_eq!(
        (item.number, item.from, item.passed),
        (message, Party::Task(sender), Some(Passed { task: procedure, requester: true }))
    );
}

#[test]
fn an_agent_whose_parts_take_no_words_still_reads_questions() {
    let (config, limits) = configured(405, &[], 12, Some(false));
    let mut world = world(405, config, &limits);
    let parent = party_make(&mut world, None, tasks::Executor::Agent { charter: 2 }, 1, 90);
    let sender = party_make(&mut world, Some(parent), AGENT, 0, 91);
    finish_chat(&mut world, 0, b"");
    park(&mut world);
    assert_eq!(world.assigned.as_ref().expect("sender").task, sender);
    send(&mut world, parent, 0, MessageKind::Words, b"for the person");
    let message = sent(&world);
    assert_eq!(
        receipt(&world),
        Some(core::MessagePass { addressed: parent, reader: Party::Person(PARTY), question: false })
    );
    assert!(
        live_row(&world, parent)
            .inbox
            .iter()
            .any(|word| word.number == message && word.passed == Some(Passed { task: parent, requester: true }))
    );
    send(&mut world, parent, 1, MessageKind::Question, b"for the agent?");
    let question = sent(&world);
    assert_eq!(receipt(&world), None);
    assert!(live_row(&world, parent).inbox.iter().any(|word| word.number == question && word.passed.is_none()));
    assert_eq!(live_row(&world, sender).questions[0].answerer, Party::Task(parent));
}

#[test]
fn a_non_reading_delegate_cannot_pass_the_senders_words_back_to_it() {
    let (config, limits) = configured(406, &[NEITHER], 12, None);
    let mut world = world(406, config, &limits);
    let parent = live_row(&world, 1).number;
    let procedure = party_make(&mut world, Some(parent), PROCEDURE, 0, 90);
    let before = live_row(&world, parent).inbox.clone();
    send(&mut world, procedure, 0, MessageKind::Words, b"cannot pass back");
    assert_eq!(
        world.answers.last().expect("refusal").2,
        core::CallPart::MessageRefused(tasks::Problem::new(
            Some(procedure),
            tasks::Refusal::Unread { question: false }
        ))
    );
    assert_eq!(live_row(&world, parent).inbox, before);
    assert!(live_row(&world, procedure).inbox.is_empty());
    assert_eq!(
        jig_protocol_tools::render(&world.answers.last().expect("refusal").2).text.as_ref(),
        format!("Refused: unread: nothing above task {procedure} reads words").as_bytes()
    );
}

fn recipe(name: &[u8], member: &core::Delegate, executor: tasks::RecipeExecutor, depth: u32) -> tasks::Recipe {
    tasks::Recipe {
        name: name.into(),
        template: tasks::RecipeTemplate {
            executor,
            contract: member.contract.clone(),
            flags: member.flags,
            label: member.label,
            shallower: depth,
            budget: tasks::TemplateBudget::Given,
            deadline: tasks::TemplateDeadline::Given,
            tracked: None,
            grace: None,
            llm: None,
            resources: Box::new([]),
            wake: member.wake,
        },
        delegates: Box::new([]),
        gathers: None,
        kinds: Box::new([]),
        parameters: Box::new([]),
    }
}

#[test]
fn a_works_reader_hears_the_mark_and_answers_as_the_addressed_task() {
    const START: &[u8] = b"start";
    const PASS: &[u8] = b"pass";
    let (config, limits) = configured(407, &[NEITHER], 12, None);
    let mut world = world(407, config, &limits);
    let mut agent = member(&world, AGENT, b"work root");
    agent.wake = Some(tasks::WakePolicy { words: tasks::WakeRule::Immediate, ..tasks::WakePolicy::DEFAULT });
    let mut relay = child(&world, PROCEDURE);
    relay.authority.budget.spend = 5;
    relay.authority.delegation =
        tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Charter(1)]), tasks: 1, depth: 1 };
    relay.recipe = Some(PASS.into());
    let mut start = recipe(START, &agent, tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(1)), 2);
    start.delegates = Box::new([jig::recipes::Edge { recipe: PASS.into(), at_most: Some(1) }]);
    let recipes = tasks::Recipes {
        origin: None,
        name: b"a-work".as_slice().into(),
        shown: Box::new([]),
        source: b"test connector".as_slice().into(),
        revision: 1,
        parameters: Box::new([]),
        recipes: Box::new([
            start,
            recipe(PASS, &relay, tasks::RecipeExecutor::Procedure { connector: CONNECTOR, code: 1 }, 1),
        ]),
    };
    relay.authority.tools.0 |= core::ToolFamilies::JIG.delegate.0;
    let root = crate::application_delegates::make_work(&mut world, agent, recipes, START);
    finish_chat(&mut world, 0, b"");
    assert_eq!(world.assigned.as_ref().expect("work run").task, root);
    run_op(&mut world, 0, create(relay));
    let core::CallPart::Delegated(numbers) = &world.answers.last().expect("root's delegate").2 else {
        panic!("work's delegate: {:?}", world.answers.last());
    };
    let procedure = numbers[0].task;
    let delegate = child(&world, AGENT);
    decide(&mut world, procedure, Box::new([create(delegate)]));
    let sender = *live_row(&world, procedure).delegates.first().unwrap_or_else(|| {
        panic!(
            "procedure delegated: {:?}",
            world.store.rows.values().filter(|r| matches!(r, root::Record::Connector { .. })).collect::<Vec<_>>()
        )
    });
    park(&mut world);
    assert_eq!(world.assigned.as_ref().expect("sender run").task, sender);
    assert_eq!(live_row(&world, root).phase, tasks::Phase::Active(tasks::Active::Idle));
    send(&mut world, procedure, 0, MessageKind::Words, b"for the work");
    let message = sent(&world);
    let mark = Some(Passed { task: procedure, requester: false });
    let row = live_row(&world, root);
    assert_ne!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(
        row.inbox.iter().any(|item| item.number == message && item.from == Party::Task(sender) && item.passed == mark)
    );
    send(&mut world, procedure, 1, MessageKind::Question, b"for the work?");
    let question = sent(&world);
    assert_eq!(live_row(&world, sender).questions[0].answerer, Party::Task(root));
    assert_eq!(live_row(&world, root).question_lines[0].message, question);
    park(&mut world);
    let run = world.assigned.as_ref().expect("woken reader run");
    assert_eq!(run.task, root);
    let item = run.messages.iter().find(|item| item.number == message).expect("words offered to the reader");
    assert_eq!(item.passed, mark);
    assert_eq!(
        jig_protocol_tools::words(item).as_ref(),
        format!("Words from task {sender} (passed from task {procedure}):\nfor the work").as_bytes()
    );
    send(&mut world, sender, 0, MessageKind::Answer { question }, b"the work answered");
    assert!(live_row(&world, sender).questions.is_empty());
    assert!(live_row(&world, sender).inbox.iter().any(|item| item.kind == MessageKind::Answer { question }
        && item.from == Party::Task(procedure)
        && item.words.as_ref() == b"the work answered"));
}

pub(crate) fn seed_row(world: &mut World, row: tasks::TaskRecord) {
    world.store.seed(Box::new([root::Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row))))]));
}

#[test]
fn two_words_fill_the_holdings_inbox_and_a_full_reader_is_not_skipped() {
    for executor in [GATHERING, AGENT] {
        let seed = 408;
        let (config, limits) = configured(seed, &[], 2, None);
        let mut world = world(seed, config, &limits);
        let target = party_make_with_dependency(&mut world, None, executor, 0, 90, (executor == AGENT).then_some(1));
        // A reciprocal reference leaves both slots available for words rather than keeping a delegate's result slot.
        let mut source = live_row(&world, 1).clone();
        let mut recipient = live_row(&world, target).clone();
        source.references = Box::new([target]);
        recipient.references = Box::new([source.number]);
        seed_row(&mut world, source);
        seed_row(&mut world, recipient);
        world.restart_with(configured(seed, &[], 2, None).0);
        crate::run_helpers::hello(&mut world);
        assert_eq!(world.assigned.as_ref().expect("sender run").task, 1);
        for position in 0..2 {
            send(&mut world, target, position, MessageKind::Words, b"fills one slot");
            assert!(sent(&world) > 0);
        }
        let filled = live_row(&world, target).inbox.clone();
        assert_eq!(filled.len(), 2);
        assert_eq!(filled[0].passed.map(|passed| passed.requester), (executor == GATHERING).then_some(true));
        send(&mut world, target, 2, MessageKind::Words, b"no more room");
        let core::CallPart::MessageRefused(problem) = &world.answers.last().expect("busy at the sender").2 else {
            panic!("full inbox: {:?}", world.answers.last());
        };
        assert_eq!((problem.why, problem.task), (tasks::Refusal::Busy, Some(target)));
        assert!(
            matches!(problem.capacity, Some(tasks::Capacity { cause: tasks::CapacityCause::Inbox { task, .. }, .. }) if task == target)
        );
        assert_eq!(live_row(&world, target).inbox, filled);
    }
}

#[test]
fn a_step_hears_which_messages_passed_and_the_holding_task_cannot_answer_for_its_person() {
    let declaration = tasks::ProcedureTakes { code: 3, words: true, questions: true, ..NEITHER };
    let (mut config, mut limits) = configured(409, &[NEITHER, declaration], 12, None);
    config.core.person_answers = false;
    limits.engine.tasks.batch = 2;
    limits.engine.authority.batch = 2;
    jig_core_world::peers::journal(&mut limits);
    let mut world = world(409, config, &limits);
    let holding = party_make(&mut world, None, PROCEDURE, 1, 90);
    let sender =
        party_make(&mut world, Some(holding), tasks::Executor::Procedure { connector: CONNECTOR, code: 3 }, 0, 91);
    decide(
        &mut world,
        sender,
        Box::new([
            ops::Op::Message {
                task: holding,
                kind: MessageKind::Words,
                words: b"words for the person".as_slice().into(),
            },
            ops::Op::Message {
                task: holding,
                kind: MessageKind::Question,
                words: b"question for the person?".as_slice().into(),
            },
        ]),
    );
    assert_eq!(
        world.domain.step_passed(),
        Some((sender, [(0, Party::Person(PARTY)), (1, Party::Person(PARTY))].as_slice()))
    );
    let question = live_row(&world, holding).question_lines[0].message;
    let credit = &live_row(&world, sender).questions[0];
    assert_eq!((credit.number, credit.answerer), (question, Party::Person(PARTY)));
    let before = live_row(&world, sender).clone();
    decide(
        &mut world,
        holding,
        Box::new([ops::Op::Message {
            task: sender,
            kind: MessageKind::Answer { question },
            words: b"a task must not answer for a person".as_slice().into(),
        }]),
    );
    assert_eq!(world.domain.step_refused(), Some((holding, Some(sender), tasks::Refusal::PersonAnswers { question })));
    assert_eq!(live_row(&world, sender), &before);
}
