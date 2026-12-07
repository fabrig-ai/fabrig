//! Next steps in the server's parts; the same fixtures test the shell's words in the neighbouring modules.
#[expect(
    clippy::arithmetic_side_effects,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "test-only scanner and template substitution over rendered fixtures"
)]
mod parse_back;
pub(in crate::tests) use parse_back::{assert_printed_calls, assert_printed_reads};

use crate::jig::{
    call::{Value, Values},
    render::{Parts as _, ShellCall},
    table::{Keyed, Reach},
};
use crate::root::{CallStyle, MCP_PARTS, SHELL_PARTS};
use crate::table::TOOLS;
use crate::tests::fixtures as f;
use jig_client::contract as c;

const ONE_CALL: usize = 1;

#[test]
fn a_cut_task_page_prints_the_same_mcp_read_in_both_forms() {
    for (json, expected) in [
        (false, br#"none on this page; read on with: read {"tool":"task list","arguments":{"project":"shop","tracked":true,"ended":true,"after":"1122"}}"#.as_slice()),
        (true, br#""read_on":"read {\"tool\":\"task list\",\"arguments\":{\"project\":\"shop\",\"tracked\":true,\"ended\":true,\"after\":\"1122\"}}""#.as_slice()),
    ] {
        let argv = f::extended(super::lists::TRACKED_ENDED, if json { &["--json"] } else { &[] });
        let (mut root, call) = f::read_call_with_style(argv.as_slice(), CallStyle::Mcp);
        root.serve(call, f::empty_ended_page(true));
        let answer = root.answer(call).expect("cut task page answered");
        assert_eq!(answer.status, 0);
        assert!(f::has(&answer, expected), "{answer:?}");
        assert_printed_calls(&answer.stdout, ONE_CALL);
    }
}

#[test]
fn a_limited_task_activity_offers_an_unlimited_mcp_read() {
    const JSON_READS: usize = 3; // Activity read-on, plus the task's specification and instructions in text_reads.
    for (json, expected, reads) in [
        (false, br#"read with: read {"tool":"task activity","arguments":{"task":41}}"#.as_slice(), ONE_CALL),
        (true, br#""read_on":"read {\"tool\":\"task activity\",\"arguments\":{\"task\":41}}""#.as_slice(), JSON_READS),
    ] {
        let argv = f::extended(f::LIMITED_TASK_CALL, if json { &["--json"] } else { &[] });
        let (mut root, call) = f::read_call_with_style(argv.as_slice(), CallStyle::Mcp);
        root.serve(call, f::task_result(f::goal(f::TASK, f::waiting_on_me())));
        root.serve(call, f::activity_words());
        let answer = root.answer(call).expect("task and activity answered");
        assert!(f::has(&answer, expected), "{answer:?}");
        if json {
            let record: serde_json::Value = serde_json::from_slice(&answer.stdout).expect("task activity record");
            assert_eq!(
                record["task"]["text_reads"]["specification"],
                r#"read {"tool":"task text","arguments":{"task":41,"field":"specification","from":0}}"#
            );
            assert_eq!(
                record["task"]["text_reads"]["instructions"],
                r#"read {"tool":"task text","arguments":{"task":41,"field":"instructions","from":0}}"#
            );
        }
        assert_printed_reads(&answer.stdout, reads);
    }
}

#[test]
fn a_refusal_offers_a_words_only_message_as_an_act() {
    for (json, expected) in [
        (false, br#"propose instead: act {"tool":"task message","arguments":{"task":41,"text":"Use port 8080","key":"KEY"}}"#.as_slice()),
        (true, br#""propose_instead":"act {\"tool\":\"task message\",\"arguments\":{\"task\":41,\"text\":\"Use port 8080\",\"key\":\"KEY\"}}""#.as_slice()),
    ] {
        let mut root = f::choice_root_with_style(f::chat_me(f::CHAT_BUDGET), CallStyle::Mcp);
        let message = f::call(f::MESSAGE_CALL);
        let doc = f::act_document(&message);
        let call = root.submit_prepared(message, json, None);
        root.serve(call, doc);
        root.answered(call, c::Answer::Refused {
            refusal: c::Refusal::Authority { lacking: c::Lacking::Approver, proposable: Some(true) },
            at: None,
        });
        let answer = root.answer(call).expect("refusal answered");
        assert_eq!(answer.status, 2);
        assert!(
            skein_lib::bytes::find(&answer.stderr, expected).is_some(),
            "{}",
            str::from_utf8(&answer.stderr).expect("UTF-8 refusal")
        );
        assert_printed_calls(&answer.stderr, ONE_CALL);
    }
}

#[test]
fn every_help_form_example_prints_with_its_declared_reach() {
    // The shared examples fill every callable form without combining incompatible optional arguments.
    for words in f::EVERY_TOOL {
        let call = f::call(words);
        let row = TOOLS.get(usize::from(call.tool)).expect("help example's row");
        let prefix: &[u8] = match row.reach {
            Reach::Read if row.name == b"help" => b"help ",
            Reach::Read => b"read ",
            Reach::Act => b"act ",
            Reach::Shell { .. } => b"the shell's alone: temper ctl DIR ",
            Reach::Retired => panic!("retired tool has a callable example"),
        };
        let shell = match row.keyed {
            Keyed::Never => ShellCall::Text,
            Keyed::Optional | Keyed::Required => ShellCall::KeyPlaceholder,
        };
        let printed = MCP_PARTS.print_call(&call, b"temper ctl DIR ", shell);
        assert!(printed.starts_with(prefix), "{words:?}: {}", str::from_utf8(&printed).expect("UTF-8 call"));
        assert_printed_calls(&printed, ONE_CALL);
    }
}

#[test]
fn a_shell_row_names_the_shell_and_keeps_its_quoting() {
    let link = f::call(&["link", "--out", "this party's link"]);
    let printed = MCP_PARTS.print_call(&link, b"", ShellCall::Text);
    assert_eq!(printed.as_ref(), b"the shell's alone: temper ctl DIR link --out 'this party'\\''s link'");
    assert_printed_calls(&printed, ONE_CALL);
}

#[test]
fn call_placeholders_stay_words_including_for_number_arguments() {
    for (argv, slots, expected) in [
        (
            &["proposal", "decide", "t1/1", "reject", "why"][..],
            &[(0, b"t<N>/K".as_slice()), (2, b"TEXT")][..],
            br#"act {"tool":"proposal decide","arguments":{"proposal":"t<N>/K","outcome":"reject","reason":"TEXT","key":"KEY"}}"#.as_slice(),
        ),
        (
            &["task", "stop", "41", "because"][..],
            &[(0, b"TASK".as_slice())][..],
            br#"act {"tool":"task stop","arguments":{"task":"TASK","reason":"because","key":"KEY"}}"#.as_slice(),
        ),
        (
            f::MODEL_AMEND,
            &[(1, b"REV".as_slice()), (12, b"TEXT")][..],
            br#"act {"tool":"task amend","arguments":{"task":41,"rev":"REV","model":"chosen-model","effort":"high","reason":"TEXT","key":"KEY"}}"#.as_slice(),
        ),
    ] {
        let mut call = f::call(argv);
        for (index, word) in slots {
            *call.values.get_mut(*index).expect("template slot") = Some(Values::One(Value::Placeholder(word)));
        }
        let printed = MCP_PARTS.print_call(&call, b"temper ctl DIR ", ShellCall::Text);
        assert_eq!(printed.as_ref(), expected);
        assert_printed_calls(&printed, ONE_CALL);
    }
}

#[test]
fn shell_templates_keep_placeholder_punctuation_verbatim() {
    let mut call = f::call(&["proposal", "decide", "t1/1", "accept"]);
    *call.values.first_mut().expect("proposal") = Some(Values::One(Value::Placeholder(b"t<N>/K")));
    let printed = SHELL_PARTS.print_call(&call, b"temper ctl ", ShellCall::KeyPlaceholder);
    assert_eq!(printed.as_ref(), b"temper ctl proposal decide t<N>/K accept --key KEY");
}

#[test]
fn help_uses_the_mcp_help_tool_without_a_call_envelope() {
    let call = f::call(&["help", "task", "list"]);
    let printed = MCP_PARTS.print_call(&call, b"temper ctl ", ShellCall::Text);
    assert_eq!(printed.as_ref(), br#"help {"tool":"task list"}"#);
    assert_printed_calls(&printed, ONE_CALL);
}
