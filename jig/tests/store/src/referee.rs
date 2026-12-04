//! Whole-prefix, header, transcript and output promises (protocol/store/testing.md, 1).
use crate::{Restored, model::Model, root, world::OutputPages};
use jig_domain_core as core;

#[derive(Debug)]
pub struct Violation(pub &'static str);

pub struct Referee;

impl Referee {
    /// A checkpoint recovers exactly its selected prefix, not the later serving state.
    pub fn checkpoint(model: &Model, restored: &Restored, cut: u64) -> Result<(), Violation> {
        if restored.last != cut {
            return Err(Violation("checkpoint recovers exactly its C"));
        }
        let state = model.prefixes.get(&cut).ok_or(Violation("checkpoint has a selected model prefix"))?.clone();
        let selected = Model { acknowledged: cut, prefixes: std::collections::BTreeMap::from([(cut, state)]) };
        Self::check(&selected, restored)
    }

    /// Check recovered data against independently retained commit prefixes.
    ///
    /// # Errors
    /// Returns the first broken store promise.
    pub fn check(model: &Model, restored: &Restored) -> Result<(), Violation> {
        let submitted = *model.prefixes.keys().next_back().expect("initial prefix");
        if restored.last < model.acknowledged || restored.last > submitted {
            return Err(Violation("last acknowledged or a whole submitted prefix"));
        }
        let expected = model.prefixes.get(&restored.last).ok_or(Violation("recovery has a staged prefix"))?;
        let mut live_rows = 0_usize;
        for (key, row) in &expected.rows {
            if matches!(key, core::Key::Tasks(jig_domain_tasks::Key::LiveCold(_))) {
                continue;
            }
            live_rows += 1;
            if restored.rows.get(key) != Some(row) {
                return Err(Violation("restored live rows and fetched task histories equal one whole model prefix"));
            }
        }
        if restored.rows.len() != live_rows || restored.application != expected.application {
            return Err(Violation("restored live rows and fetched task histories equal one whole model prefix"));
        }
        for (task, turns) in &expected.turns {
            if restored.turns(*task) != turns {
                return Err(Violation("every committed turn is readable whole"));
            }
        }
        for (task, turns) in &restored.transcripts {
            if turns.as_slice() != expected.turns.get(task).map_or(&[][..], Vec::as_slice) {
                return Err(Violation("no readable turn past its commit"));
            }
        }
        if expected.output.keys().any(|task| !restored.output.contains_key(task)) {
            return Err(Violation("every staged output task was probed"));
        }
        for (task, found) in &restored.output {
            let output = expected.output.get(task);
            let gone = output.is_some_and(|output| output.gone);
            let places: Vec<_> = output
                .into_iter()
                .flat_map(|output| output.processes.iter().map(|(key, process)| process.place(*key)))
                .collect();
            if found.places != places || found.gone != (gone && !places.is_empty()) {
                return Err(Violation("output places equal one whole model prefix"));
            }
            for (key, [forward, backward]) in &found.pages {
                let process = output.and_then(|output| output.processes.get(key));
                let whole = if gone || output.is_none() {
                    *forward == OutputPages::Gone && *backward == OutputPages::Gone
                } else if let Some(process) = process {
                    let (OutputPages::Records(forward), OutputPages::Records(backward)) = (forward, backward) else {
                        return Err(Violation("committed output is readable"));
                    };
                    *forward == process.records && backward.iter().eq(process.records.iter().rev())
                } else {
                    *forward == OutputPages::Missing && *backward == OutputPages::Missing
                };
                if !whole {
                    return Err(Violation("output pages in both directions equal one whole model prefix"));
                }
            }
        }
        if restored.last > 0 {
            let key = core::Key::Core(core::CoreKey::Deployment);
            if restored.rows.get(&key) != Some(&root::header(restored.last)) {
                return Err(Violation("deployment header agrees exactly with store number"));
            }
        }
        Ok(())
    }
}
