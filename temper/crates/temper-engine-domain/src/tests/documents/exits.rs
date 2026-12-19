//! A chat's brief plans the project's exits when its task holds a copy, and no other task's brief does.
use super::*;
use jig_domain_contract::ops::Party;

const TASK: u64 = 8;
const PARENT: u64 = 7;
const BASE: [u8; 32] = [2; 32];

/// A copy kept by an earlier build's stock Pair: its offer has no way, hook or prompt yet.
fn restored_pair(task: u64) -> forge::CopyRecord {
    let mut copy = forge::CopyRecord::new(task, forge::tag(1, 1), BASE);
    copy.next_offer = 2;
    copy.offer = Some(forge::CopyOffer {
        wake: false,
        landing: None,
        kept_at: skein_lib::Wall::EPOCH,
        goals: Box::default(),
        documents: None,
        number: 1,
        commit: BASE,
        base: BASE,
        finish: forge::FinishHook::Same,
        title: b"A kept offer".as_slice().into(),
        body: Box::new([]),
        repairs: None,
        state: forge::CopyOfferState::Standing,
        way: None,
        revision: 0,
        recipe: Box::new([]),
        spend: None,
        prompt: Box::new([]),
        hook: None,
        recipe_digest: None,
    });
    copy
}

/// How the task being briefed stands in the forge domain.
enum Task {
    /// A chat's copy as the stock makes it.
    Chat,
    /// A copy kept by an earlier build's stock Pair.
    Pair,
    /// A task with no copy that a chat asked for.
    Advisor,
    /// The agent a change asked to write its diff.
    Producer,
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::wildcard_enum_match_arm,
    reason = "the test drains the work its brief plan queued and lists the sections planned"
)]
fn only_a_task_holding_a_copy_is_briefed_with_the_exits() {
    for (task, exits) in [(Task::Chat, true), (Task::Pair, true), (Task::Advisor, false), (Task::Producer, false)] {
        let (mut domain, env) = root(8, Box::new([]));
        domain.forge.restore_begin(env.wall);
        let forge_env = crate::translate::environment_forge(&env);
        let mut restore = |record: forge::Stored| {
            forge::step(&mut domain.forge, &forge_env, forge::Event::Restore { record }, &mut Queue::uncapped());
        };
        let requester = match task {
            Task::Chat => {
                restore(forge::Stored::Copy(Box::new(forge::CopyRecord::new(TASK, forge::tag(1, 1), BASE))));
                Party::Person(1)
            }
            Task::Pair => {
                restore(forge::Stored::Copy(Box::new(restored_pair(TASK))));
                Party::Person(1)
            }
            Task::Advisor => Party::Task(PARENT),
            Task::Producer => {
                let mut row = super::super::change_row::change_row(None);
                row.task = PARENT;
                row.change.task = PARENT;
                row.repository.forge = 1;
                row.change.last_head = Some(BASE);
                row.delegate = Some((TASK, change::Delegate::Produce));
                restore(forge::Stored::Change(Box::new(row)));
                Party::Task(PARENT)
            }
        };
        let budgets = domain.deployment().budgets;
        let plan = super::super::brief_plan(&env, TASK, requester, PARENT, Box::new([]));
        ask(&mut domain, &env, parts::Ask::Plan(Box::new(plan)));
        let mut planned = Vec::new();
        let mut sources = Vec::new();
        while let Some(work) = domain.work.pop() {
            match work {
                Work::Forge(forge::Event::PlanBrief { section, source, .. }) => sources.push((section, source)),
                Work::Connector(_, Up::Parts(parts::Up::Planned { sections, .. })) => planned = sections.into_vec(),
                _ => {}
            }
        }
        let mut listed = Vec::new();
        for entry in &sources {
            if let forge::BriefSource::Exits { .. } = entry.1 {
                listed.push(entry);
            }
        }
        assert_eq!(listed.len(), usize::from(exits), "{sources:?}");
        if let [(token, source)] = listed.as_slice() {
            assert_eq!(source, &forge::BriefSource::Exits { project: 1, documents: None, budgets });
            let section = planned.iter().find(|section| section.token == *token).expect("the section is in the plan");
            assert_eq!(section.name, b"exits");
            assert!(section.required, "the cut keeps the exits");
            assert_eq!(section.limit, env.limits.brief.read_bytes);
        }
    }
}
