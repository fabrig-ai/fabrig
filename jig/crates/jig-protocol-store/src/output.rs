//! Output records at their registered layout (protocol/store/output.md, 7).
pub(crate) mod read;
pub(crate) mod write;
use crate::{Store, codec, keys, registry::Frame};
use alloc::boxed::Box;
use jig_domain_core_vocabulary as core;

pub(crate) fn place_key(store: &Store, task: u64, attempt: u64, process: u32) -> Option<Box<[u8]>> {
    keys::encode_own(&keys::Own::OutputPlace { task, attempt, process }, store.limits.store.key)
}

pub(crate) fn places(task: u64) -> skein_kv::Range {
    let mut writer = skein_kv::KeyWriter::new(10);
    writer.tag(keys::COMPONENT).tag(keys::OUTPUT_PLACES).u64(task);
    skein_kv::Range::prefix(&writer.finish().expect("fixed output place prefix"))
}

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
