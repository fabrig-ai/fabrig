//! The follow's own waits (temper/docs/design/domain/forge/waits.md, 12).
use crate::domain::outage;
use crate::follows::{self, ReadWait};
use crate::{Domain, FollowEntry, FollowRow, FollowState, Limits, Request, settings::FollowOwner};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::waits::{AtBound, Reported, ReportedBound, Thing, Unbounded, WaitKind, WaitObject};
use skein_forge::api::{Commit, Error};
use skein_lib::{Duration, Env, List, Queue, Wall, bytes};
use temper_client_protocol_wire::waits as code;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Step {
    Reading(ReadWait),
    Watching,
    Delegated,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Hold {
    Task,
    SourceStall,
}

/// These clocks count again at a start. The queue retains which entries ended, not when.
#[derive(Hash, Debug)]
pub(super) struct Progress {
    step: Option<Step>,
    since: Wall,
    last: Option<Error>,
    ended: List<(Commit, Wall)>,
    hold: Option<Hold>,
    fresh_tip: bool,
}

impl Progress {
    fn new() -> Self {
        Self { step: None, since: Wall::EPOCH, last: None, ended: List::with_capacity(0), hold: None, fresh_tip: false }
    }

    fn observe(&mut self, step: Step, since: Wall) {
        if self.step != Some(step) {
            self.step = Some(step);
            self.since = since;
            self.last = None;
        }
    }

    fn observe_ends(&mut self, row: &FollowRow, at: Wall) {
        let mut ended = List::uncapped();
        for entry in &row.queue {
            if let FollowState::Ended(_) = entry.state {
                let mut since = at;
                for (after, at) in &self.ended {
                    if *after == entry.after {
                        since = *at;
                        break;
                    }
                }
                ended.push((entry.after, since)).expect("one clock per ended entry");
            }
        }
        self.ended = ended;
    }
}

impl Domain {
    /// Oldest unanswered owner wait, its clock and remaining entries (waits.md, 12).
    /// The clock is kept even while the follow task is held.
    #[must_use]
    pub fn follow_owner_wait<'a>(&self, row: &'a FollowRow) -> Option<(&'a FollowEntry, Wall, u32)> {
        let progress = self.wait_reports.follows.get(&row.task?);
        let mut oldest = None;
        let mut others = 0_u32;
        for entry in &row.queue {
            let FollowState::Ended(_) = entry.state else { continue };
            if let Some(act) = &row.pending
                && act.afters().contains(&entry.after)
            {
                continue;
            }
            if oldest.is_none() {
                oldest = Some(entry);
            } else {
                others = others.saturating_add(1);
            }
        }
        let entry = oldest?;
        if let Some(progress) = progress {
            for (after, since) in &progress.ended {
                if *after == entry.after {
                    return Some((entry, *since, others));
                }
            }
        }
        // A restored entry starts its clock at engine start, before its first report.
        Some((entry, self.restore_started?, others))
    }

    /// A task hold suppresses its wait report, not collection of source moves.
    pub fn hold_follow_wait(&mut self, task: u64) {
        let Some(row) = self.follow_task(task) else { return };
        if row.stopped.is_some() || self.inspection_follow_held(task) {
            return;
        }
        let mut progress = take(self, task);
        progress.hold = Some(Hold::Task);
        keep(self, task, progress);
        super::changed(self, task);
    }

    /// A source-read stall also parks the follow's own reads until release.
    pub fn stall_follow_wait(&mut self, task: u64) {
        let Some(row) = self.follow_task(task) else { return };
        if row.stopped.is_some() || source_stalled(self, task) {
            return;
        }
        let key = (row.project, row.follow);
        self.hold_follow_wait(task);
        self.wait_reports.follows.get_mut(&task).expect("held follow progress").hold = Some(Hold::SourceStall);
        follows::forget_reads(self, key);
    }

    /// The released step takes any retained owner act and restarts the source read.
    pub fn release_follow_wait(&mut self, task: u64) {
        let Some(row) = self.follow_task(task) else { return };
        let branch_ready = follows::branch_ready(self, row);
        let mut progress = take(self, task);
        if progress.hold.is_some() {
            progress.fresh_tip |= progress.step == Some(Step::Reading(ReadWait::Fresh)) || !branch_ready;
            progress.hold = None;
            progress.step = None;
            progress.last = None;
        }
        keep(self, task, progress);
        super::changed(self, task);
    }

    #[must_use]
    pub fn inspection_follow_held(&self, task: u64) -> bool {
        if let Some(progress) = self.wait_reports.follows.get(&task) { progress.hold.is_some() } else { false }
    }
}

fn take(d: &mut Domain, task: u64) -> Progress {
    match d.wait_reports.follows.remove(&task) {
        Some(progress) => progress,
        None => Progress::new(),
    }
}

fn keep(d: &mut Domain, task: u64, progress: Progress) {
    d.wait_reports.follows.insert(task, progress).expect("one clock per live follow");
}

pub(crate) fn source_stalled(d: &Domain, task: u64) -> bool {
    if let Some(progress) = d.wait_reports.follows.get(&task) {
        progress.hold == Some(Hold::SourceStall)
    } else {
        false
    }
}

pub(crate) fn fresh_tip(d: &Domain, task: Option<u64>) -> bool {
    if let Some(task) = task
        && let Some(progress) = d.wait_reports.follows.get(&task)
    {
        return progress.fresh_tip;
    }
    false
}

pub(crate) fn tip_observed(d: &mut Domain, task: u64) {
    if let Some(progress) = d.wait_reports.follows.get_mut(&task) {
        progress.fresh_tip = false;
    }
}

pub(crate) fn kept(d: &mut Domain, task: u64, row: &FollowRow, at: Wall) {
    let mut progress = take(d, task);
    progress.observe_ends(row, at);
    keep(d, task, progress);
    super::changed(d, task);
}

pub(crate) fn reading(d: &mut Domain, task: u64, read: ReadWait, at: Wall) {
    let mut progress = take(d, task);
    progress.observe(Step::Reading(read), at);
    keep(d, task, progress);
    super::changed(d, task);
}

pub(crate) fn advanced(d: &mut Domain, task: u64, at: Wall) {
    if let Some(progress) = d.wait_reports.follows.get_mut(&task) {
        progress.since = at;
        progress.last = None;
    }
    super::changed(d, task);
}

pub(crate) fn refused(d: &mut Domain, task: u64, error: Error) {
    if let Some(progress) = d.wait_reports.follows.get_mut(&task) {
        progress.last = Some(error);
    }
}

fn delegated(row: &FollowRow) -> bool {
    for entry in &row.queue {
        if entry.change.is_some() && !matches_ended(&entry.state) {
            return true;
        }
    }
    for question in &row.questions {
        if question.answer.is_none() && (question.person.is_some() || question.relayed.is_some()) {
            return true;
        }
    }
    false
}

const fn matches_ended(state: &FollowState) -> bool {
    match state {
        FollowState::Ended(_) => true,
        FollowState::NotMade
        | FollowState::WaitsWord
        | FollowState::HeldByOwner(_)
        | FollowState::WaitsFor(_)
        | FollowState::Producing
        | FollowState::Held(_) => false,
    }
}

pub(super) fn waits(d: &mut Domain, env: &Env<Limits>, task: u64) -> List<Reported> {
    let mut waits = List::with_capacity(2);
    let mut progress = take(d, task);
    let Some(row) = d.follow_task(task) else { return waits };
    if row.stopped.is_some() {
        return waits;
    }
    let start = d.restore_started.unwrap_or(env.wall);
    progress.observe_ends(row, start);
    if progress.hold.is_some() {
        keep(d, task, progress);
        return waits;
    }
    if let Some((_, since)) = progress.ended.as_slice().first()
        && let Some(setting) = d.follow(row.project, row.follow)
    {
        let (what, number) = match setting.owner {
            FollowOwner::Person(person) => (code::THING_PERSON, person),
            FollowOwner::Task(task) => (code::THING_TASK, task),
        };
        waits
            .push(report(
                code::FOLLOW_OWNER,
                Some(super::change::thing(what, number)),
                *since,
                ReportedBound::At { at: super::step_bound(*since, env.limits.waits.sign_off), then: AtBound::Overdue },
            ))
            .expect("one owner wait");
    }
    let reading = follows::read_wait(d, row, progress.fresh_tip);
    let step = if let Some(read) = reading {
        Step::Reading(read)
    } else if waits.is_empty() && !delegated(row) {
        Step::Watching
    } else {
        Step::Delegated
    };
    let since = match step {
        Step::Reading(ReadWait::Fresh) => start,
        Step::Reading(ReadWait::Tip | ReadWait::Range { .. }) | Step::Watching | Step::Delegated => env.wall,
    };
    progress.observe(step, since);
    match step {
        Step::Watching => waits
            .push(report(code::FOLLOW_WATCHING, None, progress.since, ReportedBound::None(Unbounded::Standing)))
            .expect("one watch"),
        Step::Reading(read) => {
            waits.push(read_report(d, row, read, progress.since, env.limits.waits.step)).expect("one source read");
        }
        Step::Delegated => {}
    }
    keep(d, task, progress);
    waits
}

fn report(step: u32, thing: Option<Thing>, since: Wall, bound: ReportedBound) -> Reported {
    let mut things = List::with_capacity(u32::from(thing.is_some()));
    if let Some(thing) = thing {
        things.push(thing).expect("one thing per follow wait");
    }
    Reported { kind: WaitKind::Step, object: WaitObject::Procedure { step, things }, since, bound }
}

fn read_report(d: &Domain, row: &FollowRow, read: ReadWait, since: Wall, figure: Duration) -> Reported {
    let forge = row.source.forge;
    let Some(at) = outage::wall_bound(d, forge, since, figure) else {
        return outage::behind(d, forge, code::FOLLOW_READING, since).expect("a current outage parks the read");
    };
    let thing = match read {
        ReadWait::Fresh => Some(super::change::thing(code::THING_FRESH_READS, u64::from(forge))),
        ReadWait::Tip | ReadWait::Range { .. } => None,
    };
    let bound = if at == super::step_bound(since, figure) {
        ReportedBound::Figure(AtBound::Hold)
    } else {
        ReportedBound::At { at, then: AtBound::Hold }
    };
    report(code::FOLLOW_READING, thing, since, bound)
}

fn due(d: &Domain, row: &FollowRow, progress: &Progress) -> Option<(ReadWait, Wall)> {
    if progress.hold.is_some() || row.stopped.is_some() {
        return None;
    }
    let Some(Step::Reading(read)) = progress.step else { return None };
    // The branch can become fresh, or the cursor move, before a pending report flushes.
    if follows::read_wait(d, row, progress.fresh_tip) != Some(read) {
        return None;
    }
    let figure = d.landing.limits.waits.step;
    Some((read, outage::wall_bound(d, row.source.forge, progress.since, figure)?))
}

pub(crate) fn deadline(d: &Domain) -> Option<Wall> {
    let mut next: Option<Wall> = None;
    for (_, row) in &d.follow_rows {
        if let Some(task) = row.task
            && let Some(progress) = d.wait_reports.follows.get(&task)
            && let Some((_, at)) = due(d, row, progress)
        {
            next = Some(match next {
                Some(previous) => previous.min(at),
                None => at,
            });
        }
    }
    next
}

pub(crate) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut expired = List::with_capacity(d.follow_rows.len());
    for (_, row) in &d.follow_rows {
        if let Some(task) = row.task
            && let Some(progress) = d.wait_reports.follows.get(&task)
            && let Some((read, at)) = due(d, row, progress)
            && at <= env.wall
        {
            let words = words(d, env.limits.waits.step, row, read, progress.last);
            expired.push((task, words)).expect("one expiry per follow");
        }
    }
    for (task, words) in expired.into_boxed() {
        d.stall_follow_wait(task);
        out.push(Request::FollowStalled { task, words });
    }
}

fn words(d: &Domain, figure: Duration, row: &FollowRow, read: ReadWait, last: Option<Error>) -> Box<[u8]> {
    let what = if read == ReadWait::Fresh {
        let forge = skein_lib::Decimal::of(u64::from(row.source.forge));
        bytes::concat(&[b"forge ", forge.as_bytes(), b"'s fresh reads since the start"])
    } else {
        let branch = follows::branch(d, row).expect("a source read names its branch");
        let repo = d.repository(row.source).expect("a source read names its repository");
        match read {
            ReadWait::Tip => bytes::concat(&[b"the tip of ", &repo.owner, b"/", &repo.name, b" ", branch]),
            ReadWait::Range { before, .. } => {
                let cursor = crate::commit_text(&before);
                bytes::concat(&[
                    b"the moves of ",
                    &repo.owner,
                    b"/",
                    &repo.name,
                    b" ",
                    branch,
                    b" from ",
                    cursor.get(..12).expect("at least twelve hex digits"),
                ])
            }
            ReadWait::Fresh => unreachable!("fresh reads name the forge alone"),
        }
    };
    let last = if let Some(error) = last
        && read != ReadWait::Fresh
    {
        Some(crate::effect_words::error_words(error))
    } else {
        None
    };
    let step = code::step_name(code::FOLLOW_READING).expect("the source read has a name");
    super::stalled_words(step, figure, &what, last.as_deref())
}
