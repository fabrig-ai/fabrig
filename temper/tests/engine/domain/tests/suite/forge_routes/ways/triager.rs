//! An unmanaged standing role keeps its deployment binding when the home lands its ways.
use super::*;
use crate::forge_routes::{
    park_after_turn,
    work::use_tools::{assert_role_work, delegated},
};
use jig_domain_contract::{
    ops::{MessageKind, Op},
    requests::ApplicationScope,
};
use temper_engine_domain_world::observed_run::ObservedRun;

const TRIAGER: u32 = 14;
const TRIAGER_FILE: &[u8] = b".temper/charters/triager.md";
const FIRST: &[u8] = b"Read open issues and label questions.";
const SECOND: &[u8] = b"Read open issues and label proposals.";
const BUDGET: u64 = 95_000;
const WAYS: &[u8] = b".temper/ways.toml";
const OFFER_HAND: &[u8] = b"offer = ['change']";
const IMPLEMENTER_FILE: &[u8] = b".temper/charters/implementer.md";
const REVIEWER_FILE: &[u8] = b".temper/charters/reviewer.md";

#[test]
fn an_unmanaged_triager_keeps_its_words_while_the_home_changes_and_returns_to_stock() {
    let mut world = world();
    let before_ways = goal_branch::branch_tip(&mut world, MAIN);
    let ask = world.standing(PROJECT, TRIAGER, BUDGET, b"Triage the repository's work");
    let first = assigned_chat(&mut world, 101, ask);
    let stock = jig_domain_core::test_access::core(world.root.test_engine())
        .charter(TRIAGER)
        .unwrap()
        .policy
        .instructions
        .clone();
    assert_eq!(first.charter, TRIAGER);
    assert!(first.run.policy.instructions.starts_with(&stock));

    let hand = stock_way(HAND);
    let build = charter(b"implementer", BUILD_WORDS);
    let review = charter(b"reviewer", REVIEW_WORDS);
    let triager = charter(b"triager", FIRST);
    land_triager_method(
        &mut world,
        &first,
        102,
        HAND_PATH,
        &[
            (WAYS, OFFER_HAND),
            (HAND_PATH, hand),
            (IMPLEMENTER_FILE, &build),
            (REVIEWER_FILE, &review),
            (TRIAGER_FILE, &triager),
        ],
        None,
    );
    park(&mut world, &first);
    let second = wake(&mut world, first.task, 103);
    assert!(second.run.policy.instructions.starts_with(&stock));

    let changed = land_triager_method(
        &mut world,
        &second,
        105,
        TRIAGER_FILE,
        &[(TRIAGER_FILE, &charter(b"triager", SECOND))],
        Some(REVIEW_WORDS),
    );
    park(&mut world, &second);
    let third = wake(&mut world, first.task, 106);
    assert!(third.run.policy.instructions.starts_with(&stock));

    // Read a revision that no longer has ways.toml, so stock ways return.
    fake::reset_branch(&mut world.fake, &world.fake_env, REPO, MAIN, before_ways, OWNER).unwrap();
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(MAIN.into()),
            key: None,
        },
    })));
    until(&mut world, "the home without ways.toml", |world| {
        world
            .root
            .project_temper_revision(PROJECT)
            .filter(|row| row.number > changed.number && row.commit == Some(translate::commit(before_ways)))
            .map(|_| ())
    });
    park_chat(&mut world, &third);
    let fourth = wake(&mut world, first.task, 107);
    assert!(fourth.run.policy.instructions.starts_with(&stock));
    park_chat(&mut world, &fourth);
    world.close();
}

fn land_triager_method(
    world: &mut World,
    run: &engine::Assignment,
    number: u64,
    path: &[u8],
    files: &[(&[u8], &[u8])],
    project_review: Option<&[u8]>,
) -> forge_top::DotTemperRevision {
    let call = engine::ChangeCall::words(b"Update the repository's ways".as_slice().into(), Some(REPO.into()));
    let tool =
        Tool::Start { batch: Box::new([engine::StartCall { wake_mark: false, call, advisor: None, agree: None }]) };
    let change = delegated(world, run, number, tool);
    assert_role_work(world, run.task, change, HAND);
    land_method_change(world, change, path, files, project_review)
}

fn park(world: &mut World, run: &engine::Assignment) {
    world.scripted_read_inbox(run);
    park_after_turn(world, run, None, live_task(world, run.task).turn());
    world.until(Until::Ready);
}

#[test]
fn the_start_backfill_without_a_role_file_leaves_a_live_triager_unbound() {
    let mut world = world();
    let ask = world.standing(PROJECT, TRIAGER, BUDGET, b"Triage the repository's work");
    let triager = assigned_chat(&mut world, 101, ask);
    park_chat(&mut world, &triager);
    world.drain_cut();
    assert_eq!(live_task(&world, triager.task).charters, 0);
    assert_eq!(jig_domain_core::test_access::core(world.root.test_engine()).project_charters(PROJECT), 0);

    // Model an older build that saved the home revision without giving jig its set.
    let mut row = revision(&world);
    let build = charter(b"implementer", BUILD_WORDS);
    let review = charter(b"reviewer", REVIEW_WORDS);
    let words = charter(b"triager", FIRST);
    let files: &[(&[u8], &[u8])] = &[
        (IMPLEMENTER_FILE, &build),
        (REVIEWER_FILE, &review),
        (TRIAGER_FILE, &words),
        (WAYS, OFFER_HAND),
        (HAND_PATH, stock_way(HAND)),
    ];
    for &(path, text) in files {
        let tip = fake::advance(&mut world.fake, &world.fake_env, REPO, MAIN, path, text, OWNER).unwrap();
        row.commit = Some(translate::commit(tip));
    }
    row.number += 1;
    row.observed += 1;
    row.method = true;
    // Model the whole saved home, including its unchanged landing file.
    let mut read = row.files.into_vec();
    read.extend(files.iter().map(|&(path, bytes)| forge_top::DotTemperFile { path: path.into(), bytes: bytes.into() }));
    read.sort_by(|left, right| left.path.cmp(&right.path));
    row.files = read.into_boxed_slice();
    world.store.seed(
        Box::new([Record::Forge { row: Box::new(forge_top::Stored::DotTemperRevision(row.clone())) }]),
        Box::new([]),
    );
    world.restart_same();
    world.until(Until::Ready);
    assert_eq!(jig_domain_core::test_access::core(world.root.test_engine()).project_charters(PROJECT), row.number);
    assert_eq!(live_task(&world, triager.task).charters, 0);
    assert_eq!(live_task(&world, triager.task).scope(), None);
    world.close();
}

fn wake(world: &mut World, task: u64, key: u8) -> ObservedRun {
    let assignment = assigned_chat(
        world,
        key,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Message { task, kind: MessageKind::Words, words: b"Read the repository again".as_slice().into() },
        ),
    );
    assert_eq!(assignment.task, task);
    assignment
}
