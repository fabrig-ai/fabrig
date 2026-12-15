//! The retired design session's document is erased at start (temper/docs/design/domain/agent/agents.md, 4).
use super::fixture::{ASK_CHARTER, ASK_TEMPLATE, CHANNEL, PROJECT, World, config, limits};
use jig_domain_authority as authority;
use jig_domain_contract::{ops::Op, requests::ApplicationScope};
use jig_domain_core as core;
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::List;
use temper_engine_domain::{self as engine, Fact, Key};
use temper_engine_domain_world::{direct::Driver, fixtures::tool_call};

const DRAFTER_CHARTER: u32 = 12;
const DRAFTER_TEMPLATE: u32 = 6;

fn fixture() -> World {
    let mut config = config();
    let defaults = &mut config.core.defaults;
    let ask = defaults.charters.iter_mut().find(|charter| charter.number == ASK_CHARTER).expect("Ask temper");
    ask.policy.tools.0 |= core::ToolFamilies::JIG.note.0;
    let mut drafter = ask.clone();
    drafter.number = DRAFTER_CHARTER;
    drafter.name = None;
    let mut charters = defaults.charters.to_vec();
    charters.retain(|charter| charter.number != DRAFTER_CHARTER);
    charters.push(drafter);
    charters.sort_by_key(|charter| charter.number);
    defaults.charters = charters.into_boxed_slice();

    let mut design = defaults.templates.iter().find(|row| row.number == ASK_TEMPLATE).expect("Ask temper").clone();
    design.number = DRAFTER_TEMPLATE;
    design.name = None;
    design.shown = b"design session".as_slice().into();
    design.executor = people::TemplateExecutor::Charter(DRAFTER_CHARTER);
    let mut templates = defaults.templates.to_vec();
    templates.retain(|template| template.number != DRAFTER_TEMPLATE);
    templates.push(design);
    templates.sort_by_key(|template| template.number);
    defaults.templates = templates.into_boxed_slice();

    let mut policy = config.core.seed_projects[0].policy.clone();
    offer_drafter(&mut defaults.rules.ceiling);
    offer_drafter(&mut policy.policy.ceiling);
    offer_drafter(&mut policy.policy.roles[0].authority);
    config.core.seed_projects[0].policy = policy.clone();
    defaults.policies.insert(PROJECT, policy).expect("the world's project policy");
    let mut bounds = limits();
    bounds.tasks.charters += 1;
    bounds.authority.executors += 1;
    bounds.tasks.executor_kinds += 1;
    bounds.documents.executors += 1;
    World::with_limits(config, &bounds)
}

fn offer_drafter(permissions: &mut authority::Authority) {
    let drafter = authority::Executor::Charter(DRAFTER_CHARTER);
    let kinds = &mut permissions.delegation.kinds;
    if !kinds.contains(&drafter) {
        *kinds = kinds.iter().copied().chain([drafter]).collect();
    }
}

fn document(driver: &mut Driver, run: &engine::Assignment, call: u64) -> [Key; 2] {
    let scope = notes::Scope::Goal { project: PROJECT, goal: run.task };
    tool_call(
        driver,
        run,
        call,
        engine::Tool::Note {
            entry: notes::New {
                name: 0,
                scope: scope.clone(),
                description: b"The chat document".as_slice().into(),
                body: b"A draft".as_slice().into(),
                references: List::with_capacity(0),
                author: notes::Author::Task { task: 0, attempt: 0 },
            },
            recalled: None,
            headline: None,
            records: Box::new([]),
        },
    );
    let Some(engine::CallAnswer::NoteWritten { name, .. }) = driver.answered(call) else {
        panic!("document note: {:?}", driver.answered(call));
    };
    [notes::Key::Entry { name: *name }, notes::Key::Line { scope, name: *name }]
        .map(|key| Key::Core(core::Key::Notes(key)))
}

fn end_drafter(world: &mut World, run: &engine::Assignment) {
    world.driver.answer(
        CHANNEL,
        run.task,
        run.attempt,
        0,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Drafted".as_slice().into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.driver.settle();
    world.ask(
        world.owner,
        33,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Cancel { task: run.task, reason: Box::new([]), grace: None },
        ),
    );
    assert!(world.driver.task(run.task).is_none());
}

fn restart(driver: &mut Driver) -> Vec<Box<[u8]>> {
    driver.reopen(driver.restart_configuration());
    driver.settle();
    let mut lines = Vec::new();
    while let Some(fact) = driver.root.pop_fact() {
        if let Fact::DrafterNotes { line } = fact {
            lines.push(line);
        }
    }
    lines
}

fn chats_with_documents() -> (World, engine::Assignment, [Key; 2], [Key; 2]) {
    let mut world = fixture();
    let drafter = world.chat(DRAFTER_TEMPLATE, world.owner, 31);
    let ask = world.chat(ASK_TEMPLATE, world.owner, 32);
    assert_eq!(
        world.driver.task(drafter.task).expect("design session").executor(),
        tasks::Executor::Agent { charter: DRAFTER_CHARTER }
    );
    assert_eq!(
        world.driver.task(ask.task).expect("Ask temper chat").executor(),
        tasks::Executor::Agent { charter: ASK_CHARTER }
    );
    let erased = document(&mut world.driver, &drafter, 71);
    let kept = document(&mut world.driver, &ask, 72);
    (world, drafter, erased, kept)
}

const ERASED_ONE: &[u8] = b"drafter notes: erased 1 scope, 1 note";
const ERASED_NONE: &[u8] = b"drafter notes: erased 0 scopes, 0 notes";

fn assert_documents_after_restart(driver: &mut Driver, erased: &[Key; 2], kept: &[Key; 2], report: &[u8]) {
    let lines = restart(driver);
    assert!(erased.iter().all(|key| !driver.store.rows.contains_key(key)), "drafter document survived");
    assert!(kept.iter().all(|key| driver.store.rows.contains_key(key)), "Ask temper document erased");
    assert_eq!(lines, [Box::<[u8]>::from(report)]);
}

#[test]
fn a_restart_erases_the_live_drafters_document_only_once() {
    let (mut world, _, erased, kept) = chats_with_documents();
    assert_documents_after_restart(&mut world.driver, &erased, &kept, ERASED_ONE);
    assert_documents_after_restart(&mut world.driver, &erased, &kept, ERASED_NONE);
}

#[test]
fn a_restart_erases_an_ended_drafters_document() {
    let (mut world, drafter, erased, kept) = chats_with_documents();
    end_drafter(&mut world, &drafter);
    assert_documents_after_restart(&mut world.driver, &erased, &kept, ERASED_ONE);
}
