//! Which workers a warm job goes to: at a move of the landing branch, and at a worker's hello.
use super::warm_jobs::with_repositories;
use super::warm_jobs::{FIRST, LANDING, SECOND, UNADOPTED, WITHOUT_KIND, hello, jobs, pushed, repository, target};
use super::*;
use fixtures::{BASE, HEAD};
use skein_forge::api::Commit;

/// A hello: the worker's number, whether its jobs cover the warm kind, and the bases it names.
type Hello = (u32, bool, &'static [(skein_forge::api::Repository, Commit)]);

const NO_BASE: &[(skein_forge::api::Repository, Commit)] = &[];
const BEHIND: &[(skein_forge::api::Repository, Commit)] = &[(REPO, BASE)];
const AT_HEAD: &[(skein_forge::api::Repository, Commit)] = &[(REPO, HEAD)];
const UNKNOWN_REPOSITORY: &[(skein_forge::api::Repository, Commit)] = &[(UNADOPTED, BASE)];

#[test]
fn a_move_sends_a_job_to_each_covering_worker_whatever_its_base() {
    let rows: [(&str, &[Hello], &[u32]); 5] = [
        ("each covering worker", &[(FIRST, true, NO_BASE), (SECOND, true, NO_BASE)], &[FIRST, SECOND]),
        ("not a worker whose jobs lack the kind", &[(FIRST, true, NO_BASE), (WITHOUT_KIND, false, NO_BASE)], &[FIRST]),
        ("not a worker that lacks the kind, whatever its base", &[(WITHOUT_KIND, false, BEHIND)], &[]),
        ("a worker with an old base", &[(FIRST, true, BEHIND), (SECOND, true, AT_HEAD)], &[FIRST, SECOND]),
        ("no worker linked", &[], &[]),
    ];
    for (name, hellos, expected) in rows {
        let row = repository();
        let mut d = with_repositories(core::slice::from_ref(&row));
        for (worker, covers, bases) in hellos {
            hello(&mut d, *worker, *covers, bases);
        }
        let sent = jobs(&pushed(&mut d, REPO, LANDING, HEAD));
        assert_eq!(sent.len(), expected.len(), "{name}");
        for (job, worker) in sent.iter().zip(expected) {
            assert_eq!(*job, target(*worker, REPO, row.project, LANDING, HEAD), "{name}");
        }
    }
}

#[test]
fn a_hello_is_caught_up_when_its_base_is_behind_or_its_repository_is_hooked() {
    // (hooked: another worker's base already warmed the repository; the hello; whether it gets a job at the tip)
    let rows: [(&str, bool, Hello, bool); 7] = [
        ("no base and no hook: nothing to catch up", false, (SECOND, true, NO_BASE), false),
        ("no base where a worker's base hooked the repository", true, (SECOND, true, NO_BASE), true),
        ("a base behind the tip", false, (SECOND, true, BEHIND), true),
        ("a base at the tip", false, (SECOND, true, AT_HEAD), false),
        ("a base behind, but the jobs lack the kind", false, (WITHOUT_KIND, false, BEHIND), false),
        ("no base and a hook, but the jobs lack the kind", true, (WITHOUT_KIND, false, NO_BASE), false),
        ("a base of a repository nobody adopted is none", false, (SECOND, true, UNKNOWN_REPOSITORY), false),
    ];
    for (name, hooked, (worker, covers, bases), job) in rows {
        let row = repository();
        let mut d = with_repositories(core::slice::from_ref(&row));
        if hooked {
            hello(&mut d, FIRST, true, AT_HEAD);
        }
        pushed(&mut d, REPO, LANDING, HEAD);
        let sent = jobs(&hello(&mut d, worker, covers, bases));
        if job {
            assert_eq!(sent.as_ref(), [target(worker, REPO, row.project, LANDING, HEAD)], "{name}");
        } else {
            assert!(sent.is_empty(), "{name}: {sent:?}");
        }
    }
}
