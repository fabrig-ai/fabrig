//! Charter values become bounded wire policy (smith/docs/design/protocol/charter.md, sections 2
//! and 5). This translation retains no state, addresses or credentials;
//! `encode_charter` resolves domain endpoint names without admitting policy.
use crate::generated::charter as mapped;
use crate::{Endpoints, Error};
use alloc::boxed::Box;
use skein_codec::Reason;
use skein_lib::List;
use smith_charter as wire;
use smith_charter::Record;
use smith_domain::run;

/// Encode every declared charter form using the configured endpoint names.
pub fn encode_charter(
    source: &run::Charter,
    limits: &wire::v5::Limits,
    endpoints: &Endpoints,
) -> Result<Box<[u8]>, Error> {
    let mut brief = List::with_capacity(count(source.brief.sections.len())?);
    for section in &source.brief.sections {
        if brief.push(mapped::section_to_record(section)).is_err() {
            return Err(Error::Capacity);
        }
    }
    let mut host = List::with_capacity(count(source.grants.host_tools.len())?);
    for tool in &source.grants.host_tools {
        if host.push(mapped::host_tool_to_record(tool)).is_err() {
            return Err(Error::Capacity);
        }
    }
    let deliver = match &source.grants.deliver {
        Some(rule) => Some(mapped::change_rule_to_record(rule).or(Err(Error::Capacity))?),
        None => None,
    };
    let tools = wire::Tools {
        families: wire::Families {
            inspect: source.grants.tools.inspect,
            modify: source.grants.tools.modify,
            shell: source.grants.tools.shell,
            agents: source.grants.agents,
        },
        wait: source.grants.wait,
        deliver,
        save: source.grants.save,
        host,
        contract: source.grants.contract,
    };
    let contract = mapped::contract_to_record(&source.outcome).or(Err(Error::Capacity))?;
    let conventions = match &source.conventions {
        Some(paths) => Some(mapped::conventions_to_record(paths)),
        None => None,
    };
    let mut models = List::with_capacity(count(source.models.len())?);
    for model in &source.models {
        if models.push(llm_to_record(model, endpoints)?).is_err() {
            return Err(Error::Capacity);
        }
    }
    let record = wire::Charter {
        check_timeout: source.check_timeout,
        mode: mapped::mode_to_record(&source.mode),
        conversation: source.conversation,
        instructions: source.instructions.clone(),
        brief,
        tools,
        contract,
        conventions,
        budget: wire::Budget {
            turns: source.budget.turns,
            spend: source.budget.spend,
            time: source.budget.time,
            reserve: mapped::reserve_to_record(&source.reserve),
        },
        main: llm_to_record(&source.llm, endpoints)?,
        models,
        waiting: source.waiting,
        resume: source.resume,
        more: source.more.clone(),
    };
    match record.encode(limits) {
        Ok(bytes) => Ok(bytes),
        Err(problem) => Err(Error::CharterBody(problem)),
    }
}

/// Encode one LLM using the charter's current layout and configured endpoint names.
pub fn encode_llm(llm: &run::charter::Llm, endpoints: &Endpoints) -> Result<Box<[u8]>, Error> {
    match llm_to_record(llm, endpoints)?.encode(&wire::CEILINGS) {
        Ok(bytes) => Ok(bytes),
        Err(problem) => Err(Error::CharterBody(problem)),
    }
}

fn count(length: usize) -> Result<u32, Error> {
    match u32::try_from(length) {
        Ok(count) => Ok(count),
        Err(_) => Err(Error::Capacity),
    }
}

pub(super) fn verdict_rule_to_record(
    source: &run::outcome::VerdictRule,
) -> Result<wire::VerdictRule, wire::v5::Problem> {
    let kind_count =
        u32::try_from(source.items.kinds.len()).or(Err(wire::v5::paths::VERDICT_RULE_KINDS.problem(Reason::Bound)))?;
    let mut kinds = List::with_capacity(kind_count);
    for kind in &source.items.kinds {
        assert!(kinds.push(mapped::item_kind_to_record(kind)?).is_ok(), "one output per item kind");
    }
    let count =
        u32::try_from(source.fields.len()).or(Err(wire::v5::paths::VERDICT_RULE_FIELDS.problem(Reason::Bound)))?;
    let mut fields = List::with_capacity(count);
    for field in &source.fields {
        assert!(fields.push(mapped::field_rule_to_record(field)).is_ok(), "one output per field rule");
    }
    Ok(wire::VerdictRule {
        label: source.name.clone(),
        text_max: source.text_max,
        fields,
        least: source.items.min,
        most: source.items.max,
        kinds,
    })
}

pub(super) fn verdict_rule_to_domain(source: wire::VerdictRule) -> run::outcome::VerdictRule {
    let mut fields = List::with_capacity(source.fields.len());
    for field in source.fields.into_boxed() {
        assert!(fields.push(mapped::field_rule_to_domain(field)).is_ok(), "one output per field rule");
    }
    let mut kinds = List::with_capacity(source.kinds.len());
    for kind in source.kinds.into_boxed() {
        assert!(kinds.push(mapped::item_kind_to_domain(kind)).is_ok(), "one output per item kind");
    }
    run::outcome::VerdictRule {
        name: source.label,
        text_max: source.text_max,
        fields: fields.into_boxed(),
        items: run::outcome::ItemSpec { min: source.least, max: source.most, kinds: kinds.into_boxed() },
    }
}

fn llm_to_record(source: &run::charter::Llm, endpoints: &Endpoints) -> Result<wire::Llm, Error> {
    let endpoint = match endpoints.name_of(source.endpoint.0, source.dialect) {
        Some(name) => Box::from(name),
        None => return Err(Error::Endpoints),
    };
    Ok(wire::Llm {
        endpoint,
        account: source.account,
        model: source.model.clone(),
        effort: source.effort.clone(),
        window: source.window,
        context_reference: source.context_reference,
        output: source.output,
        prices: mapped::prices_to_record(&source.prices),
        speed: match &source.speed {
            Some(speed) => Some(mapped::speed_to_record(speed).or(Err(Error::Capacity))?),
            None => None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::{Buffer, Duration, Reader};

    #[test]
    fn optional_check_bounds_cross_the_charter_boundary() {
        let mut endpoints = List::with_capacity(1);
        endpoints.push(crate::Endpoint { name: Box::default(), number: 17, dialect: 23 }).expect("one endpoint");
        let endpoints = Endpoints::new(endpoints);
        let source = &charter_fixture();
        let mut charter = crate::decode_charter(source, &wire::CEILINGS, &endpoints).expect("smallest charter");
        assert_eq!(charter.check_timeout, None);
        for bound in [None, Some(Duration::from_secs(1)), Some(Duration::from_secs(86_400))] {
            charter.check_timeout = bound;
            let encoded = encode_charter(&charter, &wire::CEILINGS, &endpoints).expect("bounded charter");
            assert_eq!(crate::decode_charter(&encoded, &wire::CEILINGS, &endpoints), Ok(charter));
            charter = crate::decode_charter(source, &wire::CEILINGS, &endpoints).expect("smallest charter");
        }
    }

    #[test]
    fn both_lifecycle_modes_cross_the_charter_boundary() {
        let mut endpoints = List::with_capacity(1);
        endpoints.push(crate::Endpoint { name: Box::default(), number: 17, dialect: 23 }).expect("one endpoint");
        let endpoints = Endpoints::new(endpoints);
        let fixed_value = &charter_fixture();
        let charter =
            wire::Charter::decode(&wire::CEILINGS, &mut Reader::new(fixed_value)).expect("current fixed-rule value");
        let source = charter.encode(&wire::CEILINGS).expect("bounded charter");
        for mode in [run::Mode::Finite, run::Mode::Open] {
            let mut charter = crate::decode_charter(&source, &wire::CEILINGS, &endpoints).expect("known endpoint");
            charter.mode = mode;
            charter.grants.wait = true;
            charter.waiting = Duration::from_secs(30);
            let encoded = encode_charter(&charter, &wire::CEILINGS, &endpoints).expect("charter encodes");
            assert_eq!(crate::decode_charter(&encoded, &wire::CEILINGS, &endpoints), Ok(charter));
        }
        assert_eq!(crate::decode_charter(&[0, 3], &wire::CEILINGS, &endpoints), Err(run::Invalid::CharterVersion));
    }
    #[test]
    fn optional_main_and_child_speeds_cross_the_charter_boundary() {
        let mut endpoints = List::with_capacity(1);
        endpoints.push(crate::Endpoint { name: Box::default(), number: 17, dialect: 23 }).expect("one endpoint");
        let endpoints = Endpoints::new(endpoints);
        let source = charter_fixture();
        let mut charter = crate::decode_charter(&source, &wire::CEILINGS, &endpoints).expect("charter without speed");
        assert_eq!(charter.llm.speed, None);
        let mut child = charter.llm.clone();
        child.model = b"child".as_slice().into();
        child.speed = Some(run::charter::Speed {
            name: b"fast".as_slice().into(),
            also: Box::new([b"priority".as_slice().into()]),
            prices: run::Prices { input: 3, cached: 2, cache_write: Some(4), output: 9, unit: 100 },
        });
        charter.llm.speed = Some(run::charter::Speed {
            name: b"ultrafast".as_slice().into(),
            also: Box::default(),
            prices: run::Prices { input: 7, cached: 5, cache_write: None, output: 11, unit: 1000 },
        });
        charter.models = Box::new([child]);
        let encoded = encode_charter(&charter, &wire::CEILINGS, &endpoints).expect("bounded charter");
        assert_eq!(crate::decode_charter(&encoded, &wire::CEILINGS, &endpoints), Ok(charter));
    }

    #[test]
    fn finite_conversation_round_trips() {
        let mut entries = List::with_capacity(1);
        entries.push(crate::Endpoint { name: Box::default(), number: 17, dialect: 23 }).expect("one endpoint");
        let endpoints = Endpoints::new(entries);
        let mut charter =
            crate::decode_charter(&charter_fixture(), &wire::CEILINGS, &endpoints).expect("ordinary Finite charter");
        assert!(!charter.conversation);
        charter.conversation = true;
        let encoded = encode_charter(&charter, &wire::CEILINGS, &endpoints).expect("charter encodes");
        assert_eq!(crate::decode_charter(&encoded, &wire::CEILINGS, &endpoints), Ok(charter));
    }

    #[test]
    fn previous_charter_layout_defaults_more_to_none() {
        use skein_codec::layout::{Mode, Plan, Workspace};
        use skein_codec::schema;

        let before = wire::SCHEMA.replace("    more: option text 1024 = none\n", "");
        let source = skein_codegen::parse(&before).expect("preceding charter layout");
        let bytes = smallest_charter(&skein_codegen::fixed_values(&source));
        let old = schema::parse(before.as_bytes()).expect("preceding layout's text");
        let current = schema::parse(wire::SCHEMA.as_bytes()).expect("current layout's text");
        let plan = Plan::between(
            Mode::Read,
            &old,
            old.root(b"Charter", None).unwrap(),
            &[],
            &current,
            current.root(b"Charter", None).unwrap(),
            &[],
        )
        .expect("appended field derives a default");
        let mut work = Workspace::new();
        assert!(work.fit(&plan));
        let mut upgraded = Buffer::with_capacity(u32::try_from(bytes.len() + 1).unwrap());
        plan.convert(&bytes, &mut upgraded, &mut work).expect("converted charter");
        assert_eq!(upgraded.as_slice(), charter_fixture().as_ref());
        let charter = crate::decode_charter(upgraded.as_slice(), &wire::CEILINGS, &test_endpoints()).unwrap();
        assert_eq!(charter.more, None);
    }

    #[test]
    fn display_reference_can_be_dropped_for_an_older_worker() {
        use skein_codec::{
            layout::{Mode, Plan, Workspace},
            schema,
        };

        let before = wire::SCHEMA.replace(" droppable context_reference: option u32 = none", "");
        let old = schema::parse(before.as_bytes()).expect("older charter layout");
        let current = schema::parse(wire::SCHEMA.as_bytes()).expect("current charter layout");
        let old_root = old.root(b"Charter", None).unwrap();
        let current_root = current.root(b"Charter", None).unwrap();
        let down = Plan::between(Mode::Keep, &current, current_root, &[], &old, old_root, &[]).unwrap();
        let up = Plan::between(Mode::Read, &old, old_root, &[], &current, current_root, &[]).unwrap();
        let endpoints = test_endpoints();
        let mut charter = crate::decode_charter(&charter_fixture(), &wire::CEILINGS, &endpoints).unwrap();
        charter.llm.window = 1_048_576;
        charter.llm.context_reference = Some(475_000);
        let bytes = encode_charter(&charter, &wire::CEILINGS, &endpoints).unwrap();
        assert_eq!(crate::decode_charter(&bytes, &wire::CEILINGS, &endpoints), Ok(charter));
        let cap = u32::try_from(bytes.len()).unwrap();
        let mut work = Workspace::new();
        assert!(work.fit(&down));
        let mut older = Buffer::with_capacity(cap);
        down.convert(&bytes, &mut older, &mut work).expect("display reference is droppable");
        assert!(work.fit(&up));
        let mut upgraded = Buffer::with_capacity(cap);
        up.convert(older.as_slice(), &mut upgraded, &mut work).expect("absent display reference defaults");
        let reader = crate::decode_charter(upgraded.as_slice(), &wire::CEILINGS, &endpoints).unwrap();
        assert_eq!(reader.llm.window, 1_048_576);
        assert_eq!(reader.llm.context_reference, None);
    }

    #[test]
    fn more_round_trips_at_its_text_bound_and_refuses_one_byte_past() {
        let endpoints = test_endpoints();
        let mut charter = crate::decode_charter(&charter_fixture(), &wire::CEILINGS, &endpoints).unwrap();
        let text = "é".repeat(512);
        assert_eq!(text.len(), 1024);
        charter.more = Some(text.as_bytes().into());
        let bytes = encode_charter(&charter, &wire::CEILINGS, &endpoints).expect("exact text bound");
        assert_eq!(crate::decode_charter(&bytes, &wire::CEILINGS, &endpoints), Ok(charter));
        let mut charter = crate::decode_charter(&bytes, &wire::CEILINGS, &endpoints).unwrap();
        charter.more = Some((text + "!").into_bytes().into_boxed_slice());
        assert_eq!(
            encode_charter(&charter, &wire::CEILINGS, &endpoints),
            Err(Error::CharterBody(wire::v5::paths::CHARTER_MORE.problem(Reason::Bound)))
        );
    }

    #[test]
    fn a_field_line_round_trips_at_the_wire_bound() {
        const LINE_BYTES: usize = 512;
        let endpoints = test_endpoints();
        let mut charter = crate::decode_charter(&charter_fixture(), &wire::CEILINGS, &endpoints).unwrap();
        let line = "é".repeat(LINE_BYTES / 'é'.len_utf8());
        charter.grants.deliver = Some(run::outcome::ChangeSpec {
            checks_must_pass: false,
            fields: Box::new([run::outcome::FieldRule {
                name: b"way".as_slice().into(),
                max: 32,
                optional: true,
                line: Some(line.as_bytes().into()),
            }]),
        });
        let bytes = encode_charter(&charter, &wire::CEILINGS, &endpoints).expect("exact field line bound");
        assert_eq!(crate::decode_charter(&bytes, &wire::CEILINGS, &endpoints), Ok(charter));
    }

    #[test]
    fn standalone_llm_decodes_like_the_second_model_of_a_charter() {
        let endpoints = test_endpoints();
        let mut charter = crate::decode_charter(&charter_fixture(), &wire::CEILINGS, &endpoints).unwrap();
        let first = run::charter::Llm { model: b"first".as_slice().into(), ..charter.llm.clone() };
        let second = run::charter::Llm {
            endpoint: run::charter::Endpoint(31),
            dialect: 47,
            account: Some(19),
            model: b"second".as_slice().into(),
            effort: Some(b"high".as_slice().into()),
            speed: Some(run::charter::Speed {
                name: b"fast".as_slice().into(),
                also: Box::new([b"priority".as_slice().into()]),
                prices: run::Prices { input: 3, cached: 2, cache_write: Some(4), output: 9, unit: 100 },
            }),
            ..charter.llm.clone()
        };
        charter.models = Box::new([first, second]);
        let bytes = encode_charter(&charter, &wire::CEILINGS, &endpoints).unwrap();
        let decoded = crate::decode_charter(&bytes, &wire::CEILINGS, &endpoints).unwrap();
        let standalone = encode_llm(&charter.models[1], &endpoints).unwrap();
        assert_eq!(crate::decode_llm(&standalone, &endpoints), Ok(decoded.models[1].clone()));
    }

    #[test]
    fn standalone_llm_rejects_an_unknown_endpoint_and_malformed_bytes() {
        let endpoints = test_endpoints();
        let missing = Endpoints::new(List::uncapped());
        let charter = crate::decode_charter(&charter_fixture(), &wire::CEILINGS, &endpoints).unwrap();
        assert_eq!(encode_llm(&charter.llm, &missing), Err(Error::Endpoints));
        let bytes = encode_llm(&charter.llm, &endpoints).unwrap();
        assert_eq!(crate::decode_llm(&bytes, &missing), Err(run::Invalid::Endpoint));
        assert_eq!(crate::decode_llm(&bytes[..bytes.len() - 1], &endpoints), Err(run::Invalid::MalformedCharter));
        let mut trailing = Buffer::with_capacity(u32::try_from(bytes.len() + 1).unwrap());
        trailing.put(&bytes).unwrap();
        trailing.put(&[0]).unwrap();
        assert_eq!(crate::decode_llm(trailing.as_slice(), &endpoints), Err(run::Invalid::MalformedCharter));
    }

    fn test_endpoints() -> Endpoints {
        Endpoints::new(List::from_boxed(Box::new([
            crate::Endpoint { name: Box::default(), number: 17, dialect: 23 },
            crate::Endpoint { name: b"alternate".as_slice().into(), number: 31, dialect: 47 },
        ])))
    }

    fn charter_fixture() -> Box<[u8]> {
        smallest_charter(&skein_codegen::values(wire::SCHEMA).fixed)
    }

    fn smallest_charter(values: &[skein_codegen::FixedValue]) -> Box<[u8]> {
        for value in values {
            if value.name == "record_charter_smallest.bin" {
                return Box::from(value.bytes.as_slice());
            }
        }
        panic!("smallest charter")
    }
}
