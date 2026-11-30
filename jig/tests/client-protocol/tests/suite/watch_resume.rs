//! A transport can give up its stream without dropping the live link.
use jig_client::{
    Answered, Ask, Asker, Event, Handle, Key, Latest, Link, Outcome, Readable, State, Watchable, contract as c,
};
use jig_client_protocol_wire as w;
use jig_client_protocol_world::{
    client::{Story, WatchRecords, WatchTraffic},
    fixtures,
};
use skein_lib::{Duration, List};

const TASK: Handle = Handle { asker: Asker::JIG, number: 91 };
const INBOX: Handle = Handle { number: 92, ..TASK };
const QUERY: Handle = Handle { number: 93, ..TASK };
const EXTRA: Handle = Handle { number: 94, ..TASK };
const CHANGE: Key = Key { asker: Asker::JIG, number: 95 };
const WAIT: Duration = Duration::from_secs(1);
const HANDLES: [Handle; 3] = [TASK, INBOX, QUERY];

fn start() -> (Story, u64) {
    let mut story = Story::live(fixtures::SEED);
    let task = story.running_task();
    story.trace_watches(Box::new(HANDLES));
    story.observe_watch_records();
    story.watch(TASK, Watchable::Jig(c::Subject::Task { task }));
    story.watch(INBOX, Watchable::Jig(c::Subject::Inbox { project: None, window: 2, parts: List::with_capacity(0) }));
    let query = c::TaskQuery { executor: Some(c::ExecutorKind::Person), ..fixtures::task_query(fixtures::PROJECT) };
    story.watch(QUERY, Watchable::Jig(c::Subject::Tasks { query, window: 2 }));
    assert!(story.run_until(|s| s.watch_records().whole == 3, WAIT));
    (story, task)
}

fn openings(story: &mut Story) -> Vec<w::Open> {
    story
        .take_watch_traffic()
        .into_iter()
        .filter_map(|event| match event {
            WatchTraffic::Open(open) => Some(open),
            WatchTraffic::Received { .. } | WatchTraffic::Sent { .. } => None,
        })
        .collect()
}

fn held(story: &Story, handle: Handle) -> &Latest {
    let document = story.client.document(handle).expect("watch handle");
    assert_eq!(document.state, State::Live);
    document.latest.expect("watch document")
}

#[test]
fn a_resumed_stream_batches_three_held_digests_and_only_tells_actual_deliveries() {
    for change in [false, true] {
        let (mut story, task) = start();
        let first = openings(&mut story);
        assert_eq!(first.len(), 3);
        let previous = first.first().expect("first opening").stream;
        let links = story.told_links();
        let notices = HANDLES.map(|handle| story.changed(handle));
        let documents = HANDLES.map(|handle| held(&story, handle).clone());
        let digests = HANDLES.map(|handle| story.client.inspection_watch_digest(handle).expect("held digest"));
        let exchanges = story.exchanges();

        story.let_go_stream();
        if change {
            story.send(
                CHANGE,
                Ask::Jig(Box::new(c::Ask::Amend {
                    project: fixtures::PROJECT,
                    task,
                    revision: None,
                    change: Box::new(fixtures::tracked_amendment(55)),
                    reason: c::Text::new(b"track".as_slice().into(), 32).expect("fixture reason"),
                })),
            );
            assert!(story.run_until(|s| !s.answered(CHANGE).is_empty(), WAIT));
            assert!(matches!(
                story.answered(CHANGE).as_slice(),
                [Outcome::Answered(Answered::Jig(c::Answer::Done(c::Outcome::Document(
                    c::DocumentOutcome::Amended { .. }
                ))))]
            ));
        }
        assert!(!story.run_until(|_| false, WAIT));
        assert_eq!(story.exchanges(), exchanges + u64::from(change));
        assert_eq!(story.take_stream_openings(), [], "no opening while resting");
        assert_eq!(story.client.link().state, Link::Live);
        assert_eq!(HANDLES.map(|handle| story.changed(handle)), notices);
        assert_eq!(HANDLES.map(|handle| held(&story, handle).clone()), documents);

        let exchanges = story.exchanges();
        story.resume_stream();
        assert!(!story.run_until(|_| false, Duration::ZERO));
        assert_eq!(story.take_stream_openings(), [Some(previous)], "resume opens at once");
        assert!(story.run_until(|s| s.watch_records().whole + s.watch_records().unchanged == 6, WAIT));
        assert_eq!(story.exchanges() - exchanges, 1, "all three openings leave in one exchange");
        let second = openings(&mut story);
        assert_eq!(second.len(), 3, "one batch of three Open members");
        for (open, digest) in second.iter().zip(digests) {
            let old = first.iter().find(|old| old.subject == open.subject).expect("same subject as before");
            assert_ne!(open.watch, old.watch);
            assert_ne!(open.stream, previous);
            assert_eq!(open.holds.as_ref().map(|held| held.bytes), Some(digest));
        }
        assert_eq!(
            story.watch_records(),
            &WatchRecords { whole: 3 + u32::from(change), unchanged: 3 - u32::from(change) }
        );
        assert_eq!(story.told_links(), links, "the link never went offline");
        assert_eq!(story.client.link().state, Link::Live);
        for ((handle, document), count) in HANDLES.into_iter().zip(documents).zip(notices) {
            if handle == TASK && change {
                let Latest::Jig(c::Delivery::Task(task)) = held(&story, handle) else { panic!("task document") };
                assert_ne!(held(&story, handle), &document);
                assert_eq!(task.priority, Some(55));
                assert_eq!(story.changed(handle), count + 1);
            } else {
                assert_eq!(held(&story, handle), &document);
                assert_eq!(story.changed(handle), count, "unchanged wakes no handle");
            }
        }
    }
}

#[test]
fn a_watch_asked_while_resting_joins_the_batch_and_a_closed_one_never_leaves() {
    let (mut story, _) = start();
    let first = openings(&mut story);
    let exchanges = story.exchanges();
    story.let_go_stream();
    story.event(Event::Unwatch { handle: INBOX });
    story.watch(EXTRA, Watchable::Jig(c::Subject::Deployment));
    assert_eq!(story.client.document(EXTRA).expect("new watch").state, State::Opening);
    assert!(!story.run_until(|_| false, Duration::ZERO));
    assert_eq!(story.exchanges(), exchanges);
    assert_eq!(openings(&mut story), []);

    story.resume_stream();
    assert!(story.run_until(|s| s.watch_records().whole + s.watch_records().unchanged == 6, WAIT));
    assert_eq!(story.exchanges() - exchanges, 1);
    assert_eq!(story.watch_records(), &WatchRecords { whole: 4, unchanged: 2 });
    let second = openings(&mut story);
    assert_eq!(second.len(), 3);
    for open in &second {
        if open.holds.is_none() {
            assert!(!first.iter().any(|old| old.subject == open.subject));
        }
    }
    assert!(story.client.document(INBOX).is_none());
    assert!(matches!(held(&story, EXTRA), Latest::Jig(c::Delivery::Deployment(_))));
}

#[test]
fn a_read_can_leave_and_return_while_the_stream_rests() {
    let (mut story, _) = start();
    story.let_go_stream();
    story.read(EXTRA, Readable::Jig(c::Read::Project { project: fixtures::PROJECT }));
    assert!(story.run_until(|s| !s.pages(EXTRA).is_empty(), WAIT));
    assert!(matches!(
        story.pages(EXTRA).as_slice(),
        [jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Project(_)))]
    ));
    assert_eq!(story.take_stream_openings(), []);
    assert_eq!(story.client.link().state, Link::Live);
}
