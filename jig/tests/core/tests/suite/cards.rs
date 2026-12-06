//! Conversations that answer their own questions (jig/docs/design/domain/people/cards.md, 2).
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
use jig_domain_core::{self as core, documents, engine::host, reads};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Duration, Queue, ReplyTo, Token, Wall};
use smith_channel::Record;

const CHARTER: u32 = 1;
const LISTED: [u32; 1] = [CHARTER];
const UNLISTED: [u32; 1] = [CHARTER + 1];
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
    fn needs(&mut self, request: u64) -> Vec<documents::InboxEntry> {
        inbox_needs(&mut self.world, request, reads::Group::Questions)
    }

    fn assert_entry(&mut self, request: u64) {
        let [entry] = self.needs(request).try_into().expect("one inbox entry");
        let documents::TaskLink::Live(chip) = entry.task else { panic!("live question subject") };
        assert_eq!(
            (chip.number, entry.object, entry.at),
            (self.conversation, documents::InboxObject::Question { message: self.question }, Some(self.at))
        );
    }

    fn assert_answerer(&self, party: tasks::Party) {
        let [credit] = live_row(&self.world, self.asker).questions.as_ref() else { panic!("one open question") };
        assert_eq!((credit.number, credit.answerer), (self.question, party));
    }

    fn assert_answer(&self, words: &[u8]) {
        let row = live_row(&self.world, self.asker);
        assert!(row.questions.is_empty());
        assert!(row.inbox.iter().any(|word| word.from == tasks::Party::Task(self.conversation)
            && word.eligible
            && word.kind == tasks::MessageKind::Answer { question: self.question }
            && word.words.as_ref() == words));
        let [line] = live_row(&self.world, self.conversation).question_lines.as_ref() else {
            panic!("one retained question")
        };
        let resolution = line.resolution.as_ref().expect("settled with a resolution");
        assert_eq!(resolution.by, tasks::QuestionAnswerer::Task(self.conversation));
        assert_eq!(resolution.notice, None, "no notice for the conversation's own answer");
    }
}

fn conversation_world(seed: u64, charters: &[u32]) -> (World, u64) {
    question_world_with_obligation(seed, None, None, true, false, None, charters.into())
}

fn ask_of_conversation(mut world: World, conversation: u64) -> Story {
    let asker = chat_task(&world);
    assert_eq!(live_row(&world, conversation).executor(), tasks::Executor::Agent { charter: CHARTER });
    let (now, at) = world.clocks();
    world.set_clock(now, at);
    let question = question(&mut world, conversation, 1);
    Story { world, conversation, asker, question, at }
}

#[test]
fn a_listed_conversation_wakes_and_answers_its_own_question() {
    const ANSWER: &str = "Proceed with the work";
    let (mut world, conversation) = conversation_world(870, &LISTED);
    let attempt = run_key(&world, conversation, 0).attempt;
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: conversation,
        attempt,
        cumulative: 0,
        end: tasks::End::Parked,
    });
    assert_eq!(live_row(&world, conversation).phase, tasks::Phase::Active(tasks::Active::Idle));
    let mut story = ask_of_conversation(world, conversation);
    let new_attempt = run_key(&story.world, conversation, 0).attempt;
    assert!(new_attempt > attempt, "an idle conversation wakes on its delegate's question");
    let assigned = story.world.assigned.as_ref().expect("conversation assignment");
    assert_eq!(assigned.task, conversation);
    assert!(
        assigned.messages.iter().any(|word| word.number == story.question && word.kind == tasks::MessageKind::Question)
    );
    story.assert_answerer(tasks::Party::Task(conversation));
    assert_eq!(story.needs(610), []);
    ask(&mut story.world, 611, reads::Read::Frame);
    let reads::Answer::Document(frame) = latest(&story.world) else { panic!("me") };
    let documents::Document::Frame(frame) = frame.as_ref() else { panic!("me document") };
    assert_eq!(frame.need_counts.questions, 0);

    answer_as_person(&mut story);
    assert_eq!(
        story.world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Unknown)))
    );
    story.assert_answerer(tasks::Party::Task(conversation));

    let input =
        format!(r#"{{"target":{},"form":"answer","question":{},"words":"{ANSWER}"}}"#, story.asker, story.question);
    let name = smith_channel::CallName { activation: new_attempt, completion: 1, position: 0 };
    let encoded = name.encode(&smith_channel::CEILINGS).expect("fixed call name");
    story.world.relay_call_from(conversation, new_attempt, &encoded, b"message", input.as_bytes(), true);
    story.assert_answer(ANSWER.as_bytes());
    assert_eq!(story.needs(612), []);
}

#[test]
fn a_staged_call_names_the_asker_and_the_application_answers_as_the_listed_conversation() {
    let (world, conversation) = conversation_world(871, &LISTED);
    let mut story = ask_of_conversation(world, conversation);
    assert_eq!(story.needs(610), []);
    let (key, to) = stage_answer(&mut story);
    story.world.send(root::Event::Engine(core::Event::Hosting(host::Hosting::ApplicationAnswer {
        to,
        key,
        project: PROJECT,
        asker: story.asker,
        question: story.question,
        words: APPLICATION_ANSWER.into(),
    })));
    let (_, answered, part) = story.world.answers.last().expect("the staged answer is admitted");
    assert_eq!(*answered, key);
    assert!(matches!(part, core::CallPart::Sent { .. }), "{part:?}");
    story.assert_answer(APPLICATION_ANSWER);
    assert_eq!(story.needs(611), []);
}

fn stage_answer(story: &mut Story) -> (core::CallKey, ReplyTo) {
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
            to,
            answering: Some(jig::requests::Answering { question, asker: Some(asker) }),
            ..
        }),
    )) = out.pop()
    else {
        panic!("the connector receives the question and its asking task")
    };
    assert_eq!((source, question, asker.task), (connector, story.question, story.asker));
    (key, to)
}

#[test]
fn the_application_can_answer_an_unlisted_conversations_inbox_question() {
    let (world, conversation) = conversation_world(877, &UNLISTED);
    let mut story = ask_of_conversation(world, conversation);
    story.assert_entry(610);
    let key = run_key(&story.world, conversation, 2);
    let part = application_answer(&mut story.world, key, story.asker, story.question);
    assert!(matches!(part, core::CallPart::Sent { .. }), "{part:?}");
    story.assert_answer(APPLICATION_ANSWER);
    assert_eq!(story.needs(611), []);
}

#[test]
fn a_question_already_credited_to_a_person_stays_in_their_inbox_after_restart() {
    const SEED: u64 = 872;
    let (world, conversation) = conversation_world(SEED, &UNLISTED);
    let mut story = ask_of_conversation(world, conversation);
    story.assert_entry(610);
    let (mut configuration, _) = jig_core_world::faults::plan_fixture(SEED);
    configuration.core.person_answers = true;
    configuration.core.answering_charters = LISTED.into();
    // Upgrading a formerly held line drops its hold, not the credit to its person.
    story.world.restart_with(configuration);
    story.assert_entry(611);
}

fn procedure_world(seed: u64, charters: &[u32]) -> (World, u64, u64) {
    // The conversation keeps room for the person's and the procedure's answer notices,
    // as well as the delegate's result and the question itself.
    const INBOX_BYTES: u32 = 1024;
    let (configuration, mut limits) = jig_core_world::faults::plan_fixture(seed);
    limits.engine.tasks.inbox_bytes = INBOX_BYTES;
    let (mut world, conversation) = question_conversation(seed, configuration, limits, true, charters.into());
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
fn a_steps_question_belongs_to_the_listed_conversation() {
    let (world, conversation, asker) = procedure_world(885, &LISTED);
    let mut story = ask_in_step(world, conversation, asker);
    story.assert_answerer(tasks::Party::Task(conversation));
    assert_eq!(story.needs(610), []);
}

#[test]
fn a_steps_question_to_an_unlisted_charter_is_immediate() {
    let (world, conversation, asker) = procedure_world(887, &UNLISTED);
    let mut story = ask_in_step(world, conversation, asker);
    let tasks::Party::Person(person) = live_row(&story.world, conversation).requester else {
        panic!("person requester")
    };
    story.assert_answerer(tasks::Party::Person(person));
    story.assert_entry(610);
}

#[test]
fn a_refused_step_keeps_no_question() {
    let (mut world, conversation, asker) = procedure_world(890, &LISTED);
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
fn a_steps_answer_notice_leaves_the_question_settled() {
    const NOTICE: &[u8] = b"thanks for the answer";
    let (world, conversation, asker) = procedure_world(891, &UNLISTED);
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
    assert_eq!(story.needs(610), []);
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
