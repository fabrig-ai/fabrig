//! Project landings, sittings and briefs (temper/docs/design/domain/forge/attention.md, 2, 3).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use crate::{Answered, Domain, Key, Limits, Request, Stored, changes_subject};
use alloc::boxed::Box;
use skein_forge::api::Repository;
use skein_lib::{Duration, Env, List, Queue, Set, Token, Wall};
pub use temper_engine_domain_forge_vocabulary::status::*;

mod words;

pub(crate) fn landed(d: &mut Domain, now: Wall, repository: Repository, counts_main: bool, out: &mut Queue<Request>) {
    let Some(adopted) = d.repositories.get(&repository) else { return };
    let project = adopted.project;
    if !d.project_facts.contains_key(&project) && d.project_facts.len() == d.project_facts.capacity() {
        return;
    }
    let mut row = match d.project_facts.remove(&project) {
        Some(row) => row,
        None => empty_facts(project, now),
    };
    row.landed = row.landed.checked_add(1).expect("project landing count fits u64");
    row.last_landed = now;
    if counts_main {
        row.main = row.main.checked_add(1).expect("project main landing count fits u64");
        row.last_main = now;
        let mut walls = recent_walls(&row.recent_main, now);
        if walls.room() == 0 {
            let _oldest = walls.pop();
        }
        walls.push(now);
        row.recent_main = walls.into_boxed();
    }
    out.push(Request::Save { record: Stored::ProjectFacts(row.clone()), release: None, read_afresh: None });
    out.push(Request::Marked { tasks: Box::new([status_subject(project)]) });
    d.project_facts.insert(project, row).expect("project facts room checked");
}

fn empty_facts(project: u32, now: Wall) -> ProjectFacts {
    ProjectFacts { project, landed: 0, last_landed: now, main: 0, last_main: Wall::EPOCH, recent_main: Box::default() }
}

fn at_least(now: Wall, then: Wall, span: Duration) -> bool {
    match now.as_nanos().checked_sub(then.as_nanos()) {
        Some(age) => age >= span.as_nanos(),
        None => false,
    }
}

fn recent_walls(walls: &[Wall], now: Wall) -> Queue<Wall> {
    let mut recent = Queue::with_capacity(u32::try_from(RECENT_MAIN).expect("landing wall bound fits u32"));
    for wall in walls {
        if !at_least(now, *wall, RECENT_SPAN) {
            recent.push(*wall);
        }
    }
    recent
}

#[expect(clippy::too_many_arguments, reason = "the admitted look and its caller travel together")]
pub(crate) fn looked(
    d: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    token: Token,
    party: u64,
    project: u32,
    act: LookAct,
    out: &mut Queue<Request>,
) {
    let key = (party, project);
    if !d.looked.contains_key(&key) && d.looked.len() == d.looked.capacity() {
        d.connect.answer(request, token, Answered::Looked(LookedAnswer::TooLarge), out);
        return;
    }
    let (landed, main) = match d.project_facts.get(&project) {
        Some(row) => (row.landed, row.main),
        None => (0, 0),
    };
    let now = env.wall;
    let mut sitting = false;
    let mut row = match d.looked.remove(&key) {
        Some(mut row) => {
            if at_least(now, row.latest, env.limits.sitting) {
                sitting = true;
                row.previous = Some(row.latest);
                row.seen = row.next_seen;
                row.seen_main = row.next_seen_main;
            }
            row
        }
        None => Looked {
            party,
            project,
            previous: None,
            latest: now,
            seen: landed,
            next_seen: landed,
            seen_main: main,
            next_seen_main: main,
            read: None,
            read_main: 0,
        },
    };
    row.latest = now;
    row.next_seen = landed;
    row.next_seen_main = main;
    let refresh = match act {
        LookAct::Look => false,
        LookAct::Read => {
            row.read = Some(now);
            row.read_main = main;
            false
        }
        LookAct::Refresh => match row.read {
            Some(read) => {
                row.previous = Some(read);
                row.seen_main = row.read_main;
                true
            }
            None => false,
        },
    };
    out.push(Request::Save { record: Stored::Looked(row.clone()), release: None, read_afresh: None });
    out.push(Request::Marked { tasks: Box::new([status_subject(project)]) });
    d.looked.insert(key, row).expect("looked room checked");
    if sitting || refresh {
        ask_run(d, env, party, project, refresh, out);
    }
    d.connect.answer(request, token, Answered::Looked(LookedAnswer::Looked), out);
}

pub(crate) fn erase_project(d: &mut Domain, project: u32, out: &mut Queue<Request>) {
    let mut changed = d.project_facts.remove(&project).is_some();
    if changed {
        out.push(Request::Erase { key: Key::ProjectFacts { project } });
    }
    let mut erases = List::with_capacity(d.looked.len());
    for ((party, held), _) in &d.looked {
        if *held == project {
            erases.push(*party).expect("bounded looked rows");
        }
    }
    for party in erases.into_boxed() {
        d.looked.remove(&(party, project));
        out.push(Request::Erase { key: Key::Looked { party, project } });
        changed = true;
    }
    let mut erases = List::with_capacity(d.person_briefs.len());
    for ((party, held), _) in &d.person_briefs {
        if *held == project {
            erases.push(*party).expect("bounded person briefs");
        }
    }
    for party in erases.into_boxed() {
        d.person_briefs.remove(&(party, project));
        out.push(Request::Erase { key: Key::PersonBrief { party, project } });
        changed = true;
    }
    if changed {
        out.push(Request::Marked { tasks: Box::new([status_subject(project)]) });
    }
}

/// Derived at decision boundaries, beside the durable project landing facts
/// (temper/docs/design/client/forge/records.md, 11).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) struct QueueStatus {
    queued: u32,
    red: bool,
}

pub(crate) fn recount_marked(d: &mut Domain, limits: &Limits, before: u32, out: &mut Queue<Request>) {
    let mut projects = Set::with_capacity(u32::MAX);
    for request in out.iter().skip(skein_lib::usize_of(before)) {
        if let Request::Marked { tasks } = request {
            for subject in tasks {
                if let Ok(project) = u32::try_from(*subject ^ changes_subject(0)) {
                    projects.insert(project).expect("project subjects fit u32");
                }
            }
        }
    }
    for project in &projects {
        recount(d, *project, limits, out);
    }
}

pub(crate) fn rebuild_queues(d: &mut Domain, limits: &Limits, out: &mut Queue<Request>) {
    let mut projects = Set::with_capacity(d.repositories.capacity());
    for (_, repository) in &d.repositories {
        projects.insert(repository.project).expect("one project per repository");
    }
    for project in &projects {
        recount(d, *project, limits, out);
    }
}

fn recount(d: &mut Domain, project: u32, limits: &Limits, out: &mut Queue<Request>) {
    if refresh_queue(d, project, limits) {
        out.push(Request::Marked { tasks: Box::new([status_subject(project)]) });
    }
}

pub(crate) fn refresh_queue(d: &mut Domain, project: u32, limits: &Limits) -> bool {
    let Some(queued) = d.queued_count(project, limits) else { return false };
    let red = if let Some(home) = status_home(d, project) { d.branch_red(home.provider, &home.landing) } else { false };
    let next = QueueStatus { queued, red };
    let empty = QueueStatus { queued: 0, red: false };
    if d.queue_status.get(&project).copied().unwrap_or(empty) == next {
        return false;
    }
    if next == empty {
        d.queue_status.remove(&project);
    } else {
        d.queue_status.insert(project, next).expect("derived from the adopted repositories");
    }
    true
}

impl Domain {
    pub(crate) fn status_view(&self, project: u32, party: u64, now: Wall, limits: &Limits) -> StatusView {
        let mut view = StatusView {
            project,
            landed: 0,
            last_landed: None,
            brief: None,
            unpaid: false,
            previous: None,
            seen: 0,
            queued: match self.queue_status.get(&project) {
                Some(status) => status.queued,
                None => 0,
            },
            red: false,
            branch: Box::default(),
            main: 0,
            last_main: None,
            seen_main: 0,
            read: None,
            read_main: 0,
            writing: false,
            recent_main: Box::default(),
        };
        if let Some(row) = self.project_facts.get(&project) {
            view.landed = row.landed;
            view.last_landed = if row.landed == 0 { None } else { Some(row.last_landed) };
            view.main = row.main;
            view.last_main = if row.main == 0 { None } else { Some(row.last_main) };
            view.recent_main = recent_walls(&row.recent_main, now).into_boxed();
        }
        if let Some(row) = self.person_briefs.get(&(party, project)) {
            view.brief.clone_from(&row.brief);
            view.unpaid = row.unpaid.is_some();
            if let Some(run) = &row.running {
                view.writing = !at_least(now, run.since, HOUR);
            }
        }
        view.seen = view.landed;
        view.seen_main = view.main;
        if let Some(row) = self.looked.get(&(party, project)) {
            if at_least(now, row.latest, limits.sitting) {
                view.previous = Some(row.latest);
                view.seen = row.next_seen;
                view.seen_main = row.next_seen_main;
            } else {
                view.previous = row.previous;
                view.seen = row.seen;
                view.seen_main = row.seen_main;
            }
            view.read = row.read;
            view.read_main = row.read_main;
        }
        if let Some(home) = status_home(self, project) {
            view.branch.clone_from(&home.landing);
            view.red = self.branch_red(home.provider, &view.branch);
        }
        view
    }
}

#[expect(clippy::manual_find, reason = "the foundation requires an explicit search")]
fn status_home(d: &Domain, project: u32) -> Option<&crate::Repository> {
    for (_, repository) in &d.repositories {
        if repository.project == project && repository.home {
            return Some(repository);
        }
    }
    None
}

// A brief and a stuck run each get an hour (temper/docs/design/domain/forge/attention.md, 3).
const HOUR: Duration = Duration::from_secs(3600);

fn old(now: Wall, then: Wall) -> bool {
    match now.as_nanos().checked_sub(then.as_nanos()) {
        Some(age) => age > HOUR.as_nanos(),
        None => false,
    }
}
fn save(row: &PersonBrief, out: &mut Queue<Request>) {
    out.push(Request::Save { record: Stored::PersonBrief(row.clone()), release: None, read_afresh: None });
}
fn ask_run(
    d: &mut Domain,
    env: &Env<Limits>,
    party: u64,
    project: u32,
    waive_brief_hour: bool,
    out: &mut Queue<Request>,
) {
    let (findings, mark) = words::findings(d, project);
    if !d.project_facts.contains_key(&project) {
        if mark.is_none() || d.project_facts.len() == d.project_facts.capacity() {
            return;
        }
        let row = empty_facts(project, env.wall);
        out.push(Request::Save { record: Stored::ProjectFacts(row.clone()), release: None, read_afresh: None });
        out.push(Request::Marked { tasks: Box::new([status_subject(project)]) });
        d.project_facts.insert(project, row).expect("project facts room checked");
    }
    let facts = d.project_facts.get(&project).expect("held facts");
    let key = (party, project);
    if !d.person_briefs.contains_key(&key) && d.person_briefs.len() == d.person_briefs.capacity() {
        return;
    }
    let mut row = d.person_briefs.get(&key).cloned().unwrap_or(PersonBrief {
        party,
        project,
        brief: None,
        running: None,
        unpaid: None,
    });
    let covered = match &row.brief {
        Some(brief) => brief.main,
        None => 0,
    };
    let previous = match &row.brief {
        Some(brief) => brief.findings,
        None => None,
    };
    let fresh = facts.main > covered;
    let changed = mark != previous;
    if !fresh && !changed {
        return;
    }
    if !waive_brief_hour
        && let Some(brief) = &row.brief
        && !old(env.wall, brief.at)
    {
        return;
    }
    if let Some(running) = &row.running
        && !old(env.wall, running.since)
    {
        return;
    }
    let since = match &row.brief {
        Some(brief) => brief.at,
        None => Wall::EPOCH,
    };
    let (words, signers) = words::specification(d, facts, row.brief.as_ref(), since, env.wall);
    row.running =
        Some(StatusRunning { task: None, landed: facts.landed, since: env.wall, findings: mark, main: facts.main });
    save(&row, out);
    d.person_briefs.insert(key, row).expect("person brief room checked");
    out.push(Request::Marked { tasks: Box::new([status_subject(project)]) });
    out.push(Request::StatusRun { project, party, since, words, findings, signers });
}

pub(crate) fn task(d: &mut Domain, now: Wall, party: u64, project: u32, task: Option<u64>, out: &mut Queue<Request>) {
    let Some(row) = d.person_briefs.get_mut(&(party, project)) else { return };
    let Some(running) = &mut row.running else { return };
    match task {
        Some(task) => running.task = Some(task),
        None => {
            row.running = None;
            row.unpaid = Some(now);
        }
    }
    save(row, out);
    out.push(Request::Marked { tasks: Box::new([status_subject(project)]) });
}

pub(crate) fn heard(d: &mut Domain, now: Wall, task: u64, report: Option<Box<[u8]>>, out: &mut Queue<Request>) {
    if let Some(owner) = d.status_owner(task) {
        let row = d.person_briefs.get_mut(&owner).expect("named status owner");
        let running = row.running.as_ref().expect("named run");
        if !old(now, running.since)
            && let Some(report) = &report
        {
            let (first, _) = status_paragraphs(report);
            if !first.is_empty() {
                row.brief = Some(Brief {
                    points: Box::new([crate::text::fit(first, BRIEF_POINT_BYTES, b"...")]),
                    purposes: Box::default(),
                    at: now,
                    landed: running.landed,
                    findings: running.findings,
                    main: running.main,
                });
            }
        }
        row.running = None;
        row.unpaid = None;
        save(row, out);
        out.push(Request::Marked { tasks: Box::new([status_subject(row.project)]) });
    }
}

impl Domain {
    /// The party and project whose current status run names this task (temper/docs/design/domain/forge/attention.md, 3).
    #[must_use]
    pub fn status_owner(&self, task: u64) -> Option<(u64, u32)> {
        for (owner, row) in &self.person_briefs {
            if let Some(running) = &row.running
                && running.task == Some(task)
            {
                return Some(*owner);
            }
        }
        None
    }
}
