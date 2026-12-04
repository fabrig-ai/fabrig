//! A scripted job host in the client protocol world (jig/docs/design/client/domain/contract/output.md, 7).
use super::{Story, fixtures};
use crate::engine::Engine;
use jig_client_kit::joint::engine::Driver;
use jig_core_kit::{fixtures as core_fixtures, jobs, world::World};
use jig_domain_link as link;
use jig_test_domain as root;
use skein_lib::{Duration, Time, Token};

const CHANNEL: Token = Token::new(8);
const RECONNECTED: Token = Token::new(9);
const KIND: u32 = 7;
// Move only the turns horizon in this fixture, so the party's sign-in and the task record remain.
const TURNS: Duration = Duration::from_millis(20);

#[derive(Clone, Copy)]
pub struct Job {
    pub task: u64,
    pub attempt: u64,
    channel: Token,
}

impl Story {
    /// A signed-in client and an assigned procedure job on the same core and store.
    #[must_use]
    pub fn live_job(seed: u64) -> (Self, Job) {
        let mut setup = core_fixtures::job_setup(seed, true, jobs::OUTPUT_STORE, Some(4));
        setup.clock = Some((Time::ZERO, fixtures::wall(Time::ZERO)));
        setup.limits.engine.people.sign_ins = 3;
        setup.limits.engine.retention.turns = TURNS;
        let mut world = World::new(setup);
        let procedure = core_fixtures::job_procedure(&mut world, true);
        let bound = jobs::bound(KIND);
        let child = core_fixtures::job(&world, KIND, b"job".as_slice().into(), bound.deadline);
        let step = jobs::delegate_step(&world, procedure, child);
        world.send(root::Event::Engine(step));
        world.job_hello(CHANNEL, 1, Box::new([bound]));
        let (channel, assignment) = world.jobs.last().expect("job assignment");
        assert_eq!(*channel, CHANNEL);
        let job = Job { task: assignment.run.raw(), attempt: assignment.attempt.raw(), channel: *channel };
        let engine = Engine::with_driver(seed, Driver::with_world(world));
        let mut story = Self::with_engine(seed, fixtures::domain_limits(), engine);
        story.sign_in_ready();
        (story, job)
    }

    pub fn keep_job_output(&mut self, job: Job, output: link::Output) {
        let world = &mut self.engine.driver.world;
        let run = Token::new(job.task);
        let attempt = Token::new(job.attempt);
        let receipt = (job.channel, run, attempt, output.number);
        let kept = world.output_kept.len();
        world.job_output(job.channel, run, attempt, output);
        assert_eq!(&world.output_kept[kept..], &[receipt], "host receives the durable output receipt");
    }

    /// Cold start on the same store, with the worker reconnecting to report its claimed job.
    pub fn restart_job_engine(&mut self, job: &mut Job, offline: Duration) {
        let configuration = jig_core_kit::clone_configuration(self.engine.driver.world.configuration());
        self.restart_engine_with(offline, configuration);
        let world = &mut self.engine.driver.world;
        let cancelled = world.cancellations.len();
        jobs::hello_hosting_on(world, RECONNECTED, job.task, job.attempt);
        assert_eq!(world.cancellations.len(), cancelled, "the restored job is still claimed");
        job.channel = RECONNECTED;
    }

    pub fn finish_job(&mut self, job: Job) {
        self.engine.driver.world.answer_job(
            job.channel,
            Token::new(job.task),
            Token::new(job.attempt),
            jobs::finished(),
        );
        assert_eq!(self.phase(job.task), Some(jig_client::contract::Phase::Done));
    }

    /// Supply the retention timer after the ended job passes the fixture's turns horizon.
    pub fn pass_turns_retention(&mut self, job: Job) {
        let ended = self.task_record(job.task).and_then(|task| task.ended_at).expect("ended job");
        let cutoff = ended.as_nanos() + TURNS.as_nanos();
        let within = TURNS.saturating_add(Duration::from_millis(1));
        assert!(self.run_until(|s| fixtures::wall(s.now).as_nanos() > cutoff, within));
        self.engine.driver.world.send(root::Event::Timer(jig_domain_core::Timer::Retention));
    }
}
