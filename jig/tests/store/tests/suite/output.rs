//! Task output through crashes, generation changes and retention (protocol/store/output.md, 8).
use jig_protocol_store::{Event, OwnerSets, Request, Undecoded, Write, logs};
use jig_store_world::{
    World,
    referee::Referee,
    root::{self, LIVE, OUTPUT_SETS},
    upgrade_fixtures,
};
use skein_lib::Token;
use std::collections::BTreeSet;

const SEED: u64 = 79_210;
const OWNER: Token = Token::new(900);
const FIRST: u64 = 3;
const BASE: OwnerSets = OwnerSets { sets: &[upgrade_fixtures::BASE.sets[0], root::OUTPUT_SET] };
const UPGRADE: OwnerSets = OwnerSets { sets: &[upgrade_fixtures::SETS.sets[0], root::OUTPUT_SET] };

fn prefix(batch: u64) -> World {
    let mut world = World::output_world(SEED, OUTPUT_SETS, false);
    if batch != 0 {
        assert_eq!(world.commit(root::output_commit(FIRST, 0, false)), Some(FIRST));
    }
    world
}

#[test]
fn output_commits_crashed_at_each_file_operation_recover_whole() {
    for batch in 0..=1 {
        let number = FIRST + batch;
        let writes = || root::output_commit(number, batch, batch != 0);
        let mut reference = prefix(batch);
        assert_eq!(reference.commit(writes()), Some(number));
        let operations = reference.operation_count();
        eprintln!("output commit {number}: {operations} file operations");
        for cut in 0..=operations {
            let mut world = prefix(batch);
            world.cut_at(cut);
            let acknowledged = world.commit(writes());
            assert!(world.reached_cut(), "output commit {number}, cut {cut} of {operations}");
            world.crash(u64::from(cut));
            let restored = world.reopen();
            Referee::check(&world.model, &restored)
                .unwrap_or_else(|error| panic!("output commit {number}, cut {cut}: {error:?}; {restored:?}"));
            if acknowledged.is_some() {
                assert_eq!(restored.last, number, "acknowledged output commit {number}, cut {cut}");
            }
        }
    }
}

fn output_path(generation: u64) -> Vec<u8> {
    let log = logs::output(LIVE).expect("output log number");
    [format!("generations/{generation}/store/").as_bytes(), &skein_kv::log_path(log)].concat()
}

fn serving(sets: OwnerSets) -> World {
    let mut world = World::output_world(SEED, sets, false);
    assert_eq!(world.commit(root::output_commit(FIRST, 0, false)), Some(FIRST));
    world
}

#[test]
fn linked_output_reads_to_each_generations_own_extent() {
    let mut world = serving(BASE);
    let old_output = world.read_output(LIVE, BTreeSet::new());
    assert_eq!(old_output.places.len(), 2);
    let old_path = output_path(1);
    let new_path = output_path(2);
    let original = world.contents()[&old_path].clone().expect("original output log");

    world.crash(SEED);
    world.owner_sets(UPGRADE);
    let upgraded = world.open_switched().expect("upgraded generation");
    assert_eq!(world.active(), b"2\n");
    assert_eq!(world.links(&old_path), 2);
    assert_eq!(world.links(&new_path), 2);
    assert_eq!(world.read_output(LIVE, BTreeSet::new()), old_output);
    assert_eq!(world.commit(root::output_commit(upgraded + 1, 1, true)), Some(upgraded + 1));
    let shared = world.contents();
    let appended = shared[&old_path].as_ref().expect("shared output log");
    assert_eq!(Some(appended), shared[&new_path].as_ref());
    assert!(appended.starts_with(&original) && appended.len() > original.len(), "new records follow the old extent");
    world.crash(SEED);
    let restored = world.reopen();
    Referee::check(&world.model, &restored).expect("new generation sees the whole append");
    assert_ne!(restored.output[&LIVE], old_output);

    // Back is only allowed before the first own commit. Select the old map
    // explicitly for this read, without removing the new tail from its log.
    world.crash(SEED);
    world.rewrite(b"active", b"1\n");
    world.owner_sets(BASE);
    world.accept_recovery(FIRST);
    let restored = world.reopen();
    assert_eq!(restored.last, FIRST);
    Referee::check(&world.model, &restored).expect("old generation sees only its prefix");
    assert_eq!(restored.output[&LIVE], old_output);
    assert_eq!(world.contents()[&old_path].as_ref(), Some(appended), "old log still has the new tail");
}

#[test]
fn back_before_the_first_own_commit_reopens_the_previous_output() {
    let mut world = serving(BASE);
    let original = world.read_output(LIVE, BTreeSet::new());
    world.crash(SEED);
    world.owner_sets(UPGRADE);
    world.open_switched().expect("upgraded generation");
    assert_eq!(world.active(), b"2\n");
    assert_eq!(world.read_output(LIVE, BTreeSet::new()), original);

    world.crash(SEED);
    let events = world.back();
    assert!(matches!(events.as_slice(), [Event::Back { to: 1, .. }]), "{events:?}");
    world.crash(SEED);
    world.owner_sets(BASE);
    world.accept_recovery(FIRST);
    let restored = world.reopen();
    assert_eq!(world.active(), b"1\n");
    assert_eq!(restored.last, FIRST);
    Referee::check(&world.model, &restored).expect("back preserved output");
    assert_eq!(restored.output[&LIVE], original);
    assert_eq!(world.links(&output_path(1)), 1);
}

#[test]
fn rehearsal_copies_output_privately_and_decodes_it() {
    let mut world = serving(OUTPUT_SETS);
    world.crash(SEED);
    let before = world.contents();
    let events = world.rehearse();
    let [Event::Rehearsing { .. }, Event::Decoded { records: 4, .. }, Event::Opened { pending: false, .. }] =
        events.as_slice()
    else {
        panic!("rehearsal decoded the four committed output records before opening: {events:?}");
    };
    let output = output_path(1);
    assert_eq!(world.scratch_contents()[&output], before[&output]);
    assert_eq!(world.scratch_links(&output), 1);
    assert_eq!(world.links(&output), 1);
    assert!(matches!(world.request(Request::Close { owner: OWNER }).as_slice(), [Event::Closed { removed: true, .. }]));
    assert!(world.scratch_contents().is_empty());
    assert_eq!(world.contents(), before);
}

#[test]
fn rehearsal_names_the_file_and_offset_of_malformed_output() {
    let mut world = serving(OUTPUT_SETS);
    let output = output_path(1);
    let offset =
        u64::try_from(world.contents()[&output].as_ref().expect("good output").len()).expect("output log size");
    world.crash(SEED);
    let id = jig_protocol_store::core_v6::VERSION;
    // The head is registered, but there is no body after it. Kv can read the frame.
    world.seed_bad_output_record(FIRST + 1, &id.to_be_bytes());
    world.crash(SEED);
    let before = world.contents();
    let events = world.rehearse();
    let [
        Event::Rehearsing { .. },
        Event::Undecodable { family, version, at: Undecoded::Frame { transcript, offset: found }, .. },
    ] = events.as_slice()
    else {
        panic!("rehearsal must stop before planning: {events:?}");
    };
    assert_eq!(family.as_ref(), "jig-store-core");
    assert_eq!(*version, u32::from(id));
    assert_eq!(transcript.as_bytes(), skein_kv::log_path(logs::output(LIVE).expect("output log number")).as_ref());
    assert_eq!(*found, offset);
    assert_eq!(world.contents(), before);
}

#[test]
fn transcript_drop_keeps_gone_output_places_until_history_is_swept() {
    let mut world = serving(OUTPUT_SETS);
    let ended = FIRST + 1;
    assert_eq!(world.commit(root::output_commit(ended, 1, true)), Some(ended));
    let dropped = ended + 1;
    assert_eq!(
        world.commit(Box::new([Write::Save(root::header(dropped)), Write::DropTranscript { task: LIVE }])),
        Some(dropped)
    );
    world.crash(SEED);
    let restored = world.reopen();
    Referee::check(&world.model, &restored).expect("output gone but both places kept");
    assert!(restored.output[&LIVE].gone);
    assert_eq!(restored.output[&LIVE].places.len(), 2);
    assert!(!world.contents().contains_key(&output_path(1)));

    // Erasure is bounded to one place per later commit; recovery requeues the rest.
    let history = dropped + 1;
    let Write::Save(attempt) = root::attempt(LIVE, 2) else { unreachable!("attempt save") };
    assert_eq!(
        world.commit(Box::new([
            Write::Save(root::header(history)),
            Write::Erase(attempt.key()),
            Write::DropHistory { task: LIVE },
        ])),
        Some(history)
    );
    assert_eq!(world.commit(Box::new([Write::Save(root::header(history + 1))])), Some(history + 1));
    world.crash(SEED);
    let restored = world.reopen();
    assert!(restored.output[&LIVE].gone);
    assert_eq!(restored.output[&LIVE].places.len(), 1, "one orphan place remains to sweep");
    assert_eq!(world.commit(Box::new([Write::Save(root::header(history + 2))])), Some(history + 2));
    world.crash(SEED);
    let restored = world.reopen();
    Referee::check(&world.model, &restored).expect("history drop swept the output places");
    assert_eq!(restored.output[&LIVE].places, [] as [jig_protocol_store::OutputProcess; 0]);
}
