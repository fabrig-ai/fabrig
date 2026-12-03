//! An agent task's LLM choice: its main model and the models its runs' sub-agents may use, each
//! with an effort and a speed (domain/tasks/README.md, section 3). Tasks checks a choice as a batch or an amendment is
//! checked: an agent task's only, each model configured, each effort among those its model
//! declares, each model among its charter's and within its authority's models (domain/tasks/README.md, section 4 and domain/tasks/changes.md
//! ; domain/authority-checks.md, section 1.1). It resolves a charter's default for the
//! root, which checks an omitted choice against its charter and authority (domain/tasks/README.md, section 3).
//! The root may check a choice alone against its charter and authority's models at the newest
//! revision, before asking for its batch (domain/tasks/README.md, section 4).
//!
//! Model index `i` is catalogue setting `i + 1` and bit `i` of `Models`; a hole has no
//! efforts and belongs to no charter. For a new choice, effort `e` names the `e`th effort the
//! catalogue row declares; the bound charter must declare that name too
//! (domain/engine/settings-catalogue.md, 1; `../../../docs/design/protocol/configuration-engine.md`, section 1).

pub use jig_domain_contract::ops::{AccountWhy, LlmFault};

use alloc::boxed::Box;
pub use jig_domain_contract::ops::{LlmChoice, LlmLater, ModelEffort, STANDARD_SPEED};

use skein_lib::{List, Name};

use crate::domain::Domain;
use crate::{Authority, Executor, Models, Refusal};

/// Most catalogue rows, the bits of `Models` (`../../../docs/design/protocol/configuration-engine.md`, section 1). A
/// choice's sub-agents name at most this many.
pub const MODELS: u32 = 64;

/// One charter version's models, in charter order; a removal offers none
/// (domain/engine/settings.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CharterModels {
    /// The charter's number.
    pub number: u32,
    pub resumes: bool,
    /// The revision that set this charter value.
    pub revision: u32,
    /// Its configured model indices, at most `MODELS`; none marks a removal.
    pub models: Option<Box<[u8]>>,
    /// Each offered model's declared effort names in order, by position in `models`.
    pub efforts: Box<[Box<[Name<32>]>]>,
    /// The declared speed names for those models, without aliases.
    pub speeds: Box<[DeclaredSpeed]>,
}

/// One model's declared speed name in a charter version.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DeclaredSpeed {
    pub model: u8,
    pub name: Name<32>,
}

impl CharterModels {
    pub(crate) fn efforts_for(&self, model: u8) -> Option<&[Name<32>]> {
        for (index, offered) in self.models.as_deref()?.iter().enumerate() {
            if *offered == model {
                return Some(self.efforts.get(index).expect("aligned charter efforts"));
            }
        }
        None
    }

    pub(crate) fn takes_speed(&self, chosen: ModelEffort) -> bool {
        let Some(name) = chosen.speed else { return true };
        if name.as_bytes() == STANDARD_SPEED {
            return true;
        }
        for speed in &self.speeds {
            if speed.model == chosen.model && speed.name == name {
                return true;
            }
        }
        false
    }
}

/// The latest charter version at or before `revision` (including removals).
pub(crate) fn version(charters: &[CharterModels], charter: u32, revision: u32) -> Option<&CharterModels> {
    let mut found = None;
    let mut latest = 0;
    for version in charters {
        if version.number == charter && version.revision <= revision && version.revision >= latest {
            latest = version.revision;
            found = Some(version);
        }
    }
    found
}

/// Whether `choice` has the shape a task keeps: its sub-agents at most `MODELS`.
#[must_use]
pub(crate) fn valid_shape(choice: &LlmChoice) -> bool {
    let bound = skein_lib::length::usize_of(MODELS);
    choice.subagents.len() <= bound
        && match &choice.later {
            Some(later) => later.subagents.len() <= bound,
            None => true,
        }
}

/// Whether `new`'s choice, if any, has the shape a task keeps; a recurrence checks the rest.
#[must_use]
pub(crate) fn valid_member(new: &crate::New) -> bool {
    match &new.llm {
        Some(choice) => valid_shape(choice),
        None => true,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChoiceSource {
    Fresh,
    Kept,
}

/// Check `choice` for a task run by `executor` within `authority` (domain/tasks/README.md, section 4;
/// domain/authority-checks.md, section 1.1). A refusal names the first model that fails and why. A choice
/// beyond the authority is refused, not proposed: proposing a model's widening comes later.
pub(crate) fn check(
    domain: &Domain,
    executor: Executor,
    revision: u32,
    authority: &Authority,
    choice: &LlmChoice,
    source: ChoiceSource,
) -> Result<(), Refusal> {
    let charter = match executor {
        Executor::Agent { charter } => charter,
        Executor::Procedure { .. } | Executor::Person(_) | Executor::Job { .. } => {
            return Err(Refusal::Llm { model: choice.main.model, why: LlmFault::Procedure });
        }
    };
    match check_agent(domain, charter, revision, authority.models, choice, source) {
        Ok(()) => Ok(()),
        Err(fault) => Err(fault.why),
    }
}

/// A refusal of the exact model choice, including the unsupported speed when named.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChoiceRefusal {
    pub why: Refusal,
    pub speed: Option<Name<32>>,
}

fn choice_refusal(chosen: ModelEffort, why: LlmFault) -> ChoiceRefusal {
    ChoiceRefusal {
        why: Refusal::Llm { model: chosen.model, why },
        speed: if why == LlmFault::Speed { chosen.speed } else { None },
    }
}

fn check_agent(
    domain: &Domain,
    charter: u32,
    revision: u32,
    allowed: Models,
    choice: &LlmChoice,
    source: ChoiceSource,
) -> Result<(), ChoiceRefusal> {
    let version = version(&domain.charters, charter, revision);
    check_models(domain, version, allowed, choice.main, &choice.subagents, source)?;
    if let Some(later) = &choice.later {
        if let Some(version) = version
            && version.resumes
        {
            return Err(choice_refusal(later.main, LlmFault::Charter));
        }
        check_models(domain, version, allowed, later.main, &later.subagents, source)?;
    }
    Ok(())
}

fn check_models(
    domain: &Domain,
    version: Option<&CharterModels>,
    allowed: Models,
    main: ModelEffort,
    subagents: &[ModelEffort],
    source: ChoiceSource,
) -> Result<(), ChoiceRefusal> {
    fits(domain, version, allowed, main, source)?;
    for (at, chosen) in subagents.iter().enumerate() {
        for earlier in subagents.iter().take(at) {
            if earlier.model == chosen.model {
                return Err(choice_refusal(*chosen, LlmFault::Repeated));
            }
        }
        // Each passing entry names another configured model, so the loop ends by `MODELS`.
        fits(domain, version, allowed, *chosen, source)?;
    }
    Ok(())
}

fn fits(
    domain: &Domain,
    version: Option<&CharterModels>,
    allowed: Models,
    chosen: ModelEffort,
    source: ChoiceSource,
) -> Result<(), ChoiceRefusal> {
    let Some(catalogue) = domain.efforts.get(usize::from(chosen.model)) else {
        return Err(choice_refusal(chosen, LlmFault::Unconfigured));
    };
    let fault = choice_refusal(chosen, LlmFault::Effort);
    let name = match chosen.effort {
        Some(index) => {
            let Some(name) = catalogue.get(usize::from(index)) else { return Err(fault) };
            Some(name)
        }
        None => None,
    };
    if source == ChoiceSource::Fresh && name.is_none() && !catalogue.is_empty() {
        return Err(fault);
    }
    let Some(version) = version else {
        return Err(choice_refusal(chosen, LlmFault::Charter));
    };
    let Some(held) = version.efforts_for(chosen.model) else {
        return Err(choice_refusal(chosen, LlmFault::Charter));
    };
    let takes_effort = match source {
        ChoiceSource::Fresh => match name {
            Some(name) => held.contains(name),
            None => held.is_empty(),
        },
        ChoiceSource::Kept => kept_effort_fits(catalogue, held, chosen.effort),
    };
    if !takes_effort {
        return Err(fault);
    }
    if !version.takes_speed(chosen) {
        return Err(choice_refusal(chosen, LlmFault::Speed));
    }
    if !allows(allowed, chosen.model) {
        return Err(choice_refusal(chosen, LlmFault::Authority));
    }
    Ok(())
}

/// A saved positional choice keeps its existing reading, including a model that
/// had no levels when the task was made.
pub(crate) fn kept_effort_fits(catalogue: &[Name<32>], held: &[Name<32>], effort: Option<u8>) -> bool {
    match effort {
        Some(index) => usize::from(index) < catalogue.len(),
        None => catalogue.is_empty() || held.is_empty(),
    }
}

fn allows(models: Models, model: u8) -> bool {
    match 1_u64.checked_shl(u32::from(model)) {
        Some(bit) => models.bits() & bit != 0,
        None => false,
    }
}

/// An unnamed task must have at least one charter model within its authority (domain/tasks/README.md, 3).
pub(crate) fn any_allowed(models: &[u8], allowed: Models) -> bool {
    for model in models {
        if allows(allowed, *model) {
            return true;
        }
    }
    false
}

fn first_effort(domain: &Domain, model: u8) -> Option<u8> {
    let efforts = domain.efforts.get(usize::from(model))?;
    if efforts.is_empty() { None } else { Some(0) }
}

impl Domain {
    /// Check `choice` for an agent task of `charter` within `models`, at the newest
    /// revision, as a batch checks it (domain/tasks/README.md, section 4): each model configured,
    /// named once among the sub-agents, with an allowed effort and speed; each model one
    /// the charter allows and `models` allows. A refusal names the first model that fails.
    pub fn check_llm(&self, charter: u32, models: Models, choice: &LlmChoice) -> Result<(), Refusal> {
        match self.check_llm_with_detail(charter, models, choice) {
            Ok(()) => Ok(()),
            Err(fault) => Err(fault.why),
        }
    }

    /// The same judgement, carrying the exact speed that failed when the model appears more than once.
    pub fn check_llm_with_detail(&self, charter: u32, models: Models, choice: &LlmChoice) -> Result<(), ChoiceRefusal> {
        check_agent(self, charter, self.newest(), models, choice, ChoiceSource::Fresh)
    }

    /// The default LLM choice of an agent task of `charter` within `models`
    /// (domain/tasks/README.md, section 3): main is the first of the charter's models,
    /// in its order, within `models`, and the sub-agents the charter's others within `models`;
    /// each with its model's first declared effort, or the provider's default for a model that
    /// declares none. `None` when the charter is not configured or allows none of `models`.
    #[must_use]
    pub fn default_llm(&self, charter: u32, models: Models) -> Option<LlmChoice> {
        self.default_llm_at(charter, self.newest(), models)
    }

    /// The charter-order choice at a task's own settings revision (domain/tasks/README.md, section 3).
    #[must_use]
    pub fn default_llm_at(&self, charter: u32, revision: u32, models: Models) -> Option<LlmChoice> {
        let configured = self.charter_models(charter, revision)?;
        let mut main = None;
        let mut subagents =
            List::with_capacity(u32::try_from(configured.len()).expect("a charter's models fit `MODELS`"));
        for model in configured {
            if !allows(models, *model) {
                continue;
            }
            // The first effort is the fallback; core applies each charter model's named
            // default (protocol/configuration-engine.md, 1) when it resolves a run's choice.
            let chosen = ModelEffort { model: *model, effort: first_effort(self, *model), speed: None };
            match main {
                None => main = Some(chosen),
                Some(_) => subagents.push(chosen).expect("one per charter model"),
            }
        }
        Some(LlmChoice { later: None, account: None, main: main?, subagents: subagents.into_boxed() })
    }
}

/// Clearing the creator preference keeps the pin; an explicit different account supersedes it
/// only in the admitted amendment (domain/accounts-uses.md, 1.3; domain/tasks/changes.md).
pub(crate) fn replaces_account(kept: Option<u32>, choice: &LlmChoice) -> bool {
    match choice.account {
        Some(account) => kept.is_some() && kept != Some(account),
        None => false,
    }
}
