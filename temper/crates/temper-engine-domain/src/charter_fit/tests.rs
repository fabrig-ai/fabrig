use super::{Bindings, ContextRoutes, EndpointRef, EndpointSize, ModelRoutes, fit, size::measure};
use jig_domain_link::{Form, Grant, Scheme};
use skein_lib::{Duration, List, len_u64};
use smith_charter::v5::CEILINGS;
use smith_domain_run::charter::{Endpoint, Grants, Llm, Reserve, Speed, Tools};
use smith_domain_run::outcome::{ChangeSpec, FieldRule, ItemRule, ItemSpec, OutcomeSpec, TextSpec, VerdictRule};
use smith_domain_run::{Brief, Budget, Charter, Conventions, HostEffect, HostTool, Mode, Prices, Section};
use smith_protocol_translate::{Endpoint as WireEndpoint, Endpoints, encode_charter};

const MAIN: u32 = 7;
const MAIN_DIALECT: u32 = 2;
const CARRIED: u32 = 11;
const CARRIED_DIALECT: u32 = 3;
const CARRIED_ACCOUNT: u32 = 17;
const DISPLAY_REFERENCE: u32 = 475_000;
const PRICES: Prices = Prices { input: 2, cached: 1, cache_write: None, output: 5, unit: 1_000 };

#[test]
fn measured_width_matches_the_smith_encoder() {
    let (bindings, endpoints) = endpoints();
    let grants = [Grant {
        account: CARRIED_ACCOUNT,
        generation: 1,
        form: Form::Credential(Scheme::Bearer),
        valid: Duration::from_secs(60),
    }];
    let mut run = temper_engine_step_kit::assignment::held_assignment().run;
    let mut carried = run.policy.model.clone();
    carried.endpoint = CARRIED;
    carried.dialect = CARRIED_DIALECT;
    carried.name = b"gpt-6.1-terra".as_slice().into();
    run.policy.alternatives = Box::new([carried]);
    run.sources = Box::new([None, Some(CARRIED_ACCOUNT)]);
    let routes = bindings.context_routes.select(&run, &grants);
    let mut over = rich();
    let brief = &mut over.brief.sections[0].text;
    *brief = "Review café.\n".repeat(150).into_bytes().into_boxed_slice();
    let full = brief.len();
    let cut = fit(over, &routes, &bindings, 1_024).expect("fixed part and cut brief fit");
    let kept = &cut.brief.sections[0].text;
    assert!(kept.len() < full && kept.ends_with(b" bytes; whole: the task's activity]\n"));
    let none = ModelRoutes::empty();
    let cases: [(&str, Charter, &ModelRoutes, &[u32]); 3] = [
        ("rich", rich(), &routes, &[DISPLAY_REFERENCE]),
        ("small", small(), &none, &[]),
        ("cut", cut, &routes, &[DISPLAY_REFERENCE]),
    ];
    for (name, mut charter, routes, references) in cases {
        let measured = measure(&charter, routes, &bindings).expect("bounded charter");
        // Only the encoder's input gets the resolved display reference.
        for (llm, reference) in charter.models.iter_mut().zip(references) {
            llm.context_reference = Some(*reference);
        }
        let encoded = encode_charter(&charter, &CEILINGS, &endpoints).expect("Smith encodes the fixture");
        assert_eq!(measured, len_u64(encoded.len()), "{name}");
    }
}

fn endpoints() -> (Bindings, Endpoints) {
    let mut entries = List::uncapped();
    let mut sizes = List::uncapped();
    for (number, dialect, name) in
        [(MAIN, MAIN_DIALECT, b"primary".as_slice()), (CARRIED, CARRIED_DIALECT, b"extra-responses".as_slice())]
    {
        entries.push(WireEndpoint { number, dialect, name: name.into() }).unwrap();
        sizes.push(EndpointSize { number, dialect, name_bytes: name.len().try_into().unwrap() }).unwrap();
    }
    let context_routes = ContextRoutes {
        openai_responses: Some(EndpointRef { number: CARRIED, dialect: CARRIED_DIALECT }),
        ..ContextRoutes::NONE
    };
    (Bindings { endpoints: sizes.into_boxed(), context_routes }, Endpoints::new(entries))
}

fn llm(number: u32, dialect: u32, model: &[u8]) -> Llm {
    Llm {
        endpoint: Endpoint(number),
        dialect,
        model: model.into(),
        account: None,
        effort: None,
        window: 1_048_576,
        context_reference: None,
        output: 1_024,
        prices: PRICES,
        speed: None,
    }
}

fn small() -> Charter {
    Charter {
        mode: Mode::Finite,
        conversation: false,
        resume: false,
        waiting: Duration::ZERO,
        instructions: Box::default(),
        brief: Brief { sections: Box::default() },
        conventions: None,
        grants: Grants {
            contract: 1,
            wait: false,
            deliver: None,
            save: false,
            tools: Tools { inspect: false, modify: false, shell: false },
            agents: false,
            host_tools: Box::default(),
        },
        outcome: OutcomeSpec { change: None, verdicts: Box::default(), report: None, failure: None },
        budget: Budget { turns: 4, spend: 100, time: Duration::from_secs(60) },
        reserve: Reserve { turns: 1, time: Duration::from_secs(10) },
        llm: llm(MAIN, MAIN_DIALECT, b"main-model"),
        models: Box::default(),
        check_timeout: None,
        more: None,
    }
}

fn rich() -> Charter {
    let mut charter = small();
    charter.instructions = b"Review the change.".as_slice().into();
    charter.brief.sections =
        Box::new([Section { title: b"Task".as_slice().into(), text: "Review café.".as_bytes().into() }]);
    charter.conventions =
        Some(Conventions { guide: b"GUIDE.md".as_slice().into(), hooks: Some(b"hooks".as_slice().into()) });
    charter.check_timeout = Some(Duration::from_secs(10));
    charter.more = Some(b"Other models are available.".as_slice().into());
    charter.grants.agents = true;
    charter.grants.host_tools = Box::new([HostTool {
        reserve: false,
        name: b"read_note".as_slice().into(),
        description: b"Read a note.".as_slice().into(),
        schema: b"{}".as_slice().into(),
        effect: HostEffect::Read,
        timeout: Duration::from_secs(2),
    }]);
    let change = ChangeSpec { checks_must_pass: true, fields: fields() };
    charter.grants.deliver = Some(change.clone());
    charter.outcome = OutcomeSpec {
        report: Some(TextSpec { max: 256, fields: fields() }),
        verdicts: Box::new([VerdictRule {
            name: b"review".as_slice().into(),
            text_max: 128,
            fields: fields(),
            items: ItemSpec {
                min: 0,
                max: 4,
                kinds: Box::new([ItemRule { kind: b"finding".as_slice().into(), fields: fields() }]),
            },
        }]),
        change: Some(change),
        failure: Some(TextSpec { max: 128, fields: fields() }),
    };
    charter.llm.effort = Some(b"low".as_slice().into());
    let prices = Prices { cache_write: Some(3), ..PRICES };
    charter.models = Box::new([Llm {
        account: Some(CARRIED_ACCOUNT),
        prices,
        speed: Some(Speed { name: b"fast".as_slice().into(), also: Box::new([b"priority".as_slice().into()]), prices }),
        ..llm(CARRIED, CARRIED_DIALECT, b"gpt-6.1-terra")
    }]);
    charter
}

fn fields() -> Box<[FieldRule]> {
    Box::new([FieldRule {
        name: b"detail".as_slice().into(),
        max: 64,
        optional: true,
        line: Some(b"One line of detail.".as_slice().into()),
    }])
}
