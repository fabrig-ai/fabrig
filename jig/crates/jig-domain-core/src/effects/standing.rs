//! A charter's live standing task, told as it changes (jig/docs/design/domain/engine/peers.md, 5.2).

use crate::{Core, Output, engine::Request};
use jig_domain_contract::{Ask, Connector, effects};
use jig_domain_tasks as tasks;
use skein_lib::{Map, Queue};

#[derive(Debug, Hash)]
pub(crate) struct Standing {
    // Ordered by pair, then by task number. Rebuilt from live rows on restart.
    candidates: Map<(u32, u32, u64), ()>,
    // The pair's winner before its first change in this decision.
    before: Map<(u32, u32), Option<u64>>,
}

impl Standing {
    pub(crate) fn new() -> Self {
        Self { candidates: Map::uncapped(), before: Map::uncapped() }
    }

    pub(crate) fn owed(&self) -> bool {
        !self.before.is_empty()
    }

    fn first(&self, project: u32, charter: u32) -> Option<u64> {
        let (&(_, _, task), ()) = self.candidates.range((project, charter, 0)..=(project, charter, u64::MAX)).next()?;
        Some(task)
    }
}

pub(crate) fn saved(core: &mut Core, row: &tasks::TaskRecord, restoring: bool) {
    if core.connector_recipients.effects.is_empty() || row.flags.ended_by != tasks::EndedBy::Standing {
        return;
    }
    let tasks::Executor::Agent { charter } = row.executor else { return };
    let project = row.project;
    let key = (project, charter, row.number);
    let live = match row.phase {
        tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Active(_), .. } => true,
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) | tasks::Phase::Held { was: tasks::Was::Closing(_), .. } => {
            false
        }
    };
    let standing = &mut core.standing;
    if standing.candidates.contains_key(&key) == live {
        return;
    }
    let before = standing.first(project, charter);
    if live {
        standing.candidates.insert(key, ()).expect("one candidate per live standing task");
    } else {
        let _previous = standing.candidates.remove(&key);
    }
    if !restoring && before != standing.first(project, charter) && !standing.before.contains_key(&(project, charter)) {
        standing.before.insert((project, charter), before).expect("one previous winner per changed pair");
    }
}

pub(crate) fn changed(core: &mut Core, out: &mut Queue<Output>) {
    let before = core::mem::replace(&mut core.standing.before, Map::uncapped());
    for (&(project, charter), &previous) in &before {
        let task = core.standing.first(project, charter);
        if task != previous {
            for &connector in core.connector_recipients.effects.as_ref() {
                tell(out, Connector(connector), project, charter, task);
            }
        }
    }
}

pub(crate) fn restore(core: &Core, connector: Connector, out: &mut Queue<Output>) {
    if !core.connector_recipients.effects.contains(&connector.0) {
        return;
    }
    let mut previous = None;
    for (&(project, charter, task), ()) in &core.standing.candidates {
        let pair = Some((project, charter));
        if previous != pair {
            tell(out, connector, project, charter, Some(task));
            previous = pair;
        }
    }
}

fn tell(out: &mut Queue<Output>, connector: Connector, project: u32, charter: u32, task: Option<u64>) {
    out.push(Output::Port(Request::Ask(
        connector,
        Ask::Effects(effects::Ask::StandingTask { project, charter, task }),
    )));
}
