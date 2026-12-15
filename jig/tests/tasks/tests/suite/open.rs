//! Open and finite runs after the same committed turn (domain/tasks/lifecycle-endings.md, 2).
use jig_domain_tasks::{
    self as tasks, Accepted, Active, Amendment, Cancel, Closing, End, EndKind, EndedBy, Ending, Event, Executor, Flags,
    Hold, InvalidResult, Key, Line, MessageKind, Models, New, Operation, Party, PersonAddress, Phase, Problem, Refusal,
    Release, Stage, Stored, TaskResult, Tries, Was, Word,
};
use jig_tasks_world::{LIMITS, MEMBER, Reply, World, task};
use skein_lib::Duration;

#[path = "../open/resume.rs"]
mod resume;

#[path = "../open/llm_change.rs"]
mod llm_change;

fn claimed(flags: Flags) -> World {
    let mut chat = task(1, &[]);
    chat.flags = flags;
    claimed_task(chat)
}

fn claimed_task(chat: New) -> World {
    let mut w = World::new(327, LIMITS);
    assert_eq!(w.make(Party::Person(1), vec![chat]), Reply::Made(vec![1]));
    w.claim_task(1);
    w
}

fn commit_turn(w: &mut World, attempt: u64, read: Option<u64>) {
    let outstanding =
        w.record(1).inbox.iter().filter(|word| Some(word.number) <= read).map(|word| word.number).collect();
    let reply_to = w.to();
    let call = reply_to.into_token();
    w.send(Event::Turn {
        holding_offers: Box::new([]),
        reply_to: skein_lib::ReplyTo::new(call),
        task: 1,
        attempt,
        turn: 1,
        read,
        refused: Box::new([]),
        offered: read,
        outstanding,
        cumulative: 0,
    });
    assert_eq!(w.replies[&call.raw()], Reply::Turn(Accepted::New));
}

fn raw_finish() -> End {
    End::Finished {
        result: TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() },
        cancel_delegates: false,
    }
}

fn replied(flags: Flags) -> World {
    after_turn(
        flags,
        End::Finished {
            result: TaskResult::Verdict { raised: Box::new([]), fields: Box::new([]), code: 0, words: Box::new([]) },
            cancel_delegates: false,
        },
    )
}

fn after_turn(flags: Flags, end: End) -> World {
    let mut w = claimed(flags);
    commit_turn(&mut w, 1, None);
    w.terminal(1, end);
    w
}

fn committed_turn(w: &World) {
    assert_eq!(w.record(1).last_reply(), 1);
    assert_eq!((w.record(1).attempt, w.record(1).turn()), (1, 1));
    assert!(w.records.values().any(|row| matches!(row,
        Stored::Activity(row) if row.task == 1 && row.line == Line::Turn {
            reply: 1, attempt: 1, turn: 1, read: None,
        }
    )));
}

fn past_backoff(w: &mut World) {
    let retries = w.env.limits.retries;
    let longest = [
        retries.transient,
        retries.permanent,
        retries.run,
        retries.agent,
        retries.lost,
        retries.invalid,
        retries.infrastructure,
    ]
    .into_iter()
    .map(|retry| retry.max)
    .max()
    .expect("retry classes");
    w.elapse(longest.saturating_add(Duration::from_nanos(1)));
}

fn say(w: &mut World, number: u64) -> Reply {
    let reply_to = w.to();
    let call = reply_to.into_token().raw();
    w.send(Event::Message {
        reply_to: skein_lib::ReplyTo::new(skein_lib::Token::new(call)),
        project: 1,
        operation: tasks::Message {
            task: 1,
            word: Word {
                forced: false,
                number,
                from: Party::Person(1),
                kind: MessageKind::Words,
                words: b"again".as_slice().into(),
                at: w.env.wall,
                hits: 1,
                eligible: true,
                each: false,
                passed: None,
            },
        },
    });
    w.replies[&call].clone()
}

#[test]
fn an_open_chats_invalid_finish_after_its_reply_parks_once() {
    let mut w = replied(Flags { conversation: true, ended_by: EndedBy::Requester, ..Flags::PLAIN });
    committed_turn(&w);
    assert_eq!(w.record(1).parked_result(), None);
    assert_eq!(w.record(1).tries(), Tries::NONE);
    assert_eq!(w.record(1).run().expect("hosted fixture").invalid_result, None);
    assert_eq!(w.record(1).phase, Phase::Active(Active::Idle));
    assert_eq!(w.activations(1), 1);
    past_backoff(&mut w);
    assert_eq!(w.record(1).phase, Phase::Active(Active::Idle));
    assert_eq!(w.activations(1), 1);
    say(&mut w, 1);
    assert_eq!(w.record(1).phase, Phase::Active(Active::Due));
    assert_eq!(w.activations(1), 2);
    say(&mut w, 2);
    assert_eq!(w.activations(1), 2);
}

#[test]
fn a_finite_tasks_invalid_finish_after_its_reply_retries() {
    let mut w = replied(Flags::PLAIN);
    committed_turn(&w);
    assert_eq!(w.record(1).tries().invalid, 1);
    assert_eq!(w.record(1).run().expect("hosted fixture").invalid_result, Some(InvalidResult::Form));
    assert!(matches!(w.record(1).phase, Phase::Active(Active::BackingOff { .. })));
    assert_eq!(w.activations(1), 1);
    past_backoff(&mut w);
    assert_eq!(w.record(1).phase, Phase::Active(Active::Due));
    assert_eq!(w.activations(1), 2);
    assert_eq!(w.contexts[&1].invalid_result, Some(InvalidResult::Form));
}

#[test]
fn a_batchs_requester_authority_takes_one_shape() {
    const PARENT: u64 = 1;
    const BATCH_PERSON: u64 = 7;
    const BATCH_REQUESTER: Party = Party::Person(BATCH_PERSON);
    const AGENT: Executor = Executor::Agent { charter: 1 };
    const OPEN: Flags = Flags { conversation: true, ended_by: EndedBy::Requester, ..Flags::PLAIN };
    let accepted = Reply::Made(vec![MEMBER]);
    let refused = Reply::Refused(Problem::new(Some(MEMBER), Refusal::Contract));
    for (name, flags, executor, creator, expected) in [
        ("person's agent conversation", OPEN, AGENT, BATCH_REQUESTER, accepted.clone()),
        (
            "person executor",
            OPEN,
            Executor::Person(PersonAddress::Person(BATCH_PERSON)),
            BATCH_REQUESTER,
            refused.clone(),
        ),
        ("procedure executor", OPEN, Executor::Procedure { connector: 1, code: 1 }, BATCH_REQUESTER, refused.clone()),
        ("no conversation", Flags { conversation: false, ..OPEN }, AGENT, BATCH_REQUESTER, refused.clone()),
        ("task creator", OPEN, AGENT, Party::Task(PARENT), refused.clone()),
        ("deployment creator", OPEN, AGENT, Party::Deployment { project: 1 }, refused.clone()),
        ("zero person", OPEN, AGENT, Party::Person(0), refused),
        ("result authority control", Flags::PLAIN, AGENT, BATCH_REQUESTER, accepted),
    ] {
        let mut w = World::new(328, LIMITS);
        w.make(BATCH_REQUESTER, vec![task(PARENT, &[])]);
        let before = w.live();
        let records = w.records.clone();
        let mut member = task(MEMBER, &[]);
        member.flags = flags;
        member.executor = executor;
        assert_eq!(w.make(creator, vec![member]), expected, "{name}");
        match expected {
            Reply::Made(_) => {
                assert_eq!(w.live(), before + 1, "{name}");
                assert_eq!(w.record(MEMBER).flags.ended_by, flags.ended_by, "{name}");
                assert_eq!(w.record(MEMBER).executor(), executor, "{name}");
                assert_eq!(w.record(MEMBER).requester, creator, "{name}");
            }
            Reply::Refused(_) => {
                assert_eq!(w.live(), before, "{name}");
                assert_eq!(w.records, records, "{name}");
            }
            Reply::WordsRecorded { .. }
            | Reply::Lifted { .. }
            | Reply::Done
            | Reply::Acknowledged(_)
            | Reply::Turn(_)
            | Reply::WriterWaiting(_) => {
                panic!("batch outcome")
            }
        }
    }
}

#[test]
fn an_open_task_held_from_active_keeps_open_and_rewraps_the_hold() {
    const CHAT: u64 = 1;
    const FIRST_ATTEMPT: u64 = 1;
    const NEXT_ATTEMPT: u64 = 2;
    let mut w = claimed(Flags { conversation: true, ended_by: EndedBy::Requester, ..Flags::PLAIN });
    commit_turn(&mut w, FIRST_ATTEMPT, None);
    let replies = w.record(CHAT).replies().to_vec();
    w.send(Event::HoldTask { task: CHAT, why: Hold::Stopped });
    assert_eq!(
        w.record(CHAT).phase,
        Phase::Held { was: Was::Active(Active::Running { attempt: FIRST_ATTEMPT }), why: Hold::Stopped, source: None }
    );
    assert_eq!(w.terminal(CHAT, raw_finish()), Reply::Acknowledged(Accepted::New));
    assert_eq!(w.record(CHAT).phase, Phase::Held { was: Was::Active(Active::Idle), why: Hold::Stopped, source: None });
    assert_eq!(w.record(CHAT).tries(), Tries::NONE);
    assert_eq!(w.record(CHAT).last_answer(), Some(FIRST_ATTEMPT));
    assert_eq!(w.record(CHAT).flags.ended_by, EndedBy::Requester);
    assert!(w.results.is_empty());
    assert_eq!(w.activations(CHAT), 1);
    assert_eq!(
        control(&mut w, Operation::Release(Release { task: 1, revision: None, again: None, message: None })),
        Reply::Done
    );
    assert_eq!(w.record(CHAT).phase, Phase::Active(Active::Due));
    assert_eq!(w.activations(CHAT), 2);
    assert_eq!(w.record(CHAT).tries(), Tries::NONE);
    assert!(w.results.is_empty());
    committed_turn(&w);
    assert_eq!(w.record(CHAT).replies(), replies);
    w.claim(CHAT, NEXT_ATTEMPT);
    assert_eq!(w.terminal(CHAT, raw_finish()), Reply::Acknowledged(Accepted::New));
    assert_eq!(w.record(CHAT).phase, Phase::Active(Active::Idle));
    assert_eq!(w.record(CHAT).tries(), Tries::NONE);
    assert_eq!(w.record(CHAT).last_answer(), Some(NEXT_ATTEMPT));
    assert_eq!(w.activations(CHAT), 2);
    assert_eq!(w.record(CHAT).last_reply(), 1);
    assert_eq!(w.record(CHAT).replies(), replies);
    assert!(w.results.is_empty());
}

fn control(w: &mut World, operation: Operation) -> Reply {
    let reply_to = w.to();
    let call = reply_to.into_token().raw();
    let reply_to = skein_lib::ReplyTo::new(skein_lib::Token::new(call));
    let by = Party::Person(1);
    w.send(match operation {
        Operation::Cancel(operation) => Event::Cancel { reply_to, by, operation },
        Operation::Release(operation) => Event::Release { reply_to, by, operation },
        _ => unreachable!("control operation"),
    });
    w.replies[&call].clone()
}

fn run_ended(w: &World, attempt: u64, end: EndKind) {
    let line = Line::RunEnded { attempt, end, spent: 0, bound: None, cut: Box::new([]) };
    assert!(w.records.values().any(|row| matches!(row, Stored::Activity(row) if row.task == 1 && row.line == line)));
}

fn cancelled(w: &World, ending: &Ending, at: skein_lib::Wall, partial: Option<TaskResult>) {
    assert_eq!(
        ending,
        &Ending::Cancelled { by: Party::Person(1), at, reason: b"stop".as_slice().into(), result: partial }
    );
    assert_eq!(w.results.len(), 1);
    let Stored::Ended(row) = &w.records[&Key::Ended(1)] else { panic!("ended task record") };
    assert_eq!(row.phase, Phase::Ended(ending.clone()));
    assert_eq!(row.tries(), Tries::NONE);
    assert_eq!(w.live(), 0);
}

#[test]
fn an_open_raw_finish_while_narrowing_goes_due() {
    const CHAT: u64 = 1;
    const ATTEMPT: u64 = 1;
    let mut chat = task(CHAT, &[]);
    chat.flags = Flags { conversation: true, ended_by: EndedBy::Requester, ..Flags::PLAIN };
    chat.authority.models = Models::Named(0b11);
    let mut w = claimed_task(chat);
    commit_turn(&mut w, ATTEMPT, None);
    let replies = w.record(CHAT).replies().to_vec();
    let mut authority = w.record(CHAT).authority.clone();
    authority.models = Models::Named(0b01);
    let reply_to = w.to();
    let call = reply_to.into_token().raw();
    w.send(Event::Amend {
        reads_project: false,
        operation: tasks::Amend {
            funder: None,
            task: CHAT,
            message: 1,
            stop_run: true,
            amendment: Box::new(Amendment {
                wake_mark: None,
                cadence: None,
                name: None,
                tracked: None,
                addressed: None,
                instructions: None,
                release: None,
                spec: None,
                wake: None,
                dependencies: None,
                authority: Some(authority),
                llm: None,
                reason: b"narrow".as_slice().into(),
            }),
        },
        places: Box::new([]),
        reply_to: skein_lib::ReplyTo::new(skein_lib::Token::new(call)),
        by: Party::Person(1),
    });
    assert_eq!(w.replies[&call], Reply::Done);
    assert!(w.record(CHAT).run().expect("hosted fixture").narrowing);
    assert!(w.stops.contains(&(CHAT, ATTEMPT)));
    assert_eq!(w.terminal(CHAT, raw_finish()), Reply::Acknowledged(Accepted::New));
    assert_eq!(w.record(CHAT).phase, Phase::Active(Active::Due));
    assert_eq!(w.record(CHAT).authority.models, Models::Named(0b01));
    assert!(!w.record(CHAT).run().expect("hosted fixture").narrowing);
    assert_eq!(w.record(CHAT).tries(), Tries::NONE);
    assert_eq!(w.record(CHAT).last_answer(), Some(ATTEMPT));
    assert_eq!(w.record(CHAT).replies(), replies);
    committed_turn(&w);
    assert!(w.results.is_empty());
    assert!(!w.records.contains_key(&Key::Ended(CHAT)));
    assert_eq!(w.activations(CHAT), 2);
    run_ended(&w, ATTEMPT, EndKind::Cancelled);
}

#[test]
fn an_open_task_held_from_closing_drops_open() {
    const CHAT: u64 = 1;
    const ATTEMPT: u64 = 1;
    let mut w = claimed(Flags { conversation: true, ended_by: EndedBy::Requester, ..Flags::PLAIN });
    commit_turn(&mut w, ATTEMPT, None);
    let at = w.env.wall;
    assert_eq!(
        control(
            &mut w,
            Operation::Cancel(Cancel { task: 1, reason: b"stop".as_slice().into(), grace: None, message: None })
        ),
        Reply::Done
    );
    assert!(matches!(w.record(CHAT).phase, Phase::Closing(Closing { stage: Stage::Run { attempt: ATTEMPT }, .. })));
    w.send(Event::HoldTask { task: CHAT, why: Hold::Stopped });
    assert!(matches!(w.record(CHAT).phase, Phase::Held { was: Was::Closing(_), .. }));
    assert_eq!(w.terminal(CHAT, raw_finish()), Reply::Acknowledged(Accepted::New));
    let partial = TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() };
    let ending = Ending::Cancelled {
        by: Party::Person(1),
        at,
        reason: b"stop".as_slice().into(),
        result: Some(partial.clone()),
    };
    assert_eq!(
        w.record(CHAT).phase,
        Phase::Held {
            was: Was::Closing(Closing { stage: Stage::Delegates, ending: ending.clone() }),
            why: Hold::Stopped,
            source: None,
        }
    );
    assert_eq!(w.record(CHAT).tries(), Tries::NONE);
    assert_eq!(w.record(CHAT).last_answer(), Some(ATTEMPT));
    committed_turn(&w);
    assert!(w.results.is_empty());
    assert_eq!(w.activations(CHAT), 1);
    assert_eq!(
        control(&mut w, Operation::Release(Release { task: 1, revision: None, again: None, message: None })),
        Reply::Done
    );
    w.settle(CHAT);
    cancelled(&w, &w.results[&CHAT], at, Some(partial));
    let Stored::Ended(row) = &w.records[&Key::Ended(CHAT)] else { panic!("ended task record") };
    assert_eq!(row.last_reply(), 1);
    run_ended(&w, ATTEMPT, EndKind::Cancelled);
}

#[test]
fn an_open_runs_refused_end_backs_off_and_counts_a_refusal() {
    const CHAT: u64 = 1;
    const ATTEMPT: u64 = 1;
    let mut w = claimed(Flags { conversation: true, ended_by: EndedBy::Requester, ..Flags::PLAIN });
    commit_turn(&mut w, ATTEMPT, None);
    assert_eq!(w.terminal(CHAT, End::Refused), Reply::Acknowledged(Accepted::New));
    assert!(matches!(w.record(CHAT).phase, Phase::Active(Active::BackingOff { .. })));
    assert_eq!(w.record(CHAT).run().expect("hosted fixture").refusals, 1);
    assert_eq!(w.record(CHAT).tries(), Tries::NONE);
    assert_eq!(w.record(CHAT).last_answer(), Some(ATTEMPT));
    assert!(w.results.is_empty());
    assert_eq!(w.activations(CHAT), 1);
    committed_turn(&w);
    run_ended(&w, ATTEMPT, EndKind::Refused);
    past_backoff(&mut w);
    assert_eq!(w.record(CHAT).phase, Phase::Active(Active::Due));
    assert_eq!(w.record(CHAT).run().expect("hosted fixture").refusals, 1);
    assert_eq!(w.record(CHAT).tries(), Tries::NONE);
    assert!(w.results.is_empty());
    assert_eq!(w.activations(CHAT), 2);
    committed_turn(&w);
}

#[test]
fn an_open_runs_recheck_goes_due_without_a_try() {
    const CHAT: u64 = 1;
    const ATTEMPT: u64 = 1;
    let mut w = claimed(Flags { conversation: true, ended_by: EndedBy::Requester, ..Flags::PLAIN });
    commit_turn(&mut w, ATTEMPT, None);
    assert_eq!(w.terminal(CHAT, End::Recheck), Reply::Acknowledged(Accepted::New));
    assert_eq!(w.record(CHAT).phase, Phase::Active(Active::Due));
    assert_eq!(w.record(CHAT).tries(), Tries::NONE);
    assert_eq!(w.record(CHAT).run().expect("hosted fixture").refusals, 0);
    assert_eq!(w.record(CHAT).last_answer(), Some(ATTEMPT));
    assert_eq!(w.activations(CHAT), 2);
    assert!(w.results.is_empty());
    committed_turn(&w);
    run_ended(&w, ATTEMPT, EndKind::Refused);
}

/// A worker stop has its own end, keeps the committed turn, and wakes again at the window (executors.md, 6).
#[test]
fn an_open_runs_suspended_end_keeps_its_worker_and_committed_turn() {
    const CHAT: u64 = 1;
    const ATTEMPT: u64 = 1;
    let mut w = claimed(Flags { conversation: true, ended_by: EndedBy::Requester, ..Flags::PLAIN });
    commit_turn(&mut w, ATTEMPT, None);
    let since = w.env.wall;
    let window = Duration::from_secs(30);
    let end = End::Suspended(tasks::Suspended { worker: 2, why: tasks::SuspendWhy::Stopped, window });
    assert_eq!(w.terminal(CHAT, end), Reply::Acknowledged(Accepted::New));
    assert_eq!(w.record(CHAT).phase, Phase::Active(Active::Due));
    assert_eq!((w.record(CHAT).tries(), w.record(CHAT).run().expect("hosted fixture").refusals), (Tries::NONE, 0));
    assert_eq!(
        w.record(CHAT).suspension(),
        Some(tasks::Suspension {
            worker: 2,
            since,
            until: skein_lib::Wall::from_nanos(since.as_nanos() + window.as_nanos()),
        })
    );
    assert_eq!(w.activations(CHAT), 2);
    assert!(w.results.is_empty());
    committed_turn(&w);
    let kind = EndKind::Suspended { worker: 2, why: tasks::SuspendWhy::Stopped };
    run_ended(&w, ATTEMPT, kind.clone());
    let Stored::Attempt(attempt) = &w.records[&Key::Attempt { task: CHAT, attempt: ATTEMPT }] else {
        panic!("closed attempt")
    };
    assert_eq!((attempt.end.as_ref(), attempt.ended), (Some(&kind), Some(since)));
    w.elapse(window);
    assert_eq!(w.activations(CHAT), 3);
    w.claim(CHAT, 2);
    assert_eq!(w.record(CHAT).suspension(), None);
    assert_eq!(w.record(CHAT).run().expect("hosted fixture").suspended, window.as_nanos());
}

#[test]
fn a_finish_grace_cancels_an_idle_open_task_at_once() {
    const CHAT: u64 = 1;
    const GRACE: Duration = Duration::from_secs(5);
    const BEFORE_GRACE: Duration = Duration::from_secs(4);
    const LAST_SECOND: Duration = Duration::from_secs(1);
    let mut open = replied(Flags { conversation: true, ended_by: EndedBy::Requester, ..Flags::PLAIN });
    let at = open.env.wall;
    let now = open.env.now;
    let cancel =
        Operation::Cancel(Cancel { task: 1, reason: b"stop".as_slice().into(), grace: Some(GRACE), message: Some(1) });
    assert_eq!(control(&mut open, cancel.clone()), Reply::Done);
    assert!(open.record(CHAT).grace.is_none());
    open.settle(CHAT);
    cancelled(&open, &open.results[&CHAT], at, None);
    assert_eq!(open.env.wall, at);
    assert_eq!(open.env.now, now);
    assert_eq!(open.activations(CHAT), 1);
    let Stored::Ended(row) = &open.records[&Key::Ended(CHAT)] else { panic!("ended open task") };
    assert_eq!(row.last_reply(), 1);
    assert_eq!(row.ended_at, Some(at));

    let mut finite = claimed(Flags::PLAIN);
    commit_turn(&mut finite, 1, None);
    let reply_to = finite.to();
    finite.send(Event::Subscribe {
        reads_project: false,
        reply_to,
        task: CHAT,
        subscription: jig_domain_tasks::Subscription {
            number: 1,
            kind: jig_domain_tasks::SubscriptionKind::Timer { at: skein_lib::Wall::from_nanos(u64::MAX), period: None },
        },
    });
    finite.terminal(CHAT, End::Parked);
    let until = skein_lib::Wall::from_nanos(at.as_nanos() + GRACE.as_nanos());
    assert_eq!(control(&mut finite, cancel), Reply::Done);
    assert_eq!(finite.record(CHAT).grace.as_ref().expect("finite grace").until, until);
    assert_eq!(finite.record(CHAT).inbox.len(), 1);
    assert_eq!(finite.record(CHAT).inbox[0].number, 1);
    assert_eq!(finite.record(CHAT).inbox[0].words.as_ref(), b"stop");
    assert_eq!(finite.activations(CHAT), 2);
    finite.elapse(BEFORE_GRACE);
    assert_eq!(finite.record(CHAT).phase, Phase::Active(Active::Due));
    assert!(finite.results.is_empty());
    assert_eq!(finite.record(CHAT).tries(), Tries::NONE);
    committed_turn(&finite);
    finite.elapse(LAST_SECOND);
    finite.settle(CHAT);
    cancelled(&finite, &finite.results[&CHAT], until, None);
    assert_eq!(finite.env.wall, until);
    assert_eq!(finite.env.now, now.saturating_add(GRACE));
    assert_eq!(finite.activations(CHAT), 2);
    let Stored::Ended(row) = &finite.records[&Key::Ended(CHAT)] else { panic!("ended finite task") };
    assert_eq!(row.last_reply(), 1);
    assert_eq!(row.ended_at, Some(until));
}

#[test]
fn an_open_chat_wakes_once_per_unread_message() {
    const CHAT: u64 = 1;
    const NEXT_ATTEMPT: u64 = 2;
    const FIRST_MESSAGE: u64 = 1;
    const NEXT_MESSAGE: u64 = 2;
    let mut w = replied(Flags { conversation: true, ended_by: EndedBy::Requester, ..Flags::PLAIN });
    assert_eq!(say(&mut w, FIRST_MESSAGE), Reply::Done);
    assert_eq!(w.activations(CHAT), 2);
    assert_eq!(w.record(CHAT).inbox.len(), 1);
    assert_eq!(w.record(CHAT).inbox[0].words.as_ref(), b"again");
    w.claim(CHAT, NEXT_ATTEMPT);
    commit_turn(&mut w, NEXT_ATTEMPT, Some(FIRST_MESSAGE));
    assert_eq!(w.terminal(CHAT, raw_finish()), Reply::Acknowledged(Accepted::New));
    assert_eq!(w.record(CHAT).phase, Phase::Active(Active::Idle));
    assert_eq!(w.record(CHAT).tries(), Tries::NONE);
    assert_eq!(w.record(CHAT).last_message, FIRST_MESSAGE);
    assert_eq!(w.record(CHAT).last_reply(), 2);
    assert!(w.record(CHAT).inbox.is_empty());
    assert_eq!(w.activations(CHAT), 2);
    assert!(w.results.is_empty());
    let before = w.records.clone();
    assert_eq!(say(&mut w, FIRST_MESSAGE), Reply::Refused(Problem::new(Some(CHAT), Refusal::Read)));
    assert_eq!(w.records, before);
    assert_eq!(w.activations(CHAT), 2);
    assert_eq!(say(&mut w, NEXT_MESSAGE), Reply::Done);
    assert_eq!(w.record(CHAT).phase, Phase::Active(Active::Due));
    assert_eq!(w.activations(CHAT), 3);
    assert_eq!(w.record(CHAT).inbox.len(), 1);
    assert_eq!(w.record(CHAT).inbox[0].number, NEXT_MESSAGE);
    assert_eq!(w.record(CHAT).inbox[0].words.as_ref(), b"again");
    assert_eq!(w.record(CHAT).tries(), Tries::NONE);
    assert_eq!(w.record(CHAT).last_reply(), 2);
    assert!(w.results.is_empty());
    assert!(w.records.values().any(|row| matches!(row,
        Stored::Activity(row) if row.task == CHAT && row.line == Line::Turn {
            reply: 2, attempt: NEXT_ATTEMPT, turn: 1, read: Some(FIRST_MESSAGE),
        }
    )));
}
