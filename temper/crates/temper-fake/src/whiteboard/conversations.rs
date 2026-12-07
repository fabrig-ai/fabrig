//! Play the admitted screenplay against the laid arrival (temper/docs/design/protocol/setup/playground-laying.md, 2).
use super::{Screenplay, model};
use crate::{
    Refusal, forge, llm, read,
    transcript::{self, Input, Model, Picker, Player},
};
use alloc::boxed::Box;
use jig_domain_contract::settings::Budgets;
use jig_domain_core_vocabulary::numbers::{Counters, Family, fresh};
use jig_protocol_config::Path;
use skein_fake_llm_domain::api::{Finish, Part};
use skein_forge::api::Commit;
use skein_lib::{
    Decimal, List, Map, Writer,
    bytes::{concat, copy_of},
};
use temper_engine_domain_forge_vocabulary::{
    commit_text,
    playground_story::{
        ChatKind, Conversation, PieceState, Requester, Seed, SeedChat, SeedFile, SeedPiece, SeedResult, SeedTriager,
    },
};
use temper_engine_domain_settings::playground::laying::{Forged, ForgedChange, Numbers};

mod files;
use files::Files;

#[cfg(test)]
mod tests;

// The expansion admits at most this many turns per script. Also bound a
// ruled script whose arrival inputs never lead it to a terminal turn.
const TURNS: u32 = model::TURNS;
const BEGIN: &[u8] = b"Begin the work your brief describes.";

impl Screenplay {
    /// A copy of the numbered arrival with its committed Smith turn bodies.
    /// The caller adopts the composition's site before rendering for a live world.
    pub fn conversations(
        &self,
        seed: &Seed,
        numbers: &Numbers,
        forged: &Forged,
        model: &Model,
    ) -> Result<Seed, Refusal> {
        let path = Path::root().member(b"conversations");
        let scripts = llm::embedded_scripts(self.scripts(), &path)?;
        let mut picker = Picker::new(scripts);
        let site = match numbers.conversation_site() {
            Some(site) => site,
            None => fixture_site(),
        };
        let Some(files) = Files::new(seed, forged, &self.repository) else {
            return Err(read::why(&path, b"unlinked forge answers"));
        };
        let mut rendered = seed.clone();
        for chat in &mut rendered.chats {
            let scene = chat_scene(seed, chat, numbers, forged, site, &self.repository.landing);
            chat.conversation = render(scene, &chat.name, &files, &mut picker, model)?;
        }
        for agent in &mut rendered.pieces {
            let scene = match &agent.state {
                PieceState::Landed { .. } if agent.way.as_ref() != b"goal" => continue,
                PieceState::Asking { .. } | PieceState::Landed { .. } => goal_scene(seed, agent, numbers, forged, site),
                PieceState::Ended { result } => change_scene(seed, agent, result, numbers, forged, &files, site),
                PieceState::Waiting | PieceState::Running | PieceState::Checking { .. } => continue,
            };
            agent.conversation = render(scene, &agent.name, &files, &mut picker, model)?;
        }
        if let Some(triager) = &mut rendered.triager {
            let scene = triager_scene(seed, triager, numbers, forged.home, &self.repository, site);
            triager.conversation = render(scene, &triager.name, &files, &mut picker, model)?;
        }
        Ok(rendered)
    }
}

/// First project and person for a fixture with no adopted site, from a fresh
/// deployment's own allocator. The fixture numbers no production rows here.
fn fixture_site() -> (u32, u64) {
    let mut fresh_deployment = Counters::bootstrap([0; 16], Budgets::On);
    let project = fresh(&mut fresh_deployment, Family::Project).expect("first project");
    let person = fresh(&mut fresh_deployment, Family::Person).expect("first person");
    (u32::try_from(project).expect("first project fits"), person)
}

fn render(
    scene: Option<Scene>,
    name: &[u8],
    files: &Files,
    picker: &mut Picker,
    model: &Model,
) -> Result<Conversation, Refusal> {
    let path = Path::root().member(b"conversations").member(name);
    let Some(scene) = scene else { return Err(read::why(&path, b"missing facts for conversation")) };
    play(scene, files, picker, model).ok_or(read::why(&path, b"script cannot reach the laid stopping point"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Reply,
    Wait,
    Report,
    Change,
    Approve,
}

struct Scene {
    system: Box<[u8]>,
    opening: Box<[u8]>,
    checkout: Commit,
    end: End,
    wake: Option<Box<[u8]>>,
    receipts: Map<Box<[u8]>, Box<[u8]>>,
}

impl Scene {
    fn new(system: Box<[u8]>, opening: Box<[u8]>, checkout: Commit, end: End) -> Self {
        Self { system, opening, checkout, end, wake: None, receipts: Map::uncapped() }
    }

    fn receipt(&mut self, call: &[u8], text: Box<[u8]>) {
        let before = self.receipts.insert(copy_of(call), text).expect("one receipt per host call in this scene");
        assert!(before.is_none(), "one receipt per host call in this scene");
    }

    fn exhausted(&self) -> bool {
        self.wake.is_none() && self.receipts.is_empty()
    }
}

fn play(mut scene: Scene, files: &Files, picker: &mut Picker, model: &Model) -> Option<Conversation> {
    if !files.contains(scene.checkout) {
        return None;
    }
    let mut run = Player::new(TURNS);
    let mut inputs = List::from_boxed(Box::new([Input::text(scene.opening.clone())]));
    for _ in 0..TURNS {
        let answer = run.advance(picker, model, &scene.system, inputs)?;
        match answer.finish {
            Finish::Stop => {
                return if scene.end == End::Reply && scene.exhausted() { Some(run.finish()) } else { None };
            }
            Finish::ToolCalls => {}
            Finish::Length | Finish::ContentFilter => return None,
        }
        inputs = List::with_capacity(u32::try_from(answer.parts.len()).ok()?.checked_add(1)?);
        let mut wake = None;
        for part in &answer.parts {
            let (id, name, arguments) = match part {
                Part::ToolCall { id, name, arguments } => (id, name, arguments),
                Part::Text { .. } => continue,
                Part::Opaque { .. } | Part::ToolOutput { .. } => return None,
            };
            let input = match name.as_ref() {
                b"finish" => {
                    return if scene.exhausted() && finishing(scene.end, arguments)? {
                        Some(run.finish())
                    } else {
                        None
                    };
                }
                b"wait" => {
                    let Some(words) = scene.wake.take() else {
                        return if scene.end == End::Wait && scene.exhausted() { Some(run.finish()) } else { None };
                    };
                    wake = Some(words);
                    // smith-domain-run's prompt::waited, followed by its inbox offer.
                    Input::said(id, copy_of(b"Messages arrived. Read them before continuing."))
                }
                b"read" | b"write" => {
                    let path = argument(arguments, b"path")?;
                    let content = files.at(scene.checkout, &path);
                    if name.as_ref() == b"read" {
                        Input::read(id, &path, content)?
                    } else {
                        Input::written(id, content.is_none())?
                    }
                }
                call => Input::said(id, scene.receipts.remove(call)?),
            };
            inputs.push(input).ok()?;
        }
        if let Some(words) = wake {
            inputs.push(Input::text(words)).ok()?;
        }
        if inputs.is_empty() {
            return None;
        }
    }
    None
}

fn finishing(end: End, arguments: &[u8]) -> Option<bool> {
    let form = argument(arguments, b"form")?;
    Some(match end {
        End::Report => form.as_ref() == b"report",
        End::Change => form.as_ref() == b"change",
        End::Approve => form.as_ref() == b"verdict" && argument(arguments, b"label")?.as_ref() == b"1",
        End::Wait | End::Reply => false,
    })
}

fn argument(arguments: &[u8], name: &[u8]) -> Option<Box<[u8]>> {
    let path = Path::root();
    let json = read::document(arguments).ok()?;
    let mut object = read::object(&json, 0, &path).ok()?;
    read::field(&mut object, &json, name, crate::ANSWER_BYTES, &path).ok()
}

fn chat_scene(
    seed: &Seed,
    chat: &SeedChat,
    numbers: &Numbers,
    forged: &Forged,
    (project, person): (u32, u64),
    landing: &[u8],
) -> Option<Scene> {
    // The copy's finite brief is in system text; an Ask temper opening is
    // requester-ended, so Smith sends Task as the first user message.
    let system = model::task_cue(&chat.words);
    let chat_task = numbers.task(&chat.name)?;
    let Some(offer) = &chat.offer else {
        if chat.kind != ChatKind::AskTemper {
            return None;
        }
        // Keep the request in Task in the opening, not as a bare user cue.
        let task = task_line(chat_task, project);
        let person = Decimal::of(person);
        let opening =
            concat(&[&model::task_cue(&chat.words), &task, b"[Requested by person ", person.as_bytes(), b"]\n\n"]);
        return Some(Scene::new(system, opening, forged.home, End::Reply));
    };
    if chat.kind != ChatKind::Copy {
        return None;
    }
    let mut scene = Scene::new(system, copy_of(BEGIN), forged.home, End::Wait);
    let number = Decimal::of(u64::from(numbers.offer(&chat.name)?));
    let mut head = forged.home;
    if offer.accepted {
        let work = requested(seed, &Requester::Chat(chat.name.clone()), &offer.way)?;
        if work.way.as_ref() == b"land" {
            let change = changed(forged, &work.name)?;
            scene.checkout = change.base;
            head = change.head;
            if let PieceState::Landed { .. } = work.state {
                scene.wake = Some(landed_news(
                    work,
                    chat_task,
                    numbers.task(&work.name)?,
                    change.merge?,
                    number.as_bytes(),
                    landing,
                )?);
                scene.end = End::Reply;
            }
        } else if work.way.as_ref() == b"milestone" {
            for goal in &seed.pieces {
                if let Requester::Piece(parent) = &goal.requester
                    && parent == &work.name
                    && let PieceState::Asking { question, choices, .. } = &goal.state
                {
                    passed_question(&mut scene, numbers, goal, work, question, choices, chat_task)?;
                }
            }
        }
    }
    // temper-worker-domain's smith_delivery::offer_text, no branch in the receipt.
    scene.receipt(
        b"deliver",
        concat(&[
            b"offer ",
            number.as_bytes(),
            b", way `",
            &offer.way,
            b"`, at ",
            &commit_text(&head),
            b"; your checkout stays detached, as expected",
        ]),
    );
    Some(scene)
}

fn landed_news(
    piece: &SeedPiece,
    chat: u64,
    task: u64,
    commit: Commit,
    offer: &[u8],
    landing: &[u8],
) -> Option<Box<[u8]>> {
    let task = Decimal::of(task);
    let chat = Decimal::of(chat);
    let commit = commit_text(&commit);
    // copy_news::landed, addressed from the chat itself by jig's connector_news.
    Some(concat(&[
        chat.as_bytes(),
        b": Your work landed: task ",
        task.as_bytes(),
        b", `",
        &piece.title,
        b"`, into ",
        landing,
        b" at ",
        commit.get(..12)?,
        b" (offer ",
        offer,
        b").",
    ]))
}

fn passed_question(
    scene: &mut Scene,
    numbers: &Numbers,
    goal: &SeedPiece,
    milestone: &SeedPiece,
    words: &[u8],
    choices: &[Box<[u8]>],
    chat: u64,
) -> Option<()> {
    let [recommended, alternative] = choices else { return None };
    let asker = Decimal::of(numbers.task(&goal.name)?);
    let passed = Decimal::of(numbers.task(&milestone.name)?);
    let question = Decimal::of(numbers.question(&goal.name)?);
    let card = Decimal::of(numbers.card(&goal.name)?);
    let chat = Decimal::of(chat);
    // inbox_sender and inbox_words in temper-engine-domain-translate's inbox.rs.
    scene.wake = Some(concat(&[
        asker.as_bytes(),
        b" asks (question ",
        question.as_bytes(),
        b"; answer with message target=",
        asker.as_bytes(),
        b", form=answer, question=",
        question.as_bytes(),
        b"): Question from task ",
        asker.as_bytes(),
        b" (passed from task ",
        passed.as_bytes(),
        b"):\n",
        words,
        b"\nChoice: ",
        recommended,
        b"\nChoice: ",
        alternative,
    ]));
    // Credit excerpt from temper-engine-smith's answers::task_read_questions.
    scene.receipt(
        b"read_task",
        concat(&[
            b"Task ",
            asker.as_bytes(),
            b", spec revision 0\nState: active\nDependencies:\nAnswer target ",
            asker.as_bytes(),
            b", question ",
            question.as_bytes(),
            b" answerer task ",
            chat.as_bytes(),
            b"\nWords from 0:\n",
            &goal.words,
        ]),
    );
    scene.receipt(
        b"decided",
        concat(&[
            b"Ask: your words say Asks: always. Your question waits for your person as task ",
            card.as_bytes(),
            b"; once they answer, answer question ",
            question.as_bytes(),
            b" with `message`, in the answer form.",
        ]),
    );
    Some(())
}

fn goal_scene(seed: &Seed, goal: &SeedPiece, numbers: &Numbers, forged: &Forged, site: (u32, u64)) -> Option<Scene> {
    let system = work_brief(seed, goal, numbers, site)?;
    match &goal.state {
        PieceState::Asking { .. } => {
            let mut scene = Scene::new(system, copy_of(BEGIN), forged.home, End::Wait);
            scene.receipt(
                b"decided",
                copy_of(b"Ask: your words say Asks: always. Ask your requester with message, as a question."),
            );
            let question = Decimal::of(numbers.question(&goal.name)?);
            scene.receipt(b"message", concat(&[b"Message ", question.as_bytes(), b" sent"]));
            Some(scene)
        }
        PieceState::Landed { report: Some(report), .. } => {
            let mut scene = Scene::new(system, copy_of(BEGIN), forged.home, End::Report);
            let change = requested(seed, &Requester::Piece(goal.name.clone()), b"change")?;
            let task = Decimal::of(numbers.task(&change.name)?);
            scene.receipt(b"start", delegated(&task));
            scene.receipt(b"note", written(numbers.note(&goal.name)?, report)?);
            let merge = changed(forged, &change.name)?.merge?;
            // Live result envelope from temper-engine-domain-translate's inbox::inbox_words.
            scene.wake =
                Some(concat(&[task.as_bytes(), b": Result from task ", task.as_bytes(), b":\n", &commit_text(&merge)]));
            Some(scene)
        }
        PieceState::Landed { report: None, .. }
        | PieceState::Waiting
        | PieceState::Running
        | PieceState::Checking { .. }
        | PieceState::Ended { .. } => None,
    }
}

fn change_scene(
    seed: &Seed,
    agent: &SeedPiece,
    result: &SeedResult,
    numbers: &Numbers,
    forged: &Forged,
    files: &Files,
    site: (u32, u64),
) -> Option<Scene> {
    let Requester::Piece(parent) = &agent.requester else { return None };
    let work = piece(seed, parent)?;
    let change = changed(forged, parent)?;
    match result {
        SeedResult::Change => {
            Some(Scene::new(work_brief(seed, agent, numbers, site)?, copy_of(BEGIN), change.base, End::Change))
        }
        SeedResult::Approved { .. } => {
            let pull = Decimal::of(change.pull);
            let task = task_line(numbers.task(&agent.name)?, site.0);
            let requester = requester_line(seed, numbers, &agent.requester, site.1)?;
            let system = concat(&[
                b"## Task\n\nReview this change at the named head\nPull request: #",
                pull.as_bytes(),
                b"\nBranch: ",
                numbers.branch(parent)?,
                b"\nHead: ",
                &commit_text(&change.head),
                b"\n",
                model::REVIEW_TITLE,
                &work.title,
                b"\n",
                &task,
                &requester,
            ]);
            let mut scene = Scene::new(system, copy_of(BEGIN), change.head, End::Approve);
            scene.receipt(b"read_issues", files.pull_files(change, change_files(work)?)?);
            Some(scene)
        }
    }
}

fn triager_scene(
    seed: &Seed,
    role: &SeedTriager,
    numbers: &Numbers,
    home: Commit,
    repository: &forge::Repository,
    (project, person): (u32, u64),
) -> Option<Scene> {
    let task = task_line(numbers.task(&role.name)?, project);
    let person = Decimal::of(person);
    let opening = concat(&[
        &model::task_cue(&role.words),
        b"\nWays: change\n",
        &task,
        b"[Requested by person ",
        person.as_bytes(),
        b"]\n\n",
    ]);
    // The standing run's Task is in its opening, not in its system text.
    let mut scene = Scene::new(Box::new([]), opening, home, End::Wait);
    scene.receipt(b"recall", Box::new([]));
    scene.receipt(b"read_issues", issue_listing(repository.issues.as_ref()?)?);
    let work = requested(seed, &Requester::Triager, b"change")?;
    scene.receipt(b"start", delegated(&Decimal::of(numbers.task(&work.name)?)));
    // jig's routing::run::now prepends the headline to the stored body.
    scene.receipt(b"note", written(numbers.note(&role.name)?, &role.now)?);
    Some(scene)
}

fn issue_listing(issues: &forge::Issues) -> Option<Box<[u8]>> {
    // temper-engine-smith's answers::forge_answer_at and summary.
    let mut measure = Writer::measure(skein_lib::usize_of(crate::ANSWER_BYTES));
    write_issues(issues, &mut measure)?;
    let mut out = Writer::new(measure.written());
    write_issues(issues, &mut out)?;
    Some(out.finish())
}

fn write_issues(issues: &forge::Issues, out: &mut Writer) -> Option<()> {
    out.put(b"Items:\n").ok()?;
    for (index, issue) in issues.entries.iter().enumerate() {
        let number = Decimal::of(issues.first.checked_add(u64::try_from(index).ok()?)?);
        for part in [b"#".as_slice(), number.as_bytes(), b" ", &issue.title, b"\n", &issue.body, b"\n"] {
            out.put(part).ok()?;
        }
    }
    Some(())
}

fn work_brief(seed: &Seed, agent: &SeedPiece, numbers: &Numbers, (project, person): (u32, u64)) -> Option<Box<[u8]>> {
    let task = task_line(numbers.task(&agent.name)?, project);
    let requester = requester_line(seed, numbers, &agent.requester, person)?;
    Some(concat(&[&model::task_cue(&agent.title), &task, &requester]))
}

// The captures use jig-domain-core's runs::brief_text::task_read spelling.
fn task_line(task: u64, project: u32) -> Box<[u8]> {
    let task = Decimal::of(task);
    let project = Decimal::of(u64::from(project));
    concat(&[b"[This task: ", task.as_bytes(), b", in project ", project.as_bytes(), b"]\n"])
}

fn requester_line(seed: &Seed, numbers: &Numbers, requester: &Requester, person: u64) -> Option<Box<[u8]>> {
    let (label, number) = match requester {
        Requester::Person => (b"person ".as_slice(), person),
        Requester::Chat(name) | Requester::Piece(name) => (b"task ".as_slice(), numbers.task(name)?),
        Requester::Triager => (b"task ".as_slice(), numbers.task(&seed.triager.as_ref()?.name)?),
    };
    Some(concat(&[b"[Requested by ", label, Decimal::of(number).as_bytes(), b"]\n"]))
}

fn delegated(task: &Decimal) -> Box<[u8]> {
    concat(&[b"Delegated tasks: ", task.as_bytes()])
}

fn written(note: u64, body: &[u8]) -> Option<Box<[u8]>> {
    let note = Decimal::of(note);
    let lines = Decimal::of(u64::from(transcript::lines(body, u32::MAX)?));
    Some(concat(&[b"Note ", note.as_bytes(), " revision 1 written · ".as_bytes(), lines.as_bytes(), b" lines"]))
}

#[expect(clippy::manual_find, reason = "the step subset uses loops, not closures")]
fn requested<'a>(seed: &'a Seed, requester: &Requester, way: &[u8]) -> Option<&'a SeedPiece> {
    for piece in &seed.pieces {
        if piece.requester == *requester && piece.way.as_ref() == way {
            return Some(piece);
        }
    }
    None
}

#[expect(clippy::manual_find, reason = "the step subset uses loops, not closures")]
fn piece<'a>(seed: &'a Seed, name: &[u8]) -> Option<&'a SeedPiece> {
    for piece in &seed.pieces {
        if piece.name.as_ref() == name {
            return Some(piece);
        }
    }
    None
}

#[expect(clippy::manual_find, reason = "the step subset uses loops, not closures")]
fn changed<'a>(forged: &'a Forged, name: &[u8]) -> Option<&'a ForgedChange> {
    for change in &forged.changes {
        if change.name.as_ref() == name {
            return Some(change);
        }
    }
    None
}

fn change_files(piece: &SeedPiece) -> Option<&[SeedFile]> {
    match &piece.state {
        PieceState::Checking { files, .. } | PieceState::Landed { files, .. } => Some(files),
        PieceState::Asking { .. } | PieceState::Waiting | PieceState::Running | PieceState::Ended { .. } => None,
    }
}
