//! Authenticated unkeyed reads (`client/domain/contract/reads.md`, section 1).
//! Live documents are copied at admission; past rows load in bounded owner
//! ranges. The core keeps only each load's reply, sign-in and query. A terminal
//! consumes it, checks current visibility and moves the answer to the journal.
//! Neither reading nor loading advances a party's read position.
//!
//! | State | Event | Next | Emits |
//! | --- | --- | --- | --- |
//! | absent | visible live read | absent | held document or live page |
//! | absent | stored read, room | loading | held owner-range load |
//! | absent | read room owed, queue room | waiting | nothing |
//! | absent | read room owed, queue full | absent | held busy |
//! | waiting | advance with room | absent or loading | same admission as a new read |
//! | loading | bounded visible page | retired | held answer |
//! | loading timeline | page names a task not in memory | loading titles | held summary load |
//! | loading titles | summary terminal | loading titles or retired | next summary load or held page |
//! | loading | signed out or invisible | retired | held unknown |
//! | loading | missing transport range | retired | held gone |
//! | retired | late duplicate terminal | retired | nothing |

use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use jig_domain_contract as contract;
pub use jig_domain_core_vocabulary::reads::*;

pub(crate) mod activity;
mod admission;
mod answers;
mod app_facts;
pub(crate) mod application;
pub(crate) mod application_watch;
pub mod ended;
pub mod forget;
pub(crate) mod indexes;
mod models;
mod output;
pub(crate) mod parts;
pub(crate) mod party;
pub(crate) mod person;
pub mod rows;
pub mod run_task;
pub mod settings;
pub mod task_text;
mod timeline;
mod turn;
pub(crate) mod withheld;
pub use task_text::task_text_from_row;
pub mod vocabulary;
mod waits;
pub(crate) mod watches;

use crate::engine::store as engine_store;
use admission::Admission;
pub(crate) use admission::{WaitingRead, resume_waiting, stop_waiting};
pub(crate) use watches::start_watch;
use watches::watch_loaded;

use crate::{
    CallKey, Core, Limits, Output, ToolKind,
    documents::{self, DocumentClock, Missing, Subject, Window},
    routing::{
        NoteRoute, Work,
        run::calls::{admit_named_call, call_decision},
    },
};
use alloc::boxed::Box;
use skein_lib::{Env, List, Map, Queue, ReplyTo, Token};

#[derive(Hash, Debug)]
pub(crate) struct Pending {
    destination: Destination,
    sign_in: u64,
    party: u64,
    range: Range,
    tasks: Option<Box<TaskPage>>,
    parts: Option<parts::Making>,
    timeline: Option<Box<timeline::Pending>>,
}

#[derive(Hash, Debug)]
pub(crate) enum ReadTo {
    Party(ReplyTo),
    Application(ReplyTo),
}

impl ReadTo {
    fn refusal(&self, core: &Core, env: &Env<Limits>, sign_in: u64, party: u64) -> Option<Why> {
        match self {
            Self::Party(_) if core.people.person(sign_in, env.now, env.wall) != Some(party) => Some(Why::SignedOut),
            Self::Application(_) if !known_party(core, party) => Some(Why::Unknown),
            Self::Party(_) | Self::Application(_) => None,
        }
    }
}

fn known_party(core: &Core, party: u64) -> bool {
    core.people.ready() && core.people.identity(party).is_some()
}

#[derive(Hash, Debug)]
enum Destination {
    Read(ReadTo),
    Output { reply: ReadTo, read: engine_store::OutputRead, project: Option<u32> },
    Person { to: ReplyTo, key: CallKey, project: u32, owner_read: Option<Box<Read>> },
    RevisionMetadata { reply: ReadTo, project: u32 },
    ProjectProposal { reply: ReadTo, project: u32 },
    Watch(Token),
    Erase,
    Restore,
    Settings { to: ReplyTo, key: CallKey },
    Proposal { to: ReplyTo, key: CallKey },
    RunTask { to: ReplyTo, key: CallKey, read: run_task::Read },
    Done,
}

impl Destination {
    fn application_read(&self) -> bool {
        match self {
            Self::Read(ReadTo::Application(_)) | Self::Output { reply: ReadTo::Application(_), .. } => true,
            Self::Read(ReadTo::Party(_))
            | Self::Output { reply: ReadTo::Party(_), .. }
            | Self::Person { .. }
            | Self::RevisionMetadata { .. }
            | Self::ProjectProposal { .. }
            | Self::Watch(_)
            | Self::Erase
            | Self::Restore
            | Self::Settings { .. }
            | Self::Proposal { .. }
            | Self::RunTask { .. }
            | Self::Done => false,
        }
    }
}

impl Pending {
    pub(crate) fn reading_output(&self) -> bool {
        match self.destination {
            Destination::Output { .. } => true,
            Destination::Read(_)
            | Destination::Person { .. }
            | Destination::RevisionMetadata { .. }
            | Destination::ProjectProposal { .. }
            | Destination::Watch(_)
            | Destination::Erase
            | Destination::Restore
            | Destination::Settings { .. }
            | Destination::Proposal { .. }
            | Destination::RunTask { .. }
            | Destination::Done => false,
        }
    }

    pub(crate) fn reading_origin(&self) -> bool {
        if let Some(parts) = &self.parts { parts.reading_origin() } else { false }
    }

    pub(crate) const fn reading_timeline_title(&self) -> bool {
        self.timeline.is_some()
    }

    pub(crate) fn awaiting_store(&self) -> bool {
        if let Destination::Done = self.destination {
            return false;
        }
        match &self.parts {
            Some(parts) => parts.awaiting_store(),
            None => true,
        }
    }

    fn application_read(&self) -> bool {
        self.destination.application_read()
    }

    fn take_reply(&mut self) -> ReadTo {
        match core::mem::replace(&mut self.destination, Destination::Done) {
            Destination::Read(reply)
            | Destination::Output { reply, .. }
            | Destination::RevisionMetadata { reply, .. }
            | Destination::ProjectProposal { reply, .. } => reply,
            Destination::Restore
            | Destination::Erase
            | Destination::Watch(_)
            | Destination::Person { .. }
            | Destination::RunTask { .. }
            | Destination::Proposal { .. }
            | Destination::Settings { .. }
            | Destination::Done => {
                unreachable!("a pending read owns its reply")
            }
        }
    }
}

fn terminal(to: ReadTo, answer: Answer) -> Queue<Output> {
    terminal_with(to, answer, None)
}

fn terminal_with(to: ReadTo, answer: Answer, facts: Option<ApplicationFacts>) -> Queue<Output> {
    let peer = match to {
        ReadTo::Party(reply) => Peer::Party(crate::engine::party::Out::Read { reply, answer }),
        ReadTo::Application(reply) => Peer::Application(crate::engine::application::Out::Read {
            reply,
            answer: Box::new(answer),
            facts: match facts {
                Some(facts) => Some(Box::new(facts)),
                None => None,
            },
        }),
    };
    let mut out = Queue::uncapped();
    out.push(Output::Port(Request::Held(peer)));
    out
}

pub(crate) fn scope(read: &Read) -> Option<Scope> {
    match read {
        Read::Timeline { task, .. } => Some(Scope::Timeline { task: *task }),
        Read::TaskText { task, field, from } => Some(Scope::TaskText { task: *task, field: *field, from: *from }),
        Read::Task { task } => Some(Scope::Task { task: *task }),
        Read::Proposal { proposer, proposal } => Some(Scope::Proposal { proposer: *proposer, proposal: *proposal }),
        Read::Escalation { task } => Some(Scope::Escalation { task: *task }),
        Read::Question { task, message } => Some(Scope::Question { task: *task, message: *message }),
        Read::PersonTask { task } => Some(Scope::PersonTask { task: *task }),
        Read::Result { task } => Some(Scope::Result { task: *task }),
        Read::Reply { task, activity } => Some(Scope::Reply { task: *task, activity: *activity }),
        Read::Turn { task, attempt, turn } => Some(Scope::Turn { task: *task, attempt: *attempt, turn: *turn }),
        Read::EndedDelegates { task, .. } => Some(Scope::EndedDelegates { task: *task }),
        Read::History { task, subtree, .. } => Some(Scope::History { task: *task, subtree: *subtree }),
        Read::Activity { task, .. } | Read::ActivityBeside { task, .. } => Some(Scope::Activity { task: *task }),
        Read::Inbox { group, filter, .. } => Some(Scope::Inbox { group: *group, filter: *filter }),
        Read::Tasks { query, .. } => Some(Scope::Tasks { query: query.clone() }),
        Read::Notes { project, .. } => Some(Scope::Notes { project: *project }),
        Read::ScopedNotes { scope, description, .. } => {
            Some(Scope::ScopedNotes { scope: scope.clone(), description: description.clone() })
        }
        Read::Spend { project, .. } => Some(Scope::Spend { project: *project }),
        Read::RunText { .. }
        | Read::Words { .. }
        | Read::RelatedTaskText { .. }
        | Read::Models { .. }
        | Read::Recall { .. }
        | Read::Frame
        | Read::Waits { .. }
        | Read::Processes { .. }
        | Read::Output { .. }
        | Read::Project { .. }
        | Read::Settings
        | Read::Setting { .. }
        | Read::Revision { .. }
        | Read::RevisionMetadata { .. }
        | Read::ProjectProposal { .. }
        | Read::Revisions { .. }
        | Read::Deployment
        | Read::Application { .. } => None,
    }
}

fn cursor(read: &Read) -> Option<&Cursor> {
    match read {
        Read::EndedDelegates { from, .. }
        | Read::History { from, .. }
        | Read::Inbox { from, .. }
        | Read::Tasks { ended: from, .. }
        | Read::Notes { from, .. }
        | Read::ScopedNotes { from, .. }
        | Read::Spend { from, .. } => from.as_ref(),
        Read::Activity { before, .. } => before.as_ref(),
        Read::Timeline { .. }
        | Read::ActivityBeside { .. }
        | Read::Waits { .. }
        | Read::Processes { .. }
        | Read::Output { .. }
        | Read::Frame
        | Read::RunText { .. }
        | Read::RelatedTaskText { .. }
        | Read::Models { .. }
        | Read::Recall { .. }
        | Read::TaskText { .. }
        | Read::Task { .. }
        | Read::Proposal { .. }
        | Read::Escalation { .. }
        | Read::Words { .. }
        | Read::Question { .. }
        | Read::PersonTask { .. }
        | Read::Result { .. }
        | Read::Reply { .. }
        | Read::Turn { .. }
        | Read::Project { .. }
        | Read::Settings
        | Read::Setting { .. }
        | Read::Revision { .. }
        | Read::RevisionMetadata { .. }
        | Read::ProjectProposal { .. }
        | Read::Revisions { .. }
        | Read::Deployment
        | Read::Application { .. } => None,
    }
}

fn subject(read: &Read, party: u64) -> Option<Subject> {
    match read {
        Read::Settings => Some(Subject::Settings),
        Read::Frame => Some(Subject::Frame { party }),
        Read::Task { task } => Some(Subject::Task { task: *task }),
        Read::Proposal { proposer, proposal } => Some(Subject::Proposal { proposer: *proposer, number: *proposal }),
        Read::Escalation { task } => Some(Subject::Escalation { task: *task }),
        Read::Question { task, message } => Some(Subject::Question { task: *task, message: *message }),
        Read::PersonTask { task } => Some(Subject::PersonTask { task: *task }),
        Read::Result { task } => Some(Subject::Result { task: *task }),
        Read::Project { project } => Some(Subject::Project { project: *project }),
        Read::Deployment => Some(Subject::Deployment),
        Read::Inbox { .. } => Some(Subject::Inbox { party, project: None, parts: List::with_capacity(0) }),
        Read::Tasks { query, .. } => Some(Subject::Query { query: query.clone() }),
        Read::RunText { .. }
        | Read::Words { .. }
        | Read::RelatedTaskText { .. }
        | Read::Models { .. }
        | Read::Recall { .. }
        | Read::TaskText { .. }
        | Read::Waits { .. }
        | Read::Processes { .. }
        | Read::Output { .. }
        | Read::Setting { .. }
        | Read::Revision { .. }
        | Read::RevisionMetadata { .. }
        | Read::ProjectProposal { .. }
        | Read::Revisions { .. }
        | Read::Application { .. }
        | Read::EndedDelegates { .. }
        | Read::Timeline { .. }
        | Read::History { .. }
        | Read::Activity { .. }
        | Read::ActivityBeside { .. }
        | Read::Notes { .. }
        | Read::ScopedNotes { .. }
        | Read::Spend { .. }
        | Read::Reply { .. }
        | Read::Turn { .. } => None,
    }
}

fn backwards(scope: &Scope) -> bool {
    match scope {
        Scope::Activity { .. } | Scope::Escalation { .. } | Scope::Proposal { .. } => true,
        Scope::EndedTasks
        | Scope::TaskSummaries
        | Scope::Retention { .. }
        | Scope::ErasureKeys { .. }
        | Scope::ProposalRemains { .. }
        | Scope::TaskOwnRows { .. }
        | Scope::TaskRows { .. }
        | Scope::SettingsHistory { .. }
        | Scope::TaskText { .. }
        | Scope::Task { .. }
        | Scope::Question { .. }
        | Scope::PersonTask { .. }
        | Scope::Result { .. }
        | Scope::Reply { .. }
        | Scope::Turn { .. }
        | Scope::EndedDelegates { .. }
        | Scope::Timeline { .. }
        | Scope::History { .. }
        | Scope::Inbox {
            group:
                Group::Needs | Group::Proposals | Group::Escalations | Group::Questions | Group::PersonTasks | Group::Words,
            ..
        }
        | Scope::Inbox { group: Group::Updates | Group::Results | Group::Replies, .. }
        | Scope::Tasks { .. }
        | Scope::Notes { .. }
        | Scope::ScopedNotes { .. }
        | Scope::Spend { .. } => false,
    }
}

fn refused_application(destination: Destination, read: &Read, why: Why) -> Queue<Output> {
    match read {
        Read::Application { connector, read, .. } => {
            let mut out = Queue::uncapped();
            out.push(Output::Port(Request::Ask(
                contract::Connector(*connector),
                contract::Ask::Parts(contract::parts::Ask::DropDocument { subject: *read }),
            )));
            let mut terminal = answer(destination, Answer::None(why));
            while let Some(request) = terminal.pop() {
                out.push(request);
            }
            out
        }
        Read::Frame
        | Read::RunText { .. }
        | Read::RelatedTaskText { .. }
        | Read::Models { .. }
        | Read::Recall { .. }
        | Read::TaskText { .. }
        | Read::Task { .. }
        | Read::Proposal { .. }
        | Read::Escalation { .. }
        | Read::Words { .. }
        | Read::Question { .. }
        | Read::PersonTask { .. }
        | Read::Result { .. }
        | Read::Reply { .. }
        | Read::Turn { .. }
        | Read::EndedDelegates { .. }
        | Read::Timeline { .. }
        | Read::History { .. }
        | Read::Activity { .. }
        | Read::ActivityBeside { .. }
        | Read::Inbox { .. }
        | Read::Tasks { .. }
        | Read::Waits { .. }
        | Read::Processes { .. }
        | Read::Output { .. }
        | Read::Notes { .. }
        | Read::ScopedNotes { .. }
        | Read::Spend { .. }
        | Read::Project { .. }
        | Read::Settings
        | Read::Setting { .. }
        | Read::Revision { .. }
        | Read::RevisionMetadata { .. }
        | Read::ProjectProposal { .. }
        | Read::Revisions { .. }
        | Read::Deployment => answer(destination, Answer::None(why)),
    }
}

fn application_reply(destination: Destination) -> ReplyTo {
    match destination {
        Destination::Read(ReadTo::Party(reply)) | Destination::Person { to: reply, .. } => reply,
        Destination::Read(ReadTo::Application(_))
        | Destination::Output { .. }
        | Destination::RevisionMetadata { .. }
        | Destination::ProjectProposal { .. }
        | Destination::Watch(_)
        | Destination::Erase
        | Destination::Restore
        | Destination::Settings { .. }
        | Destination::Proposal { .. }
        | Destination::RunTask { .. }
        | Destination::Done => unreachable!("application read destination"),
    }
}

fn application(core: &Core, destination: Destination, party: u64, read: &Read) -> Queue<Output> {
    let Read::Application { scope, connector, read: name, window } = read else { unreachable!("application read") };
    if match scope {
        jig_domain_people::ApplicationScope::Own => false,
        jig_domain_people::ApplicationScope::Deployment => {
            core.people.role(party, jig_domain_people::DEPLOYMENT).is_none()
        }
        jig_domain_people::ApplicationScope::Project(project) => {
            !core.open_project(*project) || core.people.role(party, *project).is_none()
        }
    } || !core.config.connectors().contains(connector)
    {
        return refused_application(destination, read, Why::Unknown);
    }
    let mut out = Queue::uncapped();
    out.push(Output::Port(Request::Ask(
        contract::Connector(*connector),
        contract::Ask::Parts(contract::parts::Ask::Read {
            reply: application_reply(destination),
            scope: *scope,
            read: *name,
            party,
            window: *window,
        }),
    )));
    out
}

fn answer(destination: Destination, value: Answer) -> Queue<Output> {
    answer_with(destination, value, None)
}

fn answer_with(destination: Destination, value: Answer, facts: Option<ApplicationFacts>) -> Queue<Output> {
    match destination {
        Destination::Read(reply) | Destination::Output { reply, .. } => terminal_with(reply, value, facts),
        Destination::Person { to, key, .. } => person::answer(to, key, value),
        Destination::RevisionMetadata { .. }
        | Destination::ProjectProposal { .. }
        | Destination::Watch(_)
        | Destination::Erase
        | Destination::Restore
        | Destination::Settings { .. }
        | Destination::Proposal { .. }
        | Destination::RunTask { .. }
        | Destination::Done => unreachable!("party read destination"),
    }
}

pub(crate) fn start(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    reader: Reader,
    read: Read,
) -> Queue<Output> {
    start_with(core, env, work, reader, read, Admission::New)
}

fn start_with(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    reader: Reader,
    read: Read,
    admission: Admission,
) -> Queue<Output> {
    match reader {
        Reader::Party { reply, sign_in } => start_party(core, env, reply, sign_in, read, admission),
        Reader::Application { reply, party } => {
            let reply = ReadTo::Application(reply);
            if known_party(core, party) {
                start_for_party(core, env, reply, 0, party, read, admission)
            } else {
                terminal(reply, Answer::None(Why::Unknown))
            }
        }
        Reader::Run { to, key, standing } => {
            if !core.current_proof(key.task, key.attempt) {
                return Queue::uncapped();
            }
            start_run(core, env, work, to, key, standing, read, admission)
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "run dispatch carries the call, its standing and read admission")]
fn start_run(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    to: ReplyTo,
    key: CallKey,
    standing: Standing,
    read: Read,
    admission: Admission,
) -> Queue<Output> {
    match standing {
        Standing::Requester => person::run(core, env, to, key, read, admission),
        Standing::Itself => match read {
            Read::RelatedTaskText { task, field, from, room } => {
                run_task::run(core, env, to, key, run_task::Read { task, field, from, room, joined: false }, admission)
            }
            Read::Models { from, room } => models::run(core, to, key, from, room.min(env.limits.call_answer_bytes)),
            Read::Proposal { proposer, proposal } => {
                settings::run_proposal(core, env, to, key, proposer, proposal, admission)
            }
            read @ (Read::Settings
            | Read::Setting { proposal: None, project: None, .. }
            | Read::Revision { .. }
            | Read::Revisions { .. }) => settings::run(core, env, to, key, read, admission),
            Read::Recall { by, page } => recall(core, work, to, key, by, page),
            Read::Setting { .. } | Read::RevisionMetadata { .. } | Read::ProjectProposal { .. } => {
                run_answer(to, key, RunReadKind::Settings, Answer::None(Why::Unknown))
            }
            Read::Tasks { .. }
            | Read::Waits { .. }
            | Read::Processes { .. }
            | Read::Output { .. }
            | Read::Application { .. }
            | Read::Frame
            | Read::RunText { .. }
            | Read::TaskText { .. }
            | Read::Task { .. }
            | Read::Escalation { .. }
            | Read::Words { .. }
            | Read::Question { .. }
            | Read::PersonTask { .. }
            | Read::Result { .. }
            | Read::Reply { .. }
            | Read::Turn { .. }
            | Read::EndedDelegates { .. }
            | Read::Timeline { .. }
            | Read::History { .. }
            | Read::Activity { .. }
            | Read::ActivityBeside { .. }
            | Read::Inbox { .. }
            | Read::Project { .. }
            | Read::Notes { .. }
            | Read::ScopedNotes { .. }
            | Read::Spend { .. }
            | Read::Deployment => run_answer(to, key, RunReadKind::Requester, Answer::None(Why::Unknown)),
        },
    }
}

fn recall(
    core: &mut Core,
    work: &mut Queue<Work>,
    to: ReplyTo,
    key: CallKey,
    by: jig_domain_notes::Recall,
    page: u32,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    let Some(to) = admit_named_call(core, &mut out, to, key) else { return out };
    if let Some(part) = core.authorize_tool(key, ToolKind::Recall { by: by.clone() }) {
        call_decision(core, &mut out, to, key, part);
        return out;
    }
    let owner = core.begin_note_route(NoteRoute::Call { to, key, records: Box::new([]), is_now: false });
    work.push(Work::Notes(jig_domain_notes::Event::Recall { owner, by, page }));
    out
}

fn run_answer(to: ReplyTo, key: CallKey, kind: RunReadKind, answer: Answer) -> Queue<Output> {
    let mut out = Queue::uncapped();
    out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::Read {
        to,
        key,
        kind,
        answer: Box::new(answer),
        settings: None,
    }))));
    out
}

fn start_party(
    core: &mut Core,
    env: &Env<Limits>,
    reply: ReplyTo,
    sign_in: u64,
    read: Read,
    admission: Admission,
) -> Queue<Output> {
    let reply = ReadTo::Party(reply);
    let Some(party) = core.people.person(sign_in, env.now, env.wall) else {
        let why = if core.people.ready() { Why::SignedOut } else { Why::Unknown };
        return refused_application(Destination::Read(reply), &read, why);
    };
    start_for_party(core, env, reply, sign_in, party, read, admission)
}

fn start_for_party(
    core: &mut Core,
    env: &Env<Limits>,
    reply: ReadTo,
    sign_in: u64,
    party: u64,
    read: Read,
    admission: Admission,
) -> Queue<Output> {
    match read {
        // Connector-owned documents return to client bindings, not to an application's jig read.
        read @ Read::Application { .. } => match reply {
            ReadTo::Party(_) => application(core, Destination::Read(reply), party, &read),
            ReadTo::Application(_) => terminal(reply, Answer::None(Why::Unknown)),
        },
        Read::RunText { task } => match reply {
            ReadTo::Application(_) if documents::small::visible(core, party, task).is_ok() => {
                let run = Token::new(task);
                let position = jig_domain_views::retained_attempt(&core.views, run)
                    .zip(jig_domain_views::revision(&core.views, run));
                terminal(reply, Answer::RunText(position))
            }
            ReadTo::Party(_) | ReadTo::Application(_) => terminal(reply, Answer::None(Why::Unknown)),
        },
        Read::RelatedTaskText { .. } | Read::Models { .. } | Read::Recall { .. } => {
            terminal(reply, Answer::None(Why::Unknown))
        }
        Read::RevisionMetadata { project, number } => {
            if !admission.admits_scoped_settings(&reply) {
                return terminal(reply, Answer::None(Why::Unknown));
            }
            settings::revision_metadata_for(core, env, reply, sign_in, party, project, number, admission)
        }
        Read::ProjectProposal { project, proposer, number } => {
            if !admission.admits_scoped_settings(&reply) {
                return terminal(reply, Answer::None(Why::Unknown));
            }
            settings::project_proposal_for(core, env, reply, sign_in, party, project, proposer, number, admission)
        }
        Read::Setting { setting, revision, proposal, project } => {
            if let Some(project) = project {
                if revision != 0 || proposal.is_some() {
                    return terminal(reply, Answer::None(Why::Malformed));
                }
                return settings::terminal_for(
                    core,
                    reply,
                    settings::project_setting(core, &env.limits, party, setting, project),
                );
            }
            match proposal {
                Some(proposal) if revision == 0 => settings::proposed_setting(core, reply, party, setting, proposal),
                Some(_) => terminal(reply, Answer::None(Why::Malformed)),
                None => settings::setting(core, reply, party, setting, revision),
            }
        }
        Read::Revision { number } => settings::revision(core, env, reply, sign_in, party, number, admission),
        Read::Revisions { before } => settings::revisions(core, env, reply, sign_in, party, before, admission),
        Read::Processes { task, after } => {
            let read = output::processes(task, after.as_ref());
            let original = Read::Processes { task, after };
            output::start(core, env, reply, sign_in, party, output::Ask { original, read }, admission)
        }
        Read::Output { task, attempt, process, from } => {
            let read = output::page(task, attempt, process, &from);
            let original = Read::Output { task, attempt, process, from };
            output::start(core, env, reply, sign_in, party, output::Ask { original, read }, admission)
        }
        read @ (Read::Settings
        | Read::Tasks { .. }
        | Read::Waits { .. }
        | Read::Frame
        | Read::TaskText { .. }
        | Read::Task { .. }
        | Read::Proposal { .. }
        | Read::Escalation { .. }
        | Read::Words { .. }
        | Read::Question { .. }
        | Read::PersonTask { .. }
        | Read::Result { .. }
        | Read::Reply { .. }
        | Read::Turn { .. }
        | Read::EndedDelegates { .. }
        | Read::Timeline { .. }
        | Read::History { .. }
        | Read::Activity { .. }
        | Read::ActivityBeside { .. }
        | Read::Inbox { .. }
        | Read::Project { .. }
        | Read::Notes { .. }
        | Read::ScopedNotes { .. }
        | Read::Spend { .. }
        | Read::Deployment) => start_jig(core, env, Destination::Read(reply), sign_in, party, read, admission),
    }
}

fn bounded_query(read: &Read, limits: &Limits) -> bool {
    match read {
        Read::ScopedNotes { scope, description, .. } => {
            jig_domain_notes::valid_scope(scope, &limits.notes)
                && match description {
                    Some(query) => query.len() <= skein_lib::length::usize_of(limits.notes.description_bytes),
                    None => true,
                }
        }
        Read::Frame
        | Read::RunText { .. }
        | Read::RelatedTaskText { .. }
        | Read::Models { .. }
        | Read::Recall { .. }
        | Read::TaskText { .. }
        | Read::Task { .. }
        | Read::Proposal { .. }
        | Read::Escalation { .. }
        | Read::Words { .. }
        | Read::Question { .. }
        | Read::PersonTask { .. }
        | Read::Result { .. }
        | Read::Reply { .. }
        | Read::Turn { .. }
        | Read::EndedDelegates { .. }
        | Read::Timeline { .. }
        | Read::History { .. }
        | Read::Activity { .. }
        | Read::ActivityBeside { .. }
        | Read::Inbox { .. }
        | Read::Tasks { .. }
        | Read::Waits { .. }
        | Read::Processes { .. }
        | Read::Output { .. }
        | Read::Project { .. }
        | Read::Notes { .. }
        | Read::Spend { .. }
        | Read::Settings
        | Read::Setting { .. }
        | Read::Revision { .. }
        | Read::RevisionMetadata { .. }
        | Read::ProjectProposal { .. }
        | Read::Revisions { .. }
        | Read::Deployment
        | Read::Application { .. } => true,
    }
}

struct ReadStart {
    after_live: Option<documents::Cursor>,
    after_store: Option<Position>,
    stored: bool,
}

fn read_start(read: &Read, party: u64) -> Option<ReadStart> {
    if let Read::Tasks { ended: Some(cursor), .. } = read {
        match cursor {
            Cursor::Store { .. } => {}
            Cursor::Live { .. } | Cursor::Waits { .. } | Cursor::Processes { .. } | Cursor::Output { .. } => {
                return None;
            }
        }
    }
    let target = scope(read);
    let mut after_live = None;
    let mut after_store = match read {
        Read::ActivityBeside { task, position, .. } => {
            Some(Position::Owner(crate::Key::Tasks(jig_domain_tasks::Key::Activity {
                task: *task,
                position: *position,
            })))
        }
        Read::Frame
        | Read::RunText { .. }
        | Read::RelatedTaskText { .. }
        | Read::Models { .. }
        | Read::Recall { .. }
        | Read::TaskText { .. }
        | Read::Task { .. }
        | Read::Proposal { .. }
        | Read::Escalation { .. }
        | Read::Words { .. }
        | Read::Question { .. }
        | Read::PersonTask { .. }
        | Read::Result { .. }
        | Read::Reply { .. }
        | Read::Turn { .. }
        | Read::EndedDelegates { .. }
        | Read::Timeline { .. }
        | Read::History { .. }
        | Read::Activity { .. }
        | Read::Inbox { .. }
        | Read::Tasks { .. }
        | Read::Waits { .. }
        | Read::Processes { .. }
        | Read::Output { .. }
        | Read::Project { .. }
        | Read::Notes { .. }
        | Read::ScopedNotes { .. }
        | Read::Spend { .. }
        | Read::Settings
        | Read::Setting { .. }
        | Read::Revision { .. }
        | Read::RevisionMetadata { .. }
        | Read::ProjectProposal { .. }
        | Read::Revisions { .. }
        | Read::Deployment
        | Read::Application { .. } => None,
    };
    let mut stored = false;
    if let Read::Timeline { after, .. } = read {
        let after_store = match after {
            Some(after) => Some(Position::Timeline(*after)),
            None => None,
        };
        return Some(ReadStart { after_live: None, after_store, stored: true });
    }
    match cursor(read) {
        Some(Cursor::Live { scope, after, store_after }) => {
            if Some(scope) != target.as_ref() {
                return None;
            }
            subject(read, party)?;
            after_live = Some(*after);
            after_store.clone_from(store_after);
        }
        Some(Cursor::Store { scope, after }) => {
            if Some(scope) != target.as_ref() {
                return None;
            }
            if let Scope::Inbox { group, .. } = scope
                && !group.updates()
                && let Some(Position::Inbox { at, task, object, .. }) = after
            {
                after_live = Some(documents::Cursor::Inbox { at: *at, task: *task, object: *object });
            } else {
                stored = true;
            }
            after_store.clone_from(after);
        }
        Some(Cursor::Waits { .. } | Cursor::Processes { .. } | Cursor::Output { .. }) => return None,
        None => {}
    }
    Some(ReadStart { after_live, after_store, stored })
}

#[expect(clippy::too_many_lines, reason = "admission and owner range allocation share the read and its reply")]
fn start_jig(
    core: &mut Core,
    env: &Env<Limits>,
    destination: Destination,
    sign_in: u64,
    party: u64,
    read: Read,
    admission: Admission,
) -> Queue<Output> {
    if !bounded_query(&read, &env.limits) {
        return answer(destination, Answer::None(Why::Busy));
    }
    if let Read::Waits { query, after } = read {
        return answer(destination, waits::read(core, env, party, query, after.as_ref()));
    }
    if let Read::Project { project } = &read
        && core.people.deleted(*project)
    {
        return answer(destination, Answer::None(Why::Gone));
    }
    if let Read::TaskText { task, field, from } = &read
        && let Some(row) = core.tasks.task(*task)
    {
        return answer(destination, task_text::answer(core, &env.limits, party, row, *field, *from));
    }
    if let Read::Words { task, message } = read {
        let value = match documents::words(core, &env.limits, party, task, message) {
            Ok(words) => Answer::Document(Box::new(documents::Document::Words(words))),
            Err(Missing::TooLarge) => Answer::None(Why::Busy),
            Err(Missing::NotAllowed | Missing::Unknown | Missing::Ended) => Answer::None(Why::Unknown),
        };
        return answer(destination, value);
    }
    let target = scope(&read);
    let Some(start) = read_start(&read, party) else {
        return answer(destination, Answer::None(Why::Unknown));
    };
    let mut tasks = if let Read::Tasks { query, live, .. } = &read {
        match task_live(core, env, party, query.clone(), live.as_ref()) {
            Ok(page) => Some(Box::new(page)),
            Err(why) => return answer(destination, Answer::None(why)),
        }
    } else {
        None
    };
    if let Some(page) = &tasks
        && page.ended == EndedGroup::None
    {
        return parts::read(core, env, destination, sign_in, party, read, tasks.take().expect("task page"), admission);
    }
    let ReadStart { after_live, after_store, stored } = start;
    if let Some(position) = &after_store
        && match &target {
            Some(scope) => !rows::position_allowed(scope, position),
            None => true,
        }
    {
        return answer(destination, Answer::None(Why::Unknown));
    }
    if tasks.is_none()
        && !stored
        && let Some(subject) = subject(&read, party)
    {
        let window = Window { rows: env.limits.documents.rows, after: after_live };
        let document = if let Read::Inbox { group, filter, .. } = &read {
            documents::inbox_read(core, &env.limits, party, &window, *group, *filter)
        } else {
            documents::make_with_clock(
                core,
                &env.limits,
                party,
                &subject,
                &window,
                DocumentClock { now: env.now, wall: env.wall },
            )
        };
        match document {
            Ok(document) => {
                if !rows::needs_store(&read, &document) {
                    let facts = if destination.application_read() {
                        app_facts::document(core, &env.limits, party, &read, &document)
                    } else {
                        None
                    };
                    let answer = rows::live_page(&env.limits, party, &read, document);
                    return answer_with(destination, answer, facts);
                }
            }
            Err(Missing::NotAllowed) => return answer(destination, Answer::None(Why::Unknown)),
            Err(Missing::TooLarge) => return answer(destination, Answer::None(Why::Busy)),
            Err(Missing::Unknown | Missing::Ended) => {}
        }
    }
    let Some(scope) = target else {
        return answer(destination, Answer::None(Why::Unknown));
    };
    if !rows::scope_allowed(core, party, &scope) {
        return answer(destination, Answer::None(Why::Unknown));
    }
    let Some(slot) = admission.slot(core) else {
        return admission::wait_for(core, destination, sign_in, party, read);
    };
    let range = Range {
        party,
        backwards: match &read {
            Read::ActivityBeside { side, .. } => *side == Side::Earlier,
            Read::Frame
            | Read::RunText { .. }
            | Read::RelatedTaskText { .. }
            | Read::Models { .. }
            | Read::Recall { .. }
            | Read::TaskText { .. }
            | Read::Task { .. }
            | Read::Proposal { .. }
            | Read::Escalation { .. }
            | Read::Words { .. }
            | Read::Question { .. }
            | Read::PersonTask { .. }
            | Read::Result { .. }
            | Read::Reply { .. }
            | Read::Turn { .. }
            | Read::EndedDelegates { .. }
            | Read::Timeline { .. }
            | Read::History { .. }
            | Read::Activity { .. }
            | Read::Inbox { .. }
            | Read::Tasks { .. }
            | Read::Waits { .. }
            | Read::Processes { .. }
            | Read::Output { .. }
            | Read::Project { .. }
            | Read::Notes { .. }
            | Read::ScopedNotes { .. }
            | Read::Spend { .. }
            | Read::Settings
            | Read::Setting { .. }
            | Read::Revision { .. }
            | Read::RevisionMetadata { .. }
            | Read::ProjectProposal { .. }
            | Read::Revisions { .. }
            | Read::Deployment
            | Read::Application { .. } => backwards(&scope),
        },
        scope,
        after: after_store,
        rows: env.limits.documents.rows,
        bytes: env.limits.load_bytes,
    };
    load_read(core, slot, Pending { destination, sign_in, party, range, tasks, parts: None, timeline: None })
}

#[expect(clippy::too_many_lines, reason = "each read destination keeps its own completion checks")]
pub(crate) fn loaded(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    name: Token,
    result: crate::engine::store::Answer,
) -> Queue<Output> {
    let Some(pending) = core.loads.read(name) else {
        return Queue::uncapped();
    };
    if let Some(parts) = &pending.parts {
        return if parts.awaiting_store() { parts::history_loaded(core, env, name, result) } else { Queue::uncapped() };
    }
    if pending.reading_timeline_title() {
        return timeline::loaded(core, env, name, result);
    }
    match &pending.destination {
        Destination::Watch(watcher) => return watch_loaded(core, env, name, *watcher, result),
        Destination::Output { reply, read, project } => {
            return output::loaded(
                core,
                name,
                *read,
                *project,
                reply.refusal(core, env, pending.sign_in, pending.party),
                result,
            );
        }
        Destination::Proposal { .. } => return settings::proposal_loaded(core, env, name, result),
        Destination::Settings { .. } => return settings::run_loaded(core, env, name, result),
        Destination::RevisionMetadata { .. } => return settings::metadata_loaded(core, env, name, result),
        Destination::ProjectProposal { .. } => return settings::project_proposal_loaded(core, env, name, result),
        Destination::Restore => return settings::restore_loaded(core, env, work, name, result),
        Destination::Erase => return crate::routing::task::erase::loaded(core, env, name, result),
        Destination::RunTask { .. } => return run_task::loaded(core, env, name, result),
        Destination::Person { owner_read: Some(_), .. } => return person::owner_loaded(core, env, name, result),
        Destination::Person { key, .. } => {
            if !core.current_proof(key.task, key.attempt) {
                core.loads.retire(name);
                return Queue::uncapped();
            }
        }
        Destination::Read(_) => {}
        Destination::Done => return Queue::uncapped(),
    }
    let person_project =
        if let Destination::Person { project, .. } = pending.destination { Some(project) } else { None };
    let invalid_person = if let Destination::Person { key, project, .. } = pending.destination {
        !person::valid(core, key, project, pending.party)
    } else {
        false
    };
    let mut retained = Map::uncapped();
    let answer = if invalid_person {
        Answer::None(Why::Unknown)
    } else if let Destination::Read(ref reply) = pending.destination
        && let Some(why) = reply.refusal(core, env, pending.sign_in, pending.party)
    {
        Answer::None(why)
    } else if !rows::scope_allowed(core, pending.party, &pending.range.scope) {
        Answer::None(Why::Unknown)
    } else {
        match result {
            engine_store::Answer::Failed(engine_store::Failure::TurnProblem {
                task,
                attempt,
                turn: number,
                owner,
                why,
            }) => {
                if let Some(project) = person_project
                    && owner.project != project
                {
                    Answer::None(Why::Unknown)
                } else {
                    turn::failure(core, &pending.range, task, attempt, number, &owner, why)
                }
            }
            engine_store::Answer::Failed(engine_store::Failure::TooLinked { joins }) => {
                Answer::None(Why::TooLinked { joins })
            }
            engine_store::Answer::Rows(
                engine_store::Rows::Records { .. }
                | engine_store::Rows::Turns { .. }
                | engine_store::Rows::Start { .. },
            )
            | engine_store::Answer::Cut { .. }
            | engine_store::Answer::Output(_)
            | engine_store::Answer::Failed(
                engine_store::Failure::Busy | engine_store::Failure::Failed | engine_store::Failure::Unread,
            ) => Answer::None(Why::Busy),
            engine_store::Answer::Failed(engine_store::Failure::Gone) => Answer::None(Why::Gone),
            engine_store::Answer::Rows(engine_store::Rows::Timeline(value)) => {
                if let Some(project) = person_project
                    && value.project != project
                {
                    Answer::None(Why::Unknown)
                } else {
                    return timeline::start(core, env, name, *value);
                }
            }
            engine_store::Answer::Rows(engine_store::Rows::ReadStart) => rows::cut_start(&pending.range),
            engine_store::Answer::Rows(engine_store::Rows::Read { rows, next }) => {
                retained = retained_facts(core, &env.limits, pending, &rows, next.as_ref());
                if let Some(project) = person_project {
                    rows::person_from_store(core, &env.limits, &pending.range, rows, next, env.wall, project)
                } else {
                    rows::from_store(core, &env.limits, &pending.range, rows, next, env.wall)
                }
            }
        }
    };
    loaded_answer(core, env, name, answer, retained)
}

fn loaded_answer(
    core: &mut Core,
    env: &Env<Limits>,
    name: Token,
    answer: Answer,
    mut retained: Map<u64, jig_domain_contract::parts::TaskFacts>,
) -> Queue<Output> {
    let answer = match (core.loads.read_mut(name).expect("live read").tasks.take(), answer) {
        (Some(mut tasks), Answer::Page(page)) => {
            let mut lines = List::with_capacity(env.limits.documents.rows);
            for row in page.rows.into_boxed() {
                let PageRow::Line(line) = row else { unreachable!("task index supplies lines") };
                lines.push(*line).expect("bounded ended group");
            }
            tasks.ended = EndedGroup::Rows { rows: lines, next: page.next, cut: page.cut };
            Answer::Tasks(tasks)
        }
        (_, answer) => answer,
    };
    if let Answer::Tasks(page) = answer {
        return parts::loaded(core, env, name, page, retained);
    }
    let destination =
        core::mem::replace(&mut core.loads.read_mut(name).expect("live read").destination, Destination::Done);
    core.loads.retire(name);
    let facts = if destination.application_read() {
        if let Answer::Revision(_) | Answer::Revisions(_) = answer {
            Some(ApplicationFacts::Settings(app_facts::settings_window(core, &env.limits)))
        } else {
            app_facts::ended(&answer, &mut retained)
        }
    } else {
        None
    };
    answer_with(destination, answer, facts)
}

fn retained_facts(
    core: &Core,
    limits: &Limits,
    pending: &Pending,
    raw: &[Row],
    next: Option<&Position>,
) -> Map<u64, jig_domain_contract::parts::TaskFacts> {
    if let Scope::Tasks { query } = &pending.range.scope {
        if query.parts.is_empty() && !pending.application_read() {
            return Map::uncapped();
        }
    } else if let Scope::Task { .. } = pending.range.scope {
        if !pending.application_read() {
            return Map::uncapped();
        }
    } else {
        return Map::uncapped();
    }
    if rows::validate_rows(limits, &pending.range, raw, next).is_err() {
        return Map::uncapped();
    }
    parts::facts::retained(core, limits, pending.party, raw)
}

fn task_live(
    core: &Core,
    env: &Env<Limits>,
    party: u64,
    query: documents::TaskQuery,
    cursor: Option<&Cursor>,
) -> Result<TaskPage, Why> {
    let after = match cursor {
        None => None,
        Some(Cursor::Live { scope: Scope::Tasks { query: owner }, after, store_after: None }) if *owner == query => {
            Some(*after)
        }
        Some(_) => return Err(Why::Unknown),
    };
    let document = match documents::make_with_clock(
        core,
        &env.limits,
        party,
        &Subject::Query { query: query.clone() },
        &Window { rows: env.limits.documents.rows, after },
        DocumentClock { now: env.now, wall: env.wall },
    ) {
        Ok(document) => document,
        Err(Missing::TooLarge) => return Err(Why::Busy),
        Err(Missing::Unknown | Missing::NotAllowed | Missing::Ended) => return Err(Why::Unknown),
    };
    let documents::Document::Lines(lines) = document else { unreachable!("query makes task lines") };
    let live_next = match lines.next {
        Some(after) => Some(Cursor::Live { scope: Scope::Tasks { query: query.clone() }, after, store_after: None }),
        None => None,
    };
    let ended = match ended::ended_part(&query) {
        ended::EndedPart::None => EndedGroup::None,
        ended::EndedPart::ByParty { .. }
        | ended::EndedPart::ByProject { .. }
        | ended::EndedPart::WorkByProject { .. }
        | ended::EndedPart::TrackedByProject { .. }
        | ended::EndedPart::Delegates { .. } => {
            EndedGroup::Rows { rows: List::with_capacity(0), next: None, cut: false }
        }
    };
    Ok(TaskPage { ended_mark: lines.ended_mark, live: lines.lines, live_next, ended })
}

fn load_read(core: &mut Core, slot: admission::Slot, pending: Pending) -> Queue<Output> {
    let emitted = pending.range.clone();
    let load = slot.insert(core, pending);
    let mut out = Queue::uncapped();
    out.push(crate::loads::read(load, emitted));
    out
}

/// Internal erasure loads are independent of client authentication and admission.
pub(crate) fn erase_load(core: &mut Core, range: Range, out: &mut Queue<Output>) {
    let pending = Pending {
        destination: Destination::Erase,
        sign_in: 0,
        party: range.party,
        range: range.clone(),
        tasks: None,
        parts: None,
        timeline: None,
    };
    let load = core.loads.insert_read(pending).expect("reserved erasure read slots");
    out.push(crate::loads::read(load, range));
}

pub(crate) fn erase_range(core: &mut Core, load: Token) -> Range {
    let pending = core.loads.read_mut(load).expect("pending erasure load");
    pending.destination = Destination::Done;
    let range = pending.range.clone();
    core.loads.retire(load);
    range
}
