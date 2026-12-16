//! Opening and converting worker layouts (jig/docs/design/protocol/channel/layouts.md, 8).
use crate as wire;
use crate::layouts::{Cause, MAX_TEXTS, Nested, Peer, Plans, Site, Theirs};
use crate::{Carried, KINDS, Kind, Record, Root, v22};
#[expect(clippy::disallowed_types, reason = "the test spells a fingerprint independently of the protocol")]
use core::fmt::Write;
use skein_codec::{
    layout::{Mode, Refused},
    schema::{self, Schema},
};
use skein_lib::{Buffer, List, Reader, Rng};

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "sample fixtures edit text and read ASCII schema identifiers"
)]
#[path = "layout_samples.rs"]
pub(super) mod samples;
use super::fixtures::LIMITS;
use samples::{DOWN, ROOM, Shim, UP, draw, frame, parse, put, replace, stated};

const APP: &str = "family jig-test-app 1\nrecord Down { number: u16 engine_note: u32 = 7 }\nrecord Up { number: u16 engine_note: u8 = 7 }";
const TEXTS: [&str; 5] =
    [crate::SCHEMA, smith_channel::PIECES_SCHEMA, smith_charter::SCHEMA, smith_transcript::SCHEMA, APP];
const CARRIED: [(Carried, &str, Mode); 9] = [
    (Carried::Items, "Down", Mode::Keep),
    (Carried::Left, "Up", Mode::Read),
    (Carried::Saved, "Up", Mode::Read),
    (Carried::Preparation, "Up", Mode::Read),
    (Carried::JobSpec, "Down", Mode::Keep),
    (Carried::JobResult, "Up", Mode::Read),
    (Carried::Grant, "Down", Mode::Keep),
    (Carried::Ask, "Up", Mode::Read),
    (Carried::Answer, "Down", Mode::Keep),
];

fn roots() -> List<Root> {
    let mut roots = List::with_capacity(9);
    for (carried, declaration, _) in CARRIED {
        roots.push(Root { carried, wire: "jig-test-app", declaration }).expect("one root per part");
    }
    roots
}

fn judge_worker(worker: &Schema) -> Peer {
    Plans::new(&[crate::SCHEMA], &List::uncapped(), &[])
        .expect("current text")
        .judge(&[stated(worker)])
        .expect("worker layout fits")
}

fn current_table() -> List<skein_channel::Kind> {
    crate::schema(&LIMITS).expect("current wire table").kinds
}

fn kind_in(table: &List<skein_channel::Kind>, number: u16) -> Option<skein_channel::Kind> {
    for rule in table {
        if rule.kind == number {
            return Some(*rule);
        }
    }
    None
}

#[test]
fn equal_layouts_do_not_parse_worker_texts_or_convert_values() {
    let mut plans = Plans::new(&TEXTS, &roots(), &[]).expect("engine texts");
    let engine = TEXTS.map(parse);
    let mut theirs = engine.each_ref().map(stated);
    for wire in &mut theirs {
        wire.text = b"not a schema";
    }
    let mut peer = plans.judge(&theirs).expect("equal digests bypass parsing");
    assert!(peer.same());
    assert!(peer.gaps().is_empty());
    assert_eq!(plans.derivations(crate::wire::FAMILY), 0);
    assert_eq!(peer.table(&LIMITS).expect("peer table"), current_table());
    let mut out = Buffer::with_capacity(8);
    let bytes = b"opaque";
    for rule in KINDS {
        if rule.kind >= DOWN {
            assert_eq!(peer.sends(rule.body), Some(rule.kind));
            assert_eq!(peer.send(rule.body, bytes, &mut out), Ok(rule.kind));
        } else {
            assert_eq!(peer.receive(rule.kind, bytes, &mut out), Ok(rule.body));
        }
        assert_eq!(out.as_slice(), bytes);
    }
    for nested in [Nested::Charter, Nested::Turn] {
        peer.down(nested, bytes, &mut out).expect("same part down");
        assert_eq!(out.as_slice(), bytes);
    }
    for nested in [Nested::Result, Nested::Turn] {
        peer.up(nested, bytes, &mut out).expect("same part up");
        assert_eq!(out.as_slice(), bytes);
    }
    for (part, _, mode) in CARRIED {
        match mode {
            Mode::Keep => peer.down(Nested::Carried(part), bytes, &mut out),
            Mode::Read => peer.up(Nested::Carried(part), bytes, &mut out),
        }
        .expect("same carried part");
        assert_eq!(out.as_slice(), bytes);
    }
    assert_eq!(peer.up(Nested::Charter, bytes, &mut out).expect_err("wrong direction").cause, Cause::Malformed);
}

#[test]
fn worker_only_additions_do_not_make_keep_gaps() {
    let text = samples::richer(crate::SCHEMA);
    let text = replace(&text, ", part_busy: PartBusy", ", part_busy: PartBusy, worker_only: PartBusy");
    let peer = judge_worker(&parse(&text));
    assert!(!peer.same());
    assert!(peer.gaps().is_empty());
}

#[test]
fn missing_optional_kinds_are_not_gaps_but_their_present_payloads_can_refuse() {
    let text = replace(
        crate::SCHEMA,
        ", restarting: Restarting, figures: Figures, read_usage: ReadUsage, pause: Pause, part_kept: PartKept, part_busy: PartBusy",
        "",
    );
    assert!(judge_worker(&parse(&text)).gaps().is_empty());

    let text = replace(&text, "job: Job, ", "");
    let text = replace(&text, "asked: Asked", "asked: Asked, figures: Figures");
    let text = replace(&text, "places: u32 limits: list 1024 Limit", "places: u32 limits: list 512 Limit");
    let gaps = judge_worker(&parse(&text)).gaps();
    assert_eq!(gaps.len(), 2);
    let job = gaps.get(0).expect("required kind");
    assert_eq!((job.site, job.why), (Site::Frame, Refused::Variant));
    assert_eq!(&*job.words(), b"the worker's layout cannot keep jig-worker-wire FromEngine.job: variant");
    let figures = gaps.get(1).expect("present optional kind's payload");
    assert_eq!((figures.site, figures.why), (Site::Frame, Refused::Narrowed));
    assert_eq!(&*figures.words(), b"the worker's layout cannot keep jig-worker-wire Figures.limits: narrowed");
}

#[test]
fn keep_gaps_follow_value_type_order_not_wire_or_root_order() {
    let frame = replace(crate::SCHEMA, "record Check { name: text 32 }", "record Check { name: text 3 }");
    let charter = replace(smith_charter::SCHEMA, "    check_timeout: option duration\n", "");
    let turn = replace(smith_transcript::SCHEMA, "    model: text 128\n", "    model: text 32\n");
    let app = replace(APP, " engine_note: u32 = 7", "");
    let worker = [&app, &turn, &charter, &frame].map(|text| parse(text));
    let mut roots = List::with_capacity(9);
    for &(carried, declaration, _) in CARRIED.iter().rev() {
        roots.push(Root { carried, wire: "jig-test-app", declaration }).expect("one root per part");
    }
    let gaps = Plans::new(&[APP, crate::SCHEMA, smith_charter::SCHEMA, smith_transcript::SCHEMA], &roots, &[])
        .expect("engine texts")
        .judge(&worker.each_ref().map(stated))
        .expect("worker layout fits")
        .gaps();
    let expected = [
        (Site::Frame, "jig-worker-wire", Refused::Narrowed, "Check", "name"),
        (Site::Charter, "smith-charter", Refused::Field, "Charter", "check_timeout"),
        (Site::Turn, "smith-transcript", Refused::Narrowed, "Turn", "model"),
        (Site::Carried(Carried::Items), "jig-test-app", Refused::Field, "Down", "engine_note"),
        (Site::Carried(Carried::JobSpec), "jig-test-app", Refused::Field, "Down", "engine_note"),
        (Site::Carried(Carried::Grant), "jig-test-app", Refused::Field, "Down", "engine_note"),
        (Site::Carried(Carried::Answer), "jig-test-app", Refused::Field, "Down", "engine_note"),
    ];
    assert_eq!(gaps.len(), 7);
    for (gap, expected) in gaps.iter().zip(expected) {
        assert_eq!((gap.site, gap.wire.as_ref(), gap.why, gap.declaration.as_ref(), gap.part.as_ref()), expected);
    }
}

const SPEED_REFUSAL: &[u8] = b"the worker's layout cannot keep smith-charter Llm.speed: field";

fn agent_without_speed() -> (Peer, Schema, Schema) {
    let older = replace(smith_charter::SCHEMA, " speed: option Speed = none", "");
    let older = replace(&older, "record Speed { name: text 32 also: list 2 text 32 prices: Prices }\n", "");
    let older = parse(&older);
    let current = parse(smith_charter::SCHEMA);
    let peer = Plans::new(&[crate::SCHEMA, smith_charter::SCHEMA], &List::uncapped(), &[])
        .expect("engine texts")
        .judge(&[stated(&parse(crate::SCHEMA)), stated(&older)])
        .expect("worker layout fits");
    (peer, older, current)
}

#[test]
fn an_older_agent_keeps_only_charters_without_a_speed() {
    use smith_charter::v5 as charter;
    let (mut peer, older, current) = agent_without_speed();
    let mut original = Buffer::with_capacity(ROOM);
    draw(&current, current.find(b"Charter").expect("charter root"), &mut Rng::new(0x0508), &mut original, true);
    let bytes = original.as_slice();
    let mut value = charter::Charter::decode(&smith_charter::CEILINGS, &mut Reader::new(bytes)).expect("charter");
    let mut converted = Buffer::with_capacity(ROOM);
    peer.down(Nested::Charter, bytes, &mut converted).expect("none can be dropped");
    let mut restored = Buffer::with_capacity(ROOM);
    Shim::new(Mode::Read, &older, &current, "Charter")
        .convert(converted.as_slice(), &mut restored)
        .expect("the new layout reads the old one");
    assert_eq!(restored.as_slice(), bytes);

    let speed = charter::Speed {
        name: b"ultrafast".as_slice().into(),
        also: List::uncapped(),
        prices: value.main.prices.clone(),
    };
    value.main.speed = Some(speed.clone());
    for alternative_only in [false, true] {
        if alternative_only {
            value.main.speed = None;
            let mut model = value.main.clone();
            model.speed = Some(speed.clone());
            value.models = List::from_boxed(Box::new([model]));
        }
        let bytes = value.encode(&smith_charter::CEILINGS).expect("the current layout holds the speed");
        let refused = peer.down(Nested::Charter, &bytes, &mut converted).expect_err("some speed cannot be dropped");
        assert_eq!(refused.cause, Cause::Field);
        assert_eq!(&*refused.kept(), SPEED_REFUSAL);
        assert!(converted.is_empty());
    }
    let gaps = peer.gaps();
    assert_eq!(gaps.len(), 2);
    for (gap, site) in gaps.iter().zip([Site::Charter, Site::Llm]) {
        assert_eq!((gap.site, gap.why), (site, Refused::Field));
        assert_eq!(&*gap.words(), SPEED_REFUSAL);
    }
}

fn model_at(current: &Schema) -> smith_charter::v5::Llm {
    use smith_charter::v5::{Llm, Record};
    let mut buffer = Buffer::with_capacity(ROOM);
    draw(current, current.find(b"Llm").expect("LLM root"), &mut Rng::new(0x0508), &mut buffer, true);
    Llm::decode(&smith_charter::CEILINGS, &mut Reader::new(buffer.as_slice())).expect("LLM")
}

fn give_model(peer: &mut Peer, llm: Box<[u8]>) -> crate::ModelAnswer {
    const TASK: u64 = 7;
    const ATTEMPT: u64 = 2;
    const CALL: &[u8] = b"model-call";
    let limits = crate::CEILINGS;
    let record = crate::ModelGiven {
        task: TASK,
        attempt: ATTEMPT,
        name: CALL.into(),
        answer: crate::ModelAnswer::Llm(crate::ModelLlm { llm }),
    };
    let body = record.encode(&limits).expect("model answer");
    let mut frame =
        skein_channel::frame_writer(Kind::ModelGiven.number(), u32::try_from(body.len()).expect("bounded model"))
            .expect("frame");
    frame.put(&body).expect("model body fits");
    let sent =
        crate::convert::send(peer, frame.finish().expect("model frame"), &limits).expect("a model answer goes down");
    let record = crate::ModelGiven::decode(&limits, &mut Reader::new(&sent.bytes()[8..])).expect("model answer body");
    assert_eq!((record.task, record.attempt, record.name.as_ref()), (TASK, ATTEMPT, CALL));
    record.answer
}

#[test]
fn a_model_without_speed_converts_to_the_older_layout() {
    use smith_charter::v5::Record as SmithRecord;
    let (mut peer, older, current) = agent_without_speed();
    let mut model = model_at(&current);
    model.speed = None;
    let llm = model.encode(&smith_charter::CEILINGS).expect("model");
    let crate::ModelAnswer::Llm(converted) = give_model(&mut peer, llm.clone()) else { panic!("model kept") };
    let mut restored = Buffer::with_capacity(ROOM);
    Shim::new(Mode::Read, &older, &current, "Llm")
        .convert(&converted.llm, &mut restored)
        .expect("the new layout reads the old one");
    assert_eq!(restored.as_slice(), llm.as_ref());
}

#[test]
fn a_model_whose_speed_cannot_be_kept_goes_as_refused() {
    use smith_charter::v5::{Record as SmithRecord, Speed};
    let (mut peer, _, current) = agent_without_speed();
    let mut model = model_at(&current);
    model.speed =
        Some(Speed { name: b"ultrafast".as_slice().into(), also: List::uncapped(), prices: model.prices.clone() });
    let answer = give_model(&mut peer, model.encode(&smith_charter::CEILINGS).expect("model"));
    assert_eq!(answer, crate::ModelAnswer::Refused(crate::ModelWords { words: SPEED_REFUSAL.into() }));
}

const FIELD_LINE: &str = " droppable line: option text 512 = none";
const OPTIONAL_FIELD: &str = " optional: bool = false";

#[test]
fn an_old_charter_reads_field_rules_as_required() {
    let (mut peer, older, current, value) = field_rule_layouts(Some(OPTIONAL_FIELD));
    let restored = round_trip_field_rules(&mut peer, &older, &current, &value);
    assert!(!restored.tools.deliver.unwrap().fields.get(0).unwrap().optional);
}

#[test]
fn an_old_agent_cannot_take_a_delivery_with_an_optional_rule() {
    let (mut peer, _, _, mut value) = field_rule_layouts(Some(OPTIONAL_FIELD));
    value.tools.deliver.as_mut().unwrap().fields.get_mut(0).unwrap().optional = true;
    let bytes = value.encode(&smith_charter::CEILINGS).expect("optional field encodes");
    let mut converted = Buffer::with_capacity(ROOM);
    let refused =
        peer.down(Nested::Charter, &bytes, &mut converted).expect_err("the agent must understand optionality");
    assert_eq!(refused.cause, Cause::Field);
    assert_eq!(&*refused.kept(), b"the worker's layout cannot keep smith-charter FieldRule.optional: field");
    assert!(converted.is_empty());
    assert_eq!(peer.gaps().get(0).unwrap().site, Site::Charter);
}

#[test]
fn an_old_worker_takes_a_field_without_its_line() {
    let (mut peer, older, current, mut value) = field_rule_layouts(None);
    let field = value.tools.deliver.as_mut().unwrap().fields.get_mut(0).unwrap();
    field.optional = true;
    field.line = Some(b"Choose a way to land the change.".as_slice().into());
    let restored = round_trip_field_rules(&mut peer, &older, &current, &value);
    value.tools.deliver.as_mut().unwrap().fields.get_mut(0).unwrap().line = None;
    assert_eq!(restored, value);
}

fn round_trip_field_rules(
    peer: &mut Peer,
    older: &Schema,
    current: &Schema,
    value: &smith_charter::Charter,
) -> smith_charter::Charter {
    let bytes = value.encode(&smith_charter::CEILINGS).expect("charter encodes");
    let mut converted = Buffer::with_capacity(ROOM);
    peer.down(Nested::Charter, &bytes, &mut converted).expect("the older layout takes the charter");
    let mut restored = Buffer::with_capacity(ROOM);
    Shim::new(Mode::Read, older, current, "Charter")
        .convert(converted.as_slice(), &mut restored)
        .expect("the current layout adds the defaults");
    smith_charter::Charter::decode(&smith_charter::CEILINGS, &mut Reader::new(restored.as_slice()))
        .expect("converted charter")
}

fn field_rule_layouts(also_remove: Option<&str>) -> (Peer, Schema, Schema, smith_charter::Charter) {
    let mut older = replace(smith_charter::SCHEMA, FIELD_LINE, "");
    if let Some(field) = also_remove {
        older = replace(&older, field, "");
    }
    let older = parse(&older);
    let current = parse(smith_charter::SCHEMA);
    let peer = Plans::new(&[crate::SCHEMA, smith_charter::SCHEMA], &List::uncapped(), &[])
        .expect("engine texts")
        .judge(&[stated(&parse(crate::SCHEMA)), stated(&older)])
        .expect("worker layout fits");
    let mut bytes = Buffer::with_capacity(ROOM);
    draw(&current, current.find(b"Charter").expect("charter root"), &mut Rng::new(0x0508), &mut bytes, true);
    let mut value =
        smith_charter::Charter::decode(&smith_charter::CEILINGS, &mut Reader::new(bytes.as_slice())).expect("charter");
    let mut rules = List::with_capacity(1);
    rules
        .push(smith_charter::FieldRule { name: b"way".as_slice().into(), max: 32, optional: false, line: None })
        .unwrap();
    value.tools.deliver = Some(smith_charter::ChangeRule { checks_must_pass: true, fields: rules });
    (peer, older, current, value)
}

#[test]
fn an_older_agent_keeps_only_charters_without_conversation() {
    use smith_charter::v5 as charter;
    const WORDS: &[u8] = b"the worker's layout cannot keep smith-charter Charter.conversation: field";
    let older = parse(&replace(smith_charter::SCHEMA, "    conversation: bool = false\n", ""));
    let current = parse(smith_charter::SCHEMA);
    let mut peer = Plans::new(&[crate::SCHEMA, smith_charter::SCHEMA], &List::uncapped(), &[])
        .expect("engine texts")
        .judge(&[stated(&parse(crate::SCHEMA)), stated(&older)])
        .expect("worker layout fits");
    let mut original = Buffer::with_capacity(ROOM);
    draw(&current, current.find(b"Charter").expect("charter root"), &mut Rng::new(0x0508), &mut original, true);
    let mut value =
        charter::Charter::decode(&smith_charter::CEILINGS, &mut Reader::new(original.as_slice())).expect("charter");
    assert!(!value.conversation);
    let mut converted = Buffer::with_capacity(ROOM);
    peer.down(Nested::Charter, original.as_slice(), &mut converted).expect("false can be dropped");
    let mut restored = Buffer::with_capacity(ROOM);
    Shim::new(Mode::Read, &older, &current, "Charter")
        .convert(converted.as_slice(), &mut restored)
        .expect("older charter reads with its default");
    let restored = charter::Charter::decode(&smith_charter::CEILINGS, &mut Reader::new(restored.as_slice()))
        .expect("converted charter");
    assert_eq!(restored, value);
    value.mode = charter::Mode::Finite;
    value.conversation = true;
    let bytes = value.encode(&smith_charter::CEILINGS).expect("current layout holds conversation");
    let refused = peer.down(Nested::Charter, &bytes, &mut converted).expect_err("true must be kept");
    assert_eq!(refused.cause, Cause::Field);
    assert_eq!(&*refused.kept(), WORDS);
    assert!(converted.is_empty());
    let gaps = peer.gaps();
    assert_eq!(gaps.len(), 1);
    let gap = gaps.get(0).expect("one charter gap");
    assert_eq!((gap.site, gap.why), (Site::Charter, Refused::Field));
    assert_eq!(&*gap.words(), WORDS);
}

#[test]
fn cached_kind_bounds_follow_the_supplied_limits() {
    const ASK_BYTES: u32 = 5;
    // Ask has three u64 fields and a u32 length before its bytes.
    const ASK_BOUND: u32 = 3 * 8 + 4 + ASK_BYTES;
    let mut plans = Plans::new(&[crate::SCHEMA], &List::uncapped(), &[]).expect("engine text");
    let worker = parse(crate::SCHEMA);
    let peer = plans.judge(&[stated(&worker)]).expect("same worker layout");
    plans.fit_table(&peer, &LIMITS).expect("prime the cache");

    let limits = v22::Limits { ask_bytes: ASK_BYTES, ..LIMITS };
    let table = plans.fit_table(&peer, &limits).expect("fit updated bounds");
    assert_eq!(kind_in(&table, Kind::Ask.number()).expect("ask kind").largest, ASK_BOUND);
}

#[test]
fn frames_round_trip_at_both_worker_layouts() {
    let engine = parse(crate::SCHEMA);
    let older = parse(&samples::older(crate::SCHEMA));
    let richer = parse(&samples::richer(crate::SCHEMA));
    let mut rng = Rng::new(0x2280_0100);
    let mut bridged = Buffer::with_capacity(ROOM);
    let mut returned = Buffer::with_capacity(ROOM);
    let mut tagged = Buffer::with_capacity(ROOM);
    for (worker, missing) in [(&older, Some(Kind::PartBusy)), (&richer, None)] {
        let mut peer = judge_worker(worker);
        assert!(!peer.same());
        let mut sent = Shim::new(Mode::Read, worker, &engine, "FromEngine");
        let mut received = Shim::new(Mode::Keep, &engine, worker, "FromWorker");
        for rule in KINDS {
            let original = frame(&engine, *rule, &mut rng, true);
            let (&tag, body) = original.split_first().expect("tagged value");
            if rule.kind >= DOWN {
                if Some(rule.body) == missing {
                    assert_eq!(
                        peer.send(rule.body, body, &mut bridged).expect_err("absent kind").cause,
                        Cause::Variant
                    );
                    continue;
                }
                let kind = peer.send(rule.body, body, &mut bridged).expect("engine sends supported kind");
                assert_eq!(peer.sends(rule.body), Some(kind));
                tagged.clear();
                put(&mut tagged, &[offset(kind, DOWN)]);
                put(&mut tagged, bridged.as_slice());
                sent.convert(tagged.as_slice(), &mut returned).expect("shim reads worker layout");
                let decoded = v22::FromEngine::decode(&crate::CEILINGS, &mut Reader::new(returned.as_slice()))
                    .expect("shim produced engine codec bytes");
                assert_eq!(decoded.encode(&crate::CEILINGS).expect("frame encodes"), original, "{:?}", rule.body);
            } else {
                received.convert(&original, &mut tagged).expect("shim keeps worker message");
                let (&worker, body) = tagged.as_slice().split_first().expect("worker tag");
                assert_eq!(peer.receive(number(worker, UP), body, &mut returned), Ok(rule.body));
                assert_eq!(number(tag, UP), rule.kind);
                assert_eq!(returned.as_slice(), original.get(1..).expect("original body"), "{:?}", rule.body);
            }
        }
    }
}

fn offset(kind: u16, base: u16) -> u8 {
    u8::try_from(kind.checked_sub(base).expect("in the frame range")).expect("one byte tag")
}

fn number(tag: u8, base: u16) -> u16 {
    base.checked_add(u16::from(tag)).expect("in the frame range")
}

#[test]
fn nested_values_cross_at_each_owners_layout_and_in_their_direction() {
    let engine = TEXTS.map(parse);
    let charter = replace(smith_charter::SCHEMA, "    check_timeout: option duration", "    worker_note: u8 = 6");
    let charter = replace(&charter, "    label: option text 64", "    worker_note: u8 = 8");
    let transcript = replace(smith_transcript::SCHEMA, "    system: option text 1048576", "    worker_note: u8 = 9");
    let app = replace(APP, "engine_note: u32 = 7", "worker_note: u8 = 8");
    let app = replace(&app, "engine_note: u8 = 7", "worker_note: u16 = 8");
    let theirs =
        [parse(&samples::older(crate::SCHEMA)), parse(TEXTS[1]), parse(&charter), parse(&transcript), parse(&app)];
    let mut peer = Plans::new(&TEXTS, &roots(), &[])
        .expect("engine texts")
        .judge(&theirs.each_ref().map(stated))
        .expect("all plans derive");
    assert!(!peer.same());
    let mut rng = Rng::new(0x0508_2280);
    let mut original = Buffer::with_capacity(ROOM);
    let mut changed = Buffer::with_capacity(ROOM);
    let mut returned = Buffer::with_capacity(ROOM);
    for (nested, declaration, mode, ours, worker) in [
        (Nested::Charter, "Charter", Mode::Keep, &engine[2], &theirs[2]),
        (Nested::Result, "RunResult", Mode::Read, &engine[2], &theirs[2]),
        (Nested::Turn, "Turn", Mode::Keep, &engine[3], &theirs[3]),
        (Nested::Turn, "Turn", Mode::Read, &engine[3], &theirs[3]),
    ]
    .into_iter()
    .chain(CARRIED.map(|(part, declaration, mode)| (Nested::Carried(part), declaration, mode, &engine[4], &theirs[4])))
    {
        original.clear();
        draw(ours, ours.find(declaration.as_bytes()).expect("sample root"), &mut rng, &mut original, true);
        match mode {
            Mode::Keep => {
                peer.down(nested, original.as_slice(), &mut changed).expect("peer keeps part");
                Shim::new(Mode::Read, worker, ours, declaration)
                    .convert(changed.as_slice(), &mut returned)
                    .expect("worker reads part");
            }
            Mode::Read => {
                Shim::new(Mode::Keep, ours, worker, declaration)
                    .convert(original.as_slice(), &mut changed)
                    .expect("worker keeps part");
                peer.up(nested, changed.as_slice(), &mut returned).expect("peer reads part");
            }
        }
        assert_ne!(changed.as_slice(), original.as_slice(), "{nested:?} has another layout");
        assert_eq!(returned.as_slice(), original.as_slice(), "{nested:?}");
    }
    peer.up(Nested::Carried(Carried::Left), &[0, 42, 0, 99], &mut returned)
        .expect("up skips a nondefault worker field");
    assert_eq!(returned.as_slice(), &[0, 42, 7]);
}

#[test]
fn refusing_a_value_names_the_source_part_and_clears_output() {
    let worker =
        replace(&samples::older(crate::SCHEMA), "record Check { name: text 32 }", "record Check { name: text 3 }");
    let mut peer = judge_worker(&parse(&worker));
    let mut out = Buffer::with_capacity(ROOM);
    assert_eq!(peer.sends(Kind::PartBusy), None);
    let refused = peer.send(Kind::PartBusy, &[], &mut out).expect_err("worker lacks the kind");
    assert_eq!(refused.cause, Cause::Variant);
    assert_eq!(&*refused.read(), b"jig-worker-wire FromEngine.part_busy: variant");

    let mut assignment = super::fixtures::assignment_resumed();
    assignment.parts = Box::from(b"kept-part".as_slice());
    let body = assignment.encode(&crate::CEILINGS).expect("valid assignment bytes");
    let refused = peer.send(Kind::Assignment, &body, &mut out).expect_err("only the default parts may drop");
    assert_eq!(refused.cause, Cause::Field);
    assert_eq!(&*refused.kept(), b"the worker's layout cannot keep jig-worker-wire Assignment.parts: field");
    assert!(out.is_empty());

    let body = v22::Check { name: Box::from(b"abcd".as_slice()) }.encode(&LIMITS).expect("engine bound holds");
    let refused = peer.send(Kind::Check, &body, &mut out).expect_err("worker bound is three");
    assert_eq!(refused.cause, Cause::Narrowed);
    assert_eq!(&*refused.read(), b"jig-worker-wire Check.name: narrowed");
    let body = v22::Check { name: Box::from(b"abc".as_slice()) }.encode(&LIMITS).expect("at the worker bound");
    assert_eq!(peer.send(Kind::Check, &body, &mut out), Ok(Kind::Check.number()));
    assert_eq!(out.as_slice(), &*body);
    let refused = peer.send(Kind::Check, &body, &mut Buffer::with_capacity(6)).expect_err("output one byte short");
    assert_eq!(refused.cause, Cause::Large);
    assert_eq!(&*refused.read(), b"jig-worker-wire FromEngine.check: too large");

    let mut peer = judge_worker(&parse(&samples::richer(crate::SCHEMA)));
    let shifted_fact = Kind::Fact.number().checked_add(1).expect("worker tag inserted");
    let refused = peer.receive(shifted_fact, &[1], &mut out).expect_err("fact body is cut");
    assert_eq!(refused.cause, Cause::Malformed);
    assert_eq!(&*refused.read(), b"jig-worker-wire FromWorker.fact: malformed");
    assert!(out.is_empty());
}

#[test]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "a test assembles refusal texts independently of their formatter"
)]
fn opening_refuses_the_first_bad_wire_in_engine_order_with_its_words() {
    let mut plans = Plans::new(&TEXTS, &roots(), &[]).expect("engine texts");
    let engine = TEXTS.map(parse);
    let [jig, pieces, charter, transcript, app] = engine.each_ref().map(stated);
    let malformed = Theirs { layout: [0; 32], text: b"family smith-charter 5\n@", ..charter };
    let foreign = Theirs { layout: [0; 32], text: APP.as_bytes(), ..charter };
    let wrong = Theirs { layout: [1; 32], ..charter };
    let pieces_wrong = Theirs { layout: [2; 32], ..pieces };
    let mut pieces_engine = String::new();
    for byte in pieces.layout.iter().take(8) {
        write!(pieces_engine, "{byte:02x}").expect("two hex digits");
    }
    let pieces_text = format!(
        "wire smith-pieces: the worker's layout 0202020202020202 is not the engine's {pieces_engine}, and pieces cross as written"
    );
    for (wires, why) in [
        ([app, transcript, malformed, pieces].as_slice(), b"wire jig-worker-wire: the worker states none".as_slice()),
        ([app, transcript, malformed, pieces_wrong, jig].as_slice(), pieces_text.as_bytes()),
        (
            [app, transcript, malformed, pieces, jig].as_slice(),
            b"wire smith-charter: the worker's text does not parse at line 2",
        ),
        (
            [app, transcript, foreign, pieces, jig].as_slice(),
            b"wire smith-charter: the worker's text is of jig-test-app",
        ),
        (
            [app, transcript, wrong, pieces, jig].as_slice(),
            b"wire smith-charter: the worker's text is not its layout 0101010101010101",
        ),
        ([app, transcript, charter, pieces, jig, jig].as_slice(), b"wire jig-worker-wire: stated twice"),
    ] {
        assert_eq!(&*plans.judge(wires).expect_err("opening refusal"), why);
    }
    let name = "n".repeat(300);
    let extra = Theirs { name: &name, layout: [0; 32], text: b"not a schema" };
    assert!(plans.judge(&[jig, pieces, charter, transcript, app, extra]).expect("unknown wire is ignored").same());
    let refused = plans
        .judge(&[jig, pieces, charter, transcript, app, extra, extra])
        .expect_err("even unknown names may not repeat");
    assert_eq!(&*refused, format!("wire {name}: stated twice").as_bytes().get(..256).expect("long diagnostic"));
}

#[test]
fn a_missing_default_refuses_read_but_not_keep_at_opening() {
    let mut plans = Plans::new(&[smith_charter::SCHEMA], &List::uncapped(), &[]).expect("engine charter text");
    let retyped = parse(&replace(smith_charter::SCHEMA, "instructions: text 262144", "instructions: u32"));
    let refused = plans.judge(&[stated(&retyped)]).expect_err("retype is not derived");
    assert_eq!(&*refused, b"wire smith-charter Charter: no plan to the worker: retyped at Charter.instructions");
    let no_result = parse(&replace(smith_charter::SCHEMA, "    items: list 256 Item\n", ""));
    let refused = plans.judge(&[stated(&no_result)]).expect_err("Read needs an engine field's default");
    assert_eq!(&*refused, b"wire smith-charter RunResult: no plan from the worker: no default at RunResult.items");
    let no_charter = parse(&replace(smith_charter::SCHEMA, "    instructions: text 262144\n", ""));
    let mut peer = plans.judge(&[stated(&no_charter)]).expect("Keep can refuse per value");
    let schema = parse(smith_charter::SCHEMA);
    let mut original = Buffer::with_capacity(ROOM);
    draw(&schema, schema.find(b"Charter").expect("Charter root"), &mut Rng::new(5), &mut original, true);
    let mut out = Buffer::with_capacity(ROOM);
    let refused =
        peer.down(Nested::Charter, original.as_slice(), &mut out).expect_err("Charter.instructions has no default");
    assert_eq!(&*refused.kept(), b"the worker's layout cannot keep smith-charter Charter.instructions: field");
    peer.down(Nested::Carried(Carried::Items), b"opaque", &mut out).expect("an unregistered part crosses unchanged");
    assert_eq!(out.as_slice(), b"opaque");
}

#[test]
fn the_workers_table_uses_worker_tags_and_known_limit_names() {
    let worker = samples::richer(&samples::older(crate::SCHEMA));
    let mut peer = judge_worker(&parse(&worker));
    // Use bounds below the schema ceilings so the remapped Output row checks both limit names.
    let limits = v22::Limits { output_chunk_bytes: 4096, output_chunk_runs: 64, ..LIMITS };
    let table = peer.table(&limits).expect("peer table");
    let current = crate::schema(&limits).expect("current wire table").kinds;
    assert_eq!(table.len(), current.len().checked_sub(1).expect("one fewer kind"));
    assert!(kind_in(&table, UP).is_none(), "worker-only receipt stays out of terms");
    assert_eq!(peer.sends(Kind::PartBusy), None, "dropped send stays out of terms");
    assert!(kind_in(&table, Kind::OutputBusy.number()).is_none(), "the last tag moved down");
    for rule in KINDS {
        if rule.body == Kind::PartBusy {
            continue;
        }
        let mapped = if rule.body == Kind::Message {
            Kind::Assignment.number()
        } else if rule.body == Kind::Assignment {
            Kind::Message.number()
        } else if rule.kind < DOWN {
            rule.kind.checked_add(1).expect("one inserted tag")
        } else if rule.kind > Kind::PartBusy.number() {
            rule.kind.checked_sub(1).expect("one dropped tag")
        } else {
            rule.kind
        };
        let got = kind_in(&table, mapped).expect("mapped kind occurs");
        let original = kind_in(&current, rule.kind).expect("current kind");
        let delta = if rule.body == Kind::Assignment {
            LIMITS.assignment_parts.checked_add(4).expect("length plus bytes")
        } else {
            0
        };
        let expected = original.largest.checked_sub(delta).expect("removed field size");
        let expected =
            if rule.body == Kind::Fact { expected.checked_add(4).expect("one u32 appended") } else { expected };
        assert_eq!(got.largest, expected, "{:?}", rule.body);
        assert_eq!(got.direction, original.direction);
    }
    let refusal =
        peer.receive(UP, &[7], &mut Buffer::with_capacity(8)).expect_err("worker-only tag has no engine kind");
    assert_eq!(refusal.cause, Cause::Variant);
    assert_eq!(&*refusal.read(), b"jig-worker-wire FromWorker.worker_only: variant");

    let lacks_limit = replace(&worker, "worker_note: u32 = 19", "worker_note: option list 3 bytes 4");
    let mut plans = Plans::new(&TEXTS, &roots(), &[]).expect("engine texts");
    let schemas = [parse(&lacks_limit), parse(TEXTS[1]), parse(TEXTS[2]), parse(TEXTS[3]), parse(TEXTS[4])];
    let refused = plans.judge(&schemas.each_ref().map(stated)).expect_err("unknown limit at one option's value");
    assert_eq!(
        &*refused,
        b"wire jig-worker-wire: the worker's text bounds Fact by fact_worker_note_some, which the engine lacks"
    );
}

#[test]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "test fixtures differ byte-for-byte in their comments"
)]
fn per_wire_cache_is_keyed_by_text_and_evicts_the_least_recently_seen() {
    let mut roots = List::with_capacity(1);
    roots.push(Root { carried: Carried::Items, wire: "jig-test-app", declaration: "Down" }).expect("one root");
    let changed = APP.replace("engine_note", "worker_note");
    // Renamed fields alone leave the family fingerprint unchanged. Add a
    // worker default to enter the conversion path before varying comments.
    let changed = replace(&changed, "worker_note: u32 = 7", "worker_note: u8 = 8");
    let mut workers = List::with_capacity(MAX_TEXTS.checked_add(1).expect("one over capacity"));
    for index in 0..=MAX_TEXTS {
        let text: String = format!("# worker {index}\n{changed}");
        workers.push(parse(&text)).expect("one fixture per text");
    }
    let first = stated(workers.get(0).expect("first worker"));
    let second = stated(workers.get(1).expect("second worker"));
    let mut plans = Plans::new(&[APP], &roots, &[]).expect("one engine text");
    assert_ne!(first.layout, stated(&parse(APP)).layout);
    assert_eq!(first.layout, second.layout, "comments do not change the layout");
    for index in 0..MAX_TEXTS {
        plans.judge(&[stated(workers.get(index).expect("worker within capacity"))]).expect("worker fits");
        assert_eq!(plans.derivations("jig-test-app"), index.checked_add(1).expect("one derivation per new text"));
    }
    plans.judge(&[first]).expect("cache hit refreshes the oldest entry");
    assert_eq!(plans.derivations("jig-test-app"), MAX_TEXTS);
    let wrong = Theirs { layout: [0; 32], ..first };
    assert_eq!(
        &*plans.judge(&[wrong]).expect_err("cached text still needs its layout"),
        b"wire jig-test-app: the worker's text is not its layout 0000000000000000"
    );
    plans.judge(&[stated(workers.get(MAX_TEXTS).expect("one over capacity"))]).expect("new entry evicts second");
    plans.judge(&[first]).expect("refreshed entry survives");
    assert_eq!(plans.derivations("jig-test-app"), MAX_TEXTS.checked_add(1).expect("one new plan"));
    plans.judge(&[second]).expect("evicted entry is derived again");
    assert_eq!(plans.derivations("jig-test-app"), MAX_TEXTS.checked_add(2).expect("two new plans"));
}

#[test]
fn written_passes_use_the_value_layout_and_cache_both_sides_by_text() {
    const NAME: &str = "written-layout-test";
    const ENGINE: &str = "family written-layout-test 1\nrecord Value { n: text 10 }\n";
    const WORKER: &str = "family written-layout-test 1\nrecord Value { n: u32 }\n";
    let worker = parse(WORKER);
    let layout = worker.layout(worker.root(b"Value", None).expect("root"), &[]).expect("value layout").digest();
    let roots = List::from_boxed(Box::new([
        Root { carried: Carried::Items, wire: NAME, declaration: "Value" },
        Root { carried: Carried::Left, wire: NAME, declaration: "Value" },
    ]));
    let entry = crate::Written { wire: NAME, declaration: "Value", layout };
    let theirs = stated(&worker);
    assert_ne!(theirs.layout, layout);
    for entries in [List::uncapped(), List::from_boxed(Box::new([crate::Written { layout: theirs.layout, ..entry }]))] {
        let bad = Plans::with_written(&[ENGINE], &roots, &entries, &[]).expect("engine text").judge(&[theirs]);
        assert_eq!(
            &*bad.expect_err("no entry of the value layout"),
            b"wire written-layout-test Value: no plan to the worker: retyped at Value.n"
        );
    }
    let mut plans =
        Plans::with_written(&[ENGINE], &roots, &List::from_boxed(Box::new([entry])), &[]).expect("engine text");
    for _ in 0_u32..2 {
        let peer = plans.judge(&[theirs]).expect("written pass admits the worker");
        assert!(peer.gaps().is_empty());
        for (mode, carried, from, to) in
            [(Mode::Keep, Carried::Items, ENGINE, WORKER), (Mode::Read, Carried::Left, WORKER, ENGINE)]
        {
            let pass = peer.written_part(mode, Nested::Carried(carried)).expect("written pass");
            assert_eq!(pass.wire, NAME);
            assert_eq!(pass.from.text.text(), from.as_bytes());
            assert_eq!(pass.to.text.text(), to.as_bytes());
            assert_eq!(pass.from.text.root(b"Value", None), Some(pass.from.root));
            assert_eq!(pass.to.text.root(b"Value", None), Some(pass.to.root));
        }
        assert_eq!(plans.derivations(NAME), 2);
    }
    let commented = parse("family written-layout-test 1\nrecord Value { n: u32 }\n# another text\n");
    assert_eq!(stated(&commented).layout, theirs.layout);
    let peer = plans.judge(&[stated(&commented)]).expect("new text at the same layout");
    assert_eq!(plans.derivations(NAME), 4);
    let pass = peer.written_part(Mode::Read, Nested::Carried(Carried::Left)).expect("written pass");
    assert_eq!(pass.from.text.text(), commented.text());
}

#[test]
fn prepared_and_fresh_engine_texts_refuse_bad_inputs_with_the_same_words() {
    const CUT_SHORT: &str = "family jig-test-app 1\nrecord Down {";
    static SCHEMAS: std::sync::OnceLock<Box<[Schema]>> = std::sync::OnceLock::new();
    let schemas = SCHEMAS.get_or_init(|| schema::prepare(&[APP, CUT_SHORT]));
    let root = Root { carried: Carried::Items, wire: "jig-test-app", declaration: "Down" };
    let entry = crate::Written { wire: root.wire, declaration: root.declaration, layout: [3; 32] };
    for (text, roots, written, words) in [
        (CUT_SHORT, List::uncapped(), List::uncapped(), b"the engine's wire text does not parse at line 2".as_slice()),
        (
            APP,
            List::from_boxed(Box::new([Root { wire: "unspoken", ..root }])),
            List::uncapped(),
            b"wire unspoken: the engine's root names an unspoken wire",
        ),
        (
            APP,
            List::from_boxed(Box::new([Root { declaration: "Missing", ..root }])),
            List::uncapped(),
            b"wire jig-test-app Missing: no plan to the worker: no such root at Missing",
        ),
        (
            APP,
            List::from_boxed(Box::new([root])),
            List::from_boxed(Box::new([entry, entry])),
            b"wire jig-test-app: written entry stated twice for Down",
        ),
    ] {
        for prepared in [&[][..], schemas.as_ref()] {
            let error = Plans::with_written(&[text], &roots, &written, prepared).expect_err("invalid engine input");
            assert_eq!(error.as_ref(), words);
        }
    }
}

#[test]
fn written_entries_require_spoken_text_with_a_unique_declaration_and_layout() {
    let entry = crate::Written { wire: "jig-test-app", declaration: "Down", layout: [3; 32] };
    let known = parse(APP);
    let spoken = List::from_boxed(Box::new([crate::Spoken {
        name: entry.wire,
        version: 1,
        text: APP,
        layout: known.fingerprints().family().digest(),
    }]));
    for (entries, valid) in [
        (List::from_boxed(Box::new([crate::Written { wire: "unspoken", ..entry }])), false),
        (List::from_boxed(Box::new([crate::Written { declaration: "Missing", ..entry }])), false),
        (List::from_boxed(Box::new([entry, entry])), false),
        (List::from_boxed(Box::new([entry, crate::Written { layout: [4; 32], ..entry }])), true),
    ] {
        assert_eq!(crate::written_present(&spoken, &entries), valid);
        assert_eq!(Plans::with_written(&[APP], &List::uncapped(), &entries, &[]).is_ok(), valid);
    }
}

#[test]
fn a_hello_without_an_application_field_reads_it_empty() {
    let worker = parse(&replace(crate::SCHEMA, "    application: bytes 393216 = 0x\n", ""));
    let mut peer = judge_worker(&worker);
    let mut body = Buffer::with_capacity(ROOM);
    draw(
        &worker,
        worker.find(b"Hello").expect("worker hello declaration"),
        &mut Rng::new(0x2201_8002),
        &mut body,
        true,
    );

    let kind = Kind::Hello.number();
    let frame =
        crate::convert::receive(&mut peer, kind, body.as_slice(), &LIMITS).expect("hello in the worker's layout");
    assert_eq!(frame.kind(), kind);
    let mut reader = Reader::new(frame.bytes().get(8..).expect("hello body"));
    let hello = v22::Hello::decode(&LIMITS, &mut reader).expect("hello in the engine's layout");
    assert!(hello.application.is_empty());
    assert!(reader.is_empty());
}

#[test]
fn a_worker_answer_in_the_previous_layout_defaults_its_stop() {
    use skein_codec::layout::{Plan, Workspace};

    const STOP_FIELDS: &str = "    bound: option RunBound = none\n    cut: list 16 text 256 = []\n";
    const DEFAULT_BYTES: usize = 1 + 4; // Absent option discriminant and zero list count.
    let answer = v22::Answer {
        task: 1,
        attempt: 2,
        turns: 0,
        spent: 0,
        read: None,
        refused: List::with_capacity(0),
        ending: v22::Ending::Parked(v22::Parked { work: v22::Work { left: None, saved: None } }),
        bound: None,
        cut: List::with_capacity(0),
    };
    let before = parse(&replace(crate::SCHEMA, STOP_FIELDS, ""));
    let after = parse(crate::SCHEMA);
    let plan = Plan::between(
        Mode::Read,
        &before,
        before.root(b"Answer", None).unwrap(),
        &[],
        &after,
        after.root(b"Answer", None).unwrap(),
        &[],
    )
    .unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let encoded = answer.encode(&crate::CEILINGS).unwrap();
    let old = encoded.get(..encoded.len() - DEFAULT_BYTES).unwrap();
    let mut converted = Buffer::with_capacity(u32::try_from(encoded.len()).unwrap());
    plan.convert(old, &mut converted, &mut work).unwrap();
    let mut reader = Reader::new(converted.as_slice());
    assert_eq!(v22::Answer::decode(&crate::CEILINGS, &mut reader).unwrap(), answer);
    assert!(reader.is_empty());
}
