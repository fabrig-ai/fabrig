//! Way starts and their values (temper/docs/design/client/ctl/ways.md, 1).
use crate::jig::{
    argv::{self, Usage},
    call::{Call, Value, Values},
    rows,
    table::{Keyed, Kind, Occurs, Reach, Tool, flag, positional, repeated},
};
use alloc::boxed::Box;
use skein_lib::{List, Set, bytes};
use temper_client_protocol_wire::v1 as w;

const PROJECT: crate::jig::table::Argument =
    flag(b"project", b"PROJECT", Kind::Project { empty: false }, Occurs::Required, b"The project");
pub(crate) const START: Tool = Tool {
    name: b"work start",
    line: b"Start a piece of work in one of the project's ways",
    prints: b"`done: task N`, the way and any ignored values",
    result: b"work_start",
    forms: &[&[
        PROJECT,
        positional(
            b"text",
            b"TEXT",
            Kind::Text,
            Occurs::Required,
            b"The work's words; the first line is its title, warned past 60 characters",
        ),
        flag(
            b"repository",
            b"OWNER/NAME",
            Kind::Literal,
            Occurs::Optional,
            b"For ways that hold a branch or make a change; required with several writable repositories",
        ),
        flag(b"way", b"NAME", Kind::Literal, Occurs::Optional, b"An offered way, at most 32 bytes; no --into"),
        flag(
            b"into",
            b"TASK",
            Kind::Number,
            Occurs::Optional,
            b"Add to this work using its gathering's recipe; no --way",
        ),
        flag(
            b"from",
            b"BRANCH[@COMMIT]",
            Kind::Literal,
            Occurs::Optional,
            b"A pushed branch, 1 to 1024 bytes; take its head or give a 40- or 64-digit hexadecimal commit",
        ),
        rows::WORK_BUDGET,
        crate::jig::table::Argument {
            line: b"Take all you may give from your pool, or all the gathering has left with --into",
            ..rows::WORK_ALLOWED
        },
        repeated(
            b"after",
            b"TASK",
            Kind::Number,
            w::CEILINGS.start_work_after,
            b"Wait on this task; repeatable, each task once, in order",
        ),
        rows::WORK_DEADLINE,
        rows::WORK_NO_DEADLINE,
        rows::WORK_PRIORITY,
        rows::MODEL,
        rows::EFFORT,
        rows::SPEED,
        rows::CI,
        rows::UP_TO_DATE,
        rows::APPROVAL,
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 6,
    notes: b"Give --budget AMOUNT or --as-allowed. With neither --way nor --into, the project chooses its default: the first offered way taking diff with --from, the default way otherwise.
Use way list to see the project's ways and the inputs each takes.
--effort and --speed need --model.\n",
};
pub(crate) const LIST: Tool = Tool {
    name: b"way list",
    line: b"Read a project's offered ways",
    prints: b"The state of .temper/, any refusal and the offered ways with their defaults",
    result: b"ways",
    forms: &[&[PROJECT]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 1,
    notes: b"--json prints the way catalog as the engine supplies it.\n",
};
pub(crate) const UPDATE: Tool = Tool {
    name: b"way update",
    line: b"Move your work to its way's newest revision",
    prints: b"The revision it moved to, or the refusal",
    result: b"way_update",
    forms: &[&[positional(b"task", b"TASK", Kind::Number, Occurs::Required, b"The work's root task")]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 1,
    notes: b"Only the work's requester can move it.\n",
};

pub(super) fn row(call: &Call) -> &Tool {
    crate::table::TOOLS.get(usize::from(call.tool)).expect("parsed tool")
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Start {
    Chat,
    Work,
}
pub(super) fn starting(row: &Tool) -> Option<Start> {
    match row.name {
        b"chat start" => Some(Start::Chat),
        b"work start" => Some(Start::Work),
        _ => None,
    }
}
fn index(call: &Call, name: &[u8]) -> Option<usize> {
    for (index, argument) in row(call).forms.get(usize::from(call.form))?.iter().enumerate() {
        if argument.name == name {
            return Some(index);
        }
    }
    None
}
fn argument(call: &Call, name: &[u8]) -> Option<u8> {
    u8::try_from(index(call, name)?).ok()
}
fn invalid(call: &Call, name: &[u8]) -> Usage {
    Usage::Kind { tool: call.tool, form: call.form, argument: argument(call, name).expect("flag belongs to tool") }
}
fn slot<'a>(call: &'a Call, name: &[u8]) -> Option<&'a Values> {
    call.values.get(index(call, name)?)?.as_ref()
}
fn one<'a>(call: &'a Call, name: &[u8]) -> Option<&'a Value> {
    match slot(call, name)? {
        Values::One(value) => Some(value),
        Values::Many(_) => None,
    }
}
fn many<'a>(call: &'a Call, name: &[u8]) -> Option<&'a [Value]> {
    match slot(call, name)? {
        Values::Many(values) => Some(values),
        Values::One(_) => None,
    }
}
fn number(call: &Call, name: &[u8]) -> Option<u64> {
    let Value::Number(number) = one(call, name)? else { return None };
    Some(*number)
}
pub(super) fn text<'a>(call: &'a Call, name: &[u8]) -> Option<&'a [u8]> {
    let Value::Text(text) = one(call, name)? else { return None };
    Some(text)
}
fn yes(call: &Call, name: &[u8]) -> Option<bool> {
    let Value::Word(word) = one(call, name)? else { return None };
    Some(*word == 0)
}
fn has(call: &Call, name: &[u8]) -> bool {
    slot(call, name).is_some()
}
fn pair(call: &Call, a: &[u8], b: &[u8]) -> Result<(), Usage> {
    if has(call, a) && has(call, b) {
        return Err(Usage::Together {
            tool: call.tool,
            form: call.form,
            first: argument(call, a).expect("present"),
            second: argument(call, b).expect("present"),
        });
    }
    Ok(())
}
fn require(call: &Call, name: &[u8]) -> Usage {
    Usage::Missing { tool: call.tool, form: call.form, argument: argument(call, name).expect("flag belongs to tool") }
}
fn repository(name: &[u8]) -> Option<w::DraftRepository> {
    let at = bytes::find(name, b"/")?;
    let (owner, tail) = name.split_at_checked(at)?;
    let name = tail.get(1..)?;
    if owner.is_empty() || name.is_empty() || name.contains(&b'/') {
        return None;
    }
    Some(w::DraftRepository { owner: owner.into(), name: name.into() })
}
fn source(text: &[u8]) -> Option<(&[u8], Option<&[u8]>)> {
    let mut at = None;
    for (index, byte) in text.iter().enumerate().rev() {
        if *byte == b'@' {
            at = Some(index);
            break;
        }
    }
    let (branch, at) = match at {
        Some(separator) => {
            let (branch, tail) = text.split_at_checked(separator)?;
            let commit = tail.get(1..)?;
            if commit.len() != 40 && commit.len() != 64 {
                return None;
            }
            for byte in commit {
                if !byte.is_ascii_hexdigit() {
                    return None;
                }
            }
            (branch, Some(commit))
        }
        None => (text, None),
    };
    if branch.is_empty() || branch.len() > usize::try_from(w::CEILINGS.work_from_branch).expect("branch bound") {
        return None;
    }
    Some((branch, at))
}

fn approval(text: &[u8]) -> Option<w::WorkApproval> {
    let (role, tail) = text.split_at_checked(bytes::find(text, b":")?)?;
    let role = if role == b"owner" { 0 } else { u32::try_from(bytes::decimal(role)?).ok()? };
    let people = u32::try_from(bytes::decimal(tail.get(1..)?)?).ok()?;
    if !(1..=16).contains(&people) {
        return None;
    }
    Some(w::WorkApproval { role, people, freshness: w::WorkFreshness::Clean })
}
fn approvals(call: &Call) -> Result<Option<List<w::WorkApproval>>, Usage> {
    let Some(values) = many(call, b"approval") else { return Ok(None) };
    let most = w::CEILINGS.start_work_approvals_some;
    let mut rows = List::with_capacity(most);
    let mut roles = Set::with_capacity(most);
    for value in values {
        let Value::Text(text) = value else { return Err(invalid(call, b"approval")) };
        if text.as_ref() == b"none" && values.len() == 1 {
            break;
        }
        let row = approval(text).ok_or(invalid(call, b"approval"))?;
        if roles.insert(row.role) != Ok(true) || rows.push(row).is_err() {
            return Err(invalid(call, b"approval"));
        }
    }
    Ok(Some(rows))
}

pub(crate) fn selects_ways(call: &Call) -> bool {
    match starting(row(call)) {
        Some(Start::Work) => !has(call, b"way") && !has(call, b"into"),
        Some(Start::Chat) => !template(call),
        None => false,
    }
}
pub(super) fn template(call: &Call) -> bool {
    template_selector(call).is_some()
}
pub(super) fn template_selector(call: &Call) -> Option<&Value> {
    one(call, b"template")
}

fn after(call: &Call) -> Result<List<u64>, Usage> {
    let mut after = List::with_capacity(w::CEILINGS.start_work_after);
    if let Some(values) = many(call, b"after") {
        for value in values {
            let Value::Number(task) = value else { return Err(invalid(call, b"after")) };
            if !after.as_slice().contains(task) && after.push(*task).is_err() {
                return Err(Usage::Many {
                    tool: call.tool,
                    form: call.form,
                    argument: argument(call, b"after").expect("after flag"),
                });
            }
        }
    }
    Ok(after)
}

pub(crate) fn check(call: &Call) -> Result<(), Usage> {
    let Some(start) = starting(row(call)) else { return Ok(()) };
    pair(call, b"way", b"into")?;
    if template(call) {
        for flag in [
            b"ci".as_slice(),
            b"up-to-date",
            b"approval",
            b"no-deadline",
            b"budget",
            b"as-allowed",
            b"deadline",
            b"priority",
        ] {
            pair(call, b"template", flag)?;
        }
    }
    pair(call, b"budget", b"as-allowed")?;
    pair(call, b"deadline", b"no-deadline")?;
    if let Some(name) = text(call, b"way")
        && (name.is_empty()
            || !bytes::is_utf8(name)
            || name.len() > usize::try_from(w::CEILINGS.start_work_way_some).expect("name bound"))
    {
        return Err(invalid(call, b"way"));
    }
    if let Some(deadline) = text(call, b"deadline")
        && argv::deadline(deadline).is_none()
    {
        return Err(invalid(call, b"deadline"));
    }
    if start == Start::Work && !has(call, b"budget") && !has(call, b"as-allowed") {
        return Err(require(call, b"budget"));
    }
    if let Some(input) = text(call, b"from")
        && source(input).is_none()
    {
        return Err(invalid(call, b"from"));
    }
    if let Some(name) = text(call, b"repository") {
        use w::Record;
        let repo = repository(name).ok_or(invalid(call, b"repository"))?;
        if repo.measure(&w::CEILINGS).is_err() {
            return Err(invalid(call, b"repository"));
        }
    }
    if !has(call, b"model") && (has(call, b"effort") || has(call, b"speed")) {
        return Err(require(call, b"model"));
    }
    if !template(call) {
        for (name, max) in [
            (b"model".as_slice(), w::CEILINGS.work_llm_model_some),
            (b"effort", w::CEILINGS.work_llm_effort_some),
            (b"speed", w::CEILINGS.work_llm_speed_some),
        ] {
            if let Some(bytes) = text(call, name)
                && (bytes.is_empty()
                    || bytes.len() > usize::try_from(max).expect("name bound")
                    || !bytes::is_utf8(bytes))
            {
                return Err(invalid(call, name));
            }
        }
    }
    approvals(call)?;
    after(call)?;
    Ok(())
}

pub(super) fn request(call: &Call, start: Start, project: u32) -> Result<w::Request, Usage> {
    let words = owned(call, b"text").expect("parsed text");
    let budget = if let Some(amount) = number(call, b"budget") {
        Some(w::WorkBudget::Amount(w::WorkBudgetAmount { amount }))
    } else if has(call, b"as-allowed") {
        Some(w::WorkBudget::AsAllowed(w::WorkBudgetAllowed { cap: None }))
    } else {
        None
    };
    let deadline = if let Some(at) = text(call, b"deadline") {
        let at = argv::deadline(at).expect("checked deadline").as_nanos();
        Some(w::WorkDeadline::At(w::WorkDeadlineAt { at }))
    } else if has(call, b"no-deadline") {
        Some(w::WorkDeadline::None)
    } else {
        None
    };
    let llm = if let Some(model) = text(call, b"model") {
        Some(w::WorkLlm {
            model: Some(Box::from(model)),
            effort: owned(call, b"effort"),
            speed: owned(call, b"speed"),
            account: None,
        })
    } else {
        None
    };
    let after = after(call)?;
    if start == Start::Chat {
        return Ok(w::Request::StartChat(w::StartChat { project, words, budget, deadline, llm, after }));
    }
    let from = match text(call, b"from") {
        Some(input) => {
            let (branch, at) = source(input).ok_or(invalid(call, b"from"))?;
            let at = match at {
                Some(commit) => {
                    let mut lower = Box::<[u8]>::from(commit);
                    lower.make_ascii_lowercase();
                    Some(lower)
                }
                None => None,
            };
            Some(w::WorkFrom { branch: branch.into(), at })
        }
        None => None,
    };
    Ok(w::Request::StartWork(w::StartWork {
        project,
        way: owned(call, b"way"),
        words,
        repository: match text(call, b"repository") {
            Some(name) => repository(name),
            None => None,
        },
        into: number(call, b"into"),
        from,
        budget,
        deadline,
        priority: match number(call, b"priority") {
            Some(number) => Some(u32::try_from(number).expect("priority fits")),
            None => None,
        },
        llm,
        ci: yes(call, b"ci"),
        up_to_date: yes(call, b"up-to-date"),
        approvals: approvals(call)?,
        after,
    }))
}
fn owned(call: &Call, name: &[u8]) -> Option<Box<[u8]>> {
    Some(Box::from(text(call, name)?))
}
