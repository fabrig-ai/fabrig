use super::{fixtures, fixtures::first_run as f};

use crate::{common::chat_line::Run, look};

use jig_client::contract as c;

use skein_lib::{List, Token, Wall};

use skein_ui::{Builder, Role, Tree};

const CALLS: u32 = 16;

fn call(number: u64, tool: &[u8], input: &[u8], outcome: Option<&[u8]>) -> c::Call {
    let c::Block::Call(call) = f::call(number, tool, input, outcome) else { panic!("call") };
    call
}

fn current() -> c::CurrentCall {
    c::CurrentCall {
        identity: c::CallIdentity { owner: Token::new(1), sequence: 1, retry: 0, id: f::text(b"current") },
        tool: f::text(b"settings"),
        input: f::text(br#"{"setting":{"kind":"template","number":2}}"#),
        cut: false,
        began: None,
    }
}

fn line(
    calls: &[c::Call],
    summaries: &[(u64, c::Text)],
    current: Option<&c::CurrentCall>,
    running: bool,
    seconds: u64,
) -> Tree {
    line_with_words(calls, summaries, current, running, seconds, &fixtures::browser_words())
}

fn line_with_words(
    calls: &[c::Call],
    summaries: &[(u64, c::Text)],
    current: Option<&c::CurrentCall>,
    running: bool,
    seconds: u64,
    words: &crate::words::Words,
) -> Tree {
    let mut b = Builder::new(&fixtures::tree_limits());
    let mut run = Run::with_capacity(CALLS);
    for (at, call) in calls.iter().enumerate() {
        run.call(
            call,
            Wall::from_nanos(
                u64::try_from(at).unwrap().checked_mul(seconds).unwrap().checked_mul(1_000_000_000).unwrap(),
            ),
            None,
        );
    }
    for (call, summary) in summaries {
        run.result(*call, summary);
    }
    run.flush(&mut b, current, running, words, false);
    b.finish()
}

fn disclosure(tree: &Tree) -> &skein_ui::Node {
    for node in tree.nodes() {
        if node.role == Role::Disclosure {
            return node;
        }
    }
    panic!("run disclosure")
}

#[test]
fn read_docs_counts_topics_not_calls() {
    let tree = line(
        &[
            call(1, b"read_docs", br#"{"topic":"hold"}"#, None),
            call(2, b"read_docs", br#"{"topic":"hold","from":12}"#, None),
            call(3, b"read_docs", br#"{"search":"word"}"#, None),
        ],
        &[],
        None,
        false,
        0,
    );
    assert_eq!(disclosure(&tree).name.as_deref(), Some(b"Read 2 docs".as_slice()));
}

#[test]
fn read_docs_run_describes_only_whole_seconds() {
    let hold = call(1, b"read_docs", br#"{"topic":"hold"}"#, None);
    let chat = call(2, b"read_docs", br#"{"topic":"chat"}"#, None);
    let words = fixtures::browser_words();
    let first = Wall::from_nanos(500_000_000);
    for (elapsed_nanos, description) in [(999_999_999, None), (1_000_000_000, Some(b"1 s".as_slice()))] {
        let last = Wall::from_nanos(first.as_nanos().checked_add(elapsed_nanos).expect("test time fits"));
        let mut b = Builder::new(&fixtures::tree_limits());
        let mut run = Run::with_capacity(CALLS);
        run.call(&hold, first, None);
        run.call(&chat, last, None);
        run.flush(&mut b, None, false, &words, false);
        let tree = b.finish();
        let line = disclosure(&tree);
        assert_eq!(line.name.as_deref(), Some(b"Read 2 docs".as_slice()), "at {elapsed_nanos} ns");
        assert_eq!(line.description.as_deref(), description, "at {elapsed_nanos} ns");
    }
}

#[test]
fn one_call_alone_says_what_it_touched() {
    for (tool, input, expected) in [
        (b"read_docs".as_slice(), br#"{"topic":"hold"}"#.as_slice(), b"Read the page hold".as_slice()),
        (b"read_docs", br#"{"search":"word"}"#, b"Searched the docs for word"),
        (b"settings", br#"{"setting":{"kind":"template","number":2}}"#, b"Checked template 2"),
    ] {
        assert_eq!(
            disclosure(&line(&[call(1, tool, input, None)], &[], None, false, 0)).name.as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn a_tool_outside_the_table_is_its_name() {
    assert_eq!(
        disclosure(&line(
            &[call(1, b"read_file", b"{}", None), call(2, b"read_file", b"{}", None)],
            &[],
            None,
            false,
            0
        ))
        .name
        .as_deref(),
        Some("read_file ×2".as_bytes())
    );
}

#[test]
fn a_failed_call_is_said_on_the_line_and_its_row() {
    let mut failed = call(1, b"read_file", b"{}", Some(b"denied\nbody"));
    failed.failed = true;
    let tree = line(&[failed.clone()], &[], None, false, 0);
    let run = disclosure(&tree);
    assert_eq!(run.description.as_deref(), Some(b"1 failed".as_slice()));
    assert!(run.styles.as_slice().contains(&look::WORK_FAILED));
    assert!(!run.styles.as_slice().contains(&look::TASKS_RUN));
    assert_eq!(run.hint, None);
    assert!(fixtures::find(&tree, Role::Paragraph, b"read_file: failed: denied").is_some());
    for node in tree.nodes() {
        if node.role == Role::Paragraph {
            assert!(node.styles.as_slice().contains(&look::WORK_FAILED));
        }
    }
    let tree = line(&[failed.clone()], &[], Some(&current()), true, 0);
    assert_eq!(disclosure(&tree).styles.len(), 5);
    failed.outcome = None;
    let tree = line(&[failed], &[], None, false, 0);
    assert!(fixtures::find(&tree, Role::Paragraph, b"read_file: failed: ").is_some());
}

const DELIVER_INPUT: &[u8] = br#"{"fields":{"title":"Update CI"}}"#;
// Smith feedback encodes the diagnostic's line feed as \x0a.
const WORKFLOW_REFUSAL: &[u8] = br#"delivery-failed directory=1 reason=refused-by-target cut=0 tail="GitHub refused the push: this change edits `.github/workflows/`, and temper's App on this installation lacks the Workflows permission. Grant it on the App's page on GitHub, or leave the workflow change out.\x0arefusing to allow a GitHub App to create or update workflow `.github/workflows/ci.yml` without `workflows` permission""#;
const DELIVERY_FAILURE: &[u8] = br#"delivery-failed directory=1 reason=broken cut=0 tail="Push failed""#;

fn failed_deliver(answer: &[u8]) -> c::Call {
    let mut call = call(1, b"deliver", DELIVER_INPUT, Some(answer));
    call.failed = true;
    call
}

#[test]
fn a_failed_delivers_row_shows_the_bounded_host_line() {
    // Conversation design, section 1: the whole row has 160 bytes, including the ellipsis.
    const ROW_BYTES: usize = 160;
    let row = "deliver Update CI: failed: GitHub refused the push: this change edits `.github/workflows/`, and temper's App on this installation lacks the Workflows permiss…";
    let call = failed_deliver(WORKFLOW_REFUSAL);
    for words in [fixtures::browser_words(), fixtures::words()] {
        let tree = line_with_words(core::slice::from_ref(&call), &[], None, false, 0, &words);
        let mut name = None;
        for node in tree.nodes() {
            if node.role == Role::Paragraph {
                name = node.name.as_deref();
                break;
            }
        }
        let name = name.expect("named workflow refusal row");
        assert_eq!(name, row.as_bytes());
        assert_eq!(name.len(), ROW_BYTES);
    }
}

#[test]
fn a_failed_deliver_without_a_tail_keeps_its_line() {
    for (answer, row) in [
        (b"checks-failed\ndetails".as_slice(), b"deliver Update CI: failed: checks-failed".as_slice()),
        (b"stale\nsecond line", b"deliver Update CI: failed: stale"),
        (
            b"delivery-failed directory=1 reason=broken cut=0",
            b"deliver Update CI: failed: delivery-failed directory=1 reason=broken cut=0",
        ),
    ] {
        let tree = line(&[failed_deliver(answer)], &[], None, false, 0);
        assert!(fixtures::find(&tree, Role::Paragraph, row).is_some());
    }
}

#[test]
fn another_failed_tool_keeps_its_delivery_shaped_text() {
    let mut call = call(1, b"read_file", b"{}", Some(DELIVERY_FAILURE));
    call.failed = true;
    let tree = line(&[call], &[], None, false, 0);
    let row = br#"read_file: failed: delivery-failed directory=1 reason=broken cut=0 tail="Push failed""#;
    assert!(fixtures::find(&tree, Role::Paragraph, row).is_some());
}

#[test]
fn a_successful_deliver_keeps_its_answer_line() {
    let call = call(1, b"deliver", DELIVER_INPUT, Some(DELIVERY_FAILURE));
    let tree = line(&[call], &[], None, false, 0);
    let row = br#"deliver Update CI: delivery-failed directory=1 reason=broken cut=0 tail="Push failed""#;
    assert!(fixtures::find(&tree, Role::Paragraph, row).is_some());
}

#[test]
fn a_failed_deliver_names_the_host_reason_in_the_tui() {
    let line = tui_line(&[failed_deliver(DELIVERY_FAILURE)], None, false);
    assert_eq!(line.description.as_deref(), Some("failed: Push failed · 8 s".as_bytes()));
}

#[test]
fn a_whole_failed_deliver_keeps_the_raw_answer() {
    let call = failed_deliver(WORKFLOW_REFUSAL);
    let mut run = Run::with_capacity(CALLS);
    run.call(&call, Wall::EPOCH, None);
    let line = run.line(None, crate::shared::RunStatus::Ended, true, &fixtures::words()).unwrap();
    assert_eq!(line.calls.first().unwrap().result.as_deref(), Some(WORKFLOW_REFUSAL));
}

#[test]
fn a_call_under_way_with_none_ended_is_a_line() {
    let tree = line(&[], &[], Some(&current()), true, 0);
    assert_eq!(disclosure(&tree).name.as_deref(), Some(b"Checking template 2".as_slice()));
    assert!(fixtures::find(&tree, Role::Paragraph, b"settings template 2").is_some());
}

#[test]
fn a_table_tools_row_holds_no_results_body() {
    let tree = line(&[call(1, b"read", b"{}", Some(b"summary\nsecret body"))], &[], None, false, 0);
    assert!(fixtures::find(&tree, Role::Paragraph, b"read: summary").is_some());
    assert_eq!(disclosure(&tree).name.as_deref(), Some(b"Read 1 file".as_slice()));
    assert!(skein_lib::bytes::find(&fixtures::text(&tree), b"secret body").is_none());
}

#[test]
fn the_terminal_prints_the_name_description_and_rows() {
    let tree = line_with_words(
        &[call(1, b"read", b"{}", Some(b"first")), call(2, b"read", b"{}", Some(b"last"))],
        &[],
        None,
        false,
        29,
        &fixtures::words(),
    );
    let mut print = skein_ui_text::Print::new(&fixtures::tree_limits()).unwrap();
    skein_ui_text::render(&tree, b"temper", None, &mut print);
    assert!(skein_lib::bytes::find(print.text.as_slice(), "Read 2 files: 29 s".as_bytes()).is_some());
    assert!(skein_lib::bytes::find(print.text.as_slice(), b"`read`: first").is_some());
    assert!(skein_lib::bytes::find(print.text.as_slice(), b"`read`: last").is_some());
}

#[test]
fn rows_and_names_end_on_character_and_phrase_boundaries() {
    // The contract bounds a row at 160 bytes and a name at 256 (client/pages/README.md).
    let tool = [b'x'; 256];
    let tree = line(&[call(1, &tool, b"{}", Some(b"outcome"))], &[], None, false, 0);
    assert_eq!(disclosure(&tree).name.as_ref().unwrap().len(), 256);
    for node in tree.nodes() {
        if node.role == Role::Paragraph {
            assert_eq!(node.name.as_ref().unwrap().len(), 160);
        }
    }
    let tree = line(&[call(1, &tool, b"{}", None), call(2, b"another", b"{}", None)], &[], None, false, 0);
    assert_eq!(disclosure(&tree).name.as_deref(), Some("…".as_bytes()));
    let mut input = skein_lib::Writer::new(268);
    input.put(b"{\"topic\":\"").unwrap();
    input.put(&tool).unwrap();
    input.put(b"\"}").unwrap();
    let tree = line(&[call(1, b"read_docs", &input.finish(), None)], &[], None, false, 0);
    assert_eq!(disclosure(&tree).name.as_ref().unwrap().len(), 256);
    let mut name = skein_lib::Writer::new(258);
    name.put(&[b'x'; 252]).unwrap();
    name.put("ééé".as_bytes()).unwrap();
    let tree = line(&[call(1, &name.finish(), b"{}", None)], &[], None, false, 0);
    assert_eq!(disclosure(&tree).name.as_ref().unwrap().get(252..), Some("…".as_bytes()));
}

#[test]
fn settings_and_minutes_keep_their_counted_words() {
    let tree = line(&[call(1, b"settings", b"{}", None), call(2, b"settings", b"{}", None)], &[], None, false, 240);
    assert_eq!(disclosure(&tree).name.as_deref(), Some("Checked settings 2×".as_bytes()));
    assert_eq!(disclosure(&tree).description.as_deref(), Some(b"4 min".as_slice()));
}

fn live(tool: &[u8], input: &[u8]) -> c::CurrentCall {
    let mut call = current();
    call.tool = f::text(tool);
    call.input = f::text(input);
    call
}

#[test]
fn file_tools_count_what_they_touched() {
    for (tool, expected) in [
        ("read", "Read 3 files"),
        ("Read", "Read 3 files"),
        ("list", "Listed 3 folders"),
        ("Glob", "Listed 3 folders"),
        ("write", "Wrote 3 files"),
        ("Write", "Wrote 3 files"),
        ("edit", "Edited 3 files"),
        ("Edit", "Edited 3 files"),
        ("remove", "Removed 3 files"),
        ("search", "Searched the files 5×"),
        ("Grep", "Searched the files 5×"),
        ("shell", "Ran 5 commands"),
        ("Bash", "Ran 5 commands"),
    ] {
        let tree = line(
            &[
                call(1, tool.as_bytes(), br#"{"path":"same"}"#, None),
                call(2, tool.as_bytes(), br#"{"path":"same"}"#, None),
                call(3, tool.as_bytes(), br#"{"path":"same"}"#, None),
                call(4, tool.as_bytes(), b"{}", None),
                call(5, tool.as_bytes(), b"bad", None),
            ],
            &[],
            None,
            false,
            0,
        );
        assert_eq!(disclosure(&tree).name.as_deref(), Some(expected.as_bytes()), "{tool}");
    }
    let tree = line(&[call(1, b"read", b"{}", None), call(2, b"shell", b"{}", None)], &[], None, false, 0);
    assert_eq!(disclosure(&tree).name.as_deref(), Some(b"Read 1 file, ran 1 command".as_slice()));
}

#[test]
fn one_call_alone_says_its_argument() {
    for (tool, expected, counted) in [
        ("read", "Read arg", "Read 1 file"),
        ("Read", "Read arg", "Read 1 file"),
        ("list", "Listed arg", "Listed 1 folder"),
        ("Glob", "Listed arg", "Listed 1 folder"),
        ("write", "Wrote arg", "Wrote 1 file"),
        ("Write", "Wrote arg", "Wrote 1 file"),
        ("edit", "Edited arg", "Edited 1 file"),
        ("Edit", "Edited arg", "Edited 1 file"),
        ("remove", "Removed arg", "Removed 1 file"),
        ("search", "Searched for arg", "Searched the files"),
        ("Grep", "Searched for arg", "Searched the files"),
        ("shell", "Ran arg", "Ran 1 command"),
        ("Bash", "Ran arg", "Ran 1 command"),
    ] {
        for (input, name) in [(br#"{"text":"arg"}"#.as_slice(), expected), (b"bad", counted)] {
            assert_eq!(
                disclosure(&line(&[call(1, tool.as_bytes(), input, None)], &[], None, false, 0)).name.as_deref(),
                Some(name.as_bytes()),
                "{tool}"
            );
        }
    }
}

#[test]
fn a_call_under_way_says_its_present_form() {
    for (tool, expected) in [
        ("read", "reading arg"),
        ("Read", "reading arg"),
        ("list", "listing arg"),
        ("Glob", "listing arg"),
        ("write", "writing arg"),
        ("Write", "writing arg"),
        ("edit", "editing arg"),
        ("Edit", "editing arg"),
        ("remove", "removing arg"),
        ("search", "searching for arg"),
        ("Grep", "searching for arg"),
        ("shell", "running arg"),
        ("Bash", "running arg"),
    ] {
        let tree = line(&[], &[], Some(&live(tool.as_bytes(), br#"{"text":"arg"}"#)), true, 0);
        assert_eq!(disclosure(&tree).description.as_deref(), Some(expected.as_bytes()), "{tool}");
    }
    let tree = line(&[], &[], Some(&live(b"read", br#"{"path":"arg"}"#)), true, 0);
    assert_eq!(disclosure(&tree).name.as_deref(), Some(b"Reading arg".as_slice()));
}

#[test]
fn an_unreadable_call_under_way_is_its_name() {
    for tool in [
        "read_docs",
        "settings",
        "read",
        "Read",
        "list",
        "Glob",
        "write",
        "Write",
        "edit",
        "Edit",
        "remove",
        "search",
        "Grep",
        "shell",
        "Bash",
        "read_file",
    ] {
        let tree = line(&[], &[], Some(&live(tool.as_bytes(), b"bad")), true, 0);
        assert_eq!(disclosure(&tree).description.as_deref(), Some(tool.as_bytes()));
        assert_eq!(disclosure(&tree).name.as_deref(), Some(tool.as_bytes()));
    }
}

#[test]
fn a_cut_input_says_its_first_member() {
    let mut current = live(b"write", br#"{"path":"src/a.rs","content":"aaaa"#);
    current.cut = true;
    let tree = line(&[], &[], Some(&current), true, 0);
    assert_eq!(disclosure(&tree).description.as_deref(), Some(b"writing src/a.rs".as_slice()));
    assert!(fixtures::find(&tree, Role::Paragraph, b"write src/a.rs").is_some());
}

#[test]
fn a_command_is_its_first_line() {
    let input = br#"{"command":"cargo test\necho body"}"#;
    let tree = line(&[call(1, b"shell", input, None)], &[], Some(&live(b"shell", input)), true, 0);
    assert_eq!(disclosure(&tree).name.as_deref(), Some(b"Ran cargo test".as_slice()));
    assert_eq!(disclosure(&tree).description.as_deref(), Some(b"running cargo test".as_slice()));
    assert!(fixtures::find(&tree, Role::Paragraph, b"shell cargo test").is_some());
    assert!(skein_lib::bytes::find(&fixtures::text(&tree), b"echo body").is_none());
}

#[test]
fn the_terminal_writes_the_ellipsis() {
    let tree = line_with_words(
        &[call(1, b"read", b"{}", None), call(2, b"read", b"{}", None)],
        &[],
        Some(&live(b"read", br#"{"path":"src/main.rs"}"#)),
        true,
        0,
        &fixtures::words(),
    );
    let mut print = skein_ui_text::Print::new(&fixtures::tree_limits()).unwrap();
    skein_ui_text::render(&tree, b"temper", None, &mut print);
    assert!(skein_lib::bytes::find(print.text.as_slice(), "Read 2 files: reading src/main.rs…".as_bytes()).is_some());
}

#[test]
fn failed_settings_proposals_do_not_claim_a_change() {
    let input = br#"{"reason":"private reason","items":[]}"#;
    let refusal = b"owner approval cannot be proposed";
    let cases: &[(u64, &[bool], &str, &str)] = &[
        (8, &[true], "see ×8, failed to propose a change", "1 failed"),
        (2, &[true], "see ×2, failed to propose a change", "1 failed"),
        (0, &[true], "Failed to propose a change", "1 failed"),
        (0, &[true, true], "Failed to propose a change 2×", "2 failed"),
        (0, &[false, true], "Proposed a change, failed to propose a change", "1 failed"),
        (0, &[true, false], "Failed to propose a change, proposed a change", "1 failed"),
        (0, &[false, true, false, true], "Proposed a change 2×, failed to propose a change 2×", "2 failed"),
    ];
    for (reads, proposals, name, description) in cases {
        let mut calls = List::with_capacity(CALLS);
        for number in 0..*reads {
            calls.push(call(number, b"see", b"{}", Some(b"seen"))).unwrap();
        }
        for (index, failed) in proposals.iter().enumerate() {
            let number = reads.checked_add(u64::try_from(index).unwrap()).unwrap();
            let outcome = if *failed { Some(refusal.as_slice()) } else { None };
            let mut proposal = call(number, b"propose_settings", input, outcome);
            proposal.failed = *failed;
            calls.push(proposal).unwrap();
        }
        let tree = line(calls.as_slice(), &[], None, false, 0);
        assert_eq!(disclosure(&tree).name.as_deref(), Some(name.as_bytes()));
        assert_eq!(disclosure(&tree).description.as_deref(), Some(description.as_bytes()));
        assert!(disclosure(&tree).styles.as_slice().contains(&look::WORK_FAILED));
        let mut failed_row = false;
        for node in tree.nodes() {
            if node.role == Role::Paragraph
                && node.name.as_deref()
                    == Some(b"propose_settings: failed: owner approval cannot be proposed".as_slice())
            {
                assert!(node.styles.as_slice().contains(&look::WORK_FAILED));
                failed_row = true;
            }
        }
        assert!(failed_row);
        assert!(skein_lib::bytes::find(&fixtures::text(&tree), b"private reason").is_none());
    }
}

#[test]
fn proposing_settings_says_a_change_without_its_reason() {
    let input = br#"{"reason":"private reason","items":[]}"#;
    let one = call(1, b"propose_settings", input, None);
    let tree = line(core::slice::from_ref(&one), &[], None, false, 0);
    assert_eq!(disclosure(&tree).name.as_deref(), Some(b"Proposed a change".as_slice()));
    let tree = line(&[one.clone(), call(2, b"propose_settings", input, None)], &[], None, false, 0);
    assert_eq!(disclosure(&tree).name.as_deref(), Some("Proposed a change 2×".as_bytes()));
    let tree = line(&[call(2, b"settings", b"{}", None), one], &[], None, false, 0);
    assert_eq!(disclosure(&tree).name.as_deref(), Some(b"Checked settings, proposed a change".as_slice()));
    let tree = line(&[], &[], Some(&live(b"propose_settings", input)), true, 0);
    assert_eq!(disclosure(&tree).name.as_deref(), Some(b"Proposing a change".as_slice()));
    assert_eq!(disclosure(&tree).description.as_deref(), Some(b"proposing a change".as_slice()));
    assert!(skein_lib::bytes::find(&fixtures::text(&tree), b"private reason").is_none());
}

type SeeRow = (&'static [&'static [u8]], Option<&'static [u8]>, &'static [u8], Option<&'static [u8]>);

#[test]
fn see_says_its_addresses_first_word() {
    let rows: &[SeeRow] = &[
        (&[b"changes", b"change 1", b"change 2", b"change 3"], None, b"Listed changes, read 3 changes", None),
        (&[b"change 3"], None, b"Read change 3", None),
        (&[b"change 3", b"change 3"], None, b"Read 1 change", None),
        (&[b"changes", b"task 9", b"task 9 tree"], None, b"Listed changes, read 1 task", None),
        (&[b"changes", b"goals", b"goals"], None, "Listed changes, listed goals 2×".as_bytes(), None),
        (&[b"help hold"], None, b"Read the page hold", None),
        (&[b"help search landing"], None, b"Searched the docs for landing", None),
        (&[b"changes", b"more x1"], None, b"Listed changes", None),
        (&[b"more x1"], None, b"Read on", None),
        (&[b"frobnicate"], None, b"see", None),
        (&[b"changes"], Some(b"change 2"), b"Listed changes", Some("reading change 2…".as_bytes())),
        (&[b"tasks"], None, b"Listed tasks", None),
        (&[b"task 9"], None, b"Read task 9", None),
        (&[b"inbox"], None, b"Checked the inbox", None),
        (&[b"me"], None, b"Checked your role", None),
        (&[b"project"], None, b"Read the project", None),
        (&[b"settings charter 1"], None, b"Checked settings", None),
        (&[b"ways"], None, b"Read the ways", None),
        (&[b"revision 2", b"revisions"], None, b"Read the history, read the history", None),
        (&[b"proposal t9/1"], None, b"Read proposal t9/1", None),
        (&[b"proposal t9/1", b"proposal t9/1", b"proposal p1/1"], None, b"Read 2 proposals", None),
        (&[b"help"], None, b"Read the docs", None),
        (&[b"help hold", b"help hold", b"help search landing", b"help search landing"], None, b"Read 3 docs", None),
        (&[b"help search landing", b"help hold", b"help hold", b"help search landing"], None, b"Read 3 docs", None),
        (&[b"file acme/shop src/main.rs main", b"file acme/shop src/main.rs other"], None, b"Read 1 file", None),
        (&[b"file acme/shop src/main.rs"], None, b"Read src/main.rs", None),
        (&[b"", b"frobnicate"], None, "see ×2".as_bytes(), None),
        (&[], Some(b"change 2"), b"Reading change 2", Some("reading change 2…".as_bytes())),
    ];
    let mut failures = List::uncapped();
    for (addresses, current, expected, description) in rows {
        let mut calls = List::with_capacity(CALLS);
        for (at, address) in addresses.iter().enumerate() {
            let input = skein_lib::bytes::concat(&[br#"{"address":""#, address, br#""}"#]);
            calls.push(call(u64::try_from(at).unwrap().checked_add(1).unwrap(), b"see", &input, None)).unwrap();
        }
        let current = match current {
            Some(address) => Some(live(b"see", &skein_lib::bytes::concat(&[br#"{"address":""#, address, br#""}"#]))),
            None => None,
        };
        let tree = line_with_words(calls.as_slice(), &[], current.as_ref(), current.is_some(), 0, &fixtures::words());
        let node = disclosure(&tree);
        if node.name.as_deref() != Some(*expected) || node.description.as_deref() != *description {
            failures.push((addresses, expected, description, node.name.clone(), node.description.clone())).unwrap();
        }
    }
    assert_eq!(failures.as_slice(), &[], "every see row");
}

const EIGHT_SECONDS: Wall = Wall::from_nanos(skein_lib::Duration::from_secs(8).as_nanos());
const TASK_19177: &[u8] = br#"{"address":"task 19177 activity"}"#;
const GOALS: &[u8] = br#"{"address":"goals"}"#;

fn tui_line(calls: &[c::Call], current: Option<&c::CurrentCall>, running: bool) -> crate::shared::RunLine {
    let mut run = Run::with_capacity(CALLS);
    for call in calls {
        run.call(call, EIGHT_SECONDS, Some(Wall::EPOCH));
    }
    run.line(current, crate::shared::RunStatus::running(running), false, &fixtures::words()).unwrap()
}

#[test]
#[expect(clippy::disallowed_macros, reason = "test expectations join a fixed prefix to the table phrases")]
#[expect(clippy::too_many_lines, reason = "one table checks all the stock tool forms the same way")]
fn stock_tools_have_single_counted_and_present_forms() {
    const INPUT: &[u8] = br#"{"target":3,"task":3,"words":"kept on the opened row"}"#;
    const NEXT_INPUT: &[u8] = br#"{"target":3,"task":4,"words":"kept on the opened row"}"#;
    let doc = call(1, b"read_docs", br#"{"topic":"hold"}"#, None);
    // The second table in temper/docs/design/client/pages/chat/conversation.md, 1.
    for (tool, alone, one, two, present, present_two) in [
        ("finish", "Finished", "finished", "finished 2×", "Finishing", "finishing 2×"),
        ("wait", "Waited", "waited", "waited 2×", "Waiting", "waiting 2×"),
        ("save", "Saved the work", "saved the work", "saved the work 2×", "Saving the work", "saving the work 2×"),
        (
            "job",
            "Checked a command",
            "checked a command",
            "checked a command 2×",
            "Checking a command",
            "checking a command 2×",
        ),
        (
            "sub_agent",
            "Asked a sub-agent",
            "asked a sub-agent",
            "asked 2 sub-agents",
            "Asking a sub-agent",
            "asking 2 sub-agents",
        ),
        ("read_task", "Read task 3", "read a task", "read 2 tasks", "Reading task 3", "reading 2 tasks"),
        (
            "read_forge",
            "Read the repository",
            "read the repository",
            "read the repository 2×",
            "Reading the repository",
            "reading the repository 2×",
        ),
        ("read_issues", "Read issues", "read issues", "read issues 2×", "Reading issues", "reading issues 2×"),
        ("read_ci", "Checked CI", "checked CI", "checked CI 2×", "Checking CI", "checking CI 2×"),
        ("read_ways", "Read the ways", "read the ways", "read the ways 2×", "Reading the ways", "reading the ways 2×"),
        (
            "read_models",
            "Read the models",
            "read the models",
            "read the models 2×",
            "Reading the models",
            "reading the models 2×",
        ),
        ("message", "Sent a message", "sent a message", "sent 2 messages", "Sending a message", "sending 2 messages"),
        (
            "introduce",
            "Introduced two tasks",
            "introduced tasks",
            "introduced tasks 2×",
            "Introducing two tasks",
            "introducing two tasks 2×",
        ),
        (
            "mark_read",
            "Marked words read",
            "marked words read",
            "marked words read 2×",
            "Marking words read",
            "marking words read 2×",
        ),
        ("delegate", "Delegated", "delegated", "delegated 2×", "Delegating", "delegating 2×"),
        ("start", "Started work", "started work", "started work 2×", "Starting work", "starting work 2×"),
        ("goal", "Started a goal", "started a goal", "started 2 goals", "Starting a goal", "starting 2 goals"),
        (
            "change",
            "Started a change",
            "started a change",
            "started 2 changes",
            "Starting a change",
            "starting 2 changes",
        ),
        ("finding", "Kept findings", "kept findings", "kept findings 2×", "Keeping findings", "keeping findings 2×"),
        ("red", "Kept the reds", "kept the reds", "kept the reds 2×", "Keeping the reds", "keeping the reds 2×"),
        ("follow", "Kept follows", "kept follows", "kept follows 2×", "Keeping follows", "keeping follows 2×"),
        (
            "decided",
            "Asked who decides",
            "asked who decides",
            "asked who decides 2×",
            "Asking who decides",
            "asking who decides 2×",
        ),
        ("amend", "Amended a task", "amended a task", "amended 2 tasks", "Amending a task", "amending 2 tasks"),
        (
            "cancel",
            "Cancelled a task",
            "cancelled a task",
            "cancelled 2 tasks",
            "Cancelling a task",
            "cancelling 2 tasks",
        ),
        ("release", "Released a task", "released a task", "released 2 tasks", "Releasing a task", "releasing 2 tasks"),
        (
            "measure",
            "Asked for a check",
            "asked for a check",
            "asked for 2 checks",
            "Asking for a check",
            "asking for 2 checks",
        ),
        (
            "decide",
            "Decided a proposal",
            "decided a proposal",
            "decided 2 proposals",
            "Deciding a proposal",
            "deciding 2 proposals",
        ),
        (
            "decide_escalation",
            "Decided an escalation",
            "decided an escalation",
            "decided 2 escalations",
            "Deciding an escalation",
            "deciding 2 escalations",
        ),
        (
            "propose",
            "Made a proposal",
            "made a proposal",
            "made 2 proposals",
            "Making a proposal",
            "making 2 proposals",
        ),
        (
            "withdraw",
            "Withdrew a proposal",
            "withdrew a proposal",
            "withdrew 2 proposals",
            "Withdrawing a proposal",
            "withdrawing 2 proposals",
        ),
        ("subscribe", "Subscribed", "subscribed", "subscribed 2×", "Subscribing", "subscribing 2×"),
        ("unsubscribe", "Unsubscribed", "unsubscribed", "unsubscribed 2×", "Unsubscribing", "unsubscribing 2×"),
        (
            "subscribe_forge",
            "Subscribed to the repository",
            "subscribed to the repository",
            "subscribed to the repository 2×",
            "Subscribing to the repository",
            "subscribing to the repository 2×",
        ),
        ("note", "Wrote a note", "wrote a note", "wrote 2 notes", "Writing a note", "writing 2 notes"),
        ("recall", "Recalled a note", "recalled a note", "recalled 2 notes", "Recalling a note", "recalling 2 notes"),
        (
            "document",
            "Wrote the document",
            "wrote the document",
            "wrote the document 2×",
            "Writing the document",
            "writing the document 2×",
        ),
        ("remember", "Remembered", "remembered", "remembered 2×", "Remembering", "remembering 2×"),
        (
            "effect_forge",
            "Wrote to the repository",
            "wrote to the repository",
            "wrote to the repository 2×",
            "Writing to the repository",
            "writing to the repository 2×",
        ),
    ] {
        let ended = call(2, tool.as_bytes(), INPUT, None);
        let next = call(3, tool.as_bytes(), NEXT_INPUT, None);
        let current = live(tool.as_bytes(), INPUT);
        let next_current = live(tool.as_bytes(), NEXT_INPUT);
        for (calls, expected) in [
            (core::slice::from_ref(&ended), alone),
            (&[doc.clone(), ended.clone()], &format!("Read 1 doc, {one}")),
            (&[doc.clone(), ended.clone(), next], &format!("Read 1 doc, {two}")),
        ] {
            let tree = line(calls, &[], None, false, 0);
            assert_eq!(disclosure(&tree).name.as_deref(), Some(expected.as_bytes()), "{tool}");
        }
        let tree = line(&[], &[], Some(&current), true, 0);
        assert_eq!(disclosure(&tree).name.as_deref(), Some(present.as_bytes()), "{tool}");
        assert_eq!(tui_line(&[], Some(&current), true).name.as_ref(), present.as_bytes(), "{tool}");
        assert_eq!(
            tui_line(&[doc.clone(), ended], Some(&next_current), true).name.as_ref(),
            format!("Reading 1 doc, {present_two}").as_bytes(),
            "{tool}"
        );
    }
}

#[test]
fn read_task_groups_distinct_task_numbers_not_opened_arguments() {
    let first = call(1, b"read_task", br#"{"task":3,"from":1}"#, None);
    let second = call(2, b"read_task", br#"{"from":2,"task":3}"#, None);
    let third = call(3, b"read_task", br#"{"task":4}"#, None);
    let line = tui_line(&[first, second, third], None, false);
    assert_eq!(line.name.as_ref(), b"Read 2 tasks");
    assert_eq!(line.counts.len(), 1);
    assert_eq!((line.counts[0].from, line.counts[0].to), (5, 6));
}

#[test]
fn deliver_groups_drafts_and_offers_and_names_the_live_phase() {
    const OFFER: &[u8] = br#"{"fields":{"title":"Cache the keys","way":"goal"}}"#;
    const DRAFT: &[u8] = br#"{"fields":{"title":"Cache the keys"}}"#;
    let ended = [call(1, b"deliver", OFFER, None), call(2, b"deliver", DRAFT, None), call(3, b"deliver", OFFER, None)];
    let last_draft = live(b"deliver", DRAFT);
    let line = tui_line(&ended, Some(&last_draft), true);
    assert_eq!(line.name.as_ref(), "Making 2 offers, delivering the draft 2×".as_bytes());

    let all = [ended[0].clone(), ended[1].clone(), ended[2].clone(), call(4, b"deliver", DRAFT, None)];
    let line = tui_line(&all, None, false);
    assert_eq!(line.name.as_ref(), "Made 2 offers, delivered the draft 2×".as_bytes());
    for (input, present, past) in
        [(OFFER, "Making an offer", "Made an offer"), (DRAFT, "Delivering the draft", "Delivered the draft")]
    {
        let current = live(b"deliver", input);
        assert_eq!(tui_line(&[], Some(&current), true).name.as_ref(), present.as_bytes());
        assert_eq!(tui_line(&[call(1, b"deliver", input, None)], None, false).name.as_ref(), past.as_bytes());
    }

    let mut run = Run::with_capacity(CALLS);
    run.call(&ended[0], EIGHT_SECONDS, Some(Wall::EPOCH));
    let current = live(b"deliver", OFFER);
    let line = run.line(Some(&current), crate::shared::RunStatus::Writing, false, &fixtures::words()).unwrap();
    assert_eq!(line.name.as_ref(), b"Making an offer, delivering");
    assert_eq!(line.call.as_deref(), Some(b"writing it".as_slice()));
}

#[test]
fn a_whole_run_keeps_the_opened_rows_and_their_results() {
    use crate::shared::RunCall;
    let long = [b'x'; 200];
    let long_input = skein_lib::bytes::concat(&[br#"{"path":""#, &long, br#""}"#]);
    let mut calls = [
        call(1, b"see", TASK_19177, Some(b"outcome")),
        call(2, b"read_docs", br#"{"topic":"chat","from":12}"#, Some(b"fallback\nsee: literal\n\n")),
        call(3, b"read", &long_input, None),
        call(4, &long, br#"{"path":"no room"}"#, None),
    ];
    calls[1].failed = true;
    let summary = f::text(b"first\nsee: a line to keep\n\nsecond\n\nsee: task 19177 tree\n\n");
    let current = live(b"read", br#"{"path":"unfinished"#);
    let words = fixtures::words();
    let mut run = Run::with_capacity(CALLS);
    for whole in [false, true] {
        for call in &calls {
            run.call(call, EIGHT_SECONDS, Some(Wall::EPOCH));
        }
        run.result(1, &summary);
        let line = run.line(Some(&current), crate::shared::RunStatus::Running, whole, &words).unwrap();
        assert!(run.is_empty());
        if whole {
            let expected = [
                RunCall {
                    tool: b"see".as_slice().into(),
                    argument: b"task 19177 activity".as_slice().into(),
                    result: Some(b"first\nsee: a line to keep\n\nsecond".as_slice().into()),
                    failed: false,
                    under_way: false,
                },
                RunCall {
                    tool: b"read_docs".as_slice().into(),
                    argument: b"chat, from 12".as_slice().into(),
                    result: Some(b"fallback\nsee: literal".as_slice().into()),
                    failed: true,
                    under_way: false,
                },
                RunCall {
                    tool: b"read".as_slice().into(),
                    argument: skein_lib::bytes::concat(&[&[b'x'; 152], "…".as_bytes()]),
                    result: None,
                    failed: false,
                    under_way: false,
                },
                RunCall {
                    tool: skein_lib::bytes::concat(&[&[b'x'; 157], "…".as_bytes()]),
                    argument: Box::default(),
                    result: None,
                    failed: false,
                    under_way: false,
                },
                RunCall {
                    tool: b"read".as_slice().into(),
                    argument: Box::default(),
                    result: None,
                    failed: false,
                    under_way: true,
                },
            ];
            assert_eq!(line.calls.as_ref(), &expected);
        } else {
            assert!(line.calls.is_empty());
        }
    }
}

#[test]
fn a_live_run_counts_the_current_call_by_argument() {
    use crate::shared::RunCount;
    let calls = [
        call(1, b"see", GOALS, None),
        call(2, b"see", br#"{"address":"task 19175"}"#, None),
        call(3, b"see", br#"{"address":"task 19176"}"#, None),
    ];
    for (input, name, argument) in [
        (TASK_19177, b"Listing goals, reading 3 tasks".as_slice(), b"task 19177 activity".as_slice()),
        (br#"{"address":"task 19175"}"#, b"Listing goals, reading 2 tasks", b"task 19175"),
    ] {
        let mut current = live(b"see", input);
        current.began = Some(EIGHT_SECONDS);
        assert_eq!(
            tui_line(&calls, Some(&current), true),
            crate::shared::RunLine {
                name: name.into(),
                // The digit after "Listing goals, reading ".
                counts: Box::new([RunCount { from: 23, to: 24 }]),
                description: None,
                failed: 0,
                running: true,
                call: Some(argument.into()),
                began: Some(EIGHT_SECONDS),
                calls: Box::default(),
            }
        );
    }
}

#[test]
fn a_single_call_does_not_style_its_argument_as_a_count() {
    let call = call(1, b"see", TASK_19177, None);
    for (calls, current, running, name) in [
        ([].as_slice(), Some(live(b"see", TASK_19177)), true, b"Reading task 19177".as_slice()),
        ([call].as_slice(), None, false, b"Read task 19177"),
    ] {
        let line = tui_line(calls, current.as_ref(), running);
        assert_eq!((line.name.as_ref(), line.counts.as_ref()), (name, [].as_slice()));
    }
}

#[test]
fn an_unreadable_current_call_counts_without_an_argument() {
    let mut current = live(b"read", br#"{"path":"unfinished"#);
    current.began = Some(EIGHT_SECONDS);
    current.cut = true;
    let line = tui_line(&[call(1, b"see", GOALS, None)], Some(&current), true);
    assert_eq!(
        (line.name.as_ref(), line.call, line.began),
        (b"Listing goals, reading 1 file".as_slice(), None, Some(EIGHT_SECONDS),)
    );
}

#[test]
fn live_tool_phrases_use_present_forms_and_counts() {
    type ToolRow = (&'static [u8], &'static [u8], &'static [u8], bool, &'static str);
    const EMPTY: &[u8] = b"{}";
    const FIRST: &[u8] = br#"{"path":"src/one"}"#;
    const SECOND: &[u8] = br#"{"path":"src/two"}"#;
    let rows: &[ToolRow] = &[
        (b"read_docs", br#"{"topic":"one"}"#, br#"{"search":"two"}"#, false, "Reading 2 docs"),
        (b"settings", EMPTY, EMPTY, false, "Checking settings 2×"),
        (b"propose_settings", EMPTY, EMPTY, true, "Proposing a change 2×"),
        (b"read", FIRST, SECOND, false, "Reading 2 files"),
        (b"Read", FIRST, SECOND, false, "Reading 2 files"),
        (b"list", FIRST, SECOND, false, "Listing 2 folders"),
        (b"Glob", FIRST, SECOND, false, "Listing 2 folders"),
        (b"write", FIRST, SECOND, false, "Writing 2 files"),
        (b"edit", FIRST, SECOND, false, "Editing 2 files"),
        (b"remove", FIRST, SECOND, false, "Removing 2 files"),
        (b"search", FIRST, FIRST, false, "Searching the files 2×"),
        (b"Grep", FIRST, FIRST, false, "Searching the files 2×"),
        (b"shell", FIRST, FIRST, false, "Running 2 commands"),
        (b"Bash", FIRST, FIRST, false, "Running 2 commands"),
        (b"read_file", FIRST, FIRST, false, "read_file ×2"),
    ];
    let mut mismatches = List::uncapped();
    for (tool, first, second, failed, name) in rows {
        let mut committed = call(1, tool, first, None);
        committed.failed = *failed;
        let line = tui_line(&[committed], Some(&live(tool, second)), true);
        if line.name.as_ref() != name.as_bytes() {
            mismatches.push((name, line.name)).unwrap();
        }
    }
    assert!(mismatches.is_empty(), "live tool phrases: {mismatches:?}");
}

#[test]
fn live_see_phrases_group_by_the_first_address_word() {
    type AddressRow = (&'static [u8], &'static [u8], &'static str);
    let rows: &[AddressRow] = &[
        (b"changes", b"changes", "Listing changes 2×"),
        (b"change 1", b"change 2", "Reading 2 changes"),
        (b"tasks", b"tasks", "Listing tasks 2×"),
        (b"task 1", b"task 2", "Reading 2 tasks"),
        (b"goals", b"goals", "Listing goals 2×"),
        (b"inbox", b"inbox", "Checking the inbox 2×"),
        (b"me", b"me", "Checking your role 2×"),
        (b"project", b"project", "Reading the project 2×"),
        (b"settings", b"settings", "Checking settings 2×"),
        (b"ways", b"ways", "Reading the ways 2×"),
        (b"revisions", b"revision 1", "Reading the history, reading the history"),
        (b"proposal t1/1", b"proposal t2/1", "Reading 2 proposals"),
        (b"help index", b"help search landing", "Reading 2 docs"),
        (b"file acme/shop src/one", b"file acme/shop src/two", "Reading 2 files"),
        (b"more x1", b"more x2", "Reading on 2×"),
        (b"more x1", b"goals", "Listing goals"),
        (b"not_an_address", b"not_an_address", "see ×2"),
    ];
    let mut mismatches = List::uncapped();
    for (first, next, name) in rows {
        let first = skein_lib::bytes::concat(&[br#"{"address":""#, first, br#""}"#]);
        let next = skein_lib::bytes::concat(&[br#"{"address":""#, next, br#""}"#]);
        let line = tui_line(&[call(1, b"see", &first, None)], Some(&live(b"see", &next)), true);
        if line.name.as_ref() != name.as_bytes() {
            mismatches.push((name, line.name)).unwrap();
        }
    }
    assert!(mismatches.is_empty(), "live see phrases: {mismatches:?}");
}

#[test]
fn ended_names_mark_only_their_count_digits() {
    use crate::shared::RunCount;
    let mut goals = List::with_capacity(CALLS);
    goals.push(call(1, b"see", GOALS, None)).unwrap();
    for task in 1_u64..=6 {
        let task_digits = skein_lib::Decimal::of(task);
        let input = skein_lib::bytes::concat(&[br#"{"address":"task "#, task_digits.as_bytes(), br#""}"#]);
        goals.push(call(task + 1, b"see", &input, None)).unwrap();
    }
    let settings =
        [call(1, b"settings", b"{}", None), call(2, b"settings", b"{}", None), call(3, b"settings", b"{}", None)];
    let unknown = [call(1, b"read_file", b"{}", None), call(2, b"read_file", b"{}", None)];
    let with_digit = [call(1, b"file2", b"{}", None), call(2, b"file2", b"{}", None)];
    for (calls, name, count) in [
        // Digit ranges in the literal names (× occupies two bytes).
        (goals.as_slice(), "Listed goals, read 6 tasks", RunCount { from: 19, to: 20 }),
        (settings.as_slice(), "Checked settings 3×", RunCount { from: 17, to: 18 }),
        (unknown.as_slice(), "read_file ×2", RunCount { from: 12, to: 13 }),
        (with_digit.as_slice(), "file2 ×2", RunCount { from: 8, to: 9 }),
    ] {
        let line = tui_line(calls, None, false);
        assert_eq!(
            (line.name.as_ref(), line.description.as_deref(), line.counts.as_ref()),
            (name.as_bytes(), Some(b"8 s".as_slice()), [count].as_slice()),
        );
    }
}

#[test]
fn an_ended_run_names_the_first_failure_with_time() {
    let mut first = call(1, b"read", b"{}", Some(b"unavailable\nbody"));
    first.failed = true;
    let mut second = call(2, b"read", b"{}", Some(b"denied"));
    second.failed = true;
    let line = tui_line(&[first, second], None, false);
    assert_eq!((line.description.as_deref(), line.failed), (Some("failed: unavailable · 8 s".as_bytes()), 2));
}
