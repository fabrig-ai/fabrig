//! Registered layouts derive field defaults (jig protocol/store/layouts.md, 4 and 5).
#![expect(clippy::disallowed_methods, reason = "ordinary Rust schema contract tests")]

use skein_codec::Record;
#[test]
fn a_follow_written_with_a_producer_reads_with_no_way() {
    use crate::v25 as w;
    use skein_codec::{
        layout::{Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary as d;
    const PRODUCER: &[u8] = b"6;3.1;";
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let follow = family.current.lines().find(|line| line.starts_with("record Follow {")).unwrap();
    let tombstone = "dropped producer: option bytes 8192 = none";
    assert!(follow.contains(tombstone), "the Follow producer tombstone stays");
    let before = family.current.replace(
        follow,
        &follow.replace(tombstone, "producer: option bytes 8192").replace(" way: option text 32 = none", ""),
    );
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"setting")).unwrap();
    let new_root = new.root(b"Row", Some(b"setting")).unwrap();
    let mut follow = super::settings::follow_value();
    follow.way = None;
    let record = crate::generated::store::follow_to_record(&follow).unwrap();
    let current = record.encode(&w::CEILINGS).unwrap();
    // Write the earlier Follow in its field order, including a present producer,
    // and use the unchanged setting envelope around it.
    let old_follow = [
        record.source.encode(&w::CEILINGS).unwrap().as_ref(),
        record.target.encode(&w::CEILINGS).unwrap().as_ref(),
        record.owner.encode(&w::CEILINGS).unwrap().as_ref(),
        record.start.encode(&w::CEILINGS).unwrap().as_ref(),
        &[1],
        &u32::try_from(PRODUCER.len()).unwrap().to_be_bytes(),
        PRODUCER,
        record.verification.encode(&w::CEILINGS).unwrap().as_ref(),
    ]
    .concat();
    let keep = d::Stored::Setting(d::settings::SettingRow {
        key: d::settings::SettingKey { kind: 12, scope: 2, number: 1, slot: d::settings::SettingSlot::Change },
        edit: d::settings::Edit::Set(d::settings::SizedValue {
            size: u32::try_from(old_follow.len()).unwrap(),
            value: d::settings::Value::Follow(follow),
        }),
    });
    let bytes = crate::records::encode(&keep);
    let offset = bytes.windows(current.len()).position(|field| field == current.as_ref()).expect("inline Follow");
    let earlier = [&bytes[..offset], &old_follow, &bytes[offset + current.len()..]].concat();
    let plan = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("derive the tombstone and default");
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let mut converted = skein_lib::Buffer::with_capacity(4096);
    plan.convert(&earlier, &mut converted, &mut work).unwrap();
    let limits = &super::fixtures::LIMITS;
    let bounds = crate::bounds(limits, limits.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(converted.as_slice(), &bounds), Ok(keep));
}

#[test]
fn an_earlier_finding_reply_keeps_its_result_and_defaults_repair_and_blame_context() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary as d;
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let reply = family.current.lines().find(|line| line.starts_with("record FindingReply {")).unwrap();
    let before = family
        .current
        .replace(reply, "record FindingReply { project: u32 number: u32 area: option bytes 32 result: FindingResult }")
        .replace(", repaired: Number, blamed, escalated: Number", "");
    assert_ne!(before, family.current);
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"call")).unwrap();
    let new_root = new.root(b"Row", Some(b"call")).unwrap();
    let stored = d::Stored::Call {
        key: d::NamedCall { task: 40, attempt: 1, completion: 2, position: 3 },
        answer: d::CallPayload::Finding(Box::new(d::FindingReply {
            project: 3,
            number: 12,
            area: Some(b"tests".as_slice().into()),
            result: Ok(d::FindingDone::Routed(99)),
            more: Box::new([]),
            landing: None,
        })),
    };
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&crate::records::encode(&stored), &mut earlier, &mut work).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("reply additions default");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&super::fixtures::LIMITS, super::fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(current.as_slice(), &bounds), Ok(stored));
}

#[test]
fn a_registered_layout_defaults_an_added_list() {
    let old = skein_codec::schema::parse(b"family fixture 1\nrecord Item { taken: u32 }\n").unwrap();
    let new = skein_codec::schema::parse(b"family fixture 1\nrecord Item { taken: u32 waiting: list 16 u64 = [] }\n")
        .unwrap();
    let plan = skein_codec::layout::Plan::derive(
        &old,
        old.root(b"Item", None).unwrap(),
        &[],
        &new,
        new.root(b"Item", None).unwrap(),
        &[],
    )
    .expect("the registry derives the added field's default at open");
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    let mut out = skein_lib::Buffer::with_capacity(1024);
    plan.convert(&4_u32.to_be_bytes(), &mut out, &mut work).unwrap();
    // The retained count, followed by an empty waiting list.
    assert_eq!(out.as_slice(), &[0, 0, 0, 4, 0, 0, 0, 0]);
}

#[test]
fn an_earlier_closer_defaults_to_an_unread_report() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_closer::{Closer, ReportCheck, relay::Relay};
    use temper_engine_domain_forge_vocabulary::{CloserRow, Stored};
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before = family.current.replace(
        "report_check: ClosingReportCheck = unread goal_left: option bytes 1048576 = none goal_asked: option bytes 1048576 = none ",
        "",
    );
    assert_ne!(before, family.current);
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"closer")).unwrap();
    let new_root = new.root(b"Row", Some(b"closer")).unwrap();
    let mut row = CloserRow {
        task: 8,
        goal: 7,
        closer: Closer::new(),
        making: None,
        close_changes: Box::new([]),
        catch_up_changes: Box::new([]),
        superseded: Box::new([]),
        landing_changes: Box::new([]),
        relay: Relay::new(),
        done: false,
    };
    let expected = Stored::Closer(row.clone());
    assert_eq!(row.closer.report_check, ReportCheck::Unread);
    assert_eq!(row.closer.goal_left, None);
    assert_eq!(row.closer.goal_asked, None);
    row.closer.report_check = ReportCheck::Held;
    row.closer.goal_left = Some(b"an earlier layout cannot retain this".as_slice().into());
    row.closer.goal_asked = Some(b"Asked: earlier layouts\nThis one cannot retain the block.".as_slice().into());
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&crate::records::encode(&Stored::Closer(row)), &mut earlier, &mut work).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("closer additions default");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let limits = &super::fixtures::LIMITS;
    let bounds = crate::bounds(limits, limits.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(current.as_slice(), &bounds), Ok(expected));
}

#[test]
fn a_change_layout_without_source_or_kept_defaults_both_to_none() {
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let mut before = family.current.to_owned();
    for field in ["source: option ChangeSource = none ", "kept: option fixed 32 = none "] {
        before = before.replacen(field, "", 1);
    }
    let old = skein_codec::schema::parse(before.as_bytes()).unwrap();
    let new = skein_codec::schema::parse(family.current.as_bytes()).unwrap();
    for (root, bytes) in [
        (b"ChangeCold".as_slice(), fixed_value(family.current, "record_change_cold_smallest.bin")),
        (b"ChangeHot".as_slice(), fixed_value(family.current, "record_change_hot_smallest.bin")),
    ] {
        let plan = skein_codec::layout::Plan::derive(
            &old,
            old.root(root, None).unwrap(),
            &[],
            &new,
            new.root(root, None).unwrap(),
            &[],
        )
        .unwrap();
        let mut work = skein_codec::layout::Workspace::new();
        assert!(work.fit(&plan));
        let mut out = skein_lib::Buffer::with_capacity(1024);
        // The added option's zero byte is absent from the earlier smallest record.
        plan.convert(&bytes[1..], &mut out, &mut work).unwrap();
        if root == b"ChangeCold" {
            let row =
                crate::v25::ChangeCold::decode(&crate::v25::CEILINGS, &mut skein_lib::Reader::new(out.as_slice()))
                    .unwrap();
            assert!(row.source.is_none());
        } else {
            let row = crate::v25::ChangeHot::decode(&crate::v25::CEILINGS, &mut skein_lib::Reader::new(out.as_slice()))
                .unwrap();
            assert!(row.kept.is_none());
        }
    }
}

#[test]
fn a_change_cold_without_direct_keeps_its_pull_request_route() {
    use super::fixtures;
    use temper_engine_domain_forge_change::State;

    let current = store_layout();
    let before = current.replacen("record ChangeCold { direct: bool = false ", "record ChangeCold { ", 1);
    assert_ne!(before, current);
    let mut row = fixtures::change_row(State::Opening { requested: false });
    row.direct = true;
    let stored = fixtures::change_cold(row.clone());
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(&crate::records::encode(&stored), &bounds), Ok(stored.clone()));
    row.direct = false;
    assert_eq!(read_earlier_layout(&before, b"change_cold", &stored), fixtures::change_cold(row));
}

#[test]
fn a_change_cold_without_gate_models_defaults_them_to_none() {
    use super::fixtures;
    use temper_engine_domain_forge_change::State;

    let current = store_layout();
    let before = current.replacen("record WayGate { llm: option LlmChoice = none ", "record WayGate { ", 1);
    assert_ne!(before, current);
    let mut row = fixtures::change_row(State::Ended);
    row.way_policy = Some(Box::new(fixtures::recorded_way_policy()));
    let stored = fixtures::change_cold(row.clone());
    row.way_policy.as_mut().unwrap().gates[0].llm = None;
    assert_eq!(read_earlier_layout(&before, b"change_cold", &stored), fixtures::change_cold(row));
}

#[test]
fn a_change_cold_at_the_previous_way_layout_keeps_the_old_gate_and_path_rules() {
    use super::fixtures;
    use temper_engine_domain_forge_change::{Freshness, State};

    let current = store_layout();
    let mut before = current.to_owned();
    for (record, added) in [("record WayGate {", " blocking:"), ("record WayPathRule {", " unless_only:")] {
        let line = current.lines().find(|line| line.starts_with(record)).unwrap();
        let (fields, _) = line.split_once(added).unwrap();
        before = before.replacen(line, &[fields, " }"].concat(), 1);
    }
    let mut row = fixtures::change_row(State::Producing { requested: true });
    row.way_policy = Some(Box::new(fixtures::recorded_way_policy()));
    let stored = fixtures::change_cold(row.clone());
    let way = row.way_policy.as_mut().unwrap();
    way.gates[0].blocking = true;
    way.gates[0].freshness = Freshness::Exact;
    way.gates[0].lens = None;
    way.rules[0].unless_only = false;
    assert_eq!(read_earlier_layout(&before, b"change_cold", &stored), fixtures::change_cold(row));
}

#[test]
fn a_change_cold_keeps_its_review_limit_and_defaults_it_at_the_previous_layout() {
    use super::fixtures;
    use temper_engine_domain_forge_change::State;

    let current = store_layout();
    let before = current.replacen(" max_verdicts: option u32 = none", "", 1);
    assert_ne!(before, current);
    let mut row = fixtures::change_row(State::Ended);
    let mut way = fixtures::recorded_way_policy();
    way.rules = Box::new([]);
    let gate = &mut way.gates[0];
    gate.defaults = false;
    gate.path_only = false;
    gate.blocking = true;
    gate.max_verdicts = Some(2);
    row.way_policy = Some(Box::new(way));
    let stored = fixtures::change_cold(row.clone());
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(&crate::records::encode(&stored), &bounds).unwrap(), stored);
    row.way_policy.as_mut().unwrap().gates[0].max_verdicts = None;
    assert_eq!(read_earlier_layout(&before, b"change_cold", &stored), fixtures::change_cold(row));
}

#[test]
fn a_change_cold_at_the_layout_before_shares_defaults_all_three_way_fields_to_none() {
    use super::fixtures;
    use temper_engine_domain_forge_change::State;

    let current = store_layout();
    let share = current.lines().find(|line| line.starts_with("record ChangeShare {")).unwrap();
    let line = current.lines().find(|line| line.starts_with("record ChangeWay {")).unwrap();
    let (fields, _) = line.split_once(" way: option").unwrap();
    let before = current.replacen(&[share, "\n"].concat(), "", 1).replacen(line, &[fields, " }"].concat(), 1);
    let mut row = fixtures::change_row(State::Ended);
    row.way_policy = Some(Box::new(fixtures::recorded_way_policy()));
    let stored = fixtures::change_cold(row.clone());
    let way = row.way_policy.as_mut().unwrap();
    way.way = None;
    way.priority = None;
    way.share = None;
    assert_eq!(read_earlier_layout(&before, b"change_cold", &stored), fixtures::change_cold(row));
}

#[test]
fn change_recipe_records_default_at_the_previous_layout_and_keep_names_now() {
    use super::fixtures;
    use temper_engine_domain_forge_change::State;
    use temper_engine_domain_forge_vocabulary as d;

    let before = store_layout().replacen(" producer_recipe: option text 32 = none", "", 1).replacen(
        " child_recipes: list 2048 ChildRecipe = []",
        "",
        1,
    );
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let mut row = fixtures::change_row(State::Opening { requested: false });
    row.way_policy = Some(Box::new(fixtures::recorded_way_policy()));
    row.goal_branch_landing = Some(d::GoalBranchLanding { goal: 7, at: skein_lib::Wall::from_nanos(31) });
    let (old_cold, old_hot) = row.clone().split();
    row.way_policy.as_mut().unwrap().producer_recipe = Some(b"implement".as_slice().into());
    row.child_recipes = Box::new([
        d::ChildRecipe { task: 71, name: b"implement".as_slice().into(), doing: None },
        d::ChildRecipe { task: 96, name: b"qualify".as_slice().into(), doing: None },
    ]);
    let (cold, hot) = row.clone().split();
    let bound = temper_protocol_store_codec::v25::CEILINGS.change_hot_child_recipes;
    assert_eq!(d::CHILD_RECIPES, bound);
    let mut restored = skein_lib::Queue::with_capacity(2);
    for (kind, current, expected_old) in [
        (b"change_cold".as_slice(), d::Stored::ChangeCold(Box::new(cold)), d::Stored::ChangeCold(Box::new(old_cold))),
        (b"change_hot", d::Stored::ChangeHot(Box::new(hot)), d::Stored::ChangeHot(Box::new(old_hot))),
    ] {
        assert_eq!(read_earlier_layout(&before, kind, &current), expected_old);
        restored.push(crate::records::decode(&crate::records::encode(&current), &bounds).unwrap());
    }
    let (Some(d::Stored::ChangeCold(cold)), Some(d::Stored::ChangeHot(hot))) = (restored.pop(), restored.pop()) else {
        panic!("expected the decoded change parts in order");
    };
    assert_eq!(d::ChangeRow::join(*cold, *hot), row);
}

#[test]
fn recorded_doing_round_trips_and_defaults_at_the_previous_layout() {
    use super::fixtures;
    use temper_engine_domain_forge_change::State;
    use temper_engine_domain_forge_vocabulary as d;

    let current = store_layout();
    let mut before = current.to_owned();
    for (record, added) in [
        ("record ChangeWay {", " producer_doing:"),
        ("record WayGate {", " doing:"),
        ("record ChildRecipe {", " doing:"),
    ] {
        let line = current.lines().find(|line| line.starts_with(record)).unwrap();
        let (fields, _) = line.split_once(added).unwrap();
        before = before.replacen(line, &[fields, " }"].concat(), 1);
    }
    let mut row = fixtures::change_row(State::Ended);
    row.way_policy = Some(Box::new(fixtures::recorded_way_policy()));
    row.child_recipes = Box::new([d::ChildRecipe { task: 71, name: b"build".as_slice().into(), doing: None }]);
    let old = [fixtures::change_cold(row.clone()), fixtures::change_hot(row.clone())];
    let way = row.way_policy.as_mut().unwrap();
    way.producer_doing = Some(b"implementing".as_slice().into());
    way.gates[0].doing = Some(b"in review".as_slice().into());
    row.child_recipes[0].doing = way.producer_doing.clone();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    for ((kind, current), expected) in
        [(b"change_cold".as_slice(), fixtures::change_cold(row.clone())), (b"change_hot", fixtures::change_hot(row))]
            .into_iter()
            .zip(old)
    {
        assert_eq!(crate::records::decode(&crate::records::encode(&current), &bounds).unwrap(), current);
        assert_eq!(read_earlier_layout(&before, kind, &current), expected);
    }
}

#[test]
fn change_hot_still_fits_a_full_child_recipe_account_with_words() {
    use super::fixtures;
    use temper_engine_domain_forge_change::State;
    use temper_engine_domain_forge_vocabulary as d;
    use temper_protocol_store_codec::v25::CEILINGS;

    let mut row = fixtures::change_row(State::Ended);
    assert_eq!(d::CHILD_RECIPES, CEILINGS.change_hot_child_recipes);
    let mut children = skein_lib::List::with_capacity(d::CHILD_RECIPES);
    for task in 1..=u64::from(d::CHILD_RECIPES) {
        children.push(d::ChildRecipe { task, name: Box::new([b'n'; 32]), doing: Some(Box::new([b'w'; 14])) }).unwrap();
    }
    row.child_recipes = children.into_boxed();
    let record = fixtures::change_hot(row);
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(&crate::records::encode(&record), &bounds).unwrap(), record);
}

#[test]
fn a_change_hot_round_trips_its_raised_prefix_and_cut_count() {
    use super::fixtures;
    use temper_engine_domain_forge_change::State;
    use temper_engine_domain_forge_vocabulary as forge;

    let mut row = fixtures::change_row(State::Ended);
    row.raised = forge::RaisedLines { lines: b"a\nb".as_slice().into(), cut: 3 };
    let record = fixtures::change_hot(row);
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(&crate::records::encode(&record), &bounds).unwrap(), record);
}

#[test]
fn a_change_hot_from_before_raised_lines_defaults_to_empty() {
    use super::fixtures;
    use temper_engine_domain_forge_change::State;
    use temper_engine_domain_forge_vocabulary as forge;

    let layout = store_layout();
    let fields = " raised: text 524288 = \"\" raised_cut: u64 = 0";
    let before = layout.replace(fields, "");
    assert_ne!(before, layout);
    let mut row = fixtures::change_row(State::Ended);
    row.raised = forge::RaisedLines { lines: b"a".as_slice().into(), cut: 2 };
    let stored = fixtures::change_hot(row);
    let forge::Stored::ChangeHot(restored) = read_earlier_layout(&before, b"change_hot", &stored) else {
        panic!("expected a change hot part")
    };
    assert_eq!(restored.raised, forge::RaisedLines::default());
}

fn store_layout() -> &'static str {
    crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap().current
}

fn read_earlier_layout(
    before: &str,
    part: &[u8],
    stored: &temper_engine_domain_forge::Stored,
) -> temper_engine_domain_forge::Stored {
    use super::fixtures;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };

    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(store_layout().as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(part)).unwrap();
    let new_root = new.root(b"Row", Some(part)).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&crate::records::encode(stored), &mut earlier, &mut work).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("the new fields default");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    crate::records::decode(current.as_slice(), &bounds).unwrap()
}

#[test]
fn a_stored_rule_without_the_field_asks_a_pull_request() {
    use temper_engine_domain_forge_vocabulary::{Stored, settings as d};

    let rule = store_layout().lines().find(|line| line.starts_with("record LandingRule {")).unwrap();
    let (prior, _) = rule.split_once(" pull_request: bool").expect("the field is last in the record");
    let before = store_layout().replace(rule, &[prior, " }"].concat());
    let at = |pull_request| {
        Stored::Setting(d::SettingRow {
            key: d::SettingKey { kind: 1, scope: 0, number: 1, slot: d::SettingSlot::Change },
            edit: d::Edit::Set(d::SizedValue {
                size: 128,
                value: d::Value::Rule(d::LandingRule { up_to_date: false, pull_request, ..super::settings::rule() }),
            }),
        })
    };
    assert_eq!(read_earlier_layout(&before, b"setting", &at(false)), at(true));
}

#[test]
fn the_current_layout_has_no_whole_change_value_type() {
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let current = skein_codec::schema::parse(family.current.as_bytes()).unwrap();
    assert!(current.root(b"Row", Some(b"change")).is_none());
    assert!(!family.types.iter().any(|ty| ty.number == 12));
}

#[test]
fn an_earlier_change_defaults_measurements_and_runner_state_to_none() {
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before = super::dev_layouts::DEV;
    let old = skein_codec::schema::parse(before.as_bytes()).unwrap();
    let new = skein_codec::schema::parse(family.current.as_bytes()).unwrap();
    let plan = skein_codec::layout::Plan::derive(
        &old,
        old.root(b"ChangeHot", None).unwrap(),
        &[],
        &new,
        new.root(b"ChangeHot", None).unwrap(),
        &[],
    )
    .expect("measured tips and runner state have defaults in the registered layout");
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let earlier = fixed_value(before, "record_change_hot_smallest.bin");
    plan.convert(&earlier, &mut out, &mut work).unwrap();
    let row =
        crate::v25::ChangeHot::decode(&crate::v25::CEILINGS, &mut skein_lib::Reader::new(out.as_slice())).unwrap();
    assert!(row.close_at.is_none());
    assert!(row.runner_ci.is_none());
}

const CLOSE_BRANCH: [u8; 32] = [3; 32];
const CLOSE_LANDING: [u8; 32] = [4; 32];

fn earlier_close_at(earlier_layout: &str, earlier: &[u8]) -> crate::v25::CloseAt {
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let close_at = family.current.lines().find(|line| line.starts_with("record CloseAt {")).unwrap();
    let before = family.current.replacen(close_at, earlier_layout, 1);
    let old = skein_codec::schema::parse(before.as_bytes()).unwrap();
    let new = skein_codec::schema::parse(family.current.as_bytes()).unwrap();
    let plan = skein_codec::layout::Plan::derive(
        &old,
        old.root(b"CloseAt", None).unwrap(),
        &[],
        &new,
        new.root(b"CloseAt", None).unwrap(),
        &[],
    )
    .expect("close attempt metadata defaults on the registered layout");
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    let mut out = skein_lib::Buffer::with_capacity(1024);
    plan.convert(earlier, &mut out, &mut work).unwrap();
    crate::v25::CloseAt::decode(&crate::v25::CEILINGS, &mut skein_lib::Reader::new(out.as_slice())).unwrap()
}

#[test]
fn earlier_close_tips_default_to_not_asked_or_refused() {
    let earlier = [CLOSE_BRANCH, CLOSE_LANDING].concat();
    let at = earlier_close_at("record CloseAt { branch: fixed 32 landing: fixed 32 }", &earlier);
    assert_eq!(
        at,
        crate::v25::CloseAt {
            branch: CLOSE_BRANCH,
            landing: CLOSE_LANDING,
            asked: false,
            refused: None,
            outdated: None,
        }
    );
}

#[test]
fn earlier_close_attempts_default_to_not_outdated() {
    const COUNTS: [u8; 32] = [5; 32];
    // Asked, a refusal present, and its counts present.
    let earlier = [CLOSE_BRANCH.as_slice(), CLOSE_LANDING.as_slice(), &[1, 1, 1], COUNTS.as_slice()].concat();
    let at = earlier_close_at(
        "record CloseAt { branch: fixed 32 landing: fixed 32 asked: bool = false refused: option CloseRefused = none }",
        &earlier,
    );
    assert_eq!(
        at,
        crate::v25::CloseAt {
            branch: CLOSE_BRANCH,
            landing: CLOSE_LANDING,
            asked: true,
            refused: Some(crate::v25::CloseRefused { counts: Some(COUNTS) }),
            outdated: None,
        }
    );
}

#[test]
fn only_the_current_change_layout_keeps_exact_head_checks() {
    use super::fixtures;
    use temper_engine_domain_forge_vocabulary::{FinishCheck, HeadChecks};
    let before = store_layout().replacen(" checks: option HeadChecks = none", "", 1);
    let mut row = fixtures::refused_close_row();
    row.checks = Some(HeadChecks { head: CLOSE_BRANCH, finish: FinishCheck::Passed, base: Some(CLOSE_LANDING) });
    let stored = fixtures::change_hot(row);
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(&crate::records::encode(&stored), &bounds), Ok(stored.clone()));
    let expected = fixtures::change_hot(fixtures::refused_close_row());
    assert_eq!(read_earlier_layout(&before, b"change_hot", &stored), expected);
}

#[test]
fn an_earlier_close_refusal_has_no_retained_names() {
    use super::fixtures;
    use temper_engine_domain_forge_vocabulary::CloseFailures;
    let before = store_layout().replacen(" close_failures: option CloseFailures = none", "", 1);
    let mut row = fixtures::refused_close_row();
    row.close_failures = Some(CloseFailures { names: Box::new([b"check::failed".as_slice().into()]), more: 0 });
    let stored = fixtures::change_hot(row);
    let expected = fixtures::change_hot(fixtures::refused_close_row());
    assert_eq!(read_earlier_layout(&before, b"change_hot", &stored), expected);
}

#[test]
fn an_earlier_close_refusal_has_no_projection_fence() {
    use super::fixtures;
    use temper_engine_domain_forge_vocabulary::CloseRefresh;
    let before = store_layout().replacen(" close_refresh: option CloseRefresh = none", "", 1);
    let mut row = fixtures::refused_close_row();
    row.close_refresh = Some(CloseRefresh::Preparing { since: skein_lib::Wall::EPOCH });
    let stored = fixtures::change_hot(row);
    let expected = fixtures::change_hot(fixtures::refused_close_row());
    assert_eq!(read_earlier_layout(&before, b"change_hot", &stored), expected);
}

#[test]
fn a_change_layout_without_regate_defaults_it_to_none() {
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before = family.current.replacen("regate: option Regate = none ", "", 1);
    let old = skein_codec::schema::parse(before.as_bytes()).unwrap();
    let new = skein_codec::schema::parse(family.current.as_bytes()).unwrap();
    let plan = skein_codec::layout::Plan::derive(
        &old,
        old.root(b"ChangeHot", None).unwrap(),
        &[],
        &new,
        new.root(b"ChangeHot", None).unwrap(),
        &[],
    )
    .expect("an added regate has a default for stored change rows");
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    let mut out = skein_lib::Buffer::with_capacity(1024);
    let current = fixed_value(family.current, "record_change_hot_smallest.bin");
    // The earlier row lacks the first option's absent byte.
    plan.convert(&current[1..], &mut out, &mut work).unwrap();
    let row =
        crate::v25::ChangeHot::decode(&crate::v25::CEILINGS, &mut skein_lib::Reader::new(out.as_slice())).unwrap();
    assert!(row.regate.is_none());
}

#[test]
fn an_older_regate_has_not_taken_its_measurement() {
    use skein_codec::layout::{Mode, Plan, Workspace};
    use temper_engine_domain_forge_vocabulary::{Check, ReceiptKey, Regate};
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before =
        family.current.replacen(" taken: option u64 = none }\nrecord CloseRefused", " }\nrecord CloseRefused", 1);
    assert_ne!(before, family.current);
    let old = skein_codec::schema::parse(before.as_bytes()).unwrap();
    let new = skein_codec::schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"change_hot")).unwrap();
    let new_root = new.root(b"Row", Some(b"change_hot")).unwrap();
    let mut row = super::fixtures::change_row(temper_engine_domain_forge_change::State::Ended);
    row.regate = Some(Regate {
        receipt: ReceiptKey {
            project: 1,
            repository: row.repository,
            check: Check::Gate(b"gate".as_slice().into()),
            key: [5; 32],
        },
        run: 41,
        taken: None,
    });
    let stored = super::fixtures::change_hot(row);
    let mut work = Workspace::new();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    assert!(work.fit(&write_old));
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&crate::records::encode(&stored), &mut earlier, &mut work).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).unwrap();
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&super::fixtures::LIMITS, super::fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(current.as_slice(), &bounds), Ok(stored));
}

#[test]
fn a_repository_layout_without_landing_defaults_it_to_its_default_branch() {
    use super::fixtures;
    use crate::records;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary::{Protection, Stored};

    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before = family.current.replacen(" landing: bytes 4096 = 0x", "", 1);
    assert_ne!(before, family.current, "the old layout omits landing");
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"repository")).unwrap();
    let new_root = new.root(b"Row", Some(b"repository")).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let stored = fixtures::adopted(Protection::Absent);
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&records::encode(&stored), &mut earlier, &mut work).unwrap();

    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[])
        .expect("an added landing has a default for stored repositories");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let decoded = records::decode(current.as_slice(), &bounds).unwrap();
    let Stored::Repository(row) = &decoded else { panic!("repository") };
    assert_eq!(row.settings.default_branch.as_ref(), b"main");
    assert_eq!(row.landing.as_ref(), b"main");
    assert_eq!(decoded, stored);
}

#[test]
fn an_application_adopted_layout_without_landing_defaults_it_to_empty() {
    use super::{fixtures, jobs};
    use crate::records;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary::{ApplicationOutcome, Stored};

    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before = family.current.replacen(
        "protection: RepositoryProtection landing: bytes 4096 = 0x }",
        "protection: RepositoryProtection }",
        1,
    );
    assert_ne!(before, family.current, "the old outcome layout omits landing");
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"application")).unwrap();
    let new_root = new.root(b"Row", Some(b"application")).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let mut stored = jobs::application(fixtures::REPO);
    let Stored::Application { outcome: ApplicationOutcome::Adopted(outcome), .. } = &mut stored else {
        panic!("adopted application")
    };
    outcome.landing = b"staging".as_slice().into();
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&records::encode(&stored), &mut earlier, &mut work).unwrap();

    let read_old =
        Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("an added outcome landing has an empty default");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let decoded = records::decode(current.as_slice(), &bounds).unwrap();
    let Stored::Application { outcome: ApplicationOutcome::Adopted(outcome), .. } = &mut stored else {
        panic!("adopted application")
    };
    outcome.landing = Box::new([]);
    assert_eq!(decoded, stored, "an old outcome keeps its facts but names no landing");
}

#[test]
fn earlier_landing_members_and_change_rows_default_goal_facts() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary as d;
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let mut before = family.current.to_owned();
    let facts = "person: option u64 = none goal_title: option bytes 256 = none draft: option bytes 256 = none ";
    assert_eq!(before.matches(facts).count(), 2, "both logged members and cold changes carry goal facts");
    before = before.replace(facts, "");
    assert_ne!(before, family.current);
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let person = Some(7);
    let goal_title = Some(Box::from(b"R2 Reds blamed".as_slice()));
    let draft = Some(Box::from(b"temper/docs/design/draft/after-landing-repairs.md".as_slice()));
    let (mut cold, _) = super::fixtures::change_row(temper_engine_domain_forge_change::State::Ended).split();
    cold.goal = Some(42);
    cold.milestone = Some(40);
    cold.person = person;
    cold.goal_title = goal_title.clone();
    cold.draft = draft.clone();
    let log = d::LandingLog {
        attempts: Box::new([]),
        recent_main: None,
        repository: cold.repository,
        landings: Box::new([d::LoggedLanding {
            checks: None,
            commit: [7; 32],
            branch: b"main".as_slice().into(),
            at: skein_lib::Wall::from_nanos(123),
            tiers: Box::new([]),
            changes: Box::new([d::LoggedChange {
                work: None,
                fixes: Box::new([]),
                task: cold.task,
                pull: Some(2),
                title: b"member".as_slice().into(),
                signed: Box::new([]),
                goal: cold.goal,
                milestone: cold.milestone,
                person,
                goal_title,
                draft,
            }]),
        }]),
    };
    let mut old_cold = cold.clone();
    old_cold.person = None;
    old_cold.goal_title = None;
    old_cold.draft = None;
    let mut old_log = log.clone();
    let member = &mut old_log.landings[0].changes[0];
    member.person = None;
    member.goal_title = None;
    member.draft = None;
    for (variant, stored, expected) in [
        (b"landing_log".as_slice(), d::Stored::LandingLog(log), d::Stored::LandingLog(old_log)),
        (b"change_cold".as_slice(), d::Stored::ChangeCold(Box::new(cold)), d::Stored::ChangeCold(Box::new(old_cold))),
    ] {
        let old_root = old.root(b"Row", Some(variant)).unwrap();
        let new_root = new.root(b"Row", Some(variant)).unwrap();
        let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
        let mut work = Workspace::new();
        assert!(work.fit(&write_old));
        let mut earlier = skein_lib::Buffer::with_capacity(4096);
        write_old.convert(&crate::records::encode(&stored), &mut earlier, &mut work).unwrap();
        let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("goal facts default to none");
        assert!(work.fit(&read_old));
        let mut current = skein_lib::Buffer::with_capacity(4096);
        read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
        let bounds = crate::bounds(&super::fixtures::LIMITS, super::fixtures::LIMITS.client.op_bytes).unwrap();
        let decoded = crate::records::decode(current.as_slice(), &bounds).unwrap();
        assert_eq!(decoded, expected, "{variant:?} preserves all other facts");
    }
}

#[test]
fn an_earlier_finding_defaults_blame_clearing_and_many() {
    use super::fixtures;
    use crate::records;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary::Stored;

    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let mut before = family.current.to_owned();
    for field in [" blame: option FindingBlame = none", " cleared: option FindingCleared = none", " many: bool = false"]
    {
        assert!(before.contains(field));
        before = before.replacen(field, "", 1);
    }
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"finding")).unwrap();
    let new_root = new.root(b"Row", Some(b"finding")).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let mut row = fixtures::finding();
    let mut earlier = skein_lib::Buffer::with_capacity(1_048_576);
    write_old.convert(&records::encode(&Stored::Finding(row.clone())), &mut earlier, &mut work).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("finding additions have defaults");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(1_048_576);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let decoded = records::decode(current.as_slice(), &bounds).unwrap();
    row.blame = None;
    row.cleared = None;
    assert!(!row.signature.as_ref().unwrap().many);
    assert_eq!(decoded, Stored::Finding(row), "an old finding keeps its signature, without blame or clearing");
}

#[test]
fn earlier_work_rows_default_the_checks_revision_to_none() {
    use super::{fixtures, records as samples};
    let family = crate::OWNER_SET.families.first().expect("store family");
    let field = " checks: option ChecksRevision = none";
    assert_eq!(family.current.matches(field).count(), 3);
    let before = family.current.replace(field, "");
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).expect("fixture bounds");
    let stamp = Some(fixtures::CHECKS);
    assert_previous_work_rows(
        &before,
        family.current,
        &bounds,
        [
            (b"landing".as_slice(), samples::landing_follow(stamp), samples::landing_follow(None)),
            (b"tier".as_slice(), fixtures::tier_with_checks(stamp), fixtures::tier_with_checks(None)),
            (b"landing_log".as_slice(), samples::logged_landing(stamp), samples::logged_landing(None)),
        ],
    );
}

#[test]
fn an_earlier_landing_defaults_formed_gates_to_none() {
    use super::records as samples;
    use temper_engine_domain_forge_vocabulary::Stored;
    let family = crate::OWNER_SET.families.first().expect("store family");
    let field = " formed: option LandingFormed = none";
    assert_eq!(family.current.matches(field).count(), 1);
    let before = family.current.replacen(field, "", 1);
    let stored = samples::formed_landing();
    let Stored::Landing(mut earlier) = stored.clone() else { panic!("landing fixture") };
    earlier.formed = None;
    assert_previous_work_rows(
        &before,
        family.current,
        &samples::formed_bounds(),
        [(b"landing".as_slice(), stored, Stored::Landing(earlier))],
    );
}

fn assert_previous_work_rows(
    before: &str,
    after: &str,
    bounds: &crate::Bounds,
    cases: impl IntoIterator<
        Item = (
            &'static [u8],
            temper_engine_domain_forge_vocabulary::Stored,
            temper_engine_domain_forge_vocabulary::Stored,
        ),
    >,
) {
    use crate::records;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    let old = schema::parse(before.as_bytes()).expect("previous schema");
    let new = schema::parse(after.as_bytes()).expect("current schema");
    for (kind, stamped, unstamped) in cases {
        let old_root = old.root(b"Row", Some(kind)).expect("previous root");
        let new_root = new.root(b"Row", Some(kind)).expect("current root");
        let write_old =
            Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).expect("drop absent fields");
        let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("new fields have defaults");
        let bytes = records::encode(&stamped);
        let capacity = u32::try_from(bytes.len()).expect("fixture bytes fit a buffer");
        let mut earlier = skein_lib::Buffer::with_capacity(capacity);
        let mut current = skein_lib::Buffer::with_capacity(capacity);
        let mut work = Workspace::new();
        assert!(work.fit(&write_old));
        write_old.convert(&bytes, &mut earlier, &mut work).expect("previous bytes");
        assert!(work.fit(&read_old));
        read_old.convert(earlier.as_slice(), &mut current, &mut work).expect("read current bytes");
        assert_eq!(records::decode(current.as_slice(), bounds), Ok(unstamped));
    }
}

#[test]
fn an_earlier_tier_defaults_its_last_judged_run_number_to_none() {
    use super::fixtures;
    use crate::records;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary::Stored;
    let family = crate::OWNER_SET.families.first().expect("store family");
    let before = family.current.replace(" last_run: option u64 = none", "");
    assert_ne!(before, family.current);
    let old = schema::parse(before.as_bytes()).expect("earlier tier schema");
    let new = schema::parse(family.current.as_bytes()).expect("current tier schema");
    let old_root = old.root(b"Row", Some(b"tier")).expect("earlier tier root");
    let new_root = new.root(b"Row", Some(b"tier")).expect("current tier root");
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).expect("drop run number");
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let mut row = fixtures::tier_row();
    row.record.last_run = Some(7);
    let mut earlier = skein_lib::Buffer::with_capacity(1_048_576);
    write_old.convert(&records::encode(&Stored::Tier(row.clone())), &mut earlier, &mut work).expect("earlier bytes");
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("run number defaults");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(1_048_576);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).expect("default run number");
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).expect("store bounds");
    row.record.last_run = None;
    assert!(records::decode(current.as_slice(), &bounds) == Ok(Stored::Tier(row)), "earlier tiers have no run number");
}

#[test]
fn an_earlier_finding_defaults_repair_and_blame_move() {
    use super::fixtures;
    use crate::records;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary::{BlameStrength, Stored};

    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").expect("store family");
    let mut before = family.current.to_owned();
    for field in [" repair: option FindingRepair = none", " moved: option BlameMove = none"] {
        assert!(before.contains(field));
        before = before.replacen(field, "", 1);
    }
    before = before.replace(
        "enum BlameStrength { owned, suspected, none, moved }",
        "enum BlameStrength { owned, suspected, none }",
    );
    let old = schema::parse(before.as_bytes()).expect("earlier finding schema");
    let new = schema::parse(family.current.as_bytes()).expect("current schema");
    let old_root = old.root(b"Row", Some(b"finding")).expect("earlier finding root");
    let new_root = new.root(b"Row", Some(b"finding")).expect("current finding root");
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).expect("drop additions");
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let mut row = fixtures::finding();
    row.blame.as_mut().expect("blame").strength = BlameStrength::Owned;
    let mut earlier = skein_lib::Buffer::with_capacity(1_048_576);
    write_old.convert(&records::encode(&Stored::Finding(row.clone())), &mut earlier, &mut work).expect("earlier bytes");
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("repair and move default to none");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(1_048_576);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).expect("default additions");
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).expect("store bounds");
    row.repair = None;
    row.blame.as_mut().expect("blame").moved = None;
    assert!(
        records::decode(current.as_slice(), &bounds) == Ok(Stored::Finding(row)),
        "an earlier finding reads with no repair or move"
    );
}

fn fixed_value(text: &'static str, name: &str) -> Box<[u8]> {
    skein_codegen::values(text)
        .fixed
        .clone()
        .into_iter()
        .find(|value| value.name == name)
        .expect("named fixed-rule Change row")
        .bytes
        .into_boxed_slice()
}

#[test]
fn an_earlier_landing_red_defaults_test_ids_and_many_names() {
    use super::fixtures;
    use crate::records;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary as d;
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before = family.current.replace(" tests: list 64 FailingTest = [] many: option LoggedMany", "");
    assert_ne!(before, family.current);
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"landing_log")).unwrap();
    let new_root = new.root(b"Row", Some(b"landing_log")).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let stored = d::Stored::LandingLog(d::LandingLog {
        attempts: Box::new([]),
        recent_main: None,
        repository: skein_forge::api::Repository { forge: 1, repository: 2 },
        landings: Box::new([d::LoggedLanding {
            checks: None,
            commit: [7; 32],
            branch: b"main".as_slice().into(),
            at: skein_lib::Wall::EPOCH,
            changes: Box::new([]),
            tiers: Box::new([
                d::LoggedTier {
                    tier: b"main".as_slice().into(),
                    verdict: d::LoggedVerdict::Red {
                        run: 7,
                        whole: None,
                        failing: Some(2),
                        tests: Box::new([b"suite::a".as_slice().into()]),
                        many: None,
                    },
                },
                d::LoggedTier {
                    tier: b"fuzzy".as_slice().into(),
                    verdict: d::LoggedVerdict::Red {
                        run: 9,
                        whole: None,
                        failing: None,
                        tests: Box::new([]),
                        many: Some(temper_engine_domain_forge_tiers::ManyTests {
                            tests: Box::new([b"suite::t00".as_slice().into()]),
                            more: 21,
                            cut: true,
                        }),
                    },
                },
                d::LoggedTier {
                    tier: b"removed".as_slice().into(),
                    verdict: d::LoggedVerdict::Cleared { run: 6, whole: None },
                },
            ]),
        }]),
    });
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&records::encode(&stored), &mut earlier, &mut work).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("red ids and names have defaults");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let d::Stored::LandingLog(row) = records::decode(current.as_slice(), &bounds).unwrap() else {
        panic!("landing log")
    };
    assert_eq!(
        row.landings[0].tiers.as_ref(),
        &[
            d::LoggedTier {
                tier: b"main".as_slice().into(),
                verdict: d::LoggedVerdict::Red {
                    run: 7,
                    whole: None,
                    failing: Some(2),
                    tests: Box::new([]),
                    many: None
                }
            },
            d::LoggedTier {
                tier: b"fuzzy".as_slice().into(),
                verdict: d::LoggedVerdict::Red { run: 9, whole: None, failing: None, tests: Box::new([]), many: None }
            },
            d::LoggedTier {
                tier: b"removed".as_slice().into(),
                verdict: d::LoggedVerdict::Cleared { run: 6, whole: None }
            },
        ]
    );
}

#[test]
fn an_earlier_landing_log_defaults_member_goals_tier_entries_and_recent_main() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary as d;
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let mut before = family.current.to_owned();
    for field in [
        " goal: option u64 = none",
        " milestone: option u64 = none",
        " tiers: list 32 LoggedTier = []",
        " recent_main: option RecentMain = none",
    ] {
        before = before.replacen(field, "", 1);
    }
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"landing_log")).unwrap();
    let new_root = new.root(b"Row", Some(b"landing_log")).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let stored = d::Stored::LandingLog(d::LandingLog {
        attempts: Box::new([]),
        recent_main: Some(d::RecentMain {
            branch: b"main".as_slice().into(),
            changes: Box::new([d::RecentLanding {
                work: None,
                at: skein_lib::Wall::from_nanos(124),
                commit: [7; 32],
                task: 51,
                title: b"member".as_slice().into(),
                signed: Box::new([]),
            }]),
        }),
        repository: skein_forge::api::Repository { forge: 1, repository: 2 },
        landings: Box::new([d::LoggedLanding {
            checks: None,
            commit: [7; 32],
            branch: b"main".as_slice().into(),
            at: skein_lib::Wall::from_nanos(123),
            changes: Box::new([d::LoggedChange {
                work: None,
                fixes: Box::new([]),
                signed: Box::new([]),
                task: 51,
                pull: Some(2),
                title: b"member".as_slice().into(),
                goal: Some(42),
                milestone: Some(40),
                person: None,
                goal_title: None,
                draft: None,
            }]),
            tiers: Box::new([d::LoggedTier { tier: b"slow".as_slice().into(), verdict: d::LoggedVerdict::Verifying }]),
        }]),
    });
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&crate::records::encode(&stored), &mut earlier, &mut work).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("added landing fields have defaults");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&super::fixtures::LIMITS, super::fixtures::LIMITS.client.op_bytes).unwrap();
    let decoded = crate::records::decode(current.as_slice(), &bounds).unwrap();
    let d::Stored::LandingLog(row) = decoded else { panic!("landing log") };
    assert!(row.recent_main.is_none());
    assert_eq!(row.landings.len(), 1);
    assert_eq!(row.landings[0].commit, [7; 32]);
    assert!(row.landings[0].tiers.is_empty());
    for member in &row.landings[0].changes {
        assert_eq!(member.task, 51);
        assert_eq!(member.pull, Some(2));
        assert_eq!(member.title.as_ref(), b"member");
        assert_eq!((member.goal, member.milestone), (None, None));
    }
}

#[test]
fn work_landing_defaults_on_old_store_layouts() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary as d;
    let source = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap().current;
    let field = " work: option WorkLanding = none";
    assert_eq!(source.matches(field).count(), 3);
    let previous = source.replace(field, "");
    let old = schema::parse(previous.as_bytes()).unwrap();
    let new = schema::parse(source.as_bytes()).unwrap();
    let bounds = crate::bounds(&super::fixtures::LIMITS, super::fixtures::LIMITS.client.op_bytes).unwrap();
    let work = Some(d::WorkLanding {
        piece: d::ChangeFrom { task: 30, title: b"A piece".as_slice().into() },
        inside: Some(d::ChangeFrom { task: 20, title: b"An enclosing piece".as_slice().into() }),
    });
    let (mut cold, _) =
        super::fixtures::change_row(temper_engine_domain_forge_change::State::Opening { requested: false }).split();
    let old_cold = d::Stored::ChangeCold(Box::new(cold.clone()));
    cold.work.clone_from(&work);
    let mut stored = super::records::logged_landing(None);
    let d::Stored::LandingLog(log) = &mut stored else { panic!("landing log") };
    log.recent_main = Some(d::RecentMain {
        branch: b"main".as_slice().into(),
        changes: Box::new([d::RecentLanding {
            work: None,
            at: skein_lib::Wall::from_nanos(124),
            commit: [7; 32],
            task: 51,
            title: b"Main pull".as_slice().into(),
            signed: Box::new([]),
        }]),
    });
    let old_log = stored.clone();
    let d::Stored::LandingLog(log) = &mut stored else { panic!("landing log") };
    log.landings[0].changes[0].work.clone_from(&work);
    log.recent_main.as_mut().unwrap().changes[0].work = work;
    for (tag, stored, expected) in [
        (b"change_cold".as_slice(), d::Stored::ChangeCold(Box::new(cold)), old_cold),
        (b"landing_log".as_slice(), stored, old_log),
    ] {
        let old_root = old.root(b"Row", Some(tag)).unwrap();
        let new_root = new.root(b"Row", Some(tag)).unwrap();
        let downgrade = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
        let upgrade = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("work defaults to none");
        let encoded = crate::records::encode(&stored);
        assert_eq!(crate::records::decode(&encoded, &bounds), Ok(stored));
        let room = u32::try_from(encoded.len()).unwrap();
        let mut earlier = skein_lib::Buffer::with_capacity(room);
        let mut restored = skein_lib::Buffer::with_capacity(room);
        let mut workspace = Workspace::new();
        assert!(workspace.fit(&downgrade));
        downgrade.convert(&encoded, &mut earlier, &mut workspace).unwrap();
        assert!(workspace.fit(&upgrade));
        upgrade.convert(earlier.as_slice(), &mut restored, &mut workspace).unwrap();
        assert_eq!(crate::records::decode(restored.as_slice(), &bounds), Ok(expected));
    }
}

#[test]
fn an_earlier_landing_member_defaults_fixes() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary as d;
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before = family.current.replacen(" fixes: list 8 u32 = []", "", 1);
    assert_ne!(before, family.current);
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"landing_log")).unwrap();
    let new_root = new.root(b"Row", Some(b"landing_log")).unwrap();
    let mut stored = d::Stored::LandingLog(d::LandingLog {
        attempts: Box::new([]),
        recent_main: None,
        repository: skein_forge::api::Repository { forge: 1, repository: 2 },
        landings: Box::new([d::LoggedLanding {
            checks: None,
            commit: [7; 32],
            branch: b"main".as_slice().into(),
            at: skein_lib::Wall::from_nanos(123),
            tiers: Box::new([]),
            changes: Box::new([d::LoggedChange {
                work: None,
                fixes: Box::new([7, 12]),
                signed: Box::new([]),
                task: 51,
                pull: Some(101),
                title: b"member".as_slice().into(),
                goal: Some(42),
                milestone: Some(40),
                person: Some(7),
                goal_title: Some(b"Goal".as_slice().into()),
                draft: None,
            }]),
        }]),
    });
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&crate::records::encode(&stored), &mut earlier, &mut work).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("fixes default to empty");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&super::fixtures::LIMITS, super::fixtures::LIMITS.client.op_bytes).unwrap();
    let decoded = crate::records::decode(current.as_slice(), &bounds).unwrap();
    let d::Stored::LandingLog(log) = &mut stored else { panic!("landing log") };
    log.landings[0].changes[0].fixes = Box::new([]);
    assert_eq!(decoded, stored, "the previous member layout retains all other facts but names no fixes");
}

#[test]
fn an_earlier_tier_defaults_waiting_and_unkept() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary::Stored;
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before = family.current.replace(" waiting: list 8 VerdictFiling = [] unkept: u32 = 0", "");
    assert_ne!(before, family.current);
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"tier")).unwrap();
    let new_root = new.root(b"Row", Some(b"tier")).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let mut row = super::fixtures::tier_row();
    row.unkept = 12;
    let mut earlier = skein_lib::Buffer::with_capacity(1_048_576);
    write_old.convert(&crate::records::encode(&Stored::Tier(row.clone())), &mut earlier, &mut work).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("tier additions have defaults");
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(1_048_576);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&super::fixtures::LIMITS, super::fixtures::LIMITS.client.op_bytes).unwrap();
    row.unkept = 0;
    let decoded = crate::records::decode(current.as_slice(), &bounds).unwrap();
    let Stored::Tier(tier) = &decoded else { panic!("tier layout") };
    assert_eq!(tier.waiting.len(), 0);
    assert_eq!(tier.unkept, 0);
    assert_eq!(decoded, Stored::Tier(row));
}

#[test]
fn a_held_answer_in_an_earlier_layout_defaults_to_no_question_or_blocker() {
    use super::fixtures;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_change::{Blocked, Open, Route, Stands, State};
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let fields = " question: u64 = 0 dependency: option u64 = none since: option u64 = none";
    let before = family.current.replacen(fields, "", 1);
    assert_ne!(before, family.current);
    let old = schema::parse(before.as_bytes()).unwrap();
    let current = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"change_hot")).unwrap();
    let current_root = current.root(b"Row", Some(b"change_hot")).unwrap();
    let mut row = fixtures::change_row(State::Producing { requested: true });
    row.questions.route = Route::Up;
    row.questions.open = Box::new([Open {
        asker: 9,
        number: 21,
        line: b"Which path?".as_slice().into(),
        words: b"Which path?".as_slice().into(),
        person: None,
        stands: Stands::Held {
            answer: b"Use the path.".as_slice().into(),
            question: 50,
            blocked: Some(Blocked { dependency: Some(7), since: skein_lib::Wall::from_nanos(9) }),
        },
    }]);
    let downgrade = Plan::between(Mode::Read, &current, current_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&downgrade));
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    downgrade.convert(&crate::records::encode(&fixtures::change_hot(row.clone())), &mut earlier, &mut work).unwrap();
    let upgrade = Plan::derive(&old, old_root, &[], &current, current_root, &[]).expect("held fields default");
    assert!(work.fit(&upgrade));
    let mut now = skein_lib::Buffer::with_capacity(4096);
    upgrade.convert(earlier.as_slice(), &mut now, &mut work).unwrap();
    row.questions.open[0].stands =
        Stands::Held { answer: b"Use the path.".as_slice().into(), question: 0, blocked: None };
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(now.as_slice(), &bounds), Ok(fixtures::change_hot(row)));
}

fn previous_branches_layout(current: &str) -> Box<str> {
    // Keep the Row variants that precede branch writes without depending on the tail.
    let value = current.lines().find(|line| line.starts_with("enum Value {")).expect("Row value variants");
    let (before, _) = value.split_once(", writes: Writes, ").expect("first branch-write variant");
    let added = value.strip_prefix(before).expect("Row variant prefix");
    assert_eq!(current.matches(added).count(), 1);
    current.replace(added, " }").into_boxed_str()
}

#[test]
fn a_previous_branch_head_layout_does_not_invent_a_write_record() {
    use skein_codec::{layout::Plan, schema};
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before = previous_branches_layout(family.current);
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    assert!(old.root(b"Row", Some(b"writes")).is_none());
    let writes = family.types.iter().find(|ty| ty.number == u16::from(crate::keys::WRITES)).unwrap();
    assert_eq!(writes.variant, Some("writes"));
    let old_root = old.root(b"Row", Some(b"branch_head")).unwrap();
    let new_root = new.root(b"Row", Some(b"branch_head")).unwrap();
    Plan::derive(&old, old_root, &[], &new, new_root, &[]).unwrap();
}

#[test]
fn a_previous_hold_keeps_its_waiting_head_and_rereading_writer() {
    use super::{dev_layouts::Dev, fixtures};
    use temper_engine_domain_forge_vocabulary as d;

    const GOAL: u64 = 7;
    const ATTEMPT: u64 = 2;
    const EXPECTED: [u8; 32] = [3; 32];
    const WAITING: [u8; 32] = [4; 32];
    let row = d::Stored::Hold(d::Hold {
        name: d::Name {
            forge: fixtures::REPO.forge,
            repository: fixtures::REPO.repository,
            what: d::What::Branch(Box::new([b"temper".as_slice().into(), b"g7".as_slice().into()])),
        },
        task: GOAL,
        writer: None,
        beside: Some(d::HeadBeside { head: EXPECTED, waiting: Some(WAITING) }),
        caught_up: None,
        start_head: None,
        dot_goal: d::DotGoal::Unrecorded,
        design_writers: Box::new([d::DesignWriter { task: GOAL, attempt: ATTEMPT, rereading: true }]),
        drift: None,
    });
    let mut previous = Dev::with_layout(&previous_branches_layout(fixtures::layouts::BINARY));
    let stored = previous.row(&row, "hold");
    assert_eq!(previous.read(&stored, "hold"), row);
}

#[test]
fn a_decided_row_written_with_away_reads_as_set() {
    use super::{dev_layouts::Dev, fixtures};
    use skein_lib::{Name, Wall};
    use temper_engine_domain_forge_vocabulary as d;
    use temper_protocol_reaches::{Class, Dial, Kind, Reach, Reason};

    const WORDS: &[u8] = b"choices that keep the wire format";
    let binary = fixtures::layouts::BINARY;
    let reach = binary.lines().find(|line| line.starts_with("record Reach {")).expect("the Reach record");
    let before = binary.replace(
        reach,
        "record Reach { kind: ReachKind class: ReachClass reason: ReachReason under: u8 sets: u8 matched: u8 away: bool words: bytes 120 = 0x }",
    );
    let row = d::Stored::Decided(d::Decided {
        project: 1,
        number: 2,
        party: 7,
        task: 3,
        at: Wall::from_nanos(123),
        question: b"Which implementation?".as_slice().into(),
        options: Box::new([b"Small".as_slice().into(), b"Broad".as_slice().into()]),
        took: Some(0),
        why: b"The smaller choice fits".as_slice().into(),
        overturned: false,
        reach: Reach {
            kind: Kind::Implementation,
            class: Class::Ask,
            reason: Reason::Kind,
            under: 1,
            sets: 0,
            matched: 0,
            dial: Dial::AsSet,
            words: Name::from_checked(WORDS),
        },
        goal: Some(5),
        answered: None,
    });
    let mut previous = Dev::with_layout(&before);
    let mut stored = previous.row(&row, "decided");
    // In the old layout the Away bit comes before the length-prefixed words.
    let words = stored.value.windows(WORDS.len()).position(|field| field == WORDS).expect("inline reach words");
    let at = words - 1 - size_of::<u32>();
    assert_eq!(&stored.value[at..words], &[0, 0, 0, 0, u8::try_from(WORDS.len()).unwrap()]);
    stored.value[at] = 1;
    assert_eq!(previous.read(&stored, "decided"), row);
}

#[test]
fn rows_written_before_main_counts_default_them_to_zero() {
    use super::{dev_layouts::Dev, fixtures};
    use skein_lib::Wall;
    use temper_engine_domain_forge_vocabulary as d;

    let before = fixtures::layouts::BINARY
        .replace(" main: u64 = 0", "")
        .replace(" last_main: u64 = 0", "")
        .replace(" seen_main: u64 = 0 next_seen_main: u64 = 0", "")
        .replace(" brief_deferred: option bool = none", "");
    assert_ne!(before, fixtures::layouts::BINARY);
    let mut previous = Dev::with_layout(&before);
    let at = Wall::from_nanos(123);
    let facts =
        d::ProjectFacts { project: 1, landed: 9, last_landed: at, main: 3, last_main: at, recent_main: Box::default() };
    let looked = d::Looked {
        party: 7,
        project: 1,
        previous: Some(Wall::EPOCH),
        latest: at,
        seen: 5,
        next_seen: 9,
        seen_main: 1,
        next_seen_main: 3,
        read: None,
        read_main: 0,
        brief_deferred: Some(true),
    };
    let brief = d::Brief {
        points: Box::new([b"Earlier brief".as_slice().into()]),
        tones: Box::new([d::PointTone::None]),
        purposes: Box::default(),
        at,
        landed: 5,
        findings: Some([2; 32]),
        main: 1,
    };
    let running = d::StatusRunning { task: Some(11), landed: 9, since: at, findings: Some([3; 32]), main: 3 };
    let person = d::PersonBrief {
        party: 7,
        project: 1,
        brief: Some(brief.clone()),
        running: Some(running.clone()),
        unpaid: None,
    };
    for (variant, row, expected) in [
        (
            "project_facts",
            d::Stored::ProjectFacts(facts.clone()),
            d::Stored::ProjectFacts(d::ProjectFacts { main: 0, last_main: Wall::EPOCH, ..facts }),
        ),
        (
            "looked",
            d::Stored::Looked(looked.clone()),
            d::Stored::Looked(d::Looked { seen_main: 0, next_seen_main: 0, brief_deferred: None, ..looked }),
        ),
        (
            "person_brief",
            d::Stored::PersonBrief(person.clone()),
            d::Stored::PersonBrief(d::PersonBrief {
                brief: Some(d::Brief { main: 0, ..brief }),
                running: Some(d::StatusRunning { main: 0, ..running }),
                ..person
            }),
        ),
    ] {
        let stored = previous.row(&row, variant);
        assert_eq!(previous.read(&stored, variant), expected, "{variant}");
    }
}

#[test]
fn a_hold_written_without_dot_goal_defaults_to_unrecorded() {
    use super::{dev_layouts::Dev, fixtures};
    use temper_engine_domain_forge_vocabulary as d;

    let (_, d::Stored::Hold(mut hold)) =
        fixtures::names_holds_and_topics().into_iter().find(|(name, _)| *name == "run branch").expect("a fixture hold")
    else {
        panic!("a run branch hold")
    };
    let mut previous = Dev::new();
    hold.dot_goal = d::DotGoal::Project;
    let stored = previous.row(&d::Stored::Hold(hold.clone()), "hold");
    hold.dot_goal = d::DotGoal::Unrecorded;
    assert_eq!(previous.read(&stored, "hold"), d::Stored::Hold(hold));
}

#[test]
fn a_change_hot_written_without_ci_recheck_defaults_it_to_none() {
    use super::fixtures;
    use skein_codec::layout::{Mode, Plan, Workspace};
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before =
        family.current.replace(" ci_recheck: option CiRecheck = none", "").replace(" ci_recheck: CiRecheck", "");
    assert_ne!(before, family.current);
    let old = skein_codec::schema::parse(before.as_bytes()).unwrap();
    let new = skein_codec::schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"change_hot")).unwrap();
    let new_root = new.root(b"Row", Some(b"change_hot")).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("an old change needs no recheck");
    let row = fixtures::change_row(temper_engine_domain_forge_change::State::Checking { head: [3; 32] });
    let stored = fixtures::change_hot(row);
    let mut work = Workspace::new();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    assert!(work.fit(&write_old));
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&crate::records::encode(&stored), &mut earlier, &mut work).unwrap();
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(current.as_slice(), &bounds), Ok(stored));
}

#[test]
fn a_temper_revision_without_a_delivery_hook_hint_defaults_to_false() {
    use super::fixtures;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary::{DotTemperRevision, Stored};

    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let former = family.current.replacen(" delivery_hook: bool = false", "", 1);
    let old = schema::parse(former.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"dot_temper_revision")).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let new_root = new.root(b"Row", Some(b"dot_temper_revision")).unwrap();
    let write = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read = Plan::between(Mode::Read, &old, old_root, &[], &new, new_root, &[]).unwrap();
    let mut revision = DotTemperRevision {
        project: 7,
        number: 2,
        home: fixtures::REPO,
        commit: Some([1; 32]),
        method: true,
        delivery_hook: true,
        files: Box::default(),
        roles: Box::default(),
        observed: 9,
        refused: None,
    };
    let mut work = Workspace::new();
    let mut earlier = skein_lib::Buffer::with_capacity(256);
    assert!(work.fit(&write));
    write
        .convert(&crate::records::encode(&Stored::DotTemperRevision(revision.clone())), &mut earlier, &mut work)
        .unwrap();
    let mut current = skein_lib::Buffer::with_capacity(256);
    assert!(work.fit(&read));
    read.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    revision.delivery_hook = false;
    assert_eq!(crate::records::decode(current.as_slice(), &bounds), Ok(Stored::DotTemperRevision(revision)));
}

#[test]
fn a_copy_offer_in_the_previous_layout_defaults_its_exit_hook_and_documents() {
    use super::fixtures;
    use crate::records;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary::{CopyOffer, CopyOfferState, CopyRecord, FinishHook, Stored};

    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let single_offer = family.current.replacen(" recipe_digest: option fixed 32 = none", "", 1).replacen(
        " offers: list 16 CopyExitOffer = [] older_offers: list 256 OlderOffer = [] tracked_from: u32 = 0 milestones: list 16 MilestoneStart = []",
        "",
        1,
    );
    let single_offer_line = single_offer.lines().find(|line| line.starts_with("record CopyOffer {")).unwrap();
    let unnamed_offer = single_offer.replacen(
        single_offer_line,
        "record CopyOffer { number: u32 commit: fixed 32 base: fixed 32 finish: FinishHook title: bytes 256 body: bytes 16384 repairs: option CopyRepair = none state: CopyOfferState }",
        1,
    );
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let new_root = new.root(b"Row", Some(b"copy")).unwrap();
    let mut old_offer = CopyOffer {
        wake: false,
        landing: None,
        kept_at: skein_lib::Wall::EPOCH,
        goals: Box::default(),
        documents: Some([6; 32]),
        number: 1,
        commit: [4; 32],
        base: [2; 32],
        finish: FinishHook::Same,
        title: b"Checked title".as_slice().into(),
        body: b"Checked body".as_slice().into(),
        repairs: None,
        state: CopyOfferState::Standing,
        way: Some(b"land".as_slice().into()),
        revision: 12,
        recipe: b"handed = true".as_slice().into(),
        spend: Some(105),
        prompt: b"Land this?".as_slice().into(),
        hook: Some(b"0123456789abcdef0123456789abcdef01234567".as_slice().into()),
        recipe_digest: None,
    };
    let mut copy = CopyRecord::new(7, 15, old_offer.base);
    copy.offer_head = old_offer.commit;
    copy.next_offer = 2;
    copy.offer = Some(old_offer.clone());
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let bytes = records::encode(&Stored::Copy(Box::new(copy.clone())));
    for (named, text) in [(true, single_offer), (false, unnamed_offer)] {
        let old = schema::parse(text.as_bytes()).unwrap();
        let old_root = old.root(b"Row", Some(b"copy")).unwrap();
        let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
        let mut work = Workspace::new();
        assert!(work.fit(&write_old));
        let mut earlier = skein_lib::Buffer::with_capacity(4096);
        write_old.convert(&bytes, &mut earlier, &mut work).unwrap();

        let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("the added members have defaults");
        assert!(work.fit(&read_old));
        let mut current = skein_lib::Buffer::with_capacity(4096);
        read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
        if !named {
            old_offer.way = None;
            old_offer.revision = 0;
            old_offer.recipe = Box::new([]);
            old_offer.spend = None;
            old_offer.prompt = Box::new([]);
            old_offer.hook = None;
            old_offer.documents = None;
            copy.offer = Some(old_offer.clone());
        }
        assert_eq!(records::decode(current.as_slice(), &bounds), Ok(Stored::Copy(Box::new(copy.clone()))));
    }
}

#[test]
fn a_copy_offer_written_before_preliminary_landing_defaults_to_none() {
    use temper_engine_domain_forge_vocabulary as d;
    let layout = store_layout()
        .replace("record OfferLandingRecipe { way: bytes 32 recipe: bytes 232000 spend: option u64 }\n", "")
        .replace(" landing: option OfferLandingRecipe = none", "");
    let mut offer = d::CopyOffer {
        wake: false,
        landing: Some(d::OfferLanding {
            way: b"land".as_slice().into(),
            recipe: b"handed = true".as_slice().into(),
            spend: Some(105),
        }),
        kept_at: skein_lib::Wall::EPOCH,
        goals: Box::default(),
        documents: None,
        number: 1,
        commit: [4; 32],
        base: [2; 32],
        finish: d::FinishHook::Same,
        title: b"Checked title".as_slice().into(),
        body: b"Checked body".as_slice().into(),
        repairs: None,
        state: d::CopyOfferState::Standing,
        way: Some(b"goal".as_slice().into()),
        revision: 12,
        recipe: Box::default(),
        spend: None,
        prompt: Box::default(),
        hook: None,
        recipe_digest: Some([6; 32]),
    };
    let mut copy = d::CopyRecord::new(7, 15, offer.base);
    copy.offer_head = offer.commit;
    copy.next_offer = 2;
    copy.offers = Box::new([d::CopyExitOffer { offer: offer.clone(), saves_after: 0 }]);
    let read = read_earlier_layout(&layout, b"copy", &d::Stored::Copy(Box::new(copy.clone())));
    offer.landing = None;
    copy.offers = Box::new([d::CopyExitOffer { offer, saves_after: 0 }]);
    assert_eq!(read, d::Stored::Copy(Box::new(copy)));
}

#[test]
fn prepared_landing_pins_default_on_old_change_parts() {
    use super::fixtures;
    use crate::records;
    use skein_codec::layout::{Mode, Plan, Workspace};
    use temper_engine_domain_forge_vocabulary as d;
    let current = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap().current;
    let before = current
        .replacen("prepared_source: option bytes 4096 = none ", "", 1)
        .replacen("source_head: option fixed 32 = none ", "", 1)
        .replacen("prepared_base: option fixed 32 = none ", "", 1);
    let prior = skein_codec::schema::parse(before.as_bytes()).unwrap();
    let now = skein_codec::schema::parse(current.as_bytes()).unwrap();
    let mut row = fixtures::change_row(temper_engine_domain_forge_change::State::Opening { requested: false });
    row.opened_source = Some(d::ChangeSource { branch: b"opened".as_slice().into(), at: None, finish: None });
    let (cold, hot) = row.split();
    for (tag, expected) in [
        (b"change_cold".as_slice(), d::Stored::ChangeCold(Box::new(cold))),
        (b"change_hot".as_slice(), d::Stored::ChangeHot(Box::new(hot))),
    ] {
        let old = prior.root(b"Row", Some(tag)).unwrap();
        let new = now.root(b"Row", Some(tag)).unwrap();
        let downgrade = Plan::between(Mode::Read, &now, new, &[], &prior, old, &[]).unwrap();
        let upgrade = Plan::derive(&prior, old, &[], &now, new, &[]).unwrap();
        let mut workspace = Workspace::new();
        let mut earlier = skein_lib::Buffer::with_capacity(4096);
        let mut restored = skein_lib::Buffer::with_capacity(4096);
        assert!(workspace.fit(&downgrade));
        downgrade.convert(&records::encode(&expected), &mut earlier, &mut workspace).unwrap();
        assert!(workspace.fit(&upgrade));
        upgrade.convert(earlier.as_slice(), &mut restored, &mut workspace).unwrap();
        let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
        assert_eq!(records::decode(restored.as_slice(), &bounds), Ok(expected));
    }
}

#[test]
fn a_goal_base_release_defaults_to_false_for_an_old_hot_change() {
    use super::fixtures;
    use crate::records;
    use skein_codec::layout::{Mode, Plan, Workspace};
    use temper_engine_domain_forge_change as c;
    use temper_engine_domain_forge_vocabulary as d;
    let current = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap().current;
    let before = current.replacen(" goal_base_released: bool = false", "", 1).replacen(", goal_base }", " }", 1);
    let prior = skein_codec::schema::parse(before.as_bytes()).unwrap();
    let now = skein_codec::schema::parse(current.as_bytes()).unwrap();
    let old = prior.root(b"Row", Some(b"change_hot")).unwrap();
    let new = now.root(b"Row", Some(b"change_hot")).unwrap();
    let downgrade = Plan::between(Mode::Read, &now, new, &[], &prior, old, &[]).unwrap();
    let upgrade = Plan::derive(&prior, old, &[], &now, new, &[]).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let (_, mut hot) = fixtures::change_row(c::State::Opening { requested: false }).split();
    let expected = d::Stored::ChangeHot(Box::new(hot.clone()));
    hot.goal_base_released = true;
    let mut workspace = Workspace::new();
    let mut prior_bytes = skein_lib::Buffer::with_capacity(4096);
    let mut current_bytes = skein_lib::Buffer::with_capacity(4096);
    assert!(workspace.fit(&downgrade));
    downgrade
        .convert(&records::encode(&d::Stored::ChangeHot(Box::new(hot.clone()))), &mut prior_bytes, &mut workspace)
        .unwrap();
    assert!(workspace.fit(&upgrade));
    upgrade.convert(prior_bytes.as_slice(), &mut current_bytes, &mut workspace).unwrap();
    assert_eq!(records::decode(current_bytes.as_slice(), &bounds), Ok(expected));

    hot.change.state = c::State::Held {
        was: Box::new(hot.change.state),
        hold: c::Hold::new(c::Cause::GoalBase, skein_lib::Wall::EPOCH),
    };
    let goal_hold = d::Stored::ChangeHot(Box::new(hot));
    assert_eq!(records::decode(&records::encode(&goal_hold), &bounds), Ok(goal_hold));
}

#[test]
fn earlier_findings_default_to_no_holding_no_escalation_and_unanswered_repairs() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary as d;
    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before = family
        .current
        .replace(" holding: option FindingHolding = none", "")
        .replace(" escalation: option u64 = none", "")
        .replace("judging: option RepairJudging answered: bool = false", "judging: option RepairJudging");
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"finding")).unwrap();
    let new_root = new.root(b"Row", Some(b"finding")).unwrap();
    let mut row = super::reds::finding();
    row.kind = d::FindingKind::Red;
    row.repair = Some(d::FindingRepair {
        goal: 41,
        made: true,
        attempts: 1,
        cancelled: false,
        failing: Box::new([]),
        until: None,
        judging: None,
        answered: false,
    });
    let row = d::Stored::Finding(row);
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("finding additions default");
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&crate::records::encode(&row), &mut earlier, &mut work).unwrap();
    assert!(work.fit(&read_old));
    let mut current = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    let bounds = crate::bounds(&super::fixtures::LIMITS, super::fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(current.as_slice(), &bounds), Ok(row));
}

#[test]
fn an_escalation_round_trips_by_its_person_tasks_number() {
    use temper_engine_domain_forge_vocabulary as d;
    let bounds = crate::bounds(&super::fixtures::LIMITS, super::fixtures::LIMITS.client.op_bytes).unwrap();
    let row = d::Escalation {
        task: 23,
        project: 2,
        by: d::Filer::Task(17),
        findings: Box::new([4, 5]),
        repair: Some(b"A repair goal".as_slice().into()),
        answered: true,
    };
    let stored = d::Stored::Escalation(row);
    let key = crate::keys::encode(&d::Key::Escalation { task: 23 }, u32::MAX).unwrap();
    assert_eq!(crate::records::row(&key, &crate::records::encode(&stored), &bounds), Ok(stored));
}

#[test]
fn goal_plan_and_hold_from_the_previous_layout_keep_their_keys_and_values() {
    use super::fixtures;
    use skein_codec::layout::{Mode, Plan, Workspace};
    use temper_engine_domain_forge_vocabulary as d;

    let current = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap().current;
    let documents = current.lines().find(|line| line.starts_with("record Documents {")).unwrap();
    let previous = current
        .replace(documents, "")
        .replace(", documents: Documents, pending_documents_change: PendingDocumentsChange, pending_offer_documents: PendingOfferDocuments", "")
        .replace(", escalation: Escalation", "")
        .replace(", repository_revision: RepositoryRevision", "")
        .replace(", person_link: PersonLink", "")
        .replace(" link_client: option bytes 255 = none", "")
        .replace("kept_documents was goal_plan: KeptDocuments", "goal_plan: GoalPlan")
        .replace("KeptDocuments was GoalPlan", "GoalPlan")
        .replace("work was goal: u64", "goal: u64")
        .replace("DocumentFile was GoalPlanFile", "GoalPlanFile")
        .replace("pieces DocumentFile", "pieces GoalPlanFile")
        .replace("KeptFiles was KeptGoalPlan", "KeptGoalPlan")
        .replace("kept: KeptFiles", "kept: KeptGoalPlan")
        .replace("KeptState was GoalPlanState", "GoalPlanState")
        .replace("state: KeptState", "state: GoalPlanState")
        .replace("enum DotGoal { unrecorded, goal, project, documents }", "enum DotGoal { unrecorded, goal, project }")
        .replace(" documents: option fixed 32 = none", "");
    let old = skein_codec::schema::parse(previous.as_bytes()).unwrap();
    let new = skein_codec::schema::parse(current.as_bytes()).unwrap();
    let (_, d::Stored::Hold(mut hold)) =
        fixtures::names_holds_and_topics().into_iter().find(|(name, _)| *name == "run branch").unwrap()
    else {
        panic!("a run branch hold")
    };
    let kept = d::KeptDocuments {
        work: hold.task,
        repository: skein_forge::api::Repository { forge: hold.name.forge, repository: hold.name.repository },
        commit: [7; 32],
        state: d::KeptState::Kept {
            files: Box::new([d::DocumentFile { name: b"plan.md".as_slice().into(), bytes: b"Plan".as_slice().into() }]),
            left: 1,
        },
    };
    hold.dot_goal = d::DotGoal::Goal;
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    for (was, now, row) in
        [("goal_plan", "kept_documents", d::Stored::KeptDocuments(kept)), ("hold", "hold", d::Stored::Hold(hold))]
    {
        let before = old.root(b"Row", Some(was.as_bytes())).unwrap();
        let after = new.root(b"Row", Some(now.as_bytes())).unwrap();
        let upgrade = Plan::derive(&old, before, &[], &new, after, &[]).expect("previous layout upgrades");
        let write_old = Plan::between(Mode::Read, &new, after, &[], &old, before, &[]).unwrap();
        let mut work = Workspace::new();
        let mut prior = skein_lib::Buffer::with_capacity(4096);
        assert!(work.fit(&write_old));
        write_old.convert(&crate::records::encode(&row), &mut prior, &mut work).unwrap();
        let mut restored = skein_lib::Buffer::with_capacity(4096);
        assert!(work.fit(&upgrade));
        upgrade.convert(prior.as_slice(), &mut restored, &mut work).unwrap();
        assert_eq!(crate::records::decode(restored.as_slice(), &bounds), Ok(row));
    }
    // The existing store key for work 7 is unchanged by the value's rename.
    let mut writer = skein_kv::KeyWriter::new(99);
    writer.tag(55).u64(7);
    let key = writer.finish().unwrap();
    assert_eq!(crate::keys::decode(&key, &fixtures::LIMITS), Some(d::Key::KeptDocuments { work: 7 }));
}

#[test]
fn documents_and_change_rows_from_before_offer_documents_read_without_a_source_or_pin() {
    use super::fixtures;
    use skein_codec::layout::{Mode, Plan, Workspace};
    use temper_engine_domain_forge_change as c;
    use temper_engine_domain_forge_vocabulary as d;

    let current = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap().current;
    let documents = current.lines().find(|line| line.starts_with("record Documents {")).unwrap();
    let prior = current
        .replace(documents, &documents.replace(" source: option u64 = none", ""))
        .replace(" handed_documents: option HandedDocuments = none", "")
        .replace(" claims: list 8 ChangeClaim = [] reverts: list 16 fixed 32 = []", "")
        .replace("record HandedDocuments { task: u64 commit: fixed 32 }\n", "");
    let old = skein_codec::schema::parse(prior.as_bytes()).unwrap();
    let new = skein_codec::schema::parse(current.as_bytes()).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let (cold, _) = fixtures::change_row(c::State::Opening { requested: false }).split();
    let documents = d::Documents {
        unsaved_holding: None,
        ending: None,
        work: cold.task,
        repository: cold.repository,
        reference: b"refs/temper/7/d7".as_slice().into(),
        head: Some([4; 32]),
        source: None,
        saved: None,
    };
    for (variant, row, seeded) in [
        (
            b"documents".as_slice(),
            d::Stored::Documents(documents.clone()),
            d::Stored::Documents(d::Documents { source: Some(10), ..documents }),
        ),
        (
            b"change_cold".as_slice(),
            d::Stored::ChangeCold(Box::new(cold.clone())),
            d::Stored::ChangeCold(Box::new(d::ChangeCold {
                direct: false,
                landing_wait: None,
                work: None,
                handed_documents: Some(d::HandedDocuments { task: 10, commit: [4; 32] }),
                claims: Box::new([d::ChangeClaim {
                    finding: 5,
                    test: Some(d::ClaimTest { repository: cold.repository, id: b"suite.repro".as_slice().into() }),
                }]),
                reverts: Box::new([[5; 32]]),
                ..cold
            })),
        ),
    ] {
        let before = old.root(b"Row", Some(variant)).unwrap();
        let after = new.root(b"Row", Some(variant)).unwrap();
        let upgrade = Plan::derive(&old, before, &[], &new, after, &[]).expect("old records upgrade");
        let write_old = Plan::between(Mode::Read, &new, after, &[], &old, before, &[]).unwrap();
        let mut work = Workspace::new();
        let mut prior_bytes = skein_lib::Buffer::with_capacity(4096);
        assert!(work.fit(&write_old));
        write_old.convert(&crate::records::encode(&row), &mut prior_bytes, &mut work).unwrap();
        let mut restored = skein_lib::Buffer::with_capacity(4096);
        assert!(work.fit(&upgrade));
        upgrade.convert(prior_bytes.as_slice(), &mut restored, &mut work).unwrap();
        assert_eq!(crate::records::decode(restored.as_slice(), &bounds), Ok(row));
        let bytes = crate::records::encode(&seeded);
        assert_eq!(crate::records::decode(&bytes, &bounds), Ok(seeded));
    }
}

#[test]
fn change_hot_preserves_the_clock_and_defaults_its_old_layout() {
    use super::fixtures;
    use crate::records;
    use skein_codec::layout::{Mode, Plan, Workspace};
    use skein_lib::{Buffer, Wall};
    use temper_engine_domain_forge_change as c;
    use temper_engine_domain_forge_vocabulary as d;
    let current = temper_protocol_store_codec::SCHEMA;
    let before = current.replacen(" goal_branch_landing: option GoalBranchLanding = none", "", 1);
    let prior = skein_codec::schema::parse(before.as_bytes()).unwrap();
    let now = skein_codec::schema::parse(current.as_bytes()).unwrap();
    let old = prior.root(b"Row", Some(b"change_hot")).unwrap();
    let new = now.root(b"Row", Some(b"change_hot")).unwrap();
    let down = Plan::between(Mode::Read, &now, new, &[], &prior, old, &[]).unwrap();
    let up = Plan::derive(&prior, old, &[], &now, new, &[]).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let (_, mut hot) = fixtures::change_row(c::State::Opening { requested: false }).split();
    let expected_old = d::Stored::ChangeHot(Box::new(hot.clone()));
    hot.goal_branch_landing = Some(d::GoalBranchLanding { goal: 7, at: Wall::from_nanos(31) });
    let expected = d::Stored::ChangeHot(Box::new(hot));
    let bytes = records::encode(&expected);
    assert_eq!(records::decode(&bytes, &bounds), Ok(expected));
    let mut workspace = Workspace::new();
    let mut prior_bytes = Buffer::with_capacity(4096);
    let mut lifted = Buffer::with_capacity(4096);
    assert!(workspace.fit(&down));
    down.convert(&bytes, &mut prior_bytes, &mut workspace).unwrap();
    assert!(workspace.fit(&up));
    up.convert(prior_bytes.as_slice(), &mut lifted, &mut workspace).unwrap();
    assert_eq!(records::decode(lifted.as_slice(), &bounds), Ok(expected_old));
}

#[test]
fn an_older_landing_log_defaults_attempts_and_whole_executions() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary as d;
    let (empty_evidence, _) = super::dev_layouts::landing_log();
    let mut with_evidence = empty_evidence.clone();
    let d::Stored::LandingLog(log) = &mut with_evidence else { panic!("landing log") };
    let execution = d::TierExecution {
        run: d::ReceiptRun { id: 71, number: 12, url: b"https://forge.example/run/12".as_slice().into() },
        commit: [7; 32],
    };
    for tier in &mut log.landings[0].tiers {
        match &mut tier.verdict {
            d::LoggedVerdict::Cleared { whole, .. } | d::LoggedVerdict::Red { whole, .. } => {
                *whole = Some(execution.clone());
            }
            d::LoggedVerdict::Verifying => panic!("judged fixture"),
        }
    }
    log.attempts = Box::new([d::TierAttempt {
        tier: b"focused".as_slice().into(),
        run: 7,
        part: d::TierAttemptPart::Whole,
        execution,
        job: d::ReceiptJob { job: 81, attempt: 1, name: b"tests".as_slice().into() },
        outcome: d::TierJobOutcome::Failed,
    }]);
    let bounds = crate::bounds(&super::fixtures::LIMITS, super::fixtures::LIMITS.client.op_bytes).unwrap();
    let bytes = crate::records::encode(&with_evidence);
    assert_eq!(crate::records::decode(&bytes, &bounds), Ok(with_evidence));

    let source = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap().current;
    let previous =
        source.replace(" whole: option TierExecution = none", "").replace(" attempts: list 128 TierAttempt = []", "");
    let old = schema::parse(previous.as_bytes()).unwrap();
    let new = schema::parse(source.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"landing_log")).unwrap();
    let new_root = new.root(b"Row", Some(b"landing_log")).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    assert!(work.fit(&write_old));
    write_old.convert(&bytes, &mut earlier, &mut work).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).expect("new evidence defaults to none");
    let mut current = skein_lib::Buffer::with_capacity(4096);
    assert!(work.fit(&read_old));
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    assert_eq!(crate::records::decode(current.as_slice(), &bounds), Ok(empty_evidence));
}

#[test]
fn a_landing_stored_before_direct_turns_still_uses_its_pull() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_engine_domain_forge_vocabulary::{LandingPush, Stored};

    let family = crate::OWNER_SET.families.iter().find(|family| family.name == "temper-store").unwrap();
    let before = family
        .current
        .replace("record LandingRow { direct: bool = false push: option LandingPush = none ", "record LandingRow { ");
    assert_ne!(before, family.current);
    let old = schema::parse(before.as_bytes()).unwrap();
    let new = schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"Row", Some(b"landing")).unwrap();
    let new_root = new.root(b"Row", Some(b"landing")).unwrap();
    let mut original = super::batches::seed();
    original.landing.round.pull = Some(8);
    let mut current = original.clone();
    current.direct = true;
    current.push = Some(LandingPush::Landed);
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&write_old));
    let mut earlier = skein_lib::Buffer::with_capacity(4096);
    write_old.convert(&crate::records::encode(&Stored::Landing(current)), &mut earlier, &mut work).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).unwrap();
    assert!(work.fit(&read_old));
    let mut converted = skein_lib::Buffer::with_capacity(4096);
    read_old.convert(earlier.as_slice(), &mut converted, &mut work).unwrap();
    let bounds = crate::bounds(&super::fixtures::LIMITS, super::fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(crate::records::decode(converted.as_slice(), &bounds), Ok(Stored::Landing(original)));
}
