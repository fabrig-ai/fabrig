//! Project landings, sittings and briefs (temper/docs/design/domain/forge/attention.md, 2,
//! temper/docs/design/domain/forge/status-agent.md, 1 and 2).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use crate::{Answered, Domain, Key, Limits, Request, Stored, changes_subject};
use alloc::boxed::Box;
use skein_forge::api::Repository;
use skein_lib::{Duration, Env, List, Queue, Set, Token, Wall};
pub use temper_engine_domain_forge_vocabulary::status::*;

mod report;
pub use report::brief_from_report;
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
    record_project_landing(&mut row, now, counts_main);
    out.push(Request::Save { record: Stored::ProjectFacts(row.clone()), release: None, read_afresh: None });
    out.push(Request::Marked { tasks: Box::new([status_subject(project)]) });
    d.project_facts.insert(project, row).expect("project facts room checked");
}

/// Advance only the durable facts a landing moves, in landing order.
pub fn record_project_landing(row: &mut ProjectFacts, now: Wall, counts_main: bool) {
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
            brief_deferred: Some(false),
        },
    };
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
    let check = if !d.status_agent(project) {
        row.brief_deferred = Some(false);
        false
    } else if sitting || refresh {
        true
    } else {
        // A legacy decision uses the counts at the stored latest look, not this look.
        let pending = deferred(d, &row, now, env.limits.sitting);
        row.brief_deferred = Some(pending);
        act != LookAct::Read && pending && brief_due(d, key, now)
    };
    let attempt = if check {
        let (findings, mark) = words::findings(d, project);
        let decision = run_decision(d, key, now, refresh, mark);
        row.brief_deferred = Some(decision.is_deferred());
        Some((decision, findings, mark))
    } else {
        None
    };
    row.latest = now;
    row.next_seen = landed;
    row.next_seen_main = main;
    out.push(Request::Save { record: Stored::Looked(row.clone()), release: None, read_afresh: None });
    out.push(Request::Marked { tasks: Box::new([status_subject(project)]) });
    d.looked.insert(key, row).expect("looked room checked");
    if let Some((decision, findings, mark)) = attempt {
        if mark.is_some()
            && !d.project_facts.contains_key(&project)
            && d.project_facts.len() < d.project_facts.capacity()
        {
            let row = empty_facts(project, now);
            out.push(Request::Save { record: Stored::ProjectFacts(row.clone()), release: None, read_afresh: None });
            out.push(Request::Marked { tasks: Box::new([status_subject(project)]) });
            d.project_facts.insert(project, row).expect("project facts room checked");
        }
        match decision {
            RunDecision::Start => ask_run(d, key, now, findings, mark, out),
            RunDecision::Skip | RunDecision::Defer => {}
        }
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
/// (temper/docs/design/client/forge/records-status.md, 1).
#[derive(Debug, Hash)]
pub(crate) struct QueueStatus {
    queued: u32,
    red: bool,
    pub(crate) home: HomeQueue,
}

/// The uncut home queue's changes, and changes currently resolving outside it.
pub(crate) type HomeQueue = skein_lib::Map<u64, temper_client_protocol_wire::v1::GoalClosing>;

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
    if refresh_queue(d, project, limits, out) {
        out.push(Request::Marked { tasks: Box::new([status_subject(project)]) });
    }
}

pub(crate) fn refresh_queue(d: &mut Domain, project: u32, limits: &Limits, out: &mut Queue<Request>) -> bool {
    let Some((queued, home)) = d.queue_facts(project, limits) else { return false };
    let red = if let Some(home) = status_home(d, project) { d.branch_red(home.provider, &home.landing) } else { false };
    let before = d.queue_status.get(&project);
    let (old_count, old_red) = match before {
        Some(before) => (before.queued, before.red),
        None => (0, false),
    };
    let status_changed = (old_count, old_red) != (queued, red);
    let old_home = match before {
        Some(before) => Some(&before.home),
        None => None,
    };
    let home_changed = match old_home {
        Some(old) => !old.iter().eq(home.iter()),
        None => !home.is_empty(),
    };
    if home_changed {
        crate::closer::home_queue_changed(d, old_home, &home, out);
    }
    if queued == 0 && !red && home.is_empty() {
        d.queue_status.remove(&project);
    } else if status_changed || home_changed {
        d.queue_status
            .insert(project, QueueStatus { queued, red, home })
            .expect("derived from the adopted repositories");
    }
    status_changed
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
            writing_since: None,
            brief_deferred: false,
            status_agent: self.status_agent(project),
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
            if view.status_agent
                && let Some(run) = &row.running
                && !at_least(now, run.since, HOUR)
            {
                view.writing_since = Some(run.since);
            }
        }
        view.writing = view.writing_since.is_some();
        view.seen = view.landed;
        view.seen_main = view.main;
        if let Some(row) = self.looked.get(&(party, project)) {
            if at_least(now, row.latest, limits.sitting) {
                view.previous = Some(row.latest);
                view.seen = row.next_seen;
                view.seen_main = row.next_seen_main;
                let key = (party, project);
                if view.status_agent && !brief_due(self, key, now) {
                    let (_, mark) = words::findings(self, project);
                    view.brief_deferred = run_decision(self, key, now, false, mark).is_deferred();
                }
            } else {
                view.previous = row.previous;
                view.seen = row.seen;
                view.seen_main = row.seen_main;
                view.brief_deferred = view.status_agent && deferred(self, row, now, limits.sitting);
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

// A brief and a stuck run each get an hour (temper/docs/design/domain/forge/status-agent.md, 1).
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
enum RunDecision {
    Skip,
    Defer,
    Start,
}

impl RunDecision {
    const fn is_deferred(&self) -> bool {
        match self {
            Self::Defer => true,
            Self::Skip | Self::Start => false,
        }
    }
}

fn brief_due(d: &Domain, key: (u64, u32), now: Wall) -> bool {
    if let Some(row) = d.person_briefs.get(&key)
        && let Some(brief) = &row.brief
    {
        old(now, brief.at)
    } else {
        true
    }
}

fn run_decision(d: &Domain, key: (u64, u32), now: Wall, waive_brief_hour: bool, mark: Option<[u8; 32]>) -> RunDecision {
    let (_, project) = key;
    let person = d.person_briefs.get(&key);
    let (covered, previous) = if let Some(person) = person {
        if let Some(run) = &person.running
            && !old(now, run.since)
        {
            return RunDecision::Skip;
        }
        match &person.brief {
            Some(brief) => (brief.main, brief.findings),
            None => (0, None),
        }
    } else {
        if d.person_briefs.len() == d.person_briefs.capacity() {
            return RunDecision::Skip;
        }
        (0, None)
    };
    let main = match d.project_facts.get(&project) {
        Some(facts) => facts.main,
        None if mark.is_some() && d.project_facts.len() < d.project_facts.capacity() => 0,
        None => return RunDecision::Skip,
    };
    if main <= covered && mark == previous {
        RunDecision::Skip
    } else if !waive_brief_hour && !brief_due(d, key, now) {
        RunDecision::Defer
    } else {
        RunDecision::Start
    }
}

fn deferred(d: &Domain, row: &Looked, now: Wall, sitting: Duration) -> bool {
    if let Some(pending) = row.brief_deferred {
        return pending;
    }
    let Some(previous) = row.previous else { return false };
    let Some(person) = d.person_briefs.get(&(row.party, row.project)) else { return false };
    let Some(brief) = &person.brief else { return false };
    if brief.at > previous || brief.main > row.seen_main {
        return false;
    }
    // The earliest normal boundary is one sitting after the preceding look.
    if !at_least(row.latest, previous, sitting) {
        return false;
    }
    let boundary =
        Wall::from_nanos(previous.as_nanos().checked_add(sitting.as_nanos()).expect("boundary at or before latest"));
    if old(boundary, brief.at) {
        return false;
    }
    if let Some(run) = &person.running
        && (!old(now, run.since) || run.since > previous)
    {
        return false;
    }
    if person.unpaid > Some(previous) {
        return false;
    }
    row.next_seen_main > brief.main || words::findings(d, row.project).1 != brief.findings
}

fn ask_run(
    d: &mut Domain,
    key: (u64, u32),
    now: Wall,
    findings: Box<[u8]>,
    mark: Option<[u8; 32]>,
    out: &mut Queue<Request>,
) {
    let (party, project) = key;
    let facts = d.project_facts.get(&project).expect("held facts");
    let mut row = d.person_briefs.remove(&key).unwrap_or(PersonBrief {
        party,
        project,
        brief: None,
        running: None,
        unpaid: None,
    });
    let since = match &row.brief {
        Some(brief) => brief.at,
        None => Wall::EPOCH,
    };
    let (words, signers) = words::specification(d, facts, row.brief.as_ref(), since, now);
    row.running =
        Some(StatusRunning { task: None, landed: facts.landed, since: now, findings: mark, main: facts.main });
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
            && let Some(report) = report
            && let Some(brief) = brief_from_report(&report, now, running.landed, running.main, running.findings)
        {
            row.brief = Some(brief);
        }
        row.running = None;
        row.unpaid = None;
        save(row, out);
        out.push(Request::Marked { tasks: Box::new([status_subject(row.project)]) });
    }
}

impl Domain {
    /// The landing totals used by the ordinary status run.
    #[must_use]
    pub fn project_landing_totals(&self, project: u32) -> (u64, u64) {
        match self.project_facts.get(&project) {
            Some(facts) => (facts.landed, facts.main),
            None => (0, 0),
        }
    }

    /// The same person's row that supplies Home's brief.
    #[must_use]
    pub fn person_brief(&self, party: u64, project: u32) -> Option<&PersonBrief> {
        self.person_briefs.get(&(party, project))
    }

    /// The party and project whose current status run names this task (temper/docs/design/domain/forge/status-agent.md, 1).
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
