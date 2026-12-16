//! A goal's context as told with its branch hold and recorded recipe.
use jig_domain_tasks as tasks;
use skein_lib::Wall;

pub const HOLDER: u64 = 10;
pub const GOAL: &[u8] = b"goal";
const PERSON: u64 = 1;
const PROJECT: u32 = 1;
const CHARTER: u32 = 5;
const BUDGET: u64 = 20;
const RESULT_BYTES: u32 = 384;

#[must_use]
pub fn holder(parameters: Box<[tasks::Parameter]>) -> tasks::RunContext {
    tasks::RunContext {
        task: HOLDER,
        root: HOLDER,
        project: PROJECT,
        requester: tasks::Party::Person(PERSON),
        payer: tasks::Payer::Party(PERSON),
        authority: tasks::Authority {
            tools: tasks::Tools(0),
            models: tasks::Models::NONE,
            grants: Box::new([]),
            delegation: tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            budget: tasks::Budget { spend: BUDGET, deadline: None },
            notes: tasks::Scopes(0),
            note_resources: Box::new([]),
        },
        session_wake: false,
        session_kinds: tasks::Reasons::EMPTY,
        reasons: tasks::Reasons::FIRST,
        ended_by: tasks::EndedBy::Result,
        flags: tasks::Flags::PLAIN,
        llm: None,
        effort_names: None,
        depth: 0,
        lineage: Box::new([]),
        served_chat: None,
        goal: None,
        tracked: Some(0),
        asked_requester: false,
        label: 0,
        closer: None,
        phase: tasks::Phase::Active(tasks::Active::Due),
        in_grace: false,
        milestone: 0,
        revisions: tasks::Revisions { hold: 0, spec: 0, person: 0 },
        placed: None,
        placed_person: None,
        waiting_for_room: None,
        due_reason: tasks::Why::Made,
        phase_since: Wall::EPOCH,
        held_since: None,
        last_activity: Wall::EPOCH,
        created_at: Wall::EPOCH,
        activity: 0,
        procedure_offered: None,
        procedure_pending: false,
        questions: Box::new([]),
        last_message: 0,
        inbox: Box::new([]),
        delegates: Box::new([]),
        ended_delegates: tasks::Endings::ZERO,
        references: Box::new([]),
        started_from: Box::new([]),
        dependencies: Box::new([]),
        added: Box::new([]),
        pending: Box::new([]),
        saved: Box::new([]),
        previous_attempt: 0,
        ever_turned: false,
        tries: tasks::Tries::NONE,
        invalid_result: None,
        executor: tasks::Executor::Agent { charter: CHARTER },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: b"Build one goal".as_slice().into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        recipe: Some(GOAL.into()),
        recipes: Some(Box::new(recipes(parameters))),
        work_root: Some(HOLDER),
        work_charters: None,
        work_lineage: Box::new([]),
        contract: tasks::Contract::Report { words: RESULT_BYTES },
        handed_down: None,
        numbers: tasks::Numbers { budget: BUDGET, spent: 0, spent_below: 0, reserved: 0 },
        tasks_left: 0,
        subscriptions: Box::new([]),
    }
}

fn recipes(parameters: Box<[tasks::Parameter]>) -> tasks::Recipes {
    tasks::Recipes {
        origin: None,
        name: GOAL.into(),
        shown: b"Goal".as_slice().into(),
        source: b"stock".as_slice().into(),
        revision: 0,
        parameters: Box::new([]),
        recipes: Box::new([tasks::Recipe {
            name: GOAL.into(),
            template: tasks::RecipeTemplate {
                executor: tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(CHARTER)),
                contract: tasks::Contract::Report { words: RESULT_BYTES },
                shallower: 0,
                budget: tasks::TemplateBudget::Amount(BUDGET),
                deadline: tasks::TemplateDeadline::None,
                tracked: Some(0),
                flags: tasks::Flags::PLAIN,
                label: 0,
                grace: None,
                llm: None,
                resources: Box::new([]),
                wake: None,
            },
            delegates: Box::new([]),
            gathers: None,
            kinds: Box::new([]),
            parameters,
        }]),
    }
}
