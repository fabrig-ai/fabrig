use crate::jig::{
    argv::Usage,
    call::Source,
    json,
    table::{Keyed, Reach, Tool, required},
};
use crate::mcp::{self, Admission, Answer, Asking, Class, Help, Refused, Route};
use crate::table::TOOLS;
use crate::{limits, table};
use alloc::collections::BTreeSet;
use serde_json::{Value, json};
use skein_lib::{
    List, Time, Writer,
    bytes::{concat, find},
};

#[test]
fn each_rows_reach_agrees_with_its_arguments_and_key() {
    const SHELL: &[&[u8]] = &[
        b"sign-in",
        b"sign-out",
        b"link",
        b"mcp",
        b"charter copy",
        b"way copy",
        b"task file",
        b"account export",
        b"account import",
        b"account add-key",
        b"account replace-key",
        b"forge replace",
        b"push add",
        b"account connect",
        b"forge connect",
        b"forge install",
        b"forge link-client",
        b"forge link",
        b"party make",
        b"party reissue",
        b"chat attend",
        b"worker pause",
        b"worker drain",
        b"worker resume",
    ];
    for (name, reach) in [
        (b"task message".as_slice(), Reach::Act),
        (b"task amend", Reach::Act),
        (b"settings apply", Reach::Act),
        (b"settings propose", Reach::Act),
        (b"finding file", Reach::Act),
        (b"settings upgrade", Reach::Read),
        (b"role start", Reach::Retired),
    ] {
        let mut found = false;
        for row in TOOLS {
            if row.name == name {
                assert_eq!(row.reach, reach, "{name:?}");
                found = true;
            }
        }
        assert!(found, "missing inline row {name:?}");
    }
    for name in SHELL {
        let mut found = false;
        for row in TOOLS {
            if row.name == *name {
                assert_shell(row);
                found = true;
            }
        }
        assert!(found, "missing shell row {name:?}");
    }
    for row in TOOLS {
        if row.name == b"help" || row.name == b"pending" {
            assert_eq!(row.reach, Reach::Read);
        }
        if requires_a_path(row) {
            assert_shell(row);
        }
        match row.keyed {
            Keyed::Never => assert_ne!(row.reach, Reach::Act, "{row:?}"),
            Keyed::Optional | Keyed::Required => {
                assert!(row.reach == Reach::Act || row.reach == (Reach::Shell { lock: true }), "{row:?}");
            }
        }
    }
}

fn requires_a_path(row: &Tool) -> bool {
    for form in row.forms {
        let mut required_path = false;
        for arg in *form {
            required_path |= arg.kind.is_path() && required(arg);
        }
        if !required_path {
            return false;
        }
    }
    true
}

fn assert_shell(row: &Tool) {
    let Reach::Shell { .. } = row.reach else { panic!("expected a shell row: {row:?}") };
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test splits instruction examples into lines")]
fn advertises_three_closed_schemas_with_names_partitioned_by_reach() {
    let tools = mcp::tools();
    let mut list = List::with_capacity(3);
    let mut names: [BTreeSet<Box<[u8]>>; 2] = [BTreeSet::new(), BTreeSet::new()];
    for (index, (tool, (name, read_only, destructive))) in
        tools.iter().zip([(b"help".as_slice(), true, false), (b"read", true, false), (b"act", false, true)]).enumerate()
    {
        assert_eq!(tool.name, name);
        assert_eq!((tool.read_only, tool.destructive), (read_only, destructive));
        assert_ne!(tool.title, b"");
        assert!(tool.description.len() <= 512);
        let schema: Value = serde_json::from_slice(&tool.input_schema).expect("JSON Schema");
        assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], false);
        let object = schema.as_object().expect("schema is an object");
        for keyword in ["oneOf", "allOf", "anyOf"] {
            assert!(!object.contains_key(keyword), "top-level {keyword}");
        }
        if index != 0 {
            let required = schema["required"].as_array().expect("required fields");
            assert_eq!(required, &["tool", "arguments"]);
            assert_eq!(schema["properties"]["arguments"]["type"], "object");
            assert_eq!(schema["properties"]["json"]["type"], "boolean");
            let set = names.get_mut(index.checked_sub(1).expect("read or act")).expect("name set");
            for name in schema["properties"]["tool"]["enum"].as_array().expect("named choices") {
                assert!(set.insert(name.as_str().expect("string name").as_bytes().into()), "duplicate {name}");
            }
        }
        list.push(json!({
            "name": str::from_utf8(tool.name).expect("tool name"),
            "title": str::from_utf8(tool.title).expect("tool title"),
            "description": str::from_utf8(tool.description).expect("tool description"),
            "inputSchema": schema,
            "annotations": {"readOnlyHint": read_only, "destructiveHint": destructive},
        }))
        .expect("three tool records");
    }
    let [reads, acts] = names;
    let mut expected_reads = BTreeSet::new();
    let mut expected_acts = BTreeSet::new();
    for row in TOOLS {
        if row.name == b"help" {
            continue;
        }
        match row.reach {
            Reach::Read => expected_reads.insert(row.name.into()),
            Reach::Act => expected_acts.insert(row.name.into()),
            Reach::Shell { .. } | Reach::Retired => false,
        };
    }
    assert_eq!(reads, expected_reads);
    assert_eq!(acts, expected_acts);
    let encoded = serde_json::to_vec(&json!({"tools": list.as_slice()})).expect("list bytes");
    assert!(encoded.len() <= 16 * 1024);
    for phrase in [
        b"arguments.key".as_slice(),
        b"cancelled or timed-out act may have been done",
        b"call again with the same key to learn its answer",
        b"Approval also covers the kept requests this call sends again",
    ] {
        assert!(find(tools[2].description, phrase).is_some());
    }
    assert!(mcp::INSTRUCTIONS.len() <= 1024);
    let prefixes = [b"help ".as_slice(), b"read ", b"act "];
    for prefix in prefixes {
        let mut examples = 0_u32;
        for line in mcp::INSTRUCTIONS.split(|byte| *byte == b'\n') {
            if let Some(args) = line.strip_prefix(prefix) {
                match mcp::route(prefix.trim_ascii_end(), args) {
                    Route::Help(_) | Route::Call { .. } => {}
                    Route::Refused(why) => panic!("instruction example refused: {why:?}"),
                }
                examples += 1;
            }
        }
        assert_eq!(examples, 1, "one example per tool");
    }
}

const ME: &[u8] = br#"{"tool":"me","arguments":{}}"#;
const STOP: &[u8] = br#"{"tool":"task stop","arguments":{"task":12,"reason":"hi","key":"stop-12"}}"#;
const MESSAGE: &[u8] = br#"{"tool":"task message","arguments":{"task":12,"text":"hi","key":"message-12"}}"#;

const KEY_RULE: &[u8] = b"an act over MCP names arguments.key: a name for this request, the same on every retry of it";

#[test]
fn routes_read_and_act_as_one_ctl_call_without_the_json_flag() {
    assert_eq!(mcp::route(b"read", ME), Route::Call { call: ME.into(), json: false, asked: Asking::Read });
    let input = br#"{"json":true,"arguments":{"task":12,"reason":"h\u0069","key":"stop-12"},"tool":"task stop"}"#;
    assert_eq!(mcp::route(b"act", input), Route::Call { call: STOP.into(), json: true, asked: Asking::Act });
    assert_eq!(mcp::route(b"act", STOP), Route::Call { call: STOP.into(), json: false, asked: Asking::Act });
    for bad in [
        b"[]".as_slice(),
        br#"{"arguments":{}}"#,
        br#"{"tool":"me"}"#,
        br#"{"tool":false,"arguments":{}}"#,
        br#"{"tool":"me","arguments":[]}"#,
        br#"{"tool":"me","arguments":{},"json":1}"#,
        br#"{"tool":"me","arguments":{},"json":true,"extra":false}"#,
        br#"{"tool":"me","arguments":{},"json":true,"json":false}"#,
    ] {
        let why = refusal(mcp::route(b"read", bad));
        assert_eq!(
            why.as_ref(),
            b"read and act take tool (a string), arguments (an object), and optional json (a boolean); nothing else"
        );
    }
}

#[test]
fn wrong_tool_and_missing_key_have_their_own_refusals() {
    let unsigned = br#"{"tool":"task stop","arguments":{"task":12,"reason":"hi"}}"#;
    for (asked, args, line) in [
        (b"act".as_slice(), unsigned.as_slice(), KEY_RULE),
        (b"act", br#"{"tool":"task stop","arguments":{"key":12}}"#, KEY_RULE),
        (b"read", unsigned, b"task stop is an act: call act, with a key"),
        (b"read", MESSAGE, b"task message is an act: call act, with a key"),
        (b"act", ME, b"me is a read: call read"),
        (b"act", br#"{"tool":"sign-in","arguments":{}}"#, b"sign-in is the shell's alone: temper ctl DIR sign-in ..."),
        (b"read", br#"{"tool":"sign-in","arguments":{}}"#, b"sign-in is the shell's alone: temper ctl DIR sign-in ..."),
    ] {
        assert_eq!(refusal(mcp::route(asked, args)).as_ref(), line);
    }
    let unknown = br#"{"tool":"made-up","arguments":{}}"#;
    let why = json::call(TOOLS, unknown, Source::Stdin, &limits::tools()).expect_err("unknown ctl name");
    assert_eq!(why, Usage::Tool);
    let mut measure = Writer::measure(240);
    table::refusal(why, &[], &mut measure).expect("bounded ctl refusal");
    let mut write = Writer::new(measure.written());
    table::refusal(why, &[], &mut write).expect("ctl refusal");
    let expected = concat(&[b"temper ctl: ", &write.finish(), b"\n"]);
    assert_eq!(refusal(mcp::route(b"read", unknown)), expected);
    assert_eq!(refusal(mcp::route(b"read", br#"{"tool":"status","arguments":{}}"#)), expected);
}

#[test]
fn a_path_or_stdin_argument_names_the_shell_instead() {
    for (input, expected) in [
        (
            br#"{"tool":"task message","arguments":{"task":12,"text":"hi","file":["/handed/log"],"key":"message-12"}}"#
                .as_slice(),
            b"task message's file is a path: the shell's alone, temper ctl DIR task message ...".as_slice(),
        ),
        (
            br#"{"tool":"task message","arguments":{"task":12,"text":"-","key":"message-12"}}"#,
            b"task message's text is standard input: the shell's alone, temper ctl DIR task message ...",
        ),
        (
            br#"{"tool":"task amend","arguments":{"task":12,"rev":7,"spec":"-","reason":"hi","key":"amend"}}"#,
            b"task amend's spec is standard input: the shell's alone, temper ctl DIR task amend ...",
        ),
        (
            br#"{"tool":"settings apply","arguments":{"items":["{\"items\":[]}","\u002d"],"against":7,"key":"apply"}}"#,
            b"settings apply's items is standard input: the shell's alone, temper ctl DIR settings apply ...",
        ),
    ] {
        assert_eq!(refusal(mcp::route(b"act", input)).as_ref(), expected);
    }
}

#[test]
fn decoded_rows_are_checked_again_and_waits_count_separately() {
    let read = json::call(TOOLS, ME, Source::Stdin, &limits::tools()).expect("me");
    assert_eq!(mcp::check_reach(Asking::Read, &read), Ok(Class::Read));
    assert_eq!(
        mcp::check_reach(Asking::Act, &read),
        Err(Answer::refused(b"me is a read: call read".as_slice().into()))
    );
    let act = json::call(TOOLS, STOP, Source::Stdin, &limits::tools()).expect("task stop");
    assert_eq!(mcp::check_reach(Asking::Act, &act), Ok(Class::Act));
    assert_eq!(
        mcp::check_reach(Asking::Read, &act),
        Err(Answer::refused(b"task stop is an act: call act, with a key".as_slice().into()))
    );
    let shell = br#"{"tool":"sign-in","arguments":{"file":"link"}}"#;
    let shell = json::call(TOOLS, shell, Source::Stdin, &limits::tools()).expect("sign-in is valid ctl JSON");
    assert_eq!(
        mcp::check_reach(Asking::Act, &shell),
        Err(Answer::refused(b"sign-in is the shell's alone: temper ctl DIR sign-in ...".as_slice().into()))
    );
    let waiting = br#"{"tool":"task show","arguments":{"task":12,"until":"changed"}}"#;
    let wait = json::call(TOOLS, waiting, Source::Stdin, &limits::tools()).expect("task show wait");
    assert_eq!(mcp::check_reach(Asking::Read, &wait), Ok(Class::Wait));
}

fn refusal(route: Route) -> Box<[u8]> {
    let Route::Refused(answer) = route else { panic!("expected refusal, got {route:?}") };
    assert!(answer.is_error);
    assert!(answer.structured.is_none());
    answer.text
}

#[test]
fn help_accepts_one_selector_and_only_pages_take_an_offset() {
    assert_eq!(mcp::route(b"help", b"{}"), Route::Help(Help::Overview));
    assert_eq!(
        mcp::route(b"help", br#"{"tool":"task message"}"#),
        Route::Help(Help::Tool(b"task message".as_slice().into()))
    );
    assert_eq!(
        mcp::route(b"help", br#"{"from":19,"page":"ctl"}"#),
        Route::Help(Help::Page { name: b"ctl".as_slice().into(), from: 19 })
    );
    assert_eq!(mcp::route(b"help", br#"{"search":"wait"}"#), Route::Help(Help::Search(b"wait".as_slice().into())));
    for bad in [
        br#"{"from":0}"#.as_slice(),
        br#"{"tool":"me","from":0}"#,
        br#"{"search":"wait","from":5}"#,
        br#"{"page":"ctl","tool":"me"}"#,
        br#"{"page":"ctl","search":"wait"}"#,
        br#"{"tool":"me","search":"wait"}"#,
        br#"{"search":8}"#,
        br#"{"page":"ctl","from":-1}"#,
        br#"{"page":"ctl","from":4294967296}"#,
        br#"{"page":"ctl","from":"1"}"#,
        br#"{"page":"ctl","page":"index"}"#,
        br#"{"extra":true}"#,
    ] {
        let why = refusal(mcp::route(b"help", bad));
        assert!(find(&why, b"at most one of tool, page and search").is_some());
        assert!(find(&why, b"only with page").is_some());
    }
}

#[test]
fn help_keeps_the_ctl_records_but_replaces_usages_with_call_templates() {
    let overview = mcp::help_answer(&Help::Overview);
    assert!(!overview.is_error);
    assert_eq!(overview.text, super::fixtures::help(None));
    let message = mcp::help_answer(&Help::Tool(b"task message".as_slice().into()));
    assert!(!message.is_error);
    let template = br#"act {"tool":"task message","arguments":{"task":"TASK","text":"WORDS","key":"KEY"}}"#;
    assert!(message.text.starts_with(template));
    assert!(find(&message.text, b"Use the shell to pass --file.").is_some());
    let upgrade = mcp::help_answer(&Help::Tool(b"settings upgrade".as_slice().into()));
    assert!(upgrade.text.starts_with(br#"read {"tool":"settings upgrade","arguments":{"items":"CONTENTS"}}"#));
    let sign_in = mcp::help_answer(&Help::Tool(b"sign-in".as_slice().into()));
    assert!(!sign_in.is_error);
    assert!(sign_in.text.starts_with(b"the shell's alone: temper ctl DIR sign-in FILE\n"));
    assert!(find(&sign_in.text, b"\nthe shell's alone: temper ctl DIR sign-in --service FILE\n").is_some());
    let group = mcp::help_answer(&Help::Tool(b"task".as_slice().into()));
    assert!(!group.is_error);
    assert!(group.text.starts_with(b"read {\"tool\":\"task list\",\"arguments\":"));
    let release = find(&group.text, b"act {\"tool\":\"task release\"").expect("task release template");
    let measure = find(&group.text, b"act {\"tool\":\"task measure\"").expect("task measure template");
    assert!(release < measure, "the group uses ctl's help order");
    for (name, clue) in
        [(b"unknown".as_slice(), b"help {} lists groups".as_slice()), (b"task unknown", b"lists its tools")]
    {
        let unknown = mcp::help_answer(&Help::Tool(name.into()));
        assert!(unknown.is_error);
        assert!(find(&unknown.text, clue).is_some());
    }
}

#[test]
fn help_pages_use_byte_offsets_and_search_reports_at_most_twenty_hits() {
    let entry = temper_docs::find(b"ctl").expect("ctl page");
    let from = u32::try_from(entry.text.find('\n').expect("title line") + 1).expect("offset fits");
    let page = mcp::help_answer(&Help::Page { name: b"ctl".as_slice().into(), from });
    assert!(!page.is_error);
    assert!(page.structured.is_none());
    let cut = temper_docs::page(entry, from, limits::TEXT);
    assert_eq!(page.text, concat(&[cut.text.as_bytes(), b"end\n"]));
    let unknown = mcp::help_answer(&Help::Page { name: b"unknown".as_slice().into(), from: 0 });
    assert!(unknown.is_error);
    assert!(find(&unknown.text, br#"help {"page":"index"} lists the pages"#).is_some());
    let end = mcp::help_answer(&Help::Page { name: b"ctl".as_slice().into(), from: u32::MAX });
    assert_eq!(end.text.as_ref(), b"end\n");
    let found = temper_docs::search(&temper_docs::PAGES, b"the", 20).expect("search words");
    assert_eq!(found.hits.len(), 20);
    assert!(found.more);
    let actual = mcp::help_answer(&Help::Search(b"the".as_slice().into()));
    assert!(!actual.is_error);
    let mut text = actual.text.as_ref();
    for hit in &found.hits {
        let prefix = concat(&[hit.page.as_bytes(), b": ", hit.heading.as_bytes(), b": ", hit.line.as_bytes(), b"\n"]);
        text = text.strip_prefix(prefix.as_ref()).expect("search hit in shell's format and order");
    }
    assert_eq!(text, b"and more; narrow the words\n");
    let empty = mcp::help_answer(&Help::Search(b"no-such-search-hit".as_slice().into()));
    assert!(empty.is_error);
    assert_eq!(empty.text.as_ref(), b"temper: nothing matches\n");
}

#[test]
fn answers_keep_stream_order_and_add_only_modern_json_results_as_records() {
    for (status, error) in [(0, false), (1, true), (2, true), (3, false)] {
        for modern in [false, true] {
            for json in [false, true] {
                let (stdout, stderr) = if json {
                    let stdout = match status {
                        0 => b"{\"done\":{}}\n".as_slice(),
                        1 => b"",
                        2 => b"{\"refused\":{}}\n",
                        3 => b"{\"met\":false}\n",
                        _ => unreachable!("ctl status"),
                    };
                    (stdout, b"{\"operation\":\"chat\",\"outcome\":{}}\n".as_slice())
                } else {
                    (b"ctl result\n".as_slice(), b"kept: chat, done\n".as_slice())
                };
                let answer = mcp::answer(status, stdout.into(), stderr.into(), json, modern);
                assert_eq!(answer.is_error, error, "status {status}");
                assert_eq!(answer.text, concat(&[stderr, stdout]));
                assert_eq!(answer.structured.as_deref(), if modern && json && !error { Some(stdout) } else { None });
            }
        }
    }
    // An act that runs out of its wait can have a notice and no stdout record.
    let late = mcp::answer(3, Box::new([]), b"no answer yet\n".as_slice().into(), true, true);
    assert!(!late.is_error);
    assert_eq!(late.text.as_ref(), b"no answer yet\n");
    assert_eq!(late.structured, None);
}

#[test]
fn admission_reserves_places_for_waits_and_acts_and_counts_help_as_a_call() {
    let mut admission = Admission::new();
    let now = Time::ZERO;
    let help = admission.admit(now, Class::Help).expect("help place");
    let first = admission.admit(now, Class::Wait).expect("first wait");
    let second = admission.admit(now, Class::Wait).expect("second wait even while help is active");
    let refused = admission.admit(now, Class::Wait).expect_err("third wait has no place");
    assert_eq!(refused, Refused::Waits);
    assert_eq!(refused.line(), b"at most 2 waits run at once; call again when one has answered");
    let act = admission.admit(now, Class::Act).expect("wait refusal did not consume a start");
    let later = ms(1000);
    let refused = admission.admit(later, Class::Read).expect_err("four calls already active");
    assert_eq!(refused, Refused::Calls);
    assert_eq!(refused.line(), b"at most 4 calls run at once; call again when one has answered");
    admission.release(first);
    let wait = admission.admit(later, Class::Wait).expect("released wait place");
    admission.release(wait);
    admission.release(second);
    let act2 = admission.admit(later, Class::Act).expect("second act even while help is active");
    let refused = admission.admit(later, Class::Act).expect_err("third act has no place");
    assert_eq!(refused, Refused::Acts);
    assert_eq!(refused.line(), b"at most 2 acts run at once; call again when one has answered");
    admission.release(act);
    let act3 = admission.admit(later, Class::Act).expect("released act place");
    admission.release(act2);
    admission.release(act3);
    admission.release(help);
}

#[test]
fn admission_counts_finished_help_and_slides_from_each_starts_time() {
    let mut admission = Admission::new();
    for millis in [100, 300, 400, 900] {
        let help = admission.admit(ms(millis), Class::Help).expect("one of the four starts");
        admission.release(help);
    }
    for millis in [999, 1000, 1099] {
        let refused = admission.admit(ms(millis), Class::Read).expect_err("four starts in the last second");
        assert_eq!(refused, Refused::Starts);
        assert_eq!(refused.line(), b"at most 4 calls start in a second; call again");
    }
    let read = admission.admit(ms(1100), Class::Read).expect("oldest start elapsed");
    admission.release(read);
    assert_eq!(admission.admit(ms(1299), Class::Read), Err(Refused::Starts));
    let read = admission.admit(ms(1300), Class::Read).expect("second start elapsed");
    admission.release(read);
}

fn ms(millis: u64) -> Time {
    Time::from_nanos(millis.checked_mul(1_000_000).expect("test clock"))
}

#[test]
fn the_answer_ceiling_covers_the_worst_text_and_structured_json() {
    let result = limits::RESULT_BYTES;
    let restored = u64::from(limits::client().client.domain.requests.requests);
    let kept = restored * (result + 1) + 256;
    let text = (u64::from(limits::TEXT) + kept) * 6 + 4096;
    let json = (result + kept) * 6 + result + 4096;
    assert!(mcp::ANSWER_BYTES >= text, "escaped text and kept lines need {text} bytes");
    assert!(mcp::ANSWER_BYTES >= json, "duplicated JSON and kept lines need {json} bytes");
    // settings upgrade can write a whole result plus its line feed. It replays
    // nothing and the current settings format has no migration notices.
    let upgrade = (result + 1) * 7 + 4096;
    assert!(mcp::ANSWER_BYTES >= upgrade, "escaped and structured upgrade need {upgrade} bytes");
    assert!(u32::try_from(mcp::ANSWER_BYTES).is_ok(), "answer cap fits the JSON writer");
}
