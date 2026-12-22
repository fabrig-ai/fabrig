use super::{Encoding, Grant, bind_context, down, encode_charter, host, kit, text_tail};
use crate::{settings, tests::fixtures};
use alloc::boxed::Box;
use jig_domain_core::{CarriedModels, tasks::Tools};
use jig_domain_link::{Form, Scheme};
use skein_lib::{Duration, List, Time, Token, len_u64};
use smith_domain_run::{Charter, Section};
use smith_protocol_translate::{Endpoint, Endpoints};
use temper_engine_domain::{
    self as root,
    charter_fit::{Bindings, Measure, ModelRoutes, Refusal, fit},
};

const ROUTE: u32 = 1;
const UNUSED: u32 = 2;
const ACCOUNT: u32 = 17;
const TERRA: &[u8] = b"gpt-6.1-terra";
const REFERENCE: u32 = 475_000;

fn stock_route(name: &[u8]) -> jig_protocol_config::Endpoint {
    for provider in temper_engine_service_stock::providers() {
        for endpoint in provider.endpoints {
            if endpoint.name.as_ref() == name {
                return endpoint;
            }
        }
    }
    panic!("stock route {name:?}");
}

fn settings() -> settings::Engine {
    let mut settings = fixtures::engine();
    let mut route = stock_route(b"openai");
    route.number = ROUTE;
    let unused = jig_protocol_config::Endpoint { number: UNUSED, name: b"unused".as_slice().into(), ..route.clone() };
    settings.jig.llm.endpoints = Box::new([route, unused]);
    settings
}

fn routed_assignment(settings: &settings::Engine) -> root::Assignment {
    let mut assignment = fixtures::assignment_with_settings(fixtures::repository(7, b"acme", b"shop"), settings);
    let model = &mut assignment.run.policy.model;
    model.endpoint = ROUTE;
    model.dialect = 3;
    model.name = TERRA.into();
    model.window = 1_048_576;
    assignment.run.sources = Box::new([Some(ACCOUNT)]);
    assignment.run.policy.alternatives = Box::new([]);
    assignment
}

fn fixed(settings: &settings::Engine) -> Charter {
    let mut charter = root::charter::from_assignment(&routed_assignment(settings), Box::new([]));
    charter.instructions = b"Review the change.".as_slice().into();
    charter.grants.host_tools = Box::new([]);
    charter
}

fn with_brief(mut charter: Charter) -> Charter {
    const EARLIER: &[u8] = b"Earlier turn; non-text byte: \0";
    let kept = "café".repeat(200);
    let mut tail = skein_lib::Writer::new(EARLIER.len().checked_add(kept.len()).unwrap());
    tail.put(EARLIER).unwrap();
    tail.put(kept.as_bytes()).unwrap();
    charter.brief.sections = Box::new([
        Section { title: b"Task".as_slice().into(), text: b"Review the change.".as_slice().into() },
        Section { title: b"Transcript tail".as_slice().into(), text: text_tail(&tail.finish()) },
    ]);
    charter
}

const fn grant(scheme: Scheme) -> Grant {
    Grant { form: Form::Credential(scheme), account: ACCOUNT, generation: 1, valid: Duration::from_secs(30) }
}

// Use Smith's measured framing to budget the cut, independently of the
// engine's endpoint and route measurements.
fn cut_expected(charter: &mut Charter, bound: u64, smith: &Endpoints) {
    let brief = ::core::mem::replace(&mut charter.brief.sections, Box::new([]));
    let owned = charter.owned_bytes().unwrap();
    let wire =
        len_u64(smith_protocol_translate::encode_charter(charter, &smith_charter::CEILINGS, smith).unwrap().len());
    charter.brief.sections = brief;
    let brief_bound = bound.checked_sub(wire.saturating_sub(owned)).expect("the fixed charter fits");
    temper_protocol_brief::fit_brief_bytes(charter, brief_bound);
}

fn compare_fit(
    source: Charter,
    mut expected: Charter,
    routes: &ModelRoutes,
    bindings: &Bindings,
    encoding: &Encoding,
    allowance: u64,
) -> (Charter, Box<[u8]>) {
    let mut bound = fit(source, routes, bindings, allowance).expect("engine fits the charter");
    assert_eq!(bound.llm.context_reference, None);
    for llm in &bound.models {
        assert_eq!(llm.context_reference, None);
    }
    bind_context(&mut bound, &encoding.context_routes, routes).unwrap();
    let bytes = encode_charter(&bound, encoding).expect("fitted charter encodes without refitting");
    assert!(len_u64(bytes.len()) <= allowance);
    assert!(bound.owned_bytes().unwrap() <= allowance);

    let whole = smith_protocol_translate::encode_charter(&expected, &smith_charter::CEILINGS, &encoding.endpoints)
        .expect("Smith encodes the whole fixture");
    if len_u64(whole.len()).max(expected.owned_bytes().unwrap()) > allowance {
        cut_expected(&mut expected, allowance, &encoding.endpoints);
    }
    let expected = smith_protocol_translate::encode_charter(&expected, &smith_charter::CEILINGS, &encoding.endpoints)
        .expect("Smith encodes the expected charter");
    assert_eq!(bytes, expected);
    (bound, bytes)
}

#[test]
fn down_encodes_only_the_selected_routes_with_the_independent_smith_bytes() {
    const CLAUDE_ROUTE: u32 = 19;
    const PROGRAM_ACCOUNT: u32 = 23;
    const KEY_ACCOUNT: u32 = 25;
    const CLAUDE_WINDOW: u32 = 600_000;

    let mut settings = settings();
    let mut claude = stock_route(b"anthropic");
    claude.number = CLAUDE_ROUTE;
    settings.jig.llm.endpoints[1] = claude;
    let encoding = fixtures::encoding(&settings);
    let bindings = settings::charter_bindings(&settings.jig);
    let mut start = routed_assignment(&settings);
    let terra = start.run.policy.model.clone();
    let mut sonnet = terra.clone();
    sonnet.endpoint = CLAUDE_ROUTE;
    sonnet.dialect = 2;
    sonnet.name = b"claude-sonnet-5-5".as_slice().into();
    sonnet.window = CLAUDE_WINDOW;
    start.run.policy.alternatives = Box::new([terra.clone(), sonnet, terra.clone()]);
    start.run.sources = Box::new([Some(ACCOUNT), Some(ACCOUNT), Some(PROGRAM_ACCOUNT), Some(KEY_ACCOUNT)]);
    start.run.carried_models = CarriedModels::Named { omitted: 1, more: true };
    start.run.policy.tools = Tools(0);
    start.grants = Box::new([
        grant(Scheme::Bearer),
        Grant {
            account: PROGRAM_ACCOUNT,
            form: Form::Program(jig_domain_link::SourceName::new(b"test-source").unwrap()),
            ..grant(Scheme::Bearer)
        },
        Grant { account: KEY_ACCOUNT, ..grant(Scheme::Key) },
    ]);
    let words = "Review café.\n".repeat(130).into_bytes().into_boxed_slice();
    let gathered_text_bytes = len_u64(words.len());
    let sections = Box::new([root::BriefSection {
        kind: root::BriefKind::Core(jig_domain_core::brief::Core::Task),
        body: root::BriefBody::Text(words),
    }]);

    let mut entries = List::with_capacity(2);
    for (number, dialect, name) in [(ROUTE, 3, b"openai".as_slice()), (CLAUDE_ROUTE, 2, b"anthropic")] {
        entries.push(Endpoint { number, dialect, name: name.into() }).unwrap();
    }
    let smith = Endpoints::new(entries);
    let encode = |charter: &Charter| {
        smith_protocol_translate::encode_charter(charter, &smith_charter::CEILINGS, &smith).unwrap()
    };
    let forges = fixtures::forge_table(&fixtures::forges());
    let values = crate::values::Values::new(0, 0);
    let send = |charter, routes, bound| {
        let fitted = Box::new(root::FittedCharter { charter, routes, gathered_text_bytes });
        let limits = root::AssignmentLimits { charter_bytes: bound, ..fixtures::assignment_limits(&settings) };
        let event = down((start.clone(), fitted), &forges, &encoding, limits, &values, Token::new(8), Time::ZERO)
            .expect("the fixture workspace encodes");
        let kit::Event::Down { down: host::LinkDown::Assign { assignment }, .. } = event else {
            panic!("assignment event")
        };
        assignment.assignment.charter
    };
    let bare = || root::charter::from_assignment(&start, sections.clone());
    let whole = bare();
    let bare_bytes = encode(&whole);
    let unbound_limit = len_u64(bare_bytes.len()).max(whole.owned_bytes().unwrap());
    let unselected = ModelRoutes::empty();
    let unbound = fit(whole, &unselected, &bindings, unbound_limit).unwrap();
    let unbound = send(unbound, unselected, unbound_limit);
    let decoded = smith_protocol_translate::decode_charter(&unbound, &smith_charter::CEILINGS, &smith).unwrap();
    assert_eq!(decoded.llm.context_reference, None, "the sender must not select routes from the grants");
    assert_eq!(unbound, bare_bytes);

    let routes = bindings.context_routes.select(&start.run, &start.grants);
    let mut expected = bare();
    expected.llm.context_reference = Some(REFERENCE);
    let [carried_sonnet, carried_key] = expected.models.as_mut() else { panic!("two carried models") };
    assert_eq!(
        (carried_sonnet.endpoint.0, carried_sonnet.dialect, carried_sonnet.account),
        (CLAUDE_ROUTE, 2, Some(PROGRAM_ACCOUNT))
    );
    assert_eq!((carried_key.endpoint.0, carried_key.dialect, carried_key.account), (ROUTE, 3, Some(KEY_ACCOUNT)));
    carried_sonnet.context_reference = Some(CLAUDE_WINDOW);
    assert_eq!(carried_key.context_reference, None);

    let full = encode(&expected);
    let exact = len_u64(full.len()).max(expected.owned_bytes().unwrap());
    let fitted = fit(bare(), &routes, &bindings, exact).expect("the whole charter fits exactly");
    assert_eq!(send(fitted, routes.clone(), exact), full, "equality must keep every section");

    let mut fixed = smith_protocol_translate::decode_charter(&full, &smith_charter::CEILINGS, &smith).unwrap();
    fixed.brief.sections = Box::new([]);
    let owned = fixed.owned_bytes().unwrap();
    let wire = len_u64(encode(&fixed).len());
    let (measure, figure) = if owned >= wire { (Measure::FixedOwned, owned) } else { (Measure::FixedEncoded, wire) };
    let bound = figure - 1;
    assert_eq!(fit(bare(), &routes, &bindings, bound), Err(Refusal::Size { measure, figure, bound }));

    let bound = exact - 1;
    cut_expected(&mut expected, bound, &smith);
    let fitted = fit(bare(), &routes, &bindings, bound).expect("the brief can be cut");
    let cut = send(fitted, routes, exact);
    assert!(cut.len() < full.len(), "the roomier sender must not restore the cut brief");
    let decoded = smith_protocol_translate::decode_charter(&cut, &smith_charter::CEILINGS, &smith).unwrap();
    assert_eq!(decoded.llm.context_reference, Some(REFERENCE));
    assert_eq!(decoded.models[0].context_reference, Some(CLAUDE_WINDOW));
    assert_eq!(decoded.models[1].context_reference, None);
    assert_eq!(cut, encode(&expected));
    assert_standalone_model(&start, terra, &encoding, &smith, expected.llm);
}

fn assert_standalone_model(
    start: &root::Assignment,
    model: jig_domain_core::Model,
    encoding: &Encoding,
    smith: &Endpoints,
    mut expected: smith_domain_run::charter::Llm,
) {
    use super::model_given;
    use jig_domain_core::engine::host::GivenModel;

    let call = b"model-call".as_slice();
    let run = Token::new(start.task);
    let attempt = Token::new(start.attempt);
    let reply = model_given(GivenModel { run, attempt, call: call.into(), model, account: ACCOUNT }, encoding);
    let host::LinkDown::ModelGiven {
        run: actual_run,
        attempt: actual_attempt,
        call: name,
        answer: host::ModelAnswer::Llm(bytes),
    } = reply
    else {
        panic!("model reply: {reply:?}")
    };
    assert_eq!((actual_run, actual_attempt, name.as_ref()), (run, attempt, call));
    expected.context_reference = None;
    assert_eq!(bytes, smith_protocol_translate::encode_llm(&expected, smith).unwrap());
}

#[test]
fn a_bound_context_reference_can_force_a_wire_only_cut() {
    let mut settings = settings();
    let encoding = fixtures::encoding(&settings);
    let source = || with_brief(fixed(&settings));
    let routes = settings::charter_bindings(&settings.jig).context_routes;
    let run = routed_assignment(&settings).run;
    let unmatched = routes.select(&run, &[grant(Scheme::Key)]);
    let matched = routes.select(&run, &[grant(Scheme::Bearer)]);
    let raw = source();
    let bytes = encode_charter(&raw, &encoding).unwrap();
    let full = len_u64(bytes.len());
    assert!(raw.owned_bytes().unwrap() <= full);
    let bindings = settings::charter_bindings(&settings.jig);
    let (unchanged, at_bound) = compare_fit(source(), source(), &unmatched, &bindings, &encoding, full);
    assert_eq!(unchanged, raw);
    assert_eq!(at_bound, bytes, "equality must keep every section");

    let with_reference = |mut charter: Charter| {
        charter.llm.context_reference = Some(REFERENCE);
        charter
    };
    let (cut, cut_bytes) = compare_fit(source(), with_reference(source()), &matched, &bindings, &encoding, full);
    assert_eq!(cut.llm.context_reference, Some(REFERENCE));
    assert_eq!(cut.brief.sections[0], raw.brief.sections[0]);
    let tail = &cut.brief.sections[1].text;
    assert!(tail.starts_with(b"[earlier bytes not text, cut]\n"));
    assert!(tail.ends_with(b" bytes; whole: the task's activity]\n"));
    assert!(skein_lib::bytes::is_utf8(tail));

    // Only the assigned endpoint contributes, even if another configured name is longer.
    settings.jig.llm.endpoints[1].name = Box::new([b'x'; 64]);
    let encoding = fixtures::encoding(&settings);
    let bindings = settings::charter_bindings(&settings.jig);
    let source = || with_brief(fixed(&settings));
    let (_, grown) = compare_fit(source(), with_reference(source()), &matched, &bindings, &encoding, full);
    assert_eq!(grown, cut_bytes);
}

#[test]
fn carried_speed_and_its_own_endpoint_survive_a_brief_cut() {
    const CUT_ALLOWANCE: u64 = 700;
    let mut settings = settings();
    settings.jig.llm.endpoints[1].name = Box::new([b'x'; 64]);
    let encoding = fixtures::encoding(&settings);
    let bindings = settings::charter_bindings(&settings.jig);
    let source = || {
        let mut charter = fixed(&settings);
        let mut carried = charter.llm.clone();
        carried.endpoint.0 = UNUSED;
        carried.model = b"carried".as_slice().into();
        carried.speed = Some(smith_domain_run::charter::Speed {
            name: b"fast".as_slice().into(),
            also: Box::new([b"priority".as_slice().into()]),
            prices: carried.prices,
        });
        charter.models = Box::new([carried]);
        with_brief(charter)
    };
    let routes = bindings.context_routes.select(&routed_assignment(&settings).run, &[grant(Scheme::Bearer)]);
    let mut expected = source();
    expected.llm.context_reference = Some(REFERENCE);
    let (cut, _) = compare_fit(source(), expected, &routes, &bindings, &encoding, CUT_ALLOWANCE);
    let before = source();
    assert_eq!(cut.models, before.models);
    assert_eq!(cut.llm.context_reference, Some(REFERENCE));
    assert_ne!(cut.brief, before.brief);
}

#[test]
fn fixed_refusals_name_the_measure_figure_and_bound() {
    let settings = settings();
    let encoding = fixtures::encoding(&settings);
    let bindings = settings::charter_bindings(&settings.jig);
    let routes = bindings.context_routes.select(&routed_assignment(&settings).run, &[grant(Scheme::Bearer)]);
    let mut bound = fixed(&settings);
    bound.llm.context_reference = Some(REFERENCE);
    let owned = bound.owned_bytes().unwrap();
    let encoded = len_u64(encode_charter(&bound, &encoding).unwrap().len());
    assert!(encoded > owned);
    for (measure, figure, field) in
        [(Measure::FixedOwned, owned, "charter.fixed_owned"), (Measure::FixedEncoded, encoded, "charter.fixed_encoded")]
    {
        let allowance = figure - 1;
        let refusal = fit(with_brief(fixed(&settings)), &routes, &bindings, allowance).unwrap_err();
        assert_eq!(refusal, Refusal::Size { measure, figure, bound: allowance });
        assert_eq!(refusal.field(), field);
    }
}

#[test]
fn an_unknown_dialect_and_invalid_text_are_not_size_refusals() {
    let settings = settings();
    let allowance = fixtures::assignment_limits(&settings).charter_bytes;
    let bindings = settings::charter_bindings(&settings.jig);
    let source = || {
        let mut charter = fixed(&settings);
        charter.llm.dialect = 2;
        charter.instructions = Box::new([0xff]);
        charter
    };
    let refusal = fit(source(), &ModelRoutes::empty(), &bindings, allowance).unwrap_err();
    assert_eq!(refusal, Refusal::Endpoint { number: ROUTE, dialect: 2 });
    assert_eq!(refusal.field(), "charter.endpoints");

    let source = || {
        let mut charter = source();
        charter.llm.dialect = 3;
        charter
    };
    let refusal = fit(source(), &ModelRoutes::empty(), &bindings, allowance).unwrap_err();
    assert_eq!(refusal, Refusal::Schema { field: "Charter.instructions", reason: skein_codec::Reason::Utf8 });
    assert_eq!(refusal.field(), "Charter.instructions");
}
