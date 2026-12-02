//! Effect decisions and answer lifetimes belong to the core. Descriptions,
//! facts and outbox payloads belong to their numbered connectors
//! (`domain/engine/vocabulary.md`, 1.3, and `domain/engine/executors-tools.md`, 1; `domain/connectors-effects.md`, 1.4–1.5).
//! Projection origins use current project grants and requirements, with no
//! task debit (`domain/authority.md`, 6; `domain/connectors.md`, 8).
//!
//! | State | Event | Next state | Emits |
//! | --- | --- | --- | --- |
//! | Staged | Description | Judging or terminal | Judge asks, or checked keep/drop |
//! | Judging | Final verdict | Terminal | Keep and committed make, or drop and goal news |
//! | Kept | Outcome | Settled or uncertain | Writer settlement and task news |

use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
pub use jig_domain_core_vocabulary::effects::*;

pub mod connector;
pub(crate) mod relays;
pub(crate) mod resources;

use crate::{
    CallHolder, CallKey, CallPart, CallRecord, Core, CoreRecord, Family, Limits, Output, Record, ToolKind, Write,
    fresh,
    routing::{
        Work,
        effect::procedure::ProcedureCall,
        flight::{Flight as Continuation, Flights},
        run::Proposing,
    },
};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract as contract;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Id, List, Map, Queue, ReplyTo, Token, Wall};

/// Pending connector effects and resources (jig/docs/design/domain/engine/state.md, 2).
#[derive(Hash, Debug)]
pub(crate) struct Effects {
    adoptions: Map<resources::Key, resources::Adoption>,
    resource_roles: Map<resources::Key, connector::ResourceRole>,
    resource_roles_full: bool,
    /// Live reply rights waiting for a committed effect or its answer deadline.
    effect_replies: Map<u64, Waiting>,
    /// Connectors whose outboxes must finish before a task closes.
    closing_connectors: Map<(u64, u16), ()>,
    projections: Map<u64, Box<crate::Projection>>,
    charter_holders: charter_holders::Holders,
    /// At most one committed word per run awaiting host delivery.
    relaying: Map<u64, crate::PendingRelay>,
}

impl Effects {
    pub(crate) fn new(limits: &Limits) -> Self {
        Self {
            adoptions: Map::uncapped(),
            resource_roles: Map::with_capacity(limits.tasks.resource_reports),
            resource_roles_full: false,
            effect_replies: Map::with_capacity(limits.call_records),
            closing_connectors: Map::with_capacity(
                limits.tasks.tasks.checked_mul(limits.connectors).expect("bounded closing connectors"),
            ),
            projections: Map::with_capacity(limits.tasks.tasks),
            charter_holders: charter_holders::Holders::new(),
            relaying: Map::with_capacity(limits.tasks.tasks),
        }
    }

    pub(crate) fn adoptions(&self) -> &Map<resources::Key, resources::Adoption> {
        &self.adoptions
    }

    fn adopt(&mut self, project: u32, name: tasks::Name, role: connector::AdoptionRole, home: bool) {
        self.adoptions
            .insert(resources::Key { project, name }, resources::Adoption { role, home })
            .expect("adoptions are bounded at the connector entrance");
    }

    pub(crate) fn resource_roles(&self) -> &Map<resources::Key, connector::ResourceRole> {
        &self.resource_roles
    }

    pub(crate) fn resource_roles_full(&self) -> bool {
        self.resource_roles_full
    }

    /// At capacity, unknown names fail closed. Keep cached narrowings.
    pub(crate) fn report_resource_role(&mut self, key: resources::Key, role: connector::ResourceRole) {
        if role == connector::ResourceRole::Owned && !self.resource_roles_full {
            let _previous = self.resource_roles.remove(&key);
            return;
        }
        if self.resource_roles.insert(key, role).is_err() {
            self.resource_roles_full = true;
        }
    }

    pub(crate) const fn closing_connectors(&self) -> &Map<(u64, u16), ()> {
        &self.closing_connectors
    }

    pub(crate) fn begin_close(&mut self, task: u64, connector: u16) {
        self.closing_connectors.insert((task, connector), ()).expect("bounded closing connectors");
    }

    fn connector_closed(&mut self, task: u64, connector: u16) -> bool {
        self.closing_connectors.remove(&(task, connector)).is_some()
    }

    fn awaiting_close(&self, task: u64) -> bool {
        self.closing_connectors.range((task, 0)..=(task, u16::MAX)).next().is_some()
    }

    pub(crate) fn projections(&self) -> &Map<u64, Box<crate::Projection>> {
        &self.projections
    }

    pub(crate) fn projection_mut(&mut self, goal: u64) -> Option<&mut crate::Projection> {
        Some(self.projections.get_mut(&goal)?.as_mut())
    }

    pub(crate) fn keep_projection(&mut self, goal: u64, projection: crate::Projection) {
        self.projections.insert(goal, Box::new(projection)).expect("admitted projection room");
    }

    pub(crate) fn take_projection(&mut self, goal: u64) -> Option<Box<crate::Projection>> {
        self.projections.remove(&goal)
    }

    pub(crate) fn charter_holders(&self) -> &charter_holders::Holders {
        &self.charter_holders
    }

    pub(crate) fn charter_holders_mut(&mut self) -> &mut charter_holders::Holders {
        &mut self.charter_holders
    }

    pub(crate) fn relay_pending(&self, task: u64) -> bool {
        self.relaying.contains_key(&task)
    }

    pub(crate) fn remember_relay(&mut self, task: u64, relay: crate::PendingRelay) {
        assert!(self.relaying.insert(task, relay).expect("relay per live task").is_none(), "one relay per run");
    }

    pub(crate) fn take_relay(&mut self, task: u64) -> Option<crate::PendingRelay> {
        self.relaying.remove(&task)
    }

    pub(crate) fn relays_idle(&self) -> bool {
        self.relaying.is_empty()
    }

    pub(crate) fn wait_for_reply(&mut self, entry: u64, to: ReplyTo, key: CallKey, deadline: Wall) {
        assert!(
            self.effect_replies.insert(entry, Waiting { to, key, deadline }).is_ok(),
            "one effect reply per admitted call"
        );
    }

    fn take_reply(&mut self, entry: u64) -> Option<Waiting> {
        self.effect_replies.remove(&entry)
    }

    pub(crate) fn discard_reply(&mut self, entry: u64) {
        let _waiting = self.take_reply(entry);
    }

    fn reply_key(&self, entry: u64) -> Option<CallKey> {
        Some(self.effect_replies.get(&entry)?.key)
    }

    fn next_deadline(&self) -> Option<Wall> {
        let mut earliest = None;
        for (_, waiting) in &self.effect_replies {
            earliest = Some(match earliest {
                Some(previous) if previous < waiting.deadline => previous,
                Some(_) | None => waiting.deadline,
            });
        }
        earliest
    }

    fn due_replies(&self, wall: Wall, bound: u32) -> List<u64> {
        let mut due = List::with_capacity(bound);
        for (&entry, waiting) in &self.effect_replies {
            if waiting.deadline <= wall {
                due.push(entry).expect("bounded replies");
            }
        }
        due
    }
}

enum Making {
    Projection { goal: u64, entry: Option<u64> },
    Call { to: ReplyTo, key: CallKey, deadline: Wall },
    Accept { to: ReplyTo, key: Option<CallKey>, proposal: Box<tasks::Proposal>, by: tasks::Party },
    Procedure { task: u64, step: u64, entry: Option<u64> },
}

impl Making {
    fn task(&self) -> u64 {
        match self {
            Self::Projection { goal, .. } => *goal,
            Self::Call { key, .. } => key.task,
            Self::Accept { proposal, .. } => proposal.proposer,
            Self::Procedure { task, .. } => *task,
        }
    }
}

/// A real procedure step awaiting the task child's proposal admission.
#[derive(Clone, Copy, Hash, Debug)]
pub(crate) struct ProcedureProposal {
    pub task: u64,
    pub step: u64,
    pub connector: u16,
    pub proposal: u64,
}

#[derive(Hash, Debug)]
pub(crate) enum Flight {
    Describing(Option<Describing>),
    Judging(Option<Judging>),
}

#[derive(Hash, Debug)]
pub(crate) struct Describing {
    connector: u16,
    origin: EffectOrigin,
}

#[derive(Hash, Debug)]
pub(crate) struct Judging {
    request: Describing,
    description: Box<connector::EffectDescription>,
    judges: List<authority::Judge>,
    given: List<authority::Given>,
}

impl Flight {
    pub(crate) fn inspection_owner(&self) -> Option<u64> {
        let origin = match self {
            Self::Describing(request) => &request.as_ref()?.origin,
            Self::Judging(judging) => &judging.as_ref()?.request.origin,
        };
        match origin {
            // Final projection effects can outlive the goal they describe.
            EffectOrigin::Projection { .. } => None,
            EffectOrigin::Call { .. }
            | EffectOrigin::Propose { .. }
            | EffectOrigin::Accept { .. }
            | EffectOrigin::Procedure { .. } => Some(origin.task()),
        }
    }
}

#[derive(Hash, Debug)]
struct Waiting {
    to: ReplyTo,
    key: CallKey,
    deadline: Wall,
}

fn save(core: &Core, out: &mut Queue<Output>, key: CallKey, part: CallPart) {
    out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Call(CallRecord {
        key,
        part,
        settled: core.calls.settled(key).cloned(),
    }))))));
}

fn answer(core: &mut Core, out: &mut Queue<Output>, to: ReplyTo, key: CallKey, part: CallPart) {
    if !claim_current(core, key) {
        core.calls.release_pending_call(key);
        return;
    }
    if core.decide_pending_call(key, part.clone()) {
        save(core, out, key, part.clone());
        out.push(Output::Port(Request::Held(Peer::Hosting(Assemble::Answer {
            to,
            key,
            part,
            executors: Box::new([]),
        }))));
    }
}

fn effect_project(
    tasks: &tasks::Domain,
    projections: &Map<u64, Box<crate::Projection>>,
    origin: &EffectOrigin,
) -> Option<u32> {
    if let EffectOrigin::Accept { proposal, .. } = origin {
        Some(proposal.project)
    } else {
        project_of(tasks, projections, origin.task())
    }
}

fn task_project(core: &Core, task: u64) -> Option<u32> {
    project_of(&core.tasks, core.effects.projections(), task)
}

fn project_of(tasks: &tasks::Domain, projections: &Map<u64, Box<crate::Projection>>, task: u64) -> Option<u32> {
    if let Some(row) = tasks.task(task) {
        Some(row.project)
    } else {
        match projections.get(&task) {
            Some(state) => Some(state.goal.project),
            None => None,
        }
    }
}

pub(crate) fn effect_roster(core: &Core, project: Option<u32>) -> Option<contract::settings::Roster> {
    if let Some(project) = project { Some(crate::settings::facts::roster(core, project)) } else { None }
}

fn drop_staged(core: &mut Core, out: &mut Queue<Output>, number: u16, owner: Token, task: u64) {
    drop_effect(out, number, owner, effect_roster(core, task_project(core, task)));
    core.flights.reclaim(Id::from_token(owner));
}
fn drop_effect(out: &mut Queue<Output>, number: u16, owner: Token, roster: Option<contract::settings::Roster>) {
    drop_with(out, number, owner, roster, connector::EffectRefusal::Unavailable);
}
fn drop_with(
    out: &mut Queue<Output>,
    number: u16,
    owner: Token,
    roster: Option<contract::settings::Roster>,
    why: connector::EffectRefusal,
) {
    out.push(Output::Port(Request::Ask(
        contract::Connector(number),
        contract::Ask::Effects(contract::effects::Ask::Drop {
            owner,
            answer: authority::Answer::Refuse,
            findings: Box::new([]),
            why,
            roster,
        }),
    )));
}

#[expect(clippy::too_many_lines, reason = "all origins are fenced before the connector is asked for a description")]
pub(crate) fn start(
    core: &mut Core,
    env: &Env<Limits>,
    owner: Token,
    number: u16,
    origin: EffectOrigin,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    let id = Id::from_token(owner);
    let Some(Continuation::EffectStaging) = core.flights.get(id) else {
        return out;
    };
    let connector = contract::Connector(number);
    match origin {
        origin @ EffectOrigin::Projection { .. } => {
            if !origin_current(core, number, &origin) {
                drop_staged(core, &mut out, number, owner, origin.task());
                return out;
            }
            start_flight(core, id, number, origin);
        }
        EffectOrigin::Propose { to, key, reason, as_holder } => {
            return propose_start(core, id, number, Proposing { to, key, reason, as_holder });
        }
        EffectOrigin::Accept { to, key, proposal, by } => {
            if !begin_acceptance(core, key, &proposal) {
                core.flights.reclaim(id);
                return out;
            }
            let ask = contract::effects::Ask::DescribeProposal {
                owner,
                proposal: proposal.number,
                call: proposal_call(&proposal),
            };
            start_flight(core, id, number, EffectOrigin::Accept { to, key, proposal, by });
            out.push(Output::Port(Request::Ask(connector, contract::Ask::Effects(ask))));
            return out;
        }
        EffectOrigin::Call { to, key, deadline } => {
            if !core.current_proof(key.task, key.attempt) {
                drop_staged(core, &mut out, number, owner, key.task);
                return out;
            }
            match core.calls.decision(key) {
                Some(CallPart::Effect {
                    entry,
                    deadline: due,
                    outcome: None | Some(connector::OutboxOutcome::Uncertain | connector::OutboxOutcome::Held { .. }),
                    ..
                }) if env.wall < *due => {
                    let entry = *entry;
                    let due = *due;
                    core.effects.wait_for_reply(entry, to, key, due);
                    drop_staged(core, &mut out, number, owner, key.task);
                    return out;
                }
                Some(part) => {
                    let answer = Assemble::Answer { to, key, part: part.clone(), executors: Box::new([]) };
                    out.push(Output::Port(Request::Held(Peer::Hosting(answer))));
                    drop_staged(core, &mut out, number, owner, key.task);
                    return out;
                }
                None => {}
            }
            if core.counters.deployment().calls == u64::MAX || !core.calls.reserve_call(key, CallHolder::Routed) {
                let answer = Assemble::Effect { to, key, part: CallPart::Unavailable };
                out.push(Output::Port(Request::Now(Peer::Hosting(answer))));
                drop_staged(core, &mut out, number, owner, key.task);
                return out;
            }
            if let Some(part) = core.authorize_tool(key, ToolKind::Effect) {
                answer(core, &mut out, to, key, part);
                drop_staged(core, &mut out, number, owner, key.task);
                return out;
            }
            start_flight(core, id, number, EffectOrigin::Call { to, key, deadline });
        }
        EffectOrigin::Procedure { task, step, entry } => {
            let valid = match core.tasks.task(task) {
                Some(row) => {
                    row.phase == tasks::Phase::Active(tasks::Active::Due)
                        && row.attempt.checked_add(1) == Some(step)
                        && match row.executor() {
                            tasks::Executor::Procedure { connector, .. } => connector == number,
                            tasks::Executor::Agent { .. }
                            | tasks::Executor::Person(_)
                            | tasks::Executor::Job { .. } => false,
                        }
                }
                None => false,
            };
            let numbered = match entry {
                Some(number) => number != 0 && number <= core.counters.deployment().connector_rows,
                None => true,
            };
            if !valid || !numbered {
                drop_with(
                    &mut out,
                    number,
                    owner,
                    effect_roster(core, task_project(core, task)),
                    connector::EffectRefusal::Obsolete,
                );
                core.flights.reclaim(id);
                return out;
            }
            start_flight(core, id, number, EffectOrigin::Procedure { task, step, entry });
        }
    }
    let ask = contract::effects::Ask::Describe { owner };
    out.push(Output::Port(Request::Ask(connector, contract::Ask::Effects(ask))));
    out
}

fn proposal_call(proposal: &tasks::Proposal) -> Option<CallKey> {
    if let tasks::ProposalAction::Effect { attempt, completion, position, .. } = &proposal.action {
        Some(CallKey { task: proposal.proposer, attempt: *attempt, completion: *completion, position: *position })
    } else {
        None
    }
}

fn begin_acceptance(core: &mut Core, key: Option<CallKey>, proposal: &tasks::Proposal) -> bool {
    if let Some(key) = key
        && core.calls.owner(key) != Some(CallHolder::Routed)
    {
        return false;
    }
    if acceptance_current(core, key, proposal) {
        return true;
    }
    if let Some(key) = key {
        core.calls.release_pending_call(key);
    }
    false
}

fn propose_start(core: &mut Core, id: Id<Continuation>, number: u16, proposing: Proposing) -> Queue<Output> {
    let owner = id.token();
    let Proposing { to, key, reason, as_holder } = proposing;
    let mut out = Queue::uncapped();
    if !core.current_proof(key.task, key.attempt) {
        drop_staged(core, &mut out, number, owner, key.task);
        return out;
    }
    if let Some(part) = core.calls.decision(key) {
        out.push(Output::Port(Request::Held(Peer::Hosting(Assemble::Answer {
            to,
            key,
            part: part.clone(),
            executors: Box::new([]),
        }))));
        drop_staged(core, &mut out, number, owner, key.task);
        return out;
    }
    if core.counters.deployment().calls == u64::MAX || !core.calls.reserve_call(key, CallHolder::Routed) {
        out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::Effect { to, key, part: CallPart::Unavailable }))));
        drop_staged(core, &mut out, number, owner, key.task);
        return out;
    }
    if let Some(part) = core.authorize_tool(key, ToolKind::Propose) {
        answer(core, &mut out, to, key, part);
        drop_staged(core, &mut out, number, owner, key.task);
        return out;
    }
    start_flight(core, id, number, EffectOrigin::Propose { to, key, reason, as_holder });
    out.push(Output::Port(Request::Ask(
        contract::Connector(number),
        contract::Ask::Effects(contract::effects::Ask::Describe { owner }),
    )));
    out
}

fn start_flight(core: &mut Core, id: Id<Continuation>, connector: u16, origin: EffectOrigin) {
    // The start path retains this slot until it either drops or advances it.
    core.flights.begin_effect(id, Flight::Describing(Some(Describing { connector, origin })));
}

fn describing(flights: &mut Flights, id: Id<Continuation>) -> Option<(&mut Flight, Describing)> {
    let Continuation::Effect { route } = flights.get_mut(id)? else { return None };
    let route = route.as_mut();
    let request = match route {
        Flight::Describing(request) => request.take()?,
        Flight::Judging(_) => return None,
    };
    Some((route, request))
}

pub(crate) fn up(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    source: u16,
    event: contract::effects::Up,
) -> Queue<Output> {
    use crate::judgements::Subject;
    let mut out = Queue::uncapped();
    match event {
        contract::effects::Up::ProjectRoster { .. } => unreachable!("project rosters are answered by the engine port"),
        contract::effects::Up::EntryNumbers(_) => unreachable!("entry numbering is handled at the connector entrance"),
        contract::effects::Up::Busy { owner } => {
            core.decision.judgements_mut().answered(source, Subject::Describe(owner));
            describe_busy(core, env, work, &mut out, owner);
        }
        contract::effects::Up::Refused { owner } => {
            core.decision.judgements_mut().answered(source, Subject::Describe(owner));
            describe_refused(core, env, work, &mut out, owner);
        }
        contract::effects::Up::Described { owner, description } => {
            core.decision.judgements_mut().answered(source, Subject::Describe(owner));
            described(core, env, work, &mut out, owner, description);
        }
        contract::effects::Up::Verdict { owner, judge, verdict, at, guarded, state } => {
            core.decision.judgements_mut().answered(source, Subject::Verdict(owner, judge));
            let id = Id::from_token(owner);
            let answer = authority::Given { judge, verdict, at, state };
            if let Some(judging) = judged(core, &env.limits, id, answer, guarded) {
                core.flights.reclaim(id);
                complete(core, env, work, &mut out, owner, judging);
            }
        }
        contract::effects::Up::Outbox { entry, task, outcome, account } => {
            settled(core, work, &mut out, source, entry, task, outcome);
            let procedure = match core.tasks.task(task) {
                Some(row) => match row.executor() {
                    tasks::Executor::Procedure { .. } => true,
                    tasks::Executor::Agent { .. } | tasks::Executor::Person(_) | tasks::Executor::Job { .. } => false,
                },
                None => false,
            };
            if let Some(up) = core.outbox_outcome(task, source, entry, outcome, procedure, account) {
                work.push(Work::Connector(source, up));
            }
        }
        contract::effects::Up::Closed { task } => {
            closed(core, &env.limits, work, task, source);
        }
        contract::effects::Up::Owner { request } => {
            let owner = core.flights.effect_owner();
            out.push(Output::Port(Request::Ask(
                contract::Connector(source),
                contract::Ask::Effects(contract::effects::Ask::Owner { request, owner }),
            )));
        }
        contract::effects::Up::Start { owner, origin } => {
            return start(core, env, owner, source, origin);
        }
        contract::effects::Up::Released { task } => {
            return crate::routing::connectors::task_event(core, env, work, tasks::Event::Settled { task });
        }
    }
    out
}

fn judged(
    core: &mut Core,
    limits: &Limits,
    id: Id<Continuation>,
    answer: authority::Given,
    guarded: bool,
) -> Option<Judging> {
    let Some(Continuation::Effect { route }) = core.flights.get_mut(id) else { return None };
    let slot = match route.as_mut() {
        Flight::Judging(slot) => slot,
        Flight::Describing(_) => return None,
    };
    let judging = slot.as_mut()?;
    for given in &judging.given {
        if given.judge == answer.judge {
            return None;
        }
    }
    if !judging.judges.as_slice().contains(&answer.judge) {
        return None;
    }
    let description = &mut judging.description;
    if guarded
        && answer.state == description.effect.state
        && answer.judge.connector == description.connector
        && !description.effect.guards.contains(&answer.judge)
    {
        let mut guards = List::with_capacity(limits.authority.facts);
        for guard in &description.effect.guards {
            guards.push(*guard).expect("admitted guards");
        }
        if guards.len() < limits.authority.facts {
            guards.push(answer.judge).expect("one guard per asked judge");
        }
        description.effect.guards = guards.into_boxed();
    }
    judging.given.push(answer).expect("one verdict per judge");
    if judging.given.len() == judging.judges.len() { slot.take() } else { None }
}

pub(crate) fn projection_outbox(
    core: &mut Core,
    work: &mut Queue<Work>,
    connector: u16,
    entry: u64,
    outcome: connector::OutboxOutcome,
) {
    if core.config.connectors().contains(&connector) && entry != 0 && entry <= core.counters.deployment().connector_rows
    {
        settle_writers(core, work, entry, None, outcome);
    }
}

pub(crate) fn resource(
    core: &mut Core,
    limits: &Limits,
    work: &mut Queue<Work>,
    project: u32,
    name: tasks::Name,
    role: connector::ResourceRole,
    hold: connector::HoldKind,
) {
    resources::role(core, limits, project, name.clone(), role);
    let access = resources::task_access(role);
    work.push(Work::Tasks(tasks::Event::ResourceAccess { project, name: name.clone(), access }));
    if let connector::HoldKind::Pooled { slots, .. } = hold {
        work.push(Work::Tasks(tasks::Event::Slots { pool: name.clone(), slots }));
    }
    work.push(Work::Tasks(tasks::Event::Resource { name, hold: resources::hold_kind(hold) }));
}

pub(crate) fn adopted(
    core: &mut Core,
    limits: &Limits,
    project: u32,
    name: tasks::Name,
    role: connector::AdoptionRole,
    home: bool,
) {
    if core.config.connectors().contains(&name.connector) && tasks::valid_name(&limits.tasks, &name) {
        core.effects.adopt(project, name, role, home);
        core.touch_project_objects(project);
    }
}

fn describe_busy(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, out: &mut Queue<Output>, owner: Token) {
    let id = Id::from_token(owner);
    if let Some((_, flight)) = describing(&mut core.flights, id) {
        core.flights.reclaim(id);
        drop_with(
            out,
            flight.connector,
            owner,
            effect_roster(core, effect_project(&core.tasks, core.effects.projections(), &flight.origin)),
            connector::EffectRefusal::Capacity,
        );
        if !origin_current(core, flight.connector, &flight.origin) {
            discard_origin(core, &flight.origin);
            return;
        }
        match flight.origin {
            EffectOrigin::Call { to, key, .. } | EffectOrigin::Propose { to, key, .. } => {
                core.calls.release_pending_call(key);
                out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::Effect {
                    to,
                    key,
                    part: CallPart::Unavailable,
                }))));
            }
            EffectOrigin::Accept { to, key, .. } => {
                accept_refused(core, work, out, to, key, authority::Answer::Wait, None);
            }
            EffectOrigin::Projection { goal, .. } => projection_refused(core, env, work, goal),
            EffectOrigin::Procedure { task, step, .. } => procedure_wait(core, work, task, step),
        }
    }
}

fn describe_refused(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, out: &mut Queue<Output>, owner: Token) {
    let id = Id::from_token(owner);
    if let Some((_, flight)) = describing(&mut core.flights, id) {
        core.flights.reclaim(id);
        drop_with(
            out,
            flight.connector,
            owner,
            effect_roster(core, effect_project(&core.tasks, core.effects.projections(), &flight.origin)),
            connector::EffectRefusal::Description,
        );
        if !origin_current(core, flight.connector, &flight.origin) {
            discard_origin(core, &flight.origin);
            return;
        }
        match flight.origin {
            EffectOrigin::Call { to, key, .. } | EffectOrigin::Propose { to, key, .. } => answer(
                core,
                out,
                to,
                key,
                CallPart::EffectDenied { answer: authority::Answer::Refuse, findings: Box::new([]) },
            ),
            EffectOrigin::Accept { to, key, .. } => {
                accept_refused(core, work, out, to, key, authority::Answer::Refuse, None);
            }
            EffectOrigin::Projection { goal, .. } => projection_refused(core, env, work, goal),
            EffectOrigin::Procedure { task, step, entry: _ } => procedure_wait(core, work, task, step),
        }
    }
}

fn closed(core: &mut Core, limits: &Limits, work: &mut Queue<Work>, task: u64, connector: u16) {
    if core.effects.connector_closed(task, connector) {
        core.touch_task_number(limits, task);
        if !core.effects.awaiting_close(task) {
            work.push(Work::Tasks(tasks::Event::EffectsSettled { task }));
        }
    }
}

fn described(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    owner: Token,
    description: Box<connector::EffectDescription>,
) {
    if core.config.effect_kind(description.effect.connector, description.effect.kind).is_none() {
        describe_refused(core, env, work, out, owner);
        return;
    }
    let id = Id::from_token(owner);
    let Some((slot, request)) = describing(&mut core.flights, id) else { return };
    let mut judging = Judging {
        request,
        description,
        judges: List::with_capacity(env.limits.authority.facts),
        given: List::with_capacity(env.limits.authority.facts),
    };
    let proposed = match judging.request.origin {
        EffectOrigin::Propose { .. } => true,
        EffectOrigin::Projection { .. }
        | EffectOrigin::Call { .. }
        | EffectOrigin::Procedure { .. }
        | EffectOrigin::Accept { .. } => false,
    };
    let project = effect_project(&core.tasks, core.effects.projections(), &judging.request.origin).unwrap_or(0);
    if !proposed
        && let Some(judges) = authority::needed_judges(&core.authority, project, &judging.description.effect)
        && judges.len() <= env.limits.authority.facts
    {
        for judge in &judges {
            judging.judges.push(*judge).expect("bounded judges");
        }
    }
    if judging.judges.is_empty() {
        core.flights.reclaim(id);
        complete(core, env, work, out, owner, judging);
        return;
    }
    let effect = &judging.description.effect;
    let roster = crate::settings::facts::people_roster(&core.people, project);
    let mut resources = List::with_capacity(
        u32::try_from(effect.additional.len()).expect("bounded resources").checked_add(1).expect("effect resources"),
    );
    resources.push(effect.name.clone()).expect("first resource");
    for resource in &effect.additional {
        resources.push(resource.name.clone()).expect("additional resource");
    }
    for judge in &judging.judges {
        out.push(Output::Port(Request::Ask(
            contract::Connector(judge.connector),
            contract::Ask::Effects(contract::effects::Ask::Judge {
                owner,
                judge: *judge,
                state: effect.state,
                resources: resources.as_slice().into(),
                roster: roster.clone(),
            }),
        )));
    }
    *slot = Flight::Judging(Some(judging));
}

#[expect(
    clippy::too_many_lines,
    reason = "one effect decision checks authority and the whole writer set before allocating its entry"
)]
fn complete(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    owner: Token,
    judging: Judging,
) {
    let Judging { request: flight, description, given, .. } = judging;
    let project = effect_project(&core.tasks, core.effects.projections(), &flight.origin);
    if !origin_current(core, flight.connector, &flight.origin) {
        discard_origin(core, &flight.origin);
        drop_with(out, flight.connector, owner, effect_roster(core, project), connector::EffectRefusal::Obsolete);
        return;
    }
    let origin = match flight.origin {
        EffectOrigin::Propose { to, key, reason, as_holder } => {
            complete_proposal(
                core,
                env,
                work,
                out,
                Described { owner, number: flight.connector, description: *description },
                Proposing { to, key, reason, as_holder },
            );
            return;
        }
        EffectOrigin::Projection { goal, entry } => Making::Projection { goal, entry },
        EffectOrigin::Call { to, key, deadline } => Making::Call { to, key, deadline },
        EffectOrigin::Accept { to, key, proposal, by } => Making::Accept { to, key, proposal, by },
        EffectOrigin::Procedure { task, step, entry } => Making::Procedure { task, step, entry },
    };
    let mut findings = Queue::uncapped();
    let mut checked = check(core, env, &origin, &description, given.as_slice(), &mut findings);
    if flight.connector != description.connector {
        checked = authority::Answer::Refuse;
    }
    if checked == authority::Answer::Allow && !writers_ready(core, env, &origin, &description) {
        checked = authority::Answer::Wait;
    }
    let kind = core.config.effect_kind(description.effect.connector, description.effect.kind).expect("described kind");
    // A hard refusal outranks keeping, which only defers the effect.
    if kind.waits_for_dependencies && checked != authority::Answer::Refuse {
        let task = match &origin {
            Making::Call { key, .. } => Some(key.task),
            Making::Procedure { task, .. } => Some(*task),
            Making::Accept { proposal, .. } => Some(proposal.proposer),
            Making::Projection { .. } => None,
        };
        if let Some(task) = task
            && let Some(problem) = core.tasks.waiting_effect_problem(task)
        {
            drop_with(
                out,
                flight.connector,
                owner,
                effect_roster(core, project),
                connector::EffectRefusal::Dependencies,
            );
            match origin {
                Making::Call { to, key, .. } => answer(core, out, to, key, CallPart::EffectRefused(problem)),
                Making::Procedure { task, step, .. } => {
                    crate::routing::effect::procedure::append_problem(core, task, step, problem, out);
                }
                Making::Accept { to, key, .. } => match key {
                    Some(key) => answer(core, out, to, key, CallPart::ProposalRefused(problem)),
                    None => {
                        let outcome = crate::routing::refusals::person_problem_refusal(core, problem);
                        work.push(Work::People(jig_domain_people::Event::Decided {
                            request: to.into_token(),
                            outcome,
                        }));
                    }
                },
                Making::Projection { .. } => {}
            }
            return;
        }
    }
    if checked == authority::Answer::Propose {
        match &origin {
            Making::Procedure { task, step, entry: None } => {
                procedure_propose(
                    core,
                    env,
                    work,
                    out,
                    owner,
                    ProcedureCall { task: *task, step: *step, connector: flight.connector },
                    &description,
                );
                return;
            }
            Making::Projection { .. }
            | Making::Call { .. }
            | Making::Accept { .. }
            | Making::Procedure { entry: Some(_), .. } => {}
        }
    }
    if checked != authority::Answer::Allow {
        let mut reasons = List::with_capacity(findings.len());
        for _ in 0..findings.len() {
            let finding = findings.pop().expect("finding count");
            reasons.push(finding).expect("finding bound");
            findings.push(finding);
        }
        out.push(Output::Port(Request::Ask(
            contract::Connector(flight.connector),
            contract::Ask::Effects(contract::effects::Ask::Drop {
                owner,
                answer: checked,
                findings: reasons.into_boxed(),
                roster: effect_roster(core, project),
                why: if flight.connector == description.connector {
                    connector::EffectRefusal::Authority
                } else {
                    connector::EffectRefusal::Description
                },
            }),
        )));
        match origin {
            Making::Call { to, key, .. } => {
                let mut reasons = List::with_capacity(findings.len());
                for _ in 0..findings.len() {
                    reasons.push(findings.pop().expect("finding count")).expect("finding room");
                }
                let part = CallPart::EffectDenied { answer: checked, findings: reasons.into_boxed() };
                if checked == authority::Answer::Wait {
                    core.calls.release_pending_call(key);
                    out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::Effect { to, key, part }))));
                } else {
                    answer(core, out, to, key, part);
                }
            }
            Making::Accept { to, key, proposal, by } => {
                let refusal = match by {
                    tasks::Party::Person(person) if !findings.is_empty() => {
                        let role = core.people.role(person, proposal.project).expect("accepted party's role");
                        let (_, pool) = core.person_pool(proposal.project, person);
                        let ask = authority::PersonAsk {
                            project: proposal.project,
                            role: role.number(),
                            pool: crate::translate::authority_numbers(pool),
                            tasks_left: env.limits.tasks.tree_tasks,
                            request: authority::PersonRequest::Accept(authority::Action::Effect(
                                description.effect.clone(),
                            )),
                        };
                        Some(core.request_refusal(&ask, checked, &mut findings))
                    }
                    tasks::Party::Person(_) | tasks::Party::Task(_) | tasks::Party::Deployment { .. } => None,
                };
                accept_refused(core, work, out, to, key, checked, refusal);
            }
            Making::Projection { goal, .. } => projection_refused(core, env, work, goal),
            Making::Procedure { task, step, entry: _ } => procedure_wait(core, work, task, step),
        }
        return;
    }
    let needs_entry = match origin {
        Making::Call { .. }
        | Making::Accept { .. }
        | Making::Procedure { entry: None, .. }
        | Making::Projection { entry: None, .. } => true,
        Making::Procedure { entry: Some(_), .. } | Making::Projection { entry: Some(_), .. } => false,
    };
    if !acceptance_room(core, &origin) || (needs_entry && core.counters.next_connector_candidate().is_none()) {
        drop_with(out, flight.connector, owner, effect_roster(core, project), connector::EffectRefusal::Capacity);
        match origin {
            Making::Call { to, key, .. } => {
                core.calls.release_pending_call(key);
                out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::Effect {
                    to,
                    key,
                    part: CallPart::Unavailable,
                }))));
            }
            Making::Accept { to, key, .. } => {
                accept_refused(core, work, out, to, key, authority::Answer::Refuse, None);
            }
            Making::Projection { goal, .. } => projection_refused(core, env, work, goal),
            Making::Procedure { task, step, .. } => procedure_wait(core, work, task, step),
        }
        return;
    }
    charge(core, work, &origin, description.effect.price);
    let entry = match &origin {
        Making::Procedure { entry: Some(entry), .. } | Making::Projection { entry: Some(entry), .. } => *entry,
        Making::Call { .. }
        | Making::Accept { .. }
        | Making::Procedure { entry: None, .. }
        | Making::Projection { entry: None, .. } => {
            fresh(&mut core.counters, Family::ConnectorRow).expect("effect entry counter admitted")
        }
    };
    let task = origin.task();
    for resource in held_resources(core, &description) {
        work.push(Work::Tasks(tasks::Event::EffectInFlight {
            reply_to: ReplyTo::new(core.flights.internal(crate::routing::flight::Internal::EffectInFlight)),
            task,
            resource,
            entry,
        }));
    }
    let purpose = complete_accept(core, work, out, origin, flight.connector, entry, description.purpose);
    let key =
        EffectKey { deployment: core.counters.deployment().id, task, origin: purpose, purpose: description.purpose };
    let roster = effect_roster(core, project);
    let project = match core.tasks.task(task) {
        Some(row) => Some(row.project),
        None => None,
    };
    out.push(Output::Port(Request::Ask(
        contract::Connector(flight.connector),
        contract::Ask::Effects(contract::effects::Ask::Keep { owner, entry, task, key, project, roster }),
    )));
    out.push(Output::Port(Request::Held(Peer::Connector(
        contract::Connector(flight.connector),
        contract::Released::Make { entry },
    ))));
}

fn acceptance_room(core: &Core, origin: &Making) -> bool {
    match origin {
        Making::Accept { proposal, .. } => {
            core.counters.deployment().messages != u64::MAX
                && match core.tasks.task(proposal.proposer) {
                    Some(row) => row.revision != u64::MAX,
                    None => false,
                }
        }
        Making::Projection { .. } | Making::Call { .. } | Making::Procedure { .. } => true,
    }
}

fn discard_origin(core: &mut Core, origin: &EffectOrigin) {
    match origin {
        EffectOrigin::Call { key, .. } | EffectOrigin::Propose { key, .. } => {
            core.calls.release_pending_call(*key);
        }
        EffectOrigin::Accept { key, .. } => {
            if let Some(key) = key {
                core.calls.release_pending_call(*key);
            }
        }
        EffectOrigin::Projection { .. } | EffectOrigin::Procedure { .. } => {}
    }
}

/// Slots apply only to resources the hub knows are held. Shared resources use
/// their connector's declared recovery protocol instead (`domain/tasks/holds.md`, 3).
fn held_resources(core: &Core, description: &connector::EffectDescription) -> Box<[tasks::Name]> {
    let count = u32::try_from(description.effect.additional.len()).expect("bounded effect resources");
    let mut names = List::with_capacity(count.checked_add(1).expect("effect resources fit"));
    let first = tasks::Name { connector: description.connector, path: description.effect.name.segments.clone() };
    if core.tasks.holder(&first).is_some() {
        names.push(first).expect("effect resource room");
    }
    for resource in &description.effect.additional {
        let name = tasks::Name { connector: description.connector, path: resource.name.segments.clone() };
        if core.tasks.holder(&name).is_some() {
            names.push(name).expect("effect resource room");
        }
    }
    names.into_boxed()
}

fn writers_ready(core: &Core, env: &Env<Limits>, origin: &Making, description: &connector::EffectDescription) -> bool {
    let existing = match origin {
        Making::Procedure { entry, .. } | Making::Projection { entry, .. } => *entry,
        Making::Call { .. } | Making::Accept { .. } => None,
    };
    for resource in held_resources(core, description) {
        if !core.tasks.effect_writer_ready(&env.limits.tasks, origin.task(), &resource, existing) {
            return false;
        }
    }
    true
}

fn origin_current(core: &Core, connector: u16, origin: &EffectOrigin) -> bool {
    match origin {
        EffectOrigin::Projection { goal, entry } => {
            core.config.connectors().contains(&connector)
                && match core.tasks.task(*goal) {
                    Some(row) => row.tracked.is_some() || core.effects.projections().contains_key(goal),
                    None => core.effects.projections().contains_key(goal),
                }
                && match entry {
                    Some(number) => *number != 0 && *number <= core.counters.deployment().connector_rows,
                    None => true,
                }
        }
        EffectOrigin::Call { key, .. } | EffectOrigin::Propose { key, .. } => claim_current(core, *key),
        EffectOrigin::Procedure { task, step, .. } => match core.tasks.task(*task) {
            Some(row) => {
                row.phase == tasks::Phase::Active(tasks::Active::Due)
                    && row.attempt.checked_add(1) == Some(*step)
                    && match row.executor() {
                        tasks::Executor::Procedure { connector: number, .. } => number == connector,
                        tasks::Executor::Agent { .. } | tasks::Executor::Person(_) | tasks::Executor::Job { .. } => {
                            false
                        }
                    }
            }
            None => false,
        },
        EffectOrigin::Accept { proposal, key, .. } => acceptance_current(core, *key, proposal),
    }
}

fn acceptance_current(core: &Core, key: Option<CallKey>, proposal: &tasks::Proposal) -> bool {
    core.tasks.proposal(proposal.proposer, proposal.number).as_ref() == Some(proposal)
        && match key {
            Some(key) => claim_current(core, key),
            None => true,
        }
}

fn claim_current(core: &Core, key: CallKey) -> bool {
    core.current_proof(key.task, key.attempt)
        && match core.tasks.task(key.task) {
            Some(row) => match row.phase {
                tasks::Phase::Active(tasks::Active::Claimed { attempt } | tasks::Active::Running { attempt }) => {
                    attempt == key.attempt
                }
                tasks::Phase::Active(
                    tasks::Active::Idle
                    | tasks::Active::Due
                    | tasks::Active::Preparing
                    | tasks::Active::BackingOff { .. },
                )
                | tasks::Phase::Waiting
                | tasks::Phase::Closing(_)
                | tasks::Phase::Held { .. }
                | tasks::Phase::Ended(_) => false,
            },
            None => false,
        }
}

fn charge(core: &mut Core, work: &mut Queue<Work>, origin: &Making, price: Option<u64>) {
    if let Some(maximum) = price {
        let funder = match origin {
            Making::Projection { .. } => return,
            Making::Call { key, .. } => tasks::Funder::Task(key.task),
            Making::Procedure { task, .. } => core.procedure_effect_funder(*task).unwrap_or(tasks::Funder::Task(*task)),
            Making::Accept { proposal, by, .. } => match *by {
                tasks::Party::Task(task) => tasks::Funder::Task(task),
                tasks::Party::Person(person) => {
                    let (period, pool) = core.open_person_pool(proposal.project, person);
                    if let Some(event) = period {
                        work.push(Work::Tasks(event));
                    }
                    if let Some(event) = pool {
                        work.push(Work::Tasks(event));
                    }
                    tasks::Funder::Pool { project: proposal.project, person, period: core.period(proposal.project) }
                }
                tasks::Party::Deployment { .. } => unreachable!("authenticated effect accepter"),
            },
        };
        work.push(Work::Tasks(tasks::Event::ChargeEffect { funder, maximum }));
    }
}

fn complete_accept(
    core: &mut Core,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    origin: Making,
    number: u16,
    entry: u64,
    purpose: u64,
) -> EffectPurpose {
    let (to, key, proposal, by) = match origin {
        Making::Call { to, key, deadline } => {
            let part = CallPart::Effect { connector: number, entry, deadline, outcome: None };
            let decided = core.decide_pending_call(key, part.clone());
            assert!(decided, "named call {key:?} keeps its current claim while accepting the effect");
            save(core, out, key, part);
            core.effects.wait_for_reply(entry, to, key, deadline);
            return EffectPurpose::Call { attempt: key.attempt, completion: key.completion, position: key.position };
        }
        Making::Accept { to, key, proposal, by } => (to, key, proposal, by),
        Making::Projection { .. } => return EffectPurpose::Projection { purpose },
        Making::Procedure { task, step, entry: _ } => {
            procedure_wait(core, work, task, step);
            return EffectPurpose::Procedure { purpose };
        }
    };
    let purpose = match proposal.action {
        tasks::ProposalAction::Effect { attempt, completion, position, .. } => {
            EffectPurpose::Call { attempt, completion, position }
        }
        tasks::ProposalAction::ProcedureEffect { purpose, .. } => EffectPurpose::Procedure { purpose },
        tasks::ProposalAction::Settings { .. }
        | tasks::ProposalAction::Batch(_)
        | tasks::ProposalAction::Amend { .. }
        | tasks::ProposalAction::Widen { .. }
        | tasks::ProposalAction::ReleasePlaced { .. }
        | tasks::ProposalAction::Release { .. } => unreachable!("accepted effect"),
    };
    let message = fresh(&mut core.counters, Family::Message).expect("acceptance message admitted");
    let token = to.into_token();
    let flight = match key {
        Some(key) => core.flights.fly_call(token, crate::RoutedCall::Decide { key, proposal: proposal.number }),
        None => {
            let person = match by {
                tasks::Party::Person(person) => person,
                tasks::Party::Task(_) | tasks::Party::Deployment { .. } => unreachable!("person accepter"),
            };
            core.flights.fly_person_proposal(crate::PersonProposalRoute::Deciding {
                request: token,
                proposer: proposal.proposer,
                proposal: proposal.number,
                by: person,
                moved: None,
                given: None,
            })
        }
    };
    let decided = tasks::Event::DecideProposal {
        reply_to: ReplyTo::new(flight),
        proposer: proposal.proposer,
        proposal: proposal.number,
        message: Some(message),
        by,
        decision: tasks::ProposalDecision::Accept,
    };
    work.push(Work::Tasks(decided));
    out.push(Output::Port(Request::Ask(
        contract::Connector(number),
        contract::Ask::Effects(contract::effects::Ask::DropProposal { proposal: proposal.number }),
    )));
    purpose
}

struct Described {
    owner: Token,
    number: u16,
    description: connector::EffectDescription,
}

fn complete_proposal(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    described: Described,
    proposing: Proposing,
) {
    let Described { owner, number, description } = described;
    let key = proposing.key;
    if number != description.connector || number != description.effect.connector {
        drop_effect(out, number, owner, effect_roster(core, task_project(core, key.task)));
        answer(
            core,
            out,
            proposing.to,
            key,
            CallPart::EffectDenied { answer: authority::Answer::Refuse, findings: Box::new([]) },
        );
        return;
    }
    let Some(needed) = authority::needs(&authority::Action::Effect(description.effect.clone())) else {
        drop_effect(out, number, owner, effect_roster(core, task_project(core, key.task)));
        answer(core, out, proposing.to, key, CallPart::Unavailable);
        return;
    };
    let mut staged_effect = Some((number, owner));
    let requests = crate::routing::named_propose(
        core,
        env,
        work,
        proposing,
        tasks::ProposalAction::Effect {
            connector: number,
            authority: crate::translate::task_authority(&needed),
            attempt: key.attempt,
            completion: key.completion,
            position: key.position,
            purpose: description.purpose,
        },
        &mut staged_effect,
    );
    let mut rows = requests;
    for _ in 0..rows.len() {
        out.push(rows.pop().expect("proposal output count"));
    }
    if staged_effect.is_some() {
        drop_effect(out, number, owner, effect_roster(core, task_project(core, key.task)));
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one origin dispatcher checks current policy and authenticated proposal holders"
)]
fn check(
    core: &Core,
    env: &Env<Limits>,
    origin: &Making,
    description: &connector::EffectDescription,
    given: &[authority::Given],
    findings: &mut Queue<authority::Finding>,
) -> authority::Answer {
    match origin {
        Making::Projection { goal, .. } => match core.tasks.task(*goal) {
            Some(row) => core.connector_goal_effect_admit(row.project, description, env.wall, given, findings),
            None => match core.effects.projections().get(goal) {
                Some(state) => {
                    core.connector_goal_effect_admit(state.goal.project, description, env.wall, given, findings)
                }
                None => authority::Answer::Refuse,
            },
        },
        Making::Call { key, .. } => core.connector_effect_admit(key.task, description, env.wall, given, findings),
        Making::Procedure { task, .. } => core.connector_effect_admit(*task, description, env.wall, given, findings),
        Making::Accept { proposal, by, .. } => {
            if core.tasks.proposal(proposal.proposer, proposal.number).as_ref() != Some(proposal) {
                return authority::Answer::Refuse;
            }

            let (number, needed, purpose) = match &proposal.action {
                tasks::ProposalAction::Effect { connector, authority, purpose, .. }
                | tasks::ProposalAction::ProcedureEffect { connector, authority, purpose, .. } => {
                    (*connector, authority, *purpose)
                }
                tasks::ProposalAction::Settings { .. }
                | tasks::ProposalAction::Batch(_)
                | tasks::ProposalAction::Amend { .. }
                | tasks::ProposalAction::Widen { .. }
                | tasks::ProposalAction::ReleasePlaced { .. }
                | tasks::ProposalAction::Release { .. } => return authority::Answer::Refuse,
            };
            let actual = authority::needs(&authority::Action::Effect(description.effect.clone()));
            if description.connector != number
                || description.purpose != purpose
                || actual != Some(crate::translate::tasks_authority(needed))
            {
                return authority::Answer::Refuse;
            }
            let current = match proposal.state {
                tasks::ProposalState::Pending { holder, .. } => holder,
                tasks::ProposalState::Accepted { .. }
                | tasks::ProposalState::Rejected { .. }
                | tasks::ProposalState::Withdrawn => return authority::Answer::Refuse,
            };
            match *by {
                tasks::Party::Task(task) => {
                    if current != tasks::ProposalHolder::Task(task) {
                        return authority::Answer::Refuse;
                    }
                    core.connector_effect_admit(task, description, env.wall, given, findings)
                }
                tasks::Party::Person(person) => {
                    let standing = match current {
                        tasks::ProposalHolder::Person(holder) => holder == person,
                        tasks::ProposalHolder::Policy { project, kind } => {
                            project == proposal.project
                                && kind == tasks::ProposalKind::Effect
                                && core.proposal_policy_standing(person, project, authority::ProposalKind::Effect)
                        }
                        tasks::ProposalHolder::Task(_) => false,
                    };
                    if !standing {
                        return authority::Answer::Refuse;
                    }
                    let Some(role) = core.people.role(person, proposal.project) else {
                        return authority::Answer::Refuse;
                    };
                    let pool = match core.tasks.funding(tasks::Funder::Pool {
                        project: proposal.project,
                        person,
                        period: core.period(proposal.project),
                    }) {
                        Some(pool) => pool.numbers,
                        None => tasks::Numbers {
                            budget: core.pool_budget(proposal.project, person),
                            spent: 0,
                            spent_below: 0,
                            reserved: 0,
                        },
                    };
                    let Some(policy) = core.authority.policy(proposal.project) else {
                        return authority::Answer::Refuse;
                    };
                    let mut acting = None;
                    for entry in &policy.roles {
                        if entry.number == role.number() {
                            acting = Some(entry.authority.clone());
                        }
                    }
                    let Some(authority) = acting else {
                        return authority::Answer::Refuse;
                    };
                    authority::check_effect(
                        &core.authority,
                        &authority::EffectAsk {
                            project: proposal.project,
                            authority,
                            numbers: crate::translate::authority_numbers(pool),
                            effect: resources::effect(core, proposal.project, description.effect.clone()),
                            now: env.wall,
                        },
                        given,
                        findings,
                    )
                }
                tasks::Party::Deployment { .. } => authority::Answer::Refuse,
            }
        }
    }
}

fn accept_refused(
    core: &mut Core,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    to: ReplyTo,
    key: Option<CallKey>,
    why: authority::Answer,
    refusal: Option<jig_domain_people::Refusal>,
) {
    match key {
        Some(key) => {
            if why == authority::Answer::Wait {
                core.calls.release_pending_call(key);
                out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::Effect {
                    to,
                    key,
                    part: CallPart::EffectDenied { answer: why, findings: Box::new([]) },
                }))));
            } else {
                answer(
                    core,
                    out,
                    to,
                    key,
                    CallPart::ProposalRefused(tasks::Problem {
                        task: Some(key.task),
                        why: tasks::Refusal::AuthorityShape,
                        blocked_by: None,
                        recipe: None,
                        capacity: None,
                        deferral: None,
                    }),
                );
            }
        }
        None => work.push(Work::People(jig_domain_people::Event::Decided {
            request: to.into_token(),
            outcome: if why == authority::Answer::Wait {
                jig_domain_people::Outcome::Again(jig_domain_people::Again::Busy)
            } else {
                jig_domain_people::Outcome::refused(refusal.unwrap_or(jig_domain_people::Refusal::Authority {
                    proposable: None,
                    lacking: jig_domain_people::Lack::Shape,
                }))
            },
        })),
    }
}

/// The core owns the Propose answer and chooses its nearest covering holder.
/// No Call identity is substituted for the procedure's genuine step/purpose.
pub(crate) fn procedure_propose(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    owner: Token,
    call: ProcedureCall,
    description: &connector::EffectDescription,
) {
    let ProcedureCall { task, step, connector } = call;
    let Some(context) = core.tasks.delegation(task) else {
        drop_with(
            out,
            connector,
            owner,
            effect_roster(core, task_project(core, task)),
            connector::EffectRefusal::Proposal,
        );
        return;
    };
    let Some(needed) = authority::needs(&authority::Action::Effect(description.effect.clone())) else {
        drop_with(
            out,
            connector,
            owner,
            effect_roster(core, task_project(core, task)),
            connector::EffectRefusal::Proposal,
        );
        procedure_wait(core, work, task, step);
        return;
    };
    let action = tasks::ProposalAction::ProcedureEffect {
        connector,
        authority: crate::translate::task_authority(&needed),
        step,
        purpose: description.purpose,
    };
    if core.proposal_admit_action(context.project, &action, env.wall).is_err()
        || core.flights.procedure_proposal_flights() >= env.limits.tasks.tasks
    {
        drop_with(
            out,
            connector,
            owner,
            effect_roster(core, task_project(core, task)),
            connector::EffectRefusal::Proposal,
        );
        procedure_wait(core, work, task, step);
        return;
    }
    let Some(holder) = core.proposal_holder(&env.limits, task, &action, false, None, env.wall) else {
        drop_with(
            out,
            connector,
            owner,
            effect_roster(core, task_project(core, task)),
            connector::EffectRefusal::Proposal,
        );
        procedure_wait(core, work, task, step);
        return;
    };
    if !crate::acts::bounds::proposal_has_recipient(core, holder) {
        drop_with(
            out,
            connector,
            owner,
            effect_roster(core, task_project(core, task)),
            connector::EffectRefusal::Proposal,
        );
        procedure_wait(core, work, task, step);
        return;
    }
    let Some(proposal) = fresh(&mut core.counters, Family::Message) else {
        drop_with(
            out,
            connector,
            owner,
            effect_roster(core, task_project(core, task)),
            connector::EffectRefusal::Proposal,
        );
        procedure_wait(core, work, task, step);
        return;
    };
    let token = core.flights.fly(crate::routing::flight::Flight::ProcedureProposal {
        owner,
        route: ProcedureProposal { task, step, connector, proposal },
    });
    work.push(Work::Tasks(tasks::Event::Propose {
        reply_to: ReplyTo::new(token),
        proposal: tasks::Proposal {
            number: proposal,
            proposer: task,
            project: context.project,
            action,
            // The effect request supplied no separate reason words.
            reason: Box::new([]),
            as_holder: false,
            state: tasks::ProposalState::Pending { holder, since: env.wall, holding: None },
        },
    }));
}

pub(crate) fn procedure_proposed(
    core: &mut Core,
    out: &mut Queue<Output>,
    token: Token,
    route: ProcedureProposal,
    admitted: bool,
) -> tasks::Event {
    if admitted {
        out.push(Output::Port(Request::Ask(
            contract::Connector(route.connector),
            contract::Ask::Effects(contract::effects::Ask::KeepProposal {
                owner: token,
                proposal: route.proposal,
                task: route.task,
                project: core.tasks.task(route.task).expect("proposer exists").project,
            }),
        )));
    } else {
        drop_effect(out, route.connector, token, effect_roster(core, task_project(core, route.task)));
    }
    tasks::Event::Procedure {
        reads_project: false,
        reply_to: ReplyTo::new(core.flights.internal(crate::routing::flight::Internal::Delegate)),
        task: route.task,
        step: route.step,
        read: core.tasks.procedure_offered(route.task),
        decision: tasks::ProcedureDecision::new(tasks::StepEnd::Wait),
    }
}

fn procedure_wait(core: &mut Core, work: &mut Queue<Work>, task: u64, step: u64) {
    work.push(Work::Tasks(tasks::Event::Procedure {
        reads_project: false,
        reply_to: ReplyTo::new(core.flights.internal(crate::routing::flight::Internal::Delegate)),
        task,
        step,
        read: core.tasks.procedure_offered(task),
        decision: tasks::ProcedureDecision::new(tasks::StepEnd::Wait),
    }));
}

fn settled(
    core: &mut Core,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    connector_number: u16,
    entry: u64,
    task: u64,
    outcome: connector::OutboxOutcome,
) {
    let mut found = None;
    for (&key, part) in core.calls.decisions() {
        match part {
            CallPart::Effect { connector, entry: number, deadline, .. }
                if *number == entry && key.task == task && *connector == connector_number =>
            {
                found = Some((key, *connector, *deadline));
                break;
            }
            CallPart::Effect { .. }
            | CallPart::Connector { .. }
            | CallPart::EffectRefused(_)
            | CallPart::EffectDenied { .. }
            | CallPart::ToolDenied { .. }
            | CallPart::EscalationDecided { .. }
            | CallPart::EscalationRefused(_)
            | CallPart::Proposed { .. }
            | CallPart::ProposalDecided { .. }
            | CallPart::ProposalRefused(_)
            | CallPart::HoldOwner { .. }
            | CallPart::Controlled
            | CallPart::ControlRefused(_)
            | CallPart::ControlDenied { .. }
            | CallPart::Sent { .. }
            | CallPart::Introduced
            | CallPart::MessageRefused(_)
            | CallPart::Subscribed { .. }
            | CallPart::Unsubscribed
            | CallPart::SubscriptionRefused(_)
            | CallPart::Delegated(_)
            | CallPart::DelegationDenied { .. }
            | CallPart::DelegationRefused(_)
            | CallPart::WordsRecorded { .. }
            | CallPart::NoteWritten { .. }
            | CallPart::NoteDeleted { .. }
            | CallPart::NoteRecalled { .. }
            | CallPart::NoteRefused(_)
            | CallPart::Revised { .. }
            | CallPart::Moved { .. }
            | CallPart::Again { .. }
            | CallPart::PassedUp { .. }
            | CallPart::SettingsRefused(_)
            | CallPart::Unavailable => {}
        }
    }
    if let Some((key, connector, deadline)) = found {
        let part = CallPart::Effect { connector, entry, deadline, outcome: Some(outcome) };
        core.calls.replace_decision(key, part.clone());
        save(core, out, key, part.clone());
        match outcome {
            connector::OutboxOutcome::Made
            | connector::OutboxOutcome::Failed
            | connector::OutboxOutcome::Withdrawn
            | connector::OutboxOutcome::NotMade => {
                if let Some(reply) = core.effects.take_reply(entry)
                    && claim_current(core, reply.key)
                {
                    out.push(Output::Port(Request::Held(Peer::Hosting(Assemble::Answer {
                        to: reply.to,
                        key,
                        part,
                        executors: Box::new([]),
                    }))));
                }
            }
            connector::OutboxOutcome::Uncertain | connector::OutboxOutcome::Held { .. } => {}
        }
    }
    settle_writers(core, work, entry, Some(task), outcome);
}

fn settle_writers(
    core: &Core,
    work: &mut Queue<Work>,
    entry: u64,
    task: Option<u64>,
    outcome: connector::OutboxOutcome,
) {
    match outcome {
        connector::OutboxOutcome::Made
        | connector::OutboxOutcome::Failed
        | connector::OutboxOutcome::Withdrawn
        | connector::OutboxOutcome::NotMade => {
            for resource in core.tasks.effect_writers(entry) {
                work.push(Work::Tasks(tasks::Event::EffectSettled { resource, entry, task }));
            }
        }
        connector::OutboxOutcome::Uncertain | connector::OutboxOutcome::Held { .. } => {}
    }
}

pub(crate) fn deadline(core: &mut Core, env: &Env<Limits>) -> Queue<Output> {
    let mut out = Queue::uncapped();
    let due = core.effects.due_replies(env.wall, env.limits.call_records);
    for &entry in &due {
        let waiting = core.effects.take_reply(entry).expect("due effect reply");
        if claim_current(core, waiting.key)
            && let Some(part) = core.calls.decision(waiting.key)
        {
            out.push(Output::Port(Request::Held(Peer::Hosting(Assemble::Answer {
                to: waiting.to,
                key: waiting.key,
                part: part.clone(),
                executors: Box::new([]),
            }))));
        }
    }
    out
}

fn projection_refused(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, goal: u64) {
    let message = b"Projection write refused";
    let words: &[u8] = message;
    if let Some(row) = core.tasks.task(goal) {
        for word in &row.inbox {
            if word.kind == (tasks::MessageKind::News { subscription: 0, class: tasks::NewsClass::Kept })
                && word.words.as_ref() == words
            {
                return;
            }
        }
    }
    if let Some(contract::topics::Up::Notice { task, word }) =
        core.connector_news(goal, 0, tasks::NewsClass::Kept, false, Box::from(words), env.wall)
    {
        work.push(Work::Tasks(tasks::Event::Notice { task, word }));
    }
}

impl Core {
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_effect_reply(&self, entry: u64) -> Option<CallKey> {
        self.effects.reply_key(entry)
    }

    /// Earliest absolute wall time among retained effect reply rights
    /// (`domain/engine/vocabulary.md`, 1.4). Stale rights remain visible until the
    /// answer timer consumes them; this query changes nothing.
    #[must_use]
    pub fn effect_deadline(&self) -> Option<Wall> {
        self.effects.next_deadline()
    }
}

pub(crate) mod charter_holders;
pub mod projections;
