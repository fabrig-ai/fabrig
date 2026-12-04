//! The switch and wires belong to the scratch; transcripts never do (protocol/store/opening-rehearsal.md, 1).
use super::*;

#[test]
fn rehearsal_turn_log_keeps_work_pending_until_decoded() {
    use crate::tests::frame_layouts::{SETS, turn};
    use jig_domain_core_vocabulary::{CoreRecord, Record};
    use jig_test_layouts::frames;

    const TURNS: u32 = 2;
    let (mut source, mut serving) = source_with_sets(false, SETS);
    let mut writes = vec![fixtures::header(2)];
    for number in 1..=TURNS {
        let frame = fixtures::window_turn(frames::TASK, frames::ATTEMPT, number, &turn(2, b""));
        writes.push(fixtures::save(Record::Core(CoreRecord::Turn(frame))));
    }
    let events = source.request(&mut serving, fixtures::commit(2, writes.into_boxed_slice()));
    let [Event::Committed { number: 2, .. }] = events.as_ref() else { panic!("source turns: {events:?}") };

    let mut disk = Disk::new(&source.items());
    let mut store = disk.store_with_chunk(CHUNK);
    store.owner_sets(SETS);
    let directory = disk.root();
    let scratch = disk.scratch_root();
    let env = fixtures::env();
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::down(
        &mut store,
        &env,
        Request::Rehearse {
            owner: Token::new(1),
            directory,
            scratch,
            installation: fixtures::INSTALLATION,
            reach: crate::Reach::Whole,
        },
        &mut above,
        &mut below,
    );
    // Deliver outstanding file terminals, but never fire on an idle boundary.
    for _ in 0_u32..16 {
        disk.drive(&mut below, |io, below| crate::up(&mut store, &env, io, &mut above, below));
        if !store.work_pending() {
            break;
        }
        crate::fire(&mut store, &env, &mut above, &mut below);
    }
    let events = fixtures::events(&mut above);
    assert!(
        events.iter().any(|event| if let Event::Decoded { records, .. } = event {
            *records == u64::from(TURNS)
        } else {
            false
        }),
        "rehearsal must decode both log frames without firing on an idle boundary: {events:?}"
    );
}

#[test]
fn rehearsal_decodes_output_at_the_binary_layout() {
    let mut source = Disk::new(&[]);
    let mut serving = crate::tests::dev_store::first_frame_commit(&mut source);
    let limits = *serving.checked().limits();
    let sets = serving.owner_sets;
    let task = fixtures::LIVE;
    let writes = Box::new([fixtures::header(2), fixtures::save(fixtures::attempt_row(task, 1))]);
    let events = source.request(&mut serving, fixtures::commit(2, writes));
    let [Event::Committed { number: 2, .. }] = events.as_ref() else { panic!("attempt commit: {events:?}") };
    let before = rehearsal_count(&mut source, &limits, sets);
    let writes = Box::new([
        fixtures::header(3),
        Write::Output { task, record: crate::tests::output::begin(0, b"binary layout") },
    ]);
    let events = source.request(&mut serving, fixtures::commit(3, writes));
    let [Event::Committed { number: 3, .. }] = events.as_ref() else { panic!("output commit: {events:?}") };
    assert_eq!(rehearsal_count(&mut source, &limits, sets), before + 1);
}

#[test]
fn rehearsal_decodes_output_at_a_kept_layout_without_frames() {
    use jig_test_layouts::layouts;
    const FAMILY: crate::KeptFamily = crate::KeptFamily {
        name: "fixture-output",
        map: crate::KeptMap::Store,
        keys: &[],
        current: layouts::OUTPUT_KEPT,
        types: &[],
        retired: &[],
        frames: None,
        output: Some(crate::Frames { root: "OutputRecord", number: 10 }),
        job_spec: None,
    };
    const JIG: crate::OwnerSet = crate::OwnerSet {
        owner: crate::Owner::Jig,
        name: jig_test_layouts::FIXTURE_JIG_OWNER,
        families: &[FAMILY],
        level: None,
        jobs: &[],
    };
    const OLD: crate::OwnerSets = crate::OwnerSets { sets: &[JIG] };
    const CURRENT: crate::OwnerSets = crate::OwnerSets {
        sets: &[crate::OwnerSet {
            families: &[crate::KeptFamily { current: layouts::OUTPUT_CURRENT, ..FAMILY }],
            ..JIG
        }],
    };
    let (mut source, mut serving) = source_with_sets(false, OLD);
    let limits = *serving.checked().limits();
    let number = crate::logs::OUTPUT_BASE;
    let end = number + (1 << 62_u32);
    let body = crate::tests::output::begin_body(6, &3_u32.to_be_bytes(), b"kept layout");
    let frame = serving.stores.store.frame(&body).expect("kept output frame");
    let not_output = serving.stores.store.frame(b"not output").expect("opaque log frame");
    let header = fixtures::header_put(fixtures::DEPLOYMENT, 2);
    let ops = Box::new([
        header,
        skein_kv::Op::Append { log: number - 1, frame: not_output.clone() },
        skein_kv::Op::Append { log: number, frame: frame.clone() },
        skein_kv::Op::Append { log: end - 1, frame },
        skein_kv::Op::Append { log: end, frame: not_output },
    ]);
    let env = crate::memory_env(limits.store);
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    let kv = &mut serving.stores.store;
    skein_kv::down(kv, &env, skein_kv::Request::Commit { owner: Token::new(1), ops }, &mut above, &mut below.store);
    for _ in 0_u32..32 {
        source.drive(&mut below, |io, below| {
            let Io::Store(arrived) = io else { panic!("kv store lane") };
            skein_kv::up(kv, &env, arrived.event, &mut above, &mut below.store);
        });
        if !above.is_empty() {
            break;
        }
        skein_kv::fire(kv, &env, &mut above, &mut below.store);
    }
    let Some(skein_kv::Event::Committed { number: 2, .. }) = above.pop() else { panic!("kept layout commit") };
    assert_eq!(rehearsal_count(&mut source, &limits, CURRENT), 2);
}

fn rehearsal_count(source: &mut Disk, limits: &crate::Limits, sets: crate::OwnerSets) -> u64 {
    let mut disk = Disk::new(&source.items());
    let mut store = disk.store_with_limits(limits);
    store.owner_sets(sets);
    let directory = disk.root();
    let scratch = disk.scratch_root();
    let events = disk.request(
        &mut store,
        Request::Rehearse {
            owner: Token::new(1),
            directory,
            scratch,
            installation: fixtures::INSTALLATION,
            reach: crate::Reach::Whole,
        },
    );
    let [Event::Rehearsing { .. }, Event::Decoded { records, .. }, rest @ ..] = events.as_ref() else {
        panic!("output decoded before planning and opening: {events:?}");
    };
    assert!(rest.iter().any(|event| if let Event::Opened { .. } = event { true } else { false }), "{rest:?}");
    *records
}

fn opened(pending: bool) -> (Disk, Store, Root, Vec<Item>) {
    let mut items = baseline_with_proof(true);
    items.push(Item::directory(b"transcripts/0000000000000000"));
    items.push(Item::file(b"transcripts/0000000000000000/0000000000000001", b"uncommitted tail"));
    let mut disk = Disk::new(&items);
    let mut store = disk.store_with_chunk(CHUNK);
    store.owner_sets(upgrade_sets(usize::from(pending)));
    assert!(store.wires(&[crate::Wire { name: "rehearsal-wire", version: 2 }]));
    let directory = disk.root();
    let scratch = disk.scratch_root();
    let events = disk.request(
        &mut store,
        Request::Rehearse {
            owner: Token::new(1),
            directory,
            scratch,
            installation: fixtures::INSTALLATION,
            reach: crate::Reach::Whole,
        },
    );
    let events = finish_empty_jobs(&mut disk, &mut store, events);
    assert!(
        events.iter().any(|event| if let Event::Opened { pending: found, .. } = event {
            *found == pending
        } else {
            false
        }),
        "{events:?}"
    );
    assert!(
        events.iter().any(|event| if let Event::Rehearsing { wires: Some(wires), .. } = event {
            wires.is_empty()
        } else {
            false
        }),
        "old wires read before the check commits: {events:?}"
    );
    if pending {
        let switched = disk.request(&mut store, Request::Switch { owner: Token::new(1) });
        let [Event::Switched { .. }] = switched.as_ref() else { panic!("{switched:?}") };
    }
    (disk, store, scratch, items)
}

#[test]
fn rehearsal_switch_and_wires_change_only_the_scratch() {
    for pending in [true, false] {
        let (mut disk, mut store, scratch, before) = opened(pending);
        let active = disk.file(
            2,
            file::Request::Load {
                owner: Token::new(77),
                root: scratch.token,
                path: Box::from(b"active".as_slice()),
                max: 32,
                no_follow: true,
            },
        );
        let file::Event::Loaded { bytes, .. } = active.event else { panic!("scratch active") };
        assert_eq!(bytes.as_ref(), if pending { b"2\n" } else { b"1\n" });
        let number = store.stores.store.last().checked_add(1).unwrap();
        let events = disk.request(&mut store, fixtures::commit(number, Box::new([Write::Wires])));
        let [Event::Committed { number: found, .. }] = events.as_ref() else { panic!("{events:?}") };
        assert_eq!(*found, number);
        let key = crate::keys::encode_own(&crate::keys::Own::Wires, store.limits.store.key).unwrap();
        let bytes = crate::open::get(&mut store, Token::new(77), key).unwrap().unwrap();
        assert_eq!(
            crate::rows::kept_wires(&bytes).unwrap().as_ref(),
            &[crate::KeptWire { name: "rehearsal-wire".into(), version: 2 }]
        );
        assert_eq!(disk.contents(), Disk::new(&before).contents(), "source active, maps and transcripts unchanged");
        let closed = disk.request(&mut store, Request::Close { owner: Token::new(1) });
        let [Event::Closed { removed: true, .. }] = closed.as_ref() else { panic!("{closed:?}") };
        assert_eq!(disk.contents(), Disk::new(&before).contents());
    }
}

#[test]
fn rehearsal_refuses_transcript_writes_and_drops_after_the_switch() {
    for pending in [true, false] {
        for write in [
            Write::DropTranscript { task: 1 },
            fixtures::save(jig_domain_core_vocabulary::Record::Core(jig_domain_core_vocabulary::CoreRecord::Turn(
                fixtures::turn(1, 7, 1, b"one"),
            ))),
        ] {
            let (mut disk, mut store, _, before) = opened(pending);
            let number = store.stores.store.last().checked_add(1).unwrap();
            let requests = disk.requests().len();
            let events = disk.request(&mut store, fixtures::commit(number, Box::new([write])));
            let [Event::Failed { why: crate::CommitFailure::Check(crate::CommitCheck::Switching), .. }] =
                events.as_ref()
            else {
                panic!("{events:?}")
            };
            assert_eq!(disk.requests().len(), requests, "refused before any file request");
            assert_eq!(disk.contents(), Disk::new(&before).contents());
            let closed = disk.request(&mut store, Request::Close { owner: Token::new(1) });
            let [Event::Closed { removed: true, .. }] = closed.as_ref() else { panic!("{closed:?}") };
        }
    }
}
