//! Compare emitted documents, not just their advertised digests.
use super::{HANDLES, ME, subjects};
use jig_client::{Handle, Latest, Watchable, contract as c};
use jig_client_protocol_link::{Limits, translate::watches};
use jig_client_protocol_wire as w;
use jig_client_protocol_world::{client::Story, client::WatchTraffic, fixtures};
use skein_lib::{List, Token};
use std::collections::{BTreeMap, VecDeque};

struct Window {
    subject: w::Owned,
    name: Option<u64>,
    answered: bool,
    taken: Option<Latest>,
    digest: Option<[u8; 32]>,
    pending: VecDeque<Latest>,
    whole: usize,
}

pub(super) struct Referee {
    pub seed: u64,
    limits: Limits,
    streams: BTreeMap<[u8; 16], Token>,
    stream: Option<[u8; 16]>,
    windows: [Window; 6],
    busy: usize,
    unchanged: usize,
}

impl Referee {
    pub fn new(seed: u64) -> Self {
        let limits = Limits::new(fixtures::domain_limits(), 8).expect("receiving limits");
        let windows = subjects().map(|subject| Window {
            subject: watches::owned(Watchable::Jig(subject), limits.wire()).expect("bounded fixture subject"),
            name: None,
            answered: false,
            taken: None,
            digest: None,
            pending: VecDeque::new(),
            whole: 0,
        });
        Self { seed, limits, streams: BTreeMap::new(), stream: None, windows, busy: 0, unchanged: 0 }
    }

    pub fn stream(&self) -> [u8; 16] {
        self.stream.expect("opened stream")
    }

    pub fn wholes(&self, slot: usize) -> usize {
        self.windows[slot].whole
    }

    pub fn busy(&self) -> usize {
        self.busy
    }

    pub fn unchanged(&self) -> usize {
        self.unchanged
    }

    pub fn observe(&mut self, traffic: Vec<WatchTraffic>) {
        for item in traffic {
            match item {
                WatchTraffic::Open(open) => {
                    assert_eq!(open.stream, self.stream());
                    assert!(self.windows.iter().all(|window| window.name != Some(open.watch)), "fresh watch name");
                    let window = self
                        .windows
                        .iter_mut()
                        .find(|window| window.subject == open.subject)
                        .expect("opened fixture subject");
                    assert_eq!(window.name, None, "one binding per subject and stream");
                    assert_eq!(
                        open.holds.map(|digest| digest.bytes),
                        window.digest,
                        "seed {}: reopening must name the digest last taken",
                        self.seed
                    );
                    window.name = Some(open.watch);
                }
                WatchTraffic::Sent { stream, event: w::StreamEvent::Opened(opened) } => {
                    assert!(self.streams.insert(opened.hello.stream, stream).is_none());
                }
                WatchTraffic::Sent { stream, event: w::StreamEvent::Delivery(delivery) }
                    if self.stream.and_then(|name| self.streams.get(&name)) == Some(&stream) =>
                {
                    self.sent(&delivery);
                }
                WatchTraffic::Sent { .. } => {}
                WatchTraffic::Received { event, held } => self.received(&event, &held),
            }
        }
    }

    fn slot(&self, name: u64) -> usize {
        self.windows.iter().position(|window| window.name == Some(name)).expect("record for a named watch")
    }

    fn sent(&mut self, delivery: &w::Delivery) {
        let slot = self.slot(delivery.watch);
        let window = &mut self.windows[slot];
        // A later record on this stream follows the pending prefix in order.
        // On a new stream the discarded prefix is not what the client holds.
        let previous = window.pending.back().or(window.taken.as_ref());
        let mut document = watches::delivery(&delivery.document.record, &self.limits).expect("whole wire document");
        self.busy += keep_parts(&mut document, previous);
        let document = Latest::Jig(document);
        assert!(Some(&document) != previous, "seed {}: watch {slot} streamed an equal document", self.seed);
        window.pending.push_back(document);
    }

    fn received(&mut self, event: &w::StreamEvent, held: &[(Handle, Latest)]) {
        match event {
            w::StreamEvent::Opened(opened) => {
                // `me` is implicit: `Opened` must bring it with the stream's
                // name and layouts, even when the prior stream held equal me.
                assert_ne!(self.stream, Some(opened.hello.stream));
                self.stream = Some(opened.hello.stream);
                for window in &mut self.windows {
                    window.name = None;
                    window.answered = false;
                    window.pending.clear();
                }
                let window = &mut self.windows[ME];
                let document = watches::delivery(&opened.me.record, &self.limits).expect("stream's me");
                assert_eq!(latest(held, ME), &Latest::Jig(document));
                window.name = Some(0);
                window.answered = true;
                window.taken = Some(latest(held, ME).clone());
                let mut hash = skein_lib::sha256::Sha256::new();
                hash.update(&w::LAYOUT);
                hash.update(&opened.me.record);
                window.digest = Some(hash.finish());
                window.whole += 1;
            }
            w::StreamEvent::Delivery(record) => {
                let slot = self.slot(record.watch);
                let window = &mut self.windows[slot];
                let document = window.pending.pop_front().expect("delivery observed at the sender");
                assert_eq!(
                    latest(held, slot),
                    &document,
                    "seed {}: watch {slot} did not take the whole document with its retained busy parts",
                    self.seed
                );
                window.taken = Some(document);
                window.answered = true;
                window.digest = Some(record.digest);
                window.whole += 1;
            }
            w::StreamEvent::Unchanged(answer) => {
                let slot = self.slot(answer.watch);
                let window = &mut self.windows[slot];
                assert!(!window.answered && window.digest.is_some(), "unchanged answers only a reopening");
                assert_eq!(Some(latest(held, slot)), window.taken.as_ref());
                window.answered = true;
                self.unchanged += 1;
            }
            w::StreamEvent::Hello(_) | w::StreamEvent::Text(_) | w::StreamEvent::Ended(_) => {
                panic!("seed {}: unexpected watch record {event:?}", self.seed);
            }
        }
    }

    pub fn quiet(&self, story: &Story) {
        for slot in 0..HANDLES.len() {
            self.digest(story, slot);
        }
    }

    pub fn digest(&self, story: &Story, slot: usize) {
        let handle = HANDLES[slot];
        let window = &self.windows[slot];
        assert!(window.answered && window.pending.is_empty(), "watch {handle:?} still in flight");
        let client = story.client.inspection_watch_digest(handle);
        assert_eq!(client, window.digest, "seed {}: digest held by client for {handle:?}", self.seed);
        assert!(client.is_some(), "quiet watch holds a digest");
        assert_eq!(
            client,
            story.watch_digest(self.stream(), window.name.expect("live watch name")),
            "seed {}: client and component disagree about the taken digest for {handle:?}",
            self.seed
        );
    }
}

fn latest(held: &[(Handle, Latest)], slot: usize) -> &Latest {
    &held.iter().find(|(handle, _)| *handle == HANDLES[slot]).expect("received document at its handle").1
}

fn keep_parts(made: &mut c::Delivery, previous: Option<&Latest>) -> usize {
    let mut busy = 0;
    match (made, previous) {
        (c::Delivery::Tasks(tasks), Some(Latest::Jig(c::Delivery::Tasks(held)))) => {
            for row in tasks.rows.iter_mut() {
                let old = held.rows.iter().find(|old| old.chip.task == row.chip.task);
                busy += keep_busy(&mut row.parts, old.map(|old| &old.parts));
            }
        }
        (c::Delivery::Inbox(inbox), Some(Latest::Jig(c::Delivery::Inbox(held)))) => {
            for row in inbox.needs.iter_mut() {
                let old = held.needs.iter().find(|old| old.cursor == row.cursor);
                busy += keep_busy(&mut row.parts, old.map(|old| &old.parts));
            }
        }
        _ => {}
    }
    busy
}

fn keep_busy(parts: &mut List<c::RowPart>, held: Option<&List<c::RowPart>>) -> usize {
    let mut busy = 0;
    for (index, part) in parts.iter_mut().enumerate() {
        if *part == c::RowPart::Failed(c::PartFailure::Busy) {
            busy += 1;
            if let Some(previous) = held.and_then(|held| held.as_slice().get(index)) {
                *part = previous.clone();
            }
        }
    }
    busy
}
