//! Settings parts held for one asking run (temper/docs/design/domain/agent/ask-temper.md, 2).
use crate::{CallAnswer, CallKey, Domain, KindValue, PartsAnswer, Tool, Work};
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Act, Actor, Tools},
    requests::ApplicationScope,
    settings::Roster,
};
use jig_domain_core::{self as core, settings as s};
use skein_lib::{List, ReplyTo};

/// One run's parts, typed as the decoder gave them (domain/agent/ask-temper.md, 2).
#[derive(Hash, Debug)]
pub(crate) struct Held {
    attempt: u64,
    against: u32,
    items: List<s::Item>,
    kinds: List<KindValue>,
}

pub(crate) use temper_engine_domain_reporting::calls::SettingsCaller as Caller;

/// A restored asking run may have lost parts. Guard its original attempt only.
pub(super) fn restored(domain: &mut Domain, task: u64, attempt: u64, tools: Tools) {
    if crate::asking(tools) {
        domain.settings_restarted.insert((task, attempt)).expect("one restart guard per live task");
    }
}

pub(super) fn dropped(domain: &mut Domain, task: u64, attempt: u64) {
    if let Some(held) = domain.settings_parts.get(&task)
        && held.attempt == attempt
    {
        drop(domain.settings_parts.remove(&task));
    }
    domain.settings_restarted.remove(&(task, attempt));
}

fn answer(domain: &mut Domain, to: ReplyTo, parts: PartsAnswer) {
    super::host_route::read(domain, to, CallAnswer::Parts(Box::new(parts)));
}

/// Hold a part, or give the whole set to the proposal's path.
pub(crate) fn call(domain: &mut Domain, to: ReplyTo, key: CallKey, tool: Tool, caller: &Caller) {
    let Tool::ProposeSettings { against, items, reason, kinds, more } = tool else { unreachable!("whole proposal") };
    let asking = crate::asking(caller.tools);
    if more && !asking {
        answer(domain, to, PartsAnswer::NotOffered);
        return;
    }
    if !asking {
        propose(domain, to, key, Tool::ProposeSettings { against, items, reason, kinds, more }, &caller.roster, false);
        return;
    }
    if domain.settings_restarted.remove(&(key.task, key.attempt)) && !more {
        answer(domain, to, PartsAnswer::Restarted);
        return;
    }
    let most = s::capacity(&crate::limits::core_limits(&domain.limits))
        .expect("settings capacity")
        .checked_mul(2)
        .expect("item union")
        .checked_add(1)
        .expect("one project policy");
    let count = u32::try_from(items.len()).expect("decoded items");
    let mut total = count;
    if let Some(held) = domain.settings_parts.get(&key.task) {
        for item in &items {
            for previous in &held.items {
                if item.setting == previous.setting {
                    answer(domain, to, PartsAnswer::Held { setting: item.setting });
                    return;
                }
            }
        }
        if !more || held.against == against {
            total = total.checked_add(held.items.len()).expect("bounded proposal union");
        }
    }
    if asking && total > most {
        answer(domain, to, PartsAnswer::PastBound { most, would: total });
        return;
    }
    let mut held = domain.settings_parts.remove(&key.task);
    let mut dropped = None;
    if let Some(previous) = &held
        && previous.against != against
    {
        if !more {
            let refusal =
                PartsAnswer::Revision { held: previous.items.len(), against: previous.against, named: against };
            answer(domain, to, refusal);
            return;
        }
        dropped = Some((previous.items.len(), previous.against));
        held = None;
    }
    let mut held = held.unwrap_or(Held {
        attempt: key.attempt,
        against,
        items: List::with_capacity(most),
        kinds: List::with_capacity(most),
    });
    for item in items {
        held.items.push(item).expect("checked proposal item bound");
    }
    for value in kinds {
        held.kinds.push(value).expect("at most one application value per item");
    }
    if more {
        let total = held.items.len();
        assert!(
            domain.settings_parts.insert(key.task, held).expect("one entry per live task").is_none(),
            "previous parts were consumed or dropped"
        );
        answer(domain, to, PartsAnswer::Holding { count, total, against, dropped });
        return;
    }
    let items = held.items.into_boxed();
    let kinds = held.kinds.into_boxed();
    propose(
        domain,
        to,
        key,
        Tool::ProposeSettings { against, items, reason, kinds, more: false },
        &caller.roster,
        true,
    );
}

fn propose(domain: &mut Domain, to: ReplyTo, key: CallKey, tool: Tool, roster: &Roster, asking: bool) {
    let Tool::ProposeSettings { against, items, reason, kinds, .. } = tool else { unreachable!("whole proposal") };
    if asking {
        // These are set items only, in the order of the held parts and this call.
        for value in kinds.as_ref() {
            if let Some(why) = temper_engine_domain_forge::settings::retired_refusal(value.kind) {
                answer(domain, to, PartsAnswer::Retired { why: why.words() });
                return;
            }
        }
        if let Some(why) = super::kinds::call_approval_refusal(domain, roster, &kinds) {
            answer(domain, to, PartsAnswer::Approvals { why });
            return;
        }
    }
    let (op, carrying) = core::settings::Proposed { against, items, reason }.into_act_parts();
    let act = Box::new(Act::one(Actor::Run { call: key, reply: to }, ApplicationScope::Project(roster.scope), op));
    domain.work.push(Work::JudgedAct {
        input: Box::new(core::Event::Hosting(core::engine::host::Hosting::Act {
            act,
            carrying: Some(carrying),
            models: Box::default(),
        })),
        kinds,
    });
}
