//! The stopped engine's opening, catch-up and worker verdict on the settled image
//! (temper/docs/design/protocol/wires.md, 10.2).
use crate::{
    fixtures, golden,
    testing::{Disk, USER},
};
use jig_domain_core::{CoreKey, CoreRecord, Key, Record};
use jig_protocol_store::{Event, Get, OpenedTerm, OpenedWire, Request, Row, WorkerOpening, Write};
use jig_protocol_worker_wire as worker_wire;
use skein_channel::Direction;
use skein_fake_machine::Machine;
use skein_forge::api::Repository;
use skein_forge_client as client;
use skein_io::{Addr, Name, kernel::Op};
use skein_lib::{Env, List, Queue, Token, Wall};
use temper_engine_domain_forge as forge;
use temper_engine_service::{self as service, startup};
use temper_playground::programs::prepared_schemas;
use temper_shell::directories::Directories;

pub(super) const OWNER: Token = Token::new(77);

fn seed(disk: &mut Disk, inputs: &startup::LimitInputs, opening: WorkerOpening) -> Box<[u8]> {
    let (mut jig, own) = inputs.stock().expect("fixture stock limits");
    let root = startup::engine_limits(&mut jig, &own, None).expect("fixture engine limits");
    let limits = startup::checked_store(&root, &jig.store, None).expect("fixture store limits");
    let mut store = service::store::Store::new(&root, &limits, &[], &inputs.seeds);
    store.prepared_schemas(prepared_schemas());
    store.adopt(disk.root(0), USER).expect("source adopted");
    let Event::Opened { last, pending, .. } = disk.event(&mut store) else { panic!("source opened") };
    if pending {
        store.ask(Request::Switch { owner: OWNER });
        assert!(matches!(disk.event(&mut store), Event::Switched { .. }));
    }
    store.ask(Request::Get { owner: OWNER, key: Get::Jig(Key::Core(CoreKey::Deployment)) });
    let Event::Got { row: Some(Row::Jig(Record::Core(CoreRecord::Deployment(mut header)))), .. } =
        disk.event(&mut store)
    else {
        panic!("settled deployment row");
    };
    let key = temper_protocol_store::keys::encode(&forge::Key::Forge(1), u32::MAX).expect("forge key");
    let forge = forge::Stored::Forge(forge::ForgeRecord {
        link_client: None,
        number: 1,
        kind: forge::Kind::Forgejo,
        mode: forge::Mode::Connected,
        state: forge::ForgeState::Kept,
        place: forge::Place {
            api: forge::Address { host: b"127.0.0.1".as_slice().into(), port: 1, tls: None },
            git: b"http://127.0.0.1:1".as_slice().into(),
            web: None,
        },
        git_program: None,
        read_only: false,
        bot: forge::Bot {
            login: b"bot".as_slice().into(),
            name: b"Bot".as_slice().into(),
            email: b"bot@example.invalid".as_slice().into(),
        },
        asked: false,
        first: None,
        person: None,
    });
    let playground = temper_protocol_store::keys::encode(&forge::Key::Playground, u32::MAX).expect("playground key");
    header.commits = last + 1;
    let env = Env { now: disk.sim.now(), wall: disk.sim.wall(), limits: root.forge.client };
    let mut writes = vec![
        Write::Remove { key: playground },
        Write::Put { key: key.clone(), value: temper_protocol_store::records::encode(&forge) },
        Write::Save(Record::Core(CoreRecord::Deployment(header))),
        Write::Opening(opening),
    ];
    keep_change_watch(&env, &mut writes);
    store.ask(Request::Commit { number: last + 1, writes: writes.into_boxed_slice() });
    assert!(matches!(disk.event(&mut store), Event::Committed { number, .. } if number == last + 1));
    store.ask(Request::Get { owner: OWNER, key: Get::Application(key.clone()) });
    assert!(
        matches!(disk.event(&mut store), Event::Got { row: Some(Row::Application { value, .. }), .. } if !value.is_empty())
    );
    disk.close(store);
    key
}

// State the stock channel figures so the rehearsal isolates the wire refusal.
fn local_opening(engine: &service::settings::Engine, at: Wall) -> WorkerOpening {
    let limits = service::workers::limits(engine).expect("fixture worker channel limits");
    let codec = worker_wire::sizes::limits(&limits.sizes).expect("fixture worker record bounds");
    let schema = worker_wire::schema(&codec).expect("fixture worker channel table");
    WorkerOpening {
        worker: "local".into(),
        wires: worker_wire::spoken(&[])
            .iter()
            .chain(&[temper_protocol_worker_wire::spoken(&[])])
            .map(|wire| {
                let mut layout = wire.layout;
                if wire.name == "smith-pieces" {
                    // Pieces cross as written; the judge compares the layout without reading this text.
                    layout[..8].copy_from_slice(&0x52a2_d3c5_6ef3_b207_u64.to_be_bytes());
                }
                OpenedWire { name: wire.name.into(), layout, text: wire.text.as_bytes().into() }
            })
            .collect(),
        output: limits.room,
        terms: schema
            .kinds
            .iter()
            .filter(|kind| kind.direction == Direction::FromResponder)
            .map(|kind| OpenedTerm { kind: kind.kind, largest: kind.largest })
            .collect(),
        jobs: service::limits::jobs(&engine.jig.limits),
        at,
    }
}

// Give story A's still-live writer a watch on the landed change's pull.
// The pull and the repository listing both need fresh reads at the opening.
fn keep_change_watch(env: &Env<client::Limits>, writes: &mut Vec<Write>) {
    const WRITER: u64 = 6;
    const PULL: u64 = 1;
    let repository = Repository { forge: 1, repository: 1 };
    let resource = client::Resource { repository, what: client::What::Pull(PULL) };
    let names = forge::Stored::Names {
        task: WRITER,
        resources: [forge::What::Repository, forge::What::Pull(PULL)]
            .map(|what| forge::Name { forge: repository.forge, repository: repository.repository, what })
            .into(),
    };
    let mut save = |key, record| {
        writes.push(Write::Put {
            key: temper_protocol_store::keys::encode(&key, u32::MAX).expect("forge key"),
            value: temper_protocol_store::records::encode(&record),
        });
    };
    save(forge::Key::Names(WRITER), names);
    let mut domain = client::Domain::new(&env.limits);
    let mut out = Queue::uncapped();
    client::step(&mut domain, env, client::Event::Restored { clock: client::RecoveryClock::Monotonic }, &mut out);
    client::step(
        &mut domain,
        env,
        client::Event::Keep { owner: OWNER, watches: Box::new([client::Watch { resource, participating: false }]) },
        &mut out,
    );
    while let Some(request) = out.pop() {
        match request {
            client::Request::Save { record } => {
                let key = match &record {
                    client::Stored::Live(row) => client::Key::Live(row.watch.resource.clone()),
                    client::Stored::Repository(row) => client::Key::Repository(row.repository),
                    client::Stored::Writer(_) => unreachable!("watch creates no writer"),
                };
                save(forge::Key::Client(key), forge::Stored::Client(record));
            }
            client::Request::Kept { result: Ok(()), .. } => {}
            other => panic!("keep pull watch: {other:?}"),
        }
    }
}

fn open_copy(disk: &mut Disk, store: &mut service::store::Store) {
    store.adopt_rehearsal(disk.root(0), disk.root(1), USER).expect("rehearsal roots adopted");
    let mut keep = Queue::uncapped();
    for _ in 0..10_000 {
        disk.tick(store);
        while let Some(event) = store.events().pop() {
            match event {
                Event::Opened { installation, pending, .. } => store.opened_limits(installation, pending),
                event @ Event::Job { .. } => assert!(store.opening_job(event)),
                event @ (Event::OpenRefused { .. } | Event::Undecodable { .. } | Event::Corrupt { .. }) => {
                    panic!("copy failed to open: {event:?}")
                }
                event => keep.push(event),
            }
        }
        if store.opened() {
            while let Some(event) = keep.pop() {
                store.events().push(event);
            }
            return;
        }
    }
    panic!("copy opens");
}

pub(super) fn settle(disk: &mut Disk, service: &mut service::Service) {
    for _ in 0..10_000 {
        let now = disk.sim.now();
        service::iterate(service, now, disk.sim.wall());
        while service.notes().pop().is_some() {}
        while service.listening().pop().is_some() {}
        if service.upgrade_report().is_some_and(|report| report.restored) {
            assert!(
                service.engine_domain().expect("rehearsal engine").ready(),
                "the rehearsal reached decisions opening"
            );
        }
        for submit in service.submissions().iter() {
            assert!(
                !matches!(submit.kind, Op::Listen { .. } | Op::Connect { .. } | Op::Spawn { .. }),
                "rehearsal effect: {:?}",
                submit.kind
            );
        }
        if service.is_empty() {
            disk.closed();
            return;
        }
        service.check_wait_boundary(now);
        let pending = service.work_pending(now);
        disk.pass(service.submissions(), pending);
        while let Some(complete) = disk.completions().pop() {
            service.completions().push(complete);
        }
    }
    panic!("rehearsal drains");
}

pub(super) fn accounts(engine: &jig_protocol_config::Engine) -> service::AccountsRuntime {
    use skein_oauth_accounts::{Endpoint, Origin, Transport};

    let mut runtime = service::AccountsRuntime { providers: List::with_capacity(2), trust: None };
    let endpoint = || Endpoint { address: ([127, 0, 0, 1], 7104).into(), transport: Transport::Plaintext };
    for provider in engine.llm.providers.iter().filter(|provider| provider.sign_in.is_some()) {
        let mut origins = List::with_capacity(1);
        origins
            .push(Origin { uri: b"http://127.0.0.1:7104".as_slice().into(), endpoint: endpoint() })
            .expect("sign-in origin");
        runtime.providers.push((provider.number, endpoint(), origins)).expect("two providers");
    }
    runtime
}

/// Rehearse the settled deployment with stock figures, keeping the source whole.
pub fn a_live_change_and_uncertain_write_reach_the_opening_without_network(
    machine: Machine,
    document: &[u8],
    directories: &Directories,
    given: &service::stock::Given,
) {
    let directories_jig = temper_service_shell::jig_directories(directories);
    let seeds = fixtures::seeds();
    let files = service::settings::Files { entries: List::with_capacity(0) };
    let stock = startup::checked_start_with(
        document,
        &directories_jig,
        &files,
        None,
        &seeds,
        List::with_capacity(0),
        None,
        given,
    )
    .expect("checked stock fixture engine");
    let accounts = accounts(&stock.engine.jig);
    let models = jig_protocol_config::core(&stock.engine.jig, seeds.deployment, seeds.seed).settings.models;
    let inputs = startup::LimitInputs::new(document, &directories_jig, &files, None, &seeds, given, false, None);
    let mut disk = Disk::new(machine);
    let opening = local_opening(&stock.engine, disk.sim.wall());
    let key = seed(&mut disk, &inputs, opening);
    let before = golden::files::image_root(&mut disk.machine, 0);
    let mut store = service::store::Store::for_limits(&inputs, &models).expect("rehearsal store limits");
    store.prepared_schemas(prepared_schemas());
    store.build_name("test-build");
    let began = disk.sim.now();
    open_copy(&mut disk, &mut store);
    let limits = store.resolve_settings(inputs, None).expect("resolve the copy's limits");
    let startup::CheckedStart { mut engine, io, forges, .. } = startup::checked_start_with_resolved(
        document,
        &directories_jig,
        &files,
        None,
        &seeds,
        List::with_capacity(0),
        None,
        given,
        &limits.in_force,
    )
    .expect("checked stopped engine");
    // The settled image comes from a box, whose in-process listener supplies the default local worker.
    let workers = Addr::InProcess(Name::new(b"workers").expect("box worker listener"));
    engine.jig.hosts.listener = Box::new([jig_protocol_config::Address::Addr(workers)]);
    let mut service = startup::restoring_prepared(engine, &seeds, Some(accounts), forges, io).expect("stopped service");
    service.engine_component().rehearse_opened(store, Some(limits), began);
    let store = service.engine_component().store();
    store.ask(Request::Get { owner: OWNER, key: Get::Application(key) });
    let mut saved = Queue::uncapped();
    let mut found = false;
    while let Some(event) = store.events().pop() {
        if let Event::Got { owner, row } = event {
            assert_eq!(owner, OWNER);
            assert!(row.is_some(), "forge in the copy");
            found = true;
        } else {
            saved.push(event);
        }
    }
    assert!(found);
    while let Some(event) = saved.pop() {
        store.events().push(event);
    }
    settle(&mut disk, &mut service);
    let report = service.upgrade_report().expect("check report");
    assert!(report.done);
    assert_eq!(golden::files::image_root(&mut disk.machine, 1).len(), 1, "scratch emptied");
    let (text, code) = temper_engine_shell::upgrade::lines("temper-engine", report, directories, b"/data/state");
    assert_eq!(code, 0, "{text}");
    let lines: Vec<_> = text.lines().collect();
    let opening = lines
        .iter()
        .position(|line| line.contains("registry commit, jobs and restores pass; opened in "))
        .expect(&text);
    let millis = lines[opening].split("opened in ").nth(1).expect("opening time").strip_suffix(" ms").expect("unit");
    assert!(millis.parse::<u64>().is_ok(), "{text}");
    assert!(lines[opening + 1].starts_with("temper-engine upgrade: forge 1 would catch up: "), "{text}");
    assert!(lines[opening + 1].contains("1 uncertain write"), "{text}");
    assert!(lines[opening + 1].contains("fresh reads"), "CatchUp was routed before the snapshot: {text}");
    assert!(
        lines.contains(&concat!(
            "temper-engine upgrade: worker local may not stay: wires: ",
            "wire smith-pieces: the worker's layout 52a2d3c56ef3b207 is not the engine's ddee67dd72728029, ",
            "and pieces cross as written",
        )),
        "{text}"
    );
    assert!(text.ends_with("workers may stay: no\n"), "{text}");
    golden::files::unchanged(&before, &golden::files::image_root(&mut disk.machine, 0));
}
