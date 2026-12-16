//! A requester's new LLM choice belongs to the next turn (domain/tasks/changes.md).
use super::*;
use jig_domain_tasks::{Change, LlmChoice, ModelEffort, Why};

const OPEN: Flags = Flags { conversation: true, ended_by: EndedBy::Requester, ..Flags::PLAIN };
const RESULT_CHAT: Flags = Flags { conversation: true, ..Flags::PLAIN };

fn choice(model: u8, effort: Option<u8>) -> LlmChoice {
    LlmChoice {
        later: None,
        account: None,
        main: Some(ModelEffort { model, effort, speed: None }),
        subagents: Some(Box::new([])),
    }
}

fn listening(flags: Flags) -> World {
    let mut chat = task(1, &[]);
    chat.flags = flags;
    chat.authority.models = Models::Named(0b11);
    chat.llm = Some(choice(0, Some(0)));
    let mut w = claimed_task(chat);
    commit_turn(&mut w, 1, None);
    w
}

fn amendment(llm: LlmChoice, instructions: Option<Box<[u8]>>) -> Amendment {
    Amendment {
        wake_mark: None,
        cadence: None,
        name: None,
        tracked: None,
        addressed: None,
        instructions,
        release: None,
        spec: None,
        wake: None,
        dependencies: None,
        authority: None,
        llm: Some(llm),
        reason: b"change next run".as_slice().into(),
    }
}

fn amend(w: &mut World, llm: LlmChoice, instructions: Option<Box<[u8]>>) {
    let reply_to = w.to();
    let call = reply_to.into_token();
    w.send(Event::Amend {
        reads_project: false,
        operation: tasks::Amend {
            funder: None,
            task: 1,
            message: w.record(1).last_message + 1,
            stop_run: false,
            amendment: Box::new(amendment(llm, instructions)),
        },
        places: Box::new([]),
        reply_to: skein_lib::ReplyTo::new(call),
        by: Party::Person(1),
    });
    assert_eq!(w.replies[&call.raw()], Reply::Done);
}

#[test]
fn a_new_choice_on_an_idle_chat_adds_no_word_and_wakes_nothing() {
    idle_choice_is_silent(OPEN);
}

#[test]
fn a_new_choice_on_an_idle_result_chat_adds_no_word_and_wakes_nothing() {
    idle_choice_is_silent(RESULT_CHAT);
}

fn idle_choice_is_silent(flags: Flags) {
    let mut w = listening(flags);
    assert_eq!(w.terminal(1, End::Parked), Reply::Acknowledged(Accepted::New));
    let inbox = w.record(1).inbox.clone();
    let messages = w
        .records
        .values()
        .filter(|row| matches!(row, Stored::Activity(row) if matches!(row.line, Line::Words { .. } | Line::Heard(_))))
        .count();
    amend(&mut w, choice(1, None), None);
    assert_eq!(w.record(1).phase, Phase::Active(Active::Idle));
    assert!(!w.record(1).agent().expect("agent task").llm_changed);
    assert_eq!(w.activations(1), 1);
    assert!(w.activations.is_empty());
    assert_eq!(w.record(1).inbox, inbox);
    assert_eq!(w.record(1).last_message, 1);
    assert_eq!(
        w.records
            .values()
            .filter(
                |row| matches!(row, Stored::Activity(row) if matches!(row.line, Line::Words { .. } | Line::Heard(_)))
            )
            .count(),
        messages
    );
    assert!(
        w.records
            .values()
            .any(|row| matches!(row, Stored::History(row) if row.task == 1 && row.change == Change::Amended))
    );
}

#[test]
fn each_amended_choice_keeps_its_names_at_that_decision() {
    const FIRST_MODEL: u8 = 0;
    const HIGH: u8 = 1;
    const SECOND_MODEL: u8 = 1;
    const PREFERENCE: u32 = 7;
    const STANDARD: &[u8] = b"standard";
    let mut w = listening(OPEN);
    let mut first = choice(FIRST_MODEL, Some(HIGH));
    first.main.as_mut().unwrap().speed = Some(skein_lib::Name::from_checked(STANDARD).unwrap());
    first.account = Some(PREFERENCE);
    first.subagents = Some(Box::new([choice(SECOND_MODEL, None).main.unwrap()]));
    amend(&mut w, first, None);
    amend(&mut w, choice(SECOND_MODEL, None), None);

    let decisions = decision_choices(&w);
    assert_eq!(
        decisions,
        [
            Some(&tasks::DecidedLlm {
                account: Some(PREFERENCE),
                main: Some(decided_model(b"model-0", Some(b"high"), Some(STANDARD))),
                subagents: Some(Box::new([decided_model(b"model-1", None, None)])),
                later: None,
            }),
            Some(&tasks::DecidedLlm {
                account: None,
                main: Some(decided_model(b"model-1", None, None)),
                subagents: Some(Box::default()),
                later: None,
            }),
        ]
    );
}

fn decided_model(model: &[u8], effort: Option<&[u8]>, speed: Option<&[u8]>) -> tasks::DecidedModel {
    tasks::DecidedModel {
        model: model.into(),
        effort: effort.and_then(skein_lib::Name::from_checked),
        speed: speed.and_then(skein_lib::Name::from_checked),
    }
}

fn decision_choices(w: &World) -> Vec<Option<&tasks::DecidedLlm>> {
    w.records
        .values()
        .filter_map(|row| match row {
            Stored::Activity(row) => match &row.line {
                Line::Decided { llm, .. } => Some(llm.as_deref()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn a_new_choice_on_a_listening_chat_reaches_no_run() {
    listening_choice_is_silent(OPEN);
}

#[test]
fn a_new_choice_on_a_listening_result_chat_reaches_no_run() {
    listening_choice_is_silent(RESULT_CHAT);
}

fn listening_choice_is_silent(flags: Flags) {
    let mut w = listening(flags);
    let next = choice(1, None);
    amend(&mut w, next.clone(), None);
    assert!(w.relays.is_empty(), "the amendment says nothing to the live run");
    assert!(w.stops.is_empty(), "the choice alone leaves the run listening");
    assert_eq!(w.record(1).agent().expect("agent task").llm, Some(next));
    assert!(w.record(1).agent().expect("agent task").llm_changed);
    assert!(w.record(1).inbox.is_empty());
    assert_eq!(w.record(1).phase, Phase::Active(Active::Running { attempt: 1 }));
}

#[test]
fn the_words_after_a_new_choice_stop_the_run_and_wait_for_the_next() {
    next_words_stop_the_run(OPEN);
}

#[test]
fn the_words_after_a_result_chats_new_choice_stop_the_run_and_wait_for_the_next() {
    next_words_stop_the_run(RESULT_CHAT);
}

fn next_words_stop_the_run(flags: Flags) {
    let mut w = listening(flags);
    amend(&mut w, choice(1, None), None);
    assert_eq!(say(&mut w, 2), Reply::Done);
    assert!(w.stops.contains(&(1, 1)), "the next words stop the old choice");
    assert!(w.relays.is_empty());
    assert_eq!(w.record(1).inbox.iter().map(|word| word.number).collect::<Vec<_>>(), [2]);
    assert_eq!(w.terminal(1, raw_finish()), Reply::Acknowledged(Accepted::New));
    assert_eq!(w.record(1).phase, Phase::Active(Active::Due));
    assert_eq!(w.record(1).due_reason, Why::Message { message: 2 });
    assert_eq!(w.record(1).tries(), Tries::NONE);
    assert!(!w.record(1).agent().expect("agent task").llm_changed);
    run_ended(&w, 1, EndKind::Parked);
    assert_eq!(w.activations(1), 2);
    assert_eq!(w.contexts[&1].inbox.iter().map(|word| word.number).collect::<Vec<_>>(), [2]);
    assert_eq!(w.contexts[&1].llm, Some(choice(1, None)));
    w.claim(1, 2);
    assert_eq!(w.record(1).agent().expect("agent task").llm, Some(choice(1, None)));
    commit_turn(&mut w, 2, Some(2));
    assert_eq!(w.terminal(1, raw_finish()), Reply::Acknowledged(Accepted::New));
    assert_eq!(w.record(1).phase, Phase::Active(Active::Idle));
    assert!(!w.record(1).agent().expect("agent task").llm_changed);
}

#[test]
fn more_words_while_the_run_stops_ask_no_second_stop() {
    let mut w = listening(OPEN);
    amend(&mut w, choice(1, None), None);
    assert_eq!(say(&mut w, 2), Reply::Done);
    assert!(w.stops.remove(&(1, 1)), "first words ask for a stop");
    for number in [3, 4] {
        assert_eq!(say(&mut w, number), Reply::Done);
        assert!(w.stops.is_empty(), "only one stop per attempt");
    }
    assert!(w.relays.is_empty());
    assert_eq!(w.record(1).due_reason, Why::Message { message: 2 });
    assert_eq!(w.record(1).inbox.iter().map(|word| word.number).collect::<Vec<_>>(), [2, 3, 4]);
}

#[test]
fn a_run_left_alone_after_a_new_choice_parks_and_the_next_words_wake_it() {
    let mut w = listening(OPEN);
    amend(&mut w, choice(1, None), None);
    assert_eq!(w.terminal(1, End::Parked), Reply::Acknowledged(Accepted::New));
    assert_eq!(w.record(1).phase, Phase::Active(Active::Idle));
    assert!(!w.record(1).agent().expect("agent task").llm_changed);
    assert!(w.activations.is_empty());
    assert_eq!(w.activations(1), 1);
    run_ended(&w, 1, EndKind::Parked);
    assert_eq!(say(&mut w, 2), Reply::Done);
    assert_eq!(w.record(1).phase, Phase::Active(Active::Due));
    assert_eq!(w.record(1).due_reason, Why::Message { message: 2 });
}

#[test]
fn a_new_effort_alone_is_a_new_choice() {
    changed_choice(choice(0, Some(1)));
}

#[test]
fn a_subagents_model_is_part_of_the_choice() {
    let mut next = choice(0, Some(0));
    next.subagents = Some(Box::new([ModelEffort { model: 1, effort: None, speed: None }]));
    changed_choice(next);
}

#[test]
fn an_account_preference_is_part_of_the_choice() {
    let mut next = choice(0, Some(0));
    next.account = Some(7);
    changed_choice(next);
}

fn changed_choice(next: LlmChoice) {
    let mut w = listening(OPEN);
    amend(&mut w, next, None);
    assert!(w.record(1).agent().expect("agent task").llm_changed);
    assert_eq!(say(&mut w, 2), Reply::Done);
    assert!(w.stops.contains(&(1, 1)));
    assert!(w.relays.is_empty());
}

#[test]
fn an_amendment_naming_the_held_choice_marks_nothing() {
    let mut w = listening(OPEN);
    amend(&mut w, choice(0, Some(0)), None);
    assert_eq!(decision_choices(&w), [None]);
    assert!(!w.record(1).agent().expect("agent task").llm_changed);
    assert!(w.relays.is_empty());
    assert_eq!(say(&mut w, 2), Reply::Done);
    assert!(w.stops.is_empty());
    assert_eq!(w.relays.iter().copied().collect::<Vec<_>>(), [(1, 1, 2)]);
}

#[test]
fn a_new_choice_with_new_instructions_is_heard_by_the_next_run() {
    let mut w = listening(OPEN);
    amend(&mut w, choice(1, None), Some(b"new instructions".as_slice().into()));
    assert!(w.stops.contains(&(1, 1)));
    assert!(w.relays.is_empty());
    assert_eq!(w.record(1).inbox.len(), 1);
    assert_eq!(w.record(1).inbox[0].words.as_ref(), b"new instructions");
    assert_eq!(w.record(1).inbox[0].kind, MessageKind::Amendment { revision: 1 });
    assert_eq!(w.terminal(1, raw_finish()), Reply::Acknowledged(Accepted::New));
    assert_eq!(w.record(1).phase, Phase::Active(Active::Due));
    run_ended(&w, 1, EndKind::Parked);
    assert_eq!(w.contexts[&1].inbox[0].words.as_ref(), b"new instructions");
}

#[test]
fn a_finite_tasks_new_choice_is_heard_as_ever() {
    let mut w = listening(Flags::PLAIN);
    amend(&mut w, choice(1, None), None);
    assert!(!w.record(1).agent().expect("agent task").llm_changed);
    assert_eq!(w.relays.iter().copied().collect::<Vec<_>>(), [(1, 1, 1)]);
    assert!(w.stops.is_empty());
    assert_eq!(w.record(1).inbox.len(), 1);
    assert_eq!(w.record(1).inbox[0].kind, MessageKind::Amendment { revision: 1 });

    let mut idle = listening(Flags::PLAIN);
    let reply_to = idle.to();
    idle.send(Event::Subscribe {
        reads_project: false,
        reply_to,
        task: 1,
        subscription: tasks::Subscription {
            number: 1,
            kind: tasks::SubscriptionKind::Timer { at: skein_lib::Wall::from_nanos(u64::MAX), period: None },
        },
    });
    assert_eq!(idle.terminal(1, End::Parked), Reply::Acknowledged(Accepted::New));
    assert_eq!(idle.record(1).phase, Phase::Active(Active::Idle));
    amend(&mut idle, choice(1, None), None);
    assert_eq!(idle.record(1).phase, Phase::Active(Active::Due));
    assert_eq!(idle.record(1).inbox.len(), 1);
    assert!(!idle.record(1).agent().expect("agent task").llm_changed);
    assert_eq!(idle.activations(1), 2);
}

#[test]
fn a_run_behind_its_choice_is_still_behind_after_a_restart() {
    let mut w = listening(OPEN);
    amend(&mut w, choice(1, None), None);
    w.restart();
    assert!(w.record(1).agent().expect("agent task").llm_changed);
    assert_eq!(say(&mut w, 2), Reply::Done);
    assert!(w.stops.contains(&(1, 1)));
    assert!(!w.relays.contains(&(1, 1, 2)));
}

#[test]
fn a_run_behind_its_choice_is_offered_no_waiting_word() {
    let mut w = listening(OPEN);
    amend(&mut w, choice(1, None), None);
    assert_eq!(say(&mut w, 2), Reply::Done);
    let mut restored = jig_tasks_world::domain(&LIMITS, 327);
    let mut out = skein_lib::Queue::uncapped();
    tasks::step(
        &mut restored,
        &w.env,
        Event::Restore { record: Stored::Live(Box::new(w.record(1).clone())) },
        &mut out,
    );
    assert_eq!(restored.next_waiting(1, None), None, "relay polling must not offer the old run a word");
}

#[test]
fn compounded_llm_only_amendments_also_say_nothing() {
    compounded_choices_are_silent(OPEN);
}

#[test]
fn compounded_llm_only_amendments_on_result_chats_also_say_nothing() {
    compounded_choices_are_silent(RESULT_CHAT);
}

fn compounded_choices_are_silent(flags: Flags) {
    let mut w = listening(flags);
    assert_eq!(w.terminal(1, End::Parked), Reply::Acknowledged(Accepted::New));
    let operations = [choice(1, None), choice(0, Some(1))]
        .into_iter()
        .enumerate()
        .map(|(at, llm)| {
            Operation::Amend(tasks::Amend {
                funder: None,
                task: 1,
                message: u64::try_from(at).expect("two amendments") + 1,
                stop_run: false,
                amendment: Box::new(amendment(llm, None)),
            })
        })
        .collect::<Vec<_>>();
    let reply_to = w.to();
    let call = reply_to.into_token();
    w.send(Event::Compound {
        reply_to: skein_lib::ReplyTo::new(call),
        by: Party::Person(1),
        project: 1,
        operations: skein_lib::List::from_boxed(operations.into_boxed_slice()),
        period: 0,
        pool_budget: 1_000,
        period_budget: 10_000,
    });
    assert_eq!(w.replies[&call.raw()], Reply::Done);
    assert_eq!(w.record(1).phase, Phase::Active(Active::Idle));
    assert!(!w.record(1).agent().expect("agent task").llm_changed);
    assert!(w.record(1).inbox.is_empty());
    assert_eq!(w.activations(1), 1);
    assert_eq!(w.record(1).last_message, 2);
    assert_eq!(w.record(1).agent().expect("agent task").llm, Some(choice(0, Some(1))));
}
