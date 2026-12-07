use super::fixtures as f;
use jig_client::{Readable, Readout, contract as c};
use skein_lib::{List, bytes};
use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

const TASK: u64 = 41;
const BEFORE: &str = "111111111111";
const AFTER: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const BASE: &[u8] =
    b"https://github.com/org/repo/blob/2222222222222222222222222222222222222222222222222222222222222222/";

fn request(root: &f::Harness, call: u32) -> w::Read {
    let (_, Readable::Family { scope, record, .. }) = &root.family_reads[&call] else { panic!("documents read") };
    assert_eq!(*scope, c::Scope::Deployment);
    assert_eq!(record.version, wire::CLIENT_VERSION);
    assert_eq!(record.family, wire::FORGE);
    assert!(!root.answers.contains_key(&call), "wait for all reads");
    wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
}

fn page(record: &impl Record<Limits = w::Limits>) -> Readout {
    Readout::Family { family: wire::FORGE, record: Some(record.encode(&w::CEILINGS).unwrap()) }
}

fn file(name: &[u8], content: &[u8]) -> w::LinkedDocument {
    w::LinkedDocument { name: name.into(), bytes: content.into(), link: bytes::concat(&[BASE, name]) }
}

fn version(commit: [u8; 32], kept: bool, files: List<w::LinkedDocument>) -> Readout {
    page(&w::DocumentsShowAnswer { result: w::DocumentsShown::Version(w::DocumentsVersion { commit, kept, files }) })
}

#[test]
#[expect(clippy::disallowed_macros, reason = "read the docs result format examples in this test")]
fn documents_show_and_versions_print_files_and_the_history_page() {
    for json in [false, true] {
        let argv = ["documents", "show", "41", "--at", BEFORE, "--json"];
        let (mut root, call) = f::read_call(if json { &argv[..] } else { &argv[..5] });
        assert_eq!(
            request(&root, call),
            w::Read::DocumentsShow(w::DocumentsShowRead { task: TASK, at: Some(BEFORE.as_bytes().into()) })
        );
        let files = List::from_boxed(Box::new([file(b"plan.md", b"Plan\n"), file(b"raw.md", b"\xff")]));
        root.serve_readout(call, version([0x22; 32], true, files));
        let printed = root.answer(call).expect("show");
        assert_eq!(printed.status, 0);
        if json {
            let specimen = include_bytes!("../../formats/documents/1/show.json");
            assert_eq!(printed.stdout.as_ref(), specimen.strip_suffix(b"\n").unwrap_or(specimen));
        } else {
            let expected = bytes::concat(&[
                b"documents at ",
                AFTER.as_bytes(),
                b" (kept copy)\nplan.md (5 bytes): ",
                BASE,
                b"plan.md\nPlan\nraw.md (1 bytes): ",
                BASE,
                b"raw.md\n\xff\n",
            ]);
            assert_eq!(printed.stdout, expected);
        }
    }

    let history = cut_versions();
    for json in [false, true] {
        let argv = ["documents", "versions", "41", "--page", "2", "--json"];
        let (mut root, call) = f::read_call(if json { &argv[..] } else { &argv[..5] });
        assert_eq!(request(&root, call), w::Read::DocumentsVersions(w::DocumentsVersionsRead { task: TASK, page: 2 }));
        root.serve_readout(call, page(&history));
        let printed = root.answer(call).expect("versions");
        assert_eq!(printed.status, 0);
        if json {
            let expected = format!(r#"{{"commits":[{{"commit":"{AFTER}","time":61,"subject":"Plan"}}],"more":true}}"#);
            assert_eq!(printed.stdout.as_ref(), expected.as_bytes());
        } else {
            assert_eq!(printed.stdout.as_ref(), format!("{AFTER} 1970-01-01T00:01:01Z Plan\nMore versions follow. Run temper ctl DIR documents versions 41 --page 3\n").as_bytes());
        }
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "read the docs result format examples in this test")]
fn documents_change_joins_two_versions_and_diffs_only_edits_in_name_order() {
    let old =
        || List::from_boxed(Box::new([file(b"b.md", b"old\n"), file(b"c.md", b"removed\n"), file(b"d.md", b"same\n")]));
    let new =
        || List::from_boxed(Box::new([file(b"a.md", b"added\n"), file(b"b.md", b"new\n"), file(b"d.md", b"same\n")]));
    for (json, same) in [(false, false), (true, false), (false, true)] {
        let argv = ["documents", "change", "41", BEFORE, "--json"];
        let (mut root, call) = if same {
            f::read_call(&["documents", "change", "41", BEFORE, BEFORE])
        } else {
            f::read_call(if json { &argv[..] } else { &argv[..4] })
        };
        assert_eq!(
            request(&root, call),
            w::Read::DocumentsShow(w::DocumentsShowRead { task: TASK, at: Some(BEFORE.as_bytes().into()) })
        );
        root.serve_readout(call, version([0x11; 32], false, old()));
        let at = if same { Some(BEFORE.as_bytes().into()) } else { None };
        assert_eq!(request(&root, call), w::Read::DocumentsShow(w::DocumentsShowRead { task: TASK, at }));
        root.serve_readout(
            call,
            if same { version([0x11; 32], false, old()) } else { version([0x22; 32], false, new()) },
        );
        let printed = root.answer(call).expect("change");
        assert_eq!(printed.status, 0);
        if same {
            assert!(printed.stdout.ends_with(b"no change\n"));
        } else if json {
            let expected = include_bytes!("../../formats/documents/1/change.json");
            assert_eq!(printed.stdout.as_ref(), expected.strip_suffix(b"\n").unwrap_or(expected));
        } else {
            assert!(printed.stdout.ends_with(b"a.md added\n--- /dev/null\n+++ b/a.md\n@@ -0,0 +1,1 @@\n+added\nb.md changed\n--- a/b.md\n+++ b/b.md\n@@ -1,1 +1,1 @@\n-old\n+new\nc.md removed\n--- a/c.md\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-removed\n"), "{printed:?}");
        }
    }
}

fn cut_versions() -> w::DocumentsVersionsAnswer {
    w::DocumentsVersionsAnswer {
        result: w::DocumentsListed::Page(w::DocumentsVersionsPage {
            commits: List::from_boxed(Box::new([w::DocumentsCommit {
                commit: [0x22; 32],
                time: 61,
                subject: b"Plan".as_slice().into(),
            }])),
            more: true,
        }),
    }
}

#[test]
fn mcp_document_versions_continues_at_the_next_page() {
    let (mut root, call) =
        f::read_call_with_style(&["documents", "versions", "41", "--page", "2"], crate::root::CallStyle::Mcp);
    root.serve_readout(call, page(&cut_versions()));
    let answer = root.answer(call).expect("versions answered");
    assert!(f::has(
        &answer,
        br#"More versions follow. Run read {"tool":"documents versions","arguments":{"task":41,"page":3}}"#
    ));
    super::jig::assert_printed_calls(&answer.stdout, 1);
}
