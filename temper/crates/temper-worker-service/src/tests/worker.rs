use super::fixtures;
use crate::worker_settings;
use fixtures::worker_peers::*;
use smith_channel::Record;

#[test]
fn the_link_s_credential_names_temper_s_wire() {
    let settings = fixtures::worker_settings();
    let files = fixtures::worker_files();
    let secret = files.contents(&settings.jig.secret).unwrap();
    let payload = worker_settings::payload_limits(&fixtures::worker_limits()).unwrap();
    let wires = worker_settings::wires(&payload, &[]).unwrap();
    let credential = worker_settings::credential(&settings, secret, wires.application);
    assert_eq!(credential.application.spoken.len(), 1);
    assert_eq!(credential.application.spoken.get(0), Some(&temper_protocol_worker_wire::spoken(&[])));
    assert_eq!(credential.secret.expose(), b"worker-secret-value");
    assert_eq!(credential.name.as_ref(), b"worker-a");
}

#[test]
fn the_worker_sizes_each_part_from_its_payload_codec() {
    let mut settings = fixtures::worker_settings();
    settings.jig.graces.drain_grace = Duration::from_millis(73);
    let agent = fixtures::worker_agent();
    let limits = fixtures::worker_limits();
    let prepared = worker_settings::prepare(&settings, &agent, &limits, &[]).unwrap();
    assert_eq!(prepared.root.host.slots, 1);
    assert_eq!(prepared.root.drain, settings.jig.graces.drain);
    assert_eq!(prepared.root.drain_grace, settings.jig.graces.drain_grace);
    assert_eq!(prepared.root.stop_bound, settings.jig.stop_bound);
    assert_eq!(prepared.root.after_grace, Duration::from_secs(30));
    assert_eq!(prepared.root.checkout.repositories, 1);
    assert_eq!(prepared.prefix, (3_u64 << 60_u32) + (1_u64 << 48_u32));
    assert_eq!(u64::from(prepared.link.sizes.items), v1::Items::encoded_bound(&prepared.payload).unwrap());
    assert_eq!(prepared.payload.repository_git_some, 4096);
}

#[test]
fn a_workspace_start_carries_one_path_per_directory() {
    use smith_host_domain as smith;
    let agent = fixtures::worker_agent();
    let mut start = decoded_chat_start(&agent);
    let mut directories = skein_lib::List::with_capacity(2);
    for (token, name, writable) in [(73, b"second".as_slice(), true), (41, b"first".as_slice(), false)] {
        directories
            .push(smith::Directory {
                results: None,
                hooks: None,
                root: Token::new(token),
                name: name.into(),
                host: Box::new([]),
                writable,
                git: true,
                conflicts: Box::new([]),
            })
            .unwrap();
    }
    start.directories = directories.into_boxed();
    let table = crate::worker::credentials::Table::new(0, 0);
    let values = crate::worker::start_values(&table, &mut start, b"/worker", fixtures::NOW).unwrap();
    assert_eq!(
        values.paths.as_ref(),
        [Box::from(b"/worker/workspaces/73/second".as_slice()), Box::from(b"/worker/workspaces/41/first".as_slice()),]
    );
    assert_eq!(
        start.directories[0].results.as_deref(),
        Some(b"/worker/workspaces/73/second/.git/smith-check".as_slice())
    );
    assert_eq!(start.directories[1].results, None);
    let frame = encode_grants(*start, values, &agent).expect("two prepared directories encode with their paths");
    let offset = frame.bytes().len() - usize::try_from(frame.body_len()).unwrap();
    let decoded =
        smith_channel::Start::decode(&agent.limits.bodies, &mut Reader::new(&frame.bytes()[offset..])).unwrap();
    let directories = decoded.workspace.unwrap().directories;
    assert_eq!(
        directories.get(0).unwrap().results.as_deref(),
        Some(b"/worker/workspaces/73/second/.git/smith-check".as_slice())
    );
    assert_eq!(directories.get(1).unwrap().results, None);
}

#[test]
fn a_start_fits_against_the_prepared_workspaces_conflicts_and_schema_costs() {
    use smith_domain_run as run;
    let mut agent = fixtures::worker_agent();
    agent.run_limits.schema_costs.finish_text = 123;
    let mut start = decoded_chat_start(&agent);
    let mut charter = start.charter.into_value();
    charter.brief.sections = Box::new([run::Section { title: b"CI".as_slice().into(), text: repeated(b'x', 2400) }]);
    let workspace = run::Workspace {
        directories: Box::new([run::Directory {
            results: None,
            hooks: None,
            root: Token::new(73),
            name: b"work".as_slice().into(),
            host: Box::default(),
            writable: true,
            git: true,
            conflicts: Box::new([b"src/conflicted.rs".as_slice().into()]),
        }]),
    };
    let base = agent.run_limits;
    let non_brief =
        base.host_part.checked_sub(u64::from(run::brief_room(&charter, Some(&workspace), &base).unwrap())).unwrap();
    agent.run_limits.host_part = non_brief.checked_add(256).unwrap();
    start.directories = Box::new([smith_host_domain::Directory {
        results: None,
        hooks: None,
        root: Token::new(73),
        name: b"work".as_slice().into(),
        host: Box::default(),
        writable: true,
        git: true,
        conflicts: Box::new([b"src/conflicted.rs".as_slice().into()]),
    }]);
    start.charter = smith_host_domain::Charter::new(charter, agent.host_limits.charter_bytes).unwrap();
    let mut start = crate::worker::fit_start(*start, &agent);
    let charter = start.charter.value();
    assert_eq!(run::brief_room(charter, Some(&workspace), &agent.run_limits), Some(256));
    assert!(run::brief_bytes(&charter.brief).unwrap() <= 256);
    assert!(charter.brief.sections[0].text.ends_with(b" bytes; whole: read_ci]\n"));
    let table = crate::worker::credentials::Table::new(0, 0);
    let values = crate::worker::start_values(&table, &mut start, b"/worker", fixtures::NOW).unwrap();
    encode_grants(start, values, &agent).expect("the fitted start encodes with its prepared workspace");
}

#[test]
fn a_start_caps_each_model_to_its_endpoints_output() {
    use jig_domain_link::EndpointBound;
    use smith_domain_run::charter::Endpoint;

    // Catalogue and receiving declarations from domain/agent/charter.md, 5.
    const CATALOGUE_OUTPUT: u32 = 128_000;
    const AGENT_OUTPUT: u32 = 48_000;
    const OTHER_OUTPUT: u32 = AGENT_OUTPUT / 2;
    const BELOW_OUTPUT: u32 = AGENT_OUTPUT - 1;
    const WINDOW: u32 = 1_048_576;

    let mut agent = fixtures::worker_agent();
    agent.endpoints = two_endpoints();
    agent.bounds.endpoints = Box::new([
        EndpointBound { endpoint: 1, window: WINDOW, output: AGENT_OUTPUT },
        EndpointBound { endpoint: 2, window: WINDOW, output: OTHER_OUTPUT },
    ]);
    let mut charter = fixtures::charter();
    charter.llm.account = Some(0); // The scripted Smith start's grant.
    charter.llm.window = WINDOW;
    charter.llm.output = CATALOGUE_OUTPUT;
    let mut exact = charter.llm.clone();
    exact.model = b"exact".as_slice().into();
    exact.output = AGENT_OUTPUT;
    let mut below = exact.clone();
    below.model = b"below".as_slice().into();
    below.output = BELOW_OUTPUT;
    let mut other = charter.llm.clone();
    other.model = b"other".as_slice().into();
    other.endpoint = Endpoint(2);
    charter.models = Box::new([exact, below, other]);
    agent.run_limits.models = u32::try_from(charter.models.len()).unwrap();
    let (run, mut start) = chat_start();
    start.charter = smith_protocol_channel::encode_charter(&charter, &agent.limits.charter, &agent.endpoints).unwrap();
    let start = crate::worker_route::decode(run, start, &agent).expect("the host decodes the start");
    let start = crate::worker::fit_start(*start, &agent);
    let values = smith_host_protocol::Values { paths: Box::default(), credentials: Box::default() };
    let frame = encode_grants(start, values, &agent).expect("the start encodes for Smith");
    let offset = frame.bytes().len() - usize::try_from(frame.body_len()).unwrap();
    let received =
        smith_channel::Start::decode(&agent.limits.bodies, &mut Reader::new(&frame.bytes()[offset..])).unwrap();
    let received = smith_protocol_channel::decode_charter(&received.charter, &agent.limits.charter, &agent.endpoints)
        .expect("Smith decodes the delivered charter");

    charter.llm.output = AGENT_OUTPUT;
    charter.models[2].output = OTHER_OUTPUT;
    assert_eq!(received, charter, "only the main and second endpoint's over-limit outputs change");
    smith_admits(received, &agent);
}

fn smith_admits(charter: smith_domain_run::Charter, agent: &crate::settings::Agent) {
    use skein_lib::{Env, List, Queue};
    use smith_domain as smith;
    use smith_domain_run::charter::Endpoint;

    let count = u32::try_from(agent.bounds.endpoints.len()).unwrap();
    let mut endpoints = List::with_capacity(count);
    let mut declarations = List::with_capacity(count);
    for bound in &agent.bounds.endpoints {
        let endpoint = Endpoint(bound.endpoint);
        endpoints.push(endpoint).unwrap();
        declarations
            .push(smith::EndpointLimits {
                endpoint,
                window: bound.window,
                output: bound.output,
                protocol_allowance: 0,
                head: Duration::from_secs(60),
                idle: Duration::from_secs(30),
            })
            .unwrap();
    }
    let config = smith::Config {
        endpoints: endpoints.into_boxed(),
        limits: declarations.into_boxed(),
        programs: Box::default(),
    };
    let limits = smith::Limits { run: agent.run_limits, ..smith_agent_world::LIMITS };
    let mut domain = smith::Domain::new(&limits, config, true, 7);
    let env = Env { limits, now: fixtures::NOW, wall: Wall::EPOCH };
    let mut out = Queue::uncapped();
    smith::step(&mut domain, &env, smith::Event::Start(smith_agent_world::fixture::start(charter, true)), &mut out);
    let first = out.pop();
    let Some(smith::Request::Admitted { .. }) = first else { panic!("Smith's start: {first:?}") };
}

use jig_domain_host as hub;
use jig_protocol_worker_link as link;
use jig_protocol_worker_wire::Part;
use skein_io as io;
use skein_lib::{Duration, Reader, Secret, Time, Token, Wall};
use temper_protocol_worker_wire::v1;
use temper_worker_domain::{self as root, wire};

#[test]
fn an_assignment_with_items_reaches_the_root_decoded_with_its_save() {
    let mut worker = fixtures::worker();
    worker.link(fixtures::NOW, fixtures::repository_assignment());
    let root::Event::Assign { assignment, items } = worker.engine.pop().unwrap() else {
        panic!("assignment with items");
    };
    let mut expected = fixtures::one_repository();
    expected.repositories[0].save = Some(b"temper/saved-7".as_slice().into());
    expected.repositories[0].qualified = Some("acme/app".into());
    assert_eq!(items.unwrap(), expected);
    assert!(assignment.assignment.save);
    assert_eq!(assignment.assignment.workspace.unwrap().workstream, 7);
}

#[test]
fn undecodable_items_refuse_the_start_as_invalid_naming_them() {
    let mut peer = LinkPeer::new();
    let mut worker = fixtures::started_worker().worker;
    peer.open(&mut worker);
    let link::Request::Down { down, .. } = fixtures::repository_assignment() else { panic!("assignment") };
    worker.link(
        fixtures::NOW,
        link::Request::Down { down, parts: Box::new([Part { token: Token::new(0), bytes: Box::new([255]) }]) },
    );
    let (up, parts) = peer.answer(&mut worker);
    let hub::LinkUp::Answer { answer, .. } = up else { panic!("refused answer") };
    assert_eq!(
        answer.ending,
        hub::Ending::Refused(hub::Refusal::Invalid(hub::Invalid::Start {
            cause: hub::StartCause::Other,
            why: b"workspace items".as_slice().into()
        }))
    );
    assert!(parts.is_empty());
    assert_eq!(worker.root.host().hosted(), 0);
}

#[test]
fn an_answer_goes_up_with_its_left_and_saved_parts() {
    let mut peer = LinkPeer::new();
    let mut worker = fixtures::started_worker().worker;
    peer.open(&mut worker);
    let hub::LinkUp::Answer { run, attempt, answer } = fixtures::answer(hub::Ending::Parked {
        work: hub::Work { left: Some(Token::new(11)), saved: Some(Token::new(12)) },
    }) else {
        panic!("answer")
    };
    worker.route(root::Request::Answer {
        run,
        attempt,
        answer,
        preparation: None,
        work: wire::Work {
            unhanded: Box::new([]),
            unhanded_more: 0,
            documents: None,
            replayed: Box::new([]),
            landed: Box::new([wire::Landed { tag: 3, commit: [7; 32], checked: true }]),
            saved: Some(Box::new([wire::SavedRepository { tag: 3, from_saved: true, landing: wire::Landing::Moved }])),
        },
    });
    let (up, parts) = peer.answer(&mut worker);
    let hub::LinkUp::Answer { run, attempt, answer } = up else { panic!("answer crossed") };
    assert_eq!((run, attempt), (Token::new(7), Token::new(2)));
    let hub::Ending::Parked { work } = answer.ending else { panic!("parked") };
    assert_eq!(parts.len(), 2);
    assert_eq!(work.left, Some(parts[0].token));
    assert_eq!(work.saved, Some(parts[1].token));
    let left = v1::Left::decode(&fixtures::wire_limits(), &mut Reader::new(&parts[0].bytes)).unwrap();
    let saved = v1::Saved::decode(&fixtures::wire_limits(), &mut Reader::new(&parts[1].bytes)).unwrap();
    assert_eq!((left.landed.get(0).unwrap().tag, left.landed.get(0).unwrap().commit), (3, [7; 32]));
    let row = saved.repositories.get(0).unwrap();
    assert_eq!((row.tag, row.from_saved, &row.landing), (3, true, &v1::Landing::Moved));
}

#[test]
fn a_git_identity_s_value_lands_in_the_identities_table_only() {
    let mut worker = fixtures::worker();
    worker.link(fixtures::NOW, fixtures::application_value(1, 2, b"tok-2"));
    worker.link(fixtures::NOW, fixtures::application_value(1, 1, b"tok-1"));
    assert_eq!(
        worker.identities.newest(1, fixtures::NOW),
        Some(&crate::identities::Value::Forgejo(fixtures::identity(b"tok-2")))
    );
    assert_eq!(worker.values.value(1, 2, fixtures::NOW), None);
    assert!(worker.events.is_empty(), "values stay below the root");
    worker.link(
        fixtures::NOW,
        link::Request::Value {
            account: 1,
            generation: 3,
            expires: Time::from_nanos(u64::MAX),
            value: link::GrantValue::Application { secret: Secret::new(Box::new([255])) },
        },
    );
    assert_eq!(worker.undecodable_values, 1);
    assert_eq!(worker.identities.newest(1, fixtures::NOW), None);
}

#[test]
fn the_agent_runs_as_temper_agent_with_no_credential_in_its_environment() {
    let mut worker = fixtures::started_worker().worker;
    worker.link(fixtures::NOW, fixtures::chat_assignment());
    let (_, launched) = fixtures::spawn(&mut worker);
    assert_eq!(launched.program.as_ref(), fixtures::PINNED_TEMPER);
    assert_eq!(
        launched.args.as_ref(),
        [Box::from(&b"internal"[..]), Box::from(&b"agent"[..]), Box::from(fixtures::PINNED_AGENT_JSON)]
    );
    assert_eq!(launched.root, io::kernel::Fd::new(9));
    assert!(launched.env.is_empty(), "no credential reaches an agent");
}

// jig/docs/design/domain/hosts/README.md, 5.1: one read, endpoint and account, without a run slot.
const LIST_READ: u64 = 71;
const LIST_ENDPOINT: u32 = 0;
const LIST_ACCOUNT: u32 = 1;
const LIST_GENERATION: u64 = 2;

fn list_grant(form: jig_domain_link::Form) -> jig_domain_link::Grant {
    jig_domain_link::Grant { account: LIST_ACCOUNT, generation: LIST_GENERATION, valid: Duration::from_nanos(10), form }
}

#[test]
fn list_reads_launch_temper_without_credentials_or_a_run_slot() {
    use crate::worker::credentials::{Scheme, Value};
    for (scheme, form, dump, environment) in [
        (Scheme::Key, jig_domain_link::Scheme::Key, None, Box::<[Box<[u8]>]>::default()),
        (Scheme::Bearer, jig_domain_link::Scheme::Bearer, None, Box::default()),
        (
            Scheme::Key,
            jig_domain_link::Scheme::Key,
            Some(b"/request-dumps".as_slice()),
            Box::new([Box::from(b"TEMPER_INTERNAL_DUMP_LLM=/request-dumps".as_slice())]),
        ),
    ] {
        let mut worker = fixtures::started_worker().worker;
        let mut peer = LinkPeer::new();
        peer.open(&mut worker);
        worker.link(
            fixtures::NOW,
            link::Request::Down { down: hub::LinkDown::Sources { sources: Box::new([]) }, parts: Box::new([]) },
        );
        if let Some(directory) = dump {
            worker.dump_llm(directory);
        }
        worker
            .values
            .granted(
                LIST_ACCOUNT,
                LIST_GENERATION,
                Value { scheme, token: Secret::new(b"list-fixture-key".as_slice().into()) },
                Time::from_nanos(10),
            )
            .unwrap();
        worker.link(
            fixtures::NOW,
            link::Request::Down {
                down: hub::LinkDown::ReadList {
                    read: LIST_READ,
                    endpoint: LIST_ENDPOINT,
                    grant: list_grant(jig_domain_link::Form::Credential(form)),
                },
                parts: Box::new([]),
            },
        );
        let (_, launched) = fixtures::spawn(&mut worker);
        assert_eq!(launched.program.as_ref(), fixtures::PINNED_TEMPER);
        assert_eq!(
            launched.args.as_ref(),
            [
                Box::from(b"--list".as_slice()),
                Box::from(b"internal".as_slice()),
                Box::from(b"agent-list".as_slice()),
                Box::from(fixtures::PINNED_AGENT_JSON),
            ]
        );
        assert_eq!(launched.env.as_ref(), environment.as_ref());
        assert_eq!(launched.root, io::kernel::Fd::new(9));
        assert_eq!(launched.dir.as_ref(), b".");
        assert_eq!(worker.root.host().hosted(), 0, "a list takes no slot");
    }
}

#[test]
fn a_one_argument_agent_lists_with_its_configuration_alone() {
    use crate::worker::credentials::{Scheme, Value};
    let mut settings = fixtures::worker_settings();
    settings.jig.agent.as_mut().expect("checked worker agent").arguments = Box::new([Box::from(fixtures::AGENT_JSON)]);
    settings.jig.agent.as_mut().expect("checked worker agent").configuration = Box::from(fixtures::AGENT_JSON);
    let mut worker = crate::Worker::new(
        &settings,
        &fixtures::worker_agent(),
        &fixtures::worker_limits(),
        &fixtures::worker_files(),
        crate::WorkerRuntime {
            reach: Err(b"stock fence not prepared".as_slice().into()),
            root: io::kernel::Fd::new(9),
            path: b"/worker".as_slice().into(),
            agent: fixtures::pinned_agent(settings.jig.agent.as_ref().expect("checked worker agent")),
        },
        7,
        fixtures::schemas(),
    )
    .unwrap();
    worker
        .values
        .granted(
            LIST_ACCOUNT,
            LIST_GENERATION,
            Value { scheme: Scheme::Key, token: Secret::new(b"list-fixture-key".as_slice().into()) },
            Time::from_nanos(10),
        )
        .unwrap();
    worker.route(root::Request::ReadList {
        read: LIST_READ,
        endpoint: LIST_ENDPOINT,
        grant: list_grant(jig_domain_link::Form::Credential(jig_domain_link::Scheme::Key)),
    });
    let (_, launched) = fixtures::spawn(&mut worker);
    assert_eq!(launched.program.as_ref(), fixtures::PINNED_TEMPER);
    assert_eq!(launched.args.as_ref(), [Box::from(b"--list".as_slice()), Box::from(fixtures::PINNED_AGENT_JSON)]);
}

#[test]
fn reads_without_a_usable_launch_or_grant_fail_without_io() {
    use crate::worker::credentials::{Scheme, Value};
    use jig_domain_link::{Form, ListFailure, ListOutcome, Scheme as GrantScheme};
    let own: &[&[u8]] = &[b"internal", b"agent", fixtures::AGENT_JSON];
    let key = Form::Credential(GrantScheme::Key);
    for (words, generation, scheme, expires, form) in [
        (&[b"/custom".as_slice()][..], LIST_GENERATION, Scheme::Key, 10, key),
        (&[b"internal".as_slice(), b"agent", b"relative.json"][..], LIST_GENERATION, Scheme::Key, 10, key),
        (
            &[b"internal".as_slice(), b"agent", fixtures::AGENT_JSON, b"extra"][..],
            LIST_GENERATION,
            Scheme::Key,
            10,
            key,
        ),
        (own, 1, Scheme::Key, 10, key),
        (own, LIST_GENERATION, Scheme::Bearer, 10, key),
        (own, LIST_GENERATION, Scheme::Key, 0, key),
        (own, LIST_GENERATION, Scheme::Key, 10, Form::Application),
        (own, LIST_GENERATION, Scheme::Key, 10, Form::Program(jig_domain_link::SourceName::new(b"source").unwrap())),
    ] {
        let mut settings = fixtures::worker_settings();
        let mut arguments = skein_lib::List::with_capacity(u32::try_from(words.len()).unwrap());
        for word in words {
            arguments.push(Box::from(*word)).unwrap();
        }
        settings.jig.agent.as_mut().expect("checked worker agent").arguments = arguments.into_boxed();
        let mut worker = crate::Worker::new(
            &settings,
            &fixtures::worker_agent(),
            &fixtures::worker_limits(),
            &fixtures::worker_files(),
            crate::WorkerRuntime {
                reach: Err(b"stock fence not prepared".as_slice().into()),
                root: io::kernel::Fd::new(9),
                path: b"/worker".as_slice().into(),
                agent: fixtures::pinned_agent(settings.jig.agent.as_ref().expect("checked worker agent")),
            },
            7,
            fixtures::schemas(),
        )
        .unwrap();
        worker
            .values
            .granted(
                LIST_ACCOUNT,
                generation,
                Value { scheme, token: Secret::new(b"list-fixture-key".as_slice().into()) },
                Time::from_nanos(expires),
            )
            .unwrap();
        worker.route(root::Request::ReadList { read: LIST_READ, endpoint: LIST_ENDPOINT, grant: list_grant(form) });
        assert_eq!(
            worker.events.pop(),
            Some(root::Event::ListRead { read: LIST_READ, outcome: ListOutcome::Failed(ListFailure::Agent) }),
            "{words:?}"
        );
        assert!(worker.io().is_empty(), "an unusable read spawns nothing: {words:?}");
    }
}

#[test]
fn a_worker_s_secret_is_read_and_checked_at_its_path() {
    use jig_protocol_config::{Path, Problem, Segment, What};
    let empty = crate::settings::Files { entries: skein_lib::List::with_capacity(0) };
    for (row, files, secret_bound, expected) in
        [("missing", empty, 64, What::Unreadable), ("too long", fixtures::worker_files(), 1, What::Bound)]
    {
        let mut settings = fixtures::worker_settings();
        settings.jig.limits.as_mut().expect("checked worker limits").link.secret = secret_bound;
        let problem = crate::Worker::new(
            &settings,
            &fixtures::worker_agent(),
            &fixtures::worker_limits(),
            &files,
            crate::WorkerRuntime {
                reach: Err(b"stock fence not prepared".as_slice().into()),
                root: io::kernel::Fd::new(9),
                path: b"/worker".as_slice().into(),
                agent: fixtures::pinned_agent(settings.jig.agent.as_ref().expect("checked worker agent")),
            },
            7,
            fixtures::schemas(),
        )
        .unwrap_err();
        assert_eq!(
            problem.problems.get(0),
            Some(&Problem {
                path: Path::root().member(b"workers").child(Segment::Index(0)).member(b"secret"),
                what: expected,
            }),
            "{row}"
        );
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "the fixture pins the cancellation records and their end together")]
fn the_worker_demands_each_cancellation_record_and_end() {
    use smith_domain_run as run;
    let mut worker = fixtures::started_worker().worker;
    let mut peer = AgentPeer::start(&mut worker);
    let opening_reads = peer.stdout_demands;
    assert!(peer.consumed_frames().is_empty(), "admission waits below Worker for Read");
    assert!(peer.worker_read.is_none());
    peer.read(&mut worker);
    assert_eq!(peer.consumed_frames().as_ref(), [ADMITTED], "Read must consume the queued admission");
    assert!(peer.stdout_demands > opening_reads, "admission is consumed through actual stdout demands");

    // A real demand waits through a Send/Cancel and is then spent by Live.
    peer.read(&mut worker);
    assert!(peer.worker_read.is_some(), "Read leaves a real stdout demand pending");
    let waiting = (peer.consumed, peer.stdout_demands, peer.worker_read);
    AgentPeer::send(&mut worker, smith_host_domain::Down::Cancel);
    peer.settle(&mut worker);
    let Some(smith_protocol_channel::Heard::Cancel) = peer.events.pop() else {
        panic!("agent receives Cancel");
    };
    assert!(peer.events.is_empty(), "one Cancel reaches the real agent peer");
    assert_eq!(
        (peer.consumed, peer.stdout_demands, peer.worker_read),
        waiting,
        "Cancel preserves the outstanding demand"
    );
    assert!(
        peer.component
            .send_live(
                smith_protocol_channel::Piece {
                    kind: smith_protocol_channel::PieceKind::Text,
                    turn: 1,
                    retry: 0,
                    offset: 0,
                    bytes: b"last text"
                },
                AGENT_OWNER,
                &mut peer.events,
                &mut peer.out,
            )
            .unwrap()
    );
    peer.settle(&mut worker);
    assert_eq!(peer.consumed_frames().as_ref(), [ADMITTED, LIVE]);
    assert!(peer.worker_read.is_none(), "Live spends exactly one demand");

    let agent = fixtures::worker_agent();
    let body = cancellation_turn();
    let turn = smith_protocol_channel::decode_turn(&body, 1, &agent.limits.transcript, &agent.endpoints).unwrap();
    peer.component
        .send_turn(1, None, run::Spend::ZERO, true, &turn, AGENT_OWNER, &mut peer.events, &mut peer.out)
        .unwrap();
    peer.component
        .send_answer(
            fixtures::NOW,
            run::Answer::Failed { failure: run::RunFailure::Cancelled, spent: run::Spend::ZERO, turns: 1 },
            None,
            Box::default(),
            AGENT_OWNER,
            &mut peer.events,
            &mut peer.out,
        )
        .unwrap();
    let held = (peer.consumed, peer.stdout_demands);
    peer.settle(&mut worker);
    assert_eq!(
        (peer.consumed, peer.stdout_demands),
        held,
        "queued final records cannot consume even a header without Read"
    );
    assert_eq!(peer.consumed_frames().as_ref(), [ADMITTED, LIVE]);
    assert!(!peer.worker_bytes.is_empty(), "final Turn and Answer are held below Worker");
    let mut written = peer.writes.iter().rev();
    assert_eq!(written.next().unwrap().0, ANSWER, "both final frames reached the byte stream");
    assert_eq!(written.next().unwrap().0, TURN);

    peer.read(&mut worker);
    assert_eq!(peer.consumed_frames().as_ref(), [ADMITTED, LIVE, TURN]);
    assert!(peer.worker_read.is_none());
    assert_eq!(
        (peer.input_finishes, peer.ends, peer.output_closes),
        (0, 0, 0),
        "Turn cannot also deliver Answer or end"
    );
    let after_turn = (peer.consumed, peer.stdout_demands, peer.worker_bytes.len());
    peer.settle(&mut worker);
    assert_eq!(
        (peer.consumed, peer.stdout_demands, peer.worker_bytes.len()),
        after_turn,
        "the second frame stays untouched"
    );

    peer.read(&mut worker);
    assert_eq!(peer.consumed_frames().as_ref(), [ADMITTED, LIVE, TURN, ANSWER]);
    assert_eq!(
        (peer.input_finishes, peer.ends, peer.output_closes),
        (1, 0, 0),
        "the real Answer finishes stdin, leaving end for Read"
    );
    assert!(peer.worker_read.is_none());
    let reads_before_end = peer.stdout_demands;
    peer.read(&mut worker);
    assert_eq!((peer.ends, peer.output_closes), (1, 1), "one demanded end closes stdout");
    assert_eq!(peer.stdout_demands, reads_before_end + 1, "one actual IO demand receives EOF");
    assert_eq!(peer.consumed, peer.written, "all queued bytes were demanded");
    peer.settle(&mut worker);
    assert_eq!((peer.ends, peer.output_closes), (1, 1), "end settles only once");
}

#[test]
fn worker_preparation_refuses_a_program_path_past_capacity() {
    use crate::settings::{Adapter, PROGRAM_PATH_BYTES, Program};
    let (settings, mut agent, limits) = program_worker_settings();
    agent.programs = Box::new([Program {
        adapter: Adapter::ClaudeCode,
        path: Box::new([b'/'; PROGRAM_PATH_BYTES + 1]),
        directory: Box::new([b'/'; PROGRAM_PATH_BYTES]),
    }]);
    worker_settings::prepare(&settings, &agent, &limits, &[]).unwrap_err();
}

#[test]
fn start_and_renewal_require_the_declared_form_and_live_generation() {
    use crate::worker::credentials::{Scheme, Table, Value};
    use smith_host_domain as smith;
    let agent = fixtures::worker_agent();
    let forms = [smith::Form::Credential(smith::Scheme::Bearer), smith::Form::Credential(smith::Scheme::Key)];
    for (scheme, expected) in [(Scheme::Bearer, forms[0]), (Scheme::Key, forms[1])] {
        let mut table = Table::new(1, 64);
        for generation in [2, 3] {
            table
                .granted(
                    7,
                    generation,
                    Value { scheme: scheme.clone(), token: Secret::new(b"credential".as_slice().into()) },
                    Time::from_nanos(9),
                )
                .unwrap();
        }
        for (number, generation, now, live) in
            [(7, 2, 8, true), (7, 3, 8, true), (7, 1, 8, false), (7, 3, 9, false), (8, 3, 8, false)]
        {
            for form in forms {
                let grant = smith::Grant { account: number, generation, valid: Duration::from_secs(5), form };
                let now = Time::from_nanos(now);
                let mut start = decoded_chat_start(&agent);
                start.grants = Box::new([grant]);
                let opening = crate::worker::start_values(&table, &mut start, b"/worker", now);
                let renewal = crate::worker::grant_value(&table, grant, now);
                let accepted = live && form == expected;
                assert_eq!(opening.is_some(), accepted, "start {grant:?} at {now:?}");
                assert_eq!(renewal.is_some(), accepted, "renewal {grant:?} at {now:?}");
                if let Some(values) = opening {
                    assert_eq!(smith_host_protocol::grant_form(&values.credentials[0]).unwrap(), form);
                    encode_grants(*start, values, &agent).unwrap();
                }
            }
        }
    }
}

#[test]
fn a_program_grant_lends_only_its_validated_name_without_a_table_entry() {
    use smith_host_domain as smith;
    let agent = fixtures::worker_agent();
    let table = crate::worker::credentials::Table::new(0, 0);
    for size in [0, 1, smith::SourceName::BYTES, smith::SourceName::BYTES + 1] {
        let bytes = repeated(b'a', size);
        let Some(name) = smith::SourceName::new(&bytes) else {
            assert!(size == 0 || size > smith::SourceName::BYTES);
            continue;
        };
        let grant = smith::Grant {
            account: 17,
            generation: 4,
            valid: Duration::from_secs(6),
            form: smith::Form::Program(name),
        };
        let mut start = decoded_chat_start(&agent);
        start.grants = Box::new([grant]);
        let values = crate::worker::start_values(&table, &mut start, b"/worker", Time::ZERO).unwrap();
        assert_eq!(values.credentials.as_ref(), [smith_protocol_channel::GrantValue::Program(bytes.clone())]);
        assert_eq!(crate::worker::grant_value(&table, grant, Time::ZERO).unwrap().credentials, values.credentials);
        let encoded = encode_grants(*start, values, &agent).unwrap();
        let body = &encoded.bytes()[encoded.bytes().len() - usize::try_from(encoded.body_len()).unwrap()..];
        let decoded = smith_channel::Start::decode(&agent.limits.bodies, &mut Reader::new(body)).unwrap();
        let value = decoded.grants.get(0).unwrap();
        assert_eq!((value.account, value.generation, value.valid), (grant.account, grant.generation, grant.valid));
        let smith_channel::GrantValue::Program(value) = &value.value else { panic!("only a program name") };
        assert_eq!(value.name.as_ref(), bytes.as_ref());
        let mut mismatched = decoded_chat_start(&agent);
        mismatched.grants = Box::new([grant]);
        let wrong = smith_host_protocol::Values {
            paths: Box::default(),
            credentials: Box::new([smith_protocol_channel::GrantValue::Bearer(Box::default())]),
        };
        encode_grants(*mismatched, wrong, &agent).unwrap_err();
    }
    for bytes in [b"UPPER".as_slice(), b"slash/name", b"claude_code"] {
        assert!(smith::SourceName::new(bytes).is_none());
    }
}

fn two_endpoints() -> smith_protocol_channel::Endpoints {
    let mut endpoints = skein_lib::List::with_capacity(2);
    for (name, number) in [(b"fake".as_slice(), 1), (b"other", 2)] {
        endpoints
            .push(smith_protocol_channel::Endpoint { name: name.into(), number, dialect: fixtures::DIALECT })
            .unwrap();
    }
    smith_protocol_channel::Endpoints::new(endpoints)
}

#[test]
fn multiple_models_and_providers_preserve_the_supplied_grant_list() {
    use smith_host_domain as smith;
    let mut agent = fixtures::worker_agent();
    agent.endpoints = two_endpoints();
    let mut charter = decoded_chat_start(&agent).charter.into_value();
    let mut main = charter.llm.clone();
    main.account = Some(7);
    let mut alternative = main.clone();
    alternative.model = b"alternative".as_slice().into();
    let mut other = main.clone();
    other.account = Some(19);
    other.endpoint.0 = 2;
    charter.llm = main;
    charter.models = Box::new([alternative, other]);
    let charter = smith_protocol_channel::encode_charter(&charter, &agent.limits.charter, &agent.endpoints).unwrap();
    let grants = [
        jig_domain_link::Grant {
            account: 19,
            generation: 8,
            valid: Duration::from_secs(11),
            form: jig_domain_link::Form::Credential(jig_domain_link::Scheme::Key),
        },
        jig_domain_link::Grant {
            account: 7,
            generation: 3,
            valid: Duration::from_secs(5),
            form: jig_domain_link::Form::Credential(jig_domain_link::Scheme::Bearer),
        },
        jig_domain_link::Grant {
            account: 99,
            generation: 1,
            valid: Duration::from_secs(6),
            form: jig_domain_link::Form::Application,
        },
    ];
    let start = crate::worker_route::decode(
        Token::new(31),
        hub::Start {
            tell_parts: false,
            parts: Box::default(),
            live: hub::LiveAsk::NONE,
            workspace: None,
            charter,
            activation: 2,
            identity: [3; 16],
            turns: Box::default(),
            answered: Box::default(),
            messages: Box::default(),
            grants: grants.into(),
        },
        &agent,
    )
    .unwrap();
    assert_eq!(start.charter.value().models.len(), 2);
    assert_eq!(
        start.grants.as_ref(),
        [
            smith::Grant {
                account: 19,
                generation: 8,
                valid: Duration::from_secs(11),
                form: smith::Form::Credential(smith::Scheme::Key)
            },
            smith::Grant {
                account: 7,
                generation: 3,
                valid: Duration::from_secs(5),
                form: smith::Form::Credential(smith::Scheme::Bearer)
            },
        ]
    );
}

#[test]
fn smith_channel_notices_keep_the_source_generation_and_optional_reset() {
    use smith_host_domain as smith;
    use smith_host_protocol::{ProcessEvent, Received};
    let owner = Token::new(32);
    for (notice, expected) in [
        (
            Received::Message { message: smith_host_domain::Up::Unauthorized { account: 17, generation: 4 } },
            smith::Up::Unauthorized { account: 17, generation: 4 },
        ),
        (
            Received::Message { message: smith_host_domain::Up::Limited { account: 17, reset: None } },
            smith::Up::Limited { account: 17, reset: None },
        ),
        (
            Received::Message { message: smith_host_domain::Up::Limited { account: 17, reset: Some(Duration::ZERO) } },
            smith::Up::Limited { account: 17, reset: Some(Duration::ZERO) },
        ),
        (
            Received::Message {
                message: smith_host_domain::Up::Limited { account: 17, reset: Some(Duration::from_secs(9)) },
            },
            smith::Up::Limited { account: 17, reset: Some(Duration::from_secs(9)) },
        ),
        (
            Received::Message {
                message: smith_host_domain::Up::Refused {
                    account: 17,
                    code: b"quota".as_slice().into(),
                    reason: b"provider refused".as_slice().into(),
                },
            },
            smith::Up::Refused {
                account: 17,
                code: b"quota".as_slice().into(),
                reason: b"provider refused".as_slice().into(),
            },
        ),
    ] {
        let actual = crate::worker_route::process(ProcessEvent::Channel { agent: owner, event: Box::new(notice) });
        assert_eq!(
            actual,
            Some(root::Event::Process(Box::new(smith::process::Event::Received { owner, message: expected })))
        );
    }
}

fn encode_grants(
    start: smith_host_domain::Start,
    values: smith_host_protocol::Values,
    agent: &crate::settings::Agent,
) -> Result<skein_channel::Frame, smith_host_protocol::Error> {
    smith_host_protocol::encode_start(
        start,
        smith_host_domain::Window { turns: agent.host_limits.turns, bytes: agent.host_limits.unacknowledged_bytes },
        values,
        &agent.limits.bodies,
        &agent.limits.charter,
        &agent.limits.transcript,
        &agent.endpoints,
    )
}

#[test]
fn key_values_reach_smith_at_their_bound_and_fit_the_workers_memory() {
    const SOURCE: u32 = 17;
    use crate::worker::credentials::{Scheme, Value};
    use smith_host_domain as smith;
    let mut settings = fixtures::worker_settings();
    settings.jig.limits.as_mut().expect("checked worker limits").token = 1;
    let key_bytes = settings
        .jig
        .limits
        .as_ref()
        .expect("checked worker limits")
        .token
        .min(jig_client_protocol_wire::CEILINGS.keyed_value_some);
    let agent = fixtures::worker_agent();
    let limits = fixtures::worker_limits();
    let files = fixtures::worker_files();
    let mut worker =
        crate::Worker::new(&settings, &agent, &limits, &files, fixtures::worker_runtime(), 7, fixtures::schemas())
            .unwrap();
    for generation in [2, 3] {
        worker
            .values
            .granted(
                SOURCE,
                generation,
                Value { scheme: Scheme::Key, token: Secret::new(repeated(b'k', usize::try_from(key_bytes).unwrap())) },
                Time::from_nanos(9),
            )
            .unwrap();
    }
    for size in [key_bytes - 1, key_bytes, key_bytes + 1] {
        let token = Secret::new(repeated(b'k', usize::try_from(size).unwrap()));
        let accepted = worker.values.granted(SOURCE, 3, Value { scheme: Scheme::Key, token }, Time::from_nanos(9));
        assert_eq!(accepted.is_ok(), size <= key_bytes);
        if accepted.is_err() {
            continue;
        }
        let mut start = decoded_chat_start(&agent);
        start.grants = Box::new([smith::Grant {
            account: SOURCE,
            generation: 3,
            valid: Duration::from_secs(5),
            form: smith::Form::Credential(smith::Scheme::Key),
        }]);
        let values = crate::worker::start_values(&worker.values, &mut start, b"/worker", Time::ZERO).unwrap();
        let encoded = encode_grants(*start, values, &agent).unwrap();
        let offset = encoded.bytes().len() - usize::try_from(encoded.body_len()).unwrap();
        let decoded =
            smith_channel::Start::decode(&agent.limits.bodies, &mut Reader::new(&encoded.bytes()[offset..])).unwrap();
        let smith_channel::GrantValue::Credential(value) = &decoded.grants.get(0).unwrap().value else {
            panic!("credential")
        };
        assert_eq!((&value.scheme), &smith_channel::Scheme::Key);
        assert_eq!(value.bytes.expose().len(), usize::try_from(size).unwrap());
    }
}

fn repeated(byte: u8, len: usize) -> Box<[u8]> {
    let mut bytes = skein_lib::bytes::zeroed(len);
    bytes.fill(byte);
    bytes
}

fn program_worker_settings() -> (crate::settings::Worker, crate::settings::Agent, worker_settings::Limits) {
    (fixtures::worker_settings(), fixtures::worker_agent(), fixtures::worker_limits())
}

#[test]
fn stopping_keeps_a_dial_until_the_root_sends_stop() {
    let mut stand = socket_stand();
    stand.worker.stop();
    stand.worker.link(fixtures::NOW, link::Request::Dial);
    let request = stand.worker.io().pop().expect("stopping worker still dials");
    let io::Request::Connect { addr, .. } = request else { panic!("dial reaches IO") };
    assert_eq!(addr, io::Addr::Ip(([127, 0, 0, 1], 7100).into()));
}

#[test]
fn linked_is_emitted_after_ready_at_each_opening() {
    let mut stand = socket_stand();
    assert!(stand.worker.notes().is_empty(), "never before Ready");
    LinkPeer::new().open(&mut stand.worker);
    let expected = crate::worker_alone::Note::Linked {
        worker: b"worker-a".as_slice().into(),
        address: Box::new(([127, 0, 0, 1], 7100).into()),
    };
    assert_eq!(stand.worker.notes().pop(), Some(expected));
    assert!(stand.worker.notes().is_empty());
    let owner = Token::new(
        worker_settings::prepare(
            &fixtures::worker_settings(),
            &fixtures::worker_agent(),
            &fixtures::worker_limits(),
            &[],
        )
        .unwrap()
        .prefix,
    );
    stand.worker.up(fixtures::NOW, io::Event::Closed { owner });
    assert_eq!(stand.worker.notes().pop(), Some(lost_note(link::Loss::Closed(skein_channel::Closed::Stream))));
    stand.worker.iterate(fixtures::NOW, Wall::EPOCH);
    let at = stand.worker.next_deadline().expect("redial");
    stand.worker.iterate(at, Wall::EPOCH);
    let Some(io::Request::Connect { .. }) = stand.worker.io().pop() else { panic!("redial before reopening") };
    LinkPeer::new().open(&mut stand.worker);
    assert_eq!(
        stand.worker.notes().pop(),
        Some(crate::worker_alone::Note::Linked {
            worker: b"worker-a".as_slice().into(),
            address: Box::new(([127, 0, 0, 1], 7100).into())
        })
    );
    assert!(stand.worker.notes().is_empty(), "one per opening");
}

#[test]
fn each_opening_refusals_text_reaches_the_shell_note_before_later_dials() {
    let mut stand = socket_stand();
    let text: Box<[u8]> = b"wire smith-charter: the worker states none".as_slice().into();
    for _ in 0_u8..2 {
        stand.worker.link(fixtures::NOW, link::Request::Refused { reason: 257, text: text.clone() });
        stand.worker.link(
            fixtures::NOW,
            link::Request::Fact { why: link::Loss::Closed(skein_channel::Closed::RefusedPeer(257)) },
        );
        assert_eq!(
            stand.worker.notes().pop(),
            Some(crate::worker_alone::Note::OpeningRefused { reason: 257, text: text.clone() })
        );
        assert!(stand.worker.notes().is_empty(), "the loss fact does not repeat the refusal");
        stand.worker.link(fixtures::NOW, link::Request::Dial);
        let Some(io::Request::Connect { .. }) = stand.worker.io().pop() else { panic!("redial reaches IO") };
    }
}

#[test]
fn refusals_are_notes_and_leave_later_dials_intact() {
    use skein_channel::Closed;
    let mut stand = socket_stand();
    for (why, reason) in [
        (Closed::RefusedPeer(256), crate::Refusal::Peer(256)),
        (Closed::RefusedPeer(257), crate::Refusal::Peer(257)),
        (Closed::RefusedPeer(258), crate::Refusal::Peer(258)),
        (Closed::RefusedPeer(259), crate::Refusal::Peer(259)),
        (Closed::RefusedPeer(260), crate::Refusal::Peer(260)),
        (Closed::RefusedPeer(261), crate::Refusal::Peer(261)),
        (Closed::RefusedPeer(42), crate::Refusal::Peer(42)),
        (Closed::RefusedHere(jig_protocol_worker_link::REFUSED_LIMITS), crate::Refusal::Terms),
        (Closed::RefusedHere(jig_protocol_worker_link::REFUSED_FRAMING), crate::Refusal::Malformed),
    ] {
        stand.worker.link(fixtures::NOW, link::Request::Fact { why: link::Loss::Closed(why) });
        assert_eq!(
            stand.worker.notes().pop(),
            Some(crate::worker_alone::Note::Refused {
                worker: b"worker-a".as_slice().into(),
                address: Box::new(([127, 0, 0, 1], 7100).into()),
                reason
            })
        );
        stand.worker.link(fixtures::NOW, link::Request::Dial);
        let Some(io::Request::Connect { .. }) = stand.worker.io().pop() else { panic!("redial reaches IO") };
    }
    stand.worker.link(fixtures::NOW, link::Request::Fact { why: link::Loss::Closed(Closed::Stream) });
    assert!(stand.worker.notes().is_empty());
}

pub(super) fn alone_service() -> crate::worker_alone::Service {
    let part = fixtures::part(&fixtures::worker_alone_document());
    crate::startup::worker_alone(
        part,
        &fixtures::files(),
        &fixtures::startup_agent(),
        fixtures::worker_runtime(),
        7,
        fixtures::schemas(),
    )
    .expect("worker alone prepared")
}

#[test]
fn a_worker_alone_has_no_engine_or_store_and_a_second_signal_aborts() {
    let mut service = alone_service();
    fixtures::assert_worker_only(&service);
    service.shutdown();
    assert!(service.worker.stopping());
    let mut drains = false;
    for event in &service.worker.events {
        if let root::Event::Shutdown { drain: true } = event {
            drains = true;
        }
    }
    assert!(drains);
    assert_eq!(service.end(), None);
    service.shutdown();
    assert_eq!(service.end(), Some(&crate::worker_alone::End::Aborted));
}

fn settle_worker_service(linked: bool) {
    let mut service = alone_service();
    let mut stand = socket_stand();
    let link_owner = Token::new(
        worker_settings::prepare(
            &fixtures::worker_settings(),
            &fixtures::worker_agent(),
            &fixtures::worker_limits(),
            &[],
        )
        .unwrap()
        .prefix,
    );
    if linked {
        LinkPeer::new().open(&mut stand.worker);
    } else {
        stand.worker.up(fixtures::NOW, io::Event::Failed { owner: link_owner, error: io::Error::Unreachable });
    }
    service.worker = stand.worker;
    service.shutdown();
    stand.worker = service.worker;
    let now = if linked { fixtures::NOW } else { fixtures::NOW.saturating_add(Duration::from_secs(60)) };
    for _ in 0_u16..1000 {
        stand.worker.iterate(now, Wall::EPOCH);
        let mut link_right = None;
        // The link's Close is answered by its socket owner, as IO would.
        for _ in 0..stand.worker.io().len() {
            let request = stand.worker.io().pop().unwrap();
            match request {
                io::Request::Close { .. } | io::Request::CloseAfterFlush { .. } | io::Request::Abort { .. } => {
                    stand.worker.up(now, io::Event::Closed { owner: link_owner });
                }
                io::Request::Connect { owner, .. } => {
                    stand.worker.up(now, io::Event::Failed { owner, error: io::Error::Unreachable });
                }
                io::Request::Output { stream, down: skein_lib::stream::OutputDown::Room { right, .. } }
                    if stream == Token::new(44) =>
                {
                    assert!(link_right.replace(right).is_none(), "one link write right at a time");
                }
                io::Request::Stream { stream, .. } | io::Request::Output { stream, .. } if stream == Token::new(44) => {
                }
                other @ (io::Request::Listen { .. }
                | io::Request::Bind { .. }
                | io::Request::Reject { .. }
                | io::Request::Stream { .. }
                | io::Request::Output { .. }
                | io::Request::Spawn { .. }
                | io::Request::SpawnAlone { .. }
                | io::Request::SpawnMeasured { .. }
                | io::Request::Signal { .. }
                | io::Request::Usage { .. }
                | io::Request::Window { .. }) => stand.below.out.io.push(other),
            }
        }
        stand.drain();
        stand.input();
        if let Some(right) = link_right {
            stand.worker.up(
                now,
                io::Event::Output {
                    owner: link_owner,
                    up: skein_lib::stream::OutputUp::Settled {
                        right,
                        outcome: skein_lib::stream::OutputOutcome::Granted,
                    },
                },
            );
        }
        if stand.worker.is_empty() {
            break;
        }
    }
    assert!(stand.worker.is_empty(), "all worker children and its root closed");
    service.worker = stand.worker;
    crate::worker_alone::iterate(&mut service, now, Wall::EPOCH);
    assert_eq!(service.end(), Some(&crate::worker_alone::End::Drained));
    assert!(service.is_empty());
}
#[test]
fn the_first_signal_drains_a_linked_worker_without_waiting_for_grace() {
    settle_worker_service(true);
}
#[test]
fn a_worker_stopped_unlinked_has_ended_past_its_grace() {
    settle_worker_service(false);
}

#[test]
fn signals_route_to_a_worker_alone_then_abort() {
    let mut service = alone_service();
    service.process.told().push(io::Event::Shutdown { signal: io::kernel::ServiceSignal::Terminate, from: None });
    crate::worker_alone::iterate(&mut service, fixtures::NOW, Wall::EPOCH);
    assert!(service.worker.stopping());
    assert_eq!(service.end(), None, "its root is still closing");
    service.process.told().push(io::Event::Shutdown { signal: io::kernel::ServiceSignal::Terminate, from: None });
    crate::worker_alone::iterate(&mut service, fixtures::NOW, Wall::EPOCH);
    assert_eq!(service.end(), Some(&crate::worker_alone::End::Aborted));
}

#[test]
fn repeated_refusals_are_noted_once_until_the_reason_changes_or_the_worker_links() {
    use skein_channel::Closed;
    const ONE_REFUSAL: u32 = 1;
    const TWO_REFUSALS: u32 = 2;
    let mut stand = socket_stand();
    for _ in 0_u8..2 {
        stand.worker.link(fixtures::NOW, link::Request::Fact { why: link::Loss::Closed(Closed::RefusedPeer(256)) });
    }
    assert_eq!(stand.worker.notes().len(), ONE_REFUSAL);
    stand.worker.link(
        fixtures::NOW,
        link::Request::Fact { why: link::Loss::Closed(Closed::RefusedHere(jig_protocol_worker_link::REFUSED_LIMITS)) },
    );
    assert_eq!(stand.worker.notes().len(), TWO_REFUSALS);
    LinkPeer::new().open(&mut stand.worker);
    stand.worker.link(fixtures::NOW, link::Request::Fact { why: link::Loss::Closed(Closed::RefusedPeer(256)) });
    for reason in [crate::Refusal::Peer(256), crate::Refusal::Terms] {
        assert_eq!(stand.worker.notes().pop(), Some(refusal_note(reason)));
    }
    assert_eq!(
        stand.worker.notes().pop(),
        Some(crate::worker_alone::Note::Linked {
            worker: b"worker-a".as_slice().into(),
            address: Box::new(([127, 0, 0, 1], 7100).into()),
        })
    );
    assert_eq!(stand.worker.notes().pop(), Some(refusal_note(crate::Refusal::Peer(256))));
    assert!(stand.worker.notes().is_empty(), "three refusals with Linked between the second and third");
}

#[test]
fn a_linked_loss_is_noted_once_and_a_refused_dial_has_no_lost_line() {
    let mut stand = socket_stand();
    LinkPeer::new().open(&mut stand.worker);
    while stand.worker.notes().pop().is_some() {}
    let settings = fixtures::worker_settings();
    let now = fixtures::NOW.saturating_add(settings.jig.limits.as_ref().expect("checked worker limits").link.silence);
    stand.worker.iterate(now, Wall::EPOCH);
    assert_eq!(stand.worker.notes().pop(), Some(lost_note(link::Loss::Silence)));
    // The linked loss's Fact is consumed once, even if seen again.
    stand.worker.link(now, link::Request::Fact { why: link::Loss::Silence });
    stand.worker.iterate(now, Wall::EPOCH);
    assert!(stand.worker.notes().is_empty());
    let mut refused = socket_stand();
    refused
        .worker
        .link(fixtures::NOW, link::Request::Fact { why: link::Loss::Closed(skein_channel::Closed::RefusedPeer(256)) });
    assert_eq!(refused.worker.notes().pop(), Some(refusal_note(crate::Refusal::Peer(256))));
    assert!(refused.worker.notes().is_empty(), "a dial that never linked has no lost line");
}

fn lost_note(why: link::Loss) -> crate::worker_alone::Note {
    crate::worker_alone::Note::Lost {
        worker: b"worker-a".as_slice().into(),
        address: Box::new(([127, 0, 0, 1], 7100).into()),
        why,
    }
}

fn refusal_note(reason: crate::Refusal) -> crate::worker_alone::Note {
    crate::worker_alone::Note::Refused {
        worker: b"worker-a".as_slice().into(),
        address: Box::new(([127, 0, 0, 1], 7100).into()),
        reason,
    }
}

#[test]
fn worker_preparation_accepts_large_representable_io_edges() {
    let mut settings = fixtures::worker_settings();
    settings.jig.limits.as_mut().expect("checked worker limits").io.sockets = (1 << 24_u32) - 1;
    settings.jig.limits.as_mut().expect("checked worker limits").io.sends = u32::MAX;
    worker_settings::prepare(&settings, &fixtures::worker_agent(), &fixtures::worker_limits(), &[]).unwrap();
}

#[test]
fn worker_preparation_refuses_unusable_io_and_overflowing_operation_counts() {
    let mut settings = fixtures::worker_settings();
    let stock = settings.jig.limits.as_ref().expect("checked worker limits").io;
    for io in [
        io::Limits { refusals: 0, ..stock },
        io::Limits { retry: Duration::ZERO, ..stock },
        io::Limits { sockets: u32::MAX, ..stock },
    ] {
        settings.jig.limits.as_mut().expect("checked worker limits").io = io;
        let refused = worker_settings::prepare(&settings, &fixtures::worker_agent(), &fixtures::worker_limits(), &[])
            .unwrap_err();
        assert_eq!(refused.problems.len(), 1);
        let problem = refused.problems.get(0).unwrap();
        assert_eq!(problem.what, jig_protocol_config::What::Bound);
        assert_eq!(
            problem.path,
            jig_protocol_config::Path::root()
                .member(b"workers")
                .child(jig_protocol_config::Segment::Index(0))
                .member(b"limits")
        );
    }
}

#[test]
fn pause_notes_follow_each_root_state_with_the_configured_drain() {
    use jig_domain_link::PauseState;
    let mut stand = socket_stand();
    for state in [PauseState::Paused, PauseState::Draining, PauseState::Drained, PauseState::Taking] {
        stand.worker.route(temper_worker_domain::Request::Paused { state });
        assert_eq!(
            stand.worker.notes().pop(),
            Some(crate::worker_alone::Note::Paused { state, drain: fixtures::worker_settings().jig.graces.drain })
        );
        assert!(stand.worker.notes().is_empty(), "one line per change");
    }
}

#[test]
fn restart_notes_keep_the_longer_of_the_word_and_the_configured_grace() {
    use skein_lib::Duration;
    let mut stand = socket_stand();
    let grace = fixtures::worker_settings().jig.graces.grace;
    for wait in [Duration::ZERO, grace.saturating_mul(4)] {
        stand.worker.link(fixtures::NOW, link::Request::Restarting { wait });
        assert_eq!(stand.worker.notes().pop(), Some(crate::worker_alone::Note::Restarting { keep: wait.max(grace) }));
        assert!(stand.worker.notes().is_empty(), "once per word");
    }
}

#[test]
fn usage_commands_reach_the_adapter_and_return_through_the_hub() {
    use jig_domain_link::{SourceFailure, SourceName, UsageOutcome};
    for parent_missing in [false, true] {
        let mut worker = fixtures::started_worker().worker;
        if parent_missing {
            worker
                .configure_program_sources(
                    crate::program_sources::Resources::new(
                        smith_protocol_program::Programs {
                            claude: b"/private/program".as_slice().into(),
                            directory: b"/private/programs".as_slice().into(),
                        },
                        Box::new([]),
                        crate::settings::PROGRAM_PATH_BYTES,
                        1000,
                        None,
                        None,
                    )
                    .unwrap(),
                )
                .unwrap();
        }
        let mut peer = LinkPeer::new();
        peer.open(&mut worker);
        worker.link(
            fixtures::NOW,
            link::Request::Down { down: hub::LinkDown::Sources { sources: Box::new([]) }, parts: Box::new([]) },
        );
        worker.link(
            fixtures::NOW,
            link::Request::Down {
                down: hub::LinkDown::ReadUsage { read: 73, source: SourceName::new(b"alice").unwrap() },
                parts: Box::new([]),
            },
        );
        let mut answer = None;
        for _ in 0_u32..100 {
            if let Some(jig_protocol_engine_workers::Request::Up {
                up: hub::LinkUp::UsageRead { read, outcome }, ..
            }) = peer.turn(&mut worker)
            {
                answer = Some((read, outcome));
                break;
            }
        }
        assert_eq!(
            answer,
            Some((
                73,
                UsageOutcome::Failed {
                    reason: SourceFailure::Unconfigured,
                    detail: Box::from(if parent_missing {
                        b"programs parent directory is unavailable".as_slice()
                    } else {
                        b"no program configured".as_slice()
                    })
                }
            ))
        );
        assert_eq!(worker.root.host().hosted(), 0);
        for request in &*worker.io() {
            if let io::Request::Spawn { .. } | io::Request::SpawnAlone { .. } = request {
                panic!("an unconfigured usage read starts no program: {request:?}");
            }
        }
    }
}
