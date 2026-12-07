//! Server next steps retain the shell's read facts, in the tools' MCP arguments.
use super::mcp_calls::assert_printed_calls;
use crate::{root::CallStyle, tests::fixtures as f};
use jig_client::contract as c;
use skein_lib::{List, Wall};

fn assert_words(rendered: &[u8], words: &str) {
    assert_bytes(rendered, words.as_bytes());
}

fn assert_bytes(rendered: &[u8], words: &[u8]) {
    assert!(
        skein_lib::bytes::find(rendered, words).is_some(),
        "missing {} in {}",
        str::from_utf8(words).unwrap(),
        str::from_utf8(rendered).unwrap()
    );
}

#[test]
fn task_offers_and_recovery_keep_the_hold_revision_and_proposal() {
    let mut task = f::held_task(
        f::offered(&[
            c::ActKind::Release,
            c::ActKind::Amend,
            c::ActKind::Accept,
            c::ActKind::LeaveHeld,
            c::ActKind::Adopt,
        ]),
        c::HoldCategory::Placed { hold: 12 },
    );
    task.spec_revision.value = 7;
    task.proposals = List::from_boxed(Box::new([c::ProposalKey { proposer: c::Proposer::Task(19), number: 12 }]));
    task.hold.as_mut().unwrap().placed = Some(c::PlacedHold {
        number: 12,
        owner: c::HoldOwner::Party { person: f::PARTY },
        scope: c::HoldScope::Subtree { task: 41 },
        mode: c::HoldMode::Stop,
        reason: b"parked".as_slice().into(),
        placed_at: f::DECIDED_AT,
        revision: c::Revision { value: 3 },
        lifted: false,
        may_lift: true,
    });
    task.run_wait = Some(c::TaskRunWait::Credential);
    task.unread = List::from_boxed(Box::new([c::UnreadWords {
        message: 80,
        by: c::Requester::Person(f::PARTY),
        at: Wall::EPOCH,
        seen: false,
        head: c::Text::new(b"And keep the old route for".as_slice().into(), 256).expect("message head"),
        bytes: 300,
    }]));
    for style in [CallStyle::Shell, CallStyle::Mcp] {
        let (mut root, call) = f::read_call_with_style(f::TASK_CALL, style);
        root.serve(call, f::task_result(task.clone()));
        let answer = root.answer(call).expect("task document");
        assert_eq!(answer.status, 0);
        let rendered = &answer.stdout;
        match style {
            CallStyle::Shell => {
                for line in [
                    "way out: resolve the reason, then task release 41 --hold 9; or cancel it: task cancel 41 REASON",
                    "acts:\n  task release 41 --hold 9 --key KEY\n  hold lift 12 --rev 3 --with-tasks",
                    "task amend 41 --rev 7 CHANGE... REASON --key KEY",
                    "proposal decide t19/12 accept --key KEY",
                    "task decide 41 --hold 9 leave REASON --key KEY",
                    "repository adopt --project 1 --owner OWNER --name REPOSITORY --landing BRANCH --key KEY",
                    "credential from its forge: forge list",
                    "300 bytes; task activity 41 prints them whole",
                ] {
                    assert_words(rendered, line);
                }
            }
            CallStyle::Mcp => {
                for line in [
                    r#"way out: resolve the reason, then act {"tool":"task release","arguments":{"task":41,"hold":9,"key":"KEY"}}; or cancel it: act {"tool":"task cancel","arguments":{"task":41,"reason":"REASON","key":"KEY"}}"#,
                    r#"  act {"tool":"task release","arguments":{"task":41,"hold":9,"key":"KEY"}}"#,
                    r#"  act {"tool":"hold lift","arguments":{"hold":12,"rev":3,"with_tasks":true,"key":"KEY"}}"#,
                    r#"  act {"tool":"task amend","arguments":{"task":41,"rev":7,"reason":"REASON","title":"TITLE","key":"KEY"}}"#,
                    r#"  act {"tool":"proposal decide","arguments":{"proposal":"t19/12","outcome":"accept","key":"KEY"}}"#,
                    r#"  act {"tool":"task decide","arguments":{"task":41,"hold":9,"outcome":"leave","reason":"REASON","key":"KEY"}}"#,
                    r#"  act {"tool":"repository adopt","arguments":{"project":1,"owner":"OWNER","name":"REPOSITORY","landing":"BRANCH","key":"KEY"}}"#,
                    r#"credential from its forge: read {"tool":"forge list","arguments":{}}"#,
                    r#"300 bytes; read {"tool":"task activity","arguments":{"task":41}} prints them whole"#,
                ] {
                    assert_words(rendered, line);
                }
                assert_printed_calls(rendered, 10);
            }
        }
    }
}

#[test]
fn refusal_follow_ups_use_the_same_typed_call_in_text_and_json() {
    let mut person = f::person_document();
    person.contract = c::TaskContractDocument::Report { words: 4 };
    for json in [false, true] {
        let (mut root, call) = start(&["task", "answer", "41", "--rev", "7", "1", "blue"], json);
        root.serve(call, c::ReadResult::Value(c::ReadValue::PersonTask(Box::new(person.clone()))));
        refusal(
            &mut root,
            call,
            c::Refusal::Limit { which: c::Limit::Admission { which: c::AdmissionLimit::Contract } },
            FollowUp {
                field: "answer_instead",
                label: "answer instead: ",
                call: r#"act {"tool":"task answer","arguments":{"task":41,"rev":7,"text":"TEXT","key":"KEY"}}"#,
            },
            json,
        );

        let mut approval = person.clone();
        approval.contract = c::TaskContractDocument::Approval {
            state: Box::new([]),
            part: c::Part { connector: 1, kind: c::PartKind::Resource, key: c::PartKey::Number(0) },
        };
        let (mut root, call) = start(&["task", "answer", "41", "--rev", "7", "1", "blue"], json);
        root.serve(call, c::ReadResult::Value(c::ReadValue::PersonTask(Box::new(approval))));
        refusal(
            &mut root,
            call,
            c::Refusal::Limit { which: c::Limit::Admission { which: c::AdmissionLimit::Contract } },
            FollowUp {
                field: "answer_instead",
                label: "answer instead: ",
                call: r#"act {"tool":"task answer","arguments":{"task":41,"rev":7,"approve":"STATE","text":"TEXT","key":"KEY"}}"#,
            },
            json,
        );

        let (mut root, call) = start(f::MESSAGE_CALL, json);
        root.serve(call, f::task_result(f::offered(&[c::ActKind::Message])));
        refusal(
            &mut root,
            call,
            c::Refusal::Moved { now: c::Revision { value: 11 }, what: c::Moved::Spec },
            FollowUp {
                field: "read_again",
                label: "read again: ",
                call: r#"read {"tool":"task show","arguments":{"task":41}}"#,
            },
            json,
        );

        let (mut root, call) = start(&["task", "measure", "41", "--hold", "2"], json);
        root.serve(call, f::task_result(f::held_task(f::offered(&[]), c::HoldCategory::Stopped)));
        refusal(
            &mut root,
            call,
            c::Refusal::NotOffered,
            FollowUp {
                field: "next",
                label: "use instead: ",
                call: r#"act {"tool":"task release","arguments":{"task":41,"hold":9,"key":"KEY"}}"#,
            },
            json,
        );
    }
}

struct FollowUp {
    field: &'static str,
    label: &'static str,
    call: &'static str,
}

fn start(words: &[&str], json: bool) -> (f::Harness, u32) {
    let mut args = List::with_capacity(u32::try_from(words.len().checked_add(1).unwrap()).unwrap());
    for word in words {
        args.push(*word).expect("command argument");
    }
    if json {
        args.push("--json").expect("JSON flag");
    }
    f::read_call_with_style(args.as_slice(), CallStyle::Mcp)
}

fn refusal(root: &mut f::Harness, call: u32, refusal: c::Refusal, expected: FollowUp, json: bool) {
    root.answered(call, c::Answer::Refused { refusal, at: None });
    let answer = root.answer(call).expect("refused by the engine");
    assert_eq!(answer.status, 2);
    if json {
        let record: serde_json::Value = serde_json::from_slice(&answer.stderr).expect("refusal record");
        assert_eq!(record[expected.field], expected.call);
    } else {
        assert_bytes(&answer.stderr, &skein_lib::bytes::concat(&[expected.label.as_bytes(), expected.call.as_bytes()]));
    }
    assert_printed_calls(&answer.stderr, 1);
}

#[test]
fn person_task_calls_keep_the_task_and_answer_revision() {
    let mut person = f::person_document();
    person.contract = c::TaskContractDocument::Report { words: 4 };
    let mut task = f::goal(f::TASK, c::WaitsOn::Nothing);
    task.chip.phase = person.task.phase;
    task.person_revision = Some(person.revision);
    task.acts.clear();
    let (mut root, call) = start(f::TASK_CALL, false);
    root.serve(call, f::task_result(task));
    root.serve(call, c::ReadResult::Value(c::ReadValue::PersonTask(Box::new(person))));
    let answer = root.answer(call).expect("person task document");
    assert_eq!(answer.status, 0);
    for line in [
        r#"  act {"tool":"task answer","arguments":{"task":41,"rev":7,"text":"TEXT","key":"KEY"}}"#,
        r#"  act {"tool":"task take","arguments":{"task":41,"key":"KEY"}}"#,
        r#"  act {"tool":"task hand-back","arguments":{"task":41,"key":"KEY"}}"#,
    ] {
        assert_words(&answer.stdout, line);
    }
    assert_printed_calls(&answer.stdout, 3);
}

fn program_accounts() -> c::Accounts {
    let mut accounts = f::accounts();
    accounts.accounts.get_mut(0).expect("account").sources.get_mut(0).expect("program source").kind =
        c::AccountKind::Program;
    accounts
}

#[test]
fn account_acts_and_the_settling_read_print_as_mcp_calls() {
    const SETTLED: &str = r#"read {"tool":"account list","arguments":{"until":"settled"}}"#;
    let (mut root, call) = start(&["account", "list"], false);
    f::deliver_accounts(&mut root, program_accounts());
    let answer = root.answer(call).expect("account list");
    assert_eq!(answer.status, 0);
    for line in [
        r#"verify: act {"tool":"account verify","arguments":{"account":43,"source":"program","key":"KEY"}}"#,
        r#"forget: act {"tool":"account forget","arguments":{"account":43,"key":"KEY"}}"#,
    ] {
        assert_words(&answer.stdout, line);
    }
    assert_printed_calls(&answer.stdout, 2);

    for json in [false, true] {
        let (mut root, call) = start(&["account", "verify", "43"], json);
        f::deliver_accounts(&mut root, program_accounts());
        root.done(call, c::Outcome::Document(c::DocumentOutcome::AccountChanged));
        let answer = root.answer(call).expect("asked the hosts to verify the program");
        assert_eq!(answer.status, 0);
        if json {
            let record: serde_json::Value = serde_json::from_slice(&answer.stdout).expect("account answer");
            assert_eq!(record["next"], SETTLED);
        } else {
            assert_bytes(&answer.stdout, &skein_lib::bytes::concat(&[b"asked\n", SETTLED.as_bytes(), b"\n"]));
        }
        assert_printed_calls(&answer.stdout, 1);
    }
}

#[test]
fn rules_ceiling_refusals_offer_help_for_settings_apply() {
    for (dimension, label) in [
        (c::CeilingDimension::PeriodSpend, "raise the rules first with "),
        (c::CeilingDimension::Spend, "raise the rules with "),
    ] {
        let (mut root, call) = start(&["project", "fund", "1", "10.00", "--key", "fund"], false);
        refusal(
            &mut root,
            call,
            c::Refusal::Authority {
                lacking: c::Lacking::Ceiling {
                    holder: c::CeilingHolder::Rules,
                    dimension,
                    value: Some(500),
                    asked: None,
                },
                proposable: None,
            },
            FollowUp { field: "unused", label, call: r#"help {"tool":"settings apply"}"# },
            false,
        );
    }
}

#[test]
fn a_cut_question_offers_the_matching_read_and_numbered_answer() {
    const READ_WHOLE: &str = r#"read {"tool":"task activity","arguments":{"task":41}}"#;
    for json in [false, true] {
        let (mut root, call) = start(&["inbox", "--kind", "questions"], json);
        root.serve(call, f::inbox_rows(c::InboxReadGroup::Needs, 1, false));
        let task = f::goal(f::TASK, c::WaitsOn::Nothing);
        let mut words = f::document_text(b"The plan continues");
        words.cut = true;
        root.serve(
            call,
            c::ReadResult::Value(c::ReadValue::Question(Box::new(c::Question {
                task: task.chip,
                message: 2,
                from: Some(c::Requester::Task(42)),
                words,
                since: Wall::EPOCH,
                acts: List::with_capacity(0),
                ending: None,
            }))),
        );
        let answer = root.answer(call).expect("question printed");
        assert_eq!(answer.status, 0);
        if json {
            let record: serde_json::Value = serde_json::from_slice(&answer.stdout).expect("inbox record");
            assert_eq!(record["questions"][0]["read_whole"], READ_WHOLE);
        } else {
            assert_bytes(&answer.stdout, &skein_lib::bytes::concat(&[b"read whole: ", READ_WHOLE.as_bytes(), b"\n"]));
            assert_words(
                &answer.stdout,
                r#"answer: act {"tool":"task answer","arguments":{"task":41,"question":2,"text":"TEXT","key":"KEY"}}"#,
            );
        }
        assert_printed_calls(&answer.stdout, if json { 1 } else { 2 });
    }
}

#[test]
fn an_offered_withdrawal_names_the_same_proposal_and_project() {
    let (mut root, call) = start(&["proposal", "show", "p73/17"], false);
    let proposal = f::proposal(c::Proposer::Party(f::PARTY), &[c::ActKind::Withdraw]);
    root.serve(call, c::ReadResult::Value(proposal));
    let answer = root.answer(call).expect("shown proposal");
    assert_eq!(answer.status, 0);
    assert_words(&answer.stdout, "acts:\n");
    assert_words(
        &answer.stdout,
        r#"  act {"tool":"proposal withdraw","arguments":{"proposal":"p73/17","project":1,"key":"KEY"}}"#,
    );
    assert_printed_calls(&answer.stdout, 1);
}
