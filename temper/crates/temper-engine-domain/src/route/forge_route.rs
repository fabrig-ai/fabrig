//! Root translation for the forge connector. Its store rows and released API
//! calls cross one root decision; the connector never owns the store.
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use super::{
    CallAnswer, CallKey, Decision, Delivery, Domain, Env, ForgeWorkspace, Key, Limits, List, ProcedureStep, Queue,
    Record, ReplyTo, Request, StepEnd, Token, Work, Write, authority, connector_answer, core_call, decide_call, emit,
    forge, forge_change, forge_issues, people, save, save_connector_answer, tasks,
};
use crate::{PersonForge, commit_text};
#[cfg(test)]
use forge::change_words::{REPAIR_PRESERVATION, context_fixed, landing_words, repair_words};
use forge::change_words::{delegate_amendment_words, news_words, producer_amendment_words, production_words};
use jig_domain_contract::ops::Op;

use alloc::boxed::Box;
use temper_engine_domain_forge_landing as landing;
pub const FOLLOW_CODE: u32 = 7;
pub(super) const ASKING_TEMPLATE: u32 = 5;
// The project's roles (temper/docs/design/domain/forge/change/branch-path.md).
pub(super) const DRAFTING_TEMPLATE: u32 = 6;
pub(crate) const LANDING_CODE: u32 = 3;
pub(crate) const AFTER_LANDING_CODE: u32 = 4;
pub(crate) const STATUS_CODE: u32 = 5;
pub(super) const STATUS_CHARTER: u32 = 9;
use jig_domain_contract::{
    Ask, Connector, Up, effects, lifecycle, parts, procedures, projections, requests, resources, topics,
};
use jig_domain_core::effects::connector::EffectDescription;
use jig_domain_core::engine;

pub use forge::routing::adopt_repository_part;
pub(crate) use forge::routing::{
    adoption_failure, adoption_parts, append, branch_parts, branch_what, catch_up_commit, change_delegate_status,
    change_follows, change_parameters, change_source, child_authority, decimal, effect_access, gate_executor,
    goal_phase, hub_name, include_repository, initial_change_title, outbox_outcome, permission_number,
    projection_phase, pull_what, read_name, repair_verdict, repository_name, resource_name, saved_resources,
    saved_tags, takes_no_messages, topic_name, tree_branch, workspace_repository, write_holding,
};

use forge::change_words::{
    CONTEXT_OPENING, change_context, delegate_words, parameter_word_room, repair_flake, repair_no_test,
};
use temper_engine_domain_translate::change_delegate::{close_authority, review_llm};
use temper_engine_domain_translate::change_plan::prepared_parameter_conflict;
pub(crate) use temper_engine_domain_translate::{CHANGE_CODE, GOAL_BRANCH_SYMBOL, GOAL_CLOSER_CODE};
use temper_engine_domain_translate::{Holdings, change_llm};
fn create(delegate: jig_domain_core::Delegate) -> Op {
    Op::Create { batch: jig_domain_contract::ops::Batch::Tasks(Box::new([delegate])) }
}

fn append_ops(step: &mut ProcedureStep, added: Box<[Op]>) {
    if added.is_empty() {
        return;
    }
    let mut ops = List::from_boxed(core::mem::replace(&mut step.ops, Box::new([])));
    ops.raise(ops.len().saturating_add(u32::try_from(added.len()).expect("bounded added operations")));
    for op in added {
        ops.push(op).expect("room for the added operations");
    }
    step.ops = ops.into_boxed();
}

fn message_room(step: &ProcedureStep, batch: u32) -> u32 {
    let mut used = 0_u32;
    for op in &step.ops {
        let Op::Message { .. } = op else { continue };
        used = used.saturating_add(1);
    }
    batch.checked_sub(used).expect("ordinary messages fit the step batch")
}

mod closer_route;
pub(crate) mod follow_route;
pub(crate) use closer_route::{
    Pending as CloserStep, goal_report, made as closer_made, refused as closer_refused, resume_closer_step,
    start_closer_step,
};
pub(crate) mod status_route;
pub(crate) use status_route::{refused as status_refused, start_status_step};
mod tier_route;
pub(crate) use tier_route::start_tier_step;
use tier_route::{start_tier_run, tier_decision};

pub(crate) mod job_history;
mod landing_route;
pub(crate) use landing_route::Unavailable as LandingUnavailable;
use landing_route::landing_decision;
#[cfg(test)]
use landing_route::start_landing;
pub(crate) use landing_route::start_landing_step;
pub(crate) use landing_route::{
    admission as landing_admission, form_landings, refusal_deadline as landing_refusal_deadline,
};
pub(super) mod reds;
pub(crate) use reds::landed_for_run;
pub use reds::{RunRed, reds_for_run};
pub(crate) mod documents;
pub(crate) mod project_charters;
pub(crate) mod push_admission;
pub(super) mod reads;
use reads::read_answer;
pub(crate) use reads::read_call;
mod holds;
pub(super) use holds::hold_changed_charter;
pub(crate) mod limit_holds;
mod relay;
mod seeding;
pub(crate) use holds::{hold as hold_reason, refused_step, start_refused};
pub(crate) use relay::{ChangeStep, own_agents_words, refused as relay_refused, refused_answer};
pub(super) use relay::{delegate_state, live_producer};
pub(super) use seeding::{Draft as SeedDraft, seeded};

mod close;
pub(crate) mod delegate_record;
pub(super) mod entry_numbers;
pub(crate) mod way_catch_up;
mod way_change;
pub(super) mod work_change;

#[cfg(test)]
mod tests;

/// A closing task's saved-work branches, from its record's saved set.
pub(crate) fn saved_branches(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    root: u64,
    saved: &[tasks::SavedResource],
) -> Box<[forge::Name]> {
    let Some(tags) = saved_tags(saved, domain.config.forge_connector) else { return Box::new([]) };
    let mut branches = List::with_capacity(u32::try_from(tags.len()).expect("saved tags are bounded"));
    for tag in tags {
        let Some((forge, repository)) = forge::untag(tag) else { continue };
        let Some(repository) = domain.forge.repository(skein_forge::api::Repository { forge, repository }) else {
            continue;
        };
        let Some(branch) = tree_branch(repository, root, b's', task, None, env.limits.forge.name_bytes) else {
            continue;
        };
        let Some(what) = branch_what(&branch, env.limits.forge.name_bytes) else { continue };
        branches
            .push(forge::Name { forge, repository: repository.provider.repository, what })
            .expect("one branch per saved tag");
    }
    branches.into_boxed()
}

/// Report stored adoption facts to jig (jig/docs/design/domain/connectors.md, 12 and 14).
fn report_adoption(domain: &mut Domain, repository: &forge::Repository) {
    super::forge_up(domain, forge::adoption_up(domain.config.forge_connector, repository));
}

/// The root owns the store load; the forge owns the records it receives.
pub(crate) fn restore_page(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    rows: Box<[Record]>,
    next: Option<Key>,
) {
    let forge_env = crate::translate::environment_forge(env);
    for row in rows {
        let Record::Forge { row } = row else { unreachable!("the forge's live range returns only forge rows") };
        let mut output = Queue::uncapped();
        match domain.forge.restore_start_row(&forge_env, domain.config.forge_connector, *row, &mut output) {
            forge::RestoreRow::Kept => outputs(domain, env, decision, &mut output),
            forge::RestoreRow::LimitHold(row) => limit_holds::restore(domain, row),
            forge::RestoreRow::Refused(key) => {
                let Some(forge::Request::Up(up @ Up::Settings(jig_domain_contract::settings::Up::Unfit { .. }))) =
                    output.pop()
                else {
                    unreachable!("the refusing connector reports the unfit setting");
                };
                assert!(output.is_empty(), "a refused row says only its refusal");
                // Keep the full store key, including its slot, as temper's typed refusal.
                domain.stop_start(crate::StartStop::Setting(key));
                let connector = Connector(domain.config.forge_connector);
                let routed = crate::engine::step(&mut domain.engine, env, engine::Event::Connector(connector, up));
                super::route_engine_requests(domain, env, decision, routed);
                return;
            }
        }
        if super::refuse_forge_fit(domain) {
            return;
        }
    }
    if next.is_some() {
        crate::store_route::load_forge(domain, env, decision, next);
        return;
    }
    let mut live = skein_lib::Set::with_capacity(env.limits.tasks.tasks);
    let numbers = domain.forge.restore_task_numbers();
    let capacity = env.limits.tasks.references.max(1);
    let mut batch = List::with_capacity(capacity);
    for task in &numbers {
        batch.push(*task).expect("bounded task-context batch");
        if batch.len() == capacity {
            keep_live_tasks(domain, env, batch.into_boxed(), &mut live);
            batch = List::with_capacity(capacity);
        }
    }
    if !batch.is_empty() {
        keep_live_tasks(domain, env, batch.into_boxed(), &mut live);
    }
    assert!(domain.restore_live.replace(live).is_none(), "one forge restoration");
    let mut output = Queue::uncapped();
    domain.forge.restore_loaded(domain.kinds_stock.take(), &mut output);
    outputs(domain, env, decision, &mut output);
}

/// Link only after jig has told the restored procedures, holds and writers, before switching stores.
pub(super) fn restore_links(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) {
    let Some(mut live) = domain.restore_live.take() else { return };
    domain.forge.add_standing_tasks(&mut live);
    let forge_env = crate::translate::environment_forge(env);
    let mut output = Queue::uncapped();
    let convert_branch_writes = core::mem::replace(&mut domain.convert_branch_writes, false);
    for (name, task) in domain.forge.goal_branch_holds() {
        if let Some(holder) = work_change::branch_holder(domain, env, &name)
            && holder.task == task
            && let Some(base) = work_change::goal_base(domain, env, holder, &name)
        {
            domain.forge.bind_goal_base(name, base);
        }
    }
    let linked = domain.forge.restore_finished(&forge_env, &live, convert_branch_writes, &mut output);
    outputs(domain, env, decision, &mut output);
    if let Err(failure) = linked {
        let phase = Some(jig_domain_core::start::Phase::RestoreConnector { connector: domain.config.forge_connector });
        domain.start_phase = phase;
        let stop = match failure {
            forge::StartLink::Row(key) => crate::StartStop::ForgeRow(key),
            forge::StartLink::Fit(failure) => crate::StartStop::ForgeFit { phase, failure },
            forge::StartLink::BranchWrites(name, count) => crate::StartStop::BranchWrites(name, count),
            forge::StartLink::Link(link) => crate::StartStop::ForgeLink { phase, link },
        };
        domain.stop_start(stop);
    }
}

fn keep_live_tasks(domain: &mut Domain, env: &Env<Limits>, tasks: Box<[u64]>, live: &mut skein_lib::Set<u64>) {
    for fact in task_contexts(domain, env, tasks) {
        if fact.context.is_some() {
            live.insert(fact.task).expect("bounded by jig's live task room");
        }
    }
}

fn task_contexts(domain: &mut Domain, env: &Env<Limits>, tasks: Box<[u64]>) -> Box<[requests::NamedTask]> {
    const REQUEST: Token = Token::new(0);
    let connector = Connector(domain.config.forge_connector);
    let event =
        engine::Event::Connector(connector, Up::Resources(resources::Up::TaskContexts { request: REQUEST, tasks }));
    let mut output = crate::engine::step(&mut domain.engine, env, event);
    let Some(engine::Request::Ask(source, Ask::Resources(resources::Ask::TaskContexts { request: REQUEST, tasks }))) =
        output.pop()
    else {
        unreachable!("task contexts answer in place");
    };
    assert_eq!(source, connector, "task context request's connector");
    assert!(output.is_empty(), "task context request advances no work");
    tasks
}

/// The project's role for a collaborator's forge permission (domain/forge/adoption.md).
fn seeded_role(
    mappings: &[jig_domain_contract::ops::party::PermissionRole],
    permission: skein_forge::api::Permission,
) -> Option<people::Role> {
    let number = permission_number(permission);
    for mapping in mappings {
        if mapping.permission == number {
            return Some(people::Role::from_number(mapping.role));
        }
    }
    None
}

/// The link's person first, else the project member whose identity names the forge user.
fn forge_person(
    domain: &Domain,
    roster: &jig_domain_contract::settings::Roster,
    forge: u16,
    user: u64,
) -> Option<(u64, people::Role)> {
    if let Some(person) = domain.forge.linked_person(forge, user) {
        for member in &roster.members {
            if member.number == person {
                return Some((member.number, member.role));
            }
        }
        return None;
    }
    let identity = forge::user_key(forge, user);
    for member in &roster.members {
        if member.identity == identity {
            return Some((member.number, member.role));
        }
    }
    None
}

fn person_forge_user(domain: &Domain, forge: u16, person: u64, identity: &lifecycle::IdentityKey) -> Option<u64> {
    if let Some(user) = domain.forge.linked_user(forge, person) {
        return Some(user);
    }
    let (identity_forge, user) = forge::key_user(identity)?;
    if identity_forge != forge {
        return None;
    }
    if domain.forge.linked_person(forge, user).is_some() {
        return None;
    }
    Some(user)
}

/// A person's account on each forge of the project's repositories (domain/agent/agents.md, 1).
pub(super) fn person_forges(
    domain: &Domain,
    project: u32,
    person: u64,
    identity: &lifecycle::IdentityKey,
) -> Box<[PersonForge]> {
    let repositories = domain.forge.readable_repositories(project);
    let capacity = u32::try_from(repositories.len()).expect("bounded repositories");
    let mut seen = skein_lib::Set::with_capacity(capacity);
    let mut forges = List::with_capacity(capacity);
    for repository in repositories {
        let forge = repository.provider.forge;
        if !seen.insert(forge).expect("at most one forge per repository") {
            continue;
        }
        let user = person_forge_user(domain, forge, person, identity);
        let writer = match user {
            Some(user) => domain.forge.is_writer(forge, user),
            None => false,
        };
        forges
            .push(PersonForge { host: repository.host.clone(), user, writer })
            .expect("at most one forge per repository");
    }
    forges.into_boxed()
}

/// Whether a party counts as a person for approvals on a forge of a project: known
/// there, as a user who isn't its retained writer (domain/forge/adoption.md and domain/forge/change/gates.md, 3).
pub(super) fn forge_human(domain: &Domain, forge: u16, person: u64, identity: &lifecycle::IdentityKey) -> bool {
    match person_forge_user(domain, forge, person, identity) {
        Some(user) => !domain.forge.is_writer(forge, user),
        None => false,
    }
}

pub(crate) fn watch_names(
    domain: &Domain,
    limits: &Limits,
    subscriber: &forge::Subscriber,
) -> Option<Box<[forge::Name]>> {
    let name = topic_name(&subscriber.topic, &limits.forge)?;
    let mut names = List::with_capacity(limits.forge.resources_per_task);
    if let Some(existing) = domain.forge.names(subscriber.task) {
        for old in existing {
            names.push(old.clone()).ok()?;
            if *old == name {
                return Some(names.into_boxed());
            }
        }
    }
    names.push(name).ok()?;
    Some(names.into_boxed())
}

fn claim_names(
    forge: &forge::Domain,
    limits: &Limits,
    task: u64,
    writes: &[forge::Name],
    designs: &[forge::Name],
) -> Option<Box<[forge::Name]>> {
    let mut names = List::with_capacity(limits.forge.resources_per_task);
    if let Some(existing) = forge.names(task) {
        for name in existing {
            names.push(name.clone()).ok()?;
        }
    }
    for group in [writes, designs] {
        for write in group {
            let unpublished = match forge.hold(write) {
                Some(hold) => match forge.change(hold.task) {
                    Some(row) => forge.branch_head(write).is_none() && row.change.last_head.is_none(),
                    None => false,
                },
                None => false,
            };
            if !unpublished && !names.as_slice().contains(write) {
                names.push(write.clone()).ok()?;
            }
        }
    }
    Some(names.into_boxed())
}

fn effect_key(domain: &Domain, key: CallKey) -> Box<[u8]> {
    temper_engine_domain_forge::purpose::EffectPurpose::Call {
        task: key.task,
        attempt: key.attempt,
        completion: key.completion,
        position: key.position,
    }
    .key(&domain.config.deployment_id, 44)
    .expect("fixed call key fits its frame")
}

#[expect(clippy::too_many_arguments, reason = "one named call carries the root and its typed forge write")]
pub(crate) fn effect_call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    repository: skein_forge::api::Repository,
    resource: forge::What,
    write: skein_forge::api::Write,
    proposal: Option<(Box<[u8]>, bool)>,
    deadline: skein_lib::Wall,
) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    if let Some(repository) = domain.forge.repository(repository)
        && let Some(flight) = domain.call_renders.get(&right)
        && let Some(project) = flight.project
        && (project != repository.project || !flight.project_open)
    {
        decide_call(domain, env, decision, to, key, CallAnswer::ForgeEffectRefused(skein_forge::api::Error::Forbidden));
        return;
    }
    let flight = match describe_agent(domain, env, key, repository, resource, write) {
        Ok(flight) => flight,
        Err(skein_forge::api::Error::Busy) => {
            super::relay_call(domain, &env.limits, decision, to, CallAnswer::Unavailable);
            return;
        }
        Err(why) => {
            decide_call(domain, env, decision, to, key, CallAnswer::ForgeEffectRefused(why));
            return;
        }
    };
    let origin = match proposal {
        Some((reason, as_holder)) => jig_domain_core::EffectOrigin::Propose { to, key, reason, as_holder },
        None => jig_domain_core::EffectOrigin::Call { to, key, deadline },
    };
    let start = prepare_effect_start(domain, env, decision, Some(flight), origin);
    super::forge_up(domain, start);
}

fn reserve_effect_call(domain: &mut Domain, env: &Env<Limits>, owner: Token, task: u64) {
    let reserved = domain.forge.reserve_call(&super::environment_forge(env), owner, task);
    assert!(reserved, "call flight {owner:?} of task {task} keeps room checked without an intervening write");
}

fn stage_effect(domain: &mut Domain, owner: Token, flight: EffectFlight) {
    let prior = domain.forge_effects.insert(owner, flight).expect("admitted effect handoff fits the table");
    assert!(prior.is_none(), "fresh effect owner {owner:?}");
}

fn describe_agent(
    domain: &Domain,
    env: &Env<Limits>,
    key: CallKey,
    repository: skein_forge::api::Repository,
    resource: forge::What,
    write: skein_forge::api::Write,
) -> Result<EffectFlight, skein_forge::api::Error> {
    let adopted = domain.forge.repository(repository).ok_or(skein_forge::api::Error::Missing)?;
    let described = match forge::describe_agent_effect(
        adopted,
        &resource,
        write,
        effect_key(domain, key),
        env.limits.forge.client.op_bytes,
    ) {
        Ok(described) => described,
        Err(why) => {
            return Err(why);
        }
    };
    let name = resource_name(adopted, &resource, env.limits.authority.segments)
        .ok_or(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::unnamed()))?;
    let description = EffectDescription {
        connector: domain.config.forge_connector,
        purpose: key.completion.into(),
        effect: authority::Effect {
            connector: domain.config.forge_connector,
            kind: described.kind,
            name,
            state: described.state,
            price: None,
            access: effect_access(adopted, &resource, described.kind),
            additional: Box::new([]),
            guards: Box::new([]),
        },
    };
    // A staging owner belongs to the core until the effect starts. A refused description needs none.
    if !domain.forge.effect_room(&env.limits.forge) {
        return Err(skein_forge::api::Error::Busy);
    }
    Ok(EffectFlight::Call { description: Box::new(description), repository, effect: described.effect, key, resource })
}

/// Resolve project-scoped subscription selection before the existing typed admission.
#[expect(clippy::too_many_arguments, reason = "the decoded subscription and its named-call envelope travel together")]
pub(crate) fn subscribe_named_call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    repository: Option<Box<[u8]>>,
    mut topic: forge::Topic,
    own_change: Option<u64>,
    paths: Box<[Box<[u8]>]>,
) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    let project = subscription_project(domain, right);
    let Ok(adopted) = named_repository(domain, project, repository.as_deref()) else {
        decide_call(
            domain,
            env,
            decision,
            to,
            key,
            CallAnswer::SubscriptionRepositoryRefused {
                task: key.task,
                named: repository,
                repositories: read_repositories(domain, project),
            },
        );
        return;
    };
    match &mut topic {
        forge::Topic::Findings { .. } | forge::Topic::Copy { .. } | forge::Topic::Documents { .. } => {
            subscribe_call(domain, env, decision, to, key, topic, own_change, paths);
            return;
        }
        forge::Topic::Landings { repository, .. }
        | forge::Topic::Ci { repository, .. }
        | forge::Topic::Pull { repository, .. }
        | forge::Topic::Participation { repository, .. } => {
            *repository = adopted.provider;
        }
    }
    subscribe_call(domain, env, decision, to, key, topic, own_change, paths);
}

fn subscription_project(domain: &Domain, right: Token) -> u32 {
    domain.call_renders.get(&right).expect("admitted subscription call").project.expect("call project")
}

fn subscription_problem(
    domain: &Domain,
    limits: &Limits,
    project: u32,
    subscriber: &forge::Subscriber,
) -> Option<(&'static [u8], Option<u32>)> {
    if let Some(problem) = domain.forge.subscription_problem(&limits.forge, subscriber) {
        return Some(problem);
    }
    let repository = match &subscriber.topic {
        forge::Topic::Findings { .. } | forge::Topic::Copy { .. } | forge::Topic::Documents { .. } => {
            return Some((b"findings subscriptions are made by the root", None));
        }
        forge::Topic::Landings { repository, .. }
        | forge::Topic::Ci { repository, .. }
        | forge::Topic::Pull { repository, .. }
        | forge::Topic::Participation { repository, .. } => *repository,
    };
    let readable = domain.forge.readable_repositories(project);
    let mut adopted = false;
    for candidate in &readable {
        adopted |= candidate.provider == repository;
    }
    if !adopted {
        return Some((b"repository is not readable in this project; select an adopted owner/name", None));
    }
    if topic_name(&subscriber.topic, &limits.forge).is_none() {
        return Some((b"malformed branch: use nonempty slash-separated branch segments", None));
    }
    if watch_names(domain, limits, subscriber).is_none() {
        return Some((b"resource room exhausted: resources_per_task", Some(limits.forge.resources_per_task)));
    }
    None
}

#[expect(clippy::too_many_arguments, reason = "one typed task and connector subscription is routed together")]
pub(crate) fn subscribe_call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    topic: forge::Topic,
    own_change: Option<u64>,
    paths: Box<[Box<[u8]>]>,
) {
    let token = to.into_token();
    let request = domain.subscription_request();
    let up = topics::Up::NumberCall { request, reply: ReplyTo::new(token), key };
    let (number, topic_number, to) = match topic_exchange(domain, env, up) {
        topics::Ask::CallNumbered { request: answered, key: call, reply, subscription, topic } => {
            assert_eq!((answered, call), (request, key), "subscription call's numbering answer");
            (subscription, topic, ReplyTo::new(reply))
        }
        topics::Ask::Refused { request: answered } => {
            assert_eq!(answered, request, "subscription call's numbering refusal");
            decide_call(
                domain,
                env,
                decision,
                ReplyTo::new(token),
                key,
                CallAnswer::SubscriptionRefused(tasks::Problem::new(Some(key.task), tasks::Refusal::Busy)),
            );
            return;
        }
        topics::Ask::TopicNumbered { .. }
        | topics::Ask::CallReserved { .. }
        | topics::Ask::Subscribed { .. }
        | topics::Ask::Unsubscribed { .. }
        | topics::Ask::Ended { .. } => unreachable!("the engine answers the number request"),
    };
    let subscriber = forge::Subscriber { task: key.task, number, topic, own_change, goal_tasks: None, paths };
    if let Some((cause, limit)) =
        subscription_problem(domain, &env.limits, subscription_project(domain, token), &subscriber)
    {
        let existing = match domain.forge.topic_subscriber(key.task, &subscriber.topic) {
            Some(existing) => Some(existing.number),
            None => None,
        };
        decide_call(
            domain,
            env,
            decision,
            to,
            key,
            CallAnswer::ForgeSubscriptionRefused {
                task: key.task,
                topic: Box::new(subscriber.topic),
                cause,
                limit,
                existing,
            },
        );
        return;
    }
    let up = topics::Up::ReserveCall { request, reply: to, key, subscription: number, topic: topic_number };
    let flight = match topic_exchange(domain, env, up) {
        topics::Ask::CallReserved { request: answered, reply } => {
            assert_eq!(answered, request, "subscription call's reservation answer");
            reply
        }
        topics::Ask::TopicNumbered { .. }
        | topics::Ask::CallNumbered { .. }
        | topics::Ask::Subscribed { .. }
        | topics::Ask::Unsubscribed { .. }
        | topics::Ask::Refused { .. }
        | topics::Ask::Ended { .. } => unreachable!("one routed call"),
    };
    assert!(domain.forge_subscribing.insert(token, subscriber) == Ok(None), "one connector interest");
    let subscription = numbered_topic(domain, number, topic_number);
    super::forge_up(
        domain,
        Up::Topics(topics::Up::Subscribe { reply: ReplyTo::new(flight), task: key.task, subscription }),
    );
}

/// Take an in-place topics notification without draining work queued before it.
pub(super) fn topic_exchange(domain: &mut Domain, env: &Env<Limits>, up: topics::Up) -> topics::Ask {
    let connector = Connector(domain.config.forge_connector);
    let mut outputs = crate::engine::step(&mut domain.engine, env, engine::Event::Connector(connector, Up::Topics(up)));
    let Some(engine::Request::Ask(source, Ask::Topics(answer))) = outputs.pop() else {
        unreachable!("the engine answers the synchronous topic request");
    };
    assert_eq!(source, connector, "topic request's connector");
    assert!(outputs.is_empty(), "topic request appends only its answer");
    answer
}

pub(super) fn numbered_topic(domain: &Domain, number: u64, topic: u64) -> topics::Subscription {
    topics::Subscription {
        number,
        kind: tasks::SubscriptionKind::Topic { connector: domain.config.forge_connector, topic },
    }
}

/// Name the forge branches a new task will own before the hub admits its batch
/// (temper/docs/design/domain/forge/README.md, 2, and temper/docs/design/domain/forge/branches.md, 1).
#[expect(
    clippy::too_many_arguments,
    reason = "task identity, symbols and specification arrive from separate admitted carriers"
)]
pub(crate) fn task_holdings(
    domain: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    root: u64,
    number: u64,
    executor: tasks::Executor,
    spec: &tasks::Spec,
    parent: Option<u64>,
    tracked: bool,
    symbols: &[u16],
) -> Result<Box<[tasks::Holding]>, Option<jig_domain_core::HoldingsRefusal>> {
    let mut lineage = List::with_capacity(env.limits.tasks.depth.saturating_add(1));
    if let Some(parent) = parent {
        lineage.push(parent).expect("one parent");
        if let Some(context) = domain.forge.task_context(parent) {
            for ancestor in &context.lineage {
                lineage.push(ancestor.task).expect("bounded lineage");
            }
        }
    }
    task_holdings_in(domain, env, project, root, number, executor, spec, lineage.as_slice(), tracked, symbols)
}

#[expect(clippy::too_many_arguments, reason = "the batch ask supplies the member's lineage alongside its spec")]
pub(crate) fn task_holdings_in(
    domain: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    root: u64,
    number: u64,
    executor: tasks::Executor,
    spec: &tasks::Spec,
    parent_lineage: &[u64],
    tracked: bool,
    symbols: &[u16],
) -> Result<Box<[tasks::Holding]>, Option<jig_domain_core::HoldingsRefusal>> {
    let mut names = List::with_capacity(env.limits.tasks.holdings);
    let scope = holdings_scope(domain, env);
    let holdings = scope.prepare(project, root, number, executor, spec, parent_lineage, tracked, symbols, &mut names);
    for name in &names {
        report_resource(domain, env, project, name);
    }
    holdings
}

/// The connector cannot read the task's way; give it the parent base with the hold.
pub(super) fn hold_goal_at_base(
    domain: &mut Domain,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    entry: u64,
    resource: &tasks::Name,
) -> bool {
    let Some(name) = forge::routing::forge_name(domain.config.forge_connector, resource, env.limits.forge.name_bytes)
    else {
        return false;
    };
    if !domain.forge.is_goal_branch(&name) {
        return false;
    }
    let Some(base) = work_change::goal_base(domain, env, context, &name) else { return false };
    domain.work.push(Work::Forge(forge::Event::HoldGoal { entry, task: context.task, resource: name, base }));
    true
}

pub(crate) fn holdings_scope<'a>(domain: &'a Domain, env: &'a Env<Limits>) -> Holdings<'a> {
    Holdings {
        forge: &domain.forge,
        connector: domain.config.forge_connector,
        forge_limits: &env.limits.forge,
        task_limits: &env.limits.tasks,
    }
}

#[derive(Hash, Debug)]
pub(crate) struct RunWorkspace {
    pub size: u32,
    pub workspace: ForgeWorkspace,
    /// The task holding the workspace: this one, or the change whose branch it inherits.
    pub workstream: u64,
    pub writes: Box<[authority::Write]>,
    pub names: Box<[forge::Name]>,
    pub designs: Box<[forge::Name]>,
    pub own_holds: Box<[forge::Name]>,
}

/// One retained workspace and its skippable branch pushes (jig/docs/design/domain/engine/preparation.md, 3–4).
#[derive(Hash, Debug)]
#[expect(clippy::partial_pub_fields, reason = "only the forge claim route applies the pending choices")]
pub(crate) struct WorkspacePlan {
    pub run: RunWorkspace,
    pub(super) optional_writes: Box<[parts::OptionalWrite]>,
    pushes: Box<[OptionalPush]>,
    pub dropped_design: bool,
}

#[derive(Hash, Debug)]
struct OptionalPush {
    repository: u32,
    name: forge::Name,
    own_hold: bool,
}

impl WorkspacePlan {
    pub(crate) fn required(run: RunWorkspace) -> Self {
        Self { run, optional_writes: Box::new([]), pushes: Box::new([]), dropped_design: false }
    }

    fn select_pushes(&mut self, resources: u32, optional: &[bool]) -> Option<()> {
        if self.pushes.len() != optional.len() {
            return None;
        }
        if optional.is_empty() {
            return Some(());
        }
        let mut names = List::from_boxed(core::mem::replace(&mut self.run.names, Box::new([])));
        names.raise(resources);
        let mut own_holds = List::from_boxed(core::mem::replace(&mut self.run.own_holds, Box::new([])));
        own_holds.raise(resources);
        let mut dropped_designs = List::with_capacity(resources);
        for (choice, keep) in core::mem::replace(&mut self.pushes, Box::new([])).into_iter().zip(optional) {
            let repository = self.run.workspace.repositories.get_mut(skein_lib::usize_of(choice.repository))?;
            if *keep {
                if choice.own_hold {
                    own_holds.push(choice.name.clone()).ok()?;
                }
                if !self.run.designs.contains(&choice.name) {
                    names.push(choice.name).ok()?;
                }
            } else {
                if self.run.designs.contains(&choice.name) {
                    dropped_designs.push(choice.name).ok()?;
                    if let Some(documents) = &self.run.workspace.documents
                        && documents.writable
                        && documents.provider == repository.provider
                    {
                        self.run.workspace.documents = None;
                    }
                }
                inspect_only(repository);
            }
        }
        self.run.names = names.into_boxed();
        self.run.own_holds = own_holds.into_boxed();
        if !dropped_designs.is_empty() {
            let mut designs = List::with_capacity(resources);
            for name in core::mem::replace(&mut self.run.designs, Box::new([])) {
                if !dropped_designs.as_slice().contains(&name) {
                    designs.push(name).ok()?;
                }
            }
            self.dropped_design = designs.is_empty();
            self.run.designs = designs.into_boxed();
        }
        Some(())
    }
}

fn inspect_only(repository: &mut crate::ForgeRepository) {
    // A design writer may merge a saved run head into g. An inspector just reads g
    // (or the explicitly selected saved branch).
    if repository.delivers
        && let crate::ForgeStart::Base(_) | crate::ForgeStart::Merge { .. } = repository.start
    {
        let branch = repository.landing.take().expect("design delivery lands into its goal branch");
        repository.start = crate::ForgeStart::Branch(branch);
    }
    repository.delivers = false;
    repository.push = None;
    repository.save = None;
    repository.landing = None;
    repository.pin = None;
}

/// Translate committed tracked-task facts into one bounded issue projection.
#[expect(clippy::disallowed_methods, reason = "projection renders already validated task text")]
pub(crate) fn project_goal(
    domain: &mut Domain,
    env: &Env<Limits>,
    feed: &jig_domain_core::ProjectionFeed,
    context: Option<&projections::ProjectionGoalContext>,
) {
    if milestones::project(domain, feed, context) {
        return;
    }
    goal_topics(domain, env, feed);
    goal_priorities(domain, feed);
    let goal = &feed.goal;
    let Some(repository) = domain.forge.home(goal.project) else {
        if feed.closing {
            super::forge_up(domain, Up::Projections(projections::Up::Settled { goal: goal.number }));
        }
        return;
    };
    let provider = repository.provider;
    let Some(text) = core::str::from_utf8(&goal.words).ok() else {
        fail_projection_feed(domain, provider, feed);
        return;
    };
    let title = text.lines().next().unwrap_or(text);
    let bound = skein_lib::usize_of(env.limits.forge.issue_policy.plan_items);
    let children = feed.plan.iter().filter(|child| child.number != goal.number).count();
    let mut plan = List::with_capacity(env.limits.forge.issue_policy.plan_items);
    let individual = if children > bound { bound.saturating_sub(1) } else { children };
    let mut seen = 0usize;
    let mut live = false;
    for child in &feed.plan {
        if child.number == goal.number {
            continue;
        }
        let Some(words) = core::str::from_utf8(&child.words).ok() else {
            fail_projection_feed(domain, provider, feed);
            return;
        };
        if seen < individual {
            plan.push(forge_issues::PlanItem { text: Box::from(words), phase: projection_phase(&child.phase) })
                .expect("bounded prefix");
        } else {
            match child.phase {
                tasks::Phase::Ended(_) => {}
                tasks::Phase::Waiting
                | tasks::Phase::Active(_)
                | tasks::Phase::Closing(_)
                | tasks::Phase::Held { .. } => live = true,
            }
        }
        seen = seen.checked_add(1).expect("bounded plan");
    }
    if children > bound && bound > 0 {
        let count = children.checked_sub(individual).expect("folded children");
        let digits = decimal(u64::try_from(count).expect("bounded plan"));
        let mut words = List::with_capacity(31); // Twenty decimal digits and " more tasks".
        for byte in digits.iter().chain(b" more tasks") {
            words.push(*byte).expect("counted task line");
        }
        let words = words.into_boxed();
        let words = Box::<str>::from(core::str::from_utf8(&words).expect("ASCII summary"));
        plan.push(forge_issues::PlanItem {
            text: words,
            phase: if live { forge_issues::Phase::Active } else { forge_issues::Phase::Done },
        })
        .expect("last summary item");
    }
    let mut milestones = List::with_capacity(u32::try_from(feed.milestones.len()).expect("bounded feed"));
    for milestone in &feed.milestones {
        let kept = match &milestone.phase {
            Some(tasks::Phase::Ended(_) | tasks::Phase::Held { .. }) => true,
            Some(tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_)) | None => false,
        };
        if !kept && milestone.change.is_none() {
            continue;
        }
        let key = match milestone.identity {
            jig_domain_core::MilestoneId::Lifecycle { task, position } => {
                forge_issues::MilestoneKey::Lifecycle { task, position }
            }
            jig_domain_core::MilestoneId::Revision { task, revision } => {
                forge_issues::MilestoneKey::TaskRevision { task, revision }
            }
        };
        let words = core::str::from_utf8(&milestone.words).unwrap_or("Task milestone");
        let words = if words.is_empty() { "Task milestone" } else { words };
        milestones.push(forge_issues::Milestone { key, text: Box::from(words) }).expect("feed capacity");
    }
    let view = forge_issues::GoalView {
        phase: goal_phase(&goal.phase),
        goal: goal.number,
        repository: u64::from(provider.repository),
        title: Box::from(title),
        goal_text: Box::from(text),
        plan: plan.into_boxed(),
        milestones: milestones.into_boxed(),
        finished: if feed.closing { Some(Box::from("Goal finished")) } else { None },
    };
    let _numbered =
        entry_numbers::reserve(domain, env, entry_numbers::Candidate::Project { repository: provider, view });
}

/// Move live changes that follow their goal, independently of its issue projection (domain/forge/queues.md).
fn goal_priorities(domain: &mut Domain, feed: &jig_domain_core::ProjectionFeed) {
    if domain.forge.changes().next().is_none() {
        return;
    }
    let priority = i32::try_from(feed.goal.priority).unwrap_or(i32::MAX);
    for task in &feed.plan {
        let Some(row) = domain.forge.change(task.number) else { continue };
        if row.priority == priority {
            continue;
        }
        if let Some(policy) = &row.way_policy
            && policy.priority.is_some()
        {
            continue;
        }
        match row.change.state {
            forge_change::State::Landed { .. }
            | forge_change::State::Red { .. }
            | forge_change::State::Cleared { .. }
            | forge_change::State::Uncleared { .. }
            | forge_change::State::NoChange { .. }
            | forge_change::State::Ended => continue,
            forge_change::State::Taking { .. }
            | forge_change::State::Producing { .. }
            | forge_change::State::Opening { .. }
            | forge_change::State::Recreating { .. }
            | forge_change::State::Reopening { .. }
            | forge_change::State::Checking { .. }
            | forge_change::State::Judging { .. }
            | forge_change::State::Gating { .. }
            | forge_change::State::CancellingGates { .. }
            | forge_change::State::Ready { .. }
            | forge_change::State::Preparing { .. }
            | forge_change::State::Queued { .. }
            | forge_change::State::First { .. }
            | forge_change::State::Updating { .. }
            | forge_change::State::WaitingProducer { .. }
            | forge_change::State::Resolving { .. }
            | forge_change::State::Repairing { .. }
            | forge_change::State::WaitingCopy { .. }
            | forge_change::State::Landing { .. }
            | forge_change::State::Held { .. } => {}
        }
        domain.work.push(Work::Forge(forge::Event::Priority { task: task.number, priority }));
    }
}

fn fail_projection_feed(
    domain: &mut Domain,
    repository: skein_forge::api::Repository,
    feed: &jig_domain_core::ProjectionFeed,
) {
    domain.work.push(Work::Forge(forge::Event::FailProjection {
        goal: feed.goal.number,
        repository,
        closing: feed.closing,
    }));
}

fn projection_failed(domain: &mut Domain, goal: u64, closing: bool) {
    if closing {
        domain.forge.projection_settled(goal);
        super::forge_up(domain, Up::Projections(projections::Up::Settled { goal }));
    }
}

// Translate the plan's forge procedure parameters before those tasks activate.
fn goal_topics(domain: &mut Domain, env: &Env<Limits>, feed: &jig_domain_core::ProjectionFeed) {
    if feed.closing || !domain.forge.has_adopted_repositories() {
        return;
    }
    for child in &feed.plan {
        let Some(context) = domain.forge.procedure_context(child.number) else { continue };
        let Some((goal, ended_by, topic)) = change_goal_topic(domain, context) else { continue };
        if goal == feed.goal.number {
            subscribe_goal(domain, env, goal, ended_by, topic);
        }
    }
}

/// The member is told before its first step, even if its projection feed came first.
pub(super) fn goal_member_made(domain: &mut Domain, env: &Env<Limits>, task: u64) {
    if !domain.forge.has_adopted_repositories() {
        return;
    }
    if let Some(context) = domain.forge.procedure_context(task)
        && let Some((goal, ended_by, topic)) = change_goal_topic(domain, context)
    {
        subscribe_goal(domain, env, goal, ended_by, topic);
    }
}

fn change_goal_topic(domain: &Domain, context: &tasks::RunContext) -> Option<(u64, tasks::EndedBy, forge::Topic)> {
    if context.executor != (tasks::Executor::Procedure { connector: domain.config.forge_connector, code: CHANGE_CODE })
    {
        return None;
    }
    let goal = context.goal.as_ref()?;
    if copy_closed(&goal.phase) {
        return None;
    }
    Some((goal.task, goal.ended_by, change_topic(domain, context)?))
}

fn copy_closed(phase: &tasks::Phase) -> bool {
    match phase {
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => true,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => false,
    }
}

pub(crate) fn subscribe_copy(domain: &mut Domain, env: &Env<Limits>, holder: u64) {
    subscribe_work_topic(domain, env, holder, forge::Topic::Copy { holder });
}

pub(crate) fn subscribe_documents(domain: &mut Domain, env: &Env<Limits>, assignment: &crate::Assignment) {
    if let Some(item) = &assignment.workspace.documents
        && !item.writable
        && let Some(row) = domain.forge.change(assignment.workstream)
        && let Some(goal) = row.goal
        && goal != assignment.task
    {
        subscribe_work_topic(domain, env, assignment.task, forge::Topic::Documents { goal });
    }
}

fn subscribe_work_topic(domain: &mut Domain, env: &Env<Limits>, holder: u64, topic: forge::Topic) {
    if let Some(context) = domain.forge.task_context(holder)
        && copy_closed(&context.phase)
    {
        return;
    }
    if domain.forge.topic_subscriber(holder, &topic).is_some() {
        return;
    }
    for work in &domain.work {
        if let Work::GoalSubscribe(subscriber) = work
            && subscriber.task == holder
            && subscriber.topic == topic
        {
            return;
        }
    }
    queue_new_topic(domain, env, holder, topic, None);
}

fn change_topic(domain: &Domain, task: &tasks::RunContext) -> Option<forge::Topic> {
    let mut provider = None;
    let mut branch = None;
    for parameter in &task.spec.parameters {
        match parameter {
            tasks::Parameter::Resource { name: 1, connector, resource }
                if *connector == domain.config.forge_connector =>
            {
                let repository = domain.forge.repository_tag(task.project, *resource)?;
                provider = Some(repository.provider);
            }
            tasks::Parameter::Bytes { name: 2, value } => branch = Some(value.clone()),
            tasks::Parameter::Resource { .. } | tasks::Parameter::Bytes { .. } | tasks::Parameter::Number { .. } => {}
        }
    }
    let repository = provider?;
    let adopted = domain.forge.repository(repository)?;
    Some(forge::Topic::Landings { repository, branch: branch.unwrap_or(adopted.landing.clone()) })
}

fn subscribe_goal(domain: &mut Domain, env: &Env<Limits>, goal: u64, ended_by: tasks::EndedBy, topic: forge::Topic) {
    match ended_by {
        tasks::EndedBy::Closer(_) => match &topic {
            forge::Topic::Landings { repository, branch } => {
                let Some(repository) = domain.forge.repository(*repository) else { return };
                if *branch == repository.landing {
                    return;
                }
            }
            forge::Topic::Ci { .. }
            | forge::Topic::Pull { .. }
            | forge::Topic::Participation { .. }
            | forge::Topic::Findings { .. }
            | forge::Topic::Copy { .. }
            | forge::Topic::Documents { .. } => {}
        },
        tasks::EndedBy::Result | tasks::EndedBy::Requester | tasks::EndedBy::Standing => {}
    }
    let mut previous = domain.forge.topic_subscriber(goal, &topic).cloned();
    for work in &domain.work {
        match work {
            Work::GoalSubscribe(subscriber) if subscriber.task == goal && subscriber.topic == topic => {
                previous = Some(subscriber.clone());
            }
            #[cfg(test)]
            Work::Tasks(_) => {}
            Work::GoalSubscribe(_)
            | Work::DocumentsAnswered(_)
            | Work::LandingAdmission { .. }
            | Work::ForgeLimitHold { .. }
            | Work::ForgeLimitRelease { .. }
            | Work::EngineResume(_)
            | Work::Engine(..)
            | Work::JigCall { .. }
            | Work::WorkerAsk { .. }
            | Work::Decoded { .. }
            | Work::Connector(..)
            | Work::EngineStore(_)
            | Work::RepairFindings { .. }
            | Work::EscalateFindings(_)
            | Work::RecordFindingDecision(_)
            | Work::Forge(_)
            | Work::ProjectGoal { .. }
            | Work::AgreedGoal(_)
            | Work::CloserReportReady { .. }
            | Work::ForgeSettings(_)
            | Work::PartsFailed { .. }
            | Work::ForgeRead { .. } => {}
        }
    }
    let Some(members) = goal_members(domain, env, goal, &topic, previous.as_ref()) else { return };
    let Some(previous) = previous else {
        queue_new_topic(domain, env, goal, topic, Some(members));
        return;
    };
    let subscriber = forge::Subscriber {
        task: goal,
        number: previous.number,
        topic,
        own_change: None,
        goal_tasks: Some(members.tasks),
        paths: members.paths,
    };
    if previous != subscriber {
        queue_topic(domain, env, subscriber, None);
    }
}

fn queue_new_topic(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    topic: forge::Topic,
    members: Option<GoalMembers>,
) {
    let request = domain.subscription_request();
    let up = topics::Up::NumberTopic { request, task };
    match topic_exchange(domain, env, up) {
        topics::Ask::TopicNumbered { request: answered, task: owner, subscription, topic: hub_topic } => {
            assert_eq!((answered, owner), (request, task), "task topic's numbering answer");
            let (goal_tasks, paths) = match members {
                Some(members) => (Some(members.tasks), members.paths),
                None => (None, Box::default()),
            };
            let subscriber =
                forge::Subscriber { task, number: subscription, topic, own_change: None, goal_tasks, paths };
            let subscription = numbered_topic(domain, subscription, hub_topic);
            queue_topic(domain, env, subscriber, Some(subscription));
        }
        topics::Ask::Refused { request: answered } => assert_eq!(answered, request, "task topic's numbering refusal"),
        topics::Ask::CallNumbered { .. }
        | topics::Ask::CallReserved { .. }
        | topics::Ask::Subscribed { .. }
        | topics::Ask::Unsubscribed { .. }
        | topics::Ask::Ended { .. } => unreachable!("the engine answers the number request"),
    }
}

fn queue_topic(
    domain: &mut Domain,
    env: &Env<Limits>,
    subscriber: forge::Subscriber,
    new: Option<topics::Subscription>,
) {
    if !domain.forge.can_subscribe(&env.limits.forge, &subscriber)
        || (subscriber.goal_tasks.is_some() && watch_names(domain, &env.limits, &subscriber).is_none())
    {
        return;
    }
    if let Some(subscription) = new {
        super::forge_up(
            domain,
            Up::Topics(topics::Up::Subscribe { reply: super::internal(u64::MAX), task: subscriber.task, subscription }),
        );
    }
    domain.work.push(Work::GoalSubscribe(subscriber));
}

struct GoalMembers {
    tasks: Box<[u64]>,
    paths: Box<[Box<[u8]>]>,
}

fn in_lineage(context: &tasks::RunContext, task: u64) -> bool {
    for ancestor in &context.lineage {
        if ancestor.task == task {
            return true;
        }
    }
    false
}

fn goal_members(
    domain: &Domain,
    env: &Env<Limits>,
    goal: u64,
    topic: &forge::Topic,
    previous: Option<&forge::Subscriber>,
) -> Option<GoalMembers> {
    let mut goal_tasks = List::with_capacity(env.limits.forge.issue_policy.plan_items);
    let mut paths = List::with_capacity(env.limits.forge.paths_per_subscription);
    let mut hints_complete = true;
    if let Some(previous) = previous
        && let Some(tasks) = &previous.goal_tasks
    {
        for task in tasks {
            if goal_tasks.push(*task).is_err() {
                return None;
            }
        }
    }
    for task in &domain.forge.procedure_contexts() {
        if !in_lineage(task, goal) {
            continue;
        }
        match task.executor {
            tasks::Executor::Procedure { connector, code: CHANGE_CODE }
                if connector == domain.config.forge_connector => {}
            tasks::Executor::Procedure { .. }
            | tasks::Executor::Agent { .. }
            | tasks::Executor::Person(_)
            | tasks::Executor::Job { .. } => continue,
        }
        let Some(change_topic) = change_topic(domain, task) else { continue };
        match topic {
            forge::Topic::Landings { .. } if *topic != change_topic => continue,
            forge::Topic::Landings { .. } => {}
            forge::Topic::Ci { .. }
            | forge::Topic::Pull { .. }
            | forge::Topic::Participation { .. }
            | forge::Topic::Findings { .. }
            | forge::Topic::Copy { .. }
            | forge::Topic::Documents { .. } => continue,
        }
        let mut hinted = false;
        let mut present = false;
        for kept in &goal_tasks {
            if *kept == task.task {
                present = true;
            }
        }
        if !present && goal_tasks.push(task.task).is_err() {
            return None;
        }
        for parameter in &task.spec.parameters {
            match parameter {
                tasks::Parameter::Bytes { name: 6, value } => {
                    hinted = true;
                    if paths.push(value.clone()).is_err() {
                        return None;
                    }
                }
                tasks::Parameter::Bytes { .. }
                | tasks::Parameter::Number { .. }
                | tasks::Parameter::Resource { .. } => {}
            }
        }
        let produced = match domain.forge.change(task.task) {
            Some(change) => change.pull.is_some(),
            None => false,
        };
        if !produced && !hinted {
            hints_complete = false;
        }
    }
    if !hints_complete {
        paths = List::with_capacity(env.limits.forge.paths_per_subscription);
    }
    Some(GoalMembers { tasks: goal_tasks.into_boxed(), paths: paths.into_boxed() })
}

pub(crate) fn goal_subscribed(domain: &mut Domain, env: &Env<Limits>, subscriber: forge::Subscriber) {
    let task = subscriber.task;
    match &subscriber.topic {
        forge::Topic::Copy { holder } if *holder == subscriber.task => {
            domain.work.push(Work::Forge(forge::Event::Subscribe { subscription: subscriber }));
            return;
        }
        forge::Topic::Documents { goal } if *goal != subscriber.task => {
            domain.work.push(Work::Forge(forge::Event::Subscribe { subscription: subscriber }));
            return;
        }
        forge::Topic::Copy { .. } | forge::Topic::Documents { .. } => return,
        forge::Topic::Landings { .. }
        | forge::Topic::Pull { .. }
        | forge::Topic::Participation { .. }
        | forge::Topic::Ci { .. }
        | forge::Topic::Findings { .. } => {}
    }
    let Some(names) = watch_names(domain, &env.limits, &subscriber) else { return };
    domain.work.push(Work::Forge(forge::Event::Subscribe { subscription: subscriber }));
    domain.work.push(Work::Forge(forge::Event::Names { task, resources: names }));
}

/// The first draft line retained for late blame (domain/red-findings.md, 3).
fn goal_draft(words: &[u8]) -> Option<Box<[u8]>> {
    let path = temper_client_protocol_wire::goal_draft(words)?;
    Some(forge::text::fit(path, 256, "…".as_bytes()))
}

fn tracked_ancestor(domain: &Domain, requester: tasks::Party) -> Option<u64> {
    let tasks::Party::Task(task) = requester else { return None };
    let context = domain.forge.task_context(task)?;
    if context.tracked.is_some() && !tasks::gathering::executor(context.executor) {
        return Some(task);
    }
    Some(context.goal.as_ref()?.task)
}

/// An older task can read a newly adopted repository without acquiring its run branch.
pub(crate) fn unheld_run_branch(
    domain: &Domain,
    limits: &Limits,
    root: u64,
    task: u64,
    repository: &forge::Repository,
) -> Option<bool> {
    let branch = tree_branch(repository, root, b'r', task, None, limits.forge.name_bytes)?;
    let name = forge::Name {
        forge: repository.provider.forge,
        repository: repository.provider.repository,
        what: branch_what(&branch, limits.forge.name_bytes)?,
    };
    Some(domain.forge.resource_holder(&hub_name(domain.config.forge_connector, &name, &limits.tasks)?).is_none())
}

/// Read the change project's checks' bound anew for each assignment
/// (temper/docs/design/domain/agent/charter.md, 4).
/// Reviews and runs outside a change's coding delegates name no bound.
pub(crate) fn check_timeout(domain: &Domain, task: u64, requester: tasks::Party) -> Option<skein_lib::Duration> {
    let tasks::Party::Task(parent) = requester else { return None };
    let row = domain.forge.change(parent)?;
    let (child, kind) = row.delegate?;
    if child != task {
        return None;
    }
    match kind {
        forge_change::Delegate::Produce
        | forge_change::Delegate::Repair(_)
        | forge_change::Delegate::Resolve { .. } => {
            let repository = domain.forge.repository(row.repository)?;
            match domain.forge.landing_settings(repository.project)?.check_timeout_ms {
                Some(ms) => Some(skein_lib::Duration::from_millis(ms)),
                None => None,
            }
        }
        forge_change::Delegate::Gate { .. }
        | forge_change::Delegate::Merge { .. }
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Finish => None,
    }
}

pub(super) fn workspace_disabled(policy: parts::WorkspacePolicy) -> bool {
    temper_engine_domain_room::asking(policy.tools) || !(policy.inspect || policy.modify || policy.shell)
}

/// Resolve a run's repository tags and change ancestry before asking policy
/// or taking the connector writer slot.
#[expect(clippy::too_many_lines, reason = "one claim translates and checks all repository writes and holds")]
pub(super) fn run_workspace(domain: &Domain, env: &Env<Limits>, context: &parts::Preparation) -> Option<WorkspacePlan> {
    if let tasks::Executor::Agent { charter: super::trials::TRIAL_CHARTER | STATUS_CHARTER } = context.executor {
        return Some(WorkspacePlan::required(status_route::workspace(domain, context.project, context.task)));
    }
    if context.executor == (tasks::Executor::Job { kind: forge::PREPARE_KIND })
        && let tasks::Party::Task(parent) = context.requester
    {
        return Some(WorkspacePlan::required(landing_route::prepare_workspace(domain, env, parent, context.project)?));
    }
    if context.executor == (tasks::Executor::Job { kind: forge::FINISH_KIND }) {
        let tasks::Party::Task(parent) = context.requester else { return None };
        let item = domain.forge.finish_item(parent, context.task)?;
        let size = u32::try_from(item.bytes).ok()?;
        if size > env.limits.journal.run_bytes {
            return None;
        }
        let push = item.push.clone();
        let mut repository = workspace_repository(item, push, Box::new([]))?;
        let mut writes: Box<[authority::Write]> = Box::new([]);
        let mut names: Box<[forge::Name]> = Box::new([]);
        if let Some(update) = domain.forge.change(parent)?.copy_update.as_ref() {
            repository.expected = Some(update.head);
            repository.save = None;
            let adopted = domain.forge.repository(repository.provider)?.for_project(context.project)?;
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(repository.push.as_deref()?, env.limits.forge.name_bytes)?,
            };
            if workspace_holder(domain, &env.limits, &name) != Some(parent) {
                return None;
            }
            writes = Box::new([authority::Write {
                effect: workspace_effect(domain, &env.limits, &adopted, &name.what)?,
                held: authority::Writer::Ancestor,
            }]);
            names = Box::new([name]);
        }
        return Some(WorkspacePlan::required(RunWorkspace {
            size,
            workspace: ForgeWorkspace {
                documents: None,
                rerun: rerun_bound(domain, context.project),
                hook_timeout_max_seconds: hook_timeout_max_seconds(domain, context.project),
                repositories: Box::new([repository]),
            },
            workstream: parent,
            writes,
            names,
            designs: Box::new([]),
            own_holds: Box::new([]),
        }));
    }
    let modify = if let Some(policy) = context.workspace_policy {
        if workspace_disabled(policy) {
            return Some(WorkspacePlan::required(status_route::workspace(domain, context.project, context.task)));
        }
        policy.modify
    } else {
        false
    };
    let root = context.root;
    let may_write = context.write_verdict == authority::Answer::Allow;
    let parent = match context.requester {
        tasks::Party::Task(task) => Some(task),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
    };
    let change = match parent {
        Some(task) => domain.forge.change(task),
        None => None,
    };
    let inherited = match change {
        Some(row) => match row.delegate {
            Some((child, kind)) if child == context.task => Some((row, kind)),
            Some(_) | None => None,
        },
        None => None,
    };
    let head_before = match inherited {
        Some((_, forge_change::Delegate::Head { before })) => Some(before),
        Some(_) | None => None,
    };
    if context.executor == (tasks::Executor::Job { kind: forge::HEAD_KIND }) && head_before.is_none() {
        return None;
    }
    let adopted = match inherited {
        Some((row, _)) => domain.forge.repository(row.repository),
        None => domain.forge.home(context.project),
    };
    if head_before.is_some() && adopted.is_none() {
        return None;
    }
    let mut selected = List::with_capacity(env.limits.forge.resources_per_task);
    if let Some(repository) = adopted {
        include_repository(&mut selected, repository)?;
    }
    let saved = saved_tags(&context.saved, domain.config.forge_connector)?;
    if inherited.is_none() {
        for parameter in &context.spec.parameters {
            match parameter {
                tasks::Parameter::Resource { connector, resource, .. }
                    if *connector == domain.config.forge_connector =>
                {
                    let repository = domain.forge.repository_tag(context.project, *resource)?;
                    include_repository(&mut selected, &repository)?;
                }
                tasks::Parameter::Resource { .. }
                | tasks::Parameter::Number { .. }
                | tasks::Parameter::Bytes { .. } => {}
            }
        }
        for tag in &saved {
            let Some(repository) = domain.forge.repository_tag(context.project, *tag) else {
                if adopted.is_some() {
                    return None;
                }
                continue;
            };
            include_repository(&mut selected, &repository)?;
        }
    }
    // The head job checks out its change's repository alone (worker/jobs.md, 2).
    if head_before.is_none() {
        let context_repositories =
            domain.forge.context_repositories(context.project, env.limits.forge.resources_per_task)?;
        for provider in &context_repositories {
            let repository = domain.forge.repository(*provider)?.for_project(context.project)?;
            include_repository(&mut selected, &repository)?;
        }
    }
    let mut workspace_bytes = 0_u64;
    let mut repositories = List::with_capacity(env.limits.forge.resources_per_task);
    let mut writes = List::with_capacity(env.limits.authority.writes);
    let mut names = List::with_capacity(env.limits.forge.resources_per_task);
    let mut designs = List::with_capacity(env.limits.forge.resources_per_task);
    let mut own_holds = List::with_capacity(env.limits.forge.resources_per_task);
    let mut optional_writes = List::with_capacity(env.limits.authority.writes);
    let mut pushes = List::with_capacity(env.limits.forge.resources_per_task);
    let mut key = context.task;
    for repository in &selected {
        let saved = saved.contains(&forge::tag(repository.provider.forge, repository.provider.repository));
        let run_branch = tree_branch(repository, root, b'r', context.task, None, env.limits.forge.name_bytes)?;
        let save = if let Some(copy) = domain.forge.copy(context.task)
            && copy.repository == forge::tag(repository.provider.forge, repository.provider.repository)
        {
            tree_branch(repository, root, b'p', context.task, None, env.limits.forge.name_bytes)?
        } else {
            tree_branch(repository, root, b's', context.task, None, env.limits.forge.name_bytes)?
        };
        let saved_branch = if saved { Some(save.clone()) } else { None };
        let seed = forge::items::Seed {
            project: context.project,
            modify: modify && may_write,
            task: context.task,
            parent,
            repository: repository.provider,
            run_branch,
            saved_branch,
        };
        let mut item = domain.forge.workspace_item(seed)?;
        // Change delegates and copies need their branch to do their work.
        let skippable = inherited.is_none() && item.copy.is_none();
        let mut push = item.push.take();
        let holder = item.holder;
        if let Some((row, _)) = inherited {
            key = row.task;
        }
        // Charge the per-repository save destination beside the selected item.
        workspace_bytes = workspace_bytes
            .checked_add(item.bytes)?
            .checked_add(skein_lib::len_u64(save.len()))?
            .checked_add(u64::try_from(size_of::<Option<Box<[u8]>>>()).ok()?)?;
        if workspace_bytes > u64::from(env.limits.journal.run_bytes) {
            return None;
        }
        if skippable && !(modify && may_write) {
            push = None;
        }
        if let Some(branch) = &push {
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(branch, env.limits.forge.name_bytes)?,
            };
            let mut take_hold = false;
            let held = if holder.is_none()
                && !item.delivers
                && unheld_run_branch(domain, &env.limits, root, context.task, repository)?
            {
                push = None;
                None
            } else {
                let owner = holder.unwrap_or(context.task);
                let resource = hub_name(domain.config.forge_connector, &name, &env.limits.tasks)?;
                if domain.forge.resource_holder(&resource) != Some(owner) {
                    return None;
                }
                if holder.is_some() {
                    Some(if item.copy.is_some() { authority::Writer::Task } else { authority::Writer::Ancestor })
                } else {
                    if let Some(existing) = domain.forge.hold(&name) {
                        if existing.task != context.task {
                            return None;
                        }
                    } else {
                        take_hold = true;
                    }
                    Some(authority::Writer::Task)
                }
            };
            if let Some(held) = held {
                let Some(effect) = workspace_effect(domain, &env.limits, repository, &name.what) else {
                    if !skippable {
                        return None;
                    }
                    // A push the authority name cannot fit cannot be offered. The checkout still fits.
                    let mut checkout = workspace_repository(item, push, save)?;
                    inspect_only(&mut checkout);
                    repositories.push(checkout).ok()?;
                    continue;
                };
                let write = authority::Write { effect, held };
                let design = item.landing.as_ref() == push.as_ref();
                if skippable {
                    // A goal's design writers are kept beside its exclusive writer slot.
                    let slot = if design {
                        None
                    } else {
                        Some(hub_name(domain.config.forge_connector, &name, &env.limits.tasks)?)
                    };
                    optional_writes.push(parts::OptionalWrite { write, hold: slot }).ok()?;
                    pushes
                        .push(OptionalPush { repository: repositories.len(), name: name.clone(), own_hold: take_hold })
                        .ok()?;
                } else {
                    writes.push(write).ok()?;
                    if take_hold {
                        own_holds.push(name.clone()).ok()?;
                    }
                }
                if design {
                    designs.push(name).ok()?;
                } else if !skippable {
                    names.push(name).ok()?;
                }
            }
        }
        if let Some(copy) = &item.copy {
            if push.is_none() || !may_write {
                return None;
            }
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(&copy.offer, env.limits.forge.name_bytes)?,
            };
            if workspace_holder(domain, &env.limits, &name) != Some(context.task) {
                return None;
            }
            let effect = workspace_effect(domain, &env.limits, repository, &name.what)?;
            writes.push(authority::Write { effect, held: authority::Writer::Task }).ok()?;
            names.push(name).ok()?;
        }
        let mut checkout = workspace_repository(item, push, save)?;
        if let Some(before) = head_before {
            checkout.push.as_ref()?;
            checkout.expected = Some(before);
            checkout.save = None;
        }
        repositories.push(checkout).ok()?;
    }
    let documents =
        documents::workspace(domain, env, context, root, inherited, designs.as_slice(), repositories.as_slice());
    if let Some(item) = &documents {
        for bytes in [&item.name, &item.owner, &item.repository, &item.reference] {
            workspace_bytes = workspace_bytes.checked_add(skein_lib::len_u64(bytes.len()))?;
        }
        workspace_bytes = workspace_bytes.checked_add(u64::try_from(size_of::<crate::DocumentsItem>()).ok()?)?;
        if workspace_bytes > u64::from(env.limits.journal.run_bytes) {
            return None;
        }
    }
    let run = RunWorkspace {
        size: u32::try_from(workspace_bytes).ok()?,
        workspace: ForgeWorkspace {
            documents: match documents {
                Some(item) => Some(Box::new(item)),
                None => None,
            },
            rerun: rerun_bound(domain, context.project),
            hook_timeout_max_seconds: hook_timeout_max_seconds(domain, context.project),
            repositories: repositories.into_boxed(),
        },
        workstream: key,
        writes: writes.into_boxed(),
        names: names.into_boxed(),
        designs: designs.into_boxed(),
        own_holds: own_holds.into_boxed(),
    };
    Some(WorkspacePlan {
        run,
        optional_writes: optional_writes.into_boxed(),
        pushes: pushes.into_boxed(),
        dropped_design: false,
    })
}

fn workspace_effect(
    domain: &Domain,
    limits: &Limits,
    repository: &forge::Repository,
    what: &forge::What,
) -> Option<authority::Effect> {
    Some(authority::Effect {
        connector: domain.config.forge_connector,
        kind: 2,
        name: resource_name(repository, what, limits.authority.segments)?,
        state: [0; 32],
        price: None,
        access: effect_access(repository, what, 2),
        additional: Box::new([]),
        guards: Box::new([]),
    })
}

fn hook_timeout_max_seconds(domain: &Domain, project: u32) -> u32 {
    temper_engine_domain_translate::change_delegate::hook_timeout_max_seconds(&domain.forge, project)
}

/// The run or job takes its project's bound from the settings built at restore.
fn rerun_bound(domain: &Domain, project: u32) -> Option<u32> {
    use forge::settings::Flakes;
    match domain.forge.landing_settings(project)?.flakes {
        Some(Flakes::Never) => Some(0),
        Some(Flakes::Rerun(processes)) => Some(processes),
        None => None,
    }
}

/// Take the selected forge names and holds in the same decision as the engine's claim.
pub(super) fn claim_workspace(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    part: Token,
    optional: &[bool],
) -> bool {
    let Some(plan) = domain.run_workspaces.get_mut(&(task, part)) else { return false };
    if plan.select_pushes(env.limits.forge.resources_per_task, optional).is_none() {
        return false;
    }
    let workspace = &plan.run;
    if workspace.names.is_empty() && workspace.designs.is_empty() {
        return true;
    }
    let Some(resources) = claim_names(&domain.forge, &env.limits, task, &workspace.names, &workspace.designs) else {
        return false;
    };
    let own_holds = workspace.own_holds.clone();
    let mut out = Queue::uncapped();
    let forge_env = super::environment_forge(env);
    forge::step(&mut domain.forge, &forge_env, forge::Event::Names { task, resources }, &mut out);
    for resource in own_holds {
        forge::step(
            &mut domain.forge,
            &forge_env,
            forge::Event::Hold { entry: 0, task, resource, from: None },
            &mut out,
        );
    }
    if super::refuse_forge_fit(domain) {
        return false;
    }
    let mut claim = ClaimJudgement { task, taken: true };
    outputs_judging(domain, env, decision, &mut out, Some(&mut claim));
    claim.taken
}

pub(super) fn workspace_claimed(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    attempt: u64,
    part: Token,
) {
    let workspace = &domain.run_workspaces.get(&(task, part)).expect("claimed forge workspace").run.workspace;
    let (writes, designs, holders) =
        claimed_writes(domain, env, task, workspace).expect("the claim retains its bounded forge writes");
    let mut copy_turn = None;
    for repository in &workspace.repositories {
        if let Some(copy) = &repository.copy {
            copy_turn = Some(forge::CopyTurn { attempt, start: copy.due });
            break;
        }
    }
    if !writes.is_empty() || !designs.is_empty() {
        super::forge_event(domain, env, decision, forge::Event::Claim { task, attempt, writes, designs, holders });
    }
    if let Some(turn) = copy_turn {
        super::forge_event(domain, env, decision, forge::Event::CopyAssigned { task, turn });
    }
}

#[expect(clippy::type_complexity, reason = "the connector claim carries paired bounded names and ancestor holders")]
pub(crate) fn claimed_writes(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    workspace: &ForgeWorkspace,
) -> Option<(Box<[forge::Name]>, Box<[forge::Name]>, Box<[u64]>)> {
    let mut writes = List::with_capacity(env.limits.forge.resources_per_task);
    let mut designs = List::with_capacity(env.limits.forge.resources_per_task);
    let mut holders = List::with_capacity(env.limits.forge.resources_per_task);
    for repository in &workspace.repositories {
        let mut branches = List::with_capacity(env.limits.forge.resources_per_task);
        if let Some(push) = &repository.push {
            branches.push(push.clone()).ok()?;
        }
        for prefix in &repository.prefixes {
            branches.push(prefix.clone()).ok()?;
        }
        if let Some(copy) = &repository.copy {
            branches.push(copy.offer.clone()).ok()?;
        }
        for push in &branches {
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(push, env.limits.forge.name_bytes)?,
            };
            let holder =
                domain.forge.resource_holder(&hub_name(domain.config.forge_connector, &name, &env.limits.tasks)?)?;
            if holder != task {
                holders.push(holder).ok()?;
            }
            if repository.landing.as_ref() == Some(push) {
                designs.push(name).ok()?;
            } else {
                writes.push(name).ok()?;
            }
        }
    }
    Some((writes.into_boxed(), designs.into_boxed(), holders.into_boxed()))
}

fn workspace_holder(domain: &Domain, limits: &Limits, name: &forge::Name) -> Option<u64> {
    let resource = hub_name(domain.config.forge_connector, name, &limits.tasks)?;
    domain.forge.resource_holder(&resource)
}

fn configured_gates(
    domain: &Domain,
    env: &Env<Limits>,
    repository: &forge::Repository,
    base: &[u8],
    touched: forge::Touched,
) -> Option<Box<[forge_change::Gate]>> {
    domain.forge.held_gates(&env.limits.forge, repository, base, touched)
}

fn review_roster(domain: &mut Domain, env: &Env<Limits>, task: u64) -> Option<jig_domain_contract::settings::Roster> {
    let project = domain.forge.repository(domain.forge.change(task)?.repository)?.project;
    project_roster(&mut domain.engine, env, Connector(domain.config.forge_connector), project)
}

pub(super) fn project_roster(
    engine: &mut jig_domain_core::Engine,
    env: &Env<Limits>,
    connector: Connector,
    project: u32,
) -> Option<jig_domain_contract::settings::Roster> {
    const REQUEST: Token = Token::new(0);
    let up = Up::Effects(effects::Up::ProjectRoster { request: REQUEST, project });
    let mut output = crate::engine::step(engine, env, engine::Event::Connector(connector, up));
    let Some(engine::Request::Ask(source, Ask::Effects(effects::Ask::ProjectRoster { request: REQUEST, facts }))) =
        output.pop()
    else {
        unreachable!("a roster answers its own request");
    };
    assert_eq!(source, connector, "roster request's connector");
    assert!(output.is_empty(), "the roster exchange advances no work");
    facts
}

fn refused_review_request(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    evidence: &forge::ChangeEvidence,
    roster: &jig_domain_contract::settings::Roster,
) -> Option<skein_forge::api::Commit> {
    let row = domain.forge.change(task)?;
    let head = evidence.head?;
    let reviewers = landing_reviewers(domain, env, row, evidence, roster)?;
    domain.forge.review_request(task, head, evidence, &reviewers.reviewers)
}

fn landing_reviewers(
    domain: &Domain,
    env: &Env<Limits>,
    row: &forge::ChangeRow,
    evidence: &forge::ChangeEvidence,
    roster: &jig_domain_contract::settings::Roster,
) -> Option<forge::ReviewFacts> {
    let mut unmapped = List::with_capacity(env.limits.forge.client.inbox);
    let mut reviews = List::with_capacity(env.limits.forge.client.inbox);
    for review in &evidence.reviews {
        if domain.forge.is_writer(row.repository.forge, review.author) {
            continue;
        }
        let mut superseded = false;
        for other in &evidence.reviews {
            if other.author == review.author
                && (other.at > review.at || (other.at == review.at && other.id > review.id))
            {
                superseded = true;
            }
        }
        if superseded {
            continue;
        }
        let Some((person, role)) = forge_person(domain, roster, row.repository.forge, review.author) else {
            unmapped
                .push(forge::UnmappedReview { account: review.author, head: review.commit, verdict: review.verdict })
                .ok()?;
            continue;
        };
        reviews
            .push(forge::Reviewer {
                person,
                role: role.number(),
                head: review.commit,
                verdict: review.verdict,
                at: skein_lib::Wall::from_nanos(review.at.as_nanos()),
            })
            .ok()?;
    }
    Some(forge::ReviewFacts {
        head: evidence.head,
        size: evidence.size,
        reviews_complete: evidence.reviews_complete,
        reviewers: reviews.into_boxed(),
        unmapped: unmapped.into_boxed(),
    })
}

fn describe_procedure_effect(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    entry: u64,
    effect: Option<(skein_forge::api::Repository, forge::What, forge::AgentEffect)>,
) -> Option<EffectDescription> {
    let (provider, what, described) = effect?;
    let repository = domain.forge.repository(provider)?;
    let context = domain.forge.task_context(task)?;
    if repository.project != context.project {
        return None;
    }
    Some(EffectDescription {
        connector: domain.config.forge_connector,
        purpose: entry,
        effect: authority::Effect {
            connector: domain.config.forge_connector,
            kind: described.kind,
            name: resource_name(repository, &what, env.limits.authority.segments)?,
            state: described.state,
            price: None,
            access: effect_access(repository, &what, described.kind),
            additional: Box::new([]),
            guards: Box::new([]),
        },
    })
}

fn describe_change_effect(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    effect: forge_change::Effect,
    evidence: &forge::ChangeEvidence,
) -> Option<EffectDescription> {
    let row = domain.forge.change(task)?;
    let repository = domain.forge.repository(row.repository)?;
    let context = domain.forge.task_context(task)?;
    if repository.project != context.project || repository.role == forge::Role::Context {
        return None;
    }
    let pull_what = pull_what(row.pull);
    let (kind, what, state) = match effect {
        forge_change::Effect::FollowCheck { head } => {
            let check = row.follow_check.as_ref()?;
            let flight = check.flight.as_ref()?;
            let kind = if flight.start.is_some() && flight.run.is_some() { 17 } else { 16 };
            (kind, branch_what(&row.branch, env.limits.forge.name_bytes), head)
        }
        forge_change::Effect::Open => {
            (3, branch_what(&row.branch, env.limits.forge.name_bytes), evidence.head.unwrap_or([0; 32]))
        }
        forge_change::Effect::Rerun { head } => (17, branch_what(&row.branch, env.limits.forge.name_bytes), head),
        forge_change::Effect::CreateBranch { head } => (9, branch_what(&row.branch, env.limits.forge.name_bytes), head),
        forge_change::Effect::Reopen => (12, pull_what, evidence.head.unwrap_or([0; 32])),
        forge_change::Effect::Retarget => (10, pull_what, evidence.head.unwrap_or([0; 32])),
        forge_change::Effect::Prepare { head, .. } | forge_change::Effect::Update { head, .. } => {
            (11, branch_what(&row.branch, env.limits.forge.name_bytes), head)
        }
        forge_change::Effect::Merge { head, .. } => (4, branch_what(&row.base, env.limits.forge.name_bytes), head),
    };
    let what = what?;
    let name = resource_name(repository, &what, env.limits.authority.segments)?;
    let effect = authority::Effect {
        connector: domain.config.forge_connector,
        kind,
        name,
        state,
        price: None,
        access: effect_access(repository, &what, kind),
        additional: Box::new([]),
        guards: Box::new([]),
    };
    Some(EffectDescription {
        connector: domain.config.forge_connector,
        purpose: if kind == 16 || kind == 17 { 18 } else { u64::from(kind) },
        effect,
    })
}

/// Branch writes use the stored hold name for jig's writer slot
/// (temper/docs/design/domain/forge/branches.md, 1).
/// Authority names remain separate: every additional authority resource needs a grant.
fn change_effect_hold(domain: &Domain, env: &Env<Limits>, task: u64, kind: u16) -> Option<tasks::Name> {
    let row = domain.forge.change(task)?;
    let branch = match kind {
        4 => &row.base,
        9 | 11 => &row.branch,
        _ => return None,
    };
    let resource = hub_name(
        domain.config.forge_connector,
        &forge::Name {
            forge: row.repository.forge,
            repository: row.repository.repository,
            what: branch_what(branch, env.limits.forge.name_bytes)?,
        },
        &env.limits.tasks,
    )?;
    domain.forge.resource_holder(&resource)?;
    Some(resource)
}

/// A branch joins the keep at its first known head; a pull replaces the base.
fn change_names(domain: &Domain, limits: &Limits, row: &forge::ChangeRow) -> Option<Box<[forge::Name]>> {
    let branch = forge::Name {
        forge: row.repository.forge,
        repository: row.repository.repository,
        what: branch_what(&row.branch, limits.forge.name_bytes)?,
    };
    let other = forge::Name {
        forge: row.repository.forge,
        repository: row.repository.repository,
        what: match row.pull {
            Some(number) => forge::What::Pull(number),
            None => branch_what(&row.base, limits.forge.name_bytes)?,
        },
    };
    Some(if row.change.last_head.is_some() || domain.forge.branch_head(&branch).is_some() {
        Box::new([branch, other])
    } else {
        Box::new([other])
    })
}

/// Only a task still named is renamed: its release's unnamed ends the watch.
fn watch_change(domain: &mut Domain, env: &Env<Limits>, row: &forge::ChangeRow) {
    let Some(named) = domain.forge.names(row.task) else { return };
    let Some(resources) = change_names(domain, &env.limits, row) else { return };
    if named != resources.as_ref() {
        domain.work.push(Work::Forge(forge::Event::Rename { task: row.task, resources }));
    }
}

pub(super) fn step_engine(domain: &mut Domain, env: &Env<Limits>, input: engine::Event) -> Queue<engine::Request> {
    crate::engine::step(&mut domain.engine, env, input)
}

/// Capture the source before jig restores a held making; failed releases change nothing.
pub(crate) fn waiting_makings(domain: &Domain, env: &Env<Limits>) -> List<u64> {
    let mut makings = List::with_capacity(env.limits.forge.holds);
    for task in &domain.forge.making_retry_candidates() {
        let Some(row) = domain.forge.task_context(*task) else { continue };
        if making_held(domain, env, row) || (domain.forge.making_waits(*task) && making_unavailable(row)) {
            makings.push(*task).expect("goal makings bounded by holds");
        }
    }
    makings
}

pub(crate) fn retry_makings(domain: &mut Domain, makings: List<u64>) {
    // Released or lifted, a passed-over making is asked again in its place
    // (temper/docs/design/domain/forge/room.md, 3).
    for task in makings.into_boxed() {
        if let Some(row) = domain.forge.task_context(task)
            && !making_unavailable(row)
        {
            domain.work.push(Work::Forge(forge::Event::RetryGoalBranch { task }));
        }
    }
}

/// A procedure's revision and hold are current at its lifecycle notification.
pub(super) fn procedure_changed(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64) {
    let Some(context) = domain.forge.procedure_context(task) else { return };
    if let tasks::Phase::Held { .. } = context.phase
        && domain.forge.room_asked(task)
    {
        domain.work.push(Work::Forge(forge::Event::RoomUnavailable { task }));
    }
    let revision = context.revisions.spec;
    let hold = task_hold(domain.config.forge_connector, &context.phase, context.placed, context.revisions.hold);
    let releasing = context.phase == tasks::Phase::Active(tasks::Active::Due)
        && context.executor
            == (tasks::Executor::Procedure { connector: domain.config.forge_connector, code: CHANGE_CODE })
        && delegate_record::release_reason(context.due_reason);
    let mut out = Queue::uncapped();
    domain.forge.refresh_task_hold(task, hold);
    domain.forge.refresh_spec_revision(task, revision, &mut out);
    outputs(domain, env, decision, &mut out);
    if releasing {
        let _released = delegate_record::release(domain, env, decision, task);
    }
}

/// The landing cohort's account also includes non-procedure tasks' terminal records.
pub(crate) fn revision_saved(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    record: &jig_domain_core::Record,
) {
    let jig_domain_core::Record::Tasks(tasks::Stored::Live(task) | tasks::Stored::Ended(task)) = record else {
        return;
    };
    let mut out = Queue::uncapped();
    landing_route::cohort_saved(domain, env, task, &mut out);
    landing_route::lifecycle_saved(domain, task);
    outputs(domain, env, decision, &mut out);
}

pub(super) fn task_hold(
    connector: u16,
    phase: &tasks::Phase,
    placed: Option<u64>,
    revision: u64,
) -> Option<forge::TaskHold> {
    if placed.is_some() {
        return Some(forge::TaskHold::Blocked);
    }
    match phase {
        tasks::Phase::Held { source: Some(source), .. } => match source.as_ref() {
            tasks::HoldSource::Account { connector: owner, .. } if *owner == connector => {
                Some(forge::TaskHold::Change { revision })
            }
            tasks::HoldSource::Account { .. }
            | tasks::HoldSource::Circle(_)
            | tasks::HoldSource::Preparation { .. }
            | tasks::HoldSource::Wait { .. }
            | tasks::HoldSource::Resource(_)
            | tasks::HoldSource::Effect { .. } => Some(forge::TaskHold::Blocked),
        },
        tasks::Phase::Held { source: None, .. } | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => {
            Some(forge::TaskHold::Blocked)
        }
        tasks::Phase::Waiting | tasks::Phase::Active(_) => None,
    }
}

pub(super) fn dependency_releases_change(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64) {
    let mut out = Queue::uncapped();
    landing_route::release(domain, env, task, None, &mut out);
    if !out.is_empty() {
        outputs(domain, env, decision, &mut out);
    }
}

fn making_unavailable(row: &tasks::RunContext) -> bool {
    match row.phase {
        tasks::Phase::Held { .. } | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => true,
        tasks::Phase::Waiting | tasks::Phase::Active(_) => row.placed.is_some(),
    }
}

fn making_held(domain: &Domain, env: &Env<Limits>, row: &tasks::RunContext) -> bool {
    let tasks::Phase::Held { why: tasks::Hold::EffectFailed, source: Some(source), .. } = &row.phase else {
        return false;
    };
    let tasks::HoldSource::Account { connector, words, .. } = source.as_ref() else { return false };
    if *connector != domain.config.forge_connector {
        return false;
    }
    let Some(home) = domain.forge.home(row.project) else { return false };
    for &marker in b"gpo" {
        if making_account(domain, env, row, home, marker, words) {
            return true;
        }
    }
    false
}

fn making_account(
    domain: &Domain,
    env: &Env<Limits>,
    row: &tasks::RunContext,
    home: &forge::Repository,
    marker: u8,
    words: &[u8],
) -> bool {
    let task = row.task;
    let Some(branch) = tree_branch(home, row.root, marker, task, None, env.limits.forge.name_bytes) else {
        return false;
    };
    let Some(what) = branch_what(&branch, env.limits.forge.name_bytes) else { return false };
    let name = forge::Name { forge: home.provider.forge, repository: home.provider.repository, what };
    let Some(hold) = domain.forge.hold(&name) else { return false };
    if hold.task != task {
        return false;
    }
    if words.starts_with(&holds::make_words(domain, &name, b"")) {
        return true;
    }
    // A write's terminal account can supersede MakeFailed's read account.
    let mut target = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut target, b"; resource ");
    append(&mut target, &home.owner);
    append(&mut target, b"/");
    append(&mut target, &home.name);
    append(&mut target, b" branch ");
    append(&mut target, &branch);
    words.starts_with(b"create branch: ") && words.ends_with(target.as_slice())
}

fn retry_change_names(domain: &mut Domain, env: &Env<Limits>, task: u64) {
    if domain.forge.names(task).is_some() {
        return;
    }
    let Some(owner) = domain.forge.task_context(task) else { return };
    if !delegate_record::release_reason(owner.due_reason) {
        return;
    }
    let Some(row) = domain.forge.change(task) else { return };
    match row.change.state {
        forge_change::State::Landed { .. }
        | forge_change::State::Red { .. }
        | forge_change::State::Cleared { .. }
        | forge_change::State::Uncleared { .. }
        | forge_change::State::NoChange { .. }
        | forge_change::State::Ended => return,
        forge_change::State::Taking { .. }
        | forge_change::State::Producing { .. }
        | forge_change::State::Opening { .. }
        | forge_change::State::Recreating { .. }
        | forge_change::State::Reopening { .. }
        | forge_change::State::Checking { .. }
        | forge_change::State::Judging { .. }
        | forge_change::State::Gating { .. }
        | forge_change::State::Ready { .. }
        | forge_change::State::Preparing { .. }
        | forge_change::State::CancellingGates { .. }
        | forge_change::State::Queued { .. }
        | forge_change::State::First { .. }
        | forge_change::State::Updating { .. }
        | forge_change::State::WaitingProducer { .. }
        | forge_change::State::Resolving { .. }
        | forge_change::State::Repairing { .. }
        | forge_change::State::WaitingCopy { .. }
        | forge_change::State::Landing { .. }
        | forge_change::State::Held { .. } => {}
    }
    let Some(resources) = change_names(domain, &env.limits, row) else { return };
    domain.work.push(Work::Forge(forge::Event::Names { task, resources }));
}

// Every live pushing child counts, even after a gate takes the current delegate slot
// (temper/docs/design/domain/forge/change/repairs.md). Jig keeps these through their terminals.
fn change_delegate_live(domain: &Domain, task: u64) -> bool {
    let Some(owner) = domain.forge.task_context(task) else { return false };
    for child in &owner.delegates {
        if pushing_kind(domain.config.forge_connector, child.executor, &child.contract) {
            match child.phase {
                tasks::Phase::Waiting
                | tasks::Phase::Active(_)
                | tasks::Phase::Held { .. }
                | tasks::Phase::Closing(_) => {
                    return true;
                }
                tasks::Phase::Ended(_) => {}
            }
        }
    }
    false
}

/// The parent's procedure facts retain the live coding child, even before its first claim.
pub(crate) fn change_pushing_child(domain: &Domain, child: u64) -> bool {
    for context in &domain.forge.procedure_contexts() {
        for delegate in &context.delegates {
            if delegate.task == child {
                return pushing_kind(domain.config.forge_connector, delegate.executor, &delegate.contract);
            }
        }
    }
    if let Some(context) = domain.forge.task_context(child) {
        return pushing_kind(domain.config.forge_connector, context.executor, &context.contract);
    }
    false
}

fn pushing_kind(number: u16, executor: tasks::Executor, contract: &tasks::Contract) -> bool {
    match contract {
        tasks::Contract::Change { connector, kind, .. } => *connector == number && *kind == 2,
        tasks::Contract::Job { .. } => {
            executor == (tasks::Executor::Job { kind: forge::MERGE_KIND })
                || executor == (tasks::Executor::Job { kind: forge::CLOSE_KIND })
                || executor == (tasks::Executor::Job { kind: forge::HEAD_KIND })
        }
        tasks::Contract::Report { .. } | tasks::Contract::Approval { .. } | tasks::Contract::Verdict { .. } => false,
    }
}

fn delegation(context: &tasks::RunContext) -> tasks::DelegationContext {
    tasks::DelegationContext {
        project: context.project,
        requester: context.requester,
        deciding: context.phase == tasks::Phase::Waiting || context.phase == tasks::Phase::Active(tasks::Active::Due),
        authority: context.authority.clone(),
        numbers: context.numbers,
        tasks_left: context.tasks_left,
    }
}

fn context_root(domain: &Domain, task: u64) -> Option<u64> {
    Some(domain.forge.task_context(task)?.root)
}

// A task between attempts is not a run in progress (temper/docs/design/domain/forge/change/repairs.md).
fn change_delegate_running(domain: &Domain, task: u64) -> bool {
    let Some(row) = domain.forge.change(task) else { return false };
    let Some((child, _)) = row.delegate else { return false };
    let Some(context) = domain.forge.task_context(task) else { return false };
    let Some(child) = delegate_context(context, child) else { return false };
    match &child.phase {
        tasks::Phase::Active(active) | tasks::Phase::Held { was: tasks::Was::Active(active), .. } => match active {
            tasks::Active::Claimed { .. } | tasks::Active::Running { .. } => true,
            tasks::Active::Idle | tasks::Active::Due | tasks::Active::Preparing | tasks::Active::BackingOff { .. } => {
                false
            }
        },
        tasks::Phase::Closing(_) | tasks::Phase::Held { was: tasks::Was::Closing(_), .. } => true,
        tasks::Phase::Waiting | tasks::Phase::Held { was: tasks::Was::Waiting, .. } | tasks::Phase::Ended(_) => false,
    }
}

// Only the root knows which tracked goals still live (domain/forge/change/records.md, 1).
fn change_unpinned(domain: &Domain, task: u64) -> bool {
    if !domain.forge.droppable(task) && !domain.forge.droppable_last(task) {
        return false;
    }
    let row = domain.forge.change(task).expect("droppable change");
    let goal = match row.goal {
        Some(goal) => Some(goal),
        None => tracked_ancestor(domain, tasks::Party::Task(task)),
    };
    match goal {
        Some(goal) => domain.forge.task_context(goal).is_none(),
        None => true,
    }
}

fn drop_settled_change(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<forge::Request>) {
    let tasks = domain.forge.change_tasks();
    if tasks.len() != skein_lib::usize_of(env.limits.forge.changes) {
        return;
    }
    let mut oldest = None;
    let mut oldest_last = None;
    for number in tasks {
        let settled = domain.forge.droppable(number);
        if !change_unpinned(domain, number) {
            continue;
        }
        let slot = if settled { &mut oldest } else { &mut oldest_last };
        *slot = Some(match *slot {
            Some(prior) => number.min(prior),
            None => number,
        });
    }
    if let Some(task) = oldest.or(oldest_last) {
        forge::step(
            &mut domain.forge,
            &crate::translate::environment_forge(env),
            forge::Event::DropChange { task },
            out,
        );
    }
}

/// Register the connector's procedure beside the task's first due step.
/// Parameter 1 names a project-unique repository tag, 2 the base,
/// 3 an optional already-pushed branch, 4 the pull body, 5 priority, and 10 the pull title.
pub(crate) fn start_change(domain: &mut Domain, env: &Env<Limits>, context: &tasks::RunContext) -> bool {
    start_recovered_change(domain, env, context, None)
}

struct HandedPin {
    holder: u64,
    finish: Option<skein_forge::api::Commit>,
    way: Option<Box<[u8]>>,
}

pub(super) fn register_handed(
    domain: &mut Domain,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    holder: u64,
    finish: Option<skein_forge::api::Commit>,
    way: Option<Box<[u8]>>,
) {
    let pin = HandedPin { holder, finish, way };
    if !change_start(domain, env, context, None, Some(pin)) {
        start_refused(domain, context.task);
    }
}

pub(super) fn start_recovered_change(
    domain: &mut Domain,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    recovered: Option<(u64, Option<skein_lib::Wall>)>,
) -> bool {
    change_start(domain, env, context, recovered, None)
}

#[expect(clippy::too_many_lines, reason = "one procedure registration and fresh-step route")]
fn change_start(
    domain: &mut Domain,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    recovered: Option<(u64, Option<skein_lib::Wall>)>,
    handed: Option<HandedPin>,
) -> bool {
    let task = context.task;
    if prepared_parameter_conflict(&context.spec.parameters) || close::refusal(domain, context).is_some() {
        return false;
    }
    let mut provider = None;
    let mut base = None;
    let mut branch = None;
    let mut body = None;
    let mut priority = 0_i32;
    let mut base_repair = false;
    let mut producer = None;
    let mut llm = crate::ChangeLlm::default();
    let mut route = None;
    let mut way_bytes = None;
    let mut legacy_way_parameter = false;
    let mut requester_branch = false;
    let mut repairs = None;
    let mut follows = None;
    let mut catch_up = None;
    let mut close = None;
    let mut source = None;
    let mut prepared_source = None;
    let mut holder = None;
    for parameter in &context.spec.parameters {
        match parameter {
            tasks::Parameter::Resource { name: 1, connector, resource } => {
                if *connector != domain.config.forge_connector {
                    return false;
                }
                let Some(repository) = domain.forge.repository_tag(context.project, *resource) else { return false };
                provider = Some(repository.provider);
            }
            tasks::Parameter::Bytes { name: 2, value } => base = Some(value.clone()),
            tasks::Parameter::Bytes { name: 3, value } => branch = Some(value.clone()),
            tasks::Parameter::Bytes { name: 4, value } => body = Some(value.clone()),
            tasks::Parameter::Number { name: 5, value } => {
                let Ok(number) = i32::try_from(*value) else { return false };
                priority = number;
            }
            tasks::Parameter::Number { name: 9, value: 1 } => base_repair = true,
            tasks::Parameter::Bytes { name: 11, value } => {
                let Some(choices) = change_llm::read(value) else { return false };
                (producer, llm) = choices;
                // A way carries its producer in 21, but role-model choices still travel in 11.
                legacy_way_parameter |= producer.is_some();
            }
            tasks::Parameter::Number { name: 14, value: 2 } => {
                legacy_way_parameter = true;
                route = Some(forge_change::Route::Up);
            }
            tasks::Parameter::Number { name: 11, value: 1 } => {
                legacy_way_parameter = true;
                requester_branch = true;
            }
            tasks::Parameter::Bytes { name: forge::WAY_CHANGE, value } => {
                if way_bytes.is_some() {
                    return false;
                }
                way_bytes = Some(value.as_ref());
            }
            tasks::Parameter::Bytes { name: 12, value } => {
                if value.len() != 40 && value.len() != 64 {
                    return false;
                }
                let mut commit = [0_u8; 32];
                for (pair, cell) in value.as_chunks::<2>().0.iter().zip(&mut commit) {
                    for digit in pair {
                        let nibble = match digit {
                            b'0'..=b'9' => digit.saturating_sub(b'0'),
                            b'a'..=b'f' => digit.saturating_sub(b'a').saturating_add(10),
                            _ => return false,
                        };
                        *cell = cell.saturating_mul(16).saturating_add(nibble);
                    }
                }
                repairs = Some(commit);
            }
            tasks::Parameter::Bytes { name: forge::routing::PREPARED_SOURCE, value } => {
                prepared_source = Some(value.clone());
            }
            tasks::Parameter::Bytes { name: 19, value } => {
                let Some(value) = change_source(value, env.limits.forge.name_bytes) else { return false };
                source = Some(value);
            }
            tasks::Parameter::Bytes { name: 18, value } => {
                let Some(value) = change_follows(value, env.limits.forge.follow_merge) else { return false };
                follows = Some(value);
            }
            // The close request is parameter 17 (temper/docs/design/domain/forge/change/README.md, 1).
            tasks::Parameter::Bytes { name: 17, value } => close = Some(value.clone()),
            tasks::Parameter::Bytes { name: 16, value } => {
                let Some(commit) = catch_up_commit(value) else { return false };
                catch_up = Some(commit);
            }
            tasks::Parameter::Number { name: 20, value } if holder.is_none() => holder = Some(*value),
            tasks::Parameter::Bytes { name: 6 | 10 | 20, .. } => {}
            tasks::Parameter::Number { .. } | tasks::Parameter::Bytes { .. } | tasks::Parameter::Resource { .. } => {
                return false;
            }
        }
    }
    if way_bytes.is_some() && legacy_way_parameter {
        return false;
    }
    // With a recipe's change text, an explicit branch is the branch its goal hands over.
    requester_branch |= way_bytes.is_some() && branch.is_some();
    let review_charter = domain.forge.charters().review;
    let way_policy = if let Some(text) = way_bytes
        && domain.forge.change(task).is_none()
    {
        let policy = match &handed {
            Some(HandedPin { way: Some(way), .. }) => (task, Some(way.as_ref())),
            Some(HandedPin { way: None, .. }) | None => (holder.unwrap_or(task), None),
        };
        let Some(recorded) = way_change::read(domain, context, policy, text, llm.producer, review_charter) else {
            return false;
        };
        route = Some(if closer_route::milestone_step(domain, context.requester) {
            forge_change::Route::Up
        } else {
            recorded.route
        });
        llm.producer = recorded.producing_llm;
        if let Some(forge::change_way::WayCharter::Deployment(number)) = &recorded.way.producer {
            producer = Some(*number);
        }
        if let Some(own) = recorded.way.priority {
            priority = i32::try_from(own).unwrap_or(i32::MAX);
        }
        Some(recorded.way)
    } else {
        None
    };
    if source.is_some()
        && (branch.is_some() || requester_branch || catch_up.is_some() || close.is_some() || follows.is_some())
    {
        return false;
    }
    if domain.forge.change(task).is_none()
        && let Some(follows) = &follows
        && let Err(words) = follow_route::check(domain, context.project, context.requester, follows, Some(task), &[])
    {
        holds::hold(domain, task, &words);
        return true;
    }
    let waits_word = match &follows {
        Some(follows) => follow_route::owner_wait(domain, task, context.project, follows),
        None => false,
    };
    let mut route =
        route.unwrap_or(if follows.is_some() { forge_change::Route::Up } else { forge_change::Route::None });
    match context.requester {
        tasks::Party::Task(_) => {}
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => route = forge_change::Route::None,
    }
    let Some(provider) = provider else { return false };
    if base_repair {
        match context.requester {
            tasks::Party::Deployment { .. } => {}
            tasks::Party::Task(_) | tasks::Party::Person(_) => return false,
        }
    }
    let Some(adopted) = domain.forge.repository(provider) else { return false };
    if adopted.project != context.project || adopted.role == forge::Role::Context || !adopted.kinds.open {
        return false;
    }
    let mut taken = None;
    let copy_source = match &source {
        Some(source) => forge::routing::copy_ref(&adopted.prefix, &source.branch),
        None => None,
    };
    match (copy_source, holder, handed) {
        (Some((_, owner)), Some(holder), Some(pin)) if owner == holder && pin.holder == holder => {
            let source = source.as_mut().expect("handed source");
            let Some(commit) = source.at else { return false };
            source.finish = pin.finish;
            taken = Some(commit);
        }
        (Some((_, owner)), Some(holder), None) if owner == holder && domain.forge.change(task).is_some() => {}
        (None, None, None) => {}
        _ => return false,
    }
    let base = match base {
        Some(base) => base,
        None => adopted.landing.clone(),
    };
    let (branch, branch_root) = match branch {
        Some(branch) => (branch, None),
        None => {
            let root = context.root;
            let Some(branch) = tree_branch(adopted, root, b'c', task, None, env.limits.forge.name_bytes) else {
                return false;
            };
            (branch, Some(root))
        }
    };
    let Some(parts) = branch_parts(&branch, env.limits.forge.name_bytes) else { return false };
    if base.is_empty() || branch.is_empty() || context.spec.words.is_empty() {
        return false;
    }
    let Some(base_parts) = branch_parts(&base, env.limits.forge.name_bytes) else { return false };
    let goal = if let Some(goal) = &context.goal { Some(goal.task) } else { None };
    if let Some(source) = &prepared_source {
        let Some(goal) = goal else { return false };
        let Some(root) = branch_root else { return false };
        let Some(held) = tree_branch(adopted, root, b'g', goal, None, env.limits.forge.name_bytes) else {
            return false;
        };
        if *source != held || *source == base || !held_by(domain, &forge::branch_name(provider, source), goal) {
            return false;
        }
        if let Some(number) = landing_on_source(domain, env, provider, source, Some(task)) {
            let text =
                skein_lib::bytes::concat(&[b"branch mine: change task ", &decimal(number), b" is on it already."]);
            holds::hold(domain, task, &text);
            return true;
        }
    }
    let way = match way_policy.as_deref() {
        Some(policy) => Some((policy, review_charter)),
        None => None,
    };
    let Some(gates) =
        domain.forge.configured_change_gates(&env.limits.forge, adopted, &base, domain.forge.change_touched(task), way)
    else {
        return false;
    };
    if domain.forge.change(task).is_none() {
        let mut out = Queue::uncapped();
        drop_settled_change(domain, env, &mut out);
        let milestone = match milestones::of(context, goal) {
            Some(task) => Some(task),
            None => milestones::branch_ancestor(domain, context),
        };
        let mut person = if holder.is_some()
            && let tasks::Party::Person(person) = context.requester
        {
            Some(person)
        } else {
            None
        };
        let mut goal_title = None;
        let mut draft = None;
        if let Some(goal) = goal
            && let Some(row) = domain.forge.task_context(goal)
        {
            person = super::decided::person(domain.config.forge_connector, row);
            let title = temper_engine_domain_forge_closer::first_line(&row.spec.words);
            if !title.is_empty() {
                goal_title = Some(forge::text::fit(title, forge::LOGGED_TITLE_BYTES, "…".as_bytes()));
            }
            draft = goal_draft(&row.spec.words);
        }
        let registration = forge::Event::Change {
            row: forge::ChangeRow {
                settling: false,
                behind_wait: None,
                room: None,
                kept: taken,
                copy_update: None,
                regate: None,
                ci_recheck: None,
                opened_source: source.clone(),
                source: prepared_source,
                source_head: None,
                prepared_base: None,
                goal_base_released: false,
                task_release: None,
                job: None,
                signed: Box::new([]),
                task,
                repository: provider,
                branch: branch.clone(),
                base: base.clone(),
                // Job producers have no agent to supply their pull request's title.
                title: if close.is_some() {
                    context.spec.words.clone()
                } else if catch_up.is_some() {
                    Box::from(b"Catch up landing branch".as_slice())
                } else {
                    initial_change_title(&context.spec.parameters)
                },
                body: match body {
                    Some(body) => body,
                    None => context.spec.words.clone(),
                },
                priority,
                ci: None,
                asks: Box::new([]),
                handed: 0,
                previous: None,
                change: forge_change::Change {
                    ended_held: None,
                    early: forge_change::Early::None,
                    way: forge_change::Way::Queue,

                    task,
                    state: if source.is_some() {
                        forge_change::State::Taking { requested: false }
                    } else if requester_branch {
                        forge_change::State::Opening { requested: false }
                    } else {
                        forge_change::State::Producing { requested: false }
                    },
                    gates,
                    clean: Box::new([]),
                    gate_failures: Box::new([]),
                    released_resolution: false,
                    released: None,
                    repairs: 0,
                    resolutions: 0,
                    updates: 0,
                    stale: None,
                    since: env.wall,
                    ready_since: None,
                    owns_turn: false,
                    last_head: None,
                    last_checked: None,
                    last_checked_by: None,
                    clock: None,
                },
                pull: None,
                pending: None,
                effect: forge_change::EffectResult::None,
                delegate: None,
                delegate_status: forge_change::Status::Unknown,
                spec_revision: 0,
                gate_revision: 0,
                delegate_flake: false,
                delegate_no_test: false,
                delegate_head: None,
                delegate_words: None,
                verdicts: Box::new([]),
                goal,
                milestone,
                person,
                goal_title,
                draft,
                ending: None,
                repair_tasks: Box::new([]),
                resolution_tasks: Box::new([]),
                result: forge::ChangeResult::empty(),
                gate_remarks: Box::new([]),
                drift: None,
                base_repair,
                queue_repair: None,
                queue_repairs: 0,
                producing_charter: producer.unwrap_or(domain.forge.charters().change),
                review_charter,
                way_policy,
                producing_llm: llm.producer,
                review_llm: llm.review,
                questions: forge_change::Questions { route, ..forge_change::Questions::default() },
                effect_account: None,
                producer_failure: None,
                temper_dir_fault: None,
                runner_ci: None,
                close_at: None,
                report: Box::new([]),
                repairs,
                follows,
                catch_up,
                close,
                merge_result: None,
                history: None,
                follow_check: None,
            },
        };
        forge::step(&mut domain.forge, &crate::translate::environment_forge(env), registration, &mut out);
        domain.work.push(Work::ForgeSettings(out));
        if domain.forge.change(task).is_none() {
            return true;
        }
        let branch_name =
            forge::Name { forge: provider.forge, repository: provider.repository, what: forge::What::Branch(parts) };
        let base_name = forge::Name {
            forge: provider.forge,
            repository: provider.repository,
            what: forge::What::Branch(base_parts),
        };
        let resources: Box<[forge::Name]> = if domain.forge.branch_head(&branch_name).is_some() {
            Box::new([branch_name.clone(), base_name])
        } else {
            Box::new([base_name])
        };
        domain.work.push(Work::Forge(forge::Event::Names { task, resources }));
        if !requester_branch {
            domain.work.push(Work::Forge(forge::Event::Hold { entry: 0, task, resource: branch_name, from: None }));
        }
        if let Some(goal) = &context.goal {
            subscribe_goal(
                domain,
                env,
                goal.task,
                goal.ended_by,
                forge::Topic::Landings { repository: provider, branch: base.clone() },
            );
        }
    } else {
        change_results(domain, context, recovered);
        // Registration can persist before its branch hold meets a limit. A
        // release retries that entrance before the first producer claims it.
        let resource = forge::branch_name(provider, &branch);
        let released = match domain.forge.task_context(task) {
            Some(owner) => delegate_record::release_reason(owner.due_reason),
            None => false,
        };
        let starting = match domain.forge.change(task) {
            Some(row) => !row.terminal() && row.delegate.is_none() && row.change.last_head.is_none(),
            None => false,
        };
        if !requester_branch && released && starting && domain.forge.hold(&resource).is_none() {
            domain.work.push(Work::Forge(forge::Event::Hold { entry: 0, task, resource, from: None }));
        }
    }
    if taken.is_some() {
        // This is registration at admission; the fenced due step will make or check its branch.
        return true;
    }
    step_dependents(domain, env, task);
    retry_change_names(domain, env, task);
    if waits_word {
        let Some((connector, code, step)) = domain.forge.offered_step(task) else { return true };
        let mut out = Queue::uncapped();
        domain.forge.set_settling(task, false, &mut out);
        if !out.is_empty() {
            domain.work.push(Work::ForgeSettings(out));
        }
        domain.work.push(super::procedure_step(connector, task, step, code, ProcedureStep::new(StepEnd::Wait)));
        return true;
    }
    entry_numbers::reserve(
        domain,
        env,
        entry_numbers::Candidate::Change { task, repository: provider, base, mode: entry_numbers::Change::Due },
    )
}

fn held_by(domain: &Domain, name: &forge::Name, goal: u64) -> bool {
    match domain.forge.hold(name) {
        Some(hold) => hold.task == goal,
        None => false,
    }
}

fn change_results(domain: &mut Domain, context: &tasks::RunContext, recovered: Option<(u64, Option<skein_lib::Wall>)>) {
    let task = context.task;
    for word in &context.inbox {
        let tasks::Party::Task(child) = word.from else { continue };
        // A retired delegate's inbox terminal is not fresh evidence (change/repairs.md, A release).
        let Some((current, kind)) = domain.forge.change(task).expect("registered change").delegate else { continue };
        if child != current {
            continue;
        }
        let failure = if kind == forge_change::Delegate::Close || kind == forge_change::Delegate::Finish {
            close::failure(context, child, &word.kind)
        } else {
            None
        };
        let held = failure.is_some();
        let status = if held {
            Some((forge_change::Status::Failed, true, false))
        } else {
            change_delegate_status(&word.kind, kind)
        };
        if let Some((status, failed, cancelled)) = status {
            domain.work.push(Work::Forge(forge::Event::DelegateResult {
                ended_at: match recovered {
                    Some((recovered, at)) if recovered == child => at,
                    Some(_) | None => None,
                },
                task,
                child,
                status,
                no_change: word.kind == tasks::MessageKind::Result(tasks::ResultKind::NoChange),
                flake: if let tasks::MessageKind::Result(tasks::ResultKind::Verdict { code, .. }) = word.kind {
                    code == forge::REPAIR_FLAKE && repair_verdict(kind, code)
                } else {
                    false
                },
                no_test: if let tasks::MessageKind::Result(tasks::ResultKind::Verdict { code, .. }) = word.kind {
                    code == forge::REPAIR_NO_TEST && repair_verdict(kind, code)
                } else {
                    false
                },
                failed,
                lost: failure == Some(tasks::Class::Lost),
                cancelled,
                words: if held {
                    close::failure_words(context, child).unwrap_or(&word.words).into()
                } else {
                    word.words.clone()
                },
            }));
        }
    }
}

fn closer_waiting(domain: &Domain, task: u64) -> bool {
    let Some(change) = domain.forge.change(task) else { return false };
    if change.close.is_none() {
        return false;
    }
    let Some(row) = domain.forge.task_context(task) else { return false };
    let tasks::Party::Task(closer) = row.requester else { return false };
    domain.forge.closer(closer).is_some()
        && match domain.forge.task_context(closer) {
            Some(row) => !row.pending.is_empty(),
            None => false,
        }
}

// Both a due procedure and a CI hold read the same coherent snapshot (domain/forge/change/repairs.md).
fn change_step(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    entry: u64,
    provider: skein_forge::api::Repository,
    base: &[u8],
    held_read: bool,
) -> forge::Event {
    let released = !held_read && delegate_record::is_release(domain, task);
    forge::Event::StepChange {
        merge_job: match domain.forge.task_context(task) {
            Some(context) => {
                context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::MERGE_KIND))
            }
            None => false,
        },
        task,
        entry,
        kept: landing_route::kept(domain, env, task),
        pending: landing_route::pending(domain, env, task, provider, base),
        heard: forge_change::Heard {
            review_request: None,
            start_conflict: None,
            lacking: change_authority_lack(domain, task),
            spend: change_spend(domain, task),
            delegate: forge_change::Status::Unknown,
            delegate_running: change_delegate_running(domain, task),
            flake: false,
            no_test: false,
            delegate_live: change_delegate_live(domain, task),
            closer_waiting: closer_waiting(domain, task),
            effect: forge_change::EffectResult::None,
            // A held read is no release, even if a past release remains the task's due reason.
            // The forge consumes a person's release before starting asynchronous reads.
            released,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: match domain.forge.queue_repair(provider, base) {
            Some((_, repair)) => domain.forge.task_context(repair).is_some(),
            None => false,
        },
    }
}

/// Bounded display names, attached to an unsettled change flight only.
pub(crate) fn change_repositories(domain: &Domain, project: u32) -> Box<[Box<[u8]>]> {
    let repositories = domain.forge.writable_repositories(project);
    let mut names = List::with_capacity(u32::try_from(repositories.len()).expect("bounded repositories"));
    for repository in &repositories {
        names.push(repository_name(repository)).expect("bounded repositories");
    }
    names.into_boxed()
}

/// Resolve a run's repository name before checking authority on the read's resource.
pub(crate) fn named_repository(
    domain: &Domain,
    project: u32,
    named: Option<&[u8]>,
) -> Result<forge::Repository, tasks::Refusal> {
    let repositories = domain.forge.readable_repositories(project);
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
            chosen = Some(repository);
        }
    }
    match chosen {
        Some(repository) => Ok(repository.clone()),
        None => Err(tasks::Refusal::Unknown),
    }
}

pub(crate) fn read_repositories(domain: &Domain, project: u32) -> Box<[Box<[u8]>]> {
    let repositories = domain.forge.readable_repositories(project);
    let mut names = List::with_capacity(u32::try_from(repositories.len()).expect("bounded repositories"));
    for repository in &repositories {
        names.push(repository_name(repository)).expect("bounded repositories");
    }
    names.into_boxed()
}

/// One builder's authority before the change takes its slot and level
/// (temper/docs/design/domain/forge/change/opened.md, 3).
/// Intersect the run's grants with the resources the change reads and writes.
fn change_grants(
    domain: &Domain,
    env: &Env<Limits>,
    repository: &forge::Repository,
    held_grants: &[tasks::Grant],
    dispatch: bool,
    taking: bool,
) -> Result<Box<[tasks::Grant]>, tasks::Refusal> {
    let name = resource_name(repository, &forge::What::Repository, env.limits.authority.segments)
        .ok_or(tasks::Refusal::AuthorityShape)?;
    let exact = tasks::Pattern {
        segments: Box::from(name.segments.get(..3).expect("repository prefix")),
        last: tasks::Last::Exact(repository.name.clone()),
    };
    let descendants = authority::Pattern { segments: name.segments.clone(), last: authority::Last::Open(Box::new([])) };
    let mut grants = List::with_capacity(env.limits.tasks.authority_grants);
    for grant in held_grants {
        if grant.connector != domain.config.forge_connector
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

/// A change's expansion either refuses the batch or answers in the host's words.
pub(crate) enum ChangeRefused {
    Refusal(tasks::Refusal),
    Words(Box<[u8]>),
}

pub(super) struct ChangePlan {
    pub(super) batch: Box<[super::Delegate]>,
    pub(super) ignored: Box<[Box<[u8]>]>,
}

/// Build a plan's changes together; jig admits all of them in one delegation.
/// Plan members require the control family (domain/agent/tools-change.md, 1).
pub(super) fn change_batch(
    domain: &Domain,
    env: &Env<Limits>,
    caller: &requests::Caller,
    changes: &[crate::ChangeCall],
) -> Result<ChangePlan, ChangeRefused> {
    change_batch_with(domain, env, caller.context.task, &caller.delegation, Some(&caller.context), changes)
}

fn change_batch_with(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    context: &tasks::DelegationContext,
    row: Option<&tasks::RunContext>,
    changes: &[crate::ChangeCall],
) -> Result<ChangePlan, ChangeRefused> {
    let work = if let Some(row) = row
        && row.recipes.is_some()
    {
        Some(row)
    } else {
        None
    };
    let in_way = work.is_some();
    for change in changes {
        super::work::tool::outside(&change.work)?;
    }
    if !in_way {
        for change in changes {
            if change.recipe.is_some() {
                return Err(ChangeRefused::Words(super::work::tool::OUTSIDE.into()));
            }
        }
    }
    change_plan_authority(row, context, changes)?;
    let Ok(count) = u32::try_from(changes.len()) else {
        return Err(ChangeRefused::Refusal(tasks::Refusal::Batch));
    };
    if count == 0 {
        return Err(ChangeRefused::Refusal(tasks::Refusal::Batch));
    }
    let spend = change_batch_spend(context, count)?;
    let rooms = change_task_rooms(env, context, count)?;
    let mut batch = List::with_capacity(count);
    let mut ignored = List::with_capacity(count.saturating_mul(2));
    for (index, change) in changes.iter().enumerate() {
        let earlier = changes.get(..index).expect("earlier changes in this batch");
        let dependencies = change_dependencies(change, earlier)?;
        let mut member_context = context.clone();
        if count > 1 {
            member_context.tasks_left = rooms.get(index).expect("one room per member").saturating_add(1);
        }
        let mut member = if let Some(run) = work {
            work_change::member(domain, env, run, &member_context, change, spend, &mut ignored)?
        } else {
            change_member(domain, env, (task, &member_context), change, batch.as_slice(), spend, &mut ignored)?
        };
        member.dependencies = dependencies;
        batch.push(member).expect("bounded change batch");
    }
    Ok(ChangePlan { batch: batch.into_boxed(), ignored: ignored.into_boxed() })
}

/// Share descendants equally, redistributing room beyond a member's policy cap.
fn change_task_rooms(
    env: &Env<Limits>,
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
            let cap = change_task_limit(env);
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

fn change_questions(domain: &Domain, project: u32, change: &crate::ChangeCall) -> forge_change::Route {
    match change.questions {
        Some(crate::ChangeQuestions::None) => forge_change::Route::None,
        Some(crate::ChangeQuestions::Up) => forge_change::Route::Up,
        None => domain.forge.project_questions(project),
    }
}

fn change_task_limit(env: &Env<Limits>) -> u32 {
    env.limits.forge.change_policy.tasks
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

fn change_plan_authority(
    row: Option<&tasks::RunContext>,
    context: &tasks::DelegationContext,
    changes: &[crate::ChangeCall],
) -> Result<(), ChangeRefused> {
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
                || change.llm != crate::ChangeLlm::default()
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
    if let Some(row) = row
        && let Some(words) = super::goal::change_refusal(row)
    {
        return Err(ChangeRefused::Words(words));
    }
    Ok(())
}

fn change_batch_spend(context: &tasks::DelegationContext, count: u32) -> Result<u64, ChangeRefused> {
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

fn change_dependencies(
    change: &crate::ChangeCall,
    earlier: &[crate::ChangeCall],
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
            crate::ChangeAfter::Task(number) => jig_domain_core::Dependency::Existing(*number),
            crate::ChangeAfter::Name(name) => {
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

fn change_member(
    domain: &Domain,
    env: &Env<Limits>,
    (task, context): (u64, &tasks::DelegationContext),
    change: &crate::ChangeCall,
    earlier: &[super::Delegate],
    spend: u64,
    ignored: &mut List<Box<[u8]>>,
) -> Result<super::Delegate, ChangeRefused> {
    let repository = match change_repository(domain, context.project, change.repository.as_deref()) {
        Ok(repository) => repository,
        Err(why) => return Err(ChangeRefused::Refusal(why)),
    };
    let head = change_branch(domain, env, task, &repository, change, earlier)?;
    if change.merge.is_some()
        && !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::MERGE_KIND))
    {
        return Err(ChangeRefused::Words(Box::from(
            b"change's merge: its authority does not delegate to the merge job.".as_slice(),
        )));
    }
    let base = change_destination(domain, env, task, &repository, change)?;
    change_repairs(domain, env, change, &repository, &base)?;
    let origin = ChangeOrigin::plain(context.authority.clone(), context.tasks_left);
    let mut change = change.clone();
    let charters = domain.forge.charters();
    work_change::model_hints(
        domain,
        (change.producer.unwrap_or(charters.change), charters.review),
        context.authority.models,
        &mut change.llm,
        ignored,
    );
    let draft = match head {
        ChangeHead::Prepared(source) => {
            let goal = domain.forge.task_context(task).expect("the calling goal");
            change.words.clone_from(&goal.spec.words);
            prepared_change(domain, env, &origin, &change, &repository, base, source, spend)
        }
        ChangeHead::Held(branch) => chat_change(domain, env, &origin, &change, &repository, base, Some(branch), spend),
        ChangeHead::Own => chat_change(domain, env, &origin, &change, &repository, base, None, spend),
    };
    match draft {
        Ok(member) => Ok(member),
        Err(refusal) => match refusal {
            ChangeBuildRefused::Task(why) => Err(ChangeRefused::Refusal(why)),
            ChangeBuildRefused::Speed { model, speed } => {
                Err(ChangeRefused::Words(speed_refusal(domain, model, speed.as_bytes())))
            }
        },
    }
}

fn change_repairs(
    domain: &Domain,
    env: &Env<Limits>,
    change: &crate::ChangeCall,
    repository: &forge::Repository,
    base: &[u8],
) -> Result<(), ChangeRefused> {
    if let Some(commit) = change.repairs {
        let red = domain.forge.landing_red(repository.provider, &commit, base);
        if red != forge::LandingRed::Red {
            let name = repository_name(repository);
            // Fixed refusal words, commit digits, and the two bounded branch names.
            let capacity = 128_u32
                .checked_add(u32::try_from(name.len()).expect("repository name fits u32"))
                .expect("bounded repository name")
                .checked_add(env.limits.forge.name_bytes.saturating_mul(2))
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

fn change_repository(domain: &Domain, project: u32, named: Option<&[u8]>) -> Result<forge::Repository, tasks::Refusal> {
    let repositories = domain.forge.writable_repositories(project);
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
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    repository: &forge::Repository,
) -> Result<Option<Box<[u8]>>, ChangeRefused> {
    let Some(context) = domain.forge.task_context(task) else { return Ok(None) };
    if let Some(branch) = held_goal_branch_in_tree(domain, env, context.root, task, repository)? {
        return Ok(Some(branch));
    }
    for ancestor in &context.lineage {
        if let Some(branch) = held_goal_branch_in_tree(domain, env, context.root, ancestor.task, repository)? {
            return Ok(Some(branch));
        }
    }
    Ok(None)
}

fn held_goal_branch(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    repository: &forge::Repository,
) -> Result<Option<Box<[u8]>>, ChangeRefused> {
    let root = context_root(domain, task).ok_or(ChangeRefused::Refusal(tasks::Refusal::Unknown))?;
    held_goal_branch_in_tree(domain, env, root, task, repository)
}

fn held_goal_branch_in_tree(
    domain: &Domain,
    env: &Env<Limits>,
    root: u64,
    task: u64,
    repository: &forge::Repository,
) -> Result<Option<Box<[u8]>>, ChangeRefused> {
    let branch = tree_branch(repository, root, b'g', task, None, env.limits.forge.name_bytes)
        .ok_or(ChangeRefused::Refusal(tasks::Refusal::Spec))?;
    let name = forge::Name {
        forge: repository.provider.forge,
        repository: repository.provider.repository,
        what: branch_what(&branch, env.limits.forge.name_bytes).ok_or(ChangeRefused::Refusal(tasks::Refusal::Spec))?,
    };
    if let Some(hold) = domain.forge.hold(&name)
        && hold.task == task
    {
        return Ok(Some(branch));
    }
    Ok(None)
}

/// Keep ordinary child destinations on their held goal branch (domain/forge/branches.md, 1).
fn change_destination(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    repository: &forge::Repository,
    change: &crate::ChangeCall,
) -> Result<Box<[u8]>, ChangeRefused> {
    if change.branch == Some(crate::ChangeBranch::Mine) && change.landing.is_none() {
        return Ok(repository.landing.clone());
    }
    let base = change_landing(domain, env, task, repository, change.landing.as_ref())?;
    if change.branch != Some(crate::ChangeBranch::Mine)
        && let Some(goal) = change_goal_branch(domain, env, task, repository)?
        && base != goal
    {
        return Err(ChangeRefused::Words(Box::from(
            b"landing: this task's goal holds a branch; land child changes into it, then land it whole with branch mine.".as_slice(),
        )));
    }
    Ok(base)
}

fn change_landing(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    repository: &forge::Repository,
    landing: Option<&crate::ChangeLanding>,
) -> Result<Box<[u8]>, ChangeRefused> {
    match landing {
        None => Ok(match change_goal_branch(domain, env, task, repository)? {
            Some(branch) => branch,
            None => repository.landing.clone(),
        }),
        Some(crate::ChangeLanding::Branch(branch)) => {
            branch_parts(branch, env.limits.forge.name_bytes).ok_or(ChangeRefused::Refusal(tasks::Refusal::Spec))?;
            Ok(branch.clone())
        }
        Some(crate::ChangeLanding::Goal) => match change_goal_branch(domain, env, task, repository)? {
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

/// Resolve the requester's held branch before building any delegate (domain/forge/change/README.md, 1).
fn refuse_named_branch(repository: &forge::Repository, change: &crate::ChangeCall) -> Result<(), ChangeRefused> {
    let Some(crate::ChangeBranch::Named(branch)) = &change.branch else { return Ok(()) };
    let reason = if forge::routing::copy_ref(&repository.prefix, branch).is_some() {
        b" is a copy ref and cannot be used as a change source.".as_slice()
    } else {
        b": only mine can be handed in as a change branch.".as_slice()
    };
    Err(ChangeRefused::Words(skein_lib::bytes::concat(&[b"branch ", branch, reason])))
}

fn change_branch(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    repository: &forge::Repository,
    change: &crate::ChangeCall,
    earlier: &[super::Delegate],
) -> Result<ChangeHead, ChangeRefused> {
    refuse_named_branch(repository, change)?;
    let Some(crate::ChangeBranch::Mine) = &change.branch else { return Ok(ChangeHead::Own) };
    let choice = b"mine";
    if change.branch == Some(crate::ChangeBranch::Mine) && change.landing == Some(crate::ChangeLanding::Goal) {
        return Err(ChangeRefused::Words(Box::from(
            b"branch mine with landing goal: a branch cannot land into itself.".as_slice(),
        )));
    }
    let root = context_root(domain, task).ok_or(ChangeRefused::Refusal(tasks::Refusal::Unknown))?;
    let branch = tree_branch(repository, root, b'g', task, None, env.limits.forge.name_bytes)
        .ok_or(ChangeRefused::Refusal(tasks::Refusal::Spec))?;
    let name = forge::Name {
        forge: repository.provider.forge,
        repository: repository.provider.repository,
        what: branch_what(&branch, env.limits.forge.name_bytes).ok_or(ChangeRefused::Refusal(tasks::Refusal::Spec))?,
    };
    let held = match domain.forge.hold(&name) {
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
    if let Some(number) = landing_on_source(domain, env, repository.provider, &branch, None) {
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
            connector: domain.config.forge_connector,
            resource: forge::tag(repository.provider.forge, repository.provider.repository),
        }) && (prior.spec.parameters.contains(&tasks::Parameter::Bytes { name: 3, value: branch.clone() })
            || prior
                .spec
                .parameters
                .contains(&tasks::Parameter::Bytes { name: forge::routing::PREPARED_SOURCE, value: branch.clone() }))
        {
            let mut words = List::with_capacity(64); // Fixed refusal and either branch choice.
            append(&mut words, b"branch ");
            append(&mut words, choice);
            append(&mut words, b": an earlier change of this call is on it.");
            return Err(ChangeRefused::Words(words.into_boxed()));
        }
    }
    Ok(match domain.forge.dot_goal(&name) {
        forge::DotGoal::Goal => ChangeHead::Prepared(branch),
        forge::DotGoal::Project | forge::DotGoal::Unrecorded | forge::DotGoal::Documents => ChangeHead::Held(branch),
    })
}

fn landing_on_source(
    domain: &Domain,
    env: &Env<Limits>,
    repository: skein_forge::api::Repository,
    source: &[u8],
    except: Option<u64>,
) -> Option<u64> {
    for number in domain.forge.changes_for(repository, env.limits.forge.changes) {
        let row = domain.forge.change(number).expect("listed change");
        if Some(number) != except && row.writing_branch() == source && domain.forge.task_context(number).is_some() {
            return Some(number);
        }
    }
    None
}

/// One builder's authority before the change takes its slot and level
/// (temper/docs/design/domain/forge/change/opened.md, 3).
#[derive(Debug)]
pub struct ChangeOrigin {
    pub(super) authority: tasks::Authority,
    pub(super) tasks_left: u32,
    pub(super) source: Option<OpenedSource>,
}
impl ChangeOrigin {
    /// Terms of an ordinary delegation, with no draft source attached.
    #[must_use]
    pub const fn plain(authority: tasks::Authority, tasks_left: u32) -> Self {
        Self { authority, tasks_left, source: None }
    }
}

#[derive(Debug)]
pub(super) struct OpenedSource {
    pub(super) title: Box<[u8]>,
    pub(super) parameter: Box<[u8]>,
    pub(super) handed: Option<HandedSource>,
}
#[derive(Debug)]
pub(super) struct HandedSource {
    pub(super) holder: u64,
    pub(super) text: Box<[u8]>,
}

/// Why a change delegation could not be built.
#[derive(Debug)]
pub enum ChangeBuildRefused {
    Task(tasks::Refusal),
    Speed { model: u8, speed: skein_lib::Name<32> },
}

impl ChangeBuildRefused {
    pub(super) fn task_refusal(self) -> tasks::Refusal {
        match self {
            Self::Task(why) => why,
            Self::Speed { model, .. } => tasks::Refusal::Llm { model, why: tasks::LlmFault::Speed },
        }
    }
}

/// The tasks child has already found the failing model. Recover the named speed
/// for its refusal: the main and a sub-agent can name that model at different speeds.
pub(super) fn refused_speed(domain: &Domain, model: u8, choice: &tasks::LlmChoice) -> Option<skein_lib::Name<32>> {
    // Resolving a charter keeps this row's declared speed names and their order.
    let configured = domain.models.get(usize::from(model));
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

fn speed_refusal(domain: &Domain, model: u8, speed: &[u8]) -> Box<[u8]> {
    let configured = domain.models.get(usize::from(model));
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

fn model_words(words: &mut List<u8>, model: u8, configured: Option<&crate::Model>) {
    if let Some(configured) = configured
        && !configured.is_hole()
    {
        append(words, &configured.name);
    } else {
        append(words, b"model ");
        append(words, &decimal(u64::from(model)));
    }
}

/// Expand one change with its share of the call's remaining authority.
#[expect(clippy::too_many_arguments, reason = "the resolved branch and landing accompany the admitted change context")]
pub(super) fn chat_change(
    domain: &Domain,
    env: &Env<Limits>,
    origin: &ChangeOrigin,
    change: &crate::ChangeCall,
    repository: &forge::Repository,
    base: Box<[u8]>,
    branch: Option<Box<[u8]>>,
    spend: u64,
) -> Result<super::Delegate, ChangeBuildRefused> {
    let head = match branch {
        Some(branch) => ChangeHead::Held(branch),
        None => ChangeHead::Own,
    };
    build_change(domain, env, origin, change, repository, base, head, None, spend)
}

/// A goal's prepared landing delegate (temper/docs/design/domain/forge/goal-plan.md, 4).
#[expect(clippy::too_many_arguments, reason = "the resolved source and landing accompany the admitted change context")]
pub fn prepared_change(
    domain: &Domain,
    env: &Env<Limits>,
    origin: &ChangeOrigin,
    change: &crate::ChangeCall,
    repository: &forge::Repository,
    base: Box<[u8]>,
    source: Box<[u8]>,
    spend: u64,
) -> Result<super::Delegate, ChangeBuildRefused> {
    build_change(domain, env, origin, change, repository, base, ChangeHead::Prepared(source), None, spend)
}

enum ChangeHead {
    Own,
    Held(Box<[u8]>),
    Prepared(Box<[u8]>),
}

#[expect(clippy::too_many_arguments, reason = "the resolved branch and landing accompany the admitted change context")]
#[expect(clippy::too_many_lines, reason = "the change delegate keeps its authority and plan parameters together")]
fn build_change(
    domain: &Domain,
    env: &Env<Limits>,
    origin: &ChangeOrigin,
    change: &crate::ChangeCall,
    repository: &forge::Repository,
    base: Box<[u8]>,
    head: ChangeHead,
    way: Option<&[u8]>,
    spend: u64,
) -> Result<super::Delegate, ChangeBuildRefused> {
    let ChangeOrigin { authority: terms, tasks_left, source } = origin;
    let producer_charter = change.producer.unwrap_or(domain.forge.charters().change);
    let review_charter = domain.forge.charters().review;
    if domain.forge.charter_floor(producer_charter).is_none() || domain.forge.charter_floor(review_charter).is_none() {
        return Err(ChangeBuildRefused::Task(tasks::Refusal::Executor));
    }
    // The procedure takes a task and a level, and its producer another of each; with none at
    // all, the delegation's own admission names the missing authority.
    if *tasks_left == 1 {
        return Err(ChangeBuildRefused::Task(tasks::Refusal::Tree));
    }
    if terms.delegation.depth == 1 {
        return Err(ChangeBuildRefused::Task(tasks::Refusal::Depth));
    }
    if spend <= domain.forge.minimum_run_spend() {
        return Err(ChangeBuildRefused::Task(tasks::Refusal::Funding));
    }
    let mut authority = terms.clone();
    let (prepared, titled) = match &head {
        ChangeHead::Prepared(_) => (true, true),
        ChangeHead::Held(_) => (false, true),
        ChangeHead::Own => (false, false),
    };
    authority.grants =
        match change_grants(domain, env, repository, &authority.grants, false, source.is_some() || prepared) {
            Ok(grants) => grants,
            Err(why) => return Err(ChangeBuildRefused::Task(why)),
        };
    let mut kinds = List::with_capacity(6);
    kinds.push(tasks::AuthorityExecutor::Charter(producer_charter)).expect("producer kind");
    if producer_charter != review_charter {
        kinds.push(tasks::AuthorityExecutor::Charter(review_charter)).expect("review kind");
    }
    let questions = change_questions(domain, repository.project, change);
    let gates = configured_gates(domain, env, repository, &base, forge::Touched::UNKNOWN)
        .ok_or(ChangeBuildRefused::Task(tasks::Refusal::Spec))?;
    for gate in &gates {
        if gate.kind == forge_change::GateKind::Person && !kinds.as_slice().contains(&tasks::AuthorityExecutor::Role(1))
        {
            kinds.push(tasks::AuthorityExecutor::Role(1)).expect("one person gate role");
        }
    }
    // Opened changes also hold the person gate's role for covering approval rules.
    // A run's origin retains its existing gate expansion.
    if source.is_some()
        && opening_person_gate(domain, repository, &base)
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
    authority.delegation.tasks = change_task_limit(env).min(tasks_left.saturating_sub(1));
    authority.delegation.depth = 2.min(authority.delegation.depth.saturating_sub(1));
    authority.budget.spend = spend;
    authority.notes = tasks::Scopes(0);
    authority.note_resources = Box::new([]);
    let mut parameters = List::with_capacity(env.limits.tasks.parameters);
    for parameter in change_parameters(domain.config.forge_connector, repository.provider, base) {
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
        if !title.is_empty() && parameters.push(tasks::Parameter::Bytes { name: 10, value: title.into() }).is_err() {
            return Err(ChangeBuildRefused::Task(tasks::Refusal::Spec));
        }
    }
    if (change.producer.is_some() || change.llm != crate::ChangeLlm::default())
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
    Ok(super::Delegate {
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        deadline: tasks::Deadline::Named,
        executor: tasks::Executor::Procedure { connector: domain.config.forge_connector, code: CHANGE_CODE },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: change.words.clone(),
            parameters: parameters.into_boxed(),
            inputs: Box::new([]),
        },
        // Leave room for the pull's words and address as well as the merge id.
        contract: tasks::Contract::Change {
            connector: domain.config.forge_connector,
            kind: 1,
            words: env.limits.tasks.result_bytes,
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

fn add_change_options(
    parameters: &mut List<tasks::Parameter>,
    change: &crate::ChangeCall,
) -> Result<(), tasks::Refusal> {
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

fn opening_person_gate(domain: &Domain, repository: &forge::Repository, base: &[u8]) -> bool {
    for held in domain.forge.landing_rules(repository.project) {
        if !held.rule.approvals.is_empty() && forge::covers(&held.rule, repository, base, forge::Touched::UNKNOWN) {
            return true;
        }
    }
    false
}

/// jig owns both the descendant ledger and remaining spend; take a fresh snapshot.
fn change_authority_lack(domain: &Domain, task: u64) -> Option<forge_change::AuthorityHold> {
    use forge_change::{AuthorityHold, AuthorityLack};
    let context = domain.forge.task_context(task)?;
    let (lack, had) = if context.tasks_left == 0 {
        (AuthorityLack::Tasks, u64::from(context.authority.delegation.tasks))
    } else if context.authority.delegation.depth == 0 {
        (AuthorityLack::Depth, 0)
    } else {
        let available = context
            .numbers
            .budget
            .saturating_sub(context.numbers.spent)
            .saturating_sub(context.numbers.spent_below)
            .saturating_sub(context.numbers.reserved);
        if available > domain.forge.minimum_run_spend() {
            return None;
        }
        (AuthorityLack::Spend, available)
    };
    Some(AuthorityHold { recovery: change_recovery(domain, task)?, lack, had, released: false })
}

fn change_recovery(domain: &Domain, task: u64) -> Option<forge_change::AuthorityRecovery> {
    let row = domain.forge.task_context(task)?;
    Some(forge_change::AuthorityRecovery {
        task,
        spec: row.revisions.spec,
        hold: row.revisions.hold.checked_add(1)?,
        // made includes the change itself; that count admits one more descendant.
        tasks: u64::from(row.authority.delegation.tasks.saturating_sub(row.tasks_left)) + 1,
    })
}

fn change_spend(domain: &Domain, task: u64) -> Option<forge_change::DelegateSpend> {
    let context = domain.forge.task_context(task)?;
    let row = domain.forge.change(task)?;
    let left = context
        .numbers
        .budget
        .saturating_sub(context.numbers.spent)
        .saturating_sub(context.numbers.spent_below)
        .saturating_sub(context.numbers.reserved);
    Some(forge_change::DelegateSpend {
        recovery: change_recovery(domain, task)?,
        left,
        coding: domain.forge.charter_floor(row.producing_charter)?,
        review: domain.forge.charter_floor(row.review_charter)?,
    })
}

#[expect(clippy::too_many_lines, reason = "each change delegate keeps its executor, spec and contract together")]
fn change_delegate(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    kind: forge_change::Delegate,
    catch_up_head: Option<skein_forge::api::Commit>,
) -> Option<super::Delegate> {
    let row = domain.forge.change(task)?;
    let run = domain.forge.task_context(task)?;
    let context = delegation(run);
    if kind == forge_change::Delegate::Finish {
        let bound = domain.config.finish_kind?;
        let (hook, push) = match &row.copy_update {
            Some(update) => (update.hook, true),
            None => (true, false),
        };
        return Some(hook_delegate(
            forge::FINISH_KIND,
            forge::jobs::finish(bound.spec, bound.result, hook, push)?,
            bound.result,
            skein_lib::Duration::from_secs(u64::from(hook_timeout_max_seconds(domain, context.project))),
            close_authority(&context),
        ));
    }
    let mut authority =
        if kind == forge_change::Delegate::Close { close_authority(&context) } else { child_authority(&context)? };
    // domain/agent/agents.md: only producing, repairs and resolutions may ask.
    authority.tools.0 &= !domain.config.tool_families.settings;
    let asking = match kind {
        forge_change::Delegate::Produce
        | forge_change::Delegate::Repair(_)
        | forge_change::Delegate::Resolve { .. } => row.questions.route != forge_change::Route::None,
        forge_change::Delegate::Gate { .. }
        | forge_change::Delegate::Merge { .. }
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Finish => false,
    };
    if !asking {
        authority.tools.0 &= !domain.config.tool_families.message.0;
    }
    if let forge_change::Delegate::Merge { base, from } = kind {
        let bound = domain.config.merge_kind?;
        let repository = domain.forge.repository(row.repository)?;
        let head = from.or(catch_up_head)?;
        let fallback = domain.forge.merge_job(repository.project);
        return Some(hook_delegate(
            forge::MERGE_KIND,
            forge::jobs::merge(&repository.name, fallback, &head, &base, bound.spec)?,
            bound.result,
            skein_lib::Duration::from_secs(u64::from(hook_timeout_max_seconds(domain, repository.project))),
            authority,
        ));
    }
    if kind == forge_change::Delegate::Close {
        let bound = domain.config.close_kind?;
        let repository = domain.forge.repository(row.repository)?;
        let fallback = domain.forge.close_job(repository.project);
        return Some(hook_delegate(
            forge::CLOSE_KIND,
            forge::jobs::close(&repository.name, fallback, row.close.as_deref()?, bound.spec)?,
            bound.result,
            skein_lib::Duration::from_secs(u64::from(hook_timeout_max_seconds(domain, repository.project))),
            authority,
        ));
    }
    if let forge_change::Delegate::Head { .. } = kind {
        let bound = domain.config.head_kind?;
        return Some(hook_delegate(
            forge::HEAD_KIND,
            forge::jobs::head(row.goal?, &row.source_head?, &row.prepared_base?, bound.spec)?,
            bound.result,
            bound.deadline,
            authority,
        ));
    }
    let mut parameters = List::with_capacity(env.limits.tasks.parameters);
    parameters
        .push(tasks::Parameter::Resource {
            name: 1,
            connector: domain.config.forge_connector,
            resource: forge::tag(row.repository.forge, row.repository.repository),
        })
        .ok()?;
    let (base, branch) = if let forge_change::Delegate::Gate { .. } = kind
        && let forge_change::State::Judging { target, .. } = &row.change.state
    {
        (target.base.clone(), target.branch.clone())
    } else {
        let branch = match kind {
            forge_change::Delegate::Repair(_) | forge_change::Delegate::Resolve { .. } => row.writing_branch(),
            forge_change::Delegate::Produce
            | forge_change::Delegate::Gate { .. }
            | forge_change::Delegate::Merge { .. }
            | forge_change::Delegate::Close
            | forge_change::Delegate::Head { .. }
            | forge_change::Delegate::Finish => &row.branch,
        };
        (row.base.clone(), branch.into())
    };
    parameters.push(tasks::Parameter::Bytes { name: 2, value: base }).ok()?;
    parameters.push(tasks::Parameter::Bytes { name: 3, value: branch }).ok()?;
    let failure = match kind {
        forge_change::Delegate::Repair(why) => domain.forge.landing_failure(task, why),
        forge_change::Delegate::Produce
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Finish
        | forge_change::Delegate::Gate { .. }
        | forge_change::Delegate::Resolve { .. }
        | forge_change::Delegate::Merge { .. } => None,
    };
    let choices: Box<[tasks::Verdict]> = if let forge_change::Delegate::Repair(why) = kind
        && repair_flake(why, failure.as_ref())
    {
        Box::from([tasks::Verdict {
            code: forge::REPAIR_FLAKE,
            words: env.limits.tasks.result_bytes,
            followups: 0,
            fields: Box::new([]),
        }])
    } else if let forge_change::Delegate::Repair(why) = kind
        && repair_no_test(why, failure.as_ref())
    {
        Box::from([tasks::Verdict {
            code: forge::REPAIR_NO_TEST,
            words: env.limits.tasks.result_bytes,
            followups: 0,
            fields: Box::new([]),
        }])
    } else {
        Box::new([])
    };
    let change_contract = tasks::Contract::Change {
        connector: domain.config.forge_connector,
        kind: 2,
        words: env.limits.tasks.result_bytes,
        choices,
    };
    let (executor, contract, llm, charter_scope) = match kind {
        forge_change::Delegate::Merge { .. }
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Finish => {
            return None;
        }
        forge_change::Delegate::Produce | forge_change::Delegate::Repair(_) => (
            tasks::Executor::Agent { charter: row.producing_charter },
            change_contract,
            row.producing_llm.clone(),
            tasks::CharterScope::Project,
        ),
        forge_change::Delegate::Resolve { base } => {
            parameters.push(tasks::Parameter::Bytes { name: 6, value: commit_text(&base) }).ok()?;
            (
                tasks::Executor::Agent { charter: row.producing_charter },
                change_contract,
                row.producing_llm.clone(),
                tasks::CharterScope::Project,
            )
        }
        forge_change::Delegate::Gate { number, head } => {
            parameters.push(tasks::Parameter::Number { name: 7, value: number }).ok()?;
            parameters.push(tasks::Parameter::Bytes { name: 8, value: commit_text(&head) }).ok()?;
            let mut found = None;
            for gate in &row.change.gates {
                if gate.number == number {
                    found = Some(*gate);
                }
            }
            let gate = found?;
            gate_authority(domain, env, &mut authority, gate.kind)?;
            (
                gate_executor(row, gate.kind),
                tasks::Contract::Verdict {
                    choices: Box::new([
                        tasks::Verdict {
                            code: 1,
                            words: env.limits.tasks.result_bytes,
                            followups: 0,
                            fields: Box::new([]),
                        },
                        tasks::Verdict {
                            code: CHANGE_CODE,
                            words: env.limits.tasks.result_bytes,
                            followups: 0,
                            fields: Box::new([]),
                        },
                    ]),
                },
                match gate.kind {
                    forge_change::GateKind::Agent => review_llm(row, number).cloned(),
                    forge_change::GateKind::Check => row.producing_llm.clone(),
                    forge_change::GateKind::Follow => unreachable!("the forge dispatches a follow check"),
                    forge_change::GateKind::Person => None,
                },
                if gate.kind == forge_change::GateKind::Agent {
                    tasks::CharterScope::Deployment
                } else {
                    tasks::CharterScope::Project
                },
            )
        }
    };
    let (executor, charter_scope, charter) = match temper_engine_domain_ways::work::change::delegate(row, kind) {
        Some((executor, scope, reference)) => (executor, scope, reference),
        None => (executor, charter_scope, None),
    };
    let change = domain.forge.task_context(task)?;
    let words = delegate_words(
        row,
        kind,
        (change.revisions.spec, &change.spec.words),
        context_questions(domain, task, row),
        failure.as_ref(),
        (parameters.as_slice(), env.limits.tasks.spec_bytes),
        domain.forge.review_touched(row),
    )?;
    Some(super::Delegate {
        charter,
        recipe: None,
        recipes: None,
        charter_scope,
        deadline: tasks::Deadline::Named,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: people::Budget::Named,
        executor,
        spec: tasks::Spec { job: None, asks: false, words, parameters: parameters.into_boxed(), inputs: Box::new([]) },
        contract,
        authority,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        llm,
    })
}

fn hook_delegate(
    kind: u32,
    spec: Box<[u8]>,
    result: u32,
    deadline: skein_lib::Duration,
    authority: tasks::Authority,
) -> super::Delegate {
    super::Delegate {
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Job { kind },
        spec: tasks::Spec {
            job: Some(Box::new(tasks::JobSpec { bytes: spec, deadline })),
            asks: false,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Job { bytes: result },
        authority,
        deadline: tasks::Deadline::Named,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: people::Budget::Named,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        llm: None,
    }
}

/// The producer's brief: the change's words, then its scope, if the spec's
/// bound has room for both beside its branches; the words alone otherwise.
/// domain/agent/agents.md: a review holds only the run's existing reads.
fn gate_authority(
    domain: &Domain,
    env: &Env<Limits>,
    authority: &mut tasks::Authority,
    kind: forge_change::GateKind,
) -> Option<()> {
    if kind != forge_change::GateKind::Agent {
        return Some(());
    }
    authority.tools.0 &= domain.config.tool_families.read.0;
    let mut grants = List::with_capacity(env.limits.tasks.authority_grants);
    for grant in &authority.grants {
        if grant.connector == domain.config.forge_connector && forge::READ_KINDS.contains(&grant.kind) {
            grants.push(grant.clone()).ok()?;
        }
    }
    authority.grants = grants.into_boxed();
    Some(())
}

fn context_questions<'a>(domain: &'a Domain, task: u64, row: &'a forge::ChangeRow) -> &'a forge_change::Questions {
    if let Some((_, _, step)) = domain.forge.offered_step(task)
        && let Some(pending) = domain.forge_delegating.get(&(task, step))
        && let Some(relayed) = &pending.relayed
    {
        return &relayed.questions;
    }
    &row.questions
}

pub(super) fn task_refusal(refusal: ChangeBuildRefused) -> tasks::Refusal {
    refusal.task_refusal()
}

fn before_context(words: &[u8]) -> &[u8] {
    let end = skein_lib::bytes::find(words, CONTEXT_OPENING).unwrap_or(words.len());
    words.get(..end).expect("context starts within words")
}

/// Keep the decision's messages first, then fill its remaining room with inbox replies.
pub(super) fn append_change_replies(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    decision: ProcedureStep,
) -> ProcedureStep {
    relay::apply(domain, env, task, decision)
}

/// Admit one project-funded repair of a broken landing branch. The owner row
/// records its identity in the same root decision as the new task.
fn start_queue_repair(domain: &mut Domain, env: &Env<Limits>, task: u64) -> bool {
    let Some(row) = domain.forge.change(task) else { return false };
    if let Some((_, repair)) = domain.forge.queue_repair(row.repository, &row.base)
        && domain.forge.task_context(repair).is_some()
    {
        return true;
    }
    if domain.forge.queue_repairs(row.repository, &row.base) >= env.limits.forge.change_policy.repairs {
        return false;
    }
    let Some(repository) = domain.forge.repository(row.repository) else { return false };
    let ask = procedures::SeedAsk::Repair { project: repository.project };
    super::seeds::forge(domain, env, ask, SeedDraft::QueueRepair { owner: task })
}

fn queue_repair_seeded(domain: &mut Domain, env: &Env<Limits>, task: u64, seed: procedures::RepairSeed) -> bool {
    let row = domain.forge.change(task).expect("queue repair's owner");
    let project = seed.project;
    let repair = seed.number();
    let provider = row.repository;
    let base = row.base.clone();
    let [repository_parameter, base_parameter] = change_parameters(domain.config.forge_connector, provider, base);
    let spec = tasks::Spec {
        job: None,
        asks: false,
        words: Box::from(&b"Repair landing branch CI"[..]),
        parameters: Box::new([
            repository_parameter,
            base_parameter,
            // queue_before and queue_first put the base repair first themselves; priority need not claim it.
            tasks::Parameter::Number { name: 5, value: 0 },
            tasks::Parameter::Number { name: 9, value: 1 },
        ]),
        inputs: Box::new([]),
    };
    let executor = tasks::Executor::Procedure { connector: domain.config.forge_connector, code: CHANGE_CODE };
    let Ok(holdings) = task_holdings(domain, env, project, repair, repair, executor, &spec, None, false, &[]) else {
        return false;
    };
    domain.work.push(Work::Forge(forge::Event::QueueRepairStarted { owner: task, repair }));
    crate::route::forge_procedure(
        domain,
        procedures::Up::Repair(Box::new(procedures::Repair {
            seed,
            executor,
            spec,
            contract: tasks::Contract::Change {
                connector: domain.config.forge_connector,
                kind: 1,
                words: env.limits.tasks.result_bytes,
                choices: Box::new([]),
            },
            holdings,
        })),
    );
    true
}

fn change_landing_words(
    domain: &Domain,
    task: u64,
    merge: &skein_forge::api::Commit,
    pull: u64,
    bound: u32,
) -> Box<[u8]> {
    temper_engine_domain_translate::landing_result::words(
        &domain.forge,
        task,
        merge,
        pull,
        bound,
        change_cancelled(domain, task),
    )
}

#[cfg(test)]
fn change_verification_words(domain: &Domain, task: u64, merge: &skein_forge::api::Commit, bound: u32) -> Box<[u8]> {
    let row = domain.forge.change(task).expect("landed change");
    temper_engine_domain_translate::landing_result::verification_words(
        &domain.forge,
        row,
        merge,
        bound,
        change_cancelled(domain, task),
    )
}

fn change_cancelled(domain: &Domain, task: u64) -> bool {
    let Some(row) = domain.forge.task_context(task) else { return false };
    let ending = match &row.phase {
        tasks::Phase::Closing(closing) | tasks::Phase::Held { was: tasks::Was::Closing(closing), .. } => {
            &closing.ending
        }
        tasks::Phase::Ended(ending) => ending,
        tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Active(_), .. } => return false,
    };
    match ending {
        tasks::Ending::Cancelled { .. } => true,
        tasks::Ending::Done(_) | tasks::Ending::Failed { .. } => false,
    }
}

/// Explain a failed review in the same decision that holds its change.
fn review_failure_message(domain: &Domain, env: &Env<Limits>, task: u64) -> Option<Op> {
    let row = domain.forge.change(task)?;
    let context = domain.forge.task_context(task)?;
    let tasks::Party::Task(requester) = context.requester else { return None };
    let mut reason = None;
    for failure in &row.change.gate_failures {
        if failure.count < 2 {
            continue;
        }
        for remark in &row.gate_remarks {
            if remark.number == failure.number && Some(remark.head) == row.change.last_head {
                let mut words = List::with_capacity(env.limits.tasks.message_bytes);
                append(&mut words, b"Change held: review gate ");
                append(&mut words, &decimal(failure.number));
                append(&mut words, b" failed twice: ");
                append(&mut words, &remark.words);
                reason = Some(words.into_boxed());
                break;
            }
        }
        if reason.is_some() {
            break;
        }
    }
    Some(Op::Message { task: requester, kind: tasks::MessageKind::Words, words: reason? })
}

fn authority_hold_message(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    cause: forge_change::AuthorityHold,
) -> Option<Op> {
    let context = domain.forge.task_context(task)?;
    let tasks::Party::Task(target) = context.requester else { return None };
    let mut words = List::with_capacity(env.limits.tasks.message_bytes);
    append(&mut words, &forge_change::authority_words(cause));
    Some(Op::Message { task: target, kind: tasks::MessageKind::Words, words: words.into_boxed() })
}

fn producer_failure_words(domain: &Domain, task: u64) -> Option<(tasks::Hold, &[u8])> {
    let row = domain.forge.change(task)?;
    let forge_change::State::Held { was, .. } = &row.change.state else { return None };
    let (category, producing) = match was.as_ref() {
        forge_change::State::Producing { .. } => (tasks::Hold::EffectFailed, true),
        forge_change::State::Gating { .. } | forge_change::State::Judging { .. } => (tasks::Hold::EffectFailed, false),
        forge_change::State::Repairing { .. }
        | forge_change::State::WaitingProducer { .. }
        | forge_change::State::Resolving { .. } => (tasks::Hold::Procedure, false),
        forge_change::State::Taking { .. }
            if let Some(forge::ChangeSource { finish: Some(_), .. }) = &row.opened_source =>
        {
            (tasks::Hold::EffectFailed, false)
        }
        forge_change::State::Taking { .. }
        | forge_change::State::Opening { .. }
        | forge_change::State::Recreating { .. }
        | forge_change::State::Reopening { .. }
        | forge_change::State::Checking { .. }
        | forge_change::State::Ready { .. }
        | forge_change::State::Preparing { .. }
        | forge_change::State::CancellingGates { .. }
        | forge_change::State::Queued { .. }
        | forge_change::State::First { .. }
        | forge_change::State::Updating { .. }
        | forge_change::State::Landing { .. }
        | forge_change::State::Landed { .. }
        | forge_change::State::NoChange { .. }
        | forge_change::State::Ended
        | forge_change::State::WaitingCopy { .. }
        | forge_change::State::Held { .. }
        | forge_change::State::Red { .. }
        | forge_change::State::Cleared { .. }
        | forge_change::State::Uncleared { .. } => return None,
    };
    let words = match &row.producer_failure {
        Some(words) if !words.is_empty() => words,
        Some(_) | None if producing && row.delegate_status == forge_change::Status::Failed => {
            b"producer failed for good without an account".as_slice()
        }
        Some(_) | None => return None,
    };
    Some((category, words))
}

fn task_hold_kind(why: forge_change::Cause) -> tasks::Hold {
    match why {
        forge_change::Cause::BranchMoved
        | forge_change::Cause::BranchMissing
        | forge_change::Cause::Retargeted
        | forge_change::Cause::PullClosed => tasks::Hold::Drift,
        forge_change::Cause::Authority(cause) => match cause.lack {
            forge_change::AuthorityLack::Tasks | forge_change::AuthorityLack::Depth => tasks::Hold::Procedure,
            forge_change::AuthorityLack::Spend => tasks::Hold::Budget,
        },
        forge_change::Cause::Stalled => tasks::Hold::Stalled,
        forge_change::Cause::Runner
        | forge_change::Cause::RedStands
        | forge_change::Cause::Copy { .. }
        | forge_change::Cause::Repairs
        | forge_change::Cause::Resolutions
        | forge_change::Cause::Updates
        | forge_change::Cause::Questions => tasks::Hold::Procedure,
        forge_change::Cause::Failed
        | forge_change::Cause::Rejected
        | forge_change::Cause::CloseRefused
        | forge_change::Cause::GoalBase => tasks::Hold::EffectFailed,
    }
}

fn change_hold_step(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    why: forge_change::Cause,
    evidence: Option<&forge::ChangeEvidence>,
) -> ProcedureStep {
    let retained = retained_change_account(domain, task, why);
    // The hold keeps the delegate's account; its inbox notice has its own bound.
    if (why == forge_change::Cause::Failed || why == forge_change::Cause::CloseRefused)
        && let Some((category, words)) = producer_failure_words(domain, task)
    {
        return holds::decision_as(domain, env, task, category, Box::from(retained.unwrap_or(words)));
    }
    let check_hold = match domain.forge.change(task) {
        Some(forge::ChangeRow { follow_check: Some(check), .. }) => check.held.as_deref(),
        Some(_) | None => None,
    };
    let account = if let Some(words) = retained {
        Some(Box::from(words))
    } else if why == forge_change::Cause::Repairs
        && let Some(row) = domain.forge.change(task)
    {
        let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
        append(&mut words, b"its repairs are spent: ");
        append(&mut words, &decimal(u64::from(row.change.repairs)));
        append(&mut words, b" of ");
        append(&mut words, &decimal(u64::from(env.limits.forge.change_policy.repairs)));
        append(&mut words, b" taken");
        Some(words.into_boxed())
    } else if why == forge_change::Cause::Failed
        && let Some(words) = check_hold
    {
        Some(Box::from(words))
    } else if why == forge_change::Cause::Questions {
        let questions = match domain.forge.change(task) {
            Some(row) => Some(&row.questions),
            None => None,
        };
        Some(holds::questions_account(questions, env.limits.forge.change_policy.questions))
    } else if let forge_change::Cause::Authority(cause) = why {
        Some(forge_change::authority_account(cause))
    } else {
        holds::change_account(&domain.forge, &env.limits.forge, task, why, evidence)
    };
    let message = if let forge_change::Cause::Authority(cause) = why {
        authority_hold_message(domain, env, task, cause)
    } else if why == forge_change::Cause::Failed {
        review_failure_message(domain, env, task)
    } else {
        None
    };
    let change_hold = why;
    let updates = why == forge_change::Cause::Updates;
    let why = task_hold_kind(why);
    let effect = if (updates || why == tasks::Hold::EffectFailed)
        && let Some(row) = domain.forge.change(task)
        && (updates || row.effect == forge_change::EffectResult::Failed)
        && let Some(effect) = &row.effect_account
        && !effect.words.is_empty()
    {
        Some(effect)
    } else {
        None
    };
    let (entry, words) = if let Some(words) = account
        && !words.is_empty()
    {
        let entry = if let (Some(saved), Some(effect)) = (retained, effect)
            && saved == effect.words.as_ref()
        {
            Some(effect.entry)
        } else {
            None
        };
        (entry, words)
    } else if let Some(effect) = effect {
        (Some(effect.entry), effect.words.clone())
    } else if let Some(Op::Message { words, .. }) = &message
        && !words.is_empty()
    {
        (None, words.clone())
    } else {
        (None, holds::change_fallback(&domain.forge, &env.limits.forge, task, change_hold))
    };
    let end = StepEnd::HoldFrom { why, source: Box::new(holds::source(domain, entry, words)) };
    let mut decision = ProcedureStep::new(end);
    if let Some(message) = message {
        decision.ops = Box::new([message]);
    }
    decision
}

// Recovery commands name the task's live hold revision, not the revision
// current when the change's account was saved.
fn hold_change_decision(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    cause: forge_change::Cause,
    evidence: Option<&forge::ChangeEvidence>,
) -> ProcedureStep {
    let mut decision = compose_hold_account(domain, env, task, cause, evidence, None, false);
    let words = hold_account_words(&mut decision);
    *words = change_hold_recovery(domain, task, cause, words);
    decision
}

fn retained_change_account(domain: &Domain, task: u64, cause: forge_change::Cause) -> Option<&[u8]> {
    let row = domain.forge.change(task)?;
    if let forge_change::State::Held { hold, .. } = &row.change.state
        && hold.cause == cause
        && !hold.words.is_empty()
    {
        return Some(&hold.words);
    }
    None
}

fn change_hold_recovery(domain: &Domain, task: u64, cause: forge_change::Cause, account: &[u8]) -> Box<[u8]> {
    let revision =
        if let Some(row) = domain.forge.task_context(task) { row.revisions.hold.saturating_add(1) } else { 1 };
    if let forge_change::Cause::Authority(cause) = cause {
        return forge_change::authority_recovery(cause, revision, account);
    }
    // Forge drift and the generic fallback offer the revision-addressed release
    // and cancellation commands. Dedicated accounts retain their own way out.
    if cause.kind() == forge_change::Kind::Forge || account.starts_with(holds::change_fallback_reason(cause)) {
        let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
        append(&mut words, account);
        forge::hold_words::append_recovery(task, revision, &mut words);
        return words.into_boxed();
    }
    Box::from(account)
}

// Choose and bound the account once at the root, including on the first
// save of a replay. A retained account no longer depends on current facts.
fn compose_hold_account(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    cause: forge_change::Cause,
    evidence: Option<&forge::ChangeEvidence>,
    replay: Option<(forge_change::Replay, &[u8])>,
    relay_refused: bool,
) -> ProcedureStep {
    let mut step = if relay_refused
        && let Some(row) = domain.forge.change(task)
        && let Some(words) = &row.producer_failure
    {
        holds::decision_as(domain, env, task, tasks::Hold::EffectFailed, words.clone())
    } else {
        change_hold_step(domain, env, task, cause, evidence)
    };
    if retained_change_account(domain, task, cause).is_none() {
        let words = hold_account_words(&mut step);
        *words = match replay {
            Some((replay, prior)) => holds::replay_judgement(replay, words, prior),
            None => forge::text::fit(words, skein_lib::usize_of(tasks::HOLD_ACCOUNT_BYTES), b"..."),
        };
    }
    step
}

fn into_hold_account_words(step: ProcedureStep) -> Box<[u8]> {
    let StepEnd::HoldFrom { source, .. } = step.end else { unreachable!("change hold has an account") };
    let tasks::HoldSource::Account { words, .. } = *source else { unreachable!("change hold has words") };
    words
}

fn hold_account_words(step: &mut ProcedureStep) -> &mut Box<[u8]> {
    let StepEnd::HoldFrom { source, .. } = &mut step.end else { unreachable!("change hold has an account") };
    let tasks::HoldSource::Account { words, .. } = source.as_mut() else { unreachable!("change hold has words") };
    words
}

// A hold's save comes before its procedure decision; both reach the same root
// decision. Borrow that decision's ephemeral read evidence before saving.
fn fill_hold_account(
    domain: &mut Domain,
    env: &Env<Limits>,
    hot: &mut forge::ChangeHot,
    pending: &Queue<forge::Request>,
) {
    let forge_change::State::Held { hold, .. } = &mut hot.change.state else { return };
    if !hold.words.is_empty() {
        return;
    }
    let task = hot.task;
    if let Some(row) = domain.forge.change(task)
        && let forge_change::State::Held { hold: current, .. } = &row.change.state
        && current.cause == hold.cause
        && current.since == hold.since
        && current.judged == hold.judged
        && !current.words.is_empty()
    {
        hold.words.clone_from(&current.words);
        return;
    }
    let mut read = None;
    let mut replaying = None;
    let mut relay_refused = false;
    for request in pending {
        if let forge::Request::ChangeDecision {
            task: owner,
            decision: forge_change::Decision::Hold(cause),
            evidence,
            ..
        } = request
            && *owner == task
            && *cause == hold.cause
        {
            read = evidence.as_ref();
            break;
        }
        if let forge::Request::ReplayJudgement { task: owner, replay, prior_rejection } = request
            && *owner == task
            && hold.cause == replay.cause()
        {
            replaying = Some((*replay, prior_rejection.as_ref()));
            break;
        }
        if let forge::Request::RelayRefusal { task: owner } = request
            && *owner == task
            && hold.cause == forge_change::Cause::Failed
        {
            relay_refused = true;
            break;
        }
    }
    let step = compose_hold_account(domain, env, task, hold.cause, read, replaying, relay_refused);
    hold.words = into_hold_account_words(step);
    domain.forge.keep_accounted_hold(task, hold);
}

fn save_restored_hold(domain: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<forge::Request>) {
    let Some(cause) = change_rehold(domain, task) else { return };
    let Some(row) = domain.forge.change(task) else { return };
    let forge_change::State::Held { hold, .. } = &row.change.state else { return };
    if hold.words.is_empty() {
        let mut hold = hold.clone();
        let step = compose_hold_account(domain, env, task, cause, None, None, false);
        hold.words = into_hold_account_words(step);
        domain.forge.keep_accounted_hold(task, &hold);
        domain.forge.save_hold_words(task, out);
    }
}

fn cancel_change_gates(domain: &Domain, task: u64, head: [u8; 32]) -> ProcedureStep {
    let child = match domain.forge.change(task) {
        Some(row) => match row.delegate {
            Some((child, forge_change::Delegate::Gate { head: live, .. })) if live == head => Some(child),
            Some(_) | None => None,
        },
        None => None,
    };
    let cancels: Box<[Op]> = match child {
        Some(child) => {
            let mut reason = List::with_capacity(96);
            append(&mut reason, b"CI failed at head ");
            append(&mut reason, &commit_text(&head));
            Box::new([Op::Cancel { task: child, reason: reason.into_boxed(), grace: None }])
        }
        None => Box::new([]),
    };
    ProcedureStep { ops: cancels, ..ProcedureStep::new(StepEnd::Wait) }
}

fn cancel_change_repair(domain: &Domain, task: u64, head: [u8; 32]) -> ProcedureStep {
    let child = match domain.forge.change(task) {
        Some(row) => match row.delegate {
            Some((child, forge_change::Delegate::Repair(_))) if change_has_delegate(domain, task, child) => Some(child),
            Some((
                _,
                forge_change::Delegate::Produce
                | forge_change::Delegate::Close
                | forge_change::Delegate::Head { .. }
                | forge_change::Delegate::Finish
                | forge_change::Delegate::Repair(_)
                | forge_change::Delegate::Resolve { .. }
                | forge_change::Delegate::Gate { .. }
                | forge_change::Delegate::Merge { .. },
            ))
            | None => None,
        },
        None => None,
    };
    let cancels: Box<[Op]> = match child {
        Some(child) => {
            let mut reason = List::with_capacity(96);
            append(&mut reason, b"CI passed at head ");
            append(&mut reason, &commit_text(&head));
            Box::new([Op::Cancel { task: child, reason: reason.into_boxed(), grace: None }])
        }
        None => Box::new([]),
    };
    ProcedureStep { ops: cancels, ..ProcedureStep::new(StepEnd::Wait) }
}

fn cancel_moved_change_delegate(domain: &Domain, task: u64, head: [u8; 32]) -> ProcedureStep {
    let child = match domain.forge.change(task) {
        Some(row) => match row.delegate {
            Some((child, forge_change::Delegate::Resolve { .. } | forge_change::Delegate::Repair(_)))
                if change_has_delegate(domain, task, child) =>
            {
                Some(child)
            }
            Some((
                _,
                forge_change::Delegate::Produce
                | forge_change::Delegate::Close
                | forge_change::Delegate::Head { .. }
                | forge_change::Delegate::Finish
                | forge_change::Delegate::Repair(_)
                | forge_change::Delegate::Resolve { .. }
                | forge_change::Delegate::Gate { .. }
                | forge_change::Delegate::Merge { .. },
            ))
            | None => None,
        },
        None => None,
    };
    let cancels: Box<[Op]> = match child {
        Some(child) => {
            let mut reason = List::with_capacity(96);
            append(&mut reason, b"the change's head moved to ");
            append(&mut reason, &commit_text(&head));
            Box::new([Op::Cancel { task: child, reason: reason.into_boxed(), grace: None }])
        }
        None => Box::new([]),
    };
    ProcedureStep { ops: cancels, ..ProcedureStep::new(StepEnd::Wait) }
}

fn change_result_bound(domain: &Domain, task: u64) -> u32 {
    match domain.forge.task_context(task) {
        Some(row) => match row.contract {
            tasks::Contract::Change { words, .. } => words.saturating_sub(
                u32::try_from(crate::link::CHANGE_RESULT_ENVELOPE_BYTES).expect("result envelope fits u32"),
            ),
            tasks::Contract::Job { .. }
            | tasks::Contract::Approval { .. }
            | tasks::Contract::Report { .. }
            | tasks::Contract::Verdict { .. } => 0,
        },
        None => 0,
    }
}

fn ready_change(domain: &mut Domain, _env: &Env<Limits>, task: u64) -> bool {
    let row = domain.forge.change(task).expect("ready change");
    let again = row.change.way == forge_change::Way::Queue;
    landing_route::wake_member(domain, task);
    again
}

fn wait_change_decision(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    until: Option<skein_lib::Wall>,
) -> ProcedureStep {
    let row = domain.forge.change(task).expect("waiting change");
    if until.is_none()
        && row.change.state == (forge_change::State::Producing { requested: false })
        && closer_waiting(domain, task)
    {
        // The closer wakes it when its work ends without landing.
        return ProcedureStep::new(StepEnd::Wait);
    }
    if row.change.way == forge_change::Way::Turn
        && let forge_change::State::Ready { .. } = row.change.state
    {
        // Forming is judged once this decision's queued work has settled.
    } else {
        domain.forge.wait_change(&super::environment_forge(env), task, until);
    }
    ProcedureStep::new(StepEnd::Wait)
}

// A completed change cancels its live delegates, then waits for their terminals
// before offering its result; their terminals wake the waiting procedure.
#[expect(clippy::manual_find, reason = "scan the offered delegates without callbacks")]
fn delegate_context(context: &tasks::RunContext, task: u64) -> Option<&tasks::DelegateState> {
    for delegate in &context.delegates {
        if delegate.task == task {
            return Some(delegate);
        }
    }
    None
}

fn change_has_delegate(domain: &Domain, task: u64, child: u64) -> bool {
    let Some(context) = domain.forge.procedure_context(task) else { return false };
    let Some(delegate) = delegate_context(context, child) else { return false };
    match &delegate.phase {
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } | tasks::Phase::Closing(_) => true,
        tasks::Phase::Ended(_) => false,
    }
}

fn change_has_live_delegates(domain: &Domain, task: u64) -> bool {
    match domain.forge.task_context(task) {
        Some(row) => !row.delegates.is_empty(),
        None => false,
    }
}

fn cancel_completed_change(domain: &Domain, env: &Env<Limits>, task: u64, reason: &[u8]) -> ProcedureStep {
    let mut cancels = List::with_capacity(env.limits.tasks.delegates);
    if let Some(row) = domain.forge.task_context(task) {
        for delegate in &row.delegates {
            if !change_cancelled(domain, delegate.task) {
                cancels
                    .push(Op::Cancel { task: delegate.task, reason: reason.into(), grace: None })
                    .expect("live delegates bound the completed change's cancels");
            }
        }
    }
    ProcedureStep { ops: cancels.into_boxed(), ..ProcedureStep::new(StepEnd::Wait) }
}

// The deployment cancels the procedure through its task control path
// (temper/docs/design/domain/forge/adoption-connection.md, 1).
fn cancel_change(domain: &mut Domain, task: u64) {
    let Some(row) = domain.forge.task_context(task) else { return };
    crate::route::forge_procedure(
        domain,
        procedures::Up::Control {
            reply: super::internal(u64::MAX),
            by: tasks::Party::Deployment { project: row.project },
            control: procedures::Control::Cancel(tasks::Cancel {
                task,
                reason: Box::new([]),
                grace: None,
                message: None,
            }),
        },
    );
}

// The deployment records the vanished CI cause through the task's release path (domain/forge/change/repairs.md).
fn end_change_hold(domain: &mut Domain, task: u64) {
    let Some(row) = domain.forge.task_context(task) else { return };
    if task_hold(domain.config.forge_connector, &row.phase, row.placed, row.revisions.hold)
        != Some(forge::TaskHold::Change { revision: row.revisions.hold })
    {
        return;
    }
    crate::route::forge_procedure(
        domain,
        procedures::Up::Control {
            reply: super::internal(u64::MAX),
            by: tasks::Party::Deployment { project: row.project },
            control: procedures::Control::Release(procedures::Release {
                task,
                revision: None,
                again: None,
                message: None,
            }),
        },
    );
}

fn landed_change(domain: &Domain, task: u64, merge: &[u8; 32], pull: u64, bound: u32) -> tasks::TaskResult {
    tasks::TaskResult::Change {
        connector: domain.config.forge_connector,
        kind: 1,
        resource: pull,
        title: tasks::ChangeTitle::new(forge::text::fit(
            &domain.forge.change(task).expect("landed change").title,
            usize::try_from(bound).expect("result bound"),
            "…".as_bytes(),
        )),
        words: change_landing_words(domain, task, merge, pull, bound),
    }
}

fn finish_change_step(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    merge: &skein_forge::api::Commit,
) -> ProcedureStep {
    let pull = match domain.forge.change(task) {
        Some(row) => row.pull,
        None => None,
    };
    let Some(pull) = pull else {
        return holds::decision(
            domain,
            env,
            task,
            Box::from(&b"landed change has no retained pull request identity"[..]),
        );
    };
    ProcedureStep::new(StepEnd::Result(landed_change(domain, task, merge, pull, change_result_bound(domain, task))))
}

fn delegate_change_step(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    step: u64,
    connector: u16,
    code: u32,
    offer: &(forge_change::Delegate, Option<forge_change::CloseAt>, Option<skein_forge::api::Commit>),
) {
    let (kind, close_at, catch_up_head) = *offer;
    let kept = (kind, close_at);
    if relay::continuing_asker(domain, task, kind) {
        let decision = append_change_replies(domain, env, task, ProcedureStep::new(StepEnd::Wait));
        domain.work.push(super::procedure_step(connector, task, step, code, decision));
        return;
    }
    let mut decision = append_change_replies(domain, env, task, ProcedureStep::new(StepEnd::Wait));
    if let StepEnd::Hold(_) | StepEnd::HoldFrom { .. } = &decision.end {
        domain.work.push(super::procedure_step(connector, task, step, code, decision));
        return;
    }
    let Some(delegate) = change_delegate(domain, env, task, kind, catch_up_head) else {
        domain.work.push(Work::Forge(forge::Event::DelegateAdmissionRefused { task, kind }));
        let held = holds::decision(
            domain,
            env,
            task,
            Box::from(&b"change delegate cannot be described within its authority"[..]),
        );
        // The hold's account takes message room first, as for any held step.
        // Replan the uncommitted relay with that account rather than dropping it.
        if let Some(pending) = domain.forge_delegating.get_mut(&(task, step)) {
            pending.relayed = None;
            pending.passing = None;
        }
        let decision = append_change_replies(domain, env, task, held);
        domain.work.push(super::procedure_step(connector, task, step, code, decision));
        return;
    };
    if let Some(pending) = domain.forge_delegating.get_mut(&(task, step)) {
        pending.delegate = Some(kept);
    } else {
        domain
            .forge_delegating
            .insert(
                (task, step),
                ChangeStep { delegate: Some(kept), relayed: None, refusal: None, released: false, passing: None },
            )
            .expect("one forge procedure delegate");
    }
    append_ops(&mut decision, Box::new([create(delegate)]));
    decision.started_from = producer_started_from(domain, env, task, kind);
    domain.work.push(super::procedure_step(connector, task, step, code, decision));
}

fn producer_started_from(domain: &Domain, env: &Env<Limits>, task: u64, kind: forge_change::Delegate) -> Box<[u64]> {
    if kind != forge_change::Delegate::Produce {
        return Box::new([]);
    }
    let Some(row) = domain.forge.change(task) else { return Box::new([]) };
    if row.follows.is_some() {
        return Box::new([]);
    }
    let forge_change::Early::Started(heads) = &row.change.early else { return Box::new([]) };
    let mut marks = List::with_capacity(env.limits.tasks.dependencies);
    for head in heads {
        marks.push(head.task).expect("bounded dependency heads");
    }
    marks.into_boxed()
}

fn cancel_change_producer(domain: &Domain, task: u64) -> ProcedureStep {
    let Some(row) = domain.forge.change(task) else { return ProcedureStep::new(StepEnd::Wait) };
    let Some((child, forge_change::Delegate::Produce)) = row.delegate else { return ProcedureStep::new(StepEnd::Wait) };
    let Some(head) = domain.forge.start_conflict(task) else { return ProcedureStep::new(StepEnd::Wait) };
    let mut reason = List::with_capacity(64);
    append(&mut reason, b"its early start conflicts with ");
    for byte in &head[..4] {
        append(&mut reason, &forge::hex(*byte));
    }
    ProcedureStep {
        ops: Box::new([Op::Cancel { task: child, reason: reason.into_boxed(), grace: None }]),
        ..ProcedureStep::new(StepEnd::Wait)
    }
}

/// A pushed dependency or one going on from kept can enable a waiting producer
/// (domain/forge/change/questions.md, 1). Jig owns the live pending dependency list.
fn wake_procedure(domain: &mut Domain, task: u64) {
    super::forge_up(domain, Up::Procedures(procedures::Up::Wake { task }));
}

fn step_dependents(domain: &mut Domain, env: &Env<Limits>, dependency: u64) {
    let Some(upstream) = domain.forge.change(dependency) else { return };
    let Some(repository) = domain.forge.repository(upstream.repository) else { return };
    let repositories = domain.forge.writable_repositories(repository.project);
    // Walk owned names so each inline answer can route through the whole root.
    let mut providers = List::with_capacity(u32::try_from(repositories.len()).expect("bounded repositories"));
    for repository in repositories {
        providers.push(repository.provider).expect("one name per writable repository");
    }
    for provider in providers.into_boxed() {
        for task in domain.forge.changes_for(provider, env.limits.forge.changes) {
            let Some(change) = domain.forge.change(task) else { continue };
            if change.delegate.is_none()
                && change.change.state == (forge_change::State::Producing { requested: false })
                && let Some(row) = domain.forge.task_context(task)
                && row.pending.contains(&dependency)
                && let tasks::Phase::Active(_) = row.phase
            {
                if !domain.engine_settling && domain.forge.offered_step(task).is_some() {
                    // An idle-only wake cannot refresh a step already reading its facts.
                    let repository = change.repository;
                    let base = change.base.clone();
                    if !entry_numbers::reserve(
                        domain,
                        env,
                        entry_numbers::Candidate::Change {
                            task,
                            repository,
                            base,
                            mode: entry_numbers::Change::Refresh,
                        },
                    ) {
                        return;
                    }
                } else {
                    domain.work.push(Work::Connector(
                        Connector(domain.config.forge_connector),
                        Up::Procedures(procedures::Up::Wake { task }),
                    ));
                }
            }
        }
    }
}

// Every hold reaches its task, including a later wake or restore (change/repairs.md).
fn change_rehold(domain: &Domain, task: u64) -> Option<forge_change::Cause> {
    let task_row = domain.forge.task_context(task)?;
    if delegate_record::is_release(domain, task) {
        return None;
    }
    match task_row.phase {
        tasks::Phase::Held { .. } | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => return None,
        tasks::Phase::Waiting | tasks::Phase::Active(_) => {}
    }
    let row = domain.forge.change(task)?;
    if row.change.released.is_some() {
        return None;
    }
    let forge_change::State::Held { hold: forge_change::Hold { cause: why, .. }, .. } = row.change.state else {
        return None;
    };
    Some(why)
}

fn change_decision(domain: &mut Domain, env: &Env<Limits>, task: u64, choice: forge_change::Decision) {
    change_decision_from_read(domain, env, task, choice, None, None, None);
}

fn change_decision_from_read(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    mut choice: forge_change::Decision,
    evidence: Option<&forge::ChangeEvidence>,
    close_at: Option<forge_change::CloseAt>,
    close_refusal: Option<&[u8]>,
) {
    if choice == forge_change::Decision::None
        && let Some(why) = change_rehold(domain, task)
    {
        choice = forge_change::Decision::Hold(why);
    }
    let cancel_close =
        if let forge_change::Decision::Hold(forge_change::Cause::Failed | forge_change::Cause::CloseRefused) = choice {
            close::retire_on_hold(domain, task)
        } else {
            None
        };
    let (connector, code, step) = match domain.forge.offered_step(task) {
        Some(due) if due.0 == domain.config.forge_connector && due.1 == CHANGE_CODE => due,
        Some(_) | None => {
            if let forge_change::Decision::Hold(why) = choice {
                // The row's hold reaches its task even after another step has parked it.
                let end = hold_change_decision(domain, env, task, why, evidence).end;
                super::forge_up(domain, Up::Resources(change_hold(task, &end)));
                if let Some(cancel) = cancel_close {
                    close::cancel(domain, task, cancel);
                }
            } else if let forge_change::Decision::Delegate(kind) = choice {
                domain.work.push(Work::Forge(forge::Event::DelegateAdmissionRefused { task, kind }));
            }
            return;
        }
    };
    domain.forge.offered_change(task);
    let mut again = false;
    let mut decision = match choice {
        forge_change::Decision::Failed => {
            let row = domain.forge.change(task).expect("failed taking row");
            let Some(forge::Ending::Failed { line }) = &row.ending else { unreachable!("taking retains its failure") };
            ProcedureStep::new(StepEnd::Result(tasks::TaskResult::Failure { reason: line.clone() }))
        }
        forge_change::Decision::Finish { .. } if change_has_live_delegates(domain, task) => {
            domain.forge.wait_change(&super::environment_forge(env), task, None);
            cancel_completed_change(domain, env, task, b"its change landed")
        }
        forge_change::Decision::Finish { merge } => finish_change_step(domain, env, task, &merge),
        forge_change::Decision::NoChange if change_has_live_delegates(domain, task) => {
            domain.forge.wait_change(&super::environment_forge(env), task, None);
            cancel_completed_change(domain, env, task, b"its change ended")
        }
        forge_change::Decision::NoChange => {
            let row = domain.forge.change(task).expect("completed no-change row");
            let forge_change::State::NoChange { words } = &row.change.state else {
                unreachable!("no-change decision retains its explanation")
            };
            ProcedureStep::new(StepEnd::Result(tasks::TaskResult::NoChange { words: words.clone() }))
        }
        forge_change::Decision::Hold(why) => hold_change_decision(domain, env, task, why, evidence),
        forge_change::Decision::ReplayJudgement(_) => unreachable!("the forge carries the account evidence separately"),
        forge_change::Decision::CancelGates { head } => cancel_change_gates(domain, task, head),
        forge_change::Decision::CancelRepair { head } => cancel_change_repair(domain, task, head),
        forge_change::Decision::CancelMovedDelegate { head } => cancel_moved_change_delegate(domain, task, head),
        forge_change::Decision::RepairEnded { .. } => {
            unreachable!("the forge top consumes internal step progress")
        }
        forge_change::Decision::Ready => {
            again = ready_change(domain, env, task);
            ProcedureStep::new(StepEnd::Wait)
        }
        forge_change::Decision::QueueRepair => {
            if start_queue_repair(domain, env, task) {
                domain.forge.wait_change(&super::environment_forge(env), task, None);
                ProcedureStep::new(StepEnd::Wait)
            } else {
                holds::decision(domain, env, task, Box::from(&b"landing branch repair cannot be admitted"[..]))
            }
        }
        forge_change::Decision::Wait { until } => wait_change_decision(domain, env, task, until),
        forge_change::Decision::Cancel => unreachable!("cancel is routed before procedure admission"),
        forge_change::Decision::EndHold => unreachable!("ending a CI hold is routed before procedure admission"),
        forge_change::Decision::CancelProducer => cancel_change_producer(domain, task),
        forge_change::Decision::None | forge_change::Decision::Effect(_) => ProcedureStep::new(StepEnd::Wait),
        forge_change::Decision::Delegate(kind) => {
            let catch_up_head = if let Some(read) = evidence { Some(read.base_tip) } else { None };
            delegate_change_step(domain, env, task, step, connector, code, &(kind, close_at, catch_up_head));
            return;
        }
    };
    let hold = if let forge_change::Decision::Hold(_) = choice { Some(change_hold(task, &decision.end)) } else { None };
    if let Some(words) = close_refusal
        && let Some(Op::Message { words: message, .. }) = decision.ops.first_mut()
    {
        *message = forge::text::fit(words, skein_lib::usize_of(env.limits.tasks.message_bytes), b"...");
    }
    let mut decision = append_change_replies(domain, env, task, decision);
    if let Some(cancel) = cancel_close {
        append_ops(&mut decision, Box::new([cancel]));
    }
    domain.work.push(super::procedure_step(connector, task, step, code, decision));
    // The Words copy goes first if admitted. A refused or stale step cannot lose
    // the hold; jig ignores an identical hold already admitted by that step.
    if let Some(hold) = hold {
        super::forge_up(domain, Up::Resources(hold));
    }
    // A merge's wake can be coalesced while this change's preceding read is
    // still due. Retry its landed progress after the cached read can expire.
    if again {
        super::forge_up(domain, Up::Procedures(procedures::Up::Wake { task }));
    } else if domain.forge.landing_step_due(task) {
        domain.forge.wait_change(&super::environment_forge(env), task, None);
    }
}

fn change_hold(task: u64, end: &StepEnd) -> resources::Up {
    let (why, source) = match end {
        StepEnd::Hold(why) => (*why, None),
        StepEnd::HoldFrom { why, source } => (*why, Some(source.clone())),
        StepEnd::Result(_) | StepEnd::Wait => unreachable!("a change hold decides a task hold"),
    };
    resources::Up::Hold { fence: None, task, why, source }
}

pub(crate) fn outputs(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    out: &mut Queue<forge::Request>,
) {
    outputs_judging(domain, env, decision, out, None);
}

struct ClaimJudgement {
    task: u64,
    taken: bool,
}

#[expect(clippy::too_many_lines, reason = "one exhaustive connector output translation")]
fn outputs_judging(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    out: &mut Queue<forge::Request>,
    mut claim: Option<&mut ClaimJudgement>,
) {
    while let Some(request) = out.pop() {
        if let forge::Request::ChangeDecision { task, .. }
        | forge::Request::ReplayJudgement { task, .. }
        | forge::Request::ChangeRelayStalled { task } = &request
        {
            domain.forge.set_settling(*task, false, out);
        }
        match request {
            forge::Request::LoadHistory { load, range, after, most } => {
                match domain.archive_reads.insert(Some(crate::boundary::Read::History { load, most })) {
                    Ok(id) => emit(
                        decision,
                        &env.limits,
                        Delivery::Load {
                            waiter: id.token(),
                            range: crate::Range::History(range),
                            after: match after {
                                Some(key) => Some(Key::Forge(key)),
                                None => None,
                            },
                        },
                    ),
                    Err(_) => domain.work.push(Work::Forge(forge::Event::HistoryUnloaded { load })),
                }
            }
            forge::Request::HistoryPage { read, answer } => {
                super::kinds::history_answer(domain, env, decision, read, answer);
            }
            forge::Request::StartupWarning { line } => domain.startup_warnings.push(line),
            forge::Request::LandingRead(note) => super::diagnostics::emit(domain, crate::Fact::LandingRead(note)),
            forge::Request::LinkDisagreed { change, named, landing } => {
                super::diagnostics::emit(domain, crate::Fact::LinkDisagreed { change, named, landing });
            }
            forge::Request::ConversionAskDropped { change, landing, kind } => {
                super::diagnostics::emit(domain, crate::Fact::ConversionAskDropped { change, landing, kind });
            }
            forge::Request::LandingUnmade {
                task,
                repository,
                branch,
                changes,
                settled_entries,
                readback,
                landed,
                unrecorded,
            } => {
                super::diagnostics::emit(
                    domain,
                    crate::Fact::LandingUnmade {
                        task,
                        repository,
                        branch,
                        changes,
                        settled_entries,
                        readback,
                        landed,
                        unrecorded,
                    },
                );
            }
            forge::Request::HoldDropped { name, task } => {
                super::diagnostics::emit(domain, crate::Fact::HoldDropped { name, task });
            }
            forge::Request::LinkNoted { forge, note } => {
                super::diagnostics::emit(domain, crate::Fact::ForgeLink { forge, note });
            }
            forge::Request::PersonLinkNoted { forge, person, note } => {
                super::diagnostics::emit(domain, crate::Fact::PersonLink { forge, person, note });
            }
            forge::Request::Decided { to, key, took, reach } => {
                decide_call(domain, env, decision, to, core_call(key), CallAnswer::Decided { took, reach });
            }

            forge::Request::MakingCopied { key } => {
                assert!(super::now(domain, Request::MakingCopied { key }), "making copy door reserved");
            }
            forge::Request::MakingAct { key, act, adoption, repository } => {
                super::making::act(domain, key, act, adoption, repository);
            }
            forge::Request::CarriedUnused { number } => emit(decision, &env.limits, Delivery::CarriedUnused { number }),
            forge::Request::EraseCarried { number } => {
                assert!(super::now(domain, Request::EraseCarried { number }), "erase door");
            }
            forge::Request::Connect { forge, request, how, carried } => {
                assert!(super::now(domain, Request::Connect { forge, request, how, carried }), "connect door");
            }
            forge::Request::Replace { forge, request, carried } => {
                assert!(super::now(domain, Request::Replace { forge, request, carried }), "replace door");
            }
            forge::Request::Manifest { forge, request, back } => {
                assert!(super::now(domain, Request::Manifest { forge, request, back }), "manifest door");
            }
            forge::Request::AdoptAccess { forge, request, owner, name } => {
                assert!(
                    super::now(domain, Request::AdoptAccess { forge, request, owner, name }),
                    "adoption access door"
                );
            }
            forge::Request::Reachable { forge, request, installation, page } => {
                assert!(
                    super::now(domain, Request::Reachable { forge, request, installation, page }),
                    "reachable door"
                );
            }
            forge::Request::Accept { forge, request, installation } => {
                assert!(super::now(domain, Request::Accept { forge, request, installation }), "accept door");
            }
            forge::Request::Install { forge, request, back } => {
                assert!(super::now(domain, Request::Install { forge, request, back }), "install door");
            }
            forge::Request::LinkStart { forge, person, request, client, place } => {
                assert!(
                    super::now(domain, Request::LinkStart { forge, person, request, client, place }),
                    "link start door"
                );
            }
            forge::Request::LinkFinish { forge, person, request, code } => {
                assert!(super::now(domain, Request::LinkFinish { forge, person, request, code }), "link finish door");
            }
            forge::Request::Bound { request, answer } => {
                emit(decision, &env.limits, Delivery::Bound { request, answer });
            }
            forge::Request::PlaygroundActs { request, forge } => {
                super::playground::start(domain, env, decision, request, forge);
            }
            forge::Request::ResetAct { key, act } => super::playground::reset(domain, key, act),
            forge::Request::ForgeKept(record) => {
                assert!(super::now(domain, Request::ForgeKept(record)), "forge runtime door");
            }
            forge::Request::ForgeGone { forge } => {
                assert!(super::now(domain, Request::ForgeGone { forge }), "forge removal door");
            }
            forge::Request::ChoosePlace { request, kind, login } => {
                assert!(super::now(domain, Request::ChoosePlace { request, kind, login }), "place choice door");
            }
            forge::Request::BoxGroup { forge, kind, request } => {
                assert!(super::now(domain, Request::BoxGroup { forge, kind, request }), "box group door");
            }
            forge::Request::BoxRemove { forge } => {
                assert!(super::now(domain, Request::BoxRemove { forge }), "box removal door");
            }
            forge::Request::SetUp { forge, request, first } => {
                assert!(super::now(domain, Request::SetUp { forge, request, first }), "forge set up door reserved");
            }
            forge::Request::ApplicationPart { request, adoption, repository } => {
                super::applications::part(domain, request, adoption, repository);
            }
            forge::Request::ApplicationDone { request, token } => {
                super::playground::done(domain, env, decision, request, true);
                super::applications::finished(domain, request, Ok(token));
            }
            forge::Request::ApplicationAgain { request, why } => {
                super::playground::done(domain, env, decision, request, false);
                super::applications::finished(domain, request, Err(why));
            }
            forge::Request::FollowAnswer { .. } => unreachable!("the follow tool takes its answer inline"),
            forge::Request::StepDependents { task } => step_dependents(domain, env, task),
            forge::Request::CloserChecked { task } => {
                if domain.forge.closer_stall_words(task).is_some() && domain.forge.offered_step(task).is_none() {
                    wake_procedure(domain, task);
                } else {
                    resume_closer_step(domain, env, decision, task);
                }
            }
            forge::Request::WakeProcedure { task } => {
                if domain.forge.room_asked(task) {
                    let can_step = match domain.forge.task_context(task) {
                        Some(row) => match row.phase {
                            tasks::Phase::Active(_) => row.placed.is_none(),
                            tasks::Phase::Waiting
                            | tasks::Phase::Held { .. }
                            | tasks::Phase::Closing(_)
                            | tasks::Phase::Ended(_) => false,
                        },
                        None => false,
                    };
                    if !can_step {
                        domain.work.push(Work::Forge(forge::Event::RoomUnavailable { task }));
                        continue;
                    }
                    if domain.forge.offered_step(task).is_some()
                        && let Some(row) = domain.forge.change(task).cloned()
                    {
                        let _numbered = entry_numbers::reserve(
                            domain,
                            env,
                            entry_numbers::Candidate::Change {
                                task,
                                repository: row.repository,
                                base: row.base,
                                mode: entry_numbers::Change::Refresh,
                            },
                        );
                    }
                }
                step_dependents(domain, env, task);
                // A restored change also repairs names saved before its pull was known.
                if let Some(row) = domain.forge.change(task).cloned() {
                    watch_change(domain, env, &row);
                    if !domain.engine_settling
                        && forge_change::held_on_ci(&row.change.state)
                        && let Some(record) = domain.forge.task_context(task)
                        && forge::routing::own_hold_phase(&record.phase, record.placed)
                    {
                        let _numbered = entry_numbers::reserve(
                            domain,
                            env,
                            entry_numbers::Candidate::Change {
                                task,
                                repository: row.repository,
                                base: row.base,
                                mode: entry_numbers::Change::Held,
                            },
                        );
                    }
                }
                // A due change refreshes its own coherent gather. Other
                // procedures retain changed facts through their pending step.
                if domain.forge.change(task).is_none() || domain.forge.offered_step(task).is_none() {
                    wake_procedure(domain, task);
                }
            }
            forge::Request::Resource { project, name, role, hold } => {
                route_resource(domain, env, project, &name, role, hold);
            }

            forge::Request::GoalUntopic { goal, topic } => {
                if let Some(subscriber) = domain.forge.topic_subscriber(goal, &topic) {
                    super::forge_up(
                        domain,
                        Up::Topics(topics::Up::Unsubscribe {
                            reply: super::internal(u64::MAX),
                            task: goal,
                            subscription: subscriber.number,
                        }),
                    );
                    domain.work.push(Work::Forge(forge::Event::Unsubscribe { task: goal, topic }));
                }
            }
            forge::Request::BriefClient { event } => domain.work.push(Work::Forge(forge::Event::Client(event))),
            forge::Request::BriefReady { .. } => unreachable!("the root uses held forge sections"),
            forge::Request::BriefSized { section, size } => {
                let Some(row) = domain.brief_connectors.get(&section) else { continue };
                let task = row.task;
                let up = match size {
                    Ok(size) => parts::Up::Sized { task, section, size },
                    Err(unread) => parts::Up::Failed {
                        task,
                        section,
                        failure: parts::Failure {
                            fate: match unread.fate {
                                forge::BriefFate::Capacity => parts::Fate::Capacity,
                                forge::BriefFate::Transient => parts::Fate::Transient,
                                forge::BriefFate::Permanent => parts::Fate::Permanent,
                            },
                            section: crate::assemble::forge_brief_name(row.kind),
                            words: unread.words,
                        },
                    },
                };
                super::forge_up(domain, Up::Parts(up));
            }
            forge::Request::BriefReadRefused { section, stage, reason, heads, error } => {
                let Some(row) = domain.brief_connectors.get(&section) else { continue };
                super::diagnostics::emit(
                    domain,
                    crate::Fact::BriefReadRefused {
                        task: row.task,
                        section: crate::assemble::forge_brief_name(row.kind),
                        stage,
                        reason,
                        heads,
                        error,
                    },
                );
            }
            forge::Request::BriefTaken { .. } => unreachable!("the root takes completed sections directly"),
            forge::Request::FullTableFact { words } => {
                super::diagnostics::emit(domain, crate::Fact::ForgeTable { words });
            }
            forge::Request::MarkedForges => domain.mark_forges(),
            forge::Request::PartMarked { task } => super::parts::marked(domain, task),
            forge::Request::Waits { task, waits } => {
                // A forge record and its panel can outlive the procedure that owns its waits.
                if let Some(context) = domain.forge.procedure_context(task)
                    && match context.phase {
                        tasks::Phase::Ended(_) => false,
                        tasks::Phase::Waiting
                        | tasks::Phase::Active(_)
                        | tasks::Phase::Held { .. }
                        | tasks::Phase::Closing(_) => true,
                    }
                {
                    super::forge_up(domain, Up::Procedures(procedures::Up::Waits { task, waits }));
                }
            }
            forge::Request::Marked { tasks } => {
                const {
                    assert!(
                        forge::MARKED <= crate::limits::VIEWS.subjects_per_change,
                        "forge marks fit the views subject budget"
                    );
                }
                assert!(tasks.len() <= skein_lib::usize_of(forge::MARKED), "bounded panel marks");
                let mut subjects = List::with_capacity(forge::MARKED);
                for task in tasks {
                    subjects.push(Token::new(task)).expect("bounded panel marks");
                }
                super::forge_up(domain, Up::Requests(requests::Up::Marked { subjects }));
            }
            forge::Request::Settled { unfinished } => crate::settling::finished(domain, unfinished),
            forge::Request::UnreadableAreas { project, commit } => {
                super::diagnostics::emit(domain, crate::Fact::UnreadableAreas { project, commit });
            }
            forge::Request::SaveTemperRevision { row, moved, old_areas } => {
                if let Some(areas) = old_areas {
                    let project = row.project;
                    super::findings::areas_changed(domain, env, decision, project, &areas, out);
                    forge::findings::mark_findings(project, out);
                }
                if moved {
                    project_charters::moved(domain, env, decision, &row);
                }
                save(
                    decision,
                    &env.limits,
                    Write::Save(Record::Forge { row: Box::new(forge::Stored::DotTemperRevision(row)) }),
                );
            }
            forge::Request::Save { mut record, release, read_afresh } => {
                if let forge::Stored::Forge(_)
                | forge::Stored::Repository(_)
                | forge::Stored::Writer(_)
                | forge::Stored::PersonLink(_) = &record
                {
                    domain.give_signers(env);
                }
                if let forge::Stored::Entry { entry, .. } = &record {
                    entry_numbers::keep(domain, env, entry.number);
                }
                if let forge::Stored::ChangeHot(hot) = &mut record {
                    if let Some(tasks) = temper_engine_domain_views::parts::change_saved(
                        &mut domain.parts,
                        &domain.forge,
                        domain.limits.tasks.depth,
                        hot,
                    ) {
                        super::parts::marked_tasks(domain, tasks);
                    }
                    fill_hold_account(domain, env, hot, out);
                }
                if let forge::Stored::Copy(row) = &record {
                    subscribe_copy(domain, env, row.task);
                }
                if let forge::Stored::Milestone(row) = &record {
                    super::parts::marked(domain, row.task);
                }
                if let forge::Stored::RepositoryRevision(row) = &record {
                    super::ways::mark(domain, row.project);
                }
                // Both opening and finding a pull save the change with its number.
                if let forge::Stored::ChangeHot(hot) = &record
                    && let Some(mut row) = domain.forge.change(hot.task).cloned()
                {
                    // The watch follows this save's progress, not a later save in the turn.
                    row.pull = hot.pull;
                    row.change.last_head = hot.change.last_head;
                    watch_change(domain, env, &row);
                }
                if let Some(name) = read_afresh
                    && let Some(resource) = hub_name(domain.config.forge_connector, &name, &env.limits.tasks)
                {
                    super::forge_up(domain, Up::Resources(resources::Up::ReadAfresh { resource }));
                }
                save(decision, &env.limits, Write::Save(Record::Forge { row: Box::new(record) }));
                if let Some(entry) = release {
                    let core_effect = domain.forge_effecting.remove(&entry).is_some();
                    if !core_effect {
                        emit(decision, &env.limits, Delivery::ForgeCommitted { entry });
                    }
                }
            }
            forge::Request::Erase { key } => {
                if let forge::Key::Forge(_)
                | forge::Key::Repository(_)
                | forge::Key::Writer(_)
                | forge::Key::PersonLink { .. } = &key
                {
                    domain.give_signers(env);
                }
                if let forge::Key::Milestone(task) = &key {
                    super::parts::marked(domain, *task);
                }
                if let forge::Key::ChangeHot(task) = &key
                    && let Some(tasks) = temper_engine_domain_views::parts::change_erased(
                        &mut domain.parts,
                        domain.forge.procedure_context(*task),
                        domain.limits.tasks.depth,
                        *task,
                    )
                {
                    super::parts::marked_tasks(domain, tasks);
                }
                super::ways::erased(domain, &key);
                save(decision, &env.limits, Write::Erase(Key::Forge(key)));
            }
            forge::Request::Call { call, repository, op } => match op {
                op @ skein_forge::api::Op::Read(_) => {
                    assert!(super::now(domain, Request::Forge { call, repository, op }), "forge read door reserved");
                }
                op @ skein_forge::api::Op::Write(_) => {
                    emit(decision, &env.limits, Delivery::ForgeCall { call, repository, op });
                }
            },
            forge::Request::Read { owner, result } => {
                if let Some(reading) = domain.catch_up_reading.remove(&owner) {
                    way_catch_up::answered(domain, env, reading, result);
                } else if let Some(reading) = domain.documents_reading.remove(&owner) {
                    super::documents_read::answered(domain, env, decision, reading, result);
                } else {
                    read_answer(domain, owner, result);
                }
            }
            forge::Request::CatchUpLanding { repository, branch } => {
                way_catch_up::landed(domain, env, repository, &branch);
            }
            forge::Request::CatchUpMade { name } => way_catch_up::made(domain, env, name),
            forge::Request::Adopted { reply_to, result } => {
                let crate::domain::AdoptionRestore { request, previous, permission_roles } =
                    domain.adoption_restore.remove(&reply_to).expect("one admitted adoption result");
                match result {
                    Ok(adopted) => {
                        let mut parties = List::with_capacity(env.limits.forge.collaborators);
                        for collaborator in &adopted.collaborators {
                            if let Some(role) = seeded_role(&permission_roles, collaborator.permission) {
                                parties
                                    .push(lifecycle::AdoptedParty {
                                        subject: forge::user_key(adopted.repository.provider.forge, collaborator.user)
                                            .subject,
                                        role,
                                    })
                                    .expect("bounded collaborators");
                            }
                        }
                        let connector = Connector(domain.config.forge_connector);
                        let input = engine::Event::Connector(
                            connector,
                            Up::Lifecycle(lifecycle::Up::Adopt {
                                request,
                                project: adopted.repository.project,
                                provider: forge::FORGE_PROVIDER,
                                parties: parties.into_boxed(),
                            }),
                        );
                        let mut outputs = crate::engine::step(&mut domain.engine, env, input);
                        let Some(engine::Request::Ask(
                            source,
                            Ask::Lifecycle(lifecycle::Ask::Adopted { request: answered, outcome }),
                        )) = outputs.pop()
                        else {
                            unreachable!("the engine answers the adoption preflight in the same step");
                        };
                        assert!(
                            source == connector && answered == request && outputs.is_empty(),
                            "one answer to this adoption"
                        );
                        match outcome {
                            Ok(seeds) => {
                                domain.give_signers(env);
                                report_adoption(domain, &adopted.repository);
                                // A non-home writer also waits for its adoption to be durable
                                // before the forge can observe its own .temper/ revision.
                                emit(
                                    decision,
                                    &env.limits,
                                    Delivery::TakeForgeAdoption {
                                        repository: adopted.repository.provider,
                                        request: reply_to,
                                    },
                                );
                                super::ways::mark(domain, adopted.repository.project);
                                super::forge_up(
                                    domain,
                                    Up::Lifecycle(lifecycle::Up::Collaborators {
                                        project: adopted.repository.project,
                                        collaborators: seeds,
                                    }),
                                );
                                super::forge_up(
                                    domain,
                                    Up::Lifecycle(lifecycle::Up::Decided {
                                        request,
                                        outcome: people::Outcome::Adopted { project: adopted.repository.project },
                                    }),
                                );
                            }
                            Err(why) => {
                                domain.work.push(Work::Forge(forge::Event::ForgetAdoption {
                                    repository: adopted.repository.provider,
                                    restore: previous,
                                }));
                                super::forge_up(
                                    domain,
                                    Up::Lifecycle(lifecycle::Up::Decided { request, outcome: why }),
                                );
                            }
                        }
                    }
                    Err(error) => {
                        // The forge's adoption errors as jig's facts (brief D12).
                        let outcome = adoption_failure(error);
                        super::forge_up(domain, Up::Lifecycle(lifecycle::Up::Decided { request, outcome }));
                    }
                }
            }
            forge::Request::LandingNews { task, member, step } => landing_route::tell(domain, env, task, member, step),
            forge::Request::AskDropped { change, words } => landing_route::tell_change(domain, env, change, &words),
            forge::Request::FileRedFinding { task, follow, mut finding } => {
                if let Some(follow) = follow {
                    finding.area = super::findings::follow_area(domain, env, finding.project, follow);
                }
                // A full findings table never holds the tier's judgement.
                let _answer = super::findings::file_finding(domain, env, decision, forge::Filer::Task(task), finding);
            }
            forge::Request::ReturnFinding(row) => {
                let _answer =
                    super::findings::commit(domain, env, decision, forge::FindingWrite { row, erase: None }, true);
            }
            forge::Request::FailRepair { project, task, until } => {
                super::findings::fail_repair(domain, project, task, until);
            }
            forge::Request::FileVerdict { task, filing } => {
                // A full findings table never holds the tier's judgement.
                let _answer = super::findings::file_verdict(domain, env, decision, task, filing);
            }
            forge::Request::News { task, subscription, news, class, .. } => {
                // A subscribed reader need not be a procedure or a resource holder.
                // Jig checks that the subscription and its task still accept news.
                let class = match class {
                    forge::Class::Wakes => tasks::NewsClass::Wakes,
                    forge::Class::Kept => tasks::NewsClass::Kept,
                    forge::Class::Dropped => tasks::NewsClass::Dropped,
                };
                super::forge_up(
                    domain,
                    Up::Topics(topics::Up::News {
                        task,
                        subscription,
                        topic: subscription,
                        class,
                        words: news_words(&news, env.limits.tasks.message_bytes),
                    }),
                );
            }
            forge::Request::Taken { task, resource, by } => {
                if admission_refused(domain, task, &mut claim) {
                    let words = holds::taken_words(domain, &resource, by);
                    holds::hold_as(domain, task, tasks::Hold::HoldsWaited, &words);
                }
            }
            forge::Request::Refused { task } => {
                if admission_refused(domain, task, &mut claim) {
                    holds::hold_as(
                        domain,
                        task,
                        tasks::Hold::ResourceUnavailable,
                        b"forge resource request refused; check resource access and configured bounds",
                    );
                }
            }
            forge::Request::ResourceRefused { task, operation, resource, cause } => {
                if admission_refused(domain, task, &mut claim) {
                    let words = holds::refused_words(domain, Some(task), operation, resource.as_ref(), cause);
                    match cause {
                        forge::RefusalCause::Limit { member, .. } => {
                            let set = limit_holds::set(member, operation, resource.as_ref());
                            limit_holds::hold(domain, env, task, cause, set, words);
                        }
                        forge::RefusalCause::Unadopted
                        | forge::RefusalCause::InvalidName
                        | forge::RefusalCause::Backend(_) => {
                            holds::hold_as(domain, task, tasks::Hold::ResourceUnavailable, &words);
                        }
                    }
                }
            }
            forge::Request::HeadRefused { task, resource, configured, needed } => {
                let words = holds::refused_words(
                    domain,
                    task,
                    b"record branch head",
                    Some(&resource),
                    forge::RefusalCause::Limit { member: "forge.client.resources", configured, needed },
                );
                super::diagnostics::emit(domain, crate::Fact::HeadRefused { task, words: words.clone() });
                if let Some(task) = task
                    && admission_refused(domain, task, &mut claim)
                {
                    limit_holds::hold(
                        domain,
                        env,
                        task,
                        forge::RefusalCause::Limit { member: "forge.client.resources", configured, needed },
                        forge::LimitSet::Heads,
                        words,
                    );
                }
            }
            forge::Request::MakeFailed { task, resource, reason } => {
                let words = holds::make_words(domain, &resource, &reason);
                holds::hold_as(domain, task, tasks::Hold::EffectFailed, &words);
            }
            forge::Request::LostReadFailed { task, attempt, resource, reason } => {
                let words = holds::lost_words(domain, task, attempt, &resource, &reason);
                holds::hold_as(domain, task, tasks::Hold::ResourceUnavailable, &words);
            }
            forge::Request::Outcome { entry, task, outcome, account } => {
                domain.forge_effecting.remove(&entry);
                let account = if let Some(words) = account {
                    let failed = match outcome {
                        skein_forge_client::Outcome::Failed(skein_forge::api::Error::Stale)
                        | skein_forge_client::Outcome::Raced { .. }
                        | skein_forge_client::Outcome::Made { .. }
                        | skein_forge_client::Outcome::Queued
                        | skein_forge_client::Outcome::Uncertain
                        | skein_forge_client::Outcome::Held => false,
                        skein_forge_client::Outcome::Failed(_) | skein_forge_client::Outcome::Withdrawn => true,
                    };
                    if failed
                        && domain.forge.landing_effect_needs_hold(task, entry)
                        && domain.forge.task_context(task).is_some()
                    {
                        let mut account = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
                        append(&mut account, &words);
                        holds::recovery(domain, task, &mut account);
                        super::forge_up(
                            domain,
                            Up::Resources(resources::Up::Hold {
                                fence: None,
                                task,
                                why: tasks::Hold::EffectFailed,
                                source: Some(Box::new(holds::source(domain, Some(entry), account.into_boxed()))),
                            }),
                        );
                        None
                    } else {
                        Some(words)
                    }
                } else {
                    None
                };
                if let Some(named) = domain.forge.named_effect(entry) {
                    save_connector_answer(domain, &env.limits, decision, core_call(named));
                }
                let result = outbox_outcome(entry, outcome);
                super::forge_up(domain, Up::Effects(effects::Up::Outbox { entry, task, outcome: result, account }));
            }
            forge::Request::ContinueGoalBranch { task } => {
                if domain.forge.room_asked(task)
                    && let Some(record) = domain.forge.task_context(task)
                {
                    let held = match record.phase {
                        tasks::Phase::Held { .. } | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => true,
                        tasks::Phase::Waiting | tasks::Phase::Active(_) => record.placed.is_some(),
                    };
                    if held {
                        domain.work.push(Work::Forge(forge::Event::RoomUnavailable { task }));
                        continue;
                    }
                }
                entry_numbers::take(domain, env, entry_numbers::Take::GoalBranch { task });
            }
            forge::Request::ContinueRelease { task } => {
                if domain.forge.room_asked(task)
                    && let Some(record) = domain.forge.task_context(task)
                {
                    let held = match record.phase {
                        tasks::Phase::Held { .. } | tasks::Phase::Ended(_) => true,
                        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) => false,
                    };
                    if held {
                        domain.work.push(Work::Forge(forge::Event::RoomUnavailable { task }));
                        continue;
                    }
                }
                entry_numbers::take(domain, env, entry_numbers::Take::Release { task });
            }
            forge::Request::Up(Up::Lifecycle(lifecycle::Up::Released { project })) => {
                // The project may go only once the forge's erasures are durable.
                emit(
                    decision,
                    &env.limits,
                    Delivery::ProjectReleased { connector: domain.config.forge_connector, project },
                );
            }
            forge::Request::Up(Up::Lifecycle(lifecycle::Up::Done { stage: forge::RestartStage::Restored })) => {
                super::approvals::refresh_signers(domain);
                project_charters::begin_restore(domain, env, decision);
            }
            forge::Request::Up(Up::Lifecycle(lifecycle::Up::Done { stage })) => {
                if !domain.stopping && !domain.settling.active() {
                    let connector = Connector(domain.config.forge_connector);
                    let input = engine::Event::Connector(connector, Up::Lifecycle(lifecycle::Up::Done { stage }));
                    let routed = crate::engine::step(&mut domain.engine, env, input);
                    super::route_engine_requests(domain, env, decision, routed);
                    if stage == forge::RestartStage::ReadAfresh {
                        limit_holds::restart(domain);
                        way_catch_up::restart(domain, env);
                    }
                }
            }
            forge::Request::Up(Up::Projections(projections::Up::Settled { goal })) => {
                domain.forge.projection_settled(goal);
                super::forge_up(domain, Up::Projections(projections::Up::Settled { goal }));
            }
            forge::Request::Up(up) => super::forge_up(domain, up),
            forge::Request::Retained { task, root, resource } => {
                if let Some(holding) = write_holding(domain.config.forge_connector, &resource, &env.limits.tasks) {
                    super::forge_up(domain, Up::Resources(resources::Up::Retained { task, root, holding }));
                } else {
                    holds::hold(
                        domain,
                        task,
                        b"retained forge resource cannot be represented within its configured bounds",
                    );
                }
            }
            forge::Request::ReleaseFailed { task, entry, words } => {
                if let Some(entry) = entry {
                    super::forge_up(
                        domain,
                        Up::Resources(resources::Up::Hold {
                            fence: None,
                            task,
                            why: tasks::Hold::EffectFailed,
                            source: Some(Box::new(holds::source(domain, Some(entry), words))),
                        }),
                    );
                } else {
                    holds::hold_as(domain, task, tasks::Hold::EffectFailed, &words);
                }
            }
            forge::Request::ProjectionEffect { row, entry, description } => {
                let goal = row.goal;
                let number = entry.number;
                assert_eq!(entry.task, goal, "projection entry {number} belongs to goal {goal}");
                domain.forge.assert_projection_reservation(number, goal);
                let Some(adopted) = domain.forge.repository(entry.repository) else {
                    domain.work.push(Work::Forge(forge::Event::DropProjection { entry: entry.number, goal }));
                    continue;
                };
                let Some(name) = resource_name(adopted, &description.resource, env.limits.authority.segments) else {
                    domain.work.push(Work::Forge(forge::Event::DropProjection { entry: entry.number, goal }));
                    continue;
                };
                let access = match description.access {
                    forge::Access::Owned => authority::EffectAccess::Owned,
                    forge::Access::Participant => authority::EffectAccess::Participant,
                    forge::Access::Context => authority::EffectAccess::Context,
                    forge::Access::Unavailable => authority::EffectAccess::Unavailable,
                };
                let description = EffectDescription {
                    connector: domain.config.forge_connector,
                    purpose: entry.number,
                    effect: authority::Effect {
                        connector: domain.config.forge_connector,
                        kind: description.kind,
                        name,
                        state: [0; 32],
                        price: None,
                        access,
                        additional: Box::new([]),
                        guards: Box::new([]),
                    },
                };
                let flight = EffectFlight::Projection { description: Box::new(description), row: Box::new(row), entry };
                let origin = jig_domain_core::EffectOrigin::Projection { goal, entry: Some(number) };
                let start = prepare_effect_start(domain, env, decision, Some(flight), origin);
                entry_numbers::keep(domain, env, number);
                super::forge_up(domain, start);
            }
            forge::Request::ProjectionFailed { goal } => {
                projection_failed(domain, goal, domain.forge.task_context(goal).is_none());
            }
            forge::Request::Drift { task, resource } => {
                if domain.forge.change(task).is_some() {
                    // domain/forge/change/drift.md, 1: let the procedure retain its precise
                    // hold and current step before holding the task. A generic
                    // hold here prevents its pending wake from running.
                    super::forge_up(domain, Up::Procedures(procedures::Up::Wake { task }));
                } else {
                    holds::drift(domain, task, &resource);
                }
            }
            forge::Request::StatusRun { project, party, words, findings, signers, .. } => {
                status_route::start_status_run(domain, project, party, words, findings, signers);
            }
            forge::Request::FollowRun { project, follow } => follow_route::start(domain, env, project, follow),
            forge::Request::CancelFollow { project, task, reason } => {
                crate::route::forge_procedure(
                    domain,
                    procedures::Up::Control {
                        reply: ReplyTo::new(Token::new(task)),
                        by: tasks::Party::Deployment { project },
                        control: procedures::Control::Cancel(tasks::Cancel {
                            task,
                            reason,
                            grace: None,
                            message: None,
                        }),
                    },
                );
            }
            forge::Request::TierRun { repository, tier, number, tip } => {
                start_tier_run(domain, env, repository, tier, number, tip);
            }
            forge::Request::TierDecision { task, decision: choice, entry, projection } => {
                if let Some(entry) = entry {
                    let Some((_, _, step)) = domain.forge.offered_step(task) else { continue };
                    let effect = domain.forge.describe_tier_effect(task, entry);
                    if let Some(description) = describe_procedure_effect(domain, env, task, entry, effect) {
                        let flight = EffectFlight::Tier { description: Box::new(description), entry, task };
                        let origin = jig_domain_core::EffectOrigin::Procedure { task, step, entry: Some(entry) };
                        let start = prepare_effect_start(domain, env, decision, Some(flight), origin);
                        super::forge_up(domain, start);
                    } else {
                        domain.work.push(Work::Forge(forge::Event::VetoTier { task, entry }));
                        super::forge_up(
                            domain,
                            Up::Resources(resources::Up::Hold {
                                fence: None,
                                task,
                                why: tasks::Hold::Effects,
                                source: None,
                            }),
                        );
                    }
                } else {
                    tier_decision(domain, env, task, choice, projection);
                }
            }
            forge::Request::LandingReady { task } => {
                let due = match domain.forge.offered_step(task) {
                    Some((connector, code, _)) => connector == domain.config.forge_connector && code == LANDING_CODE,
                    None => false,
                };
                domain.forge.decide_landing(&super::environment_forge(env), task, due, out);
            }
            forge::Request::LandingDecision { task, decision: choice, entry, evidence, head_trailers } => {
                if let Some(entry) = entry {
                    let (_, _, step) =
                        domain.forge.offered_step(task).expect("landing decision admitted before commit");
                    let effect = domain.forge.describe_landing_effect(task, entry);
                    if let Some(description) = describe_procedure_effect(domain, env, task, entry, effect) {
                        let flight =
                            EffectFlight::Landing { description: Box::new(description), entry, task, evidence };
                        let origin = jig_domain_core::EffectOrigin::Procedure { task, step, entry: Some(entry) };
                        let start = prepare_effect_start(domain, env, decision, Some(flight), origin);
                        super::forge_up(domain, start);
                    } else {
                        domain.work.push(Work::Forge(forge::Event::VetoLanding { task, entry }));
                        super::forge_up(
                            domain,
                            Up::Resources(resources::Up::Hold {
                                fence: None,
                                task,
                                why: tasks::Hold::Effects,
                                source: None,
                            }),
                        );
                    }
                } else {
                    landing_decision(domain, env, task, choice, &head_trailers);
                }
            }
            forge::Request::Reviewed { task, evidence, temper_dir: Some(owner) } => {
                let roster = review_roster(domain, env, task);
                let reviews = if let Some(row) = domain.forge.change(task)
                    && let Some(roster) = &roster
                {
                    landing_reviewers(domain, env, row, &evidence, roster)
                } else {
                    None
                };
                let reviewers = if let Some(reviews) = &reviews { reviews.reviewers.as_ref() } else { &[] };
                domain.forge.temper_dir_reviewed(&super::environment_forge(env), owner, reviewers, out);
            }
            forge::Request::Reviewed { task, evidence, temper_dir: None } => {
                if let Some(roster) = review_roster(domain, env, task) {
                    retain_review_wait(domain, env, task, &evidence, &roster);
                    if let Some(head) = refused_review_request(domain, env, task, &evidence, &roster) {
                        domain.work.push(Work::Forge(forge::Event::ReviewRequested { task, head }));
                    }
                }
            }
            forge::Request::ReplayJudgement { task, replay, .. } => {
                change_decision(domain, env, task, forge_change::Decision::Hold(replay.cause()));
            }
            forge::Request::RelayRefusal { .. } => {}
            forge::Request::ChangeRelayStalled { task } => {
                // This is a timer hold, not another chance to relay or take inbox words.
                let end = hold_change_decision(domain, env, task, forge_change::Cause::Stalled, None).end;
                super::forge_up(domain, Up::Resources(change_hold(task, &end)));
            }
            forge::Request::ChangeDecision { task, decision: choice, entry, evidence, close_at, close_refusal } => {
                match choice {
                    forge_change::Decision::Effect(effect) => {
                        if let Some(entry) = entry
                            && let Some(evidence) = evidence
                        {
                            match describe_change_effect(domain, env, task, effect, &evidence) {
                                Some(description) => {
                                    let Some((_, _, step)) = domain.forge.offered_step(task) else {
                                        continue;
                                    };
                                    let writer = change_effect_hold(domain, env, task, description.effect.kind);
                                    if let Some(resource) = &writer
                                        && !take_effect_writer(domain, env, decision, task, entry, resource)
                                    {
                                        domain.work.push(Work::Forge(forge::Event::VetoChange {
                                            task,
                                            entry,
                                            prior: evidence.prior,
                                            leaves_queue: task_leaves_queue(domain, env, task),
                                        }));
                                        change_decision(
                                            domain,
                                            env,
                                            task,
                                            forge_change::Decision::Wait { until: None },
                                        );
                                        continue;
                                    }
                                    let flight = EffectFlight::Procedure {
                                        description: Box::new(description),
                                        entry,
                                        task,
                                        evidence: Box::new(evidence),
                                        writer,
                                    };
                                    let origin =
                                        jig_domain_core::EffectOrigin::Procedure { task, step, entry: Some(entry) };
                                    let start = prepare_effect_start(domain, env, decision, Some(flight), origin);
                                    super::forge_up(domain, start);
                                }
                                None => {
                                    domain.work.push(Work::Forge(forge::Event::VetoChange {
                                        task,
                                        entry,
                                        prior: evidence.prior,
                                        leaves_queue: true,
                                    }));
                                    change_decision(
                                        domain,
                                        env,
                                        task,
                                        forge_change::Decision::Hold(forge_change::Cause::Failed),
                                    );
                                }
                            }
                        }
                    }
                    forge_change::Decision::Failed
                    | forge_change::Decision::None
                    | forge_change::Decision::CancelProducer
                    | forge_change::Decision::Wait { .. }
                    | forge_change::Decision::Delegate(_)
                    | forge_change::Decision::CancelGates { .. }
                    | forge_change::Decision::CancelRepair { .. }
                    | forge_change::Decision::CancelMovedDelegate { .. }
                    | forge_change::Decision::RepairEnded { .. }
                    | forge_change::Decision::Ready
                    | forge_change::Decision::QueueRepair
                    | forge_change::Decision::NoChange
                    | forge_change::Decision::Finish { .. }
                    | forge_change::Decision::Hold(_) => {
                        if choice == forge_change::Decision::None {
                            save_restored_hold(domain, env, task, out);
                        }
                        change_decision_from_read(
                            domain,
                            env,
                            task,
                            choice,
                            evidence.as_ref(),
                            close_at,
                            close_refusal.as_deref(),
                        );
                    }
                    forge_change::Decision::ReplayJudgement(_) => {
                        unreachable!("the forge carries the account evidence separately")
                    }
                    forge_change::Decision::Cancel => cancel_change(domain, task),
                    forge_change::Decision::EndHold => end_change_hold(domain, task),
                }
            }
            forge::Request::ProjectAfter { goal, when } => {
                // A step that met the full outbox ends with a timer (temper/docs/design/domain/forge/issues.md).
                if let Some(when) = when {
                    domain.forge.projection_after(goal, when);
                } else if domain.forge.full_outbox_met() && !domain.forge.effect_room(&env.limits.forge) {
                    let when = skein_lib::Wall::from_nanos(
                        env.wall.as_nanos().saturating_add(env.limits.forge.issue_policy.interval.as_nanos()),
                    );
                    domain.forge.projection_after(goal, when);
                } else if match domain.forge.issue(goal) {
                    Some(row) => row.pending.is_none(),
                    None => false,
                } {
                    let _numbered =
                        entry_numbers::reserve(domain, env, entry_numbers::Candidate::ProjectDesired { goal });
                }
            }
        }
    }
    limit_holds::room_freed(domain, &env.limits.forge);
    if !domain.waiting_workspaces.is_empty() {
        super::now::resume_workspaces(domain, env);
    }
}

/// Connector-owned effect data while the core chooses its requirements.
#[derive(Hash, Debug)]
pub(crate) enum EffectFlight {
    Call {
        description: Box<EffectDescription>,
        repository: skein_forge::api::Repository,
        effect: skein_forge_client::Effect,
        key: CallKey,
        resource: forge::What,
    },
    Projection {
        description: Box<EffectDescription>,
        row: Box<forge::IssueRow>,
        entry: skein_forge_client::Entry,
    },
    Landing {
        description: Box<EffectDescription>,
        entry: u64,
        task: u64,
        evidence: Option<Box<[forge::LandingEvidence]>>,
    },
    Tier {
        description: Box<EffectDescription>,
        entry: u64,
        task: u64,
    },
    Procedure {
        description: Box<EffectDescription>,
        entry: u64,
        task: u64,
        evidence: Box<forge::ChangeEvidence>,
        writer: Option<tasks::Name>,
    },
}

fn admission_refused(domain: &mut Domain, task: u64, claim: &mut Option<&mut ClaimJudgement>) -> bool {
    if let Some(claim) = claim
        && claim.task == task
    {
        claim.taken = false;
        return false;
    }
    let mut failed = None;
    for (&entry, (_, key)) in &domain.forge_effecting {
        if key.task == task {
            failed = Some(entry);
            break;
        }
    }
    if let Some(entry) = failed {
        let (_, key) = domain.forge_effecting.remove(&entry).expect("effect awaiting connector admission");
        domain.forge.named_outcome(entry, skein_forge_client::Outcome::Failed(skein_forge::api::Error::Busy));
        super::forge_up(
            domain,
            Up::Effects(effects::Up::Outbox {
                entry,
                task: key.task,
                outcome: effects::OutboxOutcome::Failed,
                account: None,
            }),
        );
    }
    true
}

/// The root translates the forge's owner notification inline. The payload waits here under the
/// local request until the reply, so reservations and Start keep their places in the decision.
fn take_effect_writer(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    entry: u64,
    resource: &tasks::Name,
) -> bool {
    let connector = Connector(domain.config.forge_connector);
    let up = Up::Resources(resources::Up::Writer {
        reply: super::internal(u64::MAX),
        task,
        entry,
        resource: resource.clone(),
    });
    let routed = crate::engine::step(&mut domain.engine, env, engine::Event::Connector(connector, up));
    super::route_engine_requests(domain, env, decision, routed);
    domain.forge.writer_slot(resource) == Some((resources::Writer::Effect { entry }, Some(task)))
}

pub(super) fn prepare_effect_start(
    domain: &mut Domain,
    env: &Env<Limits>,
    _decision: &mut Decision,
    flight: Option<EffectFlight>,
    origin: jig_domain_core::EffectOrigin,
) -> Up {
    let request = Token::new(domain.next_effect_request);
    domain.next_effect_request = domain.next_effect_request.checked_add(1).expect("effect request names");
    let connector = Connector(domain.config.forge_connector);
    let mut out = crate::engine::step(
        &mut domain.engine,
        env,
        engine::Event::Connector(connector, Up::Effects(effects::Up::Owner { request })),
    );
    let Some(engine::Request::Ask(number, Ask::Effects(effects::Ask::Owner { request: echoed, owner }))) = out.pop()
    else {
        unreachable!("the engine gives the effect owner within the step");
    };
    assert!(number == connector && echoed == request && out.is_empty(), "one matching owner notification");
    if let Some(flight) = flight {
        match &flight {
            EffectFlight::Call { key, .. } => {
                reserve_effect_call(domain, env, owner, key.task);
            }
            EffectFlight::Procedure { .. }
            | EffectFlight::Projection { .. }
            | EffectFlight::Landing { .. }
            | EffectFlight::Tier { .. } => {}
        }
        stage_effect(domain, owner, flight);
    }
    Up::Effects(effects::Up::Start { owner, origin })
}

fn return_call_room(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, owner: Token, task: u64) {
    let mut out = Queue::uncapped();
    domain.forge.unreserve_call(&super::environment_forge(env), owner, task, &mut out);
    outputs(domain, env, decision, &mut out);
}

/// Assemble connector evidence without replacing the core's status decision.
pub(crate) fn effect_answer(domain: &Domain, key: CallKey, part: &jig_domain_core::CallPart) -> CallAnswer {
    match part {
        jig_domain_core::CallPart::Effect { .. } => match connector_answer(domain, key) {
            Some(answer) => answer,
            None => CallAnswer::from_core(part).expect("core effect status"),
        },
        jig_domain_core::CallPart::Connector { .. } => {
            connector_answer(domain, key).expect("connector owns its answer")
        }
        jig_domain_core::CallPart::EffectDenied { .. }
        | jig_domain_core::CallPart::ToolDenied { .. }
        | jig_domain_core::CallPart::EscalationDecided { .. }
        | jig_domain_core::CallPart::EscalationRefused(_)
        | jig_domain_core::CallPart::Proposed { .. }
        | jig_domain_core::CallPart::ProposalDecided { .. }
        | jig_domain_core::CallPart::ProposalRefused(_)
        | jig_domain_core::CallPart::Again { .. }
        | jig_domain_core::CallPart::PassedUp { .. }
        | jig_domain_core::CallPart::Revised { .. }
        | jig_domain_core::CallPart::Moved { .. }
        | jig_domain_core::CallPart::Controlled
        | jig_domain_core::CallPart::EffectRefused(_)
        | jig_domain_core::CallPart::ControlRefused(_)
        | jig_domain_core::CallPart::ControlDenied { .. }
        | jig_domain_core::CallPart::Sent { .. }
        | jig_domain_core::CallPart::Introduced
        | jig_domain_core::CallPart::MessageRefused(_)
        | jig_domain_core::CallPart::Subscribed { .. }
        | jig_domain_core::CallPart::Unsubscribed
        | jig_domain_core::CallPart::SubscriptionRefused(_)
        | jig_domain_core::CallPart::Delegated(_)
        | jig_domain_core::CallPart::DelegationDenied { .. }
        | jig_domain_core::CallPart::DelegationRefused(_)
        | jig_domain_core::CallPart::WordsRecorded { .. }
        | jig_domain_core::CallPart::NoteWritten { .. }
        | jig_domain_core::CallPart::NoteDeleted { .. }
        | jig_domain_core::CallPart::NoteRecalled { .. }
        | jig_domain_core::CallPart::NoteRefused(_)
        | jig_domain_core::CallPart::SettingsRefused(_)
        | jig_domain_core::CallPart::HoldOwner { .. }
        | jig_domain_core::CallPart::Unavailable => CallAnswer::from_core(part).expect("core owns its answer"),
    }
}

/// The root only translates each handoff that the core selected.
pub(super) fn drop_erased(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64) {
    // Drop with the task's record, even with free room (domain/forge/change/records.md, 1).
    if change_unpinned(domain, task) {
        super::forge_event(domain, env, decision, forge::Event::DropErased { task });
    }
}

#[expect(clippy::too_many_lines, reason = "one exhaustive core effect handoff translator")]
pub(crate) fn effect_ask(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    number: u16,
    ask: effects::Ask,
) {
    match ask {
        effects::Ask::Owner { .. } => unreachable!("the owner notification is taken inline with the request"),
        effects::Ask::Describe { owner } => {
            let up = match domain.forge_effects.get(&owner) {
                Some(
                    EffectFlight::Procedure { description, .. }
                    | EffectFlight::Landing { description, .. }
                    | EffectFlight::Tier { description, .. },
                ) => effects::Up::Described { owner, description: description.clone() },
                Some(EffectFlight::Call { description, key, .. }) => {
                    domain.forge.assert_call_reservation(owner, key.task);
                    effects::Up::Described { owner, description: description.clone() }
                }
                Some(EffectFlight::Projection { description, row, entry }) => {
                    domain.forge.assert_projection_reservation(entry.number, row.goal);
                    effects::Up::Described { owner, description: description.clone() }
                }
                None => effects::Up::Refused { owner },
            };
            super::forge_up(domain, Up::Effects(up));
        }
        effects::Ask::DescribeProposal { owner, proposal, call } => {
            let flight = if let Some(row) = domain.forge.proposed_effect(proposal).cloned()
                && let Some(key) = call
                && key.task == row.entry.task
            {
                describe_agent(domain, env, key, row.entry.repository, row.resource, row.entry.effect.write)
            } else {
                Err(skein_forge::api::Error::Missing)
            };
            match flight {
                Ok(flight @ EffectFlight::Call { key, .. }) => {
                    reserve_effect_call(domain, env, owner, key.task);
                    stage_effect(domain, owner, flight);
                    effect_ask(domain, env, decision, number, effects::Ask::Describe { owner });
                }
                Ok(
                    EffectFlight::Projection { .. }
                    | EffectFlight::Landing { .. }
                    | EffectFlight::Tier { .. }
                    | EffectFlight::Procedure { .. },
                ) => {
                    unreachable!("a described agent proposal stages a call flight");
                }
                Err(why) => super::forge_up(
                    domain,
                    Up::Effects(if why == skein_forge::api::Error::Busy {
                        effects::Up::Busy { owner }
                    } else {
                        effects::Up::Refused { owner }
                    }),
                ),
            }
        }
        effects::Ask::KeepProposal { owner, proposal, task, project: _ } => match domain.forge_effects.remove(&owner) {
            Some(EffectFlight::Call { repository, effect, resource, key, .. }) => {
                assert_eq!(task, key.task, "call flight {owner:?} holds room for proposal {proposal} of task {task}");
                return_call_room(domain, env, decision, owner, task);
                domain.work.push(Work::Forge(forge::Event::KeepProposedEffect {
                    row: forge::ProposedEffect {
                        number: proposal,
                        resource,
                        entry: skein_forge_client::Entry {
                            number: 0,
                            task,
                            repository,
                            effect,
                            start: None,
                            attempt: None,
                            failures: 0,
                            queued: false,
                        },
                    },
                }));
            }
            Some(
                EffectFlight::Procedure { .. }
                | EffectFlight::Landing { .. }
                | EffectFlight::Tier { .. }
                | EffectFlight::Projection { .. },
            )
            | None => {
                unreachable!("staged call flight {owner:?} for proposal {proposal} of task {task}")
            }
        },
        effects::Ask::Keep { owner, entry, task, key: core_key, roster, .. } => {
            match domain.forge_effects.remove(&owner) {
                Some(EffectFlight::Call { repository, effect, key, description, .. }) => {
                    assert_eq!(task, key.task, "call flight {owner:?} owns the room for entry {entry} of task {task}");
                    domain.forge.assert_call_reservation(owner, task);
                    assert!(
                        core_key
                            == jig_domain_core::EffectKey {
                                deployment: domain.config.deployment_id,
                                task: key.task,
                                origin: jig_domain_core::EffectPurpose::Call {
                                    attempt: key.attempt,
                                    completion: key.completion,
                                    position: key.position,
                                },
                                purpose: description.purpose,
                            },
                        "core preserves the connector's original call purpose"
                    );
                    assert!(
                        domain.forge_effecting.insert(entry, (ReplyTo::new(owner), key)).is_ok(),
                        "admitted connector keep"
                    );
                    domain.work.push(Work::Forge(forge::Event::EnqueueCall {
                        owner,
                        entry: skein_forge_client::Entry {
                            number: entry,
                            task,
                            repository,
                            effect,
                            start: None,
                            attempt: None,
                            failures: 0,
                            queued: false,
                        },
                    }));
                }
                Some(EffectFlight::Projection { row, entry: kept, .. }) => {
                    assert!(
                        kept.number == entry && kept.task == task && row.goal == task,
                        "projection flight {owner:?} owns the room for entry {entry} of goal {task}"
                    );
                    domain.forge.assert_projection_reservation(entry, task);
                    domain.work.push(Work::Forge(forge::Event::KeepProjection { row: *row, entry: kept }));
                }
                Some(EffectFlight::Procedure { entry: kept, task, evidence, description, .. }) => {
                    assert!(kept == entry, "core releases the described procedure entry");
                    if description.effect.kind == 4 {
                        keep_sign_offs(
                            domain,
                            env,
                            task,
                            task,
                            description.effect.state,
                            &evidence,
                            roster.as_ref().expect("admitted merge has a project roster"),
                        );
                    }
                }
                Some(EffectFlight::Landing { entry: kept, task, evidence, description, .. }) => {
                    assert!(kept == entry, "core releases the described procedure entry");
                    if description.effect.kind == 4
                        && let Some(evidence) = evidence
                    {
                        for evidence in evidence {
                            keep_sign_offs(
                                domain,
                                env,
                                task,
                                evidence.change,
                                evidence.facts.head.expect("prefix evidence"),
                                &evidence.facts,
                                roster.as_ref().expect("admitted merge has a project roster"),
                            );
                        }
                    }
                }
                Some(EffectFlight::Tier { entry: kept, .. }) => {
                    assert!(kept == entry, "core releases the described procedure entry");
                }
                None => {
                    if number == domain.config.forge_connector {
                        match core_key.origin {
                            jig_domain_core::EffectPurpose::Call { .. }
                            | jig_domain_core::EffectPurpose::Projection { .. } => {
                                unreachable!("staged forge flight {owner:?} for admitted entry {entry} of task {task}");
                            }
                            jig_domain_core::EffectPurpose::Procedure { .. } => {}
                        }
                    }
                }
            }
        }
        effects::Ask::Drop { owner, answer, findings, why, roster } => {
            match domain.forge_effects.remove(&owner) {
                Some(EffectFlight::Procedure { entry, task, evidence, description, writer }) => {
                    if let Some(resource) = writer {
                        super::forge_up(domain, Up::Resources(resources::Up::WriterFreed { resource, entry }));
                    }
                    if answer == authority::Answer::Wait
                        && let Some(roster) = &roster
                    {
                        retain_review_wait(domain, env, task, &evidence, roster);
                    }
                    let request = if answer == authority::Answer::Refuse
                        && why == jig_domain_core::effects::connector::EffectRefusal::Authority
                    {
                        if let Some(roster) = &roster {
                            refused_review_request(domain, env, task, &evidence, roster)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    // A review request ends its turn through ReviewRequested, retaining First
                    // until that request has taken its base and started its repair.
                    let leaves_queue = request.is_none()
                        && (answer != authority::Answer::Wait || task_leaves_queue(domain, env, task));
                    domain.work.push(Work::Forge(forge::Event::VetoChange {
                        task,
                        entry,
                        prior: evidence.prior,
                        leaves_queue,
                    }));
                    if answer == authority::Answer::Wait {
                        domain.forge.wait_change(&super::environment_forge(env), task, None);
                    } else if let Some(head) = request {
                        domain.work.push(Work::Forge(forge::Event::ReviewRequested { task, head }));
                    } else if answer != authority::Answer::Refuse || waiting_effect_problem(domain, task).is_none() {
                        let words = holds::effect_refusal(domain, task, &description, why, &findings);
                        super::forge_up(
                            domain,
                            Up::Resources(resources::Up::Hold {
                                fence: None,
                                task,
                                why: tasks::Hold::Procedure,
                                source: Some(Box::new(holds::source(domain, Some(entry), words))),
                            }),
                        );
                    }
                }
                Some(EffectFlight::Projection { row, entry, .. }) => {
                    let goal = row.goal;
                    domain.forge.assert_projection_reservation(entry.number, goal);
                    domain.work.push(Work::Forge(forge::Event::DropProjection { entry: entry.number, goal }));
                    let closing = match &row.desired {
                        Some(view) => view.finished.is_some(),
                        None => false,
                    };
                    domain.work.push(Work::Forge(forge::Event::FailProjection {
                        goal: row.goal,
                        repository: row.repository,
                        closing,
                    }));
                }
                Some(EffectFlight::Landing { entry, task, evidence, description }) => {
                    drop_landing(
                        domain,
                        env,
                        entry,
                        task,
                        evidence,
                        answer,
                        description.effect.kind == 4,
                        roster.as_ref(),
                    );
                    if answer != authority::Answer::Wait {
                        let words = holds::effect_refusal(domain, task, &description, why, &findings);
                        super::forge_up(
                            domain,
                            Up::Resources(resources::Up::Hold {
                                fence: None,
                                task,
                                why: tasks::Hold::Effects,
                                source: Some(Box::new(holds::source(domain, Some(entry), words))),
                            }),
                        );
                    }
                }
                Some(EffectFlight::Tier { entry, task, .. }) => {
                    domain.work.push(Work::Forge(forge::Event::VetoTier { task, entry }));
                    if answer == authority::Answer::Wait {
                        domain.forge.wait_tier(&super::environment_forge(env), task, None);
                    } else {
                        super::forge_up(
                            domain,
                            Up::Resources(resources::Up::Hold {
                                fence: None,
                                task,
                                why: tasks::Hold::Effects,
                                source: None,
                            }),
                        );
                    }
                }
                Some(EffectFlight::Call { key, .. }) => return_call_room(domain, env, decision, owner, key.task),
                None => {}
            }
        }
        effects::Ask::Judge { owner, judge, state, roster, .. } => {
            let (verdict, guarded) = judge_effect(domain, env, owner, number, judge, state, &roster);
            domain.work.push(Work::Connector(
                Connector(number),
                Up::Effects(effects::Up::Verdict { owner, judge, verdict, at: env.wall, guarded, state }),
            ));
        }
        effects::Ask::ProjectRoster { .. } | effects::Ask::CharterHolder { .. } => {}
        effects::Ask::EntryNumbered { .. } | effects::Ask::EntryCandidateCeiling { .. } => {
            unreachable!("entry numbering answers inline")
        }
        effects::Ask::Resolve { .. }
        | effects::Ask::Close { .. }
        | effects::Ask::Release { .. }
        | effects::Ask::DropProposal { .. } => unreachable!("the forge owns these effect asks"),
    }
}

#[expect(clippy::too_many_arguments, reason = "the drop supplies the entry, evidence, and project roster together")]
fn drop_landing(
    domain: &mut Domain,
    env: &Env<Limits>,
    entry: u64,
    task: u64,
    evidence: Option<Box<[forge::LandingEvidence]>>,
    answer: authority::Answer,
    merge: bool,
    roster: Option<&jig_domain_contract::settings::Roster>,
) {
    let event = if answer == authority::Answer::Wait && merge {
        forge::Event::DeferLandingMerge { task, entry }
    } else {
        forge::Event::VetoLanding { task, entry }
    };
    domain.work.push(Work::Forge(event));
    if answer == authority::Answer::Wait {
        if let Some(evidence) = evidence
            && let Some(roster) = roster
        {
            for evidence in evidence {
                retain_review_wait(domain, env, evidence.change, &evidence.facts, roster);
            }
        }
        domain.forge.wait_landing(&super::environment_forge(env), task, None);
    }
}

pub(super) fn waiting_effect_problem(domain: &Domain, task: u64) -> Option<tasks::Problem> {
    let context = domain.forge.procedure_context(task)?;
    match context.phase {
        tasks::Phase::Active(_) | tasks::Phase::Held { was: tasks::Was::Active(_), .. } => {}
        tasks::Phase::Waiting
        | tasks::Phase::Closing(_)
        | tasks::Phase::Ended(_)
        | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Closing(_), .. } => return None,
    }
    if !context.pending.is_empty() {
        return Some(tasks::Problem::naming(Some(task), tasks::Refusal::Kept, &context.pending));
    }
    let mut first: Option<u64> = None;
    for credit in &context.questions {
        if credit.asked == context.requester {
            first = Some(first.unwrap_or(credit.number).min(credit.number));
        }
    }
    Some(tasks::Problem::new(Some(task), tasks::Refusal::KeptQuestion { question: first? }))
}

fn task_leaves_queue(domain: &Domain, env: &Env<Limits>, task: u64) -> bool {
    if landing_route::kept(domain, env, task) {
        return true;
    }
    match domain.forge.task_context(task) {
        Some(row) => match row.phase {
            tasks::Phase::Held { .. } | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => true,
            tasks::Phase::Waiting | tasks::Phase::Active(_) => false,
        },
        None => true,
    }
}

fn retain_review_wait(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    evidence: &forge::ChangeEvidence,
    roster: &jig_domain_contract::settings::Roster,
) {
    let Some(row) = domain.forge.change(task) else { return };
    let Some(facts) = landing_reviewers(domain, env, row, evidence, roster) else { return };
    if domain.forge.keep_review_facts(env.wall, task, facts) {
        domain.work.push(Work::Forge(forge::Event::ReviewsChanged { task }));
        let mut subjects = List::with_capacity(2);
        subjects.push(Token::new(task)).expect("one changed panel");
        subjects.push(Token::new(crate::APPROVALS_SUBJECT)).expect("approvals beside the panel");
        super::forge_up(domain, Up::Requests(requests::Up::Marked { subjects }));
    }
}

/// Save alongside the admitted entry, before its commit can hand the merge to the forge.
fn keep_sign_offs(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    change: u64,
    head: [u8; 32],
    evidence: &forge::ChangeEvidence,
    roster: &jig_domain_contract::settings::Roster,
) {
    let row = domain.forge.change(change).expect("admitted change");
    let reviewers = landing_reviewers(domain, env, row, evidence, roster).expect("admitted reviewers");
    let signed = domain.forge.landing_sign_offs(task, head, evidence, &reviewers.reviewers);
    domain.work.push(Work::Forge(forge::Event::Signed { task: change, signed }));
}

fn judge_effect(
    domain: &Domain,
    env: &Env<Limits>,
    owner: Token,
    number: u16,
    judge: authority::Judge,
    state: [u8; 32],
    roster: &jig_domain_contract::settings::Roster,
) -> (authority::Verdict, bool) {
    if number != domain.config.forge_connector {
        return (authority::Verdict::Wait, false);
    }
    match domain.forge_effects.get(&owner) {
        Some(EffectFlight::Procedure { task, evidence, description, .. }) => {
            let Some(row) = domain.forge.change(*task) else { return (authority::Verdict::Refuse, false) };
            let Some(repository) = domain.forge.repository(row.repository) else {
                return (authority::Verdict::Refuse, false);
            };
            let Some(reviewers) = landing_reviewers(domain, env, row, evidence, roster) else {
                return (authority::Verdict::Refuse, false);
            };
            let guarded = description.effect.kind == 4
                && domain.forge.guards_landing(repository.project, judge.requirement, judge.parameters);
            let verdict = domain.forge.judge_landing(
                repository.project,
                judge.requirement,
                judge.parameters,
                *task,
                state,
                evidence,
                &reviewers.reviewers,
            );
            let verdict = match verdict {
                Some(forge::JudgeVerdict::Met) => authority::Verdict::Met,
                Some(forge::JudgeVerdict::Wait) | None => authority::Verdict::Wait,
                Some(forge::JudgeVerdict::Refuse) => authority::Verdict::Refuse,
            };
            (verdict, guarded)
        }
        Some(EffectFlight::Landing { task, evidence: Some(evidence), description, .. }) => {
            let mut verdict = authority::Verdict::Met;
            let mut guarded = true;
            if evidence.is_empty() {
                return (authority::Verdict::Refuse, false);
            }
            for evidence in evidence {
                let Some(row) = domain.forge.change(evidence.change) else {
                    return (authority::Verdict::Refuse, false);
                };
                let Some(repository) = domain.forge.repository(row.repository) else {
                    return (authority::Verdict::Refuse, false);
                };
                let Some(reviewers) = landing_reviewers(domain, env, row, &evidence.facts, roster) else {
                    return (authority::Verdict::Refuse, false);
                };
                guarded &= description.effect.kind == 4
                    && domain.forge.guards_landing(repository.project, judge.requirement, judge.parameters);
                match domain.forge.judge_landing(
                    repository.project,
                    judge.requirement,
                    judge.parameters,
                    *task,
                    evidence.facts.head.unwrap_or(state),
                    &evidence.facts,
                    &reviewers.reviewers,
                ) {
                    Some(forge::JudgeVerdict::Met) => {}
                    Some(forge::JudgeVerdict::Refuse) => return (authority::Verdict::Refuse, guarded),
                    Some(forge::JudgeVerdict::Wait) | None => verdict = authority::Verdict::Wait,
                }
            }
            (verdict, guarded)
        }

        Some(EffectFlight::Landing { evidence: None, .. } | EffectFlight::Tier { .. }) => {
            (authority::Verdict::Refuse, false)
        }
        Some(EffectFlight::Call { .. } | EffectFlight::Projection { .. }) | None => (authority::Verdict::Wait, false),
    }
}

/// Translate reported heads only against the assignment's granted write destinations.
pub(crate) fn left(domain: &mut Domain, env: &Env<Limits>, task: u64, attempt: u64, pushed: Box<[forge::Pushed]>) {
    let names = domain.forge.reported_heads(&env.limits.forge, task, attempt, &pushed);
    domain.work.push(Work::Forge(forge::Event::Answered { task, attempt, pushed: names }));
    domain.work.push(Work::Forge(forge::Event::Lost { task, attempt }));
}

fn report_resource(domain: &mut Domain, env: &Env<Limits>, project: u32, name: &forge::Name) {
    if let Some((role, hold)) = domain.forge.resource_facts(name) {
        route_resource(domain, env, project, name, role, hold);
    }
}

fn route_resource(
    domain: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    name: &forge::Name,
    role: forge::Access,
    hold: forge::resources::HoldKind,
) {
    if let Some(up) = resource_report(domain.config.forge_connector, &env.limits.tasks, project, name, role, hold) {
        super::forge_up(domain, up);
    }
}

pub(super) fn resource_report(
    connector: u16,
    limits: &tasks::Limits,
    project: u32,
    name: &forge::Name,
    role: forge::Access,
    hold: forge::resources::HoldKind,
) -> Option<Up> {
    let name = hub_name(connector, name, limits)?;
    let role = match role {
        forge::Access::Owned => resources::ResourceRole::Owned,
        forge::Access::Participant => resources::ResourceRole::Participant,
        forge::Access::Context => resources::ResourceRole::Context,
        forge::Access::Unavailable => resources::ResourceRole::Unavailable,
    };
    let hold = match hold {
        forge::resources::HoldKind::Shared => resources::HoldKind::Shared,
        forge::resources::HoldKind::Exclusive { wait } => resources::HoldKind::Exclusive { wait },
    };
    Some(Up::Resources(resources::Up::Resource { project, name, role, hold }))
}

pub(crate) use follow_route::make_refused as follow_make_refused;

mod milestones;

pub(super) use milestones::saved as milestone_saved;

#[cfg(test)]
fn change_inputs<'a>(
    domain: &'a Domain,
    limits: &'a Limits,
) -> temper_engine_domain_translate::change_plan::Inputs<'a> {
    temper_engine_domain_translate::change_plan::Inputs {
        core: jig_domain_core::test_access::core(&domain.engine),
        forge: &domain.forge,
        connector: domain.config.forge_connector,
        forge_limits: &limits.forge,
        task_limits: &limits.tasks,
        authority_segments: limits.authority.segments,
    }
}
