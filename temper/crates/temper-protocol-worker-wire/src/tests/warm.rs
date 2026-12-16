//! The warm job (temper/docs/design/domain/worker/jobs.md, kind 11) and the
//! hello's bases (temper/docs/design/protocol/channel.md, 2).
use crate::v1::{self, Record};
use skein_lib::{List, Reader, Writer, bytes::zeroed};

const NAME_BYTES: usize = 1_024;
const REMOTE_BYTES: usize = 1_024;
const BASES: u32 = 256;
const HEAD: [u8; 32] = [7; 32];
// The ceiling of the hello's application part (jig/docs/design/protocol/channel/records.md, 1).
const HELLO_BYTES: u64 = 1_048_576;

fn repeated(byte: u8, len: usize) -> Box<[u8]> {
    let mut bytes = zeroed(len);
    bytes.fill(byte);
    bytes
}

fn request(repository_bytes: usize, branch_bytes: usize) -> v1::WarmRequest {
    v1::WarmRequest { repository: repeated(b'r', repository_bytes), branch: repeated(b'b', branch_bytes), head: HEAD }
}

#[test]
fn a_warm_spec_round_trips_as_a_commandless_job() {
    let limits = v1::CEILINGS;
    let request = request(NAME_BYTES, NAME_BYTES);
    let bytes = crate::warm_spec(&request, &limits).expect("both names at their ceilings fit");
    let mut reader = Reader::new(&bytes);
    let spec = v1::JobSpec::decode(&limits, &mut reader).unwrap();
    assert!(reader.is_empty());
    assert!(spec.command.is_empty());
    assert_eq!((spec.refusal, spec.result, spec.outdated), (false, crate::WARM_RESULT_BYTES, false));
    let mut reader = Reader::new(&spec.request);
    assert_eq!(v1::WarmRequest::decode(&limits, &mut reader).unwrap(), request);
    assert!(reader.is_empty());
    assert_eq!(crate::WARM_SPEC_BYTES, 4_096);
    assert!(bytes.len() <= usize::try_from(crate::WARM_SPEC_BYTES).unwrap());
}

#[test]
fn a_warm_spec_refuses_either_name_past_its_ceiling() {
    for (repository_bytes, branch_bytes) in [(NAME_BYTES + 1, NAME_BYTES), (NAME_BYTES, NAME_BYTES + 1)] {
        assert!(
            crate::warm_spec(&request(repository_bytes, branch_bytes), &v1::CEILINGS).is_none(),
            "repository has {repository_bytes} bytes and branch has {branch_bytes} bytes"
        );
    }
}

#[test]
fn a_warm_result_distinguishes_a_warmed_head_from_no_hook() {
    let limits = v1::CEILINGS;
    let mut warmed = Writer::new(1 + HEAD.len());
    warmed.put(&[0]).unwrap();
    warmed.put(&HEAD).unwrap();
    let warmed = warmed.finish();
    for (end, expected) in
        [(v1::WarmEnd::Warmed(v1::WarmedHead { head: HEAD }), warmed.as_ref()), (v1::WarmEnd::NoHook, b"\x01")]
    {
        let result = v1::WarmResult { end };
        let bytes = result.encode(&limits).unwrap();
        assert_eq!(&*bytes, expected);
        let mut reader = Reader::new(&bytes);
        assert_eq!(v1::WarmResult::decode(&limits, &mut reader).unwrap(), result);
        assert!(reader.is_empty());
    }
    assert_eq!(crate::WARM_RESULT_BYTES, 512);
    assert!(v1::WarmResult::encoded_bound(&limits).unwrap() <= u64::from(crate::WARM_RESULT_BYTES));
}

fn bases(count: u32, remote_bytes: usize) -> v1::Bases {
    let mut bases = List::with_capacity(count);
    for index in 0..count {
        let [first, ..] = index.to_le_bytes();
        let head = [first; HEAD.len()];
        bases.push(v1::Base { remote: repeated(b'r', remote_bytes), head }).unwrap();
    }
    v1::Bases { bases }
}

#[test]
fn the_largest_bases_list_round_trips_in_hello_order() {
    let limits = v1::CEILINGS;
    let bases = bases(BASES, REMOTE_BYTES);
    let bytes = bases.encode(&limits).unwrap();
    // One four-byte count, then a four-byte length, remote and head per base.
    let bound = 4 + u64::from(BASES) * (4 + u64::try_from(REMOTE_BYTES + HEAD.len()).unwrap());
    assert_eq!(u64::try_from(bytes.len()).unwrap(), bound);
    assert_eq!(v1::Bases::encoded_bound(&limits), Some(bound));
    assert!(bound <= HELLO_BYTES);
    let mut reader = Reader::new(&bytes);
    assert_eq!(v1::Bases::decode(&limits, &mut reader).unwrap(), bases);
    assert!(reader.is_empty());
}

#[test]
fn bases_refuse_a_count_or_remote_past_its_ceiling() {
    for (count, remote_bytes, path) in
        [(BASES + 1, REMOTE_BYTES, v1::paths::BASES_BASES), (1, REMOTE_BYTES + 1, v1::paths::BASE_REMOTE)]
    {
        assert_eq!(
            bases(count, remote_bytes).encode(&v1::CEILINGS).err(),
            Some(v1::Problem { path, reason: skein_codec::Reason::Bound })
        );
    }
}
