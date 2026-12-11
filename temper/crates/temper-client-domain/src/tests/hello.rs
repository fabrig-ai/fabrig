//! The rail waits for the stream's hello (client/root.md, 1.4).
use super::fixtures as f;
use crate::{Address, Event, Request};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use skein_lib::{Duration, List, Queue, Reader};

pub(super) const STREAM: [u8; 16] = [7; 16];

fn project_reads(out: &mut Queue<Request>) -> u32 {
    let mut count = 0_u32;
    while let Some(request) = out.pop() {
        if let Request::Client { request: jig_client::Request::Exchange { message, .. } } = request {
            let members = match message {
                jig_client::Message::Batch(bytes) => {
                    w::Batch::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap().members
                }
                jig_client::Message::Read(bytes) => List::from_boxed(Box::new([w::Member::Read(
                    w::Owned::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap(),
                )])),
                jig_client::Message::Authorize(_)
                | jig_client::Message::LinkAsk(_)
                | jig_client::Message::ApprovalAsk(_)
                | jig_client::Message::ApprovalRead(_)
                | jig_client::Message::ApprovalDecide(_)
                | jig_client::Message::SignInApproval(_)
                | jig_client::Message::Request(_)
                | jig_client::Message::Watch(_)
                | jig_client::Message::Unwatch(_)
                | jig_client::Message::StreamGone(_)
                | jig_client::Message::SignInLink(_)
                | jig_client::Message::SignInService
                | jig_client::Message::SignOut => List::with_capacity(0),
            };
            for member in &members {
                if let w::Member::Read(read) = member
                    && read.owner == w::Owner::Jig
                    && let w::Read::Project(project) =
                        w::Read::decode(&w::CEILINGS, &mut Reader::new(read.record.as_ref())).unwrap()
                {
                    assert_eq!(project.project, f::PROJECT);
                    count = count.checked_add(1).unwrap();
                }
            }
        }
    }
    count
}
#[test]
fn the_rails_project_is_read_once_in_the_hellos_batch() {
    let limits = f::limits();
    let env = f::env(&limits);
    let address = Address::Home { project: f::PROJECT };
    let mut root = crate::new(&limits, f::SEED);
    let mut out = Queue::uncapped();
    crate::step(
        &mut root,
        &env,
        Event::Start {
            address: address.clone(),
            kept: List::with_capacity(0),
            with: Some(jig_client::With::Transport),
        },
        &mut out,
    );
    crate::settle(&mut root, &env, &mut out);
    let Some(Request::Client { request: jig_client::Request::OpenStream { .. } }) = out.pop() else {
        panic!("stream alone")
    };
    assert!(out.is_empty(), "nothing of the frame or page before the hello");
    crate::step(&mut root, &env, opened(STREAM), &mut out);
    crate::settle(&mut root, &env, &mut out);
    assert_eq!(project_reads(&mut out), 1, "the hello carries the rail's only project read");
    crate::step(&mut root, &env, Event::Went { place: crate::Place::Address(address) }, &mut out);
    crate::settle(&mut root, &env, &mut out);
    assert_eq!(project_reads(&mut out), 0, "opening again does not repeat it");
}

pub(super) fn opened(stream: [u8; 16]) -> Event {
    let mut served = List::with_capacity(2);
    for (owner, version) in [
        (w::Owner::Jig, w::VERSION),
        (
            w::Owner::Family(w::Family { number: temper_client_protocol_wire::FORGE }),
            temper_client_protocol_wire::CLIENT_VERSION,
        ),
    ] {
        served.push(w::Served { owner, first: version, last: version }).unwrap();
    }
    let project = w::MeProject {
        left_out: 0,
        project: f::PROJECT,
        name: jig_client_test_records::wire_text(b"Project-1"),
        role: w::HeldRole::Owner,
        pool: None,
        templates: Box::default(),
        creating: None,
        models: List::with_capacity(0),
        defaults: List::with_capacity(0),
        public: None,
        members: 0,
    };
    let encoded = project.encode(&w::CEILINGS).expect("encode project");
    let length = u32::try_from(encoded.len()).expect("bounded project record");
    let projects = skein_lib::bytes::concat(&[&length.to_be_bytes(), &encoded]);
    let mut me = jig_client_test_records::frame_record();
    me.projects = projects;
    let hello = jig_client_test_records::opened_with_layouts(
        w::Hello { stream, served, heartbeat: Duration::from_secs(30) },
        me,
        &[jig_client_test_records::family_layout(
            temper_client_protocol_wire::FORGE,
            temper_client_protocol_wire::CLIENT_LAYOUT,
        )],
    );
    Event::Client {
        event: jig_client::Event::Streamed {
            message: jig_client::Streamed::Record(hello.encode(&w::CEILINGS).expect("fixture hello")),
        },
    }
}

#[test]
fn the_hello_marks_the_previous_forge_layout_not_served() {
    use temper_client_protocol_wire::{CLIENT_VERSION, FORGE};
    const PREVIOUS_LAYOUT: [u8; 32] = [
        0x90, 0x72, 0xad, 0x64, 0x7d, 0x12, 0xe5, 0xd5, 0x5a, 0x64, 0xea, 0x17, 0x52, 0x87, 0x46, 0x94, 0xa0, 0x9e,
        0xb8, 0x7e, 0xcf, 0x50, 0x17, 0xbb, 0xb8, 0xfa, 0x26, 0x75, 0x7e, 0xc6, 0xa1, 0x01,
    ];
    const OWNERS: &[jig_client::Spoken] =
        &[jig_client::Spoken { family: FORGE, version: CLIENT_VERSION, layout: PREVIOUS_LAYOUT }];
    let mut limits = f::limits();
    limits.client.domain.owners = OWNERS;
    let env = f::env(&limits);
    let mut root = crate::new(&limits, f::SEED);
    let mut out = Queue::uncapped();
    crate::step(
        &mut root,
        &env,
        Event::Start {
            address: Address::Home { project: f::PROJECT },
            kept: List::with_capacity(0),
            with: Some(jig_client::With::Transport),
        },
        &mut out,
    );
    crate::settle(&mut root, &env, &mut out);
    crate::step(&mut root, &env, opened(STREAM), &mut out);
    let link = root.client().link();
    assert_eq!(link.state, jig_client::Link::Live);
    assert_eq!(link.not_served, &[FORGE]);
    assert_eq!(root.forge().served(), crate::forge::Served::OutOfDate);
}
