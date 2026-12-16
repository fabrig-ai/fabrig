mod history;
use super::fixtures as f;
use crate::{
    change,
    jig::{self, call::Parsed, digest::Digest},
};
use jig_client::{self as client, contract as c};
use skein_lib::{Duration, List};
use temper_client_protocol_wire::{self as wire, v1 as w};

const CHANGE_TASK: u64 = 2;

pub(super) fn panel(step: w::Step) -> w::ChangePanel {
    let used = w::Used { used: 0, limit: 3 };
    w::ChangePanel {
        direct: false,
        checks: None,
        compare: None,
        wait: None,
        source: None,
        way: w::Way::Queue,
        in_landing: None,
        task: CHANGE_TASK,
        forge: 3,
        owner: b"qa".as_slice().into(),
        name: b"pilot-20261026".as_slice().into(),
        branch: b"temper/2-readme".as_slice().into(),
        landing: b"main".as_slice().into(),
        head: Some([17; 32]),
        pull: Some(w::Pull {
            number: 1,
            address: b"http://127.0.0.1:3000/qa/pilot-20261026/pulls/1".as_slice().into(),
        }),
        step,
        hold: None,
        runs: None,
        ci_required: true,
        ci: w::Ci::Pending,
        approvals: List::with_capacity(0),
        signed: List::with_capacity(0),
        unmapped_reviews: List::with_capacity(0),
        gates: List::with_capacity(0),
        repairs: used.clone(),
        resolutions: used,
        updates: w::Used { used: 0, limit: 5 },
        questions: w::Questions {
            route: w::Route::None,
            taken: w::Used { used: 0, limit: 4 },
            open: List::with_capacity(0),
        },
    }
}
fn print_panel(panel: &w::ChangePanel, json: bool) -> jig::Printed {
    change::print(Some(panel), json, None, b"", &f::limits_root(), &change::Holds::new(), &crate::root::SHELL_PARTS)
}
fn read_panel(root: &mut f::Harness, panel: w::ChangePanel, json: bool) -> jig::Printed {
    let argv = ["change", "show", "2", "--project", "1", "--json"];
    let call = root.submit(if json { &argv } else { &argv[..5] });
    deliver(root, panel);
    root.answer(call).expect("change show answered")
}
fn landed() -> w::Step {
    w::Step::Landed(w::Landed { merge: [34; 32] })
}
fn deliver(root: &mut f::Harness, panel: w::ChangePanel) {
    let mut own_read = None;
    for (&call, (_, read)) in &root.reads {
        if *read == (c::Read::Task { task: 2 }) {
            own_read = Some(call);
            break;
        }
    }
    if let Some(call) = own_read {
        let serving = root.serving;
        serve(root, call, false, false);
        root.serving = serving;
    }
    deliver_panel(root, panel);
}
fn deliver_panel(root: &mut f::Harness, panel: w::ChangePanel) {
    let subject = change::subject(2, 1, &root.limits);
    let token = root.watch_token(&subject);
    root.client(client::Event::Up {
        up: client::Up::FamilyDelivered {
            watch: token,
            record: client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::change_panel(&panel),
            },
            digest: [0; 32],
        },
    });
}
fn task(ended: bool, change_result: bool) -> c::Task {
    let mut task = f::goal(CHANGE_TASK, c::WaitsOn::Nothing);
    task.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
    task.result_contract = c::TaskContractDocument::Change { connector: wire::FORGE, kind: 1, words: f::LONG_WORDS };
    if ended {
        task.chip.phase = c::Phase::Ended;
        task.result = Some(c::TaskResult::Document(Box::new(c::Result {
            raised: c::Text::empty(),
            task: task.chip.clone(),
            ending: c::Ending::Done,
            value: if change_result {
                Some(c::ResultValue::Change {
                    kind: 1,
                    part: c::Part { connector: wire::FORGE, kind: c::PartKind::Resource, key: c::PartKey::Number(1) },
                    words: f::document_text(b"2222222222222222222222222222222222222222"),
                })
            } else {
                None
            },
            at: None,
            details: None,
            acts: List::with_capacity(0),
        })));
    }
    task
}
fn serve(root: &mut f::Harness, call: u32, ended: bool, change_result: bool) {
    root.serve(call, c::ReadResult::Value(c::ReadValue::Task(Box::new(task(ended, change_result)))));
}
fn contains(bytes: &[u8], part: &[u8]) {
    assert!(skein_lib::bytes::find(bytes, part).is_some(), "{bytes:?} missing {part:?}");
}
fn end_panel(root: &mut f::Harness, call: u32, end: c::WatchEnd) {
    let subject = change::subject(2, 1, &root.limits);
    root.end(call, &subject, end);
}
const EMPTY_SEARCH: &[u8] = b"No change: widget already shows an empty search state when no results match.";
fn no_change_task() -> c::Task {
    let mut task = task(true, false);
    let Some(c::TaskResult::Document(result)) = &mut task.result else { panic!("terminal result") };
    result.value = Some(c::ResultValue::Report(f::document_text(EMPTY_SEARCH)));
    task
}
fn no_change_result() -> c::ReadResult {
    let mut task = no_change_task();
    let Some(c::TaskResult::Document(result)) = task.result.take() else { panic!("terminal result") };
    c::ReadResult::Value(c::ReadValue::Ended(Box::new(c::Ended {
        key: c::ObjectKey::Task(2),
        value: c::EndedValue::Task { document: Box::new(task), result },
        at: None,
        by: None,
    })))
}
fn no_change_panel(step: w::Step) -> w::ChangePanel {
    let mut parts = panel(step);
    parts.head = None;
    parts.pull = None;
    parts.ci = w::Ci::Unknown;
    parts
}
#[test]
fn until_landed_is_met_for_a_change_ended_at_landing() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["change", "show", "2", "--until", "landed"]);
    let mut task = task(true, true);
    let Some(c::TaskResult::Document(result)) = &mut task.result else { panic!("ended result") };
    let Some(c::ResultValue::Change { words, .. }) = &mut result.value else { panic!("landed result") };
    *words =
        f::document_text(b"2222222222222222222222222222222222222222\nEnded at landing; after landing judges it later.");
    root.serve(call, f::task_result(task));
    deliver_panel(&mut root, panel(landed()));
    let answer = root.answer(call).expect("landed wait met at the result");
    assert_eq!(answer.status, 0);
    contains(&answer.stdout, b"\nmet\n");
}

#[test]
fn a_no_change_completion_names_its_result_and_report() {
    for initial in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(&["change", "show", "2", "--until", "landed"]);
        root.serve(call, if initial { no_change_result() } else { f::task_result(task(false, false)) });
        if initial {
            deliver_panel(&mut root, no_change_panel(w::Step::Ended));
        } else {
            deliver_panel(&mut root, no_change_panel(w::Step::Producing));
            assert!(root.answer(call).is_none());
            root.pending_reads.push(call);
            root.deliver_subject(
                &client::Watchable::Jig(c::Subject::Task { task: 2 }),
                c::Delivery::Task(Box::new(no_change_task())),
            );
            deliver_panel(&mut root, no_change_panel(w::Step::Ended));
            assert!(root.answer(call).is_none(), "the final task read supplies completion details");
            root.serve(call, f::task_result(no_change_task()));
        }
        let answer = root.answer(call).expect("completion ends an unmet landing wait");
        assert_eq!(answer.status, 3);
        contains(&answer.stdout, b"not met: ended\n");
        contains(&answer.stdout, b"result: completed, no change\n");
        contains(&answer.stdout, b"next: temper ctl DIR task show 2\n");
        let call = root.submit(&["change", "show", "2"]);
        root.serve(call, f::task_result(no_change_task()));
        deliver_panel(&mut root, no_change_panel(w::Step::Ended));
        let answer = root.answer(call).expect("retained panel read");
        assert_eq!(answer.status, 0);
        contains(&answer.stdout, b"step: ended\n");
        contains(&answer.stdout, b"result: completed, no change\n");
        contains(&answer.stdout, b"next: temper ctl DIR task show 2\n");
        let call = root.submit(&["change", "show", "2", "--json"]);
        root.serve(call, no_change_result());
        deliver_panel(&mut root, no_change_panel(w::Step::Ended));
        let answer = root.answer(call).expect("completion in JSON");
        assert_eq!(answer.status, 0);
        contains(&answer.stdout, br#""result":"completed, no change""#);
        let call = root.submit(&["task", "show", "2"]);
        root.serve(call, no_change_result());
        let answer = root.answer(call).expect("direct retained report");
        assert_eq!(answer.status, 0);
        contains(&answer.stdout, EMPTY_SEARCH);
    }
}
#[test]
fn a_final_task_read_judges_the_panel_delivered_during_it() {
    for (step, status) in [(landed(), 0), (w::Step::Checking, 3)] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(&["change", "show", "2", "--until", "landed"]);
        serve(&mut root, call, true, true);
        root.pending_reads.push(call);
        root.deliver_subject(
            &client::Watchable::Jig(c::Subject::Task { task: 2 }),
            c::Delivery::Task(Box::new(task(true, true))),
        );
        deliver_panel(&mut root, panel(step));
        assert!(root.answer(call).is_none(), "the final read remains pending");
        serve(&mut root, call, true, true);
        let answer = root.answer(call).expect("the final panel decides the condition");
        assert_eq!(answer.status, status);
        contains(&answer.stdout, if status == 0 { b"met\n" } else { b"not met: ended\n" });
    }
}
#[test]
fn change_calls_round_trip_and_reject_other_conditions() {
    for argv in [
        &["change", "show", "2"][..],
        &["change", "show", "2", "--project", "shop"],
        &[
            "change",
            "show",
            "2",
            "--project",
            "1",
            "--until",
            "landed",
            "--since",
            "0123456789abcdef",
            "--timeout",
            "1s",
        ],
        &["change", "show", "2", "--until", "ci:failed"],
    ] {
        let call = f::call(argv);
        assert_eq!(f::printed(&call), Parsed::Call { call: call.clone(), json: false });
        assert_eq!(f::from_json(&jig::json::write_call(crate::table::TOOLS, &call).unwrap()), call);
    }
    for argv in [
        &["change", "show", "0"][..],
        &["change", "show", "2", "--until", "ended"],
        &["change", "show", "2", "--until", "ci:unknown"],
        &["change", "show", "2", "--key", "no"],
    ] {
        f::parse(argv).unwrap_err();
    }
}
#[test]
fn change_show_json_carries_direct_checks_and_comparison() {
    let mut root = f::signed_in(f::PARTY);
    let mut parts = panel(w::Step::Gating);
    let head = [0x11; 32];
    let base = [0x22; 32];
    parts.head = Some(head);
    parts.pull = None;
    parts.direct = true;
    parts.checks = Some(w::HeadChecks { head, finish: w::FinishCheck::NoHook, base: Some(base) });
    let mut files = List::with_capacity(2);
    for path in [b"src/main.rs".as_slice(), b"README.md"] {
        files.push(path.into()).unwrap();
    }
    let address = b"https://forge.example/compare".as_slice().into();
    parts.compare = Some(w::Compare { base, address, files, changed: 4 });
    let json = read_panel(&mut root, parts, true);
    assert_eq!(json.status, 0);
    contains(&json.stdout, br#""pull":null,"direct":true,"checks":{"head":"1111111111111111111111111111111111111111111111111111111111111111","finish":"no_hook","base":"2222222222222222222222222222222222222222222222222222222222222222"}"#);
    contains(&json.stdout, br#""compare":{"base":"2222222222222222222222222222222222222222222222222222222222222222","address":"https://forge.example/compare","files":["src/main.rs","README.md"],"changed":4}"#);
}

#[test]
fn direct_change_text_names_the_comparison_files_and_landing() {
    let mut parts = approval_parts();
    parts.direct = true;
    parts.pull = None;
    parts.checks = Some(w::HeadChecks { head: [17; 32], finish: w::FinishCheck::NotRun, base: None });
    parts.compare = Some(w::Compare {
        base: [0; 32],
        address: Box::from(*b"https://forge.example/acme/kit/compare/abc...def"),
        files: List::from_boxed(Box::new([b"src/main.rs".as_slice().into(), b"README.md".as_slice().into()])),
        changed: 4,
    });
    let text = print_panel(&parts, false);
    assert_eq!(text.status, 0);
    contains(&text.stdout, b"no pull request\n4 files changed \xc2\xb7 https://forge.example/acme/kit/compare/abc...def\n  src/main.rs\n  README.md\n");
    contains(&text.stdout, b"no finish ran at 1111111\n");
    contains(&text.stdout, b"next: temper ctl DIR change show 2 --until landed\n");
    assert!(skein_lib::bytes::find(&text.stdout, b"review the pull request").is_none());

    parts.step = landed();
    let text = print_panel(&parts, false);
    contains(&text.stdout, b"temper/2-readme into main\n");
    contains(&text.stdout, b"step: landed \xc2\xb7 merge commit 2222222222222222222222222222222222222222\n");
}

#[test]
fn change_text_names_each_finish_result_at_its_seven_digit_head() {
    const CHECKED_HEAD: [u8; 32] =
        [0x89, 0xab, 0xcd, 0xef, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let mut parts = panel(w::Step::Gating);
    let unread = print_panel(&parts, false);
    for phrase in [b"finish hook passed at".as_slice(), b"no finish hook at", b"no finish ran at"] {
        assert!(skein_lib::bytes::find(&unread.stdout, phrase).is_none());
    }
    for (finish, expected) in [
        (w::FinishCheck::Passed, b"finish hook passed at 89abcde\n".as_slice()),
        (w::FinishCheck::NoHook, b"no finish hook at 89abcde\n"),
        (w::FinishCheck::NotRun, b"no finish ran at 89abcde\n"),
    ] {
        parts.checks = Some(w::HeadChecks { head: CHECKED_HEAD, finish, base: None });
        contains(&print_panel(&parts, false).stdout, expected);
    }
}

#[test]
fn until_pull_refuses_a_direct_change_on_its_first_panel() {
    for json in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let argv = ["change", "show", "2", "--project", "1", "--until", "pull", "--json"];
        let call = root.submit(if json { &argv } else { &argv[..7] });
        let task_watch = root.watch_token(&client::Watchable::Jig(c::Subject::Task { task: CHANGE_TASK }));
        root.client(client::Event::Up { up: client::Up::Watched { watch: task_watch, event: c::WatchEvent::Opened } });
        let mut parts = panel(w::Step::Gating);
        parts.direct = true;
        parts.pull = None;
        parts.runs = Some(7);
        deliver_panel(&mut root, parts);
        let answer = root.answer(call).expect("first panel refuses without reading the task or its gate");
        assert_eq!(answer.status, 2);
        assert!(answer.stdout.is_empty());
        let expected = if json {
            br#"{"error":"change 2 has no pull request: it lands straight into its branch"}"#.as_slice()
        } else {
            b"change 2 has no pull request: it lands straight into its branch\n"
        };
        assert_eq!(answer.stderr.as_ref(), expected);
        assert!(root.watches.is_empty(), "refusal closes the watches");
    }
}

#[test]
fn checking_text_and_json_name_pull_head_gates_bounds_and_same_digest() {
    let mut root = f::signed_in(f::PARTY);
    let mut parts = panel(w::Step::Checking);
    parts.checks = Some(w::HeadChecks { head: [17; 32], finish: w::FinishCheck::Passed, base: None });
    let text = read_panel(&mut root, parts.clone(), false);
    assert_eq!(text.status, 0);
    contains(&text.stdout, b"change 2 \xc2\xb7 qa/pilot-20261026 on forge 3 \xc2\xb7 temper/2-readme into main\n");
    contains(&text.stdout, b"pull request #1 \xc2\xb7 http://127.0.0.1:3000/qa/pilot-20261026/pulls/1\nstep: checking\nhead 1111111111111111111111111111111111111111 \xc2\xb7 CI pending\nfinish hook passed at 1111111\ngates: none\n");
    contains(&text.stdout, b"repairs 0 of 3 \xc2\xb7 resolutions 0 of 3 \xc2\xb7 updates 0 of 5\n");
    contains(&text.stdout, b"next: temper ctl DIR change show 2 --until landed\n");
    assert!(skein_lib::bytes::find(&text.stdout, b"signed:").is_none());
    let json = read_panel(&mut root, parts, true);
    let expected = br#"{"task":2,"forge":3,"owner":"qa","name":"pilot-20261026","branch":"temper/2-readme","landing":"main","head":"1111111111111111111111111111111111111111","source":null,"pull":{"number":1,"address":"http://127.0.0.1:3000/qa/pilot-20261026/pulls/1"},"direct":false,"checks":{"head":"1111111111111111111111111111111111111111111111111111111111111111","finish":"passed","base":null},"compare":null,"step":"checking","merge":null,"queue":null,"repair":null,"hold":null,"runs":null,"ci_required":true,"ci":"pending","gates":[],"approvals":[],"unmapped_reviews":[],"signed":[],"repairs":{"used":0,"limit":3},"resolutions":{"used":0,"limit":3},"updates":{"used":0,"limit":5},"questions":{"route":"none","taken":0,"limit":4,"open":[]}"#;
    assert!(json.stdout.starts_with(expected));
    let mut document = skein_lib::Writer::new(expected.len() + 1);
    document.put(expected).unwrap();
    document.put(b"}").unwrap();
    let digest = Digest::of(&document.finish()).hex();
    contains(&json.stdout, &digest);
    contains(&text.stdout, &digest);
    assert_eq!(root.watches.len(), 0, "no application watch remains");
}
#[test]
fn landed_and_held_repair_panels_keep_whole_facts() {
    for json in [false, true] {
        let answer = print_panel(&panel(landed()), json);
        assert_eq!(answer.status, 0);
        contains(&answer.stdout, b"2222222222222222222222222222222222222222");
        assert!(skein_lib::bytes::find(&answer.stdout, b"next:").is_none());
        let mut parts = panel(w::Step::Repairing(w::Repairing { reason: w::Reason::Ci }));
        parts.hold = Some(w::Hold::Stalled);
        parts.runs = Some(7);
        parts.gates = List::from_boxed(Box::new([w::Gate {
            number: 1,
            kind: w::GateKind::Review,
            blocks: true,
            verdict: w::Verdict::Pending,
        }]));
        let answer = print_panel(&parts, json);
        if json {
            contains(&answer.stdout, br#""repair":"ci","hold":"stalled","runs":7"#);
            contains(&answer.stdout, br#""gates":[{"number":1,"kind":"review","blocks":true,"verdict":"pending"}]"#);
        } else {
            contains(&answer.stdout, b"held: its wait stalled at repairing\nrunning: task 7\n");
            contains(&answer.stdout, b"repair: Repairing: CI failed at its head.");
        }
    }
}
#[test]
fn change_show_names_a_copy_repair_and_its_hold_separately() {
    const GATE: u64 = 7;
    for (reason, line, facts) in [
        (
            w::Reason::Gate(w::GateReason { gate: GATE }),
            b"repair: Repairing: gate 7 asked for changes.\n".as_slice(),
            br#""repair":"gate","hold":"copy","runs":null"#.as_slice(),
        ),
        (w::Reason::Ci, b"repair: Repairing: CI failed at its head.\n", br#""repair":"ci","hold":"copy","runs":null"#),
    ] {
        let mut parts = panel(w::Step::Repairing(w::Repairing { reason }));
        parts.hold = Some(w::Hold::Copy);
        let mut root = f::signed_in(f::PARTY);
        let text = read_panel(&mut root, parts.clone(), false);
        contains(&text.stdout, line);
        contains(&text.stdout, b"held: its copy is responsible for the repair at repairing\n");
        let json = read_panel(&mut root, parts, true);
        contains(&json.stdout, facts);
    }
}

#[test]
fn absent_project_reads_the_task_project_before_opening_the_panel() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["change", "show", "2"]);
    assert_eq!(root.reads[&call].1, c::Read::Task { task: 2 });
    assert_eq!(root.watches.len(), 0);
    serve(&mut root, call, false, false);
    deliver(&mut root, panel(w::Step::Checking));
    assert_eq!(root.answer(call).unwrap().status, 0);
}
#[test]
fn waits_test_each_delivery_including_the_first() {
    for (condition, ci) in [
        ("pull", w::Ci::Pending),
        ("ci:passed", w::Ci::Passed),
        ("ci:pending", w::Ci::Pending),
        ("ci:failed", w::Ci::Failed),
    ] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(&["change", "show", "2", "--project", "1", "--until", condition, "--json"]);
        let mut parts = panel(w::Step::Checking);
        parts.ci = ci;
        deliver(&mut root, parts);
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 0);
        contains(&answer.stdout, br#""met":true"#);
    }
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "landed"]);
    deliver(&mut root, panel(w::Step::Checking));
    assert!(root.answer(call).is_none());
    deliver(&mut root, panel(landed()));
    assert_eq!(root.answer(call).unwrap().status, 0);
}
#[test]
fn a_wait_reopens_the_last_panel_after_the_watch_ends_at_landing() {
    for end in [c::WatchEnd::Unknown, c::WatchEnd::SubjectEnded] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "landed", "--json"]);
        deliver(&mut root, panel(w::Step::Checking));
        end_panel(&mut root, call, end);
        assert!(root.answer(call).is_none());
        serve(&mut root, call, true, true);
        deliver(&mut root, panel(landed()));
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 0);
        contains(&answer.stdout, br#""step":"landed"#);
    }
}
#[test]
fn live_task_waits_for_the_next_document_then_reopens_the_panel() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "landed"]);
    end_panel(&mut root, call, c::WatchEnd::Unknown);
    serve(&mut root, call, false, false);
    let subject = client::Watchable::Jig(c::Subject::Task { task: 2 });
    let token = root.watch_token(&subject);
    root.client(client::Event::Up {
        up: client::Up::Watched {
            watch: token,
            event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task(false, false)))),
        },
    });
    assert_eq!(root.watches.len(), 1, "task only; no premature panel retry");
    let mut next = task(false, false);
    next.activity += 1;
    root.client(client::Event::Up {
        up: client::Up::Watched { watch: token, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(next))) },
    });
    deliver(&mut root, panel(landed()));
    assert_eq!(root.answer(call).unwrap().status, 0);
}
#[test]
fn an_unmet_final_panel_or_a_task_without_a_change_keeps_its_last_panel() {
    for change_result in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "ci:passed", "--json"]);
        deliver(&mut root, panel(w::Step::Checking));
        end_panel(&mut root, call, c::WatchEnd::SubjectEnded);
        serve(&mut root, call, true, change_result);
        if change_result {
            deliver(&mut root, panel(landed()));
        }
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 3);
        if change_result {
            contains(&answer.stdout, br#""met":false,"why":"ended"#);
        } else {
            contains(&answer.stdout, br#""step":"checking"#);
        }
    }
}
#[test]
fn since_and_condition_both_must_hold_and_timeout_keeps_last_digest() {
    let mut root = f::signed_in(f::PARTY);
    let answer = change::print(
        Some(&panel(w::Step::Checking)),
        true,
        None,
        b"",
        &root.limits,
        &change::Holds::new(),
        &crate::root::SHELL_PARTS,
    );
    let marker = b"\"digest\":\"";
    let start = skein_lib::bytes::find(&answer.stdout, marker).unwrap() + marker.len();
    let digest = &answer.stdout[start..start + 16];
    let mut call = f::call(&[
        "change",
        "show",
        "2",
        "--project",
        "1",
        "--since",
        "0000000000000000",
        "--until",
        "pull",
        "--timeout",
        "1s",
    ]);
    *call.values.get_mut(2).unwrap() = Some(jig::call::Values::One(
        jig::argv::value::decode(crate::table::TOOLS, jig::table::Kind::Digest, jig::table::Bound::None, digest)
            .unwrap(),
    ));
    let call = root.submit_prepared(call, true, None);
    deliver(&mut root, panel(w::Step::Checking));
    assert!(root.answer(call).is_none());
    root.now = root.now.checked_add(Duration::from_secs(1)).unwrap();
    root.fire();
    let answer = root.answer(call).unwrap();
    assert_eq!(answer.status, 3);
    contains(&answer.stdout, digest);
    contains(&answer.stdout, b"timeout");
}

#[test]
fn a_held_wait_and_a_wait_without_a_condition_use_the_panel_facts() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "held"]);
    let mut parts = panel(w::Step::Checking);
    parts.hold = Some(w::Hold::Stalled);
    deliver(&mut root, parts);
    assert_eq!(root.answer(call).unwrap().status, 0);
    let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "changed"]);
    deliver(&mut root, panel(w::Step::Checking));
    assert!(root.answer(call).is_none(), "first delivery only establishes the digest");
    deliver(&mut root, panel(w::Step::Checking));
    assert!(root.answer(call).is_none(), "repeated digest is no change");
    deliver(&mut root, panel(w::Step::Gating));
    assert_eq!(root.answer(call).unwrap().status, 0);
}

fn cancelled() -> c::Task {
    let mut task = task(true, false);
    task.chip.phase = c::Phase::Cancelled;
    task
}
#[test]
fn a_change_wait_follows_cancelled_and_failed_tasks_beside_the_live_panel() {
    for (phase, why) in [(c::Phase::Cancelled, b"ended: cancelled".as_slice()), (c::Phase::Failed, b"ended: failed")] {
        for json in [false, true] {
            let mut root = f::signed_in(f::PARTY);
            let words = f::extended(
                &["change", "show", "2", "--project", "1", "--until", "landed"],
                if json { &["--json"] } else { &[] },
            );
            let call = root.submit(words.as_slice());
            deliver(&mut root, panel(w::Step::Producing));
            assert!(root.answer(call).is_none());
            let subject = client::Watchable::Jig(c::Subject::Task { task: 2 });
            let token = root.watch_token(&subject);
            let mut task = cancelled();
            task.chip.phase = phase;
            root.pending_reads.push(call);
            root.client(client::Event::Up {
                up: client::Up::Watched {
                    watch: token,
                    event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task.clone()))),
                },
            });
            root.serve(call, c::ReadResult::Value(c::ReadValue::Task(Box::new(task))));
            let answer = root.answer(call).expect("task end answers without a panel end or timeout");
            assert_eq!(answer.status, 3);
            contains(&answer.stdout, why);
            contains(&answer.stdout, b"producing");
            contains(&answer.stdout, b"digest");
            assert_eq!(root.watches.len(), 0);
        }
    }
}
#[test]
fn a_cancelled_task_with_no_panel_exits_two() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "landed"]);
    end_panel(&mut root, call, c::WatchEnd::Unknown);
    root.serve(call, c::ReadResult::Value(c::ReadValue::Task(Box::new(cancelled()))));
    let answer = root.answer(call).unwrap();
    assert_eq!(answer.status, 2);
    contains(&answer.stderr, b"no change panel for task 2");
    assert!(root.family_reads.is_empty(), "a wait never reads history");
}

#[test]
fn changed_with_since_waits_for_a_panel_change_after_the_baseline() {
    let mut root = f::signed_in(f::PARTY);
    let digest = f::last_digest(&read_panel(&mut root, panel(w::Step::Gating), true).stdout);
    root.pending_reads.push(root.next + 1);
    let call = root.wait_since(&["change", "show", "2", "--project", "1"], &["--until", "changed"], &digest);
    for step in [w::Step::Checking, w::Step::Gating] {
        deliver(&mut root, panel(step));
        assert!(root.answer(call).is_none());
    }
    deliver(&mut root, panel(w::Step::Checking));
    assert_eq!(root.answer(call).unwrap().status, 0);
}

#[test]
fn a_change_held_before_registration_names_the_hold_instead_of_a_missing_panel() {
    for json in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit_prepared(f::call(&["change", "show", "2", "--project", "1"]), json, None);
        end_panel(&mut root, call, c::WatchEnd::Unknown);
        root.serve(call, f::task_result(f::held_task(task(false, false), c::HoldCategory::Effects)));
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 2);
        contains(&answer.stderr, b"held before registration: Effects need a decision");
    }
}

#[test]
fn a_panels_held_reviewer_says_held_with_its_reason() {
    for waiting in [false, true] {
        let argv = if waiting {
            &["change", "show", "2", "--project", "1", "--until", "landed", "--timeout", "1s"][..]
        } else {
            &["change", "show", "2", "--project", "1"][..]
        };
        let (mut root, call) = reviewing_call(argv);
        assert!(root.answer(call).is_none(), "read the reviewer's state before naming it");
        root.serve(call, f::task_result(f::held_task(f::goal(REVIEWER, c::WaitsOn::Nothing), c::HoldCategory::Budget)));
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, if waiting { 3 } else { 0 });
        contains(&answer.stdout, b"held: task 8 (Insufficient activation budget)");
        assert!(skein_lib::bytes::find(&answer.stdout, b"running: task 8").is_none());
    }
}

#[test]
fn a_landing_wait_observes_a_reviewer_held_after_its_first_read() {
    let (mut root, call) =
        reviewing_call(&["change", "show", "2", "--project", "1", "--until", "landed", "--timeout", "1s"]);
    root.serve(call, f::task_result(f::goal(REVIEWER, c::WaitsOn::Nothing)));
    root.deliver_subject(
        &client::Watchable::Jig(c::Subject::Task { task: REVIEWER }),
        c::Delivery::Task(Box::new(f::held_task(f::goal(REVIEWER, c::WaitsOn::Nothing), c::HoldCategory::Budget))),
    );
    let answer = root.answer(call).expect("a held reviewer ends the landing wait without a timeout");
    assert_eq!(answer.status, 3);
    contains(&answer.stdout, b"held: task 8 (Insufficient activation budget)");
    assert!(skein_lib::bytes::find(&answer.stdout, b"running: task 8").is_none());
}

#[test]
fn a_refused_reviewer_watch_ends_the_landing_wait() {
    let (mut root, call) =
        reviewing_call(&["change", "show", "2", "--project", "1", "--until", "landed", "--timeout", "1s"]);
    root.serve(call, f::task_result(f::goal(REVIEWER, c::WaitsOn::Nothing)));
    root.end(call, &client::Watchable::Jig(c::Subject::Task { task: REVIEWER }), c::WatchEnd::NotAllowed);
    let answer = root.answer(call).unwrap();
    assert_eq!(answer.status, 2);
    contains(&answer.stderr, b"not_allowed");
}

#[test]
fn an_authority_hold_prints_its_precise_cause_in_text_and_json() {
    let reason = b"its 6 tasks are made; released without more tasks; cancel: task cancel 2 REASON; or ask afresh; bare release holds again";
    let mut value = panel(w::Step::Gating);
    value.hold = Some(w::Hold::Authority(w::AuthorityHold { reason: reason.as_slice().into() }));
    for json in [false, true] {
        let printed = print_panel(&value, json);
        assert_eq!(printed.status, 0);
        contains(&printed.stdout, reason);
    }
}

#[test]
fn the_change_tasks_own_hold_keeps_its_reason_and_way_out() {
    for json in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit_prepared(f::call(&["change", "show", "2", "--project", "1"]), json, None);
        root.serve(call, f::task_result(f::held_task(task(false, false), c::HoldCategory::Deadline)));
        deliver(&mut root, panel(w::Step::Checking));
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 0);
        contains(&answer.stdout, b"Deadline passed");
        contains(&answer.stdout, b"amend the task's deadline, then task release 2 --hold 9");
        if json {
            contains(&answer.stdout, br#""task_hold":{"reason":"Deadline passed","way_out":"#);
        } else {
            contains(&answer.stdout, b"held: task 2 (Deadline passed)\nway out: ");
            contains(&answer.stdout, b"next: temper ctl DIR task show 2\n");
        }
    }
}

#[test]
fn a_landing_wait_ends_on_the_change_tasks_hold_without_a_panel_change() {
    for json in [false, true] {
        for initial in [false, true] {
            let mut root = f::signed_in(f::PARTY);
            let call = root.submit_prepared(
                f::call(&["change", "show", "2", "--project", "1", "--until", "landed"]),
                json,
                None,
            );
            let held = f::held_task(task(false, false), c::HoldCategory::Deadline);
            if initial {
                root.serve(call, f::task_result(held.clone()));
                root.deliver_subject(
                    &client::Watchable::Jig(c::Subject::Task { task: 2 }),
                    c::Delivery::Task(Box::new(held.clone())),
                );
            }
            deliver(&mut root, panel(w::Step::Checking));
            if !initial {
                assert!(root.answer(call).is_none());
                root.deliver_subject(
                    &client::Watchable::Jig(c::Subject::Task { task: 2 }),
                    c::Delivery::Task(Box::new(held)),
                );
            }
            let answer = root.answer(call).expect("hold ends the wait at once");
            assert_eq!(answer.status, 3);
            contains(&answer.stdout, b"Deadline passed");
            contains(&answer.stdout, b"task release 2 --hold 9");
            contains(&answer.stdout, if json { br#""met":false,"why":"held"# } else { b"not met: held" });
            assert_eq!(root.watches.len(), 0, "all change watches close: {:?}", root.watches);
        }
    }
}

#[test]
fn an_early_panel_waits_for_the_change_tasks_hold_read() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["change", "show", "2", "--project", "1"]);
    deliver_panel(&mut root, panel(w::Step::Checking));
    assert!(root.answer(call).is_none(), "the forge panel alone cannot attest no task hold");
    root.serve(call, f::task_result(f::held_task(task(false, false), c::HoldCategory::Deadline)));
    let answer = root.answer(call).unwrap();
    contains(&answer.stdout, b"held: task 2 (Deadline passed)");
    contains(&answer.stdout, b"task release 2 --hold 9");
}

#[test]
fn a_change_task_hold_is_shown_beside_its_held_reviewer() {
    for json in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit_prepared(f::call(&["change", "show", "2"]), json, None);
        root.serve(call, f::task_result(f::held_task(task(false, false), c::HoldCategory::Deadline)));
        reviewing(&mut root, call);
        root.serve(call, f::task_result(f::held_task(f::goal(REVIEWER, c::WaitsOn::Nothing), c::HoldCategory::Budget)));
        let answer = root.answer(call).unwrap();
        contains(&answer.stdout, b"Deadline passed");
        contains(&answer.stdout, b"task release 2 --hold 9");
        contains(&answer.stdout, b"Insufficient activation budget");
        if json {
            contains(&answer.stdout, br#""run_hold":"Insufficient activation budget"#);
        } else {
            contains(&answer.stdout, b"held: task 8 (Insufficient activation budget)");
        }
    }
}

#[test]
fn a_change_task_hold_changes_the_digest_without_a_forge_panel_change() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "changed", "--json"]);
    deliver(&mut root, panel(w::Step::Checking));
    assert!(root.answer(call).is_none());
    root.deliver_subject(
        &client::Watchable::Jig(c::Subject::Task { task: 2 }),
        c::Delivery::Task(Box::new(f::held_task(task(false, false), c::HoldCategory::Deadline))),
    );
    let answer = root.answer(call).expect("the hold changes what change show prints and hashes");
    assert_eq!(answer.status, 0);
    contains(&answer.stdout, br#""met":true"#);
    contains(&answer.stdout, b"Deadline passed");
}

const SIGN_OFF_SINCE: skein_lib::Wall = skein_lib::Wall::from_nanos(1_792_854_120_000_000_000);
const SIGN_OFF_DUE: skein_lib::Wall = skein_lib::Wall::from_nanos(1_792_868_520_000_000_000);
const OWNER_ASK_WAIT: &[u8] = b"wait: sign-off at queued: the owners' sign-off of project 1's .temper/, task 3 \xc2\xb7 since 2026-10-24 15:02 UTC \xc2\xb7 is overdue at 2026-10-24 19:02 UTC\n";
const OWNER_ASK_JSON: &[u8] = br#""wait":{"task":2,"kind":"sign-off","object":{"procedure":{"step":111,"things":[{"what":18,"number":1,"owner":null},{"what":2,"number":3,"owner":null}]}},"since":1792854120000000000,"bound":{"at":1792868520000000000,"then":"overdue"},"hears":null}"#;

fn queued() -> w::ChangePanel {
    panel(w::Step::Queued(w::Queued { place: 1, ahead: List::with_capacity(0) }))
}

fn sign_off(things: List<c::Thing>) -> c::Wait {
    c::Wait {
        task: CHANGE_TASK,
        kind: c::WaitKind::SignOff,
        object: c::WaitObject::Procedure { step: wire::waits::CHANGE_QUEUED, things },
        since: SIGN_OFF_SINCE,
        bound: c::waits::Bound::At { at: SIGN_OFF_DUE, then: c::AtBound::Overdue },
        hears: None,
        deferral: None,
    }
}

fn owner_ask_wait() -> c::Wait {
    sign_off(List::from_boxed(Box::new([
        c::Thing { what: wire::waits::THING_OWNER_SIGN_OFF, number: 1, owner: None },
        c::Thing { what: wire::waits::THING_TASK, number: 3, owner: None },
    ])))
}

fn task_waiting_on(wait: c::Wait) -> c::Task {
    let mut task = task(false, false);
    task.wait = Some(wait.clone());
    task.waits = List::from_boxed(Box::new([wait]));
    task.wait_count = task.waits.len();
    task
}

fn show_with_task(json: bool, doc: c::Task, panel: w::ChangePanel) -> jig::Printed {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit_prepared(f::call(&["change", "show", "2", "--project", "1"]), json, None);
    root.serve(call, f::task_result(doc));
    deliver_panel(&mut root, panel);
    root.answer(call).expect("change show answered")
}
fn show_queued(json: bool, doc: c::Task) -> jig::Printed {
    let answer = show_with_task(json, doc, queued());
    assert_eq!(answer.status, 0);
    answer
}

#[test]
fn an_own_sign_off_wait_replaces_the_queue_place_in_text_and_json() {
    let rule = sign_off(List::from_boxed(Box::new([
        c::Thing { what: wire::waits::THING_RULE, number: 5, owner: None },
        c::Thing { what: wire::waits::THING_ROLE, number: 0, owner: None },
    ])));
    for (wait, text, json) in [
        (owner_ask_wait(), OWNER_ASK_WAIT, OWNER_ASK_JSON),
        (rule, b"wait: sign-off at queued: rule 5, role 0 \xc2\xb7 since 2026-10-24 15:02 UTC \xc2\xb7 is overdue at 2026-10-24 19:02 UTC\n", br#""wait":{"task":2,"kind":"sign-off","object":{"procedure":{"step":111,"things":[{"what":7,"number":5,"owner":null},{"what":6,"number":0,"owner":null}]}},"since":1792854120000000000,"bound":{"at":1792868520000000000,"then":"overdue"},"hears":null}"#),
    ] {
        let doc = task_waiting_on(wait);
        let plain = show_queued(false, doc.clone());
        contains(&plain.stdout, b"step: queued\n");
        contains(&plain.stdout, text);
        assert!(skein_lib::bytes::find(&plain.stdout, b"queued: place").is_none());
        let structured = show_queued(true, doc);
        f::unique_keys(&structured.stdout).expect("valid change JSON");
        contains(&structured.stdout, json);
        assert!(skein_lib::bytes::find(&structured.stdout, br#""queue":"#).is_none());
        contains(&plain.stdout, &f::last_digest(&structured.stdout));
    }
}

#[test]
fn descendant_waits_leave_the_queue_place_and_digest_unchanged() {
    let mut sign_off = owner_ask_wait();
    sign_off.task = 3;
    let mut party = f::question_to_task(3);
    party.kind = c::WaitKind::Party;
    party.object = c::WaitObject::Entry {
        kind: c::WaitedFor::PersonTask,
        number: 3,
        at: c::EscalationHolder::Role { project: 1, role: 0 },
    };
    for json in [false, true] {
        let baseline = show_queued(json, task(false, false));
        contains(&baseline.stdout, if json { br#""queue":{"place":1,"ahead":[]}"# } else { b"queued: place 1\n" });
        for wait in [&sign_off, &party] {
            let answer = show_queued(json, task_waiting_on(wait.clone()));
            assert_eq!(answer.stdout, baseline.stdout);
        }
    }
}

#[test]
fn a_sign_off_wait_appearing_and_clearing_changes_the_digest_without_a_panel_update() {
    let mut root = f::signed_in(f::PARTY);
    let baseline = f::last_digest(&show_queued(true, task(false, false)).stdout);
    let waiting = task_waiting_on(owner_ask_wait());
    let subject = client::Watchable::Jig(c::Subject::Task { task: 2 });
    let mut since = baseline.clone();
    for (before, after) in [(task(false, false), waiting.clone()), (waiting, task(false, false))] {
        root.pending_reads.push(root.next + 1);
        let call = root.wait_since(&["change", "show", "2", "--project", "1"], &["--until", "changed"], &since);
        root.serve(call, f::task_result(before));
        deliver_panel(&mut root, queued());
        assert!(root.answer(call).is_none());
        root.deliver_subject(&subject, c::Delivery::Task(Box::new(after)));
        let answer = root.answer(call).expect("the task's wait changes the digest without a forge update");
        assert_eq!(answer.status, 0);
        let digest = f::last_digest(&answer.stdout);
        assert_ne!(digest, since);
        since = digest;
    }
    assert_eq!(since, baseline);
}

#[test]
fn a_panel_ending_during_a_delegate_read_still_reads_the_change_task() {
    let (mut root, call) = reviewing_call(&["change", "show", "2", "--project", "1", "--until", "landed"]);
    end_panel(&mut root, call, c::WatchEnd::SubjectEnded);
    // The delegate's old terminal may arrive before the change's final task read.
    root.serve(call, f::task_result(f::goal(REVIEWER, c::WaitsOn::Nothing)));
    serve(&mut root, call, true, true);
    deliver(&mut root, panel(landed()));
    assert_eq!(root.answer(call).unwrap().status, 0);
}

fn turn_panel(step: w::Step, landing: Option<u64>) -> w::ChangePanel {
    w::ChangePanel { way: w::Way::Turn, in_landing: landing, ..panel(step) }
}
#[test]
fn ready_and_preparing_text_names_the_way_and_landing() {
    let member = w::InLanding { landing: Some(61) };
    for (name, step) in
        [("change_ready", w::Step::Ready(member.clone())), ("change_preparing", w::Step::Preparing(member))]
    {
        let answer = print_panel(&turn_panel(step, Some(61)), false);
        assert_eq!(answer.status, 0);
        f::check_golden(name, &answer.stdout);
    }
}
#[test]
fn a_queue_change_prints_no_way_line() {
    let answer = print_panel(&panel(w::Step::Checking), false);
    assert_eq!(answer.status, 0);
    assert!(skein_lib::bytes::find(&answer.stdout, b"way:").is_none());
}
#[test]
fn a_turn_change_waiting_for_room_prints_its_way_alone() {
    let answer = print_panel(&turn_panel(w::Step::Ready(w::InLanding { landing: None }), None), false);
    contains(&answer.stdout, b"step: ready\nway: turn\nhead ");
}
#[test]
fn ready_and_preparing_wait_for_landed() {
    let member = w::InLanding { landing: Some(61) };
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "landed"]);
    for step in [w::Step::Ready(member.clone()), w::Step::Preparing(member)] {
        deliver(&mut root, turn_panel(step, Some(61)));
        assert!(root.answer(call).is_none());
    }
    deliver(&mut root, panel(landed()));
    assert_eq!(root.answer(call).unwrap().status, 0);
}
// The QA change's panel names a reviewer that remains held through restart.
const REVIEWER: u64 = 8;
// QA's 12 s condition timeout is shorter than the link's 30 s deadline.
const RESTART_TIMEOUT: Duration = Duration::from_secs(12);
fn reviewing(root: &mut f::Harness, call: u32) {
    let mut parts = panel(w::Step::Gating);
    parts.runs = Some(REVIEWER);
    root.serving = Some(call);
    deliver(root, parts);
    root.serving = None;
}
fn reviewing_call(argv: &[&str]) -> (f::Harness, u32) {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(argv);
    reviewing(&mut root, call);
    (root, call)
}
fn stop_panel(root: &mut f::Harness, call: u32) {
    let token = root.watch_token(&change::subject(2, 1, &root.limits));
    root.serving = Some(call);
    root.client(client::Event::Up { up: client::Up::WatchEnded { watch: token, end: c::WatchEnd::Stopping } });
    root.serving = None;
}
#[test]
fn a_change_wait_keeps_its_panel_when_a_restart_cuts_its_read() {
    let (mut root, call) =
        reviewing_call(&["change", "show", "2", "--project", "1", "--until", "ci:failed", "--timeout", "12s"]);
    stop_panel(&mut root, call);
    root.serve(call, c::ReadResult::None(c::ReadNone::Unreachable));
    let answer = match root.answer(call) {
        Some(answer) => Some((answer.status, answer.stderr)),
        None => None,
    };
    assert_eq!(answer, None);
    root.now = root.now.saturating_add(RESTART_TIMEOUT);
    root.serving = Some(call);
    root.fire();
    let answer = root.answer(call).expect("condition timeout answers");
    assert_eq!(answer.status, 3);
    contains(&answer.stdout, b"step: gating");
    contains(&answer.stdout, b"not met: timeout");
    assert!(answer.stderr.is_empty());
}
#[test]
fn a_stopping_panel_does_not_read_its_stale_reviewer() {
    let (mut root, call) = reviewing_call(&["change", "show", "2", "--project", "1", "--until", "ci:failed"]);
    root.serve(call, f::task_result(f::held_task(f::goal(REVIEWER, c::WaitsOn::Nothing), c::HoldCategory::Budget)));
    stop_panel(&mut root, call);
    assert!(root.reads.is_empty(), "a stopping watch is no new panel delivery");
}

#[test]
fn a_retried_reviewer_read_keeps_its_target_and_hold() {
    let (mut root, call) =
        reviewing_call(&["change", "show", "2", "--project", "1", "--until", "ci:failed", "--timeout", "12s"]);
    root.serve(call, c::ReadResult::None(c::ReadNone::Unreachable));
    root.now = root.now.saturating_add(root.limits.domain.client.domain.backoff.first);
    root.serving = Some(call);
    root.fire();
    root.serving = None;
    assert_eq!(root.reads[&call].1, c::Read::Task { task: REVIEWER });
    root.serve(call, f::task_result(f::held_task(f::goal(REVIEWER, c::WaitsOn::Nothing), c::HoldCategory::Budget)));
    root.now = root.now.saturating_add(RESTART_TIMEOUT);
    root.fire();
    let answer = root.answer(call).expect("condition timeout");
    assert_eq!(answer.status, 3);
    contains(&answer.stdout, b"held: task 8 (Insufficient activation budget)");
}
#[test]
fn a_landing_repair_is_read_with_its_delegate_in_text_and_json() {
    for json in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let argv = if json { &["change", "show", "2", "--json"][..] } else { &["change", "show", "2"][..] };
        let call = root.submit(argv);
        assert_eq!(root.reads[&call].1, c::Read::Task { task: 2 });
        serve(&mut root, call, false, false);
        let step = w::Step::Repairing(w::Repairing { reason: w::Reason::Landing(w::GateReason { gate: 0 }) });
        let mut parts = panel(step);
        parts.way = w::Way::Turn;
        parts.in_landing = Some(13);
        parts.runs = Some(15);
        root.serving = Some(call);
        deliver_panel(&mut root, parts);
        root.serving = None;
        assert_eq!(root.reads[&call].1, c::Read::Task { task: 15 });
        root.serve(call, f::task_result(f::goal(15, c::WaitsOn::Nothing)));
        let answer = root.answer(call).expect("the landing repair remains readable");
        assert_eq!(answer.status, 0);
        assert!(answer.stderr.is_empty());
        if json {
            contains(&answer.stdout, br#""step":"repairing""#);
            contains(&answer.stdout, br#""repair":"landing""#);
            contains(&answer.stdout, br#""runs":15"#);
        } else {
            contains(&answer.stdout, b"Repairing: landing gate 0 failed.");
        }
    }
}

#[test]
fn reviewer_read_refusals_keep_their_ordinary_status_and_line() {
    for (why, status, line) in [
        (c::ReadNone::Unknown, 2, b"unknown\n".as_slice()),
        (c::ReadNone::Busy, 1, b"busy\n"),
        (c::ReadNone::SignedOut, 1, b"signed out\n"),
    ] {
        let (mut root, call) = reviewing_call(&["change", "show", "2", "--project", "1"]);
        root.serve(call, c::ReadResult::None(why));
        let answer = root.answer(call).expect("read refusal");
        assert_eq!(answer.status, status);
        assert_eq!(answer.stderr.as_ref(), line);
    }
}

fn after_step(which: u8) -> w::Step {
    let line: &[u8] = match which {
        0 => b"fast run 2 running",
        1 => b"fast run 2 \xc2\xb7 owns 1 test: no-break",
        _ => b"fast run 3",
    };
    let tiers = List::from_boxed(Box::new([Box::from(line)]));
    match which {
        0 => w::Step::Verifying(w::Verifying { merge: [34; 32], tiers }),
        1 => w::Step::Red(w::Red { merge: [34; 32], tiers }),
        _ => w::Step::Cleared(w::Cleared { merge: [34; 32], tiers, uncleared: which == 3 }),
    }
}
#[test]
fn after_landing_text_and_json_keep_tier_lines_merge_and_following_call() {
    for (which, line) in [
        (0, b"step: verifying \xc2\xb7 fast run 2 running".as_slice()),
        (1, b"step: red \xc2\xb7 fast run 2 \xc2\xb7 owns 1 test: no-break".as_slice()),
        (2, b"step: cleared \xc2\xb7 fast run 3".as_slice()),
        (3, b"step: landed, uncleared\n".as_slice()),
    ] {
        let value = panel(after_step(which));
        let text = print_panel(&value, false);
        assert_eq!(text.status, 0);
        contains(&text.stdout, line);
        contains(&text.stdout, b"2222222222222222222222222222222222222222");
        assert_eq!(skein_lib::bytes::find(&text.stdout, b"--until cleared").is_some(), which < 2);
        let json = print_panel(&value, true);
        contains(&json.stdout, br#""tiers":["fast run "#);
        if which == 1 {
            contains(&json.stdout, b"owns 1 test: no-break");
        }
        contains(&json.stdout, br#""merge":"2222222222222222222222222222222222222222""#);
    }
}
#[test]
fn landed_is_met_by_every_later_step_and_cleared_waits_through_red() {
    for which in 0..4 {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "landed"]);
        deliver(&mut root, panel(after_step(which)));
        assert_eq!(root.answer(call).unwrap().status, 0);
    }
    for final_step in [2, 3] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "cleared"]);
        for pending in [0, 1] {
            deliver(&mut root, panel(after_step(pending)));
            assert!(root.answer(call).is_none());
        }
        deliver(&mut root, panel(after_step(final_step)));
        assert_eq!(root.answer(call).unwrap().status, 0);
    }
}

fn question_parts() -> w::ChangePanel {
    let mut parts = panel(w::Step::Checking);
    let mut open = List::with_capacity(5);
    for (asker, number, line, stands, blocked) in [
        (7, 1, b"Which branch?".as_slice(), w::Stands::Asked, None),
        (8, 2, b"Which check?".as_slice(), w::Stands::Taken, None),
        (9, 3, b"Which dependency?".as_slice(), w::Stands::Held, Some(blocker(Some(15), 2_000_000_000))),
        (10, 4, b"Which repair?".as_slice(), w::Stands::Held, Some(blocker(None, 3_000_000_000))),
        (11, 5, b"Which resolution?".as_slice(), w::Stands::Held, None),
    ] {
        open.push(w::Question { asker, number, line: Box::from(line), stands, blocked }).unwrap();
    }
    parts.questions = w::Questions { route: w::Route::Up, taken: w::Used { used: 2, limit: 4 }, open };
    parts
}
#[test]
fn change_show_prints_its_questions() {
    let value = question_parts();
    let text = print_panel(&value, false);
    assert_eq!(text.status, 0);
    f::check_golden("change_questions", &text.stdout);
    let json = print_panel(&value, true);
    contains(&json.stdout, br#""questions":{"route":"up","taken":2,"limit":4,"open":[{"asker":7,"number":1,"line":"Which branch?","stands":"asked"},{"asker":8,"number":2,"line":"Which check?","stands":"taken"},{"asker":9,"number":3,"line":"Which dependency?","stands":"held","held":{"blocker":{"task":15},"since":"1970-01-01T00:00:02Z"}},{"asker":10,"number":4,"line":"Which repair?","stands":"held","held":{"blocker":"room","since":"1970-01-01T00:00:03Z"}},{"asker":11,"number":5,"line":"Which resolution?","stands":"held"}]}"#);
}
fn blocker(dependency: Option<u64>, since: u64) -> w::QuestionBlocker {
    w::QuestionBlocker { dependency, since }
}

#[test]
fn change_show_names_asked_and_held_questions() {
    for (stands, blocked, text, json) in [
        (w::Stands::Asked, None, b"asked of requester".as_slice(), br#""stands":"asked""#.as_slice()),
        (
            w::Stands::Held,
            Some(blocker(Some(15), 2_000_000_000)),
            b"answered, held until task 15 ends, since 1970-01-01T00:00:02Z \xc2\xb7 Which branch?\n",
            br#""stands":"held","held":{"blocker":{"task":15},"since":"1970-01-01T00:00:02Z"}}"#,
        ),
        (
            w::Stands::Held,
            Some(blocker(None, 3_000_000_000)),
            b"answered, held for message room, since 1970-01-01T00:00:03Z \xc2\xb7 Which branch?\n",
            br#""stands":"held","held":{"blocker":"room","since":"1970-01-01T00:00:03Z"}}"#,
        ),
        (w::Stands::Held, None, b"answered, held \xc2\xb7 Which branch?\n", br#""stands":"held"}"#),
    ] {
        let mut parts = question_parts();
        parts.questions.open = List::from_boxed(Box::new([w::Question {
            asker: 7,
            number: 1,
            line: Box::from(b"Which branch?".as_slice()),
            stands,
            blocked,
        }]));
        contains(&print_panel(&parts, false).stdout, text);
        let answer = print_panel(&parts, true);
        contains(&answer.stdout, json);
        assert!(skein_lib::bytes::find(&answer.stdout, br#""foreman":"#).is_none());
    }
}

const ONE_ASKED: u32 = 1; // Only the asked question in `question_parts` can carry a deferral.
const PAST_ONE_ASKED: u32 = ONE_ASKED + 1;
const REQUESTER_DEFERRED: &[u8] = b"asked of requester, deferred since 2026-11-24 06:19 UTC: waiting for the answer to question 248962, because the user rules on the budget \xc2\xb7 Which branch?\n";

#[test]
fn change_show_reads_the_relays_deferral_from_its_task() {
    for json in [false, true] {
        let answer = show_questions(json, task_with_question());
        assert_eq!(answer.status, 0);
        if json {
            f::unique_keys(&answer.stdout).expect("valid change JSON");
            let asked = skein_lib::bytes::concat(&[br#""stands":"asked","#, f::ANSWER_DEFERRAL_JSON, b"}"]);
            contains(&answer.stdout, &asked);
            assert_eq!(skein_lib::bytes::count(&answer.stdout, br#""deferral":"#, PAST_ONE_ASKED), ONE_ASKED);
        } else {
            contains(&answer.stdout, REQUESTER_DEFERRED);
            assert_eq!(skein_lib::bytes::count(&answer.stdout, b"deferred since", PAST_ONE_ASKED), ONE_ASKED);
        }
    }
}

#[test]
fn change_show_ignores_deferrals_of_descendant_questions() {
    let mut descendant = task_with_question();
    let mut wait = descendant.waits.get(0).expect("relayed question fixture").clone();
    wait.task = f::QUESTION_TASK;
    descendant.waits = List::with_capacity(0);
    descendant.wait_count = 0;
    descendant.wait = Some(wait);
    for json in [false, true] {
        let plain = show_questions(json, task(false, false));
        let other = show_questions(json, descendant.clone());
        assert_eq!(other.status, plain.status);
        assert_eq!(other.stdout, plain.stdout);
    }
}

#[test]
fn change_show_watch_reads_deferrals_after_its_first_document() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["change", "show", "2", "--project", "1", "--until", "changed"]);
    deliver(&mut root, question_parts());
    let doc = task_with_question();
    root.deliver_subject(
        &client::Watchable::Jig(c::Subject::Task { task: doc.chip.task }),
        c::Delivery::Task(Box::new(doc)),
    );
    let answer = root.answer(call).expect("the deferral changes the read without a forge update");
    assert_eq!(answer.status, 0);
    contains(&answer.stdout, REQUESTER_DEFERRED);
}

fn show_questions(json: bool, task: c::Task) -> jig::Printed {
    show_with_task(json, task, question_parts())
}

fn task_with_question() -> c::Task {
    let mut wait = f::question_to_task(CHANGE_TASK);
    wait.deferral = Some(f::budget_deferral(c::DeferUntil::Answer { question: f::BUDGET_QUESTION }));
    let mut task = task_waiting_on(wait);
    task.waits_on = c::WaitsOn::Question { number: f::OWN_QUESTION };
    task
}

#[test]
fn ordinary_and_json_red_reads_keep_long_ids_and_many() {
    let prefix = "slow run 3 · owns 1 test: ".as_bytes();
    let mut long = skein_lib::Writer::new(prefix.len().checked_add(256).unwrap());
    long.put(prefix).unwrap();
    long.put(&[b'x'; 256]).unwrap();
    let long = long.finish();
    for line in [long.as_ref(), b"slow run 3 \xc2\xb7 suspected of many tests"] {
        let tiers = List::from_boxed(Box::new([Box::from(line)]));
        let step = w::Step::Red(w::Red { merge: [34; 32], tiers });
        let value = panel(step);
        for json in [false, true] {
            let printed = print_panel(&value, json);
            assert_eq!(printed.status, 0);
            contains(&printed.stdout, line);
            contains(&printed.stdout, b"2222222222222222222222222222222222222222");
        }
    }
}

#[test]
fn resource_holds_keep_full_names_and_recovery_in_both_ctl_forms() {
    const WORDS: &[u8] = b"watch resources on branch temper/11/c13 in playground/widget: forge.client.resources is 8, and this needs 9: a limit in temper-limits. Ask temper to raise it, or raise it from Needs you. This goes on by itself once room frees or the limit rises.";
    assert!(WORDS.len() > 128);
    for (command, json) in [("task", false), ("task", true), ("change", false), ("change", true)] {
        let mut root = f::signed_in(f::PARTY);
        let arguments = [command, "show", "2", "--project", "1"];
        let arguments = if command == "change" { &arguments[..] } else { &arguments[..3] };
        let call = root.submit_prepared(f::call(arguments), json, None);
        if command == "change" {
            end_panel(&mut root, call, c::WatchEnd::Unknown);
        }
        let mut held = f::held_task(task(false, false), c::HoldCategory::ResourceUnavailable);
        held.hold.as_mut().unwrap().words = Some(f::document_text(WORDS));
        root.serve(call, f::task_result(held));
        let printed = root.answer(call).expect("held task read");
        assert!(
            skein_lib::bytes::find(&printed.stdout, WORDS).is_some()
                || skein_lib::bytes::find(&printed.stderr, WORDS).is_some()
        );
    }
}

pub(super) fn approval_parts() -> w::ChangePanel {
    let mut parts = queued();
    parts.approvals = List::from_boxed(Box::new([w::Approval {
        scope: 1,
        number: 2,
        role: 0,
        freshness: w::RuleFreshness::Clean,
        required: 1,
        read: w::ReviewRead::Complete,
        counted: List::with_capacity(0),
        remaining: Some(1),
        refused: false,
    }]));
    parts.unmapped_reviews =
        List::from_boxed(Box::new([w::UnmappedReview { account: 99, head: [17; 32], verdict: w::Verdict::Approved }]));
    parts
}

#[test]
fn approval_wait_text_and_json_send_the_person_to_the_pull_request() {
    for (json, satisfied) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut root = f::signed_in(f::PARTY);
        let parts = if satisfied { satisfied_approval_parts() } else { approval_parts() };
        let answer = read_panel(&mut root, parts, json);
        assert_eq!(answer.status, 0);
        if satisfied {
            if json {
                contains(&answer.stdout, br#""remaining":0"#);
                contains(
                    &answer.stdout,
                    br#""counted":[{"person":7,"head":"2222222222222222222222222222222222222222"}]"#,
                );
            } else {
                contains(&answer.stdout, b"counted person 7 at head 2222222222222222222222222222222222222222");
                contains(&answer.stdout, b"remaining 0");
                contains(&answer.stdout, b"next: temper ctl DIR change show 2 --until landed");
            }
        } else if json {
            contains(&answer.stdout, br#""role":0,"required":1,"freshness":"clean","read":"complete","remaining":1"#);
            contains(&answer.stdout, br#""counted":[]"#);
            contains(&answer.stdout, br#""account":99,"head":"1111111111111111111111111111111111111111","verdict":"approved","reason":"forge account mapped to no person""#);
        } else {
            contains(
                &answer.stdout,
                b"approval: scope 1 rule 2 role 0 clean required 1; reviews complete; counted 0; remaining 1",
            );
            contains(&answer.stdout, b"uncounted review: forge account 99 at head 1111111111111111111111111111111111111111 approved; mapped to no person");
            contains(&answer.stdout, b"next: review the pull request http://127.0.0.1:3000/qa/pilot-20261026/pulls/1");
            assert!(skein_lib::bytes::find(&answer.stdout, b"--until landed").is_none());
        }
    }
}

#[test]
fn a_sign_off_follows_the_review_lines_and_changes_the_digest() {
    let mut root = f::signed_in(f::PARTY);
    let mut parts = approval_parts();
    let before = f::last_digest(&read_panel(&mut root, parts.clone(), true).stdout);

    parts.signed =
        List::from_boxed(Box::new([w::ChangesSigned { party: 7, head: [0xab; 32], at: 5_123_456_789, name: None }]));
    let text = read_panel(&mut root, parts.clone(), false);
    assert_eq!(text.status, 0);
    let approval = skein_lib::bytes::find(&text.stdout, b"approval:").unwrap();
    let unmapped = skein_lib::bytes::find(&text.stdout, b"uncounted review:").unwrap();
    let signed = skein_lib::bytes::find(&text.stdout, b"signed:").expect("sign-off line");
    assert!(approval < unmapped && unmapped < signed);
    contains(&text.stdout, b"signed: person 7 at head abababababababababababababababababababababababababababababababab \xc2\xb7 1970-01-01T00:00:05Z\n");

    let json = read_panel(&mut root, parts, true);
    assert_eq!(json.status, 0);
    contains(&json.stdout, br#""signed":[{"person":7,"head":"abababababababababababababababababababababababababababababababab","at":"1970-01-01T00:00:05Z"}]"#);
    let after = f::last_digest(&json.stdout);
    assert_ne!(before, after);
    contains(&text.stdout, &after);
}

fn satisfied_approval_parts() -> w::ChangePanel {
    let mut parts = approval_parts();
    let approval = parts.approvals.get_mut(0).unwrap();
    approval.remaining = Some(0);
    approval.counted = List::from_boxed(Box::new([w::CountedReview { person: 7, head: [34; 32] }]));
    parts
}

#[test]
fn no_ci_rule_prints_not_required_and_preserves_the_observation_in_json() {
    let mut parts = panel(landed());
    parts.ci_required = false;
    let text = print_panel(&parts, false);
    contains(&text.stdout, b"CI not required");
    let json = print_panel(&parts, true);
    contains(&json.stdout, br#""ci_required":false,"ci":"pending""#);
}

#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "independent expected text and JSON for the source commit spellings"
)]
fn opened_panels_print_the_source_and_the_head_taking_kept() {
    let mut kept_head = [0xab; 32];
    kept_head.get_mut(20..).unwrap().fill(0);
    let mut named_head = [0xcd; 32];
    named_head.get_mut(20..).unwrap().fill(0);
    for step in [w::Step::Taking, w::Step::Opening, landed()] {
        for (kept, kept_hex) in [
            (None, ""),
            (Some(kept_head), "abababababababababababababababababababab"),
            (Some([0xab; 32]), "abababababababababababababababababababababababababababababababab"),
        ] {
            for (at, named) in [
                (None, "its head"),
                (Some(named_head), "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd"),
                (Some([0xcd; 32]), "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd"),
            ] {
                let mut parts = panel(step.clone());
                parts.source = Some(w::PanelSource { branch: b"docs/x".as_slice().into(), at, kept });
                let mut root = f::signed_in(f::PARTY);
                let printed = read_panel(&mut root, parts.clone(), false);
                if step == w::Step::Taking {
                    let line = if kept.is_some() {
                        format!("step: taking docs/x {kept_hex}\n")
                    } else {
                        "step: taking docs/x\n".to_owned()
                    };
                    contains(&printed.stdout, line.as_bytes());
                }
                let line = if kept.is_some() {
                    format!("source: docs/x at {named} · kept {kept_hex}\n")
                } else {
                    format!("source: docs/x at {named}\n")
                };
                contains(&printed.stdout, line.as_bytes());
                let head = skein_lib::bytes::find(&printed.stdout, b"head 1111").unwrap();
                let source = skein_lib::bytes::find(&printed.stdout, b"source:").unwrap();
                assert!(source > head);
                let printed = read_panel(&mut root, parts, true);
                let at = if at.is_some() { format!("\"{named}\"") } else { "null".to_owned() };
                let kept = if kept.is_some() { format!("\"{kept_hex}\"") } else { "null".to_owned() };
                contains(
                    &printed.stdout,
                    format!(r#""source":{{"branch":"docs/x","at":{at},"kept":{kept}}}"#).as_bytes(),
                );
            }
        }
    }
}

#[test]
fn change_show_names_each_distinct_forge_hold_in_text_and_json() {
    for (hold, machine, text) in [
        (w::Hold::Failed, "failed", "a change stopped: a delegate or forge effect failed"),
        (w::Hold::Runner, "runner", "CI's runner kept failing"),
        (w::Hold::RedStands, "red_stands", "a red stands after a repair that changed nothing"),
        (w::Hold::CloseRefused, "close_refused", "the close check refused the branch"),
        (w::Hold::Copy, "copy", "its copy is responsible for the repair"),
        (w::Hold::GoalBase, "goal_base", "the landing base gained .goal/"),
    ] {
        let mut parts = panel(w::Step::Checking);
        parts.hold = Some(hold);
        let answer = print_panel(&parts, false);
        assert_eq!(answer.status, 0);
        contains(&answer.stdout, &skein_lib::bytes::concat(&[b"held: ", text.as_bytes(), b" at checking\n"]));
        let answer = print_panel(&parts, true);
        assert_eq!(answer.status, 0);
        contains(&answer.stdout, &skein_lib::bytes::concat(&[br#""hold":""#, machine.as_bytes(), b"\""]));
    }
}

#[test]
fn a_no_test_hold_has_its_machine_word() {
    for json in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let words = f::extended(
            &["change", "show", "2", "--project", "1", "--until", "held"],
            if json { &["--json"] } else { &[] },
        );
        let call = root.submit(words.as_slice());
        let mut panel = panel(w::Step::Checking);
        panel.hold = Some(w::Hold::NoTest);
        deliver(&mut root, panel);
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 0);
        contains(&answer.stdout, if json { b"no_test" } else { b"its repair found no failed test" });
    }
}

#[test]
fn mcp_change_next_waits_until_landed() {
    let mut root = f::choice_root_with_style(f::me(f::PARTY), crate::root::CallStyle::Mcp);
    let answer = read_panel(&mut root, panel(w::Step::Checking), false);
    contains(&answer.stdout, br#"next: read {"tool":"change show","arguments":{"task":2,"until":"landed"}}"#);
    super::jig::assert_printed_calls(&answer.stdout, 1);
}

#[test]
fn mcp_task_next_reads_its_change_panel() {
    let (mut root, call) = f::read_call_with_style(&["task", "show", "2"], crate::root::CallStyle::Mcp);
    root.serve(call, f::task_result(task(false, true)));
    let answer = root.answer(call).expect("task read answered");
    contains(&answer.stdout, br#"next: read {"tool":"change show","arguments":{"task":2}}"#);
    super::jig::assert_printed_reads(&answer.stdout, 1);
}
