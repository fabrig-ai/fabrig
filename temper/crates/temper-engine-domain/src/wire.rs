//! The application's typed asks and answers (temper/docs/design/domain/forge/reds.md, 5.4 and 5.6;
//! temper/docs/design/domain/worker/checkouts.md, A landed dependency's catch-up).
use crate::route::forge_route::landed_for_run;
use crate::{Domain, reds_for_run};
use jig_domain_contract::ops::RunContext;

pub use temper_engine_domain_boundary::wire::{Answer, Ask, Asking, CheckResults, Flake, Verdict};

/// Read an admitted ask without deciding or recording anything.
#[must_use]
pub fn answer(domain: &Domain, run: &RunContext, ask: Ask) -> Answer {
    match ask {
        Ask::Reds => Answer::Reds { reds: reds_for_run(domain, run) },
        Ask::Results(_) => Answer::Kept,
        Ask::Admit { .. } => Answer::Unadmitted { words: b"push admission requires a decision".as_slice().into() },
        Ask::Documents(_) => Answer::Unadmitted { words: b"no documents push awaits its end".as_slice().into() },
        Ask::Landed { head } => {
            if landed_for_run(domain, run, &head) {
                Answer::Landed
            } else {
                Answer::Unlanded
            }
        }
    }
}
