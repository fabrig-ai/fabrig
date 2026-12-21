//! Creation checks and preparation use the held project charter.
use super::*;
use crate::documents::{AgentKindMark, task_from_row};
use crate::engine::application;
use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use crate::routing::run::parts::{offered_kinds, project_words, run_instructions};
use crate::settings::{self as s, Overlay};
use jig_domain_contract as contract;
use jig_domain_contract::ops;
use jig_domain_core_vocabulary::documents::summary::AgentRunNames;
use tasks::{CharterRef, CharterScope, Executor, Reasons};

mod delegate_funding;
mod following;
mod kinds;
mod run_names;

pub(in crate::tests) const PROJECT: u32 = 3;
const PARENT: u64 = 1;
const CHILD: u64 = 2;
const REQUESTED: Executor = Executor::Agent { charter: 2 };
const CAREFUL: Executor = Executor::Agent { charter: 33 };
const WHOLE_WORDS: &[u8] = b"Deployment instructions.";
pub(in crate::tests) const PROJECT_WORDS: &[u8] = b"Be careful.";
pub(in crate::tests) const FIRST_PART: &[u8] = b"Read the spec.";
const REVISION: u64 = 8;
const NEXT_SET: u64 = 9;
const KEY: CallKey = CallKey { task: PARENT, attempt: 1, completion: 1, position: 0 };

fn fixture(resources: &[u16]) -> (Core, Env<Limits>) {
    fixture_with_roles(resources, &[0, 1, PROJECT])
}

pub(in crate::tests) fn fixture_with_roles(resources: &[u16], roles: &[u32]) -> (Core, Env<Limits>) {
    fixture_with_room(resources, roles, 2)
}

fn fixture_with_room(resources: &[u16], roles: &[u32], room: u32) -> (Core, Env<Limits>) {
    fixture_with_marks(resources, roles, room, Box::new([]))
}

fn fixture_with_marks(resources: &[u16], roles: &[u32], room: u32, marks: Box<[AgentKindMark]>) -> (Core, Env<Limits>) {
    fixture_with_names(resources, roles, room, marks, Box::new([]), b"careful")
}

fn fixture_with_names(
    resources: &[u16],
    roles: &[u32],
    room: u32,
    marks: Box<[AgentKindMark]>,
    runs: Box<[AgentRunNames]>,
    own_name: &[u8],
) -> (Core, Env<Limits>) {
    let mut cfg = config(17);
    cfg.settings.agent_kind_marks = marks;
    cfg.settings.agent_run_names = runs;
    let mut careful_model = scripted_model();
    careful_model.name = b"careful-model".as_slice().into();
    cfg.settings.models = Box::new([scripted_model(), careful_model.clone()]);
    let mut implementer = cfg.defaults.charters[0].clone();
    implementer.number = 2;
    implementer.name = Some(NAME.into());
    implementer.policy.resume = false;
    implementer.policy.instructions = WHOLE_WORDS.into();
    let mut careful = implementer.clone();
    careful.number = 33;
    careful.name = Some(own_name.into());
    careful.policy.model = careful_model;
    careful.hosts = fleet::Kinds::Engine;
    cfg.defaults.charters = Box::new([cfg.defaults.charters[0].clone(), implementer, careful]);
    let kinds: Box<[authority::Executor]> = Box::new([
        authority::Executor::Charter(1),
        authority::Executor::Charter(2),
        authority::Executor::Charter(33),
        authority::Executor::Procedure(1),
    ]);
    cfg.defaults.rules.ceiling.delegation.kinds = kinds.clone();
    cfg.seed_projects[0].policy.policy.ceiling.delegation.kinds = kinds.clone();
    cfg.seed_projects[0].policy.policy.roles[0].authority.delegation.kinds = kinds;
    let mut project = cfg.seed_projects[0].clone();
    project.number = PROJECT;
    project.name = Box::from("project-3");
    cfg.seed_projects = Box::new([cfg.seed_projects[0].clone(), project]);
    let mut limits = limits();
    limits.tasks.charters = 3;
    limits.tasks.tasks = room;
    limits.tasks.project_tasks = room;
    limits.tasks.delegates = room.checked_sub(1).expect("fixture has a root slot");
    if room > 2 {
        limits.tasks.inbox_messages = 16;
        limits.tasks.inbox_bytes = 1_024;
        limits.people.requests = 8;
    }
    limits.run_bytes = 4096;
    limits.authority.projects = 2;
    limits.authority.executors = 4;
    limits.people.projects = 3;
    limits.tasks.executor_kinds = 4;
    let declarations = fixture_declarations(&cfg, resources, &[], &[]);
    let mut core = core_with_roles(cfg, &limits, &declarations, roles);
    let env = Env { limits, now: Time::ZERO, wall: Wall::EPOCH };
    fill::signed_in(&mut core, &env);
    drop(step(
        &mut core,
        &env,
        CoreEvent::Application(application::In::Period { project: PROJECT, period: 1, budget: 1000, next: None }),
    ));
    core.counters.deployment.tasks = PARENT;
    (core, env)
}

pub(in crate::tests) fn take(core: &mut Core, env: &Env<Limits>, revision: u64, settings: &[u8], instructions: &[u8]) {
    let mut input = set(revision);
    input.project = PROJECT;
    input.charters[0].settings = settings.into();
    input.charters[0].instructions = instructions.into();
    input.charters[0].parts[0].instructions = FIRST_PART.into();
    assert!(saved(
        &step(
            core,
            env,
            CoreEvent::Application(application::In::Charters { set: input.clone(), followers: Box::new([]) })
        ),
        &input
    ));
}

fn make(core: &mut Core, env: &Env<Limits>, new: tasks::New) -> Queue<Output> {
    step(
        core,
        env,
        CoreEvent::Tasks(tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(520)),
            creator: tasks::Party::Deployment { project: PROJECT },
            batch: Box::new([new]),
        }),
    )
}

fn member(core: &Core, number: u64, funder: tasks::Funder) -> tasks::New {
    let mut member = new_row(core, number, funder, None);
    member.project = PROJECT;
    member.executor = REQUESTED;
    member.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    member
}

const PERIOD: tasks::Funder = tasks::Funder::Period { project: PROJECT, period: 1 };

fn maker(core: &Core, executor: Executor) -> tasks::New {
    let mut parent = new_row(core, PARENT, PERIOD, None);
    parent.project = PROJECT;
    parent.executor = executor;
    parent
}

fn delegate(core: &Core) -> Delegate {
    let row = member(core, CHILD, tasks::Funder::Task(PARENT));
    Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: row.charter_scope,
        executor: row.executor,
        spec: row.spec,
        contract: row.contract,
        authority: row.authority,
        deadline: row.deadline,
        llm: row.llm,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: None,
        tracked: None,
        label: row.label,
        flags: row.flags,
        budget: people::Budget::Named,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Path {
    Party,
    Run,
    Procedure,
    Recurring,
    Proposal,
}

const PATHS: [Path; 5] = [Path::Party, Path::Run, Path::Procedure, Path::Recurring, Path::Proposal];

fn party(core: &mut Core, env: &Env<Limits>, key: u8, ask: jig_domain_people::PartyIntent) -> Queue<Output> {
    step(
        core,
        env,
        CoreEvent::Act {
            act: Box::new({
                let intent = ask;
                ops::Act {
                    by: ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(u64::from(key))),
                        sign_in: 10,
                        key: [key; 16],
                    },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::new([]),
        },
    )
}

fn parent(core: &mut Core, env: &Env<Limits>, row: tasks::New) {
    let out = make(core, env, row);
    assert!(core.tasks.task(PARENT).is_some(), "parent made: {out:?}");
}

fn create(core: &mut Core, env: &Env<Limits>, path: Path) -> Queue<Output> {
    match path {
        Path::Party => {
            let mut member = fixtures::member(b"child", 10);
            member.executor = people::TaskExecutor::Agent { charter: 2 };
            party(
                core,
                env,
                72,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                    ops::Op::Create { batch: ops::Batch::People(Box::new([member])) },
                ),
            )
        }
        Path::Run => {
            parent(core, env, maker(core, Executor::Agent { charter: 1 }));
            core.runs.seed_proof(PARENT, RunProof::claimed(PARENT, 1, 1, None, fleet::HostKind::Worker));
            let batch = Box::new([delegate(core)]);
            step(
                core,
                env,
                CoreEvent::run_act(
                    KEY,
                    ReplyTo::new(Token::new(73)),
                    PROJECT,
                    ops::Op::Create { batch: ops::Batch::Tasks(batch) },
                    None,
                ),
            )
        }
        Path::Procedure => {
            parent(core, env, maker(core, Executor::Procedure { connector: 1, code: 1 }));
            let (_, _, step_number) = core.tasks.procedure_due(PARENT).expect("procedure due");
            let batch = Box::new([delegate(core)]);
            connector_step(
                core,
                env,
                1,
                contract::Up::Procedures(contract::procedures::Up::Step {
                    task: PARENT,
                    step: step_number,
                    code: 1,
                    decision: ProcedureStep {
                        card: None,
                        ops: Box::new([ops::Op::Create { batch: ops::Batch::Tasks(batch) }]),
                        ..ProcedureStep::new(StepEnd::Wait)
                    },
                }),
            )
        }
        Path::Recurring => {
            let mut row = maker(core, Executor::Procedure { connector: RECURRING, code: 1 });
            row.numbers.budget = 0;
            row.recurring = Some(Box::new(tasks::RecurringTemplate {
                key: 1,
                batch: Box::new([member(core, 1, PERIOD)]),
                overlap: tasks::RecurringOverlap::Skip,
            }));
            // The set is judged at each occurrence, not baked into the template.
            send_task(
                core,
                &env.limits,
                tasks::Event::Make {
                    reads_project: false,
                    maker: None,
                    places: Box::new([]),
                    reply_to: ReplyTo::new(Token::new(74)),
                    creator: tasks::Party::Deployment { project: PROJECT },
                    batch: Box::new([row]),
                },
            );
            assert!(core.tasks.task(PARENT).is_some(), "recurring root made");
            step(core, env, CoreEvent::Tasks(tasks::Event::TickRecurring { task: PARENT, period: 1 }))
        }
        Path::Proposal => {
            parent(core, env, maker(core, Executor::Agent { charter: 1 }));
            let proposal = 9;
            send_task(
                core,
                &env.limits,
                tasks::Event::Propose {
                    reply_to: ReplyTo::new(Token::new(75)),
                    proposal: tasks::Proposal {
                        number: proposal,
                        proposer: PARENT,
                        project: PROJECT,
                        action: tasks::ProposalAction::Batch(Box::new([member(core, CHILD, PERIOD)])),
                        reason: b"room".as_slice().into(),
                        as_holder: true,
                        state: tasks::ProposalState::Pending {
                            holder: tasks::ProposalHolder::Person(1),
                            since: env.wall,
                            holding: None,
                        },
                    },
                },
            );
            assert!(core.tasks.proposal(PARENT, proposal).is_some(), "proposal offered");
            party(
                core,
                env,
                76,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                    ops::Op::DecideProposal {
                        proposer: Proposer::Task(PARENT),
                        proposal,
                        decision: people::ProposalDecision::Accept,
                        running: None,
                    },
                ),
            )
        }
    }
}

fn expect_bound(core: &Core, executor: Executor, revision: u64) -> &tasks::TaskRecord {
    let row = core.tasks.task(CHILD).expect("child made");
    assert_eq!(row.executor(), executor);
    assert_eq!(row.charters, revision);
    assert_eq!(row.scope().cloned(), Some(CharterRef::Project(NAME.into())));
    row
}

#[test]
fn every_creation_path_binds_the_task_to_the_newest_project_set() {
    for path in PATHS {
        let (mut core, env) = fixture(&[]);
        take(&mut core, &env, REVISION, NAME, PROJECT_WORDS);
        let made = create(&mut core, &env, path);
        assert!(core.tasks.task(CHILD).is_some(), "{path:?}: {made:?}");
        expect_bound(&core, REQUESTED, REVISION);
    }
}

const PROJECT_ONLY: &[u8] = b"project-only";
const UNAVAILABLE: u32 = 99;

fn named_scope() -> CharterRef {
    CharterRef::Project(PROJECT_ONLY.into())
}

fn composed_scope() -> CharterRef {
    CharterRef::Composed { way: b"sample".as_slice().into(), recipe: b"child".as_slice().into() }
}

fn named_sets(core: &mut Core, env: &Env<Limits>, revision: u64, settings: &[u8], words: &[u8]) {
    let mut input = set(revision);
    input.project = PROJECT;
    input.charters[0].name = PROJECT_ONLY.into();
    input.charters[0].settings = settings.into();
    input.charters[0].instructions = words.into();
    input.composed = Box::new([composed(settings, words)]);
    assert!(saved(
        &step(
            core,
            env,
            CoreEvent::Application(application::In::Charters { set: input.clone(), followers: Box::new([]) })
        ),
        &input
    ));
}

#[test]
fn explicit_references_bind_before_the_executor_number_or_authority() {
    for reference in [named_scope(), composed_scope()] {
        for (settings, offered) in [(None, false), (Some(b"missing".as_slice()), false), (Some(b"careful"), true)] {
            let (mut core, env) = fixture(&[]);
            assert!(core.charter_named(PROJECT_ONLY).is_none() && core.charter(UNAVAILABLE).is_none());
            if let Some(settings) = settings {
                named_sets(&mut core, &env, REVISION, settings, PROJECT_WORDS);
            } else {
                take(&mut core, &env, REVISION, NAME, PROJECT_WORDS);
            }
            let mut member = fixtures::member(b"child", if offered { 10 } else { u64::MAX });
            member.executor = people::TaskExecutor::Agent { charter: UNAVAILABLE };
            member.charter = Some(reference.clone());
            let out = party(
                &mut core,
                &env,
                72,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                    ops::Op::Create { batch: ops::Batch::People(Box::new([member])) },
                ),
            );
            if offered {
                let Some(row) = core.tasks.task(CHILD) else { panic!("{reference:?}: {out:?}") };
                assert_eq!((row.executor(), row.charters, row.scope()), (CAREFUL, REVISION, Some(&reference)));
                assert_eq!(&*words(&core, Reasons::FIRST), b"Be careful.\n\nFirst words");
            } else {
                expect_refused(&core, &out, Path::Party);
            }
        }
    }
}

#[test]
fn unbound_creations_keep_the_requested_charter() {
    for (installed, executor, scope) in [
        (false, REQUESTED, CharterScope::Project),
        (true, Executor::Agent { charter: 1 }, CharterScope::Project),
        (true, CAREFUL, CharterScope::Project),
        (true, REQUESTED, CharterScope::Deployment),
    ] {
        let (mut core, env) = fixture(&[]);
        if installed {
            take(&mut core, &env, REVISION, b"careful", PROJECT_WORDS);
        }
        let mut new = member(&core, CHILD, PERIOD);
        new.executor = executor;
        new.charter_scope = scope;
        let out = make(&mut core, &env, new);
        let Some(row) = core.tasks.task(CHILD) else { panic!("{out:?}") };
        assert_eq!(row.executor(), executor);
        assert_eq!(row.scope(), None);
        assert_eq!(row.charters, if installed { REVISION } else { 0 });
    }
}

#[test]
fn a_chip_takes_its_scope_from_the_task_binding() {
    for (requested, charter_scope, executor, scope) in [
        (REQUESTED, CharterScope::Project, CAREFUL, Some(NAME)),
        (CAREFUL, CharterScope::Project, CAREFUL, None),
        (REQUESTED, CharterScope::Deployment, REQUESTED, None),
    ] {
        let (mut core, env) = fixture(&[]);
        take(&mut core, &env, REVISION, b"careful", PROJECT_WORDS);
        let mut new = member(&core, CHILD, PERIOD);
        new.executor = requested;
        new.charter_scope = charter_scope;
        let out = make(&mut core, &env, new);
        let Some(row) = core.tasks.task(CHILD) else { panic!("{out:?}") };
        let chip = chip_from_row_with_core(&core, &env.limits, row).unwrap();
        assert_eq!((chip.details.executor, chip.details.scope.as_deref()), (executor, scope));
    }
}

fn choice(model: u8) -> tasks::LlmChoice {
    tasks::LlmChoice {
        later: None,
        account: None,
        main: Some(tasks::ModelEffort { model, effort: Some(0), speed: None }),
        subagents: Some(Box::new([])),
    }
}

#[test]
fn settings_remap_the_executor_models_and_hosts_but_not_the_scope() {
    let (mut core, env) = fixture(&[]);
    take(&mut core, &env, REVISION, b"careful", PROJECT_WORDS);
    let mut new = member(&core, CHILD, PERIOD);
    let implementer = core.tasks.charter_models(2, core.tasks.newest()).unwrap()[0];
    let careful = core.tasks.charter_models(33, core.tasks.newest()).unwrap()[0];
    assert_ne!(implementer, careful);
    new.llm = Some(choice(implementer));
    let refused = make(&mut core, &env, new.clone());
    assert!(core.tasks.task(CHILD).is_none());
    let mut why = None;
    for request in &refused {
        if let Output::Port(Request::Now(now)) = request
            && let Peer::Application(application::Out::RequestRefused { problem, .. }) = now
        {
            why = Some(problem.why);
        }
    }
    assert_eq!(why, Some(tasks::Refusal::Llm { model: implementer, why: tasks::LlmFault::Charter }), "{refused:?}");
    new.llm = Some(choice(careful));
    let made = make(&mut core, &env, new);
    assert!(core.tasks.task(CHILD).is_some(), "{made:?}");
    expect_bound(&core, CAREFUL, REVISION);
    assert_eq!(core.charter_of(CHILD).hosts, fleet::Kinds::Engine);
    assert_eq!(core.charter_version(CHILD).unwrap().charter, 33);
}

fn setting(core: &mut Core, env: &Env<Limits>, value: s::Value, running: s::Running) -> u32 {
    change_charter(core, env, 2, value, running)
}

pub(in crate::tests) fn change_charter(
    core: &mut Core,
    env: &Env<Limits>,
    charter: u32,
    value: s::Value,
    running: s::Running,
) -> u32 {
    core.reclaim();
    let against = core.settings.current().newest();
    let next = against.checked_add(1).unwrap();
    let key = u8::try_from(next).unwrap();
    let out = step(core, env, {
        let change = Box::new(s::Change {
            against,
            items: Box::new([s::Item { setting: s::Setting::Charter(charter), edit: s::Edit::Set(value) }]),
            running,
        });
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(500_u64.checked_add(u64::from(key)).unwrap())),
                    sign_in: 10,
                    key: [key; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [key; 32],
                    projects: crate::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(Carrying::Settings(change)),
            models: Box::new([]),
        }
    });
    assert_eq!(core.settings.current().newest(), next, "{out:?}");
    next
}

fn overlay(words: &[u8], parts: Box<[CharterPart]>) -> Overlay {
    Overlay { instructions: words.into(), parts, ..Overlay::empty() }
}

fn words(core: &Core, reasons: Reasons) -> Box<[u8]> {
    let row = core.tasks.task(CHILD).expect("live task");
    run_instructions(core.charter_of(CHILD), project_words(core, CHILD), row.instructions(), reasons, false)
}

#[test]
fn a_bound_run_takes_project_words_then_the_overlay_and_selected_parts() {
    let (mut core, env) = fixture(&[]);
    setting(&mut core, &env, s::Value::Overlay(Box::new(overlay(b"Use the box.", Box::new([])))), s::Running::Stays);
    take(&mut core, &env, REVISION, NAME, PROJECT_WORDS);
    let made = create(&mut core, &env, Path::Party);
    assert!(core.tasks.task(CHILD).is_some(), "{made:?}");
    assert_eq!(words(&core, Reasons::FIRST).as_ref(), b"Be careful.\n\nUse the box.\n\nRead the spec.");
    assert_eq!(words(&core, Reasons::QUESTION).as_ref(), b"Be careful.\n\nUse the box.");
    assert_eq!(
        offered_kinds(core.charter_of(CHILD), project_words(&core, CHILD), false, Reasons::FIRST, false),
        Reasons::EMPTY
    );
    assert_eq!(core.charter_of(CHILD).policy.instructions.as_ref(), b"Deployment instructions.\n\nUse the box.");
    let amended = step(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Amend {
            reads_project: false,
            operation: tasks::Amend {
                funder: None,
                task: CHILD,
                message: 1,
                stop_run: false,
                amendment: Box::new(tasks::Amendment {
                    wake_mark: None,
                    cadence: None,
                    name: None,
                    tracked: None,
                    addressed: None,
                    release: None,
                    spec: None,
                    wake: None,
                    dependencies: None,
                    authority: None,
                    llm: None,
                    reason: b"Task words".as_slice().into(),
                    instructions: Some(b"Amended instructions.".as_slice().into()),
                }),
            },
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(521)),
            by: tasks::Party::Person(1),
        }),
    );
    assert_eq!(words(&core, Reasons::FIRST).as_ref(), b"Amended instructions.", "{amended:?}");
}

#[test]
fn whole_empty_and_resuming_charters_take_only_their_applicable_words() {
    for (overlay_words, resume, project, expected) in [
        (None, false, PROJECT_WORDS, b"Be careful.\n\nRead the spec.".as_slice()),
        (Some(b"Use the box.".as_slice()), false, b"".as_slice(), b"Use the box.\n\nRead the spec.".as_slice()),
        (Some(b"Use the box.".as_slice()), true, PROJECT_WORDS, b"Be careful.\n\nUse the box.".as_slice()),
    ] {
        let (mut core, env) = fixture(&[]);
        if let Some(added) = overlay_words {
            let mut value = overlay(added, Box::new([]));
            value.resume = Some(resume);
            setting(&mut core, &env, s::Value::Overlay(Box::new(value)), s::Running::Stays);
        }
        take(&mut core, &env, REVISION, NAME, project);
        let made = create(&mut core, &env, Path::Party);
        assert!(core.tasks.task(CHILD).is_some(), "{made:?}");
        assert_eq!(words(&core, Reasons::FIRST).as_ref(), expected);
    }
}

#[test]
fn moving_settings_keeps_the_set_and_scope_but_takes_the_new_overlay() {
    let (mut core, env) = fixture(&[]);
    let first = overlay(b"Old overlay.", Box::new([]));
    let revision = setting(&mut core, &env, s::Value::Overlay(Box::new(first)), s::Running::Stays);
    take(&mut core, &env, REVISION, NAME, PROJECT_WORDS);
    let made = create(&mut core, &env, Path::Party);
    assert!(core.tasks.task(CHILD).is_some(), "{made:?}");
    take(&mut core, &env, NEXT_SET, b"careful", b"New project words.");
    assert_eq!(words(&core, Reasons::FIRST).as_ref(), b"Be careful.\n\nOld overlay.\n\nRead the spec.");
    let mut value = overlay(b"New overlay.", Box::new([part(Reasons::QUESTION, b"Answer the question.")]));
    value.hosts = Some(fleet::Kinds::Engine);
    let newest = setting(&mut core, &env, s::Value::Overlay(Box::new(value)), s::Running::Moves);
    let row = expect_bound(&core, REQUESTED, REVISION);
    assert_ne!(revision, newest);
    assert_eq!(row.settings.task, newest);
    assert_eq!(core.charter_of(CHILD).hosts, fleet::Kinds::Engine);
    let reasons = Reasons::FIRST.union(Reasons::QUESTION);
    assert_eq!(
        words(&core, reasons).as_ref(),
        b"Be careful.\n\nNew overlay.\n\nRead the spec.\n\nAnswer the question."
    );
}

fn expect_refused(core: &Core, requests: &Queue<Output>, path: Path) {
    use contract::procedures::Ask::StepRefused as ProcedureRefused;
    assert!(core.tasks.task(CHILD).is_none(), "{path:?} must not make a child");
    if path == Path::Recurring {
        assert_eq!(core.tasks.task(PARENT).unwrap().recurring().unwrap().last_period, 0);
        return;
    }
    for request in requests {
        if let Output::Port(Request::Held(held)) = request {
            if let Peer::Party(crate::engine::party::Out::Reply {
                reply:
                    people::Reply::Outcome(people::Outcome::Refused(people::Refused {
                        at: None,
                        why: people::Why::Refusal(people::Refusal::NotOffered),
                    })),
                ..
            }) = held
                && (path == Path::Party || path == Path::Proposal)
            {
                return;
            }
            if let Peer::Hosting(Assemble::Answer { part: CallPart::DelegationRefused(problem), .. }) = held
                && path == Path::Run
                && problem.why == tasks::Refusal::Executor
            {
                return;
            }
        }
        if let Output::Port(Request::Ask(
            _,
            contract::Ask::Procedures(ProcedureRefused {
                why: ops::Refused { at: None, why: ops::Why::Problem(problem) },
                ..
            }),
        )) = request
            && path == Path::Procedure
            && problem.why == tasks::Refusal::Executor
        {
            return;
        }
    }
    panic!("{path:?}: {requests:?}");
}

#[test]
fn an_unoffered_project_binding_refuses_on_every_creation_path() {
    for path in PATHS {
        let (mut core, env) = fixture(&[]);
        take(&mut core, &env, REVISION, b"missing", PROJECT_WORDS);
        let refused = create(&mut core, &env, path);
        expect_refused(&core, &refused, path);
    }
}

#[test]
fn binding_faults_name_the_project_charter_settings_revision_and_bound() {
    use s::binding::{BindingFault, Bound};
    let (mut core, mut env) = fixture(&[]);
    let value = overlay(b"Use the box.", Box::new([part(Reasons::QUESTION, b"Answer the question.")]));
    setting(&mut core, &env, s::Value::Overlay(Box::new(value)), s::Running::Stays);
    take(&mut core, &env, REVISION, b"missing", PROJECT_WORDS);
    assert_eq!(
        core.bind_charter(&env.limits, PROJECT, REQUESTED, CharterScope::Project),
        Err(BindingFault::Project {
            name: NAME.into(),
            settings: b"missing".as_slice().into(),
            revision: REVISION,
            bound: None
        }),
    );
    take(&mut core, &env, NEXT_SET, NAME, PROJECT_WORDS);
    let charter = core.charter(2).unwrap();
    let words = u64::try_from(PROJECT_WORDS.len()).unwrap();
    let deployment = u64::try_from(WHOLE_WORDS.len()).unwrap();
    let policy =
        policy_owned_bytes(&charter.policy).unwrap().checked_sub(deployment).unwrap().checked_add(words).unwrap();
    let parts = parts_owned_bytes(&charter.parts)
        .unwrap()
        .checked_add(parts_owned_bytes(&[part(Reasons::FIRST, FIRST_PART)]).unwrap())
        .unwrap();
    env.limits.run_bytes = u32::try_from(policy.checked_add(parts).unwrap()).unwrap();
    env.limits.tasks.charter_parts = 2;
    core.bind_charter(&env.limits, PROJECT, REQUESTED, CharterScope::Project).unwrap();
    env.limits.run_bytes = env.limits.run_bytes.checked_sub(1).unwrap();
    for bound in [Bound::RunBytes(env.limits.run_bytes), Bound::Parts(1)] {
        assert_eq!(
            core.bind_charter(&env.limits, PROJECT, REQUESTED, CharterScope::Project),
            Err(BindingFault::Project {
                name: NAME.into(),
                settings: NAME.into(),
                revision: NEXT_SET,
                bound: Some(bound)
            }),
        );
        env.limits.tasks.charter_parts = 1;
    }
}

#[test]
fn project_binding_prices_only_the_named_part_of_a_rest_charter() {
    use s::binding::{BindingFault, Bound};
    let (mut core, mut env) = fixture(&[]);
    let mut charter = core.charter(2).unwrap().clone();
    assert!(charter.policy.alternatives.is_empty());
    let named_bytes = policy_owned_bytes(&charter.policy).unwrap();
    charter.rest = true;
    setting(&mut core, &env, s::Value::Charter(Box::new(charter)), s::Running::Stays);
    assert_eq!(core.charter(2).unwrap().policy.alternatives.len(), 1);
    take(&mut core, &env, REVISION, NAME, PROJECT_WORDS);
    let whole = named_bytes - skein_lib::len_u64(WHOLE_WORDS.len())
        + skein_lib::len_u64(PROJECT_WORDS.len())
        + parts_owned_bytes(&[part(Reasons::FIRST, FIRST_PART)]).unwrap();
    env.limits.run_bytes = u32::try_from(whole).unwrap();
    assert!(core.bind_charter(&env.limits, PROJECT, REQUESTED, CharterScope::Project).unwrap().is_some());
    env.limits.run_bytes -= 1;
    assert_eq!(
        core.bind_charter(&env.limits, PROJECT, REQUESTED, CharterScope::Project),
        Err(BindingFault::Project {
            name: NAME.into(),
            settings: NAME.into(),
            revision: REVISION,
            bound: Some(Bound::RunBytes(env.limits.run_bytes)),
        }),
    );
}

#[test]
fn a_creation_waiting_for_holdings_uses_the_newest_set_only_for_the_same_executor() {
    use contract::resources::{Ask as ResourceAsk, Up as ResourceUp};
    for path in [Path::Party, Path::Run, Path::Procedure] {
        for (settings, allowed) in [(NAME, true), (b"careful".as_slice(), false)] {
            let (mut core, env) = fixture(&[1]);
            take(&mut core, &env, REVISION, NAME, PROJECT_WORDS);
            let asked = create(&mut core, &env, path);
            let mut answer = None;
            for request in &asked {
                let Output::Port(Request::Ask(contract::Connector(1), contract::Ask::Resources(ask))) = request else {
                    continue;
                };
                if let ResourceAsk::Holdings { request, executor, .. } = ask {
                    assert_eq!(*executor, REQUESTED);
                    answer =
                        Some(ResourceUp::Holdings { request: *request, holdings: Some(Box::new([])), refused: None });
                } else if let ResourceAsk::DelegateHoldings { request, members, .. } = ask {
                    assert_eq!(members[0].executor, REQUESTED);
                    answer = Some(ResourceUp::DelegateHoldings {
                        request: *request,
                        holdings: Some(Box::new([Box::new([])])),
                        refused: None,
                    });
                } else if let ResourceAsk::ProcedureHoldings { request, members, .. } = ask {
                    assert_eq!(members[0].executor, REQUESTED);
                    answer = Some(ResourceUp::ProcedureHoldings {
                        request: *request,
                        holdings: Some(Box::new([Box::new([])])),
                        refused: None,
                    });
                }
            }
            let Some(answer) = answer else { panic!("{path:?}: {asked:?}") };
            assert!(core.tasks.task(CHILD).is_none());
            take(&mut core, &env, NEXT_SET, settings, b"New project words.");
            let answered = connector_step(&mut core, &env, 1, contract::Up::Resources(answer));
            if allowed {
                assert!(core.tasks.task(CHILD).is_some(), "{path:?}: {answered:?}");
                expect_bound(&core, REQUESTED, NEXT_SET);
            } else {
                expect_refused(&core, &answered, path);
            }
        }
    }
}

fn recipe(name: &[u8], charter: u32, contract: tasks::Contract) -> tasks::Recipe {
    tasks::Recipe {
        name: name.into(),
        template: tasks::RecipeTemplate {
            executor: tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(charter)),
            contract,
            shallower: 1,
            budget: tasks::TemplateBudget::Given,
            deadline: tasks::TemplateDeadline::Given,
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

fn work_recipes(start: tasks::Recipe, child: tasks::Recipe) -> tasks::Recipes {
    let mut start = start;
    start.delegates = Box::new([tasks::recipes::Edge { recipe: child.name.clone(), at_most: Some(2) }]);
    tasks::Recipes {
        origin: None,
        name: b"sample".as_slice().into(),
        shown: b"Change".as_slice().into(),
        source: b"opaque application source".as_slice().into(),
        revision: 1,
        parameters: Box::new([]),
        recipes: Box::new([start, child]),
    }
}

#[test]
fn work_members_carry_the_charter_set_the_work_started_with() {
    const CHARTER_SET: u64 = 2;
    const WORK_MEMBER: u64 = 3;
    const WORK_BUDGET: u64 = 20;
    const AGENT: Executor = Executor::Agent { charter: 1 };
    for (set, expected) in [(None, Some(0)), (Some(CHARTER_SET), Some(CHARTER_SET))] {
        // A tree root, a nested work root and one member two edges below the tree root.
        const TREE_TASKS: u32 = 3;
        const TREE_DEPTH: u32 = 2;
        let (mut core, mut env) = fixture_with_room(&[], &[0, 1, PROJECT], TREE_TASKS);
        env.limits.tasks.tree_tasks = TREE_TASKS;
        env.limits.tasks.depth = TREE_DEPTH;
        if let Some(revision) = set {
            take(&mut core, &env, revision, b"careful", PROJECT_WORDS);
        }
        let tree = maker(&core, AGENT);
        let depth = tree.authority.delegation.depth.checked_sub(1).unwrap();
        parent(&mut core, &env, tree);
        let mut work = new_row(&core, CHILD, tasks::Funder::Task(PARENT), None);
        work.project = PROJECT;
        work.authority.delegation.depth = depth;
        work.authority.budget.spend = WORK_BUDGET;
        work.numbers.budget = WORK_BUDGET;
        let mut child = member(&core, WORK_MEMBER, tasks::Funder::Task(CHILD));
        work.recipe = Some(b"start".as_slice().into());
        child.recipe = Some(b"child".as_slice().into());
        work.recipes = Some(Box::new(work_recipes(
            recipe(b"start", 1, work.contract.clone()),
            recipe(b"child", 2, child.contract.clone()),
        )));
        fixtures::make_batch(&mut core, &env.limits, tasks::Party::Task(PARENT), Box::new([work]));
        fixtures::make_batch(&mut core, &env.limits, tasks::Party::Task(CHILD), Box::new([child]));
        for task in [CHILD, WORK_MEMBER] {
            let context = core.tasks.run_context(task).expect("live work member");
            assert_eq!((context.root, context.work_root, context.work_charters), (PARENT, Some(CHILD), expected));
        }
    }
}

fn application_request(core: &mut Core, env: &Env<Limits>) -> Token {
    let mut out = step(
        core,
        env,
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(Token::new(92)), sign_in: 10, key: [99; 16] },
                people::ApplicationScope::Project(PROJECT),
                ops::Op::Application { connector: 1, digest: [5; 32] },
            )),
            carrying: Some(Carrying::Application { owner: Token::new(93), carried: None, named_tasks: Box::new([]) }),
            models: Box::new([]),
        },
    );
    while let Some(row) = out.pop() {
        if let Output::Port(Request::Ask(_, contract::Ask::Requests(contract::requests::Ask::Decide { request, .. }))) =
            row
        {
            return request;
        }
    }
    panic!("admitted application request");
}

fn application_work(budget: u64) -> people::Member {
    let report = tasks::Contract::Report { words: 16 };
    let mut member = fixtures::member(b"work", budget);
    member.recipe = Some(b"start".as_slice().into());
    member.recipes = Some(Box::new(work_recipes(recipe(b"start", 1, report.clone()), recipe(b"child", 2, report))));
    member
}

#[test]
fn a_work_started_by_the_application_part_publishes_its_recipe_metadata() {
    let (mut core, mut env) = fixture(&[]);
    env.limits.documents.executors = 4;
    let request = application_request(&mut core, &env);
    let member = application_work(20);
    let recipes = member.recipes.as_deref().expect("start recipes").clone();
    let out = connector_step(
        &mut core,
        &env,
        1,
        contract::Up::Requests(contract::requests::Up::Part {
            request,
            intent: contract::requests::PartyIntent::one(
                contract::requests::ApplicationScope::Project(PROJECT),
                ops::Op::Create { batch: ops::Batch::People(Box::new([member])) },
            ),
        }),
    );
    let Some(row) = core.tasks.task(CHILD) else { panic!("application did not create the work: {out:?}") };
    assert_eq!((row.work, row.recipe.as_deref()), (CHILD, Some(b"start".as_slice())));
    assert_eq!(core.work(CHILD), Some(&recipes));
    let doc = task_from_row(&core, &env.limits, 1, row, env.wall).expect("party reads its work");
    let metadata = doc.recipes.expect("work metadata");
    assert_eq!((doc.work, doc.recipe), (CHILD, Some(b"start".as_slice().into())));
    assert_eq!((metadata.name, metadata.source, metadata.revision), (recipes.name, recipes.source, recipes.revision));
    assert_eq!(metadata.shown.as_ref(), b"Change");
}

#[test]
fn a_work_root_reads_the_moved_shown_name() {
    const MOVED_REVISION: u64 = 2;
    let (mut core, mut env) = fixture(&[]);
    env.limits.documents.executors = 4;
    let mut root = maker(&core, Executor::Agent { charter: 1 });
    let mut recipes =
        work_recipes(recipe(b"start", 1, root.contract.clone()), recipe(b"child", 2, delegate(&core).contract));
    root.recipe = Some(b"start".as_slice().into());
    root.recipes = Some(Box::new(recipes.clone()));
    parent(&mut core, &env, root);

    recipes.revision = MOVED_REVISION;
    recipes.shown = b"Fix".as_slice().into();
    drop(step(
        &mut core,
        &env,
        CoreEvent::Application(application::In::MoveRecipes { root: PARENT, recipes: Box::new(recipes) }),
    ));
    let row = core.tasks.task(PARENT).expect("live work root");
    let doc = task_from_row(&core, &env.limits, 1, row, env.wall).expect("party reads its work");
    assert_eq!(doc.recipes.expect("work metadata").shown.as_ref(), b"Fix");
}

fn project_facts(facts: &contract::settings::Facts) -> &contract::settings::Project {
    for row in &facts.projects {
        if row.number == PROJECT {
            return row;
        }
    }
    panic!("project facts");
}

#[test]
fn settings_facts_carry_a_recipe_bound_set_until_the_task_ends() {
    const BOUND: u64 = 1;
    const NEWEST: u64 = 2;
    let (mut core, env) = fixture(&[]);
    named_sets(&mut core, &env, BOUND, NAME, PROJECT_WORDS);
    let mut root = maker(&core, Executor::Agent { charter: 1 });
    let mut start = recipe(b"start", 1, root.contract.clone());
    start.template.executor = tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Project(PROJECT_ONLY.into()));
    let child = recipe(b"child", 2, delegate(&core).contract);
    root.recipe = Some(b"start".as_slice().into());
    root.recipes = Some(Box::new(work_recipes(start, child)));
    parent(&mut core, &env, root);
    let task = core.tasks.task(PARENT).expect("live recipe task");
    assert_eq!(task.charters, BOUND);

    named_sets(&mut core, &env, NEWEST, NAME, b"New words.");
    let facts = s::facts::settings(&core, &[], &env.limits);
    let project = project_facts(&facts);
    assert_eq!(project.charter_set.as_deref(), core.project_charter_set(PROJECT, NEWEST));
    assert_eq!(&*project.older_charter_sets, &[core.project_charter_set(PROJECT, BOUND).unwrap().clone()]);

    drop(step(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(PARENT)),
            by: tasks::Party::Person(1),
            operation: tasks::Cancel { task: PARENT, reason: Box::new([]), grace: None, message: None },
        }),
    ));
    drop(step(&mut core, &env, CoreEvent::Tasks(tasks::Event::EffectsSettled { task: PARENT })));
    drop(step(&mut core, &env, CoreEvent::Tasks(tasks::Event::Settled { task: PARENT })));
    assert!(core.tasks.task(PARENT).is_none(), "the recipe task has ended");
    let facts = s::facts::settings(&core, &[], &env.limits);
    let project = project_facts(&facts);
    assert_eq!(project.charter_set.as_deref(), core.project_charter_set(PROJECT, NEWEST));
    assert!(project.older_charter_sets.is_empty());
}

#[test]
fn a_works_children_bind_its_held_set_until_the_work_moves() {
    let (mut core, mut env) = fixture_with_room(&[], &[0, 1, PROJECT], 4);
    env.limits.tasks.tree_tasks = 8;
    take(&mut core, &env, REVISION, b"careful", PROJECT_WORDS);
    let mut root = maker(&core, Executor::Agent { charter: 1 });
    let child_contract = delegate(&core).contract;
    let mut recipes = work_recipes(recipe(b"start", 1, root.contract.clone()), recipe(b"child", 2, child_contract));
    root.recipe = Some(b"start".as_slice().into());
    root.recipes = Some(Box::new(recipes.clone()));
    parent(&mut core, &env, root);
    take(&mut core, &env, NEXT_SET, NAME, b"next words");
    core.runs.seed_proof(PARENT, RunProof::claimed(PARENT, 1, 1, None, fleet::HostKind::Worker));
    let mut delegate = delegate(&core);
    delegate.recipe = Some(b"child".as_slice().into());
    let out = step(
        &mut core,
        &env,
        CoreEvent::run_act(
            KEY,
            ReplyTo::new(Token::new(73)),
            PROJECT,
            ops::Op::Create { batch: ops::Batch::Tasks(Box::new([delegate])) },
            None,
        ),
    );
    let Some(row) = core.tasks.task(CHILD) else { panic!("child refused: {out:?}") };
    assert_eq!((row.work, row.charters, row.executor()), (PARENT, REVISION, CAREFUL));
    let ordinary = member(&core, 3, PERIOD);
    let out = make(&mut core, &env, ordinary);
    let Some(row) = core.tasks.task(3) else { panic!("non-work task refused: {out:?}") };
    assert_eq!((row.work, row.charters, row.executor()), (0, NEXT_SET, REQUESTED));
    let context = core.tasks.run_context(3).unwrap();
    assert_eq!((context.work_root, context.work_charters), (None, None));

    recipes.revision = 2;
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Application(application::In::MoveRecipes { root: PARENT, recipes: Box::new(recipes) }),
    );
    let mut moved = false;
    while let Some(request) = out.pop() {
        if let Output::Port(Request::Now(now)) = request
            && let Peer::Application(application::Out::RecipesMoved { root, result }) = now
        {
            assert_eq!((root, result), (PARENT, Ok(2)));
            moved = true;
        }
    }
    assert!(moved);
    assert_eq!(core.tasks.task(PARENT).unwrap().charters, REVISION);
    assert_eq!(core.tasks.work_charters(PARENT), Some(NEXT_SET));
    let mut next = member(&core, 4, tasks::Funder::Task(PARENT));
    next.recipe = Some(b"child".as_slice().into());
    let out = step(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Make {
            creator: tasks::Party::Task(PARENT),
            maker: None,
            places: Box::new([]),
            reads_project: false,
            reply_to: ReplyTo::new(Token::new(521)),
            batch: Box::new([next]),
        }),
    );
    let Some(row) = core.tasks.task(4) else { panic!("new recipe child refused: {out:?}") };
    assert_eq!((row.work, row.charters, row.executor()), (PARENT, NEXT_SET, REQUESTED));
}

#[test]
fn project_and_composed_recipes_bind_from_the_works_held_set() {
    for (charter, scope) in [
        (tasks::RecipeCharter::Project(PROJECT_ONLY.into()), named_scope()),
        (tasks::RecipeCharter::Composed, composed_scope()),
    ] {
        let (mut core, env) = fixture(&[]);
        named_sets(&mut core, &env, REVISION, b"careful", PROJECT_WORDS);
        let mut root = maker(&core, Executor::Agent { charter: 1 });
        let mut child = delegate(&core);
        let mut child_recipe = recipe(b"child", 2, child.contract.clone());
        child_recipe.template.executor = tasks::RecipeExecutor::Agent(charter);
        root.recipe = Some(b"start".as_slice().into());
        root.recipes = Some(Box::new(work_recipes(recipe(b"start", 1, root.contract.clone()), child_recipe)));
        parent(&mut core, &env, root);

        named_sets(&mut core, &env, NEXT_SET, b"missing", b"next words");
        core.runs.seed_proof(PARENT, RunProof::claimed(PARENT, 1, 1, None, fleet::HostKind::Worker));
        child.recipe = Some(b"child".as_slice().into());
        child.executor = Executor::Agent { charter: UNAVAILABLE };
        let out = step(
            &mut core,
            &env,
            CoreEvent::run_act(
                KEY,
                ReplyTo::new(Token::new(73)),
                PROJECT,
                ops::Op::Create { batch: ops::Batch::Tasks(Box::new([child])) },
                None,
            ),
        );
        let Some(row) = core.tasks.task(CHILD) else { panic!("child from {scope:?} refused: {out:?}") };
        assert_eq!((row.work, row.charters, row.executor(), row.scope()), (PARENT, REVISION, CAREFUL, Some(&scope)));
        assert_eq!(&*words(&core, Reasons::FIRST), b"Be careful.\n\nFirst words");
    }
}

#[test]
fn a_run_delegate_asks_the_connector_for_its_recipe_symbols() {
    let (mut core, env) = fixture(&[1]);
    let mut root = maker(&core, Executor::Agent { charter: 1 });
    let mut member = delegate(&core);
    let mut child = recipe(b"child", 2, member.contract.clone());
    child.template.resources = Box::new([tasks::Symbol { connector: 1, symbol: 9 }]);
    root.recipe = Some(b"start".as_slice().into());
    root.recipes = Some(Box::new(work_recipes(recipe(b"start", 1, root.contract.clone()), child)));
    parent(&mut core, &env, root);
    core.runs.seed_proof(PARENT, RunProof::claimed(PARENT, 1, 1, None, fleet::HostKind::Worker));
    member.recipe = Some(b"child".as_slice().into());
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::run_act(
            KEY,
            ReplyTo::new(Token::new(73)),
            PROJECT,
            ops::Op::Create { batch: ops::Batch::Tasks(Box::new([member])) },
            None,
        ),
    );
    let mut observed = false;
    while let Some(output) = out.pop() {
        if let Output::Port(Request::Ask(
            contract::Connector(1),
            contract::Ask::Resources(contract::resources::Ask::DelegateHoldings { members, .. }),
        )) = output
        {
            assert_eq!(&*members[0].symbols, &[9]);
            observed = true;
        }
    }
    assert!(observed, "the delegation asks its connector");
}

#[test]
fn proposal_admission_checks_the_work_edge_after_a_move() {
    let (mut core, env) = fixture(&[]);
    let mut root = maker(&core, Executor::Agent { charter: 1 });
    let mut child = member(&core, CHILD, tasks::Funder::Task(PARENT));
    let mut set = work_recipes(recipe(b"start", 1, root.contract.clone()), recipe(b"child", 2, child.contract.clone()));
    root.recipe = Some(b"start".as_slice().into());
    root.recipes = Some(Box::new(set.clone()));
    parent(&mut core, &env, root);
    child.recipe = Some(b"child".as_slice().into());
    let proposed = tasks::ProposalAction::Batch(Box::new([child]));
    assert_eq!(core.check_proposal_recipes(&env.limits, tasks::Party::Task(PARENT), &proposed), Ok(()));
    set.revision = 2;
    set.recipes[0].delegates = Box::new([]);
    drop(step(
        &mut core,
        &env,
        CoreEvent::Application(application::In::MoveRecipes { root: PARENT, recipes: Box::new(set) }),
    ));
    let problem = core.check_proposal_recipes(&env.limits, tasks::Party::Task(PARENT), &proposed).unwrap_err();
    assert_eq!(&*problem.words(), b"Work sample, creator recipe start, requested recipe child: no such edge");
    assert!(core.tasks.task(CHILD).is_none());
}

#[test]
fn a_summary_folds_two_preparing_charters_under_their_project_binding_name() {
    const BINDING_MARK: u8 = 3;
    let marks = Box::new([AgentKindMark { name: PROJECT_ONLY.into(), mark: BINDING_MARK }]);
    let (mut core, env) = fixture_with_marks(&[], &[0, 1, PROJECT], 2, marks);
    for (task, revision, settings, key, executor) in
        [(CHILD, REVISION, b"careful".as_slice(), 72, CAREFUL), (CHILD + 1, NEXT_SET, NAME, 73, REQUESTED)]
    {
        named_sets(&mut core, &env, revision, settings, PROJECT_WORDS);
        let mut member = fixtures::member(b"child", 10);
        member.executor = people::TaskExecutor::Agent { charter: UNAVAILABLE };
        member.charter = Some(named_scope());
        let out = party(
            &mut core,
            &env,
            key,
            jig_domain_people::PartyIntent::one(
                contract::requests::ApplicationScope::Project(PROJECT),
                ops::Op::Create { batch: ops::Batch::People(Box::new([member])) },
            ),
        );
        let Some(row) = core.tasks.task(task) else { panic!("bound task: {out:?}") };
        assert_eq!(row.executor(), executor);
        send_task(&mut core, &env.limits, tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(task)), task });
        assert_eq!(core.tasks.task(task).expect("bound task").phase, tasks::Phase::Active(tasks::Active::Preparing));
    }
    let document = crate::documents::make(
        &core,
        &env.limits,
        1,
        &Subject::Summary { project: PROJECT },
        &Window { rows: 0, after: None },
        env.wall,
    )
    .expect("visible summary");
    let Document::Summary(summary) = document else { panic!("project summary") };
    assert_eq!(summary.names.as_slice(), [SummaryName { name: PROJECT_ONLY.into(), count: 2, mark: BINDING_MARK }]);
}
