//! Settings requests, reads and the watch reach the core.
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_engine_clients_kit::fixtures::{self, Peer};
use skein_lib::{Reader, Writer};
macro_rules! encoded {
    ($value:expr) => {{
        let value = $value;
        let mut out = Writer::new(skein_lib::length::usize_of(
            value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
        ));
        value.write(&jig_client_protocol_wire::CEILINGS, &mut out).expect("measured fixture");
        out.finish()
    }};
}
#[test]
fn settings_requests_reach_the_core_and_keep_its_stale_fact() {
    let limits = fixtures::limits().wire;
    let mut peer = Peer::started(&fixtures::settings());
    let bearer = fixtures::signed_in(&mut peer);
    let ask = w::Ask::ChangeSettings(w::ChangeSettings { against: 4, items: Box::new([]), running: w::Running::Stays });
    let keyed = w::Keyed {
        key: [7; 16],
        owner: w::Owner::Jig,
        version: jig_client_protocol_wire::VERSION,
        request: encoded!(&ask),
        value: None,
    };
    let socket = peer.post(b"/jig/v1/request", encoded!(&keyed), Some(&bearer));
    let Some(jig_domain_core::engine::party::In::Act {
        act,
        carrying: Some(jig_domain_core::Carrying::Settings(change)),
        ..
    }) = peer.take_party()
    else {
        panic!("settings ingress")
    };
    let jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in, key, .. } = act.by else {
        panic!("settings ingress")
    };
    let [jig_domain_contract::ops::Op::ChangeSettings { digest, .. }] = act.ops.as_slice() else {
        panic!("settings ingress")
    };
    let digest = *digest;
    assert_eq!(sign_in, fixtures::FIRST_SIGN_IN);
    assert_eq!(key, [7; 16]);
    assert_eq!(digest, skein_lib::sha256::digest(&encoded!(&ask)));
    assert_eq!(change.against, 4);
    assert!(change.items.is_empty());
    assert_eq!(peer.answered(socket), None);
    peer.answer_request(
        reply_to,
        jig_domain_people::Reply::Outcome(jig_domain_people::Outcome::refused(jig_domain_people::Refusal::Stale {
            newest: 5,
        })),
    );
    let answer =
        w::KeyedAnswer::decode(&limits, &mut Reader::new(peer.answered(socket).expect("answer"))).expect("wire answer");
    let w::KeyedAnswer::FinalAnswer(owned) = answer else { panic!("final answer") };
    let final_value = w::Final::decode(&limits, &mut Reader::new(owned.record.as_ref())).expect("final");
    let w::Final::Refused(refused) = final_value else { panic!("stale refusal") };
    let w::Refusal::Stale(value) = &refused.refusal else { panic!("stale fact") };
    assert_eq!(value.newest, 5);
}

#[test]
fn client_changes_can_clear_the_default_later_phase_and_set_subagents() {
    use jig_client::{Answered, Ask, Asker, Handle, Key, Outcome, Readable, Readout, contract as c};
    use jig_client_protocol_world::{client::Story, fixtures::SEED};
    use skein_lib::{Duration, List};

    const WAIT: Duration = Duration::from_secs(1);
    const SETTING: c::Setting = c::Setting::Charter(c::SettingNumber { number: 1 });
    let mut story = Story::live_deployment_with(SEED, |config, limits| {
        limits.engine.run_bytes = 1024;
        let policy = &mut config.core.defaults.charters[0].policy;
        policy.later = Some(Box::new(jig_domain_contract::settings::CharterLater {
            model: policy.model.clone(),
            alternatives: Box::default(),
            subagents: None,
        }));
    });
    let read = |story: &mut Story, number, revision| {
        let handle = Handle { asker: Asker::JIG, number };
        story.read(
            handle,
            Readable::Jig(c::Read::Setting(c::ReadSetting {
                setting: SETTING,
                revision,
                proposal: None,
                project: None,
            })),
        );
        assert!(story.run_until(|s| !s.pages(handle).is_empty(), WAIT));
        let answer = story.pages(handle).pop();
        let Some(Readout::Jig(c::ReadResult::Value(c::ReadValue::Setting(document)))) = answer else {
            panic!("current charter document: {answer:?}")
        };
        let Some(c::SettingValue::Charter(charter)) = document.value else { panic!("current charter") };
        assert_eq!(document.revision, revision);
        charter
    };
    let change = |story: &mut Story, number, against, value| {
        let key = Key { asker: Asker::JIG, number };
        story.send(
            key,
            Ask::Jig(Box::new(c::Ask::ChangeSettings(c::ChangeSettings {
                against,
                items: List::from_boxed(Box::new([c::SettingItem {
                    setting: SETTING,
                    edit: c::SettingEdit::Set(c::SettingSet { value }),
                }])),
                running: c::Running::Stays,
            }))),
        );
        assert!(story.run_until(|s| !s.answered(key).is_empty(), WAIT));
        let revision = against + 1;
        assert_eq!(
            story.answered(key),
            [Outcome::Answered(Answered::Jig(c::Answer::Done(c::Outcome::SettingsChanged(
                c::OutcomeSettingsChanged { revision }
            ),)))]
        );
        revision
    };

    let revision = 1;
    let default = read(&mut story, 1, revision);
    assert!(default.later.is_some());
    assert_eq!(default.subagents, None);
    let overlay = c::Overlay {
        rest: None,
        model: None,
        alternatives: None,
        inspect: None,
        modify: None,
        shell: None,
        agents: None,
        tools: None,
        hosts: None,
        waiting: None,
        resume: None,
        turns: None,
        time: None,
        reserve_turns: None,
        reserve_time: None,
        call_timeout: None,
        spend: None,
        documents: None,
        instructions: jig_client_kit::stories::text(b""),
        parts: List::with_capacity(0),
        subagents: None,
        later: Some(None),
    };
    let revision = change(&mut story, 2, revision, c::SettingValue::Overlay(Box::new(overlay)));
    let mut charter = read(&mut story, 3, revision);
    assert_eq!(charter.later, None);

    let subagents = List::from_boxed(Box::new([charter.model.clone()]));
    charter.subagents = Some(subagents.clone());
    let revision = change(&mut story, 4, revision, c::SettingValue::Charter(charter));
    let charter = read(&mut story, 5, revision);
    assert_eq!(charter.subagents, Some(subagents));
}

#[test]
fn a_settings_change_naming_an_effort_no_model_offered_is_answered_refused() {
    use jig_client::{Answered, Ask, Asker, Handle, Key, Latest, Outcome, Watchable, contract as c};
    use jig_client_protocol_world::{client::Story, fixtures as world};
    use skein_lib::{Duration, List};

    const WAIT: Duration = Duration::from_secs(1);
    let mut story = Story::live_batch(world::SEED, true);
    let me = Handle { asker: Asker::JIG, number: 1 };
    let key = Key { asker: Asker::JIG, number: 2 };
    story.watch(me, Watchable::Jig(c::Subject::Me));
    assert!(story.run_until(|s| s.client.document(me).is_some_and(|d| d.latest.is_some()), WAIT));
    let Some(Latest::Jig(c::Delivery::Me(document))) = story.client.document(me).expect("me watch").latest else {
        panic!("me document")
    };
    let project = document.projects.iter().find(|p| p.project == world::PROJECT).expect("project");
    let mut template = project.templates.get(0).expect("template").clone();
    let model = project.models.get(0).expect("configured model").name.clone();
    // The deployment fixture offers only low and high efforts.
    let effort = jig_client_kit::stories::text(b"unoffered");
    template.llm = Some(c::LlmChoice {
        later: None,
        account: None,
        main: Some(c::ModelEffort { model: model.clone(), effort: Some(effort), speed: None }),
        subagents: Some(List::with_capacity(0)),
    });
    let item = c::SettingItem {
        setting: c::Setting::Template(c::SettingNumber { number: template.number }),
        edit: c::SettingEdit::Set(c::SettingSet { value: c::SettingValue::Template(Box::new(template)) }),
    };
    let exchanges = story.exchanges();
    story.send(
        key,
        Ask::Jig(Box::new(c::Ask::ChangeSettings(c::ChangeSettings {
            against: 1,
            items: List::from_boxed(Box::new([item])),
            running: c::Running::Stays,
        }))),
    );
    assert!(story.run_until(|s| !s.answered(key).is_empty(), WAIT));
    assert_eq!(
        story.answered(key),
        vec![Outcome::Answered(Answered::Jig(c::Answer::Refused {
            at: None,
            refusal: c::Refusal::Llm { model, why: c::LlmWhy::Effort },
        }))]
    );
    assert!(story.client.pending(key).is_none());
    assert!(!story.run_until(|_| false, WAIT));
    assert_eq!(story.exchanges(), exchanges + 1);
    assert_eq!(story.answered(key).len(), 1);
    assert!(story.client.pending(key).is_none());
}

#[test]
fn settings_reads_and_watch_reach_the_core() {
    let limits = fixtures::limits().wire;
    let mut peer = Peer::started(&fixtures::settings());
    let bearer = fixtures::signed_in(&mut peer);
    for read in [
        w::Read::Settings,
        w::Read::Setting(w::ReadSetting { project: None, setting: w::Setting::Rules, revision: 4, proposal: None }),
        w::Read::Revision(w::ReadRevision { number: 4 }),
        w::Read::Revisions(w::ReadRevisions { before: Some(5) }),
    ] {
        let owned =
            w::Owned { owner: w::Owner::Jig, version: jig_client_protocol_wire::VERSION, record: encoded!(&read) };
        let socket = peer.post(b"/jig/v1/read", encoded!(&owned), Some(&bearer));
        let Some(jig_domain_core::engine::party::In::Read {
            reader: jig_domain_core::reads::Reader::Party { reply, .. },
            ..
        }) = peer.take_party()
        else {
            panic!("settings read reaches core")
        };
        assert!(peer.answered(socket).is_none());
        peer.answer_read(reply, jig_domain_core::reads::Answer::None(jig_domain_core::reads::Why::Unknown));
        assert!(matches!(
            w::ReadAnswer::decode(&limits, &mut Reader::new(peer.answered(socket).expect("read answer")))
                .expect("read answer decodes"),
            w::ReadAnswer::None(_)
        ));
    }
    // A fresh seeded peer installs the same first test credential for its stream.
    let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
    let stream = peer.open_stream();
    let subject = w::Owned {
        owner: w::Owner::Jig,
        version: jig_client_protocol_wire::VERSION,
        record: encoded!(&w::Subject::Settings),
    };
    let open = w::Open { stream, watch: 999, subject, holds: None };
    let socket = peer.post(b"/jig/v1/watch", encoded!(&open), Some(&bearer));
    let Some(jig_domain_core::engine::party::In::Watch { watcher, subject, .. }) = peer.take_party() else {
        panic!("settings watch reaches core")
    };
    assert_eq!(subject, jig_domain_core::documents::Watched::Settings);
    assert!(peer.answered(socket).is_none());
    peer.refuse_watch(watcher, jig_domain_core::WatchRefusal::Unknown);
    assert!(matches!(
        w::OpenAnswer::decode(&limits, &mut Reader::new(peer.answered(socket).expect("watch answer")))
            .expect("watch answer decodes"),
        w::OpenAnswer::Refused(_)
    ));
    assert!(peer.take_party().is_none());
}

#[test]
fn a_budget_switch_reaches_the_watched_me_and_its_asker() {
    use jig_client::{Answered, Ask, Asker, Handle, Key, Latest, Outcome, Watchable, contract as c};
    use jig_client_protocol_world::{client::Story, fixtures::SEED};
    use skein_lib::Duration;

    const WAIT: Duration = Duration::from_secs(1);
    let mut story = Story::live_deployment(SEED);
    let me = Handle { asker: Asker::JIG, number: 1 };
    let key = Key { asker: Asker::JIG, number: 2 };
    story.watch(me, Watchable::Jig(c::Subject::Me));
    let has_budgets = |story: &Story, budgets| {
        matches!(story.client.document(me).and_then(|d| d.latest),
            Some(Latest::Jig(c::Delivery::Me(value))) if value.budgets == budgets)
    };
    assert!(story.run_until(|s| has_budgets(s, c::Budgets::On), WAIT));
    story.send(key, Ask::Jig(Box::new(c::Ask::SetBudgets(c::SetBudgets { budgets: c::Budgets::Off }))));
    assert!(story.run_until(|s| !s.answered(key).is_empty() && has_budgets(s, c::Budgets::Off), WAIT));
    assert_eq!(
        story.answered(key),
        [Outcome::Answered(Answered::Jig(c::Answer::Done(c::Outcome::BudgetsSet(c::OutcomeBudgetsSet {
            budgets: c::Budgets::Off
        }))))]
    );
}

#[test]
fn a_non_owner_hears_role_when_asking_to_set_budgets() {
    use jig_client::{Answered, Ask, Asker, Key, Outcome, contract as c};
    use jig_client_protocol_world::{
        client::Story,
        fixtures::{SEED, identity},
    };
    use skein_lib::Duration;

    let mut story = Story::live(SEED);
    story.add_second_client_as(identity(2));
    let key = Key { asker: Asker::JIG, number: 1 };
    story.send_second(key, Ask::Jig(Box::new(c::Ask::SetBudgets(c::SetBudgets { budgets: c::Budgets::Off }))));
    assert!(story.run_until(|s| !s.second().answered(key).is_empty(), Duration::from_secs(1)));
    assert_eq!(
        story.second().answered(key),
        [Outcome::Answered(Answered::Jig(c::Answer::Refused { at: None, refusal: c::Refusal::Role { held: None } }))]
    );
}
