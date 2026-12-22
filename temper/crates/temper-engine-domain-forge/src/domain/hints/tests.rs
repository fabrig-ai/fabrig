//! Which typed hints are inputs to a change, independently of when it wakes.
use super::{concerns, known_commit};
use crate::tests::{domain, fixtures};
use crate::{ChangeRow, Name, Subscriber, Topic, What};
use skein_forge::api::{Change, Commit, Hint};
use temper_engine_domain_forge_change::State;

const PULL: u64 = 98;
const OTHER_HEAD: Commit = [98; 32];
const ISSUE: u64 = 99;

fn change_with_head(head: Option<Commit>) -> ChangeRow {
    let mut row = fixtures::opening_row();
    row.change.last_head = head;
    if head.is_none() {
        row.change.state = State::Producing { requested: false };
    }
    row
}

#[test]
fn pull_and_commit_hints_need_a_head_not_complete_facts() {
    let d = domain();
    // Neither the pull number nor the base commit is known.
    for (last_head, change, expected) in [
        (None, Change::Item(PULL), false),
        (None, Change::Item(0), false),
        (None, Change::Commit(OTHER_HEAD), false),
        (None, Change::Commit([0; 32]), false),
        (Some(fixtures::HEAD), Change::Item(PULL), true),
        (Some(fixtures::HEAD), Change::Commit(OTHER_HEAD), true),
    ] {
        let row = change_with_head(last_head);
        let hint = Hint { repository: row.repository, change, key: None };
        assert_eq!(concerns(&d, &row, &hint), expected, "{:?} with head {last_head:?}", hint.change);
    }
}

#[test]
fn both_bases_a_decision_read_are_its_commit_inputs() {
    // The base moved between the branch read and the pull read: each read saw a different base.
    const BRANCH_READ_BASE: Commit = [97; 32];
    const PULL_READ_BASE: Commit = [96; 32];
    let mut d = domain();
    let row = change_with_head(Some(fixtures::HEAD));
    let pull = skein_forge::api::Pull {
        number: PULL,
        state: skein_forge::api::State::Open,
        merged: None,
        head: Box::from(b"temper/51".as_slice()),
        commit: fixtures::HEAD,
        base_commit: Some(PULL_READ_BASE),
        merge_base: None,
        base: Box::from(b"main".as_slice()),
        mergeable: true,
        reviewers: Box::new([]),
        ci: skein_forge::api::Ci::None,
        queued: None,
        dequeued: None,
        size: None,
    };
    crate::settle::observe(&mut d, &crate::tests::env(), &row, Some(&pull), BRANCH_READ_BASE);
    for (commit, expected) in [(BRANCH_READ_BASE, true), (PULL_READ_BASE, true), (OTHER_HEAD, false)] {
        assert_eq!(known_commit(&d, &row, commit), expected, "{commit:?}");
    }
}

#[test]
fn named_and_subscribed_inputs_concern_an_unpushed_change() {
    let mut d = domain();
    let row = change_with_head(None);
    let repository = row.repository;
    let name = Name { forge: repository.forge, repository: repository.repository, what: What::Issue(ISSUE) };
    d.names.insert(row.task, Box::new([name])).unwrap();
    for (number, topic) in
        [(1, Topic::Ci { repository, head: OTHER_HEAD }), (2, Topic::Pull { repository, number: PULL })]
    {
        let subscription = Subscriber {
            named: false,
            task: row.task,
            number,
            topic: topic.clone(),
            own_change: None,
            goal_tasks: None,
            paths: Box::new([]),
        };
        d.subscriptions.insert((row.task, topic), subscription).unwrap();
    }
    for change in [Change::Item(ISSUE), Change::Commit(OTHER_HEAD), Change::Item(PULL)] {
        let hint = Hint { repository, change, key: None };
        assert!(concerns(&d, &row, &hint), "{:?} is a separate input", hint.change);
    }
}
