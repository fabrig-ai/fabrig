//! Kept-version coverage and dispatch use the same contract seam.
#![expect(clippy::disallowed_macros, reason = "tests format file paths and expected version diagnostics")]

use super::{Adapter, CONTRACT, Contract, KEPT, Mapped};
use crate::{Decoded, Problem, answers::Text, wire};
use smith_domain_run as run;
use temper_engine_domain as engine;

const OLD: &str = concat!(
    r#"{"name":"legacy_docs","effect":"read","input":"{\"required\":[\"words\"]}"}"#,
    "\n",
    r#"{"name":"read_docs","effect":"read","input":"{\"required\":[\"search\"]}"}"#,
    "\n",
    r#"{"name":"release","effect":"write","input":"{\"required\":[\"task\"]}"}"#,
    "\n",
);
const CURRENT: &str = concat!(
    r#"{"name":"read_docs","effect":"read","input":"{\"required\":[\"search\"]}"}"#,
    "\n",
    r#"{"name":"release","effect":"write","input":"{\"required\":[\"target\",\"revision\"]}"}"#,
    "\n",
);
const TWO: Contract = Contract {
    floor: 1,
    current: 2,
    kept: &[OLD, CURRENT],
    adapters: &[
        Adapter { version: 1, tool: b"legacy_docs", map: docs },
        Adapter { version: 1, tool: b"release", map: release },
    ],
};
const NAME: run::CallName = run::CallName { activation: 7, completion: 2, position: 1 };

fn docs(_tool: &[u8], input: &run::HostInput) -> Result<Mapped, Problem> {
    let words = crate::json::parse(input.bytes())?.required(b"words")?.text(b"words")?;
    assert_eq!(words.as_ref(), b"WireGuard");
    Ok(Mapped {
        tool: b"read_docs".as_slice().into(),
        input: run::HostInput::attested(br#"{"search":"WireGuard"}"#.as_slice().into()).unwrap(),
        kept_until: false,
    })
}

fn release(_tool: &[u8], input: &run::HostInput) -> Result<Mapped, Problem> {
    let value = crate::json::parse(input.bytes())?;
    let mut text = Text::new();
    text.add(br#"{"target":"#)?;
    text.number(value.required(b"task")?.number(b"task")?)?;
    text.add(br#", "revision":1}"#)?;
    let (bytes, _) = text.finish(false)?.into_parts();
    Ok(Mapped {
        tool: b"release".as_slice().into(),
        input: run::HostInput::attested(bytes).unwrap(),
        kept_until: false,
    })
}

fn decode(contract: &Contract, version: u16, tool: &[u8], input: &[u8]) -> Result<Decoded, Problem> {
    let input = run::HostInput::attested(input.into()).unwrap();
    contract.call(version, NAME, tool, &input, &[], &[], &[])
}

fn answered(decoded: Decoded) -> (Box<[u8]>, bool) {
    let Decoded::Answered(answer) = decoded else { panic!("answered at decode") };
    answer.into_parts()
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test prints a contract-coverage failure as UTF-8 text")]
fn kept_contract_floor_and_adapters_match_the_files() {
    let directory = skein_scratch::paths::package().join("contract");
    let floor = std::fs::read_to_string(directory.join("floor")).unwrap();
    assert_eq!(floor, std::format!("{}\n", wire::FLOOR));
    let number: u16 = floor.trim().parse().unwrap();
    assert!((1..=wire::VERSION).contains(&number));
    assert_eq!(KEPT.len(), usize::from(wire::VERSION));
    for version in 1..=wire::VERSION {
        let text = std::fs::read_to_string(directory.join(std::format!("host-tools-v{version}.txt"))).unwrap();
        assert_eq!(CONTRACT.text(version), text);
    }
    if let Err(why) = CONTRACT.check() {
        panic!("{}", core::str::from_utf8(&why).unwrap());
    }
}

#[test]
fn changed_or_removed_declarations_require_their_versioned_adapters() {
    let mut contract = Contract { adapters: &[], ..TWO };
    let why = contract.check().unwrap_err();
    assert_eq!(
        why.as_ref(),
        b"host tool legacy_docs in version 1 needs an adapter, or the floor raised by a breaking move"
    );
    contract.adapters = &[Adapter { version: 2, tool: b"legacy_docs", map: docs }];
    assert_eq!(contract.check().unwrap_err(), why, "an adapter of another version does not cover it");
    contract.adapters = &[Adapter { version: 1, tool: b"legacy_docs", map: docs }];
    assert_eq!(
        contract.check().unwrap_err().as_ref(),
        b"host tool release in version 1 needs an adapter, or the floor raised by a breaking move"
    );
    assert_eq!(TWO.check(), Ok(()));
    contract.floor = 2;
    assert_eq!(contract.check(), Ok(()), "a breaking floor retires the old declarations");
}

#[test]
fn calls_choose_current_unchanged_or_adapted_decoding() {
    let input = run::HostInput::attested(br#"{"search":"WireGuard"}"#.as_slice().into()).unwrap();
    let today = answered(crate::call_in(NAME, b"read_docs", &input, &[], &[], &[]).unwrap());
    assert!(!today.1);
    assert!(!today.0.is_empty());
    assert_eq!(answered(decode(&TWO, 2, b"read_docs", input.bytes()).unwrap()), today);
    assert_eq!(answered(decode(&TWO, 1, b"read_docs", input.bytes()).unwrap()), today);
    assert_eq!(answered(decode(&TWO, 1, b"legacy_docs", br#"{"words":"WireGuard"}"#).unwrap()), today);
    let Decoded::Call(call) = decode(&TWO, 1, b"release", br#"{"task":5}"#).unwrap() else {
        panic!("mapped call decoded by the current tool")
    };
    assert_eq!(
        call,
        engine::Call {
            completion: 2,
            position: 1,
            tool: engine::Tool::Release { target: 5, revision: 1, again: None }
        }
    );
    assert_eq!(decode(&TWO, 2, b"legacy_docs", br#"{"words":"WireGuard"}"#).unwrap_err(), Problem::UnknownTool);
    assert_eq!(decode(&TWO, 1, b"new_tool", b"{}").unwrap_err(), Problem::UnknownTool);

    let before_defer = 15;
    let input = br#"{"target":12,"form":"answer","question":17,"words":"Ready."}"#;
    assert!(!CONTRACT.unchanged(before_defer, b"message"));
    let Decoded::Call(adapted) = decode(&CONTRACT, before_defer, b"message", input).unwrap() else {
        panic!("v15 message reaches the current decoder")
    };
    let Decoded::Call(current) = decode(&CONTRACT, wire::VERSION, b"message", input).unwrap() else {
        panic!("current message decodes")
    };
    assert_eq!(adapted, current);
    assert_eq!(
        adapted.tool,
        engine::Tool::Message {
            target: 12,
            form: engine::MessageForm::Answer { question: 17 },
            words: b"Ready.".as_slice().into(),
        },
    );
}

#[test]
fn only_contracts_from_v16_admit_message_defer() {
    let input = br#"{"target":12,"form":"defer","question":17,"words":"Waiting.","until":{"task":9}}"#;
    for version in wire::FLOOR..16 {
        assert_eq!(decode(&CONTRACT, version, b"message", input).unwrap_err(), Problem::Range(b"form"));
    }
    let Decoded::Call(current) = decode(&CONTRACT, 16, b"message", input).unwrap() else {
        panic!("v16 message defer decodes")
    };
    assert_eq!(
        current.tool,
        engine::Tool::Message {
            target: 12,
            form: engine::MessageForm::Defer { question: 17, until: jig_domain_tasks::DeferUntil::Task { task: 9 } },
            words: b"Waiting.".as_slice().into(),
        },
    );
}

#[test]
fn v10_note_contract_defaults_records_and_cannot_call_mark_read() {
    let old = 10;
    let input = br#"{"scope":{"kind":"project","project":1},"description":"plan","body":"kept"}"#;
    assert!(!CONTRACT.unchanged(old, b"note"));
    assert!(CONTRACT.adapter(old, b"note").is_some());
    let Decoded::Call(call) = decode(&CONTRACT, old, b"note", input).unwrap() else {
        panic!("old note reaches current tools")
    };
    let engine::Tool::Note { records, .. } = call.tool else { panic!("current note") };
    assert!(records.is_empty());
    let Decoded::Call(call) =
        decode(&CONTRACT, old, b"message", br#"{"target":12,"form":"words","words":"kept"}"#).unwrap()
    else {
        panic!("old message reaches current tools")
    };
    let engine::Tool::Message { target: 12, .. } = call.tool else { panic!("adapted message") };
    assert_eq!(decode(&CONTRACT, old, b"mark_read", br#"{"messages":[77]}"#).unwrap_err(), Problem::UnknownTool);
    assert_eq!(wire::FLOOR, 1);
}

#[test]
fn v12_keeps_release_unchanged_without_admitting_measure() {
    let input = br#"{"target":41,"revision":2}"#;
    assert_eq!(decode(&CONTRACT, 12, b"measure", input).unwrap_err(), Problem::UnknownTool);
    for version in 12..=wire::VERSION {
        assert!(CONTRACT.unchanged(version, b"release"));
        let Decoded::Call(call) = decode(&CONTRACT, version, b"release", input).unwrap() else {
            panic!("v{version} release reaches the current decoder")
        };
        assert_eq!(call.tool, engine::Tool::Release { target: 41, revision: 2, again: None });
    }
    let mut earlier = CONTRACT.text(12).lines();
    let mut added = false;
    for line in CONTRACT.text(13).lines() {
        if line.starts_with(r#"{"name":"measure","#) {
            assert!(!added);
            added = true;
        } else {
            assert_eq!(earlier.next(), Some(line));
        }
    }
    assert!(added);
    assert_eq!(earlier.next(), None);
}

#[test]
fn versions_outside_the_answered_range_are_error_answers() {
    for version in [0, 3] {
        let (body, error) = answered(decode(&TWO, version, b"release", b"{}").unwrap());
        assert!(error);
        assert_eq!(
            body.as_ref(),
            std::format!("this run's host tools are version {version}; this engine answers 1..2").as_bytes()
        );
    }
    let raised = Contract { floor: 2, ..TWO };
    let (body, error) = answered(decode(&raised, 1, b"legacy_docs", b"{}").unwrap());
    assert!(error);
    assert_eq!(body.as_ref(), b"this run's host tools are version 1; this engine answers 2..2");
}

#[test]
fn contract_selection_keeps_exact_escaped_names_and_all_their_forms() {
    const READ: &str = r#"{"name":"read_docs","effect":"read","input":"{}"}"#;
    const WRITE: &str = r#"{"name":"read_docs","effect":"write","input":"{}"}"#;
    const OTHER: &str = r#"{"name":"read_docs_more","effect":"read","input":"{}"}"#;
    const ESCAPED: &str = r#"{"name":"read\"docs","effect":"read","input":"{}"}"#;
    let text = std::format!("{READ}\n{OTHER}\n{WRITE}\n{ESCAPED}");
    let selected = super::tool_lines(&text, b"read_docs");
    assert_eq!(selected.as_ref(), [Box::<[u8]>::from(READ.as_bytes()), WRITE.as_bytes().into()]);
    let selected = super::tool_lines(&text, b"read\"docs");
    assert_eq!(selected.as_ref(), [Box::<[u8]>::from(ESCAPED.as_bytes())]);
    assert!(super::tool_lines(&text, b"read").is_empty());
}

#[test]
fn kept_settings_calls_preserve_the_current_input() {
    let input =
        run::HostInput::attested(br#"{"setting":{"kind":"model","number":1},"from":12}"#.as_slice().into()).unwrap();
    let Decoded::Call(current) =
        crate::call_for_contract(wire::VERSION, NAME, b"settings", &input, &[], &[], &[]).unwrap()
    else {
        panic!("current call decodes")
    };
    for version in wire::FLOOR..wire::VERSION {
        let Decoded::Call(kept) = crate::call_for_contract(version, NAME, b"settings", &input, &[], &[], &[]).unwrap()
        else {
            panic!("kept call decodes")
        };
        assert_eq!(kept, current, "version {version}: input unchanged");
    }
}

#[test]
fn kept_propose_settings_calls_preserve_the_current_input() {
    let input = run::HostInput::attested(br#"{"against":2,"reason":"restore the default","items":[{"setting":{"kind":"charter","number":1},"edit":"reset"}]}"#.as_slice().into()).unwrap();
    let Decoded::Call(current) =
        crate::call_for_contract(wire::VERSION, NAME, b"propose_settings", &input, &[], &[], &[]).unwrap()
    else {
        panic!("current call decodes")
    };
    for version in wire::FLOOR..wire::VERSION {
        let Decoded::Call(kept) =
            crate::call_for_contract(version, NAME, b"propose_settings", &input, &[], &[], &[]).unwrap()
        else {
            panic!("kept call decodes")
        };
        assert_eq!(kept, current, "version {version}: input unchanged");
    }
}

#[test]
fn kept_finding_calls_preserve_the_current_input() {
    for input in [
        br#"{"act":"hand","number":3,"area":"tests","why":"its suite"}"#.as_slice(),
        br#"{"act":"file","kind":"qa","severity":"low","title":"broken","body":"reproduce"}"#,
    ] {
        let Decoded::Call(current) = decode(&CONTRACT, wire::VERSION, b"finding", input).unwrap() else {
            panic!("current finding call decodes")
        };
        for version in wire::FLOOR..wire::VERSION {
            let Decoded::Call(kept) = decode(&CONTRACT, version, b"finding", input).unwrap() else {
                panic!("kept finding call decodes")
            };
            assert_eq!(kept, current, "version {version}: input unchanged");
        }
    }
}

#[test]
fn kept_decided_calls_preserve_the_current_input() {
    let input = br#"{"question":"Which?","options":["Small","Broad"],"took":1,"why":"Fits","kind":"implementation","paths":["src/core.rs"],"under":2}"#;
    let Decoded::Call(current) = decode(&CONTRACT, wire::VERSION, b"decided", input).unwrap() else {
        panic!("current call decodes")
    };
    for version in wire::FLOOR..wire::VERSION {
        assert_eq!(CONTRACT.unchanged(version, b"decided"), version >= 24, "version {version}");
        let Decoded::Call(kept) = decode(&CONTRACT, version, b"decided", input).unwrap() else {
            panic!("kept call decodes")
        };
        assert_eq!(kept, current, "version {version}: input unchanged");
    }
}

#[test]
fn version_fourteen_change_and_goal_keep_their_input() {
    for (tool, input) in [
        (b"change".as_slice(), br#"{"changes":[{"words":"fix","recipe":"repair","questions":"up"}]}"#.as_slice()),
        (b"goal", br#"{"words":"plan","recipe":"survey","agree":true}"#),
    ] {
        assert!(!CONTRACT.unchanged(14, tool));
        let Decoded::Call(previous) = decode(&CONTRACT, 14, tool, input).unwrap() else { panic!("v14 call") };
        let Decoded::Call(current) = decode(&CONTRACT, wire::VERSION, tool, input).unwrap() else {
            panic!("current call")
        };
        assert_eq!(previous, current);
        if tool == b"goal" {
            let engine::Tool::Goal { work, .. } = previous.tool else { panic!("goal") };
            assert_eq!(work, engine::RoleWork::default());
        } else {
            let engine::Tool::Change { changes } = previous.tool else { panic!("change") };
            assert_eq!(changes[0].work, engine::RoleWork::default());
        }
    }
}

#[test]
fn start_adds_one_door_without_adapting_either_v21_door() {
    for (tool, input) in [
        (b"change".as_slice(), br#"{"words":"Fix", "way":"change", "ci":true}"#.as_slice()),
        (b"goal", br#"{"words":"Plan", "recipe":"survey"}"#),
    ] {
        assert!(CONTRACT.unchanged(21, tool));
        assert!(CONTRACT.adapter(21, tool).is_none());
        let Decoded::Call(previous) = decode(&CONTRACT, 21, tool, input).unwrap() else { panic!("v21 call") };
        let Decoded::Call(current) = decode(&CONTRACT, 22, tool, input).unwrap() else { panic!("v22 call") };
        assert_eq!(previous, current);
    }
    let input = br#"{"words":"Fix"}"#;
    assert_eq!(decode(&CONTRACT, 21, b"start", input).unwrap_err(), Problem::UnknownTool);
    let Decoded::Call(current) = decode(&CONTRACT, 22, b"start", input).unwrap() else { panic!("v22 start") };
    let engine::Tool::Start { .. } = current.tool else { panic!("start") };
}

#[test]
fn read_models_starts_at_contract_twenty_one() {
    const TOOL: &[u8] = b"read_models";
    const MODEL_NUMBER: u32 = 17;
    let input = br#"{"from":17}"#;
    assert_eq!(decode(&CONTRACT, 20, TOOL, input).unwrap_err(), Problem::UnknownTool);
    for (input, from) in [(b"{}".as_slice(), 0), (input.as_slice(), MODEL_NUMBER)] {
        let Decoded::Call(call) = decode(&CONTRACT, 21, TOOL, input).unwrap() else { panic!("model inventory read") };
        assert_eq!(call.tool, engine::Tool::ReadModels { from });
    }
    assert_eq!(decode(&CONTRACT, 21, TOOL, br#"{"from":4294967296}"#).unwrap_err(), Problem::Range(b"from"));
}

#[test]
fn start_still_reads_obsolete_up_under_every_kept_contract() {
    let input = br#"{"words":"Fix", "questions":"up"}"#;
    let Decoded::Call(current) = decode(&CONTRACT, wire::VERSION, b"start", input).unwrap() else { panic!("start") };
    for version in wire::START_VERSION..wire::VERSION {
        let Decoded::Call(kept) = decode(&CONTRACT, version, b"start", input).unwrap() else { panic!("kept start") };
        assert_eq!(kept, current, "start under version {version}");
    }
}

#[test]
fn read_ways_starts_at_contract_twenty_six() {
    const TOOL: &[u8] = b"read_ways";
    let input = br#"{"what":"ways"}"#;
    assert_eq!(decode(&CONTRACT, 25, TOOL, input).unwrap_err(), Problem::UnknownTool);
    let Decoded::Call(call) = decode(&CONTRACT, 26, TOOL, input).unwrap() else { panic!("ways read") };
    assert_eq!(call.tool, engine::Tool::ReadWays { read: engine::WaysRead::Ways, from: 0 });
}

#[test]
fn message_holding_defer_requires_contract_twenty() {
    use jig_domain_tasks::DeferUntil;
    let by_subject = br#"{"form":"defer","holding":"finding 2/174","words":"Waiting.","until":{"task":9}}"#;
    let by_question = br#"{"target":12,"form":"defer","question":17,"words":"Waiting.","until":{"task":9}}"#;
    let words = b"Waiting.".as_slice();
    for version in 16..20 {
        assert_eq!(decode(&CONTRACT, version, b"message", by_subject).unwrap_err(), Problem::Range(b"holding"));
        let Decoded::Call(call) = decode(&CONTRACT, version, b"message", by_question).unwrap() else {
            panic!("question defer retained")
        };
        assert_eq!(
            call.tool,
            engine::Tool::Message {
                target: 12,
                form: engine::MessageForm::Defer { question: 17, until: DeferUntil::Task { task: 9 } },
                words: words.into(),
            }
        );
    }
    let Decoded::Call(call) = decode(&CONTRACT, 20, b"message", by_subject).unwrap() else {
        panic!("named holding defer")
    };
    assert_eq!(
        call.tool,
        engine::Tool::DeferHolding {
            subject: b"finding 2/174".as_slice().into(),
            until: DeferUntil::Task { task: 9 },
            words: words.into(),
        }
    );
}

#[test]
fn kept_repair_calls_still_decode_without_a_way() {
    let input = br#"{"act":"repair","numbers":[12],"words":"Fix what broke"}"#;
    for version in [21, 22, wire::VERSION] {
        if version < wire::VERSION {
            assert!(!CONTRACT.unchanged(version, b"finding"), "v{version} finding calls use the adapter");
        }
        let Decoded::Call(call) = decode(&CONTRACT, version, b"finding", input).unwrap() else { panic!("repair call") };
        let engine::Tool::Finding(engine::FindingCall::Triage {
            number,
            act: temper_engine_domain_forge::Triage::Repair(repair),
        }) = call.tool
        else {
            panic!("repair triage")
        };
        assert_eq!(number, 12);
        assert_eq!(repair.way, None);
    }
}
