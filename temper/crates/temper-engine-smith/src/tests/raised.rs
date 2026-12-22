//! The optional finish field, from the run's charter to its judged result.
use super::{assignment, delivering_assignment, spend};
use crate::{ChangeResource, Problem};
use jig_domain_tasks as tasks;
use smith_domain_run::{self as run, outcome as o};

const LINE: &[u8] = b"What you built or found that your requester must judge before your work goes on: one line each, naming the document and section or the place. Leave it out when there is nothing, or when your instructions don't ask for it.";
const RESOURCE: ChangeResource = ChangeResource { connector: 1, kind: 2, resource: 42 };

fn assert_raised_field(fields: &[o::FieldRule]) {
    let mut present = false;
    for field in fields {
        if field.name.as_ref() == b"raised" {
            assert!(!present, "raised appears once");
            present = true;
            assert!(field.optional);
            assert_eq!(field.max, 4_096);
            assert_eq!(field.line.as_deref(), Some(LINE));
        }
    }
    assert!(present, "raised field");
}

#[test]
fn raised_contracts_follow_requester_and_ending() {
    let mut producer = delivering_assignment();
    producer.requester = tasks::Party::Task(19);
    producer.run.contract = tasks::Contract::Change {
        connector: 1,
        kind: 2,
        words: 8192,
        choices: [tasks::Verdict { code: 4, words: 4096, followups: 0, fields: Box::default() }].into(),
    };
    let charter = crate::tests::fixture_charter(&producer);
    assert_raised_field(&charter.outcome.change.unwrap().fields);
    let [no_change, other] = charter.outcome.verdicts.as_ref() else { panic!("two verdicts") };
    assert_eq!(no_change.name.as_ref(), b"no_change");
    assert_eq!(other.name.as_ref(), b"4");
    assert_raised_field(&no_change.fields);
    assert_raised_field(&other.fields);
    assert_eq!(charter.outcome.failure.unwrap().fields.as_ref(), &[]);
    assert_eq!(charter.grants.deliver.unwrap().fields.len(), 2);

    let mut report = assignment();
    report.requester = tasks::Party::Task(19);
    assert_raised_field(&crate::tests::fixture_charter(&report).outcome.report.unwrap().fields);

    let mut goal = delivering_assignment();
    goal.charter = 5;
    goal.requester = tasks::Party::Task(19);
    goal.run.ended_by = tasks::EndedBy::Closer(tasks::Closer { connector: 1, code: 1 });
    let mut chat = super::copy_assignment();
    chat.requester = tasks::Party::Person(1);
    let mut role = assignment();
    role.requester = tasks::Party::Deployment { project: 1 };
    role.run.ended_by = tasks::EndedBy::Standing;
    for by in [&goal, &chat, &role] {
        let contract = crate::tests::fixture_charter(by).outcome;
        assert_eq!(contract.report.unwrap().fields.as_ref(), &[]);
        assert_eq!(contract.failure.unwrap().fields.as_ref(), &[]);
    }
}

fn field(name: &[u8], value: &[u8]) -> o::Field {
    o::Field { name: name.into(), value: value.into() }
}

fn change(fields: Box<[o::Field]>) -> o::Declared {
    o::Declared::Change(o::Change { fields })
}

fn report(fields: Box<[o::Field]>) -> o::Declared {
    o::Declared::Report(o::Report { fields, text: b"Done.".as_slice().into() })
}

fn verdict(name: &[u8], fields: Box<[o::Field]>) -> o::Declared {
    o::Declared::Verdict(o::Verdict {
        name: name.into(),
        fields,
        text: b"Done.".as_slice().into(),
        items: Box::default(),
    })
}

fn finished(outcome: o::Declared, resource: Option<ChangeResource>) -> Result<tasks::TaskResult, Problem> {
    let terminal = crate::result(run::Answer::Accepted { outcome, spent: spend(0), turns: 1 }, resource)?;
    let tasks::End::Finished { result, .. } = terminal.end else { panic!("a declared finish becomes a result") };
    Ok(result)
}

#[test]
fn finish_carries_normalized_raised_lines_and_keeps_verdict_fields() {
    let title = field(b"title", b"Fix");
    let body = field(b"body", b"Done.");
    let raised = field(b"raised", b"  a \n\n b\n");
    let outcome = change([title.clone(), body.clone(), raised.clone()].into());
    let form = finished(outcome, Some(RESOURCE)).unwrap();
    let tasks::TaskResult::Change { raised: lines, .. } = form else { panic!("a change") };
    assert_eq!(lines.as_ref(), b"a\nb");
    assert_eq!(
        finished(change([title, body, field(b"other", b"x")].into()), Some(RESOURCE)),
        Err(Problem::Type(b"fields"))
    );
    let form = finished(report([raised.clone()].into()), None).unwrap();
    let tasks::TaskResult::Report { raised: lines, .. } = form else { panic!("a report") };
    assert_eq!(lines.as_ref(), b"a\nb");
    let form = finished(verdict(b"no_change", [raised.clone()].into()), None).unwrap();
    let tasks::TaskResult::NoChange { raised: lines, .. } = form else { panic!("a no_change verdict") };
    assert_eq!(lines.as_ref(), b"a\nb");
    let form = finished(verdict(b"4", [raised, field(b"keep", b"this")].into()), None).unwrap();
    let tasks::TaskResult::Verdict { code, raised, fields, .. } = form else { panic!("a verdict by code") };
    assert_eq!(code, 4);
    assert_eq!(raised.as_ref(), b"a\nb");
    assert_eq!(
        fields.as_ref(),
        &[tasks::ResultField { name: b"keep".as_slice().into(), value: b"this".as_slice().into() }]
    );

    for fields in [Box::default(), [field(b"raised", "\t\n \u{2003}\r\n".as_bytes())].into()] {
        assert_eq!(finished(report(fields), None).unwrap().raised(), b"");
    }
}

#[test]
fn pre_raised_finish_calls_still_decode() {
    let mut task = delivering_assignment();
    task.requester = tasks::Party::Task(19);
    let limits = smith_shapes::workspace::decode_limits(&smith_agent_world::LIMITS.session.tools);
    let contract = crate::tests::fixture_charter(&task).outcome;
    let decode = |input: &[u8], contract: &o::OutcomeSpec, resource| {
        let smith_domain::llm::Decoded::Served { ask: run::Ask::Finish { outcome } } =
            smith_protocol_llm::decode_finish_call(input, contract, &limits)
        else {
            panic!("an old finish call decodes under the new contract")
        };
        o::judge(contract, &outcome).expect("omitting the raised field is allowed");
        assert_eq!(finished(outcome, resource).unwrap().raised(), b"");
    };
    decode(br#"{"outcome":{"form":"report","text":"Done."}}"#, &contract, None);

    task.run.contract = tasks::Contract::Change { connector: 1, kind: 2, words: 8192, choices: Box::default() };
    let contract = crate::tests::fixture_charter(&task).outcome;
    decode(br#"{"outcome":{"form":"change","fields":{"title":"Fix","body":"Done."}}}"#, &contract, Some(RESOURCE));
    decode(
        br#"{"outcome":{"form":"verdict","label":"no_change","text":"Done.","fields":{},"items":[]}}"#,
        &contract,
        None,
    );
}
