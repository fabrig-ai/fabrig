use super::{Encoding, Grant, bind_context, encode_charter, fitted_charter, text_tail};
use crate::{settings, tests::fixtures};
use jig_domain_link::{Form, Scheme};
use skein_lib::{Duration, len_u64};
use smith_domain_run::{Charter, Section};
use temper_engine_domain::charter_fit::{Bindings, Measure, Refusal, fit};

const ROUTE: u32 = 1;
const UNUSED: u32 = 2;
const ACCOUNT: u32 = 17;
const TERRA: &[u8] = b"gpt-6.1-terra";
const REFERENCE: u32 = 475_000;

fn responses_route() -> jig_protocol_config::Endpoint {
    for provider in temper_engine_service_stock::providers() {
        for endpoint in provider.endpoints {
            if endpoint.name.as_ref() == b"openai" {
                return endpoint;
            }
        }
    }
    panic!("stock Responses route");
}

fn settings() -> settings::Engine {
    let mut settings = fixtures::engine();
    let mut route = responses_route();
    route.number = ROUTE;
    let unused = jig_protocol_config::Endpoint { number: UNUSED, name: b"unused".as_slice().into(), ..route.clone() };
    settings.jig.llm.endpoints = Box::new([route, unused]);
    settings
}

fn fixed(settings: &settings::Engine) -> Charter {
    let assignment = fixtures::assignment_with_settings(fixtures::repository(7, b"acme", b"shop"), settings);
    let mut charter = temper_engine_domain::charter::build(&assignment);
    charter.instructions = b"Review the change.".as_slice().into();
    charter.grants.host_tools = Box::new([]);
    charter.models = Box::new([]);
    charter.llm.endpoint.0 = ROUTE;
    charter.llm.dialect = 3;
    charter.llm.account = Some(ACCOUNT);
    charter.llm.model = TERRA.into();
    charter.llm.window = 1_048_576;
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
    grants: &[Grant],
    bindings: &Bindings,
    encoding: &Encoding,
    allowance: u64,
) -> (Charter, Box<[u8]>) {
    let mut bound = fit(source, grants, bindings, allowance).expect("engine fits the charter");
    assert_eq!(bound.llm.context_reference, None);
    for llm in &bound.models {
        assert_eq!(llm.context_reference, None);
    }
    bind_context(&mut bound, &encoding.context_routes, grants);
    let bytes = encode_charter(&bound, encoding).expect("fitted charter encodes without refitting");
    assert!(len_u64(bytes.len()) <= allowance);
    assert!(bound.owned_bytes().unwrap() <= allowance);

    bind_context(&mut old, &encoding.context_routes, grants);
    assert_eq!(bytes, fitted_charter(old, encoding, allowance).expect("sender fits the charter"));
    (bound, bytes)
}

#[test]
fn a_bound_context_reference_can_force_a_wire_only_cut() {
    let mut settings = settings();
    let encoding = fixtures::encoding(&settings);
    let source = || with_brief(fixed(&settings));
    let unmatched = [grant(Scheme::Key)];
    let matched = [grant(Scheme::Bearer)];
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
    let grants = [grant(Scheme::Bearer)];
    let (cut, _) = compare_fit([source(), source()], &grants, &bindings, &encoding, CUT_ALLOWANCE);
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
    let grants = [grant(Scheme::Bearer)];
    let mut bound = fixed(&settings);
    bind_context(&mut bound, &encoding.context_routes, &grants);
    let owned = bound.owned_bytes().unwrap();
    let encoded = len_u64(encode_charter(&bound, &encoding).unwrap().len());
    assert!(encoded > owned);
    for (measure, figure, field) in
        [(Measure::FixedOwned, owned, "charter.fixed_owned"), (Measure::FixedEncoded, encoded, "charter.fixed_encoded")]
    {
        let allowance = figure - 1;
        let source = || with_brief(fixed(&settings));
        let refusal = fit(source(), &grants, &bindings, allowance).unwrap_err();
        assert_eq!(refusal, Refusal::Size { measure, figure, bound: allowance });
        assert_eq!(refusal.field(), field);
        let mut old = source();
        bind_context(&mut old, &encoding.context_routes, &grants);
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
    let refusal = fit(source(), &[], &bindings, allowance).unwrap_err();
    assert_eq!(refusal, Refusal::Endpoint { number: ROUTE, dialect: 2 });
    let old = fitted_charter(source(), &encoding, allowance).unwrap_err();
    assert_eq!((old.field, old.figure, old.bound), (refusal.field(), None, None));

    let source = || {
        let mut charter = source();
        charter.llm.dialect = 3;
        charter
    };
    let refusal = fit(source(), &[], &bindings, allowance).unwrap_err();
    assert_eq!(refusal, Refusal::Schema { field: "Charter.instructions", reason: skein_codec::Reason::Utf8 });
    let old = fitted_charter(source(), &encoding, allowance).unwrap_err();
    assert_eq!(
        (old.field, old.reason, old.figure, old.bound),
        (refusal.field(), Some(skein_codec::Reason::Utf8), None, None)
    );
}
