//! Questions held for the application's judgement (jig/docs/design/domain/people/held-questions.md, 6).
use super::deployment_acts::{act, close, mixed_close_world};
use super::held_routes::fire_at;
use super::procedure_steps::decide;
use super::read_support::request;
use super::reads::{
    APPLICATION_ANSWER, application_answer, chat_task, inbox_needs, question, question_conversation,
    question_world_with_obligation, run_key,
};
use jig_core_world::fixtures::{CONNECTOR, PROJECT, delegate, live_row, member};
use jig_core_world::reads::{ask, latest};
use jig_core_world::world::World;
use jig_domain_contract::{self as jig, ops::Op, requests::ApplicationScope};
use jig_domain_core::{
    self as core, documents,
    engine::{application, host},
    reads,
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Duration, Queue, ReplyTo, Token, Wall};
use smith_channel::Record;

const CHARTER: u32 = 1;
const BOUND: Duration = Duration::from_secs(10 * 60);
const HOLDS: [core::QuestionHold; 1] = [core::QuestionHold { charter: CHARTER, bound: BOUND }];
const GRACE: Duration = Duration::from_secs(5);
const EXCEEDED: tasks::Exceeded = tasks::Exceeded { bound: tasks::Bound::Reasoning, value: 2048 };
const PROCEDURE_CODE: u32 = 1;
const DELEGATION_CALL: u32 = 1;

struct Story {
    world: World,
    conversation: u64,
    asker: u64,
    question: u64,
    at: Wall,
}

impl Story {
    fn new(seed: u64, holds: &[core::QuestionHold]) -> Self {
        let (world, conversation) = conversation_world(seed, holds);
        Self::ask(world, conversation)
    }

    fn ask(mut world: World, conversation: u64) -> Self {
        let asker = chat_task(&world);
        assert_eq!(live_row(&world, conversation).executor(), tasks::Executor::Agent { charter: CHARTER });
        let (now, at) = world.clocks();
        world.set_clock(now, at);
        let question = question(&mut world, conversation, 1);
        Self { world, conversation, asker, question, at }
    }

    fn until(&self) -> Wall {
        Wall::from_nanos(self.at.as_nanos() + BOUND.as_nanos())
    }

    fn assert_held_until(&self, until: Option<Wall>) {
        assert_eq!(live_row(&self.world, self.conversation).question_lines[0].held_until, until);
    }

    fn needs(&mut self, request: u64) -> Vec<documents::InboxEntry> {
        inbox_needs(&mut self.world, request, reads::Group::Questions)
    }

    fn assert_entry(&mut self, request: u64) {
        let [entry] = self.needs(request).try_into().expect("one inbox entry");
        let documents::TaskLink::Live(chip) = entry.task else { panic!("live question subject") };
        assert_eq!(
            (chip.number, entry.object, entry.at),
            (self.conversation, documents::InboxObject::Question { message: self.question }, Some(self.at),)
        );
    }

    fn fire_at(&mut self, at: Wall) {
        fire_at(&mut self.world, at);
        // The fixture's sign-ins last a minute, shorter than this question's bound.
        self.world.send(jig_core_world::fixtures::sign_in(
            Token::new(9_000),
            0,
            &7_u64.to_be_bytes(),
            b"person",
            b"Person",
        ));
        let Some(people::Reply::SignedIn { sign_in, .. }) = self.world.people_answers.last() else {
            panic!("the requester can sign back in to read the inbox");
        };
        self.world.sign_in = Some(*sign_in);
    }

    fn release(&mut self, conversation: u64) {
        self.world.send(root::Event::Engine(core::Event::Application(application::In::ReleaseQuestion {
            conversation,
            question: self.question,
        })));
    }
}

#[test]
fn a_judgement_releases_one_question_at_its_original_asking_time() {
    let mut story = Story::new(870, &HOLDS);
    assert_eq!(story.needs(610), []);
    ask(&mut story.world, 611, reads::Read::Frame);
    let reads::Answer::Document(frame) = latest(&story.world) else { panic!("me") };
    let documents::Document::Frame(frame) = frame.as_ref() else { panic!("me document") };
    assert_eq!(frame.need_counts.questions, 0);
    story.assert_held_until(Some(story.until()));

    story.world.advance(Duration::from_secs(1));
    let before = story.world.store.applied;
    story.release(story.asker);
    assert_eq!(story.world.store.applied, before, "another task cannot release it");
    story.release(story.conversation);
    story.assert_entry(612);
    story.assert_held_until(None);
    let released = story.world.store.applied;
    story.release(story.conversation);
    assert_eq!(story.world.store.applied, released, "a duplicate release writes nothing");
    story.assert_entry(613);
}

#[test]
fn a_judgement_answers_without_ever_making_an_inbox_entry() {
    let mut story = Story::new(871, &HOLDS);
    assert_eq!(story.needs(610), []);
    let key = run_key(&story.world, story.conversation, 2);
    let env = story.world.env();
    let connector = jig::Connector(1);
    let request = Token::new(51_000);
    let event = core::Event::Connector(connector, jig::Up::Requests(jig::requests::Up::Reserve { request, key }));
    let mut out = Queue::uncapped();
    core::engine::step(story.world.domain.engine_mut(), &env.with(env.limits.engine), event, &mut out);
    assert!(matches!(out.pop(), Some(core::Request::Ask(source,
        jig::Ask::Requests(jig::requests::Ask::Reserved { request: got, reserved: true })))
        if source == connector && got == request));
    let core::CallPart::Sent { message, .. } = application_answer(&mut story.world, key, story.asker, story.question)
    else {
        panic!("application answer: {:?}", story.world.answers.last())
    };
    let row = live_row(&story.world, story.asker);
    assert!(row.questions.is_empty());
    assert!(row.inbox.iter().any(|word| word.number == message
        && word.from == tasks::Party::Task(story.conversation)
        && word.kind == tasks::MessageKind::Answer { question: story.question }
        && word.words.as_ref() == APPLICATION_ANSWER));
    assert!(!live_row(&story.world, story.conversation).inbox.iter().any(|word| matches!(
        word.kind,
        tasks::MessageKind::QuestionAnswered { .. } | tasks::MessageKind::PassedAnswer { .. }
    )));
    story.assert_held_until(None);
    assert_eq!(story.needs(611), []);
    let until = story.until();
    story.fire_at(until);
    assert_eq!(story.needs(612), []);
}

#[test]
fn the_bound_releases_at_its_instant_and_not_one_nanosecond_earlier() {
    let mut story = Story::new(872, &HOLDS);
    let until = story.until();
    story.fire_at(Wall::from_nanos(until.as_nanos() - 1));
    assert_eq!(story.needs(610), []);
    story.fire_at(until);
    story.assert_entry(611);
}

#[test]
fn a_restart_keeps_the_bound_even_when_the_charter_is_no_longer_listed() {
    const SEED: u64 = 873;
    let mut story = Story::new(SEED, &HOLDS);
    let until = story.until();
    story.world.advance(Duration::from_secs(1));
    let (mut configuration, _) = jig_core_world::faults::plan_fixture(SEED);
    configuration.core.person_answers = true;
    story.world.restart_with(configuration);
    assert_eq!(story.needs(610), []);
    story.assert_held_until(Some(until));
    story.fire_at(Wall::from_nanos(until.as_nanos() - 1));
    assert_eq!(story.needs(611), []);
    story.fire_at(until);
    story.assert_entry(612);
}

#[test]
fn a_close_makes_the_moved_askers_question_the_persons_at_once() {
    let (mut world, conversation, asker, _) = mixed_close_world(874, false, HOLDS.into());
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    let (now, at) = world.clocks();
    world.set_clock(now, at);
    world.send(world.run_act(
        run_key(&world, asker, 1),
        ReplyTo::new(Token::new(40_201)),
        Op::Message { task: conversation, kind: tasks::MessageKind::Question, words: b"keep going?".as_slice().into() },
        None,
    ));
    let Some((_, _, core::CallPart::Sent { message, .. })) = world.answers.last() else { panic!("accepted question") };
    let question = *message;
    assert!(live_row(&world, conversation).question_lines[0].held_until.is_some());
    assert_eq!(inbox_needs(&mut world, 610, reads::Group::Questions), []);
    act(&mut world, 91, close(conversation, PROJECT, Some(GRACE)));
    let [entry] = inbox_needs(&mut world, 611, reads::Group::Questions).try_into().expect("one moved question");
    let documents::TaskLink::Live(chip) = entry.task else { panic!("live question subject") };
    assert_eq!(
        (chip.number, entry.object, entry.at),
        (asker, documents::InboxObject::Question { message: question }, Some(at))
    );
    assert_eq!(live_row(&world, asker).question_lines[0].held_until, None);
    assert!(live_row(&world, conversation).question_lines.is_empty());
}

#[test]
fn asking_the_conversation_to_finish_releases_its_question_before_the_grace_ends() {
    let mut story = Story::new(875, &HOLDS);
    assert_eq!(story.needs(610), []);
    ask_to_finish(&mut story.world, story.conversation);
    story.assert_entry(611);
    story.assert_held_until(None);
}

fn ask_to_finish(world: &mut World, conversation: u64) {
    request(
        world,
        1,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Cancel { task: conversation, reason: b"wrap up".as_slice().into(), grace: Some(GRACE) },
        ),
    );
    let row = live_row(world, conversation);
    assert!(row.grace.as_ref().expect("finish requested").until > world.env().wall);
}

fn procedure_world(seed: u64, holds: &[core::QuestionHold]) -> (World, u64, u64) {
    // The conversation keeps room for the person's and the procedure's answer notices,
    // as well as the delegate's result and the question itself.
    const INBOX_BYTES: u32 = 1024;
    let (configuration, mut limits) = jig_core_world::faults::plan_fixture(seed);
    limits.engine.tasks.inbox_bytes = INBOX_BYTES;
    let (mut world, conversation) = question_conversation(seed, configuration, limits, true, holds.into());
    world.hold_procedures = true;
    let executor = tasks::Executor::Procedure { connector: CONNECTOR, code: PROCEDURE_CODE };
    let mut procedure = member(&world, executor, b"ask the conversation");
    procedure.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let run = world.assignments[0];
    let asker = delegate(&mut world, run, DELEGATION_CALL, procedure);
    world.advance(Duration::from_secs(1));
    (world, conversation, asker)
}

fn step_question(conversation: u64) -> Op {
    Op::Message { task: conversation, kind: tasks::MessageKind::Question, words: b"ready?".as_slice().into() }
}

fn ask_in_step(mut world: World, conversation: u64, asker: u64) -> Story {
    let (now, at) = world.clocks();
    world.set_clock(now, at);
    let decision = core::ProcedureStep {
        ops: Box::new([step_question(conversation)]),
        ..core::ProcedureStep::new(core::StepEnd::Wait)
    };
    decide(&mut world, asker, decision);
    let [line] = live_row(&world, conversation).question_lines.as_ref() else { panic!("one question in the step") };
    let question = line.message;
    Story { world, conversation, asker, question, at }
}

#[test]
fn a_steps_question_enters_the_inbox_at_its_bound() {
    let (world, conversation, asker) = procedure_world(885, &HOLDS);
    let mut story = ask_in_step(world, conversation, asker);
    let until = story.until();
    story.assert_held_until(Some(until));
    assert_eq!(story.needs(610), []);
    story.fire_at(Wall::from_nanos(until.as_nanos() - 1));
    assert_eq!(story.needs(611), []);
    story.fire_at(until);
    story.assert_entry(612);
    story.assert_held_until(None);
}

#[test]
fn the_application_releases_a_steps_question_before_its_bound() {
    let (world, conversation, asker) = procedure_world(886, &HOLDS);
    let mut story = ask_in_step(world, conversation, asker);
    assert_eq!(story.needs(610), []);
    story.release(conversation);
    story.assert_entry(611);
    story.assert_held_until(None);
}

#[test]
fn a_steps_question_to_an_unlisted_charter_is_immediate() {
    let (world, conversation, asker) =
        procedure_world(887, &[core::QuestionHold { charter: CHARTER + 1, bound: BOUND }]);
    let mut story = ask_in_step(world, conversation, asker);
    story.assert_entry(610);
    story.assert_held_until(None);
}

#[test]
fn a_steps_question_to_a_held_conversation_is_immediate() {
    let (mut world, conversation, asker) = procedure_world(888, &HOLDS);
    end_conversation_run(&mut world, conversation, tasks::End::Exceeded(EXCEEDED));
    let mut story = ask_in_step(world, conversation, asker);
    story.assert_entry(610);
    story.assert_held_until(None);
}

#[test]
fn a_steps_question_during_the_conversations_grace_is_immediate() {
    let (mut world, conversation, asker) = procedure_world(889, &HOLDS);
    ask_to_finish(&mut world, conversation);
    let mut story = ask_in_step(world, conversation, asker);
    story.assert_entry(610);
    story.assert_held_until(None);
}

#[test]
fn a_refused_step_keeps_no_question_or_hold() {
    let (mut world, conversation, asker) = procedure_world(890, &HOLDS);
    let before = live_row(&world, asker).clone();
    // The question passes its check before admission checks the cancel.
    let cancel = Op::Cancel { task: conversation, reason: b"not my delegate".as_slice().into(), grace: None };
    let decision = core::ProcedureStep {
        ops: Box::new([step_question(conversation), cancel]),
        ..core::ProcedureStep::new(core::StepEnd::Wait)
    };
    decide(&mut world, asker, decision);
    assert!(live_row(&world, conversation).question_lines.is_empty());
    assert_eq!(live_row(&world, asker), &before);
    assert_eq!(inbox_needs(&mut world, 610, reads::Group::Questions), []);
}

#[test]
fn a_steps_answer_notice_leaves_no_question_hold() {
    const NOTICE: &[u8] = b"thanks for the answer";
    let (world, conversation, asker) = procedure_world(891, &HOLDS);
    let mut story = ask_in_step(world, conversation, asker);
    answer_as_person(&mut story);
    let before = live_row(&story.world, conversation).question_lines.clone();
    let notice = core::StepNotice { question: story.question, target: conversation, words: NOTICE.into() };
    let decision = core::ProcedureStep { notices: Box::new([notice]), ..core::ProcedureStep::new(core::StepEnd::Wait) };
    decide(&mut story.world, asker, decision);
    let row = live_row(&story.world, conversation);
    let delivered = row.inbox.last().expect("answer notice delivered");
    assert_eq!(
        (&delivered.kind, delivered.from, delivered.words.as_ref()),
        (&tasks::MessageKind::Words, tasks::Party::Task(asker), NOTICE)
    );
    assert_eq!(row.question_lines, before);
    story.assert_held_until(None);
    assert_eq!(story.needs(610), []);
}

fn conversation_world(seed: u64, holds: &[core::QuestionHold]) -> (World, u64) {
    question_world_with_obligation(seed, None, None, true, false, None, holds.into())
}

fn end_conversation_run(world: &mut World, task: u64, end: tasks::End) {
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task,
        attempt: run_key(world, task, 0).attempt,
        cumulative: 0,
        end,
    });
}

fn backoff_until(world: &World, conversation: u64) -> Wall {
    let tasks::Phase::Active(tasks::Active::BackingOff { until }) = live_row(world, conversation).phase else {
        panic!("the conversation is backing off");
    };
    until
}

#[test]
fn exhausting_the_conversations_tries_releases_its_question_in_the_hold_decision() {
    let mut story = Story::new(882, &HOLDS);
    assert_eq!(story.needs(610), []);
    let allowance = story.world.env().limits.engine.tasks.retries.run.retries;
    for _ in 0..allowance {
        end_conversation_run(&mut story.world, story.conversation, tasks::End::Failed(tasks::Class::Run));
        let retry = backoff_until(&story.world, story.conversation);
        fire_at(&mut story.world, retry);
    }
    assert!(story.world.env().wall < story.until());
    story.assert_held_until(Some(story.until()));
    end_conversation_run(&mut story.world, story.conversation, tasks::End::Failed(tasks::Class::Run));
    assert!(matches!(
        live_row(&story.world, story.conversation).phase,
        tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Run), .. }
    ));
    story.assert_entry(611);
    story.assert_held_until(None);
}

#[test]
fn a_question_asked_of_a_held_conversation_enters_the_inbox_at_once() {
    let (mut world, conversation) = conversation_world(883, &HOLDS);
    end_conversation_run(&mut world, conversation, tasks::End::Exceeded(EXCEEDED));
    let row = live_row(&world, conversation);
    assert!(matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Exceeded(EXCEEDED), .. }));
    let revision = row.revisions.hold;

    let mut story = Story::ask(world, conversation);
    story.assert_entry(610);
    story.assert_held_until(None);
    request(
        &mut story.world,
        1,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Release { task: conversation, revision, again: None },
        ),
    );
    assert!(matches!(live_row(&story.world, conversation).phase, tasks::Phase::Active(_)));
    story.assert_entry(611);
    story.assert_held_until(None);
}

#[test]
fn a_retry_leaves_the_question_held_until_its_original_bound() {
    let mut story = Story::new(884, &HOLDS);
    let until = story.until();
    let before = run_key(&story.world, story.conversation, 0);
    end_conversation_run(&mut story.world, story.conversation, tasks::End::Failed(tasks::Class::Run));
    let retry = backoff_until(&story.world, story.conversation);
    assert_eq!(story.needs(610), []);
    story.assert_held_until(Some(until));

    fire_at(&mut story.world, retry);
    assert_ne!(run_key(&story.world, story.conversation, 0).attempt, before.attempt);
    story.fire_at(Wall::from_nanos(until.as_nanos() - 1));
    assert_eq!(story.needs(611), []);
    story.fire_at(until);
    story.assert_entry(612);
    story.assert_held_until(None);
}

#[test]
fn a_run_cannot_answer_a_held_question_itself() {
    let mut story = Story::new(876, &HOLDS);
    let key = run_key(&story.world, story.conversation, 2);
    story.world.send(story.world.run_act(
        key,
        ReplyTo::new(Token::new(40_002)),
        Op::Message {
            task: story.asker,
            kind: tasks::MessageKind::Answer { question: story.question },
            words: b"proceed".as_slice().into(),
        },
        None,
    ));
    let (_, answered, part) = story.world.answers.last().expect("named call answer");
    assert_eq!(*answered, key);
    assert_eq!(
        *part,
        core::CallPart::MessageRefused(tasks::Problem::new(
            Some(story.asker),
            tasks::Refusal::PersonAnswers { question: story.question }
        ))
    );
    story.assert_held_until(Some(story.until()));
}

#[test]
fn a_staged_call_names_the_held_question_and_its_asker() {
    let mut story = Story::new(877, &HOLDS);
    let key = run_key(&story.world, story.conversation, 2);
    let connector = jig::Connector(1);
    let name = smith_channel::CallName { activation: key.attempt, completion: key.completion, position: 0 };
    let call = host::Call {
        run: Token::new(key.task),
        attempt: Token::new(key.attempt),
        name: name.encode(&smith_channel::CEILINGS).expect("fixed call name"),
        tool: b"judge".as_slice().into(),
        input: b"{}".as_slice().into(),
        writes: true,
        deadline: Duration::from_secs(2),
        decoded: host::Decoded::Staged {
            completion: key.completion,
            position: 0,
            connector,
            owner: Token::new(51_000),
            recorded: true,
            checks: Box::new([]),
            named_tasks: Box::new([]),
            answers: Some(story.question),
        },
    };
    let env = story.world.env();
    let mut out = Queue::uncapped();
    core::engine::step(
        story.world.domain.engine_mut(),
        &env.with(env.limits.engine),
        core::Event::Host(host::Channel(Token::new(7)), host::In::Call(Box::new(call))),
        &mut out,
    );
    let Some(core::Request::Ask(
        source,
        jig::Ask::Requests(jig::requests::Ask::Call {
            answering: Some(jig::requests::Answering { question, asker: Some(asker) }),
            ..
        }),
    )) = out.pop()
    else {
        panic!("the connector receives the question and its asking task")
    };
    assert_eq!((source, question, asker.task), (connector, story.question, story.asker));
}

#[test]
fn the_person_may_answer_a_held_question_by_number() {
    let mut story = Story::new(878, &HOLDS);
    assert_eq!(story.needs(610), []);
    answer_as_person(&mut story);
    assert!(live_row(&story.world, story.asker).questions.is_empty());
    story.assert_held_until(None);
    assert_eq!(story.needs(611), []);
}

fn answer_as_person(story: &mut Story) {
    request(
        &mut story.world,
        1,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Message {
                task: story.conversation,
                kind: tasks::MessageKind::Answer { question: story.question },
                words: b"my answer".as_slice().into(),
            },
        ),
    );
}

#[test]
fn only_the_first_listing_of_the_conversations_charter_can_hold_a_question() {
    let cases: [&[core::QuestionHold]; 3] = [
        &[],
        &[core::QuestionHold { charter: CHARTER + 1, bound: BOUND }],
        &[core::QuestionHold { charter: CHARTER, bound: Duration::ZERO }, HOLDS[0]],
    ];
    for (seed, holds) in (879..).zip(cases) {
        let mut story = Story::new(seed, holds);
        story.assert_entry(610);
        story.assert_held_until(None);
    }
}
