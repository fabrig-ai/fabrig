//! Smith charter bytes from a committed domain assignment.
use super::{fixtures, host, responses_endpoint, root};
use jig_domain_accounts::{Event, FromComponent};
use jig_domain_link::{Form, Scheme};
use skein_lib::{Duration, Queue, Time, Token, len_u64};

const CHANNEL: Token = Token::new(7);
const ENDPOINT: u32 = 1;
const DIALECT: u32 = fixtures::DIALECT;
const MODEL: &[u8] = b"gpt-6.1-terra";
const WINDOW: u32 = 8_192;
const WORDS: &[u8] = b"Review the README examples and report whether they explain the public interface.";

fn settings(allowance: Option<u64>) -> crate::settings::Engine {
    let mut settings = fixtures::engine();
    settings.agent_charter_bytes = allowance;
    let jig = &mut settings.jig;
    jig.limits.core.people.amendment_bytes = jig.limits.core.tasks.spec_bytes;
    jig.llm.endpoints = Box::new([responses_endpoint(ENDPOINT)]);
    jig.llm.providers[0].name = b"openai".as_slice().into();
    jig.llm.providers[0].endpoint = Some(b"openai".as_slice().into());
    jig.provider_defaults = None;
    jig.llm.models[0].model.name = MODEL.into();
    for charter in &mut jig.charters {
        charter.policy.model.name = MODEL.into();
    }
    settings
}

fn claim(allowance: Option<u64>) -> (crate::Service, fixtures::FittedAssignment) {
    let store = fixtures::completed_store_for(settings(None));
    let mut service = fixtures::restored_with_key(settings(allowance), store);
    fixtures::sign_in_worker(&mut service, CHANNEL);

    // Script a bearer grant from the account component; no model or issuer is contacted.
    let engine = service.engine.as_mut().unwrap();
    engine.step(root::Event::Account(Event::Component(FromComponent::Granted {
        account: 0,
        generation: 2,
        valid: Duration::from_secs(30),
        form: Form::Credential(Scheme::Bearer),
    })));
    fixtures::settle_root(&mut service, &mut Queue::uncapped());
    let assignment = fixtures::claim_chat_with_words(&mut service, WORDS);
    (service, assignment)
}

fn expected_charter(assignment: &root::Assignment) -> smith_domain_run::Charter {
    use smith_domain_run::Section;

    let mut charter = root::charter::from_assignment(assignment, Box::new([]));
    let task = skein_lib::bytes::concat(&[
        WORDS,
        b"\n[Report: at most 32 bytes]\n[This task: 1, in project 1]\n[Requested by person 1, Owner]\n",
    ]);
    charter.brief.sections = Box::new([
        Section { title: b"Task".as_slice().into(), text: task },
        Section { title: b"Notes".as_slice().into(), text: b"No notes\n".as_slice().into() },
    ]);
    charter.llm.context_reference = Some(WINDOW);
    charter
}

fn smith_bytes(charter: &smith_domain_run::Charter) -> Box<[u8]> {
    use smith_protocol_translate::{Endpoint, Endpoints, encode_charter};

    let names = skein_lib::List::from_boxed(Box::new([Endpoint {
        number: ENDPOINT,
        dialect: DIALECT,
        name: b"openai".as_slice().into(),
    }]));
    encode_charter(charter, &smith_charter::CEILINGS, &Endpoints::new(names)).expect("Smith encodes the witness")
}

#[test]
fn a_committed_assignment_encodes_its_cut_brief_and_selected_route() {
    const CUT: u64 = 80;
    let (_, (assignment, _)) = claim(None);
    let whole = expected_charter(&assignment);
    let full = smith_bytes(&whole);
    let allowance = len_u64(full.len()).max(whole.owned_bytes().unwrap()) - CUT;
    let (service, delivered) = claim(Some(allowance));
    let (assignment, fitted) = &delivered;
    assert_eq!(fitted.routes.main(), Some(root::charter_fit::ContextRoute::OpenAiResponses));
    assert_eq!(fitted.charter.llm.context_reference, None, "the domain leaves the reference unresolved");

    let mut expected = expected_charter(assignment);
    let brief = ::core::mem::replace(&mut expected.brief.sections, Box::new([]));
    let surcharge = len_u64(smith_bytes(&expected).len()).saturating_sub(expected.owned_bytes().unwrap());
    expected.brief.sections = brief;
    temper_protocol_brief::fit_brief_bytes(&mut expected, allowance - surcharge);
    let [task] = expected.brief.sections.as_ref() else { panic!("the cut keeps the task section") };
    assert_eq!(task.title.as_ref(), b"Task");
    assert!(task.text.starts_with(b"Review the README"));
    assert!(skein_lib::bytes::find(&task.text, b"[cut ").is_some());
    let expected = smith_bytes(&expected);

    let engine = service.engine.as_ref().unwrap();
    assert_eq!(engine.env.limits.assignment.charter_bytes, allowance);
    // The sender has room for the original brief but must encode only the domain's cut.
    let limits = root::AssignmentLimits { charter_bytes: len_u64(full.len()), ..engine.env.limits.assignment };
    let sent = engine.workers.encoded_assignment(Time::ZERO, CHANNEL, delivered, limits, &engine.values).unwrap();
    let jig_protocol_engine_workers::Event::Down { channel, down: host::LinkDown::Assign { assignment }, .. } = sent
    else {
        panic!("assignment encodes")
    };
    assert_eq!(channel, CHANNEL);
    let actual = assignment.assignment.charter;
    assert!(
        actual == expected,
        "the link carries the independently fitted Smith bytes (sent {} bytes, expected {})",
        actual.len(),
        expected.len(),
    );
}
