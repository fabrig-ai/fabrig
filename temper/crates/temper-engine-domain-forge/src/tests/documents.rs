//! The documents entry and record agree at the worker's terminal (documents/README.md, 4).
use super::*;

const WORK: u64 = 7;
const ATTEMPT: u64 = 2;
const REFERENCE: &[u8] = b"refs/temper/temper/7/d7";
const FIRST: [u8; 32] = [5; 32];
const NEXT: [u8; 32] = [6; 32];
const SENDER: Sender = Sender::Attempt { task: WORK, attempt: ATTEMPT };

fn reference() -> Name {
    branch_name(REPO, REFERENCE)
}

fn explained() -> CopyLanding {
    CopyLanding::Explained(CopyPushFailure {
        repository: None,
        reason: CopyPushReason::Refused,
        diagnostic: CopyDiagnostic { output: b"draft.md is past its bound".as_slice().into(), cut: 0 },
    })
}

#[test]
fn a_documents_end_confirms_only_the_admitted_commit_and_is_idempotent() {
    let mut d = domain();
    let name = reference();
    let mut out = Queue::uncapped();
    let at = env().wall;
    d.admit_documents_push(&LIMITS, &name, None, FIRST, SENDER, &mut out).unwrap();
    assert!(d.documents_push_waiting(&name, SENDER));
    assert!(d.documents(WORK).is_none());
    let outcome = CopyLanding::Landed { commit: FIRST };
    assert_eq!(
        d.tell_documents_push(at, &name, SENDER, CopyLanding::Landed { commit: NEXT }, &mut out),
        Err(b"the landed commit is not the admitted documents push".as_slice()),
    );
    assert!(d.documents_push_waiting(&name, SENDER));
    d.tell_documents_push(at, &name, SENDER, outcome.clone(), &mut out).unwrap();
    assert_eq!(d.nearest_write(&name).unwrap().state, WriteState::Confirmed);
    let row = Documents {
        work: WORK,
        reference: REFERENCE.into(),
        repository: REPO,
        head: Some(FIRST),
        saved: Some(CopySave { at, outcome: outcome.clone() }),
    };
    assert_eq!(d.documents(WORK), Some(&row));
    let mut duplicate = Queue::uncapped();
    d.tell_documents_push(at, &name, SENDER, outcome, &mut duplicate).unwrap();
    assert!(duplicate.is_empty());
    assert!(!d.documents_push_waiting(&name, SENDER));
    d.admit_documents_push(&LIMITS, &name, Some(FIRST), NEXT, SENDER, &mut out).unwrap();
}

#[test]
fn a_failed_documents_push_stops_fencing_but_waits_for_full_ref_readback() {
    for (outcome, state) in [
        (CopyLanding::Moved, WriteState::Refused),
        (explained(), WriteState::Uncertain),
        (CopyLanding::Failed, WriteState::Uncertain),
    ] {
        let mut d = domain();
        let name = reference();
        let mut out = Queue::uncapped();
        let at = env().wall;
        d.admit_documents_push(&LIMITS, &name, None, FIRST, SENDER, &mut out).unwrap();
        d.tell_documents_push(at, &name, SENDER, outcome.clone(), &mut out).unwrap();
        assert_eq!(d.nearest_write(&name).unwrap().state, state);
        let row = d.documents(WORK).unwrap();
        assert_eq!(row.head, None);
        assert_eq!(row.saved, Some(CopySave { at, outcome }));
        assert!(!d.documents_push_waiting(&name, SENDER));
    }
    let mut d = domain();
    let name = reference();
    let mut out = Queue::uncapped();
    d.admit_documents_push(&LIMITS, &name, None, FIRST, SENDER, &mut out).unwrap();
    d.finished(WORK, ATTEMPT, true, &mut out);
    assert_eq!(d.nearest_write(&name).unwrap().state, WriteState::Uncertain);
    assert!(!d.inspection_write_readback(&name, 1), "never read the full ref as a branch");
    assert!(d.documents(WORK).is_none());
}

#[test]
fn a_final_documents_save_reports_the_failure_and_keeps_the_head() {
    let name = reference();
    for (outcome, why) in [
        (CopyLanding::Moved, "their ref moved outside temper"),
        (explained(), "draft.md is past its bound"),
        (CopyLanding::Failed, "the push failed"),
    ] {
        for (head, stay) in [(None, "They stay empty"), (Some(FIRST), "They stay at 050505050505")] {
            let mut d = domain();
            let mut out = Queue::uncapped();
            let at = env().wall;
            let topic = Topic::Copy { holder: WORK };
            let subscription = Subscriber {
                task: WORK,
                number: 1,
                topic: topic.clone(),
                own_change: None,
                goal_tasks: None,
                paths: Box::new([]),
            };
            step(&mut d, &env(), Event::Subscribe { subscription }, &mut out);
            if head.is_some() {
                d.admit_documents_push(&LIMITS, &name, None, FIRST, SENDER, &mut out).unwrap();
                d.tell_documents_push(at, &name, SENDER, CopyLanding::Landed { commit: FIRST }, &mut out).unwrap();
            }
            d.documents_answered(at, &name, SENDER, outcome.clone(), &mut out);
            let row = d.documents(WORK).unwrap();
            assert_eq!(row.head, head);
            assert_eq!(row.saved, Some(CopySave { at, outcome: outcome.clone() }));
            let expected = format!(
                "Your documents weren't saved as run {WORK} ended: {why}. {stay}; the edits since weren't kept."
            );
            let requests = out.into_boxed();
            let mut count = 0_u32;
            for request in &requests {
                if let Request::News { task: WORK, news: News::Copy { words, class: Class::Kept }, .. } = request {
                    assert_eq!(words.as_ref(), expected.as_bytes());
                    count += 1;
                }
            }
            assert_eq!(count, 1, "{requests:?}");
        }
    }
}
