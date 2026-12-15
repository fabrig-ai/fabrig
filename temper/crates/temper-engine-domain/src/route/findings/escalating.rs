//! Make a finding holder's question in the decision that links its findings (domain/escalations.md, 2–3).
use super::{Decision, Domain, Env, Filer, FindingRefusal, Limits, Work, class, forge, forge_route, tasks};
use alloc::boxed::Box;
use jig_domain_contract::{
    Ask, Connector, Up,
    procedures::{self, PersonQuestion, PersonQuestionRefused, QuestionBy},
    settings::Roster,
};
use skein_lib::{Decimal, List, Queue};
use temper_engine_domain_reporting::findings;

const REPORT_BYTES: u32 = 4096;

#[expect(clippy::too_many_arguments, reason = "the admitted caller and decision accompany the escalation")]
pub(super) fn escalate(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    by: Filer,
    project: u32,
    number: u32,
    act: &forge::EscalateAct,
    roster: Option<&Roster>,
    caller: Option<&tasks::RunContext>,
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
        (Filer::Task(task), forge::Because::Class) => match class::for_task(domain, env, project, caller) {
            Some(judged) if judged.decides() => return Err(class::refusal(project, number, &act.more, true)),
            Some(judged) if judged.room => Some(judged.row(project, task, env.wall, act.question.clone())),
            Some(_) | None => None,
        },
        (Filer::Task(_), forge::Because::Decision)
        | (Filer::Party(_), forge::Because::Class | forge::Because::Decision) => None,
    };
    let culprit = person_address(culprit(&domain.forge, project, numbers.as_slice()));
    let fallback = match by {
        Filer::Task(_) => match caller {
            Some(row) => person_address(crate::route::decided::person(domain.config.forge_connector, row)),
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
    let task = match make(domain, env, decision, by, project, first, words.clone()) {
        Err(_)
            if let Some(other) = fallback
                && other != first =>
        {
            make(domain, env, decision, by, project, other, words)?
        }
        result => result?,
    };
    let repair = match act.repair {
        Some(place) => act.choices.get(usize::from(place)).cloned(),
        None => None,
    };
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
    decision: &mut Decision,
    by: Filer,
    project: u32,
    address: tasks::PersonAddress,
    words: Box<[u8]>,
) -> Result<u64, FindingRefusal> {
    let by = match by {
        Filer::Task(task) => QuestionBy::Task(task),
        Filer::Party(party) => QuestionBy::Party(party),
    };
    // The pending question belongs to this token until jig's same-decision answer.
    let request = domain.fresh_part();
    let connector = Connector(domain.config.forge_connector);
    let up = Up::Procedures(procedures::Up::MakePersonQuestion(Box::new(PersonQuestion {
        request,
        by,
        project,
        address,
        words,
        report: REPORT_BYTES,
    })));
    let mut outputs = forge_route::step_engine(domain, env, jig_domain_core::Event::Connector(connector, up));
    let mut forward = Queue::uncapped();
    let mut result = None;
    while let Some(output) = outputs.pop() {
        if let jig_domain_core::Request::Ask(
            source,
            Ask::Procedures(procedures::Ask::PersonQuestionMade { request: answered, made }),
        ) = output
        {
            assert_eq!((source, answered), (connector, request), "the pending question's answer");
            assert!(result.replace(made).is_none(), "one terminal for the question");
        } else {
            forward.push(output);
        }
    }
    crate::route::route_engine_requests(domain, env, decision, forward);
    match result.expect("the procedures port answers a question make") {
        Ok(number) => Ok(number),
        Err(PersonQuestionRefused::Task(why)) => Err(refused(why)),
        Err(PersonQuestionRefused::Party(why)) => Err(party_refused(why)),
    }
}

fn person_address(person: Option<u64>) -> Option<tasks::PersonAddress> {
    match person {
        Some(person) => Some(tasks::PersonAddress::Person(person)),
        None => None,
    }
}

fn culprit(domain: &forge::Domain, project: u32, numbers: &[u32]) -> Option<u64> {
    findings::culprit(domain, project, numbers)
}

fn question(project: u32, numbers: &[u32], act: &forge::EscalateAct) -> Box<[u8]> {
    findings::question(project, numbers, act)
}

fn refused(why: tasks::Refusal) -> FindingRefusal {
    FindingRefusal::Words(why.words())
}

pub(crate) fn saved(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, record: &jig_domain_core::Record) {
    let jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)) = record else { return };
    let tasks::Phase::Ended(ending) = &row.phase else { return };
    let report = match ending {
        tasks::Ending::Done(tasks::TaskResult::Report { words, .. }) => Some(words.as_ref()),
        tasks::Ending::Done(_) | tasks::Ending::Failed { .. } | tasks::Ending::Cancelled { .. } => None,
    };
    let Some(escalation) = domain.forge.escalation(row.number).cloned() else { return };
    if escalation.answered {
        return;
    }
    let mut out = Queue::uncapped();
    domain.forge.end_escalation(&env.limits.forge, row.number, report, &mut out);
    let roster = super::roster(domain, env, escalation.project);
    for &number in &escalation.findings {
        if super::holds(domain, escalation.project, number, escalation.by, roster.as_ref()) == Ok(true)
            && let Some(finding) = domain.forge.finding(escalation.project, number)
            && finding.state == forge::FindingState::New
            && finding.cleared.is_none()
        {
            let recipient = super::holdings::new_recipient(domain, finding, roster.as_ref());
            super::holdings::reassign(domain, env, (escalation.project, number), recipient, &mut out);
        }
    }
    forge_route::outputs(domain, env, decision, &mut out);
}

fn party_refused(why: jig_domain_core_vocabulary::people::Refusal) -> FindingRefusal {
    findings::party_refused(why)
}
