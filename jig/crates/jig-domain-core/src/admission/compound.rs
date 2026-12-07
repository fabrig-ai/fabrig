//! One party key, with policy and task admission interleaved in operation order.
use crate::{Core, Counters, Family, Limits, PersonTaskRoute, fresh, routing::Work};
use alloc::boxed::Box;
use jig_domain_contract::ops::{Amending, MessageKind, Op};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Token};

#[derive(Clone, Copy)]
pub(crate) struct PartyTask {
    pub person: u64,
    pub project: u32,
    pub role: Option<people::Role>,
    pub task: u64,
}
use crate::routing::party::dispatch::Party;
pub(crate) fn route(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, route: Party, inputs: List<Op>) {
    let context = tasks::CompoundContext {
        by: tasks::Party::Person(route.person),
        project: route.project,
        period: core.period(route.project),
        pool_budget: core.pool_budget(route.project, route.person),
        period_budget: core.period_budget(route.project),
    };
    let mut admission = tasks::CompoundAdmission::new(&core.tasks, env.limits.tasks.tasks);
    let mut operations = List::with_capacity(inputs.len());
    let mut first_message = 0;
    let child_env = env.with(env.limits.tasks);
    for (at, input) in inputs.into_boxed().into_iter().enumerate() {
        let at = u32::try_from(at).expect("bounded operation count");
        let mut operation = match check(core, env, route, &admission, input) {
            Ok(operation) => operation,
            Err(why) => return decided(work, route.request, people::Outcome::refused_at(Some(at), why)),
        };
        if !projection_room(core, &operations, &operation, env.limits.tasks.tasks) {
            return decided(
                work,
                route.request,
                people::Outcome::refused_at(Some(at), people::Refusal::Limit { which: people::LimitKind::Goals }),
            );
        }
        match issue(&mut core.counters, &mut operation) {
            Ok(message) if first_message == 0 => first_message = message,
            Ok(_) => {}
            Err(why) => return decided(work, route.request, people::Outcome::refused_at(Some(at), why)),
        }
        if let tasks::Operation::Amend(amendment) = &operation
            && amendment.funder.is_some()
            && let Err(why) = admission.opening_pool(context)
        {
            let problem = tasks::Problem::new(Some(amendment.task), why);
            let outcome = crate::routing::refusals::compound_problem_refusal(core, problem, at);
            return decided(work, route.request, outcome);
        }
        if let Err(problem) = admission.check(&child_env, context, operation.clone()) {
            if let Some(capacity) = problem.capacity {
                core.tasks.remember_capacity(env.wall, capacity);
            }
            let outcome = crate::routing::refusals::compound_problem_refusal(core, *problem, at);
            return decided(work, route.request, outcome);
        }
        operations.push(operation).expect("same operation count");
    }
    let mut opens = false;
    for operation in &operations {
        if let tasks::Operation::Amend(operation) = operation {
            opens |= operation.funder.is_some();
        }
    }
    if opens {
        let (period, pool) = core.open_person_pool(route.project, route.person);
        for event in [period, pool].into_iter().flatten() {
            work.push(Work::Tasks(event));
        }
    }
    let token = core.flights.fly_person_task(
        route.request,
        PersonTaskRoute::Compound { project: route.project, operations: operations.len(), first_message },
    );
    work.push(Work::Tasks(tasks::Event::Compound {
        reply_to: ReplyTo::new(token),
        by: context.by,
        project: context.project,
        operations,
        period: context.period,
        pool_budget: context.pool_budget,
        period_budget: context.period_budget,
    }));
}

fn decided(work: &mut Queue<Work>, request: Token, outcome: people::Outcome) {
    work.push(Work::People(people::Event::Decided { request, outcome }));
}

#[expect(clippy::too_many_lines, reason = "the six operations share their standalone policy and revision judges")]
fn check(
    core: &Core,
    env: &Env<Limits>,
    route: Party,
    admission: &tasks::CompoundAdmission<'_>,
    operation: Op,
) -> Result<tasks::Operation, people::Refusal> {
    let (task, act) = match &operation {
        Op::Cancel { task, .. } => (*task, crate::acts::Act::Cancel),
        Op::Stop { task, .. } => (*task, crate::acts::Act::Stop),
        Op::Release { task, .. } => (*task, crate::acts::Act::Release),
        Op::Move { task, .. } => (*task, crate::acts::Act::Move),
        Op::Amend { task, .. } => (*task, crate::acts::Act::Amend),
        Op::Message { task, .. } => (*task, crate::acts::Act::Message),
        Op::AskAbove { .. }
        | Op::Create { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Introduce { .. }
        | Op::Measure { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Lift { .. }
        | Op::MarkRead { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::Propose { .. }
        | Op::Withdraw { .. }
        | Op::DecideProposal { .. }
        | Op::DecideEscalation { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::EditNote { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
        | Op::MakeProject { .. }
        | Op::Rename { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::ChangePolicy { .. }
        | Op::Adopt { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. }
        | Op::Application { .. } => return Err(people::Refusal::Limit { which: people::LimitKind::Operations }),
    };
    let row = admission.task(task).ok_or(people::Refusal::Unknown)?;
    if row.project != route.project {
        return Err(people::Refusal::Unknown);
    }
    crate::acts::role(core, route.project, route.role, act)?;
    match operation {
        Op::Cancel { reason, grace, .. } => {
            core.control_admit(
                route.task(task),
                crate::routing::party::dispatch::Control::Cancel { reason_len: 0, grace },
                &env.limits.tasks,
                admission,
            )?;
            if reason.len() > skein_lib::length::usize_of(env.limits.tasks.result_bytes) {
                return Err(people::Refusal::Limit { which: people::LimitKind::Words });
            }
            if let tasks::Phase::Ended(ending) = &row.phase {
                return Err(crate::routing::refusals::ended(ending));
            }
            let message = if grace.is_some() { Some(0) } else { None };
            Ok(tasks::Operation::Cancel(tasks::Cancel { task, reason, grace, message }))
        }
        Op::Stop { reason, .. } => {
            core.control_admit(
                route.task(task),
                crate::routing::party::dispatch::Control::Stop,
                &env.limits.tasks,
                admission,
            )?;
            crate::acts::mutable_phase(&row.phase)?;
            Ok(tasks::Operation::Stop { task, hold: 0, reason })
        }
        Op::Release { revision, again, .. } => {
            core.control_admit(
                route.task(task),
                crate::routing::party::dispatch::Control::Release { again },
                &env.limits.tasks,
                admission,
            )?;
            if let tasks::Phase::Closing(closing) = &row.phase {
                return Err(crate::routing::refusals::ended(&closing.ending));
            }
            let tasks::Phase::Held { .. } = row.phase else { return Err(people::Refusal::NotWaiting) };
            Core::hold_revision_in(task, revision, admission)?;
            let required = uncertain(&row.phase);
            if required != again.is_some() {
                return Err(people::Refusal::Authority { proposable: None, lacking: people::Lack::Again { required } });
            }
            let message = if again == Some(false) { Some(0) } else { None };
            Ok(tasks::Operation::Release(tasks::Release { task, revision: None, again, message }))
        }
        Op::Move { reason, .. } => {
            core.move_admit(route.task(task), env.limits.tasks.tree_tasks, env.limits.tasks.depth, admission)?;
            Ok(tasks::Operation::Move(tasks::Move { task, reason }))
        }
        Op::Amend { revision, change: Amending::People { amendment, release }, .. } => {
            crate::acts::bounds::amend_preflight_in(core, &env.limits, route.person, task, route.role, admission)?;
            crate::acts::mutable_phase(&row.phase)?;
            let mut amendment = super::amendments::translate(*amendment, row.authority.models, &env.limits.tasks)
                .ok_or(people::Refusal::Limit { which: people::LimitKind::Words })?;
            let stop_run = crate::acts::bounds::amendment_admit_in(
                core,
                route.task(task),
                &amendment,
                env.limits.tasks.depth,
                &env.limits.tasks,
                admission,
            )?;
            crate::acts::mutable_phase(&row.phase)?;
            Core::party_amend_revision_in(task, revision, &amendment, admission)?;
            if let Some(revision) = release {
                Core::hold_revision_in(task, revision, admission)?;
                if uncertain(&row.phase) {
                    return Err(people::Refusal::Authority {
                        proposable: None,
                        lacking: people::Lack::Again { required: true },
                    });
                }
            }
            if release.is_some()
                && let Some(hold) = core.tasks.placed_on(task)
            {
                core.party_hold_admit(route.person, hold)?;
            }
            amendment.release = release;
            let giver =
                tasks::Funder::Pool { project: row.project, person: route.person, period: core.period(row.project) };
            let funder = crate::routing::amendment_funder(core, row.authority, &amendment, giver);
            Ok(tasks::Operation::Amend(tasks::Amend {
                funder,
                task,
                message: 0,
                stop_run,
                amendment: Box::new(amendment),
            }))
        }
        Op::Message { kind: MessageKind::Words, words, .. } => {
            crate::acts::write_in(core, &env.limits, route.person, task, admission)?;
            Ok(tasks::Operation::Message(tasks::Message {
                task,
                word: tasks::Word {
                    forced: false,
                    number: 0,
                    from: tasks::Party::Person(route.person),
                    kind: MessageKind::Words,
                    words,
                    at: env.wall,
                    hits: 1,
                    eligible: false,
                    each: false,
                    passed: None,
                },
            }))
        }
        Op::Amend { change: Amending::Tasks { .. }, .. }
        | Op::Create { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Introduce { .. }
        | Op::Measure { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Lift { .. }
        | Op::MarkRead { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::Propose { .. }
        | Op::Withdraw { .. }
        | Op::DecideProposal { .. }
        | Op::DecideEscalation { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::EditNote { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
        | Op::MakeProject { .. }
        | Op::Rename { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::ChangePolicy { .. }
        | Op::Adopt { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. }
        | Op::Application { .. } => Err(people::Refusal::Limit { which: people::LimitKind::Operations }),
    }
}

fn issue(counters: &mut Counters, operation: &mut tasks::Operation) -> Result<u64, people::Refusal> {
    let number =
        fresh(counters, Family::Message).ok_or(people::Refusal::Limit { which: people::LimitKind::Arithmetic })?;
    match operation {
        tasks::Operation::Cancel(tasks::Cancel { message: Some(message), .. })
        | tasks::Operation::Release(tasks::Release { message: Some(message), .. })
        | tasks::Operation::Amend(tasks::Amend { message, .. }) => *message = number,
        tasks::Operation::Message(tasks::Message { word, .. }) => word.number = number,
        tasks::Operation::Stop { hold, .. } => *hold = number,
        tasks::Operation::Cancel(tasks::Cancel { message: None, .. })
        | tasks::Operation::Release(tasks::Release { message: None, .. })
        | tasks::Operation::Move(tasks::Move { .. }) => {}
    }
    Ok(number)
}

fn projection_room(core: &Core, prior: &List<tasks::Operation>, operation: &tasks::Operation, bound: u32) -> bool {
    let tasks::Operation::Amend(tasks::Amend { task, amendment, .. }) = operation else { return true };
    if !tracks(amendment) || core.effects.projections().contains_key(task) {
        return true;
    }
    let mut count = core.effects.projections().len();
    for (at, earlier) in prior.iter().enumerate() {
        if let tasks::Operation::Amend(tasks::Amend { task: number, amendment, .. }) = earlier
            && tracks(amendment)
            && !core.effects.projections().contains_key(number)
        {
            if number == task {
                return true;
            }
            let mut seen = false;
            for previous in prior.iter().take(at) {
                if let tasks::Operation::Amend(tasks::Amend { task: other, amendment, .. }) = previous
                    && other == number
                    && tracks(amendment)
                {
                    seen = true;
                }
            }
            if !seen {
                count = count.checked_add(1).expect("bounded operations");
            }
        }
    }
    count < bound
}

fn tracks(amendment: &tasks::Amendment) -> bool {
    match amendment.tracked {
        Some(tasks::Tracking::Tracked { .. }) => true,
        Some(tasks::Tracking::Untracked) | None => false,
    }
}
fn uncertain(phase: &tasks::Phase) -> bool {
    match phase {
        tasks::Phase::Held { why: tasks::Hold::Uncertain { .. }, .. } => true,
        tasks::Phase::Held { .. }
        | tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Closing(_)
        | tasks::Phase::Ended(_) => false,
    }
}
