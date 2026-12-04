//! The engine's store component (protocol/store/README.md, sections 2 and 3).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
extern crate alloc;

mod back;
pub mod boundary;
mod catalogue;
mod census;
pub mod checkpoints;
pub use checkpoints::CheckpointName;
pub use jig_protocol_store_records::codec;
mod commits;
pub use census::{CENSUS_EVERY, Keyspaces};

/// The oldest store this build serves (protocol/store/records.md, 3).
pub const FLOOR: u32 = 1;
mod checkpoint_open;
/// The build to open older stores with before this build (protocol/store/records.md, 3).
pub const FLOOR_BRIDGE: &str = "3d1c717d379e";
mod directory;
pub mod ended;
mod file_handles;
pub mod format;
mod generations;
/// Generated store translations (skein/docs/design/data/codec/maps.md, 4).
#[rustfmt::skip]
pub mod generated {
    pub mod openings;
}
mod gets;
pub mod host;
pub mod intervals;
pub mod jobs;
mod loads;
pub use loads::notes_answer;
pub mod logs;
mod view;
pub use jobs::{
    Converts, Job, JobAnswer, JobCount, JobLayout, JobPage, JobRefusal, JobRoom, JobRow, JobWrite, KeyRange, Layouts,
};
mod open;
mod output;
mod owner_set;
mod pages;
mod upgrade;
pub use owner_set::{JIG_STORE_SET, STORE_FAMILIES};
mod owners;
mod rehearsal;
pub use owners::{SKEIN_SET, SMITH_SET};
pub use upgrade::sets::{
    Frames, JIG, JobSpecRoot, KeptFamily, KeptMap, Keys, Owner, OwnerSet, OwnerSets, Retired, ValueType,
};
mod reads;
mod registry;
pub use registry::{HeldLayout, judge_held_layout};
pub mod restore;
mod restoring;
pub mod retained;
mod rows;
mod secrets;
pub mod sizes;
pub mod transcripts;
use crate::tasks_v13::Record as _;
use alloc::boxed::Box;
use skein_lib::{Env, Queue, Time, Wall};

/// The binary's level of each owner, `None` where its set records none
/// (jig/docs/design/protocol/store/opening-rehearsal.md, 1, and jig/docs/design/protocol/store/records.md, 3).
#[must_use]
pub fn levels(sets: &OwnerSets) -> codec::component::Levels {
    upgrade::admission::binary(sets)
}

mod startup_limits;
pub use startup_limits::{InstallRefusal, runtime_limits, runtime_limits_reusing};

/// The store component's bounds (protocol/store/README.md, section 8).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    pub checkpoints: checkpoints::Checkpoints,
    pub core: jig_domain_core_vocabulary::Limits,
    pub store: skein_kv::Limits,
    pub secrets: skein_kv::Limits,
    /// The clients component's carried values at once (protocol/store/secrets.md).
    pub held: u32,
    /// The store's commit edge (protocol/store/records.md, 4).
    pub commits: sizes::Commits,
    /// Point gets available to a party page's joins (protocol/store/README.md, 8).
    pub joins: u32,
    pub fetch: u64,
    pub queue: u32,
    pub files: u32,
    pub reads: u32,
    pub orphan_erases: u32,
}

impl Limits {
    /// The generated families' bounds, derived from the component's source (protocol/store/README.md, 8).
    #[must_use]
    pub fn codec_view(&self) -> Option<codec::View> {
        codec::limits(&self.core)
    }
}

/// An admitted store's limits and their generated family bounds (protocol/store/README.md, 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checked {
    limits: Limits,
    codec: codec::View,
}

impl Checked {
    #[must_use]
    pub const fn limits(&self) -> &Limits {
        &self.limits
    }

    #[must_use]
    pub const fn codec(&self) -> &codec::View {
        &self.codec
    }
}

/// Stores made by the caller, kept across a world's crash (protocol/store/testing.md, 1).
#[derive(Debug)]
pub struct Stores {
    pub store: skein_kv::Store,
    pub secrets: skein_kv::Store,
}

/// The component's open and stopped states (protocol/store/commits.md, 1 and protocol/store/opening.md).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Closed,
    Ready { next: u64, format_due: bool },
    Stopped,
}

#[derive(Debug)]
pub struct Store {
    limits: Limits,
    runtime_started: bool,
    startup_setting: Option<Box<[u8]>>,
    application: sizes::Application,
    codec_limits: codec::View,
    /// Opening stock, retained only for classifying a refused runtime read.
    stock_core: Option<Box<jig_domain_core_vocabulary::Limits>>,
    read_failure: Option<restore::Failure>,
    registry: Box<registry::Layouts>,
    layout_work: Box<registry::ReadWork>,
    frame_work: Box<registry::ReadWork>,
    spec_work: Option<Box<registry::ReadWork>>,
    /// Today's catalogue, overlaid at open and replaced before each catalogue commit.
    names: Box<[jig_domain_core_vocabulary::settings::ModelName]>,
    stores: Stores,
    phase: Phase,
    directory: directory::Directory,
    secret_state: secrets::State,
    transcripts: transcripts::State,
    /// The installation's identifier (protocol/store/keys.md 1.4): drawn by the shell and
    /// kept by an empty store's first commit, or restored from the store.
    installation: [u8; 16],
    owner_sets: OwnerSets,
    prepared_schemas: &'static [skein_codec::schema::Schema],
    build_name: &'static str,
    /// Includes the first commit's job row while that commit waits for its sync.
    wires: &'static [Wire],
    /// Accepted opening keys, including commits not yet durable.
    opening_keys: skein_lib::Map<Box<[u8]>, ()>,
    /// This start's first Wires commit, and its durability (protocol/store/records.md 3).
    mark: Mark,
    // Keep the key-only diagnostic off service construction stacks.
    start_open_failure: Option<Box<restore::OpenFailure>>,
    rehearsal: Option<rehearsal::State>,
    back: Option<back::State>,
    restoring: Option<Box<restoring::State>>,
    checkpoint_open: Option<checkpoint_open::State>,
    named_checkpoints: Box<checkpoints::named::Named>,
    /// Keep the census rule off service construction stacks (protocol/store/growth.md, 1.3).
    census: Box<census::State>,
    view: Box<view::State>,
    checkpoint: Box<checkpoints::taking::Taking>,
}

#[derive(Debug)]
enum Mark {
    Waiting,
    Committing(u64),
    Durable,
}
impl Mark {
    fn accept(&mut self, wires: bool, number: u64) {
        if wires {
            match self {
                Mark::Waiting => *self = Mark::Committing(number),
                Mark::Committing(_) | Mark::Durable => {}
            }
        }
    }
    fn committed(&mut self, number: u64) {
        if let Mark::Committing(mark) = self
            && *mark == number
        {
            *self = Mark::Durable;
        }
    }
}

/// A worker wire's name and version (protocol/store/records.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wire {
    pub name: &'static str,
    pub version: u32,
}

/// Proof that the store's four file drivers were seeded: io's `Store` names
/// its temporaries from a driver's randomness and refuses unseeded (protocol/store/opening.md 1).
/// It proves four drivers were seeded, not that they are the four the shell
/// serves the store with.
#[derive(Clone, Copy, Debug)]
pub struct Seeded(());

/// Seeds each store driver from `seed` mixed with its index.
#[must_use]
pub fn seed(drivers: [&mut skein_io::file_layer::FileIo; 4], seed: u64) -> Seeded {
    for (index, driver) in drivers.into_iter().enumerate() {
        let index = u64::try_from(index).expect("four driver indices");
        driver.seed_randomness(
            seed ^ 0x9e37_79b9_7f4a_7c15_u64.wrapping_mul(index.checked_add(1).expect("four drivers")),
        );
    }
    Seeded(())
}

impl Store {
    /// Rows at the binary's layouts while a job page is out (protocol/store/jobs.md, 3).
    /// Keys are whole for jig's jobs and relative to the application's tag for its jobs.
    pub fn job_read(
        &mut self,
        range: skein_kv::Range,
        after: Option<&Cursor>,
        rows: u32,
    ) -> Result<JobRead, OpenRefusal> {
        let directory::Opening::Upgrading(phase) = &self.directory.opening else { return Err(OpenRefusal::Failed) };
        let owner = match &**phase {
            upgrade::phase::Upgrading::Jobs(running) => running.page_owner(),
            upgrade::phase::Upgrading::Closing { .. }
            | upgrade::phase::Upgrading::Dropping(_)
            | upgrade::phase::Upgrading::Copying(_)
            | upgrade::phase::Upgrading::Mapping { .. }
            | upgrade::phase::Upgrading::Recovering { .. }
            | upgrade::phase::Upgrading::Sealing { .. }
            | upgrade::phase::Upgrading::Checking(_) => None,
        };
        let owner = owner.ok_or(OpenRefusal::Failed)?;
        if rows == 0 || rows > self.limits.store.ops {
            return Err(OpenRefusal::Failed);
        }
        let ranges = if owner == Owner::Application {
            pages::application(&[range], self.limits.store.key).ok_or(OpenRefusal::Failed)?
        } else {
            Box::new([range])
        };
        let page = match pages::reader::walk(self, &ranges, after, rows) {
            Ok(page) => page,
            Err(failure) => {
                self.open_failed(restore::OpenFailure::Data(failure));
                return Err(OpenRefusal::Failed);
            }
        };
        let mut found = skein_lib::List::with_capacity(rows);
        for row in page.rows {
            let key = if owner == Owner::Application {
                Box::from(keys::of_application(&row.row.key).ok_or(OpenRefusal::Failed)?)
            } else {
                row.row.key
            };
            found.push(skein_kv::Row { key, value: row.row.value }).expect("bounded job read");
        }
        Ok(JobRead { rows: found.into_boxed(), next: page.next })
    }
    /// A component over open stores; `models` are the configuration's, in its order.
    /// Its codec bounds come from the checked limits without deriving them again.
    #[must_use]
    pub fn over(
        checked: &Checked,
        application: sizes::Application,
        models: &[jig_domain_core_vocabulary::Model],
        mut stores: Stores,
    ) -> Store {
        let limits = checked.limits();
        stores.store.forget_reads();
        stores.secrets.forget_reads();
        let census = Box::new(census::State::new());
        if stores.store.last() == 0 && stores.store.is_empty() {
            stores.store.count(census.rule);
            stores.store.logs(skein_kv::LogRule { prefix: Box::from(logs::EXTENTS) });
        }
        Store {
            census,
            view: Box::new(view::State::new()),
            checkpoint: Box::new(checkpoints::taking::Taking::new()),
            limits: *limits,
            runtime_started: false,
            startup_setting: None,
            application,
            codec_limits: *checked.codec(),
            stock_core: None,
            read_failure: None,
            registry: Box::new(registry::Layouts::new()),
            layout_work: Box::new(registry::ReadWork::fit(skein_codec::layout::Workspace::new(), 0)),
            frame_work: Box::new(registry::ReadWork::fit(skein_codec::layout::Workspace::new(), 0)),
            spec_work: None,
            names: codec::names(models),
            opening_keys: skein_lib::Map::uncapped(),
            stores,
            phase: Phase::Closed,
            directory: directory::Directory::new(),
            secret_state: secrets::State::new(limits.secrets.queued, limits.held),
            transcripts: transcripts::State::new(limits),
            installation: [0; 16],
            owner_sets: OwnerSets::NONE,
            prepared_schemas: &[],
            build_name: "",
            wires: &[],
            mark: Mark::Waiting,
            start_open_failure: None,
            rehearsal: None,
            back: None,
            restoring: None,
            checkpoint_open: None,
            named_checkpoints: Box::new(checkpoints::named::Named::new()),
        }
    }

    /// A directory component with its bounds already checked. Open and admission still run normally.
    #[must_use]
    pub fn on_directory(
        checked: &Checked,
        application: sizes::Application,
        models: &[jig_domain_core_vocabulary::Model],
        _seeded: Seeded,
    ) -> Store {
        let limits = checked.limits();
        let stores =
            Stores { store: skein_kv::Store::new(&limits.store), secrets: skein_kv::Store::new(&limits.secrets) };
        let mut store = Store::over(checked, application, models, stores);
        store.directory.disk = true;
        store
    }

    /// The admitted bounds in force, including any pre-restore installation.
    #[must_use]
    pub fn checked(&self) -> Checked {
        Checked { limits: self.limits, codec: self.codec_limits }
    }

    /// Whether the pending upgrade registered a value type absent from its source (protocol/store/layouts.md, 5).
    /// A new layout of a previously registered type does not count.
    #[must_use]
    pub fn introduced_value_type(&self, family: &'static str, number: u16) -> bool {
        let Some(pending) = directory::pending(self) else { return false };
        pending.introduced.as_slice().contains(&(family, number))
    }

    /// Today's models, before a commit that holds them (domain/engine/settings-catalogue.md, 1).
    pub fn catalogue(&mut self, names: Box<[jig_domain_core_vocabulary::settings::ModelName]>) {
        self.names = names;
    }

    /// The first open failure, with no stored values (protocol/store/secrets.md).
    #[must_use]
    pub fn start_open_failure(&self) -> Option<&restore::OpenFailure> {
        self.start_open_failure.as_deref()
    }

    /// The last serving read's value-free refusal, before its Corrupt terminal.
    #[must_use]
    pub fn read_failure(&self) -> Option<&restore::Failure> {
        self.read_failure.as_ref()
    }

    fn open_failed(&mut self, failure: restore::OpenFailure) {
        self.directory.admitted_schemas = None;
        if self.start_open_failure.is_none() {
            self.start_open_failure = Some(Box::new(failure));
        }
    }

    /// The build writing the floor row (protocol/store/records.md, 3), cut at 64 UTF-8 bytes.
    pub fn build_name(&mut self, name: &'static str) {
        let mut end = name.len().min(64);
        while !name.is_char_boundary(end) {
            end = end.checked_sub(1).expect("zero is a character boundary");
        }
        self.build_name = name.get(..end).expect("character boundary");
    }

    /// Supplies the owners' static families, jobs, levels and frames (protocol/store/opening-owners.md 1).
    pub fn owner_sets(&mut self, sets: OwnerSets) {
        self.directory.reset_admission();
        self.owner_sets = sets;
    }

    /// Optional parsed schemas for every step of an open that reads a text (protocol/store/opening-owners.md, 1).
    /// Only an exact text match is used; other texts are parsed by this open.
    pub fn prepared_schemas(&mut self, schemas: &'static [skein_codec::schema::Schema]) {
        self.directory.reset_admission();
        self.prepared_schemas = schemas;
    }

    /// Supplies the application's census names with its owner sets (protocol/store/growth.md, 1.3).
    pub fn keyspaces(&mut self, names: Keyspaces) {
        for (index, &(tag, name)) in names.families.iter().enumerate() {
            assert!(name.len() <= 48, "census name is at most 48 bytes");
            for byte in name.bytes() {
                assert!(
                    byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.' || byte == b'-',
                    "census name is ASCII lower-case, digits, dot or hyphen"
                );
            }
            let suffix = name.strip_prefix(names.owner).expect("census name belongs to its owner");
            assert!(
                !names.owner.is_empty() && suffix.starts_with('.') && suffix.len() > 1,
                "census name is OWNER.FAMILY"
            );
            for &(other, other_name) in names.families.get(..index).expect("earlier names") {
                assert!(tag != other && name != other_name, "one unique census name per family");
            }
        }
        self.census.names = names;
    }

    /// The start's wires (protocol/store/records.md 3), at most 16 with names of at most
    /// 32 bytes. Refused input is not retained. No wires means an empty row.
    #[must_use]
    pub fn wires(&mut self, wires: &'static [Wire]) -> bool {
        if wires.len() > 16 {
            return false;
        }
        for wire in wires {
            if wire.name.len() > 32 {
                return false;
            }
        }
        self.wires = wires;
        true
    }

    /// The first Wires commit accepted in this start, while awaiting durability.
    #[must_use]
    pub fn pending_mark(&self) -> Option<u64> {
        match self.mark {
            Mark::Committing(number) => Some(number),
            Mark::Waiting | Mark::Durable => None,
        }
    }

    /// Whether this start's first Wires commit is durable (protocol/store/records.md 3).
    #[must_use]
    pub fn mark_durable(&self) -> bool {
        match self.mark {
            Mark::Durable => true,
            Mark::Waiting | Mark::Committing(_) => false,
        }
    }

    /// Independent durable memory maps and payload logs for a domain world's
    /// fork. The caller opens a fresh component over the result.
    /// Directory-backed stores have no in-memory fork.
    #[must_use]
    pub fn fork_memory(&self) -> Option<Stores> {
        Some(Stores {
            store: self.stores.store.fork_memory(&self.limits.store)?,
            secrets: self.stores.secrets.fork_memory(&self.limits.secrets)?,
        })
    }

    #[must_use]
    pub fn work_pending(&self) -> bool {
        directory::ready(self)
    }

    #[must_use]
    pub fn into_stores(self) -> Stores {
        self.stores
    }
}

/// A bounded page of stored inputs read while a job page is outstanding (protocol/store/jobs.md, 3).
#[derive(Debug)]
pub struct JobRead {
    pub rows: Box<[skein_kv::Row]>,
    pub next: Option<Cursor>,
}

/// Keep the limits and codec view when every edge bound is finite and
/// every derived capacity fits (programming-model.md, 6.3).
#[must_use]
pub fn check(limits: &Limits) -> Option<Checked> {
    check_reusing(limits, None)
}

/// Reuse a matching check only if it retained the full stock transcript bound.
#[must_use]
pub fn check_reusing(limits: &Limits, opening: Option<&Checked>) -> Option<Checked> {
    if let Some(checked) = opening
        && checked.limits() == limits
        && checked.codec().core.turn_record_transcript == core_v6::CEILINGS.turn_record_transcript
    {
        return Some(*checked);
    }
    let codec = limits.codec_view()?;
    if valid_with_codec(limits, &codec) { Some(Checked { limits: *limits, codec }) } else { None }
}

fn valid_with_codec(limits: &Limits, codec: &codec::View) -> bool {
    limits.queue > 0
        && limits.queue <= limits.store.queued
        && limits.fetch > 0
        && usize::try_from(limits.fetch).is_ok()
        && limits.files > 0
        && limits.orphan_erases > 0
        && limits.store.is_usable()
        && limits.secrets.is_usable()
        && decoded_records_bound(limits, codec).is_some()
        && frame_bound(codec).is_some()
        && transcripts::reservation_count(limits).is_some()
        && match commits::most_ops(limits.commits.writes, limits.orphan_erases) {
            Some(base) => base.checked_add(limits.store.ops).is_some(),
            None => false,
        }
        && limits.commits.writes.checked_add(1).is_some()
        && limits.core.tasks.tasks.checked_mul(limits.core.tasks.inbox_messages).is_some()
        && match limits.core.load_slots.checked_add(limits.core.tasks.tasks) {
            Some(readers) => limits.reads >= readers,
            None => false,
        }
}

fn frame_bound(codec: &codec::View) -> Option<u64> {
    core_v6::TurnRecord::encoded_bound(&codec.core)?.checked_add(u64::from(transcripts::frame::WRAPPER_BYTES))
}

// Bound for two decoded records, including their wire values and the census's joined task.
fn decoded_records_bound(limits: &Limits, codec: &codec::View) -> Option<u64> {
    core_v6::Row::decoded_bound(&codec.core)?
        .checked_add(tasks_v13::Row::decoded_bound(&codec.tasks)?)?
        .checked_add(people_v17::Row::decoded_bound(&codec.people)?)?
        .checked_add(notes_v1::Row::decoded_bound(&codec.notes)?)?
        .checked_add(accounts_v2::Row::decoded_bound(&accounts_v2::CEILINGS)?)?
        .checked_add(
            settings_v3::Revision::decoded_bound(&codec.settings)?
                .max(settings_v3::ProjectCharters::decoded_bound(&codec.settings)?),
        )?
        .checked_add(jig_domain_core_vocabulary::settings::revision_bound(&limits.core)?)?
        .checked_add(u64::try_from(size_of::<jig_domain_core_vocabulary::tasks::TaskRecord>()).ok()?)?
        .checked_mul(2)
}

/// The memory component's requests (protocol/store/opening.md).
pub fn down(store: &mut Store, env: &Env<Limits>, request: Request, above: &mut Queue<Event>, below: &mut Below) {
    startup_limits::observe(store, &request);
    store.census.now = env.now;
    let lengths = rehearsal::lengths(below);
    let mut events = Queue::uncapped();
    down_inner(store, env, request, &mut events, below);
    let mut terminals = Queue::uncapped();
    restoring::events(store, env, &mut events, &mut terminals, below);
    view::events(store, &mut terminals, above);
    fire_views(store, env, above, below);
    accounted(store, env, lengths, above, below);
}
fn fire_views(store: &mut Store, env: &Env<Limits>, above: &mut Queue<Event>, below: &mut Below) {
    view::fire(store, env, above, below);
    if checkpoints::taking::busy(store) {
        checkpoints::taking::fire(store, env, above, below);
        view::fire(store, env, above, below);
    }
}
fn accounted(store: &mut Store, env: &Env<Limits>, lengths: [u32; 4], above: &mut Queue<Event>, below: &mut Below) {
    rehearsal::issued(store, below, lengths);
    checkpoint_open::issued(store, below, lengths);
    let lengths = rehearsal::lengths(below);
    rehearsal::advance_close(store, above, below);
    let mut events = Queue::uncapped();
    checkpoint_open::advance(store, &mut events, below);
    restoring::events(store, env, &mut events, above, below);
    rehearsal::issued(store, below, lengths);
    checkpoint_open::issued(store, below, lengths);
}
fn down_inner(store: &mut Store, env: &Env<Limits>, request: Request, above: &mut Queue<Event>, below: &mut Below) {
    if let Request::Close { owner } = request {
        store.directory.admitted_schemas = None;
        if checkpoints::named::close(store, owner, below) {
            return;
        }
        if store.checkpoint_open.is_some() {
            checkpoint_open::close(store, owner, above);
        } else {
            rehearsal::close(store, owner, above);
        }
        return;
    }
    if let Request::Checkpoint { owner, draw } = request {
        checkpoints::taking::ask(store, env, owner, draw, above, below);
        return;
    }
    if let Request::HoldCheckpoint { owner, root, name } = request {
        checkpoints::named::ask(store, owner, root, name, false, above, below);
        return;
    }
    if let Request::RemoveCheckpoint { owner, root, name } = request {
        checkpoints::named::ask(store, owner, root, name, true, above, below);
        return;
    }
    if store.phase == Phase::Stopped {
        return;
    }
    match request {
        Request::Checkpoint { .. } | Request::HoldCheckpoint { .. } | Request::RemoveCheckpoint { .. } => {
            unreachable!("checkpoint routed before stopped guard")
        }
        Request::Rehearse { owner, directory, scratch, installation, reach } => {
            rehearsal::begin(store, owner, directory, scratch, installation, reach, above, below);
        }
        Request::Back { owner, root } => back::begin(store, owner, root, above, below),
        Request::Close { .. } => unreachable!("close routed before stopped guard"),
        Request::Switch { owner } => upgrade::switch::ask(store, env, owner, above, below),
        Request::Open { owner, root, installation, purpose } => {
            directory::open(store, owner, root, installation, purpose, above, below);
        }
        Request::Job { owner, answer } => upgrade::phase::job(store, env, owner, answer, above, below),
        Request::Commit { number, writes } => view::commit(store, env, number, writes, above, below),
        Request::Restore { owner, range, after, rows, bytes } => {
            view::ask(store, view::Ask::Restore { owner, range, after, rows, bytes }, above);
        }
        Request::Load { owner, range, after, rows, bytes } => {
            view::ask(store, view::Ask::Load { owner, range, after, rows, bytes }, above);
        }
        Request::Get { owner, key } => view::ask(store, view::Ask::Get { owner, key }, above),
        Request::Read { owner, range } => view::ask(store, view::Ask::Read { owner, range }, above),
        Request::Secrets { owner, request } => secrets::secrets(store, env, owner, request, above, below),
        Request::Transcript { owner, read, rows, bytes } => {
            transcripts::read::transcript(store, owner, read, rows, bytes, above, below);
        }
        Request::Output { owner, read, rows, bytes } => output::read::ask(store, owner, read, rows, bytes, above),
    }
}

/// File terminals routed through their independent drivers.
pub fn up(store: &mut Store, env: &Env<Limits>, io: Io, above: &mut Queue<Event>, below: &mut Below) {
    store.census.now = env.now;
    let lengths = rehearsal::lengths(below);
    let mut events = Queue::uncapped();
    up_routed(store, env, io, &mut events, below);
    let mut terminals = Queue::uncapped();
    restoring::events(store, env, &mut events, &mut terminals, below);
    view::events(store, &mut terminals, above);
    fire_views(store, env, above, below);
    accounted(store, env, lengths, above, below);
}
fn up_routed(store: &mut Store, env: &Env<Limits>, io: Io, above: &mut Queue<Event>, below: &mut Below) {
    if restoring::owns(&io) {
        let arrived = match io {
            Io::Store(a) | Io::Secrets(a) | Io::Transcripts(a) | Io::Checkpoints(a) => a,
        };
        restoring::up(store, env, arrived, above, below);
        return;
    }
    rehearsal::arriving(store, &io);
    checkpoint_open::arriving(store, &io);
    if checkpoint_open::closing(store) {
        return;
    }
    if let Io::Checkpoints(arrived) = &io
        && arrived.event.owner() == checkpoints::named::OWNER
    {
        let Io::Checkpoints(arrived) = io else { unreachable!("checkpoint lane") };
        checkpoints::named::up(store, arrived, above, below);
        return;
    }
    if rehearsal::closing(store) {
        rehearsal::closing_up(store, io, above, below);
    } else if rehearsal::preparing(store) {
        let arrived = match io {
            Io::Store(a) | Io::Secrets(a) | Io::Transcripts(a) | Io::Checkpoints(a) => a,
        };
        rehearsal::up(store, arrived, above, below);
    } else if store.back.is_some() {
        back::up(store, env, io, above, below);
    } else {
        up_inner(store, env, io, above, below);
    }
}
fn up_inner(store: &mut Store, env: &Env<Limits>, io: Io, above: &mut Queue<Event>, below: &mut Below) {
    directory::up(store, env, io, above, below);
    if store.phase != Phase::Stopped {
        transcripts::read::fire(store, above, below);
        if !view::held(store) {
            transcripts::write::fire(store, env, above, below);
        }
        upgrade::switch::resume(store, env, below);
    }
}

/// Bounded background store work and the orphan sweep.
pub fn fire(store: &mut Store, env: &Env<Limits>, above: &mut Queue<Event>, below: &mut Below) {
    store.census.now = env.now;
    let lengths = rehearsal::lengths(below);
    let mut events = Queue::uncapped();
    fire_inner(store, env, &mut events, below);
    let mut terminals = Queue::uncapped();
    restoring::events(store, env, &mut events, &mut terminals, below);
    view::events(store, &mut terminals, above);
    fire_views(store, env, above, below);
    accounted(store, env, lengths, above, below);
}
fn fire_inner(store: &mut Store, env: &Env<Limits>, above: &mut Queue<Event>, below: &mut Below) {
    if store.phase != Phase::Stopped && !rehearsal::preparing(store) && store.back.is_none() {
        directory::fire(store, env, above, below);
        if store.directory.purpose == Purpose::Serve {
            secrets::sweep(store, env, above, below);
        }
        transcripts::read::fire(store, above, below);
        if !view::held(store) {
            transcripts::write::fire(store, env, above, below);
        }
        upgrade::switch::resume(store, env, below);
    }
}

fn memory_env(limits: skein_kv::Limits) -> Env<skein_kv::Limits> {
    // Memory gets and commits use no clock or file operation.
    Env { now: Time::ZERO, wall: Wall::EPOCH, limits }
}

pub use jig_protocol_store_core::core_v6;
pub use jig_protocol_store_families::accounts_v2;
pub use jig_protocol_store_families::notes_v1;
pub use jig_protocol_store_people::people_v17;
pub use jig_protocol_store_tasks::tasks_v13;
pub mod keys;
mod openings;
pub use boundary::{
    Arrived, BackRefusal, Below, CARRIED, CarriedKind, Check, CheckpointRefusal, Checkpointed, CommitCheck,
    CommitFailure, Cursor, Event, Family, Generations, Get, HELD, Io, KeptOpening, KeptWire, KeptWorker, Load, Older,
    OpenRefusal, OpenedTerm, OpenedWire, OutputAnswer, OutputRead, Purpose, Reach, Refusals, Request, Restore,
    RestoreRefusal, Restored, Root, Row, SecretOwner, SecretRow, SecretValue, Secrets, TranscriptRead, Undecoded,
    Unplanned, Unready, WindowPage, WorkerOpening, Write,
};

#[cfg(test)]
mod tests;

pub use jig_protocol_store_families::component_v3;
pub use jig_protocol_store_families::secrets_v1;
pub use jig_protocol_store_settings::settings_v3;

pub use jig_domain_core_vocabulary::OutputProcess;
pub use jig_protocol_store_families::{openings_v3, registry_v1};
