//! Make a finding holder's question in the decision that links its findings (domain/escalations.md, 2–3).
use super::{Decision, Domain, Env, Filer, FindingRefusal, Limits, Work, append, class, forge, forge_route, tasks};
use alloc::boxed::Box;
use jig_domain_contract::{procedures, settings::Roster};
use skein_lib::{Decimal, List, Queue};

const REPORT_BYTES: u32 = 4096;

pub(super) fn escalate(
    domain: &mut Domain,
    env: &Env<Limits>,
    by: Filer,
    project: u32,
    number: u32,
    act: &forge::EscalateAct,
    roster: Option<&Roster>,
) -> Result<u64, FindingRefusal> {
    if let Some(member) = act.malformed(number) {
        return Err(FindingRefusal::Words(member.into()));
    }
    let mut numbers = List::with_capacity(16);
    for &number in core::slice::from_ref(&number).iter().chain(&act.more) {
        if !super::holds(domain, project, number, by, roster)? {
            let row = domain.forge.finding(project, number).expect("finding holder checked");
            let why = FindingRefusal::NotYours(super::holder(domain, project, row.area.as_deref(), roster));
            return Err(FindingRefusal::Words(why.words(project, number, b"")));
        }
        numbers.push(number).expect("bounded escalation findings");
    }
    domain.forge.check_escalation(project, numbers.as_slice())?;
    let asked = match (by, act.because) {
        (Filer::Task(task), forge::Because::Class) => match class::for_task(domain, env, project, task) {
            Some(judged) if judged.decides() => return Err(class::refusal(project, number, &act.more, true)),
            Some(judged) if judged.room => Some(judged.row(project, task, env.wall, act.question.clone())),
            Some(_) | None => None,
        },
        (Filer::Task(_), forge::Because::Decision)
        | (Filer::Party(_), forge::Because::Class | forge::Because::Decision) => None,
    };
    let culprit = person_address(culprit(&domain.forge, project, numbers.as_slice()));
    let fallback = match by {
        Filer::Task(task) => match domain.engine.task_context(task) {
            Some(row) => person_address(crate::route::decided::person(domain.config.forge_connector, &row)),
            None => None,
        },
        Filer::Party(_) => Some(tasks::PersonAddress::Role(0)),
    };
    let Some(first) = culprit.or(fallback) else {
        let Filer::Task(task) = by else { unreachable!("a party has the owners to ask") };
        return Err(FindingRefusal::Words(skein_lib::bytes::concat(&[
            b"task ",
            Decimal::of(task).as_bytes(),
            b" has no person to ask",
        ])));
    };
    let words = question(project, numbers.as_slice(), act);
    let (task, made) = match make(domain, env, by, project, first, words.clone()) {
        Err(_)
            if let Some(other) = fallback
                && other != first =>
        {
            make(domain, env, by, project, other, words)?
        }
        result => result?,
    };
    let repair = match act.repair {
        Some(place) => act.choices.get(usize::from(place)).cloned(),
        None => None,
    };
    crate::route::forge_procedure(domain, made);
    domain.work.push(Work::EscalateFindings(forge::Escalation {
        task,
        project,
        by,
        findings: numbers.into_boxed(),
        repair,
        answered: false,
    }));
    if let Some(row) = asked {
        domain.work.push(Work::RecordFindingDecision(row));
    }
    Ok(task)
}

fn make(
    domain: &mut Domain,
    env: &Env<Limits>,
    by: Filer,
    project: u32,
    address: tasks::PersonAddress,
    words: Box<[u8]>,
) -> Result<(u64, procedures::Up), FindingRefusal> {
    let limits = crate::core_limits(&env.limits);
    let task = match by {
        Filer::Task(task) => task,
        Filer::Party(person) => {
            return match domain.engine.prepare_party_person(
                &env.with(limits),
                project,
                person,
                address,
                words,
                REPORT_BYTES,
            ) {
                Ok(made) => Ok(made),
                Err(why) => Err(party_refused(why)),
            };
        }
    };
    let context = domain.engine.task_delegation(task).ok_or(refused(tasks::Refusal::Tree))?;
    let seed = super::super::seeds::forge_reply(domain, env, procedures::SeedAsk::ApplicationDelegate { task })
        .ok_or(refused(tasks::Refusal::Tree))?;
    let number = seed.number();
    let spec = tasks::Spec { words, job: None, asks: false, parameters: Box::new([]), inputs: Box::new([]) };
    let made = match seed.person(task, &context, address, spec, tasks::Contract::Report { words: REPORT_BYTES }) {
        Ok(made) => made,
        Err(why) => return Err(refused(why)),
    };
    if let Err(why) = domain.engine.check_connector_make(&limits, &made) {
        return Err(refused(why));
    }
    Ok((number, made))
}

fn person_address(person: Option<u64>) -> Option<tasks::PersonAddress> {
    match person {
        Some(person) => Some(tasks::PersonAddress::Person(person)),
        None => None,
    }
}

fn culprit(domain: &forge::Domain, project: u32, numbers: &[u32]) -> Option<u64> {
    let mut person = None;
    for &number in numbers {
        let blame = domain.finding(project, number)?.blame.as_ref()?;
        let mut found = None;
        for landing in &blame.landings {
            for goal in &landing.goals {
                if let Some(named) = goal.person {
                    if person.is_some() && person != Some(named) {
                        return None;
                    }
                    found = Some(named);
                    person = found;
                }
            }
        }
        found?;
    }
    person
}

fn question(project: u32, numbers: &[u32], act: &forge::EscalateAct) -> Box<[u8]> {
    let mut text = List::uncapped();
    append(&mut text, &act.question);
    append(&mut text, b"\n\n");
    if !act.context.is_empty() {
        append(&mut text, &act.context);
        append(&mut text, b"\n\n");
    }
    for (at, choice) in act.choices.iter().enumerate() {
        append(&mut text, b"Choice: ");
        append(&mut text, choice);
        if at == 0 {
            append(&mut text, b" (recommended)");
        }
        append(&mut text, b"\n");
    }
    append(&mut text, b"Findings:");
    let project = Decimal::of(u64::from(project));
    for &number in numbers {
        append(&mut text, b" ");
        append(&mut text, project.as_bytes());
        append(&mut text, b"/");
        append(&mut text, Decimal::of(u64::from(number)).as_bytes());
    }
    append(&mut text, b"\nGroup: ");
    append(&mut text, &act.noun);
    if !act.phrase.is_empty() {
        append(&mut text, " · ".as_bytes());
        append(&mut text, &act.phrase);
    }
    text.into_boxed()
}

fn refused(why: tasks::Refusal) -> FindingRefusal {
    FindingRefusal::Words(why.words())
}

pub(crate) fn saved(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, record: &jig_domain_core::Record) {
    let jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)) = record else { return };
    let tasks::Phase::Ended(ending) = &row.phase else { return };
    let report = match ending {
        tasks::Ending::Done(tasks::TaskResult::Report { words }) => Some(words.as_ref()),
        tasks::Ending::Done(_) | tasks::Ending::Failed { .. } | tasks::Ending::Cancelled { .. } => None,
    };
    let mut out = Queue::uncapped();
    domain.forge.end_escalation(&env.limits.forge, row.number, report, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}

fn party_refused(why: jig_domain_core_vocabulary::people::Refusal) -> FindingRefusal {
    use jig_domain_core_vocabulary::people::{LimitKind, Refusal};
    let why: &[u8] = match why {
        Refusal::Judged { why, .. } | Refusal::Recipe { words: why } => return FindingRefusal::Words(why),
        Refusal::Unknown => b"unknown",
        Refusal::Role { .. } => b"role",
        Refusal::Authority { .. } => b"outside authority",
        Refusal::NoEscalationHolder => b"no escalation holder",
        Refusal::NotOffered => b"not offered",
        Refusal::NotWellFormed { .. } => b"not well formed",
        Refusal::Limit { which: LimitKind::Spec } => b"spec",
        Refusal::Limit { which: LimitKind::Contract } => b"contract",
        Refusal::Limit { .. } => b"limit",
        Refusal::Full { .. } => b"full",
        Refusal::Ended { .. } => b"ended",
        Refusal::Kept { .. } => b"kept",
        Refusal::Forgotten { .. } | Refusal::Stale { .. } | Refusal::Moved { .. } => b"moved",
        Refusal::Taken { .. } => b"taken",
        Refusal::NameTaken => b"name taken",
        Refusal::Circle { .. } => b"dependency circle",
        Refusal::Dependency { .. } => b"dependency",
        Refusal::Llm { .. }
        | Refusal::Provider
        | Refusal::Account { .. }
        | Refusal::AccountMove { .. }
        | Refusal::LoginUnderWay
        | Refusal::ProgramNameReserved
        | Refusal::NoTerminal
        | Refusal::NotLending
        | Refusal::SignInRedirect { .. }
        | Refusal::Unlinked { .. }
        | Refusal::NotRequester { .. }
        | Refusal::NotWaiting
        | Refusal::NoFurther
        | Refusal::QuestionAnswered { .. }
        | Refusal::Concluded { .. }
        | Refusal::KeyConflict
        | Refusal::LiveTasks { .. }
        | Refusal::NotAPerson { .. } => unreachable!("making a person task in a project"),
    };
    FindingRefusal::Words(skein_lib::bytes::concat(&[b"Refused: ", why]))
}
