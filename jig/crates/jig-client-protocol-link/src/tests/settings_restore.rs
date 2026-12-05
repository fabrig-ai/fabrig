//! Restore facts survive the wire and the kept request table (domain/engine/settings.md, 10).
use super::encoders as e;
use super::*;
use crate::translate::{answers, asks, settings as t, settings_proposals};
use jig_client_test_records::settings as values;
use skein_lib::{List, Writer};

// This reader's page holds 16 rows, while the schema admits 63 alternatives.
const ROWS: u32 = 16;
const ALTERNATIVES: u32 = 63;

fn limits() -> Limits {
    let base = fixtures::limits();
    Limits::new(jig_client_domain::Limits { rows: ROWS, ..*base.client() }, base.exchanges()).unwrap()
}

#[expect(clippy::disallowed_macros, reason = "give each model in the fixture a distinct name")]
fn charter() -> Box<c::Charter> {
    let c::SettingValue::Charter(mut charter) = values::settings_values().get(0).expect("charter fixture").clone()
    else {
        unreachable!("first settings fixture is a charter");
    };
    charter.alternatives = List::with_capacity(ALTERNATIVES);
    for number in 1..=ALTERNATIVES {
        let name = format!("model-{number}");
        let mut model = charter.model.clone();
        model.name = fixtures::text(name.as_bytes());
        charter.alternatives.push(model).expect("one slot per alternative");
    }
    charter
}

fn charter_setting(charter: &c::Charter) -> c::Setting {
    c::Setting::Charter(c::SettingNumber { number: charter.number })
}

fn charter_set() -> (c::Setting, c::SettingSet) {
    let charter = charter();
    let setting = charter_setting(&charter);
    (setting, c::SettingSet { value: c::SettingValue::Charter(charter) })
}

fn charter_item() -> c::SettingItem {
    let (setting, set) = charter_set();
    c::SettingItem { setting, edit: c::SettingEdit::Set(set) }
}

// The engine writes at the wire ceiling, independently of the client's rows.
fn received<T: w::Record<Limits = w::Limits>>(value: T, limits: &Limits) -> T {
    let bytes = value.encode(&w::CEILINGS).expect("the engine can send the record");
    T::decode(limits.receiving(), &mut Reader::new(&bytes)).expect("the client can read the record")
}

#[test]
fn alternative_counts_keep_their_ceilings_in_both_limit_tables() {
    let limits = limits();
    for bounds in [limits.wire(), limits.receiving()] {
        assert_eq!((bounds.charter_alternatives, bounds.overlay_alternatives_some), (ALTERNATIVES, ALTERNATIVES));
    }
}

#[test]
fn a_setting_item_keeps_every_charter_alternative() {
    let limits = limits();
    let item = charter_item();
    let wire = received(t::wire_setting_item(&item, &w::CEILINGS).unwrap(), &limits);
    assert_eq!(t::restore_setting_item(&wire, &limits), Ok(item));
}

#[test]
fn a_review_item_keeps_every_charter_alternative() {
    let limits = limits();
    let (setting, set) = charter_set();
    let review = c::ReviewItem {
        setting,
        edit: c::RevisionItemEdit::Set,
        now: c::ReviewValue::None,
        origin: c::SettingOrigin::NotOffered,
        would_be: c::ReviewValue::Value(set),
        application: None,
    };
    let wire = received(e::wire_review_item(&review, &w::CEILINGS).unwrap(), &limits);
    assert_eq!(settings_proposals::restore_review_item(&wire, &limits), Ok(review));
}

#[test]
fn a_revision_item_keeps_every_charter_alternative() {
    let limits = limits();
    let (setting, set) = charter_set();
    let item = c::RevisionItem { setting, edit: c::RevisionEdit::Set(set), replaced: c::RevisionReplaced::Default };
    let wire = received(e::wire_revision_item(&item, &w::CEILINGS).unwrap(), &limits);
    assert_eq!(t::restore_revision_item(&wire, &limits), Ok(item));
}

#[test]
fn a_setting_item_keeps_every_overlay_alternative() {
    let limits = limits();
    let charter = charter();
    let setting = charter_setting(&charter);
    let mut overlay = values::overlay();
    overlay.alternatives = Some(charter.alternatives);
    let value = c::SettingValue::Overlay(Box::new(overlay));
    let item = c::SettingItem { setting, edit: c::SettingEdit::Set(c::SettingSet { value }) };
    let wire = received(t::wire_setting_item(&item, &w::CEILINGS).unwrap(), &limits);
    assert_eq!(t::restore_setting_item(&wire, &limits), Ok(item));
}

#[test]
fn a_kept_proposal_restores_every_charter_alternative() {
    let limits = limits();
    let item = charter_item();
    let saved = fixtures::table_record(c::Ask::Propose {
        project: 0,
        action: c::ProposeAction::Settings(c::ProposeSettings { against: 1, items: fixtures::list([item]) }),
        reason: fixtures::text(b"Review charter alternatives"),
    });
    let mut writer = fixtures::Harness::new(&limits);
    writer.save(saved.clone());
    let kept = fixtures::stored(&writer);
    let mut reader = fixtures::Harness::new(&limits);
    reader.start_store(fixtures::one_store_read(kept));
    assert!(reader.restored(&saved));
}
fn policy() -> c::SettingSet {
    c::SettingSet { value: values::settings_values().get(2).unwrap().clone() }
}
#[test]
fn a_project_policy_setting_round_trips_in_items_reviews_and_refusals() {
    let limits = limits();
    let setting = c::Setting::ProjectPolicy { project: 7 };
    assert_eq!(t::restore_setting(&t::wire_setting(&setting)), setting);
    let item = c::SettingItem { setting, edit: c::SettingEdit::Set(policy()) };
    assert_eq!(t::restore_setting_item(&t::wire_setting_item(&item, limits.wire()).unwrap(), &limits).unwrap(), item);
    let mut would_be = policy();
    let c::SettingValue::Policy(value) = &mut would_be.value else { panic!("policy") };
    value.period_spend += 1;
    let review = c::ReviewItem {
        setting,
        edit: c::RevisionItemEdit::Set,
        now: c::ReviewValue::Value(policy()),
        origin: c::SettingOrigin::NotOffered,
        would_be: c::ReviewValue::Value(would_be),
        application: None,
    };
    assert_eq!(
        settings_proposals::restore_review_item(&e::wire_review_item(&review, limits.wire()).unwrap(), &limits)
            .unwrap(),
        review
    );
    let refusal = w::Refusal::Malformed(w::RefusalMalformed {
        at: 2,
        why: w::Malformed::Settings(w::MalformedSettings {
            setting: t::wire_setting(&setting),
            fault: w::SettingFault::Shape,
            detail: None,
        }),
    });
    assert_eq!(
        answers::refusal(&refusal, &limits).unwrap(),
        c::Refusal::Malformed {
            at: 2,
            why: c::Malformed::Settings(c::MalformedSettings { setting, fault: c::SettingFault::Shape, detail: None })
        }
    );
}
#[test]
fn revision_items_round_trip_every_replaced_arm() {
    let limits = limits();
    for replaced in [
        c::RevisionReplaced::Value(policy()),
        c::RevisionReplaced::TooLarge(c::Size { bytes: 999 }),
        c::RevisionReplaced::Default,
        c::RevisionReplaced::Removed,
        c::RevisionReplaced::NotOffered,
        c::RevisionReplaced::Application { size: 91 },
    ] {
        let item = c::RevisionItem {
            setting: c::Setting::ProjectPolicy { project: 7 },
            edit: c::RevisionEdit::Set(policy()),
            replaced,
        };
        let wire = e::wire_revision_item(&item, limits.wire()).unwrap();
        let mut bytes = Writer::new(
            usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        wire.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
        let wire = w::RevisionItem::decode(limits.wire(), &mut Reader::new(&bytes.finish())).unwrap();
        assert_eq!(t::restore_revision_item(&wire, &limits).unwrap(), item);
    }
    let revision = values::settings_revision();
    assert_eq!(
        t::restore_revision_document(&e::wire_revision_document(&revision, limits.wire()).unwrap(), &limits).unwrap(),
        revision
    );
}
#[test]
fn a_restore_ask_round_trips_through_the_wire_and_the_kept_table() {
    let limits = limits();
    for reason in ["restore λ".as_bytes(), b"".as_slice()] {
        let ask = c::Ask::Restore { revision: 3, reason: c::Text::new(reason.into(), 65536).unwrap() };
        let wire = asks::ask(&ask, limits.wire()).unwrap();
        let mut bytes = Writer::new(
            usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        wire.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
        let wire = w::Ask::decode(limits.wire(), &mut Reader::new(&bytes.finish())).unwrap();
        assert_eq!(translate::store::restore_ask(wire, &limits).unwrap(), ask);
        let saved = fixtures::table_record(ask);
        let mut harness = fixtures::Harness::new(&fixtures::limits());
        harness.start_store(fixtures::one_store_read(fixtures::store_read(saved.clone())));
        assert!(harness.restored(&saved));
    }
    let long = w::Restore { revision: 3, reason: skein_lib::bytes::zeroed(65536) };
    asks::restore_ask_restore(&long, &limits).expect_err("the client text bound applies to restored reasons");
    let at_ceiling = w::Restore { revision: 3, reason: skein_lib::bytes::zeroed(262_144) };
    at_ceiling.measure(limits.wire()).expect("the wire accepts the full reason ceiling");
    let past_ceiling = w::Restore { revision: 3, reason: skein_lib::bytes::zeroed(262_145) };
    assert!(past_ceiling.encode(limits.wire()).is_err(), "the wire reason ceiling applies");
}
#[test]
fn restored_outcomes_and_forgotten_refusals_reach_the_contract() {
    let limits = limits();
    let mut left_out = List::with_capacity(2);
    left_out.push(c::Setting::ProjectPolicy { project: 7 }).unwrap();
    left_out.push(c::Setting::Application { kind: 2, scope: 7, number: 9 }).unwrap();
    let wire = e::wire_outcome_restored(41, 3, &left_out);
    let wire = w::Outcome::Restored(wire);
    let mut bytes = Writer::new(
        usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    wire.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
    let wire = w::Outcome::decode(limits.wire(), &mut Reader::new(&bytes.finish())).unwrap();
    assert_eq!(answers::outcome(&wire, &limits).unwrap(), c::Outcome::Restored { proposal: 41, to: 3, left_out });
    let wire = e::wire_refusal_forgotten(4);
    assert_eq!(answers::restore_refusal_forgotten(&wire), c::Refusal::Forgotten { oldest: 4 });
    assert_eq!(answers::refusal(&w::Refusal::Forgotten(wire), &limits).unwrap(), c::Refusal::Forgotten { oldest: 4 });
}
