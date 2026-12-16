//! Worker greetings and transcript-tail reads shared by memory and owner-set stories (jig/docs/design/domain/testing.md, 9).
use crate::world::World;
use jig_domain_link::{Hello, Hosting};
use jig_test_domain as root;
use skein_lib::{Duration, Token};

pub fn hello(world: &mut World) {
    hello_hosting(world, Box::new([]));
}

pub fn hello_hosting(world: &mut World, hosting: Box<[Hosting]>) {
    hello_with_slots(world, hosting, 1);
}

pub fn hello_with_slots(world: &mut World, hosting: Box<[Hosting]>, slots: u32) {
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(Token::new(7)),
        jig_domain_core::engine::host::In::Hello {
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: Duration::from_millis(100),
                slots,
                workstreams: Box::new([]),
                hosting,
            },
        },
    )));
}

#[must_use]
pub fn tail(world: &World) -> Option<&[u8]> {
    world.assigned.as_ref().expect("chat assignment").brief.iter().find_map(|section| {
        if let jig_domain_brief::GatherPlaced::Core { kind: jig_domain_brief::Core::TranscriptTail, text, .. } = section
        {
            Some(text.as_ref())
        } else {
            None
        }
    })
}

pub const SEED: u64 = 118;
