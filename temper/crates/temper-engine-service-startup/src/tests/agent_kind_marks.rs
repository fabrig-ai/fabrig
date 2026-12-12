use super::fixtures::ENGINE;
use crate::startup;
use jig_protocol_config as config;
use serde_json::Value;
use skein_lib::List;

const CUSTOM_MARKS: &[u8] = br#"{"goal":5}"#;
const EMPTY_MARKS: &[u8] = b"{}";

fn core_with_kind_marks(marks: Option<&[u8]>) -> jig_domain_core::Config {
    let mut input: Value = serde_json::from_slice(ENGINE).unwrap();
    if let Some(marks) = marks {
        input["agent_kind_marks"] = serde_json::from_slice(marks).unwrap();
    }
    let document = config::document(
        &serde_json::to_vec(&input).unwrap(),
        &config::DocumentLimits { bytes: 1024, tokens: 128, depth: 8 },
    )
    .unwrap();
    let engine = startup::engine(&document, 0, &config::Directories::working()).unwrap();
    startup::core(&engine, [0; 16], 1)
}

fn check_core_marks(marks: Option<&[u8]>, expected: &[(&[u8], u8)]) {
    let core = core_with_kind_marks(marks);
    let marks = &core.settings.agent_kind_marks;
    let mut pairs = List::with_capacity(u32::try_from(marks.len()).unwrap());
    for mark in marks {
        pairs.push((mark.name.as_ref(), mark.mark)).unwrap();
    }
    let mut pairs = pairs.into_boxed();
    pairs.sort_unstable();
    assert_eq!(pairs.as_ref(), expected);
}

#[test]
fn omitted_kind_marks_use_the_eight_stock_assignments() {
    check_core_marks(
        None,
        &[
            (b"ask-temper", 1),
            (b"chat", 1),
            (b"coordinator", 2),
            (b"designer", 2),
            (b"goal", 2),
            (b"implementer", 3),
            (b"reviewer", 4),
            (b"triager", 5),
        ],
    );
}

#[test]
fn stock_run_names_reach_the_core_regardless_of_marks() {
    for marks in [None, Some(CUSTOM_MARKS), Some(EMPTY_MARKS)] {
        let core = core_with_kind_marks(marks);
        let entries = &core.settings.agent_run_names;
        let mut names = List::with_capacity(u32::try_from(entries.len()).unwrap());
        for entry in entries {
            names.push((entry.charter.as_ref(), entry.runs.first.as_ref(), entry.runs.later.as_ref())).unwrap();
        }
        assert_eq!(
            names.as_slice(),
            &[(b"goal".as_slice(), b"designer".as_slice(), b"coordinator".as_slice())],
            "{marks:?}"
        );
    }
}

#[test]
fn deployment_kind_marks_replace_the_stock_map() {
    check_core_marks(Some(CUSTOM_MARKS), &[(b"goal", 5)]);
}

#[test]
fn an_empty_deployment_map_reaches_the_core_empty() {
    check_core_marks(Some(EMPTY_MARKS), &[]);
}
