//! A close job's delivery (temper/docs/design/domain/worker/jobs.md).
use temper_system_world::composed::{World, close_job::Row};

#[test]
fn a_close_changes_job_runs_on_its_worker() {
    for row in [Row::Settled, Row::Unchanged] {
        let report = World::close_job(928, row).run_close_job();
        let worker_close = jig_domain_link::JobBound {
            result: temper_engine_service_vocabulary::limits::CLOSE_RESULT_BYTES,
            ..temper_engine_service_vocabulary::limits::close_bound()
        };
        assert!(report.hello.contains(&worker_close));
        assert_eq!(report.program, [report.directory.as_slice(), b"/repo/.temper/hooks/close"].concat());
        assert_eq!(
            report.args,
            [report.program.clone(), b"close".to_vec(), [report.directory.as_slice(), b"/request.json"].concat()]
        );
        assert_eq!(report.request, br#"{"version":1,"goal":1,"changes":[{"task":9,"landed":true}]}"#);
        let result = if row == Row::Settled {
            br#"{"settled":["status.md"]}"#.as_slice()
        } else {
            br#"{"settled":[]}"#.as_slice()
        };
        assert_eq!(report.job_result, jig_domain_tasks::TaskResult::Job { bytes: result.into() });
        if row == Row::Settled {
            assert_ne!(report.head, Some(report.tip));
            assert_eq!(report.parents, [report.tip]);
            assert_eq!(report.message, b"Settle goal 1's status");
            assert_eq!(report.tree.get(b"status.md".as_slice()).map(Vec::as_slice), Some(b"settled\n".as_slice()));
            assert_eq!(report.pushes, 1);
            assert!(report.opened, "{report:?}");
            assert!(!report.no_change);
        } else {
            assert!(report.head.is_none());
            assert_eq!(report.pushes, 0);
            assert!(!report.opened);
            assert!(report.no_change, "{report:?}");
        }
    }
}

// temper/docs/design/protocol/hooks.md, 4.2: the closer and worker meet at the hook path.
#[test]
fn the_goals_close_hook_settles_its_status_without_a_project_command() {
    let report = World::close_hook(928).run_close_job();
    assert_eq!(report.program, [report.directory.as_slice(), b"/repo/.temper/hooks/close"].concat());
    assert_eq!(report.request, br#"{"version":1,"goal":1,"changes":[]}"#);
    assert_eq!(report.parents, [report.tip]);
    assert_eq!(report.tree.get(b"status.md".as_slice()).map(Vec::as_slice), Some(b"settled\n".as_slice()));
    assert!(report.opened);
}
