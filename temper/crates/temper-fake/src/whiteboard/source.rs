//! Admit the authored screenplay (temper/docs/design/protocol/setup/playground-laying.md, 2).
use crate::{Refusal, read as input};
use alloc::boxed::Box;
use jig_protocol_config::{Path, read::Object};
use skein_json::{Document, Kind};
use skein_lib::{Duration, List, Set, bytes};
use temper_engine_domain_forge_vocabulary::playground_story::{
    ChatKind, Name, Seed, SeedBrief, SeedChat, SeedCheck, SeedOffer, SeedTimes, SeedTriager, Story, Tour, TourLook,
    TourPanel, TourPlace, TourPoint, TourStep, TourWhen,
};

mod arrival;

pub(super) use self::arrival::check_ci;
pub(super) type Text = Box<[u8]>;

pub(super) struct Source {
    pub story: Story,
    pub forge: ForgeSource,
    pub arrival: Seed,
    pub pieces: Box<[Piece]>,
    pub chats: Box<[Chat]>,
    pub ask_temper: Box<[Reply]>,
    pub triager: Triager,
    pub review_approval: Text,
    pub status_comments_complete: Text,
    pub otherwise: Text,
    pub tour_pace: u32,
}

#[derive(Debug)]
pub(super) struct ForgeSource {
    pub document: Document,
    pub tree: u32,
    pub issues: u32,
    pub ci: u32,
}

#[derive(Debug)]
pub(super) struct Piece {
    pub name: Name,
    pub title: Text,
    pub words: Text,
    pub after: Box<[Name]>,
    pub shape: Shape,
    pub path: Path,
    pub at: Option<At>,
}

#[derive(Debug)]
pub(super) struct At {
    times: SeedTimes,
    state: AtState,
    reviewed: bool,
}

#[derive(Debug)]
enum AtState {
    Asking,
    Waiting,
    Running,
    Checking(Box<[Check]>),
    Landed,
}

#[derive(Debug)]
struct Check {
    context: Text,
    state: SeedCheck,
}

#[derive(Debug)]
pub(super) enum Shape {
    Patch(Patch),
    Goal(Goal),
    Milestone(Box<[Name]>),
}

#[derive(Debug)]
pub(super) struct Patch {
    pub files: Box<[File]>,
    pub review_fix: Option<ReviewFix>,
    pub ci_fix: Option<Fix>,
}

#[derive(Debug)]
pub(super) struct File {
    pub path: Text,
    pub content: Text,
}

#[derive(Debug)]
pub(super) struct Fix {
    pub path: Text,
    pub words: Text,
    pub files: Box<[File]>,
}

#[derive(Debug)]
pub(super) struct ReviewFix {
    pub fix: Fix,
    pub before: Text,
    pub after: Text,
    pub approved: Text,
}

#[derive(Debug)]
pub(super) struct Build {
    pub title: Text,
    pub words: Text,
    pub patch: Patch,
}

#[derive(Debug)]
pub(super) struct Goal {
    pub budget: Option<u64>,
    pub report: Text,
    pub route: Route,
}

#[derive(Debug)]
pub(super) enum Route {
    Build(Build),
    Ask(Box<Question>),
}

#[derive(Debug)]
pub(super) struct Question {
    pub words: Text,
    pub card_title: Text,
    pub why: Text,
    pub choices: [Choice; 2],
    pub change: Build,
}

#[derive(Debug)]
pub(super) struct Choice {
    pub words: Text,
    pub policy: Text,
}

#[derive(Debug)]
pub(super) struct Chat {
    pub request: Text,
    pub say: Option<Text>,
    pub offer: Option<Offer>,
    pub toured: bool,
}

#[derive(Debug)]
pub(super) struct Reply {
    pub request: Text,
    pub say: Text,
}

#[derive(Debug)]
pub(super) struct Offer {
    pub work: Name,
    pub way: Text,
    pub reads: Box<[Read]>,
    pub landed: Text,
}

#[derive(Debug)]
pub(super) struct Read {
    pub path: Text,
    pub cue: Text,
}

pub(super) struct Triager {
    pub start: Name,
    pub read_issue: Text,
    pub again: Text,
}

pub(super) fn words(title: &[u8], body: &[u8]) -> Text {
    input::joined(&[title, b"\n", body])
}

impl Source {
    pub fn piece(&self, name: &[u8]) -> &Piece {
        find_piece(&self.pieces, name).expect("admitted piece reference")
    }
}

#[derive(Debug)]
struct Record {
    object: Object,
    path: Path,
}

impl Record {
    fn new(d: &Document, at: u32, path: Path) -> Result<Self, Refusal> {
        Ok(Self { object: input::object(d, at, &path)?, path })
    }

    fn take(&mut self, d: &Document, field: &[u8]) -> Option<u32> {
        self.object.member(d, field)
    }

    fn required(&mut self, d: &Document, field: &[u8]) -> Result<u32, Refusal> {
        input::required(&mut self.object, d, field, &self.path)
    }

    fn text(&mut self, d: &Document, field: &[u8], bound: u32) -> Result<Text, Refusal> {
        let at = self.required(d, field)?;
        self.nonempty(d, at, field, bound)
    }

    fn optional(&mut self, d: &Document, field: &[u8], bound: u32) -> Result<Option<Text>, Refusal> {
        let Some(at) = self.take(d, field) else { return Ok(None) };
        Ok(Some(self.nonempty(d, at, field, bound)?))
    }

    fn nonempty(&self, d: &Document, at: u32, field: &[u8], bound: u32) -> Result<Text, Refusal> {
        let p = self.path.member(field);
        let text = input::text(d, at, bound, &p)?;
        input::nonempty(&text, &p)?;
        Ok(text)
    }

    fn flag(&mut self, d: &Document, field: &[u8]) -> Result<bool, Refusal> {
        let Some(at) = self.take(d, field) else { return Ok(false) };
        let Some(token) = d.token(at) else {
            return Err(self.why(field, b"expected a boolean"));
        };
        match token.kind {
            Kind::True => Ok(true),
            Kind::False => Ok(false),
            Kind::ObjectStart
            | Kind::ObjectEnd
            | Kind::ArrayStart
            | Kind::ArrayEnd
            | Kind::Key
            | Kind::String
            | Kind::Number
            | Kind::Null
            | Kind::Long => Err(self.why(field, b"expected a boolean")),
        }
    }

    fn number(&mut self, d: &Document, field: &[u8], max: u64) -> Result<Option<u64>, Refusal> {
        let Some(at) = self.take(d, field) else { return Ok(None) };
        Ok(Some(input::integer(d, at, max, &self.path.member(field))?))
    }

    fn offset(&mut self, d: &Document, field: &[u8]) -> Result<Duration, Refusal> {
        let seconds = self.number(d, field, MAX_OFFSET)?.ok_or(self.why(field, b"missing member"))?;
        Ok(Duration::from_secs(seconds))
    }

    fn times(&mut self, d: &Document) -> Result<SeedTimes, Refusal> {
        let created = self.offset(d, b"created")?;
        let activity = self.offset(d, b"activity")?;
        if activity > created {
            return Err(self.why(b"activity", b"last event precedes creation"));
        }
        Ok(SeedTimes { created, activity })
    }

    fn name(&mut self, d: &Document) -> Result<Name, Refusal> {
        let name = self.text(d, b"name", 32)?;
        if name.contains(&b'/') {
            return Err(self.why(b"name", b"a screenplay name cannot contain /"));
        }
        Ok(name)
    }

    fn records(&mut self, d: &Document, field: &[u8], min: u32, max: u32) -> Result<List<Record>, Refusal> {
        let at = self.required(d, field)?;
        self.records_at(d, at, field, min, max)
    }

    fn records_at(&self, d: &Document, at: u32, field: &[u8], min: u32, max: u32) -> Result<List<Record>, Refusal> {
        let p = self.path.member(field);
        let slots = input::bounded_list(d, at, min, max, &p)?;
        let mut result = List::with_capacity(slots.len());
        for (i, at) in slots.into_boxed().into_iter().enumerate() {
            result.push(Self::new(d, at, input::index(&p, i))?).expect("one value per admitted row");
        }
        Ok(result)
    }

    fn nested(&self, d: &Document, at: u32, field: &[u8]) -> Result<Self, Refusal> {
        Self::new(d, at, self.path.member(field))
    }

    fn names(&mut self, d: &Document, field: &[u8]) -> Result<Box<[Name]>, Refusal> {
        let Some(at) = self.take(d, field) else { return Ok(Box::new([])) };
        self.names_at(d, at, field)
    }

    fn names_at(&self, d: &Document, at: u32, field: &[u8]) -> Result<Box<[Name]>, Refusal> {
        let path = self.path.member(field);
        let slots = input::list(d, at, 1, &path)?;
        let mut names = List::with_capacity(slots.len());
        for (i, at) in slots.into_boxed().into_iter().enumerate() {
            let p = input::index(&path, i);
            let name = input::text(d, at, 32, &p)?;
            input::nonempty(&name, &p)?;
            if names.as_slice().contains(&name) {
                return Err(input::why(&p, b"duplicate name"));
            }
            names.push(name).expect("one name per admitted slot");
        }
        Ok(names.into_boxed())
    }

    fn why(&self, field: &[u8], words: &'static [u8]) -> Refusal {
        input::why(&self.path.member(field), words)
    }

    fn finish(self, d: &Document) -> Result<(), Refusal> {
        input::finish(self.object, d, &self.path)
    }
}

// Offsets are written in seconds and must convert without saturation.
const MAX_OFFSET: u64 = u64::MAX / 1_000_000_000;

pub(super) fn read(bytes: &[u8]) -> Result<Source, Refusal> {
    let document = input::document(bytes)?;
    let d = &document;
    let mut root = Record::new(d, 0, Path::root())?;
    let project = root.text(d, b"project", 120)?;
    let owner = root.text(d, b"owner", 40)?;
    let name = root.text(d, b"name", 100)?;
    let landing = root.text(d, b"landing", 100)?;
    let tree = root.required(d, b"tree")?;
    let issues = root.required(d, b"issues")?;
    let ci = root.required(d, b"ci")?;
    let tour_pace = root.required(d, b"tour_reply_pace")?;
    let brief = brief(d, &mut root)?;
    let review_approval = root.text(d, b"review_approval", 4096)?;
    let status_comments_complete = root.text(d, b"status_comments_complete", 4096)?;
    let otherwise = root.text(d, b"otherwise", 4096)?;
    let ask_temper = ask_temper(d, &mut root)?;
    let rows = root.records(d, b"work", 1, 32)?;
    let chat_rows = root.records(d, b"chats", 1, 8)?;
    let tour_rows = root.records(d, b"tours", 1, 2)?;
    let chat_count = chat_rows.len().saturating_add(tour_rows.len());
    let mut names = Set::with_capacity(rows.len().saturating_add(chat_count).saturating_add(1));
    let mut pieces = List::with_capacity(rows.len());
    for row in rows.into_boxed() {
        let item = piece(d, row)?;
        unique(&mut names, &item.name, &item.path)?;
        pieces.push(item).expect("one value per admitted row");
    }
    let mut scripts = List::with_capacity(chat_count);
    let mut chats = List::with_capacity(chat_rows.len());
    let mut origins = arrival::Origins::with_capacity(pieces.len());
    for mut row in chat_rows.into_boxed() {
        let name = row.name(d)?;
        unique(&mut names, &name, &row.path)?;
        let (script, seed) = arrival_chat(d, &mut row, name, pieces.as_slice(), &mut origins)?;
        keep_chat(&mut scripts, script, &row.path)?;
        chats.push(seed).expect("one seed per chat");
        row.finish(d)?;
    }
    let (triager, role) = triager(d, &mut root, pieces.as_slice(), &mut origins, &mut names)?;
    let mut tours = List::with_capacity(tour_rows.len());
    for row in tour_rows.into_boxed() {
        let path = row.path.clone();
        let (tour, chat) = tour(d, row, pieces.as_slice())?;
        unique(&mut names, &tour.name, &path)?;
        arrival::offer(
            &mut origins,
            pieces.as_slice(),
            &tour.name,
            chat.offer.as_ref().expect("tour offer"),
            false,
            &path,
        )?;
        keep_chat(&mut scripts, chat, &path)?;
        tours.push(tour).expect("one value per admitted row");
    }
    root.finish(d)?;
    let pieces = pieces.into_boxed();
    let expanded = arrival::pieces(&pieces, &mut origins, &review_approval)?;
    let arrival = Seed { chats: chats.into_boxed(), pieces: expanded, triager: Some(role), brief: Some(brief) };
    let story = Story { project, owner, name, landing, tours: tours.into_boxed() };
    Ok(Source {
        story,
        forge: ForgeSource { document, tree, issues, ci },
        arrival,
        pieces,
        chats: scripts.into_boxed(),
        ask_temper,
        triager,
        review_approval,
        status_comments_complete,
        otherwise,
        tour_pace,
    })
}

fn unique(names: &mut Set<Name>, name: &Name, path: &Path) -> Result<(), Refusal> {
    if !names.insert(name.clone()).expect("one name per admitted row") {
        return Err(input::why(&path.member(b"name"), b"duplicate screenplay name"));
    }
    Ok(())
}

fn keep_chat(chats: &mut List<Chat>, chat: Chat, path: &Path) -> Result<(), Refusal> {
    for prior in &*chats {
        if prior.request == chat.request {
            return Err(input::why(&path.member(b"request"), b"duplicate chat request"));
        }
    }
    chats.push(chat).expect("one script per admitted row");
    Ok(())
}

fn ask_temper(d: &Document, root: &mut Record) -> Result<Box<[Reply]>, Refusal> {
    let rows = root.records(d, b"ask_temper", 1, 2)?;
    let mut replies = List::with_capacity(rows.len());
    for mut row in rows.into_boxed() {
        let request = row.text(d, b"request", 220)?;
        let say = row.text(d, b"say", 4096)?;
        row.finish(d)?;
        replies.push(Reply { request, say }).expect("one reply per admitted row");
    }
    Ok(replies.into_boxed())
}

fn brief(d: &Document, root: &mut Record) -> Result<SeedBrief, Refusal> {
    let at = root.required(d, b"brief")?;
    let mut row = root.nested(d, at, b"brief")?;
    let points = row.text(d, b"status", 4096)?;
    let at = row.offset(d, b"ago")?;
    row.finish(d)?;
    Ok(SeedBrief { points, at })
}

fn triager(
    d: &Document,
    root: &mut Record,
    pieces: &[Piece],
    origins: &mut arrival::Origins,
    names: &mut Set<Name>,
) -> Result<(Triager, SeedTriager), Refusal> {
    let at = root.required(d, b"triager")?;
    let mut row = root.nested(d, at, b"triager")?;
    let name = row.name(d)?;
    unique(names, &name, &row.path)?;
    let times = row.times(d)?;
    if name.as_ref() != b"triager" {
        return Err(row.why(b"name", b"must name the role in the home tree"));
    }
    let Ok(role) = temper_protocol_temper_dir::read_role_file(&name, super::ROLE_FILE) else {
        return Err(row.why(b"name", b"the home role file does not read"));
    };
    let start = row.text(d, b"start", 32)?;
    let target = find(pieces, &start, &row, b"start")?;
    let Some(at) = &target.at else {
        return Err(row.why(b"start", b"must name a seeded change"));
    };
    let eligible = match at.state {
        AtState::Checking(_) => true,
        AtState::Asking | AtState::Waiting | AtState::Running | AtState::Landed => false,
    };
    if !eligible || at.times.created > times.created || at.times.created < times.activity {
        return Err(row.why(b"start", b"must name a checking change started during the Triager session"));
    }
    arrival::bind(origins, &start, arrival::Origin::Triager, &row.path.member(b"start"))?;
    let read_issue = row.text(d, b"read_issue", 256)?;
    let now = row.text(d, b"now", 4096)?;
    let again = row.text(d, b"again", 4096)?;
    row.finish(d)?;
    let role = SeedTriager { name, words: role.spec, now, times, conversation: Box::new([]) };
    Ok((Triager { start, read_issue, again }, role))
}

fn arrival_chat(
    d: &Document,
    row: &mut Record,
    name: Name,
    pieces: &[Piece],
    origins: &mut arrival::Origins,
) -> Result<(Chat, SeedChat), Refusal> {
    let times = row.times(d)?;
    let accepted = row.flag(d, b"accepted")?;
    let script = chat(d, row, pieces, false)?;
    let (kind, offer) = if let Some(offer) = &script.offer {
        arrival::offer(origins, pieces, &name, offer, accepted, &row.path)?;
        let piece = find(pieces, &offer.work, row, b"offer")?;
        if let Some(at) = &piece.at
            && at.times.created > times.created
        {
            return Err(row.why(b"offer", b"work was accepted before the chat opened"));
        }
        (
            ChatKind::Copy,
            Some(SeedOffer {
                way: offer.way.clone(),
                title: piece.title.clone(),
                words: piece.words.clone(),
                accepted,
            }),
        )
    } else {
        if accepted {
            return Err(row.why(b"accepted", b"Ask temper has no offer to accept"));
        }
        (ChatKind::AskTemper, None)
    };
    let seed = SeedChat { name, kind, words: script.request.clone(), offer, conversation: Box::new([]), times };
    Ok((script, seed))
}

fn piece(d: &Document, mut row: Record) -> Result<Piece, Refusal> {
    let name = row.name(d)?;
    let at = match row.take(d, b"at") {
        Some(at) => Some(at_work(d, row.nested(d, at, b"at")?)?),
        None => None,
    };
    let title = title(d, &mut row)?;
    let words = row.text(d, b"words", 4096)?;
    let after = row.names(d, b"after")?;
    let shape = if let Some(report_at) = row.take(d, b"report") {
        Shape::Goal(goal(d, &mut row, report_at)?)
    } else if let Some(at) = row.take(d, b"goals") {
        // The milestone order is also the order of the receipts its accept binds.
        Shape::Milestone(row.names_at(d, at, b"goals")?)
    } else {
        Shape::Patch(patch(d, &mut row)?)
    };
    let path = row.path.clone();
    row.finish(d)?;
    Ok(Piece { name, title, words, after, shape, path, at })
}

fn at_work(d: &Document, mut row: Record) -> Result<At, Refusal> {
    let times = row.times(d)?;
    let reviewed = row.flag(d, b"reviewed")?;
    let state = match row.text(d, b"state", 32)?.as_ref() {
        b"asking" => AtState::Asking,
        b"waiting" => AtState::Waiting,
        b"running" => AtState::Running,
        b"checking" => {
            let rows = row.records(d, b"checks", 1, crate::forge::limits().limits.contexts)?;
            let mut checks = List::with_capacity(rows.len());
            for row in rows.into_boxed() {
                checks.push(check(d, row)?).expect("one state per context");
            }
            AtState::Checking(checks.into_boxed())
        }
        b"landed" => AtState::Landed,
        _ => return Err(row.why(b"state", b"unknown arrival state")),
    };
    row.finish(d)?;
    Ok(At { times, state, reviewed })
}

fn check(d: &Document, mut row: Record) -> Result<Check, Refusal> {
    let context = row.text(d, b"context", 100)?;
    let state = if let Some(ago) = row.number(d, b"ago", MAX_OFFSET)? {
        SeedCheck::Passed { ago: Duration::from_secs(ago) }
    } else if let Some(left) = row.number(d, b"left", MAX_OFFSET)? {
        SeedCheck::Running { left: Duration::from_secs(left) }
    } else {
        SeedCheck::Blocked
    };
    row.finish(d)?;
    Ok(Check { context, state })
}

fn title(d: &Document, row: &mut Record) -> Result<Text, Refusal> {
    titled(d, row, 120)
}

fn titled(d: &Document, row: &mut Record, bound: u32) -> Result<Text, Refusal> {
    let title = row.text(d, b"title", bound)?;
    for byte in &title {
        if byte.is_ascii_control() {
            return Err(row.why(b"title", b"expected one line without control characters"));
        }
    }
    Ok(title)
}

fn goal(d: &Document, row: &mut Record, report_at: u32) -> Result<Goal, Refusal> {
    let report = row.nonempty(d, report_at, b"report", 4096)?;
    let budget = row.number(d, b"budget", 10_000)?;
    let route = if let Some(at) = row.take(d, b"question") {
        Route::Ask(Box::new(question(d, row.nested(d, at, b"question")?)?))
    } else {
        let at = row.required(d, b"change")?;
        Route::Build(build(d, row.nested(d, at, b"change")?)?)
    };
    Ok(Goal { budget, report, route })
}

fn build(d: &Document, mut row: Record) -> Result<Build, Refusal> {
    let title = title(d, &mut row)?;
    let words = row.text(d, b"words", 4096)?;
    let patch = patch(d, &mut row)?;
    row.finish(d)?;
    Ok(Build { title, words, patch })
}

fn question(d: &Document, mut row: Record) -> Result<Question, Refusal> {
    let words = row.text(d, b"words", 256)?;
    let card_title = row.text(d, b"card_question", 400)?;
    let why = row.text(d, b"why", 400)?;
    let at = row.required(d, b"change")?;
    let change = build(d, row.nested(d, at, b"change")?)?;
    let rows = row.records(d, b"choices", 2, 2)?;
    let mut choices = rows.into_boxed().into_iter();
    let first = choice(d, choices.next().expect("two choices"))?;
    let second = choice(d, choices.next().expect("two choices"))?;
    if bytes::find(&first.words, &second.words).is_some() || bytes::find(&second.words, &first.words).is_some() {
        return Err(row.why(b"choices", b"choice cues must not overlap"));
    }
    row.finish(d)?;
    Ok(Question { words, card_title, why, choices: [first, second], change })
}

fn choice(d: &Document, mut row: Record) -> Result<Choice, Refusal> {
    let words = row.text(d, b"words", 120)?;
    let policy = row.text(d, b"policy", 32)?;
    for &byte in &policy {
        if !byte.is_ascii_lowercase() && byte != b'-' {
            return Err(row.why(b"policy", b"expected a choice name with lowercase letters or dashes"));
        }
    }
    row.finish(d)?;
    Ok(Choice { words, policy })
}

fn files(d: &Document, row: &mut Record) -> Result<Box<[File]>, Refusal> {
    let rows = row.records(d, b"files", 1, 8)?;
    let mut files: List<File> = List::with_capacity(rows.len());
    for record in rows.into_boxed() {
        let file = file(d, record)?;
        for previous in &files {
            if previous.path == file.path {
                return Err(row.why(b"files", b"duplicate path"));
            }
        }
        files.push(file).expect("one value per admitted row");
    }
    Ok(files.into_boxed())
}

fn patch(d: &Document, row: &mut Record) -> Result<Patch, Refusal> {
    let files = files(d, row)?;
    let review_fix = if let Some(at) = row.take(d, b"review_fix") {
        let mut remedy = row.nested(d, at, b"review_fix")?;
        let before = remedy.text(d, b"before", 256)?;
        let after = remedy.text(d, b"after", 256)?;
        let approved = remedy.text(d, b"approved", 4096)?;
        let fix = fix(d, &mut remedy)?;
        remedy.finish(d)?;
        Some(ReviewFix { fix, before, after, approved })
    } else {
        None
    };
    let ci_fix = if let Some(at) = row.take(d, b"ci_fix") {
        let mut remedy = row.nested(d, at, b"ci_fix")?;
        let fix = fix(d, &mut remedy)?;
        remedy.finish(d)?;
        Some(fix)
    } else {
        None
    };
    Ok(Patch { files, review_fix, ci_fix })
}

fn fix(d: &Document, row: &mut Record) -> Result<Fix, Refusal> {
    let path = row.text(d, b"path", 256)?;
    let words = row.text(d, b"words", 4096)?;
    let files = files(d, row)?;
    Ok(Fix { path, words, files })
}

fn file(d: &Document, mut row: Record) -> Result<File, Refusal> {
    let path = row.text(d, b"path", 256)?;
    let content = row.text(d, b"content", 32_768)?;
    if !relative(&path) {
        return Err(row.why(b"path", b"expected a relative file path with no . or .. component"));
    }
    row.finish(d)?;
    Ok(File { path, content })
}

fn relative(mut path: &[u8]) -> bool {
    while let Some((part, tail)) = split_path(path) {
        if !component(part) {
            return false;
        }
        path = tail;
    }
    component(path)
}

fn split_path(path: &[u8]) -> Option<(&[u8], &[u8])> {
    let at = bytes::find(path, b"/")?;
    Some((path.get(..at)?, path.get(at.checked_add(1)?..)?))
}

fn component(part: &[u8]) -> bool {
    !part.is_empty() && part != b"." && part != b".." && !part.contains(&0)
}

#[expect(clippy::manual_find, reason = "step code searches the source without an iterator closure")]
fn find_piece<'a>(pieces: &'a [Piece], name: &[u8]) -> Option<&'a Piece> {
    for piece in pieces {
        if piece.name.as_ref() == name {
            return Some(piece);
        }
    }
    None
}

fn find<'a>(pieces: &'a [Piece], name: &[u8], row: &Record, field: &[u8]) -> Result<&'a Piece, Refusal> {
    find_piece(pieces, name).ok_or(row.why(field, b"names no piece of work"))
}

fn chat(d: &Document, row: &mut Record, pieces: &[Piece], toured: bool) -> Result<Chat, Refusal> {
    let request = row.text(d, b"request", 220)?;
    let say = row.optional(d, b"say", 4096)?;
    let offer = if let Some(work) = row.optional(d, b"offer", 32)? {
        let way = row.text(d, b"way", 32)?;
        let piece = find(pieces, &work, row, b"offer")?;
        if !arrival::fits(piece, &way) {
            return Err(row.why(b"way", b"way does not fit the piece of work"));
        }
        let rows = row.records(d, b"reads", 1, 4)?;
        let mut reads = List::with_capacity(rows.len());
        for mut row in rows.into_boxed() {
            let path = row.text(d, b"path", 256)?;
            let cue = row.text(d, b"cue", 256)?;
            row.finish(d)?;
            reads.push(Read { path, cue }).expect("one value per admitted row");
        }
        let reads = reads.into_boxed();
        if let Shape::Milestone(goals) = &piece.shape {
            let mut asks = false;
            for goal in goals {
                let Shape::Goal(goal) = &find(pieces, goal, row, b"offer")?.shape else {
                    return Err(row.why(b"offer", b"milestone member is not a goal"));
                };
                if let Route::Ask(_) = goal.route {
                    if asks {
                        return Err(row.why(b"offer", b"milestone chat can route one authored question"));
                    }
                    asks = true;
                }
            }
        }
        let landed = row.text(d, b"landed", 4096)?;
        Some(Offer { work, way, reads, landed })
    } else {
        if say.is_none() || toured {
            return Err(row.why(b"offer", b"expected an offer or a reply in words"));
        }
        None
    };
    Ok(Chat { request, say, offer, toured })
}

fn tour(d: &Document, mut row: Record, pieces: &[Piece]) -> Result<(Tour, Chat), Refusal> {
    let name = row.name(d)?;
    let title = titled(d, &mut row, 96)?;
    let length = row.text(d, b"length", 48)?;
    let chat = chat(d, &mut row, pieces, true)?;
    let way = chat.offer.as_ref().expect("a tour has an offer").way.clone();
    let rows = row.records(d, b"steps", 1, 9)?;
    let mut steps = List::with_capacity(rows.len());
    for row in rows.into_boxed() {
        steps.push(step(d, row)?).expect("one value per admitted row");
    }
    let steps = steps.into_boxed();
    row.finish(d)?;
    Ok((Tour { name, title, length, request: chat.request.clone(), steps, way }, chat))
}

fn step(d: &Document, mut row: Record) -> Result<TourStep, Refusal> {
    let title = titled(d, &mut row, 96)?;
    let words = row.text(d, b"words", 512)?;
    let points_at = if let Some(point) = row.optional(d, b"points_at", 32)? {
        Some(match point.as_ref() {
            b"offer" => TourPoint::Offer,
            b"chat-work" => TourPoint::ChatWork,
            b"work" => TourPoint::Work,
            b"need" => TourPoint::Need,
            b"failed-check" => TourPoint::FailedCheck,
            _ => return Err(row.why(b"points_at", b"unknown tour point")),
        })
    } else {
        None
    };
    let when = match row.text(d, b"when", 32)?.as_ref() {
        b"request" => TourWhen::Request,
        b"offer" => TourWhen::Offer,
        b"accepted" => TourWhen::Accepted,
        b"concurrent-goals" => TourWhen::ConcurrentGoals,
        b"ci-failed" => TourWhen::CiFailed,
        b"ci-passed-again" => TourWhen::CiPassedAgain,
        b"question" => TourWhen::Question,
        b"question-answered" => TourWhen::QuestionAnswered,
        b"landed" => TourWhen::Landed,
        b"milestone-ended" => TourWhen::MilestoneEnded,
        _ => return Err(row.why(b"when", b"unknown tour transition")),
    };
    let panel =
        if let Some(at) = row.take(d, b"panel") { Some(tour_panel(d, row.nested(d, at, b"panel")?)?) } else { None };
    row.finish(d)?;
    Ok(TourStep { title, words, points_at, when, panel })
}

fn tour_panel(d: &Document, mut row: Record) -> Result<TourPanel, Refusal> {
    let title = row.optional(d, b"title", 96)?;
    let words = row.text(d, b"words", 512)?;
    let waiting = row.optional(d, b"waiting", 256)?;
    let quote = row.optional(d, b"quote", 256)?;
    let look = tour_looks(d, &mut row, b"look")?;
    let waiting_look = tour_looks(d, &mut row, b"waiting_look")?;
    row.finish(d)?;
    Ok(TourPanel { title, words, waiting, quote, look, waiting_look })
}

fn tour_looks(d: &Document, row: &mut Record, field: &[u8]) -> Result<Box<[TourLook]>, Refusal> {
    let Some(at) = row.take(d, field) else { return Ok(Box::new([])) };
    let rows = row.records_at(d, at, field, 0, 3)?;
    let mut looks = List::with_capacity(rows.len());
    for mut row in rows.into_boxed() {
        let at = match row.text(d, b"at", 8)?.as_ref() {
            b"chat" => TourPlace::Chat,
            b"work" => TourPlace::Work,
            b"home" => TourPlace::Home,
            b"terminal" => TourPlace::Terminal,
            _ => return Err(row.why(b"at", b"unknown tour place")),
        };
        let words = row.text(d, b"words", 96)?;
        let label = row.optional(d, b"label", 96)?;
        row.finish(d)?;
        looks.push(TourLook { at, words, label }).expect("one look per admitted row");
    }
    Ok(looks.into_boxed())
}
