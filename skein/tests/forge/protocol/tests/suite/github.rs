use skein_forge::api::{Answer, Read, State};
use skein_forge_protocol_world::{World, fixtures};
use skein_lib::{Duration, Time};
use std::collections::BTreeSet;

fn settled(world: &mut World) {
    world.finish();
    let (calls, answers) = world.calls_and_answers();
    assert!(calls > 0);
    assert_eq!(calls, answers);
    assert_eq!(world.owner_counts(), (0, 0));
    let a = world.accounting();
    assert_eq!(a.reported, a.written, "{a:?}");
    assert_eq!(a.served + a.cut_in_head, a.written, "{a:?}");
}

fn invariants(world: &mut World) {
    settled(world);
    assert!(world.secrets_absent());
    let (keys, jwts, tokens) = world.github_credentials();
    assert!(keys > 0 && jwts > 0 && tokens > 0);
}

#[test]
fn a_github_creation_with_a_lost_answer_is_found_after_restart() {
    let mut world = fixtures::github_lost_creation(23);
    assert_eq!(world.creations(), 1);
    assert!(!world.made(1));
    assert!(world.attempt(1).is_some());
    assert_eq!(world.released_writes(), 1);
    world.restart();
    invariants(&mut world);
    assert!(world.made(1));
    assert_eq!(world.creations(), 1);
    assert_eq!(world.discarded(), 1);
}

#[test]
fn github_listings_follow_another_partys_changes_across_pages() {
    let mut world = World::github(5, 0);
    world.run_for(Duration::from_secs(1));
    let a = world.person_issue(b"A");
    let b = world.person_issue(b"B");
    let c = world.person_issue(b"C");
    world.person_edit(b, b"B2");
    world.person_close(c);
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    let mut page = 1;
    loop {
        let Answer::Items { items, more, .. } =
            world.read(Read::Items { single: false, since: Time::ZERO, page, kind: None }).expect("listing")
        else {
            panic!("items")
        };
        for item in items {
            assert!(seen.insert(item.number));
            rows.push((item.number, item.title, item.state == State::Open));
        }
        if !more {
            break;
        }
        page += 1;
    }
    assert!(page > 1);
    rows.sort_by_key(|row| row.0);
    assert_eq!(rows, world.snapshot());
    assert_eq!(
        rows,
        vec![
            (a, Box::from(b"A".as_slice()), true),
            (b, Box::from(b"B2".as_slice()), true),
            (c, Box::from(b"C".as_slice()), false)
        ]
    );
    fixtures::github_close(&mut world, a);
    invariants(&mut world);
}

#[test]
fn github_delivery_log_reaches_owner_before_client_polling() {
    use skein_forge_client::{Event, Resource, Watch, What};
    use skein_forge_kit::joint::REPO;
    use skein_lib::Token;

    // Baseline after the fake's 2.2-second visibility delay.
    const LOG_CHANGE: Duration = Duration::from_secs(4);
    const KEEP_READ: Duration = Duration::from_millis(100);
    // Visibility (2.2s), the log poll (1s) and the client's hinted delay (1s)
    // fit in 4.5s. Short turns route the hint while its read can still finish.
    const HINT_TURNS: u64 = 45;
    const TURN: Duration = Duration::from_millis(100);

    let mut world = World::github_with_log_poll(7, 0, Duration::from_secs(1));
    world.run_for(Duration::from_secs(1));
    let number = world.person_issue(b"before");
    world.run_for(LOG_CHANGE);
    let resource = Resource { repository: REPO, what: What::Issue(number) };
    world.event(Event::Keep {
        owner: Token::new(1),
        watches: Box::new([Watch { resource: resource.clone(), participating: false }]),
    });
    world.run_for(KEEP_READ);
    let Some(Answer::Item { item, .. }) = world.changed(&resource) else { panic!("kept issue read") };
    assert_eq!(item.title.as_ref(), b"before");
    let before = world.hints();
    world.person_edit(number, b"after");
    assert!(KEEP_READ.saturating_add(TURN.saturating_mul(HINT_TURNS)) < fixtures::LIMITS.poll);
    for _ in 0..HINT_TURNS {
        world.run_for(TURN);
    }
    let Some(Answer::Item { item, .. }) = world.changed(&resource) else { panic!("hinted issue read") };
    assert_eq!(world.hints(), before + 1, "log delivery reached the client");
    assert_eq!(item.title.as_ref(), b"after");
    world.event(Event::Keep { owner: Token::new(1), watches: Box::from([]) });
    invariants(&mut world);
}

#[test]
fn github_watched_absent_branch_resolves_repository_once() {
    use skein_forge_client::{Event, Resource, Watch, What};
    use skein_forge_kit::joint::REPO;
    use skein_lib::Token;

    let mut world = World::github(71, 0);
    let branch = b"never-pushed";
    // The repository watch keeps its row without a listing before the branch joins.
    world.event(Event::Keep {
        owner: Token::new(1),
        watches: Box::new([Watch {
            resource: Resource { repository: REPO, what: What::Repository },
            participating: false,
        }]),
    });
    world.run_for(Duration::from_secs(1));
    world.event(Event::Keep {
        owner: Token::new(1),
        watches: Box::new([Watch {
            resource: Resource { repository: REPO, what: What::Branch(Box::from(branch.as_slice())) },
            participating: false,
        }]),
    });
    // Three slow rests cover stable absence with no repository listing.
    world.run_for(fixtures::LIMITS.slow.saturating_mul(3).saturating_add(Duration::from_secs(2)));
    world.event(Event::Keep { owner: Token::new(2), watches: Box::new([]) });
    invariants(&mut world);
    assert_eq!(world.github_branch_reads(branch), 4);
    assert_eq!(world.github_repository_reads(), 1);
}

#[test]
fn github_reads_a_commit_tree_then_pages_its_directory() {
    use skein_fake_forge_domain::{api as raw, blob_id};
    use skein_forge::api::TreeEntryKind;

    let paths = [
        b"docs/src.rs".as_slice(),
        b"docs/src/lib.rs",
        b"docs/w.md",
        b"docs/x.md",
        b"docs/y.md",
        b"docs/z0.md",
        b"docs/z1.md",
        b"docs/z2.md",
        b"docs/z3.md",
    ];
    let mut world = World::github_tree(
        31,
        Box::new(paths.map(|path| raw::File { path: Box::from(path), content: Box::from(path) })),
    );
    let Answer::Commit(head) = world.read(Read::Branch { branch: Box::from(b"main".as_slice()) }).expect("main") else {
        panic!("branch head");
    };
    let before = world.accounting();
    let Answer::Tree { entries, more } = world.read(Read::Tree { object: head, page: 1 }).expect("root tree") else {
        panic!("root tree answer");
    };
    let [directory] = entries.as_ref() else { panic!("one immediate directory") };
    assert!(!more);
    assert_eq!(
        (directory.name.as_ref(), directory.kind, directory.mode),
        (b"docs".as_slice(), TreeEntryKind::Tree, 0o040_000)
    );
    let object = directory.object;
    for (page, names, more) in [
        (1, [b"src.rs".as_slice(), b"src", b"w.md", b"x.md", b"y.md", b"z0.md", b"z1.md", b"z2.md"].as_slice(), true),
        (2, [b"z3.md".as_slice()].as_slice(), false),
        (3, [].as_slice(), false),
    ] {
        let Answer::Tree { entries, more: actual } = world.read(Read::Tree { object, page }).expect("directory page")
        else {
            panic!("directory tree answer")
        };
        assert_eq!(entries.iter().map(|entry| entry.name.as_ref()).collect::<Vec<_>>(), names);
        assert_eq!(actual, more);
        if page == 2 {
            let [last] = entries.as_ref() else { panic!("last blob") };
            assert_eq!(last.kind, TreeEntryKind::Blob);
            assert_eq!(&last.object[..20], &blob_id(b"docs/z3.md"));
        }
    }
    let after = world.accounting();
    assert_eq!(after.reported - before.reported, 4, "each page rereads the tree in one exchange");
    assert_eq!(after.served - before.served, 4);
    settled(&mut world);
}

fn conflicting_pull(world: &mut World) -> (u64, skein_forge::api::Commit) {
    use skein_fake_forge_domain::api as raw;
    let raw::Answer::Commit(parent) =
        world.direct(raw::Op::Read(raw::Read::Branch { branch: Box::from(b"main".as_slice()) })).expect("initial base")
    else {
        panic!("initial base")
    };
    let commit = world.prepare_commit(
        parent,
        Box::new([raw::File { path: Box::from(b"one".as_slice()), content: Box::from(b"head".as_slice()) }]),
        b"feature",
    );
    world
        .direct(raw::Op::Git(raw::Git::Push { branch: Box::from(b"feature".as_slice()), commit, expected: None }))
        .expect("feature branch");
    let raw::Answer::Created(number) = world
        .direct(raw::Op::Write(raw::Write::OpenPull {
            title: Box::from(b"feature".as_slice()),
            body: Box::from(b"body".as_slice()),
            head: Box::from(b"feature".as_slice()),
            base: Box::from(b"main".as_slice()),
            opens_empty: true,
        }))
        .expect("pull")
    else {
        panic!("pull number")
    };
    let base = world
        .tree(Box::new([raw::File { path: Box::from(b"one".as_slice()), content: Box::from(b"base".as_slice()) }]));
    let Answer::Commit(head) =
        world.read(Read::Branch { branch: Box::from(b"feature".as_slice()) }).expect("feature head")
    else {
        panic!("head")
    };
    assert_ne!(base, head);
    (number, head)
}

#[test]
fn github_ambiguous_update_conflict_reaches_the_owner_on_both_attempts() {
    use skein_forge::api::{Error, UpdateStyle, Write};
    use skein_forge_client::Outcome;
    let mut world = World::github_ambiguous_updates(71);
    world.run_for(Duration::from_secs(1));
    let (number, head) = conflicting_pull(&mut world);
    for _attempt in 0..2 {
        assert_eq!(world.write(Write::Update { number, style: UpdateStyle::Merge }), Outcome::Failed(Error::Conflict));
        let Answer::Pull(pull) = world.read(Read::Pull { number, ci: false }).expect("unchanged head") else {
            panic!("pull")
        };
        assert_eq!(pull.commit, head);
    }
    invariants(&mut world);
}
