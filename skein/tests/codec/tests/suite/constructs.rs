//! Construct coverage for the codec fixtures (data/codec/golden.md, 1).

#![cfg(test)]

use skein_codec_tests::EVERY_SCHEMA;
use skein_codegen::{CONSTRUCTS, Construct, Kind, constructs, missing};
use std::path::{Path, PathBuf};

fn edited(text: &str, edits: &[(&str, &str)]) -> String {
    let mut text = text.to_owned();
    for (old, new) in edits {
        assert!(text.contains(old), "fixture lacks edit: {old:?}");
        text = text.replace(old, new);
    }
    text
}

fn without_declaration(text: &str, header: &str) -> String {
    let (before, body) = text.split_once(header).expect("declaration header");
    let (_, after) = body.split_once("\n}").expect("declaration end");
    format!("{before}{after}")
}

#[test]
fn missing_reports_removed_field_kinds() {
    for (kind, old, new) in [
        (Kind::U8, ": u8\n", ": u16\n"),
        (Kind::U16, ": u16\n", ": u8\n"),
        (Kind::U32, ": u32\n", ": u8\n"),
        (Kind::U64, ": u64\n", ": u8\n"),
        (Kind::Bool, ": bool", ": u8"),
        (Kind::Duration, ": duration\n", ": u8\n"),
        (Kind::Fixed, ": fixed 3\n", ": u8\n"),
        (Kind::Bytes, ": bytes ", ": option bytes "),
        (Kind::Secret, ": secret ", ": option secret "),
        (Kind::Text, ": text ", ": option text "),
        (Kind::List, ": list ", ": option list "),
        (Kind::Option, ": option ", ": list 1 option "),
    ] {
        let text = edited(EVERY_SCHEMA, &[(old, new)]);
        let text = if kind == Kind::Bool { edited(&text, &[(" = false", " = 0")]) } else { text };
        assert_eq!(missing(&text).expect("edited every-v3 valid"), [Construct::Field(kind)], "{kind:?}");
    }
    let text = without_declaration(EVERY_SCHEMA, "versioned record Every {");
    assert_eq!(missing(&text).expect("edited every-v3 valid"), [Construct::Field(Kind::Record)]);
    let text = edited(EVERY_SCHEMA, &[("    shape: Shape\n", ""), ("    light: Light\n", "")]);
    assert_eq!(missing(&text).expect("edited every-v3 valid"), [Construct::Field(Kind::Enum)]);
}

#[test]
fn missing_reports_removed_list_item_kinds() {
    for (kind, old, new) in [
        (Kind::U8, "list 2 u8", "list 2 u16"),
        (Kind::U16, "list 2 u16", "list 2 u8"),
        (Kind::U32, "list 2 u32", "list 2 u8"),
        (Kind::U64, "list 2 u64", "list 2 u8"),
        (Kind::Bool, "list 2 bool", "list 2 u8"),
        (Kind::Duration, "list 2 duration", "list 2 u8"),
        (Kind::Fixed, "list 2 fixed 3", "list 2 u8"),
        (Kind::Bytes, "list 2 bytes 4", "list 2 u8"),
        (Kind::Secret, "list 2 secret", "list 2 bytes"),
        (Kind::Text, "list 2 text 4", "list 2 u8"),
        (Kind::List, "list 2 list 2", "list 2"),
        (Kind::Option, "list 2 option", "list 2"),
        (Kind::Record, "list 2 Numbers", "list 2 u8"),
        (Kind::Enum, "list 2 Light", "list 2 u8"),
    ] {
        let mut edits = vec![(old, new)];
        match kind {
            Kind::U8 => edits.push(("list 3 u8", "list 3 u16")),
            Kind::Record => {
                edits.push(("list 3 Blank", "list 3 u8"));
                edits.push(("list 2 Stamp", "list 2 u8"));
            }
            Kind::Enum => {
                edits.push(("list 3 Light", "list 3 u8"));
                edits.push(("list 2 Shape", "list 2 u8"));
            }
            Kind::U16
            | Kind::U32
            | Kind::U64
            | Kind::Bool
            | Kind::Duration
            | Kind::Fixed
            | Kind::Bytes
            | Kind::Secret
            | Kind::Text
            | Kind::List
            | Kind::Option => (),
        }
        let text = edited(EVERY_SCHEMA, &edits);
        assert_eq!(missing(&text).expect("edited every-v3 valid"), [Construct::ListItem(kind)], "{kind:?}");
    }
}

#[test]
fn missing_reports_removed_option_value_kinds() {
    for (kind, old, new) in [
        (Kind::U8, "option u8", "option u16"),
        (Kind::U16, "option u16", "option u8"),
        (Kind::U32, "option u32", "option u8"),
        (Kind::U64, "option u64", "option u8"),
        (Kind::Bool, "option bool", "option u8"),
        (Kind::Duration, "option duration", "option u8"),
        (Kind::Fixed, "option fixed 3", "option u8"),
        (Kind::Bytes, "option bytes 4", "option u8"),
        (Kind::Secret, "option secret 4", "option u8"),
        (Kind::Text, "option text", "option bytes"),
        (Kind::List, "option list", "list"),
        (Kind::Option, "option option", "option"),
        (Kind::Record, "option Numbers", "option u8"),
        (Kind::Enum, "option Light", "option u8"),
    ] {
        let text = edited(EVERY_SCHEMA, &[(old, new)]);
        assert_eq!(missing(&text).expect("edited every-v3 valid"), [Construct::OptionValue(kind)], "{kind:?}");
    }
}

#[test]
fn missing_reports_removed_modifiers_and_shapes() {
    for (construct, edits) in [
        (Construct::EmptyRecord, vec![("Blank {}", "Blank { byte: u8 }")]),
        (Construct::VersionedRecord, vec![("versioned ", "")]),
        (Construct::UnitVariant, vec![("enum Light { off, red, amber, green }", "enum Light { off: Blank }")]),
        (Construct::BoxedVariant, vec![("boxed ", "")]),
        (
            Construct::BytesHolds,
            vec![("bytes 8 holds every-other Thing", "bytes 8"), ("bytes 8 holds every-other Choice", "bytes 8")],
        ),
        (
            Construct::SecretHolds,
            vec![("secret 8 holds every-other Thing", "secret 8"), ("secret 8 holds every-other Choice", "secret 8")],
        ),
        (Construct::BytesPieces, vec![("bytes 64 pieces Numbers", "bytes 64")]),
        (Construct::SecretPieces, vec![("secret 64 pieces Numbers", "secret 64")]),
        (Construct::Default, vec![(" = false", "")]),
        (Construct::FormerName, vec![(" was Flags", "")]),
    ] {
        let text = edited(EVERY_SCHEMA, &edits);
        assert_eq!(missing(&text).expect("edited every-v3 valid"), [construct], "{construct:?}");
    }
    // RecordVariant cannot be absent while BoxedVariant is present.
}

#[test]
fn missing_keeps_pin_order_and_empty_text_lacks_the_whole_pin() {
    assert_eq!(missing("family empty 1").expect("empty schema valid"), CONSTRUCTS);
    let text = edited(EVERY_SCHEMA, &[(" was Flags", ""), (" = false", "")]);
    assert_eq!(missing(&text).expect("edited every-v3 valid"), [Construct::Default, Construct::FormerName]);
}

#[test]
fn holds_count_per_carrier_not_foreign_type() {
    for edits in [vec![(" holds every-other Choice", "")], vec![(" holds every-other Thing", "")]] {
        let text = edited(EVERY_SCHEMA, &edits);
        assert_eq!(missing(&text).expect("edited every-v3 valid"), []);
    }
}

#[test]
fn fixture_constructs_are_listed() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("schema");
    let mut files = std::fs::read_dir(directory)
        .expect("fixture directory")
        .map(|entry| entry.expect("fixture entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "schema"))
        .collect::<Vec<_>>();
    files.sort();
    assert_ne!(files, Vec::<PathBuf>::new());
    for path in files {
        let source = std::fs::read_to_string(&path).expect("fixture schema");
        let constructs = constructs(&source).expect("valid fixture constructs");
        assert!(constructs.iter().all(|item| CONSTRUCTS.contains(item)), "{}", path.display());
    }
}
