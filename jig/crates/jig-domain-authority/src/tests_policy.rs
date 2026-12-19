//! Independent check cells, fitting laws and bounded policy memory.

use alloc::boxed::Box;

use skein_lib::{Duration, Queue, Wall, bytes::copy_of};

use crate::{
    Action, Answer, Authority, BatchAsk, Call, CallAsk, Delegate, Domain, Effect, EffectAccess, EffectAsk,
    EffectResource, Event, Finding, Given, Grant, Guard, Holder, Judge, Lack, Last, Limits, Models, Name, Numbers,
    Pattern, PersonAsk, PersonRequest, PolicyFact, PolicyRefusal, ProposalKind, Proposals, Requests, Requirement,
    RunAsk, Scopes, Source, Tools, Verdict, Write, Writer, at_most, check_batch, check_call, check_effect,
    check_request, check_run, covers, fits, needs, resolve_task_grants, stored_finding_limit,
};

use crate::tests_fixtures::*;

const NO_LACKS: crate::Lacks = crate::Lacks {
    tools: false,
    grants: false,
    executors: false,
    tasks: false,
    depth: false,
    spend: false,
    deadline: false,
    notes: false,
    models: false,
};

// One deficit for each independent component compared by fits.
const FITTING_DEFICITS: [Lack; 9] = [
    Lack::Tools,
    Lack::Grants,
    Lack::Executors,
    Lack::Tasks,
    Lack::Depth,
    Lack::Spend,
    Lack::Deadline,
    Lack::Notes,
    Lack::Models,
];

fn findings() -> Queue<Finding> {
    Queue::uncapped()
}

fn effect() -> Effect {
    Effect {
        connector: 1,
        kind: 1,
        name: Name { segments: Box::new([copy_of(b"object")]) },
        state: [1; 32],
        price: None,
        access: EffectAccess::Owned,
        additional: Box::new([]),
        guards: Box::new([]),
    }
}

fn fact(kind: u16, status: Verdict) -> Given {
    Given {
        judge: Judge { connector: 1, requirement: kind, parameters: 0 },
        verdict: status,
        at: Wall::from_nanos(0),
        state: effect().state,
    }
}

fn child(spend: u64) -> Delegate {
    let mut child = authority();
    child.budget.spend = spend;
    child.delegation.tasks = 0;
    child.delegation.depth = 0;
    Delegate { executor: crate::Executor::Charter(1), authority: child, symbolic: Box::new([]) }
}

fn saw(why: &Queue<Finding>, finding: Finding) -> bool {
    for actual in why {
        if *actual == finding {
            return true;
        }
    }
    false
}

#[test]
#[expect(clippy::too_many_lines, reason = "the independent effect cells cover the complete strictness matrix")]
fn effect_cells_use_pinned_facts_and_the_independent_strictest_statement() {
    for task_granted in [false, true] {
        for project_granted in [false, true] {
            for status in [Verdict::Wait, Verdict::Met, Verdict::Refuse] {
                for pinned in [false, true] {
                    let mut ceiling = authority();
                    if !project_granted {
                        ceiling.grants = Box::new([]);
                    }
                    let domain = domain_with(authority(), ceiling);
                    let mut task = authority();
                    if !task_granted {
                        task.grants = Box::new([]);
                    }
                    let ask = EffectAsk {
                        project: 1,
                        authority: task,
                        numbers: numbers(100),
                        effect: effect(),
                        now: Wall::from_nanos(0),
                    };
                    let mut reported = fact(7, status);
                    if !pinned {
                        reported.state = [2; 32];
                    }
                    let mut why = findings();
                    let actual = check_effect(&domain, &ask, &[reported, fact(8, Verdict::Met)], &mut why);
                    let expected = if !project_granted || (pinned && status == Verdict::Refuse) {
                        Answer::Refuse
                    } else if !task_granted {
                        Answer::Propose
                    } else if !pinned || status != Verdict::Met {
                        Answer::Wait
                    } else {
                        Answer::Allow
                    };
                    assert_eq!(
                        actual, expected,
                        "task={task_granted}, project={project_granted}, status={status:?}, pinned={pinned}"
                    );
                    assert!(why.len() <= stored_finding_limit(&LIMITS).unwrap(), "all findings fit their bound");
                }
            }
        }
    }
    let domain = domain();
    let ask = EffectAsk {
        project: 1,
        authority: authority(),
        numbers: numbers(100),
        effect: effect(),
        now: Wall::from_nanos(0),
    };
    for wrong in 0_u8..3 {
        let mut reported = fact(7, Verdict::Met);
        match wrong {
            0 => reported.judge.connector = 2,
            1 => reported.judge.requirement = 9,
            _ => reported.judge.parameters = 9,
        }
        let mut why = findings();
        assert_eq!(check_effect(&domain, &ask, &[reported, fact(8, Verdict::Met)], &mut why), Answer::Wait);
    }
    let mut why = findings();
    assert_eq!(
        check_effect(
            &domain,
            &ask,
            &[fact(7, Verdict::Met), fact(7, Verdict::Refuse), fact(8, Verdict::Met)],
            &mut why
        ),
        Answer::Refuse
    );
    let mut why = findings();
    assert_eq!(
        check_effect(&domain, &ask, &[fact(7, Verdict::Met), fact(7, Verdict::Wait), fact(8, Verdict::Met)], &mut why),
        Answer::Wait
    );
    let mut why = findings();
    assert_eq!(check_effect(&domain, &ask, &[], &mut why), Answer::Wait);
    let mut different = ask.clone();
    different.effect.kind = 2;
    let mut why = findings();
    assert_eq!(
        check_effect(&domain, &different, &[], &mut why),
        Answer::Allow,
        "requirements match exact kinds, not grant implications"
    );
    let mut different = ask.clone();
    different.effect.connector = 2;
    let mut why = findings();
    assert_eq!(check_effect(&domain, &different, &[], &mut why), Answer::Refuse);
    assert!(saw(&why, Finding::Grant { source: Source::Deployment }), "deployment ceiling is independently checked");
    let mut missing = ask.clone();
    missing.project = 99;
    let mut why = findings();
    assert_eq!(check_effect(&domain, &missing, &[], &mut why), Answer::Refuse);
    assert!(saw(&why, Finding::UnknownProject), "missing policy is a refusal");
    let mut huge = ask;
    huge.effect.name.segments = Box::new([copy_of(b"too-long-name")]);
    let mut why = findings();
    assert_eq!(check_effect(&domain, &huge, &[], &mut why), Answer::Refuse);
    assert!(saw(&why, Finding::Oversized), "names are refused at admission");
}

#[test]
fn effective_effect_access_and_price_follow_live_ceiling_and_remaining_funding() {
    let mut domain = domain();
    let mut ask = EffectAsk {
        project: 1,
        authority: authority(),
        numbers: Numbers { budget: 100, spent: 30, spent_below: 0, reserved: 20 },
        effect: effect(),
        now: Wall::EPOCH,
    };
    let given = [fact(7, Verdict::Met), fact(8, Verdict::Met)];
    for (price, expected, finding) in [
        (None, Answer::Allow, None),
        (Some(50), Answer::Allow, None),
        (Some(51), Answer::Propose, Some(Finding::Price { source: Source::Task })),
        (Some(101), Answer::Refuse, Some(Finding::Price { source: Source::Project })),
    ] {
        ask.effect.price = price;
        let mut why = findings();
        assert_eq!(check_effect(&domain, &ask, &given, &mut why), expected);
        if let Some(finding) = finding {
            assert!(saw(&why, finding));
        }
    }
    ask.effect.price = None;
    for (access, expected) in [
        (EffectAccess::Owned, Answer::Allow),
        (EffectAccess::Participant, Answer::Allow),
        (EffectAccess::Context, Answer::Refuse),
        (EffectAccess::Unavailable, Answer::Refuse),
    ] {
        ask.effect.access = access;
        let mut why = findings();
        assert_eq!(check_effect(&domain, &ask, &given, &mut why), expected);
        if expected == Answer::Refuse {
            assert!(saw(&why, Finding::ResourceAccess));
        }
    }
    ask.effect.access = EffectAccess::Owned;
    let mut narrowed = authority();
    narrowed.grants = Box::new([]);
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: policy(narrowed) }),
        PolicyFact::Changed { project: 1 }
    );
    let mut why = findings();
    assert_eq!(check_effect(&domain, &ask, &given, &mut why), Answer::Refuse);
    assert!(saw(&why, Finding::Grant { source: Source::Project }));
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: policy(authority()) }),
        PolicyFact::Changed { project: 1 }
    );
    ask.authority.grants = Box::new([]);
    let mut why = findings();
    assert_eq!(check_effect(&domain, &ask, &given, &mut why), Answer::Propose);
    assert!(saw(&why, Finding::Grant { source: Source::Task }), "widening does not change a live task");
}

#[test]
fn an_effect_checks_every_resource_and_proposes_every_exact_grant() {
    let domain = domain();
    let mut ask =
        EffectAsk { project: 1, authority: authority(), numbers: numbers(100), effect: effect(), now: Wall::EPOCH };
    ask.effect.additional = Box::new([EffectResource {
        name: Name { segments: Box::new([copy_of(b"other")]) },
        access: EffectAccess::Participant,
    }]);
    let given = [fact(7, Verdict::Met), fact(8, Verdict::Met)];
    let mut why = findings();
    assert_eq!(check_effect(&domain, &ask, &given, &mut why), Answer::Allow);
    let needed = needs(&Action::Effect(ask.effect.clone())).unwrap();
    assert_eq!(needed.grants.len(), 2);
    assert_eq!(needed.grants[1].pattern.last, Last::Exact(copy_of(b"other")));
    ask.authority.grants = Box::new([needed.grants[0].clone()]);
    let mut why = findings();
    assert_eq!(check_effect(&domain, &ask, &given, &mut why), Answer::Propose);
    assert!(saw(&why, Finding::Grant { source: Source::Task }));
    ask.effect.additional[0].access = EffectAccess::Context;
    let mut why = findings();
    assert_eq!(check_effect(&domain, &ask, &given, &mut why), Answer::Refuse);
    assert!(saw(&why, Finding::ResourceAccess));
}

#[test]
fn priced_effect_proposals_need_and_charge_the_accepter() {
    let domain = domain();
    let mut effect = effect();
    effect.price = Some(35);
    let needed = needs(&Action::Effect(effect.clone())).unwrap();
    assert_eq!(needed.budget.spend, 35);
    let mut holder = Holder::Task {
        project: 1,
        authority: authority(),
        numbers: Numbers { budget: 100, spent: 60, spent_below: 0, reserved: 0 },
        tasks_left: 10,
    };
    assert!(covers(&domain, &needed, &holder, 0));
    let Holder::Task { numbers, .. } = &mut holder else { unreachable!() };
    numbers.spent = 66;
    assert!(!covers(&domain, &needed, &holder, 0), "coverage uses current holder funding");
    let ask = PersonAsk {
        project: 1,
        role: 7,
        pool: Numbers { budget: 100, spent: 40, spent_below: 0, reserved: 0 },
        tasks_left: 10,
        request: PersonRequest::Accept(Action::Effect(effect)),
    };
    let mut why = findings();
    let checked = check_request(&domain, &ask, &mut why);
    assert_eq!(checked.answer, Answer::Allow);
    assert_eq!(checked.numbers.unwrap().spent, 75, "acceptance charges the maximum to the accepter");
    let mut short = ask;
    short.pool.spent = 70;
    let mut why = findings();
    assert_eq!(check_request(&domain, &short, &mut why).answer, Answer::Refuse);
    assert!(saw(&why, Finding::Price { source: Source::Role }));
}

#[test]
fn generic_judges_obey_guard_and_observation_cells() {
    for guarded in [false, true] {
        for effect_guards in [false, true] {
            for verdict in [Verdict::Met, Verdict::Wait, Verdict::Refuse] {
                for age in [0, 1_000_000_000, 1_000_000_001] {
                    let mut configured = rules(authority());
                    configured.requirements[0].judge.connector = 2;
                    configured.requirements[0].guard =
                        if guarded { Guard::Guarded } else { Guard::Observed { freshness: Duration::from_secs(1) } };
                    configured.requirements[0].must_be_guarded = guarded;
                    let mut domain = Domain::new(configured, LIMITS).unwrap();
                    assert_eq!(
                        apply(&mut domain, Event::Policy { project: 1, policy: policy(authority()) }),
                        PolicyFact::Added { project: 1 }
                    );
                    let judge = domain.rules().requirements[0].judge;
                    let mut effect = effect();
                    if effect_guards {
                        effect.guards = Box::new([judge]);
                    }
                    let ask = EffectAsk {
                        project: 1,
                        authority: authority(),
                        numbers: numbers(100),
                        effect,
                        now: Wall::from_nanos(2_000_000_000),
                    };
                    let given =
                        Given { judge, verdict, at: Wall::from_nanos(2_000_000_000 - age), state: ask.effect.state };
                    let mut project_given = fact(8, Verdict::Met);
                    project_given.at = ask.now;
                    let mut why = findings();
                    let actual = check_effect(&domain, &ask, &[given, project_given], &mut why);
                    let expected = if guarded && !effect_guards || verdict == Verdict::Refuse {
                        Answer::Refuse
                    } else if verdict == Verdict::Wait || !guarded && age > 1_000_000_000 {
                        Answer::Wait
                    } else {
                        Answer::Allow
                    };
                    assert_eq!(
                        actual, expected,
                        "guarded={guarded}, effect_guards={effect_guards}, verdict={verdict:?}, age={age}"
                    );
                    assert!(why.len() <= stored_finding_limit(&LIMITS).unwrap());
                }
            }
        }
    }
}

#[test]
fn generated_verdicts_freshness_and_prices_choose_the_strictest_answer() {
    let domain = domain();
    let statuses = [Verdict::Met, Verdict::Wait, Verdict::Refuse];
    for seed in 0..96_u64 {
        let first = statuses[usize::try_from(seed % 3).unwrap()];
        let second = statuses[usize::try_from(seed / 3 % 3).unwrap()];
        let stale = seed / 9 % 2 == 1;
        let price = seed * 17 % 121;
        let spent = seed * 11 % 61;
        let mut ask = EffectAsk {
            project: 1,
            authority: authority(),
            numbers: Numbers { budget: 100, spent, spent_below: 0, reserved: 10 },
            effect: effect(),
            now: Wall::from_nanos(2_000_000_000),
        };
        ask.effect.price = Some(price);
        let mut deployment = fact(7, first);
        deployment.at = if stale { Wall::EPOCH } else { ask.now };
        let mut project = fact(8, second);
        project.at = if stale { Wall::EPOCH } else { ask.now };
        let expected = if price > 100 || first == Verdict::Refuse || second == Verdict::Refuse {
            Answer::Refuse
        } else if price > 90 - spent {
            Answer::Propose
        } else if first == Verdict::Wait || second == Verdict::Wait || stale {
            Answer::Wait
        } else {
            Answer::Allow
        };
        let mut why = findings();
        assert_eq!(check_effect(&domain, &ask, &[deployment, project], &mut why), expected, "seed {seed}");
    }
}

#[test]
fn generated_live_tasks_observe_policy_narrowing_and_replacement() {
    for seed in 0..32_u64 {
        let mut domain = domain();
        let mut task = authority();
        if seed % 2 == 1 {
            task.grants = Box::new([]);
        }
        let ask = EffectAsk { project: 1, authority: task, numbers: numbers(100), effect: effect(), now: Wall::EPOCH };
        let given = [fact(7, Verdict::Met), fact(8, Verdict::Met)];
        let initial = if seed % 2 == 0 { Answer::Allow } else { Answer::Propose };
        let mut why = findings();
        assert_eq!(check_effect(&domain, &ask, &given, &mut why), initial);
        let mut narrowed = authority();
        narrowed.grants = Box::new([]);
        assert_eq!(
            apply(&mut domain, Event::Policy { project: 1, policy: policy(narrowed) }),
            PolicyFact::Changed { project: 1 }
        );
        let mut why = findings();
        assert_eq!(check_effect(&domain, &ask, &given, &mut why), Answer::Refuse);
        assert_eq!(
            apply(&mut domain, Event::Policy { project: 1, policy: policy(authority()) }),
            PolicyFact::Changed { project: 1 }
        );
        let mut why = findings();
        assert_eq!(check_effect(&domain, &ask, &given, &mut why), initial, "policy widening does not edit task {seed}");
    }
}

#[test]
fn batch_cells_count_direct_creation_and_reserve_only_after_every_check_allows() {
    let domain = domain();
    let base = BatchAsk {
        project: 1,
        creator: authority(),
        numbers: numbers(100),
        tasks_left: 10,
        tasks: Box::new([child(10), child(20)]),
    };
    let mut why = findings();
    let allowed = check_batch(&domain, &base, &mut why);
    assert_eq!(allowed.answer, Answer::Allow);
    assert_eq!(allowed.numbers.unwrap().reserved, 30, "budgets are summed once and carved together");
    assert!(why.is_empty(), "allow has no deficits");
    for cause in 0_u8..7 {
        let mut ask = base.clone();
        match cause {
            0 => ask.tasks_left = 1,
            1 => ask.numbers.reserved = 80,
            2 => ask.creator.delegation.depth = 0,
            3 => ask.creator.delegation.kinds = Box::new([]),
            4 => ask.creator.tools = Tools(0),
            _ => ask.creator.budget.deadline = Some(Wall::EPOCH),
        }
        let mut why = findings();
        let result = check_batch(&domain, &ask, &mut why);
        assert_eq!(result.answer, Answer::Propose, "cause {cause} remains within the hard ceiling");
        assert_eq!(result.numbers, None, "proposals never reserve funding");
    }
    let mut ask = base.clone();
    ask.tasks[0].authority.budget.spend = 101;
    let mut why = findings();
    assert_eq!(
        check_batch(&domain, &ask, &mut why).answer,
        Answer::Refuse,
        "a hard ceiling wins over creator deficits"
    );
    let mut ask = base.clone();
    ask.tasks[0].executor = crate::Executor::Charter(99);
    let mut why = findings();
    assert_eq!(check_batch(&domain, &ask, &mut why).answer, Answer::Refuse);
    assert!(
        saw(
            &why,
            Finding::Executor {
                source: Source::Deployment,
                executor: Some(jig_domain_contract::ops::AuthorityExecutor::Charter(99))
            }
        ),
        "own executor must be delegated by every ceiling"
    );
    let mut ask = base.clone();
    ask.tasks[0].authority.delegation.tasks = u32::MAX;
    let mut why = findings();
    assert_eq!(check_batch(&domain, &ask, &mut why).answer, Answer::Refuse);
    assert!(saw(&why, Finding::Arithmetic), "subtree task-count overflow is a refusal");
    let mut ask = base.clone();
    ask.tasks = Box::new([child(u64::MAX), child(u64::MAX)]);
    let mut why = findings();
    assert_eq!(check_batch(&domain, &ask, &mut why).answer, Answer::Refuse);
    assert!(saw(&why, Finding::Arithmetic), "batch budget sums cannot wrap");
    let mut ask = base.clone();
    ask.numbers.spent = u64::MAX;
    ask.numbers.spent_below = 1;
    let mut why = findings();
    assert_eq!(
        check_batch(&domain, &ask, &mut why).answer,
        Answer::Refuse,
        "unrepresentable accounting cannot allow even an empty batch"
    );
    let mut ask = base.clone();
    ask.tasks = Box::new([child(0), child(0), child(0), child(0)]);
    let mut why = findings();
    assert_eq!(check_batch(&domain, &ask, &mut why).answer, Answer::Refuse);
    assert!(saw(&why, Finding::Oversized), "batch admission precedes element scans");
    let mut ask = base;
    ask.project = 99;
    let mut why = findings();
    assert_eq!(check_batch(&domain, &ask, &mut why).answer, Answer::Refuse);
}

#[test]
fn a_creator_of_no_depth_is_denied_for_depth_alone_and_one_of_depth_one_is_not() {
    // Both sides of the boundary keep the creator's task room, executor kinds and funding unchanged.
    for (depth, answer) in [(0, Answer::Propose), (1, Answer::Allow)] {
        let mut creator = authority();
        creator.delegation.depth = depth;
        let ask = BatchAsk { project: 1, creator, numbers: numbers(100), tasks_left: 10, tasks: Box::new([child(10)]) };
        let mut why = findings();
        let result = check_batch(&domain(), &ask, &mut why);
        assert_eq!(result.answer, answer, "depth {depth}");
        if depth == 0 {
            let lacks = crate::Lacks { depth: true, ..NO_LACKS };
            let finding = Finding::Authority { source: Source::Task, lacks, executor: None };
            assert!(saw(&why, finding), "it lacks depth alone");
            assert_eq!(why.len(), 1, "and nothing else");
            assert_eq!(result.numbers, None, "a proposal reserves nothing");
        } else {
            assert!(why.is_empty(), "allow has no deficits");
            assert_eq!(result.numbers.expect("an admitted task has numbers").reserved, 10);
        }
    }
}

#[test]
fn a_ceiling_names_the_first_missing_executor_in_the_delegates_own_delegation() {
    use crate::{Executor::Charter, Lacks};
    let mut creator = authority();
    creator.delegation.kinds = Box::new([Charter(1), Charter(4), Charter(19)]);
    let mut one_missing = creator.clone();
    one_missing.delegation.kinds = Box::new([Charter(1), Charter(4)]);
    let mut two_missing = creator.clone();
    two_missing.delegation.kinds = Box::new([Charter(1)]);
    let mut tools_missing = creator.clone();
    tools_missing.tools = Tools(0);
    let mut narrowed_rules = domain_with(creator.clone(), creator.clone());
    // Live project policy can outlast the deployment rules it was admitted under.
    crate::step(&mut narrowed_rules, Event::Rules(Box::new(rules(one_missing.clone()))), &mut Queue::uncapped());
    let executors = Lacks { executors: true, ..NO_LACKS };
    let missing = Some(Charter(19).contract());
    for (domain, delegation, source, lacks, executor) in [
        (narrowed_rules, [Charter(4), Charter(19)], Source::Deployment, executors, missing),
        (domain_with(creator.clone(), one_missing), [Charter(4), Charter(19)], Source::Project, executors, missing),
        (domain_with(creator.clone(), two_missing), [Charter(19), Charter(4)], Source::Project, executors, missing),
        (
            domain_with(creator.clone(), tools_missing),
            [Charter(4), Charter(19)],
            Source::Project,
            Lacks { tools: true, ..NO_LACKS },
            None,
        ),
    ] {
        let mut delegate = child(10);
        delegate.authority.delegation.kinds = Box::new(delegation);
        let ask = BatchAsk {
            project: 1,
            creator: creator.clone(),
            numbers: numbers(100),
            tasks_left: 10,
            tasks: Box::new([delegate]),
        };
        let mut why = findings();
        assert_eq!(check_batch(&domain, &ask, &mut why).answer, Answer::Refuse);
        assert_eq!(why.pop(), Some(Finding::Authority { source, lacks, executor }));
        assert!(why.is_empty());
    }
}

#[test]
fn a_role_names_the_missing_executor_for_a_batch_or_a_giving_request() {
    use crate::{Executor::Charter, Lacks};
    let mut ceiling = authority();
    ceiling.delegation.kinds = Box::new([Charter(1), Charter(19)]);
    let mut domain = domain_with(ceiling.clone(), ceiling.clone());
    let mut policy = policy(ceiling);
    policy.roles[0].authority.delegation.kinds = Box::new([Charter(1)]);
    assert_eq!(apply(&mut domain, Event::Policy { project: 1, policy }), PolicyFact::Changed { project: 1 });
    let mut delegate = child(10);
    delegate.authority.delegation.kinds = Box::new([Charter(19)]);
    for request in [PersonRequest::Allot(delegate.authority.clone()), PersonRequest::Create(Box::new([delegate]))] {
        let ask = PersonAsk { project: 1, role: 7, pool: numbers(100), tasks_left: 10, request };
        let mut why = findings();
        assert_eq!(check_request(&domain, &ask, &mut why).answer, Answer::Propose);
        assert_eq!(
            why.pop(),
            Some(Finding::Authority {
                source: Source::Role,
                lacks: Lacks { executors: true, ..NO_LACKS },
                executor: Some(Charter(19).contract()),
            })
        );
        assert!(why.is_empty());
    }
}

#[test]
fn symbolic_grants_are_checked_as_prefixes_then_narrowed_by_task_number() {
    let domain = domain();
    let mut child = child(10);
    child.authority.grants = Box::new([]);
    let prefix =
        Grant { connector: 1, kind: 3, pattern: Pattern { segments: Box::new([]), last: Last::Open(copy_of(b"b")) } };
    child.symbolic = Box::new([prefix.clone()]);
    let ask = BatchAsk {
        project: 1,
        creator: authority(),
        numbers: numbers(100),
        tasks_left: 10,
        tasks: Box::new([child.clone()]),
    };
    let mut why = findings();
    assert_eq!(check_batch(&domain, &ask, &mut why).answer, Answer::Allow);
    let resolved = resolve_task_grants(&child.symbolic, 42, &LIMITS).expect("bounded task number");
    assert_eq!(resolved[0].pattern.last, Last::Exact(copy_of(b"b42")));
    assert!(crate::grant_at_most(&resolved[0], &prefix, &domain.rules().implies));
    assert!(crate::grant_covers(
        &resolved[0],
        1,
        3,
        &Name { segments: Box::new([copy_of(b"b42")]) },
        &domain.rules().implies
    ));
    assert!(!crate::grant_covers(
        &resolved[0],
        1,
        3,
        &Name { segments: Box::new([copy_of(b"b43")]) },
        &domain.rules().implies
    ));
    assert!(!crate::grant_covers(
        &resolved[0],
        1,
        3,
        &Name { segments: Box::new([copy_of(b"b420")]) },
        &domain.rules().implies
    ));
    let mut missing = ask;
    missing.creator.grants = Box::new([]);
    let mut why = findings();
    assert_eq!(check_batch(&domain, &missing, &mut why).answer, Answer::Propose);
    child.symbolic[0].pattern.last = Last::Exact(copy_of(b"b"));
    let mut why = findings();
    assert_eq!(
        check_batch(&domain, &BatchAsk { tasks: Box::new([child]), ..missing }, &mut why).answer,
        Answer::Refuse
    );
}

#[test]
fn run_cells_hold_for_readiness_propose_grants_and_refuse_hard_caps() {
    let domain = domain();
    let base = RunAsk {
        project: 1,
        authority: authority(),
        numbers: numbers(100),
        budget: 20,
        reserve: 0,
        wall: Wall::from_nanos(10),
        main_provider: 1,
        credentials: Box::new([]),
        accounts: Box::new([crate::AccountCheck {
            binding: crate::AccountBinding { provider: 1, account: 2, source: 3 },
            usable: true,
            host_eligible: true,
        }]),
        writes: Box::new([Write { effect: effect(), held: Writer::Task }]),
    };
    let mut why = findings();
    assert_eq!(check_run(&domain, &base, &mut why).verdict(), Answer::Allow);
    for cause in 0_u8..6 {
        let mut ask = base.clone();
        let expected_finding = match cause {
            0 => {
                ask.numbers.reserved = 100;
                Finding::RunBudget
            }
            1 => {
                ask.budget = 1;
                Finding::RunBudget
            }
            2 => {
                ask.authority.budget.deadline = Some(Wall::from_nanos(9));
                Finding::Deadline
            }
            3 => {
                ask.accounts[0].usable = false;
                Finding::Account
            }
            4 => {
                ask.writes[0].held = Writer::Pending;
                Finding::Writer
            }
            5 => {
                ask.reserve = 21;
                Finding::RunBudget
            }
            _ => {
                ask.writes[0].held = Writer::Other;
                Finding::Writer
            }
        };
        let mut why = findings();
        assert_eq!(check_run(&domain, &ask, &mut why).verdict(), Answer::Wait, "cause {cause}");
        assert!(saw(&why, expected_finding), "readiness refusal states its reason");
    }
    let mut ask = base.clone();
    ask.writes[0].held = Writer::Ancestor;
    ask.authority.budget.deadline = Some(ask.wall);
    let mut why = findings();
    assert_eq!(
        check_run(&domain, &ask, &mut why).verdict(),
        Answer::Allow,
        "ancestor holds and equality at a deadline are valid"
    );
    let mut ask = base.clone();
    ask.authority.grants = Box::new([]);
    ask.accounts[0].usable = false;
    let mut why = findings();
    assert_eq!(
        check_run(&domain, &ask, &mut why).verdict(),
        Answer::Propose,
        "a grant deficit wins over readiness wait"
    );
    let mut ask = base.clone();
    ask.budget = 81;
    ask.accounts[0].usable = false;
    let mut why = findings();
    assert_eq!(check_run(&domain, &ask, &mut why).verdict(), Answer::Refuse);
    assert!(saw(&why, Finding::RunCap), "run cap wins over readiness wait");
    let mut ask = base.clone();
    ask.numbers.spent = u64::MAX;
    ask.numbers.spent_below = 1;
    let mut why = findings();
    assert_eq!(check_run(&domain, &ask, &mut why).verdict(), Answer::Refuse);
    assert!(saw(&why, Finding::Arithmetic), "invalid accounting never becomes a readiness-only wait");
    let mut ask = base.clone();
    ask.accounts = Box::new([base.accounts[0]; 3]);
    let mut why = findings();
    assert_eq!(check_run(&domain, &ask, &mut why).verdict(), Answer::Refuse);
    let mut ask = base;
    ask.project = 99;
    let mut why = findings();
    assert_eq!(check_run(&domain, &ask, &mut why).verdict(), Answer::Refuse);
}

#[test]
fn run_checks_the_resources_it_writes_after_policy_narrows() {
    let mut domain = domain();
    let mut task = authority();
    task.grants = Box::new([
        Grant { connector: 1, kind: 3, pattern: pattern() },
        Grant { connector: 2, kind: 1, pattern: pattern() },
    ]);
    let ask = RunAsk {
        project: 1,
        authority: task,
        numbers: numbers(100),
        budget: 20,
        reserve: 0,
        wall: Wall::EPOCH,
        main_provider: 1,
        credentials: Box::new([]),
        accounts: Box::new([crate::AccountCheck {
            binding: crate::AccountBinding { provider: 1, account: 2, source: 3 },
            usable: true,
            host_eligible: true,
        }]),
        writes: Box::new([Write { effect: effect(), held: Writer::Task }]),
    };
    let mut why = findings();
    assert_eq!(check_run(&domain, &ask, &mut why).verdict(), Answer::Allow);
    let mut ceiling = authority();
    ceiling.grants = Box::new([Grant { connector: 1, kind: 3, pattern: pattern() }]);
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: policy(ceiling) }),
        PolicyFact::Changed { project: 1 }
    );
    let mut why = findings();
    assert_eq!(
        check_run(&domain, &ask, &mut why).verdict(),
        Answer::Allow,
        "an unused old grant does not block the run"
    );
    let mut denied = ask;
    denied.writes[0].effect.access = EffectAccess::Context;
    let mut why = findings();
    assert_eq!(check_run(&domain, &denied, &mut why).verdict(), Answer::Refuse);
    assert!(saw(&why, Finding::ResourceAccess));
}

#[test]
fn call_cells_check_family_reads_references_scopes_and_ceiling_precedence() {
    let domain = domain();
    let base = CallAsk { project: 1, authority: authority(), family: Tools(1), call: Call::Tool };
    for call in
        [Call::Tool, Call::Read(effect()), Call::Message { referenced: true }, Call::Note(crate::NoteScope::Goal)]
    {
        let mut ask = base.clone();
        ask.call = call;
        let mut why = findings();
        assert_eq!(check_call(&domain, &ask, &mut why), Answer::Allow);
    }
    let mut ask = base.clone();
    ask.authority.tools = Tools(0);
    let mut why = findings();
    assert_eq!(check_call(&domain, &ask, &mut why), Answer::Propose);
    assert!(saw(&why, Finding::Tool), "family membership is checked");
    let mut ask = base.clone();
    ask.call = Call::Read(effect());
    ask.authority.grants = Box::new([]);
    let mut why = findings();
    assert_eq!(check_call(&domain, &ask, &mut why), Answer::Propose);
    let mut ask = base.clone();
    ask.call = Call::Note(crate::NoteScope::Project);
    ask.authority.notes = Scopes(0);
    let mut why = findings();
    assert_eq!(check_call(&domain, &ask, &mut why), Answer::Propose);
    let mut ask = base.clone();
    ask.call = Call::Note(crate::NoteScope::Resources(crate::ResourceScope {
        connector: 1,
        pattern: Pattern { segments: Box::new([]), last: Last::Exact(copy_of(b"report")) },
    }));
    let mut why = findings();
    assert_eq!(check_call(&domain, &ask, &mut why), Answer::Allow);
    ask.authority.note_resources = Box::new([]);
    let mut why = findings();
    assert_eq!(check_call(&domain, &ask, &mut why), Answer::Propose);
    assert!(saw(&why, Finding::Scope { source: Source::Task }));
    let mut ask = base.clone();
    ask.call = Call::Note(crate::NoteScope::Resources(crate::ResourceScope {
        connector: 2,
        pattern: Pattern { segments: Box::new([]), last: Last::Exact(copy_of(b"report")) },
    }));
    let mut why = findings();
    assert_eq!(check_call(&domain, &ask, &mut why), Answer::Refuse);
    let mut ask = base.clone();
    ask.authority.tools = Tools(0);
    ask.call = Call::Message { referenced: false };
    let mut why = findings();
    assert_eq!(check_call(&domain, &ask, &mut why), Answer::Refuse, "missing standing wins over a family proposal");
    assert!(saw(&why, Finding::Reference), "messages need a reference");
    let mut limited = authority();
    limited.tools = Tools(0);
    limited.notes = Scopes(0);
    limited.grants = Box::new([]);
    let restricted = domain_with(limited.clone(), limited);
    for call in [Call::Tool, Call::Read(effect()), Call::Note(crate::NoteScope::Deployment)] {
        let mut ask = base.clone();
        ask.call = call;
        let mut why = findings();
        assert_eq!(check_call(&restricted, &ask, &mut why), Answer::Refuse);
    }
    let mut ask = base.clone();
    ask.family = Tools(3);
    let mut why = findings();
    assert_eq!(check_call(&domain, &ask, &mut why), Answer::Refuse, "one call names exactly one configured family");
    let mut ask = base.clone();
    ask.call = Call::Note(crate::NoteScope::Resources(crate::ResourceScope {
        connector: 1,
        pattern: Pattern {
            segments: Box::new([copy_of(b"a"), copy_of(b"b"), copy_of(b"c"), copy_of(b"d"), copy_of(b"e")]),
            last: Last::Open(copy_of(b"")),
        },
    }));
    let mut why = findings();
    assert_eq!(check_call(&domain, &ask, &mut why), Answer::Refuse, "a resource note pattern obeys the segment limit");
    let mut ask = base;
    ask.project = 99;
    let mut why = findings();
    assert_eq!(check_call(&domain, &ask, &mut why), Answer::Refuse);
}

#[test]
fn person_cells_check_each_request_role_rights_funding_and_proposal_rights() {
    let mut domain = domain();
    let base = PersonAsk { project: 1, role: 7, pool: numbers(100), tasks_left: 10, request: PersonRequest::Watch };
    let giving = child(20).authority;
    for request in [
        PersonRequest::Create(Box::new([child(20)])),
        PersonRequest::Allot(giving.clone()),
        PersonRequest::Amend { authority: giving.clone(), credit: 0 },
        PersonRequest::Move(giving.clone()),
        PersonRequest::Cancel,
        PersonRequest::Release,
        PersonRequest::Watch,
        PersonRequest::Policy,
        PersonRequest::Accept(Action::Batch(Box::new([child(20)]))),
        PersonRequest::Accept(Action::Effect(effect())),
        PersonRequest::Accept(Action::Widen(giving.clone())),
        PersonRequest::Accept(Action::Amend(giving.clone())),
        PersonRequest::Accept(Action::Escalate { release: None }),
        PersonRequest::Accept(Action::Escalate { release: Some(giving.clone()) }),
    ] {
        let ask = PersonAsk { request, ..base.clone() };
        let mut why = findings();
        assert_eq!(check_request(&domain, &ask, &mut why).answer, Answer::Allow, "request={:?}", ask.request);
    }
    let mut ask = base.clone();
    ask.request = PersonRequest::Allot(giving.clone());
    ask.pool.reserved = 90;
    let mut why = findings();
    assert_eq!(
        check_request(&domain, &ask, &mut why).answer,
        Answer::Propose,
        "funding must be available in this role's pool"
    );
    let mut ask = base.clone();
    ask.request = PersonRequest::Allot(giving.clone());
    ask.pool.budget = 101;
    let mut why = findings();
    assert_eq!(check_request(&domain, &ask, &mut why).answer, Answer::Refuse);
    assert!(saw(&why, Finding::PeriodSpend), "a funding pool cannot bypass its role's period cap");
    let mut ask = base.clone();
    ask.role = 99;
    let mut why = findings();
    assert_eq!(check_request(&domain, &ask, &mut why).answer, Answer::Refuse);
    let mut ask = base.clone();
    ask.project = 99;
    let mut why = findings();
    assert_eq!(check_request(&domain, &ask, &mut why).answer, Answer::Refuse);
    let mut replacement = policy(authority());
    replacement.roles[0].requests = Requests(0);
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: replacement }),
        PolicyFact::Changed { project: 1 }
    );
    let mut why = findings();
    assert_eq!(check_request(&domain, &base, &mut why).answer, Answer::Refuse);
    assert!(saw(&why, Finding::Unpermitted), "roles govern non-funding requests too");
    let mut replacement = policy(authority());
    replacement.roles[0].decides = Proposals(0);
    apply(&mut domain, Event::Policy { project: 1, policy: replacement });
    let ask = PersonAsk { request: PersonRequest::Accept(Action::Effect(effect())), ..base.clone() };
    let mut why = findings();
    assert_eq!(check_request(&domain, &ask, &mut why).answer, Answer::Refuse);
    assert!(saw(&why, Finding::Undecidable), "accept needs rights for that proposal kind");
    let mut replacement = policy(authority());
    replacement.roles[0].authority.grants = Box::new([]);
    apply(&mut domain, Event::Policy { project: 1, policy: replacement });
    let mut why = findings();
    assert_eq!(check_request(&domain, &ask, &mut why).answer, Answer::Refuse);
    assert!(saw(&why, Finding::Grant { source: Source::Role }), "an accepter needs its own grant");
    let mut huge = base;
    huge.request = PersonRequest::Create(Box::new([child(0), child(0), child(0), child(0)]));
    let mut why = findings();
    assert_eq!(check_request(&domain, &huge, &mut why).answer, Answer::Refuse);
    assert!(saw(&why, Finding::Oversized), "person requests are admitted before scans");
}

#[test]
fn fitting_laws_needs_and_holder_depth_use_separate_current_inputs() {
    let domain = domain();
    let creator = authority();
    let mut lacks = Queue::uncapped();
    for spent in 0..5_u64 {
        for tasks_left in 0..4_u32 {
            for task_count in 0..3_u32 {
                let mut child = child(3).authority;
                child.delegation.tasks = task_count;
                child.delegation.depth = 1;
                let current = Numbers { spent, ..numbers(5) };
                let actual = fits(&child, &creator, &current, tasks_left, &domain.rules().implies, &mut lacks);
                assert_eq!(
                    actual,
                    spent <= 2 && task_count <= tasks_left,
                    "fitting follows independent scalar capacity"
                );
                if actual {
                    let mut adjusted = creator.clone();
                    adjusted.budget.spend = 5_u64.saturating_sub(spent);
                    adjusted.delegation.tasks = tasks_left;
                    adjusted.delegation.depth = 4;
                    assert!(
                        at_most(&child, &adjusted, &domain.rules().implies),
                        "fitting never exceeds adjusted authority"
                    );
                }
                for _ in 0..lacks.len() {
                    lacks.pop().unwrap();
                }
            }
        }
    }
    let mut bottom = child(0).authority;
    bottom.tools = Tools(0);
    bottom.grants = Box::new([]);
    bottom.delegation.kinds = Box::new([]);
    bottom.budget.deadline = Some(Wall::EPOCH);
    bottom.notes = Scopes(0);
    bottom.models = Models::NONE;
    assert!(!fits(&creator, &bottom, &numbers(0), 0, &domain.rules().implies, &mut lacks), "all deficits are reported");
    for expected in FITTING_DEFICITS {
        assert_eq!(lacks.pop(), Some(expected), "all independent deficits retain their order");
    }
    assert!(lacks.is_empty());

    let mut first = child(10);
    first.authority.delegation.tasks = 1;
    first.authority.delegation.depth = 1;
    first.authority.tools = Tools(1);
    first.authority.notes = Scopes::GOAL;
    let mut second = child(20);
    second.authority.delegation.tasks = 2;
    second.authority.delegation.depth = 2;
    second.executor = crate::Executor::Procedure(2);
    second.authority.tools = Tools(2);
    second.authority.notes = Scopes::PROJECT;
    second.authority.budget.deadline = Some(Wall::from_nanos(8));
    let needed = needs(&Action::Batch(Box::new([first, second]))).unwrap();
    assert_eq!(needed.delegation.tasks, 5, "one task plus each child's future capacity");
    assert_eq!(needed.delegation.depth, 3, "creation adds exactly one level");
    assert_eq!(needed.budget.spend, 30);
    assert_eq!(needed.budget.deadline, None, "no deadline is later than every finite deadline");
    assert_eq!(needed.tools, Tools(3));
    assert_eq!(needed.notes, Scopes(3));
    assert_eq!(needed.grants.len(), 2);
    assert!(
        needed.delegation.kinds.contains(&crate::Executor::Charter(1))
            && needed.delegation.kinds.contains(&crate::Executor::Procedure(2)),
        "executors are among needs"
    );
    let holder = Holder::Task { project: 1, authority: creator, numbers: numbers(100), tasks_left: 10 };
    assert!(covers(&domain, &needed, &holder, 2), "depth includes action depth plus verified distance");
    assert!(!covers(&domain, &needed, &holder, 3), "creation depth is not decremented a second time");
    assert!(!covers(&domain, &needed, &holder, u32::MAX), "distance overflow refuses coverage");
    let holder =
        Holder::Person { project: 1, role: 7, proposal: ProposalKind::Batch, pool: numbers(100), tasks_left: 4 };
    assert!(!covers(&domain, &needed, &holder, 0), "task capacity cannot come from the four funding numbers");
    let holder =
        Holder::Person { project: 1, role: 7, proposal: ProposalKind::Batch, pool: numbers(100), tasks_left: 10 };
    assert!(covers(&domain, &needed, &holder, 0), "role coverage checks funding and action needs");
    let holder =
        Holder::Person { project: 1, role: 99, proposal: ProposalKind::Batch, pool: numbers(100), tasks_left: 10 };
    assert!(!covers(&domain, &needed, &holder, 0), "an absent role cannot cover a proposal");
    let effect_need = needs(&Action::Effect(effect())).unwrap();
    assert_eq!(
        effect_need.grants[0].pattern.last,
        Last::Exact(copy_of(b"object")),
        "a proposed effect needs only its exact name"
    );
    assert_eq!(effect_need.budget.spend, 0);
    assert_eq!(needs(&Action::Escalate { release: None }).unwrap().grants.len(), 0);
    let mut overflowing = child(u64::MAX);
    overflowing.authority.delegation.tasks = u32::MAX;
    assert_eq!(needs(&Action::Batch(Box::new([overflowing]))), None, "needs refuses arithmetic overflow");
}

fn full_pattern() -> Pattern {
    Pattern {
        segments: Box::new([copy_of(b"12345678"), copy_of(b"12345678"), copy_of(b"12345678"), copy_of(b"12345678")]),
        last: Last::Open(copy_of(b"12345678")),
    }
}

fn full_authority() -> Authority {
    let mut authority = authority();
    let grant = Grant { connector: 1, kind: 3, pattern: full_pattern() };
    authority.grants = Box::new([grant.clone(), grant.clone(), grant]);
    let scope = crate::ResourceScope { connector: 1, pattern: full_pattern() };
    authority.note_resources = Box::new([scope.clone(), scope.clone(), scope]);
    authority
}

fn full_requirements() -> Box<[Requirement]> {
    let requirement = Requirement { pattern: full_pattern(), ..requirement(7) };
    Box::new([requirement.clone(), requirement])
}

#[test]
fn policy_lifecycle_refuses_bad_replacements_and_accepts_full_owned_policies() {
    let mut domain = domain();
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 2, policy: policy(authority()) }),
        PolicyFact::Added { project: 2 }
    );
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 3, policy: policy(authority()) }),
        PolicyFact::Refused { project: 3, reason: PolicyRefusal::Full }
    );
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: policy(authority()) }),
        PolicyFact::Changed { project: 1 }
    );
    for cause in 0_u8..4 {
        let mut invalid = policy(authority());
        let expected = match cause {
            0 => {
                invalid.roles = Box::new([role(authority()), role(authority()), role(authority())]);
                PolicyRefusal::Oversized
            }
            1 => {
                invalid.ceiling.budget.spend = 101;
                PolicyRefusal::AboveRules
            }
            2 => {
                invalid.roles = Box::new([role(authority()), role(authority())]);
                PolicyRefusal::InvalidRole
            }
            _ => {
                invalid.roles[0].requests = Requests(512);
                PolicyRefusal::InvalidRole
            }
        };
        assert_eq!(
            apply(&mut domain, Event::Policy { project: 1, policy: invalid }),
            PolicyFact::Refused { project: 1, reason: expected }
        );
        assert_eq!(
            domain.policy(1).unwrap().ceiling.budget.spend,
            100,
            "a bad replacement retains its previous policy"
        );
    }
    assert_eq!(apply(&mut domain, Event::Dropped { project: 2 }), PolicyFact::Dropped { project: 2, existed: true });
    assert_eq!(apply(&mut domain, Event::Dropped { project: 2 }), PolicyFact::Dropped { project: 2, existed: false });
    let mut invalid = rules(authority());
    invalid.minimum_run_spend = invalid.maximum_run_spend;
    assert!(Domain::new(invalid, LIMITS).is_none(), "invalid run bounds are refused at configuration");
    let mut invalid_limits = LIMITS;
    invalid_limits.implications = 2;
    assert!(Domain::new(rules(authority()), invalid_limits).is_none(), "implication storage is bounded too");
    let mut invalid = policy(authority());
    invalid.period_spend = 1_001;
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: invalid }),
        PolicyFact::Refused { project: 1, reason: PolicyRefusal::AboveRules }
    );
    let mut invalid = policy(authority());
    invalid.roles[0].period_spend = 501;
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: invalid }),
        PolicyFact::Refused { project: 1, reason: PolicyRefusal::InvalidRole }
    );
    let mut invalid = policy(authority());
    invalid.roles[0].authority.budget.spend = 101;
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: invalid }),
        PolicyFact::Refused { project: 1, reason: PolicyRefusal::InvalidRole }
    );
    let mut invalid = policy(authority());
    invalid.roles[0].decides = Proposals(32);
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: invalid }),
        PolicyFact::Refused { project: 1, reason: PolicyRefusal::InvalidRole }
    );

    check_full_policy_admission();
}

fn check_full_policy_admission() {
    let mut configured = rules(full_authority());
    configured.requirements = full_requirements();
    let mut resident = policy(full_authority());
    resident.requirements = full_requirements();
    resident.projections = full_authority().grants;
    let first_role = role(full_authority());
    let mut second_role = first_role.clone();
    second_role.number = 8;
    resident.roles = Box::new([first_role, second_role]);
    let mut full = Domain::new(configured, LIMITS).unwrap();
    for project in 0..LIMITS.projects {
        assert_eq!(
            apply(&mut full, Event::Policy { project, policy: resident.clone() }),
            PolicyFact::Added { project }
        );
    }
    let enormous = Limits {
        projects: u32::MAX,
        roles: u32::MAX,
        requirements: u32::MAX,
        facts: u32::MAX,
        grants: u32::MAX,
        executors: u32::MAX,
        segments: u32::MAX,
        segment_bytes: u32::MAX,
        implications: u32::MAX,
        batch: u32::MAX,
        accounts: u32::MAX,
        writes: u32::MAX,
    };
    assert_eq!(stored_finding_limit(&enormous), None, "overflowing stored finding counts are never wrapped");
}

#[test]
fn escalation_fallback_requires_accept_and_decide_but_not_direct_release() {
    let mut domain = domain();
    for missing in 0_u32..3 {
        let mut selected = policy(authority());
        selected.escalation_role = Some(7);
        match missing {
            0 => selected.escalation_role = Some(8),
            1 => selected.roles[0].requests = Requests(Requests::ALL.0 & !4),
            2 => selected.roles[0].decides = Proposals(0),
            _ => unreachable!(),
        }
        assert_eq!(
            apply(&mut domain, Event::Policy { project: 1, policy: selected }),
            PolicyFact::Refused { project: 1, reason: PolicyRefusal::InvalidRole }
        );
        assert_eq!(domain.policy(1).unwrap().escalation_role, None);
    }
    let mut selected = policy(authority());
    selected.escalation_role = Some(7);
    selected.roles[0].requests = Requests(4);
    assert_eq!(apply(&mut domain, Event::Policy { project: 1, policy: selected }), PolicyFact::Changed { project: 1 });
    assert_eq!(domain.policy(1).unwrap().escalation_role, Some(7));
    let checked = check_request(
        &domain,
        &PersonAsk {
            project: 1,
            role: 7,
            pool: numbers(0),
            tasks_left: 0,
            request: PersonRequest::Accept(Action::Escalate { release: None }),
        },
        &mut Queue::uncapped(),
    );
    assert_eq!(checked.answer, Answer::Allow, "Accept+Escalation needs no direct Release permission");
}

#[test]
fn projection_grants_are_policy_owned_require_verdicts_and_have_no_task_price() {
    let mut domain = domain();
    let mut selected = policy(authority());
    selected.projections = authority().grants;
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: selected.clone() }),
        PolicyFact::Changed { project: 1 }
    );
    let mut write = effect();
    write.price = Some(u64::MAX);
    assert_eq!(
        crate::check_projection(
            &domain,
            1,
            &write,
            Wall::from_nanos(0),
            &[fact(7, Verdict::Met), fact(8, Verdict::Met)],
            &mut findings()
        ),
        Answer::Allow
    );
    assert_eq!(
        crate::check_projection(&domain, 1, &write, Wall::from_nanos(0), &[fact(7, Verdict::Met)], &mut findings()),
        Answer::Wait
    );
    assert_eq!(
        crate::check_projection(
            &domain,
            1,
            &write,
            Wall::from_nanos(0),
            &[fact(7, Verdict::Met), fact(8, Verdict::Refuse)],
            &mut findings()
        ),
        Answer::Refuse
    );
    write.additional = Box::new([EffectResource {
        name: Name { segments: Box::new([copy_of(b"other")]) },
        access: EffectAccess::Context,
    }]);
    assert_eq!(
        crate::check_projection(
            &domain,
            1,
            &write,
            Wall::from_nanos(0),
            &[fact(7, Verdict::Met), fact(8, Verdict::Met)],
            &mut findings()
        ),
        Answer::Refuse
    );
    selected.projections = Box::new([]);
    assert_eq!(apply(&mut domain, Event::Policy { project: 1, policy: selected }), PolicyFact::Changed { project: 1 });
    assert_eq!(
        crate::check_projection(
            &domain,
            1,
            &effect(),
            Wall::from_nanos(0),
            &[fact(7, Verdict::Met), fact(8, Verdict::Met)],
            &mut findings()
        ),
        Answer::Refuse
    );
}

#[test]
fn projection_policy_rejects_oversized_and_above_ceiling_grants_without_replacement() {
    let mut domain = domain();
    let mut selected = policy(authority());
    selected.projections = Box::new([Grant { connector: 2, kind: 3, pattern: pattern() }]);
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: selected.clone() }),
        PolicyFact::Refused { project: 1, reason: PolicyRefusal::AboveRules }
    );
    let mut grants = skein_lib::List::with_capacity(4);
    for _ in 0_u32..4 {
        grants.push(Grant { connector: 1, kind: 3, pattern: pattern() }).expect("four test grants");
    }
    selected.projections = grants.into_boxed();
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: selected }),
        PolicyFact::Refused { project: 1, reason: PolicyRefusal::Oversized }
    );
    assert!(domain.policy(1).unwrap().projections.is_empty());
}

fn selected_run() -> RunAsk {
    RunAsk {
        project: 1,
        authority: authority(),
        numbers: numbers(100),
        budget: 20,
        reserve: 10,
        wall: Wall::EPOCH,
        main_provider: 7,
        accounts: Box::new([
            crate::AccountCheck {
                binding: crate::AccountBinding { provider: 7, account: 11, source: 13 },
                usable: true,
                host_eligible: true,
            },
            crate::AccountCheck {
                binding: crate::AccountBinding { provider: 17, account: 19, source: 23 },
                usable: true,
                host_eligible: true,
            },
        ]),
        credentials: Box::new([true, true]),
        writes: Box::new([]),
    }
}

#[test]
fn run_allowance_retains_exact_bindings_and_checked_spend() {
    let domain = domain();
    let mut why = findings();
    assert_eq!(
        check_run(&domain, &selected_run(), &mut why),
        crate::RunAnswer::Allow {
            spend: 20,
            accounts: Box::new([
                crate::AccountBinding { provider: 7, account: 11, source: 13 },
                crate::AccountBinding { provider: 17, account: 19, source: 23 },
            ]),
        }
    );
}

#[test]
fn run_evidence_waits_for_main_host_source_and_credentials() {
    let domain = domain();
    let mut missing = selected_run();
    missing.main_provider = 29;
    let mut unusable = selected_run();
    unusable.accounts[0].usable = false;
    let mut host = selected_run();
    host.accounts[0].host_eligible = false;
    let mut credential = selected_run();
    credential.credentials[0] = false;
    for ask in [missing, unusable, host, credential] {
        let mut why = findings();
        assert_eq!(check_run(&domain, &ask, &mut why), crate::RunAnswer::Wait);
    }
}

#[test]
fn malformed_or_over_bound_run_evidence_is_refused() {
    let domain = domain();
    let mut duplicate = selected_run();
    duplicate.accounts[1] = duplicate.accounts[0];
    let mut accounts = selected_run();
    accounts.accounts = Box::new([accounts.accounts[0]; 3]);
    let mut credentials = selected_run();
    credentials.credentials = Box::new([true; 3]);
    for ask in [duplicate, accounts, credentials] {
        let mut why = findings();
        assert_eq!(check_run(&domain, &ask, &mut why), crate::RunAnswer::Refuse);
    }
}

#[test]
fn replacement_rules_and_restore_preserve_a_project_above_the_new_ceiling() {
    let mut domain = domain();
    let original = domain.policy(1).unwrap().clone();
    let mut rules = domain.rules().clone();
    rules.ceiling.tools = Tools(0);
    rules.ceiling.models = Models::NONE;
    rules.period_spend = 1;
    let mut out = Queue::uncapped();
    crate::step(&mut domain, Event::Rules(Box::new(rules.clone())), &mut out);
    assert!(out.is_empty());
    assert_eq!(domain.policy(1), Some(&original));
    let mut restored = Domain::new(rules, LIMITS).unwrap();
    restored.start_restore();
    crate::step(&mut restored, Event::Restore { project: 1, policy: original.clone() }, &mut out);
    assert_eq!(out.pop(), Some(PolicyFact::Added { project: 1 }));
    assert_eq!(restored.start_link(), Ok(()));
    assert_eq!(restored.policy(1), Some(&original));
    assert_eq!(restored.models(1, original.roles[0].number), Some(Models::NONE));
    let ask = PersonAsk {
        project: 1,
        role: original.roles[0].number,
        pool: Numbers { budget: 100, spent: 0, spent_below: 0, reserved: 0 },
        tasks_left: 1,
        request: PersonRequest::Policy,
    };
    let mut before = findings();
    let mut after = findings();
    assert_eq!(check_request(&domain, &ask, &mut before), check_request(&restored, &ask, &mut after));
    while let Some(finding) = before.pop() {
        assert_eq!(Some(finding), after.pop());
    }
    assert!(after.is_empty());
}

#[test]
fn explicit_start_fits_policy_without_replaying_admission_judgments() {
    let mut candidate = policy(authority());
    candidate.ceiling.notes = Scopes(255);
    candidate.ceiling.budget.spend = u64::MAX;
    candidate.period_spend = u64::MAX;
    candidate.roles = Box::new([role(authority()), role(authority())]);
    candidate.roles[0].period_spend = u64::MAX;
    candidate.roles[0].requests = Requests(u16::MAX);
    let mut domain = Domain::new(rules(authority()), LIMITS).unwrap();
    domain.start_restore();
    assert_eq!(
        apply(&mut domain, Event::Restore { project: 1, policy: candidate.clone() }),
        PolicyFact::Added { project: 1 }
    );
    assert_eq!(domain.start_link(), Ok(()));
    assert_eq!(domain.policy(1), Some(&candidate));
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: candidate }),
        PolicyFact::Refused { project: 1, reason: PolicyRefusal::Oversized }
    );
}

#[test]
fn explicit_start_preserves_first_keyed_fit_failure() {
    let mut domain = Domain::new(rules(authority()), LIMITS).unwrap();
    domain.start_restore();
    let mut candidate = policy(authority());
    candidate.roles = copies(role(authority()), LIMITS.roles + 1);
    assert_eq!(
        apply(&mut domain, Event::Restore { project: 7, policy: candidate }),
        PolicyFact::Refused { project: 7, reason: PolicyRefusal::Oversized }
    );
    assert_eq!(
        apply(&mut domain, Event::Restore { project: 8, policy: policy(authority()) }),
        PolicyFact::Refused { project: 8, reason: PolicyRefusal::Oversized }
    );
    assert_eq!(domain.start_link(), Err((7, PolicyRefusal::Oversized)));
    assert!(domain.policy(8).is_none());
}

#[test]
fn explicit_start_policy_table_exact_fit_and_first_full_failure() {
    let mut domain = Domain::new(rules(authority()), LIMITS).unwrap();
    domain.start_restore();
    for project in 0..LIMITS.projects {
        assert_eq!(
            apply(&mut domain, Event::Restore { project, policy: policy(authority()) }),
            PolicyFact::Added { project }
        );
    }
    assert_eq!(
        apply(&mut domain, Event::Restore { project: 9, policy: policy(authority()) }),
        PolicyFact::Refused { project: 9, reason: PolicyRefusal::Full }
    );
    assert_eq!(domain.start_link(), Err((9, PolicyRefusal::Full)));
}

#[test]
fn explicit_start_policy_nested_fit_limits_remain_enforced() {
    for field in 0_u8..7 {
        let mut bounded = policy(authority());
        let mut over = bounded.clone();
        match field {
            0 => {
                bounded.roles = copies(role(authority()), LIMITS.roles);
                over.roles = copies(role(authority()), LIMITS.roles + 1);
            }
            1 => {
                bounded.ceiling.grants = copies(authority().grants[0].clone(), LIMITS.grants);
                over.ceiling.grants = copies(authority().grants[0].clone(), LIMITS.grants + 1);
            }
            2 => {
                bounded.ceiling.delegation.kinds = copies(crate::Executor::Charter(1), LIMITS.executors);
                over.ceiling.delegation.kinds = copies(crate::Executor::Charter(1), LIMITS.executors + 1);
            }
            3 => {
                bounded.requirements = copies(requirement(1), LIMITS.requirements);
                over.requirements = copies(requirement(1), LIMITS.requirements + 1);
            }
            4 => {
                bounded.ceiling.grants[0].pattern.last = Last::Exact(copies(0, LIMITS.segment_bytes));
                over.ceiling.grants[0].pattern.last = Last::Exact(copies(0, LIMITS.segment_bytes + 1));
            }
            5 => {
                bounded.ceiling.grants[0].pattern.segments = copies(Box::from(b"a".as_slice()), LIMITS.segments);
                over.ceiling.grants[0].pattern.segments = copies(Box::from(b"a".as_slice()), LIMITS.segments + 1);
            }
            6 => {
                bounded.roles[0].authority.note_resources =
                    copies(authority().note_resources[0].clone(), LIMITS.grants);
                over.roles[0].authority.note_resources =
                    copies(authority().note_resources[0].clone(), LIMITS.grants + 1);
            }
            _ => unreachable!(),
        }
        for (candidate, expected) in [(bounded, None), (over, Some(PolicyRefusal::Oversized))] {
            let mut domain = Domain::new(rules(authority()), LIMITS).unwrap();
            domain.start_restore();
            let fact = apply(&mut domain, Event::Restore { project: 1, policy: candidate });
            assert_eq!(
                fact,
                match expected {
                    None => PolicyFact::Added { project: 1 },
                    Some(reason) => PolicyFact::Refused { project: 1, reason },
                },
                "field {field}"
            );
            assert_eq!(
                domain.start_link(),
                match expected {
                    None => Ok(()),
                    Some(reason) => Err((1, reason)),
                }
            );
        }
    }
}

fn copies<T: Clone + core::fmt::Debug>(value: T, count: u32) -> Box<[T]> {
    let mut copies = skein_lib::List::with_capacity(count);
    for _ in 0..count {
        copies.push(value.clone()).unwrap();
    }
    copies.into_boxed()
}

#[test]
fn explicit_start_preserves_startup_configuration_before_policy_input() {
    for select_first in [false, true] {
        let mut domain = Domain::new(rules(authority()), LIMITS).unwrap();
        if select_first {
            domain.start_restore();
        }
        let mut out = Queue::uncapped();
        crate::step(&mut domain, Event::Rules(Box::new(rules(authority()))), &mut out);
        assert!(out.is_empty());
        assert!(domain.add_configured_requirements(&[]));
        if !select_first {
            domain.start_restore();
        }
        assert_eq!(
            apply(&mut domain, Event::Restore { project: 1, policy: policy(authority()) }),
            PolicyFact::Added { project: 1 }
        );
        assert_eq!(domain.start_link(), Ok(()));
    }
}

#[test]
fn never_started_authority_accepts_policy() {
    let mut domain = Domain::new(rules(authority()), LIMITS).unwrap();
    assert_eq!(
        apply(&mut domain, Event::Policy { project: 1, policy: policy(authority()) }),
        PolicyFact::Added { project: 1 }
    );
    assert!(domain.policy(1).is_some());
}

/// Project 0 has no policy; only run admission takes the rules' ceiling.
#[test]
fn a_projectless_run_uses_rules_and_never_acquires_a_write_grant() {
    const CEILING_SPEND: u64 = 30;
    const DEADLINE: Wall = Wall::from_nanos(10);
    let mut ceiling = authority();
    ceiling.budget.spend = CEILING_SPEND;
    ceiling.budget.deadline = Some(DEADLINE);
    let mut rules = rules(ceiling);
    rules.maximum_run_spend = CEILING_SPEND;
    let domain = Domain::new(rules, LIMITS).unwrap();
    let mut good = selected_run();
    good.project = 0;
    let mut why = findings();
    match check_run(&domain, &good, &mut why) {
        crate::RunAnswer::Allow { spend, .. } => assert_eq!(spend, 20),
        answer @ (crate::RunAnswer::Wait | crate::RunAnswer::Propose | crate::RunAnswer::Refuse) => {
            panic!("projectless run: {answer:?}, {why:?}");
        }
    }
    assert!(why.is_empty());
    let mut spend = good.clone();
    spend.budget = CEILING_SPEND + 1;
    let mut deadline = good.clone();
    deadline.wall = Wall::from_nanos(11);
    let mut write = good.clone();
    write.writes = Box::new([Write { effect: effect(), held: Writer::Task }]);
    let mut unknown = good;
    unknown.project = 99;
    for (ask, finding) in [
        (spend, Finding::RunCap),
        (deadline, Finding::Deadline),
        (write, Finding::Grant { source: Source::Project }),
        (unknown, Finding::UnknownProject),
    ] {
        let mut why = findings();
        assert_eq!(check_run(&domain, &ask, &mut why), crate::RunAnswer::Refuse);
        assert!(saw(&why, finding), "{why:?}");
    }
}

#[test]
fn a_stock_return_moves_live_project_ceilings_and_roles() {
    use jig_domain_contract::{ModelMove, ModelMoves};

    const PROJECT: u32 = 1;
    const OTHER_PROJECT: u32 = 2;
    const ROLE: u32 = 7; // tests_fixtures::role
    const OWN: u8 = 63;
    const STOCK: u8 = 8;
    const UNRELATED: u64 = 1;
    let mut ceiling = authority();
    ceiling.models = Models::Named((1 << OWN) | UNRELATED);
    let mut value = policy(ceiling);
    value.roles[0].authority.models = Models::Named(1 << OWN);
    let mut domain = domain();
    apply(&mut domain, Event::Policy { project: PROJECT, policy: value });
    apply(&mut domain, Event::Policy { project: OTHER_PROJECT, policy: policy(authority()) });
    let mut out = Queue::uncapped();
    crate::step(
        &mut domain,
        Event::ModelsMoved(Box::new(ModelMoves {
            moves: Box::new([ModelMove {
                from: OWN,
                to: STOCK,
                efforts: Box::default(),
                unset: None,
                stock_efforts: Box::default(),
                speeds: Box::default(),
            }]),
        })),
        &mut out,
    );
    assert!(out.is_empty());
    assert_eq!(domain.policy(PROJECT).expect("live policy").ceiling.models, Models::Named((1 << STOCK) | UNRELATED));
    assert_eq!(domain.role(PROJECT, ROLE).expect("live role").authority.models, Models::Named(1 << STOCK));
    assert_eq!(domain.policy(OTHER_PROJECT), Some(&policy(authority())));
    assert_eq!(domain.rules(), &rules(authority()));
}
