use super::*;
use jig_conformance::{Systems, referee as r};
use skein_lib::Token;

const TASK: u64 = 1;
const HEAD: skein_forge::api::Commit = [7; 32];
const RESTART: Clock = Clock { now: 1 };

#[test]
fn a_commit_feed_matches_whole_projection_through_stories_and_cold_restarts() {
    // Unit-test builds compare every fed snapshot with the whole projection,
    // before connector evidence and before the referee receives it.
    for story in [stories::Story::RepairCi, stories::Story::GoalIssue] {
        let outcome =
            stories::run(story, jig_conformance::Cut::AfterCommit(20), 71).expect("whole and keyed evidence agree");
        assert!(outcome.crashes.contains(&20), "the comparison includes a cold restart");
    }
}

#[test]
fn shared_policy_refreshes_adapter_edits_and_replaces_referee_edits() {
    let config = Config::new(71, None);
    let mut world = Harness::<Temper>::new(config, fixture(&config), 71);
    world.drain().expect("faithful startup");
    let before = world.referee.policy.clone();
    world.peers.observer.referee.policy.delivery_bound = 1234;
    world.iterate().expect("edited scenario policy");
    assert_eq!(world.referee.policy.delivery_bound, 1234);
    assert_eq!(before.delivery_bound, 60_000_000_000);
    world.referee.policy.delivery_bound = 999;
    world.iterate().expect("refresh the complete independent policy again");
    assert_eq!(world.referee.policy.delivery_bound, 1234);
    assert_eq!(world.peers.observer.referee.policy.delivery_bound, 1234);
}

#[test]
fn indexed_effect_evidence_matches_whole_rows_for_each_origin_and_cold_retry() {
    // Unit-test builds compare effect identities, outcomes and issue evidence
    // with full walks. These stories exercise call, projection and procedure keys.
    for (story, cut) in [
        // After the uncertain creation's entry retired; its scripted crash covers the retry.
        (stories::Story::IssueCreation, 17),
        // The goal issue's creation attempt is saved but has not reached the forge.
        (stories::Story::GoalIssue, 19),
        (stories::Story::LostMerge, 20),
    ] {
        let outcome = stories::run(story, jig_conformance::Cut::AfterCommit(cut), 71)
            .expect("indexed and whole effect evidence agree");
        assert!(outcome.crashes.contains(&cut));
    }
}

#[test]
fn a_worker_reports_its_unchanged_push_head_after_an_engine_restart() {
    let config = Config::new(71, Some(jig_conformance::scenarios::Scenario::Grace));
    let mut systems = Neighbours::new(&config, 71);
    systems.state.reported.insert(TASK, HEAD);
    systems.cold(&Store::new(), RESTART).expect("cold protocol stand");
    let parts = systems.state.parts(TASK);
    assert_eq!(
        parts.pushed,
        Box::new([forge::Pushed {
            tag: forge::tag(temper_engine_forge_world::REPO.forge, temper_engine_forge_world::REPO.repository),
            commit: HEAD,
            checked: true
        }]) as Box<[forge::Pushed]>
    );
}

#[test]
fn ci_evidence_follows_native_commit_and_pull_reads() {
    use skein_fake_forge_domain::api as raw;
    use skein_forge::api;
    use temper_engine_forge_world::translate;

    let clock = Clock { now: 1_000_000_000 };
    let mut forge = systems::FakeForge::new(91);
    forge.create(clock, b"change");
    let head = forge.advance(clock, b"change", b"new head");
    forge.poll(clock);
    let raw_head = forge.domain.branch(b"org/repo", b"change").expect("change head");
    let raw::Answer::Created(number) = forge.external(
        clock,
        raw::Op::Write(raw::Write::OpenPull {
            title: b"change".as_slice().into(),
            body: Box::new([]),
            head: b"change".as_slice().into(),
            base: b"main".as_slice().into(),
            opens_empty: false,
        }),
    ) else {
        panic!("opened pull");
    };
    let reads = [
        api::Read::Statuses { commit: head, page: 1 },
        api::Read::Checks { commit: head },
        api::Read::PullFor { head: b"change".as_slice().into(), base: b"main".as_slice().into() },
        api::Read::Pull { number, ci: false },
    ];
    let store = Store::new();
    for state in [raw::Check::Passed, raw::Check::Pending, raw::Check::Failed] {
        forge.external(
            clock,
            raw::Op::Write(raw::Write::Status {
                commit: raw_head,
                context: b"build".as_slice().into(),
                state,
                description: Box::new([]),
                link: Box::new([]),
            }),
        );
        for read in &reads {
            forge.take_observed();
            let events =
                forge.call(&store, clock, Token::new(1), temper_engine_forge_world::REPO, api::Op::Read(read.clone()));
            assert!(events.is_empty());
            forge.poll(clock);
            let observed = forge.take_observed();
            let [r::Observed::Read { resource, state: observed_state, at }] = observed.as_slice() else {
                panic!("one CI observation for {read:?}: {observed:?}");
            };
            let mut expected = observations::repository();
            expected.path.extend([b"branch".to_vec(), b"main".to_vec()]);
            assert_eq!(*resource, expected);
            assert_eq!(*observed_state, (state == raw::Check::Passed).then(|| observations::value(&head)));
            assert_eq!(*at, clock.now);
        }
    }
    // Reading the base's passing CI must not stand in for the change head.
    let base = translate::commit(forge.domain.branch(b"org/repo", b"main").expect("main head"));
    forge.call(
        &store,
        clock,
        Token::new(1),
        temper_engine_forge_world::REPO,
        api::Op::Read(api::Read::Checks { commit: base }),
    );
    forge.poll(clock);
    assert_eq!(forge.take_observed().len(), 0);
}

#[test]
fn cached_expenses_follow_changes_and_are_reported_again_without_new_spend() {
    use jig_fake_workers::Expense;
    let mut expenses = std::collections::BTreeMap::from([
        ((1, 1), Expense { spent: 7, lost: 2, lost_turns: 1, ..Expense::default() }),
        ((1, 2), Expense { spent: 3, ..Expense::default() }),
    ]);
    let mut cached = observations::Expenses::default();
    cached.refresh(&expenses);
    expenses.insert((1, 1), Expense { spent: 9, kept: 9, ..Expense::default() });
    cached.refresh(&expenses);
    cached.refresh(&expenses);
    let expected = vec![r::Observed::Spend { task: 1, spent: 12, lost_bound: 0 }];
    let mut actual = Vec::new();
    cached.observe(&mut actual);
    assert_eq!(actual, expected, "replace an attempt's prior contribution and lost-turn evidence");
    actual.clear();
    cached.observe(&mut actual);
    assert_eq!(actual, expected, "the current durable budget is checked at every inspection");
}

#[test]
fn cached_root_inputs_keep_seed_scenario_and_story_and_are_independent_copies() {
    use jig_conformance::scenarios::Scenario;
    let mut changed = config::root(103, None, Some(stories::Story::RepairCi)).0;
    changed.core.seed = 999;
    changed.core.seed_projects[0].name = "changed".into();
    let (other_seed, _) = config::root(104, None, Some(stories::Story::RepairCi));
    assert_eq!(other_seed.core.seed, 104);
    let (shared, shared_limits) = config::root(103, Some(Scenario::Compound), None);
    assert_eq!(shared_limits.fleet.slots, 3);
    assert_eq!(shared.core.seed_projects[0].policy.policy.roles.len(), 1);
    let (other_story, _) = config::root(103, None, Some(stories::Story::PersonWords));
    assert_eq!(other_story.core.seed_projects[0].policy.policy.roles.len(), 1);
    let (again, _) = config::root(103, None, Some(stories::Story::RepairCi));
    assert_eq!(again.core.seed, 103);
    assert_eq!(again.core.seed_projects[0].name.as_ref(), "Project 1");
    assert_eq!(again.core.seed_projects[0].policy.policy.roles.len(), 3);
}

#[test]
fn expense_observations_keep_lost_turns_before_sorted_task_totals() {
    use jig_fake_workers::Expense;
    let mut actual = vec![r::Observed::Restart];
    observations::expenses(&std::collections::BTreeMap::new(), &mut actual);
    assert_eq!(actual, vec![r::Observed::Restart]);
    let expenses = std::collections::BTreeMap::from([
        ((3, 8), Expense { spent: 7, lost: 4, lost_turns: 2, ..Expense::default() }),
        ((1, 4), Expense { spent: 11, kept: 11, ..Expense::default() }),
        ((3, 7), Expense { spent: 5, lost: 2, lost_turns: 1, ..Expense::default() }),
        ((2, 1), Expense::default()),
    ]);
    let mut cached = observations::Expenses::default();
    cached.refresh(&expenses);
    cached.observe(&mut actual);
    assert_eq!(
        actual,
        vec![
            r::Observed::Restart,
            r::Observed::LostTurns { task: 3, attempt: 7, turns: 1, spent: 2 },
            r::Observed::LostTurns { task: 3, attempt: 8, turns: 2, spent: 4 },
            r::Observed::Spend { task: 1, spent: 11, lost_bound: 0 },
            r::Observed::Spend { task: 2, spent: 0, lost_bound: 0 },
            r::Observed::Spend { task: 3, spent: 12, lost_bound: 6 },
        ]
    );
}

#[test]
fn scripted_opaque_forge_call_reaches_its_worker() {
    use std::fmt::Write as _;
    let config = Config::new(71, None);
    let mut fixture = fixture(&config);
    let activation = fixture.store.header().runs + 1;
    let name =
        jig_protocol_charter::call_name(&jig_protocol_charter::CallKey { activation, completion: 1, position: 0 });
    fixture.workers[0].scripts = vec![Box::new([
        workers::Script::Call(workers::Call::Opaque {
            name,
            tool: b"read_forge".as_slice().into(),
            input: br#"{"repository":"org/repo","what":"branch","branch":"main"}"#.as_slice().into(),
            writes: false,
        }),
        workers::Script::Park,
    ])];
    let mut world = Harness::<Temper>::new(config, fixture, 71);
    world.drain().expect("script's opaque call and terminal settle");
    assert!(
        world
            .systems
            .state
            .protocol
            .answers
            .iter()
            .any(|(_, answer)| matches!(answer, engine::CallAnswer::ForgeRead(_))),
        "Temper's decoder admitted the forge read: {:?}",
        world.systems.state.protocol.answers
    );
    let (_, _, _, text) =
        world.peers.workers[0].call_answers.first().expect("relayed answer reached the scripted worker");
    let head = world.systems.forge.head;
    let mut expected = String::new();
    for byte in &head[..20] {
        write!(expected, "{byte:02x}").expect("format a commit byte");
    }
    assert_eq!(text.as_ref(), expected.as_bytes(), "decoded main branch reached the worker");
    world.finish().expect("referee accepts the opaque call");
}
