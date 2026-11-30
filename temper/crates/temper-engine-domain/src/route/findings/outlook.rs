//! A landed red's outlook is computed for its holder at each read (temper/docs/design/domain/red-findings.md, 4).
use super::{Domain, Env, Filer, Limits, append, class, forge, repairing};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, bytes};
use temper_protocol_reaches::{Class, Reason};

const OUTLOOK_BYTES: usize = 1024;

pub(super) fn read(domain: &Domain, env: &Env<Limits>, by: Filer, row: &forge::Finding) -> Box<[u8]> {
    let project = row.project;
    let repairs = match domain.forge.project_repairs(project) {
        Ok(repairs) => repairs,
        Err(why) => return bytes::concat(&[b"Repair: off: ", &why]),
    };
    let mut words = List::uncapped();
    append(&mut words, b"Repair: ");
    repair(&mut words, domain, env, by, row, repairs.attempts);
    attempts(&mut words, row.repair.as_ref(), repairs.attempts);
    live_goals(&mut words, &domain.forge, project, repairs.goals);
    funds(&mut words, domain, project, repairs.goal.budget);
    if words.as_slice().len() <= OUTLOOK_BYTES {
        words.into_boxed()
    } else {
        bytes::utf8_prefix(words.as_slice(), OUTLOOK_BYTES).into()
    }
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

fn attempts(text: &mut List<u8>, repair: Option<&forge::FindingRepair>, limit: u8) {
    append(text, b"\nAttempts: ");
    number(
        text,
        u64::from(match repair {
            Some(repair) => repair.attempts,
            None => 0,
        }),
    );
    append(text, b" of ");
    number(text, u64::from(limit));
    if let Some(repair) = repair {
        if repair.until.is_some() {
            append(text, b"; goal ");
            number(text, repair.goal);
            append(text, b" is live");
        } else if repair.cancelled {
            append(text, b"; the last, goal ");
            number(text, repair.goal);
            append(text, b", was cancelled");
        } else if !repair.failing.is_empty() {
            append(text, b"; the last, goal ");
            number(text, repair.goal);
            append(text, b", still failed ");
            number(text, u64::try_from(repair.failing.len()).expect("bounded failing ids"));
            append(text, b" of its tests");
        }
    }
}

fn live_goals(text: &mut List<u8>, forge: &forge::Domain, project: u32, cap: u8) {
    let live = forge.live_repair_goals(project);
    append(text, b"\nRepair goals live: ");
    number(text, u64::from(live.len()));
    append(text, b" of ");
    number(text, u64::from(cap));
    if !live.is_empty() {
        append(text, b" (");
        for (at, (&goal, ())) in live.iter().enumerate() {
            if at != 0 {
                append(text, b", ");
            }
            append(text, b"goal ");
            number(text, goal);
        }
        append(text, b")");
    }
}

fn funds(text: &mut List<u8>, domain: &Domain, project: u32, budget: u64) {
    if let Some(triager) = repairing::triager(domain, project)
        && let Some(context) = domain.engine.core().tasks.delegation(triager)
    {
        append(text, b"\nFunds: the triager's period leaves ");
        number(text, repairing::funds_left(context.numbers));
        append(text, b", a repair takes ");
        number(text, budget);
    } else {
        append(text, b"\nFunds: no triager stands in project ");
        number(text, u64::from(project));
    }
}

fn number(text: &mut List<u8>, value: u64) {
    append(text, Decimal::of(value).as_bytes());
}
