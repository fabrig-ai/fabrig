//! Start opening and phase discipline (jig/docs/design/domain/engine/restart.md).

pub(in crate::tests) mod connectors;
mod delegation;
pub(in crate::tests) mod inbox;
pub(in crate::tests) mod links;
pub(in crate::tests) mod projections;
pub(in crate::tests) mod restore;
pub(in crate::tests) mod rows;
pub(in crate::tests) mod runs;
pub(in crate::tests) mod settings;

use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::tests::new_core;
use crate::{
    Key, Output, Write,
    start::{Action, Failure, Phase, SweepInput},
    tests::{Core, Env, Queue, Time, Wall, config, limits, tasks},
};
use jig_domain_people as people;

struct Entrance {
    name: &'static str,
    input: fn(&mut Core, &Env<crate::Limits>),
}

fn call_key() -> crate::CallKey {
    crate::CallKey { task: 1, attempt: 1, completion: 1, position: 0 }
}

fn proof() -> crate::RunProof {
    crate::RunProof {
        kept_part: 0,
        output: None,
        worker: None,
        charter: None,
        task: 1,
        attempt: 1,
        conversation: 1,
        endpoint: None,
        credentials: Box::new([]),
        accounts: Box::new([]),
        placement: None,
        account_failure: None,
        account_terminal: false,
        window: None,
        crossed: false,
        host: jig_domain_fleet::HostKind::Engine,
        offered: None,
        outstanding: Box::new([]),
        holding_offers: Box::new([]),
        turn: None,
        terminal: None,
    }
}

fn transcript() -> crate::Transcript {
    crate::Transcript {
        cut: false,
        window: None,
        closed: false,
        moved: false,
        loaded: false,
        previous_attempt: 1,
        last: None,
        from: 1,
        bytes: 0,
        kept: 0,
        texts: Queue::uncapped(),
        text_bytes: 0,
        text_kept: 0,
        turns: Queue::uncapped(),
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table audits every public operational entrance")]
fn every_operational_entrance_consumes_input() {
    use skein_lib::Token;
    let cases = [
        Entrance {
            name: "reserve_connector_call",
            input: |core, _| {
                assert!(core.reserve_connector_call(call_key()));
            },
        },
        Entrance {
            name: "reserve_connector_subscription",
            input: |core, _| {
                assert!(core.reserve_connector_subscription(Token::new(1), call_key(), 1, 1, 1).is_some());
            },
        },
        Entrance {
            name: "remember_unpriced_terminal",
            input: |core, _| {
                core.runs.seed_proof(1, proof());
                core.remember_unpriced_terminal(Token::new(1), Token::new(1), tasks::End::Parked);
            },
        },
        Entrance {
            name: "record_call",
            input: |core, _| {
                assert!(core.calls.reserve_call(call_key(), crate::CallHolder::Routed));
                core.record_call(call_key(), crate::CallPart::Controlled);
            },
        },
        Entrance {
            name: "retire_calls",
            input: |core, _| {
                let _retired = core.retire_calls(1, 1, 1, 1);
            },
        },
        Entrance {
            name: "restore_policy",
            input: |core, env| {
                let _begin = core.start_begin(false, env.wall);
                let configured = config(41);
                let value = crate::admission::policy::snapshot(&configured.seed_projects[0].policy.policy, &[], &[])
                    .expect("bounded policy");
                let _accepted = core.restore_policy(&env.limits, 1, Box::from("Project 1"), value);
            },
        },
        Entrance {
            name: "restore_resource_role",
            input: |core, env| {
                let name = tasks::Name { connector: 1, path: Box::new([Box::from(b"resource".as_slice())]) };
                let _accepted =
                    core.restore_resource_role(env, 1, name, crate::effects::connector::ResourceRole::Context);
            },
        },
        Entrance {
            name: "census",
            input: |core, env| {
                let _begin = core.start_begin(false, env.wall);
                finish_core_load(core, env, &mut Queue::uncapped());
                let _census = core.census(&env.limits);
            },
        },
        Entrance {
            name: "settings_restored",
            input: |core, env| {
                assert!(core.settings_restored(env));
            },
        },
        Entrance {
            name: "refuse_settings",
            input: |core, _| {
                let _refused = core.refuse_settings(malformed_rules());
            },
        },
        Entrance {
            name: "decide_named_call",
            input: |core, _| {
                assert!(!core.decide_named_call(call_key(), crate::CallPart::Controlled));
            },
        },
        Entrance {
            name: "person_message",
            input: |core, env| {
                let _refused = core.person_message(
                    &env.limits,
                    crate::PersonMessage {
                        request: Token::new(1),
                        person: 1,
                        project: 1,
                        task: 1,
                        question: None,
                        words: Box::new([]),
                        at: env.wall,
                    },
                );
            },
        },
        Entrance {
            name: "person_task",
            input: |core, _| {
                let _refused = core.person_task(
                    crate::routing::party::dispatch::Party {
                        request: Token::new(1),
                        person: 1,
                        project: 1,
                        role: None,
                    },
                    crate::admission::person_task::Action::Take { task: 1 },
                );
            },
        },
        Entrance { name: "lost_channel", input: |core, env| core.lost_channel(env, Token::new(1)) },
        Entrance {
            name: "adopt",
            input: |core, env| {
                core.runs.seed_proof(1, proof());
                core.adopt(env, 1, 1, 0);
            },
        },
        Entrance {
            name: "goal_refused",
            input: |core, _| {
                let _route = core.goal_refused(Token::new(1), tasks::Refusal::Unknown);
            },
        },
        Entrance {
            name: "person_proposed",
            input: |core, _| {
                let token = core
                    .flights
                    .fly_goal(Token::new(1), crate::GoalRoute::Offering { proposal: 1, to: 1, stubs: Box::new([]) });
                let _route = core.person_proposed(token, 1);
            },
        },
        Entrance {
            name: "person_proposal_decided",
            input: |core, env| {
                let token = core
                    .flights
                    .fly_goal(Token::new(1), crate::GoalRoute::Deciding { proposer: 1, proposal: 1, by: 1 });
                let _route = core.person_proposal_decided(token, 1, 1, tasks::ProposalOutcome::Accepted, env.wall);
            },
        },
        Entrance {
            name: "task_proposal_decided_for_person",
            input: |core, env| {
                let _route = core.task_proposal_decided_for_person(
                    Token::new(1),
                    1,
                    1,
                    tasks::ProposalOutcome::Accepted,
                    env.wall,
                    crate::PersonProposalRoute::Deciding {
                        request: Token::new(1),
                        proposer: 1,
                        proposal: 1,
                        by: 1,
                        moved: None,
                        given: None,
                    },
                );
            },
        },
        Entrance {
            name: "notice",
            input: |core, env| {
                let _notice = core.notice(1, 1, 1, tasks::NoticeState::Done, Box::new([]), env.wall);
            },
        },
        Entrance {
            name: "notice_timer",
            input: |core, env| {
                let _notice = core.notice_timer(1, 1, env.wall);
            },
        },
        Entrance {
            name: "sent",
            input: |core, env| {
                let request = Token::new(1);
                let request =
                    core.flights.fly(crate::routing::flight::Flight::Saying { request, task: 1, question: None });
                let word = tasks::Word {
                    forced: false,
                    number: 1,
                    from: tasks::Party::Person(1),
                    kind: tasks::MessageKind::Words,
                    words: Box::new([]),
                    at: env.wall,
                    hits: 1,
                    eligible: false,
                    each: false,
                    passed: None,
                };
                let _route = core.sent(request, 1, &word, env.limits.tasks.inbox_messages, env.limits.tasks.tasks);
            },
        },
        Entrance {
            name: "repair_seed",
            input: |core, _| {
                let _seed = core.repair_seed(1);
            },
        },
        Entrance {
            name: "connector_adopt_parties",
            input: |core, env| {
                let _seed = core.connector_adopt_parties(&env.limits.people, 1, 1, Box::new([]));
            },
        },
        Entrance {
            name: "connector_news",
            input: |core, env| {
                let _news = core.connector_news(1, 1, tasks::NewsClass::Dropped, false, Box::new([]), env.wall);
            },
        },
        Entrance { name: "begin_transcript", input: |core, _| core.begin_transcript(1, 1, None) },
        Entrance {
            name: "append_transcript",
            input: |core, env| {
                core.runs.seed_transcript(1, transcript());
                let _accepted = core.append_transcript(
                    1,
                    crate::TurnRecord {
                        opens_window: true,
                        task: 1,
                        attempt: 1,
                        turn: 1,
                        spent: 0,
                        read: None,
                        at: env.wall,
                        transcript: Box::new([]),
                    },
                    None,
                );
            },
        },
        Entrance { name: "touch_party", input: |core, _| core.touch_party(1) },
        Entrance { name: "touch_settings", input: |core, _| core.touch_settings() },
        Entrance { name: "touch_deployment", input: |core, _| core.touch_deployment() },
        Entrance {
            name: "step",
            input: |core, env| {
                let _out = crate::routing::step_store(core, env, crate::engine::store::In::Fill { bytes: 0 });
            },
        },
        Entrance {
            name: "want_accounts",
            input: |core, env| {
                let _out = crate::routing::want_accounts(core, env);
            },
        },
        Entrance {
            name: "resume_fleet",
            input: |core, env| {
                let _out = crate::routing::resume_fleet(core, env);
            },
        },
        Entrance {
            name: "fire",
            input: |core, env| {
                let _out = crate::routing::fire(core, env, crate::Timer::Brief);
            },
        },
        Entrance {
            name: "finish_decision",
            input: |core, env| {
                let _out = crate::finish_decision(core, env);
            },
        },
        Entrance {
            name: "start_begin",
            input: |core, env| {
                step_phase(core.start_begin(false, env.wall), Phase::LoadCore);
            },
        },
        Entrance {
            name: "start_done",
            input: |core, env| {
                let _begin = core.start_begin(false, env.wall);
                finish_core_load(core, env, &mut Queue::uncapped());
            },
        },
        Entrance {
            name: "start_sweep",
            input: |core, env| {
                let _begin = core.start_begin(false, env.wall);
                let mut out = Queue::uncapped();
                through_link(core, env, &mut out);
                step_phase(core.start_sweep(env, SweepInput::Finished, &mut out), Phase::Switch);
            },
        },
        Entrance {
            name: "start_resume",
            input: |core, env| {
                let _begin = core.start_begin(false, env.wall);
                let mut out = Queue::uncapped();
                through_link(core, env, &mut out);
                let _switch = core.start_sweep(env, SweepInput::Finished, &mut out);
                let _wires = core.start_done(env, Phase::Switch, &mut out);
                let Action::Commit(token) = core.start_done(env, Phase::Wires, &mut out) else {
                    panic!("Wires requires release")
                };
                step_phase(core.start_resume(env, token, &mut out), Phase::AdoptRuns);
            },
        },
        Entrance {
            name: "start_refuse",
            input: |core, env| {
                let _begin = core.start_begin(false, env.wall);
                let _refused = core.start_refuse(Failure::ProjectPolicy { project: 1 });
            },
        },
        Entrance {
            name: "start_missing",
            input: |core, env| {
                let _begin = core.start_begin(false, env.wall);
                core.start_missing(Key::Core(crate::CoreKey::RunProof(1)), Key::Tasks(tasks::Key::Live(1)));
            },
        },
    ];
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
    for case in cases {
        let mut core = new_core(config(41), &env.limits).expect("valid core configuration");
        (case.input)(&mut core, &env);
        assert!(core.lifecycle.script().consumed(), "{} consumes even refused or empty input", case.name);
    }
}

#[test]
fn queries_drains_and_configuration_leave_start_open() {
    let limits = limits();
    let mut core =
        new_core(crate::Config { person_answers: true, ..config(41) }, &limits).expect("valid core configuration");
    assert_eq!(core.effect_deadline(), None);
    assert_eq!(core.start_phase(), None);
    assert_eq!(core.start_failure(), None);
    let _due = core.due(Time::ZERO, Wall::EPOCH);
    core.drain_facts(&limits);
    core.reclaim();
    step_phase(core.start_begin(false, Wall::EPOCH), Phase::LoadCore);
}

#[test]
fn actual_stored_call_capacity_keeps_its_key() {
    let limits = limits();
    let mut core = new_core(config(41), &limits).expect("valid core configuration");
    let _begin = core.start_begin(false, Wall::EPOCH);
    let capacity = limits.call_records;
    for task in 1..=u64::from(capacity) {
        assert!(core.restore_call(
            crate::CallKey { task, attempt: 1, completion: 1, position: 0 },
            crate::CallPart::Controlled
        ));
    }
    let key = crate::CallKey { task: u64::from(capacity) + 1, attempt: 1, completion: 1, position: 0 };
    assert!(!core.restore_call(key, crate::CallPart::Controlled));
    assert_eq!(
        core.start_failure(),
        Some(Failure::LiveSet {
            set: crate::start::LiveSet::Calls,
            key: Key::Core(crate::CoreKey::Call(key)),
            held: u64::from(capacity) + 1,
            limit: u64::from(capacity),
        })
    );
}

#[test]
fn actual_account_outputs_wait_for_wires_release() {
    let limits = limits();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut core = new_core(config(41), &limits).expect("valid core configuration");
    let _begin = core.start_begin(false, env.wall);
    super::restore_key_account(&mut core, &limits, 1, 2, 1);
    let mut child = Queue::uncapped();
    jig_domain_accounts::step(
        &mut core.accounts,
        &env.with(limits.accounts),
        jig_domain_accounts::Event::Restore { record: jig_domain_accounts::Stored::Next { number: 3 } },
        &mut child,
    );
    assert!(child.is_empty());
    let mut out = Queue::uncapped();
    through_link(&mut core, &env, &mut out);
    expect_settings_restored(&core, &mut out);
    assert!(out.is_empty());
    assert!(!core.lifecycle.script().held().is_empty());
    step_phase(core.start_sweep(&env, SweepInput::Finished, &mut out), Phase::Switch);
    step_phase(core.start_done(&env, Phase::Switch, &mut out), Phase::Wires);
    let Action::Commit(token) = core.start_done(&env, Phase::Wires, &mut out) else {
        panic!("Wires waits for release")
    };
    assert!(out.is_empty());
    step_phase(core.start_resume(&env, token, &mut out), Phase::AdoptRuns);
    let mut signing = false;
    let mut component = false;
    for _ in 0..out.len() {
        let request = out.pop().expect("released account output");
        if let Output::Port(Request::Now(now)) = request {
            #[expect(clippy::wildcard_enum_match_arm, reason = "the fixture asserts the two account startup outputs")]
            match now {
                Peer::Account(jig_domain_accounts::Request::Signing(jig_domain_accounts::Signing::Restore {
                    source,
                    ..
                })) => {
                    assert_eq!(source, 2);
                    signing = true;
                }
                Peer::Account(jig_domain_accounts::Request::Component(jig_domain_accounts::ToComponent::Want {
                    account,
                })) => {
                    assert_eq!(account, 2);
                    component = true;
                }
                _ => {}
            }
        }
    }
    assert!(signing && component);
    assert!(core.lifecycle.script().held().is_empty());
}

mod stopping;

fn step_phase(action: Action, phase: Phase) {
    match action {
        Action::Step(found) => assert_eq!(found, phase),
        Action::Commit(_) | Action::Idle | Action::Refused(_) => panic!("expected phase step"),
    }
}

fn through_link(core: &mut Core, env: &Env<crate::Limits>, out: &mut Queue<Output>) {
    finish_core_load(core, env, out);
    let connectors = Box::<[u16]>::from(core.config.connectors());
    let mut phase = Phase::LoadInbox;
    for connector in connectors {
        let next = Phase::RestoreConnector { connector };
        step_phase(core.start_done(env, phase, out), next);
        phase = next;
    }
    step_phase(core.start_done(env, phase, out), Phase::Link);
    step_phase(core.start_done(env, Phase::Link, out), Phase::Sweep);
}

fn expect_settings_restored(core: &Core, out: &mut Queue<Output>) {
    let Some(Output::Port(Request::Now(Peer::Application(application::Out::SettingsRestored {
        revision,
        kept,
        unnamed,
        ..
    })))) = out.pop()
    else {
        panic!("link reports the restored settings to the application");
    };
    assert_eq!(revision, core.settings.current().newest());
    assert_eq!(kept, core.settings_kept());
    assert_eq!(unnamed.as_ref(), core.settings_unnamed());
}

#[test]
fn every_start_reaches_switch_and_waits_for_wires() {
    let limits = limits();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    for pending in [false, true] {
        for connectors in [Box::<[u16]>::from([]), Box::from([1, 2])] {
            let mut configured = config(41);
            configured.connectors = connectors;
            configured.grants = Box::new([]);
            let mut core = new_core(configured, &limits).expect("valid core configuration");
            let mut out = Queue::uncapped();
            step_phase(core.start_begin(pending, env.wall), Phase::LoadCore);
            through_link(&mut core, &env, &mut out);
            expect_settings_restored(&core, &mut out);
            step_phase(core.start_sweep(&env, SweepInput::Finished, &mut out), Phase::Switch);
            step_phase(core.start_done(&env, Phase::Switch, &mut out), Phase::Wires);
            let Action::Commit(token) = core.start_done(&env, Phase::Wires, &mut out) else {
                panic!("Wires waits for release")
            };
            assert_eq!(core.start_phase(), Some(Phase::Wires));
            assert!(!core.people.ready());
            assert!(out.is_empty());
            step_phase(core.start_resume(&env, token, &mut out), Phase::AdoptRuns);
            assert!(core.people.ready());
        }
    }
}

#[test]
fn core_owned_people_rows_survive_sweep() {
    let limits = limits();
    let configured = config(41);
    let value = crate::admission::policy::snapshot(&configured.seed_projects[0].policy.policy, &[], &[])
        .expect("bounded policy");
    let stored = [
        people::Stored::Policy { project: 1, name: Box::from("Project 1"), value },
        people::Stored::EndedRead { task: 2, party: 1, through: 0 },
    ];
    let mut core = new_core(configured, &limits).expect("valid core configuration");
    let env = Env { now: Time::ZERO, wall: Wall::from_nanos(10), limits };
    let mut out = Queue::uncapped();
    step_phase(core.start_begin(false, env.wall), Phase::LoadCore);
    through_link(&mut core, &env, &mut out);
    expect_settings_restored(&core, &mut out);
    for row in stored {
        assert_eq!(core.restore(&env, crate::Record::People(row)), crate::Restore::Swept);
        match core.start_sweep(&env, SweepInput::Next, &mut out) {
            Action::Idle => {}
            Action::Step(_) | Action::Commit(_) | Action::Refused(_) => panic!("core-owned row remains stored"),
        }
        assert!(out.is_empty());
        assert_eq!(core.start_phase(), Some(Phase::Sweep));
    }
    step_phase(core.start_sweep(&env, SweepInput::Finished, &mut out), Phase::Switch);
    assert!(out.is_empty());
}

#[test]
fn frozen_expiry_resumes_after_cleanup() {
    let limits = limits();
    let mut core = new_core(config(41), &limits).expect("valid core configuration");
    let mut env = Env { now: Time::ZERO, wall: Wall::from_nanos(10), limits };
    let mut out = Queue::uncapped();
    step_phase(core.start_begin(false, env.wall), Phase::LoadCore);
    let row = people::Stored::SignIn { number: 7, person: 99, expires: Wall::from_nanos(5) };
    let mut child = Queue::uncapped();
    people::step(
        &mut core.people,
        &env.with(limits.people),
        people::Event::Restore { record: row.clone() },
        &mut child,
    );
    assert!(child.is_empty());
    through_link(&mut core, &env, &mut out);
    expect_settings_restored(&core, &mut out);
    env.wall = Wall::EPOCH;
    assert_eq!(core.restore(&env, crate::Record::People(row)), crate::Restore::Swept);
    let Action::Commit(token) = core.start_sweep(&env, SweepInput::Next, &mut out) else {
        panic!("expired row commits")
    };
    let Some(Output::Port(Request::Write(Write::Erase(key)))) = out.pop() else { panic!("expected expiry erase") };
    assert_eq!(key, Key::People(people::Key::SignIn(7)));
    assert!(out.is_empty());
    step_phase(core.start_resume(&env, token, &mut out), Phase::Sweep);
    assert!(out.is_empty());
    assert_eq!(core.start_phase(), Some(Phase::Sweep));
}

#[test]
fn first_external_missing_link_stops_before_sweep() {
    let limits = limits();
    let mut core = new_core(config(41), &limits).expect("valid core configuration");
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    let _begin = core.start_begin(false, env.wall);
    let record = Key::Tasks(tasks::Key::Live(1));
    let target = Key::People(people::Key::Person(99));
    core.start_missing(record.clone(), target.clone());
    core.start_missing(Key::Tasks(tasks::Key::Live(2)), Key::People(people::Key::Person(98)));
    assert_eq!(core.lifecycle.script().missing(), Some(&(record.clone(), target.clone())));
    finish_core_load(&mut core, &env, &mut out);
    let mut previous = Phase::LoadInbox;
    for connector in Box::<[u16]>::from(core.config.connectors()) {
        let next = Phase::RestoreConnector { connector };
        step_phase(core.start_done(&env, previous, &mut out), next);
        previous = next;
    }
    step_phase(core.start_done(&env, previous, &mut out), Phase::Link);
    let Action::Refused(failure) = core.start_done(&env, Phase::Link, &mut out) else { panic!("missing link refuses") };
    assert_eq!(failure, Failure::Link { record, linked: crate::start::Linked::Record(target) });
}

#[test]
fn begin_starts_before_the_people_lifecycle_input() {
    let limits = limits();
    for pending in [false, true] {
        let mut core = new_core(config(41), &limits).expect("valid core configuration");
        step_phase(core.start_begin(pending, Wall::EPOCH), Phase::LoadCore);
        assert_eq!(core.start_phase(), Some(Phase::LoadCore));
        assert_eq!(core.start_failure(), None);
    }
}

#[test]
fn first_failure_is_sticky() {
    let limits = limits();
    let mut core = new_core(config(41), &limits).expect("valid core configuration");
    let _begin = core.start_begin(false, Wall::EPOCH);
    let first = Failure::ProjectPolicy { project: 1 };
    for failure in [first.clone(), Failure::ProjectPolicy { project: 2 }] {
        match core.start_refuse(failure) {
            Action::Refused(found) => assert_eq!(found, first),
            Action::Step(_) | Action::Commit(_) | Action::Idle => panic!("expected first refusal"),
        }
    }
    assert_eq!(core.start_failure(), Some(first));
}

pub(super) fn worker_table(request: &Output) {
    match request {
        Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
        Output::Port(Request::Now(now))
            if let Peer::Application(application::Out::Workers(_) | application::Out::Providers(_)) = *now => {}
        Output::Port(
            Request::Write(_) | Request::Now(_) | Request::Held(_) | Request::Ask(..) | Request::AskDecided(..),
        )
        | Output::Host(_) => {
            panic!("only startup settings tables precede the startup commit: {request:?}")
        }
    }
}

fn finish_core_load(core: &mut Core, env: &Env<crate::Limits>, out: &mut Queue<Output>) {
    match core.start_done(env, Phase::LoadCore, out) {
        Action::Commit(token) => {
            while let Some(request) = out.pop() {
                match request {
                    Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
                    Output::Port(
                        Request::Write(_)
                        | Request::Now(Peer::Application(
                            application::Out::Catalogue { .. }
                            | application::Out::Workers(_)
                            | application::Out::Providers(_),
                        )),
                    ) => {}
                    Output::Port(Request::Now(_) | Request::Ask(..) | Request::AskDecided(..) | Request::Held(_))
                    | Output::Host(_) => {
                        panic!("seed commit contains only writes and startup snapshots")
                    }
                }
            }
            step_phase(core.start_resume(env, token, out), Phase::LoadInbox);
        }
        action @ (Action::Step(_) | Action::Idle | Action::Refused(_)) => step_phase(action, Phase::LoadInbox),
    }
}

fn malformed_rules() -> crate::settings::Failure {
    crate::settings::Failure {
        setting: crate::settings::Setting::Rules,
        fault: crate::settings::Fault::Shape,
        detail: None,
    }
}
