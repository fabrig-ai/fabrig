//! A task's named or current default LLM choice (domain/tasks/README.md, section 3;
//! domain/engine/executors.md, 1).

pub use jig_domain_core_vocabulary::runs::llm::*;

use alloc::boxed::Box;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{List, Name, bytes};

use crate::documents::task_tree::{TaskLlm, TaskLlmGroup, TaskModel};
use crate::settings::{self, NamedOrders};
use crate::{CarriedModels, Charter, Core, Model, RunPolicy, Settings};

#[derive(Debug)]
pub(crate) struct Beyond {
    pub number: u32,
    pub model: Model,
    pub withdrawn: bool,
}

impl Core {
    /// Check each agent task's named or omitted choice (domain/tasks/README.md, section 3),
    /// and the members of a recurring task's template, which tasks makes each occurrence from.
    /// A task given none must have an authorized main in each order it can take.
    #[expect(clippy::result_large_err, reason = "the refusal keeps tasks' exact problem for the creator")]
    pub(crate) fn resolve_llm(
        &self,
        limits: &crate::Limits,
        batch: &[tasks::New],
        bindings: &[Option<tasks::CharterBinding>],
    ) -> Result<(), tasks::Problem> {
        let mut links = List::with_capacity(u32::try_from(batch.len()).expect("bounded batch"));
        for new in batch {
            links
                .push(tasks::PayerLink { task: new.number, funder: new.funder })
                .expect("one financial link per member");
        }
        for (at, new) in batch.iter().enumerate() {
            let number = new.number;
            let executor = tasks::bound_executor(new.executor, bindings, at);
            self.default_llm(new, executor, number, links.as_slice(), None)?;
            if let Some(template) = &new.recurring {
                let bindings = self.bind_batch(limits, None, &template.batch, None)?;
                for (at, member) in template.batch.iter().enumerate() {
                    let executor = tasks::bound_executor(member.executor, &bindings, at);
                    self.default_llm(member, executor, number, &[], Some(tasks::Payer::Project(new.project)))?;
                }
            }
        }
        Ok(())
    }

    #[expect(clippy::result_large_err, reason = "the refusal keeps tasks' exact problem for the creator")]
    fn default_llm(
        &self,
        new: &tasks::New,
        executor: tasks::Executor,
        number: u64,
        links: &[tasks::PayerLink],
        occurrence_payer: Option<tasks::Payer>,
    ) -> Result<(), tasks::Problem> {
        if let Err(why) = super::account_preference::executor(executor, new.llm.as_ref()) {
            return Err(tasks::Problem::new(Some(number), why));
        }
        let charter = match executor {
            tasks::Executor::Agent { charter } => charter,
            tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) | tasks::Executor::Job { .. } => {
                return Ok(());
            }
        };
        if let Some(choice) = &new.llm {
            if choice.account.is_some() {
                let payer = occurrence_payer
                    .or(self.tasks.prospective_payer(new.funder, links))
                    .ok_or(tasks::Problem::new(Some(number), tasks::Refusal::Funding))?;
                if let Err(why) = self.account_preference(Some(choice), payer, new.project, None) {
                    return Err(tasks::Problem::new(Some(number), why));
                }
            }
            return Ok(());
        }
        if let Err(why) = self.tasks.check_default_llm(charter, self.tasks.newest(), new.authority.models) {
            return Err(tasks::Problem::new(Some(number), why));
        }
        Ok(())
    }

    /// Which models and retained tokens the next run takes, before resolving efforts.
    /// A default choice selects the first usable main (domain/accounts-uses.md, 1.3).
    pub(crate) fn next_llm(&self, row: &tasks::TaskRecord) -> Option<tasks::LlmChoice> {
        self.task_llm(row, row.settings.run.unwrap_or(row.settings.task), true)
    }

    /// The document reads the task revision, not the prepared run’s pin. A task given none
    /// names no model when no candidate serves it (domain/accounts-uses.md, 1.3).
    pub(crate) fn document_llm(&self, row: &tasks::TaskRecord) -> Option<TaskLlm> {
        let agent = row.agent()?;
        let revision = row.settings.task;
        let choice = self.task_llm(row, revision, false)?;
        let policy = match self.charter_at(agent.charter, revision) {
            Some(charter) => Some(&charter.policy),
            None => None,
        };
        let archived = if let tasks::Phase::Ended(_) = row.phase { row.effort_names().is_some() } else { false };
        let mut selection = Selection {
            settings: self.settings.configured(),
            policy,
            efforts: Efforts::of(row),
            later: false,
            named: None,
        };
        if let Some(policy) = policy {
            selection.later = policy.takes_later(agent.run.reasons.meets(tasks::Reasons::FIRST));
        }
        let first = selection.document_group(choice.main, &choice.subagents, archived)?;
        let mut later = None;
        if let Some(group) = choice.later {
            later = Some(selection.document_group(group.main, &group.subagents, archived)?);
        } else if agent.llm.is_none()
            && !selection.later
            && let Some(policy) = policy
            && policy.takes_later(false)
            && let Some(group) = self.phase_llm(row, revision, policy, true, false)
        {
            selection.later = true;
            later = selection.document_group(group.main, &group.subagents, archived);
        }
        Some(TaskLlm { first, later, account: choice.account })
    }

    fn task_llm(&self, row: &tasks::TaskRecord, revision: u32, fallback: bool) -> Option<tasks::LlmChoice> {
        let agent = row.agent()?;
        let charter = agent.charter;
        if let Some(choice) = &agent.llm {
            let resumes = match self.charter_at(charter, revision) {
                Some(charter) => charter.policy.resume,
                None => true,
            };
            let (main, subagents, later) = choice.for_run(agent.run.reasons.meets(tasks::Reasons::FIRST), resumes);
            return Some(tasks::LlmChoice {
                account: choice.account,
                main,
                subagents: subagents.into(),
                later: later.cloned(),
            });
        }
        let policy = &self.charter_at(charter, revision)?.policy;
        let later = policy.takes_later(agent.run.reasons.meets(tasks::Reasons::FIRST));
        self.phase_llm(row, revision, policy, later, fallback)
    }

    fn phase_llm(
        &self,
        row: &tasks::TaskRecord,
        revision: u32,
        policy: &RunPolicy,
        later: bool,
        fallback: bool,
    ) -> Option<tasks::LlmChoice> {
        let agent = row.agent()?;
        let allowed = row.authority.models;
        let mut choice = self.tasks.default_llm_at(agent.charter, revision, allowed, later)?;
        let payer = self.tasks.payer(row.number)?;
        let subagents = policy.phase_subagents(later);
        // With one candidate the account ladder cannot change the run's main.
        // The document still probes whether an account serves it.
        if !fallback || !choice.subagents.is_empty() {
            let candidates = candidates(&choice);
            let selected = self.phase_main(row, payer, policy, later, candidates.as_slice());
            if !fallback && selected.is_none() {
                return None;
            }
            choice.main = selected.unwrap_or(choice.main);
            if subagents.is_none() {
                return Some(with_main(choice, candidates.as_slice()));
            }
        }
        if let Some(subagents) = subagents {
            choice.subagents = self.phase_subagents(allowed, subagents);
        }
        Some(choice)
    }

    fn phase_subagents(&self, allowed: tasks::Models, subagents: &[Model]) -> Box<[tasks::ModelEffort]> {
        let mut chosen = List::with_capacity(u32::try_from(subagents.len()).expect("bounded sub-agents"));
        let rows = &self.settings.configured().models;
        for model in subagents {
            let Some(index) = settings::charters::position(rows, model) else { continue };
            if allowed.bits() & 1_u64.checked_shl(u32::from(index)).expect("catalogue position") != 0 {
                chosen.push(tasks::ModelEffort { model: index, effort: None, speed: None }).expect("one per model");
            }
        }
        chosen.into_boxed()
    }

    fn phase_main(
        &self,
        row: &tasks::TaskRecord,
        payer: tasks::Payer,
        policy: &RunPolicy,
        later: bool,
        candidates: &[tasks::ModelEffort],
    ) -> Option<tasks::ModelEffort> {
        let agent = row.agent()?;
        let coverage = self.account_coverage(payer, Some(row.project));
        let mut kept_provider = None;
        if let Some(kept) = agent.kept_account
            && let Some(account) = self.accounts.account(kept)
        {
            for proof in &coverage {
                if proof.account == kept && proof.serves {
                    kept_provider = Some(account.provider());
                }
            }
        }
        let mut kept = None;
        let mut usable = None;
        let mut serving = None;
        for candidate in candidates {
            let name = &self.settings.configured().models.get(usize::from(candidate.model))?.name;
            let model = in_order(policy, later, name)?;
            let Some(provider) = self.provider(model) else { continue };
            if kept_provider == Some(provider) {
                kept = Some(*candidate);
                break;
            }
            if usable.is_none()
                && self.model_readiness(payer, coverage.as_slice(), model).0 == crate::documents::Readiness::Usable
            {
                usable = Some(*candidate);
            }
            if usable.is_none() && serving.is_none() {
                let accounts = self.accounts.candidates(
                    super::coverage::payer(payer),
                    provider,
                    self.settings.configured().model_ways(model),
                    None,
                    None,
                    coverage.as_slice(),
                );
                for account in &accounts {
                    if self.account_allows(*account, model) {
                        serving = Some(*candidate);
                        break;
                    }
                }
            }
        }
        kept.or(usable).or(serving)
    }

    /// A template's observation of the first offered charter candidate (domain/engine/views.md, 1).
    pub(crate) fn preview_llm(
        &self,
        charter: u32,
        revision: u32,
        models: tasks::Models,
        payer: tasks::Payer,
        project: u32,
    ) -> Option<tasks::LlmChoice> {
        let policy = &self.charter_at(charter, revision)?.policy;
        let mut choice = self.tasks.default_llm_at(charter, revision, models, false)?;
        let candidates = candidates(&choice);
        let offer = self.offer(payer, project, models);
        for candidate in &candidates {
            for offered in &offer {
                if offered.model == candidate.model {
                    choice.main = *candidate;
                    choice.account = None;
                    return Some(defaults(self.settings.configured(), policy, choice, candidates.as_slice()));
                }
            }
        }
        None
    }

    /// The policy a run of `task` uses: its charter's, running its LLM choice's models, each the
    /// charter's model of that configured name with its chosen effort and speed (domain/engine/executors.md,
    /// 1). A claimed run's model selection is independent of changes to the task's next choice.
    pub(crate) fn chosen_policy(&self, task: u64) -> RunPolicy {
        let row = self.tasks.task(task).expect("live agent task");
        let charter = self.charter_of(task);
        let policy = &charter.policy;
        if row.settings.run.is_some()
            && let Some(models) = self.runs.prepared_models(task)
        {
            return models.policy(policy);
        }
        let reasons = row.agent().expect("live agent task").run.reasons;
        let selection = Selection {
            settings: self.settings.configured(),
            policy: Some(policy),
            efforts: Efforts::of(row),
            later: policy.takes_later(reasons.meets(tasks::Reasons::FIRST)),
            named: self.named_orders_at(charter.number, settings::charters::run_charter_revision(row)),
        };
        let chosen = match self.next_llm(row) {
            Some(choice) => selection.chosen(&choice),
            None => None,
        };
        match chosen {
            Some(chosen) => chosen,
            None => policy.clone(),
        }
    }

    pub(crate) fn remember_prepared_models(&mut self, task: u64, selected: &RunPolicy) {
        let models = PreparedModels::new(&self.charter_of(task).policy, selected);
        self.runs.keep_prepared_models(task, models);
    }

    /// Models the run can give by name rather than carry in its charter.
    pub(crate) fn beyond(&self, task: u64) -> List<Beyond> {
        let policy = self.chosen_policy(task);
        let row = self.tasks.task(task).expect("live agent task");
        let bindings =
            if let tasks::Phase::Active(tasks::Active::Claimed { attempt } | tasks::Active::Running { attempt }) =
                row.phase
                && let Some(proof) = self.runs.proof(task)
                && proof.attempt == attempt
            {
                Some(proof.accounts.as_ref())
            } else {
                None
            };
        let charter = self.charter_of(task);
        let current = self.settings.current();
        let Some(made) = current.made_charter(charter.number, false, &[]) else { return List::with_capacity(0) };
        if !made.rest || !gives_beyond(&charter.policy) {
            return List::with_capacity(0);
        }
        let catalogue = settings::catalogue::overlay(current, false, &[]);
        let named = self.current_named(&made, &catalogue);
        let later = self.run_phase(task, &charter.policy);
        self.split_models(&policy, PhaseModels::projection(named.as_ref(), later), &catalogue, bindings).1
    }

    /// The run's phase, from the kept reasons and its revision's policy.
    fn run_phase(&self, task: u64, policy: &RunPolicy) -> bool {
        let row = self.tasks.task(task).expect("live agent task");
        let agent = row.agent().expect("live agent task");
        policy.takes_later(agent.run.reasons.meets(tasks::Reasons::FIRST))
    }

    pub(super) fn run_phase_models<'a>(&self, task: u64, charter: &'a Charter) -> PhaseModels<'a> {
        let row = self.tasks.task(task).expect("live agent task");
        let named = self.named_orders_at(charter.number, settings::charters::run_charter_revision(row));
        PhaseModels { policy: &charter.policy, named, later: self.run_phase(task, &charter.policy) }
    }

    /// Project the admitted policy, after its alternatives and accounts have been selected.
    pub(crate) fn carried_models(&self, task: u64, policy: &RunPolicy) -> CarriedModels {
        let charter = self.charter_of(task);
        if policy.alternatives.is_empty() || !charter.rest || !gives_beyond(&charter.policy) {
            return CarriedModels::Named { omitted: 0, more: false };
        }
        let current = self.settings.current();
        let catalogue = settings::catalogue::overlay(current, false, &[]);
        let legacy;
        let lists = if has_phase_lists(&charter.policy) {
            Some(self.run_phase_models(task, charter))
        } else {
            // A charter with neither phase member projects from the current overlay.
            let Some(made) = current.made_charter(charter.number, false, &[]) else {
                return CarriedModels::Named { omitted: 0, more: false };
            };
            if !made.rest {
                return CarriedModels::Named { omitted: 0, more: false };
            }
            legacy = self.current_named(&made, &catalogue);
            PhaseModels::projection(legacy.as_ref(), false)
        };
        let (omitted, beyond) = self.split_models(policy, lists, &catalogue, None);
        let mut more = false;
        for model in &beyond {
            more |= !model.withdrawn;
        }
        CarriedModels::Named { omitted, more }
    }

    fn current_named(&self, made: &Charter, catalogue: &[settings::CatalogueModel]) -> Option<Charter> {
        let limits = self.config.wait_limits();
        let named = settings::charters::named(made, catalogue, limits);
        if named.is_none() && has_phase_lists(&made.policy) {
            // An empty named order does not empty the phase's other lists.
            return Some(settings::charters::for_room(made, catalogue, limits));
        }
        named
    }

    fn split_models(
        &self,
        policy: &RunPolicy,
        lists: Option<PhaseModels<'_>>,
        catalogue: &[settings::CatalogueModel],
        bindings: Option<&[jig_domain_authority::AccountBinding]>,
    ) -> (u64, List<Beyond>) {
        let count = u32::try_from(policy.alternatives.len()).expect("bounded alternatives");
        let mut result = List::with_capacity(count);
        let mut omitted = 0;
        for (position, model) in policy.alternatives.iter().enumerate() {
            let named = match lists {
                Some(lists) => lists.names(&model.name),
                None => false,
            };
            if !named {
                let bit = u32::try_from(position).expect("bounded alternative position");
                omitted |= 1_u64.checked_shl(bit).expect("at most 64 alternatives");
            }
        }
        // Catalogue rows are in number order. The model record is held by the run.
        for entry in catalogue {
            for (position, model) in policy.alternatives.iter().enumerate() {
                let bit = u32::try_from(position).expect("bounded alternative position");
                if omitted & 1_u64.checked_shl(bit).expect("at most 64 alternatives") != 0
                    && model.name == entry.model.name
                    && model.name != policy.model.name
                    && self.bound_alternative(model, &policy.model, bindings)
                {
                    result
                        .push(Beyond { number: entry.number, model: model.clone(), withdrawn: entry.withdrawn })
                        .expect("one model per catalogue number");
                }
            }
        }
        (omitted, result)
    }

    fn bound_alternative(
        &self,
        model: &Model,
        main: &Model,
        bindings: Option<&[jig_domain_authority::AccountBinding]>,
    ) -> bool {
        let Some(bindings) = bindings else { return true };
        for binding in bindings {
            if model.provider == binding.provider {
                let Some(fact) = self.accounts.source(binding.source) else { return false };
                return self.model_source_matches(model, main, fact.kind);
            }
        }
        false
    }
}

/// The selected records, efforts and speeds by position **within the held charter version**.
/// The live claim needs no copy of that version's model bytes. Keep the
/// charter record before account binding so claim checks can still see its ways
/// (domain/engine/settings.md, 3 and 4).
#[derive(Hash, Debug)]
pub(super) struct PreparedModels {
    main: PreparedModel,
    alternatives: Box<[PreparedModel]>,
}

#[derive(Hash, Debug)]
struct PreparedModel {
    model: u16,
    effort: Option<u8>,
    speed: Option<u8>,
}

impl PreparedModels {
    fn new(charter: &RunPolicy, selected: &RunPolicy) -> Self {
        let mut alternatives = List::with_capacity(u32::try_from(selected.alternatives.len()).expect("bounded models"));
        for model in &selected.alternatives {
            alternatives.push(PreparedModel::new(charter, model)).expect("selection fits its length");
        }
        Self { main: PreparedModel::new(charter, &selected.model), alternatives: alternatives.into_boxed() }
    }

    fn policy(&self, charter: &RunPolicy) -> RunPolicy {
        let mut alternatives = List::with_capacity(u32::try_from(self.alternatives.len()).expect("bounded models"));
        for model in &self.alternatives {
            alternatives.push(model.read(charter)).expect("selection fits its length");
        }
        let mut policy = charter.clone();
        policy.model = self.main.read(charter);
        policy.alternatives = alternatives.into_boxed();
        policy.subagents = None;
        policy.later = None;
        policy
    }
}

impl PreparedModel {
    fn new(charter: &RunPolicy, chosen: &Model) -> Self {
        let model = model_index(charter, &chosen.name).expect("prepared model from the held charter");
        let record = version_model(charter, model);
        let effort = match &chosen.effort {
            Some(name) => Some(effort_index(&record.efforts, name).expect("prepared effort from the held record")),
            None => None,
        };
        let mut speed = None;
        if let Some(name) = &chosen.speed {
            for (at, declared) in record.speeds.iter().enumerate() {
                if declared.name == *name {
                    speed = Some(u8::try_from(at).expect("bounded speeds"));
                    break;
                }
            }
            assert!(speed.is_some(), "prepared speed from the held record");
        }
        Self { model, effort, speed }
    }

    fn read(&self, charter: &RunPolicy) -> Model {
        let mut model = version_model(charter, self.model).clone();
        model.effort = match self.effort {
            Some(effort) => Some(model.efforts.get(usize::from(effort)).expect("pinned effort").clone()),
            None => None,
        };
        model.speed = match self.speed {
            Some(speed) => Some(model.speeds.get(usize::from(speed)).expect("pinned speed").name.clone()),
            None => None,
        };
        model
    }
}

fn model_index(policy: &RunPolicy, name: &[u8]) -> Option<u16> {
    for (at, model) in policy.model_lists().into_iter().flatten().enumerate() {
        if model.name.as_ref() == name {
            return Some(u16::try_from(at).expect("bounded charter lists"));
        }
    }
    None
}

fn version_model(policy: &RunPolicy, model: u16) -> &Model {
    policy.model_lists().into_iter().flatten().nth(usize::from(model)).expect("pinned model")
}

fn in_order<'a>(policy: &'a RunPolicy, later: bool, name: &[u8]) -> Option<&'a Model> {
    let (main, alternatives) = policy.order(later);
    if main.name.as_ref() == name { Some(main) } else { in_list(alternatives, name) }
}

#[expect(clippy::manual_find, reason = "the strict subset iterates without a closure")]
fn in_list<'a>(models: &'a [Model], name: &[u8]) -> Option<&'a Model> {
    for model in models {
        if model.name.as_ref() == name {
            return Some(model);
        }
    }
    None
}

pub(super) fn candidates(choice: &tasks::LlmChoice) -> List<tasks::ModelEffort> {
    let count = choice.subagents.len().checked_add(1).expect("bounded charter order");
    let mut candidates = List::with_capacity(u32::try_from(count).expect("bounded charter order"));
    candidates.push(choice.main).expect("charter main");
    for candidate in &choice.subagents {
        candidates.push(*candidate).expect("charter models");
    }
    candidates
}

fn with_main(mut choice: tasks::LlmChoice, candidates: &[tasks::ModelEffort]) -> tasks::LlmChoice {
    let count = candidates.len().saturating_sub(1);
    let mut others = List::with_capacity(u32::try_from(count).expect("bounded charter alternatives"));
    for candidate in candidates {
        if candidate.model != choice.main.model {
            others.push(*candidate).expect("charter alternatives");
        }
    }
    choice.subagents = others.into_boxed();
    choice
}

/// Template previews are still expressed in their input catalogue's positions.
pub(super) fn defaults(
    settings: &Settings,
    policy: &RunPolicy,
    choice: tasks::LlmChoice,
    candidates: &[tasks::ModelEffort],
) -> tasks::LlmChoice {
    let mut choice = with_main(choice, candidates);
    preview_effort(settings, policy, &mut choice.main);
    for candidate in &mut choice.subagents {
        preview_effort(settings, policy, candidate);
    }
    choice
}

/// A party's LLM choice as tasks keeps it, models and efforts by position and speeds by name.
/// Tasks checks it when it makes or amends the task (domain/tasks/README.md, section 3).
pub(crate) fn choice(value: Option<&people::LlmChoice>) -> Option<tasks::LlmChoice> {
    let value = value?;
    let later = match &value.later {
        Some(later) => {
            Some(tasks::LlmLater { main: model_effort(later.main), subagents: model_efforts(&later.subagents) })
        }
        None => None,
    };
    Some(tasks::LlmChoice {
        later,
        account: value.account,
        main: model_effort(value.main),
        subagents: model_efforts(&value.subagents),
    })
}

fn model_efforts(values: &[people::ModelEffort]) -> Box<[tasks::ModelEffort]> {
    let mut result = List::with_capacity(u32::try_from(values.len()).expect("people bounds sub-agents"));
    for value in values {
        result.push(model_effort(*value)).expect("same number of sub-agents");
    }
    result.into_boxed()
}

fn model_effort(value: people::ModelEffort) -> tasks::ModelEffort {
    tasks::ModelEffort { model: value.model, effort: value.effort, speed: value.speed }
}

#[derive(Clone, Copy)]
enum Efforts<'a> {
    Charter,
    Kept(&'a [tasks::SavedEffort]),
    Unbound,
}

impl Efforts<'_> {
    fn of(row: &tasks::TaskRecord) -> Efforts<'_> {
        match (row.llm(), row.effort_names()) {
            (None, _) => Efforts::Charter,
            (Some(_), Some(names)) => Efforts::Kept(names),
            (Some(_), None) => Efforts::Unbound,
        }
    }

    /// An error means the selection is not known or cannot be taken.
    fn resolve(self, chosen: tasks::ModelEffort, held: Option<&Model>) -> Result<Option<Name<32>>, ()> {
        match self {
            Self::Charter => Ok(effort_name(held.ok_or(())?.default_effort())),
            Self::Unbound => {
                // An ended record without saved names cannot prove what a position meant.
                if chosen.effort.is_some() {
                    return Err(());
                }
                match held {
                    Some(held) if !held.efforts.is_empty() => Err(()),
                    Some(_) | None => Ok(None),
                }
            }
            Self::Kept(names) => {
                let (name, fallback) = match tasks::SavedEffort::entry(names, chosen) {
                    Some(entry) => (entry.name, entry.held_default),
                    None if chosen.effort.is_none() => (None, false),
                    None => return Err(()),
                };
                let Some(held) = held else {
                    // Without a held record, ended history can show the saved choice,
                    // not what any past run took from its charter.
                    return Ok(name);
                };
                let takes = match name {
                    Some(name) => effort_index(&held.efforts, name.as_bytes()).is_some(),
                    None => held.efforts.is_empty(),
                };
                if takes {
                    Ok(name)
                } else if fallback {
                    Ok(effort_name(held.effort.as_deref()))
                } else {
                    Err(())
                }
            }
        }
    }
}

fn effort_name(value: Option<&[u8]>) -> Option<Name<32>> {
    match value {
        Some(value) => Some(Name::from_checked(value).expect("checked effort name")),
        None => None,
    }
}

fn has_phase_lists(policy: &RunPolicy) -> bool {
    policy.later.is_some() || policy.subagents.is_some()
}

/// A charter with neither phase member keeps model reads independent of the sub-agent tool grant.
pub(super) fn gives_beyond(policy: &RunPolicy) -> bool {
    policy.agents || !has_phase_lists(policy)
}

/// A phase's named order and explicit sub-agents (domain/tasks/models.md, 6).
#[derive(Clone, Copy)]
pub(super) struct PhaseModels<'a> {
    policy: &'a RunPolicy,
    named: Option<NamedOrders>,
    later: bool,
}

impl<'a> PhaseModels<'a> {
    fn projection(charter: Option<&'a Charter>, later: bool) -> Option<Self> {
        Some(Self { policy: &charter?.policy, named: None, later })
    }

    pub(super) fn names(self, name: &[u8]) -> bool {
        self.named_model(self.later, name).is_some()
    }

    fn named_model(self, later: bool, name: &[u8]) -> Option<&'a Model> {
        let (main, alternatives) = self.policy.order(later);
        let count = match self.named {
            Some(orders) => usize::from(if later { orders.later.unwrap_or(orders.first) } else { orders.first }),
            None => usize::MAX,
        };
        for model in core::iter::once(main).chain(alternatives.iter()).take(count) {
            if model.name.as_ref() == name {
                return Some(model);
            }
        }
        in_list(self.policy.phase_subagents(later).unwrap_or(&[]), name)
    }
}

struct Selection<'a> {
    settings: &'a Settings,
    policy: Option<&'a RunPolicy>,
    efforts: Efforts<'a>,
    later: bool,
    named: Option<NamedOrders>,
}

impl Selection<'_> {
    fn chosen(&self, choice: &tasks::LlmChoice) -> Option<RunPolicy> {
        let main = self.model(choice.main, false)?;
        let mut alternatives = List::with_capacity(u32::try_from(choice.subagents.len()).expect("bounded sub-agents"));
        for subagent in &choice.subagents {
            alternatives.push(self.model(*subagent, true)?).expect("same capacity");
        }
        let mut chosen = self.policy?.clone();
        chosen.model = main;
        chosen.alternatives = alternatives.into_boxed();
        chosen.subagents = None;
        chosen.later = None;
        Some(chosen)
    }

    fn held_model(&self, name: &[u8], subagent: bool) -> Option<&Model> {
        let policy = self.policy?;
        match self.efforts {
            Efforts::Charter => {
                if subagent && let Some(models) = policy.phase_subagents(self.later) {
                    return in_list(models, name);
                }
                in_order(policy, self.later, name)
            }
            Efforts::Kept(_) | Efforts::Unbound => {
                for list in policy.model_lists() {
                    if let Some(model) = in_list(list, name) {
                        return Some(model);
                    }
                }
                None
            }
        }
    }

    fn model(&self, chosen: tasks::ModelEffort, subagent: bool) -> Option<Model> {
        let configured = self.settings.models.get(usize::from(chosen.model))?;
        let held = self.held_model(&configured.name, subagent)?;
        let effort =
            self.efforts.resolve(chosen, Some(held)).expect("the live choice fits its held effort declaration");
        let mut model = held.clone();
        model.effort = match effort {
            Some(effort) => Some(bytes::copy_of(effort.as_bytes())),
            None => None,
        };
        if let Some(speed) = chosen.speed {
            let name = speed.as_bytes();
            if name == tasks::STANDARD_SPEED {
                model.speed = None;
            } else {
                model.speed = Some(model.speed_named(name)?.name.clone());
            }
        } else if let Efforts::Kept(_) | Efforts::Unbound = self.efforts {
            let policy = self.policy?;
            let lists = PhaseModels { policy, named: self.named, later: self.later };
            let mut speed_from = lists.named_model(self.later, &model.name);
            if speed_from.is_none() && policy.later.is_some() {
                speed_from = lists.named_model(!self.later, &model.name);
            }
            if let Some(record) = speed_from {
                model.speed.clone_from(&record.speed);
            }
        }
        Some(model)
    }

    fn document_group(
        &self,
        main: tasks::ModelEffort,
        subagents: &[tasks::ModelEffort],
        archived: bool,
    ) -> Option<TaskLlmGroup> {
        let main = self.document_model(main, false, archived)?;
        let mut shown = List::with_capacity(u32::try_from(subagents.len()).expect("bounded sub-agents"));
        for subagent in subagents {
            shown.push(self.document_model(*subagent, true, archived)?).expect("same capacity");
        }
        Some(TaskLlmGroup { main, subagents: shown.into_boxed() })
    }

    fn document_model(&self, chosen: tasks::ModelEffort, subagent: bool, archived: bool) -> Option<TaskModel> {
        let held = match self.settings.models.get(usize::from(chosen.model)) {
            Some(configured) if !configured.is_hole() => self.held_model(&configured.name, subagent),
            // A stock return leaves ended choices at their recorded number. The
            // saved name can still be read even when the catalogue has a hole.
            Some(_) | None if archived => None,
            Some(_) | None => return None,
        };
        let effort = self.efforts.resolve(chosen, held).ok()?;
        Some(TaskModel { model: chosen.model, effort, speed: chosen.speed })
    }
}

/// A template preview uses the catalogue position of the charter model’s default.
fn preview_effort(settings: &Settings, policy: &RunPolicy, choice: &mut tasks::ModelEffort) {
    let Some(configured) = settings.models.get(usize::from(choice.model)) else { return };
    let Some(model) = charter_model(policy, &configured.name) else { return };
    choice.effort = match model.default_effort() {
        Some(effort) => effort_index(&configured.efforts, effort),
        None => None,
    };
}

fn effort_index(efforts: &[Box<[u8]>], name: &[u8]) -> Option<u8> {
    for (at, effort) in efforts.iter().enumerate() {
        if effort.as_ref() == name {
            return Some(u8::try_from(at).expect("bounded efforts"));
        }
    }
    None
}
