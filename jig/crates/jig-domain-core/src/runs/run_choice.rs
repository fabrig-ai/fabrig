//! A current joint account/source/host check (domain/accounts-uses.md, 1.3; domain/engine/executors.md, 1).
use crate::{Core, RunPolicy};
use alloc::boxed::Box;
use jig_domain_accounts as accounts;
use jig_domain_authority as authority;
use jig_domain_fleet as fleet;
use skein_lib::{List, Time, Wall};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunWait {
    Account { account: Option<u32>, source: Option<u32>, why: accounts::WaitWhy },
    InvalidAccount { account: u32, why: jig_domain_tasks::AccountWhy },
    Credential,
    Host,
    Worker { worker: u32, until: Wall },
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunChoice {
    pub placement: fleet::PlacementConstraint,
    pub accounts: Box<[authority::AccountBinding]>,
    pub policy: RunPolicy,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunAllowance {
    pub choice: RunChoice,
    pub spend: u64,
}

impl Core {
    /// Probing retains no state or grants. At most accounts × (hosts + 1) probes build
    /// at most one fact per source, joining each host's kept logins to issued holders.
    /// Default readiness also joins at most models × accounts × hosts, without reserving slots.
    #[must_use = "retain the checked choice or its waiting reason"]
    pub fn run_choice(&self, task: u64) -> Result<RunChoice, RunWait> {
        self.run_choice_for_policy(task, None, (self.decision.now(), self.decision.wall()))
    }

    /// Reuse a policy already chosen from this immutable core during admission.
    #[expect(clippy::too_many_lines, reason = "one joint check preserves account, source and host order and its wait")]
    pub(crate) fn run_choice_for_policy(
        &self,
        task: u64,
        policy: Option<RunPolicy>,
        (now, wall): (Time, Wall),
    ) -> Result<RunChoice, RunWait> {
        let row = self.tasks.task(task).ok_or(RunWait::Host)?;
        let version = self.charter_version(task).ok_or(RunWait::Host)?;
        let agent = row.agent().expect("a run with a charter version belongs to an agent");
        let payer = self.tasks.payer(task).ok_or(RunWait::Host)?;
        if agent.kept_account.is_none()
            && let jig_domain_tasks::Funder::Recurring { .. } = row.funder
            && let Err(jig_domain_tasks::Refusal::Account { account, why }) =
                self.account_preference(agent.llm.as_ref(), payer, row.project, None)
        {
            return Err(RunWait::InvalidAccount { account, why });
        }
        let coverage = self.account_coverage(payer, Some(row.project));
        let policy = match policy {
            Some(policy) => policy,
            None => self.chosen_policy(task),
        };
        let preferred = self.run_account(row, payer, &policy)?;
        let provider = self.provider(&policy.model).ok_or(account_wait(None))?;
        let mut excluded = None;
        if let Some(old) = agent.kept_account
            && let Some(account) = self.accounts.account(old)
            && let Some(accounts::State::Limited { .. }) = self.accounts.account_state(old)
        {
            excluded = Some(accounts::Excluded { holder: account.holder(), provider: account.provider() });
        }
        let candidates = self.accounts.candidates(
            super::coverage::payer(payer),
            provider,
            self.settings.configured().model_ways(&policy.model),
            preferred,
            excluded,
            coverage.as_slice(),
        );
        let suspension = match self.tasks.suspension(task) {
            Some(suspension) if wall < suspension.until => Some(suspension),
            Some(_) | None => None,
        };
        let worker = match suspension {
            Some(suspension) => Some(suspension.worker.checked_sub(1).expect("a worker setting number starts at one")),
            None => None,
        };
        let mut waiting = None;
        let mut host_wait = false;
        let mut login_wait = None;
        let charter = self.charter_of(task);
        let kinds = charter.hosts;
        let check_list = agent.llm.is_none()
            && (agent.kept_account.is_none()
                || charter.policy.takes_later(agent.run.reasons.meets(jig_domain_tasks::Reasons::FIRST)));
        let mut facts = List::with_capacity(self.host_fact_capacity());
        for account in &candidates {
            if check_list && agent.kept_account != Some(*account) && !self.account_allows(*account, &policy.model) {
                continue;
            }
            let mut tried = List::with_capacity(self.fleet.host_capacity());
            for _ in 0..=self.fleet.host_capacity() {
                let Some(placement) = self.fleet.probe(kinds, task, version, &[], tried.as_slice(), worker) else {
                    host_wait = true;
                    break;
                };
                self.run_host_facts(task, placement, &mut facts);
                let selection = self.accounts.select(
                    super::coverage::payer(payer),
                    provider,
                    self.settings.configured().model_ways(&policy.model),
                    Some(*account),
                    None,
                    coverage.as_slice(),
                    facts.as_slice(),
                    now,
                );
                let source = match selection {
                    accounts::Selection::Chosen { source, .. } => source,
                    accounts::Selection::Wait { account, source, why: accounts::WaitWhy::Host } => {
                        if login_wait.is_none() {
                            login_wait =
                                Some(RunWait::Account { account: Some(account), source, why: accounts::WaitWhy::Host });
                        }
                        host_wait = true;
                        tried.push(placement.channel).expect("one rejected channel per host");
                        continue;
                    }
                    accounts::Selection::Wait { account, source, why } => {
                        if waiting.is_none() {
                            waiting = Some(RunWait::Account { account: Some(account), source, why });
                        }
                        break;
                    }
                    accounts::Selection::NoAccount => break,
                };
                host_wait = true;
                let (bindings, retained, eligible) = self.compatible_models(
                    task,
                    placement,
                    &policy,
                    authority::AccountBinding { provider, account: *account, source },
                    (facts.as_slice(), coverage.as_slice()),
                    now,
                );
                if eligible {
                    let mut policy = policy;
                    policy.alternatives = retained;
                    return Ok(RunChoice { placement, accounts: bindings, policy });
                }
                tried.push(placement.channel).expect("one rejected channel per host");
            }
        }
        if host_wait {
            if let Some(wait) = login_wait
                && self.model_readiness(payer, coverage.as_slice(), &policy.model).0
                    != crate::documents::Readiness::Usable
            {
                return Err(wait);
            }
            Err(match suspension {
                Some(suspension) => RunWait::Worker { worker: suspension.worker, until: suspension.until },
                None => RunWait::Host,
            })
        } else {
            Err(waiting.unwrap_or(account_wait(None)))
        }
    }

    /// A named account holds a charter-given main, even when the phase cannot take it.
    fn run_account(
        &self,
        row: &jig_domain_tasks::TaskRecord,
        payer: jig_domain_tasks::Payer,
        policy: &RunPolicy,
    ) -> Result<Option<u32>, RunWait> {
        let agent = row.agent().expect("an agent chooses the run account");
        let Some(choice) = &agent.llm else { return Ok(agent.kept_account) };
        let Some(number) = choice.account else { return Ok(agent.kept_account) };
        let first = agent.run.reasons.meets(jig_domain_tasks::Reasons::FIRST);
        if choice.for_run(first, policy.resume).main.is_some() {
            return Ok(agent.kept_account.or(Some(number)));
        }
        let provider = match self.pinned_provider(number, payer, row.project) {
            Ok(provider) => provider,
            Err(why) => return Err(RunWait::InvalidAccount { account: number, why }),
        };
        if !self.pinned_main_allowed(number, provider, &policy.model) {
            return Err(RunWait::InvalidAccount { account: number, why: jig_domain_tasks::AccountWhy::Provider });
        }
        Ok(Some(number))
    }

    pub(super) fn pinned_provider(
        &self,
        number: u32,
        payer: jig_domain_tasks::Payer,
        project: u32,
    ) -> Result<u32, jig_domain_tasks::AccountWhy> {
        let account = self.accounts.account(number).ok_or(jig_domain_tasks::AccountWhy::Unknown)?;
        if !super::coverage::serves(&self.people, account, super::coverage::payer(payer), Some(project)) {
            return Err(jig_domain_tasks::AccountWhy::Uses);
        }
        Ok(account.provider())
    }

    pub(super) fn pinned_main_allowed(&self, account: u32, provider: u32, model: &crate::Model) -> bool {
        self.provider(model) == Some(provider) && self.account_allows(account, model)
    }

    /// Retain alternatives with compatible grants and check their host support.
    /// Selection and claim rebuild the same model/grant view for every task
    /// (domain/hosts/charters.md, 4).
    fn compatible_models(
        &self,
        task: u64,
        placement: fleet::PlacementConstraint,
        policy: &RunPolicy,
        main: authority::AccountBinding,
        (facts, coverage): (&[accounts::HostSource], &[accounts::Coverage]),
        now: Time,
    ) -> (Box<[authority::AccountBinding]>, Box<[crate::Model]>, bool) {
        let payer = self.tasks.payer(task).expect("live selected task");
        let provider = main.provider;
        let mut eligible = self.source_supported(placement, &policy.model, main.source);
        let mut bindings = List::with_capacity(jig_domain_tasks::MODELS);
        bindings.push(main).expect("main binding");
        let mut retained = List::with_capacity(jig_domain_tasks::MODELS);
        let charter = self.charter_of(task);
        let named = if charter.rest && super::llm::gives_beyond(&charter.policy) {
            None
        } else {
            Some(self.run_phase_models(task, charter))
        };
        for model in &policy.alternatives {
            if let Some(named) = named
                && !named.names(&model.name)
            {
                continue;
            }
            let Some(other) = self.provider(model) else { continue };
            let mut binding = None;
            for kept in &bindings {
                if kept.provider == other {
                    binding = Some(*kept);
                }
            }
            if binding.is_none() {
                let mut ways = self.settings.configured().model_ways(model);
                ways.program = false;
                if let accounts::Selection::Chosen { account, source } =
                    self.accounts.select(super::coverage::payer(payer), other, ways, None, None, coverage, facts, now)
                {
                    binding = Some(authority::AccountBinding { provider: other, account, source });
                }
            }
            let Some(binding) = binding else { continue };
            let kind = self.accounts.source(binding.source).expect("selected source").kind;
            if !self.model_source_matches(model, &policy.model, kind) {
                continue;
            }
            eligible &= self.source_supported(placement, model, binding.source);
            if other != provider && !bindings.as_slice().contains(&binding) {
                bindings.push(binding).expect("one binding per retained provider");
            }
            retained.push(model.clone()).expect("configured model bound");
        }
        (bindings.into_boxed(), retained.into_boxed(), eligible)
    }

    /// A retained alternative can use its provider's bound source in this run.
    pub(super) fn model_source_matches(&self, model: &crate::Model, main: &crate::Model, kind: accounts::Kind) -> bool {
        self.settings.configured().model_endpoint(model, kind).is_some()
            && (kind != accounts::Kind::Program || model.program == main.program)
    }

    /// Use the backend of the selected source, just as at assignment.
    pub(crate) fn model_on_source(&self, model: &mut crate::Model, source: u32) -> Option<accounts::Kind> {
        let kind = self.accounts.source(source)?.kind;
        model.endpoint = self.settings.configured().model_endpoint(model, kind)?;
        if kind != accounts::Kind::Program {
            model.program = None;
        }
        Some(kind)
    }

    pub(crate) fn provider(&self, model: &crate::Model) -> Option<u32> {
        self.settings.configured().llm_providers.get(model.provider)?;
        Some(model.provider)
    }
}
fn account_wait(account: Option<u32>) -> RunWait {
    RunWait::Account { account, source: None, why: accounts::WaitWhy::Empty }
}

impl Core {
    /// Recheck recorded identities before a newly placed assignment leaves.
    #[must_use]
    pub(crate) fn claim_bindings_usable(&self, task: u64, attempt: u64) -> bool {
        let Some(proof) = self.runs.proof(task) else { return false };
        if proof.attempt != attempt || proof.accounts.is_empty() {
            return false;
        }
        let Some(payer) = self.tasks.payer(task) else { return false };
        let Some(row) = self.tasks.task(task) else { return false };
        let coverage = self.account_coverage(payer, Some(row.project));
        let channel = match proof.placement {
            Some(channel) => channel,
            None => match proof.host {
                fleet::HostKind::Engine => {
                    let Some(number) = self.config.own_worker() else { return false };
                    let Some(position) = number.checked_sub(1) else { return false };
                    let Some(channel) = self.fleet.worker_channel(position) else { return false };
                    channel
                }
                fleet::HostKind::Worker => return false,
            },
        };
        let placement = fleet::PlacementConstraint { channel, kind: proof.host };
        if proof.host == fleet::HostKind::Worker && self.fleet.awaiting_logins(channel) {
            return false;
        }
        let mut facts = List::with_capacity(self.host_fact_capacity());
        self.run_host_facts(task, placement, &mut facts);
        let policy = self.chosen_policy(task);
        let main = &policy.model;
        let main_provider = self.provider(main);
        for binding in &proof.accounts {
            let mut ways = self.settings.configured().model_ways(main);
            if main_provider != Some(binding.provider) {
                ways = accounts::Ways { program: false, direct: false };
                for model in &policy.alternatives {
                    if self.provider(model) == Some(binding.provider) {
                        ways.direct |= self.settings.configured().model_ways(model).direct;
                    }
                }
            }
            let selected = self.accounts.select(
                super::coverage::payer(payer),
                binding.provider,
                ways,
                Some(binding.account),
                None,
                coverage.as_slice(),
                facts.as_slice(),
                self.decision.now(),
            );
            if selected != (accounts::Selection::Chosen { account: binding.account, source: binding.source }) {
                return false;
            }
        }
        let mut main_binding = None;
        for binding in &proof.accounts {
            if main_provider == Some(binding.provider) {
                main_binding = Some(*binding);
            }
        }
        let Some(main_binding) = main_binding else {
            return false;
        };
        let (bindings, _, eligible) = self.compatible_models(
            task,
            placement,
            &policy,
            main_binding,
            (facts.as_slice(), coverage.as_slice()),
            self.decision.now(),
        );
        if !eligible || bindings.as_ref() != proof.accounts.as_ref() {
            return false;
        }
        self.credentials_ready(task, self.decision.now())
    }
}
