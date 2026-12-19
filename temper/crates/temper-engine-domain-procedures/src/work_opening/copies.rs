//! Admit a copy-holding start before creating its task.
use super::{Limits, Refusal, forge, tasks};
use skein_lib::List;
use temper_engine_domain_ways::work::cap_words;

pub(super) fn admit(forge: &forge::Domain, limits: &Limits, project: u32, person: u64) -> Result<(), Refusal> {
    let cap = limits.forge.live_copies_per_person;
    let mut holders = List::uncapped();
    for task in &forge.copy_holders(project, limits.forge.name_bytes) {
        if owned_by(task, person) {
            holders.push(task.task).expect("one entry per live copy holder");
        }
    }
    if holders.len() < u32::from(cap) {
        Ok(())
    } else {
        Err(Refusal::Words(cap_words(
            project,
            cap,
            &holders,
            temper_client_protocol_wire::v1::CEILINGS.work_refused_words,
        )))
    }
}

fn owned_by(task: &tasks::RunContext, person: u64) -> bool {
    match task.requester {
        tasks::Party::Person(owner) => owner == person,
        tasks::Party::Task(_) => {
            let Some(root) = task.lineage.last() else { return false };
            root.requester == tasks::Party::Person(person)
        }
        tasks::Party::Deployment { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jig_domain_contract::resources::Name;
    use skein_lib::{Queue, Time, Wall};
    use temper_engine_step_kit::{goal_hold, project_charters::owned_repository, start::limits};

    const PROJECT: u32 = 5;
    const PERSON: u64 = 1;
    const OTHER: u64 = 2;
    const FORGE_CONNECTOR: u16 = 1;

    fn env() -> skein_lib::Env<Limits> {
        skein_lib::Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() }
    }

    /// A forge whose project 5 has the copy-bearing repository `org/repo`.
    fn adopted() -> forge::Domain {
        let env = env();
        let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
        let row = forge::Configured {
            admin_connect: false,
            bot: Box::new([]),
            owned: None,
            git: Box::new([]),
            web: None,
            read_only: false,
            number: 1,
            kind: forge::Kind::Forgejo,
            mode: forge::Mode::Owned,
            asked: true,
        };
        let configured: Box<[forge::Configured]> = Box::new([row]);
        let mut domain =
            forge::Domain::new(&env.limits.forge, 7, config, &[], &configured, false).expect("bounded forge fixture");
        domain.restore_begin(env.wall);
        let record = forge::Event::Restore { record: forge::Stored::Repository(owned_repository(1)) };
        forge::step(&mut domain, &env.with(env.limits.forge), record, &mut Queue::uncapped());
        let restored = forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic };
        forge::step(&mut domain, &env.with(env.limits.forge), restored, &mut Queue::uncapped());
        domain
    }

    fn branch(leaf: &str) -> Name {
        let repository = owned_repository(1).provider;
        Name {
            connector: FORGE_CONNECTOR,
            path: Box::new([
                repository.forge.to_be_bytes().into(),
                repository.repository.to_be_bytes().into(),
                leaf.as_bytes().into(),
            ]),
        }
    }

    /// Whose a live holder is: a person's own task, or a task one of their tasks made.
    #[derive(Clone, Copy)]
    enum Owner {
        Own(u64),
        Delegate { requester: u64, root_requester: u64 },
    }

    #[derive(Clone, Copy)]
    enum Hold {
        /// Its copy refs are declared but not taken yet: the admitted recipe counts before its refs exist.
        Claimed,
        Taken,
    }

    /// One case: what it shows, the cap, the live holders, and the answer.
    type Row<'a> = (&'a str, u16, &'a [Holder], Result<(), Box<[u8]>>);

    /// One live task: its number, owner, project, branch and hold.
    type Holder = (u64, Owner, u32, &'static str, Hold);

    fn context(task: u64, owner: Owner, project: u32) -> Box<tasks::RunContext> {
        let mut context = Box::new(goal_hold::holder(Box::new([])));
        context.task = task;
        context.root = task;
        context.project = project;
        match owner {
            Owner::Own(person) => context.requester = tasks::Party::Person(person),
            Owner::Delegate { requester, root_requester } => {
                context.requester = tasks::Party::Task(requester);
                let root = goal_hold::holder(Box::new([]));
                context.lineage = Box::new([jig_domain_contract::ops::AncestorContext {
                    task: root.task,
                    executor: root.executor,
                    requester: tasks::Party::Person(root_requester),
                    contract: root.contract.clone(),
                    flags: root.flags,
                    work: None,
                }]);
            }
        }
        context
    }

    fn admitted(cap: u16, holders: &[Holder]) -> Result<(), Box<[u8]>> {
        let mut domain = adopted();
        for &(task, owner, project, leaf, hold) in holders {
            let resource = branch(leaf);
            match hold {
                Hold::Claimed => domain.resource_claimed(resource, context(task, owner, project)),
                Hold::Taken => domain.resource_taken(resource, context(task, owner, project)),
            }
        }
        let mut limits = limits();
        limits.forge.live_copies_per_person = cap;
        match admit(&domain, &limits, PROJECT, PERSON) {
            Ok(()) => Ok(()),
            Err(Refusal::Words(words)) => Err(words),
            Err(other) => panic!("a cap refusal is words: {other:?}"),
        }
    }

    fn refused(words: &[u8]) -> Result<(), Box<[u8]>> {
        Err(Box::from(words))
    }

    #[test]
    fn a_copy_start_counts_the_persons_live_copies_against_the_cap_read_each_time() {
        use Hold::{Claimed, Taken};
        let own = Owner::Own(PERSON);
        let rows: [Row<'_>; 9] = [
            ("room under the cap", 2, &[(8, own, PROJECT, "temper/7/p8", Taken)], Ok(())),
            (
                "at the cap, the refusal names the copies and the limit",
                2,
                &[(8, own, PROJECT, "temper/7/p8", Taken), (9, own, PROJECT, "temper/9/o9", Taken)],
                refused(b"you have 2 live copies in project 5, at most 2 (forge.live_copies_per_person): tasks 8, 9"),
            ),
            (
                "a raised cap admits the same two copies",
                3,
                &[(8, own, PROJECT, "temper/7/p8", Taken), (9, own, PROJECT, "temper/9/o9", Taken)],
                Ok(()),
            ),
            (
                "a copy still waiting for its refs counts already",
                2,
                &[(8, own, PROJECT, "temper/7/p8", Taken), (9, own, PROJECT, "temper/9/p9", Claimed)],
                refused(b"you have 2 live copies in project 5, at most 2 (forge.live_copies_per_person): tasks 8, 9"),
            ),
            (
                "one copy's two refs count once",
                2,
                &[(8, own, PROJECT, "temper/7/p8", Taken), (8, own, PROJECT, "temper/7/o8", Taken)],
                Ok(()),
            ),
            (
                "another person's copies are not theirs",
                2,
                &[(8, own, PROJECT, "temper/7/p8", Taken), (9, Owner::Own(OTHER), PROJECT, "temper/9/p9", Taken)],
                Ok(()),
            ),
            ("a copy of another project is not counted", 1, &[(8, own, 6, "temper/7/p8", Taken)], Ok(())),
            (
                "a task made by their own task counts as theirs",
                1,
                &[(8, Owner::Delegate { requester: 3, root_requester: PERSON }, PROJECT, "temper/7/p8", Taken)],
                refused(b"you have 1 live copies in project 5, at most 1 (forge.live_copies_per_person): tasks 8"),
            ),
            (
                "a task that holds no copy ref, such as a goal's branch, is not counted",
                1,
                &[(8, own, PROJECT, "temper/7/g8", Taken)],
                Ok(()),
            ),
        ];
        for (name, cap, holders, expected) in rows {
            assert_eq!(admitted(cap, holders), expected, "{name}");
        }
    }
}
