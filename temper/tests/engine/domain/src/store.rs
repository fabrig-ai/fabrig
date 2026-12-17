//! Temper's worlds over jig's real store and the service's store routing.
mod evidence;
pub mod laid;
pub use evidence::{key, parts, repository, value};

use jig_domain_core::{self as jig, engine::store as engine_store};
use jig_domain_tasks as tasks;
use jig_protocol_store::core_v6::Record as _;
use jig_protocol_store::{self as protocol, Below, Event, Io, Limits, Request, Stores};
use jig_test_store_files::{Directory, Files};
use skein_lib::{Env, Queue, Time, Token, Wall};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use temper_engine_domain::{self as engine, Deployment, JournalLimits, Key, Range, Record, Write};
use temper_engine_service_vocabulary::store::route::{self, Up};

/// The kit's binary texts, warmed outside heap measurements of a world.
#[must_use]
pub fn prepared_schemas() -> &'static [skein_codec::schema::Schema] {
    static SCHEMAS: std::sync::OnceLock<Box<[skein_codec::schema::Schema]>> = std::sync::OnceLock::new();
    SCHEMAS.get_or_init(temper_engine_service_vocabulary::store::prepare_schemas)
}

pub const LIMITS: JournalLimits = JournalLimits {
    commits: 3,
    held: 12,
    writes: 4,
    deliveries: 4,
    transcript_bytes: 128,
    result_bytes: 128,
    run_bytes: 1,
};
pub const HEADER: Deployment = Deployment {
    projects: 1,
    id: [31; 16],
    restart_wait_ms: None,
    wait_floors: None,
    budgets: jig_domain_core::settings::Budgets::On,
    tasks: 0,
    people: 0,
    sign_ins: 0,
    messages: 0,
    runs: 0,
    calls: 0,
    connector_rows: 0,
    applications: 0,
    commits: 0,
};

/// The installation's identifier these worlds draw: an empty store keeps it,
/// and a reopened one answers the one it kept (jig's configuration.md, 7).
const INSTALLATION: [u8; 16] = [0; 16];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Hold { commits: u32 },
    Fail { commit: u64 },
    SlowPages { by: u32 },
}
struct Delayed {
    event: Event,
    delay: u32,
}
/// Admitted sizing and codec bounds for a store fixture, without store state.
#[derive(Clone)]
pub(crate) struct Layout {
    limits: engine::Limits,
    checked: protocol::Checked,
    application: protocol::sizes::Application,
    route_bounds: temper_protocol_store::Bounds,
}

impl Layout {
    pub(crate) fn admit(limits: &engine::Limits) -> Self {
        let (checked, application) = component_limits(limits);
        let route_bounds =
            temper_protocol_store::bounds(&limits.forge, limits.tasks.spec_bytes).expect("family bounds");
        Self { limits: *limits, checked, application, route_bounds }
    }

    pub(crate) fn matches(&self, limits: &engine::Limits) -> bool {
        self.limits == *limits
    }
}

#[expect(clippy::large_enum_variant, reason = "keep the default memory snapshot inline without a new allocation")]
enum BackingImage {
    Memory(Stores),
    Directory(Box<Directory>, protocol::OwnerSets),
}

/// A kept commit has an independent durable image, but no open component or typed mirror.
pub(crate) struct Image {
    backing: BackingImage,
    shape: Layout,
    models: Box<[engine::Model]>,
    catalogue: Option<Box<[jig_domain_core::settings::ModelName]>>,
    page_delay: u32,
}

impl Image {
    pub(crate) fn open(self) -> Store {
        let mut store = Store::empty(self.shape, self.models);
        store.mirror = Mirror::Off;
        store.catalogue = self.catalogue;
        store.open_image(self.backing);
        store.page_delay = self.page_delay;
        store
    }
}

/// A quiet store's durable image and what the world keeps beside it (`Store::snapshot`).
pub struct Snapshot {
    stores: Stores,
    shape: Layout,
    models: Box<[engine::Model]>,
    catalogue: Option<Box<[jig_domain_core::settings::ModelName]>>,
    rows: BTreeMap<Key, Record>,
    evidence: evidence::Evidence,
    verify_connector_evidence: bool,
    record_wall: Wall,
    page_delay: u32,
}

// Only the live world's typed readback needs its writes after translation.
// The memory component settles one synchronous commit at a time.
enum Mirror {
    Off,
    Idle,
    Pending { number: u64, writes: Box<[Write]> },
}

type JobSpecWriter = Box<dyn FnMut(&[u8]) -> Box<[u8]>>;

/// Numbered root transactions and, in a live world, their durable typed mirror.
/// Today's catalogue survives reopening (jig/docs/design/domain/engine/settings-catalogue.md, 1).
#[expect(clippy::struct_excessive_bools, reason = "store faults, generation, and verifier mode are independent")]
pub struct Store {
    pub applied: u64,
    pub pending_generation: bool,
    pub rows: BTreeMap<Key, Record>,
    // A world can hand this store to a cold root with a corrected clock.
    // This is referee state, not a stored fact or a timer input.
    pub(crate) record_wall: Wall,
    pub pending: VecDeque<(u64, Box<[Write]>)>,
    pub held: VecDeque<u64>,
    delays: BTreeMap<u64, u32>,
    component: Option<protocol::Store>,
    files: Files,
    directory: Option<Box<Directory>>,
    sets: protocol::OwnerSets,
    routes: route::Routes,
    shape: Layout,
    models: Box<[engine::Model]>,
    catalogue: Option<Box<[jig_domain_core::settings::ModelName]>>,
    // The builder can choose a directory after the eager fixture bootstrap.
    bootstrap: Option<Vec<(u64, Box<[Write]>)>>,
    laid_catalogues: Option<BTreeMap<u64, Box<[jig_domain_core::settings::ModelName]>>>,
    mirror: Mirror,
    job_spec_writer: Option<JobSpecWriter>,
    // The forge world submits these during a root pass and drives them on a later tick.
    engine_loads: VecDeque<engine_store::Out>,
    conformance_answers: Vec<engine_store::In>,
    evidence: RefCell<evidence::Evidence>,
    verify_connector_evidence: bool,
    // A drive drains these in order; the next drive reuses their buffers.
    requests: VecDeque<Request>,
    above: Queue<Event>,
    below: Below,
    outputs: Queue<Up>,
    replies: Vec<engine::StoreInput>,
    missing: Vec<(jig_domain_core::Key, jig_domain_core::Key)>,
    delayed: VecDeque<Delayed>,
    hold_next: u32,
    holding: bool,
    fail_at: Option<u64>,
    page_delay: u32,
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
// Replay covers the four fields Debug exposes, preserving the world's store
// comparison boundary (skein/docs/design/runtime/lib-containers.md, 1.1). The real component and
// file machinery remain exercised by each world's commits and reads.
impl core::hash::Hash for Store {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        core::hash::Hash::hash(&self.applied, state);
        core::hash::Hash::hash(&self.rows, state);
        core::hash::Hash::hash(&self.pending, state);
        core::hash::Hash::hash(&self.held, state);
    }
}
impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}
impl jig_conformance::Durable for Store {
    type Write = engine::Write;
    fn submit(&mut self, number: u64, writes: Box<[Self::Write]>, delay: u32) {
        Self::submit(self, number, writes, delay);
    }
    fn tick(&mut self, hold: bool) -> Result<Option<u64>, u64> {
        Self::tick(self, hold)
    }
    fn release_held(&mut self) -> Option<u64> {
        Self::release_held(self)
    }
    fn crash(&mut self, seed: u64) -> Result<(), String> {
        Self::crash(self, seed);
        Ok(())
    }
    fn fork(&self) -> Result<Self, String> {
        Ok(Self::fork(self))
    }
    fn applied(&self) -> u64 {
        self.applied
    }
    fn idle(&self) -> bool {
        Self::idle(self)
    }
    fn holding(&self) -> bool {
        !self.held.is_empty()
    }
    fn pending(&self) -> bool {
        self.pending_generation
    }
    fn ask(&mut self, out: engine_store::Out) {
        match out {
            engine_store::Out::Switch => {
                assert!(matches!(self.switch(), engine::StoreInput::Switched));
                self.conformance_answers.push(engine_store::In::Switched);
            }
            engine_store::Out::Load { load, range: engine_store::Range::Window { task, from } } => {
                let answers = self.window(load, task, from);
                self.conformance_answers.extend(answers);
            }
            engine_store::Out::Load { load, range } => {
                let result = self.load_result(load, range);
                self.conformance_answers.push(engine_store::In::Loaded { load, result });
            }
        }
    }
    fn answers(&mut self) -> Vec<engine_store::In> {
        std::mem::take(&mut self.conformance_answers)
    }
    fn view(&self, rows: bool) -> jig_conformance::core::Store<'_> {
        use jig_conformance::core::{self, Write as Fact};
        let pending = self
            .pending
            .iter()
            .map(|(number, writes)| {
                core::commit(*number, writes, |write| match write {
                    Write::Save(Record::Core(record)) => Fact::Save(record),
                    Write::Erase(Key::Core(key)) => Fact::Erase(key.clone()),
                    Write::DropHistory { task } => Fact::DropHistory { task: *task },
                    Write::DropTranscript { task } => Fact::DropTranscript { task: *task },
                    Write::CopySettingsRevision(_) => Fact::Refresh,
                    Write::Save(Record::Forge { .. })
                    | Write::Erase(Key::Forge(_) | Key::Opening(_) | Key::Wires)
                    | Write::Opening(_)
                    | Write::Output { .. }
                    | Write::Wires => Fact::Other,
                })
            })
            .collect();
        let (rows, effects) = if rows {
            let rows = core::Rows::ordered(self.rows.iter().filter_map(|(key, value)| match (key, value) {
                // Key::Core preserves its inner key's order.
                (Key::Core(key), Record::Core(row)) => Some((key, row)),
                _ => None,
            }));
            (rows, self.evidence.borrow_mut().at(self))
        } else {
            (core::Rows::default(), core::Effects::default())
        };
        core::Store { applied: self.applied, rows, pending, effects }
    }
}
/// Visit only the mirror's named task rows, in their stored order.
fn live_task_rows(rows: &BTreeMap<Key, Record>) -> impl Iterator<Item = &tasks::TaskRecord> {
    let key = |task| Key::Core(jig::Key::Tasks(tasks::Key::Live(task)));
    rows.range(key(0)..=key(u64::MAX)).filter_map(|(_, row)| match row {
        Record::Core(jig::Record::Tasks(tasks::Stored::Live(row))) => Some(row.as_ref()),
        _ => None,
    })
}

pub(crate) fn task_rows(rows: &BTreeMap<Key, Record>) -> impl Iterator<Item = &tasks::TaskRecord> {
    let ended = |task| Key::Core(jig::Key::Tasks(tasks::Key::Ended(task)));
    live_task_rows(rows).chain(rows.range(ended(0)..=ended(u64::MAX)).filter_map(|(_, row)| match row {
        Record::Core(jig::Record::Tasks(tasks::Stored::Ended(row))) => Some(row.as_ref()),
        _ => None,
    }))
}

impl Store {
    pub(crate) fn has_due_change(&self) -> bool {
        live_task_rows(&self.rows).any(|row| {
            matches!(row.executor(), tasks::Executor::Procedure { code: 2, .. })
                && row.phase == tasks::Phase::Active(tasks::Active::Due)
        })
    }

    /// Read a durable change as the whole record the domain keeps in memory.
    #[must_use]
    pub fn change(&self, task: u64) -> Option<temper_engine_domain_forge::ChangeRow> {
        use temper_engine_domain_forge::{ChangeRow, Key, Stored};
        let engine::Record::Forge { row: cold } = self.rows.get(&engine::Key::Forge(Key::ChangeCold(task)))? else {
            return None;
        };
        let Stored::ChangeCold(cold) = cold.as_ref() else { return None };
        let hot = self.change_hot(task)?;
        Some(ChangeRow::join(*cold.clone(), hot.clone()))
    }

    /// Borrow the hot part for predicates that do not read the cold report,
    /// title, body or branch (temper/docs/design/protocol/store.md, 2).
    #[must_use]
    pub fn change_hot(&self, task: u64) -> Option<&temper_engine_domain_forge::ChangeHot> {
        use temper_engine_domain_forge::{Key, Stored};
        let engine::Record::Forge { row } = self.rows.get(&engine::Key::Forge(Key::ChangeHot(task)))? else {
            return None;
        };
        let Stored::ChangeHot(hot) = row.as_ref() else { return None };
        Some(hot)
    }

    #[must_use]
    pub fn new() -> Store {
        // This fixed fixture needs to derive its codec bounds only once per process.
        static LAYOUT: std::sync::OnceLock<Layout> = std::sync::OnceLock::new();
        Self::with_layout(LAYOUT.get_or_init(|| Layout::admit(&widest())), true)
    }
    #[must_use]
    pub fn with_transcript_bytes(bytes: u32) -> Store {
        let mut limits = widest();
        limits.journal.transcript_bytes = bytes;
        limits.loads.reply_bytes = bytes;
        limits.loads.transcript_bytes = bytes;
        Self::with_limits(&limits)
    }
    #[must_use]
    pub fn with_limits(limits: &engine::Limits) -> Store {
        Self::with_read_keeping(limits, true)
    }
    /// Open an empty fixture directory with its owner families registered before bootstrap.
    #[must_use]
    pub fn with_limits_and_owner_sets(limits: &engine::Limits, sets: protocol::OwnerSets) -> Store {
        let mut store = Self::empty(Layout::admit(limits), crate::walking::models());
        store.open_new_directory(sets);
        store
    }

    /// Choose whether both memory stores keep their checked payload reads for this world.
    /// A crash reopens the same stores; a fork copies the setting, not the kept reads.
    #[must_use]
    pub fn with_read_keeping(limits: &engine::Limits, keep: bool) -> Store {
        Self::with_layout(&Layout::admit(limits), keep)
    }

    pub(crate) fn with_layout(layout: &Layout, keep: bool) -> Store {
        let mut stores = Stores {
            store: skein_kv::Store::memory(&layout.checked.limits().store),
            secrets: skein_kv::Store::memory(&layout.checked.limits().secrets),
        };
        stores.store.keep_reads(keep);
        stores.secrets.keep_reads(keep);
        // The worlds' configured models, in their order (jig's store over a configuration's).
        let mut store = Self::empty(layout.clone(), crate::walking::models());
        store.reopen(stores);
        store
    }

    /// Keep the fixture's exact startup transactions until the forge world starts.
    pub(crate) fn stage_bootstrap(mut self) -> Self {
        self.bootstrap = Some(Vec::new());
        self
    }

    pub(crate) fn finish_bootstrap(&mut self) {
        self.bootstrap = None;
    }

    pub(crate) fn with_owner_sets(&mut self, sets: protocol::OwnerSets) -> Store {
        let bootstrap = self.bootstrap.take().expect("owner sets are chosen once, before startup");
        let mut store = Self::empty(self.shape.clone(), self.models.clone());
        store.catalogue.clone_from(&self.catalogue);
        store.record_wall = self.record_wall;
        store.open_new_directory(sets);
        // The directory's first open registers the chosen build before any fixture row is written.
        for (number, writes) in bootstrap {
            store.submit(number, writes, 0);
            assert_eq!(store.tick(false), Ok(Some(number)), "bootstrap commits reach the directory");
        }
        store
    }

    /// Rebuild a fixture's empty store with new limits without changing its backing or build.
    pub(crate) fn fresh(&self, limits: &engine::Limits) -> Store {
        if self.directory.is_some() {
            let mut store = Self::empty(Layout::admit(limits), crate::walking::models());
            store.open_new_directory(self.sets);
            store
        } else {
            Self::with_limits(limits).stage_bootstrap()
        }
    }

    fn open_new_directory(&mut self, sets: protocol::OwnerSets) {
        self.directory = Some(Box::new(Directory::new(self.shape.checked.limits())));
        self.sets = sets;
        self.reopen_directory();
    }

    pub(crate) fn restart_with_owner_sets(&mut self, sets: protocol::OwnerSets) {
        assert!(self.directory.is_some(), "owner sets restart requires a directory from the first open");
        assert!(self.pending.is_empty(), "store answers precede a restart");
        self.sets = sets;
        self.job_spec_writer = None;
        self.crash(0);
    }

    fn empty(shape: Layout, models: Box<[engine::Model]>) -> Store {
        Store {
            applied: 0,
            pending_generation: false,
            rows: BTreeMap::new(),
            record_wall: Wall::EPOCH,
            pending: VecDeque::new(),
            held: VecDeque::new(),
            delays: BTreeMap::new(),
            component: None,
            files: Files::new(),
            directory: None,
            sets: protocol::OwnerSets::NONE,
            routes: routes(&shape),
            shape,
            models,
            catalogue: None,
            bootstrap: None,
            laid_catalogues: None,
            mirror: Mirror::Idle,
            job_spec_writer: None,
            engine_loads: VecDeque::new(),
            conformance_answers: Vec::new(),
            evidence: RefCell::default(),
            verify_connector_evidence: false,
            requests: VecDeque::new(),
            above: Queue::uncapped(),
            below: Below {
                store: Queue::uncapped(),
                secrets: Queue::uncapped(),
                transcripts: Queue::uncapped(),
                checkpoints: Queue::uncapped(),
            },
            outputs: Queue::with_capacity(8),
            replies: Vec::new(),
            missing: Vec::new(),
            delayed: VecDeque::new(),
            hold_next: 0,
            holding: false,
            fail_at: None,
            page_delay: 0,
            failed: false,
        }
    }

    /// Cross-check indexed connector evidence with whole rows in verifier tests.
    pub fn verify_connector_evidence(&mut self) {
        self.verify_connector_evidence = true;
    }

    /// Transfer the store, leaving an empty shell that is never driven.
    pub(crate) fn take_for_drop(&mut self) -> Store {
        let empty = Self::empty(self.shape.clone(), Box::new([]));
        std::mem::replace(self, empty)
    }

    pub fn fault(&mut self, fault: Fault) {
        match fault {
            Fault::Hold { commits } => self.hold_next = commits,
            Fault::Fail { commit } => self.fail_at = Some(commit),
            Fault::SlowPages { by } => self.page_delay = by,
        }
    }
    /// Write job specs as the store's earlier build, without changing the engine's typed mirror.
    /// A restart with new owner sets ends the earlier build's writes.
    pub fn write_job_specs_as(&mut self, writer: impl FnMut(&[u8]) -> Box<[u8]> + 'static) {
        assert!(self.directory.is_some(), "historical writes require a directory-backed store");
        self.job_spec_writer = Some(Box::new(writer));
    }

    pub fn submit(&mut self, number: u64, writes: Box<[Write]>, delay: u32) {
        assert!(!self.failed, "a failed world restarts before writing");
        let previous = self.pending.back().map_or(self.applied, |pending| pending.0);
        assert_eq!(number, previous.checked_add(1).expect("bounded commit"));
        self.pending.push_back((number, writes));
        if delay != 0 {
            self.delays.insert(number, delay);
        }
    }
    pub fn apply(&mut self) -> u64 {
        let number = self.pending.front().expect("queued transaction").0;
        assert_eq!(self.tick(false), Ok(Some(number)), "one ordered transaction applied");
        assert_eq!(self.header().commits, number, "header and records applied atomically");
        number
    }
    /// # Errors
    /// The failed commit's number.
    pub fn tick(&mut self, hold: bool) -> Result<Option<u64>, u64> {
        self.tick_pages();
        if self.failed {
            return Ok(None);
        }
        let Some((number, _)) = self.pending.front() else {
            return Ok(None);
        };
        if let Some(delay) = self.delays.get_mut(number) {
            *delay -= 1;
            if *delay == 0 {
                self.delays.remove(number);
            }
            return Ok(None);
        }
        let (number, mut writes) = self.pending.pop_front().expect("checked front");
        if self.fail_at == Some(number) {
            self.failed = true;
            self.pending.clear();
            return Err(number);
        }
        self.holding = hold || self.hold_next != 0 || !self.held.is_empty();
        self.hold_next = self.hold_next.saturating_sub(1);
        if !matches!(self.mirror, Mirror::Off) {
            assert!(matches!(self.mirror, Mirror::Idle), "only one synchronous commit in flight");
            self.mirror = Mirror::Pending { number, writes: writes.clone() };
        }
        if let Some(writer) = &mut self.job_spec_writer {
            for write in &mut writes {
                let Write::Save(Record::Core(jig::Record::Tasks(task))) = write else { continue };
                let spec = match task {
                    tasks::Stored::Live(row) | tasks::Stored::Ended(row) => &mut row.spec,
                    tasks::Stored::LiveCold { spec, .. } => spec.as_mut(),
                    _ => continue,
                };
                if let Some(job) = &mut spec.job {
                    job.bytes = writer(&job.bytes);
                }
            }
        }
        self.request(engine::StoreRequest::Commit { number, writes });
        if self.failed {
            return Err(number);
        }
        assert_eq!(self.applied, number, "synchronous fixture settles the commit");
        if self.holding { Ok(None) } else { Ok(Some(number)) }
    }
    pub fn release_held(&mut self) -> Option<u64> {
        if self.failed { None } else { self.held.pop_front() }
    }
    pub fn crash(&mut self, seed: u64) {
        let component = self.component.take().expect("component exists");
        self.routes = routes(&self.shape);
        self.pending.clear();
        self.delays.clear();
        self.held.clear();
        if matches!(self.mirror, Mirror::Pending { .. }) {
            self.mirror = Mirror::Idle;
        }
        self.replies.clear();
        self.missing.clear();
        self.delayed.clear();
        self.discard_engine_loads();
        self.conformance_answers.clear();
        self.holding = false;
        self.failed = false;
        self.hold_next = 0;
        self.fail_at = None;
        if let Some(directory) = &mut self.directory {
            drop(component);
            directory.crash(self.shape.checked.limits(), seed);
            self.reopen_directory();
        } else {
            let stores = component.into_stores();
            self.files.crash(seed);
            self.reopen(stores);
        }
    }
    /// Open an independent copy of the world's durable store.
    #[must_use]
    pub fn fork(&self) -> Store {
        let backing = self.fork_backing();
        let mut fresh = Self::empty(self.shape.clone(), self.models.clone());
        fresh.catalogue.clone_from(&self.catalogue);
        fresh.rows.clone_from(&self.rows);
        fresh.evidence.clone_from(&self.evidence);
        fresh.verify_connector_evidence = self.verify_connector_evidence;
        fresh.record_wall = self.record_wall;
        fresh.open_image(backing);
        fresh.page_delay = self.page_delay;
        fresh
    }
    /// The durable store as it is, kept to open any number of independent copies of it, on any thread.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        assert!(self.directory.is_none(), "a snapshot is of memory stores");
        let stores = self.component.as_ref().expect("live component").fork_memory().expect("world memory stores");
        Snapshot {
            stores,
            shape: self.shape.clone(),
            models: self.models.clone(),
            catalogue: self.catalogue.clone(),
            rows: self.rows.clone(),
            evidence: self.evidence.borrow().clone(),
            verify_connector_evidence: self.verify_connector_evidence,
            record_wall: self.record_wall,
            page_delay: self.page_delay,
        }
    }

    /// An independent copy of the snapshot's store, as `fork` makes one.
    #[must_use]
    pub fn from_snapshot(snapshot: &Snapshot) -> Store {
        let limits = snapshot.shape.checked.limits();
        let backing = BackingImage::Memory(Stores {
            store: snapshot.stores.store.fork_memory(&limits.store).expect("a memory store"),
            secrets: snapshot.stores.secrets.fork_memory(&limits.secrets).expect("a memory store"),
        });
        let mut fresh = Self::empty(snapshot.shape.clone(), snapshot.models.clone());
        fresh.catalogue.clone_from(&snapshot.catalogue);
        fresh.rows.clone_from(&snapshot.rows);
        fresh.evidence = RefCell::new(snapshot.evidence.clone());
        fresh.verify_connector_evidence = snapshot.verify_connector_evidence;
        fresh.record_wall = snapshot.record_wall;
        fresh.open_image(backing);
        fresh.page_delay = snapshot.page_delay;
        fresh
    }

    pub(crate) fn image(&self) -> Image {
        Image {
            backing: self.fork_backing(),
            shape: self.shape.clone(),
            models: self.models.clone(),
            catalogue: self.catalogue.clone(),
            page_delay: self.page_delay,
        }
    }

    fn fork_backing(&self) -> BackingImage {
        if let Some(directory) = &self.directory {
            BackingImage::Directory(Box::new(directory.fork(self.shape.checked.limits())), self.sets)
        } else {
            let stores = self.component.as_ref().expect("live component").fork_memory().expect("world memory stores");
            BackingImage::Memory(stores)
        }
    }

    fn open_image(&mut self, backing: BackingImage) {
        match backing {
            BackingImage::Memory(stores) => self.reopen(stores),
            BackingImage::Directory(directory, sets) => {
                self.directory = Some(directory);
                self.sets = sets;
                self.reopen_directory();
            }
        }
    }

    /// Give a fixture a kept deployment that judges spend before the root opens it.
    pub fn seed_budgets_on(&mut self) {
        let mut header = self.header();
        if header.budgets != jig_domain_core::settings::Budgets::On {
            header.budgets = jig_domain_core::settings::Budgets::On;
            self.seed(Box::new([Record::Core(jig::Record::Core(jig::CoreRecord::Deployment(header)))]), Box::new([]));
        }
    }

    /// Fixture changes reach the component in one transaction with its header.
    pub fn seed(&mut self, saves: Box<[Record]>, erases: Box<[Key]>) {
        assert!(self.pending.is_empty(), "seed between root commits");
        let number = self.applied.checked_add(1).expect("bounded fixture commit");
        let header_key = Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment));
        let mut header = if self.rows.contains_key(&header_key) { self.header() } else { HEADER };
        if let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(saved)))) =
            saves.iter().find(|row| row.key() == header_key)
        {
            header = *saved;
        }
        header.commits = number;
        let mut writes = Vec::new();
        for row in saves {
            if row.key() == header_key {
                continue;
            }
            if let Record::Forge { row } = &row
                && let temper_engine_domain_forge::Stored::Change(change) = row.as_ref()
            {
                let (cold, hot) = change.clone().split();
                writes.push(Write::Save(Record::Forge {
                    row: Box::new(temper_engine_domain_forge::Stored::ChangeCold(Box::new(cold))),
                }));
                writes.push(Write::Save(Record::Forge {
                    row: Box::new(temper_engine_domain_forge::Stored::ChangeHot(Box::new(hot))),
                }));
            } else {
                writes.push(Write::Save(row));
            }
        }
        let mut parts = Vec::new();
        for write in &writes {
            if let Write::Save(Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Live(row)))) =
                write
            {
                parts.push(Write::Save(Record::Core(jig_domain_core::Record::Tasks(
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
        writes.extend(erases.into_vec().into_iter().map(Write::Erase));
        writes.push(Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(
            header,
        )))));
        self.submit(number, writes.into_boxed_slice(), 0);
        assert_eq!(self.tick(false), Ok(Some(number)), "seed reaches the real component");
    }
    /// Write a fixture's application row at the fixture build's layout, without a current-layout mirror.
    pub fn seed_application_bytes(&mut self, key: Box<[u8]>, value: Box<[u8]>) {
        assert!(self.idle() && matches!(self.mirror, Mirror::Idle), "seed between root commits");
        let number = self.applied.checked_add(1).expect("bounded fixture commit");
        let header = Deployment { commits: number, ..self.header() };
        let row = jig::Record::Core(jig::CoreRecord::Deployment(header));
        self.mirror = Mirror::Pending { number, writes: Box::new([Write::Save(Record::Core(row.clone()))]) };
        self.requests.push_back(Request::Commit {
            number,
            writes: Box::new([protocol::Write::Put { key, value }, protocol::Write::Save(row)]),
        });
        self.drive();
        assert_eq!(self.applied, number, "fixture bytes reached the component");
    }

    /// Read the component's application bytes, not the typed mirror.
    #[must_use]
    pub fn application_bytes(&mut self, key: Box<[u8]>) -> Option<Box<[u8]>> {
        assert!(self.idle() && self.above.is_empty(), "read between root requests");
        let owner = Token::new(0);
        self.down(&self.env(), Request::Get { owner, key: protocol::Get::Application(key) });
        let Some(Event::Got { row, .. }) = self.above.pop() else { panic!("application get terminal") };
        row.map(|row| {
            let protocol::Row::Application { value, .. } = row else { panic!("application get row") };
            value
        })
    }

    #[must_use]
    pub fn header(&self) -> Deployment {
        let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header)))) =
            self.rows.get(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)))
        else {
            panic!("durable deployment");
        };
        *header
    }
    #[must_use]
    pub fn idle(&self) -> bool {
        self.pending.is_empty() && self.engine_loads.is_empty() && self.delayed.is_empty() && self.routes.idle()
    }

    pub(crate) fn queue_engine_load(&mut self, load: engine_store::Out) {
        self.engine_loads.push_back(load);
    }

    pub(crate) fn queued_engine_loads(&self) -> usize {
        self.engine_loads.len()
    }

    pub(crate) fn discard_engine_loads(&mut self) {
        self.engine_loads.clear();
    }

    /// Only requests submitted before this tick can complete in it.
    pub(crate) fn advance_engine_loads(&mut self, count: usize) -> Vec<engine::StoreInput> {
        let mut answers = Vec::new();
        for _ in 0..count {
            let engine_store::Out::Load { load, range } = self.engine_loads.pop_front().expect("counted loads") else {
                unreachable!("start requests use the bounded page and switch adapter");
            };
            if let engine_store::Range::Window { task, from } = range {
                answers.extend(self.window(load, task, from).into_iter().map(engine::StoreInput::Engine));
            } else {
                let result = self.load_result(load, range);
                answers.push(engine::StoreInput::Engine(engine_store::In::Loaded { load, result }));
            }
        }
        answers
    }
    /// Read one root page through the component and the service's decoding.
    #[must_use]
    pub fn page(&mut self, range: &Range, after: Option<&Key>, most: u32) -> (Box<[Record]>, Option<Key>) {
        match self.page_terminal(range, after, most) {
            engine::StoreInput::Loaded { rows, next, .. } => (rows, next),
            reply => panic!("load {range:?} after {after:?} did not return its page: {reply:?}"),
        }
    }

    /// Read every answer of one window through the real component and service routing.
    #[must_use]
    pub fn window(&mut self, load: Token, task: u64, from: (u64, u32)) -> Vec<engine_store::In> {
        let before = self.replies.len();
        self.request(engine::StoreRequest::Engine(engine_store::Out::Load {
            load,
            range: engine_store::Range::Window { task, from },
        }));
        self.replies
            .split_off(before)
            .into_iter()
            .map(|reply| {
                let engine::StoreInput::Engine(answer @ engine_store::In::Loaded { load: answered, .. }) = reply else {
                    panic!("window answer: {reply:?}");
                };
                assert_eq!(answered, load);
                answer
            })
            .collect()
    }

    /// A page's typed terminal, including the service's load and journal failures.
    #[must_use]
    pub fn page_terminal(&mut self, range: &Range, after: Option<&Key>, most: u32) -> engine::StoreInput {
        self.request(engine::StoreRequest::Load {
            owner: Token::new(1),
            range: range.clone(),
            after: after.cloned(),
            most,
            bytes: self.shape.limits.loads.reply_bytes,
        });
        loop {
            if !self.replies.is_empty() {
                let reply = self.replies.remove(0);
                match reply {
                    reply @ (engine::StoreInput::Loaded { .. }
                    | engine::StoreInput::Unloaded { .. }
                    | engine::StoreInput::Uncommitted { .. }) => return reply,
                    engine::StoreInput::MissingLink { record, target, .. } => {
                        self.missing.push((record, target));
                        continue;
                    }
                    // These read helpers do not consume the census (jig jig/docs/design/protocol/store/growth.md, 1.3).
                    engine::StoreInput::Census(..) | engine::StoreInput::Committed { .. } => continue,
                    reply @ (engine::StoreInput::Checkpointed { .. }
                    | engine::StoreInput::CheckpointRefused { .. }
                    | engine::StoreInput::Switched
                    | engine::StoreInput::Engine(_)
                    | engine::StoreInput::PartLoaded { .. }) => {
                        panic!("load {range:?} after {after:?} did not return its page: {reply:?}");
                    }
                }
            }
            assert!(!self.failed, "store load failed");
            assert!(!self.delayed.is_empty(), "load has a terminal");
            self.tick_pages();
        }
    }
    /// Missing owners precede the page terminal at the root's load owner.
    pub fn take_missing(&mut self, owner: Token) -> Vec<engine::StoreInput> {
        std::mem::take(&mut self.missing)
            .into_iter()
            .map(|(record, target)| engine::StoreInput::MissingLink { owner, record, target })
            .collect()
    }
    /// The actual component allowance used by party reads in this world.
    #[must_use]
    pub const fn read_joins(&self) -> u32 {
        self.shape.checked.limits().joins
    }
    /// The real transcript driver's page room, derived from the world's limits.
    #[must_use]
    pub const fn transcript_page_bytes(&self) -> u32 {
        self.shape.checked.limits().store.page.bytes
    }
    /// Read a historical page through the real store and the service's routing.
    #[must_use]
    pub fn read(&mut self, range: Box<jig_domain_core::reads::Range>) -> engine_store::Answer {
        self.load(engine_store::Range::Read(range))
    }

    /// Serve a load through the same routing and component as a deployed engine.
    #[must_use]
    pub fn load(&mut self, range: engine_store::Range) -> engine_store::Answer {
        self.load_result(Token::new(1), range)
    }

    pub(crate) fn load_result(&mut self, load: Token, range: engine_store::Range) -> engine_store::Answer {
        self.request(engine::StoreRequest::Engine(engine_store::Out::Load { load, range }));
        loop {
            if let Some(reply) = self.replies.pop() {
                match reply {
                    engine::StoreInput::Engine(engine_store::In::Loaded { load: answered, result }) => {
                        assert_eq!(answered, load);
                        return result;
                    }
                    engine::StoreInput::PartLoaded { .. } => panic!("core read received a part terminal"),
                    engine::StoreInput::Engine(
                        engine_store::In::Opened { .. }
                        | engine_store::In::Switched
                        | engine_store::In::Fill { .. }
                        | engine_store::In::Census(..),
                    ) => {
                        unreachable!("start requests use the bounded page and switch adapter");
                    }
                    // These read helpers do not consume the census (jig jig/docs/design/protocol/store/growth.md, 1.3).
                    engine::StoreInput::Census(..) | engine::StoreInput::Committed { .. } => continue,
                    engine::StoreInput::Checkpointed { .. }
                    | engine::StoreInput::CheckpointRefused { .. }
                    | engine::StoreInput::MissingLink { .. }
                    | engine::StoreInput::Switched
                    | engine::StoreInput::Uncommitted { .. }
                    | engine::StoreInput::Unloaded { .. }
                    | engine::StoreInput::Loaded { .. } => {
                        panic!("historical read returned another terminal: {reply:?}")
                    }
                }
            }
            assert!(!self.failed && !self.delayed.is_empty(), "historical read has a terminal");
            self.tick_pages();
        }
    }
    #[must_use]
    pub fn into_wires(mut self) -> protocol::component_v3::Wires {
        let mut stores = self.component.take().expect("live component").into_stores();
        let mut above = Queue::uncapped();
        let mut below = Queue::uncapped();
        skein_kv::down(
            &mut stores.store,
            &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: self.shape.checked.limits().store },
            skein_kv::Request::Get {
                owner: Token::new(1),
                key: protocol::keys::encode_own(&protocol::keys::Own::Wires, u32::MAX).expect("component key fits"),
            },
            &mut above,
            &mut below,
        );
        let Some(skein_kv::Event::Got { value: Some(bytes), .. }) = above.pop() else { panic!("durable wires row") };
        protocol::component_v3::Wires::decode(&protocol::component_v3::CEILINGS, &mut skein_lib::Reader::new(&bytes))
            .expect("durable wires decode")
    }
    pub fn catalogue(&mut self, names: Box<[jig_domain_core::settings::ModelName]>) {
        if let Some(changes) = &mut self.laid_catalogues {
            changes.insert(self.applied, names.clone());
        }
        self.catalogue = Some(names.clone());
        self.component.as_mut().expect("live component").catalogue(names);
    }
    /// Take the act over this world's memory store (temper/docs/design/protocol/checkpoints.md, 5).
    pub fn checkpoint(&mut self, token: Token) -> engine::StoreInput {
        self.request(engine::StoreRequest::Checkpoint { token });
        self.replies.pop().expect("checkpoint terminal")
    }
    #[must_use]
    pub fn switch(&mut self) -> engine::StoreInput {
        self.request(engine::StoreRequest::Switch);
        let answer = self.replies.pop().expect("switch terminal");
        self.pending_generation = false;
        answer
    }
    fn request(&mut self, request: engine::StoreRequest) {
        if request == engine::StoreRequest::Switch && !self.pending_generation {
            self.replies.push(engine::StoreInput::Switched);
            return;
        }
        let request =
            route::down(&mut self.routes, request).expect("root store request translates and fits routing room");
        self.requests.push_back(request);
        self.drive();
    }
    fn reopen(&mut self, stores: Stores) {
        let component = protocol::Store::over(&self.shape.checked, self.shape.application, &self.models, stores);
        self.adopt(component);
    }

    fn reopen_directory(&mut self) {
        let directory = self.directory.as_ref().expect("directory backing");
        let mut component = protocol::Store::on_directory(
            &self.shape.checked,
            self.shape.application,
            &self.models,
            directory.seeded(),
        );
        component.owner_sets(self.sets);
        self.adopt(component);
    }

    fn adopt(&mut self, mut component: protocol::Store) {
        assert!(component.wires(&temper_engine_service_vocabulary::store::WIRES));
        component.prepared_schemas(prepared_schemas());
        if let Some(names) = &self.catalogue {
            component.catalogue(names.clone());
        }
        self.component = Some(component);
        self.open();
    }

    fn open(&mut self) {
        let root = match &self.directory {
            Some(directory) => directory.root(),
            None => self.files.root(),
        };
        self.requests.push_back(Request::Open {
            purpose: jig_protocol_store::Purpose::Serve,
            owner: Token::new(0),
            root,
            installation: INSTALLATION,
        });
        self.drive();
        assert!(!self.failed, "durable stores reopen");
    }
    fn env(&self) -> Env<Limits> {
        Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *self.shape.checked.limits() }
    }
    fn down(&mut self, env: &Env<Limits>, request: Request) {
        let component = self.component.as_mut().expect("component exists");
        if let Some(directory) = &mut self.directory {
            directory.request(component, env, request, &mut self.above);
        } else {
            protocol::down(component, env, request, &mut self.above, &mut self.below);
        }
    }

    fn drive(&mut self) {
        let env = self.env();
        loop {
            if let Some(event) = self.above.pop() {
                self.event(event);
                continue;
            }
            if let Some(request) = self.requests.pop_front() {
                self.down(&env, request);
                continue;
            }
            let io = if let Some(request) = self.below.transcripts.pop() {
                Io::Transcripts(self.files.answer(request))
            } else if let Some(request) = self.below.store.pop() {
                Io::Store(self.files.answer(request))
            } else if let Some(request) = self.below.secrets.pop() {
                Io::Secrets(self.files.answer(request))
            } else {
                // The in-memory store does not use the checkpoint file queue.
                self.below.checkpoints.clear();
                break;
            };
            protocol::up(
                self.component.as_mut().expect("component exists"),
                &env,
                io,
                &mut self.above,
                &mut self.below,
            );
        }
    }
    #[expect(clippy::too_many_lines, reason = "the fixture forwards every checkpoint terminal without interpreting it")]
    fn event(&mut self, event: Event) {
        match event {
            Event::Opened { last, pending, .. } => {
                self.applied = last;
                self.pending_generation = pending;
            }
            Event::Decoded { .. }
            | Event::Undecodable { .. }
            | Event::Rehearsing { .. }
            | Event::Back { .. }
            | Event::BackRefused { .. }
            | Event::Closed { .. } => {
                unreachable!("an engine store never rehearses or goes back")
            }
            // This world does not consume the census (jig/docs/design/protocol/store/growth.md, 1.3).
            Event::Census { .. } => {}
            Event::Committed { number, .. } => {
                let writes = match std::mem::replace(&mut self.mirror, Mirror::Idle) {
                    Mirror::Pending { number: expected, writes } => {
                        assert_eq!(number, expected);
                        writes
                    }
                    Mirror::Off => {
                        self.mirror = Mirror::Off;
                        Box::new([])
                    }
                    Mirror::Idle => panic!("root commit has no pending mirror"),
                };
                if let Some(bootstrap) = &mut self.bootstrap {
                    bootstrap.push((number, writes.clone()));
                }
                for write in writes {
                    match write {
                        Write::DropTranscript { task } => self.drop_transcript(task),
                        Write::Output { .. } | Write::DropHistory { .. } | Write::Opening(_) | Write::Wires => {}
                        Write::CopySettingsRevision(number) => {
                            let held = Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Settings(
                                jig_domain_core::settings::Key::Held(number),
                            )));
                            let Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Settings(
                                jig_domain_core::settings::Record::Revision { revision, .. },
                            ))) = self.rows.get(&held).expect("held revision precedes its copy")
                            else {
                                panic!("held revision shape")
                            };
                            let row = Record::Core(jig_domain_core::Record::Core(
                                jig_domain_core::CoreRecord::Settings(jig_domain_core::settings::Record::Revision {
                                    history: true,
                                    revision: revision.clone(),
                                }),
                            ));
                            self.rows.insert(row.key(), row);
                        }
                        Write::Save(row) => {
                            self.rows.insert(row.key(), row);
                        }
                        Write::Erase(key) => {
                            self.rows.remove(&key);
                        }
                    }
                }
                self.applied = number;
                if self.holding {
                    self.held.push_back(number);
                }
            }
            event @ (Event::OpenRefused { .. } | Event::SecretsNotReady { .. }) if self.directory.is_some() => {
                panic!("directory store did not open: {event:?}");
            }
            Event::Failed { .. }
            | Event::FrameTooLarge { .. }
            | Event::OpenRefused { .. }
            | Event::SecretsNotReady { .. } => self.failed = true,
            event @ (Event::Checkpointed { .. }
            | Event::CheckpointRefused { .. }
            | Event::Restored { .. }
            | Event::RestoreRefused { .. }
            | Event::CheckpointHeld { .. }
            | Event::CheckpointRemoved { .. }
            | Event::Page { .. }
            | Event::Loaded { .. }
            | Event::Turns { .. }
            | Event::Output { .. }
            | Event::Got { .. })
                if self.page_delay != 0 =>
            {
                self.delayed.push_back(Delayed { event, delay: self.page_delay });
            }
            event @ Event::Corrupt { .. } => {
                self.failed = true;
                self.route(event);
            }
            event @ (Event::Checkpointed { .. }
            | Event::CheckpointRefused { .. }
            | Event::Restored { .. }
            | Event::RestoreRefused { .. }
            | Event::CheckpointHeld { .. }
            | Event::CheckpointRemoved { .. }
            | Event::Page { .. }
            | Event::PageRefused { .. }
            | Event::Switched { .. }
            | Event::Job { .. }
            | Event::Ran { .. }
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
            | Event::Secret { .. }
            | Event::SecretsLoaded { .. }) => self.route(event),
        }
    }
    fn drop_transcript(&mut self, task: u64) {
        let bound = |attempt, turn| {
            Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Turn { task, attempt, turn }))
        };
        self.rows.extract_if(bound(0, 0)..=bound(u64::MAX, u32::MAX), |_, _| true).for_each(drop);
    }

    fn route(&mut self, event: Event) {
        route::up(&mut self.routes, event, &mut self.outputs);
        while let Some(output) = self.outputs.pop() {
            match output {
                Up::Ask(request) => self.requests.push_back(request),
                Up::FrameTooLarge { .. } => self.failed = true,
                Up::Failed { number, .. } => {
                    self.replies.push(engine::StoreInput::Uncommitted { number });
                    self.failed = true;
                }
                Up::Root(event) => {
                    let engine::Event::Store(input) = *event else {
                        panic!("store terminal");
                    };
                    self.replies.push(input);
                }
            }
        }
    }
    fn tick_pages(&mut self) {
        if self.delayed.is_empty() {
            return;
        }
        for _ in 0..self.delayed.len() {
            let mut delayed = self.delayed.pop_front().expect("counted pages");
            delayed.delay = delayed.delay.saturating_sub(1);
            if delayed.delay == 0 {
                self.route(delayed.event);
            } else {
                self.delayed.push_back(delayed);
            }
        }
        self.drive();
    }
}
fn routes(shape: &Layout) -> route::Routes {
    route::Routes::new(
        &shape.limits,
        shape.route_bounds.clone(),
        skein_lib::CryptoRng::new(&skein_lib::Secret::new(Box::new([7; 32])), 1).expect("world cryptographic seed"),
    )
}
/// The largest journal, task and brief bounds used by the engine stories.
#[must_use]
pub fn widest() -> engine::Limits {
    let mut limits = crate::walking::limits();
    limits.tasks.tasks = 12;
    limits.tasks.project_tasks = 12;
    limits.tasks.delegates = 4;
    limits.tasks.tree_tasks = 12;
    limits.tasks.depth = 3;
    limits.tasks.parameters = 8;
    limits.tasks.spec_bytes = 512;
    limits.tasks.executor_kinds = 2;
    limits.tasks.authority_grants = 10;
    limits.tasks.authority_segments = 9;
    limits.tasks.authority_bytes = 512;
    limits.tasks.contract_choices = 2;
    limits.tasks.inbox_messages = 8;
    limits.tasks.inbox_bytes = 1024;
    limits.journal.run_bytes = 8192;
    limits.journal.writes = 8192;
    limits.journal.deliveries = 256;
    limits.journal.held = 1024;
    limits.journal.result_bytes = 4096;
    limits.journal.transcript_bytes = 32_768;
    limits.brief.read_bytes = 512;
    limits.brief.budgets.pull = 384;
    limits.brief.budgets.ci = 384;
    limits.brief.brief_bytes = 768;
    limits.loads.reply_bytes = 32_768;
    limits.loads.transcript_bytes = 32_768;
    limits.authority.grants = 10;
    // Settings patterns use jig's eight-segment store ceiling; task scopes retain their own nine.
    limits.authority.segments = 8;
    limits.authority.segment_bytes = 64;
    limits.authority.executors = 2;
    limits.authority.batch = 2;
    limits.authority.writes = 2;
    limits.people.inbox_tasks = 24;
    limits.people.people = 4;
    limits.people.holdings = 4;
    limits.people.sign_ins = 8;
    limits.people.requests = 8;
    limits.people.pending = 4;
    limits.people.amendment_bytes = 2048;
    limits.people.initial_owners = 2;
    limits.authority.roles = 4;
    limits.authority.requirements = 8;
    limits.authority.batch = 3;
    limits.tasks.batch = 3;
    limits.tasks.dependencies = 2;
    limits.fleet.slots = 5;
    limits.fleet.workstreams = 2;
    limits.fleet.attempts = 8;
    limits.fleet.calls = 4;
    limits.fleet.turns = 64;
    limits.call_records = 4;
    limits.brief.briefs = 5;
    limits.brief.sections = 8;
    limits.brief.brief_bytes = 1024;
    limits.forge.brief_sections = 80;
    limits.people.inbox_recipients = 32;
    limits.watermark = engine::default_watermark(&limits.journal);
    limits
}
fn component_limits(limits: &engine::Limits) -> (protocol::Checked, protocol::sizes::Application) {
    // These worlds keep the stock's store joins, including the box-allowance
    // stories. Derive that immutable profile once, not its client wire sizes
    // for every new store as well.
    static PROFILE: std::sync::OnceLock<Limits> = std::sync::OnceLock::new();
    let profile = PROFILE.get_or_init(|| {
        let mut profile = jig_protocol_config::stock().store;
        profile.store.budget = 4 * 1024 * 1024;
        profile.store.key = u32::MAX;
        profile.store.value = u32::MAX;
        profile.store.ops = u32::MAX;
        profile.store.commit = u32::MAX;
        profile.store.queued_bytes = u64::MAX;
        profile.store.page.bytes = u32::MAX;
        profile.store.page.rows = 8;
        profile
    });
    temper_engine_service_vocabulary::store::limits_with_application(limits, &limits.forge, profile)
        .expect("world sizes fit real store")
}

/// The only mirrored row changed by a write-free restart's required start mark.
#[must_use]
pub fn with_start_mark(mut rows: BTreeMap<Key, Record>) -> BTreeMap<Key, Record> {
    let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header)))) =
        rows.get_mut(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)))
    else {
        panic!("snapshot deployment");
    };
    header.commits += 1;
    rows
}

/// Writer/store oracle for selected families, exclusive walk order and page
/// continuation. Census owners can repeat; its cursor names an index instead
/// (temper/docs/design/domain/root-restart.md, 1.1; jig/docs/design/domain/engine/world.md, 1).
///
/// # Errors
/// Returns the violated family, ordering or continuation obligation.
pub fn page_rules(range: &Range, after: Option<&Key>, rows: &[Record], next: Option<&Key>) -> Result<(), &'static str> {
    let mut previous = after.cloned();
    for row in rows {
        let key = row.key();
        if !range.contains(&key) {
            return Err("page row outside selected family or census question");
        }
        if !matches!(range, Range::Census(_)) {
            if let Some(old) = &previous
                && walk_position(range, &key)? <= walk_position(range, old)?
            {
                return Err("page repeats or reverses its exclusive walk");
            }
            previous = Some(key);
        }
    }
    if let Some(next) = next {
        let position = walk_position(range, next)?;
        if let Some(after) = after
            && position <= walk_position(range, after)?
        {
            return Err("page cursor does not advance");
        }
        if !matches!(range, Range::Census(_)) {
            let last = previous.as_ref().ok_or("continuation without a selected row")?;
            if matches!(range, Range::Forge | Range::Core(engine::CoreRange::Accounts)) && next != last {
                return Err("page cursor differs from its last row");
            }
            if position < walk_position(range, last)? {
                return Err("cursor before delivered prefix");
            }
            if matches!(range, Range::Core(engine::CoreRange::Deployment)) {
                return Err("singleton continuation");
            }
        }
    }
    Ok(())
}

fn walk_position(range: &Range, key: &Key) -> Result<(u32, Key), &'static str> {
    match (range, key) {
        (Range::Census(census), Key::Core(key)) => {
            Ok((census.interval(key).ok_or("non-index census cursor")?, Key::Core(key.clone())))
        }
        (Range::Core(range), Key::Core(key)) if !range.restore_ranges().is_empty() => {
            let (interval, key) =
                jig_domain_core::restore_cursor(range.restore_ranges(), key).ok_or("cursor outside walk")?;
            Ok((interval, Key::Core(key)))
        }
        (_, Key::Wires | Key::Opening(_)) => Err("wires are not a load cursor"),
        _ => Ok((0, key.clone())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jig_domain_core::{CoreRecord, Record as Core};
    use skein_kv::{Direction, Event, Op, Request};

    fn seed_turn(store: &mut Store) {
        let turn = engine::TurnRecord {
            task: 1,
            attempt: 1,
            turn: 1,
            spent: 1,
            read: None,
            at: Wall::EPOCH,
            opens_window: false,
            transcript: Box::from(b"worked".as_slice()),
        };
        store.seed(Box::new([Record::Core(Core::Core(CoreRecord::Turn(turn)))]), Box::new([]));
    }

    // Secrets are not read as payload logs by the component. Exercise one
    // directly on the extracted backing so a zero count tests the switch.
    fn read_secret_backing(secrets: &mut skein_kv::Store, limits: skein_kv::Limits) {
        const LOG: u64 = 1;
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let record = b"fixture";
        secrets.logs(skein_kv::LogRule { prefix: Box::from(b"test-extent/".as_slice()) });
        let frame = secrets.frame(record).expect("fixture frame fits");
        let owner = Token::new(1);
        let mut above = Queue::uncapped();
        let mut below = Queue::uncapped();
        let commit = Request::Commit { owner, ops: Box::new([Op::Append { log: LOG, frame }]) };
        skein_kv::down(secrets, &env, commit, &mut above, &mut below);
        assert!(matches!(above.pop(), Some(Event::Committed { .. })));
        let read = Request::ReadLog { owner, log: LOG, at: 0, direction: Direction::Forward, max: 64, rows: 1 };
        skein_kv::down(secrets, &env, read, &mut above, &mut below);
        let Some(Event::LogRead { records, .. }) = above.pop() else { panic!("secrets backing read") };
        assert_eq!(records.len(), 1);
    }

    fn read_counts(mut world: Store) -> (u64, u64) {
        let turns = Range::Core(engine::CoreRange::Turns { task: 1, attempt: 1 });
        assert_eq!(world.page(&turns, None, 1).0.len(), 1, "the main backing serves its turns log");
        let mut stores = world.component.take().expect("live component").into_stores();
        read_secret_backing(&mut stores.secrets, world.shape.checked.limits().secrets);
        (stores.store.kept_reads(), stores.secrets.kept_reads())
    }

    #[test]
    fn read_keeping_reaches_both_backings_through_crash_and_fork() {
        let mut on = Store::new();
        seed_turn(&mut on);
        let (main, secrets) = read_counts(on);
        assert!(main > 0 && secrets > 0, "both default backings keep checked records");

        let mut off = Store::with_read_keeping(&widest(), false);
        seed_turn(&mut off);
        let mut crashed = Store::with_read_keeping(&widest(), false);
        seed_turn(&mut crashed);
        crashed.crash(0);
        let forked = crashed.fork();
        assert_eq!(read_counts(off), (0, 0), "initial world");
        assert_eq!(read_counts(crashed), (0, 0), "crashed world");
        assert_eq!(read_counts(forked), (0, 0), "fork of the crashed world");
    }
}
