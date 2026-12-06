//! Arrival from ordinary acts, worker receipts and the owner-facing reads (playground.md, 2).
use super::{history, *};
use forge::playground_story::Act;
use history::{CHANNEL, connect_worker};
use jig_domain_core::{documents, tasks};
use skein_forge::api;
use temper_engine_domain_world::host_tool::host_tool;

const OWNER: u64 = 1;
const MAIN: &[u8] = b"main";
const PIECE: &[u8] = b"piece";
const TRIAGER: &[u8] = b"triager";
const NOW: &str = "Investigating the board";
const REPORT: &[u8] = b"- The board fix landed.";
const PRODUCER: u32 = 2;
const REVIEWER: u32 = 4;
const STATUS: u32 = 9;
const WORKER_SLOTS: u32 = 4;
const BRIEF_SLOTS: u32 = 6; // Copy, two goals, Triager, producer and review or status.
const ARRIVAL_BRANCHES: u32 = 7; // Main, the copy and its offer, two goals, the patch and its landing ref.
const TRANSLATION: &[u8] = b"translation";
const TRANSLATIONS: &[u8] = b"Translate the board labels";
const BOARD: &[u8] = b"Fix the board";
const CURSOR: &[u8] = b"Fix the cursor";
const COPY: &[u8] = b"copy";
const MILESTONE: &[u8] = b"offline";
const CONFLICT: &[u8] = b"conflict";
const QUESTION: &str = "Keep both edits on reconnect?";

fn roles() -> Act {
    Act::Triager { name: TRIAGER.into(), words: b"Triage the board".as_slice().into() }
}

fn work(name: &[u8], way: &[u8], words: &[u8]) -> Act {
    Act::Work { name: name.into(), way: way.into(), words: words.into(), after: Box::new([]) }
}

#[track_caller]
pub(super) fn assignment(d: &Driver, which: impl Fn(&engine::Assignment) -> bool) -> engine::Assignment {
    d.delivered
        .iter()
        .rev()
        .find_map(|value| match value {
            Delivery::Assigned { assignment, .. } if which(assignment) => Some(assignment.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            let runs: Vec<_> = d
                .delivered
                .iter()
                .filter_map(|out| match out {
                    Delivery::Assigned { assignment, .. } => Some((assignment.task, assignment.charter)),
                    _ => None,
                })
                .collect();
            let changes: Vec<_> = d.root.forge().changes().map(|(task, row)| (task, &row.change.state)).collect();
            panic!("expected a worker assignment: runs {runs:?}, changes {changes:?}");
        })
}

pub(super) fn finish_run(d: &mut Driver, run: &engine::Assignment, result: tasks::TaskResult) {
    d.answer(
        CHANNEL,
        run.task,
        run.attempt,
        0,
        tasks::End::Finished { result, cancel_delegates: false },
        engine::Parts::none(),
    );
    d.settle();
}

fn save_now(d: &mut Driver, project: u32, role: u64) {
    let run = assignment(d, |a| a.task == role);
    let body = format!(
        r#"{{"scope":{{"kind":"goal","project":{project},"goal":{role}}},"description":"now","headline":"{NOW}","body":""}}"#
    );
    let (answer, error) = host_tool(d, &run, 1, b"note", body.as_bytes());
    assert!(!error, "Now: {}", String::from_utf8_lossy(&answer));
    d.settle();
}

pub(super) fn publish_ci(d: &mut Driver, repository: api::Repository, commit: api::Commit, check: api::Check) {
    let peer = d.forge.as_mut().expect("fake peer");
    peer.call(
        Token::new(89),
        repository,
        api::Op::Write(api::Write::Status {
            commit,
            context: b"build".as_slice().into(),
            check,
            description: Box::new([]),
            link: Box::new([]),
        }),
        &d.env.limits.forge.client,
    );
    let replies = peer.replies();
    let [engine::Event::Forge(answer)] = replies.as_slice() else { panic!("external CI terminal: {replies:?}") };
    assert!(matches!(
        answer.as_ref(),
        forge::Event::Client(skein_forge_client::Event::Answered { result: Ok(api::Answer::Done), .. })
    ));
}

pub(super) fn produce(d: &mut Driver, change: u64, title: &[u8], check: api::Check) {
    produce_file(d, change, title, b"board", check);
}

pub(super) fn produce_file(d: &mut Driver, change: u64, title: &[u8], path: &[u8], check: api::Check) {
    let run = assignment(d, |a| {
        a.charter == PRODUCER && d.task(a.task).is_some_and(|task| task.requester == tasks::Party::Task(change))
    });
    let repo = &run.workspace.repositories[0];
    let branch = repo.push.as_ref().expect("producer's branch");
    let peer = d.forge.as_mut().expect("fake peer");
    peer.push_branch_with_file(repo.provider.repository, branch, path, title);
    let api::Answer::Commit(head) = peer.read(repo.provider, api::Read::Branch { branch: branch.clone() }) else {
        panic!("pushed branch")
    };
    publish_ci(d, repo.provider, head, check);
    finish_patch(d, &run, title);
}

pub(super) fn finish_patch(d: &mut Driver, run: &engine::Assignment, title: &[u8]) {
    let repo = &run.workspace.repositories[0];
    finish_run(
        d,
        run,
        tasks::TaskResult::Change {
            title: tasks::ChangeTitle::new(title.into()),
            connector: 1,
            kind: 2,
            resource: repo.tag,
            words: b"The patch is pushed.".as_slice().into(),
        },
    );
}

pub(super) fn approve(d: &mut Driver, change: u64) {
    let run = assignment(d, |a| {
        a.charter == REVIEWER && d.task(a.task).is_some_and(|task| task.requester == tasks::Party::Task(change))
    });
    finish_run(
        d,
        &run,
        tasks::TaskResult::Verdict { code: 1, fields: Box::new([]), words: b"Approved.".as_slice().into() },
    );
}

pub(super) fn home_status(d: &mut Driver, sign_in: u64, project: u32) -> &forge::StatusView {
    let watcher = Token::new(87);
    d.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in,
        subject: documents::Watched::Application {
            scope: people::ApplicationScope::Project(project),
            connector: 1,
            subject: Token::new(forge::status_subject(project)),
        },
        window: documents::Window { rows: 0, after: None },
    }));
    d.settle();
    d.delivered
        .iter()
        .rev()
        .find_map(|out| {
            if let Delivery::ForgeDocument { watcher: read, document } = out
                && *read == watcher
                && let forge::Document::Status(status) = document.as_ref()
            {
                Some(status)
            } else {
                None
            }
        })
        .expect("ordinary Home status read")
}

fn awaiting_now(wait_for_arrival: bool) -> (Driver, u64, u32, u64) {
    let story = Story {
        prelude: Box::new([roles()]),
        arrival: Arrival { triager: Some(TRIAGER.into()), ..Arrival::default() },
        ..Story::widget()
    };
    let (mut d, sign_in) = history::history_driver(&Demo { wait_for_arrival, ..demo(story) });
    start(&mut d, sign_in);
    let project = row(&d).expect("playground row").project.expect("playground project");
    let role = receipt(&d, TRIAGER);
    connect_worker(&mut d, 1);
    (d, sign_in, project, role)
}

#[test]
fn a_saved_now_releases_only_the_live_playground_attempt() {
    for (wait, before) in [(true, forge::PlaygroundState::Starting), (false, forge::PlaygroundState::Running)] {
        let (mut d, sign_in, project, role) = awaiting_now(wait);
        assert_eq!(row(&d).expect("playground row").state, before);
        save_now(&mut d, project, role);
        let run = assignment(&d, |a| a.task == role);
        assert!(
            d.store.rows.values().any(|record| matches!(record,
                engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(activity)))
                    if activity.task == role && matches!(&activity.line,
                        tasks::Line::NowWritten { attempt, line }
                            if *attempt == run.attempt && line.as_ref() == NOW.as_bytes())
            )),
            "a decoded note headline is the durable NowWritten line"
        );
        assert_eq!(row(&d).expect("playground row").state, forge::PlaygroundState::Running);
        assert_eq!(history::started(&d, 81), [&forge::StartAnswer::Running]);
        assert!(d.root.forge().playground_request().is_none(), "the early answer also retires exactly once");
        end(&mut d, sign_in);
    }
}

#[test]
fn an_expired_attempt_cannot_arrive_on_a_late_now() {
    let (mut d, sign_in, project, role) = awaiting_now(true);
    let deadline = d.root.forge().playground_config().expect("configured deadline").deadline;
    d.fire_at(deadline);
    d.settle();
    save_now(&mut d, project, role);
    assert_eq!(history::started(&d, 81), [&forge::StartAnswer::Failed(forge::StartFailure::History)]);
    assert_eq!(row(&d).expect("playground row").state, forge::PlaygroundState::Starting);
    end(&mut d, sign_in);
}

fn now_store_reply(d: &mut Driver, project: u32, role: u64) -> engine::Event {
    use jig_domain_core::engine::store;
    use jig_domain_notes::{Author, New, Scope};

    const DRAIN_STEPS: usize = 200; // The direct world's settlement bound.
    let run = assignment(d, |a| a.task == role);
    d.call(
        CHANNEL,
        role,
        run.attempt,
        1,
        engine::Call {
            completion: 1,
            position: 0,
            tool: engine::Tool::Note {
                entry: New {
                    name: 0,
                    scope: Scope::Goal { project, goal: role },
                    description: b"now".as_slice().into(),
                    body: NOW.as_bytes().into(),
                    references: skein_lib::List::with_capacity(0),
                    author: Author::Task { task: role, attempt: run.attempt },
                },
                recalled: None,
                headline: Some(NOW.as_bytes().into()),
                records: Box::new([]),
            },
        },
    );
    for _ in 0..DRAIN_STEPS {
        let pending = d.events.iter().position(|event| {
            matches!(event,
                engine::Event::Store(engine::StoreInput::Engine(store::In::Loaded {
                    result: store::Answer::Rows(store::Rows::Read { rows, .. }), ..
                })) if rows.iter().any(|row| matches!(&row.value,
                    core::Record::Notes(jig_domain_notes::Record::Entry(note)) if note.description.as_ref() == b"now"
                ))
            )
        });
        if let Some(at) = pending {
            return d.events.remove(at).expect("the held Now read");
        }
        d.advance(true);
    }
    panic!("the observer did not read the committed Now");
}

#[test]
fn reset_retires_an_outstanding_arrival_note_read() {
    let (mut d, sign_in, project, role) = awaiting_now(true);
    let late = now_store_reply(&mut d, project, role);
    application(&mut d, sign_in, 82, forge::Ask::EndPlayground, false);
    d.pump();
    d.send(late);
    d.settle();
    assert_eq!(history::started(&d, 81), [&forge::StartAnswer::NotOffered]);
    finish_forge_removal(&mut d);
    assert_eq!(row(&d), None);
}

#[test]
fn arrival_waits_for_the_owners_saved_home_brief() {
    let [chat, accept] = milestone_acts();
    let story = Story {
        prelude: Box::new([chat, accept, work(PIECE, b"change", BOARD), roles()]),
        arrival: Arrival {
            landed: Box::new([PIECE.into()]),
            triager: Some(TRIAGER.into()),
            question: Some(CONFLICT.into()),
            brief: true,
            ..Arrival::default()
        },
        ..Story::widget()
    };
    let peer = seeded_peer_with_branches(&story, Some(ARRIVAL_BRANCHES));
    let (mut d, sign_in) = history::history_driver(&Demo { wait_for_arrival: true, ..demo(story) });
    d.forge = Some(peer);
    start(&mut d, sign_in);
    let project = row(&d).expect("playground row").project.expect("project");
    let chat = open_milestone(&mut d, project, BRIEF_SLOTS);
    let change = receipt(&d, PIECE);
    let role = receipt(&d, TRIAGER);
    let goal = receipt(&d, CONFLICT);
    let milestone = receipt(&d, MILESTONE);
    save_now(&mut d, project, role);
    let question = ask_at_chat(&mut d, goal, milestone, chat, QUESTION);
    ask_by_card(&mut d, chat, goal, question);
    assert!(
        !d.delivered
            .iter()
            .any(|out| matches!(out, Delivery::Assigned { assignment, .. } if assignment.charter == STATUS)),
        "the question and Now alone do not open a brief before work lands"
    );
    d.fire_at(Duration::from_secs(1));
    d.settle();
    produce(&mut d, change, BOARD, api::Check::Passed);
    approve(&mut d, change);
    let run = assignment(&d, |a| a.charter == STATUS);
    let task = d.task(run.task).expect("status run's task");
    let tasks::Party::Task(procedure) = task.requester else { panic!("ordinary status procedure") };
    assert_eq!(
        d.task(procedure).expect("status procedure").funder,
        tasks::Funder::Pool { project, person: OWNER, period: 1 }
    );
    let spec = std::str::from_utf8(&task.spec.words).expect("status words");
    assert!(spec.contains("1 piece of work landed into main"), "{spec}");
    assert!(spec.contains(NOW), "{spec}");
    starting(&d);

    finish_run(&mut d, &run, tasks::TaskResult::Report { words: REPORT.into() });
    assert_eq!(history::started(&d, 81), [&forge::StartAnswer::Running]);
    let home = home_status(&mut d, sign_in, project);
    let brief = home.brief.as_ref().expect("Home reads the saved brief");
    assert_eq!(home.branch.as_ref(), MAIN);
    assert_eq!(brief.main, 1);
    assert_eq!(brief.points.as_ref(), [b"The board fix landed.".as_slice().into()]);
    end(&mut d, sign_in);
}

fn receipt(d: &Driver, name: &[u8]) -> u64 {
    d.root.test_playground_receipt(name).expect("bound arrival receipt")
}

pub(super) fn ask_at_chat(d: &mut Driver, goal: u64, requester: u64, chat: u64, words: &str) -> u64 {
    let run = assignment(d, |a| a.task == goal);
    let input = serde_json::json!({"target": requester, "form": "question", "words": words});
    let (answer, error) = host_tool(d, &run, 1, b"message", input.to_string().as_bytes());
    assert!(!error, "goal asks its requester: {}", String::from_utf8_lossy(&answer));
    d.settle();
    d.task(chat)
        .expect("copy chat")
        .question_lines
        .iter()
        .find(|line| line.answer.is_none())
        .expect("one question at the chat")
        .message
}

pub(super) fn ask_by_card(d: &mut Driver, chat: u64, asker: u64, question: u64) -> u64 {
    let run = assignment(d, |a| a.task == chat);
    let turn = d.task(chat).expect("chat").turn() + 1;
    let input = serde_json::json!({
        "answers": question, "kind": "implementation", "question": "How should the work proceed?",
        "why": "The choice changes the result.", "options": ["Use the first policy", "Use the alternative"], "took": 0
    });
    let (answer, error) = host_tool(d, &run, turn, b"decided", input.to_string().as_bytes());
    let text = std::str::from_utf8(&answer).expect("decided reply");
    assert!(!error && text.contains("waits for your person as task"), "{text}");
    d.settle();
    let cards = d.root.forge().chat_cards(chat);
    let [card] = cards.as_slice() else { panic!("one card: {cards:?}") };
    assert_eq!((card.asker, card.question), (asker, question));
    card.card
}

pub(super) fn relay_answer(d: &mut Driver, chat: u64, asker: u64, question: u64, words: &str) {
    let run = assignment(d, |a| a.task == chat);
    let turn = d.task(chat).expect("chat").turn() + 1;
    let input = serde_json::json!({"target": asker, "form": "answer", "question": question, "words": words});
    let (answer, error) = host_tool(d, &run, turn, b"message", input.to_string().as_bytes());
    assert!(!error, "relay the person's choice: {}", String::from_utf8_lossy(&answer));
    d.settle();
}

fn milestone_acts() -> [Act; 2] {
    [
        Act::Chat { name: COPY.into(), words: b"Plan offline work".as_slice().into(), ask_temper: false },
        Act::Accept {
            name: MILESTONE.into(),
            chat: COPY.into(),
            way: b"milestone".as_slice().into(),
            goals: Box::new([CONFLICT.into(), b"second".as_slice().into()]),
        },
    ]
}

fn open_milestone(d: &mut Driver, project: u32, slots: u32) -> u64 {
    let chat = d
        .store
        .rows
        .values()
        .find_map(|row| match row {
            engine::Record::Core(core::Record::Tasks(tasks::Stored::Live(task)))
                if task.project == project && task.flags.conversation =>
            {
                Some(task.number)
            }
            _ => None,
        })
        .expect("ordinary copy chat before its offer");
    history::make_offer(d, chat, b"Prepare the draft.\nAsks: always", slots);
    chat
}

#[test]
fn arrival_waits_for_the_chats_visible_card() {
    const SLOTS: u32 = 3; // Two accepted goals and the chat waking on a question.
    let story = Story {
        prelude: Box::new(milestone_acts()),
        arrival: Arrival { question: Some(CONFLICT.into()), ..Arrival::default() },
        ..Story::widget()
    };
    let (mut d, sign_in) = history::history_driver(&Demo { wait_for_arrival: true, ..demo(story) });
    start(&mut d, sign_in);
    let project = row(&d).expect("playground row").project.expect("created project");
    let chat = open_milestone(&mut d, project, SLOTS);
    let goal = receipt(&d, CONFLICT);
    let milestone = receipt(&d, MILESTONE);
    starting(&d);
    let question = ask_at_chat(&mut d, goal, milestone, chat, QUESTION);
    starting(&d);
    let card = ask_by_card(&mut d, chat, goal, question);
    let core = jig_domain_core::test_access::core(d.root.test_engine());
    let needs = core.people.inbox_needs(OWNER).expect("owner's needs");
    let asks: Vec<_> = needs
        .iter()
        .filter_map(|entry| match entry.kind {
            people::EntryKind::PersonTask | people::EntryKind::Question { .. } => Some((entry.task, entry.kind)),
            _ => None,
        })
        .collect();
    assert_eq!(asks, [(card, people::EntryKind::PersonTask)]);
    assert_eq!(history::started(&d, 81), [&forge::StartAnswer::Running]);
    end(&mut d, sign_in);
}

pub(super) fn start_change(d: &mut Driver, requester: u64, call: u32, kind: &str, title: &[u8]) -> u64 {
    let run = assignment(d, |a| a.task == requester);
    let input = serde_json::json!({kind: "change", "words": std::str::from_utf8(title).expect("title")});
    let (answer, error) = host_tool(d, &run, call, b"start", input.to_string().as_bytes());
    assert!(!error, "start the change: {}", String::from_utf8_lossy(&answer));
    d.settle();
    *d.task(requester).expect("requester task").delegates.last().expect("admitted change")
}

fn starting(d: &Driver) {
    assert_eq!(row(d).expect("playground row").state, forge::PlaygroundState::Starting);
    assert_eq!(history::started(d, 81), [] as [&forge::StartAnswer; 0]);
}

#[test]
fn an_intermediate_goal_merge_is_not_a_main_arrival() {
    const GOAL: &[u8] = b"goal";
    const INNER: &[u8] = b"Install the first board fix";
    let story = Story {
        prelude: Box::new([work(GOAL, b"goal", BOARD)]),
        arrival: Arrival { landed: Box::new([GOAL.into()]), ..Arrival::default() },
        ..Story::widget()
    };
    let (mut d, sign_in) = history::history_driver(&Demo { wait_for_arrival: true, ..demo(story) });
    start(&mut d, sign_in);
    let goal = receipt(&d, GOAL);
    connect_worker(&mut d, WORKER_SLOTS);
    let inner = start_change(&mut d, goal, 1, "recipe", INNER);
    let row = d.root.forge().change(inner).expect("inner change");
    let repository = row.repository;
    let branch = row.base.clone();
    // The stock inner change lands into the goal with CI and no main-branch review.
    produce(&mut d, inner, INNER, api::Check::Passed);
    let log = d.root.forge().landing_log(repository).expect("intermediate landing");
    assert_ne!(branch.as_ref(), MAIN);
    assert!(
        log.landings.iter().any(|entry| entry.branch == branch && entry.changes.iter().any(|row| row.task == inner))
    );
    starting(&d);
    end(&mut d, sign_in);
}

#[test]
fn an_approved_change_takes_its_turn_to_complete_arrival() {
    let story = Story {
        prelude: Box::new([work(TRANSLATION, b"change", TRANSLATIONS)]),
        arrival: Arrival { landing: Some(TRANSLATION.into()), ..Arrival::default() },
        ..Story::widget()
    };
    let (mut d, sign_in) = history::history_driver(&Demo { wait_for_arrival: true, ..demo(story) });
    start(&mut d, sign_in);
    let change = receipt(&d, TRANSLATION);
    connect_worker(&mut d, 1);
    produce(&mut d, change, TRANSLATIONS, api::Check::Passed);
    let project = row(&d).expect("playground row").project.expect("project");
    let panel = d
        .root
        .forge()
        .panel(change, people::ApplicationScope::Project(project), d.env.wall, &d.env.limits.forge)
        .expect("bound translation's panel");
    assert_eq!(panel.ci, temper_engine_domain_forge_change::Status::Passed);
    assert!(!d.root.forge().change_landing_in_flight(change));
    starting(&d);
    approve(&mut d, change);
    assert_eq!(history::started(&d, 81), [&forge::StartAnswer::Running]);
    end(&mut d, sign_in);
}

fn awaiting_a_land_offer(check: api::Check, waiting_now: bool) -> (Driver, u64) {
    const CHAT: &[u8] = b"translation-chat";
    let mut prelude = vec![Act::Chat { name: CHAT.into(), words: TRANSLATIONS.into(), ask_temper: false }];
    if waiting_now {
        prelude.push(roles());
    }
    prelude.push(Act::Accept {
        name: TRANSLATION.into(),
        chat: CHAT.into(),
        way: b"land".as_slice().into(),
        goals: Box::new([]),
    });
    let story = Story {
        prelude: prelude.into_boxed_slice(),
        arrival: Arrival {
            landing: Some(TRANSLATION.into()),
            triager: waiting_now.then(|| TRIAGER.into()),
            ..Arrival::default()
        },
        ..Story::widget()
    };
    let (mut d, sign_in) = history::history_driver(&Demo { wait_for_arrival: true, ..demo(story) });
    start(&mut d, sign_in);
    let project = row(&d).expect("playground row").project.expect("project");
    let chat = history::from_words(&d, project, TRANSLATIONS).number;
    history::land_offer(&mut d, chat, TRANSLATIONS, check);
    (d, sign_in)
}

#[test]
fn a_land_offer_checking_its_head_completes_arrival_without_a_turn() {
    let (mut d, sign_in) = awaiting_a_land_offer(api::Check::Pending, false);
    let (task, translation) =
        d.root.forge().changes().find(|(_, row)| row.title.as_ref() == TRANSLATIONS).expect("translation change");
    assert!(matches!(translation.change.state, temper_engine_domain_forge_change::State::Checking { .. }));
    assert!(!d.root.forge().change_landing_in_flight(*task));
    assert_eq!(history::started(&d, 81), [&forge::StartAnswer::Running]);
    end(&mut d, sign_in);
}

#[test]
fn held_and_terminal_land_offers_do_not_complete_arrival() {
    use temper_engine_domain_forge_change::{Cause, Hold, State};
    for terminal in [false, true] {
        let (mut d, sign_in) = awaiting_a_land_offer(api::Check::Pending, true);
        let task = receipt(&d, TRANSLATION);
        let role = receipt(&d, TRIAGER);
        let project = row(&d).expect("playground row").project.expect("project");
        let mut row = d.root.forge().change(task).expect("bound translation").clone();
        row.change.state = if terminal {
            State::Ended
        } else {
            State::Held { was: Box::new(row.change.state), hold: Hold::new(Cause::Stalled, d.env.wall) }
        };
        // Install the retained phase as a fixture; Change would try to register it again.
        d.send(engine::Event::Forge(Box::new(forge::Event::Restore { record: forge::Stored::Change(Box::new(row)) })));
        d.settle();
        save_now(&mut d, project, role);
        starting(&d);
        end(&mut d, sign_in);
    }
}

#[test]
fn cursor_arrival_requires_pending_ci_from_the_named_role() {
    use forge::playground_story::Triaged;
    let story = Story {
        prelude: Box::new([roles(), work(PIECE, b"change", CURSOR)]),
        arrival: Arrival {
            checking: Some(Triaged { role: TRIAGER.into(), title: CURSOR.into() }),
            ..Arrival::default()
        },
        ..Story::widget()
    };
    let (mut d, sign_in) = history::history_driver(&Demo { wait_for_arrival: true, ..demo(story) });
    start(&mut d, sign_in);
    let role = d.root.test_playground_receipt(TRIAGER).expect("bound triager");
    let other = d.root.test_playground_receipt(PIECE).expect("same title, not from the triager");
    connect_worker(&mut d, WORKER_SLOTS);
    produce(&mut d, other, CURSOR, api::Check::Pending);
    starting(&d);

    let approved = start_change(&mut d, role, 1, "way", CURSOR);
    produce(&mut d, approved, CURSOR, api::Check::Passed);
    approve(&mut d, approved);
    starting(&d);

    let checking = start_change(&mut d, role, 2, "way", CURSOR);
    produce(&mut d, checking, CURSOR, api::Check::Pending);
    assert_eq!(history::started(&d, 81), [&forge::StartAnswer::Running]);
    end(&mut d, sign_in);
}
