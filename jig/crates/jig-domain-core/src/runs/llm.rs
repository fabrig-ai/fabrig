//! A task's named or current default LLM choice (domain/tasks/models.md, 7;
//! domain/engine/executors.md, 1).

pub(crate) use jig_domain_core_vocabulary::runs::llm::party_choice as choice;
pub use jig_domain_core_vocabulary::runs::llm::*;

use alloc::boxed::Box;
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

/// A run's complete selection and which members still take charter efforts and speeds.
#[derive(Debug)]
pub(crate) struct ResolvedLlm {
    pub(crate) main: tasks::ModelEffort,
    pub(crate) subagents: Box<[tasks::ModelEffort]>,
    charter_main: bool,
    charter_subagents: bool,
}

impl Core {
    /// Check each agent task's named or omitted choice (domain/tasks/README.md, section 3),
    /// and the members of a recurring task's template, which tasks makes each occurrence from.
    /// Each order supplying a main must have an authorized model.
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
        if let Some(choice) = &new.llm
            && choice.account.is_some()
        {
            let payer = occurrence_payer
                .or(self.tasks.prospective_payer(new.funder, links))
                .ok_or(tasks::Problem::new(Some(number), tasks::Refusal::Funding))?;
            if let Err(why) = self.account_preference(Some(choice), payer, new.project, None) {
                return Err(tasks::Problem::new(Some(number), why));
            }
        }
        // Tasks checks a supplied choice at admission. Recurring members have no task yet.
        let checked = match &new.llm {
            Some(choice) if occurrence_payer.is_some() => {
                self.tasks.check_left_main(charter, self.tasks.newest(), new.authority.models, Some(choice))
            }
            Some(_) => Ok(()),
            None => self.tasks.check_default_llm(charter, self.tasks.newest(), new.authority.models),
        };
        match checked {
            Ok(()) => Ok(()),
            Err(why) => Err(tasks::Problem::new(Some(number), why)),
        }
    }

    fn llm_policy(&self, charter: u32, revision: u32) -> Option<&RunPolicy> {
        Some(&self.charter_at(charter, revision)?.policy)
    }

    /// Which models and retained tokens the next run takes, before resolving efforts.
    pub(crate) fn next_llm(&self, row: &tasks::TaskRecord) -> Option<ResolvedLlm> {
        let agent = row.agent()?;
        let revision = row.settings.run.unwrap_or(row.settings.task);
        let policy = self.llm_policy(agent.charter, revision);
        let first = agent.run.reasons.meets(tasks::Reasons::FIRST);
        self.task_llm(row, revision, policy, first, true)
    }

    /// The document reads the task revision, not the prepared run’s pin.
    pub(crate) fn document_llm(&self, row: &tasks::TaskRecord) -> Option<TaskLlm> {
        let agent = row.agent()?;
        let revision = row.settings.task;
        let policy = self.llm_policy(agent.charter, revision);
        let first_run = agent.run.reasons.meets(tasks::Reasons::FIRST);
        let (resumes, has_later) = match policy {
            Some(policy) => (policy.resume, policy.takes_later(false)),
            None => (true, false),
        };
        let chosen = self.task_llm(row, revision, policy, first_run, false)?;
        let archived = if let tasks::Phase::Ended(_) = row.phase { row.effort_names().is_some() } else { false };
        let mut selection = Selection {
            settings: self.settings.configured(),
            policy,
            efforts: Efforts::of(row),
            later: has_later && !first_run,
            named: None,
        };
        let first = selection.document_group(&chosen, archived)?;
        let (account, given_later) = match &agent.llm {
            Some(choice) => (choice.account, choice.later.as_ref()),
            None => (None, None),
        };
        let later = if first_run
            && !resumes
            && (has_later || given_later.is_some())
            && let Some(other) = self.task_llm(row, revision, policy, false, false)
        {
            selection.later = has_later;
            selection.document_group(&other, archived)
        } else {
            None
        };
        Some(TaskLlm { first, later, account })
    }

    fn task_llm(
        &self,
        row: &tasks::TaskRecord,
        revision: u32,
        policy: Option<&RunPolicy>,
        first: bool,
        fallback: bool,
    ) -> Option<ResolvedLlm> {
        let agent = row.agent()?;
        let named = named_group(agent.llm.as_ref(), first, resumes(policy));
        let main = named.main;
        if let (Some(main), Some(subagents)) = (main, named.subagents) {
            return Some(ResolvedLlm {
                main,
                subagents: subagents.into(),
                charter_main: false,
                charter_subagents: false,
            });
        }
        self.phase_llm(row, revision, policy?, named, first, fallback)
    }

    fn phase_llm(
        &self,
        row: &tasks::TaskRecord,
        revision: u32,
        policy: &RunPolicy,
        named: jig_domain_contract::ops::LlmGroup<'_>,
        first: bool,
        fallback: bool,
    ) -> Option<ResolvedLlm> {
        let agent = row.agent()?;
        let allowed = row.authority.models;
        let later = policy.takes_later(first);
        let order = self.tasks.default_llm_at(agent.charter, revision, allowed, later);
        let candidates = match order {
            Some(order) => candidates(&order),
            None => List::with_capacity(0),
        };
        let main = match named.main {
            Some(main) => main,
            // With one candidate the account ladder cannot change the run's main.
            // The document still probes whether an account serves it.
            None if fallback && candidates.len() == 1 => *candidates.as_slice().first()?,
            None => {
                let payer = self.tasks.payer(row.number)?;
                match self.phase_main(row, payer, policy, later, candidates.as_slice()) {
                    Some(main) => main,
                    None if fallback => *candidates.as_slice().first()?,
                    None => return None,
                }
            }
        };
        let subagents = match named.subagents {
            Some(subagents) => subagents.into(),
            None => self.charter_subagents(policy, allowed, later, main, candidates.as_slice()),
        };
        Some(ResolvedLlm {
            main,
            subagents,
            charter_main: named.main.is_none(),
            charter_subagents: named.subagents.is_none(),
        })
    }

    fn charter_subagents(
        &self,
        policy: &RunPolicy,
        allowed: tasks::Models,
        later: bool,
        main: tasks::ModelEffort,
        candidates: &[tasks::ModelEffort],
    ) -> Box<[tasks::ModelEffort]> {
        let Some(subagents) = policy.phase_subagents(later) else { return order_subagents(main, candidates) };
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
        if let Some(choice) = &agent.llm
            && let Some(number) = choice.account
        {
            let provider = self.pinned_provider(number, payer, row.project).ok()?;
            for candidate in candidates {
                let model = phase_model(self.settings.configured(), policy, later, *candidate)?;
                if self.pinned_main_allowed(number, provider, model) {
                    return Some(*candidate);
                }
            }
            return None;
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
        let mut kept = None;
        let mut usable = None;
        let mut serving = None;
        for candidate in candidates {
            let model = phase_model(self.settings.configured(), policy, later, *candidate)?;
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

    /// A template's named members and the offered defaults for the ones it leaves (domain/engine/views.md, 1).
    pub(crate) fn preview_llm(
        &self,
        charter: Option<u32>,
        revision: u32,
        models: tasks::Models,
        offer: &[crate::documents::Offered],
        given: Option<&tasks::LlmChoice>,
    ) -> Option<tasks::LlmChoice> {
        if let Some(given) = given
            && given.names_all_members()
        {
            return Some(tasks::LlmChoice { account: None, ..given.clone() });
        }
        let charter = charter?;
        let policy = self.llm_policy(charter, revision)?;
        let order = self.tasks.default_llm_at(charter, revision, models, false);
        let first =
            self.preview_group(policy, models, (order.as_ref(), offer), named_group(given, true, false), false)?;
        let later = if let Some(given) = given
            && given.later.is_some()
        {
            let phase = policy.takes_later(false);
            let later_order = self.tasks.default_llm_at(charter, revision, models, phase);
            self.preview_group(policy, models, (later_order.as_ref(), offer), given.for_run(false, false), phase)
        } else {
            None
        };
        Some(tasks::LlmChoice { account: None, main: first.main, subagents: first.subagents, later })
    }

    fn preview_group(
        &self,
        policy: &RunPolicy,
        models: tasks::Models,
        (order, offer): (Option<&tasks::LlmChoice>, &[crate::documents::Offered]),
        named: jig_domain_contract::ops::LlmGroup<'_>,
        later: bool,
    ) -> Option<tasks::LlmLater> {
        let candidates = match order {
            Some(order) => candidates(order),
            None => List::with_capacity(0),
        };
        let settings = self.settings.configured();
        let main = match named.main {
            Some(main) => main,
            None => {
                let mut main = offered_main(candidates.as_slice(), offer)?;
                preview_phase_effort(settings, policy, later, false, &mut main);
                main
            }
        };
        let subagents = match named.subagents {
            Some(subagents) => subagents.into(),
            None => {
                let mut subagents = self.charter_subagents(policy, models, later, main, candidates.as_slice());
                for subagent in &mut subagents {
                    preview_phase_effort(settings, policy, later, true, subagent);
                }
                subagents
            }
        };
        Some(tasks::LlmLater { main: Some(main), subagents: Some(subagents) })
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
        let named;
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
            named = self.current_named(&made, &catalogue);
            PhaseModels::projection(named.as_ref(), false)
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

fn phase_model<'a>(
    settings: &Settings,
    policy: &'a RunPolicy,
    later: bool,
    candidate: tasks::ModelEffort,
) -> Option<&'a Model> {
    let name = &settings.models.get(usize::from(candidate.model))?.name;
    in_order(policy, later, name)
}

fn phase_member<'a>(policy: &'a RunPolicy, later: bool, subagent: bool, name: &[u8]) -> Option<&'a Model> {
    if subagent && let Some(models) = policy.phase_subagents(later) {
        return in_list(models, name);
    }
    in_order(policy, later, name)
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

fn resumes(policy: Option<&RunPolicy>) -> bool {
    match policy {
        Some(policy) => policy.resume,
        None => true,
    }
}

fn named_group(given: Option<&tasks::LlmChoice>, first: bool, resume: bool) -> jig_domain_contract::ops::LlmGroup<'_> {
    match given {
        Some(choice) => choice.for_run(first, resume),
        None => jig_domain_contract::ops::LlmGroup { main: None, subagents: None },
    }
}

fn offered_main(candidates: &[tasks::ModelEffort], offer: &[crate::documents::Offered]) -> Option<tasks::ModelEffort> {
    for candidate in candidates {
        for offered in offer {
            if offered.model == candidate.model {
                return Some(*candidate);
            }
        }
    }
    None
}

pub(super) fn candidates(choice: &tasks::LlmChoice) -> List<tasks::ModelEffort> {
    let subagents = choice.subagents.as_deref().unwrap_or_default();
    let count = subagents.len().checked_add(1).expect("bounded charter order");
    let mut candidates = List::with_capacity(u32::try_from(count).expect("bounded charter order"));
    if let Some(main) = choice.main {
        candidates.push(main).expect("charter main");
    }
    for candidate in subagents {
        candidates.push(*candidate).expect("charter models");
    }
    candidates
}

fn order_subagents(main: tasks::ModelEffort, candidates: &[tasks::ModelEffort]) -> Box<[tasks::ModelEffort]> {
    let mut others = List::with_capacity(u32::try_from(candidates.len()).expect("bounded charter alternatives"));
    for candidate in candidates {
        if candidate.model != main.model {
            others.push(*candidate).expect("charter alternatives");
        }
    }
    others.into_boxed()
}

/// Template previews are still expressed in their input catalogue's positions.
pub(super) fn defaults(
    settings: &Settings,
    policy: &RunPolicy,
    mut choice: tasks::LlmChoice,
    candidates: &[tasks::ModelEffort],
) -> tasks::LlmChoice {
    if let Some(main) = &mut choice.main {
        let mut subagents = order_subagents(*main, candidates);
        preview_effort(settings, policy, main);
        for candidate in &mut subagents {
            preview_effort(settings, policy, candidate);
        }
        choice.subagents = Some(subagents);
    }
    choice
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
    fn chosen(&self, choice: &ResolvedLlm) -> Option<RunPolicy> {
        let main = self.model(choice.main, false, choice.charter_main)?;
        let mut alternatives = List::with_capacity(u32::try_from(choice.subagents.len()).expect("bounded sub-agents"));
        for subagent in &choice.subagents {
            alternatives.push(self.model(*subagent, true, choice.charter_subagents)?).expect("same capacity");
        }
        let mut chosen = self.policy?.clone();
        chosen.model = main;
        chosen.alternatives = alternatives.into_boxed();
        chosen.subagents = None;
        chosen.later = None;
        Some(chosen)
    }

    fn held_model(&self, name: &[u8], subagent: bool, efforts: Efforts<'_>) -> Option<&Model> {
        let policy = self.policy?;
        match efforts {
            Efforts::Charter => phase_member(policy, self.later, subagent, name),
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

    fn member_efforts(&self, charter: bool) -> Efforts<'_> {
        if charter { Efforts::Charter } else { self.efforts }
    }

    fn model(&self, chosen: tasks::ModelEffort, subagent: bool, charter: bool) -> Option<Model> {
        let efforts = self.member_efforts(charter);
        let configured = self.settings.models.get(usize::from(chosen.model))?;
        let held = self.held_model(&configured.name, subagent, efforts)?;
        let effort = efforts.resolve(chosen, Some(held)).expect("the live choice fits its held effort declaration");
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
        } else if let Efforts::Kept(_) | Efforts::Unbound = efforts {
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

    fn document_group(&self, choice: &ResolvedLlm, archived: bool) -> Option<TaskLlmGroup> {
        let main = self.document_model(choice.main, false, choice.charter_main, archived)?;
        let mut shown = List::with_capacity(u32::try_from(choice.subagents.len()).expect("bounded sub-agents"));
        for subagent in &choice.subagents {
            shown
                .push(self.document_model(*subagent, true, choice.charter_subagents, archived)?)
                .expect("same capacity");
        }
        Some(TaskLlmGroup {
            main,
            subagents: shown.into_boxed(),
            charter_main: choice.charter_main,
            charter_subagents: choice.charter_subagents,
        })
    }

    fn document_model(
        &self,
        chosen: tasks::ModelEffort,
        subagent: bool,
        charter: bool,
        archived: bool,
    ) -> Option<TaskModel> {
        let efforts = self.member_efforts(charter);
        let held = match self.settings.models.get(usize::from(chosen.model)) {
            Some(configured) if !configured.is_hole() => self.held_model(&configured.name, subagent, efforts),
            // A stock return leaves ended choices at their recorded number. The
            // saved name can still be read even when the catalogue has a hole.
            Some(_) | None if archived => None,
            Some(_) | None => return None,
        };
        let effort = efforts.resolve(chosen, held).ok()?;
        Some(TaskModel { model: chosen.model, effort, speed: chosen.speed })
    }
}

/// A template preview uses the catalogue position of the charter model’s default.
fn preview_effort(settings: &Settings, policy: &RunPolicy, choice: &mut tasks::ModelEffort) {
    let Some(configured) = settings.models.get(usize::from(choice.model)) else { return };
    let Some(model) = charter_model(policy, &configured.name) else { return };
    choice.effort = catalogue_effort(configured, model);
}

fn preview_phase_effort(
    settings: &Settings,
    policy: &RunPolicy,
    later: bool,
    subagent: bool,
    choice: &mut tasks::ModelEffort,
) {
    let Some(configured) = settings.models.get(usize::from(choice.model)) else { return };
    if let Some(model) = phase_member(policy, later, subagent, &configured.name) {
        choice.effort = catalogue_effort(configured, model);
    }
}

fn catalogue_effort(configured: &Model, held: &Model) -> Option<u8> {
    effort_index(&configured.efforts, held.default_effort()?)
}

fn effort_index(efforts: &[Box<[u8]>], name: &[u8]) -> Option<u8> {
    for (at, effort) in efforts.iter().enumerate() {
        if effort.as_ref() == name {
            return Some(u8::try_from(at).expect("bounded efforts"));
        }
    }
    None
}
