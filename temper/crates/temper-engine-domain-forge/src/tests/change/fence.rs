//! Release fences watched answers before gathering again (keeping-up.md, 3).
use super::*;
use skein_forge::api::{self, Answer, Op, Read};
use temper_engine_domain_forge_change as change;

pub(super) fn gating() -> ChangeRow {
    let mut row = waits::opened(change::State::Held {
        was: Box::new(change::State::Gating { head: fixtures::HEAD, asked: Box::new([]) }),
        hold: change::Hold::new(change::Cause::Failed, Wall::EPOCH),
    });
    row.change.last_checked = Some(fixtures::HEAD);
    row
}

pub(super) fn release(at: Wall) -> Event {
    Event::ReleaseChange { task: fixtures::CHANGE, release: Some(TaskRelease { revision: 1, at, measure: false }) }
}

#[test]
fn a_release_restarts_the_due_gather_without_another_offer() {
    let mut d = waits::started();
    standing::without_standing_gate(&mut d, 5);
    let row = gating();
    let branch = Read::Branch { branch: row.branch.clone() };
    outputs(&mut d, Event::Change { row });
    fixtures::step_change(&mut d);
    let (old, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(branch.clone()));

    outputs(&mut d, release(env().wall));
    let (fresh, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(branch));
    assert_ne!(fresh, old);
    let decided = finish_gating(&mut d, fresh);
    assert_ready(&decided);
}

#[test]
fn the_offered_step_joins_the_releases_gather() {
    let mut d = waits::started();
    standing::without_standing_gate(&mut d, 5);
    let row = gating();
    let branch = Read::Branch { branch: row.branch.clone() };
    outputs(&mut d, Event::Change { row });
    fixtures::step_change(&mut d);
    let _old = fixtures::next_call(&mut d);

    outputs(&mut d, release(env().wall));
    fixtures::step_change(&mut d);
    let (fresh, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(branch));
    // The branch, base and pull once, not a second gather after their answers.
    let decided = finish_gating(&mut d, fresh);
    assert_ready(&decided);
}

fn finish_gating(d: &mut Domain, branch: Token) -> Box<[Request]> {
    fixtures::answer(d, branch, Ok(Answer::Commit(fixtures::HEAD)));
    for (read, answer) in [
        (Read::Branch { branch: b"main".as_slice().into() }, Answer::Commit(fixtures::BASE)),
        (Read::Pull { number: 1, ci: true }, Answer::Pull(fixtures::open_pull())),
    ] {
        let (call, op) = fixtures::next_call(d);
        assert_eq!(op, Op::Read(read), "the release decides from fresh reads");
        fixtures::answer(d, call, Ok(answer));
    }
    let ancestry = fixtures::finish_open(d);
    for request in &ancestry {
        if let Request::ChangeDecision { .. } = request {
            return ancestry;
        }
    }
    fixtures::answer_next_ordinary(d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }))
}

fn assert_ready(out: &[Request]) {
    assert!(
        out.contains(&Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: change::Decision::Ready,
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }),
        "the release's gather decides: {out:?}"
    );
}

fn held_pull() -> (Domain, Name) {
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let branch = Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: What::Branch(Box::new([b"temper".as_slice().into(), b"51".as_slice().into()])),
    };
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Hold(Hold {
                name: branch.clone(),
                task: fixtures::CHANGE,
                writer: None,
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                drift: Some(Drift { at: env().wall, change: DriftChange::PullClosed { number: 1 } }),
            }),
        },
    );
    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.pull = Some(1);
    row.drift = Some(change::Cause::PullClosed);
    row.change.state = change::State::Held {
        was: Box::new(change::State::Checking { head: fixtures::HEAD }),
        hold: change::Hold::new(change::Cause::PullClosed, Wall::EPOCH),
    };
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    outputs(
        &mut d,
        Event::Names { task: fixtures::CHANGE, resources: Box::new([Name { what: What::Pull(1), ..branch.clone() }]) },
    );
    (d, branch)
}

#[test]
fn a_late_watched_closed_pull_cannot_hold_a_released_change() {
    let (mut d, branch) = held_pull();
    let (listing, op) = fixtures::next_call(&mut d);
    assert!(matches!(op, Op::Read(Read::Items { .. })));
    fixtures::answer(
        &mut d,
        listing,
        Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }),
    );
    let (item, op) = fixtures::next_call(&mut d);
    assert!(matches!(op, Op::Read(Read::Item { number: 1, .. })));
    fixtures::answer(
        &mut d,
        item,
        Ok(Answer::Item {
            item: api::Summary {
                number: 1,
                kind: api::Kind::Pull,
                state: api::State::Open,
                author: 7,
                key: None,
                title: Box::new([]),
                body: Box::new([]),
                labels: Box::new([]),
                updated: env().now,
            },
            comments: Box::new([]),
            more: false,
        }),
    );
    let (old, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Pull { number: 1, ci: true }));
    outputs(
        &mut d,
        Event::ReleaseChange {
            task: fixtures::CHANGE,
            release: Some(TaskRelease { revision: 1, at: env().wall, measure: false }),
        },
    );
    let mut closed = fixtures::open_pull();
    closed.state = api::State::Closed;
    let late = fixtures::answer(&mut d, old, Ok(Answer::Pull(closed.clone())));
    for request in &late {
        assert!(!matches!(request, Request::Drift { .. }), "{late:?}");
    }
    assert_eq!(d.hold(&branch).expect("branch held").drift, None);
    let row = d.change(fixtures::CHANGE).expect("released change");
    assert_eq!(row.drift, None);
    assert_eq!(row.change.state, change::State::Checking { head: fixtures::HEAD });

    fixtures::step_change(&mut d);
    for (read, answer) in [
        (Read::Branch { branch: b"temper/51".as_slice().into() }, Answer::Commit(fixtures::HEAD)),
        (Read::Branch { branch: b"main".as_slice().into() }, Answer::Commit(fixtures::BASE)),
        (Read::Pull { number: 1, ci: true }, Answer::Pull(fixtures::open_pull())),
    ] {
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(read), "the release decides from fresh reads");
        fixtures::answer(&mut d, call, Ok(answer));
    }
    fixtures::finish_open(&mut d);
    let decided =
        fixtures::answer_next_ordinary(&mut d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
    let mut continued = false;
    for request in &decided {
        if let Request::ChangeDecision { task, decision, .. } = request {
            assert_eq!(*task, fixtures::CHANGE);
            assert!(!matches!(decision, change::Decision::Hold(_)), "{decided:?}");
            continued = true;
        }
    }
    assert!(continued, "fresh reads continue recovery: {decided:?}");
    assert_eq!(d.change(fixtures::CHANGE).expect("recovering change").drift, None);
    assert!(!matches!(d.change(fixtures::CHANGE).unwrap().change.state, change::State::Held { .. }));
}
