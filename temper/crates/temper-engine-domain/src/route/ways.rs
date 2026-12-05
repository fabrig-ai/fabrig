//! Route ways reads and mark their documents when the inputs change
//! (temper/docs/design/domain/forge/change/branch-path.md, 1; temper/docs/design/domain/forge/change/written.md, 7).
use super::{Decision, Domain, Env, Limits, page_reads};
use crate::ways;
use alloc::boxed::Box;
use jig_domain_contract::{
    Up,
    ops::{Party, RunContext},
    requests,
};
use jig_domain_core::reads::ProjectFacts;
use jig_domain_core_vocabulary::{people::Kind, tasks};
use skein_lib::{List, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_translate::project_ways;

pub(crate) mod batch;
pub(crate) mod copy_ways;
pub(crate) mod view;

pub(crate) fn inputs(
    domain: &Domain,
    project: u32,
    facts: &ProjectFacts,
    kind: Kind,
    items: &[ways::Item],
    repository: Option<&forge::Repository>,
    branch: Option<&[u8]>,
) -> ways::Inputs {
    project_ways::inputs(facts, &domain.forge, project, kind, items, repository, branch)
}

pub(crate) fn document(domain: &Domain, project: u32, facts: &ProjectFacts, kind: Kind) -> ways::WaysDocument {
    let mut document = project_ways::document(facts, &domain.forge, project, kind);
    document.writing = writing(domain, project);
    document
}

fn writing(domain: &Domain, project: u32) -> Option<ways::WaysWriting> {
    // The forge already keeps the core's live procedure snapshots in task number order.
    let mut newest = None;
    let contexts = domain.forge.procedure_contexts();
    for context in &contexts {
        if context.project == project
            && let Some(title) = written_title(domain.config.forge_connector, context)
        {
            newest = Some((context.task, title));
        }
    }
    let (task, title) = newest?;
    Some(ways::WaysWriting { task, title: forge::text::fit(title, 256, "…".as_bytes()) })
}

fn written_title(connector: u16, context: &RunContext) -> Option<&[u8]> {
    let change = tasks::Executor::Procedure { connector, code: temper_engine_domain_translate::CHANGE_CODE };
    if context.executor != change {
        return None;
    }
    let mut written = false;
    let mut title = forge::DEFAULT_CHANGE_TITLE;
    for parameter in &context.spec.parameters {
        match parameter {
            tasks::Parameter::Bytes { name: forge::routing::WRITTEN_FILES, .. } => written = true,
            tasks::Parameter::Bytes { name: 10, value } if !value.is_empty() => title = value,
            tasks::Parameter::Bytes { .. } | tasks::Parameter::Resource { .. } | tasks::Parameter::Number { .. } => {}
        }
    }
    if written { Some(title) } else { None }
}

/// The core's Made and Ended notices bring the spec, including the write marker.
pub(super) fn written_changed(domain: &mut Domain, context: &RunContext) {
    if written_title(domain.config.forge_connector, context).is_some() {
        mark(domain, context.project);
    }
}

pub(super) fn read_document(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    party: u64,
) -> Option<ways::WaysDocument> {
    let frame = page_reads::frame_for(domain, env, decision, party)?;
    let facts = page_reads::project(domain, env, decision, party, project)?;
    Some(document(domain, project, &facts, frame.kind))
}

const NO_COPY: &[u8] = b"read_ways: this task holds no copy";
const NO_READER: &[u8] = b"read_ways: no person this run serves can read the project's ways";

pub(super) fn read_call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: skein_lib::ReplyTo,
    caller: &requests::Caller,
    read: crate::WaysRead,
    from: u32,
) {
    use crate::{WaysAnswer, WaysRead};
    let answer = match read {
        WaysRead::Ways => {
            let project = caller.delegation.project;
            let document = if let Some(person) = reader(caller) {
                read_document(domain, env, decision, project, person)
            } else {
                None
            };
            match document {
                Some(document) => WaysAnswer::Ways(Box::new(document)),
                None => WaysAnswer::Refused(NO_READER.into()),
            }
        }
        WaysRead::Copy => return copy_ways::read_run(domain, env, decision, to, caller, from),
        WaysRead::Take { name } => {
            let ask = copy_ways::Ask {
                project: caller.delegation.project,
                task: caller.context.task,
                asker: copy_ways::Asker::Take { name, from },
            };
            return copy_ways::read_visible(domain, env, decision, to, ask, true);
        }
    };
    deliver(domain, env, decision, to, from, answer);
}

fn deliver(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: skein_lib::ReplyTo,
    from: u32,
    answer: crate::WaysAnswer,
) {
    use super::{Delivery, emit};
    use crate::HostDelivery;
    use skein_lib::ReplyTo;
    let right = to.into_token();
    let limits = &env.limits;
    // An in-flight tree read can outlast the host call waiting for it.
    let Some(flight) = domain.host_calls.render_mut(&right) else { return };
    flight.render = super::host_route::FlightRender::RunRead;
    // The core counts the tool name beside the rendered answer.
    let name_bytes = u32::try_from(b"read_ways".len()).expect("fixed tool name fits u32");
    let room = temper_engine_domain_limits::task_read_room(limits, flight.reply_bound)
        .min(limits.call_answer_bytes.saturating_sub(name_bytes));
    let delivery = HostDelivery::Ways { to: ReplyTo::new(right), from, room, answer };
    emit(decision, limits, Delivery::Host(Box::new(delivery)));
}

fn reader(caller: &requests::Caller) -> Option<u64> {
    if let Some(person) = person(caller.delegation.requester) {
        return Some(person);
    }
    for ancestor in &caller.context.lineage {
        if let Some(person) = person(ancestor.requester) {
            return Some(person);
        }
    }
    None
}

fn person(party: Party) -> Option<u64> {
    match party {
        Party::Person(person) => Some(person),
        Party::Task(_) | Party::Deployment { .. } => None,
    }
}

pub(crate) fn mark(domain: &mut Domain, project: u32) {
    let mut subjects = List::with_capacity(1);
    subjects.push(Token::new(ways::subject(project))).expect("one project's ways");
    crate::route::forge_up(domain, Up::Requests(requests::Up::Marked { subjects }));
}

/// The root sees the saved revision and role set in their committing decision.
pub(crate) fn saved(domain: &mut Domain, record: &jig_domain_core::Record) {
    use jig_domain_core::{CoreRecord, Record};
    match record {
        Record::Core(CoreRecord::Settings(jig_domain_core::settings::Record::Revision { history: false, .. })) => {
            mark_all(domain);
        }
        Record::People(
            jig_domain_core_vocabulary::people::Stored::Roles { project, .. }
            | jig_domain_core_vocabulary::people::Stored::Policy { project, .. },
        ) => mark(domain, *project),
        Record::Core(_) | Record::People(_) | Record::Tasks(_) | Record::Notes(_) | Record::Accounts(_) => {}
    }
}

pub(crate) fn mark_all(domain: &mut Domain) {
    let mut subjects = List::with_capacity(domain.ways_drawn.len());
    for &project in &domain.ways_drawn {
        subjects.push(Token::new(ways::subject(project))).expect("one subject per watched project");
    }
    if !subjects.is_empty() {
        crate::route::forge_up(domain, Up::Requests(requests::Up::Marked { subjects }));
    }
}

pub(super) fn project_released(domain: &mut Domain, project: u32) {
    let _kept = domain.ways_drawn.remove(&project);
}

pub(crate) fn erased(domain: &mut Domain, key: &forge::Key) {
    match key {
        forge::Key::Repository(_) => mark_all(domain),
        forge::Key::Call(_)
        | forge::Key::ProposedEffect(_)
        | forge::Key::Hold(_)
        | forge::Key::LimitHold(_)
        | forge::Key::Copy(_)
        | forge::Key::Names(_)
        | forge::Key::Subscription { .. }
        | forge::Key::BranchHead(_)
        | forge::Key::Writes(_)
        | forge::Key::PullState(_)
        | forge::Key::Ci { .. }
        | forge::Key::Landed(_)
        | forge::Key::Entry(_)
        | forge::Key::Client(_)
        | forge::Key::Closer(_)
        | forge::Key::Change(_)
        | forge::Key::Issue(_)
        | forge::Key::Release(_)
        | forge::Key::Application(_)
        | forge::Key::Writer(_)
        | forge::Key::Binding(_)
        | forge::Key::Setting(_)
        | forge::Key::Flight { .. }
        | forge::Key::Landing(_)
        | forge::Key::Receipt(_)
        | forge::Key::Forge(_)
        | forge::Key::PersonLink { .. }
        | forge::Key::ForgeNumber
        | forge::Key::Playground
        | forge::Key::Tier { .. }
        | forge::Key::Verification { .. }
        | forge::Key::Milestone(_)
        | forge::Key::LandingLog { .. }
        | forge::Key::Dismissed { .. }
        | forge::Key::Making(_)
        | forge::Key::PersonBrief { .. }
        | forge::Key::ProjectFacts { .. }
        | forge::Key::DotTemperRevision { .. }
        | forge::Key::RepositoryRevision { .. }
        | forge::Key::KeptDocuments { .. }
        | forge::Key::Documents { .. }
        | forge::Key::PendingDocumentsChange { .. }
        | forge::Key::PendingOfferDocuments { .. }
        | forge::Key::Looked { .. }
        | forge::Key::Device { .. }
        | forge::Key::LandedDraft { .. }
        | forge::Key::Dial { .. }
        | forge::Key::Finding { .. }
        | forge::Key::Escalation { .. }
        | forge::Key::Follow { .. }
        | forge::Key::Red { .. }
        | forge::Key::RedPass { .. }
        | forge::Key::RedNumber
        | forge::Key::ChangeCold(_)
        | forge::Key::ChangeHot(_)
        | forge::Key::HistoryProject { .. }
        | forge::Key::HistoryEvent { .. }
        | forge::Key::HistoryChange { .. }
        | forge::Key::HistoryLanding { .. }
        | forge::Key::HistoryLast { .. }
        | forge::Key::Decided { .. } => {}
    }
}

#[cfg(test)]
pub(crate) mod tests;
