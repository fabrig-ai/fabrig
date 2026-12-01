//! Translate change calls to bounded task delegations (temper/docs/design/domain/root-translation.md, 1).
use crate::{
    CHANGE_CODE, ChangeAfter, ChangeBranch, ChangeCall, ChangeLanding, ChangeLlm, ChangeQuestions, change_llm,
};
use alloc::boxed::Box;
use forge::routing::{
    append, branch_parts, branch_what, change_parameters, decimal, repository_name, resource_name, tree_branch,
};
use jig_domain_core::{Core, Delegate, Model};
use jig_domain_core_vocabulary::authority;
use jig_domain_core_vocabulary::people;
use jig_domain_core_vocabulary::tasks;
use skein_lib::List;
use temper_engine_domain_forge::{self as forge, commit_text};
use temper_engine_domain_forge_change as forge_change;

/// Borrow the children and bounds only while translating a change; the root owns routing and admission.
#[derive(Debug)]
pub struct Inputs<'a> {
    pub core: &'a Core,
    pub forge: &'a forge::Domain,
    pub connector: u16,
    pub forge_limits: &'a forge::Limits,
    pub task_limits: &'a tasks::Limits,
    pub authority_segments: u32,
}

/// One builder's terms, borrowed for the translation only.
#[derive(Debug)]
pub struct Origin<'a> {
    pub authority: &'a tasks::Authority,
    pub tasks_left: u32,
    pub source: Option<&'a OpenedSource>,
}

#[derive(Debug)]
pub struct OpenedSource {
    pub title: Box<[u8]>,
    pub parameter: Box<[u8]>,
    pub handed: Option<HandedSource>,
}
#[derive(Debug)]
pub struct HandedSource {
    pub holder: u64,
    pub text: Box<[u8]>,
}

/// Why a change delegation could not be built.
#[derive(Debug)]
pub enum ChangeBuildRefused {
    Task(tasks::Refusal),
    Speed { model: u8, speed: skein_lib::Name<32> },
}

/// Express a build refusal in jig's task vocabulary.
#[must_use]
pub fn task_refusal(refusal: ChangeBuildRefused) -> tasks::Refusal {
    match refusal {
        ChangeBuildRefused::Task(why) => why,
        ChangeBuildRefused::Speed { model, .. } => tasks::Refusal::Llm { model, why: tasks::LlmFault::Speed },
    }
}

/// A change's expansion either refuses the batch or answers in the host's words.
#[derive(Debug)]
pub enum ChangeRefused {
    Refusal(tasks::Refusal),
    Words(Box<[u8]>),
}

#[derive(Debug)]
pub enum ChangeHead {
    Own,
    Held(Box<[u8]>),
    Prepared(Box<[u8]>),
}

#[derive(Debug)]
pub struct RecipeSetup<'a> {
    pub task: u64,
    pub context: &'a tasks::DelegationContext,
    pub change: &'a ChangeCall,
    pub repository: &'a forge::Repository,
    pub base: Box<[u8]>,
    pub text: Option<Box<[u8]>>,
    pub llm: ChangeLlm,
}

const LANDING: &[u8] = b"landing: the recipe decides where this change lands; omit landing or name that branch";
const MINE: &[u8] = b"branch mine: in a way the goal's closer lands its held branch whole";

impl Inputs<'_> {
    pub fn prepare_recipe(&self, member: &mut Delegate, setup: RecipeSetup<'_>) -> Result<(), ChangeRefused> {
        let RecipeSetup { task, context, change, repository, base, text, llm } = setup;
        if change.branch.is_some() {
            return Err(ChangeRefused::Words(MINE.into()));
        }
        if let Some(landing) = &change.landing
            && self.change_landing(task, repository, Some(landing))? != base
        {
            return Err(ChangeRefused::Words(LANDING.into()));
        }
        if change.merge.is_some()
            && !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::MERGE_KIND))
        {
            return Err(ChangeRefused::Words(
                b"change's merge: its authority does not delegate to the merge job.".as_slice().into(),
            ));
        }
        self.change_repairs(change, repository, &base)?;
        let authority = &mut member.authority;
        authority.grants = match self.change_grants(repository, &authority.grants, false, false) {
            Ok(grants) => grants,
            Err(why) => return Err(ChangeRefused::Refusal(why)),
        };
        authority.delegation.tasks = authority
            .delegation
            .tasks
            .min(self.forge_limits.change_policy.tasks)
            .min(context.tasks_left.saturating_sub(1));
        authority.delegation.depth = authority.delegation.depth.min(2);
        authority.notes = tasks::Scopes(0);
        authority.note_resources = Box::new([]);
        let mut parameters = List::with_capacity(self.task_limits.parameters);
        temper_engine_domain_ways::work::change::rebase_parameters(
            core::mem::replace(&mut member.spec.parameters, Box::new([])),
            &mut parameters,
            &base,
            text.as_ref(),
        )
        .or(Err(ChangeRefused::Refusal(tasks::Refusal::Spec)))?;
        if llm != ChangeLlm::default() {
            parameters
                .push(tasks::Parameter::Bytes { name: 11, value: change_llm::spell(None, &llm) })
                .or(Err(ChangeRefused::Refusal(tasks::Refusal::Spec)))?;
        }
        if let Err(why) = add_change_options(&mut parameters, change) {
            return Err(ChangeRefused::Refusal(why));
        }
        member.spec.parameters = parameters.into_boxed();
        Ok(())
    }

    /// Intersect the run's grants with the resources the change reads and writes.
    pub fn change_grants(
        &self,
        repository: &forge::Repository,
        held_grants: &[tasks::Grant],
        dispatch: bool,
        taking: bool,
    ) -> Result<Box<[tasks::Grant]>, tasks::Refusal> {
        let name = resource_name(repository, &forge::What::Repository, self.authority_segments)
            .ok_or(tasks::Refusal::AuthorityShape)?;
        let exact = tasks::Pattern {
            segments: Box::from(name.segments.get(..3).expect("repository prefix")),
            last: tasks::Last::Exact(repository.name.clone()),
        };
        let descendants =
            authority::Pattern { segments: name.segments.clone(), last: authority::Last::Open(Box::new([])) };
        let mut grants = List::with_capacity(self.task_limits.authority_grants);
        for grant in held_grants {
            if grant.connector != self.connector
                || !(forge::CHANGE_KINDS.contains(&grant.kind)
                    || forge::READ_KINDS.contains(&grant.kind)
                    || (taking && grant.kind == 9)
                    || (dispatch && (grant.kind == 16 || grant.kind == 17)))
            {
                continue;
            }
            // Exact repository and descendant patterns keep sibling repositories out,
            // even when the chat holds an open forge or repository-name prefix.
            let held = authority::Pattern {
                segments: grant.pattern.segments.clone(),
                last: match &grant.pattern.last {
                    tasks::Last::Exact(bytes) => authority::Last::Exact(bytes.clone()),
                    tasks::Last::Open(bytes) => authority::Last::Open(bytes.clone()),
                },
            };
            // Change writes name branches or pulls; only reads also name the repository itself.
            if forge::READ_KINDS.contains(&grant.kind)
                && authority::pattern_covers(&held, &name)
                && grants.push(tasks::Grant { pattern: exact.clone(), ..grant.clone() }).is_err()
            {
                return Err(tasks::Refusal::AuthorityShape);
            }
            let pattern = if authority::pattern_at_most(&held, &descendants) {
                Some(grant.pattern.clone())
            } else if authority::pattern_at_most(&descendants, &held) {
                Some(tasks::Pattern { segments: name.segments.clone(), last: tasks::Last::Open(Box::new([])) })
            } else {
                None
            };
            if let Some(pattern) = pattern
                && grants.push(tasks::Grant { pattern, ..grant.clone() }).is_err()
            {
                return Err(tasks::Refusal::AuthorityShape);
            }
        }
        Ok(grants.into_boxed())
    }

    fn change_questions(&self, project: u32, change: &ChangeCall) -> forge_change::Route {
        match change.questions {
            Some(ChangeQuestions::None) => forge_change::Route::None,
            Some(ChangeQuestions::Up) => forge_change::Route::Up,
            None => self.forge.project_questions(project),
        }
    }

    pub fn change_member(
        &self,
        task: u64,
        context: &tasks::DelegationContext,
        change: &ChangeCall,
        earlier: &[Delegate],
        spend: u64,
    ) -> Result<Delegate, ChangeRefused> {
        let repository = match self.change_repository(context.project, change.repository.as_deref()) {
            Ok(repository) => repository,
            Err(why) => return Err(ChangeRefused::Refusal(why)),
        };
        let head = self.change_branch(task, &repository, change, earlier)?;
        if change.merge.is_some()
            && !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::MERGE_KIND))
        {
            return Err(ChangeRefused::Words(Box::from(
                b"change's merge: its authority does not delegate to the merge job.".as_slice(),
            )));
        }
        let base = self.change_destination(task, &repository, change)?;
        self.change_repairs(change, &repository, &base)?;
        let origin = Origin { authority: &context.authority, tasks_left: context.tasks_left, source: None };
        let draft = match head {
            ChangeHead::Prepared(source) => {
                let goal = self.core.tasks.task(task).expect("the calling goal");
                let mut change = change.clone();
                change.words.clone_from(&goal.spec.words);
                self.prepared_change(origin, &change, &repository, base, source, spend)
            }
            ChangeHead::Held(branch) => self.chat_change(origin, change, &repository, base, Some(branch), spend),
            ChangeHead::Own => self.chat_change(origin, change, &repository, base, None, spend),
        };
        match draft {
            Ok(member) => Ok(member),
            Err(refusal) => match refusal {
                ChangeBuildRefused::Task(why) => Err(ChangeRefused::Refusal(why)),
                ChangeBuildRefused::Speed { model, speed } => {
                    Err(ChangeRefused::Words(self.speed_refusal(model, speed.as_bytes())))
                }
            },
        }
    }

    fn change_repairs(
        &self,
        change: &ChangeCall,
        repository: &forge::Repository,
        base: &[u8],
    ) -> Result<(), ChangeRefused> {
        if let Some(commit) = change.repairs {
            let red = self.forge.landing_red(repository.provider, &commit, base);
            if red != forge::LandingRed::Red {
                let name = repository_name(repository);
                // Fixed refusal words, commit digits, and the two bounded branch names.
                let capacity = 128_u32
                    .checked_add(u32::try_from(name.len()).expect("repository name fits u32"))
                    .expect("bounded repository name")
                    .checked_add(self.forge_limits.name_bytes.saturating_mul(2))
                    .expect("bounded repairs refusal");
                let mut words = List::with_capacity(capacity);
                append(&mut words, b"repairs: ");
                append(&mut words, &commit_text(&commit));
                match red {
                    forge::LandingRed::Unknown => {
                        append(&mut words, b" is no live landing of temper's in ");
                        append(&mut words, &name);
                        append(&mut words, b".");
                    }
                    forge::LandingRed::Elsewhere { branch } => {
                        append(&mut words, b" landed into ");
                        append(&mut words, &branch);
                        append(&mut words, b", not ");
                        append(&mut words, base);
                        append(&mut words, b".");
                    }
                    forge::LandingRed::NotRed => append(&mut words, b" is red in no tier."),
                    forge::LandingRed::Red => unreachable!("red landings admit repairs"),
                }
                return Err(ChangeRefused::Words(words.into_boxed()));
            }
        }
        Ok(())
    }

    pub fn change_repository(&self, project: u32, named: Option<&[u8]>) -> Result<forge::Repository, tasks::Refusal> {
        let repositories = self.forge.writable_repositories(project);
        let mut chosen = None;
        for repository in &repositories {
            let fits = match named {
                Some(named) => repository_name(repository).as_ref() == named,
                None => repositories.len() == 1,
            };
            if fits {
                if chosen.is_some() {
                    return Err(tasks::Refusal::Unknown);
                }
                chosen = Some(*repository);
            }
        }
        Ok(chosen.ok_or(tasks::Refusal::Unknown)?.clone())
    }

    /// Resolve the nearest held goal branch through the requester chain (domain/forge/branches.md, 1).
    fn change_goal_branch(
        &self,
        task: u64,
        repository: &forge::Repository,
    ) -> Result<Option<Box<[u8]>>, ChangeRefused> {
        let task_state = &self.core.tasks;
        let Some(mut current) = task_state.task(task) else { return Ok(None) };
        let root = task_state.root(task).ok_or(ChangeRefused::Refusal(tasks::Refusal::Unknown))?;
        // Each step visits one requester, including the calling task itself.
        for _ in 0..=current.depth {
            if let Some(branch) = self.held_goal_branch_in_tree(root, current.number, repository)? {
                return Ok(Some(branch));
            }
            let tasks::Party::Task(parent) = current.requester else { break };
            let Some(parent) = task_state.task(parent) else { break };
            current = parent;
        }
        Ok(None)
    }

    pub fn held_goal_branch(
        &self,
        task: u64,
        repository: &forge::Repository,
    ) -> Result<Option<Box<[u8]>>, ChangeRefused> {
        let root = self.core.tasks.root(task).ok_or(ChangeRefused::Refusal(tasks::Refusal::Unknown))?;
        self.held_goal_branch_in_tree(root, task, repository)
    }

    fn held_goal_branch_in_tree(
        &self,
        root: u64,
        task: u64,
        repository: &forge::Repository,
    ) -> Result<Option<Box<[u8]>>, ChangeRefused> {
        let branch = tree_branch(repository, root, b'g', task, None, self.forge_limits.name_bytes)
            .ok_or(ChangeRefused::Refusal(tasks::Refusal::Spec))?;
        let name = forge::Name {
            forge: repository.provider.forge,
            repository: repository.provider.repository,
            what: branch_what(&branch, self.forge_limits.name_bytes)
                .ok_or(ChangeRefused::Refusal(tasks::Refusal::Spec))?,
        };
        if let Some(hold) = self.forge.hold(&name)
            && hold.task == task
        {
            return Ok(Some(branch));
        }
        Ok(None)
    }

    /// Keep ordinary child destinations on their held goal branch (domain/forge/branches.md, 1).
    pub fn change_destination(
        &self,
        task: u64,
        repository: &forge::Repository,
        change: &ChangeCall,
    ) -> Result<Box<[u8]>, ChangeRefused> {
        if change.branch == Some(ChangeBranch::Mine) && change.landing.is_none() {
            return Ok(repository.landing.clone());
        }
        let base = self.change_landing(task, repository, change.landing.as_ref())?;
        if change.branch != Some(ChangeBranch::Mine)
            && let Some(goal) = self.change_goal_branch(task, repository)?
            && base != goal
        {
            return Err(ChangeRefused::Words(Box::from(
                b"landing: this task's goal holds a branch; land child changes into it, then land it whole with branch mine.".as_slice(),
            )));
        }
        Ok(base)
    }

    fn change_landing(
        &self,
        task: u64,
        repository: &forge::Repository,
        landing: Option<&ChangeLanding>,
    ) -> Result<Box<[u8]>, ChangeRefused> {
        match landing {
            None => Ok(match self.change_goal_branch(task, repository)? {
                Some(branch) => branch,
                None => repository.landing.clone(),
            }),
            Some(ChangeLanding::Branch(branch)) => {
                branch_parts(branch, self.forge_limits.name_bytes)
                    .ok_or(ChangeRefused::Refusal(tasks::Refusal::Spec))?;
                Ok(branch.clone())
            }
            Some(ChangeLanding::Goal) => match self.change_goal_branch(task, repository)? {
                Some(branch) => Ok(branch),
                None => {
                    let repository = repository_name(repository);
                    // Fixed refusal, bounded repository name and period.
                    let count = u32::try_from(repository.len()).expect("bounded repository name").saturating_add(64);
                    let mut words = List::with_capacity(count);
                    append(&mut words, b"landing goal: this task holds no goal branch in ");
                    append(&mut words, &repository);
                    append(&mut words, b".");
                    Err(ChangeRefused::Words(words.into_boxed()))
                }
            },
        }
    }

    pub fn change_branch(
        &self,
        task: u64,
        repository: &forge::Repository,
        change: &ChangeCall,
        earlier: &[Delegate],
    ) -> Result<ChangeHead, ChangeRefused> {
        refuse_named_branch(repository, change)?;
        let Some(ChangeBranch::Mine) = &change.branch else { return Ok(ChangeHead::Own) };
        let choice = b"mine";
        if change.branch == Some(ChangeBranch::Mine) && change.landing == Some(ChangeLanding::Goal) {
            return Err(ChangeRefused::Words(Box::from(
                b"branch mine with landing goal: a branch cannot land into itself.".as_slice(),
            )));
        }
        let root = self.core.tasks.root(task).ok_or(ChangeRefused::Refusal(tasks::Refusal::Unknown))?;
        let branch = tree_branch(repository, root, b'g', task, None, self.forge_limits.name_bytes)
            .ok_or(ChangeRefused::Refusal(tasks::Refusal::Spec))?;
        let name = forge::Name {
            forge: repository.provider.forge,
            repository: repository.provider.repository,
            what: branch_what(&branch, self.forge_limits.name_bytes)
                .ok_or(ChangeRefused::Refusal(tasks::Refusal::Spec))?,
        };
        let held = match self.forge.hold(&name) {
            Some(hold) => hold.task == task,
            None => false,
        };
        if !held {
            let repository = repository_name(repository);
            // The fixed refusal and choice fit eighty bytes, beside the repository name.
            let count = u32::try_from(repository.len()).expect("bounded repository name").saturating_add(80);
            let mut words = List::with_capacity(count);
            append(&mut words, b"branch ");
            append(&mut words, choice);
            append(&mut words, b": this task holds no ");
            append(&mut words, b"goal");
            append(&mut words, b" branch in ");
            append(&mut words, &repository);
            append(&mut words, b".");
            return Err(ChangeRefused::Words(words.into_boxed()));
        }
        if let Some(number) = self.landing_on_source(repository.provider, &branch, None) {
            let mut words = List::with_capacity(70); // Fixed refusal and task number.
            append(&mut words, b"branch ");
            append(&mut words, choice);
            append(&mut words, b": change task ");
            append(&mut words, &decimal(number));
            append(&mut words, b" is on it already.");
            return Err(ChangeRefused::Words(words.into_boxed()));
        }
        for prior in earlier {
            if prior.spec.parameters.contains(&tasks::Parameter::Resource {
                name: 1,
                connector: self.connector,
                resource: forge::tag(repository.provider.forge, repository.provider.repository),
            }) && (prior.spec.parameters.contains(&tasks::Parameter::Bytes { name: 3, value: branch.clone() })
                || prior.spec.parameters.contains(&tasks::Parameter::Bytes {
                    name: forge::routing::PREPARED_SOURCE,
                    value: branch.clone(),
                }))
            {
                let mut words = List::with_capacity(64); // Fixed refusal and either branch choice.
                append(&mut words, b"branch ");
                append(&mut words, choice);
                append(&mut words, b": an earlier change of this call is on it.");
                return Err(ChangeRefused::Words(words.into_boxed()));
            }
        }
        Ok(match self.forge.dot_goal(&name) {
            forge::DotGoal::Goal => ChangeHead::Prepared(branch),
            forge::DotGoal::Project | forge::DotGoal::Unrecorded | forge::DotGoal::Documents => {
                ChangeHead::Held(branch)
            }
        })
    }

    #[must_use]
    pub fn landing_on_source(
        &self,
        repository: skein_forge::api::Repository,
        source: &[u8],
        except: Option<u64>,
    ) -> Option<u64> {
        for number in self.forge.changes_for(repository, self.forge_limits.changes) {
            let row = self.forge.change(number).expect("listed change");
            if Some(number) != except && row.writing_branch() == source && self.core.tasks.task(number).is_some() {
                return Some(number);
            }
        }
        None
    }

    /// The tasks child has already found the failing model. Recover the named speed
    /// for its refusal: the main and a sub-agent can name that model at different speeds.
    #[must_use]
    pub fn refused_speed(&self, model: u8, choice: &tasks::LlmChoice) -> Option<skein_lib::Name<32>> {
        // Resolving a charter keeps this row's declared speed names and their order.
        let configured = self.core.settings.configured().models.get(usize::from(model));
        for entry in core::iter::once(&choice.main).chain(&choice.subagents) {
            if entry.model != model {
                continue;
            }
            if let Some(speed) = entry.speed
                && speed.as_bytes() != tasks::STANDARD_SPEED
            {
                if let Some(configured) = configured
                    && configured.speed_named(speed.as_bytes()).is_some()
                {
                    continue;
                }
                return Some(speed);
            }
        }
        None
    }

    fn speed_refusal(&self, model: u8, speed: &[u8]) -> Box<[u8]> {
        let configured = self.core.settings.configured().models.get(usize::from(model));
        let mut words = List::uncapped();
        append(&mut words, b"speed ");
        append(&mut words, speed);
        append(&mut words, b" is not one ");
        model_words(&mut words, model, configured);
        append(&mut words, b" declares; it declares ");
        let speeds = match configured {
            Some(configured) => configured.speeds.as_ref(),
            None => &[],
        };
        if speeds.is_empty() {
            append(&mut words, b"none");
        }
        for (index, item) in speeds.iter().enumerate() {
            if index != 0 {
                append(&mut words, b", ");
            }
            append(&mut words, &item.name);
        }
        words.into_boxed()
    }

    /// Expand one change with its share of the call's remaining authority.
    pub fn chat_change(
        &self,
        origin: Origin<'_>,
        change: &ChangeCall,
        repository: &forge::Repository,
        base: Box<[u8]>,
        branch: Option<Box<[u8]>>,
        spend: u64,
    ) -> Result<Delegate, ChangeBuildRefused> {
        let head = match branch {
            Some(branch) => ChangeHead::Held(branch),
            None => ChangeHead::Own,
        };
        self.build_change(origin, change, repository, base, head, None, spend)
    }

    /// A goal's prepared landing delegate (temper/docs/design/domain/forge/goal-plan.md, 4).
    pub fn prepared_change(
        &self,
        origin: Origin<'_>,
        change: &ChangeCall,
        repository: &forge::Repository,
        base: Box<[u8]>,
        source: Box<[u8]>,
        spend: u64,
    ) -> Result<Delegate, ChangeBuildRefused> {
        self.build_change(origin, change, repository, base, ChangeHead::Prepared(source), None, spend)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the resolved branch and landing accompany the admitted change context"
    )]
    #[expect(clippy::too_many_lines, reason = "the change delegate keeps its authority and plan parameters together")]
    pub fn build_change(
        &self,
        origin: Origin<'_>,
        change: &ChangeCall,
        repository: &forge::Repository,
        base: Box<[u8]>,
        head: ChangeHead,
        way: Option<&[u8]>,
        spend: u64,
    ) -> Result<Delegate, ChangeBuildRefused> {
        let Origin { authority: terms, tasks_left, source } = origin;
        let producer_charter = change.producer.unwrap_or(self.forge.charters().change);
        let review_charter = self.forge.charters().review;
        if self.core.charter(producer_charter).is_none() || self.core.charter(review_charter).is_none() {
            return Err(ChangeBuildRefused::Task(tasks::Refusal::Executor));
        }
        for (charter, choice) in [(producer_charter, &change.llm.producer), (review_charter, &change.llm.review)] {
            if let Some(choice) = choice
                && let Err(why) = self.core.tasks.check_llm(charter, terms.models, choice)
            {
                if let tasks::Refusal::Llm { model, why: tasks::LlmFault::Speed } = why
                    && let Some(speed) = self.refused_speed(model, choice)
                {
                    return Err(ChangeBuildRefused::Speed { model, speed });
                }
                return Err(ChangeBuildRefused::Task(why));
            }
        }
        // The procedure takes a task and a level, and its producer another of each; with none at
        // all, the delegation's own admission names the missing authority.
        if tasks_left == 1 {
            return Err(ChangeBuildRefused::Task(tasks::Refusal::Tree));
        }
        if terms.delegation.depth == 1 {
            return Err(ChangeBuildRefused::Task(tasks::Refusal::Depth));
        }
        if spend <= self.core.authority.rules().minimum_run_spend {
            return Err(ChangeBuildRefused::Task(tasks::Refusal::Funding));
        }
        let mut authority = terms.clone();
        let (prepared, titled) = match &head {
            ChangeHead::Prepared(_) => (true, true),
            ChangeHead::Held(_) => (false, true),
            ChangeHead::Own => (false, false),
        };
        authority.grants = match self.change_grants(repository, &authority.grants, false, source.is_some() || prepared)
        {
            Ok(grants) => grants,
            Err(why) => return Err(ChangeBuildRefused::Task(why)),
        };
        let mut kinds = List::with_capacity(6);
        kinds.push(tasks::AuthorityExecutor::Charter(producer_charter)).expect("producer kind");
        if producer_charter != review_charter {
            kinds.push(tasks::AuthorityExecutor::Charter(review_charter)).expect("review kind");
        }
        let questions = self.change_questions(repository.project, change);
        let gates = self
            .forge
            .held_gates(self.forge_limits, repository, &base, forge::Touched::UNKNOWN)
            .ok_or(ChangeBuildRefused::Task(tasks::Refusal::Spec))?;
        for gate in &gates {
            if gate.kind == forge_change::GateKind::Person
                && !kinds.as_slice().contains(&tasks::AuthorityExecutor::Role(1))
            {
                kinds.push(tasks::AuthorityExecutor::Role(1)).expect("one person gate role");
            }
        }
        // Opened changes also hold the person gate's role for covering approval rules.
        // A run's origin retains its existing gate expansion.
        if source.is_some()
            && self.opening_person_gate(repository, &base)
            && !kinds.as_slice().contains(&tasks::AuthorityExecutor::Role(1))
        {
            kinds.push(tasks::AuthorityExecutor::Role(1)).expect("one person gate role");
        }
        if terms.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::MERGE_KIND)) {
            kinds.push(tasks::AuthorityExecutor::Job(forge::MERGE_KIND)).expect("merge kind");
        }
        if prepared && terms.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::HEAD_KIND)) {
            kinds.push(tasks::AuthorityExecutor::Job(forge::HEAD_KIND)).expect("head kind");
        }
        let handed = match source {
            Some(source) => source.handed.as_ref(),
            None => None,
        };
        let way = match handed {
            Some(handed) => Some(handed.text.as_ref()),
            None => way,
        };
        authority.delegation.kinds = if way.is_some() {
            // A goal's branch lands with its recipe's gates, within the closer's own authority.
            terms.delegation.kinds.clone()
        } else {
            kinds.into_boxed()
        };
        authority.delegation.tasks = self.forge_limits.change_policy.tasks.min(tasks_left.saturating_sub(1));
        authority.delegation.depth = 2.min(authority.delegation.depth.saturating_sub(1));
        authority.budget.spend = spend;
        authority.notes = tasks::Scopes(0);
        authority.note_resources = Box::new([]);
        let mut parameters = List::with_capacity(self.task_limits.parameters);
        for parameter in change_parameters(self.connector, repository.provider, base) {
            if parameters.push(parameter).is_err() {
                return Err(ChangeBuildRefused::Task(tasks::Refusal::Spec));
            }
        }
        if let Some(source) = source
            && (parameters.push(tasks::Parameter::Bytes { name: 10, value: source.title.clone() }).is_err()
                || parameters.push(tasks::Parameter::Bytes { name: 19, value: source.parameter.clone() }).is_err())
        {
            return Err(ChangeBuildRefused::Task(tasks::Refusal::Spec));
        }
        if let Some(handed) = handed
            && parameters.push(tasks::Parameter::Number { name: 20, value: handed.holder }).is_err()
        {
            return Err(ChangeBuildRefused::Task(tasks::Refusal::Spec));
        }
        match head {
            ChangeHead::Held(branch) => {
                if parameters.push(tasks::Parameter::Bytes { name: 3, value: branch }).is_err()
                    || (way.is_none() && parameters.push(tasks::Parameter::Number { name: 11, value: 1 }).is_err())
                {
                    return Err(ChangeBuildRefused::Task(tasks::Refusal::Spec));
                }
            }
            ChangeHead::Prepared(source) => {
                if parameters
                    .push(tasks::Parameter::Bytes { name: forge::routing::PREPARED_SOURCE, value: source })
                    .is_err()
                {
                    return Err(ChangeBuildRefused::Task(tasks::Refusal::Spec));
                }
            }
            ChangeHead::Own => {}
        }
        if titled {
            let mut title = change.words.as_ref();
            for (index, byte) in change.words.iter().enumerate() {
                if *byte == b'\n' {
                    let first = change.words.get(..index).expect("first line within words");
                    title = first.strip_suffix(b"\r").unwrap_or(first);
                    break;
                }
            }
            if !title.is_empty() && parameters.push(tasks::Parameter::Bytes { name: 10, value: title.into() }).is_err()
            {
                return Err(ChangeBuildRefused::Task(tasks::Refusal::Spec));
            }
        }
        if (change.producer.is_some() || change.llm != ChangeLlm::default())
            && parameters
                .push(tasks::Parameter::Bytes { name: 11, value: change_llm::spell(change.producer, &change.llm) })
                .is_err()
        {
            return Err(ChangeBuildRefused::Task(tasks::Refusal::Spec));
        }
        if let Some(text) = way {
            if parameters.push(tasks::Parameter::Bytes { name: forge::WAY_CHANGE, value: text.into() }).is_err() {
                return Err(ChangeBuildRefused::Task(tasks::Refusal::Spec));
            }
        } else if questions == forge_change::Route::Up
            && parameters.push(tasks::Parameter::Number { name: 14, value: 2 }).is_err()
        {
            return Err(ChangeBuildRefused::Task(tasks::Refusal::Spec));
        }
        if let Err(why) = add_change_options(&mut parameters, change) {
            return Err(ChangeBuildRefused::Task(why));
        }
        Ok(Delegate {
            recipe: None,
            recipes: None,
            charter: None,
            charter_scope: tasks::CharterScope::Project,
            deadline: tasks::Deadline::Named,
            executor: tasks::Executor::Procedure { connector: self.connector, code: CHANGE_CODE },
            spec: tasks::Spec {
                job: None,
                asks: false,
                words: change.words.clone(),
                parameters: parameters.into_boxed(),
                inputs: Box::new([]),
            },
            // Leave room for the pull's words and address as well as the merge id.
            contract: tasks::Contract::Change {
                connector: self.connector,
                kind: 1,
                words: self.task_limits.result_bytes,
                choices: Box::new([]),
            },
            authority,
            llm: None,
            symbolic_grants: Box::new([]),
            dependencies: Box::new([]),
            wake: Some(tasks::WakePolicy::DEFAULT),
            tracked: None,
            label: 0,
            flags: tasks::Flags::PLAIN,
            budget: people::Budget::Named,
        })
    }

    fn opening_person_gate(&self, repository: &forge::Repository, base: &[u8]) -> bool {
        for held in self.forge.landing_rules(repository.project) {
            if !held.rule.approvals.is_empty() && forge::covers(&held.rule, repository, base, forge::Touched::UNKNOWN) {
                return true;
            }
        }
        false
    }
}

/// Share descendants equally, redistributing room beyond a member's policy cap.
pub fn change_task_rooms(
    cap: u32,
    context: &tasks::DelegationContext,
    count: u32,
) -> Result<Box<[u32]>, ChangeRefused> {
    let available = context.tasks_left;
    if count == 1 && available == 0 {
        return Ok(Box::new([0]));
    }
    if u64::from(available) < u64::from(count).saturating_mul(2) {
        return Err(change_task_refusal(available, count));
    }
    let mut rooms = List::with_capacity(count);
    for _ in 0..count {
        rooms.push(0_u32).expect("one room per change");
    }
    let mut rooms = rooms.into_boxed();
    let mut left = available.saturating_sub(count);
    let mut active = count;
    // Each pass fills a share or reaches a policy cap; a final pass assigns the remainder.
    for _round in 0..count.saturating_add(1) {
        if left == 0 || active == 0 {
            break;
        }
        let share = left.checked_div(active).expect("nonempty share").max(1);
        active = 0;
        for room in &mut rooms {
            let take = cap.saturating_sub(*room).min(share).min(left);
            *room = room.saturating_add(take);
            left = left.saturating_sub(take);
            if *room < cap {
                active = active.saturating_add(1);
            }
        }
    }
    Ok(rooms)
}

fn change_task_refusal(available: u32, count: u32) -> ChangeRefused {
    let mut words = List::with_capacity(384);
    append(&mut words, b"change batch: task tree limit; available ");
    append(&mut words, &decimal(u64::from(available)));
    append(&mut words, b" tasks, required ");
    append(&mut words, &decimal(u64::from(count).saturating_mul(2)));
    append(&mut words, b" (one change task and at least one descendant per member). ");
    if available >= 2 {
        append(&mut words, b"Fewer changes per call can fit; ended tasks still count against lifetime authority.");
    } else {
        append(
            &mut words,
            b"Fewer changes per call cannot help: even one change needs two tasks of lifetime authority.",
        );
    }
    ChangeRefused::Words(words.into_boxed())
}

pub fn change_plan_authority(context: &tasks::DelegationContext, changes: &[ChangeCall]) -> Result<(), ChangeRefused> {
    let plan = match changes {
        [change] => {
            change.name.is_some()
                || change.landing.is_some()
                || change.branch.is_some()
                || !change.after.is_empty()
                || change.questions.is_some()
                || change.repairs.is_some()
                || change.merge.is_some()
                || change.producer.is_some()
                || change.llm != ChangeLlm::default()
        }
        _ => true,
    };
    let control = jig_domain_core::ToolFamilies::JIG.control.0;
    if plan && context.authority.tools.0 & control != control {
        let mut merge = false;
        for change in changes {
            merge |= change.merge.is_some();
        }
        let words: &[u8] = if merge {
            b"change's merge is a plan's: this task's authority lacks the control family (amend, cancel, release)."
        } else {
            b"change's landing, branch, name, after, questions, repairs, changes, producer and llm are a plan's: this task's authority lacks the control family (amend, cancel, release)."
        };
        return Err(ChangeRefused::Words(Box::from(words)));
    }
    Ok(())
}

pub fn change_batch_spend(context: &tasks::DelegationContext, count: u32) -> Result<u64, ChangeRefused> {
    let available = context
        .numbers
        .budget
        .checked_sub(context.numbers.spent)
        .ok_or(ChangeRefused::Refusal(tasks::Refusal::Funding))?
        .checked_sub(context.numbers.spent_below)
        .ok_or(ChangeRefused::Refusal(tasks::Refusal::Funding))?
        .checked_sub(context.numbers.reserved)
        .ok_or(ChangeRefused::Refusal(tasks::Refusal::Funding))?;
    let spend = (available / 2).checked_div(u64::from(count)).ok_or(ChangeRefused::Refusal(tasks::Refusal::Batch))?;
    Ok(spend)
}

pub fn change_dependencies(
    change: &ChangeCall,
    earlier: &[ChangeCall],
) -> Result<Box<[jig_domain_core::Dependency]>, ChangeRefused> {
    for prior in earlier {
        if change.name.is_some() && change.name == prior.name {
            return Err(ChangeRefused::Refusal(tasks::Refusal::Duplicate));
        }
    }
    let Ok(dependency_count) = u32::try_from(change.after.len()) else {
        return Err(ChangeRefused::Refusal(tasks::Refusal::Dependencies));
    };
    let mut dependencies = List::with_capacity(dependency_count);
    for after in &change.after {
        let dependency = match after {
            ChangeAfter::Task(number) => jig_domain_core::Dependency::Existing(*number),
            ChangeAfter::Name(name) => {
                let mut found = None;
                for (at, prior) in earlier.iter().enumerate() {
                    if prior.name.as_deref() == Some(name.as_ref()) {
                        found = Some(u32::try_from(at).expect("bounded change batch"));
                        break;
                    }
                }
                jig_domain_core::Dependency::Batch(found.ok_or(ChangeRefused::Refusal(tasks::Refusal::Dependencies))?)
            }
        };
        dependencies.push(dependency).expect("bounded change dependencies");
    }
    Ok(dependencies.into_boxed())
}

/// Resolve the requester's held branch before building any delegate (domain/forge/change/README.md, 1).
pub fn refuse_named_branch(repository: &forge::Repository, change: &ChangeCall) -> Result<(), ChangeRefused> {
    let Some(ChangeBranch::Named(branch)) = &change.branch else { return Ok(()) };
    let reason = if forge::routing::copy_ref(&repository.prefix, branch).is_some() {
        b" is a copy ref and cannot be used as a change source.".as_slice()
    } else {
        b": only mine can be handed in as a change branch.".as_slice()
    };
    Err(ChangeRefused::Words(skein_lib::bytes::concat(&[b"branch ", branch, reason])))
}

#[must_use]
pub fn prepared_parameter_conflict(parameters: &[tasks::Parameter]) -> bool {
    let mut prepared = false;
    let mut other = false;
    for parameter in parameters {
        match parameter {
            tasks::Parameter::Bytes { name: forge::routing::PREPARED_SOURCE, .. } => prepared = true,
            tasks::Parameter::Number { name: 11, .. } | tasks::Parameter::Bytes { name: 3 | 16..=19, .. } => {
                other = true;
            }
            tasks::Parameter::Number { .. } | tasks::Parameter::Bytes { .. } | tasks::Parameter::Resource { .. } => {}
        }
    }
    prepared && other
}

pub fn add_change_options(parameters: &mut List<tasks::Parameter>, change: &ChangeCall) -> Result<(), tasks::Refusal> {
    if let Some(commit) = change.repairs
        && parameters.push(tasks::Parameter::Bytes { name: 12, value: commit_text(&commit) }).is_err()
    {
        return Err(tasks::Refusal::Spec);
    }
    if let Some(commit) = change.merge
        && parameters.push(tasks::Parameter::Bytes { name: 16, value: commit_text(&commit) }).is_err()
    {
        return Err(tasks::Refusal::Spec);
    }
    Ok(())
}

fn model_words(words: &mut List<u8>, model: u8, configured: Option<&Model>) {
    if let Some(configured) = configured
        && !configured.is_hole()
    {
        append(words, &configured.name);
    } else {
        append(words, b"model ");
        append(words, &decimal(u64::from(model)));
    }
}
