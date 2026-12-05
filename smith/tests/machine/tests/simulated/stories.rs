//! The machine's public stories (protocol/agent.md, section 8).

use skein_fake_machine::Item;
use skein_lib::{Time, Token};
use smith_domain::{run, tools};
use smith_machine_world::World;
use smith_protocol_machine::{FromDomain, ToDomain};
use smith_tools_world::fixture::{ALL, exited};

fn place(root: Token, path: &[u8]) -> tools::Place {
    tools::Place { root, path: Box::from(path) }
}

fn far() -> Time {
    Time::from_nanos(100_000_000)
}

#[test]
fn a_file_changed_behind_the_sessions_back_refuses_the_store() {
    let mut world = World::new(4, &[Item::file(b"a", b"old")]);
    let root = world.root();
    let loaded = world.request(FromDomain::Op {
        owner: Token::new(10),
        op: tools::Op::Load { at: place(root, b"a"), max: 10 },
        deadline: far(),
    });
    let version = match loaded {
        ToDomain::Done { done: tools::Done::Loaded { content, version }, .. } => {
            assert_eq!(content.as_ref(), b"old");
            version
        }
        other @ (ToDomain::Done { .. }
        | ToDomain::Read { .. }
        | ToDomain::HooksProbed { .. }
        | ToDomain::Checked { .. }
        | ToDomain::JobEnded { .. }
        | ToDomain::Aborted { .. }) => panic!("expected load: {other:?}"),
    };
    world.change_behind_session(b"a", b"new");
    let done = world.request(FromDomain::Op {
        owner: Token::new(11),
        op: tools::Op::Store {
            at: place(root, b"a"),
            content: Box::from(&b"ours"[..]),
            expect: tools::Expect::Is { version },
        },
        deadline: far(),
    });
    assert!(matches!(done, ToDomain::Done { done: tools::Done::Conflict { .. }, .. }), "{done:?}");
    assert_eq!(world.content(b"a"), b"new");
}

#[test]
fn a_path_with_a_git_part_or_through_a_symbolic_link_is_refused() {
    let mut world = World::new(5, &[Item::file(b"safe", b"old"), Item::link(b"link", b"safe")]);
    let root = world.root();
    let denied = world.request(FromDomain::Op {
        owner: Token::new(12),
        op: tools::Op::Store {
            at: place(root, b".GiT/config"),
            content: Box::from(&b"x"[..]),
            expect: tools::Expect::Absent,
        },
        deadline: far(),
    });
    assert_eq!(
        denied,
        ToDomain::Done { owner: Token::new(12), done: tools::Done::Failed { fault: tools::Fault::Denied } }
    );
    let linked = world.request(FromDomain::Op {
        owner: Token::new(13),
        op: tools::Op::Store { at: place(root, b"link"), content: Box::from(&b"x"[..]), expect: tools::Expect::Absent },
        deadline: far(),
    });
    assert_eq!(linked, ToDomain::Done { owner: Token::new(13), done: tools::Done::Conflict { now: None } });
    // Absence conflicts with any existing target. A digest-conditioned store
    // preserves the separate native refusal to write through a symbolic link.
    let linked = world.request(FromDomain::Op {
        owner: Token::new(14),
        op: tools::Op::Store {
            at: place(root, b"link"),
            content: Box::from(&b"x"[..]),
            expect: tools::Expect::Is { version: tools::Version::new(skein_io::digest::digest(b"old").0) },
        },
        deadline: far(),
    });
    assert_eq!(linked, ToDomain::Done { owner: Token::new(14), done: tools::Done::Linked });
    assert_eq!(world.content(b"safe"), b"old");
}

#[test]
fn checks_that_pass_fail_and_time_out() {
    let mut world = World::new(6, &[]);
    for (number, name, expected) in [
        (20, &b"check-ok"[..], run::Exit::Code { code: 0 }),
        (21, &b"check-fail"[..], run::Exit::Code { code: 1 }),
        (22, &b"check-hang"[..], run::Exit::TimedOut),
    ] {
        let done = world.request(FromDomain::Check {
            results: None,
            owner: Token::new(number),
            program: run::Place { root: world.root(), path: Box::from(name) },
            bound: skein_lib::Duration::from_nanos(10_000_000),
            cap: Time::from_nanos(10_000_000),
            tail: 8,
        });
        assert_eq!(
            done,
            ToDomain::Checked {
                owner: Token::new(number),
                ran: run::Ran { exit: expected, said_not_judged: false, output: Box::new([]), cut: 0 }
            }
        );
    }
}

#[test]
fn a_command_that_hangs_is_stopped_at_its_deadline_and_answered_once_gone() {
    let mut world = World::new(7, &[]);
    let root = world.root();
    let done = world.request(FromDomain::Op {
        owner: Token::new(30),
        op: tools::Op::Spawn { cwd: place(root, b""), command: Box::from(&b"hang"[..]), head: 4, tail: 4, after: None },
        deadline: Time::from_nanos(1_000_000),
    });
    assert_eq!(
        done,
        ToDomain::Done {
            owner: Token::new(30),
            done: tools::Done::Exited {
                exit: tools::Exit::TimedOut,
                head: Box::new([]),
                tail: Box::new([]),
                dropped: 0,
            }
        }
    );
}

#[test]
fn a_command_that_floods_its_output_keeps_its_head_and_tail() {
    let mut world = World::new(8, &[]);
    let output: Vec<u8> = (0_u32..4096).map(|at| b'a' + u8::try_from(at % 26).expect("alphabet")).collect();
    let done = world.flood(Token::new(40), &output, 8, 8);
    assert_eq!(
        done,
        ToDomain::Done {
            owner: Token::new(40),
            done: tools::Done::Exited {
                exit: tools::Exit::Code { code: 0 },
                head: Box::from(&output[..8]),
                tail: Box::from(&output[output.len() - 8..]),
                dropped: 4080,
            }
        }
    );
}

#[test]
fn a_megabyte_of_output_takes_few_deliveries() {
    let mut world = World::new(8, &[]);
    let output: Vec<u8> = (0_u32..1_048_576).map(|at| b'a' + u8::try_from(at % 26).expect("alphabet")).collect();
    assert_eq!(
        world.flood(Token::new(40), &output, 8, 8),
        ToDomain::Done {
            owner: Token::new(40),
            done: tools::Done::Exited {
                exit: tools::Exit::Code { code: 0 },
                head: Box::from(&output[..8]),
                tail: Box::from(&output[output.len() - 8..]),
                dropped: 1_048_560,
            },
        }
    );
    assert!(world.deliveries <= 1024);
}

#[test]
fn referee_writes_only_within_a_writable_root_and_answers_each_call_once() {
    let mut readonly = World::read_only(9, &[Item::file(b"kept", b"old")]);
    let denied = readonly.request(FromDomain::Op {
        owner: Token::new(41),
        op: tools::Op::Store {
            at: place(readonly.root(), b"kept"),
            content: Box::from(&b"new"[..]),
            expect: tools::Expect::Absent,
        },
        deadline: far(),
    });
    assert_eq!(
        denied,
        ToDomain::Done { owner: Token::new(41), done: tools::Done::Failed { fault: tools::Fault::Denied } }
    );
    assert_eq!(readonly.content(b"kept"), b"old");
    readonly.settle();

    let mut writable = World::new(10, &[Item::file(b"kept", b"old")]);
    let loaded = writable.request(FromDomain::Op {
        owner: Token::new(42),
        op: tools::Op::Load { at: place(writable.root(), b"kept"), max: 16 },
        deadline: far(),
    });
    let version = match loaded {
        ToDomain::Done { done: tools::Done::Loaded { version, .. }, .. } => version,
        other @ (ToDomain::Done { .. }
        | ToDomain::Read { .. }
        | ToDomain::HooksProbed { .. }
        | ToDomain::Checked { .. }
        | ToDomain::JobEnded { .. }
        | ToDomain::Aborted { .. }) => panic!("expected a load: {other:?}"),
    };
    let stored = writable.request(FromDomain::Op {
        owner: Token::new(43),
        op: tools::Op::Store {
            at: place(writable.root(), b"kept"),
            content: Box::from(&b"new"[..]),
            expect: tools::Expect::Is { version },
        },
        deadline: far(),
    });
    assert!(matches!(stored, ToDomain::Done { owner, done: tools::Done::Stored { .. } } if owner == Token::new(43)));
    assert_eq!(writable.content(b"kept"), b"new");
    writable.settle();
}

#[test]
fn full_kernel_trace_and_file_terminal_replay_through_the_shared_kit() {
    let trace = skein_world::domain::assert_replays(40, 41, |seed| {
        let bytes = vec![b'x'; usize::try_from(seed % 16 + 1).expect("bounded seeded file")];
        let mut world = World::new(seed, &[Item::file(b"file", &bytes)]);
        let terminal = world.request(FromDomain::Op {
            owner: Token::new(40),
            op: tools::Op::Load { at: place(world.root(), b"file"), max: 16 },
            deadline: far(),
        });

        (world.trace().to_vec(), terminal)
    });
    assert!(!trace.is_empty(), "the complete file IO trace was retained");
}

#[test]
fn successive_harness_runs_preserve_the_absolute_deadline_clock() {
    let mut world = World::new(42, &[]);
    let first = world.request(FromDomain::Check {
        results: None,
        owner: Token::new(50),
        program: run::Place { root: world.root(), path: b"check-hang".as_slice().into() },
        bound: skein_lib::Duration::from_nanos(10_000_000),
        cap: Time::from_nanos(10_000_000),
        tail: 8,
    });
    assert!(matches!(first, ToDomain::Checked { ran: run::Ran { exit: run::Exit::TimedOut, .. }, .. }));
    let before = world.now();
    assert!(before >= Time::from_nanos(10_000_000), "the first deadline elapsed");
    let second = world.request(FromDomain::Check {
        results: None,
        owner: Token::new(51),
        program: run::Place { root: world.root(), path: b"check-hang".as_slice().into() },
        bound: skein_lib::Duration::from_nanos(1_000_000),
        cap: Time::from_nanos(1_000_000),
        tail: 8,
    });
    assert!(matches!(second, ToDomain::Checked { ran: run::Ran { exit: run::Exit::TimedOut, .. }, .. }));
    assert_eq!(world.now(), before, "an expired absolute deadline does not restart its duration");
}

#[test]
fn listing_and_searching_the_directory_itself_reach_io_as_dot() {
    let mut world = World::new(11, &[Item::file(b"a", b"x")]);
    let root = world.root();
    let listed = world.request(FromDomain::Op {
        owner: Token::new(50),
        op: tools::Op::List {
            at: place(root, b""),
            depth: smith_domain::tools::Depth::Whole,
            glob: None,
            max: 16,
            max_bytes: 2048,
        },
        deadline: far(),
    });
    assert!(matches!(listed, ToDomain::Done { done: tools::Done::Listed { ref entries, more: 0 }, .. }
        if entries.is_empty()));
    let searched = world.request(FromDomain::Op {
        owner: Token::new(51),
        op: tools::Op::Search { at: place(root, b""), pattern: Box::from(&b"x"[..]), glob: None, hits: 8, bytes: 128 },
        deadline: far(),
    });
    assert!(matches!(searched, ToDomain::Done { done: tools::Done::Found { .. }, .. }), "{searched:?}");
}

#[test]
fn the_configured_environment_is_seen_by_commands_and_checks_and_none_by_searches() {
    use smith_protocol_machine::Variable;
    let variables = [
        Variable { name: b"BUILD_FLAG".as_slice().into(), value: b"whole=value".as_slice().into() },
        Variable { name: b"EMPTY".as_slice().into(), value: Box::new([]) },
    ];
    let mut world = World::configured(42, &[], &variables);
    for owner in 50..52 {
        let done = world.request(FromDomain::Op {
            owner: Token::new(owner),
            op: tools::Op::Spawn {
                cwd: place(world.root(), b""),
                command: b"true".as_slice().into(),
                head: 8,
                tail: 8,
                after: None,
            },
            deadline: world.now().saturating_add(skein_lib::Duration::from_secs(1)),
        });
        assert!(matches!(
            done,
            ToDomain::Done { done: tools::Done::Exited { exit: tools::Exit::Code { code: 0 }, .. }, .. }
        ));
    }
    let checked = world.request(FromDomain::Check {
        results: None,
        owner: Token::new(52),
        program: run::Place { root: world.root(), path: b"check-ok".as_slice().into() },
        bound: skein_lib::Duration::from_secs(1),
        cap: world.now().saturating_add(skein_lib::Duration::from_secs(1)),
        tail: 8,
    });
    assert!(matches!(checked, ToDomain::Checked { ran: run::Ran { exit: run::Exit::Code { code: 0 }, .. }, .. }));
    let searched = world.request(FromDomain::Op {
        owner: Token::new(53),
        op: tools::Op::Search {
            at: place(world.root(), b""),
            pattern: b"needle".as_slice().into(),
            glob: None,
            hits: 8,
            bytes: 64,
        },
        deadline: world.now().saturating_add(skein_lib::Duration::from_secs(1)),
    });
    assert!(matches!(searched, ToDomain::Done { done: tools::Done::Found { .. }, .. }));
    let listed = world.request(FromDomain::Op {
        owner: Token::new(54),
        op: tools::Op::List {
            at: place(world.root(), b""),
            depth: tools::Depth::Whole,
            glob: None,
            max: 8,
            max_bytes: 256,
        },
        deadline: world.now().saturating_add(skein_lib::Duration::from_secs(1)),
    });
    assert!(matches!(listed, ToDomain::Done { done: tools::Done::Listed { .. }, .. }));
    let observed = world.spawns();
    assert_eq!(observed.len(), 5);
    let expected: &[Box<[u8]>] = &[Box::from(b"BUILD_FLAG=whole=value".as_slice()), Box::from(b"EMPTY=".as_slice())];
    for spawn in &observed[..3] {
        assert_eq!(spawn.environment.as_ref(), expected);
    }
    for spawn in &observed[3..] {
        assert_eq!(spawn.program.as_ref(), b"/fixture/bin/rg");
        assert!(spawn.environment.is_empty());
    }
}

#[test]
fn a_deadline_stops_both_the_leader_and_its_pipe_holding_group_child() {
    let mut world = World::new(98, &[]);
    let done = world.request(FromDomain::Op {
        owner: Token::new(80),
        op: tools::Op::Spawn {
            cwd: place(world.root(), b""),
            command: Box::from(b"fork".as_slice()),
            head: 4,
            tail: 4,
            after: None,
        },
        deadline: Time::from_nanos(1_000_000),
    });
    assert!(matches!(done, ToDomain::Done { done: tools::Done::Exited { exit: tools::Exit::TimedOut, .. }, .. }));
    assert!(world.trace().iter().any(|entry| entry.contains("to: Group")), "observed native group signal");
}

#[test]
fn a_stop_reaches_the_group_and_settles_both_output_pipes_before_cancelled() {
    let mut world = World::new(99, &[]);
    let done = world.cancelled_request(FromDomain::Op {
        owner: Token::new(81),
        op: tools::Op::Spawn {
            cwd: place(world.root(), b""),
            command: Box::from(b"fork".as_slice()),
            head: 4,
            tail: 4,
            after: None,
        },
        deadline: far(),
    });
    assert_eq!(
        done,
        ToDomain::Done {
            owner: Token::new(81),
            done: tools::Done::CommandCancelled { head: Box::new([]), tail: Box::new([]), dropped: 0 },
        }
    );
    assert!(world.trace().iter().any(|entry| entry.contains("to: Group")), "cancel targets the group");
}

#[test]
fn a_naturally_exited_leader_closes_the_group_while_its_child_still_holds_the_pipes() {
    let mut world = World::new(100, &[]);
    let done = world.request(FromDomain::Op {
        owner: Token::new(82),
        op: tools::Op::Spawn {
            cwd: place(world.root(), b""),
            command: Box::from(b"fork-exit".as_slice()),
            head: 4,
            tail: 4,
            after: None,
        },
        deadline: far(),
    });
    assert!(matches!(
        done,
        ToDomain::Done { done: tools::Done::Exited { exit: tools::Exit::Code { code: 0 }, .. }, .. }
    ));
    assert!(world.now() < far(), "group cleanup does not wait for the command deadline");
}

#[test]
fn selected_paths_form_a_tree_over_the_shared_fake_machine_and_settle_once() {
    let mut world = World::new(
        9211,
        &[
            Item::directory(b"src"),
            Item::directory(b"src/deep"),
            Item::file(b"src/deep/a.rs", b""),
            Item::directory(b"empty"),
            Item::directory(b"ignored"),
            Item::file(b"ignored/drop.rs", b""),
        ],
    );
    let selected = b"./src/deep/a.rs\0./src/z.rs\0";
    for depth in [tools::Depth::Whole, tools::Depth::Levels(1)] {
        let answer = world.listing(Token::new(91), selected, depth, 2, 2048);
        let (entries, more) = match answer {
            ToDomain::Done { done: tools::Done::Listed { entries, more }, .. } => (entries, more),
            other @ (ToDomain::Done { .. }
            | ToDomain::Read { .. }
            | ToDomain::HooksProbed { .. }
            | ToDomain::Checked { .. }
            | ToDomain::JobEnded { .. }
            | ToDomain::Aborted { .. }) => panic!("selected listing: {other:?}"),
        };
        assert_eq!(entries[0].name.as_ref(), b"src");
        if depth == tools::Depth::Whole {
            assert_eq!(entries[1].name.as_ref(), b"src/deep");
            assert_eq!(more, 2);
        } else {
            assert_eq!(entries.len(), 1);
            assert_eq!(more, 0);
        }
    }
}

#[test]
fn removal_checks_versions_and_confines_one_file_or_empty_directory() {
    let mut world = World::new(
        115,
        &[
            Item::directory(b"src"),
            Item::file(b"src/a", b"old"),
            Item::directory(b"empty"),
            Item::directory(b".GiT"),
            Item::file(b".GiT/config", b"protected"),
            Item::link(b"alias", b"src"),
            Item::link(b"link", b"src/a"),
        ],
    );
    let root = world.root();
    let old = match world.request(FromDomain::Op {
        owner: Token::new(50),
        op: tools::Op::Load { at: place(root, b"src/a"), max: 10 },
        deadline: far(),
    }) {
        ToDomain::Done { done: tools::Done::Loaded { version, .. }, .. } => version,
        terminal @ (ToDomain::Done { .. }
        | ToDomain::Read { .. }
        | ToDomain::HooksProbed { .. }
        | ToDomain::Checked { .. }
        | ToDomain::JobEnded { .. }
        | ToDomain::Aborted { .. }) => panic!("read before removal: {terminal:?}"),
    };
    let assert_preserved = |world: &mut World, source: &[u8]| {
        assert_eq!(world.content(b"src/a"), source);
        assert_eq!(world.content(b".GiT/config"), b"protected");
        assert!(world.is_directory(b"empty"));
    };
    let absent = tools::Expect::Absent;
    let expect_old = tools::Expect::Is { version: old };
    let denied = tools::Done::Failed { fault: tools::Fault::Denied };
    for (number, at, expect, done) in [
        (51, place(root, b"src/a"), absent, tools::Done::Conflict { now: Some(old) }),
        (52, place(root, b"src"), absent, tools::Done::NotEmpty),
        (53, place(root, b"alias/a"), expect_old, tools::Done::Linked),
        (54, place(root, b"link"), expect_old, tools::Done::Linked),
        (55, place(root, b".GiT/config"), absent, denied.clone()),
        (56, place(root, b""), absent, denied),
        (57, place(root, b"../outside"), absent, tools::Done::Escapes),
        (58, place(Token::new(999), b"src/a"), expect_old, tools::Done::Escapes),
    ] {
        let owner = Token::new(number);
        assert_eq!(
            world.request(FromDomain::Op { owner, op: tools::Op::Remove { at, expect }, deadline: far() }),
            ToDomain::Done { owner, done }
        );
        assert_preserved(&mut world, b"old");
    }
    world.change_behind_session(b"src/a", b"new");
    let current = tools::Version::new(skein_io::digest::digest(b"new").0);
    let owner = Token::new(59);
    assert_eq!(
        world.request(FromDomain::Op {
            owner,
            op: tools::Op::Remove { at: place(root, b"src/a"), expect: expect_old },
            deadline: far(),
        }),
        ToDomain::Done { owner, done: tools::Done::Conflict { now: Some(current) } }
    );
    assert_preserved(&mut world, b"new");
    let owner = Token::new(60);
    assert_eq!(
        world.request(FromDomain::Op {
            owner,
            op: tools::Op::Remove { at: place(root, b"empty"), expect: absent },
            deadline: far(),
        }),
        ToDomain::Done { owner, done: tools::Done::Removed }
    );
    assert_eq!(world.content(b"src/a"), b"new");
    let owner = Token::new(61);
    assert_eq!(
        world.request(FromDomain::Op {
            owner,
            op: tools::Op::Remove { at: place(root, b"src/a"), expect: tools::Expect::Is { version: current } },
            deadline: far(),
        }),
        ToDomain::Done { owner, done: tools::Done::Removed }
    );
    for (number, path) in [(62, b"src/a".as_slice()), (63, b"empty")] {
        let owner = Token::new(number);
        assert_eq!(
            world.request(FromDomain::Op {
                owner,
                op: tools::Op::Load { at: place(root, path), max: 10 },
                deadline: far(),
            }),
            ToDomain::Done { owner, done: tools::Done::Missing }
        );
    }
}

#[test]
fn a_command_whose_child_outlives_it_ends_with_its_group_at_the_deadline() {
    use skein_lib::{Duration, Env, Queue, Wall};
    use smith_tools_world::{Settings, calls::shell, fixture::Fixture};
    let calm = Settings::calm(101);
    let limits = tools::Limits {
        shell_output: 8,
        shell_head: 4,
        shell_tail: 4,
        shell_timeout: Duration::from_millis(1),
        tool_deadline: Duration::from_millis(1),
        ..calm.tools
    };
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut domain = tools::Domain::new(&limits);
    let mut out = Queue::uncapped();
    tools::step(
        &mut domain,
        &env,
        tools::Event::Open { jobs: 0, session: Token::new(1), authority: Fixture::new().authority(ALL) },
        &mut out,
    );
    let Some(tools::Request::Opened { kit, .. }) = out.pop() else { panic!("native kit opened") };
    while domain.pop_fact().is_some() {}
    tools::step(
        &mut domain,
        &env,
        tools::Event::Call {
            kit,
            reply_to: skein_lib::ReplyTo::new(Token::new(2)),
            observation: None,
            call: shell(b"fork", None),
            deadline: Time::from_nanos(1_000_000_000),
        },
        &mut out,
    );
    let Some(tools::Request::Io { owner, op, deadline }) = out.pop() else { panic!("issued command") };
    let mut machine = smith_machine_world::World::new(101, &[]);
    let terminal = machine.request(FromDomain::Op { owner, op, deadline });
    let ToDomain::Done { owner, done } = terminal else { panic!("native command terminal") };
    assert!(machine.trace().iter().any(|entry| entry.contains("to: Group")));
    machine.settle();
    while domain.pop_fact().is_some() {}
    let after = Env { now: machine.now(), ..env };
    tools::step(&mut domain, &after, tools::Event::Done { owner, done }, &mut out);
    assert_eq!(
        out.pop(),
        Some(tools::Request::Answer {
            to: skein_lib::ReplyTo::new(Token::new(2)),
            outcome: exited(tools::Exit::TimedOut, b"", b"", 0),
        })
    );
    while domain.pop_fact().is_some() {}
    tools::step(&mut domain, &after, tools::Event::Close { kit }, &mut out);
    assert_eq!(out.pop(), Some(tools::Request::Closed { session: Token::new(1) }));
    domain.reclaim();
    assert_eq!((domain.kits(), domain.flights()), (0, 0));
}

#[test]
fn hooks_probe_distinguishes_non_directories_missing_hooks_and_broken_leaves() {
    use run::{Hook, HookProblem, Hooks};

    let valid = Item { mode: 0o111, ..Item::file(b"hooks/deliver", b"exec-only") };
    let absent = vec![Item::directory(b"other-hooks")];
    let directory = Item::directory(b"hooks");
    for (items, expected) in [
        (absent, None),
        (vec![Item::file(b"hooks", b"regular")], None),
        (vec![Item::directory(b"other-hooks"), Item::link(b"hooks", b"other-hooks")], None),
        (vec![directory.clone(), valid.clone()], Some(Hook::Missing)),
        (vec![directory.clone(), valid.clone(), Item::link(b"hooks/finish", b"deliver")], Some(Hook::Executable)),
        (
            vec![
                directory.clone(),
                valid.clone(),
                Item::link(b"hooks/finish", b"../pre-pr"),
                Item::file(b"pre-pr", b""),
            ],
            Some(Hook::Broken(HookProblem::BadLink)),
        ),
        (
            vec![
                directory.clone(),
                valid.clone(),
                Item::link(b"hooks/finish", b"alias"),
                Item::link(b"hooks/alias", b"deliver"),
            ],
            Some(Hook::Broken(HookProblem::BadLink)),
        ),
        (
            vec![directory.clone(), valid.clone(), Item::file(b"hooks/finish", b"not executable")],
            Some(Hook::Broken(HookProblem::NotExecutable)),
        ),
        (
            vec![directory.clone(), valid.clone(), Item::directory(b"hooks/finish")],
            Some(Hook::Broken(HookProblem::NotFile)),
        ),
    ] {
        let mut world = World::new(24, &items);
        let owner = Token::new(75);
        let root = world.root();
        let answer = world.request(FromDomain::ProbeHooks {
            owner,
            at: run::Place { root, path: b"hooks".as_slice().into() },
            deadline: far(),
        });
        assert_eq!(
            answer,
            ToDomain::HooksProbed { owner, hooks: expected.map(|finish| Hooks { deliver: Hook::Executable, finish }) },
            "{:?}",
            world.trace()
        );
        assert!(world.spawns().is_empty(), "discovery never runs a hook");
        world.settle();
    }
}
