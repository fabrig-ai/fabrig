//! jig/docs/design/protocol/channel/output.md, 7: one job, two interruptions, one durable output log.
use jig_domain_core::OutputRecord;
use jig_domain_link::OutputPipe::{Stderr, Stdout};
use jig_domain_link::{OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputGap, OutputPart, OutputRun};
use jig_protocol_store::OutputProcess;
use skein_lib::{Duration, Wall};

#[test]
fn a_jobs_output_is_kept_once_across_a_redial_and_engine_restart() {
    let run = jig_channel_world::job_output::run();
    // The first chunk and the second begin were durable before their acknowledgements were lost.
    assert_eq!(run.received_before_restart, [1, 2, 2, 3, 4, 5, 6]);
    assert_eq!(run.received_after_restart, [6, 7, 8]);

    let wall = |ms| Wall::from_nanos(Duration::from_millis(ms).as_nanos());
    let begin = |label: &[u8], started| OutputPart::Begin(OutputBegin { label: label.into(), started: wall(started) });
    let chunk = |bytes: &[u8], runs: [OutputRun; 2]| {
        OutputPart::Chunk(OutputChunk { bytes: bytes.into(), runs: Box::new(runs) })
    };
    let end = |ended, read, dropped| OutputEnd {
        ending: OutputEnding::Exited { code: 0 },
        ended: wall(ended),
        read,
        dropped,
    };
    let record = |process, at, part| OutputRecord { attempt: 1, process, at, part };
    let first_end = end(20, 13, 5);
    let second_end = end(40, 3, 0);
    let compile = [
        record(1, 0, begin(b"compile", 10)),
        record(1, 0, chunk(b"out!", [OutputRun { pipe: Stdout, length: 3 }, OutputRun { pipe: Stderr, length: 1 }])),
        record(1, 4, chunk(b"err+", [OutputRun { pipe: Stderr, length: 3 }, OutputRun { pipe: Stdout, length: 1 }])),
        record(1, 8, OutputPart::Gap(OutputGap { bytes: 5 })),
        record(1, 13, OutputPart::End(first_end.clone())),
    ];
    let verify = [
        record(2, 0, begin(b"verify", 30)),
        record(2, 0, chunk(b"ok?", [OutputRun { pipe: Stdout, length: 2 }, OutputRun { pipe: Stderr, length: 1 }])),
        record(2, 3, OutputPart::End(second_end.clone())),
    ];
    assert_eq!(run.records, [compile.to_vec(), verify.to_vec()]);
    assert_eq!(
        run.committed.iter().map(|(_, record)| record).collect::<Vec<_>>(),
        compile.iter().chain(&verify).collect::<Vec<_>>()
    );
    assert_eq!(
        run.processes.as_ref(),
        &[
            OutputProcess {
                attempt: 1,
                process: 1,
                label: "compile".into(),
                started: 10,
                length: 13,
                gaps: 5,
                end: Some(first_end)
            },
            OutputProcess {
                attempt: 1,
                process: 2,
                label: "verify".into(),
                started: 30,
                length: 3,
                gaps: 0,
                end: Some(second_end)
            },
        ]
    );
    let (last_output, _) = run.committed.last().expect("last output commit");
    assert!(run.answer_commit.expect("job answer committed") > *last_output);
}
