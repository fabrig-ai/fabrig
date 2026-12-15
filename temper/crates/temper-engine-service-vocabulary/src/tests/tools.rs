use jig_domain_core::{self as core, notes, tasks};
use jig_domain_host as host;
use skein_lib::{ReplyTo, Token};
use smith_channel::Record;
use temper_engine_domain as root;

const TO: ReplyTo = ReplyTo::new(Token::new(9));
fn call(activation: u64, tool: &[u8], input: &[u8]) -> host::LinkUp {
    let name = smith_channel::CallName { activation, completion: 2, position: 1 };
    let name = name.encode(&smith_channel::CEILINGS).expect("fixed call name");
    host::LinkUp::Call {
        contract: 1,
        run: Token::new(3),
        attempt: Token::new(activation),
        call: name,
        tool: tool.into(),
        input: input.into(),
        writes: false,
        deadline: skein_lib::Duration::from_secs(1),
    }
}
fn decode(attempt: u64, mut up: host::LinkUp) -> root::IncomingCall {
    let host::LinkUp::Call { attempt: prior, .. } = &mut up else { panic!("fixture call") };
    *prior = Token::new(attempt);
    crate::tools::decode_configured(up, &[], &[], &[], &stock_limits(), None)
}
#[test]
fn release_decodes_to_a_run_operation() {
    let event = decode(7, call(7, b"release", br#"{"target":5,"revision":1}"#));
    assert_eq!((event.run.raw(), event.attempt.raw()), (3, 7));
    let root::CallInput::Jig {
        decoded: core::engine::host::Decoded::Act { completion, position, op, carrying: None },
        ..
    } = event.decoded
    else {
        panic!("decoded call: {:?}", event.decoded)
    };
    assert_eq!((completion, position), (2, 1));
    assert_eq!(*op, jig_domain_contract::ops::Op::Release { task: 5, revision: 1, again: None });
}
#[test]
fn a_call_of_another_activation_is_answered_an_error() {
    let event = decode(8, call(7, b"release", br#"{"target":5,"revision":1}"#));
    let root::CallInput::Answered(answer) = event.decoded else { panic!("rendered error") };
    assert_eq!((event.run.raw(), event.attempt.raw()), (3, 8));
    assert_eq!(answer, core::SettledAnswer::Host { error: true, body: b"malformed host call".as_slice().into() });
}
#[test]
fn the_largest_smith_call_name_fits_the_documentation_allowance() {
    let name = smith_channel::CallName { activation: u64::MAX, completion: u32::MAX, position: u32::MAX };
    let encoded = name.encode(&smith_channel::CEILINGS).expect("fixed call name");
    assert_eq!(encoded.len(), 16);
    assert!(encoded.len() <= usize::try_from(temper_engine_smith::CALL_NAME_BYTES).unwrap());
    let mut reader = skein_lib::Reader::new(&encoded);
    assert_eq!(smith_channel::CallName::decode(&smith_channel::CEILINGS, &mut reader).unwrap(), name);
    assert!(reader.is_empty());
}
#[test]
fn a_decided_answer_is_rendered_as_smiths_text() {
    let event = crate::tools::render(
        TO,
        &root::CallAnswer::NoteWritten {
            name: 4,
            revision: 2,
            lines: 3,
            added: 2,
            removed: 1,
            first: 2,
            recorded: Box::new([]),
            unknown: Box::new([]),
        },
        b"note",
        1024,
        temper_engine_smith::ForgeReadBounds::STOCK,
    );
    let root::Event::Worker(root::WorkerInput::RenderedHostCall { to, answer }) = event else {
        panic!("rendered answer")
    };
    assert_eq!(to, TO);
    assert_eq!(
        answer,
        core::SettledAnswer::Host {
            error: false,
            body: "Note 4 revision 2 written · +2 −1 · line 2 · 3 lines".as_bytes().into()
        }
    );
}
#[test]
fn a_result_that_does_not_decode_fails_its_attempt_invalid() {
    let version = smith_charter::wire::VERSION.to_be_bytes();
    for (bytes, reason) in [
        (b"".as_slice(), b"the record does not decode at RunResult (version): short".as_slice()),
        (b"not a result", b"the record does not decode at RunResult (version): version"),
        (&[0, 0, 0, 99], b"the record does not decode at RunResult (version): version"),
        (version.as_slice(), b"the record does not decode at Form (tag): short"),
    ] {
        let end = crate::tools::result(bytes, None);
        assert_eq!(end, tasks::End::FailedWithReason { class: tasks::Class::Invalid, reason: reason.into() });
    }
}

#[test]
fn a_result_with_incompatible_parts_says_what_it_carries() {
    use smith_charter::{Form, Record, RunResult};

    for (form, text, reason) in [
        (Form::Change, b"change words".as_slice(), b"a change result carries text".as_slice()),
        (Form::Verdict, b"".as_slice(), b"a verdict result carries no label".as_slice()),
    ] {
        let record = RunResult {
            form,
            label: None,
            text: text.into(),
            fields: skein_lib::List::with_capacity(0),
            items: skein_lib::List::with_capacity(0),
        };
        let bytes = record.encode(&smith_charter::CEILINGS).expect("the codec accepts this record shape");
        let end = crate::tools::result(&bytes, None);
        assert_eq!(end, tasks::End::FailedWithReason { class: tasks::Class::Invalid, reason: reason.into() });
    }
}

#[test]
fn each_invalid_call_names_its_problem() {
    let oversized = skein_lib::bytes::zeroed(smith_domain_run::HostInput::CAPACITY + 1);
    for (input, expected) in [
        (b"[]".as_slice(), b"malformed host call".as_slice()),
        (b"{broken}", b"malformed host call"),
        (b"{}", b"host call member missing: target"),
        (br#"{"target":"five"}"#, b"host call member of wrong type: target"),
        (br#"{"target":0}"#, b"host call out of range: target"),
        (oversized.as_ref(), b"host call too large"),
    ] {
        let event = decode(7, call(7, b"release", input));
        let root::CallInput::Answered(answer) = event.decoded else { panic!("invalid input {input:?}") };
        assert_eq!(answer, core::SettledAnswer::Host { error: true, body: expected.into() }, "{input:?}");
    }
}
#[test]
fn red_wrong_shapes_are_errors_at_decode_naming_the_member() {
    for (input, expected) in [
        (
            r#"{"act":"end","key":"test a::t x","why":"fixed","at":"…"}"#.as_bytes(),
            b"red: member at does not belong to this act".as_slice(),
        ),
        (br#"{"act":"list","why":"fixed"}"#, b"red: member why does not belong to this act"),
        (br#"{"act":"list","strange":"x"}"#, b"red: member strange does not belong to this act"),
        (br#"{"act":"end","key":"k"}"#, b"host call member missing: why"),
        (
            br#"{"act":"record","key":"k","at":"bad","why":"w"}"#,
            b"host call out of range: red: at must be 40 or 64 lowercase hexadecimal digits",
        ),
    ] {
        let mut called = call(7, b"red", input);
        let host::LinkUp::Call { contract, .. } = &mut called else { panic!("fixture call") };
        *contract = temper_engine_smith::wire::VERSION;
        let event = decode(7, called);
        let root::CallInput::Answered(answer) = event.decoded else { panic!("refused at decode") };
        assert_eq!(answer, core::SettledAnswer::Host { error: true, body: expected.into() });
    }
}
#[test]
fn a_report_result_keeps_its_words() {
    let report = smith_domain_run::outcome::Declared::Report(smith_domain_run::outcome::Report {
        text: b"finished".as_slice().into(),
        fields: Box::new([]),
    });
    let bytes = smith_protocol_channel::encode_result(&report, &smith_charter::CEILINGS).unwrap();
    let end = crate::tools::result(&bytes, None);

    assert_eq!(
        end,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"finished".as_slice().into() },
            cancel_delegates: false,
        }
    );
}
#[test]
fn a_change_result_without_settled_resource_is_invalid() {
    let change =
        smith_domain_run::outcome::Declared::Change(smith_domain_run::outcome::Change { fields: Box::new([]) });
    let bytes = smith_protocol_channel::encode_result(&change, &smith_charter::CEILINGS).unwrap();
    let end = crate::tools::result(&bytes, None);
    assert_eq!(
        end,
        tasks::End::FailedWithReason {
            class: tasks::Class::Invalid,
            reason: b"it does not translate: the change has no settled resource".as_slice().into(),
        }
    );
}

#[test]
fn a_change_result_keeps_the_settled_resource() {
    let change = smith_domain_run::outcome::Declared::Change(smith_domain_run::outcome::Change {
        fields: Box::new([
            smith_domain_run::outcome::Field { name: b"title".as_slice().into(), value: b"Change".as_slice().into() },
            smith_domain_run::outcome::Field { name: b"body".as_slice().into(), value: b"Changed".as_slice().into() },
        ]),
    });
    let bytes = smith_protocol_channel::encode_result(&change, &smith_charter::CEILINGS).unwrap();
    let resource = temper_engine_smith::ChangeResource { connector: 1, kind: 2, resource: 42 };
    let end = crate::tools::result(&bytes, Some(resource));

    assert_eq!(
        end,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: tasks::ChangeTitle::new(b"Change".as_slice().into()),
                connector: 1,
                kind: 2,
                resource: 42,
                words: b"Changed".as_slice().into(),
            },
            cancel_delegates: false,
        }
    );
}
#[test]
fn each_settled_delivery_becomes_the_hubs_answer() {
    for (outcome, error, text) in [
        (core::DeliveryOutcome::Delivered, false, b"delivered: evidence".as_slice()),
        (core::DeliveryOutcome::Nothing, false, b"nothing to deliver: evidence"),
        (core::DeliveryOutcome::Stale, true, b"stale delivery: evidence"),
        (core::DeliveryOutcome::Refused, true, b"delivery refused: evidence"),
        (core::DeliveryOutcome::Invalid, true, b"invalid delivery: evidence"),
        (core::DeliveryOutcome::Failed, true, b"delivery failed: evidence"),
    ] {
        let answer =
            crate::tools::settled(core::SettledAnswer::Delivery { outcome, evidence: b"evidence".as_slice().into() });
        assert_eq!(answer, host::Relayed::Answer { error, text: text.into() }, "{outcome:?}");
    }
}

#[test]
fn a_flat_forge_read_error_names_its_missing_member() {
    for (tool, input, expected) in [
        (
            b"settings".as_slice(),
            br#"{"setting":{"kind":"landing-rule"}}"#.as_slice(),
            b"landing-rule needs number; read the inventory and name what it lists".as_slice(),
        ),
        (
            b"settings",
            br#"{"setting":{"kind":"project-triager"}}"#,
            b"project-triager needs project; read the inventory and name what it lists",
        ),
        (b"read_branch".as_slice(), b"{}".as_slice(), b"host call member missing: branch".as_slice()),
        (b"read_branch", br#"{"branch":1}"#, b"host call member of wrong type: branch"),
        (b"read_reviews", br#"{"number":1,"page":0}"#, b"host call out of range: page"),
        (
            b"change",
            br#"{"landing":"goal","changes":[{"words":"a"}]}"#,
            b"host call member belongs in each change, not beside changes: landing",
        ),
    ] {
        let event = decode(7, call(7, tool, input));
        let root::CallInput::Answered(answer) = event.decoded else {
            panic!("read error");
        };
        assert_eq!(answer, core::SettledAnswer::Host { error: true, body: expected.into() });
    }
}

#[test]
fn a_denied_release_retains_its_family_when_rendered_for_the_host() {
    use jig_domain_authority::{Answer, Finding};
    let denied = root::CallAnswer::ToolDenied {
        answer: Answer::Refuse,
        findings: Box::new([Finding::Tool, Finding::Tool, Finding::Tool]),
    };
    let event = crate::tools::render(TO, &denied, b"release", 1024, temper_engine_smith::ForgeReadBounds::STOCK);
    let root::Event::Worker(root::WorkerInput::RenderedHostCall { to, answer }) = event else {
        panic!("rendered refusal")
    };
    assert_eq!(to, TO);
    assert_eq!(
        answer,
        core::SettledAnswer::Host { error: true, body: b"Authority refused: tool family control".as_slice().into() }
    );
}

#[test]
fn an_abbreviated_commit_read_explains_the_full_identifier_and_review_head() {
    for (tool, input) in [
        (b"read_file".as_slice(), br#"{"head":"f471720","path":"README.md"}"#.as_slice()),
        (b"read_compare", br#"{"before":"f471720","after":"f471720"}"#),
    ] {
        let event = decode(7, call(7, tool, input));
        let root::CallInput::Answered(core::SettledAnswer::Host { error, body }) = event.decoded else {
            panic!("read refusal")
        };
        assert!(error);
        assert_eq!(body.as_ref(), b"expected a full commit identifier (40 or 64 lowercase hexadecimal digits); use the full head from the review brief");
    }
}

fn stock_limits() -> root::Limits {
    crate::limits::engine_candidate(&jig_protocol_config_fixtures::small(), &crate::limits::stock())
}

fn current_call(tool: &[u8], input: &[u8]) -> host::LinkUp {
    let mut up = call(7, tool, input);
    let host::LinkUp::Call { contract, .. } = &mut up else { panic!("fixture call") };
    *contract = temper_engine_smith::wire::VERSION;
    up
}

#[test]
fn stateless_calls_decode_to_run_operations() {
    use jig_domain_contract::ops::{
        Op, Proposed,
        party::{EscalationDecision, ProposalDecision, Proposer},
    };
    use tasks::{MessageKind, ProposalAction, SubscriptionKind};

    let reason: &[u8] = b"Ready";
    let rows: &[(&[u8], &[u8], Op)] = &[
        (b"message", br#"{"target":5,"form":"question","words":"Ready"}"#,
            Op::Message { task: 5, kind: MessageKind::Question, words: reason.into() }),
        (b"introduce", br#"{"left":5,"right":6}"#, Op::Introduce { left: 5, right: 6 }),
        (b"mark_read", br#"{"messages":[9,3]}"#, Op::MarkRead { messages: Box::new([9, 3]) }),
        (b"cancel", br#"{"target":5,"reason":"Ready"}"#, Op::Cancel { task: 5, reason: reason.into(), grace: None }),
        (b"release", br#"{"target":5,"revision":8,"again":false}"#, Op::Release { task: 5, revision: 8, again: Some(false) }),
        (b"decide", br#"{"proposer":3,"proposal":4,"decision":"accept"}"#,
            Op::DecideProposal { proposer: Proposer::Task(3), proposal: 4, decision: ProposalDecision::Accept, running: None }),
        (b"decide_escalation", br#"{"task":5,"revision":8,"decision":"reject","reason":"Ready"}"#,
            Op::DecideEscalation { task: 5, revision: 8, decision: EscalationDecision::Reject { reason: reason.into() } }),
        (b"withdraw", br#"{"proposal":4}"#, Op::Withdraw { proposal: 4 }),
        (b"propose", br#"{"action":"release","task":5,"hold":6,"revision":8,"reason":"Ready","as_holder":true}"#,
            Op::Propose { proposed: Proposed::Task(ProposalAction::ReleasePlaced { task: 5, hold: 6, revision: 8 }), reason: reason.into(), as_holder: true }),
        (b"propose", br#"{"action":"amend","task":5,"revision":8,"reason":"Ready","amendment":{"reason":"Edit"}}"#,
            Op::Propose {
                proposed: Proposed::Task(ProposalAction::Amend { task: 5, revision: 8, amendment: tasks::Amendment {
                    wake_mark: None,
                    cadence: None,
                    name: None,
                    tracked: None, addressed: None, instructions: None, release: None, spec: None, wake: None,
                    dependencies: None, authority: None, llm: None, reason: b"Edit".as_slice().into(),
                } }), reason: reason.into(), as_holder: false,
            }),
        (b"propose", br#"{"action":"widen","task":5,"reason":"Ready","authority":{"tools":1,"grants":[],"delegation":{"kinds":[],"tasks":0,"depth":0},"budget":{"spend":6},"notes":0}}"#,
            Op::Propose {
                proposed: Proposed::Task(ProposalAction::Widen { task: 5, authority: tasks::Authority {
                    tools: tasks::Tools(1), models: tasks::Models::NONE, grants: Box::new([]),
                    delegation: tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
                    budget: tasks::Budget { spend: 6, deadline: None },
                    notes: tasks::Scopes(0), note_resources: Box::new([]),
                } }), reason: reason.into(), as_holder: false,
            }),
        (b"subscribe", br#"{"kind":"task","target":5,"held":true}"#,
            Op::Subscribe { kind: SubscriptionKind::Task { target: 5, held: true, result: true } }),
        (b"unsubscribe", br#"{"subscription":9}"#, Op::Unsubscribe { subscription: 9 }),
    ];
    for (tool, input, op) in rows {
        assert_operation(tool, input, op);
    }
}

fn assert_operation(tool: &[u8], input: &[u8], expected: &jig_domain_contract::ops::Op) {
    let event = decode(7, current_call(tool, input));
    let root::CallInput::Jig {
        decoded: core::engine::host::Decoded::Act { completion: 2, position: 1, op, carrying: None },
        from: 0,
    } = event.decoded
    else {
        panic!("operation for {:?}: {:?}", tool, event.decoded);
    };
    assert_eq!(op.as_ref(), expected);
}

#[test]
fn note_writes_name_the_records_and_line_range_in_the_operation() {
    use jig_domain_contract::ops::Op;
    let entry = notes::New {
        name: 0,
        scope: notes::Scope::Project { project: 2 },
        description: b"Status".as_slice().into(),
        body: b"Ready".as_slice().into(),
        references: skein_lib::List::with_capacity(0),
        author: notes::Author::Task { task: 0, attempt: 0 },
    };
    assert_operation(
        b"note",
        br#"{"scope":{"kind":"project","project":2},"description":"Status","body":"Ready","records":[3]}"#,
        &Op::Note { entry: entry.clone(), recalled: None, headline: None, records: Box::new([3]) },
    );
    assert_operation(b"note", br#"{"name":7,"recalled":5,"first":2,"remove":1,"join":true,"scope":{"kind":"project","project":2},"description":"Status","body":"Ready","records":[3]}"#,
        &Op::NoteLines { entry: notes::New { name: 7, ..entry }, recalled: 5, range: notes::LineRange { first: 2, remove: 1, join: true }, headline: None, records: Box::new([3]) });
}

#[test]
fn jig_reads_decode_with_their_room_and_render_offset() {
    use core::{
        reads::{Read, Standing, TaskTextField},
        settings::Setting,
    };
    const ROOM: u32 = 512;
    let limits = stock_limits();
    let rows: &[(&[u8], &[u8], Read, u32)] = &[
        (
            b"read_task",
            br#"{"task":5,"field":"result","from":8}"#,
            Read::RelatedTaskText { task: 5, field: TaskTextField::Result, from: 8, room: ROOM },
            0,
        ),
        (b"settings", b"{}", Read::Settings, 0),
        (
            b"settings",
            br#"{"setting":{"kind":"charter","number":2},"from":7}"#,
            Read::Setting { setting: Setting::Charter(2), revision: 0, proposal: None, project: None },
            7,
        ),
        (b"settings", br#"{"revision":5}"#, Read::Revision { number: 5 }, 0),
        (b"settings", br#"{"history":{"before":4}}"#, Read::Revisions { before: Some(4) }, 0),
        (
            b"recall",
            br#"{"kind":"name","name":9,"page":2}"#,
            Read::Recall { by: notes::Recall::Name { name: 9 }, page: 2 },
            0,
        ),
    ];
    for (tool, input, expected, offset) in rows {
        let event = crate::tools::decode_configured(current_call(tool, input), &[], &[], &[], &limits, Some(ROOM));
        let root::CallInput::Jig {
            decoded: core::engine::host::Decoded::Read { completion: 2, position: 1, standing: Standing::Itself, read },
            from,
        } = event.decoded
        else {
            panic!("read for {:?}: {:?}", tool, event.decoded)
        };
        assert_eq!((&read, from), (expected, *offset));
    }
}

#[test]
fn question_route_refusals_name_the_fixed_route() {
    for (tool, input) in [
        (b"change".as_slice(), br#"{"words":"Fix","questions":"none"}"#.as_slice()),
        (b"start", br#"{"batch":[{"words":"Fix","questions":"foreman"}]}"#),
    ] {
        let event = decode(7, current_call(tool, input));
        let root::CallInput::Answered(answer) = event.decoded else { panic!("refused before expansion") };
        assert_eq!(
            answer,
            core::SettledAnswer::Host {
                error: true,
                body: b"questions always go up; host call member refused: questions".as_slice().into(),
            },
        );
    }
}

#[test]
fn calls_that_need_the_application_stay_staged() {
    for (tool, input) in [
        (b"see".as_slice(), br#"{"address":"proposal t3/4"}"#.as_slice()),
        (b"message", br#"{"target":5,"form":"words","words":"Ready"}"#),
        (b"message", br#"{"target":5,"form":"answer","question":3,"words":"Ready"}"#),
        (b"amend", br#"{"target":5,"revision":2,"amendment":{"reason":"Edit"}}"#),
        (b"change", br#"{"words":"Complete the change"}"#),
    ] {
        let event = decode(7, current_call(tool, input));
        let root::CallInput::Tool(body) = event.decoded else { panic!("staged call: {:?}", event.decoded) };
        assert_eq!((body.completion, body.position), (2, 1));
    }
}

#[test]
fn task_read_room_reserves_the_journal_carrier() {
    let mut limits = stock_limits();
    let carrier = u32::try_from(
        core::reads::run_task::answer_carrier_bound(&temper_engine_domain_limits::core_limits(&limits)).unwrap(),
    )
    .unwrap();
    for (bytes, expected) in [(carrier + 8, 8), (carrier - 1, 0)] {
        limits.journal.transcript_bytes = bytes;
        let event = crate::tools::decode_configured(
            current_call(b"read_task", br#"{"task":5}"#),
            &[],
            &[],
            &[],
            &limits,
            Some(2048),
        );
        let root::CallInput::Jig {
            decoded: core::engine::host::Decoded::Read { read: core::reads::Read::RelatedTaskText { room, .. }, .. },
            ..
        } = event.decoded
        else {
            panic!("task read: {:?}", event.decoded)
        };
        assert_eq!(room, expected, "journal text room at {bytes} bytes");
    }
}

#[test]
fn a_runs_measure_decodes_to_a_revisioned_named_act() {
    let event = decode(7, current_call(b"measure", br#"{"target":41,"revision":2}"#));
    let root::CallInput::Jig {
        decoded: core::engine::host::Decoded::Act { completion, position, op, carrying: None },
        ..
    } = event.decoded
    else {
        panic!("measure operation: {:?}", event.decoded)
    };
    let key = core::CallKey { task: event.run.raw(), attempt: event.attempt.raw(), completion, position };
    assert_eq!(key, core::CallKey { task: 3, attempt: 7, completion: 2, position: 1 });
    assert_eq!(*op, jig_domain_contract::ops::Op::Measure { task: 41, revision: 2 });
}

#[test]
fn decoded_reads_acts_and_staged_calls_keep_the_exact_relayed_input() {
    use core::engine::host::Decoded;
    for (tool, input) in [
        (b"read_task".as_slice(), b"  { \"task\" : 5 }\n".as_slice()),
        (b"release", b"\t{ \"target\" : 5 , \"revision\" : 1 } "),
        (b"see", b" { \"address\" : \"proposal t3/4\" } \n"),
    ] {
        let event = decode(7, current_call(tool, input));
        match (tool, event.decoded) {
            (b"read_task", root::CallInput::Jig { decoded: Decoded::Read { .. }, .. })
            | (b"release", root::CallInput::Jig { decoded: Decoded::Act { .. }, .. })
            | (b"see", root::CallInput::Tool(_)) => assert_eq!(event.input.as_ref(), input),
            (tool, decoded) => panic!("expected decoded route for {tool:?}: {decoded:?}"),
        }
    }
}
