use crate::{Decoded, Limits, Problem, Why, json, nested, notes};
use alloc::boxed::Box;
use jig_domain_core_vocabulary as core;
use jig_domain_core_vocabulary::people::operations::{
    Amending, Batch, Op, Proposed,
    party::{EscalationDecision, ProposalDecision, Proposer},
};
use jig_domain_core_vocabulary::tasks;
use skein_lib::Wall;

#[must_use]
pub fn decode(tool: &[u8], input: &[u8], limits: &Limits) -> Decoded {
    let mut known = false;
    for item in crate::declarations() {
        if item.name == tool {
            known = true;
        }
    }
    if !known {
        return Decoded::NotMine;
    }
    match read(tool, input, limits) {
        Ok(decoded) => decoded,
        Err(problem) => Decoded::Problem(problem),
    }
}

fn read(tool: &[u8], input: &[u8], limits: &Limits) -> Result<Decoded, Problem> {
    let value = json::parse(input, limits)?;
    let value = json::Node::root(&value, limits);
    let op = match tool {
        b"settings" => return Ok(Decoded::Read(Box::new(settings_query(value)?))),
        b"propose_settings" => return settings(value, limits),
        b"delegate" => Op::Create { batch: Batch::Tasks(marked_batch(value, limits)?) },
        b"message" => message(value)?,
        b"mark_read" => {
            let messages = notes::numbers(value.required(b"messages")?, b"messages")?;
            if messages.is_empty() {
                return Err(Problem { field: b"messages", why: Why::Range });
            }
            Op::MarkRead { messages: messages.into_boxed() }
        }
        b"cancel" => Op::Cancel {
            task: value.required(b"target")?.number()?,
            reason: value.required(b"reason")?.text()?,
            grace: match value.field(b"grace")? {
                Some(value) => Some(skein_lib::Duration::from_nanos(value.number()?)),
                None => None,
            },
        },
        b"release" => Op::Release {
            task: value.required(b"target")?.number()?,
            revision: value.required(b"revision")?.number()?,
            again: match value.field(b"again")? {
                Some(value) => Some(value.boolean()?),
                None => None,
            },
        },
        b"introduce" => {
            Op::Introduce { left: value.required(b"left")?.number()?, right: value.required(b"right")?.number()? }
        }
        b"withdraw" => Op::Withdraw { proposal: value.required(b"proposal")?.number()? },
        b"unsubscribe" => Op::Unsubscribe { subscription: value.required(b"subscription")?.number()? },
        b"amend" => amend(value)?,
        b"decide" => match value.required(b"kind")?.text()?.as_ref() {
            b"proposal" => {
                let decision = match value.required(b"decision")?.text()?.as_ref() {
                    b"accept" => ProposalDecision::Accept,
                    b"reject" => ProposalDecision::Reject { reason: value.required(b"reason")?.text()? },
                    b"pass" => ProposalDecision::Pass,
                    _ => return Err(Problem { field: b"decision", why: Why::Range }),
                };
                Op::DecideProposal {
                    proposer: Proposer::Task(value.required(b"proposer")?.number()?),
                    proposal: value.required(b"proposal")?.number()?,
                    decision,
                    running: None,
                }
            }
            b"escalation" => {
                let decision = match value.required(b"decision")?.text()?.as_ref() {
                    b"release" => EscalationDecision::Release,
                    b"reject" => EscalationDecision::Reject { reason: value.required(b"reason")?.text()? },
                    b"pass" => EscalationDecision::Pass,
                    _ => return Err(Problem { field: b"decision", why: Why::Range }),
                };
                Op::DecideEscalation {
                    task: value.required(b"task")?.number()?,
                    revision: value.required(b"revision")?.number()?,
                    decision,
                }
            }
            _ => return Err(Problem { field: b"kind", why: Why::Range }),
        },
        b"subscribe" => {
            let kind = match value.required(b"kind")?.text()?.as_ref() {
                b"task" => tasks::SubscriptionKind::Task {
                    target: value.required(b"target")?.number()?,
                    held: match value.field(b"held")? {
                        Some(value) => value.boolean()?,
                        None => false,
                    },
                    result: true,
                },
                b"timer" => tasks::SubscriptionKind::Timer {
                    at: Wall::from_nanos(value.required(b"at")?.number()?),
                    period: match value.field(b"period")? {
                        Some(value) => Some(skein_lib::Duration::from_nanos(value.number()?)),
                        None => None,
                    },
                },
                _ => return Err(Problem { field: b"kind", why: Why::Range }),
            };
            Op::Subscribe { kind }
        }
        b"propose" => propose(value, limits)?,
        b"note" => notes::new(value)?,
        b"recall" => {
            let (by, page) = notes::recall(value)?;
            return Ok(Decoded::Read(Box::new(core::reads::Read::Recall { by, page })));
        }
        _ => return Err(Problem { field: b"", why: Why::Malformed }),
    };
    Ok(Decoded::Act(op))
}

pub fn batch(input: &[u8], limits: &Limits) -> Result<Box<[core::Delegate]>, Problem> {
    let value = json::parse(input, limits)?;
    let value = json::Node::root(&value, limits);
    marked_batch(value, limits)
}

fn marked_batch(value: json::Node<'_>, limits: &Limits) -> Result<Box<[core::Delegate]>, Problem> {
    let mark = match value.field(b"wake")? {
        Some(mark) => mark.boolean()?,
        None => false,
    };
    let mut batch = delegates(value.required(b"batch")?, limits)?;
    if mark {
        for member in &mut batch {
            member.wake_mark = true;
        }
    }
    Ok(batch)
}

fn delegates(value: json::Node<'_>, limits: &Limits) -> Result<Box<[core::Delegate]>, Problem> {
    if value.array()?.len() > skein_lib::length::usize_of(limits.batch) {
        return Err(Problem { field: b"batch", why: Why::TooLarge });
    }
    let batch = nested::delegates(value)?;
    let mut allowed = false;
    for member in &batch {
        if let jig_domain_core_vocabulary::people::Budget::AsAllowed { .. } = member.budget {
            if allowed {
                return Err(Problem { field: b"budget", why: Why::Malformed });
            }
            allowed = true;
        }
    }
    Ok(batch)
}

fn message(value: json::Node<'_>) -> Result<Op, Problem> {
    let form = value.required(b"form")?.text()?;
    let until = value.field(b"until")?;
    let holding = value.field(b"holding")?;
    if form.as_ref() == b"defer" {
        let until = until.ok_or(Problem { field: b"until", why: Why::Missing })?;
        if let Some(holding) = holding {
            if value.field(b"question")?.is_some() || value.field(b"target")?.is_some() {
                return Err(Problem { field: b"holding", why: Why::Malformed });
            }
            let subject = holding.text()?;
            if !(1..=64).contains(&subject.len()) {
                return Err(Problem { field: b"holding", why: Why::Range });
            }
            return Ok(Op::DeferHolding {
                subject,
                until: defer_until(until)?,
                words: value.required(b"words")?.text()?,
            });
        }
        return Ok(Op::Defer {
            task: value.required(b"target")?.number()?,
            question: value.required(b"question")?.number()?,
            until: defer_until(until)?,
            words: value.required(b"words")?.text()?,
        });
    }
    if until.is_some() {
        return Err(Problem { field: b"until", why: Why::Malformed });
    }
    if holding.is_some() {
        return Err(Problem { field: b"holding", why: Why::Malformed });
    }
    let kind = match form.as_ref() {
        b"words" => tasks::MessageKind::Words,
        b"question" => tasks::MessageKind::Question,
        b"answer" => tasks::MessageKind::Answer { question: value.required(b"question")?.number()? },
        _ => return Err(Problem { field: b"form", why: Why::Range }),
    };
    Ok(Op::Message { task: value.required(b"target")?.number()?, kind, words: value.required(b"words")?.text()? })
}

fn defer_until(value: json::Node<'_>) -> Result<tasks::DeferUntil, Problem> {
    match value.only_field()? {
        b"answer" => Ok(tasks::DeferUntil::Answer { question: value.required(b"answer")?.number()? }),
        b"task" => Ok(tasks::DeferUntil::Task { task: value.required(b"task")?.number()? }),
        b"at" => Ok(tasks::DeferUntil::At { at: Wall::from_nanos(value.required(b"at")?.number()?) }),
        _ => Err(Problem { field: b"until", why: Why::Malformed }),
    }
}

fn propose(value: json::Node<'_>, limits: &Limits) -> Result<Op, Problem> {
    let reason = value.required(b"reason")?.text()?;
    let kind = value.required(b"action")?.text()?;
    let proposed = match kind.as_ref() {
        b"release" => Proposed::Task(tasks::ProposalAction::ReleasePlaced {
            task: value.required(b"task")?.number()?,
            hold: value.required(b"hold")?.number()?,
            revision: value.required(b"revision")?.number()?,
        }),
        b"amend" => Proposed::Task(tasks::ProposalAction::Amend {
            task: value.required(b"target")?.number()?,
            revision: value.required(b"revision")?.number()?,
            amendment: nested::amendment(value.required(b"amendment")?)?,
        }),
        b"widen" => Proposed::Task(tasks::ProposalAction::Widen {
            task: 0,
            authority: nested::authority(value.required(b"authority")?)?,
        }),
        b"batch" => Proposed::Batch(Batch::Tasks(delegates(value.required(b"batch")?, limits)?)),
        _ => return Err(Problem { field: b"action", why: Why::Range }),
    };
    Ok(Op::Propose { proposed, reason, as_holder: false })
}

fn amend(value: json::Node<'_>) -> Result<Op, Problem> {
    let mark = match value.field(b"wake")? {
        Some(mark) => Some(mark.boolean()?),
        None => None,
    };
    let (mut amendment, keep_parameters) = match value.field(b"amendment")? {
        Some(fields) => (nested::amendment(fields)?, nested::keeps_parameters(fields)?),
        None if mark.is_some() => (tasks::Amendment::with_reason(Box::new([])), false),
        None => return Err(Problem { field: b"amendment", why: Why::Missing }),
    };
    amendment.wake_mark = mark;
    let priority = match amendment.tracked {
        Some(tasks::Tracking::Tracked { .. }) => true,
        Some(tasks::Tracking::Untracked) | None => false,
    };
    let revision = match value.field(b"revision")? {
        Some(value) => value.number()?,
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
        None => return Err(Problem { field: b"revision", why: Why::Missing }),
    };
    Ok(Op::Amend {
        task: value.required(b"target")?.number()?,
        revision,
        change: Amending::Tasks { amendment: Box::new(amendment), keep_parameters },
    })
}

fn settings(value: json::Node<'_>, limits: &Limits) -> Result<Decoded, Problem> {
    let set = value.required(b"set")?;
    let set = set.string().or(Err(Problem { field: b"set", why: Why::Type }))?;
    let Ok(count) = u32::try_from(set.len() / 2) else {
        return Err(Problem { field: b"set", why: Why::TooLarge });
    };
    if set.len() % 2 != 0 || count > limits.input_bytes {
        return Err(Problem { field: b"set", why: Why::Malformed });
    }
    let mut bytes = skein_lib::List::with_capacity(count);
    for &[high, low] in set.as_chunks::<2>().0 {
        let high = hex(high)?;
        let low = hex(low)?;
        let byte = high.checked_mul(16).expect("high hex nibble").checked_add(low).expect("low hex nibble");
        bytes.push(byte).expect("bounded settings bytes");
    }
    Ok(Decoded::Settings {
        against: value.required(b"against")?.small()?,
        set: bytes.into_boxed(),
        // JSON admission bounds the bytes; the core decides the people.words refusal.
        reason: skein_lib::bytes::copy_of(value.required(b"reason")?.string()?),
    })
}
fn hex(byte: u8) -> Result<u8, Problem> {
    match byte {
        b'0'..=b'9' => Ok(byte.checked_sub(b'0').expect("decimal digit")),
        b'a'..=b'f' => Ok(byte.checked_sub(b'a').expect("hex letter").checked_add(10).expect("hex digit")),
        b'A'..=b'F' => Ok(byte.checked_sub(b'A').expect("hex letter").checked_add(10).expect("hex digit")),
        _ => Err(Problem { field: b"set", why: Why::Range }),
    }
}

fn settings_query(value: json::Node<'_>) -> Result<core::reads::Read, Problem> {
    if value.required(b"kind")?.text()?.as_ref() == b"proposal" {
        let task = value.field(b"task")?;
        let party = value.field(b"party")?;
        let proposer = match task {
            Some(task) => {
                if party.is_some() {
                    return Err(Problem { field: b"party", why: Why::Range });
                }
                Proposer::Task(task.number()?)
            }
            None => Proposer::Party(value.required(b"party")?.number()?),
        };
        return Ok(core::reads::Read::Proposal { proposer, proposal: value.required(b"number")?.number()? });
    }
    settings_read(value)
}

fn settings_read(value: json::Node<'_>) -> Result<core::reads::Read, Problem> {
    Ok(match value.required(b"kind")?.text()?.as_ref() {
        b"inventory" => core::reads::Read::Settings,
        b"setting" => {
            let setting = match value.required(b"setting")?.text()?.as_ref() {
                b"model" => core::settings::Setting::Model(value.required(b"number")?.small()?),
                b"charter" => core::settings::Setting::Charter(value.required(b"number")?.small()?),
                b"template" => core::settings::Setting::Template(value.required(b"number")?.small()?),
                b"policy" => core::settings::Setting::Policy(value.required(b"number")?.small()?),
                b"rules" => core::settings::Setting::Rules,
                b"limits" => core::settings::Setting::Limits,
                _ => return Err(Problem { field: b"setting", why: Why::Range }),
            };
            core::reads::Read::Setting {
                setting,
                revision: value.required(b"revision")?.small()?,
                proposal: None,
                project: None,
            }
        }
        b"revision" => core::reads::Read::Revision { number: value.required(b"number")?.small()? },
        b"revisions" => core::reads::Read::Revisions {
            before: match value.field(b"before")? {
                Some(value) => Some(value.small()?),
                None => None,
            },
        },
        _ => return Err(Problem { field: b"kind", why: Why::Range }),
    })
}
