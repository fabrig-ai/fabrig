//! Laid facts read as forge state, without playing calls (skein/docs/design/testing/fakes/forge-laid.md, 5).
use super::*;
use crate::api::{CommitMessage, Conclusion, ContextCue, Ended, JobWait, Run, RunEvent, RunState, StepStatus};
use crate::lay::{self, Head, Job, Merged};

const FEATURE: &[u8] = b"feature";
const GOAL: &[u8] = b"goal";
const MISSING: &[u8] = b"missing";
const FEATURE_PULL: u64 = 1;
const NOW: u64 = 5_000;

fn at(secs: u64) -> Time {
    Time::from_nanos(Duration::from_secs(secs).as_nanos())
}

fn reading(h: &mut Harness, seconds: u64) {
    h.env.now = at(seconds);
    h.env.wall = Wall::from_nanos(Duration::from_secs(seconds.saturating_add(100_000)).as_nanos());
}

fn commit(h: &mut Harness, parent: Option<u64>, merge_parent: Option<u64>, tree: &[(&[u8], &[u8])]) -> u64 {
    lay::commit(
        &mut h.domain,
        &h.env,
        lay::Commit {
            parent,
            merge_parent,
            tree: files(tree),
            message: copy_of(b"whole tree"),
            ago: Duration::from_secs(8),
        },
    )
    .unwrap()
}

fn branch(h: &mut Harness, name: &[u8], commit: u64) {
    lay::branch(&mut h.domain, REPOSITORY, name, commit).unwrap();
}

fn issue(number: u64) -> lay::Item {
    lay::Item {
        number,
        author: PERSON,
        title: copy_of(b"question"),
        body: copy_of(b"body"),
        ago: Duration::from_secs(3_600),
        pull: None,
    }
}

fn pull(number: u64, commit: u64, merged: Option<Merged>) -> lay::Item {
    let pull = lay::Pull { head: copy_of(FEATURE), base: copy_of(MAIN), commit, merged };
    lay::Item { pull: Some(pull), ..issue(number) }
}

fn item(h: &mut Harness, item: lay::Item) -> Result<(), Error> {
    lay::item(&mut h.domain, &h.env, REPOSITORY, item)
}

fn comment(h: &mut Harness, number: u64, ago: u64, body: &[u8]) -> u64 {
    lay::comment(
        &mut h.domain,
        &h.env,
        REPOSITORY,
        lay::Comment { number, author: MAINTAINER, body: copy_of(body), ago: Duration::from_secs(ago) },
    )
    .unwrap()
}

fn history(h: &Harness, head: u64) -> Box<[CommitMessage]> {
    let Answer::Commits { commits } = h.inspect(&Read::History { head }).unwrap() else { panic!("history rows") };
    commits
}

#[test]
fn laid_commits_keep_the_whole_tree_wall_time_and_both_parents() {
    let mut h = Harness::new(calm());
    reading(&mut h, NOW);
    let tree = &[(b"build".as_slice(), b"green".as_slice())];
    let first = commit(&mut h, Some(FIRST), None, tree);
    let unchanged = &[(b"README".as_slice(), b"hello".as_slice()), (b"ci", b"green")];
    let again = commit(&mut h, Some(FIRST), None, unchanged);
    let merged = commit(&mut h, Some(first), Some(again), tree);
    assert_eq!((first, again, merged), (2, 3, 4), "an unchanged tree still takes an id");
    branch(&mut h, MAIN, merged);
    assert_eq!(h.inspect(&Read::Tree { commit: first }), Ok(Answer::Tree(files(tree))));
    let rows = history(&h, merged);
    assert_eq!(
        rows[2],
        CommitMessage {
            time: h.env.wall.as_secs() - 8,
            id: first,
            parents: Box::new([FIRST]),
            message: copy_of(b"whole tree"),
        }
    );
    assert_eq!(rows[0].parents.as_ref(), [first, again]);
    assert_eq!((h.domain.clock, h.domain.wall, h.domain.now), (at(NOW), h.env.wall, h.env.now));

    let before = h.domain.image().unwrap();
    reading(&mut h, NOW + 100);
    let invalid = lay::Commit {
        parent: None,
        merge_parent: Some(FIRST),
        tree: files(tree),
        message: Box::new([]),
        ago: Duration::ZERO,
    };
    assert_eq!(lay::commit(&mut h.domain, &h.env, invalid), Err(Error::Missing(What::Commit)));
    assert_eq!(h.domain.image().unwrap(), before);
}

#[test]
fn laid_branches_upload_ancestry_and_move_only_open_pull_heads() {
    let config = Config { limits: Limits { name_bytes: 32, ..LIMITS }, ..calm() };
    let mut h = Harness::new(config);
    let tally = h.domain.tally();
    reading(&mut h, NOW);
    let feature = commit(&mut h, Some(FIRST), None, &[(b"feature", b"one")]);
    let main = commit(&mut h, Some(FIRST), None, &[(b"doc", b"two")]);
    let side = commit(&mut h, Some(FIRST), None, &[(b"side", b"two")]);
    let merged = commit(&mut h, Some(feature), Some(side), &[(b"feature", b"two")]);
    branch(&mut h, FEATURE, feature);
    branch(&mut h, MAIN, main);
    item(&mut h, pull(15, feature, None)).unwrap();
    item(&mut h, pull(16, feature, Some(Merged { commit: main, ago: Duration::ZERO }))).unwrap();
    let (before, _) = h.item(15);
    assert!(!h.domain.has(REPOSITORY).contains(&side));
    branch(&mut h, FEATURE, merged);
    assert!(h.domain.has(REPOSITORY).contains(&side));
    assert_eq!(h.pull(15).commit, merged);
    assert_eq!(h.pull(16).commit, feature, "a merged pull does not follow its head branch");
    assert!(!h.pull(15).checking);
    assert_eq!(h.item(15).0.updated, before.updated, "a branch fact carries no time");
    for (name, tip, ancestry) in
        [(FEATURE, merged, [merged, side, feature, FIRST].as_slice()), (MAIN, main, [main, FIRST].as_slice())]
    {
        assert_eq!(h.domain.branches(REPOSITORY).get(name), Some(&tip));
        let reference = skein_lib::bytes::concat(&[b"refs/heads/", name]);
        assert_eq!(h.inspect(&Read::Ref { name: reference }), Ok(Answer::Commit(tip)));
        let history = history(&h, tip);
        assert_eq!(history.len(), ancestry.len());
        for (row, &commit) in history.iter().zip(ancestry) {
            assert_eq!(row.id, commit);
        }
        assert_eq!(h.inspect(&Read::Statuses { commit: tip }), Ok(Answer::Statuses(Box::new([]))));
    }
    assert_eq!(h.domain.pop_observation(), None);
    assert_eq!(h.domain.deliveries(), 0);
    assert_eq!(h.domain.next_deadline(), None);
    assert!(h.out.is_empty());
    assert_eq!(h.domain.tally(), tally);

    for name in [b"stage".as_slice(), b"release"] {
        branch(&mut h, name, FIRST);
    }
    let unuploaded = commit(&mut h, Some(FIRST), None, &[(b"draft", b"one")]);
    let before = h.domain.image().unwrap();
    assert_eq!(lay::branch(&mut h.domain, REPOSITORY, b"draft", unuploaded), Err(Error::Full));
    assert_eq!(h.domain.image().unwrap(), before, "a refused branch does not upload objects");
}

#[test]
fn dropping_a_laid_branch_keeps_its_commits_without_effects() {
    let mut h = Harness::new(calm());
    let head = commit(&mut h, Some(FIRST), None, &[(b"goal", b"done")]);
    branch(&mut h, GOAL, head);
    // A closed pull may continue to name the branch as its base.
    let mut merged = pull(FEATURE_PULL, head, Some(Merged { commit: head, ago: Duration::ZERO }));
    merged.pull.as_mut().unwrap().base = copy_of(GOAL);
    item(&mut h, merged).unwrap();
    let before = h.domain.tally();

    lay::drop_branch(&mut h.domain, REPOSITORY, GOAL).unwrap();

    assert_eq!(h.domain.branch(REPOSITORY, GOAL), None);
    assert!(h.domain.has(REPOSITORY).contains(&head));
    assert_eq!(h.pull(FEATURE_PULL).base.as_ref(), GOAL);
    assert_eq!(h.pull(FEATURE_PULL).merged, Some(head));
    assert_eq!(h.domain.pop_observation(), None);
    assert_eq!(h.domain.deliveries(), 0);
    assert_eq!(h.domain.next_deadline(), None);
    assert_eq!(h.domain.tally(), before);
}

#[test]
fn refusing_to_drop_a_branch_keeps_the_forge_unchanged() {
    let mut h = Harness::new(calm());
    branch(&mut h, FEATURE, FIRST);
    branch(&mut h, GOAL, FIRST);
    let mut open = pull(FEATURE_PULL, FIRST, None);
    open.pull.as_mut().unwrap().base = copy_of(GOAL);
    item(&mut h, open).unwrap();
    let before = h.domain.image().unwrap();
    for (name, error) in [
        (MAIN, Error::Refused),
        (FEATURE, Error::Refused),
        (GOAL, Error::Refused),
        (MISSING, Error::Missing(What::Branch)),
    ] {
        assert_eq!(lay::drop_branch(&mut h.domain, REPOSITORY, name), Err(error), "{name:?}");
        assert_eq!(h.domain.image().unwrap(), before);
    }
}

#[test]
fn laid_items_keep_numbers_times_and_open_or_merged_pull_state() {
    let config = Config { skew: Skew::Ahead(Duration::from_secs(20)), resolution: Duration::from_secs(10), ..calm() };
    let mut h = Harness::new(config);
    reading(&mut h, NOW + 7);
    item(&mut h, issue(12)).unwrap();
    let (opened, _) = h.item(12);
    assert_eq!((opened.state, opened.kind, opened.author), (State::Open, Kind::Issue, PERSON));
    assert_eq!((&*opened.title, &*opened.body), (b"question".as_slice(), b"body".as_slice()));
    assert_eq!((opened.created, opened.updated), (at(NOW + 20 - 3_600), at(NOW + 20 - 3_600)));
    assert_eq!(h.issue(PERSON, b"next"), 13);

    let head = commit(&mut h, Some(FIRST), None, &[(b"work", b"one")]);
    branch(&mut h, FEATURE, head);
    let before = h.domain.image().unwrap();
    reading(&mut h, NOW + 100);
    assert_eq!(item(&mut h, issue(11)), Err(Error::Exists));
    assert_eq!(item(&mut h, issue(12)), Err(Error::Exists));
    assert_eq!(item(&mut h, pull(15, FIRST, None)), Err(Error::Stale));
    assert_eq!(h.domain.image().unwrap(), before, "refusals do not even read the clock");
    item(&mut h, pull(15, head, None)).unwrap();
    let opened = h.pull(15);
    assert_eq!((&*opened.head, &*opened.base, opened.commit), (FEATURE, MAIN, head));
    assert_eq!(opened.state, State::Open);
    assert!(!opened.checking);
    assert!(opened.mergeable);
    assert_eq!(item(&mut h, pull(16, head, None)), Err(Error::Exists));

    let gone = commit(&mut h, Some(FIRST), None, &[(b"gone", b"work")]);
    let squashed = commit(&mut h, Some(FIRST), None, &[(b"gone", b"work")]);
    let merge = Merged { commit: squashed, ago: Duration::from_secs(60) };
    let mut merged = pull(17, gone, Some(merge));
    merged.pull.as_mut().unwrap().head = copy_of(b"deleted");
    let before = h.domain.image().unwrap();
    assert_eq!(item(&mut h, merged.clone()), Err(Error::Refused));
    assert_eq!(h.domain.image().unwrap(), before, "a refused merge does not upload the head");
    let main = commit(&mut h, Some(squashed), None, &[(b"gone", b"later")]);
    branch(&mut h, MAIN, main);
    item(&mut h, merged).unwrap();
    let closed = h.pull(17);
    assert_eq!((closed.state, closed.commit, closed.merged), (State::Closed, gone, Some(squashed)));
    assert_eq!((&*closed.head, &*closed.base, closed.base_commit), (b"deleted".as_slice(), MAIN, Some(main)));
    assert_eq!(h.item(17).0.updated, at(NOW + 100 + 20 - 60));
    assert!(h.domain.has(REPOSITORY).contains(&gone));
    assert_eq!(h.branch(b"deleted"), None);
    item(&mut h, pull(18, head, Some(Merged { commit: squashed, ago: Duration::from_secs(20) }))).unwrap();
    assert_eq!(h.pull(18).merged, Some(squashed), "a merged pull may still have its head branch");
}

#[test]
fn laid_comments_take_live_ids_and_move_updated_time_only_forward() {
    let mut h = Harness::new(calm());
    reading(&mut h, NOW);
    item(&mut h, issue(12)).unwrap();
    assert_eq!(comment(&mut h, 12, 100, b"later"), 1);
    assert_eq!(h.item(12).0.updated, at(NOW - 100));
    assert_eq!(comment(&mut h, 12, 200, b"earlier"), 2);
    assert_eq!(h.item(12).0.updated, at(NOW - 100));
    let Answer::Comments(rows) = h.inspect(&Read::Comments { number: 12, since: None }).unwrap() else {
        panic!("thread")
    };
    assert_eq!((rows[0].id, rows[0].author, &*rows[0].body), (1, MAINTAINER, b"later".as_slice()));
    assert_eq!(rows[0].created, at(NOW - 100));
    assert_eq!((rows[1].id, rows[1].created), (2, at(NOW - 200)));
    assert_eq!(h.domain.pop_observation(), None);
    let before = h.domain.image().unwrap();
    let missing = lay::Comment { number: 11, author: PERSON, body: copy_of(b"missing"), ago: Duration::ZERO };
    assert_eq!(lay::comment(&mut h.domain, &h.env, REPOSITORY, missing), Err(Error::Missing(What::Item)));
    assert_eq!(h.domain.image().unwrap(), before);
    assert_eq!(h.comment(PERSON, 12, b"live"), 3);
}

const START: u64 = NOW - 5;
const UNIT_END: u64 = NOW + 20;
const E2E_END: u64 = UNIT_END + 7;
const CUE_TREE: &[(&[u8], &[u8])] = &[(b".ci/e2e", b"fail")];

fn sequence() -> Harness {
    let mut setup = setup();
    setup.checks.contexts = names(&[b"lint", b"unit", b"e2e"]);
    let ranges = [5, 20, 7].map(Duration::from_secs);
    setup.checks.sequence = Some(Box::new(ranges.map(|span| Some((span, span)))));
    setup.checks.cues =
        Box::new([ContextCue { context: copy_of(b"e2e"), cue: Cue::Declared { path: copy_of(b".ci/e2e") } }]);
    let config = Config {
        limits: Limits { contexts: 3, ..LIMITS },
        latency_min: Duration::ZERO,
        latency_max: Duration::ZERO,
        ..calm()
    };
    Harness::with(config, setup)
}

#[test]
fn inspection_returns_the_repositorys_contexts_in_ci_order() {
    let mut without = setup();
    without.checks.contexts = Box::new([]);
    let without = Harness::with(calm(), without);
    let with = sequence();
    for (h, expected) in [(&with, &[b"lint".as_slice(), b"unit", b"e2e"][..]), (&without, &[][..])] {
        let before = h.domain.image().unwrap();
        assert_eq!(h.domain.check_contexts(REPOSITORY), Some(names(expected).as_ref()));
        assert_eq!(h.domain.image().unwrap(), before);
    }
}

fn laid() -> (Harness, u64) {
    let mut h = sequence();
    reading(&mut h, NOW);
    let head = commit(&mut h, Some(FIRST), None, CUE_TREE);
    branch(&mut h, FEATURE, head);
    item(&mut h, pull(1, head, None)).unwrap();
    (h, head)
}

fn played() -> (Harness, u64) {
    let mut h = sequence();
    reading(&mut h, START);
    let head =
        crate::commit_tree(&mut h.domain, &h.env.limits, Some(FIRST), None, files(CUE_TREE), b"whole tree").unwrap();
    h.push(ENGINE, FEATURE, head).unwrap();
    assert_eq!(h.open(FEATURE), Ok(Answer::Created(1)));
    (h, head)
}

fn ended(verdict: Check, ago: u64) -> Job {
    Job::Ended { verdict, ago: Duration::from_secs(ago) }
}

fn running(left: u64) -> Job {
    Job::Running { left: Duration::from_secs(left) }
}

fn checks(h: &mut Harness, commit: u64, jobs: &[Job]) -> Result<(), Error> {
    let ago = Duration::from_nanos(h.env.now.as_nanos().saturating_sub(at(START).as_nanos()));
    let head = Head { commit, by: ENGINE, ago, jobs: jobs.into() };
    lay::checks(&mut h.domain, &h.env, REPOSITORY, head)
}

fn run(h: &Harness, head: u64) -> Run {
    let Answer::Runs(runs) =
        h.inspect(&Read::Runs { workflow: None, commit: Some(head), number: None, page: 1, limit: 2 }).unwrap()
    else {
        panic!("runs")
    };
    let [run] = runs.as_ref() else { panic!("one run for this head") };
    run.clone()
}

fn jobs(h: &Harness, run: u64) -> Box<[crate::api::Job]> {
    let Answer::Jobs(jobs) = h.inspect(&Read::Jobs { run }).unwrap() else { panic!("jobs") };
    jobs
}

fn job_hooks(h: &mut Harness) -> List<Ended> {
    let mut ended = List::with_capacity(2);
    while let Some(hook) = h.hooks.pop() {
        let Request::Hook { queue, repository, change, number, branch, commit, by, body, ended: verdict, head_moved } =
            hook
        else {
            panic!("a job hook")
        };
        let verdict = verdict.expect("a job verdict");
        assert_eq!((&*repository, change, commit, by), (REPOSITORY, Change::Job, None, Some(CI)));
        assert!(!head_moved && queue.is_none() && number.is_none() && branch.is_none() && body.is_none());
        ended.push(verdict).expect("two verdicts after lint");
    }
    ended
}

#[test]
fn laid_running_sequence_continues_as_the_played_sequence() {
    let (mut h, head) = laid();
    let tally = h.domain.tally();
    checks(&mut h, head, &[ended(Check::Passed, 0), running(20), Job::Blocked]).unwrap();
    assert!(h.observations().is_empty());
    assert_eq!(h.domain.deliveries(), 0);
    assert_eq!(h.domain.tally(), tally);
    assert_eq!(h.domain.next_deadline(), Some(at(UNIT_END)));

    let (mut played, pushed) = played();
    assert_eq!(pushed, head);
    played.until(at(NOW));
    let started = run(&h, head);
    let played_run = run(&played, head);
    assert_eq!(
        (started.state, started.event, started.created, started.user),
        (RunState::Running, RunEvent::PullRequest, at(START), ENGINE)
    );
    // The live push starts run 1; the declared cue rebinds it at the live PR open.
    // Thus live run 2 has jobs 4..=6, while the laid run 1 has jobs 1..=3.
    assert_eq!((started.id, started.number, played_run.id, played_run.number), (1, 1, 2, 2));
    let laid_jobs = jobs(&h, started.id);
    let played_jobs = jobs(&played, played_run.id);
    assert_eq!([laid_jobs[0].id, laid_jobs[1].id, laid_jobs[2].id], [1, 2, 3]);
    assert_eq!([played_jobs[0].id, played_jobs[1].id, played_jobs[2].id], [4, 5, 6]);
    assert_eq!(laid_jobs[0].conclusion, Some(Conclusion::Success));
    assert_eq!(laid_jobs[1].steps[1].status, StepStatus::Running);
    assert_eq!((laid_jobs[2].wait, &*laid_jobs[2].needs), (Some(JobWait::Needs), names(&[b"unit"]).as_ref()));
    assert!(laid_jobs[2].steps.is_empty());
    let Answer::Statuses(statuses) = h.inspect(&Read::Statuses { commit: head }).unwrap() else { panic!("statuses") };
    let Answer::Checks(checks) = h.inspect(&Read::Checks { commit: head }).unwrap() else { panic!("checks") };
    assert_eq!(statuses.len(), 3);
    assert_eq!(checks.len(), statuses.len());
    let expected = [
        (b"e2e".as_slice(), Check::Pending, START, Some(JobRef { run: 1, job: 3, attempt: 1 })),
        (b"lint", Check::Passed, NOW, None),
        (b"unit", Check::Pending, START, Some(JobRef { run: 1, job: 2, attempt: 1 })),
    ];
    for ((status, check), (name, state, stamp, job)) in statuses.iter().zip(&checks).zip(expected) {
        assert_eq!((status.context.as_ref(), status.state, status.at, status.author), (name, state, at(stamp), CI));
        assert_eq!(&check.status, status);
        assert_eq!(check.job, job);
    }

    for forge in [&mut h, &mut played] {
        forge.until(at(UNIT_END - 1));
        assert_eq!(jobs(forge, run(forge, head).id)[1].conclusion, None);
        drop(forge.observations());
        drop(forge.heard());
        forge.until(at(UNIT_END));
        let jobs = jobs(forge, run(forge, head).id);
        assert_eq!(jobs[1].conclusion, Some(Conclusion::Success));
        assert_eq!(jobs[2].wait, None);
        assert_eq!(jobs[2].steps[1].status, StepStatus::Running);
        forge.until(at(E2E_END - 1));
        assert_eq!(run(forge, head).state, RunState::Running);
        forge.until(at(E2E_END));
        assert_eq!(run(forge, head).conclusion, Some(Conclusion::Failure));
        forge.settle();
    }
    assert_eq!(h.observations().as_slice(), played.observations().as_slice());
    for (forge, jobs) in [(&mut h, laid_jobs), (&mut played, played_jobs)] {
        let hooks = job_hooks(forge);
        assert_eq!(hooks.len(), 2);
        for (hook, (job, state)) in hooks.iter().zip([(&jobs[1], Check::Passed), (&jobs[2], Check::Failed)]) {
            assert_eq!(
                *hook,
                Ended {
                    job: JobRef { run: job.run, job: job.id, attempt: job.attempt },
                    commit: head,
                    state,
                    suite_completed: state == Check::Failed
                }
            );
        }
    }
}

#[test]
fn laid_ended_job_reads_the_same_steps_and_log_as_the_played_job() {
    let (mut h, head) = laid();
    let (mut played, pushed) = played();
    assert_eq!(head, pushed);
    played.settle();
    reading(&mut h, E2E_END);
    checks(&mut h, head, &[ended(Check::Passed, 27), ended(Check::Passed, 7), ended(Check::Failed, 0)]).unwrap();
    let a = jobs(&h, run(&h, head).id);
    let b = jobs(&played, run(&played, head).id);
    assert_eq!(a[2].conclusion, Some(Conclusion::Failure));
    assert_eq!(a[2].steps, b[2].steps);
    assert_eq!(a[2].steps[1].status, StepStatus::Failure);
    let log = |job| Read::Log { job, attempt: 1, step: None };
    assert_eq!(h.inspect(&log(a[2].id)).unwrap(), played.inspect(&log(b[2].id)).unwrap());
}

#[test]
fn refused_checks_leave_the_whole_forge_unchanged() {
    let (mut h, head) = laid();
    let done = ended(Check::Passed, 0);
    let before = h.domain.image().unwrap();
    reading(&mut h, NOW + 100);
    let cases: [(&str, &[Job]); 5] = [
        ("too few", core::slice::from_ref(&done)),
        ("blocked without running", &[done.clone(), done.clone(), Job::Blocked]),
        ("ended after running", &[running(20), done.clone(), Job::Blocked]),
        ("two running", &[done.clone(), running(20), running(10)]),
        ("pending verdict", &[ended(Check::Pending, 0), running(20), Job::Blocked]),
    ];
    for (why, jobs) in cases {
        assert_eq!(checks(&mut h, head, jobs), Err(Error::Refused), "{why}");
        assert_eq!(h.domain.image().unwrap(), before, "{why} left no new facts or counters");
    }
    checks(&mut h, head, &[done.clone(), running(20), Job::Blocked]).unwrap();
    let before = h.domain.image().unwrap();
    assert_eq!(checks(&mut h, head, &[done.clone(), done.clone(), done]), Err(Error::Exists));
    assert_eq!(h.domain.image().unwrap(), before);

    let mut parallel = Harness::new(calm());
    let before = parallel.domain.image().unwrap();
    reading(&mut parallel, NOW);
    assert_eq!(checks(&mut parallel, FIRST, &[Job::Blocked]), Err(Error::Refused));
    assert_eq!(parallel.domain.image().unwrap(), before);
}

#[test]
fn laying_does_not_spend_the_draws_of_the_next_live_call() {
    let config = Config { latency_min: Duration::from_secs(1), latency_max: Duration::from_secs(60), ..calm() };
    let mut plain = Harness::new(config.clone());
    let mut h = Harness::new(config);
    reading(&mut h, NOW);
    reading(&mut plain, NOW);
    let head = commit(&mut h, Some(FIRST), None, CUE_TREE);
    branch(&mut h, FEATURE, head);
    item(&mut h, pull(1, head, None)).unwrap();
    comment(&mut h, 1, 200, b"earlier");
    checks(&mut h, head, &[running(90)]).unwrap();
    let op = read(Read::Branch { branch: copy_of(MAIN) });
    assert_eq!(h.call(PERSON, op.clone()), Ok(Answer::Commit(FIRST)));
    assert_eq!(plain.call(PERSON, op), Ok(Answer::Commit(FIRST)));
    assert_eq!(h.env.now, plain.env.now, "the next live call gets the same drawn delay");
    assert!(h.env.now > at(NOW));
    assert_eq!(h.domain.rng.state(), plain.domain.rng.state());
}

#[test]
fn a_laid_forges_image_round_trips_its_ordinary_reads() {
    let (mut h, head) = laid();
    item(&mut h, issue(12)).unwrap();
    comment(&mut h, 1, 100, b"later");
    checks(&mut h, head, &[ended(Check::Skipped, 0), running(20), Job::Blocked]).unwrap();
    let run = run(&h, head).id;
    let lint = jobs(&h, run)[0].id;
    let restored = image::restored(&h);
    assert!(h.domain.branches(REPOSITORY).iter().eq(restored.domain.branches(REPOSITORY).iter()));
    for read in [
        Read::Item { number: 1, after: 0, since: None },
        Read::Item { number: 12, after: 0, since: None },
        Read::Pull { number: 1 },
        Read::Comments { number: 1, since: None },
        Read::Statuses { commit: head },
        Read::Checks { commit: head },
        Read::Runs { workflow: None, commit: Some(head), number: None, page: 1, limit: 2 },
        Read::Jobs { run },
        Read::Log { job: lint, attempt: 1, step: None },
    ] {
        assert_eq!(restored.inspect(&read).unwrap(), h.inspect(&read).unwrap(), "{read:?}");
    }
}
