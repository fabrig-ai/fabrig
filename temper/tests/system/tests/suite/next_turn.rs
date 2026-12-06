//! Provider requests follow a started chat's picker choice on its next turn.
//! Contract: jig/docs/design/domain/tasks/changes.md; smith/docs/design/domain/session-context.md, 1.2.
use jig_domain_core::{CoreRecord, Record as CoreRow};
use jig_domain_tasks as tasks;
use skein_fake_llm_domain::api::{Part, Query, Script, ToolChoice};
use temper_engine_domain::Record;
use temper_system_world::composed::{World, call, text_script};

const FIRST_REPLY: &[u8] = b"The first answer on model A.";
const NEXT_WORDS: &[u8] = b"Explain the next choice, please.";
const NEXT_REPLY: &[u8] = b"The next answer is ready.";
// The first activation makes one answer; changing the model adds one summary before the next answer.
const FIRST_REQUESTS: usize = 1;
const CHANGED_REQUESTS: usize = 2;
const TWO_ASSIGNMENTS: usize = 2;

fn listening() -> World {
    let mut world = World::chat_on_two_models(960, text_script(FIRST_REPLY));
    world.until_listening();
    world
}

fn listening_result_chat() -> World {
    let mut world = World::result_chat_on_two_models(963, text_script(FIRST_REPLY));
    world.until_listening();
    assert!(world.next_turn_task().flags.result_conversation());
    world
}

fn occurrences(query: &Query, words: &[u8]) -> usize {
    query
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .map(|part| match part {
            Part::Text { text } => super::text::occurrences(text, words),
            Part::ToolCall { .. } | Part::ToolOutput { .. } | Part::Opaque { .. } => 0,
        })
        .sum()
}

fn healthy(world: &World) {
    assert_eq!(world.next_turn_task().tries(), tasks::Tries::NONE);
    no_failed_runs(world);
}

fn no_failed_runs(world: &World) {
    for row in world.store.rows.values() {
        if let Record::Core(CoreRow::Core(CoreRecord::Terminal(terminal))) = row {
            assert!(!matches!(terminal.end, tasks::End::Failed(_)), "{terminal:?}");
        }
    }
}

fn changed_answer(mut world: World) {
    let first_attempt = world.assignment().attempt;
    world.pick(1, Some(1), [61; 16]);
    world.say_again(NEXT_WORDS, text_script(NEXT_REPLY));
    world.run();
    assert_eq!(world.agent().prompts().last().expect("the next answer").model.as_ref(), b"fake-2");
    assert_eq!(world.observed.assignments, TWO_ASSIGNMENTS);
    assert!(world.assignment().attempt > first_attempt);
    assert_eq!(world.assignment().run.policy.model.name.as_ref(), b"fake-2");
    assert_eq!(world.assignment().run.policy.model.effort.as_deref(), Some(b"high".as_slice()));
    let prompts = world.agent().prompts();
    assert_eq!(prompts.len(), CHANGED_REQUESTS, "one summary and one answer");
    let [summary, answer] = prompts else { panic!("summary then answer") };
    assert_eq!(summary.model.as_ref(), b"fake-1");
    assert_eq!(summary.choice, ToolChoice::None);
    assert_eq!(answer.model.as_ref(), b"fake-2");
    assert_ne!(answer.choice, ToolChoice::None);
    assert_eq!(occurrences(answer, NEXT_WORDS), 1, "the next words are delivered once");
    healthy(&world);
}

#[test]
fn an_agents_amendment_changes_its_delegates_next_provider_query() {
    let waiting = Script {
        pace: None,
        cue: b"@system".as_slice().into(),
        turns: Box::new([
            call(b"message", br#"{"target":1,"form":"question","words":"Which pace?"}"#),
            call(b"wait", b"{}"),
        ]),
    };
    let mut world = World::delegating_chat(964, temper_system_world::composed::survey_delegation(1), waiting);
    world.run();
    let first = world.task_agent(2).prompts().first().expect("delegate's first query").model.clone();
    let amendment = Script {
        pace: None,
        cue: b"@system".as_slice().into(),
        turns: Box::new([
            call(b"amend", br#"{"target":2,"revision":0,"amendment":{"reason":"Keep the pace on the default model.","llm":{"main":{"model":0}}}}"#),
            call(b"wait", b"{}"),
            call(b"finish", br#"{"report":"Pace kept."}"#),
        ]),
    };
    let report = temper_system_world::composed::report_script(false).turns[0].clone();
    let summary = text_script(b"Keep the pace on the default model.").turns[0].clone();
    let resumed =
        Script { pace: None, cue: b"@system".as_slice().into(), turns: Box::new([report.clone(), report, summary]) };
    world.resume_requester(amendment, resumed);
    world.run();
    world.answer_delegate_question(b"Keep the pace on the default model.");
    world.run();
    assert_eq!(first.as_ref(), b"owner");
    let answer = world.task_agent(2).prompts().last().expect("delegate's amended query");
    assert_eq!(answer.model.as_ref(), b"fake-1");
    assert!(occurrences(answer, b"Keep the pace on the default model.") > 0);
    no_failed_runs(&world);
}

#[test]
fn a_new_model_answers_the_words_said_while_the_old_run_listens() {
    changed_answer(listening());
}

#[test]
fn a_new_model_answers_the_words_said_after_the_old_run_parked() {
    let mut world = listening();
    world.past_listening();
    world.run();
    changed_answer(world);
}

#[test]
fn a_pick_alone_asks_the_provider_nothing() {
    for parked in [false, true] {
        let mut world = listening();
        if parked {
            world.past_listening();
            world.run();
        }
        world.pick(1, Some(1), [62; 16]);
        world.past_listening();
        world.run();
        assert_eq!(world.agent().prompts().len(), FIRST_REQUESTS, "parked={parked}");
        assert_eq!(world.observed.assignments, 1, "parked={parked}");
        healthy(&world);
    }
}

#[test]
fn a_result_chats_pick_is_silent_while_listening_and_when_parked() {
    for parked in [false, true] {
        let mut world = listening_result_chat();
        if parked {
            world.past_listening();
            world.run();
        }
        let before = world.next_turn_task();
        let phase = before.phase.clone();
        let inbox = before.inbox.clone();
        world.pick(1, Some(1), [62; 16]);
        assert_eq!(world.next_turn_task().inbox, inbox, "the choice puts no word in the inbox");
        assert_eq!(world.next_turn_task().phase, phase, "the choice leaves the chat where it was");
        world.past_listening();
        world.run();
        assert_eq!(world.next_turn_task().phase, tasks::Phase::Active(tasks::Active::Idle));
        assert_eq!(world.observed.assignments, 1, "parked={parked}");
        assert_eq!(world.observed.cancels, 0, "parked={parked}");
        assert_eq!(world.observed.relays, 0, "parked={parked}");
        assert_eq!(world.agent().prompts().len(), FIRST_REQUESTS, "parked={parked}");
        assert!(!world.store.rows.values().any(|row| matches!(row,
            Record::Core(CoreRow::Tasks(tasks::Stored::Activity(line))) if line.task == world.assignment().task
                && matches!(&line.line, tasks::Line::Heard(word) if matches!(word.kind, tasks::MessageKind::Amendment { .. }))
        )), "the picker reason is not heard as a word");
        healthy(&world);
    }
}

#[test]
fn a_result_chats_next_words_resume_the_window_on_the_new_model() {
    let mut world = listening_result_chat();
    let first = world.assignment().clone();
    world.pick(1, Some(1), [61; 16]);
    world.say_again(NEXT_WORDS, text_script(NEXT_REPLY));
    world.run();
    assert_eq!(world.observed.assignments, TWO_ASSIGNMENTS);
    let next = world.assignment();
    assert_eq!((next.task, next.conversation), (first.task, first.conversation));
    assert!(next.attempt > first.attempt);
    assert_eq!(next.transcript.len(), 1, "the committed first turn resumes");
    assert!(world.store.rows.values().any(|row| matches!(row,
        Record::Core(CoreRow::Tasks(tasks::Stored::Activity(line))) if line.task == next.task
            && matches!(line.line, tasks::Line::RunBegan { attempt, resumed: true, fresh: None, .. } if attempt == next.attempt)
    )), "the new run begins resumed, not fresh");
    let answer = world.agent().prompts().last().expect("the next answer");
    assert_eq!(answer.model.as_ref(), b"fake-2");
    assert_eq!(occurrences(answer, NEXT_WORDS), 1, "the next words are delivered once");
    assert!(
        answer.messages.iter().flat_map(|message| &message.parts).any(|part| matches!(part,
            Part::Text { text } if super::text::occurrences(text, NEXT_WORDS) == 1
                && super::text::occurrences(text, b"Continue the saved work") == 1
                && super::text::occurrences(text, b"Begin the work your brief describes") == 0
        )),
        "the new words continue the saved work rather than opening a new brief"
    );
    healthy(&world);
}

#[test]
fn a_new_effort_alone_answers_on_it_and_keeps_the_window() {
    let mut world = listening();
    world.pick(0, Some(1), [63; 16]);
    world.say_again(NEXT_WORDS, text_script(NEXT_REPLY));
    world.run();
    assert_eq!(world.observed.assignments, TWO_ASSIGNMENTS);
    assert_eq!(world.assignment().run.policy.model.effort.as_deref(), Some(b"high".as_slice()));
    let [answer] = world.agent().prompts() else { panic!("effort alone needs no summary") };
    assert_eq!(answer.model.as_ref(), b"fake-1");
    assert_ne!(answer.choice, ToolChoice::None);
    assert_eq!(occurrences(answer, FIRST_REPLY), 1, "the existing window is retained");
    assert_eq!(occurrences(answer, NEXT_WORDS), 1);
    healthy(&world);
}

#[test]
fn a_turn_under_way_finishes_on_the_old_choice() {
    turn_under_way_finishes_on_the_old_choice(World::chat_on_two_models);
}

#[test]
fn a_result_chats_turn_under_way_finishes_on_the_old_choice() {
    turn_under_way_finishes_on_the_old_choice(World::result_chat_on_two_models);
}

fn turn_under_way_finishes_on_the_old_choice(chat: fn(u64, Script) -> World) {
    let mut script = text_script(FIRST_REPLY);
    let mut turns = vec![call(b"message", br#"{"target":1,"form":"words","words":"Working on the first answer."}"#)];
    turns.extend(script.turns);
    script.turns = turns.into_boxed_slice();
    let mut world = chat(961, script);
    world.until_call();
    world.pick(1, Some(1), [64; 16]);
    world.until_listening();
    assert_eq!(world.observed.cancels, 0, "the picker leaves a turn under way");
    assert_eq!(world.observed.assignments, 1);
    assert_eq!(world.agent().prompts().len(), CHANGED_REQUESTS, "host call then reply");
    assert!(world.agent().prompts().iter().all(|prompt| prompt.model.as_ref() == b"fake-1"));
    world.say_again(NEXT_WORDS, text_script(NEXT_REPLY));
    world.run();
    assert_eq!(world.observed.assignments, TWO_ASSIGNMENTS);
    assert_eq!(world.agent().prompts().last().expect("next answer").model.as_ref(), b"fake-2");
    healthy(&world);
}

#[test]
fn a_chat_nobody_changes_keeps_its_run_and_its_model() {
    let mut script = text_script(FIRST_REPLY);
    let mut turns = script.turns.into_vec();
    turns.extend(text_script(NEXT_REPLY).turns);
    script.turns = turns.into_boxed_slice();
    let mut world = World::chat_on_two_models(962, script);
    world.until_listening();
    let attempt = world.assignment().attempt;
    world.say_again(NEXT_WORDS, Script { pace: None, cue: Box::default(), turns: Box::default() });
    assert_eq!(world.observed.assignments, 1, "unchanged words stay in the same run");
    world.until_listening();
    assert_eq!(world.observed.assignments, 1);
    assert_eq!(world.assignment().attempt, attempt);
    let [first, answer] = world.agent().prompts() else { panic!("two answers in one attempt") };
    assert_eq!(first.model.as_ref(), b"fake-1");
    assert_eq!(answer.model.as_ref(), b"fake-1");
    assert_eq!(occurrences(answer, NEXT_WORDS), 1);
    world.run();
    healthy(&world);
}
