use super::{Encoding, Grant, bind_context, encode_charter, fitted_charter, text_tail};
use crate::{settings, tests::fixtures};
use jig_domain_link::{Form, Scheme};
use skein_lib::{Duration, len_u64};
use smith_domain_run::{Charter, Section};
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
    let mut charter = root::charter::build(&routed_assignment(settings));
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

fn compare_fit(
    [source, mut old]: [Charter; 2],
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

    bind_context(&mut old, &encoding.context_routes, routes).unwrap();
    assert_eq!(bytes, fitted_charter(old, encoding, allowance).expect("sender fits the charter"));
    (bound, bytes)
}

#[test]
fn down_encodes_only_the_selected_routes_with_the_independent_smith_bytes() {
    use super::{down, host, kit};
    use jig_domain_core::{CarriedModels, tasks::Tools};
    use skein_lib::{List, Time, Token};
    use smith_protocol_translate::{Endpoint, Endpoints};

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
    start.sections = Box::new([root::BriefSection {
        kind: root::BriefKind::Core(jig_domain_core::brief::Core::Task),
        body: root::BriefBody::Text("Review café.\n".repeat(130).into_bytes().into_boxed_slice()),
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
    let send = |start, bound| -> Result<Box<[u8]>, kit::Unencoded> {
        let limits = root::AssignmentLimits { charter_bytes: bound, ..fixtures::assignment_limits(&settings) };
        let event = down(start, &forges, &encoding, limits, &values, Token::new(8), Time::ZERO)?;
        let kit::Event::Down { down: host::LinkDown::Assign { assignment }, .. } = event else {
            panic!("assignment event")
        };
        Ok(assignment.assignment.charter)
    };
    let bare = root::charter::build(&start);
    let bare_bytes = encode(&bare);
    let unbound = send(start.clone(), len_u64(bare_bytes.len()).max(bare.owned_bytes().unwrap())).unwrap();
    let decoded = smith_protocol_translate::decode_charter(&unbound, &smith_charter::CEILINGS, &smith).unwrap();
    assert_eq!(decoded.llm.context_reference, None, "the sender must not select routes from the grants");
    assert_eq!(unbound, bare_bytes);

    start.model_routes = bindings.context_routes.select(&start.run, &start.grants);
    let mut expected = bare;
    expected.llm.context_reference = Some(475_000);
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
    assert_eq!(send(start.clone(), exact), Ok(full), "equality must keep every section");
    let bound = exact - 1;
    let brief = ::core::mem::replace(&mut expected.brief.sections, Box::new([]));
    let fixed_owned = expected.owned_bytes().unwrap();
    let fixed_wire = len_u64(encode(&expected).len());
    let (field, figure) = if fixed_owned >= fixed_wire {
        ("charter.fixed_owned", fixed_owned)
    } else {
        ("charter.fixed_encoded", fixed_wire)
    };
    let error = send(start.clone(), figure - 1).unwrap_err();
    assert_eq!((error.field, error.reason, error.figure, error.bound), (field, None, Some(figure), Some(figure - 1)));

    expected.brief.sections = brief;
    temper_protocol_brief::fit_brief_bytes(&mut expected, bound - fixed_wire.saturating_sub(fixed_owned));
    let cut = send(start.clone(), bound).expect("the brief can be cut");
    assert_eq!(cut, encode(&expected));
    assert_standalone_model(&start, terra, &encoding, &smith, expected.llm);
}

fn assert_standalone_model(
    start: &root::Assignment,
    model: jig_domain_core::Model,
    encoding: &Encoding,
    smith: &smith_protocol_translate::Endpoints,
    mut expected: smith_domain_run::charter::Llm,
) {
    use super::{host, model_given};
    use jig_domain_core::engine::host::GivenModel;
    use skein_lib::Token;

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
    let (unchanged, at_bound) = compare_fit([source(), source()], &unmatched, &bindings, &encoding, full);
    assert_eq!(unchanged, raw);
    assert_eq!(at_bound, bytes, "equality must keep every section");

    let (cut, cut_bytes) = compare_fit([source(), source()], &matched, &bindings, &encoding, full);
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
    let (_, grown) = compare_fit([source(), source()], &matched, &bindings, &encoding, full);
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
    let (cut, _) = compare_fit([source(), source()], &routes, &bindings, &encoding, CUT_ALLOWANCE);
    let before = source();
    assert_eq!(cut.models, before.models);
    assert_eq!(cut.llm.context_reference, Some(REFERENCE));
    assert_ne!(cut.brief, before.brief);
}

#[test]
fn fixed_refusals_name_the_same_measure_figure_and_bound() {
    let settings = settings();
    let encoding = fixtures::encoding(&settings);
    let bindings = settings::charter_bindings(&settings.jig);
    let routes = bindings.context_routes.select(&routed_assignment(&settings).run, &[grant(Scheme::Bearer)]);
    let mut bound = fixed(&settings);
    bind_context(&mut bound, &encoding.context_routes, &routes).unwrap();
    let owned = bound.owned_bytes().unwrap();
    let encoded = len_u64(encode_charter(&bound, &encoding).unwrap().len());
    assert!(encoded > owned);
    for (measure, figure, field) in
        [(Measure::FixedOwned, owned, "charter.fixed_owned"), (Measure::FixedEncoded, encoded, "charter.fixed_encoded")]
    {
        let allowance = figure - 1;
        let source = || with_brief(fixed(&settings));
        let refusal = fit(source(), &routes, &bindings, allowance).unwrap_err();
        assert_eq!(refusal, Refusal::Size { measure, figure, bound: allowance });
        assert_eq!(refusal.field(), field);
        let mut old = source();
        bind_context(&mut old, &encoding.context_routes, &routes).unwrap();
        let refusal = fitted_charter(old, &encoding, allowance).unwrap_err();
        assert_eq!((refusal.field, refusal.figure, refusal.bound), (field, Some(figure), Some(figure - 1)));
    }
}

#[test]
fn an_unknown_dialect_and_invalid_text_are_not_size_refusals() {
    let settings = settings();
    let encoding = fixtures::encoding(&settings);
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
    let old = fitted_charter(source(), &encoding, allowance).unwrap_err();
    assert_eq!((old.field, old.figure, old.bound), (refusal.field(), None, None));

    let source = || {
        let mut charter = source();
        charter.llm.dialect = 3;
        charter
    };
    let refusal = fit(source(), &ModelRoutes::empty(), &bindings, allowance).unwrap_err();
    assert_eq!(refusal, Refusal::Schema { field: "Charter.instructions", reason: skein_codec::Reason::Utf8 });
    let old = fitted_charter(source(), &encoding, allowance).unwrap_err();
    assert_eq!(
        (old.field, old.reason, old.figure, old.bound),
        (refusal.field(), Some(skein_codec::Reason::Utf8), None, None)
    );
}
