//! Decided for you: the open page's projects' decisions (temper/docs/design/client/pages/README.md, Decided for you).
use super::Pages;
use crate::pages::{Root, Routing};
use crate::{Address, Limits, forge, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest, Readout, Told, contract as c};
use skein_lib::{Env, List, Queue, Wall};
use temper_client_protocol_wire::v1 as w;

pub const DECIDED_PROJECTS: usize = 4;
pub const DECIDED_SHOWN: usize = 7;
pub(super) const DAY: u64 = 86_400_000_000_000;

pub(super) fn showing_until(at: u64, wall: Wall) -> Option<Wall> {
    if wall.as_nanos().saturating_sub(at) < DAY { Some(Wall::from_nanos(at.saturating_add(DAY))) } else { None }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Shown {
    pub showing: u32,
    pub more: bool,
    pub rows: Box<[DecisionLine]>,
    pub expires: Wall,
}
#[derive(Debug, PartialEq, Eq)]
pub struct DecisionLine {
    pub project: u32,
    pub number: u32,
    pub task: u64,
    pub goal: Option<u64>,
    pub goal_title: Option<Box<[u8]>>,
    pub title: Option<Box<[u8]>>,
    pub milestone: Option<Box<[u8]>>,
    pub at: Wall,
    pub question: Box<[u8]>,
    pub took: Box<[u8]>,
    pub why: Box<[u8]>,
    pub overturned: bool,
    pub state: DecisionTask,
    pub reach: Option<temper_protocol_reaches::Reach>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecisionTask {
    Unknown,
    Live,
    Done(Wall),
    Ended(Wall),
}
/// A project's `decided` document as the open page holds it.
#[derive(Clone, Copy, Debug)]
pub enum Document<'a> {
    Unwatched,
    Unknown,
    Ended,
    Delivered(&'a w::Decisions),
    TooLarge(jig_client::TooLarge),
}
#[derive(Debug)]
struct Watched {
    project: u32,
    handle: Option<Handle>,
    document: Option<Box<w::Decisions>>,
    too_large: Option<jig_client::TooLarge>,
}
#[derive(Debug)]
pub(super) struct Store {
    projects: List<Watched>,
    more: bool,
}
impl Store {
    pub(super) fn new() -> Self {
        Self {
            projects: List::with_capacity(u32::try_from(DECIDED_PROJECTS).expect("decision bound fits")),
            more: false,
        }
    }
    pub(super) fn told(
        &mut self,
        told: &Told,
        client: &Client,
        limits: forge::Limits,
        out: &mut Queue<super::Request>,
    ) -> bool {
        for project in self.projects.iter_mut() {
            match told {
                Told::Changed { handle } if project.handle == Some(*handle) => {
                    let document = client.document(*handle);
                    project.too_large = match &document {
                        Some(document) => document.too_large,
                        None => None,
                    };
                    if project.too_large.is_some() {
                        return true;
                    }
                    project.document = match document {
                        Some(document) if document.state != jig_client::State::Ended => match document.latest {
                            Some(Latest::Family(record)) => match forge::decided::document(record, limits) {
                                Some(document) if document.project == project.project => Some(Box::new(document)),
                                Some(_) | None => None,
                            },
                            Some(Latest::Jig(_)) | None => None,
                        },
                        Some(_) | None => None,
                    };
                    return true;
                }
                Told::Ended { handle, .. } if project.handle == Some(*handle) => {
                    project.handle = None;
                    project.document = None;
                    project.too_large = None;
                    out.push(super::Request::Client(jig_client::Event::Unwatch { handle: *handle }));
                    return true;
                }
                Told::Changed { .. }
                | Told::Ended { .. }
                | Told::Link { .. }
                | Told::Pending { .. }
                | Told::Answered { .. }
                | Told::Kept { .. }
                | Told::Dropped { .. }
                | Told::Text { .. }
                | Told::Page { .. } => {}
            }
        }
        false
    }
}

// The inbox's task reader also accepts the archived form of a task document.
pub(super) fn task_read(page: &Readout, task: u64) -> Option<(&c::Task, Option<Wall>)> {
    match page {
        Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(document))) if document.chip.task == task => {
            Some((document, None))
        }
        Readout::Jig(c::ReadResult::Value(c::ReadValue::Ended(ended))) if ended.matches(c::ObjectKey::Task(task)) => {
            match &ended.value {
                c::EndedValue::Task { document, .. } => Some((document, ended.at)),
                c::EndedValue::Proposal(_)
                | c::EndedValue::PersonProposal { .. }
                | c::EndedValue::Escalation { .. }
                | c::EndedValue::Question { .. }
                | c::EndedValue::PersonTask { .. } => None,
            }
        }
        Readout::Jig(_) | Readout::Family { .. } | Readout::Limit | Readout::NotServed { .. } => None,
    }
}

impl Pages {
    /// Refusals from the watched projects that contribute to Decided.
    #[must_use]
    pub fn decided_too_large(&self, project: Option<u32>) -> Box<[jig_client::TooLarge]> {
        let mut refusals = List::with_capacity(self.decided.projects.len());
        for held in &self.decided.projects {
            if (project.is_none() || project == Some(held.project))
                && let Some(refused) = held.too_large
            {
                refusals.push(refused).expect("one refusal per watched project");
            }
        }
        refusals.into_boxed()
    }

    /// The rows showing at the wall, of one project or, with `None`, of every watched one, the session's marks applied.
    #[must_use]
    pub fn decided(&self, project: Option<u32>, wall: Wall) -> Option<Shown> {
        let mut showing = 0_u32;
        let mut expires = Wall::from_nanos(u64::MAX);
        let mut more = project.is_none() && self.decided.more;
        for held in &self.decided.projects {
            if let Some(project) = project
                && project != held.project
            {
                continue;
            }
            if held.too_large.is_some() {
                continue;
            }
            let Some(document) = &held.document else { continue };
            more |= document.cut;
            for row in &document.rows {
                if let Some(until) = showing_until(row.at, wall) {
                    showing = showing.checked_add(1).expect("four bounded documents");
                    expires = expires.min(until);
                }
            }
        }
        if showing == 0 {
            return None;
        }
        let mut rows = List::with_capacity(u32::try_from(DECIDED_SHOWN).expect("decision bound fits"));
        let mut before = None;
        // Select the newest seven across four bounded documents, then draw oldest first.
        for _index in 0..DECIDED_SHOWN {
            let mut newest: Option<(u32, &w::Decision)> = None;
            for held in &self.decided.projects {
                if let Some(project) = project
                    && project != held.project
                {
                    continue;
                }
                if held.too_large.is_some() {
                    continue;
                }
                let Some(document) = &held.document else { continue };
                for row in &document.rows {
                    let key = (row.at, held.project, row.number);
                    if showing_until(row.at, wall).is_none() {
                        continue;
                    }
                    if let Some(before) = before
                        && key >= before
                    {
                        continue;
                    }
                    let later = match newest {
                        Some((project, held)) => key > (held.at, project, held.number),
                        None => true,
                    };
                    if later {
                        newest = Some((held.project, row));
                    }
                }
            }
            let Some((project, row)) = newest else { break };
            before = Some((row.at, project, row.number));
            let (title, milestone, state) = match &row.facts {
                Some(facts) => {
                    let milestone = match &facts.milestone {
                        Some(milestone) => Some(milestone.title.clone()),
                        None => None,
                    };
                    let state = match &facts.ended {
                        Some(ended) if ended.done => DecisionTask::Done(Wall::from_nanos(ended.at)),
                        Some(ended) => DecisionTask::Ended(Wall::from_nanos(ended.at)),
                        None => DecisionTask::Live,
                    };
                    (Some(facts.title.clone()), milestone, state)
                }
                None => (None, None, DecisionTask::Unknown),
            };
            rows.push(DecisionLine {
                project,
                number: row.number,
                task: row.task,
                goal: row.goal,
                goal_title: row.goal_title.clone(),
                title,
                milestone,
                state,
                at: Wall::from_nanos(row.at),
                question: row.question.clone(),
                took: row.took.clone(),
                why: row.why.clone(),
                overturned: row.overturned || self.overturns.marked(project, row.number),
                reach: temper_protocol_reaches::reach_from(&row.reach),
            })
            .expect("seven shown decisions");
        }
        let mut rows = rows.into_boxed();
        rows.reverse();
        Some(Shown { showing, more, rows, expires })
    }
    /// A project's document, for a need's reason (`needs-why`).
    #[must_use]
    pub fn decisions(&self, project: u32) -> Document<'_> {
        for held in &self.decided.projects {
            if held.project != project {
                continue;
            }
            if let Some(refused) = held.too_large {
                return Document::TooLarge(refused);
            }
            return match (&held.document, held.handle) {
                (Some(document), _) => Document::Delivered(document),
                (None, Some(_)) => Document::Unknown,
                (None, None) => Document::Ended,
            };
        }
        Document::Unwatched
    }
}
pub(super) fn wanted(root: &dyn Root) -> List<u32> {
    let pages = root.pages();
    let mut wanted = List::with_capacity(u32::try_from(DECIDED_PROJECTS).expect("decision bound fits"));
    if !pages.watching {
        return wanted;
    }
    match pages.address {
        Address::Home { project } => {
            // Decisions and findings join Home's lists after the hello confirms the party.
            if pages.me(root.client()).is_none() {
                return wanted;
            }
            wanted.push(project).expect("one Home project");
        }
        Address::Talk { project, .. } | Address::Tell { project } => {
            wanted.push(project).expect("one Talk or Tell project");
        }
        Address::AllHome | Address::Inbox { .. } => {
            let project = if let Address::Inbox { filter } = pages.address { filter.project } else { None };
            if let Some(project) = project {
                wanted.push(project).expect("one filtered project");
            } else {
                if let Some(inbox) = &pages.inbox {
                    let project = match pages.needs.shown(inbox, root.forge().approvals()) {
                        Some(need) => need.project(),
                        None => None,
                    };
                    if let Some(project) = project {
                        wanted.push(project).expect("shown need first");
                    }
                }
                if let Some(me) = pages.me(root.client()) {
                    for row in &me.projects {
                        if usize::try_from(wanted.len()).expect("four projects") == DECIDED_PROJECTS {
                            break;
                        }
                        if !wanted.as_slice().contains(&row.project) {
                            wanted.push(row.project).expect("four projects");
                        }
                    }
                }
            }
        }
        Address::NewChat
        | Address::Team { .. }
        | Address::Chats { .. }
        | Address::Accounts
        | Address::Forges
        | Address::ConnectForge { .. }
        | Address::ConnectModel { .. }
        | Address::Welcome { .. }
        | Address::Chat { .. }
        | Address::Task { .. }
        | Address::Changes { .. }
        | Address::Settings { .. }
        | Address::Repositories { .. }
        | Address::Models { .. }
        | Address::Builders { .. }
        | Address::Role { .. }
        | Address::Rule { .. }
        | Address::Goals { .. }
        | Address::Waits { .. }
        | Address::Tasks { .. }
        | Address::Ask { .. }
        | Address::Work { .. }
        | Address::Told
        | Address::Remembered
        | Address::Members
        | Address::Limits
        | Address::Adopt { .. } => {}
    }
    wanted
}
/// Keep the watches for projects on the open page.
pub fn reconcile(root: &mut dyn Routing, env: &Env<Limits>) {
    let wanted = wanted(&*root);
    let more = match root.pages().me(root.client()) {
        Some(me) => me.projects.len() > wanted.len(),
        None => false,
    };
    let pages = root.pages_mut();
    if let Some(inbox) = &pages.inbox {
        pages.next = pages.next.max(inbox.next);
    }
    let mut requests = Queue::uncapped();
    let mut kept = List::with_capacity(u32::try_from(DECIDED_PROJECTS).expect("decision bound fits"));
    for held in core::mem::replace(
        &mut pages.decided.projects,
        List::with_capacity(u32::try_from(DECIDED_PROJECTS).expect("decision bound fits")),
    )
    .into_boxed()
    {
        if wanted.as_slice().contains(&held.project) {
            kept.push(held).expect("four projects");
        } else if let Some(handle) = held.handle {
            requests.push(jig_client::Event::Unwatch { handle });
        }
    }
    for project in wanted.into_boxed() {
        let mut present = false;
        for held in &kept {
            present |= held.project == project;
        }
        if present {
            continue;
        }
        let handle = if let Some(subject) = forge::decided::watch(project, &env.limits.forge) {
            let handle = Handle { asker: Owner::Pages.asker(), number: pages.next };
            pages.next = pages.next.checked_add(1).expect("page handles fit");
            requests.push(jig_client::Event::Watch { handle, subject });
            Some(handle)
        } else {
            None
        };
        kept.push(Watched { project, handle, document: None, too_large: None }).expect("four projects");
    }
    pages.decided.projects = kept;
    pages.decided.more = more;
    if let Some(inbox) = &mut pages.inbox {
        inbox.next = pages.next;
    }
    for _index in 0..requests.len() {
        let event = requests.pop().expect("bounded reconciliation queue");
        root.request(env, super::Request::Client(event));
    }
}
