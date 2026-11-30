//! Offered acts are read once, then kept by the shared client's request table.
pub mod choice;
mod goal;
mod milestone;
mod need;
mod project_role;
mod role;
mod subject;
use super::{Called, Out, Runner, finish};
use crate::jig::{
    Limits,
    call::{Call, Value, Values, number, value},
    names,
    render::{
        self,
        outcome::{ActRead, Operation},
    },
    rows,
};
use alloc::boxed::Box;
use jig_client::{Client, Event, Handle, Key, Latest, Readable, Readout, contract as c, shapes};
use skein_lib::{Decimal, Env, List, Queue, Writer};
#[derive(Debug)]
pub(super) struct Reading {
    called: Called,
    follow: Option<Follow>,
}
#[derive(Debug)]
enum Follow {
    Scope(c::ReadValue),
    Close(Box<c::Task>),
}
#[derive(Debug)]
pub(super) struct Sent {
    pub(super) called: Called,
    pub(super) operation: Operation,
    pub(super) holder: Option<c::AskAccountHolder>,
    pub(super) dispatched: bool,
    alternate: Option<c::Ask>,
}
/// A durable visibility answer waits within its call for me to carry its page
/// (client/ctl/tools-acts.md, 1).
#[derive(Debug)]
pub(super) struct Visibility {
    called: Called,
    project: u32,
    public: bool,
}
#[must_use]
pub fn me<'a>(runner: &Runner, client: &'a Client) -> Option<&'a c::Me> {
    match client.document(runner.me())?.latest? {
        Latest::Jig(c::Delivery::Me(me)) => Some(me),
        Latest::Jig(_) | Latest::Family(_) => None,
    }
}
pub(super) fn start(runner: &mut Runner, client: &Client, env: &Env<Limits>, mut called: Called, out: &mut Queue<Out>) {
    if (called.call.tool == rows::GOAL_START_AT
        || called.call.tool == rows::CHAT_CREATE_AT
        || called.call.tool == rows::ROLE_START_AT)
        && let Some(me) = me(runner, client)
        && let Err(why) = creation_names(&mut called.call, me)
    {
        prepared(runner, client, env, called, Err(why), out);
        return;
    }
    if called.call.tool == rows::CHANGE_SETTINGS_AT || called.call.tool == rows::PROPOSE_SETTINGS_AT {
        let Some(me) = me(runner, client) else { return };
        let request = settings_request(&called.call, &env.limits, me);
        prepared(runner, client, env, called, request, out);
        return;
    }
    if called.call.tool == rows::WITHDRAW_AT {
        let Some(me) = me(runner, client) else { return };
        let request = withdraw(&called.call, me);
        prepared(runner, client, env, called, request, out);
        return;
    }
    if let Some(request) = immediate(&called.call, &env.limits) {
        prepared(runner, client, env, called, request, out);
        return;
    }
    if called.call.tool == rows::PROJECT_FUND_AT
        || called.call.tool == rows::PROJECT_AMEND_AT
        || called.call.tool == rows::PROJECT_DELETE_AT
        || called.call.tool == rows::PARTY_MAKE_AT
        || called.call.tool == rows::PARTY_REISSUE_AT
    {
        let Some(me) = me(runner, client) else { return };
        let request = if called.call.tool == rows::PARTY_MAKE_AT {
            party_make(&called.call, me, &env.limits)
        } else if called.call.tool == rows::PARTY_REISSUE_AT {
            party_reissue(&called.call, me)
        } else if called.call.tool == rows::PROJECT_AMEND_AT {
            project_amend(&called.call, me)
        } else if called.call.tool == rows::PROJECT_DELETE_AT {
            project_delete(&called.call, me)
        } else {
            project_fund(&called.call, me)
        };
        prepared(runner, client, env, called, request, out);
        return;
    }
    if called.call.tool == rows::CHAT_CREATE_AT
        || (called.call.tool == rows::GOAL_START_AT && number(&called.call, 11).is_none())
        || called.call.tool == rows::MILESTONE_NEW_AT
        || called.call.tool == rows::ROLE_START_AT
        || called.call.tool == rows::NEED_ASK_AT
    {
        let Some(me) = me(runner, client) else { return };
        let ask = creation(runner, &called.call, me, &env.limits);
        prepared(runner, client, env, called, ask, out);
        return;
    }
    let read = if called.call.tool == rows::PROJECT_ROLE_AT {
        let Some(me) = me(runner, client) else { return };
        let Some(project) = super::reads::project(&called.call, me) else {
            prepared(runner, client, env, called, Err(project_role::UNKNOWN), out);
            return;
        };
        c::Read::Project { project }
    } else {
        act_read(&called.call)
    };
    out.push(Out::Client {
        event: Event::Read {
            handle: Handle { asker: runner.asker, number: (u64::from(called.call_number) << 32u32) | 1 },
            read: Readable::Jig(read),
        },
    });
    runner.acts.insert(called.call_number, Reading { called, follow: None });
}
// client/ctl/areas.md, area 2: admission needs the maker, never the proposal read.
fn withdraw(call: &Call, me: &c::Me) -> Prepared {
    let Some(Value::Proposal(key)) = value(call, 0) else { unreachable!("proposal argument") };
    if key.proposer != c::Proposer::Party(me.party.number) {
        return Err(Failed::Fixed(b"proposal withdraw needs your party's pN/K"));
    }
    let project = super::reads::selected_project(value(call, 1), me).ok_or(Failed::Fixed(b"unknown project"))?;
    Ok((Request::Ask(c::Ask::Withdraw { project, proposal: key.number }), None))
}
fn immediate(call: &Call, limits: &Limits) -> Option<Prepared> {
    let request = match call.tool {
        rows::PROJECT_MAKE_AT => project_make(call, limits),
        rows::LIFT_AT => Ok((
            Request::Ask(c::Ask::Lift {
                hold: number(call, 0).expect("hold argument"),
                revision: c::Revision { value: number(call, 1).expect("revision argument") },
                with_tasks: value(call, 2).is_some(),
            }),
            None,
        )),
        rows::RESTORE_AT => restore_request(call, limits),
        rows::MOVE_TO_NEWEST_AT => {
            let revision = u32::try_from(number(call, 0).expect("revision argument")).expect("revision fits u32");
            Ok((Request::Ask(c::Ask::MoveToNewest(c::MoveToNewest { revision })), None))
        }
        _ => return None,
    };
    Some(request)
}
// client/ctl/tools-acts.md, 1: the host alone handles the output file.
fn party_make(call: &Call, me: &c::Me, limits: &Limits) -> Prepared {
    let project = super::reads::project(call, me).ok_or(Failed::Fixed(b"unknown project"))?;
    let role = match u32::try_from(number(call, 1).expect("role argument")).expect("role fits") {
        0 => c::HeldRole::Owner,
        1 => c::HeldRole::Maintainer,
        2 => c::HeldRole::Member,
        3 => c::HeldRole::Observer,
        role => c::HeldRole::Policy { role },
    };
    Ok((Request::Ask(c::Ask::MakeService { project, name: words(call, 3, limits)?, role }), None))
}
fn party_reissue(call: &Call, me: &c::Me) -> Prepared {
    const PREFIX: &[u8] = b"party ";
    const SUFFIX: &[u8] = b" is this directory's own party; an owner's directory reissues its credential";
    let party = number(call, 0).expect("party argument");
    if party == me.party.number {
        let party = Decimal::of(party);
        let size = PREFIX
            .len()
            .checked_add(SUFFIX.len())
            .expect("fixed refusal")
            .checked_add(party.as_bytes().len())
            .expect("party number fits");
        let mut reason = Writer::new(size);
        for part in [PREFIX, party.as_bytes(), SUFFIX] {
            reason.put(part).expect("measured reissue refusal");
        }
        return Err(Failed::Detail(reason.finish()));
    }
    Ok((Request::Ask(c::Ask::ReissueService { party }), None))
}
fn project_make(call: &Call, limits: &Limits) -> Prepared {
    let name = words(call, 0, limits)?;
    Ok((Request::Ask(c::Ask::MakeProject { name, policy: 1 }), None))
}
fn restore_request(call: &Call, limits: &Limits) -> Prepared {
    let reason = words(call, 1, limits)?;
    let revision = u32::try_from(number(call, 0).expect("revision argument")).expect("revision fits u32");
    Ok((Request::Ask(c::Ask::Restore { revision, reason }), None))
}
fn settings_request(call: &Call, limits: &Limits, me: &c::Me) -> Prepared {
    let settings = match crate::jig::settings_file::request(call, limits) {
        Ok(settings) => settings,
        Err(why) => return Err(Failed::Detail(why)),
    };
    if let Some(why) = choice::settings_choice(settings.items.as_slice(), me) {
        return Err(Failed::Detail(why));
    }
    let ask = if call.tool == rows::PROPOSE_SETTINGS_AT {
        c::Ask::Propose {
            project: 0,
            reason: words(call, 1, limits)?,
            action: c::ProposeAction::Settings(c::ProposeSettings { against: settings.against, items: settings.items }),
        }
    } else {
        c::Ask::ChangeSettings(settings)
    };
    Ok((Request::Ask(ask), None))
}
fn act_read(call: &Call) -> c::Read {
    let task = number(call, 0).unwrap_or(0);
    match call.tool {
        rows::DECIDE_AT => {
            let Some(Value::Proposal(proposal)) = value(call, 0) else { unreachable!("proposal form") };
            c::Read::Proposal { proposal: *proposal }
        }
        rows::TASK_DECIDE_AT => c::Read::Escalation { task },
        rows::GOAL_START_AT => c::Read::Task { task: number(call, 11).expect("milestone argument") },
        rows::ANSWER_AT if call.form != 0 => c::Read::PersonTask { task },
        rows::TAKE_AT | rows::HAND_BACK_AT => c::Read::PersonTask { task },
        rows::ANSWER_AT => c::Read::Question { task, message: number(call, 1).expect("question") },
        _ => c::Read::Task { task },
    }
}
#[derive(Debug)]
pub enum Failed {
    Refused(&'static [u8]),
    RefusedDetail(Box<[u8]>),
    Fixed(&'static [u8]),
    Detail(Box<[u8]>),
    MissingName(names::Missing),
}
pub type Prepared = Result<(Request, Option<c::Recipient>), Failed>;
fn project_amend(call: &Call, me: &c::Me) -> Prepared {
    let project = super::reads::project(call, me).ok_or(Failed::Fixed(b"unknown project"))?;
    let Some(Value::Word(visibility)) = value(call, 1) else { unreachable!("visibility argument") };
    let public = *visibility == 0;
    Ok((Request::Ask(c::Ask::SetVisibility { project, public }), None))
}
fn project_delete(call: &Call, me: &c::Me) -> Prepared {
    let project = super::reads::project(call, me).ok_or(Failed::Refused(b"unknown project"))?;
    Ok((Request::Ask(c::Ask::RemoveProject { project, grace: None }), None))
}
fn project_fund(call: &Call, me: &c::Me) -> Prepared {
    match super::reads::project(call, me) {
        Some(project) => {
            let period_spend = number(call, 1).expect("amount argument");
            let edit = match number(call, 2) {
                Some(role) => c::PolicyEdit::RoleSpend { role: u32::try_from(role).expect("role fits"), period_spend },
                None => c::PolicyEdit::ProjectSpend { period_spend },
            };
            Ok((Request::Ask(c::Ask::ChangePolicy { project, edit }), None))
        }
        None => Err(Failed::Fixed(b"unknown project")),
    }
}
/// Use `me` to resolve an explicit template before preparing an ask or reading a goal's milestone.
pub fn resolve_creation_template(call: &mut Call, me: &c::Me) -> Result<(), Failed> {
    if (call.tool == rows::CHAT_CREATE_AT || call.tool == rows::GOAL_START_AT)
        && let Some(Value::Text(name)) = value(call, 1)
    {
        let project = super::reads::project(call, me).ok_or(Failed::Fixed(b"unknown project"))?;
        let Some(number) = names::template(me, project, name) else {
            return Err(Failed::MissingName(names::Missing::new(names::Kind::Template, name)));
        };
        names::resolved(call, 1, number);
    }
    Ok(())
}
fn creation_names(call: &mut Call, me: &c::Me) -> Result<(), Failed> {
    resolve_creation_template(call, me)?;
    if (call.tool == rows::GOAL_START_AT || call.tool == rows::ROLE_START_AT)
        && let Some(Value::Text(name)) = value(call, 3)
    {
        let Some(number) = names::charter(me, name) else {
            return Err(Failed::MissingName(names::Missing::new(names::Kind::Charter, name)));
        };
        names::resolved(call, 3, number);
    }
    Ok(())
}
fn creation(runner: &Runner, call: &Call, me: &c::Me, limits: &Limits) -> Prepared {
    match call.tool {
        rows::GOAL_START_AT => goal::start(call, me, limits),
        rows::ROLE_START_AT => role::start(call, me, limits, runner.parts.expect("host vocabulary")),
        rows::MILESTONE_NEW_AT => milestone::new(call, me, limits),
        rows::NEED_ASK_AT => need::ask(call, me, limits),
        _ => chat(call, me, limits),
    }
}
fn chat(call: &Call, me: &c::Me, limits: &Limits) -> Prepared {
    let project = super::reads::project(call, me).ok_or(Failed::Fixed(b"unknown project"))?;
    let template = number(call, 1);
    let words = words(call, 2, limits)?;
    let shaped = match template {
        Some(template) => match u32::try_from(template) {
            Ok(template) => shapes::chat_from(me, project, template, words),
            Err(_) => return Err(chat_template_refusal(me, project, template)),
        },
        None => shapes::chat(me, project, words),
    };
    let mut ask = match shaped {
        Ok(ask) => ask,
        Err(why) => {
            if why == shapes::NotOffered::Template
                && let Some(template) = template
            {
                return Err(chat_template_refusal(me, project, template));
            }
            return Err(Failed::Fixed(b"chat not offered"));
        }
    };
    let c::Ask::Create { tasks, .. } = &mut ask else { unreachable!("chat creates") };
    let task = tasks.get_mut(0).expect("chat creates one task");
    task.llm = choice::selection(call, rows::CHAT_CHOICE, me, project, task.llm.as_ref())?;
    let mut creating = None;
    for membership in &me.projects {
        if membership.project == project {
            creating = membership.creating.as_ref();
        }
    }
    let creating = creating.ok_or(Failed::Fixed(b"chat not offered"))?;
    let draft = shapes::GoalDraft {
        words: task.spec.words.clone(),
        executor: task.executor,
        budget: task.authority.spend,
        deadline: task.authority.deadline,
        priority: task.tracked,
        llm: task.llm.clone(),
    };
    match shapes::fall(creating, &draft, task.deadline) {
        shapes::Fall::Within => Ok((Request::Ask(ask), None)),
        shapes::Fall::Proposable(to) => {
            let c::Ask::Create { tasks, .. } = ask else { unreachable!("chat creates") };
            Ok((
                Request::Ask(c::Ask::Propose {
                    project,
                    action: c::ProposeAction::Batch { tasks },
                    reason: empty(limits),
                }),
                Some(to),
            ))
        }
        shapes::Fall::Refused(_) | shapes::Fall::NotOffered(_) => Err(Failed::Fixed(b"chat exceeds offered bounds")),
    }
}
// client/ctl/tools-acts.md, 1: name the chat templates offered here.
fn chat_template_refusal(me: &c::Me, project: u32, template: u64) -> Failed {
    let number = Decimal::of(template);
    let prefix = b"template ";
    let middle = b" is no chat template of this project; its chat templates: ";
    let mut length = prefix
        .len()
        .checked_add(number.as_bytes().len())
        .expect("template number fits")
        .checked_add(middle.len())
        .expect("refusal prefix fits");
    let mut any = false;
    for membership in &me.projects {
        if membership.project == project {
            for template in &membership.templates {
                if template.flags.conversation {
                    let digits = Decimal::of(u64::from(template.number));
                    length = length
                        .checked_add(if any { 2 } else { 0 })
                        .expect("separator fits")
                        .checked_add(digits.as_bytes().len())
                        .expect("template number fits")
                        .checked_add(1)
                        .expect("space fits")
                        .checked_add(template.shown.bytes().len())
                        .expect("template name fits");
                    any = true;
                }
            }
        }
    }
    if !any {
        length = length.checked_add(b"none".len()).expect("empty list fits");
    }
    let mut out = Writer::new(length);
    out.put(prefix).expect("measured prefix");
    out.put(number.as_bytes()).expect("measured template number");
    out.put(middle).expect("measured refusal");
    let mut any = false;
    for membership in &me.projects {
        if membership.project == project {
            for template in &membership.templates {
                if template.flags.conversation {
                    if any {
                        out.put(b", ").expect("measured separator");
                    }
                    let digits = Decimal::of(u64::from(template.number));
                    out.put(digits.as_bytes()).expect("measured number");
                    out.put(b" ").expect("measured space");
                    out.put(template.shown.bytes()).expect("measured name");
                    any = true;
                }
            }
        }
    }
    if !any {
        out.put(b"none").expect("measured empty list");
    }
    Failed::Detail(out.finish())
}
pub fn words(call: &Call, index: usize, limits: &Limits) -> Result<c::Text, Failed> {
    let bytes = match value(call, index) {
        Some(Value::Text(bytes)) => bytes.as_ref(),
        None => b"",
        _ => return Err(Failed::Fixed(b"text not loaded")),
    };
    match c::Text::new(Box::from(bytes), limits.words) {
        Ok(text) => Ok(text),
        Err(_) => Err(Failed::Fixed(b"text limit")),
    }
}
fn empty(limits: &Limits) -> c::Text {
    c::Text::new(Box::default(), limits.words).expect("empty words fit")
}
/// Fill a legacy goal using the milestone document already read by the application.
pub fn goal_in_milestone(
    runner: &mut Runner,
    client: &Client,
    env: &Env<Limits>,
    mut called: Called,
    page: &Readout,
    out: &mut Queue<Out>,
) {
    let Some(me) = me(runner, client) else {
        let printed = render::failure(b"signed out", called.json, 1);
        finish(called, printed, out);
        return;
    };
    let ask = match creation_names(&mut called.call, me) {
        Err(why) => Err(why),
        Ok(()) => match page {
            Readout::Jig(c::ReadResult::Value(document)) => {
                goal::beneath(&called.call, document, me, &env.limits, env.wall)
            }
            Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => {
                Err(Failed::Fixed(b"milestone task unavailable"))
            }
        },
    };
    prepared(runner, client, env, called, ask, out);
}
pub(super) fn page(
    runner: &mut Runner,
    client: &Client,
    env: &Env<Limits>,
    handle: Handle,
    page: Readout,
    out: &mut Queue<Out>,
) {
    let prefix = u32::try_from(handle.number >> 32u32).expect("high half");
    let Some(mut reading) = runner.acts.remove(&prefix) else { return };
    if reading.called.call.tool == rows::GOAL_START_AT {
        goal_in_milestone(runner, client, env, reading.called, &page, out);
        return;
    }
    if reading.called.call.tool == rows::PROJECT_ROLE_AT {
        project_role_page(runner, client, env, reading.called, &page, out);
        return;
    }
    if let Some(Follow::Scope(document)) = reading.follow.as_ref() {
        let called = reading.called;
        let ask = match &page {
            Readout::Jig(c::ReadResult::Value(value)) => match render::read_task(value) {
                Some((task, _)) if subject::routes_through(&called.call, document, task.chip.task) => {
                    let Some(me) = me(runner, client) else { return };
                    build(
                        &called.call,
                        document,
                        me,
                        &env.limits,
                        Some(task.project),
                        runner.parts.expect("host vocabulary"),
                    )
                }
                Some(_) | None => Err(Failed::Fixed(b"task project unavailable")),
            },
            Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => {
                Err(Failed::Fixed(b"task project unavailable"))
            }
        };
        prepared(runner, client, env, called, ask, out);
        return;
    }
    if reading.follow.is_none()
        && let Readout::Jig(c::ReadResult::Value(document)) = &page
        && let Ok(subject::Scope::Task(task)) = subject::scope(&reading.called.call, document)
    {
        out.push(Out::Client { event: Event::Read { handle, read: Readable::Jig(c::Read::Task { task }) } });
        reading.follow = Some(Follow::Scope(document.clone()));
        runner.acts.insert(prefix, reading);
        return;
    }
    let called = reading.called;
    let Some(me) = me(runner, client) else {
        let printed = render::failure(b"signed out", called.json, 1);
        finish(called, printed, out);
        return;
    };
    let parts = runner.parts.expect("host vocabulary");
    if let Some(Follow::Close(task)) = reading.follow.take() {
        let ask = match parts.task_details_has_copy(&page) {
            Some(true) => copy_close(&called.call, &task, me, &env.limits),
            Some(false) => build(&called.call, &c::ReadValue::Task(task), me, &env.limits, None, parts),
            None => Err(Failed::Fixed(b"could not tell whether the chat holds a copy; nothing was sent")),
        };
        prepared(runner, client, env, called, ask, out);
        return;
    }
    if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(task))) = &page
        && (called.call.tool == rows::CANCEL_AT || called.call.tool == rows::CLOSE_AT)
        && task.chip.task == number(&called.call, 0).expect("task argument")
        && task.flags.conversation
        && !render::terminal_phase(task.chip.phase)
        && let Some(read) = parts.task_details_read(task.project, task.chip.task)
    {
        let Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(task))) = page else { unreachable!("live task") };
        out.push(Out::Client { event: Event::Read { handle, read } });
        runner.acts.insert(prefix, Reading { called, follow: Some(Follow::Close(task)) });
        return;
    }
    if called.call.tool == rows::AMEND_AT
        && let Readout::Jig(c::ReadResult::Value(document)) = &page
        && let Some((task, _)) = render::read_task(document)
        && task.chip.task == number(&called.call, 0).expect("task")
    {
        out.push(Out::DraftAmendment { called: Box::new(called), task: Box::new(task.clone()) });
        return;
    }
    let ask = match &page {
        Readout::Jig(c::ReadResult::Value(document)) => build(&called.call, document, me, &env.limits, None, parts),
        Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => {
            let printed = render::read(&page, client, runner.me(), called.json, &env.limits, parts);
            finish(called, printed, out);
            return;
        }
    };
    prepared(runner, client, env, called, ask, out);
}
fn project_role_page(
    runner: &mut Runner,
    client: &Client,
    env: &Env<Limits>,
    called: Called,
    page: &Readout,
    out: &mut Queue<Out>,
) {
    if let Some(ask) = project_role::request(&called.call, page) {
        prepared(runner, client, env, called, ask, out);
    } else {
        let printed =
            render::read(page, client, runner.me(), called.json, &env.limits, runner.parts.expect("host vocabulary"));
        finish(called, printed, out);
    }
}

fn settings_history(call: &Call, document: &c::ReadValue) -> bool {
    if call.tool == rows::DECIDE_AT
        && let c::ReadValue::Ended(history) = document
        && let Some(Value::Proposal(key)) = value(call, 0)
        && render::ended_proposal(history) == Some(*key)
        && let c::EndedValue::Proposal(proposal) = &history.value
        && match proposal.action {
            c::RetainedAction::Settings(_) => true,
            c::RetainedAction::Batch(_)
            | c::RetainedAction::Effect { .. }
            | c::RetainedAction::ProcedureEffect { .. }
            | c::RetainedAction::Amend { .. }
            | c::RetainedAction::Widen { .. }
            | c::RetainedAction::Release { .. } => false,
        }
    {
        return true;
    }
    false
}

fn settings_action(action: &c::ProposalAction) -> bool {
    match action {
        c::ProposalAction::Settings(_) => true,
        c::ProposalAction::Batch(_)
        | c::ProposalAction::Effect { .. }
        | c::ProposalAction::ProcedureEffect { .. }
        | c::ProposalAction::Amend { .. }
        | c::ProposalAction::Widen { .. }
        | c::ProposalAction::Release { .. } => false,
    }
}

fn build(
    call: &Call,
    document: &c::ReadValue,
    me: &c::Me,
    limits: &Limits,
    project: Option<u32>,
    vocabulary: &dyn render::Parts,
) -> Prepared {
    if call.tool == rows::AMEND_AT {
        return Err(Failed::Fixed(b"unexpected amendment document"));
    }
    if call.tool == rows::CLOSE_AT {
        return close_request(call, document, me, limits, vocabulary);
    }
    if settings_history(call, document) {
        return Ok((Request::Ask(c::Ask::Decide { project: 0, on: decide(call, 0, limits, true)? }), None));
    }
    let project = match subject::scope(call, document)? {
        subject::Scope::Project(project) => project,
        subject::Scope::Task(_) => project.ok_or(Failed::Fixed(b"project unavailable"))?,
    };
    if call.tool == rows::RELEASE_AT
        && value(call, 2).is_some()
        && let Some((task, _)) = render::read_task(document)
        && let Some(why) = vocabulary.release_again_refusal(task)
    {
        return Err(Failed::Refused(why));
    }
    if call.tool == rows::MILESTONE_WHOLE_AT {
        return Ok((
            Request::Act {
                ask: c::Ask::Conclude { project, task: number(call, 0).expect("task argument") },
                phase: subject::ended(document),
                read: None,
            },
            None,
        ));
    }
    if call.tool == rows::MEASURE_AT {
        return Ok((
            Request::Act {
                ask: c::Ask::Measure {
                    project,
                    task: number(call, 0).expect("task"),
                    revision: c::Revision { value: number(call, 1).expect("hold") },
                },
                phase: subject::ended(document),
                read: measure_recovery(document),
            },
            None,
        ));
    }
    let offers = subject::offers(document);
    let act = kind(call);
    let mut admission = None;
    if let Some(offers) = offers {
        for offer in offers {
            if offer.act == act {
                admission = Some(&offer.admission);
            }
        }
    }
    let to = match admission {
        Some(c::Admission::Proposed { to }) => Some(to.clone()),
        Some(c::Admission::Bounded { .. }) => return Err(Failed::Fixed(b"act has no bounded draft")),
        // A replay must reach the engine even when its subject no longer
        // offers this act. The engine alone refuses a fresh key.
        Some(c::Admission::Allowed | c::Admission::Refused(_)) | None => None,
    };
    let settings =
        if let c::ReadValue::Proposal(proposal) = document { settings_action(&proposal.action) } else { false };
    let task = number(call, 0).unwrap_or(0);
    let ask = match call.tool {
        rows::MESSAGE_AT => c::Ask::Message { project, task, words: words(call, 1, limits)? },
        rows::ROLE_TALK_AT if call.form == 0 => c::Ask::Talk { project, task, words: words(call, 1, limits)? },
        rows::ROLE_TALK_AT => c::Ask::Leave { project, task },
        rows::ANSWER_AT => c::Ask::Answer { project, on: answer(call, limits)? },
        rows::TAKE_AT => c::Ask::Take { project, task },
        rows::HAND_BACK_AT => c::Ask::HandBack { project, task },
        rows::DECIDE_AT | rows::TASK_DECIDE_AT => c::Ask::Decide { project, on: decide(call, task, limits, settings)? },
        rows::RELEASE_AT => c::Ask::Release {
            project,
            task,
            revision: c::Revision { value: number(call, 1).expect("hold") },
            again: if value(call, 2).is_some() { Some(true) } else { None },
        },
        rows::STOP_AT => c::Ask::Stop { project, task, reason: words(call, 1, limits)? },
        rows::CANCEL_AT => c::Ask::Cancel { project, task, reason: words(call, 2, limits)?, grace: cancel_grace(call) },
        _ => unreachable!("act tool"),
    };
    let phase = subject::ended(document);
    let read = if call.tool == rows::CANCEL_AT && phase.is_some() {
        ended_copy_chat(document, vocabulary)
    } else {
        match asked(call, document) {
            Some(asked) => Some(ActRead::Answer(asked)),
            None => None,
        }
    };
    Ok((Request::Act { ask, phase, read }, to))
}
/// The task read supplies recovery words, never admission (client/ctl/tools-acts.md, 1).
fn measure_recovery(document: &c::ReadValue) -> Option<ActRead> {
    use render::outcome::MeasureRecovery;
    let (task, _) = render::read_task(document)?;
    let hold = task.hold.as_deref()?;
    let recovery = if let Some(placed) = hold.placed() {
        MeasureRecovery::Lift { hold: placed.number, revision: placed.revision.value }
    } else if let c::HoldCategory::Placed { hold } = hold.reason {
        MeasureRecovery::ReadPlaced { hold }
    } else {
        MeasureRecovery::Release { revision: hold.revision().value, uncertain: hold.uncertain() }
    };
    Some(ActRead::Measure(recovery))
}

/// The read contract explains an engine refusal; it never prevents submission (client/ctl/areas.md).
fn asked(call: &Call, document: &c::ReadValue) -> Option<render::outcome::Asked> {
    use render::outcome::Asked;
    if call.tool != rows::ANSWER_AT {
        return None;
    }
    let c::ReadValue::PersonTask(task) = document else { return None };
    let (bound, choice, index) = match call.form {
        1 => match &task.contract {
            c::TaskContractDocument::Report { words } => {
                return Some(Asked::Words { bound: *words, revision: number(call, 1)? });
            }
            c::TaskContractDocument::Approval { .. } => {
                return Some(Asked::Approval { revision: number(call, 1)? });
            }
            c::TaskContractDocument::Verdict { choices, cut } => {
                let code = number(call, 2)?;
                let mut bound = None;
                for choice in choices {
                    if u64::from(choice.code) == code {
                        bound = Some((choice.words, Some(choice.code), 3));
                        break;
                    }
                }
                if let Some(bound) = bound {
                    bound
                } else {
                    if *cut || choices.is_empty() {
                        return None;
                    }
                    let mut codes = List::with_capacity(choices.len());
                    for choice in choices {
                        codes.push(choice.code).expect("read choices fit");
                    }
                    return Some(Asked::Choices { choice: u32::try_from(code).ok()?, codes });
                }
            }
            c::TaskContractDocument::Change { .. } | c::TaskContractDocument::Job { .. } => return None,
        },
        2 => {
            let c::TaskContractDocument::Report { words } = &task.contract else { return None };
            (*words, None, 2)
        }
        _ => return None,
    };
    let Some(Value::Text(text)) = value(call, index) else { return None };
    if text.len() > skein_lib::length::usize_of(bound) { Some(Asked::Bound { bound, choice }) } else { None }
}
fn answer(call: &Call, limits: &Limits) -> Result<c::AnswerOn, Failed> {
    let task = number(call, 0).expect("task");
    if call.form == 0 {
        return Ok(c::AnswerOn::Question {
            task,
            message: number(call, 1).expect("question"),
            words: words(call, 2, limits)?,
        });
    }
    let answer = match call.form {
        1 => c::PersonAnswer::Choice {
            option: u32::try_from(number(call, 2).expect("choice")).or(Err(Failed::Fixed(b"choice code limit")))?,
            reason: words(call, 3, limits)?,
        },
        2 => c::PersonAnswer::Words(words(call, 2, limits)?),
        3 => c::PersonAnswer::Approved {
            state: crate::jig::argv::approval_state(call).ok_or(Failed::Fixed(b"approval state not loaded"))?,
            words: if value(call, 3).is_some() { Some(words(call, 3, limits)?) } else { None },
        },
        4 => c::PersonAnswer::Cannot { reason: words(call, 2, limits)? },
        _ => unreachable!("answer form"),
    };
    Ok(c::AnswerOn::Person { task, revision: c::Revision { value: number(call, 1).expect("revision") }, answer })
}
fn decide(call: &Call, task: u64, limits: &Limits, settings: bool) -> Result<c::DecideOn, Failed> {
    Ok(if call.tool == rows::DECIDE_AT {
        let Some(Value::Proposal(proposal)) = value(call, 0) else { unreachable!("proposal form") };
        let decision = decision(call, limits)?;
        let running = match value(call, 3) {
            Some(Value::Word(0)) => Some(c::Running::Stays),
            Some(Value::Word(1)) => Some(c::Running::Moves),
            None if settings && decision == c::Decision::Accepted => Some(c::Running::Stays),
            Some(_) | None => None,
        };
        c::DecideOn::Proposal { proposal: *proposal, decision, running }
    } else {
        c::DecideOn::Escalation {
            task,
            revision: c::Revision { value: number(call, 1).expect("hold") },
            decision: decision(call, limits)?,
        }
    })
}

fn chip_project(chip: &c::Chip) -> u32 {
    chip.details.details.project
}
fn kind(call: &Call) -> c::ActKind {
    match call.tool {
        rows::MESSAGE_AT => c::ActKind::Message,
        rows::ROLE_TALK_AT if call.form == 0 => c::ActKind::Talk,
        rows::ROLE_TALK_AT => c::ActKind::Leave,
        rows::CLOSE_AT | rows::CANCEL_AT => c::ActKind::Cancel,
        rows::ANSWER_AT => c::ActKind::Answer,
        rows::TAKE_AT => c::ActKind::Take,
        rows::HAND_BACK_AT => c::ActKind::HandBack,
        rows::DECIDE_AT | rows::TASK_DECIDE_AT => match value(call, if call.tool == rows::DECIDE_AT { 1 } else { 2 }) {
            Some(Value::Word(0)) => {
                if call.tool == rows::DECIDE_AT {
                    c::ActKind::Accept
                } else {
                    c::ActKind::Release
                }
            }
            Some(Value::Word(1)) => {
                if call.tool == rows::DECIDE_AT {
                    c::ActKind::Reject
                } else {
                    c::ActKind::LeaveHeld
                }
            }
            _ => c::ActKind::PassUp,
        },
        rows::RELEASE_AT => c::ActKind::Release,
        rows::STOP_AT => c::ActKind::Stop,
        _ => unreachable!("act tool"),
    }
}
fn decision(call: &Call, limits: &Limits) -> Result<c::Decision, Failed> {
    let index = if call.tool == rows::DECIDE_AT { 1 } else { 2 };
    let reason = words(call, if call.tool == rows::DECIDE_AT { 2 } else { 3 }, limits)?;
    Ok(match value(call, index) {
        Some(Value::Word(0)) => {
            if call.tool == rows::DECIDE_AT {
                c::Decision::Accepted
            } else {
                c::Decision::Released { again: None }
            }
        }
        Some(Value::Word(1)) => {
            if call.tool == rows::DECIDE_AT {
                c::Decision::Rejected { reason }
            } else {
                c::Decision::LeftHeld { reason }
            }
        }
        _ => c::Decision::PassedUp,
    })
}
#[derive(Debug)]
pub enum Request {
    MoveOut { holder: c::AskAccountHolder, account: u32 },
    Written { holder: c::AskAccountHolder, account: u32, number: u32 },
    MoveIn,
    Ask(c::Ask),
    Amend { ask: c::Ask, alternate: Option<c::Ask> },
    Act { ask: c::Ask, phase: Option<c::Phase>, read: Option<ActRead> },
    Account { ask: c::Ask, context: render::outcome::Account },
    AddKey { holder: c::AskAccountHolder, provider: u32, join: Option<u32> },
    ReplaceKey { holder: c::AskAccountHolder, source: u32 },
    DeclareProgram { holder: c::AskAccountHolder, provider: u32, join: Option<u32>, name: Box<[u8]> },
    CheckProgram { holder: c::AskAccountHolder, source: u32 },
}
pub fn prepared(
    runner: &mut Runner,
    client: &Client,
    _env: &Env<Limits>,
    called: Called,
    request: Prepared,
    out: &mut Queue<Out>,
) {
    let (request, to) = match request {
        Ok(request) => request,
        Err(why) => {
            let printed = print_failure(why, called.json, runner.parts.expect("host vocabulary"));
            finish(called, printed, out);
            return;
        }
    };
    send(runner, client, called, request, to, out);
}
/// Render an act preparation refusal using the application's vocabulary.
#[must_use]
pub fn print_failure(why: Failed, json: bool, parts: &dyn render::Parts) -> crate::jig::Printed {
    match why {
        Failed::Refused(why) => render::failure(why, json, 2),
        Failed::RefusedDetail(why) => render::failure(&why, json, 2),
        Failed::Fixed(why) => render::failure(why, json, 1),
        Failed::Detail(why) => render::failure(&why, json, 1),
        Failed::MissingName(why) => render::failure(&why.words(parts), json, 1),
    }
}
struct Context {
    request: Request,
    account: Option<render::outcome::Account>,
    ended_task: Option<c::Phase>,
    read: Option<ActRead>,
}
fn context(request: Request) -> Context {
    match request {
        Request::Act { ask, phase, read } => {
            Context { request: Request::Ask(ask), account: None, ended_task: phase, read }
        }
        Request::Account { ask, context } => {
            Context { request: Request::Ask(ask), account: Some(context), ended_task: None, read: None }
        }
        request @ (Request::MoveOut { .. }
        | Request::Written { .. }
        | Request::MoveIn
        | Request::Ask(_)
        | Request::Amend { .. }
        | Request::AddKey { .. }
        | Request::ReplaceKey { .. }
        | Request::DeclareProgram { .. }
        | Request::CheckProgram { .. }) => Context { request, account: None, ended_task: None, read: None },
    }
}
fn amendment_request(request: Request) -> (Request, Option<c::Ask>, bool) {
    match request {
        Request::Amend { ask, alternate } => {
            let retry = alternate.is_none();
            (Request::Ask(ask), alternate, retry)
        }
        request @ (Request::MoveOut { .. }
        | Request::Written { .. }
        | Request::MoveIn
        | Request::Ask(_)
        | Request::Act { .. }
        | Request::Account { .. }
        | Request::AddKey { .. }
        | Request::ReplaceKey { .. }
        | Request::DeclareProgram { .. }
        | Request::CheckProgram { .. }) => (request, None, false),
    }
}

#[expect(clippy::too_many_lines, reason = "send keeps request dispatch and its rendering context together")]
fn send(
    runner: &mut Runner,
    client: &Client,
    mut called: Called,
    request: Request,
    to: Option<c::Recipient>,
    out: &mut Queue<Out>,
) {
    let (request, alternate, retry) = amendment_request(request);
    let mut key = crate::jig::key::local(runner.asker, called.call_number);
    if retry {
        key.number = (u64::from(called.call_number) << 32u32) | 2;
    }
    if client.pending(key).is_some() {
        let printed = render::failure(b"tools' bug; client key collision; report it as a finding", called.json, 1);
        finish(called, printed, out);
        return;
    }
    draw_name(runner, &mut called);
    let name = match &called.call.key {
        Some(name) => Some(crate::jig::key::named(runner.salt, name)),
        None => None,
    };
    let Context { request, account, ended_task, read } = context(request);
    let mut holder = None;
    let mut exported = None;
    let event = match request {
        Request::MoveOut { holder: h, account } => {
            holder = Some(h);
            jig_client::accounts::move_out(key, name.expect("move name"), h, account)
        }
        Request::Written { holder, account, number } => {
            exported = Some((account, number));
            jig_client::accounts::written(key, name.expect("written name"), holder, number)
        }
        Request::MoveIn => jig_client::accounts::move_in(
            key,
            name.expect("import name"),
            c::AskAccountHolder::Own,
            called.value.take().expect("record supplied"),
        ),
        Request::Account { .. } | Request::Act { .. } | Request::Amend { .. } => {
            unreachable!("request context extracted")
        }
        Request::DeclareProgram { holder, provider, join, name: program } => {
            jig_client::accounts::declare_program(key, name.expect("declaration name"), holder, provider, join, program)
        }
        Request::CheckProgram { holder, source } => {
            jig_client::accounts::check_program(key, name.expect("check name"), holder, source)
        }
        Request::Ask(ask) => Event::Send { key, name, request: jig_client::Ask::Jig(Box::new(ask)) },
        Request::AddKey { holder, provider, join } => jig_client::accounts::add_key(
            key,
            name.expect("key request name"),
            holder,
            provider,
            join,
            called.value.take().expect("admitted value"),
        ),
        Request::ReplaceKey { holder, source } => jig_client::accounts::replace_key(
            key,
            name.expect("key request name"),
            holder,
            source,
            called.value.take().expect("admitted value"),
        ),
    };
    let (Event::Send { request, .. } | Event::Carry { request, .. }) = &event else { unreachable!("act event") };
    let mut operation = Operation::for_call(request, render::outcome::act_tool(called.call.tool));
    operation.model_flags(&called.call);
    operation.worker_name(&called.call);
    operation.to = to;
    operation.exported = exported;
    if called.call.tool == rows::EXPORT_AT {
        let Some(Value::File(file)) = value(&called.call, 1) else { unreachable!("export file") };
        operation.file = Some(file.clone());
    }
    operation.account = account;
    operation.ended_task = ended_task;
    operation.read = read;
    if called.call.tool != rows::EXPORT_AT
        && called.call.tool != rows::CHANGE_SETTINGS_AT
        && called.call.tool != rows::PROPOSE_SETTINGS_AT
        && !(rows::WORKER_ADD_AT..=rows::WORKER_REMOVE_AT).contains(&called.call.tool)
        && !super::worker::asking(called.call.tool)
    {
        operation.retry = Some(render::outcome::retry(&called.call, called.json));
    }
    if called.call.tool == rows::ADD_KEY_AT
        || called.call.tool == rows::REPLACE_KEY_AT
        || called.call.tool == rows::IMPORT_AT
    {
        operation.value_name.clone_from(&called.call.key);
    }
    if let Some(me) = me(runner, client) {
        operation.party = Some(me.party.number);
        operation.removed_project_name = removal_name(&called.call, me);
    }
    operation.word = operation_word(called.call.tool, operation.word);
    if (rows::CONNECT_AT..=rows::RETRY_AT).contains(&called.call.tool)
        || called.call.tool == rows::DECLARE_AT
        || called.call.tool == rows::VERIFY_AT
        || called.call.tool == rows::EXPORT_AT
        || called.call.tool == rows::IMPORT_AT
    {
        // Printed operation words stay unchanged until the calls-rendering task.
        operation.word = render::outcome::account_word(called.call.tool);
    }
    runner.sent.insert(key, Sent { called, operation, holder, dispatched: false, alternate });
    out.push(Out::Client { event });
}
fn removal_name(call: &Call, me: &c::Me) -> Option<c::DocumentText> {
    if call.tool != rows::PROJECT_DELETE_AT {
        return None;
    }
    let project = super::reads::project(call, me).expect("removal project resolved");
    for membership in &me.projects {
        if membership.project == project {
            return Some(membership.name.clone());
        }
    }
    None
}
pub(super) fn answered(
    runner: &mut Runner,
    client: &Client,
    env: &Env<Limits>,
    key: Key,
    outcome: &jig_client::Outcome,
    out: &mut Queue<Out>,
) {
    if let Some(mut sent) = runner.sent.remove(&key) {
        if amendment_conflict(outcome)
            && let Some(alternate) = sent.alternate.take()
        {
            send(runner, client, sent.called, Request::Amend { ask: alternate, alternate: None }, None, out);
            return;
        }
        if let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
            c::DocumentOutcome::Proposed { to, .. },
        )))) = outcome
        {
            let Some(project) = sent.operation.proposal_project else {
                let printed = render::failure(
                    b"tools' bug; proposal answer lacks request scope; report it as a finding",
                    sent.called.json,
                    1,
                );
                finish(sent.called, printed, out);
                return;
            };
            sent.operation.to = Some(c::Recipient::Role { project, role: *to });
        }
        if sent.called.call.tool == rows::ROLE_TALK_AT
            && sent.called.call.form == 0
            && let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
                c::DocumentOutcome::Said { message, .. },
            )))) = outcome
        {
            crate::jig::wait::talk(runner, client, env, sent.called, *message, out);
            return;
        }
        if sent.called.call.tool == rows::EXPORT_AT {
            super::moves::answered(runner, client, env, sent, outcome, out);
            return;
        }
        if sent.called.call.tool == rows::PROJECT_FUND_AT
            && let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
                c::DocumentOutcome::PolicyChanged { project },
            )))) = outcome
        {
            // Read the committed project once, resolving names to the answered identity.
            *sent.called.call.values.get_mut(0).expect("project argument") =
                Some(Values::One(Value::Project(crate::jig::call::Project::Number(*project))));
            super::reads::start(runner, client, env, sent.called, out);
            return;
        }
        if sent.called.call.tool == rows::PROJECT_AMEND_AT
            && let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
                c::DocumentOutcome::VisibilitySet { project, public },
            )))) = outcome
        {
            visibility_complete(
                runner,
                client,
                Visibility { called: sent.called, project: *project, public: *public },
                out,
            );
            return;
        }
        let mut printed = render::outcome::print(
            &sent.operation,
            outcome,
            sent.called.json,
            me(runner, client),
            &env.limits,
            runner.parts.expect("host vocabulary").diagnostic_prefix(),
        );
        if sent.called.call.tool == rows::GOAL_START_AT && printed.status == 0 {
            let text = words(&sent.called.call, 2, &env.limits).expect("sent goal has loaded TEXT");
            render::goal_title::warn(text.bytes(), sent.called.json, &mut printed.stderr);
        }
        if let Some(party) = service_party(sent.called.call.tool, outcome) {
            printed.file = super::FileEnd::Service { party };
        }
        if sent.called.call.tool == rows::IMPORT_AT
            && let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
                c::DocumentOutcome::AccountMovedIn { .. },
            )))) = outcome
        {
            printed.file = super::FileEnd::Remove;
        }
        finish(sent.called, printed, out);
    } else if let Some(operation) = runner.kept.remove(&key) {
        let line = render::outcome::kept(
            &operation,
            outcome,
            runner.kept_json,
            me(runner, client),
            &env.limits,
            runner.parts.expect("host vocabulary").diagnostic_prefix(),
        );
        out.push(Out::Kept { line });
    }
}

fn service_party(tool: u8, outcome: &jig_client::Outcome) -> Option<u64> {
    let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(outcome))) = outcome else {
        return None;
    };
    if tool == rows::PARTY_MAKE_AT
        && let c::Outcome::Made { what: c::Made::Service { party } }
        | c::Outcome::Document(c::DocumentOutcome::ServiceMade { person: party }) = outcome
    {
        return Some(*party);
    }
    if tool == rows::PARTY_REISSUE_AT
        && let c::Outcome::Made { what: c::Made::Reissued { party } } = outcome
    {
        return Some(*party);
    }
    None
}

fn amendment_conflict(outcome: &jig_client::Outcome) -> bool {
    if let jig_client::Outcome::Held = outcome {
        return true;
    }
    if let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
        refusal: c::Refusal::KeyConflict,
        ..
    })) = outcome
    {
        return true;
    }
    false
}

fn close_request(
    call: &Call,
    document: &c::ReadValue,
    me: &c::Me,
    limits: &Limits,
    parts: &dyn render::Parts,
) -> Prepared {
    let (task, _) = render::read_task(document).ok_or(Failed::Fixed(b"unexpected close document"))?;
    if task.chip.task != number(call, 0).expect("chat argument") {
        return Err(Failed::Fixed(b"unexpected close task"));
    }
    // Only immutable routing scope enters the ask. Terminal history is kept
    // as answer context: an archived task can be Unknown to a fresh act.
    let phase = subject::ended(document);
    let read = if phase.is_some() { ended_copy_chat(document, parts) } else { None };
    Ok((Request::Act { ask: close(call, me, task.project, limits)?, phase, read }, None))
}

fn ended_copy_chat(document: &c::ReadValue, parts: &dyn render::Parts) -> Option<ActRead> {
    let (task, _) = render::read_task(document)?;
    parts.recorded_copy_chat(task).then_some(ActRead::EndedCopyChat)
}

fn cancel_grace(call: &Call) -> Option<skein_lib::Duration> {
    if let Some(Value::Duration(duration)) = value(call, 1) { Some(*duration) } else { None }
}

// jig/docs/design/domain/people/acts.md, 3: move the person-funded work,
// then cancel the chat in the same decision.
fn copy_close(call: &Call, task: &c::Task, me: &c::Me, limits: &Limits) -> Prepared {
    let mut delegates = List::with_capacity(task.delegates.len());
    let mut moves = List::with_capacity(task.delegates.len());
    for delegate in &task.delegates {
        let task = delegate.chip.task;
        delegates.push(shapes::Delegate { task, fate: shapes::Fate::Move }).expect("one per delegate");
        moves.push(task).expect("one per delegate");
    }
    let mut ask = close_chat(call, me, task.project, delegates.as_slice(), limits)?;
    if call.tool == rows::CANCEL_AT
        && let Some(duration) = cancel_grace(call)
        && let c::Ask::Compound { operations, .. } = &mut ask
    {
        let last = operations.len().checked_sub(1).expect("close cancels last");
        let Some(c::Operation::Cancel { grace, .. }) = operations.get_mut(last) else {
            unreachable!("close cancels last")
        };
        *grace = Some(duration);
    }
    Ok((Request::Act { ask, phase: None, read: Some(ActRead::CopyClose(moves)) }, None))
}

fn close(call: &Call, me: &c::Me, project: u32, limits: &Limits) -> Result<c::Ask, Failed> {
    let moves = match call.values.get(1) {
        Some(Some(Values::Many(moves))) => Some(moves),
        _ => None,
    };
    let count = match moves {
        Some(moves) => u32::try_from(moves.len()).expect("bounded moves"),
        None => 0,
    };
    let mut delegates = List::with_capacity(count);
    if let Some(moves) = moves {
        for moved in moves {
            let Value::Number(task) = moved else { unreachable!("move argument") };
            delegates.push(shapes::Delegate { task: *task, fate: shapes::Fate::Move }).expect("one per move");
        }
    }
    // Cancelling the chat cancels its remaining tree in the engine. Only
    // explicit moves precede it, so changing delegates cannot change the ask.
    close_chat(call, me, project, delegates.as_slice(), limits)
}

fn close_chat(
    call: &Call,
    me: &c::Me,
    project: u32,
    delegates: &[shapes::Delegate],
    limits: &Limits,
) -> Result<c::Ask, Failed> {
    match shapes::close_chat(me, project, number(call, 0).expect("chat argument"), delegates, words(call, 2, limits)?) {
        Ok(ask) => Ok(ask),
        Err(_) => Err(Failed::Fixed(b"close not offered")),
    }
}

fn draw_name(runner: &mut Runner, called: &mut Called) {
    // Tool 33 draws a key because check_program requires one even when verify omits --key.
    if (called.value.is_some() || called.call.tool == rows::VERIFY_AT || called.call.tool == rows::EXPORT_AT)
        && called.call.key.is_none()
    {
        let mut bytes = [0; 32];
        for chunk in bytes.chunks_mut(16) {
            let hex = crate::jig::digest::Digest::from_bytes(runner.names.next_u64().to_le_bytes()).hex();
            for (slot, byte) in chunk.iter_mut().zip(hex) {
                *slot = byte;
            }
        }
        called.call.key = Some(crate::jig::key::Name::new(&bytes).expect("drawn hexadecimal name"));
    }
}

fn operation_word(tool: u8, word: &'static [u8]) -> &'static [u8] {
    match tool {
        rows::GOAL_START_AT => b"goal",
        rows::MILESTONE_NEW_AT => b"milestone",
        rows::MILESTONE_WHOLE_AT => b"whole",
        rows::ROLE_START_AT => b"role",
        rows::CLOSE_AT => b"close",
        rows::CANCEL_AT => b"cancel",
        _ => word,
    }
}

fn visibility_complete(runner: &mut Runner, client: &Client, waiting: Visibility, out: &mut Queue<Out>) {
    if let Some(me) = me(runner, client) {
        for project in &me.projects {
            if project.project == waiting.project && project.public.is_some() == waiting.public {
                let printed = render::visibility::print(waiting.project, project.public, waiting.called.json);
                finish(waiting.called, printed, out);
                return;
            }
        }
    }
    runner.visibility.insert(waiting.called.call_number, waiting);
}
pub(super) fn visibility_changed(runner: &mut Runner, client: &Client, out: &mut Queue<Out>) {
    // Visit each waiting call once, including those still awaiting agreement.
    let waiting = runner.visibility.split_off(&0);
    for (_, waiting) in waiting {
        visibility_complete(runner, client, waiting, out);
    }
}
