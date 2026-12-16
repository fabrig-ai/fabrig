//! The run's data check is pure; the core world only tests routing.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "unit tests build fixtures and inspect selected child events"
)]
use crate::engine::application;
use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use crate::tests::*;
use jig_domain_link::{
    Bounds, CountKind, EndpointBound, Form, GrantTable, Hello, Hosting, Login, LoginMethod, LoginState, Phase, Scheme,
    SourceFailure, SourceName,
};
const TASK: u64 = 1;
const FIRST: Token = Token::new(7);
const SECOND: Token = Token::new(11);

pub(in crate::tests) fn account(core: &mut Core, limits: &Limits, event: accounts::Event) {
    let mut out = Queue::uncapped();
    accounts::step(
        &mut core.accounts,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.accounts },
        event,
        &mut out,
    );
}
pub(in crate::tests) fn granted(core: &mut Core, limits: &Limits, source: u32) {
    account(
        core,
        limits,
        accounts::Event::Component(accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: source,
            generation: 1,
            valid: Duration::from_secs(60),
        }),
    );
}
pub(in crate::tests) fn host(core: &mut Core, limits: &Limits, channel: Token, names: &[&[u8]]) {
    host_with_logins(core, limits, channel, names, Box::new([]));
}
pub(in crate::tests) fn host_with_logins(
    core: &mut Core,
    limits: &Limits,
    channel: Token,
    names: &[&[u8]],
    logins: Box<[Login]>,
) {
    host_with_endpoints(core, limits, channel, names, logins, Box::new([]));
}
pub(in crate::tests) fn host_with_endpoints(
    core: &mut Core,
    limits: &Limits,
    channel: Token,
    names: &[&[u8]],
    logins: Box<[Login]>,
    endpoints: Box<[u32]>,
) {
    let mut bounds = fixtures::bounds();
    bounds.program_endpoints = endpoints;
    let mut declared: Vec<_> = names
        .iter()
        .filter_map(|name| core.settings.configured().models.iter().find(|model| model.name.as_ref() == *name))
        .map(|model| EndpointBound { endpoint: model.endpoint, window: 8192, output: 1024 })
        .collect();
    declared.sort_by_key(|endpoint| endpoint.endpoint);
    declared.dedup_by_key(|endpoint| endpoint.endpoint);
    bounds.endpoints = declared.into_boxed_slice();
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
        fleet::Event::Hello {
            worker: if channel == fixtures::ENGINE {
                fixtures::OWN_POSITION
            } else {
                u32::from(channel == SECOND).min(limits.fleet.workers.saturating_sub(1))
            },
            channel,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds,
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
        &mut out,
    );
    if channel != fixtures::ENGINE {
        fleet::step(
            &mut core.fleet,
            &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
            fleet::Event::Logins { channel, logins },
            &mut out,
        );
    }
}
fn ready(none: bool) -> (Core, Limits) {
    ready_configured(none, None, None)
}

fn ready_configured(none: bool, own_worker: Option<u32>, planner: Option<u16>) -> (Core, Limits) {
    let (base, mut limits) = core();
    limits.accounts.accounts = 4;
    limits.accounts.holder_accounts = 4;
    limits.accounts.credentials = 3;
    limits.fleet.workers = 2;
    limits.run_bytes = 4096;
    let mut config = config(41);
    config.own_worker = own_worker;
    let mut same = scripted_model();
    same.name = b"same".as_slice().into();
    let mut other = scripted_model();
    other.provider = 2;
    other.name = b"other".as_slice().into();
    other.endpoint = 2;
    config.settings.models = Box::new([scripted_model(), same.clone(), other.clone()]);
    config.defaults.charters[0].policy.alternatives = Box::new([same, other]);

    let provider = accounts::Provider {
        list: None,
        name: b"Fake".as_slice().into(),
        signed_in_plan: !none,
        manage_usage: Some(b"https://usage.example/".as_slice().into()),
        number: 2,
        offers: accounts::Offers { sign_in: !none, key: false, programs: Box::new([]) },
    };
    config.settings.llm_providers.providers = Box::new([config.settings.llm_providers.providers[0].clone(), provider]);
    let mut declarations = empty_declarations(&config);
    for declaration in &mut declarations {
        declaration.plans = planner == Some(declaration.connector.0);
    }
    let mut core = seeded_core_with_declarations(config, &declarations, &limits).expect("fixture core configuration");
    core.people = base.people;
    core.lifecycle.set_opened_for_test(true);
    restore_key_account(&mut core, &limits, 0, 1, 1);
    if !none {
        restore_key_account(&mut core, &limits, 3, 2, 2);
    }
    make_task(&mut core, &limits, TASK);
    account(&mut core, &limits, accounts::Event::Want);
    granted(&mut core, &limits, 1);
    host(&mut core, &limits, FIRST, &[b"scripted", b"same"]);
    host(&mut core, &limits, SECOND, &[b"scripted", b"same", b"other"]);
    (core, limits)
}

#[test]
fn a_precomputed_policy_keeps_its_model_and_matching_host() {
    let (mut core, limits) = ready(false);
    granted(&mut core, &limits, 2);
    let mut policy = core.chosen_policy(TASK);
    let main = policy.alternatives[1].clone();
    policy.alternatives = Box::new([policy.model.clone(), policy.alternatives[0].clone()]);
    policy.model = main;
    let choice = core
        .run_choice_for_policy(TASK, Some(policy.clone()), (core.decision.now(), core.decision.wall()))
        .expect("precomputed policy is usable");
    assert_eq!(choice.policy, policy, "the account and host probe keeps the supplied policy");
    assert_eq!(choice.placement.channel, SECOND, "only the second host serves its main model");
}

const RESUME_UNTIL: Wall = Wall::from_nanos(100);

fn suspended_on_second(core: &mut Core, limits: &Limits) {
    let mut row = core.tasks.task(TASK).unwrap().clone();
    row.run_mut().unwrap().suspension = Some(tasks::Suspension { worker: 2, since: Wall::EPOCH, until: RESUME_UNTIL });
    let ledger = *core.tasks.funding(row.funder).unwrap();
    fixtures::restore(core, limits, Box::new([row]));
    send_task(core, limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
    send_task(core, limits, tasks::Event::Check);
    send_task(core, limits, tasks::Event::Restored);
}

fn placement_worker(core: &mut Core, limits: &Limits, worker: u32, channel: Token, slots: u32, workstreams: &[u64]) {
    fleet_event(
        core,
        limits,
        core.decision.wall(),
        fleet::Event::Hello {
            worker,
            channel,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds: fixtures::bounds(),
                stop_bound: Duration::ZERO,
                slots,
                workstreams: workstreams.into(),
                hosting: Box::new([]),
            },
        },
    );
    inventory(core, limits, channel, Box::new([]));
}

#[test]
fn a_suspension_overrides_affinity_and_free_room_only_before_its_until() {
    for affinity in [false, true] {
        let (mut core, mut limits) = ready(false);
        limits.fleet.slots = 2;
        core.fleet = placement_fleet(&core, &limits);
        let mut configuration = config(41);
        for worker in &mut configuration.defaults.workers {
            worker.places = 2;
        }
        core.fleet.configure_workers(crate::limits::problems(&configuration.defaults.workers, &limits).unwrap());
        placement_worker(&mut core, &limits, 0, FIRST, 2, if affinity { &[TASK] } else { &[] });
        placement_worker(&mut core, &limits, 1, SECOND, 1, &[]);
        assert_eq!(core.run_choice(TASK).unwrap().placement.channel, FIRST, "ordinary placement");
        suspended_on_second(&mut core, &limits);
        assert_eq!(core.run_choice(TASK).unwrap().placement.channel, SECOND);
        core.decision.set_clock(core.decision.now(), RESUME_UNTIL);
        assert_eq!(core.run_choice(TASK).unwrap().placement.channel, FIRST, "the window excludes equality");
        assert_eq!(document_wait(&core, &limits), None);
        core.decision.set_clock(core.decision.now(), Wall::from_nanos(101));
        assert_eq!(core.run_choice(TASK).unwrap().placement.channel, FIRST, "expired suspension");
    }
}

#[test]
fn a_suspended_task_waits_for_its_workers_new_admitted_channel_and_logins() {
    const RETURNED: Token = Token::new(23);
    let (mut core, limits) = ready(false);
    suspended_on_second(&mut core, &limits);
    fleet_event(&mut core, &limits, Wall::EPOCH, fleet::Event::Lost { channel: SECOND });
    core.fleet.reclaim();
    let wait = RunWait::Worker { worker: 2, until: RESUME_UNTIL };
    assert_eq!(core.run_choice(TASK), Err(wait));
    assert_eq!(document_wait(&core, &limits), Some(TaskRunWait::Worker { worker: 2, until: RESUME_UNTIL }));
    fleet_event(
        &mut core,
        &limits,
        Wall::EPOCH,
        fleet::Event::Hello {
            worker: 1,
            channel: RETURNED,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds: fixtures::bounds(),
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    );
    assert_eq!(core.run_choice(TASK), Err(wait), "hello alone is not ready");
    inventory(&mut core, &limits, RETURNED, Box::new([]));
    assert_eq!(core.run_choice(TASK).unwrap().placement.channel, RETURNED);
    assert_eq!(document_wait(&core, &limits), None);
}

#[test]
fn an_unavailable_suspension_worker_is_not_replaced_or_explained_by_another_host() {
    #[derive(Clone, Copy, Debug)]
    enum Unavailable {
        Away,
        Draining,
        Mismatched,
        Untranslated,
        Full,
        RefusedHello,
    }
    for unavailable in [
        Unavailable::Away,
        Unavailable::Draining,
        Unavailable::Mismatched,
        Unavailable::Untranslated,
        Unavailable::Full,
        Unavailable::RefusedHello,
    ] {
        let (mut core, limits) = ready(false);
        suspended_on_second(&mut core, &limits);
        match unavailable {
            Unavailable::Away => fleet_event(&mut core, &limits, Wall::EPOCH, fleet::Event::Lost { channel: SECOND }),
            Unavailable::Draining => {
                fleet_event(&mut core, &limits, Wall::EPOCH, fleet::Event::Draining { channel: SECOND });
            }
            Unavailable::Mismatched => {
                fleet_event(&mut core, &limits, Wall::EPOCH, fleet::Event::Mismatch { channel: SECOND });
            }
            Unavailable::Untranslated | Unavailable::Full => {
                let version = core.charter_version(TASK).unwrap();
                fleet_event(
                    &mut core,
                    &limits,
                    Wall::EPOCH,
                    fleet::Event::Start {
                        placement: Some(fleet::PlacementConstraint { channel: SECOND, kind: fleet::HostKind::Worker }),
                        version,
                        grants: Box::new([]),
                        reply_to: ReplyTo::new(SECOND),
                        run: Token::new(TASK),
                        attempt: Token::new(42),
                        workstream: TASK,
                        kinds: fleet::Kinds::Workers,
                        assignment: fleet::Assignment { turns: FIRST, answered: SECOND },
                    },
                );
                fleet::resume(
                    &mut core.fleet,
                    &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
                    true,
                    &mut Queue::uncapped(),
                );
                if let Unavailable::Untranslated = unavailable {
                    fleet_event(
                        &mut core,
                        &limits,
                        Wall::EPOCH,
                        fleet::Event::Answer {
                            channel: SECOND,
                            run: Token::new(TASK),
                            attempt: Token::new(42),
                            answer: fleet::Answer::Untranslated,
                            terminal: terminal_fixture(fleet::Outcome::End(tasks::End::Parked)),
                        },
                    );
                }
            }
            Unavailable::RefusedHello => {
                for channel in [FIRST, SECOND] {
                    fleet_event(&mut core, &limits, Wall::EPOCH, fleet::Event::Lost { channel });
                }
                let mut bounds = fixtures::bounds();
                bounds.turns = 0;
                fleet_event(
                    &mut core,
                    &limits,
                    Wall::EPOCH,
                    fleet::Event::Hello {
                        worker: 1,
                        channel: SECOND,
                        hello: Hello {
                            fresh: false,
                            application: Box::new([]),
                            reads_usage: true,
                            models: false,
                            bounds,
                            jobs: Box::new([]),
                            stop_bound: Duration::ZERO,
                            slots: 1,
                            workstreams: Box::new([]),
                            hosting: Box::new([]),
                        },
                    },
                );
            }
        }
        assert_eq!(core.run_choice(TASK), Err(RunWait::Worker { worker: 2, until: RESUME_UNTIL }), "{unavailable:?}");
        assert_eq!(
            document_wait(&core, &limits),
            Some(TaskRunWait::Worker { worker: 2, until: RESUME_UNTIL }),
            "{unavailable:?}"
        );
        core.decision.set_clock(core.decision.now(), RESUME_UNTIL);
        if let Unavailable::RefusedHello = unavailable {
            let Some(TaskRunWait::Refused(_)) = document_wait(&core, &limits) else {
                panic!("the expired window permits the hello refusal");
            };
        } else {
            assert_eq!(core.run_choice(TASK).unwrap().placement.channel, FIRST, "{unavailable:?}");
            assert_eq!(document_wait(&core, &limits), None);
        }
    }
}

#[test]
fn a_suspended_task_waits_for_its_paused_worker_until_it_resumes_or_the_window_ends() {
    use jig_domain_link::PauseState;
    for state in [PauseState::Paused, PauseState::Draining, PauseState::Drained] {
        let (mut core, limits) = ready(false);
        suspended_on_second(&mut core, &limits);
        fleet_event(&mut core, &limits, Wall::EPOCH, fleet::Event::Paused { channel: SECOND, state });
        assert_eq!(core.run_choice(TASK), Err(RunWait::Worker { worker: 2, until: RESUME_UNTIL }));
        assert_eq!(document_wait(&core, &limits), Some(TaskRunWait::Worker { worker: 2, until: RESUME_UNTIL }));
        fleet_event(
            &mut core,
            &limits,
            Wall::EPOCH,
            fleet::Event::Paused { channel: SECOND, state: PauseState::Taking },
        );
        assert_eq!(core.run_choice(TASK).unwrap().placement.channel, SECOND);
        fleet_event(&mut core, &limits, Wall::EPOCH, fleet::Event::Paused { channel: SECOND, state });
        core.decision.set_clock(core.decision.now(), RESUME_UNTIL);
        assert_eq!(core.run_choice(TASK).unwrap().placement.channel, FIRST);
        assert_eq!(document_wait(&core, &limits), None);
    }
}

#[test]
fn a_suspended_tasks_account_and_credential_waits_still_name_their_cause() {
    let (mut core, limits) = ready(false);
    suspended_on_second(&mut core, &limits);
    account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: None });
    assert_eq!(
        core.run_choice(TASK),
        Err(RunWait::Account {
            account: Some(0),
            source: Some(1),
            why: accounts::WaitWhy::Source(accounts::State::Limited { until: None }),
        })
    );
    assert_eq!(
        document_wait(&core, &limits),
        Some(TaskRunWait::Account {
            account: Some(0),
            source: Some(1),
            why: TaskWaitWhy::Source(TaskSourceState::Limited { until: None }),
        })
    );
    let (mut core, limits) = ready(false);
    suspended_on_second(&mut core, &limits);
    assert_eq!(core.run_choice(TASK).unwrap().placement.channel, SECOND);
    assert_eq!(core.preparation.keep_credentials(TASK, Box::new([7])), None);
    let context = core.tasks.run_context(TASK).unwrap();
    assert_eq!(
        core.run_admission(&context, core.decision.wall(), Box::new([])),
        RunAdmission::Wait(RunWait::Credential)
    );
    assert_eq!(document_wait(&core, &limits), Some(TaskRunWait::Credential));
}

#[test]
#[expect(clippy::wildcard_enum_match_arm, reason = "the restored fixture emits only Adopt or Cross")]
fn restored_claims_pass_their_worker_setting_as_a_position() {
    for (number, crossed) in [(None, false), (Some(2), false), (Some(2), true)] {
        let (mut core, limits) = ready(false);
        let mut proof = RunProof::claimed(TASK, 7, 7, None, fleet::HostKind::Worker);
        proof.worker = number;
        proof.crossed = crossed;
        core.runs.seed_proof(TASK, proof);
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        core.adopt(&env, TASK, 7, 0);
        let position = match core.lifecycle.pop_adoption().expect("restored claim") {
            fleet::Event::Adopt { worker, .. } if !crossed => worker,
            fleet::Event::Cross { worker, .. } if crossed => worker,
            other => panic!("restored claim: {other:?}"),
        };
        assert_eq!(position, number.map(|number| number - 1));
    }
}

#[test]
fn a_due_agent_s_readiness_is_its_admission_in_every_state() {
    #[derive(Clone, Copy, Debug)]
    enum State {
        Usable,
        NoHost,
        Limited,
        Credential,
        BudgetWithoutHost,
        DeadlineWithCredential,
    }
    for (state, expected, is_ready) in [
        (State::Usable, None, true),
        (State::NoHost, Some(RunAdmission::Wait(RunWait::Host)), false),
        (
            State::Limited,
            Some(RunAdmission::Wait(RunWait::Account {
                account: Some(0),
                source: Some(1),
                why: accounts::WaitWhy::Source(accounts::State::Limited { until: None }),
            })),
            false,
        ),
        (State::Credential, Some(RunAdmission::Wait(RunWait::Credential)), false),
        (State::BudgetWithoutHost, Some(RunAdmission::Hold(tasks::Hold::Budget)), true),
        (State::DeadlineWithCredential, Some(RunAdmission::Hold(tasks::Hold::Deadline)), true),
    ] {
        let (mut core, limits) = ready(false);
        match state {
            State::NoHost | State::BudgetWithoutHost => core.fleet = placement_fleet(&core, &limits),
            State::Limited => account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: None }),
            State::Usable | State::Credential | State::DeadlineWithCredential => {}
        }
        let credential = match state {
            State::Credential | State::DeadlineWithCredential => true,
            State::Usable | State::NoHost | State::Limited | State::BudgetWithoutHost => false,
        };
        if credential {
            assert_eq!(core.preparation.keep_credentials(TASK, Box::new([7])), None);
            assert!(!core.credentials_ready(TASK, core.decision.now()));
        }
        let mut row = core.tasks.task(TASK).unwrap().clone();
        let changed = match state {
            State::BudgetWithoutHost => {
                row.numbers.spent = row.numbers.budget;
                true
            }
            State::DeadlineWithCredential => {
                row.authority.budget.deadline = Some(Wall::EPOCH);
                core.decision.set_clock(core.decision.now(), Wall::from_nanos(1));
                true
            }
            State::Usable | State::NoHost | State::Limited | State::Credential => false,
        };
        if changed {
            let ledger = *core.tasks.funding(row.funder).unwrap();
            fixtures::restore(&mut core, &limits, Box::new([row]));
            send_task(&mut core, &limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
            send_task(&mut core, &limits, tasks::Event::Check);
            send_task(&mut core, &limits, tasks::Event::Restored);
        }
        let expected = expected.unwrap_or_else(|| {
            RunAdmission::Allow(Box::new(RunAllowance { choice: core.run_choice(TASK).unwrap(), spend: 50 }))
        });
        let context = core.tasks.run_context(TASK).unwrap();
        assert_eq!(core.tasks.task(TASK).unwrap().phase, tasks::Phase::Active(tasks::Active::Due), "{state:?}");
        assert_eq!(core.run_admission(&context, core.decision.wall(), Box::new([])), expected, "{state:?}");
        assert_eq!(core.agent_ready(TASK, false, core.decision.now(), core.decision.wall()), is_ready, "{state:?}");
        core.preparation.remember_due(TASK, false);
        assert_eq!(core.due_ready(core.decision.now(), core.decision.wall()), is_ready, "{state:?}");
        assert_eq!(core.take_due(core.decision.now(), core.decision.wall()).is_some(), is_ready, "{state:?}");
    }
}

/// Claims and jobs check the task's moved deadline, including the open gap (executors.md, 6.3).
#[test]
fn run_and_job_checks_move_only_the_suspended_tasks_deadline() {
    fn minute(value: u64) -> Wall {
        Wall::from_nanos(Duration::from_secs(value * 60).as_nanos())
    }
    for (open, at, held) in [(false, 730, false), (false, 740, false), (false, 741, true), (true, 725, false)] {
        let (mut core, limits) = ready(false);
        let mut row = core.tasks.task(TASK).unwrap().clone();
        row.authority.budget.deadline = Some(minute(720));
        if open {
            row.run_mut().unwrap().suspension =
                Some(tasks::Suspension { worker: 2, since: minute(690), until: minute(710) });
        } else {
            row.run_mut().unwrap().suspended = Duration::from_secs(20 * 60).as_nanos();
        }
        let authority = row.authority.clone();
        let ledger = *core.tasks.funding(row.funder).unwrap();
        fixtures::restore(&mut core, &limits, Box::new([row]));
        send_task(&mut core, &limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
        send_task(&mut core, &limits, tasks::Event::Check);
        send_task(&mut core, &limits, tasks::Event::Restored);
        let context = core.tasks.run_context(TASK).unwrap();
        let admission = core.run_admission(&context, minute(at), Box::new([]));
        let job = crate::routing::run::jobs::admission(&core, &context, minute(at), Box::new([]));
        if held {
            assert_eq!(admission, RunAdmission::Hold(tasks::Hold::Deadline));
            assert_eq!(job, Err(RunAdmission::Hold(tasks::Hold::Deadline)));
            // A credential wait cannot hide the moved deadline's hold.
            assert_eq!(core.preparation.keep_credentials(TASK, Box::new([7])), None);
            assert_eq!(
                core.run_admission(&context, minute(at), Box::new([])),
                RunAdmission::Hold(tasks::Hold::Deadline)
            );
        } else {
            let RunAdmission::Allow(_) = admission else { panic!("{admission:?}") };
            assert_eq!(job, Ok(()));
        }
        assert_eq!(core.tasks.task(TASK).unwrap().authority, authority);
    }
}

#[test]
fn a_due_procedure_steps_before_a_due_agent() {
    const GOAL: u64 = 1;
    const AGENT: u64 = 2;
    const PROCEDURE: u64 = 3;
    const PERIOD: tasks::Funder = tasks::Funder::Period { project: 1, period: 1 };
    const LATER: Wall = Wall::from_nanos(1);
    for (same_goal, later) in [(true, false), (true, true), (false, false)] {
        let (mut core, limits) = tree_core();
        core.lifecycle.set_opened_for_test(true);
        let (creator, funder, agent_priority, procedure_priority) = if same_goal {
            let mut goal = new_row(&core, GOAL, PERIOD, Some(1));
            goal.numbers.budget = 300;
            goal.authority.budget.spend = 300;
            fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([goal]));
            (tasks::Party::Task(GOAL), tasks::Funder::Task(GOAL), None, None)
        } else {
            (tasks::Party::Person(1), PERIOD, Some(1), Some(9))
        };
        account(&mut core, &limits, accounts::Event::Want);
        granted(&mut core, &limits, 1);
        host(&mut core, &limits, FIRST, &[b"scripted"]);
        let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let mut agent = new_row(&core, AGENT, funder, agent_priority);
        agent.numbers.budget = 100;
        agent.authority.budget.spend = 100;
        let mut procedure = new_row(&core, PROCEDURE, funder, procedure_priority);
        procedure.executor = tasks::Executor::Procedure { connector: 1, code: 1 };
        if later {
            make_due_batch(&mut core, &env, creator, Box::new([agent]));
            env.now = Time::from_nanos(LATER.as_nanos());
            env.wall = LATER;
            make_due_batch(&mut core, &env, creator, Box::new([procedure]));
        } else {
            make_due_batch(&mut core, &env, creator, Box::new([agent, procedure]));
        }
        assert_eq!(core.due(env.now, env.wall), Some(Timer::Activate));
        let requests = fire(&mut core, &env, Timer::Activate);
        let mut started = None;
        for request in &requests {
            if let Output::Port(Request::Ask(
                _,
                jig_domain_contract::Ask::Procedures(jig_domain_contract::procedures::Ask::Start { context, .. }),
            )) = request
            {
                assert!(started.replace(context.task).is_none(), "one procedure step");
            }
        }
        assert_eq!(started, Some(PROCEDURE), "the procedure is first: same goal={same_goal}, later={later}");
        assert_eq!(core.tasks.task(AGENT).unwrap().phase, tasks::Phase::Active(tasks::Active::Due));
        assert_eq!(core.due(env.now, env.wall), Some(Timer::Activate));
        drop(fire(&mut core, &env, Timer::Activate));
        assert_eq!(core.tasks.task(AGENT).unwrap().phase, tasks::Phase::Active(tasks::Active::Preparing));
    }
}

fn make_due_batch(core: &mut Core, env: &Env<Limits>, creator: tasks::Party, batch: Box<[tasks::New]>) {
    drop(step(
        core,
        env,
        CoreEvent::Tasks(tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(u64::MAX)),
            creator,
            batch,
        }),
    ));
}

#[test]
fn a_lower_numbered_goals_waiting_run_starts_first() {
    // One occupied host slot is freed for the two waiting runs.
    const SLOTS: u32 = 1;
    const OLDER: u64 = 2;
    const NEWER: u64 = 3;
    const BUSY_ATTEMPT: Token = Token::new(9);
    const EARLIER: Wall = Wall::from_nanos(1);
    const LATER: Wall = Wall::from_nanos(2);
    for (older_priority, newer_priority, newer_since, expected) in [
        (Some(9), Some(1), LATER, NEWER),
        (None, Some(0), LATER, NEWER),
        (Some(0), None, LATER, OLDER),
        (Some(1), Some(1), LATER, OLDER),
        (Some(1), Some(1), EARLIER, OLDER),
    ] {
        let (mut core, limits) = tree_core();
        core.lifecycle.set_opened_for_test(true);
        for (task, priority, since) in [(OLDER, older_priority, EARLIER), (NEWER, newer_priority, newer_since)] {
            let row = new_row(&core, task, tasks::Funder::Period { project: 1, period: 1 }, priority);
            fixtures::make_batch_at(&mut core, &limits, tasks::Party::Person(1), Box::new([row]), since);
        }
        account(&mut core, &limits, accounts::Event::Want);
        granted(&mut core, &limits, 1);
        let environment = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet };
        let mut out = Queue::uncapped();
        fleet::step(
            &mut core.fleet,
            &environment,
            fleet::Event::Hello {
                worker: 0,
                channel: FIRST,
                hello: Hello {
                    fresh: false,
                    application: Box::new([]),
                    reads_usage: true,
                    models: false,
                    jobs: Box::default(),
                    bounds: fixtures::bounds(),
                    stop_bound: Duration::ZERO,
                    slots: SLOTS,
                    workstreams: Box::new([]),
                    hosting: Box::new([Hosting { run: Token::new(TASK), attempt: BUSY_ATTEMPT, phase: Phase::Active }]),
                },
            },
            &mut out,
        );
        while out.pop().is_some() {}
        fleet::step(
            &mut core.fleet,
            &environment,
            fleet::Event::Logins { channel: FIRST, logins: Box::new([]) },
            &mut out,
        );
        while out.pop().is_some() {}
        fleet::step(
            &mut core.fleet,
            &environment,
            fleet::Event::Adopt {
                kept_part: 0,
                job: None,
                kept_output: 0,
                worker: None,
                reply_to: ReplyTo::new(Token::new(1)),
                run: Token::new(TASK),
                attempt: BUSY_ATTEMPT,
                kept: 0,
                kind: fleet::HostKind::Worker,
                worked: false,
                holds: Box::new([]),
                grants: Box::new([]),
            },
            &mut out,
        );
        while out.pop().is_some() {}
        for task in [NEWER, OLDER] {
            core.preparation.remember_due(task, false);
        }
        let env = Env { now: Time::ZERO, wall: LATER, limits };
        assert_ne!(core.due(env.now, env.wall), Some(Timer::Activate), "both runs wait for the occupied slot");
        fleet::step(
            &mut core.fleet,
            &environment,
            fleet::Event::Answer {
                channel: FIRST,
                run: Token::new(TASK),
                attempt: BUSY_ATTEMPT,
                answer: fleet::Answer::Ended,
                terminal: terminal_fixture(fleet::Outcome::End(tasks::End::Parked)),
            },
            &mut out,
        );
        while out.pop().is_some() {}
        fleet::step(
            &mut core.fleet,
            &environment,
            fleet::Event::Acknowledge { run: Token::new(TASK), attempt: BUSY_ATTEMPT },
            &mut out,
        );
        let other = if expected == OLDER { NEWER } else { OLDER };
        for (task, remaining) in [(expected, 1), (other, 0)] {
            assert_eq!(core.due(env.now, env.wall), Some(Timer::Activate), "the freed slot makes work eligible");
            drop(fire(&mut core, &env, Timer::Activate));
            assert!(
                core.preparation.contexts().contains_key(&task),
                "task {task} prepares: {older_priority:?}, {newer_priority:?}"
            );
            assert_eq!(core.preparation.due_tasks().len(), remaining, "each fire takes exactly one task");
        }
    }
}

#[test]
fn optional_unavailable_provider_is_omitted_and_same_provider_shares_one_source() {
    let (core, _) = ready(false);
    let choice = core.run_choice(TASK).unwrap();
    assert_eq!(choice.placement.channel, FIRST);
    assert_eq!(choice.accounts.as_ref(), [authority::AccountBinding { provider: 1, account: 0, source: 1 }]);
    assert_eq!(choice.policy.alternatives.iter().map(|model| model.name.as_ref()).collect::<Vec<_>>(), [b"same"]);
}

#[test]
fn usable_retained_provider_constrains_the_concrete_host() {
    let (mut core, limits) = ready(false);
    granted(&mut core, &limits, 2);
    let mut stale = core.tasks.run_context(TASK).unwrap();
    stale.payer = tasks::Payer::Party(999);
    stale.numbers.budget = 1;
    let RunAdmission::Allow(allowed) = core.run_admission(&stale, Wall::EPOCH, Box::new([])) else {
        panic!("current data allows")
    };
    assert_eq!(allowed.spend, 50);
    assert_eq!(allowed.choice.placement.channel, SECOND);
    assert_eq!(
        allowed.choice.accounts.as_ref(),
        [
            authority::AccountBinding { provider: 1, account: 0, source: 1 },
            authority::AccountBinding { provider: 2, account: 3, source: 2 },
        ]
    );
}

#[test]
fn a_none_provider_is_retained_without_a_credential_grant() {
    let (core, _) = ready(true);
    let choice = core.run_choice(TASK).unwrap();
    assert_eq!(choice.placement.channel, SECOND);
    assert_eq!(
        choice.accounts.as_ref(),
        [
            authority::AccountBinding { provider: 1, account: 0, source: 1 },
            authority::AccountBinding { provider: 2, account: 2, source: 3 },
        ]
    );
    assert_eq!(core.accounts.source_grant(3, Time::ZERO), None);
}

#[test]
fn an_unknown_reset_wait_has_no_readiness_spin_after_a_long_advance() {
    let (mut core, limits) = ready(false);
    account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: None });
    core.decision.set_clock(Time::ZERO.saturating_add(Duration::from_secs(1_000_000)), core.decision.wall());
    core.preparation.remember_due(TASK, false);
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
    assert_eq!(
        core.run_choice(TASK),
        Err(RunWait::Account {
            account: Some(0),
            source: Some(1),
            why: accounts::WaitWhy::Source(accounts::State::Limited { until: None })
        })
    );
}

#[test]
fn adoption_uses_recorded_sources_through_refresh_and_removal() {
    let (mut core, limits) = ready(false);
    granted(&mut core, &limits, 2);
    let mut proof = RunProof::claimed(TASK, 7, 7, None, fleet::HostKind::Worker);
    proof.placement = Some(FIRST);
    proof.accounts = Box::new([authority::AccountBinding { provider: 2, account: 3, source: 2 }]);
    core.runs.seed_proof(TASK, proof);
    for usable in [true, false] {
        if !usable {
            account(&mut core, &limits, accounts::Event::Limited { account: 2, reset: None });
        }
        core.adopt(&Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, TASK, 7, 0);
        let fleet::Event::Adopt { holds, grants, .. } = core.lifecycle.pop_adoption().unwrap() else {
            panic!("recorded adoption")
        };
        assert_eq!(holds.as_ref(), [fleet::GrantName { table: GrantTable::Accounts, account: 2 }]);
        assert_eq!(grants.len(), usize::from(usable));
        if let Some(grant) = grants.first() {
            assert_eq!(grant.account, 2);
        }
        core.runs.take_restored_report(TASK);
    }
    core.runs.proof_mut(TASK).unwrap().accounts[0] = authority::AccountBinding { provider: 1, account: 99, source: 99 };
    core.adopt(&Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, TASK, 7, 0);
    let fleet::Event::Adopt { grants, .. } = core.lifecycle.pop_adoption().unwrap() else {
        panic!("removed source history")
    };
    assert!(grants.is_empty(), "the usable source 1 cannot replace removed source 99");
}

#[test]
fn an_unclaimed_default_rechecks_usable_providers_with_its_first_effort() {
    let (mut core, limits) = ready(false);
    granted(&mut core, &limits, 2);
    account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: None });
    let batch = [new_row(&core, 2, tasks::Funder::Period { project: 1, period: 1 }, None)];
    core.resolve_llm(&limits, &batch, &[]).unwrap();
    assert_eq!(batch[0].llm, None);
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new(batch));
    assert_eq!(
        core.next_llm(core.tasks.task(2).unwrap()).unwrap().main,
        tasks::ModelEffort { model: 2, effort: Some(0), speed: None }
    );
    account(&mut core, &limits, accounts::Event::Limited { account: 2, reset: None });
    assert_eq!(core.chosen_policy(2).model.name.as_ref(), b"scripted");
}

fn terminal_after_zero_reset(account_terminal: bool) -> tasks::Tries {
    let (mut core, limits) = ready(false);
    account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: Some(Time::ZERO) });
    send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(FIRST), task: TASK });
    send_task(
        &mut core,
        &limits,
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            offered: jig_domain_tasks::Reasons::ALL,
            reasons: jig_domain_tasks::Reasons::FIRST,
            reply_to: ReplyTo::new(FIRST),
            task: TASK,
            attempt: 7,
            resumed: false,
            budget: 10,
            account: Some(0),
            writes: Box::new([]),
        },
    );
    let mut proof = RunProof::claimed(TASK, 7, 7, None, fleet::HostKind::Worker);
    proof.placement = Some(FIRST);
    proof.accounts = Box::new([authority::AccountBinding { provider: 1, account: 0, source: 1 }]);
    proof.account_failure = Some(1);
    proof.account_terminal = account_terminal;
    core.runs.seed_proof(TASK, proof);
    let _out = step_answer(
        &mut core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
        FencedAnswer {
            run: Token::new(TASK),
            attempt: Token::new(7),
            cumulative: 1,
            end: tasks::End::Failed(tasks::Class::Run),
            saved: None,
            invalid_saved: false,
            unusable_history: false,
            untooled: false,
            read: None,
            refused: Box::new([]),
        },
    );
    core.tasks.task(TASK).unwrap().tries()
}

#[test]
fn a_terminal_limit_with_a_zero_reset_spares_tries() {
    assert_eq!(terminal_after_zero_reset(true), tasks::Tries::NONE);
}

#[test]
fn a_recovered_notice_preserves_an_ordinary_failure() {
    assert_eq!(terminal_after_zero_reset(false).run, 1);
}

fn claim_account_run(core: &mut Core, env: &Env<Limits>, attempt: u64) {
    let mut out = Queue::uncapped();
    let child = Env { now: env.now, wall: env.wall, limits: env.limits.tasks };
    tasks::step(&mut core.tasks, &child, tasks::Event::Prepare { reply_to: ReplyTo::new(FIRST), task: TASK }, &mut out);
    tasks::step(
        &mut core.tasks,
        &child,
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            offered: tasks::Reasons::ALL,
            reasons: tasks::Reasons::FIRST,
            reply_to: ReplyTo::new(FIRST),
            task: TASK,
            attempt,
            resumed: false,
            budget: 10,
            account: Some(0),
            writes: Box::new([]),
        },
        &mut out,
    );
}

/// A shutdown uses its answering worker and the current restart window (executors.md, 6.1, 6.4).
#[test]
fn a_shutdown_answer_uses_its_worker_and_current_restart_window() {
    for (worker, window) in [(Some(1), Duration::from_secs(17)), (None, Duration::ZERO)] {
        let (mut core, mut limits) = ready(false);
        limits.fleet.restart_wait = window;
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        claim_account_run(&mut core, &env, 7);
        core.runs.seed_proof(TASK, RunProof::claimed(TASK, 7, 7, None, fleet::HostKind::Worker));
        drop(crate::routing::decide_work(
            &mut core,
            &env,
            Work::Answer {
                run: Token::new(TASK),
                attempt: Token::new(7),
                worker,
                terminal: terminal_fixture(fleet::Outcome::Stopped),
            },
        ));
        let end = &core.runs.proof(TASK).unwrap().terminal.as_ref().unwrap().end;
        assert_eq!(
            *end,
            if let Some(worker) = worker {
                tasks::End::Suspended(tasks::Suspended { worker: worker + 1, why: tasks::SuspendWhy::Stopped, window })
            } else {
                tasks::End::Recheck
            }
        );
    }
}

fn account_run_answer(attempt: u64) -> FencedAnswer {
    FencedAnswer {
        run: Token::new(TASK),
        attempt: Token::new(attempt),
        cumulative: 1,
        end: tasks::End::Failed(tasks::Class::Run),
        saved: None,
        invalid_saved: false,
        unusable_history: false,
        untooled: false,
        read: None,
        refused: Box::new([]),
    }
}

#[test]
fn a_usable_terminal_pauses_each_claim_without_spending_a_try() {
    let (mut core, mut limits) = ready(false);
    limits.tasks.retries.transient =
        tasks::Retry { retries: 3, base: Duration::from_secs(1), max: Duration::from_secs(30) };
    let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    claim_account_run(&mut core, &env, 7);
    for (attempt, minimum_ms, maximum_ms) in [(7, 500, 1000), (8, 1000, 2000), (9, 2000, 4000)] {
        let claimed = core.tasks.task(TASK).unwrap();
        assert_eq!(claimed.phase, tasks::Phase::Active(tasks::Active::Claimed { attempt }));
        assert_eq!(claimed.kept_account(), Some(0));
        assert_eq!(claimed.tries(), tasks::Tries::NONE);
        account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: Some(Time::ZERO) });
        assert!(core.accounts.source(1).unwrap().usable);
        let mut proof = RunProof::claimed(TASK, attempt, attempt, None, fleet::HostKind::Worker);
        proof.placement = Some(FIRST);
        proof.accounts = Box::new([authority::AccountBinding { provider: 1, account: 0, source: 1 }]);
        proof.account_failure = Some(1);
        proof.account_terminal = true;
        core.runs.seed_proof(TASK, proof);
        drop(step_answer(&mut core, &env, account_run_answer(attempt)));
        let row = core.tasks.task(TASK).unwrap();
        assert_ne!(
            row.phase,
            tasks::Phase::Active(tasks::Active::Due),
            "a usable terminal must pause, not return straight to due"
        );
        let tasks::Phase::Active(tasks::Active::BackingOff { until }) = row.phase else {
            panic!("a usable terminal backs off")
        };
        assert!(until > env.wall);
        let delay = until.as_nanos() - env.wall.as_nanos();
        assert!(
            (Duration::from_millis(minimum_ms).as_nanos()..=Duration::from_millis(maximum_ms).as_nanos())
                .contains(&delay)
        );
        assert_eq!(row.tries(), tasks::Tries::NONE);
        let Some(tasks::RetryNotice::Refused { count, reason: Some(reason) }) = &row.run().unwrap().retry_notice else {
            panic!("the retry notice names the account terminal")
        };
        assert_eq!(u64::from(*count), attempt - 6);
        assert_eq!(reason.as_ref(), b"account 0's source ended the run and is usable again");
        assert!(reason.len() <= skein_lib::usize_of(tasks::REASON_BYTES));
        let paused = row.phase.clone();
        core.preparation.remember_due(TASK, false);
        env.now = Time::from_nanos(until.as_nanos() - 1);
        env.wall = Wall::from_nanos(until.as_nanos() - 1);
        let out = fire(&mut core, &env, Timer::Tasks);
        for request in &out {
            if let Output::Host(HostWork::Assign { .. }) = request {
                panic!("no assignment before the pause ends")
            }
        }
        assert_eq!(core.tasks.task(TASK).unwrap().phase, paused);
        assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
        assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
        claim_account_run(&mut core, &env, attempt + 1);
        assert_eq!(core.tasks.task(TASK).unwrap().phase, paused, "no claim before the pause ends");
        env.now = Time::from_nanos(until.as_nanos() + 1);
        env.wall = Wall::from_nanos(until.as_nanos() + 1);
        drop(fire(&mut core, &env, Timer::Tasks));
        assert_eq!(core.tasks.task(TASK).unwrap().phase, tasks::Phase::Active(tasks::Active::Due));
        assert_eq!(core.take_due(core.decision.now(), core.decision.wall()).unwrap().task, TASK);
        assert_eq!(core.run_choice(TASK).unwrap().accounts[0].account, 0);
        claim_account_run(&mut core, &env, attempt + 1);
        assert_eq!(
            core.tasks.task(TASK).unwrap().phase,
            tasks::Phase::Active(tasks::Active::Claimed { attempt: attempt + 1 })
        );
        assert_eq!(core.tasks.task(TASK).unwrap().tries(), tasks::Tries::NONE);
    }
}

#[test]
fn an_unusable_terminal_rechecks_and_waits_for_its_account() {
    for reset in [Some(Time::ZERO.saturating_add(Duration::from_secs(3600))), None] {
        let (mut core, limits) = ready(false);
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        claim_account_run(&mut core, &env, 7);
        account(&mut core, &limits, accounts::Event::Limited { account: 1, reset });
        let source = core.accounts.source(1).unwrap();
        assert!(!source.usable);
        let mut proof = RunProof::claimed(TASK, 7, 7, None, fleet::HostKind::Worker);
        proof.placement = Some(FIRST);
        proof.accounts = Box::new([authority::AccountBinding { provider: 1, account: 0, source: 1 }]);
        proof.account_failure = Some(1);
        proof.account_terminal = true;
        core.runs.seed_proof(TASK, proof);
        drop(step_answer(&mut core, &env, account_run_answer(7)));
        assert_eq!(core.runs.proof(TASK).unwrap().terminal.as_ref().unwrap().end, tasks::End::Recheck);
        let row = core.tasks.task(TASK).unwrap();
        assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
        assert_eq!(row.tries(), tasks::Tries::NONE);
        assert_eq!(row.run().unwrap().refusals, 0);
        assert_eq!(row.run().unwrap().retry_notice, None);
        assert_eq!(
            core.run_choice(TASK),
            Err(RunWait::Account { account: Some(0), source: Some(1), why: accounts::WaitWhy::Source(source.state) })
        );
        core.preparation.remember_due(TASK, false);
        assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
        assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
    }
}

#[test]
fn a_retained_due_context_is_refreshed_before_preparation() {
    let (mut core, _) = ready(false);
    crate::routing::children::remember_due(&mut core, TASK, false);
    let current = core.take_due(core.decision.now(), core.decision.wall()).unwrap();
    assert_eq!(current.payer, tasks::Payer::Project(1));
    assert_eq!(current.numbers.budget, 100);
}

#[test]
fn a_held_tasks_due_context_leaves_the_queue() {
    let (mut core, limits) = ready(false);
    core.preparation.remember_due(TASK, false);
    drop(watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Tasks(tasks::Event::HoldTask { task: TASK, why: tasks::Hold::Uncertain { entry: 1 } }),
    ));
    assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
    assert!(core.preparation.due_tasks().is_empty());
}

#[test]
fn a_task_document_preserves_an_unknown_account_reset() {
    let (mut core, limits) = ready(false);
    account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: None });
    let row = core.tasks.task(TASK).unwrap();
    let document = task_from_row(&core, &limits, 1, row, Wall::EPOCH).unwrap();
    assert_eq!(
        document.run_wait,
        Some(TaskRunWait::Account {
            account: Some(0),
            source: Some(1),
            why: TaskWaitWhy::Source(TaskSourceState::Limited { until: None }),
        })
    );
}

#[test]
fn a_task_document_distinguishes_an_application_credential_wait() {
    let (mut core, limits) = ready(false);
    drop(core.preparation.keep_credentials(TASK, Box::new([7])));
    let document = task_from_row(&core, &limits, 1, core.tasks.task(TASK).unwrap(), Wall::EPOCH).unwrap();
    assert_eq!(document.run_wait, Some(TaskRunWait::Credential));
}

#[test]
fn a_progress_count_leaves_due_task_watches_unmarked() {
    let (mut core, mut limits) = ready(false);
    limits.fleet.engine_slots = 1;
    core.fleet = fixtures::connected_own_worker(&limits);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet };
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &env,
        fleet::Event::Start {
            placement: None,
            version: jig_domain_fleet::Version { charter: 1, revision: 1 },
            grants: Box::new([]),
            reply_to: ReplyTo::new(Token::new(1)),
            run: Token::new(2),
            attempt: Token::new(7),
            workstream: 1,
            kinds: fleet::Kinds::Engine,
            assignment: fleet::Assignment { turns: Token::new(0), answered: Token::new(0) },
        },
        &mut out,
    );
    fleet::resume(&mut core.fleet, &env, true, &mut out);
    fleet::step(
        &mut core.fleet,
        &env,
        fleet::Event::Observe {
            channel: fixtures::ENGINE,
            run: Token::new(2),
            attempt: Token::new(7),
            report: fleet::Report::Started,
        },
        &mut out,
    );
    let subject = core.watches.bind_subject(Subject::Task { task: TASK }).unwrap();
    core.flights.fly(flight::Flight::Watch {
        watcher: Token::new(99),
        binding: WatchBinding {
            party: 1,
            sign_in: 10,
            subject,
            window: window(),
            inbox_tasks: List::with_capacity(0),
            inbox_needs: List::with_capacity(0),
            goal_inputs: Map::uncapped(),
            work_origins: Map::uncapped(),
            parts: crate::reads::parts::retry::Wait::None,
        },
    });
    step(
        &mut core,
        &Env { now: Time::ZERO, wall: Wall::from_nanos(1), limits },
        CoreEvent::Fleet(fleet::Event::Observe {
            channel: fixtures::ENGINE,
            run: Token::new(2),
            attempt: Token::new(7),
            report: fleet::Report::Count { kind: CountKind::TextArrived, elapsed: Duration::ZERO, count: 1 },
        }),
    );
    assert!(core.watches.subject_marks().is_empty());
}

const OWNER: u64 = 1;
const OTHER_PERSON: u64 = 2;
const PERSONAL_SOURCE: u32 = 3;
pub(in crate::tests) fn login(name: &[u8], state: LoginState) -> Login {
    Login { name: SourceName::new(name).unwrap(), state, email: None }
}
pub(in crate::tests) fn inventory(core: &mut Core, limits: &Limits, channel: Token, logins: Box<[Login]>) {
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
        fleet::Event::Logins { channel, logins },
        &mut out,
    );
}
pub(in crate::tests) fn placement_fleet(core: &Core, limits: &Limits) -> fleet::Domain {
    let mut config = config(41);
    config.settings.models = core.settings.configured().models.clone();
    config.defaults.charters[0].hosts = core.charter(1).unwrap().hosts;
    config.defaults.charters[0].policy = core.charter(1).unwrap().policy.clone();
    config.defaults.charters[0].policy.alternatives = core.settings.configured().models[1..].into();
    let mut fleet =
        fixtures::restored_fleet_for(limits, fleet_needs::configured(&config, limits), core.config.own_worker());
    fleet.configure_workers(crate::limits::problems(&config.defaults.workers, limits).unwrap());
    fleet
}
pub(in crate::tests) fn placement_fixture(
    main_holder: accounts::Holder,
    login_holder: accounts::Holder,
    personal_first: bool,
) -> (Core, Limits) {
    placement_with_accounts(main_holder, login_holder, personal_first, Vec::new())
}
fn placement_with_accounts(
    main_holder: accounts::Holder,
    login_holder: accounts::Holder,
    personal_first: bool,
    extra: Vec<accounts::Stored>,
) -> (Core, Limits) {
    placement_on(ready(false), main_holder, login_holder, personal_first, extra)
}

pub(super) fn placement_with_worker_and_planner(
    main_holder: accounts::Holder,
    login_holder: accounts::Holder,
    personal_first: bool,
    own_worker: Option<u32>,
    planner: Option<u16>,
) -> (Core, Limits) {
    placement_on(ready_configured(false, own_worker, planner), main_holder, login_holder, personal_first, Vec::new())
}

fn placement_on(
    (mut core, limits): (Core, Limits),
    main_holder: accounts::Holder,
    login_holder: accounts::Holder,
    personal_first: bool,
    extra: Vec<accounts::Stored>,
) -> (Core, Limits) {
    core.settings.current_mut().test_charter_mut(1).policy.alternatives = Box::new([]);
    if personal_first {
        core.settings.configured_mut().models[0].program = Some(b"claude_code".as_slice().into());
        core.settings.current_mut().test_charter_mut(1).policy.model.program = Some(b"claude_code".as_slice().into());
    }
    core.accounts = accounts::Domain::new(&limits.accounts, core.settings.configured().llm_providers.clone());
    let program_account = if main_holder == login_holder { 0 } else { 2 };
    let mut records = vec![
        accounts::Stored::Account {
            list: None,
            number: 0,
            provider: 1,
            holder: main_holder,
            place: 0,
            uses: Some(Box::new([Use::Project(1)])),
            subject: Box::new([]),
            display: Box::new([]),
        },
        accounts::Stored::Source {
            account: 0,
            number: 1,
            place: u32::from(personal_first),
            kind: accounts::Kind::Key,
            name: Box::new([]),
            held: None,
        },
        accounts::Stored::Source {
            account: program_account,
            number: PERSONAL_SOURCE,
            place: u32::from(!personal_first),
            kind: accounts::Kind::Program,
            name: b"personal".as_slice().into(),
            held: None,
        },
        accounts::Stored::Issued {
            number: PERSONAL_SOURCE,
            holder: login_holder,
            name: b"personal".as_slice().into(),
            signed_out: false,
        },
    ];
    if program_account != 0 {
        records.insert(
            1,
            accounts::Stored::Account {
                list: None,
                number: program_account,
                provider: 2,
                holder: login_holder,
                place: 0,
                uses: None,
                subject: Box::new([]),
                display: Box::new([]),
            },
        );
    }
    records.extend(extra);
    for record in records {
        account(&mut core, &limits, accounts::Event::Restore { record });
    }
    account(&mut core, &limits, accounts::Event::Want);
    granted(&mut core, &limits, 1);
    core.people = people::Domain::new(&limits.people, Box::new([]), u16::MAX, Box::new([]));
    core.people.start_restore(Wall::EPOCH);
    let mut out = Queue::uncapped();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people };
    for person in [OWNER, OTHER_PERSON] {
        people::step(
            &mut core.people,
            &env,
            people::Event::Restore {
                record: people::Stored::Person {
                    number: person,
                    identity: people::Identity {
                        key: people::IdentityKey { provider: 0, subject: person.to_be_bytes().into() },
                        login: b"person".as_slice().into(),
                        name: b"Person".as_slice().into(),
                    },
                },
            },
            &mut out,
        );
    }
    people::step(
        &mut core.people,
        &env,
        people::Event::Restore {
            record: people::Stored::Roles {
                project: 1,
                holdings: Box::new([people::Holding { person: OWNER, role: people::Role::Owner }]),
            },
        },
        &mut out,
    );
    finish_people(&mut core.people, &env);
    core.fleet = placement_fleet(&core, &limits);
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
        fleet::Event::Sources { sources: Box::new([SourceName::new(b"personal").unwrap()]) },
        &mut out,
    );
    host_with_logins(
        &mut core,
        &limits,
        FIRST,
        &[b"scripted", b"other"],
        Box::new([login(b"personal", LoginState::Usable)]),
    );
    host_with_logins(
        &mut core,
        &limits,
        SECOND,
        &[b"scripted"],
        Box::new([login(b"personal", LoginState::NotSignedIn)]),
    );
    (core, limits)
}
#[test]
fn another_person_s_kept_login_keeps_a_run_off_its_host() {
    let (mut core, limits) =
        placement_fixture(accounts::Holder::Deployment, accounts::Holder::Party(OTHER_PERSON), false);
    for state in [
        LoginState::Usable,
        LoginState::SignedInOtherwise(LoginMethod::new(b"api-key").unwrap()),
        LoginState::Failed { reason: SourceFailure::Exited, detail: Box::new([]) },
        LoginState::Failed { reason: SourceFailure::Deadline, detail: Box::new([]) },
    ] {
        inventory(&mut core, &limits, FIRST, Box::new([login(b"personal", state)]));
        assert_eq!(core.run_choice(TASK).unwrap().placement.channel, SECOND);
    }
}
#[test]
fn a_person_s_own_run_takes_the_host_keeping_their_logins() {
    let (core, _) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), false);
    assert_eq!(core.run_choice(TASK).unwrap().placement.channel, FIRST);
}
#[test]
fn a_program_source_is_chosen_only_where_its_login_is_usable() {
    let (core, _) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    let choice = core.run_choice(TASK).unwrap();
    assert_eq!((choice.placement.channel, choice.accounts[0].source), (FIRST, PERSONAL_SOURCE));
}
#[test]
fn an_unusable_program_login_does_not_fall_back_to_a_key() {
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    inventory(&mut core, &limits, FIRST, Box::new([login(b"personal", LoginState::NotSignedIn)]));
    assert_eq!(
        core.run_choice(TASK),
        Err(RunWait::Account { account: Some(0), source: Some(PERSONAL_SOURCE), why: accounts::WaitWhy::Host })
    );
}
#[test]
fn a_deployment_held_login_restricts_no_run() {
    let (core, _) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Deployment, false);
    assert_eq!(core.run_choice(TASK).unwrap().placement.channel, FIRST);
}
#[test]
fn a_direct_run_takes_a_worker_without_kept_logins() {
    let (mut core, limits) =
        placement_fixture(accounts::Holder::Deployment, accounts::Holder::Party(OTHER_PERSON), false);
    inventory(&mut core, &limits, FIRST, Box::new([login(b"personal", LoginState::NotSignedIn)]));
    assert_eq!(core.run_choice(TASK).unwrap().placement.channel, FIRST);
}
#[test]
fn an_unnamed_kept_login_closes_a_host() {
    let (mut core, limits) = placement_fixture(accounts::Holder::Deployment, accounts::Holder::Party(OWNER), false);
    core.accounts = accounts::Domain::new(&limits.accounts, core.settings.configured().llm_providers.clone());
    restore_key_account(&mut core, &limits, 0, 1, 1);
    account(&mut core, &limits, accounts::Event::Want);
    granted(&mut core, &limits, 1);
    assert_eq!(core.run_choice(TASK).unwrap().placement.channel, SECOND);
}
#[test]
fn one_person_s_deployment_places_every_run_on_their_host() {
    let (mut core, _) = placement_fixture(accounts::Holder::Deployment, accounts::Holder::Party(OTHER_PERSON), false);
    core.people = tests::core().0.people;
    assert_eq!(core.run_choice(TASK).unwrap().placement.channel, FIRST);
}
#[test]
fn two_people_s_kept_logins_close_a_host() {
    let (mut core, limits) = placement_with_accounts(
        accounts::Holder::Party(OWNER),
        accounts::Holder::Party(OWNER),
        false,
        vec![accounts::Stored::Issued {
            number: 4,
            holder: accounts::Holder::Party(OTHER_PERSON),
            name: b"other".as_slice().into(),
            signed_out: false,
        }],
    );
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
        fleet::Event::Sources {
            sources: Box::new([SourceName::new(b"personal").unwrap(), SourceName::new(b"other").unwrap()]),
        },
        &mut out,
    );
    inventory(
        &mut core,
        &limits,
        FIRST,
        Box::new([login(b"personal", LoginState::Usable), login(b"other", LoginState::Usable)]),
    );
    inventory(
        &mut core,
        &limits,
        SECOND,
        Box::new([login(b"personal", LoginState::NotSignedIn), login(b"other", LoginState::NotSignedIn)]),
    );
    assert_eq!(core.run_choice(TASK).unwrap().placement.channel, SECOND);
}
#[test]
fn the_engine_never_takes_a_program_source() {
    let (mut core, mut limits) = placement_with_worker_and_planner(
        accounts::Holder::Party(OWNER),
        accounts::Holder::Party(OWNER),
        true,
        Some(fixtures::OWN_POSITION + 1),
        None,
    );
    core.settings.current_mut().test_charter_mut(1).hosts = fleet::Kinds::Engine;
    limits.fleet.engine_slots = 1;
    core.fleet = placement_fleet(&core, &limits);
    host(&mut core, &limits, fixtures::ENGINE, &[b"scripted"]);
    assert_eq!(
        core.run_choice(TASK),
        Err(RunWait::Account { account: Some(0), source: Some(PERSONAL_SOURCE), why: accounts::WaitWhy::Host })
    );
}

#[test]
fn a_retained_provider_binds_an_account_the_rule_allows() {
    let mut extra = Vec::new();
    for (number, source, holder) in [(2, 7, accounts::Holder::Deployment), (5, 6, accounts::Holder::Party(OWNER))] {
        extra.push(accounts::Stored::Account {
            list: None,
            number,
            provider: 2,
            holder,
            place: number,
            uses: Some(Box::new([Use::Project(1)])),
            subject: Box::new([]),
            display: Box::new([]),
        });
        extra.push(accounts::Stored::Source {
            account: number,
            number: source,
            place: 0,
            kind: accounts::Kind::Key,
            name: Box::new([]),
            held: None,
        });
    }
    let (mut core, limits) =
        placement_with_accounts(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), false, extra);
    core.settings.current_mut().test_charter_mut(1).policy.alternatives =
        Box::new([core.settings.configured().models[2].clone()]);
    granted(&mut core, &limits, 7);
    granted(&mut core, &limits, 6);
    let choice = core.run_choice(TASK).unwrap();
    assert_eq!(
        choice.accounts.as_ref(),
        [
            authority::AccountBinding { provider: 1, account: 0, source: 1 },
            authority::AccountBinding { provider: 2, account: 5, source: 6 }
        ]
    );
}

#[test]
fn a_login_kept_after_the_check_fails_the_assignment_recheck() {
    let (mut core, limits) =
        placement_fixture(accounts::Holder::Deployment, accounts::Holder::Party(OTHER_PERSON), false);
    inventory(&mut core, &limits, FIRST, Box::new([login(b"personal", LoginState::NotSignedIn)]));
    let choice = core.run_choice(TASK).unwrap();
    let mut proof = RunProof::claimed(TASK, 7, 7, None, choice.placement.kind);
    proof.placement = Some(choice.placement.channel);
    proof.accounts = choice.accounts;
    core.runs.seed_proof(TASK, proof);
    inventory(&mut core, &limits, FIRST, Box::new([login(b"personal", LoginState::Usable)]));
    assert!(!core.claim_bindings_usable(TASK, 7));
}

#[test]
fn a_declared_model_s_account_takes_no_program_source() {
    let (mut core, limits) = placement_with_accounts(
        accounts::Holder::Party(OWNER),
        accounts::Holder::Party(OWNER),
        false,
        vec![
            accounts::Stored::Account {
                list: None,
                number: 5,
                provider: 2,
                holder: accounts::Holder::Party(OWNER),
                place: 1,
                uses: None,
                subject: Box::new([]),
                display: Box::new([]),
            },
            accounts::Stored::Source {
                account: 5,
                number: 6,
                place: 0,
                kind: accounts::Kind::Program,
                name: b"other-program".as_slice().into(),
                held: None,
            },
            accounts::Stored::Issued {
                number: 6,
                holder: accounts::Holder::Party(OWNER),
                name: b"other-program".as_slice().into(),
                signed_out: false,
            },
        ],
    );
    core.settings.configured_mut().models[2].program = Some(b"claude_code".as_slice().into());
    core.settings.current_mut().test_charter_mut(1).policy.alternatives =
        Box::new([core.settings.configured().models[2].clone()]);
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
        fleet::Event::Sources {
            sources: Box::new([SourceName::new(b"personal").unwrap(), SourceName::new(b"other-program").unwrap()]),
        },
        &mut out,
    );
    inventory(
        &mut core,
        &limits,
        FIRST,
        Box::new([login(b"personal", LoginState::Usable), login(b"other-program", LoginState::Usable)]),
    );
    let choice = core.run_choice(TASK).expect("credential main runs");
    assert_eq!(choice.accounts.as_ref(), &[authority::AccountBinding { provider: 1, account: 0, source: 1 }]);
    assert!(choice.policy.alternatives.is_empty());
}

#[test]
fn a_declared_model_with_mains_program_shares_mains_account() {
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    core.settings.configured_mut().models[1].program = core.settings.configured().models[0].program.clone();
    core.settings.current_mut().test_charter_mut(1).policy.alternatives =
        Box::new([core.settings.configured().models[1].clone()]);
    core.fleet = placement_fleet(&core, &limits);
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
        fleet::Event::Sources { sources: Box::new([SourceName::new(b"personal").unwrap()]) },
        &mut out,
    );
    host_with_logins(
        &mut core,
        &limits,
        FIRST,
        &[b"scripted", b"same"],
        Box::new([login(b"personal", LoginState::Usable)]),
    );
    let choice = core.run_choice(TASK).expect("program models run together");
    assert_eq!(choice.placement.channel, FIRST);
    assert_eq!(
        choice.accounts.as_ref(),
        &[authority::AccountBinding { provider: 1, account: 0, source: PERSONAL_SOURCE }]
    );
    assert_eq!(choice.policy.alternatives.as_ref(), core::slice::from_ref(&core.settings.configured().models[1]));
}

fn fleet_event(core: &mut Core, limits: &Limits, wall: Wall, event: fleet::Event) {
    let mut out = Queue::uncapped();
    fleet::step(&mut core.fleet, &Env { now: Time::ZERO, wall, limits: limits.fleet }, event, &mut out);
}
fn document_wait(core: &Core, limits: &Limits) -> Option<TaskRunWait> {
    task_from_row(core, limits, 1, core.tasks.task(TASK).unwrap(), Wall::EPOCH).unwrap().run_wait
}

#[test]
fn due_and_preparing_documents_refine_only_the_host_wait_from_an_actual_refused_hello() {
    for kind in [fleet::HostKind::Engine, fleet::HostKind::Worker] {
        let (mut core, mut limits) = ready(false);
        limits.fleet.history = 0;
        limits.fleet.engine_slots = 1;
        core.settings.current_mut().test_charter_mut(1).hosts = fleet::Kinds::Both;
        let mut configuration = config(41);
        configuration.defaults.charters[0].hosts = fleet::Kinds::Both;
        let needs = fleet_needs::configured(&configuration, &limits);
        let own_worker = Some(fixtures::OWN_POSITION + 1);
        core.fleet = fixtures::restored_fleet_for(&limits, needs.clone(), own_worker);
        core.fleet.configure_workers(crate::limits::problems(&configuration.defaults.workers, &limits).unwrap());
        assert_eq!(document_wait(&core, &limits), Some(TaskRunWait::Host));
        let (worker, channel) = match kind {
            fleet::HostKind::Engine => (fixtures::OWN_POSITION, fixtures::ENGINE),
            fleet::HostKind::Worker => (0, FIRST),
        };
        let at = Wall::from_nanos(1234);
        let mut bounds = fixtures::bounds();
        bounds.turns = 0;
        fleet_event(
            &mut core,
            &limits,
            at,
            fleet::Event::Hello {
                channel,
                worker,
                hello: Hello {
                    fresh: false,
                    application: Box::new([]),
                    reads_usage: true,
                    models: false,
                    jobs: Box::default(),
                    bounds,
                    stop_bound: Duration::ZERO,
                    slots: 1,
                    workstreams: Box::new([]),
                    hosting: Box::new([]),
                },
            },
        );
        let expected = Some(TaskRunWait::Refused(TaskWaitRefused::Hello {
            kind,
            at,
            why: fleet::HelloRefusal::Agent { why: fleet::AgentShortfall::Turns { charter: 1 } },
            figures: Some(fleet::Figures { required: 8, offered: 0 }),
        }));
        assert_eq!(document_wait(&core, &limits), expected);
        assert!(core.fleet.hello_refusals().is_empty());
        core.settings.current_mut().test_charter_mut(1).hosts = match kind {
            fleet::HostKind::Engine => fleet::Kinds::Workers,
            fleet::HostKind::Worker => fleet::Kinds::Engine,
        };
        assert_eq!(document_wait(&core, &limits), Some(TaskRunWait::Host), "another kind cannot explain this task");
        core.settings.current_mut().test_charter_mut(1).hosts = fleet::Kinds::Both;
        send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(FIRST), task: TASK });
        assert_eq!(core.tasks.task(TASK).unwrap().phase, tasks::Phase::Active(tasks::Active::Preparing));
        assert_eq!(document_wait(&core, &limits), expected);
        send_task(&mut core, &limits, tasks::Event::HoldTask { task: TASK, why: tasks::Hold::Uncertain { entry: 1 } });
        assert_eq!(document_wait(&core, &limits), None);
        // A new fleet has no durable refusal; observing it again reconstructs the explanation.
        core.fleet = fixtures::restored_fleet_for(&limits, needs, own_worker);
        core.fleet.configure_workers(crate::limits::problems(&configuration.defaults.workers, &limits).unwrap());
        let mut row = core.tasks.task(TASK).unwrap().clone();
        row.phase = tasks::Phase::Active(tasks::Active::Due);
        assert_eq!(task_from_row(&core, &limits, 1, &row, Wall::EPOCH).unwrap().run_wait, Some(TaskRunWait::Host));
        fleet_event(
            &mut core,
            &limits,
            at,
            fleet::Event::Hello {
                channel,
                worker,
                hello: Hello {
                    fresh: false,
                    application: Box::new([]),
                    reads_usage: true,
                    models: false,
                    jobs: Box::default(),
                    bounds: Bounds { turns: 0, ..fixtures::bounds() },
                    stop_bound: Duration::ZERO,
                    slots: 1,
                    workstreams: Box::new([]),
                    hosting: Box::new([]),
                },
            },
        );
        assert_eq!(task_from_row(&core, &limits, 1, &row, Wall::EPOCH).unwrap().run_wait, expected);
    }
}

#[test]
fn a_due_tasks_bounds_wait_tracks_its_charters_growth_and_recovery() {
    // The charter-growth regression: 100,000 turns against an 800-turn worker.
    const GROWN_TURNS: u32 = 100_000;
    const WORKER_TURNS: u32 = 800;
    let (mut core, limits) = ready(false);
    core.fleet = placement_fleet(&core, &limits);
    fleet_event(
        &mut core,
        &limits,
        Wall::EPOCH,
        fleet::Event::Hello {
            channel: FIRST,
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: Bounds { turns: WORKER_TURNS, ..fixtures::bounds() },
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    );
    let before = document_wait(&core, &limits);
    let mut needs = fleet_needs::configured(&config(41), &limits);
    let original = needs.clone();
    needs.charters[0].turns = GROWN_TURNS;
    fleet_event(&mut core, &limits, Wall::EPOCH, fleet::Event::Needs(needs));
    assert_eq!(
        document_wait(&core, &limits),
        Some(TaskRunWait::Refused(TaskWaitRefused::Bounds {
            kind: fleet::HostKind::Worker,
            why: Some(fleet::AgentShortfall::Turns { charter: 1 }),
            figures: Some(fleet::Figures { required: 100_000, offered: 800 }),
        }))
    );
    fleet_event(&mut core, &limits, Wall::EPOCH, fleet::Event::Needs(original));
    assert_eq!(document_wait(&core, &limits), before);
}

fn fault_place(core: &mut Core, limits: &Limits, source: &[u8]) {
    fleet_event(
        core,
        limits,
        Wall::EPOCH,
        fleet::Event::Untooled { run: Token::new(TASK), channel: FIRST, source: SourceName::new(source).unwrap() },
    );
}

#[test]
fn a_tasks_documents_name_its_untooled_source_and_worker() {
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    assert_eq!(document_wait(&core, &limits), None);
    fault_place(&mut core, &limits, b"personal");
    let expected = Some(TaskRunWait::Account {
        account: Some(0),
        source: Some(PERSONAL_SOURCE),
        why: TaskWaitWhy::Untooled { worker: 1 },
    });
    for preparing in [false, true] {
        if preparing {
            send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(FIRST), task: TASK });
        }
        let row = core.tasks.task(TASK).unwrap();
        assert_eq!(run_wait(&core, row), expected);
        assert_eq!(document_wait(&core, &limits), expected);
    }
    fleet_event(
        &mut core,
        &limits,
        Wall::EPOCH,
        fleet::Event::Check { channel: FIRST, name: SourceName::new(b"personal").unwrap() },
    );
    assert_eq!(core.run_choice(TASK).unwrap().placement.channel, FIRST);
    assert_eq!(document_wait(&core, &limits), None);
}

#[test]
fn an_untooled_place_explains_a_host_wait_while_another_worker_is_busy() {
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    inventory(&mut core, &limits, SECOND, Box::new([login(b"personal", LoginState::Usable)]));
    fleet_event(
        &mut core,
        &limits,
        Wall::EPOCH,
        fleet::Event::Start {
            placement: Some(fleet::PlacementConstraint { channel: SECOND, kind: fleet::HostKind::Worker }),
            version: fleet::Version { charter: 1, revision: 1 },
            grants: Box::new([]),
            reply_to: ReplyTo::new(Token::new(99)),
            run: Token::new(99),
            attempt: Token::new(99),
            workstream: 1,
            kinds: fleet::Kinds::Workers,
            assignment: fleet::Assignment { turns: Token::new(99), answered: Token::new(99) },
        },
    );
    let mut out = Queue::uncapped();
    fleet::resume(&mut core.fleet, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet }, true, &mut out);
    assert!(out.iter().any(|request| {
        if let fleet::Request::Assign { channel, .. } = request { *channel == SECOND } else { false }
    }));
    fault_place(&mut core, &limits, b"personal");
    assert_eq!(core.run_choice(TASK), Err(RunWait::Host));
    assert_eq!(
        document_wait(&core, &limits),
        Some(TaskRunWait::Account {
            account: Some(0),
            source: Some(PERSONAL_SOURCE),
            why: TaskWaitWhy::Untooled { worker: 1 },
        })
    );
}

#[test]
fn an_untooled_fault_keeps_bounds_and_account_refusals_first() {
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    core.fleet = placement_fleet(&core, &limits);
    fleet_event(
        &mut core,
        &limits,
        Wall::EPOCH,
        fleet::Event::Hello {
            worker: 0,
            channel: FIRST,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds: Bounds { turns: 800, ..fixtures::bounds() },
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    );
    fault_place(&mut core, &limits, b"personal");
    let mut needs = fleet_needs::configured(&config(41), &limits);
    needs.charters[0].turns = 100_000;
    fleet_event(&mut core, &limits, Wall::EPOCH, fleet::Event::Needs(needs));
    assert_eq!(
        document_wait(&core, &limits),
        Some(TaskRunWait::Refused(TaskWaitRefused::Bounds {
            kind: fleet::HostKind::Worker,
            why: Some(fleet::AgentShortfall::Turns { charter: 1 }),
            figures: Some(fleet::Figures { required: 100_000, offered: 800 }),
        }))
    );
    for (event, source, expected) in [
        (
            accounts::Event::Limited { account: PERSONAL_SOURCE, reset: None },
            PERSONAL_SOURCE,
            TaskSourceState::Limited { until: None },
        ),
        (
            accounts::Event::Refused { account: PERSONAL_SOURCE, code: Box::new([]), reason: Box::new([]) },
            PERSONAL_SOURCE,
            TaskSourceState::Refused,
        ),
        (
            accounts::Event::Component(accounts::FromComponent::Failed {
                account: 1,
                failure: accounts::Failure::SignInAgain,
            }),
            1,
            TaskSourceState::NeedsSignIn,
        ),
    ] {
        let (mut core, limits) = placement_fixture(
            accounts::Holder::Party(OWNER),
            accounts::Holder::Party(OWNER),
            source == PERSONAL_SOURCE,
        );
        fault_place(&mut core, &limits, b"personal");
        account(&mut core, &limits, event);
        assert_eq!(
            document_wait(&core, &limits),
            Some(TaskRunWait::Account { account: Some(0), source: Some(source), why: TaskWaitWhy::Source(expected) })
        );
    }
}

#[test]
fn an_accounts_host_wait_is_not_explained_by_another_or_unresolved_source() {
    let (mut core, limits) = placement_with_accounts(
        accounts::Holder::Party(OWNER),
        accounts::Holder::Party(OWNER),
        true,
        vec![
            accounts::Stored::Source {
                account: 0,
                number: 4,
                place: 2,
                kind: accounts::Kind::Program,
                name: b"other".as_slice().into(),
                held: None,
            },
            accounts::Stored::Issued {
                number: 4,
                holder: accounts::Holder::Party(OWNER),
                name: b"other".as_slice().into(),
                signed_out: false,
            },
            accounts::Stored::Issued {
                number: 5,
                holder: accounts::Holder::Party(OWNER),
                name: b"retired".as_slice().into(),
                signed_out: false,
            },
        ],
    );
    inventory(&mut core, &limits, FIRST, Box::new([login(b"personal", LoginState::NotSignedIn)]));
    let expected =
        Some(TaskRunWait::Account { account: Some(0), source: Some(PERSONAL_SOURCE), why: TaskWaitWhy::Host });
    assert_eq!(document_wait(&core, &limits), expected, "no fault");
    fault_place(&mut core, &limits, b"other");
    assert_eq!(
        core.run_choice(TASK),
        Err(RunWait::Account { account: Some(0), source: Some(PERSONAL_SOURCE), why: accounts::WaitWhy::Host })
    );
    assert_eq!(document_wait(&core, &limits), expected, "a different live source");
    for name in [b"retired".as_slice(), b"unknown".as_slice()] {
        fault_place(&mut core, &limits, name);
        assert_eq!(document_wait(&core, &limits), expected, "an unresolved source");
    }
    fault_place(&mut core, &limits, b"personal");
    assert_eq!(
        document_wait(&core, &limits),
        Some(TaskRunWait::Account {
            account: Some(0),
            source: Some(PERSONAL_SOURCE),
            why: TaskWaitWhy::Untooled { worker: 1 },
        })
    );
}

#[test]
fn a_standing_refusal_does_not_replace_account_or_credential_waits_or_placed_work() {
    let (mut core, limits) = ready(false);
    let at = Wall::from_nanos(1234);
    fleet_event(
        &mut core,
        &limits,
        at,
        fleet::Event::Hello {
            channel: Token::new(99),
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: Bounds { turns: 0, ..fixtures::bounds() },
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    );
    assert_eq!(document_wait(&core, &limits), None, "an admitted compatible path remains usable");
    drop(core.preparation.keep_credentials(TASK, Box::new([7])));
    assert_eq!(document_wait(&core, &limits), Some(TaskRunWait::Credential));
    account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: None });
    assert_eq!(
        document_wait(&core, &limits),
        Some(TaskRunWait::Account {
            account: Some(0),
            source: Some(1),
            why: TaskWaitWhy::Source(TaskSourceState::Limited { until: None }),
        })
    );
    let mut row = core.tasks.task(TASK).unwrap().clone();
    for phase in [tasks::Active::Claimed { attempt: 1 }, tasks::Active::Running { attempt: 1 }, tasks::Active::Idle] {
        row.phase = tasks::Phase::Active(phase);
        assert_eq!(task_from_row(&core, &limits, 1, &row, Wall::EPOCH).unwrap().run_wait, None);
    }
    row.phase = tasks::Phase::Active(tasks::Active::Due);
    for executor in
        [tasks::Executor::Procedure { connector: 1, code: 1 }, tasks::Executor::Person(tasks::PersonAddress::Person(1))]
    {
        row.part = tasks::ExecutorPart::new(executor);
        // A due person task always carries its wait; its document reads the row itself.
        if let Some(part) = row.person_mut() {
            part.person_wait = Some(tasks::PersonWait {
                since: Wall::EPOCH,
                stall: Duration::from_secs(1),
                deadline: Wall::from_nanos(1_000_000_000),
                notice: None,
                offer: None,
            });
        }
        assert_eq!(task_from_row(&core, &limits, 1, &row, Wall::EPOCH).unwrap().run_wait, None);
    }
}

const OPEN_TASK: u64 = 2;
const OPEN_ATTEMPT: u64 = 7;
fn open(core: &mut Core, limits: &Limits) {
    make_task_ended_by(core, limits, OPEN_TASK, tasks::EndedBy::Requester);
}

fn claim_open(core: &mut Core, limits: &Limits, attempt: u64) {
    open(core, limits);
    claim_existing_open(core, limits, attempt);
}

fn claim_existing_open(core: &mut Core, limits: &Limits, attempt: u64) {
    send_task(core, limits, tasks::Event::Prepare { reply_to: ReplyTo::new(FIRST), task: OPEN_TASK });
    send_task(
        core,
        limits,
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            offered: jig_domain_tasks::Reasons::ALL,
            reasons: jig_domain_tasks::Reasons::FIRST,
            reply_to: ReplyTo::new(FIRST),
            task: OPEN_TASK,
            attempt,
            resumed: false,
            budget: 10,
            account: Some(0),
            writes: Box::new([]),
        },
    );
    let mut proof = RunProof::claimed(OPEN_TASK, attempt, attempt, None, fleet::HostKind::Worker);
    proof.placement = Some(FIRST);
    proof.accounts = Box::new([authority::AccountBinding { provider: 1, account: 0, source: PERSONAL_SOURCE }]);
    core.runs.seed_proof(OPEN_TASK, proof);
}

fn crossed_claim() -> (Core, Env<Limits>) {
    let (mut core, limits) = ready(false);
    claim_open(&mut core, &limits, OPEN_ATTEMPT);
    core.runs.proof_mut(OPEN_TASK).unwrap().crossed = true;
    (core, Env { now: Time::ZERO, wall: Wall::EPOCH, limits })
}

fn crossed_callback(worked: bool) -> (u32, u32, tasks::End) {
    let (mut core, mut env) = crossed_claim();
    core.adopt(&env, OPEN_TASK, OPEN_ATTEMPT, 0);
    let fleet::Event::Cross { reply_to, run, attempt, .. } = core.lifecycle.pop_adoption().unwrap() else {
        panic!("crossed claim")
    };
    // Exercise the parent's handling of either fleet terminal while its
    // restored proof is still unworked and no worker has reported it.
    drop(step(&mut core, &env, CoreEvent::Fleet(fleet::Event::Cross { worker: None, reply_to, run, attempt, worked })));
    env.now = env.now.saturating_add(env.limits.fleet.grace);
    env.wall = Wall::from_nanos(env.limits.fleet.grace.as_nanos());
    drop(fire(&mut core, &env, Timer::Fleet));
    let task = core.tasks.task(OPEN_TASK).unwrap();
    let proof = core.runs.proof(OPEN_TASK).unwrap();
    (task.tries().lost, task.run().unwrap().refusals, proof.terminal.as_ref().unwrap().end.clone())
}

#[test]
fn a_crossed_claims_lost_callback_is_lost_even_unworked_and_unreported() {
    assert_eq!(crossed_callback(true), (1, 0, tasks::End::Failed(tasks::Class::Lost)));
}

#[test]
fn a_crossed_claims_not_started_callback_is_refused() {
    assert_eq!(crossed_callback(false), (0, 1, tasks::End::Refused));
}

#[test]
fn a_crossed_claim_passes_its_committed_turns_or_calls_to_the_fleet() {
    let key = CallKey { task: OPEN_TASK, attempt: OPEN_ATTEMPT, completion: 1, position: 0 };
    let earlier = CallKey { attempt: OPEN_ATTEMPT - 1, ..key };
    for (kept, call, expected) in [(0, None, false), (1, None, true), (0, Some(key), true), (0, Some(earlier), false)] {
        let (mut core, env) = crossed_claim();
        if let Some(call) = call {
            core.calls.seed_decision(call, CallPart::Controlled);
        }
        core.adopt(&env, OPEN_TASK, OPEN_ATTEMPT, kept);
        let fleet::Event::Cross { worked, .. } = core.lifecycle.pop_adoption().unwrap() else {
            panic!("crossed claim")
        };
        assert_eq!(worked, expected);
    }
}

fn invalid_start_answer(attempt: u64, refused: &[u64]) -> FencedAnswer {
    FencedAnswer {
        run: Token::new(OPEN_TASK),
        attempt: Token::new(attempt),
        cumulative: 0,
        end: tasks::End::Failed(tasks::Class::Invalid),
        saved: None,
        invalid_saved: false,
        unusable_history: false,
        untooled: false,
        read: None,
        refused: refused.into(),
    }
}

#[test]
fn unusable_history_keeps_its_transient_class_while_an_account_waits() {
    let (mut core, limits) = ready(false);
    claim_open(&mut core, &limits, OPEN_ATTEMPT);
    core.runs.proof_mut(OPEN_TASK).expect("claimed proof").account_terminal = true;
    let mut answer = invalid_start_answer(OPEN_ATTEMPT, &[]);
    let FencedAnswer { end, unusable_history, .. } = &mut answer;
    *end = tasks::End::Failed(tasks::Class::Transient);
    *unusable_history = true;
    let _out = step_answer(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, answer);
    assert_eq!(
        core.runs.proof(OPEN_TASK).expect("answered proof").terminal.as_ref().expect("terminal").end,
        tasks::End::Failed(tasks::Class::Transient)
    );
    assert_eq!(core.tasks.task(OPEN_TASK).expect("retrying task").tries().transient, 1);
}

#[test]
fn a_finite_conversations_finish_keeps_spend_and_saved_work_without_a_result() {
    let (mut core, limits) = ready(false);
    make_task_ended_by(&mut core, &limits, OPEN_TASK, tasks::EndedBy::Result);
    claim_existing_open(&mut core, &limits, OPEN_ATTEMPT);
    let saved: Box<[tasks::SavedResource]> =
        Box::new([tasks::SavedResource { connector: 1, path: Box::new([b"kept-work".as_slice().into()]) }]);
    let mut answer = invalid_start_answer(OPEN_ATTEMPT, &[]);
    answer.end = tasks::End::Finished {
        result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Ready".as_slice().into() },
        cancel_delegates: false,
    };
    answer.cumulative = 3;
    answer.saved = Some(saved.clone());
    let out = step_answer(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, answer);
    let task = core.tasks.task(OPEN_TASK).expect("conversation stays live");
    assert_eq!(task.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(task.numbers.spent, 3);
    assert_eq!(task.tries(), tasks::Tries::NONE);
    assert_eq!(task.run().unwrap().saved, saved);
    assert!(task.parked_result().is_none());
    assert_eq!(core.runs.proof(OPEN_TASK).unwrap().terminal.as_ref().unwrap().end, tasks::End::Parked);
    for request in &out {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(
            tasks::Stored::Result(_) | tasks::Stored::Ended(_),
        )))) = request
        {
            panic!("a conversation's finish is not a task result");
        }
    }
}

#[test]
fn a_priced_interruption_keeps_saved_work_and_spends_no_try() {
    let (mut core, limits) = ready(false);
    claim_open(&mut core, &limits, OPEN_ATTEMPT);
    let before = core.tasks.task(OPEN_TASK).expect("claimed task").clone();
    let saved: Box<[tasks::SavedResource]> =
        Box::new([tasks::SavedResource { connector: 1, path: Box::new([b"kept-work".as_slice().into()]) }]);
    let mut answer = invalid_start_answer(OPEN_ATTEMPT, &[]);
    let FencedAnswer { end, cumulative, saved: work, .. } = &mut answer;
    *end = tasks::End::Recheck;
    *cumulative = 3;
    *work = Some(saved.clone());
    let _out = step_answer(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, answer);
    let task = core.tasks.task(OPEN_TASK).expect("interrupted task");
    assert_eq!(task.tries(), before.tries());
    assert_eq!(task.run().unwrap().refusals, before.run().unwrap().refusals);
    assert_eq!(task.numbers.spent, before.numbers.spent.checked_add(3).expect("answer spend"));
    assert_eq!(task.phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(task.run().unwrap().saved, saved);
    assert_eq!(core.tasks.run_context(OPEN_TASK).expect("next preparation").saved, saved);
}

#[test]
fn a_stale_grants_refusal_does_not_recheck() {
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    let current = OPEN_ATTEMPT + 1;
    claim_open(&mut core, &limits, current);
    let before = core.tasks.task(OPEN_TASK).unwrap().clone();
    let out = step_answer(
        &mut core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
        invalid_start_answer(OPEN_ATTEMPT, &[]),
    );
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap(), &before);
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().run().unwrap().refusals, before.run().unwrap().refusals);
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().tries(), tasks::Tries::NONE);
    assert_eq!(core.runs.proof(OPEN_TASK).unwrap().attempt, current);
    assert_eq!(core.runs.proof(OPEN_TASK).unwrap().terminal, None);
    assert!(out.is_empty());
}

#[test]
fn an_alternatives_program_source_does_not_spare_a_try() {
    let (mut core, limits) = placement_fixture(accounts::Holder::Deployment, accounts::Holder::Party(OWNER), false);
    let mut alternative = core.settings.configured().models[2].clone();
    alternative.program = Some(b"claude_code".as_slice().into());
    core.settings.current_mut().test_charter_mut(1).policy.alternatives = Box::new([alternative]);
    claim_open(&mut core, &limits, OPEN_ATTEMPT);
    let bindings = Box::new([
        authority::AccountBinding { provider: 1, account: 0, source: 1 },
        authority::AccountBinding { provider: 2, account: 2, source: PERSONAL_SOURCE },
    ]);
    core.runs.proof_mut(OPEN_TASK).unwrap().accounts = bindings.clone();
    let refusals = core.tasks.task(OPEN_TASK).unwrap().run().unwrap().refusals;
    let _out = step_answer(
        &mut core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
        invalid_start_answer(OPEN_ATTEMPT, &[]),
    );
    let proof = core.runs.proof(OPEN_TASK).unwrap();
    assert_eq!(proof.terminal.as_ref().unwrap().end, tasks::End::Failed(tasks::Class::Invalid));
    assert_eq!(proof.accounts.as_ref(), bindings.as_ref());
    let task = core.tasks.task(OPEN_TASK).unwrap();
    let tasks::Phase::Active(tasks::Active::BackingOff { .. }) = task.phase else {
        panic!("an invalid start backs off before its next try");
    };
    assert_eq!(task.tries(), tasks::Tries { invalid: 1, ..tasks::Tries::NONE });
    assert_eq!(task.run().unwrap().refusals, refusals);
}

#[test]
fn an_invalid_start_spends_a_try_despite_wrong_provider() {
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    claim_open(&mut core, &limits, OPEN_ATTEMPT);
    core.runs.proof_mut(OPEN_TASK).unwrap().accounts[0].provider = 2;
    let refusals = core.tasks.task(OPEN_TASK).unwrap().run().unwrap().refusals;
    let _out = step_answer(
        &mut core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
        invalid_start_answer(OPEN_ATTEMPT, &[]),
    );
    assert_eq!(
        core.runs.proof(OPEN_TASK).unwrap().terminal.as_ref().unwrap().end,
        tasks::End::Failed(tasks::Class::Invalid)
    );
    let task = core.tasks.task(OPEN_TASK).unwrap();
    assert_eq!(task.run().unwrap().refusals, refusals);
    assert_eq!(task.tries(), tasks::Tries { invalid: 1, ..tasks::Tries::NONE });
    assert_eq!(task.attempt, OPEN_ATTEMPT);
}

#[test]
fn a_grants_refusal_above_the_offered_message_is_invalid() {
    const OFFERED: u64 = 1;
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    claim_open(&mut core, &limits, OPEN_ATTEMPT);
    core.runs.proof_mut(OPEN_TASK).unwrap().offered = Some(OFFERED);
    let refusals = core.tasks.task(OPEN_TASK).unwrap().run().unwrap().refusals;
    let _out = step_answer(
        &mut core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
        invalid_start_answer(OPEN_ATTEMPT, &[OFFERED + 1]),
    );
    assert_eq!(
        core.runs.proof(OPEN_TASK).unwrap().terminal.as_ref().unwrap().end,
        tasks::End::FailedWithReason {
            class: tasks::Class::Invalid,
            reason: Box::from(b"it read a message it was never offered".as_slice()),
        }
    );
    let task = core.tasks.task(OPEN_TASK).unwrap();
    assert_eq!(task.run().unwrap().refusals, refusals);
    assert_eq!(task.tries(), tasks::Tries { invalid: 1, ..tasks::Tries::NONE });
}

#[test]
fn claim_rechecks_an_alternatives_changed_binding_without_rewriting_the_choice() {
    use jig_domain_contract::parts;
    let (mut core, limits) = ready_configured(false, None, Some(1));
    open(&mut core, &limits);
    granted(&mut core, &limits, 2);
    let choice = core.run_choice(OPEN_TASK).unwrap();
    let bindings = choice.accounts.clone();
    assert_eq!(bindings.len(), 2);
    assert_eq!(bindings[1], authority::AccountBinding { provider: 2, account: 3, source: 2 });
    let part = Token::new(7);
    super::briefs::prepare(&mut core, &limits, OPEN_TASK);
    let attempt = core.preparation.attempt(OPEN_TASK).unwrap();
    drop(super::briefs::plan_fixture(&mut core, &limits, OPEN_TASK));
    let out = watch_connector_outputs(
        &mut core,
        &limits,
        1,
        contract::Up::Parts(parts::Up::Planned {
            task: OPEN_TASK,
            sections: Box::new([]),
            workspace: parts::Workspace::Items(parts::Items {
                optional: Box::new([]),
                guide_limit: 0,
                token: part,
                size: 0,
                writes: Box::new([]),
                holds: Box::new([]),
                credentials: Box::new([]),
            }),
        }),
    );
    let mut asked = None;
    for output in &out {
        if let Output::Port(Request::Ask(
            jig_domain_contract::Connector(1),
            contract::Ask::Parts(parts::Ask::Claim {
                request, task: OPEN_TASK, attempt: named, part: asked_part, ..
            }),
        )) = output
        {
            assert_eq!((*named, *asked_part), (attempt, part));
            assert!(asked.replace(*request).is_none());
        }
    }
    let request = asked.expect("workspace claim");
    assert!(core.claim_bindings_usable(OPEN_TASK, attempt));
    let task = core.tasks.task(OPEN_TASK).unwrap().clone();
    account(&mut core, &limits, accounts::Event::Limited { account: 2, reset: None });
    assert!(!core.claim_bindings_usable(OPEN_TASK, attempt));
    assert_eq!(core.runs.proof(OPEN_TASK).unwrap().accounts, bindings);
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap(), &task);
    let out = watch_connector_outputs(
        &mut core,
        &limits,
        1,
        contract::Up::Parts(parts::Up::Claim { request, part, taken: true }),
    );
    let mut dropped = false;
    for request in &out {
        if let Output::Port(Request::Ask(
            jig_domain_contract::Connector(1),
            contract::Ask::Parts(parts::Ask::Drop { task: OPEN_TASK, part: dropped_part }),
        )) = request
        {
            assert_eq!(*dropped_part, part);
            dropped = true;
        }
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Hosting(Assemble::Claimed(_)) = held
        {
            panic!("the moved alternative cannot claim");
        }
        if let Output::Host(HostWork::DropAssignment { .. }) = request {
            panic!("there was no assignment");
        }
    }
    assert!(dropped);
    let row = core.tasks.task(OPEN_TASK).unwrap();
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert_eq!(row.run().unwrap().retry_notice, None);
    assert!(core.preparation.due_tasks().contains_key(&OPEN_TASK));
    assert!(core.runs.proof(OPEN_TASK).is_none());
}

#[test]
fn a_repaired_source_makes_the_waiting_open_task_due() {
    let (mut core, limits) = ready(false);
    open(&mut core, &limits);
    account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: None });
    core.preparation.remember_due(OPEN_TASK, false);
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
    assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
    assert_eq!(
        core.run_choice(OPEN_TASK),
        Err(RunWait::Account {
            account: Some(0),
            source: Some(1),
            why: accounts::WaitWhy::Source(accounts::State::Limited { until: None }),
        })
    );
    let before = core.tasks.task(OPEN_TASK).unwrap().clone();
    account(
        &mut core,
        &limits,
        accounts::Event::Change {
            request: Token::new(100),
            holder: accounts::Holder::Deployment,
            change: accounts::Change::Resume { source: 1 },
        },
    );
    assert!(core.due_ready(core.decision.now(), core.decision.wall()));
    assert_eq!(core.take_due(core.decision.now(), core.decision.wall()).unwrap().task, OPEN_TASK);
    assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
    assert_eq!(
        core.run_choice(OPEN_TASK).unwrap().accounts.as_ref(),
        &[authority::AccountBinding { provider: 1, account: 0, source: 1 }]
    );
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap(), &before);
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().attempt, 0);
}

#[test]
fn a_repeated_grants_refusal_spends_its_tries() {
    // The fixture allows one Invalid retry: the second failure holds the task.
    const LAST_INVALID_TRY: u32 = 2;
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    open(&mut core, &limits);
    let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    for (attempt, invalid) in [(OPEN_ATTEMPT, 1), (OPEN_ATTEMPT + 1, LAST_INVALID_TRY)] {
        claim_existing_open(&mut core, &limits, attempt);
        let _out = step_answer(&mut core, &env, invalid_start_answer(attempt, &[]));
        assert_eq!(
            core.runs.proof(OPEN_TASK).unwrap().terminal.as_ref().unwrap().end,
            tasks::End::Failed(tasks::Class::Invalid)
        );
        let task = core.tasks.task(OPEN_TASK).unwrap();
        assert_eq!(task.tries(), tasks::Tries { invalid, ..tasks::Tries::NONE });
        assert_eq!(task.run().unwrap().refusals, 0);
        assert_eq!(task.attempt, attempt);
        if let tasks::Phase::Active(tasks::Active::BackingOff { until }) = task.phase {
            env.now = core.tasks.next_deadline().unwrap();
            env.wall = until;
            drop(fire(&mut core, &env, Timer::Tasks));
        }
    }
    assert_eq!(
        core.tasks.task(OPEN_TASK).unwrap().phase,
        tasks::Phase::Held {
            was: tasks::Was::Active(tasks::Active::Due),
            why: tasks::Hold::Failures(tasks::Class::Invalid),
            source: None,
        }
    );
    core.preparation.remember_due(OPEN_TASK, false);
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
    assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
    assert_eq!(core.runs.claims().len(), 1);
}

#[test]
fn an_open_task_chooses_its_program_source() {
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    open(&mut core, &limits);
    let choice = core.run_choice(OPEN_TASK).unwrap();
    assert_eq!(
        choice.accounts.as_ref(),
        &[authority::AccountBinding { provider: 1, account: 0, source: PERSONAL_SOURCE }]
    );
    assert_eq!(choice, core.run_choice(TASK).unwrap());
    core.preparation.remember_due(OPEN_TASK, false);
    assert!(core.due_ready(core.decision.now(), core.decision.wall()));
    assert_eq!(core.take_due(core.decision.now(), core.decision.wall()).unwrap().task, OPEN_TASK);
    assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().attempt, 0);
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().tries(), tasks::Tries::NONE);
}

#[test]
fn an_open_program_endpoint_still_checks_its_account() {
    let (mut core, limits) = ready(false);
    open(&mut core, &limits);
    let mut fleet = placement_fleet(&core, &limits);
    core::mem::swap(&mut core.fleet, &mut fleet);
    let main_endpoint = core.chosen_policy(OPEN_TASK).model.endpoint;
    host_with_endpoints(&mut core, &limits, FIRST, &[b"scripted", b"same"], Box::new([]), Box::new([main_endpoint]));
    assert_eq!(core.run_choice(OPEN_TASK).unwrap(), core.run_choice(TASK).unwrap());
    account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: None });
    assert_eq!(
        core.run_choice(OPEN_TASK),
        Err(RunWait::Account {
            account: Some(0),
            source: Some(1),
            why: accounts::WaitWhy::Source(accounts::State::Limited { until: None })
        })
    );
}

#[test]
fn claim_rechecks_the_same_open_model_and_grant_view() {
    for task in [TASK, OPEN_TASK] {
        let (mut core, limits) = ready(false);
        open(&mut core, &limits);
        let choice = core.run_choice(task).unwrap();
        let bindings = choice.accounts.clone();
        let mut proof = RunProof::claimed(task, OPEN_ATTEMPT, OPEN_ATTEMPT, None, choice.placement.kind);
        proof.placement = Some(choice.placement.channel);
        proof.accounts = choice.accounts;
        core.runs.seed_proof(task, proof);
        assert!(core.claim_bindings_usable(task, OPEN_ATTEMPT));
        account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: None });
        assert!(!core.claim_bindings_usable(task, OPEN_ATTEMPT));
        assert_eq!(core.runs.proof(task).unwrap().accounts, bindings);
    }
}

#[test]
fn an_invalid_start_spends_a_try_across_fences_and_endings() {
    for ending in [tasks::EndedBy::Result, tasks::EndedBy::Requester] {
        for program in [true, false] {
            let saved = Some(b"its saved state does not translate".as_slice());
            let unread = Some(b"it read a message it was never offered".as_slice());
            for (invalid_saved, cumulative, read, refused, accepted_turn, reason) in [
                (false, 0, None, &[][..], false, None),
                (true, 0, None, &[][..], false, saved),
                (false, 1, None, &[][..], false, None),
                (false, 0, Some(1), &[][..], false, unread),
                (false, 0, None, &[0][..], false, unread),
                (false, 0, None, &[][..], true, None),
            ] {
                let (mut core, limits) =
                    placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
                make_task_ended_by(&mut core, &limits, OPEN_TASK, ending);
                claim_existing_open(&mut core, &limits, OPEN_ATTEMPT);
                core.runs.proof_mut(OPEN_TASK).unwrap().accounts[0].source = if program { PERSONAL_SOURCE } else { 1 };
                if accepted_turn {
                    core.runs.proof_mut(OPEN_TASK).unwrap().turn =
                        Some(TurnProof { turn: 1, cumulative: 0, read: None });
                }
                let _out = step_answer(
                    &mut core,
                    &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
                    FencedAnswer {
                        run: Token::new(OPEN_TASK),
                        attempt: Token::new(OPEN_ATTEMPT),
                        cumulative,
                        end: tasks::End::Failed(tasks::Class::Invalid),
                        saved: None,
                        invalid_saved,
                        unusable_history: false,
                        untooled: false,
                        read,
                        refused: Box::from(refused),
                    },
                );
                assert_eq!(
                    core.tasks.task(OPEN_TASK).unwrap().tries(),
                    tasks::Tries { invalid: 1, ..tasks::Tries::NONE }
                );
                let terminal = core.runs.proof(OPEN_TASK).unwrap().terminal.clone();
                let expected = match reason {
                    Some(reason) => {
                        tasks::End::FailedWithReason { class: tasks::Class::Invalid, reason: Box::from(reason) }
                    }
                    None => tasks::End::Failed(tasks::Class::Invalid),
                };
                assert_eq!(terminal.as_ref().unwrap().end, expected);
                let before = core.tasks.task(OPEN_TASK).unwrap().clone();
                let _replay = step_answer(
                    &mut core,
                    &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
                    invalid_start_answer(OPEN_ATTEMPT, &[]),
                );
                assert_eq!(core.tasks.task(OPEN_TASK).unwrap(), &before);
                assert_eq!(core.runs.proof(OPEN_TASK).unwrap().terminal, terminal);
            }
        }
    }
}

#[test]
fn an_open_task_retains_its_program_endpoint_alternative() {
    const PROGRAM_ENDPOINT: u32 = 17;
    let (mut core, limits) = ready(false);
    open(&mut core, &limits);
    core.settings.current_mut().test_charter_mut(1).policy.alternatives[0].endpoint = PROGRAM_ENDPOINT;
    core.settings.configured_mut().models[1].endpoint = PROGRAM_ENDPOINT;
    let mut old = placement_fleet(&core, &limits);
    core::mem::swap(&mut core.fleet, &mut old);
    host_with_endpoints(&mut core, &limits, FIRST, &[b"scripted", b"same"], Box::new([]), Box::new([PROGRAM_ENDPOINT]));
    let choice = core.run_choice(OPEN_TASK).unwrap();
    let mut expected = core.settings.current_mut().test_charter_mut(1).policy.alternatives[0].clone();
    expected.effort = Some(b"low".as_slice().into());
    assert_eq!(choice.policy.alternatives.as_ref(), core::slice::from_ref(&expected));
    assert_eq!(choice, core.run_choice(TASK).unwrap());
    let mut proof = RunProof::claimed(OPEN_TASK, 7, 7, None, choice.placement.kind);
    proof.placement = Some(choice.placement.channel);
    proof.accounts = choice.accounts;
    core.runs.seed_proof(OPEN_TASK, proof);
    assert!(core.claim_bindings_usable(OPEN_TASK, 7));
}

#[test]
fn a_program_host_and_its_replacement_make_open_due() {
    let (mut core, limits) = ready(false);
    open(&mut core, &limits);
    let endpoint = core.chosen_policy(OPEN_TASK).model.endpoint;
    let mut old = placement_fleet(&core, &limits);
    core::mem::swap(&mut core.fleet, &mut old);
    host_with_endpoints(&mut core, &limits, FIRST, &[b"scripted", b"same"], Box::new([]), Box::new([endpoint]));
    core.preparation.remember_due(OPEN_TASK, false);
    assert!(core.due_ready(core.decision.now(), core.decision.wall()));
    assert_eq!(core.take_due(core.decision.now(), core.decision.wall()).unwrap().task, OPEN_TASK);
    assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
    let document = task_from_row(&core, &limits, 1, core.tasks.task(OPEN_TASK).unwrap(), Wall::EPOCH).unwrap();
    assert_eq!(document.run_wait, None);
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
        fleet::Event::Lost { channel: FIRST },
        &mut out,
    );
    core.fleet.reclaim();
    core.preparation.remember_due(OPEN_TASK, false);
    assert_eq!(core.run_choice(OPEN_TASK), Err(RunWait::Host));
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
    host(&mut core, &limits, Token::new(9), &[b"scripted", b"same"]);
    assert_eq!(core.take_due(core.decision.now(), core.decision.wall()).unwrap().task, OPEN_TASK);
    assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().attempt, 0);
}

#[test]
fn program_metadata_on_an_ineligible_probe_does_not_refuse_a_native_choice() {
    let (mut core, limits) = ready(false);
    open(&mut core, &limits);
    granted(&mut core, &limits, 2);
    let endpoint = core.chosen_policy(OPEN_TASK).model.endpoint;
    let mut old = placement_fleet(&core, &limits);
    core::mem::swap(&mut core.fleet, &mut old);
    host_with_endpoints(&mut core, &limits, FIRST, &[b"scripted", b"same"], Box::new([]), Box::new([endpoint]));
    host(&mut core, &limits, SECOND, &[b"scripted", b"same", b"other"]);
    assert_eq!(core.run_choice(OPEN_TASK).unwrap().placement.channel, SECOND);
}

#[test]
fn an_open_start_takes_the_first_eligible_hosts_answer_in_either_order() {
    // Equal free slots probe in channel order; exchange which channel is program-marked.
    for (program, native) in [(FIRST, SECOND), (SECOND, FIRST)] {
        let (mut core, limits) = ready(false);
        open(&mut core, &limits);
        let endpoint = core.chosen_policy(OPEN_TASK).model.endpoint;
        let mut old = placement_fleet(&core, &limits);
        core::mem::swap(&mut core.fleet, &mut old);
        host_with_endpoints(&mut core, &limits, program, &[b"scripted", b"same"], Box::new([]), Box::new([endpoint]));
        host(&mut core, &limits, native, &[b"scripted", b"same"]);
        assert_eq!(core.run_choice(OPEN_TASK).unwrap().placement.channel, FIRST);
        core.preparation.remember_due(OPEN_TASK, false);
        assert!(core.due_ready(core.decision.now(), core.decision.wall()));
        assert_eq!(core.take_due(core.decision.now(), core.decision.wall()).unwrap().task, OPEN_TASK);
        assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
        assert!(core.runs.proof(OPEN_TASK).is_none());
        assert_eq!(core.tasks.task(OPEN_TASK).unwrap().attempt, 0);
    }
}

#[test]
fn an_infrastructure_failure_rechecks_while_its_account_waits() {
    for failure in [
        tasks::End::Failed(tasks::Class::Infrastructure),
        tasks::End::FailedWithReason {
            class: tasks::Class::Infrastructure,
            reason: Box::from(b"fetch: TimedOut".as_slice()),
        },
    ] {
        let (mut core, limits) =
            placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
        claim_open(&mut core, &limits, OPEN_ATTEMPT);
        core.runs.proof_mut(OPEN_TASK).unwrap().account_terminal = true;
        let mut answer = invalid_start_answer(OPEN_ATTEMPT, &[]);
        let FencedAnswer { end, .. } = &mut answer;
        *end = failure;
        let _out = step_answer(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, answer);
        assert_eq!(core.runs.proof(OPEN_TASK).unwrap().terminal.as_ref().unwrap().end, tasks::End::Recheck);
        assert_eq!(core.tasks.task(OPEN_TASK).unwrap().tries(), tasks::Tries::NONE);
        assert_eq!(core.tasks.task(OPEN_TASK).unwrap().phase, tasks::Phase::Active(tasks::Active::Due));
    }
}

#[test]
fn a_bound_failure_is_not_rechecked_while_its_account_waits() {
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    claim_open(&mut core, &limits, OPEN_ATTEMPT);
    core.runs.proof_mut(OPEN_TASK).unwrap().account_terminal = true;
    let exceeded = tasks::Exceeded { bound: tasks::Bound::Reasoning, value: 2048 };
    let mut answer = invalid_start_answer(OPEN_ATTEMPT, &[]);
    let FencedAnswer { end, .. } = &mut answer;
    *end = tasks::End::Exceeded(exceeded);
    let _out = step_answer(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, answer);
    assert_eq!(core.runs.proof(OPEN_TASK).unwrap().terminal.as_ref().unwrap().end, tasks::End::Exceeded(exceeded));
    let task = core.tasks.task(OPEN_TASK).unwrap();
    assert_eq!(
        task.phase,
        tasks::Phase::Held {
            was: tasks::Was::Active(tasks::Active::Due),
            why: tasks::Hold::Exceeded(exceeded),
            source: None,
        }
    );
    assert_eq!(task.tries(), tasks::Tries::NONE);
}

#[test]
fn an_answer_whose_followups_pass_the_batch_bytes_is_invalid() {
    for proposed in [false, true] {
        let (mut core, mut limits) =
            placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
        make_task_ended_by(&mut core, &limits, OPEN_TASK, tasks::EndedBy::Result);
        claim_existing_open(&mut core, &limits, OPEN_ATTEMPT);
        let batch: Box<[tasks::New]> = Box::new([new_row(&core, 100, tasks::Funder::Task(OPEN_TASK), None)]);
        limits.tasks.batch_bytes = u32::try_from(tasks::batch_bytes(&batch).unwrap()).unwrap() - 1;
        let followups = if proposed {
            tasks::ResultFollowups::Proposal(Box::new(tasks::Proposal {
                number: 101,
                proposer: OPEN_TASK,
                project: 1,
                action: tasks::ProposalAction::Batch(batch),
                reason: Box::new([]),
                as_holder: false,
                state: tasks::ProposalState::Pending {
                    holder: tasks::ProposalHolder::Person(OWNER),
                    since: Wall::EPOCH,
                    holding: None,
                },
            }))
        } else {
            tasks::ResultFollowups::Delegates(batch)
        };
        let _out = step_answer(
            &mut core,
            &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            FencedAnswer {
                run: Token::new(OPEN_TASK),
                attempt: Token::new(OPEN_ATTEMPT),
                cumulative: 0,
                end: tasks::End::FinishedWithFollowups {
                    result: tasks::TaskResult::Verdict {
                        raised: Box::new([]),
                        code: 7,
                        fields: Box::new([]),
                        words: Box::new([]),
                    },
                    followups,
                },
                saved: None,
                invalid_saved: false,
                unusable_history: false,
                untooled: false,
                read: None,
                refused: Box::new([]),
            },
        );
        let terminal = core.runs.proof(OPEN_TASK).unwrap().terminal.clone();
        assert_eq!(
            terminal.as_ref().unwrap().end,
            tasks::End::FailedWithReason {
                class: tasks::Class::Invalid,
                reason: Box::from(b"its result is past the batch's bytes".as_slice()),
            }
        );
        let before = core.tasks.task(OPEN_TASK).unwrap().clone();
        let _replay = step_answer(
            &mut core,
            &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            invalid_start_answer(OPEN_ATTEMPT, &[]),
        );
        assert_eq!(core.tasks.task(OPEN_TASK).unwrap(), &before);
        assert_eq!(core.runs.proof(OPEN_TASK).unwrap().terminal, terminal);
    }
}

fn chat_stopped_for_its_next_choice() -> (Core, Env<Limits>) {
    let (mut core, env) = crossed_claim();
    send_task(
        &mut core,
        &env.limits,
        tasks::Event::Amend {
            reads_project: false,
            reply_to: ReplyTo::new(FIRST),
            by: tasks::Party::Person(1),
            places: Box::new([]),
            operation: tasks::Amend {
                funder: None,
                task: OPEN_TASK,
                message: 1,
                stop_run: false,
                amendment: Box::new(tasks::Amendment {
                    llm: Some(tasks::LlmChoice {
                        later: None,
                        account: None,
                        main: Some(tasks::ModelEffort { model: 0, effort: Some(0), speed: None }),
                        subagents: Some(Box::new([])),
                    }),
                    ..fixtures::unchanged(b"change next run")
                }),
            },
        },
    );
    send_task(
        &mut core,
        &env.limits,
        tasks::Event::Message {
            reply_to: ReplyTo::new(FIRST),
            project: 1,
            operation: tasks::Message {
                task: OPEN_TASK,
                word: tasks::Word {
                    forced: false,
                    number: 2,
                    from: tasks::Party::Person(1),
                    kind: tasks::MessageKind::Words,
                    words: b"answer on the new choice".as_slice().into(),
                    at: Wall::EPOCH,
                    hits: 1,
                    eligible: true,
                    each: false,
                    passed: None,
                },
            },
        },
    );
    (core, env)
}

#[test]
fn a_chat_stopped_for_its_next_choice_keeps_a_parked_terminal() {
    let (mut core, env) = chat_stopped_for_its_next_choice();
    let mut answer = invalid_start_answer(OPEN_ATTEMPT, &[]);
    let FencedAnswer { end, .. } = &mut answer;
    *end = tasks::End::Failed(tasks::Class::Agent);
    drop(step_answer(&mut core, &env, answer));
    assert_eq!(core.runs.proof(OPEN_TASK).unwrap().terminal.as_ref().unwrap().end, tasks::End::Parked);
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().tries(), tasks::Tries::NONE);
}

#[test]
fn a_first_later_run_changes_provider_and_its_claim_keeps_the_account() {
    let (mut core, limits) = ready(false);
    granted(&mut core, &limits, 2);
    core.settings.current_mut().test_charter_mut(1).policy.resume = false;
    let mut row = core.tasks.task(TASK).unwrap().clone();
    let ledger = *core.tasks.funding(row.funder).unwrap();
    row.agent_mut().expect("agent fixture").kept_account = Some(0);
    row.run_mut().unwrap().reasons = tasks::Reasons::EMPTY;
    row.agent_mut().expect("agent fixture").llm = Some(tasks::LlmChoice {
        account: None,
        main: Some(tasks::ModelEffort { model: 0, effort: Some(0), speed: None }),
        subagents: Some(Box::new([])),
        later: Some(tasks::LlmLater {
            main: Some(tasks::ModelEffort { model: 2, effort: Some(0), speed: None }),
            subagents: Some(Box::new([])),
        }),
    });
    fixtures::restore(&mut core, &limits, Box::new([row]));
    send_task(&mut core, &limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    let choice = core.run_choice(TASK).unwrap();
    assert_eq!(choice.policy.model.name.as_ref(), b"other");
    assert_eq!(choice.accounts.as_ref(), [authority::AccountBinding { provider: 2, account: 3, source: 2 }]);
    send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(FIRST), task: TASK });
    send_task(
        &mut core,
        &limits,
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            offered: tasks::Reasons::ALL,
            reasons: tasks::Reasons::EMPTY,
            reply_to: ReplyTo::new(FIRST),
            task: TASK,
            attempt: 7,
            resumed: false,
            budget: 10,
            account: Some(choice.accounts[0].account),
            writes: Box::new([]),
        },
    );
    assert_eq!(core.tasks.task(TASK).unwrap().kept_account(), Some(3));
}

#[test]
fn a_version_refusal_pauses_without_closing_the_window_or_counting_a_try() {
    let (mut core, limits) = ready(false);
    claim_open(&mut core, &limits, OPEN_ATTEMPT);
    let before = core.tasks.task(OPEN_TASK).unwrap().tries();
    core.runs.proof_mut(OPEN_TASK).unwrap().window =
        Some(CurrentWindow { attempt: OPEN_ATTEMPT, turn: 1, closed: false });
    let reason: Box<[u8]> = b"version mismatch: smith-charter 5, the worker reads 4".as_slice().into();
    let mut answer = invalid_start_answer(OPEN_ATTEMPT, &[]);
    let FencedAnswer { end, .. } = &mut answer;
    *end = tasks::End::RefusedWithReason { reason: reason.clone() };
    let _out = step_answer(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, answer);
    let task = core.tasks.task(OPEN_TASK).unwrap();
    assert_eq!(task.tries(), before);
    assert_eq!(task.run().unwrap().retry_notice, Some(tasks::RetryNotice::Refused { count: 1, reason: Some(reason) }));
    let tasks::Phase::Active(tasks::Active::BackingOff { .. }) = task.phase else { panic!("pause") };
    assert_eq!(
        core.runs.proof(OPEN_TASK).unwrap().window,
        Some(CurrentWindow { attempt: OPEN_ATTEMPT, turn: 1, closed: false })
    );
}

#[test]
fn an_untranslated_run_claims_again_without_a_try_on_another_channel() {
    let (mut core, limits) = ready(false);
    make_task_ended_by(&mut core, &limits, OPEN_TASK, tasks::EndedBy::Result);
    claim_existing_open(&mut core, &limits, OPEN_ATTEMPT);
    let run = Token::new(OPEN_TASK);
    let attempt = Token::new(OPEN_ATTEMPT);
    let version = core.charter_version(OPEN_TASK).unwrap();
    let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let start = |attempt, placement| fleet::Event::Start {
        placement,
        version,
        grants: Box::new([]),
        reply_to: ReplyTo::new(FIRST),
        run,
        attempt,
        workstream: OPEN_TASK,
        kinds: fleet::Kinds::Workers,
        assignment: fleet::Assignment { turns: FIRST, answered: SECOND },
    };
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &env.with(limits.fleet),
        start(attempt, Some(fleet::PlacementConstraint { channel: FIRST, kind: fleet::HostKind::Worker })),
        &mut out,
    );
    fleet::resume(&mut core.fleet, &env.with(limits.fleet), true, &mut out);
    let Some(fleet::Request::Assign { channel, .. }) = out.pop() else { panic!("first placement") };
    assert_eq!(channel, FIRST);
    drop(out.pop()); // Placed
    fleet::step(
        &mut core.fleet,
        &env.with(limits.fleet),
        fleet::Event::Answer {
            channel: FIRST,
            run,
            attempt,
            answer: fleet::Answer::Untranslated,
            terminal: terminal_fixture(fleet::Outcome::End(tasks::End::Refused)),
        },
        &mut out,
    );
    let Some(fleet::Request::Answered { answer, .. }) = out.pop() else { panic!("fleet's answer") };
    assert_eq!(answer, fleet::Answer::Untranslated);
    // The hosts' port delivers this payload for the fleet's Answered request.
    let reason: Box<[u8]> =
        b"the worker's layout cannot keep smith-charter Charter.conversation: field".as_slice().into();
    let mut answer = invalid_start_answer(OPEN_ATTEMPT, &[]);
    let FencedAnswer { end, .. } = &mut answer;
    *end = tasks::End::RefusedWithReason { reason: reason.clone() };
    drop(step_answer(&mut core, &env, answer));
    let task = core.tasks.task(OPEN_TASK).unwrap();
    assert_eq!(task.tries(), tasks::Tries::NONE);
    assert_eq!(task.run().unwrap().retry_notice, Some(tasks::RetryNotice::Refused { count: 1, reason: Some(reason) }));
    let tasks::Phase::Active(tasks::Active::BackingOff { until }) = task.phase else { panic!("pause before claiming") };
    env.now = core.tasks.next_deadline().unwrap();
    env.wall = until;
    drop(fire(&mut core, &env, Timer::Tasks));
    let retry = core.run_choice(OPEN_TASK).expect("another host may take the task");
    assert_eq!(retry.placement.channel, SECOND);
    assert_eq!(core.run_choice(TASK).unwrap().placement.channel, FIRST, "other tasks can still use the first channel");
    let next = OPEN_ATTEMPT + 1;
    claim_existing_open(&mut core, &limits, next);
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().attempt, next);
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().tries(), tasks::Tries::NONE);
    fleet::step(&mut core.fleet, &env.with(limits.fleet), start(Token::new(next), None), &mut out);
    fleet::resume(&mut core.fleet, &env.with(limits.fleet), true, &mut out);
    let Some(fleet::Request::Assign { channel, .. }) = out.pop() else { panic!("retry placement") };
    assert_eq!(channel, SECOND, "the fleet places the retry elsewhere");
}

fn untooled_fixture() -> (Core, Limits) {
    let (mut core, limits) = placement_fixture(accounts::Holder::Party(OWNER), accounts::Holder::Party(OWNER), true);
    inventory(&mut core, &limits, SECOND, Box::new([login(b"personal", LoginState::Usable)]));
    core.fleet.configure_workers(
        jig_domain_link::Membership::new(
            Box::new([
                jig_domain_link::Member { number: 1, name: b"box-1".as_slice().into(), places: 1, withdrawn: false },
                jig_domain_link::Member { number: 2, name: b"box-2".as_slice().into(), places: 1, withdrawn: false },
            ]),
            limits.fleet.configured_workers,
            limits.fleet.worker_name_bytes,
        )
        .unwrap(),
    );
    claim_open(&mut core, &limits, OPEN_ATTEMPT);
    (core, limits)
}

fn untooled_answer(attempt: u64) -> FencedAnswer {
    let mut answer = invalid_start_answer(attempt, &[]);
    let FencedAnswer { end, untooled, .. } = &mut answer;
    *end = tasks::End::Refused;
    *untooled = true;
    answer
}

#[test]
fn an_untooled_program_refuses_once_without_a_try_and_leaves_its_place_to_other_tasks() {
    let (mut core, limits) = untooled_fixture();
    let before = core.tasks.task(OPEN_TASK).unwrap().tries();
    core.runs.proof_mut(OPEN_TASK).unwrap().account_terminal = true;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    drop(step_answer(&mut core, &env, untooled_answer(OPEN_ATTEMPT)));
    let reason: Box<[u8]> =
        b"claude_code started without smith's tools: account personal on worker box-1".as_slice().into();
    let proof = core.runs.proof(OPEN_TASK).unwrap();
    assert_eq!(proof.terminal.as_ref().unwrap().end, tasks::End::RefusedWithReason { reason: reason.clone() });
    let task = core.tasks.task(OPEN_TASK).unwrap().clone();
    assert_eq!(task.tries(), before);
    assert_eq!(task.run().unwrap().retry_notice, Some(tasks::RetryNotice::Refused { count: 1, reason: Some(reason) }));
    let tasks::Phase::Active(tasks::Active::BackingOff { .. }) = task.phase else {
        panic!("place refusal pauses without a hold")
    };
    drop(step_answer(&mut core, &env, untooled_answer(OPEN_ATTEMPT)));
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap(), &task);
    let choice = core.run_choice(OPEN_TASK).unwrap();
    assert_eq!((choice.placement.channel, choice.accounts[0].source), (SECOND, PERSONAL_SOURCE));
    let other = core.run_choice(TASK).unwrap();
    assert_eq!((other.placement.channel, other.accounts[0].source), (FIRST, PERSONAL_SOURCE));
}

#[test]
fn an_untooled_task_with_no_place_waits_without_timer_driven_claims() {
    let (mut core, limits) = untooled_fixture();
    let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    drop(step_answer(&mut core, &env, untooled_answer(OPEN_ATTEMPT)));
    let tasks::Phase::Active(tasks::Active::BackingOff { until }) = core.tasks.task(OPEN_TASK).unwrap().phase else {
        panic!("first pause")
    };
    env.now = core.tasks.next_deadline().unwrap();
    env.wall = until;
    drop(fire(&mut core, &env, Timer::Tasks));
    claim_existing_open(&mut core, &limits, OPEN_ATTEMPT + 1);
    core.runs.proof_mut(OPEN_TASK).unwrap().placement = Some(SECOND);
    drop(step_answer(&mut core, &env, untooled_answer(OPEN_ATTEMPT + 1)));
    assert_eq!(
        core.fleet.untooled(Token::new(OPEN_TASK)),
        Some(fleet::Untooled { channel: SECOND, worker: 1, source: SourceName::new(b"personal").unwrap() })
    );
    assert_eq!(core.run_choice(OPEN_TASK), Err(RunWait::Host));
    let tasks::Phase::Active(tasks::Active::BackingOff { until }) = core.tasks.task(OPEN_TASK).unwrap().phase else {
        panic!("pause")
    };
    env.now = core.tasks.next_deadline().unwrap();
    env.wall = until;
    drop(fire(&mut core, &env, Timer::Tasks));
    core.preparation.remember_due(OPEN_TASK, false);
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
    assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().attempt, OPEN_ATTEMPT + 1);
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().tries(), tasks::Tries::NONE);
}

#[test]
fn a_program_fault_rechecks_an_already_checked_claim() {
    let (mut core, limits) = untooled_fixture();
    assert!(core.claim_bindings_usable(OPEN_TASK, OPEN_ATTEMPT));
    drop(step(
        &mut core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
        CoreEvent::Fleet(fleet::Event::Untooled {
            run: Token::new(OPEN_TASK),
            channel: FIRST,
            source: SourceName::new(b"personal").unwrap(),
        }),
    ));
    assert!(!core.claim_bindings_usable(OPEN_TASK, OPEN_ATTEMPT));
}

#[test]
fn an_untooled_answer_without_a_main_program_binding_stays_a_run_failure() {
    let (mut core, limits) = untooled_fixture();
    core.runs.proof_mut(OPEN_TASK).unwrap().accounts =
        Box::new([authority::AccountBinding { provider: 1, account: 0, source: 1 }]);
    drop(step_answer(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, untooled_answer(OPEN_ATTEMPT)));
    assert_eq!(
        core.runs.proof(OPEN_TASK).unwrap().terminal.as_ref().unwrap().end,
        tasks::End::Failed(tasks::Class::Run)
    );
    assert_eq!(core.tasks.task(OPEN_TASK).unwrap().tries().run, 1);
    assert_eq!(core.fleet.untooled(Token::new(OPEN_TASK)), None);
}

#[test]
fn an_untooled_answer_names_the_current_claim_channel_after_adoption() {
    let (mut core, limits) = untooled_fixture();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    fleet::step(&mut core.fleet, &env.with(limits.fleet), fleet::Event::Lost { channel: SECOND }, &mut out);
    core.fleet.reclaim();
    fleet::step(
        &mut core.fleet,
        &env.with(limits.fleet),
        fleet::Event::Adopt {
            kept_part: 0,
            job: None,
            kept_output: 0,
            worker: None,
            reply_to: ReplyTo::new(Token::new(OPEN_ATTEMPT)),
            run: Token::new(OPEN_TASK),
            attempt: Token::new(OPEN_ATTEMPT),
            kept: 0,
            kind: fleet::HostKind::Worker,
            worked: false,
            holds: Box::new([]),
            grants: Box::new([]),
        },
        &mut out,
    );
    fleet::step(
        &mut core.fleet,
        &env.with(limits.fleet),
        fleet::Event::Hello {
            worker: 1,
            channel: SECOND,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds: fixtures::bounds(),
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([Hosting {
                    run: Token::new(OPEN_TASK),
                    attempt: Token::new(OPEN_ATTEMPT),
                    phase: Phase::Active,
                }]),
            },
        },
        &mut out,
    );
    fleet::step(
        &mut core.fleet,
        &env.with(limits.fleet),
        fleet::Event::Answer {
            channel: SECOND,
            run: Token::new(OPEN_TASK),
            attempt: Token::new(OPEN_ATTEMPT),
            answer: fleet::Answer::Failed { turned: None },
            terminal: terminal_fixture(fleet::Outcome::End(tasks::End::Failed(tasks::Class::Run))),
        },
        &mut out,
    );
    assert!(
        core.fleet.attempt_views().iter().any(|claim| claim.run.raw() == OPEN_TASK
            && claim.placement == fleet::Placement::Connected { channel: SECOND, kind: fleet::HostKind::Worker }),
        "claims {:?}; hosts {:?}; out {out:?}",
        core.fleet.attempt_views(),
        core.fleet.host_views()
    );
    drop(step_answer(&mut core, &env, untooled_answer(OPEN_ATTEMPT)));
    assert_eq!(
        core.fleet.untooled(Token::new(OPEN_TASK)),
        Some(fleet::Untooled { channel: SECOND, worker: 1, source: SourceName::new(b"personal").unwrap() })
    );
    let end = &core.runs.proof(OPEN_TASK).unwrap().terminal.as_ref().unwrap().end;
    assert_eq!(
        *end,
        tasks::End::RefusedWithReason {
            reason: b"claude_code started without smith's tools: account personal on worker box-2".as_slice().into()
        }
    );
}

#[test]
fn an_untooled_reason_keeps_its_head_and_names_an_unconfigured_worker_by_number() {
    for program in [b"claude_code".to_vec(), "é".repeat(100).into_bytes(), vec![0xff; 200]] {
        let (mut core, limits) = untooled_fixture();
        core.settings.current_mut().test_charter_mut(1).policy.model.program = Some(program.clone().into_boxed_slice());
        core.settings.configured_mut().models[0].program = Some(program.clone().into_boxed_slice());
        core.fleet.configure_workers(jig_domain_link::Membership::empty());
        drop(step_answer(
            &mut core,
            &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            untooled_answer(OPEN_ATTEMPT),
        ));
        let tasks::End::RefusedWithReason { reason } =
            &core.runs.proof(OPEN_TASK).unwrap().terminal.as_ref().unwrap().end
        else {
            panic!("place refusal")
        };
        let expected = if program.len() < 128 {
            b"claude_code started without smith's tools: account personal on worker worker 1".to_vec()
        } else if program[0] == 0xff {
            [vec![b'?'; 122], b" [cut]".to_vec()].concat()
        } else {
            ["é".repeat(61).into_bytes(), b" [cut]".to_vec()].concat()
        };
        assert_eq!(reason.as_ref(), expected);
        assert!(reason.len() <= usize::try_from(tasks::REASON_BYTES).unwrap());
        assert!(skein_lib::bytes::is_utf8(reason));
    }
}

#[test]
fn a_checked_or_resigned_login_reopens_the_tasks_program_place() {
    for check in [true, false] {
        let (mut core, limits) = untooled_fixture();
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        drop(step_answer(&mut core, &env, untooled_answer(OPEN_ATTEMPT)));
        assert_eq!(core.run_choice(OPEN_TASK).unwrap().placement.channel, SECOND);
        if check {
            drop(step(
                &mut core,
                &env,
                CoreEvent::Fleet(fleet::Event::Check { channel: FIRST, name: SourceName::new(b"personal").unwrap() }),
            ));
        } else {
            inventory(&mut core, &limits, FIRST, Box::new([login(b"personal", LoginState::NotSignedIn)]));
            inventory(&mut core, &limits, FIRST, Box::new([login(b"personal", LoginState::Usable)]));
        }
        assert_eq!(core.run_choice(OPEN_TASK).unwrap().placement.channel, FIRST);
    }
}

#[test]
fn a_program_fault_preserves_the_holders_source_order_on_its_worker() {
    let (mut core, limits) = untooled_fixture();
    let mut direct = core.settings.configured().models[0].clone();
    direct.program = None;
    direct.name = b"direct".as_slice().into();
    direct.endpoint = 9;
    core.settings.configured_mut().models = Box::new([core.settings.configured().models[0].clone(), direct]);
    core.settings.configured_mut().endpoints = Box::new([
        core.settings.configured().endpoints[0].clone(),
        EndpointFacts { providers: Box::new([1]), direct: Box::new([1]), number: 9, dialect: 1, program: None },
    ]);
    core.fleet = placement_fleet(&core, &limits);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    drop(step(
        &mut core,
        &env,
        CoreEvent::Fleet(fleet::Event::Sources { sources: Box::new([SourceName::new(b"personal").unwrap()]) }),
    ));
    host_with_logins(
        &mut core,
        &limits,
        FIRST,
        &[b"scripted", b"direct"],
        Box::new([login(b"personal", LoginState::Usable)]),
    );
    assert_eq!(core.run_choice(OPEN_TASK).unwrap().accounts[0].source, PERSONAL_SOURCE);
    drop(step_answer(&mut core, &env, untooled_answer(OPEN_ATTEMPT)));
    let choice = core.run_choice(OPEN_TASK).unwrap();
    assert_eq!((choice.placement.channel, choice.accounts[0].source), (FIRST, 1));
    assert_eq!(core.run_choice(TASK).unwrap().accounts[0].source, PERSONAL_SOURCE);
}

#[test]
fn a_settling_core_leaves_a_waiting_attempt_unplaced_after_a_slot_frees() {
    let (mut core, limits) = ready(false);
    make_task(&mut core, &limits, 2);
    let choice = core.run_choice(2).expect("the second claim chose its host while it was free");
    let placement = choice.placement;
    send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(FIRST), task: 2 });
    send_task(
        &mut core,
        &limits,
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            offered: tasks::Reasons::ALL,
            reasons: tasks::Reasons::FIRST,
            reply_to: ReplyTo::new(FIRST),
            task: 2,
            attempt: 12,
            resumed: false,
            budget: 10,
            account: Some(0),
            writes: Box::new([]),
        },
    );
    assert_eq!(core.tasks.task(2).unwrap().phase, tasks::Phase::Active(tasks::Active::Claimed { attempt: 12 }));
    let mut proof = RunProof::claimed(2, 12, 12, None, placement.kind);
    proof.accounts = choice.accounts;
    proof.placement = Some(placement.channel);
    core.runs.seed_proof(2, proof);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let fleet_env = env.with(limits.fleet);
    let mut out = Queue::uncapped();
    // Both claims preceded placement, so the second is already queued when the
    // first occupies their checked host's only slot.
    for (run, attempt) in [(1, 11), (2, 12)] {
        fleet::step(
            &mut core.fleet,
            &fleet_env,
            fleet::Event::Start {
                placement: Some(placement),
                version: fleet::Version { charter: 1, revision: 1 },
                grants: Box::new([]),
                reply_to: ReplyTo::new(Token::new(attempt)),
                run: Token::new(run),
                attempt: Token::new(attempt),
                workstream: run,
                kinds: fleet::Kinds::Workers,
                assignment: fleet::Assignment { turns: Token::new(run), answered: Token::new(run) },
            },
            &mut out,
        );
    }
    fleet::resume(&mut core.fleet, &fleet_env, true, &mut out);
    assert!(
        out.iter()
            .any(|request| { if let fleet::Request::Assign { run, .. } = request { run.raw() == 1 } else { false } })
    );
    while out.pop().is_some() {}
    drop(step(&mut core, &env, CoreEvent::Application(application::In::Settling)));
    for event in [
        fleet::Event::Answer {
            channel: placement.channel,
            run: Token::new(1),
            attempt: Token::new(11),
            answer: fleet::Answer::Ended,
            terminal: terminal_fixture(fleet::Outcome::End(tasks::End::Parked)),
        },
        fleet::Event::Acknowledge { run: Token::new(1), attempt: Token::new(11) },
    ] {
        fleet::step(&mut core.fleet, &fleet_env, event, &mut out);
    }
    let resumed = resume_fleet(&mut core, &env);
    assert!(resumed.is_empty(), "neither Assign nor Placed is routed for the waiting attempt: {resumed:?}");
    assert!(!core.fleet.ready_to_resume(false), "the root need not spin on held placement");
    // The claim still fits its checked host. Nothing discarded the queued attempt.
    fleet::resume(&mut core.fleet, &fleet_env, true, &mut out);
    assert!(
        out.iter()
            .any(|request| { if let fleet::Request::Assign { run, .. } = request { run.raw() == 2 } else { false } })
    );
}

#[test]
fn account_wait_counts_from_the_later_source_reset_or_retry() {
    use crate::{AtBound, Bound, Wait, WaitKind, WaitObject};
    use tasks::EscalationHolder;
    let (mut core, limits) = ready(false);
    suspended_on_second(&mut core, &limits);
    let mut row = core.tasks.task(TASK).unwrap().clone();
    row.phase_since = Wall::from_nanos(10);
    let reset = Wall::from_nanos(100);
    let mut expected = Wait {
        task: TASK,
        kind: WaitKind::Account,
        since: row.phase_since,
        object: WaitObject::Run(TaskRunWait::Account {
            account: Some(0),
            source: Some(1),
            why: TaskWaitWhy::Source(TaskSourceState::Limited { until: None }),
        }),
        bound: Bound::At { at: plus(row.phase_since, limits.waits.account), then: AtBound::Hold },
        hears: Some(EscalationHolder::Person(1)),
        deferral: None,
    };
    account(&mut core, &limits, accounts::Event::Limited { account: 1, reset: None });
    let projection = crate::runs::waits::read(&core, &limits, &row);
    assert_eq!(projection.waits.first, Some(expected.clone()));
    assert_eq!(projection.on, WaitsOn::Nothing);
    // An indefinite hold deliberately outlasts a later reset, so use a fresh source.
    let (mut core, limits) = ready(false);
    suspended_on_second(&mut core, &limits);
    account(
        &mut core,
        &limits,
        accounts::Event::Limited { account: 1, reset: Some(Time::from_nanos(reset.as_nanos())) },
    );
    expected.object = WaitObject::Run(TaskRunWait::Account {
        account: Some(0),
        source: Some(1),
        why: TaskWaitWhy::Source(TaskSourceState::Limited { until: Some(reset) }),
    });
    expected.bound = Bound::At { at: plus(reset, limits.waits.account), then: AtBound::Hold };
    assert_eq!(crate::runs::waits::read(&core, &limits, &row).waits.first, Some(expected.clone()));
    row.phase = tasks::Phase::Active(tasks::Active::BackingOff { until: reset });
    row.agent_mut().expect("agent fixture").kept_account = Some(0);
    expected.object = WaitObject::Run(TaskRunWait::Account {
        account: Some(0),
        source: None,
        why: TaskWaitWhy::Source(TaskSourceState::Later { until: Some(reset) }),
    });
    assert_eq!(crate::runs::waits::read(&core, &limits, &row).waits.first, Some(expected));
}

#[test]
fn the_bound_alarm_counts_two_hours_from_an_unmoved_account_reset() {
    let (mut core, limits) = ready(false);
    core.lifecycle.set_opened_for_test(true);
    suspended_on_second(&mut core, &limits);
    let reset = Duration::from_secs(3_600).as_nanos();
    let start = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    crate::runs::waits::alarm::restore(&mut core);
    drop(step(
        &mut core,
        &start,
        CoreEvent::Account(accounts::Event::Limited { account: 1, reset: Some(Time::from_nanos(reset)) }),
    ));
    let at = reset + Duration::from_secs(2 * 3_600).as_nanos();
    assert_eq!(core.inspection_wait_bound(TASK), Some(Time::from_nanos(at)));
    // The account owner may make the wait move when it checks that reset.
    // Keep its input unchanged here and step only the bound alarm.
    for nanos in [at - 1, at] {
        let env = Env { now: Time::from_nanos(nanos), wall: Wall::from_nanos(nanos), limits };
        let _out = fire(&mut core, &env, Timer::WaitBounds);
        let row = core.tasks.task(TASK).unwrap();
        if nanos == at {
            let tasks::Phase::Held { why: tasks::Hold::Waited, source: Some(source), .. } = &row.phase else {
                panic!("{:?}", row.phase)
            };
            let tasks::HoldSource::Wait { words } = source.as_ref() else { panic!("{source:?}") };
            assert!(core::str::from_utf8(words).unwrap().contains("account 0 source 1: limited until"));
        } else {
            assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
        }
    }
}

#[test]
fn host_wait_counts_from_the_end_of_the_workers_suspension() {
    use crate::{AtBound, Bound, Wait, WaitKind, WaitObject};
    use tasks::EscalationHolder;
    let (mut core, limits) = ready(false);
    suspended_on_second(&mut core, &limits);
    fleet_event(&mut core, &limits, Wall::EPOCH, fleet::Event::Lost { channel: SECOND });
    core.fleet.reclaim();
    let row = core.tasks.task(TASK).unwrap();
    let expected = Wait {
        task: TASK,
        kind: WaitKind::Host,
        since: row.phase_since,
        object: WaitObject::Run(TaskRunWait::Worker { worker: 2, until: RESUME_UNTIL }),
        bound: Bound::At { at: plus(RESUME_UNTIL, limits.waits.host), then: AtBound::Hold },
        hears: Some(EscalationHolder::Person(1)),
        deferral: None,
    };
    assert_eq!(core.waits(TASK).first, Some(expected));
    assert_eq!(core.waits_on(&limits, TASK), WaitsOn::Nothing);
}

fn plus(wall: Wall, duration: Duration) -> Wall {
    Wall::from_nanos(wall.as_nanos().checked_add(duration.as_nanos()).unwrap())
}
