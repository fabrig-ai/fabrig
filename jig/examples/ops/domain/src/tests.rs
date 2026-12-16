//! Entry-point checks for the reference journal and routes.

use jig_domain_core::test_access;
mod fixtures;
mod host_tools;
mod start;
use crate::{Config, Domain, Event, Limits, ObservabilityOutput, Output, Store, release, step, try_step};
use alloc::boxed::Box;
use jig_domain_accounts as accounts;
use jig_domain_core as core;
use jig_domain_core::engine::{Peer, application};
use jig_domain_core::engine::{host as port, store as engine_store};
use jig_domain_link as host;
use jig_domain_link::{Form, Scheme};
use jig_ops_domain_infrastructure as infrastructure;
use jig_ops_domain_observability as observability;
use skein_lib::{Duration, Env, List, Queue, Time, Token, Wall};

fn fixture() -> (Domain, Env<Limits>) {
    fixture_with_commits(1)
}

fn fixture_with_commits(commits: u32) -> (Domain, Env<Limits>) {
    let (config, limits) = fixture_configuration(commits);
    (
        Domain::new(config, &limits).expect("fixture core configuration"),
        Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
    )
}

pub(crate) fn fixture_configuration(commits: u32) -> (Config, Limits) {
    let mut core_limits = jig_test_profile::limits().engine;
    core_limits.fleet.engine_slots = 1;
    core_limits.tasks.hold_kinds = 3;
    let policy = crate::Policy::reference();
    core_limits.brief.gather = policy.brief_timeout;
    let limits = Limits {
        policy,
        engine: core_limits,
        infrastructure: fixtures::infrastructure_limits(),
        observability: fixtures::limits(),
        charter_bytes: 65536,
        charter: smith_charter::v5::CEILINGS,
        endpoints: 1,
        release: 128,
        watermark: crate::default_watermark(commits, 128),
        routes: 256,
    };
    let mut config = Config {
        environment_closed_reason: crate::ENVIRONMENT_CLOSED_REASON.into(),
        environment_close_grace: crate::ENVIRONMENT_CLOSE_GRACE,
        tools: fixtures::tools(Duration::from_secs(30)),
        core: jig_test_profile::config(17).core,
        triage_templates: Box::new([]),
        lead_templates: Box::new([]),
        backend: infrastructure::Backend::OperationIds,
        charter_endpoints: Box::new([jig_protocol_charter::EndpointName {
            number: 1,
            dialect: 3,
            name: Box::from(&b"fake"[..]),
        }]),
    };
    config.core.own_worker = Some(1);
    config.core.defaults.workers[0].digest = None;
    config.core.defaults.charters[0].hosts = jig_domain_fleet::Kinds::Engine;
    (config, limits)
}

fn take(domain: &mut Domain, env: &Env<Limits>) -> Box<[Output]> {
    let mut out = Queue::with_capacity(256);
    release(domain, env, &mut out);
    let mut values = List::with_capacity(256);
    while let Some(value) = out.pop() {
        // These reports are not delivered to any peer in this fixture.
        use application::Out as A;
        use port::Assemble as H;
        if let Output::Jig(
            Peer::Application(
                A::BriefFailed { .. }
                | A::Workers(_)
                | A::Providers(_)
                | A::SettingsRestored { .. }
                | A::SettingsBrought(_)
                | A::RunSettingsRefused { .. }
                | A::SettingsHead { .. }
                | A::CaughtUp { .. }
                | A::FundingPolicy { .. }
                | A::SoleOwner { .. }
                | A::FundingPeriod { .. }
                | A::Status { .. }
                | A::Catalogue { .. }
                | A::RequestRefused { .. },
            )
            | Peer::Hosting(
                H::Dropped { .. } | H::ProofRestored { .. } | H::ProofDropped { .. } | H::CallRoomRefused { .. },
            ),
        ) = &value
        {
            continue;
        }
        values.push(value).unwrap();
    }
    domain.reclaim();
    values.into_boxed()
}

fn name(task: u64) -> Event {
    Event::Infrastructure(infrastructure::Event::Names {
        project: 1,
        task,
        resources: Box::new([infrastructure::Resource::Service(fixtures::infra_service())]),
    })
}

fn pressure() -> Event {
    Event::Observability(observability::Event::Subscribe {
        task: 900,
        topic: observability::Topic::Alerts(fixtures::service()),
        wake_at: 5,
        keep_at: 1,
    })
}

// Rewriting one independent subscription adds a commit without growing the
// working set. Drain submissions, withholding every store answer.
fn fill_to_watermark(domain: &mut Domain, env: &Env<Limits>) -> Queue<u64> {
    let mut commits = Queue::uncapped();
    for _ in 0..=env.limits.watermark {
        if try_step(domain, env, pressure()).is_err() {
            return commits;
        }
        for output in take(domain, env) {
            if let Output::Commit { number, .. } = output {
                commits.push(number);
            }
        }
    }
    panic!("admission returns a pressure probe within watermark + 1 writing probes");
}

#[test]
fn admission_precedes_a_connectors_change_and_its_outputs_wait_for_the_commit() {
    const FIRST_COMMIT: u64 = 1;
    // The fixture watermark is 1 commit + 128 door outputs; retry adds one commit.
    const RETRY_COMMIT: u64 = 130;
    const SUBSCRIBER: u64 = 2;
    const ONCE: usize = 1;
    let (mut domain, env) = fixture();
    try_step(&mut domain, &env, name(1)).expect("first decision enters");
    let first = take(&mut domain, &env);
    match first.as_ref() {
        [Output::Commit { number: FIRST_COMMIT, .. }] => {}
        other => panic!("one commit: {other:?}"),
    }
    fill_to_watermark(&mut domain, &env);
    // An independent subscription starts new work, rather than injecting a
    // connector's Names continuation as the rejected probe.
    let event = Event::Observability(observability::Event::Subscribe {
        task: SUBSCRIBER,
        topic: observability::Topic::Alerts(fixtures::service()),
        wake_at: 5,
        keep_at: 1,
    });
    let event = try_step(&mut domain, &env, event).expect_err("new work waits at the watermark");
    let Event::Observability(observability::Event::Subscribe { task, topic, .. }) = &event else {
        panic!("the caller retains its original subscription")
    };
    assert_eq!(*task, SUBSCRIBER);
    assert_eq!(*topic, observability::Topic::Alerts(fixtures::service()));
    assert!(take(&mut domain, &env).is_empty(), "refusal changes no child and emits no output");
    try_step(&mut domain, &env, Event::Store(Store::Committed { number: FIRST_COMMIT, fill: 0 }))
        .expect("commit completion enters at the watermark");
    take(&mut domain, &env);
    try_step(&mut domain, &env, event).expect("the same owned input enters after drain");
    let retry = take(&mut domain, &env);
    let [Output::Commit { number, writes }] = retry.as_ref() else { panic!("retry commits before any system output") };
    assert_eq!(*number, RETRY_COMMIT);
    let mut subscriptions = 0_usize;
    for write in writes {
        if let crate::Write::Save(crate::Record::Observability(observability::Record::Subscription { task, .. })) =
            write
            && *task == SUBSCRIBER
        {
            subscriptions = subscriptions.checked_add(1).expect("one subscription record");
        }
    }
    assert_eq!(subscriptions, ONCE, "the refused event is admitted exactly once when retried");
    assert!(!writes.is_empty(), "the retried decision retains its writes");
}

#[test]
fn a_whole_party_input_gets_the_engines_reply() {
    use core::engine::party;
    use skein_lib::ReplyTo;
    let (mut domain, env) = fixture();
    step(&mut domain, &env, Event::Jig(core::Event::Store(engine_store::In::Opened { pending: false })));
    settle(&mut domain, &env);

    let reply = Token::new(73);
    let input = party::In::Whose { reply_to: ReplyTo::new(reply), sign_in: 999 };
    try_step(&mut domain, &env, Event::Jig(core::Event::Party(input))).expect("ordinary admission");
    let outputs = take(&mut domain, &env);
    let [Output::Jig(Peer::Party(party::Out::Reply { to, reply: jig_domain_people::Reply::Signer(None) }))] =
        outputs.as_ref()
    else {
        panic!("the engine answered the unknown sign-in: {outputs:?}");
    };
    assert_eq!(to, &ReplyTo::new(reply));
}

#[test]
fn a_mixed_decision_releases_by_peer_in_held_order() {
    use core::engine::{Resume, party};
    use jig_domain_contract as jig;
    use jig_ops_domain_connectors::{Connector, number};
    let (mut domain, env) = fixture();
    let resume = Resume(Token::new(5));
    let owner = jig::Connector(number(Connector::Infrastructure));
    let watcher = Token::new(7);
    let entry = 6;
    let mut decision = domain.journal.decide();
    let mut requests = Queue::uncapped();
    requests.push(core::Request::Write(engine_store::Write::Wires));
    requests.push(core::Request::Held(Peer::Resume(resume)));
    requests.push(core::Request::Held(Peer::Connector(owner, jig::Released::Make { entry })));
    requests
        .push(core::Request::Held(Peer::Party(party::Out::WatchEnded { watcher, why: jig_domain_views::End::Gone })));
    crate::route::engine_out(&mut domain, &mut decision, &mut requests, &mut Queue::uncapped());
    domain.journal.accept(decision);

    let before = take(&mut domain, &env);
    let [Output::Commit { number, .. }] = before.as_ref() else { panic!("only the commit leaves: {before:?}") };
    step(&mut domain, &env, Event::Store(Store::Committed { number: *number, fill: 0 }));
    let after = take(&mut domain, &env);
    let [
        Output::ToChild(first),
        Output::ToChild(second),
        Output::Jig(Peer::Party(party::Out::WatchEnded { watcher: sent, why: jig_domain_views::End::Gone })),
    ] = after.as_ref()
    else {
        panic!("two callbacks then the party output: {after:?}")
    };
    let Event::Jig(core::Event::Resume(value)) = **first else {
        panic!("the first callback resumes the engine");
    };
    assert_eq!(value, resume);
    let Event::Infrastructure(infrastructure::Event::Released(jig::Released::Make { entry: value })) = **second else {
        panic!("the second callback releases the connector entry");
    };
    assert_eq!(value, entry);
    assert_eq!(*sent, watcher);
    assert!(take(&mut domain, &env).is_empty());
}

fn held_project_made(project: u32) -> core::Request {
    core::Request::Held(Peer::Application(application::Out::ProjectMade {
        project,
        period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
    }))
}

#[test]
#[expect(clippy::too_many_lines, reason = "the fixture follows a single load across its held delivery")]
fn a_resumed_core_load_leaves_once_in_held_order() {
    use core::engine::{self, store};
    use jig_domain_contract::{ops, requests::ApplicationScope};
    use jig_domain_notes as notes;
    use jig_domain_people as people;
    use skein_lib::ReplyTo;

    const PROJECT: u32 = 1;
    let (mut domain, env) = fixture();
    step(&mut domain, &env, Event::Jig(core::Event::Store(engine_store::In::Opened { pending: false })));
    settle(&mut domain, &env);
    step(
        &mut domain,
        &env,
        Event::Jig(core::Event::Party(engine::party::In::SignIn {
            reply_to: ReplyTo::new(Token::new(1)),
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: 7_u64.to_be_bytes().into() },
                login: b"owner".as_slice().into(),
                name: b"Owner".as_slice().into(),
            },
            held: None,
            until: None,
        })),
    );
    let mut sign_in = None;
    for output in settle(&mut domain, &env) {
        if let Output::Jig(Peer::Party(engine::party::Out::Reply {
            reply: people::Reply::SignedIn { sign_in: number, .. },
            ..
        })) = output
        {
            sign_in = Some(number);
        }
    }
    step(
        &mut domain,
        &env,
        Event::Jig(core::Event::Party(engine::party::In::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(2)),
                    sign_in: sign_in.expect("project owner"),
                    key: [2; 16],
                },
                ApplicationScope::Project(PROJECT),
                ops::Op::RemoveProject { grace: None },
            )),
            carrying: None,
            models: Box::new([]),
        })),
    );
    crate::fire(&mut domain, &env, crate::Timer::Core(core::Timer::Advance));
    let mut scan = None;
    let deletion = settle(&mut domain, &env);
    for output in &deletion {
        if let Output::Jig(Peer::Store(store::Out::Load { load, range: store::Range::Read(range) })) = output
            && let core::reads::Scope::TaskSummaries = range.scope
        {
            assert!(scan.replace(*load).is_none(), "one task scan");
        }
    }
    let Some(scan) = scan else { panic!("project deletion scans for ended tasks first: {deletion:?}") };

    let mut full = env.with(env.limits);
    full.limits.engine.load_slots = 0;
    step(
        &mut domain,
        &full,
        Event::Jig(core::Event::Store(store::In::Loaded {
            load: scan,
            result: store::Answer::Rows(store::Rows::Read { rows: Box::new([]), next: None }),
        })),
    );
    let blocked = settle(&mut domain, &full);
    assert!(blocked.is_empty(), "the notes page waits for load room: {blocked:?}");

    // The deletion's phase writes are already durable. Bracket only the resumed load.
    let mut decision = domain.journal.decide();
    let mut out = Queue::uncapped();
    out.push(core::Request::Write(store::Write::Erase(core::Key::Notes(notes::Key::Entry { name: 1 }))));
    out.push(held_project_made(2));
    engine::fire(&mut domain.engine, &env.with(env.limits.engine), core::Timer::Advance, &mut out);
    out.push(held_project_made(3));
    crate::route::engine_out(&mut domain, &mut decision, &mut out, &mut Queue::uncapped());
    domain.journal.accept(decision);

    let before = take(&mut domain, &env);
    let [Output::Commit { number, .. }] = before.as_ref() else {
        panic!("nothing held leaves before the commit is durable");
    };
    step(&mut domain, &env, Event::Store(Store::Committed { number: *number, fill: 0 }));
    let released = take(&mut domain, &env);
    let [
        Output::Jig(Peer::Application(application::Out::ProjectMade {
            project: 2,
            period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
        })),
        Output::Jig(Peer::Store(store::Out::Load {
            range: store::Range::Notes(notes::Range::Project { project: PROJECT, after: None }),
            ..
        })),
        Output::Jig(Peer::Application(application::Out::ProjectMade {
            project: 3,
            period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
        })),
    ] = released.as_ref()
    else {
        panic!("one held load at its place: {released:?}");
    };
    assert!(take(&mut domain, &env).is_empty());
}

fn connector_read(token: Token) -> Event {
    const READ_BYTES: u32 = 128;
    Event::Observability(observability::Event::Read {
        token,
        read: observability::Read::Logs {
            service: fixtures::service(),
            window: observability::Window { from: 0, through: 1 },
            filter: Box::new([]),
            max_bytes: READ_BYTES,
        },
    })
}

#[test]
fn a_failed_commit_stops_the_reference_root_before_held_system_requests_leave() {
    let (mut domain, env) = fixture();
    step(
        &mut domain,
        &env,
        Event::Observability(observability::Event::Subscribe {
            task: 1,
            topic: observability::Topic::Alerts(fixtures::service()),
            wake_at: 5,
            keep_at: 1,
        }),
    );
    let values = take(&mut domain, &env);
    let Output::Commit { number, .. } = &values[0] else { panic!("subscription committed") };
    let number = *number;
    assert_eq!(values.len(), 1, "the fact read follows the subscription commit");
    step(&mut domain, &env, Event::Store(Store::Failed { number }));
    match take(&mut domain, &env).as_ref() {
        [Output::Stop] => {}
        other => panic!("stop: {other:?}"),
    }
    assert!(take(&mut domain, &env).is_empty());
    // Even an always-taken read must stop before touching a child; routing it
    // would attempt to use the stopped journal's door.
    try_step(&mut domain, &env, connector_read(Token::new(92))).expect("completion class still enters");
    assert!(try_step(&mut domain, &env, pressure()).is_err(), "new work is handed back after stop");
    assert!(take(&mut domain, &env).is_empty(), "a stopped journal moves no child");
}

#[test]
fn a_connector_read_answer_uses_the_door_and_makes_no_commit() {
    const READ: Token = Token::new(91);
    const INITIAL_COMMIT: u64 = 1;
    const COMMIT: u64 = 2;
    let (mut domain, env) = fixture();
    // Persist the fixture's initially dirty deployment counters first.
    try_step(&mut domain, &env, name(1)).expect("initial deployment write");
    take(&mut domain, &env);
    try_step(&mut domain, &env, Event::Store(Store::Committed { number: INITIAL_COMMIT, fill: 0 }))
        .expect("initial deployment durability");
    take(&mut domain, &env);
    // Admit the request before the unrelated write fills the backlog.
    try_step(&mut domain, &env, connector_read(READ)).expect("admit read request");
    match take(&mut domain, &env).as_ref() {
        [
            Output::Observability(ObservabilityOutput::Now(observability::Now::System(
                observability::SystemRequest::Read { .. },
            ))),
        ] => {}
        other => panic!("read request uses the door: {other:?}"),
    }
    try_step(&mut domain, &env, name(2)).expect("unrelated write enters");
    match take(&mut domain, &env).as_ref() {
        [Output::Commit { number: COMMIT, .. }] => {}
        other => panic!("unrelated pending commit: {other:?}"),
    }
    fill_to_watermark(&mut domain, &env);
    try_step(
        &mut domain,
        &env,
        Event::Observability(observability::Event::System(observability::SystemEvent::ReadDone {
            token: READ,
            bytes: Box::from(&b"log bytes"[..]),
        })),
    )
    .expect("the admitted read's completion enters under pressure");
    match take(&mut domain, &env).as_ref() {
        [Output::Observability(ObservabilityOutput::Now(observability::Now::ReadAnswer { token: owner, bytes }))] => {
            assert_eq!(*owner, READ);
            assert_eq!(bytes.as_ref(), b"log bytes");
        }
        other => panic!("read answer uses the door without another commit: {other:?}"),
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "the full typed start sequence includes every store and journal terminal")]
fn cold_restart_loads_every_child_before_opening_decisions() {
    use core::start::Phase;
    let (mut original, env) = fixture();
    step(&mut original, &env, name(1));
    let mut header = None;
    for output in take(&mut original, &env) {
        match output {
            Output::Commit { mut writes, .. } => {
                for _ in 0..writes.len() {
                    match writes.pop().unwrap() {
                        crate::Write::Save(
                            record @ crate::Record::Core(core::Record::Core(core::CoreRecord::Deployment(_))),
                        ) => header = Some(record),
                        crate::Write::DropHistory { .. }
                        | crate::Write::Output { .. }
                        | crate::Write::DropTranscript { .. }
                        | crate::Write::Wires
                        | crate::Write::Save(_)
                        | crate::Write::Erase(_)
                        | crate::Write::CopySettingsRevision(_) => {}
                    }
                }
            }
            Output::Jig(_)
            | Output::Observability(_)
            | Output::Infrastructure(_)
            | Output::ApplicationDocument { .. }
            | Output::Application { .. }
            | Output::ToChild(_)
            | Output::Stop => panic!("one initial commit"),
        }
    }
    assert!(header.is_some());
    let (mut domain, _) = fixture();
    let load = start::load_core(&mut domain, &env);
    let next = engine_store::Cursor { interval: 1, after: Box::new([]) };
    let Some(crate::Record::Core(header)) = header else { panic!("deployment header") };
    step(&mut domain, &env, start::page(load, Box::new([engine_store::Item::Record(header)]), Some(next)));
    let outputs = take(&mut domain, &env);
    let [
        Output::Jig(Peer::Store(engine_store::Out::Load {
            load,
            range: engine_store::Range::Start { after: Some(_), .. },
        })),
    ] = outputs.as_ref()
    else {
        panic!("header restore asks for the next page without a commit: {outputs:?}")
    };
    let items = start::settings_items(&domain);
    step(&mut domain, &env, start::page(*load, items, None));
    let mut loads = List::with_capacity(16);
    loads.push(Phase::LoadCore).expect("the finite start walk");
    for _ in 0..64_u32 {
        for output in take(&mut domain, &env) {
            match output {
                Output::Jig(
                    Peer::Application(application::Out::Start { .. })
                    | Peer::Account(accounts::Request::Signing(accounts::Signing::Restored)),
                ) => {}
                Output::Jig(Peer::Account(accounts::Request::Component(accounts::ToComponent::Want { account }))) => {
                    assert_eq!(account, 1);
                }
                Output::Jig(Peer::Store(engine_store::Out::Load {
                    load,
                    range: engine_store::Range::Start { ranges, after: None },
                })) => {
                    let phase = match ranges.as_ref() {
                        [core::RestoreRange::Census(_)] => Phase::LoadInbox,
                        [core::RestoreRange::People] => Phase::Sweep,
                        _ => panic!("unexpected core range: {ranges:?}"),
                    };
                    loads.push(phase).expect("the finite start walk");
                    step(&mut domain, &env, start::page(load, Box::new([]), None));
                }
                output @ (Output::Infrastructure(infrastructure::Held::LoadRestore)
                | Output::Observability(ObservabilityOutput::Held(observability::Held::LoadRestore))) => {
                    let range = start::load_range(&output).expect("connector restore request");
                    let owner = match range {
                        crate::Range::Infrastructure => jig_ops_domain_connectors::Connector::Infrastructure,
                        crate::Range::Observability => jig_ops_domain_connectors::Connector::Observability,
                    };
                    let connector = jig_ops_domain_connectors::number(owner);
                    loads.push(Phase::RestoreConnector { connector }).expect("the finite start walk");
                    step(&mut domain, &env, start::empty_connector(range));
                }
                Output::Jig(Peer::Store(engine_store::Out::Switch)) => step(&mut domain, &env, start::switched()),
                Output::ToChild(value) => step(&mut domain, &env, *value),
                Output::Commit { number, .. } => {
                    step(&mut domain, &env, Event::Store(Store::Committed { number, fill: 0 }));
                }
                other @ (Output::Jig(_)
                | Output::Observability(_)
                | Output::Infrastructure(_)
                | Output::ApplicationDocument { .. }
                | Output::Application { .. }
                | Output::Stop) => panic!("empty restart has no other work: {other:?}"),
            }
        }
        if domain.ready() {
            break;
        }
    }
    assert_eq!(
        loads.as_slice(),
        [
            Phase::LoadCore,
            Phase::LoadInbox,
            Phase::RestoreConnector { connector: 1 },
            Phase::RestoreConnector { connector: 2 },
            Phase::Sweep
        ]
    );
    assert_eq!(
        domain.start_phases.as_slice(),
        [
            Phase::LoadCore,
            Phase::LoadInbox,
            Phase::RestoreConnector { connector: 1 },
            Phase::RestoreConnector { connector: 2 },
            Phase::Link,
            Phase::Sweep,
            Phase::Switch,
            Phase::Wires,
            Phase::AdoptRuns,
            Phase::Open,
        ]
    );
    assert!(domain.ready());
}

fn settle(domain: &mut Domain, env: &Env<Limits>) -> Box<[Output]> {
    settle_with_core_rows(domain, env, Box::new([]))
}

fn settle_with_core_rows(
    domain: &mut Domain,
    env: &Env<Limits>,
    mut items: Box<[engine_store::Item]>,
) -> Box<[Output]> {
    let mut seen = List::with_capacity(4096);
    for _ in 0..64_u32 {
        let values = take(domain, env);
        if values.is_empty() && domain.quiescent() {
            break;
        }
        for value in values {
            match value {
                Output::Commit { number, .. } => step(domain, env, Event::Store(Store::Committed { number, fill: 0 })),
                Output::ToChild(value) => step(domain, env, *value),
                Output::Jig(Peer::Store(engine_store::Out::Load {
                    load,
                    range: engine_store::Range::Start { ranges, after: None },
                })) => {
                    let items = if ranges.as_ref() == core::RestoreRange::LIVE {
                        ::core::mem::replace(&mut items, Box::new([]))
                    } else {
                        Box::new([])
                    };
                    step(domain, env, start::page(load, items, None));
                }
                output @ (Output::Infrastructure(infrastructure::Held::LoadRestore)
                | Output::Observability(ObservabilityOutput::Held(observability::Held::LoadRestore))) => {
                    let range = start::load_range(&output).expect("connector restore request");
                    step(domain, env, start::empty_connector(range));
                }
                Output::Jig(Peer::Store(engine_store::Out::Switch)) => step(domain, env, start::switched()),
                Output::Jig(Peer::Store(core::engine::store::Out::Load {
                    load,
                    range: core::engine::store::Range::Notes(_),
                })) => {
                    let result = core::engine::store::Answer::Rows(core::engine::store::Rows::Records {
                        records: Box::new([]),
                        more: false,
                    });
                    step(domain, env, Event::Jig(core::Event::Store(core::engine::store::In::Loaded { load, result })));
                }
                other @ (Output::Jig(_)
                | Output::Observability(_)
                | Output::Infrastructure(_)
                | Output::ApplicationDocument { .. }
                | Output::Application { .. }
                | Output::Stop) => seen.push(other).unwrap(),
            }
        }
    }
    seen.into_boxed()
}

const CHANNEL: port::Channel = port::Channel(Token::new(7));

fn host_event(up: host::LinkUp) -> Event {
    #[expect(clippy::wildcard_enum_match_arm, reason = "this fixture decodes only run answers")]
    let input = match up {
        host::LinkUp::Answer { run, attempt, answer } => port::In::Ended(Box::new(port::Ended {
            run,
            attempt,
            answer: port::Answer::Run(Box::new(answer)),
            end: None,
            saved: None,
            invalid_saved: false,
            invalid: false,
            part: None,
            stopped: jig_domain_tasks::RunStop::empty(),
        })),
        other => port::In::Up(other),
    };
    Event::Jig(core::Event::Host(CHANNEL, input))
}

struct Run {
    run: Token,
    attempt: Token,
}

fn worker_hello() -> Event {
    Event::Jig(core::Event::Host(
        CHANNEL,
        port::In::Hello {
            worker: 0,
            hello: host::Hello {
                slots: 1,
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                stop_bound: Duration::ZERO,
                workstreams: Box::new([]),
                hosting: Box::new([]),
                jobs: Box::new([]),
                bounds: fixtures::agent_bounds(),
            },
        },
    ))
}

fn started_chat() -> (Domain, Env<Limits>, Run) {
    let (mut domain, env) = fixture();
    step(&mut domain, &env, Event::Jig(core::Event::Store(engine_store::In::Opened { pending: false })));
    let records = jig_test_profile::fixtures::account_rows(&jig_test_profile::config(17).core.settings.llm_providers);
    let mut items = List::with_capacity(u32::try_from(records.len()).expect("fixture row count"));
    for row in records {
        let jig_test_domain::Record::Core(row) = row else { panic!("core account fixture") };
        items.push(engine_store::Item::Record(row)).expect("one item per account row");
    }
    settle_with_core_rows(&mut domain, &env, items.into_boxed());
    step(&mut domain, &env, worker_hello());
    settle(&mut domain, &env);
    step(
        &mut domain,
        &env,
        Event::Jig(core::Event::Application(application::In::Period {
            project: 1,
            period: 1,
            budget: 1000,
            next: None,
        })),
    );
    settle(&mut domain, &env);
    for event in [
        Event::Jig(core::Event::Account(accounts::Event::Want)),
        Event::Jig(core::Event::Account(accounts::Event::Component(accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: 1,
            generation: 1,
            valid: Duration::from_secs(60),
        }))),
    ] {
        step(&mut domain, &env, event);
        settle(&mut domain, &env);
    }
    let sign_in = chat_sign_in(&mut domain, &env);
    step(
        &mut domain,
        &env,
        Event::Jig(core::Event::Party(core::engine::party::In::Act {
            act: Box::new({
                let intent = chat_request(&env.limits.engine, b"find the incident");
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: skein_lib::ReplyTo::new(Token::new(102)),
                        sign_in,
                        key: [2; 16],
                    },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::new([]),
        })),
    );
    for output in settle(&mut domain, &env) {
        if let Output::Jig(Peer::Host(channel, port::Down::Assign(assignment))) = output {
            assert_eq!(channel, CHANNEL);
            let run = Run { run: Token::new(assignment.task), attempt: Token::new(assignment.attempt) };
            return (domain, env, run);
        }
    }
    panic!("the committed assignment leaves for its worker");
}

fn chat_sign_in(domain: &mut Domain, env: &Env<Limits>) -> u64 {
    use jig_domain_people as people;
    step(
        domain,
        env,
        Event::Jig(core::Event::Party(core::engine::party::In::SignIn {
            until: None,
            held: None,
            reply_to: skein_lib::ReplyTo::new(Token::new(101)),
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: 7_u64.to_be_bytes().into() },
                login: b"person".as_ref().into(),
                name: b"Person".as_ref().into(),
            },
        })),
    );
    let signed = settle(domain, env);
    let mut sign_in = None;
    for output in signed {
        match output {
            Output::Jig(Peer::Party(core::engine::party::Out::Reply {
                reply: people::Reply::SignedIn { sign_in: session, .. },
                ..
            })) => sign_in = Some(session),
            Output::Commit { .. }
            | Output::Jig(_)
            | Output::Observability(_)
            | Output::Infrastructure(_)
            | Output::ApplicationDocument { .. }
            | Output::Application { .. }
            | Output::ToChild(_)
            | Output::Stop => {}
        }
    }
    sign_in.expect("signed in")
}

/// A relayed call name in smith's big-endian channel record.
fn call_name(activation: u64, completion: u32, position: u32) -> Box<[u8]> {
    let mut bytes = List::with_capacity(16);
    for byte in activation.to_be_bytes().into_iter().chain(completion.to_be_bytes()).chain(position.to_be_bytes()) {
        bytes.push(byte).unwrap();
    }
    bytes.into_boxed()
}

#[test]
#[expect(clippy::too_many_lines, reason = "a complete journal scenario also checks admitted wrong-scope refusal")]
fn connector_documents_and_reads_share_the_last_connector_commit_barrier() {
    use jig_domain_people as people;
    use skein_lib::ReplyTo;
    let (mut domain, env) = fixture_with_commits(2);
    test_access::core_mut(&mut domain.engine).projects.add_fixture_number(1).expect("open fixture project");
    // Settle the root's initial header before staging the connector writes.
    step(&mut domain, &env, Event::Jig(core::Event::Store(engine_store::In::Fill { bytes: 0 })));
    assert!(settle(&mut domain, &env).is_empty());
    let identity = people::Identity {
        key: people::IdentityKey { provider: 0, subject: Box::from(*b"party") },
        login: Box::from(*b"party"),
        name: Box::from(*b"Party"),
    };
    test_access::core_mut(&mut domain.engine).people.start_restore(env.wall);
    for record in [
        people::Stored::Person { number: 1, identity },
        people::Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(Duration::from_secs(60).as_nanos()) },
        people::Stored::Roles {
            project: 1,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Observer }]),
        },
    ] {
        let mut initial = Queue::uncapped();
        people::step(
            &mut test_access::core_mut(&mut domain.engine).people,
            &env.with(env.limits.engine.people),
            people::Event::Restore { record },
            &mut initial,
        );
        assert!(initial.is_empty(), "restore outputs: {initial:?}");
        let initial = settle(&mut domain, &env);
        assert!(initial.is_empty(), "restore root outputs: {initial:?}");
    }
    let people_env = env.with(env.limits.engine.people);
    assert!(test_access::core_mut(&mut domain.engine).people.start_link());
    test_access::core_mut(&mut domain.engine).people.start_sweep();
    assert!(test_access::core_mut(&mut domain.engine).people.start_complete(&people_env));
    assert!(take(&mut domain, &env).is_empty());
    let service = fixtures::service();
    step(
        &mut domain,
        &env,
        Event::Observability(observability::Event::System(observability::SystemEvent::Fact {
            service: service.clone(),
            fact: observability::Fact {
                observed: 0,
                healthy_replicas: 2,
                errors: 0,
                error_rate_percent: 0,
                load_percent: 10,
                load: Box::new([]),
            },
        })),
    );
    step(
        &mut domain,
        &env,
        Event::Observability(observability::Event::System(observability::SystemEvent::HealthChanged {
            service: service.clone(),
        })),
    );
    let health = take(&mut domain, &env);
    assert!(health.is_empty(), "health outputs: {health:?}");
    step(
        &mut domain,
        &env,
        Event::Observability(observability::Event::StartWatch {
            task: 7,
            project: 1,
            services: Box::new([service.clone()]),
            template: 1,
        }),
    );
    let pending = take(&mut domain, &env);
    let [Output::Commit { number, .. }] = pending.as_ref() else {
        panic!("watch ownership is committed first: {pending:?}")
    };
    let number = *number;
    let subject = crate::ClientSubject::Observability(observability::ClientSubject::Service {
        project: 1,
        service: service.clone(),
    });
    step(
        &mut domain,
        &env,
        Event::WatchApplication {
            watcher: Token::new(501),
            sign_in: 10,
            scope: jig_domain_people::ApplicationScope::Project(1),
            subject: subject.clone(),
            window: core::documents::Window { rows: 1, after: None },
        },
    );
    assert!(take(&mut domain, &env).is_empty(), "assembled document stays behind the connector commit");
    step(
        &mut domain,
        &env,
        Event::ReadApplication {
            reply: ReplyTo::new(Token::new(502)),
            sign_in: 10,
            scope: jig_domain_people::ApplicationScope::Project(1),
            subject,
        },
    );
    assert!(take(&mut domain, &env).is_empty(), "assembled read stays behind the same commit");
    step(&mut domain, &env, Event::Store(Store::Committed { number, fill: 0 }));
    let released = take(&mut domain, &env);
    let mut documents = 0_u32;
    let mut answers = 0_u32;
    for output in released {
        match output {
            Output::ApplicationDocument { watcher, document } => {
                assert_eq!(watcher, Token::new(501));
                assert_service_document(document);
                documents = documents.checked_add(1).unwrap();
            }
            Output::Observability(ObservabilityOutput::Held(observability::Held::ClientRead { reply, answer })) => {
                assert_eq!(reply.into_token(), Token::new(502));
                assert_service_document(crate::ClientDocument::Observability(Box::new(answer.unwrap())));
                answers = answers.checked_add(1).unwrap();
            }
            Output::Commit { .. }
            | Output::Jig(_)
            | Output::Observability(_)
            | Output::Infrastructure(_)
            | Output::Application { .. }
            | Output::ToChild(_)
            | Output::Stop => {}
        }
    }
    assert_eq!((documents, answers), (1, 1));
    step(
        &mut domain,
        &env,
        Event::WatchApplication {
            watcher: Token::new(503),
            sign_in: 10,
            scope: jig_domain_people::ApplicationScope::Project(1),
            subject: crate::ClientSubject::Observability(observability::ClientSubject::Service { project: 2, service }),
            window: core::documents::Window { rows: 1, after: None },
        },
    );
    let refused = take(&mut domain, &env);
    let mut ended = false;
    for output in refused {
        if let Output::Jig(Peer::Party(core::engine::party::Out::WatchEnded { watcher, why })) = output {
            assert_eq!(watcher, Token::new(503));
            assert_eq!(why, jig_domain_views::End::Gone);
            ended = true;
        } else if let Output::ApplicationDocument { .. } = output {
            panic!("the wrong subject scope produces no document");
        }
    }
    assert!(ended, "role admission does not grant the wrong subject scope");
}

fn assert_service_document(document: crate::ClientDocument) {
    let crate::ClientDocument::Observability(value) = document else { panic!("observability owns the document") };
    let observability::ClientDocument::Service { fact, .. } = *value else { panic!("service document") };
    assert_eq!(fact.healthy_replicas, 2);
}

fn chat_request(limits: &core::Limits, words: &[u8]) -> jig_domain_people::PartyIntent {
    let config = jig_test_profile::config(17).core;
    let members = jig_test_profile::fixtures::Creating::new(&config, limits.tasks.tree_tasks);
    jig_test_profile::fixtures::create_chat(&members, 1, 0, words.into())
}

#[test]
fn either_start_refusal_cause_assembles_a_permanent_end() {
    for cause in [host::StartCause::Grants, host::StartCause::Other] {
        let (mut domain, env, run) = started_chat();
        step(
            &mut domain,
            &env,
            host_event(host::LinkUp::Answer {
                run: run.run,
                attempt: run.attempt,
                answer: host::RunAnswer {
                    bound: None,
                    cut: Box::new([]),
                    read: None,
                    refused: Box::new([]),
                    turns: 0,
                    spent: 0,
                    ending: host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start {
                        cause,
                        why: Box::from(&b"start refused"[..]),
                    })),
                },
            }),
        );
        let mut terminals = 0_u32;
        for output in take(&mut domain, &env) {
            if let Output::Commit { mut writes, .. } = output {
                while let Some(write) = writes.pop() {
                    if let crate::Write::Save(crate::Record::Core(core::Record::Core(core::CoreRecord::Terminal(
                        row,
                    )))) = write
                    {
                        terminals += 1;
                        assert_eq!((row.task, row.attempt), (run.run.raw(), run.attempt.raw()));
                        assert_eq!(
                            row.end,
                            jig_domain_tasks::End::FailedWithReason {
                                class: jig_domain_tasks::Class::Permanent,
                                reason: Box::from(&b"start refused"[..]),
                            }
                        );
                    }
                }
            }
        }
        assert_eq!(terminals, 1, "one fenced answer makes one terminal");
    }
}

#[test]
fn stopping_ignores_the_starts_mark_continuations() {
    let (mut domain, env) = fixture();
    step(&mut domain, &env, Event::Jig(core::Event::Store(engine_store::In::Opened { pending: false })));
    let continuation =
        start::drive(&mut domain, &env, &mut skein_lib::Map::uncapped(), true).expect("the durable Wires continuation");
    step(&mut domain, &env, Event::Jig(core::Event::Application(application::In::Stopping)));
    settle(&mut domain, &env);
    for event in [start::switched(), Event::Jig(core::Event::Resume(continuation))] {
        step(&mut domain, &env, event);
        assert!(take(&mut domain, &env).is_empty());
        assert_eq!(domain.start_phase(), Some(core::start::Phase::Wires));
        assert_eq!(domain.start_failure(), None);
        assert!(!domain.ready());
    }
}

#[test]
fn a_new_task_timer_stays_due_at_the_watermark() {
    use jig_domain_tasks as tasks;
    use skein_lib::ReplyTo;
    const CHAT: u64 = 1;
    const DUE: u64 = 10_000_000_000;
    const ONCE: usize = 1;
    let (mut domain, mut env, assignment) = started_chat();
    let kind = tasks::SubscriptionKind::Timer { at: Wall::from_nanos(DUE), period: None };
    let subscribe = test_access::core(&domain.engine)
        .run_act(
            core::CallKey { task: CHAT, attempt: assignment.attempt.raw(), completion: 1, position: 0 },
            ReplyTo::new(Token::new(77)),
            jig_domain_contract::ops::Op::Subscribe { kind },
            None,
        )
        .expect("assigned chat");
    step(&mut domain, &env, Event::Jig(core::Event::Hosting(subscribe)));
    settle(&mut domain, &env);
    let mut subscription = None;
    let chat = test_access::core(&domain.engine).tasks.task(CHAT).expect("live chat");
    for sub in &chat.subscriptions {
        if sub.kind == kind {
            assert!(subscription.replace(sub.number).is_none(), "one timer");
        }
    }
    let subscription = subscription.expect("timer subscribed");
    env.now = Time::from_nanos(DUE);
    env.wall = Wall::from_nanos(DUE);
    let mut commits = fill_to_watermark(&mut domain, &env);
    crate::fire(&mut domain, &env, crate::Timer::Core(core::Timer::Tasks));
    assert_eq!(
        test_access::core(&domain.engine).tasks.next_deadline(),
        Some(Time::from_nanos(DUE)),
        "refusal leaves the timer due"
    );
    assert!(take(&mut domain, &env).is_empty(), "a refused timer changes nothing");
    while let Some(number) = commits.pop() {
        step(&mut domain, &env, Event::Store(Store::Committed { number, fill: 0 }));
    }
    settle(&mut domain, &env);
    crate::fire(&mut domain, &env, crate::Timer::Core(core::Timer::Tasks));
    assert_eq!(test_access::core(&domain.engine).tasks.next_deadline(), None);
    let task = test_access::core(&domain.engine).tasks.task(CHAT).expect("chat remains live");
    let mut fired = 0;
    for word in &task.inbox {
        if let tasks::MessageKind::Timer { subscription: fired_subscription } = word.kind
            && fired_subscription == subscription
        {
            fired += 1;
        }
    }
    assert_eq!(fired, ONCE);
    settle(&mut domain, &env);
    crate::fire(&mut domain, &env, crate::Timer::Core(core::Timer::Tasks));
    assert!(take(&mut domain, &env).is_empty(), "the timer fires only once");
}

#[test]
fn reference_policy_sets_the_requirement_thresholds() {
    let policy = crate::Policy::reference();
    assert_eq!(policy.verdict_freshness_seconds, 60);
    assert_eq!(policy.scale_down_load_seconds, 1800);
}

#[test]
fn declarations_follow_the_connectors_vocabulary_and_backend() {
    use jig_domain_contract::{
        effects::{EffectForm, EffectKind, Recovery},
        resources::{ResourceKind, Rule, Taken},
    };
    let (_, mut env) = fixture();
    let vocabulary = &mut env.limits.infrastructure.vocabulary;
    vocabulary.service_hold = 31;
    vocabulary.environment_hold = 32;
    vocabulary.pool_slot_hold = 33;
    vocabulary.restart_effect = 41;
    vocabulary.scale_effect = 42;
    vocabulary.rollback_effect = 43;
    vocabulary.create_environment_effect = 44;
    vocabulary.tear_down_effect = 45;
    env.limits.observability.vocabulary.silence_effect = 46;
    for (backend, restart) in [
        (infrastructure::Backend::OperationIds, Recovery::Keyed),
        (infrastructure::Backend::NoOperationIds, Recovery::Unrecoverable),
    ] {
        let [observability, infrastructure] = crate::translate::declarations(backend, &env.limits);
        assert_eq!(observability.connector, jig_domain_contract::Connector(1));
        assert!(observability.resources.is_empty());
        assert_eq!(
            observability.effects.as_ref(),
            &[EffectKind { kind: 46, form: EffectForm::Set, recovery: Recovery::Keyed, waits_for_dependencies: false },]
        );
        assert_eq!(infrastructure.connector, jig_domain_contract::Connector(2));
        assert_eq!(
            infrastructure.resources.as_ref(),
            &[
                ResourceKind { kind: 31, hold: Rule::Exclusive { taken: Taken::Waits } },
                ResourceKind { kind: 32, hold: Rule::Exclusive { taken: Taken::Waits } },
                ResourceKind { kind: 33, hold: Rule::Pooled { taken: Taken::Waits } },
            ]
        );
        let expected = [
            (41, EffectForm::Transition, restart),
            (42, EffectForm::Set, Recovery::Conditional),
            (43, EffectForm::Transition, Recovery::Conditional),
            (44, EffectForm::Creation, Recovery::Keyed),
            (45, EffectForm::Transition, Recovery::Conditional),
        ];
        assert_eq!(infrastructure.effects.len(), expected.len());
        for (declared, (kind, form, recovery)) in infrastructure.effects.iter().zip(expected) {
            assert_eq!(*declared, EffectKind { kind, form, recovery, waits_for_dependencies: true });
        }
    }
}

#[test]
fn declarations_preserve_effect_policy_for_each_backend() {
    use jig_domain_contract::effects::{EffectForm, EffectKind, Recovery};
    let (_, env) = fixture();
    for (backend, restart_recovery) in [
        (infrastructure::Backend::OperationIds, Recovery::Keyed),
        (infrastructure::Backend::NoOperationIds, Recovery::Unrecoverable),
    ] {
        let [observability, infrastructure] = crate::translate::declarations(backend, &env.limits);
        assert_eq!(
            observability.effects.as_ref(),
            &[EffectKind { kind: 1, form: EffectForm::Set, recovery: Recovery::Keyed, waits_for_dependencies: false }],
        );
        assert_eq!(
            infrastructure.effects.as_ref(),
            &[
                EffectKind {
                    kind: 1,
                    form: EffectForm::Transition,
                    recovery: restart_recovery,
                    waits_for_dependencies: true
                },
                EffectKind {
                    kind: 2,
                    form: EffectForm::Set,
                    recovery: Recovery::Conditional,
                    waits_for_dependencies: true
                },
                EffectKind {
                    kind: 3,
                    form: EffectForm::Transition,
                    recovery: Recovery::Conditional,
                    waits_for_dependencies: true
                },
                EffectKind {
                    kind: 4,
                    form: EffectForm::Creation,
                    recovery: Recovery::Keyed,
                    waits_for_dependencies: true
                },
                EffectKind {
                    kind: 5,
                    form: EffectForm::Transition,
                    recovery: Recovery::Conditional,
                    waits_for_dependencies: true
                },
            ],
            "{backend:?}",
        );
    }
}
