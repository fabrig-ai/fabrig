//! Strict members and refusal paths shared by the two documents (protocol/setup/playground.md).
use alloc::boxed::Box;
use core::net::SocketAddr;
use jig_protocol_config::{self as config, Path, Segment, What};
use skein_json::{Document, document::Kind};
use skein_lib::{Duration, List, Writer};

pub use temper_engine_service_vocabulary::laying::Refusal;

pub fn why(p: &Path, words: &'static [u8]) -> Refusal {
    Refusal { path: p.clone(), words }
}
pub(crate) fn kind(p: &Path, what: What) -> Refusal {
    let words: &[u8] = match what {
        What::Because(words) => words,
        What::PolicyExecutors { .. } => b"policy executor count exceeds authority.executors",
        What::PolicyBytes { .. } => b"policy snapshot exceeds core.policy_bytes",
        What::NeedsBytes { .. } => b"agent needs exceed fleet.needs_bytes",
        What::PolicyEnvelope { .. } => b"policy bytes exceed the people-v13 codec envelope",
        What::AmendmentEnvelope { .. } => b"amendment bytes exceed the people-v13 codec envelope",
        What::CodecCeiling { .. } => b"required bound exceeds the people-v13 codec ceiling",
        What::CodecArithmetic => b"people-v13 codec bound arithmetic overflows",
        What::StoreCodec => b"effective limits exceed the combined store codec envelope",
        What::Json => b"invalid JSON",
        What::Fixed => b"fixed by the application",
        What::Stored => b"settings live in the store; read them with temper ctl DIR settings show",
        What::Unknown => b"unknown member",
        What::Missing => b"missing",
        What::Duplicate => b"duplicate",
        What::Kind => b"wrong value kind",
        What::Bound => b"past its bound",
        What::SlotsPastHub => b"past this worker's limits.overrides.hub.slots, which must be at least its slots",
        What::Unique => b"must be unique",
        What::Relative => b"relative path must be non-empty with no .. component",
        What::Form
        | What::Refers
        | What::Plaintext
        | What::Confidential
        | What::NoProvider
        | What::Digest
        | What::Reserve { .. }
        | What::Budget { .. }
        | What::Cadence { .. }
        | What::Grace { .. }
        | What::Operations { .. }
        | What::Capacity { .. }
        | What::Message
        | What::Silence
        | What::StopBound
        | What::Override
        | What::ProviderKey { .. }
        | What::Unreadable => b"invalid form",
    };
    why(p, words)
}
pub fn document(bytes: &[u8]) -> Result<Document, Refusal> {
    match config::document(bytes, &config::DocumentLimits { bytes: crate::DOCUMENT_BYTES, tokens: 65_536, depth: 32 }) {
        Ok(d) => Ok(d),
        Err(p) => Err(kind(&p.path, p.what)),
    }
}
pub fn object(d: &Document, at: u32, p: &Path) -> Result<config::read::Object, Refusal> {
    match config::read::Object::new(d, at) {
        Ok(o) => Ok(o),
        Err(w) => Err(kind(p, w)),
    }
}
pub fn required(o: &mut config::read::Object, d: &Document, name: &[u8], p: &Path) -> Result<u32, Refusal> {
    o.member(d, name).ok_or(why(&p.member(name), b"missing"))
}
pub fn finish(o: config::read::Object, d: &Document, p: &Path) -> Result<(), Refusal> {
    let mut ps = config::Problems::empty();
    o.finish(d, p, &mut ps);
    match ps.problems.get(0) {
        Some(p) => Err(kind(&p.path, p.what)),
        None => Ok(()),
    }
}
pub fn text(d: &Document, at: u32, max: u32, p: &Path) -> Result<Box<[u8]>, Refusal> {
    match config::read::text(d, at, max) {
        Ok(v) => Ok(v),
        Err(w) => Err(kind(p, w)),
    }
}
pub fn field(
    o: &mut config::read::Object,
    d: &Document,
    name: &[u8],
    max: u32,
    p: &Path,
) -> Result<Box<[u8]>, Refusal> {
    let at = required(o, d, name, p)?;
    text(d, at, max, &p.member(name))
}
pub fn integer(d: &Document, at: u32, max: u64, p: &Path) -> Result<u64, Refusal> {
    match config::read::integer(d, at, max) {
        Ok(v) => Ok(v),
        Err(w) => Err(kind(p, w)),
    }
}
const PACE_MS_MAX: u64 = 60_000;

/// An inclusive millisecond range, or no override when `pace` is absent.
pub fn pace_range(
    o: &mut config::read::Object,
    d: &Document,
    name: &[u8],
    p: &Path,
) -> Result<Option<(Duration, Duration)>, Refusal> {
    let Some(at) = pace_member(o, d, name, p)? else { return Ok(None) };
    let p = p.member(b"pace").member(name);
    if let Some(token) = d.token(at)
        && token.kind == Kind::ObjectStart
    {
        let mut range = object(d, at, &p)?;
        let min_at = required(&mut range, d, b"min", &p)?;
        let max_at = required(&mut range, d, b"max", &p)?;
        finish(range, d, &p)?;
        let min = integer(d, min_at, PACE_MS_MAX, &p.member(b"min"))?;
        let max_path = p.member(b"max");
        let max = integer(d, max_at, PACE_MS_MAX, &max_path)?;
        if max < min {
            return Err(why(&max_path, b"must be at least min"));
        }
        return Ok(Some((Duration::from_millis(min), Duration::from_millis(max))));
    }
    let fixed = Duration::from_millis(integer(d, at, PACE_MS_MAX, &p)?);
    Ok(Some((fixed, fixed)))
}

fn pace_member(o: &mut config::read::Object, d: &Document, name: &[u8], p: &Path) -> Result<Option<u32>, Refusal> {
    let Some(at) = o.member(d, b"pace") else { return Ok(None) };
    let p = p.member(b"pace");
    let mut o = object(d, at, &p)?;
    let at = o.member(d, name);
    finish(o, d, &p)?;
    Ok(Some(at.ok_or(why(&p.member(name), b"missing"))?))
}
pub fn list(d: &Document, at: u32, min: u32, p: &Path) -> Result<List<u32>, Refusal> {
    bounded_list(d, at, min, crate::ENTRIES, p)
}
pub(crate) fn bounded_list(d: &Document, at: u32, min: u32, max: u32, p: &Path) -> Result<List<u32>, Refusal> {
    match config::read::list(d, at, max) {
        Ok(v) if v.len() >= min => Ok(v),
        Ok(_) => Err(why(p, b"must be non-empty")),
        Err(w) => Err(kind(p, w)),
    }
}
pub fn index(p: &Path, i: usize) -> Path {
    p.child(Segment::Index(u32::try_from(i).expect("bounded list")))
}
pub fn nonempty(v: &[u8], p: &Path) -> Result<(), Refusal> {
    if v.is_empty() { Err(why(p, b"must be non-empty")) } else { Ok(()) }
}
pub fn absolute(v: &[u8], p: &Path) -> Result<(), Refusal> {
    if !v.starts_with(b"/") || v.contains(&0) { Err(why(p, b"must be an absolute path without NUL")) } else { Ok(()) }
}
pub fn listen(d: &Document, at: u32, p: &Path) -> Result<SocketAddr, Refusal> {
    let mut ps = config::Problems::empty();
    let addr = config::address::read(d, at, p, &mut ps);
    if let Some(p) = ps.problems.get(0) {
        return Err(kind(&p.path, p.what));
    }
    let socket = match addr {
        Some(config::Address::Addr(a)) => a.socket(),
        Some(config::Address::Host { .. }) | None => None,
    };
    match socket {
        Some(a) if a.ip().is_loopback() => Ok(a),
        Some(_) | None => Err(why(p, b"must be a loopback socket address")),
    }
}
pub fn is_null(d: &Document, at: u32) -> bool {
    match d.token(at) {
        Some(t) => t.kind == Kind::Null,
        None => false,
    }
}
pub fn joined(parts: &[&[u8]]) -> Box<[u8]> {
    let mut len = 0_usize;
    for part in parts {
        len = len.checked_add(part.len()).expect("bounded names");
    }
    let mut out = Writer::new(len);
    for part in parts {
        out.put(part).expect("measured name");
    }
    out.finish()
}
