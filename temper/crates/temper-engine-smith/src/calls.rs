//! Engine host-tool decoding. A malformed call
//! is feedback to Smith's LLM, never a root decision.

use alloc::boxed::Box;
use jig_domain_core::tasks;
use skein_lib::{Duration, List, Wall, bytes};
use smith_domain_run as run;
use temper_engine_domain as engine;

use crate::{Decoded, Problem, docs, forge, json::Value, nested, notes};

/// A host tool's description, at most.
#[cfg(test)]
pub(crate) const DESCRIPTION_BYTES: usize = 160;
/// A member's description in a tool's schema, at most, at any depth.
#[cfg(test)]
pub(crate) const MEMBER_BYTES: usize = 120;

#[cfg(test)]
pub(crate) use engine::charter::tools::{
    ASK_PROPOSE_SETTINGS, GOAL_NON_STANDING, Offer, PLAN_CHANGE, PLAN_CHANGE_WHOLE, SPECS, START_DELEGATE, Spec,
    WorkTools, copy_chat_tools, declaration, tools_for,
};

/// Decode an attested Smith host call under one activation-qualified name.
/// The caller supplies its task/attempt envelope separately to the root.
pub fn call(name: run::CallName, tool: &[u8], input: &run::HostInput) -> Result<Decoded, Problem> {
    call_configured(name, tool, input, &[], &[])
}

/// Decode host calls with execution models and whole catalogue settings.
pub fn call_configured(
    name: run::CallName,
    tool: &[u8],
    input: &run::HostInput,
    models: &[engine::Model],
    catalogue: &[jig_domain_core::settings::CatalogueModel],
) -> Result<Decoded, Problem> {
    call_in(name, tool, input, models, catalogue, &[])
}

/// Decode host calls with the task project's readable repository identities.
#[expect(clippy::too_many_lines, reason = "one exhaustive finite host-tool registry")]
pub fn call_in(
    name: run::CallName,
    tool: &[u8],
    input: &run::HostInput,
    models: &[engine::Model],
    catalogue: &[jig_domain_core::settings::CatalogueModel],
    repositories: &[engine::RepositoryIdentity],
) -> Result<Decoded, Problem> {
    if tool == b"propose_settings" {
        return crate::settings::proposal(name, input.bytes(), catalogue, repositories);
    }
    let value = crate::json::parse(input.bytes())?;
    let tool = match tool {
        b"see" => match crate::see::decode(&value)? {
            Ok(tool) => tool,
            Err(answer) => return Ok(Decoded::Answered(answer)),
        },
        b"document" => crate::document::decode(&value)?,
        b"remember" => crate::remember::decode(&value)?,
        b"read_task" => task_read(&value)?,
        b"read_models" => engine::Tool::ReadModels {
            from: match value.field(b"from")? {
                Some(from) => {
                    let Ok(number) = u32::try_from(from.number(b"from")?) else {
                        return Err(Problem::Range(b"from"));
                    };
                    if number == 0 {
                        return Err(Problem::Range(b"from"));
                    }
                    number
                }
                None => 0,
            },
        },
        b"read_ways" => crate::ways::decode(&value)?,
        b"settings" => match crate::settings::read(&value, input.bytes())? {
            Ok(tool) => tool,
            Err(answer) => return Ok(Decoded::Answered(answer)),
        },
        b"read_docs" => {
            let answer = match docs::read(&value)? {
                Ok(read) => docs::answer(&temper_docs::PAGES, &read),
                Err(answer) => answer,
            };
            return Ok(Decoded::Answered(answer));
        }
        b"read_forge" | b"read_issues" | b"read_ci" => match crate::forge_reads::decode(tool, &value)? {
            Ok(tool) => tool,
            Err(answer) => return Ok(Decoded::Answered(answer)),
        },
        b"read_items"
        | b"read_item"
        | b"read_pull"
        | b"read_pull_for"
        | b"read_reviews"
        | b"read_statuses"
        | b"read_remarks"
        | b"read_branch"
        | b"read_branches"
        | b"read_pull_files"
        | b"read_compare"
        | b"read_checks"
        | b"read_file"
        | b"read_job"
        | b"read_protection"
        | b"read_settings"
        | b"read_collaborators"
        | b"read_permission" => {
            engine::Tool::ReadNamed { repository: forge_repository(&value)?, read: forge::read_named(tool, &value)? }
        }
        b"effect_forge" => engine::Tool::EffectForge {
            repository: forge::repository(value.required(b"repository")?)?,
            resource: forge::resource(value.required(b"resource")?)?,
            write: Box::new(forge::write(value.required(b"write")?)?),
        },
        b"subscribe_forge" => forge::subscription(
            value.required(b"topic")?,
            match value.field(b"own_change")? {
                Some(change) => Some(change.number(b"own_change")?),
                None => None,
            },
            match value.field(b"paths")? {
                Some(paths) => forge::texts(paths, b"paths")?,
                None => Box::new([]),
            },
        )?,
        b"decided" => engine::Tool::Decided(decided(&value)?),
        b"red" => engine::Tool::Red(crate::red::decode(&value)?),
        b"finding" => engine::Tool::Finding(crate::finding::decode(&value, false)?),
        b"follow" => engine::Tool::Follow(crate::follow::decode(&value)?),
        b"goal" => {
            let words = value.required(b"words")?.text(b"words")?;
            if words.is_empty() {
                return Err(Problem::Range(b"words"));
            }
            engine::Tool::Goal {
                words,
                recipe: recipe(&value)?,
                work: role_work(&value)?,
                advisor: optional_bool(&value, b"advisor", false)?,
                agree: optional_bool(&value, b"agree", false)?,
            }
        }
        b"change" => engine::Tool::Change { changes: change_calls(&value, models)? },
        b"start" => engine::Tool::Start { batch: crate::start_call::decode(&value, models)? },
        b"delegate" => {
            let mut batch = nested::delegates(value.required(b"batch")?)?;
            if optional_bool(&value, b"wake", false)? {
                for member in &mut batch {
                    member.wake_mark = true;
                }
            }
            engine::Tool::Delegate { batch }
        }
        b"amend" => amend(&value)?,
        b"message" => message(&value, false)?,
        b"cancel" => engine::Tool::Cancel {
            target: positive(&value, b"target")?,
            reason: value.required(b"reason")?.text(b"reason")?,
        },
        b"release" => engine::Tool::Release {
            target: positive(&value, b"target")?,
            revision: number(&value, b"revision")?,
            again: match value.field(b"again")? {
                Some(again) => Some(again.boolean(b"again")?),
                None => None,
            },
        },
        b"measure" => {
            engine::Tool::Measure { target: positive(&value, b"target")?, revision: number(&value, b"revision")? }
        }
        b"introduce" => {
            engine::Tool::Introduce { left: positive(&value, b"left")?, right: positive(&value, b"right")? }
        }
        b"unsubscribe" => engine::Tool::Unsubscribe { subscription: positive(&value, b"subscription")? },
        b"withdraw" => engine::Tool::Withdraw { proposal: positive(&value, b"proposal")? },
        b"decide_escalation" => {
            let decision = value.required(b"decision")?.text(b"decision")?;
            let decision = match decision.as_ref() {
                b"release" => engine::EscalationDecision::Release,
                b"reject" => engine::EscalationDecision::Reject { reason: value.required(b"reason")?.text(b"reason")? },
                b"pass" => engine::EscalationDecision::Pass,
                _ => return Err(Problem::Range(b"decision")),
            };
            engine::Tool::DecideEscalation {
                task: positive(&value, b"task")?,
                revision: positive(&value, b"revision")?,
                decision,
            }
        }
        b"decide" => {
            let decision = value.required(b"decision")?.text(b"decision")?;
            let decision = match decision.as_ref() {
                b"accept" => engine::ProposalDecision::Accept,
                b"reject" => engine::ProposalDecision::Reject { reason: value.required(b"reason")?.text(b"reason")? },
                b"pass" => engine::ProposalDecision::Pass,
                _ => return Err(Problem::Range(b"decision")),
            };
            engine::Tool::Decide {
                proposer: positive(&value, b"proposer")?,
                proposal: positive(&value, b"proposal")?,
                decision,
            }
        }
        b"subscribe" => {
            let kind = value.required(b"kind")?.text(b"kind")?;
            let kind = match kind.as_ref() {
                b"task" => tasks::SubscriptionKind::Task {
                    target: positive(&value, b"target")?,
                    held: optional_bool(&value, b"held", false)?,
                    result: optional_bool(&value, b"result", true)?,
                },
                b"timer" => tasks::SubscriptionKind::Timer {
                    at: Wall::from_nanos(number(&value, b"at")?),
                    period: match value.field(b"period")? {
                        Some(period) => Some(Duration::from_nanos(period.number(b"period")?)),
                        None => None,
                    },
                },
                _ => return Err(Problem::Range(b"kind")),
            };
            engine::Tool::Subscribe { kind }
        }
        b"propose" => {
            let action = value.required(b"action")?.text(b"action")?;
            let action = match action.as_ref() {
                b"effect" => engine::ProposedAction::Effect {
                    repository: forge::repository(value.required(b"repository")?)?,
                    resource: forge::resource(value.required(b"resource")?)?,
                    write: Box::new(forge::write(value.required(b"write")?)?),
                },
                b"release" => engine::ProposedAction::Release {
                    task: positive(&value, b"task")?,
                    hold: positive(&value, b"hold")?,
                    revision: positive(&value, b"revision")?,
                },
                b"batch" => engine::ProposedAction::Batch(nested::delegates(value.required(b"batch")?)?),
                b"amend" => engine::ProposedAction::Amend {
                    task: positive(&value, b"task")?,
                    revision: number(&value, b"revision")?,
                    amendment: nested::amendment(value.required(b"amendment")?)?,
                },
                b"widen" => engine::ProposedAction::Widen {
                    task: positive(&value, b"task")?,
                    authority: nested::authority(value.required(b"authority")?)?,
                },
                _ => return Err(Problem::Range(b"action")),
            };
            engine::Tool::Propose {
                action,
                reason: value.required(b"reason")?.text(b"reason")?,
                as_holder: optional_bool(&value, b"as_holder", false)?,
            }
        }
        b"mark_read" => {
            let messages = notes::numbers(value.required(b"messages")?, b"messages")?;
            if messages.is_empty() {
                return Err(Problem::Range(b"messages"));
            }
            engine::Tool::MarkRead { messages: messages.into_boxed() }
        }
        b"note" => {
            let (entry, recalled, range) = notes::new(&value)?;
            let headline = match value.field(b"headline")? {
                Some(value) => Some(value.text(b"headline")?),
                None => None,
            };
            let records = match value.field(b"records")? {
                Some(value) => notes::numbers(value, b"records")?.into_boxed(),
                None => Box::new([]),
            };
            match range {
                Some(range) => engine::Tool::NoteLines {
                    entry,
                    headline,
                    recalled: recalled.expect("range names its revision"),
                    range,
                    records,
                },
                None => engine::Tool::Note { entry, headline, recalled, records },
            }
        }
        b"recall" => {
            let (by, page) = notes::recall(&value)?;
            engine::Tool::Recall { by, page }
        }
        _ => return Err(Problem::UnknownTool),
    };
    Ok(Decoded::Call(engine::Call { completion: name.completion, position: name.position, tool }))
}

/// Decode the forge's bounded decision words.
fn decided(value: &Value) -> Result<temper_engine_domain_forge::DecidedCall, Problem> {
    use temper_engine_domain_forge as forge;
    let question = value.required(b"question")?.text(b"question")?;
    if question.len() > forge::DECIDED_QUESTION_BYTES {
        return Err(Problem::Range(b"question: at most 400 bytes"));
    }
    let items = value.required(b"options")?.array(b"options")?;
    if !forge::DECIDED_OPTIONS.contains(&items.len()) {
        return Err(Problem::Range(b"options: two to six options"));
    }
    let mut options = List::with_capacity(u32::try_from(items.len()).expect("two to six options"));
    for item in items {
        let option = item.text(b"options")?;
        if option.len() > forge::DECIDED_OPTION_BYTES {
            return Err(Problem::Range(b"options: each at most 120 bytes"));
        }
        options.push(option).expect("counted options");
    }
    let took = value.required(b"took")?.number(b"took")?;
    let took = u8::try_from(took).or(Err(Problem::Range(b"took: index into options, starting at zero")))?;
    if u32::from(took) >= options.len() {
        return Err(Problem::Range(b"took: index into options, starting at zero"));
    }
    let why = value.required(b"why")?.text(b"why")?;
    if why.len() > forge::DECIDED_WHY_BYTES {
        return Err(Problem::Range(b"why: at most 400 bytes"));
    }
    let kind = temper_protocol_reaches::Kind::named(&value.required(b"kind")?.text(b"kind")?).ok_or(Problem::Range(
        b"kind: wording, retry, implementation, tests, dependency, departure, money, irreversible, rules, other or findings",
    ))?;
    let paths = match value.field(b"paths")? {
        None => Box::new([]),
        Some(value) => {
            let items = value.array(b"paths")?;
            if items.len() > temper_protocol_reaches::PATHS {
                return Err(Problem::Range(b"paths: at most 16 paths"));
            }
            let mut paths = List::with_capacity(u32::try_from(items.len()).expect("at most 16 paths"));
            for item in items {
                let path = item.text(b"paths")?;
                if path.is_empty() {
                    return Err(Problem::Range(b"paths: a path is empty"));
                }
                if path.len() > temper_protocol_reaches::PATH_BYTES {
                    return Err(Problem::Range(b"paths: each at most 256 bytes"));
                }
                if path.starts_with(b"/") {
                    return Err(Problem::Range(b"paths: repository-relative paths, no leading /"));
                }
                paths.push(path).expect("counted paths");
            }
            paths.into_boxed()
        }
    };
    let under = match value.field(b"under")? {
        None => 0,
        Some(value) => {
            let number = value.number(b"under")?;
            if !(1..=20).contains(&number) {
                return Err(Problem::Range(b"under: item number 1 to 20"));
            }
            u8::try_from(number).expect("1 to 20")
        }
    };
    let answers = match value.field(b"answers")? {
        None => None,
        Some(value) => {
            let question = value.number(b"answers")?;
            if question == 0 {
                return Err(Problem::Range(b"answers: question number at least 1"));
            }
            Some(question)
        }
    };
    Ok(forge::DecidedCall { question, options: options.into_boxed(), took, why, kind, paths, under, answers })
}

fn number(value: &Value, field: &'static [u8]) -> Result<u64, Problem> {
    value.required(field)?.number(field)
}

fn positive(value: &Value, field: &'static [u8]) -> Result<u64, Problem> {
    let number = number(value, field)?;
    if number == 0 { Err(Problem::Range(field)) } else { Ok(number) }
}

// Only adapters for kept declarations use this route to admission.
pub(crate) fn kept_deferral_call(name: run::CallName, tool: &[u8], input: &run::HostInput) -> Result<Decoded, Problem> {
    let value = crate::json::parse(input.bytes())?;
    let tool = match tool {
        b"message" => message(&value, true)?,
        b"finding" => engine::Tool::Finding(crate::finding::decode(&value, true)?),
        _ => return Err(Problem::UnknownTool),
    };
    Ok(Decoded::Call(engine::Call { completion: name.completion, position: name.position, tool }))
}

fn message(value: &Value, kept_until: bool) -> Result<engine::Tool, Problem> {
    let holding = value.field(b"holding")?;
    let target = if holding.is_none() { Some(positive(value, b"target")?) } else { None };
    let words = value.required(b"words")?.text(b"words")?;
    let form = value.required(b"form")?.text(b"form")?;
    let until = value.field(b"until")?;
    if form.as_ref() != b"defer" && (until.is_some() || holding.is_some()) {
        return Err(Problem::Malformed);
    }
    let form = match form.as_ref() {
        b"words" => engine::MessageForm::Words,
        b"question" => engine::MessageForm::Question,
        b"answer" => engine::MessageForm::Answer { question: positive(value, b"question")? },
        b"defer" => {
            if words.is_empty() || words.len() > 200 {
                return Err(Problem::Range(b"words"));
            }
            for line_break in [b"\n".as_slice(), b"\r", b"\x0b", b"\x0c", b"\xc2\x85", b"\xe2\x80\xa8", b"\xe2\x80\xa9"]
            {
                if bytes::find(&words, line_break).is_some() {
                    return Err(Problem::Range(b"words"));
                }
            }
            if let Some(holding) = holding {
                if value.field(b"question")?.is_some() || value.field(b"target")?.is_some() {
                    return Err(Problem::Malformed);
                }
                let subject = holding.text(b"holding")?;
                if !(1..=64).contains(&subject.len()) {
                    return Err(Problem::Range(b"holding"));
                }
                let until = defer_until(until.ok_or(Problem::Missing(b"until"))?, kept_until)?;
                return Ok(engine::Tool::DeferHolding { subject, until, words });
            }
            engine::MessageForm::Defer {
                question: positive(value, b"question")?,
                until: defer_until(until.ok_or(Problem::Missing(b"until"))?, kept_until)?,
            }
        }
        _ => return Err(Problem::Range(b"form")),
    };
    Ok(engine::Tool::Message { target: target.expect("only a subject deferral omits the target"), form, words })
}

pub(crate) fn defer_until(until: &Value, kept_until: bool) -> Result<tasks::DeferUntil, Problem> {
    let Value::Object(fields) = until else { return Err(Problem::Type(b"until")) };
    let [(name, _)] = fields.as_ref() else { return Err(Problem::Malformed) };
    match name.as_ref() {
        b"answer" => Ok(tasks::DeferUntil::Answer { question: positive(until, b"answer")? }),
        b"task" => Ok(tasks::DeferUntil::Task { task: positive(until, b"task")? }),
        b"at" if kept_until => Ok(tasks::DeferUntil::At { at: Wall::from_nanos(number(until, b"at")?) }),
        _ => Err(Problem::Malformed),
    }
}

fn optional_bool(value: &Value, field: &'static [u8], default: bool) -> Result<bool, Problem> {
    match value.field(field)? {
        Some(value) => value.boolean(field),
        None => Ok(default),
    }
}

fn change_calls(value: &Value, models: &[engine::Model]) -> Result<Box<[engine::ChangeCall]>, Problem> {
    let Some(batch) = value.field(b"changes")? else { return Ok(Box::new([change(value, models)?])) };
    change_batch_options(value)?;
    let items = batch.array(b"changes")?;
    if items.is_empty() {
        return Err(Problem::Range(b"changes"));
    }
    let capacity = u32::try_from(items.len()).or(Err(Problem::TooLarge))?;
    let mut changes = List::with_capacity(capacity);
    for item in items {
        if changes.push(change(item.object(b"changes")?, models)?).is_err() {
            return Err(Problem::TooLarge);
        }
    }
    Ok(changes.into_boxed())
}

fn change_batch_options(value: &Value) -> Result<(), Problem> {
    if value.field(b"words")?.is_some() {
        return Err(Problem::Range(b"changes"));
    }
    for member in [
        b"repository".as_slice(),
        b"recipe",
        b"way",
        b"ci",
        b"up_to_date",
        b"approvals",
        b"name",
        b"landing",
        b"branch",
        b"merge",
        b"after",
        b"producer",
        b"llm",
        b"repairs",
        b"questions",
    ] {
        if value.field(member)?.is_some() {
            return Err(Problem::Beside(member));
        }
    }
    Ok(())
}

#[expect(clippy::too_many_lines, reason = "each change member is decoded together at the host-tool boundary")]
pub(crate) fn change(value: &Value, models: &[engine::Model]) -> Result<engine::ChangeCall, Problem> {
    if value.field(b"changes")?.is_some() {
        return Err(Problem::Range(b"changes"));
    }
    let words = value.required(b"words")?.text(b"words")?;
    if words.is_empty() {
        return Err(Problem::Range(b"words"));
    }
    let repository = match value.field(b"repository")? {
        Some(name) => {
            let name = name.text(b"repository")?;
            let mut slash = None;
            for (at, byte) in name.iter().enumerate() {
                if *byte == b'/' {
                    if slash.is_some() {
                        return Err(Problem::Range(b"repository"));
                    }
                    slash = Some(at);
                }
            }
            let slash = slash.ok_or(Problem::Range(b"repository"))?;
            if slash == 0 || slash.checked_add(1) == Some(name.len()) {
                return Err(Problem::Range(b"repository"));
            }
            Some(name)
        }
        None => None,
    };
    let name = match value.field(b"name")? {
        Some(name) => {
            let name = name.text(b"name")?;
            if name.is_empty() || name.len() > 64 {
                return Err(Problem::Range(b"name"));
            }
            Some(name)
        }
        None => None,
    };
    let landing = match value.field(b"landing")? {
        Some(landing) => {
            let landing = landing.text(b"landing")?;
            if landing.is_empty() {
                return Err(Problem::Range(b"landing"));
            }
            Some(if landing.as_ref() == b"goal" {
                engine::ChangeLanding::Goal
            } else {
                engine::ChangeLanding::Branch(landing)
            })
        }
        None => None,
    };
    let branch = match value.field(b"branch")? {
        Some(branch) => {
            let branch = branch.text(b"branch")?;
            Some(match branch.as_ref() {
                b"mine" => engine::ChangeBranch::Mine,
                _ if copy_branch_candidate(&branch) => engine::ChangeBranch::Named(branch),
                _ => return Err(Problem::Range(b"branch")),
            })
        }
        None => None,
    };
    let merge = match value.field(b"merge")? {
        Some(value) => Some(merge_commit(value)?),
        None => None,
    };
    let after = match value.field(b"after")? {
        Some(after) => {
            let items = after.array(b"after")?;
            let Ok(capacity) = u32::try_from(items.len()) else { return Err(Problem::TooLarge) };
            let mut after = List::with_capacity(capacity);
            for item in items {
                let dependency = match item {
                    Value::String(name) => {
                        if name.is_empty() {
                            return Err(Problem::Range(b"after"));
                        }
                        engine::ChangeAfter::Name(name.clone())
                    }
                    Value::Number(_) => {
                        let task = item.number(b"after")?;
                        if task == 0 {
                            return Err(Problem::Range(b"after"));
                        }
                        engine::ChangeAfter::Task(task)
                    }
                    Value::Object(_) | Value::Array(_) | Value::Boolean(_) | Value::Null => {
                        return Err(Problem::Type(b"after"));
                    }
                };
                if after.push(dependency).is_err() {
                    return Err(Problem::TooLarge);
                }
            }
            after.into_boxed()
        }
        None => Box::new([]),
    };
    let questions_ignored = match value.field(b"questions")? {
        Some(Value::String(text)) if text.as_ref() == b"up" => true,
        Some(Value::String(_)) => return Err(Problem::QuestionRoute),
        Some(Value::Object(_) | Value::Array(_) | Value::Number(_) | Value::Boolean(_) | Value::Null) => {
            return Err(Problem::Type(b"questions"));
        }
        None => false,
    };
    let repairs = match value.field(b"repairs")? {
        Some(value) => {
            let text = value.text(b"repairs")?;
            if text.len() != 40 && text.len() != 64 {
                return Err(Problem::Range(b"repairs"));
            }
            let mut commit = [0_u8; 32];
            for (pair, cell) in text.as_chunks::<2>().0.iter().zip(&mut commit) {
                for digit in pair {
                    let nibble = match digit {
                        b'0'..=b'9' => digit.saturating_sub(b'0'),
                        b'a'..=b'f' => digit.saturating_sub(b'a').saturating_add(10),
                        _ => return Err(Problem::Range(b"repairs")),
                    };
                    *cell = cell.saturating_mul(16).saturating_add(nibble);
                }
            }
            Some(commit)
        }
        None => None,
    };
    let producer = change_producer(value.field(b"producer")?)?;
    let llm = value.field(b"llm")?;
    Ok(engine::ChangeCall {
        words,
        recipe: recipe(value)?,
        work: role_work(value)?,
        repository,
        name,
        landing,
        branch,
        merge,
        after,
        after_present: value.field(b"after")?.is_some(),
        producer,
        llm: change_llm(llm, models)?,
        llm_present: llm.is_some(),
        questions_ignored,
        repairs,
    })
}

fn recipe(value: &Value) -> Result<Option<Box<[u8]>>, Problem> {
    optional_name(value, b"recipe")
}

fn optional_name(value: &Value, field: &'static [u8]) -> Result<Option<Box<[u8]>>, Problem> {
    let Some(value) = value.field(field)? else { return Ok(None) };
    let name = value.text(field)?;
    if !jig_domain_core::people::settings::is_name(&name) {
        return Err(Problem::Range(field));
    }
    Ok(Some(name))
}

fn role_work(value: &Value) -> Result<engine::RoleWork, Problem> {
    let approvals = match value.field(b"approvals")? {
        Some(value) => Some(approvals(value)?),
        None => None,
    };
    Ok(engine::RoleWork {
        way: optional_name(value, b"way")?,
        ci: named_bool(value, b"ci")?,
        up_to_date: named_bool(value, b"up_to_date")?,
        approvals,
        ..engine::RoleWork::default()
    })
}

pub(crate) fn named_bool(value: &Value, field: &'static [u8]) -> Result<Option<bool>, Problem> {
    match value.field(field)? {
        Some(value) => Ok(Some(value.boolean(field)?)),
        None => Ok(None),
    }
}

fn approvals(value: &Value) -> Result<Box<[engine::WorkApproval]>, Problem> {
    let rows = value.array(b"approvals")?;
    if rows.len() > 4 {
        return Err(Problem::Range(b"approvals"));
    }
    let mut approvals: List<engine::WorkApproval> = List::with_capacity(4);
    for row in rows {
        let role = row.required(b"role")?;
        let role = match role {
            Value::String(name) if name.as_ref() == b"owner" => 0,
            Value::String(_) => return Err(Problem::Range(b"role")),
            Value::Number(_) | Value::Object(_) | Value::Array(_) | Value::Boolean(_) | Value::Null => {
                role.small(b"role")?
            }
        };
        let people = row.required(b"people")?.small(b"people")?;
        if !(1..=16).contains(&people) {
            return Err(Problem::Range(b"people"));
        }
        for approval in approvals.as_slice() {
            if approval.role == role {
                return Err(Problem::Range(b"approvals"));
            }
        }
        approvals
            .push(engine::WorkApproval { role, people, freshness: engine::WorkFreshness::Clean })
            .expect("at most four approvals");
    }
    Ok(approvals.into_boxed())
}

fn change_producer(value: Option<&Value>) -> Result<Option<u32>, Problem> {
    let Some(value) = value else { return Ok(None) };
    let producer = value.small(b"producer")?;
    if producer == 0 {
        return Err(Problem::Range(b"producer"));
    }
    Ok(Some(producer))
}

fn change_llm(value: Option<&Value>, models: &[engine::Model]) -> Result<engine::ChangeLlm, Problem> {
    let mut llm = engine::ChangeLlm::default();
    let Some(value) = value else { return Ok(llm) };
    let Value::Object(members) = value else { return Err(Problem::Type(b"llm")) };
    for (role, choice) in members {
        match role.as_ref() {
            b"producer" => llm.producer = Some(change_choice(choice, models)?),
            b"review" => llm.review = Some(change_choice(choice, models)?),
            _ => return Err(Problem::Range(b"llm")),
        }
    }
    Ok(llm)
}

fn change_choice(value: &Value, models: &[engine::Model]) -> Result<tasks::LlmChoice, Problem> {
    let value = value.object(b"llm")?;
    let main = change_model_effort(value.required(b"main")?, models)?;
    let subagents = match value.field(b"sub_agents")? {
        Some(values) => {
            let items = values.array(b"sub_agents")?;
            let count = u32::try_from(items.len()).or(Err(Problem::TooLarge))?;
            if count > tasks::MODELS {
                return Err(Problem::TooLarge);
            }
            let mut subagents = List::with_capacity(count);
            for item in items {
                subagents.push(change_model_effort(item, models)?).or(Err(Problem::TooLarge))?;
            }
            subagents.into_boxed()
        }
        None => Box::new([]),
    };
    Ok(tasks::LlmChoice { later: None, account: None, main: Some(main), subagents: Some(subagents) })
}

fn change_model_effort(value: &Value, models: &[engine::Model]) -> Result<tasks::ModelEffort, Problem> {
    let value = value.object(b"model")?;
    let name = value.required(b"model")?.text(b"model")?;
    for (index, model) in models.iter().enumerate() {
        if model.name != name {
            continue;
        }
        let effort = match value.field(b"effort")? {
            Some(value) => {
                let name = value.text(b"effort")?;
                let mut found = None;
                for (index, effort) in model.efforts.iter().enumerate() {
                    if *effort == name {
                        found = Some(u8::try_from(index).or(Err(Problem::Range(b"effort")))?);
                        break;
                    }
                }
                Some(found.ok_or(Problem::Range(b"effort"))?)
            }
            None => None,
        };
        return Ok(tasks::ModelEffort {
            model: u8::try_from(index).or(Err(Problem::Range(b"model")))?,
            effort,
            speed: nested::model_speed(value)?,
        });
    }
    Err(Problem::Range(b"model"))
}

// A catch-up accepts either hexadecimal case; procedure parameters use lowercase.
// Only the engine knows the adopted prefix. Keep potential copy refs for its refusal.
fn copy_branch_candidate(branch: &[u8]) -> bool {
    let mut start = 0;
    for (index, &byte) in branch.iter().enumerate() {
        if byte == b'/' {
            start = index.saturating_add(1);
        }
    }
    let Some(leaf) = branch.get(start..) else { return false };
    let [b'p' | b'o', number @ ..] = leaf else { return false };
    if start == 0 || number.is_empty() {
        return false;
    }
    for byte in number {
        if !byte.is_ascii_digit() {
            return false;
        }
    }
    true
}

fn merge_commit(value: &Value) -> Result<[u8; 32], Problem> {
    let text = value.text(b"merge")?;
    if text.len() != 40 && text.len() != 64 {
        return Err(Problem::Range(b"merge"));
    }
    let mut commit = [0_u8; 32];
    for (pair, cell) in text.as_chunks::<2>().0.iter().zip(&mut commit) {
        let mut byte = 0_u8;
        for digit in pair {
            let digit = match digit.to_ascii_lowercase() {
                digit @ b'0'..=b'9' => digit.saturating_sub(b'0'),
                digit @ b'a'..=b'f' => digit.saturating_sub(b'a').saturating_add(10),
                _ => return Err(Problem::Range(b"merge")),
            };
            byte = byte.saturating_mul(16).saturating_add(digit);
        }
        *cell = byte;
    }
    Ok(commit)
}

fn amend(value: &Value) -> Result<engine::Tool, Problem> {
    let mark = named_bool(value, b"wake")?;
    let (mut amendment, keep_parameters) = match value.field(b"amendment")? {
        Some(fields) => (nested::amendment(fields)?, nested::keeps_parameters(fields)?),
        None if mark.is_some() => (tasks::Amendment::with_reason(Box::new([])), false),
        None => return Err(Problem::Missing(b"amendment")),
    };
    amendment.wake_mark = mark;
    let priority = match amendment.tracked {
        Some(tasks::Tracking::Tracked { .. }) => true,
        Some(tasks::Tracking::Untracked) | None => false,
    };
    let revision = match value.field(b"revision")? {
        Some(value) => value.number(b"revision")?,
        None if amendment.wake_mark_only() => 0,
        None if priority
            && mark.is_none()
            && amendment.spec.is_none()
            && amendment.wake.is_none()
            && amendment.dependencies.is_none()
            && amendment.authority.is_none()
            && amendment.instructions.is_none()
            && amendment.llm.is_none() =>
        {
            0
        }
        None => return Err(Problem::Missing(b"revision")),
    };
    Ok(engine::Tool::Amend { keep_parameters, target: positive(value, b"target")?, revision, amendment })
}

fn task_read_field(value: &Value) -> Result<jig_domain_core::reads::TaskTextField, Problem> {
    use jig_domain_core::reads::TaskTextField;
    match value.field(b"field")? {
        None => Ok(TaskTextField::Specification),
        Some(field) => match field.text(b"field")?.as_ref() {
            b"specification" => Ok(TaskTextField::Specification),
            b"result" => Ok(TaskTextField::Result),
            _ => Err(Problem::Range(b"field")),
        },
    }
}

fn task_read(value: &Value) -> Result<engine::Tool, Problem> {
    Ok(engine::Tool::ReadTask {
        field: task_read_field(value)?,
        task: positive(value, b"task")?,
        from: match value.field(b"from")? {
            Some(from) => from.number(b"from")?,
            None => 0,
        },
    })
}

pub(crate) fn forge_repository(value: &Value) -> Result<Option<Box<[u8]>>, Problem> {
    match value.field(b"repository")? {
        Some(value) => {
            let name = value.text(b"repository")?;
            if name.is_empty() { Ok(None) } else { Ok(Some(name)) }
        }
        None => Ok(None),
    }
}

#[cfg(test)]
#[path = "tests/declarations.rs"]
mod tests;
