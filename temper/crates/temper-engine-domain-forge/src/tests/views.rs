use super::*;
use jig_domain_people::ApplicationScope;
use skein_lib::List;
use temper_engine_domain_forge_landing as policy;

mod train_queue;

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one document story checks its setting, retained follow facts and dependencies"
)]
fn follows_document_keeps_the_setting_queue_skips_parity_and_task() {
    use crate::settings::{Asked, Edit, SizedValue, Value};
    let mut d = domain();
    let mut source = adopted();
    source.role = Role::Context;
    source.name = b"vsr".as_slice().into();
    outputs(&mut d, Event::Restore { record: Stored::Repository(source) });
    let mut target = adopted();
    target.provider.repository = 3;
    target.name = b"vsr-rs".as_slice().into();
    outputs(&mut d, Event::Restore { record: Stored::Repository(target) });
    let mut setting = settings::follow();
    setting.source.repository = REPO;
    setting.source.branch = Box::new([]);
    setting.target.repository.repository = 3;
    setting.target.branch = Box::new([]);
    let mut out = Queue::uncapped();
    d.keep_settings(
        &env(),
        1,
        None,
        &[
            Asked {
                kind: 12,
                scope: 5,
                number: 1,
                edit: Edit::Set(SizedValue { value: Value::Follow(setting.clone()), size: 128 }),
            },
            Asked {
                kind: 13,
                scope: 5,
                number: 1,
                edit: Edit::Set(SizedValue {
                    value: Value::Dependency(crate::settings::Dependency { project: 7 }),
                    size: 4,
                }),
            },
        ],
        &mut out,
    );
    let mut saved = d.follow_row(5, 1).unwrap().clone();
    saved.task = Some(71);
    saved.stopped = Some(b"source moved".as_slice().into());
    saved.queue = [
        ([0x21; 32], None, FollowState::NotMade),
        ([0x12; 32], Some(81), FollowState::Held(b"account".as_slice().into())),
    ]
    .map(|(after, change, state)| FollowEntry {
        before: [0; 32],
        after,
        pull: None,
        commits: Box::new([]),
        more_commits: 0,
        files: None,
        more_files: 0,
        change,
        state,
        word: false,
        remake: false,
        notice_owed: false,
    })
    .into();
    saved.skips = Box::new([FollowSkip { after: [0x11; 32], reason: b"outside the port".as_slice().into() }]);
    saved.parity = Some(FollowParity {
        source: [0x10; 32],
        head: [0x31; 32],
        verdict: FollowVerdict::Many,
        run: b"https://forge.example/run/2".as_slice().into(),
    });
    outputs(&mut d, Event::Restore { record: Stored::Follow(saved.clone()) });
    let doc = document(&d, follows_subject(5));
    let Document::Follows(view) = &doc else { panic!("follows document") };
    assert_eq!(view.dependencies.as_ref(), &[DependencyView { number: 1, project: 7 }]);
    let [follow] = view.follows.as_ref() else { panic!("one follow") };
    assert_eq!((view.project, follow.number, follow.lag, follow.task), (5, 1, 2, Some(71)));
    assert_eq!(follow.setting, setting);
    assert_eq!(follow.source.as_ref(), b"org/vsr");
    assert_eq!(follow.target.as_ref(), b"org/vsr-rs");
    assert_eq!(
        (follow.source_branch.as_ref(), follow.target_branch.as_ref()),
        (b"main".as_slice(), b"main".as_slice())
    );
    assert_eq!(follow.entries.len(), saved.queue.len());
    for (entry, saved) in follow.entries.iter().zip(saved.queue.iter()) {
        assert_eq!((entry.after, entry.change, &entry.state), (saved.after, saved.change, &saved.state));
    }
    assert_eq!((&follow.skips, &follow.parity, &follow.stopped), (&saved.skips, &saved.parity, &saved.stopped));
    assert!(doc.owned_bytes() > size_of_val(&doc));
    assert!(d.document(follows_subject(5), ApplicationScope::Project(6), 1, env().wall, &LIMITS).is_none());
    assert!(d.document(follows_subject(5), ApplicationScope::Own, 1, env().wall, &LIMITS).is_none());
    let Document::Follows(empty) =
        d.document(follows_subject(6), ApplicationScope::Project(6), 1, env().wall, &LIMITS).unwrap()
    else {
        panic!("empty document")
    };
    assert!(empty.follows.is_empty());
    let short = Limits { follow_queue: 1, ..LIMITS };
    assert!(d.document(follows_subject(5), ApplicationScope::Project(5), 1, env().wall, &short).is_none());
    let short = Limits { follows: 0, ..LIMITS };
    assert!(d.document(follows_subject(5), ApplicationScope::Project(5), 1, env().wall, &short).is_none());
    let mut marked = false;
    while let Some(request) = out.pop() {
        marked |= matches!(request, Request::Marked { tasks } if tasks.as_ref() == [follows_subject(5)]);
    }
    assert!(marked);
}

fn row(task: u64, phase: policy::Phase) -> LandingRow {
    LandingRow {
        direct: false,
        push: None,
        formed: None,
        read_hold: None,
        gate_hold: None,
        last_event: None,
        turn_since: None,
        step_since: None,
        waiting: None,
        follows: None,
        flake_reruns: Box::new([]),
        room: None,
        job: None,
        landing: policy::Landing {
            last_left: None,
            searched: None,
            round: temper_engine_domain_forge_landing::Round::new(Box::from(b"temper/1/l61".as_slice())),

            task,
            project: 5,
            phase,
            preparation: 1,
            stale_proofs: 2,
            last_prepare: None,
            branch: Box::from(b"main".as_slice()),
            members: Box::new([policy::Member {
                round: None,
                unit: 0,
                branch: Box::from(b"temper/1/l61".as_slice()),
                combined: None,
                settled: None,
                recorded: false,
                told: false,
                judging: false,
                leave_told: false,
                left: None,
                change: fixtures::CHANGE,
                repository: policy::Repository { forge: REPO.forge, repository: REPO.repository },
                pull: Some(1),
                head: Some(fixtures::HEAD),
                base: Some(fixtures::BASE),
                candidate: Some(fixtures::HEAD),
                gates: Box::new([policy::GateProof {
                    proof: policy::Proof::Dispatched { key: [7; 32], try_: 2 },
                    posted: policy::Posted::Pending,
                    faults: 1,
                }]),
                asked: None,
                landed: None,
            }]),
        },
        previous_asks: Box::new([]),
        entries: Box::new([]),
    }
}
fn setup() -> Domain {
    setup_with_limits(&LIMITS)
}
fn setup_with_limits(limits: &Limits) -> Domain {
    let mut d = domain_with_limits(limits);
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut change = fixtures::opening_row();
    change.pull = Some(1);
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(change)) });
    assert!(d.project_landing(
        5,
        temper_engine_domain_forge_change::Way::Turn,
        Box::new([RepositoryGates {
            tiers: Box::new([]),
            repository: REPO,
            gates: Box::new([policy::Gate {
                name: Box::from(b"gate".as_slice()),
                workflow: Box::from(b"gate.yml".as_slice()),
                ignored: Box::new([]),
                blocking: true,
                base: false,
                report: None,
            }])
        }]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        AfterLanding {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            verdict: temper_engine_domain_forge_tiers::Settings {
                retries: 2,
                suspects: temper_engine_domain_forge_tiers::Suspects::Bisect
            },
            bound: Duration::from_millis(7_200_000)
        }
    ));
    d
}
fn document(d: &Domain, task: u64) -> Document {
    d.document(task, ApplicationScope::Project(5), 1, env().wall, &LIMITS).expect("document")
}
fn view(d: &Domain, task: u64) -> LandingView {
    let Document::Landing(view) = document(d, task) else { panic!("landing view") };
    view
}
fn list(d: &Domain, ended: bool) -> LandingsView {
    let Document::Landings(view) = document(d, landings_subject(5, ended)) else { panic!("list view") };
    view
}
#[test]
fn a_landing_view_shows_its_member_gate_and_turn() {
    let mut d = setup();
    let mut prepared = row(61, policy::Phase::Proving);
    let settlement =
        policy::Settlement { earlier: false, count: 3, files: Box::new([Box::from(b"one".as_slice())]), cut: true };
    prepared.landing.members[0].settled = Some(settlement.clone());
    outputs(&mut d, Event::Restore { record: Stored::Landing(prepared) });
    outputs(&mut d, Event::Restore { record: Stored::Landing(row(62, policy::Phase::Turn { at: env().wall })) });
    d.landing.restore_memberships().unwrap();
    let got = view(&d, 61);
    assert_eq!((got.task, got.project, got.turn, got.preparation, got.stale_proofs), (61, 5, Some(62), 1, 2));
    assert_eq!(got.phase, policy::Phase::Proving);
    let member = &got.members[0];
    assert_eq!(
        (member.change, member.pull, member.base, member.candidate),
        (51, Some(1), Some(fixtures::BASE), Some(fixtures::HEAD))
    );
    assert_eq!(member.branch.as_ref(), b"temper/51");
    assert_eq!(member.settled.as_ref(), Some(&settlement));
    assert_eq!(
        member.gates[0],
        LandingGate {
            name: Box::from(b"gate".as_slice()),
            blocking: true,
            key: Some([7; 32]),
            proof: GateProof::Dispatched { attempt: 2, run: None },
            faults: 1
        }
    );
    assert!(d.document(61, ApplicationScope::Project(6), 1, env().wall, &LIMITS).is_none());
}
#[test]
fn a_gate_whose_key_another_landing_dispatched_is_waiting() {
    let mut d = setup();
    outputs(&mut d, Event::Restore { record: Stored::Landing(row(61, policy::Phase::Proving)) });
    d.landing.restore_memberships().unwrap();
    d.landing.rows.get_mut(&61).unwrap().waiting = Some(policy::Awaited::Run { member: 0, gate: 0 });
    let key =
        ReceiptKey { project: 5, repository: REPO, check: Check::Gate(Box::from(b"gate".as_slice())), key: [7; 32] };
    let mut flight = runs::follow();
    flight.task = 62;
    d.landing.flights.insert(key.clone(), flight).unwrap();
    assert_eq!(view(&d, 61).members[0].gates[0].proof, GateProof::Waiting);
    let flight = d.landing.flights.get_mut(&key).unwrap();
    flight.task = 61;
    flight.run = Some(skein_forge::api::Run {
        id: 7,
        number: 3,
        workflow: Box::from(b"gate.yml".as_slice()),
        commit: fixtures::HEAD,
        event: skein_forge::api::Event::Dispatch,
        actor: 1,
        state: skein_forge::api::RunState::Running,
        conclusion: None,
        url: Box::from(b"https://forge.example/run/7".as_slice()),
        created: env().now,
        jobs: Box::new([]),
    });
    assert_eq!(view(&d, 61).members[0].gates[0].proof, GateProof::Dispatched { attempt: 2, run: Some(7) });
    let flight = d.landing.flights.remove(&key).unwrap();
    d.landing.faults.insert((61, 0, 0), flight).unwrap();
    assert_eq!(view(&d, 61).members[0].gates[0].proof, GateProof::Dispatched { attempt: 2, run: Some(7) });
    assert_eq!(view(&d, 61).waits.unwrap().run, Some(3), "the run's number, not its id");
    let receipt = Receipt {
        report: ReceiptReport::Unset,
        base: None,
        jobs: Box::new([]),
        logs: Box::new([]),
        failures: None,
        passed: true,
        candidate: fixtures::HEAD,
        ended: env().wall,
        run: ReceiptRun { id: 7, number: 3, url: Box::from(b"https://forge.example/run/7".as_slice()) },
    };
    d.landing.receipts.insert(key, receipt.clone()).unwrap();
    assert_eq!(view(&d, 61).members[0].gates[0].proof, GateProof::Passed(receipt.run));
}
#[test]
fn landings_list_live_first_then_newest() {
    let mut d = setup();
    for (task, phase) in
        [(61, policy::Phase::Turn { at: env().wall }), (62, policy::Phase::Proving), (63, policy::Phase::Waiting)]
    {
        outputs(&mut d, Event::Restore { record: Stored::Landing(row(task, phase)) });
        d.landing.restore_memberships().unwrap();
    }
    let got = list(&d, false);
    assert_eq!(got.turn, Some(61));
    assert_eq!([got.landings[0].task, got.landings[1].task, got.landings[2].task], [63, 62, 61]);
    assert_eq!(got.landings[0].repositories[0].as_ref(), b"org/repo");
}
#[test]
fn ended_landings_are_listed_only_when_asked() {
    let mut d = setup();
    for (task, phase) in [(61, policy::Phase::Proving), (62, policy::Phase::Cancelled), (63, policy::Phase::Landed)] {
        outputs(&mut d, Event::Restore { record: Stored::Landing(row(task, phase)) });
        d.landing.restore_memberships().unwrap();
    }
    assert_eq!(list(&d, false).landings.len(), 1);
    let all = list(&d, true);
    assert_eq!([all.landings[0].task, all.landings[1].task, all.landings[2].task], [61, 63, 62]);
}
#[test]
fn saving_a_landing_marks_its_subject_and_its_projects_lists() {
    let mut d = setup();
    d.changes.get_mut(&fixtures::CHANGE).expect("landing member").change.way = change::Way::Turn;
    let mut row = row(61, policy::Phase::Waiting);
    row.landing.members[0].gates[0].proof = policy::Proof::Unkeyed;
    let got = outputs(&mut d, Event::Landing { row });
    let mut landing_marked = false;
    let mut member_marked = false;
    for request in &got {
        if let Request::Marked { tasks } = request {
            landing_marked |=
                tasks.as_ref() == [61, landings_subject(5, false), landings_subject(5, true), changes_subject(5)];
            member_marked |= tasks.as_ref() == [fixtures::CHANGE];
        }
    }
    assert!(landing_marked && member_marked);
}

#[test]
fn a_landed_queue_change_is_a_change_document_and_has_no_turn_landing() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.change.state =
        temper_engine_domain_forge_change::State::Landed { merge: fixtures::HEAD, since: Wall::from_nanos(17) };
    row.pending = None;
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    let Document::Change(panel) = document(&d, fixtures::CHANGE) else { panic!("queue change document") };
    assert_eq!(panel.task, fixtures::CHANGE);
    assert_eq!(panel.way, temper_engine_domain_forge_change::Way::Queue);
    assert_eq!(panel.in_landing, None);
    assert_eq!(panel.step, PanelStep::Landed { merge: fixtures::HEAD });
    for ended in [false, true] {
        let panel = list(&d, ended);
        assert_eq!(panel.project, 5);
        assert_eq!(panel.turn, None);
        assert!(panel.landings.is_empty());
    }
    assert!(d.document(fixtures::CHANGE, ApplicationScope::Project(6), 1, env().wall, &LIMITS).is_none());
}

#[test]
fn dismissed_is_each_watchers_own_rows() {
    let mut d = domain();
    for (party, project) in [(1, 7), (2, 9), (1, 3)] {
        outputs(&mut d, Event::Restore { record: Stored::Dismissed { party, what: PersonFact::ToBegin { project } } });
    }
    for (party, projects) in [(1, [3, 7].as_slice()), (2, [9].as_slice()), (3, [].as_slice())] {
        let mut rows = List::with_capacity(2);
        for project in projects {
            rows.push(PersonFact::ToBegin { project: *project }).unwrap();
        }
        let rows = rows.into_boxed();
        let expected = Document::Dismissals(rows);
        assert_eq!(
            d.document(DISMISSED_SUBJECT, ApplicationScope::Own, party, env().wall, &LIMITS),
            Some(expected.clone())
        );
        assert_eq!(expected.owned_bytes(), size_of::<Document>() + size_of::<PersonFact>() * d.dismissals(party).len());
    }
}

#[test]
fn the_own_scope_answers_no_other_subject() {
    let d = setup();
    for subject in [0, fixtures::CHANGE, landings_subject(5, false)] {
        assert_eq!(d.document(subject, ApplicationScope::Own, 1, env().wall, &LIMITS), None);
    }
    for scope in [ApplicationScope::Project(5), ApplicationScope::Deployment] {
        assert_eq!(d.document(DISMISSED_SUBJECT, scope, 1, env().wall, &LIMITS), None);
    }
}

// Whole queues and retained titles (temper/docs/design/domain/forge/queues.md).
use temper_engine_domain_forge_change as change;
const PROJECT: u32 = 5;
const SECOND: u64 = fixtures::CHANGE + 1;
const THIRD: u64 = SECOND + 1;
const FOURTH: u64 = THIRD + 1;
const OTHER_REPO: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 3 };
const TITLE: &[u8] = b"Small fix";

fn queued(task: u64, priority: i32, seconds: u64) -> ChangeRow {
    let mut row = fixtures::opening_row();
    row.task = task;
    row.change.task = task;
    row.priority = priority;
    row.change.state = change::State::Queued {
        head: fixtures::HEAD,
        ready_since: Wall::from_nanos(seconds.checked_mul(1_000_000_000).expect("fixture seconds")),
    };
    row.change.ready_since = Some(Wall::from_nanos(seconds.checked_mul(1_000_000_000).expect("fixture seconds")));
    row.pending = None;
    row
}
fn changes_setup(rows: &[(u64, i32, u64)]) -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    for (task, priority, seconds) in rows {
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(queued(*task, *priority, *seconds))) });
    }
    d
}
fn changes_with_second_repository_as_home(home_branch: &[u8]) -> Domain {
    let mut d = domain();
    for repository in [
        Repository { home: false, ..adopted() },
        Repository { provider: OTHER_REPO, landing: home_branch.into(), ..adopted() },
    ] {
        outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
    }
    d
}
fn changes(d: &Domain) -> ChangesView {
    let Document::Changes(view) = document(d, changes_subject(PROJECT)) else { panic!("changes document") };
    view
}
const EARLY: Wall = Wall::from_nanos(10);
const LATE: Wall = Wall::from_nanos(20);
const PRODUCING: change::State = change::State::Producing { requested: false };

fn attending_change(task: u64, state: change::State, since: Wall) -> ChangeRow {
    let mut row = fixtures::opening_row();
    row.task = task;
    row.change.task = task;
    row.change.state = state;
    row.change.since = since;
    row.pending = None;
    row.effect = change::EffectResult::None;
    row
}

fn held(since: Wall) -> change::State {
    change::State::Held { hold: change::Hold::new(change::Cause::Repairs, since), was: Box::new(PRODUCING) }
}

fn marks_changes(out: &Queue<Request>) -> bool {
    for request in out {
        if let Request::Marked { tasks } = request
            && tasks.contains(&changes_subject(PROJECT))
        {
            return true;
        }
    }
    false
}

#[test]
fn saving_a_hold_and_releasing_it_marks_changes() {
    use temper_client_protocol_wire::v1 as w;
    let mut d = changes_setup(&[]);
    let task = fixtures::CHANGE;
    let row = attending_change(task, held(EARLY), LATE);
    let mut out = Queue::uncapped();
    d.changes.insert(task, row.clone()).unwrap();
    domain::save_change(&mut d, &mut out, row);
    assert!(marks_changes(&out));
    assert_eq!(
        changes(&d).attending.as_ref(),
        &[ChangesAttending {
            task,
            title: TITLE.into(),
            since: EARLY,
            attention: w::Attention::ForgeHeld(w::AttentionForgeHeld {
                since: EARLY.as_nanos(),
                hold: w::Hold::Repairs
            }),
        }]
    );

    let mut out = Queue::uncapped();
    step(&mut d, &env(), Event::ReleaseChange { task, release: None }, &mut out);
    assert!(marks_changes(&out));
    assert!(changes(&d).attending.is_empty());
}

#[test]
fn changes_list_ci_repairs_but_not_gating_or_producing() {
    use temper_client_protocol_wire::v1 as w;
    let mut d = changes_setup(&[]);
    let task = fixtures::CHANGE;
    for (task, state) in [
        (task, change::State::Repairing { why: change::Repair::Ci, requested: false }),
        (
            SECOND,
            change::State::Repairing { why: change::Repair::TemperDir { head: fixtures::HEAD }, requested: false },
        ),
        (THIRD, PRODUCING),
    ] {
        let row = attending_change(task, state, LATE);
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    }
    assert_eq!(
        changes(&d).attending.as_ref(),
        &[ChangesAttending {
            task,
            title: TITLE.into(),
            since: LATE,
            attention: w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci }),
        }]
    );
}

#[test]
fn held_changes_order_by_hold_start_then_task() {
    let mut d = changes_setup(&[]);
    for (task, since) in [(fixtures::CHANGE, LATE), (THIRD, EARLY), (SECOND, EARLY)] {
        let row = attending_change(task, held(since), LATE);
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    }
    let view = changes(&d);
    let mut order = List::with_capacity(3);
    for row in &view.attending {
        order.push(row.task).unwrap();
    }
    assert_eq!(order.as_slice(), [SECOND, THIRD, fixtures::CHANGE]);
}

fn tasks(view: &ChangesView) -> Box<[u64]> {
    let mut tasks = List::with_capacity(LIMITS.changes_rows);
    for queue in &view.queues {
        for row in &queue.changes {
            tasks.push(row.task).unwrap();
        }
    }
    tasks.into_boxed()
}
fn logged(task: u64, commit: u8, at: u64, branch: &[u8]) -> LoggedLanding {
    LoggedLanding {
        checks: None,
        tiers: Box::new([]),
        commit: [commit; 32],
        branch: Box::from(branch),
        at: Wall::from_nanos(at),
        changes: Box::new([LoggedChange {
            work: None,
            fixes: Box::new([]),
            goal: None,
            milestone: None,
            person: None,
            goal_title: None,
            draft: None,
            signed: Box::new([]),
            task,
            pull: None,
            title: Box::from(TITLE),
        }]),
    }
}
fn log(d: &mut Domain, repository: skein_forge::api::Repository, landings: Box<[LoggedLanding]>) {
    outputs(
        d,
        Event::Restore {
            record: Stored::LandingLog(LandingLog { attempts: Box::new([]), recent_main: None, repository, landings }),
        },
    );
}
fn marked(out: &[Request]) -> bool {
    for request in out {
        if let Request::Marked { tasks } = request
            && tasks.contains(&changes_subject(PROJECT))
            && tasks.contains(&APPROVALS_SUBJECT)
        {
            return true;
        }
    }
    false
}
fn queue_marked(out: &Queue<Request>) -> bool {
    for request in out {
        if let Request::Marked { tasks } = request
            && tasks.contains(&changes_subject(PROJECT))
            && tasks.contains(&APPROVALS_SUBJECT)
        {
            return true;
        }
    }
    false
}
fn red(d: &mut Domain) {
    outputs(
        d,
        Event::Restore {
            record: Stored::Verification(Verification {
                repository: REPO,
                commit: fixtures::HEAD,
                changes: Box::new([fixtures::CHANGE]),
                tiers: Box::new([TierVerification {
                    tier: Box::from(b"browser".as_slice()),
                    repaired: None,
                    verdict: Some(TierVerdict {
                        run: 1,
                        blame: temper_engine_domain_forge_tiers::Blame::Suspect(
                            temper_engine_domain_forge_tiers::Failures::Many,
                        ),
                    }),
                }]),
            }),
        },
    );
}
#[test]
fn changes_document_lists_a_queue_in_order() {
    let d =
        changes_setup(&[(fixtures::CHANGE, 9_i32, 95), (SECOND, 1_i32, 96), (THIRD, 9_i32, 90), (FOURTH, 20_i32, 60)]);
    let got = changes(&d);
    assert_eq!(tasks(&got).as_ref(), &[FOURTH, SECOND, THIRD, fixtures::CHANGE]);
    assert_eq!(got.queues[0].branch.as_ref(), b"main");
    assert_eq!(got.queues[0].changes[0].title.as_ref(), TITLE);
    assert_eq!(got.queues[0].changes[0].ready_since, Wall::from_nanos(60_000_000_000));
    assert_eq!(got.queues[0].changes[0].checks_since, Some(env().wall));
    for row in &got.queues[0].changes[1..] {
        assert_eq!(row.checks_since, None);
    }
}
#[test]
fn changes_document_says_a_red_with_nothing_queued() {
    let mut d = changes_setup(&[]);
    let mut row = fixtures::opening_row();
    row.change.state = change::State::Red { merge: fixtures::HEAD, since: env().wall };
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    red(&mut d);
    let got = changes(&d);
    assert_eq!(got.landing.as_ref(), b"main");
    assert_eq!(got.queues.len(), 1);
    assert!(got.queues[0].red);
    assert!(got.queues[0].changes.is_empty());
    d.verifications.get_mut(&(REPO, fixtures::HEAD)).unwrap().tiers[0].repaired =
        Some(TierRepair { run: 2, tip: fixtures::BASE, by: None });
    assert!(changes(&d).queues.is_empty());
    d.changes.get_mut(&fixtures::CHANGE).unwrap().change.state = change::State::Producing { requested: false };
    d.changes.get_mut(&fixtures::CHANGE).unwrap().base_repair = true;
    assert!(changes(&d).queues[0].red);
}
#[test]
fn changes_document_cuts_and_counts() {
    let mut d = changes_setup(&[(fixtures::CHANGE, 0_i32, 90), (SECOND, 0_i32, 91), (THIRD, 0_i32, 92)]);
    d.changes.get_mut(&THIRD).unwrap().base = Box::from(b"next".as_slice());
    log(&mut d, REPO, Box::new([logged(fixtures::CHANGE, 1, 1, b"main"), logged(SECOND, 2, 2, b"next")]));
    let limits = Limits { changes_rows: 1, changes_landed: 1, ..LIMITS };
    let Some(Document::Changes(got)) =
        d.document(changes_subject(PROJECT), ApplicationScope::Project(PROJECT), 1, env().wall, &limits)
    else {
        panic!("bounded changes")
    };
    assert_eq!(tasks(&got).as_ref(), &[fixtures::CHANGE]);
    assert_eq!((got.more, got.landed_more), (2, 1));
    assert_eq!(got.queues.len(), 2);
    assert!(got.queues[1].changes.is_empty());
    assert_eq!(got.landed.len(), 1);
    assert_eq!(got.landed[0].task, SECOND);
    assert_eq!(got.landing.as_ref(), b"main");
}
#[test]
fn changes_document_lists_landed_newest_first_across_repositories() {
    let mut d = changes_with_second_repository_as_home(b"trunk");
    log(&mut d, REPO, Box::new([logged(fixtures::CHANGE, 2, 1, b"old"), logged(THIRD, 3, 3, b"main")]));
    log(&mut d, OTHER_REPO, Box::new([logged(SECOND, 1, 2, b"middle"), logged(FOURTH, 1, 3, b"trunk")]));
    let got = changes(&d);
    assert_eq!(
        [got.landed[0].task, got.landed[1].task, got.landed[2].task, got.landed[3].task],
        [THIRD, FOURTH, SECOND, fixtures::CHANGE]
    );
    assert_eq!(got.landing.as_ref(), b"main");
    for row in &got.landed {
        assert_eq!(row.title.as_ref(), TITLE);
    }
}
#[test]
fn changes_names_main_when_a_goal_landed_more_recently() {
    let mut d = changes_setup(&[]);
    log(
        &mut d,
        REPO,
        Box::new([
            logged(fixtures::CHANGE, 1, EARLY.as_nanos(), b"main"),
            logged(SECOND, 2, LATE.as_nanos(), b"goal/7"),
        ]),
    );
    assert_eq!(changes(&d).landing.as_ref(), b"main");
}

#[test]
fn changes_names_the_home_branch_after_only_goal_landings() {
    const HOME_BRANCH: &[u8] = b"staging";
    let mut d = changes_with_second_repository_as_home(HOME_BRANCH);
    log(&mut d, REPO, Box::new([logged(fixtures::CHANGE, 1, LATE.as_nanos(), b"goal/7")]));
    assert_eq!(changes(&d).landing.as_ref(), HOME_BRANCH);
}

#[test]
fn changes_document_keeps_to_its_project() {
    let mut d = changes_setup(&[(fixtures::CHANGE, 0_i32, 90)]);
    let mut repository = adopted();
    repository.provider = OTHER_REPO;
    repository.project = PROJECT + 1;
    outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
    let mut row = queued(SECOND, -10_i32, 50);
    row.repository = OTHER_REPO;
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    log(&mut d, OTHER_REPO, Box::new([logged(SECOND, 1, 5, b"private")]));
    assert_eq!(tasks(&changes(&d)).as_ref(), &[fixtures::CHANGE]);
    assert!(changes(&d).landed.is_empty());
    assert_eq!(
        d.document(changes_subject(PROJECT + 1), ApplicationScope::Project(PROJECT), 1, env().wall, &LIMITS),
        None
    );
}
#[test]
fn changes_marks_queue_entry_and_priority_moves() {
    let mut d = changes_setup(&[]);
    assert!(marked(&outputs(&mut d, Event::Change { row: queued(fixtures::CHANGE, 0_i32, 90) })));
    let mut out = Queue::uncapped();
    d.priority(&env(), fixtures::CHANGE, -10, &mut out);
    assert!(queue_marked(&out));
    outputs(
        &mut d,
        Event::Delegated {
            task: fixtures::CHANGE,
            child: 90,
            kind: change::Delegate::Produce,
            close_at: None,
            recipe: None,
        },
    );
    assert!(marked(&outputs(&mut d, Event::DelegateRefused { task: fixtures::CHANGE, child: 90 })));
}
#[test]
fn changes_marks_the_owners_and_base_repairs_steps() {
    for (owner, repair) in [(true, false), (false, true)] {
        let mut d = changes_setup(&[(fixtures::CHANGE, 0_i32, 90)]);
        let mut row = d.changes.get(&fixtures::CHANGE).unwrap().clone();
        row.change.owns_turn = owner;
        row.base_repair = repair;
        let mut out = Queue::uncapped();
        domain::save_change(&mut d, &mut out, row);
        assert!(queue_marked(&out));
    }
}
#[test]
fn changes_marks_each_logged_merge() {
    let mut d = changes_setup(&[(fixtures::CHANGE, 0_i32, 90)]);
    let mut out = Queue::uncapped();
    landing_log::landed(&mut d, env().wall, fixtures::HEAD, fixtures::CHANGE, Box::new([]), &mut out);
    assert!(queue_marked(&out));
}
#[test]
fn changes_marks_a_verifications_save_and_erasure() {
    let mut d = setup();
    // setup's configured gate is independent of a followed tier.
    d.project_landing(
        PROJECT,
        change::Way::Queue,
        Box::new([RepositoryGates {
            repository: REPO,
            gates: Box::new([]),
            tiers: Box::new([Tier {
                name: Box::from(b"browser".as_slice()),
                workflow: Box::from(b"browser.yml".as_slice()),
                follows: Follows::Landing,
                ignored: Box::new([]),
                artifact: Box::from(b"tests".as_slice()),
                format: temper_engine_domain_forge_tiers::Format::Lines,
                results: None,
                span: None,
                description: Box::default(),
            }]),
        }]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        AfterLanding {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            verdict: temper_engine_domain_forge_tiers::Settings {
                retries: 2,
                suspects: temper_engine_domain_forge_tiers::Suspects::Bisect,
            },
            bound: Duration::from_secs(60),
        },
    );
    let mut out = Queue::uncapped();
    verification::landed(&mut d, fixtures::HEAD, fixtures::CHANGE, &mut out);
    assert!(queue_marked(&out));
    let mut out = Queue::uncapped();
    let verdict = temper_engine_domain_forge_tiers::Verdict {
        number: 1,
        tip: fixtures::HEAD,
        key: [7; 32],
        failing: temper_engine_domain_forge_tiers::Failures::Many,
        landings: Box::new([temper_engine_domain_forge_tiers::Blame::Owns(
            temper_engine_domain_forge_tiers::Failures::Many,
        )]),
        flakes: Box::new([]),
    };
    verification::judged(
        &mut d,
        REPO,
        b"browser",
        &verdict,
        &[temper_engine_domain_forge_tiers::Landing { commit: fixtures::HEAD, key: [7; 32] }],
        None,
        None,
        &mut out,
    );
    assert!(queue_marked(&out));
    assert!(changes(&d).queues[0].red);
    let mut out = Queue::uncapped();
    let verdict = temper_engine_domain_forge_tiers::Verdict {
        number: 2,
        tip: fixtures::BASE,
        key: [8; 32],
        failing: temper_engine_domain_forge_tiers::Failures::Tests(Box::new([])),
        landings: Box::new([]),
        flakes: Box::new([]),
    };
    verification::judged(&mut d, REPO, b"browser", &verdict, &[], None, None, &mut out);
    assert!(queue_marked(&out));
    assert!(changes(&d).queues.is_empty());
    let mut out = Queue::uncapped();
    verification::released(&mut d, fixtures::CHANGE, &mut out);
    assert!(queue_marked(&out));
}
#[test]
fn changes_owned_bytes_charges_every_field() {
    use temper_client_protocol_wire::v1 as w;
    const HOLD_REASON: &[u8] = b"No branch permission";
    const GOAL_TITLE: &[u8] = b"A goal";
    const STRINGS: usize = 4 + 4 + 4 + TITLE.len() * 5 + HOLD_REASON.len() + GOAL_TITLE.len();
    let view = ChangesView {
        catching_up: None,
        landed_default: Box::new([ChangesLanded {
            work: None,
            goal: None,
            chat: None,
            milestone: None,
            signed: Box::new([]),
            task: THIRD,
            title: Box::from(TITLE),
            at: env().wall,
            commit: [0xab; 32],
            default_branch: true,
        }]),
        landed_default_more: 0,
        landed_signoffs: None,
        project: PROJECT,
        landing: Box::from(b"main".as_slice()),
        more: 3,
        landed_more: 4,
        queues: Box::new([ChangesQueue {
            batch: Box::new([ChangesQueued {
                goal: Some(ChangeFrom { task: THIRD, title: GOAL_TITLE.into() }),
                chat: None,
                milestone: None,
                task: SECOND,
                title: TITLE.into(),
                ready_since: EARLY,
                checks_since: None,
            }]),
            waiting: 0,
            home: false,
            way: change::Way::Queue,
            in_flight: None,
            repository: Box::from(b"repo".as_slice()),
            branch: Box::from(b"next".as_slice()),
            red: true,
            changes: Box::new([ChangesQueued {
                goal: None,
                chat: None,
                milestone: None,
                task: fixtures::CHANGE,
                title: Box::from(TITLE),
                ready_since: env().wall,
                checks_since: Some(env().wall),
            }]),
        }]),
        landed: Box::new([ChangesLanded {
            work: None,
            goal: None,
            chat: None,
            milestone: None,
            signed: Box::new([]),
            commit: [0xab; 32],
            default_branch: true,
            task: SECOND,
            title: Box::from(TITLE),
            at: env().wall,
        }]),
        attending: Box::new([ChangesAttending {
            task: FOURTH,
            title: TITLE.into(),
            since: EARLY,
            attention: w::Attention::ForgeHeld(w::AttentionForgeHeld {
                since: EARLY.as_nanos(),
                hold: w::Hold::Authority(w::AuthorityHold { reason: HOLD_REASON.into() }),
            }),
        }]),
        attending_more: 0,
    };
    assert_eq!(
        Document::Changes(view).owned_bytes(),
        size_of::<Document>()
            + size_of::<ChangesQueue>()
            + 2 * size_of::<ChangesQueued>()
            + 2 * size_of::<ChangesLanded>()
            + size_of::<ChangesAttending>()
            + STRINGS
    );
}
#[test]
fn changes_limits_accept_the_bounds_and_refuse_outside() {
    for count in [1, 32] {
        assert!(valid(&Limits { changes_rows: count, changes_landed: count, ..LIMITS }));
    }
    for count in [0, 33] {
        assert!(!valid(&Limits { changes_rows: count, ..LIMITS }));
        assert!(!valid(&Limits { changes_landed: count, ..LIMITS }));
    }
    for (count, accepted) in [(0, false), (1, true), (256, true), (257, false)] {
        assert_eq!(valid(&Limits { changes_landed_default: count, ..LIMITS }), accepted);
    }
}

#[test]
fn changes_history_marks_the_adopted_landing_not_the_forge_default() {
    let mut d = changes_setup(&[]);
    d.repositories.get_mut(&REPO).unwrap().landing = b"staging".as_slice().into();
    assert_eq!(changes(&d).landing.as_ref(), b"staging", "the empty panel names the landing");
    log(&mut d, REPO, Box::new([logged(10, 10, 10, b"staging"), logged(20, 20, 20, b"main")]));
    let got = changes(&d);
    assert_eq!(got.landed.len(), 2);
    assert_eq!((got.landed[0].task, got.landed[0].default_branch), (20, false));
    assert_eq!((got.landed[1].task, got.landed[1].default_branch), (10, true));
    assert_eq!(got.landed_default.as_ref(), &[got.landed[1].clone()]);
}

#[test]
fn changes_history_keeps_default_landings_apart_with_their_commit_and_branch_kind() {
    let mut d = changes_setup(&[]);
    let mut repository = adopted();
    repository.provider = OTHER_REPO;
    repository.home = false;
    repository.landing = b"trunk".as_slice().into();
    outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
    let mut outside = logged(90, 90, 90, b"main");
    outside.changes = Box::new([]);
    log(
        &mut d,
        REPO,
        Box::new([
            logged(10, 10, 10, b"main"),
            logged(20, 20, 20, b"main"),
            logged(30, 30, 30, b"goal/7"),
            logged(40, 40, 40, b"goal/7"),
            logged(50, 50, 50, b"goal/7"),
            outside,
        ]),
    );
    log(&mut d, OTHER_REPO, Box::new([logged(25, 25, 25, b"trunk")]));
    let limits = Limits { changes_landed: 2, changes_landed_default: 2, ..LIMITS };
    let Document::Changes(got) =
        d.document(changes_subject(PROJECT), ApplicationScope::Project(PROJECT), 1, env().wall, &limits).unwrap()
    else {
        panic!("changes")
    };
    assert_eq!(
        got.landed.as_ref(),
        &[
            ChangesLanded {
                work: None,
                goal: None,
                chat: None,
                milestone: None,
                signed: Box::new([]),
                task: 50,
                title: TITLE.into(),
                at: Wall::from_nanos(50),
                commit: [50; 32],
                default_branch: false
            },
            ChangesLanded {
                work: None,
                goal: None,
                chat: None,
                milestone: None,
                signed: Box::new([]),
                task: 40,
                title: TITLE.into(),
                at: Wall::from_nanos(40),
                commit: [40; 32],
                default_branch: false
            },
        ]
    );
    assert_eq!(got.landed_more, 4);
    assert_eq!(
        got.landed_default.as_ref(),
        &[
            ChangesLanded {
                work: None,
                goal: None,
                chat: None,
                milestone: None,
                signed: Box::new([]),
                task: 25,
                title: TITLE.into(),
                at: Wall::from_nanos(25),
                commit: [25; 32],
                default_branch: true
            },
            ChangesLanded {
                work: None,
                goal: None,
                chat: None,
                milestone: None,
                signed: Box::new([]),
                task: 20,
                title: TITLE.into(),
                at: Wall::from_nanos(20),
                commit: [20; 32],
                default_branch: true
            },
        ]
    );
    assert_eq!(got.landed_default_more, 1);
    assert_eq!(got.landing.as_ref(), b"main", "a push without changes still names the latest branch");
}

#[test]
fn signoff_history_keeps_older_main_members_and_counts_its_cut() {
    const DAY: u64 = 86_400_000_000_000;
    const NOW: u64 = 10 * DAY;
    const SIGNER: u64 = 31;
    const OTHER_SIGNER: u64 = 32;
    const SHOWN: u32 = 2;
    let mut d = changes_setup(&[]);
    let mut older_main = logged(SECOND, 2, NOW - 2 * DAY, b"main");
    older_main.changes[0].signed = Box::new([
        SignOff { person: SIGNER, head: [2; 32], at: Wall::EPOCH },
        SignOff { person: OTHER_SIGNER, head: [2; 32], at: Wall::EPOCH },
    ]);
    log(
        &mut d,
        REPO,
        Box::new([
            logged(fixtures::CHANGE, 1, NOW - 3 * DAY, b"main"),
            older_main,
            logged(THIRD, 3, NOW - DAY, b"main"),
            logged(FOURTH, 4, NOW, b"goal/7"),
        ]),
    );
    let limits = Limits { changes_landed: SHOWN, ..LIMITS };
    let got = d.changes_view(PROJECT, Wall::from_nanos(NOW), &limits).unwrap();
    let [goal, main] = got.landed.as_ref() else { panic!("two landings across branches") };
    assert_eq!((goal.task, main.task), (FOURTH, THIRD));
    let [recent] = got.landed_default.as_ref() else { panic!("one recent main landing") };
    assert_eq!(recent.task, THIRD);
    assert_eq!(got.landed_default_more, 0);
    assert_eq!(
        got.landed_signoffs,
        Some(ChangesSignOffHistory {
            rows: Box::new([
                ChangesSignOff { task: THIRD, at: Wall::from_nanos(NOW - DAY), signed: Box::new([]) },
                ChangesSignOff {
                    task: SECOND,
                    at: Wall::from_nanos(NOW - 2 * DAY),
                    signed: Box::new([SIGNER, OTHER_SIGNER]),
                },
            ]),
            more: 1,
        }),
    );
}

#[test]
fn recent_main_survives_goal_branch_churn() {
    const MAIN: u8 = 42;
    let mut d = changes_setup(&[]);
    for (branch, commits) in [(b"main".as_slice(), 1..=MAIN), (b"goal/7", MAIN + 1..=MAIN + 20)] {
        let mut row = fixtures::opening_row();
        row.base = branch.into();
        for number in commits {
            let task = u64::from(number);
            row.task = task;
            row.change.task = task;
            d.changes.insert(task, row.clone()).unwrap();
            landing_log::landed(
                &mut d,
                Wall::from_nanos(task),
                [number; 32],
                task,
                Box::new([]),
                &mut Queue::uncapped(),
            );
            d.changes.remove(&task);
        }
    }
    let got = changes(&d);
    assert_eq!(got.landed.len(), usize::try_from(LIMITS.changes_landed).unwrap());
    for row in &got.landed {
        assert!(!row.default_branch && row.task > u64::from(MAIN));
    }
    assert_eq!(got.landed_default_more, 0);
    assert_eq!(got.landed_default.len(), usize::from(MAIN));
    for (row, number) in got.landed_default.iter().zip((1..=MAIN).rev()) {
        assert_eq!(
            (row.task, row.at, row.commit, row.default_branch),
            (u64::from(number), Wall::from_nanos(u64::from(number)), [number; 32], true)
        );
    }
}

#[test]
fn recent_main_combines_captures_and_eligible_legacy_rows_across_repositories() {
    let mut d = changes_setup(&[]);
    let mut repository = adopted();
    repository.provider = OTHER_REPO;
    repository.home = false;
    repository.landing = b"trunk".as_slice().into();
    outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
    let log_row = LandingLog {
        repository: REPO,
        landings: Box::new([logged(1, 1, 10, b"main"), logged(2, 2, 11, b"main"), logged(3, 3, 12, b"main")]),
        attempts: Box::new([]),
        recent_main: Some(RecentMain {
            branch: b"main".as_slice().into(),
            changes: Box::new([RecentLanding {
                work: None,
                at: Wall::from_nanos(14),
                commit: [3; 32],
                task: 3,
                title: b"captured".as_slice().into(),
                signed: Box::new([]),
            }]),
        }),
    };
    outputs(&mut d, Event::Restore { record: Stored::LandingLog(log_row) });
    // The second repository's log still has the old layout and no capture. Identity is per repository.
    log(&mut d, OTHER_REPO, Box::new([logged(3, 3, 13, b"trunk")]));
    let now = Wall::from_nanos(10 + RECENT_SPAN.as_nanos());
    for count in [2, 3] {
        let limits = Limits { changes_landed_default: count, ..LIMITS };
        let got = d.changes_view(PROJECT, now, &limits).unwrap();
        assert_eq!(got.landed_default.len(), usize::try_from(count).unwrap());
        for (row, (task, at, title)) in
            got.landed_default.iter().zip([(3, 14, b"captured".as_slice()), (3, 13, TITLE), (2, 11, TITLE)])
        {
            assert_eq!((row.task, row.at.as_nanos(), row.title.as_ref()), (task, at, title));
        }
        assert_eq!(got.landed_default_more, 3 - count);
        assert_eq!(got.landed.len(), 4, "general history keeps both layouts' log rows regardless of age");
    }
    d.repositories.get_mut(&REPO).unwrap().landing = b"new-main".as_slice().into();
    let got = d.changes_view(PROJECT, now, &LIMITS).unwrap();
    assert_eq!(got.landed_default.len(), 1);
    assert_eq!(got.landed_default[0].at.as_nanos(), 13);
}

#[test]
fn a_squashed_landing_keeps_its_train_round_and_prefix_judgement_after_landing() {
    let mut d = setup();
    let mut row = row(61, policy::Phase::Landed);
    row.landing.round.pull = Some(7);
    row.landing.round.combined = Some(policy::Combine::Squash);
    row.landing.round.judging = true;
    row.landing.members[0].judging = true;
    row.landing.members[0].combined = Some(policy::Combine::Squash);
    row.landing.members[0].candidate = Some([9; 32]);
    row.landing.members[0].landed = Some([9; 32]);
    let change = d.changes.get_mut(&fixtures::CHANGE).unwrap();
    change.change.way = change::Way::Turn;
    change.change.gates = Box::new([change::Gate {
        number: 3,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Exact,
        eager: false,
    }]);
    change.verdicts = Box::new([
        change::GateReport { revision: 0, number: 3, head: [9; 32], status: change::Status::Passed },
        change::GateReport { revision: 0, number: 3, head: fixtures::HEAD, status: change::Status::Failed },
    ]);
    outputs(&mut d, Event::Restore { record: Stored::Landing(row) });
    d.landing.restore_memberships().unwrap();
    let got = view(&d, 61);
    let train = got.train.unwrap();
    assert_eq!(
        (train.repository, train.owner.as_ref(), train.name.as_ref(), train.branch.as_ref()),
        (REPO, b"org".as_slice(), b"repo".as_slice(), b"main".as_slice())
    );
    assert_eq!(got.round.branch.as_ref(), b"temper/1/l61");
    assert_eq!(
        (got.preparation, got.round.pull, got.round.combined, got.step),
        (1, Some(7), Some(policy::Combine::Squash), LandingStep::Landed)
    );
    let member = &got.members[0];
    assert_eq!(
        (member.head, member.base, member.candidate, member.landed),
        (Some(fixtures::HEAD), Some(fixtures::BASE), Some([9; 32]), Some([9; 32]))
    );
    let judgement = member.judgement.as_ref().unwrap();
    assert_eq!(
        (judgement.prefix, judgement.verdict, judgement.gates[0].verdict),
        ([9; 32], change::Status::Passed, change::Status::Passed)
    );
    let Document::Change(panel) = document(&d, fixtures::CHANGE) else { panic!("change panel") };
    assert_eq!((panel.way, panel.in_landing), (change::Way::Turn, Some(61)));
}

#[test]
fn a_settled_prefix_in_the_landing_view_needs_its_own_clean_verdict() {
    let mut d = setup();
    let mut row = row(61, policy::Phase::Proving);
    let prefix = [9; 32];
    let member = &mut row.landing.members[0];
    member.candidate = Some(prefix);
    member.settled = Some(policy::Settlement { earlier: false, count: 0, files: Box::new([]), cut: false });
    member.judging = true;
    let change = d.changes.get_mut(&fixtures::CHANGE).unwrap();
    change.change.gates = Box::new([change::Gate {
        number: 3,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Clean,
        eager: false,
    }]);
    change.verdicts =
        Box::new([change::GateReport { revision: 0, number: 3, head: fixtures::HEAD, status: change::Status::Passed }]);
    outputs(&mut d, Event::Restore { record: Stored::Landing(row) });
    d.landing.restore_memberships().unwrap();
    let got = view(&d, 61);
    let judgement = got.members[0].judgement.as_ref().unwrap();
    assert_eq!((judgement.prefix, judgement.verdict), (prefix, change::Status::Pending));
}

#[test]
fn turn_changes_are_grouped_by_train_with_the_landing_before_its_waiters() {
    let mut d = setup();
    for (task, base, priority) in [
        (fixtures::CHANGE, b"main".as_slice(), 0_i32),
        (SECOND, b"main", 0_i32),
        (THIRD, b"release", 2_i32),
        (FOURTH, b"release", 1_i32),
    ] {
        let mut row = queued(task, priority, 0);
        row.change.way = change::Way::Turn;
        row.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
        row.change.ready_since = Some(env().wall);
        row.base = base.into();
        row.title = TITLE.into();

        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    }
    let mut landing =
        row(61, policy::Phase::Held { was: Box::new(policy::Phase::Proving), why: policy::Hold::Prepare });
    landing.landing.preparation = 2;
    outputs(&mut d, Event::Restore { record: Stored::Landing(landing) });
    d.landing.restore_memberships().unwrap();
    let got = changes(&d);
    assert_eq!(got.queues.len(), 2);
    let busy = &got.queues[0];
    assert_eq!(
        (busy.repository.as_ref(), busy.branch.as_ref(), busy.way),
        (b"org/repo".as_slice(), b"main".as_slice(), change::Way::Turn)
    );
    let flight = busy.in_flight.as_ref().unwrap();
    assert_eq!((flight.task, flight.member, flight.round, flight.step), (61, fixtures::CHANGE, 2, LandingStep::Held));
    assert!(busy.batch.is_empty(), "the flight has one member");
    assert_eq!(busy.changes.len(), 1);
    assert_eq!(busy.changes[0].task, SECOND);
    assert_eq!(busy.changes[0].checks_since, None);
    let free = &got.queues[1];
    assert_eq!(free.branch.as_ref(), b"release");
    assert_eq!(free.in_flight, None);
    assert!(free.batch.is_empty());
    assert_eq!(free.changes.len(), 2);
    assert_eq!([free.changes[0].task, free.changes[1].task], [FOURTH, THIRD]);
}

fn flight_with_members(tasks: &[u64], departed: Option<u64>) -> ChangesQueue {
    const TRAIN: u64 = 61;
    let size = u32::try_from(tasks.len()).unwrap();
    let limits = Limits { landing_members: size, changes: size.saturating_add(1), ..LIMITS };
    let mut d = setup_with_limits(&limits);
    let mut landing = row(TRAIN, policy::Phase::Proving);
    let first = &landing.landing.members[0];
    let mut members = List::with_capacity(size);
    for &task in tasks {
        let mut change = train_queue::turn_ready(task);
        change.title = TITLE.into();
        train_queue::restore(&mut d, Stored::Change(Box::new(change)), &limits);
        let left = if departed == Some(task) { Some(policy::Leave::Cancelled) } else { None };
        members.push(policy::Member { change: task, left, ..first.clone() }).unwrap();
    }
    landing.landing.members = members.into_boxed();
    train_queue::restore(&mut d, Stored::Landing(landing), &limits);
    d.landing.restore_memberships().unwrap();
    changes(&d).queues[0].clone()
}

#[test]
fn a_train_names_only_members_that_have_not_left() {
    for (departed, first, other) in [(SECOND, fixtures::CHANGE, THIRD), (fixtures::CHANGE, SECOND, THIRD)] {
        let queue = flight_with_members(&[fixtures::CHANGE, SECOND, THIRD], Some(departed));
        let landing = queue.in_flight.unwrap();
        assert_eq!((landing.member, landing.members), (first, 2));
        assert_eq!(
            queue.batch.as_ref(),
            &[ChangesQueued {
                goal: None,
                chat: None,
                milestone: None,
                task: other,
                title: TITLE.into(),
                ready_since: env().wall,
                checks_since: None,
            }]
        );
    }
}

#[test]
fn a_train_names_thirty_two_others_and_counts_all() {
    const VISIBLE_BATCH: usize = 32;
    const MEMBERS: u32 = 34; // The first row, the full batch, and one unnamed member.
    let mut tasks = List::with_capacity(MEMBERS);
    for offset in (0..MEMBERS).rev() {
        tasks.push(fixtures::CHANGE + u64::from(offset)).unwrap();
    }
    let tasks = tasks.as_slice();
    let queue = flight_with_members(tasks, None);
    let landing = queue.in_flight.unwrap();
    assert_eq!((landing.member, u32::from(landing.members)), (tasks[0], MEMBERS));
    assert_eq!(queue.batch.len(), VISIBLE_BATCH);
    for (row, task) in queue.batch.iter().zip(&tasks[1..=VISIBLE_BATCH]) {
        assert_eq!(row.task, *task);
    }
}

#[test]
fn searching_landings_show_the_probe_in_the_landing_and_train() {
    let mut d = setup();
    let mut second_change = queued(SECOND, 0, 0);
    second_change.change.way = change::Way::Turn;
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(second_change)) });
    let mut landing = row(61, policy::Phase::Proving);
    let mut second = landing.landing.members[0].clone();
    second.change = SECOND;
    second.unit = 2;
    second.candidate = Some([9; 32]);
    landing.landing.members = Box::new([landing.landing.members[0].clone(), second]);
    outputs(&mut d, Event::Restore { record: Stored::Landing(landing) });
    d.landing.restore_memberships().unwrap();
    let change = d.changes.get_mut(&fixtures::CHANGE).unwrap();
    change.change.way = change::Way::Turn;
    change.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    change.change.ready_since = Some(env().wall);

    assert_eq!(view(&d, 61).step, LandingStep::Proving, "candidate not red yet");
    d.landing.rows.get_mut(&61).unwrap().landing.round.search =
        Some(policy::Search { tests: policy::SearchTests::Whole, green: 0, red: 2 });
    assert_eq!(view(&d, 61).step, LandingStep::Probing);
    let got = changes(&d);
    let flight = got.queues[0].in_flight.as_ref().unwrap();
    assert_eq!((flight.step, flight.probe), (LandingStep::Probing, Some(fixtures::HEAD)));
    d.landing.rows.get_mut(&61).unwrap().landing.round.search =
        Some(policy::Search { tests: policy::SearchTests::Whole, green: 1, red: 2 });
    assert_eq!(view(&d, 61).step, LandingStep::Proving, "no internal boundary to probe");
    d.landing.rows.get_mut(&61).unwrap().landing.round.ending = Some(policy::RoundEnd::Cut);
    assert_eq!(view(&d, 61).step, LandingStep::Leaving);
}

#[test]
fn searches_by_test_show_bounded_selections_passes_and_the_train_probe() {
    let mut d = setup();
    let configured = &mut d.landing.projects.get_mut(&5).unwrap().1[0].gates;
    let mut unit = configured[0].clone();
    unit.name = b"unit".as_slice().into();
    let mut lint = unit.clone();
    lint.name = b"lint".as_slice().into();
    *configured = Box::new([unit, lint]);
    let mut landing = row(61, policy::Phase::Proving);
    landing.landing.members[0].gates = vec![landing.landing.members[0].gates[0]; 2].into();
    let mut second = landing.landing.members[0].clone();
    second.change = SECOND;
    second.unit = 2;
    second.candidate = Some([9; 32]);
    landing.landing.members = Box::new([landing.landing.members[0].clone(), second]);
    landing.landing.round.search = Some(policy::Search {
        green: 0,
        red: 2,
        tests: policy::SearchTests::ByTest {
            gates: Box::new([
                Some(Box::new([b"crate.a".as_slice().into(), b"crate.b".as_slice().into()])),
                Some(Box::new([
                    b"a".as_slice().into(),
                    b"b".as_slice().into(),
                    b"c".as_slice().into(),
                    b"d".as_slice().into(),
                ])),
            ]),
            probed: Box::new([
                policy::Probed { member: 1, gate: 0, run: 7, passed: true },
                policy::Probed { member: 1, gate: 1, run: 8, passed: true },
            ]),
        },
    });
    let mut second_change = queued(SECOND, 0, 0);
    second_change.change.way = change::Way::Turn;
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(second_change)) });
    outputs(&mut d, Event::Restore { record: Stored::Landing(landing) });
    d.landing.restore_memberships().unwrap();
    let change = d.changes.get_mut(&fixtures::CHANGE).unwrap();
    change.change.way = change::Way::Turn;
    change.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    change.change.ready_since = Some(env().wall);

    let got = view(&d, 61);
    let LandingSearchTests::ByTest { gates, passes } = got.round.search.unwrap().tests else { panic!("by test") };
    assert_eq!(gates.len(), 2);
    assert_eq!((gates[0].gate, gates[0].name.as_ref(), gates[0].count), (0, b"unit".as_slice(), 2));
    assert_eq!(gates[0].ids.as_ref(), &[Box::<[u8]>::from(b"crate.a".as_slice()), b"crate.b".as_slice().into()]);
    assert_eq!((gates[1].gate, gates[1].name.as_ref(), gates[1].count), (1, b"lint".as_slice(), 4));
    assert_eq!(
        gates[1].ids.as_ref(),
        &[Box::<[u8]>::from(b"a".as_slice()), b"b".as_slice().into(), b"c".as_slice().into()]
    );
    assert_eq!(
        passes.as_ref(),
        &[
            SearchPass { member: 1, prefix: fixtures::HEAD, gate: 0, name: b"unit".as_slice().into(), run: 7 },
            SearchPass { member: 1, prefix: fixtures::HEAD, gate: 1, name: b"lint".as_slice().into(), run: 8 },
        ]
    );
    assert_eq!((got.step, got.probe), (LandingStep::ProbingByTest, Some(fixtures::HEAD)));
    let train = changes(&d);
    let flight = train.queues[0].in_flight.as_ref().unwrap();
    assert_eq!((flight.step, flight.probe), (LandingStep::ProbingByTest, Some(fixtures::HEAD)));
    let policy::SearchTests::ByTest { gates, .. } =
        &mut d.landing.rows.get_mut(&61).unwrap().landing.round.search.as_mut().unwrap().tests
    else {
        panic!("by test")
    };
    gates[1] = None;
    let LandingSearchTests::ByTest { gates, .. } = view(&d, 61).round.search.unwrap().tests else { panic!("by test") };
    assert_eq!(gates.len(), 1, "unselected gate omitted");
    for (tests, expected) in [
        (policy::SearchTests::Whole, LandingSearchTests::Whole),
        (policy::SearchTests::WholeAgain, LandingSearchTests::WholeAgain),
    ] {
        d.landing.rows.get_mut(&61).unwrap().landing.round.search.as_mut().unwrap().tests = tests;
        let got = view(&d, 61);
        assert_eq!(got.round.search.unwrap().tests, expected);
        assert_eq!((got.step, got.probe), (LandingStep::Probing, Some(fixtures::HEAD)));
    }
}

#[test]
fn landing_steps_distinguish_prefix_judgement_leaving_and_recording() {
    let mut d = setup();
    let mut landing = row(61, policy::Phase::Proving);
    landing.landing.round.judging = true;
    landing.landing.members[0].judging = true;
    outputs(&mut d, Event::Restore { record: Stored::Landing(landing) });
    d.landing.restore_memberships().unwrap();
    d.changes.get_mut(&fixtures::CHANGE).unwrap().change.gates = Box::new([change::Gate {
        number: 3,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Exact,
        eager: false,
    }]);
    assert_eq!(view(&d, 61).step, LandingStep::Judging);
    assert_eq!(view(&d, 61).members[0].judgement.as_ref().unwrap().verdict, change::Status::Pending);
    d.changes.get_mut(&fixtures::CHANGE).unwrap().verdicts =
        Box::new([change::GateReport { revision: 0, number: 3, head: fixtures::HEAD, status: change::Status::Passed }]);
    assert_eq!(view(&d, 61).step, LandingStep::Proving);
    d.landing.rows.get_mut(&61).unwrap().landing.round.ending = Some(policy::RoundEnd::Stale);
    assert_eq!(view(&d, 61).step, LandingStep::Leaving);
    for why in [
        policy::Leave::Conflict,
        policy::Leave::HeadMoved { head: [8; 32] },
        policy::Leave::Cancelled,
        policy::Leave::Held,
        policy::Leave::Refused { gate: 3 },
        policy::Leave::Failed { gate: 0, run: 7 },
    ] {
        let mut row = d.landing(61).unwrap().clone();
        row.landing.members[0].left = Some(why);
        assert!(d.landing.remember(row).is_some());
        assert_eq!(view(&d, 61).members[0].left, Some(why));
    }
    let landing = &mut d.landing.rows.get_mut(&61).unwrap().landing;
    landing.round.ending = None;
    landing.phase = policy::Phase::Turn { at: env().wall };
    landing.round.combined = Some(policy::Combine::Squash);
    landing.members[0].combined = Some(policy::Combine::Squash);
    landing.members[0].landed = Some(fixtures::HEAD);
    assert_eq!(view(&d, 61).step, LandingStep::Recording);
    d.landing.rows.get_mut(&61).unwrap().landing.round.recorded = true;
    d.landing.rows.get_mut(&61).unwrap().landing.members[0].recorded = true;
    assert_eq!(view(&d, 61).step, LandingStep::Telling);
}

#[test]
fn landing_events_keep_their_time_through_the_steps_row_save() {
    use crate::history::{Departure, InLanding, Line, On, Operation, Step, What};
    let mut d = setup();
    let stale = row(61, policy::Phase::Proving);
    outputs(&mut d, Event::Restore { record: Stored::Landing(stale.clone()) });
    d.landing.restore_memberships().unwrap();
    for (index, what) in [
        What::Formed { members: Box::new([]), place: 1 },
        What::Departed { line: Line::Landing, cause: Departure::Landing(policy::Leave::Cancelled) },
        What::Held { on: On::Landing, reason: Box::new([]), by: None },
        What::Proved { proofs: Box::new([]) },
    ]
    .into_iter()
    .enumerate()
    {
        let wall = Wall::from_nanos(u64::try_from(index).unwrap() + 10);
        let mut out = Queue::uncapped();
        d.write_event(
            wall,
            fixtures::CHANGE,
            Step {
                what,
                landing: Some(InLanding { task: 61, round: 1, unit: 0 }),
                head: None,
                base: None,
                operation: Operation::Own,
                attempt: 0,
                source_at: None,
                destination: None,
            },
            &mut out,
        )
        .unwrap();
        landing::save(&mut d, &env(), stale.clone(), &mut out);
        assert_eq!(d.landing(61).unwrap().last_event, Some(wall));
        let mut kept = false;
        while let Some(request) = out.pop() {
            kept |=
                matches!(request, Request::Save { record: Stored::Landing(row), .. } if row.last_event == Some(wall));
        }
        assert!(kept);
        assert_eq!(list(&d, false).landings[0].last_event, Some(wall));
    }
}
#[test]
fn landing_wait_views_resolve_names_and_list_times() {
    let mut d = setup();
    let mut saved = row(61, policy::Phase::Proving);
    saved.waiting = Some(policy::Awaited::Close);
    saved.last_event = Some(Wall::from_nanos(12));
    outputs(&mut d, Event::Restore { record: Stored::Landing(saved.clone()) });
    d.landing.restore_memberships().unwrap();
    assert_eq!(view(&d, 61).waits.unwrap().on, LandingWaitFor::Close);
    saved.waiting = Some(policy::Awaited::Run { member: 0, gate: 0 });
    outputs(&mut d, Event::Restore { record: Stored::Landing(saved.clone()) });
    d.landing.restore_memberships().unwrap();
    let wait = view(&d, 61).waits.unwrap();
    assert_eq!(
        (wait.on, wait.change, wait.gate.as_deref(), wait.run),
        (LandingWaitFor::Run, Some(51), Some(b"gate".as_slice()), None)
    );
    saved.room = Some(3);
    outputs(&mut d, Event::Restore { record: Stored::Landing(saved.clone()) });
    d.landing.restore_memberships().unwrap();
    assert_eq!(view(&d, 61).waits.unwrap().on, LandingWaitFor::Room);
    saved.room = None;
    saved.waiting = Some(policy::Awaited::Turn);
    outputs(&mut d, Event::Restore { record: Stored::Landing(saved) });
    d.landing.restore_memberships().unwrap();
    let mut holder = row(62, policy::Phase::Turn { at: Wall::EPOCH });
    holder.turn_since = Some(Wall::from_nanos(8));
    outputs(&mut d, Event::Restore { record: Stored::Landing(holder.clone()) });
    d.landing.restore_memberships().unwrap();
    assert_eq!(view(&d, 61).waits.unwrap().landing, Some(62));
    let got = list(&d, false);
    assert_eq!((got.now, got.turn_since), (env().wall, holder.turn_since));
    assert_eq!(
        (got.landings[1].step, got.landings[1].last_event),
        (Some(LandingStep::Proving), Some(Wall::from_nanos(12)))
    );
    holder.landing.phase = policy::Phase::Landed;
    outputs(&mut d, Event::Restore { record: Stored::Landing(holder) });
    d.landing.restore_memberships().unwrap();
    assert_eq!(view(&d, 62).waits, None);
    let ended = list(&d, true);
    assert_eq!((ended.landings[1].step, &ended.landings[1].waits), (None, &None));
}
