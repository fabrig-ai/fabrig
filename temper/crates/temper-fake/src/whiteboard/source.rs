//! Admit authored facts and bind names to the prelude's typed receipts.
use crate::{Refusal, read as input};
use alloc::boxed::Box;
use jig_protocol_config::{Path, read::Object};
use skein_json::{Document, Kind};
use skein_lib::{List, bytes};
use temper_engine_domain_forge_vocabulary::playground_story::{
    Act, Arrival, Name, Story, Tour, TourPoint, TourStep, TourWhen, Triaged,
};

pub(super) type Text = Box<[u8]>;

pub(super) struct Source {
    pub story: Story,
    pub seed: Seed,
    pub pieces: Box<[Piece]>,
    pub chats: Box<[Chat]>,
    pub triager: Triager,
    pub status: Text,
    pub status_comments_complete: Text,
    pub otherwise: Text,
    pub tour_pace: u32,
}

#[derive(Debug)]
pub(super) struct Seed {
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
    pub name: Name,
    pub words: Text,
    pub start: Name,
    pub read_issue: Text,
    pub now: Text,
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

    fn records(&mut self, d: &Document, field: &[u8], min: u32, max: u32) -> Result<List<Record>, Refusal> {
        let at = self.required(d, field)?;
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
    let status = root.text(d, b"status", 4096)?;
    let status_comments_complete = root.text(d, b"status_comments_complete", 4096)?;
    let otherwise = root.text(d, b"otherwise", 4096)?;
    let rows = root.records(d, b"work", 1, 32)?;
    let mut pieces = List::with_capacity(rows.len());
    for row in rows.into_boxed() {
        let item = piece(d, row)?;
        if find_piece(pieces.as_slice(), &item.name).is_some() {
            return Err(root.why(b"work", b"duplicate piece name"));
        }
        pieces.push(item).expect("one value per admitted row");
    }
    let pieces = pieces.into_boxed();
    let (prelude, mut chats, triager, bindings) = prelude(d, &mut root, &pieces)?;
    let arrival_at = root.required(d, b"arrival")?;
    let arrival = arrival(d, root.nested(d, arrival_at, b"arrival")?, &triager, &pieces, bindings.as_slice())?;
    let rows = root.records(d, b"tours", 1, 2)?;
    let mut tours: List<Tour> = List::with_capacity(rows.len());
    for row in rows.into_boxed() {
        let (tour, chat) = tour(d, row, &pieces)?;
        for prior in &tours {
            if prior.name == tour.name {
                return Err(root.why(b"tours", b"duplicate tour name"));
            }
        }
        chats.push((tour.name.clone(), chat)).expect("one value per admitted row");
        tours.push(tour).expect("one value per admitted row");
    }
    let mut scripts: List<Chat> = List::with_capacity(chats.len());
    for (_, chat) in chats.into_boxed() {
        for prior in &scripts {
            if prior.request == chat.request {
                return Err(root.why(b"tours", b"duplicate chat request"));
            }
        }
        scripts.push(chat).expect("one value per admitted row");
    }
    root.finish(d)?;
    let story = Story { project, owner, name, landing, prelude, arrival, tours: tours.into_boxed() };
    Ok(Source {
        story,
        seed: Seed { document, tree, issues, ci },
        pieces,
        chats: scripts.into_boxed(),
        triager,
        status,
        status_comments_complete,
        otherwise,
        tour_pace,
    })
}

type NamedChats = List<(Name, Chat)>;
type Prelude = (Box<[Act]>, NamedChats, Triager, List<Binding>);

fn prelude(d: &Document, root: &mut Record, pieces: &[Piece]) -> Result<Prelude, Refusal> {
    let mut chats: NamedChats = List::with_capacity(24);
    let mut triager = None;
    let mut bindings = List::with_capacity(64);
    let rows = root.records(d, b"prelude", 1, 16)?;
    let mut prelude = List::with_capacity(rows.len());
    for row in rows.into_boxed() {
        let (act, binding) = act(d, row, pieces, chats.as_slice(), bindings.as_slice(), &mut triager)?;
        if let (Act::Chat { name, .. }, Some(chat)) = (&act, binding) {
            chats.push((name.clone(), chat)).expect("one value per admitted row");
        }
        bind(&act, pieces, &mut bindings)?;
        prelude.push(act).expect("one value per admitted row");
    }
    let Some(triager) = triager else {
        return Err(root.why(b"prelude", b"missing Triager act"));
    };
    Ok((prelude.into_boxed(), chats, triager, bindings))
}

fn piece(d: &Document, mut row: Record) -> Result<Piece, Refusal> {
    let name = row.text(d, b"name", 32)?;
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
    row.finish(d)?;
    Ok(Piece { name, title, words, after, shape })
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
    Ok(Question { words, why, choices: [first, second], change })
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Receipt {
    Chat,
    Work,
    Goal,
    Land,
    Milestone,
    Triager,
}

type Binding = (Name, Receipt);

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

fn receipt(way: &[u8], piece: &Piece, row: &Record) -> Result<Receipt, Refusal> {
    match (&piece.shape, way) {
        (Shape::Patch(_), b"land") => Ok(Receipt::Land),
        (Shape::Patch(_), b"change") => Ok(Receipt::Work),
        (Shape::Goal(_), b"goal") => Ok(Receipt::Goal),
        (Shape::Milestone(_), b"milestone") => Ok(Receipt::Milestone),
        (Shape::Patch(_) | Shape::Goal(_) | Shape::Milestone(_), _) => {
            Err(row.why(b"way", b"way does not fit the piece of work"))
        }
    }
}

fn accept(
    d: &Document,
    row: &mut Record,
    wanted: Name,
    pieces: &[Piece],
    chats: &[(Name, Chat)],
) -> Result<Act, Refusal> {
    let chat = row.text(d, b"chat", 32)?;
    let mut offered = None;
    for (name, opened) in chats {
        if *name == chat {
            offered = opened.offer.as_ref();
        }
    }
    let Some(offer) = offered else {
        return Err(row.why(b"chat", b"expected an earlier chat with an offer"));
    };
    if wanted != offer.work {
        return Err(row.why(b"accept", b"must name the work offered by the chat"));
    }
    let goals = match &find(pieces, &wanted, row, b"accept")?.shape {
        Shape::Milestone(goals) => goals.clone(),
        Shape::Goal(_) | Shape::Patch(_) => Box::new([]),
    };
    Ok(Act::Accept { name: wanted, chat, way: offer.way.clone(), goals })
}

fn act(
    d: &Document,
    mut row: Record,
    pieces: &[Piece],
    chats: &[(Name, Chat)],
    bindings: &[Binding],
    triager: &mut Option<Triager>,
) -> Result<(Act, Option<Chat>), Refusal> {
    let (act, chat) = if let Some(at) = row.take(d, b"await") {
        let landed = row.names_at(d, at, b"await")?;
        require_landable(bindings, &landed, &row, b"await")?;
        (Act::Await { landed }, None)
    } else if let Some(at) = row.take(d, b"accept") {
        let wanted = row.nonempty(d, at, b"accept", 32)?;
        (accept(d, &mut row, wanted, pieces, chats)?, None)
    } else if let Some(at) = row.take(d, b"work") {
        let name = row.nonempty(d, at, b"work", 32)?;
        let piece = find(pieces, &name, &row, b"work")?;
        let way = row.text(d, b"way", 32)?;
        if ![Receipt::Goal, Receipt::Work].contains(&receipt(&way, piece, &row)?) {
            return Err(row.why(b"way", b"this way needs a copy offer"));
        }
        for after in &piece.after {
            require_binding(bindings, after, &[Receipt::Work, Receipt::Goal, Receipt::Land], &row, b"work")?;
        }
        (Act::Work { name, way, words: words(&piece.title, &piece.words), after: piece.after.clone() }, None)
    } else if let Some(at) = row.take(d, b"triager") {
        let name = row.nonempty(d, at, b"triager", 32)?;
        if triager.is_some() {
            return Err(row.why(b"triager", b"only one project Triager"));
        }
        let words = row.text(d, b"words", 120)?;
        let start = row.text(d, b"start", 32)?;
        let Shape::Patch(_) = find(pieces, &start, &row, b"start")?.shape else {
            return Err(row.why(b"start", b"must name a change"));
        };
        *triager = Some(Triager {
            name: name.clone(),
            words: words.clone(),
            start,
            read_issue: row.text(d, b"read_issue", 256)?,
            now: row.text(d, b"now", 4096)?,
            again: row.text(d, b"again", 4096)?,
        });
        (Act::Triager { name, words }, None)
    } else {
        let name = row.text(d, b"chat", 32)?;
        let ask_temper = row.flag(d, b"ask_temper")?;
        let chat = chat(d, &mut row, pieces, false)?;
        if ask_temper == chat.offer.is_some() {
            return Err(row.why(b"chat", b"Ask temper replies in words; a copy chat offers work"));
        }
        (Act::Chat { name, words: chat.request.clone(), ask_temper }, Some(chat))
    };
    row.finish(d)?;
    Ok((act, chat))
}

fn bind(act: &Act, pieces: &[Piece], bindings: &mut List<Binding>) -> Result<(), Refusal> {
    let p = Path::root().member(b"prelude");
    let (name, receipt) = match act {
        Act::Await { .. } => return Ok(()),
        Act::Chat { name, .. } => (name, Receipt::Chat),
        Act::Triager { name, .. } => (name, Receipt::Triager),
        Act::Accept { name, way, .. } if way.as_ref() == b"land" => (name, Receipt::Land),
        Act::Accept { name, way, .. } if way.as_ref() == b"milestone" => (name, Receipt::Milestone),
        Act::Work { name, way, .. } | Act::Accept { name, way, .. } if way.as_ref() == b"goal" => (name, Receipt::Goal),
        Act::Work { name, .. } | Act::Accept { name, .. } => (name, Receipt::Work),
    };
    add_binding(bindings, name, receipt, &p)?;
    let Act::Accept { goals, .. } = act else { return Ok(()) };
    for goal in goals {
        let Some(Piece { shape: Shape::Goal(_), .. }) = find_piece(pieces, goal) else {
            return Err(input::why(&p, b"milestone names work that is not a goal"));
        };
        add_binding(bindings, goal, Receipt::Goal, &p)?;
    }
    Ok(())
}

fn add_binding(bindings: &mut List<Binding>, name: &[u8], receipt: Receipt, path: &Path) -> Result<(), Refusal> {
    for (known, _) in &*bindings {
        if known.as_ref() == name {
            return Err(input::why(path, b"two receipts bind the same name"));
        }
    }
    if bindings.push((name.into(), receipt)).is_err() {
        return Err(input::why(path, b"too many receipt bindings"));
    }
    Ok(())
}

fn require_binding(
    bindings: &[Binding],
    name: &[u8],
    receipts: &[Receipt],
    row: &Record,
    field: &[u8],
) -> Result<(), Refusal> {
    for (known, receipt) in bindings {
        if known.as_ref() == name && receipts.contains(receipt) {
            return Ok(());
        }
    }
    Err(row.why(field, b"name does not bind to a receipt of that kind"))
}

fn require_landable(bindings: &[Binding], names: &[Name], row: &Record, field: &[u8]) -> Result<(), Refusal> {
    for name in names {
        require_binding(bindings, name, &[Receipt::Goal, Receipt::Work, Receipt::Land], row, field)?;
    }
    Ok(())
}

fn arrival(
    d: &Document,
    mut row: Record,
    role: &Triager,
    pieces: &[Piece],
    bindings: &[Binding],
) -> Result<Arrival, Refusal> {
    let landed = row.names(d, b"landed")?;
    let question = row.optional(d, b"question", 32)?;
    let triager = row.optional(d, b"triager", 32)?;
    let landing = row.optional(d, b"landing", 32)?;
    let checking = if let Some(work) = row.optional(d, b"checking", 32)? {
        if work != role.start {
            return Err(row.why(b"checking", b"must name the change the Triager starts"));
        }
        Some(Triaged { role: role.name.clone(), title: find(pieces, &work, &row, b"checking")?.title.clone() })
    } else {
        None
    };
    require_landable(bindings, &landed, &row, b"landed")?;
    if let Some(goal) = &question {
        require_binding(bindings, goal, &[Receipt::Goal], &row, b"question")?;
        let Shape::Goal(Goal { route: Route::Ask(_), .. }) = &find(pieces, goal, &row, b"question")?.shape else {
            return Err(row.why(b"question", b"must name a goal with a question"));
        };
    }
    if let Some(role) = &triager {
        require_binding(bindings, role, &[Receipt::Triager], &row, b"triager")?;
    }
    if let Some(work) = &landing {
        require_binding(bindings, work, &[Receipt::Land], &row, b"landing")?;
    }
    let brief = row.flag(d, b"brief")?;
    row.finish(d)?;
    Ok(Arrival { landed, question, triager, checking, landing, brief })
}

fn chat(d: &Document, row: &mut Record, pieces: &[Piece], toured: bool) -> Result<Chat, Refusal> {
    let request = row.text(d, b"request", 220)?;
    let say = row.optional(d, b"say", 4096)?;
    let offer = if let Some(work) = row.optional(d, b"offer", 32)? {
        let way = row.text(d, b"way", 32)?;
        receipt(&way, find(pieces, &work, row, b"offer")?, row)?;
        let rows = row.records(d, b"reads", 1, 4)?;
        let mut reads = List::with_capacity(rows.len());
        for mut row in rows.into_boxed() {
            let path = row.text(d, b"path", 256)?;
            let cue = row.text(d, b"cue", 256)?;
            row.finish(d)?;
            reads.push(Read { path, cue }).expect("one value per admitted row");
        }
        let reads = reads.into_boxed();
        if let Shape::Milestone(goals) = &find(pieces, &work, row, b"offer")?.shape {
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
    let name = row.text(d, b"name", 32)?;
    let title = titled(d, &mut row, 96)?;
    let length = row.text(d, b"length", 48)?;
    let chat = chat(d, &mut row, pieces, true)?;
    let way = chat.offer.as_ref().expect("a tour has an offer").way.clone();
    let rows = row.records(d, b"steps", 1, 8)?;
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
        b"landed" => TourWhen::Landed,
        b"milestone-ended" => TourWhen::MilestoneEnded,
        _ => return Err(row.why(b"when", b"unknown tour transition")),
    };
    row.finish(d)?;
    Ok(TourStep { title, words, points_at, when })
}
