use crate::tests::fixtures as f;
use jig_client::{Readable, Readout, contract as c};
use skein_lib::{Duration, List};
use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

const CHANGE: u64 = 31;
const OFFER: u32 = 2;
const REVISION: u64 = 3;
const AT: u64 = Duration::from_secs(10 * 3_600 + 2 * 60).as_nanos();
const WORDS: &[u8] = b"2 checks failed at 1a2b3c4: task 7 repairs it";

fn copy_page(outcome: w::CopySaveOutcome) -> Readout {
    let mut head = [0; 32];
    for (byte, digit) in head.iter_mut().zip([0x1a, 0x2b, 0x3c, 0x40]) {
        *byte = digit;
    }
    let mut base = [0; 32];
    for (byte, digit) in base.iter_mut().zip([0x9f, 0x8e, 0x7d, 0x60]) {
        *byte = digit;
    }
    let copy = w::CopyAnswer {
        branch: b"temper/7/p7".as_slice().into(),
        head,
        base,
        saved: Some(w::CopySaved { at: AT, outcome }),
        conflicts: List::from_boxed(Box::new([b"src/button.rs".as_slice().into()])),
        offer: Some(w::StandingOffer {
            documents: Some([0x75; 32]),
            number: OFFER,
            commit: head,
            title: b"Add the export button".as_slice().into(),
            saves_after: 1,
            prompt: Some(b"Land this? It lands after CI, once up to date.".as_slice().into()),
            way: Some(b"land".as_slice().into()),
        }),
        change: Some(w::CopyChange { task: CHANGE, state: b"landing".as_slice().into() }),
        asks: List::from_boxed(Box::new([w::CopyAsk { task: CHANGE, revision: REVISION, words: WORDS.into() }])),
        exits: List::from_boxed(Box::new([w::ChatExit {
            name: b"land".as_slice().into(),
            kind: w::ExitKind::Landing,
            headline: b"Land it".as_slice().into(),
            line: Some(b"Use the queue.".as_slice().into()),
            takes: List::from_boxed(Box::new([w::ExitTake::Diff])),
        }])),
        state: w::CopyState::AsksYou,
    };
    details(Some(copy), None)
}

fn details(copy: Option<w::CopyAnswer>, documents: Option<w::DocumentsSummary>) -> Readout {
    let value = w::TaskDetailsAnswer { copy, documents };
    Readout::Family { family: wire::FORGE, record: Some(value.encode(&w::CEILINGS).unwrap()) }
}

fn task_show(page: Readout, json: bool) -> f::Harness {
    let (mut root, call, task) = if json {
        let (root, call) = f::read_call(f::TASK_JSON_CALL);
        (root, call, f::waiting_goal())
    } else {
        f::task_read()
    };
    let scope = c::Scope::Project(task.project);
    let request = w::Reading { read: w::Read::TaskDetails(w::TaskDetailsRead { task: task.chip.task }) };
    assert!(!root.family_reads.contains_key(&call), "wait for the readable task");
    root.serve(call, f::task_result(task));
    let (_, Readable::Family { scope: read_scope, record, .. }) = &root.family_reads[&call] else {
        panic!("forge-family copy read");
    };
    assert_eq!(*read_scope, scope);
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    assert_eq!(wire::decode_reading(&record.bytes, &w::CEILINGS), Some(request));
    assert!(!root.answers.contains_key(&call), "the one answer waits for the copy read");
    root.serve_readout(call, page);
    root
}

#[test]
fn task_show_appends_copy_exits_and_standing_offers() {
    let mut root = task_show(copy_page(w::CopySaveOutcome::Landed), false);
    let printed = root.answer(root.next).expect("one joined answer");
    let lines = "copy: temper/7/p7 at 1a2b3c4 on 9f8e7d6, saved 10:02\n\
        exit: land (landing), Land it\n  Use the queue.\n  takes: diff\n\
        offer 2 for land: 1a2b3c4 \"Add the export button\", 1 save after it, Land this? It lands after CI, once up to date.; documents: 7575757575757575757575757575757575757575757575757575757575757575\n\
        change: task 31, landing\n\
        asks: task 31 hold 3: 2 checks failed at 1a2b3c4: task 7 repairs it\n\
        conflicts: src/button.rs\n\
        state: asks you\n\
        documents: none\n";
    assert_eq!(printed.status, 0);
    let document = printed.stdout.strip_suffix(lines.as_bytes()).expect("copy follows the task document");
    f::check_golden("task_goal_waiting", document);
}

#[test]
fn task_show_names_the_time_of_a_failed_save_and_preserves_the_original_without_a_copy() {
    let mut root = task_show(copy_page(w::CopySaveOutcome::Failed), false);
    let printed = root.answer(root.next).expect("copy with a failed save");
    assert_eq!(printed.status, 0);
    assert!(
        skein_lib::bytes::find(
            &printed.stdout,
            b"\ncopy: temper/7/p7 at 1a2b3c4 on 9f8e7d6, edits since 10:02 are on the worker alone\n"
        )
        .is_some()
    );

    let mut root = task_show(details(None, None), false);
    let printed = root.answer(root.next).expect("one unchanged task answer");
    assert_eq!(printed.status, 0);
    f::check_golden("task_goal_waiting", printed.stdout.strip_suffix(b"documents: none\n").unwrap());
}

#[test]
fn task_show_json_joins_exits_and_offers_to_the_task() {
    let mut root = task_show(copy_page(w::CopySaveOutcome::Landed), true);
    let printed = root.answer(root.next).expect("one joined answer");
    assert_eq!(printed.status, 0);
    for fragment in [
        br#""exits":[{"name":"land","kind":"landing","headline":"Land it","line":"Use the queue.","takes":["diff"]}]"#
            .as_slice(),
        br#""offers":[{"number":2,"way":"land","commit":"1a2b3c4"#,
        br#""title":"Add the export button","saves_after":1,"prompt":"Land this? It lands after CI, once up to date.""#,
    ] {
        assert!(skein_lib::bytes::find(&printed.stdout, fragment).is_some(), "{printed:?}");
    }
}

#[test]
fn task_show_adds_the_settled_documents_summary() {
    let head = [0x4a; 32];
    let summary = w::DocumentsSummary {
        reference: b"refs/temper/temper/41/d41".as_slice().into(),
        head: Some(head),
        saved: Some(w::CopySaved { at: AT, outcome: w::CopySaveOutcome::Moved }),
    };
    for json in [false, true] {
        let mut root = task_show(details(None, Some(summary.clone())), json);
        let printed = root.answer(root.next).expect("goal's documents");
        assert_eq!(printed.status, 0);
        let prefix = if json {
            br#""documents":{"ref":"refs/temper/temper/41/d41","head":""#.as_slice()
        } else {
            b"documents: refs/temper/temper/41/d41 at ".as_slice()
        };
        let suffix = if json {
            br#"","saved":{"at":36120000000000,"outcome":"moved"}}"#.as_slice()
        } else {
            b", last save moved at 1970-01-01T10:02:00Z\n".as_slice()
        };
        let words = skein_lib::bytes::concat(&[prefix, &crate::documents::commit(&head), suffix]);
        assert!(skein_lib::bytes::find(&printed.stdout, &words).is_some(), "{printed:?}");
    }
}
