//! Effect descriptions and connector flights staged under their owners.
use alloc::boxed::Box;
use forge::routing::{branch_what, effect_access, hub_name, pull_what, resource_name, topic_name};
use jig_domain_contract::{Up, effects, resources};
use jig_domain_core::effects::connector::EffectDescription;
use jig_domain_core_vocabulary::{authority, tasks};
use skein_lib::{Env, List, Map, Queue, ReplyTo, Token};
use temper_engine_domain_boundary::routing::Work;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_store::{CallAnswer, CallKey};
/// Connector-owned effect data while the core chooses its requirements.
#[derive(Hash, Debug)]
pub enum EffectFlight {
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
#[must_use]
pub fn effect_key(deployment_id: &[u8; 16], key: CallKey) -> Box<[u8]> {
    forge::purpose::EffectPurpose::Call {
        task: key.task,
        attempt: key.attempt,
        completion: key.completion,
        position: key.position,
    }
    .key(deployment_id, 44)
    .expect("fixed call key fits its frame")
}

#[derive(Hash, Debug)]
pub struct Flights {
    pending: Map<Token, EffectFlight>,
    entering: Map<u64, (ReplyTo, CallKey)>,
}
impl Flights {
    #[must_use]
    pub fn new(capacity: u32, calls: u32) -> Self {
        Self { pending: Map::with_capacity(capacity), entering: Map::with_capacity(calls) }
    }
    pub fn stage(&mut self, owner: Token, flight: EffectFlight) {
        self.pending.insert(owner, flight).expect("one connector description per owned effect request");
    }
    pub fn take(&mut self, owner: &Token) -> Option<EffectFlight> {
        self.pending.remove(owner)
    }
    #[must_use]
    pub fn get(&self, owner: &Token) -> Option<&EffectFlight> {
        self.pending.get(owner)
    }
    #[must_use]
    pub fn len(&self) -> u32 {
        self.pending.len()
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    #[must_use]
    pub fn quiescent(&self) -> bool {
        self.pending.is_empty() && self.entering.is_empty()
    }
    #[must_use]
    pub fn entering_for(&self, task: u64) -> Option<u64> {
        for (&entry, (_, key)) in &self.entering {
            if key.task == task {
                return Some(entry);
            }
        }
        None
    }

    pub fn terminal(&mut self, entry: u64) -> Option<(ReplyTo, CallKey)> {
        self.entering.remove(&entry)
    }
}

fn connector_answer(forge: &forge::Domain, key: CallKey) -> Option<CallAnswer> {
    let payload = forge.named_answer(temper_engine_domain_translate::calls::named_call(key))?;
    Some(temper_engine_domain_translate::calls::call_payload_answer(payload))
}

#[must_use]
pub fn claim_names(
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

#[must_use]
pub fn watch_names(
    forge: &forge::Domain,
    limits: &Limits,
    subscriber: &forge::Subscriber,
) -> Option<Box<[forge::Name]>> {
    let name = topic_name(&subscriber.topic, &limits.forge)?;
    let mut names = List::with_capacity(limits.forge.resources_per_task);
    if let Some(existing) = forge.names(subscriber.task) {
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

#[expect(clippy::too_many_arguments, reason = "the write retains its caller, deployment and adopted resource")]
pub fn describe_agent(
    forge: &forge::Domain,
    forge_connector: u16,
    deployment_id: &[u8; 16],
    env: &Env<Limits>,
    key: CallKey,
    repository: skein_forge::api::Repository,
    resource: forge::What,
    write: skein_forge::api::Write,
) -> Result<EffectFlight, skein_forge::api::Error> {
    let adopted = forge.repository(repository).ok_or(skein_forge::api::Error::Missing)?;
    let described = match forge::describe_agent_effect(
        adopted,
        &resource,
        write,
        effect_key(deployment_id, key),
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
        connector: forge_connector,
        purpose: key.completion.into(),
        effect: authority::Effect {
            connector: forge_connector,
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
    if !forge.effect_room(&env.limits.forge) {
        return Err(skein_forge::api::Error::Busy);
    }
    Ok(EffectFlight::Call { description: Box::new(description), repository, effect: described.effect, key, resource })
}

#[must_use]
pub fn describe_procedure_effect(
    forge: &forge::Domain,
    forge_connector: u16,
    env: &Env<Limits>,
    task: u64,
    entry: u64,
    effect: Option<(skein_forge::api::Repository, forge::What, forge::AgentEffect)>,
) -> Option<EffectDescription> {
    let (provider, what, described) = effect?;
    let repository = forge.repository(provider)?;
    let context = forge.task_context(task)?;
    if repository.project != context.project {
        return None;
    }
    Some(EffectDescription {
        connector: forge_connector,
        purpose: entry,
        effect: authority::Effect {
            connector: forge_connector,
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

#[must_use]
pub fn describe_change_effect(
    forge: &forge::Domain,
    forge_connector: u16,
    env: &Env<Limits>,
    task: u64,
    effect: forge_change::Effect,
    evidence: &forge::ChangeEvidence,
) -> Option<EffectDescription> {
    let row = forge.change(task)?;
    let repository = forge.repository(row.repository)?;
    let context = forge.task_context(task)?;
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
        connector: forge_connector,
        kind,
        name,
        state,
        price: None,
        access: effect_access(repository, &what, kind),
        additional: Box::new([]),
        guards: Box::new([]),
    };
    Some(EffectDescription {
        connector: forge_connector,
        purpose: if kind == 16 || kind == 17 { 18 } else { u64::from(kind) },
        effect,
    })
}

/// Branch writes use the stored hold name for jig's writer slot
/// (temper/docs/design/domain/forge/branches.md, 1).
/// Authority names remain separate: every additional authority resource needs a grant.
#[must_use]
pub fn change_effect_hold(
    forge: &forge::Domain,
    forge_connector: u16,
    env: &Env<Limits>,
    task: u64,
    kind: u16,
) -> Option<tasks::Name> {
    let row = forge.change(task)?;
    let branch = match kind {
        4 => &row.base,
        9 | 11 => &row.branch,
        _ => return None,
    };
    let resource = hub_name(
        forge_connector,
        &forge::Name {
            forge: row.repository.forge,
            repository: row.repository.repository,
            what: branch_what(branch, env.limits.forge.name_bytes)?,
        },
        &env.limits.tasks,
    )?;
    forge.resource_holder(&resource)?;
    Some(resource)
}

/// A branch joins the keep at its first known head; a pull replaces the base.
#[must_use]
pub fn change_names(forge: &forge::Domain, limits: &Limits, row: &forge::ChangeRow) -> Option<Box<[forge::Name]>> {
    let branch = forge::Name {
        forge: row.repository.forge,
        repository: row.repository.repository,
        what: branch_what(&row.branch, limits.forge.name_bytes)?,
    };
    let other = forge::Name {
        forge: row.repository.forge,
        repository: row.repository.repository,
        what: match row.pull {
            Some(number) if !row.direct => forge::What::Pull(number),
            Some(_) | None => branch_what(&row.base, limits.forge.name_bytes)?,
        },
    };
    Some(if row.change.last_head.is_some() || forge.branch_head(&branch).is_some() {
        Box::new([branch, other])
    } else {
        Box::new([other])
    })
}

#[must_use]
pub fn landing_reviewers(
    forge: &forge::Domain,
    env: &Env<Limits>,
    row: &forge::ChangeRow,
    evidence: &forge::ChangeEvidence,
    roster: &jig_domain_contract::settings::Roster,
) -> Option<forge::ReviewFacts> {
    if row.direct {
        return Some(forge::ReviewFacts {
            head: evidence.head,
            size: None,
            reviews_complete: true,
            reviewers: Box::new([]),
            unmapped: Box::new([]),
        });
    }
    let mut unmapped = List::with_capacity(env.limits.forge.client.inbox);
    let mut reviews = List::with_capacity(env.limits.forge.client.inbox);
    for review in &evidence.reviews {
        if forge.is_writer(row.repository.forge, review.author) {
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
        let Some((person, role)) =
            temper_engine_domain_settings::kinds::forge_person(forge, roster, row.repository.forge, review.author)
        else {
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

#[must_use]
pub fn resource_report(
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

/// Assemble connector evidence without replacing the core's status decision.
#[must_use]
pub fn effect_answer(forge: &forge::Domain, key: CallKey, part: &jig_domain_core::CallPart) -> CallAnswer {
    match part {
        jig_domain_core::CallPart::Effect { .. } => match connector_answer(forge, key) {
            Some(answer) => answer,
            None => CallAnswer::from_core(part).expect("core effect status"),
        },
        jig_domain_core::CallPart::Connector { .. } => connector_answer(forge, key).expect("connector owns its answer"),
        jig_domain_core::CallPart::Carded { .. } | jig_domain_core::CallPart::CardRefused { .. } => {
            unreachable!("a procedure does not make an application card")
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

#[must_use]
#[expect(clippy::too_many_arguments, reason = "the effect retains its evidence, roster and authority inputs")]
pub fn judge_effect(
    flights: &Flights,
    forge: &forge::Domain,
    forge_connector: u16,
    env: &Env<Limits>,
    owner: Token,
    number: u16,
    judge: authority::Judge,
    state: [u8; 32],
    roster: &jig_domain_contract::settings::Roster,
) -> (authority::Verdict, bool) {
    if number != forge_connector {
        return (authority::Verdict::Wait, false);
    }
    match flights.pending.get(&owner) {
        Some(EffectFlight::Procedure { task, evidence, description, .. }) => {
            let Some(row) = forge.change(*task) else { return (authority::Verdict::Refuse, false) };
            let Some(repository) = forge.repository(row.repository) else {
                return (authority::Verdict::Refuse, false);
            };
            let Some(reviewers) = landing_reviewers(forge, env, row, evidence, roster) else {
                return (authority::Verdict::Refuse, false);
            };
            let guarded = description.effect.kind == 4
                && forge.guards_landing(repository.project, judge.requirement, judge.parameters);
            let verdict = forge.judge_landing(
                repository.project,
                judge.requirement,
                judge.parameters,
                *task,
                state,
                evidence,
                (&reviewers.reviewers, owner_sign_off(row, roster)),
            );
            let verdict = match verdict {
                Some(forge::JudgeVerdict::Met) => authority::Verdict::Met,
                Some(forge::JudgeVerdict::Wait) | None => authority::Verdict::Wait,
                Some(forge::JudgeVerdict::Refuse) => authority::Verdict::Refuse,
            };
            (verdict, guarded)
        }
        Some(EffectFlight::Landing { task, entry, evidence: Some(evidence), description }) => {
            let mut verdict = authority::Verdict::Met;
            let mut guarded = true;
            if !forge.current_landing_evidence(*task, *entry, state, evidence) {
                // The exact-head merge remains guarded; only its gathered facts are stale.
                let guarded = description.effect.kind == 4
                    && forge.guards_landing(roster.scope, judge.requirement, judge.parameters);
                return (authority::Verdict::Wait, guarded);
            }
            for evidence in evidence {
                let head = evidence.facts.head.expect("bound member prefix");
                let Some(row) = forge.change(evidence.change) else {
                    return (authority::Verdict::Refuse, false);
                };
                let Some(repository) = forge.repository(row.repository) else {
                    return (authority::Verdict::Refuse, false);
                };
                let Some(reviewers) = landing_reviewers(forge, env, row, &evidence.facts, roster) else {
                    return (authority::Verdict::Refuse, false);
                };
                guarded &= description.effect.kind == 4
                    && forge.guards_landing(repository.project, judge.requirement, judge.parameters);
                match forge.judge_landing(
                    repository.project,
                    judge.requirement,
                    judge.parameters,
                    *task,
                    head,
                    &evidence.facts,
                    (&reviewers.reviewers, owner_sign_off(row, roster)),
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

#[must_use]
pub fn waiting_effect_problem(forge: &forge::Domain, task: u64) -> Option<tasks::Problem> {
    let context = forge.procedure_context(task)?;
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

#[must_use]
pub fn task_hold(connector: u16, phase: &tasks::Phase, placed: Option<u64>, revision: u64) -> Option<forge::TaskHold> {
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

#[must_use]
pub fn describe(flights: &Flights, forge: &forge::Domain, owner: Token) -> effects::Up {
    match flights.pending.get(&owner) {
        Some(
            EffectFlight::Procedure { description, .. }
            | EffectFlight::Landing { description, .. }
            | EffectFlight::Tier { description, .. },
        ) => effects::Up::Described { owner, description: description.clone() },
        Some(EffectFlight::Call { description, key, .. }) => {
            forge.assert_call_reservation(owner, key.task);
            effects::Up::Described { owner, description: description.clone() }
        }
        Some(EffectFlight::Projection { description, row, entry }) => {
            forge.assert_projection_reservation(entry.number, row.goal);
            effects::Up::Described { owner, description: description.clone() }
        }
        None => effects::Up::Refused { owner },
    }
}

#[expect(clippy::too_many_arguments, reason = "the kept effect carries its deployment identity and admitted roster")]
pub fn keep(
    flights: &mut Flights,
    forge: &forge::Domain,
    connector: u16,
    deployment_id: [u8; 16],
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    number: u16,
    ask: effects::Ask,
) {
    let effects::Ask::Keep { owner, entry, task, key: core_key, roster, .. } = ask else {
        unreachable!("keep effect handoff")
    };
    match flights.pending.remove(&owner) {
        Some(EffectFlight::Call { repository, effect, key, description, .. }) => {
            assert_eq!(task, key.task, "call flight {owner:?} owns the room for entry {entry} of task {task}");
            forge.assert_call_reservation(owner, task);
            assert!(
                core_key
                    == jig_domain_core::EffectKey {
                        deployment: deployment_id,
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
            assert!(flights.entering.insert(entry, (ReplyTo::new(owner), key)).is_ok(), "admitted connector keep");
            work.push(Work::Forge(forge::Event::EnqueueCall {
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
            forge.assert_projection_reservation(entry, task);
            work.push(Work::Forge(forge::Event::KeepProjection { row: *row, entry: kept }));
        }
        Some(EffectFlight::Procedure { entry: kept, task, evidence, description, .. }) => {
            assert!(kept == entry, "core releases the described procedure entry");
            if description.effect.kind == 4 {
                keep_sign_offs(
                    forge,
                    work,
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
                        forge,
                        work,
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
            if number == connector {
                match core_key.origin {
                    jig_domain_core::EffectPurpose::Call { .. } | jig_domain_core::EffectPurpose::Projection { .. } => {
                        unreachable!("staged forge flight {owner:?} for admitted entry {entry} of task {task}");
                    }
                    jig_domain_core::EffectPurpose::Procedure { .. } => {}
                }
            }
        }
    }
}
/// Save alongside the admitted entry, before its commit can hand the merge to the forge.
#[expect(clippy::too_many_arguments, reason = "the sign-offs use the admitted entry, evidence and roster")]
fn keep_sign_offs(
    forge: &forge::Domain,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    task: u64,
    change: u64,
    head: [u8; 32],
    evidence: &forge::ChangeEvidence,
    roster: &jig_domain_contract::settings::Roster,
) {
    let row = forge.change(change).expect("admitted change");
    let reviewers = landing_reviewers(forge, env, row, evidence, roster).expect("admitted reviewers");
    let signed = forge.landing_sign_offs(task, head, evidence, (&reviewers.reviewers, owner_sign_off(row, roster)));
    work.push(Work::Forge(forge::Event::Signed { task: change, signed }));
}

/// The already admitted sign-off, if the signer is still a person and owner.
#[must_use]
pub fn owner_sign_off(
    row: &forge::ChangeRow,
    roster: &jig_domain_contract::settings::Roster,
) -> Option<forge::SignOff> {
    let sign_off = row.owner_signed?;
    for member in &roster.members {
        if member.number == sign_off.person
            && member.kind == jig_domain_contract::settings::PartyKind::Person
            && member.role == jig_domain_contract::ops::Role::Owner
        {
            return Some(sign_off);
        }
    }
    None
}
