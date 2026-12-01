use super::{
    Accept, Call, Document, Excess, Heard, Kind, Request, Row, Step, api, bounds, decode, document, ended, fixtures,
    golden, limits, malformed, name, owner, started,
};
use crate::github::{request, server};
use alloc::boxed::Box;

const THREE: &[u8] = br#"{"tree":[
    {"path":"a.rs","mode":"100644","type":"blob","sha":"1111111111111111111111111111111111111111","size":3},
    {"path":"src","mode":"040000","type":"tree","sha":"2222222222222222222222222222222222222222"},
    {"path":"vendor","mode":"160000","type":"commit","sha":"3333333333333333333333333333333333333333"}
],"truncated":false}"#;
const FIVE: &[u8] = br#"{"truncated":false,"tree":[
    {"path":"a.rs","mode":"100644","type":"blob","sha":"1111111111111111111111111111111111111111"},
    {"path":"link","mode":"120000","type":"blob","sha":"4444444444444444444444444444444444444444"},
    {"path":"src.rs","mode":"100755","type":"blob","sha":"5555555555555555555555555555555555555555"},
    {"path":"src","mode":"040000","type":"tree","sha":"2222222222222222222222222222222222222222"},
    {"path":"vendor","mode":"160000","type":"commit","sha":"3333333333333333333333333333333333333333"}
]}"#;

fn entry(name: &[u8], mode: u32, kind: api::TreeEntryKind, sha: u8) -> api::TreeEntry {
    let mut object = [0; 32];
    object[..20].fill(sha);
    api::TreeEntry { name: Box::from(name), mode, kind, object }
}

#[test]
fn github_tree_pages_stream_git_order_from_the_same_get() {
    use api::TreeEntryKind::{Blob, Commit, Tree};
    let [a, src, vendor] = [
        entry(b"a.rs", 0o100_644, Blob, 0x11),
        entry(b"src", 0o040_000, Tree, 0x22),
        entry(b"vendor", 0o160_000, Commit, 0x33),
    ];
    document(
        Kind::Tree,
        THREE,
        Document::Tree { truncated: false },
        &[Row::TreeEntry(a.clone()), Row::TreeEntry(src.clone()), Row::TreeEntry(vendor.clone())],
    );
    let object = fixtures::branch().commit;
    let request = Request::Tree { owner: owner(), name: name(), object };
    let target = b"/repos/acme/widgets/git/trees/0123456789abcdef0123456789abcdef01234567";
    golden(&request, target, Some(Kind::Tree), Accept::Json);
    assert_eq!(request::encode(&request, &limits()).unwrap().method, request::Method::Get);
    assert_eq!(server::route(request::Method::Get, target, &limits()), Some(request.clone()));
    let recursive = skein_lib::bytes::concat(&[target, b"?recursive=0"]);
    assert_eq!(server::route(request::Method::Get, &recursive, &limits()), None);

    let link = entry(b"link", 0o120_000, Blob, 0x44);
    let src_rs = entry(b"src.rs", 0o100_755, Blob, 0x55);
    for (wire, page_size, page, entries, more) in [
        (THREE, 3, 1, Box::<[api::TreeEntry]>::from([a.clone(), src.clone(), vendor.clone()]), false),
        (FIVE, 2, 1, Box::from([a, link]), true),
        (FIVE, 2, 2, Box::from([src_rs, src]), true),
        (FIVE, 2, 3, Box::from([vendor]), false),
        (FIVE, 2, 4, Box::from([]), false),
        (FIVE, 2, u32::MAX, Box::from([]), false),
    ] {
        let mut call = Call::new(api::Read::Tree { object, page }, super::Bounds { page_size, ..bounds() }, true);
        assert_eq!(call.begin(), Ok(Step::send(request.clone())));
        let (rows, envelope) = decode(Kind::Tree, wire, 7, &limits());
        call.head(false);
        for row in rows.into_boxed() {
            assert_eq!(call.heard(Heard::Row(row)), Ok(None));
        }
        assert_eq!(call.done(envelope.unwrap()), ended(Ok(api::Answer::Tree { entries, more })), "page {page}");
    }
}

#[test]
fn github_tree_distinguishes_forge_truncation_from_slice_bytes() {
    let object = fixtures::branch().commit;
    let mut zero = Call::new(api::Read::Tree { object, page: 0 }, bounds(), false);
    assert_eq!(zero.begin(), Err(api::Error::Empty));

    let need = u32::try_from(crate::measure::TREE_ENTRY_BYTES + b"vendor".len()).unwrap();
    for (page, answer_bytes, truncated, expected) in [
        (
            3,
            need,
            false,
            Ok(api::Answer::Tree {
                entries: Box::from([entry(b"vendor", 0o160_000, api::TreeEntryKind::Commit, 0x33)]),
                more: false,
            }),
        ),
        (
            3,
            need - 1,
            false,
            Err(api::Error::TooLarge(Excess::exact(api::Bound::AnswerBytes, u64::from(need - 1), u64::from(need)))),
        ),
        (3, need - 1, true, Err(api::Error::TooLarge(Excess::unnamed()))),
        (4, need, true, Err(api::Error::TooLarge(Excess::unnamed()))),
    ] {
        // With these bounds, one entry fits by fixed width. The first
        // two rows precede the requested window and a later one is absent.
        let mut call = started(api::Read::Tree { object, page }, super::Bounds { answer_bytes, ..bounds() });
        let (rows, value) = decode(Kind::Tree, THREE, 7, &limits());
        assert_eq!(value, Ok(Document::Tree { truncated: false }));
        for row in rows.into_boxed() {
            assert_eq!(call.heard(Heard::Row(row)), Ok(None));
        }
        assert_eq!(call.done(Document::Tree { truncated }), ended(expected));
    }
    document(Kind::Tree, br#"{"tree":[],"truncated":true}"#, Document::Tree { truncated: true }, &[]);
}

#[test]
fn github_tree_requires_complete_entries_and_envelope() {
    for body in [
        br#"{"truncated":false}"#.as_slice(),
        br#"{"tree":[]}"#,
        br#"{"tree":{},"truncated":false}"#,
        br#"{"tree":[],"truncated":"false"}"#,
        br#"{"tree":[{"path":"name","mode":"100644","type":"blob"}],"truncated":false}"#,
        br#"{"tree":[{"path":"dir/file","mode":"100644","type":"blob","sha":"1111111111111111111111111111111111111111"}],"truncated":false}"#,
        br#"{"tree":[{"path":"file","mode":"100648","type":"blob","sha":"1111111111111111111111111111111111111111"}],"truncated":false}"#,
        br#"{"tree":[{"path":"file","mode":"100644","type":"new","sha":"1111111111111111111111111111111111111111"}],"truncated":false}"#,
        br#"{"tree":[{"path":"file","mode":"100644","type":"blob","sha":"11111111111111111111111111111111111111ZZ"}],"truncated":false}"#,
    ] {
        malformed(Kind::Tree, body);
    }
}
