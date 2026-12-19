//! The recipe a running work's goal and change tools start along the edges its task holds.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary tests build ways and compare refusal texts"
)]

use super::*;
use temper_engine_domain_ways::work::{Delegates, Refusal, delegated};

const NESTED: &str = r#"
headline = "Nested goals"
start = "outer"
[tasks.outer]
executor = { agent = "goal" }
tracked = true
holds = ["branch"]
delegates = { inner = { at_most = 1 }, change = {}, other = {} }
[tasks.inner]
executor = { agent = "careful" }
tracked = true
holds = ["branch"]
into = "parent"
[tasks.change]
executor = "change"
into = "parent"
producer = "build"
[tasks.other]
executor = "change"
into = "base"
producer = "build"
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;

fn resolved(way: &Way) -> Resolved {
    let room = Room::new();
    let charters = [name(b"goal"), name(b"careful"), name(b"implementer")];
    let input = Resolving { stock: false, charters: &charters, ..room.input(&way.name, &WorkValues::EMPTY) };
    resolve(&input, way).expect("the way resolves")
}

/// What the tool answers from the recipe `from`: the recipe it chose, or the words it refused in.
fn chosen(work: &Resolved, from: &[u8], requested: Option<&[u8]>, executor: Delegates) -> Result<String, String> {
    let from = recipe(work, from);
    let RecipeExecutor::Procedure { code, .. } = recipe(work, b"change").template.executor else {
        panic!("the change recipe runs the forge's procedure")
    };
    match delegated(FORGE, code, &work.recipes, from, requested, executor) {
        Ok(recipe) => Ok(String::from_utf8_lossy(&recipe.name).into_owned()),
        Err(Refusal::Words(words)) => Err(String::from_utf8_lossy(&words).into_owned()),
        Err(other) => panic!("a refusal in words: {other:?}"),
    }
}

#[test]
fn a_tool_starts_the_recipe_its_task_names_or_its_only_one_and_otherwise_lists_what_it_may() {
    let nested = resolved(&read_way(b"nest", NESTED.as_bytes()).expect("the nested way reads"));
    let milestone = stock(b"milestone");
    let gathered = resolve(&Room::new().input(&milestone.name, &WorkValues::EMPTY), &milestone).unwrap();
    let ok = |name: &str| Ok(name.to_owned());
    let listed =
        |way: &str, names: &str| Err(format!("in way `{way}`, name one of the recipes this task can start: {names}"));
    for (what, work, from, requested, executor, expected) in [
        (
            "a change needs a name where two are held",
            &nested,
            "outer",
            None,
            Delegates::Change,
            listed("nest", "change, other"),
        ),
        ("a change names one of the two", &nested, "outer", Some("other"), Delegates::Change, ok("other")),
        (
            "a change names a goal's recipe",
            &nested,
            "outer",
            Some("inner"),
            Delegates::Change,
            listed("nest", "change, other"),
        ),
        ("a goal's only agent recipe is its default", &nested, "outer", None, Delegates::Agent, ok("inner")),
        ("a goal names its agent recipe", &nested, "outer", Some("inner"), Delegates::Agent, ok("inner")),
        (
            "a goal names a recipe that is no agent's",
            &nested,
            "outer",
            Some("change"),
            Delegates::Agent,
            listed("nest", "inner"),
        ),
        ("a recipe without edges starts no change", &nested, "inner", None, Delegates::Change, listed("nest", "none")),
        ("a recipe without edges starts no goal", &nested, "inner", None, Delegates::Agent, listed("nest", "none")),
        (
            "a milestone's goal changes by its only change recipe",
            &gathered,
            "goal",
            None,
            Delegates::Change,
            ok("change"),
        ),
        (
            "a milestone's goal has no agent edge",
            &gathered,
            "goal",
            Some("build"),
            Delegates::Agent,
            listed("milestone", "none"),
        ),
    ] {
        assert_eq!(chosen(work, from.as_bytes(), requested.map(str::as_bytes), executor), expected, "{what}");
    }
}

#[test]
fn a_change_made_from_a_recipe_carries_the_recipes_text_and_the_first_line_of_its_words_as_its_title() {
    use temper_engine_domain_forge_vocabulary::routing::WAY_CHANGE;
    use temper_engine_domain_ways::work::change_parameters;
    let nested = resolved(&read_way(b"nest", NESTED.as_bytes()).expect("the nested way reads"));
    let other = recipe(&nested, b"other");
    let target = [
        Parameter::Bytes { name: 1, value: name(b"the repository") },
        Parameter::Bytes { name: 2, value: name(b"main") },
    ];
    for (words, title) in [
        (b"Change the first example".as_slice(), Some(b"Change the first example".as_slice())),
        (b"Change the first example\r\nthen the second", Some(b"Change the first example")),
        (b"", None),
    ] {
        let parameters = change_parameters(target.clone(), words, other);
        let mut expected = target.to_vec();
        expected.extend(title.map(|title| Parameter::Bytes { name: 10, value: name(title) }));
        expected.push(Parameter::Bytes { name: WAY_CHANGE, value: text(&other.parameters, RECIPE_CHANGE).into() });
        assert_eq!(parameters.as_ref(), expected.as_slice(), "{words:?}");
    }
}

#[test]
fn a_task_made_from_a_recipe_takes_its_template_and_the_callers_words() {
    use jig_domain_core_vocabulary::{people, tasks};
    use temper_engine_domain_ways::work::{MemberValues, StartWork, fill};
    let nested = resolved(&read_way(b"nest", NESTED.as_bytes()).expect("the nested way reads"));
    let inner = recipe(&nested, b"inner");
    let call = StartWork {
        project: 1,
        way: None,
        words: name(b"Change the first example"),
        repository: None,
        into: None,
        from: None,
        after: Box::new([7, 3, 7]),
        values: WorkValues::EMPTY,
        llm: None,
    };
    let authority = tasks::Authority {
        tools: tasks::Tools(0),
        models: tasks::Models::NONE,
        grants: Box::new([]),
        delegation: tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
        budget: tasks::Budget { spend: 10, deadline: None },
        notes: tasks::Scopes(0),
        note_resources: Box::new([]),
    };
    let values = MemberValues {
        call: &call,
        charter: inner.charter_ref(&nested.recipes.name),
        executor: tasks::Executor::Agent { charter: 5 },
        authority,
        budget: people::Budget::Named,
        llm: None,
        ignored: Box::new([]),
        parameters: Box::new([]),
        first: false,
    };
    let made = fill(inner, values).delegate;
    let template = &inner.template;
    assert_eq!(made.recipe.as_deref(), Some(b"inner".as_slice()));
    assert_eq!(made.charter, Some(tasks::CharterRef::Project(name(b"careful"))));
    assert_eq!(made.spec.words.as_ref(), b"Change the first example");
    assert_eq!(
        (&made.contract, made.flags, made.label, made.tracked),
        (&template.contract, template.flags, template.label, template.tracked)
    );
    assert_eq!(made.wake, template.wake);
    assert_eq!(
        made.dependencies.as_ref(),
        [jig_domain_core::Dependency::Existing(7), jig_domain_core::Dependency::Existing(3)],
        "each task it waits for once, in the order named"
    );
}
