//! Text answers from the core's parts (protocol/channel/owners.md, section 1.3).
use crate::{Problem, Rendered, Why};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::authority;
use jig_domain_core_vocabulary::people::operations::Why as RefusalWhy;
use jig_domain_core_vocabulary::{
    self as core, CallPart,
    stored::{CallRefusal, RefusalContext},
};
use skein_lib::{Decimal, List, Writer};

fn text(parts: &[&[u8]], error: bool) -> Rendered {
    let mut size = 0_usize;
    for part in parts {
        size = size.checked_add(part.len()).expect("bounded text parts");
    }
    let mut writer = Writer::new(size);
    for part in parts {
        writer.put(part).expect("measured text parts");
    }
    Rendered { error, text: writer.finish() }
}
#[must_use]
pub fn problem(tool: &[u8], problem: &Problem) -> Rendered {
    let why: &[u8] = match problem.why {
        Why::Malformed => b"is malformed",
        Why::Missing => b"is missing",
        Why::Type => b"has the wrong type",
        Why::Range => b"is outside its range",
        Why::TooLarge => b"is too large",
    };
    if problem.field.is_empty() {
        text(&[tool, b": the input ", why], true)
    } else {
        text(&[tool, b": the field ", problem.field, b" ", why], true)
    }
}
#[must_use]
pub fn render(part: &CallPart) -> Rendered {
    match part {
        CallPart::SettingsRefused(_)
        | CallPart::EffectDenied { .. }
        | CallPart::ToolDenied { .. }
        | CallPart::DelegationDenied { .. }
        | CallPart::ControlDenied { .. }
        | CallPart::EffectRefused(_)
        | CallPart::EscalationRefused(_)
        | CallPart::ProposalRefused(_)
        | CallPart::ControlRefused(_)
        | CallPart::MessageRefused(_)
        | CallPart::DelegationRefused(_)
        | CallPart::SubscriptionRefused(_)
        | CallPart::NoteRefused(_)
        | CallPart::HoldOwner { .. }
        | CallPart::Moved { .. }
        | CallPart::Again { .. }
        | CallPart::Unavailable => refused(&part.clone().into_refusal().expect("refused call part")),
        CallPart::Effect { entry, outcome, .. } => {
            let status: &[u8] = match outcome {
                None => b"pending",
                Some(core::effects::connector::OutboxOutcome::Made) => b"made",
                Some(core::effects::connector::OutboxOutcome::Failed) => b"failed",
                Some(core::effects::connector::OutboxOutcome::Withdrawn) => b"withdrawn",
                Some(core::effects::connector::OutboxOutcome::NotMade) => b"not made",
                Some(core::effects::connector::OutboxOutcome::Uncertain) => b"uncertain",
                Some(core::effects::connector::OutboxOutcome::Held { .. }) => b"held",
            };
            text(&[b"Effect ", Decimal::of(*entry).as_bytes(), b": ", status], false)
        }
        // The application owns the words for these retained parts.
        CallPart::Carded { .. } | CallPart::CardRefused { .. } => text(&[], false),
        CallPart::Connector { .. } => text(&[b"Connector answer"], false),
        CallPart::Proposed { proposal, holder } => proposed(*proposal, *holder),
        CallPart::ProposalDecided { proposal, outcome } => {
            let outcome: &[u8] = match outcome {
                jig_domain_core_vocabulary::tasks::ProposalOutcome::Accepted => b"accepted",
                jig_domain_core_vocabulary::tasks::ProposalOutcome::Rejected => b"rejected",
                jig_domain_core_vocabulary::tasks::ProposalOutcome::Withdrawn => b"withdrawn",
                jig_domain_core_vocabulary::tasks::ProposalOutcome::Stale => b"stale",
                jig_domain_core_vocabulary::tasks::ProposalOutcome::Passed => b"passed",
            };
            text(&[b"Already decided: proposal ", Decimal::of(*proposal).as_bytes(), b" was ", outcome], false)
        }
        CallPart::Sent { message, deferred, passed, subject } => sent(*message, *deferred, *passed, subject.as_deref()),
        CallPart::Subscribed { subscription } => text(&[b"Subscribed ", Decimal::of(*subscription).as_bytes()], false),
        CallPart::Delegated(numbers) => delegated(numbers),
        CallPart::NoteDeleted { name } => text(&[b"Deleted note ", Decimal::of(*name).as_bytes()], false),
        CallPart::WordsRecorded { recorded, unknown } => recording(&[], recorded, unknown),
        CallPart::NoteWritten { name, revision, lines, recorded, unknown, .. } => {
            let written = text(
                &[
                    b"Wrote note ",
                    Decimal::of(*name).as_bytes(),
                    b" revision ",
                    Decimal::of(u64::from(*revision)).as_bytes(),
                    b", ",
                    Decimal::of(u64::from(*lines)).as_bytes(),
                    b" lines",
                ],
                false,
            );
            recording(&written.text, recorded, unknown)
        }
        CallPart::Controlled | CallPart::Introduced | CallPart::Unsubscribed | CallPart::EscalationDecided { .. } => {
            text(&[b"Done"], false)
        }
        CallPart::NoteRecalled { entries, more } => Rendered { error: false, text: notes(entries, *more) },
        CallPart::Revised { task, revision } => text(
            &[
                b"Done: task ",
                Decimal::of(*task).as_bytes(),
                b" is at spec revision ",
                Decimal::of(*revision).as_bytes(),
            ],
            false,
        ),
        CallPart::PassedUp { task } => text(
            &[b"Beyond your authority: task ", Decimal::of(*task).as_bytes(), b"'s escalation was passed up"],
            false,
        ),
    }
}
fn sent(message: u64, deferred: bool, passed: Option<core::MessagePass>, subject: Option<&[u8]>) -> Rendered {
    let number = Decimal::of(message);
    if let Some(subject) = subject {
        text(&[subject, b" deferred"], false)
    } else if deferred {
        text(&[b"Question ", number.as_bytes(), b" deferred"], false)
    } else if let Some(pass) = passed {
        let name = Decimal::of(pass.addressed);
        let kind: &[u8] = if pass.question { b"questions" } else { b"words" };
        let (prefix, reader, suffix) = match pass.reader {
            jig_domain_core_vocabulary::tasks::Party::Task(task) => (b"task ".as_slice(), task, b"".as_slice()),
            jig_domain_core_vocabulary::tasks::Party::Person(person) => {
                (b"person ".as_slice(), person, b"'s inbox".as_slice())
            }
            jig_domain_core_vocabulary::tasks::Party::Deployment { .. } => {
                unreachable!("the deployment is not a reader")
            }
        };
        text(
            &[
                b"Sent message ",
                number.as_bytes(),
                b"; task ",
                name.as_bytes(),
                b" reads no ",
                kind,
                b", so it went to ",
                prefix,
                Decimal::of(reader).as_bytes(),
                suffix,
            ],
            false,
        )
    } else {
        text(&[b"Sent message ", number.as_bytes()], false)
    }
}

fn refused(call: &CallRefusal) -> Rendered {
    match &call.refused.why {
        RefusalWhy::Refusal(why) => settings_refused(why),
        RefusalWhy::Denied { answer, findings } => denied(*answer, findings),
        RefusalWhy::Problem(problem) if call.context == RefusalContext::Subscription => subscription_refused(problem),
        RefusalWhy::Problem(problem) => task_problem(problem),
        RefusalWhy::Note(why) => note_refused(why),
        RefusalWhy::HoldOwner { task, hold, revision, owner } => hold_owner(*task, *hold, *revision, owner),
        RefusalWhy::Moved { task, now } => moved(*task, now),
        RefusalWhy::Again { task, required } => text(
            &[
                b"Refused: task ",
                Decimal::of(*task).as_bytes(),
                if *required {
                    b" holds an effect whose outcome is uncertain; say again: true or false"
                } else {
                    b" holds no uncertain effect; leave again out"
                },
            ],
            true,
        ),
        RefusalWhy::Unavailable => text(&[b"Unavailable"], true),
    }
}
fn recording(prefix: &[u8], recorded: &[u64], unknown: &[u64]) -> Rendered {
    let mut measure = Writer::measure(usize::MAX);
    recording_into(&mut measure, prefix, recorded, unknown);
    let mut writer = Writer::new(measure.written());
    recording_into(&mut writer, prefix, recorded, unknown);
    Rendered { error: false, text: writer.finish() }
}

fn recording_into(writer: &mut Writer, prefix: &[u8], recorded: &[u64], unknown: &[u64]) {
    writer.put(prefix).expect("bounded recording answer");
    let mut has_line = !prefix.is_empty();
    for (label, numbers) in
        [(b"recorded: ".as_slice(), recorded), (b"named none of your unrecorded words: ".as_slice(), unknown)]
    {
        if numbers.is_empty() {
            continue;
        }
        if has_line {
            writer.put(b"\n").expect("measured recording answer");
        }
        writer.put(label).expect("measured recording answer");
        for (at, &number) in numbers.iter().enumerate() {
            if at != 0 {
                writer.put(b", ").expect("measured recording answer");
            }
            writer.put(Decimal::of(number).as_bytes()).expect("measured recording answer");
        }
        has_line = true;
    }
}

fn delegated(members: &[core::Made]) -> Rendered {
    let mut parts = List::with_capacity(u32::try_from(members.len()).expect("bounded batch"));
    let mut size = b"Delegated tasks: ".len();
    for (at, member) in members.iter().enumerate() {
        let given = match member.given {
            Some(given) => text(&[b", given ", Decimal::of(given).as_bytes()], false).text,
            None => Box::new([]),
        };
        let line = text(
            &[
                if at == 0 { b"" } else { b"; " },
                Decimal::of(member.task).as_bytes(),
                b" at spec revision ",
                Decimal::of(member.revision).as_bytes(),
                &given,
            ],
            false,
        )
        .text;
        size = size.checked_add(line.len()).expect("bounded delegate answer");
        parts.push(line).expect("one line per delegate");
    }
    let mut writer = Writer::new(size);
    writer.put(b"Delegated tasks: ").expect("heading");
    for part in &parts {
        writer.put(part).expect("delegate");
    }
    Rendered { error: false, text: writer.finish() }
}

fn denied(answer: authority::Answer, findings: &[authority::Finding]) -> Rendered {
    let status: &[u8] = match answer {
        authority::Answer::Allow => b"Allowed",
        authority::Answer::Wait => b"Waiting",
        authority::Answer::Propose => b"Beyond authority",
        authority::Answer::Refuse => b"Refused",
    };
    let count = u32::try_from(findings.len())
        .expect("bounded findings")
        .checked_mul(9)
        .expect("nine authority components")
        .checked_add(1)
        .expect("status");
    let mut parts = List::with_capacity(count);
    parts.push(Box::from(status)).expect("status slot");
    for finding in findings {
        match finding {
            authority::Finding::Authority { source, lacks, executor } => {
                authority_parts(&mut parts, *source, *lacks, *executor);
            }
            authority::Finding::Executor { executor: Some(executor), .. } => {
                let (kind, number) = executor.words();
                let number = Decimal::of(u64::from(number));
                parts
                    .push(text(&[b"; executor ", kind, b" ", number.as_bytes(), b" not permitted"], true).text)
                    .expect("finding slot");
            }
            other @ (authority::Finding::Oversized
            | authority::Finding::UnknownProject
            | authority::Finding::UnknownRole
            | authority::Finding::Executor { executor: None, .. }
            | authority::Finding::Tasks { .. }
            | authority::Finding::Spend { .. }
            | authority::Finding::Arithmetic
            | authority::Finding::RunBudget
            | authority::Finding::RunCap
            | authority::Finding::Deadline
            | authority::Finding::Account
            | authority::Finding::Writer
            | authority::Finding::Tool
            | authority::Finding::Grant { .. }
            | authority::Finding::Price { .. }
            | authority::Finding::ResourceAccess
            | authority::Finding::ResourceUnavailable
            | authority::Finding::Reference
            | authority::Finding::Scope { .. }
            | authority::Finding::Required { .. }
            | authority::Finding::Failed { .. }
            | authority::Finding::Unguarded { .. }
            | authority::Finding::Unpermitted
            | authority::Finding::Undecidable
            | authority::Finding::PeriodSpend) => {
                parts.push(text(&[b"; ", finding_text(other)], true).text).expect("finding slot");
            }
        }
    }
    let mut bytes = 0_usize;
    for part in &parts {
        bytes = bytes.checked_add(part.len()).expect("bounded findings text");
    }
    let mut writer = Writer::new(bytes);
    for part in &parts {
        writer.put(part).expect("measured findings");
    }
    Rendered { error: true, text: writer.finish() }
}
fn authority_parts(
    parts: &mut List<Box<[u8]>>,
    source: authority::Source,
    lacks: authority::Lacks,
    executor: Option<core::tasks::AuthorityExecutor>,
) {
    for (missing, name, named) in [
        (lacks.tools, b"tools".as_slice(), None),
        (lacks.grants, b"grants", None),
        (lacks.executors, b"executors", executor),
        (lacks.tasks, b"tasks", None),
        (lacks.depth, b"depth", None),
        (lacks.spend, b"spend", None),
        (lacks.deadline, b"deadline", None),
        (lacks.notes, b"notes", None),
        (lacks.models, b"models", None),
    ] {
        if !missing {
            continue;
        }
        let rendered = if let Some(executor) = named {
            let (kind, number) = executor.words();
            let number = Decimal::of(u64::from(number));
            let setting: &[u8] = match source {
                authority::Source::Task => b"task authority",
                authority::Source::Role => b"project role authority",
                authority::Source::Project => b"project policy.ceiling",
                authority::Source::Deployment => b"rules.ceiling",
            };
            text(
                &[
                    b"; missing executor permission for ",
                    kind,
                    b" ",
                    number.as_bytes(),
                    b" (",
                    setting,
                    b".delegation.kinds)",
                ],
                true,
            )
        } else {
            text(&[b"; missing ", name], true)
        };
        parts.push(rendered.text).expect("component slot");
    }
}

fn finding_text(finding: &authority::Finding) -> &'static [u8] {
    match finding {
        authority::Finding::Oversized => b"input too large",
        authority::Finding::UnknownProject => b"unknown project",
        authority::Finding::UnknownRole => b"unknown role",
        authority::Finding::Authority { .. } => b"missing authority",
        authority::Finding::Executor { .. } => b"executor not permitted",
        authority::Finding::Tasks { .. } => b"task capacity",
        authority::Finding::Spend { .. } => b"spend capacity",
        authority::Finding::Arithmetic => b"unrepresentable accounting",
        authority::Finding::RunBudget => b"run budget too small",
        authority::Finding::RunCap => b"run budget exceeds cap",
        authority::Finding::Deadline => b"deadline passed",
        authority::Finding::Account => b"account unavailable",
        authority::Finding::Writer => b"writer unavailable",
        authority::Finding::Tool => b"missing tool authority",
        authority::Finding::Grant { .. } => b"missing grant",
        authority::Finding::Price { .. } => b"price exceeds funding",
        authority::Finding::ResourceAccess => b"resource access denied",
        authority::Finding::ResourceUnavailable => b"resource unavailable",
        authority::Finding::Reference => b"missing reference",
        authority::Finding::Scope { .. } => b"missing note scope",
        authority::Finding::Required { .. } => b"required fact missing",
        authority::Finding::Failed { .. } => b"required fact failed",
        authority::Finding::Unguarded { .. } => b"required guard missing",
        authority::Finding::Unpermitted => b"permission missing",
        authority::Finding::Undecidable => b"decision permission missing",
        authority::Finding::PeriodSpend => b"period spend exceeds ceiling",
    }
}

fn person_answers(question: u64) -> Rendered {
    text(&[b"Refused: your person answers question ", Decimal::of(question).as_bytes(), b" in their inbox"], true)
}

fn subscription_refused(problem: &jig_domain_core_vocabulary::tasks::Problem) -> Rendered {
    if problem.why == jig_domain_core_vocabulary::tasks::Refusal::Reference {
        return text(
            &[b"Refused: the target must be a task this one references or a live task of its project its tree's requester reads"],
            true,
        );
    }
    ordinary_task_problem(problem)
}

fn deferral_problem(
    problem: &jig_domain_core_vocabulary::tasks::Problem,
    why: jig_domain_core_vocabulary::tasks::DeferralRefusal,
) -> Rendered {
    use jig_domain_core_vocabulary::tasks::DeferralRefusal;
    match why {
        DeferralRefusal::NotOpen { question } => deferral_question(question, b" is not open"),
        DeferralRefusal::NotHeld { question } => {
            deferral_question(question, b" is not held by this task; only its current holder defers it")
        }
        DeferralRefusal::NoBound { question } => {
            deferral_question(question, b" has no bound to fall back on; answer it, or ask your requester")
        }
        DeferralRefusal::Words => text(&[b"Refused: a deferral's words are 1 to 200 bytes on one line"], true),
        DeferralRefusal::Answer { question } => text(
            &[
                b"Refused: until answer ",
                Decimal::of(question).as_bytes(),
                b": ",
                Decimal::of(question).as_bytes(),
                b" is no open question of this task's",
            ],
            true,
        ),
        DeferralRefusal::Task { task } => {
            let words = subscription_refused(problem);
            let detail = words.text.strip_prefix(b"Refused: ").unwrap_or(&words.text);
            text(&[b"Refused: until task ", Decimal::of(task).as_bytes(), b": ", detail], true)
        }
        DeferralRefusal::TaskNotWork { task } => text(
            &[
                b"Refused: until task ",
                Decimal::of(task).as_bytes(),
                b": ",
                Decimal::of(task).as_bytes(),
                b" is not part of this task's work",
            ],
            true,
        ),
        DeferralRefusal::AtNotAllowed => {
            text(&[b"Refused: until at: a deferral waits for an answer or a task's end, never a time"], true)
        }
        DeferralRefusal::AtPast => text(&[b"Refused: until at: the time is not after now"], true),
        DeferralRefusal::AtBound { question, bound } => text(
            &[
                b"Refused: until at: the time is not before question ",
                Decimal::of(question).as_bytes(),
                b"'s bound, ",
                Decimal::of(bound.as_nanos()).as_bytes(),
            ],
            true,
        ),
        DeferralRefusal::AtStall { stall } => text(
            &[
                b"Refused: until at: the time is not before ",
                problem.deferral_subject().expect("stall refusal names its subject"),
                b"'s stall, ",
                Decimal::of(stall.as_nanos()).as_bytes(),
            ],
            true,
        ),
        DeferralRefusal::AtHorizon { horizon } => text(
            &[b"Refused: until at: the time is more than six hours ahead, past ", Decimal::of(horizon).as_bytes()],
            true,
        ),
        DeferralRefusal::HoldingNotHeld => match problem.deferral_subject() {
            Some(subject) => text(&[b"Refused: ", subject, b" is no holding of this task's"], true),
            None => text(&[b"Refused: the holding is not held here"], true),
        },
        DeferralRefusal::ConditionRoom => subscription_refused(problem),
        DeferralRefusal::Circle { question } => text(
            &[
                b"Refused: deferring question ",
                Decimal::of(question).as_bytes(),
                b" so would close a circle of deferrals",
            ],
            true,
        ),
    }
}

fn deferral_question(question: u64, why: &[u8]) -> Rendered {
    text(&[b"Refused: question ", Decimal::of(question).as_bytes(), why], true)
}

fn task_problem(problem: &jig_domain_core_vocabulary::tasks::Problem) -> Rendered {
    if let Some(why) = problem.deferral_check() {
        return deferral_problem(problem, why);
    }
    ordinary_task_problem(problem)
}

fn ordinary_task_problem(problem: &jig_domain_core_vocabulary::tasks::Problem) -> Rendered {
    use jig_domain_core_vocabulary::tasks::Refusal;
    if let Refusal::Unread { .. } = problem.why {
        return text(&[b"Refused: ", &problem.words()], true);
    }
    if let Refusal::Busy = problem.why {
        return task_busy(problem);
    }
    if let Refusal::Circle { cut } = problem.why {
        return dependency_list(
            problem,
            b"these tasks would wait for one another",
            b"these tasks would wait for one another: T",
            b", T",
            b"",
            if cut { b"; some task lists are incomplete" } else { b"" },
        );
    }
    if let Refusal::DependencyEnded { how } = problem.why {
        let tasks = problem.blocked_by.as_deref().unwrap_or(&[]);
        let Some(task) = tasks.first() else {
            return Rendered { error: true, text: problem.words() };
        };
        let task = Decimal::of(*task);
        return match how {
            jig_domain_core_vocabulary::tasks::Status::Failed => {
                text(&[b"Refused: dependency T", task.as_bytes(), b" failed"], true)
            }
            jig_domain_core_vocabulary::tasks::Status::Cancelled => {
                text(&[b"Refused: dependency T", task.as_bytes(), b" was cancelled"], true)
            }
            jig_domain_core_vocabulary::tasks::Status::Done => {
                text(&[b"Refused: T", task.as_bytes(), b" is done"], true)
            }
        };
    }
    if let Refusal::PersonAnswers { question } = problem.why {
        return person_answers(question);
    }
    if let Refusal::KeptQuestion { question } = problem.why {
        return text(&[b"Refused: kept until question ", Decimal::of(question).as_bytes(), b" is answered"], true);
    }
    if let Refusal::Kept = problem.why {
        return dependency_list(
            problem,
            b"kept by its dependencies",
            b"kept until T",
            b", kept until T",
            b" is done",
            b"",
        );
    }
    Rendered { error: true, text: problem.words() }
}

fn task_busy(problem: &jig_domain_core_vocabulary::tasks::Problem) -> Rendered {
    use jig_domain_core_vocabulary::tasks::CapacityCause;
    let Some(capacity) = problem.capacity else {
        return text(&[b"Refused: busy"], true);
    };
    match capacity.cause {
        CapacityCause::Inbox { task, messages, bytes } => inbox_busy(capacity.action, task, messages, bytes),
        CapacityCause::Subscriptions { limit } => subscriptions_busy(capacity.by, limit),
        CapacityCause::Proposals { limit } => text(
            &[
                b"Refused: busy: a proposal is pending (at most ",
                Decimal::of(u64::from(limit)).as_bytes(),
                b" at once): wait for its decision",
            ],
            true,
        ),
        CapacityCause::PlacedHolds { .. }
        | CapacityCause::ProjectPlacedHolds { .. }
        | CapacityCause::PartyPlacedHolds { .. }
        | CapacityCause::Exemptions { .. }
        | CapacityCause::Tasks { .. }
        | CapacityCause::CreationFlights { .. }
        | CapacityCause::ResourceReports { .. }
        | CapacityCause::ProjectTasks { .. }
        | CapacityCause::Tree { .. }
        | CapacityCause::Delegates { .. }
        | CapacityCause::Holdings { .. }
        | CapacityCause::HoldWaiters { .. }
        | CapacityCause::References { .. }
        | CapacityCause::Funders { .. }
        | CapacityCause::Writers { .. } => text(&[b"Refused: busy"], true),
    }
}

fn subscriptions_busy(by: jig_domain_core_vocabulary::tasks::Party, limit: u32) -> Rendered {
    let task = match by {
        jig_domain_core_vocabulary::tasks::Party::Task(task) => task,
        jig_domain_core_vocabulary::tasks::Party::Person(_)
        | jig_domain_core_vocabulary::tasks::Party::Deployment { .. } => {
            return text(&[b"Refused: busy"], true);
        }
    };
    text(
        &[
            b"Refused: busy: task ",
            Decimal::of(task).as_bytes(),
            b" has reached its per-task limit of ",
            Decimal::of(u64::from(limit)).as_bytes(),
            b" standing subscriptions; unsubscribe an obsolete standing interest before adding another",
        ],
        true,
    )
}

fn inbox_busy(
    action: jig_domain_core_vocabulary::tasks::CapacityAction,
    task: u64,
    messages: u32,
    bytes: u32,
) -> Rendered {
    use jig_domain_core_vocabulary::tasks::CapacityAction;
    let (bound, recovery): (&[u8], &[u8]) = match action {
        CapacityAction::Subscription { .. } => (
            b"'s inbox cannot reserve another subscription (at most ",
            b" bytes, including reserved room); each standing subscription reserves one merged hint slot and max(result_bytes, message_bytes) bytes. Reading its hint alone does not release that reservation; unsubscribe an obsolete standing interest before adding another, or wait for other reserved answers, results and proposal decisions to arrive and be read",
        ),
        CapacityAction::Batch { .. }
        | CapacityAction::Proposal { .. }
        | CapacityAction::PersonProposal { .. }
        | CapacityAction::Message { .. }
        | CapacityAction::Source { .. }
        | CapacityAction::Introduce { .. }
        | CapacityAction::Effect { .. }
        | CapacityAction::Claim { .. }
        | CapacityAction::Release
        | CapacityAction::Place { .. }
        | CapacityAction::Move => (
            b"'s inbox is full (at most ",
            b" bytes, counting the room it keeps for the answers to its open questions, its delegates' results and a proposal's decision); room returns as those arrive and are read: retry then, or ask fewer at once",
        ),
    };
    text(
        &[
            b"Refused: busy: task ",
            Decimal::of(task).as_bytes(),
            bound,
            Decimal::of(u64::from(messages)).as_bytes(),
            b" messages and ",
            Decimal::of(u64::from(bytes)).as_bytes(),
            recovery,
        ],
        true,
    )
}

// The client's dependency phrases in one line (domain/tasks/lifecycle-endings.md, section 1, and domain/tasks/holds.md, section 7).
fn dependency_list(
    problem: &jig_domain_core_vocabulary::tasks::Problem,
    plain: &[u8],
    first: &[u8],
    next: &[u8],
    each_tail: &[u8],
    tail: &[u8],
) -> Rendered {
    let tasks = problem.blocked_by.as_deref().unwrap_or(&[]);
    if tasks.is_empty() {
        return text(&[b"Refused: ", plain], true);
    }
    let mut size = b"Refused: ".len();
    size = size.checked_add(tail.len()).expect("dependency tail");
    for (at, task) in tasks.iter().enumerate() {
        let prefix = if at == 0 { first } else { next };
        size = size
            .checked_add(prefix.len())
            .expect("dependency prefix")
            .checked_add(Decimal::of(*task).as_bytes().len())
            .expect("dependency number")
            .checked_add(each_tail.len())
            .expect("bounded dependency text");
    }
    let mut writer = Writer::new(size);
    writer.put(b"Refused: ").expect("refusal heading");
    for (at, task) in tasks.iter().enumerate() {
        writer.put(if at == 0 { first } else { next }).expect("dependency prefix");
        writer.put(Decimal::of(*task).as_bytes()).expect("dependency number");
        writer.put(each_tail).expect("dependency status");
    }
    writer.put(tail).expect("dependency tail");
    Rendered { error: true, text: writer.finish() }
}

fn notes(entries: &[jig_domain_core_vocabulary::notes::Entry], more: bool) -> Box<[u8]> {
    let tail = if more { b"\nMore notes remain.".as_slice() } else { b"\nEnd of notes.".as_slice() };
    let mut bytes = b"Notes".len().checked_add(tail.len()).expect("page framing");
    for entry in entries {
        bytes = bytes
            .checked_add(b"\nNote ".len())
            .expect("note heading")
            .checked_add(Decimal::of(entry.name).as_bytes().len())
            .expect("note identity")
            .checked_add(b" revision ".len())
            .expect("revision heading")
            .checked_add(Decimal::of(u64::from(entry.revision)).as_bytes().len())
            .expect("revision")
            .checked_add(2)
            .expect("line breaks")
            .checked_add(entry.description.len())
            .expect("description")
            .checked_add(entry.body.len())
            .expect("body")
            .checked_add(b"\nReferences:".len())
            .expect("references heading");
        for reference in &entry.references {
            bytes = bytes
                .checked_add(1)
                .expect("reference separator")
                .checked_add(Decimal::of(*reference).as_bytes().len())
                .expect("reference");
        }
    }
    let mut writer = Writer::new(bytes);
    writer.put(b"Notes").expect("page heading");
    for entry in entries {
        writer.put(b"\nNote ").expect("note heading");
        writer.put(Decimal::of(entry.name).as_bytes()).expect("note identity");
        writer.put(b" revision ").expect("revision heading");
        writer.put(Decimal::of(u64::from(entry.revision)).as_bytes()).expect("revision");
        writer.put(b"\n").expect("line break");
        writer.put(&entry.description).expect("description");
        writer.put(b"\n").expect("line break");
        writer.put(&entry.body).expect("body");
        writer.put(b"\nReferences:").expect("references heading");
        for reference in &entry.references {
            writer.put(b" ").expect("reference separator");
            writer.put(Decimal::of(*reference).as_bytes()).expect("reference");
        }
    }
    writer.put(tail).expect("page tail");
    writer.finish()
}

fn moved(task: u64, now: &jig_domain_core_vocabulary::people::Moved) -> Rendered {
    use jig_domain_core_vocabulary::people::Moved;
    match now {
        Moved::Spec { revision } => text(
            &[
                b"Moved: task ",
                Decimal::of(task).as_bytes(),
                b" is at spec revision ",
                Decimal::of(*revision).as_bytes(),
                b" now",
            ],
            true,
        ),
        Moved::Person { revision } => text(
            &[
                b"Moved: task ",
                Decimal::of(task).as_bytes(),
                b" is at person revision ",
                Decimal::of(*revision).as_bytes(),
                b" now",
            ],
            true,
        ),
        Moved::PlacedHold { revision } => {
            text(&[b"Moved: placed hold revision ", Decimal::of(*revision).as_bytes()], true)
        }
        Moved::Note { revision } => text(
            &[
                b"Moved: note ",
                Decimal::of(task).as_bytes(),
                b" is at revision ",
                Decimal::of(u64::from(*revision)).as_bytes(),
                b" now",
            ],
            true,
        ),
        Moved::Hold { revision, reason } => text(
            &[
                b"Moved: task ",
                Decimal::of(task).as_bytes(),
                b" is held at hold revision ",
                Decimal::of(*revision).as_bytes(),
                b" now, ",
                hold_reason(reason),
            ],
            true,
        ),
    }
}
fn hold_reason(reason: &jig_domain_core_vocabulary::people::HoldReason) -> &'static [u8] {
    use jig_domain_core_vocabulary::people::{FailureClass, HoldReason};
    match reason {
        HoldReason::Exceeded(value) => match value.bound {
            jig_domain_core_vocabulary::people::Bound::Reasoning => b"for its configured reasoning bound",
            jig_domain_core_vocabulary::people::Bound::Metadata => b"for its configured metadata bound",
            jig_domain_core_vocabulary::people::Bound::Items => b"for its configured answer items bound",
            jig_domain_core_vocabulary::people::Bound::Answer => b"for its configured answer bytes bound",
            jig_domain_core_vocabulary::people::Bound::Tools => b"for its configured tools bound",
            jig_domain_core_vocabulary::people::Bound::HistoryItems => b"for its configured request items bound",
            jig_domain_core_vocabulary::people::Bound::History => b"for its configured history bound",
            jig_domain_core_vocabulary::people::Bound::Window => b"for its configured window bound",
            jig_domain_core_vocabulary::people::Bound::Output => b"for its configured output bound",
        },
        HoldReason::Failures { class } => match class {
            FailureClass::Transient => b"for transient failures",
            FailureClass::Permanent => b"for permanent failures",
            FailureClass::Run => b"for run failures",
            FailureClass::Agent => b"for agent failures",
            FailureClass::Lost => b"for lost runs",
            FailureClass::Invalid => b"for invalid results",
            FailureClass::Infrastructure => b"for infrastructure failures",
        },
        HoldReason::Stalled => b"because it stalled",
        HoldReason::Dependency { .. } => b"for its dependency",
        HoldReason::Stopped => b"because it was stopped",
        HoldReason::Placed { .. } => b"Held by a placed hold",
        HoldReason::Drift => b"for drift",
        HoldReason::Effects => b"for its effects",
        HoldReason::EffectFailed => b"for a failed effect",
        HoldReason::Uncertain { .. } => b"for an uncertain effect",
        HoldReason::Budget => b"for its budget",
        HoldReason::Deadline => b"for its deadline",
        HoldReason::HoldsWaited => b"for waiting on holds",
        HoldReason::ResourceUnavailable => b"for an unavailable resource",
        HoldReason::ResourceAccess => b"for resource access",
        HoldReason::PoolLost { .. } => b"for a lost pool",
        HoldReason::Procedure => b"for its procedure",
        HoldReason::Circle => b"for a circle of waits",
        HoldReason::Waited => b"because a wait passed its bound",
    }
}

fn proposed(proposal: u64, holder: jig_domain_core_vocabulary::tasks::ProposalHolder) -> Rendered {
    use jig_domain_core_vocabulary::tasks::{ProposalHolder, ProposalKind};
    let to = match holder {
        ProposalHolder::Task(task) => text(&[b"task ", Decimal::of(task).as_bytes()], false).text,
        ProposalHolder::Person(person) => text(&[b"person ", Decimal::of(person).as_bytes()], false).text,
        ProposalHolder::Policy { kind, .. } => Box::from(match kind {
            ProposalKind::Batch => b"the project's role for batches".as_slice(),
            ProposalKind::Effect => b"the project's role for effects",
            ProposalKind::Amend => b"the project's role for amendments",
            ProposalKind::Widen => b"the project's role for widenings",
            ProposalKind::Release => b"the project's role for releases",
            ProposalKind::Settings => b"the deployment's owners",
        }),
    };
    text(&[b"Proposed ", Decimal::of(proposal).as_bytes(), b", to ", &to], false)
}

fn settings_refused(why: &jig_domain_core_vocabulary::people::Refusal) -> Rendered {
    use jig_domain_core_vocabulary::people::{Lack, LimitKind, Refusal};
    if let Refusal::Stale { newest } = why {
        return text(&[b"Settings refused: stale; newest ", Decimal::of(u64::from(*newest)).as_bytes()], true);
    }
    let words: &[u8] = if let Refusal::NotWellFormed { .. } = why {
        b"malformed set"
    } else if let Refusal::Limit { which: LimitKind::SettingsProposals } = why {
        b"pending settings proposals limit"
    } else if let Refusal::Limit { which: LimitKind::Words } = why {
        b"reason exceeds people.words; shorten the reason and propose again"
    } else if let Refusal::Authority { lacking: Lack::Approver, .. } = why {
        b"no owner to accept"
    } else {
        b"refused"
    };
    text(&[b"Settings refused: ", words], true)
}

fn note_refused(why: &jig_domain_core_vocabulary::notes::Refusal) -> Rendered {
    let why: &[u8] = match why {
        jig_domain_core_vocabulary::notes::Refusal::Busy => b"busy",
        jig_domain_core_vocabulary::notes::Refusal::Oversized => b"too large",
        jig_domain_core_vocabulary::notes::Refusal::Full => b"scope full",
        jig_domain_core_vocabulary::notes::Refusal::Exists => b"name exists",
        jig_domain_core_vocabulary::notes::Refusal::Missing => b"missing",
        jig_domain_core_vocabulary::notes::Refusal::Moved { revision } => {
            return text(&[b"Note refused: revision moved, now ", Decimal::of(u64::from(*revision)).as_bytes()], true);
        }
        jig_domain_core_vocabulary::notes::Refusal::PastEnd { lines } => {
            return text(
                &[b"Note refused: range past the end, ", Decimal::of(u64::from(*lines)).as_bytes(), b" lines"],
                true,
            );
        }
        jig_domain_core_vocabulary::notes::Refusal::PastBound { bytes, bound } => {
            return text(
                &[
                    b"Note refused: body past its bound, ",
                    Decimal::of(u64::from(*bytes)).as_bytes(),
                    b" bytes of ",
                    Decimal::of(u64::from(*bound)).as_bytes(),
                ],
                true,
            );
        }
        jig_domain_core_vocabulary::notes::Refusal::RevisionExhausted => b"revision exhausted",
        jig_domain_core_vocabulary::notes::Refusal::Headline => {
            return text(
                &[
                    b"Note refused: write the note again; for your own Now only, give headline as one line of at most ",
                    Decimal::of(u64::from(jig_domain_core_vocabulary::tasks::NOW_HEADLINE)).as_bytes(),
                    b" characters, with at least one non-space character; omit headline for other notes",
                ],
                true,
            );
        }
    };
    text(&[b"Note refused: ", why], true)
}

/// A short protocol-stand summary; applications render the complete documents.
#[must_use]
pub fn settings_answer(answer: &core::SettingsAnswer) -> Rendered {
    match answer {
        core::SettingsAnswer::Inventory(value) => text(
            &[
                b"Settings newest ",
                Decimal::of(u64::from(value.newest)).as_bytes(),
                b"; pending ",
                Decimal::of(u64::from(value.pending.len())).as_bytes(),
            ],
            false,
        ),
        core::SettingsAnswer::Setting(value) => {
            text(&[b"Setting at revision ", Decimal::of(u64::from(value.revision)).as_bytes()], false)
        }
        core::SettingsAnswer::Revision(core::reads::RevisionAnswer::Revision { revision, .. }) => {
            text(&[b"Revision ", Decimal::of(u64::from(revision.head.number)).as_bytes()], false)
        }
        core::SettingsAnswer::Revision(core::reads::RevisionAnswer::Forgotten { oldest }) => {
            text(&[b"Forgotten; oldest ", Decimal::of(u64::from(*oldest)).as_bytes()], true)
        }
        core::SettingsAnswer::Revision(core::reads::RevisionAnswer::Unknown) | core::SettingsAnswer::Unknown => {
            text(&[b"Unknown settings"], true)
        }
        core::SettingsAnswer::Revisions(value) => {
            text(&[b"Revisions: ", Decimal::of(u64::from(value.rows.len())).as_bytes(), b" rows"], false)
        }
    }
}

fn hold_owner(task: u64, hold: u64, revision: u64, owner: &jig_domain_core_vocabulary::people::HoldOwner) -> Rendered {
    let (kind, number): (&[u8], u64) = match owner {
        jig_domain_core_vocabulary::people::HoldOwner::Party { person } => (b"person ", *person),
        jig_domain_core_vocabulary::people::HoldOwner::Task { task } => (b"task ", *task),
    };
    text(
        &[
            b"task ",
            Decimal::of(task).as_bytes(),
            b" is held by hold ",
            Decimal::of(hold).as_bytes(),
            b" (revision ",
            Decimal::of(revision).as_bytes(),
            b"), placed by ",
            kind,
            Decimal::of(number).as_bytes(),
            b"; only they may release it: propose the release with the hold's revision.",
        ],
        true,
    )
}

/// A proposal read's one-line host answer (domain/engine/executors-tools.md, 1).
#[must_use]
pub fn proposal_read(answer: &core::ProposalRead) -> Rendered {
    match answer {
        core::ProposalRead::Waiting(_) => text(&[b"Proposal waiting"], false),
        core::ProposalRead::Decided(_) => text(&[b"Proposal decided"], false),
        core::ProposalRead::Unknown => text(&[b"Unknown proposal"], true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jig_domain_core_vocabulary::tasks::{Capacity, CapacityAction, CapacityCause, Party, Problem, Refusal, Status};

    const CIRCLE: &[u64] = &[3, 5, 7];
    const ENDED: &[u64] = &[4];
    const KEPT: &[u64] = &[4, 6];

    fn refusal(why: Refusal, tasks: &[u64], expected: &[u8]) {
        let problem = Problem::naming(None, why, tasks);
        assert_eq!(render(&CallPart::ControlRefused(problem)), Rendered { error: true, text: expected.into() },);
    }

    fn busy_problem(cause: CapacityCause) -> Problem {
        Problem::capacity(
            Some(2),
            Refusal::Busy,
            Capacity { project: Some(1), by: Party::Task(2), action: CapacityAction::Proposal { number: 23 }, cause },
        )
    }

    #[test]
    fn a_full_inbox_is_named_with_its_bounds_and_the_way_on() {
        for (task, expected) in [
            (2, b"Refused: busy: task 2's inbox is full (at most 8 messages and 12288 bytes, counting the room it keeps for the answers to its open questions, its delegates' results and a proposal's decision); room returns as those arrive and are read: retry then, or ask fewer at once".as_slice()),
            (5, b"Refused: busy: task 5's inbox is full (at most 8 messages and 12288 bytes, counting the room it keeps for the answers to its open questions, its delegates' results and a proposal's decision); room returns as those arrive and are read: retry then, or ask fewer at once".as_slice()),
        ] {
            let problem = busy_problem(CapacityCause::Inbox { task, messages: 8, bytes: 12288 });
            assert_eq!(
                render(&CallPart::ProposalRefused(problem)),
                Rendered { error: true, text: expected.into() }
            );
        }
    }

    #[test]
    fn subscription_refusals_name_the_limit_and_recovery() {
        for (task, cause, expected) in [
            (4, CapacityCause::Subscriptions { limit: 5 }, b"Refused: busy: task 4 has reached its per-task limit of 5 standing subscriptions; unsubscribe an obsolete standing interest before adding another".as_slice()),
            (6, CapacityCause::Subscriptions { limit: 7 }, b"Refused: busy: task 6 has reached its per-task limit of 7 standing subscriptions; unsubscribe an obsolete standing interest before adding another".as_slice()),
            (4, CapacityCause::Inbox { task: 4, messages: 8, bytes: 12288 }, b"Refused: busy: task 4's inbox cannot reserve another subscription (at most 8 messages and 12288 bytes, including reserved room); each standing subscription reserves one merged hint slot and max(result_bytes, message_bytes) bytes. Reading its hint alone does not release that reservation; unsubscribe an obsolete standing interest before adding another, or wait for other reserved answers, results and proposal decisions to arrive and be read".as_slice()),
            (6, CapacityCause::Inbox { task: 6, messages: 9, bytes: 16384 }, b"Refused: busy: task 6's inbox cannot reserve another subscription (at most 9 messages and 16384 bytes, including reserved room); each standing subscription reserves one merged hint slot and max(result_bytes, message_bytes) bytes. Reading its hint alone does not release that reservation; unsubscribe an obsolete standing interest before adding another, or wait for other reserved answers, results and proposal decisions to arrive and be read".as_slice()),
        ] {
            let problem = Problem::capacity(
                Some(task),
                Refusal::Busy,
                Capacity { project: Some(1), by: Party::Task(task), action: CapacityAction::Subscription { number: 35 }, cause },
            );
            assert_eq!(render(&CallPart::SubscriptionRefused(problem)), Rendered { error: true, text: expected.into() });
        }
        for (why, expected) in [
            (Refusal::Subscription, b"Refused: subscription".as_slice()),
            (Refusal::Reference, b"Refused: the target must be a task this one references or a live task of its project its tree's requester reads".as_slice()),
            (Refusal::State, b"Refused: state".as_slice()),
            (Refusal::Busy, b"Refused: busy".as_slice()),
        ] {
            let problem = Problem::new(Some(4), why);
            assert_eq!(
                render(&CallPart::SubscriptionRefused(problem)),
                Rendered { error: true, text: expected.into() }
            );
        }
    }

    #[test]
    fn a_pending_proposal_is_named_with_its_limit() {
        let problem = busy_problem(CapacityCause::Proposals { limit: 1 });
        assert_eq!(
            render(&CallPart::ProposalRefused(problem)),
            Rendered {
                error: true,
                text: b"Refused: busy: a proposal is pending (at most 1 at once): wait for its decision"
                    .as_slice()
                    .into()
            },
        );
    }

    #[test]
    fn a_busy_without_a_capacity_keeps_its_words() {
        refusal(Refusal::Busy, &[], b"Refused: busy");
    }

    #[test]
    fn other_capacity_causes_keep_their_busy_words() {
        for cause in [
            CapacityCause::PlacedHolds { limit: 1 },
            CapacityCause::ProjectPlacedHolds { limit: 1 },
            CapacityCause::PartyPlacedHolds { limit: 1 },
            CapacityCause::Exemptions { limit: 1 },
            CapacityCause::Tasks { limit: 1 },
            CapacityCause::CreationFlights { limit: 1 },
            CapacityCause::ResourceReports { limit: 1 },
            CapacityCause::ProjectTasks { limit: 1 },
            CapacityCause::Tree { limit: 1 },
            CapacityCause::Delegates { limit: 1 },
            CapacityCause::Holdings { limit: 1 },
            CapacityCause::HoldWaiters { limit: 1 },
            CapacityCause::References { limit: 1 },
            CapacityCause::Funders { limit: 1 },
            CapacityCause::Writers { limit: 1 },
        ] {
            assert_eq!(
                render(&CallPart::ProposalRefused(busy_problem(cause))),
                Rendered { error: true, text: b"Refused: busy".as_slice().into() }
            );
        }
    }

    #[test]
    fn a_circle_names_its_tasks_in_order() {
        refusal(Refusal::Circle { cut: false }, CIRCLE, b"Refused: these tasks would wait for one another: T3, T5, T7");
    }

    #[test]
    fn a_cut_circle_says_some_lists_are_incomplete() {
        refusal(
            Refusal::Circle { cut: true },
            CIRCLE,
            b"Refused: these tasks would wait for one another: T3, T5, T7; some task lists are incomplete",
        );
    }

    #[test]
    fn a_failed_dependency_is_named() {
        refusal(Refusal::DependencyEnded { how: Status::Failed }, ENDED, b"Refused: dependency T4 failed");
    }

    #[test]
    fn a_cancelled_dependency_is_named() {
        refusal(Refusal::DependencyEnded { how: Status::Cancelled }, ENDED, b"Refused: dependency T4 was cancelled");
    }

    #[test]
    fn a_done_dependency_is_named() {
        refusal(Refusal::DependencyEnded { how: Status::Done }, ENDED, b"Refused: T4 is done");
    }

    #[test]
    fn a_kept_task_names_each_pending_dependency() {
        refusal(Refusal::Kept, KEPT, b"Refused: kept until T4 is done, kept until T6 is done");
    }

    #[test]
    fn a_kept_task_names_its_unanswered_question() {
        refusal(Refusal::KeptQuestion { question: 12 }, &[], b"Refused: kept until question 12 is answered");
    }

    #[test]
    fn a_task_is_told_its_person_answers_the_named_question() {
        refusal(
            Refusal::PersonAnswers { question: 12 },
            &[],
            b"Refused: your person answers question 12 in their inbox",
        );
    }

    #[test]
    fn dependency_refusals_without_names_keep_their_plain_lines() {
        for (why, expected) in [
            (Refusal::Circle { cut: false }, b"Refused: these tasks would wait for one another".as_slice()),
            (Refusal::Circle { cut: true }, b"Refused: these tasks would wait for one another"),
            (Refusal::DependencyEnded { how: Status::Failed }, b"Refused: a dependency has ended"),
            (Refusal::Kept, b"Refused: kept by its dependencies"),
        ] {
            for blocked_by in [None, Some(Box::from([]))] {
                let problem = Problem { blocked_by, ..Problem::new(None, why) };
                assert_eq!(render(&CallPart::ControlRefused(problem)), Rendered { error: true, text: expected.into() },);
            }
        }
    }
}
