//! Copy operations through the worker's sequence and the hosted fake git.
use skein_lib::Token;
use temper_fake_checkout::{
    git::{self as local, Remote, Tree},
    in_git,
};
use temper_worker_checkout_world::{
    LIMITS,
    hosted::{self, Scenario},
    translate,
};
use temper_worker_domain_checkout::{FinishHook, Limits, git};
use temper_worker_protocol_git::{
    invocation::Command,
    sequence::{self, Next},
};

fn place() -> git::Place {
    git::Place { workspace: Token::new(1), repository: b"specimen".as_slice().into(), git: None }
}

fn run(scenario: &mut Scenario, op: &git::Op) -> git::Done {
    const COPY_LIMITS: Limits = Limits { conflicts: 1, path_bytes: 4, ..LIMITS };
    let mut next = sequence::first(op);
    while let Next::Run(command) = next {
        let answer = if matches!(op, git::Op::Replay { .. }) {
            hosted::apply_replay(scenario, &command)
        } else {
            hosted::apply(scenario, &command)
        };
        next = sequence::after(op, &command, answer.exit, &answer.stdout, &answer.stderr, 0, &COPY_LIMITS);
    }
    let Next::End(done) = next else { panic!("the copy operation ends after its invocations") };
    done
}

#[test]
fn a_copy_prepare_cleans_to_the_requested_commit() {
    let mut scenario = hosted::scenario();
    let at = scenario.at.as_slice();
    scenario.checkout.write(&[at, b"/untracked"].concat(), b"loose file\n");
    scenario.checkout.write(&[at, b"/conflict.txt"].concat(), b"dirty tracked file\n");
    let tip = scenario.topic;
    let op = git::Op::CheckOut {
        at: place(),
        commit: translate::commit(tip),
        clean: true,
        keep_ignored: true,
        copied_index: false,
        identity: 1,
        account: None,
    };
    assert_eq!(run(&mut scenario, &op), git::Done::Succeeded);
    let mut tree = scenario.checkout.tree(&scenario.at);
    tree.retain(|name, _| !in_git(name));
    assert_eq!(tree, scenario.transport.tree(tip));
}

#[test]
fn the_finish_receipt_reads_the_commit_not_the_working_hooks() {
    const DELIVER: &[u8] = b".temper/hooks/deliver";
    const FINISH: &[u8] = b".temper/hooks/finish";
    const SCRIPT: &[u8] = b"#!/bin/sh\n";
    const BLOB: &[u8] = b"1a2485251c33a70432394c93fb89330ef214bfc9"; // git's blob id of SCRIPT
    let mut scenario = hosted::scenario();
    scenario.checkout.write(&[scenario.at.as_slice(), b"/", DELIVER].concat(), b"working deliver\n");
    scenario.checkout.write(&[scenario.at.as_slice(), b"/", FINISH].concat(), b"working finish\n");
    for (name, has_deliver, finish, linked, expected) in [
        ("no hook directory", false, None, false, FinishHook::None),
        ("deliver alone", true, None, false, FinishHook::None),
        ("finish links to deliver", true, Some(b"deliver".as_slice()), true, FinishHook::Same),
        ("finish has deliver's bytes", true, Some(SCRIPT), false, FinishHook::Other),
        ("finish links elsewhere", true, Some(b"somewhere-else"), true, FinishHook::Other),
    ] {
        let mut tree = scenario.transport.tree(scenario.base);
        if has_deliver {
            tree.insert(DELIVER.to_vec(), SCRIPT.to_vec());
        }
        if let Some(content) = finish {
            tree.insert(FINISH.to_vec(), content.to_vec());
        }
        let tip = remember(&mut scenario, tree);
        if linked {
            temper_fake_git::tree::mark_link(&mut scenario.checkout, &scenario.at, tip, FINISH);
        }
        let op = git::Op::FinishHook { at: place(), commit: translate::commit(tip) };
        let hook = has_deliver.then(|| Box::from(BLOB));
        assert_eq!(
            run(&mut scenario, &op),
            git::Done::FinishHook { present: finish.is_some(), finish: expected, hook },
            "{name}"
        );
    }
}

fn remember(scenario: &mut Scenario, tree: Tree) -> u64 {
    remember_on(scenario, scenario.base, tree, b"new committed hooks")
}

fn remember_on(scenario: &mut Scenario, parent: u64, tree: Tree, message: &[u8]) -> u64 {
    let tip = scenario.transport.store(parent, None, true, tree, message).expect("new object");
    let directory = local::directory(&scenario.checkout, &scenario.at);
    scenario.checkout.write(&[directory.as_slice(), format!("/objects/{tip}").as_bytes()].concat(), b"");
    tip
}

fn replay(scenario: &mut Scenario, from: u64, onto: u64) -> git::Done {
    run(
        scenario,
        &git::Op::Replay {
            at: place(),
            from: translate::commit(from),
            onto: translate::commit(onto),
            identity: 1,
            account: None,
        },
    )
}

fn check_out(scenario: &mut Scenario, head: u64) {
    assert_eq!(hosted::apply(scenario, &Command::CheckOut { commit: translate::commit(head) }).exit, 0);
}

fn worktree(scenario: &Scenario) -> Tree {
    let mut tree = scenario.checkout.tree(&scenario.at);
    tree.retain(|path, _| !in_git(path));
    tree
}

fn land(scenario: &mut Scenario) -> u64 {
    let mut landed = scenario.transport.tree(scenario.base);
    landed.insert(b"conflict.txt".to_vec(), b"landed\n".to_vec());
    remember_on(scenario, scenario.base, landed, b"landed offer")
}

fn two_saves(scenario: &mut Scenario) -> (u64, u64) {
    let from = scenario.topic;
    let mut tree = scenario.transport.tree(from);
    tree.insert(b"save.txt".to_vec(), b"first\n".to_vec());
    let first = remember_on(scenario, from, tree.clone(), b"first save");
    tree.insert(b"save.txt".to_vec(), b"second\n".to_vec());
    let second = remember_on(scenario, first, tree, b"second save");
    (from, second)
}

#[test]
fn copy_replay_replays_both_saves_onto_the_landed_head() {
    let mut scenario = hosted::scenario();
    let (from, copy) = two_saves(&mut scenario);
    let onto = land(&mut scenario);
    check_out(&mut scenario, copy);

    let git::Done::Replayed { commit } = replay(&mut scenario, from, onto) else { panic!("both saves replay") };
    let head = translate::fake(commit);
    let first = scenario.transport.parent(head).expect("second save's parent");
    assert_eq!(scenario.transport.parent(first), Some(onto));
    assert_eq!(scenario.transport.message(first), b"first save");
    assert_eq!(scenario.transport.message(head), b"second save");
    assert_ne!(head, copy);
    let tree = worktree(&scenario);
    assert_eq!(tree, scenario.transport.tree(head));
    assert_eq!(tree.get(b"save.txt".as_slice()).map(Vec::as_slice), Some(b"second\n".as_slice()));
    assert_eq!(tree.get(b"conflict.txt".as_slice()).map(Vec::as_slice), Some(b"landed\n".as_slice()));
}

#[test]
fn copy_replay_conflict_restores_the_copy() {
    let mut scenario = hosted::scenario();
    let from = scenario.topic;
    let mut tree = scenario.transport.tree(from);
    tree.insert(b"file".to_vec(), b"copy\n".to_vec());
    let copy = remember_on(&mut scenario, from, tree.clone(), b"conflicting save");
    let base = scenario.base;
    let mut landed = scenario.transport.tree(base);
    landed.insert(b"file".to_vec(), b"landed\n".to_vec());
    let onto = remember_on(&mut scenario, base, landed, b"landed offer");
    check_out(&mut scenario, copy);

    assert_eq!(replay(&mut scenario, from, onto), git::Done::conflicted(Box::new([b"file".as_slice().into()]), false));
    assert_eq!(worktree(&scenario), tree);
    assert_eq!(
        scenario.checkout.content(&[scenario.at.as_slice(), b"/.git/temper-head"].concat()),
        Some(copy.to_le_bytes().as_slice())
    );
}

#[test]
fn copy_rewind_moves_only_the_leased_branch() {
    let mut scenario = hosted::scenario();
    let (from, copy) = two_saves(&mut scenario);
    let onto = land(&mut scenario);
    let remote: Box<[u8]> = scenario.remote.clone().into();
    let branch: Box<[u8]> = b"topic".as_slice().into();
    assert_eq!(
        hosted::apply(
            &mut scenario,
            &Command::Push {
                remote: remote.clone(),
                branch: branch.clone(),
                commit: translate::commit(copy),
                expected: None,
            }
        )
        .exit,
        0
    );
    check_out(&mut scenario, copy);
    let git::Done::Replayed { commit } = replay(&mut scenario, from, onto) else { panic!("both saves replay") };
    let head = translate::fake(commit);
    assert!(!scenario.transport.is_ancestor(copy, head));

    for (expected, done, tip) in [(from, git::Done::Rejected, copy), (copy, git::Done::Succeeded, head)] {
        let push = git::Op::Push {
            at: place(),
            remote: remote.clone(),
            branch: branch.clone(),
            commit,
            expected: Some(translate::commit(expected)),
            rewind: true,
            lazy_blobs: false,
            identity: 1,
            account: None,
        };
        assert_eq!(run(&mut scenario, &push), done);
        assert_eq!(scenario.transport.branch(&remote, &branch), Some(tip));
    }
}
