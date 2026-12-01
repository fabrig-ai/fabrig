//! Standing follow decisions (temper/docs/design/domain/forge/follows.md, 4–5).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use super::{Box, Domain, Env, Limits, List, ProcedureStep, StepEnd, Work, append, forge, tasks};
use forge::follows::{FollowQuestion, FollowRefusal};
use jig_domain_contract::ops::Why;
use jig_domain_contract::ops::{Batch, Op};
use jig_domain_contract::{Up, procedures};
use jig_domain_core::Dependency;
use skein_forge::api::Commit;
mod acts;
#[cfg(test)]
mod tests;
#[derive(Hash, Debug)]
pub(crate) struct Pending {
    row: forge::FollowRow,
    made: Box<[Made]>,
    act: Option<forge::follows::FollowAct>,
    asked: Box<[u64]>,
    more: bool,
    credits: Box<[u64]>,
}
#[derive(Hash, Debug)]
enum Made {
    Change(Commit),
    Question(u64),
}
impl Domain {
    pub fn follow_start(&mut self, project: u32, follow: u32, after: Commit) -> Result<(), FollowRefusal> {
        let row = self.forge.follow_start(project, follow, after)?;
        self.work.push(Work::Forge(forge::Event::Follow { row }));
        Ok(())
    }
}
pub(super) fn start(domain: &mut Domain, env: &Env<Limits>, project: u32, follow: u32) {
    let Some(row) = domain.forge.follow_row(project, follow).cloned() else { return };
    if row.task.is_some() || row.stopped.is_some() {
        return;
    }
    let Some(setting) = domain.forge.follow(project, follow) else { return };
    let Some(source) = domain.forge.repository(setting.source.repository) else { return };
    let Some(target) = domain.forge.repository(setting.target.repository) else { return };
    let mut words = List::uncapped();
    append(&mut words, b"Follow ");
    append(&mut words, &super::decimal(u64::from(follow)));
    append(&mut words, b" of project ");
    append(&mut words, &super::decimal(u64::from(project)));
    append(&mut words, b": ");
    append(&mut words, &super::repository_name(source));
    append(&mut words, b" ");
    append(&mut words, branch(&setting.source.branch, source));
    append(&mut words, b" into ");
    append(&mut words, &super::repository_name(target));
    append(&mut words, b" ");
    append(&mut words, branch(&setting.target.branch, target));
    let owner = setting.owner;
    super::super::seeds::forge(
        domain,
        env,
        procedures::SeedAsk::RepairOrProcedure { project },
        super::SeedDraft::Follow { row, owner, words },
    );
}

pub(super) fn seeded(
    domain: &mut Domain,
    env: &Env<Limits>,
    mut row: forge::FollowRow,
    owner: forge::settings::FollowOwner,
    words: List<u8>,
    seed: procedures::RepairSeed,
) -> bool {
    let executor = tasks::Executor::Procedure { connector: domain.config.forge_connector, code: super::FOLLOW_CODE };
    let spec = tasks::Spec {
        job: None,
        asks: false,
        words: words.into_boxed(),
        parameters: Box::new([]),
        inputs: Box::new([]),
    };
    let contract = tasks::Contract::Report { words: env.limits.tasks.result_bytes };
    row.task = Some(seed.number());
    match owner {
        forge::settings::FollowOwner::Person(_) => {
            crate::route::forge_procedure(
                domain,
                procedures::Up::Repair(Box::new(procedures::Repair {
                    seed,
                    executor,
                    spec,
                    contract,
                    holdings: Box::new([]),
                })),
            );
            domain.work.push(Work::Forge(forge::Event::Follow { row }));
            true
        }
        forge::settings::FollowOwner::Task(owner) => {
            let Some(context) = domain.engine.handed_down(owner) else {
                stop(domain, row, owner, b"lifetime task capacity or unavailable owner");
                return false;
            };
            match seed.delegate(owner, &context, domain.config.forge_connector, super::FOLLOW_CODE, spec, contract) {
                Ok(make) => {
                    domain.work.push(Work::Forge(forge::Event::Follow { row }));
                    crate::route::forge_procedure(domain, make);
                    true
                }
                Err(why) => {
                    stop(domain, row, owner, refusal(why));
                    false
                }
            }
        }
    }
}
fn stop(domain: &mut Domain, mut row: forge::FollowRow, owner: u64, why: &[u8]) {
    let mut words = List::uncapped();
    append(&mut words, b"its owner, task ");
    append(&mut words, &super::decimal(owner));
    append(&mut words, b", could not make its task: ");
    append(&mut words, why);
    row.stopped = Some(words.into_boxed());
    domain.work.push(Work::Forge(forge::Event::Follow { row }));
}
fn refusal(why: tasks::Refusal) -> &'static [u8] {
    if why == tasks::Refusal::Funding {
        b"insufficient spend"
    } else if why == tasks::Refusal::Depth {
        b"delegation depth"
    } else if why == tasks::Refusal::Tree {
        b"lifetime task capacity"
    } else {
        b"task admission refused"
    }
}
pub(crate) fn make_refused(domain: &mut Domain, task: u64, why: tasks::Refusal) -> bool {
    if domain.engine.core().tasks.task(task).is_some() {
        return false;
    }
    let Some(row) = domain.forge.follow_task(task).cloned() else { return false };
    let Some(setting) = domain.forge.follow(row.project, row.follow) else { return false };
    let forge::settings::FollowOwner::Task(owner) = setting.owner else { return false };
    stop(domain, row, owner, refusal(why));
    true
}
fn branch<'a>(named: &'a [u8], repository: &'a forge::Repository) -> &'a [u8] {
    if named.is_empty() { &repository.landing } else { named }
}
#[expect(clippy::too_many_lines, reason = "the owner act and ordered delegate batch form one procedure decision")]
pub(crate) fn step(domain: &mut Domain, env: &Env<Limits>, context: &tasks::RunContext) {
    let task = context.task;
    let Some(mut row) = domain.forge.follow_task(task).cloned() else { return };
    refresh(domain, &mut row);
    take_questions(domain, task, &mut row);
    let Some(setting) = domain.forge.follow(row.project, row.follow).cloned() else { return };
    let act = row.pending.clone();
    let mut decision = ProcedureStep::new(StepEnd::Wait);
    let notices = end_notices(context.requester, env, &mut row);
    if !notices.is_empty() {
        // Clear only the marks in this submitted batch. The admitted step saves the
        // row with its messages, and the saved row wakes the follow for remaining work.
        super::append_ops(&mut decision, notices);
        submit(
            domain,
            task,
            decision,
            Pending { row, made: Box::new([]), act, asked: Box::new([]), more: false, credits: Box::new([]) },
        );
        return;
    }
    let mut made = List::with_capacity(env.limits.tasks.batch);
    let mut batch = List::with_capacity(env.limits.tasks.batch);
    answer_questions(domain, env, &mut row, &mut decision);
    let (asked, more) = relay(domain, env, task, &mut row, &mut decision);
    if acts::apply(domain, env, &mut row, &mut decision).is_none() {
        super::holds::hold(domain, task, b"the follow cannot apply its owner act within the specification bound");
        return;
    }
    let Some(delegation) = domain.engine.handed_down(task) else { return };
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
        Some((from, ended)) => remake_tail(domain, &mut row, from, ended),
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
        super::holds::hold(domain, task, b"the follow's tail exceeds its step batch bound");
        return;
    }
    count = count.min(env.limits.tasks.batch);
    let spend = super::change_batch_spend(&delegation, count.max(1)).unwrap_or(0);
    let mut previous = None;
    for entry in &row.queue {
        if let forge::FollowState::Ended(_) = entry.state {
            break;
        }
        if entry.change.is_none() && batch.room() > 0 {
            let Some(mut member) = delegate(domain, env, &delegation, &row, entry, &setting, spend, count.max(1))
            else {
                super::holds::hold(
                    domain,
                    task,
                    b"the follow cannot fund or describe its next change within its authority and specification bound",
                );
                return;
            };
            if let Some(dependency) = previous {
                member.dependencies = Box::new([dependency]);
            }
            previous = Some(Dependency::Batch(batch.len()));
            batch.push(member).expect("follow step batch");
            made.push(Made::Change(entry.after)).expect("batch mapping");
        } else if let Some(change) = entry.change
            && live(domain, change)
        {
            previous = Some(Dependency::Existing(change));
        }
    }
    for question in &row.questions {
        if question.person.is_none() && matches_person(setting.owner) && batch.room() > 0 {
            let Some(member) = person(env, &delegation, &row, question, &setting) else {
                super::holds::hold(
                    domain,
                    task,
                    b"the follow cannot make its owner's question task within its authority",
                );
                return;
            };
            batch.push(member).expect("person batch room");
            made.push(Made::Question(question.number)).expect("batch mapping");
        }
    }
    let batch = batch.into_boxed();
    super::append_ops(&mut decision, cancels);
    let mut cancelled = List::uncapped();
    for op in &decision.ops {
        let Op::Cancel { task, .. } = op else { continue };
        cancelled.push(*task).expect("step cancels");
    }
    if let Err(words) = check_batch(domain, env, row.project, tasks::Party::Task(task), &batch, cancelled.as_slice()) {
        super::holds::hold(domain, task, &words);
        return;
    }
    if !batch.is_empty() {
        super::append_ops(&mut decision, Box::new([Op::Create { batch: Batch::Tasks(batch) }]));
    }
    submit(domain, task, decision, Pending { row, made: made.into_boxed(), act, asked, more, credits: Box::new([]) });
}

fn submit(domain: &mut Domain, task: u64, decision: ProcedureStep, mut pending: Pending) {
    let Some((connector, code, step)) = domain.engine.core().tasks.procedure_due(task) else { return };
    let record = domain.engine.core().tasks.task(task).expect("live follow");
    let released = record.due_reason == tasks::Why::Released;
    let mut credits = List::uncapped();
    for credit in &record.questions {
        credits.push(credit.number).expect("live credits");
    }
    if released {
        domain.forge.release_follow_wait(task);
    }
    pending.credits = credits.into_boxed();
    domain.follow_steps.insert((task, step), pending).expect("one pending follow step");
    domain.work.push(super::super::procedure_step(connector, task, step, code, decision));
}
/// Shared tail planner for start and skip of an ended entry. Keeps every owner's word.
pub(crate) fn remake_tail(domain: &Domain, row: &mut forge::FollowRow, from: usize, ended: u64) -> Box<[Op]> {
    let mut cancels = List::uncapped();
    for (at, entry) in row.queue.iter_mut().enumerate() {
        if at >= from {
            if let Some(task) = entry.change
                && live(domain, task)
            {
                let mut reason = List::uncapped();
                append(&mut reason, b"made again after change ");
                append(&mut reason, &super::decimal(ended));
                append(&mut reason, b" ended");
                cancels.push(Op::Cancel { task, reason: reason.into_boxed(), grace: None }).expect("follow queue");
            }
            entry.change = None;
            if !matches_owner_hold(&entry.state) {
                entry.state = forge::FollowState::NotMade;
            }
            entry.remake = false;
            entry.notice_owed = false;
        }
    }
    cancels.into_boxed()
}
pub(in crate::route) fn live(domain: &Domain, task: u64) -> bool {
    match domain.engine.core().tasks.task(task) {
        Some(row) => match row.phase {
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => true,
            tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => false,
        },
        None => false,
    }
}
fn refresh(domain: &Domain, row: &mut forge::FollowRow) {
    let Some(setting) = domain.forge.follow(row.project, row.follow) else { return };
    for entry in &mut row.queue {
        let Some(change) = entry.change else { continue };
        if matches_owner_hold(&entry.state) || entry.remake {
            continue;
        }
        let Some(task) = domain.engine.core().tasks.task(change) else { continue };
        entry.state = match &task.phase {
            tasks::Phase::Held { source, .. } => forge::FollowState::Held(match source.as_deref() {
                Some(tasks::HoldSource::Account { words, .. }) => words.clone(),
                Some(_) | None => b"dependency or task hold".as_slice().into(),
            }),
            tasks::Phase::Closing(closing) => {
                record_end(entry, &closing.ending, !matches_person(setting.owner));
                continue;
            }
            tasks::Phase::Ended(end) => {
                record_end(entry, end, !matches_person(setting.owner));
                continue;
            }
            tasks::Phase::Waiting | tasks::Phase::Active(_) => {
                if let Some(dependency) = task.waiting_on.first() {
                    forge::FollowState::WaitsFor(*dependency)
                } else if setting.start == forge::settings::FollowStart::Owner
                    && !entry.word
                    && unstarted(domain, change)
                {
                    forge::FollowState::WaitsWord
                } else {
                    forge::FollowState::Producing
                }
            }
        };
    }
}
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

fn end_words(follow: u32, change: u64, reason: &[u8], after: &Commit, bound: usize) -> Box<[u8]> {
    use skein_lib::{Decimal, bytes};
    let prefix = bytes::concat(&[
        b"Follow ",
        Decimal::of(u64::from(follow)).as_bytes(),
        b"'s change ",
        Decimal::of(change).as_bytes(),
        b" ended without landing: ",
    ]);
    let suffix = bytes::concat(&[
        b"\n\nStart it again or skip it with your follow tool: landing ",
        &super::commit_text(after),
        b".",
    ]);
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

fn ending(end: &tasks::Ending) -> Box<[u8]> {
    let words = match end {
        tasks::Ending::Cancelled { reason, .. } | tasks::Ending::Failed { reason } => reason.as_ref(),
        tasks::Ending::Done(_) => b"the change ended without landing",
    };
    temper_engine_domain_forge_closer::first_line(words).into()
}
#[expect(clippy::too_many_arguments, reason = "the follow, entry, authority and bounds are independent step inputs")]
fn delegate(
    domain: &Domain,
    env: &Env<Limits>,
    context: &tasks::DelegationContext,
    row: &forge::FollowRow,
    entry: &forge::FollowEntry,
    setting: &forge::settings::Follow,
    spend: u64,
    count: u32,
) -> Option<super::super::Delegate> {
    let target = domain.forge.repository(setting.target.repository)?;
    let base = Box::from(branch(&setting.target.branch, target));
    let mut call = crate::ChangeCall::words(b"Follow".as_slice().into(), None);
    if let Some(producer) = &setting.producer {
        (call.producer, call.llm) = super::change_llm::read(producer)?;
    }
    // Up is encoded by parameter 18, not parameter 14.
    call.questions = Some(crate::ChangeQuestions::None);
    let mut context = context.clone();
    context.tasks_left = context.tasks_left.checked_div(count)?;
    let origin =
        super::ChangeOrigin { authority: context.authority.clone(), tasks_left: context.tasks_left, source: None };
    let mut member = super::chat_change(domain, env, &origin, &call, target, base, None, spend).ok()?;
    member.authority.grants =
        super::change_inputs(domain, &env.limits).change_grants(target, &context.authority.grants, true, false).ok()?;
    member.spec = describe(domain, env, row, core::slice::from_ref(entry), member.spec)?;
    Some(member)
}
fn describe(
    domain: &Domain,
    env: &Env<Limits>,
    row: &forge::FollowRow,
    entries: &[forge::FollowEntry],
    mut spec: tasks::Spec,
) -> Option<tasks::Spec> {
    let setting = domain.forge.follow(row.project, row.follow)?;
    let source = domain.forge.repository(setting.source.repository)?;
    let target = domain.forge.repository(setting.target.repository)?;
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
    append(&mut follows, &super::decimal(u64::from(row.follow)));
    append(&mut follows, b":");
    let mut first = true;
    for entry in entries {
        if !first {
            append(&mut follows, b",");
        }
        append(&mut follows, &super::commit_text(&entry.after));
        first = false;
    }
    bytes = bytes.checked_add(follows.len())?;
    parameters.push(tasks::Parameter::Bytes { name: 18, value: follows.into_boxed() }).ok()?;
    let configured = domain.forge.configured(source.provider.forge)?;
    let pages = configured.web.as_deref().unwrap_or(&configured.git);
    spec.words = forge::follows::words::build(
        entries,
        &forge::follows::words::Words {
            follow: row.follow,
            source: super::repository_name(source),
            branch: branch(&setting.source.branch, source).into(),
            target: super::repository_name(target),
            target_branch: branch(&setting.target.branch, target).into(),
            pages: pages.into(),
            paths: setting.source.paths.clone(),
        },
        env.limits.tasks.spec_bytes.checked_sub(bytes)?,
    )?;
    spec.parameters = parameters.into_boxed();
    Some(spec)
}
fn take_questions(domain: &Domain, task: u64, row: &mut forge::FollowRow) {
    let Some(record) = domain.engine.core().tasks.task(task) else { return };
    let offered = domain.engine.core().tasks.procedure_offered(task).unwrap_or(0);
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
fn matches_person(owner: forge::settings::FollowOwner) -> bool {
    match owner {
        forge::settings::FollowOwner::Person(_) => true,
        forge::settings::FollowOwner::Task(_) => false,
    }
}
fn relay(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    row: &mut forge::FollowRow,
    decision: &mut ProcedureStep,
) -> (Box<[u64]>, bool) {
    let mut asked = List::uncapped();
    let mut more = false;
    let Some(record) = domain.engine.core().tasks.task(task) else { return (asked.into_boxed(), more) };
    let tasks::Party::Task(owner) = record.requester else { return (asked.into_boxed(), more) };
    let mut messages = List::with_capacity(super::message_room(decision, env.limits.tasks.batch));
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
        append(&mut words, &super::decimal(u64::from(row.follow)));
        append(&mut words, b"'s change ");
        append(&mut words, &super::decimal(question.change));
        append(&mut words, b" asks (question ");
        append(&mut words, &super::decimal(question.number));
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
    super::append_ops(decision, messages.into_boxed());
    (asked.into_boxed(), more)
}
fn person(
    env: &Env<Limits>,
    context: &tasks::DelegationContext,
    row: &forge::FollowRow,
    question: &FollowQuestion,
    setting: &forge::settings::Follow,
) -> Option<super::super::Delegate> {
    let authority = super::child_authority(context)?;
    let forge::settings::FollowOwner::Person(owner) = setting.owner else { return None };
    let mut words = List::uncapped();
    append(&mut words, b"Follow ");
    append(&mut words, &super::decimal(u64::from(row.follow)));
    append(&mut words, b"'s change ");
    append(&mut words, &super::decimal(question.change));
    append(&mut words, b" asks (question ");
    append(&mut words, &super::decimal(question.number));
    append(&mut words, b"): ");
    append(&mut words, &question.words);
    Some(question_task(env, authority, owner, words.as_slice()))
}

pub(super) fn question_task(
    env: &Env<Limits>,
    mut authority: tasks::Authority,
    person: u64,
    words: &[u8],
) -> super::super::Delegate {
    authority.tools = tasks::Tools(0);
    authority.grants = Box::new([]);
    authority.budget.spend = 0;
    authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    super::super::Delegate {
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: jig_domain_tasks::CharterScope::Project,
        executor: tasks::Executor::Person(tasks::PersonAddress::Person(person)),
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: forge::text::fit(words, skein_lib::usize_of(env.limits.tasks.spec_bytes), "…".as_bytes()),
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
        budget: super::people::Budget::Named,
    }
}
fn answer_questions(domain: &Domain, env: &Env<Limits>, row: &mut forge::FollowRow, decision: &mut ProcedureStep) {
    let mut kept = List::uncapped();
    let mut messages = List::with_capacity(env.limits.tasks.batch);
    let mut cancels = List::with_capacity(env.limits.tasks.batch);
    for question in &row.questions {
        if !live(domain, question.change) {
            if let Some(person) = question.person
                && live(domain, person)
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
    super::append_ops(decision, messages.into_boxed());
    super::append_ops(decision, cancels.into_boxed());
}
pub(crate) fn made(domain: &mut Domain, task: u64, step: u64, first: Option<u64>) {
    let Some(mut pending) = domain.follow_steps.remove(&(task, step)) else { return };
    if let Some(first) = first {
        for (offset, made) in pending.made.iter().enumerate() {
            let child = first.checked_add(skein_lib::len_u64(offset)).expect("batch task number");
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
    }
    let record = domain.engine.core().tasks.task(task).expect("admitted follow step");
    let mut credits = List::uncapped();
    for credit in &record.questions {
        if !pending.credits.contains(&credit.number) {
            credits.push(credit.number).expect("admitted credits");
        }
    }
    assert_eq!(pending.asked.len(), skein_lib::usize_of(credits.len()), "each admitted relay has one credit");
    for (source, admitted) in pending.asked.iter().zip(credits.as_slice()) {
        for question in &mut pending.row.questions {
            if question.number == *source {
                question.relayed = Some(*admitted);
            }
        }
    }
    if pending.more {
        crate::route::forge_up(domain, Up::Procedures(procedures::Up::Wake { task }));
    }
    for entry in &pending.row.queue {
        if let Some(task) = entry.change
            && let Some(record) = domain.engine.core().tasks.task(task)
            && let Some(change) = domain.forge.change(task)
        {
            for parameter in &record.spec.parameters {
                if let tasks::Parameter::Bytes { name: 18, value } = parameter {
                    let follows = super::change_follows(value, u32::MAX);
                    if change.follows != follows
                        && let Some(follows) = follows
                    {
                        domain.work.push(Work::Forge(forge::Event::FollowChangeAmended {
                            task,
                            follows,
                            words: record.spec.words.clone(),
                        }));
                    }
                }
            }
        }
    }
    if let Some(current) = domain.forge.follow_task(task)
        && current.pending != pending.act
    {
        pending.row.pending.clone_from(&current.pending);
    }
    refresh(domain, &mut pending.row);
    domain.work.push(Work::Forge(forge::Event::Follow { row: pending.row }));
}
pub(crate) fn refused(domain: &mut Domain, task: u64, step: u64, why: &Why) -> bool {
    if domain.follow_steps.remove(&(task, step)).is_none() {
        return false;
    }
    let mut words = List::uncapped();
    append(&mut words, b"the follow's step was refused: ");
    match why {
        Why::Denied { findings, .. } => super::holds::findings(&mut words, findings),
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
    super::holds::hold(domain, task, words.as_slice());
    true
}
pub(in crate::route) fn held_wait(forge: &mut forge::Domain, task: u64, why: tasks::Hold) {
    if why == tasks::Hold::Stalled {
        forge.stall_follow_wait(task);
    } else {
        forge.hold_follow_wait(task);
    }
}

pub(crate) fn saved(domain: &mut Domain, record: &jig_domain_core::Record) {
    let jig_domain_core::Record::Tasks(stored) = record else { return };
    let (tasks::Stored::Live(task) | tasks::Stored::Ended(task)) = stored else { return };
    let number = task.number;
    if let Some(mut row) = domain.forge.follow_task(number).cloned() {
        match &task.phase {
            tasks::Phase::Closing(closing) => row.stopped = Some(ending(&closing.ending)),
            tasks::Phase::Ended(end) => row.stopped = Some(ending(end)),
            tasks::Phase::Held { why, .. } => {
                held_wait(&mut domain.forge, number, *why);
                return;
            }
            tasks::Phase::Waiting | tasks::Phase::Active(_) => return,
        }
        forge::follows::remaking(&mut row);
        domain.work.push(Work::Forge(forge::Event::Follow { row }));
    } else if let tasks::Party::Task(parent) = task.requester
        && let Some(mut row) = domain.forge.follow_task(parent).cloned()
    {
        if row.stopped.is_some() {
            return;
        }
        for ((task, _), _) in &domain.follow_steps {
            if *task == parent {
                return;
            }
        }
        refresh(domain, &mut row);
        if let tasks::Phase::Ended(end) = &task.phase {
            let role_owned = if let Some(setting) = domain.forge.follow(row.project, row.follow) {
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
        if domain.forge.follow_task(parent) != Some(&row) {
            domain.work.push(Work::Forge(forge::Event::Follow { row }));
        }
    }
}
fn unstarted(domain: &Domain, task: u64) -> bool {
    use super::forge_change::State;
    let Some(row) = domain.forge.change(task) else { return true };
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
pub(crate) fn owner_wait(domain: &Domain, task: u64, project: u32, follows: &forge::ChangeFollows) -> bool {
    if !unstarted(domain, task) {
        return false;
    }
    let Some(setting) = domain.forge.follow(project, follows.follow) else { return true };
    let Some(row) = domain.forge.follow_row(project, follows.follow) else { return true };

    for after in &follows.commits {
        for entry in &row.queue {
            if entry.after == *after
                && (matches_owner_hold(&entry.state)
                    || pending_hold(row, after)
                    || (setting.start == forge::settings::FollowStart::Owner && !entry.word))
            {
                return true;
            }
        }
    }
    false
}
/// Admission before allocating delegates. Changes cancelled by this decision do not occupy commits.
pub(crate) fn check(
    domain: &Domain,
    project: u32,
    requester: tasks::Party,
    follows: &forge::ChangeFollows,
    own: Option<u64>,
    cancelled: &[u64],
) -> Result<(), Box<[u8]>> {
    let row = domain.forge.follow_row(project, follows.follow);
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
                for task in domain.forge.change_tasks() {
                    if Some(task) == own || cancelled.contains(&task) || !live(domain, task) {
                        continue;
                    }
                    if let Some(change) = domain.forge.change(task)
                        && let Some(other) = &change.follows
                        && other.follow == follows.follow
                        && other.commits.contains(commit)
                        && let Some(repository) = domain.forge.repository(change.repository)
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
            append(&mut words, &super::commit_text(commit));
            append(&mut words, b": ");
            append(&mut words, reason);
            return Err(words.into_boxed());
        }
    }
    Ok(())
}
pub(crate) fn check_batch(
    domain: &Domain,
    env: &Env<Limits>,
    project: u32,
    requester: tasks::Party,
    batch: &[super::super::Delegate],
    cancelled: &[u64],
) -> Result<(), Box<[u8]>> {
    let mut seen = List::uncapped();
    for member in batch {
        if member.executor
            == (tasks::Executor::Procedure { connector: domain.config.forge_connector, code: super::CHANGE_CODE })
            && super::prepared_parameter_conflict(&member.spec.parameters)
        {
            // The change refuses these parameters at its start.
            continue;
        }
        for parameter in &member.spec.parameters {
            if let tasks::Parameter::Bytes { name: 18, value } = parameter {
                let Some(follows) = super::change_follows(value, env.limits.forge.follow_merge) else {
                    let mut words = List::uncapped();
                    append(&mut words, b"follows: malformed parameter 18: ");
                    append(&mut words, value);
                    return Err(words.into_boxed());
                };
                check(domain, project, requester, &follows, None, cancelled)?;
                for commit in &follows.commits {
                    if seen.as_slice().contains(commit) {
                        let mut words = List::uncapped();
                        append(&mut words, b"follows: ");
                        append(&mut words, &super::commit_text(commit));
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

fn matches_owner_hold(state: &forge::FollowState) -> bool {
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
fn pending_hold(row: &forge::FollowRow, commit: &Commit) -> bool {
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
