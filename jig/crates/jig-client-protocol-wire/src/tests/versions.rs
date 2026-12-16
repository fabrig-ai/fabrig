//! Client version constants follow their headers (jig/docs/design/protocol/README.md, 7).

#[test]
fn version_constants_equal_the_family_headers() {
    let client = &skein_codegen::values(crate::CLIENT_SCHEMA).schema;
    assert_eq!(client.family.as_bytes(), b"jig-client-wire");
    assert_eq!(crate::VERSION, u32::from(client.version));
    assert_eq!(crate::VERSION, 44);
    let public = &skein_codegen::values(crate::PUBLIC_SCHEMA).schema;
    assert_eq!(public.family.as_bytes(), b"jig-public-wire");
    assert_eq!(crate::PUBLIC_VERSION, public.version);
}

#[test]
fn layout_constants_equal_the_family_fingerprints() {
    for (text, layout) in [(crate::CLIENT_SCHEMA, crate::LAYOUT), (crate::PUBLIC_SCHEMA, crate::PUBLIC_LAYOUT)] {
        let schema = skein_codec::schema::parse(text.as_bytes()).expect("valid wire schema");
        assert_eq!(layout, schema.fingerprints().family().digest());
    }
}

const CHARTER: u32 = u32::MAX;

#[test]
fn a_chip_from_before_scope_defaults_its_scope() {
    const AGENT: &[u8] = b"family jig-client-wire 44\nrecord ChipExecutorAgent { charter: u32 }\n";
    assert_eq!(
        convert_chip_agent(AGENT, &CHARTER.to_be_bytes()),
        crate::ChipExecutorAgent { charter: CHARTER, scope: None, kind: None }
    );
}

#[test]
fn a_chip_from_the_previous_layout_defaults_its_kind() {
    const AGENT: &[u8] =
        b"family jig-client-wire 44\nrecord ChipExecutorAgent { charter: u32 scope: option text 32 = none }\n";
    const SCOPE: &[u8] = b"lead";
    // A u32 charter, the present tag, and a u32-prefixed scope.
    const BYTES: usize = 2 * size_of::<u32>() + 1 + SCOPE.len();
    let mut previous = skein_lib::Writer::new(BYTES);
    previous.put(&CHARTER.to_be_bytes()).unwrap();
    previous.put(&[1]).unwrap();
    previous.put(&u32::try_from(SCOPE.len()).unwrap().to_be_bytes()).unwrap();
    previous.put(SCOPE).unwrap();
    assert_eq!(
        convert_chip_agent(AGENT, &previous.finish()),
        crate::ChipExecutorAgent { charter: CHARTER, scope: Some(SCOPE.into()), kind: None }
    );
}

fn convert_chip_agent(schema_before: &[u8], bytes: &[u8]) -> crate::ChipExecutorAgent {
    use crate::{self as w, Record as _};
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::{Buffer, Reader};

    const RECORD: &[u8] = b"ChipExecutorAgent";
    // The charter, optional scope with its length and name, and absent kind tag.
    const CONVERTED_BYTES: u32 = 2 * (u32::BITS / 8) + 2 + super::CHIP_SCOPE_BYTES;
    let previous = schema::parse(schema_before).unwrap();
    let current = schema::parse(w::CLIENT_SCHEMA.as_bytes()).unwrap();
    let before = previous.root(RECORD, None).unwrap();
    let after = current.root(RECORD, None).unwrap();
    let plan = Plan::between(Mode::Read, &previous, before, &[], &current, after, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let limits = super::fixtures::limits();
    let mut converted = Buffer::with_capacity(CONVERTED_BYTES);
    plan.convert(bytes, &mut converted, &mut work).unwrap();
    let mut reader = Reader::new(converted.as_slice());
    let agent = w::ChipExecutorAgent::decode(&limits, &mut reader).unwrap();
    assert_eq!(reader.remaining(), 0);
    agent
}

#[test]
fn template_and_inventory_names_round_trip() {
    use crate as w;
    use crate::Record as _;
    use skein_lib::{List, Reader};

    let limits = super::fixtures::limits();
    let mut template = w::Template {
        cadence: None,
        number: 33,
        name: None,
        shown: w::DocumentText { bytes: Box::from(b"goal for a lean design".as_slice()), cut: false },
        executor: w::TemplateExecutor::Chosen,
        contract: w::TaskContractDocument::Report(w::TaskContractDocumentReport { words: 1024 }),
        shallower: 1,
        budget: w::TemplateBudget::Given,
        deadline: w::TemplateDeadline::None,
        tracked: Some(1),
        flags: w::TaskFlags {
            conversation: false,
            listed: true,
            retention: w::Retention::Kept,
            ended_by: w::EndedBy::Result,
        },
        label: 2,
        grace: None,
        llm: None,
        resources: List::with_capacity(0),
    };
    for name in [None, Some(b"lean-goal".as_slice().into())] {
        template.name = name;
        let bytes = template.encode(&limits).unwrap();
        let mut reader = Reader::new(&bytes);
        assert_eq!(w::Template::decode(&limits, &mut reader), Ok(template.clone()));
        assert_eq!(reader.remaining(), 0);
    }

    let line = w::SettingLine {
        setting: w::Setting::Template(w::SettingNumber { number: template.number }),
        name: template.name,
        shown: Some(template.shown),
        follows: w::SettingFollows::Change,
        last: Some(4),
        application: None,
    };
    let bytes = line.encode(&limits).unwrap();
    let mut reader = Reader::new(&bytes);
    assert_eq!(w::SettingLine::decode(&limits, &mut reader), Ok(line));
    assert_eq!(reader.remaining(), 0);
}

fn charter() -> crate::Charter {
    use crate as w;
    use skein_lib::{Duration, List};

    w::Charter {
        name: None,
        rest: false,
        number: 34,
        instructions: b"design".as_slice().into(),
        waiting: Duration::ZERO,
        resume: false,
        turns: 1,
        time: Duration::from_secs(1),
        reserve_turns: 0,
        reserve_time: Duration::ZERO,
        model: w::SettingModel {
            provider: 1,
            dialect: 1,
            endpoint: 1,
            program: None,
            name: b"model".as_slice().into(),
            window: 4096,
            output: 1024,
            input_price: 1,
            cached_price: 1,
            cache_write_price: None,
            output_price: 1,
            price_unit: 1000,
            efforts: List::with_capacity(0),
            effort: None,
            speeds: List::with_capacity(0),
            speed: None,
        },
        alternatives: List::with_capacity(0),
        inspect: true,
        modify: false,
        shell: false,
        agents: false,
        call_timeout: Duration::from_secs(1),
        tools: 1,
        hosts: w::SettingHosts::Both,
        spend: 10,
        wake: w::WakePolicy {
            words: w::WakeRule::Immediate,
            notices: w::WakeRule::Immediate,
            news: w::WakeRule::Immediate,
            results: w::ResultsWake::LastOrFailure,
            questions: true,
            answers: true,
            timers: true,
        },
        documents: List::with_capacity(0),
        parts: List::with_capacity(0),
        subagents: None,
        later: None,
    }
}

#[test]
fn a_charter_name_round_trips() {
    use crate::{self as w, Record as _};
    use skein_lib::Reader;

    let limits = super::fixtures::limits();
    let mut value = charter();
    for name in [None, Some(b"designer".as_slice().into())] {
        value.name = name;
        let bytes = value.encode(&limits).unwrap();
        let mut reader = Reader::new(&bytes);
        assert_eq!(w::Charter::decode(&limits, &mut reader), Ok(value.clone()));
        assert_eq!(reader.remaining(), 0);
    }
}

fn overlay() -> crate::Overlay {
    crate::Overlay {
        rest: Some(false),
        model: None,
        alternatives: None,
        inspect: None,
        modify: None,
        shell: None,
        agents: None,
        tools: None,
        hosts: None,
        waiting: None,
        resume: None,
        turns: None,
        time: None,
        reserve_turns: None,
        reserve_time: None,
        call_timeout: None,
        spend: None,
        documents: None,
        instructions: b"check the design".as_slice().into(),
        parts: skein_lib::List::with_capacity(0),
        subagents: None,
        later: None,
    }
}

#[test]
fn charter_phases_and_overlay_presence_round_trip() {
    use crate::{self as w, Record as _};
    use skein_lib::{List, Reader};

    let limits = super::fixtures::limits();
    let mut charter = charter();
    let named = |name: &[u8]| w::SettingModel { name: name.into(), ..charter.model.clone() };
    let subagents = List::from_boxed(Box::new([named(b"sub-agent")]));
    let later = w::CharterLater {
        model: named(b"later-main"),
        alternatives: List::from_boxed(Box::new([named(b"later-alternative")])),
        subagents: None,
    };
    charter.subagents = Some(subagents.clone());
    charter.later = Some(later.clone());
    let bytes = charter.encode(&limits).unwrap();
    let mut reader = Reader::new(&bytes);
    assert_eq!(w::Charter::decode(&limits, &mut reader), Ok(charter));
    assert_eq!(reader.remaining(), 0);

    let mut overlay = overlay();
    let later = w::CharterLater { subagents: Some(List::with_capacity(0)), ..later };
    for subagents in [None, Some(None), Some(Some(subagents))] {
        for later in [None, Some(None), Some(Some(later.clone()))] {
            overlay.subagents = subagents.clone();
            overlay.later = later;
            let bytes = overlay.encode(&limits).unwrap();
            let mut reader = Reader::new(&bytes);
            assert_eq!(w::Overlay::decode(&limits, &mut reader), Ok(overlay.clone()));
            assert_eq!(reader.remaining(), 0);
        }
    }
}

#[test]
fn previous_charter_and_overlay_layouts_default_both_phase_fields() {
    use crate::{self as w, Record as _};
    use skein_codec::{
        layout::{Plan, Workspace},
        schema,
    };
    use skein_lib::{Buffer, Reader};

    let mut previous_text = Buffer::with_capacity(u32::try_from(w::CLIENT_SCHEMA.len()).unwrap());
    for line in w::CLIENT_SCHEMA.lines() {
        if line.starts_with("record CharterLater ") {
            continue;
        }
        if line.starts_with("record Charter ") || line.starts_with("record Overlay ") {
            previous_text.put(line.split_once(" subagents: ").unwrap().0.as_bytes()).unwrap();
            previous_text.put(b" }").unwrap();
        } else {
            previous_text.put(line.as_bytes()).unwrap();
        }
        previous_text.put(b"\n").unwrap();
    }
    let previous = schema::parse(previous_text.as_slice()).unwrap();
    let current = schema::parse(w::CLIENT_SCHEMA.as_bytes()).unwrap();
    let limits = super::fixtures::limits();
    let charter = w::Charter { name: Some(b"designer".as_slice().into()), ..charter() };
    let overlay = overlay();
    for (record, bytes) in [
        (b"Charter".as_slice(), charter.encode(&limits).unwrap()),
        (b"Overlay".as_slice(), overlay.encode(&limits).unwrap()),
    ] {
        let before = previous.root(record, None).unwrap();
        let after = current.root(record, None).unwrap();
        let plan = Plan::derive(&previous, before, &[], &current, after, &[]).unwrap();
        let mut work = Workspace::new();
        assert!(work.fit(&plan));
        // Both prior records end immediately before the two absent option tags.
        let (prior, defaults) = bytes.split_at_checked(bytes.len() - 2).unwrap();
        assert_eq!(defaults, [0, 0]);
        let mut converted = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
        plan.convert(prior, &mut converted, &mut work).unwrap();
        assert_eq!(converted.as_slice(), bytes.as_ref());
        let mut reader = Reader::new(converted.as_slice());
        if record == b"Charter" {
            assert_eq!(w::Charter::decode(&limits, &mut reader).unwrap(), charter);
        } else {
            assert_eq!(w::Overlay::decode(&limits, &mut reader).unwrap(), overlay);
        }
        assert_eq!(reader.remaining(), 0);
    }
}

#[test]
fn a_setting_policy_name_round_trips() {
    use crate::{self as w, Record as _};
    use skein_lib::{List, Reader};

    let limits = super::fixtures::limits();
    let mut value = w::SettingPolicy {
        name: None,
        escalation_role: None,
        ceiling: super::fixtures::authority(),
        projections: List::with_capacity(0),
        period_spend: 10,
        roles: List::with_capacity(0),
        requirements: List::with_capacity(0),
        permissions: List::with_capacity(0),
        templates: List::with_capacity(0),
    };
    for name in [None, Some(b"lean-policy".as_slice().into())] {
        value.name = name;
        let bytes = value.encode(&limits).unwrap();
        let mut reader = Reader::new(&bytes);
        assert_eq!(w::SettingPolicy::decode(&limits, &mut reader), Ok(value.clone()));
        assert_eq!(reader.remaining(), 0);
    }
}

#[test]
fn me_carries_named_charters() {
    use crate::{self as w, Record as _};
    use skein_lib::Reader;

    let limits = super::fixtures::document_limits();
    let mut me = super::fixtures::frame_at_ceilings(&limits);
    me.charters = super::fixtures::repeated(w::MeCharter { number: 1, name: b"implementer".as_slice().into() }, 64);
    let bytes = me.encode(&limits).unwrap();
    let mut reader = Reader::new(&bytes);
    assert_eq!(w::Me::decode(&limits, &mut reader), Ok(me));
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn a_task_from_the_previous_layout_has_no_charter_marks() {
    use crate::{self as w, Record as _};
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::{Buffer, Reader};

    const APPENDED: &str = " charter_gave: option CharterGave = none }";
    assert!(w::CLIENT_SCHEMA.contains(APPENDED), "Task appends charter marks defaulting to none");
    let previous = w::CLIENT_SCHEMA.replacen(APPENDED, " }", 1);
    let previous = schema::parse(previous.as_bytes()).unwrap();
    let current = schema::parse(w::CLIENT_SCHEMA.as_bytes()).unwrap();
    let before = previous.root(b"Task", None).unwrap();
    let after = current.root(b"Task", None).unwrap();
    let plan = Plan::between(Mode::Read, &previous, before, &[], &current, after, &[]).expect("Task gains a default");
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let limits = super::fixtures::limits();
    let task = super::fixtures::task(&limits);
    let bytes = super::fixtures::encoded(&task);
    // The old layout ends before the trailing option tag.
    let (&tag, previous_bytes) = bytes.split_last().expect("Task has a trailing option");
    assert_eq!(tag, 0);
    let mut converted = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    plan.convert(previous_bytes, &mut converted, &mut work).unwrap();
    let mut reader = Reader::new(converted.as_slice());
    assert_eq!(w::Task::decode(&limits, &mut reader), Ok(task));
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn result_raised_lines_round_trip() {
    use crate::{self as w, Record as _};
    use skein_lib::Reader;

    let limits = super::fixtures::limits();
    let mut result = super::fixtures::empty_result(&limits);
    result.raised = b"a\nb".as_slice().into();
    let bytes = result.encode(&limits).unwrap();
    let mut reader = Reader::new(&bytes);
    assert_eq!(w::ResultDocument::decode(&limits, &mut reader), Ok(result));
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn a_result_from_the_previous_layout_defaults_to_no_raised_lines() {
    use crate::{self as w, Record as _};
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::{Buffer, Reader};

    // Only the trailing field is new; preserve all nested records in the old layout.
    const OLD: &str = "record ResultDocument { task: Chip ending: Ending value: option ResultValue at: option u64 details: option ResultDetails acts: bytes 16777216 }";
    let mut line = None;
    for candidate in w::CLIENT_SCHEMA.lines() {
        if candidate.starts_with("record ResultDocument ") {
            line = Some(candidate);
            break;
        }
    }
    let previous = w::CLIENT_SCHEMA.replacen(line.unwrap(), OLD, 1);
    let previous = schema::parse(previous.as_bytes()).unwrap();
    let current = schema::parse(w::CLIENT_SCHEMA.as_bytes()).unwrap();
    let before = previous.root(b"ResultDocument", None).unwrap();
    let after = current.root(b"ResultDocument", None).unwrap();
    let plan = Plan::between(Mode::Read, &previous, before, &[], &current, after, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let limits = super::fixtures::limits();
    let mut result = super::fixtures::empty_result(&limits);
    result.at = Some(u64::MAX);
    let bytes = result.encode(&limits).unwrap();
    let mut converted = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    // The old layout ends before the trailing four-byte text length.
    plan.convert(&bytes[..bytes.len().checked_sub(4).unwrap()], &mut converted, &mut work).unwrap();
    let mut reader = Reader::new(converted.as_slice());
    assert_eq!(w::ResultDocument::decode(&limits, &mut reader), Ok(result));
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn a_run_state_from_the_previous_layout_defaults_to_no_background_commands() {
    use crate::{self as w, Record as _};
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::{Buffer, Reader};

    // Remove only the new trailing field; all RunState's existing nested types remain identical.
    const OLD: &str = "record RunState { task: u64 attempt: option u64 committed_turn: u32 writing: option RunText call: option CurrentCall }";
    let mut line = None;
    for candidate in w::CLIENT_SCHEMA.lines() {
        if candidate.starts_with("record RunState ") {
            line = Some(candidate);
            break;
        }
    }
    let previous = w::CLIENT_SCHEMA.replacen(line.unwrap(), OLD, 1);
    let previous = schema::parse(previous.as_bytes()).unwrap();
    let current = schema::parse(w::CLIENT_SCHEMA.as_bytes()).unwrap();
    let before = previous.root(b"RunState", None).unwrap();
    let after = current.root(b"RunState", None).unwrap();
    let plan = Plan::between(Mode::Read, &previous, before, &[], &current, after, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let run = super::fixtures::run_state();
    let bytes = super::fixtures::encoded(&run);
    let mut converted = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    // The old layout ends before the trailing four-byte list count.
    plan.convert(&bytes[..bytes.len().checked_sub(4).unwrap()], &mut converted, &mut work).unwrap();
    let mut reader = Reader::new(converted.as_slice());
    assert_eq!(w::RunState::decode(&super::fixtures::limits(), &mut reader), Ok(run));
    assert_eq!(reader.remaining(), 0);
}
