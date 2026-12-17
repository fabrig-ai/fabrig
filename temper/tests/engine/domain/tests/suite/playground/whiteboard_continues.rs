//! Ordinary continuations after Whiteboard opens (temper/docs/design/protocol/setup/playground-laying.md, 4 and 6).
use super::{Driver, core, engine, history, laid, whiteboard::load_whiteboard};
use core::tasks as t;
use jig_domain_contract::ops::{Batch, MessageKind, Op, party};
use jig_domain_host::LinkUp;
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_forge::api;
use skein_lib::{Duration, Time, Token};
use smith_agent_world::{World, backend::Typed, messages_referee::Seen};
use smith_domain_run::{Answer, HostAnswer, HostReply, outcome::Declared};
use smith_domain_session::llm::{Block, Role};
use temper_engine_domain_forge::{
    self as forge, history as land_history,
    playground_story::{PieceState, SeedFile},
};
use temper_engine_domain_forge_change::State;
use temper_engine_domain_world::{host_tool::host_tool, protocol};
use temper_engine_smith::ChangeResource;
use temper_fake::{llm, whiteboard::Screenplay};

const MERGE_FILE: &[u8] = b"client/src/sync/merge.ts";
const CURSOR: &[u8] = b"cursor";
const JAPANESE: &[u8] = b"japanese";
const CURSOR_FILE: &[u8] = b"client/src/ui/cursors.ts";
const JAPANESE_FILE: &[u8] = b"client/src/i18n/ja.json";
const README: &[u8] = b"README.md";
const MODEL: &[u8] = br#"{"listen":{"socket":"127.0.0.1:0"},"key":"/whiteboard/model-key","tls":null,"models":[{"name":"demo","window":1048576,"output":8192}],"cued":[],"asked":[],"otherwise":[]}"#;

#[test]
fn whiteboard_answers_the_question_lands_the_goal_and_runs_its_dependent() {
    let (mut driver, numbers, screenplay) = super::whiteboard::lay_whiteboard_with_merge();
    let conflict = laid::task(&numbers, b"conflict");
    let presence = laid::task(&numbers, b"offline-peers");
    let chat = laid::task(&numbers, b"offline-chat");
    let model = model(&screenplay);
    let mut worker = connect(&mut driver);
    let card = numbers.card(b"conflict").expect("laid card");
    laid::answer_person_card(&mut driver, 96, card, b"Keep the last move");
    let holder = super::arrival::assignment(&driver, |run| run.task == chat);
    play(&mut driver, &model, &holder, None);
    let run = super::arrival::assignment(&driver, |run| run.task == conflict);
    assert!(
        run.messages
            .iter()
            .any(|message| message.words.as_ref()
                == b"Keep the last move\n\nUse that policy in the change for this goal.")
    );
    let answered_attempt = run.attempt;
    play(&mut driver, &model, &run, None);
    let inner = delegated_change(&driver, conflict, b"Merge concurrent moves");
    let change = driver.task(inner).expect("the new change");
    assert!(contains(&change.spec.words, b"Chosen policy: keep-last\n"));
    let deadline = driver.env.now.saturating_add(Duration::from_secs(180));
    loop {
        if let Some(run) = worker.next(&driver) {
            if run.task == chat || (run.task == conflict && run.attempt == answered_attempt) {
                continue; // Driving the goal does not require the holder's own turn.
            }
            let patch = if run.charter != 2 {
                None
            } else if child_of(&driver, &run, inner) {
                Some(MERGE_FILE)
            } else {
                panic!("unexpected producer T{} before the dependent runs", run.task);
            };
            if run.task == presence {
                play(&mut driver, &model, &run, None);
                let _presence_change = delegated_change(&driver, presence, b"Label disconnected peers");
                break;
            }
            play(&mut driver, &model, &run, patch);
        } else {
            next_deadline(&mut driver, deadline);
        }
    }
    no_holds(&driver, "question and dependent");
    close_unrelated_pulls(&mut driver, &numbers, &[JAPANESE, CURSOR], deadline);
}

#[test]
fn whiteboard_cursor_fix_lands_after_its_laid_ci() {
    land_cursor(load_whiteboard());
}

#[test]
fn whiteboard_started_cursor_fix_lands_after_its_laid_ci() {
    land_cursor(super::whiteboard::lay_whiteboard_after_start());
}

fn land_cursor(
    (mut driver, numbers, screenplay): (Driver, temper_engine_domain_settings::playground::laying::Numbers, Screenplay),
) {
    let cursor = laid::task(&numbers, CURSOR);
    assert_eq!(laid_patch(&screenplay, CURSOR).path.as_ref(), CURSOR_FILE);
    let mut worker = connect(&mut driver);
    let model = model(&screenplay);
    let review = continue_landing(&mut driver, &model, &mut worker, cursor, Duration::from_secs(300));
    let review = review.expect("cursor requires its reviewer");
    assert!(matches!(super::laid_landed::ending(&driver, review), t::TaskResult::Verdict { code: 1, .. }));
    no_holds(&driver, "cursor fix");
}

#[test]
fn whiteboard_translations_land_and_the_chat_hears() {
    let (mut driver, numbers, screenplay) = load_whiteboard();
    let japanese = laid::task(&numbers, JAPANESE);
    let chat = laid::task(&numbers, b"japanese-chat");
    assert_eq!(laid_patch(&screenplay, JAPANESE).path.as_ref(), JAPANESE_FILE);
    let mut worker = connect(&mut driver);
    let model = model(&screenplay);
    let _review = continue_landing(&mut driver, &model, &mut worker, japanese, Duration::from_secs(120));
    let words = b"How did that landing go?";
    say(&mut driver, chat, words);
    let run = super::arrival::assignment(&driver, |run| run.task == chat);
    let turns = play(&mut driver, &model, &run, None);
    assert_eq!(reply_text(&turns), b"Japanese board labels landed on main.");
    no_holds(&driver, "translations and their chat");
    close_unrelated_pulls(&mut driver, &numbers, &[CURSOR], Time::from_nanos(Duration::from_secs(120).as_nanos()));
}

#[test]
fn whiteboard_translations_land_when_main_moves_during_their_checks() {
    land_translations_after_main_moves(false);
}

#[test]
fn whiteboard_translations_land_when_main_moves_after_their_checks() {
    land_translations_after_main_moves(true);
}

/// Main moves under the laid "Land this" change, as another landing or a push moves it on a box.
fn land_translations_after_main_moves(checked: bool) {
    let (mut driver, numbers, screenplay) = super::whiteboard::lay_whiteboard_with_merge();
    let japanese = laid::task(&numbers, JAPANESE);
    let mut worker = connect(&mut driver);
    let within = Duration::from_secs(240);
    let readme = b"# Whiteboard\n\nDraw together, even offline, in any language.\n".as_slice();
    if checked {
        // Main moves once the last check passes, before the change hears of it.
        let State::Checking { head } = driver.store.change(japanese).expect("laid change").change.state else {
            panic!("laid checking state")
        };
        while check_status(&mut driver, head, b"e2e").state != raw::Check::Passed {
            next_deadline(&mut driver, Time::ZERO.saturating_add(within));
        }
        assert!(matches!(driver.store.change(japanese).expect("checking change").change.state, State::Checking { .. }));
    } else {
        // Main moves while the unit job still runs; the change updates and checks its new head.
        advance(&mut driver, Time::ZERO.saturating_add(Duration::from_secs(30)));
    }
    move_main(&mut driver, README, readme);
    let model = model(&screenplay);
    let cursor = laid::task(&numbers, CURSOR);
    // The translations can land before the cursor's reviewer is assigned.
    let review = worker.review_until(&mut driver, &model, cursor, Time::ZERO.saturating_add(within), |d, reviewed| {
        landed(d, japanese) && (checked || reviewed.is_some())
    });
    if !checked {
        assert_one_review(&driver, review.expect("cursor's reviewer runs beside the translations"));
    }
    no_holds(&driver, "translations after main moved");
    if driver.task(cursor).is_some() {
        let cleanup = driver.env.now.saturating_add(within);
        close_unrelated_pulls(&mut driver, &numbers, &[CURSOR], cleanup);
    } else {
        // The parallel review can finish in time for the cursor to land before cleanup.
        let cursor = driver.store.change(cursor).expect("settled cursor change");
        let State::Landed { merge, .. } = cursor.change.state else {
            panic!("the cursor is gone without landing: {:?}", cursor.change.state);
        };
        laid::assert_landing(&driver, cursor.repository, laid::MAIN, merge, cursor.task);
    }
}

fn assert_one_review(driver: &Driver, review: u64) {
    // An attempt number is deployment-wide, not a count of this task's starts.
    let starts = driver.store.rows.values().filter(|row| {
        matches!(row, engine::Record::Core(core::Record::Tasks(t::Stored::Activity(line)))
            if line.task == review && matches!(line.line, t::Line::RunBegan { .. }))
    });
    assert_eq!(starts.count(), 1, "one run for the cursor reviewer");
    assert!(matches!(super::laid_landed::ending(driver, review), t::TaskResult::Verdict { code: 1, .. }));
}

#[test]
fn whiteboard_queue_lands_translations_then_cursor_after_a_push_to_main() {
    let (mut driver, numbers, screenplay) = super::whiteboard::lay_whiteboard_with_merge();
    let japanese = laid::task(&numbers, JAPANESE);
    let cursor = laid::task(&numbers, CURSOR);
    let mut worker = connect(&mut driver);
    let model = model(&screenplay);
    // Withhold the merge so both laid changes can reach the same queue.
    driver.root.hold_landings(true);
    let review = worker.review_until(
        &mut driver,
        &model,
        cursor,
        Time::ZERO.saturating_add(Duration::from_secs(240)),
        |d, _| matches!(d.store.change(cursor).expect("cursor change").change.state, State::Queued { .. }),
    );
    assert_one_review(&driver, review.expect("cursor requires its reviewer"));

    let readme = b"# Whiteboard\n\nDraw together, even offline, in any language.\n";
    move_main(&mut driver, README, readme);
    let deadline = driver.env.now.saturating_add(Duration::from_secs(90));
    driver.root.hold_landings(false);
    driver.settle();
    worker.review_until(&mut driver, &model, cursor, deadline, |d, _| landed(d, japanese));
    worker.review_until(&mut driver, &model, cursor, deadline, |d, _| landed(d, cursor));
    no_holds(&driver, "the queue after main moved");
}

pub(super) fn assert_pull_update(driver: &Driver, task: u64, base: api::Commit) {
    use land_history::{Job, UpdateOutcome, What};
    let mut updated = false;
    for record in driver.store.rows.values() {
        let engine::Record::Forge { row, .. } = record else { continue };
        let forge::Stored::HistoryEvent(event) = row.as_ref() else { continue };
        if event.change == task {
            assert!(!matches!(event.what, What::Job { job: Job::Merge, .. }), "no merge job for T{task}");
            updated |=
                event.base == Some(base) && matches!(event.what, What::Updated { outcome: UpdateOutcome::Updated, .. });
        }
    }
    assert!(updated, "the forge updated T{task}'s pull onto the moved main");
}

/// Push one file to main outside temper, as a person would; the forge's hook follows on its own clock.
fn move_main(driver: &mut Driver, path: &[u8], content: &[u8]) -> api::Commit {
    let home = driver.root.project_home(laid::PROJECT).expect("Whiteboard home");
    let name: Box<[u8]> = [home.owner.as_ref(), b"/", &home.name].concat().into();
    let stand = driver.forge.as_mut().expect("forge");
    let (forge, env) = stand.laying();
    let tip = forge.branch(&name, laid::MAIN).expect("main's tip");
    let files = forge
        .object(tip)
        .expect("main's tree")
        .tree
        .iter()
        .filter(|(at, _)| at.as_ref() != path)
        .map(|(at, bytes)| raw::File { path: at.clone(), content: bytes.clone() })
        .chain([raw::File { path: path.into(), content: content.into() }])
        .collect();
    let head = fake::commit_tree(forge, &env.limits, Some(tip), None, files, b"Edit on main").expect("main commit");
    let reply = Token::new(230);
    let mut out = skein_lib::Queue::uncapped();
    let git = raw::Git::Push { branch: laid::MAIN.into(), commit: head, expected: Some(tip) };
    fake::step(
        forge,
        env,
        fake::Event::Call {
            reply_to: skein_lib::ReplyTo::new(reply),
            user: 1,
            repository: name,
            op: raw::Op::Git(git),
        },
        &mut out,
    );
    fake::fire(forge, env, &mut out);
    let answer = out.iter().find_map(|out| match out {
        fake::Request::Reply { to, result } if *to == skein_lib::ReplyTo::new(reply) => Some(result),
        _ => None,
    });
    assert!(matches!(answer, Some(Ok(raw::Answer::Pushed(raw::Pushed::Pushed)))), "pushed to main: {answer:?}");
    forge.reclaim();
    let stand = driver.forge.as_ref().expect("forge");
    let hints: Vec<_> = out.iter().filter_map(|hook| stand.hint(hook)).collect();
    for hint in hints {
        driver.send(hint);
    }
    driver.settle();
    fake::commit_bytes(head)
}

#[test]
fn whiteboard_ask_temper_answers_a_fresh_opening() {
    const ASK_CHARTER: u32 = 11;
    let (mut driver, _, screenplay) = load_whiteboard();
    connect(&mut driver);
    let words = b"What can I configure through you, and what is set in whiteboard's .temper/ files instead?";
    let ask = driver.chat_ask(laid::PROJECT, words);
    let Some(Op::Create { batch: Batch::People(mut batch) }) = ask.ops.into_boxed().into_iter().next() else {
        panic!("one person starts a chat")
    };
    batch[0].executor = party::TaskExecutor::Agent { charter: ASK_CHARTER };
    batch[0].flags.ended_by = party::EndedBy::Requester;
    laid::person_act(&mut driver, 96, Op::Create { batch: Batch::People(batch) });
    let run = super::arrival::assignment(&driver, |run| run.charter == ASK_CHARTER);
    let turns = play(&mut driver, &model(&screenplay), &run, None);
    assert!(reply_text(&turns).starts_with(b"How whiteboard's work runs lives in its .temper/ files"));
    no_holds(&driver, "Ask temper chat");
}

fn close_unrelated_pulls(
    driver: &mut Driver,
    numbers: &temper_engine_domain_settings::playground::laying::Numbers,
    names: &[&[u8]],
    deadline: Time,
) {
    // Close unrelated pulls only after the story's assertions, so the
    // restart oracle does not continue a different landing story. No
    // worker is driving their catch-up jobs during this cleanup.
    for (index, name) in names.iter().enumerate() {
        let task = laid::task(numbers, name);
        assert!(driver.task(task).is_some());
        let key = 97 + u8::try_from(index).expect("two unrelated pieces at most");
        laid::person_act(
            driver,
            key,
            Op::Cancel { task, reason: b"Story observed".as_slice().into(), grace: Some(Duration::ZERO) },
        );
        let mut stopped = Vec::new();
        while driver.task(task).is_some_and(|row| matches!(row.phase, t::Phase::Closing(_))) {
            if !stop_closing_runs(driver, &mut stopped) {
                next_deadline(driver, deadline);
            }
        }
        assert!(driver.task(task).is_none(), "the unrelated pull T{task} was closed");
    }
    assert_no_holds(driver, "restart cleanup");
}

/// Answer each run a close is stopping, once, as the worker does on a stop:
/// the scripted worker plays only the runs its story drives.
fn stop_closing_runs(driver: &mut Driver, stopped: &mut Vec<(u64, u64)>) -> bool {
    let closing: Vec<_> = driver
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            engine::Record::Core(core::Record::Tasks(t::Stored::Live(row))) => match row.phase {
                t::Phase::Closing(t::Closing { stage: t::Stage::Run { attempt }, .. }) => Some((row.number, attempt)),
                _ => None,
            },
            _ => None,
        })
        .filter(|run| !stopped.contains(run))
        .collect();
    for &(task, attempt) in &closing {
        driver.answer(history::CHANNEL, task, attempt, 0, t::End::Parked, engine::Parts::none());
        driver.settle();
    }
    stopped.extend_from_slice(&closing);
    !closing.is_empty()
}

fn say(driver: &mut Driver, task: u64, words: &[u8]) {
    laid::person_act(driver, 96, Op::Message { task, kind: MessageKind::Words, words: words.into() });
}

/// The text of the one assistant reply the run saved.
fn reply_text(turns: &[smith_domain::Turn]) -> &[u8] {
    let [turn] = turns else { panic!("one new turn, got {}", turns.len()) };
    let replies: Vec<_> = turn.messages.iter().filter(|words| words.role == Role::Assistant).collect();
    let [reply] = replies.as_slice() else { panic!("one assistant reply: {replies:?}") };
    let [Block::Text { text, .. }] = reply.content.as_ref() else { panic!("one text block: {reply:?}") };
    text
}

/// The one file a laid piece's checking head edits.
fn laid_patch<'a>(screenplay: &'a Screenplay, name: &[u8]) -> &'a SeedFile {
    let piece = screenplay.arrival().pieces.iter().find(|piece| piece.name.as_ref() == name).expect("checking piece");
    let PieceState::Checking { files, .. } = &piece.state else { panic!("piece must be laid checking") };
    let [patch] = files.as_ref() else { panic!("the change edits one file") };
    patch
}

fn check_status(driver: &mut Driver, head: api::Commit, context: &[u8]) -> raw::Status {
    let home = driver.root.project_home(laid::PROJECT).expect("Whiteboard home");
    let name = [home.owner.as_ref(), b"/", &home.name].concat();
    let (forge, env) = driver.forge.as_mut().expect("forge").laying();
    let commit = fake::commit_count(&head).expect("fake head");
    let Ok(raw::Answer::Statuses(statuses)) = forge.inspect(&env.limits, &name, &raw::Read::Statuses { commit }) else {
        panic!("statuses of the checking head")
    };
    statuses.into_vec().into_iter().find(|status| status.context.as_ref() == context).expect("running status")
}

fn continue_landing(
    driver: &mut Driver,
    model: &llm::Document,
    worker: &mut Worker,
    task: u64,
    within: Duration,
) -> Option<u64> {
    worker.review_until(driver, model, task, Time::ZERO.saturating_add(within), |d, _| landed(d, task))
}

fn landed(driver: &Driver, task: u64) -> bool {
    matches!(driver.store.change(task).expect("checking change").change.state, State::Landed { .. })
}

fn model(screenplay: &Screenplay) -> llm::Document {
    llm::Document::decode_with_scripts(MODEL, Some(screenplay.scripts()))
        .expect("expanded Whiteboard scripts")
        .with_strict(true)
}

struct Worker(usize);

fn connect(driver: &mut Driver) -> Worker {
    driver.use_service_window_text();
    // Match the forge-route fixture's credential lease for multi-minute stories.
    history::connect_worker_for(driver, 4, Duration::from_secs(3600));
    Worker(driver.delivered.len())
}

impl Worker {
    fn review_until(
        &mut self,
        driver: &mut Driver,
        model: &llm::Document,
        change: u64,
        deadline: Time,
        done: impl Fn(&Driver, Option<u64>) -> bool,
    ) -> Option<u64> {
        let mut reviewed = None;
        loop {
            // Take assignments even at the tick that ends the landing wait.
            while let Some(run) = self.next(driver) {
                if child_of(driver, &run, change) {
                    assert!(reviewed.replace(run.task).is_none(), "one reviewer assignment for T{change}");
                    play(driver, model, &run, None);
                }
            }
            if done(driver, reviewed) {
                assert!(driver.env.now <= deadline, "Whiteboard was late");
                return reviewed;
            }
            next_deadline(driver, deadline);
        }
    }

    fn next(&mut self, driver: &Driver) -> Option<engine::Assignment> {
        while let Some(out) = driver.delivered.get(self.0) {
            self.0 += 1;
            if let engine::Delivery::Assigned { assignment, .. } = out {
                return Some(assignment.as_ref().clone());
            }
        }
        None
    }
}

fn scripted_worker(
    driver: &mut Driver,
    model: &llm::Document,
    run: &engine::Assignment,
    edit: Option<&[u8]>,
) -> (World, smith_agent_world::Settings, smith_protocol_channel::Endpoints) {
    let (mut settings, endpoints, mut start) = laid::scripted_start(run);
    let mut disk = temper_fake_checkout::Checkout::new();
    if start.charter.outcome.change.is_some() || start.charter.grants.deliver.is_some() {
        let repo = &run.workspace.repositories[0];
        if let Some(path) = edit {
            let at = checkout_head(driver, repo);
            let parent = path.iter().rposition(|byte| *byte == b'/').expect("patch parent directory");
            disk.mkdir(&path[..parent]);
            let (forge, _) = driver.forge.as_mut().expect("forge").laying();
            let at = skein_fake_forge_domain::commit_count(&at).expect("fake checkout commit");
            if let Some(bytes) = forge.object(at).expect("source tree").tree.get(path) {
                disk.write(path, bytes);
            }
        }
        start.workspace = Some(smith_domain_run::Workspace {
            directories: Box::new([smith_domain_run::Directory {
                results: None,
                hooks: None,
                host: b"/work".as_slice().into(),
                name: repo.name.clone(),
                root: Token::new(disk.root(b"")),
                writable: true,
                git: true,
                conflicts: Box::new([]),
            }]),
        });
    }
    settings.provider = model.limits();
    let backend = Typed::with_domain(&settings, model.domain(settings.seed));
    let mut agent = World::with_selected_backend(
        &settings,
        None,
        Box::new([]),
        None,
        disk,
        backend,
        None,
        Some(smith_domain::Event::Start(start)),
    );
    agent.enable_parent_host_batches();
    agent.enable_parent_deliveries();
    agent.acknowledge_each_turn();
    (agent, settings, endpoints)
}

fn play(
    driver: &mut Driver,
    model: &llm::Document,
    run: &engine::Assignment,
    edit: Option<&[u8]>,
) -> Vec<smith_domain::Turn> {
    let (mut agent, settings, endpoints) = scripted_worker(driver, model, run, edit);
    let mut turns = Vec::new();
    let mut observed = 0;
    let mut resource = None;
    let origin = driver.env.now;
    loop {
        let done = agent.drive(laid::SCRIPT_STEPS);
        let at = origin.saturating_add(agent.now().saturating_since(Time::ZERO));
        advance(driver, at);
        for (_, seen) in &agent.messages_seen()[observed..] {
            if let Seen::Turn { number, opens_window, read, spent, turn } = seen {
                let up = laid::encode_turn(&settings, &endpoints, *number, *opens_window, *read, *spent, turn);
                turns.push(turn.as_ref().clone());
                driver.send(protocol::up(
                    history::CHANNEL,
                    LinkUp::Turn { run: Token::new(run.task), attempt: Token::new(run.attempt), turn: up },
                    engine::Parts::none(),
                ));
                driver.settle();
            }
        }
        observed = agent.messages_seen().len();
        if done {
            break;
        }
        if let Some(submission) = agent.delivery_submissions().last().filter(|_| resource.is_none()) {
            let owner = submission.owner;
            let path = edit.expect("change's declared file");
            let bytes = agent.delivery_checkout(owner).content(path).expect("agent's written file");
            resource = Some(push(driver, run, path, bytes));
            agent.return_delivery(owner, smith_agent_world::delivered()).expect("answer the checked push");
            continue;
        }
        let calls = agent.pending_host_calls();
        assert!(!calls.is_empty(), "Smith must be waiting for Temper at T{}", run.task);
        let calls = calls
            .into_iter()
            .map(|call| (call.relay, call.tool.clone(), call.input.bytes().to_vec()))
            .collect::<Vec<_>>();
        for (relay, tool, input) in calls {
            let completion = u32::try_from(driver.delivered.len()).expect("bounded fixture deliveries");
            let (words, error) = host_tool(driver, run, completion, &tool, &input);
            assert!(!error, "T{} {}: {}", run.task, String::from_utf8_lossy(&tool), String::from_utf8_lossy(&words));
            agent
                .return_host_reply(relay, HostReply::Answered(HostAnswer::new(words, error).expect("host reply fits")))
                .expect("answer the agent's call");
            driver.settle();
        }
    }
    match agent.answer() {
        Answer::Accepted { outcome, .. } => assert_eq!(matches!(outcome, Declared::Change(_)), resource.is_some()),
        Answer::Parked { budget: None, .. } => assert!(resource.is_none()),
        answer => panic!(
            "Whiteboard T{} charter {}: {answer:?} ({})",
            run.task,
            run.charter,
            String::from_utf8_lossy(agent.answer_detail())
        ),
    }
    let terminal = temper_engine_smith::result(agent.into_answer(), resource).expect("Temper's run terminal");
    driver.answer(history::CHANNEL, run.task, run.attempt, terminal.cumulative, terminal.end, engine::Parts::none());
    driver.settle();
    turns
}

fn checkout_head(driver: &mut Driver, repo: &engine::ForgeRepository) -> api::Commit {
    match &repo.start {
        engine::ForgeStart::Commit(head) => *head,
        engine::ForgeStart::Base(branch) | engine::ForgeStart::Branch(branch) => {
            laid::branch_tip(driver, repo.provider, branch)
        }
        start => panic!("unexpected checkout for the merge implementer: {start:?}"),
    }
}

fn push(driver: &mut Driver, run: &engine::Assignment, path: &[u8], bytes: &[u8]) -> ChangeResource {
    super::tours::push_files(driver, run, b"Whiteboard edit", &[(path, bytes)]);
    driver.settle();
    let repo = &run.workspace.repositories[0];
    ChangeResource { connector: 1, kind: 2, resource: repo.tag }
}

fn delegated_change(driver: &Driver, goal: u64, title: &[u8]) -> u64 {
    driver
        .task(goal)
        .expect("live goal")
        .delegates
        .iter()
        .copied()
        .find(|task| {
            driver
                .task(*task)
                .is_some_and(|change| change.spec.words.split(|byte| *byte == b'\n').next() == Some(title))
        })
        .unwrap_or_else(|| panic!("T{goal} starts {}", String::from_utf8_lossy(title)))
}

fn child_of(driver: &Driver, run: &engine::Assignment, task: u64) -> bool {
    driver.task(run.task).is_some_and(|child| child.requester == t::Party::Task(task))
}

fn advance(driver: &mut Driver, to: Time) {
    while let Some(next) = deadline(driver).filter(|next| *next < to) {
        assert!(next > driver.env.now, "the settled world must advance to its next deadline");
        step_at(driver, next);
    }
    step_at(driver, to);
}

fn step_at(driver: &mut Driver, to: Time) {
    driver.advance_to(to);
    let (_, env) = driver.forge.as_mut().expect("forge").laying();
    env.now = to;
    env.wall = driver.env.wall;
    driver.settle();
}

fn deadline(driver: &mut Driver) -> Option<Time> {
    let engine = driver.root.next_deadline(&driver.env);
    let (forge, _) = driver.forge.as_mut().expect("forge").laying();
    skein_lib::earliest(engine, forge.next_deadline())
}

fn next_deadline(driver: &mut Driver, limit: Time) {
    assert!(
        driver.env.now < limit,
        "Whiteboard did not continue before {limit:?}: {:?}",
        driver
            .root
            .forge()
            .changes()
            .filter(|(_, row)| driver.task(row.task).is_some())
            .map(|(task, row)| (task, &row.change.state))
            .collect::<Vec<_>>()
    );
    let next = deadline(driver).unwrap_or(limit).min(limit);
    assert!(next > driver.env.now, "the settled world must advance to its next deadline");
    step_at(driver, next);
}

fn contains(words: &[u8], part: &[u8]) -> bool {
    skein_lib::bytes::find(words, part).is_some()
}

fn no_holds(driver: &Driver, story: &str) {
    assert_no_holds(driver, story);
    eprintln!("Whiteboard {story}: {} ms from arrival", driver.env.now.saturating_since(Time::ZERO).as_millis());
}

pub(super) fn assert_no_holds(driver: &Driver, story: &str) {
    for (task, row) in driver.root.forge().changes() {
        assert!(
            !matches!(row.change.state, State::Held { .. }),
            "{story}: change T{task} ({}) of {:?} is {:?}",
            String::from_utf8_lossy(&row.title),
            row.goal,
            row.change.state
        );
    }
    for record in driver.store.rows.values() {
        if let engine::Record::Core(core::Record::Tasks(t::Stored::Live(task))) = record {
            assert!(!matches!(task.phase, t::Phase::Held { .. }), "{story}: T{} is {:?}", task.number, task.phase);
        }
    }
}
