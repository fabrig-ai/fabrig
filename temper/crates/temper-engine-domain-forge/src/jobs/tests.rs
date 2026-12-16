//! The land job's typed request and receipt, inside the ordinary job envelope.
use super::{Land, LandAnswer, LandCombine, LandMember, LandRequest, land, land_request, landed};
use skein_lib::{List, Reader};
use temper_protocol_worker_wire::{
    LAND_RESULT_BYTES, LAND_SPEC_BYTES,
    v1::{self, Record},
};

#[test]
fn land_jobs_build_both_requests_and_read_only_complete_answers() {
    for mode in [
        Land::Member(LandMember {
            change: 42,
            head: [3; 32],
            message: b"A merge".as_slice().into(),
            squash: b"A squash".as_slice().into(),
            combine: LandCombine::Squash,
            head_trailers: true,
            upstream: Some([4; 32]),
        }),
        Land::Commit(v1::Commit { commit: [5; 32] }),
    ] {
        let request = LandRequest { branch: b"main".as_slice().into(), tip: [2; 32], land: mode };
        let bytes = land(LAND_SPEC_BYTES, &request).expect("commandless spec");
        let size = u32::try_from(bytes.len()).expect("bounded spec");
        assert_eq!(land(size, &request).as_deref(), Some(bytes.as_ref()));
        assert!(land(size.checked_sub(1).expect("nonempty spec"), &request).is_none());
        let mut reader = Reader::new(&bytes);
        let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut reader).expect("ordinary job envelope");
        assert!(reader.is_empty());
        assert!(spec.command.is_empty());
        assert_eq!(spec.result, LAND_RESULT_BYTES);
        assert_eq!(spec.request, request.encode(&v1::CEILINGS).expect("typed request"));
        assert_eq!(land_request(&bytes), Some(request));
    }
    let files = Box::new([b"dir/first.rs".as_slice().into(), b"second".as_slice().into()]);
    for (record, expected) in [
        (v1::LandAnswer::Landed(v1::Commit { commit: [8; 32] }), LandAnswer::Landed { commit: [8; 32] }),
        (
            v1::LandAnswer::Conflict(v1::Files { files: List::from_boxed(files.clone()) }),
            LandAnswer::Conflict { files },
        ),
        (v1::LandAnswer::Stale(v1::LandStale { tip: Some([9; 32]) }), LandAnswer::Stale { tip: Some([9; 32]) }),
        (v1::LandAnswer::Stale(v1::LandStale { tip: None }), LandAnswer::Stale { tip: None }),
    ] {
        let bytes = record.encode(&v1::CEILINGS).expect("typed result");
        assert_eq!(landed(&bytes), expected);
        let with_tail = skein_lib::bytes::concat(&[&bytes, &[0]]);
        assert_eq!(landed(&with_tail), LandAnswer::Invalid);
    }
    assert_eq!(landed(b""), LandAnswer::Invalid);
}
