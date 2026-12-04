//! The forge's keyed standalone Save (temper/docs/design/domain/forge/change/written.md, 4).
use super::{Decision, Delivery, Domain, Env, Limits, Work, forge, forge_route, people, tasks, work};
use crate::wire::{Answer as WorkerAnswer, Asking};
use alloc::boxed::Box;
use jig_domain_contract::{Up, procedures, requests};
use jig_domain_core::{self as core, ProcedureStep, StepEnd};
use skein_forge::api::{Answer, Error, Read};
use skein_lib::{List, Map, Queue, ReplyTo, Token, bytes};
use temper_engine_domain_procedures::change;
use temper_engine_domain_translate::change_delegate::{JobRoom, write_delegate};
use temper_protocol_worker_wire::{
    decode_publish_ways_result, decode_written_parameter,
    v1::{self, Record},
};

const PREFIX: &[u8] = b"ways-";
const CODE: u32 = forge::PUBLISH_WAYS_CODE;
const KIND: u32 = forge::PUBLISH_WAYS_KIND;

#[derive(Hash, Debug)]
pub(crate) struct Flights {
    reading: Map<Token, (u64, Observation)>,
    waiting: Map<Token, ReplyTo>,
}

#[derive(Clone, Copy, Hash, Debug)]
pub(super) enum Observation {
    Tip,
    Branches,
    Reconcile,
}

impl Flights {
    pub(crate) fn new(bound: u32) -> Self {
        Self { reading: Map::with_capacity(bound), waiting: Map::with_capacity(bound) }
    }
}

pub(super) fn admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: work::Admission,
    project: u32,
    parameter: Box<[u8]>,
    facts: &requests::PartyFacts,
) {
    let work::Admission { request, token, retention } = admission;
    let files = digest(&decode_written_parameter(&parameter).expect("judged Save parameter"));
    let mut out = Queue::uncapped();
    let (repository, member) = match member(domain, env, project, parameter, facts.creating_offer.as_deref()) {
        Ok(value) => value,
        Err(why) => {
            domain.forge.opening(
                &crate::translate::environment_forge(env),
                request,
                token,
                retention,
                Some(forge::ApplicationOutcome::CoreRefused(why)),
                &mut out,
            );
            forge_route::outputs(domain, env, decision, &mut out);
            return;
        }
    };
    let ready = domain.forge.ways_opening(
        &crate::translate::environment_forge(env),
        request,
        token,
        retention,
        (repository, files),
        &mut out,
    );
    forge_route::outputs(domain, env, decision, &mut out);
    if ready {
        let intent = requests::PartyIntent::one(
            requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
        );
        super::forge_up(domain, Up::Requests(requests::Up::Part { request, intent }));
    }
}

fn member(
    domain: &Domain,
    env: &Env<Limits>,
    project: u32,
    parameter: Box<[u8]>,
    offer: Option<&work::CreatingOffer>,
) -> Result<(skein_forge::api::Repository, people::Member), people::Refusal> {
    let connector = domain.config.forge_connector;
    let mut authority = core::task_authority(work::creating_offer(offer)?);
    let home = domain.forge.home(project).ok_or(lack(people::Lack::ResourceAccess))?;
    if !home.kinds.read || !home.kinds.push || !home.kinds.branch || home.role == forge::Role::Context {
        return Err(lack(people::Lack::ResourceAccess));
    }
    let bound = domain.config.publish_kind.ok_or(lack(people::Lack::TaskKind { executor: None }))?;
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

/// Reoffer reads lost with this process, without losing the saved target or proposal.
pub(super) fn restored(domain: &mut Domain) {
    let contexts = domain.forge.procedure_contexts();
    let mut pending = List::with_capacity(contexts.len());
    for context in &contexts {
        if context.executor == (tasks::Executor::Procedure { connector: domain.config.forge_connector, code: CODE })
            && let Some((_, row)) = domain.forge.ways_write(context.task)
            && row.problem.is_none()
        {
            pending.push(context.task).expect("one wake per restored procedure");
        }
    }
    for task in pending.into_boxed() {
        wake(domain, task);
    }
}

pub(super) fn wake(domain: &mut Domain, task: u64) {
    super::forge_up(domain, Up::Procedures(procedures::Up::Wake { task }));
}

pub(super) fn reply_pending(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    to: Token,
) -> bool {
    if let Some(forge::ApplicationOutcome::WaysWriting(row)) = domain.forge.application_outcome(token)
        && row.problem.is_none()
    {
        if domain.publishing.waiting.contains_key(&token) {
            super::emit(
                decision,
                &env.limits,
                Delivery::WebReply {
                    to: ReplyTo::new(to),
                    reply: people::Reply::Outcome(people::Outcome::Again(people::Again::Busy)),
                },
            );
        } else {
            domain.publishing.waiting.insert(token, ReplyTo::new(to)).expect("one waiter per retained Save");
        }
        return true;
    }
    false
}

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    context: &tasks::RunContext,
    step: u64,
) {
    let task = context.task;
    let connector = domain.config.forge_connector;
    let next = starting(domain, env, decision, context);
    domain.work.push(super::procedure_step(connector, task, step, CODE, next));
}

fn starting(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    context: &tasks::RunContext,
) -> ProcedureStep {
    let task = context.task;
    let Some((token, row)) = domain.forge.ways_write(task) else {
        return ProcedureStep::new(StepEnd::Result(tasks::TaskResult::Report { words: Box::new([]) }));
    };
    if let Some(words) = &row.problem {
        return ProcedureStep::new(StepEnd::HoldFrom {
            why: tasks::Hold::Uncertain { entry: job_number(row.target.as_ref()) },
            source: Box::new(tasks::HoldSource::Account {
                connector: domain.config.forge_connector,
                entry: None,
                words: words.clone(),
            }),
        });
    }
    if domain.forge.first_ways_write(row.repository) != Some(task) {
        return ProcedureStep::new(StepEnd::Wait);
    }
    let row = row.clone();
    let wait = ProcedureStep::new(StepEnd::Wait);
    let Some(home) = current_home(domain, context.project, row.repository) else {
        fail(domain, env, decision, token, &row, b"the Save's repository is no longer the project's home");
        return wait;
    };
    if let Some(target) = &row.target {
        if target.settling {
            if !read(domain, &row, Observation::Reconcile, Read::Branch { branch: target.branch.clone() }) {
                hold(
                    domain,
                    env,
                    decision,
                    token,
                    row,
                    b"the publication reply was lost; the branch could not be checked",
                );
            }
        } else if target.job.is_none() {
            if let Some(job) = delegate(domain, env, context, home, &target.branch, &row.files) {
                let mut next = wait;
                next.ops = Box::new([jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::Tasks(Box::new([job])),
                }]);
                return next;
            }
            fail(domain, env, decision, token, &row, b"the role cannot publish the allocated ways branch");
        }
        return wait;
    }
    let (observation, call) = if row.base.is_some() {
        (Observation::Branches, Read::Branches { prefix: PREFIX.into() })
    } else {
        (Observation::Tip, Read::Branch { branch: home.landing.clone() })
    };
    if !read(domain, &row, observation, call) {
        fail(domain, env, decision, token, &row, b"not enough room to read the forge for Save");
    }
    wait
}

fn current_home(domain: &Domain, project: u32, repository: skein_forge::api::Repository) -> Option<&forge::Repository> {
    let home = domain.forge.home(project)?;
    if home.provider == repository { Some(home) } else { None }
}

fn job_number(target: Option<&forge::WaysTarget>) -> u64 {
    match target {
        Some(target) => target.job.unwrap_or_default(),
        None => 0,
    }
}

fn delegate(
    domain: &Domain,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    home: &forge::Repository,
    branch: &[u8],
    files: &[u8; 32],
) -> Option<core::Delegate> {
    let parameter = forge::routing::written_parameter(&context.spec.parameters)?;
    if digest(&decode_written_parameter(parameter)?) != *files {
        return None;
    }
    let bound = domain.config.publish_kind?;
    let mut job = write_delegate(
        parameter,
        JobRoom { spec: bound.spec, result: bound.result, deadline: bound.deadline },
        &temper_engine_domain_procedures::delegates::delegation(context),
    )?;
    job.authority.grants =
        branch_grants(domain.config.forge_connector, &env.limits, home, branch, &job.authority.grants)?;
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

fn read(domain: &mut Domain, row: &forge::WaysWriting, which: Observation, read: Read) -> bool {
    for (_, (task, _)) in &domain.publishing.reading {
        if *task == row.task {
            return true;
        }
    }
    let Some(serial) = domain.next_effect_owner.checked_add(1) else { return false };
    let Some(owner) = forge::root_read(serial) else { return false };
    if domain.publishing.reading.insert(owner, (row.task, which)).is_err() {
        return false;
    }
    domain.next_effect_owner = serial;
    domain.work.push(Work::Forge(forge::Event::Client(skein_forge_client::Event::Read {
        owner,
        repository: row.repository,
        read,
    })));
    true
}

pub(super) fn take_read(domain: &mut Domain, owner: Token) -> Option<(u64, Observation)> {
    domain.publishing.reading.remove(&owner)
}

pub(super) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    (task, which): (u64, Observation),
    result: Result<Answer, Error>,
) {
    let Some((token, row)) = domain.forge.ways_write(task) else { return };
    let mut row = row.clone();
    match which {
        Observation::Tip => {
            let Ok(Answer::Commit(commit)) = result else {
                return fail(domain, env, decision, token, &row, b"the forge could not pin the landing tip for Save");
            };
            row.base = Some(commit);
        }
        Observation::Branches => {
            // Branches is a complete listing or the forge returns an error.
            let Ok(Answer::Branches(branches)) = result else {
                return fail(
                    domain,
                    env,
                    decision,
                    token,
                    &row,
                    b"the forge could not list all ways branches for Save",
                );
            };
            let Some(branch) = next_branch(&branches) else {
                return fail(domain, env, decision, token, &row, b"ways branch numbers are exhausted");
            };
            row.target = Some(forge::WaysTarget { branch, job: None, proposal: None, settling: false });
        }
        Observation::Reconcile => {
            let Some(target) = &row.target else { return };
            let Some(proposal) = target.proposal else { return };
            let explanation: &[u8] = match result {
                Ok(Answer::Commit(commit)) if commit == proposal.commit => {
                    b"its proposed head is present, but that does not confirm creation"
                }
                Ok(Answer::Commit(_)) => b"the branch is at a different head",
                Err(Error::Missing) => b"the branch is absent",
                Ok(_) | Err(_) => b"the branch could not be checked",
            };
            let words = bytes::concat(&[b"The publication reply for ", &target.branch, b" was lost: ", explanation]);
            hold(domain, env, decision, token, row, &words);
            return;
        }
    }
    save(domain, env, decision, token, forge::ApplicationOutcome::WaysWriting(Box::new(row)));
    wake(domain, task);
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
    Some(bytes::concat(&[PREFIX, &forge_route::decimal(highest.checked_add(1)?)]))
}

pub(super) fn made(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64, child: u64) {
    let Some((token, row)) = domain.forge.ways_write(task) else { return };
    let mut row = row.clone();
    let Some(target) = &mut row.target else { return };
    if target.job.is_none() {
        target.job = Some(child);
        save(domain, env, decision, token, forge::ApplicationOutcome::WaysWriting(Box::new(row)));
    }
}

pub(super) fn refused(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64) {
    if let Some((token, row)) = domain.forge.ways_write(task)
        && let Some(target) = &row.target
        && target.job.is_none()
    {
        let row = row.clone();
        fail(domain, env, decision, token, &row, b"the publish ways job could not be admitted");
    }
}

pub(super) struct Proposed<'a> {
    pub tag: u64,
    pub branch: &'a [u8],
    pub base: [u8; 32],
    pub commit: [u8; 32],
}

pub(super) fn ask(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    asking: Asking,
    context: &tasks::RunContext,
    proposal: Proposed<'_>,
) -> WorkerAnswer {
    if admit(domain, env, decision, asking, context, proposal).is_some() {
        WorkerAnswer::PublicationAdmitted
    } else {
        WorkerAnswer::Unadmitted { words: b"the Save did not authorize this branch creation".as_slice().into() }
    }
}

fn admit(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    asking: Asking,
    context: &tasks::RunContext,
    Proposed { tag, branch, base, commit }: Proposed<'_>,
) -> Option<()> {
    let tasks::Party::Task(task) = context.requester else { return None };
    let (token, row) = domain.forge.ways_write(task)?;
    let mut row = row.clone();
    let target = row.target.as_mut()?;
    let repository = domain.forge.home(context.project)?;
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
    branch_grants(domain.config.forge_connector, &env.limits, repository, branch, &context.authority.grants)?;
    // A task amendment cannot substitute another batch for the one Save judged.
    let mut bytes = skein_lib::Reader::new(&context.spec.job.as_ref()?.bytes);
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut bytes).ok()?;
    if !bytes.is_empty() || digest(&spec.request) != row.files {
        return None;
    }
    let proposal = forge::WaysProposal { attempt, commit };
    if let Some(prior) = target.proposal {
        return if prior == proposal { Some(()) } else { None };
    }
    target.proposal = Some(proposal);
    save(domain, env, decision, token, forge::ApplicationOutcome::WaysWriting(Box::new(row)));
    Some(())
}

/// Consume only the fenced worker's settled job record. A ref observation
/// cannot distinguish an accepted write from another writer's same-head create.
pub(super) fn saved(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, record: &core::Record) {
    if let core::Record::Tasks(tasks::Stored::Attempt(attempt)) = record
        && attempt.ended.is_some()
        && attempt.end != Some(tasks::EndKind::Finished)
        && let Some((token, row)) = domain.forge.ways_job(attempt.task)
        && let Some(target) = &row.target
        && !target.settling
        && let Some(proposal) = target.proposal
        && proposal.attempt == attempt.attempt
    {
        uncertain(domain, env, decision, token, row.clone());
        return;
    }
    let core::Record::Tasks(tasks::Stored::Ended(job)) = record else { return };
    if job.executor() == (tasks::Executor::Procedure { connector: domain.config.forge_connector, code: CODE }) {
        if let Some((token, row)) = domain.forge.ways_write(job.number)
            && match &row.target {
                Some(target) => target.proposal.is_none(),
                None => true,
            }
        {
            let row = row.clone();
            fail(domain, env, decision, token, &row, b"the Save ended without publishing a branch");
        }
        return;
    }
    if job.executor() != (tasks::Executor::Job { kind: KIND }) {
        return;
    }
    let tasks::Party::Task(task) = job.requester else { return };
    let Some((token, row)) = domain.forge.ways_write(task) else { return };
    let mut row = row.clone();
    let Some(target) = &row.target else { return };
    if target.job != Some(job.number) || target.settling {
        return;
    }
    let Some(proposal) = target.proposal else {
        return fail(domain, env, decision, token, &row, b"the Save did not publish a branch");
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
                return finish(domain, env, decision, token, &row, outcome);
            }
            v1::Publication::Exists => {
                row.target = None;
                save(domain, env, decision, token, forge::ApplicationOutcome::WaysWriting(Box::new(row)));
                wake(domain, task);
                return;
            }
            v1::Publication::Pushed(_) => {}
        }
    }
    uncertain(domain, env, decision, token, row);
}

fn uncertain(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    mut row: forge::WaysWriting,
) {
    let target = row.target.as_mut().expect("an admitted target needs reconciliation");
    target.settling = true;
    let branch = target.branch.clone();
    let job = target.job.expect("the proposal is fenced to a job");
    if let Some(context) = domain.forge.procedure_context(row.task) {
        super::forge_procedure(
            domain,
            procedures::Up::Control {
                reply: crate::domain::internal(u64::MAX),
                by: tasks::Party::Deployment { project: context.project },
                control: procedures::Control::Cancel(tasks::Cancel {
                    task: job,
                    reason: Box::new([]),
                    grace: None,
                    message: None,
                }),
            },
        );
    }
    save(domain, env, decision, token, forge::ApplicationOutcome::WaysWriting(Box::new(row.clone())));
    if !read(domain, &row, Observation::Reconcile, Read::Branch { branch }) {
        hold(domain, env, decision, token, row, b"the publication reply was lost; the branch could not be checked");
    }
}

fn fail(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    row: &forge::WaysWriting,
    words: &[u8],
) {
    finish(
        domain,
        env,
        decision,
        token,
        row,
        forge::ApplicationOutcome::WaysWriteFailed(forge::WaysWriteFailed { words: words.into() }),
    );
}

fn hold(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    mut row: forge::WaysWriting,
    words: &[u8],
) {
    let task = row.task;
    let repository = row.repository;
    row.problem = Some(words.into());
    save(domain, env, decision, token, forge::ApplicationOutcome::WaysWriting(Box::new(row)));
    reply(domain, env, decision, token);
    wake(domain, task);
    if let Some(next) = domain.forge.first_ways_write(repository) {
        wake(domain, next);
    }
}

fn finish(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    row: &forge::WaysWriting,
    outcome: forge::ApplicationOutcome,
) {
    save(domain, env, decision, token, outcome);
    reply(domain, env, decision, token);
    wake(domain, row.task);
    if let Some(next) = domain.forge.first_ways_write(row.repository) {
        wake(domain, next);
    }
}

fn save(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    outcome: forge::ApplicationOutcome,
) {
    let mut out = Queue::uncapped();
    let record = domain.forge.save_ways_write(token, outcome).expect("the Save's durable application row");
    out.push(forge::Request::Save { record, release: None, read_afresh: None });
    forge_route::outputs(domain, env, decision, &mut out);
}

fn reply(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, token: Token) {
    if let Some(to) = domain.publishing.waiting.remove(&token) {
        super::emit(
            decision,
            &env.limits,
            Delivery::Application { to, outcome: super::applications::answer(domain, token) },
        );
    }
}
