//! Reads bounded by durable places, walking complete frames (jig/docs/design/protocol/store/transcripts.md, 3).
use super::{File, Stage, frame};
use crate::registry::{self, Frame};
use crate::{Arrived, Below, Event, Phase, Store, TranscriptRead, WindowPage, keys, reads};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::engine::store as engine_store;
use jig_domain_core_vocabulary::tasks;
use jig_domain_core_vocabulary::{self as domain, TurnRecord};
use skein_io::file;
use skein_lib::{List, Queue, Reader, Token, Writer, length::len_u64};
mod party;
mod source;
use source::Source;
pub(crate) use source::{OWNER as LOG_OWNER, arrived as log_arrived, waiting as log_waiting};
pub(crate) const OWNER: Token = Token::new(0x5453);
#[derive(Debug)]
pub(crate) struct Party {
    pub activity: Option<u64>,
    pub bytes: u64,
    pub turn: Option<(u64, u32)>,
    pub problem: Option<domain::reads::TurnFailure>,
    pub cut: Option<reads::Failure>,
    pub frame_bytes: Option<u32>,
    pub display: Option<Box<[u8]>>,
}
#[derive(Debug)]
enum Scan {
    Window { attempt: u64, turn: u32, after: Option<u64>, checked: bool },
    Turn { attempt: u64, turn: u32 },
    Page,
}
#[derive(Debug)]
enum Step {
    Waiting,
    Log { max: u32, waiting: bool },
    Opening,
    Evicting { task: u64 },
    Length { offset: u64, bytes: Writer },
    Header { offset: u64, length: u32, bytes: Writer },
    Anchor { offset: u64, length: u32, turn: TurnRecord, bytes: Writer },
    Frame { offset: u64, length: u32, bytes: Writer },
}
struct Decoded {
    offset: u64,
    length: u32,
    size: u32,
    payload: u32,
    charge_frame: bool,
    display: Option<Box<[u8]>>,
    turn: TurnRecord,
}
#[derive(Debug)]
pub(crate) struct Read {
    task: u64,
    source: Source,
    end: u64,
    position: u64,
    backwards: bool,
    scan: Scan,
    step: Step,
    turns: List<TurnRecord>,
    budget: u64,
    cut: Option<u32>,
    window_page: Option<WindowPage>,
    party: Option<Party>,
    activity: Option<Activity>,
}
pub(crate) fn transcript(
    store: &mut Store,
    owner: Token,
    read: TranscriptRead,
    rows: u32,
    bytes: u64,
    above: &mut Queue<Event>,
    below: &mut Below,
) {
    assert!(!store.transcripts.reads.contains_key(&owner), "one transcript read per owner");
    let engine_window = match read {
        TranscriptRead::Window { limits, .. } => limits.is_some(),
        TranscriptRead::Turn { .. } | TranscriptRead::Page { .. } => false,
    };
    if crate::view::count(store) >= store.limits.reads {
        assert!(engine_window, "startup bounds cover transcript reads");
        above.push(Event::WindowFailed { owner });
        return;
    }
    let read = match prepare(store, owner, read, rows, bytes) {
        Ok(Some(read)) => read,
        Ok(None) | Err(()) if !engine_window => {
            above.push(Event::Unread { owner });
            return;
        }
        Ok(None) => {
            above.push(Event::Unread { owner });
            return;
        }
        Err(()) => {
            above.push(Event::WindowFailed { owner });
            return;
        }
    };
    store.transcripts.reads.insert(owner, read).expect("read slot checked at admission");
    fire(store, above, below);
}
pub(crate) use party::start as party;
/// Pending activity lines keep their original page order while one transcript walk joins them.
#[derive(Debug)]
struct Activity {
    rows: Box<[domain::reads::Row]>,
    next: Option<domain::reads::Position>,
    bytes: u64,
    bound: u64,
    backwards: bool,
    index: usize,
    pending: u64,
    display: Option<Display>,
}
#[derive(Debug)]
struct Display {
    bytes: u64,
    copies: List<DisplayCopy>,
}
#[derive(Debug)]
struct DisplayCopy {
    index: usize,
    transcript: Box<[u8]>,
}
impl Activity {
    // Pending index rows already occupy the page workspace, even before the
    // ordinary walk charges them. Count both forms and the copy slots here.
    fn spare(&self) -> u64 {
        self.bytes.saturating_sub(self.pending)
    }
    fn display_room(&self) -> u64 {
        let used = match &self.display {
            Some(display) => display.bytes,
            None => self.display_slots(),
        };
        self.spare().saturating_sub(used)
    }
    fn display_slots(&self) -> u64 {
        List::<DisplayCopy>::price(u32::try_from(self.rows.len()).expect("bounded activity page")).expect("slot price")
    }
    // The ordinary row is already selected. Reclaim optional copies before storing another.
    fn keep_display(&mut self, copy: Option<Box<[u8]>>) {
        let spare = self.spare();
        if let Some(display) = &self.display
            && display.bytes > spare
        {
            self.display = None;
        }
        if let Some(transcript) = copy
            && len_u64(transcript.len()) <= self.display_room()
        {
            let slots = self.display_slots();
            if self.display.is_none() {
                self.display = Some(Display {
                    bytes: slots,
                    copies: List::allocated(u32::try_from(self.rows.len()).expect("bounded activity page")),
                });
            }
            let display = self.display.as_mut().expect("copy slots admitted");
            display.bytes = display.bytes.checked_add(len_u64(transcript.len())).expect("display within spare room");
            display.copies.push(DisplayCopy { index: self.index, transcript }).expect("one copy per row");
        }
    }
    fn with_turn_bytes(&self, bytes: u32) -> Result<u64, ()> {
        let row = self.rows.get(self.index).ok_or(())?;
        let related = u64::try_from(size_of::<domain::Record>()).or(Err(()))?;
        row.owned_bytes().ok_or(())?.checked_add(related).ok_or(())?.checked_add(u64::from(bytes)).ok_or(())
    }
    fn identity(&self) -> Option<(u64, u64, u32)> {
        for row in self.rows.get(self.index..).expect("page index within rows") {
            if let domain::Record::Tasks(tasks::Stored::Activity(line)) = &row.value
                && let tasks::Line::Turn { attempt, turn, .. } = line.line
            {
                return Some((line.task, attempt, turn));
            }
        }
        None
    }
    fn charge_words(&mut self) -> Result<bool, ()> {
        for index in self.index..self.rows.len() {
            let row = self.rows.get(index).expect("bounded page index");
            if let domain::Record::Tasks(tasks::Stored::Activity(line)) = &row.value
                && let tasks::Line::Turn { .. } = line.line
            {
                return Ok(false);
            }
            let bytes = row.owned_bytes().ok_or(())?;
            self.pending = self.pending.checked_sub(bytes).ok_or(())?;
            self.bytes = self.bytes.checked_sub(bytes).ok_or(())?;
            self.index = index.checked_add(1).expect("bounded page index");
        }
        Ok(true)
    }
    fn unread(&mut self) {
        if let Some((task, attempt, turn)) = self.identity() {
            self.rows.get_mut(self.index).expect("pending turn row").unjoined =
                Some(domain::reads::UnjoinedTurn::Unread { task, attempt, turn });
            self.index = self.index.checked_add(1).expect("bounded page index");
        }
    }
    fn finish(mut self, cut: bool) -> engine_store::Answer {
        if let Some(mut display) = self.display.take() {
            for copy in display.copies.iter_mut() {
                let row = self.rows.get_mut(copy.index).expect("accepted row");
                if let Some(domain::Record::Core(domain::CoreRecord::Turn(turn))) = &mut row.related {
                    turn.transcript = core::mem::replace(&mut copy.transcript, Box::new([]));
                }
            }
        }
        let next = if cut && self.index > 0 {
            Some(domain::reads::Position::Owner(
                self.rows
                    .get(self.index.checked_sub(1).expect("accepted row"))
                    .expect("bounded page index")
                    .value
                    .key(),
            ))
        } else {
            self.next
        };
        let mut rows = List::with_capacity(u32::try_from(self.index).expect("bounded activity page"));
        for (index, row) in self.rows.into_iter().enumerate() {
            if index == self.index {
                break;
            }
            rows.push(row).expect("accepted page prefix");
        }
        engine_store::Answer::Rows(engine_store::Rows::Read { rows: rows.into_boxed(), next })
    }
}
pub(crate) fn activity(
    store: &mut Store,
    owner: Token,
    rows: Box<[domain::reads::Row]>,
    next: Option<domain::reads::Position>,
    range: &domain::reads::Range,
    above: &mut Queue<Event>,
    below: &mut Below,
) -> Result<Option<engine_store::Answer>, reads::Failure> {
    let mut pending = 0_u64;
    for row in &rows {
        pending =
            pending.checked_add(row.owned_bytes().ok_or(reads::Failure::Corrupt)?).ok_or(reads::Failure::Corrupt)?;
    }
    let mut page = Activity {
        rows,
        next,
        bytes: range.bytes,
        bound: range.bytes,
        backwards: range.backwards,
        index: 0,
        pending,
        display: None,
    };
    let done = page.charge_words().or(Err(reads::Failure::Corrupt))?;
    if done {
        return Ok(Some(page.finish(false)));
    }
    let (task, attempt, turn) = page.identity().expect("pending turn line");
    if source::place(store, owner, task).or(Err(reads::Failure::Corrupt))?.is_none() {
        // Dropped transcripts leave every turn unread, not a cut at the first
        // frame (protocol/store/retention.md, 7; protocol/store/transcripts.md, 3).
        for _ in 0..page.rows.len() {
            let row = page.rows.get(page.index).expect("pending turn row");
            let bytes = row.owned_bytes().ok_or(reads::Failure::Corrupt)?;
            page.bytes = page.bytes.checked_sub(bytes).ok_or(reads::Failure::Corrupt)?;
            page.pending = page.pending.checked_sub(bytes).ok_or(reads::Failure::Corrupt)?;
            page.unread();
            if page.charge_words().or(Err(reads::Failure::Corrupt))? {
                return Ok(Some(page.finish(false)));
            }
        }
        return Err(reads::Failure::Corrupt);
    }
    assert!(!store.transcripts.reads.contains_key(&owner), "one transcript read per owner");
    if store.transcripts.reads.len() == store.limits.reads {
        return Ok(Some(engine_store::Answer::Failed(engine_store::Failure::Busy)));
    }
    let request = if range.backwards && range.after.is_none() {
        TranscriptRead::Page { task, backwards: true, after: None }
    } else {
        TranscriptRead::Turn { task, attempt, turn }
    };
    let Ok(Some(mut read)) = prepare(store, owner, request, 1, u64::from(store.limits.store.page.bytes)) else {
        page.unread();
        return Ok(Some(page.finish(true)));
    };
    read.activity = Some(page);
    store.transcripts.reads.insert(owner, read).expect("activity read slot checked");
    fire(store, above, below);
    Ok(None)
}
fn prepare(
    store: &mut Store,
    owner: Token,
    request: TranscriptRead,
    rows: u32,
    bytes: u64,
) -> Result<Option<Read>, ()> {
    match store.phase {
        Phase::Ready { .. } => {}
        Phase::Closed | Phase::Stopped => return Err(()),
    }
    let task = match request {
        TranscriptRead::Window { task, .. } | TranscriptRead::Turn { task, .. } | TranscriptRead::Page { task, .. } => {
            task
        }
    };
    let Some((source, place)) = source::place(store, owner, task)? else { return Ok(None) };
    let (position, backwards, scan, window_page) = match request {
        TranscriptRead::Window { attempt, turn, after, limits, .. } => {
            if place.window >= place.length
                || after.unwrap_or(place.window) < place.window
                || after.unwrap_or(place.window) > place.length
            {
                return Ok(None);
            }
            (place.window, false, Scan::Window { attempt, turn, after, checked: false }, limits)
        }
        TranscriptRead::Turn { attempt, turn, .. } => {
            let Some(offset) = source::attempt(store, owner, source, task, attempt) else { return Ok(None) };
            if offset >= place.length {
                return Ok(None);
            }
            (offset, false, Scan::Turn { attempt, turn }, None)
        }
        TranscriptRead::Page { backwards, after, .. } => {
            let offset = after.unwrap_or(if backwards { place.length } else { 0 });
            if offset > place.length {
                return Ok(None);
            }
            (offset, backwards, Scan::Page, None)
        }
    };
    Ok(Some(Read {
        task,
        source,
        end: place.length,
        position,
        backwards,
        scan,
        step: Step::Waiting,
        turns: List::with_capacity(rows.min(store.limits.store.page.rows)),
        budget: bytes.min(u64::from(store.limits.store.page.bytes)),
        cut: None,
        window_page,
        party: None,
        activity: None,
    }))
}
pub(crate) fn fire(store: &mut Store, above: &mut Queue<Event>, below: &mut Below) {
    // A memory-log terminal can schedule its next demand immediately. Drain
    // those steps without recursion; a disk demand stops at its outstanding IO.
    // Each log frame is at least 17 bytes and can need one whole-record retry.
    let mut steps = u64::from(store.transcripts.reads.len());
    for (_, read) in &store.transcripts.reads {
        if let Source::Log(_) = read.source {
            steps = steps.saturating_add(read.end.saturating_div(17).saturating_mul(2).saturating_add(1));
        }
    }
    for _ in 0..steps {
        fire_one(store, above, below);
        if store.transcripts.reading.is_some() || store.transcripts.reads.is_empty() {
            break;
        }
    }
}
fn fire_one(store: &mut Store, above: &mut Queue<Event>, below: &mut Below) {
    if store.transcripts.reading.is_some() {
        return;
    }
    match store.transcripts.stage {
        Stage::Idle => {}
        Stage::Opening
        | Stage::Evicting { .. }
        | Stage::Making
        | Stage::RootSync
        | Stage::DirectoryOpen
        | Stage::Creating
        | Stage::Writing
        | Stage::Syncing
        | Stage::DirectorySync
        | Stage::DirectoryClose
        | Stage::Dropping => return,
    }
    let owner = match crate::view::owner(store) {
        Some(owner) => {
            if !store.transcripts.reads.contains_key(&owner) {
                return;
            }
            owner
        }
        None => match store.transcripts.reads.first() {
            Some((owner, _)) => *owner,
            None => return,
        },
    };
    let mut read = store.transcripts.reads.remove(&owner).expect("waiting reader");
    store.transcripts.reading = Some(owner);
    if let Source::Log(_) = read.source {
        source::start(store, owner, read, above, below);
        return;
    }
    let ready = match store.transcripts.files.get(&read.task) {
        Some(file) if file.readable => next(store, &mut read, below),
        Some(file) => {
            read.step = Step::Evicting { task: read.task };
            below.transcripts.push(file::Request::Close { owner: OWNER, file: file.token });
            Ok(false)
        }
        None => {
            waiting_file(store, &mut read, below);
            Ok(false)
        }
    };
    settle(store, owner, read, ready, above);
}
fn waiting_file(store: &mut Store, read: &mut Read, below: &mut Below) {
    if store.transcripts.files.len() == store.limits.files {
        let mut oldest = None;
        for (task, file) in &store.transcripts.files {
            if let Some((_, touched)) = oldest
                && file.touched >= touched
            {
                continue;
            }
            oldest = Some((*task, file.touched));
        }
        let (task, _) = oldest.expect("a full nonempty file set");
        read.step = Step::Evicting { task };
        let file = store.transcripts.files.get(&task).expect("oldest file").token;
        below.transcripts.push(file::Request::Close { owner: OWNER, file });
    } else {
        opening(store, read, below);
    }
}
fn opening(store: &Store, read: &mut Read, below: &mut Below) {
    read.step = Step::Opening;
    below.transcripts.push(file::Request::OpenRead {
        owner: OWNER,
        root: store.directory.transcripts.expect("opened transcripts root").fd,
        name: super::path(read.task),
    });
}
fn next(store: &mut Store, read: &mut Read, below: &mut Below) -> Result<bool, ()> {
    if read.position == if read.backwards { 0 } else { read.end } {
        return if read.activity.is_some() { Err(()) } else { Ok(true) };
    }
    let checking_window = match read.scan {
        Scan::Window { checked, .. } => !checked,
        Scan::Turn { .. } | Scan::Page => false,
    };
    if read.turns.room() == 0 && !checking_window {
        return Ok(true);
    }
    if let Source::Log(_) = read.source {
        read.step = Step::Log {
            max: u32::try_from(read.budget.min(u64::from(store.limits.store.page.bytes))).or(Err(()))?.max(1),
            waiting: false,
        };
        return Ok(false);
    }
    let offset = if read.backwards { read.position.checked_sub(4).ok_or(())? } else { read.position };
    if offset.checked_add(4).ok_or(())? > read.end {
        return Err(());
    }
    read.step = Step::Length { offset, bytes: Writer::new(4) };
    demand(store, read, offset, 4, below)?;
    Ok(false)
}
fn demand(store: &mut Store, read: &Read, offset: u64, max: u32, below: &mut Below) -> Result<(), ()> {
    let touch = store.transcripts.touch.checked_add(1).ok_or(())?;
    store.transcripts.touch = touch;
    let file = store.transcripts.files.get_mut(&read.task).ok_or(())?;
    file.touched = touch;
    below.transcripts.push(file::Request::ReadAt { owner: OWNER, file: file.token, offset, max });
    Ok(())
}
pub(crate) fn arrived(store: &mut Store, arrived: Arrived, above: &mut Queue<Event>, below: &mut Below) {
    let Some(owner) = store.transcripts.reading else { return };
    let mut read = store.transcripts.reads.remove(&owner).expect("active reader");
    let result = match arrival(arrived.event) {
        Some(event) => advance(store, &mut read, event, below),
        None => Err(()),
    };
    settle(store, owner, read, result, above);
}
fn advance(store: &mut Store, read: &mut Read, event: Arrival, below: &mut Below) -> Result<bool, ()> {
    let step = core::mem::replace(&mut read.step, Step::Waiting);
    match step {
        Step::Opening => {
            let file = match event {
                Arrival::Opened(file) => file,
                Arrival::Closed | Arrival::Read(_) => return Err(()),
            };
            store
                .transcripts
                .files
                .insert(
                    read.task,
                    File { token: file, touched: store.transcripts.touch, writable: false, readable: true },
                )
                .expect("bounded file slot after open");
            next(store, read, below)
        }
        Step::Evicting { task } => {
            match event {
                Arrival::Closed => {}
                Arrival::Opened(_) | Arrival::Read(_) => return Err(()),
            }
            let _: Option<File> = store.transcripts.files.remove(&task);
            opening(store, read, below);
            Ok(false)
        }
        Step::Length { offset, bytes } => length(store, read, event, offset, bytes, below),
        Step::Anchor { offset, length, turn, mut bytes } => {
            if !append(event, &mut bytes)? {
                demand(
                    store,
                    read,
                    offset
                        .checked_add(u64::from(length))
                        .ok_or(())?
                        .checked_sub(4)
                        .ok_or(())?
                        .checked_add(u64::try_from(bytes.written()).expect("length"))
                        .ok_or(())?,
                    u32::try_from(bytes.room()).expect("length"),
                    below,
                )?;
                read.step = Step::Anchor { offset, length, turn, bytes };
                return Ok(false);
            }
            if Reader::new(&bytes.finish()).u32() != Some(length) {
                return Err(());
            }
            anchor(store, read, &turn, offset, below)
        }
        Step::Header { offset, length, mut bytes } => {
            if !append(event, &mut bytes)? {
                demand(
                    store,
                    read,
                    offset.checked_add(u64::try_from(bytes.written()).expect("header")).ok_or(())?,
                    u32::try_from(bytes.room()).expect("header"),
                    below,
                )?;
                read.step = Step::Header { offset, length, bytes };
                return Ok(false);
            }
            header(store, read, offset, length, bytes.finish(), below)
        }
        Step::Frame { offset, length, mut bytes } => {
            if !append(event, &mut bytes)? {
                let consumed = u64::try_from(bytes.written()).expect("bounded frame");
                let max = u32::try_from(bytes.room()).expect("bounded frame");
                demand(store, read, offset.checked_add(consumed).ok_or(())?, max, below)?;
                read.step = Step::Frame { offset, length, bytes };
                return Ok(false);
            }
            let body = frame::read(store, &mut bytes.finish(), display_room(store, read)).or(Err(()))?;
            complete(store, read, offset, length, body, below)
        }
        Step::Waiting | Step::Log { .. } => Err(()),
    }
}
fn window(read: &Read) -> bool {
    match read.scan {
        Scan::Window { .. } => true,
        Scan::Turn { .. } | Scan::Page => false,
    }
}
fn length(
    store: &mut Store,
    read: &mut Read,
    event: Arrival,
    offset: u64,
    mut bytes: Writer,
    below: &mut Below,
) -> Result<bool, ()> {
    if !append(event, &mut bytes)? {
        let consumed = u64::try_from(bytes.written()).expect("four byte length");
        let max = u32::try_from(bytes.room()).expect("four byte length");
        demand(store, read, offset.checked_add(consumed).ok_or(())?, max, below)?;
        read.step = Step::Length { offset, bytes };
        return Ok(false);
    }
    let length = Reader::new(&bytes.finish()).u32().ok_or(())?;
    if length < frame::WRAPPER_BYTES || length > store.limits.store.page.bytes {
        return Err(());
    }
    let start = if read.backwards { read.position.checked_sub(u64::from(length)).ok_or(())? } else { read.position };
    if start.checked_add(u64::from(length)).ok_or(())? > read.end {
        return Err(());
    }
    // Walk straight to a whole activity frame when its stored length fits.
    // The full decode still checks the ordinary charge after any conversion.
    let activity_head = match &read.activity {
        Some(page) => page.with_turn_bytes(length)? > page.bytes,
        None => false,
    };
    if activity_head || party::single(read) || (window(read) && u64::from(length) > read.budget) {
        if length < 48 {
            if store.registry.has_frame(Frame::Body) {
                read.step =
                    Step::Frame { offset: start, length, bytes: Writer::new(skein_lib::length::usize_of(length)) };
                demand(store, read, start, length, below)?;
                return Ok(false);
            }
            return Err(());
        }
        read.step = Step::Header { offset: start, length, bytes: Writer::new(36) };
        demand(store, read, start, 36, below)?;
        return Ok(false);
    }
    read.step = Step::Frame { offset: start, length, bytes: Writer::new(skein_lib::length::usize_of(length)) };
    demand(store, read, start, length, below)?;
    Ok(false)
}
// Check metadata and bound the whole-frame demand; skip an unrelated opener.
fn header(
    store: &mut Store,
    read: &mut Read,
    offset: u64,
    length: u32,
    bytes: Box<[u8]>,
    below: &mut Below,
) -> Result<bool, ()> {
    if bytes.len() == 36 {
        return extend_header(store, read, offset, length, bytes, below);
    }
    let mut prefix = Reader::new(&bytes);
    if prefix.u32() != Some(length) {
        return Err(());
    }
    let body = bytes.get(4..).ok_or(())?;
    let id = registry::head(body).ok_or(())?;
    let version = store.registry.frame_version(Frame::Body, id)?.ok_or(())?;
    let (turn, at, size) = frame::metadata(body, version, &store.codec_limits).or(Err(()))?;
    let declared = store.registry.has_frame(Frame::Turn);
    let version = if declared {
        if size < 2 {
            return Err(());
        }
        let id = registry::head(body.get(at..).ok_or(())?).ok_or(())?;
        let Some(version) = store.registry.frame_version(Frame::Turn, id)? else {
            return whole_from_head(store, read, offset, length, &bytes, below);
        };
        Some(version)
    } else {
        registry::head(body.get(at..).ok_or(())?)
    };
    let expected =
        len_u64(at).checked_add(u64::from(size)).ok_or(())?.checked_add(u64::from(frame::WRAPPER_BYTES)).ok_or(())?;
    if u64::from(length) != expected || size > frame::TRANSCRIPT_CEILING {
        return Err(());
    }
    if let Scan::Window { checked: false, after: Some(after), .. } = read.scan
        && after != offset
    {
        // A continuation checks its opener but does not carry it again.
        read.step = Step::Anchor { offset, length, turn, bytes: Writer::new(4) };
        demand(store, read, offset.checked_add(u64::from(length)).ok_or(())?.checked_sub(4).ok_or(())?, 4, below)?;
        return Ok(false);
    }
    if party::single(read)
        && let Scan::Turn { attempt, turn: number } = read.scan
    {
        if turn.task != read.task || turn.attempt != attempt {
            return Err(());
        }
        if turn.turn > number {
            return Ok(true);
        }
    }
    // A current Smith turn may fit after clearing. Keep the header-only
    // path for opaque reads and layouts which cannot contain display replay.
    if version != Some(smith_transcript::wire::VERSION) {
        let charged = frame::charged(store);
        let cost = if charged { length } else { size };
        if let Some(done) = before_payload(store, read, offset, length, &turn, cost, below)? {
            return Ok(done);
        }
        if window(read) && u64::from(length) > read.budget {
            return accept(
                store,
                read,
                Decoded { offset, length, size: length, payload: size, charge_frame: charged, display: None, turn },
                below,
            );
        }
    }
    whole_from_head(store, read, offset, length, &bytes, below)
}

fn anchor(store: &mut Store, read: &mut Read, turn: &TurnRecord, offset: u64, below: &mut Below) -> Result<bool, ()> {
    let Scan::Window { attempt, turn: number, after: Some(after), checked } = &mut read.scan else { return Err(()) };
    if turn.task != read.task {
        return Err(());
    }
    if turn.attempt != *attempt || turn.turn != *number || !turn.opens_window {
        return Ok(true);
    }
    assert!(!*checked && offset != *after, "header is for the opener before the cursor");
    *checked = true;
    read.position = *after;
    next(store, read, below)
}

fn activity_too_large(
    store: &mut Store,
    read: &mut Read,
    offset: u64,
    length: u32,
    turn: TurnRecord,
    size: u32,
    below: &mut Below,
) -> Result<bool, ()> {
    let page = read.activity.as_mut().expect("activity size");
    let row = page.rows.get_mut(page.index).expect("pending turn row");
    page.pending = page.pending.checked_sub(row.owned_bytes().ok_or(())?).ok_or(())?;
    row.unjoined = Some(domain::reads::UnjoinedTurn::TooLarge {
        task: turn.task,
        attempt: turn.attempt,
        turn: turn.turn,
        spent: turn.spent,
        read: turn.read,
        at: turn.at,
        bytes: u64::from(size),
    });
    page.bytes = page.bytes.checked_sub(row.owned_bytes().ok_or(())?).ok_or(())?;
    page.keep_display(None);
    page.index = page.index.checked_add(1).expect("bounded page index");
    advance_activity(store, read, offset, length, below)
}
fn advance_activity(
    store: &mut Store,
    read: &mut Read,
    offset: u64,
    length: u32,
    below: &mut Below,
) -> Result<bool, ()> {
    let page = read.activity.as_mut().expect("activity walk");
    let Ok(done) = page.charge_words() else { return Ok(true) };
    read.position = if page.backwards { offset } else { offset.checked_add(u64::from(length)).ok_or(())? };
    read.backwards = page.backwards;
    read.scan = Scan::Page;
    if done { Ok(true) } else { next(store, read, below) }
}
fn append(event: Arrival, buffer: &mut Writer) -> Result<bool, ()> {
    let bytes = match event {
        Arrival::Read(bytes) => bytes,
        Arrival::Opened(_) | Arrival::Closed => return Err(()),
    };
    if bytes.is_empty() {
        return Err(());
    }
    if buffer.put(&bytes).is_err() {
        return Err(());
    }
    Ok(buffer.room() == 0)
}
fn accept(store: &mut Store, read: &mut Read, frame: Decoded, below: &mut Below) -> Result<bool, ()> {
    let Decoded { offset, length, size, payload, charge_frame, display, mut turn } = frame;
    if turn.task != read.task {
        return Err(());
    }
    let found = match &mut read.scan {
        Scan::Window { attempt, turn: number, after, checked } => {
            if !*checked {
                if turn.attempt != *attempt || turn.turn != *number || !turn.opens_window {
                    // The requested first turn is not at the durable window start.
                    return Ok(true);
                }
                *checked = true;
                if let Some(after) = *after
                    && after != offset
                {
                    read.position = after;
                    return next(store, read, below);
                }
            }
            true
        }
        Scan::Turn { attempt, turn: number } => {
            if turn.attempt != *attempt || turn.turn > *number {
                return Err(());
            }
            turn.turn == *number
        }
        Scan::Page => true,
    };
    if found && let Some(page) = &mut read.activity {
        if page.identity() != Some((turn.task, turn.attempt, turn.turn)) {
            return Err(());
        }
        let row = page.rows.get_mut(page.index).expect("pending turn row");
        let base = row.owned_bytes().ok_or(())?;
        let payload = len_u64(turn.transcript.len());
        row.related = Some(domain::Record::Core(domain::CoreRecord::Turn(turn)));
        let mut bytes = row.owned_bytes().ok_or(())?;
        if charge_frame {
            bytes = bytes.checked_sub(payload).ok_or(())?.checked_add(u64::from(size)).ok_or(())?;
        }
        if bytes > page.bytes {
            row.related = None;
            return Ok(true);
        }
        page.pending = page.pending.checked_sub(base).ok_or(())?;
        page.bytes = page.bytes.checked_sub(bytes).expect("accepted turn fits");
        page.keep_display(display);
        page.index = page.index.checked_add(1).expect("bounded page index");
        return advance_activity(store, read, offset, length, below);
    }
    if found {
        let single = party::single(read);
        if read.turns.room() == 0 {
            return Ok(true);
        }
        let outside_page = match &mut read.window_page {
            Some(page) => {
                let cost = payload.checked_add(page.turn_overhead);
                match cost {
                    Some(cost) if payload <= page.row_bytes && cost <= page.bytes => {
                        page.bytes = page.bytes.checked_sub(cost).expect("turn within decoded page bounds");
                        false
                    }
                    Some(_) | None => true,
                }
            }
            None => false,
        };
        if !single && (u64::from(size) > read.budget || outside_page) {
            if !window(read) || !read.turns.is_empty() {
                return Ok(true);
            }
            read.cut = Some(payload);
            turn.transcript = Box::new([]);
        } else if !single {
            read.budget = read.budget.checked_sub(u64::from(size)).expect("frame within budget");
        }
        if let Some(party) = &mut read.party {
            party.display = display;
        }
        read.turns.push(turn).expect("next checked row capacity");
    }
    read.position = if read.backwards { offset } else { offset.checked_add(u64::from(length)).ok_or(())? };
    if read.cut.is_some() {
        return Ok(true);
    }
    match read.scan {
        Scan::Turn { .. } => {
            if found {
                Ok(true)
            } else if read.position == read.end {
                if party::single(read) { Ok(true) } else { Err(()) }
            } else {
                next(store, read, below)
            }
        }
        Scan::Window { .. } | Scan::Page => next(store, read, below),
    }
}
fn settle(store: &mut Store, owner: Token, mut read: Read, result: Result<bool, ()>, above: &mut Queue<Event>) {
    if result != Ok(false)
        && let Some(mut page) = read.activity.take()
    {
        store.transcripts.reading = None;
        if result.is_err() {
            page.unread();
        }
        let cut = result.is_err() || page.index < page.rows.len();
        above.push(Event::Read { owner, result: page.finish(cut) });
        return;
    }
    match result {
        Ok(false) => {
            if let Step::Log { waiting: false, .. } = read.step {
                store.transcripts.reading = None;
            }
            store.transcripts.reads.insert(owner, read).expect("active read retains its slot");
        }
        Ok(true) => {
            if read.party.is_some() {
                store.transcripts.reading = None;
                let result = party::finish(store, read, false);
                reads::answer(store, owner, reads::ready(result), above);
                return;
            }
            let end = if read.backwards { 0 } else { read.end };
            if read.turns.is_empty() && read.position != end {
                store.transcripts.reading = None;
                above.push(Event::Unread { owner });
                return;
            }
            let next = match read.scan {
                Scan::Turn { .. } => None,
                Scan::Window { .. } | Scan::Page => {
                    if read.position == end {
                        None
                    } else {
                        Some(read.position)
                    }
                }
            };
            let mut turns = read.turns.into_boxed();
            if read.backwards {
                turns.reverse();
            }
            store.transcripts.reading = None;
            above.push(Event::Turns { owner, turns, next, cut: read.cut });
        }
        Err(()) => {
            store.transcripts.reading = None;
            match &read.party {
                Some(_) => {
                    let result = party::finish(store, read, true);
                    reads::answer(store, owner, reads::ready(result), above);
                }
                // A frame that cannot be read makes the window unread, even after previous pages.
                None => above.push(Event::Unread { owner }),
            }
        }
    }
}
enum Arrival {
    Opened(Token),
    Closed,
    Read(Box<[u8]>),
}
fn arrival(event: file::Event) -> Option<Arrival> {
    match event {
        file::Event::Opened { file, .. } => Some(Arrival::Opened(file)),
        file::Event::Closed { .. } => Some(Arrival::Closed),
        file::Event::Read { bytes, .. } => Some(Arrival::Read(bytes)),
        file::Event::Made { .. }
        | file::Event::Refused { .. }
        | file::Event::Locked { .. }
        | file::Event::Busy { .. }
        | file::Event::Loaded { .. }
        | file::Event::Scanned { .. }
        | file::Event::Stored { .. }
        | file::Event::Conflict { .. }
        | file::Event::TooLarge { .. }
        | file::Event::Stated { .. }
        | file::Event::Written { .. }
        | file::Event::Cut { .. }
        | file::Event::Synced { .. }
        | file::Event::Linked { .. }
        | file::Event::Renamed { .. }
        | file::Event::Removed { .. }
        | file::Event::Listed { .. }
        | file::Event::Failed { .. }
        | file::Event::Cancelled { .. } => None,
    }
}

/// Continue from the bytes already read: a behind head is never reread.
fn whole_from_head(
    store: &mut Store,
    read: &mut Read,
    offset: u64,
    length: u32,
    head: &[u8],
    below: &mut Below,
) -> Result<bool, ()> {
    let mut bytes = Writer::new(skein_lib::length::usize_of(length));
    bytes.put(head).or(Err(()))?;
    let consumed = u64::try_from(bytes.written()).or(Err(()))?;
    let max = u32::try_from(bytes.room()).or(Err(()))?;
    if max == 0 {
        return Err(());
    }
    read.step = Step::Frame { offset, length, bytes };
    demand(store, read, offset.checked_add(consumed).ok_or(())?, max, below)?;
    Ok(false)
}

fn display_room(store: &Store, read: &Read) -> u64 {
    let room = if let Some(page) = &read.activity {
        page.display_room()
    } else if let Some(party) = &read.party {
        party.bytes
    } else {
        0
    };
    room.min(u64::from(store.limits.store.page.bytes))
}

fn complete(
    store: &mut Store,
    read: &mut Read,
    offset: u64,
    length: u32,
    body: frame::ReadBody,
    below: &mut Below,
) -> Result<bool, ()> {
    let frame::ReadBody { mut turn, size, display } = body;
    let charged = frame::charged(store);
    let transcript = core::mem::replace(&mut turn.transcript, Box::new([]));
    let payload = u32::try_from(transcript.len()).or(Err(()))?;
    if charged && let Some(party) = &mut read.party {
        party.frame_bytes = Some(size);
    }
    let cost = if charged { size } else { payload };
    if let Some(done) = before_payload(store, read, offset, length, &turn, cost, below)? {
        return Ok(done);
    }
    turn.transcript = transcript;
    accept(store, read, Decoded { offset, length, turn, size, payload, charge_frame: charged, display }, below)
}

fn before_payload(
    store: &mut Store,
    read: &mut Read,
    offset: u64,
    length: u32,
    turn: &TurnRecord,
    cost: u32,
    below: &mut Below,
) -> Result<Option<bool>, ()> {
    if party::single(read) && party::probe(store, read, turn, cost)? {
        return Ok(Some(true));
    }
    if let Some(page) = &read.activity {
        let selected = match read.scan {
            Scan::Turn { attempt, turn: number } => turn.attempt == attempt && turn.turn == number,
            Scan::Page => true,
            Scan::Window { .. } => return Err(()),
        };
        if selected {
            if page.identity() != Some((turn.task, turn.attempt, turn.turn)) {
                return Err(());
            }
            let bytes = page.with_turn_bytes(cost)?;
            if bytes > page.bound {
                return Ok(Some(activity_too_large(store, read, offset, length, turn.clone(), cost, below)?));
            }
            if bytes > page.bytes {
                return Ok(Some(true));
            }
        }
    }
    Ok(None)
}

fn extend_header(
    store: &mut Store,
    read: &mut Read,
    offset: u64,
    length: u32,
    bytes: Box<[u8]>,
    below: &mut Below,
) -> Result<bool, ()> {
    let id = registry::head(bytes.get(4..).ok_or(())?).ok_or(())?;
    if store.registry.frame_version(Frame::Body, id)?.is_none() {
        return whole_from_head(store, read, offset, length, &bytes, below);
    }
    let header_size = u32::try_from(frame::header_bytes(bytes.get(4..).ok_or(())?).ok_or(())?)
        .or(Err(()))?
        .checked_add(4)
        .ok_or(())?;
    if length < header_size.checked_add(8).ok_or(())? {
        return Err(());
    }
    let head_with_version = header_size.checked_add(2).ok_or(())?;
    let decoded = read.window_page.is_some() || read.activity.is_some() || party::single(read);
    let header_size = if store.registry.has_frame(Frame::Turn)
        || (decoded && length >= head_with_version.checked_add(8).ok_or(())?)
    {
        head_with_version
    } else {
        header_size
    };
    if length < header_size.checked_add(8).ok_or(())? {
        return Err(());
    }
    let tail = header_size.checked_sub(36).expect("fixed header");
    let mut header = Writer::new(skein_lib::length::usize_of(header_size));
    header.put(&bytes).or(Err(()))?;
    read.step = Step::Header { offset, length, bytes: header };
    demand(store, read, offset.checked_add(36).ok_or(())?, tail, below)?;
    Ok(false)
}
