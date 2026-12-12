//! The application's typed asks and answers (temper/docs/design/domain/forge/reds.md, 5.4 and 5.6;
//! temper/docs/design/domain/worker/checkouts.md, A landed dependency's catch-up).
use crate::route::forge_route::{checking_run, push_admission};
use crate::{Domain, reds_for_run};
use alloc::boxed::Box;
use jig_domain_contract::ops::RunContext;
use temper_engine_domain_reporting::reds::{landed_answer, serves_attempt};

pub use temper_engine_domain_boundary::wire::{
    AdmitClaims, Answer, Ask, Asking, CheckResults, ClaimLine, Flake, NO_LIVE_FILE_ATTEMPT, TrialEnd, TrialRequest,
    TrialResult, Verdict, goals,
};

/// Read an admitted ask without deciding or recording anything.
#[must_use]
pub fn answer(domain: &Domain, run: &RunContext, attempt: u64, ask: Ask) -> Answer {
    match ask {
        Ask::Reds => {
            if serves_attempt(run, attempt) && checking_run(run) {
                Answer::Reds { reds: reds_for_run(domain, run), watch: domain.forge.check_watch(run.project) }
            } else {
                Answer::Reds { reds: Box::new([]), watch: Box::new([]) }
            }
        }
        Ask::Results(_) => Answer::Kept,
        Ask::CheckOfferWay { tag, branch, way } => {
            push_admission::check_offer_way(domain, run, attempt, tag, &branch, way.as_deref())
        }
        Ask::AdmitPublication { .. } => {
            Answer::Unadmitted { words: b"no publication awaits admission".as_slice().into() }
        }
        Ask::Admit { .. } => Answer::Unadmitted { words: b"push admission requires a decision".as_slice().into() },
        Ask::Documents(..) => Answer::Unadmitted { words: b"no documents push awaits its end".as_slice().into() },
        Ask::WaitingPiece { .. } | Ask::Received { .. } => Answer::Unadmitted { words: NO_LIVE_FILE_ATTEMPT.into() },
        Ask::Hand { .. } => Answer::Unadmitted { words: b"handing a file requires a decision".as_slice().into() },
        Ask::Landed { head } => landed_answer(&domain.forge, run, attempt, &head),
    }
}
