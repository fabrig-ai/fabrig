//! The base's process and disk boundary (temper/docs/design/protocol/git-bases.md, sections 1–6).
use skein_io::kernel::Error;
use skein_lib::Token;
use std::collections::BTreeMap;
use temper_worker_domain_checkout::{bases, git};
use temper_worker_protocol_git_world::{
    fixtures::{self, ONE, SEED, TWO},
    io::{Invocation, Node, Script},
    referee::Expected,
    world::{Outcome, Scenario, Stop, World},
};

const REMOTE: &[u8] = b"https://forge.example/repo";
// The first eight bytes of SHA-256 of REMOTE, big-endian.
const BASE: Token = Token::new(14_433_024_953_363_751_130);
const HEX_ONE: &[u8] = b"0000000000000000000000000000000000000001";
const HEX_TWO: &[u8] = b"0000000000000000000000000000000000000002";
const ZERO: &[u8] = b"0000000000000000000000000000000000000000";
const WHEN: u64 = 123;
const CP: &[u8] = b"/bin/cp";
const CP_FAILURE: &[u8] = b"cp: Operation not supported";
const WORK: &[u8] = b"workspaces/7/specimen";
const GITDIR: &[u8] = b"gitdirs/7/specimen";
const WORKER_HEAD: &[u8] = b"gitdirs/7/specimen/HEAD";
const VIEW_HEAD: &[u8] = b"workspaces/7/specimen/.git/HEAD";
const VIEW_INDEX: &[u8] = b"workspaces/7/specimen/.git/index";

type Tree = BTreeMap<Vec<u8>, Node>;

fn path(parent: &str, suffix: &str) -> Vec<u8> {
    format!("{parent}/{}{suffix}", BASE.raw()).into_bytes()
}

fn mark(head: &[u8], when: u64) -> Vec<u8> {
    [b"temper-base 1\n", REMOTE, b"\n", head, b"\n", when.to_string().as_bytes(), b"\n"].concat()
}

fn file(bytes: &[u8]) -> Node {
    Node::File(bytes.into())
}

fn expect_file(tree: &Tree, name: &[u8], expected: &[u8]) {
    let Some(Node::File(bytes)) = tree.get(name) else { panic!("missing file {name:?}") };
    assert_eq!(bytes.as_ref(), expected, "file {name:?}");
}

fn rooted() -> Tree {
    [(b"stores".to_vec(), Node::Directory), (path("stores", ""), Node::Directory)].into()
}

fn held_base(parent: &str, hex: &[u8], when: u64) -> Tree {
    [
        (parent.as_bytes().to_vec(), Node::Directory),
        (path(parent, ""), Node::Directory),
        (path(parent, "/git"), Node::Directory),
        (path(parent, "/tree"), Node::Directory),
        (path(parent, "/head"), file(&mark(hex, when))),
        (path(parent, "/git/HEAD"), file(&[hex, b"\n"].concat())),
        (path(parent, "/tree/output"), file(hex)),
    ]
    .into()
}

fn start(tree: Tree) -> World {
    World::new(SEED, tree)
}

fn scenario(
    operation: bases::Operation,
    invocations: impl IntoIterator<Item = Invocation>,
    expected: Expected,
) -> Scenario {
    let op = git::Op::Base { at: bases::Place { base: BASE, git: None }, operation: Box::new(operation) };
    git_scenario(op, invocations, expected)
}

fn git_scenario(op: git::Op, invocations: impl IntoIterator<Item = Invocation>, expected: Expected) -> Scenario {
    Scenario {
        identity: op.is_remote(),
        op,
        script: Script { invocations: invocations.into_iter().collect(), ..Script::default() },
        expected,
        stop: Stop::None,
        files: Tree::new(),
    }
}

fn run(world: &mut World, scenario: &Scenario) -> Outcome {
    let descriptors = world.below.open_files();
    let outcome = world.run(scenario).expect("git world settles");
    assert!(world.below.script.invocations.is_empty(), "all scripted commands ran");
    assert_eq!(world.below.open_files(), descriptors, "no operation descriptor remains open");
    outcome
}

fn success() -> Expected {
    Expected::done(git::Done::Succeeded)
}

fn git(word: &[u8], stdout: &[u8]) -> Invocation {
    Invocation::scripted(word, 0, stdout, b"")
}

fn args(world: &World, index: usize) -> Vec<&[u8]> {
    world.below.arguments[index].iter().map(AsRef::as_ref).collect()
}

fn expect_headers(world: &World, expected: &[bool]) {
    let envs = world.below.environments.as_ref().expect("environment captured");
    let headers: Vec<_> =
        envs.iter().map(|env| env.iter().any(|entry| entry.as_ref() == b"GIT_CONFIG_KEY_0=http.extraHeader")).collect();
    assert_eq!(headers, expected);
}

fn option(prefix: &[u8], path: &[u8]) -> Vec<u8> {
    [prefix, path].concat()
}

#[test]
fn base_look_pins_the_head_in_the_store_before_it_reads_the_hook() {
    let store = option(b"--git-dir=", &path("stores", ""));
    let reference = format!("refs/temper/bases/{}", BASE.raw());
    let refspec = [b"+", HEX_ONE, b":", reference.as_bytes()].concat();
    let porcelain = [b"* ", ZERO, b" ", HEX_ONE, b" ", reference.as_bytes(), b"\n"].concat();
    let entry = [b"120000 blob ", HEX_TWO, b"\t.temper/hooks/warm\0"].concat();
    let mut world = start(rooted());
    world.below.environments = Some(Vec::new());
    for (stdout, hook) in [(entry.as_slice(), true), (b"", false)] {
        run(
            &mut world,
            &scenario(
                bases::Operation::Look { remote: REMOTE.into(), head: ONE, identity: 1, account: None },
                [git(b"fetch", &porcelain), git(b"ls-tree", stdout)],
                Expected::done(git::Done::Base(bases::Done::Looked { hook })),
            ),
        );
        assert!(args(&world, 0).ends_with(&[
            &store,
            b"fetch",
            b"--porcelain",
            b"--verbose",
            b"--filter=blob:none",
            b"--no-tags",
            b"--no-write-fetch-head",
            b"--no-recurse-submodules",
            b"--",
            REMOTE,
            &refspec,
        ]));
        assert!(args(&world, 1).ends_with(&[&store, b"ls-tree", b"-z", HEX_ONE, b"--", b".temper/hooks/warm"]));
        expect_headers(&world, &[true, false]);
    }
    world.shutdown();
}

#[test]
fn base_make_builds_private_staging_and_view_then_checkout_refreshes_the_view() {
    let mut world = start(rooted());
    let mut make = scenario(
        bases::Operation::Make { remote: REMOTE.into() },
        [git(b"rev-parse", b"sha1\n"), git(b"init", b""), git(b"remote", b""), git(b"init", b"")],
        success(),
    );
    make.files.insert(path("warming", ""), Node::Directory);
    make.files.insert(path("warming", "/stale"), file(b"interrupted"));
    let prepared = run(&mut world, &make);
    let dir = option(b"--git-dir=", &path("warming", "/git"));
    let tree = option(b"--work-tree=", &path("warming", "/tree"));
    assert!(args(&world, 0).ends_with(&[
        &option(b"--git-dir=", &path("stores", "")),
        b"rev-parse",
        b"--show-object-format"
    ]));
    assert!(args(&world, 1).ends_with(&[
        b"init",
        b"--quiet",
        b"--bare",
        b"--object-format=sha1",
        b"--",
        &path("warming", "/git")
    ]));
    assert!(args(&world, 2).ends_with(&[&dir, b"remote", b"add", b"origin", b"--", REMOTE]));
    assert!(args(&world, 3).ends_with(&[
        b"init",
        b"--quiet",
        b"--object-format=sha1",
        b"--",
        &path("warming", "/tree")
    ]));
    assert!(matches!(prepared.tree.get(&path("warming", "/home")), Some(Node::Directory)));
    assert!(!prepared.tree.contains_key(&path("warming", "/stale")));
    let store_objects = format!("../../../../stores/{}/objects\n", BASE.raw());
    expect_file(&prepared.tree, &path("warming", "/git/objects/info/alternates"), store_objects.as_bytes());
    expect_file(&prepared.tree, &path("warming", "/tree/.git/objects/info/alternates"), b"../../../git/objects\n");

    world.below.environments = Some(Vec::new());
    let mut checkout = scenario(
        bases::Operation::CheckOut { head: ONE, identity: 1, account: None },
        [git(b"update-ref", b""), git(b"checkout", b""), git(b"clean", b"")],
        success(),
    );
    let head_line = [HEX_ONE, b"\n"].concat();
    checkout.files.insert(path("warming", "/git/HEAD"), file(&head_line));
    checkout.files.insert(path("warming", "/git/index"), file(b"checked out index"));
    let checked = run(&mut world, &checkout);
    assert!(args(&world, 0).ends_with(&[&dir, &tree, b"update-ref", b"refs/temper/fetched", HEX_ONE]));
    assert!(args(&world, 1).ends_with(&[
        b"-c",
        b"core.checkStat=minimal",
        b"-c",
        b"core.trustctime=false",
        b"-c",
        b"remote.origin.promisor=true",
        &dir,
        &tree,
        b"checkout",
        b"--force",
        b"--detach",
        HEX_ONE,
    ]));
    assert!(args(&world, 2).ends_with(&[&dir, &tree, b"clean", b"-ffdq"]));
    expect_headers(&world, &[false, true, false]);
    expect_file(&checked.tree, &path("warming", "/tree/.git/HEAD"), &head_line);
    expect_file(&checked.tree, &path("warming", "/tree/.git/index"), b"checked out index");
    world.shutdown();
}

#[test]
fn base_contents_send_only_missing_blob_ids_to_origin_and_do_not_rewrite_the_view() {
    let listing = [HEX_ONE, b"\n?", HEX_TWO, b"\n"].concat();
    let mut contents = scenario(
        bases::Operation::Contents { head: ONE, identity: 1, account: None },
        [git(b"rev-list", &listing), git(b"fetch", b"")],
        success(),
    );
    contents.script.read_stdin_to_end = true;
    contents.files = held_base("warming", HEX_ONE, WHEN);
    contents.files.insert(path("warming", "/tree/.git"), Node::Directory);
    contents.files.insert(path("warming", "/tree/.git/index"), file(b"view stays"));
    contents.files.insert(path("warming", "/git/index"), file(b"worker's index"));
    let mut world = start(rooted());
    world.below.environments = Some(Vec::new());
    let outcome = run(&mut world, &contents);
    let dir = option(b"--git-dir=", &path("warming", "/git"));
    let tree = option(b"--work-tree=", &path("warming", "/tree"));
    assert!(args(&world, 0).ends_with(&[
        &dir,
        &tree,
        b"rev-list",
        b"--objects",
        b"--no-object-names",
        b"--missing=print",
        &[HEX_ONE, b"^{tree}"].concat(),
        b"--",
    ]));
    assert!(args(&world, 1).ends_with(&[
        b"-c",
        b"remote.origin.promisor=true",
        &dir,
        &tree,
        b"-c",
        b"fetch.negotiationAlgorithm=noop",
        b"fetch",
        b"origin",
        b"--filter=blob:none",
        b"--stdin",
        b"--no-tags",
        b"--no-write-fetch-head",
        b"--no-recurse-submodules",
    ]));
    assert_eq!(world.below.messages, [Vec::new(), [HEX_TWO, b"\n"].concat()]);
    expect_headers(&world, &[false, true]);
    expect_file(&outcome.tree, &path("warming", "/tree/.git/index"), b"view stays");
    world.shutdown();
}

#[test]
fn base_check_returns_bounded_changes_and_refreshes_the_view_even_when_dirty() {
    let files = [b"one".as_slice(), b"two", b"three", b"four"].map(Box::from);
    let mut check = scenario(
        bases::Operation::Check { head: TWO },
        [
            Invocation::scripted(b"update-index", 1, b"one: needs update\n", b""),
            git(b"diff-index", b"one\0two\0three\0four\0five\0"),
        ],
        Expected::done(git::Done::Base(bases::Done::Checked { files: Box::new(files), cut: true })),
    );
    check.files = held_base("warming", HEX_TWO, WHEN);
    check.files.insert(path("warming", "/tree/.git"), Node::Directory);
    check.files.insert(path("warming", "/tree/.git/index"), file(b"index before refresh"));
    check.files.insert(path("warming", "/git/index"), file(b"refreshed index"));
    let mut world = start(rooted());
    let outcome = run(&mut world, &check);
    let dir = option(b"--git-dir=", &path("warming", "/git"));
    let tree = option(b"--work-tree=", &path("warming", "/tree"));
    assert!(args(&world, 0).ends_with(&[&dir, &tree, b"update-index", b"-q", b"--refresh"]));
    assert!(!args(&world, 0).contains(&b"core.checkStat=minimal".as_slice()));
    assert!(!args(&world, 0).contains(&b"core.trustctime=false".as_slice()));
    assert!(args(&world, 1).ends_with(&[
        &dir,
        &tree,
        b"diff-index",
        b"-z",
        b"--name-only",
        b"--no-renames",
        HEX_TWO,
        b"--"
    ]));
    expect_file(&outcome.tree, &path("warming", "/tree/.git/index"), b"refreshed index");
    world.shutdown();
}

#[test]
fn base_pack_finishes_the_store_before_counting_and_packing_staging() {
    let mut world = start(rooted());
    let store = option(b"--git-dir=", &path("stores", ""));
    let staging = option(b"--git-dir=", &path("warming", "/git"));
    for (by_store, start) in [(true, 0), (false, 1)] {
        let scripts = [b"packs: 51\n".as_slice(), b"packs: 52\n"];
        run(
            &mut world,
            &scenario(
                bases::Operation::Pack { store: by_store },
                scripts[start..].iter().flat_map(|count| [git(b"count-objects", count), git(b"repack", b"")]),
                success(),
            ),
        );
        for (pair, dir) in [&store, &staging][start..].iter().enumerate() {
            assert!(args(&world, pair * 2).ends_with(&[dir.as_slice(), b"count-objects", b"-v"]));
            assert!(args(&world, pair * 2 + 1).ends_with(&[
                b"-c",
                b"remote.origin.promisor=true",
                dir.as_slice(),
                b"repack",
                b"-A",
                b"-d",
                b"-l",
                b"-q",
                b"--no-write-bitmap-index",
            ]));
        }
    }
    world.shutdown();
}

fn startup_with_cp(tree: Tree, exit: u8, stderr: &[u8]) -> World {
    let settings = temper_worker_protocol_git::Settings { cp: Some(CP.into()), ..fixtures::settings() };
    let probe =
        Invocation::cp(CP, &[b"--reflink=always", b"--", b"warming/probe", b"warming/probe-clone"], exit, stderr);
    let script = Script { invocations: [Invocation::captured("version"), probe].into(), ..Script::default() };
    World::with_startup(SEED, tree, settings, script)
}

fn copy(by: bases::Copies, flag: &[u8], exit: u8, expected: Expected) -> Scenario {
    let mut copy = scenario(
        bases::Operation::Copy { by },
        [Invocation::cp(CP, &[b"-a", flag, b"--", &path("bases", ""), &path("warming", "")], exit, CP_FAILURE)],
        expected,
    );
    copy.files.insert(path("warming", ""), Node::Directory);
    copy.files.insert(path("warming", "/stale"), file(b"interrupted copy"));
    copy
}

#[test]
fn base_probe_selects_both_copy_modes_and_copy_never_falls_back() {
    for (exit, by, flag, why) in [
        (0, bases::Copies::Clone, b"--reflink=always".as_slice(), None),
        (1, bases::Copies::Bytes, b"--reflink=never".as_slice(), Some(CP_FAILURE)),
    ] {
        let mut disk = rooted();
        disk.extend(held_base("bases", HEX_ONE, WHEN));
        let stderr = [b"cp diagnostics\n", CP_FAILURE, b"\n"].concat();
        let mut world = startup_with_cp(disk, exit, &stderr);
        assert_eq!(world.component.copies(), by);
        assert_eq!(world.component.copies_why(), why);
        world.below.environments = Some(Vec::new());
        let copied = run(&mut world, &copy(by, flag, 0, success()));
        expect_headers(&world, &[false]);
        expect_file(&copied.tree, &path("warming", "/tree/output"), HEX_ONE);
        expect_file(&copied.tree, &path("bases", "/tree/output"), HEX_ONE);
        assert!(!copied.tree.contains_key(&path("warming", "/stale")));
        let failed = run(&mut world, &copy(by, flag, 1, Expected::fault(git::Fault::Broken)));
        let [(_, git::Done::FailedWithOutput { diagnostic, .. })] = failed.terminals.as_slice() else {
            panic!("copy failure with output")
        };
        assert_eq!(diagnostic.command(), Some(b"cp".as_slice()));
        assert_eq!(diagnostic.output(), CP_FAILURE);
        assert_eq!(failed.spawns, 1, "no retry with another flag");
        expect_file(&failed.tree, &path("bases", "/tree/output"), HEX_ONE);
        assert!(!failed.tree.contains_key(&path("warming", "")));
        world.shutdown();
    }
}

#[test]
fn base_copy_without_cp_returns_a_diagnostic_without_spawning_git() {
    let mut world = start(rooted());
    assert_eq!(world.component.copies(), bases::Copies::Bytes);
    let why = Some(b"no cp on this machine".as_slice());
    assert_eq!(world.component.copies_why(), why);
    let outcome = run(
        &mut world,
        &scenario(bases::Operation::Copy { by: bases::Copies::Bytes }, [], Expected::fault(git::Fault::Broken)),
    );
    let [(_, git::Done::FailedWithOutput { diagnostic, .. })] = outcome.terminals.as_slice() else {
        panic!("copy failure with output")
    };
    assert_eq!(diagnostic.command(), Some(b"cp".as_slice()));
    assert_eq!(Some(diagnostic.output()), why);
    assert_eq!(outcome.spawns, 0);
    world.shutdown();
}

fn workspace() -> git::Place {
    git::Place { workspace: Token::new(7), repository: b"specimen".as_slice().into(), git: None }
}

const COPIED_OBJECTS: &[(&str, &[u8])] = &[
    ("/objects/pack/pack-a.pack", b"pack"),
    ("/objects/pack/pack-a.idx", b"pack index"),
    ("/objects/pack/pack-a.promisor", b""),
    ("/objects/01/loose", b"loose object"),
];
const BASE_INDEX: &[u8] = b"copied index";

fn copy_base_disk() -> Tree {
    let mut disk = rooted();
    disk.extend(held_base("bases", HEX_ONE, WHEN));
    for directory in ["/tree/.git", "/git/objects", "/git/objects/01", "/git/objects/info", "/git/objects/pack"] {
        disk.insert(path("bases", directory), Node::Directory);
    }
    disk.insert(path("bases", "/tree/.git/config"), file(b"warm hook config"));
    disk.insert(path("bases", "/git/index"), file(BASE_INDEX));
    disk.insert(path("bases", "/git/objects/info/alternates"), file(b"../../../../stores/obsolete-store/objects\n"));
    for (name, bytes) in COPIED_OBJECTS {
        disk.insert(path("bases", &format!("/git{name}")), file(bytes));
    }
    for directory in [b"workspaces/7".as_slice(), WORK, b"gitdirs/7", GITDIR] {
        disk.insert(directory.to_vec(), Node::Directory);
    }
    disk.insert(b"workspaces/7/specimen/stale".to_vec(), file(b"previous tree"));
    disk.insert(b"gitdirs/7/specimen/stale".to_vec(), file(b"previous git directory"));
    disk
}

#[test]
fn copy_base_installs_the_tree_and_objects_before_detaching_head_and_building_the_view() {
    let mut world = startup_with_cp(copy_base_disk(), 0, b"");
    world.below.environments = Some(Vec::new());
    let flag = b"--reflink=always";
    let head = [HEX_ONE, b"\n"].concat();
    let scenario = git_scenario(
        git::Op::CopyBase { at: workspace(), remote: REMOTE.into(), store: BASE, head: ONE, by: bases::Copies::Clone },
        [
            Invocation::cp(CP, &[b"-a", flag, b"--", &path("bases", "/tree"), WORK], 0, b""),
            git(b"rev-parse", b"sha1\n"),
            git(b"init", b""),
            Invocation::cp(
                CP,
                &[b"-a", flag, b"--", &path("bases", "/git/index"), &path("bases", "/git/objects"), GITDIR],
                0,
                b"",
            ),
            git(b"remote", b""),
            git(b"update-ref", b"").writing(WORKER_HEAD, &head),
            git(b"init", b""),
        ],
        success(),
    );
    let copied = run(&mut world, &scenario);
    assert!(args(&world, 5).ends_with(&[b"update-ref", b"--no-deref", b"HEAD", HEX_ONE]));
    expect_headers(&world, &[false; 7]);
    expect_file(&copied.tree, b"workspaces/7/specimen/output", HEX_ONE);
    expect_file(&copied.tree, WORKER_HEAD, &head);
    expect_file(&copied.tree, fixtures::WORKER_INDEX, BASE_INDEX);
    expect_file(&copied.tree, VIEW_HEAD, &head);
    expect_file(&copied.tree, VIEW_INDEX, BASE_INDEX);
    for (name, bytes) in COPIED_OBJECTS {
        expect_file(&copied.tree, &option(GITDIR, name.as_bytes()), bytes);
    }
    let alternate = format!("../../../../stores/{}/objects\n", BASE.raw());
    expect_file(&copied.tree, b"gitdirs/7/specimen/objects/info/alternates", alternate.as_bytes());
    expect_file(
        &copied.tree,
        b"workspaces/7/specimen/.git/objects/info/alternates",
        b"../../../../../gitdirs/7/specimen/objects\n",
    );
    for stale in
        [b"workspaces/7/specimen/stale".as_slice(), b"gitdirs/7/specimen/stale", b"workspaces/7/specimen/.git/config"]
    {
        assert!(!copied.tree.contains_key(stale), "set aside {stale:?}");
    }
    world.shutdown();
}

#[test]
fn copied_index_checkout_cleans_then_refreshes_before_publishing_the_view() {
    let head = [HEX_TWO, b"\n"].concat();
    let refreshed_index = b"index with refreshed stat";
    let mut checkout = git_scenario(
        git::Op::CheckOut {
            at: workspace(),
            commit: TWO,
            clean: true,
            keep_ignored: true,
            copied_index: true,
            identity: 1,
            account: None,
        },
        [
            git(b"checkout", b"").writing(WORKER_HEAD, &head),
            git(b"clean", b""),
            git(b"update-index", b"").writing(fixtures::WORKER_INDEX, refreshed_index),
        ],
        success(),
    );
    checkout.files = [
        (b"workspaces/7".to_vec(), Node::Directory),
        (WORK.to_vec(), Node::Directory),
        (b"gitdirs/7".to_vec(), Node::Directory),
        (GITDIR.to_vec(), Node::Directory),
        (b"workspaces/7/specimen/.git".to_vec(), Node::Directory),
        (WORKER_HEAD.to_vec(), file(&[HEX_ONE, b"\n"].concat())),
        (fixtures::WORKER_INDEX.to_vec(), file(BASE_INDEX)),
        (VIEW_INDEX.to_vec(), file(BASE_INDEX)),
    ]
    .into();
    let mut world = start(rooted());
    world.below.environments = Some(Vec::new());
    let checked = run(&mut world, &checkout);
    let checkout = args(&world, 0);
    let clean = args(&world, 1);
    let refresh = args(&world, 2);
    assert!(clean.ends_with(&[b"clean", b"-ffdq"]));
    assert!(refresh.ends_with(&[b"update-index", b"-q", b"--refresh"]));
    for flag in [b"core.checkStat=minimal".as_slice(), b"core.trustctime=false"] {
        assert!(checkout.contains(&flag) && !clean.contains(&flag) && !refresh.contains(&flag));
    }
    expect_headers(&world, &[true, false, false]);
    expect_file(&checked.tree, VIEW_HEAD, &head);
    expect_file(&checked.tree, VIEW_INDEX, refreshed_index);
    world.shutdown();
}

fn place() -> bases::Operation {
    bases::Operation::Place { remote: REMOTE.into(), head: TWO, when: WHEN }
}

#[test]
fn base_place_round_trips_through_restart_and_restart_rejects_bad_and_partial_bases() {
    let mut disk = rooted();
    disk.extend(held_base("bases", HEX_ONE, WHEN - 1));
    let mut world = start(disk);
    let mut place = scenario(place(), [], success());
    place.files = held_base("warming", HEX_TWO, WHEN - 1);
    let placed = run(&mut world, &place);
    expect_file(&placed.tree, &path("bases", "/head"), &mark(HEX_TWO, WHEN));
    expect_file(&placed.tree, &path("bases", "/tree/output"), HEX_TWO);
    assert!(!placed.tree.contains_key(&path("warming", "")));
    assert!(world.below.trash().is_empty(), "the replaced base is swept");
    world.shutdown();

    let mut disk = placed.tree;
    disk.extend(held_base("warming", HEX_ONE, WHEN - 1));
    disk.insert(b"bases/9".to_vec(), Node::Directory);
    disk.insert(b"bases/9/head".to_vec(), file(b"bad head\n"));
    let mut restarted = start(disk);
    assert_eq!(
        restarted.component.take_bases().as_ref(),
        &[bases::Kept { remote: REMOTE.into(), head: TWO, when: WHEN }]
    );
    assert!(restarted.component.take_bases().is_empty(), "startup bases are taken once");
    expect_file(&restarted.below.tree, &path("bases", "/tree/output"), HEX_TWO);
    assert!(!restarted.below.tree.contains_key(b"bases/9".as_slice()));
    assert!(!restarted.below.tree.contains_key(&path("warming", "")));
    assert!(restarted.below.trash().is_empty(), "invalid and interrupted bases are swept");
    restarted.shutdown();
}

#[test]
fn base_place_leaves_the_current_base_in_place_if_writing_the_new_head_fails() {
    let mut disk = rooted();
    disk.extend(held_base("bases", HEX_ONE, WHEN - 1));
    let mut world = start(disk);
    let mut place = scenario(place(), [], Expected::fault(git::Fault::Broken));
    place.files = held_base("warming", HEX_TWO, WHEN - 1);
    // Open staging, remove the old mark, create the new mark, then write.
    place.script.file_failure = Some((4, Error::NoSpace));
    let failed = run(&mut world, &place);
    expect_file(&failed.tree, &path("bases", "/head"), &mark(HEX_ONE, WHEN - 1));
    expect_file(&failed.tree, &path("bases", "/tree/output"), HEX_ONE);
    expect_file(&failed.tree, &path("warming", "/tree/output"), HEX_TWO);
    assert_eq!(world.below.trash(), Vec::<Vec<u8>>::new());
    world.shutdown();
}

#[test]
fn base_discard_sweeps_staging_and_retire_sweeps_both_base_trees() {
    let mut disk = rooted();
    disk.extend(held_base("bases", HEX_ONE, WHEN));
    let mut world = start(disk);
    let mut discard = scenario(bases::Operation::Discard, [], success());
    discard.files = held_base("warming", HEX_TWO, WHEN);
    let discarded = run(&mut world, &discard);
    expect_file(&discarded.tree, &path("bases", "/head"), &mark(HEX_ONE, WHEN));
    assert!(!discarded.tree.contains_key(&path("warming", "")));
    assert!(world.below.trash().is_empty(), "discard woke the sweep");

    let mut retire = scenario(bases::Operation::Retire, [], success());
    retire.files = discard.files;
    let retired = run(&mut world, &retire);
    assert!(!retired.tree.contains_key(&path("bases", "")));
    assert!(!retired.tree.contains_key(&path("warming", "")));
    assert!(retired.tree.contains_key(&path("stores", "")), "retire keeps the store");
    assert!(world.below.trash().is_empty(), "retire woke the sweep");
    world.shutdown();
}

#[test]
fn base_store_eviction_takes_the_old_base_and_its_staging_tree() {
    let mut disk = rooted();
    disk.insert(b"stores/9".to_vec(), Node::Directory);
    disk.extend(held_base("bases", HEX_ONE, WHEN));
    let mut world = start(disk);
    assert_eq!(world.component.take_bases().len(), 1);
    let store = Scenario {
        op: git::Op::Store {
            store: Token::new(9),
            aside: Some(BASE),
            remote: b"https://forge.example/other".as_slice().into(),
            git: None,
            identity: 1,
            account: None,
        },
        script: Script::default(),
        identity: true,
        expected: success(),
        stop: Stop::None,
        files: held_base("warming", HEX_TWO, WHEN),
    };
    let outcome = run(&mut world, &store);
    for parent in ["stores", "bases", "warming"] {
        assert!(!outcome.tree.contains_key(&path(parent, "")), "evicted from {parent}");
    }
    assert!(outcome.tree.contains_key(b"stores/9".as_slice()));
    assert_eq!(outcome.spawns, 0, "replacement store was already there");
    assert!(world.below.trash().is_empty(), "eviction woke the sweep");
    world.shutdown();
}
