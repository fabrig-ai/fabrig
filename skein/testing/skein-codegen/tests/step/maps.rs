//! Maps refuse author mistakes before emitting a module (data/codec/maps.md, 6-7).

use skein_codegen::{parse, translate};

const SCHEMA: &str = "family refusal 1
record Scalar { value: u64 }
record Pair { first: u32 second: u32 }
record Wrapped { value: Scalar }
record Pieces { bytes: bytes 64 pieces Scalar }
enum Choice { unit, value: Scalar }
record Root { scalar: Scalar maybe: option Scalar items: list 2 Scalar choice: Choice }
";

#[test]
fn maps_refusals_name_the_line_and_schema_without_writing() {
    let schema = parse(SCHEMA).expect("schema");
    let cases = [
        ("missing records", "record Scalar = d::Scalar", 1, "records"),
        ("unknown declaration", "records r\nrecord Absent = d::Absent", 2, "Absent"),
        ("wrong kind", "records r\nenum Scalar = d::Scalar", 2, "kind"),
        (
            "duplicate declaration",
            "records r\nrecord Scalar = d::Scalar\nrecord Scalar = d::Scalar",
            3,
            "already has a line",
        ),
        ("declaration order", "records r\nrecord Pair = d::Pair\nrecord Scalar = d::Scalar", 3, "order"),
        ("unknown field", "records r\nrecord Pair = d::Pair { absent }", 2, "absent"),
        ("duplicate field", "records r\nrecord Pair = d::Pair { first, first }", 2, "order"),
        ("field order", "records r\nrecord Pair = d::Pair {\nsecond\nfirst\n}", 4, "order"),
        ("unknown variant", "records r\nenum Choice = d::Choice { absent }", 2, "absent"),
        ("duplicate variant", "records r\nenum Choice = d::Choice { unit, unit }", 2, "order"),
        ("variant order", "records r\nenum Choice = d::Choice { value tuple, unit }", 2, "order"),
        ("missing hand module", "records r\nrecord Scalar by hand\nrecord Wrapped = d::Wrapped", 3, "by hand"),
        ("missing declaration map", "records r\nrecord Wrapped = d::Wrapped", 2, "Scalar"),
        ("payload used as value", "records r\nrecord Scalar\nrecord Wrapped = d::Wrapped", 3, "domain type"),
        ("missing tuple map", "records r\nenum Choice = d::Choice { value tuple }", 2, "Scalar"),
        ("payload tuple", "records r\nrecord Scalar\nenum Choice = d::Choice { value tuple }", 3, "domain type"),
        ("missing inline map", "records r\nenum Choice = d::Choice", 2, "Scalar"),
        ("stands for many", "records r\nrecord Pair stands for first", 2, "one field"),
        ("stands for absent", "records r\nrecord Scalar stands for absent", 2, "absent"),
        ("unit tuple", "records r\nenum Choice = d::Choice { unit tuple }", 2, "unit"),
        ("unit block", "records r\nenum Choice = d::Choice { unit {} }", 2, "unit"),
        ("via declaration", "records r\nrecord Wrapped = d::Wrapped { value via c::x }", 2, "via"),
        (
            "via option declaration",
            "records r\nrecord Scalar = d::Scalar\nrecord Root = d::Root { maybe via c::x }\n",
            3,
            "via",
        ),
        (
            "via list declaration",
            "records r\nrecord Scalar = d::Scalar\nrecord Root = d::Root { items via c::x }\n",
            3,
            "via",
        ),
        ("mapped pieces", "records r\nrecord Pieces = d::Pieces", 2, "pieces"),
        ("payload pieces", "records r\nrecord Pieces", 2, "pieces"),
        ("stands for pieces", "records r\nrecord Pieces stands for bytes", 2, "pieces"),
        ("slice scalar", "records r\nrecord Scalar = d::Scalar { value slice }", 2, "slice"),
        (
            "slice declaration",
            "records r\nrecord Scalar = d::Scalar\nrecord Wrapped = d::Wrapped { value slice }",
            3,
            "slice",
        ),
        (
            "slice optional declaration",
            "records r\nrecord Scalar = d::Scalar\nrecord Root = d::Root { maybe slice }",
            3,
            "slice",
        ),
        ("boxed scalar", "records r\nrecord Scalar = d::Scalar { value boxed }", 2, "boxed"),
        (
            "boxed stands for",
            "records r\nrecord Scalar stands for value\nrecord Wrapped = d::Wrapped { value boxed }",
            3,
            "boxed",
        ),
        ("boxed list", "records r\nrecord Scalar = d::Scalar\nrecord Root = d::Root { items boxed }", 3, "boxed"),
        ("boxed inline", "records r\nrecord Scalar\nenum Choice = d::Choice { value boxed }", 3, "tuple"),
        ("boxed unit", "records r\nenum Choice = d::Choice { unit boxed }", 2, "tuple"),
    ];
    for (label, maps, line, reason) in cases {
        let error = translate(&schema, maps).expect_err(label);
        assert_eq!(error.line, line, "{label}: {error}");
        assert!(error.message.contains("schema refusal"), "{label}: {error}");
        assert!(error.message.contains(reason), "{label}: {error}");
        assert!(error.to_string().contains(&format!("line {line}: schema refusal")), "{label}: {error}");
    }
}

#[test]
fn maps_refuse_invalid_directions_and_stands_for_slice() {
    let schema = parse(
        "family directions 1
record Scalar { value: u32 }
record Alias { scalar: Scalar }
record Holder { value: option list 2 Alias }
enum Choice { held: Scalar }",
    )
    .expect("schema");
    let cases = [
        (
            "records r\nrecord Scalar = d::Out to record\nrecord Scalar = d::Other to record",
            3,
            "Scalar already has a line to record",
        ),
        (
            "records r\nrecord Scalar = d::Out to record\nrecord Scalar = d::In to domain\nrecord Scalar = d::Other to domain",
            4,
            "Scalar already has a line to domain",
        ),
        ("records r\ndirection to record\ndirection to domain", 3, "repeated header"),
        ("records r\nrecord Scalar stands for value to record", 2, "mirrored declaration"),
        ("records r\nrecord Scalar to domain", 2, "mirrored declaration"),
        ("records r\nrecord Scalar by hand to record", 2, "mirrored declaration"),
        ("records r\nrecord Scalar = d::Scalar both ways", 2, "both ways requires a direction header"),
        (
            "records r\nrecord Scalar = d::Scalar to record\nrecord Alias = d::Alias to domain",
            3,
            "Scalar is not mapped to domain",
        ),
        (
            "records r\nrecord Scalar = d::Scalar to domain\nenum Choice = d::Choice to record { held tuple }",
            3,
            "Scalar is not mapped to record",
        ),
        (
            "records r\nrecord Scalar = d::Scalar to record\nrecord Alias stands for scalar\nrecord Holder = d::Holder to domain",
            4,
            "Scalar is not mapped to domain",
        ),
        ("records r\nrecord Scalar stands for value slice", 2, "Scalar.value: stands for slice requires a list"),
    ];
    for (maps, line, reason) in cases {
        let error = translate(&schema, maps).expect_err(maps);
        assert_eq!(error.line, line, "{error}: {maps}");
        assert!(error.message.contains("schema directions"), "{error}");
        assert!(error.message.contains(reason), "{error}: expected {reason}");
    }
}

#[test]
fn direction_header_selects_defaults_and_lines_override_it() {
    let schema = parse(
        "family directions 1
record Row { value: u32 }
enum Choice { none }
record Incoming { value: u32 }
enum Duplex { none }",
    )
    .expect("schema");
    let output = translate(
        &schema,
        "records r
 direction to record
 record Row = d::Row
 enum Choice = d::Choice
 record Incoming = d::Incoming to domain
 enum Duplex = d::Duplex both ways",
    )
    .expect("maps");
    let functions: Vec<_> = output
        .lines()
        .filter_map(|line| line.strip_prefix("pub fn "))
        .map(|signature| signature.split_once('(').expect("parameter list").0)
        .collect();
    assert_eq!(
        functions,
        ["row_to_record", "choice_to_record", "incoming_to_domain", "duplex_to_record", "duplex_to_domain"]
    );
}

#[test]
fn split_directions_use_their_own_types_and_fields() {
    let schema = parse("family split 1\nrecord X { value: u32 }").expect("schema");
    let output = translate(
        &schema,
        "records r
 record X = a::X to record { value = sent }
 record X = b::Y to domain { value = received }",
    )
    .expect("maps");
    assert_eq!(output.matches("pub fn ").count(), 2);
    assert!(output.contains("pub fn x_to_record(value: &a::X) -> r::X"));
    assert!(output.contains("let a::X { sent: field_000000 } = value;"));
    assert!(output.contains("pub fn x_to_domain(record: r::X) -> b::Y"));
    assert!(output.contains("b::Y {\n        received: field_000000"));
}

#[test]
fn one_way_signatures_and_hand_calls_follow_directional_reach() {
    let schema = parse(
        "family oneway 1
record Hand { value: u32 }
record Text { text: bytes 8 }
record Outer { text: Text hand: Hand }",
    )
    .expect("schema");
    let output = translate(
        &schema,
        "records r
 direction to record
 use s = skein_codec::convert
 by hand h
 context d::Context
 with context h::hand_to_record
 refuses h::hand_to_record
 record Hand by hand
 record Text = d::Text { text via s::text }
 record Outer = d::Outer",
    )
    .expect("maps");
    assert!(output.contains("pub fn text_to_record(value: &d::Text) -> r::Text"));
    assert!(output.contains("text: skein_codec::convert::text_to_record(field_000000)"));
    assert!(
        output
            .contains("pub fn outer_to_record(value: &d::Outer, context: &d::Context) -> Result<r::Outer, r::Problem>")
    );
    assert!(output.contains("text: text_to_record(field_000000)"));
    assert!(output.contains("hand: h::hand_to_record(field_000001, context)?"));
    assert!(!output.contains("_to_domain"));
}

#[test]
fn maps_defaults_are_concrete_and_unused_hand_maps_need_no_module() {
    let schema = parse("family defaults 1\nrecord Row { nums: list 2 u32 }\nrecord Root { row: Row }").expect("schema");
    let output = translate(
        &schema,
        "records crate::records\nuse base = crate::domain\nuse d = base\nrecord Row = d::Row\nrecord Root by hand",
    )
    .expect("maps");
    assert!(output.starts_with("// Generated by skein-codegen from defaults 1 and its maps. Do not edit.\n"));
    assert!(output.contains("row_to_record(value: &crate::domain::Row) -> crate::records::Row"));
    assert!(output.contains("row_to_domain(record: crate::records::Row) -> crate::domain::Row"));
    assert!(!output.contains("root_to_"));
    assert!(output.contains("nums: field_000000.clone()"));
    assert!(output.contains("nums: field_000000\n"));
    for forbidden in ["From::from", "unwrap(", "expect(", " as ", "=> _", "..", "matches!", "fn helper"] {
        assert!(!output.contains(forbidden), "generated {forbidden}");
    }
}

#[test]
fn long_translation_pairs_expect_only_the_direction_over_the_line_bound() {
    let unit_variants = |count: usize| (0..count).map(|index| format!("v{index}")).collect::<Vec<_>>().join(", ");
    let fields = |count: usize| (0..count).map(|index| format!("f{index}: u32")).collect::<Vec<_>>().join(", ");
    let payload_variants =
        |count: usize| (0..count).map(|index| format!("v{index}: Field")).collect::<Vec<_>>().join(", ");
    let cases = [
        (format!("enum Wide {{ {} }}", unit_variants(3)), "enum Wide = d::Wide", 5, 5),
        (format!("enum Wide {{ {} }}", unit_variants(90)), "enum Wide = d::Wide", 92, 92),
        (format!("enum Wide {{ {} }}", unit_variants(98)), "enum Wide = d::Wide", 100, 100),
        (format!("enum Wide {{ {} }}", unit_variants(99)), "enum Wide = d::Wide", 101, 101),
        (format!("enum Wide {{ {} }}", unit_variants(120)), "enum Wide = d::Wide", 122, 122),
        (format!("record Wide {{ {} }}", fields(97)), "record Wide = d::Wide", 100, 100),
        (format!("record Wide {{ {} }}", fields(98)), "record Wide = d::Wide", 101, 101),
        (
            format!("record Field {{ value: u32 }} enum Wide {{ {} }}", payload_variants(16)),
            "record Field\nenum Wide = d::Wide",
            50,
            98,
        ),
        (
            format!("record Field {{ value: u32 }} enum Wide {{ {} }}", payload_variants(17)),
            "record Field\nenum Wide = d::Wide",
            53,
            104,
        ),
    ];
    let expectation = "#[expect(clippy::too_many_lines, reason = \"one translation step per field or variant (data/codec/maps.md, 4.1)\")]";
    for (declaration, mapping, record_lines, domain_lines) in cases {
        let schema = parse(&format!("family line_bound 1\n{declaration}")).expect("schema");
        let output = translate(&schema, &format!("records r\n{mapping}")).expect("maps");
        for (direction, lines) in [("record", record_lines), ("domain", domain_lines)] {
            let signature = format!("pub fn wide_to_{direction}(");
            let (prefix, body) = output.split_once(&signature).expect("pair emitted");
            let body = body.split_once('\n').expect("body starts").1.split_once("\n}\n").expect("body ends").0;
            assert_eq!(body.lines().filter(|line| !line.trim().is_empty()).count(), lines);
            let prefix = prefix.strip_suffix("#[must_use]\n").unwrap_or(prefix);
            let mut preceding = prefix.lines().rev();
            if lines > 100 {
                assert_eq!(preceding.next(), Some(expectation), "{direction}: {declaration}");
            }
            assert_ne!(preceding.next(), Some(expectation), "{direction}: {lines} lines");
        }
        assert!(!output.contains("// Maps line"));
        let expected_count = usize::from(record_lines > 100) + usize::from(domain_lines > 100);
        assert_eq!(output.matches("#[expect(").count(), expected_count);
    }
}

fn mark_error(source: &str, line: usize, reason: &str) {
    let schema = parse("family marks 1\nrecord Row { value: u32 }").expect("schema");
    let error = translate(&schema, source).expect_err("invalid mark");
    assert_eq!(error.line, line);
    assert!(error.message.contains("schema marks"), "{error}");
    assert!(error.message.contains(reason), "{error}");
}

#[test]
fn refusal_mark_requires_a_call() {
    mark_error("records r\nrefuses c::unused\nrecord Row = d::Row", 2, "uncalled function c::unused");
}

#[test]
fn context_mark_requires_a_by_hand_call() {
    mark_error(
        "records r\ncontext C\nwith context c::unused\nrecord Row = d::Row",
        3,
        "uncalled by-hand function c::unused",
    );
}

#[test]
fn refusal_mark_cannot_repeat_through_an_alias() {
    mark_error(
        "records r\nuse c = crate::conv\nrefuses c::x_to_record\nrefuses crate::conv::x_to_record\nrecord Row = d::Row { value via c::x }",
        4,
        "marked twice",
    );
}

#[test]
fn context_mark_cannot_repeat() {
    mark_error(
        "records r\ncontext C\nwith context h::row_to_record\nwith context h::row_to_record\nrecord Row = d::Row",
        4,
        "marked twice",
    );
}

#[test]
fn context_mark_requires_a_type() {
    mark_error("records r\nwith context h::row_to_record\nrecord Row = d::Row", 2, "requires a context line");
}

#[test]
fn context_type_requires_a_mark() {
    mark_error("records r\ncontext C\nrecord Row = d::Row", 2, "requires a function marked with context");
}

#[test]
fn signatures_follow_reach_in_each_direction() {
    let schema = parse(
        "family reach 1
record Hand { value: u32 }
record Converted { value: u32 }
record Nested { rows: list 2 Converted }
record Slice { values: option list 2 u32 }
record Contextual { item: Hand }
enum Outer { idle, held: Contextual }",
    )
    .expect("schema");
    let output = translate(
        &schema,
        "records r
use h = crate::hand
use d = crate::domain
by hand h
context core::option::Option<d::Context>
with context h::hand_to_record
refuses c::v_to_domain
refuses h::hand_to_record
record Hand by hand
record Converted = d::Converted { value via c::v }
record Nested = d::Nested
record Slice = d::Slice { values slice }
record Contextual = d::Contextual
enum Outer = d::Outer { held tuple }",
    )
    .expect("maps");
    for signature in [
        "converted_to_record(value: &crate::domain::Converted) -> r::Converted",
        "converted_to_domain(record: r::Converted) -> Result<crate::domain::Converted, r::Problem>",
        "nested_to_record(value: &crate::domain::Nested) -> r::Nested",
        "nested_to_domain(record: r::Nested) -> Result<crate::domain::Nested, r::Problem>",
        "slice_to_record(value: &crate::domain::Slice) -> Result<r::Slice, r::Problem>",
        "slice_to_domain(record: r::Slice) -> crate::domain::Slice",
        "contextual_to_record(value: &crate::domain::Contextual, context: &core::option::Option<crate::domain::Context>) -> Result<r::Contextual, r::Problem>",
        "contextual_to_domain(record: r::Contextual) -> crate::domain::Contextual",
        "outer_to_record(value: &crate::domain::Outer, context: &core::option::Option<crate::domain::Context>) -> Result<r::Outer, r::Problem>",
        "outer_to_domain(record: r::Outer) -> crate::domain::Outer",
    ] {
        assert!(output.contains(&format!("pub fn {signature} {{")), "missing {signature}");
    }
    assert!(output.contains("crate::hand::hand_to_record(field_000000, context)?"));
    assert!(output.contains("crate::hand::hand_to_domain(field_000000)"));
    assert!(output.contains("contextual_to_record(held, context)?"));
}

#[test]
fn mutable_context_reaches_only_the_directions_that_use_it() {
    let schema = parse(
        "family contextual 1
record Hand { value: u32 }
record Inner { hand: Hand }
record Outer { first: Inner second: Inner }",
    )
    .expect("schema");
    let maps = "records r
by hand h
context d::Context<'_>
with context h::hand_to_domain
record Hand by hand
record Inner = d::Inner
record Outer = d::Outer";
    let plain = translate(&schema, maps).expect("shared context");
    let mutable = translate(&schema, &maps.replace("context d::", "context mut d::")).expect("unique context");
    assert!(plain.contains("inner_to_domain(record: r::Inner, context: &d::Context<'_>)"));
    assert!(plain.contains("outer_to_domain(record: r::Outer, context: &d::Context<'_>)"));
    assert_eq!(mutable.matches("context: &mut d::Context<'_>").count(), 2);
    assert_eq!(mutable, plain.replace("context: &d::Context<'_>", "context: &mut d::Context<'_>"));
}

#[test]
fn mutable_context_requires_a_type_after_mut() {
    mark_error(
        "records r\ncontext mut\nwith context h::row_to_record\nrecord Row = d::Row",
        2,
        "expected context type",
    );
}

#[test]
fn a_maps_file_cannot_mix_context_forms() {
    for (first, second) in [("context C", "context mut C"), ("context mut C", "context C")] {
        mark_error(&format!("records r\n{first}\n{second}\nrecord Row = d::Row"), 3, "repeated header");
    }
}

#[test]
fn inserting_a_declaration_leaves_existing_translation_lines_in_order() {
    let source = "family stable 1\nrecord Leaf { value: u32 }\nrecord Root { leaf: Leaf }";
    let maps = "records r\nrecord Leaf = d::Leaf\nrecord Root = d::Root";
    let before = translate(&parse(source).expect("schema"), maps).expect("maps");
    let schema = parse(&source.replace("record Root", "record Added { value: bool }\nrecord Root")).expect("schema");
    let after = translate(&schema, &maps.replace("record Root", "record Added = d::Added\nrecord Root")).expect("maps");
    assert!(after.contains("pub fn added_to_record("));
    let mut later = after.lines();
    for line in before.lines() {
        assert!(later.any(|candidate| candidate == line), "missing line in order: {line}");
    }
}
