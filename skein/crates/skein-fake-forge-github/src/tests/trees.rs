use super::{fixtures as f, read_support as r};
use skein_fake_forge_domain::{self as fake, api as a};
use skein_forge::{
    api,
    github::{
        document::{Document, Kind, Row},
        request::{self, Request},
    },
};

#[test]
fn github_fake_tree_returns_one_document_and_marks_its_cut() {
    for (cut, truncated) in [(3, true), (4, false)] {
        let mut limits = f::limits();
        limits.github.inner = cut;
        let mut h = f::Harness::with_domain(limits, f::config(), r::domain_config());
        let first = h.first;
        let tree = [b"a.rs".as_slice(), b"src.rs", b"src/lib.rs", b"z.md"]
            .map(|path| a::File { path: f::boxed(path), content: f::boxed(path) });
        let commit = fake::commit(&mut h.domain, &h.env.limits, first, Box::from(tree), b"new tree").unwrap().unwrap();
        r::call(&mut h, a::Op::Git(a::Git::Push { branch: f::boxed(b"trunk"), commit, expected: None }));
        let token = f::bearer(h.mint(1, true).token.expose());
        let object = r::object(commit);
        let request = Request::Tree { owner: f::boxed(b"acme"), name: f::boxed(b"widgets"), object };
        let target = request::encode(&request, &h.limits.github).unwrap().target;
        let response = h.ask(request::Method::Get, &target, Some(token.expose()), b"");
        assert_eq!(response.status, 200);
        assert!(response.link.is_none(), "GitHub does not expose domain pages");
        let (rows, envelope) = h.decode(Kind::Tree, &response);
        assert_eq!(envelope, Document::Tree { truncated });
        let expected = [
            (b"a.rs".as_slice(), 0o100_644, api::TreeEntryKind::Blob),
            (b"src.rs", 0o100_644, api::TreeEntryKind::Blob),
            (b"src", 0o040_000, api::TreeEntryKind::Tree),
            (b"z.md", 0o100_644, api::TreeEntryKind::Blob),
        ];
        assert_eq!(rows.len(), cut);
        for (row, (name, mode, kind)) in rows.as_slice().iter().zip(expected) {
            let Row::TreeEntry(entry) = row else { panic!("tree entry") };
            assert_eq!((entry.name.as_ref(), entry.mode, entry.kind), (name, mode, kind));
            if kind == api::TreeEntryKind::Blob {
                assert_eq!(&entry.object[..20], fake::blob_id(name).as_slice());
            }
        }
        assert!(skein_lib::bytes::find(&response.body, br#""mode":"040000""#).is_some());
    }
}
