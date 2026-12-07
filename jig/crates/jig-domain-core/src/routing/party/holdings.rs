//! Party pools, task creation, adoption, service, policy and role requests
//! routed through authority, people, tasks and connectors
//! (`domain/people/acts.md`, section 1). Controls and decisions are separate
//! families so each route file stays under 1,500 lines.

use crate::engine::Request;
use crate::{
    Core, HoldingsRefusal, Limits, Output, PersonTaskRoute, Record, Write,
    routing::{
        Creation, CreationKind, Work,
        party::dispatch::{Party, Routed},
        refusals::pool_refused,
    },
};
use alloc::boxed::Box;
use jig_domain_contract as contract;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Token};

pub(crate) fn route_holdings(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    request: Token,
    connector: u16,
    holdings: Option<Box<[tasks::Holding]>>,
    refused: Option<HoldingsRefusal>,
) -> Queue<Output> {
    let mut routed = Routed::new(work);
    created_holdings(core, env, &mut routed, request, connector, holdings, refused);
    routed.finish(work)
}
pub(crate) fn pool_route(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    person: u64,
    budget: u64,
) {
    let Party { request, person: owner, project, .. } = party;

    if let Err(why) = core.role_allowed(owner, project, env.limits.tasks.tree_tasks) {
        pool_refused(&mut routed.work, request, why);
        return;
    }
    if core.flights.person_task_flights() >= env.limits.tasks.tasks {
        crate::routing::refusals::pool_again(&mut routed.work, request, people::Again::Busy);
        return;
    }
    let Some(role) = core.people.role(person, project) else {
        pool_refused(&mut routed.work, request, people::Refusal::Unknown);
        return;
    };
    let Some(allowed) = core.authority.role(project, role.number()) else {
        pool_refused(&mut routed.work, request, people::Refusal::Unknown);
        return;
    };
    if core.budgets_on() && budget > allowed.period_spend {
        pool_refused(
            &mut routed.work,
            request,
            people::Refusal::Authority {
                proposable: None,
                lacking: people::Lack::Budget { needs: budget, left: allowed.period_spend },
            },
        );
        return;
    }
    let Some(policy) = core.authority.policy(project) else {
        pool_refused(&mut routed.work, request, people::Refusal::Unknown);
        return;
    };
    if core.budgets_on() && core.period_budget(project) > policy.period_spend {
        pool_refused(
            &mut routed.work,
            request,
            people::Refusal::Authority {
                proposable: None,
                lacking: people::Lack::Budget { needs: core.period_budget(project), left: policy.period_spend },
            },
        );
        return;
    }
    let period = tasks::Funder::Period { project, period: core.period(project) };
    let funder = tasks::Funder::Pool { project, person, period: core.period(project) };
    let needed =
        u32::from(core.tasks.funding(period).is_none()).saturating_add(u32::from(core.tasks.funding(funder).is_none()));
    if core.tasks.funding_room() < needed {
        crate::routing::refusals::pool_again(&mut routed.work, request, people::Again::Busy);
        return;
    }
    if core.budgets_on() && core.tasks.funding(period).is_none() && budget > core.period_budget(project) {
        pool_refused(
            &mut routed.work,
            request,
            people::Refusal::Authority {
                proposable: None,
                lacking: people::Lack::Budget { needs: budget, left: core.period_budget(project) },
            },
        );
        return;
    }
    if core.tasks.funding(period).is_none() {
        routed.work.push(Work::Tasks(tasks::Event::OpenPeriod {
            reply_to: ReplyTo::new(Token::new(0)),
            project,
            period: core.period(project),
            budget: core.period_budget(project),
        }));
    }
    let request = core.flights.fly_person_task(request, PersonTaskRoute::PoolSet { project, person });
    if core.tasks.funding(funder).is_some() {
        routed.work.push(Work::Tasks(tasks::Event::ResizePool {
            reply_to: ReplyTo::new(request),
            project,
            person,
            period: core.period(project),
            budget,
        }));
    } else {
        routed.work.push(Work::Tasks(tasks::Event::CarvePool {
            reply_to: ReplyTo::new(request),
            project,
            person,
            period: core.period(project),
            budget,
        }));
    }
}

pub(crate) fn begin_creation(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    request: Token,
    kind: CreationKind,
    members: Box<[tasks::New]>,
    symbols: Box<[Box<[people::Symbol]>]>,
) {
    if core.flights.creating_flights() == core.config.flight_people_capacity() {
        let full = people::TableFull {
            table: people::FullTable::CreationFlights,
            figure: core.config.flight_people_capacity(),
        };
        crate::routing::refusals::pool_again(&mut routed.work, request, people::Again::TableFull(full));
        return;
    }
    let parent = creation_parent(&kind);
    let root = match parent {
        Some(task) => {
            let Some(root) = core.tasks.root(task) else {
                pool_refused(&mut routed.work, request, people::Refusal::Unknown);
                return;
            };
            Some(root)
        }
        None => None,
    };
    let remaining =
        u32::try_from(core.config.resource_recipients().len()).expect("configured connector count fits u32");
    let creating = Creation {
        kind,
        root,
        members,
        symbols,
        at: 0,
        remaining,
        holdings: List::with_capacity(env.limits.tasks.holdings),
        answered: List::with_capacity(remaining),
        failed: false,
        refused: None,
    };
    if remaining == 0 {
        finish_creation(core, env, routed, request, creating);
        return;
    }
    let first = creating.members.first().expect("nonempty creation").clone();
    let executor = creation_executor(&creating.kind, 0, first.executor);
    let first_symbols = creating.symbols.first().expect("one symbol list per member").clone();
    let request = core.flights.fly(crate::routing::flight::Flight::Creating { request, route: Some(creating) });
    creation_holdings(
        core,
        &mut routed.out,
        request,
        (root.unwrap_or(first.number), parent),
        (&first, executor),
        &first_symbols,
    );
}

pub(crate) fn created_holdings(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    request: Token,
    connector: u16,
    holdings: Option<Box<[tasks::Holding]>>,
    refused: Option<HoldingsRefusal>,
) {
    let known = core.config.resource_recipients().contains(&connector);
    let connectors = u32::try_from(core.config.resource_recipients().len()).expect("connector count");
    let id = skein_lib::Id::from_token(request);
    let Some(crate::routing::flight::Flight::Creating { request: caller, route }) = core.flights.get_mut(id) else {
        return;
    };
    let Some(creating) = route.as_mut() else { return };
    assert!(creating.remaining > 0, "one holdings answer per connector");
    assert!(known && !creating.answered.as_slice().contains(&connector), "one answer from each numbered connector");
    creating.answered.push(connector).expect("one answer per configured connector");
    creating.remaining = creating.remaining.checked_sub(1).expect("one holdings answer per connector");
    if creating.refused.is_none() {
        creating.refused = refused;
    }
    match holdings {
        Some(holdings) => {
            for holding in holdings {
                if creating.holdings.push(holding).is_err() {
                    creating.failed = true;
                }
            }
        }
        None => creating.failed = true,
    }
    if creating.remaining != 0 {
        return;
    }
    let member = creating.members.get_mut(creating.at).expect("creation member");
    member.holdings =
        core::mem::replace(&mut creating.holdings, List::with_capacity(env.limits.tasks.holdings)).into_boxed();
    creating.at = creating.at.checked_add(1).expect("bounded batch");
    if let Some(member) = creating.members.get(creating.at) {
        creating.remaining = connectors;
        creating.answered.clear();
        let member = member.clone();
        let root = creating.root.unwrap_or(member.number);
        let executor = creation_executor(&creating.kind, creating.at, member.executor);
        let symbols = creating.symbols.get(creating.at).expect("one symbol list per member").clone();
        let parent = creation_parent(&creating.kind);
        creation_holdings(core, &mut routed.out, request, (root, parent), (&member, executor), &symbols);
        return;
    }
    let request = *caller;
    let Some(creating) = route.take() else { return };
    core.flights.reclaim(id);
    let project = creating.members.first().expect("nonempty batch").project;
    if project != people::DEPLOYMENT && !core.open_project(project) {
        pool_refused(&mut routed.work, request, people::Refusal::Unknown);
        return;
    }
    if let Some(refused) = creating.refused {
        let which = match refused {
            HoldingsRefusal::Symbol { .. } => people::LimitKind::HoldKind,
            HoldingsRefusal::Held { .. } => people::LimitKind::HoldTaken,
        };
        pool_refused(&mut routed.work, request, people::Refusal::Limit { which });
        return;
    }
    if creating.failed {
        pool_refused(&mut routed.work, request, people::Refusal::Limit { which: people::LimitKind::Holds });
        return;
    }
    finish_creation(core, env, routed, request, creating);
}

fn finish_creation(core: &mut Core, env: &Env<Limits>, routed: &mut Routed, request: Token, creating: Creation) {
    match creating.kind {
        CreationKind::Propose { person, reason, to, stubs } => {
            super::propose::keep(
                core,
                env,
                &mut routed.work,
                super::propose::Proposal { request, person, reason, to, batch: creating.members, stubs },
            );
        }
        CreationKind::Batch { by, beneath, person, given, stubs, executors } => {
            let first = creating.members.first().expect("nonempty batch").number;
            let project = creating.members.first().expect("nonempty batch").project;
            if let crate::routing::CreationBy::Standing { .. } = by {
                let role = core.people.role(person, project);
                if role != Some(people::Role::Owner) {
                    return pool_refused(&mut routed.work, request, people::Refusal::Role { held: role });
                }
            }
            if let tasks::Funder::Pool { .. } = creating.members.first().expect("nonempty batch").funder {
                let (period, pool) = core.open_person_pool(project, person);
                if let Some(event) = period {
                    routed.work.push(Work::Tasks(event));
                }
                if let Some(event) = pool {
                    routed.work.push(Work::Tasks(event));
                }
            }
            let request = core.flights.fly(crate::routing::flight::Flight::Made {
                request,
                route: crate::routing::Made {
                    by,
                    first,
                    given,
                    stubs,
                    executors,
                    dependencies: Some(super::batch_reads::Admission::new(person, project, &env.limits)),
                },
            });
            routed.work.push(Work::Tasks(tasks::Event::Make {
                reads_project: false,
                maker: match beneath {
                    Some(_) => Some(person),
                    None => None,
                },
                places: Box::new([]),
                reply_to: ReplyTo::new(request),
                creator: match beneath {
                    Some(task) => tasks::Party::Task(task),
                    None => tasks::Party::Person(person),
                },
                batch: creating.members,
            }));
        }
    }
}

pub(crate) fn roles_route(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    holdings: Box<[people::Holding]>,
) {
    let Party { request, person, project, .. } = party;

    if let Err(why) = core.role_allowed(person, project, env.limits.tasks.tree_tasks) {
        pool_refused(&mut routed.work, request, why);
        return;
    }
    for holding in &holdings {
        match holding.role {
            people::Role::Policy { role } => {
                if core.authority.role(project, role).is_none() {
                    pool_refused(&mut routed.work, request, people::Refusal::Unknown);
                    return;
                }
            }
            people::Role::Owner | people::Role::Maintainer | people::Role::Member | people::Role::Observer => {}
        }
    }
    let contexts = match core.tasks.project_escalations(&env.limits.tasks, project) {
        Ok(contexts) => contexts,
        Err(refusal) => {
            assert!(refusal == tasks::Refusal::NotReady, "project inspection refusal is readiness");
            crate::routing::refusals::pool_again(&mut routed.work, request, people::Again::NotReady);
            return;
        }
    };
    if let Err(why) = core.roles_preflight(&env.limits, &contexts, &holdings) {
        pool_refused(&mut routed.work, request, why);
        return;
    }
    drop(contexts);
    drop(holdings);
    if let Err(why) = core.role_allowed(person, project, env.limits.tasks.tree_tasks) {
        pool_refused(&mut routed.work, request, why);
        return;
    }
    core.touch_accounts(None);
    core.touch_deployment();
    // Mark the old holders, including any removed below. The saved roster marks the new holders.
    core.touch_project_parties(project);
    crate::routing::view::signers::roster_changed(core, project);
    let original = core.flights.people_request(request).expect("party route");
    let mut applied = Queue::uncapped();
    crate::routing::step::step_people(
        core,
        env,
        people::Event::ApplyRoles { reply_to: ReplyTo::new(request), request: original },
        &mut applied,
    );
    let mut terminal = None;
    for _ in 0..applied.len() {
        match applied.pop().expect("role application output count") {
            people::Request::Save { record } => {
                crate::routing::view::routes::touch_people_row(core, &record);
                routed.out.push(Output::Port(Request::Write(Write::Save(Record::People(record)))));
            }
            people::Request::ReadingLost { project, parties } => {
                routed.work.push(Work::Tasks(tasks::Event::ReadingLost { project, parties }));
            }
            people::Request::RolesApplied { reply_to, request: actual, result } => {
                assert!(
                    reply_to.into_token() == request && actual == original && terminal.is_none(),
                    "one role terminal"
                );
                terminal = Some(result);
            }
            people::Request::Erase { .. }
            | people::Request::Act { .. }
            | people::Request::Acted { .. }
            | people::Request::ConnectorActed { .. }
            | people::Request::Route { .. }
            | people::Request::Reply { .. }
            | people::Request::RolesRefused { .. }
            | people::Request::ServiceMade { .. }
            | people::Request::NeedArrived { .. }
            | people::Request::RestoreRefused { .. } => {
                unreachable!("role application only saves the roster, reports losses and answers")
            }
        }
    }
    if let Err(why) = terminal.expect("role application terminal") {
        routed.work.push(Work::People(people::Event::Decided { request, outcome: why }));
        return;
    }
    routed.work.push(Work::Tasks(tasks::Event::RecheckEscalations { reply_to: ReplyTo::new(request), project }));
    let mut reroutes = core.proposal_recheck_project(&env.limits, project, env.wall);
    for _ in 0..reroutes.len() {
        routed.work.push(Work::Tasks(reroutes.pop().expect("bounded proposal recheck")));
    }
    routed.work.push(Work::MoveStanding { project, preferred: Some(person), period: None });
    routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::RolesSet { project } }));
}

pub(crate) fn make_service_request(
    core: &mut Core,
    env: &Env<Limits>,
    party: Party,
    pending: &mut Queue<people::Request>,
    service_role: people::Role,
) {
    let Party { request, person, project, .. } = party;
    let original = core.flights.people_request(request).expect("party route");
    let outcome = match core.role_allowed(person, project, env.limits.tasks.tree_tasks) {
        Ok(()) if core.authority.role(project, service_role.number()).is_some() => {
            match crate::fresh(&mut core.counters, crate::Family::Person) {
                Some(candidate) => {
                    let mut follow = Queue::uncapped();
                    crate::routing::step::step_people(
                        core,
                        env,
                        people::Event::MakeService { request: original, person: candidate },
                        &mut follow,
                    );
                    for _ in 0..follow.len() {
                        let next = match follow.pop().expect("service output count") {
                            people::Request::ServiceMade { outcome, .. } => {
                                people::Request::ServiceMade { request, outcome }
                            }
                            other @ (people::Request::Act { .. }
                            | people::Request::Acted { .. }
                            | people::Request::ConnectorActed { .. }
                            | people::Request::ReadingLost { .. }
                            | people::Request::RolesApplied { .. }
                            | people::Request::Route { .. }
                            | people::Request::Reply { .. }
                            | people::Request::Save { .. }
                            | people::Request::Erase { .. }
                            | people::Request::RolesRefused { .. }
                            | people::Request::NeedArrived { .. }
                            | people::Request::RestoreRefused { .. }) => other,
                        };
                        pending.push(next);
                    }
                    None
                }
                None => Some(people::Outcome::refused(people::Refusal::Limit { which: people::LimitKind::Arithmetic })),
            }
        }
        Ok(()) => Some(people::Outcome::refused(people::Refusal::Unknown)),
        Err(refusal) => Some(people::Outcome::refused(refusal)),
    };
    if let Some(outcome) = outcome {
        pending.push(people::Request::ServiceMade { request, outcome });
    }
}

impl Core {
    pub(crate) fn connector_permission_roles(&self, project: u32, connector: u16) -> Box<[people::PermissionRole]> {
        let mut roles = List::uncapped();
        if let Some(mappings) = self.projects.permissions(project) {
            for &mapping in mappings {
                if mapping.connector == connector {
                    roles.push(mapping).expect("uncapped permission roles");
                }
            }
        }
        roles.into_boxed()
    }
}

pub(crate) fn adopt_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    adoption: people::Adoption,
) {
    let Party { request, person, project, .. } = party;

    match core.role_allowed(person, project, env.limits.tasks.tree_tasks) {
        Ok(()) => {
            routed.out.push(Output::Port(Request::Ask(
                contract::Connector(adoption.resource.connector),
                contract::Ask::Lifecycle(contract::lifecycle::Ask::Adopt {
                    request,
                    application: core.application_part_request(request),
                    project,
                    permission_roles: core.connector_permission_roles(project, adoption.resource.connector),
                    adoption,
                }),
            )));
        }
        Err(why) => {
            routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
        }
    }
}

pub(crate) fn change_policy_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    change: people::PolicyChange,
) {
    let Party { request, person, project, .. } = party;

    let period = core.period(project);
    let before = core.funding_policy(project);
    match core.change_policy(&env.limits, person, project, change) {
        Ok((snapshot, resize)) => {
            core.touch_project_parties(project);
            let name = Box::from(core.project_name(project).expect("project policy has a name"));
            routed.out.push(Output::Port(Request::Write(Write::Save(Record::People(people::Stored::Policy {
                project,
                name,
                value: snapshot,
            })))));
            core.tell_funding_policy_change(project, before, &mut routed.out);
            if let Some(budget) = resize.period {
                routed.work.push(Work::Tasks(tasks::Event::ResizePeriod {
                    reply_to: ReplyTo::new(core.flights.internal(crate::routing::flight::Internal::Admission)),
                    project,
                    period,
                    budget,
                }));
            }
            for cuts in [true, false] {
                for pool in &resize.pools {
                    if (pool.to < pool.from) == cuts {
                        routed.work.push(Work::Tasks(tasks::Event::ResizePool {
                            reply_to: ReplyTo::new(core.flights.internal(crate::routing::flight::Internal::Admission)),
                            project,
                            person: pool.person,
                            period,
                            budget: pool.to,
                        }));
                    }
                }
            }
            let mut reroutes = core.proposal_recheck_project(&env.limits, project, env.wall);
            for _ in 0..reroutes.len() {
                routed.work.push(Work::Tasks(reroutes.pop().expect("policy holder recheck")));
            }
            routed.work.push(Work::People(people::Event::Decided {
                request,
                outcome: people::Outcome::PolicyChanged { project },
            }));
        }
        Err(why) => pool_refused(&mut routed.work, request, why),
    }
}

fn creation_executor(kind: &CreationKind, at: usize, requested: tasks::Executor) -> tasks::Executor {
    match kind {
        CreationKind::Batch { executors, .. } => *executors.get(at).expect("checked executor for every member"),
        CreationKind::Propose { .. } => requested,
    }
}

fn creation_parent(kind: &CreationKind) -> Option<u64> {
    match kind {
        CreationKind::Batch { beneath, .. } => *beneath,
        CreationKind::Propose { .. } => None,
    }
}

fn creation_holdings(
    core: &Core,
    out: &mut Queue<Output>,
    request: Token,
    (root, parent): (u64, Option<u64>),
    (new, executor): (&tasks::New, tasks::Executor),
    symbols: &[people::Symbol],
) {
    let parent_lineage = core.tasks.parent_lineage(parent);
    let recipes = match &new.recipes {
        Some(recipes) => Some(recipes.as_ref()),
        None if new.recipe.is_some() => match parent {
            Some(parent) => core.tasks.work(parent),
            None => None,
        },
        None => None,
    };
    let mut work_numbers = List::uncapped();
    if let Some(recipes) = recipes {
        for parameter in &recipes.parameters {
            if let tasks::Parameter::Number { .. } = parameter {
                work_numbers.push(parameter.clone()).expect("bounded work parameters");
            }
        }
    }
    let work_numbers = work_numbers.into_boxed();
    for &connector in core.config.resource_recipients() {
        let mut named = List::with_capacity(u32::try_from(symbols.len()).expect("bounded member symbols"));
        for symbol in symbols {
            if symbol.connector == connector {
                named.push(symbol.symbol).expect("at most the member symbols");
            }
        }
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Resources(contract::resources::Ask::Holdings {
                request,
                project: new.project,
                root,
                number: new.number,
                executor,
                spec: new.spec.clone(),
                work_numbers: work_numbers.clone(),
                tracked: new.tracked.is_some(),
                parent_lineage: parent_lineage.clone(),
                symbols: named.into_boxed(),
            }),
        )));
    }
}
