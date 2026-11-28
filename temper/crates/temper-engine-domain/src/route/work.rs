//! Start and move work at the project's repository revision (temper/docs/design/domain/ways/README.md, 2, 4 and 9).
mod members;
mod models;
mod offers;

use super::{Decision, Domain, Env, Limits, Work, core, forge, forge_route, people, tasks};
use crate::StartWork as Start;
use alloc::boxed::Box;
use skein_lib::{Decimal, Duration, List, Queue, Token, bytes};
use temper_engine_domain_ways::{Resolved, Resolving, Unresolved, WORK_LANDING, WorkValues, resolve};
use temper_protocol_temper_dir::{self as method, Command, Way};

pub(crate) use members::{Making, Member, make};
pub(super) use offers::ways;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Requester {
    Person(u64),
    // The standing role's tool hands the prepared delegate to jig under its call key.
    #[expect(dead_code, reason = "the standing role tools are wired separately")]
    Task(u64),
}

#[derive(Debug)]
pub(crate) enum Refusal {
    Unread,
    NotOffered(Box<[u8]>),
    NotFitting(Box<[u8]>),
    Unresolved(Unresolved),
    Damaged { revision: u64, fault: method::Fault },
    Approval(Box<[u8]>),
    Words(Box<[u8]>),
    Core(people::Refusal),
}

pub(crate) enum Prepared {
    Party {
        ask: Box<people::Ask>,
        description: forge::WorkDescription,
    },
    #[expect(dead_code, reason = "the standing role tools use the prepared delegate in a separate change")]
    Task {
        delegate: Box<core::Delegate>,
        description: forge::WorkDescription,
    },
}

#[derive(Clone, Copy, Debug, Hash)]
pub(super) struct Admission {
    pub request: Token,
    pub token: Token,
    pub retention: Duration,
}

pub(super) fn admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    person: u64,
    call: Start,
) {
    let project = call.project;
    let prepared = start(domain, env, decision, Requester::Person(person), call);
    match prepared {
        Ok(Prepared::Party { ask, description }) => {
            let mut out = Queue::uncapped();
            let ready = domain.forge.work_creation(
                &crate::translate::environment_forge(env),
                admission.request,
                admission.token,
                admission.retention,
                description,
                &mut out,
            );
            forge_route::outputs(domain, env, decision, &mut out);
            if ready {
                domain.work.push(Work::Core(core::Event::ApplicationPart { request: admission.request, ask }));
            }
        }
        Ok(Prepared::Task { .. }) => unreachable!("a person's start is a party ask"),
        Err(why) => refuse(domain, env, decision, admission, project, why),
    }
}

/// Resolve a start once. A party's creation belongs to its application part; a task's
/// creation belongs to its authenticated tool call, not to a new sign-in or key.
pub(crate) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    requester: Requester,
    call: Start,
) -> Result<Prepared, Refusal> {
    let project = call.project;
    let person = person(domain, project, requester)?;
    if let Some(parent) = call.milestone {
        if call.command != Command::Goal || call.way.is_some() || requester != Requester::Person(person) {
            return Err(words(b"a milestone's way decides the goal; do not name a way beside the milestone"));
        }
        let Member { delegate, symbols, ignored } = make(domain, parent, None, Making { call: &call, requester })?;
        let description = description(domain.engine.core().work(parent).expect("member of a work"), ignored);
        let batch = Box::new([members::party(delegate, symbols)?]);
        return Ok(Prepared::Party {
            ask: Box::new(people::Ask::Delegate { project, task: parent, batch }),
            description,
        });
    }
    let catalog = offers::catalog(domain, project)?;
    let way = offers::select(domain, project, &catalog, call.way.as_deref(), call.command)?;
    let resolved = resolution(domain, env, decision, project, person, &catalog, &way, &call.values)?;
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolution includes its start recipe");
    let member = members::fill(domain, requester, None, &resolved.recipes, recipe, &call)?;
    let description = description(&resolved.recipes, member.ignored);
    let mut delegate = member.delegate;
    delegate.recipes = Some(Box::new(resolved.recipes));
    match requester {
        Requester::Person(_) => Ok(Prepared::Party {
            ask: Box::new(people::Ask::Create {
                project,
                batch: Box::new([members::party(delegate, member.symbols)?]),
            }),
            description,
        }),
        Requester::Task(_) => Ok(Prepared::Task { delegate: Box::new(delegate), description }),
    }
}

fn description(recipes: &tasks::Recipes, ignored: Box<[Box<[u8]>]>) -> forge::WorkDescription {
    forge::WorkDescription { way: recipes.name.clone(), source: recipes.source.clone(), ignored }
}

fn person(domain: &Domain, project: u32, requester: Requester) -> Result<u64, Refusal> {
    match requester {
        // Application admission has checked this person's role in the named project.
        Requester::Person(person) => Ok(person),
        Requester::Task(task) => {
            let row = domain.tasks().task(task).ok_or(Refusal::Core(people::Refusal::Unknown))?;
            let tasks::Party::Person(person) = row.requester else {
                return Err(words(b"the task has no person requester"));
            };
            if row.project != project {
                return Err(Refusal::Core(people::Refusal::Unknown));
            }
            Ok(person)
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "the selected way, its revision and the work's own values are separate")]
fn resolution(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    person: u64,
    catalog: &offers::Catalog,
    way: &Way,
    values: &WorkValues,
) -> Result<Resolved, Refusal> {
    let (revision, source, ways) = catalog.parts();
    forge_route::project_charters::ensure(domain, env, decision, project, revision);
    let engine = domain.engine.core();
    let mut charters = List::uncapped();
    let mut composed = List::uncapped();
    if let Some(set) = engine.project_charter_set(project, revision) {
        for charter in &set.charters {
            if engine.charter_named(&charter.settings).is_some() {
                charters.push(charter.name.clone()).expect("the project bounds its charter set");
            }
        }
        for charter in &set.composed {
            if engine.charter_named(&charter.settings).is_some() {
                composed.push((charter.way.clone(), charter.recipe.clone())).expect("one per composed recipe");
            }
        }
    }
    let mut deployment = List::with_capacity(64);
    for charter in &domain.forge.deployment_charters().offered {
        if let Some(number) = engine.charter_named(&charter.name) {
            deployment.push((charter.name.clone(), number)).expect("bounded deployment charters");
        }
    }
    let mut shapes = List::with_capacity(3);
    for number in [1, 2, 8] {
        let Some(shape) = engine.current.template(number) else {
            return Err(words(b"the deployment lacks the chat, goal or milestone template"));
        };
        if let tasks::Contract::Report { .. } = shape.contract {
            shapes.push(shape.clone()).expect("the three creation shapes");
        } else {
            return Err(words(b"the deployment's chat, goal and milestone templates must report"));
        }
    }
    let classes = domain.forge.project_classes(project);
    let questions = match domain.forge.project_questions(project) {
        super::forge_change::Route::None => method::Questions::None,
        super::forge_change::Route::Up => method::Questions::Up,
    };
    let input = Resolving {
        way,
        ways,
        stock: ways.is_none(),
        name: way.name.clone(),
        source: source.into(),
        revision,
        questions,
        classes: &classes,
        values,
        charters: charters.as_slice(),
        composed: composed.as_slice(),
        deployment: deployment.as_slice(),
        shapes: shapes.as_slice(),
        text_bytes: env.limits.tasks.spec_bytes,
        requester: tasks::PersonAddress::Person(person),
        forge: domain.config.forge_connector,
    };
    let resolved = match resolve(&input) {
        Ok(resolved) => resolved,
        Err(why) => return Err(Refusal::Unresolved(why)),
    };
    if let Some(why) = super::kinds::work_signers(domain, project, &resolved.approvals) {
        return Err(Refusal::Approval(why));
    }
    Ok(resolved)
}

pub(super) fn move_admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    person: u64,
    task: u64,
) {
    let Some(row) = domain.tasks().task(task) else {
        refuse(domain, env, decision, admission, 0, Refusal::Core(people::Refusal::Unknown));
        return;
    };
    let project = row.project;
    let recipes = match moving(domain, env, decision, person, task) {
        Ok(recipes) => recipes,
        Err(why) => return refuse(domain, env, decision, admission, project, why),
    };
    let mut out = Queue::uncapped();
    let ready = domain.forge.opening(
        &crate::translate::environment_forge(env),
        admission.request,
        admission.token,
        admission.retention,
        None,
        &mut out,
    );
    forge_route::outputs(domain, env, decision, &mut out);
    if ready {
        assert!(domain.moving_work.is_none(), "one move within the admission decision");
        domain.moving_work = Some((task, admission.request));
        domain.work.push(Work::Core(core::Event::MoveRecipes { root: task, recipes }));
    }
}

fn moving(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    person: u64,
    task: u64,
) -> Result<Box<tasks::Recipes>, Refusal> {
    let engine = domain.engine.core();
    let row = domain.tasks().task(task).ok_or(Refusal::Core(people::Refusal::Unknown))?;
    if row.requester != tasks::Party::Person(person) {
        return Err(words(b"only the work's requester can move it"));
    }
    if row.work != task {
        return Err(words(b"name the work's root task to move it"));
    }
    let Some(held) = engine.work(task) else { return Err(words(b"the task has no way")) };
    let Some(command) = offers::command(domain.config.forge_connector, row.executor, row.flags) else {
        return Err(words(b"the work has no start command"));
    };
    let project = row.project;
    let catalog = offers::catalog(domain, project)?;
    let way = offers::select(domain, project, &catalog, Some(&held.name), command)?;
    let values = landing_values(&held.parameters)?;
    let resolved = resolution(domain, env, decision, project, person, &catalog, &way, &values)?;
    Ok(Box::new(resolved.recipes))
}

fn landing_values(parameters: &[tasks::Parameter]) -> Result<WorkValues, Refusal> {
    for parameter in parameters {
        if let tasks::Parameter::Bytes { name: WORK_LANDING, value } = parameter {
            let Ok(landing) = method::read_landing(value) else {
                return Err(words(b"the work's retained landing values no longer read"));
            };
            return Ok(WorkValues {
                ci: landing.ci,
                up_to_date: landing.up_to_date,
                approvals: landing.approvals,
                ..WorkValues::EMPTY
            });
        }
    }
    Err(words(b"the work has no retained landing values"))
}

pub(super) fn moved(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    root: u64,
    result: Result<u64, tasks::MoveRefusal>,
) {
    let Some((task, request)) = domain.moving_work.take() else { return };
    assert_eq!(root, task, "the core answered the reserved move");
    let answer = match result {
        Ok(revision) => forge::WorkOutcome::Moved { revision },
        Err(why) => forge::WorkOutcome::Refused { words: move_words(&why) },
    };
    let mut out = Queue::uncapped();
    domain.forge.work_moved(&crate::translate::environment_forge(env), request, answer, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}

fn move_words(why: &tasks::MoveRefusal) -> Box<[u8]> {
    match why {
        tasks::MoveRefusal::Stale => b"the work is already at this revision or a newer one".as_slice().into(),
        tasks::MoveRefusal::Unknown => b"the work no longer runs".as_slice().into(),
        tasks::MoveRefusal::Missing(name) => {
            bytes::concat(&[b"the new way lacks the work's live recipe `", name, b"`"])
        }
        tasks::MoveRefusal::Invalid(fault) => match &fault.recipe {
            Some(name) => bytes::concat(&[b"the new way has an invalid recipe `", name, b"`"]),
            None => b"the new way's recipes are not valid".as_slice().into(),
        },
    }
}

fn words(value: &[u8]) -> Refusal {
    Refusal::Words(value.into())
}

#[expect(clippy::disallowed_methods, reason = "the way parser gives UTF-8 diagnostics")]
fn refuse(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    project: u32,
    why: Refusal,
) {
    use forge::{ApplicationOutcome as Answer, WorkOutcome as Work};
    let answer = match why {
        Refusal::Core(why) => Answer::CoreRefused(why),
        Refusal::Unread => Answer::Work(Work::Unread),
        Refusal::NotOffered(words) | Refusal::NotFitting(words) | Refusal::Approval(words) | Refusal::Words(words) => {
            Answer::Work(Work::Refused { words: bounded_refusal(words) })
        }
        Refusal::Unresolved(why) => Answer::Work(Work::Refused { words: unresolved(why) }),
        Refusal::Damaged { revision, fault } => {
            let words = bytes::concat(&[b"the way does not resolve: ", &offers::fault_words(&fault)]);
            super::diagnostics::emit(
                domain,
                crate::Fact::ProjectCharters(crate::ProjectChartersDiagnostic {
                    project,
                    revision,
                    fault: crate::ProjectChartersFault::Unreadable {
                        path: fault.path,
                        line: fault.line,
                        why: ::core::str::from_utf8(&fault.why).unwrap_or("not UTF-8").into(),
                    },
                }),
            );
            Answer::Work(Work::Refused { words: bounded_refusal(words) })
        }
    };
    let mut out = Queue::uncapped();
    domain.forge.opening(
        &crate::translate::environment_forge(env),
        admission.request,
        admission.token,
        admission.retention,
        Some(answer),
        &mut out,
    );
    forge_route::outputs(domain, env, decision, &mut out);
}

fn bounded_refusal(words: Box<[u8]>) -> Box<[u8]> {
    bounded_text(words, skein_lib::usize_of(temper_client_protocol_wire::v1::CEILINGS.work_refused_words))
}

fn bounded_text(words: Box<[u8]>, limit: usize) -> Box<[u8]> {
    if !bytes::is_utf8(&words) {
        return bytes::utf8_replaced(words.get(..words.len().min(limit)).expect("prefix within words"));
    }
    if words.len() > limit {
        return bytes::utf8_prefix(&words, limit).into();
    }
    words
}

fn unresolved(why: Unresolved) -> Box<[u8]> {
    match why {
        Unresolved::NoCharter(name) => {
            bytes::concat(&[b"the way does not resolve: charter `", &name, b"` isn't offered"])
        }
        Unresolved::TooLarge => b"the way does not resolve: its record is too large".as_slice().into(),
        Unresolved::Approval(approval) => bytes::concat(&[
            b"the way does not resolve: invalid approval for role ",
            Decimal::of(u64::from(approval.role)).as_bytes(),
        ]),
    }
}
