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
use temper_worker_domain_checkout::{FinishHook, git};
use temper_worker_protocol_git::sequence::{self, Next};

fn place() -> git::Place {
    git::Place { workspace: Token::new(1), repository: b"specimen".as_slice().into(), git: None }
}

fn run(scenario: &mut Scenario, op: &git::Op) -> git::Done {
    let mut next = sequence::first(op);
    while let Next::Run(command) = next {
        let answer = hosted::apply(scenario, &command);
        next = sequence::after(op, &command, answer.exit, &answer.stdout, &answer.stderr, 0, &LIMITS);
    }
    let Next::End(done) = next else { panic!("a copy checkout or hook read ends after its invocations") };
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
        ("no hook directory", false, None, false, FinishHook::Same),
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
        assert_eq!(run(&mut scenario, &op), git::Done::FinishHook { finish: expected, hook }, "{name}");
    }
}

fn remember(scenario: &mut Scenario, tree: Tree) -> u64 {
    let tip = scenario.transport.store(scenario.base, None, true, tree, b"new committed hooks").expect("new object");
    let directory = local::directory(&scenario.checkout, &scenario.at);
    scenario.checkout.write(&[directory.as_slice(), format!("/objects/{tip}").as_bytes()].concat(), b"");
    tip
}
