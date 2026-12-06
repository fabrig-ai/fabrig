//! Follow procedure's next decision, including its owner act and ordered delegate batch.
use crate::change;
use alloc::boxed::Box;
use forge::commit_text;
use forge::follows::FollowQuestion;
use forge::routing::{append, change_follows, child_authority, decimal, repository_name};
use jig_domain_contract::ops::{Batch, Op};
use jig_domain_contract::procedures::{self, Delegate, Dependency, ProcedureStep, StepEnd};
use jig_domain_contract::settings::Budgets;
use jig_domain_core_vocabulary::{people, tasks};
use skein_forge::api::Commit;
use skein_lib::{Env, List};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_translate::{CHANGE_CODE, change_plan::prepared_parameter_conflict};
use temper_engine_domain_ways::{Resolved, work};
mod acts;

fn record_end(entry: &mut forge::FollowEntry, end: &tasks::Ending, role_owned: bool) {
    if let forge::FollowState::Ended(_) = entry.state {
    } else {
        entry.notice_owed = role_owned;
    }
    entry.state = forge::FollowState::Ended(ending(end));
}

fn end_notices(requester: tasks::Party, env: &Env<Limits>, row: &mut forge::FollowRow) -> Box<[Op]> {
    let tasks::Party::Task(owner) = requester else { return Box::new([]) };
    let mut messages = List::with_capacity(env.limits.tasks.batch);
    for entry in &mut row.queue {
        if messages.room() == 0 {
            break;
        }
        if !entry.notice_owed {
            continue;
        }
        let forge::FollowState::Ended(reason) = &entry.state else { continue };
        let Some(change) = entry.change else { continue };
        let words =
            end_words(row.follow, change, reason, &entry.after, skein_lib::usize_of(env.limits.tasks.message_bytes));
        messages.push(Op::Message { task: owner, kind: tasks::MessageKind::Words, words }).expect("notice room");
        entry.notice_owed = false;
    }
    messages.into_boxed()
}

/// Format a role's ended-change notice within its message bound.
#[must_use]
pub fn end_words(follow: u32, change: u64, reason: &[u8], after: &Commit, bound: usize) -> Box<[u8]> {
    use skein_lib::{Decimal, bytes};
    let prefix = bytes::concat(&[
        b"Follow ",
        Decimal::of(u64::from(follow)).as_bytes(),
        b"'s change ",
        Decimal::of(change).as_bytes(),
        b" ended without landing: ",
    ]);
    let suffix =
        bytes::concat(&[b"\n\nStart it again or skip it with your follow tool: landing ", &commit_text(after), b"."]);
    let mark = "…".as_bytes();
    let fixed = prefix.len().saturating_add(suffix.len());
    let room = bound.saturating_sub(fixed);
    let words = if reason.len() <= room {
        reason.into()
    } else if room < mark.len() {
        mark.into()
    } else {
        forge::text::fit(reason, room, mark)
    };
    let words = bytes::concat(&[&prefix, &words, &suffix]);
    forge::text::fit(&words, bound, mark)
}

/// Shared tail planner for start and skip of an ended entry. Keeps every owner's word.
#[must_use]
pub fn remake_tail(forge: &forge::Domain, row: &mut forge::FollowRow, from: usize, ended: u64) -> Box<[Op]> {
    let mut cancels = List::uncapped();
    for (at, entry) in row.queue.iter_mut().enumerate() {
        if at >= from {
            if let Some(task) = entry.change
                && live(forge, task)
            {
                let mut reason = List::uncapped();
                append(&mut reason, b"made again after change ");
                append(&mut reason, &decimal(ended));
                append(&mut reason, b" ended");
                cancels.push(Op::Cancel { task, reason: reason.into_boxed(), grace: None }).expect("follow queue");
            }
            entry.change = None;
            if !matches_owner_hold(&entry.state) {
                entry.state = forge::FollowState::NotMade;
            }
            entry.remake = false;
        }
    }
    cancels.into_boxed()
}

#[must_use]
pub fn live(forge: &forge::Domain, task: u64) -> bool {
    match forge.procedure_context(task) {
        Some(row) => match row.phase {
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => true,
            tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => false,
        },
        None => false,
    }
}

pub fn refresh(forge: &forge::Domain, row: &mut forge::FollowRow) {
    let Some(setting) = forge.follow(row.project, row.follow) else { return };
    for entry in &mut row.queue {
        let Some(change) = entry.change else { continue };
        if matches_owner_hold(&entry.state) || entry.remake {
            continue;
        }
        let Some(task) = forge.procedure_context(change) else { continue };
        let role_owned = !matches_person(setting.owner);
        entry.state = match &task.phase {
            tasks::Phase::Held { source, .. } => forge::FollowState::Held(match source.as_deref() {
                Some(tasks::HoldSource::Account { words, .. }) => words.clone(),
                Some(_) | None => b"dependency or task hold".as_slice().into(),
            }),
            tasks::Phase::Closing(closing) => {
                record_end(entry, &closing.ending, role_owned);
                continue;
            }
            tasks::Phase::Ended(end) => {
                record_end(entry, end, role_owned);
                continue;
            }
            tasks::Phase::Waiting | tasks::Phase::Active(_) => {
                if let Some(dependency) = task.pending.first() {
                    forge::FollowState::WaitsFor(*dependency)
                } else if setting.start == forge::settings::FollowStart::Owner
                    && !entry.word
                    && unstarted(forge, change)
                {
                    forge::FollowState::WaitsWord
                } else {
                    forge::FollowState::Producing
                }
            }
        };
    }
}

#[must_use]
pub fn ending(end: &tasks::Ending) -> Box<[u8]> {
    let words = match end {
        tasks::Ending::Cancelled { reason, .. } | tasks::Ending::Failed { reason } => reason.as_ref(),
        tasks::Ending::Done(_) => b"the change ended without landing",
    };
    temper_engine_domain_forge_closer::first_line(words).into()
}

#[expect(clippy::too_many_arguments, reason = "the follow, entry, authority and bounds are independent step inputs")]
fn delegate(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    context: &tasks::DelegationContext,
    row: &forge::FollowRow,
    entry: &forge::FollowEntry,
    setting: &forge::settings::Follow,
    spend: u64,
    count: u32,
    resolved: &Resolved,
    budgets: Budgets,
) -> Option<Delegate> {
    let target = forge.repository(setting.target.repository)?;
    let base = Box::from(branch(&setting.target.branch, target));
    let recipe = resolved.recipes.named(&resolved.start).expect("resolution includes the start recipe");
    let tasks_left = context.tasks_left.checked_div(count)?;
    if tasks_left == 1 || context.authority.delegation.depth == 1 {
        return None;
    }
    let mut authority = context.authority.clone();
    authority.grants = change::change_grants(connector, env, target, &authority.grants, true, false).ok()?;
    authority.delegation.tasks = tasks_left;
    authority.notes = tasks::Scopes(0);
    authority.note_resources = Box::new([]);
    let budget = work::budget(&mut authority, recipe, Some(tasks::TemplateBudget::Amount(spend)));
    if budgets == Budgets::On && authority.budget.spend <= forge.minimum_run_spend() {
        return None;
    }
    authority.delegation.tasks = change::change_task_limit(env).min(authority.delegation.tasks);
    authority.delegation.depth = 2.min(authority.delegation.depth);
    let call = work::creation(row.project, Box::new([]));
    let parameters =
        work::change_parameters(forge::routing::change_parameters(connector, target.provider, base), b"", recipe);
    let mut member = work::fill(
        recipe,
        work::MemberValues {
            call: &call,
            charter: None,
            executor: tasks::Executor::Procedure { connector, code: CHANGE_CODE },
            authority,
            budget,
            llm: None,
            ignored: Box::new([]),
            parameters,
            first: true,
        },
    )
    .delegate;
    member.recipes = Some(Box::new(resolved.recipes.clone()));
    member.spec = describe(forge, env, row, core::slice::from_ref(entry), member.spec)?;
    Some(member)
}

fn describe(
    forge: &forge::Domain,
    env: &Env<Limits>,
    row: &forge::FollowRow,
    entries: &[forge::FollowEntry],
    mut spec: tasks::Spec,
) -> Option<tasks::Spec> {
    let setting = forge.follow(row.project, row.follow)?;
    let source = forge.repository(setting.source.repository)?;
    let target = forge.repository(setting.target.repository)?;
    let mut parameters = List::with_capacity(env.limits.tasks.parameters);
    let mut bytes = 0_u32;
    for parameter in spec.parameters {
        if let tasks::Parameter::Bytes { name: 18, .. } = &parameter {
            continue;
        }
        if let tasks::Parameter::Bytes { value, .. } = &parameter {
            bytes = bytes.checked_add(u32::try_from(value.len()).ok()?)?;
        }
        parameters.push(parameter).ok()?;
    }
    let mut follows = List::uncapped();
    append(&mut follows, &decimal(u64::from(row.follow)));
    append(&mut follows, b":");
    let mut first = true;
    for entry in entries {
        if !first {
            append(&mut follows, b",");
        }
        append(&mut follows, &commit_text(&entry.after));
        first = false;
    }
    bytes = bytes.checked_add(follows.len())?;
    parameters.push(tasks::Parameter::Bytes { name: 18, value: follows.into_boxed() }).ok()?;
    let configured = forge.configured(source.provider.forge)?;
    let pages = configured.web.as_deref().unwrap_or(&configured.git);
    spec.words = forge::follows::words::build(
        entries,
        &forge::follows::words::Words {
            follow: row.follow,
            source: repository_name(source),
            branch: branch(&setting.source.branch, source).into(),
            target: repository_name(target),
            target_branch: branch(&setting.target.branch, target).into(),
            pages: pages.into(),
            paths: setting.source.paths.clone(),
        },
        env.limits.tasks.spec_bytes.checked_sub(bytes)?,
    )?;
    spec.parameters = parameters.into_boxed();
    Some(spec)
}

fn take_questions(forge: &forge::Domain, task: u64, row: &mut forge::FollowRow) {
    let Some(record) = forge.procedure_context(task) else { return };
    let offered = record.procedure_offered.unwrap_or(0);
    let mut questions = List::uncapped();
    for question in &row.questions {
        questions.push(question.clone()).expect("retained questions");
    }
    for word in &record.inbox {
        if word.number <= offered
            && word.from == record.requester
            && let tasks::MessageKind::Answer { question: asked } = word.kind
        {
            for question in questions.iter_mut() {
                if question.relayed == Some(asked) && question.answer.is_none() {
                    question.answer = Some(word.words.clone());
                }
            }
        }
        if word.number > offered || word.kind != tasks::MessageKind::Question {
            continue;
        }
        let tasks::Party::Task(change) = word.from else { continue };
        let mut own = false;
        for entry in &row.queue {
            own |= entry.change == Some(change);
        }
        let mut known = false;
        for question in questions.as_slice() {
            known |= question.number == word.number;
        }
        if own && !known {
            questions
                .push(FollowQuestion {
                    change,
                    number: word.number,
                    words: word.words.clone(),
                    person: None,
                    relayed: None,
                    answer: None,
                })
                .expect("task inbox bounds questions");
        }
    }
    row.questions = questions.into_boxed();
}

#[must_use]
pub fn matches_person(owner: forge::settings::FollowOwner) -> bool {
    match owner {
        forge::settings::FollowOwner::Person(_) => true,
        forge::settings::FollowOwner::Task(_) => false,
    }
}

fn relay(
    forge: &forge::Domain,
    env: &Env<Limits>,
    task: u64,
    row: &mut forge::FollowRow,
    decision: &mut ProcedureStep,
) -> (Box<[u64]>, bool) {
    let mut asked = List::uncapped();
    let mut more = false;
    let Some(record) = forge.procedure_context(task) else { return (asked.into_boxed(), more) };
    let tasks::Party::Task(owner) = record.requester else { return (asked.into_boxed(), more) };
    let mut messages = List::with_capacity(message_room(decision, env.limits.tasks.batch));
    for question in &row.questions {
        if question.relayed.is_some() {
            continue;
        }
        if messages.room() == 0 {
            more = true;
            continue;
        }
        let mut words = List::uncapped();
        append(&mut words, b"Follow ");
        append(&mut words, &decimal(u64::from(row.follow)));
        append(&mut words, b"'s change ");
        append(&mut words, &decimal(question.change));
        append(&mut words, b" asks (question ");
        append(&mut words, &decimal(question.number));
        append(&mut words, b"):\n\n");
        append(&mut words, &question.words);
        messages
            .push(Op::Message {
                task: owner,
                kind: tasks::MessageKind::Question,
                words: forge::text::fit(
                    words.as_slice(),
                    skein_lib::usize_of(env.limits.tasks.message_bytes),
                    "…".as_bytes(),
                ),
            })
            .expect("relay room");
        asked.push(question.number).expect("admitted questions");
    }
    append_ops(decision, messages.into_boxed());
    (asked.into_boxed(), more)
}

fn person(
    env: &Env<Limits>,
    context: &tasks::DelegationContext,
    row: &forge::FollowRow,
    question: &FollowQuestion,
    setting: &forge::settings::Follow,
    budgets: Budgets,
) -> Option<Delegate> {
    let mut authority = child_authority(context, budgets)?;
    authority.tools = tasks::Tools(0);
    authority.grants = Box::new([]);
    authority.budget.spend = 0;
    authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let forge::settings::FollowOwner::Person(owner) = setting.owner else { return None };
    let mut words = List::uncapped();
    append(&mut words, b"Follow ");
    append(&mut words, &decimal(u64::from(row.follow)));
    append(&mut words, b"'s change ");
    append(&mut words, &decimal(question.change));
    append(&mut words, b" asks (question ");
    append(&mut words, &decimal(question.number));
    append(&mut words, b"): ");
    append(&mut words, &question.words);
    Some(Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Person(tasks::PersonAddress::Person(owner)),
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: forge::text::fit(words.as_slice(), skein_lib::usize_of(env.limits.tasks.spec_bytes), "…".as_bytes()),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: env.limits.tasks.message_bytes.min(env.limits.tasks.result_bytes) },
        authority,
        deadline: tasks::Deadline::Named,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: people::Budget::Named,
    })
}

fn answer_questions(
    forge: &forge::Domain,
    env: &Env<Limits>,
    row: &mut forge::FollowRow,
    decision: &mut ProcedureStep,
) {
    let mut kept = List::uncapped();
    let mut messages = List::with_capacity(env.limits.tasks.batch);
    let mut cancels = List::with_capacity(env.limits.tasks.batch);
    for question in &row.questions {
        if !live(forge, question.change) {
            if let Some(person) = question.person
                && live(forge, person)
            {
                if cancels.room() == 0 {
                    kept.push(question.clone()).expect("deferred cancellation");
                    continue;
                }
                cancels
                    .push(Op::Cancel {
                        task: person,
                        reason: b"its follow change ended".as_slice().into(),
                        grace: None,
                    })
                    .expect("question cancellation room");
            }
            continue;
        }
        if let Some(words) = question.answer.as_deref()
            && messages.room() > 0
        {
            messages
                .push(Op::Message {
                    task: question.change,
                    kind: tasks::MessageKind::Answer { question: question.number },
                    words: forge::text::fit(words, skein_lib::usize_of(env.limits.tasks.message_bytes), "…".as_bytes()),
                })
                .expect("answer room");
        } else {
            kept.push(question.clone()).expect("retained questions");
        }
    }
    row.questions = kept.into_boxed();
    append_ops(decision, messages.into_boxed());
    append_ops(decision, cancels.into_boxed());
}

/// Admission before allocating delegates. Changes cancelled by this decision do not occupy commits.
pub fn check(
    forge: &forge::Domain,
    project: u32,
    requester: tasks::Party,
    follows: &forge::ChangeFollows,
    own: Option<u64>,
    cancelled: &[u64],
) -> Result<(), Box<[u8]>> {
    let row = forge.follow_row(project, follows.follow);
    let mut previous = None;
    for commit in &follows.commits {
        let mut reason = None;
        match row {
            None => reason = Some(b"the follow has no queue".as_slice()),
            Some(row) => {
                if Some(requester)
                    != match row.task {
                        Some(task) => Some(tasks::Party::Task(task)),
                        None => None,
                    }
                {
                    reason = Some(b"the requester is not that follow's task");
                }
                let mut found = None;
                for (at, entry) in row.queue.iter().enumerate() {
                    if entry.after == *commit {
                        found = Some(at);
                    }
                }
                match found {
                    None => reason = Some(b"the follow's queue lacks this commit"),
                    Some(at) => {
                        if let Some(prior) = previous
                            && at <= prior
                        {
                            reason = Some(b"the commits are not in queue order");
                        }
                        previous = Some(at);
                    }
                }
                for task in forge.change_tasks() {
                    if Some(task) == own || cancelled.contains(&task) || !live(forge, task) {
                        continue;
                    }
                    if let Some(change) = forge.change(task)
                        && let Some(other) = &change.follows
                        && other.follow == follows.follow
                        && other.commits.contains(commit)
                        && let Some(repository) = forge.repository(change.repository)
                        && repository.project == project
                    {
                        reason = Some(b"another live follow change names this commit");
                    }
                }
            }
        }
        if let Some(reason) = reason {
            let mut words = List::uncapped();
            append(&mut words, b"follows: ");
            append(&mut words, &commit_text(commit));
            append(&mut words, b": ");
            append(&mut words, reason);
            return Err(words.into_boxed());
        }
    }
    Ok(())
}

pub fn check_batch(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    project: u32,
    requester: tasks::Party,
    batch: &[Delegate],
    cancelled: &[u64],
) -> Result<(), Box<[u8]>> {
    let mut seen = List::uncapped();
    for member in batch {
        if member.executor == (tasks::Executor::Procedure { connector, code: CHANGE_CODE })
            && prepared_parameter_conflict(&member.spec.parameters)
        {
            // The change refuses these parameters at its start.
            continue;
        }
        for parameter in &member.spec.parameters {
            if let tasks::Parameter::Bytes { name: 18, value } = parameter {
                let Some(follows) = change_follows(value, env.limits.forge.follow_merge) else {
                    let mut words = List::uncapped();
                    append(&mut words, b"follows: malformed parameter 18: ");
                    append(&mut words, value);
                    return Err(words.into_boxed());
                };
                check(forge, project, requester, &follows, None, cancelled)?;
                for commit in &follows.commits {
                    if seen.as_slice().contains(commit) {
                        let mut words = List::uncapped();
                        append(&mut words, b"follows: ");
                        append(&mut words, &commit_text(commit));
                        append(&mut words, b": another change in this batch names this commit");
                        return Err(words.into_boxed());
                    }
                    seen.push(*commit).expect("bounded batch commits");
                }
            }
        }
    }
    Ok(())
}

#[must_use]
pub fn matches_owner_hold(state: &forge::FollowState) -> bool {
    match state {
        forge::FollowState::HeldByOwner(_) => true,
        forge::FollowState::NotMade
        | forge::FollowState::WaitsWord
        | forge::FollowState::WaitsFor(_)
        | forge::FollowState::Producing
        | forge::FollowState::Held(_)
        | forge::FollowState::Ended(_) => false,
    }
}

#[must_use]
pub fn pending_hold(row: &forge::FollowRow, commit: &Commit) -> bool {
    match &row.pending {
        Some(forge::follows::FollowAct::Hold { after, .. }) => after == commit,
        Some(
            forge::follows::FollowAct::Start { .. }
            | forge::follows::FollowAct::Skip { .. }
            | forge::follows::FollowAct::Merge { .. },
        )
        | None => false,
    }
}

fn append_ops(step: &mut ProcedureStep, added: Box<[Op]>) {
    if added.is_empty() {
        return;
    }
    let mut ops = List::from_boxed(core::mem::replace(&mut step.ops, Box::new([])));
    ops.raise(ops.len().saturating_add(u32::try_from(added.len()).expect("bounded added operations")));
    for op in added {
        ops.push(op).expect("room for the added operations");
    }
    step.ops = ops.into_boxed();
}

fn message_room(step: &ProcedureStep, batch: u32) -> u32 {
    let mut used = 0_u32;
    for op in &step.ops {
        let Op::Message { .. } = op else { continue };
        used = used.saturating_add(1);
    }
    batch.checked_sub(used).expect("ordinary messages fit the step batch")
}

/// Procedure delegation takes its ceilings and accounting from its offered context.
fn delegation(row: &jig_domain_contract::ops::RunContext) -> procedures::DelegationContext {
    procedures::DelegationContext {
        project: row.project,
        requester: row.requester,
        deciding: false,
        authority: row.authority.clone(),
        numbers: row.numbers,
        tasks_left: row.tasks_left,
    }
}

#[derive(Hash, Debug)]
pub struct Pending {
    pub row: forge::FollowRow,
    pub made: Box<[Made]>,
    pub act: Option<forge::follows::FollowAct>,
    pub asked: Box<[u64]>,
    pub more: bool,
}
#[derive(Hash, Debug)]
pub enum Made {
    Change(Commit),
    Question(u64),
}
#[derive(Debug)]
pub struct Plan {
    pub connector: u16,
    pub code: u32,
    pub step: u64,
    pub pending: Pending,
    pub decision: ProcedureStep,
}

#[expect(clippy::too_many_lines, reason = "the follow chooses its retained notices and admitted batch in order")]
pub fn plan(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    resolved: &Resolved,
    budgets: Budgets,
) -> Result<Option<Plan>, Box<[u8]>> {
    let task = context.task;
    let Some(mut row) = forge.follow_task(task).cloned() else { return Ok(None) };
    refresh(forge, &mut row);
    take_questions(forge, task, &mut row);
    let Some(setting) = forge.follow(row.project, row.follow).cloned() else { return Ok(None) };
    let act = row.pending.clone();
    let mut decision = ProcedureStep::new(StepEnd::Wait);
    let notices = end_notices(context.requester, env, &mut row);
    if !notices.is_empty() {
        let Some((connector, code, step)) = forge.offered_step(task) else { return Ok(None) };
        let mut more = false;
        for entry in &row.queue {
            more |= entry.notice_owed;
        }
        append_ops(&mut decision, notices);
        return Ok(Some(Plan {
            connector,
            code,
            step,
            pending: Pending { row, made: Box::new([]), act, asked: Box::new([]), more },
            decision,
        }));
    }
    let mut made = List::with_capacity(env.limits.tasks.batch);
    let mut batch = List::with_capacity(env.limits.tasks.batch);
    answer_questions(forge, env, &mut row, &mut decision);
    let (asked, more) = relay(forge, env, task, &mut row, &mut decision);
    if acts::apply(forge, env, &mut row, &mut decision).is_none() {
        return Err(b"the follow cannot apply its owner act within the specification bound".as_slice().into());
    }
    let delegation = delegation(context);
    // A remake is one batch, including the tail. No held task is released.
    let mut remake = None;
    for (at, entry) in row.queue.iter().enumerate() {
        if entry.remake
            && let Some(change) = entry.change
        {
            remake = Some((at, change));
            break;
        }
    }
    let cancels = match remake {
        Some((from, ended)) => remake_tail(forge, &mut row, from, ended),
        None => Box::new([]),
    };
    let mut count = 0_u32;
    for entry in &row.queue {
        if let forge::FollowState::Ended(_) = entry.state {
            break;
        }
        if entry.change.is_none() {
            count = count.saturating_add(1);
        }
    }
    if count > env.limits.tasks.batch && remake.is_some() {
        return Err(b"the follow's tail exceeds its step batch bound".as_slice().into());
    }
    count = count.min(env.limits.tasks.batch);
    let spend = change::change_batch_spend(&delegation, count.max(1), budgets).unwrap_or(0);
    let mut previous = None;
    for entry in &row.queue {
        if let forge::FollowState::Ended(_) = entry.state {
            break;
        }
        if entry.change.is_none() && batch.room() > 0 {
            let Some(mut member) = delegate(
                forge,
                connector,
                env,
                &delegation,
                &row,
                entry,
                &setting,
                spend,
                count.max(1),
                resolved,
                budgets,
            ) else {
                return Err(
                    b"the follow cannot fund or describe its next change within its authority and specification bound"
                        .as_slice()
                        .into(),
                );
            };
            if let Some(dependency) = previous {
                member.dependencies = Box::new([dependency]);
            }
            previous = Some(Dependency::Batch(batch.len()));
            batch.push(member).expect("follow step batch");
            made.push(Made::Change(entry.after)).expect("batch mapping");
        } else if let Some(change) = entry.change
            && live(forge, change)
        {
            previous = Some(Dependency::Existing(change));
        }
    }
    for question in &row.questions {
        if question.person.is_none() && matches_person(setting.owner) && batch.room() > 0 {
            let Some(member) = person(env, &delegation, &row, question, &setting, budgets) else {
                return Err(b"the follow cannot make its owner's question task within its authority".as_slice().into());
            };
            batch.push(member).expect("person batch room");
            made.push(Made::Question(question.number)).expect("batch mapping");
        }
    }
    let batch = batch.into_boxed();
    append_ops(&mut decision, cancels);
    let mut cancelled = List::uncapped();
    for op in &decision.ops {
        let Op::Cancel { task, .. } = op else { continue };
        cancelled.push(*task).expect("step cancels");
    }
    check_batch(forge, connector, env, row.project, tasks::Party::Task(task), &batch, cancelled.as_slice())?;
    if !batch.is_empty() {
        append_ops(&mut decision, Box::new([Op::Create { batch: Batch::Tasks(batch) }]));
    }
    let Some((route_connector, code, step)) = forge.offered_step(task) else { return Ok(None) };
    Ok(Some(Plan {
        connector: route_connector,
        code,
        step,
        pending: Pending { row, made: made.into_boxed(), act, asked, more },
        decision,
    }))
}

#[must_use]
pub fn branch<'a>(named: &'a [u8], repository: &'a forge::Repository) -> &'a [u8] {
    if named.is_empty() { &repository.landing } else { named }
}

#[must_use]
pub fn unstarted(forge: &forge::Domain, task: u64) -> bool {
    use forge_change::State;
    let Some(row) = forge.change(task) else { return true };
    match &row.change.state {
        State::Producing { requested } => !requested,
        State::Taking { .. }
        | State::Opening { .. }
        | State::Recreating { .. }
        | State::Reopening { .. }
        | State::Checking { .. }
        | State::Judging { .. }
        | State::Gating { .. }
        | State::CancellingGates { .. }
        | State::Ready { .. }
        | State::Preparing { .. }
        | State::Queued { .. }
        | State::First { .. }
        | State::Updating { .. }
        | State::WaitingProducer { .. }
        | State::Resolving { .. }
        | State::WaitingCopy { .. }
        | State::Repairing { .. }
        | State::Landing { .. }
        | State::Held { .. }
        | State::Landed { .. }
        | State::Red { .. }
        | State::Cleared { .. }
        | State::Uncleared { .. }
        | State::NoChange { .. }
        | State::Ended => false,
    }
}

use jig_domain_contract::ops::Why;
use jig_domain_contract::{Connector, Up};
use skein_lib::{Map, Queue};
use temper_engine_domain_boundary::routing::Work;

#[derive(Hash, Debug)]
pub struct Flights {
    pending: Map<(u64, u64), Pending>,
}
impl Flights {
    #[must_use]
    pub fn new(capacity: u32) -> Self {
        Self { pending: Map::with_capacity(capacity) }
    }
    pub fn keep(&mut self, task: u64, step: u64, pending: Pending) {
        self.pending.insert((task, step), pending).expect("one pending follow step");
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

#[expect(clippy::too_many_arguments, reason = "the admitted follow step carries its made tasks and question credits")]
pub fn made(
    flights: &mut Flights,
    forge: &forge::Domain,
    connector: u16,
    work: &mut Queue<Work>,
    task: u64,
    step: u64,
    children: &[u64],
    credits: &[jig_domain_contract::ops::QuestionContext],
) {
    let Some(mut pending) = flights.pending.remove(&(task, step)) else { return };
    assert_eq!(pending.made.len(), children.len(), "each admitted delegate has a task number");
    for (made, &child) in pending.made.iter().zip(children) {
        match made {
            Made::Change(after) => {
                for entry in &mut pending.row.queue {
                    if entry.after == *after {
                        entry.change = Some(child);
                    }
                }
            }
            Made::Question(number) => {
                for question in &mut pending.row.questions {
                    if question.number == *number {
                        question.person = Some(child);
                    }
                }
            }
        }
    }
    assert_eq!(pending.asked.len(), credits.len(), "each admitted relay has one credit");
    for (source, admitted) in pending.asked.iter().zip(credits) {
        for question in &mut pending.row.questions {
            if question.number == *source {
                question.relayed = Some(admitted.number);
            }
        }
    }
    if pending.more {
        work.push(Work::Connector(Connector(connector), Up::Procedures(procedures::Up::Wake { task })));
    }
    if let Some(current) = forge.follow_task(task)
        && current.pending != pending.act
    {
        pending.row.pending.clone_from(&current.pending);
    }
    refresh(forge, &mut pending.row);
    work.push(Work::Forge(forge::Event::Follow { row: pending.row }));
}

/// A made or amended change is told with its admitted specification.
pub fn spec_changed(forge: &forge::Domain, work: &mut Queue<Work>, context: &tasks::RunContext) {
    let Some(change) = forge.change(context.task) else { return };
    for parameter in &context.spec.parameters {
        if let tasks::Parameter::Bytes { name: 18, value } = parameter
            && let Some(follows) = change_follows(value, u32::MAX)
            && change.follows.as_ref() != Some(&follows)
        {
            work.push(Work::Forge(forge::Event::FollowChangeAmended {
                task: context.task,
                follows,
                words: context.spec.words.clone(),
            }));
        }
    }
}

/// A member's hold or release is told after the task write; refresh from the new context.
pub fn member_changed(flights: &Flights, forge: &forge::Domain, work: &mut Queue<Work>, requester: tasks::Party) {
    let tasks::Party::Task(parent) = requester else { return };
    let Some(mut row) = updating(flights, forge, parent) else { return };
    refresh(forge, &mut row);
    keep_refresh(forge, work, parent, row);
}

fn updating(flights: &Flights, forge: &forge::Domain, parent: u64) -> Option<forge::FollowRow> {
    let row = forge.follow_task(parent)?;
    if row.stopped.is_some() {
        return None;
    }
    for ((task, _), _) in &flights.pending {
        if *task == parent {
            // Its admitted outcome refreshes the row before keeping it.
            return None;
        }
    }
    Some(row.clone())
}

fn keep_refresh(forge: &forge::Domain, work: &mut Queue<Work>, parent: u64, row: forge::FollowRow) {
    if forge.follow_task(parent) != Some(&row) {
        work.push(Work::Forge(forge::Event::Follow { row }));
    }
}

pub fn saved(flights: &Flights, forge: &forge::Domain, work: &mut Queue<Work>, record: &jig_domain_core::Record) {
    let jig_domain_core::Record::Tasks(stored) = record else { return };
    let (tasks::Stored::Live(task) | tasks::Stored::Ended(task)) = stored else { return };
    let number = task.number;
    if let Some(mut row) = forge.follow_task(number).cloned() {
        match &task.phase {
            tasks::Phase::Closing(closing) => row.stopped = Some(ending(&closing.ending)),
            tasks::Phase::Ended(end) => row.stopped = Some(ending(end)),
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => return,
        }
        forge::follows::remaking(&mut row);
        work.push(Work::Forge(forge::Event::Follow { row }));
    } else if let tasks::Party::Task(parent) = task.requester
        && let Some(mut row) = updating(flights, forge, parent)
    {
        refresh(forge, &mut row);
        if let tasks::Phase::Ended(end) = &task.phase {
            let role_owned = if let Some(setting) = forge.follow(row.project, row.follow) {
                !matches_person(setting.owner)
            } else {
                false
            };
            for entry in &mut row.queue {
                if entry.change == Some(number) && !entry.remake {
                    record_end(entry, end, role_owned);
                }
            }
            for question in &mut row.questions {
                if question.person == Some(number) {
                    question.answer = Some(match end {
                        tasks::Ending::Done(tasks::TaskResult::Report { words }) => words.clone(),
                        tasks::Ending::Done(_) | tasks::Ending::Failed { .. } | tasks::Ending::Cancelled { .. } => {
                            b"The follow's owner gave no answer.".as_slice().into()
                        }
                    });
                }
            }
        }
        keep_refresh(forge, work, parent, row);
    }
}

pub fn refused(flights: &mut Flights, task: u64, step: u64, why: &Why) -> Option<Box<[u8]>> {
    flights.pending.remove(&(task, step))?;
    let mut words = List::uncapped();
    append(&mut words, b"the follow's step was refused: ");
    match why {
        Why::Denied { findings, .. } => forge::hold_words::findings(&mut words, findings),
        Why::Problem(problem) => {
            let reason: &[u8] = if problem.why == tasks::Refusal::Tree {
                b"lifetime task capacity".as_slice()
            } else if problem.why == tasks::Refusal::Funding {
                b"insufficient spend"
            } else if problem.why == tasks::Refusal::Batch {
                b"step batch capacity"
            } else if problem.why == tasks::Refusal::Spec {
                b"specification bound"
            } else if problem.why == tasks::Refusal::Depth {
                b"delegation depth"
            } else if problem.why == tasks::Refusal::Busy {
                b"inbox or live task capacity"
            } else {
                b"task admission failed"
            };
            append(&mut words, reason);
        }
        Why::Moved { .. } => append(&mut words, b"a delegate's revision moved"),
        Why::Refusal(jig_domain_contract::ops::party::Refusal::NotOffered) => {
            append(&mut words, b"operation not offered");
        }
        Why::Refusal(_) | Why::Note(_) | Why::HoldOwner { .. } | Why::Again { .. } | Why::Unavailable => {
            append(&mut words, b"step admission failed");
        }
    }
    Some(words.into_boxed())
}
