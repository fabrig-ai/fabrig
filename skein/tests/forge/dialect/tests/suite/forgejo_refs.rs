use crate::common::forgejo;
use skein_forge::{
    api::{self, Answer, Error, Op, Read},
    forgejo::{
        client,
        document::MergeStyle,
        id::ObjectFormat,
        plans::{
            Body, Fields, Heard,
            plan::{Bounds, Plan, Step},
            tables::{Repository, Tables},
        },
        request::{Method, Request},
        server,
    },
};

const REPO: api::Repository = api::Repository { forge: 1, repository: 2 };
const BOUNDS: Bounds = Bounds { page_size: 1, rows: 1, answer_bytes: 1024, body_bytes: 1024 };
const FIELDS: Fields = Fields { date: None, retry_after: None, has_more: None, content_range: None, close: false };
const REF: &[u8] = b"refs/temper/temper/1/d2";
const WIRE: &[u8] = br#"[
    {"ref":"refs/temper/temper/1/d2","object":{"sha":"0000000000000000000000000000000000000002"}},
    {"ref":"refs/temper/temper/1/d20","object":{"sha":"0000000000000000000000000000000000000014"}}
]"#;

#[test]
fn forgejo_ref_selects_the_exact_row_even_with_a_prefix_collision() {
    let at = forgejo::specimen();
    let mut tables = Tables::new(1, 0);
    tables.keep_repository(
        REPO,
        Repository {
            owner: at.owner.clone(),
            name: at.name.clone(),
            object_format: ObjectFormat::Sha1,
            merge_style: MergeStyle::Merge,
            html_url: Box::from([]),
            settings: api::Settings { default_branch: Box::from(*b"main"), merge: true, squash: false, rebase: false },
        },
    );
    let limits = forgejo::limits();
    for (name, target, status, expected) in [
        (
            REF,
            b"/api/v1/repos/fixture/specimen/git/refs/temper/temper/1/d2".as_slice(),
            200,
            Ok(Some(Step::Done(Ok(Answer::Commit(forgejo::sha(2).bytes))))),
        ),
        (
            b"refs/temper/temper/1/d",
            b"/api/v1/repos/fixture/specimen/git/refs/temper/temper/1/d".as_slice(),
            200,
            Err(Error::Missing),
        ),
        (REF, b"/api/v1/repos/fixture/specimen/git/refs/temper/temper/1/d2".as_slice(), 404, Err(Error::Missing)),
    ] {
        let mut plan = Plan::new(REPO, Op::Read(Read::Ref { name: Box::from(name) }));
        let request = Request::Ref { at: at.clone(), reference: Box::from(name) };
        assert_eq!(plan.begin(BOUNDS, b"", &mut tables), Ok(Step::send(request.clone())));
        let encoded = client::encode(&request, &limits).unwrap();
        assert_eq!((encoded.method, encoded.target.as_ref()), (Method::Get, target));
        let Ok(server::Route::Ready(routed)) = server::route(Method::Get, target, &limits) else { panic!("ref route") };
        assert_eq!(routed, request);
        let head = plan.heard(Heard::Head { status, fields: FIELDS }, BOUNDS, b"", &mut tables);
        if status == 404 {
            assert_eq!(head, expected);
            continue;
        }
        assert_eq!(head, Ok(None));
        let decoded = forgejo::decode_chunks(&request, WIRE, 1);
        for row in decoded.rows {
            assert_eq!(plan.heard(Heard::Row(row), BOUNDS, b"", &mut tables), Ok(None));
        }
        assert_eq!(
            plan.heard(Heard::Done(Body::Document(decoded.document.unwrap())), BOUNDS, b"", &mut tables),
            expected
        );
    }
    let request = Request::Ref { at, reference: Box::from(REF) };
    assert_eq!(
        client::encode(&request, &skein_forge::forgejo::limits::Limits { string_bytes: 16, ..limits }),
        Err(client::Refusal::TooLong)
    );
    let mut invalid = Plan::new(REPO, Op::Read(Read::Ref { name: Box::from(*b"heads/main") }));
    assert_eq!(invalid.begin(BOUNDS, b"", &mut Tables::new(0, 0)), Err(Error::Empty));
}
