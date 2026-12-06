//! Complete task rows for the codec fixtures (protocol/store/records.md, 1).
use super::{task_creation, task_name, task_phase, task_proposal, task_template};

#[must_use]
pub fn task_word(number: u64) -> jig_domain_tasks::Word {
    jig_domain_tasks::Word {
        forced: false,
        number,
        from: jig_domain_tasks::Party::Person(31),
        kind: jig_domain_tasks::MessageKind::Words,
        words: Box::from(b"message".as_slice()),
        at: skein_lib::Wall::from_nanos(59),
        hits: 3,
        eligible: true,
        each: false,
        passed: None,
    }
}
#[must_use]
pub fn task_record() -> jig_domain_tasks::TaskRecord {
    use jig_domain_tasks as task;
    use skein_lib::Wall;
    let new = task_creation(17);
    let part = task::ExecutorPart::new(new.executor);
    let mut row = assemble(new, part);
    let run = row.run_mut().expect("agent task fixture");
    run.run_since = Some(Wall::from_nanos(19));
    run.retry_notice = Some(task::RetryNotice::Failed {
        class: task::Class::Agent,
        count: 1,
        allowance: 3,
        reason: Some(b"brief: required section cannot fit".as_slice().into()),
    });
    run.narrowing = true;
    run.saved = Box::new([task::SavedResource { connector: 2, path: task_name().path }]);
    run.last_answer = Some(1);
    run.tries = task::Tries { transient: 2, permanent: 3, run: 5, agent: 7, lost: 11, invalid: 13, infrastructure: 17 };
    run.invalid_result = Some(task::InvalidResult::Followups);
    run.refusals = 127;
    row
}

#[must_use]
pub fn task_record_with_part(part: jig_domain_tasks::ExecutorPart) -> jig_domain_tasks::TaskRecord {
    assemble(task_creation(17), part)
}

fn assemble(new: jig_domain_tasks::New, mut part: jig_domain_tasks::ExecutorPart) -> jig_domain_tasks::TaskRecord {
    use jig_domain_tasks as task;
    use skein_lib::Wall;
    if let task::ExecutorPart::Agent(agent) = &mut part {
        agent.instructions = Some(Box::from(b"instructions".as_slice()));
        agent.llm = new.llm;
        agent.kept_account = Some(u32::MAX - 1);
        agent.llm_changed = true;
        agent.run_spent = 7;
        agent.run_reserved = 11;
        agent.refused = Box::new([5]);
        agent.last_reply = 37;
        agent.replies = reply_hints();
        agent.result_proposal = true;
        agent.result_followups = Box::new([103]);
        agent.turn = 5;
        agent.ever_turned = true;
    }
    task::TaskRecord {
        wake_mark: false,
        name: None,
        work: 0,
        recipe: None,
        kept_recipes: None,
        recipe_counts: Box::new([]),
        application_delegate: false,
        closer: None,
        purpose: task::TaskPurpose::Ordinary,
        ordinary_endings: None,
        timeline: None,
        asked_requester: false,
        placed: None,
        settings: task::SettingsRevision { task: 3, run: Some(2) },
        charters: 0,
        added: Box::new([]),
        hold_bound_since: None,
        label: 7,
        flags: task::Flags { conversation: true, ..task::Flags::PLAIN },
        last_activity: Wall::from_nanos(19),
        ended_below: task::Endings { done: 3, failed: 5, cancelled: 7 },
        ended_delegates: task::Endings { done: 11, failed: 13, cancelled: 17 },
        question_lines: task_question_lines(),
        hold: 13,
        proposal_rows: Box::new([task::ProposalRow { proposal: 43, revision: 3 }]),
        grace: Some(task_grace()),
        revisions: task::Revisions { hold: 3, spec: 5, person: 7 },
        created_at: Wall::from_nanos(11),
        changed: Wall::from_nanos(13),
        phase_since: Wall::from_nanos(17),
        held_since: None,
        ended_at: Some(Wall::from_nanos(23)),
        revision: 3,
        milestone: 13,
        activity: 29,
        due_reason: task::Why::Message { message: 5 },
        result_position: 31,
        escalation: task::Escalation::Waiting {
            revision: 3,
            holder: task::EscalationHolder::Role { project: 3, role: 7 },
            entry: 43,
            since: Wall::from_nanos(47),
            holding: None,
        },
        proposal: Some(Box::new(task_proposal())),
        number: new.number,
        project: new.project,
        requester: task::Party::Person(31),
        root: 13,
        depth: 1,
        part,
        tracked: new.tracked,
        spec: new.spec,
        contract: new.contract,
        authority: new.authority,
        numbers: new.numbers,
        funder: new.funder,
        dependencies: new.dependencies,
        waiting_on: Box::new([17]),
        holdings: new.holdings,
        holds_taken: true,
        hold_wait_since: Some(Wall::from_nanos(97)),
        delegates: Box::new([101]),
        references: Box::new([107]),
        questions: Box::new([task_credit()]),
        notice_credits: Box::new([]),
        subscriptions: Box::new([task::Subscription {
            number: 109,
            kind: task::SubscriptionKind::Topic { connector: 2, topic: 113 },
        }]),
        wake: new.wake,
        last_message: 5,
        inbox: Box::new([task_word(5)]),
        made: 2,
        attempt: 3,
        phase: task_phase(),
    }
}

/// A task fixture that retains a person's claim, answer and wait.
#[must_use]
pub fn person_task_record() -> jig_domain_tasks::TaskRecord {
    use jig_domain_tasks as task;
    use skein_lib::{Duration, Wall};
    task_record_with_part(task::ExecutorPart::Person(task::PersonPart {
        address: task::PersonAddress::Role(7),
        taken_by: Some(31),
        person_answer: Some(task::PersonAnswer { by: 31, at: Wall::from_nanos(53) }),
        person_wait: Some(task::PersonWait {
            since: Wall::from_nanos(59),
            stall: Duration::from_nanos(3),
            deadline: Wall::from_nanos(62),
            notice: Some(task::PersonStallNotice { message: 67, at: Wall::from_nanos(71), activity: 73 }),
            offer: None,
        }),
    }))
}

/// A task fixture that retains a procedure's recurring template.
#[must_use]
pub fn recurring_task_record() -> jig_domain_tasks::TaskRecord {
    use jig_domain_tasks as task;
    task_record_with_part(task::ExecutorPart::Procedure(task::ProcedurePart {
        connector: 1,
        code: 1,
        concluded: None,
        started_from: Box::new([]),
        room_wait: None,
        recurring: Some(Box::new(task::RecurringState {
            template: task_template(),
            last_batch: Box::new([79]),
            last_period: 83,
            pending_period: Some(89),
        })),
    }))
}

fn reply_hints() -> Box<[jig_domain_tasks::ReplyHint]> {
    Box::new([jig_domain_tasks::ReplyHint {
        number: 37,
        activity: 29,
        attempt: 3,
        turn: 5,
        at: skein_lib::Wall::from_nanos(41),
    }])
}

fn task_grace() -> jig_domain_tasks::Grace {
    jig_domain_tasks::Grace {
        by: jig_domain_tasks::Party::Person(31),
        until: skein_lib::Wall::from_nanos(61),
        reason: b"finish".as_slice().into(),
        message: 1,
    }
}

fn task_question_lines() -> Box<[jig_domain_tasks::QuestionLine]> {
    Box::new([jig_domain_tasks::QuestionLine {
        message: 5,
        line: 7,
        answer: Some(jig_domain_tasks::AnswerLine { task: 19, position: 11 }),
        resolution: None,
        held_until: None,
        holding: None,
    }])
}

fn task_credit() -> jig_domain_tasks::QuestionCredit {
    use jig_domain_tasks::{Party, QuestionCredit};
    QuestionCredit { number: 5, answerer: Party::Task(19), asked: Party::Task(19), line: 7, offer: None, passed: None }
}
