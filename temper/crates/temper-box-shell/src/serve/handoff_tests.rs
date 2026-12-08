//! The Box adapter and serve host joined to the live reader on a private scratch store name.
use super::{BoxInputs, PipeKind, box_inputs_with, given_secret};
use crate::{Host, Service, served::SERVED};
use jig_client_protocol_wire::{self as wire, Record as _};
use skein_fake_machine::Machine;
use skein_io::kernel::{Complete, Done, Family, Fd, Op, ServiceSignal, Submit};
use skein_lib::{Queue, Reader, Secret, Token, Writer};
use skein_shell::Host as _;
use skein_sim::{Config, Handle, Pid, Sim};
use std::{io, net::SocketAddr, os::unix::ffi::OsStrExt, path::Path};
use temper_box_kit::configuration::directories;
use temper_playground::documents;
use temper_service::settings::{FirstLink, Seeds};
use temper_service_shell::testing::{hosted_output, hosted_serve_links};
use temper_shell::box_connect::Lease;

const PASSES: u32 = 256;
const DEPLOYMENT: [u8; 16] = [41; 16];
const RESTART_SEED: [u8; 16] = [42; 16];
const BOX_LINES: u32 = 4096;
const RESPONSE: usize = 4096;
const LIVE: &str = "box/connect/live";
const BROWSER_SECRET: [u8; 32] = [23; 32];
const FRONT_SECRET: [u8; 32] = [37; 32];
const FRONT_LISTEN: &str = "127.0.0.1:37301";

fn fixture_service(listen: SocketAddr, seed: [u8; 16], input: BoxInputs) -> Service {
    let mut document = documents::world_document();
    documents::configure(&mut document);
    document["workers"][0]["slots"] = 1.into();
    document["application"]["clients"]["listener"] = serde_json::json!({"socket": listen.to_string()});
    document["application"]["webhooks"]["listener"] = serde_json::json!({"socket": "127.0.0.1:37300"});
    let given = documents::given(&document);
    document.as_object_mut().expect("deployment document").remove("world_settings");
    let seeds = Seeds {
        deployment: seed,
        installation: [19; 16],
        seed: 7,
        crypto: Secret::new(Box::new([7; 32])),
        first_link: FirstLink::Drawn,
        link_secret: input.link,
        local_secret: input.local,
    };
    temper_service::startup::restoring_with_limits(
        &serde_json::to_vec(&document).expect("synthetic document"),
        &jig_protocol_config::Directories::working(),
        &documents::files(),
        Some(&documents::agent()),
        &seeds,
        None,
        &given,
        &document.jig,
        &document.limits,
    )
    .unwrap_or_else(|why| panic!("{}", String::from_utf8_lossy(&temper_service::startup::lines(&why))))
}

struct BoxTurn {
    host: Host,
    sim: Sim,
    pid: Pid,
    signal: Fd,
    listener: Option<Fd>,
    listen: SocketAddr,
}

impl BoxTurn {
    fn start(disk: &mut Machine, root: &Path, listen: SocketAddr, seed: [u8; 16], stdin: &[u8]) -> Self {
        let mut sim = Sim::new(95, Config::calm());
        let pid = sim.spawn_process();
        let requests = sim.open_inherited_write(pid);
        let answers = sim.open_inherited_read(pid);
        let inputs = box_inputs_with(
            true,
            0,
            |fd| {
                if [requests.raw(), answers.raw()].contains(&fd) { PipeKind::Open } else { PipeKind::Absent }
            },
            || given_secret(&mut io::Cursor::new(stdin)),
        )
        .expect("validated fake supervisor pipes");
        let (requests, answers) = inputs.pipes.expect("validated descriptors");
        let mut service = fixture_service(listen, seed, inputs);
        assert!(service.supervised_engine().is_none(), "startup secrets alone are not supervision");
        service.adopt_box(requests, answers, BOX_LINES).expect("adopt Box pipes");
        let store = sim.root(pid, Handle::new(disk.reopen_root(0).raw()));
        service.adopt_store(store, 1000).expect("adopt simulated store");
        let signal = sim.open_signal_source(pid);
        service.adopt_signals(signal).expect("adopt simulated signal source");

        let directories = directories(root);
        let environment = [(b"XDG_RUNTIME_DIR".as_slice().into(), root.join("runtime").as_os_str().as_bytes().into())];
        // The simulated store does not publish the engine's settings copies on the real disk.
        let served = temper_service_shell::Served { handover: |_, _| {}, ..SERVED };
        let mut host = Host::with_binary("temper-box", service, served, directories.clone(), &environment);
        hosted_output(&mut host, directories.data, io::sink());
        hosted_serve_links(&mut host, &environment);
        Self { host, sim, pid, signal, listener: None, listen }
    }

    fn turn(&mut self, disk: &mut Machine, closing: Option<&Lease>) -> bool {
        self.sim.reap(self.pid, self.host.completions());
        self.host.iterate(self.sim.now(), self.sim.wall());
        self.host.drain();
        let mut submitted_close = false;
        let batch = self.host.submissions();
        for entry in batch.iter() {
            if let Op::Bind { fd, addr } = &entry.kind
                && *addr == self.listen
            {
                assert!(self.listener.replace(*fd).is_none(), "one assigned listener");
            }
            if let Op::Close { fd } = entry.kind
                && Some(fd) == self.listener
            {
                assert!(closing.expect("closing clients listener").check().is_err(), "withdraw before kernel close");
                submitted_close = true;
            }
        }
        self.sim.submit(self.pid, batch);
        skein_fake_machine::serve(disk, &mut self.sim);
        if self.sim.ready(self.pid) == 0 && !self.host.work_pending(self.sim.now()) {
            let _ = self.sim.advance();
        }
        submitted_close
    }

    fn ready(&mut self, disk: &mut Machine, data: &Path) -> Lease {
        for _ in 0..PASSES {
            self.turn(disk, None);
            assert_eq!(self.host.service.end(), None, "serve did not end during startup");
            if let Ok(lease) = Lease::open(data) {
                return lease;
            }
        }
        panic!("ready Box with a kept local link publishes");
    }

    fn peer_call(&mut self, disk: &mut Machine, peer: Pid, kind: Op) -> Complete {
        let mut batch = Queue::with_capacity(1);
        batch.push(Submit { op: Token::new(1), kind });
        self.sim.submit(peer, &mut batch);
        let mut done = Queue::with_capacity(1);
        for _ in 0..PASSES {
            self.sim.reap(peer, &mut done);
            if let Some(complete) = done.pop() {
                return complete;
            }
            self.turn(disk, None);
        }
        panic!("the simulated front's operation finishes");
    }

    fn spend_front_link(&mut self, disk: &mut Machine, line: &[u8]) -> wire::SignInAnswer {
        use skein_lib::base64::{self, Alphabet};
        let url = line.strip_prefix(b"link ").and_then(|line| line.strip_suffix(b"\n")).expect("front pipe line");
        let at = skein_lib::bytes::find(url, b"?secret=").expect("link query") + b"?secret=".len();
        let secret = base64::decode(Alphabet::Url, url.get(at..).expect("query"), 32).expect("fixture link secret");
        let record = wire::LinkSignIn { secret: Secret::new(secret) };
        let most = wire::CEILINGS;
        let size = usize::try_from(record.measure(&most).expect("sign-in body bound")).expect("size fits usize");
        let mut body = Writer::new(size);
        record.write(&most, &mut body).expect("encode fixture body");
        let mut request = format!("POST /jig/v1/sign-in/link HTTP/1.1\r\nHost: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\nContent-Length: {size}\r\n\r\n", self.listen).into_bytes();
        request.extend_from_slice(&body.finish());

        let peer = self.sim.spawn_process();
        let Done::Fd(fd) =
            self.peer_call(disk, peer, Op::Socket { family: Family::Ipv4 }).result.expect("front socket")
        else {
            panic!("one front socket")
        };
        assert_eq!(self.peer_call(disk, peer, Op::Connect { fd, addr: self.listen }).result, Ok(Done::Nothing));
        let count = u32::try_from(request.len()).expect("small fixture request");
        assert_eq!(
            self.peer_call(disk, peer, Op::Send { fd, bytes: request.into_boxed_slice(), from: 0 }).result,
            Ok(Done::Count(count))
        );
        let mut reply = Vec::new();
        for _ in 0..PASSES {
            let complete = self.peer_call(disk, peer, Op::Recv { fd, buf: Box::new([0; RESPONSE]) });
            let Done::Count(count) = complete.result.expect("front receives an answer") else {
                panic!("received count")
            };
            if count == 0 {
                break;
            }
            let Op::Recv { buf, .. } = complete.kind else { panic!("receive buffer") };
            reply.extend_from_slice(buf.get(..usize::try_from(count).expect("receive count")).expect("received bytes"));
            assert!(reply.len() <= RESPONSE, "bounded fixture answer");
        }
        assert_eq!(self.peer_call(disk, peer, Op::Close { fd }).result, Ok(Done::Nothing));
        self.sim.assert_no_open_fds(peer);
        let at = skein_lib::bytes::find(&reply, b"\r\n\r\n").expect("HTTP response") + 4;
        wire::SignInAnswer::decode(&most, &mut Reader::new(reply.get(at..).expect("reply body")))
            .expect("sign-in answer")
    }

    fn stop(mut self, disk: &mut Machine, lease: &Lease) {
        self.sim.deliver_service_signal(self.pid, self.signal, ServiceSignal::Terminate, None);
        let mut closed = false;
        for _ in 0..PASSES {
            closed |= self.turn(disk, Some(lease));
            if self.host.is_empty() {
                assert!(closed, "the assigned listener received a close");
                assert!(lease.check().is_err());
                self.sim.assert_no_open_fds(self.pid);
                return;
            }
        }
        panic!("Box did not drain");
    }
}

#[test]
fn a_headless_box_publishes_its_assigned_listener_and_restored_identity() {
    let scratch = skein_scratch::Scratch::new("headless-box-handoff");
    let directories = directories(scratch.path());
    let data = crate::path(&directories.data);
    temper_shell::directories::make_private(data, skein_shell::effective_user()).expect("private scratch data");
    let mut disk = blank_store();
    for (listener, seed) in [("127.0.0.1:0", DEPLOYMENT), ("[::1]:0", RESTART_SEED)] {
        let listener: SocketAddr = listener.parse().expect("fixture listener");
        let mut running = BoxTurn::start(&mut disk, scratch.path(), listener, seed, &[]);
        assert!(!data.join(LIVE).exists(), "not published before readiness or keep");
        let lease = running.ready(&mut disk, data);
        assert_eq!(lease.deployment(), DEPLOYMENT, "the second serve uses the restored ID, not its new seed");
        assert_eq!(lease.address().ip(), listener.ip());
        assert_ne!(lease.address().port(), 0, "the socket selected a port");
        assert!(
            lease
                .link()
                .expect("reader opens the host's local file")
                .starts_with(format!("http://{}/sign-in?", lease.address()).as_bytes())
        );
        running.stop(&mut disk, &lease);
        assert!(!data.join(LIVE).exists(), "stop removed its publication before the next start");
    }
}

fn blank_store() -> Machine {
    let mut disk = Machine::new();
    let fake_root = disk.lay(&[]);
    disk.close(fake_root);
    disk
}

#[test]
fn a_front_spends_the_pipe_link_before_serve_publishes_its_successor() {
    let scratch = skein_scratch::Scratch::new("front-box-handoff");
    let directories = directories(scratch.path());
    let data = crate::path(&directories.data);
    temper_shell::directories::make_private(data, skein_shell::effective_user()).expect("private scratch data");
    let mut disk = blank_store();
    let address = FRONT_LISTEN.parse().expect("front fixture listener");
    let stdin = [BROWSER_SECRET, FRONT_SECRET].concat();
    let mut running = BoxTurn::start(&mut disk, scratch.path(), address, DEPLOYMENT, &stdin);
    for _ in 0..PASSES {
        running.turn(&mut disk, None);
        if running.host.service.engine_domain().expect("engine").ready() {
            break;
        }
    }
    assert!(running.host.service.engine_domain().expect("engine").ready());
    running.turn(&mut disk, None);
    assert!(!data.join(LIVE).exists(), "the given link on the front pipe does not qualify as serve's own keep");
    let url = |secret: [u8; 32]| temper_service::clients::first_link_url(address, None, &Secret::new(Box::new(secret)));
    let front = url(FRONT_SECRET);
    let browser = url(BROWSER_SECRET);
    let pipe = temper_box_machine::front::Line::Link { url: front.clone() }.bytes();
    assert!(
        matches!(running.spend_front_link(&mut disk, &pipe), wire::SignInAnswer::SignedIn(_)),
        "the front signs in using the given link"
    );
    let lease = running.ready(&mut disk, data);
    let kept = lease.link().expect("successor from the kept file");
    assert!(kept != front && kept != browser, "the lease never points at the given front or browser link");
    running.stop(&mut disk, &lease);
}
