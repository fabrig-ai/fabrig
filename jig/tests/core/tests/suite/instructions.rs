use crate::read_support::request;
use jig_core_world::stories::instructions as story;
use jig_core_world::world::fixture;
use jig_domain_people as people;
use jig_domain_tasks as tasks;

#[test]
fn an_instruction_amendment_reaches_the_live_run_after_its_commit_and_future_runs_after_restart() {
    let mut w = story::world(180);
    let task = w.assigned.as_ref().expect("the agent run is assigned").task;
    let attempt = w.assigned.as_ref().expect("the agent run is assigned").attempt;
    let original = w.assigned.as_ref().expect("the agent run is assigned").run.policy.instructions.clone();
    let before = story::task_document(&mut w, task, 70_001);
    assert_eq!(before.instructions.expect("the agent document includes its initial instructions").bytes, original);
    let messages = w.inbound.len();
    let answers = w.people_answers.len();
    w.store.fault(jig_core_world::Fault::Hold { commits: 1 });
    request(
        &mut w,
        180,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Amend {
                task,
                revision: 0,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(story::change(b"Use the new evidence")),
                    release: None,
                },
            },
        ),
    );
    assert_eq!(w.people_answers.len(), answers);
    assert_eq!(w.inbound.len(), messages, "the live run hears only committed instructions");
    w.release_commits();
    assert_eq!(
        w.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Amended { task, released: false }))
    );
    assert!(w.inbound.iter().any(|word| matches!(word.kind, tasks::MessageKind::Amendment { .. })
        && word.words.as_ref() == b"Use the new evidence"));
    assert_eq!(
        w.assigned.as_ref().expect("the agent run is assigned").attempt,
        attempt,
        "instruction change does not restart a live run"
    );
    assert_eq!(
        w.assigned.as_ref().expect("the agent run is assigned").run.policy.instructions,
        original,
        "the active charter remains its original snapshot"
    );
    let after = story::task_document(&mut w, task, 70_002);
    assert_eq!(
        after.instructions.expect("the agent document includes its amended instructions").bytes.as_ref(),
        b"Use the new evidence"
    );
    assert_eq!(after.spec_revision, 1);
    assert_eq!(story::row(&w, task).revisions.hold, 0);
    w.end(tasks::End::Parked, 0);
    w.restart_with(fixture(180, false).0);
    story::sign_in(&mut w);
    w.say(181);
    let next = w.assigned.as_ref().expect("the agent run is assigned");
    assert!(next.attempt > attempt);
    assert_eq!(next.run.policy.instructions.as_ref(), b"Use the new evidence");
    assert_eq!(story::row(&w, task).revisions.spec, 1);
}

#[test]
fn an_instruction_amendment_releases_only_the_displayed_hold_and_keeps_the_new_instructions() {
    let mut w = story::world(181);
    let task = w.assigned.as_ref().expect("the agent run is assigned").task;
    request(
        &mut w,
        182,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Stop { task, reason: Box::from(b"Parking the task".as_slice()) },
        ),
    );
    w.end(tasks::End::Parked, 0);
    let hold = story::row(&w, task).revisions.hold;
    request(
        &mut w,
        183,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Amend {
                task,
                revision: 0,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(story::change(b"")),
                    release: Some(hold),
                },
            },
        ),
    );
    assert_eq!(
        w.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Amended { task, released: true }))
    );
    assert_eq!(story::row(&w, task).instructions.as_deref(), Some(b"".as_slice()));
    assert_eq!(story::row(&w, task).revisions.spec, 1);
    assert_eq!(w.assigned.as_ref().expect("the agent run is assigned").run.policy.instructions.as_ref(), b"");
    request(
        &mut w,
        184,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Amend {
                task,
                revision: 0,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(story::change(b"obsolete")),
                    release: Some(hold),
                },
            },
        ),
    );
    assert!(matches!(
        w.people_answers.last(),
        Some(people::Reply::Outcome(people::Outcome::Refused(people::Refused {
            at: None,
            why: people::Why::Refusal(people::Refusal::Moved { now: people::Moved::Spec { revision: 1 } })
        })))
    ));
    assert_eq!(story::row(&w, task).instructions.as_deref(), Some(b"".as_slice()));
}
