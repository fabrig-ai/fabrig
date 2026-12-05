//! Assemble the core's run charter with jig's contract policy
//! (jig/docs/design/domain/hosts/charters.md; domain/engine/executors.md, 1).

use crate::{
    Budget, ChangeRule, Charter, Contract, FieldRule, Items, Llm, Mode, Model, Prices, Reserve, Section, Speed,
    TextRule, Tool, VerdictRule, WorkspaceTools,
};
use alloc::boxed::Box;
use jig_domain_core_vocabulary as core;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Decimal, List};

/// Maximum contract text and field bytes other than a change's `body`
/// (jig/docs/design/domain/hosts/charters.md).
pub const CONTRACT_TEXT_MAX: u32 = 1024;
/// Delivery requires passing checks (jig/docs/design/domain/hosts/charters.md).
pub const CONTRACT_CHECKS_MUST_PASS: bool = true;
/// Every run can wait (jig/docs/design/domain/hosts/charters.md, 4).
pub const WAIT_GRANTED: bool = true;
pub(super) const NO_CHANGE: &[u8] = b"no_change";

/// Build the charter translated by [`crate::charter`]. Sources are the
/// core's retained main and alternative bindings in `run.sources`.
/// `brief` holds the root-rendered sections in order; `resumed` says a
/// validated transcript accompanies the start. Provider identity belongs to
/// the start envelope and is derived by [`crate::run_identity`].
/// Returns none for a person's approval or missing model source bindings.
#[must_use]
pub fn assignment(run: core::RunCharter, brief: Box<[Section]>, tools: Box<[Tool]>, resumed: bool) -> Option<Charter> {
    let policy = run.policy;
    let mut models = List::with_capacity(u32::try_from(policy.alternatives.len()).ok()?);
    for (index, candidate) in policy.alternatives.into_iter().enumerate() {
        if run.carried_models.carries(index) {
            models.push(model(candidate, *run.sources.get(index.checked_add(1)?)?)).ok()?;
        }
    }
    let words = match &run.contract {
        tasks::Contract::Report { words } | tasks::Contract::Change { words, .. } => *words,
        tasks::Contract::Approval { .. } | tasks::Contract::Job { .. } | tasks::Contract::Verdict { .. } => 0,
    };
    Some(Charter {
        mode: match run.ended_by {
            tasks::EndedBy::Result | tasks::EndedBy::Closer(_) => Mode::Finite,
            tasks::EndedBy::Requester | tasks::EndedBy::Standing => Mode::Open,
        },
        conversation: run.ended_by == tasks::EndedBy::Result && run.conversation,
        instructions: policy.instructions,
        brief,
        tools,
        wait: WAIT_GRANTED,
        agents: policy.agents,
        workspace: WorkspaceTools { inspect: policy.inspect, modify: policy.modify, shell: policy.shell },
        delivers: false,
        conventions: None,
        words,
        contract: contract(run.contract)?,
        budget: Budget {
            // Smith resolves zero bounds against the receiving agent’s ceilings.
            turns: policy.turns,
            spend: run.budget,
            time: policy.time,
            reserve: Reserve { turns: policy.reserve_turns, time: policy.reserve_time },
        },
        model: model(policy.model, *run.sources.first()?),
        models: models.into_boxed(),
        waiting: policy.waiting,
        resumes: policy.resume && resumed,
    })
}

pub(super) fn model(value: core::Model, grant: Option<u32>) -> Llm {
    let prices = Prices {
        input: value.input_price,
        cached: value.cached_price,
        cache_write: value.cache_write_price,
        output: value.output_price,
        unit: value.price_unit,
    };
    let speed = serving_speed(&value, prices);
    Llm {
        model: Model {
            prices,
            dialect: value.dialect,
            endpoint: value.endpoint,
            name: value.name,
            window: value.window,
            output: value.output,
            effort: value.effort,
        },
        grant,
        speed,
    }
}

fn serving_speed(model: &core::Model, prices: Prices) -> Option<Speed> {
    if let Some(speed) = model.run_speed() {
        return Some(Speed {
            name: speed.name.clone(),
            also: speed.also.clone(),
            prices: Prices {
                input: speed.input_price,
                cached: speed.cached_price,
                cache_write: speed.cache_write_price,
                output: speed.output_price,
                unit: prices.unit,
            },
        });
    }
    let name = model.standard_speed_override()?;
    Some(Speed { name: name.into(), also: Box::new([]), prices })
}

fn contract(value: tasks::Contract) -> Option<Contract> {
    Some(match value {
        tasks::Contract::Approval { .. } | tasks::Contract::Job { .. } => return None,
        tasks::Contract::Report { words } => Contract {
            report: Some(TextRule { max: words.min(CONTRACT_TEXT_MAX), fields: Box::new([]) }),
            failure: Some(TextRule { max: words.min(CONTRACT_TEXT_MAX), fields: Box::new([]) }),
            verdicts: Box::new([]),
            change: None,
        },
        tasks::Contract::Verdict { choices } => {
            let verdicts = verdict_rules(choices, None)?;
            Contract {
                report: None,
                failure: Some(TextRule { max: CONTRACT_TEXT_MAX, fields: Box::new([]) }),
                verdicts,
                change: None,
            }
        }
        tasks::Contract::Change { words, choices, .. } => Contract {
            report: None,
            failure: Some(TextRule { max: words.min(CONTRACT_TEXT_MAX), fields: Box::new([]) }),
            verdicts: verdict_rules(
                choices,
                Some(VerdictRule {
                    name: NO_CHANGE.into(),
                    text_max: words.min(CONTRACT_TEXT_MAX),
                    fields: Box::new([]),
                    items: Items { min: 0, max: 0, kinds: Box::new([]) },
                }),
            )?,
            change: Some(ChangeRule {
                checks_must_pass: CONTRACT_CHECKS_MUST_PASS,
                fields: Box::new([
                    FieldRule { name: Box::from(&b"title"[..]), max: words.min(CONTRACT_TEXT_MAX) },
                    FieldRule { name: Box::from(&b"body"[..]), max: words },
                ]),
            }),
        },
    })
}

fn verdict_rules(choices: Box<[tasks::Verdict]>, first: Option<VerdictRule>) -> Option<Box<[VerdictRule]>> {
    let count = u32::try_from(choices.len()).ok()?.checked_add(u32::from(first.is_some()))?;
    let mut verdicts = List::with_capacity(count);
    if let Some(rule) = first {
        verdicts.push(rule).expect("room for first verdict");
    }
    for choice in choices {
        let mut fields = List::with_capacity(u32::try_from(choice.fields.len()).ok()?);
        for field in choice.fields {
            fields.push(FieldRule { name: field.name, max: field.max.min(CONTRACT_TEXT_MAX) }).ok()?;
        }
        verdicts
            .push(VerdictRule {
                name: Box::from(Decimal::of(u64::from(choice.code)).as_bytes()),
                text_max: choice.words.min(CONTRACT_TEXT_MAX),
                fields: fields.into_boxed(),
                items: Items { min: 0, max: 0, kinds: Box::new([]) },
            })
            .expect("one verdict rule per choice");
    }
    Some(verdicts.into_boxed())
}
