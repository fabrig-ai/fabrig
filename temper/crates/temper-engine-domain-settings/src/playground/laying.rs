//! Lay a playground's base records before the engine opens (temper/docs/design/protocol/setup/playground-laying.md, 3).
mod connector;
mod ended;
mod history;
mod question;
mod tasks;
#[cfg(test)]
mod tests;
mod triager;

use alloc::boxed::Box;
use jig_domain_core_vocabulary::{
    self as jig,
    numbers::{Counters, Deployment, Family, fresh},
};
use skein_forge::api::Commit;
use skein_lib::{Duration, List, Map, Wall};
use temper_engine_domain_forge::{
    self as forge,
    playground_story::{ChatKind, Name, PieceState, Requester, Seed, SeedPiece},
};
use temper_engine_domain_store::Record;

/// A numbered seed, still independent of the fake forge. The composition supplies
/// the kept project's settings before asking for the rows.
#[must_use]
#[derive(Debug)]
pub struct Numbers {
    previous: Deployment,
    deployment: Deployment,
    names: Map<Name, Numbered>,
    site: Option<Site>,
}

#[derive(Debug)]
struct Numbered {
    task: u64,
    attempt: Option<u64>,
    question: Option<u64>,
    card: Option<CardNumbers>,
    note: Option<u64>,
    offer: Option<u32>,
    copy_topic: Option<u64>,
    result_position: Option<u64>,
    closer: Option<Box<CloserNumbers>>,
    decision: Option<u32>,
    branch: Option<Box<[u8]>>,
}

#[derive(Clone, Copy, Debug)]
struct CardNumbers {
    task: u64,
    watch: u64,
}

#[derive(Debug)]
struct CloserNumbers {
    closer: EndedNumbers,
    close: EndedNumbers,
    land: EndedNumbers,
}

#[derive(Debug)]
struct EndedNumbers {
    task: u64,
    result_position: u64,
}

pub use temper_engine_domain_boundary::{PersonPool, Site, Standing};

/// The commits and pull identities returned by the forge.
#[derive(Debug)]
pub struct Forged {
    pub home: Commit,
    /// The home branch after the seed's landings, with its retained method files.
    pub landing: Commit,
    pub method_files: Box<[forge::DotTemperFile]>,
    pub changes: Box<[ForgedChange]>,
}

#[derive(Debug)]
pub struct ForgedChange {
    pub name: Name,
    pub head: Commit,
    pub pull: u64,
    pub base: Commit,
    /// The commit made by the landing, if this change is already merged.
    pub merge: Option<Commit>,
}

impl Numbers {
    pub fn at_site(mut self, site: Site) -> Self {
        self.site = Some(site);
        self
    }

    /// The project and person supplied by the composition, if it has adopted a site.
    #[must_use]
    pub fn conversation_site(&self) -> Option<(u32, u64)> {
        let site = self.site.as_ref()?;
        Some((site.project, site.person))
    }

    /// The header read before allocation and the one that must commit with the rows.
    #[must_use]
    pub const fn deployments(&self) -> (Deployment, Deployment) {
        (self.previous, self.deployment)
    }

    #[must_use]
    pub fn task(&self, name: &[u8]) -> Option<u64> {
        Some(self.names.get(name)?.task)
    }

    #[must_use]
    pub fn branch(&self, name: &[u8]) -> Option<&[u8]> {
        self.names.get(name)?.branch.as_deref()
    }

    #[must_use]
    pub fn question(&self, name: &[u8]) -> Option<u64> {
        self.names.get(name)?.question
    }

    #[must_use]
    pub fn card(&self, asker: &[u8]) -> Option<u64> {
        Some(self.names.get(asker)?.card?.task)
    }

    #[must_use]
    pub fn note(&self, name: &[u8]) -> Option<u64> {
        self.names.get(name)?.note
    }

    #[must_use]
    pub fn offer(&self, chat: &[u8]) -> Option<u32> {
        self.names.get(chat)?.offer
    }

    /// Name an owned workspace branch before the site is adopted, for the forge's part.
    #[must_use]
    pub fn workspace_branch(&self, seed: &Seed, name: &[u8], marker: u8) -> Box<[u8]> {
        branch(tree(seed, self, name).root, marker, self.get(name).task)
    }

    fn site(&self) -> &Site {
        self.site.as_ref().expect("the composition supplied the kept project's settings")
    }

    fn get(&self, name: &[u8]) -> &Numbered {
        self.names.get(name).expect("a seed reference names a numbered task")
    }

    fn triager(&self, seed: &Seed) -> u64 {
        self.get(&seed.triager.as_ref().expect("a seed requester names the standing Triager").name).task
    }

    fn insert(&mut self, name: &Name, entry: Numbered) {
        let previous = self.names.insert(name.clone(), entry).expect("seed numbering has room for every name");
        assert!(previous.is_none(), "seed names are unique");
    }
}

/// Allocate in the seed's order, with exactly the same allocator as a writing decision.
pub fn number(seed: &Seed, deployment: &Deployment) -> Numbers {
    let mut counters = Counters::new(*deployment);
    let mut numbers = Numbers { previous: *deployment, deployment: *deployment, names: Map::uncapped(), site: None };
    for chat in &seed.chats {
        let mut entry = take(&mut counters, true);
        if chat.offer.is_some() {
            entry.offer = Some(forge::CopyRecord::FIRST_OFFER);
        }
        match chat.kind {
            ChatKind::Copy => entry.copy_topic = Some(next(&mut counters, Family::Message)),
            ChatKind::AskTemper => {}
        }
        numbers.insert(&chat.name, entry);
    }
    let mut decision = 0_u32;
    for piece in &seed.pieces {
        let goal = piece.way.as_ref() == b"goal";
        let ran = match &piece.state {
            PieceState::Asking { .. } | PieceState::Ended { .. } => true,
            PieceState::Landed { .. } => goal,
            PieceState::Checking { .. } | PieceState::Waiting | PieceState::Running => false,
        };
        let mut entry = take(&mut counters, ran);
        match &piece.state {
            PieceState::Asking { .. } => {
                entry.question = Some(next(&mut counters, Family::Message));
                decision = decision.checked_add(1).expect("seed decision counter fits");
                entry.decision = Some(decision);
            }
            PieceState::Landed { .. } => {
                if goal {
                    entry.note = Some(next(&mut counters, Family::Message));
                }
                entry.result_position = Some(next(&mut counters, Family::Message));
            }
            PieceState::Ended { .. } => entry.result_position = Some(next(&mut counters, Family::Message)),
            PieceState::Checking { .. } | PieceState::Waiting | PieceState::Running => {}
        }
        numbers.insert(&piece.name, entry);
    }
    if let Some(triager) = &seed.triager {
        let mut entry = take(&mut counters, true);
        entry.note = Some(next(&mut counters, Family::Message));
        numbers.insert(&triager.name, entry);
    }
    for piece in &seed.pieces {
        if let Requester::Triager = piece.requester {
            numbers.triager(seed);
        }
        let branch = piece_branch(seed, &numbers, piece);
        let card = if let PieceState::Asking { .. } = piece.state
            && question::through(seed, &numbers, piece).is_some()
        {
            Some(CardNumbers { task: next(&mut counters, Family::Task), watch: next(&mut counters, Family::Message) })
        } else {
            None
        };
        let entry = numbers.names.get_mut(piece.name.as_ref()).expect("numbered piece");
        entry.branch = branch;
        entry.card = card;
        if let PieceState::Landed { .. } = piece.state
            && piece.way.as_ref() == b"goal"
        {
            entry.closer = Some(Box::new(CloserNumbers {
                closer: take_ended(&mut counters),
                close: take_ended(&mut counters),
                land: take_ended(&mut counters),
            }));
        }
    }
    numbers.deployment = counters.next_commit();
    numbers
}

fn piece_branch(seed: &Seed, numbers: &Numbers, piece: &SeedPiece) -> Option<Box<[u8]>> {
    let marker = match &piece.state {
        PieceState::Waiting => None,
        PieceState::Checking { .. } | PieceState::Landed { .. }
            if piece.way.as_ref() == b"change" || piece.way.as_ref() == b"land" =>
        {
            Some(b'c')
        }
        PieceState::Asking { .. }
        | PieceState::Running
        | PieceState::Checking { .. }
        | PieceState::Landed { .. }
        | PieceState::Ended { .. } => (piece.way.as_ref() == b"goal").then_some(b'g'),
    }?;
    Some(numbers.workspace_branch(seed, &piece.name, marker))
}

fn next(counters: &mut Counters, family: Family) -> u64 {
    fresh(counters, family).expect("the offline deployment counters have room for the seed")
}

fn take(counters: &mut Counters, ran: bool) -> Numbered {
    let task = next(counters, Family::Task);
    let attempt = if ran { Some(next(counters, Family::Run)) } else { None };
    Numbered {
        task,
        attempt,
        question: None,
        card: None,
        note: None,
        offer: None,
        copy_topic: None,
        result_position: None,
        closer: None,
        decision: None,
        branch: None,
    }
}

fn take_ended(counters: &mut Counters) -> EndedNumbers {
    EndedNumbers { task: next(counters, Family::Task), result_position: next(counters, Family::Message) }
}

struct Tree {
    root: u64,
    depth: u32,
}

fn tree(seed: &Seed, numbers: &Numbers, name: &[u8]) -> Tree {
    let mut current = name;
    let mut depth = 0_u32;
    for _ in 0..=seed.pieces.len() {
        let Some(piece) = piece(seed, current) else {
            return Tree { root: numbers.get(current).task, depth };
        };
        match &piece.requester {
            Requester::Chat(_) if piece.way.as_ref() == b"land" => {
                return Tree { root: numbers.get(current).task, depth };
            }
            Requester::Person => return Tree { root: numbers.get(current).task, depth },
            Requester::Triager => current = &seed.triager.as_ref().expect("the seed names its Triager").name,
            Requester::Chat(parent) | Requester::Piece(parent) => current = parent,
        }
        depth = depth.checked_add(1).expect("seed tree depth fits");
    }
    unreachable!("seed requesters form a tree")
}

#[expect(clippy::manual_find, reason = "the seed's order is scanned without a closure")]
fn piece<'a>(seed: &'a Seed, name: &[u8]) -> Option<&'a SeedPiece> {
    for piece in &seed.pieces {
        if piece.name.as_ref() == name {
            return Some(piece);
        }
    }
    None
}

fn branch(root: u64, marker: u8, task: u64) -> Box<[u8]> {
    // Prefix, two u64 decimal names, slash and marker.
    const TREE_BRANCH_BYTES: u32 = 49;
    forge::routing::tree_branch_with_prefix(super::BRANCH_PREFIX, root, marker, task, None, TREE_BRANCH_BYTES)
        .expect("the playground names a bounded tree branch")
}

/// Build the records of one commit, including the moved deployment header.
/// The project and person already exist; the adoption and playground do not.
#[must_use]
pub fn rows(seed: &Seed, numbers: &Numbers, forged: &Forged, now: Wall) -> Box<[Record]> {
    build(seed, numbers, forged, now, true)
}

/// The laid records alone, for a host that saves the header at its submit boundary.
#[must_use]
pub fn seed_rows(seed: &Seed, numbers: &Numbers, forged: &Forged, now: Wall) -> Box<[Record]> {
    build(seed, numbers, forged, now, false)
}

fn build(seed: &Seed, numbers: &Numbers, forged: &Forged, now: Wall, header: bool) -> Box<[Record]> {
    let mut laying = Laying { now, records: List::uncapped(), reserved: 0, landings: Map::uncapped() };
    if header {
        laying.core(jig::CoreRecord::Deployment(numbers.deployment));
    }
    for chat in &seed.chats {
        tasks::chat(&mut laying, seed, numbers, chat, forged);
    }
    for piece in &seed.pieces {
        tasks::piece(&mut laying, seed, numbers, piece, forged);
    }
    let site = numbers.site();
    let repository = connector::adoption(site);
    if let Some(triager) = &seed.triager {
        let entry = numbers.get(&triager.name);
        let file = triager::file(forged, &triager.name);
        let role = temper_protocol_temper_dir::read_role_file(&triager.name, &file.bytes)
            .expect("the laid Triager has a readable role file");
        tasks::triager(&mut laying, seed, numbers, triager, role);
        triager::revision(&mut laying, &repository, forged, &triager.name, entry.task, &file.bytes);
        triager::setting(&mut laying, site, entry.task);
    }
    if laying.reserved != 0 {
        let mut funding = numbers.site().funding;
        funding.numbers.reserved = funding
            .numbers
            .reserved
            .checked_add(laying.reserved)
            .expect("the kept source has room for the seed allotments");
        laying.task(jig::tasks::Stored::Ledger(funding));
    }
    laying.forge(forge::Stored::Repository(repository));
    laying.forge(forge::Stored::Playground(forge::Playground {
        state: forge::PlaygroundState::Laid,
        forge: site.forge,
        project: Some(site.project),
        account: Some(site.account),
    }));
    let (landed, main) = history::write(&mut laying, site);
    if let Some(brief) = &seed.brief {
        // The seed lays no findings, so the open findings have no mark.
        let brief = forge::brief_from_report(&brief.points, laying.before(brief.at), landed, main, None)
            .expect("the seed's brief has points");
        // The visitor's first sitting has not seen these landings. An ordinary
        // first look on an existing project would take its current counts.
        laying.forge(forge::Stored::Looked(forge::Looked {
            party: site.person,
            project: site.project,
            previous: None,
            latest: now,
            seen: 0,
            next_seen: landed,
            seen_main: 0,
            next_seen_main: main,
            read: None,
            read_main: 0,
            brief_deferred: Some(false),
        }));
        laying.forge(forge::Stored::PersonBrief(forge::PersonBrief {
            party: site.person,
            project: site.project,
            brief: Some(brief),
            running: None,
            unpaid: None,
        }));
    }
    laying.forge(forge::Stored::Dismissed {
        party: site.person,
        what: forge::PersonFact::Ways { project: site.project },
    });
    laying.records.into_boxed()
}

struct Laying {
    now: Wall,
    records: List<Record>,
    reserved: u64,
    landings: Map<(Wall, u64), forge::LoggedLanding>,
}

impl Laying {
    fn before(&self, offset: Duration) -> Wall {
        Wall::from_nanos(self.now.as_nanos().saturating_sub(offset.as_nanos()))
    }

    fn core(&mut self, row: jig::CoreRecord) {
        self.save(Record::Core(jig::Record::Core(row)));
    }

    fn task(&mut self, row: jig::tasks::Stored) {
        self.save(Record::Core(jig::Record::Tasks(row)));
    }

    fn forge(&mut self, row: forge::Stored) {
        self.save(Record::Forge { row: Box::new(row) });
    }

    fn save(&mut self, row: Record) {
        self.records.push(row).expect("room for the seed's base records");
    }
}
