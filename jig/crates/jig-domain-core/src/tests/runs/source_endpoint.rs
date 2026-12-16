//! One model, either source, with the same check at every observation and claim seam.
#![expect(clippy::disallowed_methods, reason = "stories build fixtures and inspect prepared charters")]
use super::run_choice::{account, inventory, login, placement_fleet, placement_with_worker_and_planner};
use crate::engine::application;
use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use crate::tests::*;
use jig_domain_link::{EndpointBound, Form, Grant, Hello, LoginState, Scheme, SourceName};

const TASK: u64 = 1;
const FIRST: Token = Token::new(7);
const SECOND: Token = Token::new(11);
const KEY: u32 = 1;
const LOGIN: u32 = 3;
const PROGRAM: u32 = 1;
const DIRECT: u32 = 3;

fn fixture(program: bool, key: bool) -> (Core, Limits) {
    fixture_with_other(program, key, false)
}
fn fixture_with_other(program: bool, key: bool, other: bool) -> (Core, Limits) {
    endpoint_fixture(program, key, other, None, None)
}

fn endpoint_fixture(
    program: bool,
    key: bool,
    other: bool,
    own_worker: Option<u32>,
    planner: Option<u16>,
) -> (Core, Limits) {
    let (mut core, limits) = placement_with_worker_and_planner(
        accounts::Holder::Party(1),
        accounts::Holder::Party(1),
        true,
        own_worker,
        planner,
    );
    core.settings.configured_mut().endpoints = Box::new([
        EndpointFacts {
            providers: Box::new([1]),
            direct: Box::new([]),
            number: PROGRAM,
            dialect: 3,
            program: Some(b"claude_code".as_slice().into()),
        },
        EndpointFacts { providers: Box::new([]), direct: Box::new([1]), number: DIRECT, dialect: 3, program: None },
    ]);
    core.settings.configured_mut().models[1].program = core.settings.configured().models[0].program.clone();
    core.settings.current_mut().test_charter_mut(1).policy.alternatives =
        Box::new([core.settings.configured().models[1].clone()]);
    let mut providers = core.settings.configured().llm_providers.providers.to_vec();
    providers[0].offers.key = true;
    providers[0].offers.programs = Box::new([b"claude_code".as_slice().into()]);
    providers[1].offers.key = true;
    providers[1].offers.programs = Box::new([b"claude_code".as_slice().into()]);
    core.settings.configured_mut().llm_providers.providers = providers.into();
    core.accounts = accounts::Domain::new(&limits.accounts, core.settings.configured().llm_providers.clone());
    account(
        &mut core,
        &limits,
        accounts::Event::Restore {
            record: accounts::Stored::Account {
                list: None,
                number: 0,
                provider: 1,
                holder: accounts::Holder::Party(1),
                place: 0,
                uses: Some(Box::new([Use::Project(1)])),
                subject: Box::new([]),
                display: Box::new([]),
            },
        },
    );
    if program {
        account(
            &mut core,
            &limits,
            accounts::Event::Restore {
                record: accounts::Stored::Source {
                    account: 0,
                    number: LOGIN,
                    place: 0,
                    kind: accounts::Kind::Program,
                    name: b"personal".as_slice().into(),
                    held: None,
                },
            },
        );
        account(
            &mut core,
            &limits,
            accounts::Event::Restore {
                record: accounts::Stored::Issued {
                    number: LOGIN,
                    holder: accounts::Holder::Party(1),
                    name: b"personal".as_slice().into(),
                    signed_out: false,
                },
            },
        );
    }
    if key {
        restore_key_source(&mut core, &limits, 0, KEY);
    }
    if other {
        account(
            &mut core,
            &limits,
            accounts::Event::Restore {
                record: accounts::Stored::Account {
                    list: None,
                    number: 5,
                    provider: 2,
                    holder: accounts::Holder::Party(1),
                    place: 1,
                    uses: Some(Box::new([Use::Project(1)])),
                    subject: Box::new([]),
                    display: Box::new([]),
                },
            },
        );
        restore_key_source(&mut core, &limits, 5, 2);
    }
    account(&mut core, &limits, accounts::Event::Want);
    if other {
        key_grant(&mut core, &limits, 2);
    }
    if key {
        key_grant(&mut core, &limits, KEY);
    }
    core.fleet = placement_fleet(&core, &limits);
    fleet_event(
        &mut core,
        &limits,
        fleet::Event::Sources {
            sources: if program { Box::new([SourceName::new(b"personal").unwrap()]) } else { Box::new([]) },
        },
    );
    connect(&mut core, &limits, FIRST, &[PROGRAM, DIRECT], 8192, LoginState::Usable);
    connect(&mut core, &limits, SECOND, &[PROGRAM, DIRECT], 8192, LoginState::NotSignedIn);
    (core, limits)
}
fn restore_key_source(core: &mut Core, limits: &Limits, account_number: u32, number: u32) {
    account(
        core,
        limits,
        accounts::Event::Restore {
            record: accounts::Stored::Source {
                account: account_number,
                number,
                place: 1,
                kind: accounts::Kind::Key,
                name: Box::new([]),
                held: None,
            },
        },
    );
}
fn key_grant(core: &mut Core, limits: &Limits, source: u32) {
    account(
        core,
        limits,
        accounts::Event::Component(accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Key),
            account: source,
            generation: 1,
            valid: Duration::from_secs(60),
        }),
    );
}
fn fleet_event(core: &mut Core, limits: &Limits, event: fleet::Event) {
    let mut out = Queue::uncapped();
    fleet::step(&mut core.fleet, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet }, event, &mut out);
}
fn connect(core: &mut Core, limits: &Limits, channel: Token, endpoints: &[u32], window: u32, state: LoginState) {
    let mut bounds = fixtures::bounds();
    bounds.endpoints =
        endpoints.iter().map(|endpoint| EndpointBound { endpoint: *endpoint, window, output: 1024 }).collect();
    fleet_event(
        core,
        limits,
        fleet::Event::Hello {
            worker: if channel == fixtures::ENGINE { fixtures::OWN_POSITION } else { u32::from(channel == SECOND) },
            channel,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds,
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    );
    if channel != fixtures::ENGINE {
        let logins: Box<[jig_domain_link::Login]> =
            if core.accounts.source(LOGIN).is_some() { Box::new([login(b"personal", state)]) } else { Box::new([]) };
        inventory(core, limits, channel, logins);
    }
}
fn prepare(core: &mut Core, limits: &Limits) -> (Box<RunCharter>, Box<[Grant]>) {
    let (_, assignment, _) = prepare_for(core, limits, TASK, 0);
    (assignment.run, assignment.grants)
}

fn prepare_for(core: &mut Core, limits: &Limits, task: u64, guide_limit: u32) -> (u64, Box<Assignment>, Box<[Output]>) {
    use jig_domain_contract::{self as contract, parts};

    let connector = super::briefs::SERVING;
    let part = Token::new(10);
    super::briefs::prepare(core, limits, task);
    let attempt = core.preparation.attempt(task).unwrap();
    let out = super::briefs::plan_fixture(core, limits, task);
    let out = if guide_limit == 0 {
        out
    } else {
        let plan = contract::Up::Parts(parts::Up::Planned {
            task,
            sections: Box::new([]),
            workspace: parts::Workspace::Items(parts::Items {
                optional: Box::new([]),
                token: part,
                size: 0,
                writes: Box::new([]),
                holds: Box::new([]),
                credentials: Box::new([]),
                guide_limit,
            }),
        });
        let planned = watch_connector_outputs(core, limits, connector, plan);
        let mut asked = None;
        for output in &planned {
            if let Output::Port(Request::Ask(
                jig_domain_contract::Connector(source),
                contract::Ask::Parts(parts::Ask::Claim { request, task: owner, attempt: issued, part: item, .. }),
            )) = output
            {
                assert_eq!((*source, *owner, *issued, *item), (connector, task, attempt, part));
                assert!(asked.replace(*request).is_none());
            }
        }
        let request = asked.expect("the workspace was offered for claim");
        watch_connector_outputs(
            core,
            limits,
            connector,
            contract::Up::Parts(parts::Up::Claim { request, part, taken: true }),
        )
    };
    let mut writes = List::with_capacity(u32::try_from(out.len()).unwrap());
    let mut assigned = None;
    for request in out {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Held(held)) => {
                if let Peer::Hosting(Assemble::Claimed(claimed)) = held
                    && let ClaimedRun::Agent { assignment, .. } = claimed.run
                {
                    assert_eq!(claimed.attempt, attempt);
                    assert!(assigned.replace(assignment).is_none());
                }
            }
            write @ Output::Port(Request::Write(_)) => writes.push(write).unwrap(),
            Output::Port(Request::Ask(..) | Request::AskDecided(..) | Request::Now(_)) | Output::Host(_) => {}
        }
    }
    assert!(core.claim_bindings_usable(task, attempt));
    (attempt, assigned.expect("claimed agent"), writes.into_boxed())
}

#[test]
fn a_sources_endpoint_agrees_from_readiness_through_assignment() {
    for program in [false, true] {
        for channel in [FIRST, SECOND] {
            let (mut core, limits) = fixture(program, true);
            if channel == SECOND {
                fleet_event(&mut core, &limits, fleet::Event::Draining { channel: FIRST });
            }
            let source = if program && channel == FIRST { LOGIN } else { KEY };
            let endpoint = if source == LOGIN { PROGRAM } else { DIRECT };
            let coverage = core.account_coverage(tasks::Payer::Project(1), Some(1));
            assert_eq!(
                core.model_readiness(
                    tasks::Payer::Project(1),
                    coverage.as_slice(),
                    &core.settings.configured().models[0]
                )
                .0,
                Readiness::Usable
            );
            let offer = core.offer(tasks::Payer::Project(1), 1, tasks::Models::ALL);
            assert!(offer.as_slice().iter().any(|row| row.model == 0 && row.accounts.as_slice() == [0]));
            assert_eq!(
                core.preview_llm(Some(1), 1, tasks::Models::ALL, offer.as_slice(), None).unwrap().main.unwrap().model,
                0
            );
            assert_eq!(
                core.account_llm(1, tasks::Models::ALL, tasks::Payer::Project(1), 1, 0).unwrap().main.unwrap().model,
                0
            );
            let choice = core.run_choice(TASK).unwrap();
            assert_eq!((choice.placement.channel, choice.accounts[0].source), (channel, source));
            let (run, grants) = prepare(&mut core, &limits);
            assert_eq!(run.policy.model.endpoint, endpoint);
            assert_eq!(run.policy.alternatives[0].endpoint, endpoint);
            assert_eq!(run.sources.as_ref(), [Some(source), Some(source)]);
            assert_eq!(grants.len(), 1);
            assert_eq!(grants[0].account, source);
            assert_eq!(
                grants[0].form,
                if source == LOGIN {
                    Form::Program(SourceName::new(b"personal").unwrap())
                } else {
                    Form::Credential(Scheme::Key)
                }
            );
            assert_eq!(core.settings.configured().models[0].endpoint, PROGRAM);
            if program && channel == SECOND {
                inventory(&mut core, &limits, SECOND, Box::new([login(b"personal", LoginState::Usable)]));
                assert!(!core.claim_bindings_usable(TASK, core.runs.proof(TASK).unwrap().attempt));
            }
        }
    }
}

#[test]
fn a_login_only_account_keeps_the_program_endpoint() {
    let (mut core, limits) = fixture(true, false);
    let (run, grants) = prepare(&mut core, &limits);
    assert_eq!(run.policy.model.endpoint, PROGRAM);
    assert_eq!(run.policy.alternatives[0].endpoint, PROGRAM);
    assert_eq!(grants[0].form, Form::Program(SourceName::new(b"personal").unwrap()));
    assert_eq!(grants[0].account, LOGIN);
}

#[test]
fn a_globally_limited_login_holds_both_ways() {
    let (mut core, limits) = fixture(true, true);
    account(&mut core, &limits, accounts::Event::Limited { account: LOGIN, reset: None });
    assert_eq!(
        core.run_choice(TASK),
        Err(RunWait::Account {
            account: Some(0),
            source: Some(LOGIN),
            why: accounts::WaitWhy::Source(accounts::State::Limited { until: None })
        })
    );
    assert!(core.offer(tasks::Payer::Project(1), 1, tasks::Models::ALL).is_empty());
}

#[test]
fn host_bounds_follow_the_source_not_the_stored_model() {
    for (endpoints, window, usable) in
        [(&[PROGRAM][..], 8192, false), (&[DIRECT][..], 8192, true), (&[DIRECT][..], 1, false)]
    {
        let (mut core, limits) = fixture(false, true);
        core.fleet = placement_fleet(&core, &limits);
        connect(&mut core, &limits, FIRST, endpoints, window, LoginState::NotSignedIn);
        assert_eq!(core.run_choice(TASK).is_ok(), usable);
        assert_eq!(!core.offer(tasks::Payer::Project(1), 1, tasks::Models::ALL).is_empty(), usable);
        let coverage = core.account_coverage(tasks::Payer::Project(1), Some(1));
        assert_eq!(
            core.model_readiness(tasks::Payer::Project(1), coverage.as_slice(), &core.settings.configured().models[0])
                .0
                == Readiness::Usable,
            usable
        );
    }
    let (mut core, limits) = fixture(true, true);
    core.fleet = placement_fleet(&core, &limits);
    fleet_event(
        &mut core,
        &limits,
        fleet::Event::Sources { sources: Box::new([SourceName::new(b"personal").unwrap()]) },
    );
    connect(&mut core, &limits, FIRST, &[DIRECT], 8192, LoginState::Usable);
    connect(&mut core, &limits, SECOND, &[DIRECT], 8192, LoginState::NotSignedIn);
    let choice = core.run_choice(TASK).unwrap();
    assert_eq!((choice.placement.channel, choice.accounts[0].source), (SECOND, KEY));
    let (run, _) = prepare(&mut core, &limits);
    assert_eq!(run.policy.model.endpoint, DIRECT);
    core.fleet = placement_fleet(&core, &limits);
    connect(&mut core, &limits, SECOND, &[PROGRAM], 8192, LoginState::NotSignedIn);
    assert!(!core.claim_bindings_usable(TASK, core.runs.proof(TASK).unwrap().attempt));
    let (mut core, mut limits) = endpoint_fixture(true, true, false, Some(fixtures::OWN_POSITION + 1), None);
    limits.fleet.engine_slots = 1;
    core.settings.current_mut().test_charter_mut(1).hosts = fleet::Kinds::Engine;
    core.fleet = placement_fleet(&core, &limits);
    connect(&mut core, &limits, fixtures::ENGINE, &[DIRECT], 8192, LoginState::Usable);
    let choice = core.run_choice(TASK).unwrap();
    assert_eq!(choice.placement.kind, fleet::HostKind::Engine);
    assert_eq!(choice.accounts[0].source, KEY);
    drop(prepare(&mut core, &limits));
    let proof = core.runs.proof_mut(TASK).unwrap();
    assert_eq!(proof.placement, Some(fixtures::ENGINE));
    proof.placement = None;
    let attempt = proof.attempt;
    assert!(core.claim_bindings_usable(TASK, attempt), "an engine proof without a placement uses its own link");
}

#[test]
fn another_providers_program_model_takes_its_own_direct_way() {
    for program_main in [false, true] {
        for direct in [false, true] {
            let (mut core, limits) = fixture_with_other(program_main, true, true);
            core.settings.configured_mut().models[2].program = Some(b"claude_code".as_slice().into());
            core.settings.current_mut().test_charter_mut(1).policy.alternatives =
                Box::new([core.settings.configured().models[1].clone(), core.settings.configured().models[2].clone()]);
            if direct {
                let mut endpoints = core.settings.configured().endpoints.to_vec();
                endpoints.push(EndpointFacts {
                    providers: Box::new([2]),
                    direct: Box::new([]),
                    number: 2,
                    dialect: 3,
                    program: Some(b"claude_code".as_slice().into()),
                });
                endpoints.push(EndpointFacts {
                    providers: Box::new([]),
                    direct: Box::new([2]),
                    number: 4,
                    dialect: 3,
                    program: None,
                });
                core.settings.configured_mut().endpoints = endpoints.into();
            }
            core.fleet = placement_fleet(&core, &limits);
            fleet_event(
                &mut core,
                &limits,
                fleet::Event::Sources {
                    sources: if program_main {
                        Box::new([SourceName::new(b"personal").unwrap()])
                    } else {
                        Box::new([])
                    },
                },
            );
            connect(&mut core, &limits, FIRST, &[PROGRAM, 2, DIRECT, 4], 8192, LoginState::Usable);
            let (run, grants) = prepare(&mut core, &limits);
            assert_eq!(run.policy.alternatives.len(), if direct { 2 } else { 1 });
            assert_eq!(grants.len(), if direct { 2 } else { 1 });
            if direct {
                assert_eq!(run.policy.alternatives[1].endpoint, 4);
                assert_eq!(run.sources[2], Some(2));
                assert_eq!(grants[1].form, Form::Credential(Scheme::Key));
            }
        }
    }
}

const WITH_SET: u64 = 2;
const CHARTER_REVISION: u64 = 4;
const WORKSPACE_DIRS: u32 = 2;

fn claim_run(core: &mut Core, limits: &Limits, task: u64, guide_limit: u32) -> (u64, u32, Box<[Output]>) {
    let (attempt, assignment, out) = prepare_for(core, limits, task, guide_limit);
    (attempt, assignment.run.revision, out)
}

fn attempt_put(out: &[Output]) -> Option<&tasks::AttemptRow> {
    for request in out {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Attempt(row))))) = request {
            return Some(row);
        }
    }
    None
}

#[test]
fn claims_record_the_prepared_revision_and_the_tasks_set() {
    let (mut core, limits) = endpoint_fixture(false, true, false, None, Some(super::briefs::SERVING));
    let set = project_charters::set(CHARTER_REVISION);
    let source = set.source.clone();
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Application(application::In::Charters { set, followers: Box::new([]) }),
    );
    make_task(&mut core, &limits, WITH_SET);
    for (task, charters, source) in [(TASK, 0, Box::from([])), (WITH_SET, CHARTER_REVISION, source)] {
        let (attempt, revision, out) = claim_run(&mut core, &limits, task, WORKSPACE_DIRS);
        let stored = attempt_put(&out).expect("claim put");
        assert_eq!(stored.attempt, attempt);
        let expected = RunSources { build: "test-build".into(), settings: revision, charters, source, guides: None };
        assert_eq!(stored.sources, Some(expected.clone()));
        assert_eq!(attempt_from_row(stored).sources, Some(expected));
    }
}

fn guide() -> Guide {
    Guide {
        workspace: "acme/shop".into(),
        commit: "abc".into(),
        path: "AGENTS.md".into(),
        digest: [23; 32],
        bytes: 11,
        whole: true,
    }
}

fn report(core: &mut Core, limits: &Limits, attempt: u64, guides: Box<[Guide]>) -> Box<[Output]> {
    watch_outputs(core, limits, CoreEvent::Tasks(tasks::Event::RunGuides { task: TASK, attempt, guides }))
}

#[test]
fn guide_reports_replace_unreported_only_once_while_open() {
    let (mut core, limits) = endpoint_fixture(false, true, false, None, Some(super::briefs::SERVING));
    let (attempt, _, _) = claim_run(&mut core, &limits, TASK, WORKSPACE_DIRS);
    assert!(report(&mut core, &limits, attempt.checked_add(1).unwrap(), Box::new([guide()])).is_empty());
    let out = report(&mut core, &limits, attempt, Box::new([]));
    assert_eq!(attempt_put(&out).unwrap().sources.as_ref().unwrap().guides, Some(Box::from([])));
    assert!(report(&mut core, &limits, attempt, Box::new([guide()])).is_empty());
    send_task(
        &mut core,
        &limits,
        tasks::Event::Activation {
            reads_project: false,
            reply_to: ReplyTo::new(Token::new(TASK)),
            task: TASK,
            attempt,
            end: tasks::End::Parked,
            saved: None,
            cause: tasks::Cause::Unpriced,
            stopped: jig_domain_tasks::RunStop::empty(),
        },
    );
    assert!(report(&mut core, &limits, attempt, Box::new([guide()])).is_empty());
}

#[test]
fn oversize_guide_reports_do_not_consume_the_open_attempts_report() {
    let (mut core, limits) = endpoint_fixture(false, true, false, None, Some(super::briefs::SERVING));
    let (attempt, _, _) = claim_run(&mut core, &limits, TASK, WORKSPACE_DIRS);
    let beyond = "é".repeat((tasks::GUIDE_TEXT_BYTES / 2).checked_add(1).unwrap()).into_boxed_str();
    let oversize: [Box<[Guide]>; 4] = [
        Box::new([guide(), guide(), guide()]),
        Box::new([guide(), Guide { workspace: beyond.clone(), ..guide() }]),
        Box::new([guide(), Guide { commit: beyond.clone(), ..guide() }]),
        Box::new([guide(), Guide { path: beyond, ..guide() }]),
    ];
    for guides in oversize {
        assert!(report(&mut core, &limits, attempt, guides).is_empty());
    }
    let exactly = "é".repeat(tasks::GUIDE_TEXT_BYTES / 2).into_boxed_str();
    let valid =
        Box::new([guide(), Guide { workspace: exactly.clone(), commit: exactly.clone(), path: exactly, ..guide() }]);
    let out = report(&mut core, &limits, attempt, valid.clone());
    assert_eq!(attempt_put(&out).unwrap().sources.as_ref().unwrap().guides.as_deref(), Some(valid.as_slice()));
}

#[test]
fn chosen_policy_reads_the_prepared_model_after_a_return() {
    use jig_domain_contract::{ModelMove, ModelMoves};

    const CHARTER: u32 = 1;
    const HELD: u32 = 1;
    const OWN: u8 = 1;
    const STOCK: u8 = 2;
    const OWN_ONLY_EFFORT: u8 = 1;
    const STOCK_DEFAULT: u8 = 0;
    let (mut core, limits) = endpoint_fixture(false, true, false, None, Some(super::briefs::SERVING));
    let mut own = core.settings.configured().models[usize::from(OWN)].clone();
    own.efforts = Box::new([b"low".as_slice().into(), b"high".as_slice().into()]);
    own.effort = Some(b"low".as_slice().into());
    core.settings.configured_mut().models[usize::from(OWN)] = own.clone();
    core.settings.current_mut().test_charter_mut(CHARTER).policy.alternatives = Box::new([own.clone()]);
    let settings = core.settings.configured();
    let charter = charters::one_models(core.charter(CHARTER).unwrap(), HELD, settings);
    let catalogue = charters::catalogue(settings);
    send_task(&mut core, &limits, tasks::Event::Charters { newest: HELD, charters: Box::new([charter]), catalogue });
    let mut row = new_row(&core, WITH_SET, tasks::Funder::Period { project: 1, period: 1 }, None);
    row.llm = Some(tasks::LlmChoice {
        main: Some(tasks::ModelEffort { model: OWN, effort: Some(OWN_ONLY_EFFORT), speed: None }),
        subagents: Some(Box::default()),
        later: None,
        account: None,
    });
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([row]));
    let (attempt, assignment, _) = prepare_for(&mut core, &limits, WITH_SET, WORKSPACE_DIRS);
    let mut prepared = own.clone();
    prepared.effort = Some(b"high".as_slice().into());
    let bound = Model { endpoint: DIRECT, program: None, ..prepared.clone() };
    assert_eq!(assignment.run.policy.model, bound);

    let mut stock = own.clone();
    stock.efforts = Box::new([b"medium".as_slice().into()]);
    stock.effort = Some(b"medium".as_slice().into());
    let original_main = core.settings.configured().models[0].clone();
    core.settings.configured_mut().models = Box::new([original_main, Model::hole(), stock]);
    let settings = core.settings.configured();
    let charter = charters::one_models(core.charter(CHARTER).unwrap(), HELD, settings);
    let catalogue = charters::catalogue(settings);
    send_task(
        &mut core,
        &limits,
        tasks::Event::Charters { newest: HELD + 1, charters: Box::new([charter]), catalogue },
    );
    send_task(
        &mut core,
        &limits,
        tasks::Event::ModelsMoved {
            moves: Box::new(ModelMoves {
                moves: Box::new([ModelMove {
                    from: OWN,
                    to: STOCK,
                    efforts: Box::new([Some(STOCK_DEFAULT), Some(STOCK_DEFAULT)]),
                    unset: Some(STOCK_DEFAULT),
                    stock_efforts: Box::new([skein_lib::Name::from_checked(b"medium").expect("fixture effort")]),
                    speeds: Box::default(),
                }]),
            }),
            moving: false,
        },
    );
    let task = core.tasks.task(WITH_SET).expect("claimed task");
    assert_eq!(task.llm().expect("moved choice").main.unwrap().model, STOCK);
    assert_eq!(core.chosen_policy(WITH_SET).model, prepared);

    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Tasks(tasks::Event::Activation {
            reads_project: false,
            reply_to: ReplyTo::new(Token::new(WITH_SET)),
            task: WITH_SET,
            attempt,
            end: tasks::End::Parked,
            saved: None,
            cause: tasks::Cause::Unpriced,
            stopped: jig_domain_tasks::RunStop::empty(),
        }),
    );
    assert_eq!(core.tasks.task(WITH_SET).expect("parked task").settings.run, None);
    assert_eq!(core.chosen_policy(WITH_SET).model, own);
    let row = core.tasks.task(WITH_SET).unwrap();
    let shown = core.document_llm(row).unwrap().first.main;
    assert_eq!(shown.model, STOCK);
    assert_eq!(shown.effort.unwrap().as_bytes(), b"low");
}
