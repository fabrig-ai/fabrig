//! Select a kept offer and prepare its start inputs (temper/docs/design/domain/copies/offers.md, 3).
use super::StartWork;
use crate::{Resolved, WorkValues};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Decimal, bytes};
use temper_engine_domain_forge_vocabulary as forge;
use temper_protocol_temper_dir::Take;

pub mod milestone;

/// The holder's admitted facts; a task without a copy row may still hold its branch.
#[derive(Debug)]
pub struct Holder {
    pub project: u32,
    pub claimed: bool,
    pub closed: bool,
    pub requester: Option<u64>,
}

#[derive(Debug)]
pub struct Selected {
    pub offer: forge::HandedOffer,
    pub repair: Option<u64>,
    pub after: Option<u64>,
    pub landing: Option<LandingStep>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LandingStep {
    Open,
    Wait(u64),
    Update(u64),
}

fn landing_step(
    offer: &forge::CopyOffer,
    way: &[u8],
    change: Option<forge::CopyChange>,
    opening_way: Option<&[u8]>,
) -> Result<LandingStep, forge::LandRefusal> {
    let Some(change) = change else { return Ok(LandingStep::Open) };
    if change.landed {
        return Ok(LandingStep::Open);
    }
    let busy = forge::LandRefusal::Busy { change: change.task };
    if opening_way != Some(way) {
        return Err(busy);
    }
    if change.offer == offer.number {
        return Ok(LandingStep::Wait(change.task));
    }
    if let Some(repair) = offer.repairs
        && repair.change == change.task
    {
        // The forge still checks the held head and whether the change can take the update.
        return Ok(LandingStep::Update(change.task));
    }
    Err(busy)
}

/// Judge the kept offer using the copy, holder and change facts read by the engine.
pub fn select(
    person: u64,
    call: forge::AcceptOffer,
    copy: Option<&forge::CopyRecord>,
    holder: Option<&Holder>,
    change_phase: Option<&tasks::Phase>,
    opening_way: Option<&[u8]>,
) -> Result<Selected, forge::LandRefusal> {
    use forge::LandRefusal as No;
    if let Some(row) = holder
        && row.project != call.project
    {
        return Err(No::NoCopy);
    }
    if copy.is_none() {
        match holder {
            Some(row) if row.claimed => {}
            Some(_) | None => return Err(No::NoCopy),
        }
    }
    let holder = holder.ok_or(No::Ended)?;
    if holder.closed {
        return Err(No::Ended);
    }
    let requester = holder.requester.ok_or(No::NotRequester { person: 0 })?;
    if requester != person {
        return Err(No::NotRequester { person: requester });
    }
    let copy = copy.ok_or(No::NoOffer)?;
    if let Some(start) = copy.milestone_start(call.offer) {
        return Err(No::Started { task: start.starting_task() });
    }
    let Some(offer) = copy.offer(call.offer) else {
        return Err(missing_offer(copy, call.offer));
    };
    let way = offer.way.as_deref().ok_or(No::NoOffer)?;
    match offer.state {
        forge::CopyOfferState::Retired => return Err(No::Retired),
        forge::CopyOfferState::Landed => return Err(No::Landed),
        forge::CopyOfferState::Superseded => return Err(No::Superseded { newest: offer.number }),
        forge::CopyOfferState::Started { task } | forge::CopyOfferState::Starting { task } => {
            return Err(No::Started { task });
        }
        forge::CopyOfferState::Standing => {}
    }
    if let Some(landing) = &offer.landing {
        let step = landing_step(offer, &landing.way, copy.change, opening_way)?;
        let offer = forge::HandedOffer { holder: call.task, repository: copy.repository, offer: offer.clone() };
        return Ok(Selected { offer, repair: None, after: None, landing: Some(step) });
    }
    let mut after = None;
    let repair = if let Some(change) = copy.change
        && !change.landed
    {
        if offer.recipe_digest.is_some() {
            if let Some(phase) = change_phase
                && !matches_ended(phase)
            {
                after = Some(change.task);
            }
            None
        } else {
            if opening_way != Some(way) {
                return Err(No::Busy { change: change.task });
            }
            Some(change.task)
        }
    } else {
        None
    };
    let offer = forge::HandedOffer { holder: call.task, repository: copy.repository, offer: offer.clone() };
    Ok(Selected { offer, repair, after, landing: None })
}

fn matches_ended(phase: &tasks::Phase) -> bool {
    match phase {
        tasks::Phase::Ended(_) => true,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } | tasks::Phase::Closing(_) => false,
    }
}

#[must_use]
pub fn missing_offer(copy: &forge::CopyRecord, number: u32) -> forge::LandRefusal {
    use forge::LandRefusal as No;
    if number == 0 {
        return No::NoOffer;
    }
    for old in &copy.older_offers {
        if old.number == number {
            if let Some(task) = old.started {
                return No::Started { task };
            }
            if let Some(way) = old.way.as_deref()
                && let Some(newest) = copy.newest_for_way(way)
            {
                return No::Superseded { newest: newest.number };
            }
            return No::NoOffer;
        }
    }
    No::NoOffer
}

#[must_use]
pub const fn refused(call: forge::AcceptOffer, reason: forge::LandRefusal) -> forge::ApplicationOutcome {
    forge::ApplicationOutcome::LandRefused { task: call.task, offer: call.offer, reason }
}

#[must_use]
pub fn landing_words(person: u64, call: forge::AcceptOffer, commit: &[u8], base: &[u8], body: &[u8]) -> Box<[u8]> {
    bytes::concat(&[
        b"Landed by person ",
        Decimal::of(person).as_bytes(),
        b" from offer ",
        Decimal::of(u64::from(call.offer)).as_bytes(),
        b" of task ",
        Decimal::of(call.task).as_bytes(),
        b" at ",
        commit,
        b" into ",
        base,
        b".\n\n",
        body,
    ])
}

#[derive(Debug)]
pub struct DelegateExit {
    pub resolved: Resolved,
    pub takes: Box<[Take]>,
}

#[must_use]
pub fn gathering(exit: &DelegateExit) -> bool {
    let recipe = exit.resolved.recipes.named(&exit.resolved.start).expect("resolved start recipe");
    if let tasks::RecipeExecutor::Procedure { connector, code } = recipe.template.executor {
        tasks::gathering::executor(tasks::Executor::Procedure { connector, code })
    } else {
        false
    }
}

/// Take only the delivered inputs the checked exit names.
#[must_use]
pub fn offer_inputs(offer: &forge::CopyOffer, takes: &[Take]) -> (Box<[u8]>, Option<[u8; 32]>) {
    let words = if takes.contains(&Take::Words) {
        bytes::concat(&[&offer.title, b"\n\n", &offer.body])
    } else {
        offer.title.clone()
    };
    let documents = if takes.contains(&Take::Documents) { offer.documents } else { None };
    (words, documents)
}

/// Bind the accepted budget and any wait to a checked offer's start.
#[must_use]
pub fn offer_start(call: forge::AcceptOffer, words: Box<[u8]>, after: Option<u64>) -> StartWork {
    let budget = match call.budget {
        forge::OpenBudget::Amount(amount) => tasks::TemplateBudget::Amount(amount),
        forge::OpenBudget::AsAllowed => tasks::TemplateBudget::AsAllowed { cap: None },
    };
    StartWork {
        project: call.project,
        way: None,
        words,
        repository: None,
        into: None,
        from: None,
        after: match after {
            Some(task) => Box::new([task]),
            None => Box::new([]),
        },
        values: WorkValues { budget: Some(budget), ..WorkValues::EMPTY },
        llm: None,
    }
}

pub use super::branch::{offered_branch, pin_branch};

#[cfg(test)]
mod tests;
