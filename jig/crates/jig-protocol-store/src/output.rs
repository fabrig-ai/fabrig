//! Output records at their registered layout (protocol/store/output.md, 7).
use crate::{Store, codec, registry::Frame};
use alloc::boxed::Box;
use jig_domain_core_vocabulary as core;

pub(crate) fn stored(store: &Store, record: &core::OutputRecord) -> Option<Box<[u8]>> {
    if !store.registry.has_frame(Frame::Output) {
        return None;
    }
    let mut bytes = codec::core::output(record, &store.codec_limits).ok()?;
    store.registry.write_frame(Frame::Output, &mut bytes)?;
    Some(bytes)
}

pub(crate) fn read(store: &mut Store, bytes: &mut [u8]) -> Option<core::OutputRecord> {
    if !store.registry.has_frame(Frame::Output) {
        return None;
    }
    let bytes = store.registry.read_frame(Frame::Output, bytes, &mut store.frame_work)?;
    codec::core::read_output(bytes, &store.codec_limits).ok()
}
