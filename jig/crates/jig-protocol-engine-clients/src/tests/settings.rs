use super::fixtures as f;
use crate::translate::settings as translate;
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary::{documents as d, reads, settings as s};
use skein_lib::{List, Reader, Wall};

const PROJECT: u32 = 3;
const CHARTER: u32 = 2;

fn project_charter_read() -> w::Read {
    w::Read::Setting(w::ReadSetting {
        setting: w::Setting::Charter(w::SettingNumber { number: CHARTER }),
        revision: 0,
        proposal: None,
        project: Some(PROJECT),
    })
}

fn head() -> s::Head {
    s::Head { number: 6, against: 5, at: Wall::EPOCH, by: s::Decider::Release, proposal: None, moved: false }
}
fn settings() -> d::Settings {
    let mut held = List::with_capacity(1);
    held.push(d::HeldRevision { head: head(), holders: 2 }).unwrap();
    let mut settings = List::with_capacity(1);
    settings
        .push(d::SettingLine {
            name: None,
            setting: s::Setting::Template(1),
            shown: Some(d::Text { bytes: Box::from(b"chat".as_slice()), cut: false }),
            follows: d::Follows::Default,
            last: Some(6),
            application: None,
        })
        .unwrap();
    d::Settings { newest: 6, settings, held, pending: List::with_capacity(0) }
}
fn returned(answer: reads::Answer, request: w::Read) -> w::ReadValue {
    let mut exchange = f::read_exchange();
    let (owner, reply, _) = exchange.read(&request);
    exchange.release_read(reply, answer);
    let w::ReadAnswer::Value(value) = exchange.read_answer(owner) else { panic!("value answer") };
    w::ReadValue::decode(&f::wire(), &mut Reader::new(&value.record)).unwrap()
}
#[test]
fn settings_reads_enter_the_core_in_its_vocabulary() {
    for (request, expected) in [
        (w::Read::Settings, reads::Read::Settings),
        (
            w::Read::Setting(w::ReadSetting { project: None, setting: w::Setting::Rules, revision: 6, proposal: None }),
            reads::Read::Setting { project: None, setting: s::Setting::Rules, revision: 6, proposal: None },
        ),
        (
            project_charter_read(),
            reads::Read::Setting {
                setting: s::Setting::Charter(CHARTER),
                revision: 0,
                proposal: None,
                project: Some(PROJECT),
            },
        ),
        (w::Read::Revision(w::ReadRevision { number: 5 }), reads::Read::Revision { number: 5 }),
        (w::Read::Revisions(w::ReadRevisions { before: Some(5) }), reads::Read::Revisions { before: Some(5) }),
    ] {
        let mut exchange = f::read_exchange();
        let (_, _, actual) = exchange.read(&request);
        assert_eq!(actual, expected);
    }
}
#[test]
fn a_setting_answer_serves_the_whole_project_charter() {
    use jig_domain_core_vocabulary::CharterPart;
    use jig_domain_tasks::Reasons;
    const SET_REVISION: u64 = 4;
    const SETTINGS_REVISION: u32 = 7;
    const PART_WORDS: &[u8] = b"Read the spec.";
    let project = reads::ProjectCharterDocument {
        name: b"implementer".as_slice().into(),
        revision: SET_REVISION,
        source: Box::from([0xff, 0x00]),
        settings: b"careful".as_slice().into(),
        instructions: b"Work carefully.".as_slice().into(),
        parts: Box::new([CharterPart { on: Reasons::FIRST, instructions: PART_WORDS.into() }]),
    };
    let answer = reads::Answer::Setting(Box::new(reads::SettingDocument {
        overlay: None,
        setting: s::Setting::Charter(CHARTER),
        revision: SETTINGS_REVISION,
        value: None,
        application: None,
        proposed: None,
        project: Some(Box::new(project.clone())),
    }));
    let w::ReadValue::Setting(document) = returned(answer, project_charter_read()) else { panic!("setting reply") };
    assert_eq!(
        document.project,
        Some(w::ProjectCharterDocument {
            name: project.name,
            revision: SET_REVISION,
            source: project.source,
            settings: project.settings,
            instructions: project.instructions,
            parts: List::from_boxed(Box::new([w::CharterPart {
                on: Reasons::FIRST.0,
                instructions: PART_WORDS.into()
            }])),
        })
    );
}

#[test]
fn inventory_reads_and_watch_deliveries_carry_the_same_facts() {
    let document = settings();
    let expected = translate::document(&document).unwrap();
    assert_eq!(
        returned(
            reads::Answer::Document(Box::new(d::Document::Settings(Box::new(document.clone())))),
            w::Read::Settings
        ),
        w::ReadValue::Settings(expected.clone())
    );
    assert_eq!(
        crate::translate::watches::delivery(
            &d::Document::Settings(Box::new(document)),
            32,
            &f::models(),
            &List::with_capacity(0),
            &f::wire()
        )
        .unwrap(),
        w::DeliveryValue::Settings(expected)
    );
}
#[test]
fn settings_watch_subject_enters_the_core() {
    let event = crate::translate::watches::watch(skein_lib::Token::new(1), 2, w::Subject::Settings, 3).unwrap();
    let jig_domain_core_vocabulary::engine::party::In::Watch { subject, .. } = event else { panic!("watch") };
    assert_eq!(subject, d::Watched::Settings);
}
#[test]
fn forgotten_and_unknown_revision_answers_keep_their_distinction() {
    for (answer, expected) in [
        (reads::RevisionAnswer::Unknown, w::RevisionAnswer::Unknown),
        (
            reads::RevisionAnswer::Forgotten { oldest: 4 },
            w::RevisionAnswer::Forgotten(w::RevisionForgotten { oldest: 4 }),
        ),
    ] {
        assert_eq!(translate::revision(&answer, &f::models(), &f::wire()).unwrap(), expected);
    }
}
#[test]
fn the_inventory_at_profile_bounds_fits_one_wire_document() {
    // The standard profile has 8 charters, 16 templates and 8 policies plus rules.
    // Each map can name a whole set. Names belong to templates, up to 8192 bytes.
    const INVENTORY: u32 = 66;
    const NAMED: u32 = 32;
    const NAME_BYTES: usize = 8192;
    let mut document = settings();
    document.settings = List::with_capacity(INVENTORY);
    for number in 0..INVENTORY {
        document
            .settings
            .push(d::SettingLine {
                name: None,
                setting: s::Setting::Template(number),
                shown: if number < NAMED {
                    Some(d::Text { bytes: Box::from([b'x'; NAME_BYTES].as_slice()), cut: false })
                } else {
                    None
                },
                follows: d::Follows::Default,
                last: Some(6),
                application: None,
            })
            .unwrap();
    }
    let value = translate::document(&document).unwrap();
    assert!(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture") < w::CEILINGS.owned_record);
    assert!(document.settings.len() > w::CEILINGS.revisions_page_rows);
    let mut client = *f::client_limits().client();
    client.document_bytes = u64::from(w::CEILINGS.owned_record);
    client.text = u32::try_from(NAME_BYTES).unwrap();
    client.long_text = client.text;
    client.turn_text = client.text;
    client.turn_bytes = client.text;
    let limits = jig_client_protocol_link::Limits::new(client, 4).unwrap();
    let bytes = encoded_value(&w::ReadValue::Settings(value));
    let _value = jig_client_protocol_link::translate::reads::value(&bytes, &limits).unwrap();
}

fn authority() -> jig_domain_authority::Authority {
    use jig_domain_authority as a;
    a::Authority {
        tools: a::Tools(1),
        models: a::Models::ALL,
        grants: Box::new([]),
        delegation: a::Delegation { kinds: Box::new([a::Executor::Charter(1)]), tasks: 2, depth: 1 },
        budget: a::Budget { spend: 100, deadline: None },
        notes: a::Scopes(0),
        note_resources: Box::new([]),
    }
}
fn charter() -> jig_domain_core_vocabulary::Charter {
    use jig_domain_core_vocabulary as core;
    use skein_lib::Duration;
    core::Charter {
        name: None,
        parts: Box::new([
            jig_domain_core_vocabulary::CharterPart {
                on: jig_domain_tasks::Reasons::FIRST,
                instructions: b"first part".as_slice().into(),
            },
            jig_domain_core_vocabulary::CharterPart {
                on: jig_domain_tasks::Reasons::QUESTION.union(jig_domain_tasks::Reasons::NEWS),
                instructions: b"later part".as_slice().into(),
            },
        ]),
        rest: false,
        wake: jig_domain_tasks::WakePolicy::DEFAULT,
        documents: Box::new([
            core::Document {
                connector: 2,
                name: jig_domain_authority::Name {
                    segments: Box::new([Box::from(b"resource".as_slice()), Box::from(b"part".as_slice())]),
                },
                path: Box::from(b"guide.md".as_slice()),
                heading: None,
            },
            core::Document {
                connector: 3,
                name: jig_domain_authority::Name {
                    segments: Box::new([Box::from(b"another".as_slice()), Box::from(b"part".as_slice())]),
                },
                path: Box::from(b"rules.md".as_slice()),
                heading: Some(Box::from("Rules λ".as_bytes())),
            },
        ]),
        number: 1,
        hosts: jig_domain_fleet::Kinds::Both,
        spend: 100,
        policy: core::RunPolicy {
            instructions: Box::from("instructions λ".as_bytes()),
            waiting: Duration::from_secs(2),
            resume: true,
            turns: 4,
            time: Duration::from_secs(30),
            reserve_turns: 1,
            reserve_time: Duration::from_secs(5),
            model: core::Model {
                provider: 1,
                dialect: 3,
                endpoint: 4,
                program: Some(Box::from(b"program".as_slice())),
                name: Box::from(b"careful".as_slice()),
                cache_life_ms: 0,
                window: 8192,
                output: 1024,
                input_price: 1,
                cached_price: 2,
                cache_write_price: Some(3),
                output_price: 4,
                price_unit: 1000,
                efforts: Box::new([Box::from(b"high".as_slice())]),
                effort: Some(Box::from(b"high".as_slice())),
                speeds: Box::default(),
                speed: None,
            },
            alternatives: Box::new([]),
            subagents: None,
            later: None,
            inspect: true,
            modify: false,
            shell: true,
            agents: false,
            call_timeout: Duration::from_secs(1),
            tools: core::RunPolicy::EVERY_FAMILY,
        },
    }
}
fn values() -> [s::Value; 4] {
    use jig_domain_authority as a;
    [
        s::Value::Charter(Box::new(charter())),
        s::Value::Template(Box::new({
            let mut template = f::template();
            template.llm = Some(jig_domain_tasks::LlmChoice {
                account: Some(21),
                main: Some(jig_domain_tasks::ModelEffort { model: 0, effort: Some(1), speed: None }),
                subagents: Some(Box::new([])),
                later: Some(jig_domain_tasks::LlmLater {
                    main: Some(jig_domain_tasks::ModelEffort { model: 1, effort: None, speed: None }),
                    subagents: Some(Box::new([jig_domain_tasks::ModelEffort {
                        model: 0,
                        effort: Some(0),
                        speed: None,
                    }])),
                }),
            });
            template
        })),
        s::Value::Policy(Box::new(jig_domain_core_vocabulary::ConfiguredPolicy {
            name: None,
            policy: a::Policy {
                escalation_role: Some(1),
                ceiling: authority(),
                projections: Box::new([]),
                period_spend: 100,
                roles: Box::new([a::Role {
                    number: 1,
                    authority: authority(),
                    period_spend: 100,
                    requests: a::Requests::ALL,
                    decides: a::Proposals::ALL,
                }]),
                requirements: Box::new([]),
            },
            permissions: Box::new([jig_domain_people::PermissionRole { connector: 1, permission: 2, role: 1 }]),
            templates: Box::new([]),
        })),
        s::Value::Rules(Box::new(a::Rules {
            ceiling: authority(),
            period_spend: 100,
            minimum_run_spend: 1,
            maximum_run_spend: 100,
            implies: a::Implies::new(Box::new([]), 0).unwrap(),
            requirements: Box::new([]),
        })),
    ]
}
fn encoded_value(value: &w::ReadValue) -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(
        usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    value.write(&jig_client_protocol_wire::CEILINGS, &mut out).unwrap();
    out.finish()
}
#[test]
fn whole_setting_kinds_reach_the_clients_as_their_values() {
    use jig_client_domain::contract as c;
    let names = [s::Setting::Charter(1), s::Setting::Template(1), s::Setting::Policy(1), s::Setting::Rules];
    for (name, value) in names.into_iter().zip(values()) {
        let document = reads::SettingDocument {
            project: None,
            overlay: None,
            setting: name,
            revision: 6,
            value: Some(value),
            application: None,
            proposed: None,
        };
        let wire = translate::setting_document(&document, &f::models(), &w::CEILINGS).unwrap();
        let restored =
            jig_client_protocol_link::translate::settings::restore_setting_document(&wire, &f::client_limits())
                .unwrap();
        assert_eq!(restored.revision, 6);
        let client_value = restored.value.as_ref().unwrap();
        let wire_value =
            jig_client_protocol_link::translate::settings::wire_setting_value(client_value, &w::CEILINGS).unwrap();
        let row = w::SettingItem {
            setting: translate::name(name),
            edit: w::SettingEdit::Set(w::SettingSet { value: wire_value }),
        };
        let mut writer = skein_lib::Writer::new(skein_lib::length::usize_of(
            row.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
        ));
        row.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
        let items = translate::items(f::pieces(&[writer.finish()]), &f::models(), &w::CEILINGS).unwrap();
        assert_eq!(
            items.as_ref(),
            &[s::Item { setting: name, edit: s::Edit::Set(document.value.as_ref().unwrap().clone()) }]
        );
        match (document.value.as_ref().unwrap(), restored.value.unwrap()) {
            (s::Value::Charter(source), c::SettingValue::Charter(value)) => {
                assert_eq!(value.instructions.bytes(), source.policy.instructions.as_ref());
                assert_eq!(value.model.name.bytes(), source.policy.model.name.as_ref());
                assert_eq!(value.hosts, c::SettingHosts::Both);
            }
            (s::Value::Template(source), c::SettingValue::Template(value)) => {
                assert_eq!(value.shown.bytes.bytes(), source.shown.as_ref());
            }
            (s::Value::Policy(source), c::SettingValue::Policy(value)) => {
                assert_eq!(value.roles.len(), u32::try_from(source.policy.roles.len()).unwrap());
                assert_eq!(value.permissions.get(0).unwrap().permission, 2);
            }
            (s::Value::Rules(source), c::SettingValue::Rules(value)) => {
                assert_eq!(value.maximum_run_spend, source.maximum_run_spend);
            }
            _ => panic!("setting kind survives translation"),
        }
    }
}
#[test]
fn revision_values_past_the_single_read_budget_name_their_encoded_size() {
    use jig_client_domain::contract as c;
    let source = s::Value::Charter(Box::new(charter()));
    let bytes = u64::from(
        translate::value(&source, &f::models(), &w::CEILINGS)
            .unwrap()
            .measure(&jig_client_protocol_wire::CEILINGS)
            .expect("bounded fixture"),
    );
    let revision = s::Revision {
        applications: Box::default(),
        head: head(),
        items: Box::new([
            s::RevisionItem {
                setting: s::Setting::Charter(1),
                edit: s::Edit::Set(source),
                replaced: s::Replaced::NotOffered,
            },
            s::RevisionItem {
                setting: s::Setting::Template(2),
                edit: s::Edit::Removed,
                replaced: s::Replaced::NotOffered,
            },
            s::RevisionItem { setting: s::Setting::Policy(3), edit: s::Edit::Reset, replaced: s::Replaced::NotOffered },
        ]),
    };
    for (budget, large) in [(bytes, false), (bytes - 1, true)] {
        let answer = reads::RevisionAnswer::Revision { revision: revision.clone(), value_bytes: budget };
        let wire = translate::revision(&answer, &f::models(), &w::CEILINGS).unwrap();
        let restored =
            jig_client_protocol_link::translate::settings::restore_revision_answer(&wire, &f::client_limits()).unwrap();
        let c::RevisionAnswer::Revision(document) = restored else { panic!("revision") };
        assert_eq!(document.head.number, 6);
        assert_eq!(document.items.len(), 3);
        assert_eq!(document.items.get(1).unwrap().edit, c::RevisionEdit::Removed);
        assert_eq!(document.items.get(2).unwrap().edit, c::RevisionEdit::Reset);
        match &document.items.get(0).unwrap().edit {
            c::RevisionEdit::TooLarge(value) => {
                assert!(large);
                assert_eq!(value.bytes, bytes);
            }
            c::RevisionEdit::Set(_) => assert!(!large),
            c::RevisionEdit::Application(_) | c::RevisionEdit::Removed | c::RevisionEdit::Reset => {
                panic!("set or size")
            }
        }
    }
}
#[test]
fn revision_page_heads_and_cursors_reach_the_client_without_values() {
    use jig_client_domain::contract as c;
    let mut items = List::with_capacity(1);
    items.push(reads::RevisionItemHead { setting: s::Setting::Rules, edit: reads::RevisionEdit::Set }).unwrap();
    let mut rows = List::with_capacity(1);
    rows.push(reads::RevisionRow { head: head(), items, more: 3 }).unwrap();
    let page = reads::RevisionsPage { rows, next: Some(6), forgotten: false };
    let wire = translate::revisions(&page);
    let bytes = encoded_value(&w::ReadValue::Revisions(wire));
    let client = jig_client_protocol_link::translate::reads::value(&bytes, &f::client_limits()).unwrap();
    let c::ReadValue::Revisions(page) = client else { panic!("revision page") };
    assert_eq!(page.next, Some(6));
    assert_eq!(page.rows.get(0).unwrap().more, 3);
    assert_eq!(page.rows.get(0).unwrap().items.get(0).unwrap().edit, c::RevisionItemEdit::Set);
}

#[test]
fn review_values_hold_at_the_document_bound_and_give_the_size_one_past_it() {
    let mut limits = f::wire();
    limits.owned_record = w::CEILINGS.owned_record;
    for value in values() {
        let setting = match &value {
            s::Value::Overlay(_) => s::Setting::Charter(1),
            s::Value::Charter(value) => s::Setting::Charter(value.number),
            s::Value::Template(value) => s::Setting::Template(value.number),
            s::Value::Policy(_) => s::Setting::Policy(1),
            s::Value::Worker(value) => s::Setting::Worker(value.number),
            s::Value::Provider(value) => s::Setting::Provider(value.provider.number),
            s::Value::Model(value) => s::Setting::Model(value.number),
            s::Value::Limits(_) => s::Setting::Limits,
            s::Value::Rules(_) => s::Setting::Rules,
            s::Value::Application(_) => s::Setting::Application { kind: 1, scope: 0, number: 1 },
        };
        let bytes = u64::from(
            translate::value(&value, &f::models(), &limits)
                .expect("whole value")
                .measure(&jig_client_protocol_wire::CEILINGS)
                .expect("bounded fixture"),
        );
        for (bound, too_large) in [(bytes, false), (bytes - 1, true)] {
            let mut items = List::with_capacity(1);
            items
                .push(d::ReviewItem {
                    application: None,
                    setting,
                    edit: reads::RevisionEdit::Set,
                    now: Some(value.clone()),
                    origin: Some((false, 1)),
                    would_be: Some(value.clone()),
                })
                .expect("review item");
            let review = d::SettingsReview { key: None, newest: 1, items, value_bytes: bound };
            let wire = translate::review(&review, &f::models(), &limits).expect("review");
            let mut input = Reader::new(wire.items.as_ref());
            let piece = skein_codec::piece::split(&mut input).expect("frame").expect("review item");
            let row = w::ReviewItem::decode(&limits, &mut Reader::new(&piece)).expect("typed item");
            for shown in [(&row.now), (&row.would_be)] {
                if too_large {
                    let w::ReviewValue::TooLarge(size) = shown else { panic!("size instead of a value") };
                    assert_eq!(size.bytes, bytes);
                } else {
                    let w::ReviewValue::Value(_) = shown else { panic!("whole review value within its bound") };
                }
            }
        }
    }
}

#[test]
fn settings_decisions_translate_the_revision_and_stale_newest_without_changing_rejection_words() {
    use jig_domain_tasks as t;
    for (outcome, expected) in [
        (
            t::SettingsOutcome::Accepted { revision: 7 },
            w::SettingsOutcome::Accepted(w::SettingsAccepted { revision: 7 }),
        ),
        (t::SettingsOutcome::Rejected, w::SettingsOutcome::Rejected),
        (t::SettingsOutcome::Stale { newest: 9 }, w::SettingsOutcome::Stale(w::SettingsStale { newest: 9 })),
    ] {
        let word = t::Word {
            forced: false,
            number: 43,
            from: t::Party::Person(1),
            kind: t::MessageKind::SettingsDecision { proposal: 41, outcome },
            words: b"review reason".as_slice().into(),
            at: Wall::EPOCH,
            hits: 1,
            eligible: true,
            each: false,
            passed: None,
        };
        let value = crate::translate::objects::question_answer::word(&word).unwrap();
        let w::MessageKind::SettingsDecision(kind) = &value.kind else { panic!("settings decision") };
        assert_eq!(kind.proposal, 41);
        assert_eq!((&kind.outcome), &expected);
        assert_eq!(value.words.as_ref(), b"review reason");
    }
}

#[test]
fn a_clients_charter_change_keeps_its_wake_policy() {
    use jig_domain_tasks::{ResultsWake, WakePolicy, WakeRule};
    use skein_lib::Duration;
    // C7's coordinator wakes for each result and paces news at 30 minutes.
    let expected = WakePolicy {
        news: WakeRule::Paced { span: Duration::from_secs(30 * 60) },
        results: ResultsWake::Each,
        ..WakePolicy::DEFAULT
    };
    let mut source = charter();
    source.wake = expected;
    source.rest = true;
    let value = translate::value(&s::Value::Charter(Box::new(source)), &f::models(), &w::CEILINGS).unwrap();
    let client =
        jig_client_protocol_link::translate::settings::restore_setting_value(&value, &f::client_limits()).unwrap();
    let value = jig_client_protocol_link::translate::settings::wire_setting_value(&client, &w::CEILINGS).unwrap();
    let wire = w::SettingItem {
        setting: w::Setting::Charter(w::SettingNumber { number: 1 }),
        edit: w::SettingEdit::Set(w::SettingSet { value }),
    };
    let mut writer = skein_lib::Writer::new(skein_lib::length::usize_of(
        wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    wire.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    let items = translate::items(f::pieces(&[writer.finish()]), &f::models(), &w::CEILINGS).unwrap();
    let s::Edit::Set(s::Value::Charter(charter)) = &items[0].edit else { panic!("charter change") };
    assert_eq!(charter.wake, expected);
    assert!(charter.rest);
}

#[test]
fn charter_documents_round_trip_from_core_through_wire() {
    let source = s::Value::Charter(Box::new(charter()));
    let wire = translate::value(&source, &f::models(), &w::CEILINGS).unwrap();
    let row = w::SettingItem {
        setting: translate::name(s::Setting::Charter(1)),
        edit: w::SettingEdit::Set(w::SettingSet { value: wire }),
    };
    let mut writer = skein_lib::Writer::new(skein_lib::length::usize_of(
        row.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    row.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    let items = translate::items(f::pieces(&[writer.finish()]), &f::models(), &w::CEILINGS).unwrap();
    assert_eq!(items.as_ref(), &[s::Item { setting: s::Setting::Charter(1), edit: s::Edit::Set(source) }]);
}

#[test]
fn change_settings_keeps_the_charter_documents() {
    let mut source = jig_client_test_records::settings::settings_change();
    let charter_item = source.items.get(0).unwrap().clone();
    source.items = List::with_capacity(1);
    source.items.push(charter_item).unwrap();
    let wire = jig_client_protocol_link::translate::settings::wire_change_settings(&source, &w::CEILINGS).unwrap();
    let change = translate::change(wire, &f::models(), &w::CEILINGS).unwrap();
    let jig_client_domain::contract::SettingEdit::Set(value) = &source.items.get(0).unwrap().edit else {
        panic!("charter set");
    };
    let expected =
        jig_client_protocol_link::translate::settings::wire_setting_value(&value.value, &w::CEILINGS).unwrap();
    let s::Edit::Set(value) = &change.items[0].edit else { panic!("charter set") };
    assert_eq!(translate::value(value, &f::models(), &w::CEILINGS).unwrap(), expected);
    let s::Value::Charter(value) = value else { panic!("charter") };
    assert_eq!(value.parts.len(), 2);
    assert_eq!(value.parts[0].on, jig_domain_tasks::Reasons::FIRST);
    assert_eq!(value.parts[1].on, jig_domain_tasks::Reasons::QUESTION.union(jig_domain_tasks::Reasons::NEWS));
    assert_eq!(value.parts[1].instructions.as_ref(), "later part λ".as_bytes());
    assert_eq!(value.documents.len(), 2);
    assert_eq!(value.documents[0].heading, None);
    assert_eq!(value.documents[1].heading.as_deref(), Some(b"Rules".as_slice()));
}

#[test]
fn application_documents_reads_revisions_and_reviews_carry_metadata_only() {
    use jig_client_domain::contract as c;
    use jig_client_protocol_link::translate::{settings as link, settings_proposals as proposals};
    use s::application::{Follows, RevisionRecorded, SizedEdit, State};
    let limits = w::CEILINGS;
    let client_limits = f::client_limits();
    let mut settings = List::with_capacity(2);
    for (number, follows, last) in [(1, Follows::Default, None), (2, Follows::Changed { revision: 5 }, Some(5))] {
        settings
            .push(d::SettingLine {
                name: None,
                setting: s::Setting::Application { kind: 7, scope: 0, number },
                shown: None,
                follows: if last.is_some() { d::Follows::Change } else { d::Follows::Default },
                last,
                application: Some(State { follows, size: 23, charters: Box::new([1, 3]) }),
            })
            .unwrap();
    }
    let source = d::Settings { newest: 6, settings, held: List::with_capacity(0), pending: List::with_capacity(0) };
    let document = translate::document(&source).unwrap();
    let document = link::restore_settings_document(&document, &client_limits).unwrap();
    for (number, line) in (1..).zip(&document.settings) {
        assert_eq!(line.setting, c::Setting::Application { kind: 7, scope: 0, number });
        assert!(line.shown.is_none());
        let state = line.application.as_ref().unwrap();
        assert_eq!(state.size, 23);
        assert_eq!(state.charters.as_slice(), &[1, 3]);
    }
    let setting = s::Setting::Application { kind: 7, scope: 0, number: 2 };
    let state = State { follows: Follows::Removed { revision: 6 }, size: 0, charters: Box::new([]) };
    let read = reads::SettingDocument {
        project: None,
        overlay: None,
        setting,
        revision: 6,
        value: None,
        application: Some(state.clone()),
        proposed: Some(SizedEdit::Reset),
    };
    let read = translate::setting_document(&read, &[], &limits).unwrap();
    let read = link::restore_setting_document(&read, &client_limits).unwrap();
    assert!(read.value.is_none());
    assert_eq!(read.application.as_ref().unwrap().follows, c::ApplicationFollows::Removed { revision: 6 });
    assert_eq!(read.proposed, Some(c::SizedEdit::Reset));
    for (edit, expected) in [
        (SizedEdit::Set { size: 97 }, c::SizedEdit::Set { size: 97 }),
        (SizedEdit::Remove, c::SizedEdit::Remove),
        (SizedEdit::Reset, c::SizedEdit::Reset),
    ] {
        let revision = reads::RevisionAnswer::Revision {
            revision: s::Revision {
                head: head(),
                items: Box::new([]),
                applications: Box::new([RevisionRecorded {
                    kind: 7,
                    scope: 0,
                    number: 2,
                    edit: edit.clone(),
                    replaced: s::application::Replaced::NotOffered,
                }]),
            },
            value_bytes: 0,
        };
        let revision = translate::revision(&revision, &[], &limits).unwrap();
        let c::RevisionAnswer::Revision(revision) = link::restore_revision_answer(&revision, &client_limits).unwrap()
        else {
            panic!("revision")
        };
        assert_eq!(revision.items.len(), 1);
        assert_eq!(revision.items.get(0).unwrap().edit, c::RevisionEdit::Application(expected.clone()));
        let mut items = List::with_capacity(1);
        items
            .push(d::ReviewItem {
                setting,
                edit: reads::RevisionEdit::Reset,
                now: None,
                origin: None,
                would_be: None,
                application: Some(d::ApplicationReview { edit, now: Some(state.clone()) }),
            })
            .unwrap();
        let review = translate::review(
            &d::SettingsReview { key: Some(u64::MAX), newest: 6, items, value_bytes: 0 },
            &[],
            &limits,
        )
        .unwrap();
        let review = proposals::restore_settings_review(&review, &client_limits).unwrap();
        assert_eq!(review.key, Some(u64::MAX));
        let item = review.items.get(0).unwrap();
        assert_eq!(item.now, c::ReviewValue::None);
        assert_eq!(item.would_be, c::ReviewValue::None);
        let application = item.application.as_ref().unwrap();
        assert_eq!(application.edit, expected);
        assert_eq!(application.now.as_ref().unwrap().size, 0);
    }
}

#[test]
fn a_charters_tools_round_trip_from_core_through_wire() {
    let mut charter = charter();
    charter.policy.tools = jig_domain_tasks::Tools(1536);
    let source = s::Value::Charter(Box::new(charter));
    let wire = translate::value(&source, &f::models(), &w::CEILINGS).unwrap();
    let w::SettingValue::Charter(value) = &wire else { panic!("charter") };
    assert_eq!(value.tools, 1536);
    let client =
        jig_client_protocol_link::translate::settings::restore_setting_value(&wire, &f::client_limits()).unwrap();
    let jig_client_domain::contract::SettingValue::Charter(value) = &client else { panic!("charter") };
    assert_eq!(value.tools, 1536);
    let wire = jig_client_protocol_link::translate::settings::wire_setting_value(&client, &w::CEILINGS).unwrap();
    let row = w::SettingItem {
        setting: translate::name(s::Setting::Charter(1)),
        edit: w::SettingEdit::Set(w::SettingSet { value: wire }),
    };
    let mut writer = skein_lib::Writer::new(skein_lib::length::usize_of(
        row.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    row.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    let items = translate::items(f::pieces(&[writer.finish()]), &f::models(), &w::CEILINGS).unwrap();
    assert_eq!(items.as_ref(), &[s::Item { setting: s::Setting::Charter(1), edit: s::Edit::Set(source) }]);
}

#[test]
fn charter_phases_and_overlay_presence_round_trip_from_the_core() {
    use jig_client_domain::contract as c;
    use jig_client_protocol_link::translate::settings as client;
    use jig_domain_core_vocabulary::{CharterLater, Model};

    let limits = f::wire();
    let models = f::models();
    let client_limits = f::client_limits();
    let round_trip = |source: s::Value| {
        let wire = translate::value(&source, &models, &limits).unwrap();
        let bytes = wire.encode(&limits).unwrap();
        let wire = w::SettingValue::decode(&limits, &mut Reader::new(&bytes)).unwrap();
        let restored = client::restore_setting_value(&wire, &client_limits).unwrap();
        let request = c::ChangeSettings {
            against: 1,
            items: List::from_boxed(Box::new([c::SettingItem {
                setting: c::Setting::Charter(c::SettingNumber { number: 1 }),
                edit: c::SettingEdit::Set(c::SettingSet { value: restored }),
            }])),
            running: c::Running::Stays,
        };
        let change = client::wire_change_settings(&request, &limits).unwrap();
        let change = translate::change(change, &models, &limits).unwrap();
        assert_eq!(change.items.as_ref(), &[s::Item { setting: s::Setting::Charter(1), edit: s::Edit::Set(source) }]);
    };

    let mut charter = charter();
    let named = |name: &[u8]| Model { name: name.into(), ..charter.policy.model.clone() };
    let subagents: Box<[Model]> = Box::new([named(b"sub-agent")]);
    let later = CharterLater {
        model: named(b"later-main"),
        alternatives: Box::new([named(b"later-alternative")]),
        subagents: None,
    };
    charter.policy.subagents = Some(subagents.clone());
    charter.policy.later = Some(Box::new(later.clone()));
    round_trip(s::Value::Charter(Box::new(charter)));

    let later = Box::new(CharterLater { subagents: Some(subagents.clone()), ..later });
    for subagents in [None, Some(None), Some(Some(subagents))] {
        for later in [None, Some(None), Some(Some(later.clone()))] {
            round_trip(s::Value::Overlay(Box::new(s::Overlay {
                subagents: subagents.clone(),
                later,
                ..s::Overlay::empty()
            })));
        }
    }
}

#[test]
fn a_model_setting_round_trips_whole_in_both_directions() {
    let source = s::CatalogueModel {
        first_read: None,
        number: 9,
        model: charter().policy.model,
        shown: Some(b"Shown model".as_slice().into()),
        description: Some(b"Whole description".as_slice().into()),
        picker: true,
        withdrawn: true,
        source: s::ModelSource::Person,
        estimated: true,
    };
    let source = s::Value::Model(Box::new(source));
    let wire = translate::value(&source, &f::models(), &w::CEILINGS).unwrap();
    let mut encoded = skein_lib::Writer::new(
        usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    wire.write(&jig_client_protocol_wire::CEILINGS, &mut encoded).unwrap();
    let wire = w::SettingValue::decode(&w::CEILINGS, &mut Reader::new(&encoded.finish())).unwrap();
    let client =
        jig_client_protocol_link::translate::settings::restore_setting_value(&wire, &f::client_limits()).unwrap();
    let wire = jig_client_protocol_link::translate::settings::wire_setting_value(&client, &w::CEILINGS).unwrap();
    let item = w::SettingItem {
        setting: w::Setting::Model(w::SettingNumber { number: 9 }),
        edit: w::SettingEdit::Set(w::SettingSet { value: wire }),
    };
    let mut encoded = skein_lib::Writer::new(
        usize::try_from(item.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    item.write(&jig_client_protocol_wire::CEILINGS, &mut encoded).unwrap();
    let items = translate::items(f::pieces(&[encoded.finish()]), &f::models(), &w::CEILINGS).unwrap();
    assert_eq!(items.as_ref(), &[s::Item { setting: s::Setting::Model(9), edit: s::Edit::Set(source.clone()) }]);
    let revision = s::Revision {
        head: s::Head { by: s::Decider::List { provider: u32::MAX }, ..head() },
        applications: Box::default(),
        items: Box::new([s::RevisionItem {
            setting: s::Setting::Model(9),
            edit: s::Edit::Set(source),
            replaced: s::Replaced::NotOffered,
        }]),
    };
    let wire = translate::revision(
        &reads::RevisionAnswer::Revision { revision, value_bytes: u64::MAX },
        &f::models(),
        &w::CEILINGS,
    )
    .unwrap();
    let mut encoded = skein_lib::Writer::new(
        usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    wire.write(&jig_client_protocol_wire::CEILINGS, &mut encoded).unwrap();
    let wire = w::RevisionAnswer::decode(&w::CEILINGS, &mut Reader::new(&encoded.finish())).unwrap();
    let restored =
        jig_client_protocol_link::translate::settings::restore_revision_answer(&wire, &f::client_limits()).unwrap();
    let jig_client_domain::contract::RevisionAnswer::Revision(document) = restored else { panic!("whole revision") };
    assert_eq!(document.head.by, jig_client_domain::contract::RevisionDecider::List { provider: u32::MAX });
    assert_eq!(document.items.len(), 1);
    assert_eq!(
        document.items.get(0).unwrap().edit,
        jig_client_domain::contract::RevisionEdit::Set(jig_client_domain::contract::SettingSet { value: client })
    );
}

#[test]
fn client_reason_names_follow_the_cores_bit_order() {
    assert_eq!(jig_client_domain::REASON_NAMES.len(), jig_domain_tasks::REASON_NAMES.len());
    for (client, core) in jig_client_domain::REASON_NAMES.into_iter().zip(jig_domain_tasks::REASON_NAMES) {
        assert_eq!(client.as_bytes(), core);
    }
}

#[test]
fn overlays_cross_engine_changes_and_setting_reads_without_losing_presence() {
    use jig_client_domain::contract as c;
    use jig_client_protocol_link::translate::settings as client;
    let source = jig_client_test_records::settings::overlay();
    let mut items = List::with_capacity(1);
    items
        .push(c::SettingItem {
            setting: c::Setting::Charter(c::SettingNumber { number: 2 }),
            edit: c::SettingEdit::Set(c::SettingSet { value: c::SettingValue::Overlay(Box::new(source.clone())) }),
        })
        .unwrap();
    let request = c::ChangeSettings { against: 1, items, running: c::Running::Stays };
    let wire = client::wire_change_settings(&request, &w::CEILINGS).unwrap();
    let change = translate::change(wire, &f::models(), &w::CEILINGS).unwrap();
    let s::Edit::Set(value) = &change.items[0].edit else { panic!("overlay set") };
    let returned = translate::value(value, &f::models(), &w::CEILINGS).unwrap();
    assert_eq!(
        client::restore_setting_value(&returned, &f::client_limits()).unwrap(),
        c::SettingValue::Overlay(Box::new(source.clone()))
    );
    let s::Value::Overlay(overlay) = value else { panic!("overlay preserved") };
    let document = reads::SettingDocument {
        project: None,
        overlay: Some(overlay.clone()),
        setting: s::Setting::Charter(2),
        revision: 2,
        value: Some(s::Value::Charter(Box::new(charter()))),
        application: None,
        proposed: None,
    };
    let wire = translate::setting_document(&document, &f::models(), &w::CEILINGS).unwrap();
    let restored = client::restore_setting_document(&wire, &f::client_limits()).unwrap();
    assert_eq!(restored.overlay.as_deref(), Some(&source));
}

#[test]
fn worker_settings_and_linked_facts_cross_client_wire() {
    use jig_client_domain::contract as c;
    use jig_client_protocol_link::translate::settings as client;
    assert_eq!(jig_client_protocol_wire::VERSION, 44);
    for digest in [None, Some([9; 32])] {
        let source = s::Value::Worker(Box::new(s::WorkerSetting {
            number: 2,
            name: b"w1".as_slice().into(),
            places: 4,
            digest,
            withdrawn: false,
        }));
        let wire = translate::value(&source, &f::models(), &w::CEILINGS).unwrap();
        let mut bytes = skein_lib::Writer::new(
            usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        wire.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
        let wire = w::SettingValue::decode(&w::CEILINGS, &mut Reader::new(&bytes.finish())).unwrap();
        let restored = client::restore_setting_value(&wire, &f::client_limits()).unwrap();
        let value = client::wire_setting_value(&restored, &w::CEILINGS).unwrap();
        let item = w::SettingItem {
            setting: translate::name(s::Setting::Worker(2)),
            edit: w::SettingEdit::Set(w::SettingSet { value }),
        };
        let mut bytes = skein_lib::Writer::new(
            usize::try_from(item.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        item.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
        assert_eq!(
            translate::items(f::pieces(&[bytes.finish()]), &f::models(), &w::CEILINGS).unwrap().as_ref(),
            &[s::Item { setting: s::Setting::Worker(2), edit: s::Edit::Set(source) }]
        );
    }
    let refusal = crate::translate::refusals::refusal(
        jig_domain_people::Refusal::NotWellFormed {
            at: 3,
            why: jig_domain_people::Malformed::Settings {
                setting: s::Setting::Worker(2),
                fault: s::Fault::Linked,
                detail: None,
            },
        },
        &w::CEILINGS,
    )
    .unwrap();
    let w::Refusal::Malformed(refusal) = refusal else { panic!("malformed") };
    let w::Malformed::Settings(facts) = &refusal.why else { panic!("settings") };
    assert_eq!((&facts.fault), &w::SettingFault::Linked);
    let mut source = f::deployment_document();
    source.worker_settings = List::from_boxed(Box::new([d::WorkerState {
        pause: jig_domain_link::PauseState::Taking,
        number: 2,
        name: b"w1".as_slice().into(),
        places: 4,
        digest: Some([9; 32]),
        withdrawn: true,
        linked: true,
        since: Some(Wall::from_nanos(123)),
    }]));
    let wire = crate::translate::deployment::document(&source, &w::CEILINGS).unwrap();
    let client = jig_client_protocol_link::translate::documents::deployment(wire, &f::client_limits()).unwrap();
    assert_eq!(
        client.worker_settings.as_slice(),
        &[c::WorkerState {
            pause: c::WorkerPause::Taking,
            number: 2,
            name: b"w1".as_slice().into(),
            places: 4,
            digest: Some([9; 32]),
            withdrawn: true,
            linked: true,
            since: Some(Wall::from_nanos(123))
        }]
    );
}

#[test]
fn provider_program_count_refuses_at_the_provider_setting_path() {
    let mut limits = f::wire();
    limits.provider_programs = 0;
    let value = s::Value::Provider(Box::new(s::ProviderSetting {
        provider: s::Provider {
            name: Box::from(b"models".as_slice()),
            number: 1,
            endpoint: None,
            direct: None,
            list: None,
            signed_in_plan: false,
            manage_usage: None,
            sign_in: None,
            keys: false,
            programs: Box::new([Box::from(b"agent".as_slice())]),
        },
        endpoints: Box::new([]),
        withdrawn: false,
    }));
    let problem = w::paths::PROVIDER_SETTING_ENDPOINTS.problem(skein_codec::Reason::Bound);
    assert_eq!(translate::value(&value, &[], &limits).unwrap_err(), problem);
    let document = reads::SettingDocument {
        project: None,
        setting: s::Setting::Provider(1),
        revision: 1,
        value: Some(value),
        overlay: None,
        application: None,
        proposed: None,
    };
    assert_eq!(translate::setting_document(&document, &[], &limits).unwrap_err(), problem);
    limits.provider_programs = 1;
    let record = translate::setting_document(&document, &[], &limits).unwrap();
    record.measure(&limits).expect("one program fits the program count");
}
