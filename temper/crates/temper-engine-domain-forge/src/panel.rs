//! The connector's whole change document (domain/forge/change/panel.md, 1; client/forge/README.md, 2.1).
use crate::{ChangeRow, Domain, Limits};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people::ApplicationScope;
use skein_forge::api::{Answer, Error};
use skein_lib::{List, Map, Wall};
use temper_engine_domain_forge_change as change;
pub use temper_engine_domain_forge_vocabulary::panel::*;

#[derive(Debug, Hash)]
pub(crate) struct KeptCompare {
    pub(crate) head: [u8; 32],
    pub(crate) tip: [u8; 32],
    pub(crate) resolved: bool,
    pub(crate) panel: PanelCompare,
}

pub(crate) fn compared(pair: crate::tree_reads::Pair, result: Result<Answer, Error>, rows: u32) -> PanelCompare {
    let mut panel = empty_comparison(pair.before);
    if let Ok(Answer::Compare { before, after, files, changed, .. }) = result
        && before == pair.before
        && after == pair.after
        && !files.is_empty()
        && files.len() <= skein_lib::usize_of(rows)
        && let Ok(count) = u32::try_from(changed)
    {
        panel.files = files;
        panel.changed = count;
    }
    panel
}

fn empty_comparison(base: [u8; 32]) -> PanelCompare {
    PanelCompare { base, files: Box::new([]), changed: 0 }
}

impl Domain {
    fn panel_compare(&self, row: &ChangeRow) -> Option<PanelCompare> {
        if !row.direct {
            return None;
        }
        let head = row.change.last_head?;
        if row.frozen()
            && let Some(change::DirectLand::Landed { tip, merged: Some(_), .. }) = row.land
        {
            // A settled direct landing compares with its kept lease, not the live cache or a later tip.
            let pair = crate::tree_reads::Pair { repository: row.repository, before: tip, after: head };
            return Some(empty_comparison(pair.with_merge_base(row.checks, None, None).before));
        }
        if let Some(kept) = self.panel_compares.get(&row.task)
            && kept.head == head
        {
            return Some(if row.frozen() { empty_comparison(kept.panel.base) } else { kept.panel.clone() });
        }
        // The link can stand on its own before any comparison is read.
        let tip = self.branch_head(&crate::tiers::name(row.repository, &row.base));
        let base = match tip {
            Some(before) if before == head => before,
            Some(before) => {
                crate::tree_reads::Pair { repository: row.repository, before, after: head }
                    .with_merge_base(row.checks, None, None)
                    .before
            }
            None => {
                let checks = row.checks?;
                if checks.head != head {
                    return None;
                }
                checks.base?
            }
        };
        Some(empty_comparison(base))
    }
    fn panel_tiers(&self, verification: &crate::Verification) -> Box<[Box<[u8]>]> {
        let mut lines = List::with_capacity(u32::try_from(verification.tiers.len()).expect("admitted tiers"));
        for tier in &verification.tiers {
            let mut run = None;
            let mut hold = None;
            let mut suffix = Box::from(b"".as_slice());
            if let Some(repair) = tier.repaired {
                run = Some(repair.run);
            } else if let Some(verdict) = &tier.verdict {
                run = Some(verdict.run);
                suffix = tier_blame(&verdict.blame);
            } else {
                for ((repository, name), row) in &self.tiers {
                    if *repository == verification.repository && *name == tier.tier {
                        hold = row.hold.as_ref();
                        if let Some(flight) = &row.record.run {
                            for landing in &flight.landings {
                                if landing.commit == verification.commit {
                                    run = Some(flight.number);
                                }
                            }
                        }
                    }
                }
                suffix = if run.is_none()
                    && let Some(hold) = hold
                {
                    crate::tiers::joined(&[
                        b" held by party ",
                        skein_lib::Decimal::of(hold.party).as_bytes(),
                        b": ",
                        &hold.reason,
                    ])
                } else {
                    Box::from(if run.is_some() { b" running".as_slice() } else { b" waiting".as_slice() })
                };
            }
            let number = skein_lib::Decimal::of(run.unwrap_or(0));
            let mut line = List::uncapped();
            for part in [
                tier.tier.as_ref(),
                if run.is_some() { b" run " } else { b"" },
                if run.is_some() { number.as_bytes() } else { b"" },
                &suffix,
            ] {
                for byte in part {
                    line.push(*byte).expect("tier words");
                }
            }
            lines.push(line.into_boxed()).expect("admitted tiers");
        }
        lines.into_boxed()
    }
    /// Purely read a retained change in the project that holds its repository.
    #[must_use]
    pub fn panel(&self, task: u64, scope: ApplicationScope, now: Wall, limits: &Limits) -> Option<Panel> {
        let ApplicationScope::Project(project) = scope else { return None };
        let row = self.changes.get(&task)?;
        let repository = self.repositories.get(&row.repository)?;
        if repository.project != project {
            return None;
        }
        let (step, hold) = self.panel_step(row, now, limits);
        let head = row.change.last_head;
        let approvals = self.panel_approvals(row);
        let signed = panel_signed(row, head, &approvals);
        let panel = Panel {
            landing_held: self.landing.held
                && match row.change.state {
                    change::State::Ready { .. }
                    | change::State::Queued { .. }
                    | change::State::First { .. }
                    | change::State::Landing { .. } => true,
                    change::State::Ended
                    | change::State::NoChange { .. }
                    | change::State::Taking { .. }
                    | change::State::Producing { .. }
                    | change::State::WaitingProducer { .. }
                    | change::State::Opening { .. }
                    | change::State::Recreating { .. }
                    | change::State::Reopening { .. }
                    | change::State::Checking { .. }
                    | change::State::Judging { .. }
                    | change::State::Gating { .. }
                    | change::State::CancellingGates { .. }
                    | change::State::Preparing { .. }
                    | change::State::Updating { .. }
                    | change::State::Resolving { .. }
                    | change::State::WaitingCopy { .. }
                    | change::State::Repairing { .. }
                    | change::State::Landed { .. }
                    | change::State::Red { .. }
                    | change::State::Cleared { .. }
                    | change::State::Uncleared { .. }
                    | change::State::Held { .. } => false,
                },
            way: row.change.way,
            in_landing: if row.change.way == change::Way::Turn {
                match self.landing_of(row.task) {
                    Some(task) => Some(task),
                    None => match self.newest_landing(task) {
                        Some(landing) => Some(landing.task),
                        None => None,
                    },
                }
            } else {
                None
            },
            task,
            forge: row.repository.forge,
            owner: repository.owner.clone(),
            name: repository.name.clone(),
            branch: row.branch.clone(),
            landing: row.base.clone(),
            head,
            source: match &row.opened_source {
                Some(source) => Some(PanelSource { branch: source.branch.clone(), at: source.at, kept: row.kept }),
                None => None,
            },
            pull: if row.direct { None } else { row.pull },
            direct: row.direct,
            checks: row.checks,
            compare: self.panel_compare(row),
            step,
            hold,
            wait: if row.room.is_some() { Some(PanelWait::OutboxRoom) } else { None },
            runs: match row.delegate {
                Some((task, _)) => Some(task),
                None => None,
            },
            ci: match self.observed_ci(row) {
                Some(ci) => ci.status,
                None => change::Status::Unknown,
            },
            ci_required: !row.direct && repository.ci && self.change_requires(row, repository, self.touched_at(row)).ci,
            gates: panel_gates(row, head),
            approvals,
            signed,
            unmapped_reviews: self.panel_unmapped(row),
            repairs: PanelUsed { used: row.change.repairs, limit: limits.change_policy.repairs },
            resolutions: PanelUsed { used: row.change.resolutions, limit: limits.change_policy.resolutions },
            updates: PanelUsed { used: row.change.updates, limit: limits.change_policy.updates },
            questions: panel_questions(row, limits),
        };
        assert!(panel.within(), "admitted change fits the panel");
        Some(panel)
    }
    fn panel_step(&self, row: &ChangeRow, now: Wall, limits: &Limits) -> (PanelStep, Option<change::Cause>) {
        let (state, hold) = if let change::State::Held { was, hold } = &row.change.state {
            (was.as_ref(), if crate::close::stale_hold(row) { None } else { Some(hold.cause) })
        } else {
            (&row.change.state, None)
        };
        let step = match state {
            change::State::NoChange { .. } | change::State::Ended => PanelStep::Ended,
            change::State::Taking { .. } => PanelStep::Taking,
            change::State::Producing { .. } | change::State::WaitingProducer { .. } => PanelStep::Producing,
            change::State::Opening { .. } => PanelStep::Opening,
            change::State::Recreating { .. } => PanelStep::Recreating,
            change::State::Reopening { .. } => PanelStep::Reopening,
            change::State::Checking { .. } => PanelStep::Checking,
            change::State::Judging { .. } | change::State::Gating { .. } | change::State::CancellingGates { .. } => {
                PanelStep::Gating
            }
            change::State::Ready { .. } => PanelStep::Ready { landing: self.landing_of(row.task) },
            change::State::Preparing { .. } => PanelStep::Preparing { landing: self.landing_of(row.task) },
            change::State::Queued { .. } => {
                let (place, ahead) = queue_place(self, row, now, limits);
                PanelStep::Queued { place, ahead }
            }
            change::State::First { .. } => PanelStep::First,
            change::State::Updating { .. } => PanelStep::Updating,
            change::State::Resolving { .. } => PanelStep::Resolving,
            change::State::Repairing { why: change::Repair::TemperDir { .. }, .. }
            | change::State::WaitingCopy { why: change::Repair::TemperDir { .. }, .. } => PanelStep::Gating,
            change::State::Repairing { why, .. } | change::State::WaitingCopy { why, .. } => PanelStep::repairing(why),
            change::State::Landing { .. } => PanelStep::Landing,
            change::State::Landed { merge, .. } => match self.verifications.get(&(row.repository, *merge)) {
                Some(verification) => PanelStep::Verifying { merge: *merge, tiers: self.panel_tiers(verification) },
                None => PanelStep::Landed { merge: *merge },
            },
            change::State::Red { merge, .. } => {
                PanelStep::Red { merge: *merge, tiers: self.verification_lines(row, *merge) }
            }
            change::State::Cleared { merge } | change::State::Uncleared { merge } => PanelStep::Cleared {
                merge: *merge,
                tiers: self.verification_lines(row, *merge),
                uncleared: *state == change::State::Uncleared { merge: *merge },
            },
            change::State::Held { .. } => unreachable!("held steps unwrapped"),
        };
        (step, hold)
    }
    fn verification_lines(&self, row: &ChangeRow, merge: [u8; 32]) -> Box<[Box<[u8]>]> {
        match self.verifications.get(&(row.repository, merge)) {
            Some(verification) => self.panel_tiers(verification),
            None => Box::new([]),
        }
    }
    /// The CI observation at the change's current head, as used by its panel.
    #[must_use]
    pub fn change_ci(&self, task: u64) -> Option<change::Ci> {
        self.observed_ci(self.change(task)?)
    }

    fn observed_ci(&self, row: &ChangeRow) -> Option<change::Ci> {
        let read = if row.terminal() { row.ci.as_ref() } else { self.panel_ci.get(&row.task) };
        match read {
            Some(read) if Some(read.head) == row.change.last_head => Some(*read),
            Some(_) | None => None,
        }
    }
}
fn panel_signed(row: &ChangeRow, head: Option<[u8; 32]>, approvals: &[PanelApproval]) -> Box<[crate::ChangesSigned]> {
    if !row.signed.is_empty() {
        return crate::views::signed(&row.signed);
    }
    if row.direct {
        let mut kept = Map::uncapped();
        for approval in approvals {
            for reviewer in &approval.counted {
                if !kept.contains_key(&reviewer.person) {
                    let signed = crate::SignOff { person: reviewer.person, head: reviewer.head, at: reviewer.at };
                    kept.insert(signed.person, signed).expect("bounded sign-offs");
                }
            }
        }
        if let Some(signed) = row.owner_signed
            && head == Some(signed.head)
            && !kept.contains_key(&signed.person)
        {
            kept.insert(signed.person, signed).expect("one owner sign-off");
        }
        return crate::views::signed(&crate::judge::first_sign_offs(&kept));
    }
    if let Some(owner) = &row.owner_signed
        && head == Some(owner.head)
    {
        return crate::views::signed(core::slice::from_ref(owner));
    }
    Box::new([])
}

fn panel_questions(row: &ChangeRow, limits: &Limits) -> PanelQuestions {
    let mut open = List::with_capacity(8);
    for question in &row.questions.open {
        if open.room() == 0 {
            break;
        }
        open.push(PanelQuestion {
            asker: question.asker,
            number: question.number,
            line: question.line.clone(),
            stands: match &question.stands {
                change::Stands::Taken => PanelStands::Taken,
                change::Stands::Asked => PanelStands::Asked,
                change::Stands::Held { blocked, .. } => PanelStands::Held { blocked: *blocked },
            },
        })
        .expect("first eight questions fit");
    }
    PanelQuestions {
        route: row.questions.route,
        taken: PanelUsed { used: row.questions.taken, limit: limits.change_policy.questions },
        open: open.into_boxed(),
    }
}
fn panel_gates(row: &ChangeRow, head: Option<[u8; 32]>) -> Box<[PanelGate]> {
    let mut gates = List::with_capacity(PANEL_GATES);
    for gate in &row.change.gates {
        let mut verdict = change::Status::Unknown;
        for report in &row.verdicts {
            if gate.number == report.number
                && report.at_revision(gate.kind, row.spec_revision)
                && head.is_some()
                && (Some(report.head) == head
                    || (gate.freshness == change::Freshness::Clean && row.change.clean.contains(&report.head)))
            {
                verdict = worse(verdict, report.status);
            }
        }
        // A gate whose review runs at the current head is pending until it reports.
        if let Some((_, change::Delegate::Gate { number, head: asked })) = row.delegate
            && number == gate.number
            && Some(asked) == head
        {
            verdict = worse(verdict, change::Status::Pending);
        }
        gates
            .push(PanelGate { number: gate.number, kind: gate.kind, blocking: gate.blocking, verdict })
            .expect("admitted panel gates");
    }
    gates.into_boxed()
}
fn worse(a: change::Status, b: change::Status) -> change::Status {
    use change::Status::{Failed, Passed, Pending, Unknown};
    match (a, b) {
        (Failed, _) | (_, Failed) => Failed,
        (Pending, _) | (_, Pending) => Pending,
        (Passed, _) | (_, Passed) => Passed,
        (Unknown, Unknown) => Unknown,
    }
}

pub(crate) fn ready(row: &ChangeRow) -> Option<change::Ready> {
    let (change::State::Queued { ready_since: since, .. } | change::State::First { ready_since: since, .. }) =
        row.change.state
    else {
        return None;
    };
    Some(change::Ready { task: row.task, priority: row.priority, since })
}
fn queue_place(d: &Domain, row: &ChangeRow, now: Wall, limits: &Limits) -> (u32, Box<[u64]>) {
    let (ready, repair) = crate::domain::queue_ready(d, row, limits);
    let mut own = None;
    for entry in &ready {
        if entry.task == row.task {
            own = Some(*entry);
        }
    }
    let own = match own {
        Some(own) => own,
        None => change::Ready {
            task: row.task,
            priority: row.priority,
            since: row.change.ready_since.unwrap_or(row.change.since),
        },
    };
    let mut place = 1_u32;
    for entry in &ready {
        if queue_before(entry, &own, repair, limits, now) {
            place = place.checked_add(1).expect("bounded queue place");
        }
    }
    let mut ahead = List::with_capacity(PANEL_AHEAD);
    // Repeated selection retains only the nearest predecessors, without sorting a second queue.
    let mut cursor = own;
    while ahead.room() > 0 {
        let mut nearest = None;
        for entry in &ready {
            if queue_before(entry, &cursor, repair, limits, now) {
                nearest = match nearest {
                    Some(current) if queue_before(entry, &current, repair, limits, now) => Some(current),
                    Some(_) | None => Some(*entry),
                };
            }
        }
        let Some(entry) = nearest else { break };
        if ahead.room() > 0 {
            ahead.push(entry.task).expect("nearest ahead room");
        }
        cursor = entry;
    }
    (place, ahead.into_boxed())
}
pub(crate) fn queue_before(
    a: &change::Ready,
    b: &change::Ready,
    repair: Option<u64>,
    limits: &Limits,
    now: Wall,
) -> bool {
    if Some(a.task) == repair {
        return a.task != b.task;
    }
    if Some(b.task) == repair {
        return false;
    }
    change::Ready::before(a, b, limits.queue_window, now)
}

fn tier_blame(blame: &temper_engine_domain_forge_tiers::Blame) -> Box<[u8]> {
    use temper_engine_domain_forge_tiers::{Blame, Failures};
    let (kind, failures) = match blame {
        Blame::Cleared => return Box::new([]),
        Blame::Owns(failures) => (b" owns ".as_slice(), failures),
        Blame::Suspect(failures) => (b" suspected of ".as_slice(), failures),
    };
    let mut line = List::uncapped();
    for part in [b" \xc2\xb7".as_slice(), kind] {
        for byte in part {
            line.push(*byte).expect("tier words");
        }
    }
    match failures {
        Failures::Many => {
            for byte in b"many tests" {
                line.push(*byte).expect("tier words");
            }
        }
        Failures::Tests(tests) => {
            let count = skein_lib::Decimal::of(skein_lib::len_u64(tests.len()));
            for part in [count.as_bytes(), if tests.len() == 1 { b" test: " } else { b" tests: " }] {
                for byte in part {
                    line.push(*byte).expect("tier words");
                }
            }
            for (at, test) in tests.iter().enumerate() {
                if at > 0 {
                    for byte in b", " {
                        line.push(*byte).expect("tier words");
                    }
                }
                for byte in test {
                    line.push(*byte).expect("tier words");
                }
            }
        }
    }
    line.into_boxed()
}
