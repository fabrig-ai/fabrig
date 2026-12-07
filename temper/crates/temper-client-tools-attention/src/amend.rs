//! Draft task controls through the amendment editor (temper/docs/design/client/ctl/areas-goals.md, 1).
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{List, Writer};
use temper_client_tools_jig::jig::{
    Limits, argv,
    call::{Call, Value, Values, number, value},
    rows::{AMEND_CADENCE, AMEND_TITLE},
    runner::acts::{Failed, Prepared, Request, choice, words},
};

#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
pub fn prepare(call: &Call, task: &c::Task, me: &c::Me, limits: &Limits) -> Prepared {
    let address = if let Some(party) = number(call, 14) {
        Some(c::PersonAddress::Party(party))
    } else {
        match number(call, 15) {
            Some(role) => Some(c::PersonAddress::Role(u32::try_from(role).expect("checked role"))),
            None => None,
        }
    };
    let addressed = match address {
        Some(address) => match temper_client_domain_forge::amend::address(task, address) {
            Some(change) => Some(change),
            None => {
                return Err(amend_error(
                    task,
                    b" is not a person task: only a person task takes --to-party or --to-role",
                    None,
                    b"",
                ));
            }
        },
        None => None,
    };
    let mut draft = temper_client_domain_forge::amend::Draft::of(task);
    if let Some(change) = addressed {
        draft.address(change);
    }
    let shown = match number(call, 1) {
        Some(value) => Some(c::Revision { value }),
        None => None,
    };
    if let Some(shown) = shown
        && call.key.is_none()
        && draft.revision() != shown
    {
        return Err(amend_error(
            task,
            b" moved: its spec revision is ",
            Some((draft.revision().value, shown.value)),
            b"",
        ));
    }
    controls(&mut draft, call, task, me, limits)?;
    let name = title(call)?;
    let cadence = cadence(call);
    let drafted = if call.key.is_some() {
        let change = named_draft(call, task, me, limits, addressed, name, cadence)?;
        Some(temper_client_domain_forge::amend::Drafted { revision: draft.revision_for(&change), change })
    } else {
        if let Some(name) = name {
            draft.name(name);
        }
        if let Some(cadence) = cadence {
            draft.cadence(cadence);
        }
        draft.amendment()
    };
    let Some(drafted) = drafted else {
        return Err(amend_error(task, b"", None, b"amend changes nothing on task "));
    };
    if drafted.revision.is_some() && shown.is_none() && addressed.is_none() {
        return Err(Failed::Fixed(b"task amend needs --rev REV"));
    }
    let revision = shown.or(drafted.revision);
    let change = Box::new(drafted.change);
    let mut admission = None;
    for offer in &task.acts {
        if offer.act == c::ActKind::Amend {
            admission = Some(c::admission::amendment(&offer.admission, &change, &task.authority));
        }
    }
    let reason = words(call, 12, limits)?;
    let (ask, to) = match admission {
        Some(c::Admission::Allowed) => {
            (c::Ask::Amend { project: task.project, task: task.chip.task, revision, change, reason }, None)
        }
        Some(c::Admission::Proposed { to }) => (
            c::Ask::Propose {
                project: task.project,
                action: c::ProposeAction::Amendment {
                    task: task.chip.task,
                    revision: revision.unwrap_or(draft.revision()),
                    change,
                },
                reason,
            },
            Some(to),
        ),
        Some(c::Admission::Bounded { .. }) => return Err(Failed::Fixed(b"amendment has no bounded draft")),
        Some(c::Admission::Refused(_)) | None if call.key.is_some() => {
            (c::Ask::Amend { project: task.project, task: task.chip.task, revision, change, reason }, None)
        }
        Some(c::Admission::Refused(_)) | None => return Err(Failed::Fixed(b"amendment not offered")),
    };
    let request = if call.key.is_some() {
        let alternate = alternate(&ask, revision, draft.revision());
        Request::Amend { ask, alternate: Some(alternate) }
    } else {
        Request::Ask(ask)
    };
    Ok((request, to))
}

// The first retained ask may have been direct or proposed. Only a key conflict
// (or a locally held name) permits trying the other representation, once, under
// the same engine key. Neither answer admits a new action under that key.
fn alternate(ask: &c::Ask, direct_revision: Option<c::Revision>, shown: c::Revision) -> c::Ask {
    if let c::Ask::Amend { project, task, revision, change, reason } = ask {
        return c::Ask::Propose {
            project: *project,
            action: c::ProposeAction::Amendment {
                task: *task,
                revision: revision.unwrap_or(shown),
                change: change.clone(),
            },
            reason: reason.clone(),
        };
    }
    if let c::Ask::Propose { project, action: c::ProposeAction::Amendment { task, change, .. }, reason } = ask {
        return c::Ask::Amend {
            project: *project,
            task: *task,
            revision: direct_revision,
            change: change.clone(),
            reason: reason.clone(),
        };
    }
    unreachable!("amendment request")
}

fn title(call: &Call) -> Result<Option<c::Text>, Failed> {
    let Some(Value::Text(text)) = value(call, AMEND_TITLE) else { return Ok(None) };
    // Already bounded as a literal argument. Jig judges the name's shape.
    match c::Text::new(text.clone(), u32::MAX) {
        Ok(text) => Ok(Some(text)),
        Err(_) => Err(Failed::Fixed(b"title is not UTF-8")),
    }
}

fn cadence(call: &Call) -> Option<c::Cadence> {
    let Some(Value::Text(text)) = value(call, usize::from(AMEND_CADENCE)) else { return None };
    Some(argv::cadence(text).expect("checked cadence"))
}

// A named replacement is written even when it already equals today's value.
// Comparing it away (or rejecting yesterday's revision locally) prevents the
// engine from recognizing its retained key after the amendment has taken effect.
fn named_draft(
    call: &Call,
    task: &c::Task,
    me: &c::Me,
    limits: &Limits,
    addressed: Option<c::AddressChange>,
    name: Option<c::Text>,
    cadence: Option<c::Cadence>,
) -> Result<c::Amendment, Failed> {
    let mut change = c::Amendment {
        cadence,
        name,
        addressed,
        spec: None,
        wake: None,
        dependencies: None,
        authority: None,
        instructions: None,
        tracked: None,
        llm: None,
    };
    if let Some(priority) = number(call, 2) {
        change.tracked = Some(c::Tracking::Tracked { priority: u32::try_from(priority).expect("priority fits") });
    } else if value(call, 3).is_some() {
        change.tracked = Some(c::Tracking::Untracked);
    }
    change.authority = named_authority(call, task)?;
    if value(call, 6).is_some() {
        change.instructions = Some(words(call, 6, limits)?);
    }
    if value(call, 7).is_some() {
        let mut spec = task.spec.clone();
        spec.specification.words = c::DocumentText::complete(words(call, 7, limits)?);
        change.spec = Some(spec.whole().ok_or(Failed::Fixed(b"task spec is cut"))?);
    }
    if let Some(Some(Values::Many(values))) = call.values.get(8) {
        let mut dependencies = List::with_capacity(u32::try_from(values.len()).expect("dependencies fit"));
        for value in values {
            let Value::Number(number) = value else { return Err(Failed::Fixed(b"dependency not loaded")) };
            dependencies.push(*number).expect("same count");
        }
        change.dependencies = Some(dependencies);
    } else if value(call, 9).is_some() {
        change.dependencies = Some(List::with_capacity(0));
    }
    change.llm = choice::amendment(call, task, me)?;
    Ok(change)
}

fn named_authority(call: &Call, task: &c::Task) -> Result<Option<c::Authority>, Failed> {
    if value(call, 4).is_none() && value(call, 5).is_none() && number(call, 13).is_none() && number(call, 16).is_none()
    {
        return Ok(None);
    }
    let Some(mut authority) = task.authority.whole() else {
        return Err(Failed::Fixed(b"task authority is cut"));
    };
    if value(call, 4).is_some() || value(call, 5).is_some() {
        authority.deadline = match value(call, 4) {
            Some(Value::Text(text)) => Some(argv::deadline(text).expect("checked deadline")),
            _ => None,
        };
    }
    if let Some(tasks) = number(call, 13) {
        authority.delegation.tasks = u32::try_from(tasks).expect("checked task allowance");
    }
    if let Some(spend) = number(call, 16) {
        authority.spend = spend;
    }
    Ok(Some(authority))
}

fn amend_error(task: &c::Task, suffix: &[u8], moved: Option<(u64, u64)>, prefix: &[u8]) -> Failed {
    let prefix = if prefix.is_empty() { b"task ".as_slice() } else { prefix };
    let task_number = skein_lib::Decimal::of(task.chip.task);
    let mut length = prefix
        .len()
        .checked_add(task_number.as_bytes().len())
        .expect("error length")
        .checked_add(suffix.len())
        .expect("error length");
    if let Some((now, shown)) = moved {
        length = length
            .checked_add(skein_lib::Decimal::of(now).as_bytes().len())
            .expect("revision length")
            .checked_add(b", not ".len())
            .expect("separator length")
            .checked_add(skein_lib::Decimal::of(shown).as_bytes().len())
            .expect("shown revision length")
            .checked_add(b"; read again: task show ".len())
            .expect("retry length")
            .checked_add(task_number.as_bytes().len())
            .expect("task length");
    }
    let mut out = Writer::new(length);
    out.put(prefix).expect("error prefix");
    out.put(skein_lib::Decimal::of(task.chip.task).as_bytes()).expect("task number");
    out.put(suffix).expect("error suffix");
    if let Some((now, shown)) = moved {
        out.put(skein_lib::Decimal::of(now).as_bytes()).expect("revision");
        out.put(b", not ").expect("separator");
        out.put(skein_lib::Decimal::of(shown).as_bytes()).expect("shown revision");
        out.put(b"; read again: task show ").expect("retry");
        out.put(skein_lib::Decimal::of(task.chip.task).as_bytes()).expect("task number");
    }
    Failed::Detail(out.finish())
}

fn controls(
    draft: &mut temper_client_domain_forge::amend::Draft,
    call: &Call,
    task: &c::Task,
    me: &c::Me,
    limits: &Limits,
) -> Result<(), Failed> {
    if let Some(priority) = number(call, 2) {
        draft.track(c::Tracking::Tracked { priority: u32::try_from(priority).expect("checked priority") });
    }
    if value(call, 3).is_some() {
        draft.track(c::Tracking::Untracked);
    }
    if let Some(Value::Text(text)) = value(call, 4) {
        whole(draft.deadline(Some(argv::deadline(text).expect("checked deadline"))), task)?;
    } else if value(call, 5).is_some() {
        whole(draft.deadline(None), task)?;
    }
    if let Some(tasks) = number(call, 13) {
        whole(draft.tasks(u32::try_from(tasks).expect("checked task allowance")), task)?;
    }
    if let Some(spend) = number(call, 16) {
        whole(draft.spend(spend), task)?;
    }
    if value(call, 6).is_some() {
        draft.instructions(words(call, 6, limits)?);
    }
    if value(call, 7).is_some() {
        whole(draft.words(words(call, 7, limits)?), task)?;
    }
    if let Some(Some(Values::Many(values))) = call.values.get(8) {
        let mut dependencies = List::with_capacity(u32::try_from(values.len()).expect("parsed dependencies"));
        for value in values {
            let Value::Number(number) = value else { return Err(Failed::Fixed(b"dependency not loaded")) };
            dependencies.push(*number).expect("same dependency count");
        }
        draft.dependencies(dependencies);
    } else if value(call, 9).is_some() {
        draft.dependencies(List::with_capacity(0));
    }
    if let Some(llm) = choice::amendment(call, task, me)? {
        draft.llm(llm);
    }
    Ok(())
}
fn whole(result: Result<(), temper_client_domain_forge::amend::Cut>, task: &c::Task) -> Result<(), Failed> {
    use temper_client_domain_forge::amend::Cut;
    let suffix = match result {
        Ok(()) => return Ok(()),
        Err(Cut::Authority) => {
            b"'s authority is cut in this read; amend its deadline, budget or tasks from a client with wider bounds"
                .as_slice()
        }
        Err(Cut::Spec) => b"'s spec is cut in this read; amend its words from a client with wider bounds".as_slice(),
    };
    Err(amend_error(task, suffix, None, b""))
}
