//! A member's symbols and connector refusals (domain/tasks/holds.md, 1 and 2).

mod idle;
use super::{
    fill::{ask, goal, signed_in},
    *,
};
use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use core::hash::{BuildHasher, BuildHasherDefault};
use jig_domain_contract as contract;
use jig_domain_contract::ops;
use std::hash::DefaultHasher;

const OWNER: u64 = 1;
const CHILD: u64 = 2;
const HOLDER: u64 = 7;
const FIRST_CONNECTOR: u16 = 1;
const SYMBOL_CONNECTOR: u16 = 2;
const UNKNOWN_CONNECTOR: u16 = 3;
const OWN_RESOURCE: u16 = 1;
const SECOND_RESOURCE: u16 = 2;
// The fixture configures two connectors, each asked once per member.
const CONNECTORS: usize = 2;

fn party_core() -> (Core, Env<Limits>) {
    party_core_declaring(&[FIRST_CONNECTOR, SYMBOL_CONNECTOR])
}

fn party_core_declaring(resources: &[u16]) -> (Core, Env<Limits>) {
    let limits = limits();
    let config = config(41);
    let declarations = fixture_declarations(&config, resources, &[], &[]);
    let mut core = core_with_declarations(config, &limits, &declarations);
    let env = Env { limits, now: Time::ZERO, wall: Wall::EPOCH };
    signed_in(&mut core, &env);
    (core, env)
}

fn symbolic_goal(connector: u16) -> jig_domain_people::PartyIntent {
    let intent = goal();
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("goal creation")
    };
    batch[0].symbols = Box::new([people::Symbol { connector, symbol: OWN_RESOURCE }]);
    jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(project),
        jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
    )
}

fn holdings_request(mut out: Queue<Output>) -> Token {
    let mut asked = 0_usize;
    let mut request = None;
    while let Some(next) = out.pop() {
        if let Output::Port(Request::Ask(
            _,
            contract::Ask::Resources(contract::resources::Ask::Holdings { request: token, .. }),
        )) = next
        {
            request = Some(token);
            asked = asked.checked_add(1).unwrap();
        }
    }
    assert_eq!(asked, CONNECTORS);
    request.expect("a holdings request")
}

fn person_refusal(mut out: Queue<Output>, which: people::LimitKind) {
    let mut reply = None;
    while let Some(next) = out.pop() {
        match next {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Held(held)) => {
                if let Peer::Party(crate::engine::party::Out::Reply { reply: value, .. }) = held {
                    assert!(reply.replace(value).is_none(), "one terminal answer");
                }
            }
            Output::Port(Request::Ask(..) | Request::AskDecided(..)) => panic!("a refusal asks no connector"),
            Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(_))))) => {
                panic!("a refusal makes no task")
            }
            Output::Port(Request::Write(_) | Request::Now(_)) | Output::Host(_) => {}
        }
    }
    assert_eq!(reply, Some(people::Reply::Outcome(people::Outcome::refused(people::Refusal::Limit { which }))));
}

#[test]
fn a_members_symbols_reach_only_their_connector_with_whether_it_is_tracked() {
    let (mut core, env) = party_core();
    let requests = symbol_asks(ask(&mut core, &env, symbolic_goal(SYMBOL_CONNECTOR)));
    assert_eq!(
        requests.as_ref(),
        &[
            (FIRST_CONNECTOR, Box::from([]), true, OWNER, OWNER),
            (SYMBOL_CONNECTOR, Box::from([OWN_RESOURCE]), true, OWNER, OWNER),
        ]
    );
}

#[test]
fn a_persons_batch_beneath_a_child_asks_each_members_holdings_under_the_tree_root() {
    const PARENT: u64 = 3;
    let (_, mut limits) = tree_core();
    limits.authority.batch = 2;
    let config = config(41);
    let declarations = fixture_declarations(&config, &[FIRST_CONNECTOR, SYMBOL_CONNECTOR], &[], &[]);
    let mut core = core_with_declarations(config, &limits, &declarations);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    signed_in(&mut core, &env);
    let mut root = new_row(&core, OWNER, tasks::Funder::Period { project: 1, period: 1 }, None);
    root.authority.delegation.tasks = 8;
    fixtures::make_batch(&mut core, &env.limits, tasks::Party::Person(OWNER), Box::new([root]));
    let mut child = new_row(&core, CHILD, tasks::Funder::Task(OWNER), None);
    child.authority.delegation.tasks = 4;
    fixtures::make_batch(&mut core, &env.limits, tasks::Party::Task(OWNER), Box::new([child]));
    let mut parent = new_row(&core, PARENT, tasks::Funder::Task(CHILD), None);
    parent.numbers.budget = 5;
    parent.authority.budget.spend = 5;
    parent.authority.delegation.tasks = 2;
    fixtures::make_batch(&mut core, &env.limits, tasks::Party::Task(CHILD), Box::new([parent]));
    assert_eq!(core.tasks.root(PARENT), Some(OWNER));
    core.counters.deployment.tasks = PARENT;
    let mut member = fixtures::member(b"nested goal", 1);
    member.tracked = Some(1);
    member.symbols = Box::new([people::Symbol { connector: SYMBOL_CONNECTOR, symbol: OWN_RESOURCE }]);
    let mut out = ask(
        &mut core,
        &env,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Delegate { task: PARENT, batch: Box::new([member.clone(), member]) },
        ),
    );
    for number in [4, 5] {
        let mut request = None;
        let mut connectors = List::with_capacity(u32::try_from(CONNECTORS).unwrap());
        while let Some(next) = out.pop() {
            if let Output::Port(Request::Ask(
                contract::Connector(connector),
                contract::Ask::Resources(contract::resources::Ask::Holdings {
                    request: token,
                    root,
                    number: new,
                    parent_lineage,
                    ..
                }),
            )) = next
            {
                assert_eq!(root, OWNER);
                assert_eq!(parent_lineage.as_ref(), [PARENT, CHILD, OWNER]);
                assert_eq!(new, number);
                connectors.push(connector).unwrap();
                request = Some(token);
            } else if let Output::Port(Request::Held(held)) = next {
                panic!("delegate was not asked: {held:?}");
            }
        }
        assert_eq!(connectors.as_slice(), &[FIRST_CONNECTOR, SYMBOL_CONNECTOR]);
        let request = request.expect("each member asks both connectors");
        for connector in connectors.into_boxed() {
            let mut answered = connector_step(
                &mut core,
                &env,
                connector,
                contract::Up::Resources(contract::resources::Up::Holdings {
                    request,
                    holdings: Some(Box::new([])),
                    refused: None,
                }),
            );
            while let Some(next) = answered.pop() {
                out.push(next);
            }
        }
    }
    for number in [4, 5] {
        assert_eq!(core.tasks.root(number), Some(OWNER), "final delegate batch: {out:?}");
    }
    assert!(core.decision.judgements().outstanding().is_none(), "both declarers answered each member");
    drop(finish_decision(&mut core, &env));
}

#[test]
fn a_symbol_naming_no_connector_refuses_the_batch_before_any_ask() {
    let (mut core, env) = party_core();
    person_refusal(ask(&mut core, &env, symbolic_goal(UNKNOWN_CONNECTOR)), people::LimitKind::HoldKind);
    assert!(core.tasks.task(OWNER).is_none());
}

fn refused_person(refused: Option<HoldingsRefusal>, which: people::LimitKind) {
    let (mut core, env) = party_core_declaring(&[SYMBOL_CONNECTOR]);
    let mut requests = ask(&mut core, &env, symbolic_goal(SYMBOL_CONNECTOR));
    let mut requested = None;
    while let Some(next) = requests.pop() {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Resources(contract::resources::Ask::Holdings { request, .. }),
        )) = next
        {
            assert_eq!(connector, SYMBOL_CONNECTOR);
            assert!(requested.replace(request).is_none());
        }
    }
    let request = requested.expect("only the resource declarer is asked");
    person_refusal(
        connector_step(
            &mut core,
            &env,
            SYMBOL_CONNECTOR,
            contract::Up::Resources(contract::resources::Up::Holdings { request, holdings: None, refused }),
        ),
        which,
    );
    assert!(core.tasks.task(OWNER).is_none());
}

#[test]
fn a_connector_refusing_a_symbol_refuses_the_persons_batch_and_makes_nothing() {
    refused_person(Some(HoldingsRefusal::Symbol { symbol: OWN_RESOURCE }), people::LimitKind::HoldKind);
}

#[test]
fn a_connector_naming_a_holder_refuses_the_persons_batch_without_naming_it() {
    refused_person(Some(HoldingsRefusal::Held { holder: HOLDER }), people::LimitKind::HoldTaken);
}

#[test]
fn an_unnamed_holdings_failure_keeps_the_persons_holds_refusal() {
    refused_person(None, people::LimitKind::Holds);
}

#[test]
fn a_project_deleted_while_its_connectors_answer_refuses_the_batch() {
    let intent = goal();
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("goal creation")
    };
    for creation in [
        goal(),
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Propose {
                reason: Box::new([]),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(batch)),
            },
        ),
    ] {
        let (mut core, env) = party_core();
        let request = holdings_request(ask(&mut core, &env, creation));
        let mut work = Queue::uncapped();
        let mut out = Queue::uncapped();
        deletion::begin(&mut core, &env, &mut work, &mut out, Token::new(90), project, None).unwrap();
        drop(connector_step(
            &mut core,
            &env,
            FIRST_CONNECTOR,
            contract::Up::Resources(contract::resources::Up::Holdings {
                request,
                holdings: Some(Box::new([])),
                refused: None,
            }),
        ));
        let mut out = connector_step(
            &mut core,
            &env,
            SYMBOL_CONNECTOR,
            contract::Up::Resources(contract::resources::Up::Holdings {
                request,
                holdings: Some(Box::new([])),
                refused: None,
            }),
        );
        let mut reply = None;
        while let Some(next) = out.pop() {
            match next {
                Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
                Output::Port(Request::Held(held)) => {
                    if let Peer::Party(crate::engine::party::Out::Reply { reply: value, .. }) = held {
                        assert!(reply.replace(value).is_none(), "one terminal answer");
                    }
                }
                Output::Port(Request::Write(Write::Save(Record::Tasks(
                    tasks::Stored::Live(_) | tasks::Stored::Ledger(_) | tasks::Stored::PersonProposal(_),
                )))) => panic!("a refused creation makes no task, funding or proposal"),
                Output::Port(Request::Write(_) | Request::Now(_) | Request::Ask(..) | Request::AskDecided(..))
                | Output::Host(_) => {}
            }
        }
        assert_eq!(reply, Some(people::Reply::Outcome(people::Outcome::refused(people::Refusal::Unknown))));
        assert!(core.tasks.task(OWNER).is_none());
        assert!(
            core.tasks.funding(tasks::Funder::Pool { project, person: OWNER, period: core.period(project) }).is_none()
        );
    }
}

fn delegate(core: &Core) -> Delegate {
    let mut member = new_row(core, CHILD, tasks::Funder::Task(OWNER), None);
    member.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: jig_domain_tasks::CharterScope::Project,
        executor: member.executor,
        spec: member.spec,
        contract: member.contract,
        authority: member.authority,
        deadline: member.deadline,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(member.wake),
        tracked: None,
        label: member.label,
        flags: member.flags,
        budget: people::Budget::Named,
    }
}

fn delegate_core() -> (Core, Env<Limits>) {
    let (mut core, env) = party_core();
    make_task(&mut core, &env.limits, OWNER);
    core.counters.deployment.tasks = OWNER;
    core.runs.seed_proof(OWNER, RunProof::claimed(OWNER, 1, 1, None, fleet::HostKind::Worker));
    (core, env)
}

fn refused_delegate(refused: Option<HoldingsRefusal>, expected: tasks::Problem) {
    let (mut core, env) = delegate_core();
    let batch = Box::new([delegate(&core)]);
    let key = CallKey { task: OWNER, attempt: 1, completion: 1, position: 0 };
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::run_act(
            key,
            ReplyTo::new(Token::new(7300)),
            1,
            ops::Op::Create { batch: ops::Batch::Tasks(batch) },
            None,
        ),
    );
    let mut token = None;
    let mut asks = 0_usize;
    while let Some(next) = out.pop() {
        if let Output::Port(Request::Ask(
            _,
            contract::Ask::Resources(contract::resources::Ask::DelegateHoldings { request, members, .. }),
        )) = next
        {
            assert_eq!(members[0].parent_lineage.as_ref(), [OWNER]);
            token = Some(request);
            asks = asks.checked_add(1).unwrap();
        }
    }
    assert_eq!(asks, CONNECTORS);
    let request = token.expect("delegation asks for holdings");
    drop(connector_step(
        &mut core,
        &env,
        SYMBOL_CONNECTOR,
        contract::Up::Resources(contract::resources::Up::DelegateHoldings { request, holdings: None, refused }),
    ));
    let mut out = connector_step(
        &mut core,
        &env,
        FIRST_CONNECTOR,
        contract::Up::Resources(contract::resources::Up::DelegateHoldings {
            request,
            holdings: Some(Box::new([Box::new([])])),
            refused: None,
        }),
    );
    let mut part = None;
    while let Some(next) = out.pop() {
        if let Output::Port(Request::Held(held)) = next
            && let Peer::Hosting(Assemble::Answer { part: value, .. }) = held
        {
            assert!(part.replace(value).is_none(), "one terminal answer");
        }
    }
    assert_eq!(part, Some(CallPart::DelegationRefused(expected)));
    assert!(core.tasks.task(CHILD).is_none());
    assert!(core.tasks.task(OWNER).unwrap().delegates.is_empty());
}

#[test]
fn a_connector_naming_a_holder_refuses_a_delegate_batch_naming_it() {
    refused_delegate(
        Some(HoldingsRefusal::Held { holder: HOLDER }),
        tasks::Problem::naming(Some(CHILD), tasks::Refusal::HoldTaken, &[HOLDER]),
    );
}

#[test]
fn a_connector_refusing_a_symbol_names_the_delegate_member() {
    refused_delegate(
        Some(HoldingsRefusal::Symbol { symbol: OWN_RESOURCE }),
        tasks::Problem::new(Some(CHILD), tasks::Refusal::HoldKind),
    );
}

#[test]
fn an_unnamed_holdings_failure_keeps_the_delegate_holds_refusal() {
    refused_delegate(None, tasks::Problem::new(None, tasks::Refusal::Holds));
}

fn procedure_batch(resources: &[u16]) -> (Core, Env<Limits>, u64, List<(u16, Token)>) {
    let (mut core, env) = party_core_declaring(resources);
    let mut parent = new_row(&core, OWNER, tasks::Funder::Period { project: 1, period: 1 }, None);
    parent.executor = tasks::Executor::Procedure { connector: SYMBOL_CONNECTOR, code: 1 };
    send_task(
        &mut core,
        &env.limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(7301)),
            creator: tasks::Party::Person(OWNER),
            batch: Box::new([parent]),
        },
    );
    core.counters.deployment.tasks = OWNER;
    let batch = Box::new([delegate(&core)]);
    let (_, _, step_number) = core.tasks.procedure_due(OWNER).expect("due procedure");
    let mut out = connector_step(
        &mut core,
        &env,
        SYMBOL_CONNECTOR,
        contract::Up::Procedures(contract::procedures::Up::Step {
            task: OWNER,
            step: step_number,
            code: 1,
            decision: ProcedureStep {
                card: None,
                ops: Box::new([jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::Tasks(batch),
                }]),
                ..ProcedureStep::new(StepEnd::Wait)
            },
        }),
    );
    let mut asks = List::with_capacity(u32::try_from(resources.len()).unwrap());
    while let Some(next) = out.pop() {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Resources(contract::resources::Ask::ProcedureHoldings { request, task, step, members }),
        )) = next
        {
            assert_eq!((task, step), (OWNER, step_number));
            assert_eq!(members[0].parent_lineage.as_ref(), [OWNER]);
            asks.push((connector, request)).expect("one ask per resource connector");
        }
    }
    (core, env, step_number, asks)
}

fn empty_procedure_holdings() -> Box<[Box<[tasks::Holding]>]> {
    Box::new([Box::new([])])
}

fn procedure_answer(
    core: &mut Core,
    env: &Env<Limits>,
    connector: u16,
    request: Token,
    holdings: Option<Box<[Box<[tasks::Holding]>]>>,
    refused: Option<HoldingsRefusal>,
) -> Queue<Output> {
    connector_step(
        core,
        env,
        connector,
        contract::Up::Resources(contract::resources::Up::ProcedureHoldings { request, holdings, refused }),
    )
}

fn refused_procedure(refused: Option<HoldingsRefusal>, expected: tasks::Problem) {
    let (mut core, env, step_number, asks) = procedure_batch(&[SYMBOL_CONNECTOR]);
    let [(SYMBOL_CONNECTOR, request)] = asks.as_slice() else { panic!("one ask of the procedure's connector") };
    let mut out = procedure_answer(&mut core, &env, SYMBOL_CONNECTOR, *request, None, refused);
    let mut refusal = None;
    while let Some(next) = out.pop() {
        if let Output::Port(Request::Ask(
            contract::Connector(SYMBOL_CONNECTOR),
            contract::Ask::Procedures(contract::procedures::Ask::StepRefused { task, step, why, .. }),
        )) = next
        {
            assert_eq!((task, step), (OWNER, step_number));
            assert!(refusal.replace(why).is_none(), "one step refusal");
        }
    }
    assert_eq!(
        refusal,
        Some(jig_domain_contract::ops::Refused { at: None, why: jig_domain_contract::ops::Why::Problem(expected) })
    );
    assert!(core.tasks.task(CHILD).is_none());
    assert!(core.tasks.task(OWNER).unwrap().delegates.is_empty());
}

#[test]
fn a_connector_naming_a_holder_refuses_a_procedure_batch_naming_it() {
    refused_procedure(
        Some(HoldingsRefusal::Held { holder: HOLDER }),
        tasks::Problem::naming(Some(CHILD), tasks::Refusal::HoldTaken, &[HOLDER]),
    );
}

#[test]
fn a_connector_refusing_a_symbol_names_the_procedure_member() {
    refused_procedure(
        Some(HoldingsRefusal::Symbol { symbol: OWN_RESOURCE }),
        tasks::Problem::new(Some(CHILD), tasks::Refusal::HoldKind),
    );
}

#[test]
fn an_unnamed_holdings_failure_keeps_the_procedures_holds_refusal() {
    refused_procedure(None, tasks::Problem::new(Some(OWNER), tasks::Refusal::Holds));
}

#[test]
fn a_procedure_batch_lands_after_both_connectors_in_either_order() {
    for (first, last) in [(FIRST_CONNECTOR, SYMBOL_CONNECTOR), (SYMBOL_CONNECTOR, FIRST_CONNECTOR)] {
        let (mut core, env, step_number, asks) = procedure_batch(&[FIRST_CONNECTOR, SYMBOL_CONNECTOR]);
        let [(FIRST_CONNECTOR, request), (SYMBOL_CONNECTOR, second_request)] = asks.as_slice() else {
            panic!("one ask of each resource connector")
        };
        assert_eq!(request, second_request);
        let Some(flight::Flight::ProcedureCreation { .. }) = core.flights.get(skein_lib::Id::from_token(*request))
        else {
            panic!("the request names a procedure holdings flight");
        };

        let early = procedure_answer(&mut core, &env, first, *request, Some(empty_procedure_holdings()), None);
        assert!(early.is_empty());
        assert!(core.tasks.task(CHILD).is_none());
        let out = procedure_answer(&mut core, &env, last, *request, Some(empty_procedure_holdings()), None);
        let mut made = None;
        for output in &out {
            if let Output::Port(Request::Ask(
                contract::Connector(SYMBOL_CONNECTOR),
                contract::Ask::Procedures(contract::procedures::Ask::StepMade { task, step, tasks, .. }),
            )) = output
            {
                assert!(made.replace((*task, *step, tasks.as_ref())).is_none(), "one terminal answer");
            }
        }
        assert_eq!(made, Some((OWNER, step_number, [CHILD].as_slice())));
        assert_eq!(core.tasks.task(OWNER).unwrap().delegates.as_ref(), [CHILD]);
        assert!(core.flights.get(skein_lib::Id::from_token(*request)).is_none());
    }
}

fn assert_ignored_procedure_answer(core: &mut Core, env: &Env<Limits>, request: Token) {
    let hasher = BuildHasherDefault::<DefaultHasher>::default();
    let before = hasher.hash_one(&*core);
    let out = procedure_answer(core, env, SYMBOL_CONNECTOR, request, Some(empty_procedure_holdings()), None);
    assert!(out.is_empty());
    assert_eq!(before, hasher.hash_one(&*core));
}

#[test]
fn an_answer_for_a_finished_procedure_holdings_flight_is_ignored() {
    for holdings in [Some(empty_procedure_holdings()), None] {
        let (mut core, env, _, asks) = procedure_batch(&[SYMBOL_CONNECTOR]);
        let [(SYMBOL_CONNECTOR, request)] = asks.as_slice() else { panic!("one procedure holdings ask") };
        drop(procedure_answer(&mut core, &env, SYMBOL_CONNECTOR, *request, holdings, None));
        assert_ignored_procedure_answer(&mut core, &env, *request);
    }
}

#[test]
fn a_procedure_holdings_answer_leaves_an_unrelated_flight_live() {
    use crate::routing::flight::{Flight, Internal};
    let (mut core, env) = party_core_declaring(&[SYMBOL_CONNECTOR]);
    let request = core.flights.internal(Internal::Admission);
    assert_ignored_procedure_answer(&mut core, &env, request);
    let Some(Flight::Internal(Internal::Admission)) = core.flights.land_task(request) else {
        panic!("the original flight can still land");
    };
}

type SymbolAsk = (u16, Box<[u16]>, bool, u64, u64);

fn symbol_asks(mut out: Queue<Output>) -> Box<[SymbolAsk]> {
    let mut asks = List::with_capacity(u32::try_from(CONNECTORS).unwrap());
    while let Some(next) = out.pop() {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Resources(contract::resources::Ask::Holdings { symbols, tracked, number, root, .. }),
        )) = next
        {
            asks.push((connector, symbols, tracked, number, root)).unwrap();
        }
    }
    asks.into_boxed()
}

#[test]
fn a_proposals_members_keep_their_symbol_order_and_tracking_separately() {
    let (mut core, env) = party_core();
    let intent = symbolic_goal(FIRST_CONNECTOR);
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("goal")
    };
    let tracked = batch[0].clone();
    let mut untracked = fixtures::member(b"untracked", 100);
    untracked.symbols = Box::new([
        people::Symbol { connector: SYMBOL_CONNECTOR, symbol: SECOND_RESOURCE },
        people::Symbol { connector: SYMBOL_CONNECTOR, symbol: OWN_RESOURCE },
    ]);
    batch = Box::new([tracked, untracked]);
    let mut out = ask(
        &mut core,
        &env,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Propose {
                reason: Box::new([]),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(batch)),
            },
        ),
    );
    let mut request = None;
    let mut first = Queue::uncapped();
    while let Some(next) = out.pop() {
        if let Output::Port(Request::Ask(
            _,
            contract::Ask::Resources(contract::resources::Ask::Holdings { request: token, .. }),
        )) = &next
        {
            request = Some(*token);
        }
        first.push(next);
    }
    assert_eq!(
        symbol_asks(first).as_ref(),
        &[
            (FIRST_CONNECTOR, Box::from([OWN_RESOURCE]), true, OWNER, OWNER),
            (SYMBOL_CONNECTOR, Box::from([]), true, OWNER, OWNER),
        ]
    );
    let request = request.expect("the first member asks for holdings");
    drop(connector_step(
        &mut core,
        &env,
        FIRST_CONNECTOR,
        contract::Up::Resources(contract::resources::Up::Holdings {
            request,
            holdings: Some(Box::new([])),
            refused: None,
        }),
    ));
    let out = connector_step(
        &mut core,
        &env,
        SYMBOL_CONNECTOR,
        contract::Up::Resources(contract::resources::Up::Holdings {
            request,
            holdings: Some(Box::new([])),
            refused: None,
        }),
    );
    assert_eq!(
        symbol_asks(out).as_ref(),
        &[
            (FIRST_CONNECTOR, Box::from([]), false, CHILD, CHILD),
            (SYMBOL_CONNECTOR, Box::from([SECOND_RESOURCE, OWN_RESOURCE]), false, CHILD, CHILD),
        ]
    );
}
