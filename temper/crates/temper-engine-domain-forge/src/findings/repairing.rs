//! Repair admission owns the forge's checks, without making a task (domain/red-repairs.md, 4.2).
use super::{Domain, Filer, FindingRefusal, FindingState, FindingWrite, RepairAct};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Map};

impl Domain {
    #[cfg(test)]
    pub(crate) fn prepare_repair_findings(
        &self,
        project: u32,
        number: u32,
        act: &RepairAct,
        by: Filer,
        owner_override: &[u32],
    ) -> Result<Box<[FindingWrite]>, FindingRefusal> {
        let attempts = match self.project_repairs(project) {
            Ok(repairs) => repairs.attempts,
            Err(why) => return Err(FindingRefusal::Words(why)),
        };
        let mut writes = self.repair_candidates(project, number, act)?;
        self.check_repair_findings(&mut writes, act.answered, by, owner_override, attempts)?;
        Ok(writes)
    }

    /// Check the call's findings and repository before the root selects the way.
    pub fn repair_candidates(
        &self,
        project: u32,
        number: u32,
        act: &RepairAct,
    ) -> Result<Box<[FindingWrite]>, FindingRefusal> {
        let mut numbers = List::with_capacity(16);
        numbers.push(number).expect("first finding");
        for &number in &act.more {
            if numbers.as_slice().contains(&number) || numbers.push(number).is_err() {
                return Err(FindingRefusal::Words(b"findings".as_slice().into()));
            }
        }
        // Ordinary repairs take the whole text, including lines past the row's why.
        let words_fit = if act.answered.is_some() {
            crate::settings::words_fit(&act.words, 4096)
        } else {
            !act.words.is_empty() && super::body_fits(&act.words)
        };
        if !words_fit {
            return Err(FindingRefusal::Words(b"words".as_slice().into()));
        }
        let mut rows = List::with_capacity(16);
        for &number in &numbers {
            let row = self.finding(project, number).ok_or(FindingRefusal::NoFinding)?;
            rows.push(row.clone()).expect("sixteen findings");
        }
        for row in &rows {
            if !row.uncleared_red() {
                return Err(FindingRefusal::Words(crate::tiers::joined(&[
                    &address(project, row.number),
                    b" is not an uncleared red filed under landed",
                ])));
            }
        }
        for row in &rows {
            if row.state != FindingState::New {
                let state: &[u8] = match row.state {
                    FindingState::New => b"new",
                    FindingState::Routed => b"routed",
                    FindingState::Backlog => b"backlog",
                    FindingState::Dropped => b"dropped",
                };
                return Err(FindingRefusal::Words(crate::tiers::joined(&[
                    &address(project, row.number),
                    b" is ",
                    state,
                    b", not new",
                ])));
            }
        }
        let first = rows.as_slice().first().expect("first finding");
        let repository = first.signature.as_ref().expect("landed red signature").repository;
        for row in &rows {
            if row.signature.as_ref().expect("landed red signature").repository != repository {
                return Err(FindingRefusal::Words(crate::tiers::joined(&[
                    b"findings ",
                    Decimal::of(u64::from(project)).as_bytes(),
                    b"/",
                    Decimal::of(u64::from(first.number)).as_bytes(),
                    b" and ",
                    Decimal::of(u64::from(project)).as_bytes(),
                    b"/",
                    Decimal::of(u64::from(row.number)).as_bytes(),
                    b" are in two repositories",
                ])));
            }
        }
        let mut ordered = Map::with_capacity(16);
        for row in rows.into_boxed() {
            ordered.insert((row.at, row.number), FindingWrite { row, erase: None }).expect("sixteen findings");
        }
        let mut writes = List::with_capacity(16);
        for _ in 0..ordered.len() {
            let key = *ordered.first().expect("ordered finding count").0;
            let write = ordered.remove(&key).expect("first finding held");
            writes.push(write).expect("sixteen findings");
        }
        Ok(writes.into_boxed())
    }
    /// The attempt and escalation checks follow the way checks. Nothing is committed here.
    pub fn check_repair_findings(
        &self,
        writes: &mut [FindingWrite],
        answered: Option<u64>,
        by: Filer,
        owner_override: &[u32],
        attempts: u8,
    ) -> Result<(), FindingRefusal> {
        for write in writes.iter() {
            let row = &write.row;
            let project = row.project;
            if answered.is_none()
                && let Some(repair) = &row.repair
                && (repair.attempts >= attempts || repair.cancelled)
            {
                return Err(FindingRefusal::Words(crate::tiers::joined(&[
                    b"ask before repairing ",
                    &address(project, row.number),
                    b" again",
                ])));
            }
        }
        for write in writes.iter() {
            let row = &write.row;
            if (answered.is_none() || row.escalation != answered) && !owner_override.contains(&row.number) {
                self.check_open_escalation(row)?;
            }
        }
        if let Some(task) = answered {
            for write in writes.iter() {
                let row = &write.row;
                let project = row.project;
                let allowed = match self.escalation(task) {
                    Some(held) => {
                        held.project == project
                            && held.by == by
                            && held.answered
                            && held.findings.contains(&row.number)
                            && row.escalation == Some(task)
                    }
                    None => false,
                };
                if !allowed {
                    return Err(FindingRefusal::Words(crate::tiers::joined(&[
                        b"escalation ",
                        Decimal::of(task).as_bytes(),
                        b" authorizes no repair of ",
                        &address(project, row.number),
                    ])));
                }
            }
        }
        for write in writes {
            write.row.escalation = None;
        }
        Ok(())
    }
    /// The distinct goals counted by the cap; a person's answered repair takes no slot.
    #[must_use]
    pub fn live_repair_goals(&self, project: u32) -> Map<u64, ()> {
        let mut live = Map::uncapped();
        for (_, row) in self.findings(project) {
            if let Some(repair) = &row.repair
                && repair.until.is_some()
                && !repair.answered
            {
                live.insert(repair.goal, ()).expect("distinct live goals");
            }
        }
        live
    }

    pub fn check_repair_cap(&self, project: u32, goals: u8) -> Result<(), FindingRefusal> {
        let live = self.live_repair_goals(project);
        if live.len() >= u32::from(goals) {
            let mut words = List::uncapped();
            for part in [
                b"project ".as_slice(),
                Decimal::of(u64::from(project)).as_bytes(),
                b" has its ",
                Decimal::of(u64::from(goals)).as_bytes(),
                b" repairs live: ",
            ] {
                append(&mut words, part);
            }
            for (at, (&goal, ())) in live.iter().enumerate() {
                if at != 0 {
                    append(&mut words, b", ");
                }
                append(&mut words, b"task ");
                append(&mut words, Decimal::of(goal).as_bytes());
            }
            return Err(FindingRefusal::Words(words.into_boxed()));
        }
        Ok(())
    }
}
fn address(project: u32, number: u32) -> Box<[u8]> {
    crate::tiers::joined(&[
        b"finding ",
        Decimal::of(u64::from(project)).as_bytes(),
        b"/",
        Decimal::of(u64::from(number)).as_bytes(),
    ])
}
fn append(out: &mut List<u8>, words: &[u8]) {
    for &byte in words {
        out.push(byte).expect("repair refusal words");
    }
}
