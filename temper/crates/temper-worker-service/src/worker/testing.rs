use super::Worker;
use skein_lib::Time;

#[must_use]
pub fn jobs_empty(worker: &Worker) -> bool {
    worker.jobs.empty()
}

#[must_use]
pub fn jobs_deadline(worker: &Worker) -> Option<Time> {
    worker.jobs.deadline()
}

pub fn jobs_fire(worker: &mut Worker, now: Time, abort: bool) {
    worker.jobs_fire(now, abort);
}

#[cfg(test)]
pub(crate) fn spawn_fixture(worker: &mut Worker, agent: skein_lib::Token) {
    let launch = smith_host_protocol::Launch {
        program: worker.program.clone(),
        arguments: worker.arguments.clone(),
        environment: worker.environment.clone(),
        root: worker.directory.expect("prepared worker root"),
        directory: b".".as_slice().into(),
        reach: None,
    };
    let owner = worker.next_owner();
    worker.launch_agent(owner, agent, Time::from_nanos(u64::MAX), launch);
}
