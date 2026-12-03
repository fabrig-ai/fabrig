use super::kit;
use jig_client::contract as c;
use jig_client_protocol_link::{Limits, translate};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_domain_core::reads;
use jig_domain_tasks as t;
use jig_protocol_config::Engine;
use jig_protocol_engine_clients::{Private, translate as engine};
use jig_tasks_kit::{PERSON, PERSON_PARTY, PROJECT, TASK};
use skein_lib::{Reader, Wall, Writer};

// A goal whose words and parameter each exceed the shells' short text bound,
// but fit together under stock's tasks.spec_bytes (client-bounds.notes.md, 1).
const SPEC_BYTES: usize = 4_000;
// Stock's people.words, the admission bound for a person's rejection reason.
const REASON_BYTES: usize = 8_192;
const GOAL_WORDS: [u8; SPEC_BYTES] = [b'w'; SPEC_BYTES];
const PARAMETER: [u8; SPEC_BYTES] = [b'p'; SPEC_BYTES];
const REASON: [u8; REASON_BYTES] = [b'r'; REASON_BYTES];
const PARAMETER_NAME: u32 = 1;
const PROPOSAL: u64 = 1;
const REJECTION_MESSAGE: u64 = 1;
const DECISION_TIME: Wall = Wall::from_nanos(1);
const PROPOSED_AT: Wall = Wall::EPOCH;
const PENDING: t::PersonProposalState = t::PersonProposalState::Pending { since: PROPOSED_AT };

fn rejected(reason: &[u8]) -> t::PersonProposalState {
    t::PersonProposalState::Rejected {
        by: PERSON_PARTY,
        reason: reason.into(),
        message: REJECTION_MESSAGE,
        at: DECISION_TIME,
    }
}

fn encode_proposal(stock: &Engine, words: &[u8], parameter: Option<&[u8]>, state: t::PersonProposalState) -> Box<[u8]> {
    let mut goal = jig_tasks_kit::person_report(TASK, &[], t::PersonAddress::Person(PERSON));
    goal.spec.words = words.into();
    if let Some(value) = parameter {
        goal.spec.parameters = Box::new([t::Parameter::Bytes { name: PARAMETER_NAME, value: value.into() }]);
    }
    let source = reads::Answer::Ended(Box::new(reads::Ended {
        value: reads::EndedValue::PersonProposal {
            proposal: Box::new(t::PersonProposal {
                proposer: PERSON,
                number: PROPOSAL,
                project: PROJECT,
                action: t::PersonAction::Batch(Box::new([goal])),
                reason: b"A proposed goal".as_slice().into(),
                state,
            }),
            decision: None,
        },
        at: None,
        by: None,
    }));
    let limits = &stock.limits.clients.wire;
    let record = engine::document(&source, &[], &Private::none(), limits).expect("engine projects the retained goal");
    let mut writer = Writer::new(skein_lib::length::usize_of(record.measure(limits).expect("fits the engine wire")));
    record.write(limits, &mut writer).expect("engine writes the measured document");
    writer.finish()
}

fn read_proposal(bytes: &[u8], shell: &str, limits: &Limits) -> Box<c::PersonProposal> {
    let value = translate::reads::value(bytes, limits).unwrap_or_else(|problem| {
        let wire = w::ReadValue::decode(limits.receiving(), &mut Reader::new(bytes));
        panic!("{shell}: proposal read failed: {problem:?} (receiving codec: {:?})", wire.err());
    });
    let c::ReadValue::Ended(ended) = value else { panic!("{shell}: expected the retained document") };
    let c::EndedValue::PersonProposal { proposal, .. } = ended.value else {
        panic!("{shell}: expected a person proposal")
    };
    proposal
}

fn check_parameter(spec: &c::Specification, shell: &str) {
    let [c::Parameter::Bytes { name, value }] = spec.parameters.as_slice() else {
        panic!("{shell}: expected a bytes parameter")
    };
    assert_eq!((*name, value.bytes()), (PARAMETER_NAME, PARAMETER.as_slice()), "{shell}");
}

fn check_rejection(state: &c::PersonProposalState, shell: &str) {
    let c::PersonProposalState::Rejected { reason, .. } = state else {
        panic!("{shell}: expected a rejected proposal")
    };
    assert_eq!(reason.bytes(), REASON, "{shell}");
}

#[test]
fn a_pending_person_proposals_specification_words_arrive_whole() {
    let bytes = encode_proposal(&kit::init_engine(true), &GOAL_WORDS, None, PENDING);
    for (shell, limits) in kit::links() {
        let proposal = read_proposal(&bytes, shell, &limits);
        assert_eq!(proposal.goal.spec.words.bytes(), GOAL_WORDS, "{shell}");
    }
}

#[test]
fn a_pending_person_proposals_bytes_parameter_arrives_whole() {
    let bytes = encode_proposal(&kit::init_engine(true), b"A goal", Some(&PARAMETER), PENDING);
    for (shell, limits) in kit::links() {
        check_parameter(&read_proposal(&bytes, shell, &limits).goal.spec, shell);
        let ceiling = w::CEILINGS.parameter_bytes_value;
        assert_eq!(
            (limits.wire().parameter_bytes_value, limits.receiving().parameter_bytes_value),
            (ceiling, ceiling),
            "{shell}: ParameterBytes.value",
        );
    }
}

#[test]
fn a_rejected_person_proposals_reason_arrives_whole() {
    let bytes = encode_proposal(&kit::init_engine(true), b"A goal", None, rejected(&REASON));
    for (shell, limits) in kit::links() {
        check_rejection(&read_proposal(&bytes, shell, &limits).state, shell);
        let ceiling = w::CEILINGS.person_proposal_state_rejected_reason;
        assert_eq!(
            (
                limits.wire().person_proposal_state_rejected_reason,
                limits.receiving().person_proposal_state_rejected_reason
            ),
            (ceiling, ceiling),
            "{shell}: PersonProposalStateRejected.reason",
        );
    }
}

#[test]
fn a_person_proposal_keeps_its_whole_specification_in_both_states() {
    let stock = kit::init_engine(true);
    let shells = kit::links();
    for (state, expected) in [
        (PENDING, c::PersonProposalState::Pending { since: PROPOSED_AT }),
        (
            rejected(&REASON),
            c::PersonProposalState::Rejected {
                by: c::Requester::Person(PERSON),
                reason: c::Text::new(REASON.as_slice().into(), u32::try_from(REASON_BYTES).expect("stock words bound"))
                    .expect("fixture reason"),
                message: REJECTION_MESSAGE,
                at: DECISION_TIME,
            },
        ),
    ] {
        let bytes = encode_proposal(&stock, &GOAL_WORDS, Some(&PARAMETER), state);
        for (shell, limits) in &shells {
            let proposal = read_proposal(&bytes, shell, limits);
            assert_eq!(proposal.goal.spec.words.bytes(), GOAL_WORDS, "{shell}");
            check_parameter(&proposal.goal.spec, shell);
            assert_eq!(proposal.state, expected, "{shell}");
        }
    }
}
