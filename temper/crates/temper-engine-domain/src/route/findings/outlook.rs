//! Supply current authority and funds facts to the bounded repair outlook.
use super::{Domain, Env, Filer, Limits, append, class, forge, repairing};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, bytes};
use temper_protocol_reaches::{Class, Reason};

pub(super) fn read(domain: &Domain, env: &Env<Limits>, by: Filer, row: &forge::Finding) -> Box<[u8]> {
    let repairs = match domain.forge.project_repairs(row.project) {
        Ok(repairs) => repairs,
        Err(why) => return bytes::concat(&[b"Repair: off: ", &why]),
    };
    let mut words = List::uncapped();
    append(&mut words, b"Repair: ");
    repair(&mut words, domain, env, by, row, repairs.attempts);
    let available = if let Some(triager) = repairing::triager(domain, row.project)
        && let Some(context) = domain.engine.task_delegation(triager)
    {
        Some(repairing::funds_left(context.numbers))
    } else {
        None
    };
    temper_engine_domain_reporting::outlook::render(words, &domain.forge, row, repairs, available)
}

fn repair(text: &mut List<u8>, domain: &Domain, env: &Env<Limits>, by: Filer, row: &forge::Finding, limit: u8) {
    if let Some(repair) = &row.repair {
        if repair.attempts >= limit {
            append(text, b"ask first, past its ");
            number(text, u64::from(limit));
            append(text, b" attempts");
            return;
        }
        if repair.cancelled {
            append(text, b"ask first, after goal ");
            number(text, repair.goal);
            append(text, b" was cancelled");
            return;
        }
    }
    if let Some(task) = row.escalation
        && let Some(escalation) = domain.forge.escalation(task)
    {
        if escalation.answered {
            append(text, b"answered ");
        }
        append(text, b"in escalation ");
        number(text, task);
        return;
    }
    match by {
        Filer::Party(_) => append(text, b"you decide"),
        Filer::Task(task) => class_words(text, class::for_task(domain, env, row.project, task)),
    }
}

fn class_words(text: &mut List<u8>, judged: Option<class::Judgement>) {
    let Some(judged) = judged else {
        append(text, b"asks you, even when away (no person to decide for)");
        return;
    };
    if judged.reach.decided() && !judged.room {
        append(text, b"asks you, even when away (no room for a Decided-for-you row)");
        return;
    }
    let reach = judged.reach;
    let reply: &[u8] = if judged.decides() {
        b"agents decide, then tell you"
    } else if reach.class == Class::Ask {
        b"asks you, unless you're away"
    } else {
        b"asks you, even when away"
    };
    let because: &[u8] = if reach.reason == Reason::Always {
        b" (Asks: always)"
    } else if reach.under == 0 {
        b" (work on findings)"
    } else {
        b" (routine repairs)"
    };
    append(text, reply);
    append(text, because);
}

fn number(text: &mut List<u8>, value: u64) {
    append(text, Decimal::of(value).as_bytes());
}
