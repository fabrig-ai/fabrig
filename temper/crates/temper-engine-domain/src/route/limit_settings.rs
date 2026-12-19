//! Notify the service of settings decisions after durability.
use alloc::boxed::Box;
use jig_domain_contract::settings::Facts;
use jig_domain_core::{self as core, settings as s};
use skein_lib::Env;
use temper_engine_domain_forge::settings;

use crate::{Decision, Delivery, Domain, Limits};

pub(super) fn saved(domain: &mut Domain, record: &core::Record) {
    let core::Record::Core(core::CoreRecord::Settings(s::Record::Revision { history: false, revision })) = record
    else {
        return;
    };
    if !domain.ready() || revision.head.number != domain.settings_revision() {
        return;
    }
    let mut named = false;
    for item in &revision.items {
        named |= item.setting == s::Setting::Limits;
    }
    for item in &revision.applications {
        named |= item.kind == 22;
    }
    if named {
        domain.limit_revision = Some(revision.head.number);
    }
}

pub(super) fn committed(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, facts: &Facts) {
    if domain.limit_revision.take() != Some(facts.against) {
        return;
    }
    let temper = if let Some(settings::SizedValue { value: settings::Value::Limits(values), .. }) =
        domain.forge.setting(22, 0, 1)
    {
        values.clone()
    } else {
        Box::new([])
    };
    super::emit(
        decision,
        &env.limits,
        Delivery::LimitSettingsCommitted { revision: facts.against, jig: facts.current.limits.clone(), temper },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Request, tests::resume_fixture};
    use jig_domain_core::settings::application;
    use skein_lib::{List, Queue, Wall};

    fn overrides(name: &[u8], value: u64) -> Box<[s::Override]> {
        Box::new([s::Override { name: name.into(), value, reason: b"room for work".as_slice().into() }])
    }

    /// The revision `number` as it is saved, naming these jig settings and these application kinds.
    fn revision(number: u32, items: &[s::Setting], applications: &[u32]) -> core::Record {
        let head = s::Head {
            number,
            against: number.saturating_sub(1),
            at: Wall::EPOCH,
            by: s::Decider::FirstStart,
            proposal: None,
            moved: false,
        };
        let mut named = List::with_capacity(2);
        for &setting in items {
            let item = s::RevisionItem { setting, edit: s::Edit::Reset, replaced: s::Replaced::Default };
            named.push(item).expect("room for the items");
        }
        let mut recorded = List::with_capacity(2);
        for &kind in applications {
            let item = application::RevisionRecorded {
                kind,
                scope: 0,
                number: 1,
                edit: application::SizedEdit::Reset,
                replaced: application::Replaced::Default,
            };
            recorded.push(item).expect("room for the applications");
        }
        core::Record::Core(core::CoreRecord::Settings(s::Record::Revision {
            history: false,
            revision: s::Revision { head, items: named.into_boxed(), applications: recorded.into_boxed() },
        }))
    }

    fn word(revision: u32, jig: &[s::Override], temper: &[s::Override]) -> Delivery {
        Delivery::LimitSettingsCommitted { revision, jig: jig.into(), temper: temper.into() }
    }

    /// The word the service is sent once the snapshot `jig` is committed at `against`.
    fn sent(domain: &mut Domain, env: &Env<Limits>, against: u32, jig: &[s::Override]) -> Option<Delivery> {
        let mut facts = Facts::rules_only(against, resume_fixture::config(7).core.defaults.rules);
        facts.current.limits = jig.into();
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        committed(domain, env, &mut decision, &facts);
        let mut out = Queue::uncapped();
        crate::domain::close(domain, env, decision, &mut out);
        crate::domain::release(domain, env, &mut out);
        let mut sent = None;
        while let Some(request) = out.pop() {
            if let Request::LimitSettingsCommitted { revision, jig, temper } = request {
                assert!(sent.is_none(), "one word");
                sent = Some(Delivery::LimitSettingsCommitted { revision, jig, temper });
            }
        }
        sent
    }

    #[test]
    fn only_a_durable_revision_naming_limits_sends_its_snapshot_of_both_kinds_once() {
        let jig = overrides(b"tasks.tasks", 1024);
        let temper = overrides(b"forge.entries", 16);
        let (jig_item, temper_item) = ([s::Setting::Limits], [22]);
        let none: [s::Override; 0] = [];
        // The revision saved and its number, whether it is durable, the head the root holds, the limits temper
        // keeps and jig holds, and the word sent.
        for (what, record, number, durable, head, kept, held, expected) in [
            (
                "a jig limits item",
                revision(2, &jig_item, &[]),
                2,
                true,
                2,
                &none[..],
                &jig[..],
                Some(word(2, &jig, &none)),
            ),
            (
                "temper's limits item",
                revision(2, &[], &temper_item),
                2,
                true,
                2,
                &temper[..],
                &none[..],
                Some(word(2, &none, &temper)),
            ),
            (
                "both kinds in one revision",
                revision(3, &jig_item, &temper_item),
                3,
                true,
                3,
                &temper[..],
                &jig[..],
                Some(word(3, &jig, &temper)),
            ),
            (
                "both kinds reset",
                revision(3, &jig_item, &temper_item),
                3,
                true,
                3,
                &none[..],
                &none[..],
                Some(word(3, &none, &none)),
            ),
            ("an unrelated item", revision(2, &[s::Setting::Rules], &[1]), 2, true, 2, &none[..], &jig[..], None),
            ("a revision not yet durable", revision(2, &jig_item, &[]), 2, false, 2, &none[..], &jig[..], None),
            ("a revision past the head", revision(2, &jig_item, &[]), 2, true, 3, &none[..], &jig[..], None),
        ] {
            let (mut domain, env) = resume_fixture::root();
            domain.opened = true;
            domain.settings_head = head;
            if !kept.is_empty() {
                let value = settings::SizedValue { value: settings::Value::Limits(kept.into()), size: 1 };
                domain.forge.give_settings_defaults(Box::new([settings::Stock {
                    kind: 22,
                    scope: 0,
                    number: 1,
                    value,
                }]));
            }
            if durable {
                saved(&mut domain, &record);
            }
            assert_eq!(sent(&mut domain, &env, number, held), expected, "{what}");
            assert_eq!(sent(&mut domain, &env, number, held), None, "{what}: the word is sent once");
        }
    }
}
