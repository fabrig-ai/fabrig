//! Whole-batch structural and financial admission (domain/tasks/README.md, section 4, and domain/tasks/holds.md, section 7, and domain/tasks/README.md, section 6).
//! Dependencies, delegation and threshold queue waits are checked together
//! before mutation; tasks does not judge root-authorized authority.
#![expect(
    clippy::result_large_err,
    reason = "bounded owner refusal keeps exact revision and capacity facts inline instead of allocating on refusal"
)]
use crate::domain::{Domain, record};
use crate::{
    Authority, CharterBinding, Contract, Executor, Last, Limits, New, Parameter, Party, Phase, Problem, RecipeOrigin,
    Refusal, Spec, Was, bound_executor,
};
use skein_lib::bytes::is_utf8;

/// Who asked for a Make, independent of who executes the new task.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MakeOrigin {
    Ordinary(Option<u64>),
    ApplicationDelegate,
    Card(crate::CardLink),
    ProcedureCard { number: u64 },
}

impl MakeOrigin {
    #[must_use]
    pub const fn party(self) -> Option<u64> {
        match self {
            Self::Ordinary(party) => party,
            Self::ApplicationDelegate | Self::Card(_) | Self::ProcedureCard { .. } => None,
        }
    }

    #[must_use]
    pub const fn recipe_origin(self) -> RecipeOrigin {
        match self {
            Self::Ordinary(Some(_)) => RecipeOrigin::Party,
            Self::Ordinary(None) => RecipeOrigin::Delegate,
            Self::ApplicationDelegate | Self::Card(_) => RecipeOrigin::Procedure,
            Self::ProcedureCard { .. } => RecipeOrigin::ProcedureStep,
        }
    }
}

impl Domain {
    /// Read-only admission shared with Make (jig/docs/design/domain/authority.md, 6.3).
    #[expect(clippy::result_large_err, reason = "preserve the making's exact problem")]
    pub fn check_make(
        &self,
        limits: &Limits,
        creator: Party,
        maker: Option<u64>,
        batch: &[New],
        places: &[crate::DependencyPlace],
        reads_project: bool,
    ) -> Result<(), Problem> {
        self.check_make_with_charters(limits, creator, MakeOrigin::Ordinary(maker), batch, places, reads_project, &[])
    }

    /// Check a batch against the executors resolved at its current admission.
    #[expect(clippy::too_many_arguments, reason = "same creation facts as Make, plus its charter bindings")]
    pub fn check_make_with_charters(
        &self,
        limits: &Limits,
        creator: Party,
        origin: MakeOrigin,
        batch: &[New],
        places: &[crate::DependencyPlace],
        reads_project: bool,
        bindings: &[Option<CharterBinding>],
    ) -> Result<(), Problem> {
        if !self.ready() {
            return Err(problem(None, Refusal::NotReady));
        }
        check_with_result_proposal(
            self,
            limits,
            creator,
            batch,
            None,
            None,
            origin.party(),
            places,
            reads_project,
            bindings,
            (origin.recipe_origin(), None, None),
        )
    }
    /// Check a person's making with the pool that will open before it.
    pub fn check_make_opening_pool(
        &self,
        limits: &Limits,
        context: crate::CompoundContext,
        person: u64,
        member: &New,
    ) -> Result<(), Refusal> {
        if !self.ready() {
            return Err(Refusal::NotReady);
        }
        let creator = Party::Person(person);
        let funder = crate::Funder::Pool { project: context.project, period: context.period, person };
        if context.by != creator || member.funder != funder {
            return Err(Refusal::Funding);
        }
        let mut admission = crate::CompoundAdmission::new(self, 1);
        admission.opening_pool(context)?;
        let numbers = admission.funding(funder).ok_or(Refusal::Funding)?;
        match check_with_result_proposal(
            self,
            limits,
            creator,
            core::slice::from_ref(member),
            None,
            None,
            Some(person),
            &[],
            false,
            &[],
            (RecipeOrigin::Party, Some((funder, numbers)), None),
        ) {
            Ok(()) => Ok(()),
            Err(problem) => Err(problem.why),
        }
    }
}

fn problem(task: Option<u64>, why: Refusal) -> Problem {
    Problem { task, why, blocked_by: None, recipe: None, capacity: None, deferral: None }
}

pub(crate) fn check(
    domain: &Domain,
    limits: &Limits,
    creator: Party,
    batch: &[New],
    reads_project: bool,
    bindings: &[Option<CharterBinding>],
    origin: RecipeOrigin,
) -> Result<(), Problem> {
    check_with_result_proposal(
        domain,
        limits,
        creator,
        batch,
        None,
        None,
        None,
        &[],
        reads_project,
        bindings,
        (origin, None, None),
    )
}

/// A step's card shares capacity with the create, but is outside its batch bound.
pub(crate) fn check_step(
    domain: &Domain,
    limits: &Limits,
    creator: Party,
    batch: &[New],
    reads_project: bool,
    bindings: &[Option<CharterBinding>],
    card: Option<u64>,
) -> Result<(), Problem> {
    check_with_result_proposal(
        domain,
        limits,
        creator,
        batch,
        None,
        None,
        None,
        &[],
        reads_project,
        bindings,
        (RecipeOrigin::ProcedureStep, None, card),
    )
}

/// Preflight an agent verdict's own delegates after its current run reservation and charge settle.
pub(crate) fn check_direct_followups(
    domain: &Domain,
    limits: &Limits,
    proposer: u64,
    charge: u64,
    batch: &[New],
    reads_project: bool,
    bindings: &[Option<CharterBinding>],
) -> Result<(), Problem> {
    check_with_result_proposal(
        domain,
        limits,
        Party::Task(proposer),
        batch,
        None,
        Some((proposer, charge)),
        None,
        &[],
        reads_project,
        bindings,
        (RecipeOrigin::Delegate, None, None),
    )
}

/// A result proposal may admit its accepted batch while the proposer closes.
pub(crate) fn check_result_followups(
    domain: &Domain,
    limits: &Limits,
    creator: Party,
    proposal: u64,
    batch: &[New],
    reads_project: bool,
    bindings: &[Option<CharterBinding>],
) -> Result<(), Problem> {
    check_with_result_proposal(
        domain,
        limits,
        creator,
        batch,
        Some(proposal),
        None,
        None,
        &[],
        reads_project,
        bindings,
        (RecipeOrigin::Delegate, None, None),
    )
}

#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "one batch entrance checks its creator and maker before whole-member admission"
)]
fn check_with_result_proposal(
    domain: &Domain,
    limits: &Limits,
    creator: Party,
    batch: &[New],
    result_proposal: Option<u64>,
    direct_finish: Option<(u64, u64)>,
    maker: Option<u64>,
    places: &[crate::DependencyPlace],
    reads_project: bool,
    bindings: &[Option<CharterBinding>],
    (origin, pool, card): (RecipeOrigin, Option<(crate::Funder, crate::Numbers)>, Option<u64>),
) -> Result<(), Problem> {
    let size = u32::try_from(batch.len()).unwrap_or(u32::MAX);
    if size == 0 {
        return Err(problem(None, Refusal::Empty));
    }
    let ordinary = if let Some(number) = card {
        let (last, ordinary) = batch.split_last().expect("the step appends its card");
        assert!(last.number == number, "card follows the create");
        for member in ordinary {
            if member.dependencies.contains(&number) {
                return Err(problem(Some(member.number), Refusal::Dependencies));
            }
        }
        ordinary
    } else {
        batch
    };
    if !within(limits, ordinary) {
        return Err(problem(None, Refusal::Batch));
    }
    if !live_room(domain, limits, size) {
        return Err(Problem::capacity(
            None,
            Refusal::Live,
            crate::Capacity::batch(creator, batch, None, crate::CapacityCause::Tasks { limit: limits.tasks }),
        ));
    }
    check_placed(domain, creator)?;
    let parent = match creator {
        Party::Task(number) => {
            let Some(parent) = record(domain, number) else {
                return Err(problem(Some(number), Refusal::Unknown));
            };
            if let Some(concluded) = parent.concluded()
                && maker.is_some()
            {
                return Err(problem(Some(number), Refusal::Concluded { at: concluded.at }));
            }
            if matches_job(parent.executor()) || parent.card.is_some() {
                return Err(problem(Some(number), Refusal::Executor));
            }
            if let Some(proposal) = result_proposal
                && !matches_result_action(parent, proposal, batch)
            {
                return Err(problem(Some(number), Refusal::Reference));
            }
            match &parent.phase {
                Phase::Closing(_)
                    if result_proposal.is_some()
                        && parent.result_proposal()
                        && result_proposal_number(parent) == result_proposal => {}
                Phase::Closing(_) | Phase::Ended(_) => return Err(problem(Some(number), Refusal::State)),
                Phase::Held { was, .. } => match was {
                    Was::Closing(_)
                        if result_proposal.is_some()
                            && parent.result_proposal()
                            && result_proposal_number(parent) == result_proposal => {}
                    Was::Closing(_) => return Err(problem(Some(number), Refusal::State)),
                    Was::Waiting | Was::Active(_) => {}
                },
                Phase::Waiting | Phase::Active(_) => {}
            }
            if u32::try_from(parent.delegates.len()).unwrap_or(u32::MAX).saturating_add(size) > limits.delegates {
                return Err(crate::capacity::batch_problem(
                    Some(number),
                    Refusal::Delegates,
                    creator,
                    batch,
                    crate::CapacityCause::Delegates { limit: limits.delegates },
                ));
            }
            let Some(result_bytes) = skein_lib::length::usize_of(limits.result_bytes).checked_mul(batch.len()) else {
                return Err(problem(Some(number), Refusal::Busy));
            };
            let mut news = 0_u32;
            for member in batch {
                match member.executor {
                    Executor::Person(_) => news = news.checked_add(1).expect("bounded person batch"),
                    Executor::Agent { .. } | Executor::Procedure { .. } | Executor::Job { .. } => {}
                }
            }
            let Some(messages) = size.checked_add(news) else { return Err(problem(Some(number), Refusal::Busy)) };
            if !crate::inbox::room(domain, limits, number, messages, result_bytes) {
                return Err(Problem::capacity(
                    Some(number),
                    Refusal::Busy,
                    crate::Capacity::batch(creator, batch, Some(number), crate::capacity::inbox(number, limits)),
                ));
            }
            if parent.depth.saturating_add(1) > limits.depth {
                return Err(problem(Some(number), Refusal::Depth));
            }
            let Some(made) = crate::funders::tree_made(domain, number, parent.root) else {
                return Err(problem(Some(number), Refusal::Funding));
            };
            if match made.checked_add(size) {
                Some(total) => total > limits.tree_tasks,
                None => true,
            } {
                return Err(crate::capacity::batch_problem(
                    Some(number),
                    Refusal::Tree,
                    creator,
                    batch,
                    crate::CapacityCause::Tree { limit: limits.tree_tasks },
                ));
            }
            Some(parent)
        }
        Party::Person(_) | Party::Deployment { .. } => None,
    };
    check_members(domain, limits, creator, batch, parent, maker, places, reads_project, bindings)?;
    domain.check_recipes(limits, creator, origin, batch, None)?;
    if parent.is_some() && origin == RecipeOrigin::Party {
        for new in batch {
            if new.recipes.is_some()
                && !match new.funder {
                    crate::Funder::Pool { person, .. } => Some(person) == maker,
                    crate::Funder::Task(_) | crate::Funder::Period { .. } | crate::Funder::Recurring { .. } => false,
                }
            {
                return Err(problem(Some(new.number), Refusal::Funding));
            }
        }
    }
    crate::holds::check_batch(domain, limits, creator, batch)?;
    if !crate::funders::can_reserve(domain, creator, batch, result_proposal, direct_finish, pool) {
        return Err(problem(None, Refusal::Funding));
    }
    crate::waits::check_batch(domain, limits, creator, batch)?;
    Ok(())
}

fn person_creator(creator: Party) -> bool {
    match creator {
        Party::Person(_) => true,
        Party::Task(_) | Party::Deployment { .. } => false,
    }
}

fn matches_result_action(parent: &crate::TaskRecord, number: u64, batch: &[New]) -> bool {
    let proposed = match &parent.proposal {
        Some(proposal) if parent.result_proposal() && proposal.number == number => match &proposal.action {
            crate::ProposalAction::Batch(members) => members,
            crate::ProposalAction::Settings { .. }
            | crate::ProposalAction::Effect { .. }
            | crate::ProposalAction::ProcedureEffect { .. }
            | crate::ProposalAction::Amend { .. }
            | crate::ProposalAction::Widen { .. }
            | crate::ProposalAction::Release { .. }
            | crate::ProposalAction::ReleasePlaced { .. } => return false,
        },
        Some(_) | None => return false,
    };
    if proposed.len() != batch.len() {
        return false;
    }
    for (old, new) in proposed.iter().zip(batch) {
        let mut authority = old.authority.clone();
        if let crate::Deadline::Span(_) = old.deadline {
            authority.budget.deadline = new.authority.budget.deadline;
        }
        if old.number != new.number
            || old.project != new.project
            || old.recipe != new.recipe
            || old.recipes != new.recipes
            || old.symbols != new.symbols
            || old.executor != new.executor
            || old.charter != new.charter
            || old.charter_scope != new.charter_scope
            || old.spec != new.spec
            || old.contract != new.contract
            || authority != new.authority
            || old.numbers != new.numbers
            || old.dependencies != new.dependencies
            || old.holdings != new.holdings
            || old.wake != new.wake
            || old.cadence != new.cadence
            || old.recurring != new.recurring
            || old.tracked != new.tracked
        {
            return false;
        }
    }
    true
}

fn result_proposal_number(parent: &crate::TaskRecord) -> Option<u64> {
    if !parent.result_proposal() {
        return None;
    }
    match &parent.proposal {
        Some(proposal) => Some(proposal.number),
        None => None,
    }
}

#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "one batch member validates its shape and its creator's reach"
)]
fn check_members(
    domain: &Domain,
    limits: &Limits,
    creator: Party,
    batch: &[New],
    parent: Option<&crate::TaskRecord>,
    maker: Option<u64>,
    places: &[crate::DependencyPlace],
    reads_project: bool,
    bindings: &[Option<CharterBinding>],
) -> Result<(), Problem> {
    for (at, new) in batch.iter().enumerate() {
        assert!(new.deadline == crate::Deadline::Named, "root resolves every made deadline");
        let number = Some(new.number);
        if let Some(cadence) = new.cadence {
            if !cadence.fits(new.flags.ended_by) {
                return Err(problem(number, Refusal::Cadence));
            }
            // A fresh task owes at most the requester reminder besides the cadence’s slot.
            if new.spec.asks && limits.inbox_messages < 2 {
                return Err(crate::capacity::batch_problem(
                    number,
                    Refusal::Busy,
                    creator,
                    batch,
                    crate::capacity::inbox(new.number, limits),
                ));
            }
        }
        if !crate::flags::valid(new.flags, new.executor, creator, new.recipes.is_some())
            || (new.flags.ended_by == crate::EndedBy::Standing && new.tracked.is_some())
        {
            return Err(problem(number, Refusal::Contract));
        }
        match new.flags.ended_by {
            crate::EndedBy::Closer(closer) => {
                if !new.authority.delegation.kinds.contains(&crate::AuthorityExecutor::Procedure(closer.code)) {
                    return Err(problem(number, Refusal::Executor));
                }
            }
            crate::EndedBy::Result | crate::EndedBy::Requester | crate::EndedBy::Standing => {}
        }
        if crate::gathering::executor(new.executor) && !crate::gathering::shape(new) {
            return Err(problem(number, Refusal::Contract));
        }
        if domain.names.contains_key(&new.number) {
            return Err(problem(number, Refusal::Duplicate));
        }
        for earlier in batch.iter().take(at) {
            if earlier.number == new.number {
                return Err(problem(number, Refusal::Duplicate));
            }
        }
        if let Some(parent) = parent
            && new.project != parent.project
        {
            return Err(problem(number, Refusal::Project));
        }
        match creator {
            Party::Deployment { project } if project != new.project => return Err(problem(number, Refusal::Project)),
            Party::Deployment { .. } | Party::Task(_) | Party::Person(_) => {}
        }
        let mut in_project = 0_u32;
        for (_, id) in &domain.names {
            if domain.tasks.get(*id).expect("name indexes live task").record.project == new.project {
                in_project = in_project.saturating_add(1);
            }
        }
        for sibling in batch {
            if sibling.project == new.project {
                in_project = in_project.saturating_add(1);
            }
        }
        if in_project > limits.project_tasks {
            return Err(crate::capacity::batch_problem(
                number,
                Refusal::Project,
                creator,
                batch,
                crate::CapacityCause::ProjectTasks { limit: limits.project_tasks },
            ));
        }
        let mut adding = 0_u32;
        for row in batch {
            if row.project == new.project && row.tracked.is_some() {
                adding = adding.checked_add(1).expect("bounded batch");
            }
        }
        if let Err(why) = crate::goals::room(domain, new.project, adding, limits) {
            return Err(problem(number, why));
        }
        if new.spec.job.is_some() && !matches_job(new.executor) {
            return Err(problem(number, Refusal::Executor));
        }
        let executor = bound_executor(new.executor, bindings, at);
        match executor {
            Executor::Job { .. } => {
                if !job_creator(parent) {
                    return Err(problem(number, Refusal::Executor));
                }
                if let Err(why) = job_member(limits, &new.spec, &new.contract) {
                    return Err(problem(number, why));
                }
            }
            Executor::Agent { charter } => {
                if domain.charter_models(charter, domain.newest()).is_none() {
                    return Err(problem(number, Refusal::Executor));
                }
            }
            Executor::Procedure { code, .. } => {
                if code == 0 {
                    return Err(problem(number, Refusal::Executor));
                }
            }
            Executor::Person(crate::PersonAddress::Person(0)) => {
                return Err(problem(number, Refusal::Executor));
            }
            Executor::Person(crate::PersonAddress::Person(_) | crate::PersonAddress::Role(_)) => {}
        }
        if !valid_recurring(limits, creator, new) {
            return Err(problem(number, Refusal::Spec));
        }
        if !valid_spec(limits, &new.spec) {
            return Err(problem(number, Refusal::Spec));
        }
        if !crate::wake::valid(&new.wake) {
            return Err(problem(number, Refusal::Spec));
        }
        if !valid_contract(limits, &new.contract)
            || !person_report_floor(new.executor, &new.contract)
            || job_contract(&new.contract) && !matches_job(new.executor)
        {
            return Err(problem(number, Refusal::Contract));
        }
        if !valid_authority(limits, &new.authority) {
            return Err(problem(number, Refusal::AuthorityShape));
        }
        if let Some(choice) = &new.llm
            && let Err(why) = crate::llm::check(
                domain,
                executor,
                domain.newest(),
                &new.authority,
                choice,
                crate::llm::ChoiceSource::Fresh,
            )
        {
            return Err(problem(number, why));
        }
        if new.dependencies.len() > skein_lib::length::usize_of(limits.dependencies) {
            return Err(problem(number, Refusal::Dependencies));
        }
        for (index, dependency) in new.dependencies.iter().enumerate() {
            for earlier in new.dependencies.iter().take(index) {
                if earlier == dependency {
                    return Err(problem(number, Refusal::Dependencies));
                }
            }
            let mut known = false;
            for sibling in batch {
                if sibling.number == *dependency {
                    known = true;
                }
            }
            if maker.is_some() || person_creator(creator) {
                if let Some(row) = record(domain, *dependency) {
                    known = row.project == new.project;
                } else if !known
                    && let Some(row) = crate::control::place(places, *dependency)
                    && row.project == new.project
                {
                    match row.status {
                        crate::Status::Done => known = true,
                        how @ (crate::Status::Failed | crate::Status::Cancelled) => {
                            return Err(Problem::naming(number, Refusal::DependencyEnded { how }, &[*dependency]));
                        }
                    }
                }
            }
            if !known && let Some(parent) = parent {
                for delegate in &parent.delegates {
                    if delegate == dependency && domain.names.contains_key(dependency) {
                        known = true;
                    }
                }
            }
            if !known && let Some(parent) = parent {
                known = contains(&parent.references, *dependency) && domain.names.contains_key(dependency);
            }
            if !known
                && reads_project
                && parent.is_some()
                && maker.is_none()
                && let Some(row) = record(domain, *dependency)
            {
                known = row.project == new.project;
            }
            if !known {
                return Err(Problem::naming(number, Refusal::Dependencies, &[*dependency]));
            }
        }
    }
    Ok(())
}

/// A person's report can be answered in words (jig/docs/design/domain/people/README.md, 7).
pub(crate) fn person_report_floor(executor: Executor, contract: &Contract) -> bool {
    person_report_at_least(executor, contract, crate::REPORT_FLOOR)
}

pub(crate) fn person_report_at_least(executor: Executor, contract: &Contract, floor: u32) -> bool {
    match executor {
        Executor::Person(crate::PersonAddress::Person(_) | crate::PersonAddress::Role(_)) => match contract {
            Contract::Report { words } => *words >= floor,
            Contract::Approval { .. } | Contract::Verdict { .. } | Contract::Change { .. } | Contract::Job { .. } => {
                true
            }
        },
        Executor::Agent { .. } | Executor::Procedure { .. } | Executor::Job { .. } => true,
    }
}

/// A job delegates nothing and only a procedure creates one (jig/docs/design/domain/tasks/lifecycle.md, 3.1).
pub(crate) fn job_creator(parent: Option<&crate::TaskRecord>) -> bool {
    match parent {
        Some(parent) => match parent.executor() {
            Executor::Procedure { .. } => true,
            Executor::Agent { .. } | Executor::Person(_) | Executor::Job { .. } => false,
        },
        None => false,
    }
}

pub(crate) fn matches_job(executor: Executor) -> bool {
    match executor {
        Executor::Job { .. } => true,
        Executor::Agent { .. } | Executor::Procedure { .. } | Executor::Person(_) => false,
    }
}

pub(crate) fn job_contract(contract: &Contract) -> bool {
    match contract {
        Contract::Job { .. } => true,
        Contract::Approval { .. } | Contract::Report { .. } | Contract::Verdict { .. } | Contract::Change { .. } => {
            false
        }
    }
}

/// Shared admission and restore shape (jig/docs/design/domain/tasks/lifecycle.md, 3.1).
pub(crate) fn job_member(limits: &Limits, spec: &Spec, contract: &Contract) -> Result<(), Refusal> {
    let Some(job) = &spec.job else { return Err(Refusal::Spec) };
    if job.bytes.len() > skein_lib::length::usize_of(limits.spec_bytes)
        || job.deadline == skein_lib::Duration::ZERO
        || !spec.words.is_empty()
        || !spec.parameters.is_empty()
        || !spec.inputs.is_empty()
        || spec.asks
    {
        return Err(Refusal::Spec);
    }
    if !job_contract(contract) || !valid_contract(limits, contract) {
        return Err(Refusal::Contract);
    }
    Ok(())
}

fn valid_recurring(limits: &Limits, creator: Party, new: &New) -> bool {
    match &new.recurring {
        Some(template) => {
            let source = match new.funder {
                crate::Funder::Period { project, .. } => project == new.project,
                crate::Funder::Task(_) | crate::Funder::Pool { .. } | crate::Funder::Recurring { .. } => false,
            };
            let procedure = match new.executor {
                Executor::Procedure { code, .. } => code != 0,
                Executor::Agent { .. } | Executor::Person(_) | Executor::Job { .. } => false,
            };
            procedure
                && creator == (Party::Deployment { project: new.project })
                && source
                && template.key != 0
                && new.numbers == (crate::Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 })
                && crate::recurring::valid_template(limits, new.project, new.authority.budget.spend, &template.batch)
        }
        None => true,
    }
}

pub(crate) fn contains(numbers: &[u64], number: u64) -> bool {
    for candidate in numbers {
        if *candidate == number {
            return true;
        }
    }
    false
}

/// Pure bounded shape check used by the root before retaining a call body.
#[must_use]
pub fn valid_spec(limits: &Limits, spec: &Spec) -> bool {
    if spec.parameters.len() > skein_lib::length::usize_of(limits.parameters)
        || spec.inputs.len() > skein_lib::length::usize_of(limits.inputs)
        || !is_utf8(&spec.words)
        || spec.asks
            && (crate::questions::OWED_WORDS.len() > skein_lib::length::usize_of(limits.inbox_bytes)
                || crate::questions::ANSWER_NOTICE_BYTES > skein_lib::length::usize_of(limits.inbox_bytes))
    {
        return false;
    }
    for (at, input) in spec.inputs.iter().enumerate() {
        for earlier in spec.inputs.iter().take(at) {
            if earlier == input {
                return false;
            }
        }
    }
    if let Some(job) = &spec.job
        && job.bytes.len() > skein_lib::length::usize_of(limits.spec_bytes)
    {
        return false;
    }
    let mut bytes = spec.words.len();
    for parameter in &spec.parameters {
        match parameter {
            Parameter::Bytes { value, .. } => {
                if !is_utf8(value) {
                    return false;
                }
                let Some(total) = bytes.checked_add(value.len()) else {
                    return false;
                };
                bytes = total;
            }
            Parameter::Number { .. } | Parameter::Resource { .. } => {}
        }
    }
    bytes <= skein_lib::length::usize_of(limits.spec_bytes)
}

/// Pure bounded result-contract shape check before retaining a call body.
#[must_use]
pub fn valid_contract(limits: &Limits, contract: &Contract) -> bool {
    match contract {
        Contract::Job { bytes } => *bytes <= limits.result_bytes,
        Contract::Approval { state, part } => {
            if state.len() > skein_lib::length::usize_of(limits.result_bytes) {
                return false;
            }
            match &part.key {
                crate::PartKey::Number(_) => true,
                crate::PartKey::Path(segments) => {
                    if segments.len() > limits.hold_segments || segments.capacity() > limits.hold_segments {
                        return false;
                    }
                    let mut bytes = 0_usize;
                    for segment in segments {
                        let Some(total) = bytes.checked_add(segment.len()) else { return false };
                        bytes = total;
                    }
                    bytes <= skein_lib::length::usize_of(limits.hold_bytes)
                }
            }
        }
        Contract::Report { words } => *words <= limits.result_bytes,
        Contract::Change { words, choices, .. } => *words <= limits.result_bytes && valid_choices(limits, choices),
        Contract::Verdict { choices } => !choices.is_empty() && valid_choices(limits, choices),
    }
}

fn valid_choices(limits: &Limits, choices: &[crate::Verdict]) -> bool {
    if choices.len() > skein_lib::length::usize_of(limits.contract_choices) {
        return false;
    }
    for (at, choice) in choices.iter().enumerate() {
        if !crate::verdict::rules_valid(choice, limits.result_bytes) || choice.followups > limits.batch {
            return false;
        }
        for earlier in choices.iter().take(at) {
            if earlier.code == choice.code {
                return false;
            }
        }
    }
    true
}

/// Pure bounded permission-value shape check before retaining a call body.
#[must_use]
pub fn valid_authority(limits: &Limits, value: &Authority) -> bool {
    if value.grants.len() > skein_lib::length::usize_of(limits.authority_grants)
        || value.note_resources.len() > skein_lib::length::usize_of(limits.authority_grants)
        || value.delegation.kinds.len() > skein_lib::length::usize_of(limits.executor_kinds)
        || value.notes.0 & !7 != 0
    {
        return false;
    }
    let mut bytes = 0_usize;
    for grant in &value.grants {
        if grant.pattern.segments.len() > skein_lib::length::usize_of(limits.authority_segments) {
            return false;
        }
        for segment in &grant.pattern.segments {
            let Some(total) = bytes.checked_add(segment.len()) else {
                return false;
            };
            bytes = total;
        }
        match &grant.pattern.last {
            Last::Exact(last) | Last::Open(last) => {
                let Some(total) = bytes.checked_add(last.len()) else {
                    return false;
                };
                bytes = total;
            }
        }
    }
    for scope in &value.note_resources {
        if scope.pattern.segments.len() > skein_lib::length::usize_of(limits.authority_segments) {
            return false;
        }
        for segment in &scope.pattern.segments {
            let Some(total) = bytes.checked_add(segment.len()) else { return false };
            bytes = total;
        }
        match &scope.pattern.last {
            Last::Exact(last) | Last::Open(last) => {
                let Some(total) = bytes.checked_add(last.len()) else { return false };
                bytes = total;
            }
        }
    }
    bytes <= skein_lib::length::usize_of(limits.authority_bytes)
}

/// Shape bound for a batch retained before its resources have been reported.
/// Structural and financial admission is still checked when the batch resumes.
#[must_use]
pub fn bounded_batch(limits: &Limits, batch: &[New]) -> bool {
    if batch.is_empty() || !within(limits, batch) {
        return false;
    }
    for member in batch {
        if !valid_spec(limits, &member.spec)
            || !valid_contract(limits, &member.contract)
            || !valid_authority(limits, &member.authority)
            || member.dependencies.len() > skein_lib::length::usize_of(limits.dependencies)
            || member.holdings.len() > skein_lib::length::usize_of(limits.holdings)
        {
            return false;
        }
        for holding in &member.holdings {
            let name = match holding {
                crate::Holding::Write { resource, .. } => resource,
                crate::Holding::Slot { pool, .. } => pool,
            };
            if !crate::holds::valid_name(limits, name) {
                return false;
            }
        }
    }
    true
}

pub(crate) fn within(limits: &Limits, batch: &[New]) -> bool {
    if batch.len() > skein_lib::length::usize_of(limits.batch) {
        return false;
    }
    match crate::batch_bytes(batch) {
        Some(bytes) => bytes <= u64::from(limits.batch_bytes),
        None => false,
    }
}

fn live_room(domain: &Domain, limits: &Limits, size: u32) -> bool {
    domain.names.len().saturating_add(size) <= limits.tasks
        && domain.tasks.capacity().saturating_sub(domain.tasks.len()) >= size
}

fn check_placed(domain: &Domain, creator: Party) -> Result<(), Problem> {
    let number = match creator {
        Party::Task(number) => number,
        Party::Person(_) | Party::Deployment { .. } => return Ok(()),
    };
    let Some(parent) = record(domain, number) else {
        return Err(problem(Some(number), Refusal::Unknown));
    };
    match parent.executor() {
        Executor::Agent { .. } => {}
        Executor::Procedure { .. } | Executor::Person(_) | Executor::Job { .. } => return Ok(()),
    }
    if let Some(hold) = crate::placed::delegation_hold(domain, number) {
        return Err(problem(Some(number), Refusal::Placed { hold }));
    }
    Ok(())
}
