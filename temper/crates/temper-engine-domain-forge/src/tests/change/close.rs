//! Close job read-back.
use super::*;
use fixtures::{CHANGE, answer_next, opening_row, step_change};
use skein_forge::api::Error;
use temper_engine_domain_forge_change as c;

#[test]
fn an_outdated_close_ends_on_its_first_job() {
    const JOB: u64 = 71;
    const HEAD: [u8; 32] = [0x11; 32];
    const RESULT: &[u8] = b"{\"outdated\":{\"head\":\"1111111111111111111111111111111111111111111111111111111111111111\",\"why\":\"ancestry\"}}\n";
    const CLOSE_REQUEST_BYTES: u32 = 512; // The fixture sends only the result.
    let mut d = fixtures::adopted_domain();
    d.close_kind(CLOSE_REQUEST_BYTES, u32::try_from(RESULT.len()).unwrap());
    let mut row = opening_row();
    row.close = Some(b"close".as_slice().into());
    row.pending = None;
    row.effect = c::EffectResult::None;
    row.delegate_status = c::Status::Unknown;
    row.change.state = c::State::Producing { requested: true };
    row.change.last_head = None;
    outputs(&mut d, Event::Change { row });

    let at = c::CloseAt { branch: HEAD, landing: fixtures::BASE, asked: true, refused: None, outdated: None };
    outputs(
        &mut d,
        Event::Delegated { task: CHANGE, child: JOB, kind: c::Delegate::Close, close_at: Some(at), recipe: None },
    );
    outputs(
        &mut d,
        Event::DelegateResult {
            task: CHANGE,
            child: JOB,
            ended_at: None,
            status: c::Status::Passed,
            review_verdict: false,
            no_change: false,
            flake: false,
            no_test: false,
            failed: false,
            lost: false,
            cancelled: false,
            words: RESULT.into(),
        },
    );

    step_change(&mut d);
    let ended = answer_next(&mut d, Err(Error::Missing));
    let decision = Request::ChangeDecision {
        task: CHANGE,
        decision: c::Decision::NoChange,
        entry: None,
        evidence: None,
        close_at: None,
        close_refusal: None,
    };
    let stored_at = c::CloseAt { outdated: Some(c::CloseOutdated::Ancestry), ..at };
    let mut decided = false;
    let mut saved = false;
    for request in &ended {
        if let Request::ChangeDecision { .. } = request {
            assert!(!decided, "one decision for the finished job");
            assert_eq!(request, &decision);
            decided = true;
        }
        if let Request::Save { record: Stored::ChangeHot(hot), .. } = request
            && hot.task == CHANGE
            && let c::State::NoChange { .. } = hot.change.state
        {
            assert_eq!(hot.close_at, Some(stored_at));
            saved = true;
        }
    }
    assert!(decided, "the finished job produced a decision");
    assert!(saved, "the terminal row kept the finding");
}

fn closing(first: u64) -> Domain {
    const HEAD: [u8; 32] = [0x11; 32];
    let mut d = fixtures::adopted_domain();
    d.close_kind(512, 512);
    let mut row = opening_row();
    row.close = Some(b"close".as_slice().into());
    row.pending = None;
    row.effect = c::EffectResult::None;
    row.delegate_status = c::Status::Unknown;
    row.change.state = c::State::Producing { requested: true };
    row.change.last_head = None;
    outputs(&mut d, Event::Change { row });
    delegated(&mut d, first, HEAD);
    d
}

fn delegated(d: &mut Domain, child: u64, head: [u8; 32]) {
    let at = c::CloseAt { branch: head, landing: fixtures::BASE, asked: true, refused: None, outdated: None };
    outputs(d, Event::Delegated { task: CHANGE, child, kind: c::Delegate::Close, close_at: Some(at), recipe: None });
}

fn ended(d: &mut Domain, child: u64, lost: bool, words: &[u8]) {
    outputs(
        d,
        Event::DelegateResult {
            task: CHANGE,
            child,
            ended_at: None,
            status: c::Status::Failed,
            review_verdict: false,
            no_change: false,
            flake: false,
            no_test: false,
            failed: true,
            lost,
            cancelled: false,
            words: words.into(),
        },
    );
}

fn failure(d: &Domain) -> &[u8] {
    let row = d.change(CHANGE).expect("the close change");
    assert_eq!(row.delegate_status, c::Status::Failed);
    row.producer_failure.as_deref().expect("the close job's failure words")
}

#[test]
fn a_close_job_that_fails_or_is_lost_leaves_the_words_that_hold_its_change() {
    for (lost, detail, expected) in [
        (
            false,
            b"exit 1: close: command failed".as_slice(),
            b"the close check broke and didn't judge the goal: exit 1: close: command failed; its release runs it again.".as_slice(),
        ),
        (
            false,
            b"command timed out".as_slice(),
            b"the close check broke and didn't judge the goal: command timed out; its release runs it again.",
        ),
        (
            true,
            b"worker contact lost".as_slice(),
            b"the close check's runner was lost and didn't judge the goal: worker contact lost; its release runs it again.",
        ),
    ] {
        let mut d = closing(70);
        ended(&mut d, 70, lost, detail);
        assert_eq!(failure(&d), expected);
    }
}

#[test]
fn a_fresh_close_job_that_fails_again_replaces_the_hold_words_with_its_own() {
    let mut d = closing(70);
    ended(&mut d, 70, false, b"exit 1: close: unknown tag");
    assert!(skein_lib::bytes::find(failure(&d), b"exit 1: close: unknown tag").is_some());
    delegated(&mut d, 71, [0x12; 32]);
    ended(&mut d, 71, false, b"exit 1: close: another unknown tag");
    let words = failure(&d);
    assert!(skein_lib::bytes::find(words, b"exit 1: close: another unknown tag").is_some(), "{words:?}");
    assert!(skein_lib::bytes::find(words, b"exit 1: close: unknown tag").is_none(), "{words:?}");
    assert_eq!(d.change(CHANGE).expect("the close change").delegate, Some((71, c::Delegate::Close)));
}
