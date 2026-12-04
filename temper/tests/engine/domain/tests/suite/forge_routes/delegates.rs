//! Change delegates spell their pinned commits as task text parameters.
use super::*;

#[path = "delegates/fixtures.rs"]
pub(super) mod fixtures;

use fixtures::{OWNER, PUSHER, answer_producer, assert_commit, next_delegate};

const REVIEW_PASSES: u32 = 1000;
const RESOLVE_COMMIT: u32 = 6;
const GATE_COMMIT: u32 = 8;

#[test]
fn a_resolution_delegate_carries_its_base_as_hexadecimal_text() {
    let (mut world, _chat, producer, branch) = change_world(false, REVIEW_PASSES, None);
    assert_eq!(
        world.external(PUSHER, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() })),
        raw::Answer::Branch(raw::Created::Created)
    );
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"file", b"branch change", OWNER)
        .expect("producer pushed branch");
    let base = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"file", b"base change", OWNER)
        .expect("base moved independently");
    assert_eq!(world.main_tip(), base);
    answer_producer(&mut world, &producer);
    let resolver = next_delegate(&mut world);
    assert_commit(&world, resolver.task, RESOLVE_COMMIT, &engine::commit_text(&translate::commit(base)));
    let words = core::str::from_utf8(&live_task(&world, resolver.task).spec.words).expect("resolution words");
    assert!(words.contains("including both independent appended lines and existing blank lines"), "{words}");
    assert!(words.contains("Read the commit that deleted a file before you restore anything"), "{words}");
}

#[test]
fn a_gate_delegate_carries_its_head_as_hexadecimal_text() {
    let (mut world, _chat, producer, branch) = change_world_with_gate(false, REVIEW_PASSES, None, true);
    assert_eq!(
        world.external(PUSHER, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() })),
        raw::Answer::Branch(raw::Created::Created)
    );
    let head =
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"file", b"review this diff", OWNER)
            .expect("producer pushed review head");
    answer_producer(&mut world, &producer);
    let gate = next_delegate(&mut world);
    assert_commit(&world, gate.task, GATE_COMMIT, &engine::commit_text(&translate::commit(head)));
}
