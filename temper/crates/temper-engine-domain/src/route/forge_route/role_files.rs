//! Reconcile a project's standing roles against its home (temper/docs/design/domain/forge/role-files.md, 2–10).
use super::{Decision, Domain, Limits, forge, project_roster};
use crate::boundary::Work;
use alloc::boxed::Box;
use jig_domain_contract::{
    Connector,
    ops::{Act, Actor, Op, party},
    requests::ApplicationScope,
    settings::Template,
};
use jig_domain_core::{
    engine::application::{self, Facts, Read, StandingTask},
    people, tasks,
};
use skein_forge::api::Commit;
use skein_lib::{Decimal, Env, List, Map, ReplyTo, Set, Token, Wall, bytes};
use temper_engine_domain_translate::roles::{
    self, Change, Desired, MAX_ROLES, entry, live_phase, refusal_words, template,
};
pub use temper_engine_domain_translate::roles::{followers, has_files, path};
pub use temper_engine_domain_views::approvals::RoleAct;
use temper_protocol_temper_dir::RoleFile;

const ROLE_LABEL: u32 = 3;

type RoleKey = (u32, Box<[u8]>);

#[derive(Debug, Hash)]
pub(crate) struct State {
    pending: Map<Token, Pending>,
    refused: Map<RoleKey, RoleRefusal>,
}

impl State {
    pub(crate) fn new() -> Self {
        Self { pending: Map::uncapped(), refused: Map::uncapped() }
    }

    pub(crate) fn idle(&self) -> bool {
        self.pending.is_empty()
    }

    pub(crate) fn awaiting(&self, reply: Token) -> bool {
        self.pending.contains_key(&reply)
    }

    pub(crate) fn forget(&mut self, project: u32) {
        for name in self.refusal_names(project) {
            self.refused.remove(&(project, name));
        }
        // Outstanding replies still have to be consumed. An absent row ignores them.
    }

    fn refusal_names(&self, project: u32) -> Box<[Box<[u8]>]> {
        let mut names = List::uncapped();
        for ((number, name), _) in self.refused.range((project, Box::default())..) {
            if *number != project {
                break;
            }
            names.push(name.clone()).expect("bounded by saved entries and files");
        }
        names.into_boxed()
    }
}

#[derive(Debug, Hash)]
pub struct RoleRefusal {
    pub name: Box<[u8]>,
    pub act: RoleAct,
    pub commit: Commit,
    pub words: Box<[u8]>,
    pub revision: u64,
    pub since: Wall,
}

impl Domain {
    /// A task's role-file path, if the retained revision holds its entry.
    #[must_use]
    pub fn role_file_path(&self, project: u32, task: u64) -> Option<Box<[u8]>> {
        for role in &self.forge.temper_revision(project)?.roles {
            if role.task == task {
                return Some(path(&role.name));
            }
        }
        None
    }

    /// In-memory refusals for this project's role files, in name order.
    #[must_use]
    pub fn role_refusals(&self, project: u32) -> List<&RoleRefusal> {
        let mut refused = List::uncapped();
        for ((number, _), failure) in self.role_files.refused.range((project, Box::default())..) {
            if *number != project {
                break;
            }
            refused.push(failure).expect("bounded by saved entries and files");
        }
        refused
    }
}

/// A party cannot move an entry of the revision (role-files.md, 8).
pub(in crate::route) fn party_refusal(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    act: &Act,
) -> Option<people::Refusal> {
    let Actor::Party { sign_in, .. } = act.by else { return None };
    let ApplicationScope::Project(project) = act.scope else { return None };
    for op in &act.ops {
        let (Op::Amend { task, .. } | Op::Cancel { task, .. } | Op::Conclude { task }) = op else { continue };
        let Some(file) = domain.role_file_path(project, *task) else { continue };
        // Leave an unauthenticated or inaccessible project to jig, as for work roots.
        let frame = crate::route::page_reads::frame(domain, env, decision, sign_in).ok()?;
        if !crate::route::kinds::member(domain, env, decision, &frame, project) {
            return None;
        }
        let number = Decimal::of(*task);
        let words = bytes::concat(&[b"task ", number.as_bytes(), b" is the role ", &file, b": change the file"]);
        return Some(people::Refusal::Recipe { words });
    }
    None
}

const fn act(change: Change) -> RoleAct {
    match change {
        Change::Start { .. } => RoleAct::Start,
        Change::Amend { .. } | Change::TakeOver { .. } => RoleAct::Change,
        Change::Close { .. } => RoleAct::End,
    }
}

#[derive(Clone, Copy, Debug, Hash)]
struct Revision {
    project: u32,
    number: u64,
    commit: Commit,
}

#[derive(Debug, Hash)]
struct Pending {
    revision: Revision,
    name: Box<[u8]>,
    change: Change,
}

pub(crate) fn queue(domain: &mut Domain, project: u32, retry: bool) {
    if domain.opened && !domain.stopping && !domain.engine_settling {
        domain.work.push(Work::ReconcileRoles { project, retry });
    }
}

pub(crate) fn started(domain: &mut Domain) {
    let mut after = 0;
    while let Some(row) = domain.forge.next_temper_revision(after) {
        after = row.project;
        if !row.roles.is_empty() || has_files(row) {
            queue(domain, after, true);
        }
    }
}

pub(crate) fn compare(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, project: u32, retry: bool) {
    if domain.stopping || domain.engine_settling {
        return;
    }
    let forge::InForce::Revision(row) = domain.forge.temper_in_force(project) else { return };
    let Some(commit) = row.commit else { return };
    if row.roles.is_empty() && !has_files(row) && domain.role_files.refusal_names(project).is_empty() {
        return;
    }
    let revision = Revision { project, number: row.number, commit };
    let Some(desired) = roles::desired(row) else { return };
    let entries = row.roles.clone();
    forget_departed(domain, revision, &desired, &entries);
    let Facts::StandingTasks(live) = crate::route::application::facts(domain, env, Read::StandingTasks { project })
    else {
        unreachable!("standing tasks answer their own read")
    };
    let mut comparison =
        Comparison { revision, entries, live, retry, reserved: pending_tasks(&domain.role_files, project) };
    comparison.remove(domain, env, decision, &desired);
    comparison.apply(domain, env, &desired);
}

fn forget_departed(
    domain: &mut Domain,
    revision: Revision,
    desired: &Map<Box<[u8]>, Desired>,
    entries: &[forge::DotTemperRole],
) {
    for name in domain.role_files.refusal_names(revision.project) {
        let key = (revision.project, name);
        let failure = domain.role_files.refused.get(&key).expect("the refusal names itself");
        let holds = desired.contains_key(&key.1);
        let keep = match failure.act {
            RoleAct::Start | RoleAct::Change => holds,
            RoleAct::End => !holds && entry(entries, &key.1).is_some(),
        };
        if !keep {
            clear_refusal(domain, key);
        }
    }
}

struct Comparison {
    revision: Revision,
    entries: Box<[forge::DotTemperRole]>,
    live: Box<[StandingTask]>,
    retry: bool,
    reserved: Set<u64>,
}

impl Comparison {
    fn live(&self, task: u64, domain: &mut Domain, env: &Env<Limits>) -> bool {
        for role in &self.live {
            if role.task == task {
                return true;
            }
        }
        // A task already closing cannot be taken over, but isn't ended yet.
        task_context(domain, env, task).is_some()
    }

    fn allowed(&self, domain: &Domain, name: &[u8]) -> bool {
        for (_, pending) in &domain.role_files.pending {
            if pending.revision.project == self.revision.project && pending.name.as_ref() == name {
                return false;
            }
        }
        if !self.retry
            && let Some(failure) = domain.role_files.refused.get(&(self.revision.project, Box::from(name)))
            && failure.revision == self.revision.number
        {
            return false;
        }
        true
    }

    fn remove(
        &mut self,
        domain: &mut Domain,
        env: &Env<Limits>,
        decision: &mut Decision,
        desired: &Map<Box<[u8]>, Desired>,
    ) {
        let mut kept = List::with_capacity(MAX_ROLES);
        for role in &self.entries {
            if desired.contains_key(&role.name) || !self.allowed(domain, &role.name) {
                kept.push(role.clone()).expect("bounded role entries");
                continue;
            }
            if self.live(role.task, domain, env) {
                kept.push(role.clone()).expect("bounded role entries");
                let commit = forge::commit_text(&self.revision.commit);
                let reason =
                    bytes::concat(&[&path(&role.name), b" was removed at ", commit.get(..12).expect("full commit")]);
                let change = Change::Close { task: role.task };
                ask(
                    domain,
                    self.revision,
                    role.name.clone(),
                    change,
                    Op::Close { task: role.task, grace: None, reason },
                );
            } else {
                clear_refusal(domain, (self.revision.project, role.name.clone()));
            }
        }
        if kept.as_slice() != self.entries.as_ref() {
            self.entries = kept.into_boxed();
            save_roles(domain, env, decision, self.revision.project, self.entries.clone());
        }
    }

    fn apply(&mut self, domain: &mut Domain, env: &Env<Limits>, desired: &Map<Box<[u8]>, Desired>) {
        let mut slots = free_entries(domain, self.revision.project, self.entries.len());
        for (name, want) in desired {
            if !self.allowed(domain, name) {
                continue;
            }
            let stored = entry(&self.entries, name);
            let change = match stored {
                Some(role) if self.live(role.task, domain, env) => {
                    if role.file == want.digest {
                        clear_refusal(domain, (self.revision.project, name.clone()));
                        continue;
                    }
                    Change::Amend { task: role.task, file: want.digest }
                }
                Some(role) => Change::Start { file: want.digest, replacing: Some(role.task) },
                None if slots == 0 => continue, // Do not make a task with nowhere to write its answer.
                None => match self.take_over(&want.file.charter) {
                    Some(task) => Change::TakeOver { task, file: want.digest },
                    None => Change::Start { file: want.digest, replacing: None },
                },
            };
            match operation(domain, env, self.revision.project, change, &want.file) {
                Ok(op) => {
                    if stored.is_none() {
                        slots = slots.checked_sub(1).expect("new entries reserve a slot");
                    }
                    if let Change::TakeOver { task, .. } = change {
                        self.reserved.insert(task).expect("one task per pending role");
                    }
                    ask(domain, self.revision, name.clone(), change, op);
                }
                Err(words) => refuse(domain, self.revision, name.clone(), act(change), words, env.wall),
            }
        }
    }

    fn take_over(&self, charter: &[u8]) -> Option<u64> {
        if self.entries.is_empty() {
            for task in &self.live {
                if task.label == ROLE_LABEL
                    && task.charter.as_deref() == Some(charter)
                    && !self.reserved.contains(&task.task)
                {
                    return Some(task.task);
                }
            }
        }
        None
    }
}

fn pending_tasks(state: &State, project: u32) -> Set<u64> {
    let mut tasks = Set::with_capacity(MAX_ROLES);
    for (_, wait) in &state.pending {
        if wait.revision.project == project
            && let Change::TakeOver { task, .. } = wait.change
        {
            tasks.insert(task).expect("one reservation per role file");
        }
    }
    tasks
}

fn free_entries(domain: &Domain, project: u32, entries: usize) -> u32 {
    let mut room = MAX_ROLES.saturating_sub(u32::try_from(entries).expect("bounded role entries"));
    for (_, pending) in &domain.role_files.pending {
        if pending.revision.project == project
            && let Change::Start { replacing: None, .. } | Change::TakeOver { .. } = pending.change
        {
            room = room.saturating_sub(1);
        }
    }
    room
}

fn task_context(domain: &mut Domain, env: &Env<Limits>, task: u64) -> Option<Box<tasks::RunContext>> {
    let Facts::TaskContext(context) = crate::route::application::facts(domain, env, Read::TaskContext { task }) else {
        unreachable!("a task context answers its own read")
    };
    if let Some(context) = context
        && let tasks::EndedBy::Standing = context.ended_by
        && let tasks::Party::Person(_) = context.requester
        && live_phase(&context.phase)
    {
        return Some(context);
    }
    None
}

fn ask(domain: &mut Domain, revision: Revision, name: Box<[u8]>, change: Change, op: Op) {
    let key = roles::act_key(revision.project, revision.number, &name, change);
    let token = domain.playground_calls.next_reply("internal act reply sequence");
    domain.role_files.pending.insert(token, Pending { revision, name, change }).expect("one act per role");
    domain.work.push(Work::Engine(jig_domain_core::Event::Application(application::In::Act {
        act: Box::new(Act::one(
            Actor::Deployment {
                connector: Connector(domain.config.forge_connector),
                key,
                reply: Some(ReplyTo::new(token)),
            },
            ApplicationScope::Project(revision.project),
            op,
        )),
        carrying: None,
        models: Box::new([]),
    })));
}

pub(crate) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: Token,
    outcome: people::Outcome,
) {
    let Pending { revision, name, change } = domain.role_files.pending.remove(&reply).expect("pending role act");
    let project = revision.project;
    if domain.forge.temper_revision(project).is_none() {
        return;
    }
    let applied = roles::applied(change, &outcome, &name);
    if let Some(applied) = applied {
        let row = domain.forge.temper_revision(project).expect("revision checked");
        let mut entries = List::with_capacity(MAX_ROLES);
        for entry in &row.roles {
            if entry.name != name {
                entries.push(entry.clone()).expect("bounded old entries");
            }
        }
        if let Some(entry) = applied {
            entries.push(entry).expect("an act reserved room for its entry");
        }
        save_roles(domain, env, decision, project, entries.into_boxed());
        clear_refusal(domain, (project, name));
    } else {
        refuse(domain, revision, name, act(change), refusal_words(&outcome), env.wall);
    }
    queue(domain, project, false);
}

fn save_roles(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    entries: Box<[forge::DotTemperRole]>,
) {
    if let Some(row) = domain.forge.keep_temper_roles(project, entries) {
        super::save(
            decision,
            &env.limits,
            crate::Write::Save(crate::Record::Forge { row: Box::new(forge::Stored::DotTemperRevision(row)) }),
        );
        super::marked(domain, &forge::findings::findings_subjects(project));
    }
}

fn refuse(domain: &mut Domain, revision: Revision, name: Box<[u8]>, act: RoleAct, words: Box<[u8]>, now: Wall) {
    let key = (revision.project, name.clone());
    let since = match domain.role_files.refused.get(&key) {
        Some(held) if held.act == act => {
            if held.revision == revision.number && held.commit == revision.commit && held.words == words {
                return;
            }
            held.since
        }
        Some(_) | None => now,
    };
    let failed = RoleRefusal { name, act, commit: revision.commit, words, revision: revision.number, since };
    domain.role_files.refused.insert(key, failed).expect("bounded by role entries and files");
    super::marked(domain, &[crate::APPROVALS_SUBJECT]);
}

fn clear_refusal(domain: &mut Domain, key: RoleKey) {
    if domain.role_files.refused.remove(&key).is_some() {
        super::marked(domain, &[crate::APPROVALS_SUBJECT]);
    }
}

fn operation(
    domain: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    change: Change,
    file: &RoleFile,
) -> Result<Op, Box<[u8]>> {
    let templates = domain.work_settings.project_templates(project);
    let Some(template) = template(&templates) else { return Err(template_missing()) };
    let charter = Some(file.charter.clone());
    match change {
        Change::Start { .. } => {
            let Some(owner) = owner(domain, env, project) else { return Err(no_owner()) };
            let Some(member) = role_member(domain, env, project, owner, template, file) else {
                return Err(template_missing());
            };
            Ok(Op::MakeStanding { owner, name: Some(file.name.clone()), member: Box::new(member), charter })
        }
        Change::Amend { task, .. } | Change::TakeOver { task, .. } => {
            let Some(context) = task_context(domain, env, task) else { return Err(task_ended()) };
            Ok(Op::AmendStanding { task, charter, amendment: roles::amendment(&context, template, file) })
        }
        Change::Close { .. } => unreachable!("an absent file is closed without a template"),
    }
}

fn template_missing() -> Box<[u8]> {
    b"standing role template 7 is not offered".as_slice().into()
}
fn no_owner() -> Box<[u8]> {
    b"the project has no owner".as_slice().into()
}
fn task_ended() -> Box<[u8]> {
    b"the task has ended".as_slice().into()
}

fn owner(domain: &mut Domain, env: &Env<Limits>, project: u32) -> Option<u64> {
    let roster = project_roster(&mut domain.engine, env, Connector(domain.config.forge_connector), project)?;
    let mut owner = None;
    for member in &roster.members {
        if member.role == people::Role::Owner && member.number < owner.unwrap_or(u64::MAX) {
            owner = Some(member.number);
        }
    }
    owner
}

fn role_member(
    domain: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    owner: u64,
    template: &Template,
    file: &RoleFile,
) -> Option<party::Member> {
    let Facts::CreatingAuthority(authority) =
        crate::route::application::facts(domain, env, Read::CreatingAuthority { project, party: owner })
    else {
        unreachable!("creating authority answers its own read")
    };
    let charter = match template.executor {
        party::TemplateExecutor::Charter(number) => number,
        party::TemplateExecutor::Chosen => {
            let found =
                domain.work_settings.set(project, domain.work_settings.newest(project))?.named(&file.charter)?;
            domain.work_settings.charter_named(&found.settings)?
        }
    };
    roles::member(&*authority?, charter, template, file)
}
