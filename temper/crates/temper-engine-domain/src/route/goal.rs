//! Goals in the run's words.
use super::{Delegate, Domain, Env, Limits, forge_route::ChangeRefused, work};
use alloc::boxed::Box;
use jig_domain_contract::{Ask, Connector, Up, requests, settings::Budgets};
use jig_domain_core_vocabulary::tasks;
use skein_lib::Decimal;

/// The root names an advisor after the caller's words.
const ADVISOR_SCOPE: &[u8] =
    b"You are an advisor: you read what your brief asks and report what you found; you change nothing and ask no one.";

use temper_client_protocol_wire::GOAL_AGREED;
use temper_engine_domain_translate::goal_brief;

/// Work goals carry a tracked priority; advisors and chats are untracked.
/// The caller owns its plan regardless of who requested it.
pub(crate) fn refusal(row: &tasks::RunContext, advisor: bool, agree: bool) -> Option<&'static [u8]> {
    if row.tracked.is_some()
        && row.spec.asks
        && (!row.asked_requester || temper_engine_domain_procedures::change::requester_question(row).is_some())
        && (agree || !advisor)
    {
        Some(temper_engine_domain_procedures::change::ASK_PLAN)
    } else if advisor && agree {
        Some(b"an advisor agrees nothing: set agree or advisor, not both")
    } else if advisor && row.tracked.is_none() {
        Some(b"to change a repository, call change; a goal is for work they want to agree first or a survey, and its goal asks for an advisor")
    } else {
        None
    }
}

pub(super) fn advisor(
    domain: &Domain,
    env: &Env<Limits>,
    facts: &Facts,
    words: Box<[u8]>,
) -> Result<Delegate, tasks::Refusal> {
    let row = &facts.task;
    let context = &facts.delegation;
    let tasks::Executor::Agent { charter } = row.executor else { return Err(tasks::Refusal::Executor) };
    if context.tasks_left == 1 {
        return Err(tasks::Refusal::Tree);
    }
    if context.authority.delegation.depth == 1 {
        return Err(tasks::Refusal::Depth);
    }
    let budgets = domain.deployment().budgets;
    let spend = goal_spend(context, budgets)?;
    if budgets == Budgets::On && spend <= domain.work_settings.minimum_spend() {
        return Err(tasks::Refusal::Funding);
    }
    let authority =
        temper_engine_domain_translate::advisor_authority(domain.config.forge_connector, context, facts.read, spend);
    let words = goal_brief(env.limits.tasks.spec_bytes, words, ADVISOR_SCOPE, None)?;
    Ok(Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Agent { charter },
        spec: tasks::Spec { job: None, asks: false, words, parameters: Box::new([]), inputs: Box::new([]) },
        contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
        authority,
        deadline: tasks::Deadline::Named,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: None,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: jig_domain_core_vocabulary::people::Budget::Named,
    })
}

pub(super) fn goal_spend(context: &tasks::DelegationContext, budgets: Budgets) -> Result<u64, tasks::Refusal> {
    Ok(temper_engine_domain_translate::change_plan::shareable_spend(context.numbers, budgets)? / 2)
}

/// An advisor in a work cannot take the implicit push holding of an agent task.
pub(super) fn leaf_holdings(in_work: bool, words: &[u8]) -> bool {
    in_work && words.ends_with(ADVISOR_SCOPE)
}

pub(super) enum Standing {
    Delegate(Box<Delegate>),
    Propose { batch: Box<[Delegate]>, reason: Box<[u8]> },
}

pub(super) fn standing(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    caller: &requests::Caller,
    goal: super::tools::GoalTool,
    grant: Option<&temper_protocol_ways::Grant>,
) -> Result<Standing, ChangeRefused> {
    let super::tools::GoalTool { words, work, agree, .. } = goal;
    let context = &caller.delegation;
    let mut call = work::tool::creation(context.project, words);
    work::tool::apply(&mut call, &work);
    let selected = work::tool::select(domain, caller, &call, grant)?;
    let mut member = work::tool::prepare(domain, env, decision, caller, &call, grant, selected)?;
    if tasks::gathering::executor(member.executor) {
        let reason = gathering_reason(&member, skein_lib::usize_of(env.limits.tasks.message_bytes))?;
        return Ok(Standing::Propose { batch: Box::new([member]), reason });
    }
    if agree {
        member.spec.words = skein_lib::bytes::concat(&[&member.spec.words, b"\n\n", GOAL_AGREED]);
    }
    member.spec.asks = agree;
    let spend =
        goal_spend(context, domain.deployment().budgets).or(Err(ChangeRefused::Refusal(tasks::Refusal::Funding)))?;
    Ok(Standing::Delegate(Box::new(work::tool::task_member(member, spend))))
}

pub(super) fn gathering_reason(member: &Delegate, bound: usize) -> Result<Box<[u8]>, ChangeRefused> {
    use skein_lib::bytes;
    let recipes = member.recipes.as_ref().expect("a gathering way carries its recipes");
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
        jig_domain_core_vocabulary::people::Budget::Named => {
            bytes::concat(&[b", funded from your pool at the way's amount of ", amount.as_bytes(), b" microdollars"])
        }
        jig_domain_core_vocabulary::people::Budget::AsAllowed { .. } => {
            b", funded as allowed from your pool".as_slice().into()
        }
    };
    let room = bound
        .checked_sub(prefix.len().saturating_add(funding.len()))
        .ok_or(ChangeRefused::Refusal(tasks::Refusal::Read))?;
    let words = &member.spec.words;
    let line = words.get(..bytes::find(words, b"\n").unwrap_or(words.len())).expect("first line within the words");
    let title = bytes::utf8_prefix(line.strip_suffix(b"\r").unwrap_or(line), room);
    Ok(bytes::concat(&[&prefix, title, &funding]))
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
    facts: &Facts,
    call: Goal<'_>,
) -> Result<Delegate, ChangeRefused> {
    let Goal { words, recipe, advisor, person_words } = call;
    let row = &facts.task;
    let context = &facts.delegation;
    if advisor {
        return match self::advisor(domain, env, facts, words) {
            Ok(member) => Ok(member),
            Err(why) => Err(ChangeRefused::Refusal(why)),
        };
    }
    let agreed = person_words.is_some();
    // A recipe's agent is not bound to the stock goal's restriction to advisors.
    let brief = match goal_brief(env.limits.tasks.spec_bytes, words, b"", person_words) {
        Ok(words) => words,
        Err(why) => return Err(ChangeRefused::Refusal(why)),
    };
    let mut call = work::tool::creation(context.project, brief);
    let spend =
        goal_spend(context, domain.deployment().budgets).or(Err(ChangeRefused::Refusal(tasks::Refusal::Funding)))?;
    call.values.budget = Some(tasks::TemplateBudget::Amount(spend));
    let values =
        work::Making { call: &call, requester: work::Requester::Task(row.task), offer: None, caller: Some(context) };
    match work::make(domain, env.wall, row, recipe, values, work::Delegates::Agent) {
        Ok(mut member) => {
            member.delegate.spec.asks = agreed;
            Ok(member.delegate)
        }
        Err(why) => Err(work::tool::refused(why)),
    }
}

pub(crate) use temper_engine_domain_boundary::routing::GoalFacts as Facts;

/// The root reads the caller's immutable activity, newest first, independently of its summary.
#[expect(clippy::too_many_arguments, reason = "the agreed goal carries its admitted call and goal facts")]
pub(crate) fn request_words(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    to: skein_lib::ReplyTo,
    key: crate::CallKey,
    words: Box<[u8]>,
    recipe: Option<Box<[u8]>>,
    facts: Facts,
) {
    let row = &facts.task;
    let tasks::Party::Person(person) = row.requester else {
        domain.work.push(super::Work::Engine(jig_domain_core::Event::Hosting(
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
        facts,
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
        jig_domain_core::Event::Connector(connector, Up::Requests(requests::Up::Reserve { request: waiter, key }));
    let mut outputs = crate::engine::step(&mut domain.engine, env, input);
    let Some(jig_domain_core::Request::Ask(source, Ask::Requests(requests::Ask::Reserved { request, reserved }))) =
        outputs.pop()
    else {
        unreachable!("the engine answers the agreed-goal reservation in the same step");
    };
    assert!(source == connector && request == waiter && outputs.is_empty(), "one answer to this reservation");
    assert!(reserved, "one root-owned agreed-goal read per call");
    super::emit(decision, &env.limits, crate::Delivery::Load { waiter, range, after: None });
}

pub(crate) fn ready(domain: &mut Domain, env: &Env<Limits>, read: crate::boundary::GoalWords) {
    let to = skein_lib::ReplyTo::new(read.to);
    let result = member(
        domain,
        env,
        &read.facts,
        Goal {
            words: read.words,
            recipe: read.recipe.as_deref(),
            advisor: false,
            person_words: Some(read.person_words),
        },
    );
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
    domain.work.push(super::Work::Engine(jig_domain_core::Event::Hosting(
        jig_domain_core::engine::host::Hosting::Decided {
            to,
            key: read.key,
            part: jig_domain_core::CallPart::DelegationRefused(problem),
        },
    )));
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
mod tests {
    use super::gathering_reason;
    use crate::route::forge_route::ChangeRefused;
    use jig_domain_core_vocabulary::{people, tasks};
    use temper_engine_step_kit::goal_hold;

    const OWN: &str = "org/repo at 0123456789ab";
    const POOL: &str = ", funded as allowed from your pool";

    fn gathering(source: &str, revision: u64, words: &[u8], budget: people::Budget, spend: u64) -> super::Delegate {
        let held = goal_hold::holder(Box::new([]));
        let mut recipes = *held.recipes.expect("the goal's recipes");
        recipes.name = b"milestone".as_slice().into();
        recipes.source = source.as_bytes().into();
        recipes.revision = revision;
        let mut authority = held.authority;
        authority.budget.spend = spend;
        super::Delegate {
            charter: None,
            recipe: Some(b"milestone".as_slice().into()),
            recipes: Some(Box::new(recipes)),
            executor: tasks::Executor::Procedure {
                connector: jig_domain_core_vocabulary::RECURRING,
                code: jig_domain_core_vocabulary::GATHERING,
            },
            charter_scope: tasks::CharterScope::Project,
            spec: tasks::Spec {
                job: None,
                asks: false,
                words: words.into(),
                parameters: Box::new([]),
                inputs: Box::new([]),
            },
            contract: tasks::Contract::Report { words: 64 },
            authority,
            deadline: tasks::Deadline::Named,
            llm: None,
            symbolic_grants: Box::new([]),
            dependencies: Box::new([]),
            wake: None,
            wake_mark: false,
            tracked: None,
            label: 0,
            flags: tasks::Flags::PLAIN,
            budget,
        }
    }

    fn reason(member: &super::Delegate, bound: usize) -> Result<String, ChangeRefused> {
        gathering_reason(member, bound).map(|words| String::from_utf8(words.into_vec()).expect("a text reason"))
    }

    #[test]
    fn a_gatherings_reason_names_its_way_and_funding_and_trims_only_the_title() {
        let allowed = || people::Budget::AsAllowed { cap: None };
        let own = |words: &[u8], budget| gathering(OWN, 3, words, budget, 5_000);
        let prefix = format!("Start `milestone` ({OWN}, revision 3) for ");
        let title = "é".repeat(20);
        let long = own(format!("{title}échangelog\nOther details").as_bytes(), allowed());
        // The bound leaves room for twenty whole letters and half of a twenty-first.
        let room = prefix.len() + POOL.len() + 41;
        for (what, member, bound, expected) in [
            (
                "the first line of the words, as allowed",
                own(b"Ship v2\nDecide which goals to add.\n", allowed()),
                1024,
                Ok(format!("{prefix}Ship v2{POOL}")),
            ),
            (
                "a given amount names itself",
                own(b"Ship v2", people::Budget::Named),
                1024,
                Ok(format!("{prefix}Ship v2, funded from your pool at the way's amount of 5000 microdollars")),
            ),
            (
                "a carriage return ends the title",
                own(b"Ship v2\r\nMore", allowed()),
                1024,
                Ok(format!("{prefix}Ship v2{POOL}")),
            ),
            (
                "a stock way names its source and revision",
                gathering("stock at temper-engine 1.2.3", 0, b"Ship v2", allowed(), 5_000),
                1024,
                Ok(format!("Start `milestone` (stock at temper-engine 1.2.3, revision 0) for Ship v2{POOL}")),
            ),
            (
                "the title fills the room at a character boundary, the rest kept whole",
                long.clone(),
                room,
                Ok(format!("{prefix}{}{POOL}", "é".repeat(20))),
            ),
            ("a title that fits is kept whole", long, room + 1000, Ok(format!("{prefix}{title}échangelog{POOL}"))),
            (
                "no room for the way and funding words refuses the read",
                own(b"Ship v2", allowed()),
                prefix.len() + POOL.len() - 1,
                Err(ChangeRefused::Refusal(tasks::Refusal::Read)),
            ),
        ] {
            let got = reason(&member, bound);
            match (got, expected) {
                (Ok(got), Ok(expected)) => assert_eq!(got, expected, "{what}"),
                (Err(got), Err(expected)) => assert_eq!(format!("{got:?}"), format!("{expected:?}"), "{what}"),
                (got, expected) => panic!("{what}: {got:?}, not {expected:?}"),
            }
        }
    }
}
