//! Stamping at the common creation path (jig/docs/design/domain/engine/project-charters.md, 3–4).
use super::revisions::{Harness, person_report, task, to};
use crate::{
    Active, EndedBy, Event, Executor, Funder, Line, Party, PersonAddress, Phase, Reasons, Request, SessionEnd, Stored,
};
use skein_lib::{Queue, Wall};

#[test]
fn task_records_the_projects_newest_set_not_its_parents() {
    let mut h = Harness::new();
    h.domain.project_charters.raise(1);
    h.make([task(1, &[])].into());
    assert_eq!(h.domain.task(1).expect("task without set").charters, 0);
    h.domain.set_project_charters(1, 7);
    let mut child = task(2, &[]);
    child.numbers.budget = 10;
    child.authority.budget.spend = 10;
    child.funder = Funder::Task(1);
    let out = h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(1),
        batch: Box::new([child]),
    });
    assert_eq!(h.domain.task(1).expect("parent unchanged").charters, 0);
    let Some(child) = h.domain.task(2) else { panic!("child not made: {out:?}") };
    assert_eq!(child.charters, 7);
    assert!(h.domain.holds_project_charters(1, 7));
    h.send(Event::OpenPeriod { reply_to: to(), project: 0, period: 0, budget: 100 });
    let mut deployment = task(3, &[]);
    deployment.project = 0;
    deployment.funder = Funder::Period { project: 0, period: 0 };
    h.make([deployment].into());
    assert_eq!(h.domain.task(3).expect("task without a project").charters, 0);
}

#[test]
fn following_ends_the_session_at_rules_without_ending_the_running_attempt() {
    const TASK: u64 = 1;
    const ATTEMPT: u64 = 9;
    const OLD: u64 = 7;
    const NEW: u64 = 8;
    const WHEN: Wall = Wall::from_nanos(100);
    let mut h = Harness::new();
    h.domain.set_project_charters(1, OLD);
    let mut role = task(TASK, &[]);
    role.flags.ended_by = EndedBy::Standing;
    h.make([role].into());
    h.send(Event::Prepare { reply_to: to(), task: TASK });
    h.send(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: Reasons::ALL,
        reasons: Reasons::FIRST,
        account: None,
        reply_to: to(),
        task: TASK,
        attempt: ATTEMPT,
        resumed: false,
        budget: 10,
        writes: Box::new([]),
    });
    h.send(Event::Started { task: TASK, attempt: ATTEMPT });
    let before = h.domain.task(TASK).expect("standing task live").clone();
    assert_eq!(before.phase, Phase::Active(Active::Running { attempt: ATTEMPT }));
    assert_eq!(before.session().expect("claimed standing session").first, ATTEMPT);
    h.domain.set_project_charters(1, NEW);
    let mut out = Queue::uncapped();
    h.domain.follow_project_charters(TASK, Some(b"role".as_slice().into()), WHEN, &mut out);
    let Some(Request::Save { record: Stored::Activity(activity) }) = out.pop() else {
        panic!("the move did not save a session end: {out:?}");
    };
    assert_eq!((activity.task, activity.at), (TASK, WHEN));
    assert_eq!(activity.line, Line::SessionEnded { attempt: ATTEMPT, end: SessionEnd::Rules });
    let mut expected = before;
    expected.charters = NEW;
    expected.agent_mut().expect("agent fixture").scope = Some(crate::CharterRef::Project(b"role".as_slice().into()));
    expected.agent_mut().expect("agent task").session = None;
    expected.activity = expected.activity.checked_add(1).expect("fixture activity position fits");
    expected.changed = WHEN;
    let Some(Request::Save { record: Stored::Live(saved) }) = out.pop() else { panic!("missing live write") };
    assert_eq!(*saved, expected);
    assert_eq!(h.domain.task(TASK), Some(&expected));
    let Some(Request::ReleasedProjectCharters { project: 1, revision: OLD }) = out.pop() else {
        panic!("the old holder was not released");
    };
    assert!(out.is_empty());
    assert!(!h.domain.holds_project_charters(1, OLD));
    assert!(h.domain.holds_project_charters(1, NEW));
}

#[test]
fn non_agents_record_but_do_not_hold_their_set() {
    let mut h = Harness::with_person_reports();
    h.domain.project_charters.raise(1);
    h.domain.set_project_charters(1, 7);
    let procedure = crate::New { executor: Executor::Procedure { connector: 1, code: 1 }, ..task(2, &[]) };
    for member in [person_report(1, &[], PersonAddress::Person(5)), procedure] {
        let number = member.number;
        h.make([member].into());
        assert_eq!(h.domain.task(number).expect("live non-agent task").charters, 7);
        assert!(!h.domain.holds_project_charters(1, 7));
    }
}
