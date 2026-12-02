//! A task's named or current default LLM choice (domain/tasks/README.md, section 3;
//! domain/engine/executors.md, 1).

pub use jig_domain_core_vocabulary::runs::llm::*;

use alloc::boxed::Box;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::List;

use crate::settings;
use crate::{CarriedModels, Core, Model, RunPolicy, Settings};

#[derive(Debug)]
pub(crate) struct Beyond {
    pub number: u32,
    pub model: Model,
    pub withdrawn: bool,
}

impl Core {
    /// Check each agent task's named or omitted choice (domain/tasks/README.md, section 3),
    /// and the members of a recurring task's template, which tasks makes each occurrence from.
    /// A task whose charter is configured but whose authority allows none of its models is
    /// refused, naming the charter's
    /// first model; a task of an unknown charter is left to tasks, which refuses its executor.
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
        if self.tasks.default_llm(charter, new.authority.models).is_some() {
            return Ok(());
        }
        if let Some(models) = self.tasks.charter_models(charter, self.tasks.newest())
            && let Some(first) = models.first()
        {
            let why = tasks::Refusal::Llm { model: *first, why: tasks::LlmFault::Authority };
            return Err(tasks::Problem::new(Some(number), why));
        }
        Ok(())
    }

    /// What a task's next run takes: its named choice, or its charter's models within
    /// its authority, the first it can use its main (domain/accounts-uses.md, 1.3).
    pub(crate) fn next_llm(&self, row: &tasks::TaskRecord) -> Option<tasks::LlmChoice> {
        self.task_llm(row, true)
    }

    /// A task given none names no model when no candidate serves it (domain/accounts-uses.md, 1.3).
    pub(crate) fn document_llm(&self, row: &tasks::TaskRecord) -> Option<tasks::LlmChoice> {
        self.task_llm(row, false)
    }

    fn task_llm(&self, row: &tasks::TaskRecord, fallback: bool) -> Option<tasks::LlmChoice> {
        let agent = row.agent()?;
        let charter = agent.charter;
        let revision = row.settings.run.unwrap_or(row.settings.task);
        if let Some(choice) = &agent.llm {
            if !agent.run.reasons.meets(tasks::Reasons::FIRST)
                && let Some(later) = &choice.later
                && let Some(charter) = self.charter_at(charter, revision)
                && !charter.policy.resume
            {
                return Some(tasks::LlmChoice {
                    account: choice.account,
                    main: later.main,
                    subagents: later.subagents.clone(),
                    later: None,
                });
            }
            return Some(choice.clone());
        }
        let policy = &self.charter_at(charter, revision)?.policy;
        let mut choice = self.tasks.default_llm_at(charter, revision, row.authority.models)?;
        let payer = self.tasks.payer(row.number)?;
        // Activation falls back to the sole model whatever its account state.
        // A document still needs the account probe to tell if it has an offer.
        if fallback && choice.subagents.is_empty() {
            let name = &self.settings.configured().models.get(usize::from(choice.main.model))?.name;
            let _model = charter_model(policy, name)?;
            default_effort(self.settings.configured(), policy, &mut choice.main);
            return Some(choice);
        }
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
        let candidates = candidates(&choice);
        let mut kept = None;
        let mut usable = None;
        let mut serving = None;
        for candidate in &candidates {
            let name = &self.settings.configured().models.get(usize::from(candidate.model))?.name;
            let model = charter_model(policy, name)?;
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
        let selected = kept.or(usable).or(serving);
        if !fallback && selected.is_none() {
            return None;
        }
        choice.main = selected.unwrap_or(choice.main);
        Some(defaults(self.settings.configured(), policy, choice, candidates.as_slice()))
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
        let mut choice = self.tasks.default_llm_at(charter, revision, models)?;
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
        let policy = &self.charter_of(task).policy;
        if row.settings.run.is_some()
            && let Some(models) = self.runs.prepared_models(task)
        {
            return models.policy(policy);
        }
        let chosen = match self.next_llm(row) {
            Some(choice) => chosen(self.settings.configured(), policy, &choice),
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
        self.split_models(task, &policy, bindings).1
    }

    /// Project the admitted policy, after its alternatives and accounts have been selected.
    pub(crate) fn carried_models(&self, task: u64, policy: &RunPolicy) -> CarriedModels {
        let (omitted, beyond) = self.split_models(task, policy, None);
        let mut more = false;
        for model in &beyond {
            more |= !model.withdrawn;
        }
        CarriedModels::Named { omitted, more }
    }

    fn split_models(
        &self,
        task: u64,
        policy: &RunPolicy,
        bindings: Option<&[jig_domain_authority::AccountBinding]>,
    ) -> (u64, List<Beyond>) {
        let count = u32::try_from(policy.alternatives.len()).expect("bounded alternatives");
        let mut result = List::with_capacity(count);
        if policy.alternatives.is_empty() {
            return (0, result);
        }
        let current = self.settings.current();
        let Some(charter) = current.made_charter(self.charter_of(task).number, false, &[]) else { return (0, result) };
        if !charter.rest {
            return (0, result);
        }
        let catalogue = settings::catalogue::overlay(current, false, &[]);
        let named = settings::charters::named(&charter, &catalogue, self.config.wait_limits());
        // Catalogue rows are in number order. The model record comes from the
        // run's choice at its revision, not the current catalogue.
        let mut omitted = 0;
        for entry in &catalogue {
            let name = &entry.model.name;
            if let Some(named) = &named
                && charter_model(&named.policy, name).is_some()
            {
                continue;
            }
            for (position, model) in policy.alternatives.iter().enumerate() {
                if model.name != *name || !self.bound_alternative(model, &policy.model, bindings) {
                    continue;
                }
                let bit = u32::try_from(position).expect("bounded alternative position");
                omitted |= 1_u64.checked_shl(bit).expect("at most 64 alternatives");
                if model.name != policy.model.name {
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
    model: u8,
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

fn model_index(policy: &RunPolicy, name: &[u8]) -> Option<u8> {
    if policy.model.name.as_ref() == name {
        return Some(0);
    }
    for (at, model) in policy.alternatives.iter().enumerate() {
        if model.name.as_ref() == name {
            let index = u8::try_from(at).expect("bounded models").checked_add(1).expect("main position");
            return Some(index);
        }
    }
    None
}

fn version_model(policy: &RunPolicy, model: u8) -> &Model {
    match model.checked_sub(1) {
        Some(index) => policy.alternatives.get(usize::from(index)).expect("pinned alternative"),
        None => &policy.model,
    }
}

pub(super) fn candidates(choice: &tasks::LlmChoice) -> List<tasks::ModelEffort> {
    let mut candidates = List::with_capacity(tasks::MODELS);
    candidates.push(choice.main).expect("charter main");
    for candidate in &choice.subagents {
        candidates.push(*candidate).expect("charter models");
    }
    candidates
}

pub(super) fn defaults(
    settings: &Settings,
    policy: &RunPolicy,
    mut choice: tasks::LlmChoice,
    candidates: &[tasks::ModelEffort],
) -> tasks::LlmChoice {
    default_effort(settings, policy, &mut choice.main);
    let mut others = List::with_capacity(tasks::MODELS);
    for candidate in candidates {
        if candidate.model != choice.main.model {
            let mut candidate = *candidate;
            default_effort(settings, policy, &mut candidate);
            others.push(candidate).expect("charter alternatives");
        }
    }
    choice.subagents = others.into_boxed();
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

fn chosen(settings: &Settings, policy: &RunPolicy, choice: &tasks::LlmChoice) -> Option<RunPolicy> {
    let main = model(settings, policy, choice.main)?;
    let mut alternatives = List::with_capacity(u32::try_from(choice.subagents.len()).ok()?);
    for subagent in &choice.subagents {
        alternatives.push(model(settings, policy, *subagent)?).ok()?;
    }
    let mut chosen = policy.clone();
    chosen.model = main;
    chosen.alternatives = alternatives.into_boxed();
    Some(chosen)
}

fn model(settings: &Settings, policy: &RunPolicy, chosen: tasks::ModelEffort) -> Option<Model> {
    let configured = settings.models.get(usize::from(chosen.model))?;
    let mut model = charter_model(policy, &configured.name)?.clone();
    // The choice's index names an effort in the current catalogue. A held
    // record takes that name if declared, otherwise its own recorded effort.
    if let Some(index) = chosen.effort
        && let Some(name) = configured.efforts.get(usize::from(index))
        && effort_index(&model.efforts, name).is_some()
    {
        model.effort = Some(name.clone());
    }
    if let Some(speed) = chosen.speed {
        let name = speed.as_bytes();
        if name == tasks::STANDARD_SPEED {
            model.speed = None;
        } else {
            model.speed = Some(model.speed_named(name)?.name.clone());
        }
    }
    Some(model)
}

/// A task given no choice takes each charter model's default effort.
fn default_effort(settings: &Settings, policy: &RunPolicy, choice: &mut tasks::ModelEffort) {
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
