//! Typed task values admitted from bounded JSON host inputs. Root authority
//! and tasks still check these values against current durable facts.

use alloc::boxed::Box;
use jig_domain_core_vocabulary as engine;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Duration, List, Wall};

use crate::{Problem, json::Node};

pub(crate) fn delegate(value: Node<'_>) -> Result<engine::Delegate, Problem> {
    let executor = executor(value.required(b"executor")?)?;
    let spec = spec(value.required(b"spec")?)?;
    let contract = contract(value.required(b"contract")?)?;
    let authority = authority(value.required(b"authority")?)?;
    let symbolic_grants = match value.field(b"symbolic_grants")? {
        Some(grants) => grants_list(grants)?,
        None => Box::new([]),
    };
    let dependencies = match value.field(b"dependencies")? {
        Some(items) => {
            let mut items = items.array()?;
            let Ok(capacity) = u32::try_from(items.len()) else {
                return Err(Problem { field: b"", why: crate::Why::TooLarge });
            };
            let mut out = List::with_capacity(capacity);
            for _ in 0..items.len() {
                let item = items.next().expect("counted array element");
                let kind = item.required(b"kind")?.text()?;
                let dependency = match kind.as_ref() {
                    b"batch" => engine::Dependency::Batch(item.required(b"number")?.small()?),
                    b"existing" => engine::Dependency::Existing(item.required(b"number")?.number()?),
                    _ => return Err(Problem { field: b"kind", why: crate::Why::Range }),
                };
                let Ok(()) = out.push(dependency) else {
                    return Err(Problem { field: b"", why: crate::Why::TooLarge });
                };
            }
            out.into_boxed()
        }
        None => Box::new([]),
    };
    let wake = match value.field(b"wake")? {
        Some(wake) => Some(wake_policy(wake)?),
        None => None,
    };
    let label = match value.field(b"label")? {
        Some(value) => value.small()?,
        None => 0,
    };
    let tracked = match value.field(b"tracked")? {
        Some(value) => Some(value.small()?),
        None => None,
    };
    let flags = match value.field(b"flags")? {
        Some(value) => flags(value)?,
        None => tasks::Flags::PLAIN,
    };
    let budget = match value.field(b"budget")? {
        Some(budget) => {
            let allowed = budget.required(b"as_allowed")?;
            jig_domain_core_vocabulary::people::Budget::AsAllowed {
                cap: match allowed.field(b"cap")? {
                    Some(value) => Some(value.number()?),
                    None => None,
                },
            }
        }
        None => jig_domain_core_vocabulary::people::Budget::Named,
    };
    Ok(engine::Delegate {
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        deadline: tasks::Deadline::Named,
        executor,
        spec,
        contract,
        authority,
        llm: llm(value.field(b"llm")?)?,
        symbolic_grants,
        dependencies,
        wake,
        wake_mark: false,
        label,
        flags,
        tracked,
        budget,
    })
}

pub(crate) fn delegates(value: Node<'_>) -> Result<Box<[engine::Delegate]>, Problem> {
    let mut items = value.array()?;
    let Ok(capacity) = u32::try_from(items.len()) else {
        return Err(Problem { field: b"", why: crate::Why::TooLarge });
    };
    let mut out = List::with_capacity(capacity);
    for _ in 0..items.len() {
        let item = items.next().expect("counted array element");
        let Ok(()) = out.push(delegate(item)?) else { return Err(Problem { field: b"", why: crate::Why::TooLarge }) };
    }
    Ok(out.into_boxed())
}

/// Whether a host spec amendment omits its parameter replacement (domain/tasks/changes.md).
pub(crate) fn keeps_parameters(value: Node<'_>) -> Result<bool, Problem> {
    match value.field(b"spec")? {
        Some(spec) => Ok(spec.field(b"parameters")?.is_none()),
        None => Ok(false),
    }
}

pub(crate) fn amendment(value: Node<'_>) -> Result<tasks::Amendment, Problem> {
    let spec = match value.field(b"spec")? {
        Some(value) => Some(spec(value)?),
        None => None,
    };
    let wake = match value.field(b"wake")? {
        Some(value) => Some(wake_policy(value)?),
        None => None,
    };
    let dependencies = match value.field(b"dependencies")? {
        Some(value) => Some(numbers(value)?),
        None => None,
    };
    let authority = match value.field(b"authority")? {
        Some(value) => Some(authority(value)?),
        None => None,
    };
    let instructions = match value.field(b"instructions")? {
        Some(value) => Some(value.text()?),
        None => None,
    };
    Ok(tasks::Amendment {
        cadence: None,
        name: None,
        tracked: match value.field(b"tracked")? {
            Some(value) if value.object() => {
                Some(tasks::Tracking::Tracked { priority: value.required(b"priority")?.small()? })
            }
            Some(value) if value.text()?.as_ref() == b"untracked" => Some(tasks::Tracking::Untracked),
            Some(_) => return Err(Problem { field: b"tracked", why: crate::Why::Range }),
            None => None,
        },
        addressed: None,
        instructions,
        release: None,
        spec,
        wake,
        wake_mark: None,
        dependencies,
        authority,
        llm: llm(value.field(b"llm")?)?,
        reason: value.required(b"reason")?.text()?,
    })
}

fn executor(value: Node<'_>) -> Result<tasks::Executor, Problem> {
    let kind = value.required(b"kind")?.text()?;
    match kind.as_ref() {
        b"agent" => Ok(tasks::Executor::Agent { charter: value.required(b"charter")?.small()? }),
        b"procedure" => Ok(tasks::Executor::Procedure {
            connector: value.required(b"connector")?.narrow()?,
            code: value.required(b"code")?.small()?,
        }),
        b"person" => Ok(tasks::Executor::Person(tasks::PersonAddress::Person(value.required(b"person")?.number()?))),
        b"role" => Ok(tasks::Executor::Person(tasks::PersonAddress::Role(value.required(b"role")?.small()?))),
        _ => Err(Problem { field: b"kind", why: crate::Why::Range }),
    }
}

fn spec(value: Node<'_>) -> Result<tasks::Spec, Problem> {
    let words = value.required(b"words")?.text()?;
    let parameters = match value.field(b"parameters")? {
        Some(items) => {
            let mut items = items.array()?;
            let Ok(capacity) = u32::try_from(items.len()) else {
                return Err(Problem { field: b"", why: crate::Why::TooLarge });
            };
            let mut out = List::with_capacity(capacity);
            for _ in 0..items.len() {
                let item = items.next().expect("counted array element");
                let name = item.required(b"name")?.small()?;
                let kind = item.required(b"kind")?.text()?;
                let parameter = match kind.as_ref() {
                    b"number" => tasks::Parameter::Number { name, value: item.required(b"value")?.number()? },
                    b"bytes" => tasks::Parameter::Bytes { name, value: item.required(b"value")?.text()? },
                    b"resource" => tasks::Parameter::Resource {
                        name,
                        connector: item.required(b"connector")?.narrow()?,
                        resource: item.required(b"resource")?.number()?,
                    },
                    _ => return Err(Problem { field: b"kind", why: crate::Why::Range }),
                };
                let Ok(()) = out.push(parameter) else { return Err(Problem { field: b"", why: crate::Why::TooLarge }) };
            }
            out.into_boxed()
        }
        None => Box::new([]),
    };
    let inputs = match value.field(b"inputs")? {
        Some(items) => numbers(items)?,
        None => Box::new([]),
    };
    Ok(tasks::Spec {
        job: None,
        asks: match value.field(b"asks")? {
            Some(value) => value.boolean()?,
            None => false,
        },
        words,
        parameters,
        inputs,
    })
}

fn contract(value: Node<'_>) -> Result<tasks::Contract, Problem> {
    let kind = value.required(b"kind")?.text()?;
    match kind.as_ref() {
        b"report" => Ok(tasks::Contract::Report { words: value.required(b"words")?.small()? }),
        b"change" => Ok(tasks::Contract::Change {
            connector: value.required(b"connector")?.narrow()?,
            kind: value.required(b"change_kind")?.narrow()?,
            words: value.required(b"words")?.small()?,
            choices: Box::new([]),
        }),
        b"verdict" => {
            let mut choices = value.required(b"choices")?.array()?;
            let Ok(capacity) = u32::try_from(choices.len()) else {
                return Err(Problem { field: b"", why: crate::Why::TooLarge });
            };
            let mut out = List::with_capacity(capacity);
            for _ in 0..choices.len() {
                let choice = choices.next().expect("counted array element");
                let Ok(()) = out.push(tasks::Verdict {
                    fields: field_rules(choice)?,
                    code: choice.required(b"code")?.small()?,
                    words: choice.required(b"words")?.small()?,
                    followups: 0,
                }) else {
                    return Err(Problem { field: b"", why: crate::Why::TooLarge });
                };
            }
            Ok(tasks::Contract::Verdict { choices: out.into_boxed() })
        }
        _ => Err(Problem { field: b"kind", why: crate::Why::Range }),
    }
}

fn field_rules(value: Node<'_>) -> Result<Box<[tasks::FieldRule]>, Problem> {
    let Some(fields) = value.field(b"fields")? else { return Ok(Box::new([])) };
    let mut fields = fields.array()?;
    let Ok(capacity) = u32::try_from(fields.len()) else {
        return Err(Problem { field: b"", why: crate::Why::TooLarge });
    };
    let mut rules = List::with_capacity(capacity);
    for _ in 0..fields.len() {
        let field = fields.next().expect("counted array element");
        let Ok(()) = rules
            .push(tasks::FieldRule { name: field.required(b"name")?.text()?, max: field.required(b"max")?.small()? })
        else {
            return Err(Problem { field: b"", why: crate::Why::TooLarge });
        };
    }
    Ok(rules.into_boxed())
}

pub(crate) fn authority(value: Node<'_>) -> Result<tasks::Authority, Problem> {
    let tools = tasks::Tools(value.required(b"tools")?.number()?);
    let grants = grants_list(value.required(b"grants")?)?;
    let delegation = value.required(b"delegation")?;
    let mut kinds = delegation.required(b"kinds")?.array()?;
    let Ok(capacity) = u32::try_from(kinds.len()) else {
        return Err(Problem { field: b"", why: crate::Why::TooLarge });
    };
    let mut permitted = List::with_capacity(capacity);
    for _ in 0..kinds.len() {
        let item = kinds.next().expect("counted array element");
        let kind = item.required(b"kind")?.text()?;
        let executor = match kind.as_ref() {
            b"agent" => tasks::AuthorityExecutor::Charter(item.required(b"number")?.small()?),
            b"procedure" => tasks::AuthorityExecutor::Procedure(item.required(b"number")?.small()?),
            b"role" => tasks::AuthorityExecutor::Role(item.required(b"number")?.small()?),
            _ => return Err(Problem { field: b"kind", why: crate::Why::Range }),
        };
        let Ok(()) = permitted.push(executor) else { return Err(Problem { field: b"", why: crate::Why::TooLarge }) };
    }
    let budget = value.required(b"budget")?;
    let deadline = match budget.field(b"deadline")? {
        Some(deadline) => Some(Wall::from_nanos(deadline.number()?)),
        None => None,
    };
    let Ok(notes) = u8::try_from(value.required(b"notes")?.narrow()?) else {
        return Err(Problem { field: b"notes", why: crate::Why::Range });
    };
    let note_resources = match value.field(b"note_resources")? {
        Some(scopes) => note_resources_list(scopes)?,
        None => Box::new([]),
    };
    Ok(tasks::Authority {
        tools,
        // A delegate names no models: the core gives it its creator's (domain/authority.md, 3).
        models: tasks::Models::NONE,
        grants,
        delegation: tasks::Delegation {
            kinds: permitted.into_boxed(),
            tasks: delegation.required(b"tasks")?.small()?,
            depth: delegation.required(b"depth")?.small()?,
        },
        budget: tasks::Budget { spend: budget.required(b"spend")?.number()?, deadline },
        notes: tasks::Scopes(notes),
        note_resources,
    })
}

fn note_resources_list(value: Node<'_>) -> Result<Box<[tasks::ResourceScope]>, Problem> {
    let mut scopes = value.array()?;
    let Ok(capacity) = u32::try_from(scopes.len()) else {
        return Err(Problem { field: b"", why: crate::Why::TooLarge });
    };
    let mut out = List::with_capacity(capacity);
    for _ in 0..scopes.len() {
        let scope = scopes.next().expect("counted array element");
        let pattern = scope.required(b"pattern")?;
        let terminal = pattern.required(b"terminal")?.text()?;
        let bytes = pattern.required(b"last")?.text()?;
        let last = match terminal.as_ref() {
            b"exact" => tasks::Last::Exact(bytes),
            b"open" => tasks::Last::Open(bytes),
            _ => return Err(Problem { field: b"kind", why: crate::Why::Range }),
        };
        let Ok(()) = out.push(tasks::ResourceScope {
            connector: scope.required(b"connector")?.narrow()?,
            pattern: tasks::Pattern { segments: texts(pattern.required(b"segments")?)?, last },
        }) else {
            return Err(Problem { field: b"", why: crate::Why::TooLarge });
        };
    }
    Ok(out.into_boxed())
}

fn grants_list(value: Node<'_>) -> Result<Box<[tasks::Grant]>, Problem> {
    let mut grants = value.array()?;
    let Ok(capacity) = u32::try_from(grants.len()) else {
        return Err(Problem { field: b"", why: crate::Why::TooLarge });
    };
    let mut out = List::with_capacity(capacity);
    for _ in 0..grants.len() {
        let grant = grants.next().expect("counted array element");
        let segments = texts(grant.required(b"segments")?)?;
        let terminal = grant.required(b"terminal")?.text()?;
        let bytes = grant.required(b"last")?.text()?;
        let last = match terminal.as_ref() {
            b"exact" => tasks::Last::Exact(bytes),
            b"open" => tasks::Last::Open(bytes),
            _ => return Err(Problem { field: b"kind", why: crate::Why::Range }),
        };
        let Ok(()) = out.push(tasks::Grant {
            connector: grant.required(b"connector")?.narrow()?,
            kind: grant.required(b"kind")?.narrow()?,
            pattern: tasks::Pattern { segments, last },
        }) else {
            return Err(Problem { field: b"", why: crate::Why::TooLarge });
        };
    }
    Ok(out.into_boxed())
}

fn wake_policy(value: Node<'_>) -> Result<tasks::WakePolicy, Problem> {
    Ok(tasks::WakePolicy {
        words: wake_rule(value.required(b"words")?)?,
        notices: wake_rule(value.required(b"notices")?)?,
        news: wake_rule(value.required(b"news")?)?,
        results: match value.required(b"results")?.text()?.as_ref() {
            b"never" => tasks::ResultsWake::Never,
            b"each" => tasks::ResultsWake::Each,
            b"last_or_failure" => tasks::ResultsWake::LastOrFailure,
            _ => return Err(Problem { field: b"kind", why: crate::Why::Range }),
        },
        questions: value.required(b"questions")?.boolean()?,
        answers: value.required(b"answers")?.boolean()?,
        timers: value.required(b"timers")?.boolean()?,
    })
}

fn wake_rule(value: Node<'_>) -> Result<tasks::WakeRule, Problem> {
    match value.required(b"kind")?.text()?.as_ref() {
        b"never" => Ok(tasks::WakeRule::Never),
        b"immediate" => Ok(tasks::WakeRule::Immediate),
        b"batch" => Ok(tasks::WakeRule::Batch {
            count: value.required(b"count")?.small()?,
            age: Duration::from_nanos(value.required(b"age")?.number()?),
        }),
        _ => Err(Problem { field: b"kind", why: crate::Why::Range }),
    }
}

fn numbers(value: Node<'_>) -> Result<Box<[u64]>, Problem> {
    let mut items = value.array()?;
    let Ok(capacity) = u32::try_from(items.len()) else {
        return Err(Problem { field: b"", why: crate::Why::TooLarge });
    };
    let mut out = List::with_capacity(capacity);
    for _ in 0..items.len() {
        let item = items.next().expect("counted array element");
        let Ok(()) = out.push(item.number()?) else { return Err(Problem { field: b"", why: crate::Why::TooLarge }) };
    }
    Ok(out.into_boxed())
}

fn texts(value: Node<'_>) -> Result<Box<[Box<[u8]>]>, Problem> {
    let mut items = value.array()?;
    let Ok(capacity) = u32::try_from(items.len()) else {
        return Err(Problem { field: b"", why: crate::Why::TooLarge });
    };
    let mut out = List::with_capacity(capacity);
    for _ in 0..items.len() {
        let item = items.next().expect("counted array element");
        let Ok(()) = out.push(item.text()?) else { return Err(Problem { field: b"", why: crate::Why::TooLarge }) };
    }
    Ok(out.into_boxed())
}

fn flags(value: Node<'_>) -> Result<tasks::Flags, Problem> {
    let retention = value.required(b"retention")?.text()?;
    Ok(tasks::Flags {
        ended_by: tasks::EndedBy::Result,
        conversation: value.required(b"conversation")?.boolean()?,
        listed: value.required(b"listed")?.boolean()?,
        retention: match retention.as_ref() {
            b"kept" => tasks::Retention::Kept,
            b"forgotten_once_read" => tasks::Retention::ForgottenOnceRead,
            _ => return Err(Problem { field: b"retention", why: crate::Why::Range }),
        },
    })
}

// Host-tool JSON is described per declaration, inside the unchanged worker call envelope.
// Model/effort indices are the core's configured order; account numbers are durable names.
fn llm(value: Option<Node<'_>>) -> Result<Option<tasks::LlmChoice>, Problem> {
    let Some(value) = value else { return Ok(None) };
    let subagents = if let Some(values) = value.field(b"subagents")? {
        let mut items = values.array()?;
        let Ok(count) = u32::try_from(items.len()) else {
            return Err(Problem { field: b"subagents", why: crate::Why::TooLarge });
        };
        if count > tasks::MODELS {
            return Err(Problem { field: b"subagents", why: crate::Why::TooLarge });
        }
        let mut subagents = List::with_capacity(count);
        for _ in 0..items.len() {
            let item = items.next().expect("counted array element");
            let Ok(()) = subagents.push(model_effort(item)?) else {
                return Err(Problem { field: b"subagents", why: crate::Why::TooLarge });
            };
        }
        Some(subagents.into_boxed())
    } else {
        None
    };
    Ok(Some(tasks::LlmChoice {
        later: None,
        account: match value.field(b"account")? {
            Some(value) => Some(value.small()?),
            None => None,
        },
        main: match value.field(b"main")? {
            Some(main) => Some(model_effort(main)?),
            None => None,
        },
        subagents,
    }))
}

fn model_effort(value: Node<'_>) -> Result<tasks::ModelEffort, Problem> {
    Ok(tasks::ModelEffort {
        model: model_index(value.required(b"model")?, b"model")?,
        effort: match value.field(b"effort")? {
            Some(value) => Some(model_index(value, b"effort")?),
            None => None,
        },
        speed: None,
    })
}
fn model_index(value: Node<'_>, field: &'static [u8]) -> Result<u8, Problem> {
    match u8::try_from(value.small()?) {
        Ok(value) => Ok(value),
        Err(_) => Err(Problem { field, why: crate::Why::Range }),
    }
}
