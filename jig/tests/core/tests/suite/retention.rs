//! Ended work goes in stages, through the real store (protocol/store/retention.md, 6).
use crate::read_support::request;
use jig_core_world::{
    fixtures::PARTY,
    world::{Setup, World, fixture},
};
use jig_domain_core as core;
use jig_domain_core::engine::{self, Admit};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Duration, Time, Wall};

pub(super) const DAY: u64 = 86_400_000_000_000;
pub(super) fn world(seed: u64, forgotten: bool) -> World {
    world_with_sign_in(seed, forgotten, Duration::from_nanos(800 * DAY))
}

pub(super) fn world_with_sign_in(seed: u64, forgotten: bool, lifetime: Duration) -> World {
    World::new(setup(seed, forgotten, lifetime))
}

fn setup(seed: u64, forgotten: bool, lifetime: Duration) -> Setup {
    setup_with(seed, forgotten, lifetime, fixture(seed, false))
}

fn setup_with(seed: u64, forgotten: bool, lifetime: Duration, fixture: (root::Config, root::Limits)) -> Setup {
    let (mut config, mut limits) = fixture;
    limits.engine.documents.rows = 1;
    limits.engine.people.sign_in_lifetime = lifetime;
    limits.engine.people.requests = 16;
    config.core.grants = Box::new([people::ActGrant { connector: 1, may: Box::new([people::ActKind::RemoveProject]) }]);
    let initial = forgotten.then(jig_test_profile::fixtures::forgettable_conversation);
    Setup { seed, configuration: Some(config), limits, initial, ..Setup::default() }
}
fn make_work_chat(world: &mut World, forgotten: bool, priority: Option<u32>, key: u8, revision: u64) {
    use jig_domain_contract::ops::{Batch, Op};
    let mut member = jig_test_profile::fixtures::conversation_member(forgotten);
    member.tracked = priority;
    let mut recipe = crate::application_delegates::party_recipe(b"start", &member);
    recipe.template.flags.retention =
        if forgotten { tasks::Retention::ForgottenOnceRead } else { tasks::Retention::Kept };
    crate::application_delegates::party_work(&mut member, b"retained-work", Box::new([recipe]));
    let op = Op::Create { batch: Batch::People(Box::new([member])) };
    let outcome = crate::application_delegates::party_part(world, key, revision, op);
    assert!(matches!(outcome, people::Outcome::Created { .. }), "work creation: {outcome:?}");
}

pub(super) fn work_world(seed: u64, forgotten: bool) -> World {
    start_work(setup(seed, forgotten, Duration::from_nanos(800 * DAY)), forgotten, None)
}

const PRIORITY: u32 = 1;

pub(super) fn tracked_work_world(seed: u64, forgotten: bool, lifetime: Duration) -> World {
    start_work(setup(seed, forgotten, lifetime), forgotten, Some(PRIORITY))
}

pub(super) fn work_world_in_two_projects(seed: u64) -> World {
    let roots = jig_core_world::fixtures::two_projects(seed);
    start_work(setup_with(seed, false, Duration::from_nanos(800 * DAY), roots), false, None)
}

fn start_work(mut setup: Setup, forgotten: bool, priority: Option<u32>) -> World {
    // Sign in without the usual initial task. The application supplies the recipes in its keyed part.
    let initial = people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Own,
        jig_domain_contract::ops::Op::Seen { seen: people::Seen::Results { through: 0 } },
    );
    // Keep room for the work, both requester marks and the ended rows mark.
    setup.limits.engine.tasks.tasks = 4;
    let mut world = World::new(Setup { initial: Some(initial), require_assignment: false, ..setup });
    make_work_chat(&mut world, forgotten, priority, 73, 0);
    world
}

pub(super) fn work_index(record: &tasks::TaskRecord) -> root::Key {
    key(tasks::EndedWorkByProject {
        project: record.project,
        ended_at: record.ended_at.expect("ended work address"),
        task: record.number,
    }
    .key())
}

pub(super) fn tracked_index(record: &tasks::TaskRecord) -> root::Key {
    key(tasks::EndedTrackedByProject {
        project: record.project,
        ended_at: record.ended_at.expect("ended tracked task address"),
        task: record.number,
    }
    .key())
}

pub(super) fn key(key: tasks::Key) -> root::Key {
    root::Key::Core(core::Key::Tasks(key))
}
pub(super) fn finish(world: &mut World) -> tasks::TaskRecord {
    let task = world.task();
    world.turn(1, 1, None, b"retained reply");
    crate::parking::finish_and_close(
        world,
        1,
        b"retained result",
        120 + u8::try_from(task).expect("fixture tasks fit a key"),
    );
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(record))) =
        &world.store.rows[&key(tasks::Key::Ended(task))]
    else {
        panic!("ended task")
    };
    *record.clone()
}
pub(super) fn read(world: &mut World, record: &tasks::TaskRecord) {
    let mark = 90 + u8::try_from(record.number).expect("fixture tasks fit a key") * 2;
    request(
        world,
        mark,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::Seen {
                seen: people::Seen::Conversation { task: record.number, through: record.last_reply() },
            },
        ),
    );
    request(
        world,
        mark + 1,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::Seen { seen: people::Seen::Results { through: record.result_position } },
        ),
    );
}
pub(super) fn at(world: &mut World, record: &tasks::TaskRecord, days: u64) {
    let wall = record.ended_at.expect("ended").as_nanos() + days * DAY;
    let now = world.clocks().0;
    world.set_clock(now, Wall::from_nanos(wall));
}
pub(super) fn pass(world: &mut World) {
    world.send(root::Event::Timer(core::Timer::Retention));
}
pub(super) fn has(world: &World, task: u64) -> bool {
    world.store.rows.contains_key(&key(tasks::Key::Ended(task)))
}
pub(super) fn summary(world: &World, task: u64) -> bool {
    world.store.rows.contains_key(&key(tasks::Key::Summary(task)))
}
pub(super) fn places(world: &mut World, task: u64) -> bool {
    let key = jig_protocol_store::keys::encode_own(&jig_protocol_store::keys::Own::TurnLog { task }, u32::MAX)
        .expect("turn-log key");
    world.store.retained().expect("quiescent store").contains_key(&key)
}
pub(super) fn indexes(world: &World, task: u64) -> usize {
    world
        .store
        .rows
        .keys()
        .filter(|key| {
            matches!(key, root::Key::Core(core::Key::Tasks(
        tasks::Key::EndedByParty { task: n, .. } | tasks::Key::EndedByProject { task: n, .. }
        | tasks::Key::EndedWorkByProject { task: n, .. }
        | tasks::Key::EndedTrackedByProject { task: n, .. }
        | tasks::Key::EndedDelegate { task: n, .. })) if *n == task)
        })
        .count()
}
pub(super) fn own(world: &World, task: u64) -> Vec<root::Key> {
    world.store.rows.keys().filter(|key| matches!(key,
        root::Key::Core(core::Key::Tasks(tasks::Key::Activity { task: n, .. } | tasks::Key::History { task: n, .. })
        | core::Key::Core(core::CoreKey::Terminal { task: n, .. }
            | core::CoreKey::ProposalDecision { proposer: people::Proposer::Task(n), .. }
            | core::CoreKey::EscalationDecision { task: n, .. })
        | core::Key::People(people::Key::EndedRead { task: n, .. })) if *n == task
    )).cloned().collect()
}

#[test]
fn turns_stage_drops_only_the_transcript_at_day_fifteen() {
    let mut w = world(4001, false);
    let record = finish(&mut w);
    let rows = own(&w, record.number);
    assert!(places(&mut w, record.number));
    at(&mut w, &record, 13);
    pass(&mut w);
    assert!(places(&mut w, record.number), "not before its horizon");
    at(&mut w, &record, 15);
    pass(&mut w);
    assert!(!places(&mut w, record.number), "turns stage drops places");
    assert!(has(&w, record.number));
    assert_eq!(own(&w, record.number), rows, "record and activity remain");
}

#[test]
fn record_stage_keeps_only_summary_and_ended_indexes_at_day_thirty_one() {
    const SEED: u64 = 4002;
    let mut setup = setup(SEED, false, Duration::from_nanos(800 * DAY));
    // Both connectors own task resource rows in this story, so both declare that capability.
    let writes = tasks::ResourceKind { kind: 1, hold: tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits } };
    setup.configuration.as_mut().expect("retention configuration").resource_kinds =
        [Box::new([writes]), Box::new([writes])];
    let mut w = World::new(setup);
    let record = finish(&mut w);
    read(&mut w, &record);
    let decided_at = record.ended_at.expect("ended");
    let task = record.number;
    w.seed(Box::new([
        root::Record::Core(core::Record::Core(core::CoreRecord::ProposalDecision(core::ProposalDecisionRecord {
            project: 1,
            proposer: people::Proposer::Task(task),
            proposal: 1,
            kind: tasks::ProposalKind::Amend,
            by: PARTY,
            at: decided_at,
            choice: people::ProposalChoice::Rejected,
            created: None,
        }))),
        root::Record::Core(core::Record::Core(core::CoreRecord::EscalationDecision(core::EscalationDecisionRecord {
            project: 1,
            requester: PARTY,
            task,
            revision: 1,
            by: PARTY,
            at: decided_at,
            decision: people::EscalationDecision::Release,
        }))),
        root::Record::Connector {
            number: 1,
            record: jig_test_connector::Record::Task { task, project: 1, resources: Box::new([]) },
        },
        root::Record::Connector {
            number: 2,
            record: jig_test_connector::Record::Task { task, project: 1, resources: Box::new([]) },
        },
    ]));
    w.restart(SEED, false);
    let rows = own(&w, record.number);
    assert_ne!(rows, []);
    let kept = indexes(&w, record.number);
    assert!(kept > 0);
    at(&mut w, &record, 29);
    pass(&mut w);
    assert!(has(&w, record.number));
    at(&mut w, &record, 31);
    pass(&mut w);
    assert!(!has(&w, record.number), "record stage erases owner");
    assert!(summary(&w, record.number));
    assert_eq!(indexes(&w, record.number), kept);
    assert_eq!(own(&w, record.number), []);
    for number in [1, 2] {
        assert!(
            !w.store.rows.contains_key(&root::Key::Connector {
                number,
                key: jig_test_connector::RecordKey::Task(record.number)
            }),
            "every resource connector hears Unname"
        );
    }
    assert!(!places(&mut w, record.number));
    for row in w.store.rows.values() {
        assert!(
            !matches!(row, root::Record::Core(core::Record::Tasks(tasks::Stored::Update(update))) if update.task == record.number)
        );
    }
    assert!(!w.store.rows.contains_key(&key(tasks::Key::Result { party: PARTY, position: record.result_position })));
    assert!(!w.store.rows.contains_key(&root::Key::Core(core::Key::People(people::Key::ReadConversation {
        party: PARTY,
        task: record.number
    }))));
    assert!(w.commits.iter().any(|commit| {
        commit.contains(&root::Write::Erase(key(tasks::Key::Ended(record.number))))
            && commit.contains(&root::Write::DropHistory { task: record.number })
            && commit.iter().any(|write| matches!(write, root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Retention(row))))
                if row.stage == tasks::RetentionStage::Summary && row.number == record.number))
    }));
}

#[test]
fn summary_stage_leaves_nothing_at_day_three_hundred_sixty_six() {
    let mut w = tracked_work_world(4003, false, Duration::from_nanos(800 * DAY));
    let record = finish(&mut w);
    let index = work_index(&record);
    let tracked = tracked_index(&record);
    assert_eq!(record.work, record.number, "real work root");
    assert!(w.store.rows.contains_key(&index));
    read(&mut w, &record);
    at(&mut w, &record, 31);
    pass(&mut w);
    assert!(!has(&w, record.number), "full record shrank before summary expiry");
    assert!(summary(&w, record.number));
    at(&mut w, &record, 364);
    pass(&mut w);
    assert!(summary(&w, record.number), "summary stays before horizon");
    assert!(w.store.rows.contains_key(&index), "ended work stays through ordinary shrink");
    assert!(w.store.rows.contains_key(&tracked), "ended tracking stays through ordinary shrink");
    at(&mut w, &record, 366);
    pass(&mut w);
    assert!(!summary(&w, record.number), "summary stage erases owner");
    assert!(w.commits.iter().any(|commit| commit.contains(&root::Write::Erase(tracked.clone()))
        && commit.contains(&root::Write::Erase(key(tasks::Key::Summary(record.number))))));
    assert_eq!(indexes(&w, record.number), 0);
    assert_eq!(own(&w, record.number), []);
    assert!(!has(&w, record.number));
}

#[test]
fn record_stage_defers_an_unread_result_and_counts_again_from_deferral() {
    let mut w = world(4004, false);
    let record = finish(&mut w);
    at(&mut w, &record, 31);
    pass(&mut w);
    assert!(has(&w, record.number), "unread result defers record erasure");
    read(&mut w, &record);
    at(&mut w, &record, 32);
    pass(&mut w);
    assert!(has(&w, record.number), "deferral starts a fresh horizon");
    at(&mut w, &record, 62);
    pass(&mut w);
    assert!(!has(&w, record.number));
    assert!(summary(&w, record.number));
}

#[test]
fn live_names_defer_whole_tasks_and_a_read_forgotten_owner_goes_whole_afterwards() {
    for forgotten in [false, true] {
        let mut w = world(4010, forgotten);
        let record = finish(&mut w);
        let mut input = jig_test_profile::fixtures::people_member(b"names ended work", 10);
        input.inputs = Box::new([record.number]);
        request(
            &mut w,
            72,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::People(Box::new([input])),
                },
            ),
        );
        assert!(w.store.rows.contains_key(&key(tasks::Key::Stub(record.number))));
        read(&mut w, &record);
        at(&mut w, &record, 31);
        pass(&mut w);
        assert!(has(&w, record.number), "live work keeps full owner");
        assert!(places(&mut w, record.number), "live work keeps turns too");
        let number = w.task();
        w.turn(1, 1, None, b"retained reply");
        jig_core_world::fixtures::finish_chat(&mut w, 1, b"retained result");
        let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(dependent))) =
            w.store.rows[&key(tasks::Key::Ended(number))].clone()
        else {
            panic!("ended dependent report")
        };
        let dependent = *dependent;
        read(&mut w, &dependent);
        at(&mut w, &record, 32);
        pass(&mut w);
        assert!(has(&w, record.number), "fresh horizon after deferral");
        at(&mut w, &record, 62);
        pass(&mut w);
        assert!(!has(&w, record.number));
        assert_eq!(summary(&w, record.number), !forgotten);
        assert!(w.commits.iter().any(|commit| commit.contains(&root::Write::DropHistory { task: record.number })
            && commit.contains(&root::Write::Erase(key(tasks::Key::Ended(record.number))))));
        if forgotten {
            assert_eq!(indexes(&w, record.number), 0);
        }
    }
}

#[test]
fn a_live_requester_defers_its_ended_delegate_record() {
    let mut w = world(4011, false);
    w.delegate();
    w.observed(13);
    let task = w.procedure.expect("ended delegate");
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(record))) =
        &w.store.rows[&key(tasks::Key::Ended(task))]
    else {
        panic!("ended delegate")
    };
    let record = *record.clone();
    assert!(!w.store.rows.contains_key(&key(tasks::Key::Stub(task))), "requester test is independent of a named stub");
    at(&mut w, &record, 31);
    pass(&mut w);
    assert!(has(&w, task), "live requester defers record");
    let requester_task = w.task();
    w.turn(1, 1, None, b"retained reply");
    crate::parking::finish_and_close(&mut w, 1, b"retained result", 59);
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(requester))) =
        w.store.rows[&key(tasks::Key::Ended(requester_task))].clone()
    else {
        panic!("ended requester")
    };
    read(&mut w, &requester);
    at(&mut w, &record, 32);
    pass(&mut w);
    assert!(has(&w, task));
    at(&mut w, &record, 62);
    pass(&mut w);
    assert!(!has(&w, task));
    assert!(summary(&w, task));
}

#[test]
fn proposal_stage_erases_the_decided_proposal_decision_and_update() {
    let mut w = world(4012, false);
    let intent = jig_core_world::fixtures::chat(&w, 1, b"proposed chat".as_slice().into());
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("chat")
    };
    batch[0].budget = people::Budget::Named;
    batch[0].authority.spend = 20;
    request(
        &mut w,
        72,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Propose {
                reason: b"review".as_slice().into(),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(batch)),
            },
        ),
    );
    let Some(people::Reply::Outcome(people::Outcome::Proposed { proposal, .. })) = w.people_answers.last() else {
        panic!("proposed: {:?}", w.people_answers)
    };
    let proposal = *proposal;
    request(
        &mut w,
        73,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Withdraw { proposal },
        ),
    );
    let decided = key(tasks::Key::DecidedProposal(proposal));
    assert!(w.store.rows.contains_key(&decided));
    let decision = root::Key::Core(core::Key::Core(core::CoreKey::ProposalDecision {
        proposer: people::Proposer::Party(PARTY),
        proposal,
    }));
    assert!(w.store.rows.contains_key(&decision));
    let decision_row = w.store.rows[&decision].clone();
    let update = w.store.rows.values().find(|row| matches!(row, root::Record::Core(core::Record::Tasks(tasks::Stored::Update(update))) if update.object == tasks::UpdateObject::Proposal { proposal: tasks::Newest::of(proposal) })).expect("proposal update").key();
    let update_row = w.store.rows[&update].clone();
    let row = w.store.rows.values().find(|value| matches!(value, root::Record::Core(core::Record::Tasks(tasks::Stored::Retention(row))) if row.stage == tasks::RetentionStage::Proposal && row.number == proposal)).expect("proposal schedule").clone();
    let wall = w.clocks().1;
    let now = w.clocks().0;
    w.set_clock(now, Wall::from_nanos(wall.as_nanos() + 29 * DAY));
    pass(&mut w);
    assert!(w.store.rows.contains_key(&decided));
    w.set_clock(now, Wall::from_nanos(wall.as_nanos() + 31 * DAY));
    pass(&mut w);
    assert!(!w.store.rows.contains_key(&decided), "proposal stage erases decided proposal");
    assert!(!w.store.rows.contains_key(&decision));
    assert!(!w.store.rows.contains_key(&update));
    // A different eraser may already have taken the proposal itself.
    w.seed(Box::new([decision_row, update_row, row]));
    pass(&mut w);
    assert!(!w.store.rows.contains_key(&decision), "orphan decision is not left by a missing proposal");
    assert!(!w.store.rows.contains_key(&update));
}

#[test]
fn forgetting_erases_both_project_keys_even_if_absent() {
    const SEED: u64 = 4031;
    for indexed in [false, true] {
        let mut w =
            if indexed { tracked_work_world(SEED, true, Duration::from_nanos(800 * DAY)) } else { world(SEED, true) };
        let record = finish(&mut w);
        let work = work_index(&record);
        let tracked = tracked_index(&record);
        assert_eq!(w.store.rows.contains_key(&work), indexed);
        assert_eq!(w.store.rows.contains_key(&tracked), indexed);
        let before = w.commits.len();
        read(&mut w, &record);
        assert!(!has(&w, record.number));
        assert!(!w.store.rows.contains_key(&work));
        assert!(!w.store.rows.contains_key(&tracked));
        let decision = w.commits[before..]
            .iter()
            .find(|writes| writes.contains(&root::Write::Erase(key(tasks::Key::Ended(record.number)))))
            .expect("read mark erases the ended record");
        assert!(decision.contains(&root::Write::Erase(work)), "forget erases work key whether or not a row exists");
        assert!(
            decision.contains(&root::Write::Erase(tracked)),
            "forget erases tracked key whether or not a row exists"
        );
        // Clear the queued remains before teardown takes its restart snapshot.
        pass(&mut w);
    }
}

#[test]
fn forgotten_stage_erases_the_remains_on_the_next_pass() {
    let mut w = world(4005, true);
    let record = finish(&mut w);
    read(&mut w, &record);
    assert!(!has(&w, record.number));
    assert!(summary(&w, record.number));
    assert_ne!(own(&w, record.number), []);
    assert!(
        !w.commits.iter().any(|commit| commit.contains(&root::Write::DropHistory { task: record.number })),
        "forgetting the record leaves history until the remains walk"
    );
    pass(&mut w);
    assert!(!summary(&w, record.number), "forgotten stage takes summary");
    assert_eq!(own(&w, record.number), []);
    assert!(!places(&mut w, record.number));
    assert_eq!(indexes(&w, record.number), 0);
    assert!(w.commits.iter().any(|commit| commit.contains(&root::Write::DropHistory { task: record.number })
        && commit.contains(&root::Write::Erase(key(tasks::Key::Summary(record.number))))));
}

#[test]
fn restart_makes_retention_due_at_once_then_arms_an_hour_after_completion() {
    let mut w = world(4006, false);
    let record = finish(&mut w);
    pass(&mut w);
    let (now, wall) = w.clocks();
    assert_ne!(engine::due(w.domain.engine(), now, wall, Admit::All), Some(core::Timer::Retention));
    at(&mut w, &record, 15);
    w.restart(4006, false);
    let (now, wall) = w.clocks();
    // domain/testing-fakes.md 1.2: restart settles after firing the due retention pass.
    assert!(!places(&mut w, record.number));
    assert_ne!(engine::due(w.domain.engine(), now, wall, Admit::All), Some(core::Timer::Retention));
    pass(&mut w);
    assert!(!places(&mut w, record.number));
    assert_ne!(engine::due(w.domain.engine(), now, wall, Admit::All), Some(core::Timer::Retention));
    let later = now.saturating_add(Duration::from_secs(3600));
    assert_eq!(engine::due(w.domain.engine(), later, wall, Admit::All), Some(core::Timer::Retention));
}

#[test]
fn leftover_retention_rows_are_erased_alone() {
    let mut w = world(4007, false);
    let before = w.store.rows.clone();
    let row = tasks::RetentionRow { stage: tasks::RetentionStage::Record, since: Wall::EPOCH, number: 999 };
    w.seed(Box::new([root::Record::Core(core::Record::Tasks(tasks::Stored::Retention(row)))]));
    w.set_clock(Time::from_nanos(w.clocks().0.as_nanos()), Wall::from_nanos(31 * DAY));
    pass(&mut w);
    assert!(!w.store.rows.contains_key(&key(row.key())));
    // Only the deployment's commit counter changed beside the leftover row.
    for (key, value) in before {
        if key != root::Key::Core(core::Key::Core(core::CoreKey::Deployment)) {
            assert_eq!(w.store.rows.get(&key), Some(&value));
        }
    }
}

#[test]
fn deletion_takes_shrunk_summaries_and_indexes_before_a_queued_pass() {
    let mut w = tracked_work_world(4008, false, Duration::from_nanos(800 * DAY));
    let record = finish(&mut w);
    read(&mut w, &record);
    at(&mut w, &record, 31);
    pass(&mut w);
    assert!(!has(&w, record.number));
    assert!(summary(&w, record.number));
    assert!(w.store.rows.contains_key(&work_index(&record)), "shrunk work still indexed");
    assert!(w.store.rows.contains_key(&tracked_index(&record)), "shrunk tracked task still indexed");
    make_work_chat(&mut w, false, Some(PRIORITY), 74, 1);
    let recent = finish(&mut w);
    at(&mut w, &recent, 1);
    assert!(has(&w, recent.number), "the second task still has its full record");
    assert!(w.store.rows.contains_key(&work_index(&recent)), "recent work indexed");
    let before = w.commits.len();
    w.send_all(vec![
        root::Event::Engine(jig_domain_core::Event::Application(jig_core_world::fixtures::deployment_event(
            1,
            [72; 16],
            skein_lib::ReplyTo::new(skein_lib::Token::new(72)),
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::RemoveProject { grace: None },
        ))),
        root::Event::Timer(core::Timer::Retention),
    ]);
    assert!(matches!(w.act_answers.last(), Some((_, people::Outcome::ProjectRemoved { project: 1 }))));
    for record in [record, recent] {
        let task = record.number;
        assert!(w.commits[before..].iter().any(|commit| commit.contains(&root::Write::Erase(tracked_index(&record)))));
        assert!(!summary(&w, task), "deletion takes both full and shrunk tasks");
        assert!(!has(&w, task));
        assert_eq!(indexes(&w, task), 0);
        assert_eq!(own(&w, task), []);
        assert!(!places(&mut w, task));
        assert!(w.commits[before..].iter().any(|commit| commit.contains(&root::Write::DropHistory { task })
            && commit.contains(&root::Write::Erase(key(tasks::Key::Ended(task))))
            && commit.contains(&root::Write::Erase(key(tasks::Key::Summary(task))))));
    }
}

#[test]
fn a_cancelled_chats_name_stays_on_its_ended_and_summary_chips() {
    use crate::operations::{naming, task_op};
    use jig_core_world::reads;
    use jig_domain_contract::ops::Op;

    let mut world = world(4019, false);
    world.reads = Some(reads::Parties::new(world.store.applied));
    let task = world.task();
    let name = b"Away mode";
    request(&mut world, 1, task_op(naming(task, name)));
    request(&mut world, 2, task_op(Op::Cancel { task, reason: b"close".as_slice().into(), grace: None }));
    world.end(tasks::End::Parked, 0);

    reads::ask(&mut world, 1, core::reads::Read::Task { task });
    let core::reads::Answer::Ended(ended) = reads::latest(&world) else { panic!("ended chat") };
    let core::reads::EndedValue::Task { document, .. } = &ended.value else { panic!("full ended chat") };
    assert_eq!(document.chip.name.as_deref(), Some(name.as_slice()));
    let title = document.chip.title.clone();

    let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(record))) =
        &world.store.rows[&key(tasks::Key::Ended(task))]
    else {
        panic!("ended record")
    };
    let record = record.clone();
    read(&mut world, &record);
    at(&mut world, &record, 31);
    pass(&mut world);
    assert!(!has(&world, task), "the task's full record was retired");
    assert!(summary(&world, task));

    let query = jig_test_profile::fixtures::own_tasks();
    reads::ask(&mut world, 2, core::reads::Read::Tasks { query, live: None, ended: None });
    let core::reads::Answer::Tasks(page) = reads::latest(&world) else { panic!("task lines") };
    let core::reads::EndedGroup::Rows { rows, .. } = &page.ended else { panic!("ended lines") };
    let row = rows.iter().find(|line| line.chip.number == task).expect("summary line");
    assert_eq!(row.chip.name.as_deref(), Some(name.as_slice()));
    assert_eq!(row.chip.title, title);
}
