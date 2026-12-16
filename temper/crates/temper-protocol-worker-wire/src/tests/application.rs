//! Temper's declarations are held against its encoders (protocol/wires.md, 6).
use super::fixtures;
use crate::v1::Record;
use crate::{v1, wire};
use jig_protocol_worker_wire::{Carried, layouts::Plans};
use skein_lib::List;

#[test]
fn the_application_speaks_its_current_wire() {
    let application = crate::application(&fixtures::limits(), &[]).expect("application");
    let spoken = application.spoken.get(0).expect("the application's wire");
    assert_eq!(application.spoken.len(), 1);
    let prepared = skein_codec::schema::prepare(&[wire::TEXT]);
    assert_eq!(spoken, &crate::spoken(&[]));
    assert_eq!(spoken, &crate::spoken(&prepared));
    let prepared_application = crate::application(&fixtures::limits(), &prepared).expect("application");
    assert_eq!(prepared_application.spoken, application.spoken);
    assert_eq!(
        (spoken.name, spoken.version, spoken.layout, spoken.text),
        (wire::FAMILY, 12, wire::layout(&[]), wire::TEXT)
    );
}

fn payloads() -> [(Carried, &'static str, Box<[u8]>); 9] {
    let limits = fixtures::limits();
    let items = fixtures::items(1);
    let mut landed = List::with_capacity(1);
    landed.push(v1::Landed { tag: 17, commit: [3; 32], checked: true }).unwrap();
    let left = v1::Left { replayed: List::with_capacity(0), landed };
    let mut repositories = List::with_capacity(1);
    repositories.push(v1::SavedRepository { tag: 19, from_saved: true, landing: v1::Landing::Moved }).unwrap();
    let saved = v1::Saved { unhanded: List::with_capacity(0), unhanded_more: 0, repositories, documents: None };
    let preparation = v1::Preparation::Refused(v1::Tag { tag: 23 });
    let identity = crate::identity(&fixtures::identity(b"token"));
    [
        (Carried::Items, "Items", crate::items(&items)),
        (Carried::Left, "Left", crate::left(&left)),
        (Carried::Saved, "Saved", crate::saved(&saved)),
        (Carried::Preparation, "Preparation", crate::preparation(&preparation)),
        (Carried::Guides, "Guides", crate::guides(&guide_report())),
        (
            Carried::JobSpec,
            "JobSpec",
            v1::JobSpec {
                command: b"tool".as_slice().into(),
                request: b"{}".as_slice().into(),
                refusal: false,
                result: 512,
                outdated: true,
            }
            .encode(&limits)
            .unwrap(),
        ),
        (Carried::Grant, "Identity", identity.expose().into()),
        (Carried::Ask, "Ask", crate::ask(&v1::Ask::Landed(v1::Head { head: [11; 32] }))),
        (
            Carried::Answer,
            "Answer",
            crate::answer(&v1::Answer::Reds(v1::Reds { reds: List::with_capacity(0), watch: List::with_capacity(0) })),
        ),
    ]
}

#[test]
fn the_roots_name_the_declarations_temper_encodes() {
    let application = crate::application(&fixtures::limits(), &[]).unwrap();
    let schema = skein_codec::schema::parse(wire::TEXT.as_bytes()).unwrap();
    for (carried, declaration, bytes) in payloads() {
        let mut found = None;
        for root in &application.roots {
            if root.carried == carried {
                found = Some(root);
            }
        }
        let root = found.expect("translated part");
        assert_eq!(root.wire, wire::FAMILY);
        assert_eq!(root.declaration, declaration);
        let mut value = skein_codec::value::Value::with_room(256);
        value.decode(&schema, schema.find(root.declaration.as_bytes()).unwrap(), bytes).expect("encoder's declaration");
    }
    assert_eq!(application.roots.len(), 9);
    for root in &application.roots {
        assert_ne!(root.carried, Carried::JobResult, "tooling's result is opaque");
    }
}

#[test]
fn application_refuses_limits_past_the_wire_ceiling() {
    let mut limits = fixtures::limits();
    let prepared = skein_codec::schema::prepare(&[wire::TEXT]);
    for schemas in [&[][..], &*prepared] {
        limits.red_head = v1::CEILINGS.red_head;
        crate::application(&limits, schemas).unwrap();
        limits.red_head = v1::CEILINGS.red_head.checked_add(1).unwrap();
        let problem = v1::check_limits(&limits).expect_err("past the schema's ceiling");
        assert_eq!(crate::application(&limits, schemas).err(), Some(problem));
    }
}

fn prepared_schemas() -> &'static [skein_codec::schema::Schema] {
    use skein_codec::schema::{self, Schema};
    static SCHEMAS: std::sync::OnceLock<Box<[Schema]>> = std::sync::OnceLock::new();
    SCHEMAS.get_or_init(|| schema::prepare(&[wire::TEXT]))
}

#[test]
fn a_missing_application_root_is_refused_with_or_without_prepared_wires() {
    let (missing, _) = wire::TEXT.split_once("record Saved {").expect("first unsupplied root");
    for schemas in [prepared_schemas(), &[]] {
        let app = crate::application(&fixtures::limits(), schemas).unwrap();
        let Err(refusal) = Plans::new(&[missing], &app.roots, schemas) else { panic!("missing root accepted") };
        assert_eq!(refusal.as_ref(), b"wire temper-worker-wire Saved: no plan from the worker: no such root at Saved",);
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the parser's line is rendered as part of the expected diagnostic")]
fn a_shortened_engine_text_is_refused_with_or_without_prepared_wires() {
    let (short, _) = wire::TEXT.rsplit_once('}').expect("last record's closing brace");
    let error = skein_codec::schema::parse(short.as_bytes()).unwrap_err();
    let expected = format!("the engine's wire text does not parse at line {}", error.line);
    for schemas in [prepared_schemas(), &[]] {
        let app = crate::application(&fixtures::limits(), schemas).unwrap();
        let refusal = Plans::new(&[short], &app.roots, schemas).unwrap_err();
        assert_eq!(refusal.as_ref(), expected.as_bytes());
    }
}

fn peer(worker: &skein_codec::schema::Schema) -> jig_protocol_worker_wire::layouts::Peer {
    peer_from(wire::TEXT, worker)
}

fn peer_from(
    engine_text: &'static str,
    worker: &skein_codec::schema::Schema,
) -> jig_protocol_worker_wire::layouts::Peer {
    use jig_protocol_worker_wire::layouts::Theirs;
    let app = crate::application(&fixtures::limits(), &[]).unwrap();
    Plans::new(&[engine_text], &app.roots, &[])
        .unwrap()
        .judge(&[Theirs { name: wire::FAMILY, layout: worker.fingerprints().family().digest(), text: worker.text() }])
        .unwrap()
}

fn transcode(
    mode: skein_codec::layout::Mode,
    source: &skein_codec::schema::Schema,
    target: &skein_codec::schema::Schema,
    declaration: &str,
    bytes: &[u8],
) -> Box<[u8]> {
    use skein_codec::layout::{Plan, Workspace};
    let from = source.root(declaration.as_bytes(), None).unwrap();
    let to = target.root(declaration.as_bytes(), None).unwrap();
    let plan = Plan::between(mode, source, from, &[], target, to, &[]).unwrap();
    let mut workspace = Workspace::new();
    assert!(workspace.fit(&plan));
    let mut out = skein_lib::Buffer::with_capacity(1024);
    plan.convert(bytes, &mut out, &mut workspace).unwrap();
    out.to_boxed()
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the fixture derives a text by editing schema phrases")]
fn temper_roots_round_trip_in_their_carried_directions() {
    use jig_protocol_worker_wire::layouts::Nested;
    use skein_codec::{layout::Mode, schema::parse};
    // One new field in the reach of each root, and a removed field with a
    // default on the way back. The payloads use the real temper encoders.
    // The Items marker goes after its last field, the wake-reader flag.
    let mut text = wire::TEXT.replace("account: option u64 save:", "dropped account: option u64 = none save:");
    for end in [
        "read_offer_wake: bool = false }",
        "replayed: list 64 Replayed = [] }",
        "record Guides { guides: list 64 Guide }",
        "unhanded_more: u32 = 0 }",
        "record Tag { tag: u64 }",
        "droppable outdated: bool = false }",
        "email: text 256 }",
        "record Head { head: fixed 32 }",
        "watch: list 64 bytes 512 = [] }",
    ] {
        assert_eq!(text.matches(end).count(), 1, "{end}");
        text = text.replace(end, &format!("{} worker_mark: u32 = 17 }}", end.strip_suffix(" }").unwrap()));
    }
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let worker = parse(text.as_bytes()).unwrap();
    let mut peer = peer(&worker);
    assert!(!peer.same());
    let mut out = skein_lib::Buffer::with_capacity(1024);
    for (carried, declaration, bytes) in payloads() {
        let root = Nested::Carried(carried);
        match carried {
            Carried::Items | Carried::JobSpec | Carried::Grant | Carried::Answer => {
                peer.down(root, &bytes, &mut out).unwrap();
                assert_ne!(out.as_slice(), &*bytes, "{declaration} must cross layouts");
                assert_eq!(transcode(Mode::Read, &worker, &engine, declaration, out.as_slice()), bytes);
            }
            Carried::Left | Carried::Saved | Carried::Preparation | Carried::Guides | Carried::Ask => {
                let sent = transcode(Mode::Keep, &engine, &worker, declaration, &bytes);
                assert_ne!(sent, bytes, "{declaration} must cross layouts");
                peer.up(root, &sent, &mut out).unwrap();
                assert_eq!(out.as_slice(), &*bytes, "{declaration}");
            }
            Carried::JobResult => unreachable!("opaque, not a temper root"),
        }
    }
}

#[test]
fn a_layout_without_confinement_keeps_false_but_refuses_true() {
    use jig_protocol_worker_wire::layouts::{Cause, Nested};
    use skein_codec::schema::parse;

    let field = " confined: bool = false";
    assert_eq!(wire::TEXT.matches(field).count(), 1);
    // Opening plans borrow the engine's declared text for the process lifetime.
    let before: &str = wire::TEXT.replace(field, "").leak();
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let worker = parse(before.as_bytes()).unwrap();
    let root = Nested::Carried(Carried::Items);
    let mut downgrade = peer(&worker);
    assert!(!downgrade.same());
    let mut old = skein_lib::Buffer::with_capacity(1024);
    let limits = fixtures::limits();
    let ordinary = fixtures::items(1);
    let current = ordinary.encode(&limits).unwrap();
    downgrade.down(root, &current, &mut old).expect("false may be omitted");
    assert_ne!(old.as_slice(), current.as_ref());

    let mut upgrade = peer_from(before, &engine);
    let mut upgraded = skein_lib::Buffer::with_capacity(1024);
    upgrade.down(root, old.as_slice(), &mut upgraded).expect("an old sender defaults to false");
    let mut reader = skein_lib::Reader::new(upgraded.as_slice());
    assert_eq!(v1::Items::decode(&limits, &mut reader).unwrap(), ordinary);
    assert!(reader.is_empty());

    for count in [0, 1] {
        let confined = v1::Items { confined: true, ..fixtures::items(count) };
        let bytes = confined.encode(&limits).unwrap();
        let problem = downgrade.down(root, &bytes, &mut old).expect_err("true may not be omitted");
        assert_eq!(problem.cause, Cause::Field);
        assert_eq!(
            problem.kept().as_ref(),
            b"the worker's layout cannot keep temper-worker-wire Items.confined: field"
        );
        assert_eq!(old.as_slice(), []);
    }
}

/// temper/docs/design/protocol/wires.md, 8: the kind, not the spec, asks for discovery.
#[test]
fn job_spec_has_only_its_five_fields_in_order() {
    use skein_codec::schema::{FieldIx, Shape, parse};
    let schema = parse(wire::TEXT.as_bytes()).unwrap();
    let job_spec = schema.find(b"JobSpec").unwrap();
    let Shape::Record { first, count, .. } = schema.declaration(job_spec).shape else {
        panic!("JobSpec is a record");
    };
    let names = [b"command".as_slice(), b"request", b"refusal", b"result", b"outdated"];
    assert_eq!(usize::try_from(count).unwrap(), names.len());
    for (offset, name) in (0..count).zip(names) {
        let field = FieldIx::new(first.index().checked_add(offset).unwrap());
        assert_eq!(schema.spelled(schema.field(field).name), name);
    }
}

/// temper/docs/design/protocol/wires.md, 8: a worker that lacks refusal cannot keep a job asking for it.
#[test]
fn a_worker_without_refusal_cannot_keep_a_jobs_refusal_ask() {
    use jig_protocol_worker_wire::layouts::{Cause, Nested};
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let text =
        wire::TEXT.replace(" refusal: bool = false droppable result: u32 = 512 droppable outdated: bool = false", "");
    let worker = parse(text.as_bytes()).unwrap();
    let mut peer = peer(&worker);
    let limits = fixtures::limits();
    let root = Nested::Carried(Carried::JobSpec);
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let mut value = v1::JobSpec {
        command: b"tool".as_slice().into(),
        request: b"{}".as_slice().into(),
        refusal: true,
        result: 512,
        outdated: false,
    };
    let asked = value.encode(&limits).unwrap();
    let problem = peer.down(root, &asked, &mut out).expect_err("workers without refusal cannot keep the ask");
    assert_eq!(problem.cause, Cause::Field);
    assert_eq!(problem.kept().as_ref(), b"the worker's layout cannot keep temper-worker-wire JobSpec.refusal: field");
    assert_eq!(out.as_slice(), []);

    value.refusal = false;
    let unasked = value.encode(&limits).unwrap();
    peer.down(root, &unasked, &mut out).expect("workers without refusal keep the default");
    assert_ne!(out.as_slice(), &*unasked, "the worker's layout lacks the refusal fields");
    let current = transcode(Mode::Read, &worker, &engine, "JobSpec", out.as_slice());
    let mut reader = skein_lib::Reader::new(&current);
    assert_eq!(v1::JobSpec::decode(&limits, &mut reader).unwrap(), value);
    assert!(reader.is_empty());
}

/// temper/docs/design/protocol/wires.md, 8: an older worker may drop the outdated ask, not refusal.
#[test]
fn an_older_worker_keeps_a_close_by_dropping_its_outdated_ask() {
    use jig_protocol_worker_wire::layouts::Nested;
    use skein_codec::{
        layout::Mode,
        schema::{FieldIx, Shape, parse},
        value::Value,
    };
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let text = wire::TEXT.replace(" droppable outdated: bool = false", "");
    let worker = parse(text.as_bytes()).unwrap();
    let mut peer = peer(&worker);
    assert!(!peer.same(), "the worker's layout must lack the outdated ask");

    let limits = fixtures::limits();
    let value = v1::JobSpec {
        command: b"tool".as_slice().into(),
        request: b"{}".as_slice().into(),
        refusal: true,
        result: 8192,
        outdated: true,
    };
    let bytes = value.encode(&limits).unwrap();
    let mut out = skein_lib::Buffer::with_capacity(1024);
    peer.down(Nested::Carried(Carried::JobSpec), &bytes, &mut out).expect("old workers keep the close");
    let declaration = worker.find(b"JobSpec").unwrap();
    let Shape::Record { first, count: 4, .. } = worker.declaration(declaration).shape else {
        panic!("JobSpec without outdated");
    };
    let refusal = FieldIx::new(first.index().checked_add(2).unwrap());
    assert_eq!(worker.spelled(worker.field(refusal).name), b"refusal");
    let mut decoded = Value::with_room(7);
    let record = decoded.decode(&worker, declaration, out.to_boxed()).expect("the old JobSpec decodes");
    assert_eq!(decoded.boolean(decoded.field(record, refusal).unwrap()), Ok(true));

    let current = transcode(Mode::Read, &worker, &engine, "JobSpec", decoded.bytes());
    let mut reader = skein_lib::Reader::new(&current);
    let kept = v1::JobSpec::decode(&limits, &mut reader).unwrap();
    assert!(reader.is_empty());
    assert_eq!(kept, v1::JobSpec { outdated: false, ..value });
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the fixture derives the previous schema text")]
fn push_admission_keeps_the_wire_version_and_defaults_old_items() {
    use jig_protocol_worker_wire::layouts::{Cause, Nested};
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let without_copy = before_copies();
    let (before, field) = without_copy.split_once(" admit:").expect("the appended Repository field");
    let (_, after) = field.split_once(" }").expect("the end of Repository");
    let mut text = format!("{before} }}{after}")
        .replace(", admit: boxed Admit", "")
        .replace(", admitted, unadmitted: Unadmitted", "")
        .replace(" files: option FilesItem = none", "")
        .replace(" unhanded: list 16 Unhanded = [] unhanded_more: u32 = 0", "")
        .replace(", waiting_piece: WaitingPiece, received: Received, hand: HandPiece", "")
        .replace(", piece: Piece, handed: Handed, not_waiting", "");
    for line in without_copy.split_inclusive('\n') {
        for prefix in [
            "record Admit ",
            "record Unadmitted ",
            "record WaitingFile ",
            "record HandBounds ",
            "record FilesItem ",
            "enum Unhand ",
            "record Unhanded ",
            "record WaitingPiece ",
            "record Received ",
            "record HandPiece ",
            "record Piece ",
            "record Handed ",
            "enum LandCombine ",
            "record LandMember ",
            "enum Land ",
            "record LandRequest ",
            "record LandStale ",
            "enum LandAnswer ",
        ] {
            if line.starts_with(prefix) {
                text = text.replace(line, "");
                break;
            }
        }
    }
    let worker = parse(text.as_bytes()).unwrap();
    let mut peer = peer(&worker);
    assert!(!peer.same(), "the worker's layout predates push admission");
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let root = Nested::Carried(Carried::Items);
    let mut value = fixtures::items(1);
    let bytes = crate::items(&value);
    peer.down(root, &bytes, &mut out).expect("old worker keeps only the default");
    let current = transcode(Mode::Read, &worker, &engine, "Items", out.as_slice());
    let mut reader = skein_lib::Reader::new(&current);
    assert_eq!(v1::Items::decode(&fixtures::limits(), &mut reader).unwrap(), value);
    assert!(reader.is_empty());

    out.clear();
    value.repositories.get_mut(0).unwrap().admit = true;
    let bytes = crate::items(&value);
    assert_eq!(v1::Items::decode(&fixtures::limits(), &mut skein_lib::Reader::new(&bytes)).unwrap(), value);
    let problem = peer.down(root, &bytes, &mut out).expect_err("old worker cannot keep requested admission");
    assert_eq!(problem.cause, Cause::Field);
    assert_eq!(&*problem.kept(), b"the worker's layout cannot keep temper-worker-wire Repository.admit: field");
    assert_eq!(out.as_slice(), []);
}

#[expect(clippy::disallowed_types, reason = "the fixture derives the previous worker schema text")]
fn before_offer_wake() -> String {
    wire::TEXT.replace(" read_offer_wake: bool = false", "").replace(" wake: bool = false", "")
}

#[expect(clippy::disallowed_types, reason = "the fixture derives the previous worker schema text")]
fn before_check_offer_way() -> String {
    before_offer_wake()
        .replace(" check_offer_way: bool = false", "")
        .replace("record CheckOfferWay { tag: u64 branch: bytes 1024 way: option bytes 32 }\n", "")
        .replace(", check_offer_way: CheckOfferWay", "")
}

#[test]
fn checked_copy_delivery_waits_for_a_worker_that_checks_ways() {
    use jig_protocol_worker_wire::layouts::{Cause, Nested};
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let old = parse(before_check_offer_way().as_bytes()).unwrap();
    let mut older = peer(&old);
    let root = Nested::Carried(Carried::Items);
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let mut items = fixtures::items(1);
    older.down(root, &crate::items(&items), &mut out).expect("ordinary assignments use the default");
    let bytes = transcode(Mode::Read, &old, &engine, "Items", out.as_slice());
    assert_eq!(v1::Items::decode(&fixtures::limits(), &mut skein_lib::Reader::new(&bytes)).unwrap(), items);

    out.clear();
    items.check_offer_way = true;
    let refused = older.down(root, &crate::items(&items), &mut out).expect_err("the reader predates the way check");
    assert_eq!(refused.cause, Cause::Field);
    assert_eq!(&*refused.kept(), b"the worker's layout cannot keep temper-worker-wire Items.check_offer_way: field");
    assert_eq!(out.as_slice(), []);
}

#[expect(clippy::disallowed_types, reason = "the fixture derives the previous worker schema text")]
fn before_offer_answers() -> String {
    before_check_offer_way()
        .replace(" offer_answers: bool = false", "")
        .replace("record Offered { number: u32 way: option bytes 32 standing: bool }\n", "")
        .replace(", offered: Offered", "")
}

#[test]
fn a_copy_assignment_waits_for_a_worker_that_can_keep_offer_answers() {
    use jig_protocol_worker_wire::layouts::{Cause, Nested};
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let old = parse(before_offer_answers().as_bytes()).unwrap();
    let mut older = peer(&old);
    let root = Nested::Carried(Carried::Items);
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let mut items = fixtures::items(1);
    older.down(root, &crate::items(&items), &mut out).expect("ordinary assignments use the default");
    let bytes = transcode(Mode::Read, &old, &engine, "Items", out.as_slice());
    assert_eq!(v1::Items::decode(&fixtures::limits(), &mut skein_lib::Reader::new(&bytes)).unwrap(), items);
    out.clear();
    items.read_goals = true;
    items.offer_answers = true;
    let refused = older.down(root, &crate::items(&items), &mut out).expect_err("a copy needs the offer answer");
    assert_eq!(refused.cause, Cause::Field);
    assert_eq!(&*refused.kept(), b"the worker's layout cannot keep temper-worker-wire Items.offer_answers: field");
    assert_eq!(out.as_slice(), []);
}

// The deployed shape before the copy fields, with admission still present.
#[expect(clippy::disallowed_types, reason = "the layout fixture derives a schema text for the previous worker")]
fn before_goals() -> String {
    let mut text =
        before_offer_answers().replace(" read_goals: bool = false", "").replace(" goals: DeliveryGoals = not_read", "");
    for line in wire::TEXT.split_inclusive('\n') {
        if line.starts_with("record Goal ")
            || line.starts_with("record Goals ")
            || line.starts_with("record GoalsFault ")
            || line.starts_with("enum DeliveryGoals ")
        {
            text = text.replace(line, "");
        }
    }
    text
}

#[test]
fn a_chat_waits_for_a_worker_that_reads_goals_but_a_goal_does_not() {
    use jig_protocol_worker_wire::layouts::{Cause, Nested};
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let old = parse(before_goals().as_bytes()).unwrap();
    let mut older = peer(&old);
    let root = Nested::Carried(Carried::Items);
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let mut items = fixtures::items(1);
    older.down(root, &crate::items(&items), &mut out).expect("a goal's items are unchanged");
    let bytes = transcode(Mode::Read, &old, &engine, "Items", out.as_slice());
    assert_eq!(v1::Items::decode(&fixtures::limits(), &mut skein_lib::Reader::new(&bytes)).unwrap(), items);
    out.clear();
    items.read_goals = true;
    let refused = older.down(root, &crate::items(&items), &mut out).expect_err("a chat needs a goals reader");
    assert_eq!(refused.cause, Cause::Field);
    assert_eq!(&*refused.kept(), b"the worker's layout cannot keep temper-worker-wire Items.read_goals: field");
    assert_eq!(out.as_slice(), []);

    let before_wake = parse(before_offer_wake().as_bytes()).unwrap();
    let mut older = peer(&before_wake);
    older.down(root, &crate::items(&items), &mut out).expect("the previous worker reads goals");
    out.clear();
    items.read_offer_wake = true;
    let refused = older.down(root, &crate::items(&items), &mut out).expect_err("a chat needs a wake reader");
    assert_eq!(refused.cause, Cause::Field);
    assert_eq!(&*refused.kept(), b"the worker's layout cannot keep temper-worker-wire Items.read_offer_wake: field");
    assert_eq!(out.as_slice(), []);

    let mut current = peer(&engine);
    current.down(root, &crate::items(&items), &mut out).expect("the current layout keeps the chat's items");
    assert_eq!(v1::Items::decode(&fixtures::limits(), &mut skein_lib::Reader::new(out.as_slice())).unwrap(), items);
}

#[expect(clippy::disallowed_types, reason = "the layout fixture derives a schema text for the previous worker")]
fn before_copies() -> String {
    before_goals()
        .replace("record Replay { branch: bytes 1024 from: fixed 32 onto: fixed 32 }\n", "")
        .replace(", replay: Replay", "")
        .replace("record Target { branch: bytes 1024 expected: option fixed 32 }\n", "")
        .replace(" offer: option Target = none", "")
        .replace(" copy: bool = false", "")
        .replace("record Replayed { tag: u64 conflicts: Files }\n", "")
        .replace(" replayed: list 64 Replayed = []", "")
        .replace("enum FinishHook { same, other, none }\n", "")
        .replace("record OfferFacts { title: bytes 256 body: bytes 16384 finish: FinishHook way: option bytes 32 = none hook: option bytes 64 = none }\n", "")
        .replace(" offer: option OfferFacts = none rewind: bool = false", "")
}

#[test]
fn an_older_worker_cannot_drop_copy_marks_targets_or_replay_starts() {
    use jig_protocol_worker_wire::layouts::{Cause, Nested};
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let worker = parse(before_copies().as_bytes()).unwrap();
    let mut peer = peer(&worker);
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let root = Nested::Carried(Carried::Items);
    let mut value = fixtures::items(1);
    let bytes = crate::items(&value);
    peer.down(root, &bytes, &mut out).expect("defaults fit the previous layout");
    let current = transcode(Mode::Read, &worker, &engine, "Items", out.as_slice());
    assert_eq!(v1::Items::decode(&fixtures::limits(), &mut skein_lib::Reader::new(&current)).unwrap(), value);

    let ordinary = value.repositories.get(0).unwrap().clone();
    let v1::Access::Writable(writable) = ordinary.access.clone() else { panic!("writable fixture") };
    let offered = v1::Access::Writable(v1::Writable {
        offer: Some(v1::Target { branch: b"offer".as_slice().into(), expected: Some([2; 32]) }),
        ..writable
    });
    let replay = v1::Start::Replay(v1::Replay { branch: b"copy".as_slice().into(), from: [1; 32], onto: [2; 32] });
    for (item, cause) in [
        (v1::Repository { copy: true, ..ordinary.clone() }, Cause::Field),
        (v1::Repository { access: offered, ..ordinary.clone() }, Cause::Field),
        (v1::Repository { start: replay, ..ordinary }, Cause::Variant),
    ] {
        *value.repositories.get_mut(0).unwrap() = item;
        let bytes = crate::items(&value);
        assert_eq!(v1::Items::decode(&fixtures::limits(), &mut skein_lib::Reader::new(&bytes)).unwrap(), value);
        out.clear();
        let problem = peer.down(root, &bytes, &mut out).expect_err("the run waits for a worker that keeps the item");
        assert_eq!(problem.cause, cause);
        assert!(out.as_slice().is_empty(), "refusal sends no partial items");
    }
}

#[test]
fn an_older_offer_ask_reads_without_a_way_or_hook() {
    use jig_protocol_worker_wire::layouts::Nested;
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let older = before_goals().replace(" way: option bytes 32 = none hook: option bytes 64 = none", "");
    let ask = v1::Ask::Admit(Box::new(v1::Admit {
        documents_parent: None,
        merge_base: None,
        finish_hook: false,
        claims: None,
        documents: None,
        tag: 4,
        branch: b"offer".as_slice().into(),
        expected: Some([2; 32]),
        commit: [3; 32],
        offer: Some(v1::OfferFacts {
            wake: false,
            goals: v1::DeliveryGoals::NotRead,
            title: b"Offer".as_slice().into(),
            body: b"Checked".as_slice().into(),
            finish: v1::FinishHook::Same,
            way: None,
            hook: None,
        }),
        rewind: false,
    }));
    let previous = before_offer_wake();
    for layout in [&older, &previous] {
        let worker = parse(layout.as_bytes()).unwrap();
        let mut peer = peer(&worker);
        let mut out = skein_lib::Buffer::with_capacity(1024);
        let bytes = crate::ask(&ask);
        let old = transcode(Mode::Keep, &engine, &worker, "Ask", &bytes);
        assert_ne!(old, bytes, "the old layout does not carry wake");
        peer.up(Nested::Carried(Carried::Ask), &old, &mut out).expect("the old offer converts");
        let decoded =
            v1::Ask::decode(&fixtures::limits(), &mut skein_lib::Reader::new(out.as_slice())).expect("offer ask");
        assert_eq!(decoded, ask);
    }
}

#[test]
fn admission_ask_and_answers_round_trip() {
    let limits = fixtures::limits();
    let facts = v1::OfferFacts {
        wake: true,
        goals: v1::DeliveryGoals::NotRead,
        way: Some(b"land".as_slice().into()),
        hook: Some(Box::from([b'd'; 40])),
        title: b"Offer".as_slice().into(),
        body: b"Checked".as_slice().into(),
        finish: v1::FinishHook::Same,
    };
    for (expected, offer, rewind) in
        [(None, None, false), (Some([2; 32]), Some(facts), false), (Some([2; 32]), None, true)]
    {
        let ask = v1::Ask::Admit(Box::new(v1::Admit {
            documents_parent: None,
            merge_base: None,
            finish_hook: false,
            claims: None,
            documents: None,
            offer,
            rewind,
            tag: 4,
            branch: b"change/7".as_slice().into(),
            expected,
            commit: [3; 32],
        }));
        let bytes = crate::ask(&ask);
        let mut reader = skein_lib::Reader::new(&bytes);
        assert_eq!(v1::Ask::decode(&limits, &mut reader).unwrap(), ask);
        assert!(reader.is_empty());
    }
    for answer in [v1::Answer::Admitted, v1::Answer::Unadmitted(v1::Unadmitted { words: b"no room".as_slice().into() })]
    {
        let bytes = crate::answer(&answer);
        let mut reader = skein_lib::Reader::new(&bytes);
        assert_eq!(v1::Answer::decode(&limits, &mut reader).unwrap(), answer);
        assert!(reader.is_empty());
    }
}

#[test]
fn an_older_worker_admits_without_exact_head_evidence() {
    use jig_protocol_worker_wire::layouts::Nested;
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let (prefix, fields) = wire::TEXT.split_once(" merge_base:").unwrap();
    let (_, rest) = fields.split_once('\n').unwrap();
    let older = skein_lib::bytes::concat(&[prefix.as_bytes(), b" }\n", rest.as_bytes()]);
    let worker = parse(&older).unwrap();
    let ask = v1::Ask::Admit(Box::new(v1::Admit {
        documents_parent: None,
        merge_base: None,
        finish_hook: false,
        claims: Some(v1::AdmitClaims { lines: List::with_capacity(0), reverts: List::with_capacity(0) }),
        documents: None,
        offer: None,
        rewind: false,
        tag: 4,
        branch: b"change/7".as_slice().into(),
        expected: Some([2; 32]),
        commit: [3; 32],
    }));
    let current = crate::ask(&ask);
    let old = transcode(Mode::Read, &engine, &worker, "Ask", &current);
    assert!(old.len() < current.len(), "the older ask has neither field");
    let mut out = skein_lib::Buffer::with_capacity(1024);
    peer(&worker).up(Nested::Carried(Carried::Ask), &old, &mut out).expect("the older ask converts");
    assert_eq!(out.as_slice(), current.as_ref());
}

/// temper/docs/design/protocol/wires.md, 8: a worker must keep the project's hook ceiling.
#[test]
fn a_worker_without_the_hook_ceiling_cannot_keep_a_nondefault_one() {
    use jig_protocol_worker_wire::layouts::{Cause, Nested};
    use skein_codec::schema::parse;
    let root = Nested::Carried(Carried::Items);
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let mut value = fixtures::items(1);
    value.hook_timeout_max_seconds = 1800;
    let bytes = crate::items(&value);
    let text = wire::TEXT.replace(" hook_timeout_max_seconds: u32 = 3600", "");
    let without_ceiling = parse(text.as_bytes()).unwrap();
    let mut older = peer(&without_ceiling);
    let problem = older.down(root, &bytes, &mut out).expect_err("Keep must not drop a nondefault ceiling");
    assert_eq!(problem.cause, Cause::Field);
    assert_eq!(
        &*problem.kept(),
        b"the worker's layout cannot keep temper-worker-wire Items.hook_timeout_max_seconds: field"
    );
    assert_eq!(out.as_slice(), []);
}

#[test]
fn git_identity_with_a_field_the_worker_lacks_is_refused() {
    use jig_protocol_worker_wire::layouts::{Cause, Nested};
    let text = wire::TEXT.replace("email: text 256", "worker_mark: u32 = 17");
    let worker = skein_codec::schema::parse(text.as_bytes()).unwrap();
    let value = crate::identity(&fixtures::identity(b"token"));
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let problem = peer(&worker).down(Nested::Carried(Carried::Grant), value.expose(), &mut out).unwrap_err();
    assert_eq!(problem.cause, Cause::Field);
    assert_eq!(&*problem.kept(), b"the worker's layout cannot keep temper-worker-wire Identity.email: field");
    assert_eq!(out.as_slice(), []);
}

fn shop_guide() -> v1::Guide {
    v1::Guide {
        repository: b"acme/shop".as_slice().into(),
        commit: b"9f8e7d6c5b4a39000ff1e2d3c4b5a69788776655".as_slice().into(),
        path: b"AGENTS.md".as_slice().into(),
        digest: [23; 32],
        bytes: 3201,
        whole: true,
    }
}

fn guide_report() -> v1::Guides {
    let mut guides = List::with_capacity(1);
    guides.push(shop_guide()).unwrap();
    v1::Guides { guides }
}

#[test]
fn guides_round_trip_empty_and_nonempty_reports() {
    use skein_lib::Reader;
    for report in [v1::Guides { guides: List::with_capacity(0) }, guide_report()] {
        let bytes = crate::guides(&report);
        let mut reader = Reader::new(&bytes);
        assert_eq!(v1::Guides::decode(&fixtures::limits(), &mut reader).unwrap(), report);
        assert!(reader.is_empty());
    }
}

#[test]
#[expect(clippy::disallowed_methods, clippy::disallowed_types, reason = "the layout fixture is ordinary test Rust")]
fn the_guides_layouts_open_in_both_orders_and_leave_answers_unchanged() {
    use jig_protocol_worker_wire::{
        self as jig,
        layouts::{Plans, Theirs},
        v22,
    };
    use skein_codec::schema::parse;
    let old_app: &str =
        wire::TEXT.lines().filter(|line| !line.starts_with("record Guide")).collect::<Vec<_>>().join("\n").leak();
    // Drop the later model and output kinds too, so no later kind reuses an older tag.
    let old_jig: &str = jig::wire::TEXT
        .replace("\nrecord Guides { task: u64 attempt: u64 bytes: AskBytes }", "")
        .replace(", guides: Guides, model: Model, output: Output", "")
        .replace(", model_given: ModelGiven, output_kept: OutputKept, output_busy: OutputBusy", "")
        .leak();
    let app = crate::application(&fixtures::limits(), &[]).unwrap();
    let mut old_roots = List::with_capacity(8);
    for root in &app.roots {
        if root.carried != Carried::Guides {
            old_roots.push(*root).unwrap();
        }
    }
    let limits = v22::Limits { work_left_some: 45, ..v22::CEILINGS };
    let answer = v22::Answer {
        bound: None,
        cut: List::with_capacity(0),
        task: 7,
        attempt: 2,
        turns: 0,
        spent: 0,
        read: None,
        refused: List::with_capacity(0),
        ending: v22::Ending::Parked(v22::Parked { work: v22::Work { left: Some(Box::new([0; 4])), saved: None } }),
    };
    for (engine, worker, roots) in [
        ([old_jig, old_app], [jig::wire::TEXT, wire::TEXT], &old_roots),
        ([jig::wire::TEXT, wire::TEXT], [old_jig, old_app], &app.roots),
    ] {
        let [worker_jig, worker_app] = worker.map(|text| parse(text.as_bytes()).unwrap());
        let mut plans = Plans::new(&engine, roots, &[]).unwrap();
        let mut peer = plans
            .judge(&[
                Theirs {
                    name: jig::wire::FAMILY,
                    layout: worker_jig.fingerprints().family().digest(),
                    text: worker_jig.text(),
                },
                Theirs {
                    name: wire::FAMILY,
                    layout: worker_app.fingerprints().family().digest(),
                    text: worker_app.text(),
                },
            ])
            .expect("both builds open across layouts");
        let table = plans.fit_table(&peer, &limits).unwrap();
        assert!(!table.iter().any(|rule| rule.kind == jig::Kind::Guides.number()), "neither mixed pair takes guides");
        let bytes = answer.encode(&limits).unwrap();
        let read = jig::convert::start_receive(&mut peer, jig::Kind::Answer.number(), &bytes, &limits);
        let jig::convert::Advance::Frame(frame) = read else { panic!("answer must still decode: {read:?}") };
        assert_eq!(&frame.bytes()[8..], bytes.as_ref());
    }
}

fn before_documents_end() -> Box<str> {
    let mut text = wire::TEXT.replace(", documents: DocumentsEnd", "");
    for line in wire::TEXT.split_inclusive('\n') {
        if line.starts_with("enum DocumentsLanding ")
            || line.starts_with("enum DocumentsSavePhase ")
            || line.starts_with("record DocumentsEnd ")
        {
            text = text.replace(line, "");
        }
    }
    text.into_boxed_str()
}

#[test]
fn chat_file_wire_values_round_trip_at_their_ceilings() {
    use skein_lib::{Reader, bytes::zeroed};
    const PIECE_BYTES: usize = 65_536;
    const NAME_BYTES: usize = 128;
    const FILES: u32 = 16;
    let limits = fixtures::limits();
    let files = fixtures::files_item();
    assert_eq!(u64::from(files.measure(&limits).unwrap()), v1::FilesItem::encoded_bound(&limits).unwrap());
    let mut items = fixtures::items(1);
    items.files = Some(files);
    let bytes = crate::items(&items);
    let mut reader = Reader::new(&bytes);
    assert_eq!(v1::Items::decode(&limits, &mut reader).unwrap(), items);
    assert!(reader.is_empty());

    let mut numbers = List::with_capacity(FILES);
    for number in 1..=FILES {
        numbers.push(u64::from(number)).unwrap();
    }
    for ask in [
        v1::Ask::WaitingPiece(v1::WaitingPiece { number: u64::MAX, offset: u32::MAX }),
        v1::Ask::Received(v1::Received { numbers }),
        v1::Ask::Hand(v1::HandPiece {
            name: zeroed(NAME_BYTES),
            size: 2 * u32::try_from(PIECE_BYTES).unwrap(),
            sha256: [7; 32],
            offset: u32::try_from(PIECE_BYTES).unwrap(),
            bytes: zeroed(PIECE_BYTES),
        }),
    ] {
        let bytes = crate::ask(&ask);
        let mut reader = Reader::new(&bytes);
        assert_eq!(v1::Ask::decode(&limits, &mut reader).unwrap(), ask);
        assert!(reader.is_empty());
    }
    for answer in [
        v1::Answer::Piece(v1::Piece { bytes: zeroed(PIECE_BYTES) }),
        v1::Answer::Handed(v1::Handed { number: u64::MAX }),
        v1::Answer::NotWaiting,
    ] {
        let bytes = crate::answer(&answer);
        let mut reader = Reader::new(&bytes);
        assert_eq!(v1::Answer::decode(&limits, &mut reader).unwrap(), answer);
        assert!(reader.is_empty());
    }

    let mut unhanded = List::with_capacity(FILES);
    for why in [
        v1::Unhand::NotRegular,
        v1::Unhand::Name,
        v1::Unhand::TooLarge,
        v1::Unhand::PastTurn,
        v1::Unhand::Unreadable,
        v1::Unhand::Unanswered,
    ] {
        unhanded.push(v1::Unhanded { name: zeroed(NAME_BYTES), why }).unwrap();
    }
    for _ in unhanded.len()..FILES {
        let why = v1::Unhand::Refused(v1::Unadmitted { words: zeroed(512) });
        unhanded.push(v1::Unhanded { name: zeroed(NAME_BYTES), why }).unwrap();
    }
    let saved = v1::Saved { repositories: List::with_capacity(0), documents: None, unhanded, unhanded_more: 3 };
    let bytes = crate::saved(&saved);
    let mut reader = Reader::new(&bytes);
    assert_eq!(v1::Saved::decode(&limits, &mut reader).unwrap(), saved);
    assert!(reader.is_empty());
}

#[test]
fn a_worker_without_files_items_accepts_none_but_not_some() {
    use jig_protocol_worker_wire::layouts::{Cause, Nested};
    use skein_codec::{layout::Mode, schema::parse};
    let current = parse(wire::TEXT.as_bytes()).unwrap();
    let mut previous = wire::TEXT
        .replace(" droppable files: option FilesItem", " files: option FilesItem")
        .replace(" files: option FilesItem = none", "");
    for line in wire::TEXT.split_inclusive('\n') {
        if line.starts_with("record FilesItem ")
            || line.starts_with("record WaitingFile ")
            || line.starts_with("record HandBounds ")
        {
            previous = previous.replace(line, "");
        }
    }
    let previous = parse(previous.as_bytes()).expect("layout without the files item");
    let mut older = peer(&previous);
    let root = Nested::Carried(Carried::Items);
    let mut items = fixtures::items(1);
    let mut out = skein_lib::Buffer::with_capacity(16_384);
    let bytes = crate::items(&items);
    older.down(root, &bytes, &mut out).expect("the default keeps the old assignment");
    let restored = transcode(Mode::Read, &previous, &current, "Items", out.as_slice());
    assert_eq!(&*restored, &*bytes);
    let mut reader = skein_lib::Reader::new(&restored);
    assert_eq!(v1::Items::decode(&fixtures::limits(), &mut reader).unwrap(), items);
    assert!(reader.is_empty());

    items.files = Some(fixtures::files_item());
    let refusal = older.down(root, &crate::items(&items), &mut out).expect_err("files are not droppable");
    assert_eq!(refusal.cause, Cause::Field);
    assert_eq!(refusal.part.as_ref(), "files");
    assert_eq!(out.as_slice(), []);
}

// The layout before documents has neither the documents fields nor the later claims field.
fn before_documents() -> skein_codec::schema::Schema {
    let mut text = before_documents_end()
        .replace(" droppable documents: option DocumentsItem = none", "")
        .replace(" documents: option Landing = none", "")
        .replace(" documents: option DocumentsChange = none", "")
        .replace(" claims: option AdmitClaims = none", "");
    for line in wire::TEXT.split_inclusive('\n') {
        if line.starts_with("record DocumentsItem ")
            || line.starts_with("enum DocumentEdit ")
            || line.starts_with("record EditedDocument ")
            || line.starts_with("record DocumentsChange ")
            || line.starts_with("record AdmitClaims ")
            || line.starts_with("record ClaimLine ")
        {
            text = text.replace(line, "");
        }
    }
    skein_codec::schema::parse(text.as_bytes()).unwrap()
}

#[test]
fn an_older_worker_keeps_the_source_ref_and_the_pinned_start() {
    use jig_protocol_worker_wire::layouts::Nested;
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let previous = wire::TEXT
        .replace(" droppable destination:", " destination:")
        .replace(" destination: option bytes 1024 = none", "")
        .replace(" documents_parent: option fixed 32 = none", "");
    let worker = parse(previous.as_bytes()).unwrap();
    let mut value = fixtures::items(1);
    value.documents = Some(v1::DocumentsItem {
        tag: 7,
        name: b"documents".as_slice().into(),
        remote: b"org/shop.git".as_slice().into(),
        git: None,
        identity: 1,
        account: None,
        reference: b"refs/temper/7/d7".as_slice().into(),
        start: Some([4; 32]),
        writable: true,
        destination: Some(b"refs/temper/7/d8".as_slice().into()),
    });
    let mut out = skein_lib::Buffer::with_capacity(1024);
    peer(&worker)
        .down(Nested::Carried(Carried::Items), &crate::items(&value), &mut out)
        .expect("only the new write destination is droppable");
    let bytes = transcode(Mode::Read, &worker, &engine, "Items", out.as_slice());
    let mut reader = skein_lib::Reader::new(&bytes);
    value.documents.as_mut().unwrap().destination = None;
    assert_eq!(v1::Items::decode(&fixtures::limits(), &mut reader).unwrap(), value);
    assert!(reader.is_empty());
}

#[test]
fn an_older_worker_drops_only_the_documents_item() {
    use jig_protocol_worker_wire::layouts::Nested;
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let worker = before_documents();
    let mut value = fixtures::items(1);
    value.rerun = Some(3);
    value.hook_timeout_max_seconds = 1_800;
    let kept = value.clone();
    value.documents = Some(v1::DocumentsItem {
        destination: None,
        tag: 7,
        name: b"documents".as_slice().into(),
        remote: b"org/shop.git".as_slice().into(),
        git: Some(b"project-git".as_slice().into()),
        identity: 1,
        account: Some(5),
        reference: b"refs/temper/7/d7".as_slice().into(),
        start: Some([4; 32]),
        writable: true,
    });
    let mut out = skein_lib::Buffer::with_capacity(1024);
    peer(&worker)
        .down(Nested::Carried(Carried::Items), &crate::items(&value), &mut out)
        .expect("documents are droppable");
    let bytes = transcode(Mode::Read, &worker, &engine, "Items", out.as_slice());
    let mut reader = skein_lib::Reader::new(&bytes);
    assert_eq!(v1::Items::decode(&fixtures::limits(), &mut reader).unwrap(), kept);
    assert!(reader.is_empty());
}

#[test]
fn older_saved_and_admit_read_with_no_documents() {
    use jig_protocol_worker_wire::layouts::Nested;
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let worker = before_documents();
    let mut peer = peer(&worker);
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let mut repositories = List::with_capacity(1);
    repositories.push(v1::SavedRepository { tag: 7, from_saved: false, landing: v1::Landing::Moved }).unwrap();
    let saved = v1::Saved { unhanded: List::with_capacity(0), unhanded_more: 0, repositories, documents: None };
    let ask = v1::Ask::Admit(Box::new(v1::Admit {
        documents_parent: None,
        merge_base: None,
        finish_hook: false,
        claims: None,
        tag: 7,
        branch: b"change/7".as_slice().into(),
        expected: Some([4; 32]),
        commit: [5; 32],
        offer: None,
        rewind: false,
        documents: None,
    }));
    for (carried, declaration, current, added) in
        [(Carried::Saved, "Saved", crate::saved(&saved), 1), (Carried::Ask, "Ask", crate::ask(&ask), 2)]
    {
        let old = transcode(Mode::Keep, &engine, &worker, declaration, &current);
        assert_eq!(old.len() + added, current.len(), "the previous layout lacks those optional members");
        peer.up(Nested::Carried(carried), &old, &mut out).unwrap();
        assert_eq!(out.as_slice(), &*current, "{declaration} restores the none default");
    }
}

#[test]
fn documents_end_asks_round_trip_all_four_outcomes() {
    for landing in [
        v1::DocumentsLanding::Landed(v1::Commit { commit: [5; 32] }),
        v1::DocumentsLanding::Moved,
        v1::DocumentsLanding::Explained(v1::PushFailure {
            repository: None,
            reason: v1::PushReason::Unreachable,
            diagnostic: v1::Diagnostic { output: b"connection lost".as_slice().into(), cut: 8 },
        }),
        v1::DocumentsLanding::Failed,
    ] {
        let ask = v1::Ask::Documents(v1::DocumentsEnd { landing, phase: None });
        let bytes = crate::ask(&ask);
        let mut reader = skein_lib::Reader::new(&bytes);
        assert_eq!(v1::Ask::decode(&fixtures::limits(), &mut reader).unwrap(), ask);
        assert!(reader.is_empty());
    }
}

#[test]
fn a_documents_admission_ask_reads_from_the_previous_layout() {
    use jig_protocol_worker_wire::layouts::Nested;
    use skein_codec::{layout::Mode, schema::parse};
    let engine = parse(wire::TEXT.as_bytes()).unwrap();
    let worker = parse(before_documents_end().as_bytes()).unwrap();
    let ask = v1::Ask::Admit(Box::new(v1::Admit {
        documents_parent: None,
        merge_base: None,
        finish_hook: false,
        claims: None,
        tag: 7,
        branch: b"refs/temper/7/d7".as_slice().into(),
        expected: Some([4; 32]),
        commit: [5; 32],
        offer: None,
        rewind: false,
        documents: Some(v1::DocumentsChange { files: List::with_capacity(0), patch: Box::new([]), cut: 0 }),
    }));
    let bytes = crate::ask(&ask);
    let old = transcode(Mode::Keep, &engine, &worker, "Ask", &bytes);
    assert_eq!(old, bytes, "adding the end ask leaves the admission encoding unchanged");
    let mut out = skein_lib::Buffer::with_capacity(1024);
    peer(&worker).up(Nested::Carried(Carried::Ask), &old, &mut out).expect("the old admission converts");
    let mut reader = skein_lib::Reader::new(out.as_slice());
    assert_eq!(v1::Ask::decode(&fixtures::limits(), &mut reader).unwrap(), ask);
    assert!(reader.is_empty());
}

#[test]
fn a_create_only_assignment_cannot_be_kept_by_a_leased_write_worker() {
    use jig_protocol_worker_wire::layouts::{Cause, Nested};
    use skein_codec::{layout::Mode, schema::parse};
    let current = parse(wire::TEXT.as_bytes()).expect("current worker schema");
    let previous = wire::TEXT.replace(", create_only: Branch", "");
    let previous = parse(previous.as_bytes()).expect("worker without create-only access");
    let mut older = peer(&previous);
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let root = Nested::Carried(Carried::Items);
    let mut items = fixtures::items(1);
    let item = items.repositories.get_mut(0).expect("one repository");
    item.start = v1::Start::Commit(v1::Commit { commit: [1; 32] });
    item.access = v1::Access::Writable(v1::Writable {
        push: b"topic".as_slice().into(),
        expected: Some([1; 32]),
        landing: None,
        delivered: None,
        pin: None,
        offer: None,
    });
    older.down(root, &crate::items(&items), &mut out).expect("kind 7 needs no publication capability");
    let bytes = transcode(Mode::Read, &previous, &current, "Items", out.as_slice());
    assert_eq!(v1::Items::decode(&fixtures::limits(), &mut skein_lib::Reader::new(&bytes)).unwrap(), items);
    out.clear();
    let item = items.repositories.get_mut(0).expect("one repository");
    item.access = v1::Access::CreateOnly(v1::Branch { branch: b"ways-1".as_slice().into() });
    item.admit = true;
    let refusal = older.down(root, &crate::items(&items), &mut out).expect_err("older worker cannot create");
    assert_eq!(refusal.cause, Cause::Variant);
    assert_eq!(out.as_slice(), []);
}
