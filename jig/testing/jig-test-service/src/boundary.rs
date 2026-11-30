//! The caller's startup values and the engine's temporary ports (service.md, 7).
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_protocol_config::Problems;
use jig_test_domain as root;
use skein_lib::Secret;

pub use jig_protocol_config::Files;
#[derive(Debug)]
pub struct Seeds {
    pub deployment: [u8; 16],
    /// The installation's identifier drawn for a first start; a later start
    /// sends the one its store keeps (configuration.md, 7).
    pub installation: [u8; 16],
    pub seed: u64,
    pub crypto: Secret,
}
#[derive(PartialEq, Eq, Debug)]
pub enum End {
    Drained,
    Aborted,
    Stopped(Stop),
}
#[derive(PartialEq, Eq, Debug)]
pub enum Stop {
    CommitFailed {
        number: u64,
    },
    Start(Problems),
    /// The component that rejected the event, and its safe io failure, if any.
    Listener {
        component: Option<&'static str>,
        error: Option<skein_io::Error>,
    },
    StoreOpen {
        phase: Option<core::start::Phase>,
        failure: jig_protocol_store::restore::OpenFailure,
    },
    StorePage {
        phase: Option<core::start::Phase>,
        failure: jig_protocol_store::restore::Failure,
    },
    StartCore {
        phase: Option<core::start::Phase>,
        failure: core::start::Failure,
    },
}
#[derive(Debug)]
pub enum PartyOutput {
    Held(root::Delivery),
    Now(core::Now),
    Immediate(core::engine::party::Out),
    Assemble(core::engine::host::Assemble),
    Busy(Box<root::Event>),
}
