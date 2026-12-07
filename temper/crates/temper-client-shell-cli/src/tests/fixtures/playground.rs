//! The laid playground loses the start exchange and stream together on restart.
use super::*;
use skein_lib::List;
use temper_client_protocol_wire::{self as wire, v1 as f};

const WORDS: &[&[u8]] = &[b"playground", b"start", b"--key", b"playground"];
const JSON_WORDS: &[&[u8]] = &[WORDS[0], WORDS[1], WORDS[2], WORDS[3], b"--json"];
const FORGE: u16 = 1;
const PROJECT: u32 = 1;
const PROVIDER: u32 = 1;

pub(super) struct Restart {
    first: Option<Fd>,
    row: Option<f::PlaygroundState>,
    reads: Vec<Time>,
}

impl Frame {
    pub fn starting_playground(json: bool) -> Self {
        let mut frame = Self::act_words_with(if json { JSON_WORDS } else { WORDS }, small_store(&[]));
        frame.playground = Some(Restart { first: None, row: None, reads: Vec::new() });
        frame.sign_in_then_deliver_me();
        frame
    }
    pub fn restart_playground(&mut self, row: Option<f::PlaygroundState>) {
        let playground = self.playground.as_mut().expect("playground fixture");
        let fd = playground.first.take().expect("start in flight");
        playground.row = row;
        self.sockets.get_mut(&fd).expect("start socket").eof = Some(());
        self.drop_stream();
        self.sign_in_then_deliver_me();
        self.advance_past(crate::limits::native().root.domain.client.domain.backoff.first);
    }
    pub fn playground_runs(&mut self) {
        self.playground.as_mut().expect("playground fixture").row = Some(f::PlaygroundState::Running);
    }
    pub fn playground_reads(&self) -> &[Time] {
        &self.playground.as_ref().expect("playground fixture").reads
    }
    pub(super) fn playground_start_reply(&mut self, fd: Fd, keyed: &w::Keyed) {
        assert_eq!(keyed.owner, w::Owner::Family(w::Family { number: wire::FORGE }));
        assert_eq!(keyed.version, wire::CLIENT_VERSION);
        let envelope = w::FamilyRequest::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&keyed.request))
            .expect("start envelope");
        assert_eq!(envelope.scope, w::Scope::Deployment);
        let request = wire::decode_requesting(&envelope.record, &f::CEILINGS).expect("start request");
        assert_eq!(request.request, f::Request::StartPlayground);
        let playground = self.playground.as_mut().expect("playground fixture");
        if self.acts.len() == 1 {
            playground.first = Some(fd);
            return;
        }
        assert!(playground.first.is_none(), "start still held by the first engine");
        let record = wire::answer(&f::Answer { outcome: f::Outcome::Unknown });
        let owned = w::Owned { owner: keyed.owner.clone(), version: keyed.version, record };
        self.reply(fd, &encode!(w::KeyedAnswer::FinalAnswer(owned)));
    }
    pub(super) fn playground_read_reply(&mut self, fd: Fd, read: w::Owned) {
        let playground = self.playground.as_mut().expect("playground fixture");
        playground.reads.push(self.now);
        let answer = match playground.row.clone() {
            Some(state) => {
                let record = wire::playground_answer(&f::PlaygroundAnswer {
                    state,
                    forge: FORGE,
                    project: Some(PROJECT),
                    provider: PROVIDER,
                    owner: b"playground".as_slice().into(),
                    name: b"widget".as_slice().into(),
                    cues: List::with_capacity(0),
                    tours: List::with_capacity(0),
                });
                w::ReadAnswer::Value(w::Owned { record, ..read })
            }
            None => w::ReadAnswer::None(w::ReadAnswerNone { value: w::ReadNone::Unknown }),
        };
        self.reply(fd, &encode!(answer));
    }
}
