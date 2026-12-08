//! Real worker on a scripted engine link (domain/worker/reach.md, 12).
use jig_protocol_worker_wire::{self as wire, Record};
use skein_channel::{Control, Direction, Limits, Term, control_frame, decode_control, frame_writer, parse_header};
use skein_io::kernel::{Fd, Signal};
use skein_lib::{List, Reader};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{DirBuilderExt, PermissionsExt},
            process::CommandExt,
        },
    },
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

const WAIT: Duration = Duration::from_secs(8);
const LIMITS: Limits =
    Limits { chunk: 4096, credential: 65_536, skip: 65_536, output_bytes: 65_536, output_frames: 8, kinds: 128 };
const RUN: u64 = 7;
const ATTEMPT: u64 = 2;
const ABSENT: &str = "Landlock is absent (ENOSYS); run Linux 6.12 or later built with Landlock and let the container's seccomp profile admit Landlock calls";

#[test]
fn a_worker_without_landlock_refuses_a_workspace_and_journals_why() {
    let scratch = skein_scratch::Scratch::new_in(&skein_scratch::paths::target_tmp(), "worker-fence");
    let root = scratch.path();
    let program = root.join("temper-worker");
    fs::hard_link(skein_scratch::paths::binary("temper-worker"), &program)
        .expect("shipped worker beside its fake agent");
    executable(&root.join("temper-agent"), "exit 97");
    let git = root.join("git");
    executable(&git, "for last do :; done\ntest \"$last\" = version || exit 98\nprintf 'git version 2.45.0\\n'");
    let claude = root.join("claude");
    executable(&claude, "exit 99");
    let data = root.join("data");
    let config = root.join("config");
    fs::create_dir(&config).expect("config");
    fs::DirBuilder::new().recursive(true).mode(0o700).create(data.join("secrets")).expect("private data");
    let secret = data.join("secrets/worker.secret");
    fs::write(&secret, b"synthetic-fixture-worker-secret\n").expect("fixture credential");
    fs::set_permissions(secret, fs::Permissions::from_mode(0o600)).expect("private fixture credential");
    let engine = TcpListener::bind("127.0.0.1:0").expect("scripted engine listener");
    let address = engine.local_addr().expect("scripted engine address");
    fs::write(config.join(temper_config_shell::FILE), format!("engine = '{address}'\n[programs]\ngit = {git:?}\nclaude = {claude:?}\n[reach]\nunconfined = false\n[test]\nrestrict = 'absent'\n")).expect("confined worker file");
    let journal = root.join("journal");
    let child = Command::new(program)
        .arg("serve")
        .arg("--config")
        .arg(&config)
        .arg("--data")
        .arg(&data)
        .arg("--cache")
        .arg(root.join("cache"))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(fs::File::create(&journal).expect("journal"))
        .spawn()
        .expect("start worker");
    let mut guard = temper_process_guard::Guard::new(child);
    let seen = || fs::read_to_string(&journal).expect("read journal");
    let mut fetch = accept(&engine, "figures", seen);
    open(&mut fetch);
    let document = serde_json::from_slice(&temper_config_shell::init_document(false)).expect("stock engine document");
    let figures = temper_box_kit::cluster::figures(&document);
    send(&mut fetch, wire::Kind::Figures, &figures.encode(&wire::CEILINGS).expect("engine figures"));
    fetch.shutdown(std::net::Shutdown::Write).expect("the figures link ends after its answer");
    let mut link = accept(&engine, "assignment", seen);
    open(&mut link);
    receive(&mut link, wire::Kind::Hello.number());
    let sources = wire::v22::Sources { sources: List::with_capacity(0) };
    send(&mut link, wire::Kind::Sources, &sources.encode(&wire::CEILINGS).expect("no program sources"));
    send(&mut link, wire::Kind::Assignment, &assignment().encode(&wire::CEILINGS).expect("workspace assignment"));
    let answer = receive(&mut link, wire::Kind::Answer.number());
    let answer = wire::Answer::decode(&wire::CEILINGS, &mut Reader::new(&answer)).expect("worker answer");
    assert_eq!((answer.task, answer.attempt, answer.turns), (RUN, ATTEMPT, 0));
    let wire::Ending::Refused(wire::RefusalValue {
        value: wire::Refusal::Invalid(wire::InvalidValue { value: wire::Invalid::Start(start) }),
    }) = answer.ending
    else {
        panic!("expected a permanent invalid start: {:?}; journal: {}", answer.ending, seen());
    };
    let words = format!(
        "this worker cannot confine its runs: {ABSENT}; fix that, or set reach.unconfined = true in its {} and remove any command-line opt-in",
        temper_config_shell::FILE
    );
    assert_eq!(start.cause, wire::StartCause::Other);
    assert_eq!(start.why.as_ref(), words.as_bytes());
    let child = guard.child.as_mut().expect("worker process");
    skein_shell::keeper::signal_group(child.id(), Signal::Terminate).expect("drain worker");
    link.shutdown(std::net::Shutdown::Write).expect("the fake engine has no more records");
    let mut drained = Vec::new();
    link.read_to_end(&mut drained).expect("worker closes its link");
    let status = child.wait().expect("wait for worker");
    let stderr = seen();
    assert!(status.success(), "{stderr}");
    let startup =
        format!("reach: cannot confine runs: {ABSENT}; runs with a workspace or a program source are refused");
    let refusal = format!("temper-worker worker: run {RUN} attempt {ATTEMPT} refused: {words}");
    assert!(stderr.lines().any(|line| line == startup), "{stderr}");
    assert!(stderr.lines().any(|line| line == refusal), "{stderr}");
}

fn executable(path: &Path, script: &str) {
    fs::write(path, format!("#!/bin/sh\n{script}\n")).expect("fake program");
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).expect("executable fixture");
}

fn accept(engine: &TcpListener, phase: &str, journal: impl Fn() -> String) -> TcpStream {
    assert!(
        skein_shell::keeper::wait_readable(Fd::new(engine.as_raw_fd()), skein_lib::Duration::from_secs(WAIT.as_secs()))
            .expect("listener readiness"),
        "worker did not connect for {phase}: {}",
        journal()
    );
    let (stream, _) = engine.accept().expect("worker link");
    stream.set_read_timeout(Some(WAIT)).expect("bound link reads");
    stream.set_write_timeout(Some(WAIT)).expect("bound link writes");
    stream
}

fn open(stream: &mut TcpStream) {
    let body = receive(stream, 1);
    let Control::Open { magic, highest, features, .. } = decode_control(1, &body, &LIMITS).expect("channel open")
    else {
        panic!("open record")
    };
    assert_eq!((magic, highest), (wire::MAGIC, wire::VERSION));
    let mut entries = List::with_capacity(LIMITS.kinds);
    for rule in wire::KINDS {
        if rule.direction == Direction::FromInitiator {
            entries.push(Term { kind: rule.kind, largest: 1 << 30 }).expect("one term per worker kind");
        }
    }
    for control in [Control::Accept { version: highest, features }, Control::Terms { entries }] {
        let frame = control_frame(&control, &LIMITS).expect("channel handshake record");
        stream.write_all(frame.bytes()).expect("send handshake");
    }
    receive(stream, 4);
}

fn send(stream: &mut TcpStream, kind: wire::Kind, body: &[u8]) {
    let mut frame = frame_writer(kind.number(), u32::try_from(body.len()).expect("bounded fixture frame"))
        .expect("application frame");
    frame.put(body).expect("measured body");
    stream.write_all(frame.finish().expect("whole frame").bytes()).expect("send application frame");
}

fn receive(stream: &mut TcpStream, wanted: u16) -> Vec<u8> {
    for _ in 0..16 {
        let mut bytes = [0; 8];
        stream.read_exact(&mut bytes).unwrap_or_else(|why| panic!("read kind {wanted:#x}: {why}"));
        let head = parse_header(&bytes).expect("frame header");
        assert!(head.body_len <= 65_536, "bounded fixture frame: {head:?}");
        let mut body = vec![0; usize::try_from(head.body_len).expect("fixture size")];
        stream.read_exact(&mut body).expect("frame body");
        if head.kind == wanted {
            return body;
        }
        assert_ne!(head.kind, 3, "channel refusal: {:?}", decode_control(head.kind, &body, &LIMITS));
    }
    panic!("worker did not send kind {wanted:#x}")
}

fn assignment() -> wire::Assignment {
    use temper_protocol_worker_wire::{items, v1};
    let mut repositories = List::with_capacity(1);
    repositories
        .push(v1::Repository {
            copy: false,
            admit: false,
            save: None,
            git: None,
            tag: 1,
            name: b"fixture".as_slice().into(),
            remote: b"https://example.invalid/fixture".as_slice().into(),
            start: v1::Start::Base(v1::Branch { branch: b"main".as_slice().into() }),
            access: v1::Access::ReadOnly,
            identity: 1,
            account: None,
        })
        .expect("one repository");
    let workspace = wire::Workspace {
        workstream: 1,
        items: items(&v1::Items {
            confined: false,
            files: None,
            offer_answers: false,
            check_offer_way: false,
            read_goals: false,
            documents: None,
            repositories,
            rerun: None,
            hook_timeout_max_seconds: 3600,
        }),
    };
    wire::Assignment {
        task: RUN,
        attempt: ATTEMPT,
        identity: [7; 16],
        workspace: Some(workspace),
        save: false,
        live: wire::LiveAsk { text: false, reasoning: false, input: false },
        // The fence refuses at the entrance, before asking smith to decode a charter.
        charter: Box::new([]),
        transcript: Box::new([]),
        answered: List::with_capacity(0),
        messages: List::with_capacity(0),
        grants: List::with_capacity(0),
        parts: Box::new([]),
    }
}
