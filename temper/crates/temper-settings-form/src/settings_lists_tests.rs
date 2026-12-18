//! What ctl prints of the deployment's list settings: the run-confinement list with the projects it holds past
//! their closing, and the two limit kinds read as one list by name.
//! The world's `run_confinement_defaults_to_two_empty_json_lists`, `copying_an_inactive_list_does_not_change_its_revision`
//! and `limit_files_apply_show_and_review_as_one_named_list` keep their client side here.
use crate::{Limits, Text, file, provenance, render, view as c};
use alloc::boxed::Box;
use skein_json::writer::{Encoder, Limits as JsonLimits};
use skein_lib::List;
use temper_client_protocol_wire::v1 as w;

const CONFINEMENT: u32 = 24;

fn answer(inactive: &[u32]) -> w::SettingAnswer {
    let mut held = List::with_capacity(u32::try_from(inactive.len()).expect("fixture length"));
    for number in inactive {
        held.push(*number).expect("fixture capacity");
    }
    w::SettingAnswer {
        value: None,
        revision: None,
        files: List::with_capacity(0),
        areas_from: None,
        combine_from: None,
        stock: None,
        inactive: held,
    }
}

fn text(kind: u32, answer: &w::SettingAnswer) -> Box<[u8]> {
    let mut measured = Text::measure();
    provenance::details_text(kind, answer, &mut measured);
    let mut out = Text::writing_exact(measured);
    provenance::details_text(kind, answer, &mut out);
    out.finish()
}

fn json(kind: u32, answer: &w::SettingAnswer) -> Box<[u8]> {
    let limits = JsonLimits { depth: 4, length: 256 };
    let write = |out: &mut Encoder| {
        out.object_start();
        provenance::details_json(kind, answer, out);
        out.object_end();
    };
    let mut measure = Encoder::measure(&limits);
    write(&mut measure);
    let mut out = Encoder::write(measure.measured().expect("details fit"), &limits);
    write(&mut out);
    out.finish()
}

#[test]
fn the_projects_a_confinement_list_keeps_past_their_closing_are_named_beside_it() {
    assert_eq!(text(CONFINEMENT, &answer(&[])).as_ref(), b"", "an empty list names nothing");
    assert_eq!(json(CONFINEMENT, &answer(&[])).as_ref(), br#"{"inactive":[]}"#);
    assert_eq!(text(CONFINEMENT, &answer(&[1, 9])).as_ref(), b"inactive projects: 1, 9\n");
    assert_eq!(json(CONFINEMENT, &answer(&[1, 9])).as_ref(), br#"{"inactive":[1,9]}"#);
    assert_eq!(text(21, &answer(&[1])).as_ref(), b"", "another kind's page names none");
}

fn limits_value(file: &str) -> (c::Setting, c::SettingValue) {
    let items = file::decode(file.as_bytes(), &Limits::standard()).expect("limits file");
    let item = items.get(0).expect("one item");
    let c::SettingEdit::Set(set) = &item.edit else { panic!("a whole list") };
    (item.setting, set.value.clone())
}

#[test]
fn the_two_limit_kinds_read_as_one_list_by_name_with_their_origin() {
    let jig = limits_value(
        r#"{"items":[{"setting":{"kind":"limits"},"set":[{"name":"tasks.tasks","value":32,"reason":"more work"}]}]}"#,
    );
    let temper = limits_value(
        r#"{"items":[{"setting":{"kind":"temper-limits"},"set":[{"name":"forge.entries","value":16,"reason":"dev's outbox"}]}]}"#,
    );
    for values in [[jig.clone(), temper.clone()], [temper, jig]] {
        let mut measured = Text::measure();
        render::limits_text(&values, &mut measured);
        let mut out = Text::writing_exact(measured);
        render::limits_text(&values, &mut out);
        assert_eq!(
            out.finish().as_ref(),
            b"forge.entries = 16  dev's outbox [temper-limits]\ntasks.tasks = 32  more work [limits]\n",
            "one list by name whichever kind came first"
        );
    }
}
