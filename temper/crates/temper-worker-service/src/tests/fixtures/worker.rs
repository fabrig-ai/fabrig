use temper_worker_domain::wire;

pub fn one_repository() -> wire::Workspace {
    wire::Workspace {
        confined: false,
        files: None,
        documents: None,
        rerun: None,
        hook_timeout_max_seconds: 3600,
        repositories: Box::new([wire::Repository {
            copy: false,
            qualified: None,
            admit: false,
            save: None,
            tag: (1_u64 << 32) | 3,
            name: b"app".as_slice().into(),
            address: wire::CheckoutAddress::Resolved(wire::GitAddress {
                remote: b"https://forge.example/acme/app.git".as_slice().into(),
                git: None,
            }),
            start: wire::Start::Base { branch: b"main".as_slice().into() },
            access: wire::Access::Writable {
                offer: None,
                push: b"temper/task-7".as_slice().into(),
                expected: None,
                landing: None,
                delivered: None,
                pin: None,
            },
            identity: 1,
            account: None,
        }]),
    }
}
pub fn identity(token: &[u8]) -> temper_worker_protocol_git::Identity {
    temper_worker_protocol_git::Identity {
        token: skein_lib::Secret::new(token.into()),
        login: b"temper-bot".as_slice().into(),
        name: b"Temper Bot".as_slice().into(),
        email: b"bot@example.test".as_slice().into(),
    }
}
pub fn assignment() -> jig_domain_host::Assignment {
    use jig_domain_host as host;
    use skein_lib::Token;
    host::Assignment {
        parts: Box::new([]),
        tell_parts: false,
        assignment: host::RunAssignment {
            live: host::LiveAsk::NONE,
            identity: [7; 16],
            run: Token::new(1),
            attempt: Token::new(2),
            workspace: Some(host::Workspace { workstream: 1, items: Token::new(9) }),
            save: false,
            charter: Box::new([]),
            grants: Box::new([]),
        },
        turns: Box::new([]),
        answered: Box::new([]),
        messages: Box::new([]),
    }
}

pub const NOW: skein_lib::Time = skein_lib::Time::ZERO;

pub fn worker() -> crate::Worker {
    worker_with(&worker_settings())
}

pub(crate) fn worker_with(settings: &crate::settings::Worker) -> crate::Worker {
    crate::Worker::new(
        settings,
        &worker_agent(),
        &worker_limits(),
        &worker_files(),
        crate::WorkerRuntime {
            reach: Err(b"stock fence not prepared".as_slice().into()),
            root: skein_io::kernel::Fd::new(9),
            path: b"/worker".as_slice().into(),
            agent: pinned_agent(settings.jig.agent.as_ref().expect("checked worker agent")),
        },
        7,
        super::schemas(),
    )
    .expect("worker settings fit")
}
pub fn spawn(worker: &mut crate::Worker) -> (skein_lib::Token, skein_io::kernel::Spawn) {
    worker.iterate(NOW, skein_lib::Wall::EPOCH);
    for _ in 0..worker.io().len() {
        if let Some(skein_io::Request::Spawn { owner, spawn }) = worker.io().pop() {
            return (owner, spawn);
        }
    }
    panic!("decoded start asks for a process");
}

pub fn chat_assignment() -> jig_protocol_worker_link::Request {
    assigned(false)
}
pub fn repository_assignment() -> jig_protocol_worker_link::Request {
    assigned(true)
}
pub fn application_value(number: u32, generation: u64, token: &[u8]) -> jig_protocol_worker_link::Request {
    let value = identity(token);
    let record = temper_protocol_worker_wire::v1::Identity {
        kind: temper_protocol_worker_wire::v1::Kind::Forgejo(temper_protocol_worker_wire::v1::Token {
            token: value.token,
        }),
        login: value.login,
        name: value.name,
        email: value.email,
    };
    jig_protocol_worker_link::Request::Value {
        account: number,
        generation,
        expires: skein_lib::Time::from_nanos(u64::MAX),
        value: jig_protocol_worker_link::GrantValue::Application {
            secret: temper_protocol_worker_wire::identity(&record),
        },
    }
}

pub(crate) use crate::testing::fixtures::WORKER_SECRET;
pub use crate::testing::fixtures::{
    AGENT_JSON, PINNED_AGENT_JSON, PINNED_TEMPER, pinned_agent, worker_files, worker_limits,
};

pub fn worker_settings() -> crate::settings::Worker {
    crate::testing::fixtures::worker_settings(jig_protocol_config_fixtures::small())
}
/// A stand that fits the largest framed Hello, including its application bytes.
pub(crate) fn hello_settings() -> crate::settings::Worker {
    let mut settings = worker_settings();
    settings.jig.limits.as_mut().expect("worker limits").io.output = 2 * 1_048_576;
    settings
}

pub fn worker_agent() -> crate::settings::Agent {
    crate::testing::fixtures::worker_agent(smith_agent_world::LIMITS.run)
}

fn assigned(repository: bool) -> jig_protocol_worker_link::Request {
    use jig_domain_host as host;
    use skein_lib::{List, Token};
    use temper_protocol_worker_wire::{self as payload, v1};
    let agent = worker_agent();
    let charter =
        smith_protocol_channel::encode_charter(&super::charter(), &agent.limits.charter, &agent.endpoints).unwrap();
    let mut repositories = List::with_capacity(1);
    if repository {
        repositories
            .push(v1::Repository {
                copy: false,
                admit: false,
                save: Some(b"temper/saved-7".as_slice().into()),
                git: None,
                tag: (1_u64 << 32) | 3,
                name: b"app".as_slice().into(),
                remote: b"https://forge.example/acme/app.git".as_slice().into(),
                start: v1::Start::Base(v1::Branch { branch: b"main".as_slice().into() }),
                access: v1::Access::Writable(v1::Writable {
                    offer: None,
                    push: b"temper/task-7".as_slice().into(),
                    expected: None,
                    landing: None,
                    delivered: None,
                    pin: None,
                }),
                identity: 1,
                account: None,
            })
            .unwrap();
    }
    let parts = if repository {
        Box::from([jig_protocol_worker_wire::Part {
            token: Token::new(1),
            bytes: payload::items(&v1::Items {
                confined: false,
                files: None,
                offer_answers: false,
                check_offer_way: false,
                read_goals: false,
                read_offer_wake: false,
                documents: None,
                repositories,
                rerun: None,
                hook_timeout_max_seconds: 3600,
            }),
        }])
    } else {
        Box::default()
    };
    jig_protocol_worker_link::Request::Down {
        down: host::LinkDown::Assign {
            assignment: host::Assignment {
                parts: Box::new([]),
                tell_parts: false,
                assignment: host::RunAssignment {
                    live: host::LiveAsk::NONE,
                    identity: [7; 16],
                    run: Token::new(7),
                    attempt: Token::new(2),
                    workspace: if repository {
                        Some(host::Workspace { workstream: 7, items: Token::new(1) })
                    } else {
                        None
                    },
                    save: repository,
                    charter,
                    grants: Box::default(),
                },
                turns: Box::default(),
                answered: Box::default(),
                messages: Box::default(),
            },
        },
        parts,
    }
}

pub(crate) const PROGRAM_PATH: &[u8] = b"/home/u/.local/bin/claude";
pub(crate) const PROGRAM_VERSION: &[u8] = b"/home/u/.local/share/claude/versions/1";

#[expect(clippy::disallowed_types, clippy::disallowed_methods, reason = "the fake filesystem uses Vec keys")]
pub(crate) fn machine_path(absolute: &[u8]) -> Vec<u8> {
    assert!(absolute.starts_with(b"/"));
    [b"machine".as_slice(), absolute].concat()
}

// Fake every syscall below the same worker used by the admission tests.
pub(crate) fn reach_stand(preparation_error: Option<&[u8]>) -> super::WorkerStand {
    use crate::worker_alone::GrantedPath;
    use skein_io::kernel::{Fd, Rights};
    use temper_worker_protocol_git_world::io::Node;

    let mut stand = super::WorkerStand::new();
    // The fake worker's local `home` and the machine's `/home` are different roots.
    stand.below.tree.insert(b"machine".as_slice().into(), Node::Directory);
    for directory in [
        b"/home".as_slice(),
        b"/home/u",
        b"/home/u/.local",
        b"/home/u/.local/bin",
        b"/home/u/.local/share",
        b"/home/u/.local/share/claude",
        b"/home/u/.local/share/claude/versions",
        b"/programs",
    ] {
        stand.below.tree.insert(machine_path(directory), Node::Directory);
    }
    stand.below.tree.insert(machine_path(PROGRAM_VERSION), Node::File(Box::new([])));
    stand.below.tree.insert(machine_path(PROGRAM_PATH), Node::Link(PROGRAM_VERSION.into()));
    stand.below.adopt_directory(Fd::new(10), b"machine");
    stand.below.adopt_directory(Fd::new(11), b"machine/programs");
    let mut settings = worker_settings();
    settings.jig.slots = 3;
    let hub = &mut settings.jig.limits.as_mut().unwrap().hub;
    hub.slots = 3;
    hub.detail_bytes = 512;
    let mut runtime = super::worker_runtime();
    runtime.reach = match preparation_error {
        None => Ok(crate::ReachRuntime {
            outside_path: Box::new([b"/opt/tools".as_slice().into()]),
            machine: Fd::new(10),
            paths: Box::new([b"/usr".as_slice().into(), b"/etc/ssl".as_slice().into()]),
            protected: Box::new([b"/config".as_slice(), b"/data", b"/programs", b"/worker"].map(Box::from)),
            program: Some(crate::ProgramReach {
                root: Fd::new(11),
                directory: b"/programs".as_slice().into(),
                configured: PROGRAM_PATH.into(),
            }),
            extra: Box::new([
                GrantedPath { path: b"/config/root.der".as_slice().into(), rights: Rights::READ },
                GrantedPath { path: b"/events/trace".as_slice().into(), rights: Rights::READ_WRITE_FILE },
                GrantedPath { path: b"/fetched/rg".as_slice().into(), rights: Rights::READ_EXECUTE },
            ]),
        }),
        Some(error) => Err(error.into()),
    };
    let mut limits = worker_limits();
    limits.checkout.repositories = 2;
    limits.checkout.workspaces = 3;
    let mut agent = worker_agent();
    agent.host_limits.directories = 3;
    agent.host_limits.detail_bytes = 512;
    stand.worker =
        crate::Worker::new(&settings, &agent, &limits, &worker_files(), runtime, stand.seed, super::schemas()).unwrap();
    stand
}

#[expect(clippy::wildcard_enum_match_arm, reason = "anything but the observed agent goes to the existing fake IO")]
pub(crate) fn run_agent_spawn(stand: &mut super::WorkerStand) -> (skein_lib::Token, skein_io::kernel::Spawn) {
    use skein_io::Request;

    for _ in 0_u16..1000 {
        stand.worker.iterate(NOW, skein_lib::Wall::EPOCH);
        for _ in 0..stand.worker.io().len() {
            let request = stand.worker.io().pop().expect("queued IO");
            stand.check_spawn(&request);
            match request {
                Request::Spawn { owner, spawn } if stand.worker.process_owner(owner).is_some() => {
                    return (owner, spawn);
                }
                Request::Connect { .. } => {}
                other => stand.below.out.io.push(other),
            }
        }
        stand.drain_submitted();
        stand.input();
    }
    panic!("the assigned run did not spawn its agent; first note: {:?}", stand.worker.notes().pop());
}
