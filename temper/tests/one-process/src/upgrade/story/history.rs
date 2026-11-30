//! Byte-for-byte history, with registry, job and startup differences named.
use super::{Maps, Wall};
use jig_domain_authority::Executor;
use jig_domain_core::{Key, WaitKind};
use jig_domain_tasks as tasks;
use jig_protocol_store::{codec, keys, tasks_v13 as wire};
use skein_lib::Reader;
use wire::Record as _;
/// Every key is compared; exceptions are enumerated and checked, never removed silently.
pub(super) fn history(before: &Maps, after: &Maps, upgrade_started: Wall, delegation: &RestartDelegation) {
    assert_eq!(after.active, before.active + 1, "one whole copied generation");
    assert_eq!(before.secrets, after.secrets, "every secret record preserved");
    let registry = crate::upgrade::registry_upgrade(before, after);
    let mut registry_seen = std::collections::BTreeSet::new();
    let keys: std::collections::BTreeSet<_> = before.store.keys().chain(after.store.keys()).collect();
    let mut allowed = Vec::new();
    for key in keys {
        let old = before.store.get(key);
        let new = after.store.get(key);
        let named = jig_protocol_store::keys::decode(key);
        if old == new {
            continue;
        }
        if registry.contains(key) {
            registry_seen.insert(key.clone());
            continue;
        }
        if let Some(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)) = named {
            let mut expected = before.deployment().unwrap_or_else(|problem| panic!("old header: {problem}"));
            let found = after.deployment().unwrap_or_else(|problem| panic!("new header: {problem}"));
            assert!(found.commits > expected.commits, "upgrade commits carry on");
            expected.commits = found.commits;
            allowed.push("registry, job, restore and wires commit position");
            if expected.wait_floors.is_none() {
                // Only jig's own kinds acquire floors at startup (waits.md, 7).
                for kind in [
                    WaitKind::Party,
                    WaitKind::Question,
                    WaitKind::Dependency,
                    WaitKind::Resource,
                    WaitKind::Account,
                    WaitKind::Host,
                    WaitKind::Delegate,
                    WaitKind::News,
                ] {
                    let at = found.wait_floor(kind).unwrap_or_else(|| panic!("missing startup floor for {kind:?}"));
                    assert!(at >= upgrade_started, "{kind:?} floor {at:?} precedes upgrade start {upgrade_started:?}");
                    assert!(expected.set_wait_floor(kind, at));
                }
                allowed.push("wait floors set at the upgrade's first start");
            }
            assert_eq!(found, expected, "all other header fields, including any previously kept floors, preserved");
        } else {
            let own = jig_protocol_store::keys::decode_own(key);
            if own == Some(jig_protocol_store::keys::Own::Wires) {
                use jig_protocol_store::component_v3::{CEILINGS, Record as _, Wires};
                let mut expected =
                    Wires::decode(&CEILINGS, &mut skein_lib::Reader::new(old.expect("wires kept"))).expect("old wires");
                let found = Wires::decode(&CEILINGS, &mut skein_lib::Reader::new(new.expect("wires kept")))
                    .expect("current wires");
                let mut seen = false;
                for wire in expected.wires.iter_mut() {
                    if wire.name.as_ref() == b"jig-worker-wire" {
                        let current = u32::from(jig_protocol_worker_wire::VERSION);
                        if wire.version != current {
                            assert_eq!(wire.version, 21, "the kept image's worker wire");
                            wire.version = current;
                        }
                        seen = true;
                    } else if wire.name.as_ref() == b"smith-transcript" && wire.version != 8 {
                        assert_eq!(wire.version, 7, "the kept image's transcript");
                        wire.version = 8;
                    }
                }
                assert!(seen, "the worker wire is kept");
                assert_eq!(found, expected, "only the worker wire and transcript move at startup");
                allowed.push("startup's current worker wire and transcript");
            } else if matches!(own, Some(jig_protocol_store::keys::Own::Opening(_))) {
                assert!(old.is_some() && new.is_none(), "the start's wires clear the previous worker opening");
                allowed.push("wires cleared the previous worker opening");
            } else if let Some(Key::Tasks(tasks::Key::LiveCold(task))) = named
                && delegation.brought_row(before, task, old.map(Vec::as_slice), new.map(Vec::as_slice))
            {
                allowed.push("startup appended release-brought executors to a live task's cold authority");
            } else {
                panic!(
                    "unlisted history difference key {key:02x?}: {named:?}, {own:?}\nold {old:02x?}\nnew {new:02x?}"
                );
            }
        }
    }
    assert_eq!(registry_seen, registry, "only the named current layouts, their texts and jobs' done rows change");
    eprintln!("upgrade history allowed: {allowed:?}");
}

/// The startup allowance for live delegation (jig/docs/design/domain/engine/settings-store.md, 1).
pub(super) struct RestartDelegation {
    brought: Box<[wire::AuthorityExecutor]>,
    limits: wire::Limits,
}

impl RestartDelegation {
    pub(super) fn from_engine(engine: &jig_protocol_config::Engine) -> Self {
        let brought = engine
            .brought
            .iter()
            .map(|executor| match *executor {
                Executor::Charter(charter) => wire::AuthorityExecutor::Charter(wire::Charter { charter }),
                Executor::Procedure(code) => wire::AuthorityExecutor::Procedure(wire::Code { code }),
                Executor::Role(role) => wire::AuthorityExecutor::Role(wire::Role { role }),
                Executor::Job(kind) => wire::AuthorityExecutor::Job(wire::AuthorityJob { kind }),
            })
            .collect();
        let limits = codec::tasks::limits(&engine.limits.core.tasks).expect("task row limits");
        Self { brought, limits }
    }

    fn brought_row(&self, before: &Maps, task: u64, old: Option<&[u8]>, new: Option<&[u8]>) -> bool {
        let (Some(old), Some(new)) = (old, new) else { return false };
        if !self.brought_cold_row(old, new) {
            return false;
        }
        // Authority lives entirely in the cold part. The hot part must still
        // compare byte for byte, and its project and phase qualify this task.
        let hot = keys::encode(&Key::Tasks(tasks::Key::Live(task)), 64).expect("live task key");
        let Some(bytes) = before.store.get(hot.as_ref()) else { return false };
        let Ok(wire::Row { value: wire::Value::LiveHot(hot), .. }) =
            wire::Row::decode(&self.limits, &mut Reader::new(bytes))
        else {
            return false;
        };
        hot.run.number == task
            && hot.run.project != jig_domain_people::DEPLOYMENT
            && !matches!(hot.outcome.phase, wire::Phase::Ended(_))
    }

    fn brought_cold_row(&self, before: &[u8], after: &[u8]) -> bool {
        // Both builds in this story keep the current tasks layout. Compare
        // wire rows to retain even the stored model-name table.
        let (Ok(mut old), Ok(new)) = (
            wire::Row::decode(&self.limits, &mut Reader::new(before)),
            wire::Row::decode(&self.limits, &mut Reader::new(after)),
        ) else {
            return false;
        };
        let (wire::Value::LiveCold(left), wire::Value::LiveCold(right)) = (&mut old.value, &new.value) else {
            return false;
        };
        let held = &mut left.authority.delegation.kinds;
        let found = &right.authority.delegation.kinds;
        let Some(added) = found.as_slice().strip_prefix(held.as_slice()) else { return false };
        if held.is_empty() || added.is_empty() || found.len() > self.limits.delegation_kinds {
            return false;
        }
        // Project and creator ceilings can exclude entries; those gained are
        // distinct and follow the release's order, even when some are skipped.
        let mut brought = self.brought.iter();
        if !added.iter().enumerate().all(|(at, kind)| {
            !held.as_slice().contains(kind) && !added[..at].contains(kind) && brought.any(|allowed| allowed == kind)
        }) {
            return false;
        }
        held.clone_from(found);
        old.encode(&self.limits).is_ok_and(|expected| expected.as_ref() == after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::List;

    #[test]
    fn only_brought_kinds_can_differ_in_a_live_tasks_cold_row() {
        let charter = |charter| wire::AuthorityExecutor::Charter(wire::Charter { charter });
        let job = |kind| wire::AuthorityExecutor::Job(wire::AuthorityJob { kind });
        let delegation = RestartDelegation {
            brought: Box::new([charter(17), job(5), job(6)]),
            limits: wire::Limits { delegation_kinds: 4, ..wire::CEILINGS },
        };
        let row = |kinds: &[wire::AuthorityExecutor], depth| {
            wire::Row {
                value: wire::Value::LiveCold(wire::LiveCold {
                    spec: wire::Spec {
                        words: b"held task".as_slice().into(),
                        parameters: Box::new([]),
                        inputs: List::with_capacity(0),
                        asks: false,
                        job: None,
                    },
                    contract: wire::Contract::Report(wire::Report { words: 128 }),
                    authority: wire::Authority {
                        tools: wire::Tools { bits: 0 },
                        models: wire::Models { bits: 0, all: false },
                        grants: Box::new([]),
                        delegation: wire::Delegation { kinds: List::from_boxed(kinds.into()), tasks: 4, depth },
                        budget: wire::Budget { spend: 10, deadline: None },
                        notes: wire::Scopes { bits: 0 },
                        note_resources: Box::new([]),
                    },
                    instructions: None,
                }),
                models: List::with_capacity(0),
            }
            .encode(&wire::CEILINGS)
            .expect("encoded cold task row")
        };
        let before = row(&[charter(1), charter(2)], 1);
        assert!(delegation.brought_cold_row(&before, &row(&[charter(1), charter(2), job(5), job(6)], 1)));
        for (case, after) in [
            ("unbrought executor", row(&[charter(1), charter(2), job(7)], 1)),
            ("reordered prefix", row(&[charter(2), charter(1), job(5)], 1)),
            ("removed executor", row(&[charter(1), job(5)], 1)),
            ("reordered gains", row(&[charter(1), charter(2), job(6), job(5)], 1)),
            ("duplicate gain", row(&[charter(1), charter(2), job(5), job(5)], 1)),
            ("over bound", row(&[charter(1), charter(2), charter(17), job(5), job(6)], 1)),
            ("changed depth", row(&[charter(1), charter(2), job(5)], 2)),
        ] {
            assert!(!delegation.brought_cold_row(&before, &after), "{case}");
        }
        assert!(!delegation.brought_cold_row(&row(&[], 1), &row(&[job(5)], 1)), "empty delegation stays empty");
    }
}
