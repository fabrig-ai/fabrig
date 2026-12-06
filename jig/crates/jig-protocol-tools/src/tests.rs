use crate::{Decoded, Problem, Why};
use alloc::boxed::Box;
use jig_domain_core_vocabulary as core;
use jig_domain_people::operations as ops;
mod deferrals;
mod fixtures;
mod llm;
mod settings;

#[test]
#[expect(clippy::disallowed_macros, reason = "the test assembles bounded JSON from parameter cases")]
fn amendment_parameter_omission_is_distinct_from_replacement() {
    for (parameters, keep, expected) in [
        ("", true, 0),
        (r#", "parameters":[]"#, false, 0),
        (r#", "parameters":[{"kind":"number","name":14,"value":1}]"#, false, 1),
    ] {
        let input = format!(
            "{{\"target\":3,\"revision\":1,\"amendment\":{{\"spec\":{{\"words\":\"new\"{parameters}}},\"reason\":\"scope\"}}}}"
        );
        let Decoded::Act(ops::Op::Amend { change: ops::Amending::Tasks { amendment, keep_parameters }, .. }) =
            crate::decode(b"amend", input.as_bytes(), &fixtures::LIMITS)
        else {
            panic!("decoded amendment")
        };
        assert_eq!(keep_parameters, keep, "{parameters}");
        let spec = amendment.spec.expect("amended spec");
        assert_eq!(spec.parameters.len(), expected);
        if expected == 1 {
            assert_eq!(spec.parameters.as_ref(), &[jig_domain_tasks::Parameter::Number { name: 14, value: 1 }]);
        }
    }
}

const PROPOSED_NUMBER: u64 = 9;
const TASK_HOLDER: u64 = 3;
const PERSON_HOLDER: u64 = 4;
const FIRST_MADE: u64 = 7;
const SECOND_MADE: u64 = 8;

#[test]
fn a_cancel_call_decodes_to_its_named_action() {
    match crate::decode(b"cancel", fixtures::CANCEL, &fixtures::LIMITS) {
        Decoded::Act(ops::Op::Cancel { task: 3, .. }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}

#[test]
fn a_release_call_decodes_to_its_named_action() {
    match crate::decode(b"release", fixtures::RELEASE, &fixtures::LIMITS) {
        Decoded::Act(ops::Op::Release { task: 3, revision: 1, again: Some(false) }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}

#[test]
fn a_introduce_call_decodes_to_its_named_action() {
    match crate::decode(b"introduce", fixtures::INTRODUCE, &fixtures::LIMITS) {
        Decoded::Act(ops::Op::Introduce { left: 3, right: 4 }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}

#[test]
fn a_decide_call_decodes_to_its_named_action() {
    match crate::decode(b"decide", fixtures::DECIDE, &fixtures::LIMITS) {
        Decoded::Act(ops::Op::DecideProposal { proposer: ops::party::Proposer::Task(3), proposal: 2, .. }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}

#[test]
fn a_withdraw_call_decodes_to_its_named_action() {
    match crate::decode(b"withdraw", fixtures::WITHDRAW, &fixtures::LIMITS) {
        Decoded::Act(ops::Op::Withdraw { proposal: 2 }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}

#[test]
fn agents_have_no_subscription_tools() {
    for (tool, input) in [(b"subscribe".as_slice(), fixtures::SUBSCRIBE), (b"unsubscribe", fixtures::UNSUBSCRIBE)] {
        for declaration in crate::declarations() {
            assert_ne!(declaration.name, tool);
        }
        let Decoded::NotMine = crate::decode(tool, input, &fixtures::LIMITS) else {
            panic!("a subscription tool was decoded");
        };
    }
}

#[test]
fn a_amend_call_decodes_to_its_named_action() {
    match crate::decode(b"amend", fixtures::AMEND, &fixtures::LIMITS) {
        Decoded::Act(ops::Op::Amend { task: 3, .. }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}

#[test]
fn a_decide_escalation_call_decodes_to_its_named_action() {
    match crate::decode(b"decide", fixtures::DECIDE_ESCALATION, &fixtures::LIMITS) {
        Decoded::Act(ops::Op::DecideEscalation { task: 3, revision: 1, .. }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}

#[test]
fn a_propose_call_decodes_to_its_named_action() {
    match crate::decode(b"propose", fixtures::PROPOSE, &fixtures::LIMITS) {
        Decoded::Act(ops::Op::Propose { proposed: ops::Proposed::Batch(ops::Batch::Tasks(_)), .. }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}

#[test]
fn a_note_call_decodes_to_its_named_action() {
    match crate::decode(b"note", fixtures::NOTE, &fixtures::LIMITS) {
        Decoded::Act(ops::Op::Note { .. }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}

#[test]
fn a_recall_call_decodes_to_its_read() {
    let Decoded::Read(read) = crate::decode(b"recall", fixtures::RECALL, &fixtures::LIMITS) else {
        panic!("recall read")
    };
    let core::reads::Read::Recall { .. } = *read else { panic!("recall read: {read:?}") };
}

#[test]
fn a_message_call_decodes_to_its_named_action() {
    match crate::decode(b"message", fixtures::MESSAGE, &fixtures::LIMITS) {
        Decoded::Act(ops::Op::Message { task: target, words, kind }) => {
            assert_eq!(target, 3);
            assert_eq!(words.as_ref(), b"is the build green?");
            assert_eq!(kind, jig_domain_tasks::MessageKind::Words);
        }
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("message decoded as {other:?}")
        }
    }
}
#[test]
fn a_delegate_call_decodes_its_batch_in_order() {
    match crate::decode(b"delegate", fixtures::DELEGATE, &fixtures::LIMITS) {
        Decoded::Act(ops::Op::Create { batch: ops::Batch::Tasks(batch) }) => {
            assert_eq!(batch.len(), 2);
            assert_eq!(batch[0].spec.words.as_ref(), b"check");
            assert_eq!(batch[1].spec.words.as_ref(), b"report");
        }
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("delegate decoded as {other:?}")
        }
    }
}
#[test]
fn a_call_missing_a_required_field_names_it() {
    match crate::decode(b"message", br#"{"form":"words","words":"is the build green?"}"#, &fixtures::LIMITS) {
        Decoded::Problem(Problem { field: b"target", why: Why::Missing }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}
#[test]
fn a_call_with_the_wrong_field_type_names_it() {
    match crate::decode(b"message", br#"{"target":"three","form":"words","words":"hi"}"#, &fixtures::LIMITS) {
        Decoded::Problem(Problem { field: b"target", why: Why::Type }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}
#[test]
fn a_call_that_is_not_json_is_malformed() {
    match crate::decode(b"message", b"not JSON", &fixtures::LIMITS) {
        Decoded::Problem(Problem { why: Why::Malformed, .. }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}
#[test]
fn an_input_past_its_bound_is_too_large() {
    let limits = crate::Limits { input_bytes: 1, ..fixtures::LIMITS };
    match crate::decode(b"message", fixtures::MESSAGE, &limits) {
        Decoded::Problem(Problem { why: Why::TooLarge, .. }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}
#[test]
fn another_applications_tool_is_not_mine() {
    match crate::decode(b"another_tool", b"not JSON", &fixtures::LIMITS) {
        Decoded::NotMine => {}
        other @ (Decoded::Act(_) | Decoded::Read(_) | Decoded::Settings { .. } | Decoded::Problem(_)) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}
#[test]
fn a_batch_past_its_bound_names_the_batch() {
    let limits = crate::Limits { batch: 1, ..fixtures::LIMITS };
    match crate::decode(b"delegate", fixtures::DELEGATE, &limits) {
        Decoded::Problem(Problem { field: b"batch", why: Why::TooLarge }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}
#[test]
fn a_delegated_part_renders_its_task_numbers() {
    assert_eq!(
        crate::render(&core::CallPart::Delegated(Box::new([
            core::Made { task: 3, revision: 0, given: None },
            core::Made { task: 12, revision: 0, given: None }
        ]))),
        crate::Rendered {
            error: false,
            text: b"Delegated tasks: 3 at spec revision 0; 12 at spec revision 0".as_slice().into()
        }
    );
}
#[test]
fn a_denied_part_renders_as_an_error_naming_what_it_lacked() {
    let part = core::CallPart::ToolDenied {
        answer: jig_domain_authority::Answer::Refuse,
        findings: Box::new([jig_domain_authority::Finding::Tool]),
    };
    assert_eq!(
        crate::render(&part),
        crate::Rendered { error: true, text: b"Refused; missing tool authority".as_slice().into() }
    );
}
#[test]
fn a_delegate_refusal_names_its_executor_when_known() {
    use jig_domain_authority::{Answer, Finding, Source};
    for (executor, expected) in [
        (Some(ops::AuthorityExecutor::Job(5)), b"Refused; executor job 5 not permitted".as_slice()),
        (None, b"Refused; executor not permitted"),
    ] {
        let part = core::CallPart::DelegationDenied {
            answer: Answer::Refuse,
            findings: Box::new([Finding::Executor { source: Source::Task, executor }]),
        };
        assert_eq!(crate::render(&part), crate::Rendered { error: true, text: expected.into() });
    }
}
#[test]
fn a_ceiling_refusal_names_its_executor_when_known() {
    use jig_domain_authority::{Answer, Finding, Lacks, Source};
    let lacks = Lacks {
        tools: true,
        grants: false,
        executors: true,
        tasks: true,
        depth: false,
        spend: false,
        deadline: false,
        notes: false,
        models: false,
    };
    for (executor, expected) in [
        (Some(jig_domain_tasks::AuthorityExecutor::Charter(19)), b"Refused; missing tools; missing executor permission for charter 19 (rules.ceiling.delegation.kinds); missing tasks".as_slice()),
        (None, b"Refused; missing tools; missing executors; missing tasks"),
    ] {
        let part = core::CallPart::DelegationDenied {
            answer: Answer::Refuse,
            findings: Box::new([Finding::Authority { source: Source::Deployment, lacks, executor }]),
        };
        assert_eq!(crate::render(&part), crate::Rendered { error: true, text: expected.into() });
    }
}
#[test]
fn an_unproposable_part_renders_as_an_error_saying_no_proposal_could_be_accepted() {
    let part = core::CallPart::ProposalRefused(jig_domain_tasks::Problem {
        task: Some(1),
        why: jig_domain_tasks::Refusal::Unproposable,
        blocked_by: None,
        recipe: None,
        capacity: None,
        deferral: None,
    });
    assert_eq!(
        crate::render(&part),
        crate::Rendered { error: true, text: b"Refused: no proposal could be accepted".as_slice().into() }
    );
}
#[test]
fn a_problem_renders_the_tools_name_and_missing_field() {
    assert_eq!(
        crate::problem(b"message", &Problem { field: b"target", why: Why::Missing }),
        crate::Rendered { error: true, text: b"message: the field target is missing".as_slice().into() }
    );
}
#[test]
fn a_call_with_duplicate_fields_is_malformed() {
    match crate::decode(b"release", br#"{"target":3,"target":4}"#, &fixtures::LIMITS) {
        Decoded::Problem(Problem { why: Why::Malformed, .. }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}
#[test]
fn every_host_tool_declares_an_object_input_schema() {
    let limits = crate::Limits { input_bytes: 65536, ..fixtures::LIMITS };
    for declaration in crate::declarations() {
        let name = declaration.name;
        let doc = crate::json::parse(declaration.schema, &limits).expect("a schema is JSON");
        let schema = crate::json::Node::root(&doc, &limits);
        assert_eq!(schema.required(b"type").expect("root type").string().expect("type name"), b"object", "{name:?}");
        for combinator in [b"oneOf".as_slice(), b"allOf", b"anyOf"] {
            assert!(schema.field(combinator).expect("schema object").is_none(), "{name:?}: root {combinator:?}");
        }
    }
}

fn schema(tool: &[u8]) {
    let limits = crate::Limits { input_bytes: 65536, ..fixtures::LIMITS };
    let mut declared = None;
    for declaration in crate::declarations() {
        if declaration.name == tool {
            declared = Some(declaration);
        }
    }
    let declaration = declared.expect("the declared tool");
    let doc = crate::json::parse(declaration.schema, &limits).expect("a schema is JSON");
    let schema = crate::json::Node::root(&doc, &limits);
    assert_ne!((declaration.description).len(), 0);
    let mut expected = None;
    for (name, fields) in fixtures::FIELDS {
        if *name == declaration.name {
            expected = Some(*fields);
        }
    }
    for field in expected.expect("every tool has decoder fields") {
        let properties = schema.required(b"properties").expect("schema properties");
        assert!(properties.field(field).expect("properties object").is_some(), "the schema names {field:?}");
    }
}

#[test]
fn the_delegate_schema_parses_and_names_its_decoders_fields() {
    schema(b"delegate");
}

#[test]
fn the_message_schema_parses_and_names_its_decoders_fields() {
    schema(b"message");
    for declaration in crate::declarations() {
        if declaration.name == b"message" {
            let limits = crate::Limits { input_bytes: 65536, ..fixtures::LIMITS };
            let doc = crate::json::parse(declaration.schema, &limits).expect("message schema");
            let properties =
                crate::json::Node::root(&doc, &fixtures::LIMITS).required(b"properties").expect("properties");
            let until = properties.required(b"until").expect("until schema");
            let fields = until.required(b"properties").expect("until fields");
            let _: crate::json::Node<'_> = fields.required(b"answer").expect("answer condition");
            let _: crate::json::Node<'_> = fields.required(b"task").expect("task condition");
            assert!(fields.field(b"at").expect("until object").is_none());
        }
    }
}

#[test]
fn the_cancel_schema_parses_and_names_its_decoders_fields() {
    schema(b"cancel");
}

#[test]
fn the_release_schema_parses_and_names_its_decoders_fields() {
    schema(b"release");
}

#[test]
fn the_introduce_schema_parses_and_names_its_decoders_fields() {
    schema(b"introduce");
}

#[test]
fn the_decide_schema_parses_and_names_its_decoders_fields() {
    schema(b"decide");
}

#[test]
fn the_withdraw_schema_parses_and_names_its_decoders_fields() {
    schema(b"withdraw");
}

#[test]
fn the_amend_schema_parses_and_names_its_decoders_fields() {
    schema(b"amend");
}

#[test]
fn the_propose_schema_parses_and_names_its_decoders_fields() {
    schema(b"propose");
}

#[test]
fn the_note_schema_parses_and_names_its_decoders_fields() {
    schema(b"note");
}

#[test]
fn the_recall_schema_parses_and_names_its_decoders_fields() {
    schema(b"recall");
}

#[test]
fn words_past_their_bound_name_the_field() {
    let limits = crate::Limits { words: 8, ..fixtures::LIMITS };
    match crate::decode(b"message", fixtures::MESSAGE, &limits) {
        Decoded::Problem(Problem { field: b"words", why: Why::TooLarge }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}
#[test]
fn nesting_past_its_bound_is_too_large() {
    let limits = crate::Limits { depth: 1, ..fixtures::LIMITS };
    match crate::decode(b"delegate", fixtures::DELEGATE, &limits) {
        Decoded::Problem(Problem { why: Why::TooLarge, .. }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected decoded input {other:?}")
        }
    }
}

#[test]
fn an_amend_call_names_the_spec_revision_it_saw() {
    let Decoded::Act(ops::Op::Amend { task: target, revision, .. }) =
        crate::decode(b"amend", fixtures::AMEND, &fixtures::LIMITS)
    else {
        panic!("decoded amendment")
    };
    assert_eq!((target, revision), (3, 1));
}

#[test]
fn an_amend_call_without_a_revision_is_answered_missing() {
    let Decoded::Problem(problem) =
        crate::decode(b"amend", br#"{"target":3,"amendment":{"reason":"check again"}}"#, &fixtures::LIMITS)
    else {
        panic!("missing revision")
    };
    assert_eq!(problem, Problem { field: b"revision", why: Why::Missing });
}

#[test]
fn a_revised_answer_names_the_spec_revision_made() {
    let answer = crate::render(&core::CallPart::Revised { task: 7, revision: 2 });
    assert_eq!(answer.text.as_ref(), b"Done: task 7 is at spec revision 2");
    assert!(!answer.error);
}

#[test]
fn a_moved_answer_names_the_hold_and_its_reason() {
    let answer = crate::render(&core::CallPart::Moved {
        task: 7,
        now: jig_domain_people::Moved::Hold { revision: 3, reason: jig_domain_people::HoldReason::Budget },
    });
    assert_eq!(answer.text.as_ref(), b"Moved: task 7 is held at hold revision 3 now, for its budget");
    assert!(answer.error);
}

#[test]
fn a_release_call_names_the_hold_revision_and_again() {
    let Decoded::Act(ops::Op::Release { task: target, revision, again }) =
        crate::decode(b"release", fixtures::RELEASE, &fixtures::LIMITS)
    else {
        panic!("release")
    };
    assert_eq!((target, revision, again), (fixtures::TARGET, 1, Some(false)));
}
#[test]
fn a_decide_call_names_an_escalation_by_its_hold_revision() {
    let Decoded::Act(ops::Op::DecideEscalation { decision: ops::party::EscalationDecision::Release, task, revision }) =
        crate::decode(b"decide", fixtures::DECIDE_ESCALATION, &fixtures::LIMITS)
    else {
        panic!("escalation")
    };
    assert_eq!((task, revision), (fixtures::TARGET, 1));
}
#[test]
fn a_decide_call_names_a_proposal_by_its_proposer_and_number() {
    let Decoded::Act(ops::Op::DecideProposal {
        proposer: ops::party::Proposer::Task(proposer),
        running: None,
        decision: ops::party::ProposalDecision::Accept,
        proposal,
    }) = crate::decode(b"decide", fixtures::DECIDE, &fixtures::LIMITS)
    else {
        panic!("proposal")
    };
    assert_eq!((proposer, proposal), (fixtures::TARGET, fixtures::PROPOSAL));
}
#[test]
fn decide_escalation_is_no_longer_a_declared_tool() {
    for tool in crate::declarations() {
        assert_ne!(tool.name, b"decide_escalation");
    }
    match crate::decode(b"decide_escalation", b"{}", &fixtures::LIMITS) {
        Decoded::NotMine => {}
        other @ (Decoded::Act(_) | Decoded::Read(_) | Decoded::Settings { .. } | Decoded::Problem(_)) => {
            panic!("removed tool decoded: {other:?}")
        }
    }
}

mod words;

#[test]
fn a_delegate_call_names_label_flags_and_as_allowed() {
    let Decoded::Act(ops::Op::Create { batch: ops::Batch::Tasks(batch) }) =
        crate::decode(b"delegate", fixtures::DELEGATE_NAMED, &fixtures::LIMITS)
    else {
        panic!("delegate batch");
    };
    assert_eq!(batch[0].label, 7);
    assert_eq!(batch[0].tracked, Some(4));
    assert_eq!(
        batch[0].flags,
        jig_domain_tasks::Flags {
            ended_by: jig_domain_tasks::EndedBy::Result,
            conversation: true,
            listed: true,
            retention: jig_domain_tasks::Retention::ForgottenOnceRead,
        }
    );
    assert_eq!(batch[0].budget, jig_domain_people::Budget::AsAllowed { cap: Some(40) });
}

#[test]
fn a_proposed_answer_names_the_holder_it_waits_for() {
    use jig_domain_tasks::{ProposalHolder, ProposalKind};
    for (holder, expected) in [
        (ProposalHolder::Task(TASK_HOLDER), b"Proposed 9, to task 3".as_slice()),
        (ProposalHolder::Person(PERSON_HOLDER), b"Proposed 9, to person 4"),
        (
            ProposalHolder::Policy { project: 1, kind: ProposalKind::Amend },
            b"Proposed 9, to the project's role for amendments",
        ),
    ] {
        assert_eq!(
            crate::render(&core::CallPart::Proposed { proposal: PROPOSED_NUMBER, holder }).text.as_ref(),
            expected,
            "{holder:?}"
        );
    }
}

#[test]
fn a_sent_answer_distinguishes_a_deferred_question_from_a_message() {
    const NUMBER: u64 = 41;
    for (deferred, expected) in [(false, b"Sent message 41".as_slice()), (true, b"Question 41 deferred")] {
        let rendered = crate::render(&core::CallPart::Sent { message: NUMBER, deferred, passed: None, subject: None });
        assert_eq!(rendered.text.as_ref(), expected);
        assert!(!rendered.error);
    }
}

#[test]
fn a_delegated_answer_names_each_spec_revision_and_what_was_given() {
    let part = core::CallPart::Delegated(Box::new([
        core::Made { task: FIRST_MADE, revision: 0, given: None },
        core::Made { task: SECOND_MADE, revision: 0, given: Some(40) },
    ]));
    assert_eq!(
        crate::render(&part).text.as_ref(),
        b"Delegated tasks: 7 at spec revision 0; 8 at spec revision 0, given 40"
    );
}

#[test]
fn a_propose_call_amends_naming_the_spec_revision() {
    let input = br#"{"action":"amend","target":3,"revision":7,"amendment":{"spec":{"words":"new"},"reason":"evidence"},"reason":"please"}"#;
    let Decoded::Act(ops::Op::Propose {
        proposed: ops::Proposed::Task(jig_domain_tasks::ProposalAction::Amend { task, revision, amendment }),
        reason,
        as_holder,
    }) = crate::decode(b"propose", input, &fixtures::LIMITS)
    else {
        panic!("amend proposal")
    };
    assert_eq!((task, revision, as_holder), (fixtures::TARGET, 7, false));
    assert_eq!(amendment.spec.expect("changed spec").words.as_ref(), b"new");
    assert_eq!(reason.as_ref(), b"please");
}
#[test]
fn a_propose_call_widens_its_own_authority() {
    let input = br#"{"action":"widen","authority":{"tools":0,"grants":[],"delegation":{"kinds":[],"tasks":0,"depth":0},"budget":{"spend":40},"notes":0},"reason":"please"}"#;
    let Decoded::Act(ops::Op::Propose {
        proposed: ops::Proposed::Task(jig_domain_tasks::ProposalAction::Widen { task, authority }),
        reason,
        as_holder,
    }) = crate::decode(b"propose", input, &fixtures::LIMITS)
    else {
        panic!("widen proposal")
    };
    assert_eq!((task, authority.budget.spend, as_holder), (0, 40, false));
    assert_eq!(reason.as_ref(), b"please");
}
#[test]
fn a_delegate_batch_with_two_as_allowed_budgets_is_not_well_formed() {
    let Decoded::Problem(problem) = crate::decode(b"delegate", fixtures::TWO_AS_ALLOWED, &fixtures::LIMITS) else {
        panic!("malformed batch")
    };
    assert_eq!(problem, Problem { field: b"budget", why: Why::Malformed });
}

const CANCEL_GRACE: &[u8] = br#"{"target":3,"reason":"wrap up","grace":5000000000}"#;
const TRACK_PRIORITY: &[u8] = br#"{"target":3,"amendment":{"tracked":{"priority":7},"reason":"urgent"}}"#;
const SPEC_NO_REVISION: &[u8] = br#"{"target":3,"amendment":{"spec":{"words":"new"},"reason":"evidence"}}"#;

#[test]
fn a_cancel_call_gives_a_grace() {
    let Decoded::Act(control @ ops::Op::Cancel { task, .. }) =
        crate::decode(b"cancel", CANCEL_GRACE, &fixtures::LIMITS)
    else {
        panic!("decoded cancellation")
    };
    assert_eq!(task, fixtures::TARGET);
    assert_eq!(
        control,
        ops::Op::Cancel {
            task: fixtures::TARGET,
            reason: b"wrap up".as_slice().into(),
            grace: Some(skein_lib::Duration::from_secs(5)),
        }
    );
}
#[test]
fn a_cancel_call_without_a_grace_decodes_as_before() {
    let Decoded::Act(control @ ops::Op::Cancel { task, .. }) =
        crate::decode(b"cancel", fixtures::CANCEL, &fixtures::LIMITS)
    else {
        panic!("decoded cancellation")
    };
    assert_eq!(task, fixtures::TARGET);
    assert_eq!(
        control,
        ops::Op::Cancel { task: fixtures::TARGET, reason: b"no longer needed".as_slice().into(), grace: None }
    );
}
#[test]
fn an_amend_of_a_priority_alone_needs_no_revision() {
    let Decoded::Act(ops::Op::Amend {
        task: target,
        change: ops::Amending::Tasks { amendment, keep_parameters: false },
        revision,
    }) = crate::decode(b"amend", TRACK_PRIORITY, &fixtures::LIMITS)
    else {
        panic!("decoded priority amendment")
    };
    assert_eq!((target, revision), (fixtures::TARGET, 0));
    assert_eq!(amendment.tracked, Some(jig_domain_tasks::Tracking::Tracked { priority: 7 }));
}
#[test]
fn an_amend_changing_the_spec_without_a_revision_is_answered_missing() {
    let Decoded::Problem(problem) = crate::decode(b"amend", SPEC_NO_REVISION, &fixtures::LIMITS) else {
        panic!("missing revision")
    };
    assert_eq!(problem, Problem { field: b"revision", why: Why::Missing });
}

const DECIDED_OUTCOMES: &[(jig_domain_tasks::ProposalOutcome, &[u8])] = &[
    (jig_domain_tasks::ProposalOutcome::Accepted, b"Already decided: proposal 9 was accepted"),
    (jig_domain_tasks::ProposalOutcome::Rejected, b"Already decided: proposal 9 was rejected"),
    (jig_domain_tasks::ProposalOutcome::Withdrawn, b"Already decided: proposal 9 was withdrawn"),
    (jig_domain_tasks::ProposalOutcome::Stale, b"Already decided: proposal 9 was stale"),
];
#[test]
fn a_decided_proposal_answer_names_its_outcome() {
    for &(outcome, expected) in DECIDED_OUTCOMES {
        let answer = crate::render(&core::CallPart::ProposalDecided { proposal: PROPOSED_NUMBER, outcome });
        assert_eq!(answer.text.as_ref(), expected, "{outcome:?}");
        assert!(!answer.error, "{outcome:?}");
    }
}

#[test]
fn the_settings_call_decodes_its_revision_whole_set_and_reason() {
    let Decoded::Settings { against, set, reason } =
        crate::decode(b"propose_settings", br#"{"against":3,"set":"0080ff","reason":"review"}"#, &fixtures::LIMITS)
    else {
        panic!("settings input")
    };
    assert_eq!(against, 3);
    assert_eq!(set.as_ref(), &[0, 128, 255]);
    assert_eq!(reason.as_ref(), b"review");
    let Decoded::Problem(problem) =
        crate::decode(b"propose_settings", br#"{"against":3,"set":"00gg","reason":"review"}"#, &fixtures::LIMITS)
    else {
        panic!("malformed settings bytes")
    };
    assert_eq!(problem.why, Why::Range);
    schema(b"propose_settings");
}

#[test]
fn a_release_proposal_names_its_task_hold_and_revision() {
    let decoded = crate::decode(
        b"propose",
        br#"{"action":"release","task":7,"hold":31,"revision":2,"reason":"resume"}"#,
        &fixtures::LIMITS,
    );
    match decoded {
        Decoded::Act(ops::Op::Propose {
            proposed:
                ops::Proposed::Task(jig_domain_tasks::ProposalAction::ReleasePlaced { task: 7, hold: 31, revision: 2 }),
            ..
        }) => {}
        other @ (Decoded::Act(_)
        | Decoded::Read(_)
        | Decoded::Settings { .. }
        | Decoded::Problem(_)
        | Decoded::NotMine) => {
            panic!("unexpected release proposal {other:?}")
        }
    }
    for malformed in [
        br#"{"action":"release","task":7,"revision":2,"reason":"resume"}"#.as_slice(),
        br#"{"action":"release","task":7,"hold":31,"reason":"resume"}"#.as_slice(),
    ] {
        match crate::decode(b"propose", malformed, &fixtures::LIMITS) {
            Decoded::Problem(_) => {}
            other @ (Decoded::Act(_) | Decoded::Read(_) | Decoded::Settings { .. } | Decoded::NotMine) => {
                panic!("malformed release was admitted {other:?}")
            }
        }
    }
}

#[test]
fn a_hold_owner_refusal_names_the_proposal_revision_and_owner() {
    for (owner, expected) in [
        (jig_domain_people::HoldOwner::Party { person: 9 }, b"task 7 is held by hold 31 (revision 2), placed by person 9; only they may release it: propose the release with the hold's revision.".as_slice()),
        (jig_domain_people::HoldOwner::Task { task: 3 }, b"task 7 is held by hold 31 (revision 2), placed by task 3; only they may release it: propose the release with the hold's revision.".as_slice()),
    ] {
        let rendered = crate::render(&core::CallPart::HoldOwner { task: 7, hold: 31, revision: 2, owner });
        assert!(rendered.error);
        assert_eq!(rendered.text.as_ref(), expected);
    }
}

mod json;

#[expect(clippy::disallowed_macros, reason = "test cases assemble bounded note JSON from optional members")]
fn note_input(members: &str) -> Box<[u8]> {
    format!(r#"{{"scope":{{"kind":"project","project":7}},"description":"draft","body":"next"{members}}}"#)
        .into_bytes()
        .into_boxed_slice()
}

#[test]
#[expect(clippy::disallowed_macros, reason = "test cases assemble bounded note JSON from optional members")]
fn a_line_range_decodes_to_note_lines() {
    for join in [false, true] {
        let input =
            note_input(&format!(r#", "name":20,"recalled":7,"first":3,"remove":2,"references":[9],"join":{join}"#));
        let decoded = crate::decode(b"note", &input, &fixtures::LIMITS);
        let Decoded::Act(ops::Op::NoteLines { entry, recalled, range, .. }) = decoded else {
            panic!("range decoded: {decoded:?}")
        };
        assert_eq!(recalled, 7);
        assert_eq!(range, jig_domain_notes::LineRange { first: 3, remove: 2, join });
        assert_eq!(entry.name, 20);
        assert_eq!(entry.scope, jig_domain_notes::Scope::Project { project: 7 });
        assert_eq!(&*entry.description, b"draft");
        assert_eq!(&*entry.body, b"next");
        assert_eq!(entry.references.as_slice(), &[9]);
    }
}

#[test]
fn a_line_range_needs_its_revision() {
    let decoded = crate::decode(b"note", &note_input(r#", "name":20,"first":3,"remove":0"#), &fixtures::LIMITS);
    let Decoded::Problem(problem) = decoded else { panic!("range problem: {decoded:?}") };
    assert_eq!(problem, Problem { field: b"recalled", why: Why::Range });
    let decoded = crate::decode(b"note", &note_input(r#", "recalled":1,"first":3,"remove":0"#), &fixtures::LIMITS);
    let Decoded::Problem(problem) = decoded else { panic!("range problem: {decoded:?}") };
    assert_eq!(problem, Problem { field: b"name", why: Why::Range });
}
#[test]
fn first_and_remove_come_together() {
    for (members, field) in [
        (r#", "name":20,"recalled":1,"first":3"#, b"remove".as_slice()),
        (r#", "name":20,"recalled":1,"remove":0"#, b"first".as_slice()),
        (r#", "name":20,"recalled":1,"join":true"#, b"first".as_slice()),
    ] {
        let decoded = crate::decode(b"note", &note_input(members), &fixtures::LIMITS);
        let Decoded::Problem(problem) = decoded else { panic!("missing range member: {decoded:?}") };
        assert_eq!(problem, Problem { field, why: Why::Range });
    }
}
#[test]
fn first_zero_is_out_of_range() {
    let decoded =
        crate::decode(b"note", &note_input(r#", "name":20,"recalled":1,"first":0,"remove":0"#), &fixtures::LIMITS);
    let Decoded::Problem(problem) = decoded else { panic!("range problem: {decoded:?}") };
    assert_eq!(problem, Problem { field: b"first", why: Why::Range });
}
#[test]
fn a_note_without_first_decodes_as_today() {
    for members in ["", r#", "name":20,"recalled":7"#] {
        let decoded = crate::decode(b"note", &note_input(members), &fixtures::LIMITS);
        let Decoded::Act(ops::Op::Note { entry, recalled, .. }) = decoded else { panic!("whole write: {decoded:?}") };
        assert_eq!(&*entry.body, b"next");
        assert_eq!(&*entry.description, b"draft");
        assert_eq!(entry.name, if members.is_empty() { 0 } else { 20 });
        assert_eq!(recalled, if members.is_empty() { None } else { Some(7) });
    }
}
#[test]
fn each_note_refusal_says_what_to_do_next() {
    use jig_domain_notes::Refusal;
    for (why, words) in [
        (Refusal::Headline, b"Note refused: write the note again; for your own Now only, give headline as one line of at most 80 characters, with at least one non-space character; omit headline for other notes".as_slice()),
        (Refusal::Moved { revision: 7 }, b"Note refused: revision moved, now 7".as_slice()),
        (Refusal::PastEnd { lines: 64 }, b"Note refused: range past the end, 64 lines"),
        (Refusal::PastBound { bytes: 70000, bound: 65536 }, b"Note refused: body past its bound, 70000 bytes of 65536"),
    ] {
        let rendered = crate::render(&core::CallPart::NoteRefused(why));
        assert!(rendered.error);
        assert_eq!(&*rendered.text, words);
    }
    let rendered = crate::render(&core::CallPart::NoteWritten {
        name: 12,
        revision: 3,
        lines: 64,
        added: 18,
        removed: 6,
        first: 31,
        recorded: Box::new([]),
        unknown: Box::new([]),
    });
    assert!(!rendered.error);
    assert_eq!(&*rendered.text, b"Wrote note 12 revision 3, 64 lines");
}

#[test]
fn delegate_wake_marks_every_member_but_not_its_policy() {
    for (field, expected) in [(b"\"wake\":true,".as_slice(), true), (b"\"wake\":false,", false), (b"", false)] {
        let input = skein_lib::bytes::concat(&[b"{", field, &fixtures::DELEGATE[1..]]);
        let Decoded::Act(ops::Op::Create { batch: ops::Batch::Tasks(batch) }) =
            crate::decode(b"delegate", &input, &fixtures::LIMITS)
        else {
            panic!("delegate batch")
        };
        assert_eq!(
            (batch[0].wake_mark, batch[0].wake, batch[1].wake_mark, batch[1].wake),
            (expected, None, expected, None)
        );
    }
}

#[test]
fn amend_wake_alone_needs_no_amendment_or_revision() {
    for (input, expected) in [
        (br#"{"target":3,"wake":true}"#.as_slice(), true),
        (br#"{"target":3,"wake":false,"amendment":{"reason":"change of plan"}}"#, false),
    ] {
        let Decoded::Act(ops::Op::Amend { task, revision, change: ops::Amending::Tasks { amendment, .. } }) =
            crate::decode(b"amend", input, &fixtures::LIMITS)
        else {
            panic!("wake mark amendment")
        };
        assert_eq!((task, revision, amendment.wake_mark, amendment.wake), (fixtures::TARGET, 0, Some(expected), None));
    }
}
