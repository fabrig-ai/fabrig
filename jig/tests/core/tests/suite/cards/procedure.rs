use super::*;
use jig_domain_contract::ops::Batch;

// The asking delegate fills one ordinary create, as does a later create beside the card.
const BATCH: u32 = 1;
// The procedure can create two agent delegates but cannot delegate to people.
const AGENT_DELEGATES: u32 = 2;
const AGENT_SPEND: u64 = 20;
// The procedure, its two ordinary delegates, and the card fit in one tree.
const PROCEDURE_TREE: u32 = 4;
// One additional live task belongs to the world's initial conversation.
const LIVE: u32 = PROCEDURE_TREE + 1;
// One asking delegate and two person delegates (five reserved entries), plus the
// question and its notice slot and a word to wake the step.
const ROOM_MESSAGES: u32 = 8;
const PROCEDURE_REQUEST: u8 = 65;
const WAKE_COMPLETION: u32 = 2;
const NEW_WORDS: &[u8] = b"A procedure revision that must not commit on refusal";
const ANSWER: &[u8] = b"Use b";

fn card_result_room() -> u32 {
    // One result slot each for the agent and the card, plus the question and its
    // 256-byte answer-notice slot (jig/docs/design/domain/tasks/inbox.md, 1).
    2 * CARD_REPORT + 256 + u32::try_from(QUESTION_WORDS.len()).expect("fixture question size")
}

fn start(seed: u64, tree_tasks: u32, inbox_bytes: u32) -> Story {
    let (config, mut limits) = card_profile(seed, tree_tasks, inbox_bytes);
    limits.engine.tasks.batch = BATCH;
    limits.engine.authority.batch = BATCH;
    limits.engine.tasks.tasks = limits.engine.tasks.tasks.max(LIVE);
    limits.engine.tasks.project_tasks = limits.engine.tasks.project_tasks.max(LIVE);
    limits.engine.tasks.delegates = limits.engine.tasks.delegates.max(PROCEDURE_TREE - 1);
    limits.engine.tasks.inbox_messages = ROOM_MESSAGES;
    let (mut world, _) = question_conversation(seed, config, limits, true, LISTED.into());
    world.hold_procedures = true;
    let mut procedure = jig_test_profile::fixtures::people_member(b"Answer the delegate", AGENT_SPEND * 2);
    procedure.executor = people::TaskExecutor::Procedure { connector: CONNECTOR, code: PROCEDURE_CODE };
    procedure.authority.tools = core::ToolFamilies::JIG.message.0;
    if let Some(wake) = &mut procedure.wake {
        wake.questions = true;
        wake.results = people::ResultsWake::Each;
    }
    procedure.authority.delegation =
        people::Delegation { kinds: Box::new([people::Executor::Charter(CHARTER)]), tasks: AGENT_DELEGATES, depth: 1 };
    request(
        &mut world,
        PROCEDURE_REQUEST,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Create { batch: Batch::People(Box::new([procedure])) },
        ),
    );
    let task = world.procedure_inputs.last().expect("person requested a procedure").3.task;
    let make = make_agent(&world, task, b"Ask the procedure");
    decide(
        &mut world,
        task,
        core::ProcedureStep { ops: Box::new([make]), ..core::ProcedureStep::new(core::StepEnd::Wait) },
    );
    let [asker] = *live_row(&world, task).delegates else {
        panic!("the step made no asking delegate: {:?}", world.domain.step_refused());
    };
    questioned(world, task, asker)
}

fn make_agent(world: &World, procedure: u64, words: &[u8]) -> Op {
    let mut child = member(world, tasks::Executor::Agent { charter: CHARTER }, words);
    child.authority = live_row(world, procedure).authority.clone();
    child.authority.budget.spend = AGENT_SPEND;
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    Op::Create { batch: Batch::Tasks(Box::new([child])) }
}

fn card_step(story: &Story, ops: Box<[Op]>) -> core::ProcedureStep {
    core::ProcedureStep {
        card: Some(core::StepCard { asker: story.asker, question: story.question, words: card_words(story) }),
        ops,
        ..core::ProcedureStep::new(core::StepEnd::Wait)
    }
}

fn card_words(story: &Story) -> Box<[u8]> {
    format!("Change 7 asks (question {}): Which file?", story.question).into_bytes().into_boxed_slice()
}

fn make_card(story: &mut Story) -> u64 {
    let step = card_step(story, Box::new([]));
    decide(&mut story.world, story.conversation, step);
    let [_, task] = *live_row(&story.world, story.conversation).delegates else { panic!("the step made a card") };
    task
}

#[test]
fn a_step_commits_its_card_and_question_link_together() {
    let mut story = start(1160, CARD_TREE_ROOM, card_result_room());
    let before = story.world.commits.len();
    let card = make_card(&mut story);
    let step = story.world.commits[before..]
        .iter()
        .find(|commit| commit.iter().any(|write| live_written(write, card).is_some()))
        .expect("making commit");
    let row = step.iter().rev().find_map(|write| live_written(write, card)).expect("card record");
    let procedure = step
        .iter()
        .rev()
        .find_map(|write| live_written(write, story.conversation))
        .expect("procedure record in the making commit");
    let link = tasks::CardLink { asker: story.asker, question: story.question };
    assert_eq!(row.requester, tasks::Party::Task(story.conversation));
    assert_eq!(row.executor(), tasks::Executor::Person(tasks::PersonAddress::Person(PARTY)));
    assert_eq!(row.funder, tasks::Funder::Task(story.conversation));
    assert_eq!((row.numbers.budget, row.authority.budget.spend), (0, 0));
    assert_eq!(row.authority.delegation, tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 });
    assert_eq!(row.contract, tasks::Contract::Report { words: CARD_REPORT });
    assert_eq!(row.spec.words, card_words(&story));
    assert_eq!(row.card, Some(link));
    let [question] = procedure.question_lines.as_ref() else { panic!("one question at the procedure") };
    let holding = question.holding.as_ref().expect("saved holding");
    assert_eq!(holding.escalated, Some(tasks::AskedAbove::Task(card)));
    assert!(holding.deferral.is_none() && procedure.subscriptions.is_empty());
    assert_eq!(story.world.domain.step_made(), Some((story.conversation, Some(card), [card].as_slice())));
}

#[test]
fn a_procedure_card_keeps_the_question_from_offering_on() {
    let mut story = start(1161, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let card = make_card(&mut story);
    story.world.advance(QUESTION_WAIT.saturating_add(Duration::from_secs(1)));
    story.assert_answerer(tasks::Party::Task(story.conversation));
    assert_eq!(story.needs(610), []);
    let [entry] = inbox_needs(&mut story.world, 611, reads::Group::PersonTasks).try_into().expect("one person task");
    let documents::InboxEntry { task: documents::TaskLink::Live(chip), object, .. } = entry else {
        panic!("live person task")
    };
    assert_eq!((chip.number, object), (card, documents::InboxObject::PersonTask));
}

#[test]
fn answering_the_card_wakes_the_procedure_and_clears_the_link() {
    let mut story = start(1162, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let card = make_card(&mut story);
    let revision = live_row(&story.world, card).revisions.person;
    let starting_steps = story.world.procedure_inputs.len();
    answer_card(&mut story, card, revision, people::PersonResult::Report { words: ANSWER.into() });
    let [(_, _, _, context)] = &story.world.procedure_inputs[starting_steps..] else {
        panic!("one wake for the result")
    };
    assert_eq!(context.task, story.conversation);
    let result = context.inbox.iter().find(|word| word.from == tasks::Party::Task(card)).expect("delegate result");
    assert_eq!(result.kind, tasks::MessageKind::Result(tasks::ResultKind::Report { raised: Box::new([]) }));
    assert_eq!(result.words.as_ref(), ANSWER);
    assert_eq!(holding(&story).escalated, None);
}

#[test]
fn cancelling_the_asker_ends_the_procedure_card_with_it() {
    let mut story = start(1163, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let card = make_card(&mut story);
    let asker = story.asker;
    let before = story.world.commits.len();
    cancel(&mut story, asker, None);
    let step = story.world.commits[before..]
        .iter()
        .find(|commit| {
            commit.iter().any(|write| {
                live_written(write, asker).is_some_and(|row| matches!(row.phase, tasks::Phase::Closing(_)))
            })
        })
        .expect("asker's cancel commit");
    assert!(cancelled_in(step, card));
}

#[test]
fn a_question_offered_on_gets_an_unlinked_person_task() {
    let mut story = start(1164, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    story.world.advance(QUESTION_WAIT.saturating_add(Duration::from_secs(1)));
    let card = make_card(&mut story);
    assert_eq!(live_row(&story.world, card).card, None);
    assert_person_question(&mut story.world, story.asker, story.question, QUESTION_WORDS);
}

#[test]
fn an_already_linked_question_gets_no_second_card_link() {
    let mut story = start(1165, PROCEDURE_TREE, CARD_INBOX_ROOM);
    let original = make_card(&mut story);
    story.world.send(story.world.run_act(
        run_key(&story.world, story.asker, WAKE_COMPLETION),
        ReplyTo::new(Token::new(54_013)),
        Op::Message {
            task: story.conversation,
            kind: tasks::MessageKind::Words,
            words: b"Try again".as_slice().into(),
        },
        None,
    ));
    let step = card_step(&story, Box::new([]));
    decide(&mut story.world, story.conversation, step);
    let [_, _, second] = *live_row(&story.world, story.conversation).delegates else {
        panic!("second person task: {:?}", story.world.domain.step_refused());
    };
    assert_eq!(live_row(&story.world, second).card, None);
    assert_eq!(holding(&story).escalated, Some(tasks::AskedAbove::Task(original)));
}

#[test]
fn a_task_requester_refuses_the_whole_card_step() {
    let (world, conversation, task) = procedure_world(1166, &LISTED);
    let mut world = world;
    let before = live_row(&world, task).clone();
    let decision = core::ProcedureStep {
        words: Some(NEW_WORDS.into()),
        card: Some(core::StepCard { asker: conversation, question: 1, words: CARD_WORDS.into() }),
        ..core::ProcedureStep::new(core::StepEnd::Wait)
    };
    decide(&mut world, task, decision);
    assert_eq!(world.domain.step_refused(), Some((task, Some(task), tasks::Refusal::Reference)));
    assert_eq!(live_row(&world, task), &before);
}

#[test]
fn the_card_follows_the_create_at_the_batch_bound() {
    let mut story = start(1167, PROCEDURE_TREE, CARD_INBOX_ROOM);
    let make = make_agent(&story.world, story.conversation, b"Additional work beside the card");
    let step = card_step(&story, Box::new([make]));
    decide(&mut story.world, story.conversation, step);
    let [_, member, card] = *live_row(&story.world, story.conversation).delegates else {
        panic!("two new delegates: {:?}", story.world.domain.step_refused());
    };
    assert_eq!(live_row(&story.world, member).executor(), tasks::Executor::Agent { charter: CHARTER });
    assert_eq!(
        live_row(&story.world, card).card,
        Some(tasks::CardLink { asker: story.asker, question: story.question })
    );
    assert_eq!(story.world.domain.step_made(), Some((story.conversation, Some(member), [member, card].as_slice())));
}

#[test]
fn a_card_and_create_share_the_available_tree_room() {
    let mut story = start(1168, CARD_TREE_ROOM, CARD_INBOX_ROOM);
    let before = live_row(&story.world, story.conversation).clone();
    let make = make_agent(&story.world, story.conversation, b"Cannot fit alongside the card");
    let step = core::ProcedureStep { words: Some(NEW_WORDS.into()), ..card_step(&story, Box::new([make])) };
    decide(&mut story.world, story.conversation, step);
    assert_eq!(
        story.world.domain.step_refused(),
        Some((story.conversation, Some(story.conversation), tasks::Refusal::Tree))
    );
    assert_eq!(live_row(&story.world, story.conversation), &before);
}

#[test]
fn a_card_step_needs_room_for_its_result() {
    let mut story = start(1169, CARD_TREE_ROOM, card_result_room() - 1);
    let before = live_row(&story.world, story.conversation).clone();
    let step = core::ProcedureStep { words: Some(NEW_WORDS.into()), ..card_step(&story, Box::new([])) };
    decide(&mut story.world, story.conversation, step);
    assert_eq!(
        story.world.domain.step_refused(),
        Some((story.conversation, Some(story.conversation), tasks::Refusal::Busy))
    );
    assert_eq!(live_row(&story.world, story.conversation), &before);
}
