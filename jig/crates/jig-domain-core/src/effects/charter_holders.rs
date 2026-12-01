//! A charter's live holder by label, told as it changes (jig/docs/design/domain/engine/peers.md, 5.2).

use crate::{Core, Output, engine::Request};
use jig_domain_contract::{Ask, Connector, effects};
use jig_domain_tasks as tasks;
use skein_lib::{Map, Queue};

type Key = (u32, u32, u32); // Project, charter, and the task's opaque label.

#[derive(Debug, Hash)]
pub(crate) struct Holders {
    // Ordered by triple, then by task number. Rebuilt from live rows on restart.
    candidates: Map<(Key, u64), ()>,
    // The triple's holder before its first change in this decision.
    before: Map<Key, Option<u64>>,
}

impl Holders {
    pub(crate) fn new() -> Self {
        Self { candidates: Map::uncapped(), before: Map::uncapped() }
    }

    pub(crate) fn owed(&self) -> bool {
        !self.before.is_empty()
    }

    fn first(&self, key: Key) -> Option<u64> {
        let (&(_, task), ()) = self.candidates.range((key, 0)..=(key, u64::MAX)).next()?;
        Some(task)
    }
}

pub(crate) fn saved(core: &mut Core, row: &tasks::TaskRecord, restoring: bool) {
    if core.config.effect_recipients().is_empty() {
        return;
    }
    let tasks::Executor::Agent { charter } = row.executor() else { return };
    let key = (row.project, charter, row.label);
    let candidate = (key, row.number);
    let live = match row.phase {
        tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Active(_), .. } => true,
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) | tasks::Phase::Held { was: tasks::Was::Closing(_), .. } => {
            false
        }
    };
    let holders = core.effects.charter_holders_mut();
    if holders.candidates.contains_key(&candidate) == live {
        return;
    }
    let before = holders.first(key);
    if live {
        holders.candidates.insert(candidate, ()).expect("one candidate per live agent task");
    } else {
        let _previous = holders.candidates.remove(&candidate);
    }
    if !restoring && before != holders.first(key) && !holders.before.contains_key(&key) {
        holders.before.insert(key, before).expect("one previous holder per changed triple");
    }
}

pub(crate) fn changed(core: &mut Core, out: &mut Queue<Output>) {
    let before = core::mem::replace(&mut core.effects.charter_holders_mut().before, Map::uncapped());
    for (&key, &previous) in &before {
        let task = core.effects.charter_holders().first(key);
        if task != previous {
            for &connector in core.config.effect_recipients() {
                tell(out, Connector(connector), key, task);
            }
        }
    }
}

pub(crate) fn restore(core: &Core, connector: Connector, out: &mut Queue<Output>) {
    if !core.config.effect_recipients().contains(&connector.0) {
        return;
    }
    let mut previous = None;
    for (&(key, task), ()) in &core.effects.charter_holders().candidates {
        if previous != Some(key) {
            tell(out, connector, key, Some(task));
            previous = Some(key);
        }
    }
}

fn tell(out: &mut Queue<Output>, connector: Connector, (project, charter, label): Key, task: Option<u64>) {
    out.push(Output::Port(Request::Ask(
        connector,
        Ask::Effects(effects::Ask::CharterHolder { project, charter, label, task }),
    )));
}
