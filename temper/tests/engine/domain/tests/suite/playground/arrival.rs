//! Ordinary worker receipts and Home reads used by the laid playground stories.
use super::*;
use history::CHANNEL;
use jig_domain_core::{documents, tasks};
use skein_forge::api;
use temper_engine_domain_world::{host_tool::host_tool, observed_run::ObservedRun};

const PRODUCER: u32 = 2;
const REVIEWER: u32 = 4;

#[track_caller]
pub(super) fn assignment(d: &Driver, which: impl Fn(&engine::Assignment) -> bool) -> engine::Assignment {
    delivered(d, which).0.clone()
}

#[track_caller]
pub(super) fn observed(d: &Driver, which: impl Fn(&engine::Assignment) -> bool) -> ObservedRun {
    let (assignment, fitted) = delivered(d, which);
    ObservedRun::from_delivery(assignment, fitted)
}

#[track_caller]
fn delivered(d: &Driver, which: impl Fn(&engine::Assignment) -> bool) -> (&engine::Assignment, &engine::FittedCharter) {
    d.delivered
        .iter()
        .rev()
        .find_map(|value| match value {
            Delivery::Assigned { assignment, fitted, .. } if which(assignment) => {
                Some((assignment.as_ref(), fitted.as_ref()))
            }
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
            raised: Box::new([]),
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
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 1,
            fields: Box::new([]),
            words: b"Approved.".as_slice().into(),
        },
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

pub(super) fn start_change(d: &mut Driver, requester: u64, call: u32, kind: &str, title: &[u8]) -> u64 {
    let run = assignment(d, |a| a.task == requester);
    let input = serde_json::json!({kind: "change", "words": std::str::from_utf8(title).expect("title")});
    let (answer, error) = host_tool(d, &run, call, b"start", input.to_string().as_bytes());
    assert!(!error, "start the change: {}", String::from_utf8_lossy(&answer));
    d.settle();
    *d.task(requester).expect("requester task").delegates.last().expect("admitted change")
}
