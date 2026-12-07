//! An escalation's finding links, answers and consumption (temper/docs/design/domain/escalations.md, 4–6).
use super::{Domain, Escalation, Finding, FindingRefusal, FindingState, Key, Limits, Request, Stored, mark_findings};
use skein_lib::{Decimal, List, Queue};

impl Domain {
    #[must_use]
    pub fn escalation(&self, task: u64) -> Option<&Escalation> {
        self.escalations.get(&task)
    }

    pub fn check_open_escalation(&self, row: &Finding) -> Result<(), FindingRefusal> {
        if let Some(task) = row.escalation
            && let Some(escalation) = self.escalation(task)
            && !escalation.answered
        {
            return Err(refuse(row, &[b" is in escalation ", Decimal::of(task).as_bytes(), b", still open"]));
        }
        Ok(())
    }

    /// Write the person task's record and the reverse links in the making's decision.
    pub fn commit_escalation(&mut self, limits: &Limits, escalation: Escalation, out: &mut Queue<Request>) {
        let project = escalation.project;
        for &number in &escalation.findings {
            self.leave_escalation(limits, project, number, out);
            let row = self.finding_rows_mut(limits).get_mut(&(project, number)).expect("admitted finding");
            let previous = super::backstop::key(row);
            row.escalation = Some(escalation.task);
            super::retire_holding(row, out);
            let due = super::backstop::key(row);
            save(Stored::Finding(row.clone()), out);
            super::backstop::replace(self, previous, due);
        }
        self.keep_escalation(escalation, out);
        mark_findings(project, out);
    }

    /// A link follows the finding when a change of holder, hand or triage removes it.
    pub fn leave_escalation(&mut self, limits: &Limits, project: u32, number: u32, out: &mut Queue<Request>) {
        let Some(row) = self.finding(project, number) else { return };
        let Some(task) = row.escalation else { return };
        let row = self.finding_rows_mut(limits).get_mut(&(project, number)).expect("linked finding");
        row.escalation = None;
        save(Stored::Finding(row.clone()), out);
        self.remove_escalation_member(task, number, out);
    }

    pub(super) fn remove_escalation_member(&mut self, task: u64, number: u32, out: &mut Queue<Request>) {
        let Some(held) = self.escalation(task) else { return };
        let mut row = held.clone();
        let mut left = List::with_capacity(16);
        for &member in &row.findings {
            if number != member {
                left.push(member).expect("bounded escalation");
            }
        }
        row.findings = left.into_boxed();
        if row.findings.is_empty() && row.answered {
            self.erase_escalation(task, out);
        } else {
            self.keep_escalation(row, out);
        }
    }

    #[expect(clippy::disallowed_methods, reason = "person reports compare as trimmed UTF-8 words")]
    pub fn end_escalation(&mut self, limits: &Limits, task: u64, report: Option<&[u8]>, out: &mut Queue<Request>) {
        let Some(held) = self.escalation(task) else { return };
        if held.answered {
            return;
        }
        if let (Some(choice), Some(report)) = (&held.repair, report)
            && let Ok(report) = core::str::from_utf8(report)
            && report.trim().as_bytes() == choice.as_ref()
            && !held.findings.is_empty()
        {
            let mut row = held.clone();
            row.answered = true;
            self.keep_escalation(row, out);
        } else {
            self.consume_escalation(limits, task, out);
        }
    }

    pub fn consume_escalation(&mut self, limits: &Limits, task: u64, out: &mut Queue<Request>) {
        let Some(held) = self.escalations.remove(&task) else { return };
        for &number in &held.findings {
            if let Some(row) = self.finding_rows_mut(limits).get_mut(&(held.project, number))
                && row.escalation == Some(task)
            {
                row.escalation = None;
                save(Stored::Finding(row.clone()), out);
            }
        }
        out.push(Request::Erase { key: Key::Escalation { task } });
        mark_findings(held.project, out);
    }

    pub(super) fn erase_project_escalations(&mut self, project: u32, out: &mut Queue<Request>) {
        let mut tasks = List::uncapped();
        for (&task, row) in &self.escalations {
            if row.project == project {
                tasks.push(task).expect("project's escalations");
            }
        }
        for task in tasks.into_boxed() {
            self.erase_escalation(task, out);
        }
    }

    fn keep_escalation(&mut self, row: Escalation, out: &mut Queue<Request>) {
        self.escalations.insert(row.task, row.clone()).expect("bounded by findings and person tasks");
        save(Stored::Escalation(row), out);
    }

    fn erase_escalation(&mut self, task: u64, out: &mut Queue<Request>) {
        self.escalations.remove(&task);
        out.push(Request::Erase { key: Key::Escalation { task } });
    }
}

fn save(record: Stored, out: &mut Queue<Request>) {
    out.push(Request::Save { record, release: None, read_afresh: None });
}

pub(super) fn refuse(row: &Finding, tail: &[&[u8]]) -> FindingRefusal {
    let mut text = List::uncapped();
    for words in [
        b"finding ".as_slice(),
        Decimal::of(u64::from(row.project)).as_bytes(),
        b"/",
        Decimal::of(u64::from(row.number)).as_bytes(),
    ] {
        for &byte in words {
            text.push(byte).expect("refusal words");
        }
    }
    for &words in tail {
        for &byte in words {
            text.push(byte).expect("refusal words");
        }
    }
    FindingRefusal::Words(text.into_boxed())
}

pub(super) const fn state_words(state: FindingState) -> &'static [u8] {
    match state {
        FindingState::New => b"new",
        FindingState::Routed => b"routed",
        FindingState::Backlog => b"backlog",
        FindingState::Dropped => b"dropped",
        FindingState::Claimed => b"claimed",
    }
}

impl Domain {
    /// Check the findings after their caller's holder admission, without writing anything.
    pub fn check_escalation(&self, project: u32, numbers: &[u32]) -> Result<(), FindingRefusal> {
        for &number in numbers {
            let row = self.finding(project, number).ok_or(FindingRefusal::NoFinding)?;
            super::check_unclaimed(row)?;
            if row.cleared.is_some() {
                return Err(refuse(row, &[b" is cleared"]));
            }
        }
        for &number in numbers {
            let row = self.finding(project, number).expect("admitted finding");
            if row.state != FindingState::New {
                return Err(refuse(row, &[b" is ", state_words(row.state), b", not new"]));
            }
        }
        for &number in numbers {
            let row = self.finding(project, number).expect("admitted finding");
            self.check_open_escalation(row)?;
        }
        Ok(())
    }
}
