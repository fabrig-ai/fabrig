use jig_client_protocol_wire::Record as _;
mod client_store;
mod tls;
use super::*;
use jig_client_protocol_http::{Mapping, Unlinked};
const EXCHANGE: u64 = 42;
use jig_client as client;
use skein_lib::{
    Queue, Secret, Time, Token, Writer,
    base64::{self, Alphabet},
    stream::Down,
};
use skein_world::stream::Wire;
const TOKEN: [u8; 40] = [7; 40];
const MIXED_BATCHES: u32 = 2; // One Save and one Erase.
const TOTAL_BATCHES: u32 = 3; // One active Save, then the two mixed batches.
pub(crate) fn limits() -> Limits {
    Limits {
        exchanges: 2,
        body_bytes: 128,
        deadline: skein_lib::Duration::from_secs(1),
        tls: crate::TlsLimits { read: 4096, send: 4096, records: 131_072 },
        http: skein_http::client::Limits { head: 1024, headers: 8, request: 1024, read: 64, send: 64 },
    }
}
struct Peer {
    shell: Connections,
    wire: Wire,
    up: Queue<client::Event>,
    below: Queue<(Conn, Down)>,
    conn: Option<Conn>,
}
impl Peer {
    fn new() -> Self {
        Self {
            shell: Connections::new(
                &limits(),
                "127.0.0.1:8080",
                jig_client_protocol_http::Mapping::new(b"/jig").expect("default mapping"),
            ),
            wire: Wire::new(1),
            up: Queue::with_capacity(256),
            below: Queue::with_capacity(256),
            conn: None,
        }
    }
    fn exchange(&mut self) {
        self.shell.down(
            Time::ZERO,
            client::Request::Exchange {
                exchange: Token::new(EXCHANGE),
                credential: Some(Secret::new(Box::new(TOKEN))),
                message: client::Message::Request(Box::from(b"ask".as_slice())),
            },
            &mut self.below,
        );
    }
    fn drive(&mut self) {
        self.shell.take(Time::ZERO, &mut self.up, &mut self.below);
        for _ in 0..4000 {
            while let Some((conn, down)) = self.below.pop() {
                self.conn = Some(conn);
                self.wire.take(down);
            }
            if let Some(up) = self.wire.answer() {
                self.shell.up(Time::ZERO, self.conn.expect("one test connection"), up, &mut self.up, &mut self.below);
            }
        }
    }
    fn respond(&mut self, response: &[u8]) {
        self.wire.write(response);
        self.drive();
    }
}
#[test]
fn a_batch_part_reaches_the_client_before_the_body_ends() {
    let mut peer = Peer::new();
    peer.shell.down(
        Time::ZERO,
        client::Request::Exchange {
            exchange: Token::new(EXCHANGE),
            credential: None,
            message: client::Message::Batch(b"batch".as_slice().into()),
        },
        &mut peer.below,
    );
    peer.respond(b"HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\n\0\0\0\x03abc");
    assert_eq!(
        peer.up.pop(),
        Some(client::Event::Part { exchange: Token::new(EXCHANGE), message: b"abc".as_slice().into() })
    );
    assert!(peer.up.is_empty(), "no terminal before the second piece");
    peer.respond(b"\0\0\0\x01d");
    assert_eq!(
        peer.up.pop(),
        Some(client::Event::Part { exchange: Token::new(EXCHANGE), message: b"d".as_slice().into() })
    );
    assert_eq!(peer.up.pop(), Some(client::Event::Done { exchange: Token::new(EXCHANGE) }));
    assert!(peer.up.is_empty());

    let mut ordinary = Peer::new();
    ordinary.exchange();
    ordinary.respond(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nab");
    assert!(ordinary.up.is_empty(), "an ordinary exchange still answers whole");
    ordinary.respond(b"cd");
    assert_eq!(
        ordinary.up.pop(),
        Some(client::Event::Reply { exchange: Token::new(EXCHANGE), message: b"abcd".as_slice().into() })
    );
    assert!(ordinary.up.is_empty());
}

#[test]
fn an_exchange_carries_the_bearer_token() {
    let mut peer = Peer::new();
    peer.exchange();
    peer.respond(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
    let text = std::str::from_utf8(&peer.wire.received).expect("HTTP request");
    let mut writer = Writer::new(54);
    base64::encode(Alphabet::Url, &TOKEN, &mut writer).expect("bearer");
    let expected = format!("authorization: Bearer {}", std::str::from_utf8(&writer.finish()).expect("base64"));
    assert!(text.to_ascii_lowercase().contains(&expected.to_ascii_lowercase()), "{text}");
    assert!(text.to_ascii_lowercase().contains("content-type: application/octet-stream\r\n"));
    assert!(text.to_ascii_lowercase().contains("content-length: 3\r\n"));
    assert!(text.to_ascii_lowercase().contains("host: 127.0.0.1:8080\r\n"));
    assert!(
        matches!(peer.up.pop(), Some(client::Event::Reply { exchange, message: body }) if exchange == Token::new(EXCHANGE) && body.as_ref() == b"ok")
    );
}
#[test]
fn a_body_of_unknown_length_read_as_it_arrives_is_the_same_whatever_its_cuts() {
    let response = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nwhole body";
    for size in [response.len(), 1] {
        let mut peer = Peer::new();
        peer.exchange();
        for piece in response.chunks(size) {
            peer.respond(piece);
        }
        peer.wire.eof = true;
        peer.drive();
        assert!(matches!(peer.up.pop(), Some(client::Event::Reply { exchange, message: body })
            if exchange == Token::new(EXCHANGE) && body.as_ref() == b"whole body"));
        assert!(peer.up.is_empty());
    }
}
#[test]
fn a_connection_cut_mid_body_fails_the_exchange() {
    let mut peer = Peer::new();
    peer.exchange();
    peer.respond(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nab");
    peer.wire.eof = true;
    peer.drive();
    assert!(matches!(peer.up.pop(), Some(client::Event::Lost { exchange }) if exchange == Token::new(EXCHANGE)));
    assert!(peer.up.is_empty());
}
#[test]
fn the_stream_s_bytes_reach_the_link_in_order() {
    let mut peer = Peer::new();
    peer.shell.down(
        Time::ZERO,
        client::Request::OpenStream { credential: None, replaces: None, version: jig_client_protocol_wire::VERSION },
        &mut peer.below,
    );
    peer.respond(b"HTTP/1.1 200 OK\r\n\r\ndata: Zmlyc3Q=\n\ndata: c2Vjb25k\n\n");
    let mut bytes = Vec::new();
    while let Some(event) = peer.up.pop() {
        if let client::Event::Streamed { message: client::Streamed::Record(part) } = event {
            bytes.extend_from_slice(&part);
        }
    }
    assert_eq!(bytes, b"firstsecond");
    assert!(peer.wire.received.starts_with(
        format!("GET /jig/v1/stream?version={} HTTP/1.1\r\n", jig_client_protocol_wire::VERSION).as_bytes()
    ));
    peer.shell.down(Time::ZERO, client::Request::CloseStream, &mut peer.below);
    peer.drive();
    assert!(peer.wire.finished);
}
#[test]
fn a_link_of_another_form_is_refused() {
    let mut shell = Connections::new(&limits(), "127.0.0.1:8080", Mapping::new(b"/jig").unwrap());
    for (label, text, expected) in [
        ("scheme", b"https://127.0.0.1:8080/".as_slice(), Unlinked::NotHttp),
        ("secret", b"http://127.0.0.1:8080/jig/v1/sign-in/link".as_slice(), Unlinked::NoSecret),
        ("address", b"http://example/".as_slice(), Unlinked::Address),
        ("short secret", b"http://127.0.0.1:8080/jig/v1/sign-in/link?secret=AA".as_slice(), Unlinked::NoSecret),
        (
            "page without mapping",
            b"http://127.0.0.1:8080/sign-in?secret=AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM".as_slice(),
            Unlinked::NoSecret,
        ),
    ] {
        assert_eq!(shell.printed(text), Err(expected), "{label}");
    }
}
#[derive(Clone, Copy)]
enum FileCase {
    KeepToken,
    ReloadToken,
    Store,
    SaveAndErase,
    DuringWrite,
    RefusedDuringWrite,
    ClientTurn,
    ScopedSave,
    ScopedLoad,
}
impl FileCase {
    fn scoped(self) -> bool {
        matches!(self, Self::ScopedSave | Self::ScopedLoad)
    }
}
const SELECTED_STORE: &[u8] = b"selected-requests";
#[test]
fn the_application_mapping_reads_page_links_and_keeps_its_exchange_prefix() {
    const SECRET: &str = "AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM";
    for host in ["127.0.0.1:8367", "[::1]:9400"] {
        for prefix in [b"/jig".as_slice(), b"/application"] {
            let mut shell = Shell::new(Settings {
                engine: Engine::Plain(skein_io::Addr::Ip(host.parse().unwrap())),
                directory: b"private".as_slice().into(),
                limits: limits(),
                io: file_io_limits(),
                mapping: Mapping::with_page(prefix, b"/sign-in").unwrap(),
            });
            let link = format!("http://{host}/sign-in?secret={SECRET}");
            assert_eq!(shell.sign_in(link.as_bytes()).unwrap().expose(), &[3; 32]);
            let mut connections = Connections::new(&limits(), host, Mapping::with_page(prefix, b"/sign-in").unwrap());
            assert_eq!(connections.printed(link.as_bytes()).unwrap().expose(), &[3; 32]);
            for path in ["/sign-in".to_owned(), format!("{}/v1/sign-in/link", std::str::from_utf8(prefix).unwrap())] {
                let other = format!("http://127.0.0.1:9999{path}?secret={SECRET}");
                assert_eq!(shell.sign_in(other.as_bytes()), Err(Unlinked::Address));
                assert_eq!(connections.printed(other.as_bytes()), Err(Unlinked::Address));
            }
            let mut peer = Peer { shell: shell.transport.connections, ..Peer::new() };
            peer.exchange();
            peer.respond(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            let text = std::str::from_utf8(&peer.wire.received).unwrap();
            let path = format!("POST {}/v1/request HTTP/1.1\r\n", std::str::from_utf8(prefix).unwrap());
            assert!(text.starts_with(&path), "{text}");
        }
    }
}

struct Disk {
    shell: Shell,
    case: FileCase,
    started: bool,
    closing: bool,
    writes: u32,
    failures: u32,
    sockets: u32,
    token: Option<Vec<u8>>,
    records: Vec<client::Record>,
    write_acks: Vec<u32>,
    answers: Vec<bool>,
    client: Option<client::Client>,
    keyed: u32,
}
impl Disk {
    fn new(root: skein_io::kernel::Fd, case: FileCase) -> Self {
        let mut bounds = limits();
        if matches!(case, FileCase::ClientTurn) {
            bounds.body_bytes = client_store::STORE_BYTES;
        }
        let mut shell = Shell::new(Settings {
            mapping: jig_client_protocol_http::Mapping::new(b"/jig").expect("default mapping"),
            engine: Engine::Plain(skein_io::Addr::Ip((std::net::Ipv4Addr::LOCALHOST, 8080).into())),
            directory: b"private".as_slice().into(),
            limits: bounds,
            io: file_io_limits(),
        });
        if case.scoped() {
            shell.adopt_store(root, 1000, 7, SELECTED_STORE.into());
        } else {
            shell.adopt(root, 1000, 7);
        }
        Self {
            shell,
            case,
            started: false,
            closing: false,
            writes: 0,
            failures: 0,
            sockets: 0,
            token: None,
            records: Vec::new(),
            write_acks: Vec::new(),
            answers: Vec::new(),
            client: None,
            keyed: 0,
        }
    }
    fn start(&mut self) {
        self.started = true;
        match self.case {
            FileCase::KeepToken => {
                self.shell.keep(Some(Secret::new(Box::new(TOKEN))));
            }
            FileCase::ClientTurn => {
                let (client, mut out) = client_store::mixed_turn();
                self.client = Some(client);
                while let Some(request) = out.pop() {
                    self.shell.down(request);
                }
            }
            FileCase::ReloadToken | FileCase::ScopedLoad => {
                self.closing = true;
            }
            FileCase::ScopedSave => {
                self.shell.down(save(b"key", b"pending"));
            }
            FileCase::Store | FileCase::SaveAndErase | FileCase::DuringWrite | FileCase::RefusedDuringWrite => {
                self.shell.down(save(b"key", b"pending"));
                if matches!(self.case, FileCase::SaveAndErase) {
                    self.shell.down(erase(b"absent"));
                }
                self.shell.down(client::Request::Exchange {
                    exchange: Token::new(EXCHANGE),
                    credential: Some(Secret::new(Box::new(TOKEN))),
                    message: client::Message::Request(b"ask".as_slice().into()),
                });
            }
        }
    }
}
impl skein_shell::Host for Disk {
    fn iterate(&mut self, now: Time, wall: skein_lib::Wall) {
        self.shell.iterate(now, wall);
        if !self.started
            && let Some((credential, records)) = self.shell.loaded()
        {
            self.records = records;
            self.token = credential.map(|token| token.expose().to_vec());
            self.start();
        }
        if self.shell.kept().is_some() {
            self.closing = true;
        }
        while let Some(event) = self.shell.events().pop() {
            match event {
                client::Event::Stored => {
                    self.writes += 1;
                    self.answers.push(true);
                    if matches!(self.case, FileCase::ScopedSave) {
                        self.shell.keep(Some(Secret::new(Box::new(TOKEN))));
                        assert_eq!(self.shell.kept(), Some(false), "store-only mode refuses to keep a token");
                        self.closing = true;
                    }
                    if let Some(client) = &mut self.client {
                        let mut out = Queue::uncapped();
                        client.step(now, wall, client::Event::Stored, &mut out);
                        client.settle(now, wall, &mut out);
                        while let Some(request) = out.pop() {
                            if matches!(request, client::Request::Exchange { message: client::Message::Request(_), .. })
                            {
                                self.keyed += 1;
                            }
                            self.shell.down(request);
                        }
                    }
                }
                client::Event::NotStored => {
                    self.failures += 1;
                    self.answers.push(false);
                    self.closing = true;
                }
                client::Event::Lost { .. } => self.closing = true,
                other @ (client::Event::SignIn { .. }
                | client::Event::AskLink
                | client::Event::AskApproval { .. }
                | client::Event::ReadApproval { .. }
                | client::Event::DecideApproval { .. }
                | client::Event::ApprovalAnswer { .. }
                | client::Event::Authorize { .. }
                | client::Event::SignOut
                | client::Event::SignOutLost
                | client::Event::Start { .. }
                | client::Event::StartUnlinked { .. }
                | client::Event::Send { .. }
                | client::Event::Carry { .. }
                | client::Event::Part { .. }
                | client::Event::Done { .. }
                | client::Event::Read { .. }
                | client::Event::Reply { .. }
                | client::Event::Watch { .. }
                | client::Event::Unwatch { .. }
                | client::Event::Up { .. }
                | client::Event::Streamed { .. }
                | client::Event::StreamLetGo
                | client::Event::StreamResume
                | client::Event::StreamGone) => panic!("file fixture event {other:?}"),
            }
        }
        let writing =
            self.shell.submissions().iter().any(|submit| matches!(submit.kind, skein_io::kernel::Op::Write { .. }));
        if writing {
            self.write_acks.push(self.writes);
            if matches!(self.case, FileCase::DuringWrite | FileCase::RefusedDuringWrite) && self.write_acks.len() == 1 {
                // A record as large as the whole store cannot fit its framing.
                let bytes = if matches!(self.case, FileCase::RefusedDuringWrite) {
                    vec![0; skein_lib::length::usize_of(limits().body_bytes)]
                } else {
                    b"later".to_vec()
                };
                self.shell.down(save(b"next", &bytes));
                self.shell.down(erase(b"key"));
            }
        }
        for submit in self.shell.submissions().iter() {
            if self.case.scoped() {
                if let skein_io::kernel::Op::Open { path, .. } = &submit.kind {
                    assert!(!matches!(path.as_ref(), b"token" | b"store"), "only the selected store may be opened");
                }
                if let skein_io::kernel::Op::Rename { to, .. } = &submit.kind {
                    assert_eq!(&**to, SELECTED_STORE, "only the selected store may be replaced");
                }
            }
            if matches!(submit.kind, skein_io::kernel::Op::Socket { .. }) {
                assert!(self.writes > 0, "store durable before connection");
                self.sockets += 1;
            }
        }
        if self.closing {
            self.shell.close();
        }
    }
    fn completions(&mut self) -> &mut Queue<skein_io::kernel::Complete> {
        self.shell.completions()
    }
    fn submissions(&mut self) -> &mut Queue<skein_io::kernel::Submit> {
        self.shell.submissions()
    }
    fn work_pending(&self, now: Time) -> bool {
        self.shell.work_pending(now)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.shell.next_deadline()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        None
    }
    fn is_empty(&self) -> bool {
        self.shell.is_empty()
    }
    fn operations(&self) -> u32 {
        self.shell.operations()
    }
}
struct DiskMachine(skein_fake_machine::Machine);
impl skein_world::Machine for DiskMachine {
    fn step(&mut self, call: skein_sim::Call, answers: &mut Queue<skein_sim::Answer>) {
        skein_fake_machine::step(&mut self.0, call, answers);
    }
}
struct DiskJudge;
impl skein_world::Referee<Disk> for DiskJudge {
    fn watch(&mut self, _now: Time, _procs: &[Disk]) -> Result<(), String> {
        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        Some(Time::ZERO.saturating_add(skein_lib::Duration::from_secs(1)))
    }
    fn overdue(&self, now: Time) -> Option<String> {
        (now >= Time::ZERO.saturating_add(skein_lib::Duration::from_secs(1)))
            .then(|| "file fixture did not drain".to_owned())
    }
    fn passed(&self) -> bool {
        true
    }
}
pub(crate) fn file_io_limits() -> skein_io::Limits {
    skein_io::Limits {
        sockets: 4,
        names: 1,
        refusals: 1,
        intake: 1024,
        receive: 64,
        output: 1024,
        sends: 2,
        accepts: 1,
        backlog: 2,
        close_timeout: skein_lib::Duration::from_secs(5),
        retry: skein_lib::Duration::from_millis(1),
    }
}
fn disk_world(
    machine: skein_fake_machine::Machine,
    root: skein_fake_machine::Opened,
    case: FileCase,
    fail: bool,
) -> skein_world::Outcome<Disk, DiskMachine> {
    let mut world = skein_world::World::new(7, skein_sim::Config::calm(), DiskJudge, skein_world::Memory::Unchecked)
        .with_machine(DiskMachine(machine));
    world.spawn_root(skein_sim::Handle::new(root.raw()), |root| Disk::new(root, case));
    world.run_with_faults(|_, _, submissions| {
        if fail && submissions.iter().any(|submit| matches!(submit.kind, skein_io::kernel::Op::Write { .. })) {
            Some(skein_sim::Faults { no_space: 1000, ..skein_sim::Faults::NONE })
        } else {
            None
        }
    })
}
fn fresh_disk(case: FileCase, fail: bool) -> skein_world::Outcome<Disk, DiskMachine> {
    let mut machine = skein_fake_machine::Machine::for_user(1000);
    let root = machine.lay(&[]);
    disk_world(machine, root, case, fail)
}
fn save(key: &[u8], bytes: &[u8]) -> client::Request {
    let mut records = skein_lib::List::with_capacity(1);
    records.push(client::Record { key: key.into(), bytes: bytes.into() }).expect("one record fits");
    client::Request::Save { records }
}
fn erase(key: &[u8]) -> client::Request {
    let mut records = skein_lib::List::with_capacity(1);
    records.push(key.into()).expect("one key fits");
    client::Request::Erase { records }
}
#[test]
fn a_mixed_turn_releases_the_clients_next_request() {
    let outcome = fresh_disk(FileCase::ClientTurn, false);
    let disk = &outcome.procs[0];
    assert_eq!(disk.keyed, 1, "the client's storage barrier releases its next request");
    assert_eq!(disk.writes, MIXED_BATCHES, "the terminal erase and next save each receive Stored");
    assert_eq!(disk.write_acks, [0], "both batches share one write");
    assert_eq!(disk.sockets, 1);
}
#[test]
fn save_and_erase_each_receive_stored_before_the_exchange() {
    let outcome = fresh_disk(FileCase::SaveAndErase, false);
    let disk = &outcome.procs[0];
    assert_eq!(disk.writes, MIXED_BATCHES, "one acknowledgement per batch");
    assert_eq!(disk.write_acks, [0], "both batches share one write");
    assert_eq!(disk.sockets, 1, "the exchange is no longer held");
    assert_eq!(disk.failures, 0);
}
#[test]
fn batches_during_a_write_are_answered_by_the_next_write() {
    let outcome = fresh_disk(FileCase::DuringWrite, false);
    let disk = &outcome.procs[0];
    assert_eq!(disk.write_acks, [0, 1], "later batches are not acknowledged by the first write");
    assert_eq!(disk.writes, TOTAL_BATCHES, "one first batch and two later batches");
    assert_eq!(disk.sockets, 1);
    assert_eq!(disk.failures, 0);
}
#[test]
fn a_queued_refusal_follows_the_active_writes_acknowledgement() {
    let outcome = fresh_disk(FileCase::RefusedDuringWrite, false);
    let disk = &outcome.procs[0];
    assert_eq!(disk.answers, [true, false, false], "the first batch is stored before the two refused batches");
    assert_eq!(disk.write_acks, [0], "refused batches never start another write");
    assert_eq!(disk.sockets, 0, "the refused batches withhold the exchange");
}
#[test]
fn save_and_erase_each_receive_not_stored_on_failure() {
    let outcome = fresh_disk(FileCase::SaveAndErase, true);
    let disk = &outcome.procs[0];
    assert_eq!(disk.failures, MIXED_BATCHES, "one failure per batch");
    assert_eq!(disk.writes, 0);
    assert_eq!(disk.sockets, 0, "failed storage withholds the exchange");
}
#[test]
fn the_token_is_kept_and_read_back_at_start() {
    let mut saved = fresh_disk(FileCase::KeepToken, false);
    let mut machine = std::mem::replace(&mut saved.machine.0, skein_fake_machine::Machine::new());
    let root = machine.reopen_root(0);
    let loaded = disk_world(machine, root, FileCase::ReloadToken, false);
    assert_eq!(loaded.procs[0].token.as_deref(), Some(TOKEN.as_slice()));
}
#[test]
fn a_selected_store_loads_and_writes_records_without_touching_legacy_files() {
    use skein_fake_machine::Item;
    const KEPT: &[u8] = b"\x00\x00\x00\x01\x00\x00\x00\x03old\x00\x00\x00\x04kept";
    let mut machine = skein_fake_machine::Machine::for_user(1000);
    let root = machine.lay(&[
        Item::file(b"token", &TOKEN).mode(0o600),
        Item::file(b"store", b"not a store").mode(0o600),
        Item::file(SELECTED_STORE, KEPT).mode(0o600),
    ]);
    let mut saved = disk_world(machine, root, FileCase::ScopedSave, false);
    let disk = &saved.procs[0];
    assert!(disk.token.is_none());
    assert_eq!(disk.records.len(), 1);
    assert_eq!(&*disk.records[0].key, b"old");
    assert_eq!(&*disk.records[0].bytes, b"kept");
    assert_eq!(disk.writes, 1);
    let mut machine = std::mem::replace(&mut saved.machine.0, skein_fake_machine::Machine::new());
    let root = machine.reopen_root(0);
    let loaded = disk_world(machine, root, FileCase::ScopedLoad, false);
    let disk = &loaded.procs[0];
    assert!(disk.token.is_none());
    assert_eq!(disk.records.len(), 2);
    assert_eq!(&*disk.records[0].key, b"key");
    assert_eq!(&*disk.records[0].bytes, b"pending");
    assert_eq!(&*disk.records[1].key, b"old");
    assert_eq!(&*disk.records[1].bytes, b"kept");
}

#[test]
fn the_small_store_is_written_before_the_step_s_exchanges() {
    let outcome = fresh_disk(FileCase::Store, false);
    assert_eq!(outcome.procs[0].writes, 1);
    assert_eq!(outcome.procs[0].sockets, 1);
    assert_eq!(outcome.procs[0].failures, 0);
}
#[test]
fn a_failed_store_write_withholds_the_exchanges() {
    let outcome = fresh_disk(FileCase::Store, true);
    assert_eq!(outcome.procs[0].failures, 1);
    assert_eq!(outcome.procs[0].writes, 0);
    assert_eq!(outcome.procs[0].sockets, 0);
}

#[test]
fn an_exchange_past_its_deadline_is_answered_lost() {
    let mut peer = Peer::new();
    peer.exchange();
    peer.drive();
    let until = Time::ZERO.saturating_add(limits().deadline);
    assert_eq!(peer.shell.next_deadline(), Some(until));
    peer.shell.take(until, &mut peer.up, &mut peer.below);
    assert!(matches!(peer.up.pop(), Some(client::Event::Lost { exchange }) if exchange == Token::new(EXCHANGE)));
    assert_eq!(peer.shell.next_deadline(), None);
    peer.respond(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
    assert!(peer.up.is_empty());
}

#[test]
fn the_native_shell_sends_its_engine_s_address_as_host() {
    let shell = Shell::new(Settings {
        mapping: jig_client_protocol_http::Mapping::new(b"/jig").expect("default mapping"),
        engine: Engine::Plain(skein_io::Addr::Ip("[::1]:7180".parse().expect("engine address"))),
        directory: Box::from(b"private".as_slice()),
        limits: limits(),
        io: file_io_limits(),
    });
    let mut peer = Peer::new();
    peer.shell = shell.transport.connections;
    peer.exchange();
    peer.respond(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
    let text = std::str::from_utf8(&peer.wire.received).expect("HTTP request");
    assert!(text.to_ascii_lowercase().contains("host: [::1]:7180\r\n"), "{text}");
}

#[test]
fn transport_tags_socket_events_and_waits_for_connection() {
    const OWNER: u64 = 1 << 60;
    let engine = skein_io::Addr::Ip("127.0.0.1:8080".parse().expect("engine"));
    for (tag, expected) in [(0, Token::new(1)), (OWNER, Token::new(OWNER | 1))] {
        let mut transport = Transport::new(
            Engine::Plain(engine),
            &limits(),
            file_io_limits().sockets,
            tag,
            jig_client_protocol_http::Mapping::new(b"/jig").expect("default mapping"),
        );
        let mut events = Queue::with_capacity(1);
        let mut requests = Queue::with_capacity(1); // Exercise io output backpressure.
        transport.down(
            Time::ZERO,
            client::Request::OpenStream {
                credential: None,
                replaces: None,
                version: jig_client_protocol_wire::VERSION,
            },
        );
        transport.iterate(Time::ZERO, skein_lib::Wall::EPOCH, &mut events, &mut requests);
        let Some(skein_io::Request::Connect { owner, .. }) = requests.pop() else { panic!("connect first") };
        assert_eq!(owner, expected);
        transport.iterate(Time::ZERO, skein_lib::Wall::EPOCH, &mut events, &mut requests);
        assert!(requests.is_empty());
        assert!(transport.owns(owner));
        let socket = Token::new(7);
        transport.event(Time::ZERO, skein_io::Event::Connecting { owner, socket });
        transport.event(Time::ZERO, skein_io::Event::Connected { owner });
        transport.iterate(Time::ZERO, skein_lib::Wall::EPOCH, &mut events, &mut requests);
        assert!(matches!(requests.pop(), Some(skein_io::Request::Stream { stream, .. }) if stream == socket));
    }
}

#[test]
fn valid_refuses_each_unrepresentable_limit() {
    let base = limits();
    assert!(crate::valid(&base));
    assert!(crate::valid(&Limits {
        tls: TlsLimits { read: 1024, send: 1024, records: skein_tls::client::MAX_RECORD },
        ..base
    }));
    let cases = [
        Limits { exchanges: 0, ..base },
        Limits { body_bytes: 0, ..base },
        Limits { deadline: skein_lib::Duration::ZERO, ..base },
        Limits { http: skein_http::client::Limits { head: 1, ..base.http }, ..base },
        Limits { http: skein_http::client::Limits { read: 0, ..base.http }, ..base },
        Limits { http: skein_http::client::Limits { send: 0, ..base.http }, ..base },
        Limits { http: skein_http::client::Limits { read: u32::MAX, ..base.http }, ..base },
        Limits { body_bytes: u32::MAX, ..base },
        Limits { body_bytes: 3_221_225_400, ..base },
        Limits { tls: TlsLimits { read: 1023, ..base.tls }, ..base },
        Limits { tls: TlsLimits { send: 1023, ..base.tls }, ..base },
        Limits { tls: TlsLimits { records: 0, ..base.tls }, ..base },
    ];
    for (case, limits) in cases.into_iter().enumerate() {
        assert!(!crate::valid(&limits), "case {case}");
    }
}

#[test]
fn a_full_stream_refusal_without_a_line_ending_reaches_the_link() {
    use jig_client_protocol_wire as w;
    let mut peer = Peer::new();
    peer.shell.down(
        Time::ZERO,
        client::Request::OpenStream { credential: None, replaces: None, version: jig_client_protocol_wire::VERSION },
        &mut peer.below,
    );
    let record = w::StreamsFull { bound: w::StreamBound::Transport, size: 2 };
    let mut writer = Writer::new(
        usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("fixed record"),
    );
    record.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("full bytes");
    let body = writer.finish();
    assert!(!body.contains(&b'\n'));
    let mut response = format!("HTTP/1.1 409 Conflict\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
    response.extend_from_slice(&body);
    peer.respond(&response);
    assert!(
        matches!(peer.up.pop(), Some(client::Event::Streamed { message: client::Streamed::Full(full) }) if full == client::StreamsFull { bound: client::StreamBound::Transport, size: 2 })
    );
    assert!(peer.up.is_empty());
}
