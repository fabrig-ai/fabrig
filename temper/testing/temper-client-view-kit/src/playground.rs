//! Toured playground records for semantic view fixtures.
use jig_client::{Down, Family, Readable, UnlinkedRequest, Up};
use skein_lib::{Env, List, Queue, Time, Token};
use temper_client_domain::{Domain, Event, Limits, Request};
use temper_client_protocol_wire::{self as wire, v1 as w};

pub const PAIR: &[u8] = b"pair";
pub const PAIR_TITLE: &[u8] = b"Pair on a change";
pub const MILESTONE: &[u8] = b"milestone";
pub const MILESTONE_TITLE: &[u8] = b"Run a milestone";
pub const OFFER_WORDS: &[u8] = b"Look at the standing pair offer.";

#[must_use]
pub fn answer(reached: Option<w::TourReached>, other_started: bool) -> w::PlaygroundAnswer {
    let pair = w::PlaygroundTour {
        name: PAIR.into(),
        title: PAIR_TITLE.into(),
        length: b"About two minutes".as_slice().into(),
        request: b"Snap shapes to a grid while dragging".as_slice().into(),
        steps: List::from_boxed(Box::new([
            w::TourStep {
                title: b"Send the request".as_slice().into(),
                words: b"The request is in the chat.".as_slice().into(),
                points_at: None,
                when: w::TourWhen::Request,
                panel: None,
            },
            w::TourStep {
                title: b"A standing offer".as_slice().into(),
                words: OFFER_WORDS.into(),
                points_at: Some(w::TourPoint::Offer),
                when: w::TourWhen::Offer,
                panel: None,
            },
            w::TourStep {
                title: b"A landed change".as_slice().into(),
                words: b"The change is on the home branch.".as_slice().into(),
                points_at: None,
                when: w::TourWhen::Landed,
                panel: None,
            },
        ])),
        started: reached.is_some(),
        reached,
        chat: None,
        work: None,
        answered_question: None,
    };
    let other = w::PlaygroundTour {
        name: MILESTONE.into(),
        title: MILESTONE_TITLE.into(),
        length: b"About three minutes".as_slice().into(),
        request: b"Run the whiteboard milestone".as_slice().into(),
        steps: List::from_boxed(Box::new([w::TourStep {
            title: b"Start the milestone".as_slice().into(),
            words: b"The request is in the chat.".as_slice().into(),
            points_at: None,
            when: w::TourWhen::Request,
            panel: None,
        }])),
        started: other_started,
        reached: None,
        chat: None,
        work: None,
        answered_question: None,
    };
    w::PlaygroundAnswer {
        forge: crate::FORGE,
        project: Some(crate::PROJECT),
        provider: 17,
        owner: b"playground".as_slice().into(),
        name: b"whiteboard".as_slice().into(),
        state: w::PlaygroundState::Running,
        cues: List::with_capacity(0),
        tours: List::from_boxed(Box::new([pair, other])),
    }
}

fn step(root: &mut Domain, limits: &Limits, event: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    temper_client_domain::step(root, &Env { limits: *limits, now: Time::ZERO, wall: crate::NOW }, event, &mut out);
    out
}

/// Deliver a Forges invalidation and answer the ordinary fresh read it gives.
pub fn refresh(root: &mut Domain, limits: &Limits, watch: Token, revision: u32, answer: &w::PlaygroundAnswer) {
    let read = invalidate(root, limits, watch, revision);
    step(
        root,
        limits,
        Event::Client {
            event: jig_client::Event::Up {
                up: Up::ReadDone {
                    read,
                    result: jig_client::Readout::Family {
                        family: wire::FORGE,
                        record: Some(wire::playground_answer(answer)),
                    },
                },
            },
        },
    );
}

/// Deliver a Forges invalidation and hold the read for a scripted terminal.
pub fn invalidate(root: &mut Domain, limits: &Limits, watch: Token, revision: u32) -> Token {
    let bytes = wire::forges(&w::Forges {
        playground_revision: revision,
        forges: List::with_capacity(0),
        full: List::with_capacity(0),
        linked: false,
    });
    let digest = skein_lib::state_digest(&bytes);
    let out = step(
        root,
        limits,
        Event::Client {
            event: jig_client::Event::Up {
                up: Up::FamilyDelivered {
                    watch,
                    record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
                    digest,
                },
            },
        },
    );
    read_in(&out).expect("playground read after invalidation")
}

#[must_use]
pub fn read_in(out: &Queue<Request>) -> Option<Token> {
    let mut asked = None;
    for request in out {
        if let Request::Unlinked {
            request: UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Family { record, .. } } },
        } = request
            && wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read == w::Read::Playground
        {
            assert!(asked.replace(*read).is_none());
        }
    }
    asked
}

/// Project a reached step and dismiss it without changing its reached revision.
pub fn focus(root: &mut Domain, limits: &Limits, watch: Token, targets: w::TourFocus) {
    refresh(
        root,
        limits,
        watch,
        1,
        &answer(Some(w::TourReached { step: 2, revision: 1, focus: Some(targets), since: None }), false),
    );
    assert!(root.playground_guide_open());
    step(
        root,
        limits,
        Event::Act {
            action: temper_client_domain::Action::Playground(temper_client_domain::PlaygroundAct::CloseGuide),
        },
    );
}
