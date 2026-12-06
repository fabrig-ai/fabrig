//! Directing words survive a committed read (domain/tasks/messages.md, 2).
use jig_domain_tasks::{self as tasks, *};
use jig_tasks_world::{LIMITS, PERSON_PARTY, Reply, World, response, task};
use skein_lib::{Duration, Wall};

const TASK: u64 = 12;
const WATCHED: u64 = 13;
const MESSAGE: u64 = 30;
const PACE: Duration = Duration::from_secs(30 * 60);
const TICK: Duration = Duration::from_nanos(1);
const BEFORE_PACE: Duration = Duration::from_nanos(PACE.as_nanos() - TICK.as_nanos());
const REQUEST: &[u8] = b"keep this request";
const FAILURE: &[u8] = b"Parser failed:\nsee its report.";

fn goal() -> World {
    goal_with(task(TASK, &[]), &LIMITS, false)
}

fn goal_with(mut parent: New, limits: &Limits, resumes: bool) -> World {
    let mut world = World::new(9236, *limits);
    if resumes {
        let mut charters = jig_tasks_world::charters();
        charters[0].resumes = true;
        world.send(Event::Charters { newest: 1, charters, catalogue: jig_tasks_world::catalogue() });
    }
    parent.numbers.budget = 1_000;
    parent.authority.budget.spend = 1_000;
    assert_eq!(world.make(PERSON_PARTY, vec![parent]), Reply::Made(vec![TASK]));
    let mut child = task(WATCHED, &[]);
    child.funder = Funder::Task(TASK);
    assert_eq!(world.make(Party::Task(TASK), vec![child]), Reply::Made(vec![WATCHED]));
    world
}

fn say(world: &mut World, from: Party, target: u64, number: u64, kind: MessageKind, text: &[u8]) -> Reply {
    response(world, |reply_to| Event::AuthorizedMessage {
        reply_to,
        project: 1,
        operation: tasks::Message {
            task: target,
            word: Word {
                forced: false,
                number,
                from,
                kind,
                words: text.into(),
                at: Wall::EPOCH,
                hits: 1,
                eligible: false,
                each: false,
                passed: None,
            },
        },
    })
}

fn words(world: &mut World, number: u64) {
    assert_eq!(say(world, Party::Person(7), TASK, number, MessageKind::Words, REQUEST), Reply::Done);
}

fn record_words(world: &mut World, messages: &[u64]) -> Reply {
    response(world, |reply_to| Event::RecordWords { reply_to, task: TASK, messages: messages.into() })
}

fn read_inbox(world: &mut World, attempt: u64) {
    let outstanding: Vec<_> = world.run_context(TASK).inbox.iter().map(|word| word.number).collect();
    let read = *outstanding.last().expect("fenced inbox entries");
    fence(world, attempt, 1, read, &outstanding);
}

fn fence(world: &mut World, attempt: u64, turn: u32, read: u64, outstanding: &[u64]) {
    assert_eq!(
        response(world, |reply_to| Event::Turn {
            holding_offers: Box::new([]),
            reply_to,
            task: TASK,
            attempt,
            turn,
            read: Some(read),
            offered: Some(read),
            outstanding: outstanding.into(),
            refused: Box::new([]),
            cumulative: 0,
        }),
        Reply::Turn(Accepted::New)
    );
}

fn reminder_text(message: u64) -> String {
    format!(
        "You heard message {message} and left it: record it with mark_read or a note's records, or defer it naming what you wait for."
    )
}

fn assert_reminders(world: &World, messages: &[(u64, Party)]) {
    let context = world.run_context(TASK);
    let found: Vec<_> = context.inbox.iter().filter(|word| word.kind == MessageKind::HoldingReminder).collect();
    assert_eq!(found.len(), messages.len());
    for (word, &(message, sender)) in found.into_iter().zip(messages) {
        assert_eq!(word.from, sender);
        assert_eq!(word.words.as_ref(), reminder_text(message).as_bytes());
    }
}

fn assert_idle(world: &World) {
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Idle));
    assert_eq!(world.record(TASK).tries(), Tries::NONE);
}

fn park_and_wait_for_pace(world: &mut World) {
    world.terminal(TASK, End::Parked);
    world.elapse(BEFORE_PACE);
    assert_idle(world);
    world.elapse(TICK);
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Due));
    assert_eq!(world.record(TASK).tries(), Tries::NONE);
}

fn answer(world: &mut World, question: u64, number: u64) -> Word {
    assert_eq!(say(world, Party::Task(TASK), WATCHED, question, MessageKind::Question, b"which form?"), Reply::Done);
    assert_eq!(
        say(world, Party::Task(WATCHED), TASK, number, MessageKind::Answer { question }, b"the second form!\n"),
        Reply::Done
    );
    assert!(world.record(TASK).questions.is_empty(), "delivery already settled the question");
    world.record(TASK).inbox.iter().find(|word| word.number == number).expect("answer in the inbox").clone()
}

#[test]
fn an_unrecorded_answer_is_reminded_without_a_words_reason_or_a_try() {
    let mut world = goal();
    world.claim(TASK, 1);
    let answer = answer(&mut world, MESSAGE, MESSAGE + 1);
    read_inbox(&mut world, 1);
    assert!(world.record(TASK).inbox.is_empty());
    assert_eq!(world.record(TASK).unrecorded().iter().map(|kept| &kept.word).collect::<Vec<_>>(), [&answer]);
    world.terminal(TASK, End::Parked);
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Due));
    assert_eq!(world.record(TASK).words_woken(), 0);
    assert_reminders(&world, &[(answer.number, answer.from)]);
    assert_eq!(world.record(TASK).last_message, answer.number);
    assert!(!world.run_context(TASK).reasons.contains(Reasons::WORDS));
    assert!(!world.contexts[&TASK].reasons.contains(Reasons::WORDS));
    world.claim(TASK, 2);
    read_inbox(&mut world, 2);
    park_and_wait_for_pace(&mut world);
    assert_reminders(&world, &[(answer.number, answer.from)]);
    assert!(!world.run_context(TASK).reasons.contains(Reasons::WORDS));
}

#[test]
fn kept_answers_and_words_survive_restart_with_their_reminders() {
    let mut world = goal();
    world.claim(TASK, 1);
    words(&mut world, MESSAGE);
    let earlier = world.record(TASK).inbox[0].clone();
    let answer = answer(&mut world, MESSAGE + 1, MESSAGE + 2);
    words(&mut world, MESSAGE + 3);
    let later = world.record(TASK).inbox.last().expect("later words").clone();
    read_inbox(&mut world, 1);
    world.terminal(TASK, End::Parked);
    let before = world.record(TASK).clone();
    assert_eq!(before.unrecorded().iter().map(|kept| &kept.word).collect::<Vec<_>>(), [&earlier, &answer, &later]);
    assert_eq!(before.words_woken(), 0);
    world.restart();
    assert_eq!(world.record(TASK).unrecorded(), before.unrecorded());
    assert_eq!(world.record(TASK).words_woken(), before.words_woken());
    assert_tasks_codec(before);
    world.claim(TASK, 2);
    read_inbox(&mut world, 2);
    park_and_wait_for_pace(&mut world);
    assert_reminders(&world, &[(MESSAGE, earlier.from), (answer.number, answer.from), (later.number, later.from)]);
}

#[test]
fn a_read_persons_words_wake_a_goal_without_spending_a_try() {
    let mut world = goal();
    world.claim(TASK, 1);
    let tries = world.record(TASK).tries();
    words(&mut world, MESSAGE);
    read_inbox(&mut world, 1);
    assert!(world.record(TASK).inbox.is_empty());
    assert_eq!(
        world.record(TASK).unrecorded().iter().map(|message| message.word.number).collect::<Vec<_>>(),
        [MESSAGE]
    );
    world.terminal(TASK, End::Parked);
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Due));
    assert_eq!(world.record(TASK).tries(), tries);
    assert_eq!(world.record(TASK).words_woken(), 0);
    assert_reminders(&world, &[(MESSAGE, Party::Person(7))]);
    assert!(world.run_context(TASK).reasons.contains(Reasons::WORDS));
    assert!(world.contexts[&TASK].reasons.contains(Reasons::WORDS));
    world.claim(TASK, 2);
}

#[test]
fn unrecorded_words_remind_again_thirty_minutes_from_each_fence() {
    let mut world = goal();
    world.claim(TASK, 1);
    words(&mut world, MESSAGE);
    world.elapse(TICK);
    read_inbox(&mut world, 1);
    let sender = Party::Person(7);
    let kept = &world.record(TASK).unrecorded()[0];
    assert_eq!(kept.state.heard, Some(Heard { attempt: 1, at: world.env.wall }));
    let activations = world.activations(TASK);
    world.terminal(TASK, End::Parked);
    assert_eq!(world.activations(TASK), activations + 1);
    assert_reminders(&world, &[(MESSAGE, sender)]);
    for attempt in [2, 3] {
        world.claim(TASK, attempt);
        world.elapse(TICK);
        read_inbox(&mut world, attempt);
        assert_eq!(world.record(TASK).unrecorded()[0].state.mark, Some(world.env.wall));
        park_and_wait_for_pace(&mut world);
        assert_reminders(&world, &[(MESSAGE, sender)]);
    }
    assert_eq!(world.record(TASK).words_woken(), 0);
}

#[test]
fn recording_words_removes_only_named_kept_messages_and_reports_unknown_numbers() {
    let mut world = goal();
    world.claim(TASK, 1);
    words(&mut world, MESSAGE);
    words(&mut world, MESSAGE + 1);
    read_inbox(&mut world, 1);
    assert_eq!(
        record_words(&mut world, &[MESSAGE, 99]),
        Reply::WordsRecorded { recorded: Box::new([MESSAGE]), unknown: Box::new([99]) }
    );
    assert_eq!(
        world.record(TASK).unrecorded().iter().map(|message| message.word.number).collect::<Vec<_>>(),
        [MESSAGE + 1]
    );
    assert_eq!(
        record_words(&mut world, &[MESSAGE, MESSAGE + 1]),
        Reply::WordsRecorded { recorded: Box::new([MESSAGE + 1]), unknown: Box::new([MESSAGE]) }
    );
    world.terminal(TASK, End::Parked);
    assert_eq!(world.record(TASK).unrecorded(), []);
    assert_eq!(world.record(TASK).words_woken(), 0);
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Idle));
    assert!(!world.run_context(TASK).reasons.contains(Reasons::WORDS));
}

#[test]
fn recording_an_answer_uses_its_message_number_and_leaves_no_wake() {
    let mut world = goal();
    world.claim(TASK, 1);
    let answer = answer(&mut world, MESSAGE, MESSAGE + 1);
    read_inbox(&mut world, 1);
    assert_eq!(
        record_words(&mut world, &[MESSAGE, answer.number]),
        Reply::WordsRecorded { recorded: Box::new([answer.number]), unknown: Box::new([MESSAGE]) }
    );
    assert_eq!(world.record(TASK).unrecorded(), []);
    world.terminal(TASK, End::Parked);
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Idle));
    assert_eq!(world.record(TASK).words_woken(), 0);
}

#[test]
fn an_ended_question_notice_is_not_kept() {
    let mut world = goal();
    world.claim(TASK, 1);
    assert_eq!(
        say(&mut world, Party::Task(TASK), WATCHED, MESSAGE, MessageKind::Question, b"which form?"),
        Reply::Done
    );
    response(&mut world, |reply_to| Event::CancelQuestion { reply_to, task: TASK, question: MESSAGE });
    assert_eq!(world.record(TASK).inbox[0].kind, MessageKind::QuestionEnded { question: MESSAGE });
    read_inbox(&mut world, 1);
    assert!(world.record(TASK).inbox.is_empty());
    assert_eq!(world.record(TASK).unrecorded(), []);
    world.terminal(TASK, End::Parked);
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Idle));
}

#[test]
fn only_person_and_requester_words_are_kept_and_questions_stay_credits() {
    const REQUESTER: u64 = 11;
    const PEER: u64 = 14;
    let mut world = World::new(9236, LIMITS);
    let mut requester = task(REQUESTER, &[]);
    requester.numbers.budget = 2_000;
    requester.authority.budget.spend = 2_000;
    world.make(PERSON_PARTY, vec![requester]);
    let mut peer = task(PEER, &[]);
    peer.funder = Funder::Task(REQUESTER);
    world.make(Party::Task(REQUESTER), vec![peer]);
    let mut member = task(TASK, &[]);
    member.numbers.budget = 1_000;
    member.authority.budget.spend = 1_000;
    member.funder = Funder::Task(REQUESTER);
    world.make(Party::Task(REQUESTER), vec![member]);
    let mut child = task(WATCHED, &[]);
    child.funder = Funder::Task(TASK);
    world.make(Party::Task(TASK), vec![child]);
    assert_eq!(
        response(&mut world, |reply_to| Event::Introduce { reply_to, by: REQUESTER, left: TASK, right: PEER }),
        Reply::Done
    );
    world.claim(TASK, 1);
    for (number, from, kind) in [
        (30, Party::Person(7), MessageKind::Words),
        (31, Party::Task(REQUESTER), MessageKind::Words),
        (32, Party::Task(WATCHED), MessageKind::Words),
        (33, Party::Task(PEER), MessageKind::Words),
        (34, Party::Task(TASK), MessageKind::Question),
    ] {
        let target = if number == 34 { WATCHED } else { TASK };
        assert_eq!(say(&mut world, from, target, number, kind, b"direct or news?"), Reply::Done);
    }
    // A delegate's question is not a kept word, but its question position remains open.
    assert_eq!(say(&mut world, Party::Task(WATCHED), TASK, 35, MessageKind::Question, b"answer?"), Reply::Done);
    read_inbox(&mut world, 1);
    assert_eq!(world.record(TASK).unrecorded().iter().map(|message| message.word.number).collect::<Vec<_>>(), [30, 31]);
    assert_eq!(world.record(TASK).questions[0].number, 34);
    assert_eq!(world.record(TASK).question_lines[0].message, 35);
    assert!(world.record(TASK).question_lines[0].answer.is_none());
    assert!(world.record(TASK).inbox.is_empty());
}

#[derive(Clone, Copy, Debug)]
enum Exempt {
    Conversation,
    Standing,
    RequesterEnded,
    Resuming,
}

#[test]
fn conversations_standing_requester_ended_and_resuming_tasks_keep_no_words() {
    for exemption in [Exempt::Conversation, Exempt::Standing, Exempt::RequesterEnded, Exempt::Resuming] {
        let mut member = task(TASK, &[]);
        match exemption {
            Exempt::Conversation => member.flags.conversation = true,
            Exempt::Standing => member.flags.ended_by = EndedBy::Standing,
            Exempt::RequesterEnded => {
                member.flags.conversation = true;
                member.flags.ended_by = EndedBy::Requester;
            }
            Exempt::Resuming => {}
        }
        let mut world = goal_with(member, &LIMITS, matches!(exemption, Exempt::Resuming));
        world.claim(TASK, 1);
        words(&mut world, MESSAGE);
        answer(&mut world, MESSAGE + 1, MESSAGE + 2);
        read_inbox(&mut world, 1);
        assert!(world.record(TASK).inbox.is_empty(), "{exemption:?}");
        assert!(world.record(TASK).unrecorded().is_empty(), "{exemption:?}");
        world.terminal(TASK, End::Parked);
        assert_eq!(world.record(TASK).phase, Phase::Active(Active::Idle), "{exemption:?}");
        assert_eq!(world.record(TASK).words_woken(), 0);
    }
}

#[test]
fn unrecorded_words_share_count_and_byte_room_but_leave_a_delegate_its_result() {
    for limits in [
        Limits { inbox_messages: 3, run_inbox: 3, ..LIMITS },
        Limits { inbox_bytes: LIMITS.result_bytes + 2 * 17, ..LIMITS },
    ] {
        let mut world = goal_with(task(TASK, &[]), &limits, false);
        world.claim(TASK, 1);
        words(&mut world, MESSAGE);
        words(&mut world, MESSAGE + 1);
        read_inbox(&mut world, 1);
        let reply = say(&mut world, PERSON_PARTY, TASK, MESSAGE + 2, MessageKind::Words, b"x");
        let Reply::Refused(problem) = reply else { panic!("full inbox refuses words: {reply:?}") };
        assert_eq!(problem.why, Refusal::Busy);
        assert!(problem.capacity.is_some());
        world.claim(WATCHED, 2);
        world.finish(WATCHED);
        world.settle(WATCHED);
        assert!(world.record(TASK).inbox.iter().any(|word| matches!(word.kind, MessageKind::Result(_))));
        assert_eq!(world.record(TASK).unrecorded().len(), 2);
        world.restart();
    }
}

#[test]
fn kept_answers_still_take_the_inbox_room_they_were_admitted_in() {
    for limits in [
        Limits { inbox_messages: 3, run_inbox: 3, ..LIMITS },
        Limits { message_bytes: 17, inbox_bytes: LIMITS.result_bytes + 2 * 17, ..LIMITS },
    ] {
        let mut world = goal_with(task(TASK, &[]), &limits, false);
        world.claim(TASK, 1);
        words(&mut world, MESSAGE);
        let answer = answer(&mut world, MESSAGE + 1, MESSAGE + 2);
        read_inbox(&mut world, 1);
        let reply = say(&mut world, PERSON_PARTY, TASK, MESSAGE + 3, MessageKind::Words, b"x");
        let Reply::Refused(problem) = reply else { panic!("full inbox refuses words: {reply:?}") };
        assert_eq!(problem.why, Refusal::Busy);
        assert!(problem.capacity.is_some());
        assert_eq!(
            record_words(&mut world, &[answer.number]),
            Reply::WordsRecorded { recorded: Box::new([answer.number]), unknown: Box::new([]) }
        );
        assert_eq!(say(&mut world, PERSON_PARTY, TASK, MESSAGE + 3, MessageKind::Words, b"x"), Reply::Done);
    }
}

#[test]
fn a_message_reminder_runs_before_a_closer() {
    let mut world = World::new(9236, LIMITS);
    let mut member = task(TASK, &[]);
    member.flags.ended_by = EndedBy::Closer(Closer { connector: 1, code: 6 });
    member.authority.delegation.kinds = Box::new([AuthorityExecutor::Procedure(6)]);
    world.make(PERSON_PARTY, vec![member]);
    world.claim(TASK, 1);
    words(&mut world, MESSAGE);
    read_inbox(&mut world, 1);
    world.terminal(TASK, End::Parked);
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Due));
    assert_eq!(world.record(TASK).words_woken(), 0);
    assert_reminders(&world, &[(MESSAGE, Party::Person(7))]);
    assert_eq!(world.record(TASK).closer, None);
    assert_eq!(world.record(TASK).last_message, MESSAGE);
    assert!(world.record(TASK).inbox.is_empty());
    world.claim(TASK, 2);
    read_inbox(&mut world, 2);
    world.terminal(TASK, End::Parked);
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Idle));
    assert!(world.record(TASK).closer.is_some());
    assert!(world.record(TASK).inbox.iter().all(|word| word.kind != MessageKind::NothingAwaited));
    assert_eq!(world.record(TASK).tries(), Tries::NONE);
}

#[test]
fn a_restart_rearms_the_pace_from_the_saved_mark() {
    let mut world = goal();
    world.claim(TASK, 1);
    words(&mut world, MESSAGE);
    read_inbox(&mut world, 1);
    world.terminal(TASK, End::Parked);
    world.claim(TASK, 2);
    read_inbox(&mut world, 2);
    world.terminal(TASK, End::Parked);
    let before = world.record(TASK).clone();
    let half = Duration::from_secs(15 * 60);
    world.elapse(half);
    world.restart();
    assert_eq!(world.record(TASK).unrecorded(), before.unrecorded());
    assert_eq!(world.record(TASK).words_woken(), before.words_woken());
    assert_tasks_codec(before);
    world.elapse(Duration::from_nanos(half.as_nanos() - TICK.as_nanos()));
    assert_idle(&world);
    world.elapse(TICK);
    assert_reminders(&world, &[(MESSAGE, Party::Person(7))]);
}

fn end_delegate(world: &mut World, result: TaskResult) -> Word {
    world.claim(WATCHED, 1);
    assert_eq!(
        world.terminal(WATCHED, End::Finished { result, cancel_delegates: false }),
        Reply::Acknowledged(Accepted::New)
    );
    world.settle(WATCHED);
    world.record(TASK).inbox.last().expect("delegate result").clone()
}

#[test]
fn a_failed_result_is_kept_with_words_and_answers() {
    let mut world = goal();
    world.claim(TASK, 1);
    words(&mut world, MESSAGE);
    let answer = answer(&mut world, MESSAGE + 1, MESSAGE + 2);
    let failed = end_delegate(&mut world, TaskResult::Failure { reason: FAILURE.into() });
    read_inbox(&mut world, 1);
    let row = world.record(TASK);
    let [directing, kept_answer, result] = row.unrecorded() else { panic!("two messages and a failed result") };
    assert_eq!(directing.word.number, MESSAGE);
    assert_eq!(kept_answer.word, answer);
    assert_eq!(result.word, failed);
    assert_eq!(result.state.heard, Some(Heard { attempt: 1, at: world.env.wall }));
    assert_eq!(result.word.kind, MessageKind::Result(ResultKind::Failed));
    assert_eq!(result.word.words.as_ref(), FAILURE);
    assert_tasks_codec(row.clone());
    let activations = world.activations(TASK);
    world.terminal(TASK, End::Parked);
    assert_eq!(world.activations(TASK), activations + 1, "one activation for three reminders");
    assert_reminders(
        &world,
        &[(MESSAGE, Party::Person(7)), (answer.number, answer.from), (failed.number, failed.from)],
    );
    world.claim(TASK, 2);
    assert_eq!(
        record_words(&mut world, &[failed.number]),
        Reply::WordsRecorded { recorded: Box::new([failed.number]), unknown: Box::new([]) }
    );
    assert_eq!(world.record(TASK).unrecorded().len(), 2);
    assert_reminders(&world, &[(MESSAGE, Party::Person(7)), (answer.number, answer.from)]);
}

#[test]
fn kept_failed_results_still_take_count_and_byte_room() {
    for (limits, result_bytes) in [
        (Limits { inbox_messages: 1, run_inbox: 1, ..LIMITS }, FAILURE.len()),
        (Limits { inbox_bytes: LIMITS.result_bytes, ..LIMITS }, LIMITS.result_bytes as usize),
    ] {
        let mut world = goal_with(task(TASK, &[]), &limits, false);
        world.claim(TASK, 1);
        let failed =
            end_delegate(&mut world, TaskResult::Failure { reason: vec![b'x'; result_bytes].into_boxed_slice() });
        read_inbox(&mut world, 1);
        let next = failed.number + 1;
        let reply = say(&mut world, PERSON_PARTY, TASK, next, MessageKind::Words, b"x");
        let Reply::Refused(problem) = reply else { panic!("kept failure must occupy its inbox room: {reply:?}") };
        assert_eq!(problem.why, Refusal::Busy);
        assert!(problem.capacity.is_some());
        assert_eq!(
            record_words(&mut world, &[failed.number]),
            Reply::WordsRecorded { recorded: Box::new([failed.number]), unknown: Box::new([]) }
        );
        assert_eq!(say(&mut world, PERSON_PARTY, TASK, next, MessageKind::Words, b"x"), Reply::Done);
    }
}

#[test]
fn done_cancelled_and_nonkeeping_failed_results_leave_at_the_fence() {
    for (resumes, kind) in [(false, ResultKind::Report), (false, ResultKind::Cancelled), (true, ResultKind::Failed)] {
        let mut world = goal_with(task(TASK, &[]), &LIMITS, resumes);
        world.claim(TASK, 1);
        // Root's authenticated delegate-result path, not a words call naming a result.
        world.send(Event::DelegateResult {
            task: TASK,
            wake: true,
            word: Word {
                forced: false,
                number: MESSAGE,
                from: Party::Task(WATCHED),
                kind: MessageKind::Result(kind),
                words: FAILURE.into(),
                at: world.env.wall,
                hits: 1,
                eligible: false,
                each: false,
                passed: None,
            },
        });
        read_inbox(&mut world, 1);
        assert!(world.record(TASK).inbox.is_empty());
        assert_eq!(world.record(TASK).unrecorded(), []);
    }
}

const OWN_QUESTION: u64 = 40;
const WHY: &[u8] = b"after my person answers";
const MET: &[u8] = b"Your deferral of message 30 is met: the answer to question 40 has come. You deferred it because after my person answers. Record it, or defer it again.";

fn defer_message(world: &mut World, attempt: u32, until: DeferUntil) -> Reply {
    response(world, |reply_to| Event::DeferSubject {
        reply_to,
        task: TASK,
        subject: b"message 30".as_slice().into(),
        attempt,
        until,
        words: WHY.into(),
        message: OWN_QUESTION + 1,
    })
}

fn deferring_an_answer() -> World {
    let mut world = goal();
    world.claim(TASK, 1);
    words(&mut world, MESSAGE);
    read_inbox(&mut world, 1);
    assert_eq!(
        say(&mut world, Party::Task(TASK), WATCHED, OWN_QUESTION, MessageKind::Question, b"which form?"),
        Reply::Done
    );
    assert_eq!(defer_message(&mut world, 1, DeferUntil::Answer { question: OWN_QUESTION }), Reply::Done);
    world.terminal(TASK, End::Parked);
    world.elapse(PACE);
    world
}

#[test]
fn a_kept_message_deferral_is_silent_until_its_answer() {
    let mut world = deferring_an_answer();
    world.restart();
    assert_idle(&world);
    assert_reminders(&world, &[]);
    assert_eq!(
        say(
            &mut world,
            Party::Task(WATCHED),
            TASK,
            OWN_QUESTION + 2,
            MessageKind::Answer { question: OWN_QUESTION },
            b"the second form!"
        ),
        Reply::Done
    );
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Due));
    let context = world.run_context(TASK);
    let entry = context.inbox.iter().find(|word| word.kind == MessageKind::HoldingMet).expect("met entry");
    assert_eq!(entry.words.as_ref(), MET);
    assert_eq!(entry.from, Party::Person(7));
    world.claim(TASK, 2);
    read_inbox(&mut world, 2);
    let state = &world.record(TASK).unrecorded()[0].state;
    assert!(state.deferral.is_none());
    assert_eq!(state.mark, Some(world.env.wall));
}

#[test]
fn a_dead_message_deferral_reminds_in_the_same_decision() {
    let mut world = deferring_an_answer();
    assert_eq!(
        response(&mut world, |reply_to| Event::CancelQuestion { reply_to, task: TASK, question: OWN_QUESTION }),
        Reply::Done
    );
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Due));
    assert!(world.record(TASK).unrecorded()[0].state.deferral.is_none());
    assert_reminders(&world, &[(MESSAGE, Party::Person(7))]);
}

#[test]
fn recording_disarms_the_condition_and_a_late_fence_reopens_nothing() {
    let mut world = goal();
    world.claim(TASK, 1);
    words(&mut world, MESSAGE);
    read_inbox(&mut world, 1);
    world.terminal(TASK, End::Parked);
    world.claim(TASK, 2);
    let entry = world.record(TASK).unrecorded()[0].state.reminder.expect("offered reminder");
    let at = Wall::from_nanos(world.env.wall.as_nanos() + PACE.as_nanos());
    assert_eq!(defer_message(&mut world, 2, DeferUntil::At { at }), Reply::Done);
    assert_eq!(world.record(TASK).subscriptions.len(), 1);
    assert_eq!(
        record_words(&mut world, &[MESSAGE]),
        Reply::WordsRecorded { recorded: Box::new([MESSAGE]), unknown: Box::new([]) }
    );
    assert!(world.record(TASK).subscriptions.is_empty());
    fence(&mut world, 2, 1, entry, &[entry]);
    world.terminal(TASK, End::Parked);
    world.elapse(PACE);
    assert_idle(&world);
    assert_eq!(world.record(TASK).unrecorded(), []);
    assert!(world.run_context(TASK).inbox.is_empty());
}

#[test]
fn words_from_a_lost_start_stay_unheard_until_the_next_fence() {
    let mut world = goal();
    words(&mut world, MESSAGE);
    assert_eq!(world.run_context(TASK).inbox[0].number, MESSAGE);
    world.claim(TASK, 1);
    world.terminal(TASK, End::Failed(Class::Lost));
    assert_eq!(world.record(TASK).unrecorded(), []);
    assert_eq!(world.record(TASK).inbox[0].number, MESSAGE);
    world.advance();
    assert_eq!(world.run_context(TASK).inbox[0].number, MESSAGE);
    world.claim(TASK, 2);
    read_inbox(&mut world, 2);
    assert!(world.record(TASK).inbox.is_empty());
    assert_eq!(world.record(TASK).unrecorded()[0].state.heard, Some(Heard { attempt: 2, at: world.env.wall }));
}

#[test]
fn a_kept_message_from_an_earlier_build_starts_its_pace_at_restore() {
    let mut world = goal();
    world.claim(TASK, 1);
    words(&mut world, MESSAGE);
    read_inbox(&mut world, 1);
    world.terminal(TASK, End::Parked);
    world.claim(TASK, 2);
    read_inbox(&mut world, 2);
    world.terminal(TASK, End::Parked);
    let Stored::Live(row) = world.records.get_mut(&Key::Live(TASK)).expect("stored live row") else { panic!("live") };
    row.agent_mut().expect("agent task").words_woken = MESSAGE;
    row.agent_mut().expect("agent task").unrecorded[0].state = HoldingState::EMPTY;
    // Restart with another wall instant without running the old build's alarm.
    world.env.wall = Wall::from_nanos(world.env.wall.as_nanos() + PACE.as_nanos());
    world.restart();
    let state = &world.record(TASK).unrecorded()[0].state;
    assert_eq!(state.heard, Some(Heard { attempt: 0, at: world.env.wall }));
    assert_eq!(state.mark, Some(world.env.wall));
    assert_eq!(world.record(TASK).words_woken(), MESSAGE);
    world.elapse(BEFORE_PACE);
    assert_idle(&world);
    world.elapse(TICK);
    assert_reminders(&world, &[(MESSAGE, Party::Person(7))]);
}

#[test]
fn a_reminder_runs_before_nothing_awaited() {
    let mut world = World::new(9236, LIMITS);
    world.make(PERSON_PARTY, vec![task(TASK, &[])]);
    world.claim(TASK, 1);
    words(&mut world, MESSAGE);
    read_inbox(&mut world, 1);
    world.terminal(TASK, End::Parked);
    assert!(world.record(TASK).inbox.is_empty(), "the park reminds instead of numbering NothingAwaited");
    assert_reminders(&world, &[(MESSAGE, Party::Person(7))]);
    world.claim(TASK, 2);
    read_inbox(&mut world, 2);
    world.terminal(TASK, End::Parked);
    assert_eq!(world.record(TASK).inbox[0].kind, MessageKind::NothingAwaited);
}

fn assert_tasks_codec(before: TaskRecord) {
    use jig_protocol_store_records::codec::tasks as codec;
    let limits = codec::limits(&LIMITS).expect("world limits");
    let cold = Stored::LiveCold {
        number: TASK,
        spec: Box::new(before.spec.clone()),
        contract: before.contract.clone(),
        authority: before.authority.clone(),
        instructions: before.instructions().map(Box::from),
    };
    let cold = codec::encode(&cold, &limits, &[]).expect("cold record");
    let live = Stored::Live(Box::new(before.clone()));
    let hot = codec::encode(&live, &limits, &[]).expect("hot record");
    assert_eq!(codec::decode_live(&hot, &cold, &limits, &[]), Ok(live));
    // BeforeTalk is also used by retained records without a talk.
    let ended = Stored::Ended(Box::new(before));
    let bytes = codec::encode(&ended, &limits, &[]).expect("whole record");
    assert_eq!(codec::decode(&bytes, &limits, &[]), Ok(ended));
}
