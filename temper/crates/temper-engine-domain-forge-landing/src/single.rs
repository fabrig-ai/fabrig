//! Single landings outside a train (temper/docs/design/domain/landing.md, 12).
use crate::domain::{active, assert_departing, poll_at};
use crate::{
    Awaited, Decision, Facts, Flight, GateFacts, GateProof, Hold, Landing, Limits, Phase, Posted, Posting, Project,
    Proof, Status, Stepped, Verdict,
};
use alloc::boxed::Box;
use skein_lib::{List, Wall};

/// Remove a cancelled member, retaining the remaining members' proofs
/// (domain/landing.md, 4.2, domain/landing-prepare.md, 1.1).
#[must_use]
pub(crate) fn leave(mut landing: Landing, position: usize, change: u64) -> Landing {
    let reserved = landing.members.get(position);
    let Some(reserved) = reserved else {
        unreachable!("change {change} cancelling must have position {position} in landing {}", landing.task);
    };
    assert_eq!(reserved.change, change, "change {change} cancelling must own its position in landing {}", landing.task);
    let mut members = List::with_capacity(u32::try_from(landing.members.len()).expect("bounded members"));
    for (index, member) in landing.members.iter().enumerate() {
        if index == position {
            assert_departing(member, landing.task, crate::Leave::Cancelled);
        } else {
            members.push(member.clone()).expect("member room");
        }
    }
    landing.members = members.into_boxed();
    landing.phase = if landing.members.is_empty() { Phase::Cancelled } else { Phase::Preparing };
    landing
}

/// Decide against a coherent snapshot. The top commits the state and its
/// effect together; effect facts always describe the current preparation/try.
#[must_use]
pub fn step(landing: &Landing, facts: &Facts, project: &Project, limits: &Limits, now: Wall) -> Stepped {
    admitted(landing, facts, limits);
    let mut next = landing.clone();
    match &landing.phase {
        Phase::Landed | Phase::Cancelled => return done(next, Decision::None),
        Phase::Held { .. } => return crate::domain::held(next, facts.released, now),
        Phase::Waiting | Phase::Preparing | Phase::Proving | Phase::Proved { .. } | Phase::Turn { .. } => {}
    }
    for (member, fresh) in landing.members.iter().zip(&facts.members) {
        if fresh.cancelled && active(member) {
            return cancelled(next, facts, limits);
        }
    }
    match landing.phase {
        Phase::Waiting | Phase::Preparing | Phase::Proving => {
            for (index, (member, fresh)) in next.members.iter().zip(&facts.members).enumerate() {
                if active(member) && !fresh.ready {
                    next.phase = Phase::Waiting;
                    if let Some(decision) = failed_post(&mut next, facts) {
                        return done(next, decision);
                    }
                    return wait(next, None, Awaited::Ready { member: position(index) });
                }
            }
            if let Some(decision) = failed_post(&mut next, facts) {
                return done(next, decision);
            }
        }
        Phase::Proved { .. } | Phase::Turn { .. } | Phase::Landed | Phase::Held { .. } | Phase::Cancelled => {}
    }
    match landing.phase {
        Phase::Waiting => {
            next.phase = Phase::Preparing;
            done(next, Decision::None)
        }
        Phase::Preparing => preparing(next, facts, limits, now),
        Phase::Proving => {
            for (member, fresh) in next.members.iter().zip(&facts.members) {
                if active(member) && member.head != Some(fresh.head) {
                    next.phase = Phase::Preparing;
                    return done(next, Decision::None);
                }
            }
            proving(next, facts, *project, limits, now)
        }
        Phase::Proved { at } => {
            if facts.turn_free {
                next.phase = Phase::Turn { at };
                done(next, Decision::None)
            } else {
                wait(next, None, Awaited::Turn)
            }
        }
        Phase::Turn { .. } => turn(next, facts, limits, now),
        Phase::Landed | Phase::Held { .. } | Phase::Cancelled => unreachable!("inactive phases returned above"),
    }
}

fn admitted(landing: &Landing, facts: &Facts, limits: &Limits) {
    assert!(landing.members.len() <= skein_lib::usize_of(limits.members), "members admitted");
    assert!(landing.members.len() <= usize::from(u16::MAX).saturating_add(1), "member positions fit u16");
    assert_eq!(landing.members.len(), facts.members.len(), "one fact per member");
    for (member, fresh) in landing.members.iter().zip(&facts.members) {
        assert!(member.gates.len() <= skein_lib::usize_of(limits.gates), "gates admitted");
        assert!(member.gates.len() <= usize::from(u16::MAX).saturating_add(1), "gate positions fit u16");
        assert_eq!(member.gates.len(), fresh.gates.len(), "one fact per gate");
    }
}

fn done(landing: Landing, decision: Decision) -> Stepped {
    Stepped { landing, decision }
}
fn wait(landing: Landing, until: Option<Wall>, on: Awaited) -> Stepped {
    done(landing, Decision::Wait { until, on })
}

fn cancelled(mut landing: Landing, facts: &Facts, limits: &Limits) -> Stepped {
    let mut live = List::with_capacity(limits.members);
    for (member, fresh) in landing.members.iter().zip(&facts.members) {
        if fresh.cancelled && active(member) {
            assert_departing(member, landing.task, crate::Leave::Cancelled);
        } else {
            live.push(member.clone()).expect("members admitted");
        }
    }
    landing.members = live.into_boxed();
    if landing.members.is_empty() {
        landing.phase = Phase::Cancelled;
        done(landing, Decision::Cancel)
    } else {
        landing.phase = Phase::Preparing;
        done(landing, Decision::None)
    }
}

fn preparing(mut landing: Landing, facts: &Facts, limits: &Limits, now: Wall) -> Stepped {
    for (index, (member, fresh)) in landing.members.iter_mut().zip(&facts.members).enumerate() {
        if !active(member) {
            continue;
        }
        if member.candidate.is_some() && member.head == Some(fresh.head) && member.base == Some(fresh.main) {
            continue;
        }
        if fresh.asked {
            return wait(landing, None, Awaited::Ready { member: position(index) });
        }
        match fresh.contains_main {
            Status::Passed => {
                if member.asked.is_none() || member.base != Some(fresh.main) {
                    landing.preparation = landing.preparation.checked_add(1).expect("preparation fits u16");
                }
                member.head = Some(fresh.head);
                member.base = Some(fresh.main);
                member.candidate = Some(fresh.head);
                member.asked = None;
                for gate in &mut member.gates {
                    *gate = GateProof { proof: Proof::Unkeyed, posted: Posted::Nothing, faults: 0 };
                }
            }
            Status::Failed => {
                if member.asked.is_some() && member.head == Some(fresh.head) && member.base == Some(fresh.main) {
                    return wait(landing, Some(poll_at(limits, now)), Awaited::Ancestry { member: position(index) });
                }
                landing.preparation = landing.preparation.checked_add(1).expect("preparation fits u16");
                member.asked = Some(landing.preparation);
                member.head = Some(fresh.head);
                member.base = Some(fresh.main);
                member.candidate = None;
                member.settled = None;
                return done(
                    landing,
                    Decision::Prepare { member: position(index), head: fresh.head, main: fresh.main },
                );
            }
            Status::Unknown | Status::Pending => {
                return wait(landing, Some(poll_at(limits, now)), Awaited::Ancestry { member: position(index) });
            }
        }
    }
    landing.phase = Phase::Proving;
    done(landing, Decision::None)
}

fn position(index: usize) -> u16 {
    u16::try_from(index).expect("position admitted as u16")
}

// A repair may make a member unready before its failure status is posted.
// Posting that known receipt still belongs to its old candidate.
fn failed_post(landing: &mut Landing, facts: &Facts) -> Option<Decision> {
    for (index, (member, fresh)) in landing.members.iter_mut().zip(&facts.members).enumerate() {
        for (number, (gate, fact)) in member.gates.iter_mut().zip(&fresh.gates).enumerate() {
            match gate.proof {
                Proof::Failed { .. } if gate.posted != Posted::Verdict => {
                    if fact.posting == Status::Pending {
                        return Some(Decision::Wait {
                            until: None,
                            on: Awaited::Post { member: position(index), gate: position(number) },
                        });
                    }
                    gate.posted = Posted::Verdict;
                    return Some(Decision::Post {
                        member: position(index),
                        gate: position(number),
                        posting: Posting::Ran { passed: false },
                    });
                }
                Proof::Unkeyed
                | Proof::Keyed { .. }
                | Proof::Dispatched { .. }
                | Proof::Passed { .. }
                | Proof::Failed { .. } => {}
            }
        }
    }
    None
}

fn proving(mut landing: Landing, facts: &Facts, project: Project, limits: &Limits, now: Wall) -> Stepped {
    let mut blocked = None;
    for (index, (member, fresh)) in landing.members.iter_mut().zip(&facts.members).enumerate() {
        if !active(member) {
            continue;
        }
        let candidate = member.candidate.expect("proving has every candidate");
        for (number, (gate, fact)) in member.gates.iter_mut().zip(&fresh.gates).enumerate() {
            let decision =
                gate_step(gate, fact, position(index), position(number), candidate, project, poll_at(limits, now));
            match decision {
                Decision::None => {}
                Decision::Wait { until, on } => {
                    if fact.blocking && blocked.is_none() {
                        blocked = Some((until, on));
                    }
                }
                Decision::Hold(why) => {
                    landing.phase = Phase::Held { was: Box::new(landing.phase.clone()), why };
                    return done(landing, decision);
                }
                Decision::Key { .. }
                | Decision::Dispatch { .. }
                | Decision::Retry { .. }
                | Decision::Post { .. }
                | Decision::Repair { .. } => return done(landing, decision),
                Decision::Prepare { .. }
                | Decision::Proved
                | Decision::Merge { .. }
                | Decision::Push { .. }
                | Decision::Stale
                | Decision::Finish
                | Decision::Cancel
                | Decision::End(_)
                | Decision::Open
                | Decision::Record { .. }
                | Decision::Landed { .. }
                | Decision::Close
                | Decision::Delete { .. }
                | Decision::Resolve { .. }
                | Decision::Leave { .. }
                | Decision::Judge { .. } => unreachable!("gate decisions only"),
            }
        }
    }
    if let Some((until, on)) = blocked {
        return wait(landing, until, on);
    }
    landing.phase = Phase::Proved { at: now };
    done(landing, Decision::Proved)
}

fn gate_step(
    gate: &mut GateProof,
    fact: &GateFacts,
    member: u16,
    number: u16,
    candidate: crate::Commit,
    project: Project,
    poll: Wall,
) -> Decision {
    let key = match gate.proof {
        Proof::Unkeyed => match fact.key {
            Some(key) => {
                gate.proof = Proof::Keyed { key };
                key
            }
            None => return Decision::Key { member, gate: number, candidate },
        },
        Proof::Keyed { key } | Proof::Dispatched { key, .. } | Proof::Passed { key } | Proof::Failed { key } => key,
    };
    match fact.receipt {
        Status::Passed => {
            let received = match gate.proof {
                Proof::Dispatched { .. } => false,
                Proof::Keyed { .. } | Proof::Passed { .. } | Proof::Failed { .. } | Proof::Unkeyed => {
                    gate.posted == Posted::Nothing
                }
            };
            gate.proof = Proof::Passed { key };
            if gate.posted != Posted::Verdict {
                if fact.posting == Status::Pending {
                    return Decision::Wait { until: None, on: Awaited::Post { member, gate: number } };
                }
                gate.posted = Posted::Verdict;
                return Decision::Post {
                    member,
                    gate: number,
                    posting: if received { Posting::Received } else { Posting::Ran { passed: true } },
                };
            }
            return Decision::None;
        }
        Status::Failed => {
            let failed = gate.proof == Proof::Failed { key };
            gate.proof = Proof::Failed { key };
            if !failed && fact.blocking {
                return Decision::Repair { member, gate: number };
            }
            if gate.posted != Posted::Verdict {
                if fact.posting == Status::Pending {
                    return Decision::Wait { until: None, on: Awaited::Post { member, gate: number } };
                }
                gate.posted = Posted::Verdict;
                return Decision::Post { member, gate: number, posting: Posting::Ran { passed: false } };
            }
            return Decision::Wait { until: None, on: Awaited::Ready { member } };
        }
        Status::Unknown | Status::Pending => {}
    }
    match gate.proof {
        Proof::Passed { .. } => return Decision::None,
        Proof::Failed { .. } => return Decision::Wait { until: None, on: Awaited::Ready { member } },
        Proof::Dispatched { .. } if gate.posted == Posted::Nothing => {
            gate.posted = Posted::Pending;
            return Decision::Post { member, gate: number, posting: Posting::Pending };
        }
        Proof::Unkeyed | Proof::Keyed { .. } | Proof::Dispatched { .. } => {}
    }
    match fact.flight {
        Flight::Other => Decision::Wait { until: Some(poll), on: Awaited::Receipt { member, gate: number } },
        Flight::None => match gate.proof {
            Proof::Keyed { .. } => {
                gate.proof = Proof::Dispatched { key, try_: 1 };
                Decision::Dispatch { member, gate: number, key, try_: 1 }
            }
            Proof::Unkeyed | Proof::Dispatched { .. } | Proof::Passed { .. } | Proof::Failed { .. } => {
                Decision::Wait { until: Some(poll), on: Awaited::Receipt { member, gate: number } }
            }
        },
        Flight::Mine { run: None | Some(Verdict::Running) } => {
            Decision::Wait { until: Some(poll), on: Awaited::Run { member, gate: number } }
        }
        Flight::Mine { run: Some(Verdict::Passed | Verdict::Failed) } => {
            Decision::Wait { until: Some(poll), on: Awaited::Receipt { member, gate: number } }
        }
        Flight::Broke | Flight::Mine { run: Some(Verdict::Fault(_)) } => {
            if gate.faults >= fact.retry_limit(project) {
                if fact.blocking {
                    return Decision::Hold(Hold::Faults { member, gate: number });
                }
                return Decision::Wait { until: Some(poll), on: Awaited::Run { member, gate: number } };
            }
            let try_ = match gate.proof {
                Proof::Dispatched { try_, .. } => try_.checked_add(1).expect("gate try fits u16"),
                Proof::Unkeyed | Proof::Keyed { .. } | Proof::Passed { .. } | Proof::Failed { .. } => 1,
            };
            gate.faults = gate.faults.checked_add(1).expect("faults below retry limit");
            gate.proof = Proof::Dispatched { key, try_ };
            Decision::Retry { member, gate: number, key, try_ }
        }
    }
}

fn turn(mut landing: Landing, facts: &Facts, limits: &Limits, now: Wall) -> Stepped {
    // Record read-back successes before any stale exit (domain/landing-turn.md, 1).
    for (member, fresh) in landing.members.iter_mut().zip(&facts.members) {
        if active(member) && member.candidate.is_some() && fresh.merged == member.candidate {
            member.landed = member.candidate;
        }
    }
    for (index, (member, fresh)) in landing.members.iter_mut().zip(&facts.members).enumerate() {
        if !active(member) {
            continue;
        }
        let candidate = member.candidate.expect("turn has every candidate");
        if fresh.merged == Some(candidate) {
            member.landed = Some(candidate);
            continue;
        }
        if member.head != Some(fresh.head) || member.base != Some(fresh.main) || fresh.merge == Status::Failed {
            return stale(landing, facts);
        }
        return match fresh.merge {
            Status::Unknown => done(landing, Decision::Merge { member: position(index), candidate }),
            Status::Pending => wait(landing, None, Awaited::Merge),
            Status::Passed => wait(landing, Some(poll_at(limits, now)), Awaited::Merge),
            Status::Failed => unreachable!("refused merges returned stale above"),
        };
    }
    landing.phase = Phase::Landed;
    done(landing, Decision::Finish)
}

fn stale(mut landing: Landing, facts: &Facts) -> Stepped {
    landing.phase = Phase::Preparing;
    landing.stale_proofs = landing.stale_proofs.checked_add(1).expect("stale proof count fits u32");
    for (member, fresh) in landing.members.iter_mut().zip(&facts.members) {
        if active(member)
            && (member.head != Some(fresh.head) || member.base != Some(fresh.main) || fresh.merge == Status::Failed)
        {
            member.candidate = None;
            member.settled = None;
            member.asked = None;
            for gate in &mut member.gates {
                *gate = GateProof { proof: Proof::Unkeyed, posted: Posted::Nothing, faults: 0 };
            }
        }
    }
    done(landing, Decision::Stale)
}
