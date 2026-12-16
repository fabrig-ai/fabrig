//! The work root owns its edges, their lifetime counts and the future set (domain/tasks/recipes.md, 9).
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::wildcard_enum_match_arm,
    reason = "tests script batches and inspect only their recipe refusals"
)]
use super::revisions::{Harness, task, to};
use crate::recipes::Edge;
use crate::{
    Cancel, Event, Executor, Funder, MoveRefusal, New, Party, Recipe, RecipeCharter, RecipeExecutor, RecipeOrigin,
    RecipeTemplate, Recipes, Request, TemplateBudget, TemplateDeadline,
};
use jig_domain_contract::recipes::{ORIGIN_TITLE_BYTES, WorkOrigin};
use skein_lib::Queue;

fn recipe(name: &[u8], executor: RecipeExecutor) -> Recipe {
    Recipe {
        name: name.into(),
        template: RecipeTemplate {
            executor,
            contract: crate::Contract::Report { words: 32 },
            shallower: 1,
            budget: TemplateBudget::Given,
            deadline: TemplateDeadline::Given,
            tracked: None,
            flags: crate::Flags::PLAIN,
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

pub(super) fn result_conversation() -> New {
    let mut set = recipes(1, 1);
    set.recipes[0].template.flags.conversation = true;
    let flags = set.recipes[0].template.flags;
    let mut member = root(set);
    member.flags = flags;
    member
}

fn child(number: u64, name: Option<&[u8]>) -> New {
    let mut child = task(number, &[]);
    child.recipe = name.map(Box::from);
    child.funder = Funder::Task(1);
    child.numbers.budget = 5;
    child.authority.budget.spend = 5;
    child.authority.delegation.depth = 3;
    child
}

fn create(h: &mut Harness, creator: Party, maker: Option<u64>, batch: Box<[New]>) -> Vec<Request> {
    h.send(Event::Make { reads_project: false, maker, places: Box::new([]), reply_to: to(), creator, batch })
}

fn end(h: &mut Harness, task: u64) {
    h.send(Event::Cancel {
        reply_to: to(),
        by: Party::Person(9),
        operation: Cancel { task, reason: Box::new([]), grace: None, message: None },
    });
    h.send(Event::EffectsSettled { task });
    h.send(Event::Settled { task });
    assert!(h.domain.task(task).is_none());
}

fn failure(requests: &[Request]) -> &[u8] {
    requests
        .iter()
        .find_map(|request| match request {
            Request::Refused { problem, .. } => problem.recipe.as_deref(),
            _ => None,
        })
        .expect("recipe refusal")
}

fn move_to(h: &mut Harness, root: u64, set: Recipes) -> Result<u64, MoveRefusal> {
    let mut out = Queue::uncapped();
    let result = match h.domain.move_recipes(&h.env, root, Box::new(set), &mut out) {
        Ok((revision, _)) => Ok(revision),
        Err(why) => Err(why),
    };
    if result.is_err() {
        assert!(out.is_empty());
    }
    while let Some(request) = out.pop() {
        if let Request::Save { record } = request {
            h.stored.insert(record.key(), record);
        }
    }
    result
}

const CHANGE_CONNECTOR: u16 = 1;
const CHANGE_CODE: u32 = 1;
const TEMPLATE_KIND: u16 = 1;
const ALTERNATE_KIND: u16 = 2;
const CHANGE_WORDS: u32 = 32;

fn change_contract(kind: u16) -> crate::Contract {
    crate::Contract::Change { connector: CHANGE_CONNECTOR, kind, words: CHANGE_WORDS, choices: Box::new([]) }
}

fn change_recipes(revision: u64, kinds: &[u16]) -> Recipes {
    let mut set = recipes(revision, 1);
    let recipe = &mut set.recipes[1];
    recipe.template.executor = RecipeExecutor::Procedure { connector: CHANGE_CONNECTOR, code: CHANGE_CODE };
    recipe.template.contract = change_contract(TEMPLATE_KIND);
    recipe.kinds = kinds.into();
    set
}

fn change_root(set: Recipes) -> New {
    let mut root = root(set);
    root.authority.delegation.kinds = Box::new([crate::AuthorityExecutor::Procedure(CHANGE_CODE)]);
    root
}

fn change_child(contract: crate::Contract) -> New {
    let mut member = child(2, Some(b"child"));
    member.executor = Executor::Procedure { connector: CHANGE_CONNECTOR, code: CHANGE_CODE };
    member.contract = contract;
    member
}

const WRONG_CONTRACT: &[u8] =
    b"Work sample, creator recipe start, requested recipe child: not made from recipe: contract, flags or label";

#[test]
fn a_change_recipe_admits_its_template_kind_and_only_listed_alternates() {
    for (kinds, kind, admitted) in [
        (&[ALTERNATE_KIND][..], TEMPLATE_KIND, true),
        (&[ALTERNATE_KIND], ALTERNATE_KIND, true),
        (&[ALTERNATE_KIND], 3, false),
        (&[], TEMPLATE_KIND, true),
        (&[], ALTERNATE_KIND, false),
    ] {
        let mut h = Harness::new();
        h.make(vec![change_root(change_recipes(1, kinds))]);
        let contract = change_contract(kind);
        let out = create(&mut h, Party::Task(1), None, Box::new([change_child(contract.clone())]));
        if admitted {
            let row = h.domain.task(2).unwrap_or_else(|| panic!("change not admitted: {out:?}"));
            assert_eq!(row.contract, contract);
        } else {
            assert_eq!(failure(&out), WRONG_CONTRACT);
            assert!(h.domain.task(2).is_none());
        }
    }
}

#[test]
fn an_alternate_kind_does_not_change_the_other_contract_fields() {
    let mut h = Harness::new();
    h.make(vec![change_root(change_recipes(1, &[ALTERNATE_KIND]))]);
    let choice = crate::Verdict { code: 1, words: CHANGE_WORDS, followups: 0, fields: Box::new([]) };
    for (connector, words, choices) in [
        (CHANGE_CONNECTOR + 1, CHANGE_WORDS, Box::default()),
        (CHANGE_CONNECTOR, CHANGE_WORDS - 1, Box::default()),
        (CHANGE_CONNECTOR, CHANGE_WORDS, Box::<[crate::Verdict]>::from([choice])),
    ] {
        let contract = crate::Contract::Change { connector, kind: ALTERNATE_KIND, words, choices };
        let out = create(&mut h, Party::Task(1), None, Box::new([change_child(contract)]));
        assert_eq!(failure(&out), WRONG_CONTRACT);
        assert!(h.domain.task(2).is_none());
    }
}

#[test]
fn a_change_from_a_recipe_finishes_at_its_admitted_kind() {
    let mut h = Harness::new();
    h.make(vec![change_root(change_recipes(1, &[ALTERNATE_KIND]))]);
    create(&mut h, Party::Task(1), None, Box::new([change_child(change_contract(ALTERNATE_KIND))]));
    let result = |kind| crate::TaskResult::Change {
        connector: CHANGE_CONNECTOR,
        kind,
        resource: 7,
        title: crate::ChangeTitle::new(b"Changed".as_slice().into()),
        words: Box::new([]),
        raised: Box::new([]),
    };
    let (_, _, step) = h.domain.procedure_due(2).expect("the admitted change is due");
    let read = h.domain.procedure_offered(2);
    let finish = |result| Event::Procedure {
        reads_project: false,
        reply_to: to(),
        task: 2,
        step,
        read,
        decision: crate::ProcedureDecision::new(crate::StepEnd::Result(result)),
    };
    let out = h.send(finish(result(TEMPLATE_KIND)));
    assert!(
        out.iter().any(|request| match request {
            Request::ProcedureRefused { task: 2, problem, .. } => problem.why == crate::Refusal::Contract,
            _ => false,
        }),
        "{out:?}"
    );
    let outcome = result(ALTERNATE_KIND);
    h.send(finish(outcome.clone()));
    h.send(Event::EffectsSettled { task: 2 });
    h.send(Event::Settled { task: 2 });
    let crate::Stored::Ended(row) = &h.stored[&crate::Key::Ended(2)] else { panic!("ended change") };
    assert_eq!(row.phase, crate::Phase::Ended(crate::Ending::Done(outcome)));
}

fn invalid_kind_sets(revision: u64) -> [Recipes; 4] {
    let mut report = recipes(revision, 1);
    report.recipes[1].kinds = Box::new([ALTERNATE_KIND]);
    [
        report,
        change_recipes(revision, &[2, 3, 4, 5, 6]),
        change_recipes(revision, &[ALTERNATE_KIND, ALTERNATE_KIND]),
        change_recipes(revision, &[TEMPLATE_KIND]),
    ]
}

#[test]
fn new_work_refuses_invalid_recipe_kinds() {
    let mut h = Harness::new();
    for set in invalid_kind_sets(1) {
        let out = create(&mut h, Party::Person(9), None, Box::new([change_root(set)]));
        assert_eq!(
            failure(&out),
            b"Work sample, creator recipe (none), requested recipe child: invalid alternate result kinds"
        );
        assert!(h.domain.work(1).is_none());
    }
}

#[test]
fn moving_work_checks_the_new_recipe_kinds() {
    let mut h = Harness::new();
    let old = change_recipes(1, &[]);
    h.make(vec![change_root(old.clone())]);
    for set in invalid_kind_sets(2) {
        assert_eq!(
            move_to(&mut h, 1, set),
            Err(MoveRefusal::Invalid(crate::RecipeFault {
                recipe: Some(b"child".as_slice().into()),
                why: crate::InvalidRecipe::Kinds,
            }))
        );
        assert_eq!(h.domain.work(1), Some(&old));
    }
    let replacement = change_recipes(2, &[2, 3, 4, 5]);
    assert_eq!(move_to(&mut h, 1, replacement), Ok(2));
    create(&mut h, Party::Task(1), None, Box::new([change_child(change_contract(ALTERNATE_KIND))]));
    assert_eq!(h.domain.task(2).expect("new kinds apply").contract, change_contract(ALTERNATE_KIND));
}

#[test]
fn recipe_edges_keep_lifetime_counts_across_ends_restart_and_moves() {
    let mut h = Harness::new();
    let set = recipes(1, 1);
    h.make(vec![root(set.clone())]);
    let both = Box::new([child(2, Some(b"child")), child(3, Some(b"child"))]);
    let out = create(&mut h, Party::Task(1), None, both);
    assert_eq!(failure(&out), b"Work sample, creator recipe start, requested recipe child: at_most reached");
    assert!(h.domain.task(2).is_none());
    create(&mut h, Party::Task(1), None, Box::new([child(4, Some(b"child"))]));
    let row = h.domain.task(4).unwrap();
    assert_eq!((row.work, row.recipe.as_deref()), (1, Some(b"child".as_slice())));
    assert_eq!(h.domain.work(4), Some(&set));
    end(&mut h, 4);
    h.restart();
    assert_eq!(move_to(&mut h, 1, recipes(2, 1)), Ok(2));
    let out = create(&mut h, Party::Task(1), None, Box::new([child(5, Some(b"child"))]));
    assert_eq!(failure(&out), b"Work sample, creator recipe start, requested recipe child: at_most reached");
    end(&mut h, 1);
    assert!(h.domain.work(1).is_none());
    assert!(!h.stored.contains_key(&crate::Key::Work(1)));
}

#[test]
fn a_recipe_move_keeps_the_start_origin_after_reload() {
    let mut h = Harness::new();
    let mut original = recipes(1, 1);
    let title = "é".as_bytes().repeat(skein_lib::usize_of(ORIGIN_TITLE_BYTES) / 2).into_boxed_slice();
    let origin = WorkOrigin { task: 30, party: 9, title };
    original.origin = Some(origin.clone());
    h.make(vec![root(original)]);
    let mut replacement = recipes(2, 1);
    replacement.origin = Some(WorkOrigin { task: 31, party: 10, title: b"Different work".as_slice().into() });
    assert_eq!(move_to(&mut h, 1, replacement), Ok(2));
    h.restart();
    let work = h.domain.work(1).expect("restored work");
    assert_eq!(work.revision, 2);
    assert_eq!(work.origin, Some(origin));
}

#[test]
fn new_work_refuses_an_origin_title_that_is_too_long_or_not_utf8() {
    let over = skein_lib::usize_of(ORIGIN_TITLE_BYTES) + 1;
    for title in [vec![b'a'; over].into_boxed_slice(), Box::from([0xff])] {
        let mut h = Harness::new();
        let mut set = recipes(1, 1);
        set.origin = Some(WorkOrigin { task: 30, party: 9, title });
        let out = create(&mut h, Party::Person(9), None, Box::new([root(set)]));
        assert!(failure(&out).ends_with(b"invalid work origin title"));
        assert!(h.domain.work(1).is_none());
    }
}

#[test]
fn replacement_keeps_live_recipe_names_and_refuses_invalid_sets() {
    let mut h = Harness::new();
    let set = recipes(1, 3);
    h.make(vec![root(set.clone())]);
    create(&mut h, Party::Task(1), None, Box::new([child(2, Some(b"child"))]));
    let mut replacement = recipes(2, 3);
    replacement.recipes[0].delegates = Box::new([]);
    replacement.recipes = Box::new([replacement.recipes[0].clone()]);
    assert_eq!(move_to(&mut h, 1, replacement), Err(MoveRefusal::Missing(b"child".as_slice().into())));
    assert_eq!(move_to(&mut h, 1, set.clone()), Err(MoveRefusal::Stale));
    assert_eq!(move_to(&mut h, 2, recipes(2, 3)), Err(MoveRefusal::Unknown));
    let mut invalid = recipes(2, 3);
    invalid.recipes[0].delegates[0].recipe = b"missing".as_slice().into();
    assert_eq!(
        move_to(&mut h, 1, invalid),
        Err(MoveRefusal::Invalid(crate::RecipeFault {
            recipe: Some(b"start".as_slice().into()),
            why: crate::InvalidRecipe::Delegates,
        }))
    );
    let mut invalid = recipes(2, 3);
    invalid.recipes = vec![invalid.recipes[0].clone(); 9].into_boxed_slice();
    let Err(MoveRefusal::Invalid(fault)) = move_to(&mut h, 1, invalid) else { panic!("invalid recipe count") };
    assert_eq!(fault.why, crate::InvalidRecipe::Count);
    assert_eq!(h.domain.work(1), Some(&set));
}

#[test]
fn work_batch_checks_shape_and_leaf_before_funding() {
    let mut h = Harness::new();
    h.make(vec![root(recipes(1, 9))]);
    let named = child(2, Some(b"child"));
    let mut off_edge = named.clone();
    off_edge.recipe = Some(b"start".as_slice().into());
    let mut executor = named.clone();
    executor.executor = Executor::Procedure { connector: 1, code: 1 };
    let mut contract = named.clone();
    contract.contract = crate::Contract::Report { words: 16 };
    let mut label = named.clone();
    label.label = 112;
    let mut flags = named.clone();
    flags.flags.listed = true;
    let mut resources = named.clone();
    resources.symbols = Box::new([crate::Symbol { connector: 1, symbol: 2 }]);
    let mut deeper = named;
    deeper.authority.delegation.depth = 4;
    let leaf = child(2, None);
    let mut delegates = leaf.clone();
    delegates.authority.delegation.kinds = Box::new([crate::AuthorityExecutor::Charter(1)]);
    let mut holds = leaf.clone();
    holds.holdings = Box::new([crate::Holding::Write {
        resource: crate::Name { connector: 1, path: Box::new([b"name".as_slice().into()]) },
        kind: 1,
        idle_bound: None,
    }]);
    for (member, expected) in [
        (off_edge, "no such edge"),
        (executor, "executor"),
        (contract, "contract, flags or label"),
        (label, "contract, flags or label"),
        (flags, "contract, flags or label"),
        (resources, "resources"),
        (deeper, "shallower"),
        (delegates, "must be a leaf"),
        (holds, "must be a leaf"),
    ] {
        let problem =
            h.domain.check_recipes(&h.env.limits, Party::Task(1), RecipeOrigin::Delegate, &[member], None).unwrap_err();
        assert!(problem.words().ends_with(expected.as_bytes()), "{problem:?}");
    }
    create(&mut h, Party::Task(1), None, Box::new([leaf]));
    assert_eq!(h.domain.task(2).unwrap().work, 1);
    assert!(h.domain.task(2).unwrap().recipe.is_none());
    let out = create(&mut h, Party::Person(9), None, Box::new([child(3, Some(b"child"))]));
    assert!(failure(&out).ends_with(b"outside a work"));
}

#[test]
fn an_application_delegate_uses_the_procedures_recipe_checks() {
    let mut h = Harness::new();
    h.make(vec![root(recipes(1, 3))]);
    let mut member = child(2, None);
    member.executor = Executor::Procedure { connector: 1, code: 1 };
    member.authority.delegation.kinds = Box::new([crate::AuthorityExecutor::Charter(1)]);
    let make = |batch| Event::MakeApplicationDelegate { reads_project: false, task: 1, reply_to: to(), batch };

    let out = create(&mut h, Party::Task(1), None, Box::new([member.clone()]));
    assert!(failure(&out).ends_with(b"a task without a recipe must be a leaf"));
    let mut named = member.clone();
    named.recipe = Some(b"child".as_slice().into());
    let out = create(&mut h, Party::Task(1), Some(9), Box::new([named.clone()]));
    assert!(failure(&out).ends_with(b"no such gathering edge"));
    let out = h.send(make(Box::new([named])));
    assert!(failure(&out).ends_with(b"a procedure step cannot name a recipe"));
    let mut carrying = member.clone();
    carrying.recipes = Some(Box::new(recipes(1, 3)));
    let out = h.send(make(Box::new([carrying])));
    assert!(failure(&out).ends_with(b"only a work's root can carry recipes"));
    assert!(h.domain.task(2).is_none());

    let out = h.send(make(Box::new([member])));
    let row = h.domain.task(2).unwrap_or_else(|| panic!("application delegate not made: {out:?}"));
    assert_eq!((row.work, row.recipe.as_deref()), (1, None));
    assert!(row.application_delegate);
}

#[test]
fn gathering_edges_and_procedure_children_have_distinct_origins() {
    let mut h = Harness::new();
    let gathering = RecipeExecutor::Procedure { connector: u16::MAX, code: 2 };
    let mut set = recipes(1, 3);
    set.recipes[0].template.executor = gathering;
    set.recipes[0].template.flags.ended_by = crate::EndedBy::Requester;
    set.recipes[0].delegates = Box::new([]);
    set.recipes[0].gathers = Some(b"child".as_slice().into());
    let symbol = crate::Symbol { connector: 1, symbol: 1 };
    set.recipes[1].template.resources = Box::new([symbol]);
    let mut start = root(set);
    start.executor = Executor::Procedure { connector: u16::MAX, code: 2 };
    start.flags.ended_by = crate::EndedBy::Requester;
    h.make(vec![start]);
    let out = create(&mut h, Party::Task(1), None, Box::new([child(2, Some(b"child"))]));
    assert!(failure(&out).ends_with(b"no such edge"));
    let mut member = child(3, Some(b"child"));
    let refused = create(&mut h, Party::Task(1), Some(9), Box::new([member.clone()]));
    assert!(failure(&refused).ends_with(b"not made from recipe: resources"));
    member.symbols = Box::new([symbol]);
    create(&mut h, Party::Task(1), Some(9), Box::new([member]));
    assert_eq!(h.domain.task(3).unwrap().recipe.as_deref(), Some(b"child".as_slice()));

    let mut h = Harness::new();
    let mut set = recipes(1, 3);
    set.recipes[0].template.executor = RecipeExecutor::Procedure { connector: 1, code: 1 };
    let mut start = root(set);
    start.executor = Executor::Procedure { connector: 1, code: 1 };
    h.make(vec![start]);
    let (_, _, step) = h.domain.procedure_due(1).unwrap();
    let read = h.domain.procedure_offered(1);
    let mut own = child(4, None);
    own.tracked = Some(1);
    let decision = crate::ProcedureDecision {
        card: None,
        batch: Box::new([own]),
        ..crate::ProcedureDecision::new(crate::StepEnd::Wait)
    };
    let out = h.send(Event::Procedure { reads_project: false, reply_to: to(), task: 1, step, read, decision });
    let row = h.domain.task(4).unwrap_or_else(|| panic!("procedure child not made: {out:?}"));
    assert_eq!((row.work, row.recipe.as_deref()), (1, None));
}

#[test]
fn a_procedure_outside_work_starts_separate_works_in_one_step() {
    let mut h = Harness::new();
    let mut start = task(1, &[]);
    start.executor = Executor::Procedure { connector: 1, code: 1 };
    h.make(vec![start]);
    let set = recipes(1, 3);
    let mut first = child(2, Some(b"start"));
    first.recipes = Some(Box::new(set.clone()));
    let mut second = child(4, Some(b"start"));
    second.recipes = Some(Box::new(set.clone()));
    procedure_step(&mut h, Box::new([first, child(3, None), second]));
    for number in [2, 4] {
        let row = h.domain.task(number).expect("new work root");
        assert_eq!((row.work, row.recipe.as_deref()), (number, Some(b"start".as_slice())));
        assert_eq!(row.requester, Party::Task(1));
        assert_eq!(h.domain.work(number), Some(&set));
    }
    let ordinary = h.domain.task(3).expect("ordinary procedure child");
    assert_eq!((ordinary.work, ordinary.recipe.as_deref()), (0, None));
    h.restart();
    assert_eq!(h.domain.work(2), Some(&set));
    assert_eq!(h.domain.work(4), Some(&set));
}

#[test]
fn a_procedure_in_work_cannot_start_another_work_in_its_step() {
    let mut h = Harness::new();
    let mut set = recipes(1, 3);
    set.recipes[0].template.executor = RecipeExecutor::Procedure { connector: 1, code: 1 };
    let mut start = root(set);
    start.executor = Executor::Procedure { connector: 1, code: 1 };
    h.make(vec![start]);
    let mut member = child(3, Some(b"start"));
    member.recipes = Some(Box::new(recipes(1, 3)));
    let out = procedure_step(&mut h, Box::new([child(2, None), member]));
    let problem = out
        .iter()
        .find_map(|request| match request {
            Request::ProcedureRefused { problem, .. } => Some(problem),
            _ => None,
        })
        .expect("step refused");
    assert!(problem.recipe.as_deref().expect("recipe refusal").ends_with(b"only a work's root can carry recipes"));
    assert!(h.domain.task(2).is_none());
    assert!(h.domain.task(3).is_none());
}

fn procedure_step(h: &mut Harness, batch: Box<[New]>) -> Vec<Request> {
    let (_, _, step) = h.domain.procedure_due(1).expect("procedure is due");
    let read = h.domain.procedure_offered(1);
    let decision =
        crate::ProcedureDecision { card: None, batch, ..crate::ProcedureDecision::new(crate::StepEnd::Wait) };
    h.send(Event::Procedure { reads_project: false, reply_to: to(), task: 1, step, read, decision })
}

#[test]
fn a_gathering_recipe_can_name_its_closer() {
    const CLOSE: crate::Closer = crate::Closer { connector: 1, code: 6 };
    let mut h = Harness::new();
    let mut set = recipes(1, 1);
    set.recipes[0].template.executor = RecipeExecutor::Procedure { connector: u16::MAX, code: 2 };
    set.recipes[0].template.flags.ended_by = crate::EndedBy::Closer(CLOSE);
    set.recipes[0].delegates = Box::new([]);
    let mut start = root(set);
    start.executor = Executor::Procedure { connector: u16::MAX, code: 2 };
    start.flags.ended_by = crate::EndedBy::Closer(CLOSE);
    start.authority.delegation.kinds = Box::new([crate::AuthorityExecutor::Procedure(CLOSE.code)]);
    let _made = create(&mut h, Party::Person(9), Some(9), Box::new([start]));
    assert_eq!(h.domain.task(1).expect("admitted gathering recipe").flags.ended_by, crate::EndedBy::Closer(CLOSE));
    let mut member = child(2, None);
    member.tracked = Some(1);
    let _made = create(&mut h, Party::Task(1), None, Box::new([member]));
    assert_eq!(h.domain.task(2).expect("application work within the gathering").work, 1);
}

// Just below the report floor in the people design, section 7.
const SHORT_REPORT: u32 = 255;
const REPORT_LIMITS: crate::Limits = crate::Limits { result_bytes: SHORT_REPORT + 1, ..super::revisions::LIMITS };
const REPORT_ADDRESSES: [crate::PersonAddress; 2] = [crate::PersonAddress::Person(9), crate::PersonAddress::Role(1)];

fn person_recipe_set(address: crate::PersonAddress) -> Recipes {
    let mut set = recipes(1, 1);
    let template = &mut set.recipes[1].template;
    template.executor = RecipeExecutor::Person(address);
    template.contract = crate::Contract::Report { words: SHORT_REPORT };
    set
}

#[test]
fn short_person_report_templates_are_refused_in_new_work() {
    const REQUESTER: Party = Party::Person(9);
    for address in REPORT_ADDRESSES {
        let mut h = Harness::new();
        h.env.limits = REPORT_LIMITS;
        let out = create(&mut h, REQUESTER, None, Box::new([root(person_recipe_set(address))]));
        assert_eq!(failure(&out), b"Work sample, creator recipe (none), requested recipe child: invalid template");
    }
}

#[test]
fn a_stored_work_keeps_its_short_person_report_template() {
    const WORK: u64 = 1;
    const PROJECT: u32 = 1;
    const CHARTERS: u64 = 0;
    for address in REPORT_ADDRESSES {
        let mut h = Harness::new();
        let row = crate::WorkRecord {
            root: WORK,
            project: PROJECT,
            charters: CHARTERS,
            start: b"start".as_slice().into(),
            recipes: Box::new(person_recipe_set(address)),
        };
        assert_eq!(crate::recipes::restore(&mut h.domain, &REPORT_LIMITS, row), Ok(()));
    }
}

#[test]
fn work_keeps_empty_and_full_utf8_shown_names() {
    const ROOT: u64 = 1;
    // Two bytes per character, filling the recipe shown-name limit.
    const CHARACTERS: usize = 60;
    let empty: Box<[u8]> = Box::new([]);
    for shown in [empty, "é".as_bytes().repeat(CHARACTERS).into_boxed_slice()] {
        let mut h = Harness::new();
        let mut set = recipes(1, 1);
        set.shown = shown.clone();
        h.make(vec![root(set)]);
        assert_eq!(h.domain.work(ROOT).expect("admitted work").shown, shown);
    }
}

#[test]
fn a_batch_charges_the_work_recipes_shown_name() {
    const SHOWN_BYTES: usize = 120; // The full shown name (recipes.md, 2).
    let mut member = root(recipes(1, 1));
    let empty = crate::batch_bytes(core::slice::from_ref(&member)).expect("batch with no shown name");
    member.recipes.as_mut().expect("work recipes").shown = Box::new([b'x'; SHOWN_BYTES]);
    let with_shown = crate::batch_bytes(core::slice::from_ref(&member)).expect("batch with shown name");
    assert_eq!(with_shown, empty + skein_lib::len_u64(SHOWN_BYTES));
    let title = vec![b'x'; skein_lib::usize_of(ORIGIN_TITLE_BYTES)].into_boxed_slice();
    member.recipes.as_mut().expect("work recipes").origin = Some(WorkOrigin { task: 30, party: 9, title });
    assert_eq!(crate::batch_bytes(&[member]), Some(with_shown + u64::from(ORIGIN_TITLE_BYTES)));
}

#[test]
fn invalid_work_definitions_name_the_section_two_fault() {
    use crate::InvalidRecipe;
    const OVER_SHOWN_BYTES: usize = 121; // One past the shown-name limit (recipes.md, 2).
    for (fault, words) in [
        (InvalidRecipe::Name, b"invalid name".as_slice()),
        (InvalidRecipe::ShownBound, b"shown name exceeds its bound"),
        (InvalidRecipe::ShownText, b"shown name is not UTF-8"),
        (InvalidRecipe::Source, b"source exceeds its bound"),
        (InvalidRecipe::Count, b"recipe count is outside 1 to 8"),
        (InvalidRecipe::Duplicate, b"repeated recipe name"),
        (InvalidRecipe::Parameters, b"invalid parameters"),
        (InvalidRecipe::Delegates, b"invalid delegation edges"),
        (InvalidRecipe::Gathers, b"invalid gathering edge"),
        (InvalidRecipe::Template, b"invalid template"),
    ] {
        let mut h = Harness::new();
        let mut set = recipes(1, 3);
        match fault {
            InvalidRecipe::Name => set.recipes[0].name = b"Start".as_slice().into(),
            InvalidRecipe::ShownBound => set.shown = Box::new([b'x'; OVER_SHOWN_BYTES]),
            InvalidRecipe::ShownText => set.shown = Box::new([0xff]),
            InvalidRecipe::Source => set.source = Box::new([b' '; 257]),
            InvalidRecipe::Origin | InvalidRecipe::Kinds => unreachable!("each has its own admission test"),
            InvalidRecipe::Count => set.recipes = Box::new([]),
            InvalidRecipe::Duplicate => set.recipes[0].name = set.recipes[1].name.clone(),
            InvalidRecipe::Parameters => {
                set.recipes[0].parameters = Box::new([crate::Parameter::Bytes { name: 1, value: Box::new([255]) }]);
            }
            InvalidRecipe::Delegates => set.recipes[0].delegates[0].recipe = b"wrong".as_slice().into(),
            InvalidRecipe::Gathers => set.recipes[0].gathers = Some(b"child".as_slice().into()),
            InvalidRecipe::Template => set.recipes[0].template.flags.ended_by = crate::EndedBy::Requester,
        }
        if fault == InvalidRecipe::Duplicate {
            // Keep the edge valid so duplicate, not missing target, is the refusal.
            set.recipes[0].delegates = Box::new([]);
        }
        let out = create(&mut h, Party::Person(9), None, Box::new([root(set)]));
        let reason = failure(&out);
        assert!(reason.starts_with(b"Work sample, creator recipe (none), requested recipe "));
        assert!(reason.ends_with(words), "{fault:?}: {reason:?}");
        assert!(h.domain.task(1).is_none());
    }
}

#[test]
fn ended_work_membership_does_not_depend_on_executor_label_or_listed_flag() {
    const GATHERING: Executor = Executor::Procedure { connector: u16::MAX, code: 2 };
    const PERSON: crate::PersonAddress = crate::PersonAddress::Person(9);
    const CHANGE: Executor = Executor::Procedure { connector: 1, code: 1 };
    let agent = RecipeExecutor::Agent(RecipeCharter::Deployment(1));
    let small_report = crate::Contract::Report { words: 32 };
    let change = crate::Contract::Change { connector: 1, kind: 2, words: 32, choices: Box::new([]) };
    for (executor, recipe_executor, contract, label, listed) in [
        (Executor::Agent { charter: 1 }, agent, small_report.clone(), 0, false),
        (CHANGE, RecipeExecutor::Procedure { connector: 1, code: 1 }, change, 5, true),
        (GATHERING, RecipeExecutor::Procedure { connector: u16::MAX, code: 2 }, small_report, 7, false),
        (
            Executor::Person(PERSON),
            RecipeExecutor::Person(PERSON),
            crate::Contract::Report { words: crate::REPORT_FLOOR },
            11,
            false,
        ),
    ] {
        let mut h = Harness::with_person_reports();
        let mut set = recipes(1, 1);
        let template = &mut set.recipes[0].template;
        template.executor = recipe_executor;
        template.contract = contract.clone();
        template.label = label;
        template.flags.listed = listed;
        if executor == GATHERING {
            template.flags.ended_by = crate::EndedBy::Requester;
        }
        let flags = template.flags;
        let mut new = root(set);
        new.executor = executor;
        new.contract = contract;
        new.label = label;
        new.flags = flags;
        h.make(vec![new]);
        assert_eq!(h.domain.task(1).expect("admitted recipe root").work, 1);
        end(&mut h, 1);
        assert_end_indexes(&h, 1, true, listed);
    }
}

fn assert_end_indexes(h: &Harness, task: u64, root: bool, listed: bool) {
    let crate::Stored::Ended(row) = &h.stored[&crate::Key::Ended(task)] else { panic!("ended task") };
    let index = crate::EndedWorkByProject { project: row.project, ended_at: row.ended_at.unwrap(), task };
    assert_eq!(h.stored.get(&index.key()), root.then_some(&crate::Stored::EndedWorkByProject(index)));
    let listed_key =
        crate::EndedByProject { project: row.project, label: row.label, ended_at: index.ended_at, task }.key();
    assert_eq!(h.stored.contains_key(&listed_key), listed);
}

#[test]
fn a_detached_member_keeps_its_work_after_the_root_ends_and_restarts() {
    let mut h = Harness::new();
    let (starting, next) = (7, 8);
    h.domain.set_project_charters(1, starting);
    let mut set = recipes(1, 2);
    set.recipes[1].delegates = Box::new([Edge { recipe: b"child".as_slice().into(), at_most: Some(1) }]);
    set.shown = b"Starting work".as_slice().into();
    h.make(vec![root(set.clone())]);
    let mut member = child(2, Some(b"child"));
    member.authority.delegation.kinds = Box::new([crate::AuthorityExecutor::Charter(1)]);
    create(&mut h, Party::Task(1), None, Box::new([member]));
    let out = h.send(Event::Move {
        operation: crate::Move { task: 2, reason: Box::new([]) },
        reply_to: to(),
        person: 9,
        period: 0,
        pool_budget: 100,
        period_budget: 10_000,
    });
    let Some(row) = h.domain.task(2) else { panic!("moved task remains live: {out:?}") };
    assert_eq!(
        (row.requester, row.root, row.work, row.recipe.as_deref()),
        (Party::Person(9), 2, 1, Some(b"child".as_slice()))
    );
    h.domain.set_project_charters(1, next);
    end(&mut h, 1);
    assert_end_indexes(&h, 1, true, false);
    let kept = crate::WorkRecipes {
        name: b"sample".as_slice().into(),
        shown: b"Starting work".as_slice().into(),
        source: b"application source".as_slice().into(),
        revision: 1,
    };
    assert_root_kept(&h, &kept);
    assert_eq!(h.domain.work(2), Some(&set));
    assert!(h.stored.contains_key(&crate::Key::Work(1)));
    h.restart();
    assert_eq!(h.domain.work(2), Some(&set));
    assert_eq!(h.domain.work_charters(2), Some(starting));
    assert!(h.domain.holds_project_charters(1, starting));
    h.domain.project_charters = skein_lib::Map::with_capacity(1);
    h.domain.set_project_charters(1, next);
    set.name = b"newer".as_slice().into();
    set.shown = b"Moved work".as_slice().into();
    set.source = b"newer source".as_slice().into();
    set.revision = 2;
    assert_eq!(move_to(&mut h, 1, set.clone()), Ok(2));
    let mut delegate = child(3, Some(b"child"));
    delegate.funder = Funder::Task(2);
    delegate.numbers.budget = 1;
    delegate.authority.budget.spend = 1;
    delegate.authority.delegation.depth = 2;
    let out = create(&mut h, Party::Task(2), None, Box::new([delegate]));
    let Some(row) = h.domain.task(3) else { panic!("work edge remains usable: {out:?}") };
    assert_eq!((row.work, row.charters, row.recipe.as_deref()), (1, next, Some(b"child".as_slice())));
    assert_eq!(h.domain.task(2).unwrap().charters, starting);
    assert_eq!(h.domain.work(3), Some(&set));
    end(&mut h, 3);
    end(&mut h, 2);
    assert_end_indexes(&h, 2, false, false);
    assert!(!h.domain.holds_project_charters(1, starting));
    assert!(!h.domain.holds_project_charters(1, next));
    assert!(!h.stored.contains_key(&crate::Key::Work(1)));
    assert!(h.domain.work(1).is_none());
    assert_root_kept(&h, &kept);
}

fn assert_root_kept(h: &Harness, kept: &crate::WorkRecipes) {
    let crate::Stored::Ended(row) = &h.stored[&crate::Key::Ended(1)] else { panic!("ended root") };
    assert_eq!(row.kept_recipes.as_deref(), Some(kept));
    let crate::Stored::Summary(summary) = &h.stored[&crate::Key::Summary(1)] else { panic!("root summary") };
    assert_eq!((summary.work, summary.recipe.as_deref()), (1, Some(b"start".as_slice())));
    assert_eq!(summary.kept_recipes.as_ref(), Some(kept));
}
