//! Acceptance of an integrated claim (temper/docs/design/domain/finding-proofs.md, 7 and 9).
use super::{AnswerFinding, Domain, Finding, FindingAsk, FindingProof, FindingProved, FindingRefusal, FindingState};
use crate::{FindingWrite, Limits, ProofEvidence, ProvedPerson, Request};
use alloc::boxed::Box;
use skein_lib::{Decimal, Queue, Wall, bytes};

/// Start an owners' acceptance for an integrated claim whose automatic proof cannot run.
/// The caller keeps the changed row in the same decision.
pub fn ask_owners(row: &mut Finding, since: Wall, why: Box<[u8]>) {
    assert!(crate::settings::words_fit(&why, 200), "an ask's why is a bounded line");
    start(row, None, since, Some(why));
}

fn start(row: &mut Finding, asked: Option<u64>, since: Wall, why: Option<Box<[u8]>>) {
    if row.state != FindingState::Claimed || row.closed() || row.ask.is_some() {
        return;
    }
    let Some(claim) = &row.claim else { return };
    if claim.integrated.is_none() {
        return;
    }
    // An ask already addressed to the owners needs no escalation.
    let due = if asked.is_some() {
        Some(Wall::from_nanos(since.as_nanos().saturating_add(super::HOLDING_RAISE_AFTER)))
    } else {
        None
    };
    row.ask = Some(FindingAsk { claim: claim.number, asked, since, due, raised: false, why });
}

impl Domain {
    pub fn ask_finding_at_integration(
        &mut self,
        limits: &Limits,
        project: u32,
        number: u32,
        claim: u32,
        asked: Option<u64>,
        out: &mut Queue<Request>,
    ) {
        let Some(row) = self.finding(project, number) else { return };
        let Some(current) = &row.claim else { return };
        let Some(integration) = current.integrated else { return };
        if current.number != claim || row.proof() != FindingProof::Person || row.ask.is_some() {
            return;
        }
        let mut row = row.clone();
        start(&mut row, asked, integration.at, None);
        if row.ask.is_some() {
            self.commit_finding(limits, FindingWrite { row, erase: None }, out);
        }
    }

    pub fn raise_finding_ask(
        &mut self,
        limits: &Limits,
        project: u32,
        number: u32,
        now: Wall,
        out: &mut Queue<Request>,
    ) {
        let Some(row) = self.finding(project, number) else { return };
        let Some(ask) = row.pending_ask() else { return };
        let Some(due) = ask.due else { return };
        if due > now {
            return;
        }
        let mut row = row.clone();
        let ask = row.ask.as_mut().expect("due ask");
        ask.due = None;
        ask.raised = true;
        self.commit_finding(limits, FindingWrite { row, erase: None }, out);
    }

    pub fn prepare_answer_finding(
        &self,
        call: AnswerFinding,
        party: u64,
        owner: bool,
        now: Wall,
    ) -> Result<FindingWrite, FindingRefusal> {
        let row = self.finding(call.project, call.number).ok_or(FindingRefusal::NoFinding)?;
        if let Some(claim) = call.claim {
            match &row.claim {
                Some(current) if current.number == claim => {}
                Some(_) | None => return Err(refusal(row, b"'s claim changed: read it again")),
            }
        }
        let Some(ask) = row.pending_ask() else { return Err(refusal(row, b" awaits no acceptance")) };
        if !owner && ask.asked != Some(party) {
            return Err(match ask.asked {
                Some(asked) => {
                    refusal(row, &bytes::concat(&[b"'s acceptance is party ", Decimal::of(asked).as_bytes(), b"'s"]))
                }
                None => refusal(row, b"'s acceptance is the project's owners'"),
            });
        }
        let mut row = row.clone();
        if call.accept {
            row.proved = Some(FindingProved {
                claim: ask.claim,
                at: now,
                evidence: ProofEvidence::Person(ProvedPerson { party }),
            });
            row.ask = None;
        } else {
            let why = call.why.unwrap_or_default();
            if !crate::settings::words_fit(&why, 200) {
                return Err(FindingRefusal::Words(b"why".as_slice().into()));
            }
            super::claims::returned(&mut row, why);
        }
        Ok(FindingWrite { row, erase: None })
    }
}

fn refusal(row: &Finding, rest: &[u8]) -> FindingRefusal {
    FindingRefusal::Words(bytes::concat(&[
        b"finding ",
        Decimal::of(u64::from(row.project)).as_bytes(),
        b"/",
        Decimal::of(u64::from(row.number)).as_bytes(),
        rest,
    ]))
}
