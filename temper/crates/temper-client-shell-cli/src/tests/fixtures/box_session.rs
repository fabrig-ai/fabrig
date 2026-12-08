//! Script the common ctl submission boundary over the normal fake HTTP peer.
use super::{Complete, Frame, Op, Queue, Submit, Time, Wall, w};
use skein_lib::Secret;
use skein_shell::{Now, Turns, Wait};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};
use temper_shell::{
    box_connect::{Lease, ManagedSource, Publisher},
    directories, link_file,
};

pub const MINT: &[u8] = b"/jig/v1/sign-in/link";
pub const ME: &[u8] = b"/jig/v1/stream";
pub const LINK_SECRET: [u8; 32] = *b"synthetic-private-link-bytes-000";
const ROTATED_SECRET: [u8; 32] = *b"rotated-synthetic-link-bytes-000";

pub struct BoxFiles {
    _scratch: tempfile::TempDir,
    data: PathBuf,
    source: ManagedSource,
}

impl BoxFiles {
    pub fn live() -> (Self, Publisher, Lease) {
        Self::live_at("data")
    }

    pub fn live_at(name: &str) -> (Self, Publisher, Lease) {
        let scratch = tempfile::Builder::new().prefix("ctl-box-session-").tempdir().expect("fixture scratch");
        let data = scratch.path().join(name);
        directories::make_private(&data, skein_shell::effective_user()).expect("private fixture data");
        let runtime = scratch.path().join("runtime");
        let source = ManagedSource::prepare(&data, Some(&runtime)).expect("local link source");
        let files = Self { _scratch: scratch, data, source };
        files.keep(&LINK_SECRET);
        let publisher = files.publish();
        let lease = Lease::open(&files.data).expect("pin fixture publication");
        (files, publisher, lease)
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    fn address() -> SocketAddr {
        "127.0.0.1:4000".parse().expect("scripted numeric loopback address")
    }

    pub fn publish(&self) -> Publisher {
        // A successor keeps the same deployment and numeric address, but
        // never the same live inode.
        self.publish_id([3; 16])
    }

    pub fn publish_id(&self, deployment: [u8; 16]) -> Publisher {
        // No real listener is opened by this world.
        Publisher::eligible(&self.data, deployment, Self::address(), &self.source).expect("publish synthetic Box")
    }

    fn keep(&self, secret: &[u8]) {
        let url = jig_client_protocol_http::link_url(
            &crate::transport::mapping(),
            Self::address().to_string().as_bytes(),
            &Secret::new(secret.into()),
        );
        self.keep_url(&url);
    }

    pub fn keep_url(&self, url: &[u8]) {
        link_file::keep(self.source.path(), url, skein_shell::effective_user()).expect("keep fixture local link");
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum At {
    Socket,
    Connect(u32),
    MintClosed,
    WatchSent,
    IdleWait,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Opening {
    Live,
    Missing,
    WrongLayout,
}

pub enum Change<'a> {
    Replace(&'a BoxFiles),
    Rotate(&'a BoxFiles),
}

pub struct Script<'a> {
    pub frame: Frame,
    pub connections: u32,
    pub sends: u32,
    dropped_mint: bool,
    change: Option<(At, Change<'a>)>,
    successor: Option<Publisher>,
    turns: u32,
}

impl<'a> Script<'a> {
    pub fn new(mut frame: Frame) -> Self {
        let mut me = jig_client_test_records::frame_record();
        me.deployment_role = Some(w::HeldRole::Owner);
        frame.deliver = Some(());
        frame.box_me = Some(me);
        Self { frame, connections: 0, sends: 0, dropped_mint: false, change: None, successor: None, turns: 0 }
    }

    pub fn at_time(&mut self, now: Time) {
        self.frame.now = now;
    }

    pub fn name(&mut self, name: &[u8]) {
        self.frame.box_me.as_mut().expect("fixture me").party.name.bytes = name.into();
    }

    pub fn owner(&mut self, kind: w::PartyKind, role: Option<w::HeldRole>) {
        let me = self.frame.box_me.as_mut().expect("fixture me");
        me.party.kind = kind;
        me.deployment_role = role;
    }

    pub fn mismatch_layout(&mut self) {
        self.frame.box_opening = Opening::WrongLayout;
    }

    pub fn unopened_me(&mut self) {
        self.frame.box_opening = Opening::Missing;
    }

    pub fn withhold_me(&mut self) {
        self.frame.deliver = None;
    }

    pub fn exchange_party(&mut self, party: u64) {
        self.frame.box_exchange_party = Some(party);
    }

    pub fn change_at(&mut self, at: At, change: Change<'a>) {
        self.change = Some((at, change));
    }

    fn change(&mut self, at: At) {
        if self.change.as_ref().is_some_and(|(point, _)| *point == at) {
            match self.change.take().expect("checked script point").1 {
                Change::Replace(files) => self.successor = Some(files.publish()),
                Change::Rotate(files) => files.keep(&ROTATED_SECRET),
            }
        }
    }

    pub fn lose_mint(&mut self) {
        self.dropped_mint = true;
        self.frame.quiet.push(MINT);
    }

    pub fn routes(&self) -> Vec<&[u8]> {
        self.frame.routes().iter().map(|path| path.split(|byte| *byte == b'?').next().expect("route")).collect()
    }

    pub fn take_host(&mut self) -> crate::host::OneShot {
        std::mem::replace(&mut self.frame.host, Frame::act(&[b"help"]).host)
    }

    fn submitted(&mut self, submit: Submit) {
        if let Op::Close { fd } = submit.kind
            && Some(fd) == self.frame.box_store_root
            && submit.op.raw() & (1 << 63) != 0
        {
            // A real duplicate of the checked root belongs to the native store.
            // The rest of the script's file operations are virtual.
            skein_shell::close_startup_fd(fd);
            self.frame.box_store_root = None;
        }
        let mut after = None;
        let mut lose_send = None;
        if matches!(submit.kind, Op::Socket { .. }) {
            after = Some(At::Socket);
        } else if matches!(submit.kind, Op::Connect { .. }) {
            self.connections += 1;
            after = Some(At::Connect(self.connections));
        } else if let Op::Send { fd, .. } = submit.kind {
            self.sends += 1;
            if self.dropped_mint {
                lose_send = Some((fd, self.frame.requests.len()));
            }
        } else if let Op::Close { fd } = submit.kind
            && self.frame.sockets.contains_key(&fd)
            && self.frame.requests.last().is_some_and(|route| route.as_ref() == MINT)
        {
            after = Some(At::MintClosed);
        }
        let before = self.frame.requests.len();
        self.frame.submit(submit);
        if self.frame.requests.get(before).is_some_and(|route| route.as_ref() == b"/jig/v1/watch") {
            self.change(At::WatchSent);
        }
        if let Some((fd, before)) = lose_send
            && self.frame.requests.get(before).is_some_and(|route| route.as_ref() == MINT)
        {
            self.frame.sockets.get_mut(&fd).expect("opened exchange socket").eof = Some(());
        }
        if let Some(at) = after {
            self.change(at);
        }
    }
}

impl Turns for Script<'_> {
    fn reap(&mut self, out: &mut Queue<Complete>) {
        self.turns += 1;
        assert!(self.turns < 1500, "script did not settle");
        self.frame.reap_held();
        while let Some(complete) = self.frame.ready.pop() {
            out.push(complete);
        }
    }

    fn now(&self) -> Now {
        Now { now: self.frame.now, wall: Wall::EPOCH }
    }

    fn until(&self, deadline: Option<Time>) -> Option<Time> {
        deadline
    }

    fn in_flight(&self) -> u32 {
        self.frame.ready.len()
            + u32::try_from(self.frame.held.len()).expect("bounded script operations")
            + u32::from(self.frame.signal.is_some())
    }

    fn submit(&mut self, records: &mut Queue<Submit>, wait: Wait) {
        while let Some(submit) = records.pop() {
            self.submitted(submit);
        }
        self.frame.reap_held();
        if self.frame.ready.is_empty() {
            match wait {
                Wait::No => (),
                Wait::Until(at) => {
                    if self.in_flight() == 0 {
                        self.change(At::IdleWait);
                    }
                    self.frame.now = self.frame.now.max(at);
                }
                Wait::Forever => panic!("a script cannot advance without a deadline or completion"),
            }
        }
    }
}
