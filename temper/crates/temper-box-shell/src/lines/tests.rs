use super::note_line;
#[test]
fn joined_job_notes_delegate_to_each_halfs_words() {
    use jig_domain_host::{JobFailure, Preparation};
    use temper_service::{EngineNote, JobDiagnostic, JobDiagnosticEnding, Note, WorkerJobEnding, worker_alone};
    for (worker, prefix) in [
        (false, "temper serve: task 3 run 7 attempt 2 failed Unprepared(Transient): job 3: "),
        (true, "temper worker: run 7 attempt 2 job 3 merge failed Unprepared(Transient): "),
    ] {
        let why = b"fetch base: Broken\n\xff";
        let failure = JobFailure::Unprepared(Preparation::Transient);
        let note = if worker {
            Note::Worker(worker_alone::Note::WorkerJob {
                run: 7,
                attempt: 2,
                kind: 3,
                verb: b"merge".as_slice().into(),
                ending: WorkerJobEnding::Failed { failure, detail: why.as_slice().into() },
                why: why.as_slice().into(),
            })
        } else {
            Note::Engine(EngineNote::JobAnswered(JobDiagnostic {
                task: 3,
                run: 7,
                attempt: 2,
                kind: 3,
                ending: JobDiagnosticEnding::Failed { failure, detail: why.as_slice().into() },
            }))
        };
        assert_eq!(note_line("temper", note), format!("{prefix}fetch base: Broken\\n\\xff\n"));
    }
}

#[test]
fn a_laid_serve_ends_with_the_planned_restart_status_and_line() {
    let dirs = temper_shell::directories::Directories {
        config: b"/config".as_slice().into(),
        data: b"/data".as_slice().into(),
        cache: b"/cache".as_slice().into(),
        origins: [skein_shell::Origin::Default; 3],
    };
    let end = temper_service::End::Engine(temper_engine_service::End::Laid);
    assert_eq!(
        super::ending_with_binary("temper-box", Some(&end), false, &dirs, b"/data", &[]),
        ("temper: the playground is laid; starting again\n".to_owned(), 75)
    );
}
