//! The procedure context's separate work and requester roots (jig/docs/design/domain/engine/peers.md, 5.2).
use crate::{LIMITS, PERSON_PARTY, Reply, World, domain, task};
use jig_domain_tasks as tasks;
use skein_lib::Queue;

pub const OUTER: u64 = 2;
pub const NESTED: u64 = 4;
pub const OUTER_TITLE: &[u8] = b"Enclosing piece";
pub const NESTED_TITLE: &[u8] = b"The custom piece";

/// Feed Jig's context projector the live rows of separate work starts. This
/// is a port fixture, not a way to make these requester links at admission.
#[must_use]
pub fn nested() -> Box<tasks::RunContext> {
    const FOREIGN: u64 = 1;
    const CONVERSATION: u64 = 3;
    const MEMBER: u64 = 5;
    let mut world = World::new(1, LIMITS);
    assert_eq!(world.make(PERSON_PARTY, vec![task(FOREIGN, &[])]), Reply::Made(vec![FOREIGN]));
    let template = world.record(FOREIGN);
    let mut child = domain(&LIMITS, 1);
    let mut out = Queue::uncapped();
    for (number, title) in [
        (FOREIGN, b"Other project".as_slice()),
        (OUTER, OUTER_TITLE),
        (CONVERSATION, b"Conversation".as_slice()),
        (NESTED, NESTED_TITLE),
        (MEMBER, b"Member title".as_slice()),
    ] {
        let mut row = template.clone();
        row.project = if number == FOREIGN { 2 } else { 1 };
        row.number = number;
        row.depth = u32::try_from(number - 1).expect("fixture requester depth");
        row.requester = if number == FOREIGN { PERSON_PARTY } else { tasks::Party::Task(number - 1) };
        row.spec.words = [title, b"\nNot the title"].concat().into_boxed_slice();
        row.work = if number == MEMBER { NESTED } else { number };
        row.recipe = Some(b"start".as_slice().into());
        if number == MEMBER {
            row.part = tasks::ExecutorPart::new(tasks::Executor::Procedure { connector: 1, code: 1 });
        } else {
            row.flags.conversation = number == CONVERSATION;
            let recipes = tasks::Recipes {
                origin: None,
                name: b"example-way".as_slice().into(),
                shown: Box::new([]),
                source: Box::new([]),
                revision: 1,
                parameters: Box::new([]),
                recipes: Box::new([tasks::Recipe {
                    name: b"start".as_slice().into(),
                    template: tasks::RecipeTemplate {
                        executor: tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(1)),
                        contract: row.contract.clone(),
                        shallower: 1,
                        budget: tasks::TemplateBudget::Given,
                        deadline: tasks::TemplateDeadline::Given,
                        tracked: None,
                        flags: row.flags,
                        label: row.label,
                        grace: None,
                        llm: None,
                        resources: Box::new([]),
                        wake: None,
                    },
                    delegates: Box::new([]),
                    gathers: None,
                    kinds: Box::new([]),
                    parameters: Box::new([]),
                }]),
            };
            let work = tasks::WorkRecord {
                root: number,
                project: row.project,
                charters: 0,
                start: b"start".as_slice().into(),
                recipes: Box::new(recipes),
            };
            tasks::step(
                &mut child,
                &world.env,
                tasks::Event::Restore { record: tasks::Stored::Work(Box::new(work)) },
                &mut out,
            );
        }
        tasks::step(
            &mut child,
            &world.env,
            tasks::Event::Restore { record: tasks::Stored::Live(Box::new(row)) },
            &mut out,
        );
    }
    assert!(out.is_empty(), "the individual rows fit: {out:?}");
    child.task_context(MEMBER).expect("Jig's procedure context")
}
