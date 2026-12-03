//! Contracts and results keep their owner's receiving bounds (jig/docs/design/client/domain/client/README.md, 11).
use jig_client::contract as c;
use jig_client_protocol_link::{Limits, translate::reads as client};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_domain_core::{documents as d, reads};
use jig_domain_tasks as t;
use jig_protocol_config as config;
use jig_protocol_engine_clients::{Private, translate as engine};
use skein_lib::{List, Wall, Writer, length::usize_of};

const PARTY: u64 = 1;
const PROJECT: u32 = 1;
const AT: Wall = Wall::from_nanos(10);

struct Trips {
    engine: config::Limits,
    shells: [(&'static str, Limits); 4],
    failures: Vec<String>,
}

impl Trips {
    fn new() -> Self {
        let bytes = temper_config_shell::init_document(true);
        let document =
            config::document(&bytes, &config::DocumentLimits { bytes: 1_048_576, tokens: 65_536, depth: 32 })
                .expect("init document");
        let engine = temper_service::startup::engine_with(
            &document,
            document.member(0, b"engine").expect("engine"),
            &config::Directories::working(),
            &temper_service::stock::Given::Stock,
        )
        .expect("stock engine")
        .limits;
        let shells = [
            ("terminal", temper_client_shell_terminal::limits::native().client.client),
            ("web", temper_client_shell_web::limits::client_for(false).client),
            ("web small window", temper_client_shell_web::limits::client_for(true).client),
            ("tools", temper_client_tools::limits::client().client),
        ]
        .map(|(name, client)| (name, Limits::new(client.domain, client.exchanges).expect("shipped client limits")));
        Self { engine, shells, failures: Vec::new() }
    }

    fn accepts(&mut self, case: &str, record: &w::ReadValue, keeps: impl Fn(&c::ReadValue) -> bool) {
        let wire = &self.engine.clients.wire;
        let mut writer = Writer::new(usize_of(record.measure(wire).expect("engine measures reply")));
        record.write(wire, &mut writer).expect("engine writes reply");
        let bytes = writer.finish();
        for (shell, limits) in &self.shells {
            match client::value(&bytes, limits) {
                Ok(value) if keeps(&value) => (),
                Ok(_) => self.failures.push(format!("{shell}: {case} did not arrive whole")),
                Err(why) => self.failures.push(format!("{shell}: {case} refused: {why:?}")),
            }
        }
    }

    fn finish(self) {
        assert!(self.failures.is_empty(), "{}", self.failures.join("\n"));
    }

    fn document(&self, document: d::Document) -> w::ReadValue {
        engine::document(&reads::Answer::Document(Box::new(document)), &[], &Private::none(), &self.engine.clients.wire)
            .expect("engine translates document")
    }

    fn goal(&self, contract: t::Contract) -> w::ReadValue {
        let mut goal = jig_protocol_store_kit::task_creation(23);
        goal.project = PROJECT;
        goal.llm = None;
        goal.contract = contract;
        let proposal = t::PersonProposal {
            number: 43,
            proposer: PARTY,
            project: PROJECT,
            reason: Box::new([]),
            action: t::PersonAction::Batch(Box::new([goal])),
            state: t::PersonProposalState::Accepted { by: t::Party::Person(PARTY) },
        };
        let ended = reads::Ended {
            value: reads::EndedValue::PersonProposal { proposal: Box::new(proposal), decision: None },
            at: Some(AT),
            by: Some(t::Party::Person(PARTY)),
        };
        w::ReadValue::Ended(Box::new(
            engine::objects::ended(&ended, &[], &self.engine.clients.wire).expect("engine translates retained goal"),
        ))
    }

    fn notice(&self, result: t::ResultKind) -> w::ReadValue {
        let mut word = jig_protocol_store_kit::task_word(1);
        word.from = t::Party::Task(2);
        word.kind = t::MessageKind::Result(result);
        word.words = Box::new([]);
        let tasks = self.engine.core.tasks;
        let payload = t::word_payload_bytes(&word).expect("valid notice payload");
        assert!(payload <= usize_of(tasks.result_bytes) && payload <= usize_of(tasks.inbox_bytes));
        let line = t::ActivityLine { task: 1, position: 1, at: AT, line: t::Line::Heard(word) };
        let page = reads::Page {
            rows: list([reads::PageRow::Activity { line, turn: None }]),
            before: None,
            next: None,
            cut: false,
            inbox_selection: None,
        };
        engine::pages::page(
            &[],
            &reads::Read::Activity { task: 1, before: None },
            &page,
            &Private::none(),
            &self.engine.clients.wire,
        )
        .expect("engine translates result notice in activity")
    }
}

fn list<T, const N: usize>(items: [T; N]) -> List<T> {
    let mut list = List::with_capacity(u32::try_from(N).expect("fixture list length"));
    for item in items {
        assert!(list.push(item).is_ok());
    }
    list
}

fn task_row(contract: t::Contract) -> t::TaskRecord {
    let mut row = jig_protocol_store_kit::task_record();
    row.project = PROJECT;
    row.requester = t::Party::Person(PARTY);
    row.funder = t::Funder::Pool { project: PROJECT, person: PARTY, period: 1 };
    row.phase = t::Phase::Waiting;
    row.dependencies = Box::new([]);
    row.waiting_on = Box::new([]);
    row.delegates = Box::new([]);
    row.references = Box::new([]);
    row.proposal = None;
    row.contract = contract;
    if let Some(agent) = row.agent_mut() {
        agent.result_followups = Box::new([]);
        agent.llm = None;
    }
    row
}

fn verdict(fields: Box<[t::FieldRule]>) -> t::Contract {
    t::Contract::Verdict { choices: Box::new([t::Verdict { code: 7, words: 0, followups: 0, fields }]) }
}

fn task(value: &c::ReadValue) -> Option<&c::TaskContractDocument> {
    let c::ReadValue::Task(task) = value else { return None };
    Some(&task.result_contract)
}

fn goal(value: &c::ReadValue) -> Option<&c::TaskContractDocument> {
    let c::ReadValue::Ended(ended) = value else { return None };
    let c::EndedValue::PersonProposal { proposal, .. } = &ended.value else { return None };
    Some(&proposal.goal.contract)
}

fn choice_fields(value: Option<&c::TaskContractDocument>, expected: &[t::FieldRule]) -> bool {
    let Some(c::TaskContractDocument::Verdict { choices, cut: false }) = value else { return false };
    let Some(choice) = choices.get(0) else { return false };
    choices.len() == 1
        && choice.code == 7
        && usize_of(choice.fields.len()) == expected.len()
        && choice.fields.iter().zip(expected).all(|(got, wanted)| got.name == wanted.name && got.max == wanted.max)
}

fn approval(value: Option<&c::TaskContractDocument>, expected: &[u8], segment: Option<&[u8]>) -> bool {
    let Some(c::TaskContractDocument::Approval { state, part }) = value else { return false };
    state.as_ref() == expected
        && match (&part.key, segment) {
            (c::PartKey::Number(1), None) => true,
            (c::PartKey::Path(path), Some(segment)) => {
                path.len() == 1 && path.get(0).is_some_and(|got| got.as_ref() == segment)
            }
            _ => false,
        }
}

fn result_fields(got: &List<c::ResultField>, expected: &[t::ResultField]) -> bool {
    usize_of(got.len()) == expected.len()
        && got.iter().zip(expected).all(|(got, wanted)| got.name == wanted.name && got.value == wanted.value)
}

fn word_result(value: &c::ReadValue) -> Option<&c::WordResult> {
    let c::ReadValue::Activity(page) = value else { return None };
    let c::Activity::Heard(word) = &page.rows.get(0)?.source.line else { return None };
    let c::MessageKind::Result(result) = &word.kind else { return None };
    Some(result)
}

fn approval_contract(state: &[u8], segment: Option<&[u8]>) -> t::Contract {
    let key = segment.map_or(t::PartKey::Number(1), |segment| t::PartKey::Path(list([segment.into()])));
    t::Contract::Approval { state: state.into(), part: t::Part { connector: 1, kind: t::PartKind::Resource, key } }
}

#[test]
fn verdict_contracts_keep_the_owners_names_and_fields() {
    let mut trips = Trips::new();
    let core = jig_core_kit::world::World::new(jig_core_kit::world::Setup::default());
    let limits = trips.engine.core;
    let size = limits.documents.text_bytes.min(limits.tasks.result_bytes).min(w::CEILINGS.field_rule_name);
    let projected_name = [t::FieldRule { name: vec![b'n'; usize_of(size)].into_boxed_slice(), max: 0 }];
    let projected_count = rules(limits.documents.lines.min(w::CEILINGS.verdict_choice_fields));
    for (field, fields) in [("FieldRule.name", projected_name.as_slice()), ("VerdictChoice.fields", &projected_count)] {
        let row = task_row(verdict(fields.into()));
        assert!(t::valid_contract(&limits.tasks, &row.contract));
        let document = d::task_from_row(core.domain.core(), &limits, PARTY, &row, AT).expect("stock task projection");
        let record = trips.document(d::Document::Task(Box::new(document)));
        trips.accepts(&format!("task {field}"), &record, |value| choice_fields(task(value), fields));
    }

    let size = limits.tasks.result_bytes.min(w::CEILINGS.field_rule_name);
    let goal_name = [t::FieldRule { name: vec![b'n'; usize_of(size)].into_boxed_slice(), max: 0 }];
    let goal_count = rules(w::CEILINGS.verdict_choice_fields);
    for (field, fields) in [("FieldRule.name", goal_name.as_slice()), ("VerdictChoice.fields", &goal_count)] {
        let contract = verdict(fields.into());
        assert!(t::valid_contract(&limits.tasks, &contract));
        let record = trips.goal(contract);
        trips.accepts(&format!("retained goal {field}"), &record, |value| choice_fields(goal(value), fields));
    }
    trips.finish();
}

fn rules(count: u32) -> Vec<t::FieldRule> {
    (0..count).map(|name| t::FieldRule { name: Box::new(name.to_le_bytes()), max: 0 }).collect()
}

#[test]
fn verdict_results_and_notices_keep_the_owners_fields() {
    let mut trips = Trips::new();
    let core = jig_core_kit::world::World::new(jig_core_kit::world::Setup::default());
    let limits = trips.engine.core;
    let size = limits.documents.text_bytes.min(limits.tasks.result_bytes);
    let projected = (0..limits.documents.lines.min(w::CEILINGS.result_value_owner_verdict_fields_fields))
        .map(|name| t::ResultField { name: Box::new(name.to_le_bytes()), value: Box::new([]) })
        .collect();
    let [(name, long_name), (value, long_value)] = long_fields(size);
    let projected: [(&str, Box<[t::ResultField]>); 3] = [
        (name, Box::new([long_name])),
        (value, Box::new([long_value])),
        ("ResultValueOwnerVerdictFields.fields", projected),
    ];
    for (field, fields) in projected {
        let mut row = task_row(verdict(
            fields
                .iter()
                .map(|value| t::FieldRule {
                    name: value.name.clone(),
                    max: u32::try_from(value.value.len()).expect("field bound"),
                })
                .collect(),
        ));
        assert!(t::valid_contract(&limits.tasks, &row.contract));
        row.phase = t::Phase::Ended(t::Ending::Done(t::TaskResult::Verdict {
            code: 7,
            fields: fields.clone(),
            words: Box::new([]),
        }));
        let document =
            d::result_from_row(core.domain.core(), &limits, PARTY, &row, AT).expect("stock result projection");
        let record = trips.document(d::Document::Result(Box::new(document)));
        trips.accepts(&format!("owner result {field}"), &record, |got| {
            let c::ReadValue::Result(result) = got else { return false };
            matches!(&result.value, Some(c::ResultValue::OwnerVerdict { verdict: 7, fields: got, .. })
                if result_fields(got, &fields))
        });
    }

    let size = limits.tasks.result_bytes.min(limits.tasks.inbox_bytes);
    for (field, value) in long_fields(size) {
        check_verdict_notice(&mut trips, field, &[value]);
    }
    let fields: Vec<_> = (0..w::CEILINGS.word_result_verdict_fields)
        .map(|name| t::ResultField { name: Box::new(name.to_le_bytes()), value: Box::new([]) })
        .collect();
    check_verdict_notice(&mut trips, "WordResultVerdict.fields", &fields);
    trips.finish();
}

fn long_fields(budget: u32) -> [(&'static str, t::ResultField); 2] {
    let name = budget.min(w::CEILINGS.result_field_name);
    let value = (budget - 1).min(w::CEILINGS.result_field_value);
    [
        (
            "ResultField.name",
            t::ResultField { name: vec![b'n'; usize_of(name)].into_boxed_slice(), value: Box::new([]) },
        ),
        (
            "ResultField.value",
            t::ResultField { name: Box::new(*b"n"), value: vec![0xff; usize_of(value)].into_boxed_slice() },
        ),
    ]
}

fn check_verdict_notice(trips: &mut Trips, field: &str, fields: &[t::ResultField]) {
    let record = trips.notice(t::ResultKind::Verdict { code: 7, fields: fields.into() });
    trips.accepts(&format!("notice {field}"), &record, |got| {
        matches!(word_result(got), Some(c::WordResult::Verdict { code: 7, fields: got }) if result_fields(got, fields))
    });
}

#[test]
fn approvals_keep_the_owners_states_and_part_path() {
    let mut trips = Trips::new();
    let core = jig_core_kit::world::World::new(jig_core_kit::world::Setup::default());
    let limits = trips.engine.core;
    let size = limits
        .documents
        .text_bytes
        .min(limits.tasks.result_bytes)
        .min(w::CEILINGS.result_value_approved_fields_state)
        .min(w::CEILINGS.task_contract_document_approval_state);
    let state = vec![0xff; usize_of(size)];
    let segment = vec![b'p'; usize_of(limits.tasks.hold_bytes.min(w::CEILINGS.part_key_path_value_item))];
    for (field, state, segment) in [
        ("TaskContractDocumentApproval.state", state.as_slice(), None),
        ("PartKeyPath.value item", b"ok".as_slice(), Some(segment.as_slice())),
    ] {
        let contract = approval_contract(state, segment);
        assert!(t::valid_contract(&limits.tasks, &contract));
        let row = task_row(contract);
        let document = d::task_from_row(core.domain.core(), &limits, PARTY, &row, AT).expect("stock task projection");
        let record = trips.document(d::Document::Task(Box::new(document)));
        trips.accepts(field, &record, |value| approval(task(value), state, segment));
    }

    let size = limits.tasks.result_bytes.min(w::CEILINGS.task_contract_document_approval_state);
    let kept = vec![0xff; usize_of(size)];
    let contract = approval_contract(&kept, None);
    assert!(t::valid_contract(&limits.tasks, &contract));
    let record = trips.goal(contract);
    trips.accepts("retained goal TaskContractDocumentApproval.state", &record, |value| {
        approval(goal(value), &kept, None)
    });

    let mut row = task_row(approval_contract(&state, None));
    row.phase = t::Phase::Ended(t::Ending::Done(t::TaskResult::Approved { state: state.clone().into(), words: None }));
    let document = d::result_from_row(core.domain.core(), &limits, PARTY, &row, AT).expect("stock result projection");
    // The result and its contract share the same state. Keep the fixture whole and
    // inspect the result as well as the contract it carries.
    let record = trips.document(d::Document::Result(Box::new(document)));
    trips.accepts("result ResultValueApprovedFields.state", &record, |value| {
        let c::ReadValue::Result(result) = value else { return false };
        matches!(&result.value, Some(c::ResultValue::Approved { state: got, words: None }) if got.as_ref() == state)
            && approval(result.details.as_ref().map(|details| &details.contract), &state, None)
    });
    let size = limits.tasks.result_bytes.min(limits.tasks.inbox_bytes).min(w::CEILINGS.word_result_approved_state);
    let state = vec![b's'; usize_of(size)];
    let record = trips.notice(t::ResultKind::Approved { state: state.clone().into(), words_present: false });
    trips.accepts("notice WordResultApproved.state", &record, |value| {
        matches!(word_result(value), Some(c::WordResult::Approved { state: got, words_present: false }) if got.bytes() == state)
    });
    trips.finish();
}
