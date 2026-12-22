//! A small complete assignment for engine boundary and root tests.
use jig_domain_core::{CarriedModels, Model, RunCharter, RunPolicy};
use jig_domain_link::{Form, Grant, Scheme};
use jig_domain_tasks as tasks;
use skein_lib::Token;
use temper_engine_domain_boundary::{Assignment, FittedCharter, ForgeWorkspace};

#[must_use]
pub fn held_assignment() -> Assignment {
    Assignment {
        requester: jig_domain_tasks::Party::Person(1),
        confined: false,
        in_work: false,
        task: 1,
        attempt: 1,
        conversation: 1,
        identity: [0; 16],
        live: jig_domain_host::LiveAsk::NONE,
        charter: 1,
        run: Box::new(RunCharter {
            carried_models: CarriedModels::All,
            revision: 1,
            ended_by: jig_domain_tasks::EndedBy::Result,
            conversation: false,
            sources: Box::new([Some(1)]),
            accounts: Box::new([jig_domain_authority::AccountBinding { provider: 1, account: 1, source: 1 }]),
            placement: jig_domain_fleet::PlacementConstraint {
                channel: Token::new(1),
                kind: jig_domain_fleet::HostKind::Worker,
            },
            policy: RunPolicy {
                instructions: Box::new([]),
                waiting: skein_lib::Duration::from_secs(1),
                resume: true,
                turns: 2,
                time: skein_lib::Duration::from_secs(2),
                reserve_turns: 1,
                reserve_time: skein_lib::Duration::from_secs(1),
                model: Model {
                    provider: 1,
                    program: None,
                    dialect: 1,
                    endpoint: 1,
                    name: b"m".as_slice().into(),
                    cache_life_ms: 0,
                    window: 1,
                    output: 1,
                    input_price: 1,
                    cached_price: 1,
                    cache_write_price: None,
                    output_price: 1,
                    price_unit: 1,
                    efforts: Box::new([]),
                    effort: None,
                    speeds: Box::default(),
                    speed: None,
                },
                alternatives: Box::new([]),
                subagents: None,
                later: None,
                inspect: false,
                modify: false,
                shell: false,
                agents: false,
                call_timeout: skein_lib::Duration::from_secs(1),
                tools: RunPolicy::EVERY_FAMILY,
            },
            contract: jig_domain_tasks::Contract::Report { words: 1 },
            authority: jig_domain_tasks::Authority {
                tools: jig_domain_tasks::Tools(0),
                // The fixture's agent authority permits its charter's first model.
                models: tasks::Models::Named(1),
                grants: Box::new([]),
                delegation: jig_domain_tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
                budget: jig_domain_tasks::Budget { spend: 1, deadline: None },
                notes: jig_domain_tasks::Scopes(0),
                note_resources: Box::new([]),
            },
            budget: 1,
        }),
        messages: Box::new([]),
        saved: Box::new([]),
        workspace: ForgeWorkspace::default(),
        workstream: 1,
        transcript: Box::new([]),
        answered: Box::new([]),
        settled: Box::new([]),
        parts: Box::new([]),
        grants: Box::new([Grant {
            form: Form::Credential(Scheme::Bearer),
            account: 1,
            generation: 1,
            valid: skein_lib::Duration::from_secs(1),
        }]),
    }
}

/// A small charter accompanying the metadata in journal tests.
#[must_use]
pub fn held_fitted(assignment: &Assignment, text: &[u8]) -> Box<FittedCharter> {
    let brief = Box::new([jig_protocol_charter::Section { title: b"Task".as_slice().into(), text: text.into() }]);
    let charter = jig_protocol_charter::assignment(*assignment.run.clone(), brief, Box::new([]), false)
        .expect("the fixture has an agent contract and source bindings");
    Box::new(FittedCharter {
        charter: jig_protocol_charter::charter(charter).expect("small fixture charter"),
        routes: temper_engine_domain_boundary::ModelRoutes::empty(),
        gathered_text_bytes: skein_lib::len_u64(text.len()),
    })
}

/// A small task funded by project period 1.
#[must_use]
pub fn funded_task(number: u64, project: u32, executor: tasks::Executor, authority: tasks::Authority) -> tasks::New {
    tasks::New {
        wake_mark: false,
        recipe: None,
        recipes: None,
        symbols: Box::new([]),
        charter: None,
        cadence: None,
        charter_scope: tasks::CharterScope::Project,
        number,
        project,
        label: 0,
        flags: tasks::Flags::PLAIN,
        executor,
        llm: None,
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: 1 },
        deadline: tasks::Deadline::Named,
        authority,
        numbers: tasks::Numbers { budget: 1, spent: 0, spent_below: 0, reserved: 0 },
        funder: tasks::Funder::Period { project, period: 1 },
        dependencies: Box::new([]),
        holdings: Box::new([]),
        wake: tasks::WakePolicy::DEFAULT,
        recurring: None,
        tracked: None,
    }
}
