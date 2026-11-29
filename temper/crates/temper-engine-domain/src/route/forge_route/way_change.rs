//! Read the recorded change policy against the jig core's retained charter settings.
use super::{Domain, forge_change};
use alloc::boxed::Box;
use temper_engine_domain_forge::change_way::{ChangeWay, WayCharter};
use temper_engine_domain_ways::work::change;
use temper_protocol_temper_dir as dir;

pub(super) use change::delegate;

pub(super) fn read(domain: &Domain, task: u64, text: &[u8]) -> Option<(Box<ChangeWay>, forge_change::Route)> {
    change::read(domain.engine.core(), task, text)
}

pub(super) fn charter(domain: &Domain, task: u64, choice: dir::GateCharter) -> Option<WayCharter> {
    change::charter(domain.engine.core(), task, choice)
}
