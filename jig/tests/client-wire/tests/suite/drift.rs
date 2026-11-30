//! The client records' drift (skein's data/codec/golden.md, 1).
use jig_client_protocol_wire::Record as _;
#[path = "../../../codec-families.rs"]
mod families;

#[test]
fn codec_families_match_their_schemas() {
    families::check();
}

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
