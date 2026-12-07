//! Expand stock chat, goal, change, review, repair, standing and status turns
//! (temper/docs/design/protocol/setup/playground.md, 4–5).
use super::source::{
    self, Build, Chat, File, Fix, Goal, Patch, Piece, Question, ReviewFix, Route, Shape, Source, Text,
};
use crate::{Refusal, read};
use alloc::boxed::Box;
use jig_protocol_config::Path;
use skein_json::writer::Encoder;
use skein_lib::{Decimal, List};

// Taken only from the enclosing run's system brief.
const TASK: Take = Take::system(b"task", b"[This task: ", b",");
const PROJECT: Take = Take::system(b"project", b", in project ", b"]");
const REQUESTER: Take = Take::system(b"requester", b"[Requested by task ", b"]");
const HEAD: Take = Take::system(b"head", b"\nHead: ", b"\n");
const CREDIT: Take = Take::conversation(b"question", b", question ", b" answerer task ");
const ASKER: Take = Take::conversation(b"asker", b"Question from task ", b" (passed from task ");
const OFFER: Take = Take::conversation(b"offer", b"offer ", b", way `");
const NOW: Take = Take::conversation(b"now", b"Note ", b" revision ");
const REVISION: Take = Take::conversation(b"revision", b" revision ", b": now\n");

pub(super) const REVIEW_TITLE: &[u8] = b"Its pull request's title, supporting evidence: ";
const PULL: Take = Take::system(b"pull", b"\nPull request: #", b"\n");
const GOALS_PATH: &[u8] = b"/documents/goals.md";
const POLICY: Take = Take::system(b"policy", b"\nChosen policy: ", b"\n");
const DELEGATED: &[u8] = b"Delegated tasks: ";
const NOTE_WRITTEN: &[u8] = b" written \xc2\xb7 ";
pub(super) const TURNS: u32 = 16;

pub(super) fn expand(source: &Source) -> Result<Text, Refusal> {
    let mut cued = List::with_capacity(crate::llm::SCRIPT_COUNT);
    let mut asked = List::with_capacity(crate::llm::SCRIPT_COUNT);
    for reply in &source.ask_temper {
        let mut script = Script::new(&reply.request, false);
        script.counted(Turn::say(&reply.say));
        keep(&mut asked, script)?;
    }
    for chat in &source.chats {
        keep(&mut cued, expand_chat(source, chat)?)?;
        if chat.toured {
            // Same play when the request is in the first user message instead of Task.
            let mut as_request = expand_chat(source, chat)?;
            as_request.cue.clone_from(&chat.request);
            keep(&mut asked, as_request)?;
        }
    }
    for piece in &source.pieces {
        let toured = toured(source, piece);
        match &piece.shape {
            Shape::Milestone(_) => {}
            Shape::Patch(patch) => {
                // The land way has no implementer of its own.
                if !handed(source, piece) {
                    keep(&mut cued, implement(&piece.title, &piece.words, &patch.files, toured, None))?;
                }
                fixes(&mut cued, &piece.title, patch, toured)?;
            }
            Shape::Goal(goal) => {
                keep(&mut cued, goal_script(piece, goal, toured))?;
                let (build, policy) = match &goal.route {
                    Route::Build(build) => (build, None),
                    Route::Ask(question) => (&question.change, Some(POLICY)),
                };
                build_script(&mut cued, build, toured, policy)?;
            }
        }
    }
    // Specific review subjects precede the common receipt prefix at the same
    // byte. The brief's named head is still read before returning any verdict.
    keep(&mut cued, ordinary_review(&source.review_approval))?;
    keep(&mut cued, triager(source))?;
    // A completed milestone is listed before the open findings in the ordinary brief.
    keep(&mut cued, status(b"\n- Comments on boards: complete at ", &source.status_comments_complete))?;
    keep(
        &mut cued,
        status(b"\nOpen findings: ", &source.arrival.brief.as_ref().expect("Whiteboard has a brief").points),
    )?;
    let mut measure = Encoder::measure(&super::LIMITS);
    write_scripts(source, cued.as_slice(), asked.as_slice(), &mut measure);
    let mut out = Encoder::write(super::measured(measure)?, &super::LIMITS);
    write_scripts(source, cued.as_slice(), asked.as_slice(), &mut out);
    Ok(out.finish())
}

fn write_scripts(source: &Source, cued: &[Script], asked: &[Script], out: &mut Encoder) {
    out.object_start();
    for (key, scripts) in [(b"cued".as_slice(), cued), (b"asked", asked)] {
        out.key(key);
        out.array_start();
        for script in scripts {
            script.write(source, out);
        }
        out.array_end();
    }
    out.key(b"otherwise");
    out.array_start();
    Turn::say(&source.otherwise).write(out);
    out.array_end();
    out.object_end();
}

fn keep(scripts: &mut List<Script>, script: Script) -> Result<(), Refusal> {
    if scripts.push(script).is_err() {
        return Err(read::why(&Path::root(), b"screenplay expands past the script bound"));
    }
    Ok(())
}

fn handed(source: &Source, piece: &Piece) -> bool {
    for chat in &source.chats {
        if let Some(offer) = &chat.offer
            && offer.work == piece.name
            && offer.way.as_ref() == b"land"
        {
            return true;
        }
    }
    false
}

fn toured(source: &Source, piece: &Piece) -> bool {
    for chat in &source.chats {
        if !chat.toured {
            continue;
        }
        let offer = chat.offer.as_ref().expect("tour offers work");
        let offered = source.piece(&offer.work);
        if offered.name == piece.name {
            return true;
        }
        if let Shape::Milestone(goals) = &offered.shape
            && goals.contains(&piece.name)
        {
            return true;
        }
    }
    false
}

pub(super) fn task_cue(title: &[u8]) -> Text {
    // Stock work briefs put the complete words immediately after the heading.
    read::joined(&[b"## Task\n\n", title, b"\n"])
}

fn expand_chat(source: &Source, chat: &Chat) -> Result<Script, Refusal> {
    let cue = task_cue(&chat.request);
    let mut script = Script::new(&cue, chat.toured);
    let Some(offer) = &chat.offer else {
        script.add(b"", Turn::say(chat.say.as_deref().expect("words-only chat")));
        return Ok(script);
    };
    let piece = source.piece(&offer.work);
    if let Shape::Milestone(goals) = &piece.shape {
        card_replies(source, goals, &mut script);
        script.add(b"Result from task ", Turn::say(&offer.landed));
    } else {
        script.add(b"Your work landed: task ", Turn::say(&offer.landed));
    }
    if offer.way.as_ref() == b"land" {
        // A person's handed land speaks through the copy's own topic.
        script.add(b" landed at ", Turn::say(&offer.landed));
    }
    let offered = read::joined(&[b", way `", &offer.way, b"`"]);
    script.add(&offered, Turn::spoken(b"Offer {{offer}} is ready to accept here.", wait()).taking(&[OFFER]));
    let delivery = call(
        b"deliver",
        obj(Box::new([(
            b"fields",
            obj(Box::new([(b"way", s(&offer.way)), (b"title", s(&piece.title)), (b"body", s(&piece.words))])),
        )])),
    );
    let deliver =
        if let Some(say) = &chat.say { Turn::spoken(say, delivery) } else { Turn::tools(Box::new([delivery])) };
    let mut after = match &piece.shape {
        Shape::Milestone(goals) => {
            script.add(b"file created", deliver);
            script.add(b"file written", delivery_turn(piece, &offer.way));
            Turn::tools(Box::new([write_file(GOALS_PATH, &goal_document(source, goals)?)]))
        }
        Shape::Patch(patch) if offer.way.as_ref() == b"land" => {
            script.add(b"file created", deliver);
            script.add(b"file written", delivery_turn(piece, &offer.way));
            writes(&patch.files)
        }
        Shape::Patch(_) | Shape::Goal(_) => deliver,
    };
    for read in offer.reads.iter().rev() {
        script.add(&read.cue, after);
        after = Turn::tools(Box::new([read_file(&read.path)]));
    }
    script.add(b"", after);
    Ok(script)
}

fn card_replies(source: &Source, goals: &[Text], script: &mut Script) {
    for name in goals {
        if let Shape::Goal(goal) = &source.piece(name).shape
            && let Route::Ask(question) = &goal.route
        {
            // Match the choice at the start of the result's body, not in the original
            // question's Choice lines. These rules precede the milestone's own result.
            for choice in &question.choices {
                script.add(&read::joined(&[b":\n", &choice.words]), answer_question(&choice.words));
            }
            script.add(
                &question.words,
                Turn::call(b"read_task", obj(Box::new([(b"task", s(b"{{#asker}}"))]))).taking(&[ASKER]),
            );
            script.add(b" answerer task ", decide(question, true));
            script.add(
                b"Your question waits for your person as task ",
                Turn::spoken(b"Your choice is waiting on Needs you.", wait()),
            );
            script.add(b"Message ", Turn::tools(Box::new([wait()])));
        }
    }
}

fn answer_question(choice: &[u8]) -> Turn {
    Turn::call(
        b"message",
        obj(Box::new([
            (b"target", s(b"{{#asker}}")),
            (b"form", s(b"answer")),
            (b"question", s(b"{{#question}}")),
            (b"words", s(&read::joined(&[choice, b"\n\nUse that policy in the change for this goal."]))),
        ])),
    )
    .taking(&[ASKER, CREDIT])
}

fn delivery_turn(piece: &Piece, way: &[u8]) -> Turn {
    Turn::call(
        b"deliver",
        obj(Box::new([(
            b"fields",
            obj(Box::new([(b"way", s(way)), (b"title", s(&piece.title)), (b"body", s(&piece.words))])),
        )])),
    )
}

fn goal_document(source: &Source, goals: &[Text]) -> Result<Text, Refusal> {
    let path = Path::root().member(b"work").member(b"goals");
    let mut measure = skein_lib::Writer::measure(16_384);
    goal_lines(source, goals, &path, &mut measure)?;
    let mut out = skein_lib::Writer::new(measure.written());
    goal_lines(source, goals, &path, &mut out)?;
    let text = out.finish();
    match temper_protocol_ways::goals::read(&text) {
        Ok(_) => Ok(text),
        Err(_) => Err(read::why(&path, b"invalid goals document")),
    }
}

fn goal_lines(source: &Source, goals: &[Text], path: &Path, out: &mut skein_lib::Writer) -> Result<(), Refusal> {
    let long = read::why(path, b"milestone goals document past its byte bound");
    out.put(b"# Goals\n\n").expect("fixed heading");
    for name in goals {
        let piece = source.piece(name);
        let Shape::Goal(goal) = &piece.shape else {
            return Err(read::why(path, b"expected a goal"));
        };
        let Some(budget @ 1..) = goal.budget else {
            return Err(read::why(path, b"goal needs a positive budget"));
        };
        let budget = Decimal::of(budget);
        for part in [b"## ".as_slice(), name, b": ", &piece.title, b"\nBudget: ", budget.as_bytes(), b"\n"] {
            if out.put(part).is_err() {
                return Err(long);
            }
        }
        for (i, after) in piece.after.iter().enumerate() {
            if out.put(if i == 0 { b"After: " } else { b", " }).is_err() || out.put(after).is_err() {
                return Err(long);
            }
        }
        let gap: &[u8] = if piece.after.is_empty() { b"\n" } else { b"\n\n" };
        for part in [gap, &piece.words, b"\n\n"] {
            if out.put(part).is_err() {
                return Err(long);
            }
        }
    }
    Ok(())
}

fn goal_script(piece: &Piece, goal: &Goal, toured: bool) -> Script {
    let mut script = Script::new(&task_cue(&piece.title), toured);
    script.add(DELEGATED, report_note(&goal.report));
    script.add(NOTE_WRITTEN, Turn::tools(Box::new([wait()])));
    // A real delegated landing supplies the result; an unrelated wake does not
    // take either answer branch. The early note also serves a closer that ends
    // the goal as soon as the change is no longer live.
    script.add(b"Result from task ", report(&goal.report));
    match &goal.route {
        Route::Build(build) => script.add(b"", goal_start(build, None)),
        Route::Ask(question) => {
            // The chosen policy is in the delegated spec. Record the answer
            // when the next run sees the unread-message reminder, not ask again.
            const HEARD: Take = Take::conversation(b"heard", b"You heard message ", b" and left it:");
            script.add(
                b"You heard message ",
                Turn::tools(Box::new([
                    call(b"mark_read", obj(Box::new([(b"messages", array(Box::new([s(b"{{#heard}}")])))]))),
                    wait(),
                ]))
                .taking(&[HEARD]),
            );
            script.add(b". Ask your requester with message", ask(question));
            script.add(b" reads no questions, so it went to ", Turn::tools(Box::new([wait()])));
            script.add(b"Message ", Turn::tools(Box::new([wait()])));
            for choice in &question.choices {
                script.add(&choice.words, goal_start(&question.change, Some(&choice.policy)));
            }
            script.add(b"", decide(question, false));
        }
    }
    script
}

fn goal_start(build: &Build, policy: Option<&[u8]>) -> Turn {
    let brief = match policy {
        Some(policy) => read::joined(&[&build.title, b"\n", &build.words, b"\nChosen policy: ", policy, b"\n"]),
        None => source::words(&build.title, &build.words),
    };
    Turn::call(b"start", obj(Box::new([(b"recipe", s(b"change")), (b"words", s(&brief)), (b"questions", s(b"up"))])))
}

fn decide(question: &Question, holding: bool) -> Turn {
    let [first, second] = &question.choices;
    let mut fields = List::with_capacity(6);
    for field in [
        (b"question".as_slice(), s(if holding { &question.card_title } else { &question.words })),
        (b"why", s(&question.why)),
        (b"options", array(Box::new([s(&first.words), s(&second.words)]))),
        (b"took", Json::Number(0)),
        (b"kind", s(b"implementation")),
    ] {
        fields.push(field).expect("bounded decision");
    }
    if holding {
        fields.push((b"answers", s(b"{{#question}}"))).expect("one held question");
    }
    let turn = Turn::call(b"decided", Json::Object(fields.into_boxed()));
    if holding { turn.taking(&[CREDIT]) } else { turn }
}

fn ask(question: &Question) -> Turn {
    let [first, second] = &question.choices;
    let words = read::joined(&[&question.words, b"\nChoice: ", &first.words, b"\nChoice: ", &second.words]);
    Turn::call(
        b"message",
        obj(Box::new([(b"target", s(b"{{#requester}}")), (b"form", s(b"question")), (b"words", s(&words))])),
    )
    .taking(&[REQUESTER])
}

fn report_note(report: &[u8]) -> Turn {
    let description = read::joined(&[b"report: ", report]);
    Turn::call(b"note", obj(Box::new([(b"scope", scope()), (b"description", s(&description)), (b"body", s(report))])))
        .taking(&[TASK, PROJECT])
}

fn scope() -> Json {
    obj(Box::new([(b"kind", s(b"goal")), (b"project", s(b"{{#project}}")), (b"goal", s(b"{{#task}}"))]))
}

fn headline(words: &[u8]) -> &[u8] {
    let at = skein_lib::bytes::find(words, b"\n").unwrap_or(words.len());
    words.get(..at).expect("first line in words")
}

fn now_detail(words: &[u8]) -> &[u8] {
    words.strip_prefix(headline(words)).expect("words start with headline").strip_prefix(b"\n").unwrap_or(b"")
}

fn triager(source: &Source) -> Script {
    // Standing runs pass the Task section in the opening message.
    const ROLE_TASK: Take = Take::conversation(b"task", b"[This task: ", b",");
    const ROLE_PROJECT: Take = Take::conversation(b"project", b", in project ", b"]");
    let role = &source.triager;
    let change = source.piece(&role.start);
    let standing = source.arrival.triager.as_ref().expect("Whiteboard has a Triager");
    let mut script = Script::new(&task_cue(&standing.words), false);
    let revise = Turn::call(
        b"note",
        obj(Box::new([
            (b"scope", scope()),
            (b"description", s(b"now")),
            (b"headline", s(headline(&role.again))),
            (b"body", s(now_detail(&role.again))),
            (b"name", s(b"{{#now}}")),
            (b"recalled", s(b"{{#revision}}")),
        ])),
    )
    .taking(&[ROLE_TASK, ROLE_PROJECT, NOW, REVISION]);
    let initial = Turn::call(
        b"note",
        obj(Box::new([
            (b"scope", scope()),
            (b"description", s(b"now")),
            (b"headline", s(headline(&standing.now))),
            (b"body", s(now_detail(&standing.now))),
        ])),
    )
    .taking(&[ROLE_TASK, ROLE_PROJECT]);
    // A recall receipt puts the headline directly below the description.
    // The brief's NotesIndex only lists `N rR: now`, without the body.
    // If both reads come back together, the Now hit outranks #12.
    let recalled = read::joined(&[b": now\n", headline(&standing.now)]);
    let recalled_again = read::joined(&[b": now\n", headline(&role.again)]);
    let revision_turn = script.turns.len();
    script.add(&recalled, revise);
    if recalled_again != recalled {
        script.inputs.push((recalled_again, revision_turn)).expect("the revised Now shares its revision turn");
    }
    script.add(DELEGATED, initial);
    script.add(NOTE_WRITTEN, Turn::tools(Box::new([wait()])));
    script.add(
        &role.read_issue,
        Turn::call(
            b"start",
            obj(Box::new([(b"way", s(b"change")), (b"words", s(&source::words(&change.title, &change.words)))])),
        ),
    );
    script.add(
        b"",
        Turn::tools(Box::new([
            call(
                b"recall",
                obj(Box::new([
                    (b"kind", s(b"search")),
                    (b"scopes", array(Box::new([scope()]))),
                    (b"query", s(b"now")),
                ])),
            ),
            call(b"read_issues", obj(Box::new([(b"what", s(b"items")), (b"item_kind", s(b"issue"))]))),
        ]))
        .taking(&[ROLE_TASK, ROLE_PROJECT]),
    );
    script
}

fn status(cue: &[u8], words: &[u8]) -> Script {
    let mut script = Script::new(cue, false);
    script.counted(report(words));
    script
}

fn build_script(scripts: &mut List<Script>, build: &Build, toured: bool, policy: Option<Take>) -> Result<(), Refusal> {
    keep(scripts, implement(&build.title, &build.words, &build.patch.files, toured, policy))?;
    fixes(scripts, &build.title, &build.patch, toured)
}

fn implement(title: &[u8], words: &[u8], files: &[File], toured: bool, policy: Option<Take>) -> Script {
    let mut script = Script::new(&task_cue(title), toured);
    // Smith requires a read before replacing a file already in the checkout.
    script.counted(reads(files, None));
    let patch = writes(files);
    script.counted(match policy {
        Some(take) => patch.taking(&[take]),
        None => patch,
    });
    script.counted(change(title, words));
    script
}

fn fixes(scripts: &mut List<Script>, title: &[u8], patch: &Patch, toured: bool) -> Result<(), Refusal> {
    if let Some(review) = &patch.review_fix {
        keep(scripts, reviewer(&read::joined(&[REVIEW_TITLE, title]), review, toured))?;
        let mut repair = Script::new(b"## Task\n\nRepair gate ", toured);
        repair.add(b"file written", change(title, &review.fix.words));
        repair.add(&review.before, writes(&review.fix.files));
        repair.add(b"", reads(&review.fix.files, None));
        keep(scripts, repair)?;
    }
    if let Some(fix) = &patch.ci_fix {
        keep(scripts, ci_repair(title, fix, toured))?;
    }
    Ok(())
}

fn ci_repair(title: &[u8], fix: &Fix, toured: bool) -> Script {
    // The marker fails on the goal's change before the closer lands the goal.
    let mut repair = Script::new(b"## Task\n\nRepair CI at ", toured);
    repair.add(b"file written", change(title, &fix.words));
    repair.add(b"file created", change(title, &fix.words));
    repair.add(b"removed", writes(&fix.files));
    repair.add(b"1: fail\n", Turn::call(b"remove", obj(Box::new([(b"path", s(&fix.path))]))));
    repair.add(b"", reads(&fix.files, Some(&fix.path)));
    repair
}

fn ordinary_review(approval: &[u8]) -> Script {
    let mut script = Script::new(REVIEW_TITLE, false);
    script.add(b"\n->\n", verdict(b"1", approval));
    script.add(
        b"",
        Turn::call(
            b"read_issues",
            obj(Box::new([(b"what", s(b"pull_files")), (b"number", s(b"{{#pull}}")), (b"commit", s(b"{{head}}"))])),
        )
        .taking(&[PULL, HEAD]),
    );
    script
}

fn reviewer(cue: &[u8], fix: &ReviewFix, toured: bool) -> Script {
    let mut script = Script::new(cue, toured);
    script.add(&fix.before, verdict(b"2", &fix.fix.words));
    script.add(&fix.after, verdict(b"1", &fix.approved));
    script.add(
        b"",
        Turn::call(
            b"read_forge",
            obj(Box::new([(b"what", s(b"file")), (b"path", s(&fix.fix.path)), (b"commit", s(b"{{head}}"))])),
        )
        .taking(&[HEAD]),
    );
    script
}

fn report(words: &[u8]) -> Turn {
    Turn::call(b"finish", obj(Box::new([(b"form", s(b"report")), (b"text", s(words)), (b"fields", obj(Box::new([])))])))
}

fn verdict(label: &[u8], words: &[u8]) -> Turn {
    Turn::call(
        b"finish",
        obj(Box::new([
            (b"form", s(b"verdict")),
            (b"label", s(label)),
            (b"text", s(words)),
            (b"fields", obj(Box::new([]))),
            (b"items", array(Box::new([]))),
        ])),
    )
}

fn change(title: &[u8], words: &[u8]) -> Turn {
    Turn::call(
        b"finish",
        obj(Box::new([
            (b"form", s(b"change")),
            (b"fields", obj(Box::new([(b"title", s(title)), (b"body", s(words))]))),
        ])),
    )
}

fn wait() -> Json {
    call(b"wait", obj(Box::new([])))
}
fn read_file(path: &[u8]) -> Json {
    call(b"read", obj(Box::new([(b"path", s(path))])))
}
fn write_file(path: &[u8], text: &[u8]) -> Json {
    call(b"write", obj(Box::new([(b"path", s(path)), (b"content", s(text))])))
}
fn reads(files: &[File], extra: Option<&[u8]>) -> Turn {
    let mut lines = List::with_capacity(
        u32::try_from(files.len()).expect("bounded files").saturating_add(u32::from(extra.is_some())),
    );
    if let Some(path) = extra {
        lines.push(read_file(path)).expect("reserved extra read");
    }
    for file in files {
        lines.push(read_file(&file.path)).expect("one line per file");
    }
    Turn { lines: lines.into_boxed(), tools: true, takes: Box::new([]) }
}
fn writes(files: &[File]) -> Turn {
    let mut lines = List::with_capacity(u32::try_from(files.len()).expect("bounded files"));
    for file in files {
        lines.push(write_file(&file.path, &file.content)).expect("one line per file");
    }
    Turn { lines: lines.into_boxed(), tools: true, takes: Box::new([]) }
}

struct Script {
    cue: Text,
    toured: bool,
    turns: List<Turn>,
    inputs: List<(Text, u32)>,
}

impl Script {
    fn new(cue: &[u8], toured: bool) -> Self {
        Self { cue: cue.into(), toured, turns: List::with_capacity(TURNS), inputs: List::with_capacity(TURNS) }
    }

    fn counted(&mut self, turn: Turn) {
        if self.turns.push(turn).is_err() {
            unreachable!("stock chain at most 16 turns")
        }
    }

    fn add(&mut self, cue: &[u8], turn: Turn) {
        let index = self.turns.len();
        self.counted(turn);
        self.inputs.push((cue.into(), index)).expect("one rule per turn");
    }

    fn write(&self, source: &Source, out: &mut Encoder) {
        out.object_start();
        out.key(b"cue");
        out.string(&self.cue);
        out.key(b"pace");
        if self.toured {
            super::value(&source.forge.document, source.tour_pace, out);
        } else {
            out.object_start();
            out.key(b"reply_ms");
            out.unsigned(0);
            out.object_end();
        }
        out.key(b"turns");
        out.array_start();
        for turn in &self.turns {
            turn.write(out);
        }
        out.array_end();
        if !self.inputs.is_empty() {
            out.key(b"inputs");
            out.array_start();
            for (cue, turn) in &self.inputs {
                out.object_start();
                out.key(b"cue");
                out.string(cue);
                out.key(b"turn");
                out.unsigned(u64::from(*turn));
                out.object_end();
            }
            out.array_end();
        }
        out.object_end();
    }
}

#[derive(Clone, Copy)]
struct Take {
    name: &'static [u8],
    before: &'static [u8],
    after: &'static [u8],
    system: bool,
}

impl Take {
    const fn system(name: &'static [u8], before: &'static [u8], after: &'static [u8]) -> Self {
        Self { name, before, after, system: true }
    }
    const fn conversation(name: &'static [u8], before: &'static [u8], after: &'static [u8]) -> Self {
        Self { name, before, after, system: false }
    }
    fn write(self, out: &mut Encoder) {
        out.object_start();
        for (key, text) in [(b"take".as_slice(), self.name), (b"before", self.before), (b"after", self.after)] {
            out.key(key);
            out.string(text);
        }
        if self.system {
            out.key(b"source");
            out.string(b"system");
        }
        out.object_end();
    }
}

struct Turn {
    lines: Box<[Json]>,
    tools: bool,
    takes: Box<[Take]>,
}

impl Turn {
    fn tools(lines: Box<[Json]>) -> Self {
        Self { lines, tools: true, takes: Box::new([]) }
    }
    fn call(name: &[u8], args: Json) -> Self {
        Self::tools(Box::new([call(name, args)]))
    }
    fn say(words: &[u8]) -> Self {
        Self { lines: Box::new([obj(Box::new([(b"text", s(words))]))]), tools: false, takes: Box::new([]) }
    }
    fn spoken(words: &[u8], call: Json) -> Self {
        Self::tools(Box::new([obj(Box::new([(b"text", s(words))])), call]))
    }
    fn taking(mut self, takes: &[Take]) -> Self {
        self.takes = takes.into();
        self
    }
    fn write(&self, out: &mut Encoder) {
        out.object_start();
        out.key(b"lines");
        out.array_start();
        for take in &self.takes {
            take.write(out);
        }
        for line in &self.lines {
            line.write(out);
        }
        out.array_end();
        out.key(b"finish");
        out.string(if self.tools { b"tool_calls" } else { b"stop" });
        out.key(b"tokens");
        out.unsigned(64);
        out.object_end();
    }
}

fn call(name: &[u8], args: Json) -> Json {
    obj(Box::new([(b"call", s(name)), (b"arguments", args)]))
}

#[derive(Debug)]
enum Json {
    Text(Text),
    Number(u64),
    Object(Box<[(&'static [u8], Json)]>),
    Array(Box<[Json]>),
}

fn s(text: &[u8]) -> Json {
    Json::Text(text.into())
}
fn obj(members: Box<[(&'static [u8], Json)]>) -> Json {
    Json::Object(members)
}
fn array(items: Box<[Json]>) -> Json {
    Json::Array(items)
}

impl Json {
    fn write(&self, out: &mut Encoder) {
        match self {
            Self::Text(text) => out.string(text),
            Self::Number(number) => out.unsigned(*number),
            Self::Object(members) => {
                out.object_start();
                for (key, value) in members {
                    out.key(key);
                    value.write(out);
                }
                out.object_end();
            }
            Self::Array(items) => {
                out.array_start();
                for item in items {
                    item.write(out);
                }
                out.array_end();
            }
        }
    }
}
