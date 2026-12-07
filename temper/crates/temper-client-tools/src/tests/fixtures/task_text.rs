//! Core-produced text windows for ctl source reads.

use jig_domain_core as core;
use jig_domain_core::test_access;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, Time, Wall};

/// A synthetic stored task projected with a small 128-byte text window.
pub(crate) fn source_task(words: &[u8]) -> (core::engine::Engine, core::Limits, tasks::TaskRecord) {
    let mut limits = jig_test_profile::limits().engine;
    limits.documents.text_bytes = 128;
    limits.tasks.spec_bytes = 4096;
    let configuration = jig_test_profile::config(17);
    let declarations = configuration.declarations();
    let config = configuration.core;
    let mut authority = core::task_authority(&config.seed_projects[0].policy.policy.roles[0].authority);
    // A small authority keeps the task document's JSON within the tests' tight result bound.
    authority.tools = tasks::Tools(0);
    authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    authority.budget.spend = 99;
    let mut rows = jig_test_profile::fixtures::seeded_project_rows(&config);
    rows.extend([
        core::Record::People(people::Stored::Person {
            number: 1,
            identity: people::Identity {
                key: people::IdentityKey { provider: 1, subject: b"owner".as_slice().into() },
                login: b"owner".as_slice().into(),
                name: b"Owner".as_slice().into(),
            },
        }),
        core::Record::People(people::Stored::Roles {
            project: 1,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        }),
    ]);
    let mut engine = core::engine::Engine::new(config, &declarations, &limits).unwrap();
    let env = Env { limits, now: Time::ZERO, wall: Wall::EPOCH };
    temper_engine_step_kit::start::start_engine(&mut engine, &env, rows, true);
    let core = test_access::core_mut(&mut engine);
    let task_env = env.with(limits.tasks);
    tasks::step(
        &mut core.tasks,
        &task_env,
        tasks::Event::OpenPeriod {
            reply_to: skein_lib::ReplyTo::new(skein_lib::Token::new(1)),
            project: 1,
            period: 1,
            budget: 1000,
        },
        &mut Queue::uncapped(),
    );
    let mut made = Queue::uncapped();
    tasks::step(
        &mut core.tasks,
        &task_env,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: skein_lib::ReplyTo::new(skein_lib::Token::new(1)),
            creator: tasks::Party::Person(1),
            batch: Box::new([new_task(authority, words)]),
        },
        &mut made,
    );
    let Some(row) = core.tasks.task(1) else { panic!("synthetic task: {made:?}") };
    let mut row = row.clone();
    row.agent_mut().expect("synthetic agent task").instructions = Some(Box::from(words));
    (engine, limits, row)
}

fn new_task(authority: tasks::Authority, words: &[u8]) -> tasks::New {
    let budget = authority.budget.spend;
    tasks::New {
        wake_mark: false,
        recipe: None,
        recipes: None,
        symbols: Box::new([]),
        charter: None,
        cadence: None,
        charter_scope: tasks::CharterScope::Project,
        deadline: tasks::Deadline::Named,
        label: 0,
        flags: tasks::Flags::PLAIN,
        number: 1,
        project: 1,
        executor: tasks::Executor::Agent { charter: 1 },
        llm: None,
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: Box::from(words),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: 64 },
        authority,
        numbers: tasks::Numbers { budget, spent: 0, spent_below: 0, reserved: 0 },
        funder: tasks::Funder::Period { project: 1, period: 1 },
        dependencies: Box::new([]),
        holdings: Box::new([]),
        wake: tasks::WakePolicy::DEFAULT,
        recurring: None,
        tracked: None,
    }
}

/// The core's authentic bounded summary after both client wire translations.
pub(crate) fn source_summary(
    core: &core::Core,
    limits: &core::Limits,
    row: &tasks::TaskRecord,
) -> jig_client::contract::Task {
    let task = core::documents::task_from_row(core, limits, 1, row, Wall::EPOCH).unwrap();
    let answer = core::reads::Answer::Document(Box::new(core::documents::Document::Task(Box::new(task))));
    let mut models = skein_lib::List::with_capacity(u32::try_from(core.settings.configured().models.len()).unwrap());
    for model in &core.settings.configured().models {
        models
            .push(jig_protocol_engine_clients::Model {
                new_until: None,
                number: 1,
                source: jig_domain_core::settings::ModelSource::Stock,
                estimated: false,
                effort: match model.default_effort() {
                    Some(effort) => Some(skein_lib::bytes::copy_of(effort)),
                    None => None,
                },
                shown: None,
                picker: true,
                name: model.name.clone(),
                provider: None,
                window: model.window,
                output: model.output,
                efforts: model.efforts.clone(),
                prices: jig_protocol_engine_clients::Prices {
                    input: model.input_price,
                    cached: model.cached_price,
                    cache_write: model.cache_write_price,
                    output: model.output_price,
                    unit: model.price_unit,
                },
                description: None,
                speeds: Box::default(),
                speed: None,
            })
            .unwrap();
    }
    let jig_client_protocol_wire::ReadValue::Task(wire) = jig_protocol_engine_clients::translate::objects::document(
        &answer,
        models.as_slice(),
        &jig_protocol_engine_clients::Private::none(),
        &jig_client_protocol_wire::CEILINGS,
    )
    .unwrap() else {
        panic!("task summary")
    };
    let limits = crate::limits::client().client.domain;
    let limits = jig_client_protocol_link::Limits::new(limits, 4).unwrap();
    jig_client_protocol_link::translate::documents::task(wire, &limits).unwrap()
}

/// Move an authentic core chunk into the client's independently bounded vocabulary.
pub(crate) fn source_chunk(
    core: &core::Core,
    limits: &core::Limits,
    row: &tasks::TaskRecord,
    field: core::reads::TaskTextField,
    from: u64,
) -> jig_client::contract::TaskText {
    let page = core::reads::task_text_from_row(core, limits, 1, row, field, from).unwrap();
    jig_client::contract::TaskText {
        task: page.task,
        field: match field {
            core::reads::TaskTextField::Specification => jig_client::contract::TaskTextField::Specification,
            core::reads::TaskTextField::Instructions => jig_client::contract::TaskTextField::Instructions,
            core::reads::TaskTextField::Result => jig_client::contract::TaskTextField::Result,
        },
        from: page.from,
        total: page.total,
        next: page.next,
        text: jig_client::contract::Text::new(page.bytes, 128).unwrap(),
    }
}

/// Serve task show through its bounded projection and every supplemental runner read.
pub(crate) fn source_show(
    words: &[u8],
    tools: &crate::jig::Limits,
    json: bool,
) -> (crate::jig::Printed, skein_lib::List<u64>) {
    let (engine, limits, row) = source_task(words);
    let core = test_access::core(&engine);
    let mut root = super::signed_in(super::PARTY);
    root.limits.tools = *tools;
    let argv = if json { &["task", "show", "1", "--json"][..] } else { &["task", "show", "1"][..] };
    let call = root.submit(argv);
    root.serve(call, super::task_result(source_summary(core, &limits, &row)));
    assert_eq!(root.copy_requested(call), Some(1));
    root.serve_no_copy(call);
    let mut offsets = skein_lib::List::with_capacity(tools.text);
    for _ in 0..tools.text {
        let Some((_, jig_client::contract::Read::TaskText { task, field, from })) = root.reads.get(&call) else {
            break;
        };
        assert_eq!(*task, 1);
        assert_eq!(*field, jig_client::contract::TaskTextField::Specification);
        offsets.push(*from).expect("one offset per source byte");
        let page = source_chunk(core, &limits, &row, core::reads::TaskTextField::Specification, *from);
        root.serve(
            call,
            jig_client::contract::ReadResult::Value(jig_client::contract::ReadValue::TaskText(Box::new(page))),
        );
    }
    assert!(!root.reads.contains_key(&call), "supplemental reads finish within the byte bound");
    (root.answer(call).expect("task show printed"), offsets)
}
