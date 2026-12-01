//! The ctl tools for chat attendance, standing offers and Decided for you,
//! and finding readouts.
//! See temper/docs/design/client/ctl/tools-reads.md and tools-acts.md, 1.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod attention;
pub mod decided;
pub mod finding_delivery;
pub mod finding_read;
pub mod inbox;

use alloc::boxed::Box;
use jig::{
    Printed,
    runner::{Called, Out},
};
use jig_client::{Family, Watchable, contract as c};
use skein_lib::Queue;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_client_tools_jig::jig;

fn family(bytes: Box<[u8]>) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}

fn watch(scope: c::Scope, watch: w::Watch) -> Watchable {
    Watchable::Family {
        scope,
        window: c::Window { rows: 0, after: None },
        record: family(wire::watching(&w::Watching { watch })),
    }
}

fn finish(called: Called, printed: Printed, out: &mut Queue<Out>) {
    out.push(Out::Printed { number: called.number, printed });
}
