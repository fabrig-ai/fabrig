//! Boundary observations for a referee of whole-document watches.
use super::{Front, Story};
use jig_client::{Event, Handle, Latest, Link, Message, With};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_protocol_engine_clients::{Streamed, ToTransport};
use skein_lib::{Duration, List, Reader, Token};

pub enum WatchTraffic {
    Open(w::Open),
    Sent { stream: Token, event: w::StreamEvent },
    Received { event: w::StreamEvent, held: Vec<(Handle, Latest)> },
}

pub(super) struct Trace {
    handles: Box<[Handle]>,
    traffic: Vec<WatchTraffic>,
    pub(super) stream_openings: Vec<Option<[u8; 16]>>,
}

impl Trace {
    pub(super) fn exchange(&mut self, message: &Message) {
        match message {
            Message::Watch(bytes) => self.traffic.push(WatchTraffic::Open(
                w::Open::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("client opening"),
            )),
            Message::Batch(bytes) => {
                let batch = w::Batch::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("client batch");
                for member in batch.members.into_boxed() {
                    if let w::Member::Open(open) = member {
                        self.traffic.push(WatchTraffic::Open(open));
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn sent(&mut self, message: &ToTransport) {
        if let ToTransport::Streamed { stream, message: Streamed::Record(record) } = message {
            self.traffic.push(WatchTraffic::Sent { stream: *stream, event: decode(record) });
        }
    }

    pub(super) fn received(&mut self, client: &jig_client::Client, event: w::StreamEvent) {
        let held = self
            .handles
            .iter()
            .filter_map(|handle| Some((*handle, client.document(*handle)?.latest?.clone())))
            .collect();
        self.traffic.push(WatchTraffic::Received { event, held });
    }
}

pub(super) fn decode(record: &[u8]) -> w::StreamEvent {
    w::StreamEvent::decode(&w::CEILINGS, &mut Reader::new(record)).expect("observed stream record")
}

impl Front {
    /// Observe each opening, streamed record and the documents after taking it.
    pub fn trace_watches(&mut self, handles: Box<[Handle]>) {
        self.watch_trace = Some(Trace { handles, traffic: Vec::new(), stream_openings: Vec::new() });
    }

    pub fn take_stream_openings(&mut self) -> Vec<Option<[u8; 16]>> {
        std::mem::take(&mut self.watch_trace.as_mut().expect("watch traffic observation enabled").stream_openings)
    }

    pub fn take_watch_traffic(&mut self) -> Vec<WatchTraffic> {
        std::mem::take(&mut self.watch_trace.as_mut().expect("watch traffic observation enabled").traffic)
    }
}

impl Story {
    /// Keep seeded splits on new connections without pacing a whole record
    /// through many tiny fragments when the story is about delivery order.
    pub fn fragments_up_to(&mut self, most: usize) {
        self.net.fragments_up_to(most);
    }

    /// Slow the first client's stream, not its exchanges.
    pub fn slow_watches(&mut self, span: Duration) {
        self.net.slow(super::CLIENT, span);
    }

    #[must_use]
    pub fn watch_digest(&self, stream: [u8; 16], watch: u64) -> Option<[u8; 32]> {
        self.engine.component.inspection_watch_digest(stream, watch)
    }

    #[must_use]
    pub fn watches_quiet(&self) -> bool {
        let domain = &self.engine.driver.world.domain;
        self.deliveries_taken()
            && self.net.streams_drained()
            && domain.quiescent()
            && domain.core().inspection_read_loads() == 0
    }

    /// A fresh client on the same sign-in (so its me has the same expiry).
    pub fn same_sign_in_client(&mut self, within: Duration) {
        assert!(self.second.is_none(), "one fresh client");
        let credential = self.client.link().credential.cloned().expect("first client signed in");
        let mut second = Front::new(self.front.seed.checked_add(1).expect("second seed"));
        second.event(self.now, Event::Start { kept: List::with_capacity(0) });
        second.event(self.now, Event::SignIn { with: With::Held(credential) });
        self.second = Some(second);
        assert!(
            self.run_until(|s| s.second().client.link().state == Link::Live, within),
            "fresh client on same sign-in"
        );
    }

    pub fn watch_second(&mut self, handle: Handle, subject: jig_client::Watchable) {
        let second = self.second.as_mut().expect("second client attached");
        second.subjects.insert(handle, subject.clone());
        second.event(self.now, jig_client::Event::Watch { handle, subject });
    }
}
