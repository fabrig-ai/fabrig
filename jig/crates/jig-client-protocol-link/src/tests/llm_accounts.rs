use super::*;

// MODEL_DESCRIPTION_BYTES (protocol/limits.md).
const DESCRIPTION_BYTES: usize = 512;

fn me_with_model(prices: w::MePrices, description: Option<Box<[u8]>>) -> w::Me {
    let model = w::MeModel {
        new_until: None,
        number: 1,
        source: w::ModelSource::Stock,
        estimated: false,
        effort: None,
        shown: None,
        accounts: skein_lib::List::with_capacity(0),
        picker: true,
        name: b"chosen".as_slice().into(),
        provider: Some(3),
        window: 8192,
        output: 1024,
        efforts: skein_lib::List::with_capacity(0),
        prices,
        description,
        speeds: skein_lib::List::with_capacity(0),
        speed: None,
    };
    me_with_offer(model, skein_lib::List::with_capacity(0))
}
fn me_with_offer(model: w::MeModel, defaults: skein_lib::List<w::MeDefault>) -> w::Me {
    let limits = fixtures::limits();
    let project = w::MeProject {
        left_out: 0,
        members: 0,
        defaults,
        public: None,
        project: 3,
        name: w::DocumentText { bytes: Box::from(*b"Tally"), cut: false },
        role: w::HeldRole::Owner,
        pool: None,
        templates: Box::default(),
        creating: None,
        models: fixtures::list([model]),
    };
    let mut encoded = skein_lib::Writer::new(
        usize::try_from(project.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    project.write(&jig_client_protocol_wire::CEILINGS, &mut encoded).unwrap();
    let encoded = encoded.finish();
    let mut pieces = skein_lib::Writer::new(encoded.len().checked_add(4).unwrap());
    skein_codec::piece::write(&mut pieces, &encoded).unwrap();
    let mut me = fixtures::frame_record();
    me.projects = pieces.finish();
    let me = me;
    let mut encoded = skein_lib::Writer::new(
        usize::try_from(me.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    me.write(&jig_client_protocol_wire::CEILINGS, &mut encoded).unwrap();
    w::Me::decode(limits.wire(), &mut Reader::new(&encoded.finish())).unwrap()
}

#[test]
fn models_decode_configured_prices_and_optional_descriptions() {
    let limits = fixtures::limits();
    let full: Box<[u8]> = Box::from([b'd'; DESCRIPTION_BYTES].as_slice());
    let described = c::Text::new(full.clone(), limits.wire().me_model_description_some).unwrap();
    for (description, expected) in [(None, None), (Some(full), Some(described))] {
        for cache_write in [None, Some(5)] {
            let me = me_with_model(
                w::MePrices { input: 2, cached: 1, cache_write, output: 7, unit: 1000 },
                description.clone(),
            );
            let me = translate::documents::frame(me, &limits).unwrap();
            assert!(me.projects.get(0).unwrap().defaults.is_empty());
            let model = me.projects.get(0).unwrap().models.get(0).unwrap();
            assert_eq!(model.prices, c::ModelPrices { input: 2, cached: 1, cache_write, output: 7, unit: 1000 });
            assert_eq!(model.description, expected);
        }
    }
}

#[test]
fn an_empty_model_description_is_malformed() {
    let limits = fixtures::limits();
    let me = me_with_model(
        w::MePrices { input: 2, cached: 1, cache_write: None, output: 7, unit: 1000 },
        Some(Box::default()),
    );
    assert_eq!(translate::documents::frame(me, &limits), Err(Undecodable::Malformed));
}

#[test]
fn zero_model_prices_or_units_are_malformed() {
    let limits = fixtures::limits();
    for (input, cached, cache_write, output, unit) in [
        (0, 1, None, 7, 1000),
        (2, 0, None, 7, 1000),
        (2, 1, Some(0), 7, 1000),
        (2, 1, None, 0, 1000),
        (2, 1, None, 7, 0),
    ] {
        let me = me_with_model(w::MePrices { input, cached, cache_write, output, unit }, None);
        assert_eq!(translate::documents::frame(me, &limits), Err(Undecodable::Malformed));
    }
}

#[test]
fn an_explicit_account_preference_survives_link_storage() {
    let limits = fixtures::limits();
    let choice = c::LlmChoice {
        later: None,
        account: Some(42),
        main: Some(c::ModelEffort {
            model: c::Text::new(b"chosen".as_slice().into(), 32).unwrap(),
            effort: None,
            speed: None,
        }),
        subagents: Some(skein_lib::List::with_capacity(0)),
    };
    let mut ask = fixtures::create_ask();
    let c::Ask::Create { tasks, .. } = &mut ask else { panic!("create") };
    tasks.get_mut(0).unwrap().llm = Some(choice);
    let wire = translate::asks::ask(&ask, limits.wire()).unwrap();
    assert_eq!(translate::store::restore_ask(wire, &limits).unwrap(), ask);
}

#[test]
fn an_account_refusal_keeps_its_reason_in_the_link() {
    let limits = fixtures::limits();
    for (wire, client) in [
        (w::AccountWhy::Unknown, c::AccountWhy::Unknown),
        (w::AccountWhy::Provider, c::AccountWhy::Provider),
        (w::AccountWhy::Uses, c::AccountWhy::Uses),
        (w::AccountWhy::Limited, c::AccountWhy::Limited),
    ] {
        let wire = w::Refusal::Account(w::RefusalAccount { account: 42, why: wire });
        assert_eq!(
            translate::answers::refusal(&wire, &limits).unwrap(),
            c::Refusal::Account { account: 42, why: client }
        );
    }
}

#[test]
fn an_unknown_limit_reset_stays_unknown_in_the_task_wait() {
    let limits = fixtures::limits();
    let state = w::TaskSourceState::Limited(w::TaskSourceStateUntil { until: None });
    let why = w::TaskWaitWhy::Source(w::TaskWaitSource { state });
    let wire = w::TaskRunWait::Account(w::TaskWaitAccount { account: Some(42), source: Some(91), why });
    let mut task = fixtures::task_record();
    task.run_wait = Some(wire);
    let wire = task;
    assert_eq!(
        translate::documents::task_fields(&wire, &limits).unwrap().run_wait,
        Some(c::TaskRunWait::Account {
            account: Some(42),
            source: Some(91),
            why: c::TaskWaitWhy::Source(c::TaskSourceState::Limited { until: None }),
        })
    );
}

#[test]
fn an_untooled_wait_round_trips_with_its_account_source_and_worker() {
    let limits = fixtures::limits();
    let why = w::TaskWaitWhy::Untooled(w::TaskWaitUntooled { worker: 2 });
    let wire = w::TaskRunWait::Account(w::TaskWaitAccount { account: Some(4), source: Some(7), why });
    let mut writer = skein_lib::Writer::new(
        usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    wire.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    let bytes = writer.finish();
    let mut reader = Reader::new(&bytes);
    let decoded = w::TaskRunWait::decode(limits.wire(), &mut reader).unwrap();
    assert!(reader.is_empty());
    assert_eq!(decoded, wire);
    assert_eq!(
        translate::run_wait(Some(&decoded)),
        Some(c::TaskRunWait::Account {
            account: Some(4),
            source: Some(7),
            why: c::TaskWaitWhy::Untooled { worker: 2 },
        }),
    );
}

#[test]
fn malformed_offer_efforts_and_shown_names_are_refused() {
    let limits = fixtures::limits();
    for (efforts, effort, shown) in [
        (fixtures::list([Box::from(b"low".as_slice())]), Some(Box::from(b"high".as_slice())), None),
        (skein_lib::List::with_capacity(0), Some(Box::from(b"high".as_slice())), None),
        (fixtures::list([Box::from(b"low".as_slice())]), None, None),
        (skein_lib::List::with_capacity(0), None, Some(Box::default())),
    ] {
        let model = w::MeModel {
            new_until: None,
            number: 1,
            source: w::ModelSource::Stock,
            estimated: false,
            name: b"chosen".as_slice().into(),
            provider: None,
            window: 1,
            output: 1,
            efforts,
            effort,
            shown,
            accounts: skein_lib::List::with_capacity(0),
            picker: true,
            prices: w::MePrices { input: 1, cached: 1, cache_write: None, output: 1, unit: 1 },
            description: None,
            speeds: skein_lib::List::with_capacity(0),
            speed: None,
        };
        assert_eq!(
            translate::documents::frame(me_with_offer(model, skein_lib::List::with_capacity(0)), &limits),
            Err(Undecodable::Malformed)
        );
    }
}

#[test]
fn left_choice_members_round_trip_without_becoming_empty() {
    let limits = fixtures::limits();
    let main =
        c::ModelEffort { model: c::Text::new(b"chosen".as_slice().into(), 32).unwrap(), effort: None, speed: None };
    let empty = skein_lib::List::with_capacity(0);
    for (main, subagents, later) in [
        (None, Some(empty.clone()), Some(c::LlmLater { main: Some(main.clone()), subagents: None })),
        (Some(main), None, Some(c::LlmLater { main: None, subagents: Some(empty) })),
    ] {
        let mut ask = fixtures::create_ask();
        let c::Ask::Create { tasks, .. } = &mut ask else { panic!("create") };
        tasks.get_mut(0).unwrap().llm = Some(c::LlmChoice { account: None, main, subagents, later });
        let wire = translate::asks::ask(&ask, limits.wire()).unwrap();
        assert_eq!(translate::store::restore_ask(wire, &limits).unwrap(), ask);
    }
}
