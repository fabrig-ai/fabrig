//! Task-held proposals and escalations (jig/docs/design/domain/tasks/proposals.md, 7).
use jig_domain_contract::ops::Op;
use jig_domain_core::{CallPart, test_access::start_messages};
use jig_domain_tasks as tasks;
use jig_protocol_tools::{Decoded, decode, render};
use jig_tasks_world::{LIMITS, PERSON_PARTY, Reply, World, task};
use skein_lib::{Duration, Wall};

const PARENT: u64 = 1;
const HOLDER: u64 = 2;
const SOURCE: u64 = 12;
const MEMBER: u64 = 13;
const WATCHED: u64 = 14;
const OFFER: u64 = 1;
const PASSED_OFFER: u64 = 5;
const RESULT: u64 = 10;
const FIRST: u64 = 1;
const ATTEMPT: u64 = 2;
const RETRY: u64 = 3;
const TURN: u32 = 1;
const PACE: Duration = tasks::HOLDING_PACE;
const STALL: Duration = Duration::from_secs(4 * 60 * 60);
const TICK: Duration = Duration::from_nanos(1);
const WORDS: &[u8] = b"after the review";
const MET: &[u8] = b"Your deferral of proposal 1 of task 12 is met: task 14 has ended. You deferred it because after the review. Decide it, or defer it again.";
const TOOL_LIMITS: jig_protocol_tools::Limits =
    jig_protocol_tools::Limits { input_bytes: 4096, words: 256, batch: 1, depth: 8 };

#[derive(Clone, Copy)]
struct Decision {
    reasons: tasks::Reasons,
    subject: &'static [u8],
    reminder: &'static [u8],
    install: fn(&mut World),
    state: fn(&World) -> Option<&tasks::HoldingState>,
}
const PROPOSAL: Decision = Decision {
    reasons: tasks::Reasons::PROPOSAL,
    subject: b"proposal 1 of task 12",
    reminder: b"You heard proposal 1 of task 12 and left it: decide it, or defer it naming what you wait for.",
    install: propose,
    state: proposal_state,
};
const ESCALATION: Decision = Decision {
    reasons: tasks::Reasons::ESCALATION,
    subject: b"escalation of task 12",
    reminder: b"You heard escalation of task 12 and left it: decide it, or defer it naming what you wait for.",
    install: escalate,
    state: escalation_state,
};
const DECISIONS: [Decision; 2] = [PROPOSAL, ESCALATION];

fn propose(world: &mut World) {
    let mut member = task(MEMBER, &[]);
    member.funder = tasks::Funder::Task(SOURCE);
    let reply_to = world.to();
    world.send(tasks::Event::Propose {
        reply_to,
        proposal: tasks::Proposal {
            number: OFFER,
            proposer: SOURCE,
            project: 1,
            action: tasks::ProposalAction::Batch(Box::new([member])),
            reason: b"need one delegate".as_slice().into(),
            as_holder: false,
            state: tasks::ProposalState::Pending {
                holder: tasks::ProposalHolder::Task(HOLDER),
                since: world.env.wall,
                holding: None,
            },
        },
    });
}

fn escalate(world: &mut World) {
    world.send(tasks::Event::HoldTask { task: SOURCE, why: tasks::Hold::Stopped });
    let revision = world.record(SOURCE).revisions.hold;
    world.send(tasks::Event::RoutedEscalation {
        task: SOURCE,
        revision,
        holder: tasks::EscalationHolder::Task(HOLDER),
        entry: OFFER,
    });
}

fn proposal_state(world: &World) -> Option<&tasks::HoldingState> {
    let tasks::ProposalState::Pending { holding, .. } = &world.record(SOURCE).proposal.as_ref()?.state else {
        return None;
    };
    holding.as_deref()
}

fn escalation_state(world: &World) -> Option<&tasks::HoldingState> {
    let tasks::Escalation::Waiting { holding, .. } = &world.record(SOURCE).escalation else { return None };
    holding.as_deref()
}

fn assigned(decision: Decision) -> World {
    let limits = tasks::Limits { proposal_stall: STALL, escalation_stall: STALL, ..LIMITS };
    let mut world = World::new(8151, limits);
    assert_eq!(world.make(PERSON_PARTY, vec![task(PARENT, &[])]), Reply::Made(vec![PARENT]));
    let mut holder = task(HOLDER, &[]);
    holder.wake.news = tasks::WakeRule::Never;
    holder.wake.results = tasks::ResultsWake::Never;
    assert_eq!(world.make(tasks::Party::Task(PARENT), vec![holder]), Reply::Made(vec![HOLDER]));
    assert_eq!(world.make(tasks::Party::Task(HOLDER), vec![task(SOURCE, &[])]), Reply::Made(vec![SOURCE]));
    world.claim(HOLDER, FIRST);
    world.terminal(HOLDER, tasks::End::Parked);
    (decision.install)(&mut world);
    world
}

fn page(world: &World) -> Box<[tasks::Word]> {
    start_messages(world.run_context(HOLDER).inbox, world.env.limits.run_inbox, tasks::Reasons::EMPTY)
}

fn fence(world: &mut World, outstanding: &[u64]) {
    let attempt = world.runs[&HOLDER];
    let read = outstanding.last().copied();
    let reply_to = world.to();
    world.stage(tasks::Event::Turn {
        reply_to,
        task: HOLDER,
        attempt,
        turn: TURN,
        read,
        offered: read,
        refused: Box::new([]),
        outstanding: outstanding.into(),
        holding_offers: Box::new([]),
        cumulative: 0,
    });
    assert!(
        world
            .staged_requests()
            .iter()
            .any(|request| matches!(request, tasks::Request::TurnAcknowledged { accepted: tasks::Accepted::New, .. }))
    );
    commit(world);
}

fn heard(decision: Decision) -> World {
    let mut world = assigned(decision);
    world.claim(HOLDER, ATTEMPT);
    world.elapse(TICK);
    fence(&mut world, &[OFFER]);
    world
}

fn reminders(world: &World) -> Vec<tasks::Word> {
    page(world).into_vec().into_iter().filter(|word| word.kind == tasks::MessageKind::HoldingReminder).collect()
}

fn commit(world: &mut World) {
    world.durable();
    world.deliver();
}

fn plus(at: Wall, span: Duration) -> Wall {
    Wall::from_nanos(at.as_nanos() + span.as_nanos())
}

fn stage_task_defer(world: &mut World, subject: &[u8]) {
    let subject = std::str::from_utf8(subject).expect("UTF-8 subject");
    let input =
        format!(r#"{{"form":"defer","holding":"{subject}","words":"after the review","until":{{"task":{WATCHED}}}}}"#);
    let Decoded::Act(Op::DeferHolding { subject, until, words }) = decode(b"message", input.as_bytes(), &TOOL_LIMITS)
    else {
        panic!("a subject deferral");
    };
    stage_defer(world, &subject, until, &words);
}

fn stage_defer(world: &mut World, subject: &[u8], until: tasks::DeferUntil, words: &[u8]) {
    let reply_to = world.to();
    world.stage(tasks::Event::DeferSubject {
        reply_to,
        task: HOLDER,
        subject: subject.into(),
        attempt: u32::try_from(ATTEMPT).expect("test attempt"),
        until,
        words: words.into(),
        message: OFFER,
    });
}

fn add_watch_target(world: &mut World) {
    assert_eq!(world.make(tasks::Party::Task(HOLDER), vec![task(WATCHED, &[])]), Reply::Made(vec![WATCHED]));
}

fn defer_later(world: &mut World, subject: &[u8]) {
    add_watch_target(world);
    stage_task_defer(world, subject);
    commit(world);
}

fn deferred(decision: Decision) -> World {
    let mut world = heard(decision);
    defer_later(&mut world, decision.subject);
    world
}

fn condition(world: &World, decision: Decision) -> u64 {
    (decision.state)(world)
        .and_then(|state| state.deferral.as_ref())
        .and_then(|deferral| deferral.condition)
        .expect("deferred with a timer")
}

#[test]
fn a_decision_entry_is_heard_at_the_fence() {
    for decision in DECISIONS {
        let world = heard(decision);
        assert_eq!(
            (decision.state)(&world).and_then(|state| state.heard),
            Some(tasks::Heard { attempt: 2, at: world.env.wall })
        );
    }
}

fn retry(world: &mut World, decision: Decision) {
    assert_eq!((decision.state)(world), None);
    assert_eq!(page(world).iter().map(|word| word.number).collect::<Vec<_>>(), [OFFER]);
    assert!(world.contexts[&HOLDER].reasons.meets(decision.reasons));
    assert_eq!(world.record(HOLDER).phase, tasks::Phase::Active(tasks::Active::Due));
    world.claim(HOLDER, RETRY);
    fence(world, &[OFFER]);
    assert_eq!(
        (decision.state)(world).and_then(|state| state.heard),
        Some(tasks::Heard { attempt: 3, at: world.env.wall })
    );
}

#[test]
fn an_unheard_decision_wakes_after_a_covering_park() {
    for decision in DECISIONS {
        let mut world = assigned(decision);
        let offers = page(&world);
        world.claim(HOLDER, ATTEMPT);
        world.terminal(HOLDER, tasks::End::Parked);
        assert_eq!(offers.iter().map(|word| word.number).collect::<Vec<_>>(), [OFFER]);
        retry(&mut world, decision);
    }
}

#[test]
fn a_lost_attempt_reoffers_an_unheard_decision() {
    for decision in DECISIONS {
        let mut world = assigned(decision);
        world.claim(HOLDER, ATTEMPT);
        world.terminal(HOLDER, tasks::End::Failed(tasks::Class::Lost));
        world.advance();
        retry(&mut world, decision);
    }
}

#[test]
fn an_owed_decision_gets_one_reminder_at_park() {
    for decision in DECISIONS {
        let mut world = heard(decision);
        let tries = world.record(HOLDER).tries();
        world.terminal(HOLDER, tasks::End::Parked);
        let entries = reminders(&world);
        let [reminder] = entries.as_slice() else { panic!("one reminder at park: {entries:?}") };
        assert_eq!((reminder.words.as_ref(), reminder.from), (decision.reminder, tasks::Party::Task(SOURCE)));
        assert_eq!(world.record(HOLDER).tries(), tries);
    }
}

#[test]
fn a_taken_reminder_sets_the_next_pace_even_after_restart() {
    for decision in DECISIONS {
        let mut world = heard(decision);
        world.terminal(HOLDER, tasks::End::Parked);
        let reminder = reminders(&world).first().expect("park reminder").number;
        world.claim(HOLDER, RETRY);
        world.elapse(TICK);
        fence(&mut world, &[OFFER, reminder]);
        let saved = (decision.state)(&world).cloned();
        world.terminal(HOLDER, tasks::End::Parked);
        world.restart();
        assert_eq!((decision.state)(&world), saved.as_ref());
        for _ in 0..2 {
            world.elapse(Duration::from_nanos(PACE.as_nanos() - TICK.as_nanos()));
            assert_eq!(reminders(&world).as_slice(), []);
            world.elapse(TICK);
            let entries = reminders(&world);
            let [reminder] = entries.as_slice() else { panic!("one paced reminder: {entries:?}") };
            assert_eq!(reminder.words.as_ref(), decision.reminder);
            world.claim_fresh(HOLDER);
            fence(&mut world, &[OFFER, reminder.number]);
            world.terminal(HOLDER, tasks::End::Parked);
        }
    }
}

#[test]
fn a_named_deferral_replaces_reminders_with_a_met_entry() {
    let mut world = heard(PROPOSAL);
    add_watch_target(&mut world);
    stage_task_defer(&mut world, PROPOSAL.subject);
    let answer = world
        .staged_requests()
        .iter()
        .find_map(|request| {
            if let tasks::Request::Deferred { message, subject, .. } = request {
                Some(CallPart::Sent { message: *message, subject: subject.clone(), deferred: false, passed: None })
            } else {
                None
            }
        })
        .expect("deferred reply");
    assert_eq!(render(&answer).text.as_ref(), b"proposal 1 of task 12 deferred");
    commit(&mut world);
    let stored = proposal_state(&world).cloned();
    world.terminal(HOLDER, tasks::End::Parked);
    world.restart();
    assert_eq!(proposal_state(&world), stored.as_ref());
    world.elapse(PACE);
    assert_eq!(world.record(HOLDER).phase, tasks::Phase::Active(tasks::Active::Idle));
    world.finish_task(WATCHED);
    let entries = page(&world);
    let met = entries
        .iter()
        .find(|word| word.kind == tasks::MessageKind::HoldingMet)
        .expect("delegate result meets deferral");
    assert_eq!((met.words.as_ref(), met.from), (MET, tasks::Party::Task(SOURCE)));
    assert_eq!(reminders(&world).as_slice(), []);
}

#[test]
fn a_decision_deferral_refuses_an_instant_on_either_side_of_stall() {
    for decision in DECISIONS {
        let mut world = heard(decision);
        let stall = plus(Wall::from_nanos(world.env.wall.as_nanos() - TICK.as_nanos()), STALL);
        let before = (decision.state)(&world).cloned();
        for at in [world.env.wall, plus(world.env.wall, PACE), stall, plus(stall, TICK)] {
            stage_defer(&mut world, decision.subject, tasks::DeferUntil::At { at }, WORDS);
            let problem = world
                .staged_requests()
                .iter()
                .find_map(
                    |request| if let tasks::Request::Refused { problem, .. } = request { Some(problem) } else { None },
                )
                .expect("instant refusal");
            assert_eq!(problem.deferral_check(), Some(tasks::DeferralRefusal::AtNotAllowed));
            assert_eq!(
                render(&CallPart::MessageRefused(problem.clone())).text.as_ref(),
                b"Refused: until at: a deferral waits for an answer or a task's end, never a time"
            );
            commit(&mut world);
            assert_eq!((decision.state)(&world), before.as_ref());
            assert!(world.record(HOLDER).subscriptions.is_empty());
        }
    }
}

fn lose_condition(world: &mut World, decision: Decision) {
    let subscription = condition(world, decision);
    let reply_to = world.to();
    world.send(tasks::Event::Unsubscribe { reply_to, task: HOLDER, subscription });
}

#[test]
fn a_dead_decision_deferral_reminds_the_live_holder_at_once() {
    for decision in DECISIONS {
        let mut world = deferred(decision);
        lose_condition(&mut world, decision);
        let entries = reminders(&world);
        let [reminder] = entries.as_slice() else { panic!("one reminder at loss: {entries:?}") };
        assert_eq!(reminder.words.as_ref(), decision.reminder);
    }
}

fn keep_result(world: &mut World) {
    world.send(tasks::Event::DelegateResult {
        task: HOLDER,
        wake: true,
        word: tasks::Word {
            forced: false,
            number: RESULT,
            from: tasks::Party::Task(MEMBER),
            kind: tasks::MessageKind::Result(tasks::ResultKind::Report { raised: Box::new([]) }),
            words: b"review complete".as_slice().into(),
            at: world.env.wall,
            hits: 1,
            eligible: false,
            each: false,
            passed: None,
        },
    });
}

fn parked_deferred_escalation() -> World {
    let mut world = deferred(ESCALATION);
    assert_eq!(world.make(tasks::Party::Task(HOLDER), vec![task(MEMBER, &[])]), Reply::Made(vec![MEMBER]));
    world.terminal(HOLDER, tasks::End::Parked);
    world
}

#[test]
fn a_deferred_escalation_leaves_messages_to_the_wake_policy() {
    let mut world = parked_deferred_escalation();
    keep_result(&mut world);
    assert_eq!(world.record(HOLDER).phase, tasks::Phase::Active(tasks::Active::Idle));
}

#[test]
fn a_met_or_dead_escalation_restores_message_wakes() {
    let endings: [fn(&mut World); 2] = [|world| world.finish_task(WATCHED), |world| lose_condition(world, ESCALATION)];
    for end_condition in endings {
        let mut world = parked_deferred_escalation();
        end_condition(&mut world);
        keep_result(&mut world);
        assert!(world.run_context(HOLDER).reasons.meets(tasks::Reasons::RESULT));
    }
}

fn stalled(request: &tasks::Request) -> bool {
    matches!(
        request,
        tasks::Request::ProposalStalled { proposer: SOURCE, proposal: OFFER, .. }
            | tasks::Request::EscalationStalled { task: SOURCE, .. }
    )
}

#[test]
fn a_stall_beats_a_met_entry_and_starts_a_fresh_assignment() {
    for (decision, entry) in [(PROPOSAL, OFFER), (ESCALATION, PASSED_OFFER)] {
        let mut world = deferred(decision);
        let subscription = condition(&world, decision);
        let revision = world.record(SOURCE).revisions.hold;
        world.claim_task(WATCHED);
        world.finish(WATCHED);
        world.settle_effects(WATCHED);
        let to_stall = Duration::from_nanos(STALL.as_nanos() - TICK.as_nanos());
        world.env.now = world.env.now.saturating_add(to_stall);
        world.env.wall = plus(world.env.wall, to_stall);
        // Take the watched result first at equality, without firing its stall alarm.
        assert!(world.closing.remove(&WATCHED));
        world.observe(jig_tasks_world::referee::Seen::Settled { task: WATCHED });
        world.stage(tasks::Event::Settled { task: WATCHED });
        assert!(world.staged_requests().iter().any(stalled));
        assert!(page(&world).iter().all(|word| word.kind != tasks::MessageKind::HoldingMet));
        commit(&mut world);
        if decision.reasons == tasks::Reasons::PROPOSAL {
            let revision = world.record(SOURCE).revision;
            world.send(tasks::Event::StalledProposal {
                proposer: SOURCE,
                proposal: OFFER,
                revision,
                from: tasks::ProposalHolder::Task(HOLDER),
                holder: tasks::ProposalHolder::Task(PARENT),
            });
        } else {
            world.send(tasks::Event::RoutedEscalation {
                task: SOURCE,
                revision,
                holder: tasks::EscalationHolder::Task(PARENT),
                entry,
            });
        }
        assert_eq!((decision.state)(&world), None);
        assert!(world.run_context(PARENT).inbox.iter().any(|word| word.number == entry));
        assert!(world.record(HOLDER).subscriptions.iter().all(|sub| sub.number != subscription));
    }
}

#[test]
fn a_park_at_stall_passes_up_instead_of_reminding() {
    for decision in DECISIONS {
        let mut world = heard(decision);
        world.env.wall = plus(Wall::from_nanos(world.env.wall.as_nanos() - TICK.as_nanos()), STALL);
        let reply_to = world.to();
        world.stage(tasks::Event::Activation {
            reads_project: false,
            reply_to,
            task: HOLDER,
            attempt: ATTEMPT,
            end: tasks::End::Parked,
            saved: None,
            cause: tasks::Cause::Unpriced,
            stopped: tasks::RunStop::empty(),
        });
        assert!(world.staged_requests().iter().any(stalled));
        commit(&mut world);
        assert_eq!(reminders(&world).as_slice(), []);
    }
}

#[test]
fn a_settled_proposal_does_not_reopen_on_a_late_fence() {
    for decision in [tasks::ProposalDecision::Accept, tasks::ProposalDecision::Reject { reason: WORDS.into() }] {
        let mut world = assigned(PROPOSAL);
        world.claim(HOLDER, ATTEMPT);
        defer_later(&mut world, PROPOSAL.subject);
        let reply_to = world.to();
        world.send(tasks::Event::DecideProposal {
            reply_to,
            proposer: SOURCE,
            proposal: OFFER,
            message: Some(PASSED_OFFER),
            by: tasks::Party::Task(HOLDER),
            decision,
        });
        fence(&mut world, &[OFFER]);
        assert!(world.record(SOURCE).proposal.is_none());
        assert_eq!(world.record(HOLDER).subscriptions.as_ref(), []);
        assert_eq!(page(&world).as_ref(), []);
    }
}

#[test]
fn withdrawing_a_proposal_disarms_the_holders_condition() {
    let mut world = deferred(PROPOSAL);
    let reply_to = world.to();
    world.send(tasks::Event::WithdrawProposal { reply_to, proposer: SOURCE, proposal: OFFER });
    assert!(world.record(SOURCE).proposal.is_none());
    assert_eq!(world.record(HOLDER).subscriptions.as_ref(), []);
    assert_eq!(page(&world).as_ref(), []);
}

#[test]
fn releasing_the_hold_disarms_the_escalations_condition() {
    let mut world = deferred(ESCALATION);
    let reply_to = world.to();
    let revision = world.record(SOURCE).revisions.hold;
    world.send(tasks::Event::DecideEscalation {
        reply_to,
        task: SOURCE,
        revision,
        by: tasks::EscalationDecider::Task(HOLDER),
        entry: None,
        decision: tasks::EscalationDecision::Release,
    });
    assert_eq!(world.record(SOURCE).escalation, tasks::Escalation::Unheld { revision });
    assert_eq!(world.record(HOLDER).subscriptions.as_ref(), []);
    assert_eq!(page(&world).as_ref(), []);
}

#[test]
fn ending_the_holder_retires_its_decision_conditions() {
    for decision in DECISIONS {
        let mut world = deferred(decision);
        let reply_to = world.to();
        world.send(tasks::Event::Cancel {
            reply_to,
            by: tasks::Party::Task(PARENT),
            operation: tasks::Cancel { task: HOLDER, reason: WORDS.into(), grace: None, message: None },
        });
        if world.runs.contains_key(&HOLDER) {
            world.terminal(HOLDER, tasks::End::Parked);
        }
        world.settle(SOURCE);
        world.settle(WATCHED);
        world.settle(HOLDER);
        let Some(tasks::Stored::Ended(row)) = world.records.get(&tasks::Key::Ended(HOLDER)) else {
            panic!("ended holder")
        };
        assert_eq!(row.subscriptions.as_ref(), []);
        assert!(!world.records.contains_key(&tasks::Key::Live(SOURCE)));
    }
}

#[test]
fn the_tasks_codec_keeps_the_decision_holding() {
    use jig_protocol_store_records::codec::tasks::{decode_live, encode, limits};
    for decision in DECISIONS {
        let world = deferred(decision);
        let row = world.record(SOURCE);
        let hot = tasks::Stored::Live(Box::new(row.clone()));
        let cold = tasks::Stored::LiveCold {
            number: SOURCE,
            spec: Box::new(row.spec.clone()),
            contract: row.contract.clone(),
            authority: row.authority.clone(),
            instructions: row.instructions().map(Box::from),
        };
        let limits = limits(&world.env.limits).expect("tasks codec limits");
        let hot_bytes = encode(&hot, &limits, &[]).expect("encode live hot");
        let cold_bytes = encode(&cold, &limits, &[]).expect("encode live cold");
        let tasks::Stored::Live(loaded) = decode_live(&hot_bytes, &cold_bytes, &limits, &[]).expect("decode live task")
        else {
            panic!("a live task");
        };
        assert_eq!((loaded.proposal, loaded.escalation), (row.proposal.clone(), row.escalation.clone()));
    }
}

#[test]
fn old_decision_rows_read_with_unheard_holdings() {
    use jig_protocol_store_tasks::{SCHEMA, tasks_v13 as wire};
    use skein_codec::layout::{Plan, Workspace};
    use wire::Record;

    // The added holding is the tail of each record: a None encodes one tag.
    const ABSENT_TAG: usize = 1;
    let mut previous = SCHEMA.to_owned();
    for record in ["record PendingProposal ", "record WaitingEscalation "] {
        let line = SCHEMA.lines().find(|line| line.starts_with(record)).expect("decision record");
        let old = line.replace(" droppable holding: option HoldingState = none }", " }");
        previous = previous.replace(line, &old);
    }
    let previous = skein_codec::schema::parse(previous.as_bytes()).expect("previous tasks schema");
    let current = skein_codec::schema::parse(SCHEMA.as_bytes()).expect("tasks schema with holdings");
    let proposal = wire::PendingProposal {
        holder: wire::ProposalHolder::Task(wire::Task { task: HOLDER }),
        since: Wall::EPOCH.as_nanos(),
        holding: None,
    };
    let escalation = wire::WaitingEscalation {
        revision: FIRST,
        holder: wire::EscalationHolder::Task(wire::EscalationTask { task: HOLDER }),
        entry: OFFER,
        since: Wall::EPOCH.as_nanos(),
        holding: None,
    };
    for (name, expected) in [
        (b"PendingProposal".as_slice(), proposal.encode(&wire::CEILINGS).expect("proposal encoding")),
        (b"WaitingEscalation".as_slice(), escalation.encode(&wire::CEILINGS).expect("escalation encoding")),
    ] {
        let plan = Plan::derive(
            &previous,
            previous.root(name, None).expect("old record"),
            &[],
            &current,
            current.root(name, None).expect("new record"),
            &[],
        )
        .expect("holding defaults without a written converter");
        let mut scratch = Workspace::new();
        assert!(scratch.fit(&plan));
        let mut converted = skein_lib::Buffer::with_capacity(u32::try_from(expected.len()).expect("record fits"));
        let old = &expected[..expected.len() - ABSENT_TAG];
        plan.convert(old, &mut converted, &mut scratch).expect("convert old decision");
        assert_eq!(converted.as_slice(), expected.as_ref());
    }
}
