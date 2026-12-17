use super::*;
use crate::{JobDiagnosticEnding, Link, Parts, WorkerInput};
use jig_domain_core::engine::host as port;
use jig_domain_link::{self as host, JobFailure as Failure};
use skein_lib::Token;

fn worker_link(domain: &mut Domain, env: &Env<Limits>, channel: Token, link: Link) {
    crate::try_step(domain, env, Event::Worker(WorkerInput::Link { channel, link })).unwrap();
    settle_writes(domain, env, &mut Queue::uncapped());
}

fn greeting(target: &forge::WarmTarget, worker: u32, jobs: Box<[JobBound]>, stop_bound: Duration) -> Link {
    let mut hello = crate::tests::worker_hello(Box::new([]));
    hello.jobs = jobs;
    hello.stop_bound = stop_bound;
    Link::HelloWithBases { worker, hello, bases: Box::new([(target.repository, HEAD)]) }
}

fn read_tip(
    domain: &mut Domain,
    env: &Env<Limits>,
    target: &forge::WarmTarget,
    head: [u8; 32],
) -> Queue<forge::Request> {
    use skein_forge::api::{Answer, Op, Read};
    let env = crate::translate::environment_forge(env);
    let mut out = Queue::uncapped();
    forge::fire(&mut domain.forge, &env, &mut out);
    for _ in 0..env.limits.client.pending {
        forge::resume(&mut domain.forge, &env, &mut out);
        while let Some(request) = out.pop() {
            if let forge::Request::Call { call, repository, op: Op::Read(Read::Branch { branch }), .. } = request {
                assert_eq!((repository, branch), (target.repository, target.branch.clone()));
                let mut results = Queue::uncapped();
                forge::step(
                    &mut domain.forge,
                    &env,
                    forge::Event::Client(skein_forge_client::Event::Answered {
                        call,
                        free: 0,
                        cost: 1,
                        rate: None,
                        result: Ok(Answer::Commit(head)),
                    }),
                    &mut results,
                );
                return results;
            }
        }
    }
    panic!("expected a landing-branch read");
}

fn warm_targets(out: &Queue<forge::Request>) -> Box<[u32]> {
    let mut numbers = skein_lib::List::with_capacity(out.len());
    for request in out {
        if let forge::Request::WarmJob(target) = request {
            numbers.push(target.worker).unwrap();
        }
    }
    numbers.into_boxed()
}

#[test]
fn only_an_admitted_covering_hello_enables_warm_jobs_at_its_setting_number() {
    let settings = resume_fixture::config(7).core.defaults.workers;
    let (mut domain, env, target) = with_workers(
        true,
        Box::new([
            jig_domain_core::settings::WorkerSetting { number: 3, ..settings[0].clone() },
            jig_domain_core::settings::WorkerSetting {
                number: 5,
                name: b"covering".as_slice().into(),
                digest: Some([5; 32]),
                ..settings[0].clone()
            },
        ]),
    );
    let short = JobBound { result: WARM.result - 1, ..WARM };
    let denied = Token::new(1);
    let first = Token::new(2);
    let second = Token::new(3);
    worker_link(&mut domain, &env, denied, greeting(&target, 4, Box::new([WARM]), env.limits.fleet.grace));
    assert!(domain.forge.warm_rows().is_empty(), "the fleet refused its stop bound");
    worker_link(&mut domain, &env, first, greeting(&target, 2, Box::new([short]), Duration::ZERO));
    worker_link(&mut domain, &env, second, greeting(&target, 4, Box::new([WARM]), Duration::ZERO));
    worker_link(&mut domain, &env, denied, Link::Lost);
    assert_eq!(domain.worker_channel(4), Some(second));
    assert_eq!(
        domain.forge.warm_rows().as_slice(),
        &[
            forge::WarmRow { worker: 3, repository: target.repository, base: Some(HEAD), failure: None },
            forge::WarmRow { worker: 5, repository: target.repository, base: Some(HEAD), failure: None },
        ],
    );
    let forge_env = crate::translate::environment_forge(&env);
    let mut out = Queue::uncapped();
    for event in [
        forge::Event::Connection {
            forge: target.repository.forge,
            state: forge::Connection::Connected { id: 1, login: b"bot".as_slice().into() },
        },
        // A change into the landing branch names it; warm jobs keep no watch of their own (warm-jobs.md, 2).
        forge::Event::Restore {
            record: forge::Stored::Names {
                task: 90,
                resources: Box::new([forge::Name {
                    forge: target.repository.forge,
                    repository: target.repository.repository,
                    what: forge::What::Branch(Box::new([target.branch.clone()])),
                }]),
            },
        },
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        forge::Event::CatchUp,
    ] {
        forge::step(&mut domain.forge, &forge_env, event, &mut out);
    }
    let next = [0xac; 32];
    let out = read_tip(&mut domain, &env, &target, next);
    assert_eq!(warm_targets(&out).as_ref(), [5], "a short result bound cannot schedule even though its kind matches");
    worker_link(&mut domain, &env, second, Link::Lost);
    let mut ended = Queue::uncapped();
    domain.forge.warm_report(5, target.repository, next, env.now, forge::WarmReport::Warmed(next), &mut ended);
    assert_eq!(warm_targets(&ended).as_ref(), []);
    assert_eq!(domain.forge.warm_rows().as_slice()[1].base, Some(next), "loss does not drop the worker's row");
    let mut moved = env;
    moved.now = skein_lib::Time::from_nanos(u64::MAX / 2);
    assert_eq!(warm_targets(&read_tip(&mut domain, &moved, &target, [0xad; 32])).as_ref(), [], "lost is ineligible");
}

#[test]
fn withdrawing_a_worker_removes_its_row_without_giving_its_parent_the_new_flight() {
    let (mut domain, env, target) = fixture(true);
    let parent = request(&mut domain, &env, target.clone());
    let child = test_access::core(&domain.engine).tasks.run_context(parent).unwrap().delegates[0].task;
    worker_link(&mut domain, &env, Token::new(1), greeting(&target, 0, Box::new([WARM]), Duration::ZERO));
    assert_eq!(domain.forge.warm_rows().as_slice()[0].base, Some(HEAD));
    worker_link(&mut domain, &env, Token::new(1), Link::Lost);
    assert_eq!(domain.forge.warm_rows().as_slice()[0].base, Some(HEAD));
    let mut outputs = Queue::uncapped();
    outputs.push(jig_domain_core::Request::Now(jig_domain_core::engine::Peer::Application(
        jig_domain_core::engine::application::Out::Workers(Box::new([])),
    )));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::route_engine_requests(&mut domain, &env, &mut decision, outputs);
    assert!(domain.forge.warm_rows().is_empty());
    assert!(domain.warm_jobs.child(parent, child), "the original job must still settle under its parent");
    assert!(!domain.warm_jobs.current.contains_key(&pair(&target)));

    assert!(domain.forge.warm_restored(target.worker, target.repository, target.head));
    finish(&mut domain, &env, parent, forge::WarmReport::Warmed(target.head));
    assert!(domain.forge.warm_rows().is_empty(), "an older parent cannot report into a reused pair");
    crate::route::route_into(&mut domain, &env, &mut decision);
    crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
}

#[test]
fn a_fenced_warm_failure_summarizes_for_jig_and_keeps_the_operator_detail() {
    let (mut domain, env, target) = fixture(true);
    let parent = request(&mut domain, &env, target);
    let core = test_access::core(&domain.engine);
    let ctx = core.tasks.run_context(parent).unwrap();
    let row = core.tasks.task(ctx.delegates[0].task).unwrap();
    let run = Token::new(row.number);
    let claim = crate::link::Run {
        attempt: 1,
        channel: None,
        project: row.project,
        requester: row.requester,
        executor: row.executor(),
        contract: row.contract.clone(),
    };
    crate::link::keep_run(&mut domain, run.raw(), claim);
    let attempt = Token::new(1);
    let channel = Token::new(7);
    for (raw, failure, detail, summary) in [
        (
            false,
            Failure::Failed,
            b"hook `.temper/hooks/warm`: exited 17\nprivate output".as_slice(),
            b"hook `.temper/hooks/warm`: exited 17".as_slice(),
        ),
        (
            true,
            Failure::Unprepared(host::Preparation::Transient),
            b"warm update: look: private git tail\nmore output",
            b"warm update: look failed",
        ),
        (
            false,
            Failure::Failed,
            b"hook `.temper/hooks/warm`: exited private output",
            b"hook `.temper/hooks/warm`: failed",
        ),
        (
            true,
            Failure::Failed,
            b"hook `.temper/hooks/warm`: left tracked files changed: private-path",
            b"hook `.temper/hooks/warm`: left tracked files changed",
        ),
    ] {
        let answer =
            host::JobEnding::Failed { failure, detail: detail.into(), work: host::Work { left: None, saved: None } };
        let link = if raw {
            Link::Up { up: host::LinkUp::JobAnswer { run, attempt, answer }, parts: Parts::none() }
        } else {
            domain.decode_answer(run, attempt, port::Answer::Job(Box::new(answer)), Parts::none())
        };
        let jig_domain_core::Event::Host(_, port::In::Ended(ended)) = crate::link::receive(&mut domain, channel, link)
        else {
            panic!("the warm answer has an application part");
        };
        let port::Answer::Job(answer) = &ended.answer else { panic!("job answer") };
        let host::JobEnding::Failed { failure: jig_failure, detail: jig_detail, .. } = answer.as_ref() else {
            panic!("the failure class stays intact");
        };
        assert_eq!((*jig_failure, jig_detail.as_ref()), (failure, summary));
        assert!(domain.pop_job_diagnostic().is_none(), "the operator only hears accepted parts");
        crate::link::left(&mut domain, &env, run.raw(), attempt.raw(), ended.part.unwrap().1);
        assert_eq!(
            domain.pop_job_diagnostic().unwrap().ending,
            JobDiagnosticEnding::Failed { failure, detail: detail.into() }
        );
    }

    let detail = b"non-warm failure\nfull detail";
    let stale = Token::new(2);
    let answer = host::JobEnding::Failed {
        failure: Failure::Failed,
        detail: detail.as_slice().into(),
        work: host::Work { left: None, saved: None },
    };
    let decoded = domain.decode_answer(run, stale, port::Answer::Job(Box::new(answer.clone())), Parts::none());
    let jig_domain_core::Event::Host(_, port::In::Ended(ended)) = crate::link::receive(&mut domain, channel, decoded)
    else {
        panic!("decoded job answer");
    };
    let port::Answer::Job(ending) = ended.answer else { panic!("job answer") };
    assert_eq!(*ending, answer, "an unfenced answer keeps its original detail");
    crate::link::forget(&mut domain, ended.part.unwrap().1);
    assert!(domain.pop_job_diagnostic().is_none());
}
