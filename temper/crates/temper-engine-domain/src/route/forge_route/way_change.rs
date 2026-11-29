//! Read the recorded change policy against the jig core's retained charter settings.
use super::{Domain, forge_change};
use alloc::boxed::Box;
use temper_engine_domain_forge::change_way::ChangeWay;
use temper_engine_domain_ways::work::change;

pub(super) use change::delegate;

pub(super) fn read(domain: &Domain, task: u64, text: &[u8]) -> Option<(Box<ChangeWay>, forge_change::Route)> {
    change::read(domain.engine.core(), task, text)
}
