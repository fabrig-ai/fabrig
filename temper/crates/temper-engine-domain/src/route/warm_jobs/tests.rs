use super::*;
use crate::tests::{owned_repository, resume_fixture};
use crate::{Decision, Event, ForgeStart, Request, StoreInput, StoreRequest};
use jig_domain_core::test_access;
use jig_domain_core_vocabulary::authority;
use jig_domain_link::{JobBound, JobKind};

mod links;

const HEAD: [u8; 32] = [0xab; 32];
const WARM: JobBound = JobBound { kind: JobKind(11), spec: 4096, result: 512, deadline: Duration::from_secs(90_000) };

fn fixture(allow_job: bool) -> (Domain, Env<Limits>, forge::WarmTarget) {
    with_workers(allow_job, resume_fixture::config(7).core.defaults.workers)
}

fn with_workers(
    allow_job: bool,
    workers: Box<[jig_domain_core::settings::WorkerSetting]>,
) -> (Domain, Env<Limits>, forge::WarmTarget) {
    let mut config = resume_fixture::config(7);
    let mut limits = resume_fixture::limits();
    limits.fleet.workers = u32::try_from(workers.len()).unwrap();
    limits.fleet.configured_workers = workers.last().unwrap().number;
    let hosts = limits.fleet.configured_workers.checked_add(1).unwrap();
    limits.people.program_hosts = limits.people.program_hosts.max(hosts);
    limits.accounts.program_hosts = limits.accounts.program_hosts.max(hosts);
    config.core.defaults.workers = workers;
    config.core.jobs = Box::new([WARM]);
    let mut kinds = skein_lib::List::with_capacity(3);
    kinds.push(authority::Executor::Charter(1)).unwrap();
    kinds.push(authority::Executor::Procedure(forge::WARM_CODE)).unwrap();
    if allow_job {
        kinds.push(authority::Executor::Job(forge::WARM_KIND)).unwrap();
    }
    let kinds = kinds.into_boxed();
    config.core.defaults.rules.ceiling.delegation.kinds = kinds.clone();
    config.core.seed_projects[0].policy.policy.ceiling.delegation.kinds = kinds;
    limits.authority.executors = 3;
    limits.tasks.executor_kinds = 3;
    limits.tasks.parameters = 4;
    limits.tasks.spec_bytes = WARM.spec;
    limits.tasks.result_bytes = WARM.result;
    limits.tasks.inbox_bytes = 2_048;
    limits.journal.result_bytes = WARM.result;
    limits.journal.transcript_bytes = 16_384;
    // Millisecond precision belongs to the job deadline; workspace items carry whole seconds.
    limits.forge.hook_timeout_max_ms = 1_500;
    let adopted = forge::Repository { project: 1, ..owned_repository(1) };
    let target = forge::WarmTarget {
        worker: 1,
        repository: adopted.provider,
        project: adopted.project,
        branch: adopted.landing.clone(),
        head: HEAD,
    };
    let records = [crate::Record::Forge { row: Box::new(forge::Stored::Repository(adopted)) }];
    let workers = config.core.defaults.workers.clone();
    let (mut domain, env) = resume_fixture::root_with_records(config, &limits, &records);
    // The core startup fixture consumes the worker-settings output itself.
    super::workers(&mut domain, &workers);
    assert!(domain.forge.warm_restored(target.worker, target.repository, HEAD));
    (domain, env, target)
}

fn request(domain: &mut Domain, env: &Env<Limits>, target: forge::WarmTarget) -> u64 {
    let mut out = Queue::uncapped();
    out.push(forge::Request::WarmJob(target.clone()));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::forge_route::outputs(domain, env, &mut decision, &mut out);
    let parent = *domain.warm_jobs.current.get(&pair(&target)).expect("warm seed");
    crate::route::route_into(domain, env, &mut decision);
    let mut requests = Queue::uncapped();
    crate::domain::close(domain, env, decision, &mut requests);
    settle_writes(domain, env, &mut requests);
    // The engine's activation pass offers the procedure's first step.
    let outputs = crate::engine::fire(&mut domain.engine, env, jig_domain_core::Timer::Activate);
    let mut offered = false;
    for output in &outputs {
        if let jig_domain_core::Request::Ask(
            _,
            jig_domain_contract::Ask::Procedures(procedures::Ask::Start { context, .. }),
        ) = output
        {
            offered |= context.task == parent;
        }
    }
    assert!(offered, "the engine did not offer the warm procedure: {outputs:?}");
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::tests::route_requests_for_test(domain, env, &mut decision, outputs);
    crate::route::route_into(domain, env, &mut decision);
    crate::domain::close(domain, env, decision, &mut requests);
    settle_writes(domain, env, &mut requests);
    parent
}

#[expect(clippy::wildcard_enum_match_arm, reason = "this fixture only answers journal continuations")]
fn settle_writes(domain: &mut Domain, env: &Env<Limits>, requests: &mut Queue<Request>) {
    for _ in 0..24_u32 {
        crate::release(domain, env, requests);
        if requests.is_empty() {
            return;
        }
        for _ in 0..requests.len() {
            match requests.pop().unwrap() {
                Request::Store(StoreRequest::Commit { number, .. }) => {
                    crate::step(domain, env, Event::Store(StoreInput::Committed { number, fill: 0 }));
                }
                Request::ToChild(released) => crate::step(domain, env, Event::Released(released)),
                _ => {}
            }
        }
    }
    panic!("the warm procedure did not settle its admission");
}

fn preparation(parent: u64, child: &tasks::TaskRecord) -> parts::Preparation {
    parts::Preparation {
        task: child.number,
        project: child.project,
        requester: child.requester,
        root: parent,
        attempt: 1,
        executor: child.executor(),
        workspace_policy: None,
        write_verdict: jig_domain_contract::effects::Answer::Allow,
        spec: child.spec.clone(),
        saved: Box::new([]),
        documents: Box::new([]),
        core: Box::new([]),
        slots: 1,
        budget: 4096,
    }
}

#[test]
fn a_warm_procedure_delegates_one_named_job_with_one_read_only_pinned_item() {
    let (mut domain, env, target) = fixture(true);
    let parent = request(&mut domain, &env, target.clone());
    let core = test_access::core(&domain.engine);
    let Some(task) = core.tasks.task(parent) else { panic!("warm procedure ended: {:?}", domain.forge.warm_rows()) };
    assert_eq!(task.numbers.budget, 0);
    assert_eq!(task.requester, tasks::Party::Deployment { project: 1 });
    assert_eq!(task.executor(), tasks::Executor::Procedure { connector: domain.config.forge_connector, code: 10 });
    assert_eq!(task.spec.words.as_ref(), b"Warm org/repo on worker at abababababab");
    let context = core.tasks.run_context(parent).unwrap();
    assert_eq!(restored_target(domain.config.forge_connector, &context), Some(target));
    let [child] = context.delegates.as_ref() else { panic!("expected one warm job: {:?}", context.delegates) };
    let child = core.tasks.task(child.task).expect("live named job waiting for its worker");
    assert!(domain.warm_jobs.child(parent, child.number));
    assert!(!domain.warm_jobs.child(parent, parent));
    assert_eq!(child.executor(), tasks::Executor::Job { kind: 11 });
    assert_eq!(child.numbers.budget, 0);
    let job = child.spec.job.as_ref().unwrap();
    assert_eq!(job.worker, Some(1));
    assert_eq!(job.deadline, Duration::from_millis(3_601_500));
    let mut reader = Reader::new(&job.bytes);
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut reader).unwrap();
    assert!(reader.is_empty());
    assert!(spec.command.is_empty());
    assert_eq!(spec.result, 512);
    let ask = v1::WarmRequest::decode(&v1::CEILINGS, &mut Reader::new(&spec.request)).unwrap();
    assert_eq!((&*ask.repository, &*ask.branch, ask.head), (b"repo".as_slice(), b"main".as_slice(), HEAD));

    let plan = crate::route::forge_route::run_workspace(&domain, &env, &preparation(parent, child)).unwrap();
    assert_eq!(plan.run.workstream, parent);
    assert_eq!(plan.run.workspace.hook_timeout_max_seconds, 2);
    let [item] = plan.run.workspace.repositories.as_ref() else { panic!("one item") };
    assert_eq!(item.name, ask.repository);
    assert_eq!(item.start, ForgeStart::Commit(HEAD));
    assert_eq!(item.identity, 1);
    assert!(item.push.is_none() && item.landing.is_none() && item.save.is_none() && item.copy.is_none());
    assert!(item.prefixes.is_empty() && plan.optional_writes.is_empty());
    assert!(plan.run.workspace.files.is_none() && plan.run.workspace.documents.is_none());

    let (number, executor, requester, contract) =
        (child.number, child.executor(), child.requester, child.contract.clone());
    assert!(!domain.is_warm_job_attempt(number, 1), "an unclaimed job has no attempt fence");
    crate::link::keep_run(
        &mut domain,
        number,
        crate::link::Run { attempt: 1, channel: None, project: 1, requester, executor, contract },
    );
    assert!(domain.is_warm_job_attempt(number, 1));
    assert!(!domain.is_warm_job_attempt(number, 2));
}

#[test]
fn a_refused_warm_delegate_leaves_the_failure_and_no_live_procedure() {
    let (mut domain, env, target) = fixture(false);
    let parent = request(&mut domain, &env, target.clone());
    let rows = domain.forge.warm_rows();
    let [row] = rows.as_slice() else { panic!("failure for the refused job: {rows:?}") };
    assert_eq!((row.worker, row.repository, row.base), (1, target.repository, None));
    let failure = row.failure.as_ref().unwrap();
    assert_eq!(failure.head, HEAD);
    assert!(failure.words.starts_with(b"couldn't be made: "));
    assert!(test_access::core(&domain.engine).tasks.task(parent).is_none());
    assert!(domain.warm_jobs.parents.is_empty());
}

#[test]
fn a_restored_warm_parent_keeps_its_live_delegate() {
    let (mut domain, env, target) = fixture(true);
    let parent = request(&mut domain, &env, target.clone());
    let core = test_access::core(&domain.engine);
    let context = core.tasks.run_context(parent).unwrap();
    let [child] = context.delegates.as_ref() else { panic!("one live job") };
    let rows = [core.tasks.task(parent).unwrap().clone(), core.tasks.task(child.task).unwrap().clone()];
    // Replay just the connector's restore notice with the same live task records.
    // The worker settings survive a restore; only the flights are replayed.
    domain.warm_jobs.parents = Map::uncapped();
    domain.warm_jobs.current = Map::uncapped();
    domain.forge.warm_worker_withdrawn(target.worker, &mut Queue::uncapped());
    restored(&mut domain, &env, &context);
    assert!(domain.warm_jobs.child(parent, child.task));
    assert!(domain.work.is_empty(), "restoring a live delegate neither wakes nor cancels it");
    let core = test_access::core(&domain.engine);
    for row in rows {
        assert_eq!(core.tasks.task(row.number), Some(&row));
    }
    assert_eq!(domain.warm_jobs.current.get(&pair(&target)), Some(&parent));
}

#[test]
fn a_new_backoff_reports_without_cancelling_and_a_hold_cancels_once() {
    let (mut domain, mut env, target) = fixture(true);
    let parent = request(&mut domain, &env, target);
    let core = test_access::core(&domain.engine);
    let context = core.tasks.run_context(parent).unwrap();
    let [child] = context.delegates.as_ref() else { panic!("one live job") };
    let mut row = core.tasks.task(child.task).unwrap().clone();
    let reason = b"warm hook exited 1";
    let until = Wall::from_nanos(10_000);
    row.phase = tasks::Phase::Active(tasks::Active::BackingOff { until });
    row.run_mut().unwrap().retry_notice = Some(tasks::RetryNotice::Failed {
        class: tasks::Class::Run,
        count: 1,
        allowance: 1,
        reason: Some(reason.as_slice().into()),
    });
    live(&mut domain, &env, &row);
    let Some(Work::ForgeSettings(marks)) = domain.work.pop() else { panic!("failure marks bases") };
    assert_eq!(marks.len(), 1);
    assert!(domain.work.is_empty(), "jig schedules its own retry");
    env.now = skein_lib::Time::from_nanos(1);
    live(&mut domain, &env, &row);
    assert!(domain.work.is_empty(), "the same retry does not mark the row again");
    let rows = domain.forge.warm_rows();
    let failure = rows.as_slice()[0].failure.as_ref().unwrap();
    assert_eq!((&*failure.words, failure.at), (reason.as_slice(), skein_lib::Time::ZERO));

    row.phase = tasks::Phase::Held {
        was: tasks::Was::Active(tasks::Active::Due),
        why: tasks::Hold::Failures(tasks::Class::Run),
        source: Some(Box::new(tasks::HoldSource::Preparation { words: reason.as_slice().into() })),
    };
    live(&mut domain, &env, &row);
    let Some(Work::ForgeSettings(marks)) = domain.work.pop() else { panic!("held failure marks bases") };
    assert_eq!(marks.len(), 1);
    let Some(Work::Connector(
        _,
        jig_domain_contract::Up::Procedures(procedures::Up::Control {
            control: procedures::Control::Cancel(cancel),
            ..
        }),
    )) = domain.work.pop()
    else {
        panic!("held job is cancelled")
    };
    assert_eq!(cancel.task, child.task);
    live(&mut domain, &env, &row);
    assert!(domain.work.is_empty());
    let last_failure = domain.forge.warm_rows().as_slice()[0].failure.clone();
    assert_eq!(last_failure.as_ref().unwrap().at, env.now);

    row.phase = tasks::Phase::Ended(tasks::Ending::Cancelled {
        by: tasks::Party::Deployment { project: 1 },
        at: env.wall,
        reason: Box::new([]),
        result: None,
    });
    ended(&mut domain, &env, &row);
    assert_eq!(domain.forge.warm_rows().as_slice()[0].failure, last_failure);
    assert!(!domain.warm_jobs.child(parent, child.task));
    let Some(Work::Connector(_, jig_domain_contract::Up::Procedures(procedures::Up::Wake { task }))) =
        domain.work.pop()
    else {
        panic!("terminal wakes its procedure")
    };
    assert_eq!(task, parent);
}

#[test]
fn a_warm_terminal_reads_one_exact_result_or_reports_unreadable() {
    for (end, expected) in [
        (v1::WarmEnd::Warmed(v1::WarmedHead { head: HEAD }), forge::WarmReport::Warmed(HEAD)),
        (v1::WarmEnd::NoHook, forge::WarmReport::NoHook),
    ] {
        let encoded = v1::WarmResult { end }.encode(&v1::CEILINGS).unwrap();
        assert_eq!(decode(&encoded), expected);
        assert_eq!(decode(&encoded[..encoded.len() - 1]), forge::WarmReport::Unreadable);
        let with_tail = bytes::concat(&[&encoded, b"\0"]);
        assert_eq!(decode(&with_tail), forge::WarmReport::Unreadable);
    }
    assert_eq!(decode(&[0; 513]), forge::WarmReport::Unreadable);
}
