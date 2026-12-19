//! The finding vocabulary, its refusal feedback and whole-line answer bound.
use super::{Problem, answer, decided, engine};
use engine::{FindingCall as Call, FindingToolAnswer as Answer};
use skein_lib::Wall;
use temper_engine_domain_forge as f;

#[test]
#[expect(clippy::disallowed_types, reason = "ordinary Rust text fixtures at byte bounds")]
fn repair_checks_distinct_u32_numbers_and_words_at_their_byte_bounds() {
    for (numbers, expected) in [
        ("[]", Problem::Range(b"numbers: 1 to 16 distinct finding numbers")),
        ("[3,3]", Problem::Range(b"numbers: 1 to 16 distinct finding numbers")),
        ("[0]", Problem::Range(b"numbers: 1 to 16 distinct finding numbers")),
        ("[4294967296]", Problem::Range(b"numbers")),
        ("[-1]", Problem::Range(b"numbers")),
        ("[1.5]", Problem::Range(b"numbers")),
        ("[true]", Problem::Type(b"numbers")),
        ("[\"3\"]", Problem::Type(b"numbers")),
        ("false", Problem::Type(b"numbers")),
        ("[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17]", Problem::Range(b"numbers: 1 to 16 distinct finding numbers")),
    ] {
        let input = format!(r#"{{"act":"repair","numbers":{numbers},"words":"fix"}}"#);
        assert_eq!(decided(b"finding", input.as_bytes()), Err(expected), "{input}");
    }
    for numbers in ["[3]", "[3,5]", "[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,4294967295]"] {
        for (words, fits) in [
            (String::new(), false),
            ("x".into(), true),
            ("é".repeat(2048), true),
            (format!("{}x", "é".repeat(2048)), false),
        ] {
            let input = format!(r#"{{"act":"repair","numbers":{numbers},"words":"{words}"}}"#);
            let decoded = decided(b"finding", input.as_bytes());
            if fits {
                let engine::Tool::Finding(Call::Triage { act: f::Triage::Repair(act), .. }) = decoded.unwrap().tool
                else {
                    panic!("repair triage")
                };
                assert_eq!(act.words.as_ref(), words.as_bytes());
            } else {
                assert_eq!(decoded, Err(Problem::Range(b"words: 1 to 4,096 UTF-8 bytes")));
            }
        }
    }
    let schema = crate::json::parse(crate::finding::SPEC.schema).unwrap();
    let numbers = schema.required(b"properties").unwrap().required(b"numbers").unwrap();
    assert_eq!(numbers.required(b"minItems").unwrap().number(b"minItems"), Ok(1));
    assert_eq!(numbers.required(b"maxItems").unwrap().number(b"maxItems"), Ok(16));
}

#[test]
#[expect(clippy::disallowed_types, reason = "ordinary Rust text fixtures at byte bounds")]
fn blame_decodes_full_commits_or_none_and_checks_why_like_hand() {
    for digits in [40, 64] {
        let commit = "ab".repeat(digits / 2);
        let input = format!(r#"{{"act":"blame","number":3,"commit":"{commit}","why":"reassigned"}}"#);
        let expected = crate::forge::commit(&crate::json::Value::String(commit.as_bytes().into()), b"commit").unwrap();
        assert_eq!(
            decided(b"finding", input.as_bytes()).unwrap().tool,
            engine::Tool::Finding(Call::Triage {
                number: 3,
                act: f::Triage::Blame(f::BlameAct { landing: Some(expected), why: b"reassigned".as_slice().into() })
            })
        );
    }
    for commit in ["a".repeat(39), "a".repeat(41), "a".repeat(63), "a".repeat(65), "z".repeat(40)] {
        let input = format!(r#"{{"act":"blame","number":3,"commit":"{commit}","why":"reassigned"}}"#);
        assert_eq!(
            decided(b"finding", input.as_bytes()),
            Err(Problem::Range(b"commit: 40 or 64 lowercase hex digits"))
        );
    }
    for act in ["hand", "blame"] {
        for why in [String::new(), "x".repeat(201), r"line\nline".into(), r"tab\tline".into()] {
            let area = if act == "hand" { r#", "area":"tests""# } else { "" };
            let input = format!(r#"{{"act":"{act}","number":3{area},"why":"{why}"}}"#);
            assert_eq!(
                decided(b"finding", input.as_bytes()),
                Err(Problem::Range(b"why: one line of 1 to 200 UTF-8 bytes, no control characters"))
            );
        }
        let area = if act == "hand" { r#", "area":"tests""# } else { "" };
        let input = format!(r#"{{"act":"{act}","number":3{area},"why":"{}"}}"#, "é".repeat(100));
        decided(b"finding", input.as_bytes()).expect("why at its byte bound");
    }
}

#[test]
#[expect(clippy::disallowed_types, reason = "ordinary Rust text fixtures at byte bounds")]
fn return_takes_only_a_finding_number_and_a_why_like_hand() {
    for why in ["x".into(), "é".repeat(100)] {
        let input = format!(r#"{{"act":"return","number":3,"why":"{why}"}}"#);
        assert_eq!(
            decided(b"finding", input.as_bytes()).unwrap().tool,
            engine::Tool::Finding(Call::Return { number: 3, why: why.into_bytes().into() })
        );
    }
    for why in [String::new(), format!("{}x", "é".repeat(100)), r"line\nline".into(), r"tab\tline".into()] {
        let input = format!(r#"{{"act":"return","number":3,"why":"{why}"}}"#);
        assert_eq!(
            decided(b"finding", input.as_bytes()),
            Err(Problem::Range(b"why: one line of 1 to 200 UTF-8 bytes, no control characters"))
        );
    }
    for (input, expected) in [
        (br#"{"act":"return","number":0,"why":"not mine"}"#.as_slice(), Problem::Range(b"number")),
        (br#"{"act":"return","why":"not mine"}"#, Problem::Missing(b"number")),
        (br#"{"act":"return","number":3}"#, Problem::Missing(b"why")),
        (
            br#"{"act":"return","number":3,"why":"not mine","area":"tests"}"#,
            Problem::Range(b"finding: member does not belong to this act"),
        ),
    ] {
        assert_eq!(decided(b"finding", input), Err(expected));
    }
}

#[test]
fn repair_and_blame_answers_use_only_the_kept_reply_context() {
    for (done, more, landing, expected) in [
        (
            f::FindingDone::Repaired(40),
            [5, 7].as_slice().into(),
            None,
            "Repair started for findings 3/12, 3/5, 3/7: task 40.",
        ),
        (f::FindingDone::Repaired(40), Box::default(), None, "Repair started for findings 3/12: task 40."),
        (f::FindingDone::Escalated(41), [5].as_slice().into(), None, "Escalation 41 made for findings 3/12, 3/5."),
        (
            f::FindingDone::Blamed,
            Box::default(),
            Some([0xab; 32]),
            "Moved finding 3/12's blame to landing abababababab.",
        ),
        (f::FindingDone::Blamed, Box::default(), None, "Moved finding 3/12's blame to no landing."),
    ] {
        let answer = engine::CallAnswer::Finding(Box::new(Answer::Write(f::FindingReply {
            project: 3,
            number: 12,
            area: None,
            result: Ok(done),
            more,
            landing,
        })));
        let rendered = crate::answer(&answer);
        assert!(!rendered.error());
        assert_eq!(rendered.text(), expected.as_bytes());
    }
}

#[test]
fn every_finding_act_decodes_its_minimum_shape_and_names_a_wrong_member() {
    for (input, expected) in [
        (
            r#"{"act":"file","kind":"red","severity":"high","title":"boot flake","body":"..."}"#,
            Call::File {
                kind: f::FindingKind::Red,
                severity: f::Severity::High,
                area: None,
                title: b"boot flake".as_slice().into(),
                body: b"...".as_slice().into(),
                proof: None,
                proof_why: None,
            },
        ),
        (
            r#"{"act":"hand","number":12,"area":"tests","why":"flake"}"#,
            Call::Hand { number: 12, area: b"tests".as_slice().into(), why: b"flake".as_slice().into() },
        ),
        (r#"{"act":"route","number":12,"goal":40}"#, Call::Triage { number: 12, act: f::Triage::Route(40) }),
        (r#"{"act":"backlog","number":12}"#, Call::Triage { number: 12, act: f::Triage::Backlog }),
        (
            r#"{"act":"drop","number":12,"reason":"duplicate"}"#,
            Call::Triage { number: 12, act: f::Triage::Drop(b"duplicate".as_slice().into()) },
        ),
        (
            r#"{"act":"repair","numbers":[3,5],"words":"fix these"}"#,
            Call::Triage {
                number: 3,
                act: f::Triage::Repair(f::RepairAct {
                    way: None,
                    answered: None,
                    more: Box::new([5]),
                    words: b"fix these".as_slice().into(),
                }),
            },
        ),
        (
            r#"{"act":"blame","number":3,"why":"no landing"}"#,
            Call::Triage {
                number: 3,
                act: f::Triage::Blame(f::BlameAct { landing: None, why: b"no landing".as_slice().into() }),
            },
        ),
        (
            r#"{"act":"escalate","numbers":[3],"question":"Fix it?","choices":["Fix","Wait"],"noun":"flake","because":"decision"}"#,
            Call::Triage {
                number: 3,
                act: f::Triage::Escalate(f::EscalateAct {
                    more: Box::default(),
                    question: b"Fix it?".as_slice().into(),
                    choices: Box::new([b"Fix".as_slice().into(), b"Wait".as_slice().into()]),
                    context: Box::default(),
                    noun: b"flake".as_slice().into(),
                    phrase: Box::default(),
                    repair: None,
                    because: f::Because::Decision,
                }),
            },
        ),
        (
            r#"{"act":"defer","number":12,"until":{"answer":43},"why":"grouping"}"#,
            Call::Defer {
                number: 12,
                until: f::findings::DeferUntil::Answer { question: 43 },
                why: b"grouping".as_slice().into(),
            },
        ),
        (r#"{"act":"list"}"#, Call::List { state: None, mine: false }),
        (r#"{"act":"show","number":12}"#, Call::Show { number: 12 }),
        (r#"{"act":"list","state":"new","mine":true}"#, Call::List { state: Some(f::FindingState::New), mine: true }),
        (r#"{"act":"list","state":"claimed"}"#, Call::List { state: Some(f::FindingState::Claimed), mine: false }),
    ] {
        assert_eq!(decided(b"finding", input.as_bytes()).unwrap().tool, engine::Tool::Finding(expected));
    }
    bad_finding_members();
    finding_text_bounds();
    finding_forms();
}

fn bad_finding_members() {
    for (input, expected) in [
        (r"{}", Problem::Missing(b"act")),
        (r#"{"act":"file"}"#, Problem::Missing(b"kind")),
        (r#"{"act":"hand","number":12,"area":"tests"}"#, Problem::Missing(b"why")),
        (r#"{"act":"route","number":12}"#, Problem::Missing(b"goal")),
        (r#"{"act":"proof","number":12,"proof":"person"}"#, Problem::Missing(b"why")),
        (
            r#"{"act":"proof","number":12,"proof":"manual","why":"looks"}"#,
            Problem::Range(b"proof: runs, test or person"),
        ),
        (
            r#"{"act":"proof","number":12,"proof":"person","why":"first\u2028second"}"#,
            Problem::Range(b"why: one line of 1 to 200 UTF-8 bytes, no control characters"),
        ),
        (r#"{"act":"backlog","number":0}"#, Problem::Range(b"number")),
        (r#"{"act":"drop","number":12,"reason":false}"#, Problem::Type(b"reason")),
        (
            r#"{"act":"escalate","numbers":[3],"question":"Fix it?","choices":false,"noun":"flake","because":"decision"}"#,
            Problem::Type(b"choices"),
        ),
        (r#"{"act":"list","mine":1}"#, Problem::Type(b"mine")),
        (r#"{"act":"show","number":4294967296}"#, Problem::Range(b"number")),
        (r#"{"act":"show","number":12,"project":3}"#, Problem::Range(b"finding: member does not belong to this act")),
        (
            r#"{"act":"show","number":12,"until":{"task":3}}"#,
            Problem::Range(b"finding: member does not belong to this act"),
        ),
    ] {
        assert_eq!(decided(b"finding", input.as_bytes()), Err(expected), "{input}");
    }
}

fn finding_text_bounds() {
    for (field, size, bound) in [("title", 200, 200), ("body", 4096, 4096), ("title", 201, 200), ("body", 4097, 4096)] {
        let title = if field == "title" { "x".repeat(size) } else { "title".into() };
        let body = if field == "body" { "x".repeat(size) } else { "body".into() };
        let input = format!(r#"{{"act":"file","kind":"qa","severity":"low","title":"{title}","body":"{body}"}}"#);
        let decoded = decided(b"finding", input.as_bytes());
        if size <= bound {
            decoded.expect("text at its byte bound decodes");
        } else {
            assert_eq!(
                decoded,
                Err(Problem::Range(if field == "title" {
                    b"title: 1 to 200 UTF-8 bytes, no control characters"
                } else {
                    b"body: at most 4,096 UTF-8 bytes"
                }))
            );
        }
    }
}

fn finding_forms() {
    let schema = crate::json::parse(crate::finding::SPEC.schema).unwrap();
    let properties = schema.required(b"properties").unwrap();
    assert_eq!(properties.required(b"act").unwrap().required(b"enum").unwrap().array(b"enum").unwrap().len(), 13);
    for field in [
        b"kind".as_slice(),
        b"severity",
        b"area",
        b"title",
        b"body",
        b"number",
        b"why",
        b"proof",
        b"proof_why",
        b"until",
        b"goal",
        b"reason",
        b"state",
        b"mine",
        b"numbers",
        b"words",
        b"way",
        b"commit",
    ] {
        assert!(properties.field(field).unwrap().is_some());
    }
    let whole = crate::json::parse(crate::finding::SPEC.whole()).unwrap();
    let whole_properties = whole.required(b"properties").unwrap();
    for field in
        [b"answered".as_slice(), b"question", b"choices", b"context", b"noun", b"phrase", b"repair", b"because"]
    {
        assert!(properties.field(field).unwrap().is_none());
        assert!(whole_properties.field(field).unwrap().is_some());
    }
}
#[test]
#[expect(clippy::disallowed_types, reason = "JSON fixtures exercise byte and line bounds")]
fn finding_defer_checks_its_condition_and_words_and_prints_each_until() {
    use f::findings::DeferUntil;
    for (condition, until, text) in [
        (r#"{"answer":43}"#, DeferUntil::Answer { question: 43 }, "the answer to question 43"),
        (r#"{"task":44}"#, DeferUntil::Task { task: 44 }, "task 44 ends"),
    ] {
        let input = format!(r#"{{"act":"defer","number":12,"why":"grouping","until":{condition}}}"#);
        assert_eq!(
            decided(b"finding", input.as_bytes()).unwrap().tool,
            engine::Tool::Finding(Call::Defer { number: 12, until, why: b"grouping".as_slice().into() })
        );
        let rendered = answer(&write(Ok(f::FindingDone::Deferred { until, words: b"grouping".as_slice().into() })));
        assert!(!rendered.error());
        assert_eq!(rendered.text(), format!("Deferred finding 3/12 until {text}: grouping.").as_bytes());
    }
    for condition in ["{}", r#"{"at":45,"task":44}"#, r#"{"timer":45}"#, r#"{"task":0}"#, "45"] {
        let input = format!(r#"{{"act":"defer","number":12,"why":"grouping","until":{condition}}}"#);
        assert!(decided(b"finding", input.as_bytes()).is_err(), "{condition}");
    }
    let input = r#"{"act":"defer","number":12,"why":"grouping"}"#;
    assert_eq!(decided(b"finding", input.as_bytes()), Err(Problem::Missing(b"until")));
    for (why, fits) in [
        (String::new(), false),
        ("é".repeat(100), true),
        (format!("{}x", "é".repeat(100)), false),
        (r"two\nlines".into(), false),
        (r"two\u2028lines".into(), false),
    ] {
        let input = format!(r#"{{"act":"defer","number":12,"why":"{why}","until":{{"task":44}}}}"#);
        assert_eq!(decided(b"finding", input.as_bytes()).is_ok(), fits, "{why}");
    }
}

#[test]
fn finding_at_reaches_admission_only_from_kept_deferral_contracts() {
    use crate::tests::{FIRST_CONTRACT_WITHOUT_AT, decoded_for_contract};
    let input = br#"{"act":"defer","number":12,"why":"grouping","until":{"at":45}}"#;
    // v29 removed `at` from the offer; being kept does not restore it.
    for version in 19..FIRST_CONTRACT_WITHOUT_AT {
        let crate::Decoded::Call(call) = decoded_for_contract(version, b"finding", input).unwrap() else {
            panic!("a kept finding defer reaches admission")
        };
        assert_eq!(
            call.tool,
            engine::Tool::Finding(Call::Defer {
                number: 12,
                until: f::findings::DeferUntil::At { at: Wall::from_nanos(45) },
                why: b"grouping".as_slice().into(),
            })
        );
    }
    for version in FIRST_CONTRACT_WITHOUT_AT..=crate::wire::VERSION {
        assert_eq!(decoded_for_contract(version, b"finding", input).unwrap_err(), Problem::Malformed, "v{version}");
    }
}

fn write(result: Result<f::FindingDone, f::FindingRefusal>) -> engine::CallAnswer {
    engine::CallAnswer::Finding(Box::new(Answer::Write(f::FindingReply {
        project: 3,
        number: 12,
        area: Some(b"tests".as_slice().into()),
        result,
        more: Box::default(),
        landing: None,
    })))
}
fn row(number: u32) -> f::FindingRow {
    f::FindingRow {
        number,
        kind: f::FindingKind::Red,
        severity: f::Severity::High,
        area: Some(b"tests".as_slice().into()),
        state: f::FindingState::New,
        title: "boot flaké".as_bytes().into(),
        holder: f::Holder::Task(40),
        at: Wall::from_nanos(19),
        why: Some(b"flake".as_slice().into()),
        hander: Some(f::Filer::Task(39)),
        goal: None,
        reason: None,
        cleared: None,
        no_longer_run: None,
        delivery: None,
        tests: None,
        proof: f::FindingProof::Runs,
        proof_why: None,
        claim: None,
        ask: None,
        proved: None,
    }
}
#[test]
fn finding_answers_use_the_tools_words_and_mark_refusals_as_errors() {
    for (done, expected) in [
        (f::FindingDone::Filed(f::Holder::Task(40)), "Filed finding 3/12; it is task 40's."),
        (f::FindingDone::Handed(f::Holder::Party(7)), "Handed finding 3/12 to area tests; it is party 7's."),
        (f::FindingDone::Handed(f::Holder::Role(0)), "Handed finding 3/12 to area tests; it is role 0's."),
        (f::FindingDone::Routed(40), "Routed finding 3/12 to task 40."),
        (f::FindingDone::Backlog, "Finding 3/12 is in the backlog."),
        (f::FindingDone::Dropped, "Dropped finding 3/12."),
        (f::FindingDone::ProofChanged, "Changed finding 3/12's proof."),
    ] {
        let rendered = answer(&write(Ok(done)));
        assert!(!rendered.error());
        assert_eq!(rendered.text(), expected.as_bytes());
    }
    for (why, expected) in [
        (f::FindingRefusal::NotYours(f::Holder::Task(40)), "finding 3/12 is not yours: its owner is task 40"),
        (f::FindingRefusal::NotYours(f::Holder::Role(0)), "finding 3/12 is not yours: its owner is role 0"),
        (
            f::FindingRefusal::NoArea(Box::new([b"ui".as_slice().into(), b"docs".as_slice().into()])),
            "no area tests in project 3; its areas: ui, docs",
        ),
        (f::FindingRefusal::Full(256), "the project's findings are full: 256 new"),
    ] {
        let rendered = answer(&write(Err(why)));
        assert!(rendered.error());
        assert_eq!(rendered.text(), expected.as_bytes());
    }
    let shown = answer(&engine::CallAnswer::Finding(Box::new(Answer::Show {
        project: 3,
        number: 12,
        finding: Some(Box::new(f::FindingAnswer {
            row: f::FindingRow { goal: Some(99), reason: Some(b"duplicate".as_slice().into()), ..row(12) },
            body: "reproduce é".as_bytes().into(),
            filer: f::Filer::Task(2),
            blame: None,
            outlook: Box::new([]),
            rate: None,
            trials: None,
        })),
    })));
    assert!(!shown.error());
    assert_eq!(shown.text(), "3/12 new red high tests task 40: boot flaké\nproof: runs\nfiler: task 2\nat: 19\nwhy: flake\ngoal: task 99\nreason: duplicate\n\nreproduce é".as_bytes());
}
#[test]
fn a_filing_and_a_change_of_proof_decode_their_proof_and_why_and_show_prints_them() {
    let file = |proof: Option<f::FindingProof>, why: Option<&str>| Call::File {
        kind: f::FindingKind::Qa,
        severity: f::Severity::High,
        area: None,
        title: b"Broken test".as_slice().into(),
        body: b"Try a fresh start".as_slice().into(),
        proof,
        proof_why: match why {
            Some(why) => Some(why.as_bytes().into()),
            None => None,
        },
    };
    let base = r#""act":"file","kind":"qa","severity":"high","title":"Broken test","body":"Try a fresh start""#;
    for (members, expected) in [
        ("", file(None, None)),
        (r#","proof":"test","proof_why":"unneeded""#, file(Some(f::FindingProof::Test), Some("unneeded"))),
        (
            r#","proof":"person","proof_why":"needs a person's eye""#,
            file(Some(f::FindingProof::Person), Some("needs a person's eye")),
        ),
    ] {
        let input = format!("{{{base}{members}}}");
        assert_eq!(decided(b"finding", input.as_bytes()).unwrap().tool, engine::Tool::Finding(expected), "{input}");
    }
    assert_eq!(
        decided(b"finding", br#"{"act":"proof","number":1,"proof":"person","why":"needs a person's eye"}"#)
            .unwrap()
            .tool,
        engine::Tool::Finding(Call::Triage {
            number: 1,
            act: f::Triage::Proof(f::ProofAct {
                proof: f::FindingProof::Person,
                why: b"needs a person's eye".as_slice().into()
            })
        })
    );
    for (proof, why, printed) in [
        (f::FindingProof::Test, None, "proof: test"),
        (f::FindingProof::Person, Some("needs a person's eye"), "proof: person, because needs a person's eye"),
        (f::FindingProof::Test, Some("can automate it"), "proof: test, because can automate it"),
    ] {
        let proof_why = match why {
            Some(why) => Some(why.as_bytes().into()),
            None => None,
        };
        let finding = f::FindingRow { proof, proof_why, ..row(12) };
        let shown = answer(&engine::CallAnswer::Finding(Box::new(Answer::Show {
            project: 3,
            number: 12,
            finding: Some(Box::new(f::FindingAnswer {
                row: finding,
                body: b"reproduce".as_slice().into(),
                filer: f::Filer::Task(2),
                blame: None,
                outlook: Box::new([]),
                rate: None,
                trials: None,
            })),
        })));
        assert!(!shown.error());
        let expected = format!(
            "3/12 new red high tests task 40: boot flaké\n{printed}\nfiler: task 2\nat: 19\nwhy: flake\n\nreproduce"
        );
        assert_eq!(shown.text(), expected.as_bytes());
    }
}
#[test]
fn finding_list_and_show_name_a_tier_no_longer_run() {
    let retired = f::FindingRow { no_longer_run: Some(b"nightly".as_slice().into()), ..row(12) };
    let listed = answer(&engine::CallAnswer::Finding(Box::new(Answer::List(f::Findings {
        reds_owed: 0,
        project: 3,
        rows: Box::new([retired.clone(), row(11)]),
        areas: Box::new([]),
        triager: None,
        holder: f::Holder::Task(40),
        cut: false,
        areas_from: None,
        roles_from: None,
    }))));
    assert!(!listed.error());
    assert_eq!(listed.text(), "triager (-, task 40)\n3/12 new red high tests task 40 -: boot flaké · tier nightly, no longer run\n3/11 new red high tests task 40 -: boot flaké".as_bytes());
    let shown = answer(&engine::CallAnswer::Finding(Box::new(Answer::Show {
        project: 3,
        number: 12,
        finding: Some(Box::new(f::FindingAnswer {
            row: retired,
            body: b"reproduce".as_slice().into(),
            filer: f::Filer::Task(2),
            blame: None,
            outlook: Box::new([]),
            rate: None,
            trials: None,
        })),
    })));
    assert!(!shown.error());
    assert_eq!(shown.text(), "3/12 new red high tests task 40: boot flaké\nproof: runs\nfiler: task 2\nat: 19\nwhy: flake\ntier nightly, no longer run\n\nreproduce".as_bytes());
}

fn show_red(blame: Option<f::FindingBlame>, body: &[u8], outlook: &[u8]) -> smith_domain_run::HostAnswer {
    let finding = f::FindingAnswer {
        row: row(12),
        body: body.into(),
        filer: f::Filer::Task(2),
        blame,
        outlook: outlook.into(),
        rate: None,
        trials: None,
    };
    answer(&engine::CallAnswer::Finding(Box::new(Answer::Show {
        project: 3,
        number: 12,
        finding: Some(Box::new(finding)),
    })))
}

#[test]
fn finding_show_separates_the_body_and_outlook() {
    let shown = show_red(None, b"reproduce", b"Repair: you decide\nAttempts: 0 of 2");
    assert!(!shown.error());
    assert!(shown.text().ends_with(b"\n\nreproduce\n\nRepair: you decide\nAttempts: 0 of 2"));
}

#[test]
fn finding_show_distinguishes_current_blame_from_the_filing_body() {
    const CULPRIT: u64 = 91;
    let landing = f::BlamedLanding {
        members: Box::new([]),
        commit: [0xab; 32],
        goals: Box::new([f::BlamedGoal { goal: CULPRIT, milestone: None, person: None }]),
    };
    let moved = f::BlameMove { by: f::Filer::Task(40), why: b"better evidence".as_slice().into() };
    let body = b"Suspected: 2 landings.";
    let shown = show_red(
        Some(f::FindingBlame { strength: f::BlameStrength::Moved, landings: Box::new([landing]), moved: Some(moved) }),
        body,
        b"",
    );
    assert!(!shown.error());
    assert!(
        shown.text().ends_with(
            concat!(
                "\nblame: moved, landing abababababababababababababababababababababababababababababababab: goal 91",
                "\n\nSuspected: 2 landings.",
            )
            .as_bytes()
        )
    );
}

#[test]
fn finding_list_prints_a_named_charter_owner_as_written() {
    let owner = f::settings::AreaOwner::CharterNamed(b"triager".as_slice().into());
    let answer = engine::CallAnswer::Finding(Box::new(Answer::List(f::Findings {
        reds_owed: 0,
        project: 3,
        rows: Box::new([]),
        areas: Box::new([f::AreaRow {
            name: b"tests".as_slice().into(),
            words: b"Suite".as_slice().into(),
            owner: Some(owner.clone()),
            holder: Some(f::Holder::Task(40)),
        }]),
        triager: Some(owner),
        holder: f::Holder::Task(40),
        cut: false,
        areas_from: None,
        roles_from: None,
    })));
    let rendered = crate::answer(&answer);
    assert!(!rendered.error());
    assert_eq!(rendered.text(), b"tests (charter triager, task 40): Suite\ntriager (charter triager, task 40)");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test checks that bounded replies preserve UTF-8")]
fn finding_list_fits_whole_lines_and_counts_every_omitted_entry() {
    let doc = f::Findings {
        reds_owed: 0,
        project: 3,
        rows: Box::new([row(12), row(11), row(10)]),
        areas: Box::new([f::AreaRow {
            name: b"tests".as_slice().into(),
            words: b"Suite".as_slice().into(),
            owner: Some(f::settings::AreaOwner::Charter(13)),
            holder: Some(f::Holder::Task(40)),
        }]),
        triager: Some(f::settings::AreaOwner::Task(40)),
        holder: f::Holder::Task(40),
        cut: false,
        areas_from: None,
        roles_from: None,
    };
    let answer = engine::CallAnswer::Finding(Box::new(Answer::List(doc)));
    let first = "tests (charter 13, task 40): Suite\ntriager (task 40, task 40)\n3/12 new red high tests task 40 -: boot flaké\nand 2 more";
    let rendered = crate::answer_bounded(&answer, u32::try_from(first.len()).unwrap());
    assert!(!rendered.error());
    assert_eq!(rendered.text(), first.as_bytes());
    let whole = crate::answer(&answer);
    assert!(core::str::from_utf8(whole.text()).unwrap().ends_with("3/10 new red high tests task 40 -: boot flaké"));
    for bound in 0..=whole.text().len() {
        let rendered = crate::answer_bounded(&answer, u32::try_from(bound).unwrap());
        assert!(rendered.text().len() <= bound);
        core::str::from_utf8(rendered.text()).expect("bounded answer is UTF-8");
        assert!(!rendered.error());
    }
}

#[test]
#[expect(clippy::disallowed_types, reason = "JSON member fixtures at both sides of their bounds")]
fn escalation_members_take_their_bounds_and_reject_one_past() {
    let choice = "c".repeat(120);
    let choices = format!(r#"["{choice}","b","c","d","e","f"]"#);
    let numbers = "[4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,4294967295]";
    let question = "q".repeat(400);
    let context = "x".repeat(4096);
    let noun = "n".repeat(64);
    let phrase = "p".repeat(180);
    let valid = format!(
        r#"{{"act":"escalate","numbers":{numbers},"question":"{question}","choices":{choices},"context":"{context}","noun":"{noun}","phrase":"{phrase}","repair":5,"because":"class"}}"#
    );
    let engine::Tool::Finding(Call::Triage { number, act: f::Triage::Escalate(act) }) =
        decided(b"finding", valid.as_bytes()).expect("admitted bounds").tool
    else {
        panic!("escalation triage");
    };
    assert_eq!(number, 4);
    assert_eq!(&*act.more, &[5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, u32::MAX]);
    assert_eq!(&*act.question, question.as_bytes());
    assert_eq!(&*act.choices[0], choice.as_bytes());
    assert_eq!(&*act.choices[5], b"f");
    assert_eq!(&*act.context, context.as_bytes());
    assert_eq!(&*act.noun, noun.as_bytes());
    assert_eq!(&*act.phrase, phrase.as_bytes());
    assert_eq!(act.repair, Some(5));
    assert_eq!(act.because, f::Because::Class);
    for (from, to, why) in [
        (question.as_str(), format!("{question}q"), b"question".as_slice()),
        (&question, r"two\nlines".into(), b"question"),
        (&question, String::new(), b"question"),
        (&choices, r#"["one"]"#.into(), b"choices"),
        (&choices, r#"["1","2","3","4","5","6","7"]"#.into(), b"choices"),
        (&choice, format!("{choice}c"), b"choices"),
        (&context, format!("{context}x"), b"context"),
        (&context, r"Some context.\nChoice: not a choice".into(), b"context"),
        (&noun, format!("{noun}n"), b"noun"),
        (&phrase, format!("{phrase}p"), b"phrase"),
        (r#""repair":5"#, r#""repair":6"#.into(), b"repair"),
        ("class", "other".into(), b"because: class or decision"),
    ] {
        let input = valid.replace(from, &to);
        assert_eq!(decided(b"finding", input.as_bytes()), Err(Problem::Range(why)));
    }
    let min = br#"{"act":"escalate","numbers":[1],"question":"?","choices":["a","b"],"noun":"x","because":"decision"}"#;
    let engine::Tool::Finding(Call::Triage { act: f::Triage::Escalate(act), .. }) =
        decided(b"finding", min).expect("minimal escalation").tool
    else {
        panic!("escalation triage");
    };
    assert!(act.context.is_empty());
    assert!(act.phrase.is_empty());
    assert_eq!(act.repair, None);
    assert_eq!(act.because, f::Because::Decision);
}

#[test]
fn repair_reads_the_number_of_the_answered_question() {
    let input = br#"{"act":"repair","numbers":[4],"words":"fix","answered":99}"#;
    let engine::Tool::Finding(Call::Triage { act: f::Triage::Repair(act), .. }) =
        decided(b"finding", input).expect("answered repair").tool
    else {
        panic!("repair triage");
    };
    assert_eq!(act.answered, Some(99));
}

#[test]
fn finding_tool_list_names_a_file_area_without_an_owner() {
    let answer = engine::CallAnswer::Finding(Box::new(Answer::List(f::Findings {
        reds_owed: 0,
        project: 3,
        rows: Box::default(),
        areas: Box::new([f::AreaRow {
            name: b"store".as_slice().into(),
            words: b"The store".as_slice().into(),
            owner: None,
            holder: None,
        }]),
        triager: None,
        holder: f::Holder::Role(0),
        cut: false,
        areas_from: Some(f::AreaRevision { number: 7, commit: [0xab; 32] }),
        roles_from: None,
    })));
    let rendered = crate::answer(&answer);
    assert!(!rendered.error());
    assert_eq!(
        rendered.text(),
        b"areas from .temper/areas.toml at abababababab\nstore no owner: The store\ntriager (-, role 0)"
    );
}

#[test]
#[expect(clippy::disallowed_macros, clippy::disallowed_methods, reason = "whole rendered lines are checked as UTF-8")]
fn finding_show_and_list_print_every_delivery_state() {
    use f::findings::{DeferUntil, HoldingState};
    let held = |state, raised| {
        Some(f::Delivery::Held(f::HoldingView {
            task: 17817,
            generation: 2,
            since: Wall::from_nanos(10),
            state,
            raised,
        }))
    };
    let deferred =
        |until| held(HoldingState::Deferred { until, words: b"grouping with 2/162".as_slice().into() }, false);
    for (delivery, short, holding_line) in [
        (held(HoldingState::Delivered, false), "unheard", "\nholding: task 17817, generation 2, unheard since 10"),
        (
            held(HoldingState::Delivered, true),
            "unheard",
            "\nholding: task 17817, generation 2, unheard since 10, raised to the project's owners",
        ),
        (held(HoldingState::Blocked, false), "blocked", "\nholding: task 17817, generation 2, blocked since 10"),
        (
            held(HoldingState::Blocked, true),
            "blocked",
            "\nholding: task 17817, generation 2, blocked since 10, raised to the project's owners",
        ),
        (
            held(HoldingState::Heard { attempt: 3, at: Wall::from_nanos(20) }, false),
            "owed",
            "\nholding: task 17817, generation 2, owed: heard by attempt 3 at 20",
        ),
        (
            deferred(DeferUntil::Answer { question: 41 }),
            "deferred until the answer to question 41",
            "\nholding: task 17817, generation 2, deferred until the answer to question 41, because grouping with 2/162",
        ),
        (
            deferred(DeferUntil::Task { task: 57 }),
            "deferred until task 57 ends",
            "\nholding: task 17817, generation 2, deferred until task 57 ends, because grouping with 2/162",
        ),
        (
            deferred(DeferUntil::At { at: Wall::from_nanos(30) }),
            "deferred until Unix-epoch ns 30",
            "\nholding: task 17817, generation 2, deferred until Unix-epoch ns 30, because grouping with 2/162",
        ),
        (held(HoldingState::Settled, false), "settled", "\nholding: task 17817, generation 2, settled"),
        (Some(f::Delivery::Unknown), "delivery unknown", "\nholding: delivery unknown"),
        (None, "-", ""),
    ] {
        let (holder, holder_words) =
            if delivery.is_some() { (f::Holder::Task(17817), "task 17817") } else { (f::Holder::Party(8), "party 8") };
        let row = f::FindingRow {
            holder,
            delivery,
            area: None,
            title: b"Red after landing on main: tier slow".as_slice().into(),
            ..row(174)
        };
        let show = answer(&engine::CallAnswer::Finding(Box::new(Answer::Show {
            project: 2,
            number: 174,
            finding: Some(Box::new(f::FindingAnswer {
                row: row.clone(),
                body: b"reproduce".as_slice().into(),
                filer: f::Filer::Party(8),
                blame: None,
                outlook: Box::new([]),
                rate: None,
                trials: None,
            })),
        })));
        assert!(!show.error());
        let expected = format!(
            "2/174 new red high - {holder_words}: Red after landing on main: tier slow\nproof: runs\nfiler: party 8{holding_line}\nat: 19\nwhy: flake\n\nreproduce"
        );
        assert_eq!(core::str::from_utf8(show.text()).unwrap(), expected);
        let list = answer(&engine::CallAnswer::Finding(Box::new(Answer::List(f::Findings {
            reds_owed: 0,
            project: 2,
            rows: Box::new([row]),
            areas: Box::new([]),
            triager: None,
            holder,
            cut: false,
            areas_from: None,
            roles_from: None,
        }))));
        assert!(!list.error());
        let expected = format!(
            "triager (-, {holder_words})\n2/174 new red high - {holder_words} {short}: Red after landing on main: tier slow"
        );
        assert_eq!(core::str::from_utf8(list.text()).unwrap(), expected);
    }
}

#[test]
fn repair_way_is_optional_and_bounded_in_bytes() {
    for (name, fits) in [("", false), ("goal", true), ("éééééééééééééééé", true), ("ééééééééééééééééx", false)]
    {
        let input = skein_lib::bytes::concat(&[
            br#"{"act":"repair","numbers":[4],"words":"fix","way":""#,
            name.as_bytes(),
            br#""}"#,
        ]);
        let decoded = decided(b"finding", &input);
        if fits {
            let engine::Tool::Finding(Call::Triage { act: f::Triage::Repair(act), .. }) = decoded.unwrap().tool else {
                panic!("a repair")
            };
            assert_eq!(act.way.as_deref(), Some(name.as_bytes()));
        } else {
            assert!(decoded.is_err(), "name outside the byte bounds");
        }
    }
}

#[test]
fn show_names_the_run_and_test_that_proved_a_claim() {
    let shown = |proved: Option<f::FindingProved>| {
        let row = f::FindingRow { state: f::FindingState::Claimed, proved, ..row(12) };
        let finding = f::FindingAnswer {
            row,
            body: "reproduce".as_bytes().into(),
            filer: f::Filer::Task(2),
            blame: None,
            outlook: Box::new([]),
            rate: None,
            trials: None,
        };
        let rendered = answer(&engine::CallAnswer::Finding(Box::new(Answer::Show {
            project: 3,
            number: 12,
            finding: Some(Box::new(finding)),
        })));
        assert!(!rendered.error());
        rendered
    };
    let run = f::ProofEvidence::Run(f::ProvedRun {
        source: b"slow".as_slice().into(),
        run: 2,
        test: b"suite.findings::claimed".as_slice().into(),
    });
    let at = Wall::from_nanos(60_000_000_000);
    let proved = shown(Some(f::FindingProved { claim: 1, at, evidence: run }));
    let line: &[u8] = b"\nproved: by slow run 2, test suite.findings::claimed, at 1970-01-01 00:01\n";
    assert!(skein_lib::bytes::find(proved.text(), line).is_some(), "{:?}", proved.text());
    assert!(skein_lib::bytes::find(shown(None).text(), b"proved:").is_none());
}
