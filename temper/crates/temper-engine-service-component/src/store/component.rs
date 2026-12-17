//! The component's deployment store (protocol/services.md, 4.2).
use super::{KERNEL_HANDOFF_ENTRIES, OWNER_SETS, WIRES, route};
use alloc::boxed::Box;
use jig_protocol_store as protocol;
use protocol::host::{Hosted, Lane, NotReady};
use route::Up;
use skein_io::kernel::{Complete, Done, Fd, Op, Submit};
use skein_lib::{Queue, Time, Token};
use temper_engine_domain as root;

const MASK: u64 = (1_u64 << 60) - 1;
#[derive(Debug)]
#[cfg_attr(
    test,
    expect(clippy::struct_excessive_bools, reason = "tests can hold a startup page or its mark independently")
)]
pub struct Store {
    logs: skein_lib::List<Fd>,
    #[cfg(test)]
    pub(crate) forge_loads: skein_lib::List<Option<u64>>,
    #[cfg(test)]
    pub(crate) erases: u32,
    #[cfg(test)]
    pub(crate) hold_mark: bool,
    #[cfg(test)]
    pub(crate) hold_load: bool,
    #[cfg(test)]
    pub(crate) held_load: Option<root::StoreRequest>,
    #[cfg(test)]
    pub(crate) held_mark: Option<root::StoreRequest>,
    #[cfg(test)]
    pub(crate) secret_requests: u32,
    #[cfg(test)]
    pub(crate) schema_input: &'static [skein_codec::schema::Schema],
    #[cfg(test)]
    pub(crate) fixture_admission: Option<Box<crate::tests::fixtures::StoreAdmission>>,
    // Keep the store's machines in place when the substrate moves to an engine.
    pub(crate) host: Box<Hosted>,
    /// A directly adopted deployment envelope installs runtime bounds on Opened.
    pub(crate) install_on_open: Option<()>,
    pub(crate) routes: route::Routes,
    pub(crate) routed: Queue<Up>,
    pub(crate) submitted: Queue<Submit>,
    pub(crate) opened: bool,
    pub(crate) pending_generation: bool,
    /// The installation's identifier: the drawn one until the store opens,
    /// then the one it keeps (jig's protocol/store/keys.md 1.4).
    pub(crate) installation: [u8; 16],
}

impl Store {
    #[must_use]
    pub fn opening_limits(&self) -> protocol::Limits {
        *self.host.limits()
    }

    #[must_use]
    pub fn new(
        application: &root::Limits,
        checked: &protocol::Checked,
        models: &[jig_domain_core::Model],
        seeds: &crate::settings::Seeds,
    ) -> Self {
        let installation = seeds.installation;
        let routes = Self::routes(
            application,
            temper_protocol_store::bounds(&application.forge, application.tasks.spec_bytes)
                .expect("checked family bounds"),
            seeds,
        );
        let application_sizes = temper_protocol_store::application(&application.forge, application.tasks.spec_bytes)
            .expect("checked application sizes");
        let seed = u64::from_le_bytes(*installation.first_chunk::<8>().expect("installation seed"));
        let mut host = Box::new(Hosted::new(checked, application_sizes, models, seed, NotReady::Above));
        assert!(host.component.wires(&WIRES), "valid engine wires before open");
        host.component.owner_sets(OWNER_SETS);
        host.component.keyspaces(temper_protocol_store::KEYSPACES);
        Self {
            logs: skein_lib::List::uncapped(),
            #[cfg(test)]
            forge_loads: skein_lib::List::with_capacity(128),
            #[cfg(test)]
            erases: 0,
            #[cfg(test)]
            hold_mark: false,
            #[cfg(test)]
            hold_load: false,
            #[cfg(test)]
            held_load: None,
            #[cfg(test)]
            held_mark: None,
            #[cfg(test)]
            secret_requests: 0,
            #[cfg(test)]
            schema_input: &[],
            #[cfg(test)]
            fixture_admission: None,
            routes,
            routed: Queue::uncapped(),
            host,
            install_on_open: None,
            submitted: Queue::with_capacity(KERNEL_HANDOFF_ENTRIES),
            opened: false,
            pending_generation: false,
            installation,
        }
    }
    pub(crate) fn routes(
        application: &root::Limits,
        bounds: temper_protocol_store::Bounds,
        seeds: &crate::settings::Seeds,
    ) -> route::Routes {
        route::Routes::new(
            application,
            bounds,
            skein_lib::CryptoRng::new(&seeds.crypto, 0x4348_5054).expect("validated cryptographic seed"),
        )
    }
    /// The binary's name for the floor row, supplied before adopting the store.
    pub fn build_name(&mut self, name: &'static str) {
        self.host.component.build_name(name);
    }
    /// Replace the binary's sets before adopting its deployment directory.
    pub(crate) fn owner_sets(&mut self, sets: protocol::OwnerSets) {
        self.host.component.owner_sets(sets);
    }
    /// Supply parsed binary texts before opening the store. Only exact text matches are reused.
    pub fn prepared_schemas(&mut self, schemas: &'static [skein_codec::schema::Schema]) {
        self.host.component.prepared_schemas(schemas);
        #[cfg(test)]
        {
            self.schema_input = schemas;
        }
    }
    /// Whether the component has reported that its deployment opened.
    #[must_use]
    pub const fn opened(&self) -> bool {
        self.opened
    }
    pub fn adopt(&mut self, fd: Fd, user: u32) -> Result<(), Fd> {
        self.host.adopt(fd, user, self.installation)
    }
    /// Rehearse over a whole copy of `source` in `scratch` (jig's protocol/store/opening-rehearsal.md, 1),
    /// opened before an engine is sized, as a start opens its store.
    pub fn adopt_rehearsal(&mut self, source: Fd, scratch: Fd, user: u32) -> Result<(), Fd> {
        self.host.adopt_mode(
            source,
            user,
            self.installation,
            protocol::host::Adoption::Rehearse { scratch, reach: protocol::Reach::Whole },
        )
    }
    pub fn down(&mut self, out: root::StoreRequest) -> Result<(), route::Refusal> {
        let out = match out {
            root::StoreRequest::Catalogue { names } => {
                self.host.component.catalogue(names);
                return Ok(());
            }
            out @ (root::StoreRequest::Checkpoint { .. }
            | root::StoreRequest::Switch
            | root::StoreRequest::Commit { .. }
            | root::StoreRequest::Load { .. }
            | root::StoreRequest::PartRead { .. }
            | root::StoreRequest::Engine(_)) => out,
        };
        #[cfg(test)]
        if self.hold_mark
            && let root::StoreRequest::Commit { writes, .. } = &out
            && writes.contains(&root::Write::Wires)
        {
            assert!(self.held_mark.is_none(), "one held startup mark");
            self.held_mark = Some(out);
            return Ok(());
        }
        #[cfg(test)]
        if self.hold_load
            && let root::StoreRequest::Load { .. } = &out
        {
            assert!(self.held_load.is_none(), "one held startup page");
            self.held_load = Some(out);
            return Ok(());
        }
        let request = route::down(&mut self.routes, out)?;
        self.host.ask(request);
        Ok(())
    }
    /// Get answers stay in this pass; secret writes' terminals are handed to their owner.
    pub fn secrets(&mut self, owner: Token, request: protocol::Secrets) -> Option<protocol::Event> {
        #[cfg(test)]
        {
            self.secret_requests = self.secret_requests.checked_add(1).expect("test secret requests");
        }
        #[cfg(test)]
        if owner == crate::forge::records::LOAD
            && let protocol::Secrets::Load { after, .. } = &request
        {
            self.forge_loads.push(*after).expect("test page trace");
        }
        #[cfg(test)]
        if let protocol::Secrets::Erase { .. } = &request {
            self.erases = self.erases.checked_add(1).expect("test erases");
        }
        self.host.secrets(owner, request)
    }
    #[must_use]
    pub fn work_pending(&self, now: Time) -> bool {
        self.host.work_pending(now) || !self.routed.is_empty() || !self.submitted.is_empty()
    }
    #[must_use]
    pub fn closed(&self) -> bool {
        self.host.closed() && self.idle()
    }
    #[must_use]
    pub fn idle(&self) -> bool {
        (self.host.closing() || self.routes.idle())
            && self.routed.is_empty()
            && self.submitted.is_empty()
            && self.host.idle()
    }
    pub fn close(&mut self) {
        self.host.close();
        for _ in 0..self.routed.len() {
            let _up = self.routed.pop();
        }
    }
    pub fn close_settled(&mut self) {
        self.host.close_settled();
    }
    /// The opened log handles, including opens completed before a root existed.
    /// Worlds observing a durable write can seed their ordinary completion observer.
    #[must_use]
    pub fn log_descriptors(&self) -> &[Fd] {
        self.logs.as_slice()
    }
    fn observe_log(&mut self, complete: &Complete) {
        match &complete.kind {
            Op::Open { path, .. } => {
                let mut leaf = path.as_ref();
                for (index, byte) in path.iter().enumerate() {
                    if *byte == b'/' {
                        leaf = path.get(index.checked_add(1).expect("path index")..).expect("leaf");
                    }
                }
                if let Some(number) = leaf.strip_prefix(b"log-") {
                    let mut numeric = number.len() == 20;
                    for byte in number {
                        numeric &= byte.is_ascii_digit();
                    }
                    if numeric && let Ok(result) = &complete.result {
                        match result {
                            Done::Fd(fd) => {
                                if !self.logs.as_slice().contains(fd) {
                                    self.logs.push(*fd).expect("owned log handles");
                                }
                            }
                            Done::Nothing
                            | Done::Count(_)
                            | Done::Accepted { .. }
                            | Done::Bound(_)
                            | Done::Stat(_)
                            | Done::Spawned { .. }
                            | Done::Exit(_)
                            | Done::ChildUsage(_)
                            | Done::Signalled(_)
                            | Done::Window(_)
                            | Done::Usage(_) => {}
                        }
                    }
                }
            }
            Op::Close { fd } => {
                for index in 0..self.logs.len() {
                    if self.logs.get(index) == Some(fd) {
                        let _closed = self.logs.swap_remove(index);
                        break;
                    }
                }
            }
            Op::Socket { .. }
            | Op::Bind { .. }
            | Op::Listen { .. }
            | Op::Accept { .. }
            | Op::Connect { .. }
            | Op::Recv { .. }
            | Op::Send { .. }
            | Op::Shutdown { .. }
            | Op::Read { .. }
            | Op::Write { .. }
            | Op::Append { .. }
            | Op::Truncate { .. }
            | Op::Sync { .. }
            | Op::Lock { .. }
            | Op::Stat { .. }
            | Op::Rename { .. }
            | Op::HardLink { .. }
            | Op::ReadLink { .. }
            | Op::Remove { .. }
            | Op::MakeDirectory { .. }
            | Op::List { .. }
            | Op::Spawn { .. }
            | Op::Wait { .. }
            | Op::ReapWithUsage { .. }
            | Op::Signal { .. }
            | Op::Usage
            | Op::Window { .. }
            | Op::ReadSignal { .. }
            | Op::PipeRead { .. }
            | Op::PipeWrite { .. }
            | Op::Cancel { .. } => {}
        }
    }
    pub fn complete(&mut self, mut complete: Complete) {
        self.observe_log(&complete);
        let index = match complete.op.raw() >> 60_u32 {
            8 => 0,
            9 => 1,
            10 => 2,
            12 => 3,
            _ => unreachable!("store driver namespace"),
        };
        complete.op = Token::new(complete.op.raw() & MASK);
        if let Op::Cancel { target } = &mut complete.kind {
            *target = Token::new(target.raw() & MASK);
        }
        let lane = *Lane::ALL.get(index).expect("driver index");
        self.host.complete(lane, complete);
        self.publish();
    }
    fn publish(&mut self) {
        for _ in 0..self.host.submissions() {
            let protocol::host::Submission { lane, mut submit } = self.host.pop_submission().expect("host submissions");
            let prefix = *crate::tokens::STORE.get(lane.index()).expect("driver prefix");
            submit.op = Token::new(submit.op.raw() | prefix);
            if let Op::Cancel { target } = &mut submit.kind {
                *target = Token::new(target.raw() | prefix);
            }
            self.submitted.push(submit);
        }
    }
    pub fn clock(&mut self, now: Time, wall: skein_lib::Wall) {
        self.host.clock(now, wall);
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        self.host.next_deadline()
    }
    pub fn opening_job(&mut self, event: protocol::Event) -> bool {
        route::job(&mut self.routes, &mut self.host.component, event, &mut self.routed);
        for _ in 0..self.routed.len() {
            match self.routed.pop().expect("opening route") {
                Up::Ask(request) => self.host.ask(request),
                Up::Root(_) | Up::Failed { .. } | Up::FrameTooLarge { .. } => return false,
            }
        }
        true
    }
    pub fn iterate(&mut self) {
        self.host.iterate();
        self.publish();
    }
}
impl Store {
    /// Use an opened store and the facts its Open terminal gave, retaining checked routes and drivers.
    #[must_use]
    pub fn on_opened(mut self, component: jig_protocol_store::Store, installation: [u8; 16], pending: bool) -> Self {
        self.host.component = component;
        self.opened = true;
        self.pending_generation = pending;
        self.installation = installation;
        self
    }
    pub fn exchange_component(&mut self, component: jig_protocol_store::Store) -> jig_protocol_store::Store {
        core::mem::replace(&mut self.host.component, component)
    }
    pub fn ask(&mut self, request: jig_protocol_store::Request) {
        self.host.ask(request);
    }
    pub fn events(&mut self) -> &mut Queue<jig_protocol_store::Event> {
        &mut self.host.above
    }
    #[must_use]
    pub fn mark_durable(&self) -> bool {
        self.host.mark_durable()
    }
    pub fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submitted
    }
}
