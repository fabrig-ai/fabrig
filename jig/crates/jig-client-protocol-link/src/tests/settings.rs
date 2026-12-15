//! Settings translation is reversible for every record and populated whole values.
use super::encoders as e;
use super::*;
use crate::translate::settings as t;
use jig_client_test_records::settings as values;
use skein_lib::{List, Writer};
#[test]
fn a_model_setting_keeps_its_speeds_in_both_directions() {
    let settings = values::settings_values();
    let c::SettingValue::Charter(charter) = settings.get(0).unwrap() else { panic!("charter fixture") };
    let mut model = charter.model.clone();
    let name = |value: &[u8]| c::Text::new(value.into(), 32).unwrap();
    model.speeds = List::from_boxed(Box::new([
        c::SettingSpeed {
            name: name(b"fast"),
            also: List::from_boxed(Box::new([name(b"priority")])),
            input_price: 4000,
            cached_price: 200,
            cache_write_price: Some(5000),
            output_price: 20_000,
        },
        c::SettingSpeed {
            name: name(b"ultrafast"),
            also: List::with_capacity(0),
            input_price: 12_000,
            cached_price: 600,
            cache_write_price: None,
            output_price: 60_000,
        },
    ]));
    model.speed = Some(name(b"ultrafast"));
    let wire = t::wire_setting_model(&model);
    assert_eq!(wire.speed.as_deref(), Some(b"ultrafast".as_slice()));
    assert_eq!(wire.speeds.len(), 2);
    assert_eq!(t::restore_setting_model(&wire), Ok(model));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table checks every new record and enum arm against fixed-rule wire bytes"
)]
fn every_new_record_translates_in_both_directions() {
    let limits = Limits::new(jig_client_domain::Limits { rows: 8, ..*fixtures::limits().client() }, 4).unwrap();
    {
        let bytes = client_values::fixed_value("record_setting_number_smallest.bin");
        let wire = w::SettingNumber::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_number(&wire);
        assert_eq!(t::wire_setting_number(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_charter_smallest.bin");
        let wire = w::Setting::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting(&wire);
        assert_eq!(t::wire_setting(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_template_smallest.bin");
        let wire = w::Setting::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting(&wire);
        assert_eq!(t::wire_setting(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_policy_smallest.bin");
        let wire = w::Setting::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting(&wire);
        assert_eq!(t::wire_setting(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_rules_smallest.bin");
        let wire = w::Setting::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting(&wire);
        assert_eq!(t::wire_setting(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_setting_model_smallest.bin");
        let wire = w::SettingModel::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_model(&wire).unwrap();
        assert_eq!(t::wire_setting_model(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_hosts_workers_smallest.bin");
        let wire = w::SettingHosts::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_hosts(&wire);
        assert_eq!(t::wire_setting_hosts(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_hosts_engine_smallest.bin");
        let wire = w::SettingHosts::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_hosts(&wire);
        assert_eq!(t::wire_setting_hosts(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_hosts_both_smallest.bin");
        let wire = w::SettingHosts::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_hosts(&wire);
        assert_eq!(t::wire_setting_hosts(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_charter_smallest.bin");
        let wire = w::Charter::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_charter(&wire).unwrap();
        assert_eq!(t::wire_charter(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_setting_policy_smallest.bin");
        let wire = w::SettingPolicy::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_policy(&wire, &limits).unwrap();
        assert_eq!(t::wire_setting_policy(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("record_rules_smallest.bin");
        let wire = w::Rules::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_rules(&wire, &limits).unwrap();
        assert_eq!(t::wire_rules(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_setting_value_charter_smallest.bin");
        let wire = w::SettingValue::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_value(&wire, &limits).unwrap();
        assert_eq!(t::wire_setting_value(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_setting_value_template_smallest.bin");
        let wire = w::SettingValue::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_value(&wire, &limits).unwrap();
        assert_eq!(t::wire_setting_value(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_setting_value_policy_smallest.bin");
        let wire = w::SettingValue::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_value(&wire, &limits).unwrap();
        assert_eq!(t::wire_setting_value(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_setting_value_rules_smallest.bin");
        let wire = w::SettingValue::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_value(&wire, &limits).unwrap();
        assert_eq!(t::wire_setting_value(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("record_setting_set_smallest.bin");
        let wire = w::SettingSet::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_set(&wire, &limits).unwrap();
        assert_eq!(t::wire_setting_set(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_setting_edit_set_smallest.bin");
        let wire = w::SettingEdit::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_edit(&wire, &limits).unwrap();
        assert_eq!(t::wire_setting_edit(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_setting_edit_removed_smallest.bin");
        let wire = w::SettingEdit::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_edit(&wire, &limits).unwrap();
        assert_eq!(t::wire_setting_edit(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_setting_edit_reset_smallest.bin");
        let wire = w::SettingEdit::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_edit(&wire, &limits).unwrap();
        assert_eq!(t::wire_setting_edit(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("record_setting_item_smallest.bin");
        let wire = w::SettingItem::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_item(&wire, &limits).unwrap();
        assert_eq!(t::wire_setting_item(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_running_stays_smallest.bin");
        let wire = w::Running::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_running(&wire);
        assert_eq!(t::wire_running(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_running_moves_smallest.bin");
        let wire = w::Running::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_running(&wire);
        assert_eq!(t::wire_running(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_change_settings_smallest.bin");
        let wire = w::ChangeSettings::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_change_settings(&wire, &limits).unwrap();
        assert_eq!(t::wire_change_settings(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("record_outcome_settings_changed_smallest.bin");
        let wire = w::OutcomeSettingsChanged::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_outcome_settings_changed(&wire);
        assert_eq!(e::wire_outcome_settings_changed(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_refusal_stale_smallest.bin");
        let wire = w::RefusalStale::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_refusal_stale(&wire);
        assert_eq!(e::wire_refusal_stale(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_refusal_full_smallest.bin");
        let wire = w::RefusalFull::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_refusal_full(&wire);
        assert_eq!(e::wire_refusal_full(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_fault_shape_smallest.bin");
        let wire = w::SettingFault::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_fault(&wire);
        assert_eq!(e::wire_setting_fault(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_fault_count_smallest.bin");
        let wire = w::SettingFault::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_fault(&wire);
        assert_eq!(e::wire_setting_fault(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_fault_reference_smallest.bin");
        let wire = w::SettingFault::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_fault(&wire);
        assert_eq!(e::wire_setting_fault(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_fault_rules_smallest.bin");
        let wire = w::SettingFault::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_fault(&wire);
        assert_eq!(e::wire_setting_fault(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_fault_budget_smallest.bin");
        let wire = w::SettingFault::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_fault(&wire);
        assert_eq!(e::wire_setting_fault(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_fault_grace_smallest.bin");
        let wire = w::SettingFault::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_fault(&wire);
        assert_eq!(e::wire_setting_fault(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_fault_owner_smallest.bin");
        let wire = w::SettingFault::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_fault(&wire);
        assert_eq!(e::wire_setting_fault(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_fault_range_smallest.bin");
        let wire = w::SettingFault::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_fault(&wire);
        assert_eq!(client, c::SettingFault::Range);
        assert_eq!(e::wire_setting_fault(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_malformed_settings_smallest.bin");
        let wire = w::MalformedSettings::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_malformed_settings(&wire);
        assert_eq!(e::wire_malformed_settings(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_read_setting_smallest.bin");
        let wire = w::ReadSetting::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = e::restore_read_setting(&wire);
        assert_eq!(t::wire_read_setting(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_read_revision_smallest.bin");
        let wire = w::ReadRevision::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = e::restore_read_revision(&wire);
        assert_eq!(t::wire_read_revision(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_read_revisions_smallest.bin");
        let wire = w::ReadRevisions::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = e::restore_read_revisions(&wire);
        assert_eq!(t::wire_read_revisions(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_follows_default_smallest.bin");
        let wire = w::SettingFollows::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_follows(&wire);
        assert_eq!(e::wire_setting_follows(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_setting_follows_change_smallest.bin");
        let wire = w::SettingFollows::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_follows(&wire);
        assert_eq!(e::wire_setting_follows(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_setting_line_smallest.bin");
        let wire = w::SettingLine::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_line(&wire, &limits).unwrap();
        assert_eq!(e::wire_setting_line(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_revision_party_smallest.bin");
        let wire = w::RevisionParty::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_party(&wire);
        assert_eq!(e::wire_revision_party(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_revision_decider_first_start_smallest.bin");
        let wire = w::RevisionDecider::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_decider(&wire);
        assert_eq!(e::wire_revision_decider(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_revision_decider_release_smallest.bin");
        let wire = w::RevisionDecider::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_decider(&wire);
        assert_eq!(e::wire_revision_decider(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_revision_decider_party_smallest.bin");
        let wire = w::RevisionDecider::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_decider(&wire);
        assert_eq!(e::wire_revision_decider(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_revision_head_smallest.bin");
        let wire = w::RevisionHead::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_head(&wire);
        assert_eq!(e::wire_revision_head(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_held_revision_smallest.bin");
        let wire = w::HeldRevision::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_held_revision(&wire);
        assert_eq!(e::wire_held_revision(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_settings_proposal_smallest.bin");
        let wire = w::SettingsProposal::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_settings_proposal(&wire);
        assert_eq!(e::wire_settings_proposal(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_settings_document_smallest.bin");
        let wire = w::SettingsDocument::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_settings_document(&wire, &limits).unwrap();
        assert_eq!(e::wire_settings_document(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_setting_document_smallest.bin");
        let wire = w::SettingDocument::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_setting_document(&wire, &limits).unwrap();
        assert_eq!(e::wire_setting_document(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("record_size_smallest.bin");
        let wire = w::Size::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_size(&wire);
        assert_eq!(e::wire_size(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_revision_edit_set_smallest.bin");
        let wire = w::RevisionEdit::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_edit(&wire, &limits).unwrap();
        assert_eq!(e::wire_revision_edit(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_revision_edit_too_large_smallest.bin");
        let wire = w::RevisionEdit::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_edit(&wire, &limits).unwrap();
        assert_eq!(e::wire_revision_edit(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_revision_edit_removed_smallest.bin");
        let wire = w::RevisionEdit::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_edit(&wire, &limits).unwrap();
        assert_eq!(e::wire_revision_edit(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_revision_edit_reset_smallest.bin");
        let wire = w::RevisionEdit::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_edit(&wire, &limits).unwrap();
        assert_eq!(e::wire_revision_edit(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("record_revision_item_smallest.bin");
        let wire = w::RevisionItem::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_item(&wire, &limits).unwrap();
        assert_eq!(e::wire_revision_item(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("record_revision_document_smallest.bin");
        let wire = w::RevisionDocument::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_document(&wire, &limits).unwrap();
        assert_eq!(e::wire_revision_document(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("record_revision_forgotten_smallest.bin");
        let wire = w::RevisionForgotten::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_forgotten(&wire);
        assert_eq!(e::wire_revision_forgotten(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_revision_answer_revision_smallest.bin");
        let wire = w::RevisionAnswer::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_answer(&wire, &limits).unwrap();
        assert_eq!(e::wire_revision_answer(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_revision_answer_forgotten_smallest.bin");
        let wire = w::RevisionAnswer::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_answer(&wire, &limits).unwrap();
        assert_eq!(e::wire_revision_answer(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_revision_answer_unknown_smallest.bin");
        let wire = w::RevisionAnswer::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_answer(&wire, &limits).unwrap();
        assert_eq!(e::wire_revision_answer(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("record_read_revision_answer_smallest.bin");
        let wire = w::ReadRevisionAnswer::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = e::restore_read_revision_answer(&wire, &limits).unwrap();
        assert_eq!(e::wire_read_revision_answer(&client, limits.wire()), Ok(wire));
    }
    {
        let bytes = client_values::fixed_value("enum_revision_item_edit_set_smallest.bin");
        let wire = w::RevisionItemEdit::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_item_edit(&wire);
        assert_eq!(e::wire_revision_item_edit(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_revision_item_edit_removed_smallest.bin");
        let wire = w::RevisionItemEdit::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_item_edit(&wire);
        assert_eq!(e::wire_revision_item_edit(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("enum_revision_item_edit_reset_smallest.bin");
        let wire = w::RevisionItemEdit::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_item_edit(&wire);
        assert_eq!(e::wire_revision_item_edit(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_revision_item_head_smallest.bin");
        let wire = w::RevisionItemHead::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_item_head(&wire);
        assert_eq!(e::wire_revision_item_head(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_revision_row_smallest.bin");
        let wire = w::RevisionRow::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revision_row(&wire);
        assert_eq!(e::wire_revision_row(&client), wire);
    }
    {
        let bytes = client_values::fixed_value("record_revisions_page_smallest.bin");
        let wire = w::RevisionsPage::decode(limits.wire(), &mut Reader::new(bytes)).unwrap();
        let client = t::restore_revisions_page(&wire);
        assert_eq!(e::wire_revisions_page(&client), wire);
    }
}

#[test]
fn whole_values_changes_and_history_keep_every_nonempty_field() {
    let limits = Limits::new(jig_client_domain::Limits { rows: 8, ..*fixtures::limits().client() }, 4).unwrap();
    for value in values::settings_values().into_boxed() {
        let wire = t::wire_setting_value(&value, limits.wire()).unwrap();
        assert_eq!(t::restore_setting_value(&wire, &limits), Ok(value));
    }
    let change = values::settings_change();
    let wire = t::wire_change_settings(&change, limits.wire()).unwrap();
    assert_eq!(t::restore_change_settings(&wire, &limits), Ok(change.clone()));
    let document = values::settings_document();
    let wire = e::wire_settings_document(&document);
    assert_eq!(t::restore_settings_document(&wire, &limits), Ok(document));
    let revision = values::settings_revision();
    let wire = e::wire_revision_document(&revision, limits.wire()).unwrap();
    assert_eq!(t::restore_revision_document(&wire, &limits), Ok(revision));
    let page = values::settings_page();
    let wire = e::wire_revisions_page(&page);
    assert_eq!(t::restore_revisions_page(&wire), page);
    for running in [c::Running::Moves, c::Running::Stays] {
        for edit in [c::SettingEdit::Removed, c::SettingEdit::Reset] {
            let mut change = change.clone();
            change.running = running.clone();
            change.items.get_mut(0).unwrap().edit = edit;
            let ask = c::Ask::ChangeSettings(change);
            let wire = translate::asks::ask(&ask, limits.wire()).unwrap();
            assert_eq!(translate::store::restore_ask(wire, &limits), Ok(ask));
        }
    }
}
#[test]
fn settings_change_survives_the_small_store_and_carried_transport() {
    let ask = c::Ask::ChangeSettings(values::settings_change());
    let saved = fixtures::table_record(ask.clone());
    let mut h = fixtures::Harness::new(&fixtures::limits());
    h.start_store(fixtures::one_store_read(fixtures::store_read(saved.clone())));
    assert!(h.restored(&saved));
    for _ in 0..h.out.len() {
        h.out.pop();
    }
    h.link.step(
        Time::ZERO,
        Event::Send { attempt: fixtures::ATTEMPT, key: fixtures::KEY, ask: Ask::Jig(Box::new(ask)), value: None },
        &mut h.out,
    );
    h.link.settle(&mut h.out);
    assert_eq!(h.exchanges(), 1);
}
#[test]
fn malformed_pieces_counts_and_byte_bounds_are_refused() {
    let limits = Limits::new(jig_client_domain::Limits { rows: 8, ..*fixtures::limits().client() }, 4).unwrap();
    let mut change = values::settings_change();
    let mut wire = t::wire_change_settings(&change, limits.wire()).unwrap();
    wire.items = Box::new([0, 0, 0, 1, 255]);
    let wire = wire;
    t::restore_change_settings(&wire, &limits).expect_err("invalid settings value is refused");
    let mut items = List::with_capacity(1025);
    for _ in 0_u32..1025 {
        items.push(c::SettingItem { setting: c::Setting::Rules, edit: c::SettingEdit::Reset }).unwrap();
    }
    change.items = items;
    t::wire_change_settings(&change, limits.wire()).expect_err("invalid settings value is refused");
    let mut tight = *limits.wire();
    tight.change_settings_items = 1;
    t::wire_change_settings(&values::settings_change(), &tight).expect_err("invalid settings value is refused");
    let wire = translate::asks::ask(&c::Ask::ChangeSettings(values::settings_change()), limits.wire()).unwrap();
    let mut out = Writer::new(
        usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    wire.write(&jig_client_protocol_wire::CEILINGS, &mut out).unwrap();
    let record = out.finish();
    let mut pieces = Writer::new(record.len().checked_add(4).unwrap());
    pieces.put(&u32::try_from(record.len()).unwrap().to_be_bytes()).unwrap();
    pieces.put(&record).unwrap();
    let compound = w::Compound { project: 1, operations: pieces.finish() };
    translate::store::restore_ask(w::Ask::Compound(compound), &limits).expect_err("invalid settings value is refused");
}

#[test]
fn settings_items_fit_at_the_count_and_byte_bounds() {
    const MAX_ITEMS: u32 = 1024; // The wire change/revision item count.
    const RESET_BYTES: u32 = 6; // Four-byte piece length, one setting tag, one edit tag.
    let limits = fixtures::limits();
    for (count, accepted) in [(MAX_ITEMS, true), (MAX_ITEMS.checked_add(1).unwrap(), false)] {
        let mut items = List::with_capacity(count);
        for _ in 0..count {
            items.push(c::SettingItem { setting: c::Setting::Rules, edit: c::SettingEdit::Reset }).unwrap();
        }
        let change = c::ChangeSettings { against: 1, items, running: c::Running::Stays };
        assert_eq!(t::wire_change_settings(&change, limits.wire()).is_ok(), accepted);
    }
    let mut items = List::with_capacity(1);
    items.push(c::SettingItem { setting: c::Setting::Rules, edit: c::SettingEdit::Reset }).unwrap();
    let change = c::ChangeSettings { against: 1, items, running: c::Running::Stays };
    for (bytes, accepted) in [(RESET_BYTES, true), (RESET_BYTES.checked_sub(1).unwrap(), false)] {
        let mut wire = *limits.wire();
        wire.change_settings_items = bytes;
        assert_eq!(t::wire_change_settings(&change, &wire).is_ok(), accepted);
    }
    let mut malformed = t::wire_change_settings(&change, limits.wire()).unwrap();
    // A valid reset row with an extra trailing byte inside its piece.
    malformed.items = Box::new([0, 0, 0, 3, 3, 2, 0]);
    let malformed = malformed;
    t::restore_change_settings(&malformed, &limits).expect_err("invalid settings value is refused");
}

// The standard inventory has 8 charters + 16 templates + 9 policies + the rules.
const STANDARD_SETTINGS: u32 = 34;
const MAX_SETTINGS: u32 = w::CEILINGS.settings_document_settings;

fn settings_inventory(count: u32) -> c::SettingsDocument {
    let mut settings = List::with_capacity(count);
    for number in 0..count {
        settings
            .push(c::SettingLine {
                name: None,
                setting: c::Setting::Charter(c::SettingNumber { number }),
                shown: None,
                follows: c::SettingFollows::Default,
                last: Some(0),
                application: None,
            })
            .unwrap();
    }
    c::SettingsDocument { newest: 0, settings, held: List::with_capacity(0), pending: List::with_capacity(0) }
}

#[test]
fn settings_inventory_round_trips_beyond_a_page_and_at_its_ceiling() {
    let limits = fixtures::limits();
    for count in [STANDARD_SETTINGS, MAX_SETTINGS] {
        let document = settings_inventory(count);
        let wire = e::wire_settings_document(&document);
        let mut encoded = Writer::new(
            usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        wire.write(&jig_client_protocol_wire::CEILINGS, &mut encoded).unwrap();
        let decoded = w::SettingsDocument::decode(limits.wire(), &mut Reader::new(&encoded.finish())).unwrap();
        assert_eq!(t::restore_settings_document(&decoded, &limits), Ok(document));
    }
}

#[test]
fn settings_inventory_refuses_one_line_past_the_wire_and_receiving_limits() {
    let limits = fixtures::limits();
    let problem = w::Problem { path: w::paths::SETTINGS_DOCUMENT_SETTINGS, reason: skein_codec::Reason::Bound };
    assert_eq!(e::wire_settings_document(&settings_inventory(MAX_SETTINGS + 1)).encode(limits.wire()), Err(problem));
    let mut narrow = *limits.wire();
    narrow.settings_document_settings = STANDARD_SETTINGS - 1;
    let wire = e::wire_settings_document(&settings_inventory(STANDARD_SETTINGS));
    let mut encoded = Writer::new(
        usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    wire.write(&jig_client_protocol_wire::CEILINGS, &mut encoded).unwrap();
    assert_eq!(w::SettingsDocument::decode(&narrow, &mut Reader::new(&encoded.finish())), Err(problem));
}

#[test]
fn move_to_newest_retains_its_revision_and_hears_both_counts() {
    let limits = Limits::new(*fixtures::limits().client(), 4).expect("limits");
    let ask = c::Ask::MoveToNewest(c::MoveToNewest { revision: 7 });
    let wire = translate::asks::ask(&ask, limits.wire()).expect("ask");
    assert_eq!(translate::store::restore_ask(wire, &limits), Ok(ask));
    let outcome = w::Outcome::MovedToNewest(w::OutcomeMovedToNewest { newest: 9, moved: 3, stayed: 1 });
    let answer = w::Final::Done(w::Done { outcome });
    let mut bytes = Writer::new(skein_lib::length::usize_of(
        answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    answer.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("measured answer");
    let answer = w::KeyedAnswer::FinalAnswer(w::Owned {
        owner: w::Owner::Jig,
        version: jig_client_protocol_wire::VERSION,
        record: bytes.finish(),
    });
    assert_eq!(
        translate::answers::answer(answer, &limits),
        Ok(c::Answer::Done(c::Outcome::MovedToNewest(c::OutcomeMovedToNewest { newest: 9, moved: 3, stayed: 1 })))
    );
}

#[test]
fn budgets_ask_answer_and_me_keep_each_switch_value() {
    let limits = fixtures::limits();
    for (budgets, wire_budgets) in [(c::Budgets::On, w::Budgets::On), (c::Budgets::Off, w::Budgets::Off)] {
        let ask = c::Ask::SetBudgets(c::SetBudgets { budgets });
        let wire = translate::asks::ask(&ask, limits.wire()).expect("ask");
        assert_eq!(wire, w::Ask::SetBudgets(w::SetBudgets { budgets: wire_budgets.clone() }));
        assert_eq!(translate::store::restore_ask(wire, &limits), Ok(ask));

        let final_value = w::Final::Done(w::Done {
            outcome: w::Outcome::BudgetsSet(w::OutcomeBudgetsSet { budgets: wire_budgets.clone() }),
        });
        let mut bytes = Writer::new(skein_lib::length::usize_of(final_value.measure(limits.wire()).unwrap()));
        final_value.write(limits.wire(), &mut bytes).unwrap();
        let answer =
            w::KeyedAnswer::FinalAnswer(w::Owned { owner: w::Owner::Jig, version: w::VERSION, record: bytes.finish() });
        assert_eq!(
            translate::answers::answer(answer, &limits),
            Ok(c::Answer::Done(c::Outcome::BudgetsSet(c::OutcomeBudgetsSet { budgets })))
        );

        let mut me = fixtures::frame_record();
        me.budgets = wire_budgets;
        assert_eq!(translate::documents::frame(me, &limits).unwrap().budgets, budgets);
    }
}

#[test]
fn proposed_setting_read_round_trips_its_exact_proposal_key() {
    let client = c::ReadSetting {
        project: None,
        setting: c::Setting::Rules,
        revision: 0,
        proposal: Some(c::ProposalKey { proposer: c::Proposer::Party(73), number: 7 }),
    };
    let wire = t::wire_read_setting(&client);
    assert_eq!(e::restore_read_setting(&wire), client);
}

#[test]
fn project_charter_reads_and_documents_cross_the_client_wire() {
    const PROJECT: u32 = 3;
    const CHARTER: u32 = 2;
    const SET_REVISION: u64 = 4;
    let limits = fixtures::limits();
    let setting = c::Setting::Charter(c::SettingNumber { number: CHARTER });
    let project_charter = c::ProjectCharterDocument {
        name: b"implementer".as_slice().into(),
        revision: SET_REVISION,
        source: Box::from([0xff, 0x00]),
        settings: b"careful".as_slice().into(),
        instructions: fixtures::text("Read the spec.\n\nCheck résumé.".as_bytes()),
        parts: List::from_boxed(Box::new([
            c::CharterPart { on: 1, instructions: fixtures::text(b"First: read the brief.") },
            c::CharterPart { on: 2, instructions: fixtures::text(b"Question: check the spec.") },
        ])),
    };
    for project in [None, Some(PROJECT)] {
        let read = c::ReadSetting { setting, revision: 0, proposal: None, project };
        let bytes = t::wire_read_setting(&read).encode(limits.wire()).unwrap();
        let wire = w::ReadSetting::decode(limits.wire(), &mut Reader::new(&bytes)).unwrap();
        assert_eq!(e::restore_read_setting(&wire), read);

        let document = c::SettingDocument {
            overlay: None,
            setting,
            revision: 7,
            value: None,
            application: None,
            proposed: None,
            project: match project {
                Some(_) => Some(Box::new(project_charter.clone())),
                None => None,
            },
        };
        let bytes = e::wire_setting_document(&document, limits.wire()).unwrap().encode(limits.wire()).unwrap();
        let wire = w::SettingDocument::decode(limits.wire(), &mut Reader::new(&bytes)).unwrap();
        assert_eq!(t::restore_setting_document(&wire, &limits), Ok(document));
    }
}

#[test]
fn charter_documents_round_trip_through_the_contract() {
    let c::SettingValue::Charter(value) = values::settings_values().get(0).unwrap().clone() else {
        panic!("charter");
    };
    let wire = t::wire_charter(&value);
    assert_eq!(wire.parts.len(), 2);
    assert_eq!(wire.parts.get(0).unwrap().on, 1);
    assert_eq!(wire.parts.get(1).unwrap().instructions.as_ref(), "later part λ".as_bytes());
    assert_eq!(wire.documents.len(), 2);
    assert_eq!((&wire.documents.get(0).unwrap().heading), &None);
    assert_eq!(wire.documents.get(1).unwrap().heading.as_deref(), Some(b"Rules".as_slice()));
    let restored = t::restore_charter(&wire).unwrap();
    assert_eq!(restored, *value);
    assert_eq!(t::wire_charter(&restored), wire);
}

#[test]
fn charter_documents_and_parts_use_the_clients_row_and_name_bounds() {
    let base = fixtures::limits();
    let limits = Limits::new(jig_client_domain::Limits { rows: 2, segments: 2, text: 8, ..*base.client() }, 4).unwrap();
    let c::SettingValue::Charter(mut value) = values::settings_values().get(0).unwrap().clone() else {
        panic!("charter");
    };
    assert_eq!(limits.wire().charter_parts, 2);
    assert_eq!(limits.wire().charter_part_instructions, limits.wire().charter_instructions);
    assert_eq!(limits.wire().charter_documents, 2);
    assert_eq!(limits.wire().charter_document_name, 2);
    assert_eq!(limits.wire().charter_document_name_item, 8);
    let mut wire_limits = w::CEILINGS;
    for (count, accepted) in [(2, true), (1, false)] {
        wire_limits.charter_parts = count;
        assert_eq!(t::wire_charter(&value).encode(&wire_limits).is_ok(), accepted);
    }
    wire_limits.charter_parts = 2;
    let instructions = value.parts.get(0).unwrap().instructions.bytes().len();
    for (bytes, accepted) in [(instructions, true), (instructions - 1, false)] {
        wire_limits.charter_part_instructions = u32::try_from(bytes).unwrap();
        // The other part uses the same bound.
        value.parts.get_mut(1).unwrap().instructions = value.parts.get(0).unwrap().instructions.clone();
        assert_eq!(t::wire_charter(&value).encode(&wire_limits).is_ok(), accepted);
    }
    wire_limits.charter_part_instructions = w::CEILINGS.charter_part_instructions;
    wire_limits.charter_documents = 2;
    wire_limits.charter_document_name = 2;
    wire_limits.charter_document_name_item = 8;
    drop(t::wire_charter(&value));
    *value.documents.get_mut(0).unwrap().name.get_mut(0).unwrap() = Box::from(b"123456789".as_slice());
    assert_eq!(t::wire_charter(&value).encode(&wire_limits).unwrap_err().path, w::paths::CHARTER_DOCUMENT_NAME);
    *value.documents.get_mut(0).unwrap().name.get_mut(0).unwrap() = Box::from(b"resource".as_slice());
    wire_limits.charter_document_name = 1;
    assert_eq!(t::wire_charter(&value).encode(&wire_limits).unwrap_err().path, w::paths::CHARTER_DOCUMENT_NAME);
    wire_limits.charter_document_name = 2;
    wire_limits.charter_documents = 1;
    assert_eq!(t::wire_charter(&value).encode(&wire_limits).unwrap_err().path, w::paths::CHARTER_DOCUMENTS);
}

#[test]
fn application_items_and_states_round_trip_without_treating_bytes_as_text() {
    use jig_client_domain::contract as c;
    let limits = fixtures::limits();
    for edit in [
        c::SettingEdit::Set(c::SettingSet { value: c::SettingValue::Application(Box::new([0, 255, 128])) }),
        c::SettingEdit::Removed,
        c::SettingEdit::Reset,
    ] {
        let source = c::SettingItem { setting: c::Setting::Application { kind: 6, scope: 8, number: 2 }, edit };
        let wire = t::wire_setting_item(&source, limits.wire()).unwrap();
        assert_eq!(t::restore_setting_item(&wire, &limits), Ok(source));
    }
    for follows in [
        c::ApplicationFollows::Default,
        c::ApplicationFollows::Changed { revision: 3 },
        c::ApplicationFollows::Removed { revision: 4 },
    ] {
        let state = c::ApplicationState { follows, size: 17, charters: List::with_capacity(0) };
        let source = c::SettingLine {
            name: None,
            setting: c::Setting::Application { kind: 6, scope: 8, number: 2 },
            shown: None,
            follows: c::SettingFollows::Change,
            last: Some(4),
            application: Some(state),
        };
        let wire = e::wire_setting_line(&source);
        assert_eq!(t::restore_setting_line(&wire, &limits), Ok(source));
    }
}

#[test]
fn charter_phases_and_overlay_presence_cross_the_link() {
    let c::SettingValue::Charter(mut charter) = values::settings_values().get(0).unwrap().clone() else {
        panic!("charter fixture")
    };
    let named = |name| c::SettingModel { name: fixtures::text(name), ..charter.model.clone() };
    let subagents = List::from_boxed(Box::new([named(b"sub-agent".as_slice())]));
    let later = c::CharterLater {
        model: named(b"later-main"),
        alternatives: List::from_boxed(Box::new([named(b"later-alternative")])),
        subagents: None,
    };
    charter.subagents = Some(subagents.clone());
    charter.later = Some(later.clone());
    assert_eq!(t::restore_charter(&t::wire_charter(&charter)), Ok(*charter));

    let mut overlay = values::overlay();
    let later = c::CharterLater { subagents: Some(subagents.clone()), ..later };
    for subagents in [None, Some(None), Some(Some(subagents))] {
        for later in [None, Some(None), Some(Some(later.clone()))] {
            overlay.subagents = subagents.clone();
            overlay.later = later;
            assert_eq!(t::restore_overlay(&t::wire_overlay(&overlay)), Ok(overlay.clone()));
        }
    }
}

#[test]
fn overlays_round_trip_whole_and_obey_each_list_and_text_bound() {
    let overlay = values::overlay();
    let limits = Limits::new(jig_client_domain::Limits { rows: 2, ..*fixtures::limits().client() }, 4).unwrap();
    let mut wire_limits = *limits.wire();
    let wire = t::wire_overlay(&overlay);
    assert_eq!(t::restore_overlay(&wire), Ok(overlay.clone()));
    let mut bytes = Writer::new(
        usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    wire.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
    let bytes = bytes.finish();
    let value = c::SettingValue::Overlay(Box::new(overlay.clone()));
    let wire_value = t::wire_setting_value(&value, &wire_limits).unwrap();
    assert_eq!(t::restore_setting_value(&wire_value, &limits), Ok(value));
    for field in 0_u8..4 {
        for past in [false, true] {
            wire_limits = *limits.wire();
            let bound = match field {
                0 => (&mut wire_limits.overlay_parts, overlay.parts.len()),
                1 => (&mut wire_limits.overlay_documents_some, overlay.documents.as_ref().unwrap().len()),
                2 => (&mut wire_limits.overlay_alternatives_some, overlay.alternatives.as_ref().unwrap().len()),
                _ => {
                    (&mut wire_limits.overlay_instructions, u32::try_from(overlay.instructions.bytes().len()).unwrap())
                }
            };
            *bound.0 = bound.1 - u32::from(past);
            assert_eq!(t::wire_overlay(&overlay).encode(&wire_limits).is_ok(), !past, "encode field {field}");
            assert_eq!(
                w::Overlay::decode(&wire_limits, &mut Reader::new(&bytes)).is_ok(),
                !past,
                "decode field {field}"
            );
        }
    }
    let document = c::SettingDocument {
        project: None,
        overlay: Some(Box::new(overlay)),
        setting: c::Setting::Charter(c::SettingNumber { number: 2 }),
        revision: 3,
        value: None,
        application: None,
        proposed: None,
    };
    let wire = e::wire_setting_document(&document, limits.wire()).unwrap();
    assert_eq!(t::restore_setting_document(&wire, &limits), Ok(document));
    assert_eq!(t::restore_setting_follows(&w::SettingFollows::Overlay), c::SettingFollows::Overlay);
}

#[test]
fn limits_kind_and_each_override_cross_the_client_wire_without_loss() {
    let limits = fixtures::limits();
    let value = c::SettingValue::Limits(Box::new([
        c::Override { name: b"tasks.depth".as_slice().into(), value: 0, reason: b"zero is a figure".as_slice().into() },
        c::Override { name: b"tasks.tasks".as_slice().into(), value: u64::MAX, reason: "理由".as_bytes().into() },
    ]));
    let change = c::ChangeSettings {
        against: 7,
        running: c::Running::Stays,
        items: List::from_boxed(Box::new([c::SettingItem {
            setting: c::Setting::Limits,
            edit: c::SettingEdit::Set(c::SettingSet { value }),
        }])),
    };
    let wire = t::wire_change_settings(&change, limits.wire()).unwrap();
    let mut bytes = Writer::new(
        usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    wire.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
    let wire = w::ChangeSettings::decode(limits.wire(), &mut Reader::new(&bytes.finish())).unwrap();
    assert_eq!(t::restore_change_settings(&wire, &limits), Ok(change));
}

#[test]
fn workers_and_linked_refusals_keep_their_client_identity_and_values() {
    let limits = fixtures::limits();
    let setting = c::Setting::Worker(c::SettingNumber { number: 2 });
    let wire = t::wire_setting(&setting);
    assert_eq!(t::restore_setting(&wire), setting);
    for digest in [None, Some([9; 32])] {
        let value = c::SettingValue::Worker(Box::new(c::WorkerSetting {
            number: 2,
            name: b"w1".as_slice().into(),
            places: 4,
            digest,
            withdrawn: true,
        }));
        let wire = t::wire_setting_value(&value, limits.wire()).unwrap();
        let mut bytes = Writer::new(
            usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        wire.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
        let wire = w::SettingValue::decode(limits.receiving(), &mut Reader::new(&bytes.finish())).unwrap();
        assert_eq!(t::restore_setting_value(&wire, &limits).unwrap(), value);
    }
    let wire = w::Refusal::Malformed(w::RefusalMalformed {
        at: 1,
        why: w::Malformed::Settings(w::MalformedSettings {
            setting: wire,
            fault: w::SettingFault::Linked,
            detail: None,
        }),
    });
    assert_eq!(
        translate::answers::refusal(&wire, &limits).unwrap(),
        c::Refusal::Malformed {
            at: 1,
            why: c::Malformed::Settings(c::MalformedSettings { setting, fault: c::SettingFault::Linked, detail: None })
        }
    );
}
