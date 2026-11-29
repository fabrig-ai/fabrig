//! Load room is reported by the connector only after its busy terminals.
use super::*;
use crate::tests::resume_fixture;
use jig_domain_contract::{Up, parts::Up as PartsUp};
use jig_domain_people as people;

fn root() -> (Domain, Env<Limits>) {
    let records = [
        Record::Core(core::Record::People(people::Stored::Person {
            number: 1,
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: 7_u64.to_be_bytes().into() },
                login: Box::new([]),
                name: Box::new([]),
            },
        })),
        Record::Core(core::Record::People(people::Stored::Roles {
            project: 1,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Maintainer }]),
        })),
    ];
    resume_fixture::root_with_records(resume_fixture::config(7), &resume_fixture::limits(), &records)
}

#[test]
fn freed_coalesces_busy_parts_until_the_refusing_pool_has_room() {
    for fill_archive in [false, true] {
        let (mut domain, env) = root();
        let task = crate::tests::make_task(
            &mut domain,
            &env,
            None,
            tasks::Executor::Agent { charter: 1 },
            tasks::Party::Deployment { project: 1 },
        );
        let core = domain.engine.core();
        let row =
            d::task_line(core, &crate::limits::environment_core(&env).limits, 1, core.tasks.task(task).unwrap(), None)
                .unwrap();
        assert!(domain.work.is_empty());
        let mut loads_out = Queue::with_capacity(1);
        let mut held_archive = None;
        let mut held_load = None;
        for _ in 0..env.limits.loads.loads {
            if fill_archive {
                held_archive = Some(domain.archive_reads.insert(None).unwrap());
            } else {
                held_load = Some(
                    loads::begin(
                        &mut domain.loads,
                        Token::new(99),
                        Range::Core(CoreRange::TaskResult { task }),
                        None,
                        1,
                        &mut loads_out,
                    )
                    .unwrap(),
                );
                let _load = loads_out.pop().unwrap();
            }
        }

        let connector = domain.config.forge_connector;
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        for name in [500, 501] {
            ask(
                &mut domain,
                &env,
                &mut decision,
                connector,
                core::PartsAsk {
                    token: Token::new(name),
                    party: 1,
                    kinds: List::from_boxed(Box::new([d::PartAsk {
                        owner: wire::FORGE,
                        kind: wire::CHAT_PART,
                        version: wire::CLIENT_VERSION,
                    }])),
                    rows: List::from_boxed(Box::new([row.clone()])),
                },
            );
            let Some(Work::Connector(from, Up::Parts(PartsUp::Lines { token, parts }))) = domain.work.pop() else {
                panic!("parts terminal")
            };
            assert_eq!((from.0, token), (connector, Token::new(name)));
            assert_eq!(parts.as_slice(), [MadePart::Failed(PartFailure::Busy)]);
        }
        crate::tests::accept_step(&mut domain, &env, decision);
        domain.reclaim();
        assert!(domain.work.is_empty(), "a busy pool owes no notification yet");
        if let Some(id) = held_archive {
            domain.archive_reads.retire(id);
        }
        if let Some(owner) = held_load {
            loads::unloaded(&mut domain.loads, owner, &mut loads_out);
        }
        reclaimed(&mut domain);
        assert!(domain.work.is_empty(), "a retired slot is not room before reclaim");
        domain.reclaim();
        let Some(Work::Connector(from, Up::Parts(PartsUp::Freed))) = domain.work.pop() else {
            panic!("one Freed after reclaiming the refusing pool");
        };
        assert_eq!(from.0, connector);
        domain.reclaim();
        assert!(domain.work.is_empty(), "all refusals since the last Freed were reported together");
    }
}
