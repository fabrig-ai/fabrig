//! A decision can commit before the turn carrying its entry's first read fence.
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::wildcard_enum_match_arm,
    reason = "unit tests build fixtures and inspect selected child events"
)]
use super::revisions::{Harness, amendment, task, to};
use crate::{
    Accepted, EscalationDecision, EscalationHolder, EscalationOutcome, Event, Funder, Hold, Party, Proposal,
    ProposalAction, ProposalDecision, ProposalHolder, ProposalOutcome, ProposalState, Refusal, Request,
};

const HOLDER: u64 = 1;
const CHILD: u64 = 2;
const REQUESTER: u64 = 9;
const ENTRY: u64 = 100;
const NEXT_ENTRY: u64 = 101;
const ATTEMPT: u64 = 1;
const FIRST_TURN: u32 = 1;
const READING_TURN: u32 = 2;
// The holder's fixture budget is 100; leave room for its run and its delegate.
const CHILD_BUDGET: u64 = 20;
const RUN_BUDGET: u64 = 10;
const TURN_SPEND: u64 = 1;

fn running_holder() -> Harness {
    let mut h = Harness::new();
    h.make([task(HOLDER, &[])].into());
    let mut child = task(CHILD, &[]);
    child.funder = Funder::Task(HOLDER);
    child.numbers.budget = CHILD_BUDGET;
    child.authority.budget.spend = CHILD_BUDGET;
    h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(HOLDER),
        batch: Box::new([child]),
    });
    h.send(Event::Prepare { reply_to: to(), task: HOLDER });
    h.send(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: crate::Reasons::ALL,
        reasons: crate::Reasons::FIRST,
        account: None,
        reply_to: to(),
        task: HOLDER,
        attempt: ATTEMPT,
        resumed: false,
        budget: RUN_BUDGET,
        writes: Box::new([]),
    });
    h.send(Event::Started { task: HOLDER, attempt: ATTEMPT });
    let _first_turn = turn(&mut h, FIRST_TURN, None, 0, &[], &[]);
    h
}

fn turn(
    h: &mut Harness,
    number: u32,
    read: Option<u64>,
    cumulative: u64,
    offers: &[crate::Word],
    refused: &[u64],
) -> Result<Accepted, Refusal> {
    let out = h.send(Event::Turn {
        reply_to: to(),
        task: HOLDER,
        attempt: ATTEMPT,
        turn: number,
        read,
        refused: refused.into(),
        offered: offers.last().map(|word| word.number),
        outstanding: offers.iter().map(|word| word.number).collect(),
        holding_offers: Box::new([]),
        cumulative,
    });
    out.iter()
        .find_map(|request| match request {
            Request::TurnAcknowledged { accepted, .. } => Some(Ok(*accepted)),
            Request::Refused { problem, .. } => Some(Err(problem.why)),
            _ => None,
        })
        .expect("one turn admission terminal")
}

#[test]
fn a_committed_turn_updates_the_agent_part() {
    let mut h = running_holder();
    let agent = h.domain.task(HOLDER).unwrap().agent().expect("agent task");
    assert_eq!((agent.turn, agent.last_reply), (FIRST_TURN, 1));

    assert_eq!(turn(&mut h, READING_TURN, None, TURN_SPEND, &[], &[]), Ok(Accepted::New));
    let row = h.domain.task(HOLDER).unwrap();
    let agent = row.agent().expect("agent task");
    assert_eq!((agent.turn, agent.last_reply), (READING_TURN, 2));
    let [new, old] = &*agent.replies else { panic!("expected one hint per committed turn") };
    assert_eq!((new.number, new.activity, new.attempt, new.turn), (2, row.activity, ATTEMPT, READING_TURN));
    assert_eq!((old.number, old.attempt, old.turn), (1, ATTEMPT, FIRST_TURN));
}

#[test]
fn decided_escalation_entries_remain_readable_by_their_holder() {
    let mut results = Vec::new();
    let mut expected = Vec::new();
    for (name, entry, decision, outcome) in [
        (
            "pass",
            Some(NEXT_ENTRY),
            EscalationDecision::Pass { holder: EscalationHolder::Person(REQUESTER) },
            EscalationOutcome::Passed { revision: 1 },
        ),
        ("release", None, EscalationDecision::Release, EscalationOutcome::Released),
        (
            "reject",
            None,
            EscalationDecision::Reject { reason: Box::from(b"no".as_slice()) },
            EscalationOutcome::Rejected,
        ),
    ] {
        let mut h = running_holder();
        h.send(Event::HoldTask { task: CHILD, why: Hold::Stopped });
        h.route(CHILD, EscalationHolder::Task(HOLDER), ENTRY);
        let offered = crate::decision_holdings::project(&h.domain, HOLDER, false);
        let read = offered.iter().find(|word| word.number == ENTRY).expect("holder offered escalation").number;
        let revision = h.domain.task(CHILD).expect("held child").revisions.hold;
        // The model reads the entry and calls decide during this turn. Tool
        // results commit before the completed turn carries its read fence.
        let out = h.send(Event::DecideEscalation {
            reply_to: to(),
            task: CHILD,
            revision,
            by: crate::EscalationDecider::Task(HOLDER),
            entry,
            decision,
        });
        let decided = out.iter().find_map(|request| match request {
            Request::EscalationDecided { outcome, .. } => Some(*outcome),
            _ => None,
        });
        let admitted = turn(&mut h, READING_TURN, Some(read), TURN_SPEND, &offered, &[]);
        let holder = h.domain.task(HOLDER).expect("holder live");
        results.push((name, decided, admitted, holder.turn(), holder.run_spent()));
        expected.push((name, Some(outcome), Ok(Accepted::New), READING_TURN, TURN_SPEND));
    }
    assert_eq!(results, expected);
}

#[test]
fn decided_proposal_entries_remain_readable_by_their_holder() {
    let mut results = Vec::new();
    let mut expected = Vec::new();
    for (name, message, decision, outcome) in [
        ("accept", Some(NEXT_ENTRY), ProposalDecision::Accept, ProposalOutcome::Accepted),
        (
            "reject",
            Some(NEXT_ENTRY),
            ProposalDecision::Reject { reason: Box::from(b"no".as_slice()) },
            ProposalOutcome::Rejected,
        ),
        ("pass", None, ProposalDecision::Pass { holder: ProposalHolder::Person(REQUESTER) }, ProposalOutcome::Passed),
    ] {
        let mut h = running_holder();
        h.send(Event::HoldTask { task: CHILD, why: Hold::Stopped });
        h.send(Event::Propose {
            reply_to: to(),
            proposal: Proposal {
                number: ENTRY,
                proposer: CHILD,
                project: 1,
                action: ProposalAction::Release { task: CHILD },
                reason: Box::from(b"please release".as_slice()),
                as_holder: false,
                state: ProposalState::Pending {
                    holder: ProposalHolder::Task(HOLDER),
                    since: h.env.wall,
                    holding: None,
                },
            },
        });
        let offered = crate::decision_holdings::project(&h.domain, HOLDER, false);
        let read = offered.iter().find(|word| word.number == ENTRY).expect("holder offered proposal").number;
        let out = h.send(Event::DecideProposal {
            reply_to: to(),
            proposer: CHILD,
            proposal: ENTRY,
            message,
            by: Party::Task(HOLDER),
            decision,
        });
        let decided = out.iter().find_map(|request| match request {
            Request::ProposalDecided { outcome, .. } => Some(*outcome),
            _ => None,
        });
        let admitted = turn(&mut h, READING_TURN, Some(read), TURN_SPEND, &offered, &[]);
        let holder = h.domain.task(HOLDER).expect("holder live");
        results.push((name, decided, admitted, holder.turn(), holder.run_spent()));
        expected.push((name, Some(outcome), Ok(Accepted::New), READING_TURN, TURN_SPEND));
    }
    assert_eq!(results, expected);
}

#[test]
fn a_decision_leaves_its_proposer_a_message_naming_the_proposal_and_giving_the_reason() {
    for (label, decision, outcome, accepted, words) in [
        ("accepted", ProposalDecision::Accept, ProposalOutcome::Accepted, true, b"".as_slice()),
        (
            "rejected",
            ProposalDecision::Reject { reason: Box::from(b"different plan".as_slice()) },
            ProposalOutcome::Rejected,
            false,
            b"different plan".as_slice(),
        ),
    ] {
        let mut h = running_holder();
        h.send(Event::HoldTask { task: CHILD, why: Hold::Stopped });
        h.send(Event::Propose {
            reply_to: to(),
            proposal: Proposal {
                number: ENTRY,
                proposer: CHILD,
                project: 1,
                action: ProposalAction::Release { task: CHILD },
                reason: Box::from(b"please release".as_slice()),
                as_holder: false,
                state: ProposalState::Pending {
                    holder: ProposalHolder::Task(HOLDER),
                    since: h.env.wall,
                    holding: None,
                },
            },
        });
        assert!(h.domain.task(CHILD).expect("proposer live").proposal.is_some(), "{label}");
        let out = h.send(Event::DecideProposal {
            reply_to: to(),
            proposer: CHILD,
            proposal: ENTRY,
            message: Some(NEXT_ENTRY),
            by: Party::Task(HOLDER),
            decision,
        });
        let decided = out.iter().find_map(|request| match request {
            Request::ProposalDecided { outcome, .. } => Some(*outcome),
            _ => None,
        });
        assert_eq!(decided, Some(outcome), "{label}");
        let proposer = h.domain.task(CHILD).expect("proposer live");
        assert!(proposer.proposal.is_none(), "{label}: nothing waits");
        let told: Vec<_> = proposer
            .inbox
            .iter()
            .filter(|word| word.kind == crate::MessageKind::ProposalDecision { proposal: ENTRY, accepted })
            .collect();
        let [told] = told[..] else { panic!("{label}: one decision message: {:?}", proposer.inbox) };
        assert_eq!((told.from, told.words.as_ref()), (Party::Task(HOLDER), words), "{label}");
    }
}

#[test]
fn a_proposal_left_waiting_past_the_stall_asks_for_a_holder_and_moves_only_from_the_holder_it_names() {
    let mut h = running_holder();
    h.send(Event::HoldTask { task: CHILD, why: Hold::Stopped });
    h.send(Event::Propose {
        reply_to: to(),
        proposal: Proposal {
            number: ENTRY,
            proposer: CHILD,
            project: 1,
            action: ProposalAction::Release { task: CHILD },
            reason: Box::from(b"please release".as_slice()),
            as_holder: false,
            state: ProposalState::Pending { holder: ProposalHolder::Task(HOLDER), since: h.env.wall, holding: None },
        },
    });
    let revision = h.domain.task(CHILD).expect("proposer live").revision;
    let mut out = skein_lib::Queue::uncapped();
    crate::fire(&mut h.domain, &h.env, &mut out);
    assert!(out.is_empty(), "nothing stalls before its bound");
    h.env.now = skein_lib::Time::from_nanos(h.env.limits.proposal_stall.as_nanos());
    crate::fire(&mut h.domain, &h.env, &mut out);
    let asked = out.pop();
    assert_eq!(
        asked,
        Some(Request::ProposalStalled { proposer: CHILD, proposal: ENTRY, holder: ProposalHolder::Task(HOLDER) })
    );
    let waiting_at = |h: &Harness| match &h.domain.task(CHILD).expect("proposer live").proposal {
        Some(proposal) => match proposal.state {
            ProposalState::Pending { holder, .. } => Some(holder),
            _ => None,
        },
        None => None,
    };
    let up = ProposalHolder::Person(REQUESTER);
    for (label, from, at, moved) in [
        ("a holder it no longer waits at", up, revision, false),
        ("a task changed since the choice", ProposalHolder::Task(HOLDER), revision + 1, false),
        ("the holder and revision it chose from", ProposalHolder::Task(HOLDER), revision, true),
    ] {
        h.send(Event::StalledProposal { proposer: CHILD, proposal: ENTRY, from, revision: at, holder: up });
        let expected = if moved { up } else { ProposalHolder::Task(HOLDER) };
        assert_eq!(waiting_at(&h), Some(expected), "{label}");
    }
}

fn word(number: u64, kind: crate::MessageKind) -> crate::Word {
    crate::Word {
        forced: false,
        number,
        from: Party::Person(REQUESTER),
        kind,
        words: Box::from(b"message".as_slice()),
        at: skein_lib::Wall::EPOCH,
        hits: 1,
        eligible: false,
        each: false,
        passed: None,
    }
}

fn amend_words(h: &mut Harness, words: &[u8]) {
    let mut change = amendment();
    let mut spec = h.domain.task(HOLDER).unwrap().spec.clone();
    spec.words = words.into();
    change.spec = Some(spec);
    h.amend(HOLDER, change);
}

fn replaced_word() -> (Harness, Vec<crate::Word>) {
    // Two offers fill the run inbox, with the delegate's result room separate.
    const OFFER_BOUND: u32 = 2;
    let mut h = running_holder();
    h.env.limits.run_inbox = OFFER_BOUND;
    h.send(Event::Message {
        reply_to: to(),
        project: 1,
        operation: crate::Message { task: HOLDER, word: word(ENTRY, crate::MessageKind::Words) },
    });
    amend_words(&mut h, b"first amendment");
    let offers = h.domain.task(HOLDER).unwrap().inbox.clone();
    amend_words(&mut h, b"replacing amendment");
    (h, offers.to_vec())
}

#[test]
fn a_replaced_offered_word_at_the_inbox_bound_remains_readable() {
    let (mut h, offers) = replaced_word();
    assert_eq!(
        h.domain.task(HOLDER).unwrap().inbox.iter().map(|word| word.number).collect::<Vec<_>>(),
        [ENTRY, NEXT_ENTRY + 1]
    );
    assert_eq!(turn(&mut h, READING_TURN, Some(NEXT_ENTRY), TURN_SPEND, &offers, &[]), Ok(Accepted::New));
}

#[test]
fn holes_and_consumed_words_cannot_advance_or_charge() {
    let (mut h, offers) = replaced_word();
    let before = h.domain.task(HOLDER).unwrap().clone();
    assert_eq!(turn(&mut h, READING_TURN, Some(ENTRY - 1), TURN_SPEND, &offers, &[]), Err(Refusal::Read));
    assert_eq!(h.domain.task(HOLDER).unwrap(), &before);
    turn(&mut h, READING_TURN, Some(NEXT_ENTRY), TURN_SPEND, &offers, &[]).expect("reads the replaced offer");
    let before = h.domain.task(HOLDER).unwrap().clone();
    // The parent retires the evidence with that commit. Keep the high-water
    // authentic while testing admission without the consumed exact offer.
    let out = h.send(Event::Turn {
        reply_to: to(),
        task: HOLDER,
        attempt: ATTEMPT,
        turn: READING_TURN + 1,
        read: Some(NEXT_ENTRY),
        refused: Box::new([]),
        offered: Some(NEXT_ENTRY),
        outstanding: Box::new([]),
        holding_offers: Box::new([]),
        cumulative: TURN_SPEND + 1,
    });
    assert!(out.iter().any(|request| match request {
        Request::Refused { problem, .. } => problem.why == Refusal::Read,
        _ => false,
    }));
    assert_eq!(h.domain.task(HOLDER).unwrap(), &before);
}

#[test]
fn an_old_passed_proposal_decided_without_an_offer_does_not_supply_a_read_fence() {
    let mut h = running_holder();
    h.send(Event::HoldTask { task: CHILD, why: Hold::Stopped });
    let old = ENTRY - 1;
    h.send(Event::Propose {
        reply_to: to(),
        proposal: Proposal {
            number: old,
            proposer: CHILD,
            project: 1,
            action: ProposalAction::Release { task: CHILD },
            reason: Box::from(b"release".as_slice()),
            as_holder: false,
            state: ProposalState::Pending {
                holder: ProposalHolder::Person(REQUESTER),
                since: h.env.wall,
                holding: None,
            },
        },
    });
    h.send(Event::DecideProposal {
        reply_to: to(),
        proposer: CHILD,
        proposal: old,
        message: None,
        by: Party::Person(REQUESTER),
        decision: ProposalDecision::Pass { holder: ProposalHolder::Task(HOLDER) },
    });
    assert!(crate::decision_holdings::project(&h.domain, HOLDER, false).iter().any(|word| word.number == old));
    h.send(Event::DecideProposal {
        reply_to: to(),
        proposer: CHILD,
        proposal: old,
        message: None,
        by: Party::Task(HOLDER),
        decision: ProposalDecision::Pass { holder: ProposalHolder::Person(REQUESTER) },
    });
    h.send(Event::Message {
        reply_to: to(),
        project: 1,
        operation: crate::Message { task: HOLDER, word: word(ENTRY, crate::MessageKind::Words) },
    });
    let offers = h.domain.task(HOLDER).expect("holder live").inbox.clone();
    assert_eq!(turn(&mut h, READING_TURN, Some(old), TURN_SPEND, &offers, &[]), Err(Refusal::Read));
}

#[test]
fn wrong_attempt_and_oversized_offer_evidence_cannot_advance_or_charge() {
    let mut h = running_holder();
    let before = h.domain.task(HOLDER).unwrap().clone();
    for (attempt, offers, expected) in [
        (ATTEMPT + 1, vec![ENTRY], Refusal::Attempt),
        (ATTEMPT, (ENTRY..=ENTRY + u64::from(h.env.limits.run_inbox)).collect(), Refusal::Read),
    ] {
        let out = h.send(Event::Turn {
            reply_to: to(),
            task: HOLDER,
            attempt,
            turn: READING_TURN,
            read: Some(ENTRY),
            refused: Box::new([]),
            offered: offers.last().copied(),
            outstanding: offers.into(),
            holding_offers: Box::new([]),
            cumulative: TURN_SPEND,
        });
        assert!(out.iter().any(|request| match request {
            Request::Refused { problem, .. } => problem.why == expected,
            _ => false,
        }));
        assert_eq!(h.domain.task(HOLDER).unwrap(), &before);
    }
}

#[test]
fn a_run_refuses_an_offered_escalation_and_it_stays_pending() {
    let mut h = running_holder();
    h.send(Event::HoldTask { task: CHILD, why: Hold::Stopped });
    h.route(CHILD, EscalationHolder::Task(HOLDER), ENTRY);
    let pending = h.domain.task(CHILD).unwrap().escalation.clone();
    let offers = crate::decision_holdings::project(&h.domain, HOLDER, false);
    assert_eq!(offers.iter().map(|word| word.number).collect::<Vec<_>>(), [ENTRY]);
    let expected = crate::hold_words(Some(&h.domain), h.domain.task(CHILD).unwrap()).unwrap();
    assert_eq!(offers[0].words, expected.bytes);
    assert_eq!(h.domain.next_waiting(HOLDER, None).unwrap(), offers[0]);

    assert_eq!(turn(&mut h, READING_TURN, Some(ENTRY), TURN_SPEND, &offers, &[ENTRY]), Ok(Accepted::New));
    assert_eq!(h.domain.task(CHILD).unwrap().escalation, pending);
    assert_eq!(crate::decision_holdings::project(&h.domain, HOLDER, false), offers);
    assert!(h.domain.next_waiting(HOLDER, None).is_none());
    // A later turn and its publication must retain the earlier refusal.
    assert_eq!(turn(&mut h, READING_TURN + 1, None, TURN_SPEND, &[], &[]), Ok(Accepted::New));
    h.restart();
    assert_eq!(h.domain.task(HOLDER).unwrap().refused(), [ENTRY]);
    assert_eq!(h.domain.task(CHILD).unwrap().escalation, pending);
    assert!(h.domain.next_waiting(HOLDER, None).is_none());
}

#[test]
fn a_run_refuses_an_offered_proposal_and_it_stays_pending() {
    let mut h = running_holder();
    h.send(Event::HoldTask { task: CHILD, why: Hold::Stopped });
    // Complete the held child's routing before testing a cold restore.
    h.route(CHILD, EscalationHolder::Person(REQUESTER), ENTRY - 1);
    h.send(Event::Propose {
        reply_to: to(),
        proposal: Proposal {
            number: ENTRY,
            proposer: CHILD,
            project: 1,
            action: ProposalAction::Release { task: CHILD },
            reason: Box::from(b"please release".as_slice()),
            as_holder: false,
            state: ProposalState::Pending { holder: ProposalHolder::Task(HOLDER), since: h.env.wall, holding: None },
        },
    });
    let pending = h.domain.task(CHILD).unwrap().proposal.clone();
    let offers = crate::decision_holdings::project(&h.domain, HOLDER, false);
    assert_eq!(offers.iter().map(|word| word.number).collect::<Vec<_>>(), [ENTRY]);
    assert_eq!(h.domain.next_waiting(HOLDER, None).unwrap().number, ENTRY);

    assert_eq!(turn(&mut h, READING_TURN, Some(ENTRY), TURN_SPEND, &offers, &[ENTRY]), Ok(Accepted::New));
    assert_eq!(h.domain.task(CHILD).unwrap().proposal, pending);
    assert_eq!(crate::decision_holdings::project(&h.domain, HOLDER, false), offers);
    assert!(h.domain.next_waiting(HOLDER, None).is_none());
    assert_eq!(turn(&mut h, READING_TURN + 1, None, TURN_SPEND, &[], &[]), Ok(Accepted::New));
    h.restart();
    assert_eq!(h.domain.task(HOLDER).unwrap().refused(), [ENTRY]);
    assert_eq!(h.domain.task(CHILD).unwrap().proposal, pending);
    assert!(h.domain.next_waiting(HOLDER, None).is_none());
}

#[test]
fn a_refusal_of_an_entry_never_offered_is_refused() {
    let mut h = running_holder();
    h.send(Event::HoldTask { task: CHILD, why: Hold::Stopped });
    h.route(CHILD, EscalationHolder::Task(HOLDER), ENTRY);
    let offers = crate::decision_holdings::project(&h.domain, HOLDER, false);
    // An unknown name below the offer, and a real entry above the offer.
    h.send(Event::Message {
        reply_to: to(),
        project: 1,
        operation: crate::Message { task: HOLDER, word: word(NEXT_ENTRY, crate::MessageKind::Words) },
    });
    let before = h.domain.task(HOLDER).unwrap().clone();
    for refused in [ENTRY - 1, NEXT_ENTRY] {
        assert_eq!(turn(&mut h, READING_TURN, None, TURN_SPEND, &offers, &[refused]), Err(Refusal::Read));
        assert_eq!(h.domain.task(HOLDER).unwrap(), &before);
    }
}
