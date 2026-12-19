//! Judgements and flights for the keyed standalone Save.
use crate::{change, work_members::CreatingOffer, work_opening::creating_offer};
use alloc::boxed::Box;
use jig_domain_core::{self as core, ProcedureStep, StepEnd, people, tasks};
use jig_domain_link::JobBound;
use skein_forge::api::{Answer, Error, Read};
use skein_lib::{Env, List, Map, ReplyTo, Token, bytes};
use temper_engine_domain_boundary::wire::Asking;
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_translate::change_delegate::{JobRoom, write_delegate};
use temper_protocol_worker_wire::{
    decode_publish_ways_result, decode_written_parameter,
    v1::{self, Record},
};

const PREFIX: &[u8] = b"ways-";
const CODE: u32 = forge::PUBLISH_WAYS_CODE;
const KIND: u32 = forge::PUBLISH_WAYS_KIND;
const UNREAD: &[u8] = b"the publication reply was lost; the branch could not be checked";

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub connector: u16,
    pub bound: Option<JobBound>,
}

#[derive(Hash, Debug)]
pub struct Flights {
    reading: Map<Token, (u64, Observation)>,
    waiting: Map<Token, ReplyTo>,
}

#[derive(Clone, Copy, Hash, Debug)]
pub enum Observation {
    Tip,
    Branches,
    Reconcile,
}

impl Flights {
    #[must_use]
    pub fn new(bound: u32) -> Self {
        Self { reading: Map::with_capacity(bound), waiting: Map::with_capacity(bound) }
    }

    #[must_use]
    pub fn reading(&self, task: u64) -> bool {
        for (_, (pending, _)) in &self.reading {
            if *pending == task {
                return true;
            }
        }
        false
    }

    #[must_use]
    pub fn begin_read(&mut self, owner: Token, task: u64, observation: Observation) -> bool {
        self.reading.insert(owner, (task, observation)).is_ok()
    }

    pub fn take_read(&mut self, owner: Token) -> Option<(u64, Observation)> {
        self.reading.remove(&owner)
    }

    #[must_use]
    pub fn wait(&mut self, token: Token, to: Token) -> bool {
        if self.waiting.contains_key(&token) {
            return false;
        }
        self.waiting.insert(token, ReplyTo::new(to)).expect("one waiter per retained Save");
        true
    }

    pub fn take_waiter(&mut self, token: Token) -> Option<ReplyTo> {
        self.waiting.remove(&token)
    }
}

pub fn member(
    forge: &forge::Domain,
    config: Config,
    env: &Env<Limits>,
    project: u32,
    parameter: Box<[u8]>,
    offer: Option<&CreatingOffer>,
) -> Result<(skein_forge::api::Repository, people::Member), people::Refusal> {
    let connector = config.connector;
    let mut authority = core::task_authority(creating_offer(offer)?);
    let home = forge.home(project).ok_or(lack(people::Lack::ResourceAccess))?;
    if !home.kinds.read || !home.kinds.push || !home.kinds.branch || home.role == forge::Role::Context {
        return Err(lack(people::Lack::ResourceAccess));
    }
    let bound = config.bound.ok_or(lack(people::Lack::TaskKind { executor: None }))?;
    if !authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(KIND)) {
        return Err(lack(people::Lack::TaskKind { executor: None }));
    }
    if authority.delegation.tasks <= 1 {
        return Err(lack(people::Lack::Tasks { left: 0 }));
    }
    if authority.delegation.depth == 0 {
        return Err(lack(people::Lack::Depth { most: 0 }));
    }
    if !forge::jobs::valid_written_parameter(&parameter, bound.spec) {
        return Err(people::Refusal::Limit { which: people::LimitKind::Spec });
    }
    let mut grants = List::with_capacity(env.limits.tasks.authority_grants);
    let mut push = false;
    let mut branch = false;
    for grant in change::change_grants(connector, env, home, &authority.grants, false, true)
        .or(Err(lack(people::Lack::Shape)))?
    {
        if grant.kind == 2 || grant.kind == 9 {
            push |= grant.kind == 2;
            branch |= grant.kind == 9;
            grants.push(grant).expect("restricted repository grants");
        }
    }
    if !push || !branch {
        return Err(lack(people::Lack::Grant { kind: if push { 9 } else { 2 } }));
    }
    // The mechanical procedure can delegate only one kind, never an agent
    // or an ordinary writable workspace. Its job gets the exact destination.
    authority.grants = grants.into_boxed();
    authority.delegation.kinds = Box::new([tasks::AuthorityExecutor::Job(KIND)]);
    authority.delegation.tasks = authority.delegation.tasks.saturating_sub(1);
    authority.delegation.depth = 1;
    authority.budget.spend = 0;
    authority.tools.0 = 0;
    let mut authority =
        core::authority_to_people(&core::tasks_authority(&authority)).ok_or(lack(people::Lack::Shape))?;
    authority.models = None;
    Ok((
        home.provider,
        people::Member {
            cadence: None,
            charter: None,
            recipe: None,
            recipes: None,
            executor: people::TaskExecutor::Procedure { connector, code: CODE },
            words: b"Publish ways".as_slice().into(),
            parameters: Box::new([people::Parameter::Bytes { name: forge::routing::WRITTEN_FILES, value: parameter }]),
            inputs: Box::new([]),
            contract: people::Contract::Report { words: env.limits.tasks.result_bytes },
            authority,
            budget: people::Budget::Named,
            deadline: people::Deadline::Named,
            wake: None,
            dependencies: Box::new([]),
            named: Box::new([]),
            symbols: Box::new([]),
            tracked: None,
            label: 0,
            flags: people::Flags::PLAIN,
            llm: None,
        },
    ))
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    let mut hash = skein_lib::sha256::Sha256::new();
    hash.update(bytes);
    hash.finish()
}

fn lack(lacking: people::Lack) -> people::Refusal {
    people::Refusal::Authority { proposable: None, lacking }
}

#[must_use]
pub fn files(parameter: &[u8]) -> [u8; 32] {
    digest(&decode_written_parameter(parameter).expect("judged Save parameter"))
}

/// Reoffer reads lost with this process, without losing the saved target or proposal.
#[must_use]
pub fn restored(forge: &forge::Domain, connector: u16) -> Box<[u64]> {
    let contexts = forge.procedure_contexts();
    let mut pending = List::with_capacity(contexts.len());
    for context in &contexts {
        if context.executor == (tasks::Executor::Procedure { connector, code: CODE })
            && let Some((_, row)) = forge.ways_write(context.task)
            && row.problem.is_none()
        {
            pending.push(context.task).expect("one wake per restored procedure");
        }
    }
    pending.into_boxed()
}

#[derive(Debug)]
pub enum Start {
    Step(ProcedureStep),
    Read { token: Token, row: forge::WaysWriting, which: Observation, read: Read },
    Finish(Completion),
}

#[must_use]
pub fn starting(forge: &forge::Domain, config: Config, limits: &Limits, context: &tasks::RunContext) -> Start {
    let task = context.task;
    let Some((token, row)) = forge.ways_write(task) else {
        return Start::Step(ProcedureStep::new(StepEnd::Result(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: Box::new([]),
        })));
    };
    if let Some(words) = &row.problem {
        return Start::Step(ProcedureStep::new(StepEnd::HoldFrom {
            why: tasks::Hold::Uncertain { entry: job_number(row.target.as_ref()) },
            source: Box::new(tasks::HoldSource::Account {
                connector: config.connector,
                entry: None,
                words: words.clone(),
            }),
        }));
    }
    let wait = ProcedureStep::new(StepEnd::Wait);
    if forge.first_ways_write(row.repository) != Some(task) {
        return Start::Step(wait);
    }
    let Some(home) = current_home(forge, context.project, row.repository) else {
        return Start::Finish(failed(token, row, b"the Save's repository is no longer the project's home"));
    };
    if let Some(target) = &row.target {
        if target.settling {
            return Start::Read {
                token,
                row: row.clone(),
                which: Observation::Reconcile,
                read: Read::Branch { branch: target.branch.clone() },
            };
        }
        if target.job.is_none() {
            if let Some(job) = delegate(config, limits, context, home, &target.branch, &row.files) {
                let mut next = wait;
                next.ops = Box::new([jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::Tasks(Box::new([job])),
                }]);
                return Start::Step(next);
            }
            return Start::Finish(failed(token, row, b"the role cannot publish the allocated ways branch"));
        }
        return Start::Step(wait);
    }
    let (which, read) = if row.base.is_some() {
        (Observation::Branches, Read::Branches { prefix: PREFIX.into() })
    } else {
        (Observation::Tip, Read::Branch { branch: home.landing.clone() })
    };
    Start::Read { token, row: row.clone(), which, read }
}

fn current_home(
    forge: &forge::Domain,
    project: u32,
    repository: skein_forge::api::Repository,
) -> Option<&forge::Repository> {
    let home = forge.home(project)?;
    if home.provider == repository { Some(home) } else { None }
}

fn job_number(target: Option<&forge::WaysTarget>) -> u64 {
    match target {
        Some(target) => target.job.unwrap_or_default(),
        None => 0,
    }
}

fn delegate(
    config: Config,
    limits: &Limits,
    context: &tasks::RunContext,
    home: &forge::Repository,
    branch: &[u8],
    files: &[u8; 32],
) -> Option<core::Delegate> {
    let parameter = forge::routing::written_parameter(&context.spec.parameters)?;
    if digest(&decode_written_parameter(parameter)?) != *files {
        return None;
    }
    let bound = config.bound?;
    let mut job = write_delegate(
        parameter,
        JobRoom { spec: bound.spec, result: bound.result, deadline: bound.deadline },
        &crate::delegates::delegation(context),
    )?;
    job.authority.grants = branch_grants(config.connector, limits, home, branch, &job.authority.grants)?;
    job.executor = tasks::Executor::Job { kind: KIND };
    Some(job)
}

fn branch_grants(
    connector: u16,
    limits: &Limits,
    home: &forge::Repository,
    branch: &[u8],
    held: &[tasks::Grant],
) -> Option<Box<[tasks::Grant]>> {
    let what = forge::routing::branch_what(branch, limits.forge.name_bytes)?;
    let name = forge::routing::resource_name(home, &what, limits.authority.segments)?;
    if branch.starts_with(&home.prefix) || !home.kinds.push || !home.kinds.branch || home.role == forge::Role::Context {
        return None;
    }
    let (last, prefix) = name.segments.split_last()?;
    let mut grants = List::with_capacity(2);
    for kind in [2, 9] {
        let mut covered = false;
        for grant in held {
            if grant.connector != connector || grant.kind != kind {
                continue;
            }
            let granted = core::authority::Pattern {
                segments: grant.pattern.segments.clone(),
                last: match &grant.pattern.last {
                    tasks::Last::Exact(last) => core::authority::Last::Exact(last.clone()),
                    tasks::Last::Open(prefix) => core::authority::Last::Open(prefix.clone()),
                },
            };
            covered |= core::authority::pattern_covers(&granted, &name);
        }
        if !covered {
            return None;
        }
        grants
            .push(tasks::Grant {
                connector,
                kind,
                pattern: tasks::Pattern { segments: Box::from(prefix), last: tasks::Last::Exact(last.clone()) },
            })
            .ok()?;
    }
    Some(grants.into_boxed())
}

#[derive(Debug)]
pub enum Outcome {
    Keep { token: Token, row: forge::WaysWriting },
    Finish(Completion),
    Reconcile { token: Token, row: forge::WaysWriting },
}

#[derive(Debug)]
pub struct Completion {
    pub token: Token,
    pub task: u64,
    pub repository: skein_forge::api::Repository,
    pub outcome: forge::ApplicationOutcome,
}

fn completed(token: Token, row: &forge::WaysWriting, outcome: forge::ApplicationOutcome) -> Completion {
    Completion { token, task: row.task, repository: row.repository, outcome }
}

fn failed(token: Token, row: &forge::WaysWriting, words: &[u8]) -> Completion {
    completed(token, row, forge::ApplicationOutcome::WaysWriteFailed(forge::WaysWriteFailed { words: words.into() }))
}

fn held(token: Token, mut row: forge::WaysWriting, words: Box<[u8]>) -> Completion {
    row.problem = Some(words);
    Completion {
        token,
        task: row.task,
        repository: row.repository,
        outcome: forge::ApplicationOutcome::WaysWriting(Box::new(row)),
    }
}

#[must_use]
pub fn unread(token: Token, row: forge::WaysWriting, which: Observation) -> Completion {
    match which {
        Observation::Tip | Observation::Branches => failed(token, &row, b"not enough room to read the forge for Save"),
        Observation::Reconcile => held(token, row, UNREAD.into()),
    }
}

#[must_use]
pub fn answered(
    forge: &forge::Domain,
    task: u64,
    which: Observation,
    result: Result<Answer, Error>,
) -> Option<Outcome> {
    let (token, row) = forge.ways_write(task)?;
    let mut row = row.clone();
    match which {
        Observation::Tip => {
            let Ok(Answer::Commit(commit)) = result else {
                return Some(Outcome::Finish(failed(token, &row, b"the forge could not pin the landing tip for Save")));
            };
            row.base = Some(commit);
        }
        Observation::Branches => {
            // Branches is a complete listing or the forge returns an error.
            let Ok(Answer::Branches(branches)) = result else {
                return Some(Outcome::Finish(failed(
                    token,
                    &row,
                    b"the forge could not list all ways branches for Save",
                )));
            };
            let Some(branch) = next_branch(&branches) else {
                return Some(Outcome::Finish(failed(token, &row, b"ways branch numbers are exhausted")));
            };
            row.target = Some(forge::WaysTarget { branch, job: None, proposal: None, settling: false });
        }
        Observation::Reconcile => {
            let target = row.target.as_ref()?;
            let proposal = target.proposal?;
            let explanation: &[u8] = if let Ok(Answer::Commit(commit)) = result {
                if commit == proposal.commit {
                    b"its proposed head is present, but that does not confirm creation"
                } else {
                    b"the branch is at a different head"
                }
            } else if let Err(Error::Missing) = result {
                b"the branch is absent"
            } else {
                b"the branch could not be checked"
            };
            let words = bytes::concat(&[b"The publication reply for ", &target.branch, b" was lost: ", explanation]);
            return Some(Outcome::Finish(held(token, row, words)));
        }
    }
    Some(Outcome::Keep { token, row })
}

fn decimal(suffix: &[u8]) -> bool {
    for digit in suffix {
        if !digit.is_ascii_digit() {
            return false;
        }
    }
    true
}

fn next_branch(branches: &[Box<[u8]>]) -> Option<Box<[u8]>> {
    let mut highest = 0;
    for branch in branches {
        let Some(suffix) = branch.strip_prefix(PREFIX) else { continue };
        if suffix.is_empty() || !decimal(suffix) {
            continue;
        }
        let mut number = 0_u64;
        for digit in suffix {
            number = number.checked_mul(10)?.checked_add(u64::from(digit.checked_sub(b'0')?))?;
        }
        highest = highest.max(number);
    }
    Some(bytes::concat(&[PREFIX, &forge::routing::decimal(highest.checked_add(1)?)]))
}

#[must_use]
pub fn made(forge: &forge::Domain, task: u64, child: u64) -> Option<(Token, Box<forge::WaysWriting>)> {
    let (token, row) = forge.ways_write(task)?;
    let mut row = row.clone();
    let target = row.target.as_mut()?;
    if target.job.is_none() {
        target.job = Some(child);
        Some((token, Box::new(row)))
    } else {
        None
    }
}

#[must_use]
pub fn refused(forge: &forge::Domain, task: u64) -> Option<Completion> {
    let (token, row) = forge.ways_write(task)?;
    let target = row.target.as_ref()?;
    if target.job.is_none() { Some(failed(token, row, b"the publish ways job could not be admitted")) } else { None }
}

#[derive(Debug)]
pub struct Proposed<'a> {
    pub tag: u64,
    pub branch: &'a [u8],
    pub base: [u8; 32],
    pub commit: [u8; 32],
}

#[derive(Debug)]
pub enum Admission {
    Repeat,
    Keep { token: Token, row: Box<forge::WaysWriting> },
}

#[must_use]
pub fn admit(
    forge: &forge::Domain,
    connector: u16,
    limits: &Limits,
    asking: Asking,
    context: &tasks::RunContext,
    Proposed { tag, branch, base, commit }: Proposed<'_>,
) -> Option<Admission> {
    let tasks::Party::Task(task) = context.requester else { return None };
    let (token, row) = forge.ways_write(task)?;
    let mut row = row.clone();
    let target = row.target.as_mut()?;
    let repository = forge.home(context.project)?;
    let attempt = asking.attempt.raw();
    if context.executor != (tasks::Executor::Job { kind: KIND })
        || target.job != Some(context.task)
        || target.settling
        || asking.run.raw() != context.task
        || row.base != Some(base)
        || target.branch.as_ref() != branch
        || branch.starts_with(&repository.prefix)
        || repository.provider != row.repository
        || !repository.kinds.push
        || !repository.kinds.branch
        || tag != forge::tag(row.repository.forge, row.repository.repository)
        || repository.role == forge::Role::Context
    {
        return None;
    }
    branch_grants(connector, limits, repository, branch, &context.authority.grants)?;
    // A task amendment cannot substitute another batch for the one Save judged.
    let mut bytes = skein_lib::Reader::new(&context.spec.job.as_ref()?.bytes);
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut bytes).ok()?;
    if !bytes.is_empty() || digest(&spec.request) != row.files {
        return None;
    }
    let proposal = forge::WaysProposal { attempt, commit };
    if let Some(prior) = target.proposal {
        return if prior == proposal { Some(Admission::Repeat) } else { None };
    }
    target.proposal = Some(proposal);
    Some(Admission::Keep { token, row: Box::new(row) })
}

/// Consume only the fenced worker's settled job record. A ref observation
/// cannot distinguish an accepted write from another writer's same-head create.
#[must_use]
pub fn saved(forge: &forge::Domain, connector: u16, record: &core::Record) -> Option<Outcome> {
    if let core::Record::Tasks(tasks::Stored::Attempt(attempt)) = record
        && attempt.ended.is_some()
        && attempt.end != Some(tasks::EndKind::Finished)
        && let Some((token, row)) = forge.ways_job(attempt.task)
        && let Some(target) = &row.target
        && !target.settling
        && let Some(proposal) = target.proposal
        && proposal.attempt == attempt.attempt
    {
        return Some(Outcome::Reconcile { token, row: row.clone() });
    }
    let core::Record::Tasks(tasks::Stored::Ended(job)) = record else { return None };
    if job.executor() == (tasks::Executor::Procedure { connector, code: CODE }) {
        let (token, row) = forge.ways_write(job.number)?;
        if match &row.target {
            Some(target) => target.proposal.is_none(),
            None => true,
        } {
            return Some(Outcome::Finish(failed(token, row, b"the Save ended without publishing a branch")));
        }
        return None;
    }
    if job.executor() != (tasks::Executor::Job { kind: KIND }) {
        return None;
    }
    let tasks::Party::Task(task) = job.requester else { return None };
    let (token, row) = forge.ways_write(task)?;
    let mut row = row.clone();
    let target = row.target.as_ref()?;
    if target.job != Some(job.number) || target.settling {
        return None;
    }
    let Some(proposal) = target.proposal else {
        return Some(Outcome::Finish(failed(token, &row, b"the Save did not publish a branch")));
    };
    if proposal.attempt == job.attempt
        && let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Job { bytes })) = &job.phase
        && let Some(result) = decode_publish_ways_result(bytes)
    {
        match result.outcome {
            v1::Publication::Pushed(commit) if commit.commit == proposal.commit => {
                let outcome = forge::ApplicationOutcome::WaysPushed(forge::WaysPushed {
                    branch: target.branch.clone(),
                    commit: proposal.commit,
                });
                return Some(Outcome::Finish(completed(token, &row, outcome)));
            }
            v1::Publication::Exists => {
                row.target = None;
                return Some(Outcome::Keep { token, row });
            }
            v1::Publication::Pushed(_) => {}
        }
    }
    Some(Outcome::Reconcile { token, row })
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with strings and vectors"
)]
mod tests {
    use super::*;
    use skein_lib::{Queue, Time, Wall};
    use temper_engine_step_kit::start::limits;

    const TASK: u64 = 12;
    const TOKEN: u64 = 5;
    const PROPOSED: [u8; 32] = [2; 32];

    fn branches(names: &[&[u8]]) -> Answer {
        Answer::Branches(names.iter().map(|name| Box::from(*name)).collect())
    }

    /// What the Save asked, the forge's answer, and what the Save does with it.
    type Row = (Observation, Option<forge::WaysTarget>, Result<Answer, Error>, &'static str);

    /// A forge keeping the Save of task 12, written to `ways-1` once it proposes a head.
    fn saving(target: Option<forge::WaysTarget>) -> forge::Domain {
        let mut forge = change::tests::adopted();
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
        let outcome = forge::ApplicationOutcome::WaysWriting(Box::new(forge::WaysWriting {
            task: TASK,
            files: [1; 32],
            repository: skein_forge::api::Repository { forge: 1, repository: 1 },
            base: None,
            target,
            problem: None,
        }));
        let record = forge::Stored::Application { token: TOKEN, until: Wall::from_nanos(u64::MAX), outcome };
        forge::step(&mut forge, &env.with(env.limits.forge), forge::Event::Restore { record }, &mut Queue::uncapped());
        forge
    }

    fn proposed() -> forge::WaysTarget {
        let proposal = forge::WaysProposal { attempt: 1, commit: PROPOSED };
        forge::WaysTarget {
            branch: b"ways-1".as_slice().into(),
            job: Some(9),
            proposal: Some(proposal),
            settling: false,
        }
    }

    /// What the Save does with the forge's answer: the branch it takes or the head it pins, or the words it ends or
    /// holds with.
    fn judged(outcome: Option<Outcome>) -> String {
        let words = |outcome: &forge::ApplicationOutcome| {
            if let forge::ApplicationOutcome::WaysWriteFailed(failed) = outcome {
                format!("ends: {}", String::from_utf8_lossy(&failed.words))
            } else if let forge::ApplicationOutcome::WaysWriting(row) = outcome {
                format!("holds: {}", String::from_utf8_lossy(row.problem.as_deref().expect("a problem")))
            } else {
                panic!("an unexpected outcome: {outcome:?}")
            }
        };
        match outcome {
            Some(Outcome::Keep { row, .. }) => match (row.target, row.base) {
                (Some(target), _) => format!("takes {}", String::from_utf8_lossy(&target.branch)),
                (None, Some(_)) => "pins the tip".into(),
                (None, None) => panic!("kept with nothing taken"),
            },
            Some(Outcome::Finish(done)) => words(&done.outcome),
            Some(Outcome::Reconcile { .. }) => panic!("a read never reconciles"),
            None => "nothing".into(),
        }
    }

    #[test]
    fn a_save_reads_the_forge_to_take_the_next_ways_branch_or_to_end_in_words() {
        let missing = Err(Error::Missing);
        let rows: Vec<Row> = vec![
            (Observation::Branches, None, Ok(branches(&[])), "takes ways-1"),
            // The next number follows the highest, in decimal, and names that are no number are not counted.
            (
                Observation::Branches,
                None,
                Ok(branches(&[b"ways-2", b"ways-10", b"ways-not-a-number", b"main"])),
                "takes ways-11",
            ),
            (Observation::Branches, None, Ok(branches(&[b"ways-", b"ways-3x", b"ways-007"])), "takes ways-8"),
            (
                Observation::Branches,
                None,
                Ok(branches(&[b"ways-18446744073709551615"])),
                "ends: ways branch numbers are exhausted",
            ),
            (
                Observation::Branches,
                None,
                Err(Error::TooLarge(skein_forge::api::Excess::unnamed())),
                "ends: the forge could not list all ways branches for Save",
            ),
            (Observation::Tip, None, Ok(Answer::Commit([3; 32])), "pins the tip"),
            (Observation::Tip, None, missing.clone(), "ends: the forge could not pin the landing tip for Save"),
            (
                Observation::Reconcile,
                Some(proposed()),
                Ok(Answer::Commit(PROPOSED)),
                "holds: The publication reply for ways-1 was lost: its proposed head is present, but that does not confirm creation",
            ),
            (
                Observation::Reconcile,
                Some(proposed()),
                Ok(Answer::Commit([4; 32])),
                "holds: The publication reply for ways-1 was lost: the branch is at a different head",
            ),
            (
                Observation::Reconcile,
                Some(proposed()),
                missing,
                "holds: The publication reply for ways-1 was lost: the branch is absent",
            ),
            (
                Observation::Reconcile,
                Some(proposed()),
                Err(Error::Forbidden),
                "holds: The publication reply for ways-1 was lost: the branch could not be checked",
            ),
            // Nothing to reconcile before a head is proposed.
            (Observation::Reconcile, None, Err(Error::Forbidden), "nothing"),
        ];
        for (which, target, result, expected) in rows {
            let forge = saving(target);
            let outcome = answered(&forge, TASK, which, result.clone());
            assert_eq!(judged(outcome), expected, "{which:?} answered {result:?}");
        }
    }
}
