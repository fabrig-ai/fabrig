//! Offers keep the engine's order and admission facts.
use super::{Parts, ShellCall, Text, holds, next_step};
use crate::jig::{
    call::{Call, Project, Value, Values},
    rows,
};
use alloc::boxed::Box;
use jig_client::{
    contract::{
        ActKind, Admission, AuthorityDocument, AuthorityExecutor, Beyond, Bounds, Grant, Me, Pattern, PatternEnd,
        Recipient, Refusal, Task,
    },
    words::Word,
};
use skein_lib::{Decimal, bytes::concat};
use skein_ui::phrases::{Hole, Phrasebook};
/// The closed act vocabulary in the tools' words.
#[must_use]
pub fn name(act: ActKind) -> &'static [u8] {
    match act {
        ActKind::Talk => b"talk",
        ActKind::Leave => b"leave",
        ActKind::Message => b"task message",
        ActKind::Answer => b"task answer",
        ActKind::Take => b"take",
        ActKind::HandBack => b"hand-back",
        ActKind::Accept | ActKind::Reject | ActKind::PassUp => b"proposal decide",
        ActKind::Release => b"task release",
        ActKind::LeaveHeld => b"task decide",
        ActKind::Amend => b"task amend",
        ActKind::Stop => b"task stop",
        ActKind::Cancel => b"task cancel",
        ActKind::Move => b"move",
        ActKind::Reorder => b"reorder",
        ActKind::Seen => b"seen",
        ActKind::EditNote => b"edit-note",
        ActKind::DeleteNote => b"delete-note",
        ActKind::Adopt => b"repository adopt",
        ActKind::ChangePolicy => b"change-policy",
        ActKind::SetRoles => b"set-roles",
        ActKind::MakeService => b"make-service",
        ActKind::RemoveProject => b"remove-project",
        ActKind::Rename => b"rename",
        ActKind::SetPool => b"set-pool",
        ActKind::Withdraw => b"withdraw",
    }
}
/// Proposal withdrawal is offered by the engine to its maker alone.
pub fn proposal_offers(
    value: &jig_client::contract::Proposal,
    limits: &crate::jig::Limits,
    parts: &dyn Parts,
    out: &mut Text,
) {
    for offer in &value.acts {
        if offer.act != ActKind::Withdraw {
            continue;
        }
        out.put(b"acts:\n  ");
        let call = next_step::call(
            rows::WITHDRAW_AT,
            &rows::WITHDRAW,
            0,
            &[(b"proposal", Value::Proposal(value.key)), (b"project", Value::Project(Project::Number(value.project)))],
        );
        out.put(&parts.print_call(&call, b"", ShellCall::KeyPlaceholder));
        match &offer.admission {
            Admission::Allowed => {}
            Admission::Refused(why) => {
                out.put(b": ");
                refusal(why, &super::document::phrasebook(limits.text), out);
            }
            Admission::Proposed { to } => proposed(to, None, out),
            Admission::Bounded { within, .. } => bounds(within, out),
        }
        out.put(b"\n");
    }
}
pub fn text(task: &Task, me: Option<&Me>, book: &Phrasebook, parts: &dyn Parts, out: &mut Text) {
    out.put(b"acts:\n");
    for offer in &task.acts {
        out.put(b"  ");
        if !has_tool(task, offer.act) {
            out.put(if offer.act == ActKind::PassUp && task.hold.is_some() { b"task decide" } else { name(offer.act) });
            out.put(b" (no tool)\n");
            continue;
        }
        match &offer.admission {
            Admission::Refused(why) => {
                out.put(if offer.act == ActKind::PassUp && task.hold.is_some() {
                    b"task decide"
                } else {
                    name(offer.act)
                });
                out.put(b": ");
                refusal(why, book, out);
            }
            Admission::Allowed => call(task, offer.act, parts, out),
            Admission::Proposed { to } => {
                call(task, offer.act, parts, out);
                proposed(to, me, out);
            }
            Admission::Bounded { .. } if offer.act == ActKind::Amend => call(task, offer.act, parts, out),
            Admission::Bounded { within, beyond } => {
                call(task, offer.act, parts, out);
                out.put(b" within ");
                bounds(within, out);
                match beyond {
                    Beyond::Proposed { to } => proposed(to, me, out),
                    Beyond::Refused(why) => {
                        out.put(b"; refused beyond them: ");
                        refusal(why, book, out);
                    }
                }
            }
        }
        out.put(b"\n");
        if offer.act == ActKind::Release {
            lift(task, parts, out);
        }
    }
}
fn lift(task: &Task, parts: &dyn Parts, out: &mut Text) {
    if let Some(holding) = &task.hold
        && let Some(hold) = holding.placed()
        && hold.may_lift
    {
        out.put(b"  ");
        out.put(&holds::lift_command(parts, hold.number, hold.revision.value));
        out.put(b"\n");
    }
}
fn has_tool(_task: &Task, act: ActKind) -> bool {
    match act {
        ActKind::Message
        | ActKind::Answer
        | ActKind::Accept
        | ActKind::Reject
        | ActKind::PassUp
        | ActKind::Release
        | ActKind::LeaveHeld
        | ActKind::Stop
        | ActKind::Cancel
        | ActKind::Adopt
        | ActKind::Amend => true,
        ActKind::Talk
        | ActKind::Leave
        | ActKind::Take
        | ActKind::HandBack
        | ActKind::Move
        | ActKind::Reorder
        | ActKind::Seen
        | ActKind::EditNote
        | ActKind::DeleteNote
        | ActKind::ChangePolicy
        | ActKind::SetRoles
        | ActKind::RemoveProject
        | ActKind::Rename
        | ActKind::MakeService
        | ActKind::SetPool
        | ActKind::Withdraw => false,
    }
}
fn call(task: &Task, act: ActKind, parts: &dyn Parts, out: &mut Text) {
    let number = task.chip.task;
    let task_value = Value::Number(number);
    let text = Value::Placeholder(b"TEXT");
    let reason = Value::Placeholder(b"REASON");
    let call = match act {
        ActKind::Message => {
            next_step::call(rows::MESSAGE_AT, &rows::MESSAGE, 0, &[(b"task", task_value), (b"text", text)])
        }
        ActKind::Answer => next_step::call(
            rows::ANSWER_AT,
            &rows::ANSWER,
            0,
            &[(b"task", task_value), (b"question", Value::Placeholder(b"QUESTION")), (b"text", text)],
        ),
        ActKind::Stop => next_step::call(rows::STOP_AT, &rows::STOP, 0, &[(b"task", task_value), (b"reason", reason)]),
        ActKind::Cancel => {
            next_step::call(rows::CANCEL_AT, &rows::CANCEL, 0, &[(b"task", task_value), (b"reason", reason)])
        }
        ActKind::Release => holds::release_call(number, hold_revision(task), false),
        ActKind::Accept | ActKind::Reject => proposal(task, u8::from(act != ActKind::Accept)),
        ActKind::PassUp if task.hold.is_none() => proposal(task, 2),
        ActKind::PassUp | ActKind::LeaveHeld => {
            out.put(&held_decision(task, act == ActKind::PassUp, parts));
            return;
        }
        ActKind::Adopt => {
            adopt(task.project, parts, out);
            return;
        }
        ActKind::Amend => {
            out.put(&amend(parts, task.chip.task, Some(task.spec_revision.value)));
            return;
        }
        // Non-tool offers have already been printed without their admission.
        ActKind::Talk
        | ActKind::Leave
        | ActKind::Take
        | ActKind::HandBack
        | ActKind::Move
        | ActKind::Reorder
        | ActKind::Seen
        | ActKind::EditNote
        | ActKind::DeleteNote
        | ActKind::ChangePolicy
        | ActKind::SetRoles
        | ActKind::RemoveProject
        | ActKind::Rename
        | ActKind::MakeService
        | ActKind::SetPool
        | ActKind::Withdraw => return,
    };
    out.put(&parts.print_call(&call, b"", ShellCall::KeyPlaceholder));
}

fn hold_revision(task: &Task) -> Option<u64> {
    Some(task.hold.as_ref()?.revision().value)
}

fn held_decision(task: &Task, pass_up: bool, parts: &dyn Parts) -> Box<[u8]> {
    let number = task.chip.task;
    let revision = hold_revision(task);
    let (decision, words): (u8, &[u8]) = if pass_up { (2, b" pass-up") } else { (1, b" leave") };
    let hold = match revision {
        Some(value) => Value::Number(value),
        None => Value::Placeholder(b"REV"),
    };
    let call = next_step::call(
        rows::TASK_DECIDE_AT,
        &rows::TASK_DECIDE,
        0,
        &[
            (b"task", Value::Number(number)),
            (b"hold", hold),
            (b"outcome", Value::Word(decision)),
            (b"reason", Value::Placeholder(b"REASON")),
        ],
    );
    let revision_digits = Decimal::of(revision.unwrap_or_default());
    let revision = if revision.is_some() { revision_digits.as_bytes() } else { b"REV" };
    let shell =
        concat(&[b"task decide ", Decimal::of(number).as_bytes(), b" --hold ", revision, words, b" REASON --key KEY"]);
    parts.print_call(&call, b"", ShellCall::Verbatim(&shell))
}

fn proposal(task: &Task, decision: u8) -> Call {
    let key = match task.proposals.get(0) {
        Some(key) => Value::Proposal(*key),
        // The task number is known but the proposal number is for the reader to fill in.
        None => Value::Text(concat(&[b"t", Decimal::of(task.chip.task).as_bytes(), b"/K"])),
    };
    let mut call =
        next_step::call(rows::DECIDE_AT, &rows::DECIDE, 0, &[(b"proposal", key), (b"outcome", Value::Word(decision))]);
    if decision != 0 {
        next_step::set(&mut call, &rows::DECIDE, b"reason", Value::Placeholder(b"REASON"));
    }
    call
}

fn adopt(project: u32, parts: &dyn Parts, out: &mut Text) {
    let Some(tool) = parts.host_tool(b"repository adopt") else {
        out.put(b"repository adopt --project ");
        out.number(u64::from(project));
        out.put(b" --owner OWNER --name REPOSITORY --landing BRANCH --key KEY");
        return;
    };
    // The host's adopt row orders project, forge, owner, name and landing first.
    let call = Call {
        tool,
        form: 0,
        key: None,
        values: Box::new([
            Some(Values::One(Value::Project(Project::Number(project)))),
            None,
            Some(Values::One(Value::Placeholder(b"OWNER"))),
            Some(Values::One(Value::Placeholder(b"REPOSITORY"))),
            Some(Values::One(Value::Placeholder(b"BRANCH"))),
            None,
            None,
            None,
            None,
            None,
        ]),
    };
    out.put(&parts.print_call(&call, b"", ShellCall::KeyPlaceholder));
}

pub(super) fn amend(parts: &dyn Parts, task: u64, revision: Option<u64>) -> Box<[u8]> {
    // CHANGE... is not an argument; offer one named control to fill in instead.
    let mut call = next_step::call(
        rows::AMEND_AT,
        &rows::AMEND,
        0,
        &[
            (b"task", Value::Number(task)),
            (b"title", Value::Placeholder(b"TITLE")),
            (b"reason", Value::Placeholder(b"REASON")),
        ],
    );
    let digits = Decimal::of(task);
    let shell = if let Some(revision) = revision {
        next_step::set(&mut call, &rows::AMEND, b"rev", Value::Number(revision));
        concat(&[
            b"task amend ",
            digits.as_bytes(),
            b" --rev ",
            Decimal::of(revision).as_bytes(),
            b" CHANGE... REASON --key KEY",
        ])
    } else {
        concat(&[b"task amend ", digits.as_bytes(), b" --key KEY"])
    };
    parts.print_call(&call, b"", ShellCall::Verbatim(&shell))
}
pub(super) fn proposed(to: &Recipient, me: Option<&Me>, out: &mut Text) {
    out.put(b" (proposed to ");
    recipient(to, me, out);
    out.put(b")");
}
pub fn recipient(to: &Recipient, me: Option<&Me>, out: &mut Text) {
    match to {
        Recipient::Party(number) => party(*number, me, out),
        Recipient::Task(number) => {
            out.put(b"task ");
            out.number(*number);
        }
        Recipient::Role { project, role } => {
            out.put(b"role ");
            out.number(u64::from(*role));
            out.put(b" in project ");
            out.number(u64::from(*project));
        }
        Recipient::Roles { project, roles } => {
            out.put(b"roles ");
            for (index, role) in roles.iter().enumerate() {
                if index > 0 {
                    out.put(b", ");
                }
                out.number(u64::from(*role));
            }
            out.put(b" in project ");
            out.number(u64::from(*project));
        }
    }
}
pub fn party(number: u64, me: Option<&Me>, out: &mut Text) {
    if let Some(me) = me
        && me.party.number == number
    {
        out.put(b"you");
        return;
    }
    out.put(b"party ");
    out.number(number);
}
#[expect(clippy::too_many_lines, reason = "one exhaustive rendering preserves each supplied refusal's facts")]
pub fn refusal(why: &Refusal, book: &Phrasebook, out: &mut Text) {
    match why {
        Refusal::Unlinked { worker } => {
            out.put(b"worker ");
            out.number(u64::from(*worker));
            out.put(b" is unlinked");
            return;
        }
        Refusal::Concluded { at } => {
            out.put(b"concluded at ");
            out.number(at.as_nanos());
        }
        Refusal::Forgotten { oldest } => {
            out.put(b"forgotten; the oldest kept is revision ");
            out.number(u64::from(*oldest));
            return;
        }
        Refusal::Recipe { words } => {
            out.put(words);
            return;
        }
        Refusal::Judged { at, setting, why } => {
            judged_refusal(*at, *setting, why, out);
            return;
        }
        Refusal::Stale(value) => {
            settings_form::refusal(&settings_form::Refusal::Stale(value.newest), out);
            return;
        }
        Refusal::LiveTasks { tasks, more } => {
            plain_refusal(why, book, out);
            let mut first = true;
            for task in tasks {
                out.put(if first { b" " } else { b", " });
                out.number(*task);
                first = false;
            }
            if *more != 0 {
                out.put(b", and ");
                out.number(u64::from(*more));
                out.put(b" more");
            }
            return;
        }
        Refusal::Full(value) => {
            out.put(b"full; oldest held revision ");
            out.number(u64::from(value.revision));
            out.put(b"; live tasks:");
            for task in &value.tasks {
                out.put(b" ");
                out.number(*task);
            }
            if value.more != 0 {
                out.put(b"; ");
                out.number(u64::from(value.more));
                out.put(b" more");
            }
            return;
        }
        Refusal::Malformed { at, why: jig_client::contract::Malformed::Settings(value) } => {
            malformed_settings(*at, value, out);
            return;
        }
        Refusal::Malformed { why: jig_client::contract::Malformed::Running, .. } => {
            out.put(b"out of shape; running");
            return;
        }
        Refusal::Malformed { why: jig_client::contract::Malformed::SettingsUnchanged, .. } => {
            settings_form::refusal(&settings_form::Refusal::Unchanged, out);
            return;
        }
        Refusal::Authority { lacking: jig_client::contract::Lacking::HoldOwner { hold, owner }, .. } => {
            let owner = match owner {
                jig_client::contract::HoldOwner::Party { person } => *person,
                jig_client::contract::HoldOwner::Task { task } => *task,
            };
            let phrase = book
                .say(0, Word::refusal(why).id(), &[Hole::Number(*hold), Hole::Number(owner)])
                .expect("hold owner phrase");
            out.put(&phrase.text);
            return;
        }
        Refusal::AccountMove { .. }
        | Refusal::SignInRedirect { .. }
        | Refusal::Circle { .. }
        | Refusal::Dependency { .. }
        | Refusal::Kept { .. }
        | Refusal::Account { .. }
        | Refusal::NoEscalationHolder
        | Refusal::Provider
        | Refusal::Malformed { .. }
        | Refusal::Role { .. }
        | Refusal::Taken { .. }
        | Refusal::NotWaiting
        | Refusal::NoFurther
        | Refusal::Authority { .. }
        | Refusal::Limit { .. }
        | Refusal::Moved { .. }
        | Refusal::Ended { .. }
        | Refusal::Unknown
        | Refusal::NameTaken
        | Refusal::ProgramNameReserved
        | Refusal::NoTerminal
        | Refusal::LoginUnderWay
        | Refusal::NotLending
        | Refusal::NotOffered
        | Refusal::KeyConflict
        | Refusal::NotRequester { .. }
        | Refusal::NotAPerson { .. }
        | Refusal::QuestionAnswered { .. }
        | Refusal::Llm { .. } => {}
    }
    plain_refusal(why, book, out);
}
fn judged_refusal(at: u32, setting: jig_client::contract::Setting, why: &jig_client::contract::Text, out: &mut Text) {
    out.put(b"refused; item ");
    out.number(u64::from(at));
    out.put(b"; ");
    settings_form::render::setting_text(crate::jig::settings_adapter::form_setting(setting), out);
    out.put(b": ");
    out.put(why.bytes());
}

fn plain_refusal(why: &Refusal, book: &Phrasebook, out: &mut Text) {
    let word = Word::refusal(why);
    let text = match why {
        Refusal::Forgotten { .. } | Refusal::Stale(_) | Refusal::Full(_) => {
            unreachable!("the tools do not request settings")
        }
        Refusal::Recipe { words } => book.say(0, word.id(), &[Hole::Name(words.clone())]),
        Refusal::Judged { why, .. } => book.say(0, word.id(), &[Hole::Name(why.bytes().into())]),
        Refusal::Account { account, .. } => book.say(0, word.id(), &[Hole::Number(u64::from(*account))]),
        Refusal::QuestionAnswered { question, by } => {
            book.say(0, word.id(), &[Hole::Number(*question), Hole::Number(by.number())])
        }
        Refusal::NotRequester { person } => book.say(0, word.id(), &[Hole::Number(*person)]),
        Refusal::NotAPerson { party } => book.say(0, word.id(), &[Hole::Number(*party)]),
        Refusal::Taken { by } => book.say(0, word.id(), &[Hole::Number(*by)]),
        Refusal::Llm { model, .. } => book.say(0, word.id(), &[Hole::Name(model.bytes().into())]),
        Refusal::NoEscalationHolder
        | Refusal::Malformed { .. }
        | Refusal::Role { .. }
        | Refusal::NotWaiting
        | Refusal::NoFurther
        | Refusal::Authority { .. }
        | Refusal::Limit { .. }
        | Refusal::Moved { .. }
        | Refusal::Ended { .. }
        | Refusal::Unknown
        | Refusal::ProgramNameReserved
        | Refusal::NoTerminal
        | Refusal::LoginUnderWay
        | Refusal::NotLending
        | Refusal::NotOffered
        | Refusal::KeyConflict
        | Refusal::LiveTasks { .. }
        | Refusal::Circle { .. }
        | Refusal::Dependency { .. }
        | Refusal::Kept { .. }
        | Refusal::NameTaken
        | Refusal::AccountMove { .. }
        | Refusal::SignInRedirect { .. }
        | Refusal::Unlinked { .. }
        | Refusal::Concluded { .. }
        | Refusal::Provider => book.say(0, word.id(), &[]),
    }
    .expect("checked refusal phrase")
    .text;
    out.put(&text);
}
pub fn bounds(value: &Bounds, out: &mut Text) {
    match value {
        Bounds::Create(bound) => {
            create_bounds(bound, out);
        }
        Bounds::Amend { budget_left, grants, implications, authority: within, ceiling } => {
            authority(within, out);
            out.put(b"; budget left ");
            super::amount(*budget_left, out);
            out.put(b"; held grants");
            for grant in grants {
                out.put(b" ");
                grant_text(grant, out);
            }
            out.put(b"; implications ");
            for implication in implications {
                out.number(u64::from(implication.connector));
                out.put(b"/");
                out.number(u64::from(implication.kind));
                out.put(b"->");
                out.number(u64::from(implication.implies));
                out.put(b" ");
            }
            out.put(b"; ceiling ");
            authority(ceiling, out);
        }
    }
}
pub(super) fn create_bounds(bound: &jig_client::contract::CreateBounds, out: &mut Text) {
    authority(&bound.authority, out);
    out.put(b"; pool left ");
    super::amount(bound.pool_left, out);
    out.put(b"; budget ");
    super::amount(bound.budget, out);
    out.put(b"; maximum budget ");
    super::amount(bound.maximum_budget, out);
    out.put(b"; charters");
    for charter in &bound.charters {
        out.put(b" ");
        out.number(u64::from(*charter));
    }
    out.put(b"; procedures");
    for procedure in &bound.procedures {
        out.put(b" ");
        out.number(u64::from(procedure.connector));
        out.put(b"/");
        out.number(u64::from(procedure.code));
    }
    out.put(b"; latest ");
    wall(bound.latest, out);
    out.put(b"; maximum deadline ");
    wall(bound.maximum_deadline, out);
}
pub fn authority(document: &AuthorityDocument, out: &mut Text) {
    let value = &document.authority;
    out.put(b"authority { tools ");
    out.number(value.tools);
    out.put(b"; grants");
    for grant in &value.grants {
        out.put(b" ");
        grant_text(grant, out);
    }
    out.put(b"; delegation { kinds");
    for kind in &value.delegation.kinds {
        out.put(b" ");
        match kind {
            AuthorityExecutor::Job(n) => {
                out.put(b"job ");
                out.number(u64::from(*n));
            }
            AuthorityExecutor::Charter(n) => {
                out.put(b"charter ");
                out.number(u64::from(*n));
            }
            AuthorityExecutor::Procedure(n) => {
                out.put(b"procedure ");
                out.number(u64::from(*n));
            }
            AuthorityExecutor::Role(n) => {
                out.put(b"role ");
                out.number(u64::from(*n));
            }
        }
    }
    out.put(b"; tasks ");
    out.number(u64::from(value.delegation.tasks));
    out.put(b"; depth ");
    out.number(u64::from(value.delegation.depth));
    out.put(b" }; spend ");
    super::amount(value.spend, out);
    out.put(b"; deadline ");
    wall(value.deadline, out);
    out.put(b"; notes ");
    out.number(u64::from(value.notes));
    out.put(b"; note resources");
    for scope in &value.note_resources {
        out.put(b" ");
        out.number(u64::from(scope.connector));
        out.put(b":");
        pattern(&scope.pattern, out);
    }
    out.put(b" }");
    if document.cut {
        out.put(b" (cut by owner)");
    }
}
fn grant_text(grant: &Grant, out: &mut Text) {
    out.number(u64::from(grant.connector));
    out.put(b"/");
    out.number(u64::from(grant.kind));
    out.put(b":");
    pattern(&grant.pattern, out);
}
fn pattern(pattern: &Pattern, out: &mut Text) {
    for segment in &pattern.segments {
        out.put(segment);
        out.put(b"/");
    }
    match &pattern.last {
        PatternEnd::Exact(value) => out.put(value),
        PatternEnd::Open(value) => {
            out.put(value);
            out.put(b"*");
        }
    }
}
pub fn wall(wall: Option<skein_lib::Wall>, out: &mut Text) {
    match wall {
        Some(wall) => out.number(wall.as_nanos()),
        None => out.put(b"none"),
    }
}

fn malformed_settings(at: u32, value: &jig_client::contract::MalformedSettings, out: &mut Text) {
    settings_form::refusal(
        &settings_form::Refusal::Malformed {
            at,
            setting: crate::jig::settings_adapter::form_setting(value.setting),
            fault: crate::jig::settings_adapter::form_setting_fault(value.fault),
            detail: match value.detail {
                Some(value) => Some(crate::jig::settings_adapter::form_setting_detail(value)),
                None => None,
            },
        },
        out,
    );
}
