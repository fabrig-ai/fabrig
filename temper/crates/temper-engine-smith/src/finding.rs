//! The finding tool (temper/docs/design/domain/agent/tools.md; domain/areas.md, 7).
use crate::{Problem, calls::Spec, json::Value};
use alloc::boxed::Box;
use temper_engine_domain::FindingCall;
use temper_engine_domain_forge as forge;

pub(crate) const SPEC: Spec = Spec {
    name: b"finding",
    description: b"Defer until {answer}, {task} or {at} (epoch ns). read_docs host-tools.",
    schema: br#"{"type":"object","properties":{"act":{"enum":["file","hand","route","backlog","drop","repair","blame","escalate","defer","list","show","proof"]},"kind":{"enum":["qa","flake","red","review","feedback"]},"severity":{"enum":["low","medium","high"]},"area":{"type":"string"},"title":{"type":"string"},"body":{"type":"string"},"number":{"type":"integer"},"proof":{"enum":["runs","test","person"]},"proof_why":{"type":"string","description":"Why depart from the kind's default at filing; 1-200 UTF-8 bytes, one line."},"why":{"type":"string","description":"1-200 UTF-8 bytes, one line."},"until":{"type":"object"},"numbers":{"type":"array","minItems":1,"maxItems":16,"uniqueItems":true,"items":{"type":"integer","minimum":1,"maximum":4294967295}},"words":{"type":"string","description":"1-4096 UTF-8 bytes."},"way":{"type":"string","minLength":1,"maxLength":32,"description":"Repair way; omit for triager's."},"commit":{"type":"string","pattern":"^([0-9a-f]{40}|[0-9a-f]{64})$"},"goal":{"type":"integer"},"reason":{"type":"string"},"state":{"type":"string"},"mine":{"type":"boolean"}},"required":["act"]}"#,
    effect: smith_domain_run::HostEffect::Write,
    whole: Some(br#"{"type":"object","properties":{"act":{"enum":["file","hand","route","backlog","drop","repair","blame","escalate","defer","list","show","proof"],"description":"The act."},"kind":{"enum":["qa","flake","red","review","feedback"],"description":"Finding kind."},"severity":{"enum":["low","medium","high"],"description":"Severity."},"area":{"type":"string","description":"Area name."},"title":{"type":"string","description":"Finding title."},"body":{"type":"string","description":"Finding body."},"number":{"type":"integer","description":"Finding number."},"proof":{"enum":["runs","test","person"]},"proof_why":{"type":"string","description":"Why depart from the kind's default at filing; 1-200 UTF-8 bytes, one line."},"why":{"type":"string","description":"Why hand, move blame or defer: one line of 1 to 200 UTF-8 bytes."},"until":{"type":"object","description":"Required for defer: one of answer, task or at.","properties":{"answer":{"type":"integer","minimum":1,"description":"Answer to an open question you asked."},"task":{"type":"integer","minimum":1,"description":"End of this task."},"at":{"type":"integer","minimum":0,"description":"Unix-epoch nanoseconds, at most six hours ahead."}}},"numbers":{"type":"array","minItems":1,"maxItems":16,"uniqueItems":true,"items":{"type":"integer","minimum":1,"maximum":4294967295},"description":"For repair and escalate: 1 to 16 distinct finding numbers, oldest first."},"words":{"type":"string","description":"Repair's words: 1 to 4,096 UTF-8 bytes."},"way":{"type":"string","minLength":1,"maxLength":32,"description":"Repair way; omit for triager's."},"answered":{"type":"integer","minimum":1,"description":"Optional for repair: the answered escalation number."},"question":{"type":"string","description":"Required for escalate: one line of 1 to 400 UTF-8 bytes."},"choices":{"type":"array","minItems":2,"maxItems":6,"items":{"type":"string"},"description":"Required for escalate: 2 to 6 choices, each one line of 1 to 120 UTF-8 bytes. Put the recommended choice first."},"context":{"type":"string","description":"Optional for escalate: 1 to 4,096 UTF-8 bytes; no line starts with Saw:, Choice:, Findings: or Group: plus a space."},"noun":{"type":"string","description":"Required for escalate: the group noun, one line of 1 to 64 UTF-8 bytes."},"phrase":{"type":"string","description":"Optional for escalate: the group phrase, one line of 1 to 180 UTF-8 bytes."},"repair":{"type":"integer","minimum":0,"maximum":5,"description":"Optional for escalate: zero-based index of the choice that starts a repair."},"because":{"enum":["class","decision"],"description":"Required for escalate: class if repair was refused by project classes; decision if asking for a person's judgment."},"commit":{"type":"string","pattern":"^([0-9a-f]{40}|[0-9a-f]{64})$","description":"Blame's landing: 40 or 64 lowercase hex digits; omit for none."},"goal":{"type":"integer","description":"Goal task."},"reason":{"type":"string","description":"Why drop it."},"state":{"type":"string","description":"State filter."},"mine":{"type":"boolean","description":"Only mine."}},"required":["act"]}"#),
    offer: crate::calls::Offer::Family(jig_domain_core::ToolFamilies::JIG.delegate),
};

#[expect(clippy::too_many_lines, reason = "the finding acts share one dispatch and member check")]
pub(crate) fn decode(value: &Value) -> Result<FindingCall, Problem> {
    let act = value.required(b"act")?.text(b"act")?;
    let fields: &[&[u8]] = match act.as_ref() {
        b"file" => &[b"act", b"kind", b"severity", b"area", b"title", b"body", b"proof", b"proof_why"],
        b"proof" => &[b"act", b"number", b"proof", b"why"],
        b"hand" => &[b"act", b"number", b"area", b"why"],
        b"route" => &[b"act", b"number", b"goal"],
        b"backlog" | b"show" => &[b"act", b"number"],
        b"drop" => &[b"act", b"number", b"reason"],
        b"repair" => &[b"act", b"numbers", b"words", b"way", b"answered"],
        b"escalate" => {
            &[b"act", b"numbers", b"question", b"context", b"choices", b"noun", b"phrase", b"repair", b"because"]
        }
        b"blame" => &[b"act", b"number", b"commit", b"why"],
        b"defer" => &[b"act", b"number", b"until", b"why"],
        b"list" => &[b"act", b"state", b"mine"],
        _ => {
            const WORDS: &[u8] =
                b"act: file, hand, route, backlog, drop, repair, blame, escalate, defer, list, show or proof";
            return Err(Problem::Range(WORDS));
        }
    };
    let Value::Object(members) = value else { return Err(Problem::Type(b"finding")) };
    for (name, _) in members {
        if !fields.contains(&name.as_ref()) {
            return Err(Problem::Range(b"finding: member does not belong to this act"));
        }
    }
    match act.as_ref() {
        b"file" => {
            let kind = match value.required(b"kind")?.text(b"kind")?.as_ref() {
                b"qa" => forge::FindingKind::Qa,
                b"flake" => forge::FindingKind::Flake,
                b"red" => forge::FindingKind::Red,
                b"review" => forge::FindingKind::Review,
                b"feedback" => forge::FindingKind::Feedback,
                _ => return Err(Problem::Range(b"kind: qa, flake, red, review or feedback")),
            };
            let severity = match value.required(b"severity")?.text(b"severity")?.as_ref() {
                b"low" => forge::Severity::Low,
                b"medium" => forge::Severity::Medium,
                b"high" => forge::Severity::High,
                _ => return Err(Problem::Range(b"severity: low, medium or high")),
            };
            let title = line(value, b"title", 200)?;
            let body = value.required(b"body")?.text(b"body")?;
            if !forge::findings::body_fits(&body) {
                return Err(Problem::Range(b"body: at most 4,096 UTF-8 bytes"));
            }
            Ok(FindingCall::File {
                kind,
                severity,
                area: match value.field(b"area")? {
                    Some(_) => Some(line(value, b"area", 32)?),
                    None => None,
                },
                title,
                body,
                proof: match value.field(b"proof")? {
                    Some(value) => Some(proof(value)?),
                    None => None,
                },
                proof_why: match value.field(b"proof_why")? {
                    Some(value) => Some(proof_why(value, b"proof_why")?),
                    None => None,
                },
            })
        }
        b"proof" => Ok(FindingCall::Triage {
            number: number(value)?,
            act: forge::Triage::Proof(forge::ProofAct {
                proof: proof(value.required(b"proof")?)?,
                why: proof_why(value.required(b"why")?, b"why")?,
            }),
        }),
        b"hand" => Ok(FindingCall::Hand {
            number: number(value)?,
            area: line(value, b"area", 32)?,
            why: line(value, b"why", 200)?,
        }),
        b"route" => {
            let goal = value.required(b"goal")?.number(b"goal")?;
            if goal == 0 {
                return Err(Problem::Range(b"goal"));
            }
            Ok(FindingCall::Triage { number: number(value)?, act: forge::Triage::Route(goal) })
        }
        b"backlog" => Ok(FindingCall::Triage { number: number(value)?, act: forge::Triage::Backlog }),
        b"drop" => {
            let reason = value.required(b"reason")?.text(b"reason")?;
            if !forge::findings::reason_fits(&reason) {
                return Err(Problem::Range(b"reason: 1 to 400 UTF-8 bytes"));
            }
            Ok(FindingCall::Triage { number: number(value)?, act: forge::Triage::Drop(reason) })
        }
        b"repair" => repair(value),
        b"escalate" => escalate(value),
        b"blame" => {
            let landing = match value.field(b"commit")? {
                Some(value) => Some(
                    crate::forge::commit(value, b"commit")
                        .or(Err(Problem::Range(b"commit: 40 or 64 lowercase hex digits")))?,
                ),
                None => None,
            };
            Ok(FindingCall::Triage {
                number: number(value)?,
                act: forge::Triage::Blame(forge::BlameAct { landing, why: line(value, b"why", 200)? }),
            })
        }
        b"defer" => {
            let why = line(value, b"why", 200)?;
            if skein_lib::bytes::find(&why, b"\xe2\x80\xa8").is_some()
                || skein_lib::bytes::find(&why, b"\xe2\x80\xa9").is_some()
            {
                return Err(Problem::Range(b"why: one line of 1 to 200 UTF-8 bytes, no control characters"));
            }
            Ok(FindingCall::Defer {
                number: number(value)?,
                until: crate::calls::defer_until(value.required(b"until")?)?,
                why,
            })
        }
        b"list" => {
            let state = match optional_text(value, b"state")?.as_deref() {
                Some(b"new") => Some(forge::FindingState::New),
                Some(b"routed") => Some(forge::FindingState::Routed),
                Some(b"backlog") => Some(forge::FindingState::Backlog),
                Some(b"dropped") => Some(forge::FindingState::Dropped),
                Some(b"claimed") => Some(forge::FindingState::Claimed),
                None => None,
                Some(_) => return Err(Problem::Range(b"state: new, routed, backlog, dropped or claimed")),
            };
            let mine = match value.field(b"mine")? {
                Some(value) => value.boolean(b"mine")?,
                None => false,
            };
            Ok(FindingCall::List { state, mine })
        }
        b"show" => Ok(FindingCall::Show { number: number(value)? }),
        _ => unreachable!("act checked above"),
    }
}
mod render;
pub(crate) use render::{owner, render};

fn proof(value: &Value) -> Result<forge::FindingProof, Problem> {
    match value.text(b"proof")?.as_ref() {
        b"runs" => Ok(forge::FindingProof::Runs),
        b"test" => Ok(forge::FindingProof::Test),
        b"person" => Ok(forge::FindingProof::Person),
        _ => Err(Problem::Range(b"proof: runs, test or person")),
    }
}

fn proof_why(value: &Value, name: &'static [u8]) -> Result<Box<[u8]>, Problem> {
    let why = value.text(name)?;
    if !forge::findings::proof_why_fits(&why) {
        let rule: &[u8] = if name == b"proof_why" {
            b"proof_why: one line of 1 to 200 UTF-8 bytes, no control characters"
        } else {
            b"why: one line of 1 to 200 UTF-8 bytes, no control characters"
        };
        return Err(Problem::Range(rule));
    }
    Ok(why)
}

fn numbers(value: &Value) -> Result<(u32, Box<[u32]>), Problem> {
    let numbers = value.required(b"numbers")?.array(b"numbers")?;
    if numbers.is_empty() || numbers.len() > 16 {
        return Err(Problem::Range(b"numbers: 1 to 16 distinct finding numbers"));
    }
    let mut checked = skein_lib::List::with_capacity(16);
    for value in numbers {
        let number = value.small(b"numbers")?;
        if number == 0 || checked.as_slice().contains(&number) {
            return Err(Problem::Range(b"numbers: 1 to 16 distinct finding numbers"));
        }
        checked.push(number).expect("bounded repair numbers");
    }
    let number = *checked.as_slice().first().expect("nonempty repair numbers");
    let more = checked.as_slice().get(1..).expect("first repair number").into();
    Ok((number, more))
}

fn repair(value: &Value) -> Result<FindingCall, Problem> {
    let (number, more) = numbers(value)?;
    let words = value.required(b"words")?.text(b"words")?;
    if words.is_empty() || !forge::findings::body_fits(&words) {
        return Err(Problem::Range(b"words: 1 to 4,096 UTF-8 bytes"));
    }
    let answered = match value.field(b"answered")? {
        Some(value) => {
            let number = value.number(b"answered")?;
            if number == 0 {
                return Err(Problem::Range(b"answered"));
            }
            Some(number)
        }
        None => None,
    };
    let way = match value.field(b"way")? {
        Some(_) => Some(line(value, b"way", 32)?),
        None => None,
    };
    Ok(FindingCall::Triage { number, act: forge::Triage::Repair(forge::RepairAct { more, words, way, answered }) })
}

fn escalate(value: &Value) -> Result<FindingCall, Problem> {
    let (number, more) = numbers(value)?;
    let choices = value.required(b"choices")?.array(b"choices")?;
    if !(2..=6).contains(&choices.len()) {
        return Err(Problem::Range(b"choices"));
    }
    let mut checked = skein_lib::List::with_capacity(6);
    for choice in choices {
        checked.push(choice.text(b"choices")?).expect("bounded choices");
    }
    let repair = match value.field(b"repair")? {
        Some(value) => {
            let Ok(place) = u8::try_from(value.number(b"repair")?) else { return Err(Problem::Range(b"repair")) };
            Some(place)
        }
        None => None,
    };
    let because = match value.required(b"because")?.text(b"because")?.as_ref() {
        b"class" => forge::Because::Class,
        b"decision" => forge::Because::Decision,
        _ => return Err(Problem::Range(b"because: class or decision")),
    };
    let act = forge::EscalateAct {
        more,
        question: value.required(b"question")?.text(b"question")?,
        context: escalation_optional(value, b"context")?,
        choices: checked.into_boxed(),
        noun: value.required(b"noun")?.text(b"noun")?,
        phrase: escalation_optional(value, b"phrase")?,
        repair,
        because,
    };
    if let Some(member) = act.malformed(number) {
        return Err(Problem::Range(member));
    }
    Ok(FindingCall::Triage { number, act: forge::Triage::Escalate(act) })
}

fn escalation_optional(value: &Value, name: &'static [u8]) -> Result<Box<[u8]>, Problem> {
    match optional_text(value, name)? {
        Some(words) if words.is_empty() => Err(Problem::Range(name)),
        Some(words) => Ok(words),
        None => Ok(Box::default()),
    }
}

fn optional_text(value: &Value, name: &'static [u8]) -> Result<Option<Box<[u8]>>, Problem> {
    match value.field(name)? {
        Some(value) => Ok(Some(value.text(name)?)),
        None => Ok(None),
    }
}
fn number(value: &Value) -> Result<u32, Problem> {
    let number = value.required(b"number")?.small(b"number")?;
    if number == 0 {
        return Err(Problem::Range(b"number"));
    }
    Ok(number)
}
fn line(value: &Value, name: &'static [u8], bound: u32) -> Result<Box<[u8]>, Problem> {
    let text = value.required(name)?.text(name)?;
    if !forge::settings::words_fit(&text, bound) {
        let rule: &[u8] = match name {
            b"area" => b"area: 1 to 32 UTF-8 bytes, no control characters",
            b"way" => b"way: 1 to 32 UTF-8 bytes, no control characters",
            b"title" => b"title: 1 to 200 UTF-8 bytes, no control characters",
            b"why" => b"why: one line of 1 to 200 UTF-8 bytes, no control characters",
            _ => unreachable!("finding line field"),
        };
        return Err(Problem::Range(rule));
    }
    Ok(text)
}
