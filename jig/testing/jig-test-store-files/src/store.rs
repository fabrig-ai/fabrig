//! The component behind the domain worlds' durable store face.
use crate::Files;
use jig_protocol_store::{self as protocol, Below, Event, Io, Limits, Request, Stores};
use jig_test_domain as root;
use jig_test_store::{StoreOut, Up, route};
use skein_lib::{Duration, Env, Queue, Time, Token, Wall};
use std::collections::{BTreeMap, VecDeque};
use std::{cell::Cell, fmt, rc::Rc};

mod faults;
mod image;
mod readback;
mod timeline;
pub use image::StoreImage;
pub use readback::ReadbackFinding;
#[cfg(test)]
mod tests;

/// The installation's identifier these worlds draw: an empty store keeps it,
/// and a reopened one answers the one it kept (configuration.md, 7).
const INSTALLATION: [u8; 16] = [0; 16];

/// Store transport and disk faults (jig/docs/design/protocol/store/testing.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Hold { commits: u32 },
    Fail { commit: u64 },
    SlowPages { by: u32 },
    Kill { from: KillFrom, operation: u32 },
}
/// The submission or restart open from which file operations are counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KillFrom {
    Commit(u64),
    Open,
}
/// A commit held before it reaches the component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub number: u64,
    pub writes: Box<[root::Write]>,
    pub delay: u32,
}
type TurnText = fn(&[u8]) -> Option<Box<[u8]>>;

struct Delayed {
    event: Event,
    delay: u32,
}
/// The real component, with a typed mirror of its durable writes.
#[expect(
    clippy::struct_excessive_bools,
    reason = "generation pending, paused pages, held acknowledgements and failure are independent shell facts"
)]
pub struct Store {
    pub applied: u64,
    /// Independent whole prefixes, built from submitted writes.
    pub prefixes: BTreeMap<u64, BTreeMap<root::Key, root::Record>>,
    pub acknowledged: u64,
    submissions: BTreeMap<u64, Box<[root::Write]>>,
    kill: Option<(KillFrom, u32)>,
    counts: BTreeMap<u64, u32>,
    /// Whether this open serves a copy awaiting the core’s switch step.
    pub generation_pending: bool,
    pub switch_requests: u32,
    switch_watch: Option<Rc<Cell<u32>>>,
    wires: &'static [protocol::Wire],
    pub rows: BTreeMap<root::Key, root::Record>,
    pub pending: VecDeque<Pending>,
    pub held: VecDeque<u64>,
    component: Option<protocol::Store>,
    keep_reads: bool,
    sets: protocol::OwnerSets,
    turn_text: Option<TurnText>,
    files: Files,
    disk: Option<crate::disk::Disk>,
    routes: route::Routes,
    limits: root::Limits,
    checked: protocol::Checked,
    application: protocol::sizes::Application,
    /// The configured models the component names a role's models by.
    models: Rc<[jig_domain_core::Model]>,
    mirror_writes: bool,
    inflight: BTreeMap<u64, Box<[root::Write]>>,
    replies: Vec<Up>,
    delayed: VecDeque<Delayed>,
    hold_next: u32,
    holding: bool,
    fail_at: Option<u64>,
    page_delay: u32,
    pages_paused: bool,
    failed: bool,
}
impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store")
            .field("applied", &self.applied)
            .field("rows", &self.rows)
            .field("pending", &self.pending)
            .field("held", &self.held)
            .finish_non_exhaustive()
    }
}
impl Store {
    /// The component under a configuration's `models`, in its order.
    #[must_use]
    pub fn new(limits: &root::Limits, models: &[jig_domain_core::Model]) -> Store {
        Self::with_owner_sets(limits, models, protocol::OwnerSets::NONE)
    }
    /// Hand the binary's sets to the component before its first open.
    #[must_use]
    pub fn with_owner_sets(
        limits: &root::Limits,
        models: &[jig_domain_core::Model],
        sets: protocol::OwnerSets,
    ) -> Store {
        Self::starting_with_read_reuse(limits, models, sets, true, None)
    }
    /// Open the real store with typed start pages (protocol/store/loads.md, 1).
    #[must_use]
    pub fn starting(limits: &root::Limits, models: &[jig_domain_core::Model]) -> Store {
        Self::starting_with_owner_sets(limits, models, protocol::OwnerSets::NONE)
    }
    /// Open typed start pages with the binary's owner sets installed before open.
    #[must_use]
    pub fn starting_with_owner_sets(
        limits: &root::Limits,
        models: &[jig_domain_core::Model],
        sets: protocol::OwnerSets,
    ) -> Store {
        Self::with_owner_sets(limits, models, sets)
    }
    /// Use the directory-backed component even without owner sets.
    #[must_use]
    pub fn on_disk(limits: &root::Limits, models: &[jig_domain_core::Model]) -> Store {
        Self::build(limits, models, protocol::OwnerSets::NONE, true, true, None)
    }
    /// Select whether memory stores reuse checked payload records. Directory stores never keep reads.
    #[must_use]
    pub fn starting_with_read_reuse(
        limits: &root::Limits,
        models: &[jig_domain_core::Model],
        sets: protocol::OwnerSets,
        keep_reads: bool,
        page_rows: Option<u32>,
    ) -> Store {
        Self::build(limits, models, sets, false, keep_reads, page_rows)
    }
    fn build(
        limits: &root::Limits,
        models: &[jig_domain_core::Model],
        sets: protocol::OwnerSets,
        on_disk: bool,
        keep_reads: bool,
        page_rows: Option<u32>,
    ) -> Store {
        let mut component = component_limits(limits);
        if let Some(rows) = page_rows {
            component.store.page.rows = rows;
        }
        Self::prepared(
            limits,
            models,
            sets,
            on_disk,
            &component,
            jig_test_store::application(&limits.connector),
            keep_reads,
        )
    }
    // A fresh store checks its bounds; forks keep the checked result.
    fn prepared(
        limits: &root::Limits,
        models: &[jig_domain_core::Model],
        sets: protocol::OwnerSets,
        on_disk: bool,
        component_limits: &Limits,
        application: protocol::sizes::Application,
        keep_reads: bool,
    ) -> Store {
        let checked = protocol::check(component_limits).expect("world store limits");
        let disk = if sets.sets.is_empty() && !on_disk { None } else { Some(crate::disk::Disk::new(component_limits)) };
        let component = if let Some(disk) = &disk {
            protocol::Store::on_directory(&checked, application, models, disk.seeded())
        } else {
            let stores = Stores {
                store: Self::memory_store(&component_limits.store, keep_reads),
                secrets: Self::memory_store(&component_limits.secrets, keep_reads),
            };
            protocol::Store::over(&checked, application, models, stores)
        };
        let mut routes = route::Routes::new(limits.routes);
        routes.configure(limits);
        routes.configure_restore(component_limits).expect("restart page bounds fit");
        let mut store = Self::over_storage(
            limits,
            models.into(),
            sets,
            component,
            Files::new(),
            disk,
            application,
            routes,
            keep_reads,
        );
        store.prefixes.insert(0, BTreeMap::new());
        store.open();
        store
    }
    fn memory_store(limits: &skein_kv::Limits, keep_reads: bool) -> skein_kv::Store {
        let mut store = skein_kv::Store::memory(limits);
        store.keep_reads(keep_reads);
        store
    }
    #[expect(clippy::too_many_arguments, reason = "fresh and forked storage retain the same checked configuration")]
    fn over_storage(
        limits: &root::Limits,
        models: Rc<[jig_domain_core::Model]>,
        sets: protocol::OwnerSets,
        mut component: protocol::Store,
        files: Files,
        disk: Option<crate::disk::Disk>,
        application: protocol::sizes::Application,
        routes: route::Routes,
        keep_reads: bool,
    ) -> Store {
        let checked = component.checked();
        component.owner_sets(component_sets(sets));
        Store {
            applied: 0,
            prefixes: BTreeMap::new(),
            acknowledged: 0,
            submissions: BTreeMap::new(),
            kill: None,
            counts: BTreeMap::new(),
            generation_pending: false,
            switch_requests: 0,
            switch_watch: None,
            wires: &[],
            rows: BTreeMap::new(),
            pending: VecDeque::new(),
            held: VecDeque::new(),
            checked,
            component: Some(component),
            keep_reads,
            sets,
            turn_text: None,
            files,
            disk,
            routes,
            limits: *limits,
            application,
            models,
            mirror_writes: true,
            inflight: BTreeMap::new(),
            replies: Vec::new(),
            delayed: VecDeque::new(),
            hold_next: 0,
            holding: false,
            fail_at: None,
            page_delay: 0,
            pages_paused: false,
            failed: false,
        }
    }
    /// Set the shell's wire data for this and subsequent opens.
    pub fn wires(&mut self, wires: &'static [protocol::Wire]) {
        assert!(self.component.as_mut().expect("component").wires(wires));
        self.wires = wires;
    }
    /// Inspect the fake machine without changing the component's live handles.
    pub fn file_bytes(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        self.disk.as_mut().expect("directory-backed fixture").read(name)
    }
    pub fn generation_contents(&mut self, name: &[u8]) -> BTreeMap<Vec<u8>, Vec<u8>> {
        self.disk.as_mut().expect("directory-backed fixture").contents(name)
    }
    /// Consume the shell to inspect the actual component-owned wires row.
    #[must_use]
    pub fn into_wires(mut self) -> Box<[u8]> {
        let mut stores = self.component.take().expect("component").into_stores();
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: self.checked.limits().store };
        let mut above = Queue::uncapped();
        let mut below = Queue::uncapped();
        let key = protocol::keys::encode_own(&protocol::keys::Own::Wires, env.limits.key).expect("wires key");
        skein_kv::down(
            &mut stores.store,
            &env,
            skein_kv::Request::Get { owner: Token::new(0), key },
            &mut above,
            &mut below,
        );
        assert!(below.is_empty(), "map gets answer from the recovered memory map");
        let Some(skein_kv::Event::Got { value: Some(bytes), .. }) = above.pop() else {
            panic!("component wires row");
        };
        bytes
    }
    /// A fixture binary's host renderer, applied to the component's read bytes.
    /// The ordinary shell uses jig's smith renderer in the store route.
    pub fn transcript_text(&mut self, render: TurnText) {
        self.turn_text = Some(render);
    }
    /// Select the next binary's sets; they take effect on the next open.
    pub fn owner_sets(&mut self, sets: protocol::OwnerSets) {
        assert!(self.disk.is_some() || sets.sets.is_empty(), "construct with sets to use a directory store");
        self.sets = sets;
    }
    /// Make a real transcript read unread without altering its typed mirror.
    pub fn unread_transcript(&mut self, task: u64) {
        match &mut self.disk {
            Some(disk) => disk.unread_transcript(task),
            None => self.unread_memory_turn(task, 0),
        }
    }
    pub fn fault(&mut self, fault: Fault) {
        match fault {
            Fault::Hold { commits } => self.hold_next = commits,
            Fault::Fail { commit } => self.fail_at = Some(commit),
            Fault::SlowPages { by } => self.page_delay = by,
            Fault::Kill { from, operation } => {
                assert!(self.disk.is_some(), "operation cuts require a directory store");
                self.kill = Some((from, operation));
            }
        }
    }
    pub fn submit(&mut self, number: u64, writes: Box<[root::Write]>, delay: u32) {
        assert!(!self.failed, "a failed world must restart before writing");
        let previous = self.pending.back().map_or(self.applied, |pending| pending.number);
        assert_eq!(number, previous.checked_add(1).expect("bounded commit number"));
        if self.mirror_writes && self.disk.is_some() && self.sets.sets.is_empty() {
            let mut rows = self.prefixes.get(&(number - 1)).unwrap_or(&self.rows).clone();
            apply(&mut rows, number, &writes);
            self.prefixes.insert(number, rows);
            self.submissions.insert(number, writes.clone());
        }
        self.pending.push_back(Pending { number, writes, delay });
    }
    /// Release one commit, or hold its durable acknowledgement as the fault asks.
    ///
    /// # Errors
    /// Returns the selected or component-refused commit's number.
    pub fn tick(&mut self, hold: bool) -> Result<Option<u64>, u64> {
        self.tick_pages();
        if self.failed || self.reached_kill() {
            return Ok(None);
        }
        let Some(front) = self.pending.front_mut() else {
            return Ok(None);
        };
        if front.delay != 0 {
            front.delay -= 1;
            return Ok(None);
        }
        let pending = self.pending.pop_front().expect("checked front");
        if self.fail_at == Some(pending.number) {
            self.failed = true;
            self.pending.clear();
            return Err(pending.number);
        }
        self.holding = hold || self.hold_next != 0 || !self.held.is_empty();
        self.hold_next = self.hold_next.saturating_sub(1);
        if self.mirror_writes {
            self.inflight.insert(pending.number, pending.writes.clone());
        }
        if let Some(disk) = &mut self.disk
            && disk.sweep.iter().any(|(from, _)| *from == KillFrom::Commit(pending.number))
        {
            disk.operations = 0;
            disk.mutations.clear();
            disk.sweeping = Some(KillFrom::Commit(pending.number));
        }
        if let Some(disk) = &mut self.disk
            && let Some((KillFrom::Commit(number), operation)) = self.kill
            && number == pending.number
        {
            disk.operations = 0;
            disk.mutations.clear();
            disk.cut = Some(operation);
            self.kill = None;
        }
        let before = self.disk.as_ref().map_or(0, |disk| disk.operations);
        self.request(StoreOut::Commit { number: pending.number, writes: pending.writes });
        if let Some(disk) = &self.disk {
            self.counts.insert(pending.number, disk.operations - before);
        }
        if let Some(disk) = &mut self.disk
            && matches!(disk.sweeping, Some(KillFrom::Commit(_)))
        {
            disk.sweeping = None;
        }
        if self.reached_kill() {
            return Ok(None);
        }
        if self.failed {
            return Err(pending.number);
        }
        assert_eq!(self.applied, pending.number, "the synchronous stand-in settles the commit");
        if self.holding {
            Ok(None)
        } else {
            self.acknowledged = pending.number;
            Ok(Some(pending.number))
        }
    }
    pub fn release_held(&mut self) -> Option<u64> {
        if self.failed {
            None
        } else {
            let number = self.held.pop_front()?;
            self.acknowledged = number;
            Some(number)
        }
    }
    /// Use the announced catalogue for subsequent settings row encoding.
    pub fn catalogue(&mut self, names: Box<[jig_domain_core::settings::ModelName]>) {
        self.component.as_mut().expect("component exists").catalogue(names);
    }

    /// Crash and reopen under a configuration whose models may differ from the last.
    pub fn reconfigure(&mut self, seed: u64, models: &[jig_domain_core::Model]) -> Result<(), ReadbackFinding> {
        self.models = models.into();
        self.crash(seed)
    }
    pub fn crash(&mut self, seed: u64) -> Result<(), ReadbackFinding> {
        let component = self.component.take().expect("component exists");
        let application = self.application;
        self.component = Some(if let Some(disk) = &mut self.disk {
            drop(component);
            disk.crash(self.checked.limits(), seed);
            protocol::Store::on_directory(&self.checked, application, &self.models, disk.seeded())
        } else {
            let stores = component.into_stores();
            self.files.crash(seed);
            protocol::Store::over(&self.checked, application, &self.models, stores)
        });
        self.component.as_mut().expect("rebuilt component").owner_sets(component_sets(self.sets));
        assert!(self.component.as_mut().expect("rebuilt component").wires(self.wires));
        self.routes = self.routes.fresh();
        self.pending.clear();
        self.held.clear();
        self.inflight.clear();
        self.replies.clear();
        self.delayed.clear();
        self.holding = false;
        self.failed = false;
        self.hold_next = 0;
        self.fail_at = None;
        if let Some(disk) = &mut self.disk
            && let Some((KillFrom::Open, operation)) = self.kill
        {
            disk.cut = Some(operation);
        }
        if let Some(disk) = &mut self.disk
            && disk.sweep.iter().any(|(from, _)| *from == KillFrom::Open)
        {
            disk.sweeping = Some(KillFrom::Open);
        }
        self.open();
        self.kill = None;
        if self.disk.is_some() && self.sets.sets.is_empty() && !self.reached_kill() {
            assert!(self.applied >= self.acknowledged, "acknowledged prefix survives");
            let actual = self.readback();
            if self.reached_kill() {
                return Ok(());
            }
            let actual = actual?;
            assert_eq!(Some(&actual), self.prefixes.get(&self.applied), "recovery is one whole submitted prefix");
            self.rows = actual;
            self.prefixes.retain(|number, _| *number <= self.applied);
            self.submissions.retain(|number, _| *number <= self.applied);
            self.acknowledged = self.applied;
        }
        Ok(())
    }
    /// Fork only the selected file-operation boundaries (domain/testing.md, 4).
    /// Unarmed stores do not split or change their operation boundaries.
    pub fn sweep_kills(&mut self, cuts: Vec<(KillFrom, u32)>) {
        if let Some(disk) = &mut self.disk {
            disk.sweep = cuts;
        } else {
            assert!(cuts.is_empty(), "operation sweeps require a directory store");
        }
    }

    /// Take the cut selected by this child.
    pub fn take_forked_kill(&mut self) -> Option<(KillFrom, u32)> {
        self.disk.as_mut().and_then(|disk| disk.fork_child.take())
    }

    /// Drain the parent's completed cuts.
    pub fn take_passed_kills(&mut self) -> Vec<(KillFrom, u32)> {
        self.disk.as_mut().map_or_else(Vec::new, |disk| std::mem::take(&mut disk.forked))
    }

    /// Whether the disk has stopped serving operations at the selected cut.
    #[must_use]
    pub fn reached_kill(&self) -> bool {
        self.disk.as_ref().is_some_and(|disk| disk.reached)
    }
    /// Operations served during a commit's submission to the component.
    #[must_use]
    pub fn operation_count(&self, commit: u64) -> u32 {
        *self.counts.get(&commit).expect("counted disk commit")
    }
    /// Operations served since the latest directory open.
    #[must_use]
    pub fn open_operation_count(&self) -> u32 {
        self.disk.as_ref().expect("directory store").operations
    }
    /// Writes, syncs and renames counted from the latest open or selected commit.
    #[must_use]
    pub fn mutation_operations(&self) -> &[u32] {
        &self.disk.as_ref().expect("directory store").mutations
    }
    /// Copy the durable image, then cold-open it without resubmitting history.
    pub fn fork(&self) -> Result<Store, ReadbackFinding> {
        let mut fresh = self.image().shell();
        fresh.rows.clone_from(&self.rows);
        fresh.prefixes.clone_from(&self.prefixes);
        fresh.submissions.clone_from(&self.submissions);
        fresh.acknowledged = self.acknowledged;
        fresh.turn_text = self.turn_text;
        fresh.switch_watch.clone_from(&self.switch_watch);
        fresh.open();
        fresh.page_delay = self.page_delay;
        Ok(fresh)
    }
    /// Save fixture rows in one numbered transaction with the deployment header.
    pub fn seed(&mut self, rows: Box<[root::Record]>) {
        assert!(self.pending.is_empty(), "seed only between root commits");
        let key = root::Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment));
        let root::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(mut header))) =
            self.rows.get(&key).expect("fixture seed follows the first root commit").clone()
        else {
            panic!("the header has its deployment key");
        };
        let number = self.applied.checked_add(1).expect("bounded fixture commit");
        let mut writes = Vec::with_capacity(rows.len() + 1);
        for row in rows {
            match row {
                root::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(seed))) => {
                    header = seed;
                }
                row => writes.push(root::Write::Save(row)),
            }
        }
        header.commits = number;
        let mut parts = Vec::new();
        for write in &writes {
            if let root::Write::Save(root::Record::Core(jig_domain_core::Record::Tasks(
                jig_domain_tasks::Stored::Live(row),
            ))) = write
            {
                parts.push(root::Write::Save(root::Record::Core(jig_domain_core::Record::Tasks(
                    jig_domain_tasks::Stored::LiveCold {
                        number: row.number,
                        spec: Box::new(row.spec.clone()),
                        contract: row.contract.clone(),
                        authority: row.authority.clone(),
                        instructions: row.instructions().map(Box::from),
                    },
                ))));
            }
        }
        writes.extend(parts);
        writes.push(root::Write::Save(root::Record::Core(jig_domain_core::Record::Core(
            jig_domain_core::CoreRecord::Deployment(header),
        ))));
        self.submit(number, writes.into_boxed_slice(), 0);
        assert_eq!(self.tick(false), Ok(Some(number)), "seed reaches the real component");
    }
    pub fn ask(&mut self, out: StoreOut) {
        match out {
            StoreOut::Commit { number, writes } => self.submit(number, writes, 0),
            out @ (StoreOut::ConnectorLoad { .. } | StoreOut::Engine(_)) => {
                self.request(out);
            }
        }
    }
    /// Count every switch request, even on a fork or for an already-open generation.
    pub fn watch_switch(&mut self, requests: Rc<Cell<u32>>) {
        self.switch_watch = Some(requests);
    }
    fn request(&mut self, out: StoreOut) {
        if matches!(out, StoreOut::Engine(jig_domain_core::engine::store::Out::Switch)) {
            if let Some(watch) = &self.switch_watch {
                watch.set(watch.get().checked_add(1).expect("bounded switches"));
            }
            if self.generation_pending {
                self.switch_requests += 1;
            }
        }
        let mut immediate = Queue::uncapped();
        if let Some(request) = route::down(&mut self.routes, out, self.generation_pending, &mut immediate) {
            self.drive(VecDeque::from([request]), Queue::uncapped());
        } else {
            while let Some(reply) = immediate.pop() {
                self.replies.push(reply);
            }
        }
    }
    pub fn answers(&mut self) -> Vec<Up> {
        let mut replies = std::mem::take(&mut self.replies);
        if let Some(render) = self.turn_text {
            for reply in &mut replies {
                if let Up::Root(root::Event::Store(jig_domain_core::engine::store::In::Loaded {
                    result:
                        jig_domain_core::engine::store::Answer::Rows(jig_domain_core::engine::store::Rows::Turns {
                            turns: rows,
                            ..
                        }),
                    ..
                })) = reply
                {
                    for (row, text) in rows {
                        *text = render(&row.transcript);
                    }
                }
            }
        }
        replies
    }
    // Give engine answers to the kit, retaining connector pages and application
    // failures in their existing order for the application's systems stand.
    pub(crate) fn engine_answers(&mut self) -> Vec<jig_domain_core::engine::store::In> {
        let mut answers = Vec::new();
        for reply in self.answers() {
            match reply {
                Up::Root(root::Event::Store(input)) => answers.push(input),
                own => self.replies.push(own),
            }
        }
        answers
    }

    #[must_use]
    pub fn loading(&self) -> bool {
        !self.delayed.is_empty() || !self.routes.idle()
    }
    fn open(&mut self) {
        self.component.as_mut().expect("component").prepared_schemas(binary_schemas());
        let root = match &self.disk {
            Some(disk) => disk.root(),
            None => self.files.root(),
        };
        self.drive(
            VecDeque::from([Request::Open {
                purpose: jig_protocol_store::Purpose::Serve,
                owner: Token::new(0),
                root,
                installation: INSTALLATION,
            }]),
            Queue::uncapped(),
        );
        assert!(!self.failed, "durable stores reopen after their files are cut");
        if !self.rows.is_empty() && !self.reached_kill() && (self.disk.is_none() || !self.sets.sets.is_empty()) {
            self.refresh_upgraded_rows();
        }
    }
    /// Read back the rows an upgrade can change, including the seal's header.
    fn refresh_upgraded_rows(&mut self) {
        use jig_domain_core::{CoreKey, Key};
        let keys: Vec<_> = self
            .rows
            .keys()
            .filter_map(|key| {
                if let root::Key::Core(key @ Key::Core(CoreKey::RunProof(_) | CoreKey::Deployment)) = key {
                    Some(key.clone())
                } else {
                    None
                }
            })
            .collect();
        for key in keys {
            self.drive(
                VecDeque::from([Request::Get { owner: Token::new(0), key: protocol::Get::Jig(key) }]),
                Queue::uncapped(),
            );
        }
        assert!(!self.failed, "upgraded mirror rows read back through the component");
    }
    fn env(&self) -> Env<Limits> {
        Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *self.checked.limits() }
    }
    fn drive(&mut self, mut requests: VecDeque<Request>, mut above: Queue<Event>) {
        let mut below = Below {
            store: Queue::uncapped(),
            secrets: Queue::uncapped(),
            transcripts: Queue::uncapped(),
            checkpoints: Queue::uncapped(),
        };
        loop {
            if self.reached_kill() {
                return;
            }
            let env = self.env();
            if let Some(disk) = &mut self.disk {
                disk.drive(self.component.as_mut().expect("component exists"), &env, &mut above);
            }
            if let Some(event) = above.pop() {
                self.event(event, &mut requests);
                continue;
            }
            if let Some(request) = requests.pop_front() {
                let env = self.env();
                if let Some(disk) = &mut self.disk {
                    disk.request(self.component.as_mut().expect("component exists"), &env, request, &mut above);
                } else {
                    protocol::down(
                        self.component.as_mut().expect("component exists"),
                        &env,
                        request,
                        &mut above,
                        &mut below,
                    );
                }
                continue;
            }
            let io = if let Some(request) = below.transcripts.pop() {
                Io::Transcripts(self.file(request))
            } else if let Some(request) = below.store.pop() {
                Io::Store(self.file(request))
            } else if let Some(request) = below.secrets.pop() {
                Io::Secrets(self.file(request))
            } else {
                break;
            };
            let env = self.env();
            protocol::up(self.component.as_mut().expect("component exists"), &env, io, &mut above, &mut below);
        }
    }
    fn file(&mut self, request: skein_io::file::Request) -> protocol::Arrived {
        assert!(self.disk.is_none(), "directory file operations belong to the host");
        self.files.answer(request)
    }
    fn event(&mut self, event: Event, requests: &mut VecDeque<Request>) {
        match event {
            Event::Opened { last, pending, .. } => {
                self.applied = last;
                self.generation_pending = pending;
            }
            event @ Event::Switched { .. } => {
                self.generation_pending = false;
                self.route(event, requests);
            }
            Event::Committed { number, .. } => {
                if self.mirror_writes {
                    let writes = self.inflight.remove(&number).expect("commit belongs to the root");
                    apply(&mut self.rows, number, &writes);
                }
                self.applied = number;
                if self.holding {
                    self.held.push_back(number);
                }
            }
            // Worlds have no printed open progress lines.
            Event::Decoded { .. }
            | Event::Undecodable { .. }
            | Event::Rehearsing { .. }
            | Event::Back { .. }
            | Event::BackRefused { .. }
            | Event::Closed { .. } => {
                unreachable!("an engine store never rehearses or goes back")
            }
            Event::Got { owner, row } if owner == Token::new(0) => {
                let Some(protocol::Row::Jig(row)) = row else {
                    panic!("upgraded jig row remains at its key");
                };
                let row = root::Record::Core(row);
                self.rows.insert(row.key(), row);
            }
            event @ (Event::Failed { .. } | Event::FrameTooLarge { .. }) => {
                self.failed = true;
                if !self.routes.idle() {
                    self.route(event, requests);
                }
            }
            event @ Event::OpenRefused { .. } if !self.routes.idle() => {
                self.failed = true;
                self.route(event, requests);
            }
            Event::OpenRefused { why, .. } => panic!("world store open refused: {why:?}"),
            event @ (Event::Page { .. } | Event::Loaded { .. } | Event::Read { .. })
                if self.page_delay != 0 || self.pages_paused =>
            {
                self.delayed.push_back(Delayed { event, delay: self.page_delay });
            }
            event @ (Event::Corrupt { .. } | Event::PageRefused { .. }) => {
                self.failed = true;
                self.route(event, requests);
            }
            Event::Job { owner, of: protocol::Owner::Jig, job, page } => {
                let answer = protocol::jobs::page(&job, &page, self.component.as_mut().expect("component exists"));
                requests.push_back(Request::Job { owner, answer });
            }
            event @ (Event::Checkpointed { .. }
            | Event::CheckpointRefused { .. }
            | Event::Restored { .. }
            | Event::RestoreRefused { .. }
            | Event::CheckpointHeld { .. }
            | Event::CheckpointRemoved { .. }
            | Event::Job {
                of: protocol::Owner::Skein | protocol::Owner::Smith | protocol::Owner::Application,
                ..
            }
            | Event::Ran { .. }
            | Event::Census { .. }
            | Event::Page { .. }
            | Event::Loaded { .. }
            | Event::Read { .. }
            | Event::Got { .. }
            | Event::Turns { .. }
            | Event::Output { .. }
            | Event::WindowFailed { .. }
            | Event::Unread { .. }
            | Event::Kept { .. }
            | Event::Carried { .. }
            | Event::Stale { .. }
            | Event::Erased { .. }
            | Event::SecretsNotReady { .. }
            | Event::Secret { .. }
            | Event::SecretsLoaded { .. }) => self.route(event, requests),
        }
    }
    fn route(&mut self, event: Event, requests: &mut VecDeque<Request>) {
        let mut outputs = Queue::uncapped();
        route::up(&mut self.routes, event, &mut outputs);
        while let Some(output) = outputs.pop() {
            match output {
                Up::Ask(request) => requests.push_back(request),
                output @ Up::Root(_) => self.replies.push(output),
            }
        }
    }
    /// Suspend captured pages without losing their original store flights.
    pub fn pause_pages(&mut self, paused: bool) {
        self.pages_paused = paused;
    }
    /// Replace a captured restore page by a refusal on that same store flight.
    pub fn refuse_held_page(&mut self, failure: protocol::restore::Failure) {
        let Some(Delayed { event: Event::Page { owner, .. }, .. }) = self.delayed.pop_front() else {
            panic!("a held restore page")
        };
        let mut next = VecDeque::new();
        self.event(Event::PageRefused { owner, failure }, &mut next);
        assert!(next.is_empty(), "the refused flight is terminal");
    }
    fn tick_pages(&mut self) {
        if self.pages_paused {
            return;
        }
        let mut ready = Queue::uncapped();
        let count = self.delayed.len();
        for _ in 0..count {
            let mut delayed = self.delayed.pop_front().expect("counted pages");
            delayed.delay = delayed.delay.saturating_sub(1);
            if delayed.delay == 0 {
                ready.push(delayed.event);
            } else {
                self.delayed.push_back(delayed);
            }
        }
        // Released pages route directly; continuations alone receive the next delay.
        let mut requests = VecDeque::new();
        while let Some(event) = ready.pop() {
            self.route(event, &mut requests);
        }
        self.drive(requests, Queue::uncapped());
    }
}
// Default memory worlds keep history ranges without registry planning; explicit sets describe upgrade fixtures.
const HISTORY_SETS: protocol::OwnerSets = protocol::OwnerSets {
    sets: &[protocol::OwnerSet {
        level: None,
        jobs: &[],
        families: &[
            protocol::KeptFamily {
                retired: &[],
                types: &[],
                frames: None,
                output: None,
                ..protocol::STORE_FAMILIES[3]
            },
            protocol::KeptFamily { retired: &[], types: &[], ..protocol::STORE_FAMILIES[4] },
        ],
        ..protocol::JIG_STORE_SET
    }],
};
// Only immutable schemas from the fixture's constant texts outlive a test.
fn binary_schemas() -> &'static [skein_codec::schema::Schema] {
    static SCHEMAS: std::sync::OnceLock<Box<[skein_codec::schema::Schema]>> = std::sync::OnceLock::new();
    SCHEMAS.get_or_init(|| {
        protocol::OwnerSets { sets: &[protocol::SKEIN_SET, protocol::SMITH_SET, protocol::JIG_STORE_SET] }.prepare()
    })
}

fn component_sets(sets: protocol::OwnerSets) -> protocol::OwnerSets {
    // Domain worlds exercise log storage without pricing layout planning;
    // explicit upgrade fixtures supply registered families themselves.
    if sets.sets.is_empty() { HISTORY_SETS } else { sets }
}

/// Derive admission from the caller's actual budgets, never from fixture counts.
#[must_use]
pub fn component_limits(root: &root::Limits) -> Limits {
    let mut kv = skein_kv::Limits {
        key: u32::MAX,
        value: u32::MAX,
        ops: u32::MAX,
        commit: u32::MAX,
        queued: 8,
        queued_bytes: u64::MAX,
        budget: 4 * 1024 * 1024,
        segment: 1,
        snapshot_after: 1,
        chunk: 1,
        page: skein_kv::Page { rows: 2, bytes: u32::MAX },
        record: 1,
        log: 1 << 40,
        logs: 16,
        deadline: Duration::from_secs(1),
    };
    let sizes = protocol::sizes::check_commits(
        &root.engine,
        &jig_test_store::application(&root.connector),
        &protocol::sizes::Commits { in_flight: root.journal.commits, writes: root.journal.writes },
        &kv,
        1,
    )
    .expect("root's actual journal and map rows fit the store");
    kv.key = sizes.key;
    kv.value = sizes.value;
    kv.ops = sizes.ops;
    kv.commit = sizes.commit;
    kv.queued_bytes = u64::from(sizes.commit) * u64::from(kv.queued);
    kv.segment = u64::from(sizes.commit) * 2;
    kv.snapshot_after = u64::from(sizes.commit);
    kv.chunk = skein_kv::chunk_bytes(sizes.key, sizes.value).expect("bounded largest row");
    // One task can hold every history row of an admitted commit in one record.
    kv.record = sizes.commit;
    kv.page.bytes = sizes.key.checked_add(sizes.value).expect("one largest row fits").max(kv.record);
    protocol::sizes::whole(kv.chunk).expect("the largest row chunk also holds the whole manifest");
    Limits {
        core: root.engine,
        store: kv,
        secrets: kv,
        commits: protocol::sizes::Commits { in_flight: root.journal.commits, writes: root.journal.writes },
        joins: 128,
        queue: 8,
        files: 8,
        reads: root.engine.load_slots.checked_add(root.engine.tasks.tasks).expect("bounded readers"),
        fetch: 16_777_216,
        checkpoints: jig_protocol_store::checkpoints::Checkpoints { keep: 2 },
        orphan_erases: 1,
        held: 2,
    }
}

fn apply(rows: &mut BTreeMap<root::Key, root::Record>, number: u64, writes: &[root::Write]) {
    timeline::apply(rows, number, writes);
    for write in writes {
        match write {
            root::Write::DropTranscript { task } => {
                rows.retain(|key, _| {
                    if let root::Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Turn {
                        task: owner,
                        ..
                    })) = key
                    {
                        owner != task
                    } else {
                        true
                    }
                });
            }
            // The committed seal has a store-assigned epoch.
            root::Write::Save(root::Record::Core(jig_domain_core::Record::Tasks(
                jig_domain_tasks::Stored::TimelineSeal(_),
            )))
            | root::Write::Output { .. }
            | root::Write::DropHistory { .. }
            | root::Write::Wires => {}
            root::Write::CopySettingsRevision(number) => {
                use jig_domain_core as core;
                let key = root::Key::Core(core::Key::Core(core::CoreKey::Settings(core::settings::Key::Held(*number))));
                let root::Record::Core(core::Record::Core(core::CoreRecord::Settings(
                    core::settings::Record::Revision { revision, .. },
                ))) = rows.get(&key).expect("held revision").clone()
                else {
                    panic!("revision row")
                };
                let row = root::Record::Core(core::Record::Core(core::CoreRecord::Settings(
                    core::settings::Record::Revision { history: true, revision },
                )));
                rows.insert(row.key(), row);
            }
            root::Write::Save(row) => {
                rows.insert(row.key(), row.clone());
            }
            root::Write::Erase(key) => {
                rows.remove(key);
            }
        }
    }
}
