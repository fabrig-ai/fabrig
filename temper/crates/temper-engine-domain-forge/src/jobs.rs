//! Merge and close job specs name the hook the worker finds by the job's kind
//! (temper/docs/design/protocol/hooks.md, 4.2; temper/docs/design/protocol/wires.md, 8).
use alloc::boxed::Box;
use skein_forge::api::Commit;
use skein_lib::{List, bytes};
use temper_protocol_worker_wire::{
    CLOSE_RESULT_BYTES, DEFAULT_JOB_RESULT_BYTES,
    v1::{self, Record},
};

pub const CLOSE_HOOK: &[u8] = b".temper/hooks/close";
const MERGE_HOOK: &[u8] = b".temper/hooks/merge";

fn hook_spec(repository: &[u8], hook: &[u8], request: Box<[u8]>, refusal: bool) -> v1::JobSpec {
    v1::JobSpec {
        command: bytes::concat(&[repository, b"/", hook]),
        request,
        refusal,
        result: if refusal { CLOSE_RESULT_BYTES } else { DEFAULT_JOB_RESULT_BYTES },
        outdated: refusal,
    }
}

fn merge_spec(repository: &[u8], head: &Commit, base: &Commit) -> v1::JobSpec {
    let mut request = List::with_capacity(164);
    crate::routing::append(&mut request, b"{\"version\":1,\"head\":\"");
    crate::routing::append(&mut request, &crate::commit_text(head));
    crate::routing::append(&mut request, b"\",\"base\":\"");
    crate::routing::append(&mut request, &crate::commit_text(base));
    crate::routing::append(&mut request, b"\"}");
    hook_spec(repository, MERGE_HOOK, request.into_boxed(), false)
}

fn fits(spec: &v1::JobSpec, bound: u32) -> bool {
    match spec.measure(&v1::CEILINGS) {
        Ok(size) => size <= bound,
        Err(_) => false,
    }
}

pub(crate) fn merge_fits(repository: &[u8], head: &Commit, base: &Commit, bound: u32) -> bool {
    fits(&merge_spec(repository, head, base), bound)
}

#[must_use]
pub fn merge(repository: &[u8], head: &Commit, base: &Commit, bound: u32) -> Option<Box<[u8]>> {
    encode(&merge_spec(repository, head, base), bound)
}

#[must_use]
pub fn close(repository: &[u8], request: &[u8], bound: u32) -> Option<Box<[u8]>> {
    encode(&hook_spec(repository, CLOSE_HOOK, bytes::copy_of(request), true), bound)
}

/// The commandless head job (temper/docs/design/domain/worker/jobs.md, 2).
#[must_use]
pub fn head(goal: u64, source: &Commit, base: &Commit, bound: u32) -> Option<Box<[u8]>> {
    let request = bytes::concat(&[
        b"{\"version\": 1, \"goal\": ",
        &crate::routing::decimal(goal),
        b", \"source\": \"",
        &crate::commit_text(source),
        b"\", \"base\": \"",
        &crate::commit_text(base),
        b"\"}",
    ]);
    encode(&commandless(request), bound)
}

/// The commandless write job carries the decoded member parameter byte for byte.
#[must_use]
pub fn write(request: Box<[u8]>, bound: u32) -> Option<Box<[u8]>> {
    encode(&commandless(request), bound)
}

/// Check the written parameter before registration; jobs also validate their own requests.
#[must_use]
pub fn valid_written_parameter(encoded: &[u8], bound: u32) -> bool {
    let Some(bytes) = temper_protocol_worker_wire::decode_written_parameter(encoded) else { return false };
    let Some(request) = temper_protocol_worker_wire::decode_write_request(&bytes) else { return false };
    !request.files.is_empty() && written_paths(request.files.as_slice()) && fits(&commandless(bytes), bound)
}

fn written_paths(files: &[v1::WriteFile]) -> bool {
    let mut paths = skein_lib::Set::with_capacity(u32::try_from(files.len()).expect("bounded write paths"));
    for file in files {
        let path = file.path.as_ref();
        if !written_path(path) || paths.contains(&path) {
            return false;
        }
        paths.insert(path).expect("one entry per file");
    }
    true
}

fn written_path(path: &[u8]) -> bool {
    if path == b".temper/ways.toml" {
        return true;
    }
    let stem = if let Some(name) = path.strip_prefix(b".temper/ways/") {
        name.strip_suffix(b".toml")
    } else if let Some(name) = path.strip_prefix(b".temper/charters/") {
        name.strip_suffix(b".md")
    } else {
        None
    };
    if let Some(stem) = stem { !stem.is_empty() && !stem.contains(&b'/') && !stem.contains(&0) } else { false }
}

fn commandless(request: Box<[u8]>) -> v1::JobSpec {
    v1::JobSpec { command: Box::new([]), request, refusal: false, result: DEFAULT_JOB_RESULT_BYTES, outdated: false }
}

/// Space for a request inside the write job's commandless envelope
/// (temper/docs/design/domain/worker/jobs.md, 2).
#[must_use]
pub fn write_request_room() -> u32 {
    let empty = commandless(Box::new([]));
    let overhead = empty.measure(&v1::CEILINGS).expect("empty write job envelope fits");
    temper_protocol_worker_wire::WRITE_SPEC_BYTES.saturating_sub(overhead)
}

fn encode(spec: &v1::JobSpec, bound: u32) -> Option<Box<[u8]>> {
    if !fits(spec, bound) {
        return None;
    }
    spec.encode(&v1::CEILINGS).ok()
}

/// Check the offered commit without a push (temper/docs/design/domain/copies/offers.md, 4).
#[must_use]
pub fn finish(bound: u32, result: u32, hook: bool, push: bool) -> Option<Box<[u8]>> {
    let request = v1::FinishRequest { hook, push }.encode(&v1::CEILINGS).ok()?;
    encode(
        &v1::JobSpec {
            command: Box::from(b".temper/hooks/finish".as_slice()),
            request,
            refusal: false,
            result,
            outdated: false,
        },
        bound,
    )
}

pub(crate) enum Finish {
    Passed(Option<Commit>),
    Refused(Box<[u8]>),
    Stale,
    Invalid,
}

pub(crate) fn finished(bytes: &[u8]) -> Finish {
    let mut reader = skein_lib::Reader::new(bytes);
    let Ok(record) = v1::FinishAnswer::decode(&v1::CEILINGS, &mut reader) else {
        return Finish::Invalid;
    };
    if !reader.is_empty() {
        return Finish::Invalid;
    }
    match record {
        v1::FinishAnswer::Passed(passed) => Finish::Passed(passed.commit),
        v1::FinishAnswer::Refused(why) => Finish::Refused(why.output),
        v1::FinishAnswer::Changed(files) => {
            let mut words = List::uncapped();
            crate::routing::append(&mut words, b"finish changed tracked files:");
            for path in &files.files {
                crate::routing::append(&mut words, b"\n");
                crate::routing::append(&mut words, path);
            }
            Finish::Refused(words.into_boxed())
        }
        v1::FinishAnswer::Stale => Finish::Stale,
    }
}

// Land job records carry their request unchanged inside the JobSpec envelope.
pub use v1::{Land, LandCombine, LandMember, LandRequest};

/// The commandless direct landing job (temper/docs/design/domain/worker/jobs.md, kind 10).
#[must_use]
pub fn land(bound: u32, request: &LandRequest) -> Option<Box<[u8]>> {
    let request = request.encode(&v1::CEILINGS).ok()?;
    let spec = v1::JobSpec { result: temper_protocol_worker_wire::LAND_RESULT_BYTES, ..commandless(request) };
    encode(&spec, bound.min(temper_protocol_worker_wire::LAND_SPEC_BYTES))
}

/// Read the immutable request again when the job claims its workspace.
#[must_use]
pub fn land_request(bytes: &[u8]) -> Option<LandRequest> {
    if skein_lib::len_u64(bytes.len()) > u64::from(temper_protocol_worker_wire::LAND_SPEC_BYTES) {
        return None;
    }
    let mut reader = skein_lib::Reader::new(bytes);
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut reader).ok()?;
    temper_protocol_worker_wire::decode_land_request(&spec, &v1::CEILINGS)
}

#[derive(PartialEq, Eq, Debug)]
pub enum LandAnswer {
    Landed { commit: Commit },
    Conflict { files: Box<[Box<[u8]>]> },
    Stale { tip: Option<Commit> },
    Invalid,
}

/// Decode a kind-10 answer in full; malformed bytes are not a landing outcome.
#[must_use]
pub fn landed(bytes: &[u8]) -> LandAnswer {
    if skein_lib::len_u64(bytes.len()) > u64::from(temper_protocol_worker_wire::LAND_RESULT_BYTES) {
        return LandAnswer::Invalid;
    }
    let mut reader = skein_lib::Reader::new(bytes);
    let Ok(answer) = v1::LandAnswer::decode(&v1::CEILINGS, &mut reader) else { return LandAnswer::Invalid };
    match answer {
        v1::LandAnswer::Landed(value) => LandAnswer::Landed { commit: value.commit },
        v1::LandAnswer::Conflict(value) if !value.files.is_empty() => {
            for path in &value.files {
                if path.is_empty() {
                    return LandAnswer::Invalid;
                }
            }
            LandAnswer::Conflict { files: value.files.into_boxed() }
        }
        v1::LandAnswer::Conflict(_) => LandAnswer::Invalid,
        v1::LandAnswer::Stale(value) => LandAnswer::Stale { tip: value.tip },
    }
}

#[cfg(test)]
mod tests;
