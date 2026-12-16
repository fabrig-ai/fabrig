//! Job admission (jig/docs/design/domain/engine/executors.md, 5).
use crate::documents::{TaskRunWait, TaskWaitRefused, run_wait};
use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use crate::tests::new_core;
use crate::tests::*;
use jig_domain_contract::parts;
use jig_domain_fleet::{JobRefusal, JobShort, JobShortfall};
use jig_domain_link::{Form, JobBound, JobKind, PauseState};

const SHORT: Token = Token::new(11);
const COVERING: Token = Token::new(12);
const JOB_WRITE: u16 = 5;

fn bound() -> JobBound {
    JobBound { kind: JobKind(7), spec: 64, result: 32, deadline: Duration::from_secs(60) }
}

fn member() -> Delegate {
    Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: jig_domain_tasks::CharterScope::Project,
        executor: tasks::Executor::Job { kind: 7 },
        spec: tasks::Spec {
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
            asks: false,
            job: Some(Box::new(tasks::JobSpec {
                bytes: Box::new([0; 64]),
                deadline: Duration::from_secs(60),
                worker: None,
            })),
        },
        contract: tasks::Contract::Report { words: 100 },
        authority: task_authority(&authority_value(0, Box::new([]))),
        deadline: tasks::Deadline::Named,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: people::Budget::Named,
    }
}

fn job_member(jobs: &[JobBound], member: &mut Delegate) -> Result<(), tasks::Refusal> {
    let (core, _) = core();
    crate::runs::delegation::job_member(jobs, core.settings.current(), member)
}

/// The application declares job kinds and their bounds (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_declared_job_within_its_bounds_takes_its_kinds_result_bound_as_its_contract() {
    let mut member = member();
    assert_eq!(job_member(&[bound()], &mut member), Ok(()));
    assert_eq!(member.contract, tasks::Contract::Job { bytes: 32 });
    assert_eq!(member.llm, None);
}

/// The application declares job kinds and their bounds (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_job_of_an_undeclared_kind_is_refused() {
    assert_eq!(job_member(&[], &mut member()), Err(tasks::Refusal::Executor));
    let mut member = member();
    member.executor = tasks::Executor::Job { kind: 9 };
    assert_eq!(job_member(&[bound()], &mut member), Err(tasks::Refusal::Executor));
}

/// The application declares job kinds and their bounds (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_job_past_its_kinds_spec_or_deadline_is_refused() {
    let mut member = member();
    member.spec.job.as_mut().expect("job spec").bytes = Box::new([0; 65]);
    assert_eq!(job_member(&[bound()], &mut member), Err(tasks::Refusal::Spec));
    member.spec.job.as_mut().expect("job spec").bytes = Box::new([0; 64]);
    member.spec.job.as_mut().expect("job spec").deadline = Duration::from_secs(61);
    assert_eq!(job_member(&[bound()], &mut member), Err(tasks::Refusal::Spec));
}

/// The application declares job kinds and their bounds (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_job_without_its_spec_is_refused() {
    let mut member = member();
    member.spec.job = None;
    assert_eq!(job_member(&[bound()], &mut member), Err(tasks::Refusal::Spec));
}

/// The application declares job kinds and their bounds (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_job_naming_an_llm_is_refused() {
    let mut member = member();
    member.llm = Some(tasks::LlmChoice {
        later: None,
        account: None,
        main: Some(tasks::ModelEffort { model: 0, effort: None, speed: None }),
        subagents: Some(Box::new([])),
    });
    assert_eq!(job_member(&[bound()], &mut member), Err(tasks::Refusal::Executor));
}

/// The application declares job kinds and their bounds (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_jobs_delegation_executor_names_its_kind() {
    let (core, _) = core();
    assert_eq!(core.delegation_executor(1, tasks::Executor::Job { kind: 7 }), Some(authority::Executor::Job(7)));
}

/// The application declares job kinds and their bounds (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn configured_job_bounds_fit_at_the_tasks_childs_limits() {
    let limits = limits();
    let mut config = config(7);
    config.jobs = Box::new([JobBound { spec: limits.tasks.spec_bytes, result: limits.tasks.result_bytes, ..bound() }]);
    let core = new_core(config, &limits).expect("job bounds fit the tasks child");
    assert_eq!(
        core.config.jobs(),
        &[JobBound { spec: limits.tasks.spec_bytes, result: limits.tasks.result_bytes, ..bound() }]
    );
}

fn due_job() -> (Core, Limits) {
    due_job_with_holds(Box::new([]))
}

fn due_job_with_holds(holds: Box<[tasks::Name]>) -> (Core, Limits) {
    ready_job(holds, &limits())
}

pub(super) fn ready_job(holds: Box<[tasks::Name]>, limits: &Limits) -> (Core, Limits) {
    let (mut core, limits) = make_due_job(holds, limits);
    job_hello(&mut core, &limits, COVERING, 1, Box::new([bound()]));
    (core, limits)
}

pub(super) fn due_job_without_host(holds: Box<[tasks::Name]>) -> (Core, Limits) {
    make_due_job(holds, &limits())
}

fn make_due_job(holds: Box<[tasks::Name]>, limits: &Limits) -> (Core, Limits) {
    job_with_planners(holds, limits, &[1])
}

fn job_with_planners(holds: Box<[tasks::Name]>, limits: &Limits, planners: &[u16]) -> (Core, Limits) {
    let mut core = job_parent_with_planners(holds, limits, planners);
    let row = new_job(&core);
    fixtures::make_batch(&mut core, limits, tasks::Party::Task(2), Box::new([row]));
    assert!(core.tasks.task(1).is_some(), "job fixture");
    core.lifecycle.set_opened_for_test(true);
    (core, *limits)
}

fn job_parent_with_planners(holds: Box<[tasks::Name]>, limits: &Limits, planners: &[u16]) -> Core {
    let mut config = config(41);
    config.jobs = Box::new([bound()]);
    let mut declarations = empty_declarations(&config);
    for declaration in &mut declarations {
        declaration.plans = planners.contains(&declaration.connector.0);
    }
    let mut core = core_with_declarations(config, limits, &declarations);
    let grant = authority::Grant {
        connector: 1,
        kind: JOB_WRITE,
        pattern: authority::Pattern { segments: Box::new([]), last: authority::Last::Open(Box::new([])) },
    };
    let mut rules = core.authority.rules().clone();
    let mut policy = core.authority.policy(1).expect("fixture project").clone();
    rules.ceiling.grants = Box::new([grant.clone()]);
    policy.roles[0].authority.grants = Box::new([grant.clone()]);
    policy.ceiling.grants = Box::new([grant]);
    core.authority = authority::Domain::new(rules, limits.authority).expect("fixture grants");
    let mut out = Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy }, &mut out);
    for resource in &holds {
        let hold = tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits };
        send_task(&mut core, limits, tasks::Event::Resource { name: resource.clone(), hold });
        send_task(
            &mut core,
            limits,
            tasks::Event::ResourceAccess {
                project: 1,
                name: resource.clone(),
                access: tasks::ResourceAccess::Writable,
            },
        );
    }
    send_task(&mut core, limits, tasks::Event::Check);
    send_task(&mut core, limits, tasks::Event::Restored);
    send_task(
        &mut core,
        limits,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(900)), project: 1, period: 1, budget: 1000 },
    );
    let mut parent = new_row(&core, 2, tasks::Funder::Period { project: 1, period: 1 }, None);
    parent.executor = tasks::Executor::Procedure { connector: 1, code: 1 };
    let mut holdings = List::with_capacity(limits.tasks.holdings);
    for resource in holds {
        holdings.push(tasks::Holding::Write { resource, kind: 1, idle_bound: None }).expect("fixture holdings");
    }
    parent.holdings = holdings.into_boxed();
    fixtures::make_batch(&mut core, limits, tasks::Party::Person(1), Box::new([parent]));
    assert!(core.tasks.task(2).is_some(), "procedure fixture");
    core
}

fn new_job(core: &Core) -> tasks::New {
    let mut row = new_row(core, 1, tasks::Funder::Task(2), None);
    let job = member();
    row.executor = job.executor;
    row.spec = job.spec;
    row.spec.job.as_mut().expect("job payload").deadline = Duration::from_secs(1);
    row.contract = tasks::Contract::Job { bytes: 32 };
    row.flags = tasks::Flags::PLAIN;
    row.llm = None;
    row.numbers.budget = 0;
    row.authority.budget.spend = 0;
    row
}

/// A prepared connector batch checks the worker at admission too (jig/docs/design/domain/engine/fleet.md, 2).
#[test]
fn a_prepared_job_batch_may_only_name_a_current_worker() {
    let limits = limits();
    let mut core = job_parent_with_planners(Box::new([]), &limits, &[1]);
    core.lifecycle.set_opened_for_test(true);
    let env = Env { limits, now: Time::ZERO, wall: Wall::EPOCH };
    let parent = 2;
    let mut row = new_job(&core);
    let child = row.number;
    row.spec.job.as_mut().expect("job spec").worker = Some(3);
    let make = |row| jig_domain_contract::procedures::Up::Make {
        reply: None,
        creator: tasks::Party::Task(parent),
        maker: None,
        reads_project: false,
        batch: Box::new([row]),
        places: Box::new([]),
    };
    assert_eq!(core.check_make(&limits, &make(row.clone())), Err(tasks::Refusal::Spec));
    let out = connector_step(&mut core, &env, 1, jig_domain_contract::Up::Procedures(make(row.clone())));
    let mut refusal = None;
    for output in &out {
        if let Output::Port(Request::Now(Peer::Application(application::Out::RequestRefused { problem, .. }))) = output
        {
            assert!(refusal.replace(problem).is_none(), "one terminal reply");
        }
    }
    assert_eq!(refusal, Some(&tasks::Problem::new(Some(child), tasks::Refusal::Spec)));
    assert!(core.tasks.task(child).is_none());

    row.spec.job.as_mut().expect("job spec").worker = Some(2);
    assert_eq!(core.check_make(&limits, &make(row)), Ok(()));
}

/// A job's preparation and claim need no agent, account, brief or transcript
/// (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_due_job_claims_without_an_agent_or_transcript_and_hands_its_start_to_connectors() {
    let (mut core, limits) = due_job();
    let out = fire_activation(&mut core, &limits, 1);
    let mut attempt = None;
    for request in out {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Ask(
                jig_domain_contract::Connector(1),
                contract::Ask::Parts(parts::Ask::Plan(plan)),
            )) => {
                assert_eq!(plan.task, 1);
                assert_eq!(plan.executor, tasks::Executor::Job { kind: 7 });
                assert!(plan.documents.is_empty());
                assert!(plan.core.is_empty());
                assert_eq!((plan.slots, plan.budget), (0, 0));
                attempt = Some(plan.attempt);
            }
            Output::Port(Request::Write(_)) => {}
            other @ (Output::Port(Request::Ask(..) | Request::AskDecided(..) | Request::Held(_) | Request::Now(_))
            | Output::Host(_)) => {
                panic!("unexpected job activation: {other:?}");
            }
        }
    }
    let attempt = attempt.expect("connector plans a job");
    assert_eq!(core.tasks.task(1).expect("job").phase, tasks::Phase::Active(tasks::Active::Preparing));
    assert!(core.runs.transcripts_empty());
    let section = Token::new(91);
    let out = job_plan(
        &mut core,
        &limits,
        Box::new([parts::Section {
            token: section,
            kind: 1,
            name: b"unused",
            size: 1,
            limit: 1,
            priority: 0,
            required: true,
            document: None,
        }]),
        job_items(3, Box::new([])),
    );
    let mut dropped = false;
    for request in &out {
        if let Output::Port(Request::Ask(
            jig_domain_contract::Connector(1),
            contract::Ask::Parts(parts::Ask::Drop { task: 1, part }),
        )) = request
        {
            assert_eq!(*part, section);
            dropped = true;
        }
    }
    assert!(dropped, "a job drops the offered section");
    let mut asked = None;
    for request in &out {
        if let Output::Port(Request::Ask(
            jig_domain_contract::Connector(1),
            contract::Ask::Parts(parts::Ask::Claim {
                request,
                task: 1,
                attempt: named,
                part: JOB_WORKSPACE,
                requester,
                executor,
                optional,
            }),
        )) = request
        {
            assert_eq!(*named, attempt);
            assert_eq!(*requester, tasks::Party::Task(2));
            assert_eq!(*executor, tasks::Executor::Job { kind: 7 });
            assert!(optional.is_empty());
            assert!(asked.replace(*request).is_none());
        }
    }
    let request = asked.expect("the job's workspace connector judges the claim");
    assert_eq!(core.tasks.task(1).unwrap().phase, tasks::Phase::Active(tasks::Active::Preparing));
    let out = accept_job_workspace(&mut core, &limits, 1, request);
    let row = core.tasks.task(1).expect("claimed job");
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Claimed { attempt }));
    assert_eq!(row.numbers.reserved, 0);
    assert_eq!(row.kept_account(), None);
    let proof = core.runs.proof(1).expect("job proof");
    assert_eq!(proof.conversation, attempt);
    assert!(proof.accounts.is_empty());
    assert!(proof.credentials.is_empty());
    assert_eq!(proof.window, None);
    assert_eq!(proof.placement, None);
    assert_eq!(proof.host, fleet::HostKind::Worker);
    assert!(core.runs.transcripts_empty());
    let mut starts = 0_u32;
    let mut saved = false;
    for request in out {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Ask(
                jig_domain_contract::Connector(1),
                contract::Ask::Parts(parts::Ask::Claimed {
                    task: 1,
                    attempt: named,
                    part: JOB_WORKSPACE,
                    requester,
                    executor,
                    optional,
                }),
            )) => {
                assert_eq!(named, attempt);
                assert_eq!(requester, tasks::Party::Task(2));
                assert_eq!(executor, tasks::Executor::Job { kind: 7 });
                assert!(optional.is_empty());
            }
            Output::Port(Request::Held(held)) => {
                let Peer::Hosting(Assemble::Claimed(claimed)) = held else { panic!("claimed job") };
                let Claimed {
                    task: 1,
                    attempt: named,
                    project: 1,
                    run: ClaimedRun::Job { kind, spec, deadline, result, grants },
                    workspace,
                    requester,
                    in_work: false,
                } = *claimed
                else {
                    panic!("unexpected job handoff: {claimed:?}");
                };
                assert!(saved, "proof saved before connector handoff");
                assert_eq!(named, attempt);
                assert_eq!(requester, tasks::Party::Task(2));
                assert_eq!(kind, JobKind(7));
                assert_eq!(spec.as_ref(), [0; 64]);
                assert_eq!(deadline, Duration::from_secs(1));
                assert_eq!(result, 32);
                assert!(grants.is_empty());
                assert_eq!(workspace.as_ref(), [parts::PartRef { connector: 1, part: JOB_WORKSPACE, size: 3 }]);
                starts = starts.checked_add(1).unwrap();
            }
            Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::RunProof(_))))) => saved = true,
            Output::Port(Request::Write(_)) => {}
            other @ (Output::Port(Request::Ask(..) | Request::AskDecided(..) | Request::Now(_)) | Output::Host(_)) => {
                panic!("unexpected job claim: {other:?}");
            }
        }
    }
    assert_eq!(starts, 1);
    assert!(core.preparation.workspaces().is_empty());
}

/// A blocked start remains due, without preparing agent state
/// (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_due_job_is_remembered_until_decisions_open_and_preparation_is_ready() {
    let (mut core, limits) = due_job();
    core.lifecycle.set_opened_for_test(false);
    assert!(fire_activation(&mut core, &limits, 1).is_empty());
    assert_eq!(core.preparation.due_tasks().len(), 1);
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
    assert!(core.preparation.contexts().is_empty());
    assert!(core.runs.transcripts_empty());
    core.lifecycle.set_opened_for_test(true);
    assert!(core.due_ready(core.decision.now(), core.decision.wall()));
}

/// A job waits for its application's credentials, independently of LLM accounts
/// (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_jobs_credential_wait_keeps_it_due_and_its_claim_grants_only_the_application() {
    let (mut core, limits) = due_job();
    drop(fire_activation(&mut core, &limits, 1));
    let attempt = core.preparation.attempt(1).unwrap();
    drop(job_plan(&mut core, &limits, Box::new([]), job_items(0, Box::new([7]))));
    assert_eq!(core.tasks.task(1).expect("waiting job").phase, tasks::Phase::Active(tasks::Active::Due));
    assert!(core.runs.proof(1).is_none());
    assert_eq!(core.preparation.due_tasks().len(), 1);
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
    drop(watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Account(accounts::Event::Credential { number: 7, generation: 1, valid: Duration::from_secs(60) }),
    ));
    assert!(core.due_ready(core.decision.now(), core.decision.wall()));
    drop(fire_activation(&mut core, &limits, 1));
    let next = core.preparation.attempt(1).unwrap();
    assert!(next > attempt);
    let out = job_plan(&mut core, &limits, Box::new([]), job_items(0, Box::new([7])));
    let out = accept_job_workspace(&mut core, &limits, 1, job_claim_request(&out, 1));
    let mut selected = None;
    for request in &out {
        let Output::Port(Request::Held(held)) = request else { continue };
        let Peer::Hosting(Assemble::Claimed(claimed)) = held else { continue };
        let ClaimedRun::Job { grants, .. } = &claimed.run else { continue };
        selected = Some(grants);
    }
    let grants = selected.expect("job start with application grant");
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].form, Form::Application);
    assert_eq!(grants[0].account, 7);
    let proof = core.runs.proof(1).expect("job proof");
    assert_eq!(proof.credentials.as_ref(), [7]);
    assert!(proof.accounts.is_empty());
}

/// A job's deadline holds even when a credential would make it wait
/// (jig/docs/design/domain/engine/executors.md, 5).
#[test]
fn a_jobs_past_deadline_holds_before_credential_readiness() {
    let (mut core, limits) = due_job();
    let mut row = core.tasks.task(1).expect("due job").clone();
    row.authority.budget.deadline = Some(Wall::EPOCH);
    let parent = core.tasks.task(2).expect("procedure").clone();
    fixtures::restore(&mut core, &limits, Box::new([parent, row]));
    let context = core.tasks.run_context(1).expect("due job");
    drop(core.preparation.keep_credentials(1, Box::new([7])));
    assert_eq!(
        crate::routing::run::jobs::admission(&core, &context, Wall::from_nanos(1), Box::new([])),
        Err(RunAdmission::Hold(tasks::Hold::Deadline))
    );
}

/// A job's application bytes reach its requester unchanged
/// (jig/docs/design/domain/engine/executors.md, 5; jig/docs/design/domain/tasks/lifecycle.md, 7).
#[test]
fn a_jobs_result_notice_preserves_its_bytes() {
    assert_eq!(
        crate::routing::task::result_notice(tasks::Ending::Done(tasks::TaskResult::Job {
            bytes: Box::new([0, 255, 7])
        })),
        (tasks::ResultKind::Job, Box::<[u8]>::from([0, 255, 7]))
    );
}

/// Jobs claim their connectors' held names, distinct from authority paths
/// (jig/docs/design/domain/engine/executors.md, 1, step 3 and 7.5).
#[test]
fn a_job_claims_the_names_its_connector_planned() {
    let held = tasks::Name { connector: 1, path: Box::new([Box::from(b"slot".as_slice())]) };
    let checked = tasks::Name { connector: 1, path: Box::new([Box::from(b"authority".as_slice())]) };
    let (mut core, limits) = due_job_with_holds(Box::new([held.clone()]));
    drop(fire_activation(&mut core, &limits, 1));
    let attempt = core.preparation.attempt(1).unwrap();
    let out = job_plan(
        &mut core,
        &limits,
        Box::new([]),
        parts::Workspace::Items(parts::Items {
            optional: Box::new([]),
            guide_limit: 0,
            token: JOB_WORKSPACE,
            size: 0,
            writes: Box::new([workspace_write(&checked, JOB_WRITE)]),
            holds: Box::new([held.clone(), held.clone()]),
            credentials: Box::new([]),
        }),
    );
    let out = accept_job_workspace(&mut core, &limits, 1, job_claim_request(&out, 1));
    assert_eq!(core.tasks.task(1).expect("job").phase, tasks::Phase::Active(tasks::Active::Claimed { attempt }));
    assert_eq!(core.tasks.writer(&held).expect("prepared writer slot").writer, tasks::Writer::Run { task: 1, attempt });
    assert!(core.tasks.writer(&checked).is_none(), "authority paths do not name writer slots");
    let mut writers = List::with_capacity(limits.tasks.holdings);
    for request in out {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Writer(slot))))) = request {
            writers.push(slot.resource).expect("bounded writer slots");
        }
    }
    assert_eq!(writers.as_slice(), [held], "the prepared names are deduplicated");
}

#[test]
fn a_job_claims_its_admitted_optional_write() {
    const JOB: u64 = 1;
    const PLANNER: u16 = 1;
    let slot = tasks::Name { connector: PLANNER, path: Box::new([b"slot".as_slice().into()]) };
    let (mut core, limits) = due_job_with_holds(Box::new([slot.clone()]));
    activate_job(&mut core, &limits);
    let write = workspace_write(&slot, JOB_WRITE);
    let workspace = parts::Workspace::Items(parts::Items {
        token: JOB_WORKSPACE,
        size: 0,
        guide_limit: 0,
        writes: Box::new([]),
        holds: Box::new([]),
        optional: Box::new([parts::OptionalWrite { write: write.clone(), hold: Some(slot.clone()) }]),
        credentials: Box::new([]),
    });
    let asked = job_plan(&mut core, &limits, Box::new([]), workspace);
    let [
        Output::Port(Request::Ask(
            contract::Connector(PLANNER),
            contract::Ask::Parts(parts::Ask::Claim {
                request, task: JOB, attempt, part: JOB_WORKSPACE, optional, ..
            }),
        )),
    ] = asked.as_ref()
    else {
        panic!("one job claim ask: {asked:?}")
    };
    let attempt = *attempt;
    assert_eq!(optional.as_ref(), [true]);
    assert_eq!(core.preparation.workspace(JOB).unwrap().writes.as_ref(), [write]);
    let out = accept_job_workspace(&mut core, &limits, PLANNER, *request);
    let mut kept = List::with_capacity(1);
    for request in &out {
        if let Output::Port(Request::Ask(
            contract::Connector(PLANNER),
            contract::Ask::Parts(parts::Ask::Claimed {
                task: JOB, attempt: named, part: JOB_WORKSPACE, optional, ..
            }),
        )) = request
        {
            kept.push((*named, optional.as_ref())).unwrap();
        }
    }
    assert_eq!(kept.as_slice(), [(attempt, &[true][..])]);
    assert_eq!(core.tasks.writer(&slot).unwrap().writer, tasks::Writer::Run { task: JOB, attempt });
}

#[test]
fn a_full_store_work_lane_does_not_delay_a_job() {
    for full in [false, true] {
        let (mut core, limits) = due_job();
        if full {
            for task in 0..limits.load_slots {
                fixture_window(&mut core, u64::from(task) + 100, (1, 1));
            }
            assert!(!core.loads.room(&limits));
        }
        let out = fire_activation(&mut core, &limits, 1);
        assert_eq!(core.tasks.task(1).expect("job").phase, tasks::Phase::Active(tasks::Active::Preparing));
        assert!(core.preparation.due_tasks().is_empty());
        assert!(core.runs.transcripts_empty());
        let mut workspaces = 0_u32;
        for request in out {
            if let Output::Port(Request::Ask(
                jig_domain_contract::Connector(1),
                contract::Ask::Parts(parts::Ask::Plan(plan)),
            )) = request
            {
                assert_eq!(plan.task, 1);
                assert_eq!(plan.executor, tasks::Executor::Job { kind: 7 });
                workspaces += 1;
            }
        }
        assert_eq!(workspaces, 1);
    }
}

fn job_fleet(core: &mut Core, limits: &Limits, event: fleet::Event) -> Box<[Output]> {
    watch_outputs(core, limits, CoreEvent::Fleet(event))
}

fn job_hello(core: &mut Core, limits: &Limits, channel: Token, worker: u32, jobs: Box<[JobBound]>) {
    let out = job_fleet(
        core,
        limits,
        fleet::Event::Hello {
            worker,
            channel,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: false,
                models: false,
                jobs,
                bounds: fixtures::bounds(),
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    );
    assert!(core.fleet.program_endpoint(channel, 1).is_some(), "worker not admitted: {out:?}");
}

fn activate_job(core: &mut Core, limits: &Limits) {
    drop(fire_activation(core, limits, 1));
}

const JOB_WORKSPACE: Token = Token::new(37);

fn job_items(size: u32, credentials: Box<[u32]>) -> parts::Workspace {
    parts::Workspace::Items(parts::Items {
        optional: Box::new([]),
        guide_limit: 0,
        token: JOB_WORKSPACE,
        size,
        credentials,
        writes: Box::new([]),
        holds: Box::new([]),
    })
}

fn job_plan(
    core: &mut Core,
    limits: &Limits,
    sections: Box<[parts::Section]>,
    workspace: parts::Workspace,
) -> Box<[Output]> {
    watch_connector_outputs(core, limits, 1, contract::Up::Parts(parts::Up::Planned { task: 1, sections, workspace }))
}

fn accept_job_workspace(core: &mut Core, limits: &Limits, connector: u16, request: Token) -> Box<[Output]> {
    watch_connector_outputs(
        core,
        limits,
        connector,
        contract::Up::Parts(parts::Up::Claim { request, part: JOB_WORKSPACE, taken: true }),
    )
}

fn job_claim_request(out: &[Output], connector: u16) -> Token {
    let mut token = None;
    for output in out {
        if let Output::Port(Request::Ask(
            contract::Connector(source),
            contract::Ask::Parts(parts::Ask::Claim { request, .. }),
        )) = output
            && *source == connector
        {
            assert!(token.replace(*request).is_none());
        }
    }
    token.expect("workspace claim")
}

fn prepared_job(core: &mut Core, limits: &Limits) -> Box<[Output]> {
    let out = job_plan(core, limits, Box::new([]), job_items(1, Box::new([])));
    for output in &out {
        if let Output::Port(Request::Ask(_, contract::Ask::Parts(parts::Ask::Claim { request, .. }))) = output {
            return accept_job_workspace(core, limits, 1, *request);
        }
    }
    out
}

#[test]
fn a_job_checks_the_combined_workspace_size_before_claim() {
    for fits in [true, false] {
        let (mut core, limits) = job_with_planners(Box::new([]), &limits(), &[1, 2]);
        job_hello(&mut core, &limits, COVERING, 1, Box::new([bound()]));
        activate_job(&mut core, &limits);
        let first = job_plan(&mut core, &limits, Box::new([]), job_items(limits.run_bytes, Box::new([])));
        assert!(first.is_empty(), "a job waits for both plans");
        let out = watch_connector_outputs(
            &mut core,
            &limits,
            2,
            contract::Up::Parts(parts::Up::Planned {
                task: 1,
                sections: Box::new([]),
                workspace: job_items(u32::from(!fits), Box::new([])),
            }),
        );
        if fits {
            let first = job_claim_request(&out, 1);
            let second = job_claim_request(&out, 2);
            assert!(accept_job_workspace(&mut core, &limits, 1, first).is_empty());
            let out = accept_job_workspace(&mut core, &limits, 2, second);
            let tasks::Phase::Active(tasks::Active::Claimed { .. }) = core.tasks.task(1).unwrap().phase else {
                panic!("items at the workspace bound are admitted: {out:?}");
            };
        } else {
            let tasks::Phase::Held { why: tasks::Hold::Effects, .. } = core.tasks.task(1).unwrap().phase else {
                panic!("together the items are too large: {out:?}");
            };
            let mut dropped = List::with_capacity(2);
            for request in &out {
                if let Output::Port(Request::Ask(
                    jig_domain_contract::Connector(connector),
                    contract::Ask::Parts(parts::Ask::Drop { task: 1, part }),
                )) = request
                {
                    assert_eq!(*part, JOB_WORKSPACE);
                    dropped.push(*connector).unwrap();
                }
            }
            assert_eq!(dropped.as_slice(), [1, 2]);
            assert!(core.runs.proof(1).is_none());
        }
        assert!(core.preparation.workspaces().is_empty());
    }
}

fn start_job(core: &mut Core, limits: &Limits, attempt: u64) {
    let payload = JobBound { deadline: Duration::from_secs(1), ..bound() };
    drop(job_fleet(
        core,
        limits,
        fleet::Event::StartJob {
            reply_to: ReplyTo::new(Token::new(1)),
            run: Token::new(1),
            attempt: Token::new(attempt),
            workstream: 1,
            job: payload,
            worker: None,
            adopt: false,
        },
    ));
}

fn resume_job(core: &mut Core, limits: &Limits) -> Queue<Output> {
    resume_fleet(core, &Env { limits: *limits, now: Time::ZERO, wall: Wall::EPOCH })
}

fn assert_due(core: &Core, wait: TaskRunWait) {
    let row = core.tasks.task(1).expect("job");
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert!(core.preparation.attempt(1).is_none());
    assert_eq!(run_wait(core, row), Some(wait));
}

#[test]
fn a_finished_job_without_an_application_end_keeps_its_result_bytes() {
    use crate::engine::{self, Engine, Event, host};
    let (mut core, limits) = due_job();
    activate_job(&mut core, &limits);
    let attempt = core.preparation.attempt(1).unwrap();
    drop(prepared_job(&mut core, &limits));
    start_job(&mut core, &limits, attempt);
    drop(resume_job(&mut core, &limits));
    let mut engine = Engine::from_core(core);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let bytes = b"job result".as_slice();
    let answer = host::Ended {
        run: Token::new(1),
        attempt: Token::new(attempt),
        answer: host::Answer::Job(Box::new(jig_domain_link::JobEnding::Finished {
            result: bytes.into(),
            work: jig_domain_link::Work { left: None, saved: None },
        })),
        end: None,
        saved: None,
        invalid_saved: false,
        invalid: false,
        part: None,
        stopped: jig_domain_tasks::RunStop::empty(),
    };
    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, Event::Host(host::Channel(COVERING), host::In::Ended(Box::new(answer))), &mut out);
    for output in &out {
        if let engine::Request::Write(Write::Save(Record::Tasks(tasks::Stored::Ended(row)))) = output
            && row.number == 1
        {
            assert_eq!(
                row.phase,
                tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Job { bytes: bytes.into() }))
            );
            return;
        }
    }
    panic!("the job's durable result: {out:?}");
}

/// A host must cover the declaration even when this payload needs less
/// (jig/docs/design/domain/engine/fleet.md, 2).
#[test]
fn a_job_waits_for_its_declared_kind_and_deadline_then_places_on_the_covering_worker() {
    let offered = JobBound { deadline: Duration::from_secs(10), ..bound() };
    for has_kind in [false, true] {
        let (jobs, why, figures): (Box<[JobBound]>, _, _) = if has_kind {
            (Box::new([offered]), JobShort::Deadline, Some(fleet::Figures { required: 60_000, offered: 10_000 }))
        } else {
            (Box::new([]), JobShort::Kind, None)
        };
        let mut limits = limits();
        limits.fleet.workers = 2;
        let (mut core, limits) = make_due_job(Box::new([]), &limits);
        job_hello(&mut core, &limits, SHORT, 0, jobs);
        activate_job(&mut core, &limits);
        assert_due(
            &core,
            TaskRunWait::Refused(TaskWaitRefused::Job {
                kind: 7,
                refusal: JobRefusal { worker: Some(1), short: Some(JobShortfall { why, figures }) },
            }),
        );
        assert!(core.runs.proof(1).is_none());
        assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
        job_hello(&mut core, &limits, COVERING, 1, Box::new([bound()]));
        assert!(core.due_ready(core.decision.now(), core.decision.wall()));
        drop(fire_activation(&mut core, &limits, 1));
        let attempt = core.preparation.attempt(1).unwrap();
        drop(prepared_job(&mut core, &limits));
        assert_eq!(core.tasks.task(1).unwrap().phase, tasks::Phase::Active(tasks::Active::Claimed { attempt }));
        start_job(&mut core, &limits, attempt);
        let mut assigned = false;
        for request in &resume_job(&mut core, &limits) {
            if let Output::Host(HostWork::Assign { channel, run, attempt: named }) = *request {
                assert_eq!((channel, run.raw(), named.raw()), (COVERING, 1, attempt));
                assigned = true;
            }
        }
        assert!(assigned, "the covering worker receives the assignment");
    }
}

/// Host capacity and pause are readiness, not a shortfall (fleet.md, 2).
#[test]
fn a_job_waits_for_the_only_covering_hosts_room_and_resume() {
    let (mut core, limits) = due_job_without_host(Box::new([]));
    activate_job(&mut core, &limits);
    assert_due(&core, TaskRunWait::Host);
    let busy = Token::new(9);
    let env = Env { limits: limits.fleet, now: Time::ZERO, wall: Wall::EPOCH };
    job_hello(&mut core, &limits, COVERING, 1, Box::new([bound()]));
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &env,
        fleet::Event::StartJob {
            reply_to: ReplyTo::new(busy),
            run: busy,
            attempt: busy,
            workstream: 9,
            job: bound(),
            worker: None,
            adopt: false,
        },
        &mut out,
    );
    fleet::resume(&mut core.fleet, &env, true, &mut out);
    assert_eq!(out.pop(), Some(fleet::Request::AssignJob { channel: COVERING, run: busy, attempt: busy }));
    assert_due(&core, TaskRunWait::Host);
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
    fleet::step(
        &mut core.fleet,
        &env,
        fleet::Event::Answer {
            channel: COVERING,
            run: busy,
            attempt: busy,
            answer: fleet::Answer::Ended,
            terminal: terminal_fixture(fleet::Outcome::End(tasks::End::Parked)),
        },
        &mut out,
    );
    drop(job_fleet(&mut core, &limits, fleet::Event::Acknowledge { run: busy, attempt: busy }));
    assert!(core.due_ready(core.decision.now(), core.decision.wall()), "free slot releases the due job");
    for state in [PauseState::Paused, PauseState::Draining, PauseState::Taking] {
        drop(job_fleet(&mut core, &limits, fleet::Event::Paused { channel: COVERING, state }));
        if state == PauseState::Taking {
            assert!(core.due_ready(core.decision.now(), core.decision.wall()), "taking work releases the due job");
        } else {
            assert_due(&core, TaskRunWait::Host);
            assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
        }
    }
}

/// A lost host before claim prevents commitment; loss after claim causes Recheck (fleet.md, 2).
#[test]
fn a_job_whose_host_is_lost_goes_due_without_spending_a_try() {
    for claimed in [false, true] {
        let (mut core, limits) = due_job();
        activate_job(&mut core, &limits);
        let attempt = core.preparation.attempt(1).unwrap();
        if claimed {
            drop(prepared_job(&mut core, &limits));
            assert_eq!(core.tasks.task(1).unwrap().phase, tasks::Phase::Active(tasks::Active::Claimed { attempt }));
            start_job(&mut core, &limits, attempt);
        }
        drop(job_fleet(&mut core, &limits, fleet::Event::Lost { channel: COVERING }));
        if claimed {
            let mut dropped = false;
            for request in &resume_job(&mut core, &limits) {
                if let Output::Host(HostWork::DropAssignment { task: 1 }) = request {
                    dropped = true;
                }
            }
            assert!(dropped);
            assert_eq!(core.fleet.waiting(), 0);
        } else {
            let out = prepared_job(&mut core, &limits);
            let mut dropped = false;
            for request in out {
                if let Output::Port(Request::Ask(
                    _,
                    contract::Ask::Parts(parts::Ask::Drop { task: 1, part: JOB_WORKSPACE }),
                )) = request
                {
                    dropped = true;
                }
                if let Output::Port(Request::Held(held)) = request
                    && let Peer::Hosting(Assemble::Claimed(_)) = held
                {
                    panic!("no handoff after losing placement");
                }
            }
            assert!(dropped);
            assert!(core.runs.proof(1).is_none());
        }
        assert_due(&core, TaskRunWait::Host);
        activate_job(&mut core, &limits);
        assert!(core.take_due(core.decision.now(), core.decision.wall()).is_none());
    }
}

/// An untranslated job keeps only its task off the channel until it is lost (layouts.md, 5.1).
#[test]
fn an_untranslated_job_is_due_after_the_pause_and_waits_for_a_new_channel() {
    let (mut core, limits) = due_job();
    activate_job(&mut core, &limits);
    let attempt = core.preparation.attempt(1).unwrap();
    drop(prepared_job(&mut core, &limits));
    start_job(&mut core, &limits, attempt);
    drop(resume_job(&mut core, &limits));
    let run = Token::new(1);
    let attempt = Token::new(attempt);
    let reason = b"the worker's layout cannot keep jig-channel Job.workspace: field".as_slice();
    drop(job_fleet(
        &mut core,
        &limits,
        fleet::Event::Answer {
            channel: COVERING,
            run,
            attempt,
            answer: fleet::Answer::Untranslated,
            terminal: terminal_fixture(fleet::Outcome::End(tasks::End::RefusedWithReason { reason: reason.into() })),
        },
    ));
    let row = core.tasks.task(1).unwrap();
    assert_eq!(
        row.run().unwrap().retry_notice,
        Some(tasks::RetryNotice::Refused { count: 1, reason: Some(reason.into()) })
    );
    let tasks::Phase::Active(tasks::Active::BackingOff { until }) = row.phase else { panic!("refusal pause") };
    let env = Env { limits, now: core.tasks.next_deadline().unwrap(), wall: until };
    drop(fire(&mut core, &env, Timer::Tasks));
    assert_due(
        &core,
        TaskRunWait::Refused(TaskWaitRefused::Job { kind: 7, refusal: JobRefusal { worker: Some(2), short: None } }),
    );
    assert!(fire(&mut core, &env, Timer::Activate).is_empty());
    assert!(!core.due_ready(core.decision.now(), core.decision.wall()));
    drop(job_fleet(&mut core, &limits, fleet::Event::Lost { channel: COVERING }));
    core.reclaim();
    job_hello(&mut core, &limits, SHORT, 1, Box::new([bound()]));
    assert!(core.take_due(core.decision.now(), core.decision.wall()).is_some(), "replacement channel has no exclusion");
}
