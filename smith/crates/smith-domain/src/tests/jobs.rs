//! A job's between-call execution holds no long-operation span.
use super::{Harness, bytes, charter, owned};
use crate::{Event, Operation, Request, tools};
use skein_lib::{Duration, Token};

fn running(harness: &mut Harness) -> (Token, Token, Token) {
    let mut requested = charter();
    requested.grants.tools.shell = true;
    let (run, owner, _) = harness.admit(7, requested);
    let emitted = harness.answer(
        owner,
        Box::new([owned(
            b"build",
            tools::Call::Shell {
                after: tools::Yield::Asked(Duration::from_secs(1)),
                command: bytes(b"cargo build"),
                timeout: tools::Timeout::Default,
                output: tools::Budget::Default,
            },
        )]),
    );
    let [Request::Lower(crate::Lower::Io { owner, .. })] = emitted.as_ref() else {
        panic!("shell starts: {emitted:?}")
    };
    let command = *owner;
    let emitted = harness.step(Event::Below(crate::Below::Done {
        owner: command,
        done: tools::Done::Held { head: Box::default(), tail: Box::default(), dropped: 0 },
    }));
    let [
        Request::Background { host_run, number: 1, description: None },
        Request::Lower(crate::Lower::Complete { owner, .. }),
    ] = emitted.as_ref()
    else {
        panic!("session completes beside job: {emitted:?}")
    };
    assert_eq!(*host_run, Token::new(7));
    (run, command, *owner)
}

fn read_to_end(harness: &mut Harness, command: Token, completing: Token) {
    let emitted = harness.answer(
        completing,
        Box::new([owned(
            b"poll",
            tools::Call::Job {
                job: tools::JobNumber(1),
                wait: tools::Wait::Asked(Duration::from_secs(7)),
                output: tools::Budget::Default,
                stop: false,
            },
        )]),
    );
    assert_eq!(
        emitted.as_ref(),
        &[Request::Lower(crate::Lower::Job {
            owner: command,
            act: tools::JobAct::Read { head: 64, tail: 64, wait: Duration::from_secs(7) }
        })]
    );
    assert_eq!(harness.domain.commands.len(), 1, "the reading call owns its span");
    harness.step(Event::Below(crate::Below::Done {
        owner: command,
        done: tools::Done::Job {
            head: Box::default(),
            tail: Box::default(),
            dropped: 0,
            end: tools::JobEnd::Ended(tools::Exit::Code { code: 0 }),
        },
    }));
}

fn close(harness: &mut Harness, run: Token) {
    harness.step(Event::Cancel { run });
    let emitted = harness.next();
    let [Request::Lower(crate::Lower::Cancel { owner })] = emitted.as_ref() else {
        panic!("provider cancellation: {emitted:?}")
    };
    harness.step(Event::Below(crate::Below::Cancelled { owner: *owner }));
}

#[test]
fn a_jobs_wait_announces_only_its_active_call_span() {
    let mut harness = Harness::new();
    let (run, command, completing) = running(&mut harness);
    assert_eq!(harness.domain.commands.len(), 0, "the background job holds no command span");
    assert_eq!(
        harness.long.as_slice(),
        &[Some(Operation::Completion), None, Some(Operation::Command), None, Some(Operation::Completion)]
    );
    read_to_end(&mut harness, command, completing);
    assert_eq!(harness.domain.commands.len(), 0);
    assert_eq!(
        harness.long.as_slice(),
        &[
            Some(Operation::Completion),
            None,
            Some(Operation::Command),
            None,
            Some(Operation::Completion),
            None,
            Some(Operation::Command),
            None,
            Some(Operation::Completion)
        ]
    );
    close(&mut harness, run);
}

#[test]
fn an_ended_job_is_reported_without_collecting_it() {
    let mut harness = Harness::new();
    let (run, command, completing) = running(&mut harness);
    let ended = || Event::Below(crate::Below::JobEnded { owner: command });
    assert_eq!(harness.step(ended()).as_ref(), &[Request::BackgroundEnded { host_run: Token::new(7), number: 1 }]);
    assert_eq!(harness.domain.session.uncollected_jobs(completing), Some((1, 1)));
    assert!(harness.step(ended()).is_empty());
    read_to_end(&mut harness, command, completing);
    close(&mut harness, run);
}

#[test]
fn shutting_down_a_job_only_reports_it_in_the_answers_cut_short_list() {
    let mut harness = Harness::new();
    let (run, command, completing) = running(&mut harness);
    assert!(harness.step(Event::Cancel { run }).is_empty());
    let requests = harness.next();
    let [
        Request::Lower(crate::Lower::Cancel { owner }),
        Request::Lower(crate::Lower::Job { .. }),
        Request::Lower(crate::Lower::CancelIo { .. }),
    ] = requests.as_ref()
    else {
        panic!("closing: {requests:?}")
    };
    assert_eq!(*owner, completing);
    assert!(harness.step(Event::Below(crate::Below::Cancelled { owner: completing })).is_empty());
    let mut answered = harness.step(Event::Below(crate::Below::Done {
        owner: command,
        done: tools::Done::Job {
            end: tools::JobEnd::Cancelled,
            head: Box::default(),
            tail: Box::default(),
            dropped: 0,
        },
    }));
    if answered.is_empty() {
        answered = harness.next();
    }
    let [Request::Answer { cut_short, .. }] = answered.as_ref() else {
        panic!("run answers after stopping the job: {answered:?}")
    };
    assert_eq!(cut_short.as_ref(), &[Box::default()]);
}
