//! Run delegation, procedure batches and recurring work routed through tasks
//! and numbered connector holdings (`domain/engine/vocabulary.md`, section 1.4 and `domain/engine/executors.md`).

use super::Proposing;
use crate::engine::Request;
use crate::routing::{HoldingsNeed, Work, effect::procedure::ProcedureCall};
use jig_domain_contract::{
    self as contract,
    ops::{Actor, Batch, Op, Why, party},
};

use crate::loads::point::Point;
use crate::{
    CallHolder, CallKey, CallPart, Core, CoreEvent, Delegate, Dependency, HoldingsRefusal, Limits, Output,
    ProcedureStep, ToolKind,
    routing::{
        BatchKind, DelegateCreation, ProcedureCreation,
        run::calls::{call_decision, call_decision_with_executors, named_propose, proposal_refused},
    },
};
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Token};

pub(crate) fn delegate_refused(
    core: &mut Core,
    to: ReplyTo,
    key: CallKey,
    task: Option<u64>,
    why: tasks::Refusal,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    call_decision(
        core,
        &mut out,
        to,
        key,
        CallPart::DelegationRefused(tasks::Problem {
            task,
            why,
            blocked_by: None,
            recipe: None,
            capacity: None,
            deferral: None,
        }),
    );
    out
}

/// The connector translates the batch; the engine loads ended task records for its inputs.
pub(super) fn delegate(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    to: ReplyTo,
    key: CallKey,
    batch: Box<[Delegate]>,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    let mut executors = Queue::uncapped();
    let checked = match core.delegate_preflight_named(&env.limits, key, &batch, env.wall, &mut executors) {
        Ok(checked) => checked,
        Err(part) => {
            call_decision_with_executors(core, &mut out, to, key, *part, executors.into_boxed());
            return out;
        }
    };
    let (project, ids) = match core.delegate_inputs(&env.limits.tasks, key, &batch) {
        Ok(value) => value,
        Err(part) => {
            call_decision(core, &mut out, to, key, *part);
            return out;
        }
    };
    if ids.is_empty() {
        return delegate_validated(core, env, work, to, key, batch, checked, Box::new([]));
    }
    let stubs = List::with_capacity(u32::try_from(ids.len()).expect("bounded input IDs"));
    core.handoff_call(key, CallHolder::Routed, CallHolder::DelegateInput);
    load_input(core, env, DelegateInput { to, key, batch, checked, ids, at: 0, project, stubs })
}

#[derive(Hash, Debug)]
pub(crate) struct DelegateInput {
    pub to: ReplyTo,
    pub key: CallKey,
    pub batch: Box<[Delegate]>,
    pub checked: Box<[tasks::Executor]>,
    pub ids: Box<[u64]>,
    pub at: usize,
    pub project: u32,
    pub stubs: List<tasks::Stub>,
}

fn load_input(core: &mut Core, env: &Env<Limits>, read: DelegateInput) -> Queue<Output> {
    let mut out = Queue::uncapped();
    assert!(core.pending_calls.get(&read.key) == Some(&CallHolder::DelegateInput), "input load owns {:?}", read.key);
    if core.loads.room(&env.limits) {
        assert!(
            crate::loads::try_point(core, &env.limits, &mut out, Point::DelegateInput(Box::new(read))),
            "input load room checked"
        );
    } else {
        call_decision(core, &mut out, read.to, read.key, CallPart::Unavailable);
    }
    out
}

pub(crate) fn input_loaded(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    mut read: DelegateInput,
    row: Option<Box<tasks::TaskRecord>>,
) -> Queue<Output> {
    if core.pending_calls.get(&read.key) != Some(&CallHolder::DelegateInput) {
        return Queue::uncapped();
    }
    if core.stopping() || !core.current_proof(read.key.task, read.key.attempt) {
        core.release_pending_call(read.key);
        return Queue::uncapped();
    }
    let wanted = *read.ids.get(read.at).expect("pending input");
    let stub = match row {
        Some(row) => Core::input_stub(read.key.task, read.project, wanted, row),
        None => None,
    };
    let Some(stub) = stub else {
        return delegate_refused(core, read.to, read.key, Some(read.key.task), tasks::Refusal::Inputs);
    };
    read.stubs.push(stub).expect("one stub per input");
    read.at = read.at.checked_add(1).expect("bounded input index");
    if read.at < read.ids.len() {
        load_input(core, env, read)
    } else {
        core.handoff_call(read.key, CallHolder::DelegateInput, CallHolder::Routed);
        delegate_validated(core, env, work, read.to, read.key, read.batch, read.checked, read.stubs.into_boxed())
    }
}

#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "one bounded delegated batch receives task identities and connector handoffs"
)]
fn delegate_validated(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    to: ReplyTo,
    key: CallKey,
    mut batch: Box<[Delegate]>,
    checked: Box<[tasks::Executor]>,
    stubs: Box<[tasks::Stub]>,
) -> Queue<Output> {
    assert!(core.pending_calls.get(&key) == Some(&CallHolder::Routed), "delegation holds the routed call {key:?}");
    if let Some(part) = core.authorize_tool(key, ToolKind::Delegate) {
        let mut out = Queue::uncapped();
        call_decision(core, &mut out, to, key, part);
        return out;
    }
    if let Err(why) = core.delegate_executors(&env.limits, key.task, &batch, Some(&checked)) {
        return delegate_refused(core, to, key, None, why);
    }
    if let Err(part) = core.delegate_check_recipes(&env.limits.tasks, key.task, &batch, &checked) {
        let mut out = Queue::uncapped();
        call_decision(core, &mut out, to, key, *part);
        return out;
    }
    core.take_models(key.task, &mut batch);
    core.take_deadline(key.task, &mut batch);
    if let Err(why) = core.task_as_allowed(key.task, &mut batch) {
        return delegate_refused(core, to, key, None, why);
    }
    let mut executors = Queue::uncapped();
    if let Err(part) = core.delegate_preflight_bound(&env.limits.tasks, key, &batch, &checked, env.wall, &mut executors)
    {
        let mut out = Queue::uncapped();
        call_decision_with_executors(core, &mut out, to, key, *part, executors.into_boxed());
        return out;
    }
    let context = core.tasks.delegation(key.task).expect("preflighted delegator");
    let root = core.tasks.root(key.task).expect("delegator live");
    let mut numbers = List::with_capacity(env.limits.tasks.batch);
    for _ in &batch {
        let Some(number) = crate::fresh(&mut core.counters, crate::Family::Task) else {
            return delegate_refused(core, to, key, None, tasks::Refusal::Live);
        };
        numbers.push(number).expect("bounded delegation IDs");
    }
    let mut given = None;
    let mut created = List::with_capacity(env.limits.tasks.batch);
    for (index, (member, effective)) in batch.into_iter().zip(checked.iter()).enumerate() {
        let index = u32::try_from(index).expect("batch length fits u32");
        let mut dependencies = List::with_capacity(env.limits.tasks.dependencies);
        let symbols = core.tasks.recipe_symbols(key.task, &member);
        for dependency in member.dependencies {
            let number = match dependency {
                Dependency::Batch(at) => match numbers.get(at) {
                    Some(number) => *number,
                    None => {
                        return delegate_refused(
                            core,
                            to,
                            key,
                            numbers.get(index).copied(),
                            tasks::Refusal::Dependencies,
                        );
                    }
                },
                Dependency::Existing(number) => number,
            };
            if dependencies.push(number).is_err() {
                return delegate_refused(core, to, key, numbers.get(index).copied(), tasks::Refusal::Dependencies);
            }
        }
        let number = *numbers.get(index).expect("one ID per member");
        if let jig_domain_people::Budget::AsAllowed { .. } = member.budget {
            given = Some(jig_domain_people::Given { task: number, amount: member.authority.budget.spend });
        }
        let Some(authority) = crate::resolved_delegate_authority(
            &member.authority,
            &member.symbolic_grants,
            number,
            core.authority.limits(),
        ) else {
            return delegate_refused(core, to, key, Some(number), tasks::Refusal::AuthorityShape);
        };
        created
            .push(tasks::New {
                symbols,
                recipe: member.recipe,
                recipes: member.recipes,
                charter: member.charter,
                charter_scope: member.charter_scope,
                deadline: member.deadline,
                label: member.label,
                flags: member.flags,
                number,
                project: context.project,
                executor: member.executor,
                llm: member.llm,
                spec: member.spec,
                contract: member.contract,
                authority,
                numbers: tasks::Numbers {
                    budget: member.authority.budget.spend,
                    spent: 0,
                    spent_below: 0,
                    reserved: 0,
                },
                funder: tasks::Funder::Task(key.task),
                dependencies: dependencies.into_boxed(),
                holdings: Box::new([]),
                wake: member.wake.unwrap_or(crate::admission::amendments::default_wake(core, effective)),
                recurring: None,
                tracked: member.tracked,
            })
            .expect("bounded delegation batch");
    }
    let request = to.into_token();
    let members = created.into_boxed();
    let remaining =
        u32::try_from(core.connector_recipients.resources.len()).expect("configured connector count fits u32");
    let route = DelegateCreation {
        key,
        kind: BatchKind::Delegation { stubs, given, checked },
        members,
        remaining,
        answered: List::with_capacity(remaining),
        failed: false,
        refused: None,
    };
    if remaining == 0 {
        return finish_delegate_holdings(core, env, work, request, route);
    }
    let request = core.fly(crate::routing::flight::Flight::CreatingDelegates { request, route });
    let Some(crate::routing::flight::Flight::CreatingDelegates { route, .. }) =
        core.flights.get(skein_lib::Id::from_token(request))
    else {
        unreachable!("new delegate flight")
    };
    let BatchKind::Delegation { checked, .. } = &route.kind else { unreachable!("delegation route") };
    let parent_lineage = core.tasks.parent_lineage(Some(key.task));
    let mut out = Queue::uncapped();
    for &connector in core.connector_recipients.resources.as_ref() {
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Resources(contract::resources::Ask::DelegateHoldings {
                request,
                from: key.task,
                members: holdings_need(
                    (root, &parent_lineage),
                    &route.members,
                    checked,
                    env.limits.tasks.batch,
                    connector,
                )
                .into_boxed(),
            }),
        )));
    }
    out
}

pub(crate) fn delegate_holdings(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    request: Token,
    connector: u16,
    holdings: Option<Box<[Box<[tasks::Holding]>]>>,
    refused: Option<HoldingsRefusal>,
) -> Queue<Output> {
    let known = core.connector_recipients.resources.contains(&connector);
    let Some((_, flight)) = core.delegate_creation_mut(request) else {
        return Queue::uncapped();
    };
    assert!(flight.remaining > 0, "one holdings answer per connector");
    assert!(known && !flight.answered.as_slice().contains(&connector), "one answer per connector");
    flight.answered.push(connector).expect("configured connector bound");
    flight.remaining = flight.remaining.checked_sub(1).expect("one connector answer");
    if flight.refused.is_none() {
        flight.refused = refused;
    }
    match holdings {
        Some(holdings) if holdings.len() == flight.members.len() => {
            for (index, added) in holdings.into_iter().enumerate() {
                let member = flight.members.get_mut(index).expect("one answer per member");
                let mut whole = List::with_capacity(env.limits.tasks.holdings);
                for holding in member.holdings.iter().chain(added.iter()) {
                    if whole.push(holding.clone()).is_err() {
                        flight.failed = true;
                    }
                }
                member.holdings = whole.into_boxed();
            }
        }
        Some(_) | None => flight.failed = true,
    }
    if flight.remaining > 0 {
        return Queue::uncapped();
    }
    let (request, flight) = core.take_delegate_creation(request).expect("completed delegate holdings");
    finish_delegate_holdings(core, env, work, request, flight)
}

fn finish_delegate_holdings(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    request: Token,
    mut flight: DelegateCreation,
) -> Queue<Output> {
    if let Some(refused) = flight.refused {
        let problem = holdings_problem(flight.members.first().expect("nonempty delegate batch").number, refused);
        let part = match flight.kind {
            BatchKind::Delegation { .. } => CallPart::DelegationRefused(problem),
            BatchKind::Proposal { .. } => CallPart::ProposalRefused(problem),
        };
        let mut out = Queue::uncapped();
        call_decision(core, &mut out, ReplyTo::new(request), flight.key, part);
        return out;
    }
    if flight.failed {
        return match flight.kind {
            BatchKind::Delegation { .. } => {
                delegate_refused(core, ReplyTo::new(request), flight.key, None, tasks::Refusal::Holds)
            }
            BatchKind::Proposal { .. } => {
                proposal_refused(core, ReplyTo::new(request), flight.key, tasks::Refusal::Holds)
            }
        };
    }
    match flight.kind {
        BatchKind::Delegation { stubs, given, checked } => {
            crate::admission::deadlines::resolve(&mut flight.members, env.wall);
            let request = core.fly(crate::routing::flight::Flight::Delegating {
                request,
                route: (flight.key, stubs, given, checked),
            });
            work.push(Work::Event(CoreEvent::Tasks(tasks::Event::Make {
                reads_project: false,
                maker: None,
                places: Box::new([]),
                reply_to: ReplyTo::new(request),
                creator: tasks::Party::Task(flight.key.task),
                batch: flight.members,
            })));
            Queue::uncapped()
        }
        BatchKind::Proposal { reason, as_holder } => named_propose(
            core,
            env,
            work,
            Proposing { to: ReplyTo::new(request), key: flight.key, reason, as_holder },
            tasks::ProposalAction::Batch(flight.members),
            &mut None,
        ),
    }
}

#[expect(clippy::too_many_lines, reason = "one proposal assigns identities and begins its connector checks")]
pub(crate) fn propose_batch(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    proposing: Proposing,
    mut batch: Box<[Delegate]>,
    tracked: Option<u32>,
) -> Queue<Output> {
    let Proposing { to, key, reason, as_holder } = proposing;
    if reason.len() > skein_lib::length::usize_of(env.limits.tasks.message_bytes) {
        return proposal_refused(core, to, key, tasks::Refusal::Read);
    }
    let Some(context) = core.tasks.delegation(key.task) else {
        return proposal_refused(core, to, key, tasks::Refusal::Unknown);
    };
    if batch.is_empty() || batch.len() > skein_lib::length::usize_of(env.limits.tasks.batch) {
        return proposal_refused(core, to, key, tasks::Refusal::Batch);
    }
    if let Err(why) = prepare_proposed_batch(core, key.task, as_holder, &mut batch) {
        return proposal_refused(core, to, key, why);
    }
    let root = core.tasks.root(key.task).expect("proposer live");
    let mut numbers = List::with_capacity(env.limits.tasks.batch);
    for _ in &batch {
        let Some(number) = crate::fresh(&mut core.counters, crate::Family::Task) else {
            return proposal_refused(core, to, key, tasks::Refusal::Live);
        };
        numbers.push(number).expect("bounded proposal task IDs");
    }
    let mut created = List::with_capacity(env.limits.tasks.batch);
    for (index, member) in batch.into_iter().enumerate() {
        let mut dependencies = List::with_capacity(env.limits.tasks.dependencies);
        let symbols = core.tasks.recipe_symbols(key.task, &member);
        for dependency in member.dependencies {
            let number = match dependency {
                Dependency::Batch(at) => match numbers.get(at) {
                    Some(number) => *number,
                    None => return proposal_refused(core, to, key, tasks::Refusal::Dependencies),
                },
                Dependency::Existing(number) => number,
            };
            if dependencies.push(number).is_err() {
                return proposal_refused(core, to, key, tasks::Refusal::Dependencies);
            }
        }
        let number = *numbers.get(u32::try_from(index).expect("batch index")).expect("one ID per member");
        created
            .push(tasks::New {
                symbols,
                recipe: member.recipe,
                recipes: member.recipes,
                charter: member.charter,
                charter_scope: member.charter_scope,
                deadline: member.deadline,
                label: member.label,
                flags: member.flags,
                number,
                project: context.project,
                executor: member.executor,
                llm: member.llm,
                spec: member.spec,
                contract: member.contract,
                numbers: tasks::Numbers {
                    budget: member.authority.budget.spend,
                    spent: 0,
                    spent_below: 0,
                    reserved: 0,
                },
                authority: member.authority,
                funder: tasks::Funder::Task(key.task),
                dependencies: dependencies.into_boxed(),
                holdings: Box::new([]),
                wake: member.wake.unwrap_or(crate::admission::amendments::default_wake(core, &member.executor)),
                recurring: None,
                tracked: tracked.or(member.tracked),
            })
            .expect("bounded proposal batch");
    }
    let request = to.into_token();
    let members = created.into_boxed();
    let remaining =
        u32::try_from(core.connector_recipients.resources.len()).expect("configured connector count fits u32");
    let route = DelegateCreation {
        key,
        kind: BatchKind::Proposal { reason, as_holder },
        members,
        remaining,
        answered: List::with_capacity(remaining),
        failed: false,
        refused: None,
    };
    if remaining == 0 {
        return finish_delegate_holdings(core, env, work, request, route);
    }
    let request = core.fly(crate::routing::flight::Flight::CreatingDelegates { request, route });
    let Some(crate::routing::flight::Flight::CreatingDelegates { route, .. }) =
        core.flights.get(skein_lib::Id::from_token(request))
    else {
        unreachable!("new proposal flight")
    };
    let parent_lineage = core.tasks.parent_lineage(Some(key.task));
    let mut out = Queue::uncapped();
    for &connector in core.connector_recipients.resources.as_ref() {
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Resources(contract::resources::Ask::DelegateHoldings {
                request,
                from: key.task,
                members: holdings_need((root, &parent_lineage), &route.members, &[], env.limits.tasks.batch, connector)
                    .into_boxed(),
            }),
        )));
    }
    out
}

fn prepare_proposed_batch(
    core: &Core,
    task: u64,
    as_holder: bool,
    batch: &mut [Delegate],
) -> Result<(), tasks::Refusal> {
    if let Some(recipe) = crate::admission::proposal_budget::proposed_gathering(batch, as_holder) {
        let budget = recipe.template.budget;
        let [member] = batch else { unreachable!("a proposed gathering has one member") };
        // A party's gathering takes neither the run's authority defaults nor its funds.
        // Until acceptance, an as-allowed root carries its recipe, not a reserved amount.
        member.authority.budget.spend = match budget {
            tasks::TemplateBudget::Amount(amount) => amount,
            tasks::TemplateBudget::Given | tasks::TemplateBudget::AsAllowed { .. } => 0,
        };
        return Ok(());
    }
    for member in batch.iter() {
        if member.budget != jig_domain_people::Budget::Named {
            return Err(tasks::Refusal::AuthorityShape);
        }
    }
    core.take_models(task, batch);
    core.take_deadline(task, batch);
    Ok(())
}

#[expect(clippy::too_many_lines, reason = "one procedure batch carries its owner and bounded connector handoffs")]
pub(crate) fn procedure_step(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    call: ProcedureCall,
    procedure_code: u32,
    mut decision: ProcedureStep,
) -> Queue<Output> {
    let ProcedureCall { task, step, connector } = call;
    let actor = Actor::Procedure { task, step };
    let mut has_batch = false;
    for op in &decision.ops {
        if !jig_domain_authority::offered(&actor, op) {
            return crate::routing::effect::procedure::refused(
                core,
                task,
                step,
                Why::Refusal(party::Refusal::NotOffered),
            );
        }
        if let Op::Create { .. } = op {
            has_batch = true;
        }
    }
    if core.tasks.procedure_due(task) != Some((connector, procedure_code, step)) {
        if has_batch {
            return crate::routing::effect::procedure::refused(
                core,
                task,
                step,
                crate::routing::effect::procedure::problem(task, tasks::Refusal::Attempt),
            );
        }
        return Queue::uncapped();
    }
    let mut batch = None;
    for op in &mut decision.ops {
        let Op::Create { batch: Batch::Tasks(members) } = op else { continue };
        if batch.is_some() {
            return crate::routing::effect::procedure::refused(
                core,
                task,
                step,
                crate::routing::effect::procedure::problem(task, tasks::Refusal::Batch),
            );
        }
        batch = Some(core::mem::replace(members, Box::new([])));
    }
    let mut batch = match batch {
        Some(batch) => batch,
        None => Box::new([]),
    };
    let checked = match core.delegate_executors(&env.limits, task, &batch, None) {
        Ok(checked) => checked,
        Err(why) => {
            return crate::routing::effect::procedure::refused(
                core,
                task,
                step,
                crate::routing::effect::procedure::problem(task, why),
            );
        }
    };
    core.take_models(task, &mut batch);
    core.take_deadline(task, &mut batch);
    if let Err(why) = core.task_as_allowed(task, &mut batch) {
        return crate::routing::effect::procedure::refused(
            core,
            task,
            step,
            crate::routing::effect::procedure::problem(task, why),
        );
    }
    for member in &mut batch {
        if let Err(why) = crate::runs::delegation::job_member(&core.jobs, member) {
            return crate::routing::effect::procedure::refused(
                core,
                task,
                step,
                crate::routing::effect::procedure::problem(task, why),
            );
        }
    }
    let parts = match crate::routing::effect::procedure::parts(core, env, task, &decision) {
        Ok(parts) => parts,
        Err(why) => return crate::routing::effect::procedure::refused(core, task, step, why),
    };
    let mut out = Queue::uncapped();
    match batch.as_ref() {
        [] => {
            work.push(Work::Event(CoreEvent::Tasks(tasks::Event::Procedure {
                reads_project: false,
                reply_to: ReplyTo::new(core.internal(crate::routing::flight::Internal::Delegate)),
                task,
                step,
                read: core.tasks.procedure_offered(task),
                decision: parts,
            })));
        }
        [_, ..] => {
            if let Err(why) = core.procedure_batch_admit_bound(&env.limits.tasks, task, &batch, &checked, env.wall) {
                return crate::routing::effect::procedure::refused(core, task, step, why);
            }
            let context = core.tasks.delegation(task).expect("admitted procedure owner");
            let root = core.tasks.root(task).expect("procedure task live");
            let mut numbers = List::with_capacity(env.limits.tasks.batch);
            for _ in &batch {
                let Some(number) = crate::fresh(&mut core.counters, crate::Family::Task) else {
                    return crate::routing::effect::procedure::refused(
                        core,
                        task,
                        step,
                        crate::routing::effect::procedure::problem(task, tasks::Refusal::Batch),
                    );
                };
                numbers.push(number).expect("bounded procedure task IDs");
            }
            let mut created = List::with_capacity(env.limits.tasks.batch);
            for (index, (member, effective)) in batch.into_iter().zip(checked.iter()).enumerate() {
                let at = u32::try_from(index).expect("bounded batch index");
                let mut dependencies = List::with_capacity(env.limits.tasks.dependencies);
                for dependency in member.dependencies {
                    let number = match dependency {
                        Dependency::Batch(index) => match numbers.get(index) {
                            Some(number) => *number,
                            None => {
                                return crate::routing::effect::procedure::refused(
                                    core,
                                    task,
                                    step,
                                    crate::routing::effect::procedure::problem(task, tasks::Refusal::Batch),
                                );
                            }
                        },
                        Dependency::Existing(number) => number,
                    };
                    if dependencies.push(number).is_err() {
                        return crate::routing::effect::procedure::refused(
                            core,
                            task,
                            step,
                            crate::routing::effect::procedure::problem(task, tasks::Refusal::Batch),
                        );
                    }
                }
                let number = *numbers.get(at).expect("one ID per member");
                let Some(authority) = crate::resolved_delegate_authority(
                    &member.authority,
                    &member.symbolic_grants,
                    number,
                    core.authority.limits(),
                ) else {
                    return crate::routing::effect::procedure::refused(
                        core,
                        task,
                        step,
                        crate::routing::effect::procedure::problem(task, tasks::Refusal::Batch),
                    );
                };
                created
                    .push(tasks::New {
                        recipe: member.recipe,
                        recipes: member.recipes,
                        symbols: Box::new([]),
                        charter: member.charter,
                        charter_scope: member.charter_scope,
                        deadline: member.deadline,
                        label: member.label,
                        flags: member.flags,
                        number,
                        project: context.project,
                        executor: member.executor,
                        llm: member.llm,
                        spec: member.spec,
                        contract: member.contract,
                        authority,
                        numbers: tasks::Numbers {
                            budget: member.authority.budget.spend,
                            spent: 0,
                            spent_below: 0,
                            reserved: 0,
                        },
                        funder: tasks::Funder::Task(task),
                        dependencies: dependencies.into_boxed(),
                        holdings: Box::new([]),
                        wake: member.wake.unwrap_or(crate::admission::amendments::default_wake(core, effective)),
                        recurring: None,
                        tracked: member.tracked,
                    })
                    .expect("bounded procedure batch");
            }
            let members = created.into_boxed();
            let bindings = match core.bind_batch(&env.limits, Some(task), &members, Some(&checked)) {
                Ok(bindings) => bindings,
                Err(problem) => {
                    return crate::routing::effect::procedure::refused(core, task, step, Why::Problem(problem));
                }
            };
            if let Err(problem) = core.resolve_llm(&env.limits, &members, &bindings) {
                return crate::routing::effect::procedure::refused(core, task, step, Why::Problem(problem));
            }
            let remaining =
                u32::try_from(core.connector_recipients.resources.len()).expect("configured connector count fits u32");
            if remaining == 0 {
                return finish_procedure_holdings(core, env, work, task, step, parts, members, &checked);
            }
            let parent_lineage = core.tasks.parent_lineage(Some(task));
            let mut asked = List::with_capacity(u32::try_from(members.len()).expect("bounded procedure batch"));
            for (member, &executor) in members.iter().zip(checked.iter()) {
                asked
                    .push(HoldingsNeed {
                        project: member.project,
                        root,
                        number: member.number,
                        executor,
                        spec: member.spec.clone(),
                        tracked: member.tracked.is_some(),
                        parent_lineage: parent_lineage.clone(),
                        symbols: Box::new([]),
                    })
                    .expect("one holdings request per member");
            }
            assert!(core.procedure_creation_token(task, step).is_none(), "one procedure holdings flight");
            core.fly(crate::routing::flight::Flight::ProcedureCreation {
                task,
                step,
                route: ProcedureCreation {
                    decision: parts,
                    members,
                    checked,
                    remaining,
                    answered: List::with_capacity(remaining),
                    failed: false,
                    refused: None,
                },
            });
            for &connector in core.connector_recipients.resources.as_ref() {
                out.push(Output::Port(Request::Ask(
                    contract::Connector(connector),
                    contract::Ask::Resources(contract::resources::Ask::ProcedureHoldings {
                        task,
                        step,
                        members: asked.as_slice().into(),
                    }),
                )));
            }
        }
    }
    out
}

pub(crate) fn procedure_holdings(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    call: ProcedureCall,
    holdings: Option<Box<[Box<[tasks::Holding]>]>>,
    refused: Option<HoldingsRefusal>,
) -> Queue<Output> {
    let ProcedureCall { task, step, connector } = call;
    let known = core.connector_recipients.resources.contains(&connector);
    let Some(token) = core.procedure_creation_token(task, step) else { return Queue::uncapped() };
    let Some(crate::routing::flight::Flight::ProcedureCreation { route: flight, .. }) =
        core.flights.get_mut(skein_lib::Id::from_token(token))
    else {
        return Queue::uncapped();
    };
    assert!(flight.remaining > 0, "one procedure answer per connector");
    assert!(known && !flight.answered.as_slice().contains(&connector), "one answer per connector");
    flight.answered.push(connector).expect("configured connector bound");
    flight.remaining = flight.remaining.checked_sub(1).expect("one connector answer");
    if flight.refused.is_none() {
        flight.refused = refused;
    }
    match holdings {
        Some(holdings) if holdings.len() == flight.members.len() => {
            for (index, added) in holdings.into_iter().enumerate() {
                let member = flight.members.get_mut(index).expect("one answer per member");
                let mut whole = List::with_capacity(env.limits.tasks.holdings);
                for holding in member.holdings.iter().chain(added.iter()) {
                    if whole.push(holding.clone()).is_err() {
                        flight.failed = true;
                    }
                }
                member.holdings = whole.into_boxed();
            }
        }
        Some(_) | None => flight.failed = true,
    }
    let out = Queue::uncapped();
    if flight.remaining == 0 {
        let Some(crate::routing::flight::Flight::ProcedureCreation { route: flight, .. }) =
            core.land_kind(token, crate::routing::flight::Kind::ProcedureCreation)
        else {
            return out;
        };
        if let Some(refused) = flight.refused {
            let problem = holdings_problem(flight.members.first().expect("nonempty procedure batch").number, refused);
            return crate::routing::effect::procedure::refused(core, task, step, Why::Problem(problem));
        }
        if flight.failed {
            return crate::routing::effect::procedure::refused(
                core,
                task,
                step,
                crate::routing::effect::procedure::problem(task, tasks::Refusal::Holds),
            );
        }
        return finish_procedure_holdings(
            core,
            env,
            work,
            task,
            step,
            flight.decision,
            flight.members,
            &flight.checked,
        );
    }
    out
}

#[expect(clippy::too_many_arguments, reason = "keep the procedure fence and its checked members together")]
fn finish_procedure_holdings(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    task: u64,
    step: u64,
    mut decision: tasks::ProcedureDecision,
    members: Box<[tasks::New]>,
    checked: &[tasks::Executor],
) -> Queue<Output> {
    let bindings = match core.bind_batch(&env.limits, Some(task), &members, Some(checked)) {
        Ok(bindings) => bindings,
        Err(problem) => {
            return crate::routing::effect::procedure::refused(core, task, step, Why::Problem(problem));
        }
    };
    if let Err(problem) = core.resolve_llm(&env.limits, &members, &bindings) {
        return crate::routing::effect::procedure::refused(core, task, step, Why::Problem(problem));
    }
    decision.batch = members;
    crate::admission::deadlines::resolve(&mut decision.batch, env.wall);
    work.push(Work::Event(CoreEvent::Tasks(tasks::Event::Procedure {
        reads_project: false,
        reply_to: ReplyTo::new(core.internal(crate::routing::flight::Internal::Delegate)),
        task,
        step,
        read: core.tasks.procedure_offered(task),
        decision,
    })));
    Queue::uncapped()
}

pub(crate) fn start_recurring(
    core: &mut Core,
    work: &mut Queue<Work>,
    project: u32,
    authority: tasks::Authority,
    mut template: tasks::RecurringTemplate,
) {
    // Its members are its delegates, so they take its models (domain/authority.md, section 5).
    for member in &mut template.batch {
        member.authority.models = authority.models;
    }
    if !core.recurring_admit(project, &authority, &template)
        || core.recurring_accounts(project, &template.batch).is_err()
    {
        return;
    }
    let period = core.period(project);
    if core.tasks.funding(tasks::Funder::Period { project, period }).is_none() {
        work.push(Work::Event(CoreEvent::Tasks(tasks::Event::OpenPeriod {
            reply_to: ReplyTo::new(core.internal(crate::routing::flight::Internal::Admission)),
            project,
            period,
            budget: core.period_budget(project),
        })));
    }
    let Some(number) = crate::fresh(&mut core.counters, crate::Family::Task) else { return };
    work.push(Work::Event(CoreEvent::Tasks(tasks::Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: ReplyTo::new(core.internal(crate::routing::flight::Internal::Admission)),
        creator: tasks::Party::Deployment { project },
        batch: Box::new([tasks::New {
            recipe: None,
            recipes: None,
            symbols: Box::new([]),
            charter: None,
            charter_scope: tasks::CharterScope::Project,
            deadline: jig_domain_tasks::Deadline::Named,
            label: 0,
            flags: jig_domain_tasks::Flags::PLAIN,
            number,
            project,
            executor: tasks::Executor::Procedure { connector: crate::RECURRING, code: 1 },
            llm: None,
            spec: tasks::Spec {
                job: None,
                asks: false,
                words: b"recurring".as_slice().into(),
                parameters: Box::new([]),
                inputs: Box::new([]),
            },
            contract: tasks::Contract::Report { words: 0 },
            numbers: tasks::Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 },
            authority,
            funder: tasks::Funder::Period { project, period },
            dependencies: Box::new([]),
            holdings: Box::new([]),
            wake: tasks::WakePolicy::DEFAULT,
            recurring: Some(Box::new(template)),
            tracked: None,
        }]),
    })));
    work.push(Work::Event(CoreEvent::Tasks(tasks::Event::TickRecurring { task: number, period })));
}

pub(crate) fn route_period(
    core: &mut Core,
    work: &mut Queue<Work>,
    project: u32,
    period: u64,
    budget: u64,
    next: Option<skein_lib::Wall>,
) -> Queue<Output> {
    let allowed = core.open_project(project)
        && match core.authority.policy(project) {
            Some(policy) => budget <= policy.period_spend,
            None => false,
        };
    let current = core.period(project);
    if period > 0 && period >= current && allowed {
        if period != current {
            core.touch_frames();
        }
        let before = match core.tasks.funding(tasks::Funder::Period { project, period }) {
            Some(row) => row.period,
            None => {
                work.push(Work::Event(CoreEvent::Tasks(tasks::Event::OpenPeriod {
                    reply_to: ReplyTo::new(core.internal(crate::routing::flight::Internal::Admission)),
                    project,
                    period,
                    budget,
                })));
                None
            }
        };
        work.push(Work::ObserveFundingPeriod { project, period, next, before });
        for task in core.tasks.recurring_tasks(project) {
            work.push(Work::Event(CoreEvent::Tasks(tasks::Event::TickRecurring { task, period })));
        }
        for task in core.tasks.standing_tasks(project) {
            work.push(Work::Event(CoreEvent::Tasks(tasks::Event::RenewStanding { task, period })));
        }
        work.push(Work::MoveStanding { project, preferred: None, period: Some(period) });
    }
    Queue::uncapped()
}

pub(crate) fn route_start_recurring(
    core: &mut Core,
    work: &mut Queue<Work>,
    project: u32,
    authority: tasks::Authority,
    template: tasks::RecurringTemplate,
) -> Queue<Output> {
    if core.open_project(project) {
        start_recurring(core, work, project, authority, template);
    }
    Queue::uncapped()
}

fn holdings_need(
    (root, parent_lineage): (u64, &[u64]),
    members: &[tasks::New],
    checked: &[tasks::Executor],
    capacity: u32,
    connector: u16,
) -> List<HoldingsNeed> {
    let mut asked = List::with_capacity(capacity);
    for (at, member) in members.iter().enumerate() {
        let mut symbols = List::with_capacity(u32::try_from(member.symbols.len()).expect("bounded symbol count"));
        for symbol in &member.symbols {
            if symbol.connector == connector {
                symbols.push(symbol.symbol).expect("subset of member symbols");
            }
        }
        asked
            .push(HoldingsNeed {
                project: member.project,
                root,
                number: member.number,
                executor: checked.get(at).copied().unwrap_or(member.executor),
                spec: member.spec.clone(),
                tracked: member.tracked.is_some(),
                parent_lineage: parent_lineage.into(),
                symbols: symbols.into_boxed(),
            })
            .expect("one holdings request per member");
    }
    asked
}

fn holdings_problem(member: u64, refused: HoldingsRefusal) -> tasks::Problem {
    match refused {
        HoldingsRefusal::Held { holder } => tasks::Problem::naming(Some(member), tasks::Refusal::HoldTaken, &[holder]),
        HoldingsRefusal::Symbol { .. } => tasks::Problem::new(Some(member), tasks::Refusal::HoldKind),
    }
}
