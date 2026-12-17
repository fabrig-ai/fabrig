//! Complete watch admission and timed retry (temper/docs/design/domain/forge/keeping-up.md, 1,
//! temper/docs/design/domain/forge/warm-jobs.md, 2, and temper/docs/design/domain/forge/change/drift.md, 1).
use super::{
    ChangeRow, Domain, Env, Limits, Name, PendingStep, Request, StepStage, Stored, What, child, child_env, drain, emit,
    participating, to_client, valid_name,
};
use crate::RefusalCause;
use alloc::boxed::Box;
use skein_forge::api::Error;
use skein_forge_client::{Resource, Watch};
use skein_lib::{Duration, List, Map, Queue, Token};

pub(super) type Failed = (Option<Name>, RefusalCause);

pub(super) fn names(d: &mut Domain, env: &Env<Limits>, task: u64, resources: Box<[Name]>, out: &mut Queue<Request>) {
    let resources = watched_names(d, resources);
    let watches = match plan(d, &env.limits, task, &resources) {
        Ok(watches) => watches,
        Err((resource, cause)) => {
            emit(out, Request::ResourceRefused { task, operation: b"watch resources", resource, cause });
            return;
        }
    };
    skein_forge_client::step(
        &mut d.client,
        &child_env(env),
        skein_forge_client::Event::Keep { owner: Token::new(task), watches },
        &mut d.client_out,
    );
    if accepted(&d.client_out) {
        retain(d, task, resources, out);
    }
    drain(d, env, out);
}

fn needs_filter(d: &Domain, resources: &[Name]) -> bool {
    for name in resources {
        if super::goal_run(d, name) {
            return true;
        }
    }
    false
}

fn watched_names(d: &Domain, resources: Box<[Name]>) -> Box<[Name]> {
    if !needs_filter(d, &resources) {
        return resources;
    }
    filtered_names(d, resources)
}

fn filtered_names(d: &Domain, resources: Box<[Name]>) -> Box<[Name]> {
    let mut names = List::with_capacity(u32::try_from(resources.len()).expect("bounded task names"));
    for name in resources {
        if !super::goal_run(d, &name) {
            names.push(name).expect("filtered task names");
        }
    }
    names.into_boxed()
}

/// All holds are restored before filtering: store key order need not put them before names.
pub(super) fn restore_names(d: &mut Domain, out: &mut Queue<Request>) {
    let mut changed = List::with_capacity(d.names.len());
    for (task, resources) in &d.names {
        if needs_filter(d, resources) {
            changed.push((*task, filtered_names(d, resources.clone()))).expect("restored task names");
        }
    }
    for (task, resources) in changed.into_boxed() {
        d.names.insert(task, resources.clone()).expect("replaces restored names");
        emit(out, Request::Save { read_afresh: None, release: None, record: Stored::Names { task, resources } });
    }
}

pub(super) fn plan(d: &Domain, limits: &Limits, task: u64, resources: &[Name]) -> Result<Box<[Watch]>, Failed> {
    let resource = resources.first();
    bound("forge.resources_per_task", limits.resources_per_task, resources.len(), resource)?;
    if !d.names.contains_key(&task) && task != u64::MAX {
        bound("forge.tasks", limits.tasks, skein_lib::usize_of(d.names.len()).saturating_add(1), resource)?;
    }
    let mut watches = task_watches(d, limits, task)?;
    add(d, limits, resources, &mut watches)?;
    derived_watches(d, limits, None, &mut watches)?;
    finish(watches, limits, resource)
}

fn task_watches(d: &Domain, limits: &Limits, except: u64) -> Result<Map<Resource, Watch>, Failed> {
    let mut watches = Map::uncapped();
    for (owner, names) in &d.names {
        if *owner != except {
            add(d, limits, names, &mut watches)?;
        }
    }
    Ok(watches)
}

pub(crate) fn landing_resource(row: &crate::Repository) -> Resource {
    Resource { repository: row.provider, what: skein_forge_client::What::Branch(row.landing.clone()) }
}

fn derived_watches(
    d: &Domain,
    limits: &Limits,
    replacement: Option<&crate::Repository>,
    watches: &mut Map<Resource, Watch>,
) -> Result<(), Failed> {
    for (repository, row) in &d.repositories {
        if let Some(replacement) = replacement
            && replacement.provider == *repository
        {
            continue;
        }
        add_landing(d, limits, row, watches)?;
    }
    if let Some(row) = replacement {
        add_landing(d, limits, row, watches)?;
    }
    for name in &crate::tiers::watched_with(d, replacement) {
        let Some(resource) = to_client(name, limits) else {
            return Err((Some(name.clone()), RefusalCause::InvalidName));
        };
        add_watch(d, limits, name, resource, watches)?;
    }
    Ok(())
}

fn add_landing(
    d: &Domain,
    limits: &Limits,
    row: &crate::Repository,
    watches: &mut Map<Resource, Watch>,
) -> Result<(), Failed> {
    if d.forge_ended(row.provider.forge) {
        return Ok(());
    }
    let resource = landing_resource(row);
    let Some(name) = super::from_client(&resource, limits) else {
        return Err((None, RefusalCause::InvalidName));
    };
    add_watch(d, limits, &name, resource, watches)
}

/// Check the union with the repository as it would be kept, not the branch an extra context asks for.
pub(crate) fn adoption(d: &Domain, limits: &Limits, row: &crate::Repository) -> Result<(), Error> {
    let result = adoption_watches(d, limits, row);
    match result {
        Ok(()) => Ok(()),
        Err((_, RefusalCause::Limit { member, configured, needed })) => {
            use skein_forge::api::{Bound, Excess};
            let bound = if member == "forge.client.op_bytes" { Bound::OpBytes } else { Bound::Forge };
            Err(Error::TooLarge(Excess::exact(bound, configured, needed)))
        }
        Err((_, RefusalCause::InvalidName)) => Err(Error::TooLarge(skein_forge::api::Excess::unnamed())),
        Err((_, RefusalCause::Unadopted)) => Err(Error::Missing),
        Err((_, RefusalCause::Backend(error))) => Err(error),
    }
}

fn adoption_watches(d: &Domain, limits: &Limits, row: &crate::Repository) -> Result<(), Failed> {
    let mut watches = task_watches(d, limits, u64::MAX)?;
    derived_watches(d, limits, Some(row), &mut watches)?;
    finish(watches, limits, None)?;
    Ok(())
}

fn finish(watches: Map<Resource, Watch>, limits: &Limits, resource: Option<&Name>) -> Result<Box<[Watch]>, Failed> {
    bound("forge.client.resources", limits.client.resources, skein_lib::usize_of(watches.len()), resource)?;
    let mut repositories = Map::uncapped();
    for (resource, _) in &watches {
        repositories.insert(resource.repository, ()).expect("internal repository set");
    }
    bound("forge.client.repositories", limits.client.repositories, skein_lib::usize_of(repositories.len()), resource)?;
    let mut list = List::with_capacity(watches.len());
    for (_, watch) in &watches {
        list.push(watch.clone()).expect("counted watches");
    }
    Ok(list.into_boxed())
}

pub(super) struct SubscriptionProblem {
    pub words: &'static [u8],
    pub failure: Option<Failed>,
}

fn subscription_bound(
    words: &'static [u8],
    member: &'static str,
    configured: u32,
    needed: usize,
    resource: Option<Name>,
) -> SubscriptionProblem {
    SubscriptionProblem {
        words,
        failure: Some((
            resource,
            RefusalCause::Limit { member, configured: u64::from(configured), needed: skein_lib::len_u64(needed) },
        )),
    }
}

#[expect(clippy::too_many_lines, reason = "repository topics and project findings share subscription admission")]
pub(super) fn subscription_problem(
    d: &Domain,
    limits: &Limits,
    subscription: &crate::Subscriber,
) -> Option<SubscriptionProblem> {
    use crate::Topic;
    let (repository, resource) = match &subscription.topic {
        Topic::Findings { .. } | Topic::Copy { .. } | Topic::Documents { .. } => (None, None),
        Topic::Landings { repository, branch } => {
            let resource = Resource { repository: *repository, what: skein_forge_client::What::Branch(branch.clone()) };
            let name = super::from_client(&resource, limits);
            (Some(*repository), name)
        }
        Topic::Ci { repository, .. } => (
            Some(*repository),
            Some(Name { forge: repository.forge, repository: repository.repository, what: What::Repository }),
        ),
        Topic::Pull { repository, number } | Topic::Participation { repository, number } => (
            Some(*repository),
            Some(Name { forge: repository.forge, repository: repository.repository, what: What::Pull(*number) }),
        ),
    };
    if let Some(tasks) = &subscription.goal_tasks
        && tasks.len() > skein_lib::usize_of(limits.issue_policy.plan_items)
    {
        return Some(subscription_bound(
            b"goal_tasks exceeds issue_policy.plan_items",
            "forge.issue_policy.plan_items",
            limits.issue_policy.plan_items,
            tasks.len(),
            resource,
        ));
    }
    if subscription.number == 0 {
        return Some(SubscriptionProblem { words: b"subscription number must be positive", failure: None });
    }
    if subscription.paths.len() > skein_lib::usize_of(limits.paths_per_subscription) {
        return Some(subscription_bound(
            b"paths exceeds paths_per_subscription",
            "forge.paths_per_subscription",
            limits.paths_per_subscription,
            subscription.paths.len(),
            resource,
        ));
    }
    match d.subscriptions.get(&(subscription.task, subscription.topic.clone())) {
        Some(existing) if existing.number != subscription.number => {
            return Some(SubscriptionProblem {
                words: b"duplicate topic; keep the existing subscription or unsubscribe it first",
                failure: None,
            });
        }
        None if d.subscriptions.len() == limits.subscriptions => {
            return Some(subscription_bound(
                b"forge subscription room exhausted: subscriptions",
                "forge.subscriptions",
                limits.subscriptions,
                skein_lib::usize_of(d.subscriptions.len()).saturating_add(1),
                resource,
            ));
        }
        Some(_) | None => {}
    }
    for path in &subscription.paths {
        if path.len() > skein_lib::usize_of(limits.name_bytes) {
            return Some(subscription_bound(
                b"path exceeds name_bytes",
                "forge.name_bytes",
                limits.name_bytes,
                path.len(),
                resource,
            ));
        }
    }
    if let Topic::Landings { branch, .. } = &subscription.topic
        && branch.len() > skein_lib::usize_of(limits.name_bytes)
    {
        return Some(subscription_bound(
            b"branch exceeds name_bytes",
            "forge.name_bytes",
            limits.name_bytes,
            branch.len(),
            resource,
        ));
    }
    let repository = repository?;
    if !d.repositories.contains_key(&repository) {
        return Some(SubscriptionProblem {
            words: b"repository is not adopted; select an adopted owner/name",
            failure: Some((resource, RefusalCause::Unadopted)),
        });
    }
    match &subscription.topic {
        Topic::Landings { branch, .. } => match landing_subscription_problem(d, limits, repository, branch) {
            Ok(()) => None,
            Err(failure) => {
                let words: &[u8] = match failure.1 {
                    RefusalCause::InvalidName => b"malformed branch: use nonempty slash-separated branch segments",
                    RefusalCause::Limit { .. } | RefusalCause::Unadopted | RefusalCause::Backend(_) => {
                        b"landing branch watch does not fit forge resource limits"
                    }
                };
                Some(SubscriptionProblem { words, failure: Some(failure) })
            }
        },
        Topic::Ci { .. }
        | Topic::Pull { .. }
        | Topic::Participation { .. }
        | Topic::Findings { .. }
        | Topic::Copy { .. }
        | Topic::Documents { .. } => None,
    }
}

/// Admit a landing branch against the same union as task names, before retaining its subscription.
pub(super) fn landing_subscription_problem(
    d: &Domain,
    limits: &Limits,
    repository: skein_forge::api::Repository,
    branch: &[u8],
) -> Result<(), Failed> {
    let resource = Resource { repository, what: skein_forge_client::What::Branch(Box::from(branch)) };
    let Some(name) = super::from_client(&resource, limits) else {
        return Err((None, RefusalCause::InvalidName));
    };
    let mut watches = task_watches(d, limits, u64::MAX)?;
    derived_watches(d, limits, None, &mut watches)?;
    add(d, limits, core::slice::from_ref(&name), &mut watches)?;
    finish(watches, limits, Some(&name))?;
    Ok(())
}

fn add(d: &Domain, limits: &Limits, names: &[Name], watches: &mut Map<Resource, Watch>) -> Result<(), Failed> {
    for name in names {
        if d.forge_ended(name.forge) || super::goal_run(d, name) {
            continue;
        }
        validate(d, limits, name)?;
        let resource = to_client(name, limits).expect("validated name");
        add_watch(d, limits, name, resource, watches)?;
    }
    Ok(())
}

fn add_watch(
    d: &Domain,
    limits: &Limits,
    name: &Name,
    resource: Resource,
    watches: &mut Map<Resource, Watch>,
) -> Result<(), Failed> {
    if let skein_forge_client::What::Branch(branch) = &resource.what {
        bound("forge.client.op_bytes", limits.client.op_bytes, branch.len(), Some(name))?;
    }
    let participating = participating(d, &resource);
    watches.insert(resource.clone(), Watch { resource, participating }).expect("internal watch set");
    Ok(())
}

pub(super) fn validate(d: &Domain, limits: &Limits, name: &Name) -> Result<(), Failed> {
    let repository = skein_forge::api::Repository { forge: name.forge, repository: name.repository };
    if !d.repositories.contains_key(&repository) {
        return Err((Some(name.clone()), RefusalCause::Unadopted));
    }
    if let What::Branch(parts) = &name.what {
        let mut bytes = 0usize;
        for part in parts {
            bytes = bytes.saturating_add(part.len()).saturating_add(1);
        }
        bound("forge.name_bytes", limits.name_bytes, bytes, Some(name))?;
    }
    if !valid_name(d, limits, name) {
        return Err((Some(name.clone()), RefusalCause::InvalidName));
    }
    Ok(())
}

fn bound(member: &'static str, configured: u32, needed: usize, resource: Option<&Name>) -> Result<(), Failed> {
    let needed = u64::try_from(needed).expect("bounded working set");
    let configured = u64::from(configured);
    if needed > configured {
        Err((resource.cloned(), RefusalCause::Limit { member, configured, needed }))
    } else {
        Ok(())
    }
}

fn retain(d: &mut Domain, task: u64, resources: Box<[Name]>, out: &mut Queue<Request>) {
    d.names.insert(task, resources.clone()).expect("preflighted task capacity");
    for name in &resources {
        if let Some((role, hold)) = d.resource_facts(name) {
            let repository = skein_forge::api::Repository { forge: name.forge, repository: name.repository };
            emit(
                out,
                Request::Resource {
                    project: d.repository(repository).expect("named adopted resource").project,
                    name: name.clone(),
                    role,
                    hold,
                },
            );
        }
    }
    emit(out, Request::Save { read_afresh: None, release: None, record: Stored::Names { task, resources } });
}

pub(super) fn accepted(out: &Queue<skein_forge_client::Request>) -> bool {
    for request in out {
        if let skein_forge_client::Request::Kept { result, .. } = request {
            return result.is_ok() || *result == Err(Error::Busy);
        }
    }
    false
}

pub(super) fn kept(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    result: Result<(), Error>,
    out: &mut Queue<Request>,
) {
    match result {
        Ok(()) => {
            d.watch_due = None;
            super::writes::kept::watches(d, env);
        }
        Err(Error::Busy) => {
            let until = env.now.saturating_add(Duration::from_secs(1));
            d.watch_due = Some(match d.watch_due {
                Some(when) => when.min(until),
                None => until,
            });
        }
        Err(error) => {
            let resource = match d.names.get(&owner.raw()) {
                Some(names) => names.first().cloned(),
                None => None,
            };
            emit(
                out,
                Request::ResourceRefused {
                    task: owner.raw(),
                    operation: b"watch resources",
                    resource,
                    cause: RefusalCause::Backend(error),
                },
            );
        }
    }
}

pub(super) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    match d.watch_due {
        Some(when) if when <= env.now => {}
        Some(_) | None => return,
    }
    d.watch_due = None;
    refresh(d, env, out);
}

pub(super) fn read_failed(
    row: &ChangeRow,
    pending: &PendingStep,
    result: &Result<skein_forge::api::Answer, Error>,
    out: &mut Queue<Request>,
) -> bool {
    use skein_forge::api::{Answer, Read};
    let (operation, read): (&[u8], _) = match pending.stage {
        StepStage::Branch => (b"read branch", Read::Branch { branch: row.branch.clone() }),
        StepStage::Base => (b"read base", Read::Branch { branch: row.base.clone() }),
        StepStage::Pull => (
            b"read pull",
            match row.pull {
                Some(number) => Read::Pull { number, ci: pending.pull_ci },
                None => Read::PullFor { head: row.branch.clone(), base: row.base.clone() },
            },
        ),
        StepStage::Taking
        | StepStage::CloseLanding
        | StepStage::StallChecks
        | StepStage::StallJobs
        | StepStage::Ci
        | StepStage::ExecutionRun(_)
        | StepStage::Run(_)
        | StepStage::ContainsHead
        | StepStage::BaseCi
        | StepStage::Compare
        | StepStage::CatchUp
        | StepStage::Reviews(_)
        | StepStage::FollowCheck(_)
        | StepStage::TemperProbe
        | StepStage::LandUpstream
        | StepStage::LandParents
        | StepStage::TemperDir
        | StepStage::PreparedSource
        | StepStage::PreparedPaths
        | StepStage::PreparedParents(_)
        | StepStage::PreparedContains
        | StepStage::ReviewBase
        | StepStage::WalkBase
        | StepStage::PanelCompare(_)
        | StepStage::Paths => {
            return false;
        }
    };
    let error = match (pending.stage, result) {
        (StepStage::Branch | StepStage::Base, Ok(Answer::Commit(_)))
        | (StepStage::Pull, Ok(Answer::Pull(_)))
        | (StepStage::Branch | StepStage::Pull, Err(Error::Missing)) => return false,
        (_, Err(error)) => *error,
        (_, Ok(_)) => Error::InvalidAnswer,
    };
    crate::refusal::read(out, pending.task, operation, row.repository, &read, error);
    true
}

/// Replace the full union without changing any task's names.
pub(crate) fn refresh(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    match plan(d, &env.limits, u64::MAX, &[]) {
        Ok(watches) => child(d, env, skein_forge_client::Event::Keep { owner: Token::new(u64::MAX), watches }, out),
        Err((resource, cause)) => {
            emit(out, Request::ResourceRefused { task: u64::MAX, operation: b"watch resources", resource, cause });
        }
    }
}
