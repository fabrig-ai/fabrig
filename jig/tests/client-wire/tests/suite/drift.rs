//! The client records' byte and layout compatibility (skein/docs/design/data/codec/golden.md, 1).
use jig_client_protocol_wire::Record as _;

#[test]
fn the_outage_reason_round_trips_as_the_fifth_tag() {
    use jig_client_protocol_wire::{CEILINGS, Unbounded};
    use skein_lib::Reader;

    let bytes = Unbounded::Outage.encode(&CEILINGS).expect("unit reason fits");
    assert_eq!(bytes.as_ref(), &[4]);
    assert_eq!(Unbounded::decode(&CEILINGS, &mut Reader::new(&bytes)), Ok(Unbounded::Outage));
}

#[test]
fn the_previous_inbox_entry_layout_defaults_the_bound_card_and_parts() {
    use jig_client_protocol_wire as w;
    use skein_lib::{Buffer, Reader};

    let text = w::CLIENT_SCHEMA;
    let (before, rest) = text.split_once("\nrecord InboxEntry {").expect("inbox entry declaration");
    let (entry, after) = rest.split_once('\n').expect("rest of the client text");
    let (previous_fields, _) = entry.rsplit_once(" bound: ").expect("inbox entry ends with the new field");
    let previous_text = format!("{before}\nrecord InboxEntry {{{previous_fields} }}\n{after}");
    let previous = skein_codec::schema::parse(previous_text.as_bytes()).expect("previous client layout");
    let current = skein_codec::schema::parse(text.as_bytes()).expect("current client layout");
    let entry = |schema: &skein_codec::schema::Schema| schema.root(b"InboxEntry", None).expect("inbox entry root");
    let plan = skein_codec::layout::Plan::derive(&previous, entry(&previous), &[], &current, entry(&current), &[])
        .expect("the new field has a default");

    let records = jig_client_test_records::selected_inbox_pages();
    let mut updates = Reader::new(&records[1].rows);
    let bytes = skein_codec::piece::split(&mut updates).unwrap().unwrap();
    let (prior, defaults) = bytes.split_at(bytes.len() - 6);
    assert_eq!(defaults, &[0; 6], "two absent options and an empty parts list");
    let mut output = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    plan.convert(prior, &mut output, &mut work).expect("convert the previous entry");
    assert_eq!(output.as_slice(), bytes.as_ref());
    let entry = w::InboxEntry::decode(&w::CEILINGS, &mut Reader::new(output.as_slice())).unwrap();
    assert_eq!(entry.bound, None);
    assert_eq!(entry.card, None);
    assert!(entry.parts.is_empty());
}

fn question_wait() -> jig_client_protocol_wire::Wait {
    use jig_client_protocol_wire as w;
    w::Wait {
        task: 7,
        kind: w::WaitKind::Question,
        object: w::WaitObject::Question(w::WaitQuestion { number: 17, answerer: 2 }),
        since: 11,
        bound: w::WaitBound::At(w::WaitAtBound { at: 100, then: w::AtBound::PassUp }),
        hears: Some(w::EscalationHolder::Task(w::EscalationHolderTask { value: 2 })),
        deferral: None,
    }
}

#[test]
fn the_previous_wait_layout_defaults_the_deferral() {
    use jig_client_protocol_wire as w;
    use skein_lib::{Buffer, Reader};

    let text = w::CLIENT_SCHEMA;
    let (before, rest) = text.split_once("\nrecord Wait {").expect("wait declaration");
    let (wait, after) = rest.split_once('\n').expect("rest of the client text");
    let previous_fields = wait
        .strip_suffix(" deferral: option WaitDeferral = none }")
        .expect("wait ends with an explicitly defaulted deferral");
    let previous_text = format!("{before}\nrecord Wait {{{previous_fields} }}\n{after}");
    let previous = skein_codec::schema::parse(previous_text.as_bytes()).expect("previous client layout");
    let current = skein_codec::schema::parse(text.as_bytes()).expect("current client layout");
    let root = |schema: &skein_codec::schema::Schema| schema.root(b"Wait", None).expect("wait root");
    let plan = skein_codec::layout::Plan::derive(&previous, root(&previous), &[], &current, root(&current), &[])
        .expect("the deferral has a default");

    let wait = question_wait();
    let bytes = wait.encode(&w::CEILINGS).expect("undeferred wait fits");
    let (prior, default) = bytes.split_at(bytes.len() - 1);
    assert_eq!(default, &[0], "one absent option");
    let mut output = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    plan.convert(prior, &mut output, &mut work).expect("convert the previous wait");
    assert_eq!(output.as_slice(), bytes.as_ref());
    assert_eq!(w::Wait::decode(&w::CEILINGS, &mut Reader::new(output.as_slice())), Ok(wait));
}

#[test]
fn the_previous_task_layout_defaults_received_questions() {
    use jig_client_protocol_wire as w;
    use skein_lib::{Buffer, Reader};

    let text = w::CLIENT_SCHEMA;
    let (before, rest) = text.split_once("\nrecord Task {").expect("task declaration");
    let (task, after) = rest.split_once('\n').expect("rest of the client text");
    let previous_fields = task
        .strip_suffix(concat!(
            " received: list 32 Wait = [] received_count: u32 = 0",
            " output: option OutputFrontier = none charter_gave: option CharterGave = none }",
        ))
        .expect("task ends with defaulted received questions, count, output and charter marks");
    let previous_text = format!("{before}\nrecord Task {{{previous_fields} }}\n{after}");
    let previous = skein_codec::schema::parse(previous_text.as_bytes()).expect("previous client layout");
    let current = skein_codec::schema::parse(text.as_bytes()).expect("current client layout");
    let root = |schema: &skein_codec::schema::Schema| schema.root(b"Task", None).expect("task root");
    let plan = skein_codec::layout::Plan::derive(&previous, root(&previous), &[], &current, root(&current), &[])
        .expect("received questions, count, output and charter marks have defaults");

    let task = jig_client_test_records::task_record();
    let bytes = task.encode(&w::CEILINGS).expect("task fits");
    let (prior, defaults) = bytes.split_at(bytes.len() - 10);
    assert_eq!(defaults, &[0; 10], "empty list, zero count, no frontier and no charter marks");
    let mut output = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    plan.convert(prior, &mut output, &mut work).expect("convert the previous task");
    assert_eq!(output.as_slice(), bytes.as_ref());
    let decoded = w::Task::decode(&w::CEILINGS, &mut Reader::new(output.as_slice())).expect("converted task");
    assert!(decoded.received.is_empty());
    assert_eq!(decoded.received_count, 0);
    assert_eq!(decoded.output, None);
    assert_eq!(decoded.charter_gave, None);
}

#[test]
fn the_previous_task_layout_defaults_the_recipe_shown_name() {
    use jig_client_protocol_wire as w;
    use skein_codec::{layout, schema};
    use skein_lib::{Buffer, Reader};

    let text = w::CLIENT_SCHEMA;
    let (before, rest) = text.split_once("\nrecord WorkRecipes {").expect("work recipes declaration");
    let (_, after) = rest.split_once('\n').expect("rest of the client text");
    let previous_text =
        format!("{before}\nrecord WorkRecipes {{ name: text 32 source: bytes 256 revision: u64 }}\n{after}");
    let previous = schema::parse(previous_text.as_bytes()).expect("previous client layout");
    let current = schema::parse(text.as_bytes()).expect("current client layout");
    let old = previous.root(b"Task", None).expect("previous task root");
    let new = current.root(b"Task", None).expect("current task root");
    let write_previous = layout::Plan::between(layout::Mode::Read, &current, new, &[], &previous, old, &[])
        .expect("the previous task layout can omit the shown name");
    let read_previous =
        layout::Plan::derive(&previous, old, &[], &current, new, &[]).expect("the recipe shown name has a default");

    let mut task = jig_client_test_records::task_record();
    task.recipes = Some(w::WorkRecipes {
        name: b"review".as_slice().into(),
        source: b"stock".as_slice().into(),
        revision: 1,
        shown: b"Review".as_slice().into(),
    });
    let bytes = task.encode(&w::CEILINGS).expect("task with recipes fits");
    let capacity = u32::try_from(bytes.len()).unwrap();
    let mut previous_bytes = Buffer::with_capacity(capacity);
    let mut current_bytes = Buffer::with_capacity(capacity);
    let mut work = layout::Workspace::new();
    assert!(work.fit(&write_previous));
    write_previous.convert(&bytes, &mut previous_bytes, &mut work).expect("write the previous task");
    assert!(work.fit(&read_previous));
    read_previous.convert(previous_bytes.as_slice(), &mut current_bytes, &mut work).expect("read the previous task");
    task.recipes.as_mut().expect("fixture recipes").shown = Box::new([]);
    assert_eq!(w::Task::decode(&w::CEILINGS, &mut Reader::new(current_bytes.as_slice())), Ok(task));
}

#[test]
fn a_wait_with_each_deferral_condition_round_trips() {
    use jig_client_protocol_wire as w;
    use skein_lib::Reader;

    for until in [
        w::WaitUntil::Answer(w::WaitUntilAnswer { question: 23 }),
        w::WaitUntil::Task(w::WaitUntilTask { task: 42 }),
        w::WaitUntil::At(w::WaitUntilAt { at: 71 }),
    ] {
        let deferral = w::WaitDeferral { until, words: Box::new([b'x'; 200]), since: 29 };
        let wait = w::Wait { deferral: Some(deferral), ..question_wait() };
        let bytes = wait.encode(&w::CEILINGS).expect("deferred wait fits");
        assert_eq!(w::Wait::decode(&w::CEILINGS, &mut Reader::new(&bytes)), Ok(wait));
    }
}

#[test]
fn the_hello_alone_keeps_version_27_bytes() {
    use jig_client_protocol_wire as w;
    use skein_lib::{Reader, Writer};
    let full: &[u8] = &[
        0, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 0, 0, 0, 1, 0, 255, 255,
        255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    ];
    for (expected, fixed_value) in [
        (full, super::client_values::fixed_value("enum_stream_event_hello_full.bin")),
        ([0_u8; 29].as_slice(), super::client_values::fixed_value("enum_stream_event_hello_smallest.bin")),
    ] {
        assert_eq!(fixed_value, expected);
        let value = w::StreamEvent::decode(&w::CEILINGS, &mut Reader::new(expected)).expect("version 27 hello");
        assert!(matches!(value, w::StreamEvent::Hello(_)));
        let mut writer = Writer::new(
            value
                .measure(&jig_client_protocol_wire::CEILINGS)
                .expect("bounded fixture")
                .try_into()
                .expect("short hello"),
        );
        value.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("hello fits");
        assert_eq!(writer.finish().as_ref(), expected);
    }
}

#[test]
fn opened_keeps_its_tag_and_layout_head_bytes() {
    use jig_client_protocol_wire as w;
    use skein_lib::{Duration, List, Reader};
    // Tag, hello (two served owners and a heartbeat), and two layouts, ahead of me.
    #[rustfmt::skip]
    let head: &[u8] = &[
        4,
        165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165,
        0, 0, 0, 2,
        0, 0, 0, 0, 43, 0, 0, 0, 43,
        1, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1,
        0, 0, 0, 0, 0, 0, 0, 5,
        0, 0, 0, 2,
        0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
           1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
                 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    ];
    let me = w::Owned { owner: w::Owner::Jig, version: 43, record: Box::from([0xca]) };
    let bytes = [head, &me.encode(&w::CEILINGS).expect("fixture me envelope")].concat();
    let event = w::StreamEvent::decode(&w::CEILINGS, &mut Reader::new(&bytes)).expect("fixed Opened");
    let family = w::Owner::Family(w::Family { number: 1 });
    assert_eq!(
        event,
        w::StreamEvent::Opened(w::Opened {
            hello: w::Hello {
                stream: [165; 16],
                served: List::from_boxed(Box::new([
                    w::Served { owner: w::Owner::Jig, first: 43, last: 43 },
                    w::Served { owner: family.clone(), first: 1, last: 1 },
                ])),
                heartbeat: Duration::from_nanos(5),
            },
            layouts: List::from_boxed(Box::new([
                w::Layout { owner: w::Owner::Jig, layout: [1; 32] },
                w::Layout { owner: family, layout: [2; 32] },
            ])),
            me,
        })
    );
    assert_eq!(event.encode(&w::CEILINGS).expect("Opened fits").as_ref(), bytes);
}

#[test]
fn a_previous_layout_defaults_the_project_charter_fields_to_none() {
    use jig_client_protocol_wire as w;
    use skein_codec::{layout, schema};
    use skein_lib::Buffer;

    let text = w::CLIENT_SCHEMA;
    let mut without_project = text.to_owned();
    for record in ["record ReadSetting {", "record SettingDocument {"] {
        let (_, rest) = text.split_once(record).expect("setting record declaration");
        let (line, _) = rest.split_once('\n').expect("end of setting record");
        let (fields, project) = line.rsplit_once(" project: ").expect("project is the last field");
        assert!(project.ends_with(" = none }"), "{record} explicitly defaults project to none");
        without_project = without_project.replace(line, &format!("{fields} }}"));
    }
    let previous = schema::parse(without_project.as_bytes()).expect("previous setting layout");
    let current = schema::parse(text.as_bytes()).expect("current setting layout");
    let read = w::ReadSetting { setting: w::Setting::Rules, revision: 2, proposal: None, project: None };
    let answer = w::SettingDocument {
        setting: w::Setting::Rules,
        revision: 2,
        value: None,
        overlay: None,
        application: None,
        proposed: None,
        project: None,
    };
    for (name, encoded) in [
        (b"ReadSetting".as_slice(), read.encode(&w::CEILINGS).unwrap()),
        (b"SettingDocument".as_slice(), answer.encode(&w::CEILINGS).unwrap()),
    ] {
        let from = previous.root(name, None).expect("previous root");
        let to = current.root(name, None).expect("current root");
        let plan = layout::Plan::derive(&previous, from, &[], &current, to, &[]).expect("project defaults to none");
        let (present, prior) = encoded.split_last().expect("encoded setting record");
        assert_eq!(*present, 0, "the new option is absent");
        let mut output = Buffer::with_capacity(u32::try_from(encoded.len()).unwrap());
        let mut work = layout::Workspace::new();
        assert!(work.fit(&plan));
        plan.convert(prior, &mut output, &mut work).expect("convert a setting record without project");
        assert_eq!(output.as_slice(), encoded.as_ref());
    }
}

#[test]
fn the_previous_task_line_layout_defaults_work_names_and_ordinary_delegates() {
    use jig_client_protocol_wire as w;
    use skein_codec::{layout, schema};
    use skein_lib::{Buffer, Reader};

    const DEFAULTS: usize = size_of::<u64>() + 5; // Work, three option tags and two bool flags.
    let text = w::CLIENT_SCHEMA;
    let (before, tail) = text.split_once("\nrecord TaskLine {").expect("task line declaration");
    let (line, after) = tail.split_once('\n').expect("rest of the client text");
    let (fields, _) = line.split_once(" work: ").expect("task line ends with work metadata");
    let previous_text = format!("{before}\nrecord TaskLine {{{fields} }}\n{after}");
    let previous = schema::parse(previous_text.as_bytes()).unwrap();
    let current = schema::parse(text.as_bytes()).unwrap();
    let old = previous.root(b"TaskLine", None).unwrap();
    let new = current.root(b"TaskLine", None).unwrap();
    let plan = layout::Plan::derive(&previous, old, &[], &current, new, &[]).unwrap();
    let row = jig_client_test_records::task_line_record();
    let bytes = row.encode(&w::CEILINGS).unwrap();
    let (prior, defaults) = bytes.split_at(bytes.len() - DEFAULTS);
    assert_eq!(
        defaults, &[0; DEFAULTS],
        "zero work, absent recipe names and ordinary tally, false closer and summary-only flags"
    );
    let mut current_bytes = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    let mut scratch = layout::Workspace::new();
    assert!(scratch.fit(&plan));
    plan.convert(prior, &mut current_bytes, &mut scratch).unwrap();
    assert_eq!(w::TaskLine::decode(&w::CEILINGS, &mut Reader::new(current_bytes.as_slice())), Ok(row));
}
