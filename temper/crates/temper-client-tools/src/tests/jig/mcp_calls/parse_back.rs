//! Check the calls printed in a text result or in a JSON result's strings, without running any call.
use crate::jig::{
    argv,
    call::{Call, Parsed, Source},
    json,
    table::{Argument, Kind, Place, Reach},
};
use crate::limits::tools;
use crate::table::TOOLS;
use serde_json::{Deserializer, Value};

const SHELL: &str = "the shell's alone: temper ctl DIR ";

pub(in crate::tests) fn assert_printed_calls(rendered: &[u8], expected: usize) {
    assert_call_count(rendered, expected, false);
}

// Parse and validate every call, but count only the reads under test.
pub(in crate::tests) fn assert_printed_reads(rendered: &[u8], expected: usize) {
    assert_call_count(rendered, expected, true);
}

fn assert_call_count(rendered: &[u8], expected: usize, reads_only: bool) {
    let rendered = str::from_utf8(rendered).expect("UTF-8 rendering");
    let count: usize = rendered
        .lines()
        .map(|line| match serde_json::from_str(line) {
            Ok(result) => in_json(&result, reads_only),
            Err(_) => in_text(line, reads_only),
        })
        .sum();
    assert_eq!(count, expected, "{rendered}");
}

fn in_json(result: &Value, reads_only: bool) -> usize {
    let nested = |value| in_json(value, reads_only);
    match result {
        Value::String(text) => text.lines().map(|line| in_text(line, reads_only)).sum(),
        Value::Object(object) => object.values().map(nested).sum(),
        Value::Array(values) => values.iter().map(nested).sum(),
        Value::Number(_) | Value::Bool(_) | Value::Null => 0,
    }
}

fn in_text(mut line: &str, reads_only: bool) -> usize {
    let mut count = 0;
    while let Some((at, prefix)) = next_call(line) {
        if !reads_only || prefix == "read " {
            count += 1;
        }
        line = &line[at + prefix.len()..];
        if prefix == SHELL {
            let call = parse_shell(line);
            match TOOLS[usize::from(call.tool)].reach {
                Reach::Shell { .. } => {}
                Reach::Read | Reach::Act | Reach::Retired => panic!("not a shell row: {line}"),
            }
            break;
        }
        let mut stream = Deserializer::from_str(line).into_iter::<Value>();
        let object = stream.next().expect("printed call object").expect("valid JSON call");
        crate::tests::fixtures::unique_keys(&line.as_bytes()[..stream.byte_offset()]).expect("unique call members");
        if prefix == "help " {
            check_help(&object);
        } else {
            let call = decode_call(&object);
            let row = TOOLS[usize::from(call.tool)];
            match prefix {
                "read " => assert_eq!(row.reach, Reach::Read, "{object}"),
                "act " => {
                    assert_eq!(row.reach, Reach::Act, "{object}");
                    assert_eq!(object["arguments"]["key"], "KEY", "{object}");
                }
                _ => unreachable!("call prefix"),
            }
            assert_ne!(row.name, b"help", "{object}");
        }
        line = &line[stream.byte_offset()..];
    }
    count
}

fn next_call(line: &str) -> Option<(usize, &'static str)> {
    [("read {", "read "), ("act {", "act "), ("help {", "help "), (SHELL, SHELL)]
        .into_iter()
        .filter_map(|(marker, prefix)| line.find(marker).map(|at| (at, prefix)))
        .min()
}

fn decode_call(object: &Value) -> Call {
    let name = object["tool"].as_str().expect("printed tool name");
    for row in TOOLS.iter().filter(|row| row.name == name.as_bytes()) {
        for form in row.forms {
            let mut call = object.clone();
            let args = call["arguments"].as_object_mut().expect("printed arguments");
            for (name, value) in args {
                let spec = form.iter().find(|spec| same_name(spec.name, name.as_bytes()));
                substitute(value, spec);
            }
            let bytes = serde_json::to_vec(&call).expect("substituted JSON");
            if let Ok(call) = json::call(TOOLS, &bytes, Source::Stdin, &tools()) {
                return call;
            }
        }
    }
    panic!("no form decodes the printed call: {object}");
}

fn same_name(argv: &[u8], json: &[u8]) -> bool {
    argv.len() == json.len()
        && argv.iter().zip(json).all(|(&left, &right)| left == right || (left == b'-' && right == b'_'))
}

fn substitute(value: &mut Value, spec: Option<&Argument>) {
    if let Value::Array(values) = value {
        for value in values {
            substitute(value, spec);
        }
    } else if let Some(word) = value.as_str()
        && placeholder(word)
    {
        *value = sample(word, spec);
    }
}

fn placeholder(word: &str) -> bool {
    word == "UNUSED-PREFIX/"
        || word == "ORG/NAME"
        || (word.starts_with('t') || word.starts_with('p')) && word.ends_with("/K")
        || word.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
            && word.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

fn sample(word: &str, spec: Option<&Argument>) -> Value {
    let Some(spec) = spec else { return sample_word(word).into() };
    if spec.place == Place::Switch {
        return true.into();
    }
    if spec.name == b"approve" && word == "STATE" {
        return "00".into();
    }
    match spec.kind {
        Kind::Amount | Kind::Number | Kind::Count | Kind::Places | Kind::Duration => 1_u64.into(),
        Kind::NumberRange { min, max } => 1_u64.clamp(min, max).into(),
        Kind::Word { set } => str::from_utf8(set.first().expect("word choice")).expect("UTF-8 choice").into(),
        Kind::Proposal => "t1/1".into(),
        Kind::Finding => "1/1".into(),
        Kind::Digest => "0000000000000000".into(),
        Kind::Sha256 => "0".repeat(64).into(),
        Kind::Worker => "worker".into(),
        Kind::Condition => "changed".into(),
        Kind::Turn | Kind::Process => "1.1".into(),
        Kind::Cursor => "001122".into(),
        Kind::Group => "questions".into(),
        Kind::Order => "activity".into(),
        Kind::Tool => "me".into(),
        Kind::Text
        | Kind::NameOrNumber { .. }
        | Kind::NamedNumber { .. }
        | Kind::Literal
        | Kind::File
        | Kind::Path
        | Kind::Content { .. }
        | Kind::Project { .. } => sample_word(word).into(),
    }
}

fn sample_word(word: &str) -> &str {
    if word == "PROPOSAL" || word.ends_with("/K") {
        "t1/1"
    } else if word == "HEX" {
        "0000000000000000000000000000000000000000000000000000000000000000"
    } else if word == "UNUSED-PREFIX/" {
        "temper-new/"
    } else if word == "ORG/NAME" {
        "owner/repo"
    } else if placeholder(word) {
        "1"
    } else {
        word
    }
}

fn argv_call(words: &[&[u8]]) -> Call {
    let Parsed::Call { call, .. } = argv::parse(TOOLS, words, &tools()).expect("displayed argv call parses") else {
        panic!("not a call file")
    };
    call
}

fn check_help(object: &Value) {
    let mut words = vec![b"help".as_slice()];
    if let Some(tool) = object["tool"].as_str() {
        words.extend(tool.split_ascii_whitespace().map(str::as_bytes));
    }
    let call = argv_call(&words);
    let bytes = json::write_call(TOOLS, &call).expect("help as --call");
    assert_eq!(json::call(TOOLS, &bytes, Source::Stdin, &tools()), Ok(call));
}

fn parse_shell(line: &str) -> Call {
    // The renderer emits single quotes and escapes an embedded quote with '\''.
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            word.push(ch);
            escaped = false;
        } else if ch == '\'' {
            quoted = !quoted;
            started = true;
        } else if quoted {
            word.push(ch);
        } else if ch == '\\' {
            escaped = true;
            started = true;
        } else if ch == ' ' {
            if started {
                words.push(core::mem::take(&mut word));
                started = false;
            }
        } else {
            started = true;
            word.push(ch);
        }
    }
    assert!(!quoted && !escaped, "{line}");
    if started {
        words.push(word);
    }
    argv_call(&words.iter().map(|word| sample_word(word).as_bytes()).collect::<Vec<_>>())
}
