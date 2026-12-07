//! The ctl tools for chat attendance, standing offers, Decided for you,
//! project dials, finding readouts, task amendments and deployment status.
//! See temper/docs/design/client/ctl/tools-reads.md and tools-acts.md, 1.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod amend;
pub mod attention;
pub mod decided;
pub mod dial;
pub mod finding_delivery;
pub mod finding_read;
pub mod inbox;
pub mod status;

use alloc::boxed::Box;
use jig::{
    Printed,
    runner::{Called, Out},
};
use jig_client::{Answered, Family, Outcome, Watchable, contract as c};
use skein_lib::{Queue, Reader};
use temper_client_domain_forge::forge;
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};
use temper_client_tools_jig::jig;

fn family(bytes: Box<[u8]>) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}

fn forge_answer(outcome: &Outcome, forge_limits: forge::Limits) -> Option<w::Outcome> {
    let Outcome::Answered(Answered::Family(record)) = outcome else { return None };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    let bounds = forge::wire_limits(&forge_limits)?;
    let mut reader = Reader::new(&record.bytes);
    let answer = w::Answer::decode(&bounds, &mut reader).ok()?;
    reader.is_empty().then_some(answer.outcome)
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
pub mod revision;
