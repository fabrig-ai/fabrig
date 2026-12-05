//! The ended goal and its kept close output (temper/docs/design/client/pages/task-output.md, 8).
use super::{Joint, LandingMode, client, engine, fixtures};
use jig_domain_host::{JobEnding, LinkUp, Work};
use jig_domain_link::{Output, OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputPart, OutputPipe, OutputRun};
use jig_domain_tasks as tasks;
use temper_engine_domain_world::protocol;
use temper_engine_service_vocabulary::limits::{CLOSE_RESULT_BYTES, close_bound};

pub(super) fn configure(config: &mut engine::Config, limits: &mut engine::Limits) {
    let bound = close_bound();
    config.core.jobs = Box::new([bound]);
    limits.tasks.spec_bytes = bound.spec;
    limits.tasks.inbox_bytes = CLOSE_RESULT_BYTES * limits.tasks.inbox_messages;
    limits.tasks.result_bytes = CLOSE_RESULT_BYTES;
    limits.forge.client.op_bytes = limits.forge.client.op_bytes.max(CLOSE_RESULT_BYTES);
    limits.journal.result_bytes = limits.journal.result_bytes.max(CLOSE_RESULT_BYTES);
    // The full close contract and reserved results must fit a retained task row.
    let row =
        u32::try_from(engine::row_bound(limits).expect("close task row bound")).expect("close row fits a carrier");
    limits.journal.transcript_bytes = limits.journal.transcript_bytes.max(row);
    limits.loads.transcript_bytes = limits.loads.transcript_bytes.max(row);
    limits.loads.bytes = limits.loads.bytes.max(row);
    limits.loads.reply_bytes = limits.loads.reply_bytes.max(limits.loads.bytes);
}

impl Joint {
    /// A branched goal whose closer settles nothing, but whose hook kept both pipes.
    #[must_use]
    pub fn ended_goal_with_close_output(seed: u64, limits: &client::Limits) -> (Self, u64, u64, u64) {
        const STDOUT: &[u8] = b"checked\n";
        const STDERR: &[u8] = b"warning\n";
        let mut front = Self::change_landing(seed, limits, None, LandingMode::GoalWithClose, false, None, None);
        fixtures::adopt_status_goal_way(&mut front);
        let goal = front.begin_status_goal();
        let driver = &mut front.engine;
        let row = driver.task(goal).expect("goal running");
        driver.answer(
            fixtures::QUESTION_WORKER,
            goal,
            row.attempt,
            row.run_spent(),
            tasks::End::Parked,
            engine::Parts::none(),
        );
        driver.settle();
        let job = driver
            .delivered
            .iter()
            .find_map(|delivery| match delivery {
                engine::Delivery::AssignedJob { job, .. } => Some(job),
                _ => None,
            })
            .unwrap_or_else(|| panic!("close job not placed: {:?}", driver.task(goal)));
        assert_eq!(job.kind, close_bound().kind);
        let (run, attempt) = (job.run, job.attempt);
        let number = run.raw();
        let tasks::Party::Task(change) = driver.task(number).expect("close job").requester else {
            panic!("job's change")
        };
        let tasks::Party::Task(closer) = driver.task(change).expect("close change").requester else {
            panic!("change's closer")
        };
        assert_eq!(driver.task(closer).expect("closer").requester, tasks::Party::Task(goal));
        let wall = driver.env.wall;
        let bytes = [STDOUT, STDERR].concat();
        let length = skein_lib::len_u64(bytes.len());
        let parts = [
            (
                0,
                OutputPart::Begin(OutputBegin {
                    label: b"hook `.temper/hooks/close`".as_slice().into(),
                    started: wall,
                }),
            ),
            (
                0,
                OutputPart::Chunk(OutputChunk {
                    bytes: bytes.into_boxed_slice(),
                    runs: Box::new([
                        OutputRun {
                            pipe: OutputPipe::Stdout,
                            length: u32::try_from(STDOUT.len()).expect("stdout fits"),
                        },
                        OutputRun {
                            pipe: OutputPipe::Stderr,
                            length: u32::try_from(STDERR.len()).expect("stderr fits"),
                        },
                    ]),
                }),
            ),
            (
                length,
                OutputPart::End(OutputEnd {
                    ending: OutputEnding::Exited { code: 0 },
                    ended: wall,
                    read: length,
                    dropped: 0,
                }),
            ),
        ];
        for (number, (at, part)) in (1..).zip(parts) {
            driver.send(protocol::up(
                fixtures::QUESTION_WORKER,
                LinkUp::Output { run, attempt, output: Output { number, process: 1, at, part } },
                engine::Parts::none(),
            ));
            // A worker offers the next record only after the previous one is kept.
            driver.settle();
        }
        let answer = driver.protocol.answer_job(
            fixtures::QUESTION_WORKER,
            number,
            attempt.raw(),
            JobEnding::Finished {
                result: br#"{"settled":[]}"#.as_slice().into(),
                work: Work { left: None, saved: None },
            },
        );
        driver.send(answer);
        driver.settle();
        for task in [number, change, closer, goal] {
            let key = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)));
            assert!(
                matches!(driver.store.rows.get(&key), Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) if matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Done(_)))),
                "task {task} not done: {:?}",
                driver.task(task)
            );
        }
        (front, goal, change, number)
    }
}
