//! Admitted effort names through settings edits and the next turn (jig/docs/design/domain/engine/settings.md, 4).

use super::{effort_fixture, entry, host, set, start_with};
use crate::settings::{
    conversation_answer, moving_change, resume_host_after_restart, seed_restart_accounts, settings_task_document,
};
use crate::settings_support::{ask, change, changed, inventory, key, restart, sign_in};
use jig_core_world::{fixtures, world::World};
use jig_domain_contract::{ops, requests::ApplicationScope};
use jig_domain_core::documents::TaskSettings;
use jig_domain_core::settings;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::Name;

const HIGH: &[u8] = b"high";
const LOW: &[u8] = b"low";
const MAIN: u8 = 0;
const STOCK: u8 = 1;

#[derive(Clone, Copy)]
pub(crate) enum Choice {
    High,
    LowFirst,
    LowLater,
    Absent,
}

// Model number and effort name as chosen by the creator, independent of the catalogue under test.
type Selection = (u8, Option<&'static [u8]>);
type Group = (Selection, &'static [Selection]);

impl Choice {
    fn expected(self) -> (Group, Option<Group>) {
        const HIGH_MAIN: Selection = (STOCK, Some(HIGH));
        const LOW_SUBAGENT: &[Selection] = &[(STOCK, Some(LOW))];
        match self {
            Self::High => ((HIGH_MAIN, &[]), None),
            Self::LowFirst => ((HIGH_MAIN, LOW_SUBAGENT), Some((HIGH_MAIN, &[]))),
            Self::LowLater => ((HIGH_MAIN, &[]), Some((HIGH_MAIN, LOW_SUBAGENT))),
            Self::Absent => (((MAIN, None), &[]), None),
        }
    }

    fn saved(self) -> Vec<tasks::SavedEffort> {
        let saved = |position, name| tasks::SavedEffort {
            model: STOCK,
            position: Some(position),
            name: Name::from_checked(name),
            held_default: false,
        };
        match self {
            Self::Absent => vec![],
            Self::High => vec![saved(0, HIGH)],
            Self::LowFirst | Self::LowLater => vec![saved(0, HIGH), saved(1, LOW)],
        }
    }
}

// Translate the fixture's initial [high, low] declaration for admission only.
fn initial_input((model, name): Selection) -> people::ModelEffort {
    let effort = match name {
        Some(HIGH) => Some(0),
        Some(LOW) => Some(1),
        None => None,
        Some(other) => panic!("unknown fixture effort: {other:?}"),
    };
    people::ModelEffort { model, effort, speed: None }
}

#[derive(Clone, Copy)]
pub(crate) struct Talk {
    number: u64,
    choice: Choice,
}

impl Talk {
    pub(crate) fn create(world: &mut World, signed: u64, key: u8, choice: Choice) -> Self {
        let ((main, subagents), later) = choice.expected();
        let mut chat = fixtures::chat(world, 1, b"First turn".as_slice().into());
        let Some(ops::Op::Create { batch: ops::Batch::People(batch) }) = chat.ops.get_mut(0) else { panic!("chat") };
        batch[0].flags.ended_by = people::EndedBy::Requester;
        batch[0].budget = people::Budget::Named;
        batch[0].authority.spend = 20;
        batch[0].llm = Some(people::LlmChoice {
            main: Some(initial_input(main)),
            subagents: Some(subagents.iter().copied().map(initial_input).collect()),
            later: later.map(|(main, subagents)| people::LlmLater {
                main: Some(initial_input(main)),
                subagents: Some(subagents.iter().copied().map(initial_input).collect()),
            }),
            account: None,
        });
        let reply = ask(world, signed, key, chat);
        let people::Reply::Outcome(people::Outcome::Created { first: number, .. }) = reply else {
            panic!("conversation created: {reply:?}")
        };
        let talk = Self { number, choice };
        talk.assert_run(world, 1, false);
        talk.assert_state(world, signed, 1, Some(1), 1, false);
        talk
    }

    pub(crate) fn prepare(self, world: &mut World, signed: u64, key: u8, revision: u32) {
        let before = fixtures::live_row(world, self.number).attempt;
        let reply = ask(
            world,
            signed,
            key,
            people::PartyIntent::one(
                ApplicationScope::Project(1),
                ops::Op::Message {
                    task: self.number,
                    words: b"Next turn".as_slice().into(),
                    kind: ops::MessageKind::Words,
                },
            ),
        );
        assert!(matches!(reply, people::Reply::Outcome(people::Outcome::Said { .. })), "{reply:?}");
        self.assert_run(world, revision, true);
        assert!(world.assigned.as_ref().expect("next turn").attempt > before);
        self.assert_state(world, signed, revision, Some(revision), world.domain.settings().newest(), true);
        conversation_answer(world, b"Next answer");
    }

    fn assert_run(self, world: &World, revision: u32, later: bool) {
        let assignment = world.assigned.as_ref().expect("prepared conversation");
        assert_eq!((assignment.task, assignment.run.revision), (self.number, revision));
        let (first, next) = self.choice.expected();
        let (main, subagents) = if later { next.unwrap_or(first) } else { first };
        assert_worker_model(&assignment.run.policy.model, main);
        assert_eq!(assignment.run.policy.alternatives.len(), subagents.len());
        for (model, &expected) in assignment.run.policy.alternatives.iter().zip(subagents) {
            assert_worker_model(model, expected);
        }
    }

    pub(crate) fn assert_state(
        self,
        world: &mut World,
        signed: u64,
        task: u32,
        run: Option<u32>,
        newest: u32,
        later_turn: bool,
    ) {
        let settings = tasks::SettingsRevision { task, run };
        let saved = self.choice.saved();
        let durable = fixtures::live_row(world, self.number);
        let hot = world.domain.core().tasks.task(self.number).expect("live conversation");
        for row in [durable, hot] {
            assert_eq!(row.settings, settings, "conversation {}", self.number);
            assert_eq!(row.effort_names(), Some(saved.as_slice()), "conversation {}", self.number);
        }
        let document = settings_task_document(world, signed, self.number);
        assert_eq!(document.settings, Some(TaskSettings { task, run: run.filter(|&r| r != task), newest }));
        let llm = document.llm.expect("admitted choice");
        assert_eq!(llm.account, None);
        // The task document shows the next activation's choice, flattening `later`
        // after the first turn (jig/docs/design/client/domain/contract/documents.md, 1).
        let (first, later) = match self.choice.expected() {
            (_, Some(later)) if later_turn => (later, None),
            groups => groups,
        };
        for (group, expected) in [(Some(&llm.first), Some(first)), (llm.later.as_ref(), later)] {
            match (group, expected) {
                (Some(group), Some((main, subagents))) => {
                    assert_eq!((group.main.model, group.main.effort.as_ref().map(Name::as_bytes)), main);
                    assert_eq!(
                        group
                            .subagents
                            .iter()
                            .map(|model| (model.model, model.effort.as_ref().map(Name::as_bytes)))
                            .collect::<Vec<_>>(),
                        subagents
                    );
                }
                (None, None) => {}
                _ => panic!("document's choice groups differ from admission: {llm:?}"),
            }
        }
    }
}

fn assert_worker_model(model: &jig_domain_core::Model, (index, effort): Selection) {
    let name = if index == MAIN { b"scripted".as_slice() } else { b"stock-2".as_slice() };
    assert_eq!(model.name.as_ref(), name);
    assert_eq!(model.effort.as_deref(), effort);
}

pub(crate) fn start() -> (World, u64, root::Config) {
    let (config, limits) = effort_fixture();
    let (mut world, signed) = start_with(jig_core_world::clone_configuration(&config), &limits);
    seed_restart_accounts(&mut world);
    host(&mut world);
    (world, signed, config)
}

pub(crate) fn cold(world: &mut World, config: &root::Config) -> u64 {
    restart(world, jig_core_world::clone_configuration(config));
    resume_host_after_restart(world);
    sign_in(world)
}

pub(crate) fn reorder(world: &World) -> settings::Item {
    let mut row = entry(world, 2);
    row.model.efforts.reverse();
    set(row)
}

pub(crate) fn remove_low(world: &World) -> settings::Item {
    let mut row = entry(world, 2);
    row.model.efforts = Box::new([Box::from(HIGH)]);
    set(row)
}

pub(crate) fn introduce_level(world: &World) -> settings::Item {
    let mut row = entry(world, 1);
    row.model.efforts = Box::new([Box::from(LOW)]);
    row.model.effort = Some(LOW.into());
    set(row)
}

pub(crate) fn restore_levels(world: &mut World, signed: u64, request: u8, against: u32) {
    let items =
        [1, 2].map(|model| settings::Item { setting: settings::Setting::Model(model), edit: settings::Edit::Reset });
    changed(&change(world, signed, request, against, Box::new(items)), against + 1);
}

pub(crate) fn advance(world: &mut World, signed: u64, key: u8, from: u32) -> people::Reply {
    ask(
        world,
        signed,
        key,
        people::PartyIntent::one(ApplicationScope::Deployment, ops::Op::MoveToNewest { revision: from }),
    )
}

pub(crate) fn assert_holders(world: &mut World, signed: u64, expected: &[(u32, u32)]) {
    let inventory = inventory(world, signed);
    assert_eq!(inventory.held.iter().map(|row| (row.head.number, row.holders)).collect::<Vec<_>>(), expected);
    let durable: Vec<_> = world
        .store
        .rows
        .range(key(settings::Key::Held(0))..=key(settings::Key::Held(u32::MAX)))
        .map(|(_, record)| {
            let root::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Settings(
                settings::Record::Revision { history: false, revision },
            ))) = record
            else {
                panic!("held revision row: {record:?}");
            };
            revision.head.number
        })
        .collect();
    assert_eq!(durable, expected.iter().map(|&(number, _)| number).collect::<Vec<_>>());
}

#[test]
fn a_cold_conversations_next_turn_moves_only_when_all_its_efforts_fit() {
    let (mut world, signed, config) = start();
    let blocked = Talk::create(&mut world, signed, 31, Choice::LowLater);
    conversation_answer(&mut world, b"First answer");
    let compatible = Talk::create(&mut world, signed, 32, Choice::High);

    let policy = world.assigned.as_ref().expect("live run").run.policy.clone();
    let reordered = reorder(&world);
    moving_change(&mut world, signed, 33, 1, reordered);
    // The task moved, but the live run still carries revision 1 and its declarations.
    compatible.assert_state(&mut world, signed, 2, Some(1), 2, false);
    compatible.assert_run(&world, 1, false);
    assert_eq!(world.assigned.as_ref().expect("live run").run.policy, policy);
    assert_holders(&mut world, signed, &[(1, 1), (2, 2)]);
    conversation_answer(&mut world, b"First answer");

    let removed = remove_low(&world);
    changed(&change(&mut world, signed, 34, 2, Box::new([removed])), 3);
    assert_holders(&mut world, signed, &[(2, 2), (3, 0)]);
    let signed = cold(&mut world, &config);
    for talk in [blocked, compatible] {
        talk.assert_state(&mut world, signed, 2, None, 3, true);
    }
    blocked.prepare(&mut world, signed, 35, 2);
    compatible.prepare(&mut world, signed, 36, 3);
    assert_holders(&mut world, signed, &[(2, 1), (3, 1)]);
}
