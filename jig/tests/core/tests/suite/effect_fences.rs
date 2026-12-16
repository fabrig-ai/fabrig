use crate::first_support::{effect_kind, with_effects};
use jig::effects::EffectKind;
use jig_core_world::test_support::{answer_connector, request_effect_owner};
use jig_core_world::world::Setup;
use jig_core_world::world::{World, fixture};
use jig_domain_authority as authority;
use jig_domain_contract as jig;
use jig_domain_contract::ops;
use jig_domain_contract::{Up, effects};
use jig_domain_core as core;
use jig_domain_core::engine::Peer;
use jig_domain_core::engine::host::Assemble;
use jig_domain_core::test_access;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Env, Queue, ReplyTo, Time, Token};

fn recovered(world: &World, seed: u64, requirement: bool) -> (core::engine::Engine, Env<core::Limits>) {
    let (configuration, limits) = fixture(seed, requirement);
    recovered_with(world, configuration.core, &limits, &[effect_kind(5, false)])
}

fn recovered_with(
    world: &World,
    configuration: core::Config,
    limits: &root::Limits,
    effects: &[EffectKind],
) -> (core::engine::Engine, Env<core::Limits>) {
    let env =
        Env { now: Time::from_nanos(world.wall_time().as_nanos()), wall: world.wall_time(), limits: limits.engine };
    let core = with_effects(configuration, &env.limits, effects);
    let core = super::start_links::reopen(core, world, &env);
    (core, env)
}

fn description() -> core::effects::connector::EffectDescription {
    let mut state = [0; 32];
    state[31] = 13;
    core::effects::connector::EffectDescription {
        connector: 1,
        purpose: 19,

        effect: authority::Effect {
            connector: 1,
            kind: 5,
            name: authority::Name { segments: Box::new([Box::from([1]), Box::from([1])]) },
            state,
            price: Some(3),
            access: authority::EffectAccess::Owned,
            additional: Box::new([]),
            guards: Box::new([]),
        },
    }
}

fn begin(
    core: &mut core::engine::Engine,
    env: &Env<core::Limits>,
    origin: core::EffectOrigin,
) -> (Token, authority::Judge) {
    let owner = request_effect_owner(core, env, 1);
    let _requests = answer_connector(core, env, 1, Up::Effects(effects::Up::Start { owner, origin }));
    let mut requests = answer_connector(
        core,
        env,
        1,
        Up::Effects(effects::Up::Described { owner, description: Box::new(description()) }),
    );
    for _ in 0..requests.len() {
        if let core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Judge { judge, .. })) =
            requests.pop().expect("request count")
        {
            return (owner, judge);
        }
    }
    panic!("the described effect asks its external judge");
}

fn verdict(
    core: &mut core::engine::Engine,
    env: &Env<core::Limits>,
    judge: (Token, authority::Judge),
) -> Vec<core::Request> {
    let mut requests = answer_connector(
        core,
        env,
        judge.1.connector,
        Up::Effects(effects::Up::Verdict {
            owner: judge.0,
            judge: judge.1,
            verdict: authority::Verdict::Met,
            at: env.wall,
            guarded: false,
            state: description().effect.state,
        }),
    );
    let mut outputs = Vec::new();
    for _ in 0..requests.len() {
        outputs.push(requests.pop().expect("request count"));
    }
    outputs
}

fn a_delayed_judge_cannot_keep_or_charge_an_effect_after_its_calling_run_is_cancelled() {
    let world = World::new(Setup { seed: 129, requirement: true, ..Setup::default() });
    let key = world.call_key(1);
    let (mut core, env) = recovered(&world, 129, true);
    let judge = begin(
        &mut core,
        &env,
        core::EffectOrigin::Call { to: ReplyTo::new(Token::new(9901)), key, deadline: env.wall },
    );
    let _requests = jig_core_kit::fixtures::step_engine(
        &mut core,
        &env,
        jig_domain_core::Event::Connector(
            jig_domain_contract::Connector(1),
            jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Control {
                reply: ReplyTo::new(Token::new(9902)),
                by: tasks::Party::Person(1),
                control: jig_domain_contract::procedures::Control::Cancel(tasks::Cancel {
                    task: key.task,
                    reason: b"cancel while the judge reads".as_slice().into(),
                    grace: None,
                    message: None,
                }),
            }),
        ),
    );
    let before = test_access::core(&core).tasks.task(key.task).expect("closing task").numbers;
    let outputs = verdict(&mut core, &env, judge);
    assert!(
        outputs
            .iter()
            .any(|request| matches!(request, core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Drop { .. }))))
    );
    assert!(!outputs.iter().any(|request| matches!(
        request,
        core::Request::Write(_)
            | core::Request::Held(_)
            | core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. }))
    )));
    assert_eq!(test_access::core(&core).tasks.task(key.task).expect("closing task").numbers, before);
    assert!(!test_access::core(&core).call_pending(key));
}

fn a_delayed_judge_is_checked_against_the_policy_that_exists_when_it_completes() {
    let world = World::new(Setup { seed: 130, requirement: true, ..Setup::default() });
    let key = world.call_key(1);
    let (mut core, env) = recovered(&world, 130, true);
    let judge = begin(
        &mut core,
        &env,
        core::EffectOrigin::Call { to: ReplyTo::new(Token::new(9910)), key, deadline: env.wall },
    );
    let mut policy = test_access::core(&core).authority.policy(1).expect("policy").clone();
    policy.requirements[0].must_be_guarded = true;
    policy.requirements[0].guard = authority::Guard::Guarded;
    let mut facts = Queue::uncapped();
    authority::step(
        &mut test_access::core_mut(&mut core).authority,
        authority::Event::Policy { project: 1, policy },
        &mut facts,
    );
    assert_eq!(facts.pop(), Some(authority::PolicyFact::Changed { project: 1 }));
    let before = test_access::core(&core).tasks.task(key.task).expect("live task").numbers;
    let outputs = verdict(&mut core, &env, judge);
    assert!(outputs.iter().any(|request| matches!(request, core::Request::Write(core::Write::Save(core::Record::Core(core::CoreRecord::Call(row)))) if matches!(row.part, core::CallPart::EffectDenied { answer: authority::Answer::Refuse, .. }))));
    assert!(
        !outputs
            .iter()
            .any(|request| matches!(request, core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. }))))
    );
    assert_eq!(test_access::core(&core).tasks.task(key.task).expect("live task").numbers, before);
}

fn a_delayed_judge_cannot_commit_a_step_of_a_cancelled_procedure() {
    let mut world = World::new(Setup { seed: 132, requirement: true, ..Setup::default() });
    world.delegate();
    let task = world.procedure.expect("procedure");
    let parent = world.assignments[0].0;
    let (mut core, env) = recovered(&world, 132, true);
    let _requests = jig_core_kit::fixtures::step_engine(
        &mut core,
        &env,
        jig_domain_core::Event::Connector(
            jig_domain_contract::Connector(1),
            jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Wake { task }),
        ),
    );
    let step = test_access::core(&core).tasks.task(task).expect("procedure").attempt + 1;
    let judge = begin(&mut core, &env, core::EffectOrigin::Procedure { task, step, entry: None });
    let _requests = jig_core_kit::fixtures::step_engine(
        &mut core,
        &env,
        jig_domain_core::Event::Connector(
            jig_domain_contract::Connector(1),
            jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Control {
                reply: ReplyTo::new(Token::new(9930)),
                by: tasks::Party::Task(parent),
                control: jig_domain_contract::procedures::Control::Cancel(tasks::Cancel {
                    task,
                    reason: b"procedure withdrawn".as_slice().into(),
                    grace: None,
                    message: None,
                }),
            }),
        ),
    );
    let before = test_access::core(&core).tasks.task(task).expect("closing procedure").numbers;
    let outputs = verdict(&mut core, &env, judge);
    assert!(outputs.iter().any(|request| matches!(
        request,
        core::Request::Ask(
            _,
            jig::Ask::Effects(jig::effects::Ask::Drop { why: core::effects::connector::EffectRefusal::Obsolete, .. })
        )
    )));
    assert!(!outputs.iter().any(|request| matches!(
        request,
        core::Request::Write(_)
            | core::Request::Held(_)
            | core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. }))
    )));
    assert_eq!(test_access::core(&core).tasks.task(task).expect("closing procedure").numbers, before);
}

fn every_connector_must_acknowledge_closure_and_duplicates_cannot_replace_a_missing_acknowledgement() {
    const SEED: u64 = 133;
    let world = World::new(Setup { seed: SEED, ..Setup::default() });
    let key = world.call_key(1);
    let (configuration, limits) = fixture(SEED, false);
    let mut declarations = configuration.declarations();
    let second = declarations.iter_mut().find(|declaration| declaration.connector == jig::Connector(2));
    second.expect("second connector").effects = Box::new([effect_kind(5, false)]);
    let env =
        Env { now: Time::from_nanos(world.wall_time().as_nanos()), wall: world.wall_time(), limits: limits.engine };
    let core = core::engine::Engine::new(configuration.core, &declarations, &env.limits)
        .expect("both connectors declare effects");
    let mut core = super::start_links::reopen(core, &world, &env);
    let _requests = jig_core_kit::fixtures::step_engine(
        &mut core,
        &env,
        jig_domain_core::Event::Connector(
            jig_domain_contract::Connector(1),
            jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Control {
                reply: ReplyTo::new(Token::new(9940)),
                by: tasks::Party::Person(1),
                control: jig_domain_contract::procedures::Control::Cancel(tasks::Cancel {
                    task: key.task,
                    reason: b"close all outboxes".as_slice().into(),
                    grace: None,
                    message: None,
                }),
            }),
        ),
    );
    place_answering_attempt(&mut core, &env, key);
    let mut requests = deliver_answer(&mut core, &env, key, tasks::End::Parked);
    let mut closing = Vec::new();
    while let Some(request) = requests.pop() {
        if let core::Request::Ask(
            jig_domain_contract::Connector(connector),
            jig::Ask::Effects(effects::Ask::Close { task, .. }),
        ) = request
        {
            assert_eq!(task, key.task);
            closing.push(connector);
        }
    }
    assert_eq!(closing, [1, 2], "both effect connectors must settle before either releases");
    for connector in [1, 1, 99] {
        let mut requests =
            answer_connector(&mut core, &env, connector, Up::Effects(effects::Up::Closed { task: key.task }));
        for _ in 0..requests.len() {
            assert!(!matches!(
                requests.pop().expect("request count"),
                core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Release { .. }))
            ));
        }
        assert!(matches!(
            test_access::core(&core).tasks.task(key.task).expect("still closing").phase,
            tasks::Phase::Closing(tasks::Closing { stage: tasks::Stage::Effects, .. })
        ));
    }
    let mut requests = answer_connector(&mut core, &env, 2, Up::Effects(effects::Up::Closed { task: key.task }));
    let mut releases = 0;
    for _ in 0..requests.len() {
        if matches!(
            requests.pop().expect("request count"),
            core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Release { .. }))
        ) {
            releases += 1;
        }
    }
    assert_eq!(releases, 2);
}

fn a_conflicting_late_terminal_cannot_replace_an_already_committed_answer() {
    let mut world = World::new(Setup { seed: 131, ..Setup::default() });
    let key = world.call_key(1);
    world.park_for_message(0);
    let (mut core, env) = recovered(&world, 131, false);
    place_answering_attempt(&mut core, &env, key);
    let mut outputs = deliver_answer(
        &mut core,
        &env,
        key,
        tasks::End::Finished {
            result: tasks::TaskResult::Report {
                raised: Box::new([]),
                words: b"different late answer".as_slice().into(),
            },
            cancel_delegates: false,
        },
    );
    for _ in 0..outputs.len() {
        if let core::Request::Write(core::Write::Save(core::Record::Core(core::CoreRecord::Terminal(row)))) =
            outputs.pop().expect("request count")
        {
            assert_eq!(row.end, tasks::End::Parked);
        }
    }
    assert_eq!(
        test_access::core(&core)
            .runs
            .proof(key.task)
            .expect("retained proof")
            .terminal
            .as_ref()
            .expect("canonical terminal")
            .end,
        tasks::End::Parked
    );
    test_access::core_mut(&mut core).remember_unpriced_terminal(
        Token::new(key.task),
        Token::new(key.attempt),
        tasks::End::Refused,
    );
    let mut requests = deliver_answer(&mut core, &env, key, tasks::End::Failed(tasks::Class::Invalid));
    for _ in 0..requests.len() {
        assert!(!matches!(requests.pop().expect("request count"), core::Request::Write(_)));
    }
    assert_eq!(
        test_access::core(&core)
            .runs
            .proof(key.task)
            .expect("retained proof")
            .terminal
            .as_ref()
            .expect("canonical terminal")
            .end,
        tasks::End::Parked
    );
}

const ANSWERING: Token = Token::new(7);

fn place_answering_attempt(engine: &mut core::engine::Engine, env: &Env<core::Limits>, key: core::CallKey) {
    use jig_domain_fleet as fleet;
    use jig_domain_link as link;
    use skein_lib::Duration;
    let run = Token::new(key.task);
    let attempt = Token::new(key.attempt);
    let env = env.with(env.limits.fleet);
    for event in [
        fleet::Event::Hello {
            channel: ANSWERING,
            worker: 0,
            hello: link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: false,
                models: false,
                jobs: Box::new([]),
                bounds: jig_test_profile::fixtures::bounds(),
                slots: 1,
                stop_bound: Duration::ZERO,
                workstreams: Box::new([]),
                hosting: Box::new([link::Hosting { run, attempt, phase: link::Phase::Active }]),
            },
        },
        fleet::Event::Adopt {
            reply_to: ReplyTo::new(run),
            run,
            attempt,
            worker: Some(0),
            kept: 0,
            kept_part: 0,
            job: None,
            kept_output: 0,
            kind: fleet::HostKind::Worker,
            worked: false,
            holds: Box::new([]),
            grants: Box::new([]),
        },
    ] {
        fleet::step(&mut test_access::core_mut(engine).fleet, &env, event, &mut Queue::uncapped());
    }
    assert!(test_access::core(engine).fleet.owns_attempt(ANSWERING, run, attempt));
}

fn deliver_answer(
    engine: &mut core::engine::Engine,
    env: &Env<core::Limits>,
    key: core::CallKey,
    end: tasks::End,
) -> Queue<core::Request> {
    use jig_domain_core::engine::host;
    use jig_domain_link::{Ending, RunAnswer, Work};
    jig_core_kit::fixtures::step_engine(
        engine,
        env,
        core::Event::Host(
            host::Channel(ANSWERING),
            host::In::Ended(Box::new(host::Ended {
                run: Token::new(key.task),
                attempt: Token::new(key.attempt),
                answer: host::Answer::Run(Box::new(RunAnswer {
                    bound: None,
                    cut: Box::new([]),
                    read: None,
                    refused: Box::new([]),
                    turns: 0,
                    spent: 0,
                    ending: Ending::Ended { outcome: Box::new([]), work: Work { left: None, saved: None } },
                })),
                end: Some(end),
                saved: None,
                invalid_saved: false,
                invalid: false,
                part: None,
                stopped: tasks::RunStop::empty(),
            })),
        ),
    )
}

fn late_busy_or_refused_descriptions_cannot_answer_a_cancelled_run() {
    let world = World::new(Setup { seed: 135, requirement: true, ..Setup::default() });
    let key = world.call_key(1);
    for busy in [true, false] {
        let (mut core, env) = recovered(&world, 135, true);
        let owner = request_effect_owner(&mut core, &env, 1);
        let _requests = answer_connector(
            &mut core,
            &env,
            1,
            Up::Effects(effects::Up::Start {
                owner,
                origin: core::EffectOrigin::Call { to: ReplyTo::new(Token::new(9951)), key, deadline: env.wall },
            }),
        );
        let _requests = jig_core_kit::fixtures::step_engine(
            &mut core,
            &env,
            jig_domain_core::Event::Connector(
                jig_domain_contract::Connector(1),
                jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Control {
                    reply: ReplyTo::new(Token::new(9952)),
                    by: tasks::Party::Person(1),
                    control: jig_domain_contract::procedures::Control::Cancel(tasks::Cancel {
                        task: key.task,
                        reason: b"cancel while describing".as_slice().into(),
                        grace: None,
                        message: None,
                    }),
                }),
            ),
        );
        let event = if busy { effects::Up::Busy { owner } } else { effects::Up::Refused { owner } };
        let mut requests = answer_connector(&mut core, &env, 1, Up::Effects(event));
        for _ in 0..requests.len() {
            assert!(!matches!(
                requests.pop().expect("request count"),
                core::Request::Write(_) | core::Request::Held(_) | core::Request::Now(_)
            ));
        }
        assert!(!test_access::core(&core).call_pending(key));
    }
}

// Each scenario keeps its own fresh world and all original assertions.
// A shared entrypoint avoids one process startup per short scenario.
#[test]
fn effect_fences_scenarios() {
    let mut bundle = super::bundle::Bundle::default();
    crate::bundle::case!(
        bundle,
        129,
        a_delayed_judge_cannot_keep_or_charge_an_effect_after_its_calling_run_is_cancelled
    );
    crate::bundle::case!(bundle, 130, a_delayed_judge_is_checked_against_the_policy_that_exists_when_it_completes);
    crate::bundle::case!(bundle, 132, a_delayed_judge_cannot_commit_a_step_of_a_cancelled_procedure);
    crate::bundle::case!(
        bundle,
        133,
        every_connector_must_acknowledge_closure_and_duplicates_cannot_replace_a_missing_acknowledgement
    );
    crate::bundle::case!(bundle, 131, a_conflicting_late_terminal_cannot_replace_an_already_committed_answer);
    crate::bundle::case!(bundle, 135, late_busy_or_refused_descriptions_cannot_answer_a_cancelled_run);
}

fn dependency_world(seed: u64, executor: tasks::Executor) -> (World, u64, u64) {
    use jig_core_world::fixtures::{delegate, member};
    let (configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    world.hold_procedures = true;
    let parent = world.assignments[0];
    let target = member(&world, executor, b"kept task");
    let target = delegate(&mut world, parent, 1, target);
    let dependency = member(&world, tasks::Executor::Agent { charter: 1 }, b"prerequisite");
    let dependency = delegate(&mut world, parent, 2, dependency);
    (world, target, dependency)
}

fn add_dependency(world: &mut World, target: u64, dependency: u64) {
    let parent = world.assignments[0];
    world.send(root::Event::Engine(dependency_edit(parent, target, dependency)));
}

fn dependency_edit(parent: (u64, u64), target: u64, dependency: u64) -> core::Event {
    let mut amendment = jig_test_profile::fixtures::unchanged(b"wait for prerequisite");
    amendment.dependencies = Some(Box::new([dependency]));
    jig_core_kit::fixtures::run_act(
        core::CallKey { task: parent.0, attempt: parent.1, completion: 3, position: 0 },
        ReplyTo::new(Token::new(9950)),
        1,
        ops::Op::Amend {
            task: target,
            revision: 0,
            change: ops::Amending::Tasks { amendment: Box::new(amendment), keep_parameters: false },
        },
        None,
    )
}

fn plan_core(world: &World, seed: u64, waits_for_dependencies: bool) -> (core::engine::Engine, Env<core::Limits>) {
    let (configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    recovered_with(world, configuration.core, &limits, &[effect_kind(5, waits_for_dependencies)])
}

fn describe_effect(
    core: &mut core::engine::Engine,
    env: &Env<core::Limits>,
    origin: core::EffectOrigin,
    description: core::effects::connector::EffectDescription,
) -> Vec<core::Request> {
    let owner = request_effect_owner(core, env, 1);
    let _requests = answer_connector(core, env, 1, Up::Effects(effects::Up::Start { owner, origin }));
    let mut requests = answer_connector(
        core,
        env,
        1,
        Up::Effects(effects::Up::Described { owner, description: Box::new(description) }),
    );
    let mut outputs = Vec::new();
    while let Some(request) = requests.pop() {
        outputs.push(request);
    }
    outputs
}

fn procedure_origin(core: &core::engine::Engine, task: u64) -> core::EffectOrigin {
    let (_, _, step) = test_access::core(core).tasks.procedure_due(task).expect("procedure due");
    core::EffectOrigin::Procedure { task, step, entry: None }
}

#[test]
fn an_undeclared_kind_is_refused_before_a_run_or_procedure_asks_its_judge() {
    use core::effects::connector::EffectRefusal;
    const SEED: u64 = 886;
    let (mut configuration, limits) = fixture(SEED, true);
    configuration.core.defaults.rules.ceiling.grants[0].kind = 2;
    let policy = &mut configuration.core.seed_projects[0].policy.policy;
    policy.ceiling.grants[0].kind = 2;
    policy.roles[0].authority.grants[0].kind = 2;
    policy.requirements[0].kind = 3;
    let core_config = configuration.core.clone();
    let mut world = World::new(Setup {
        seed: SEED,
        requirement: true,
        configuration: Some(configuration),
        limits,
        ..Setup::default()
    });
    world.hold_procedures = true;
    world.delegate();
    let task = world.procedure.expect("delegated procedure");
    let key = world.call_key(2);
    for procedure in [false, true] {
        let restore = || {
            let (core, env) =
                recovered_with(&world, core_config.clone(), &limits, &[effect_kind(1, false), effect_kind(2, false)]);
            let origin = if procedure {
                procedure_origin(&core, task)
            } else {
                core::EffectOrigin::Call { to: ReplyTo::new(Token::new(9954)), key, deadline: env.wall }
            };
            (core, env, origin)
        };
        let (mut core, env, origin) = restore();
        let asking = if procedure { task } else { key.task };
        let before = test_access::core(&core).tasks.task(asking).expect("live requester").numbers;
        let mut unknown = description();
        unknown.effect.kind = 3;
        assert_eq!(
            test_access::core(&core).connector_needed_judges(1, &unknown.effect).expect("checkable effect").len(),
            1
        );
        let outputs = describe_effect(&mut core, &env, origin, unknown);
        assert!(outputs.iter().any(|request| matches!(request,
            core::Request::Ask(jig_domain_contract::Connector(1), jig::Ask::Effects(jig::effects::Ask::Drop {
                answer: authority::Answer::Refuse, why: EffectRefusal::Description, findings, ..
            })) if findings.is_empty()
        )));
        assert!(!outputs.iter().any(|request| matches!(
            request,
            core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Judge { .. } | jig::effects::Ask::Keep { .. }))
        )));
        assert_eq!(test_access::core(&core).tasks.task(asking).expect("live requester").numbers, before);
        if !procedure {
            assert_eq!(
                test_access::core(&core).calls.decision(key),
                Some(&core::CallPart::EffectDenied { answer: authority::Answer::Refuse, findings: Box::new([]) })
            );
        }
        let (mut core, env, origin) = restore();
        let mut declared = description();
        declared.effect.kind = 2;
        let outputs = describe_effect(&mut core, &env, origin, declared);
        assert!(
            outputs.iter().any(|request| matches!(
                request,
                core::Request::Ask(
                    jig_domain_contract::Connector(1),
                    jig::Ask::Effects(jig::effects::Ask::Keep { .. })
                )
            )),
            "declared kind is kept (procedure={procedure}): {outputs:?}"
        );
    }
}

#[test]
fn a_kept_procedures_waiting_effect_is_refused_naming_its_pending_dependency() {
    const SEED: u64 = 880;
    let (mut world, task, dependency) = dependency_world(SEED, tasks::Executor::Procedure { connector: 1, code: 1 });
    add_dependency(&mut world, task, dependency);
    let (mut core, env) = plan_core(&world, SEED, true);
    let before = test_access::core(&core).tasks.task(task).expect("live procedure").clone();
    let origin = procedure_origin(&core, task);
    let outputs = describe_effect(&mut core, &env, origin, description());
    let problem = tasks::Problem::naming(Some(task), tasks::Refusal::Kept, &[dependency]);
    assert!(outputs.iter().any(|request| matches!(request,
        core::Request::Ask(jig_domain_contract::Connector(1), jig::Ask::Procedures(jig::procedures::Ask::StepRefused { task: number, why: jig_domain_contract::ops::Refused { at: None, why: jig_domain_contract::ops::Why::Problem(why) }, .. }))
            if *number == task && *why == problem
    )));
    assert!(outputs.iter().any(|request| matches!(
        request,
        core::Request::Ask(
            _,
            jig::Ask::Effects(jig::effects::Ask::Drop {
                answer: authority::Answer::Refuse,
                why: core::effects::connector::EffectRefusal::Dependencies,
                ..
            })
        )
    )));
    assert_eq!(test_access::core(&core).tasks.task(task), Some(&before));
}

#[test]
fn a_configured_kept_start_starts_its_procedure_and_refuses_its_waiting_effect() {
    use jig_core_world::fixtures::{delegate, live_row, member};
    const SEED: u64 = 889;
    let (mut configuration, limits) = jig_core_world::faults::plan_fixture(SEED);
    configuration.core.kept_starts = Box::new([tasks::KeptStart { connector: 1, code: 1 }]);
    let mut world = World::new(Setup { seed: SEED, configuration: Some(configuration), limits, ..Setup::default() });
    world.hold_procedures = true;
    let parent = world.assignments[0];
    let dependency = member(&world, tasks::Executor::Agent { charter: 1 }, b"prerequisite");
    let dependency = delegate(&mut world, parent, 1, dependency);
    let mut target = member(&world, tasks::Executor::Procedure { connector: 1, code: 1 }, b"kept start");
    target.dependencies = Box::new([core::Dependency::Existing(dependency)]);
    let task = delegate(&mut world, parent, 2, target);
    assert_eq!(live_row(&world, task).phase, tasks::Phase::Active(tasks::Active::Due));
    assert!(
        world.procedure_inputs.iter().any(|(_, connector, code, context)| {
            *connector == 1 && *code == 1 && context.task == task && context.pending.as_ref() == [dependency]
        }),
        "procedures::Ask::Start reaches the connector with its pending dependency"
    );
    let (mut configuration, _) = jig_core_world::faults::plan_fixture(SEED);
    configuration.core.kept_starts = Box::new([tasks::KeptStart { connector: 1, code: 1 }]);
    let (mut core, env) = recovered_with(&world, configuration.core, &limits, &[effect_kind(5, true)]);
    let before = test_access::core(&core).tasks.task(task).expect("live procedure").clone();
    let origin = procedure_origin(&core, task);
    let outputs = describe_effect(&mut core, &env, origin, description());
    let problem = tasks::Problem::naming(Some(task), tasks::Refusal::Kept, &[dependency]);
    assert!(outputs.iter().any(|request| matches!(request,
        core::Request::Ask(jig_domain_contract::Connector(1), jig::Ask::Procedures(jig::procedures::Ask::StepRefused { task: number, why: jig_domain_contract::ops::Refused { at: None, why: jig_domain_contract::ops::Why::Problem(why) }, .. }))
            if *number == task && *why == problem
    )));
    assert!(outputs.iter().any(|request| matches!(
        request,
        core::Request::Ask(
            _,
            jig::Ask::Effects(jig::effects::Ask::Drop {
                answer: authority::Answer::Refuse,
                why: core::effects::connector::EffectRefusal::Dependencies,
                ..
            })
        )
    )));
    assert_eq!(test_access::core(&core).tasks.task(task), Some(&before));
}

#[test]
fn a_kept_procedures_non_waiting_effect_is_admitted() {
    const SEED: u64 = 881;
    let (mut world, task, dependency) = dependency_world(SEED, tasks::Executor::Procedure { connector: 1, code: 1 });
    add_dependency(&mut world, task, dependency);
    let (mut core, env) = plan_core(&world, SEED, false);
    let origin = procedure_origin(&core, task);
    let outputs = describe_effect(&mut core, &env, origin, description());
    assert!(
        outputs
            .iter()
            .any(|request| matches!(request, core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. }))))
    );
    assert_eq!(test_access::core(&core).tasks.task(task).expect("live procedure").waiting_on.as_ref(), &[dependency]);
}

#[test]
fn a_procedures_waiting_effect_is_admitted_after_its_dependencys_met() {
    const SEED: u64 = 882;
    let (mut world, task, dependency) = dependency_world(SEED, tasks::Executor::Procedure { connector: 1, code: 1 });
    add_dependency(&mut world, task, dependency);
    let &(task_number, attempt) =
        world.assignments.iter().find(|(number, _)| *number == dependency).expect("dependency assigned");
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: task_number,
        attempt,
        cumulative: 0,
        end: tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"prerequisite done".as_slice().into() },
            cancel_delegates: false,
        },
    });
    let (mut core, env) = plan_core(&world, SEED, true);
    let origin = procedure_origin(&core, task);
    let outputs = describe_effect(&mut core, &env, origin, description());
    assert!(
        outputs
            .iter()
            .any(|request| matches!(request, core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. }))))
    );
    assert!(test_access::core(&core).tasks.task(task).expect("live procedure").waiting_on.is_empty());
    assert!(
        jig_core_world::fixtures::live_row(&world, task)
            .inbox
            .iter()
            .any(|word| word.kind == tasks::MessageKind::Met { dependency, removed: false })
    );
}

#[test]
fn a_kept_agent_effect_call_is_answered_with_its_pending_dependency() {
    const SEED: u64 = 883;
    let (mut world, task, dependency) = dependency_world(SEED, tasks::Executor::Agent { charter: 1 });
    add_dependency(&mut world, task, dependency);
    let &(task, attempt) = world.assignments.iter().find(|(number, _)| *number == task).expect("kept run still live");
    let (mut core, env) = plan_core(&world, SEED, true);
    let key = core::CallKey { task, attempt, completion: 1, position: 0 };
    let origin = core::EffectOrigin::Call { to: ReplyTo::new(Token::new(9951)), key, deadline: env.wall };
    let outputs = describe_effect(&mut core, &env, origin, description());
    let problem = tasks::Problem::naming(Some(task), tasks::Refusal::Kept, &[dependency]);
    assert!(outputs.iter().any(|request| matches!(request,
        core::Request::Held(held) if matches!(held, Peer::Hosting(Assemble::Answer { key: named, part: core::CallPart::EffectRefused(why), .. }) if *named == key && *why == problem)
    )));
    assert_eq!(test_access::core(&core).calls.decision(key), Some(&core::CallPart::EffectRefused(problem)));
}

#[test]
fn a_kept_tasks_refused_effect_is_denied_rather_than_kept() {
    const SEED: u64 = 885;
    let (mut world, task, dependency) = dependency_world(SEED, tasks::Executor::Agent { charter: 1 });
    add_dependency(&mut world, task, dependency);
    let &(task, attempt) = world.assignments.iter().find(|(number, _)| *number == task).expect("kept run still live");
    let (mut core, env) = plan_core(&world, SEED, true);
    let key = core::CallKey { task, attempt, completion: 1, position: 0 };
    let origin = core::EffectOrigin::Call { to: ReplyTo::new(Token::new(9952)), key, deadline: env.wall };
    let mut effect = description();
    effect.effect.access = authority::EffectAccess::Context;
    let outputs = describe_effect(&mut core, &env, origin, effect);
    assert!(outputs.iter().any(|request| matches!(
        request,
        core::Request::Ask(
            _,
            jig::Ask::Effects(jig::effects::Ask::Drop {
                answer: authority::Answer::Refuse,
                why: core::effects::connector::EffectRefusal::Authority,
                ..
            })
        )
    )));
    assert!(matches!(
        test_access::core(&core).calls.decision(key),
        Some(core::CallPart::EffectDenied { answer: authority::Answer::Refuse, .. })
    ));
}

#[test]
fn a_dependency_added_while_judges_answer_refuses_a_waiting_effect() {
    const SEED: u64 = 884;
    let (world, task, dependency) = dependency_world(SEED, tasks::Executor::Agent { charter: 1 });
    let parent = world.assignments[0];
    let &(task, attempt) = world.assignments.iter().find(|(number, _)| *number == task).expect("live caller");
    let (mut core, env) = plan_core(&world, SEED, true);
    let (configuration, _) = fixture(SEED, true);
    let policy = configuration.core.seed_projects[0].policy.policy.clone();
    let mut facts = Queue::uncapped();
    authority::step(
        &mut test_access::core_mut(&mut core).authority,
        authority::Event::Policy { project: 1, policy },
        &mut facts,
    );
    let key = core::CallKey { task, attempt, completion: 1, position: 0 };
    let origin = core::EffectOrigin::Call { to: ReplyTo::new(Token::new(9952)), key, deadline: env.wall };
    let outputs = describe_effect(&mut core, &env, origin, description());
    let judge = outputs
        .into_iter()
        .find_map(|request| match request {
            core::Request::AskApplication(_) => panic!("this fixture does not judge party or run acts"),
            core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Judge { owner, judge, .. })) => {
                Some((owner, judge))
            }
            core::Request::Write(_)
            | core::Request::Ask(_, _)
            | core::Request::AskDecided(..)
            | core::Request::Held(_)
            | core::Request::Now(_) => None,
        })
        .expect("judge outstanding");
    let _requests = jig_core_kit::fixtures::step_engine(&mut core, &env, dependency_edit(parent, task, dependency));
    let outputs = verdict(&mut core, &env, judge);
    let problem = tasks::Problem::naming(Some(task), tasks::Refusal::Kept, &[dependency]);
    assert!(outputs.iter().any(|request| matches!(request,
        core::Request::Held(held) if matches!(held, Peer::Hosting(Assemble::Answer { part: core::CallPart::EffectRefused(why), .. }) if *why == problem)
    )));
    assert!(
        !outputs
            .iter()
            .any(|request| matches!(request, core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. }))))
    );
}
