use super::{application_watch, reopened_busy_application_watch};
use crate::tests::fixtures::{
    Client, FIRST_RETRY, FIRST_TURN, OTHER, OTHER_SUBJECT, PARTY, RUN, SUBJECT_TASK, TASK, me, run_subject, task,
    task_document,
};
use crate::{
    Document, Down, Event, Latest, Link, State, Told,
    contract::{TooLarge, WatchEnd, WatchEvent},
    next_deadline,
};
use skein_lib::{Duration, Token};

const CHARTER_REFUSAL: TooLarge = TooLarge { field: "Charter.alternatives", bound: 16 };
const TEXT_REFUSAL: TooLarge = TooLarge { field: "StreamText.value", bound: 16 };
const HELD_DIGEST: [u8; 32] = [1; 32];
const REFUSED_DIGEST: [u8; 32] = [2; 32];
const ANOTHER_DIGEST: [u8; 32] = [3; 32];
const REPEATS: usize = 3; // Acceptance repeats the same document refusal three times.
const TASK_CHANGED: &[Told] = &[Told::Changed { handle: TASK }];

fn held_task() -> Latest {
    Latest::Jig(task_document(SUBJECT_TASK))
}

fn document(digest: [u8; 32]) -> WatchEvent {
    WatchEvent::Document { value: task_document(SUBJECT_TASK), digest }
}

fn refusal() -> WatchEvent {
    WatchEvent::TooLarge { refused: CHARTER_REFUSAL, digest: Some(REFUSED_DIGEST) }
}

fn live_watch() -> (Client, Token) {
    let mut c = application_watch();
    let watch = c.name(task(SUBJECT_TASK));
    c.watched(watch, document(HELD_DIGEST));
    c.told();
    (c, watch)
}

fn refused_watch() -> (Client, Token) {
    let (mut c, watch) = live_watch();
    c.watched(watch, refusal());
    c.told();
    (c, watch)
}

fn reopen(c: &mut Client, watch: Token) -> Token {
    c.end(watch, WatchEnd::Dropped);
    c.at(next_deadline(&c.domain).unwrap());
    c.name(task(SUBJECT_TASK))
}

#[test]
fn a_refusal_keeps_the_live_document_and_tells_changed() {
    let (mut c, watch) = live_watch();
    c.watched(watch, refusal());
    assert_eq!(
        c.domain.document(TASK),
        Some(Document { state: State::Live, latest: Some(&held_task()), too_large: Some(CHARTER_REFUSAL) })
    );
    assert_eq!(c.told().as_ref(), TASK_CHANGED);
}

#[test]
fn repeating_the_same_refusal_tells_nothing() {
    let (mut c, watch) = refused_watch();
    for _ in 0..REPEATS {
        c.watched(watch, refusal());
        assert!(c.told().is_empty());
    }
}

#[test]
fn changing_the_digest_field_or_bound_tells_changed() {
    const OTHER_FIELD: TooLarge = TooLarge { field: "Owned.record", ..CHARTER_REFUSAL };
    const OTHER_BOUND: TooLarge = TooLarge { bound: 32, ..CHARTER_REFUSAL };
    for (digest, refused) in
        [(ANOTHER_DIGEST, CHARTER_REFUSAL), (REFUSED_DIGEST, OTHER_FIELD), (REFUSED_DIGEST, OTHER_BOUND)]
    {
        let (mut c, watch) = refused_watch();
        c.watched(watch, WatchEvent::TooLarge { refused, digest: Some(digest) });
        assert_eq!(c.told().as_ref(), TASK_CHANGED, "{digest:?} {refused:?}");
        assert_eq!(c.domain.document(TASK).unwrap().too_large, Some(refused));
    }
}

#[test]
fn reopening_names_the_held_digest_and_keeps_the_refusal() {
    let (mut c, watch) = refused_watch();
    let reopened = reopen(&mut c, watch);
    assert_ne!(reopened, watch);
    assert_eq!(
        c.downs().as_ref(),
        &[Down::Open { watch: reopened, subject: task(SUBJECT_TASK), holds: Some(HELD_DIGEST) }]
    );
    assert_eq!(c.told().as_ref(), TASK_CHANGED);
    c.watched(reopened, refusal());
    assert_eq!(
        c.domain.document(TASK),
        Some(Document { state: State::Behind, latest: Some(&held_task()), too_large: Some(CHARTER_REFUSAL) })
    );
    assert!(c.told().is_empty());
}

#[test]
fn a_taken_document_clears_the_refusal_and_tells_changed() {
    let (mut c, watch) = refused_watch();
    c.watched(watch, document(REFUSED_DIGEST));
    assert_eq!(c.domain.document(TASK).unwrap().too_large, None);
    assert_eq!(c.told().as_ref(), TASK_CHANGED);
}

#[test]
fn unchanged_after_reopening_clears_the_refusal_and_goes_live() {
    let (mut c, watch) = refused_watch();
    let reopened = reopen(&mut c, watch);
    c.told();
    c.watched(reopened, WatchEvent::Unchanged);
    assert_eq!(
        c.domain.document(TASK),
        Some(Document { state: State::Live, latest: Some(&held_task()), too_large: None })
    );
    assert_eq!(c.told().as_ref(), TASK_CHANGED);
}

#[test]
fn unchanged_on_quiet_resume_tells_changed_when_it_heals() {
    const RETENTION: Duration = Duration::from_secs(60);
    let (mut c, _) = refused_watch();
    c.domain.rest_watches();
    c.step(Event::Up { up: me(PARTY, RETENTION) });
    c.watched(c.name(task(SUBJECT_TASK)), WatchEvent::Unchanged);
    assert_eq!(c.domain.document(TASK).unwrap().too_large, None);
    assert_eq!(c.told().as_ref(), TASK_CHANGED);
}

#[test]
fn an_opening_handle_reads_the_refusal_without_going_live() {
    let mut c = application_watch();
    c.watched(c.name(task(SUBJECT_TASK)), refusal());
    assert_eq!(
        c.domain.document(TASK),
        Some(Document { state: State::Opening, latest: None, too_large: Some(CHARTER_REFUSAL) })
    );
    assert_eq!(c.told().as_ref(), TASK_CHANGED);
}

#[test]
fn a_run_refusal_keeps_text_without_telling_text() {
    let mut c = Client::running();
    c.run(FIRST_TURN, FIRST_RETRY, 0, b"ab");
    c.told();
    let watch = c.name(run_subject());
    let event = WatchEvent::TooLarge { refused: TEXT_REFUSAL, digest: None };
    c.watched(watch, event.clone());
    assert_eq!(c.domain.text(RUN).unwrap().text.bytes(), b"ab");
    let doc = c.domain.document(RUN).unwrap();
    assert_eq!((doc.state, doc.too_large), (State::Live, Some(TEXT_REFUSAL)));
    assert_eq!(c.told().as_ref(), &[Told::Changed { handle: RUN }]);
    c.watched(watch, event);
    assert!(c.told().is_empty());
    c.run(FIRST_TURN, FIRST_RETRY, 1, b"bc");
    assert_eq!(c.domain.text(RUN).unwrap().text.bytes(), b"abc");
    assert_eq!(c.domain.document(RUN).unwrap().too_large, None);
    assert_eq!(c.told().as_ref(), &[Told::Changed { handle: RUN }, Told::Text { handle: RUN }]);
}

#[test]
fn each_handle_of_the_shared_watch_reads_the_refusal() {
    let mut c = application_watch();
    c.step(Event::Watch { handle: OTHER, subject: task(SUBJECT_TASK) });
    c.watched(c.name(task(SUBJECT_TASK)), refusal());
    assert_eq!(c.told().as_ref(), &[Told::Changed { handle: TASK }, Told::Changed { handle: OTHER }]);
    for handle in [TASK, OTHER] {
        assert_eq!(c.domain.document(handle).unwrap().too_large, Some(CHARTER_REFUSAL));
    }
}

#[test]
fn a_handle_joining_a_refused_opening_is_told_changed() {
    let mut c = application_watch();
    c.watched(c.name(task(SUBJECT_TASK)), refusal());
    c.told();
    c.step(Event::Watch { handle: OTHER, subject: task(SUBJECT_TASK) });
    assert_eq!(c.told().as_ref(), &[Told::Changed { handle: OTHER }]);
    assert_eq!(c.domain.document(OTHER).unwrap().too_large, Some(CHARTER_REFUSAL));
}

#[test]
fn a_handle_retargeted_to_another_watch_leaves_its_refusal() {
    let (mut c, _) = refused_watch();
    c.step(Event::Watch { handle: TASK, subject: task(OTHER_SUBJECT) });
    assert_eq!(
        c.domain.document(TASK),
        Some(Document { state: State::Behind, latest: Some(&held_task()), too_large: None })
    );
    assert_eq!(c.told().as_ref(), TASK_CHANGED);
}

#[test]
fn a_refusal_answers_a_busy_reopening_without_another_backoff() {
    let mut c = reopened_busy_application_watch();
    c.told();
    c.watched(c.name(task(SUBJECT_TASK)), refusal());
    assert!(!c.domain.watches_full());
    assert_eq!(c.domain.link(), Link::Live);
    assert_eq!(next_deadline(&c.domain), None);
    assert!(c.downs().is_empty());
    assert_eq!(c.told().as_ref(), TASK_CHANGED);
}

#[test]
fn a_refusal_answers_an_opening_that_was_already_closed() {
    let mut c = application_watch();
    let watch = c.name(task(SUBJECT_TASK));
    c.step(Event::Unwatch { handle: TASK });
    c.watched(watch, refusal());
    c.watched(watch, refusal());
    assert_eq!(c.downs().as_ref(), &[Down::Close { watch }]);
    assert!(c.told().is_empty());
    assert_eq!(c.domain.document(TASK), None);
}
