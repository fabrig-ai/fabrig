//! A hosted run's way through the root: its start, its agent's end, its
//! answer's items, and the worker's stop.

use super::fixtures::{ATTEMPT, RUN, assignment, assignment_of, grant, items, parked, turn};
use super::harness::{Harness, answered, operated};
use crate::{Event, Request, agent, host};
use alloc::boxed::Box;
use jig_domain_link::{GrantTable, Phase};

/// The start smith's agent is sent, among `rows`.
fn sent_start(rows: &[Request]) -> &agent::Start {
    for row in rows {
        if let Request::Process(process) = row
            && let agent::process::Request::Send { message: agent::Down::Start { start, .. }, .. } = process.as_ref()
        {
            return start;
        }
    }
    panic!("smith's start is sent: {rows:?}")
}

#[test]
fn a_run_with_no_repository_starts_smith_with_no_workspace() {
    let mut h = Harness::new();
    let assign = Event::Assign { assignment: assignment(true, Box::new([])), items: Ok(items(&[])) };
    let rows = h.run(assign);
    let start = sent_start(&rows);
    assert_eq!((start.workspace, start.directories.len()), (None, 0));
}

#[test]
fn a_mode_only_attempt_keeps_its_mode_without_a_checkout_until_acknowledged() {
    let mut h = Harness::new();
    let mut required = assignment(true, Box::new([]));
    required.assignment.save = true;
    let mut mode = items(&[]);
    mode.confined = true;
    let rows = h.run(Event::Assign { assignment: required, items: Ok(mode) });
    assert_eq!((sent_start(&rows).workspace, sent_start(&rows).directories.len()), (None, 0));
    assert!(!operated(&rows), "mode alone does not prepare");
    h.say(agent::Up::Admitted);
    h.run(Event::Lost);
    h.run(Event::Ready);
    // Adoption and a repeated assignment cannot replace the held decision.
    let retry = Event::Assign { assignment: assignment(true, Box::new([])), items: Ok(items(&[])) };
    assert!(h.run(retry).is_empty());
    assert!(h.domain.confined.contains(&(RUN, ATTEMPT)));
    let gone = h.gone();
    assert!(!operated(&gone), "mode alone does not save");
    assert!(h.domain.confined.contains(&(RUN, ATTEMPT)));
    h.run(Event::Link(host::LinkDown::Acknowledge { run: RUN, attempt: ATTEMPT }));
    assert!(!h.domain.confined.contains(&(RUN, ATTEMPT)));
}

#[test]
fn only_the_llm_accounts_grants_reach_smith() {
    for (form, expected_form) in [
        (
            jig_domain_link::Form::Credential(jig_domain_link::Scheme::Bearer),
            agent::Form::Credential(agent::Scheme::Bearer),
        ),
        (jig_domain_link::Form::Credential(jig_domain_link::Scheme::Key), agent::Form::Credential(agent::Scheme::Key)),
        (
            jig_domain_link::Form::Program(jig_domain_link::SourceName::new(b"claude").unwrap()),
            agent::Form::Program(agent::SourceName::new(b"claude").unwrap()),
        ),
    ] {
        let mut h = Harness::new();
        let mut llm = grant(GrantTable::Accounts, 1);
        llm.form = form;
        let grants = Box::new([llm, grant(GrantTable::Application, 7)]);
        let assign = Event::Assign { assignment: assignment(true, grants), items: Ok(items(&[])) };
        let rows = h.run(assign);
        let expected =
            agent::Grant { account: llm.account, generation: llm.generation, valid: llm.valid, form: expected_form };
        assert_eq!(&*sent_start(&rows).grants, [expected]);
    }
}

#[test]
fn a_program_grant_renewal_reaches_smith_through_the_hub() {
    let mut h = Harness::new();
    let mut grant = grant(GrantTable::Name, 1);
    let rows = h.run(Event::Link(host::LinkDown::Assign { assignment: assignment(false, Box::new([grant])) }));
    let mut expected = agent::Grant {
        account: grant.account,
        generation: 1,
        valid: grant.valid,
        form: agent::Form::Program(agent::SourceName::new(b"alice").unwrap()),
    };
    assert_eq!(&*sent_start(&rows).grants, [expected]);
    h.say(agent::Up::Admitted);
    grant.generation = 2;
    let rows = h.run(Event::Link(host::LinkDown::Grant { run: RUN, attempt: ATTEMPT, grant }));
    let mut sent = None;
    for row in &rows {
        if let Request::Process(process) = row
            && let agent::process::Request::Send { message: agent::Down::Grant { grant }, .. } = process.as_ref()
        {
            assert!(sent.replace(*grant).is_none(), "one renewal");
        }
    }
    expected.generation = 2;
    assert_eq!(sent, Some(expected));
}

#[test]
fn an_agent_that_fails_before_its_run_is_admitted_ends_a_cancelled_start() {
    let mut h = Harness::new();
    h.run(Event::Link(host::LinkDown::Assign { assignment: assignment(false, Box::new([])) }));
    h.run(Event::Link(host::LinkDown::Cancel { run: RUN, attempt: ATTEMPT }));
    let rows = h.gone();
    let cancelled = host::Failure::Cancelled(host::Reason::Engine);
    let ending = host::Ending::Failed {
        failure: cancelled,
        detail: Box::new([]),
        work: host::Work { left: None, saved: None },
        model: None,
    };
    assert!(answered(&rows, &ending), "{rows:?}");
}

#[test]
fn an_agents_end_waits_behind_its_hand_outs() {
    let mut h = Harness::new();
    h.started();
    h.hold = true;
    h.say(parked(0));
    let rows = h.gone();
    let owner = h.owner.expect("a hosted run");
    let hosting = h.domain.host().hosting(owner).expect("a hosted run");
    assert_eq!(hosting.phase, Phase::Active, "{rows:?}");
    let ending = host::Ending::Parked { work: host::Work { left: None, saved: None } };
    assert!(answered(&h.release(), &ending));
}

#[test]
fn a_stopping_run_without_repositories_is_hosted_until_its_relay_settles() {
    for cancelled in [false, true] {
        let mut h = Harness::new();
        h.started();
        stopping_relay(&mut h, cancelled);
    }
}

#[test]
fn a_stopping_run_with_repositories_is_hosted_until_its_relay_settles() {
    for cancelled in [false, true] {
        let mut h = super::reds::prepared();
        stopping_relay(&mut h, cancelled);
    }
}

fn stopping_relay(h: &mut Harness, cancelled: bool) {
    use skein_lib::{Duration, List, Time, Token};

    h.run(Event::Ready);
    let rows = h.say(agent::Up::Call {
        call: Token::new(17),
        name: agent::CallName { activation: ATTEMPT.raw(), completion: 1, position: 0 },
        deadline: Time::ZERO.saturating_add(Duration::from_secs(30)),
        ask: agent::Ask::Host {
            tool: Box::from(b"inspect".as_slice()),
            effect: agent::Effect::Read,
            body: Box::from(b"{}".as_slice()),
        },
    });
    let mut call = None;
    for row in rows {
        if let Request::Link(host::LinkUp::Call { call: name, .. }) = row {
            assert!(call.replace(name).is_none(), "one relayed call");
        }
    }
    let call = call.expect("the host call was relayed to the engine");
    assert!(h.domain.host().is_relayed(RUN, ATTEMPT, &call));
    let mut stopped = List::uncapped();
    if cancelled {
        for row in h.run(Event::Link(host::LinkDown::Cancel { run: RUN, attempt: ATTEMPT })) {
            stopped.push(row).expect("stop requests");
        }
    }
    for row in h.gone() {
        stopped.push(row).expect("agent end requests");
    }
    let mut cancelling = false;
    for row in &stopped {
        cancelling |= *row == Request::CancelRelay { run: RUN, attempt: ATTEMPT, call: call.clone() };
        if let Request::Answer { .. } = row {
            panic!("the relay has not settled: {row:?}");
        }
    }
    assert!(cancelling, "the engine owes the relay's cancellation");
    assert!(h.domain.agents.is_empty(), "the agent's owner has gone");
    assert_eq!(h.domain.host().unanswered(), 1);
    let hosting = h.domain.hosting();
    assert_eq!(hosting.len(), h.domain.host().unanswered());
    let hosted = hosting.get(0).expect("the stopping attempt still has an owner");
    assert_eq!((hosted.run, hosted.attempt, hosted.phase), (RUN, ATTEMPT, Phase::Ending));

    let rows = h.run(Event::RelayCancelled { run: RUN, attempt: ATTEMPT, call });
    let mut answered = false;
    for row in &rows {
        if let Request::Answer { .. } = row {
            answered = true;
        }
    }
    assert!(answered, "{rows:?}");
    assert_eq!(h.domain.host().unanswered(), 0);
    assert!(h.domain.hosting().is_empty(), "a retained answer is not live work");
    h.run(Event::Link(host::LinkDown::Acknowledge { run: RUN, attempt: ATTEMPT }));
    assert_eq!(h.domain.host().hosted(), 0);
    assert!(h.domain.hosting().is_empty());
}

#[test]
fn a_worker_shutting_down_waits_for_the_engine_to_have_its_turns() {
    let mut h = Harness::new();
    h.started();
    h.say(agent::Up::Turn { turn: turn(1) });
    h.say(parked(1));
    h.gone();
    h.run(Event::Link(host::LinkDown::Acknowledge { run: RUN, attempt: ATTEMPT }));
    assert!(!h.run(Event::Shutdown { drain: true }).contains(&Request::Stop));
    let rows = h.run(Event::Link(host::LinkDown::TurnKept { run: RUN, attempt: ATTEMPT, turn: 1 }));
    assert!(rows.contains(&Request::Stop));
}

#[test]
fn assignments_the_hub_refuses_leave_room_for_one_in_the_same_iteration() {
    let mut h = Harness::new();
    for run in 1..=4 {
        let rows = h.unreclaimed(assignment_of(run, &[b"app"], 3));
        let [Request::Answer { answer, .. }] = &*rows else { panic!("one answer: {rows:?}") };
        assert_eq!(answer.ending, host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Messages)));
    }
    assert!(operated(&h.unreclaimed(assignment_of(5, &[b"app"], 0))), "the fifth is prepared");
}

#[test]
fn acknowledged_answers_free_their_workspace_items() {
    let mut h = Harness::new();
    h.env.limits.host.detail_bytes = 4096;
    let unprepared = host::Failure::Unprepared(host::Preparation::Transient);
    let ending = host::Ending::Failed {
        failure: unprepared,
        detail: b"store: Unreachable (workspace 0, repository 0 app, command none, operation 0 ms of 60000 ms, prepare 0 ms, queued 0 ms)".as_slice().into(),
        work: host::Work { left: None, saved: None },
        model: None,
    };
    for run in 1..=4 {
        assert!(answered(&h.run(assignment_of(run, &[b"app"], 0)), &ending), "run {run} is hosted, not refused");
        h.run(Event::Link(host::LinkDown::Acknowledge { run: skein_lib::Token::new(run), attempt: ATTEMPT }));
    }
}

#[test]
fn notices_keep_the_source_and_reset_and_do_not_replace_the_terminal() {
    use skein_lib::Duration;
    const SOURCE: u32 = 17;
    for notice in [
        agent::Up::Unauthorized { account: SOURCE, generation: 1 },
        agent::Up::Limited { account: SOURCE, reset: None },
        agent::Up::Limited { account: SOURCE, reset: Some(Duration::ZERO) },
        agent::Up::Limited { account: SOURCE, reset: Some(Duration::from_secs(9)) },
        agent::Up::Refused {
            account: SOURCE,
            code: b"quota".as_slice().into(),
            reason: b"provider refused".as_slice().into(),
        },
    ] {
        let expected = match &notice {
            agent::Up::Unauthorized { account, generation } => {
                host::LinkUp::Unauthorized { run: RUN, attempt: ATTEMPT, account: *account, generation: *generation }
            }
            agent::Up::Limited { account, reset } => {
                host::LinkUp::Limited { run: RUN, attempt: ATTEMPT, account: *account, reset: *reset }
            }
            agent::Up::Refused { account, code, reason } => host::LinkUp::AccountRefused {
                run: RUN,
                attempt: ATTEMPT,
                account: *account,
                code: code.clone(),
                reason: reason.clone(),
            },
            agent::Up::Admitted
            | agent::Up::MessageRefused { .. }
            | agent::Up::Call { .. }
            | agent::Up::Withdraw { .. }
            | agent::Up::Part { .. }
            | agent::Up::Turn { .. }
            | agent::Up::Fact { .. }
            | agent::Up::Prepared { .. }
            | agent::Up::Long { .. }
            | agent::Up::LongDone
            | agent::Up::Background { .. }
            | agent::Up::BackgroundEnded { .. }
            | agent::Up::Waiting { .. }
            | agent::Up::Signalled { .. }
            | agent::Up::Usage { .. }
            | agent::Up::Answer { .. } => unreachable!(),
        };
        let mut h = Harness::new();
        h.run(Event::Link(host::LinkDown::Assign {
            assignment: assignment(false, Box::new([grant(GrantTable::Accounts, SOURCE)])),
        }));
        h.say(agent::Up::Admitted);
        let again = match &notice {
            agent::Up::Unauthorized { account, generation } => {
                agent::Up::Unauthorized { account: *account, generation: *generation }
            }
            agent::Up::Limited { account, reset } => agent::Up::Limited { account: *account, reset: *reset },
            agent::Up::Refused { account, code, reason } => {
                agent::Up::Refused { account: *account, code: code.clone(), reason: reason.clone() }
            }
            agent::Up::Admitted
            | agent::Up::MessageRefused { .. }
            | agent::Up::Call { .. }
            | agent::Up::Withdraw { .. }
            | agent::Up::Part { .. }
            | agent::Up::Turn { .. }
            | agent::Up::Fact { .. }
            | agent::Up::Prepared { .. }
            | agent::Up::Long { .. }
            | agent::Up::LongDone
            | agent::Up::Background { .. }
            | agent::Up::BackgroundEnded { .. }
            | agent::Up::Waiting { .. }
            | agent::Up::Signalled { .. }
            | agent::Up::Usage { .. }
            | agent::Up::Answer { .. } => unreachable!(),
        };
        assert!(h.say(again).contains(&Request::Link(expected)), "{notice:?}");
        h.say(parked(0));
        let ended = h.gone();
        assert!(answered(&ended, &host::Ending::Parked { work: host::Work { left: None, saved: None } }));
        let stale = h.run(Event::Process(Box::new(agent::process::Event::Received {
            owner: h.agent.unwrap(),
            message: notice,
        })));
        no_notices(&stale);
        h.run(Event::Link(host::LinkDown::Acknowledge { run: RUN, attempt: ATTEMPT }));
    }
}

#[test]
fn a_terminal_authentication_failure_does_not_synthesize_an_account_notice() {
    let mut h = Harness::new();
    h.started();
    let rows = h.say(agent::Up::Answer {
        answer: agent::Answer {
            cut_short: Box::default(),
            parked_budget: None,
            read: None,
            turns: 0,
            spent: 0,
            result: agent::RunResult::Failed {
                failure: agent::RunFailure::Model(agent::ModelFault::Unauthorized { account: 17 }),
            },
        },
    });
    no_notices(&rows);
    let ended = h.gone();
    assert!(answered(
        &ended,
        &host::Ending::Failed {
            failure: host::Failure::Run(host::RunFailure::Model),
            detail: Box::default(),
            work: host::Work { left: None, saved: None },
            model: None
        }
    ));
    no_notices(&ended);
}

fn no_notices(rows: &[Request]) {
    for row in rows {
        let Request::Link(up) = row else { continue };
        match up {
            host::LinkUp::Unauthorized { .. }
            | host::LinkUp::Usage { .. }
            | host::LinkUp::Limited { .. }
            | host::LinkUp::AccountRefused { .. } => {
                panic!("unexpected notice: {up:?}")
            }
            host::LinkUp::ListRead { .. }
            // jig/docs/design/domain/hosts/hub.md, 7, Paused over the link.
            | host::LinkUp::Paused { .. }
            | host::LinkUp::UsageRead { .. }
            | host::LinkUp::Draining
            | host::LinkUp::Logins { .. }
            | host::LinkUp::SignedOut { .. }
            | host::LinkUp::Part { .. }
            | host::LinkUp::Output { .. }
                        | host::LinkUp::Turn { .. }
            | host::LinkUp::Call { .. }
            | host::LinkUp::Model { .. }
            | host::LinkUp::Piece { .. }
            | host::LinkUp::Background { .. }
            | host::LinkUp::Activity { .. }
            | host::LinkUp::JobAnswer { .. }
            | host::LinkUp::Ask { .. }
            | host::LinkUp::Guides { .. }
            | host::LinkUp::Answer { .. } => {}
        }
    }
}

#[test]
fn a_withdrawal_the_hub_knows_unsent_reaches_smith_distinct_from_withdrawn() {
    use skein_lib::{Duration, Time, Token};
    for (lost, expected) in [(true, agent::Reply::Unsent), (false, agent::Reply::Withdrawn)] {
        let mut h = Harness::new();
        h.run(Event::Ready);
        h.started();
        if lost {
            h.run(Event::Lost);
        }
        let call = Token::new(17);
        h.say(agent::Up::Call {
            call,
            name: agent::CallName { activation: ATTEMPT.raw(), completion: 1, position: 0 },
            deadline: Time::ZERO.saturating_add(Duration::from_secs(30)),
            ask: agent::Ask::Host {
                tool: Box::from(&b"inspect"[..]),
                effect: agent::Effect::Read,
                body: Box::from(&b"{}"[..]),
            },
        });
        let rows = h.say(agent::Up::Withdraw { call });
        let mut found = false;
        for row in &rows {
            if let Request::Process(process) = row
                && let agent::process::Request::Send { message: agent::Down::Answer { call: answered, reply }, .. } =
                    process.as_ref()
            {
                assert_eq!(*answered, call);
                assert_eq!(*reply, expected, "the hub's withdrawal classification reaches smith");
                found = true;
            }
        }
        assert!(found, "smith receives the terminal: {rows:?}");
    }
}

#[test]
fn earlier_host_answers_take_the_same_agents_reply_bound() {
    for error in [false, true] {
        for extra in [0, 1] {
            let mut h = Harness::new();
            let (owner, source) = h.decode(Box::new([]));
            let mut start = super::fixtures::start(RUN, &source);
            let bytes = h.env.limits.reply_bytes + extra;
            let mut body = skein_lib::List::with_capacity(bytes);
            for _ in 0..bytes {
                body.push(b'x').expect("room for each byte");
            }
            let body = body.into_boxed();
            start.answered = Box::new([agent::AnsweredCall {
                name: agent::CallName { activation: ATTEMPT.raw(), completion: 1, position: 0 },
                tool: Box::from(&b"recall"[..]),
                reply: agent::SavedReply::Host { error, body: body.clone() },
            }]);
            let rows = h.run(Event::Decoded { agent: owner, start: Ok(Box::new(start)), endpoints: Box::new([]) });
            let [call] = sent_start(&rows).answered.as_ref() else { panic!("one earlier answer") };
            assert_eq!(call.tool.as_ref(), b"recall");
            assert_eq!(call.name, agent::CallName { activation: ATTEMPT.raw(), completion: 1, position: 0 });
            let expected =
                if extra == 0 { agent::SavedReply::Host { error, body } } else { agent::SavedReply::TooLarge };
            assert_eq!(call.reply, expected);
        }
    }
}

#[test]
fn model_failure_detail_survives_answer_and_empty_reap() {
    for (delayed, cleanup) in [(false, &b""[..]), (true, &b""[..]), (false, &b"cleanup"[..]), (true, &b"cleanup"[..])] {
        let mut h = Harness::new();
        h.env.limits.host.detail_bytes = 128;
        h.started();
        h.hold = delayed;
        h.say(agent::Up::Answer {
            answer: agent::Answer {
                cut_short: Box::default(),
                parked_budget: None,
                read: None,
                turns: 0,
                spent: 0,
                result: agent::RunResult::Failed {
                    failure: agent::RunFailure::Model(agent::ModelFault::Program {
                        name: b"claude".as_slice().into(),
                        exit: Some(23),
                        detail: b"bad stream".as_slice().into(),
                    }),
                },
            },
        });
        let reaped = h.gone_with_detail(cleanup);
        let released = h.release();
        let rows = if delayed { &released } else { &reaped };
        let expected = if cleanup.is_empty() {
            &b"program claude exit 23: bad stream"[..]
        } else {
            &b"program claude exit 23: bad stream\ncleanup"[..]
        };
        assert!(
            answered(
                rows,
                &host::Ending::Failed {
                    failure: host::Failure::Run(host::RunFailure::Model),
                    detail: expected.into(),
                    work: host::Work { left: None, saved: None },
                    model: None,
                }
            ),
            "delayed={delayed}: {rows:?}"
        );
    }
}

#[test]
fn untooled_failure_detail_survives_answer_and_empty_reap() {
    for (delayed, cleanup) in [(false, &b""[..]), (true, &b""[..]), (false, &b"cleanup"[..]), (true, &b"cleanup"[..])] {
        let mut h = Harness::new();
        h.env.limits.host.detail_bytes = 128;
        h.started();
        h.hold = delayed;
        h.say(agent::Up::Answer {
            answer: agent::Answer {
                cut_short: Box::default(),
                parked_budget: None,
                read: None,
                turns: 0,
                spent: 0,
                result: agent::RunResult::Failed {
                    failure: agent::RunFailure::Model(agent::ModelFault::Untooled {
                        name: b"claude_code".as_slice().into(),
                        detail: b"smith: the program started without smith's tools".as_slice().into(),
                    }),
                },
            },
        });
        let reaped = h.gone_with_detail(cleanup);
        let released = h.release();
        let rows = if delayed { &released } else { &reaped };
        let expected = if cleanup.is_empty() {
            &b"program claude_code: smith: the program started without smith's tools"[..]
        } else {
            &b"program claude_code: smith: the program started without smith's tools\ncleanup"[..]
        };
        assert!(
            answered(
                rows,
                &host::Ending::Failed {
                    failure: host::Failure::Run(host::RunFailure::Untooled),
                    detail: expected.into(),
                    work: host::Work { left: None, saved: None },
                    model: None,
                }
            ),
            "delayed={delayed}: {rows:?}"
        );
    }
}

#[test]
fn refused_start_retains_cleanup_diagnostic() {
    for delayed in [false, true] {
        for (refusal, bound, expected) in [
            (
                agent::Refusal::Invalid(agent::RunInvalid::Llm),
                64,
                host::Refusal::Invalid(host::Invalid::Start {
                    cause: host::StartCause::Other,
                    why: b"invalid start\nsetup diagnostic tail".as_slice().into(),
                }),
            ),
            (
                agent::Refusal::Invalid(agent::RunInvalid::Llm),
                32,
                host::Refusal::Invalid(host::Invalid::Start {
                    cause: host::StartCause::Other,
                    why: b"invalid start\nup diagnostic tail".as_slice().into(),
                }),
            ),
            (
                agent::Refusal::Invalid(agent::RunInvalid::Ripgrep),
                128,
                host::Refusal::Invalid(host::Invalid::Start {
                    cause: host::StartCause::Other,
                    why: skein_lib::bytes::concat(&[agent::RunInvalid::RIPGREP_WORDS, b"\nsetup diagnostic tail"]),
                }),
            ),
            (agent::Refusal::Busy, 32, host::Refusal::Busy),
        ] {
            let mut h = Harness::new();
            h.env.limits.host.detail_bytes = bound;
            h.run(Event::Link(host::LinkDown::Assign { assignment: assignment(false, Box::new([])) }));
            h.hold = delayed;
            let before = h.say(start_refused(refusal));
            let reaped = h.gone_with_detail(b"setup diagnostic tail");
            let released = h.release();
            let mut answers = 0_u32;
            for row in before.iter().chain(reaped.iter()).chain(released.iter()) {
                if let Request::Answer { answer, .. } = row {
                    answers = answers.checked_add(1).expect("bounded story answers");
                    assert_eq!((answer.turns, answer.spent, answer.read), (0, 0, None));
                    assert_eq!(
                        answer.ending,
                        host::Ending::Refused(expected.clone()),
                        "delayed={delayed}, bound={bound}"
                    );
                }
            }
            assert_eq!(answers, 1, "one terminal answer");
            assert_eq!(terminal_answers(&before), 0, "cleanup must finish first");
            assert!(h.domain.agents.is_empty());
            assert!(h.domain.gone.is_empty());
        }
    }
}

#[test]
fn ripgrep_refusal_has_the_other_start_cause() {
    assert_eq!(crate::translate::start_cause(&agent::RunInvalid::Ripgrep), host::StartCause::Other);
}

#[test]
fn an_agent_smith_has_no_room_for_refuses_the_start_as_busy() {
    let mut h = Harness::new();
    let (owner, _) = h.decode(Box::new([]));
    // Smith refuses before Started, so this end has no bound agent or process to clean up.
    h.domain.agent_out.push(agent::Output::Parent(agent::parent::Request::Gone {
        client: owner,
        end: agent::End::Busy,
        detail: Box::new([]),
    }));
    let rows = h.run(Event::Ready);
    assert_eq!(terminal_answers(&rows), 1, "one terminal answer");
    for row in &rows {
        if let Request::Answer { answer, .. } = row {
            assert_eq!((answer.turns, answer.spent, answer.read), (0, 0, None));
            assert_eq!(answer.ending, host::Ending::Refused(host::Refusal::Busy));
        }
    }
    assert!(h.domain.agents.is_empty());
}

// The 121-byte task reason in domain/worker/agent-processes.md, section 1.
const NO_ROOM_REASON: &[u8] = b"the agent could not start: the user's locked-memory limit, ulimit -l, is full; raise memlock in /etc/security/limits.conf";
const SPAWN_DETAIL: &[u8] = b"agent opening stderr";

#[test]
fn no_room_translates_to_a_transient_start_with_remediation() {
    let owner = skein_lib::Token::new(73);
    assert_eq!(
        crate::translate::unstarted(owner, agent::End::NoRoom),
        Some(host::FromAgent::StartTransient { owner, why: NO_ROOM_REASON.into() })
    );
}

fn failed_opening(exit: Option<agent::Exit>) -> Box<[Request]> {
    let mut h = Harness::new();
    h.env.limits.host.detail_bytes = u32::try_from(NO_ROOM_REASON.len()).expect("fixed reason size");
    let (owner, start) = h.decode(Box::new([]));
    let rows = h.step(Event::Decoded {
        agent: owner,
        start: Ok(Box::new(super::fixtures::start(RUN, &start))),
        endpoints: Box::new([]),
    });
    for row in rows {
        if let Request::Process(process) = row
            && let agent::process::Request::Spawn { owner, .. } = *process
        {
            return h.run(Event::Process(Box::new(agent::process::Event::Unspawned {
                owner,
                exit,
                detail: SPAWN_DETAIL.into(),
            })));
        }
    }
    panic!("the assigned agent is asked to spawn")
}

#[test]
fn no_room_ends_through_the_hub_as_transient_preparation() {
    let rows = failed_opening(Some(agent::Exit::Code(agent::process::NO_ROOM_EXIT)));
    let ending = host::Ending::Failed {
        failure: host::Failure::Unprepared(host::Preparation::Transient),
        detail: NO_ROOM_REASON.into(),
        work: host::Work { left: None, saved: None },
        model: None,
    };
    assert!(answered(&rows, &ending), "{rows:?}");
}

#[test]
fn an_ordinary_spawn_failure_still_ends_as_agent_unstarted() {
    let rows = failed_opening(None);
    let ending = host::Ending::Failed {
        failure: host::Failure::Agent(host::AgentFailure::Unstarted),
        detail: SPAWN_DETAIL.into(),
        work: host::Work { left: None, saved: None },
        model: None,
    };
    assert!(answered(&rows, &ending), "{rows:?}");
}

/// A setup refusal before admission, with no model use.
fn refused_answer() -> agent::Up {
    start_refused(agent::Refusal::Invalid(agent::RunInvalid::Llm))
}

fn start_refused(refusal: agent::Refusal) -> agent::Up {
    agent::Up::Answer {
        answer: agent::Answer {
            cut_short: Box::default(),
            parked_budget: None,
            read: None,
            turns: 0,
            spent: 0,
            result: agent::RunResult::Refused { refusal },
        },
    }
}

/// Count terminal answers without treating progress as an answer.
fn terminal_answers(rows: &[Request]) -> u32 {
    let mut count = 0_u32;
    for row in rows {
        if let Request::Answer { .. } = row {
            count = count.checked_add(1).expect("bounded story answers");
        }
    }
    count
}

#[test]
fn cancellation_during_refused_start_cleanup_keeps_its_outcome() {
    for delayed in [false, true] {
        let mut h = Harness::new();
        h.run(Event::Link(host::LinkDown::Assign { assignment: assignment(false, Box::new([])) }));
        h.hold = delayed;
        let before = h.say(refused_answer());
        h.run(Event::Link(host::LinkDown::Cancel { run: RUN, attempt: ATTEMPT }));
        let reaped = h.gone_with_detail(b"setup diagnostic tail");
        let released = h.release();
        let expected = host::Ending::Failed {
            failure: host::Failure::Cancelled(host::Reason::Engine),
            detail: b"invalid start\nup diagnostic tail".as_slice().into(),
            work: host::Work { left: None, saved: None },
            model: None,
        };
        let rows = if delayed { &released } else { &reaped };
        assert!(answered(rows, &expected), "delayed={delayed}: {before:?} {rows:?}");
        assert_eq!(terminal_answers(&before), 0);
    }
}

#[test]
fn refusal_encoding_failure_keeps_cleanup_diagnostic() {
    for cleanup_first in [false, true] {
        let mut h = Harness::new();
        h.run(Event::Link(host::LinkDown::Assign { assignment: assignment(false, Box::new([])) }));
        h.hold = true;
        h.say(refused_answer());
        let Event::Encoded { owner, .. } = h.held.pop().expect("one result hand-out") else {
            panic!("the result went out for encoding");
        };
        if cleanup_first {
            let before = h.gone_with_detail(b"setup diagnostic tail");
            assert_eq!(terminal_answers(&before), 0);
        }
        let rows = h.run(Event::Encoded { owner, encoded: crate::Encoded::Undecodable });
        let rows = if cleanup_first {
            rows
        } else {
            assert_eq!(terminal_answers(&rows), 0);
            h.gone_with_detail(b"setup diagnostic tail")
        };
        assert_eq!(terminal_answers(&rows), 1);
        assert!(answered(
            &rows,
            &host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start {
                cause: host::StartCause::Other,
                why: b"refusal\nsetup diagnostic tail".as_slice().into(),
            }))
        ));
    }
}

#[test]
fn an_agents_signal_is_not_a_workers_cancel() {
    for from in [Some(42), None] {
        let mut h = Harness::new();
        h.run(Event::Assign { assignment: assignment(true, Box::new([])), items: Ok(items(&[])) });
        h.say(agent::Up::Admitted);
        let rows = h.say(agent::Up::Signalled { signal: agent::parent::Signal::Terminate, from });
        let mut notes = 0_u32;
        for row in rows {
            if let Request::AgentSignalled { run, attempt, signal, from: sender } = row {
                assert_eq!(run, RUN);
                assert_eq!(attempt, ATTEMPT);
                assert_eq!(signal, agent::parent::Signal::Terminate);
                assert_eq!(sender, from);
                notes = notes.checked_add(1).expect("one note");
            } else if let Request::Process(process) = row {
                let agent::process::Request::Read { .. } = process.as_ref() else {
                    panic!("a signal cannot cancel, close or signal the run")
                };
            } else {
                panic!("the agent signal has no hub effect")
            }
        }
        assert_eq!(notes, 1, "the signal becomes one worker note");
    }
}

#[test]
fn usage_notices_keep_the_owner_account_and_observation_and_map_the_state() {
    use jig_domain_link::{FactWindow, UsageWindow, WINDOW_LIMITED, WINDOW_OPEN, WINDOW_WARNED};
    use skein_lib::{Duration, Wall};
    for (state, number) in [
        (agent::UsageState::Open, WINDOW_OPEN),
        (agent::UsageState::Warned, WINDOW_WARNED),
        (agent::UsageState::Limited, WINDOW_LIMITED),
    ] {
        let mut h = Harness::new();
        h.started();
        let length = Some(Duration::from_secs(604_800));
        let resets = Some(Wall::from_nanos(1_000_000_000));
        crate::agents::up(
            &mut h.domain,
            &h.env,
            agent::parent::Request::Usage {
                client: h.owner.expect("started owner"),
                account: 17,
                window: agent::UsageWindow {
                    label: b"seven_day".as_slice().into(),
                    length,
                    used: Some(3450),
                    resets,
                    state,
                },
            },
            &mut h.out,
        );
        crate::route::hand_off(&mut h.domain, &h.env, &mut h.out);
        assert_eq!(
            h.out.pop(),
            Some(Request::Link(host::LinkUp::Usage {
                run: RUN,
                attempt: ATTEMPT,
                account: 17,
                window: UsageWindow {
                    label: b"seven_day".as_slice().into(),
                    window: FactWindow { length, used: Some(3450), resets, state: number }
                },
            }))
        );
        assert_eq!(h.out.pop(), None);
    }
}

pub(super) fn encoded_guides(rows: &[Request]) -> (skein_lib::Token, &[crate::wire::Guide]) {
    let mut found = None;
    for row in rows {
        if let Request::EncodeGuides { owner, guides } = row {
            assert!(found.replace((*owner, guides.as_ref())).is_none());
        }
    }
    found.expect("one guide report is offered to the codec")
}

pub(super) fn guide_and_answer(rows: &[Request]) -> (Option<usize>, usize) {
    let mut report = None;
    let mut answer = None;
    for (at, row) in rows.iter().enumerate() {
        if let Request::Link(host::LinkUp::Guides { run, attempt, .. }) = row {
            assert_eq!((*run, *attempt), (RUN, ATTEMPT));
            assert!(report.replace(at).is_none());
        }
        if let Request::Answer { run, attempt, .. } = row {
            assert_eq!((*run, *attempt), (RUN, ATTEMPT));
            assert!(answer.replace(at).is_none());
        }
    }
    (report, answer.expect("attempt answer"))
}

#[test]
fn a_workspace_free_attempt_reports_empty_only_if_prepared() {
    for prepared in [true, false] {
        let mut h = Harness::new();
        h.started();
        if prepared {
            let rows = h.say(agent::Up::Prepared { guides: Box::new([]) });
            let (owner, guides) = encoded_guides(&rows);
            assert_eq!(guides, []);
            h.run(Event::EncodedGuides { owner, bytes: Box::new([0; 4]) });
        }
        h.say(parked(0));
        let rows = h.gone();
        let (report, answer) = guide_and_answer(&rows);
        assert_eq!(report, if prepared { Some(answer - 1) } else { None });
    }
}
