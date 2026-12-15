//! Work invariants over interleaved decisions (jig/docs/design/domain/tasks/recipes.md, 9).
use jig_domain_tasks::recipes::Edge;
use jig_domain_tasks::{
    self as tasks, Cancel, Event, Funder, Key, New, Party, Recipe, RecipeCharter, RecipeExecutor, RecipeTemplate,
    Recipes, Stored, TemplateBudget, TemplateDeadline,
};
use jig_tasks_world::{LIMITS, PERSON_PARTY, Reply, World, task};

fn recipe(name: &[u8], executor: RecipeExecutor) -> Recipe {
    Recipe {
        name: name.into(),
        template: RecipeTemplate {
            executor,
            contract: tasks::Contract::Report { words: 32 },
            shallower: 1,
            budget: TemplateBudget::Given,
            deadline: TemplateDeadline::Given,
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
        parameters: Box::new([]),
    }
}

fn recipes(revision: u64, max: u32) -> Recipes {
    let agent = RecipeExecutor::Agent(RecipeCharter::Deployment(1));
    let mut root = recipe(b"start", agent.clone());
    root.delegates = Box::new([Edge { recipe: b"child".as_slice().into(), at_most: Some(max) }]);
    Recipes {
        origin: None,
        name: b"sample".as_slice().into(),
        shown: Box::new([]),
        source: b"application source".as_slice().into(),
        revision,
        parameters: Box::new([]),
        recipes: Box::new([root, recipe(b"child", agent)]),
    }
}

fn root(set: Recipes) -> New {
    let mut root = task(1, &[]);
    root.recipe = Some(b"start".as_slice().into());
    root.recipes = Some(Box::new(set));
    root
}

fn child(number: u64, name: Option<&[u8]>) -> New {
    let mut child = task(number, &[]);
    child.recipe = name.map(Box::from);
    child.funder = Funder::Task(1);
    child.numbers.budget = 5;
    child.authority.budget.spend = 5;
    child.authority.delegation.depth = 0;
    child
}

fn end(world: &mut World, task: u64) {
    let reply_to = world.to();
    world.send(Event::Cancel {
        reply_to,
        by: PERSON_PARTY,
        operation: Cancel { task, reason: Box::new([]), grace: None, message: None },
    });
    world.settle(task);
    assert!(!world.records.contains_key(&Key::Live(task)));
}

#[test]
fn creations_moves_and_ends_preserve_one_live_work() {
    for seed in 1_u64..33 {
        let mut bits = seed;
        let limits = tasks::Limits { inbox_messages: 32, inbox_bytes: 2_048, ..LIMITS };
        let mut world = World::new(seed, limits);
        let mut revision = 1;
        let mut edge = true;
        assert_eq!(world.make(PERSON_PARTY, vec![root(recipes(revision, 16))]), Reply::Made(vec![1]));
        for number in 2..12 {
            bits = bits.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            match (bits >> 32_u32) % 4 {
                0 => {
                    revision += 1;
                    edge = bits & 1 == 0;
                    let mut replacement = recipes(revision, 16);
                    if !edge {
                        replacement.recipes[0].delegates = Box::new([]);
                    }
                    assert_eq!(world.move_recipes(1, replacement), Ok(revision));
                }
                1 | 2 => {
                    let named = bits & 4 != 0;
                    let recipe = named.then_some(b"child".as_slice());
                    let reply = world.make(Party::Task(1), vec![child(number, recipe)]);
                    if edge || !named {
                        assert_eq!(reply, Reply::Made(vec![number]), "seed {seed}");
                        let row = world.record(number);
                        assert_eq!((row.work, row.recipe.as_deref()), (1, recipe));
                        if bits & 8 != 0 {
                            end(&mut world, number);
                        }
                    } else {
                        let Reply::Refused(problem) = reply else { panic!("no edge, seed {seed}") };
                        assert!(problem.words().ends_with(b"no such edge"));
                    }
                }
                3 => {
                    if let Some(number) = (2..number).find(|&candidate| {
                        world.records.contains_key(&Key::Live(candidate))
                            && world.record(candidate).requester == Party::Task(1)
                    }) {
                        detach(&mut world, number);
                    }
                }
                _ => unreachable!("remainder of four"),
            }
            let Stored::Work(work) = &world.records[&Key::Work(1)] else { panic!("held work") };
            assert_eq!(work.recipes.revision, revision);
        }
        for number in 2..12 {
            if world.records.contains_key(&Key::Live(number)) && world.record(number).requester == Party::Task(1) {
                end(&mut world, number);
            }
        }
        end(&mut world, 1);
        for number in 2..12 {
            if world.records.contains_key(&Key::Live(number)) {
                assert!(world.records.contains_key(&Key::Work(1)));
                end(&mut world, number);
            }
        }
        assert!(!world.records.contains_key(&Key::Work(1)));
    }
}

fn detach(world: &mut World, task: u64) {
    let Party::Person(person) = PERSON_PARTY else { panic!("person fixture") };
    let reply_to = world.to();
    let recipe = world.record(task).recipe.clone();
    world.send(Event::Move {
        operation: tasks::Move { task, reason: Box::new([]) },
        reply_to,
        person,
        period: 0,
        pool_budget: 500,
        period_budget: 10_000,
    });
    let moved = world.record(task);
    assert_eq!((moved.requester, moved.work, &moved.recipe), (PERSON_PARTY, 1, &recipe));
}
