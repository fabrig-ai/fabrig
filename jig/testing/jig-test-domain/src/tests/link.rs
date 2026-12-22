use super::fixtures;
use crate::{Delivery, Domain, Event, Limits, Request, Work, link};
use ::core::hash::{BuildHasher, BuildHasherDefault};
use jig_domain_core as core;
use jig_domain_core::engine::application;
use jig_domain_core::engine::host::Assemble;
use jig_domain_core::engine::{
    self, Peer,
    host::{Answer, Assembled, Channel, Down, Ended, Hosting as HostWork},
    party,
};
use jig_domain_core::test_access;
use jig_domain_fleet as fleet;
use jig_domain_host as host;
use jig_domain_link::GrantTable;
use jig_domain_link::{Form, JobKind};
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Env, Queue, Token};
use std::hash::DefaultHasher;

const CHANNEL: Channel = Channel(fixtures::CHANNEL);
const JOB: jig_domain_link::JobBound =
    jig_domain_link::JobBound { kind: JobKind(7), spec: 4, result: 8, deadline: Duration::from_secs(2) };

fn fleet_ready(domain: &mut Domain, env: &Env<Limits>) {
    let env = env.with(env.limits.engine.fleet);
    let fleet = &mut test_access::core_mut(&mut domain.engine).fleet;
    let mut out = Queue::uncapped();
    fleet::step(
        fleet,
        &env,
        fleet::Event::Needs(fleet::Needs {
            charters: Box::new([]),
            spend: 0,
            message_bytes: 0,
            start_messages: 0,
            unacknowledged: 0,
        }),
        &mut out,
    );
    fleet::step(fleet, &env, fleet::Event::Loaded, &mut out);
    fleet::resume(fleet, &env, true, &mut out);
    assert!(out.is_empty());
}

fn host_input(domain: &mut Domain, env: &Env<Limits>, input: link::Event) -> Queue<core::Request> {
    let mut out = Queue::uncapped();
    engine::step(&mut domain.engine, &env.with(env.limits.engine), core::Event::Host(CHANNEL, input), &mut out);
    out
}

fn linked(domain: &mut Domain, env: &Env<Limits>, jobs: Box<[jig_domain_link::JobBound]>) {
    fleet_ready(domain, env);
    let mut hello = fixtures::hello();
    hello.jobs = jobs;
    hello.hosting = Box::new([]);
    host_input(domain, env, link::Event::Hello { worker: 0, hello });
    host_input(domain, env, link::Event::Up(host::LinkUp::Logins { logins: Box::new([]) }));
    assert!(host_view(domain).expect("worker admitted").connected);
}

#[expect(clippy::manual_find, reason = "step tests use loops without closures")]
fn host_view(domain: &Domain) -> Option<fleet::HostView> {
    for host in test_access::core(&domain.engine).fleet.host_views().into_boxed() {
        if host.channel == CHANNEL.0 {
            return Some(host);
        }
    }
    None
}

fn placed(domain: &mut Domain, env: &Env<Limits>, input: HostWork) -> Queue<core::Request> {
    let mut out = Queue::uncapped();
    let core_env = env.with(env.limits.engine);
    engine::step(&mut domain.engine, &core_env, core::Event::Hosting(input), &mut out);
    engine::fire(&mut domain.engine, &core_env, core::Timer::Advance, &mut out);
    out
}

fn proof(domain: &mut Domain) {
    let mut proof =
        core::RunProof::claimed(fixtures::RUN.raw(), fixtures::ATTEMPT.raw(), 1, None, fleet::HostKind::Worker);
    proof.placement = Some(CHANNEL.0);
    test_access::core_mut(&mut domain.engine).runs.seed_proof(fixtures::RUN.raw(), proof);
}

fn linked_run() -> (Domain, Env<Limits>) {
    let mut domain = fixtures::domain();
    let env = fixtures::env();
    linked(&mut domain, &env, Box::new([]));
    proof(&mut domain);
    // The fixture starts at the fleet side of placement. No account selection
    // is needed to exercise an already-placed run's reports.
    let mut out = Queue::uncapped();
    let fleet_env = env.with(env.limits.engine.fleet);
    let fleet = &mut test_access::core_mut(&mut domain.engine).fleet;
    fleet::step(
        fleet,
        &fleet_env,
        fleet::Event::Start {
            reply_to: skein_lib::ReplyTo::new(fixtures::RUN),
            run: fixtures::RUN,
            attempt: fixtures::ATTEMPT,
            workstream: fixtures::RUN.raw(),
            placement: Some(fixtures::run().placement),
            grants: Box::new([]),
            assignment: fleet::Assignment { turns: fixtures::RUN, answered: fixtures::RUN },
            kinds: fleet::Kinds::Workers,
            version: fleet::Version { charter: 1, revision: 1 },
        },
        &mut out,
    );
    fleet::resume(fleet, &fleet_env, true, &mut out);
    assert!(fleet.owns_attempt(CHANNEL.0, fixtures::RUN, fixtures::ATTEMPT), "linked attempt is placed: {out:?}");
    (domain, env)
}

#[test]
fn a_worker_s_hello_reaches_the_fleet_with_its_bounds() {
    let (mut domain, mut expected) = (fixtures::domain(), fixtures::domain());
    let env = fixtures::env();
    fleet_ready(&mut domain, &env);
    fleet_ready(&mut expected, &env);
    crate::step(
        &mut domain,
        &env,
        Event::Link { channel: CHANNEL.0, link: link::Event::Hello { worker: 0, hello: fixtures::hello() } },
    );
    crate::step(
        &mut expected,
        &env,
        Event::Engine(core::Event::Host(CHANNEL, engine::host::In::Hello { worker: 0, hello: fixtures::hello() })),
    );
    // The whole hello goes in: bounds, stop bound, workstreams and reported attempts.
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    assert_eq!(
        hash.hash_one(&test_access::core(&domain.engine).fleet),
        hash.hash_one(&test_access::core(&expected.engine).fleet)
    );
    let view = host_view(&domain).expect("worker admitted");
    assert_eq!((view.slots, view.connected), (1, true));
}

#[test]
fn a_turn_from_a_link_reaches_the_fleet_with_its_refusals() {
    let (mut domain, env) = linked_run();
    let before = test_access::core(&domain.engine).transcript_bytes();
    let out = host_input(&mut domain, &env, link::Event::Up(fixtures::turn()));
    // The fixture's last read and refusal are not among the proof's sent words.
    assert_eq!(
        test_access::core(&domain.engine).transcript_bytes(),
        before,
        "a refused turn does not retain opaque bytes"
    );
    for output in &out {
        if let core::Request::Held(Peer::Host(
            CHANNEL,
            Down::TurnBusy { run: fixtures::RUN, attempt: fixtures::ATTEMPT, turn: 1 },
        )) = output
        {
            return;
        }
    }
    panic!("the current attempt refuses the unoffered words: {out:?}");
}

#[test]
fn an_assignment_for_a_channel_leaves_as_the_hub_s_record() {
    let mut domain = fixtures::domain();
    let env = fixtures::env();
    linked(&mut domain, &env, Box::new([]));
    let mut decision = domain.journal.decide();
    let fixture = fixtures::assignment();
    let run = core::ClaimedRun::Agent {
        assignment: Box::new(fixture),
        saved: Box::new([]),
        settled_parts: Box::new([]),
        unrendered: Box::new([]),
        kinds: fleet::Kinds::Workers,
        version: fleet::Version { charter: 1, revision: 1 },
    };
    route_claim(&mut domain, &mut decision, run, Box::new([]));
    let delivery = release_claimed(&mut domain, &env, decision);
    let Delivery::Assigned { channel, assignment } = delivery else { panic!("typed assignment: {delivery:?}") };
    assert_eq!(channel, fixtures::CHANNEL);
    assert_eq!((assignment.task, assignment.attempt, assignment.conversation, assignment.charter), (2, 3, 1, 1));
    assert_eq!(assignment.run, fixtures::run());
    assert_eq!(assignment.transcript.as_ref(), [Box::<[u8]>::from(b"prior turn".as_slice())]);
    assert_eq!(assignment.grants[0].form.table(), GrantTable::Accounts);
}
#[test]
fn a_resumed_core_load_leaves_once_in_held_order() {
    use core::engine::store;
    use jig_domain_notes as notes;

    const PROJECT: u32 = 1;
    let mut domain = fixtures::domain();
    let env = fixtures::env();
    let mut full = env.with(env.limits.engine);
    full.limits.load_slots = 0;
    let mut blocked = Queue::uncapped();
    crate::test_support::step_core_for_test(
        &mut domain.engine,
        &full,
        crate::test_support::notes_input(notes::Event::DropProject { owner: Token::new(1), project: PROJECT }),
        &mut blocked,
    );
    assert!(blocked.is_empty(), "the notes page waits for load room");

    let mut decision = domain.journal.decide();
    let mut requests = Queue::uncapped();
    requests.push(core::Request::Write(core::Write::Erase(core::Key::Notes(notes::Key::Entry { name: 1 }))));
    requests.push(core::Request::Held(Peer::Application(application::Out::ProjectMade {
        project: 2,
        period: application::FundingPeriod { number: 1, began: skein_lib::Wall::EPOCH, next: None, period_spend: 0 },
    })));
    engine::fire(&mut domain.engine, &env.with(env.limits.engine), core::Timer::Advance, &mut requests);
    requests.push(core::Request::Held(Peer::Application(application::Out::ProjectMade {
        project: 3,
        period: application::FundingPeriod { number: 1, began: skein_lib::Wall::EPOCH, next: None, period_spend: 0 },
    })));
    crate::routes::route_engine(&mut domain, &mut decision, requests, &mut fixtures::work());
    let mut sealed = Queue::uncapped();
    engine::seal(&mut domain.engine, domain.decision_wrote, &mut sealed);
    let Some(core::Request::Write(core::Write::Save(header @ core::Record::Core(core::CoreRecord::Deployment(_))))) =
        sealed.pop()
    else {
        panic!("the writing decision's header")
    };
    assert!(sealed.is_empty());
    decision.push_write(crate::Write::Save(crate::Record::Core(header)));
    domain.journal.accept(decision);

    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    let Some(Request::Commit { number, .. }) = out.pop() else { panic!("the write commits first") };
    assert!(out.is_empty(), "nothing held leaves before the commit is durable");
    crate::step(&mut domain, &env, Event::Committed { number, fill: 0 });
    crate::release(&mut domain, &env, &mut out);
    let released = out.into_boxed();
    let [
        Request::Deliver(Delivery::ProjectMade {
            project: 2,
            period: application::FundingPeriod { number: 1, began: skein_lib::Wall::EPOCH, next: None, period_spend: 0 },
        }),
        Request::Deliver(Delivery::Store(store::Out::Load {
            range: store::Range::Notes(notes::Range::Project { project: PROJECT, after: None }),
            ..
        })),
        Request::Deliver(Delivery::ProjectMade {
            project: 3,
            period: application::FundingPeriod { number: 1, began: skein_lib::Wall::EPOCH, next: None, period_spend: 0 },
        }),
    ] = released.as_ref()
    else {
        panic!("one held load at its place: {released:?}");
    };
}

#[test]
fn a_lost_link_reaches_the_fleet_as_its_channel_lost() {
    let mut domain = fixtures::domain();
    let env = fixtures::env();
    linked(&mut domain, &env, Box::new([]));
    crate::step(&mut domain, &env, Event::Link { channel: CHANNEL.0, link: link::Event::Lost });
    if let Some(view) = host_view(&domain) {
        assert!(!view.connected);
    }
}

#[test]
fn a_decoded_result_reaches_the_engine_with_its_answer() {
    let (mut domain, env) = linked_run();
    claimed_task(&mut domain, &env);
    let end = tasks::End::Parked;
    let link = decoded(fixtures::answer(), Some(end.clone()));
    crate::step(&mut domain, &env, Event::Link { channel: CHANNEL.0, link });
    assert!(domain.now.is_empty(), "nothing is requested of the result codec");
    assert_eq!(recorded_end(&domain), end);
}

fn decoded(value: host::LinkUp, end: Option<tasks::End>) -> link::Event {
    let host::LinkUp::Answer { run, attempt, mut answer } = value else { panic!("run answer fixture") };
    // The linked fixture has not offered any words or kept a read turn.
    answer.read = None;
    answer.refused = Box::new([]);
    link::Event::Ended(Box::new(Ended {
        run,
        attempt,
        answer: Answer::Run(Box::new(answer)),
        end,
        saved: None,
        invalid_saved: false,
        invalid: false,
        part: None,
        stopped: tasks::RunStop::empty(),
    }))
}

fn recorded_end(domain: &Domain) -> tasks::End {
    test_access::core(&domain.engine)
        .runs
        .proof(fixtures::RUN.raw())
        .expect("claim")
        .terminal
        .as_ref()
        .expect("terminal")
        .end
        .clone()
}

fn linked_delivery(domain: &mut Domain, down: host::LinkDown) -> Delivery {
    let mut decision = domain.journal.decide();
    crate::routes::route_engine(
        domain,
        &mut decision,
        one_output(core::Request::Held(Peer::Host(CHANNEL, Down::Link(down, None)))),
        &mut fixtures::work(),
    );
    domain.journal.accept(decision);
    let mut out = Queue::uncapped();
    domain.journal.release(&mut out);
    out.pop().expect("one held delivery")
}

#[test]
fn channel_records_leave_as_the_hub_s_vocabulary() {
    let mut domain = fixtures::domain();
    let env = fixtures::env();
    linked(&mut domain, &env, Box::new([]));
    for (sent, expected) in fixtures::held_records().into_iter().zip(fixtures::held_records()) {
        let Delivery::Link { channel, down } = linked_delivery(&mut domain, sent) else {
            panic!("the hub receives the record");
        };
        assert_eq!(channel, fixtures::CHANNEL);
        assert_eq!(down, expected);
    }
}

fn read_end(value: host::LinkUp) -> tasks::End {
    let (mut domain, env) = linked_run();
    claimed_task(&mut domain, &env);
    host_input(&mut domain, &env, decoded(value, None));
    assert!(domain.now.is_empty(), "classified endings need no protocol codec");
    recorded_end(&domain)
}

#[test]
fn a_start_refusal_reaches_the_core_as_permanent_without_reading_a_result() {
    for cause in [host::StartCause::Other, host::StartCause::Grants] {
        let host::LinkUp::Answer { run, attempt, mut answer } = fixtures::start_refusal() else {
            panic!("start refusal fixture");
        };
        let host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start { cause: start_cause, .. })) =
            &mut answer.ending
        else {
            panic!("start cause fixture")
        };
        *start_cause = cause;
        assert_eq!(
            read_end(host::LinkUp::Answer { run, attempt, answer }),
            tasks::End::FailedWithReason {
                class: tasks::Class::Permanent,
                reason: b"the model is absent".as_slice().into(),
            }
        );
    }
}

fn one_output(request: core::Request) -> Queue<core::Request> {
    let mut out = Queue::uncapped();
    out.push(request);
    out
}
fn route_claim(
    domain: &mut Domain,
    decision: &mut skein_lib::Decision<crate::Write, Delivery>,
    run: core::ClaimedRun,
    workspace: Box<[jig_domain_contract::parts::PartRef]>,
) {
    crate::routes::route_engine(
        domain,
        decision,
        one_output(core::Request::Held(Peer::Hosting(Assemble::Claimed(Box::new(core::Claimed {
            task: fixtures::RUN.raw(),
            attempt: fixtures::ATTEMPT.raw(),
            project: 1,
            workspace,
            in_work: false,
            requester: jig_domain_tasks::Party::Person(1),
            run,
        }))))),
        &mut fixtures::work(),
    );
}

fn release_claimed(
    domain: &mut Domain,
    env: &Env<Limits>,
    mut decision: skein_lib::Decision<crate::Write, Delivery>,
) -> Delivery {
    proof(domain);
    let proof = test_access::core(&domain.engine).runs.proof(fixtures::RUN.raw()).expect("fixture proof").clone();
    decision.push_write(crate::Write::Save(crate::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof)))));
    domain.journal.accept(decision);
    let commit = domain.journal.commit().expect("claim commit");
    let mut released = Queue::uncapped();
    domain.journal.release(&mut released);
    assert!(released.is_empty(), "the host start cannot leave before the claim commits");
    domain.journal.committed(commit.number);
    domain.journal.release(&mut released);
    let Some(Delivery::Hosting(input)) = released.pop() else {
        panic!("the released claim goes to the hosts' port");
    };
    let mut decision = domain.journal.decide();
    let out = match input {
        Assembled::Run { assignment, .. } => {
            // The engine tests drive the fleet's placement; this test drives
            // the root's encoding hand-out on either side of the commit.
            let mut out = Queue::uncapped();
            out.push(core::Request::Held(Peer::Host(CHANNEL, Down::Assign(assignment))));
            out
        }
        input @ Assembled::Job(_) => placed(domain, env, HostWork::Assembled(input)),
        Assembled::Refused { .. } => panic!("the fixture assembles a runnable claim"),
    };
    crate::routes::route_engine(domain, &mut decision, out, &mut fixtures::work());
    domain.journal.accept(decision);
    if let Some(commit) = domain.journal.commit() {
        domain.journal.committed(commit.number);
    }
    domain.journal.release(&mut released);
    released.pop().expect("the assignment leaves through the journal")
}

#[test]
fn an_assignment_carries_its_brief_s_sections_in_order() {
    let mut domain = fixtures::domain();
    let env = fixtures::env();
    linked(&mut domain, &env, Box::new([]));
    let mut decision = domain.journal.decide();
    let mut fixture = fixtures::assignment();
    let brief = Box::new([
        jig_domain_brief::GatherPlaced::Core { kind: jig_domain_brief::Core::Task, text: b"request".as_slice().into() },
        jig_domain_brief::GatherPlaced::Core {
            kind: jig_domain_brief::Core::Results,
            text: b"previous".as_slice().into(),
        },
    ]);
    fixture.brief = brief.clone();
    let run = core::ClaimedRun::Agent {
        assignment: Box::new(fixture),
        saved: Box::new([]),
        settled_parts: Box::new([]),
        unrendered: Box::new([]),
        kinds: fleet::Kinds::Workers,
        version: fleet::Version { charter: 1, revision: 1 },
    };
    route_claim(&mut domain, &mut decision, run, Box::new([]));
    let Delivery::Assigned { assignment, .. } = release_claimed(&mut domain, &env, decision) else {
        panic!("typed assignment")
    };
    assert_eq!(assignment.brief.as_ref(), brief.as_ref());
}

#[test]
fn a_restored_program_name_survives_sign_in_and_grant_delivery() {
    use jig_domain_accounts as accounts;
    let mut domain = fixtures::domain();
    let env = fixtures::env();
    linked(&mut domain, &env, Box::new([]));
    let accounts_env = env.with(env.limits.engine.accounts);
    let mut out = Queue::uncapped();
    let holder = accounts::Holder::Party(7);
    for record in [
        accounts::Stored::Account {
            list: None,
            number: 0,
            provider: 1,
            holder,
            place: 0,
            uses: None,
            subject: Box::new([]),
            display: Box::new([]),
        },
        accounts::Stored::Source {
            account: 0,
            number: 1,
            place: 0,
            kind: accounts::Kind::Program,
            name: b"Bad_Name".as_slice().into(),
            held: None,
        },
        accounts::Stored::Issued { number: 1, holder, name: b"Bad_Name".as_slice().into(), signed_out: true },
        accounts::Stored::Next { number: 2 },
    ] {
        accounts::step(
            &mut test_access::core_mut(&mut domain.engine).accounts,
            &accounts_env,
            accounts::Event::Restore { record },
            &mut out,
        );
    }
    accounts::step(
        &mut test_access::core_mut(&mut domain.engine).accounts,
        &accounts_env,
        accounts::Event::Want,
        &mut out,
    );
    out.clear();
    accounts::step(
        &mut test_access::core_mut(&mut domain.engine).accounts,
        &accounts_env,
        accounts::Event::Change {
            request: Token::new(44),
            holder,
            change: accounts::Change::CheckProgram { source: 1 },
        },
        &mut out,
    );
    let mut delivered = false;
    while let Some(request) = out.pop() {
        if let accounts::Request::Granted { grant } = request {
            let delivery = linked_delivery(
                &mut domain,
                host::LinkDown::Grant { run: fixtures::RUN, attempt: fixtures::ATTEMPT, grant },
            );
            let Delivery::Link { down: host::LinkDown::Grant { grant: carried, .. }, .. } = delivery else {
                panic!("grant reaches the host");
            };
            assert_eq!(carried, grant);
            let Form::Program(name) = carried.form else { panic!("program grant") };
            assert_eq!(name.as_bytes(), b"Bad_Name");
            delivered = true;
        }
    }
    assert!(delivered, "signing in grants the restored source");
}

#[test]
fn program_source_lifecycle_routes_without_run_payloads() {
    use jig_domain_host::{LinkDown, LinkUp};
    use jig_domain_link::{Login, LoginState, SignOutResult, SourceName};
    let mut domain = fixtures::domain();
    let env = fixtures::env();
    linked(&mut domain, &env, Box::new([]));
    let name = SourceName::new(b"alice").expect("source name");
    let commands =
        || [LinkDown::Sources { sources: Box::new([name]) }, LinkDown::Check { name }, LinkDown::SignOut { name }];
    for (sent, expected) in commands().into_iter().zip(commands()) {
        let Delivery::Link { channel, down } = linked_delivery(&mut domain, sent) else { panic!("source down record") };
        assert_eq!(channel, fixtures::CHANNEL);
        assert_eq!(down, expected);
    }
    let before = test_access::core(&domain.engine).transcript_bytes();
    let mut expected = fixtures::domain();
    linked(&mut expected, &env, Box::new([]));
    let logins = Box::new([Login { name, state: LoginState::Usable, email: None }]);
    host_input(&mut domain, &env, link::Event::Up(LinkUp::Logins { logins: logins.clone() }));
    host_input(&mut domain, &env, link::Event::Up(LinkUp::SignedOut { name, result: SignOutResult::SignedOut }));
    for event in [
        fleet::Event::Logins { channel: CHANNEL.0, logins },
        fleet::Event::SignedOut { channel: CHANNEL.0, name, result: SignOutResult::SignedOut },
    ] {
        let mut out = Queue::uncapped();
        fleet::step(
            &mut test_access::core_mut(&mut expected.engine).fleet,
            &env.with(env.limits.engine.fleet),
            event,
            &mut out,
        );
    }
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    assert_eq!(
        hash.hash_one(&test_access::core(&domain.engine).fleet),
        hash.hash_one(&test_access::core(&expected.engine).fleet)
    );
    assert_eq!(
        test_access::core(&domain.engine).transcript_bytes(),
        before,
        "inventory and sign-out use no run payload room"
    );
}

#[test]
#[expect(clippy::too_many_lines, reason = "one admitted projection and Stop decision plus its ordered terminals")]
fn stopping_continues_a_projection_deferred_watch_without_another_commit() {
    use skein_lib::Wall;
    let (mut domain, env, watcher) = settled_frame_watch(Wall::from_nanos(u64::MAX));
    let mut out = Queue::uncapped();
    let mut policy_out = Queue::uncapped();
    jig_domain_authority::step(
        &mut test_access::core_mut(&mut domain.engine).authority,
        jig_domain_authority::Event::Policy {
            project: 1,
            policy: jig_domain_authority::Policy {
                ceiling: fixtures::authority(),
                projections: Box::new([]),
                escalation_role: None,
                period_spend: 100,
                roles: Box::new([]),
                requirements: Box::new([]),
            },
        },
        &mut policy_out,
    );
    assert_eq!(policy_out.pop(), Some(jig_domain_authority::PolicyFact::Added { project: 1 }));
    let goal = core::fresh(&mut test_access::core_mut(&mut domain.engine).counters, core::Family::Task)
        .expect("admitted fixture state");
    // Queue a real goal creation and Stop in one admitted decision, with
    // exactly one projection pass before acceptance.
    let mut decision = domain.journal.decide();
    let core_env = env.with(env.limits.engine);
    let mut work = fixtures::work();
    for event in [tasks::Event::Check, tasks::Event::Restored] {
        let mut child = Queue::uncapped();
        tasks::step(
            &mut test_access::core_mut(&mut domain.engine).tasks,
            &core_env.with(core_env.limits.tasks),
            event,
            &mut child,
        );
        assert!(child.is_empty(), "the empty child is ready for a goal");
    }
    let mut period = Queue::uncapped();
    crate::test_support::step_core_for_test(
        &mut domain.engine,
        &core_env,
        crate::test_support::task_input(tasks::Event::OpenPeriod {
            reply_to: skein_lib::ReplyTo::new(Token::new(u64::MAX - 2)),
            project: 1,
            period: 1,
            budget: 100,
        }),
        &mut period,
    );
    crate::routes::route_engine(&mut domain, &mut decision, period, &mut work);
    crate::routes::step_engine(
        &mut domain,
        &env,
        &mut decision,
        core::Event::Connector(
            jig_domain_contract::Connector(1),
            jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Make {
                reads_project: false,
                maker: None,
                places: Box::new([]),
                reply: Some(skein_lib::ReplyTo::new(Token::new(u64::MAX - 3))),
                creator: tasks::Party::Deployment { project: 1 },
                batch: Box::new([tasks::New {
                    wake_mark: false,
                    recipe: None,
                    recipes: None,
                    symbols: Box::new([]),
                    charter: None,
                    cadence: None,
                    charter_scope: tasks::CharterScope::Project,
                    number: goal,
                    project: 1,
                    label: 0,
                    flags: tasks::Flags::PLAIN,
                    executor: tasks::Executor::Agent { charter: 1 },
                    llm: None,
                    spec: tasks::Spec {
                        job: None,
                        asks: false,
                        words: b"queued goal change".as_slice().into(),
                        parameters: Box::new([]),
                        inputs: Box::new([]),
                    },
                    contract: tasks::Contract::Report { words: 128 },
                    deadline: tasks::Deadline::Named,
                    authority: fixtures::run().authority,
                    numbers: tasks::Numbers { budget: 100, spent: 0, spent_below: 0, reserved: 0 },
                    funder: tasks::Funder::Period { project: 1, period: 1 },
                    dependencies: Box::new([]),
                    holdings: Box::new([]),
                    wake: tasks::WakePolicy::DEFAULT,
                    recurring: None,
                    tracked: Some(0),
                }]),
            }),
        ),
        &mut work,
    );
    assert!(test_access::core(&domain.engine).tasks.task(goal).is_some(), "the goal is live before Stop");
    crate::routes::step_engine(
        &mut domain,
        &env,
        &mut decision,
        core::Event::Application(application::In::Stopping),
        &mut work,
    );
    for _ in 0..env.limits.routes {
        let Some(next) = work.pop() else { break };
        let Work::CoreForTest(event) = next else { panic!("only the goal's core continuation") };
        let mut out = Queue::uncapped();
        crate::test_support::step_core_for_test(&mut domain.engine, &core_env, event, &mut out);
        crate::routes::route_engine(&mut domain, &mut decision, out, &mut work);
    }
    assert!(work.is_empty(), "ordinary handoffs finish before the projection pass");
    let mut outputs = Queue::uncapped();
    engine::finish(&mut domain.engine, &core_env, &mut outputs);
    let mut feeds = 0_u32;
    for output in &outputs {
        if let core::Request::Ask(
            _,
            jig_domain_contract::Ask::Projections(jig_domain_contract::projections::Ask::Project { .. }),
        ) = output
        {
            feeds = feeds.checked_add(1).expect("bounded connectors");
        }
        if let core::Request::Held(Peer::Party(party::Out::WatchEnded { .. })) = output {
            panic!("projection output must defer watch endings");
        }
        if let core::Request::Held(Peer::Application(application::Out::Drained)) = output {
            panic!("projection output must defer drain terminals");
        }
    }
    assert_eq!(feeds, 2, "one projection per connector defers watches");
    crate::routes::route_engine(&mut domain, &mut decision, outputs, &mut fixtures::work());
    let header = test_access::core_mut(&mut domain.engine).counters.next_commit();
    crate::write(
        &mut domain,
        &mut decision,
        crate::Write::Save(crate::Record::Core(core::Record::Core(core::CoreRecord::Deployment(header)))),
    );
    domain.journal.accept(decision);
    crate::release(&mut domain, &env, &mut out);
    let Request::Commit { number, .. } = out.pop().expect("projection commit") else { panic!("commit first") };
    assert!(out.is_empty(), "nothing leaves ahead of the projection commit");
    crate::step(&mut domain, &env, Event::Committed { number, fill: 0 });
    let mut endings = 0_u32;
    let mut drained = 0_u32;
    for _ in 0_u32..3 {
        crate::release(&mut domain, &env, &mut out);
        while let Some(request) = out.pop() {
            match request {
                Request::Commit { .. } => panic!("stopping continuation must make zero new commits"),
                Request::Deliver(Delivery::Party(party::Out::WatchEnded { watcher: got, why })) => {
                    assert_eq!((got, why), (watcher, jig_domain_views::End::Stopping));
                    endings = endings.checked_add(1).expect("bounded endings");
                }
                Request::Deliver(Delivery::EngineApplication(application::Out::Drained)) => {
                    drained = drained.checked_add(1).expect("one drain");
                }
                Request::Deliver(Delivery::Projection { .. }) => {}
                other @ (Request::StoreCatalogue { .. }
                | Request::Workers(_)
                | Request::ClientsCatalogue { .. }
                | Request::Busy { .. }
                | Request::Staged(_)
                | Request::Deliver(_)
                | Request::Party(_)
                | Request::Account(_)
                | Request::Assemble(_)
                | Request::ApplicationNow(_)
                | Request::Stop) => panic!("unexpected continuation output: {other:?}"),
            }
        }
    }
    assert_eq!((endings, drained), (1, 1));
}

fn settled_frame_watch(expiry: skein_lib::Wall) -> (Domain, Env<Limits>, Token) {
    let (mut domain, env) = super::start::with_sign_in(expiry);
    let watcher = Token::new(901);
    crate::step(
        &mut domain,
        &env,
        Event::Engine(core::Event::Party(party::In::Watch {
            watcher,
            sign_in: 1,
            subject: core::documents::Watched::Frame,
            window: core::documents::Window { rows: 1, after: None },
        })),
    );
    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    while let Some(request) = out.pop() {
        if let Request::Commit { number, .. } = request {
            crate::step(&mut domain, &env, Event::Committed { number, fill: 0 });
        }
    }
    crate::release(&mut domain, &env, &mut out);
    while out.pop().is_some() {}
    crate::step(&mut domain, &env, Event::Engine(core::Event::Party(party::In::Delivered { watcher })));
    (domain, env, watcher)
}

#[test]
fn direct_resume_observes_wall_expiry_without_firing_or_reordering_the_people_timer() {
    let expiry = skein_lib::Wall::from_nanos(10);
    let (mut domain, mut env, watcher) = settled_frame_watch(expiry);
    assert!(!test_access::core(&domain.engine).finish_owed());
    let commits = test_access::core(&domain.engine).counters.deployment().commits;
    env.wall = expiry;
    assert!(
        !test_access::core(&domain.engine).finish_owed(),
        "expiry belongs to a due timer, not a clocked finishing query"
    );
    let timer = engine::due(&domain.engine, env.now, env.wall, crate::Admit::All);
    assert!(crate::timers_due(&domain, &env, crate::Admit::All, timer));
    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    crate::release(&mut domain, &env, &mut out);
    let Request::Deliver(Delivery::Party(party::Out::WatchEnded { watcher: got, why })) =
        out.pop().expect("admitted fixture state")
    else {
        panic!("current-clock expiry still closes the settled watch")
    };
    assert_eq!((got, why), (watcher, jig_domain_views::End::SignedOut));
    assert!(out.is_empty());
    assert_eq!(
        test_access::core(&domain.engine).counters.deployment().commits,
        commits,
        "Resume does not fire a writing timer"
    );
    assert_eq!(test_access::core(&domain.engine).people.sign_in_person(1), Some(1), "timer event retains its order");
    assert_eq!(test_access::core(&domain.engine).people.next_wall_expiry(), Some(expiry));
    crate::step(&mut domain, &env, Event::Timer(core::Timer::People));
    assert_eq!(test_access::core(&domain.engine).people.sign_in_person(1), None);
    assert_eq!(
        test_access::core(&domain.engine).counters.deployment().commits,
        commits.checked_add(1).expect("one timer commit")
    );
}

#[test]
fn a_text_piece_reaches_the_core_with_its_numbers_and_bytes() {
    let (mut domain, env) = linked_run();
    let (mut expected, _) = linked_run();
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    for offset in [0, u32::MAX] {
        host_input(
            &mut domain,
            &env,
            link::Event::Up(host::LinkUp::Piece {
                run: fixtures::RUN,
                attempt: fixtures::ATTEMPT,
                piece: host::Piece {
                    turn: 3,
                    retry: 2,
                    kind: host::LiveKind::Text,
                    offset: u64::from(offset),
                    bytes: b"words".as_slice().into(),
                },
            }),
        );
        jig_domain_views::step(
            &mut test_access::core_mut(&mut expected.engine).views,
            &env.with(env.limits.engine.views),
            jig_domain_views::Event::Text {
                run: fixtures::RUN,
                turn: jig_domain_views::TurnName { attempt: fixtures::ATTEMPT.raw(), turn: 3, retry: 2 },
                offset,
                text: b"words".as_slice().into(),
                call: None,
            },
            &mut Queue::uncapped(),
        );
        assert_eq!(
            hash.hash_one(&test_access::core(&domain.engine).views),
            hash.hash_one(&test_access::core(&expected.engine).views)
        );
    }
    assert_eq!(domain.pieces_dropped(), 0);
}

#[test]
fn unkept_piece_kinds_and_offsets_are_dropped_and_counted() {
    let mut domain = fixtures::domain();
    let env = fixtures::env();
    for (index, (kind, offset)) in [
        (host::LiveKind::Reasoning, 0),
        (
            host::LiveKind::Input { call: Box::from(&b"call"[..]), tool: Box::from(&b"tool"[..]) },
            u64::from(u32::MAX) + 1,
        ),
        (host::LiveKind::Text, u64::from(u32::MAX) + 1),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            host_input(
                &mut domain,
                &env,
                link::Event::Up(host::LinkUp::Piece {
                    run: fixtures::RUN,
                    attempt: fixtures::ATTEMPT,
                    piece: host::Piece { turn: 3, retry: 2, kind, offset, bytes: Box::from(&b"words"[..]) },
                })
            )
            .is_empty()
        );
        assert_eq!(domain.pieces_dropped(), u64::try_from(index + 1).expect("three cases"));
    }
}

#[test]
fn a_bound_failure_reaches_the_core_with_its_configured_value() {
    for (bound, expected) in [
        (host::Bound::Reasoning, tasks::Bound::Reasoning),
        (host::Bound::Metadata, tasks::Bound::Metadata),
        (host::Bound::Items, tasks::Bound::Items),
        (host::Bound::Answer, tasks::Bound::Answer),
        (host::Bound::Tools, tasks::Bound::Tools),
        (host::Bound::HistoryItems, tasks::Bound::HistoryItems),
        (host::Bound::History, tasks::Bound::History),
        (host::Bound::Window, tasks::Bound::Window),
        (host::Bound::Output, tasks::Bound::Output),
    ] {
        let host::LinkUp::Answer { run, attempt, mut answer } = fixtures::start_refusal() else {
            panic!("answer fixture")
        };
        answer.ending = host::Ending::Failed {
            failure: host::Failure::Run(host::RunFailure::Exceeded(host::Exceeded { bound, value: u64::MAX })),
            detail: Box::new([]),
            work: host::Work { left: None, saved: None },
            model: None,
        };
        let end = read_end(host::LinkUp::Answer { run, attempt, answer });
        assert_eq!(end, tasks::End::Exceeded(tasks::Exceeded { bound: expected, value: u64::MAX }));
    }
}

#[test]
fn an_input_piece_reaches_the_core_with_its_provider_identity() {
    let (mut domain, env) = linked_run();
    let (mut expected, _) = linked_run();
    host_input(
        &mut domain,
        &env,
        link::Event::Up(host::LinkUp::Piece {
            run: fixtures::RUN,
            attempt: fixtures::ATTEMPT,
            piece: host::Piece {
                turn: 3,
                retry: 2,
                offset: 0,
                bytes: b"{}".as_slice().into(),
                kind: host::LiveKind::Input { call: b"call".as_slice().into(), tool: b"tool".as_slice().into() },
            },
        }),
    );
    jig_domain_views::step(
        &mut test_access::core_mut(&mut expected.engine).views,
        &env.with(env.limits.engine.views),
        jig_domain_views::Event::Input {
            run: fixtures::RUN,
            turn: jig_domain_views::TurnName { attempt: fixtures::ATTEMPT.raw(), turn: 3, retry: 2 },
            offset: 0,
            id: b"call".as_slice().into(),
            tool: b"tool".as_slice().into(),
            input: b"{}".as_slice().into(),
        },
        &mut Queue::uncapped(),
    );
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    assert_eq!(
        hash.hash_one(&test_access::core(&domain.engine).views),
        hash.hash_one(&test_access::core(&expected.engine).views)
    );
    assert_eq!(domain.pieces_dropped(), 0);
}

/// A committed job keeps its workspace bytes beside the hub record.
#[test]
fn a_job_assignment_carries_its_workspace_items_through_the_commit() {
    let mut config = fixtures::configuration();
    config.core.jobs = Box::new([JOB]);
    let env = fixtures::env();
    let mut domain = Domain::new(config, &env.limits);
    linked(&mut domain, &env, Box::new([JOB]));
    let (part, task) = (Token::new(5), fixtures::RUN.raw());
    domain.first.keep_workspace(task, part, Box::from(b"workspace".as_slice()));
    let mut decision = domain.journal.decide();
    route_claim(
        &mut domain,
        &mut decision,
        core::ClaimedRun::Job {
            kind: JOB.kind,
            spec: b"spec".as_slice().into(),
            deadline: JOB.deadline,
            result: JOB.result,
            grants: Box::new([]),
        },
        Box::new([jig_domain_contract::parts::PartRef { connector: 1, part, size: 9 }]),
    );
    let Delivery::AssignedJob { channel, job, items } = release_claimed(&mut domain, &env, decision) else {
        panic!("job delivery");
    };
    assert_eq!(channel, fixtures::CHANNEL);
    assert_eq!((job.run, job.attempt, job.kind.0), (fixtures::RUN, fixtures::ATTEMPT, 7));
    assert_eq!(job.spec.as_ref(), b"spec");
    assert_eq!(job.workspace, Some(host::Workspace { workstream: task, items: fixtures::RUN }));
    assert_eq!(items.as_deref(), Some(b"workspace".as_slice()));
}

fn claimed_task(domain: &mut Domain, env: &Env<Limits>) {
    let task = fixtures::RUN.raw();
    let attempt = fixtures::ATTEMPT.raw();
    let task_env = env.with(env.limits.engine.tasks);
    let tasks = &mut test_access::core_mut(&mut domain.engine).tasks;
    let mut out = Queue::uncapped();
    for event in [
        tasks::Event::Check,
        tasks::Event::Restored,
        tasks::Event::OpenPeriod {
            reply_to: skein_lib::ReplyTo::new(Token::new(1)),
            project: 1,
            period: 1,
            budget: 100,
        },
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: skein_lib::ReplyTo::new(Token::new(2)),
            creator: tasks::Party::Deployment { project: 1 },
            batch: Box::new([tasks::New {
                wake_mark: false,
                recipe: None,
                recipes: None,
                symbols: Box::new([]),
                charter: None,
                cadence: None,
                charter_scope: tasks::CharterScope::Project,
                number: task,
                project: 1,
                label: 0,
                flags: tasks::Flags::PLAIN,
                executor: tasks::Executor::Agent { charter: 1 },
                llm: None,
                spec: tasks::Spec {
                    job: None,
                    asks: false,
                    words: b"work".as_slice().into(),
                    parameters: Box::new([]),
                    inputs: Box::new([]),
                },
                contract: tasks::Contract::Report { words: 128 },
                deadline: tasks::Deadline::Named,
                authority: fixtures::run().authority,
                numbers: tasks::Numbers { budget: 100, spent: 0, spent_below: 0, reserved: 0 },
                funder: tasks::Funder::Period { project: 1, period: 1 },
                dependencies: Box::new([]),
                holdings: Box::new([]),
                wake: tasks::WakePolicy::DEFAULT,
                recurring: None,
                tracked: None,
            }]),
        },
        tasks::Event::Prepare { reply_to: skein_lib::ReplyTo::new(Token::new(3)), task },
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            offered: tasks::Reasons::ALL,
            reasons: tasks::Reasons::FIRST,
            reply_to: skein_lib::ReplyTo::new(Token::new(4)),
            task,
            attempt,
            resumed: false,
            budget: 20,
            account: None,
            writes: Box::new([]),
        },
    ] {
        tasks::step(tasks, &task_env, event, &mut out);
    }
    assert_eq!(tasks.task(task).expect("fixture task").attempt, attempt, "claimed fixture: {out:?}");
    proof(domain);
}

#[test]
fn a_deferred_scripted_end_survives_adoption() {
    let mut domain = fixtures::domain();
    let env = fixtures::env();
    let (run, attempt) = (fixtures::RUN, fixtures::ATTEMPT);
    claimed_task(&mut domain, &env);
    fleet_ready(&mut domain, &env);
    let mut hello = fixtures::hello();
    hello.hosting = Box::new([jig_domain_link::Hosting { run, attempt, phase: jig_domain_link::Phase::Active }]);
    host_input(&mut domain, &env, link::Event::Hello { worker: 0, hello });
    let end = tasks::End::Suspended(tasks::Suspended {
        worker: 1,
        why: tasks::SuspendWhy::Restarted,
        window: Duration::from_secs(10),
    });
    crate::step(
        &mut domain,
        &env,
        Event::Answer {
            channel: CHANNEL.0,
            task: run.raw(),
            attempt: attempt.raw(),
            cumulative: 0,
            end: end.clone(),
            read: None,
            refused: Box::new([]),
        },
    );
    let attempts = test_access::core(&domain.engine).fleet.attempt_views().into_boxed();
    let [held] = attempts.as_ref() else { panic!("one held attempt: {attempts:?}") };
    assert_eq!((held.run, held.attempt, held.state), (run, attempt, fleet::AttemptState::Kept));
    assert!(domain.now.is_empty(), "the fleet has not handed out the end");
    crate::step(
        &mut domain,
        &env,
        crate::test_support::drive(crate::test_support::fleet_input(fleet::Event::Adopt {
            reply_to: skein_lib::ReplyTo::new(run),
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
        })),
    );
    assert!(domain.now.is_empty(), "the root can still read a deferred scripted answer on adoption");
    let proof =
        test_access::core(&domain.engine).runs.proof(run.raw()).expect("the accepted attempt still has its proof");
    assert_eq!(proof.terminal.as_ref().expect("adoption settled the attempt").end, end);
}
