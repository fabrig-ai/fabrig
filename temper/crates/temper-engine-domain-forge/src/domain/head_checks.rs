//! Exact-head evidence (temper/docs/design/domain/forge/change/direct.md, 7).
use super::{Domain, Limits, writes};
use crate::writes::DeliveryFacts;
use crate::{ChangeRow, FinishCheck, HeadChecks};
use skein_forge::api::Commit;
use temper_engine_domain_forge_change as change;

pub(super) const fn delivered(head: Commit, evidence: Option<DeliveryFacts>) -> HeadChecks {
    match evidence {
        Some(facts) => HeadChecks {
            head,
            finish: if facts.finish_hook { FinishCheck::Passed } else { FinishCheck::NoHook },
            base: Some(facts.merge_base),
        },
        None => HeadChecks { head, finish: FinishCheck::NotRun, base: None },
    }
}

pub(super) const fn finished(head: Commit) -> HeadChecks {
    HeadChecks { head, finish: FinishCheck::Passed, base: None }
}

pub(super) fn taken(d: &Domain, row: &mut ChangeRow, prior: &change::Change, limits: &Limits, drifted: bool) {
    if row.change.last_head == prior.last_head {
        return;
    }
    let Some(head) = row.change.last_head else {
        row.checks = None;
        return;
    };
    if let change::State::Taking { .. } = prior.state
        && let Some(crate::ChangeSource { finish: Some(_), .. }) = &row.opened_source
        && row.kept == Some(head)
        && row.delegate_status == change::Status::Passed
    {
        row.checks = Some(finished(head));
        return;
    }
    let evidence = if !drifted
        && row.source.is_none()
        && let Some(name) = writes::branch(limits, row.repository, &row.branch)
    {
        writes::delivery(d, &name, head, None)
    } else {
        None
    };
    row.checks = Some(delivered(head, evidence));
}
