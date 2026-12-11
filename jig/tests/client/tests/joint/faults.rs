//! A stream can be gone at the engine while the client still uses it (jig/docs/design/protocol/client/wire.md, 2).
use jig_client::{Asker, Handle, Link, State, Watchable, contract::Subject};
use jig_client_protocol_kit::{
    client::{Story, WatchTraffic},
    fixtures,
};
use jig_client_protocol_wire as w;
use skein_lib::{Duration, List};

const INBOX: Handle = Handle { asker: Asker::JIG, number: 1 };
const PROJECT_INBOX: Handle = Handle { number: 2, ..INBOX };
const INBOX_ROWS: u32 = 2; // The protocol fixture serves two rows per page.
const WAIT: Duration = Duration::from_secs(1);

fn inbox(project: Option<u32>) -> Watchable {
    Watchable::Jig(Subject::Inbox { project, window: INBOX_ROWS, parts: List::with_capacity(0) })
}

fn openings(story: &mut Story) -> Vec<w::Open> {
    story
        .take_watch_traffic()
        .into_iter()
        .filter_map(|traffic| match traffic {
            WatchTraffic::Open(open) => Some(open),
            WatchTraffic::Received { .. } | WatchTraffic::Sent { .. } => None,
        })
        .collect()
}

fn live(story: &Story, handle: Handle) -> bool {
    story.client.document(handle).is_some_and(|doc| doc.state == State::Live && doc.latest.is_some())
}

#[test]
fn a_watch_on_a_dead_stream_recovers_without_ending() {
    let mut story = Story::live(fixtures::SEED);
    story.trace_watches(Box::new([]));
    story.watch(INBOX, inbox(None));
    assert!(story.run_until(|s| live(s, INBOX), WAIT));
    let initial = openings(&mut story);
    let [initial] = initial.as_slice() else { panic!("one initial watch opening") };
    let held = story.client.document(INBOX).expect("inbox handle").latest.cloned();

    story.cut_stream_at_engine();
    story.watch(PROJECT_INBOX, inbox(Some(fixtures::PROJECT)));
    assert!(
        story.run_until(|s| s.client.link().state == Link::Offline, Duration::ZERO),
        "the opening's reply drops the stream before the silence timer can fire"
    );
    let stale = openings(&mut story);
    let [stale] = stale.as_slice() else { panic!("one opening while the client still knew the old stream") };
    assert_eq!(stale.stream, initial.stream);
    let inbox = story.client.document(INBOX).expect("inbox handle");
    assert_eq!(inbox.state, State::Behind);
    assert_eq!(inbox.latest, held.as_ref());

    assert!(story.run_until(|s| s.client.link().state == Link::Live && live(s, INBOX) && live(s, PROJECT_INBOX), WAIT));
    assert_eq!(story.take_stream_openings(), [Some(initial.stream)]);
    let reopened = openings(&mut story);
    let [first, second] = reopened.as_slice() else { panic!("both watches reopen") };
    assert_eq!(first.stream, second.stream);
    assert_ne!(first.stream, initial.stream);
    assert!(!story.ended(INBOX) && !story.ended(PROJECT_INBOX));
    assert_eq!(story.told_links(), [Link::Starting, Link::Live, Link::Offline, Link::Live]);
}
