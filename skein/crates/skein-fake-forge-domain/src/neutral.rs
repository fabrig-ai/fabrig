//! The forge kit's call vocabulary, served by the same domain as the raw face.
//!
//! Locate addresses repository zero; other calls address a live repository ID.
//! Drive the domain's deadlines with [`fire`] while neutral calls are pending,
//! then reclaim with [`Domain::reclaim`]. The two reply queues keep the two
//! vocabularies separate; webhooks still go to the raw queue.

mod actions;
mod contents;
mod items;

use alloc::boxed::Box;
use core::ops::Range;

use skein_forge::api::{self, Answer, Error, Op, Read, Repository, Write};
use skein_lib::bytes::copy_of;
use skein_lib::{Env, List, Queue, ReplyTo, Time, Writer, usize_of};

use crate::api as raw;
use crate::domain::{self, Mode};
use crate::{Config, Domain};

/// The projection limits, independent of the raw forge's storage and page size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    pub rows: u32,
    pub answer_bytes: u32,
    pub signatures: bool,
}

/// A world's binding for the neutral face of a forge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Face {
    pub forge: u16,
    pub bounds: Bounds,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Event {
    Call { reply_to: ReplyTo, user: u64, repository: Repository, op: Op },
}

#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    /// Terminal for a neutral call. Webhooks are not replies.
    Reply { to: ReplyTo, result: Result<Answer, Error> },
}

/// Takes one call. Routing and preparation refusals answer at once; a call
/// that reaches the forge shares raw admission, faults and latency.
pub fn step(domain: &mut Domain, env: &Env<Config>, face: &Face, event: Event, out: &mut Queue<Request>) {
    domain.read_clock(env);
    let Event::Call { reply_to, user, repository, op } = event;
    let (name, raw_op, view) = match prepare(domain, &env.limits, face, repository, op) {
        Ok(prepared) => prepared,
        Err(error) => {
            out.push(Request::Reply { to: reply_to, result: Err(error) });
            return;
        }
    };
    let projection = Projection { bounds: face.bounds, actor: user, repository: name.clone(), view };
    if let Some(to) = domain::call(domain, env, reply_to, user, &name, raw_op, Mode::Neutral(projection)) {
        out.push(Request::Reply { to, result: Err(Error::Unavailable) });
    }
}

/// Fires one due timer. Any webhook or raw completion goes to `raw_out`.
pub fn fire(domain: &mut Domain, env: &Env<Config>, out: &mut Queue<Request>, raw_out: &mut Queue<crate::Request>) {
    if let Some(reply) = domain::fire_alarm(domain, env, raw_out) {
        out.push(reply);
    }
}

fn prepare(
    domain: &Domain,
    config: &Config,
    face: &Face,
    repository: Repository,
    op: Op,
) -> Result<(Box<[u8]>, raw::Op, View), Error> {
    if repository.forge != face.forge {
        return Err(Error::Missing);
    }
    let op = match op {
        Op::Read(Read::Locate { owner, name }) => {
            if repository.repository != 0 {
                return Err(Error::Missing);
            }
            let name = locate_name(&owner, &name, config.limits.name_bytes)?;
            return Ok((name, raw::Op::Read(raw::Read::Locate), View::Metadata { page: 1 }));
        }
        op @ (Op::Read(_) | Op::Write(_)) => op,
    };
    let name = domain.repository_name(repository.repository).ok_or(Error::Missing)?;
    let (raw_op, view) = select(op, face.bounds, config)?;
    Ok((copy_of(name), raw_op, view))
}

fn locate_name(owner: &[u8], name: &[u8], limit: u32) -> Result<Box<[u8]>, Error> {
    let len = owner.len().saturating_add(name.len()).saturating_add(1);
    if len > usize_of(limit) {
        return Err(Error::TooLarge(api::Excess::unnamed()));
    }
    let mut path = Writer::new(len);
    path.put(owner).expect("owner fits the measured path");
    path.put(b"/").expect("separator fits the measured path");
    path.put(name).expect("name fits the measured path");
    Ok(path.finish())
}

#[derive(Debug)]
enum View {
    Metadata { page: u32 },
    Items(items::View),
    Contents(contents::View),
    Actions(actions::View),
}

fn select(op: Op, bounds: Bounds, config: &Config) -> Result<(raw::Op, View), Error> {
    let (read, page) = match op {
        Op::Read(Read::Locate { .. }) => unreachable!("locate is addressed by name"),
        Op::Read(Read::Protection { branch }) => (raw::Read::Protection { branch }, 1),
        Op::Read(Read::Settings) => (raw::Read::Settings, 1),
        Op::Read(Read::Permission { user }) => (raw::Read::Permission { user }, 1),
        Op::Read(Read::Collaborators { page }) => (raw::Read::Collaborators, page),
        op @ (Op::Read(
            Read::Items { .. }
            | Read::Item { .. }
            | Read::Pull { .. }
            | Read::PullFor { .. }
            | Read::Reviews { .. }
            | Read::Remarks { .. }
            | Read::Statuses { .. },
        )
        | Op::Write(
            Write::CreateIssue { .. }
            | Write::OpenPull { .. }
            | Write::Post { .. }
            | Write::Review { .. }
            | Write::Edit { .. }
            | Write::SetReviewers { .. }
            | Write::Close { .. }
            | Write::Reopen { .. }
            | Write::Merge { .. }
            | Write::Update { .. }
            | Write::Status { .. },
        )) => {
            let (op, view) = items::prepare(op, bounds, config)?;
            return Ok((op, View::Items(view)));
        }
        op @ (Op::Read(
            Read::Branch { .. }
            | Read::Ref { .. }
            | Read::Branches { .. }
            | Read::PullFiles { .. }
            | Read::Compare { .. }
            | Read::File { .. }
            | Read::Tree { .. }
            | Read::History { .. }
            | Read::Commits { .. },
        )
        | Op::Write(Write::CreateBranch { .. } | Write::DeleteBranch { .. })) => {
            let (op, view) = contents::prepare(op, bounds, config)?;
            return Ok((op, View::Contents(view)));
        }
        op @ (Op::Read(
            Read::Checks { .. }
            | Read::Job { .. }
            | Read::JobState { .. }
            | Read::Runs { .. }
            | Read::Run { .. }
            | Read::Artifact { .. },
        )
        | Op::Write(Write::Dispatch { .. } | Write::Rerun { .. })) => {
            let (op, view) = actions::prepare(op, bounds, config)?;
            return Ok((op, View::Actions(view)));
        }
    };
    Ok((raw::Op::Read(read), View::Metadata { page }))
}

/// Only projection metadata can outlive preparation; execution owns the raw operation.
#[derive(Debug)]
pub(crate) struct Projection {
    bounds: Bounds,
    actor: u64,
    repository: Box<[u8]>,
    view: View,
}

impl Projection {
    pub(crate) fn run_rows(&self) -> Option<u32> {
        match &self.view {
            View::Actions(actions::View::Runs) => Some(self.bounds.rows),
            View::Metadata { .. }
            | View::Items(_)
            | View::Contents(_)
            | View::Actions(
                actions::View::Checks { .. }
                | actions::View::Job { .. }
                | actions::View::JobState { .. }
                | actions::View::Run
                | actions::View::Artifact { .. }
                | actions::View::Done,
            ) => None,
        }
    }

    pub(crate) fn answer(
        self,
        domain: &Domain,
        config: &Config,
        result: Result<raw::Answer, raw::Error>,
    ) -> Result<Answer, Error> {
        let answer = match result {
            Ok(answer) => answer,
            // Raw rate windows use the current forge time without the
            // saved floor that keeps repository timestamps monotonic.
            Err(refused) => return Err(error(&refused, crate::time(config, domain.now))),
        };
        let Self { bounds, actor, repository, view } = self;
        match view {
            View::Metadata { page } => metadata(answer, page, actor, bounds),
            View::Items(view) => items::answer(view, answer, bounds, actor, &repository, domain, config),
            View::Contents(view) => contents::answer(view, answer, bounds, actor, &repository, domain, config),
            View::Actions(view) => actions::answer(view, answer, bounds, actor, &repository, domain, config),
        }
    }
}

fn metadata(answer: raw::Answer, page: u32, actor: u64, bounds: Bounds) -> Result<Answer, Error> {
    match answer {
        raw::Answer::Located { id } => Ok(Answer::Located { repository: id }),
        raw::Answer::Settings(s) => Ok(Answer::Settings(api::Settings {
            default_branch: s.default,
            merge: s.merge,
            rebase: s.rebase,
            squash: s.squash,
        })),
        raw::Answer::Protection(rule) => Ok(Answer::Protection(protection(rule, actor, bounds.signatures))),
        raw::Answer::Permission(p) => Ok(Answer::Permission(api::UserPermission {
            user: p.user,
            login: p.login,
            permission: permission(p.permission),
        })),
        raw::Answer::Collaborators(rows) => Ok(collaborators(&rows, page, bounds.rows)),
        raw::Answer::Copied { .. }
        | raw::Answer::Artifacts(_)
        | raw::Answer::Artifact { .. }
        | raw::Answer::Commits { .. }
        | raw::Answer::Items { .. }
        | raw::Answer::Item { .. }
        | raw::Answer::Pull(_)
        | raw::Answer::Pulls(_)
        | raw::Answer::Comments(_)
        | raw::Answer::Runs(_)
        | raw::Answer::Run(_)
        | raw::Answer::Jobs(_)
        | raw::Answer::Job { .. }
        | raw::Answer::PullFiles { .. }
        | raw::Answer::Comparison { .. }
        | raw::Answer::Checks(_)
        | raw::Answer::Statuses(_)
        | raw::Answer::Comment { .. }
        | raw::Answer::Dependencies(_)
        | raw::Answer::Labels(_)
        | raw::Answer::Commit(_)
        | raw::Answer::Tree(_)
        | raw::Answer::GitTree { .. }
        | raw::Answer::File(_)
        | raw::Answer::Directory(_)
        | raw::Answer::Pages { .. }
        | raw::Answer::Page(_)
        | raw::Answer::Created(_)
        | raw::Answer::Commented(_)
        | raw::Answer::Reviewed(_)
        | raw::Answer::Merged(_)
        | raw::Answer::Revision(_)
        | raw::Answer::Done
        | raw::Answer::Cloned { .. }
        | raw::Answer::Pushed(_)
        | raw::Answer::Branch(_)
        | raw::Answer::PushNew { .. } => Err(Error::InvalidAnswer),
    }
}

fn protection(rule: Option<raw::Protection>, actor: u64, signatures: bool) -> Option<api::Protection> {
    let rule = rule?;
    Some(api::Protection {
        queue: rule.queue,
        signatures,
        linear: rule.linear,
        code_owners: rule.code_owners,
        bypass: if rule.bypassing_users.contains(&actor) { api::Bypass::Always } else { api::Bypass::Never },
        branch: rule.branch,
        contexts: rule.contexts,
        approvals: rule.approvals,
        dismiss_stale: rule.dismiss_stale,
    })
}

fn collaborators(rows: &[raw::Collaborator], page: u32, limit: u32) -> Answer {
    let range = page_range(rows.len(), page, limit);
    let more = range.end < rows.len();
    let mut collaborators = List::with_capacity(limit);
    for row in rows.get(range).expect("page within the snapshot") {
        let projected = api::Collaborator { user: row.user, permission: permission(row.permission) };
        collaborators.push(projected).expect("page capacity");
    }
    Answer::Collaborators { collaborators: collaborators.into_boxed(), more }
}

fn page_range(length: usize, page: u32, rows: u32) -> Range<usize> {
    let rows = usize_of(rows);
    let start = usize_of(page.saturating_sub(1)).saturating_mul(rows).min(length);
    start..start.saturating_add(rows).min(length)
}

fn permission(permission: raw::Permission) -> api::Permission {
    match permission {
        raw::Permission::None => api::Permission::None,
        raw::Permission::Read => api::Permission::Read,
        raw::Permission::Write => api::Permission::Write,
        raw::Permission::Admin => api::Permission::Admin,
    }
}

fn error(error: &raw::Error, now: Time) -> Error {
    match error {
        raw::Error::Unavailable | raw::Error::Unreachable => Error::Unavailable,
        raw::Error::Timeout => Error::Timeout,
        raw::Error::RateLimited { reset } => Error::RateLimited { after: reset.saturating_since(now) },
        raw::Error::Forbidden => Error::Forbidden,
        raw::Error::Missing(raw::What::Job) => Error::MissingJob,
        raw::Error::Missing(
            raw::What::Repository
            | raw::What::Item
            | raw::What::Pull
            | raw::What::Comment
            | raw::What::Label
            | raw::What::Branch
            | raw::What::Commit
            | raw::What::File
            | raw::What::Page
            | raw::What::Review
            | raw::What::App
            | raw::What::Installation
            | raw::What::Account,
        ) => Error::Missing,
        raw::Error::TooLarge => Error::TooLarge(api::Excess::unnamed()),
        raw::Error::Full => Error::Full,
        raw::Error::Exists => Error::Exists,
        raw::Error::Circular | raw::Error::Refused | raw::Error::Workflows { .. } => Error::Refused,
        raw::Error::NothingToMerge => Error::NothingToMerge,
        raw::Error::Empty => Error::Empty,
        raw::Error::Closed => Error::Closed,
        raw::Error::Stale => Error::Stale,
        raw::Error::Conflict => Error::Conflict,
        raw::Error::Protected => Error::Protected,
        raw::Error::AlreadyQueued(_) => unreachable!("the neutral face does not enqueue"),
    }
}
