//! What counts as drift of a held branch or pull, once run against the fake forge.
use super::*;
use crate::domain::pull_changed;
use temper_engine_domain_forge_change as change;

const TASK: u64 = fixtures::CHANGE;

/// A task's run pushes `HEAD` to its held branch, reports it or not, and the watch then sees it.
fn watched_push(reported: bool) -> Box<[Request]> {
    let mut d = fixtures::adopted_domain();
    let name = run_branch(b"51");
    d.heads
        .insert(name.clone(), BranchHead { name: name.clone(), commit: fixtures::BASE, owned: true })
        .expect("fixture head room");
    let mut seen = skein_lib::List::uncapped();
    keep(&mut seen, outputs(&mut d, Event::Names { task: TASK, resources: Box::new([name.clone()]) }));
    // The keep first reads the branch where it stood before the push.
    keep(&mut seen, fixtures::answer_next(&mut d, Ok(skein_forge::api::Answer::Commit(fixtures::BASE))));
    keep(&mut seen, outputs(&mut d, Event::Hold { entry: 0, task: TASK, resource: name.clone(), from: None }));
    keep(
        &mut seen,
        outputs(
            &mut d,
            Event::Claim {
                designs: Box::new([]),
                task: TASK,
                attempt: 1,
                writes: Box::new([name.clone()]),
                holders: Box::new([]),
            },
        ),
    );
    if reported {
        fixtures::admit_push(&mut d, &name, TASK, 1, Some(fixtures::BASE), fixtures::HEAD);
        keep(
            &mut seen,
            outputs(
                &mut d,
                Event::Answered { task: TASK, attempt: 1, pushed: Box::new([(name, fixtures::HEAD, true)]) },
            ),
        );
    }
    keep(&mut seen, outputs(&mut d, Event::Finished { task: TASK, attempt: 1, lost: false }));
    // The watch sees the branch only as the forge hints that it moved.
    keep(
        &mut seen,
        outputs(
            &mut d,
            Event::Hint {
                hint: skein_forge::api::Hint {
                    repository: REPO,
                    change: skein_forge::api::Change::Branch(Box::from(b"temper/51".as_slice())),
                    key: None,
                },
            },
        ),
    );
    let mut later = env();
    later.now = later.now.saturating_add(LIMITS.client.hinted);
    let mut out = Queue::uncapped();
    fire(&mut d, &later, &mut out);
    keep(&mut seen, collected(out));
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(
        op,
        skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch: Box::from(b"temper/51".as_slice()) })
    );
    keep(&mut seen, fixtures::answer(&mut d, call, Ok(skein_forge::api::Answer::Commit(fixtures::HEAD))));
    seen.into_boxed()
}

fn keep(seen: &mut skein_lib::List<Request>, requests: impl IntoIterator<Item = Request>) {
    for request in requests {
        seen.push(request).expect("uncapped requests");
    }
}

fn drifted(requests: &[Request]) -> bool {
    for request in requests {
        if let Request::Drift { task: TASK, .. } = request {
            return true;
        }
    }
    false
}

#[test]
fn a_reported_worker_push_is_not_taken_for_outside_drift() {
    for (reported, drift) in [(true, false), (false, true)] {
        let seen = watched_push(reported);
        assert_eq!(drifted(&seen), drift, "reported={reported}: {seen:?}");
    }
}

#[test]
fn a_pull_closed_by_someone_else_is_kept_as_drift_evidence_on_the_branch_hold() {
    let mut d = fixtures::adopted_domain();
    let name = run_branch(b"51");
    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.pull = Some(1);
    row.change.state = change::State::Gating { head: fixtures::HEAD, asked: Box::new([]) };
    outputs(&mut d, Event::Change { row });
    outputs(&mut d, Event::Hold { entry: 0, task: TASK, resource: name.clone(), from: None });
    let watched = Name { what: What::Pull(1), ..name.clone() };
    outputs(&mut d, Event::Names { task: TASK, resources: Box::new([name.clone(), watched]) });
    let mut pull = fixtures::open_pull();
    pull.state = skein_forge::api::State::Closed;
    let mut out = Queue::uncapped();
    pull_changed(
        &mut d,
        &env(),
        skein_forge_client::Resource { repository: REPO, what: skein_forge_client::What::Pull(1) },
        pull,
        &mut out,
    );
    let drift = d.hold(&name).expect("the held branch").drift.clone().expect("closed pull details");
    assert_eq!(drift.change, DriftChange::PullClosed { number: 1 });
    assert!(drift.at > Wall::EPOCH, "the evidence is dated");
    assert_eq!(d.change(TASK).expect("change").drift, Some(change::Cause::PullClosed));
}
