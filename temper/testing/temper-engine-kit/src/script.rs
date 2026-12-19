//! Telling a run what to do, and seeing and answering questions as a person does: what a test asks of the
//! scripted agents beyond their defaults, and the pages Needs you and a question show.
use crate::D;
use crate::agents::live;
use crate::palette::HOME;
use jig_domain_contract::ops::Op;
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::documents::{Card, Document, InboxObject, TaskLink};
use jig_domain_core::reads::{Answer, EndedValue, Filter, Group, PageRow, Read};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_world::fixtures;

/// Which runs an act is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    /// A run of this task, or of a task it requested: its producer, its reviewer, its repair.
    Task(u64),
    /// A run under the charter of this name, of any task.
    Charter(&'static str),
}

/// What a run does in place of its default.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Act {
    /// Park the run with no work in hand: with nothing to wait on, it is woken again at once, as a new run, told to finish.
    Rest,
    /// Ask the task that requested it, in these words, and park.
    Ask(&'static str),
    /// The next run that heard a question judges it by `decided`, then puts it to its person as a card and
    /// parks, the question deferred until the card ends.
    Decide { kind: &'static str, question: &'static str, options: &'static [&'static str] },
    /// An implementer commits these files, as (path, bytes), instead of its default.
    Deliver(Vec<(&'static str, &'static str)>),
    /// A reviewing run's verdict: approved or not, in these words.
    Verdict { pass: bool, words: &'static str },
    /// Leave the run unanswered.
    Wait,
    /// An implementer ends with its change but has pushed no head for the change to use.
    NoPush,
    /// An implementer pushes its head, reports it checked and parks, as a producer that has more to do does: a
    /// change waiting for this one starts from the head. It finishes, as by default, when it is told to go on.
    PushChecked,
    /// The run of a change that started early from its dependency's head cannot take that head: it conflicts with
    /// the change's base. Only for `Who::Task(change)` of a change waiting for another.
    Conflicted,
    /// The run ends failed, in these words.
    Fail(&'static str),
    /// An implementer pushes its head, as it does by default, and then ends failed, in these words.
    FailAfterPush(&'static str),
    /// An implementer ends with no change to make, in these words: the change does not apply.
    NoChange(&'static str),
    /// The next merge job of the change settles nothing: it pushes no merge and leaves the conflict to a
    /// resolution. Only for `Who::Task(change)`.
    Leave,
    /// A chat's run delivers its copy by the exit `way`, titled `title`: it commits the files the chat was asked
    /// (`Ask::file`, or `Act::Deliver` before it), offers them, and parks, asking to be woken when the work ends
    /// (a milestone's goals landing is news the chat hears when next woken, no wake).
    Offer { way: &'static str, title: &'static str },
    /// Like `Offer`, but the chat asks no wake: when the work ends, the chat hears of it at its next wake.
    OfferQuiet { way: &'static str, title: &'static str },
    /// A chat's run delivers its copy by the exit `way`, titled `title`, with no edit of its own: the offer stands
    /// at the copy's base.
    OfferUnchanged { way: &'static str, title: &'static str },
    /// The run ends failed as a run that crashed does, not as a task that failed: the task backs off and is tried
    /// again, and held once its tries are spent.
    Crash,
    /// A chat's run steers the tasks below it by these calls, in order, and parks.
    Steer(Vec<crate::Steer>),
    /// The run makes these host calls, in order, and parks (`D::called`).
    Call(Vec<temper_engine_domain::Tool>),
    /// The standing triager names a repair of these findings, by their numbers ("1", "2"), and parks.
    Repair(&'static [&'static str]),
    /// The standing triager tries to name a repair of these findings and takes the answer, whichever it is: the
    /// goal made or the refusal's words (`D::repairs_named`).
    TryRepair(&'static [&'static str]),
    /// The standing triager asks its person about these findings, by their numbers: the question, and the choices
    /// with the recommended first, whose first starts a repair. It parks until the answer.
    Escalate { findings: &'static [&'static str], question: &'static str, choices: &'static [&'static str] },
    /// The standing triager names a repair of these findings on the person's answer to its last question.
    RepairAnswered(&'static [&'static str]),
    /// A standing role's run starts work by its `start` tool, in this way or its first granted way, and parks
    /// (`D::granted`): a way that gathers is proposed to the role's person instead.
    Start { way: Option<&'static str>, words: &'static str },
    /// A standing role's run proposes a goal in this way by its `goal` tool, and parks (`D::granted`).
    Propose { way: &'static str, words: &'static str },
    /// A run answers the questions it heard, or whose deferral has just met, in these words, and parks.
    Answer(&'static str),
    /// A goal's run hands the finding routed to it back to its owner, in these words, and parks.
    Return { finding: u32, why: &'static str },
    /// A chat's run reads each file its person sent that its workspace lists, tells it received them
    /// (`D::files_received`), and reports as it does by default.
    Receive,
}

/// A question a scripted run asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Asked {
    /// The task that asked.
    pub asker: u64,
    /// The task it asked, which holds the question.
    pub to: u64,
    /// The question's number.
    pub question: u64,
}

/// What a need of the person is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NeedKind {
    /// A question waiting for the person's answer.
    Question,
    /// A card: a task addressed to the person, waiting for its result.
    Card,
    /// A hold the person is asked to release or decide on: a stalled change, say. Its words are the hold's.
    Escalation,
}

/// One entry of what Needs you shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Need {
    pub kind: NeedKind,
    /// The task that holds the question, or the card itself.
    pub task: u64,
    /// The question's number; a card made for no question of the system's has none.
    pub question: Option<u64>,
    pub words: Box<[u8]>,
}

/// A question as its page shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct QuestionView {
    pub words: Box<[u8]>,
    /// The words of its answer, once it has one.
    pub answer: Option<Box<[u8]>>,
}

impl D {
    /// The next run that matches `who` does `act` in place of its default, once. Acts for one `who` wait their
    /// turn in the order they were given.
    pub fn next(&mut self, who: Who, act: Act) {
        self.script.push((who, act));
    }

    /// Runs of the project charter `charter` act by the stock role `role`'s script, as the runs of a charter that
    /// copies it do: `script_as("safety", "reviewer")`. A test tells them apart by `Who::Charter("safety")`.
    pub fn script_as(&mut self, charter: &'static str, role: &'static str) {
        self.roles.push((charter, role));
    }

    /// The questions the scripted runs asked, in order.
    #[must_use]
    pub fn asked(&self) -> &[Asked] {
        &self.asked
    }

    /// Whether the run or job of the task `run` is of the task `task` or of a task it requested.
    pub(crate) fn within(&self, run: u64, task: u64) -> bool {
        let mut at = run;
        loop {
            if at == task {
                return true;
            }
            let Some(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))) = self
                .world
                .store
                .rows
                .get(&engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(at))))
                .and_then(|record| match record {
                    engine::Record::Core(record) => Some(record),
                    engine::Record::Forge { .. } => None,
                })
            else {
                return false;
            };
            match row.requester {
                tasks::Party::Task(requester) => at = requester,
                _ => return false,
            }
        }
    }

    /// Do what the test told this run, if it did: true when the run is dealt with.
    pub(crate) fn scripted(&mut self, run: &engine::Assignment, name: &[u8]) -> bool {
        let heard = run.messages.iter().any(|word| word.kind == tasks::MessageKind::Question);
        let met = run.messages.iter().any(|word| matches!(word.kind, tasks::MessageKind::DeferralMet { .. }));
        let at = self.script.iter().position(|(who, act)| {
            // A decision is for the run that heard a question; the runs before it have nothing to decide.
            (heard || (met && matches!(act, Act::Answer(_))) || !matches!(act, Act::Decide { .. } | Act::Answer(_)))
                && !matches!(act, Act::Leave)
                && match who {
                    Who::Task(task) => self.within(run.task, *task),
                    Who::Charter(charter) => charter.as_bytes() == name,
                }
        });
        let Some(at) = at else { return false };
        let (_, act) = self.script.remove(at);
        match act {
            Act::Rest => self.rest(run),
            Act::Ask(words) => self.ask(run, words),
            Act::Decide { kind, question, options } => self.decide(run, name == b"chat", kind, question, options),
            Act::Deliver(files) if !matches!(run.requester, tasks::Party::Task(_)) => {
                // A chat's run keeps the files for its offer and reports as it does by default.
                self.chat_edits(run.task, &files);
                self.finish(run, tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() });
            }
            Act::Offer { way, title } => self.offer(run, way, title, true, way != "milestone"),
            Act::OfferQuiet { way, title } => self.offer(run, way, title, true, false),
            Act::OfferUnchanged { way, title } => self.offer(run, way, title, false, way != "milestone"),
            Act::Deliver(files) => {
                let tasks::Party::Task(change) = run.requester else {
                    unreachable!("a producer's requester is its change")
                };
                self.files.insert(
                    change,
                    files.into_iter().map(|(path, bytes)| (path.as_bytes().into(), bytes.as_bytes().into())).collect(),
                );
                self.implementer(run);
            }
            Act::Verdict { pass, words } => self.finish(
                run,
                tasks::TaskResult::Verdict {
                    raised: Box::new([]),
                    code: if pass { 1 } else { 2 },
                    fields: Box::new([]),
                    words: words.as_bytes().into(),
                },
            ),
            Act::Wait => {}
            Act::NoPush => self.finish_with_change(run),
            Act::PushChecked => self.push_checked(run),
            Act::Conflicted => self.conflicted(run),
            Act::Fail(reason) => self.finish(run, tasks::TaskResult::Failure { reason: reason.as_bytes().into() }),
            Act::FailAfterPush(reason) => {
                self.push_files(run);
                self.finish(run, tasks::TaskResult::Failure { reason: reason.as_bytes().into() });
            }
            Act::NoChange(words) => {
                self.finish(run, tasks::TaskResult::NoChange { raised: Box::new([]), words: words.as_bytes().into() });
            }
            Act::Steer(steps) => self.steering(run, steps),
            Act::Call(tools) => self.calling(run, tools),
            Act::Crash => self.crash(run),
            Act::Repair(ids) => {
                if let Err(why) = self.name_repair(run, ids, None) {
                    panic!("the repair was refused: {why}");
                }
            }
            Act::TryRepair(ids) => {
                let named = self.name_repair(run, ids, None);
                self.named.push(named);
            }
            Act::Escalate { findings, question, choices } => self.escalate(run, findings, question, choices),
            Act::RepairAnswered(ids) => {
                let asked = self.escalated.last().copied().expect("the triager asked its person first");
                if let Err(why) = self.name_repair(run, ids, Some(asked)) {
                    panic!("the repair was refused: {why}");
                }
            }
            Act::Return { finding, why } => self.name_return(run, finding, why),
            Act::Answer(words) => self.answer_heard(run, words),
            Act::Start { way, words } => self.call_start(run, way, words),
            Act::Propose { way, words } => self.call_propose(run, way, words),
            Act::Receive => self.receive_files(run),
            Act::Leave => unreachable!("a merge job's act is never taken by a run"),
        }
        true
    }

    /// Ask the requester a question, as the worker's message call does, and park.
    fn ask(&mut self, run: &engine::Assignment, words: &str) {
        let tasks::Party::Task(target) = run.requester else {
            panic!("task {}'s requester is no task to ask", run.task)
        };
        let number = self.call_number();
        let answer = self.world.scripted_call(
            run,
            number,
            engine::Tool::Message { target, form: engine::MessageForm::Question, words: words.as_bytes().into() },
        );
        let engine::CallAnswer::Sent { message, deferred: false, .. } = answer else {
            panic!("task {}'s question was not sent: {answer:?}", run.task)
        };
        self.asked.push(Asked { asker: run.task, to: target, question: message });
        self.park(run);
    }

    /// Judge the question the run heard with `decided`; where the judgement is to ask the person, make the
    /// person a card of it, defer the question until the card ends, and park.
    ///
    /// `decided`'s own `answers` only serves a copy chat, so a goal's question goes to its person the way the
    /// stock goal charter has it: a person delegate, and the question deferred until it ends.
    ///
    /// A copy chat's `decided` names the question it judges: the judgement answers its builder where the table
    /// decides (the first option), and makes the card itself where the table asks.
    fn decide(&mut self, run: &engine::Assignment, chat: bool, kind: &str, question: &str, options: &[&str]) {
        let heard = run
            .messages
            .iter()
            .find(|word| word.kind == tasks::MessageKind::Question)
            .unwrap_or_else(|| panic!("task {}'s run heard no question to decide", run.task));
        let tasks::Party::Task(asker) = heard.from else { panic!("the question comes from a task") };
        let kind = temper_protocol_reaches::Kind::named(kind.as_bytes()).unwrap_or_else(|| panic!("no kind {kind}"));
        if chat {
            let number = self.call_number();
            let answer = self.world.scripted_call(
                run,
                number,
                engine::Tool::Decided(forge_top::DecidedCall {
                    question: question.as_bytes().into(),
                    options: options.iter().map(|option| option.as_bytes().into()).collect(),
                    took: 0,
                    why: b"The choice is the person's.".as_slice().into(),
                    kind,
                    paths: Box::new([]),
                    under: 0,
                    answers: Some(heard.number),
                }),
            );
            let engine::CallAnswer::Decided {
                feedback: Some(forge_top::DecidedFeedback::Answered { .. } | forge_top::DecidedFeedback::Carded { .. }),
                ..
            } = answer
            else {
                panic!("the chat's judgement neither answers nor makes a card: {answer:?}")
            };
            self.park(run);
            return;
        }
        let number = self.call_number();
        let answer = self.world.scripted_call(
            run,
            number,
            engine::Tool::Decided(forge_top::DecidedCall {
                question: question.as_bytes().into(),
                options: options.iter().map(|option| option.as_bytes().into()).collect(),
                took: 0,
                why: b"The choice is the person's.".as_slice().into(),
                kind,
                paths: Box::new([]),
                under: 0,
                answers: None,
            }),
        );
        let engine::CallAnswer::Decided { took: None, reach: Some(_), feedback: None } = answer else {
            panic!("task {}'s judgement does not ask the person: {answer:?}", run.task)
        };
        let root = live(&self.world, run.task).root;
        let tasks::Party::Person(person) = live(&self.world, root).requester else {
            panic!("task {}'s tree has no person to ask", run.task)
        };
        let mut words = question.to_owned();
        words.push('\n');
        for option in options {
            words.push_str("\nChoice: ");
            words.push_str(option);
        }
        let mut card = fixtures::report_delegate(words.as_bytes(), Box::new([]));
        card.executor = tasks::Executor::Person(tasks::PersonAddress::Person(person));
        card.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
        card.authority.tools = tasks::Tools(0);
        card.authority.budget.spend = 1;
        let number = self.call_number();
        let answer = self.world.scripted_call(run, number, engine::Tool::Delegate { batch: Box::new([card]) });
        let engine::CallAnswer::Delegated(made) = answer else { panic!("the card was not made: {answer:?}") };
        let [card] = made.as_ref() else { panic!("one card: {made:?}") };
        let number = self.call_number();
        let answer = self.world.scripted_call(
            run,
            number,
            engine::Tool::Message {
                target: asker,
                form: engine::MessageForm::Defer {
                    question: heard.number,
                    until: tasks::DeferUntil::Task { task: card.task },
                },
                words: b"it waits for the person".as_slice().into(),
            },
        );
        assert!(
            matches!(answer, engine::CallAnswer::Sent { deferred: true, .. }),
            "the question is deferred: {answer:?}"
        );
        self.park(run);
    }

    /// What Needs you shows for the project, as its page reads: the questions and cards waiting for the person.
    pub fn needs(&mut self) -> Vec<Need> {
        self.needs_in(HOME)
    }

    /// What Needs you shows for one project.
    pub(crate) fn needs_in(&mut self, project: u32) -> Vec<Need> {
        let page = self.world.party_read(Read::Inbox {
            group: Group::Needs,
            filter: Filter { project: Some(project), goal: None },
            from: None,
        });
        let Answer::Page(page) = page else { panic!("Needs you is no page: {page:?}") };
        assert!(!page.cut && page.next.is_none(), "Needs you fits its page");
        let mut needs = Vec::new();
        for row in &page.rows {
            let PageRow::Inbox(entry) = row else { panic!("Needs you holds a row that is no inbox entry: {row:?}") };
            let task = match &entry.task {
                TaskLink::Live(chip) | TaskLink::Retained { chip, .. } => chip.number,
                TaskLink::Stored { number, .. } => *number,
            };
            let (kind, question, shown) = match (entry.object, &entry.card) {
                (InboxObject::Question { message }, card) => {
                    let words = match card {
                        Some(Card::Question(question)) => question.words.bytes.clone(),
                        _ => self.question(task, message).words,
                    };
                    (NeedKind::Question, Some(message), words)
                }
                (InboxObject::PersonTask, card) => {
                    let words = match card {
                        Some(Card::PersonTask(form)) => form.spec.words.bytes.clone(),
                        _ => self.person_words(task),
                    };
                    (NeedKind::Card, None, words)
                }
                (InboxObject::Escalation { .. }, _) => {
                    let hold = self.task(task).hold;
                    (NeedKind::Escalation, None, hold.unwrap_or_default())
                }
                (other, _) => panic!("Needs you holds a {other:?} the kit does not answer"),
            };
            needs.push(Need { kind, task, question, words: shown });
        }
        needs
    }

    fn person_words(&mut self, task: u64) -> Box<[u8]> {
        let Answer::Document(document) = self.world.party_read(Read::PersonTask { task }) else {
            panic!("no form for the card {task}")
        };
        let Document::PersonTask(form) = *document else { panic!("task {task} is no card") };
        form.spec.words.bytes
    }

    /// Answer a need as its person does: a card with its result, a question with its answer.
    pub fn answer(&mut self, need: &Need, words: impl AsRef<[u8]>) {
        let words: Box<[u8]> = words.as_ref().into();
        let op = match (need.kind, need.question) {
            (NeedKind::Card, _) => Op::AnswerPerson {
                task: need.task,
                revision: live(&self.world, need.task).revisions.person,
                result: people::PersonResult::Report { words },
            },
            (NeedKind::Question, Some(question)) => {
                Op::Message { task: need.task, words, kind: jig_domain_contract::ops::MessageKind::Answer { question } }
            }
            (NeedKind::Question, None) => panic!("a question need names its number"),
            (NeedKind::Escalation, _) => panic!("the kit does not answer an escalation: {need:?}"),
        };
        self.act_on(need.task, op);
    }

    /// Release the hold of the task, as its person does once what held it is resolved.
    pub fn release(&mut self, task: u64) {
        let revision = live(&self.world, task).revisions.hold;
        self.act_on(task, Op::Release { task, revision, again: None });
    }

    /// An act of the owner in the project `task` runs in, and the wait for its outcome.
    pub(crate) fn act_on(&mut self, task: u64, op: Op) {
        let project = self.projects.get(&task).copied().unwrap_or(HOME);
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        if let Err(why) = self.act_in(sign_in, ApplicationScope::Project(project), op) {
            panic!("the act on task {task} was refused: {why}");
        }
    }

    /// A question held by `task`, as its page shows it.
    pub fn question(&mut self, task: u64, number: u64) -> QuestionView {
        match self.world.party_read(Read::Question { task, message: number }) {
            Answer::Document(document) => {
                let Document::Question(question) = *document else { panic!("question {number} is no question") };
                QuestionView { words: question.words.bytes, answer: None }
            }
            Answer::Ended(ended) => {
                let EndedValue::Question { question, answer, .. } = ended.value else {
                    panic!("question {number}'s ending is no question")
                };
                let answer = answer.map(|line| match line.line {
                    tasks::Line::Words { words, .. } => words,
                    other => panic!("question {number}'s answer is {other:?}"),
                });
                QuestionView { words: question.words.bytes, answer }
            }
            other => panic!("no page for question {number} of task {task}: {other:?}"),
        }
    }
}
