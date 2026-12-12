//! Project charter decisions and their restoration through the root's ports.
#![cfg(test)]

use jig_domain_core::test_access;
use jig_domain_core::{self as core, ComposedCharter, ProjectCharters, RunNames};
use skein_fake_forge_domain as fake;
use skein_lib::{List, bytes};
use step_project_fixture::{World, old_store, start};
use temper_engine_domain::Fact;
use temper_engine_step_kit::{project_charters::*, start::limits};

temper_engine_step_kit::start_fixture!(temper_engine_domain);
temper_engine_step_kit::project_charter_fixture!(temper_engine_domain, super::step_start_fixture);

fn next_charter_fact(root: &mut temper_engine_domain::Domain) -> Option<Fact> {
    while let Some(fact) = root.pop_fact() {
        if let Fact::DrafterNotes { .. } = fact {
            continue;
        }
        return Some(fact);
    }
    None
}

#[test]
fn a_moved_home_revision_gives_or_clears_charters_in_its_own_commit() {
    let mut world = World::new(&[(IMPLEMENTER, WORDS)]);
    let charters_only = world.tip();
    let (first, sets) = world.revision_commit();
    assert!(first.method && first.refused.is_none());
    assert_eq!(first.number, 1);
    assert_eq!(sets, None, "charters without ways.toml do not opt in");
    assert_eq!(test_access::core(world.root.test_engine()).project_charters(PROJECT), 0);

    world.advance(CAREFUL, CAREFUL_WORDS);
    world.advance(WAY, BUILD);
    world.advance(WAYS, OFFERS);
    let picked = world.tip();
    world.notice();
    let (row, sets) = world.revision_commit();
    assert_eq!(row.number, 2);
    assert_eq!(row.commit, Some(fake::commit_bytes(picked)));
    let hex = temper_engine_domain::commit_text(&row.commit.unwrap());
    let source = bytes::concat(&[REPOSITORY, b" at ", &hex[..12]]);
    assert_eq!(
        sets,
        Some(ProjectCharters {
            composed: Box::new([]),
            project: PROJECT,
            revision: row.number,
            source,
            charters: Box::new([careful(), implementer()]),
        })
    );
    assert_eq!(test_access::core(world.root.test_engine()).project_charters(PROJECT), row.number);
    assert!(next_charter_fact(&mut world.root).is_none());

    // Hooks are read but are not part of the revision. This good read merely
    // advances the observation, not the revision number or its set.
    world.advance(b".temper/hooks/config.toml", b"");
    world.notice();
    let (same, sets) = world.revision_commit();
    assert_eq!(same.observed, row.observed + 1);
    assert_eq!((same.number, same.commit, same.refused), (row.number, row.commit, None));
    assert_eq!(sets, None);
    assert!(next_charter_fact(&mut world.root).is_none(), "the unchanged number is not even offered");

    fake::reset_branch(&mut world.forge, &world.fake_env, REPOSITORY, MAIN, charters_only, 7).unwrap();
    world.notice();
    let (removed, sets) = world.revision_commit();
    assert_eq!((removed.number, removed.commit, removed.refused), (3, Some(fake::commit_bytes(charters_only)), None));
    let cleared = sets.expect("removing ways.toml clears even retained charter files");
    assert_eq!((cleared.project, cleared.revision), (PROJECT, 3));
    assert!(cleared.charters.is_empty() && cleared.composed.is_empty(), "the replacement set is empty");
    assert_eq!(test_access::core(world.root.test_engine()).project_charters(PROJECT), removed.number);
}

#[test]
fn the_root_gives_the_core_the_project_charters_run_names() {
    const GOAL: &[u8] = b".temper/charters/goal.md";
    const GOAL_WITH_RUNS: &[u8] =
        b"+++\nsettings = 'implementer'\nruns = { first = 'designer', later = 'coordinator' }\n+++\nSet the direction.\n";
    let mut world = World::new(&[(WAYS, OFFERS), (WAY, BUILD), (IMPLEMENTER, WORDS), (GOAL, GOAL_WITH_RUNS)]);
    let (row, offered) = world.revision_commit();
    let set = offered.expect("the revision gave a charter set");
    assert_eq!(
        set.charters.as_ref(),
        &[
            core::ProjectCharter {
                name: b"goal".as_slice().into(),
                settings: b"implementer".as_slice().into(),
                instructions: b"Set the direction.".as_slice().into(),
                parts: Box::new([]),
                runs: Some(RunNames { first: b"designer".as_slice().into(), later: b"coordinator".as_slice().into() }),
            },
            implementer(),
        ]
    );
    assert_eq!(test_access::core(world.root.test_engine()).project_charter_set(PROJECT, row.number), Some(&set));
    assert!(next_charter_fact(&mut world.root).is_none());
}

#[test]
fn the_root_gives_a_composed_way_charter_with_the_revision() {
    const MILESTONE: &[u8] = b".temper/ways/milestone.toml";
    const WITH_SETTINGS: &[u8] = br"headline = 'Milestone'
start = 'lead'
[tasks.lead]
executor = { agent = { instructions = ['common', 'lead'], parts = [{ on = ['first'], file = 'designer' }] }, settings = 'reviewer' }
contract = 'report'
";
    const INHERITED_SETTINGS: &[u8] = br"headline = 'Milestone'
start = 'lead'
[tasks.lead]
executor = { agent = { instructions = ['common', 'lead'], parts = [{ on = ['first'], file = 'designer' }] } }
contract = 'report'
";
    let files: &[(&[u8], &[u8])] = &[
        (WAYS, b"offer = ['milestone']"),
        (MILESTONE, WITH_SETTINGS),
        (
            b".temper/charters/common.md",
            b"+++\nsettings = 'implementer'\nruns = { first = 'designer', later = 'coordinator' }\n+++\nCommon instructions.",
        ),
        (b".temper/charters/lead.md", b"+++\nsettings = 'implementer'\n+++\nLead instructions."),
        (b".temper/charters/designer.md", b"+++\nsettings = 'reviewer'\n+++\nDesign instructions."),
    ];
    let mut world = World::with_charters(files, 4, Some(b"reviewer"));
    for (revision, settings) in [(1, b"reviewer".as_slice()), (2, b"implementer".as_slice())] {
        if revision == 2 {
            world.advance(MILESTONE, INHERITED_SETTINGS);
            world.notice();
        }
        let (row, offered) = world.revision_commit();
        assert_eq!(row.number, revision);
        assert_eq!(row.refused, None);
        let set = offered.expect("the revision gave a charter set");
        assert_eq!(test_access::core(world.root.test_engine()).project_charter_set(PROJECT, revision), Some(&set));
        assert_eq!(
            set.composed.as_ref(),
            &[ComposedCharter {
                way: b"milestone".as_slice().into(),
                recipe: b"lead".as_slice().into(),
                settings: settings.into(),
                instructions: b"Common instructions.\n\nLead instructions.".as_slice().into(),
                parts: Box::new([core::CharterPart {
                    on: jig_domain_tasks::Reasons::FIRST,
                    instructions: b"Design instructions.".as_slice().into(),
                }]),
            }]
        );
        assert!(next_charter_fact(&mut world.root).is_none());
    }
}

#[test]
fn start_backfills_an_old_revision_and_does_not_offer_it_again() {
    let limits = limits();
    let mut store = old_store(&limits, true);
    store.keep(revision(&[(IMPLEMENTER, WORDS), (WAYS, OFFERS), (WAY, BUILD)]));
    let expected = ProjectCharters {
        composed: Box::new([]),
        project: PROJECT,
        revision: 4,
        source: b"acme/shop at 1a2b3c4d5e6f".as_slice().into(),
        charters: Box::new([implementer()]),
    };
    let durable = saved_set(expected.clone()).key();
    assert!(!store.rows.contains_key(&durable));
    for _ in 0..2_u32 {
        let (mut root, _) = start(&limits, &mut store, true);
        assert_eq!(test_access::core(root.test_engine()).project_charters(PROJECT), 4);
        assert_eq!(test_access::core(root.test_engine()).project_charter_set(PROJECT, 4), Some(&expected));
        assert_eq!(store.rows.get(&durable), Some(&saved_set(expected.clone())));
        assert!(next_charter_fact(&mut root).is_none(), "a matching restored revision is not offered again");
    }
}

#[test]
fn start_does_not_backfill_a_faulted_revision_over_the_held_set() {
    let limits = limits();
    for text in [CAREFUL_WORDS, BAD_WORDS] {
        let mut store = old_store(&limits, true);
        let previous = ProjectCharters {
            composed: Box::new([]),
            project: PROJECT,
            revision: 3,
            source: REPOSITORY.into(),
            charters: Box::new([implementer()]),
        };
        store.keep(saved_set(previous.clone()));
        store.keep(revision(&[(CAREFUL, text), (IMPLEMENTER, WORDS), (WAYS, OFFERS), (WAY, BUILD)]));
        let (mut root, _) = start(&limits, &mut store, true);
        assert!(next_charter_fact(&mut root).is_none(), "the faulted revision was not offered");
        assert_eq!(test_access::core(root.test_engine()).project_charters(PROJECT), 3);
        assert_eq!(test_access::core(root.test_engine()).project_charter_set(PROJECT, 3), Some(&previous));
    }
}

#[test]
fn forge_declaration_offers_every_write_and_makes_merges_wait() {
    use jig_domain_contract::{
        effects::{
            EffectForm::{Creation, Set, Transition},
            Recovery::{Conditional, Idempotent, Unrecoverable},
        },
        resources::{ResourceKind, Rule, Taken},
    };
    const FORGE: u16 = 7;
    let declaration = temper_engine_domain::forge_declaration(FORGE, 1);
    assert_eq!(declaration.connector, jig_domain_contract::Connector(FORGE));
    assert_eq!(
        declaration.resources.as_ref(),
        &[ResourceKind { kind: 1, hold: Rule::Exclusive { taken: Taken::Waits } }]
    );
    let mut rows = List::uncapped();
    for effect in &declaration.effects {
        rows.push((effect.kind, effect.form, effect.recovery, effect.waits_for_dependencies)).unwrap();
    }
    assert_eq!(
        rows.as_slice(),
        &[
            (2, Transition, Unrecoverable, false),
            (3, Creation, Conditional, false),
            (4, Transition, Conditional, true),
            (5, Creation, Unrecoverable, false),
            (6, Set, Idempotent, false),
            (7, Creation, Unrecoverable, false),
            (8, Creation, Unrecoverable, false),
            (9, Creation, Unrecoverable, false),
            (10, Set, Idempotent, false),
            (11, Transition, Idempotent, false),
            (12, Set, Idempotent, false),
            (13, Set, Idempotent, false),
            (14, Set, Idempotent, false),
            (15, Set, Idempotent, false),
            (16, Creation, Unrecoverable, false),
            (17, Transition, Unrecoverable, false),
        ]
    );
}
