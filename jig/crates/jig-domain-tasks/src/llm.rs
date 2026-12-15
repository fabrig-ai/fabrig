//! An agent task's LLM choice: its main model and the models its runs' sub-agents may use, each
//! with an effort and a speed (domain/tasks/models.md, 1). Tasks checks a choice as a batch or an amendment is
//! checked: an agent task's only, each model configured, each effort among those its model
//! declares, each model among its charter's and within its authority's models (domain/tasks/README.md, section 4 and domain/tasks/changes.md
//! ; domain/authority-checks.md, section 1.1). It resolves a charter's default for the root
//! (domain/tasks/models.md, 1). Each phase whose main falls to the charter needs a model
//! within the task's authority (domain/tasks/models.md, 7).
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

use jig_domain_contract::settings::{EFFORT_BYTES, EFFORTS};
use skein_lib::{List, Name, Reader, Writer, usize_of};

use crate::domain::Domain;
use crate::{
    Authority, DecidedLlm, DecidedLlmLater, DecidedModel, Executor, Models, Refusal, SAVED_EFFORTS, SavedEffort,
};

/// The bound of a model's configured name (domain/engine/settings-catalogue.md, 1).
pub const MODEL_NAME_BYTES: u32 = 4096;

/// The names a catalogue position denotes in new choices. Charter versions keep their own declarations.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CatalogueModel {
    pub name: Box<[u8]>,
    pub efforts: EffortLevels,
}

/// Most catalogue rows, the bits of `Models` (`../../../docs/design/protocol/configuration-engine.md`, section 1). A
/// choice's sub-agents name at most this many.
pub const MODELS: u32 = 64;

/// One model's declared effort names in order (domain/tasks/README.md, 3).
/// Each name takes its length byte and spelling, without padding to the longest allowed name.
/// The catalogue and each charter version own their own lists.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EffortLevels(Box<[u8]>);

impl EffortLevels {
    /// Pack checked names from the model record. Both the count and each name must fit.
    #[must_use]
    pub fn new(names: &[Box<[u8]>]) -> Self {
        assert!(names.len() <= usize_of(EFFORTS), "effort count fits");
        let mut length = 0_usize;
        for name in names {
            assert!(name.len() <= usize_of(EFFORT_BYTES), "effort name fits");
            let item = name.len().checked_add(1).expect("bounded effort name");
            length = length.checked_add(item).expect("bounded effort bytes");
        }
        let mut out = Writer::new(length);
        for name in names {
            out.put(&[u8::try_from(name.len()).expect("bounded effort name")]).expect("sized effort list");
            out.put(name).expect("sized effort list");
        }
        Self(out.finish())
    }

    #[must_use]
    pub fn empty() -> Self {
        Self(Box::default())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Read the name at a declared position, without allocating.
    #[must_use]
    pub fn get(&self, position: u8) -> Option<Name<32>> {
        if u32::from(position) >= EFFORTS {
            return None;
        }
        let mut reader = Reader::new(&self.0);
        for _ in 0..position {
            let length = reader.u8()?;
            reader.skip(u32::from(length)).expect("packed effort name");
        }
        let length = reader.u8()?;
        let name = reader.bytes(u32::from(length)).expect("packed effort name");
        Some(Name::from_checked(name).expect("bounded effort name"))
    }

    fn contains(&self, name: Name<32>) -> bool {
        let mut reader = Reader::new(&self.0);
        for _ in 0..EFFORTS {
            let Some(length) = reader.u8() else { return false };
            if reader.bytes(u32::from(length)).expect("packed effort name") == name.as_bytes() {
                return true;
            }
        }
        false
    }
}

/// One charter version's orders and the union of its offered models
/// (domain/tasks/models.md, 7; domain/engine/settings-catalogue.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CharterModels {
    /// The charter's number.
    pub number: u32,
    pub resumes: bool,
    /// The revision that set this charter value.
    pub revision: u32,
    /// The first order's configured model indices; none marks a removal.
    pub models: Option<Box<[u8]>>,
    /// The later order, only where the charter's runs can take it.
    pub later: Option<Box<[u8]>>,
    /// Models offered by other lists but not in the first order.
    pub extra: Box<[u8]>,
    /// Each offered model's declared efforts, aligned with `models` then `extra`.
    pub efforts: Box<[EffortLevels]>,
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
    fn first_model(&self) -> Option<u8> {
        self.models.as_deref()?.first().copied()
    }

    /// The first model of the first denied order that supplies an unnamed main (domain/tasks/models.md, 7).
    pub(crate) fn denied_main(&self, allowed: Models, choice: Option<&LlmChoice>) -> Option<u8> {
        let first = self.models.as_deref()?;
        let (first_named, later_named) = match choice {
            Some(choice) => (choice.main.is_some(), choice.for_run(false, self.resumes).main.is_some()),
            None => (false, false),
        };
        if !first_named && !any_allowed(first, allowed) {
            return first.first().copied();
        }
        if !self.resumes && !later_named {
            let later = self.later.as_deref()?;
            if !any_allowed(later, allowed) {
                return later.first().copied();
            }
        }
        None
    }

    pub(crate) fn efforts_for(&self, model: u8) -> Option<&EffortLevels> {
        for (index, offered) in self.models.as_deref()?.iter().chain(&self.extra).enumerate() {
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
    let bound = usize_of(MODELS);
    choice.subagents.as_deref().unwrap_or_default().len() <= bound
        && match &choice.later {
            Some(later) => later.subagents.as_deref().unwrap_or_default().len() <= bound,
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

#[derive(Clone, Copy)]
pub(crate) enum ChoiceSource<'a> {
    Fresh,
    Kept(Option<&'a [SavedEffort]>),
}

/// Check `choice` for a task run by `executor` within `authority` (domain/tasks/README.md, section 4;
/// domain/authority-checks.md, section 1.1). A refusal names the first model that fails and why. A choice
/// beyond the authority is refused, not proposed: proposing a model's widening comes later.
pub(crate) fn check(
    domain: &Domain,
    executor: Executor,
    revision: u32,
    authority: &Authority,
    choice: Option<&LlmChoice>,
    source: ChoiceSource<'_>,
) -> Result<(), Refusal> {
    let charter = match executor {
        Executor::Agent { charter } => charter,
        Executor::Procedure { .. } | Executor::Person(_) | Executor::Job { .. } => {
            return match choice {
                Some(choice) => choice.non_agent(),
                None => Ok(()),
            };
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
    choice: Option<&LlmChoice>,
    source: ChoiceSource<'_>,
) -> Result<(), ChoiceRefusal> {
    let version = version(&domain.charters, charter, revision);
    if let Some(choice) = choice {
        check_named(domain, version, allowed, choice, source)?;
    }
    if let Err(why) = check_left_main(version, allowed, choice) {
        return Err(ChoiceRefusal { why, speed: None });
    }
    Ok(())
}

fn check_named(
    domain: &Domain,
    version: Option<&CharterModels>,
    allowed: Models,
    choice: &LlmChoice,
    source: ChoiceSource<'_>,
) -> Result<(), ChoiceRefusal> {
    if let ChoiceSource::Kept(names) = source
        && (names.is_none() || !SavedEffort::valid_for(Some(choice), names))
        && let Some(chosen) = choice.first_model()
    {
        return Err(choice_refusal(chosen, LlmFault::Effort));
    }
    for (index, group) in choice.groups().into_iter().enumerate() {
        let Some(group) = group else { continue };
        if let ChoiceSource::Fresh = source
            && index != 0
            && choice.named_later().is_some()
            && let Some(version) = version
            && version.resumes
            && let Some(first) = version.first_model()
        {
            let model = match group.selections().next() {
                Some(chosen) => chosen.model,
                None => first,
            };
            return Err(ChoiceRefusal { why: Refusal::Llm { model, why: LlmFault::Charter }, speed: None });
        }
        if let Some(main) = group.main {
            fits(domain, version, allowed, main, source)?;
        }
        let subagents = group.subagents.unwrap_or_default();
        for (at, chosen) in subagents.iter().enumerate() {
            if let ChoiceSource::Fresh = source {
                for earlier in subagents.iter().take(at) {
                    if earlier.model == chosen.model {
                        return Err(choice_refusal(*chosen, LlmFault::Repeated));
                    }
                }
            }
            fits(domain, version, allowed, *chosen, source)?;
        }
    }
    Ok(())
}

fn fits(
    domain: &Domain,
    version: Option<&CharterModels>,
    allowed: Models,
    chosen: ModelEffort,
    source: ChoiceSource<'_>,
) -> Result<(), ChoiceRefusal> {
    let saved = match source {
        ChoiceSource::Fresh => {
            let Some(catalogue) = catalogue_efforts(domain, chosen.model) else {
                return Err(choice_refusal(chosen, LlmFault::Unconfigured));
            };
            match fresh_effort(catalogue, chosen) {
                Ok(saved) => saved,
                Err(why) => return Err(choice_refusal(chosen, why)),
            }
        }
        ChoiceSource::Kept(names) => SavedEffort::entry(names.expect("checked vocabulary"), chosen).copied(),
    };
    let Some(version) = version else {
        return Err(choice_refusal(chosen, LlmFault::Charter));
    };
    let Some(held) = version.efforts_for(chosen.model) else {
        return Err(choice_refusal(chosen, LlmFault::Charter));
    };
    if !takes_effort(held, saved) {
        return Err(choice_refusal(chosen, LlmFault::Effort));
    }
    if !version.takes_speed(chosen) {
        return Err(choice_refusal(chosen, LlmFault::Speed));
    }
    if !allows(allowed, chosen.model) {
        return Err(choice_refusal(chosen, LlmFault::Authority));
    }
    Ok(())
}

pub(crate) fn catalogue_efforts(domain: &Domain, model: u8) -> Option<&EffortLevels> {
    Some(&domain.catalogue.get(usize::from(model))?.efforts)
}

fn fresh_effort(catalogue: &EffortLevels, chosen: ModelEffort) -> Result<Option<SavedEffort>, LlmFault> {
    match chosen.effort {
        Some(position) => Ok(Some(SavedEffort {
            model: chosen.model,
            position: Some(position),
            name: Some(catalogue.get(position).ok_or(LlmFault::Effort)?),
            held_default: false,
        })),
        None if catalogue.is_empty() => Ok(None),
        None => Err(LlmFault::Effort),
    }
}

/// The selected name or absence fits the held declaration, or that record's own effort may be used.
pub(crate) fn takes_effort(held: &EffortLevels, saved: Option<SavedEffort>) -> bool {
    match saved {
        Some(saved) => saved.held_default || takes_name(held, saved.name),
        None => held.is_empty(),
    }
}

pub(crate) fn takes_name(held: &EffortLevels, name: Option<Name<32>>) -> bool {
    match name {
        Some(name) => held.contains(name),
        None => held.is_empty(),
    }
}

/// Freeze a choice checked in this decision, from the very catalogue that admitted it.
pub(crate) fn bind(domain: &Domain, choice: &LlmChoice) -> Box<[SavedEffort]> {
    let mut names = List::with_capacity(SAVED_EFFORTS);
    for group in choice.groups().into_iter().flatten() {
        for chosen in group.selections() {
            let catalogue = catalogue_efforts(domain, chosen.model).expect("admitted model");
            if let Some(saved) = fresh_effort(catalogue, chosen).expect("admitted effort") {
                remember(&mut names, chosen, saved);
            }
        }
    }
    names.into_boxed()
}

/// Freeze the task document's choice while this amendment's binding and catalogue are still current.
pub(crate) fn decided_choice(domain: &Domain, row: &crate::TaskRecord) -> Box<DecidedLlm> {
    let agent = row.agent().expect("only an agent has a new LLM choice");
    let Some(choice) = agent.llm.as_ref() else {
        return Box::new(DecidedLlm { account: None, main: None, subagents: None, later: None });
    };
    let names = agent.effort_names.as_deref().expect("the amendment bound its effort names");
    let first = agent.run.reasons.meets(crate::Reasons::FIRST);
    let resumes =
        version(&domain.charters, agent.charter, row.settings.task).expect("the amendment checked its charter").resumes;
    let group = choice.for_run(first, resumes);
    let main = decided_main(domain, names, group.main);
    let subagents = decided_subagents(domain, names, group.subagents);
    let mut later = None;
    if (first || resumes)
        && let Some(next) = &choice.later
    {
        later = Some(DecidedLlmLater {
            main: decided_main(domain, names, next.main),
            subagents: decided_subagents(domain, names, next.subagents.as_deref()),
        });
    }
    Box::new(DecidedLlm { account: choice.account, main, subagents, later })
}

fn decided_main(domain: &Domain, names: &[SavedEffort], main: Option<ModelEffort>) -> Option<DecidedModel> {
    Some(decided_model(domain, names, main?))
}

fn decided_subagents(
    domain: &Domain,
    names: &[SavedEffort],
    subagents: Option<&[ModelEffort]>,
) -> Option<Box<[DecidedModel]>> {
    let subagents = subagents?;
    let mut selected = List::with_capacity(u32::try_from(subagents.len()).expect("bounded sub-agents"));
    for item in subagents {
        selected.push(decided_model(domain, names, *item)).expect("one per selection");
    }
    Some(selected.into_boxed())
}

fn decided_model(domain: &Domain, names: &[SavedEffort], chosen: ModelEffort) -> DecidedModel {
    DecidedModel {
        model: domain.catalogue.get(usize::from(chosen.model)).expect("admitted model").name.clone(),
        effort: name(names, chosen),
        speed: chosen.speed,
    }
}

pub(crate) fn remember(names: &mut List<SavedEffort>, chosen: ModelEffort, saved: SavedEffort) {
    if SavedEffort::entry(names.as_slice(), chosen).is_none() {
        names.push(saved).expect("one key per bounded selection");
    }
}

/// Neither an index reorder nor an allowance to fall back changes the selected name or absence.
pub(crate) fn same_choice(
    old: &LlmChoice,
    old_names: &[SavedEffort],
    new: &LlmChoice,
    new_names: &[SavedEffort],
) -> bool {
    if old.account != new.account {
        return false;
    }
    for (old, new) in old.groups().into_iter().zip(new.groups()) {
        match (old, new) {
            (None, None) => {}
            (Some(old), Some(new)) => {
                let same_subagents = match (old.subagents, new.subagents) {
                    (Some(old), Some(new)) => old.len() == new.len(),
                    (None, None) => true,
                    (Some(_), None) | (None, Some(_)) => false,
                };
                if old.main.is_some() != new.main.is_some() || !same_subagents {
                    return false;
                }
                for (old, new) in old.selections().zip(new.selections()) {
                    if old.model != new.model || old.speed != new.speed || name(old_names, old) != name(new_names, new)
                    {
                        return false;
                    }
                }
            }
            (Some(_), None) | (None, Some(_)) => return false,
        }
    }
    true
}

fn name(names: &[SavedEffort], chosen: ModelEffort) -> Option<Name<32>> {
    SavedEffort::entry(names, chosen)?.name
}

fn allows(models: Models, model: u8) -> bool {
    match 1_u64.checked_shl(u32::from(model)) {
        Some(bit) => models.bits() & bit != 0,
        None => false,
    }
}

/// A phase supplying the main must have a model within the task's authority.
fn any_allowed(models: &[u8], allowed: Models) -> bool {
    for model in models {
        if allows(allowed, *model) {
            return true;
        }
    }
    false
}

fn first_effort(domain: &Domain, model: u8) -> Option<u8> {
    let efforts = catalogue_efforts(domain, model)?;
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
        check_agent(self, charter, self.newest(), models, Some(choice), ChoiceSource::Fresh)
    }

    /// The default LLM choice of an agent task of `charter` within `models`
    /// (domain/tasks/models.md, 7): main is the first model of the first order within `models`,
    /// and the sub-agents the others of that order within `models`;
    /// each with its model's first declared effort, or the provider's default for a model that
    /// declares none. `None` when the charter is not configured or allows none of `models`.
    #[must_use]
    pub fn default_llm(&self, charter: u32, models: Models) -> Option<LlmChoice> {
        self.default_llm_at(charter, self.newest(), models, false)
    }

    /// The allowed candidates in one phase's order at the selected revision, expressed as
    /// main then alternatives. Explicit sub-agent lists are selected separately by the core.
    #[must_use]
    pub fn default_llm_at(&self, charter: u32, revision: u32, models: Models, later: bool) -> Option<LlmChoice> {
        let version = version(&self.charters, charter, revision)?;
        let configured = if later { version.later.as_deref()? } else { version.models.as_deref()? };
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
        Some(LlmChoice { later: None, account: None, main: Some(main?), subagents: Some(subagents.into_boxed()) })
    }

    /// Check the mains of a task with no choice (domain/tasks/models.md, 7).
    pub fn check_default_llm(&self, charter: u32, revision: u32, allowed: Models) -> Result<(), Refusal> {
        self.check_left_main(charter, revision, allowed, None)
    }

    /// Check only a main left to the charter. An unknown charter is left to the executor check
    /// (domain/tasks/models.md, 7).
    pub fn check_left_main(
        &self,
        charter: u32,
        revision: u32,
        allowed: Models,
        choice: Option<&LlmChoice>,
    ) -> Result<(), Refusal> {
        check_left_main(version(&self.charters, charter, revision), allowed, choice)
    }
}

fn check_left_main(
    version: Option<&CharterModels>,
    allowed: Models,
    choice: Option<&LlmChoice>,
) -> Result<(), Refusal> {
    if let Some(version) = version
        && let Some(model) = version.denied_main(allowed, choice)
    {
        return Err(Refusal::Llm { model, why: LlmFault::Authority });
    }
    Ok(())
}

/// Clearing the creator preference keeps the pin; an explicit different account supersedes it
/// only in the admitted amendment (domain/accounts-uses.md, 1.3; domain/tasks/changes.md).
pub(crate) fn replaces_account(kept: Option<u32>, choice: &LlmChoice) -> bool {
    match choice.account {
        Some(account) => kept.is_some() && kept != Some(account),
        None => false,
    }
}
