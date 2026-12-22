//! Warm jobs drive the checkout's update and report its outcome through the hub.

use jig_domain_link::{OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputPart, OutputPipe, OutputRun};
use skein_lib::{Duration, Token};
use temper_worker_domain::{
    Event, ProcessOutput, Request,
    checkout::{bases, git},
    host::{self, JobEnding, JobFailure, JobInvalid, JobRefusal, Preparation},
    tooling::Exit,
    warm, wire,
};
use temper_worker_domain_world::whole::warm::{
    ATTEMPT, CEILING, DETAIL_BYTES, HEAD, JOB_SECONDS, LABEL, MAX_SECONDS, OLD_HEAD, REMOTE, RESULT, RUN, WALL, World,
    assignment, at, repository,
};

const ONE_SECOND: Duration = Duration::from_secs(1);
const CANCEL: Event = Event::Link(host::LinkDown::Cancel { run: RUN, attempt: ATTEMPT });
const NO_WORK: host::Work = host::Work { left: None, saved: None };

fn clean() -> git::Done {
    git::Done::Base(bases::Done::Checked { files: Box::new([]), cut: false })
}

fn failed(failure: JobFailure, detail: &[u8]) -> JobEnding {
    JobEnding::Failed { failure, detail: detail.into(), work: NO_WORK }
}

fn finished() -> JobEnding {
    JobEnding::Finished { result: RESULT.into(), work: NO_WORK }
}

fn hook_began(world: &mut World, owner: Token) {
    world.output(owner, ProcessOutput::Began { label: LABEL.into(), wall: WALL });
    world.output_record(1, 0, OutputPart::Begin(OutputBegin { label: LABEL.into(), started: WALL }));
    world.quiet();
}

fn discard(world: &mut World) -> warm::Note {
    world.base_git(bases::Operation::Discard);
    world.bases(Some(OLD_HEAD));
    world.git_done(git::Done::Succeeded);
    let note = world.note();
    let last = note.after.last().or_else(|| note.before.last()).expect("discard timed");
    assert_eq!(last.step, bases::Step::Discard);
    world.bases(Some(OLD_HEAD));
    note
}

fn took(steps: &[bases::Step]) -> Vec<bases::Took> {
    steps.iter().map(|&step| bases::Took { step, time: ONE_SECOND }).collect()
}

#[test]
fn warm_places_only_after_hook_check_and_git_terminal() {
    use bases::{Operation, Step};
    for (seed, has_base) in [(61, false), (67, true)] {
        let mut world = World::new(seed, has_base);
        world.assign(JOB_SECONDS);
        let owner = world.find(JOB_SECONDS);
        let before = has_base.then_some(OLD_HEAD);
        world.bases(before);
        // Exactly enough time remains for the clipped hook and the placement margin.
        world.clock(at(JOB_SECONDS - 600 - u64::from(CEILING)));
        let cut = warm::Cut { asked: 30, ceiling: CEILING };
        world.spawn(owner, u64::from(CEILING), Some(cut));
        hook_began(&mut world, owner);
        world.output_kept(1);
        world.quiet();
        let exited_at = JOB_SECONDS - 600 - u64::from(CEILING) + 2;
        world.clock(at(exited_at));
        let bytes = b"built\n";
        world.output(
            owner,
            ProcessOutput::Read { pipe: OutputPipe::Stdout, bytes: bytes.as_slice().into(), at: at(exited_at) },
        );
        world.quiet();
        let ending = OutputEnding::Exited { code: 0 };
        world.output(owner, ProcessOutput::Ended { ending, wall: WALL });
        world.output_record(
            2,
            0,
            OutputPart::Chunk(OutputChunk {
                bytes: bytes.as_slice().into(),
                runs: Box::new([OutputRun { pipe: OutputPipe::Stdout, length: 6 }]),
            }),
        );
        world.output_record(3, 6, OutputPart::End(OutputEnd { ending, ended: WALL, read: 6, dropped: 0 }));
        world.quiet();
        // The output's End only describes the exit. The hook still has to drain.
        world.warm(owner, warm::Event::Exited { exit: Exit::Code(0), signal: None, output: bytes.as_slice().into() });
        world.base_git(Operation::Check { head: HEAD });
        world.git_done(clean());
        world.base_git(Operation::Place { remote: REMOTE.into(), head: HEAD, when: WALL.as_nanos() });
        world.bases(before);
        world.git_done(git::Done::Succeeded);
        world.bases(Some(HEAD));
        let note = world.note();
        let first = if has_base { vec![Step::Look, Step::Copy] } else { vec![Step::Store, Step::Look, Step::Make] };
        let before_steps = [first.as_slice(), &[Step::CheckOut, Step::Contents]].concat();
        assert_eq!(note.before.as_ref(), took(&before_steps));
        assert_eq!(note.hook, Some(Duration::from_secs(2)));
        assert_eq!(note.cut, Some(cut));
        assert_eq!(note.after.as_ref(), took(&[Step::Check, Step::Place]));
        assert_eq!(note.outcome, warm::Outcome::Warmed);
        world.encode(owner, wire::WarmEnd::Warmed { head: HEAD.raw() });
        // The hub does not publish the answer until the engine keeps the output.
        world.quiet();
        world.output_kept(2);
        world.quiet();
        world.output_kept(3);
        world.answer(&finished());
        world.shutdown();
    }
}

#[test]
fn warm_a_head_without_the_hook_retires_the_base_without_running_a_command() {
    use bases::Step::{Look, Retire, Store};
    for (seed, has_base) in [(71, false), (73, true)] {
        let mut world = World::new(seed, has_base);
        world.assign(JOB_SECONDS);
        world.look();
        world.git_done(git::Done::Base(bases::Done::Looked { hook: false }));
        world.base_git(bases::Operation::Retire);
        world.bases(has_base.then_some(OLD_HEAD));
        world.git_done(git::Done::Succeeded);
        world.bases(None);
        let note = world.note();
        let steps: &[bases::Step] = if has_base { &[Look, Retire] } else { &[Store, Look, Retire] };
        assert_eq!(note.before.as_ref(), took(steps));
        assert!(note.hook.is_none() && note.cut.is_none() && note.after.is_empty());
        assert_eq!(note.outcome, warm::Outcome::NoHook);
        let Request::Warm { owner, op: warm::Request::Encode(wire::WarmEnd::NoHook) } = world.take() else {
            panic!("a no-hook result")
        };
        world.quiet();
        world.warm(owner, warm::Event::Encoded(RESULT.into()));
        world.answer(&finished());
        world.shutdown();
    }
}

#[test]
fn warm_discovery_refusals_discard_without_spawning() {
    for (seed, words) in [
        (79, b"hook `.temper/hooks/warm`: missing".as_slice()),
        (83, b"hook `.temper/hooks/warm`: not executable".as_slice()),
        (89, b".temper/hooks/config.toml:2: unknown key `timeout`".as_slice()),
    ] {
        let mut world = World::new(seed, true);
        world.assign(JOB_SECONDS);
        let owner = world.find(JOB_SECONDS);
        world.warm(owner, warm::Event::NotFound { words: words.into() });
        let note = discard(&mut world);
        assert_eq!(note.outcome, warm::Outcome::Failed { detail: words.into() });
        assert!(note.hook.is_none());
        world.answer(&failed(JobFailure::Failed, words));
        world.shutdown();
    }
}

#[test]
fn warm_bad_hook_exits_keep_the_old_base_and_report_the_bounded_tail() {
    for (seed, exit, signal, why) in [
        (97, Exit::Code(7), None, b"exited 7".as_slice()),
        (101, Exit::Signal, Some(15), b"signal 15".as_slice()),
        (103, Exit::Signal, None, b"process went without an exit".as_slice()),
        (107, Exit::Time, Some(9), b"ran past its 25 s".as_slice()),
        (109, Exit::NotRun, None, b"could not start".as_slice()),
    ] {
        let mut world = World::new(seed, true);
        world.assign(JOB_SECONDS);
        let owner = world.find(JOB_SECONDS);
        world.spawn(owner, u64::from(CEILING), None);
        if exit == Exit::Time {
            world.clock(at(4 + u64::from(CEILING)));
        }
        let output = [vec![b'x'; 128].as_slice(), b"last line\n"].concat();
        world.warm(owner, warm::Event::Exited { exit, signal, output: output.into() });
        let note = discard(&mut world);
        let prefix = [LABEL, b": ", why, b"\n"].concat();
        let limit = usize::try_from(DETAIL_BYTES).expect("fixed detail bound");
        let last = b"last line\n";
        let expected = [prefix.as_slice(), &vec![b'x'; limit - prefix.len() - last.len()], last.as_slice()].concat();
        assert_eq!(note.outcome, warm::Outcome::Failed { detail: expected.clone().into() });
        world.answer(&failed(JobFailure::Failed, &expected));
        world.shutdown();
    }
}

#[test]
fn warm_a_changed_tree_fails_as_a_command_without_placing_the_base() {
    let mut world = World::new(113, true);
    world.assign(JOB_SECONDS);
    let owner = world.find(JOB_SECONDS);
    world.spawn(owner, u64::from(CEILING), None);
    world.warm(owner, warm::Event::Exited { exit: Exit::Code(0), signal: None, output: Box::new([]) });
    world.base_git(bases::Operation::Check { head: HEAD });
    let files = [b"Cargo.lock".as_slice(), b"other"].map(Box::from).into();
    world.git_done(git::Done::Base(bases::Done::Checked { files, cut: true }));
    let note = discard(&mut world);
    assert_eq!(note.after.as_ref(), took(&[bases::Step::Check, bases::Step::Discard]));
    let detail = b"hook `.temper/hooks/warm`: left tracked files changed: Cargo.lock, other, and more";
    assert_eq!(note.outcome, warm::Outcome::Failed { detail: detail.as_slice().into() });
    world.answer(&failed(JobFailure::Failed, detail));
    world.shutdown();
}

#[test]
fn warm_git_faults_fail_as_preparation_and_name_the_step() {
    let mut world = World::new(127, true);
    world.assign(JOB_SECONDS);
    world.look();
    world.git_done(git::Done::Failed { fault: git::Fault::Missing { missing: git::Missing::Commit } });
    let note = discard(&mut world);
    let detail = b"warm update: look: Missing(Commit)";
    assert_eq!(note.outcome, warm::Outcome::Failed { detail: detail.as_slice().into() });
    world.answer(&failed(JobFailure::Unprepared(Preparation::Permanent { resource: None }), detail));
    world.shutdown();

    let mut world = World::new(131, true);
    world.assign(JOB_SECONDS);
    let owner = world.find(JOB_SECONDS);
    world.spawn(owner, u64::from(CEILING), None);
    world.warm(owner, warm::Event::Exited { exit: Exit::Code(0), signal: None, output: Box::new([]) });
    world.base_git(bases::Operation::Check { head: HEAD });
    world.git_done(git::Done::FailedWithOutput {
        fault: git::Fault::Broken,
        diagnostic: git::PushDiagnostic::new(b"index unreadable", 0),
    });
    let note = discard(&mut world);
    let detail = b"warm update: check: index unreadable";
    assert_eq!(note.outcome, warm::Outcome::Failed { detail: detail.as_slice().into() });
    world.answer(&failed(JobFailure::Unprepared(Preparation::Transient), detail));
    world.shutdown();

    let mut world = World::new(133, true);
    world.assign(JOB_SECONDS);
    let owner = world.find(JOB_SECONDS);
    world.spawn(owner, u64::from(CEILING), None);
    world.warm(owner, warm::Event::Exited { exit: Exit::Code(0), signal: None, output: Box::new([]) });
    world.base_git(bases::Operation::Check { head: HEAD });
    world.git_done(clean());
    world.base_git(bases::Operation::Place { remote: REMOTE.into(), head: HEAD, when: WALL.as_nanos() });
    world.git_done(git::Done::Failed { fault: git::Fault::Broken });
    world.base_git(bases::Operation::Retire);
    world.git_done(git::Done::Succeeded);
    let note = world.note();
    let detail = b"warm update: place: Broken";
    assert_eq!(note.outcome, warm::Outcome::Failed { detail: detail.as_slice().into() });
    assert_eq!(note.after.as_ref(), took(&[bases::Step::Check, bases::Step::Place, bases::Step::Retire]));
    world.bases(None);
    world.answer(&failed(JobFailure::Unprepared(Preparation::Transient), detail));
    world.shutdown();
}

#[test]
fn warm_cancel_waits_for_the_hook_and_discard() {
    for (seed, running) in [(137, false), (139, true)] {
        let mut world = World::new(seed, true);
        world.assign(JOB_SECONDS);
        let owner = world.find(JOB_SECONDS);
        if running {
            world.spawn(owner, u64::from(CEILING), None);
            hook_began(&mut world, owner);
            world.output_kept(1);
            world.quiet();
        }
        world.event(CANCEL);
        world.expect_warm(owner, warm::Request::Stop);
        world.event(CANCEL);
        world.quiet();
        if running {
            let ending = OutputEnding::Cancelled;
            world.output(owner, ProcessOutput::Ended { ending, wall: WALL });
            world.output_record(2, 0, OutputPart::End(OutputEnd { ending, ended: WALL, read: 0, dropped: 0 }));
            world.quiet();
            world.output_kept(2);
            world.quiet();
            // Even an exit 0 racing the stop is not a successful hook.
            world.warm(owner, warm::Event::Exited { exit: Exit::Code(0), signal: None, output: Box::new([]) });
        } else {
            world.warm(owner, warm::Event::FindStopped);
        }
        let note = discard(&mut world);
        assert_eq!(note.hook, running.then_some(Duration::ZERO));
        assert_eq!(
            note.outcome,
            warm::Outcome::Failed { detail: b"hook `.temper/hooks/warm`: cancelled".as_slice().into() }
        );
        world.answer(&failed(JobFailure::Cancelled(host::Reason::Engine), b"cancelled by engine"));
        world.shutdown();
    }
}

#[test]
fn warm_deadline_stops_the_update_and_waits_for_cleanup() {
    const SECONDS: u64 = 10;
    let mut world = World::new(149, true);
    world.assign(SECONDS);
    world.look();
    world.clock(at(SECONDS - 1));
    world.quiet();
    world.clock(at(SECONDS));
    world.git_cancelled();
    world.git_done(git::Done::Failed { fault: git::Fault::Cancelled });
    let note = discard(&mut world);
    assert_eq!(note.outcome, warm::Outcome::Failed { detail: b"job deadline passed".as_slice().into() });
    world.answer(&failed(JobFailure::Deadline, b"deadline passed"));
    world.shutdown();

    for (seed, running) in [(151, false), (153, true)] {
        let mut world = World::new(seed, true);
        world.assign(JOB_SECONDS);
        let owner = world.find(JOB_SECONDS);
        if running {
            world.spawn(owner, u64::from(CEILING), None);
        }
        // A stopped process or discovery can still be draining at the job deadline.
        world.clock(at(JOB_SECONDS));
        world.expect_warm(owner, warm::Request::Stop);
        let terminal = if running {
            warm::Event::Exited { exit: Exit::Time, signal: Some(9), output: Box::new([]) }
        } else {
            warm::Event::FindStopped
        };
        world.warm(owner, terminal);
        let note = discard(&mut world);
        assert_eq!(
            note.outcome,
            warm::Outcome::Failed { detail: b"hook `.temper/hooks/warm`: job deadline passed".as_slice().into() }
        );
        world.answer(&failed(JobFailure::Deadline, b"deadline passed"));
        world.shutdown();
    }
}

#[test]
fn warm_requires_time_for_the_hook_and_final_placement() {
    let mut world = World::new(157, true);
    world.assign(JOB_SECONDS);
    let owner = world.find(JOB_SECONDS);
    world.clock(at(JOB_SECONDS - 600 - u64::from(CEILING) + 1));
    world.warm(owner, warm::Event::Found { time: Duration::from_secs(u64::from(CEILING)), cut: None });
    let note = discard(&mut world);
    let detail =
        b"hook `.temper/hooks/warm`: job deadline leaves less than the hook's time and 600 s to place the base";
    assert_eq!(note.outcome, warm::Outcome::Failed { detail: detail.as_slice().into() });
    assert!(note.hook.is_none());
    world.answer(&failed(JobFailure::Failed, &detail[..usize::try_from(DETAIL_BYTES).expect("fixed detail bound")]));
    world.shutdown();
}

#[test]
fn warm_checkout_refusals_are_unprepared_jobs() {
    let mut world = World::new(167, true);
    world.assign(JOB_SECONDS);
    let owner = world.find(JOB_SECONDS);
    for (remote, from, failure, detail) in [
        (REMOTE, Some(OLD_HEAD), Preparation::Transient, b"warm update: admission refused: busy".as_slice()),
        (b"org/other".as_slice(), None, Preparation::Transient, b"warm update: admission refused: full".as_slice()),
        (
            b"org/bad\n".as_slice(),
            None,
            Preparation::Permanent { resource: None },
            b"warm update: admission refused: invalid".as_slice(),
        ),
    ] {
        let incoming = Token::new(82);
        let mut event = assignment(JOB_SECONDS);
        let Event::AssignJob { job, items: Ok(items), .. } = &mut event else { panic!("valid fixture") };
        job.run = incoming;
        let wire::CheckoutAddress::Resolved(address) = &mut items.repositories[0].address else {
            panic!("a resolved address in the fixture");
        };
        address.remote = remote.into();
        world.event(event);
        let note = world.note_for(remote, from);
        assert_eq!(note.outcome, warm::Outcome::Failed { detail: detail.into() });
        assert!(note.before.is_empty() && note.after.is_empty() && note.hook.is_none());
        world.answer_for(incoming, &failed(JobFailure::Unprepared(failure), detail), 1);
        world.bases(Some(OLD_HEAD));
    }
    world.event(CANCEL);
    world.expect_warm(owner, warm::Request::Stop);
    world.warm(owner, warm::Event::FindStopped);
    let _note = discard(&mut world);
    world.answer(&failed(JobFailure::Cancelled(host::Reason::Engine), b"cancelled by engine"));
    world.shutdown();
}

#[test]
fn warm_invalid_assignments_never_touch_the_checkout() {
    type Change = fn(&mut wire::Workspace, &mut wire::JobSpec);
    let cases: &[(Change, &[u8])] = &[
        (|_, spec| spec.command = b"work/do-something".as_slice().into(), b"warm command must be empty"),
        (|_, spec| spec.warm = None, b"warm request"),
        (|items, _| items.repositories = Box::new([]), b"warm needs exactly one repository"),
        (
            |items, _| {
                let mut repositories = std::mem::take(&mut items.repositories).into_vec();
                repositories.push(repository(b"other"));
                items.repositories = repositories.into_boxed_slice();
            },
            b"warm needs exactly one repository",
        ),
        (
            |items, _| items.repositories[0].name = b"other".as_slice().into(),
            b"warm repository name differs from the request",
        ),
        (
            |items, _| {
                items.repositories[0].access = wire::Access::CreateOnly { branch: b"ways/other".as_slice().into() }
            },
            b"warm needs a read-only repository",
        ),
        (
            |items, _| items.repositories[0].start = wire::Start::Commit { commit: OLD_HEAD.raw() },
            b"warm needs the requested head as a commit start",
        ),
        (|items, _| items.repositories[0].save = Some(b"saved".as_slice().into()), b"warm does not take saved work"),
        (|items, _| items.repositories[0].admit = true, b"warm does not take admission"),
        (|items, _| items.repositories[0].copy = true, b"warm does not take a copy"),
        (
            |items, _| {
                items.documents = Some(wire::DocumentsItem {
                    tag: 1,
                    name: b"documents".as_slice().into(),
                    address: wire::CheckoutAddress::Resolved(wire::GitAddress {
                        remote: b"org/documents".as_slice().into(),
                        git: None,
                    }),
                    identity: 7,
                    account: None,
                    reference: b"refs/heads/main".as_slice().into(),
                    start: None,
                    writable: false,
                    destination: None,
                });
            },
            b"documents require a hosted run",
        ),
        (
            |items, _| {
                items.files = Some(wire::FilesItem {
                    received: b"in".as_slice().into(),
                    to_hand: b"out".as_slice().into(),
                    waiting: Box::new([]),
                    hand: wire::HandBounds { file_bytes: 64, files: 1, bytes: 64 },
                });
            },
            b"chat files require a hosted run",
        ),
    ];
    let mut world = World::new(163, true);
    for &(change, why) in cases {
        let mut event = assignment(JOB_SECONDS);
        let Event::AssignJob { items: Ok(items), spec: Ok(spec), .. } = &mut event else { panic!("valid fixture") };
        change(items, spec);
        world.event(event);
        world.answer(&JobEnding::Refused(JobRefusal::Invalid(JobInvalid::Start { why: why.into() })));
        world.bases(Some(OLD_HEAD));
    }
    world.event(assignment(MAX_SECONDS + 1));
    world.answer(&JobEnding::Refused(JobRefusal::Invalid(JobInvalid::Deadline)));
    world.bases(Some(OLD_HEAD));
    world.shutdown();
}
