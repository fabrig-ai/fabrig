//! Conversations that answer their own questions and make cards (jig/docs/design/domain/people/cards.md, 2–5).
use super::procedure_steps::decide;
use super::read_support::request;
use super::reads::{
    APPLICATION_ANSWER, application_answer, chat_task, inbox_needs, question, question_conversation,
    question_world_with_obligation, run_key,
};
use jig_client::{contract as client, shapes};
use jig_core_world::fixtures::{CONNECTOR, PARTY, PROJECT, delegate, live_row, member};
use jig_core_world::reads::{ask, latest};
use jig_core_world::world::World;
use jig_domain_contract::{self as jig, ops::Op, requests::ApplicationScope};
use jig_domain_core::{self as core, documents, engine::host, reads};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Duration, List, Queue, ReplyTo, Token, Wall};
use smith_channel::Record;

mod procedure;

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
            answering: Some(jig::requests::Answering { question, asker: Some(asker), .. }),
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
        card: None,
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
        card: None,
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
    let decision = core::ProcedureStep {
        card: None,
        notices: Box::new([notice]),
        ..core::ProcedureStep::new(core::StepEnd::Wait)
    };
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

const CARD_WORDS: &[u8] = b"Which result should the work use?";
const CARD_REPORT: u32 = 4096;
// The tree has the conversation, its asking delegate, and one card.
const CARD_TREE_ROOM: u32 = 3;
const CARD_INBOX_ROOM: u32 = 16_384;
const QUESTION_WAIT: Duration = Duration::from_secs(2);
const FIRST_CARD_CALL: u32 = 2;

fn card_profile(seed: u64, tree_tasks: u32, inbox_bytes: u32) -> (root::Config, root::Limits) {
    let (configuration, mut limits) = jig_core_world::faults::plan_fixture(seed);
    limits.engine.tasks.tree_tasks = tree_tasks;
    limits.engine.tasks.result_bytes = CARD_REPORT;
    limits.engine.tasks.inbox_bytes = inbox_bytes;
    limits.engine.waits.question = QUESTION_WAIT;
    (configuration, limits)
}

fn card_world(seed: u64, tree_tasks: u32, inbox_bytes: u32) -> (World, u64) {
    let (configuration, limits) = card_profile(seed, tree_tasks, inbox_bytes);
    question_conversation(seed, configuration, limits, true, LISTED.into())
}

fn start_card(seed: u64, tree_tasks: u32, inbox_bytes: u32) -> Story {
    let (mut world, conversation) = card_world(seed, tree_tasks, inbox_bytes);
    let parent = run_key(&world, conversation, 1);
    let mut child = member(&world, tasks::Executor::Agent { charter: CHARTER }, b"Ask the conversation");
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    delegate(&mut world, (parent.task, parent.attempt), parent.completion, child);
    ask_of_conversation(world, conversation)
}

fn card_call(story: &mut Story, key: core::CallKey, to: ReplyTo) -> core::CallPart {
    let input = story
        .world
        .domain
        .core()
        .run_card(key, to, story.asker, story.question, CARD_WORDS.into())
        .expect("live conversation");
    story.world.send(root::Event::Engine(core::Event::Hosting(input)));
    let (_, answered, part) = story.world.answers.last().expect("named card call answer");
    assert_eq!(key, *answered);
    part.clone()
}

fn card(story: &mut Story) -> u64 {
    let (key, to) = stage_answer(story);
    let core::CallPart::Carded { asker, question, task } = card_call(story, key, to) else {
        panic!("card not made: {:?}", story.world.answers.last());
    };
    assert_eq!((asker, question), (story.asker, story.question));
    task
}

fn holding(story: &Story) -> &tasks::HoldingState {
    live_row(&story.world, story.conversation)
        .question_lines
        .iter()
        .find(|line| line.message == story.question)
        .and_then(|line| line.holding.as_ref())
        .expect("the conversation's holding")
}

fn retained_part(write: &root::Write, key: core::CallKey) -> Option<&core::CallPart> {
    match write {
        root::Write::Save(root::Record::Core(core::Record::Core(core::CoreRecord::Call(call)))) if call.key == key => {
            Some(&call.part)
        }
        _ => None,
    }
}

fn live_written(write: &root::Write, task: u64) -> Option<&tasks::TaskRecord> {
    match write {
        root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) if row.number == task => {
            Some(row)
        }
        _ => None,
    }
}

#[test]
fn a_judged_card_commits_the_person_task_link_and_deferral_together() {
    let mut story = start_card(880, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let key = run_key(&story.world, story.conversation, FIRST_CARD_CALL);
    let task = card(&mut story);
    let link = tasks::CardLink { asker: story.asker, question: story.question };
    let made = &story
        .world
        .commits
        .iter()
        .find(|commit| {
            commit.iter().any(|write| {
                retained_part(write, key)
                    == Some(&core::CallPart::Carded { asker: link.asker, question: link.question, task })
            })
        })
        .expect("the call's commit");
    let row = made
        .iter()
        .rev()
        .find_map(|write| live_written(write, task))
        .expect("person task made in the call's own commit");
    let delegates = made
        .iter()
        .filter(|write| {
            matches!(write,
                root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Delegate(edge))))
                if edge.requester == story.conversation
            )
        })
        .count();
    assert_eq!(delegates, 1, "one new delegate");
    assert_eq!(row.requester, tasks::Party::Task(story.conversation));
    assert_eq!(row.executor(), tasks::Executor::Person(tasks::PersonAddress::Person(PARTY)));
    assert_eq!(row.numbers.budget, 0);
    assert_eq!(row.contract, tasks::Contract::Report { words: CARD_REPORT });
    assert_eq!(row.spec.words.as_ref(), CARD_WORDS);
    assert_eq!(row.card, Some(link));
    let conversation = made
        .iter()
        .rev()
        .find_map(|write| live_written(write, story.conversation))
        .expect("holding saved in the call's own commit");
    let [position] = conversation.question_lines.as_ref() else { panic!("one question held") };
    let kept_holding = position.holding.as_ref().expect("holding saved with card");
    assert_eq!(kept_holding.escalated, Some(tasks::AskedAbove::Task(task)));
    let deferral = kept_holding.deferral.as_ref().expect("deferred with the card");
    assert_eq!(deferral.until, tasks::DeferUntil::Task { task });
    assert_eq!(deferral.words.as_ref(), format!("asked your person as task {task}").as_bytes());
    assert!(conversation.subscriptions.iter().any(|watch| {
        Some(watch.number) == deferral.condition
            && watch.kind == tasks::SubscriptionKind::Task { target: task, held: false, result: true }
    }));
    assert_eq!(story.world.domain.core().live_cards(story.conversation).as_slice(), &[task]);
    assert_eq!(story.world.domain.core().card_link(task), Some(link));
    assert_eq!(story.needs(610), []);
    let [inbox] =
        inbox_needs(&mut story.world, 611, reads::Group::PersonTasks).try_into().expect("one card in the inbox");
    let inbox: documents::InboxEntry = inbox;
    let documents::TaskLink::Live(chip) = inbox.task else { panic!("live card") };
    assert_eq!((chip.number, inbox.object), (task, documents::InboxObject::PersonTask));

    story.world.advance(QUESTION_WAIT);
    let waits = story.world.domain.core().waits(story.asker);
    let wait = waits
        .own
        .iter()
        .find(|wait| wait.object == core::WaitObject::Question { number: link.question, answerer: story.conversation })
        .expect("at the old bound the question stays with the conversation");
    assert_eq!(wait.bound, core::Bound::None(core::Unbounded::Behind(task)));
    assert_eq!(story.needs(612), []);
}

fn refuse(story: &mut Story, completion: u32, why: core::CardRefusal) {
    let before = live_row(&story.world, story.conversation).clone();
    let cards = story.world.domain.core().live_cards(story.conversation);
    let key = run_key(&story.world, story.conversation, completion);
    let to = ReplyTo::new(Token::new(54_000 + u64::from(completion)));
    let expected = core::CallPart::CardRefused { question: story.question, why };
    assert_eq!(card_call(story, key, to), expected);
    let after = live_row(&story.world, story.conversation);
    assert_eq!(
        (&after.delegates, &after.subscriptions, &after.question_lines, after.made),
        (&before.delegates, &before.subscriptions, &before.question_lines, before.made)
    );
    assert_eq!(story.world.domain.core().live_cards(story.conversation), cards);
    let stored = root::Key::Core(core::Key::Core(core::CoreKey::Call(key)));
    let Some(root::Record::Core(core::Record::Core(core::CoreRecord::Call(call)))) =
        story.world.store.rows.get(&stored)
    else {
        panic!("the refusal is retained")
    };
    assert_eq!(call.part, expected);
}

#[test]
fn a_conversation_requested_by_a_task_cannot_make_a_card() {
    let (mut world, parent) = card_world(881, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let key = run_key(&world, parent, 1);
    let mut child = member(&world, tasks::Executor::Agent { charter: CHARTER }, b"A conversation without a person");
    child.flags.conversation = true;
    let conversation = delegate(&mut world, (key.task, key.attempt), key.completion, child);
    let mut story = Story { world, conversation, asker: parent, question: 1, at: Wall::EPOCH };
    assert_eq!(live_row(&story.world, conversation).requester, tasks::Party::Task(parent));
    refuse(&mut story, FIRST_CARD_CALL, core::CardRefusal::NoPerson);
}

fn cancel(story: &mut Story, task: u64, grace: Option<Duration>) {
    request(
        &mut story.world,
        41,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Cancel { task, reason: b"Stop this work".as_slice().into(), grace },
        ),
    );
    assert_eq!(story.world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::Cancelled { task })));
}

#[test]
fn a_conversation_closing_with_a_grace_refuses_a_card() {
    let mut closing = start_card(882, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let conversation = closing.conversation;
    cancel(&mut closing, conversation, Some(Duration::from_secs(5)));
    refuse(&mut closing, FIRST_CARD_CALL, core::CardRefusal::Closing);
}

#[test]
fn a_held_conversation_refuses_a_card() {
    let mut held = start_card(883, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    held.world.send(root::Event::CoreForTest(core::test_access::CoreEvent::Tasks(tasks::Event::HoldTask {
        task: held.conversation,
        why: tasks::Hold::Stopped,
    })));
    refuse(&mut held, FIRST_CARD_CALL, core::CardRefusal::Held);
}

fn settle(story: &mut Story, completion: u32) -> core::CallKey {
    let key = run_key(&story.world, story.conversation, completion);
    let part = application_answer(&mut story.world, key, story.asker, story.question);
    assert!(matches!(part, core::CallPart::Sent { .. }), "{part:?}");
    story.assert_answer(APPLICATION_ANSWER);
    key
}

#[test]
fn a_settled_question_cannot_get_a_card() {
    let mut answered = start_card(884, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    settle(&mut answered, FIRST_CARD_CALL);
    refuse(&mut answered, 3, core::CardRefusal::NotOpen);
}

#[test]
fn a_question_offered_on_cannot_get_a_card_here() {
    let mut passed = start_card(885, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    passed.world.advance(QUESTION_WAIT);
    let credit = &live_row(&passed.world, passed.asker).questions[0];
    assert!(credit.offer.is_some(), "the question was offered on at its usual bound");
    refuse(&mut passed, FIRST_CARD_CALL, core::CardRefusal::NotHeld);
}

#[test]
fn an_existing_card_refuses_another_for_the_same_question() {
    let mut story = start_card(886, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let task = card(&mut story);
    refuse(&mut story, 3, core::CardRefusal::Linked { to: tasks::AskedAbove::Task(task) });
}

#[test]
fn a_card_requires_tree_room_and_combined_room_for_its_result_and_watch() {
    const FULL_TREE: u32 = 2;
    // Two delegate results fit by themselves, but not with the additional watch.
    const RESULT_ONLY_ROOM: u32 = 2 * CARD_REPORT + 512;
    for (seed, tree_tasks, inbox_bytes) in [(887, FULL_TREE, CARD_INBOX_ROOM), (888, CARD_TREE_ROOM, RESULT_ONLY_ROOM)]
    {
        let mut story = start_card(seed, tree_tasks, inbox_bytes);
        refuse(&mut story, FIRST_CARD_CALL, core::CardRefusal::Room);
    }
}

#[test]
fn a_question_from_a_reference_gets_a_card_without_a_deferral() {
    let (mut world, conversation) = card_world(889, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let intent = world.initial_ask.clone();
    request(&mut world, 42, intent);
    let asker = chat_task(&world);
    assert_ne!(asker, conversation);
    let mut row = live_row(&world, asker).clone();
    assert_eq!(row.requester, tasks::Party::Person(PARTY));
    row.references = Box::new([conversation]);
    super::passed_messages::seed_row(&mut world, row);
    world.restart_current();
    let key = run_key(&world, asker, 1);
    world.send(world.run_act(
        key,
        ReplyTo::new(Token::new(54_010)),
        Op::Message {
            task: conversation,
            kind: tasks::MessageKind::Question,
            words: b"May I use your result?".as_slice().into(),
        },
        None,
    ));
    let (_, _, core::CallPart::Sent { message: question, .. }) =
        world.answers.last().expect("reference question admitted")
    else {
        panic!("question not asked: {:?}", world.answers.last());
    };
    let (question, (_, at)) = (*question, world.clocks());
    let mut story = Story { world, conversation, asker, question, at };
    story.assert_answerer(tasks::Party::Task(conversation));
    let key = run_key(&story.world, conversation, FIRST_CARD_CALL);
    let core::CallPart::Carded { task, .. } = card_call(&mut story, key, ReplyTo::new(Token::new(54_011))) else {
        panic!("a question without a bound still gets a card");
    };
    assert_eq!(holding(&story).escalated, Some(tasks::AskedAbove::Task(task)));
    assert!(holding(&story).deferral.is_none());
    assert!(live_row(&story.world, conversation).subscriptions.is_empty());
}

fn answer_card(story: &mut Story, task: u64, revision: u64, result: people::PersonResult) {
    request(
        &mut story.world,
        43,
        people::PartyIntent::one(ApplicationScope::Project(PROJECT), Op::AnswerPerson { task, revision, result }),
    );
}

fn cancelled_in(commit: &[root::Write], task: u64) -> bool {
    commit.iter().any(|write| {
        matches!(write,
            root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row))))
            if row.number == task && matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Cancelled { .. }))
        )
    })
}

#[test]
fn settling_the_question_cancels_the_card_in_that_commit() {
    let mut story = start_card(890, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let task = card(&mut story);
    let revision = live_row(&story.world, task).revisions.person;
    let key = settle(&mut story, 3);
    let commit = story
        .world
        .commits
        .iter()
        .find(|commit| commit.iter().any(|write| retained_part(write, key).is_some()))
        .expect("answer's own commit");
    assert!(cancelled_in(commit, task));
    assert!(story.world.domain.core().live_cards(story.conversation).is_empty());
    answer_card(&mut story, task, revision, people::PersonResult::Report { words: CARD_WORDS.into() });
    assert!(
        matches!(
            story.world.people_answers.last(),
            Some(people::Reply::Outcome(people::Outcome::Refused(jig::ops::Refused {
                why: jig::ops::Why::Refusal(people::Refusal::Ended { .. }),
                ..
            })))
        ),
        "late answer: {:?}",
        story.world.people_answers.last()
    );
}

#[test]
fn cancelling_the_asker_cancels_its_card_without_waiting_for_its_run() {
    let mut story = start_card(891, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let task = card(&mut story);
    let asker = story.asker;
    let start = story.world.commits.len();
    cancel(&mut story, asker, None);
    let commit = story.world.commits[start..]
        .iter()
        .find(|commit| {
            commit.iter().any(|write| {
                live_written(write, asker).is_some_and(|row| matches!(row.phase, tasks::Phase::Closing(_)))
            })
        })
        .expect("the asker's cancel commit");
    assert!(cancelled_in(commit, task));
}

fn answer_and_hear_card(story: &mut Story, words: &[u8], result: people::PersonResult) -> u64 {
    let task = card(story);
    let revision = live_row(&story.world, task).revisions.person;
    let attempt = run_key(&story.world, story.conversation, 0).attempt;
    story.world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: story.conversation,
        attempt,
        cumulative: 0,
        end: tasks::End::Parked,
    });
    assert_eq!(live_row(&story.world, story.conversation).phase, tasks::Phase::Active(tasks::Active::Idle));
    answer_card(story, task, revision, result);
    assert_eq!(
        story.world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::PersonAnswered { task }))
    );
    let next = story.world.assignment();
    assert_eq!(next.task, story.conversation);
    assert!(next.attempt > attempt);
    assert!(next.messages.iter().any(|word| matches!(word.kind, tasks::MessageKind::Result(_))
        && word.from == tasks::Party::Task(task)
        && word.words.as_ref() == words));
    assert!(next.messages.iter().any(|word| word.kind == tasks::MessageKind::DeferralMet { question: story.question }));
    assert_eq!(holding(story).escalated, None);
    assert!(story.world.domain.core().live_cards(story.conversation).is_empty());
    story.assert_answerer(tasks::Party::Task(story.conversation));
    task
}

#[test]
fn a_card_answer_wakes_the_conversation_to_answer_its_question() {
    const ANSWER: &[u8] = b"Use the first result";
    let mut story = start_card(892, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let task = answer_and_hear_card(&mut story, ANSWER, people::PersonResult::Report { words: ANSWER.into() });
    let ended = super::jobs::ended(&story.world, task);
    assert_eq!(
        ended.phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: ANSWER.into()
        }))
    );
    settle(&mut story, 3);
}

#[test]
fn a_declined_card_fails_and_leaves_the_question_with_its_conversation() {
    const DECLINE: &[u8] = b"Cannot be done";
    let mut story = start_card(893, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let task = answer_and_hear_card(&mut story, DECLINE, people::PersonResult::Failure { reason: DECLINE.into() });
    let ended = super::jobs::ended(&story.world, task);
    assert_eq!(ended.phase, tasks::Phase::Ended(tasks::Ending::Failed { reason: DECLINE.into() }));
}

const CLOSE_REASON: &[u8] = b"Close this conversation";
const REFERENCE_WORDS: &[u8] = b"May I use your result?";
const PERSON_ANSWER: &[u8] = b"Yes, use the result";
const CLOSE_GRACE: Duration = Duration::from_secs(5);

fn closing_world(seed: u64) -> (World, u64) {
    const CLOSE_TREE_ROOM: u32 = 5;
    // Leave room for the card, its result watch, two questions and ordinary delegates.
    const CLOSE_INBOX_ROOM: u32 = 32_768;
    let (mut configuration, mut limits) = card_profile(seed, CLOSE_TREE_ROOM, CLOSE_INBOX_ROOM);
    configuration.core.grants =
        Box::new([people::ActGrant { connector: CONNECTOR, may: Box::new([people::ActKind::Close]) }]);
    limits.engine.tasks.inbox_messages = 24;
    limits.engine.people.operations = 4;
    let policy = &mut configuration.core.seed_projects[0].policy.policy;
    for delegation in [
        &mut configuration.core.defaults.rules.ceiling.delegation,
        &mut policy.ceiling.delegation,
        &mut policy.roles[0].authority.delegation,
    ] {
        let mut kinds = delegation.kinds.to_vec();
        kinds.push(jig_domain_authority::Executor::Procedure(core::GATHERING));
        delegation.kinds = kinds.into_boxed_slice();
    }
    limits.engine.authority.executors = 3;
    limits.engine.tasks.executor_kinds = 3;
    limits.engine.documents.executors = 3;
    question_conversation(seed, configuration, limits, true, LISTED.into())
}

fn shaped_close(world: &mut World, conversation: u64, delegates: &[shapes::Delegate]) -> people::PartyIntent {
    ask(world, 640, reads::Read::Frame);
    let reads::Answer::Document(doc) = latest(world) else { panic!("me") };
    let documents::Document::Frame(frame) = doc.as_ref() else { panic!("me document") };
    let limits = crate::amendment_funding::client_limits();
    let core::settings::Value::Model(model) =
        world.domain.settings().value(core::settings::Setting::Model(1)).expect("scripted model")
    else {
        panic!("model setting")
    };
    let models = jig_protocol_engine_clients::translate::llm::catalogue(std::slice::from_ref(model.as_ref()));
    let wire =
        jig_protocol_engine_clients::translate::owner::frame(frame, Wall::from_nanos(u64::MAX), &models, limits.wire())
            .expect("frame translates");
    let me = jig_client_protocol_link::translate::documents::frame(wire, &limits).expect("frame decodes");
    let reason = client::Text::new(CLOSE_REASON.into(), me.words_bytes).expect("reason fits");
    let client::Ask::Compound { project, operations } =
        shapes::close_chat(&me, PROJECT, conversation, delegates, reason).expect("close offered")
    else {
        panic!("close compound")
    };
    let mut ops = List::with_capacity(operations.len());
    for op in operations.into_boxed() {
        let op = match op {
            client::Operation::Cancel { task, reason, grace, .. } => {
                Op::Cancel { task, grace, reason: reason.into_bytes() }
            }
            client::Operation::Move { task, reason, .. } => Op::Move { task, reason: reason.into_bytes() },
            other => panic!("not a close operation: {other:?}"),
        };
        ops.push(op).expect("one operation per helper operation");
    }
    people::PartyIntent { scope: ApplicationScope::Project(project), ops, compound: true }
}

fn reference_asker(world: &mut World, conversation: u64) -> u64 {
    // Moving a delegate leaves a reference to its former requester, but the
    // delegate is no longer among the tasks that closing the conversation ends.
    let mut member = jig_test_profile::fixtures::people_member(b"Work that knows the conversation", 20);
    member.authority.tools = core::ToolFamilies::JIG.message.0;
    let asker = party_delegate(world, 42, conversation, member);
    request(
        world,
        43,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Move { task: asker, reason: b"Keep this work independently".as_slice().into() },
        ),
    );
    let row = live_row(world, asker);
    assert_eq!(row.requester, tasks::Party::Person(PARTY), "{:?}", world.people_answers.last());
    assert!(row.references.contains(&conversation));
    asker
}

fn party_delegate(world: &mut World, key: u8, requester: u64, member: people::Member) -> u64 {
    request(
        world,
        key,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Delegate { task: requester, batch: Box::new([member]) },
        ),
    );
    let Some(people::Reply::Outcome(people::Outcome::Created { first, .. })) = world.people_answers.last() else {
        panic!("party delegates: {:?}", world.people_answers.last());
    };
    *first
}

fn ask_from(world: &mut World, asker: u64, target: u64, completion: u32, words: &[u8]) -> u64 {
    world.send(world.run_act(
        run_key(world, asker, completion),
        ReplyTo::new(Token::new(54_012)),
        Op::Message { task: target, kind: tasks::MessageKind::Question, words: words.into() },
        None,
    ));
    super::passed_messages::sent(world)
}

const QUESTION_WORDS: &[u8] = b"original question?";

fn questioned(mut world: World, conversation: u64, asker: u64) -> Story {
    let question = ask_from(&mut world, asker, conversation, 1, QUESTION_WORDS);
    let (_, at) = world.clocks();
    Story { world, conversation, asker, question, at }
}

fn assert_person_question(world: &mut World, asker: u64, question: u64, words: &[u8]) {
    let entries = inbox_needs(world, 641, reads::Group::Questions);
    let entry = entries
        .iter()
        .find(|entry| entry.object == documents::InboxObject::Question { message: question })
        .expect("question in the person's inbox");
    let documents::TaskLink::Live(chip) = &entry.task else { panic!("live question link") };
    assert_eq!(chip.number, asker);
    ask(world, 642, reads::Read::Question { task: asker, message: question });
    let reads::Answer::Document(doc) = latest(world) else { panic!("question read: {:?}", latest(world)) };
    let documents::Document::Question(doc) = doc.as_ref() else { panic!("question") };
    assert_eq!(doc.words.bytes.as_ref(), words);
}

fn answer_closed_question(world: &mut World, asker: u64, question: u64) {
    request(
        world,
        44,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Message { task: asker, kind: tasks::MessageKind::Answer { question }, words: PERSON_ANSWER.into() },
        ),
    );
    let row = live_row(world, asker);
    assert!(
        !row.questions.iter().any(|credit| credit.number == question),
        "person's answer: {:?}",
        world.people_answers.last()
    );
    assert!(
        row.inbox
            .iter()
            .any(|word| word.kind == tasks::MessageKind::Answer { question } && word.words.as_ref() == PERSON_ANSWER)
    );
}

fn rehomed_in(decision: &[root::Write], asker: u64, question: u64) -> bool {
    decision.iter().any(|write| {
        live_written(write, asker).is_some_and(|row| {
            row.questions
                .iter()
                .any(|credit| credit.number == question && credit.answerer == tasks::Party::Person(PARTY))
        })
    })
}

#[test]
fn a_persons_close_rehomes_questions_of_survivors_and_leaves_no_card() {
    for fate in [shapes::Fate::Cancel, shapes::Fate::Move] {
        let (mut world, conversation) = closing_world(894);
        let asker = reference_asker(&mut world, conversation);
        let parent = run_key(&world, conversation, 1);
        let child = member(&world, tasks::Executor::Agent { charter: CHARTER }, b"Ask the conversation");
        let delegate = delegate(&mut world, (parent.task, parent.attempt), parent.completion, child);
        let mut story = questioned(world, conversation, delegate);
        let card = card(&mut story);
        let question = ask_from(&mut story.world, asker, conversation, 1, REFERENCE_WORDS);
        assert_eq!(story.needs(643), []);
        let close = shaped_close(&mut story.world, conversation, &[shapes::Delegate { task: delegate, fate }]);
        let before = story.world.commits.len();
        request(&mut story.world, 45, close);
        assert!(
            matches!(
                story.world.people_answers.last(),
                Some(people::Reply::Outcome(people::Outcome::Compound { operations: 2, .. }))
            ),
            "{:?}",
            story.world.people_answers.last()
        );
        let decision = &story.world.commits[before];
        assert!(cancelled_in(decision, card));
        assert!(rehomed_in(decision, asker, question));
        assert_eq!(rehomed_in(decision, delegate, story.question), fate == shapes::Fate::Move);
        if fate == shapes::Fate::Move {
            assert_person_question(&mut story.world, delegate, story.question, b"original question?");
        } else {
            assert!(story.world.domain.core().tasks.open_question(story.question).is_none());
        }
        assert_person_question(&mut story.world, asker, question, REFERENCE_WORDS);
        answer_closed_question(&mut story.world, asker, question);
    }
}

#[test]
fn a_card_move_is_not_offered_even_as_part_of_a_close() {
    let mut story = start_card(895, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let card = card(&mut story);
    let single = people::PartyIntent::one(
        ApplicationScope::Project(PROJECT),
        Op::Move { task: card, reason: CLOSE_REASON.into() },
    );
    let compound = shaped_close(
        &mut story.world,
        story.conversation,
        &[shapes::Delegate { task: card, fate: shapes::Fate::Move }],
    );
    let before = live_row(&story.world, story.conversation).clone();
    for (key, intent, at) in [(45, single, None), (46, compound, Some(0))] {
        request(&mut story.world, key, intent);
        assert_eq!(
            story.world.people_answers.last(),
            Some(&people::Reply::Outcome(people::Outcome::refused_at(at, people::Refusal::NotOffered)))
        );
        assert_eq!(live_row(&story.world, story.conversation), &before);
        assert_eq!(live_row(&story.world, card).requester, tasks::Party::Task(story.conversation));
    }
}

fn person_funded(world: &mut World, conversation: u64, mut work: people::Member) -> u64 {
    use super::application_delegates::{party_part, party_recipe, party_work};
    let start = party_recipe(b"start", &work);
    party_work(&mut work, b"keep-working", Box::new([start]));
    let result = party_part(world, 93, 0, Op::Delegate { task: conversation, batch: Box::new([work]) });
    let people::Outcome::Created { first, .. } = result else { panic!("person-funded work: {result:?}") };
    assert!(matches!(live_row(world, first).funder, tasks::Funder::Pool { person: PARTY, .. }));
    first
}

#[test]
fn a_deployments_close_moves_person_funded_work_and_rehomes_the_questions() {
    let (mut world, conversation) = closing_world(896);
    let reference = reference_asker(&mut world, conversation);
    let mut work = jig_test_profile::fixtures::people_member(b"save this work", 20);
    work.authority.tools = core::ToolFamilies::JIG.message.0;
    let asker = person_funded(&mut world, conversation, work);
    let mut story = questioned(world, conversation, asker);
    let card = card(&mut story);
    let question = ask_from(&mut story.world, reference, conversation, 1, REFERENCE_WORDS);
    let mut other = member(
        &story.world,
        tasks::Executor::Procedure { connector: CONNECTOR, code: PROCEDURE_CODE },
        b"cancel this work",
    );
    other.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let parent = run_key(&story.world, conversation, 3);
    let ordinary = delegate(&mut story.world, (parent.task, parent.attempt), parent.completion, other);
    let before = story.world.commits.len();
    super::deployment_acts::act(&mut story.world, 95, super::deployment_acts::close(conversation, PROJECT, None));
    assert!(
        matches!(story.world.act_answers.last(), Some((_, people::Outcome::Compound { operations: 4, .. }))),
        "{:?}",
        story.world.act_answers.last()
    );
    let decision = &story.world.commits[before];
    assert!(cancelled_in(decision, card));
    assert!(
        cancelled_in(decision, ordinary)
            || decision.iter().any(|write| live_written(write, ordinary).is_some_and(|row| matches!(
                row.phase,
                tasks::Phase::Closing(tasks::Closing { ending: tasks::Ending::Cancelled { .. }, .. })
            )))
    );
    assert!(rehomed_in(decision, reference, question));
    assert!(rehomed_in(decision, asker, story.question));
    assert_eq!(live_row(&story.world, asker).requester, tasks::Party::Person(PARTY));
    assert_person_question(&mut story.world, reference, question, REFERENCE_WORDS);
    assert_person_question(&mut story.world, asker, story.question, b"original question?");
    answer_closed_question(&mut story.world, reference, question);
}

#[test]
fn moving_a_gathering_alone_does_not_leave_its_delegates_question_at_the_closing_chat() {
    let (mut world, conversation) = closing_world(897);
    let mut work = jig_test_profile::fixtures::people_member(b"gather", 100);
    work.executor = people::TaskExecutor::Procedure { connector: core::RECURRING, code: core::GATHERING };
    work.flags.ended_by = people::EndedBy::Requester;
    work.authority.delegation =
        people::Delegation { kinds: Box::new([people::Executor::Charter(CHARTER)]), tasks: 2, depth: 1 };
    work.authority.tools = core::ToolFamilies::JIG.message.0;
    let gathering = person_funded(&mut world, conversation, work);
    let mut child = jig_test_profile::fixtures::people_member(b"ask from within the gathering", 20);
    child.authority.tools = core::ToolFamilies::JIG.message.0;
    let asker = party_delegate(&mut world, 47, gathering, child);
    let question = ask_from(&mut world, asker, gathering, 1, REFERENCE_WORDS);
    let credit = &live_row(&world, asker).questions[0];
    assert_eq!(credit.asked, tasks::Party::Task(conversation));
    assert_eq!(credit.passed, Some(tasks::Passed { task: gathering, requester: false }));
    assert_eq!(inbox_needs(&mut world, 643, reads::Group::Questions), []);
    let close =
        shaped_close(&mut world, conversation, &[shapes::Delegate { task: gathering, fate: shapes::Fate::Move }]);
    let before = world.commits.len();
    request(&mut world, 45, close);
    assert!(rehomed_in(&world.commits[before], asker, question));
    assert_eq!(live_row(&world, asker).requester, tasks::Party::Task(gathering));
    assert_eq!(live_row(&world, gathering).requester, tasks::Party::Person(PARTY));
    assert_person_question(&mut world, asker, question, REFERENCE_WORDS);
    answer_closed_question(&mut world, asker, question);
}

#[test]
fn grace_cancels_the_card_clears_its_holding_and_sends_new_questions_to_the_person() {
    let (mut world, conversation) = closing_world(898);
    let reference = reference_asker(&mut world, conversation);
    let parent = run_key(&world, conversation, 1);
    let child = member(&world, tasks::Executor::Agent { charter: CHARTER }, b"Ask the conversation");
    let asker = delegate(&mut world, (parent.task, parent.attempt), parent.completion, child);
    let mut story = questioned(world, conversation, asker);
    let card = card(&mut story);
    let watch = holding(&story).deferral.as_ref().and_then(|d| d.condition).expect("card watch armed");
    let before = story.world.commits.len();
    cancel(&mut story, conversation, Some(CLOSE_GRACE));
    let decision = &story.world.commits[before];
    assert!(cancelled_in(decision, card));
    assert!(rehomed_in(decision, story.asker, story.question));
    let row = live_row(&story.world, conversation);
    assert!(row.grace.is_some());
    assert!(!row.subscriptions.iter().any(|subscription| subscription.number == watch));
    assert!(!row.question_lines.iter().any(|line| line.message == story.question));
    assert!(story.world.domain.core().tasks.question_holding(story.asker, story.question).is_none());
    refuse(&mut story, 3, core::CardRefusal::Closing);
    let question = ask_from(&mut story.world, reference, conversation, 1, REFERENCE_WORDS);
    assert_person_question(&mut story.world, reference, question, REFERENCE_WORDS);
    answer_closed_question(&mut story.world, reference, question);
}

#[test]
fn closing_a_listed_conversation_with_no_person_ends_its_questions() {
    let (mut world, asker) = card_world(899, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let key = run_key(&world, asker, 1);
    let mut child = member(&world, tasks::Executor::Agent { charter: CHARTER }, b"A conversation without a person");
    child.flags.conversation = true;
    let conversation = delegate(&mut world, (key.task, key.attempt), key.completion, child);
    let question = ask_from(&mut world, asker, conversation, 2, REFERENCE_WORDS);
    let mut story = Story { world, conversation, asker, question, at: Wall::EPOCH };
    story.assert_answerer(tasks::Party::Task(conversation));
    cancel(&mut story, conversation, None);
    assert!(live_row(&story.world, asker).questions.is_empty());
    assert!(
        live_row(&story.world, asker)
            .inbox
            .iter()
            .any(|word| word.kind == tasks::MessageKind::QuestionEnded { question })
    );
    assert_eq!(story.needs(643), []);
}

#[test]
fn a_conversation_held_past_its_tries_keeps_the_question_until_its_bound() {
    let seed = 900;
    let (configuration, mut limits) = jig_core_world::faults::plan_fixture(seed);
    limits.engine.tasks.retries.permanent.retries = 0;
    limits.engine.waits.question = QUESTION_WAIT;
    let (mut world, conversation) = question_conversation(seed, configuration, limits, true, LISTED.into());
    let parent = run_key(&world, conversation, 1);
    let child = member(&world, tasks::Executor::Agent { charter: CHARTER }, b"Ask the conversation");
    let asker = delegate(&mut world, (parent.task, parent.attempt), parent.completion, child);
    let mut story = questioned(world, conversation, asker);
    let attempt = run_key(&story.world, conversation, 0).attempt;
    story.world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: conversation,
        attempt,
        cumulative: 0,
        end: tasks::End::Failed(tasks::Class::Permanent),
    });
    assert!(matches!(
        live_row(&story.world, conversation).phase,
        tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Permanent), .. }
    ));
    story.assert_answerer(tasks::Party::Task(conversation));
    assert_eq!(story.needs(643), []);
    story.world.advance(QUESTION_WAIT);
    assert!(!story.needs(644).is_empty(), "the normal question bound still offers it on");
}

#[test]
fn a_question_offered_to_the_closing_conversation_is_rehomed_too() {
    let (mut world, conversation) = closing_world(901);
    let parent = run_key(&world, conversation, 1);
    let mut middle = member(&world, tasks::Executor::Agent { charter: CHARTER }, b"First holder");
    middle.authority.budget.spend = 40;
    let holder = delegate(&mut world, (parent.task, parent.attempt), parent.completion, middle);
    let mut child = jig_test_profile::fixtures::people_member(b"Ask the first holder", 10);
    child.authority.tools = core::ToolFamilies::JIG.message.0;
    let asker = party_delegate(&mut world, 47, holder, child);
    let question = ask_from(&mut world, asker, holder, 1, REFERENCE_WORDS);
    world.advance(QUESTION_WAIT);
    let ticket = world.domain.core().tasks.open_question(question).expect("question open");
    assert_eq!(ticket.first, tasks::QuestionAnswerer::Task(holder));
    assert_eq!(ticket.holder, Some(tasks::EscalationHolder::Task(conversation)));
    let close = shaped_close(&mut world, conversation, &[shapes::Delegate { task: holder, fate: shapes::Fate::Move }]);
    let before = world.commits.len();
    request(&mut world, 45, close);
    assert!(rehomed_in(&world.commits[before], asker, question));
    assert_eq!(live_row(&world, asker).requester, tasks::Party::Task(holder));
    assert_person_question(&mut world, asker, question, REFERENCE_WORDS);
    answer_closed_question(&mut world, asker, question);
}

#[test]
fn a_grace_does_not_repoint_an_unlisted_conversations_questions() {
    let (world, conversation) = conversation_world(902, &UNLISTED);
    let mut story = ask_of_conversation(world, conversation);
    story.assert_entry(643);
    cancel(&mut story, conversation, Some(CLOSE_GRACE));
    let row = live_row(&story.world, story.asker);
    assert_eq!(row.questions[0].asked, tasks::Party::Task(conversation));
    assert!(row.questions[0].offer.is_none());
    story.assert_entry(644);
}
