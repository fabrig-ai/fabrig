//! Goals in the run's words (domain/agent/tools-goal.md, 1, and domain/agent/agents.md, 2).
use super::{Delegate, Domain, Env, Limits, forge_route::ChangeRefused, work};
use alloc::boxed::Box;
use jig_domain_contract::{Ask, Connector, Up, requests};
use jig_domain_core::engine::Out;
use jig_domain_tasks as tasks;
use skein_lib::{Decimal, Writer};
use temper_engine_domain_forge as forge;

/// The root names an advisor after the caller's words (domain/agent/tools-goal.md, 1).
const ADVISOR_SCOPE: &[u8] =
    b"You are an advisor: you read what your brief asks and report what you found; you change nothing and ask no one.";

use temper_client_protocol_wire::{GOAL_AGREED, GOAL_SCOPE};

const PERSON_WORDS: &[u8] = b"Your person's words, whole:";
const ASK_PLAN: &[u8] =
    b"this work is to be agreed: ask your requester your plan with message, as a question, and wait";

/// Work goals carry a tracked priority; advisors and chats are untracked.
/// The caller owns its plan regardless of who requested it (domain/agent/tools-goal.md, 1).
pub(crate) fn refusal(domain: &Domain, task: u64, advisor: bool, agree: bool) -> Option<&'static [u8]> {
    let row = domain.engine.core().tasks.task(task)?;
    if row.tracked.is_some()
        && row.spec.asks
        && (!row.asked_requester || requester_question(row).is_some())
        && (agree || !advisor)
    {
        Some(ASK_PLAN)
    } else if advisor && agree {
        Some(b"an advisor agrees nothing: set agree or advisor, not both")
    } else if !advisor && row.tracked.is_some() && domain.tasks().work(task).is_none() {
        Some(b"a goal starts an advisor alone: set advisor, or make the change with change")
    } else if advisor && row.tracked.is_none() {
        Some(b"to change a repository, call change; a goal is for work they want to agree first or a survey, and its goal asks for an advisor")
    } else {
        None
    }
}

pub(crate) fn goal(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    context: &tasks::DelegationContext,
    words: Box<[u8]>,
    advisor: bool,
    person_words: Option<Box<[u8]>>,
) -> Result<Delegate, tasks::Refusal> {
    let row = domain.engine.core().tasks.task(task).ok_or(tasks::Refusal::Unknown)?;
    let tasks::Executor::Agent { charter } = row.executor else { return Err(tasks::Refusal::Executor) };
    if context.tasks_left == 1 {
        return Err(tasks::Refusal::Tree);
    }
    if context.authority.delegation.depth == 1 {
        return Err(tasks::Refusal::Depth);
    }
    let spend = goal_spend(context)?;
    if spend <= domain.engine.core().authority.rules().minimum_run_spend {
        return Err(tasks::Refusal::Funding);
    }
    let mut authority =
        temper_engine_domain_translate::goal_authority(domain.config.forge_connector, context, advisor, spend);
    authority.delegation.depth = authority.delegation.depth.saturating_sub(1);
    if advisor {
        authority.notes = tasks::Scopes(0);
        authority.tools.0 &= domain.engine.core().settings.tools.read.0;
        authority.delegation.kinds = Box::new([]);
        authority.delegation.tasks = 0;
        authority.delegation.depth = 0;
    }
    let tracked = if advisor {
        None
    } else if let Some(priority) = row.tracked {
        Some(priority)
    } else {
        // Project queries order lower priorities first, then task number. At the
        // numeric ceiling, the new number follows existing goals of that priority.
        let mut priority = 0;
        for goal in &domain.engine.core().tasks.view_tasks() {
            if goal.project == context.project
                && let Some(existing) = goal.tracked
            {
                priority = priority.max(existing.saturating_add(1));
            }
        }
        Some(priority)
    };
    let agree = person_words.is_some();
    let scope = if advisor { ADVISOR_SCOPE } else { GOAL_SCOPE };
    let words = brief(env.limits.tasks.spec_bytes, words, scope, person_words)?;
    let (label, flags) = if advisor {
        (0, tasks::Flags::PLAIN)
    } else {
        let template = domain.engine.core().current.template(2).ok_or(tasks::Refusal::Unknown)?;
        (template.label, template.flags)
    };
    Ok(Delegate {
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Agent { charter },
        spec: tasks::Spec { job: None, asks: agree, words, parameters: Box::new([]), inputs: Box::new([]) },
        contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
        authority,
        deadline: tasks::Deadline::Named,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: None,
        tracked,
        label,
        flags,
        budget: jig_domain_people::Budget::Named,
    })
}

fn goal_spend(context: &tasks::DelegationContext) -> Result<u64, tasks::Refusal> {
    let spend = context
        .numbers
        .budget
        .checked_sub(context.numbers.spent)
        .ok_or(tasks::Refusal::Funding)?
        .checked_sub(context.numbers.spent_below)
        .ok_or(tasks::Refusal::Funding)?
        .checked_sub(context.numbers.reserved)
        .ok_or(tasks::Refusal::Funding)?
        / 2;
    Ok(spend)
}

/// An advisor in a work cannot take the implicit push holding of an agent task.
pub(super) fn leaf_holdings(domain: &Domain, parent: u64, words: &[u8]) -> bool {
    domain.tasks().work(parent).is_some() && words.ends_with(ADVISOR_SCOPE)
}

pub(super) enum Standing {
    Delegate(Box<Delegate>),
    Propose { batch: Box<[Delegate]>, reason: Box<[u8]> },
}

pub(super) fn standing(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    task: u64,
    context: &tasks::DelegationContext,
    goal: super::tools::GoalTool,
    grant: Option<&temper_protocol_ways::Grant>,
) -> Result<Standing, ChangeRefused> {
    let super::tools::GoalTool { words, work, agree, .. } = goal;
    let mut call = work::tool::creation(context.project, crate::WorkCommand::Goal, words);
    work::tool::apply(&mut call, &work);
    let mut member = work::tool::prepare(domain, env, decision, task, &mut call, grant)?;
    if call.command == crate::WorkCommand::Milestone {
        let reason = milestone_reason(&member, skein_lib::usize_of(env.limits.tasks.message_bytes))?;
        return Ok(Standing::Propose { batch: Box::new([member]), reason });
    }
    if agree {
        member.spec.words = skein_lib::bytes::concat(&[&member.spec.words, b"\n\n", GOAL_AGREED]);
    }
    member.spec.asks = agree;
    let spend = goal_spend(context).or(Err(ChangeRefused::Refusal(tasks::Refusal::Funding)))?;
    Ok(Standing::Delegate(Box::new(work::tool::task_member(member, spend))))
}

fn milestone_reason(member: &Delegate, bound: usize) -> Result<Box<[u8]>, ChangeRefused> {
    use skein_lib::bytes;
    let recipes = member.recipes.as_ref().expect("a milestone way carries its recipes");
    let revision = Decimal::of(recipes.revision);
    let prefix = bytes::concat(&[
        b"Start `",
        &recipes.name,
        b"` (",
        &recipes.source,
        b", revision ",
        revision.as_bytes(),
        b") for ",
    ]);
    let amount = Decimal::of(member.authority.budget.spend);
    let funding = match member.budget {
        jig_domain_people::Budget::Named => {
            bytes::concat(&[b", funded from your pool at the way's amount of ", amount.as_bytes(), b" microdollars"])
        }
        jig_domain_people::Budget::AsAllowed { .. } => b", funded as allowed from your pool".as_slice().into(),
    };
    let room = bound
        .checked_sub(prefix.len().saturating_add(funding.len()))
        .ok_or(ChangeRefused::Refusal(tasks::Refusal::Read))?;
    let words = &member.spec.words;
    let line = words.get(..bytes::find(words, b"\n").unwrap_or(words.len())).expect("first line within the words");
    let title = bytes::utf8_prefix(line.strip_suffix(b"\r").unwrap_or(line), room);
    Ok(bytes::concat(&[&prefix, title, &funding]))
}

pub(super) fn select(domain: &Domain, task: u64, recipe: Option<&[u8]>, advisor: bool) -> Result<(), ChangeRefused> {
    if recipe.is_some() {
        if domain.tasks().work(task).is_none() {
            return Err(ChangeRefused::Words(work::tool::OUTSIDE.into()));
        }
        if advisor {
            return Err(ChangeRefused::Words(b"an advisor is a leaf: omit recipe".as_slice().into()));
        }
    }
    Ok(())
}

pub(super) struct Goal<'a> {
    pub(super) words: Box<[u8]>,
    pub(super) recipe: Option<&'a [u8]>,
    pub(super) advisor: bool,
    pub(super) person_words: Option<Box<[u8]>>,
}

pub(super) fn member(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    context: &tasks::DelegationContext,
    call: Goal<'_>,
) -> Result<Delegate, ChangeRefused> {
    let Goal { words, recipe, advisor, person_words } = call;
    if advisor || domain.tasks().work(task).is_none() {
        return match goal(domain, env, task, context, words, advisor, person_words) {
            Ok(member) => Ok(member),
            Err(why) => Err(ChangeRefused::Refusal(why)),
        };
    }
    let agreed = person_words.is_some();
    // A recipe's agent is not bound to the stock goal's restriction to advisors.
    let brief = match brief(env.limits.tasks.spec_bytes, words, b"", person_words) {
        Ok(words) => words,
        Err(why) => return Err(ChangeRefused::Refusal(why)),
    };
    let mut call = work::tool::creation(context.project, crate::WorkCommand::Goal, brief);
    let spend = goal_spend(context).or(Err(ChangeRefused::Refusal(tasks::Refusal::Funding)))?;
    call.values.budget = Some(tasks::TemplateBudget::Amount(spend));
    let values = work::Making { call: &call, requester: work::Requester::Task(task) };
    match work::make(domain, env.wall, task, recipe, values) {
        Ok(mut member) => {
            member.delegate.spec.asks = agreed;
            Ok(member.delegate)
        }
        Err(why) => Err(work::tool::refused(why)),
    }
}

/// Root lines and caller words are whole; only the person's archived words may be cut.
fn brief(
    bound: u32,
    words: Box<[u8]>,
    scope: &[u8],
    person_words: Option<Box<[u8]>>,
) -> Result<Box<[u8]>, tasks::Refusal> {
    let agreed = if person_words.is_some() { GOAL_AGREED } else { b"" };
    let scope_break = if scope.is_empty() { b"".as_slice() } else { b"\n\n".as_slice() };
    let separator = if agreed.is_empty() {
        b"".as_slice()
    } else if scope.is_empty() {
        b"\n\n".as_slice()
    } else {
        b"\n".as_slice()
    };
    let heading = if person_words.is_some() { PERSON_WORDS } else { b"" };
    let before_heading = if heading.is_empty() { b"".as_slice() } else { b"\n\n".as_slice() };
    let after_heading = if heading.is_empty() { b"".as_slice() } else { b"\n".as_slice() };
    let parts = [words.as_ref(), scope_break, scope, separator, agreed, before_heading, heading, after_heading];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).ok_or(tasks::Refusal::Spec)?;
    }
    let room = skein_lib::usize_of(bound).checked_sub(length).ok_or(tasks::Refusal::Spec)?;
    let person = match person_words {
        Some(bytes) => forge::ResultText { bytes, cut: 0 }
            .fitted(u32::try_from(room).expect("room within spec bound"))
            .ok_or(tasks::Refusal::Spec)?,
        None => Box::new([]),
    };
    length = length.checked_add(person.len()).ok_or(tasks::Refusal::Spec)?;
    let mut writer = Writer::new(length);
    for part in parts {
        writer.put(part).expect("measured goal brief");
    }
    writer.put(&person).expect("measured person's words");
    Ok(writer.finish())
}

pub(crate) fn change_refusal(domain: &Domain, task: u64) -> Option<Box<[u8]>> {
    let row = domain.engine.core().tasks.task(task)?;
    if !row.spec.asks {
        return None;
    }
    if !row.asked_requester {
        return Some(ASK_PLAN.into());
    }
    let number = Decimal::of(requester_question(row)?);
    let label = b"wait for the answer to question ";
    let mut writer = Writer::new(label.len().checked_add(number.as_bytes().len()).expect("bounded question refusal"));
    writer.put(label).expect("measured question refusal");
    writer.put(number.as_bytes()).expect("measured question number");
    Some(writer.finish())
}

fn requester_question(row: &tasks::TaskRecord) -> Option<u64> {
    let mut pending = None;
    for question in &row.questions {
        if question.asked == row.requester {
            pending = Some(match pending {
                Some(old) => core::cmp::min(old, question.number),
                None => question.number,
            });
        }
    }
    pending
}

/// The root reads the chat's own immutable activity, newest first, independently of its caller's summary.
pub(crate) fn request_words(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    to: skein_lib::ReplyTo,
    key: crate::CallKey,
    words: Box<[u8]>,
    recipe: Option<Box<[u8]>>,
) {
    let Some(row) = domain.engine.core().tasks.task(key.task) else {
        domain.work.push(super::Work::Engine(jig_domain_core::engine::In::Hosting(
            jig_domain_core::engine::host::Hosting::Decided {
                to,
                key,
                part: jig_domain_core::CallPart::DelegationRefused(tasks::Problem::new(None, tasks::Refusal::Unknown)),
            },
        )));
        return;
    };
    let tasks::Party::Person(person) = row.requester else {
        domain.work.push(super::Work::Engine(jig_domain_core::engine::In::Hosting(
            jig_domain_core::engine::host::Hosting::Decided {
                to,
                key,
                part: jig_domain_core::CallPart::DelegationRefused(tasks::Problem::new(None, tasks::Refusal::Executor)),
            },
        )));
        return;
    };
    let read = Box::new(crate::boundary::GoalWords {
        to: to.into_token(),
        key,
        words,
        recipe,
        person,
        position: row.activity,
        person_words: row.spec.words.clone(),
    });
    if read.position == 0 {
        ready(domain, env, *read);
        return;
    }
    let range = crate::Range::Core(crate::CoreRange::RequesterWord { task: key.task, position: read.position });
    let waiter = domain
        .archive_reads
        .insert(Some(crate::boundary::Read::GoalWords(read)))
        .expect("goal read slot preflighted")
        .token();
    let connector = Connector(domain.config.forge_connector);
    let input =
        jig_domain_core::engine::In::Connector(connector, Up::Requests(requests::Up::Reserve { request: waiter, key }));
    let mut outputs = crate::engine::step(&mut domain.engine, env, input);
    let Some(Out::Ask(source, Ask::Requests(requests::Ask::Reserved { request, reserved }))) = outputs.pop() else {
        unreachable!("the engine answers the agreed-goal reservation in the same step");
    };
    assert!(source == connector && request == waiter && outputs.is_empty(), "one answer to this reservation");
    assert!(reserved, "one root-owned agreed-goal read per call");
    super::emit(decision, &env.limits, crate::Delivery::Load { waiter, range, after: None });
}

pub(crate) fn ready(domain: &mut Domain, env: &Env<Limits>, read: crate::boundary::GoalWords) {
    let to = skein_lib::ReplyTo::new(read.to);
    let result = match domain.engine.core().tasks.delegation(read.key.task) {
        Some(context) => member(
            domain,
            env,
            read.key.task,
            &context,
            Goal {
                words: read.words,
                recipe: read.recipe.as_deref(),
                advisor: false,
                person_words: Some(read.person_words),
            },
        ),
        None => Err(ChangeRefused::Refusal(tasks::Refusal::Unknown)),
    };
    let problem = match result {
        Ok(member) => {
            super::delegate_call(domain, env, to, read.key, Box::new([member]));
            return;
        }
        Err(ChangeRefused::Refusal(why)) => tasks::Problem::new(None, why),
        Err(ChangeRefused::Words(words)) => {
            let mut problem = tasks::Problem::new(None, tasks::Refusal::Contract);
            problem.recipe = Some(words);
            problem
        }
    };
    domain.work.push(super::Work::Engine(jig_domain_core::engine::In::Hosting(
        jig_domain_core::engine::host::Hosting::Decided {
            to,
            key: read.key,
            part: jig_domain_core::CallPart::DelegationRefused(problem),
        },
    )));
}
