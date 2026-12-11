//! The selected work's pull number and repository, from its keyed forge watch (temper/docs/design/client/pages/piece.md, 3).
use crate::forge;
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest};
use temper_client_protocol_wire as wire;

#[derive(Debug)]
pub struct PullRequest {
    pub forge: u16,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub number: u64,
}

pub(in crate::pages) fn watched(
    client: &Client,
    handle: Handle,
    task: u64,
    limits: forge::Limits,
) -> Option<PullRequest> {
    let document = client.document(handle)?;
    if document.too_large.is_some() {
        return None;
    }
    let Latest::Family(record) = document.latest? else { return None };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    let panel = wire::decode_change_panel(&record.bytes, &forge::wire_limits(&limits)?)?;
    if panel.task != task {
        return None;
    }
    Some(PullRequest { forge: panel.forge, owner: panel.owner, name: panel.name, number: panel.pull?.number })
}
