use super::*;
use crate::tests::{funded_task, plain_task_batch, resume_fixture};
use jig_domain_contract::parts::{EndedCounts, MadePart, TaskFacts};
use jig_domain_contract::recipes as r;
use jig_domain_core::{
    documents,
    engine::{Peer, application},
    test_access,
};
use jig_domain_tasks as task_domain;
use skein_lib::{Queue, ReplyTo};
use temper_engine_step_kit::assignment::held_assignment;

const TASK: u64 = 1;
const PROJECT: u32 = 1;
const RECIPE: &[u8] = b"plan";
const PARTY: u64 = 1;
const WORD: &[u8] = b"planning";
const NEXT: &[u8] = b"organizing";

fn recipes(revision: u64, word: &[u8]) -> r::Recipes {
    r::Recipes {
        origin: None,
        name: RECIPE.into(),
        shown: b"Plan".as_slice().into(),
        source: b"fixture".as_slice().into(),
        revision,
        parameters: Box::new([]),
        recipes: Box::new([r::Recipe {
            name: RECIPE.into(),
            template: r::RecipeTemplate {
                executor: r::RecipeExecutor::Agent(r::RecipeCharter::Deployment(1)),
                contract: tasks::Contract::Report { words: 1 },
                shallower: 0,
                budget: r::TemplateBudget::Amount(1),
                deadline: r::TemplateDeadline::None,
                tracked: None,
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
            parameters: Box::new([tasks::Parameter::Bytes {
                name: RECIPE_DOING,
                value: temper_protocol_temper_dir::write_doing(word),
            }]),
        }]),
    }
}

fn way_task() -> (Domain, Env<Limits>) {
    let (mut domain, env) = resume_fixture::root();
    let mut new = funded_task(TASK, PROJECT, tasks::Executor::Agent { charter: 1 }, held_assignment().run.authority);
    new.recipe = Some(RECIPE.into());
    new.recipes = Some(Box::new(recipes(1, WORD)));
    new.contract = tasks::Contract::Report { words: 1 };
    let task_env = env.with(env.limits.tasks);
    let core = test_access::core_mut(&mut domain.engine);
    jig_domain_people::step(
        &mut core.people,
        &env.with(env.limits.people),
        jig_domain_people::Event::Roles {
            project: PROJECT,
            holdings: Box::new([jig_domain_people::Holding { person: PARTY, role: jig_domain_people::Role::Owner }]),
        },
        &mut Queue::uncapped(),
    );
    for event in [
        task_domain::Event::Restored,
        task_domain::Event::OpenPeriod {
            reply_to: ReplyTo::new(Token::new(1)),
            project: PROJECT,
            period: 1,
            budget: 100,
        },
        plain_task_batch(ReplyTo::new(Token::new(2)), tasks::Party::Deployment { project: PROJECT }, Box::new([new])),
    ] {
        task_domain::step(&mut core.tasks, &task_env, event, &mut Queue::uncapped());
    }
    assert!(core.tasks.task(TASK).is_some());
    (domain, env)
}

fn word_on_line(domain: &mut Domain, env: &Env<Limits>) -> Option<Box<[u8]>> {
    let core = test_access::core(&domain.engine);
    let task = core.tasks.task(TASK).unwrap();
    let limits = crate::limits::environment_core(env).limits;
    let row = documents::task_line(core, &limits, PARTY, task, None).unwrap();
    let facts = TaskFacts {
        task: TASK,
        root: Some(TASK),
        executor: task.executor(),
        hold: None,
        hold_words: None,
        work_origin_title: None,
        requester_name: None,
        requester_chain: List::with_capacity(0),
        question: None,
        requester_numbers: Box::new([]),
        goal: None,
        live_goal: None,
        milestone: None,
        concluded_at: None,
        pending: Box::new([]),
        delegates: List::with_capacity(0),
        delegate_lines: List::with_capacity(0),
        delegates_cut: false,
        live_delegates: 0,
        ended: EndedCounts { done: 0, failed: 0, cancelled: Some(0) },
        spent: 0,
        descendants: List::with_capacity(0),
    };
    let ask_rows = core::PartsAsk {
        token: Token::new(2),
        party: PARTY,
        kinds: List::from_boxed(Box::new([parts::PartAsk {
            owner: wire::FORGE,
            kind: wire::CHANGE_PART,
            version: wire::CLIENT_VERSION,
        }])),
        rows: List::from_boxed(Box::new([row])),
        facts: List::from_boxed(Box::new([facts])),
    };
    let connector = domain.config.forge_connector;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    ask(domain, env, &mut decision, connector, ask_rows);
    crate::tests::accept_step(domain, env, decision);
    let Some(Work::Connector(_, Up::Parts(parts::Up::Lines { parts, .. }))) = domain.work.pop() else {
        panic!("expected a change part");
    };
    let [MadePart::Made(bytes)] = parts.as_slice() else { panic!("one decoded part") };
    wire::decode_change_part(bytes, &wire::v1::CEILINGS).unwrap().doing
}

#[test]
fn a_live_way_task_line_reads_its_new_word_after_moving_work() {
    let (mut domain, env) = way_task();
    assert_eq!(word_on_line(&mut domain, &env).as_deref(), Some(WORD));
    let moved = crate::engine::step(
        &mut domain.engine,
        &env,
        core::Event::Application(application::In::MoveRecipes { root: TASK, recipes: Box::new(recipes(2, NEXT)) }),
    );
    let mut accepted = false;
    for request in &moved {
        if let core::Request::Now(Peer::Application(application::Out::RecipesMoved { root: TASK, result: Ok(2) })) =
            request
        {
            accepted = true;
        }
    }
    assert!(accepted, "the move was accepted: {moved:?}");
    assert_eq!(word_on_line(&mut domain, &env).as_deref(), Some(NEXT));
}
