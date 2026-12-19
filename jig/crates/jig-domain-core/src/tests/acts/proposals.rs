//! New proposals need an accepting role; parties' words fit a run message.
use super::*;
use crate::engine::Request;
use jig_domain_contract as contract;
use jig_domain_contract::effects::{EffectForm, EffectKind, Recovery};

fn procedure_fixture() -> (Core, Limits, connector::EffectDescription) {
    let effect =
        EffectKind { kind: 5, form: EffectForm::Set, recovery: Recovery::Keyed, waits_for_dependencies: false };
    let (mut core, limits) = tree_core_with_kinds(Box::new([effect]), Box::new([]));
    let grant = authority::Grant {
        connector: 1,
        kind: 5,
        pattern: authority::Pattern { segments: Box::new([]), last: authority::Last::Open(Box::new([])) },
    };
    let mut rules = core.authority.rules().clone();
    let mut value = core.authority.policy(1).unwrap().clone();
    rules.ceiling.grants = Box::new([grant.clone()]);
    value.ceiling.grants = Box::new([grant]);
    value.roles[0].decides = authority::Proposals(16);
    core.authority = authority::Domain::new(rules, limits.authority).unwrap();
    let mut out = Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy: value }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    let mut row = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    row.executor = tasks::Executor::Procedure { connector: 1, code: 1 };
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(120)),
            creator: tasks::Party::Deployment { project: 1 },
            batch: Box::new([row]),
        },
    );
    let description = connector::EffectDescription {
        connector: 1,
        purpose: 19,

        effect: authority::Effect {
            connector: 1,
            kind: 5,
            name: authority::Name { segments: Box::new([b"target".as_slice().into()]) },
            state: [13; 32],
            price: None,
            access: authority::EffectAccess::Owned,
            additional: Box::new([]),
            guards: Box::new([]),
        },
    };
    let needed = authority::needs(&authority::Action::Effect(description.effect.clone())).unwrap();
    let action = tasks::ProposalAction::ProcedureEffect {
        connector: 1,
        authority: task_authority(&needed),
        step: 1,
        purpose: 19,
    };
    drop(core.proposal_admit_action(1, &action, Wall::EPOCH).expect("the policy ceiling admits this proposal"));
    assert_eq!(
        core.proposal_holder(&limits, 1, &action, false, None, Wall::EPOCH),
        Some(tasks::ProposalHolder::Policy { project: 1, kind: tasks::ProposalKind::Effect })
    );
    (core, limits, description)
}

#[test]
fn inspection_uses_the_stalls_next_holder_rule() {
    let (mut core, limits, description) = procedure_fixture();
    let needed = authority::needs(&authority::Action::Effect(description.effect)).unwrap();
    let action = tasks::ProposalAction::ProcedureEffect {
        connector: 1,
        authority: task_authority(&needed),
        step: 1,
        purpose: 19,
    };
    let current = tasks::ProposalHolder::Person(1);
    let since = core.decision.wall();
    send_task(
        &mut core,
        &limits,
        tasks::Event::Propose {
            reply_to: ReplyTo::new(Token::new(122)),
            proposal: tasks::Proposal {
                number: 10,
                proposer: 1,
                project: 1,
                action: action.clone(),
                reason: Box::new([]),
                as_holder: false,
                state: tasks::ProposalState::Pending { holder: current, since, holding: None },
            },
        },
    );
    assert!(core.inspection_proposal_has_further(1, 10));
    assert_eq!(
        core.inspection_proposal_has_further(1, 10),
        core.proposal_holder(&limits, 1, &action, false, Some(current), core.decision.wall()).is_some()
    );
    let mut policy = core.authority.policy(1).unwrap().clone();
    policy.ceiling.grants = Box::new([]);
    authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy }, &mut Queue::uncapped());
    assert!(!core.inspection_proposal_has_further(1, 10));
    assert_eq!(
        core.inspection_proposal_has_further(1, 10),
        core.proposal_holder(&limits, 1, &action, false, Some(current), core.decision.wall()).is_some()
    );
}

#[test]
fn a_procedure_step_proposing_what_nobody_may_accept_is_refused() {
    let (mut core, limits, description) = procedure_fixture();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut work = Queue::with_capacity(4);
    let mut out = Queue::with_capacity(4);
    crate::effects::procedure_propose(
        &mut core,
        &env,
        &mut work,
        &mut out,
        Token::new(121),
        crate::routing::effect::procedure::ProcedureCall { task: 1, step: 1, connector: 1 },
        &description,
    );
    let Some(Output::Port(Request::Ask(
        contract::Connector(1),
        contract::Ask::Effects(contract::effects::Ask::Drop { owner, answer: authority::Answer::Refuse, .. }),
    ))) = out.pop()
    else {
        unreachable!("the proposal is refused to its connector")
    };
    assert_eq!(owner, Token::new(121));
    let Some(Work::Tasks(tasks::Event::Procedure {
        task: 1,
        step: 1,
        decision: tasks::ProcedureDecision { end: StepEnd::Wait, .. },
        ..
    })) = work.pop()
    else {
        unreachable!("the refused procedure step waits");
    };
    assert_eq!(core.flights.procedure_proposal_flights(), 0);
}

/// A person's work, a task below it and a leaf below that, each with room beyond its own delegate.
fn chain(root: tasks::Executor) -> (Core, Limits) {
    let (mut core, limits) = tree_core();
    for (number, parent, budget) in [(1, None, 200), (2, Some(1), 50), (3, Some(2), 10)] {
        let funder = match parent {
            Some(parent) => tasks::Funder::Task(parent),
            None => tasks::Funder::Period { project: 1, period: 1 },
        };
        let mut row = new_row(&core, number, funder, None);
        row.numbers.budget = budget;
        row.authority.budget.spend = budget;
        if parent.is_none() {
            row.executor = root;
        }
        if number == 2 {
            row.authority.delegation = tasks::Delegation { tasks: 3, depth: 2, ..row.authority.delegation };
        }
        let creator = match parent {
            Some(parent) => tasks::Party::Task(parent),
            None => tasks::Party::Person(1),
        };
        send_task(
            &mut core,
            &limits,
            tasks::Event::Make {
                reads_project: false,
                maker: None,
                places: Box::new([]),
                reply_to: ReplyTo::new(Token::new(number)),
                creator,
                batch: Box::new([row]),
            },
        );
    }
    (core, limits)
}

#[test]
fn a_proposals_holder_is_the_nearest_covering_task_then_the_requesting_person_and_a_stall_passes_it_up() {
    use tasks::ProposalHolder::{Person, Task};
    let agent = tasks::Executor::Agent { charter: 1 };
    let procedure = tasks::Executor::Procedure { connector: 1, code: 1 };
    for (label, root, proposer, amends, after, expected) in [
        ("the covering requester", agent, 3, false, None, Task(2)),
        ("a stall passes to its requester", agent, 3, false, Some(Task(2)), Task(1)),
        ("a stall past the root", agent, 3, false, Some(Task(1)), Person(1)),
        ("an amendment of the requester goes above it", agent, 3, true, None, Task(1)),
        ("a procedure above does not decide", procedure, 2, false, None, Person(1)),
    ] {
        let (core, limits) = chain(root);
        let action = if amends {
            tasks::ProposalAction::Amend { task: 2, revision: 0, amendment: fixtures::unchanged(b"revise") }
        } else {
            let mut member = new_row(&core, 7, tasks::Funder::Task(proposer), None);
            member.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
            tasks::ProposalAction::Batch(Box::new([member]))
        };
        let held = core.proposal_holder(&limits, proposer, &action, false, after, Wall::EPOCH);
        assert_eq!(held, Some(expected), "{label}");
    }
}

#[test]
fn a_goal_accepted_as_its_persons_is_the_persons_own_and_outlives_the_task_that_proposed_it() {
    let (mut core, limits) = make_tree();
    sign_in(&mut core, &limits);
    let mut goal = new_row(&core, 5, tasks::Funder::Task(1), None);
    goal.authority.delegation.tasks = 1;
    goal.authority.delegation.depth = 1;
    send_task(
        &mut core,
        &limits,
        tasks::Event::Propose {
            reply_to: ReplyTo::new(Token::new(102)),
            proposal: tasks::Proposal {
                number: 10,
                proposer: 2,
                project: 1,
                action: tasks::ProposalAction::Batch(Box::new([goal])),
                reason: b"goal outlives chat".as_slice().into(),
                as_holder: true,
                state: tasks::ProposalState::Pending {
                    holder: tasks::ProposalHolder::Person(1),
                    since: Wall::EPOCH,
                    holding: None,
                },
            },
        },
    );
    let decided = ask_now(
        &mut core,
        &limits,
        1,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::DecideProposal {
                proposer: Proposer::Task(2),
                proposal: 10,
                decision: people::ProposalDecision::Accept,
                running: None,
            },
        ),
    );
    let people::Outcome::ProposalDecided { choice, .. } = decided else { panic!("decided: {decided:?}") };
    assert_eq!(choice, people::ProposalChoice::Accepted);
    let made = core.tasks.task(5).expect("the accepted goal is made");
    assert_eq!(made.requester, tasks::Party::Person(1), "owned by the accepting person, not by the proposer");
    send_task(
        &mut core,
        &limits,
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(104)),
            by: tasks::Party::Task(1),
            operation: tasks::Cancel { task: 2, reason: b"chat done".as_slice().into(), grace: None, message: None },
        },
    );
    assert!(core.tasks.task(5).is_some(), "the person's goal survives the cancelled subtree");
}
