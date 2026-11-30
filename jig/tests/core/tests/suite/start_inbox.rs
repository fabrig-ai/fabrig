//! The inbox census builds the same projections through either start entrance.
use jig_core_world::fixtures::ask_as;
use jig_core_world::fixtures::chat;
use jig_core_world::fixtures::phase;
use jig_core_world::world::Setup;
use jig_core_world::world::World;
use jig_core_world::world::fixture;
use jig_domain_contract::ops;
use jig_domain_core::{
    self as core,
    start::{Action, Phase, SweepInput},
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use jig_test_profile::fixtures::people_member;
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
use std::collections::BTreeMap;

const SEED: u64 = 2401;

fn limits() -> root::Limits {
    let (_, mut limits) = fixture(SEED, false);
    limits.core.tasks.tasks = 4;
    limits.core.tasks.project_tasks = 4;
    limits.core.tasks.tree_tasks = 4;
    limits.core.tasks.funders = 8;
    limits.core.views.runs = 4;
    limits.core.fleet.slots = 2;
    limits.core.fleet.attempts = 4;
    jig_core_world::peers::journal(&mut limits);
    limits
}

fn configuration() -> root::Config {
    let (mut config, _) = fixture(SEED, false);
    for template in &mut config.core.defaults.templates {
        template.flags.retention = tasks::Retention::Kept;
    }
    config
}

fn finish(world: &mut World) -> u64 {
    let task = world.task();
    world.turn(1, 1, None, b"a committed reply");
    world.end(
        tasks::End::Finished {
            result: tasks::TaskResult::Report { words: Box::from(b"done".as_slice()) },
            cancel_delegates: false,
        },
        1,
    );
    task
}

fn next_chat(world: &mut World, key: u8) -> u64 {
    let ask = chat(world, 1, Box::from(b"another conversation".as_slice()));
    ask_as(world, world.sign_in.expect("signed in owner"), key, ask);
    world.task()
}

fn stored_world() -> World {
    stored_world_with_proposal(false)
}

fn stored_world_with_proposal(amendment: bool) -> World {
    let limits = limits();
    let mut world = World::new(Setup { seed: SEED, configuration: Some(configuration()), limits, ..Setup::default() });
    let read = finish(&mut world);
    let sign_in = world.sign_in.expect("signed in owner");
    ask_as(
        &mut world,
        sign_in,
        101,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::Seen { seen: people::Seen::Conversation { task: read, through: 1 } },
        ),
    );
    let _unread = next_chat(&mut world, 102);
    finish(&mut world);
    let target = next_chat(&mut world, 103);
    let key = world.call_key(1);
    let mut delegate =
        jig_core_world::fixtures::member(&world, tasks::Executor::Agent { charter: 1 }, b"ask the parent");
    delegate.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    world.send(world.run_act(
        key,
        ReplyTo::new(Token::new(900)),
        ops::Op::Create { batch: ops::Batch::Tasks(Box::new([delegate])) },
        None,
    ));
    assert_ne!(world.task(), target, "delegate is assigned: {:?}", world.answers.last());
    let key = world.call_key(1);
    world.send(world.run_act(
        key,
        ReplyTo::new(Token::new(901)),
        ops::Op::Message {
            task: target,
            kind: tasks::MessageKind::Question,
            words: Box::from(b"what next?".as_slice()),
        },
        None,
    ));
    assert!(
        matches!(world.answers.last(), Some((_, _, core::CallPart::Sent { .. }))),
        "message answer: {:?}",
        world.answers.last()
    );
    let proposed = if amendment {
        jig_domain_contract::ops::Proposed::Amend {
            task: target,
            revision: 0,
            amendment: Box::new(people::Amendment {
                spec: Some(people::Spec {
                    asks: false,
                    words: Box::from(b"amended conversation".as_slice()),
                    parameters: Box::new([]),
                    inputs: Box::new([]),
                }),
                ..jig_test_profile::fixtures::person_unchanged(b"review the waiting task")
            }),
        }
    } else {
        jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(Box::new([people_member(
            b"proposed work",
            150,
        )])))
    };
    ask_as(
        &mut world,
        sign_in,
        105,
        people::PartyIntent::one(
            people::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Propose {
                proposed,
                reason: Box::from(b"please approve".as_slice()),
                as_holder: false,
            },
        ),
    );
    assert!(
        matches!(world.people_answers.last(), Some(people::Reply::Outcome(people::Outcome::Proposed { .. }))),
        "party proposal: {:?}",
        world.people_answers.last(),
    );
    world
}

fn load_core(rows: &BTreeMap<root::Key, root::Record>, limits: &root::Limits) -> core::Core {
    let mut domain = jig_test_profile::new_core(configuration().core, &limits.core).expect("configured direct core");
    let env = core_env(limits);
    {
        phase(&domain.start_begin(false, env.wall), Phase::LoadCore);
    }
    for range in core::RestoreRange::LIVE {
        for (key, record) in rows {
            if let root::Key::Core(key) = key
                && range.admits(key)
            {
                let root::Record::Core(record) = record else { panic!("jig live row") };
                load_record(&mut domain, limits, record.clone());
            }
        }
    }
    {
        phase(&domain.start_done(&core_env(limits), Phase::LoadCore, &mut Queue::uncapped()), Phase::LoadInbox);
        assert!(!domain.people.ready());
    }
    domain
}

fn load_record(domain: &mut core::Core, limits: &root::Limits, record: core::Record) {
    let env = core_env(limits);
    assert_ne!(domain.restore(&env, record), core::Restore::Refused);
}

fn core_env(limits: &root::Limits) -> Env<core::Limits> {
    Env { now: Time::ZERO, wall: Wall::from_nanos(10), limits: limits.core }
}

fn load_inbox(domain: &mut core::Core, rows: &BTreeMap<root::Key, root::Record>, limits: &root::Limits) {
    let census = domain.census(&limits.core);
    assert!(!census.questions.is_empty());
    assert!(!census.results.is_empty());
    let mut walk = Vec::new();
    for (key, record) in rows {
        if let root::Key::Core(key) = key
            && let Some(interval) = census.interval(key)
        {
            walk.push((interval, key.clone(), record));
        }
    }
    walk.sort_by_key(|(interval, key, _)| (*interval, key.clone()));
    let mut positions = 0;
    for (_, _, record) in walk {
        let root::Record::Core(record) = record else { panic!("jig census row") };
        match record {
            core::Record::People(people::Stored::EndedRead { task, .. }) => {
                positions += 1;
                assert_eq!(domain.restore(&core_env(limits), record.clone()), core::Restore::Kept);
                let root::Record::Core(ended) = &rows[&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(*task)))]
                else {
                    panic!("ended owner")
                };
                assert_eq!(domain.restore(&core_env(limits), ended.clone()), core::Restore::Kept);
            }
            core::Record::Tasks(tasks::Stored::Result(result)) => {
                let root::Record::Core(ended) =
                    &rows[&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(result.task)))]
                else {
                    panic!("result owner")
                };
                assert_eq!(domain.restore(&core_env(limits), ended.clone()), core::Restore::Kept);
            }
            core::Record::Tasks(tasks::Stored::Activity(_)) => {
                assert_eq!(domain.restore(&core_env(limits), record.clone()), core::Restore::Kept);
            }
            other @ (core::Record::Core(_)
            | core::Record::Tasks(_)
            | core::Record::People(_)
            | core::Record::Notes(_)
            | core::Record::Accounts(_)) => panic!("unexpected census row: {other:?}"),
        }
    }
    assert_eq!(positions, 2);
}

fn through_wires(domain: &mut core::Core, limits: &root::Limits) {
    let env = core_env(limits);
    let mut out = Queue::uncapped();
    let mut action = domain.start_done(&env, Phase::LoadInbox, &mut out);
    for _ in 0..32 {
        action = match action {
            Action::Step(Phase::AdoptRuns) => return,
            Action::Step(Phase::Sweep) => domain.start_sweep(&env, SweepInput::Finished, &mut out),
            Action::Step(done) => domain.start_done(&env, done, &mut out),
            Action::Commit(token) => domain.start_resume(&env, token, &mut out),
            other @ (Action::Idle | Action::Refused(_)) => panic!("opening projections: {other:?}"),
        };
        while out.pop().is_some() {}
    }
    panic!("bounded start finishes Wires");
}

#[test]
fn start_restores_a_party_amendment_beside_its_targets_question() {
    let world = stored_world_with_proposal(true);
    let limits = limits();
    let proposal = world
        .store
        .rows
        .values()
        .find_map(|record| {
            if let root::Record::Core(core::Record::Tasks(tasks::Stored::PersonProposal(proposal))) = record
                && matches!(proposal.action, tasks::PersonAction::Amend { .. })
            {
                Some(proposal)
            } else {
                None
            }
        })
        .expect("committed party amendment");
    let target = proposal.first();
    let object = core::documents::InboxObject::Proposal {
        proposer: people::Proposer::Party(proposal.proposer),
        number: proposal.number,
    };
    let mut restored = load_core(&world.store.rows, &limits);
    load_inbox(&mut restored, &world.store.rows, &limits);
    through_wires(&mut restored, &limits);
    let window = core::documents::Window { rows: 16, after: None };
    let core::documents::Document::Inbox(inbox) = core::documents::make(
        &restored,
        &limits.core,
        1,
        &core::documents::Subject::Inbox { party: 1, project: None, parts: skein_lib::List::with_capacity(0) },
        &window,
        Wall::EPOCH,
    )
    .expect("restored inbox") else {
        panic!("inbox")
    };
    assert_eq!(inbox.needs.len(), 2, "question and amendment proposal");
    assert_eq!(inbox.cached_needs, 2);
    let linked: Vec<_> = inbox
        .needs
        .iter()
        .filter(|entry| matches!(&entry.task, core::documents::TaskLink::Live(chip) if chip.number == target))
        .map(|entry| entry.object)
        .collect();
    assert_eq!(linked.len(), 2, "both sources keep the amended task's link");
    assert!(linked.contains(&object));
    assert!(linked.iter().any(|object| matches!(object, core::documents::InboxObject::Question { .. })));
    let core::documents::Document::Frame(me) = core::documents::make(
        &restored,
        &limits.core,
        1,
        &core::documents::Subject::Frame { party: 1 },
        &window,
        Wall::EPOCH,
    )
    .expect("restored me") else {
        panic!("me")
    };
    assert_eq!(me.needs, 2);
    assert_eq!(me.need_counts, people::Needs { questions: 1, proposals: 1, escalations: 0, person_tasks: 0 });
}

#[test]
fn start_restores_inbox_chats_and_unread_results_from_one_store() {
    let mut world = stored_world();
    let limits = limits();
    let mut restored = load_core(&world.store.rows, &limits);
    load_inbox(&mut restored, &world.store.rows, &limits);
    through_wires(&mut restored, &limits);
    assert!(restored.people.ready());
    let person = 1;
    assert!(restored.people.needs(person).expect("restored party needs") >= 2);
    assert_eq!(restored.people.cached_results(person).expect("restored party results").len(), 2);
    for record in world.store.rows.values() {
        if let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row))) = record {
            assert_eq!(restored.people.chat_owner(row.number), world.domain.core_mut().people.chat_owner(row.number));
            assert_eq!(
                restored.people.conversation_seen(person, row.number),
                world.domain.core_mut().people.conversation_seen(person, row.number)
            );
        }
    }
}
