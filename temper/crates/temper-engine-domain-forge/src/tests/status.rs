//! Project landings, sittings and briefs.
use super::*;
use crate::tests::project_released;
use jig_domain_contract as contract;
use jig_domain_people::ApplicationScope;
use skein_forge::api::Repository;

const PARTY: u64 = 7;
const OTHER_PARTY: u64 = 8;
const REQUEST: Token = Token::new(90);
const ANSWER: Token = Token::new(91);
// Four bindings times two projects, shared LIMITS.
const LOOKS: u32 = 8;
const BEFORE: Wall = Wall::from_nanos(10_000_000_000_000);

fn facts(project: u32, landed: u64) -> ProjectFacts {
    ProjectFacts { project, landed, last_landed: BEFORE, main: landed, last_main: BEFORE, recent_main: Box::default() }
}
fn person(party: u64, project: u32) -> PersonBrief {
    PersonBrief { party, project, brief: None, running: None, unpaid: None }
}
fn look_row(party: u64, project: u32) -> Looked {
    Looked {
        party,
        project,
        previous: Some(Wall::EPOCH),
        latest: BEFORE,
        seen: 1,
        next_seen: 2,
        seen_main: 0,
        next_seen_main: 1,
        read: None,
        read_main: 0,
        brief_deferred: Some(false),
    }
}
fn restore(d: &mut Domain, env: &Env<Limits>, row: Stored) {
    d.restore_begin(Wall::EPOCH);
    super::restore(d, env, row, &mut Queue::uncapped());
}
fn restored() -> Domain {
    let mut d = status_domain();
    restore(&mut d, &env(), Stored::ProjectFacts(facts(PROJECT, 3)));
    restore(&mut d, &env(), Stored::Looked(look_row(PARTY, PROJECT)));
    restore(&mut d, &env(), Stored::PersonBrief(person(PARTY, PROJECT)));
    d
}
fn look(d: &mut Domain, party: u64, now: Wall) -> Queue<Request> {
    look_with(d, party, now, LookAct::Look)
}
fn look_with(d: &mut Domain, party: u64, now: Wall, act: LookAct) -> Queue<Request> {
    let mut env = env();
    env.wall = now;
    let mut out = Queue::uncapped();
    step(d, &env, Event::Looked { request: REQUEST, token: ANSWER, party, project: PROJECT, act }, &mut out);
    out
}
fn view(d: &Domain, party: u64) -> StatusView {
    view_at(d, party, env().wall)
}
fn view_at(d: &Domain, party: u64, now: Wall) -> StatusView {
    let Document::Status(view) =
        d.document(status_subject(PROJECT), ApplicationScope::Project(PROJECT), party, now, &LIMITS).unwrap()
    else {
        panic!("status document")
    };
    view
}
fn set_status_agent(d: &mut Domain, revision: u64, on: bool) {
    use crate::settings::{Asked, Edit, SizedValue, StatusAgent, Value};
    d.keep_settings(
        &env(),
        revision,
        None,
        &[Asked {
            kind: 23,
            scope: PROJECT,
            number: 1,
            edit: Edit::Set(SizedValue { size: 1, value: Value::StatusAgent(StatusAgent { on }) }),
        }],
        &mut Queue::uncapped(),
    );
}

fn status_domain() -> Domain {
    let mut d = configured_domain(&[]);
    set_status_agent(&mut d, 2, true);
    d
}

#[test]
fn status_shows_the_projects_current_status_agent_switch() {
    let mut forge = configured_domain(&[]);
    assert!(!view(&forge, PARTY).status_agent);
    for (revision, on) in [(2, true), (3, false)] {
        set_status_agent(&mut forge, revision, on);
        assert_eq!(view(&forge, PARTY).status_agent, on);
    }
}

fn rows(mut out: Queue<Request>) -> Box<[Request]> {
    let mut rows = List::with_capacity(out.len());
    for _ in 0..out.len() {
        rows.push(out.pop().unwrap()).unwrap();
    }
    rows.into_boxed()
}
fn outputs(d: &mut Domain, event: Event) -> Box<[Request]> {
    outputs_at(d, env().wall, event)
}
fn outputs_at(d: &mut Domain, now: Wall, event: Event) -> Box<[Request]> {
    let mut env = env();
    env.wall = now;
    let mut out = Queue::uncapped();
    step(d, &env, event, &mut out);
    rows(out)
}
fn marked() -> Request {
    Request::Marked { tasks: Box::new([status_subject(PROJECT)]) }
}
fn after(seconds: u64) -> Wall {
    Wall::from_nanos(BEFORE.as_nanos().checked_add(Duration::from_secs(seconds).as_nanos()).unwrap())
}
fn observe_pull(d: &mut Domain) {
    let pull = skein_forge::api::Pull {
        number: PULL,
        state: skein_forge::api::State::Closed,
        merged: Some(FIRST),
        head: Box::from(b"temper/51".as_slice()),
        commit: HEAD,
        base_commit: Some(FIRST),
        merge_base: None,
        base: Box::from(b"main".as_slice()),
        mergeable: true,
        reviewers: Box::new([]),
        ci: skein_forge::api::Ci::Passed,
        queued: None,
        dequeued: None,
        size: None,
    };
    let pending = PendingStep {
        progress: List::uncapped(),
        failed: change_ci::Failed::new(Box::new([])),
        stall: None,
        execution: None,
        pull_ci: false,
        task: CHANGE,
        entry: OPEN,
        follow_tree: List::with_capacity(LIMITS.key_entries),
        stage: StepStage::Branch,
        heard: heard(false),
        gates: Box::new([]),
        queue_repair_active: false,
        kept: false,
        merge_job: false,
        pending: Box::new([]),
        branch: Some(HEAD),
        source_tip: None,
        final_repair: None,
        adopts_drift: false,
        branch_fresh: false,
        drift: None,
        behind: None,
        base_tip: Some(FIRST),
        base_read: Some(FIRST),
        review_base: None,
        close_landing: None,
        land: None,
        land_upstream: None,
        pull: Some(pull),
        ci: change::Status::Passed,
        base_ci: change::Status::Passed,
        contains_base: change::Status::Passed,
        contains_head: change::Status::Unknown,
        contains_catch_up: change::Status::Passed,
        reviews: Box::new([]),
        reviews_complete: true,
        walked: None,
        temper_dir: temper_dir::Check::new(),
        woken: false,
        released_gather: false,
        retry_at: None,
        read: None,
    };
    decide_step(d, &env(), pending, Budgets::On, &mut Queue::uncapped());
}

#[test]
fn a_landing_counts_once_and_at_either_site() {
    for observe in [false, true] {
        let mut d = configured_domain(&[]);
        add_change(&mut d, CHANGE, b"main");
        if observe {
            observe_pull(&mut d);
        } else {
            merged(&mut d, CHANGE, FIRST);
        }
        let mut repeated = Queue::uncapped();
        landing_log::landed(&mut d, env().wall, FIRST, CHANGE, Box::new([]), &mut repeated);
        assert!(repeated.is_empty());
        assert_eq!(
            d.project_facts.get(&PROJECT),
            Some(&ProjectFacts {
                project: PROJECT,
                landed: 1,
                last_landed: env().wall,
                main: 1,
                last_main: env().wall,
                recent_main: Box::new([env().wall]),
            })
        );
        add_change(&mut d, SECOND, b"main");
        merged(&mut d, SECOND, FIRST);
        let shown = view(&d, PARTY);
        assert_eq!((shown.landed, shown.main), (2, 2));
    }
}
#[test]
fn a_goal_branch_landing_counts() {
    let mut d = configured_domain(&[]);
    let out = log_change(&mut d, 10, b"main", None, REPO, BEFORE);
    assert!(contains(&out, &marked()));
    let shown = view(&d, PARTY);
    assert_eq!((shown.landed, shown.main, shown.last_main), (1, 1, Some(BEFORE)));

    log_change(&mut d, 11, b"temper/goal/5", Some(5), REPO, after(1));
    let shown = view(&d, PARTY);
    assert_eq!((shown.landed, shown.main, shown.last_main), (2, 1, Some(BEFORE)));
    assert_eq!(shown.last_landed, Some(after(1)));
    assert_eq!(shown.recent_main.as_ref(), [BEFORE]);

    log_change(&mut d, 12, b"main", Some(5), REPO, after(2));
    let shown = view(&d, PARTY);
    assert_eq!((shown.landed, shown.main, shown.last_main), (3, 2, Some(after(2))));
}

fn log_change(
    d: &mut Domain,
    task: u8,
    branch: &[u8],
    goal: Option<u64>,
    repository: Repository,
    now: Wall,
) -> Queue<Request> {
    add_change(d, u64::from(task), branch);
    let row = d.changes.get_mut(&u64::from(task)).unwrap();
    row.goal = goal;
    row.repository = repository;
    let mut out = Queue::uncapped();
    landing_log::landed(d, now, [task; 32], u64::from(task), Box::new([]), &mut out);
    out
}

#[test]
fn a_goal_counts_once_while_its_main_landings_are_retained() {
    let mut d = configured_domain(&[]);
    d.landing.limits.landings_kept = 1;
    log_change(&mut d, 12, b"main", Some(7), REPO, BEFORE);
    log_change(&mut d, 13, b"main", Some(7), REPO, after(1));
    let shown = view(&d, PARTY);
    assert_eq!((shown.landed, shown.main, shown.last_main), (2, 1, Some(BEFORE)));
    assert_eq!(shown.recent_main.as_ref(), [BEFORE]);
    assert_eq!(d.landing_log(REPO).unwrap().landings[0].commit, [13; 32]);

    log_change(&mut d, 14, b"main", None, REPO, after(2));
    assert_eq!(view(&d, PARTY).main, 2);
    assert_eq!(d.landing_log(REPO).unwrap().landings[0].commit, [14; 32]);
    log_change(&mut d, 15, b"main", Some(7), REPO, after(3));
    let shown = view(&d, PARTY);
    assert_eq!((shown.landed, shown.main, shown.last_main), (4, 3, Some(after(3))));
}
fn land_with_recent_walls(walls: Box<[Wall]>, now: Wall, expected: &[Wall]) {
    let mut d = configured_domain(&[]);
    let count = u64::try_from(walls.len()).unwrap();
    let last = *walls.last().unwrap();
    restore(
        &mut d,
        &env(),
        Stored::ProjectFacts(ProjectFacts { recent_main: walls, last_main: last, ..facts(PROJECT, count) }),
    );
    let out = log_change(&mut d, CHANGE.try_into().unwrap(), b"main", None, REPO, now);
    let row = d.project_facts.get(&PROJECT).unwrap();
    assert_eq!(row.recent_main.as_ref(), expected);
    assert!(contains(
        &out,
        &Request::Save { record: Stored::ProjectFacts(row.clone()), release: None, read_afresh: None }
    ));
}

#[test]
fn a_main_landing_drops_walls_at_the_age_limit() {
    let now = Wall::from_nanos(RECENT_SPAN.as_nanos() + 1);
    let just_inside = Wall::from_nanos(2);
    land_with_recent_walls(Box::new([Wall::EPOCH, Wall::from_nanos(1), just_inside]), now, &[just_inside, now]);
}

#[test]
fn a_main_landing_evicts_the_oldest_at_capacity() {
    let cap = u32::try_from(RECENT_MAIN).unwrap();
    let mut walls = List::with_capacity(cap);
    let mut expected = List::with_capacity(cap);
    for seconds in 0..u64::from(cap) {
        walls.push(after(seconds)).unwrap();
        expected.push(after(seconds + 1)).unwrap();
    }
    land_with_recent_walls(walls.into_boxed(), after(u64::from(cap)), expected.as_slice());
}

#[test]
fn a_first_look_has_no_previous_and_nothing_new() {
    let mut d = status_domain();
    restore(&mut d, &env(), Stored::ProjectFacts(ProjectFacts { main: 2, ..facts(PROJECT, 3) }));
    let now = BEFORE;
    let out = look(&mut d, PARTY, now);
    let row = Looked {
        party: PARTY,
        project: PROJECT,
        previous: None,
        latest: now,
        seen: 3,
        next_seen: 3,
        seen_main: 2,
        next_seen_main: 2,
        read: None,
        read_main: 0,
        brief_deferred: Some(false),
    };
    assert_eq!(
        rows(out).as_ref(),
        [
            Request::Save { record: Stored::Looked(row.clone()), release: None, read_afresh: None },
            marked(),
            Request::ApplicationDone { request: REQUEST, token: ANSWER },
        ]
    );
    assert_eq!(d.looked.get(&(PARTY, PROJECT)), Some(&row));
    assert_eq!(d.application_answer(ANSWER), Some(Answered::Looked(LookedAnswer::Looked)));
    let shown = view(&d, PARTY);
    assert_eq!((shown.previous, shown.landed.checked_sub(shown.seen)), (None, Some(0)));
    assert_eq!(shown.main.checked_sub(shown.seen_main), Some(0));
}
#[test]
fn a_look_within_a_sitting_moves_latest_alone() {
    for act in [LookAct::Look, LookAct::Refresh] {
        let mut d = restored();
        let now = after(1799);
        assert!(asks_run(look_with(&mut d, PARTY, now, act)).is_none());
        assert_eq!(
            d.looked.get(&(PARTY, PROJECT)),
            Some(&Looked { latest: now, next_seen: 3, next_seen_main: 3, ..look_row(PARTY, PROJECT) })
        );
    }
}
#[test]
fn a_look_at_thirty_minutes_starts_a_sitting() {
    for act in [LookAct::Look, LookAct::Refresh] {
        let mut d = restored();
        let now = after(1800);
        assert!(asks_run(look_with(&mut d, PARTY, now, act)).is_some());
        assert_eq!(
            d.looked.get(&(PARTY, PROJECT)),
            Some(&Looked {
                previous: Some(BEFORE),
                latest: now,
                seen: 2,
                next_seen: 3,
                seen_main: 1,
                next_seen_main: 3,
                ..look_row(PARTY, PROJECT)
            })
        );
    }
}

#[test]
fn a_look_writes_only_the_looking_partys_sitting() {
    fn kept(d: &Domain, party: u64) -> Looked {
        d.looked.get(&(party, PROJECT)).expect("a kept look").clone()
    }
    let mut d = restored();
    restore(&mut d, &env(), Stored::Looked(look_row(OTHER_PARTY, PROJECT)));
    let (own_row, other_row) = (kept(&d, PARTY), kept(&d, OTHER_PARTY));
    let other_view = view(&d, OTHER_PARTY);
    look(&mut d, PARTY, after(1800));
    assert_ne!(kept(&d, PARTY), own_row, "their look began a sitting");
    assert_eq!(kept(&d, OTHER_PARTY), other_row, "their look left the other party's row");
    assert_eq!(view(&d, OTHER_PARTY), other_view, "and the other party's document");
    let own_row = kept(&d, PARTY);
    let own_view = view(&d, PARTY);
    look(&mut d, OTHER_PARTY, after(1900));
    assert_ne!(kept(&d, OTHER_PARTY), other_row, "the other party's look moved their row");
    assert_eq!(kept(&d, PARTY), own_row, "their look left the first party's row");
    assert_eq!(view(&d, PARTY), own_view, "and the first party's document");
}

#[test]
fn a_read_marks_the_counts_after_recording_the_look() {
    for (seconds, previous, seen, seen_main) in [(1799, Wall::EPOCH, 1, 0), (1800, BEFORE, 2, 1)] {
        let mut d = restored();
        let now = after(seconds);
        d.project_facts.get_mut(&PROJECT).unwrap().main = 2;
        let out = look_with(&mut d, PARTY, now, LookAct::Read);
        let expected = Looked {
            previous: Some(previous),
            latest: now,
            seen,
            next_seen: 3,
            seen_main,
            next_seen_main: 2,
            read: Some(now),
            read_main: 2,
            ..look_row(PARTY, PROJECT)
        };
        assert_saved_look(&d, &out, &expected);
    }
}

fn assert_saved_look(d: &Domain, out: &Queue<Request>, expected: &Looked) {
    assert_eq!(d.looked.get(&(PARTY, PROJECT)), Some(expected));
    assert!(contains(
        out,
        &Request::Save { record: Stored::Looked(expected.clone()), release: None, read_afresh: None }
    ));
    assert!(contains(out, &marked()));
    assert_eq!(d.application_answer(ANSWER), Some(Answered::Looked(LookedAnswer::Looked)));
}
#[test]
fn a_change_landed_between_sittings_reads_as_new() {
    let mut d = restored();
    look(&mut d, PARTY, after(1800));
    let shown = view(&d, PARTY);
    assert_eq!(shown.landed.checked_sub(shown.seen), Some(1));
    assert_eq!(shown.main.checked_sub(shown.seen_main), Some(2));
}
#[test]
fn status_reads_the_sitting_read_mark_run_and_recent_landings_as_of_its_wall() {
    const UNSEEN_PARTY: u64 = 9;
    let mut d = status_domain();
    let last = Wall::from_nanos(RECENT_SPAN.as_nanos());
    let now = Wall::from_nanos(last.as_nanos() + 1);
    let latest = Wall::from_nanos(now.as_nanos() - LIMITS.sitting.as_nanos());
    let read = Some(Wall::from_nanos(latest.as_nanos() - 1));
    let recent = Wall::from_nanos(2);
    restore(
        &mut d,
        &env(),
        Stored::ProjectFacts(ProjectFacts {
            recent_main: Box::new([Wall::EPOCH, Wall::from_nanos(1), recent, last]),
            ..facts(PROJECT, 4)
        }),
    );
    restore(&mut d, &env(), Stored::Looked(Looked { latest, read, read_main: 2, ..look_row(PARTY, PROJECT) }));
    restore(&mut d, &env(), Stored::PersonBrief(person(PARTY, PROJECT)));
    restore(&mut d, &env(), Stored::PersonBrief(person(OTHER_PARTY, PROJECT)));
    let since = Wall::from_nanos(now.as_nanos() - Duration::from_secs(3600).as_nanos() + 1);
    running(&mut d, TIER_TASK, since);

    let before = view_at(&d, PARTY, last);
    assert_eq!((before.previous, before.seen, before.seen_main), (Some(Wall::EPOCH), 1, 0));
    let view = view_at(&d, PARTY, now);
    assert_eq!((view.previous, view.seen, view.seen_main), (Some(latest), 2, 1));
    assert_eq!((view.read, view.read_main), (read, 2));
    assert_eq!((view.writing, view.writing_since), (true, Some(since)));
    assert_eq!(view.recent_main.as_ref(), [recent, last]);
    let expired = view_at(&d, PARTY, Wall::from_nanos(now.as_nanos() + 1));
    assert_eq!((expired.writing, expired.writing_since), (false, None));
    for party in [OTHER_PARTY, UNSEEN_PARTY] {
        let other = view_at(&d, party, now);
        assert_eq!((other.read, other.read_main, other.writing, other.writing_since), (None, 0, false, None));
        assert_eq!(other.recent_main, view.recent_main);
    }
    assert_eq!(
        (d.looked.get(&(PARTY, PROJECT)).unwrap().previous, d.project_facts.get(&PROJECT).unwrap().recent_main.len()),
        (Some(Wall::EPOCH), 4)
    );
}

#[test]
fn a_clock_behind_stays_in_the_sitting() {
    let mut d = restored();
    let now = Wall::EPOCH;
    look(&mut d, PARTY, now);
    assert_eq!(
        d.looked.get(&(PARTY, PROJECT)),
        Some(&Looked { latest: now, next_seen: 3, next_seen_main: 3, ..look_row(PARTY, PROJECT) })
    );
}
#[test]
fn past_the_bound_a_look_is_too_large_and_writes_nothing() {
    let mut d = domain();
    for project in 0..LOOKS {
        restore(&mut d, &env(), Stored::Looked(look_row(OTHER_PARTY, project)));
    }
    let out = look(&mut d, PARTY, BEFORE);
    assert_eq!(rows(out).as_ref(), [Request::ApplicationDone { request: REQUEST, token: ANSWER }]);
    assert_eq!(d.application_answer(ANSWER), Some(Answered::Looked(LookedAnswer::TooLarge)));
    // Updating a held row at the bound remains admitted.
    look(&mut d, OTHER_PARTY, after(1799));
    assert_eq!(d.looked.get(&(OTHER_PARTY, PROJECT)).unwrap().latest, after(1799));
}
#[test]
fn the_document_is_the_asking_partys_own() {
    let mut d = restored();
    let brief = Brief {
        points: Box::new([Box::from(b"Landed".as_slice())]),
        tones: Box::new([PointTone::None]),
        purposes: Box::default(),
        at: BEFORE,
        landed: 3,
        findings: None,
        main: 2,
    };
    let running = StatusRunning { task: Some(TIER_TASK), landed: 3, since: BEFORE, findings: None, main: 3 };
    let row = PersonBrief { brief: Some(brief.clone()), running: Some(running), ..person(PARTY, PROJECT) };
    restore(&mut d, &env(), Stored::PersonBrief(row.clone()));
    assert_eq!(d.person_briefs.get(&(PARTY, PROJECT)), Some(&row));
    assert_eq!((view(&d, PARTY).previous, view(&d, PARTY).seen), (Some(Wall::EPOCH), 1));
    assert_eq!((view(&d, OTHER_PARTY).previous, view(&d, OTHER_PARTY).seen), (None, 3));
    let ours = view(&d, PARTY);
    assert_eq!((ours.main, ours.last_main, ours.seen_main), (3, Some(BEFORE), 0));
    assert_eq!(ours.main.checked_sub(ours.seen_main), Some(3), "an old look starts from the upgrade");
    assert_eq!(view(&d, OTHER_PARTY).seen_main, 3);
    assert_eq!(ours.brief, Some(brief));
    for scope in [ApplicationScope::Own, ApplicationScope::Deployment, ApplicationScope::Project(PROJECT + 1)] {
        assert_eq!(d.document(status_subject(PROJECT), scope, PARTY, env().wall, &LIMITS), None);
    }
}
fn queued(task: u64, base: &[u8]) -> ChangeRow {
    let mut row = opening_row();
    row.task = task;
    row.change.task = task;
    row.base = base.into();
    row.pending = None;
    row.pull = Some(1);
    row.change.last_head = Some(HEAD);
    row.change.state = change::State::Queued { head: HEAD, ready_since: BEFORE };
    row.change.ready_since = Some(BEFORE);
    row
}

fn restart(d: &mut Domain, env: &Env<Limits>) {
    super::restored(d, env, skein_forge_client::RecoveryClock::Monotonic, &mut Queue::uncapped());
}

fn counts(d: &Domain, project: u32, limits: &Limits) -> (u32, u32) {
    let scope = ApplicationScope::Project(project);
    let Document::Changes(changes) = d.document(changes_subject(project), scope, PARTY, env().wall, limits).unwrap()
    else {
        panic!("changes")
    };
    let Document::Status(status) = d.document(status_subject(project), scope, PARTY, env().wall, limits).unwrap()
    else {
        panic!("status")
    };
    let mut listed = 0_u32;
    for queue in &changes.queues {
        listed = listed.checked_add(u32::try_from(queue.changes.len()).unwrap()).unwrap();
    }
    let total = listed.checked_add(changes.more).unwrap();
    assert_eq!(status.queued, total, "the project's status counts its uncut queues");
    (listed, changes.more)
}

fn marks(out: &[Request], project: u32, status: bool) {
    let mut changes_marked = false;
    let mut status_marked = false;
    for request in out {
        if let Request::Marked { tasks } = request {
            changes_marked |= tasks.contains(&changes_subject(project));
            status_marked |= tasks.contains(&status_subject(project));
        }
    }
    assert!(changes_marked, "changes was marked for project {project}");
    assert_eq!(status_marked, status, "status mark for project {project}: {out:?}");
}

#[test]
fn queued_is_what_the_changes_document_counts() {
    let limits = Limits { changes_rows: 1, ..LIMITS };
    let environment = env().with(limits);
    let mut d = tests::domain_with_limits(&limits);
    restore(&mut d, &environment, Stored::Repository(adopted()));
    for task in [CHANGE, SECOND] {
        restore(&mut d, &environment, Stored::Change(Box::new(queued(task, b"main"))));
    }
    restart(&mut d, &environment);
    assert_eq!(counts(&d, PROJECT, &limits), (1, 1));
    assert_eq!(view(&d, PARTY).queued, 2);
}

#[test]
fn restored_queue_counts_include_both_ways_past_both_cuts_and_stay_in_their_project() {
    const BRANCHES: u64 = 33;
    const OTHERS: u64 = 2;
    let limits = Limits { changes: u32::try_from(BRANCHES + OTHERS).unwrap(), changes_rows: 32, ..LIMITS };
    let environment = env().with(limits);
    let mut d = tests::domain_with_limits(&limits);
    let mut other = adopted();
    other.project = PROJECT + 1;
    other.provider.repository = REPO.repository + 1;
    restore(&mut d, &environment, Stored::Repository(adopted()));
    restore(&mut d, &environment, Stored::Repository(other.clone()));
    for n in 0..BRANCHES {
        let mut row = queued(CHANGE.checked_add(n).unwrap(), format!("entry-{n:02}").as_bytes());
        if n % 2 == 1 {
            row.change.way = change::Way::Turn;
            row.change.state = change::State::Ready { head: HEAD, ready_since: BEFORE };
        }
        restore(&mut d, &environment, Stored::Change(Box::new(row)));
    }
    for n in 0..OTHERS {
        let mut row = queued((CHANGE + BRANCHES).checked_add(n).unwrap(), b"main");
        row.repository = other.provider;
        restore(&mut d, &environment, Stored::Change(Box::new(row)));
    }
    restart(&mut d, &environment);
    assert_eq!(counts(&d, PROJECT, &Limits { changes_rows: 35, ..limits }), (32, 1), "queue group cap");
    assert_eq!(counts(&d, PROJECT, &Limits { changes_rows: 3, ..limits }), (3, 30), "queue row cap");
    assert_eq!(counts(&d, PROJECT + 1, &limits), (2, 0));
    assert_eq!(counts(&d, PROJECT + 2, &limits), (0, 0));
}

#[test]
fn status_reads_the_kept_count_without_building_landing_history() {
    let mut d = configured_domain(&[]);
    outputs(&mut d, Event::Change { row: queued(CHANGE, b"main") });
    add_change(&mut d, SECOND, b"main");
    landing_log::landed(&mut d, env().wall, HEAD, SECOND, Box::new([]), &mut Queue::uncapped());
    assert_eq!(d.landing_log(REPO).unwrap().landings.len(), 1);
    let scope = ApplicationScope::Project(PROJECT);
    let Some(Document::Changes(changes)) = d.document(changes_subject(PROJECT), scope, PARTY, env().wall, &LIMITS)
    else {
        panic!("the fixture has a changes document at its admitted limits");
    };
    assert_eq!(changes.landed.len(), 1);
    // Keep the admitted queue and history, but give the changes builder no room for the queue.
    let limits = Limits { changes: 0, ..LIMITS };
    assert!(d.document(changes_subject(PROJECT), scope, PARTY, env().wall, &limits).is_none());
    let Some(Document::Status(status)) = d.document(status_subject(PROJECT), scope, PARTY, env().wall, &limits) else {
        panic!("status has no dependency on the changes document");
    };
    assert_eq!((status.queued, status.landed), (1, 1));
}

#[test]
fn status_marks_entry_and_departure_but_not_priority_moves() {
    let mut d = configured_domain(&[]);
    for (task, total) in [(CHANGE, 1), (SECOND, 2)] {
        let out = outputs(&mut d, Event::Change { row: queued(task, b"main") });
        marks(&out, PROJECT, true);
        assert_eq!(counts(&d, PROJECT, &LIMITS), (total, 0));
    }
    let mut out = Queue::uncapped();
    d.priority(&env(), SECOND, -1, &mut out);
    marks(&rows(out), PROJECT, false);
    assert_eq!(counts(&d, PROJECT, &LIMITS), (2, 0));
    let questions = d.change(SECOND).unwrap().questions.clone();
    let out = outputs(&mut d, Event::RelayRefused { task: SECOND, questions, words: b"held".as_slice().into() });
    marks(&out, PROJECT, true);
    assert_eq!(counts(&d, PROJECT, &LIMITS), (1, 0));
}

#[test]
fn a_queue_follows_its_repositories_adoption_and_removal() {
    let mut d = configured_domain(&[]);
    outputs(&mut d, Event::Change { row: queued(CHANGE, b"main") });
    let mut previous = adopted();
    previous.project = PROJECT + 1;
    let out = outputs(&mut d, Event::ForgetAdoption { repository: REPO, restore: Some(previous) });
    marks(&out, PROJECT, true);
    marks(&out, PROJECT + 1, true);
    assert_eq!(counts(&d, PROJECT, &LIMITS), (0, 0));
    assert_eq!(counts(&d, PROJECT + 1, &LIMITS), (1, 0));
    let out = outputs(&mut d, Event::ForgetAdoption { repository: REPO, restore: None });
    marks(&out, PROJECT + 1, true);
    assert_eq!(counts(&d, PROJECT + 1, &LIMITS), (0, 0));
}

#[test]
fn queue_counts_the_base_repair_and_owner_once_and_leaves_approval_short_changes_out() {
    let mut d = configured_domain(&[]);
    let mut rule = tests::standing::rule();
    rule.approvals = Box::new([settings::RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]);
    tests::standing::keep(&mut d, 0, 1, rule);
    let mut owner = queued(CHANGE, b"main");
    owner.change.state = change::State::Updating { from: HEAD, base: FIRST, ready_since: BEFORE };
    owner.change.owns_turn = true;
    outputs(&mut d, Event::Change { row: owner });
    let mut repair = queued(SECOND, b"main");
    repair.base_repair = true;
    outputs(&mut d, Event::Change { row: repair });
    let waiter = SECOND + 1;
    outputs(&mut d, Event::Change { row: queued(waiter, b"main") });
    let mut red_only = queued(SECOND + 2, b"release");
    red_only.base_repair = true;
    red_only.change.state = change::State::Checking { head: HEAD };
    outputs(&mut d, Event::Change { row: red_only });
    let facts = ReviewFacts {
        size: None,
        head: Some(HEAD),
        reviews_complete: true,
        reviewers: Box::new([]),
        unmapped: Box::new([]),
    };
    assert!(d.keep_review_facts(env().wall, waiter, facts));
    let out = outputs(&mut d, Event::ReviewsChanged { task: waiter });
    marks(&out, PROJECT, true);
    assert_eq!(counts(&d, PROJECT, &LIMITS), (2, 0));
    let queues = d.changes_view(PROJECT, env().wall, &LIMITS).unwrap().queues;
    let [main, release] = queues.as_ref() else { panic!("main and red-only queues") };
    assert_eq!(main.changes.first().unwrap().task, SECOND, "the repair is first and counted once");
    assert_eq!(main.changes.last().unwrap().task, CHANGE, "the owner is counted while updating");
    assert!(release.red && release.changes.is_empty());
    let out = outputs(&mut d, Event::ReviewRequested { task: CHANGE, head: HEAD });
    marks(&out, PROJECT, true);
    assert_eq!(counts(&d, PROJECT, &LIMITS), (1, 0), "the judgement gives up ownership");
}

#[test]
fn status_marks_turn_readiness_and_changes_to_approval_eligibility() {
    let mut d = configured_domain(&[]);
    assert!(d.project_landing(
        PROJECT,
        change::Way::Turn,
        Box::new([]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        d.after_landing(PROJECT).unwrap(),
    ));
    let mut row = queued(CHANGE, b"main");
    row.change.state = change::State::Ready { head: HEAD, ready_since: BEFORE };
    row.change.ready_since = None;
    let out = outputs(&mut d, Event::Change { row: row.clone() });
    marks(&out, PROJECT, true);
    assert_eq!(counts(&d, PROJECT, &LIMITS), (1, 0));

    let mut way = tests::standing::way::policy();
    way.landing.approvals = Box::new([tests::standing::way::owner()]);
    row.way_policy = Some(Box::new(way));
    row.task = SECOND;
    row.change.task = SECOND;
    let out = outputs(&mut d, Event::Change { row });
    marks(&out, PROJECT, false);
    assert_eq!(counts(&d, PROJECT, &LIMITS), (1, 0), "an unread approval cannot wait for a train");
    let mut facts = ReviewFacts {
        size: None,
        head: Some(HEAD),
        reviews_complete: true,
        reviewers: Box::new([Reviewer {
            head: HEAD,
            role: 0,
            at: env().wall,
            person: PARTY,
            verdict: skein_forge::api::Verdict::Approve,
        }]),
        unmapped: Box::new([]),
    };
    assert!(d.keep_review_facts(env().wall, SECOND, facts.clone()));
    let out = outputs(&mut d, Event::ReviewsChanged { task: SECOND });
    marks(&out, PROJECT, true);
    assert_eq!(counts(&d, PROJECT, &LIMITS), (2, 0));
    let history = d.change(SECOND).unwrap().history;
    facts.reviews_complete = false;
    assert!(d.keep_review_facts(env().wall, SECOND, facts));
    let out = outputs(&mut d, Event::ReviewsChanged { task: SECOND });
    marks(&out, PROJECT, true);
    assert_eq!(counts(&d, PROJECT, &LIMITS), (1, 0));
    assert_eq!(d.change(SECOND).unwrap().history, history, "review completeness alone changes the count");
}

#[test]
fn red_is_the_home_landing_branchs_alone() {
    let mut d = configured_domain(&[]);
    add_change(&mut d, CHANGE, b"goal");
    d.changes.get_mut(&CHANGE).unwrap().base_repair = true;
    assert!(!view(&d, PARTY).red);
    add_change(&mut d, SECOND, b"main");
    d.changes.get_mut(&SECOND).unwrap().base_repair = true;
    assert!(view(&d, PARTY).red);
    assert_eq!(view(&d, PARTY).branch.as_ref(), b"main");
}
#[test]
fn no_home_has_no_branch_and_no_red() {
    let mut d = configured_domain(&[]);
    d.repositories.get_mut(&REPO).unwrap().home = false;
    add_change(&mut d, CHANGE, b"main");
    d.changes.get_mut(&CHANGE).unwrap().base_repair = true;
    let shown = view(&d, PARTY);
    assert_eq!((shown.landed, shown.last_landed, shown.brief, shown.previous, shown.seen), (0, None, None, None, 0));
    assert_eq!((shown.main, shown.last_main, shown.seen_main), (0, None, 0));
    assert!(shown.branch.is_empty());
    assert!(!shown.red);
}
#[test]
fn erased_with_its_project() {
    let mut d = domain();
    for record in [
        Stored::ProjectFacts(facts(PROJECT, 3)),
        Stored::ProjectFacts(facts(PROJECT + 1, 4)),
        Stored::Looked(look_row(PARTY, PROJECT)),
        Stored::Looked(look_row(OTHER_PARTY, PROJECT)),
        Stored::Looked(look_row(PARTY, PROJECT + 1)),
        Stored::PersonBrief(person(PARTY, PROJECT)),
        Stored::PersonBrief(person(OTHER_PARTY, PROJECT)),
        Stored::PersonBrief(person(PARTY, PROJECT + 1)),
    ] {
        restore(&mut d, &env(), record);
    }
    let out = outputs(
        &mut d,
        Event::Ask(contract::Ask::Lifecycle(contract::lifecycle::Ask::ReleaseProject { project: PROJECT })),
    );
    assert_eq!(
        out.as_ref(),
        [
            marked(),
            Request::Erase { key: Key::ProjectFacts { project: PROJECT } },
            Request::Erase { key: Key::Looked { party: PARTY, project: PROJECT } },
            Request::Erase { key: Key::Looked { party: OTHER_PARTY, project: PROJECT } },
            Request::Erase { key: Key::PersonBrief { party: PARTY, project: PROJECT } },
            Request::Erase { key: Key::PersonBrief { party: OTHER_PARTY, project: PROJECT } },
            project_released(PROJECT),
        ]
    );
    assert_eq!(d.project_facts.len(), 1);
    assert_eq!(d.looked.len(), 1);
    assert_eq!(d.person_briefs.len(), 1);
    assert_eq!(
        outputs(
            &mut d,
            Event::Ask(contract::Ask::Lifecycle(contract::lifecycle::Ask::ReleaseProject { project: PROJECT }))
        )
        .as_ref(),
        [project_released(PROJECT)]
    );
}
fn facts_record(project: u32) -> Stored {
    Stored::ProjectFacts(facts(project, 3))
}
fn looked_record(project: u32) -> Stored {
    Stored::Looked(look_row(PARTY, project))
}
fn person_record(project: u32) -> Stored {
    Stored::PersonBrief(person(PARTY, project))
}
type RestoreCase = (RecordKind, u32, fn(u32) -> Stored);
#[test]
fn restored_rows_past_their_bound_are_refused() {
    let cases: [RestoreCase; 3] = [
        (RecordKind::ProjectFacts, LIMITS.judge_projects, facts_record),
        (RecordKind::Looked, LOOKS, looked_record),
        (RecordKind::PersonBrief, LOOKS, person_record),
    ];
    for (kind, bound, make) in cases {
        let mut d = domain();
        for project in 0..bound {
            let row = make(project);
            restore(&mut d, &env(), row);
        }
        assert_eq!(d.restore_fit_failure(), None);
        let row = make(bound);
        restore(&mut d, &env(), row);
        assert_eq!(
            d.restore_fit_failure(),
            Some(&RestoreFit {
                family: Some(kind),
                set: RestoreSet::Rows(kind),
                held: u64::from(bound),
                additional: 1,
                limit: u64::from(bound)
            })
        );
    }
}

#[test]
fn a_project_past_the_facts_bound_is_not_counted() {
    let mut d = configured_domain(&[]);
    for project in 0..LIMITS.judge_projects {
        restore(&mut d, &env(), Stored::ProjectFacts(facts(project, 3)));
    }
    let mut out = Queue::uncapped();
    status::landed(&mut d, BEFORE, REPO, true, &mut out);
    assert!(out.is_empty());
    assert_eq!(view(&d, PARTY).landed, 0);
    d.repositories.get_mut(&REPO).unwrap().project = 0;
    status::landed(&mut d, BEFORE, REPO, true, &mut out);
    assert_eq!(d.project_facts.get(&0).unwrap().landed, 4);
}

#[test]
fn a_repository_removed_counts_no_landing() {
    let mut d = configured_domain(&[]);
    d.repositories.remove(&REPO);
    let mut out = Queue::uncapped();
    status::landed(&mut d, BEFORE, REPO, true, &mut out);
    assert!(out.is_empty());
    assert!(d.project_facts.is_empty());
}

const HIGH_A: &[u8] = b"Open findings: 1\n- qa: 1 high\nHigh ones, newest first:\n- A (qa)\n";

fn finding(number: u32, kind: FindingKind, severity: Severity, title: &[u8], state: FindingState) -> Finding {
    Finding {
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
        escalation: None,
        holding: None,
        project: PROJECT,
        number,
        kind,
        severity,
        state,
        title: title.into(),
        body: Box::new([]),
        area: None,
        filer: Filer::Party(PARTY),
        at: BEFORE,
        why: None,
        hander: None,
        goal: None,
        reason: None,
        signature: None,
        seen: None,
        blame: None,
        repair: None,
        cleared: None,
    }
}
fn high_a() -> Finding {
    finding(1, FindingKind::Qa, Severity::High, b"A", FindingState::New)
}
fn run_findings(d: &mut Domain) -> Box<[u8]> {
    for request in rows(look(d, PARTY, after(7200))) {
        if let Request::StatusRun { findings, .. } = request {
            return findings;
        }
    }
    panic!("status run requested")
}

#[test]
fn open_findings_words_count_only_open_rows_of_the_project_and_mark_their_bytes() {
    let mut d = restored();
    for row in [
        high_a(),
        finding(2, FindingKind::Flake, Severity::Low, b"B", FindingState::Backlog),
        finding(3, FindingKind::Flake, Severity::Low, b"C", FindingState::New),
        finding(4, FindingKind::Red, Severity::Medium, b"D", FindingState::New),
        finding(5, FindingKind::Qa, Severity::High, b"E", FindingState::Routed),
        finding(6, FindingKind::Review, Severity::Low, b"F", FindingState::Dropped),
        Finding { project: PROJECT + 1, ..high_a() },
    ] {
        restore(&mut d, &env(), Stored::Finding(row));
    }
    let part = run_findings(&mut d);
    assert_eq!(
        part.as_ref(),
        b"Open findings: 4\n- qa: 1 high\n- flake: 2 low\n- red: 1 medium\nHigh ones, newest first:\n- A (qa)\n"
    );
    assert_eq!(
        d.person_briefs.get(&(PARTY, PROJECT)).unwrap().running.as_ref().unwrap().findings,
        Some(skein_lib::sha256::digest(&part))
    );

    let mut d = restored();
    for row in [Finding { project: PROJECT + 1, ..high_a() }, Finding { state: FindingState::Dropped, ..high_a() }] {
        restore(&mut d, &env(), Stored::Finding(row));
    }
    assert_eq!(run_findings(&mut d).as_ref(), b"Open findings: none\n");
    assert_eq!(d.person_briefs.get(&(PARTY, PROJECT)).unwrap().running.as_ref().unwrap().findings, None);
}

#[test]
fn blamed_red_findings_are_open_until_cleared_whatever_their_triage_state() {
    for state in [FindingState::New, FindingState::Backlog, FindingState::Routed, FindingState::Dropped] {
        for cleared in [false, true] {
            let mut d = restored();
            let row = Finding {
                kind: FindingKind::Red,
                state,
                blame: Some(FindingBlame { moved: None, strength: BlameStrength::Owned, landings: Box::new([]) }),
                cleared: cleared.then_some(FindingCleared { run: 8, at: BEFORE }),
                ..high_a()
            };
            restore(&mut d, &env(), Stored::Finding(row));
            let expected: &[u8] = if cleared {
                b"Open findings: none\n"
            } else {
                b"Open findings: 1\n- red: 1 high\nHigh ones, newest first:\n- A (red)\n"
            };
            assert_eq!(run_findings(&mut d).as_ref(), expected, "{state:?}, cleared {cleared}");
        }
    }
}

#[test]
fn finding_kinds_and_severities_have_their_label_order() {
    let mut d = restored();
    for row in [
        finding(1, FindingKind::Feedback, Severity::High, b"Feedback", FindingState::New),
        finding(2, FindingKind::Review, Severity::Low, b"Review", FindingState::Backlog),
        finding(3, FindingKind::Red, Severity::Low, b"Red", FindingState::New),
        finding(4, FindingKind::Flake, Severity::Medium, b"Flake", FindingState::New),
        finding(5, FindingKind::Qa, Severity::Low, b"Low", FindingState::New),
        finding(6, FindingKind::Qa, Severity::Medium, b"Medium", FindingState::New),
        finding(7, FindingKind::Qa, Severity::High, b"High", FindingState::New),
    ] {
        restore(&mut d, &env(), Stored::Finding(row));
    }
    assert_eq!(run_findings(&mut d).as_ref(), b"Open findings: 7\n- qa: 1 high, 1 medium, 1 low\n- flake: 1 medium\n- red: 1 low\n- review: 1 low\n- feedback: 1 high\nHigh ones, newest first:\n- High (qa)\n- Feedback (feedback)\n");
}

#[test]
fn high_findings_titles_stop_at_twenty_newest() {
    let mut d = restored();
    for number in 1..=22 {
        let title = skein_lib::Decimal::of(u64::from(number));
        let row = Finding { number, title: title.as_bytes().into(), ..high_a() };
        restore(&mut d, &env(), Stored::Finding(row));
    }
    assert_eq!(run_findings(&mut d).as_ref(), b"Open findings: 22\n- qa: 22 high\nHigh ones, newest first:\n- 22 (qa)\n- 21 (qa)\n- 20 (qa)\n- 19 (qa)\n- 18 (qa)\n- 17 (qa)\n- 16 (qa)\n- 15 (qa)\n- 14 (qa)\n- 13 (qa)\n- 12 (qa)\n- 11 (qa)\n- 10 (qa)\n- 9 (qa)\n- 8 (qa)\n- 7 (qa)\n- 6 (qa)\n- 5 (qa)\n- 4 (qa)\n- 3 (qa)\n- and 2 more\n");
}

#[test]
fn findings_changes_start_runs_without_new_landings() {
    let mark = Some(skein_lib::sha256::digest(HIGH_A));
    for (state, severity, previous, expected) in [
        (FindingState::New, Severity::High, mark, false),
        (FindingState::Backlog, Severity::High, mark, false),
        (FindingState::Routed, Severity::High, mark, true),
        (FindingState::Dropped, Severity::High, mark, true),
        (FindingState::New, Severity::Low, mark, true),
        (FindingState::New, Severity::High, None, true),
    ] {
        let mut d = restored();
        d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief =
            Some(Brief { findings: previous, ..brief(BEFORE, 3) });
        restore(&mut d, &env(), Stored::Finding(Finding { state, severity, ..high_a() }));
        assert_eq!(
            asks_run(look(&mut d, PARTY, after(7200))).is_some(),
            expected,
            "{state:?}, {severity:?}, {previous:?}"
        );
    }
    let mut d = restored();
    d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(Brief { findings: mark, ..brief(BEFORE, 3) });
    for row in [high_a(), Finding { number: 2, ..high_a() }] {
        restore(&mut d, &env(), Stored::Finding(row));
    }
    assert!(asks_run(look(&mut d, PARTY, after(7200))).is_some(), "a newly filed finding changes the part");
}

#[test]
fn findings_only_runs_obey_the_hour_and_the_run_in_flight() {
    for (seconds, task, expected) in [
        (3599, None, false),
        (3600, None, false),
        (3601, None, true),
        (7200, Some(None), false),
        (7200, Some(Some(TIER_TASK)), false),
    ] {
        let mut d = restored();
        d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(brief(BEFORE, 3));
        restore(&mut d, &env(), Stored::Finding(high_a()));
        if let Some(task) = task {
            d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().running =
                Some(StatusRunning { task, landed: 3, since: after(seconds), findings: None, main: 3 });
        }
        assert_eq!(asks_run(look(&mut d, PARTY, after(seconds))).is_some(), expected, "{seconds}, {task:?}");
    }
}

#[test]
fn the_brief_keeps_the_mark_the_run_read() {
    for changed_during_run in [false, true] {
        let mut d = restored();
        restore(&mut d, &env(), Stored::Finding(high_a()));
        d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(brief(BEFORE, 3));
        assert_eq!(run_findings(&mut d).as_ref(), HIGH_A);
        let mark = Some(skein_lib::sha256::digest(HIGH_A));
        assert_eq!(d.person_briefs.get(&(PARTY, PROJECT)).unwrap().running.as_ref().unwrap().findings, mark);
        outputs(&mut d, Event::StatusTask { project: PROJECT, party: PARTY, task: TIER_TASK });
        if changed_during_run {
            restore(&mut d, &env(), Stored::Finding(Finding { severity: Severity::Low, ..high_a() }));
        }
        let out = status_heard(&mut d, TIER_TASK, Some(b"One finding remains"));
        let row = d.person_briefs.get(&(PARTY, PROJECT)).unwrap();
        assert_eq!(row.brief.as_ref().unwrap().findings, mark);
        assert!(out.contains(&Request::Save {
            record: Stored::PersonBrief(row.clone()),
            release: None,
            read_afresh: None
        }));
        assert_eq!(asks_run(look(&mut d, PARTY, after(14400))).is_some(), changed_during_run);
    }
}

#[test]
fn findings_make_facts_for_a_project_that_has_landed_nothing_only_with_room() {
    for (open, full, expected) in [(true, false, true), (true, true, false), (false, false, false)] {
        let mut d = status_domain();
        restore(&mut d, &env(), Stored::Looked(look_row(PARTY, PROJECT)));
        if open {
            restore(&mut d, &env(), Stored::Finding(high_a()));
        }
        if full {
            for n in 1..=LIMITS.judge_projects {
                restore(&mut d, &env(), Stored::ProjectFacts(facts(PROJECT + n, 1)));
            }
        }
        let out = rows(look(&mut d, PARTY, after(7200)));
        let mut runs = 0_usize;
        let mut saves = 0_usize;
        let mut marks = 0_usize;
        for request in &out {
            if let Request::StatusRun { .. } = request {
                runs += 1;
            }
            if let Request::Save { record: Stored::ProjectFacts(_), .. } = request {
                saves += 1;
            }
            if *request == marked() {
                marks += 1;
            }
        }
        assert_eq!(runs, usize::from(expected));
        let row = d.project_facts.get(&PROJECT);
        assert_eq!(row.is_some(), expected);
        let shown = view(&d, PARTY);
        assert_eq!((shown.landed, shown.last_landed, shown.main, shown.last_main), (0, None, 0, None));
        if expected {
            let initial = ProjectFacts { last_landed: after(7200), last_main: Wall::EPOCH, ..facts(PROJECT, 0) };
            assert!(out.contains(&Request::Save {
                record: Stored::ProjectFacts(initial),
                release: None,
                read_afresh: None
            }));
            let row = row.unwrap();
            assert_eq!(row.landed, 0);
            assert_eq!(row.last_landed, after(7200));
            let row = d.person_briefs.get(&(PARTY, PROJECT)).unwrap();
            assert!(row.running.is_some());
            assert!(out.contains(&Request::Save {
                record: Stored::PersonBrief(row.clone()),
                release: None,
                read_afresh: None
            }));
            assert_eq!(marks, 3, "the look, facts and person brief creation mark status");
        } else {
            assert_eq!(saves, 0);
        }
    }
}

fn asks_run(out: Queue<Request>) -> Option<Box<[u8]>> {
    let mut asked = None;
    for request in rows(out) {
        if let Request::StatusRun { project, words, .. } = request {
            assert_eq!(project, PROJECT);
            assert!(asked.replace(words).is_none(), "one run for the look");
        }
    }
    asked
}
#[test]
#[expect(clippy::disallowed_methods, reason = "the test checks the status request's lines as text")]
fn run_words_include_only_milestones_ended_in_the_span() {
    use crate::{MilestoneEnd, MilestoneOutcome, MilestoneRow};
    let mut d = restored();
    d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(brief(after(60), 1));
    for (task, name, at) in [
        (10, b"Live".as_slice(), None),
        (20, b"Old".as_slice(), Some(after(50))),
        (30, b"Search".as_slice(), Some(after(121))),
    ] {
        restore(
            &mut d,
            &env(),
            Stored::Milestone(MilestoneRow {
                project: PROJECT,
                task,
                name: name.into(),
                last_landing: None,
                ended: at.map(|at| MilestoneEnd {
                    at,
                    outcome: MilestoneOutcome::Complete,
                    done: 1,
                    failed: 0,
                    closed: 0,
                    spent: 0,
                }),
            }),
        );
    }
    let words = asks_run(look(&mut d, PARTY, after(7200))).expect("status run requested");
    let words = core::str::from_utf8(&words).unwrap();
    assert!(words.contains("Milestones:\n- Search: complete at 1970-01-01T02:48Z; 1 of 1 goals done\n"), "{words}");
    assert!(!words.contains("Live") && !words.contains("Old"), "{words}");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test checks the status request's lines as text")]
fn run_words_keep_the_eight_newest_ended_milestones_with_their_counts() {
    use crate::{MilestoneEnd, MilestoneOutcome, MilestoneRow};
    let mut d = restored();
    d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(brief(after(60), 1));
    for n in 0..9_u64 {
        let (outcome, failed) = if n == 8 { (MilestoneOutcome::Ended, 1) } else { (MilestoneOutcome::Closed, 0) };
        restore(
            &mut d,
            &env(),
            Stored::Milestone(MilestoneRow {
                project: PROJECT,
                task: 30 - n,
                name: alloc::format!("Ended {n}").into_bytes().into(),
                last_landing: None,
                ended: Some(MilestoneEnd { at: after(121 + 60 * n), outcome, done: 5, failed, closed: 1, spent: 0 }),
            }),
        );
    }
    let words = asks_run(look(&mut d, PARTY, after(7200))).expect("status run requested");
    let words = core::str::from_utf8(&words).unwrap();
    let milestones = words.split_once("Milestones:\n").expect("milestone part").1;
    let mut kept = 0_u32;
    let mut oldest = "";
    for line in milestones.lines() {
        if !line.starts_with("- ") {
            break;
        }
        kept += 1_u32;
        match kept {
            1_u32 => assert_eq!(line, "- Ended 8: ended at 1970-01-01T02:56Z; 5 of 6 goals done, 1 failed, 1 closed"),
            2_u32 => assert_eq!(line, "- Ended 7: closed at 1970-01-01T02:55Z; 5 of 5 goals done, 1 closed"),
            _ => {}
        }
        oldest = line;
    }
    assert_eq!(kept, 8, "{words}");
    assert!(oldest.starts_with("- Ended 1: closed"), "{words}");
    assert!(!words.contains("Ended 0"), "{words}");
}

fn brief(at: Wall, landed: u64) -> Brief {
    Brief {
        points: Box::new([b"Earlier".as_slice().into()]),
        tones: Box::new([PointTone::None]),
        purposes: Box::default(),
        at,
        landed,
        findings: None,
        main: landed,
    }
}
fn running(d: &mut Domain, task: u64, since: Wall) {
    d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().running =
        Some(StatusRunning { task: Some(task), landed: 3, since, findings: None, main: 2 });
}
fn status_heard(d: &mut Domain, task: u64, report: Option<&[u8]>) -> Box<[Request]> {
    outputs(
        d,
        Event::StatusHeard {
            task,
            report: match report {
                Some(words) => Some(Box::from(words)),
                None => None,
            },
        },
    )
}
#[test]
fn a_new_sitting_with_something_new_asks_a_run() {
    let mut d = restored();
    assert!(asks_run(look(&mut d, PARTY, after(1800))).is_some());
    assert_eq!(
        d.person_briefs.get(&(PARTY, PROJECT)).unwrap().running,
        Some(StatusRunning { task: None, landed: 3, since: after(1800), findings: None, main: 3 })
    );
    let out = outputs(&mut d, Event::StatusTask { project: PROJECT, party: PARTY, task: TIER_TASK });
    let row = d.person_briefs.get(&(PARTY, PROJECT)).unwrap();
    assert_eq!(row.running.as_ref().unwrap().task, Some(TIER_TASK));
    assert!(out.contains(&Request::Save {
        record: Stored::PersonBrief(row.clone()),
        release: None,
        read_afresh: None
    }));
}
#[test]
fn a_new_sitting_with_the_status_agent_off_records_only_the_look() {
    let mut d = configured_domain(&[]);
    restore(&mut d, &env(), Stored::Looked(look_row(PARTY, PROJECT)));
    restore(&mut d, &env(), Stored::Finding(high_a()));
    let now = after(1800);
    let out = look_with(&mut d, PARTY, now, LookAct::Read);
    let expected = Looked {
        previous: Some(BEFORE),
        latest: now,
        seen: 2,
        next_seen: 0,
        seen_main: 1,
        next_seen_main: 0,
        read: Some(now),
        read_main: 0,
        ..look_row(PARTY, PROJECT)
    };
    assert_off_look(&d, &out, &expected);
    assert!(d.person_brief(PARTY, PROJECT).is_none());
}

fn assert_off_look(d: &Domain, out: &Queue<Request>, expected: &Looked) {
    assert_saved_look(d, out, expected);
    assert_eq!(out.len(), 3, "only the look save, the status mark and the reply");
    assert!(!d.project_facts.contains_key(&PROJECT), "open findings did not create facts");
}

#[test]
fn only_main_landings_or_findings_make_news_for_the_brief() {
    let mut d = status_domain();
    restore(&mut d, &env(), Stored::Looked(look_row(PARTY, PROJECT)));
    restore(
        &mut d,
        &env(),
        Stored::ProjectFacts(ProjectFacts { main: 0, last_main: Wall::EPOCH, ..facts(PROJECT, 2) }),
    );
    let earlier = Brief { main: 0, ..brief(Wall::EPOCH, 2) };
    let row = PersonBrief { brief: Some(earlier), ..person(PARTY, PROJECT) };
    restore(&mut d, &env(), Stored::PersonBrief(row));

    assert!(asks_run(look(&mut d, PARTY, after(1800))).is_none());
    log_change(&mut d, 10, b"temper/goal/5", Some(5), REPO, after(2000));
    assert_eq!(view(&d, PARTY).last_main, None);
    assert!(asks_run(look(&mut d, PARTY, after(3600))).is_none());
    log_change(&mut d, 11, b"main", Some(5), REPO, after(4000));
    let words = asks_run(look(&mut d, PARTY, after(5400))).unwrap();
    assert!(skein_lib::bytes::find(&words, b"1 piece of work landed into main.\n").is_some());
    let running = d.person_briefs.get(&(PARTY, PROJECT)).unwrap().running.as_ref().unwrap();
    assert_eq!((running.landed, running.main), (4, 1));

    let mut d = status_domain();
    restore(&mut d, &env(), Stored::Looked(look_row(PARTY, PROJECT)));
    restore(&mut d, &env(), Stored::Finding(high_a()));
    let words = asks_run(look(&mut d, PARTY, after(1800))).unwrap();
    assert!(skein_lib::bytes::find(&words, b"0 pieces of work landed into main.\n").is_some());
}

#[test]
fn a_first_look_asks_none() {
    let mut d = restored();
    assert!(asks_run(look(&mut d, OTHER_PARTY, after(1800))).is_none());
    assert!(!view_at(&d, OTHER_PARTY, after(1800)).brief_deferred);
}
#[test]
fn a_look_within_the_sitting_asks_none() {
    let mut d = restored();
    assert!(asks_run(look(&mut d, PARTY, after(1799))).is_none());
}
#[test]
fn nothing_new_asks_none() {
    for landed in [0, 3] {
        let mut d = restored();
        let row = d.project_facts.get_mut(&PROJECT).unwrap();
        row.landed = landed;
        row.main = landed;
        d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief =
            if landed == 0 { None } else { Some(brief(Wall::EPOCH, landed)) };
        assert!(asks_run(look(&mut d, PARTY, after(1800))).is_none());
        assert!(!view_at(&d, PARTY, after(1800)).brief_deferred);
    }
}
#[test]
fn a_brief_under_an_hour_old_asks_none() {
    for act in [LookAct::Look, LookAct::Refresh] {
        for (seconds, expected) in [(0, false), (3599, false), (3600, false), (3601, true)] {
            let mut d = restored();
            d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(brief(BEFORE, 2));
            assert_eq!(asks_run(look_with(&mut d, PARTY, after(seconds), act)).is_some(), expected);
        }
    }
}

// A normal boundary one second before the brief's hour, with two prior looks' counts.
const COOLDOWN_BOUNDARY: u64 = 3599;
const AT_HOUR: u64 = 3600;
const PAST_HOUR: u64 = 3601;
const PRIOR_LOOK: u64 = COOLDOWN_BOUNDARY - 1800;
const COVERED_MAIN: u64 = 2;
const UNCOVERED_MAIN: u64 = 3;
const REPORT_POINT: &[u8] = b"The work landed.";

fn near_cooldown(main: u64) -> Domain {
    let mut d = restored();
    d.project_facts.get_mut(&PROJECT).unwrap().main = main;
    let row = d.looked.get_mut(&(PARTY, PROJECT)).unwrap();
    row.latest = after(PRIOR_LOOK);
    row.next_seen_main = COVERED_MAIN;
    d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(brief(BEFORE, COVERED_MAIN));
    d
}

fn assert_cooldown_view(d: &Domain, now: Wall, deferred: bool, writing_since: Option<Wall>) {
    let shown = view_at(d, PARTY, now);
    assert_eq!((shown.previous, shown.seen, shown.seen_main), (Some(after(PRIOR_LOOK)), 2, COVERED_MAIN));
    assert_brief_activity(&shown, deferred, writing_since);
}

fn assert_brief_activity(shown: &StatusView, deferred: bool, writing_since: Option<Wall>) {
    assert_eq!(
        (shown.brief_deferred, shown.writing, shown.writing_since),
        (deferred, writing_since.is_some(), writing_since)
    );
}

#[test]
fn a_cooldown_deferral_starts_once_without_moving_the_sitting() {
    let mut d = near_cooldown(UNCOVERED_MAIN);
    let boundary = after(COOLDOWN_BOUNDARY);
    assert_cooldown_view(&d, boundary, true, None);
    for now in [boundary, boundary, after(AT_HOUR)] {
        let out = look(&mut d, PARTY, now);
        let expected = Looked {
            previous: Some(after(PRIOR_LOOK)),
            latest: now,
            seen: 2,
            next_seen: UNCOVERED_MAIN,
            seen_main: COVERED_MAIN,
            next_seen_main: UNCOVERED_MAIN,
            brief_deferred: Some(true),
            ..look_row(PARTY, PROJECT)
        };
        assert_saved_look(&d, &out, &expected);
        assert!(asks_run(out).is_none());
        assert_cooldown_view(&d, now, true, None);
    }
    let due = after(PAST_HOUR);
    assert_cooldown_view(&d, due, true, None);
    let out = look(&mut d, PARTY, due);
    let looked = d.looked.get(&(PARTY, PROJECT)).unwrap();
    assert_eq!(looked.brief_deferred, Some(false));
    assert_saved_look(&d, &out, looked);
    assert!(asks_run(out).is_some());
    assert_cooldown_view(&d, due, false, Some(due));
    assert!(asks_run(look(&mut d, PARTY, due)).is_none(), "a second client arrives before task assignment");
    outputs_at(&mut d, due, Event::StatusTask { project: PROJECT, party: PARTY, task: TIER_TASK });
    outputs_at(&mut d, due, Event::StatusHeard { task: TIER_TASK, report: Some(REPORT_POINT.into()) });
    assert_cooldown_view(&d, due, false, None);
    let got = view_at(&d, PARTY, due).brief.unwrap();
    assert_eq!((got.points, got.at, got.main), (Box::from([Box::from(REPORT_POINT)]), due, UNCOVERED_MAIN));
}

fn pending_look(d: &mut Domain) -> Looked {
    let now = after(COOLDOWN_BOUNDARY);
    look(d, PARTY, now);
    d.looked.get(&(PARTY, PROJECT)).unwrap().clone()
}

fn restore_pending(row: Looked) -> Domain {
    let mut d = near_cooldown(UNCOVERED_MAIN);
    restore(&mut d, &env(), Stored::Looked(row));
    d
}

#[test]
fn turning_the_status_agent_off_then_on_keeps_a_deferral_until_the_next_look() {
    let mut d = near_cooldown(UNCOVERED_MAIN);
    let row = pending_look(&mut d);
    assert_eq!(row.brief_deferred, Some(true));
    let now = after(PAST_HOUR);
    set_status_agent(&mut d, 3, false);
    assert_cooldown_view(&d, now, false, None);
    assert_eq!(d.looked.get(&(PARTY, PROJECT)), Some(&row), "turning off saves no look");

    set_status_agent(&mut d, 4, true);
    assert_cooldown_view(&d, now, true, None);
    let out = look(&mut d, PARTY, now);
    assert_saved_look(&d, &out, &Looked { latest: now, brief_deferred: Some(false), ..row });
    assert!(asks_run(out).is_some());
}

#[test]
fn a_restored_deferral_is_spent_even_if_the_run_fails() {
    let mut d = near_cooldown(UNCOVERED_MAIN);
    let row = pending_look(&mut d);
    let mut d = restore_pending(row);
    let now = after(PAST_HOUR);
    assert!(asks_run(look(&mut d, PARTY, now)).is_some());
    outputs_at(&mut d, now, Event::StatusTask { project: PROJECT, party: PARTY, task: TIER_TASK });
    outputs_at(&mut d, now, Event::StatusHeard { task: TIER_TASK, report: None });
    assert!(asks_run(look(&mut d, PARTY, now)).is_none());
    assert_cooldown_view(&d, now, false, None);
}

fn legacy_sitting() -> Looked {
    Looked {
        previous: Some(after(PRIOR_LOOK)),
        latest: after(COOLDOWN_BOUNDARY),
        seen: 2,
        seen_main: COVERED_MAIN,
        next_seen: UNCOVERED_MAIN,
        next_seen_main: UNCOVERED_MAIN,
        brief_deferred: None,
        ..look_row(PARTY, PROJECT)
    }
}

#[test]
fn an_open_legacy_sitting_recovers_once_even_after_refusal() {
    let row = legacy_sitting();
    let mut d = restore_pending(row.clone());
    let now = after(PAST_HOUR);
    assert_cooldown_view(&d, now, true, None);
    assert_eq!(d.looked.get(&(PARTY, PROJECT)), Some(&row), "projection leaves the decision unknown");
    assert!(asks_run(look(&mut d, PARTY, now)).is_some());
    assert_cooldown_view(&d, now, false, Some(now));
    assert!(asks_run(look(&mut d, PARTY, now)).is_none());
    outputs_at(&mut d, now, Event::StatusRefused { project: PROJECT, party: PARTY });
    assert!(asks_run(look(&mut d, PARTY, now)).is_none());
    assert_cooldown_view(&d, now, false, None);
    assert!(view_at(&d, PARTY, now).unpaid);
}

#[test]
fn a_status_look_while_off_clears_a_saved_deferral_without_rechecking_it() {
    let mut d = near_cooldown(COVERED_MAIN);
    restore(&mut d, &env(), Stored::Finding(high_a()));
    let row = pending_look(&mut d);
    assert_eq!(row.brief_deferred, Some(true));
    d.project_facts.remove(&PROJECT);
    set_status_agent(&mut d, 3, false);

    let now = after(PAST_HOUR);
    let out = look(&mut d, PARTY, now);
    let expected = Looked { latest: now, next_seen: 0, next_seen_main: 0, brief_deferred: Some(false), ..row };
    assert_off_look(&d, &out, &expected);
    assert!(d.person_brief(PARTY, PROJECT).unwrap().running.is_none());
}

#[test]
fn an_open_legacy_sitting_does_not_infer_a_deferral_while_off() {
    // The open finding, not the count at the last look, is the evidence for inference.
    let row = Looked { next_seen_main: COVERED_MAIN, ..legacy_sitting() };
    let mut d = restore_pending(row.clone());
    d.project_facts.remove(&PROJECT);
    restore(&mut d, &env(), Stored::Finding(high_a()));
    set_status_agent(&mut d, 3, false);

    let now = after(AT_HOUR);
    assert_cooldown_view(&d, now, false, None);
    let out = look(&mut d, PARTY, now);
    let expected = Looked { latest: now, next_seen: 0, next_seen_main: 0, brief_deferred: Some(false), ..row };
    assert_off_look(&d, &out, &expected);
    assert!(d.person_brief(PARTY, PROJECT).unwrap().running.is_none());
}

#[test]
fn legacy_looks_do_not_infer_deferrals_without_boundary_evidence() {
    for (row, earlier, refused, started, now) in [
        (Looked { previous: None, ..legacy_sitting() }, brief(BEFORE, COVERED_MAIN), None, None, PAST_HOUR),
        (legacy_sitting(), brief(after(PRIOR_LOOK + 1), COVERED_MAIN), None, None, PAST_HOUR),
        (Looked { seen_main: 1, ..legacy_sitting() }, brief(BEFORE, COVERED_MAIN), None, None, PAST_HOUR),
        (
            Looked { previous: Some(after(PRIOR_LOOK + 2)), latest: after(PAST_HOUR), ..legacy_sitting() },
            brief(BEFORE, COVERED_MAIN),
            None,
            None,
            PAST_HOUR,
        ),
        (legacy_sitting(), brief(BEFORE, COVERED_MAIN), Some(after(COOLDOWN_BOUNDARY)), None, PAST_HOUR),
        (legacy_sitting(), brief(BEFORE, COVERED_MAIN), None, Some(after(COOLDOWN_BOUNDARY)), PAST_HOUR),
        (
            Looked { latest: after(COOLDOWN_BOUNDARY + AT_HOUR), ..legacy_sitting() },
            brief(BEFORE, COVERED_MAIN),
            None,
            Some(after(COOLDOWN_BOUNDARY)),
            COOLDOWN_BOUNDARY + PAST_HOUR,
        ),
        (
            Looked { next_seen_main: COVERED_MAIN, ..legacy_sitting() },
            brief(BEFORE, COVERED_MAIN),
            None,
            None,
            PAST_HOUR,
        ),
    ] {
        let mut d = restore_pending(row);
        let person = d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap();
        person.brief = Some(earlier);
        person.unpaid = refused;
        if let Some(since) = started {
            running(&mut d, TIER_TASK, since);
        }
        let now = after(now);
        assert!(!view_at(&d, PARTY, now).brief_deferred);
        assert!(asks_run(look(&mut d, PARTY, now)).is_none());
        assert_eq!(d.looked.get(&(PARTY, PROJECT)).unwrap().brief_deferred, Some(false));
        assert!(!view_at(&d, PARTY, now).brief_deferred, "do not infer again after recording the new look's counts");
    }
}

#[test]
fn news_arriving_mid_sitting_does_not_make_a_deferral() {
    let mut d = near_cooldown(COVERED_MAIN);
    look(&mut d, PARTY, after(COOLDOWN_BOUNDARY));
    log_change(&mut d, u8::try_from(CHANGE).unwrap(), b"main", None, REPO, after(AT_HOUR));
    let now = after(PAST_HOUR);
    assert!(asks_run(look(&mut d, PARTY, now)).is_none());
    assert_cooldown_view(&d, now, false, None);
}

#[test]
fn a_findings_only_deferral_is_consumed_when_news_reverts() {
    let mut d = near_cooldown(COVERED_MAIN);
    let finding = high_a();
    restore(&mut d, &env(), Stored::Finding(finding.clone()));
    let boundary = after(COOLDOWN_BOUNDARY);
    assert!(asks_run(look(&mut d, PARTY, boundary)).is_none());
    assert_cooldown_view(&d, boundary, true, None);
    restore(&mut d, &env(), Stored::Finding(Finding { state: FindingState::Dropped, ..finding.clone() }));
    let now = after(PAST_HOUR);
    assert!(asks_run(look(&mut d, PARTY, now)).is_none());
    restore(&mut d, &env(), Stored::Finding(finding));
    assert!(asks_run(look(&mut d, PARTY, now)).is_none());
    assert_cooldown_view(&d, now, false, None);
}

#[test]
fn a_run_in_flight_is_not_a_cooldown_deferral() {
    let mut d = near_cooldown(UNCOVERED_MAIN);
    running(&mut d, TIER_TASK, BEFORE);
    let boundary = after(COOLDOWN_BOUNDARY);
    assert!(asks_run(look(&mut d, PARTY, boundary)).is_none());
    assert_cooldown_view(&d, boundary, false, Some(BEFORE));
    let now = after(PAST_HOUR);
    assert!(asks_run(look(&mut d, PARTY, now)).is_none());
    assert_cooldown_view(&d, now, false, None);
}

#[test]
fn a_read_marked_refresh_uses_up_the_pending_deferral() {
    let mut d = near_cooldown(UNCOVERED_MAIN);
    let boundary = after(COOLDOWN_BOUNDARY);
    look_with(&mut d, PARTY, boundary, LookAct::Read);
    assert_cooldown_view(&d, boundary, true, None);
    assert!(asks_run(look_with(&mut d, PARTY, after(AT_HOUR), LookAct::Refresh)).is_some());
    let shown = view_at(&d, PARTY, after(AT_HOUR));
    assert_eq!((shown.previous, shown.seen_main), (Some(boundary), UNCOVERED_MAIN));
    assert_eq!((shown.brief_deferred, shown.writing_since), (false, Some(after(AT_HOUR))));
    outputs_at(&mut d, after(AT_HOUR), Event::StatusRefused { project: PROJECT, party: PARTY });
    assert!(asks_run(look(&mut d, PARTY, after(PAST_HOUR))).is_none());
}

const READ_AT: u64 = 150;
const BRIEF_AT: u64 = 190;
const LATEST_AT: u64 = 200;
const REFRESH_AT: u64 = 210;
const READ_MAIN: u64 = 3;
const NEW_MAIN: u64 = 5;
const LANDED: u64 = 6;

fn with_read_brief(main: u64) -> Domain {
    let mut d = restored();
    let facts = d.project_facts.get_mut(&PROJECT).unwrap();
    facts.main = main;
    facts.landed = LANDED;
    let row = d.looked.get_mut(&(PARTY, PROJECT)).unwrap();
    row.previous = Some(after(100));
    row.latest = after(LATEST_AT);
    row.read = Some(after(READ_AT));
    row.read_main = READ_MAIN;
    d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(brief(after(BRIEF_AT), READ_MAIN));
    d
}

#[test]
fn a_refresh_counts_from_the_read_and_waives_the_hour() {
    for (seconds, main, finding, seen) in [(REFRESH_AT, NEW_MAIN, None, 1), (2000, READ_MAIN, Some(high_a()), 2)] {
        let mut d = with_read_brief(main);
        if let Some(finding) = finding {
            restore(&mut d, &env(), Stored::Finding(finding));
        }
        let now = after(seconds);
        let out = look_with(&mut d, PARTY, now, LookAct::Refresh);
        assert_saved_look(
            &d,
            &out,
            &Looked {
                previous: Some(after(READ_AT)),
                latest: now,
                seen,
                next_seen: LANDED,
                seen_main: READ_MAIN,
                next_seen_main: main,
                read: Some(after(READ_AT)),
                read_main: READ_MAIN,
                ..look_row(PARTY, PROJECT)
            },
        );
        let mut runs = 0_u32;
        for request in &out {
            if let Request::StatusRun { project, party, since, .. } = request {
                assert_eq!((*project, *party, *since), (PROJECT, PARTY, after(BRIEF_AT)));
                runs += 1;
            }
        }
        assert_eq!(runs, 1);
    }
}

#[test]
fn a_refresh_without_news_asks_no_run() {
    let mut d = with_read_brief(READ_MAIN);
    assert!(asks_run(look_with(&mut d, PARTY, after(REFRESH_AT), LookAct::Refresh)).is_none());
}

#[test]
fn a_refresh_does_not_replace_a_run_in_flight() {
    let mut d = with_read_brief(NEW_MAIN);
    running(&mut d, TIER_TASK, after(LATEST_AT));
    assert!(asks_run(look_with(&mut d, PARTY, after(REFRESH_AT), LookAct::Refresh)).is_none());
    assert_eq!(d.person_briefs.get(&(PARTY, PROJECT)).unwrap().running.as_ref().unwrap().task, Some(TIER_TASK));
}

#[test]
fn a_refresh_with_open_findings_creates_missing_facts() {
    let mut d = with_read_brief(READ_MAIN);
    d.project_facts.remove(&PROJECT);
    restore(&mut d, &env(), Stored::Finding(high_a()));
    let now = after(REFRESH_AT);
    let out = look_with(&mut d, PARTY, now, LookAct::Refresh);
    let expected = ProjectFacts { last_landed: now, last_main: Wall::EPOCH, ..facts(PROJECT, 0) };
    assert_eq!(d.project_facts.get(&PROJECT), Some(&expected));
    assert!(contains(
        &out,
        &Request::Save { record: Stored::ProjectFacts(expected), release: None, read_afresh: None }
    ));
    assert!(asks_run(out).is_some());
}
#[test]
fn a_refresh_while_off_counts_from_the_read_without_checking_findings() {
    let mut d = with_read_brief(READ_MAIN);
    d.project_facts.remove(&PROJECT);
    restore(&mut d, &env(), Stored::Finding(high_a()));
    set_status_agent(&mut d, 3, false);
    let now = after(REFRESH_AT);
    let out = look_with(&mut d, PARTY, now, LookAct::Refresh);
    let expected = Looked {
        previous: Some(after(READ_AT)),
        latest: now,
        next_seen: 0,
        seen_main: READ_MAIN,
        next_seen_main: 0,
        read: Some(after(READ_AT)),
        read_main: READ_MAIN,
        ..look_row(PARTY, PROJECT)
    };
    assert_off_look(&d, &out, &expected);
    assert!(d.person_brief(PARTY, PROJECT).unwrap().running.is_none());
}

#[test]
fn a_run_in_flight_asks_none() {
    for task in [None, Some(TIER_TASK)] {
        let mut d = restored();
        d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().running =
            Some(StatusRunning { task, landed: 3, since: BEFORE, findings: None, main: 3 });
        assert!(asks_run(look(&mut d, PARTY, after(3600))).is_none());
    }
}
#[test]
fn past_an_hour_it_counts_as_none() {
    let mut d = restored();
    running(&mut d, TIER_TASK, BEFORE);
    assert!(asks_run(look(&mut d, PARTY, after(3601))).is_some());
    assert_eq!(d.person_briefs.get(&(PARTY, PROJECT)).unwrap().running.as_ref().unwrap().task, None);
}
fn parsed(report: &[u8]) -> Brief {
    let mut d = restored();
    running(&mut d, TIER_TASK, BEFORE);
    status_heard(&mut d, TIER_TASK, Some(report));
    d.person_briefs.get(&(PARTY, PROJECT)).unwrap().brief.clone().expect("report saved")
}

#[test]
fn a_report_keeps_points_and_the_pieces_each_purpose_groups() {
    let brief = parsed(b"- A\n- B\n\nProgress:\nSettings page: 812, 845\n- Sign-in: #900");
    assert_eq!(brief.points.as_ref(), [Box::from(b"A".as_slice()), Box::from(b"B".as_slice())]);
    assert_eq!(
        brief.purposes.as_ref(),
        [
            Purpose { name: b"Settings page".as_slice().into(), pieces: Box::new([812, 845]) },
            Purpose { name: b"Sign-in".as_slice().into(), pieces: Box::new([900]) },
        ]
    );
}

#[test]
fn a_report_takes_known_tones_and_preserves_other_prefixes() {
    let brief = parsed(b"- landed:\n- trouble: Open findings: four tests fail\n- Needs You: approve the budget\n- Sign-in: done\n- urgent: deploy");
    assert_eq!(
        brief.points.as_ref(),
        [
            b"Open findings: four tests fail".as_slice().into(),
            b"approve the budget".as_slice().into(),
            b"Sign-in: done".as_slice().into(),
            b"urgent: deploy".as_slice().into(),
        ]
    );
    assert_eq!(brief.tones.as_ref(), [PointTone::Trouble, PointTone::NeedsYou, PointTone::None, PointTone::None]);
}

#[test]
fn points_stop_at_four_and_fit_with_a_mark() {
    // 61 two-byte characters exceed 120 bytes; only 58 fit beside the three-byte mark.
    let long = "é".repeat(61);
    let report = alloc::format!(" - First \r\n- Moving: {long}\r\n- Third\r\n- Landed: Fourth\r\n- Fifth");
    let fitted = alloc::format!("{}...", "é".repeat(58));
    let brief = parsed(report.as_bytes());
    assert_eq!(brief.tones.as_ref(), [PointTone::None, PointTone::Moving, PointTone::None, PointTone::Landed]);
    assert_eq!(
        brief.points.as_ref(),
        [b"First".as_slice().into(), fitted.as_bytes().into(), b"Third".as_slice().into(), b"Fourth".as_slice().into()]
    );
}

#[test]
fn purposes_need_a_name_and_numbers_after_the_last_colon() {
    let report = b"- A\n Progress: \n- : 7\nNo pieces: none\nNo colon 8\n- Account: Sign-in: #845 and 900";
    assert_eq!(
        parsed(report).purposes.as_ref(),
        [Purpose { name: b"Account: Sign-in".as_slice().into(), pieces: Box::new([845, 900]) }]
    );
}

#[test]
fn purposes_keep_at_most_four_and_fit_their_names() {
    // 79 bytes are kept, but the next character would take 81.
    let fitted = alloc::format!("a{}", "é".repeat(39));
    let report = alloc::format!("- A\nProgress:\n{fitted}é: 1\nB: 2\nC: 3\nD: 4\nE: 5");
    assert_eq!(
        parsed(report.as_bytes()).purposes.as_ref(),
        [
            Purpose { name: fitted.as_bytes().into(), pieces: Box::new([1]) },
            Purpose { name: b"B".as_slice().into(), pieces: Box::new([2]) },
            Purpose { name: b"C".as_slice().into(), pieces: Box::new([3]) },
            Purpose { name: b"D".as_slice().into(), pieces: Box::new([4]) },
        ]
    );
}

#[test]
fn a_purpose_keeps_the_first_sixteen_distinct_task_numbers() {
    let report =
        b"- A\nProgress:\nWork: 1, 2, #02, 3, 18446744073709551616, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17";
    assert_eq!(parsed(report).purposes[0].pieces.as_ref(), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
}

#[test]
#[expect(clippy::disallowed_methods, reason = "this boundary test validates the fitted report as UTF-8")]
fn a_report_keeps_just_its_first_paragraph_as_one_point() {
    for (report, first) in [
        (
            b"  A paragraph.\nStill the first.\n\n More details. \n".as_slice(),
            b"A paragraph.\nStill the first.".as_slice(),
        ),
        (b"Sentence only".as_slice(), b"Sentence only".as_slice()),
        (b"Trouble: still prose.".as_slice(), b"Trouble: still prose.".as_slice()),
        (b"Sentence.\nProgress:".as_slice(), b"Sentence.".as_slice()),
        (b"Sentence.\r\n\r\n LeDe. \r\n".as_slice(), b"Sentence.".as_slice()),
        (b"Sentence.\n \t\n LeDe. ".as_slice(), b"Sentence.".as_slice()),
    ] {
        let mut d = restored();
        running(&mut d, TIER_TASK, BEFORE);
        // A landing made while the agent runs belongs to a later brief.
        let facts = d.project_facts.get_mut(&PROJECT).unwrap();
        facts.landed = 4;
        facts.main = 3;
        let out = status_heard(&mut d, TIER_TASK, Some(report));
        let row = d.person_briefs.get(&(PARTY, PROJECT)).unwrap();
        assert_eq!(
            row.brief,
            Some(Brief {
                points: Box::new([first.into()]),
                tones: Box::new([PointTone::None]),
                purposes: Box::default(),
                at: env().wall,
                landed: 3,
                findings: None,
                main: 2
            })
        );
        assert_eq!(row.running, None);
        assert!(out.contains(&marked()));
        assert!(out.contains(&Request::Save {
            record: Stored::PersonBrief(row.clone()),
            release: None,
            read_afresh: None
        }));
    }
    let first = "é".repeat(BRIEF_POINT_BYTES);
    let report = skein_lib::bytes::concat(&[first.as_bytes(), b"\n\nNot kept"]);
    let saved = parsed(&report);
    let fitted = alloc::format!("{}...", "é".repeat(58));
    assert_eq!(saved.points.as_ref(), [Box::from(fitted.as_bytes())]);
    assert!(saved.purposes.is_empty());
    core::str::from_utf8(&saved.points[0]).expect("point is UTF-8");
}
#[test]
fn a_report_without_a_point_saves_no_brief() {
    for report in
        [b"".as_slice(), b" \n\t\n ", b" \n\nNo first paragraph", b"  Progress: \n- Sign-in: #900", b"- landed:"]
    {
        let mut d = restored();
        running(&mut d, TIER_TASK, BEFORE);
        d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().unpaid = Some(BEFORE);
        let out = status_heard(&mut d, TIER_TASK, Some(report));
        let row = d.person_briefs.get(&(PARTY, PROJECT)).unwrap();
        assert_eq!((row.brief.as_ref(), row.running.as_ref(), row.unpaid), (None, None, None));
        assert_eq!(out.len(), 2, "save the cleared run and mark status");
    }
}
#[test]
fn a_failed_run_saves_nothing_and_asks_nobody() {
    let mut d = restored();
    d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(brief(BEFORE, 2));
    running(&mut d, TIER_TASK, BEFORE);
    let out = status_heard(&mut d, TIER_TASK, None);
    assert_eq!(d.person_briefs.get(&(PARTY, PROJECT)).unwrap().brief, Some(brief(BEFORE, 2)));
    assert_eq!(d.person_briefs.get(&(PARTY, PROJECT)).unwrap().running, None);
    assert_eq!(out.len(), 2);
    running(&mut d, TIER_TASK, BEFORE);
    let out = outputs(&mut d, Event::StatusRefused { project: PROJECT, party: PARTY });
    assert_eq!(d.person_briefs.get(&(PARTY, PROJECT)).unwrap().running, None);
    assert_eq!(out.len(), 2);
}
#[test]
fn a_late_result_is_dropped() {
    let mut d = restored();
    running(&mut d, TIER_TASK, BEFORE);
    look(&mut d, PARTY, after(3601));
    let expected = d.person_briefs.get(&(PARTY, PROJECT)).unwrap().clone();
    assert!(status_heard(&mut d, TIER_TASK, Some(b"Late report")).is_empty());
    assert_eq!(d.person_briefs.get(&(PARTY, PROJECT)), Some(&expected));
}
#[test]
fn turning_the_status_agent_off_hides_an_in_flight_run_but_saves_its_report() {
    let mut d = restored();
    let began = after(1800);
    assert!(asks_run(look(&mut d, PARTY, began)).is_some());
    outputs_at(&mut d, began, Event::StatusTask { project: PROJECT, party: PARTY, task: TIER_TASK });
    // Even a retained pending decision must not be projected while off.
    d.looked.get_mut(&(PARTY, PROJECT)).unwrap().brief_deferred = Some(true);
    assert_brief_activity(&view_at(&d, PARTY, began), true, Some(began));

    set_status_agent(&mut d, 3, false);
    assert_eq!(d.status_owner(TIER_TASK), Some((PARTY, PROJECT)));
    let shown = view_at(&d, PARTY, began);
    assert!(!shown.status_agent);
    assert_brief_activity(&shown, false, None);

    let heard_at = after(1801);
    let out = outputs_at(&mut d, heard_at, Event::StatusHeard { task: TIER_TASK, report: Some(REPORT_POINT.into()) });
    let row = d.person_brief(PARTY, PROJECT).unwrap();
    let brief = row.brief.as_ref().expect("the report was saved while off");
    assert_eq!((brief.points[0].as_ref(), brief.at, brief.main), (REPORT_POINT, heard_at, 3));
    assert!(row.running.is_none());
    assert_eq!(
        out.as_ref(),
        [Request::Save { record: Stored::PersonBrief(row.clone()), release: None, read_afresh: None }, marked(),]
    );
    let shown = view_at(&d, PARTY, heard_at);
    assert!(!shown.status_agent);
    assert_eq!(shown.brief.as_ref(), Some(brief));
    assert_brief_activity(&shown, false, None);
}

#[test]
fn a_restored_run_is_still_in_flight() {
    let mut d = restored();
    let row = PersonBrief {
        running: Some(StatusRunning { task: Some(TIER_TASK), landed: 3, since: BEFORE, findings: None, main: 3 }),
        ..person(PARTY, PROJECT)
    };
    restore(&mut d, &env(), Stored::PersonBrief(row));
    assert!(asks_run(look(&mut d, PARTY, after(1800))).is_none());
    status_heard(&mut d, TIER_TASK, Some(b"Restored report"));
    assert_eq!(view(&d, PARTY).brief.unwrap().points[0].as_ref(), b"Restored report");
}
fn signed(person: u64) -> SignOff {
    SignOff { person, head: HEAD, at: BEFORE }
}
fn signed_landing(task: u64, at: Wall, people: &[u64]) -> LoggedLanding {
    let mut signers = List::uncapped();
    for person in people {
        signers.push(signed(*person)).unwrap();
    }
    LoggedLanding {
        checks: None,
        tiers: Box::new([]),
        commit: HEAD,
        branch: b"main".as_slice().into(),
        at,
        changes: Box::new([LoggedChange {
            work: None,
            fixes: Box::new([]),
            goal: None,
            milestone: None,
            person: None,
            goal_title: None,
            draft: None,
            task,
            pull: None,
            title: b"Refund amounts round half to even.".as_slice().into(),
            signed: signers.into_boxed(),
        }]),
    }
}
fn run_words_and_signers(d: &mut Domain) -> (Box<[u8]>, Box<[u64]>) {
    for request in rows(look(d, PARTY, after(7200))) {
        if let Request::StatusRun { words, signers, .. } = request {
            return (words, signers);
        }
    }
    panic!("status run requested")
}
#[test]
#[expect(clippy::disallowed_methods, reason = "this boundary test reads the status specification as UTF-8")]
fn its_words_say_who_signed_each_landing() {
    for (people, suffix) in [
        ([].as_slice(), ""),
        ([4_u64].as_slice(), " (signed by person 4)"),
        ([4, 7].as_slice(), " (signed by person 4 and person 7)"),
        ([4, 7, 9].as_slice(), " (signed by person 4, person 7 and person 9)"),
    ] {
        let mut d = restored();
        restore(
            &mut d,
            &env(),
            Stored::LandingLog(LandingLog {
                attempts: Box::new([]),
                recent_main: None,
                repository: REPO,
                landings: Box::new([signed_landing(812, after(1), people)]),
            }),
        );
        let (words, signers) = run_words_and_signers(&mut d);
        let words = core::str::from_utf8(&words).unwrap();
        assert_eq!(words.lines().last().unwrap(), alloc::format!("- 812: Refund amounts round half to even.{suffix}"));
        assert_eq!(signers.as_ref(), people);
    }
}
#[test]
fn its_signers_are_distinct_in_the_order_the_visible_titles_name_them() {
    let mut d = restored();
    d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(brief(BEFORE, 1));
    let mut landings = List::uncapped();
    for n in 0..23 {
        let people = if n == 22 {
            [7, 4]
        } else if n == 21 {
            [4, 9]
        } else if n >= 3 {
            [9, 7]
        } else {
            [8, 8]
        };
        landings.push(signed_landing(n, after(n), &people)).unwrap();
    }
    let mut restore_env = env();
    restore_env.limits.landings_kept = 24;
    restore(
        &mut d,
        &restore_env,
        Stored::LandingLog(LandingLog {
            attempts: Box::new([]),
            recent_main: None,
            repository: REPO,
            landings: landings.into_boxed(),
        }),
    );
    let mut other = configured_domain(&[]).repositories.get(&REPO).unwrap().clone();
    other.project = PROJECT + 1;
    let other_repository = Repository { forge: REPO.forge, repository: REPO.repository + 1 };
    d.repositories.insert(other_repository, other).unwrap();
    d.landing_logs
        .insert(
            other_repository,
            LandingLog {
                attempts: Box::new([]),
                recent_main: None,
                repository: other_repository,
                landings: Box::new([signed_landing(100, after(100), &[10])]),
            },
        )
        .unwrap();
    let (_, signers) = run_words_and_signers(&mut d);
    assert_eq!(signers.as_ref(), [7, 4, 9]);
}

#[test]
#[expect(clippy::disallowed_methods, reason = "this boundary test reads the status specification as UTF-8")]
fn its_words_say_what_landed_since_the_brief() {
    let mut d = restored();
    d.project_facts.get_mut(&PROJECT).unwrap().landed = 10;
    d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(Brief { main: 0, ..brief(BEFORE, 1) });
    let mut landings = List::with_capacity(24);
    for n in 0_u8..24 {
        let mut title = skein_lib::Writer::new(8);
        title.put(b"Title ").unwrap();
        if n < 10 {
            title.put(b"0").unwrap();
        }
        title.put(skein_lib::Decimal::of(u64::from(n)).as_bytes()).unwrap();
        landings
            .push(LoggedLanding {
                checks: None,
                tiers: Box::new([]),
                commit: [n; 32],
                branch: if n == 22 { b"temper/goal/5".as_slice() } else { b"main".as_slice() }.into(),
                at: after(u64::from(n)),
                changes: Box::new([LoggedChange {
                    work: None,
                    fixes: Box::new([]),
                    goal: if n == 23 { Some(812) } else { None },
                    milestone: None,
                    person: None,
                    goal_title: None,
                    draft: None,
                    signed: Box::new([]),
                    task: u64::from(n),
                    pull: None,
                    title: title.finish(),
                }]),
            })
            .unwrap();
    }
    let landings = landings.into_boxed();
    let mut restore_env = env();
    restore_env.limits.landings_kept = 24;
    restore(
        &mut d,
        &restore_env,
        Stored::LandingLog(LandingLog { attempts: Box::new([]), recent_main: None, repository: REPO, landings }),
    );
    assert_eq!(d.restore_fit_failure(), None);
    tier_run(&mut d, TIER, 1, &[FIRST]);
    let mut failing = List::with_capacity(7);
    for number in 0_u64..7 {
        let mut name = skein_lib::Writer::new(9);
        name.put(b"failing-").unwrap();
        name.put(skein_lib::Decimal::of(number).as_bytes()).unwrap();
        failing.push(name.finish()).unwrap();
    }
    d.tiers.get_mut(&(REPO, Box::from(TIER))).unwrap().record.failing = policy::Failures::Tests(failing.into_boxed());
    tier_run(&mut d, b"many", 1, &[FIRST]);
    d.tiers.get_mut(&(REPO, Box::from(b"many".as_slice()))).unwrap().record.failing = policy::Failures::Many;
    let words = asks_run(look(&mut d, PARTY, after(7200))).unwrap();
    let words = core::str::from_utf8(&words).unwrap();
    assert_eq!(words.lines().next(), Some("Since the last brief: 2 hours; 3 pieces of work landed into main."));
    let mut titles = List::with_capacity(24);
    for line in words.lines() {
        if line.starts_with("- ") {
            titles.push(line).unwrap();
        }
    }
    let titles = titles.as_slice();
    assert_eq!(titles.len(), 20);
    assert_eq!(titles.first().copied(), Some("- 812: Title 23"));
    assert_eq!(titles.last().copied(), Some("- 3: Title 03"));
    assert!(!words.contains("Title 22"), "goal-branch landings are not listed");
    assert!(!words.contains("Title 00"));
    assert!(words.contains("Tier browser: 7 failing tests; failing-0; failing-1; failing-2; failing-3; failing-4"));
    assert!(!words.contains("failing-5"));
    assert!(words.contains("Tier many: many failing tests"));
}

fn run_request(out: Queue<Request>, party: u64) -> Wall {
    for request in rows(out) {
        if let Request::StatusRun { project, party: got, since, .. } = request {
            assert_eq!((got, project), (party, PROJECT));
            return since;
        }
    }
    panic!("party's run requested");
}

#[test]
fn each_partys_sitting_starts_and_hears_its_own_run() {
    let mut d = restored();
    restore(&mut d, &env(), Stored::Looked(look_row(OTHER_PARTY, PROJECT)));
    assert_eq!(run_request(look(&mut d, PARTY, after(1800)), PARTY), Wall::EPOCH);
    outputs(&mut d, Event::StatusTask { project: PROJECT, party: PARTY, task: TIER_TASK });
    assert_eq!(run_request(look(&mut d, OTHER_PARTY, after(1800)), OTHER_PARTY), Wall::EPOCH);
    outputs(&mut d, Event::StatusTask { project: PROJECT, party: OTHER_PARTY, task: SECOND });
    assert_eq!(d.status_owner(TIER_TASK), Some((PARTY, PROJECT)));
    assert_eq!(d.status_owner(SECOND), Some((OTHER_PARTY, PROJECT)));
    status_heard(&mut d, TIER_TASK, Some(b"Two changes landed.\n\nThe queue is clear."));
    assert_eq!(view(&d, PARTY).brief.unwrap().points[0].as_ref(), b"Two changes landed.");
    assert_eq!(view(&d, OTHER_PARTY).brief, None);
    status_heard(&mut d, SECOND, Some(b"B's own brief."));
    assert_eq!(view(&d, OTHER_PARTY).brief.unwrap().points[0].as_ref(), b"B's own brief.");
    assert_eq!(view(&d, PARTY).brief.unwrap().points[0].as_ref(), b"Two changes landed.");
}

#[test]
fn a_recent_brief_stops_only_its_person_and_since_is_their_briefs_wall() {
    let mut d = restored();
    restore(&mut d, &env(), Stored::Looked(look_row(OTHER_PARTY, PROJECT)));
    d.person_briefs.get_mut(&(PARTY, PROJECT)).unwrap().brief = Some(brief(BEFORE, 2));
    assert!(asks_run(look(&mut d, PARTY, after(1800))).is_none());
    assert_eq!(run_request(look(&mut d, OTHER_PARTY, after(1800)), OTHER_PARTY), Wall::EPOCH);
    assert_eq!(run_request(look(&mut d, PARTY, after(3601)), PARTY), BEFORE);
}

#[test]
fn refused_is_unpaid_only_for_its_person_and_any_heard_result_clears_it() {
    for report in [Some(b"Paid brief".as_slice()), None] {
        let mut d = restored();
        running(&mut d, TIER_TASK, BEFORE);
        let out = outputs(&mut d, Event::StatusRefused { project: PROJECT, party: PARTY });
        let row = d.person_briefs.get(&(PARTY, PROJECT)).unwrap();
        assert_eq!(row.running, None);
        assert_eq!(row.unpaid, Some(env().wall));
        assert!(out.contains(&marked()));
        assert!(out.contains(&Request::Save {
            record: Stored::PersonBrief(row.clone()),
            release: None,
            read_afresh: None
        }));
        assert!(view(&d, PARTY).unpaid);
        assert!(!view(&d, OTHER_PARTY).unpaid);
        assert!(asks_run(look(&mut d, PARTY, after(3601))).is_some());
        outputs(&mut d, Event::StatusTask { project: PROJECT, party: PARTY, task: SECOND });
        let out = status_heard(&mut d, SECOND, report);
        assert!(!view(&d, PARTY).unpaid);
        assert_eq!(view(&d, PARTY).brief.is_some(), report.is_some());
        assert!(out.contains(&marked()));
        assert_eq!(d.person_briefs.get(&(PARTY, PROJECT)).unwrap().unpaid, None);
    }
}

#[test]
fn past_the_person_briefs_bound_a_sitting_makes_no_row_or_run() {
    let mut d = status_domain();
    restore(&mut d, &env(), Stored::ProjectFacts(facts(PROJECT, 3)));
    restore(&mut d, &env(), Stored::Looked(look_row(PARTY, PROJECT)));
    for project in 0..LOOKS {
        restore(&mut d, &env(), Stored::PersonBrief(person(OTHER_PARTY, project)));
    }
    let out = rows(look(&mut d, PARTY, after(1800)));
    assert!(!d.person_briefs.contains_key(&(PARTY, PROJECT)));
    assert_eq!(d.person_briefs.len(), LOOKS);
    for request in out {
        assert!(!matches!(request, Request::StatusRun { .. } | Request::Save { record: Stored::PersonBrief(_), .. }));
    }
}
