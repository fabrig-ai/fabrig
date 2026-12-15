//! Gatherings wait for their requester's word, never a step (tasks/gatherings.md, 2–5).
use jig_domain_tasks::{self as t, Event, Executor, Funder, Party, Phase, TaskResult};
use jig_tasks_world::{LIMITS, PERSON, PERSON_PARTY, Reply, World, response, task};
use skein_lib::Wall;

#[path = "gathering_reach.rs"]
mod reach;

const GATHERING: u64 = 1;
const PARTY_DELEGATE: u64 = 2;
const ROOT_DELEGATE: u64 = 10;
const CLOSE: t::Closer = t::Closer { connector: 1, code: 6 };
const CLOSED_WORDS: &[u8] = b"Milestone T9: x";
const JOINED_WORDS: &[u8] = b"joined work";

fn gathering() -> t::New {
    let mut new = task(1, &[]);
    new.executor = Executor::Procedure { connector: u16::MAX, code: 2 };
    new.flags.ended_by = t::EndedBy::Requester;
    new.contract = t::Contract::Report { words: 64 };
    new
}
fn world() -> World {
    let mut world = World::new(930, t::Limits { result_bytes: 64, ..LIMITS });
    assert_eq!(world.make(PERSON_PARTY, vec![gathering()]), Reply::Made(vec![1]));
    world
}
fn child(number: u64) -> t::New {
    let mut new = task(number, &[]);
    new.funder = Funder::Task(1);
    new.authority.budget.spend = 1;
    new.numbers.budget = 1;
    new
}
fn conclude(world: &mut World, by: u64) {
    assert_eq!(response(world, |reply_to| Event::Conclude { reply_to, by, task: 1 }), Reply::Done);
}
fn finish(world: &mut World, number: u64, result: TaskResult) {
    world.claim_task(number);
    world.terminal(number, t::End::Finished { result, cancel_delegates: false });
    world.settle(number);
}
fn report(world: &mut World, words: &[u8]) {
    world.settle(1);
    assert_eq!(world.results[&1], t::Ending::Done(TaskResult::Report { raised: Box::new([]), words: words.into() }));
}
fn cancel(world: &mut World, task: u64) {
    assert_eq!(
        response(world, |reply_to| Event::Cancel {
            reply_to,
            by: PERSON_PARTY,
            operation: t::Cancel { task, reason: Box::new([]), grace: None, message: None },
        }),
        Reply::Done
    );
}

#[test]
fn a_gathering_is_active_but_never_due_for_a_step() {
    let mut world = world();
    assert!(matches!(world.record(1).phase, Phase::Active(_)));
    assert_eq!(world.procedure_due(1), None);
    assert_eq!(
        response(&mut world, |reply_to| Event::Message {
            reply_to,
            project: 1,
            operation: t::Message {
                task: 1,
                word: t::Word {
                    forced: false,
                    number: 100,
                    from: PERSON_PARTY,
                    kind: t::MessageKind::Words,
                    words: b"wait".as_slice().into(),
                    at: Wall::EPOCH,
                    hits: 1,
                    eligible: true,
                    each: false,
                    passed: None,
                }
            },
        }),
        Reply::Done
    );
    assert_eq!(world.procedure_due(1), None);
    assert_eq!(world.make(Party::Task(1), vec![child(2)]), Reply::Made(vec![2]));
    finish(&mut world, 2, TaskResult::Report { raised: Box::new([]), words: Box::new([1]) });
    assert_eq!(world.procedure_due(1), None);
    assert_eq!(world.record(1).inbox.len(), 1, "party words stay, delegate results do not");
}

#[test]
fn a_gathering_refuses_departures_from_its_shape_without_making_anything() {
    for case in 0..10 {
        let mut world = World::new(931, t::Limits { result_bytes: 64, ..LIMITS });
        let mut new = gathering();
        let mut creator = PERSON_PARTY;
        match case {
            0 => new.flags.ended_by = t::EndedBy::Result,
            1 => {
                new.contract = t::Contract::Verdict {
                    choices: Box::new([t::Verdict { code: 1, words: 8, followups: 0, fields: Box::new([]) }]),
                }
            }
            2 => new.flags.conversation = true,
            3 => new.spec.asks = true,
            4 => {
                assert_eq!(world.make(PERSON_PARTY, vec![task(2, &[])]), Reply::Made(vec![2]));
                new.dependencies = Box::new([2]);
            }
            5 | 9 => {
                assert_eq!(world.make(PERSON_PARTY, vec![task(2, &[])]), Reply::Made(vec![2]));
                creator = Party::Task(2);
                new.funder = Funder::Task(2);
                new.numbers.budget = 1;
                new.authority.budget.spend = 1;
            }
            6 => new.executor = Executor::Procedure { connector: 1, code: 1 },
            7 => creator = Party::Person(0),
            8 => new.spec.parameters = Box::new([t::Parameter::Number { name: 1, value: 1 }]),
            _ => unreachable!(),
        }
        let maker = if case == 5 { Some(PERSON) } else { None };
        assert!(matches!(world.make_with_maker(creator, maker, vec![new]), Reply::Refused(_)), "case {case}");
        assert!(!world.records.contains_key(&t::Key::Live(1)), "case {case}");
    }
}

#[test]
fn concluding_an_empty_gathering_ends_it_with_the_exact_report() {
    let mut world = world();
    conclude(&mut world, PERSON);
    report(&mut world, b"Concluded: 0 done, 0 failed, 0 cancelled.");
}

#[test]
fn concluded_gatherings_keep_the_first_word_refuse_batches_and_end_with_the_last_delegate_after_restart() {
    let mut world = world();
    assert_eq!(world.make(Party::Task(1), vec![child(2), child(3)]), Reply::Made(vec![2, 3]));
    conclude(&mut world, PERSON);
    let first = world.record(1).concluded().expect("concluding word");
    world.env.wall = Wall::from_nanos(200);
    conclude(&mut world, PERSON + 1);
    assert_eq!(world.record(1).concluded(), Some(first));
    assert!(matches!(world.make(Party::Task(1), vec![child(4)]), Reply::Refused(problem)
        if problem.why == t::Refusal::Concluded { at: first.at }));
    finish(&mut world, 2, TaskResult::Report { raised: Box::new([]), words: Box::new([1]) });
    assert!(matches!(world.record(1).phase, Phase::Active(_)));
    world.restart();
    assert_eq!(world.record(1).concluded(), Some(first));
    finish(&mut world, 3, TaskResult::Failure { reason: b"failed".as_slice().into() });
    report(&mut world, b"Concluded: 1 done, 1 failed, 0 cancelled.");
}

#[test]
fn cancelling_a_gathering_closes_its_tree_concluded_or_not() {
    for concluded in [false, true] {
        let mut world = world();
        assert_eq!(world.make(Party::Task(1), vec![child(2)]), Reply::Made(vec![2]));
        if concluded {
            conclude(&mut world, PERSON);
        }
        cancel(&mut world, 1);
        world.settle(2);
        world.settle(1);
        assert!(matches!(world.results[&1], t::Ending::Cancelled { .. }));
        assert!(matches!(world.results[&2], t::Ending::Cancelled { .. }));
    }
}

#[test]
fn a_placed_hold_keeps_a_concluded_gathering_until_lift_or_release() {
    for release in [false, true] {
        let mut world = world();
        world.make(Party::Task(1), vec![child(2)]);
        conclude(&mut world, PERSON);
        assert_eq!(
            response(&mut world, |reply_to| Event::Place {
                reply_to,
                hold: t::PlacedHold {
                    number: 100,
                    project: 1,
                    owner: t::Owner::Party { person: PERSON },
                    mode: t::Mode::Stop,
                    scope: t::Scope::Subtree { task: 1 },
                    reason: Box::from(b"Parked".as_slice()),
                    placed_at: 0,
                    revision: 1,
                    exempt: Box::new([]),
                    lifted: false,
                }
            }),
            Reply::Done
        );
        cancel(&mut world, 2);
        world.settle(2);
        assert!(matches!(world.record(1).phase, Phase::Held { .. }));
        assert!(!world.closing.contains(&1));
        assert_eq!(
            response(&mut world, |reply_to| if release {
                Event::Release {
                    reply_to,
                    by: PERSON_PARTY,
                    operation: t::Release { task: 1, revision: None, again: None, message: None },
                }
            } else {
                Event::Lift { reply_to, by: PERSON_PARTY, hold: 100, revision: 1, with_tasks: true }
            }),
            if release { Reply::Done } else { Reply::Lifted { released: 1 } }
        );
        report(&mut world, b"Concluded: 0 done, 0 failed, 1 cancelled.");
    }
}

#[test]
fn a_gatherings_lifetime_delegates_are_not_bounded_by_its_inbox() {
    let mut world = world();
    world.env.limits.inbox_messages = 2;
    for number in 2..7 {
        assert_eq!(world.make(Party::Task(1), vec![child(number)]), Reply::Made(vec![number]));
        finish(&mut world, number, TaskResult::Report { raised: Box::new([]), words: Box::new([1]) });
    }
    conclude(&mut world, PERSON);
    report(&mut world, b"Concluded: 5 done, 0 failed, 0 cancelled.");
}

#[test]
fn an_amendment_cannot_add_a_dependency_to_a_gathering() {
    let mut world = world();
    world.make(PERSON_PARTY, vec![task(2, &[])]);
    let before = world.records.clone();
    assert!(matches!(
        response(&mut world, |reply_to| Event::Amend {
            reads_project: false,
            reply_to,
            by: PERSON_PARTY,
            places: Box::new([]),
            operation: t::Amend {
                funder: None,
                task: 1,
                message: 100,
                stop_run: false,
                amendment: Box::new(t::Amendment {
                    wake_mark: None,
                    cadence: None,
                    name: None,
                    tracked: None,
                    addressed: None,
                    instructions: None,
                    release: None,
                    spec: None,
                    wake: None,
                    dependencies: Some(Box::new([2])),
                    authority: None,
                    llm: None,
                    reason: Box::new([])
                })
            },
        }),
        Reply::Refused(_)
    ));
    assert_eq!(world.records, before);
}

fn with_closer() -> t::New {
    let mut new = gathering();
    new.flags.ended_by = t::EndedBy::Closer(CLOSE);
    new.authority.delegation.kinds = Box::new([t::AuthorityExecutor::Procedure(CLOSE.code)]);
    new
}

fn closer_world() -> World {
    let mut world = World::new(932, t::Limits { result_bytes: 64, ..LIMITS });
    assert_eq!(world.make(PERSON_PARTY, vec![with_closer()]), Reply::Made(vec![GATHERING]));
    world
}

fn closer(world: &World) -> u64 {
    world.record(GATHERING).closer.expect("live closer")
}

fn close_step(world: &mut World, task: u64, result: TaskResult) -> Reply {
    jig_tasks_world::step(world, task, t::ProcedureDecision::new(t::StepEnd::Result(result)))
}

fn words(text: &[u8]) -> TaskResult {
    TaskResult::Report { raised: Box::new([]), words: text.into() }
}

fn application_delegate(world: &mut World, budget: u64) {
    let mut new = child(ROOT_DELEGATE);
    new.executor = Executor::Procedure { connector: CLOSE.connector, code: CLOSE.code };
    new.authority.budget.spend = budget;
    new.numbers.budget = budget;
    assert_eq!(world.make_with_maker(Party::Task(GATHERING), None, vec![new]), Reply::Made(vec![ROOT_DELEGATE]));
}

fn finish_application_delegate(world: &mut World) {
    assert_eq!(close_step(world, ROOT_DELEGATE, words(JOINED_WORDS)), Reply::Done);
    world.settle(ROOT_DELEGATE);
}

fn live_party_delegate(world: &mut World) {
    assert_eq!(world.make(Party::Task(GATHERING), vec![child(PARTY_DELEGATE)]), Reply::Made(vec![PARTY_DELEGATE]));
}

#[test]
fn a_gatherings_closer_must_be_in_its_own_delegation() {
    let mut world = World::new(933, t::Limits { result_bytes: 64, ..LIMITS });
    let mut new = with_closer();
    new.authority.delegation.kinds = Box::new([]);
    assert_eq!(
        world.make(PERSON_PARTY, vec![new]),
        Reply::Refused(t::Problem::new(Some(GATHERING), t::Refusal::Executor))
    );
}

#[test]
fn a_gathering_cannot_be_made_as_a_standing_task() {
    let mut world = World::new(934, t::Limits { result_bytes: 64, ..LIMITS });
    let mut new = gathering();
    new.flags.ended_by = t::EndedBy::Standing;
    assert_eq!(
        world.make(PERSON_PARTY, vec![new]),
        Reply::Refused(t::Problem::new(Some(GATHERING), t::Refusal::Contract))
    );
}

#[test]
fn concluding_an_empty_gathering_makes_one_as_allowed_closer() {
    let mut world = closer_world();
    conclude(&mut world, PERSON);
    let number = closer(&world);
    let first = world.record(GATHERING).concluded();
    conclude(&mut world, PERSON + 1);
    let parent = world.record(GATHERING);
    let closer = world.record(number);
    assert!(matches!(parent.phase, Phase::Active(_)));
    assert_eq!(parent.concluded(), first);
    assert_eq!(parent.closer, Some(number));
    assert_eq!(parent.delegates.as_ref(), &[number]);
    assert_eq!(world.procedure_due(GATHERING), None);
    assert_eq!(closer.executor(), Executor::Procedure { connector: CLOSE.connector, code: CLOSE.code });
    assert_eq!(closer.requester, Party::Task(GATHERING));
    assert_eq!(closer.funder, Funder::Task(GATHERING));
    assert_eq!(closer.spec.words.as_ref(), t::CLOSER_WORDS);
    assert_eq!(closer.contract, t::Contract::Report { words: 64 });
    let mut authority = with_closer().authority;
    authority.delegation.depth -= 1;
    assert_eq!(closer.authority, authority);
    assert_eq!(closer.numbers.budget, with_closer().numbers.budget);
}

#[test]
fn a_restored_gathering_ends_with_its_live_closers_report() {
    let mut world = closer_world();
    conclude(&mut world, PERSON);
    let number = closer(&world);
    world.restart();
    assert_eq!(closer(&world), number);
    assert_eq!(close_step(&mut world, number, words(CLOSED_WORDS)), Reply::Done);
    world.settle(number);
    report(&mut world, CLOSED_WORDS);
    let t::Stored::Ended(row) = &world.records[&t::Key::Ended(GATHERING)] else { panic!("ended gathering") };
    assert_eq!(row.ended_delegates, t::Endings::ZERO);
}

#[test]
fn a_concluded_gathering_awaits_root_work_before_making_its_closer() {
    let mut world = closer_world();
    live_party_delegate(&mut world);
    conclude(&mut world, PERSON);
    let at = world.record(GATHERING).concluded().expect("concluded").at;
    assert_eq!(
        world.make(Party::Task(GATHERING), vec![child(ROOT_DELEGATE)]),
        Reply::Refused(t::Problem::new(Some(GATHERING), t::Refusal::Concluded { at }))
    );
    application_delegate(&mut world, 1);
    finish(&mut world, PARTY_DELEGATE, words(JOINED_WORDS));
    assert_eq!(world.record(GATHERING).closer, None);
    finish_application_delegate(&mut world);
    assert_eq!(world.record(closer(&world)).requester, Party::Task(GATHERING));
}

#[test]
fn new_root_work_keeps_a_live_closer_from_finishing() {
    let mut world = closer_world();
    conclude(&mut world, PERSON);
    let number = closer(&world);
    // A procedure that spends nothing needs no new reservation after AsAllowed.
    application_delegate(&mut world, 0);
    assert_eq!(world.record(number).waiting_on.as_ref(), &[ROOT_DELEGATE]);
    assert_eq!(
        close_step(&mut world, number, words(CLOSED_WORDS)),
        Reply::Refused(t::Problem::naming(Some(number), t::Refusal::Kept, &[ROOT_DELEGATE]))
    );
    finish_application_delegate(&mut world);
    assert_eq!(close_step(&mut world, number, words(CLOSED_WORDS)), Reply::Done);
}

#[test]
fn a_concluding_report_counts_only_work_joined_by_parties() {
    let mut world = world();
    live_party_delegate(&mut world);
    conclude(&mut world, PERSON);
    application_delegate(&mut world, 1);
    world.restart();
    finish(&mut world, PARTY_DELEGATE, words(JOINED_WORDS));
    finish_application_delegate(&mut world);
    report(&mut world, b"Concluded: 1 done, 0 failed, 0 cancelled.");
}

fn concluded_closer_world() -> (World, u64) {
    let mut world = closer_world();
    conclude(&mut world, PERSON);
    let number = closer(&world);
    (world, number)
}

fn closer_hold(world: &World, number: u64, outcome: &str) {
    let row = world.record(GATHERING);
    let explanation = t::hold_words(None, row).expect("closer's ending holds the gathering");
    assert!(explanation.bytes.starts_with(format!("Closer {number} {outcome}.").as_bytes()));
    assert_eq!(row.tries(), t::Tries::NONE);
    assert_eq!(row.closer, None);
}

#[test]
fn a_failed_closer_holds_through_restart_and_release_makes_another() {
    let (mut world, number) = concluded_closer_world();
    let result = TaskResult::Failure { reason: b"stuck".as_slice().into() };
    assert_eq!(close_step(&mut world, number, result), Reply::Done);
    world.settle(number);
    let held = world.record(GATHERING).phase.clone();
    world.restart();
    assert_eq!(world.record(GATHERING).phase, held);
    closer_hold(&world, number, "failed");
    assert_eq!(
        response(&mut world, |reply_to| Event::Release {
            reply_to,
            by: PERSON_PARTY,
            operation: t::Release { task: GATHERING, revision: None, again: None, message: None },
        }),
        Reply::Done
    );
    assert_ne!(closer(&world), number);
}

#[test]
fn a_cancelled_closer_holds_its_gathering_until_the_requester_cancels() {
    let (mut world, number) = concluded_closer_world();
    cancel(&mut world, number);
    world.settle(number);
    closer_hold(&world, number, "was cancelled");
    cancel(&mut world, GATHERING);
    world.settle(GATHERING);
    assert!(matches!(world.results[&GATHERING], t::Ending::Cancelled { .. }));
}

fn recipe(name: &[u8], member: &t::New) -> t::Recipe {
    let executor = match member.executor {
        Executor::Agent { charter } => t::RecipeExecutor::Agent(t::RecipeCharter::Deployment(charter)),
        Executor::Procedure { connector, code } => t::RecipeExecutor::Procedure { connector, code },
        other => panic!("not an executor in these recipes: {other:?}"),
    };
    t::Recipe {
        name: name.into(),
        template: t::RecipeTemplate {
            executor,
            contract: member.contract.clone(),
            flags: member.flags,
            label: member.label,
            shallower: 1,
            budget: t::TemplateBudget::Given,
            deadline: t::TemplateDeadline::Given,
            tracked: None,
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

fn work(member: &mut t::New, set: &[u8], recipes: Box<[t::Recipe]>) {
    member.recipe = Some(recipes[0].name.clone());
    member.recipes = Some(Box::new(t::Recipes {
        origin: None,
        name: set.into(),
        shown: Box::new([]),
        source: Box::new([]),
        revision: 1,
        parameters: Box::new([]),
        recipes,
    }));
}

#[test]
fn an_independent_work_uses_its_own_edges_without_spending_its_parents_edge() {
    const EXIT: &[u8] = b"exit";
    const JOIN: &[u8] = b"join";
    for in_work in [false, true] {
        let mut world = World::new(940, t::Limits { result_bytes: 64, ..LIMITS });
        world.carve_pool(0, 1_000);
        let mut parent = task(1, &[]);
        let mut ordinary = child(4);
        ordinary.authority.delegation.depth = 1;
        if in_work {
            let mut start = recipe(b"chat", &parent);
            start.delegates = Box::new([t::recipes::Edge { recipe: EXIT.into(), at_most: Some(1) }]);
            ordinary.recipe = Some(EXIT.into());
            work(&mut parent, b"chat", Box::new([start, recipe(EXIT, &ordinary)]));
        }
        let mut independent = gathering();
        independent.number = 2;
        independent.authority.delegation.depth = 2;
        independent.funder = Funder::Pool { project: 1, person: PERSON, period: 0 };
        let mut start = recipe(EXIT, &independent);
        start.gathers = Some(JOIN.into());
        let mut joined = child(3);
        joined.funder = Funder::Task(2);
        joined.authority.delegation.depth = 1;
        joined.recipe = Some(JOIN.into());
        work(&mut independent, b"hand-it-over", Box::new([start, recipe(JOIN, &joined)]));

        assert_eq!(world.make(PERSON_PARTY, vec![parent]), Reply::Made(vec![1]));
        assert_eq!(world.make_with_maker(Party::Task(1), Some(PERSON), vec![independent]), Reply::Made(vec![2]));
        let root = world.record(2);
        assert_eq!(
            (root.work, root.recipe.as_deref(), root.requester, root.root, root.depth),
            (2, Some(EXIT), Party::Task(1), 1, 1)
        );
        assert_eq!(world.record(1).made, 2);
        assert!(world.record(1).recipe_counts.is_empty());
        assert_eq!(world.make(Party::Task(2), vec![joined]), Reply::Made(vec![3]));
        assert_eq!(world.record(3).work, 2);
        assert_eq!(world.make(Party::Task(1), vec![ordinary]), Reply::Made(vec![4]));
        assert_eq!(world.record(4).work, u64::from(in_work));

        if in_work {
            assert_eq!(
                response(&mut world, |reply_to| Event::Move {
                    operation: t::Move { task: 2, reason: Box::new([]) },
                    reply_to,
                    person: PERSON,
                    period: 0,
                    pool_budget: 1_000,
                    period_budget: 10_000,
                }),
                Reply::Done
            );
            let root = world.record(2);
            assert_eq!((root.work, root.requester), (2, PERSON_PARTY));
        }
        finish(&mut world, 3, TaskResult::Report { raised: Box::new([]), words: Box::new([1]) });
        cancel(&mut world, 2);
        world.settle(2);
        let index = |task| {
            let t::Stored::Ended(row) = &world.records[&t::Key::Ended(task)] else { panic!("ended task {task}") };
            t::EndedWorkByProject { project: 1, ended_at: row.ended_at.unwrap(), task }
        };
        let nested = index(2);
        assert_eq!(world.records.get(&nested.key()), Some(&t::Stored::EndedWorkByProject(nested)));
        assert!(!world.records.contains_key(&index(3).key()));
    }
}

#[test]
fn a_run_and_a_procedure_step_cannot_start_their_own_work() {
    for procedure in [false, true] {
        let mut world = World::new(941, LIMITS);
        let mut parent = task(1, &[]);
        if procedure {
            parent.executor = Executor::Procedure { connector: 1, code: 1 };
        }
        let mut nested = child(2);
        let start = recipe(b"start", &nested);
        work(&mut nested, b"nested", Box::new([start]));
        assert_eq!(world.make(PERSON_PARTY, vec![parent]), Reply::Made(vec![1]));
        let reply = if procedure {
            response(&mut world, |reply_to| Event::Procedure {
                reply_to,
                task: 1,
                step: 1,
                read: None,
                reads_project: false,
                decision: t::ProcedureDecision {
                    card: None,
                    batch: Box::new([nested]),
                    ..t::ProcedureDecision::new(t::StepEnd::Wait)
                },
            })
        } else {
            world.make_with_maker(Party::Task(1), None, vec![nested])
        };
        assert!(matches!(&reply, Reply::Refused(problem) if problem.recipe.is_some()), "{procedure}: {reply:?}");
        assert!(!world.records.contains_key(&t::Key::Live(2)));
        assert!(!world.records.contains_key(&t::Key::Work(2)));
    }
}
