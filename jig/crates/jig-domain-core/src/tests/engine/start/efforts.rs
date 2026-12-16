//! The Link commit freezes positional choices against the stored catalogue (jig/docs/design/protocol/store/records.md, 1).
use super::*;
use crate::CoreKey;
use crate::settings::{self as engine_settings, Key as SettingKey, Record as SettingRecord};
use skein_lib::Name;

const CHARTER: u32 = 1;
const POSITIONAL: u64 = 1;
const NO_LEVELS: u64 = 2;
const DEFAULT_CHOICE: u64 = 3;
const HELD: u32 = 1;
const STORED: u32 = 2;
const RELEASED: u32 = 3;
const PRIMARY: u8 = 0;
const ALTERNATIVE: u8 = 1;
const CONFLICT: u8 = 0;
const FALLBACK: u8 = 1;
const HELD_ONLY: u8 = 2;
const UNKNOWN: u8 = 3;
const PAGE: u32 = 64;

fn declared(levels: &[&[u8]]) -> Box<[Box<[u8]>]> {
    let mut names = List::with_capacity(crate::EFFORTS);
    for &name in levels {
        names.push(Box::from(name)).expect("fixture levels");
    }
    names.into_boxed()
}

fn configuration(levels: &[&[u8]], alternative: &[&[u8]]) -> crate::Config {
    let mut configured = config(SEED);
    let mut primary = configured.settings.models[0].clone();
    primary.efforts = declared(levels);
    let alt =
        crate::Model { name: Box::from(b"alternative".as_slice()), efforts: declared(alternative), ..primary.clone() };
    configured.settings.models = Box::new([primary.clone(), alt.clone()]);
    configured.defaults.models = engine_settings::catalogue::defaults(&configured.settings);
    let charter = &mut configured.defaults.charters[0];
    charter.policy.model = primary;
    charter.policy.alternatives = Box::new([alt]);
    charter.policy.resume = false;
    configured
}

fn stored_world() -> World {
    let mut env = environment();
    env.limits.run_bytes = 1024; // Room for the primary and alternative model records.
    env.limits.tasks.tasks = 3;
    env.limits.tasks.project_tasks = 3;
    let initial = configuration(&[b"low", b"high", b"held-only"], &[]);
    let executors = [NO_LEVELS, DEFAULT_CHOICE].map(|task| (task, tasks::Executor::Agent { charter: CHARTER }));
    let mut rows = List::with_capacity(PAGE);
    for row in live_rows_with_executors(&env, initial.clone(), &executors) {
        rows.push(row).expect("fixture rows");
    }
    let mut source = Core::new(initial.clone(), &empty_declarations(&initial), &env.limits).unwrap();
    // Use real first-start saves and a first release to make the old settings
    // and the held charter, not a separate translation of model declarations.
    let mut first = finish_start(&mut source, &env);
    while let Some(output) = first.pop() {
        if let Output::Port(Request::Write(store::Write::Save(record @ Record::Core(CoreRecord::Settings(_))))) = output
        {
            rows.push(record).expect("fixture settings rows");
        }
    }
    let mut world = World::with_env(env, rows.into_boxed(), PAGE);
    use_configuration(&mut world, configuration(&[b"high", b"cutover"], &[b"current"]));
    reach_link(&mut world);
    let saved = commit_link(&mut world);
    assert_eq!((saved.hot, saved.revision), (0, STORED));
    world
}

fn use_configuration(world: &mut World, configured: crate::Config) {
    let declarations = empty_declarations(&configured);
    world.engine = Engine::new(configured, &declarations, &world.env.limits).unwrap();
}

fn reach_link(world: &mut World) {
    world.reach_loaded_restore();
    world.step(restored(FIRST));
    world.restore(SECOND);
    world.step(restored(SECOND));
    world.phase(Phase::Link);
}

struct LinkSaves {
    hot: u32,
    revision: u32,
}

fn commit_link(world: &mut World) -> LinkSaves {
    let mut rows = Map::with_capacity(world.store.rows.len().checked_add(world.out.len()).unwrap());
    for (key, row) in &world.store.rows {
        assert!(rows.insert(key.clone(), row.clone()).unwrap().is_none());
    }
    let mut hot = skein_lib::Set::with_capacity(world.env.limits.tasks.tasks);
    let mut writes = 0_u32;
    let mut committing = false;
    for request in &world.out {
        let write = match request {
            Request::Write(write) => write,
            Request::Held(Peer::Resume(_)) => {
                committing = true;
                continue;
            }
            Request::Ask(..)
            | Request::AskApplication(_)
            | Request::AskDecided(..)
            | Request::Now(_)
            | Request::Held(_) => continue,
        };
        writes = writes.checked_add(1).unwrap();
        match write {
            store::Write::Save(record) => {
                if let Record::Tasks(tasks::Stored::Live(row)) = record {
                    assert!(hot.insert(row.number).unwrap(), "one final hot save per task");
                }
                if let Record::Tasks(tasks::Stored::LiveCold { .. }) = record {
                    panic!("effort migration does not save cold task state");
                }
                drop(rows.insert(record.key(), record.clone()).unwrap());
            }
            store::Write::Erase(key) => drop(rows.remove(key)),
            store::Write::CopySettingsRevision(revision) => {
                let held = Key::Core(CoreKey::Settings(SettingKey::Held(*revision)));
                let Some(Record::Core(CoreRecord::Settings(SettingRecord::Revision { revision, .. }))) =
                    rows.get(&held)
                else {
                    panic!("archive copies a held revision")
                };
                let copy = Record::Core(CoreRecord::Settings(SettingRecord::Revision {
                    revision: revision.clone(),
                    history: true,
                }));
                drop(rows.insert(copy.key(), copy).unwrap());
            }
            store::Write::Wires
            | store::Write::Output { .. }
            | store::Write::DropTranscript { .. }
            | store::Write::DropHistory { .. } => {
                panic!("Link does not advance work: {write:?}")
            }
        }
    }
    assert!(writes < engine_settings::writes_bound(&world.env.limits).unwrap(), "room for the deployment header");
    if committing {
        let resume = world.continuation();
        world.store.rows = rows;
        world.step(Event::Resume(resume));
    } else {
        assert_eq!(writes, 0, "no Link writes without a commit");
    }
    world.phase(Phase::Sweep);
    // Restart at the durable Link boundary, before serving work.
    let (_load, _range) = world.load();
    assert_eq!(world.out.len(), 0);
    LinkSaves { hot: hot.len(), revision: test_access::core(&world.engine).settings.current().newest() }
}

fn stored_task(store: &mut Store, number: u64) -> &mut tasks::TaskRecord {
    let Some(Record::Tasks(tasks::Stored::Live(row))) = store.rows.get_mut(&Key::Tasks(tasks::Key::Live(number)))
    else {
        panic!("stored live task")
    };
    row
}

fn selected(model: u8, effort: Option<u8>) -> tasks::ModelEffort {
    tasks::ModelEffort { model, effort, speed: None }
}

fn old_choices(world: &mut World, invalid: bool) {
    let main = selected(PRIMARY, Some(CONFLICT));
    let none = selected(ALTERNATIVE, None);
    let row = stored_task(&mut world.store, POSITIONAL);
    assert_eq!(row.settings.task, HELD);
    row.agent_mut().unwrap().llm = Some(tasks::LlmChoice {
        account: Some(5),
        main: Some(main),
        subagents: Some(Box::new([selected(PRIMARY, Some(FALLBACK)), none])),
        later: Some(tasks::LlmLater {
            main: Some(selected(PRIMARY, Some(HELD_ONLY))),
            subagents: Some(Box::new([main])),
        }),
    });
    let row = stored_task(&mut world.store, NO_LEVELS);
    assert_eq!(row.settings.task, HELD);
    row.agent_mut().unwrap().llm = Some(tasks::LlmChoice {
        account: None,
        main: if invalid { Some(selected(PRIMARY, Some(UNKNOWN))) } else { Some(none) },
        subagents: Some(Box::default()),
        later: None,
    });
}

fn pending_settings(world: &mut World) {
    const NUMBER: u32 = 7;
    let row = stored_task(&mut world.store, NO_LEVELS);
    row.proposal = Some(Box::new(tasks::Proposal {
        number: u64::from(NUMBER),
        proposer: NO_LEVELS,
        project: row.project,
        action: tasks::ProposalAction::Settings { against: STORED, items: Box::default(), projects: Box::default() },
        reason: Box::default(),
        as_holder: false,
        state: tasks::ProposalState::Pending {
            holder: tasks::ProposalHolder::Person(1),
            since: Wall::EPOCH,
            holding: None,
        },
    }));
    let Some(Record::Core(CoreRecord::Deployment(header))) = world.store.rows.get_mut(&Key::Core(CoreKey::Deployment))
    else {
        panic!("deployment header")
    };
    header.messages = u64::from(NUMBER);
    let record = Record::Core(CoreRecord::Settings(SettingRecord::Proposal {
        proposer: people::Proposer::Task(NO_LEVELS),
        proposal: NUMBER,
        value: engine_settings::Proposal {
            against: STORED,
            key: None,
            items: Box::default(),
            applications: Box::default(),
        },
    }));
    assert!(world.store.rows.insert(record.key(), record).unwrap().is_none());
}

#[test]
fn link_binds_from_stored_settings_before_the_release_and_saves_once() {
    let mut world = stored_world();
    old_choices(&mut world, false);
    pending_settings(&mut world);
    let before = stored_task(&mut world.store, POSITIONAL).clone();
    let given = configuration(&[b"released", b"levels", b"elsewhere"], &[b"released-alt"]);
    use_configuration(&mut world, given.clone());
    reach_link(&mut world);
    assert_eq!(stored_task(&mut world.store, POSITIONAL), &before, "the save is not durable before release");
    let saved = commit_link(&mut world);
    assert_eq!((saved.hot, saved.revision), (2, RELEASED));
    let no_levels = stored_task(&mut world.store, NO_LEVELS);
    assert_eq!(no_levels.effort_names(), Some(&[][..]));
    assert_eq!(no_levels.proposal, None, "withdrawal and migration share the final hot save");
    assert_eq!(stored_task(&mut world.store, DEFAULT_CHOICE).effort_names(), None);
    let row = stored_task(&mut world.store, POSITIONAL);
    assert_eq!(
        (row.llm(), row.settings, row.revisions, row.changed),
        (before.llm(), before.settings, before.revisions, before.changed)
    );
    let names = row.effort_names().unwrap();
    assert_eq!(
        names,
        [
            saved_name(CONFLICT, b"high", false), // Stored current wins over the held position and the release.
            saved_name(FALLBACK, b"cutover", true), // The held record cannot take the stored current name.
            saved_name(HELD_ONLY, b"held-only", false), // Only the held record identifies this position.
        ]
    );
    assert_eq!(
        tasks::task_bytes(row).unwrap() - tasks::task_bytes(&before).unwrap(),
        u64::try_from(size_of_val(names)).unwrap()
    );
    let bound = row.clone();

    for (config, newest) in [(given, RELEASED), (configuration(&[b"next"], &[]), RELEASED + 1)] {
        use_configuration(&mut world, config);
        reach_link(&mut world);
        let saved = commit_link(&mut world);
        assert_eq!((saved.hot, saved.revision), (0, newest));
        assert_eq!(test_access::core(&world.engine).tasks.task(POSITIONAL), Some(&bound));
    }
}

fn saved_name(position: u8, name: &[u8], held_default: bool) -> tasks::SavedEffort {
    tasks::SavedEffort {
        model: PRIMARY,
        position: Some(position),
        name: Some(Name::from_checked(name).unwrap()),
        held_default,
    }
}

#[test]
fn an_unidentified_position_refuses_link_without_migrating_earlier_tasks() {
    let mut world = stored_world();
    old_choices(&mut world, true);
    use_configuration(&mut world, configuration(&[b"would", b"otherwise", b"identify", b"unknown"], &[]));
    reach_link(&mut world);
    let key = tasks::Key::Live(NO_LEVELS);
    let refused = world.out.pop();
    let Some(Request::Now(Peer::Application(application::Out::Refused { phase: Phase::Link, failure }))) = refused
    else {
        panic!("keyed Link refusal, not a commit: {refused:?}")
    };
    assert_eq!(failure, Failure::LlmChoice { key: Key::Tasks(key) });
    assert_eq!(world.out.len(), 0, "no writes, settings publication or continuation");
    let core = test_access::core(&world.engine);
    assert_eq!(core.settings.current().newest(), STORED);
    assert_eq!(core.tasks.task(POSITIONAL).unwrap().effort_names(), None);
    assert_eq!(
        core.tasks.restore_failure(),
        Some(tasks::RestoreFailure {
            key,
            cause: tasks::RestoreCause::LlmChoice {
                chosen: selected(PRIMARY, Some(UNKNOWN)),
                why: tasks::RestoreLlmWhy::Effort
            },
        })
    );
}
