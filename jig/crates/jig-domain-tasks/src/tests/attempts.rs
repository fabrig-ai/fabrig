//! Attempt and hold history through the tasks step.
#![expect(clippy::disallowed_types, reason = "the existing step harness returns ordinary Rust request lists")]
use super::revisions::{Harness, task, to};
use crate::{Active, AttemptRow, Cause, End, EndKind, Event, Key, Phase, Request, Stored};
use skein_lib::Wall;

fn claim(h: &mut Harness, attempt: u64, at: u64) -> Vec<Request> {
    claim_with_sources(h, attempt, at, None)
}
fn claim_with_sources(h: &mut Harness, attempt: u64, at: u64, sources: Option<crate::ClaimSources>) -> Vec<Request> {
    h.env.wall = Wall::from_nanos(at.checked_sub(1).unwrap());
    h.send(Event::Prepare { reply_to: to(), task: 1 });
    h.env.wall = Wall::from_nanos(at);
    h.send(Event::Claim {
        sources,
        fresh: None,
        session_end: None,
        offered: crate::Reasons::ALL,
        reasons: crate::Reasons::FIRST,
        account: None,
        reply_to: to(),
        task: 1,
        attempt,
        resumed: false,
        budget: 10,
        writes: Box::new([]),
    })
}
fn start(h: &mut Harness, attempt: u64, at: u64) -> Vec<Request> {
    h.env.wall = Wall::from_nanos(at);
    h.send(Event::Started { task: 1, attempt })
}
fn end(h: &mut Harness, attempt: u64, at: u64, end: End) -> Vec<Request> {
    h.env.wall = Wall::from_nanos(at);
    h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: 1,
        attempt,
        end,
        saved: None,
        cause: Cause::Unpriced,
        stopped: crate::RunStop::empty(),
    })
}
fn row(h: &Harness, attempt: u64) -> &AttemptRow {
    let Stored::Attempt(row) = &h.stored[&Key::Attempt { task: 1, attempt }] else { panic!("attempt row") };
    row
}
fn puts(out: &[Request]) -> usize {
    let mut count: usize = 0;
    for request in out {
        if let Request::Save { record: Stored::Attempt(_) } = request {
            count = count.checked_add(1).unwrap();
        }
    }
    count
}

#[test]
fn a_claim_opens_the_agents_hosted_run() {
    const ATTEMPT: u64 = 1;
    const CLAIMED: u64 = 10;
    let mut h = Harness::new();
    h.make([task(1, &[])].into());
    claim(&mut h, ATTEMPT, CLAIMED);
    let row = h.domain.task(1).expect("claimed task");
    let run = &row.agent().expect("agent part").run;
    assert!(run.activation_open);
    let open = run.open_attempt.as_ref().expect("claim opens an attempt");
    assert_eq!((open.attempt, open.claimed), (ATTEMPT, Some(Wall::from_nanos(CLAIMED))));
    assert_eq!((run.reasons, run.offered, run.run_since), (crate::Reasons::FIRST, crate::Reasons::ALL, None));
}

#[test]
fn a_failure_within_its_tries_updates_the_hosted_run() {
    const ATTEMPT: u64 = 1;
    const CLASS: crate::Class = crate::Class::Transient;
    let mut h = Harness::new();
    h.make([task(1, &[])].into());
    claim(&mut h, ATTEMPT, 10);
    start(&mut h, ATTEMPT, 11);
    end(&mut h, ATTEMPT, 12, End::Failed(CLASS));
    let row = h.domain.task(1).expect("retrying task");
    let Phase::Active(Active::BackingOff { .. }) = row.phase else { panic!("failure has tries left") };
    let run = &row.agent().expect("agent part").run;
    assert_eq!(run.tries, crate::Tries { transient: 1, ..crate::Tries::NONE });
    assert_eq!(run.last_answer, Some(ATTEMPT));
    assert!(run.open_attempt.is_none());
    assert_eq!(
        run.retry_notice,
        Some(crate::RetryNotice::Failed {
            class: CLASS,
            count: 1,
            allowance: h.env.limits.retries.of(CLASS).retries,
            reason: None,
        })
    );
}

#[test]
fn a_run_that_meets_a_bound_holds_its_task_open_with_no_try_and_no_second_activation() {
    use crate::{Bound, EndedBy, Exceeded, Flags, Hold, Retention, Tries, Was};
    let bound = Exceeded { bound: Bound::Reasoning, value: 2048 };
    let chat = Flags { conversation: true, listed: true, retention: Retention::Kept, ended_by: EndedBy::Requester };
    for flags in [Flags::PLAIN, chat] {
        let mut h = Harness::new();
        let mut new = task(1, &[]);
        new.flags = flags;
        h.make([new].into());
        claim(&mut h, 1, 10);
        start(&mut h, 1, 11);
        end(&mut h, 1, 12, End::Exceeded(bound));
        let row = h.domain.task(1).expect("held task");
        assert_eq!(row.phase, Phase::Held { was: Was::Active(Active::Due), why: Hold::Exceeded(bound), source: None });
        assert_eq!(row.tries(), Tries::NONE);
        let run = row.run().expect("hosted run");
        assert_eq!((run.refusals, &run.retry_notice), (0, &None));
        assert_eq!(row.attempt, 1);
        assert_eq!(h.domain.next_deadline(), None, "nothing is due to run it again");
        assert!(!h.stored.contains_key(&Key::Ended(1)), "the hold ends nothing");
    }
}

#[test]
fn a_failed_run_keeps_cut_commands_in_start_order() {
    use crate::{Class, Line, RunStop};
    const TASK: u64 = 1;
    const ATTEMPT: u64 = 1;
    const FIRST: &[u8] = b"first command";
    const LAST: &[u8] = b"last command";
    let mut h = Harness::new();
    h.make([task(TASK, &[])].into());
    claim(&mut h, ATTEMPT, 10);
    start(&mut h, ATTEMPT, 11);
    let cut: crate::CutDescriptions = Box::new([Box::from(FIRST), Box::new([]), Box::from(LAST)]);
    let out = h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: TASK,
        attempt: ATTEMPT,
        end: End::Failed(Class::Run),
        saved: None,
        cause: Cause::Unpriced,
        stopped: RunStop::new(None, cut.clone()).expect("whole command descriptions"),
    });
    let expected = Line::RunEnded {
        attempt: ATTEMPT,
        end: EndKind::Failed { class: Class::Run, invalid_result: None, unreadable: None },
        spent: 0,
        bound: None,
        cut,
    };
    let mut found = false;
    for request in &out {
        if let Request::Save { record: Stored::Activity(row) } = request
            && row.task == TASK
            && row.line == expected
        {
            found = true;
        }
    }
    assert!(found, "the failure's activity retains both named and unnamed commands in order");
}

#[test]
fn only_an_unreadable_result_keeps_its_reason_on_the_attempt_end() {
    use crate::{Class, InvalidResult, Line, RetryNotice, TaskResult};

    let words = [b'x'; 127];
    let mut writer = skein_lib::Writer::new(129);
    writer.put(&words).unwrap();
    writer.put("é".as_bytes()).unwrap();
    let uncut = writer.finish();
    for (class, invalid_result) in [
        (Class::Invalid, None),
        (Class::Invalid, Some(InvalidResult::Form)),
        (Class::Transient, None),
        (Class::Infrastructure, None),
        (Class::Permanent, None),
        (Class::Run, None),
        (Class::Agent, None),
        (Class::Lost, None),
    ] {
        let mut h = Harness::new();
        h.make([task(1, &[])].into());
        claim(&mut h, 1, 10);
        start(&mut h, 1, 11);
        let outcome = if invalid_result.is_some() {
            End::Finished {
                result: TaskResult::Verdict {
                    raised: Box::new([]),
                    code: 0,
                    fields: Box::new([]),
                    words: Box::new([]),
                },
                cancel_delegates: false,
            }
        } else {
            End::FailedWithReason { class, reason: uncut.clone() }
        };
        let requests = end(&mut h, 1, 12, outcome);
        let expected = EndKind::Failed {
            class,
            invalid_result,
            unreadable: if class == Class::Invalid && invalid_result.is_none() {
                Some(Box::from(words.as_slice()))
            } else {
                None
            },
        };
        assert_eq!(row(&h, 1).end.as_ref(), Some(&expected), "row gets the end from open_attempt");
        let mut recorded = false;
        for request in &requests {
            if let Request::Save { record: Stored::Activity(activity) } = request
                && let Line::RunEnded { attempt: 1, end, .. } = &activity.line
            {
                assert_eq!(*end, expected, "RunEnded keeps the same end");
                recorded = true;
            }
        }
        assert!(recorded, "RunEnded was saved");
        let run = h.domain.task(1).unwrap().run().unwrap();
        assert!(run.open_attempt.is_none());
        if class == Class::Invalid {
            assert_eq!(
                run.retry_notice,
                Some(RetryNotice::Failed {
                    class,
                    count: 1,
                    allowance: h.env.limits.retries.of(class).retries,
                    reason: if invalid_result.is_none() { Some(Box::from(words.as_slice())) } else { None },
                })
            );
        }
    }
}

fn running_result_conversation() -> Harness {
    let mut h = Harness::new();
    h.make([super::recipes::result_conversation()].into());
    claim(&mut h, 1, 10);
    start(&mut h, 1, 11);
    h
}

#[test]
fn a_result_ended_conversation_parks_until_its_requester_speaks() {
    const TASK: u64 = 1;
    const REQUESTER: u64 = 9;
    const MESSAGE: u64 = 1;
    let mut h = running_result_conversation();
    let tries = h.domain.task(TASK).unwrap().tries();
    let out = end(&mut h, 1, 12, End::Parked);
    for request in out {
        if let Request::NothingAwaitedDue { .. } = request {
            panic!("park asked for a NothingAwaited notice");
        }
    }
    // Even a stale notice decision must not number a word or spend a try.
    h.send(Event::NothingAwaitedNotice { task: TASK, message: MESSAGE });
    let row = h.domain.task(TASK).unwrap();
    assert_eq!(row.phase, Phase::Active(Active::Idle));
    assert_eq!(row.last_message, 0);
    assert!(row.inbox.is_empty());
    assert_eq!(row.tries(), tries);

    h.send(Event::Message {
        reply_to: to(),
        project: 1,
        operation: crate::Message {
            task: TASK,
            word: crate::Word {
                forced: false,
                number: MESSAGE,
                from: crate::Party::Person(REQUESTER),
                kind: crate::MessageKind::Words,
                words: b"Please continue".as_slice().into(),
                at: h.env.wall,
                hits: 1,
                eligible: false,
                each: false,
                passed: None,
            },
        },
    });
    let row = h.domain.task(TASK).unwrap();
    assert_eq!(row.phase, Phase::Active(Active::Due));
    assert_eq!(row.last_message, MESSAGE);
    assert_eq!(row.tries(), tries);
}

#[test]
fn a_result_ended_conversations_finish_parks_the_attempt() {
    for result in [
        crate::TaskResult::Report { raised: Box::new([]), words: b"One more thing".as_slice().into() },
        crate::TaskResult::Failure { reason: b"Could not make the edit".as_slice().into() },
    ] {
        let mut h = running_result_conversation();
        let out = end(&mut h, 1, 12, End::Finished { result, cancel_delegates: false });
        let task = h.domain.task(1).unwrap();
        assert_eq!(task.phase, Phase::Active(Active::Idle));
        assert_eq!(task.tries(), crate::Tries::NONE);
        assert!(task.parked_result().is_none());
        assert_eq!(row(&h, 1).end, Some(EndKind::Parked));
        for request in out {
            if let Request::NothingAwaitedDue { .. } = request {
                panic!("finish asked for a NothingAwaited notice");
            }
        }
    }
}

#[test]
fn cancelling_a_parked_result_ended_conversation_does_not_activate_it() {
    const CHAT: u64 = 1;
    const ATTEMPT: u64 = 1;
    const REQUESTER: crate::Party = crate::Party::Person(9);
    const FINISH_MESSAGE: u64 = 1;
    const GRACE: skein_lib::Duration = skein_lib::Duration::from_secs(5);
    let mut h = running_result_conversation();
    end(&mut h, ATTEMPT, 12, End::Parked);
    let out = h.send(Event::Cancel {
        reply_to: to(),
        by: REQUESTER,
        operation: crate::Cancel {
            task: CHAT,
            reason: b"Close this chat".as_slice().into(),
            grace: Some(GRACE),
            message: Some(FINISH_MESSAGE),
        },
    });
    for request in out {
        if let Request::Activate { context } = request {
            assert_ne!(context.task, CHAT, "cancelling an idle chat must not wake it for a finish turn");
        }
    }
    let task = h.domain.task(CHAT).expect("chat still settling its close");
    let Phase::Closing(closing) = &task.phase else { panic!("expected closing, got {:?}", task.phase) };
    let crate::Ending::Cancelled { by: REQUESTER, at, .. } = closing.ending else {
        panic!("expected the requester's cancellation, got {:?}", closing.ending);
    };
    assert_eq!(at, h.env.wall);
}

#[test]
fn a_result_ended_conversations_run_fault_and_recheck_keep_their_policies() {
    for failed in [true, false] {
        let mut h = running_result_conversation();
        let ending = if failed { End::Failed(crate::Class::Run) } else { End::Recheck };
        end(&mut h, 1, 12, ending);
        let task = h.domain.task(1).unwrap();
        if failed {
            let Phase::Active(Active::BackingOff { .. }) = task.phase else { panic!("run must back off") };
            assert_eq!(task.tries().of(crate::Class::Run), 1);
        } else {
            assert_eq!(task.phase, Phase::Active(Active::Due));
            assert_eq!(task.tries(), crate::Tries::NONE);
        }
    }
}

#[test]
fn a_change_verdict_ends_done_without_a_resource() {
    use crate::{Contract, Ending, TaskResult, Verdict};
    let mut h = Harness::new();
    h.env.limits.result_bytes = 512;
    let mut new = task(1, &[]);
    new.contract = Contract::Change {
        connector: 1,
        kind: 2,
        words: 512,
        choices: Box::new([Verdict { code: 1, words: 256, followups: 0, fields: Box::new([]) }]),
    };
    h.make([new].into());
    claim(&mut h, 1, 10);
    start(&mut h, 1, 11);
    let result =
        TaskResult::Verdict { raised: Box::new([]), code: 1, fields: Box::new([]), words: b"flaky".as_slice().into() };
    end(&mut h, 1, 12, End::Finished { result: result.clone(), cancel_delegates: false });
    h.send(Event::EffectsSettled { task: 1 });
    let out = h.send(Event::Settled { task: 1 });
    let ending = Ending::Done(result);
    let mut ended = None;
    for request in out {
        if let Request::Ended { task: 1, ending, .. } = request {
            ended = Some(ending);
        }
    }
    assert_eq!(ended, Some(ending.clone()));
    let Stored::Ended(row) = &h.stored[&Key::Ended(1)] else { panic!("ended task") };
    assert_eq!(row.phase, Phase::Ended(ending));
}

#[test]
fn phases_keep_two_attempts_not_milestones_and_restart_keeps_the_open_attempt() {
    for restart in [false, true] {
        let mut h = Harness::new();
        h.make([task(1, &[])].into());
        assert_eq!(h.domain.task(1).unwrap().milestone, 2);
        assert_eq!(puts(&claim(&mut h, 1, 10)), 1);
        let from = h.domain.task(1).unwrap().milestone;
        assert_eq!(
            row(&h, 1),
            &AttemptRow {
                sources: None,
                task: 1,
                attempt: 1,
                claimed: Some(Wall::from_nanos(10)),
                started: None,
                ended: None,
                end: None,
                phases: None
            }
        );
        assert_eq!(puts(&start(&mut h, 1, 11)), 1);
        assert_eq!(row(&h, 1).started, Some(Wall::from_nanos(11)));
        let open = h.domain.task(1).unwrap().run().unwrap().open_attempt.clone();
        if restart {
            h.restart();
        }
        assert_eq!(h.domain.task(1).unwrap().run().unwrap().open_attempt, open);
        assert_eq!(puts(&end(&mut h, 1, 12, End::Parked)), 1);
        let idle = h.domain.task(1).unwrap();
        assert_eq!(idle.phase, Phase::Active(Active::Idle));
        assert_eq!(idle.run().unwrap().open_attempt, None);
        assert_eq!(
            row(&h, 1),
            &AttemptRow {
                sources: None,
                task: 1,
                attempt: 1,
                claimed: Some(Wall::from_nanos(10)),
                started: Some(Wall::from_nanos(11)),
                ended: Some(Wall::from_nanos(12)),
                end: Some(EndKind::Parked),
                phases: Some(u32::try_from(idle.milestone - from).unwrap())
            }
        );
        h.env.wall = Wall::from_nanos(13);
        h.send(Event::NothingAwaitedNotice { task: 1, message: 1 });
        assert_eq!(h.domain.task(1).unwrap().phase, Phase::Active(Active::Due));
        assert_eq!(puts(&claim(&mut h, 2, 20)), 1);
        let from = h.domain.task(1).unwrap().milestone;
        assert_eq!(puts(&start(&mut h, 2, 21)), 1);
        assert_eq!(
            puts(&end(
                &mut h,
                2,
                22,
                End::Finished {
                    result: crate::TaskResult::Report { raised: Box::new([]), words: Box::new([]) },
                    cancel_delegates: false
                }
            )),
            1
        );
        assert_eq!(
            row(&h, 2),
            &AttemptRow {
                sources: None,
                task: 1,
                attempt: 2,
                claimed: Some(Wall::from_nanos(20)),
                started: Some(Wall::from_nanos(21)),
                ended: Some(Wall::from_nanos(22)),
                end: Some(EndKind::Finished),
                phases: Some(2)
            }
        );
        h.send(Event::EffectsSettled { task: 1 });
        h.send(Event::Settled { task: 1 });
        let Stored::Ended(ended) = &h.stored[&Key::Ended(1)] else { panic!("ended") };
        assert_eq!(ended.milestone, from + 6);
        assert_eq!(ended.run().unwrap().open_attempt, None);
        let mut attempts: u32 = 0;
        let mut lines = skein_lib::List::uncapped();
        for stored in h.stored.values() {
            if let Stored::Attempt(_) = stored {
                attempts = attempts.checked_add(1).unwrap();
            }
            if let Stored::Activity(crate::ActivityLine { line: crate::Line::Milestone { position }, .. }) = stored {
                lines.push(*position).unwrap();
            }
        }
        assert_eq!(attempts, 2);
        assert_eq!(lines.as_slice(), [1, ended.milestone]);
    }
}

#[test]
fn a_held_running_attempt_stays_open_until_its_was_moves() {
    let mut h = Harness::new();
    h.make([task(1, &[])].into());
    claim(&mut h, 1, 10);
    start(&mut h, 1, 11);
    let open = h.domain.task(1).unwrap().run().unwrap().open_attempt.clone();
    h.env.wall = Wall::from_nanos(12);
    assert_eq!(puts(&h.send(Event::HoldTask { task: 1, why: crate::Hold::Stopped })), 0);
    let held = h.domain.task(1).unwrap().clone();
    assert_eq!(held.run().unwrap().open_attempt, open);
    let Stored::Hold(first) = &h.stored[&Key::Hold { task: 1, position: held.hold }] else { panic!("hold") };
    assert_eq!(first.held.was, crate::Was::Active(Active::Running { attempt: 1 }));
    assert_eq!(first.at, Wall::from_nanos(12));
    h.route(1, crate::EscalationHolder::Person(9), 1);
    h.restart();
    assert_eq!(h.domain.task(1).unwrap().run().unwrap().open_attempt, open);
    end(&mut h, 1, 13, End::Parked);
    let current = h.domain.task(1).unwrap();
    assert!(current.hold > held.hold);
    assert_eq!(current.run().unwrap().open_attempt, None);
    let Stored::Hold(second) = &h.stored[&Key::Hold { task: 1, position: current.hold }] else { panic!("moved hold") };
    assert_eq!(second.held.was, crate::Was::Active(Active::Idle));
    assert_eq!(row(&h, 1).end, Some(EndKind::Parked));
    assert_eq!(row(&h, 1).ended, Some(Wall::from_nanos(13)));
}

#[test]
fn a_restored_attempt_without_its_open_record_closes_with_unknown_start_and_phases() {
    let mut h = Harness::new();
    h.make([task(1, &[])].into());
    claim(&mut h, 1, 10);
    start(&mut h, 1, 11);
    let Stored::Live(live) = h.stored.get_mut(&Key::Live(1)).unwrap() else { panic!("live") };
    live.run_mut().unwrap().open_attempt = None;
    h.restart();
    assert_eq!(
        h.domain.task(1).unwrap().run().unwrap().open_attempt,
        Some(crate::OpenAttempt {
            sources: None,
            guide_limit: 0,
            attempt: 1,
            claimed: None,
            started: None,
            from: 0,
            end: None
        })
    );
    end(&mut h, 1, 12, End::Parked);
    assert_eq!(
        row(&h, 1),
        &AttemptRow {
            sources: None,
            task: 1,
            attempt: 1,
            claimed: None,
            started: None,
            ended: Some(Wall::from_nanos(12)),
            end: Some(EndKind::Parked),
            phases: None
        }
    );
}

#[test]
fn opening_an_attempt_saves_its_prepared_sources() {
    const TASK: u64 = 1;
    const ATTEMPT: u64 = 7;
    const CHARTERS: u64 = 4;
    let mut h = Harness::new();
    h.domain.set_project_charters(1, CHARTERS);
    h.make([task(TASK, &[])].into());
    claim_with_sources(
        &mut h,
        ATTEMPT,
        10,
        Some(crate::ClaimSources {
            build: "test-build".into(),
            settings: 12,
            source: b"shop at abc".as_slice().into(),
            guide_limit: 2,
        }),
    );
    assert_eq!(
        row(&h, ATTEMPT).sources,
        Some(crate::RunSources {
            build: "test-build".into(),
            settings: 12,
            charters: CHARTERS,
            source: b"shop at abc".as_slice().into(),
            guides: None,
        })
    );
}

#[test]
fn timeline_first_start_is_accepted_once_not_claimed_or_retried() {
    use crate::{Message, MessageKind, Party, Word, timeline::TimelineKind};
    let mut h = Harness::new();
    h.make([task(1, &[])].into());
    let first = |h: &Harness| {
        let mut rows = skein_lib::List::with_capacity(2);
        for row in h.stored.values() {
            if let Stored::Timeline(fact) = row
                && fact.event.kind == TimelineKind::FirstStart
            {
                rows.push(fact.event.at.as_nanos()).unwrap();
            }
        }
        rows
    };
    claim(&mut h, 1, 10);
    start(&mut h, 2, 11);
    assert_eq!(first(&h).as_slice(), &[]);
    start(&mut h, 1, 12);
    start(&mut h, 1, 13);
    end(&mut h, 1, 15, End::Parked);
    h.send(Event::Message {
        reply_to: to(),
        project: 1,
        operation: Message {
            task: 1,
            word: Word {
                forced: false,
                number: 10,
                from: Party::Person(9),
                kind: MessageKind::Words,
                words: Box::from(&b"continue"[..]),
                at: h.env.wall,
                hits: 1,
                eligible: false,
                each: false,
                passed: None,
            },
        },
    });
    claim(&mut h, 2, 20);
    start(&mut h, 2, 21);
    assert_eq!(h.domain.task(1).unwrap().phase, Phase::Active(Active::Running { attempt: 2 }));
    assert_eq!(first(&h).as_slice(), &[12]);
    let mut heard = false;
    for row in h.stored.values() {
        if let Stored::Timeline(fact) = row
            && fact.event.kind == (TimelineKind::Words { sender: 9, snippet: Some(Box::from(&b"continue"[..])) })
        {
            heard = true;
        }
    }
    assert!(heard);
}

#[test]
fn a_parked_report_keeps_raised_lines_after_restore() {
    const RAISED: &[u8] = b"a\nb";
    let mut h = Harness::new();
    h.domain.set_kept_starts(Box::new([crate::KeptStart { connector: 1, code: 1 }]));
    let mut new = task(1, &[]);
    new.flags.ended_by = crate::EndedBy::Closer(crate::Closer { connector: 1, code: 1 });
    new.authority.delegation.kinds = Box::new([crate::AuthorityExecutor::Procedure(1)]);
    h.make([new].into());
    claim(&mut h, 1, 10);
    start(&mut h, 1, 11);
    let result = crate::TaskResult::Report { words: b"Done.".as_slice().into(), raised: RAISED.into() };
    end(&mut h, 1, 12, End::Finished { result: result.clone(), cancel_delegates: false });
    assert_eq!(h.domain.task(1).unwrap().parked_result(), Some(&result));
    h.restart();
    let parked = h.domain.task(1).unwrap().parked_result().expect("parked result restored");
    assert_eq!(parked.raised(), RAISED);
}

#[test]
fn a_cancel_keeps_raised_lines_in_its_partial_report() {
    const RAISED: &[u8] = b"a\nb";
    let mut h = Harness::new();
    h.make([task(1, &[])].into());
    claim(&mut h, 1, 10);
    start(&mut h, 1, 11);
    h.send(Event::Cancel {
        reply_to: to(),
        by: crate::Party::Person(9),
        operation: crate::Cancel { task: 1, reason: b"Stop".as_slice().into(), grace: None, message: None },
    });
    let result = crate::TaskResult::Report { words: b"Partial.".as_slice().into(), raised: RAISED.into() };
    end(&mut h, 1, 12, End::Finished { result, cancel_delegates: false });
    h.send(Event::EffectsSettled { task: 1 });
    h.send(Event::Settled { task: 1 });
    let Stored::Ended(row) = &h.stored[&Key::Ended(1)] else { panic!("ended task") };
    let Phase::Ended(crate::Ending::Cancelled { result: Some(partial), .. }) = &row.phase else {
        panic!("cancellation with a partial report: {:?}", row.phase);
    };
    assert_eq!(partial.raised(), RAISED);
}

/// What each attempt of a task wrote as its end, from the activity lines saved so far, in order.
fn ends(h: &Harness) -> Vec<(u64, EndKind, u64)> {
    let mut lines = alloc::collections::BTreeMap::new();
    for record in h.stored.values() {
        if let Stored::Activity(row) = record
            && row.task == 1
            && let crate::Line::RunEnded { attempt, end, spent, .. } = &row.line
        {
            lines.insert(*attempt, (end.clone(), *spent));
        }
    }
    let mut ordered = Vec::new();
    for (attempt, (end, spent)) in lines {
        ordered.push((attempt, end, spent));
    }
    ordered
}

#[test]
fn rechecks_at_no_spend_end_their_attempts_refused_and_the_work_still_ends_done() {
    for rechecks in [0_u64, 1, 3] {
        let mut h = Harness::new();
        h.make([task(1, &[])].into());
        for attempt in 1..=rechecks {
            claim(&mut h, attempt, attempt * 100);
            start(&mut h, attempt, attempt * 100 + 1);
            end(&mut h, attempt, attempt * 100 + 2, End::Recheck);
            let row = h.domain.task(1).unwrap();
            assert_eq!(row.phase, Phase::Active(Active::Due), "a recheck retries at once");
            assert_eq!(row.tries(), crate::Tries::NONE, "a recheck spends no try");
        }
        let last = rechecks + 1;
        claim(&mut h, last, last * 100);
        start(&mut h, last, last * 100 + 1);
        let result = crate::TaskResult::Report { raised: Box::new([]), words: b"finished".as_slice().into() };
        end(&mut h, last, last * 100 + 2, End::Finished { result, cancel_delegates: false });
        let ends = ends(&h);
        assert_eq!(ends.len(), usize::try_from(last).unwrap(), "every attempt has its one terminal");
        for (attempt, end, spent) in &ends {
            if *attempt == last {
                assert_eq!(*end, EndKind::Finished);
            } else {
                assert_eq!((end, spent), (&EndKind::Refused, &0), "no failure and no spent refusal");
            }
        }
    }
}

#[test]
fn a_refused_attempt_backs_off_without_a_try_or_a_charge() {
    let mut h = Harness::new();
    h.make([task(1, &[])].into());
    claim(&mut h, 1, 10);
    start(&mut h, 1, 11);
    end(&mut h, 1, 12, End::Refused);
    let row = h.domain.task(1).unwrap();
    let Phase::Active(Active::BackingOff { .. }) = row.phase else { panic!("a refusal backs off: {:?}", row.phase) };
    assert_eq!(row.tries(), crate::Tries::NONE);
    assert_eq!((row.run_spent(), row.numbers.spent), (0, 0));
    assert_eq!(ends(&h), [(1, EndKind::Refused, 0)]);
}

#[test]
fn a_report_past_its_word_bound_is_invalid_and_charges_nothing() {
    // `task` asks a report of at most 32 words.
    let (within, past) = ([b'x'; 32], [b'x'; 33]);
    for (words, invalid) in [(within.as_slice(), None), (past.as_slice(), Some(crate::InvalidResult::Words))] {
        let mut h = Harness::new();
        h.make([task(1, &[])].into());
        claim(&mut h, 1, 10);
        start(&mut h, 1, 11);
        let result = crate::TaskResult::Report { raised: Box::new([]), words: words.into() };
        end(&mut h, 1, 12, End::Finished { result, cancel_delegates: false });
        let row = h.domain.task(1).unwrap();
        assert_eq!((row.run_spent(), row.numbers.spent), (0, 0));
        match invalid {
            None => assert_eq!(ends(&h), [(1, EndKind::Finished, 0)]),
            Some(invalid_result) => {
                assert_eq!(row.tries(), crate::Tries { invalid: 1, ..crate::Tries::NONE });
                let Phase::Active(Active::BackingOff { .. }) = row.phase else { panic!("an invalid result retries") };
                let failed = EndKind::Failed {
                    class: crate::Class::Invalid,
                    invalid_result: Some(invalid_result),
                    unreadable: None,
                };
                assert_eq!(ends(&h), [(1, failed, 0)]);
            }
        }
    }
}
