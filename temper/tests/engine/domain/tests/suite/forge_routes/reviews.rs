//! A change's agents read the forge at their own repository.
use super::*;
use jig_domain_core::test_access;
use skein_forge::api::{Answer, Error, Read};

const CHANNEL: Token = Token::new(7);
const MAX_TICKS: u32 = 200;
const FILE: &[u8] = b"file";
const CONTENT: &[u8] = b"review this diff";

fn read(
    world: &mut World,
    run: &engine::Assignment,
    number: u32,
    repository: skein_forge::api::Repository,
    read: Read,
) -> Result<Answer, Error> {
    match read_answer(world, run, number, repository, read) {
        engine::CallAnswer::ForgeRead(result) => *result,
        answer => panic!("forge answer: {answer:?}"),
    }
}

fn read_answer(
    world: &mut World,
    run: &engine::Assignment,
    number: u32,
    repository: skein_forge::api::Repository,
    read: Read,
) -> engine::CallAnswer {
    let before = world.answers.len();
    ask_read(world, run, number, repository, read);
    for _ in 0..MAX_TICKS {
        world.tick();
        if let Some(answer) = world.answers.get(before) {
            return answer.clone();
        }
    }
    panic!("forge read was not answered");
}

pub(crate) fn next_assignment(world: &mut World, index: usize) -> engine::Assignment {
    for _ in 0..MAX_TICKS {
        world.tick();
        if let Some(run) = world.assigned.get(index) {
            return run.clone();
        }
    }
    panic!("delegate {index} was not assigned: {:?}", world.answers);
}

pub(super) fn produce(world: &mut World, producer: &engine::Assignment, branch: &[u8]) -> [u8; 32] {
    let parent = world.fake.branch(b"org/repo", branch).unwrap_or_else(|| world.main_tip());
    let head = world.worker_commit(parent, FILE, CONTENT);
    world.run_push(producer, branch, head, 1);
    let event = world.protocol.answer(
        CHANNEL,
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    translate::commit(head)
}

pub(super) fn review_world() -> (World, engine::Assignment, [u8; 32]) {
    review_in(review_fixture())
}

fn review_fixture() -> World {
    World::configured_policy(true, true, false, 1000, Gate { agent: true, ..Gate::default() }, None)
}

fn review_in(world: World) -> (World, engine::Assignment, [u8; 32]) {
    let (world, _, producer, branch) = change_world_in(world, Change::default());
    review_production(world, &producer, &branch)
}

fn review_production(
    mut world: World,
    producer: &engine::Assignment,
    branch: &[u8],
) -> (World, engine::Assignment, [u8; 32]) {
    let head = produce(&mut world, producer, branch);
    let reviewer = next_assignment(&mut world, 2);
    (world, reviewer, head)
}

fn review_read_budget(pending: u32, reserve: u32) -> (World, engine::Assignment, [u8; 32]) {
    review_in(review_read_world(pending, reserve))
}

fn review_read_world(pending: u32, reserve: u32) -> World {
    let world = World::configured_policy(true, true, false, 1000, Gate { agent: true, ..Gate::default() }, None);
    let mut client = world.env.limits.forge.client;
    client.pending = pending;
    client.calls = pending.min(client.calls);
    client.reserve = reserve;
    world.with_forge_client(client)
}

#[test]
fn a_change_keeps_its_producing_and_review_charters_after_configuration_changes() {
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate { agent: true, ..Gate::default() },
        None,
        StoryLimits { forge_charter: Some(2), ..StoryLimits::default() },
    );
    let (mut world, _, producer, branch) = change_world_in(world, Change::default());
    assert_eq!(producer.charter, 2);
    let change = requester(&world, producer.task);
    assert_eq!(change_row(&world, change).producing_charter, 2);
    assert_eq!(change_row(&world, change).review_charter, 4);
    world.restart_with_charter(true, true, Some(1));
    world.until(Until::Ready);
    let head = produce(&mut world, &producer, &branch);
    let reviewer = next_assignment(&mut world, 2);
    assert_eq!(reviewer.charter, 4);
    assert_review_head(&world, &reviewer, head);
    assert!(!reviewer.run.policy.modify);
    assert!(!reviewer.run.policy.agents);
    let task = live_task(&world, reviewer.task);
    assert_eq!(task.authority.tools, tasks::Tools(512));
    assert!(!task.authority.grants.is_empty());
    assert!(
        task.authority.grants.iter().all(|grant| grant.connector == 0 && forge_top::READ_KINDS.contains(&grant.kind))
    );
    assert!(task.authority.delegation.kinds.is_empty());
    assert!(task.spec.words.ends_with(b"Small fix"));
    finish_review(
        &mut world,
        &reviewer,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 2,
            fields: Box::new([]),
            words: b"fix the unsafe edge".as_slice().into(),
        },
    );
    let repair = next_assignment(&mut world, 3);
    assert_eq!(repair.charter, 2, "the next producing step uses the change's snapshot");
    assert_eq!(change_row(&world, change).producing_charter, 2);
    assert_eq!(change_row(&world, change).review_charter, 4);
}

/// The floor's reviewer is the deployment's, even in a project with its own reviewer.
#[test]
fn a_floor_review_uses_deployment_words_while_its_producer_binds() {
    const PROJECT: u32 = 1;
    const PRODUCER: &[u8] = b"Project producer instructions.";
    use temper_engine_domain_world::forge_routes::{
        ChangeOwner, change_method_with, host_change_owner, scripted_change, start_change_owner,
    };
    let configured = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate { agent: true, ..Gate::default() },
        None,
        StoryLimits { forge_charter: Some(2), ..StoryLimits::default() },
    )
    .with_settings_owner_configured(&forge_top::user_key(1, 7), |config| {
        let producer = config.core.defaults.charters.iter_mut().find(|row| row.number == 2).expect("producer");
        producer.name = Some(b"implementer".as_slice().into());
    });
    let words = 32 + 59; // Landing's result label beside the fixture's result words.
    let mut world = change_method_with(
        configured,
        ChangeOwner::Untracked,
        false,
        words,
        &[
            (
                b".temper/charters/implementer.md",
                b"+++\nsettings = 'implementer'\n+++\nProject producer instructions.\n",
            ),
            (
                b".temper/charters/reviewer.md",
                b"+++\nsettings = 'reviewer'\n+++\nProject reviewer instructions, not the floor.\n",
            ),
        ],
    );
    let revision = test_access::core(world.root.test_engine()).project_charters(PROJECT);
    assert!(revision > 0);
    let deployment =
        test_access::core(world.root.test_engine()).charter(4).expect("offered reviewer").policy.instructions.clone();
    host_change_owner(&mut world);
    let owner = start_change_owner(&mut world, 92, b"Make the fix", tasks::TemplateBudget::AsAllowed { cap: None });
    let member = scripted_change(&world, &owner, b"Small fix", 40, words);
    let answer = world.scripted_call(&owner, 93, engine::Tool::Delegate { batch: Box::new([member]) });
    assert!(matches!(answer, engine::CallAnswer::Delegated(_)), "change admitted: {answer:?}");
    let producer = next_assignment(&mut world, 1);
    let branch = producer.workspace.repositories[0].push.clone().expect("change branch");
    assert_eq!(producer.charter, 2);
    let task = live_task(&world, producer.task);
    assert_eq!(task.scope().cloned(), Some(jig_domain_tasks::CharterRef::Project(b"implementer".as_slice().into())));
    assert_eq!(task.charters, revision);
    assert_eq!(producer.run.policy.instructions.as_ref(), PRODUCER);
    let head = produce(&mut world, &producer, &branch);
    let reviewer = next_assignment(&mut world, 2);
    assert_review_head(&world, &reviewer, head);
    assert_eq!(reviewer.charter, 4);
    let task = live_task(&world, reviewer.task);
    assert_eq!(task.scope(), None);
    assert_eq!(task.charters, revision);
    assert_eq!(reviewer.run.policy.instructions, deployment);
}

/// domain/forge/change/gates.md, 1: the review names its subject before the pull section.
#[test]
fn a_gate_reviews_a_named_pull_with_its_whole_section_at_a_sha1_head() {
    let (world, reviewer, head) = review_world();
    assert_eq!(&head[20..], &[0; 12]);
    let change = change_row(&world, requester(&world, reviewer.task));
    let number = change.pull.expect("opened pull");
    let identity = format!(
        "Pull request: #{number}\nBranch: {}\nBase: main\nHead: {}\n",
        core::str::from_utf8(&change.branch).expect("branch"),
        core::str::from_utf8(&engine::commit_text(&head)).expect("SHA-1"),
    );
    assert!(core::str::from_utf8(task_brief(&reviewer)).expect("task brief").contains(&identity));
    let task_at = reviewer
        .sections
        .iter()
        .position(|part| part.kind == engine::BriefKind::Core(jig_domain_brief::Core::Task))
        .expect("task section");
    let pull_at = reviewer
        .sections
        .iter()
        .position(|part| part.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Pull))
        .expect("pull section");
    assert!(task_at < pull_at);
    let engine::BriefBody::Text(words) = &reviewer.sections[pull_at].body else {
        panic!("pull section must be readable: {:?}", reviewer.sections[pull_at]);
    };
    let words = core::str::from_utf8(words).expect("pull text");
    for expected in
        ["Title: Small fix", "Body:", "Files and diff:", "File: file", "After:\nreview this diff", "Against base:"]
    {
        assert!(words.contains(expected), "missing {expected}: {words}");
    }
    let rendered = temper_engine_smith::charter(&reviewer);
    assert!(rendered.brief.sections[task_at].text.windows(identity.len()).any(|part| part == identity.as_bytes()));
    assert!(rendered.brief.sections[pull_at].text.windows(CONTENT.len()).any(|part| part == CONTENT));
}

#[test]
fn a_changes_reviewer_reads_its_own_pull() {
    let (mut world, reviewer, head) = review_world();
    let Answer::Pull(pull) =
        read(&mut world, &reviewer, 10, forge_world::REPO, Read::Pull { number: 1, ci: false }).expect("pull read")
    else {
        panic!("pull")
    };
    assert_eq!(pull.number, 1);
    assert_eq!(pull.commit, head);
    let Answer::PullFiles { head: observed, files, more, .. } = read(
        &mut world,
        &reviewer,
        11,
        forge_world::REPO,
        Read::PullFiles { number: 1, head, page: 1, skip: 0, sides: true },
    )
    .expect("files read") else {
        panic!("files")
    };
    assert_eq!(observed, head);
    assert!(!more);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path.as_ref(), FILE);
    assert_eq!(files[0].after.as_deref(), Some(CONTENT));
    let Answer::Items { items, .. } = read(
        &mut world,
        &reviewer,
        12,
        forge_world::REPO,
        Read::Items { single: false, since: Time::ZERO, page: 1, kind: None },
    )
    .expect("items read") else {
        panic!("items")
    };
    assert!(items.iter().any(|item| item.number == pull.number && item.title.as_ref() == b"Small fix"));
}

#[test]
fn a_landed_change_returns_the_same_result_on_two_party_reads() {
    use jig_domain_core::{documents as docs, reads};
    let (world, _, producer, branch) = temper_engine_domain_world::forge_routes::change_world_with_result_words(
        review_fixture(),
        Change::default(),
        40,
        64,
    );
    let (mut world, reviewer, checked) = review_production(world, &producer, &branch);
    let task = requester(&world, reviewer.task);
    let pull = change_row(&world, task).pull.expect("the reviewed pull");
    finish_review(
        &mut world,
        &reviewer,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 1,
            fields: Box::new([]),
            words: b"approved".as_slice().into(),
        },
    );
    for _ in 0..MAX_TICKS {
        if super::goal_landing::ended(&world, task).is_some() {
            break;
        }
        world.tick();
    }
    assert!(super::goal_landing::ended(&world, task).is_some(), "the approved change ends");
    let merge = std::iter::from_fn(|| world.fake.pop_observation())
        .find_map(|seen| match seen {
            fake::Observation::Merged { repository, number, head, commit, .. }
                if repository.as_ref() == b"org/repo" && number == pull && translate::commit(head) == checked =>
            {
                Some(translate::commit(commit))
            }
            _ => None,
        })
        .expect("the forge merged the reviewed pull at its checked head");

    let mut read = || {
        let reads::Answer::Ended(receipt) = world.party_read(reads::Read::Task { task }) else {
            panic!("an ended task receipt")
        };
        let reads::EndedValue::Task { document, result } = receipt.value else { panic!("task receipt") };
        assert_eq!(document.chip.number, task);
        assert_eq!(document.chip.phase, docs::PhaseLine::Ended);
        assert_eq!(result.task.number, task);
        assert_eq!(result.task.phase, docs::PhaseLine::Ended);
        result
    };
    let first = read();
    let second = read();
    assert_eq!(first, second, "a second party request returns the same typed result");
    let docs::Ending::Done(docs::ResultValue::Change { kind, part, words }) = first.ending else {
        panic!("landed change result")
    };
    assert_eq!(kind, 1, "landed");
    assert_eq!(part.key, tasks::PartKey::Number(pull));
    assert_eq!(words.bytes.split(|byte| *byte == b'\n').next(), Some(engine::commit_text(&merge).as_ref()));
}

// The fake and renderer carry a 60 KiB generated file without a model or service.
const GENERATED_BYTES: usize = 60 * 1024;
const READ_BOUND: u32 = 32_768;
const READ_ROOM: u32 = 262_144;

fn rendered_review_world(
    bound: u32,
    journal: u32,
    content: &[u8],
) -> (World, engine::Assignment, engine::Assignment, [u8; 32]) {
    let (mut world, goal, producer, branch) = rendered_change_world(bound, journal);
    let (reviewer, head) = rendered_review_in(&mut world, &producer, &branch, content);
    (world, goal, reviewer, head)
}

fn rendered_change_world(bound: u32, journal: u32) -> (World, engine::Assignment, engine::Assignment, Box<[u8]>) {
    let mut world = World::configured_policy(true, true, false, 1000, Gate { agent: true, ..Gate::default() }, None);
    world.env.limits.call_answer_bytes = bound;
    world.env.limits.journal.transcript_bytes = journal;
    let mut client = world.env.limits.forge.client;
    client.answer_bytes = journal.min(READ_ROOM);
    let world = world.with_forge_client(client);
    let (mut world, goal, producer, branch) = change_world_in(world, Change { tracked: true, ..Change::default() });
    world.fake_env.limits.limits.content_bytes = READ_ROOM;
    (world, goal, producer, branch)
}

fn rendered_review_in(
    world: &mut World,
    producer: &engine::Assignment,
    branch: &[u8],
    content: &[u8],
) -> (engine::Assignment, [u8; 32]) {
    let parent = world.fake.branch(b"org/repo", branch).unwrap_or_else(|| world.main_tip());
    let generated = world.worker_commit(parent, b"generated", content);
    world.run_push(producer, branch, generated, 1);
    let review_index = world.assigned.len();
    let head = produce(world, producer, branch);
    let reviewer = next_assignment(world, review_index);
    world.protocol.defer_render = true;
    (reviewer, head)
}

fn render_read(
    world: &mut World,
    run: &engine::Assignment,
    number: u32,
    tool: &[u8],
    input: &[u8],
) -> (ReplyTo, jig_domain_core::SettledAnswer) {
    let input = smith_domain_run::HostInput::attested(input.into()).expect("bounded input");
    let temper_engine_smith::Decoded::Call(body) = temper_engine_smith::call_configured(
        smith_domain_run::CallName { activation: run.attempt, completion: number, position: 0 },
        tool,
        &input,
        world.root.models(),
        &world.root.catalogue(),
    )
    .expect("smith decodes forge read") else {
        panic!("forge read decoded")
    };
    let mut event = world.protocol.call(CHANNEL, run.task, run.attempt, u64::from(number), body);
    let engine::Event::Worker(engine::WorkerInput::Call { call, .. }) = &mut event else {
        panic!("decoded worker call")
    };
    call.tool = tool.into();
    world.send(event);
    for _ in 0..MAX_TICKS {
        world.tick();
        if !world.protocol.pending_renders.is_empty() {
            break;
        }
    }
    let (to, name) = world.protocol.pending_renders.pop().expect("read reached rendering");
    assert_eq!(name.as_ref(), u64::from(number).to_be_bytes().as_slice(), "render of requested call");
    let (rendered, answer) = world.protocol.answers.last_mut().expect("typed read");
    assert!(
        matches!(answer, engine::CallAnswer::ForgeRead(result) if result.is_ok()),
        "fake read {number} using {}: {answer:?}",
        String::from_utf8_lossy(tool)
    );
    // Leave rendering room so the root's independent settlement bounds are reached.
    let (body, error) =
        temper_engine_smith::answer_for_tool(answer, tool, READ_ROOM, temper_engine_smith::ForgeReadBounds::STOCK)
            .into_parts();
    assert!(!error, "renderer produced a full answer");
    // The scripted worker identifies successful relays by their rendered body.
    rendered.clone_from(&body);
    (to, jig_domain_core::SettledAnswer::Host { error, body })
}

fn pull_files_input(world: &World, reviewer: &engine::Assignment, head: [u8; 32]) -> String {
    let number = change_row(world, requester(world, reviewer.task)).pull.expect("gated pull");
    let digits = String::from_utf8(engine::commit_text(&head).to_vec()).expect("head");
    format!(r#"{{"number":{number},"head":"{digits}","page":1}}"#)
}

fn settle_read(world: &mut World, to: ReplyTo, answer: jig_domain_core::SettledAnswer) {
    world.send(engine::Event::Worker(engine::WorkerInput::RenderedHostCall { to, answer }));
    world.until(Until::Ready);
}

fn assert_render_refusal(world: &mut World, run: &engine::Assignment, tool: &[u8], limit: &str, measured: usize) {
    let error = world.call_errors.last().expect("oversized read refused");
    let text = core::str::from_utf8(&error.text).expect("refusal text");
    for expected in [limit, &measured.to_string(), "read_forge what=file", "both endpoints", "max_bytes"] {
        assert!(text.contains(expected), "read refusal must name {expected}: {text}");
    }
    if tool == b"read_compare" {
        for expected in ["read_issues what=pull", "head", "read_issues what=pull_files", "page"] {
            assert!(text.contains(expected), "compare fallback {expected}: {text}");
        }
    }
    let bound = if limit == "core.call_answer_bytes" {
        world.env.limits.call_answer_bytes
    } else {
        world.env.limits.journal.transcript_bytes
    };
    assert!(text.contains(&format!("limit {bound} bytes")), "configured bound: {text}");
    let bound = world.env.limits.call_answer_bytes.min(world.env.limits.journal.transcript_bytes);
    assert!(error.text.len() + tool.len() <= usize::try_from(bound).expect("bound"));
    let facts: Vec<_> = std::iter::from_fn(|| world.root.pop_fact()).collect();
    assert!(
        facts.iter().any(|fact| matches!(fact,
            engine::Fact::ReadRefused { task, attempt, tool: declared, layer: "host-render", reason, .. }
            if *task == run.task && *attempt == run.attempt && declared.as_ref() == tool && reason.contains(limit)
        )),
        "render refusal keeps its original tool and bound: {facts:?}"
    );
}

#[test]
fn oversized_forge_reads_name_the_bound_and_emit_a_refusal() {
    let (mut world, goal, producer, branch) = rendered_change_world(READ_BOUND, READ_ROOM);
    rendered_read_edges(&mut world, &producer, &branch);
    let (reviewer, head) = rendered_review_in(&mut world, &producer, &branch, &vec![b'x'; GENERATED_BYTES]);
    let input = pull_files_input(&world, &reviewer, head);
    let (to, answer) = render_read(&mut world, &reviewer, 11, b"read_pull_files", input.as_bytes());
    let measured = answer_size(&answer) + b"read_pull_files".len();
    settle_read(&mut world, to, answer);
    assert_render_refusal(&mut world, &reviewer, b"read_pull_files", "core.call_answer_bytes", measured);
    world.until(Until::Ready);
    let after = String::from_utf8(engine::commit_text(&head).to_vec()).expect("after");
    let before = String::from_utf8(engine::commit_text(&translate::commit(world.main_tip())).to_vec()).expect("before");
    let input = format!(r#"{{"before":"{before}","after":"{after}"}}"#);
    let (to, answer) = render_read(&mut world, &goal, 20, b"read_compare", input.as_bytes());
    let jig_domain_core::SettledAnswer::Host { error, body } = &answer else { panic!("compare answer") };
    assert!(!error);
    assert!(core::str::from_utf8(body).unwrap().contains("generated\n"));
    let errors = world.call_errors.len();
    let answered = world.answers.len();
    settle_read(&mut world, to, answer);
    assert_eq!(world.call_errors.len(), errors, "names-only compare fits despite large contents");
    assert_eq!(world.answers.len(), answered + 1);
    rendered_read_journal();
}

fn answer_size(answer: &jig_domain_core::SettledAnswer) -> usize {
    let jig_domain_core::SettledAnswer::Host { body, .. } = answer else { panic!("host read") };
    body.len()
}

fn rendered_read_edges(world: &mut World, producer: &engine::Assignment, branch: &[u8]) {
    // Both added files have absent before-sides; the renderer's framing counts too.
    let overhead =
        b"generated\n[absent]\n->\n\nfile\n[absent]\n->\nreview this diff\n".len() + b"read_pull_files".len();
    for extra in [-1_i32, 0, 1] {
        match skein_fork::split() {
            skein_fork::Split::Parent(exit) => {
                assert_eq!(exit, skein_fork::Exit::Code(0), "read bound offset {extra}");
                continue;
            }
            skein_fork::Split::Child => {}
        }
        let bytes =
            usize::try_from(i64::from(READ_BOUND) - i64::try_from(overhead).expect("framing") + i64::from(extra))
                .expect("positive file size");
        let (reviewer, head) = rendered_review_in(world, producer, branch, &vec![b'x'; bytes]);
        let input = pull_files_input(world, &reviewer, head);
        let (to, answer) = render_read(world, &reviewer, 11, b"read_pull_files", input.as_bytes());
        let measured = answer_size(&answer) + b"read_pull_files".len();
        assert_eq!(i64::try_from(measured).expect("answer size"), i64::from(READ_BOUND) + i64::from(extra));
        let answered = world.answers.len();
        settle_read(world, to, answer);
        if extra > 0 {
            assert_render_refusal(world, &reviewer, b"read_pull_files", "core.call_answer_bytes", measured);
        } else {
            assert!(world.call_errors.is_empty(), "answer at or below bound fits");
            assert_eq!(world.answers.len(), answered + 1, "fitting answer reaches its host");
            assert!(
                std::iter::from_fn(|| world.root.pop_fact())
                    .all(|fact| !matches!(fact, engine::Fact::ReadRefused { layer: "host-render", .. }))
            );
        }
        skein_fork::passed();
    }
}

fn rendered_read_journal() {
    // Escaping makes the rendered body exceed the journal while its typed answer fits admission.
    let (mut world, _, reviewer, head) =
        rendered_review_world(READ_ROOM, READ_BOUND, &vec![b'\t'; GENERATED_BYTES / 6]);
    let input = pull_files_input(&world, &reviewer, head);
    let (to, answer) = render_read(&mut world, &reviewer, 11, b"read_pull_files", input.as_bytes());
    let measured = answer_size(&answer) + b"read_pull_files".len();
    settle_read(&mut world, to, answer);
    assert_render_refusal(&mut world, &reviewer, b"read_pull_files", "root.journal.transcript_bytes", measured);
}

fn ask_read(
    world: &mut World,
    run: &engine::Assignment,
    number: u32,
    repository: skein_forge::api::Repository,
    read: Read,
) {
    let event = world.protocol.call(
        CHANNEL,
        run.task,
        run.attempt,
        u64::from(number),
        engine::Call { completion: number, position: 1, tool: engine::Tool::ReadForge { repository, read } },
    );
    world.send(event);
}

/// Cause the fake's terminals, filling the client's logical call slab before a tool arrives.
pub(super) fn occupy_read_capacity(world: &mut World) -> Vec<engine::Event> {
    for serial in 0..world.env.limits.forge.client.pending {
        world.send(engine::Event::Forge(Box::new(forge_top::Event::Client(skein_forge_client::Event::Read {
            owner: Token::new(10_000 + u64::from(serial)),
            repository: forge_world::REPO,
            read: Read::Branch { branch: b"main".as_slice().into() },
        }))));
    }
    let mut held = Vec::new();
    for _ in 0..8 {
        world.tick();
        let mut remaining = std::collections::VecDeque::new();
        while let Some(event) = world.events.pop_front() {
            if matches!(&event, engine::Event::Forge(event)
                if matches!(event.as_ref(), forge_top::Event::Client(skein_forge_client::Event::Answered { .. })))
            {
                held.push(event);
            } else {
                remaining.push_back(event);
            }
        }
        world.events = remaining;
    }
    assert!(!held.is_empty(), "another admitted call holds capacity");
    held
}

#[test]
fn reviewer_reads_back_off_when_forge_admission_is_busy() {
    // B1 edition 2, first review, task activity 6: Pull and Checks fail during repair.
    // The root domain world is lowest: skein's refusal is valid; temper routes it to the worker.
    let (mut world, reviewer, head) = review_read_budget(2, 0);
    let completions = occupy_read_capacity(&mut world);
    let before = world.answers.len();
    let busy = world.busy_calls;
    ask_read(&mut world, &reviewer, 10, forge_world::REPO, Read::Pull { number: 1, ci: false });
    ask_read(&mut world, &reviewer, 11, forge_world::REPO, Read::Checks { commit: head });
    world.advance_ticks(8);
    assert_eq!(world.answers.len(), before, "admission Busy is not a model-visible forge error");
    assert_eq!(world.busy_calls, busy + 2, "both calls use the host's backoff path");
    let facts: Vec<_> = std::iter::from_fn(|| world.root.pop_fact()).collect();
    assert!(
        facts.iter().any(|fact| matches!(fact,
            engine::Fact::ReadRefused { task, attempt, tool, layer: "forge-client", error: Some(Error::Busy), .. }
            if *task == reviewer.task && *attempt == reviewer.attempt && tool.as_ref() == b"engine"
        )),
        "forge admission pressure names its layer: {facts:?}"
    );
    assert_eq!(world.call_errors.len(), 0);
    for event in completions {
        world.send(event);
    }
    // The scripted worker plays the host's retry after capacity has progressed.
    world.advance_ticks(8);
    let pull = read(&mut world, &reviewer, 10, forge_world::REPO, Read::Pull { number: 1, ci: false });
    assert!(matches!(pull, Ok(Answer::Pull(pull)) if pull.number == 1 && pull.commit == head));
    assert_review_checks(read(&mut world, &reviewer, 11, forge_world::REPO, Read::Checks { commit: head }));
    world.advance_ticks(8);
    assert_eq!(world.answers.len(), before + 2, "each pending call has one terminal answer");
}

#[test]
fn a_runs_busy_reads_and_a_change_steps_read_each_get_their_own_answer() {
    // temper/docs/design/domain/forge/keeping-up.md, 3: each answer reaches the read that asked.
    // The base crosses at attempt 10 (zero based); 64 sweeps past twice that attempt.
    const SWEEP: u32 = 64;
    let (mut world, reviewer, head) = review_read_budget(2, 0);
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"other", b"base moved", 1)
        .expect("wake the live review's change");
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(b"main".as_slice().into()),
            key: None,
        },
    })));
    let step = hold_step_commits(&mut world);
    let completions = occupy_read_capacity(&mut world);
    let before = world.answers.len();
    let file = Read::File { head, path: FILE.into(), max_bytes: 1024 };
    // These concurrent attempts fit inside the held call's lifetime; ticks keep one clock sample.
    let cadence = world.tick_interval;
    world.advance_to(world.env.now.saturating_add(cadence));
    world.tick_interval = Duration::ZERO;
    for attempt in 0..SWEEP {
        let busy = world.busy_calls;
        ask_read(&mut world, &reviewer, 10, forge_world::REPO, file.clone());
        for _ in 0..MAX_TICKS {
            world.tick();
            if world.busy_calls != busy {
                break;
            }
        }
        if world.busy_calls == busy {
            // Release the step too, so a crossing reports both the lost Busy and its foreign answer.
            world.send(step);
            for _ in 0..MAX_TICKS {
                world.tick();
                if world.answers.len() != before {
                    break;
                }
            }
            assert_eq!(
                world.busy_calls,
                busy + 1,
                "attempt {attempt}: the run hears its own Busy; answers: {:?}",
                &world.answers[before..]
            );
            return;
        }
        assert_eq!(world.busy_calls, busy + 1, "attempt {attempt}: the run hears its own Busy");
    }
    world.tick_interval = cadence;
    assert_eq!(world.answers.len(), before, "Busy has no model-visible answer");
    for event in completions {
        world.send(event);
    }
    world.send(step);
    let mut continued = false;
    for _ in 0..MAX_TICKS {
        world.tick();
        continued |=
            world.pending.values().any(|op| matches!(op, skein_forge::api::Op::Read(Read::Reviews { number: 1, .. })))
                || world.events.iter().any(|event| {
                    matches!(event,
                    engine::Event::Forge(event) if matches!(event.as_ref(), forge_top::Event::Client(
                        skein_forge_client::Event::Answered { result: Ok(Answer::Reviews { .. }), .. }
                    )))
                });
        if continued {
            break;
        }
    }
    assert!(continued, "the change consumes its Commits and continues its own gather");
    world.advance_ticks(8);
    let answer = read(&mut world, &reviewer, 10, forge_world::REPO, file);
    assert!(matches!(answer, Ok(Answer::File { .. })), "the run gets its File: {answer:?}");
    world.advance_ticks(8);
    assert!(
        world.answers[before..].iter().all(|answer| matches!(answer,
        engine::CallAnswer::ForgeRead(result) if matches!(result.as_ref(), Ok(Answer::File { .. })))),
        "no run answer belongs to another read: {:?}",
        &world.answers[before..]
    );
    assert_ne!(
        change_row(&world, requester(&world, reviewer.task)).effect,
        temper_engine_domain_forge_change::EffectResult::Failed
    );
    assert!(
        !matches!(
            live_task(&world, requester(&world, reviewer.task)).phase,
            tasks::Phase::Held { why: tasks::Hold::ResourceUnavailable, .. }
        ),
        "the change has no InvalidAnswer refusal"
    );
}

fn hold_step_commits(world: &mut World) -> engine::Event {
    for _ in 0..500 {
        world.tick();
        if let Some(index) = world.events.iter().position(|event| {
            matches!(event,
            engine::Event::Forge(event) if matches!(event.as_ref(), forge_top::Event::Client(
                skein_forge_client::Event::Answered { result: Ok(Answer::Commits { .. }), .. }
            )))
        }) {
            return world.events.remove(index).expect("held step's ancestry terminal");
        }
    }
    panic!("the live review's change reads containment");
}

#[test]
fn reviewer_read_backoff_ends_when_the_reviewer_is_cancelled() {
    let (mut world, reviewer, _) = review_read_budget(2, 0);
    let held = occupy_read_capacity(&mut world);
    let before = world.answers.len();
    ask_read(&mut world, &reviewer, 10, forge_world::REPO, Read::Pull { number: 1, ci: false });
    world.advance_ticks(8);
    assert_eq!(world.busy_calls, 1);
    assert_eq!(world.answers.len(), before);
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Cancel {
                    task: reviewer.task,
                    reason: b"stop review".as_slice().into(),
                    grace: None,
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(30_000)),
                    sign_in: world.signed_in.expect("owner signed in"),
                    key: [30; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    for event in held {
        world.send(event);
    }
    world.advance_ticks(20);
    assert!(matches!(live_task(&world, reviewer.task).phase, tasks::Phase::Closing(_)));
    assert_eq!(world.answers.len(), before, "the cancelled host sends no retry");
    assert_eq!(world.call_errors.len(), 0);
}

#[test]
fn reviewer_read_errors_are_terminal_without_backoff() {
    let (mut world, reviewer, _) = review_world();
    let busy = world.busy_calls;
    assert_eq!(
        read(&mut world, &reviewer, 10, forge_world::REPO, Read::Pull { number: 999, ci: false }),
        Err(Error::Missing)
    );
    world.advance_ticks(8);
    assert_eq!(world.busy_calls, busy);
    assert_eq!(
        world
            .answers
            .iter()
            .filter(|answer| matches!(answer,
        engine::CallAnswer::ForgeRead(result) if result.as_ref() == &Err(Error::Missing)))
            .count(),
        1
    );
}

fn assert_review_checks(answer: Result<Answer, Error>) {
    let Ok(Answer::Checks(checks)) = answer else { panic!("review checks: {answer:?}") };
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0].context.as_ref(), b"build");
    assert_eq!(checks[0].check, skein_forge::api::Check::Passed);
}

fn forge_terminal(event: &engine::Event, token: Token) -> bool {
    matches!(event, engine::Event::Forge(event) if matches!(event.as_ref(),
        forge_top::Event::Client(skein_forge_client::Event::Answered { call, .. }) if *call == token))
}

/// Charge the foreground share with the branch read's own answer, leaving logical call room free.
fn spend_foreground_share(world: &mut World) -> Time {
    let read = Read::Branch { branch: b"main".as_slice().into() };
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Client(skein_forge_client::Event::Read {
        owner: Token::new(20_000),
        repository: forge_world::REPO,
        read: read.clone(),
    }))));
    let started = world.env.now;
    world.send(engine::Event::Resume);
    let main = translate::commit(world.main_tip());
    for _ in 0..8 {
        world.tick_without_resume();
        let reads = world.forge_reads.as_deref().expect("recording forge reads");
        if reads.is_empty() {
            continue;
        }
        let [(token, offered)] = reads else { panic!("one foreground read before charging the window: {reads:?}") };
        assert_eq!(offered, &read);
        if let Some(index) = world.events.iter().position(|event| forge_terminal(event, *token)) {
            let mut event = world.events.remove(index).expect("branch terminal");
            let engine::Event::Forge(forge) = &mut event else { unreachable!() };
            let forge_top::Event::Client(skein_forge_client::Event::Answered {
                cost,
                free: 0,
                rate: None,
                result: Ok(Answer::Commit(commit)),
                ..
            }) = forge.as_mut()
            else {
                panic!("successful main read")
            };
            assert_eq!(*commit, main);
            *cost = world.env.limits.forge.client.rate - world.env.limits.forge.client.reserve;
            world.send(event);
            return started.saturating_add(world.env.limits.forge.client.window);
        }
    }
    panic!("foreground read did not reach the fake");
}

#[test]
fn reviewer_reads_back_off_for_the_background_reserve() {
    let mut world = review_read_world(16, 1);
    world.pace_forge_resume_on_tick();
    let (mut world, reviewer, head) = review_in(world);
    let pull = change_row(&world, requester(&world, reviewer.task)).pull.expect("reviewed pull");
    world.forge_reads = Some(Vec::new());
    assert!(world.pending.is_empty());
    // Expire the setup's request budget before charging a fresh window.
    // Let the keeping poll become due, but don't resume it before admission.
    world.jump(world.env.limits.forge.client.window);
    let window_ends = spend_foreground_share(&mut world);
    let before = world.answers.len();
    let busy = world.busy_calls;
    for _ in 0..8 {
        engine::fire(&mut world.root, &world.env);
    }
    let client = world.root.forge().inspection_client();
    assert!(client.is_ready(), "keeping read is due");
    assert!(client.has_room(), "the logical call slab has room");
    assert!(world.pending.len() < world.env.limits.forge.client.pending as usize);
    let checks = Read::Checks { commit: head };
    ask_read(&mut world, &reviewer, 10, forge_world::REPO, checks.clone());
    let mut kept = false;
    for _ in 0..8 {
        world.tick();
        if let [_, (token, _)] = world.forge_reads.as_deref().expect("recording forge reads") {
            kept |= world.events.iter().any(|event| keeping_answer(event, *token, pull));
        }
    }
    assert!(world.env.now < window_ends, "the refusal and poll both use the charged window");
    assert_eq!(world.answers.len(), before, "no model-visible read terminal during backoff");
    assert_eq!(world.busy_calls, busy + 1, "background reserve uses host backoff despite free call slots");
    let [_, (_, keeping)] = world.forge_reads.as_deref().expect("recording forge reads") else {
        panic!("only the keeping read uses the reserved call: {:?}", world.forge_reads)
    };
    assert_eq!(keeping, &Read::Item { number: pull, after: u64::MAX, since: Time::from_nanos(u64::MAX) });
    assert!(kept, "the poll answered successfully within the reserved share");
    world.advance_ticks(110);
    assert!(world.env.now >= window_ends);
    assert_review_checks(read(&mut world, &reviewer, 10, forge_world::REPO, checks.clone()));
    assert_eq!(world.answers.len(), before + 1);
    let reads = world.forge_reads.as_ref().expect("recording forge reads");
    assert_eq!(reads.iter().filter(|(_, read)| read == &checks).count(), 1, "only the retry reaches the forge");
}

fn keeping_answer(event: &engine::Event, token: Token, pull: u64) -> bool {
    matches!(event,
        engine::Event::Forge(event) if matches!(event.as_ref(),
            forge_top::Event::Client(skein_forge_client::Event::Answered {
                call, cost: 1, free: 0, rate: None, result: Ok(Answer::Item { item, .. })
            }) if *call == token && item.number == pull && item.state == skein_forge::api::State::Open))
}

#[test]
fn a_changes_producer_reads_the_forge() {
    let (mut world, _, producer, _) = change_world_with_gate(false, 1000, None, true);
    let Answer::Commit(head) =
        read(&mut world, &producer, 10, forge_world::REPO, Read::Branch { branch: b"main".as_slice().into() })
            .expect("producer read")
    else {
        panic!("branch")
    };
    assert_eq!(head, translate::commit(world.main_tip()));
}

fn repository_scoped_reviewer() -> (World, engine::Assignment, skein_forge::api::Commit) {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method, host_change_owner, start_change_owner};
    let world = review_fixture();
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method(world, ChangeOwner::Untracked, false, bound);
    host_change_owner(&mut world);
    let ask = adoption_chat(&world);
    let chat = assigned_chat(&mut world, 90, ask);
    let forge = authority::Name {
        segments: [b"forge".as_slice(), b"forge.example", b"another-owner", b"another-repo"].map(Box::from).into(),
    };
    assert!(
        live_task(&world, chat.task)
            .authority
            .grants
            .iter()
            .all(|grant| authority::pattern_covers(&pattern(&grant.pattern), &forge)),
        "chat grants cover the forge"
    );
    let parked = world.protocol.answer(CHANNEL, chat.task, chat.attempt, 5, tasks::End::Parked, engine::Parts::none());
    world.send(parked);
    let owner =
        start_change_owner(&mut world, 92, b"Coordinate the fix", tasks::TemplateBudget::AsAllowed { cap: None });
    let answer = change_tool::change(&mut world, &owner, 93, None, b"Small fix");
    let engine::CallAnswer::Delegated(made) = answer else { panic!("change delegated: {answer:?}") };
    let producer = next_assignment(&mut world, 2);
    let branch = live_task(&world, producer.task)
        .spec
        .parameters
        .iter()
        .find_map(|parameter| match parameter {
            tasks::Parameter::Bytes { name: 3, value } => Some(value.clone()),
            _ => None,
        })
        .expect("producer branch");
    let mut authorities =
        [made[0].task, producer.task].map(|task| (task, live_task(&world, task).authority.clone())).to_vec();
    let head = produce(&mut world, &producer, &branch);
    let reviewer = next_assignment(&mut world, 3);
    authorities.push((reviewer.task, live_task(&world, reviewer.task).authority.clone()));
    for (task, authority) in authorities {
        assert_repository_grants(task, &authority);
    }
    (world, reviewer, head)
}

#[test]
fn a_changes_grants_name_its_repository_alone() {
    let (mut world, reviewer, head) = repository_scoped_reviewer();
    assert!(
        matches!(
            read(
                &mut world,
                &reviewer,
                10,
                forge_world::REPO,
                Read::PullFiles { number: 1, head, page: 1, skip: 0, sides: true }
            ),
            Ok(Answer::PullFiles { .. })
        ),
        "change passes its reads to the reviewer"
    );
    // A second adopted repository in the same project makes this an authority refusal,
    // rather than a missing-repository or cross-project refusal.
    restore_sibling_repository(&mut world);
    let answer = read_answer(
        &mut world,
        &reviewer,
        11,
        skein_forge::api::Repository { repository: 3, ..forge_world::REPO },
        Read::File { head, path: b"ci.yml".as_slice().into(), max_bytes: 1024 },
    );
    assert!(
        matches!(&answer, engine::CallAnswer::ToolDenied { findings, .. }
            if findings.contains(&authority::Finding::Grant { source: authority::Source::Task })),
        "review read must retain the refusing authority layer: {answer:?}"
    );
    let facts: Vec<_> = std::iter::from_fn(|| world.root.pop_fact()).collect();
    assert!(
        facts.iter().any(|fact| matches!(fact,
            engine::Fact::ReadRefused { task, attempt, tool, layer: "authority", findings, .. }
            if *task == reviewer.task && *attempt == reviewer.attempt && tool.as_ref() == b"engine"
            && findings.contains(&authority::Finding::Grant { source: authority::Source::Task })
        )),
        "the operator diagnostic retains the finding and the reviewer correlation: {facts:?}"
    );
}

fn restore_sibling_repository(world: &mut World) {
    let mut other = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::Repository(repository) if repository.provider == forge_world::REPO => {
                    Some(repository.clone())
                }
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("adopted repository");
    other.provider.repository = 3;
    other.name = b"repo-extra".as_slice().into();
    other.home = false;
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Restore {
        record: forge_top::Stored::Repository(other),
    })));
}

fn pattern(value: &tasks::Pattern) -> authority::Pattern {
    authority::Pattern {
        segments: value.segments.clone(),
        last: match &value.last {
            tasks::Last::Exact(bytes) => authority::Last::Exact(bytes.clone()),
            tasks::Last::Open(bytes) => authority::Last::Open(bytes.clone()),
        },
    }
}

fn assert_repository_grants(task: u64, authority: &tasks::Authority) {
    let root = authority::Pattern {
        segments: [b"forge".as_slice(), b"forge.example", b"org", b"repo"].map(Box::from).into(),
        last: authority::Last::Open(Box::new([])),
    };
    for grant in &authority.grants {
        assert_eq!(grant.connector, 0);
        assert!(
            authority::pattern_at_most(&pattern(&grant.pattern), &root)
                || grant.pattern
                    == tasks::Pattern {
                        segments: [b"forge".as_slice(), b"forge.example", b"org"].map(Box::from).into(),
                        last: tasks::Last::Exact(b"repo".as_slice().into())
                    },
            "task {task} grant outside repository: {grant:?}"
        );
        let sibling = authority::Name {
            segments: [b"forge".as_slice(), b"forge.example", b"org", b"repo-extra", b"pull", b"1"]
                .map(Box::from)
                .into(),
        };
        assert!(!authority::pattern_covers(&pattern(&grant.pattern), &sibling));
    }
}

pub(crate) fn finish_review(world: &mut World, reviewer: &engine::Assignment, result: tasks::TaskResult) {
    let event = world.protocol.answer(
        CHANNEL,
        reviewer.task,
        reviewer.attempt,
        5,
        tasks::End::Finished { result, cancel_delegates: false },
        engine::Parts::none(),
    );
    world.send(event);
}

fn requester(world: &World, task: u64) -> u64 {
    let tasks::Party::Task(parent) = live_task(world, task).requester else { panic!("task requester") };
    parent
}

fn change_row(world: &World, task: u64) -> forge_top::ChangeRow {
    world.store.change(task).expect("durable change")
}

pub(super) fn assert_review_head(world: &World, reviewer: &engine::Assignment, head: [u8; 32]) {
    let row = live_task(world, reviewer.task);
    assert!(matches!(row.contract, tasks::Contract::Verdict { .. }), "fresh review, not a repair");
    assert!(
        row.spec.parameters.iter().any(|parameter| matches!(parameter, tasks::Parameter::Number { name: 7, value: 1 })),
        "the same gate"
    );
    let mut digits = skein_lib::List::with_capacity(40);
    for byte in &head[..20] {
        for digit in forge_top::hex(*byte) {
            digits.push(digit).expect("SHA-1 digits");
        }
    }
    assert!(
        row.spec.parameters.iter().any(|parameter| matches!(parameter,
        tasks::Parameter::Bytes { name: 8, value } if value.as_ref() == digits.as_slice())),
        "the same pinned head"
    );
}

#[test]
fn a_failed_review_is_asked_again_at_the_same_head() {
    let (mut world, first, head) = review_world();
    let change = requester(&world, first.task);
    finish_review(&mut world, &first, tasks::TaskResult::Failure { reason: b"cannot read the pull".as_slice().into() });
    let second = next_assignment(&mut world, 3);
    assert_ne!(second.task, first.task);
    assert_review_head(&world, &second, head);
    let row = change_row(&world, change);
    assert_eq!(row.change.repairs, 0);
    assert_eq!(
        row.change.gate_failures.as_ref(),
        &[temper_engine_domain_forge_change::GateFailure { number: 1, count: 1 }]
    );
    assert!(row.verdicts.is_empty(), "failure is no verdict");
    assert_eq!(world.merges, 0);
}

#[test]
fn a_reviews_retry_says_it_is_asked_again_naming_the_failure() {
    const FAILURE: &[u8] = b"cannot read the pull";
    const OPENING: &[u8] = b"Retry at the same head. The last review failed: cannot read the pull\n";
    let (mut world, first, head) = review_world();
    let original = live_task(&world, first.task).spec.words.clone();
    assert!(original.starts_with(b"Review this change at the named head\n"));
    finish_review(&mut world, &first, tasks::TaskResult::Failure { reason: FAILURE.into() });
    let second = next_assignment(&mut world, 3);
    assert_review_head(&world, &second, head);
    let retry = &live_task(&world, second.task).spec.words;
    assert_ne!(retry, &original);
    assert!(retry.starts_with(OPENING), "retry names the first failure: {retry:?}");
    // Both reviews retain the same required context after the retry account.
    assert_eq!(&retry[OPENING.len()..], original.as_ref());
    assert!(original.ends_with(b"Its current spec, at revision 0:\nSmall fix"));
    assert!(
        second.sections.iter().any(|section| matches!(&section.body,
        engine::BriefBody::Text(words) if words.starts_with(OPENING))),
        "the assigned brief carries the retry words"
    );
}

#[test]
fn a_third_failed_review_holds_the_change_naming_it() {
    use temper_engine_domain_forge_change::{Cause, GateFailure, State};
    const LAST_FAILURE: &[u8] = b"cannot judge the third review";
    let (mut world, first, head) = review_world();
    let change = requester(&world, first.task);
    let parent = requester(&world, change);
    finish_review(&mut world, &first, tasks::TaskResult::Failure { reason: b"cannot read the pull".as_slice().into() });
    let second = next_assignment(&mut world, 3);
    assert_review_head(&world, &second, head);
    finish_review(
        &mut world,
        &second,
        tasks::TaskResult::Failure { reason: b"cannot judge the second review".as_slice().into() },
    );
    let third = next_assignment(&mut world, 4);
    assert_review_head(&world, &third, head);
    assert!(
        live_task(&world, third.task)
            .spec
            .words
            .starts_with(b"Retry at the same head. The last review failed: cannot judge the second review\n")
    );
    finish_review(&mut world, &third, tasks::TaskResult::Failure { reason: LAST_FAILURE.into() });
    world.advance_ticks(MAX_TICKS);
    let row = change_row(&world, change);
    assert!(
        matches!(
            row.change.state,
            State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::Failed, .. }, .. }
        ),
        "{:?}",
        row.change.state
    );
    assert_eq!(row.change.repairs, 0);
    assert_eq!(row.change.gate_failures.as_ref(), &[GateFailure { number: 1, count: 3 }]);
    assert!(row.verdicts.is_empty());
    assert_eq!(world.merges, 0);
    assert_eq!(world.assigned.len(), 5, "no repair or fourth review");
    let tasks::Phase::Held { why: tasks::Hold::EffectFailed, source: Some(source), .. } =
        &live_task(&world, change).phase
    else {
        panic!("jig holds the change with the review account");
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("review account") };
    let words = core::str::from_utf8(words).expect("review hold words");
    for expected in [
        "No verdict was recorded after 3 attempts.",
        "cannot judge the third review",
        "Release to request a fresh review of this commit.",
    ] {
        assert!(words.contains(expected), "missing {expected:?} in {words:?}");
    }
    assert!(
        live_task(&world, parent).inbox.iter().any(|word| word.from == tasks::Party::Task(change)
            && word.words.windows(LAST_FAILURE.len()).any(|part| part == LAST_FAILURE)),
        "the requester hears the last failure"
    );
}

#[test]
fn a_request_for_changes_is_still_a_repair() {
    let (mut world, first, _) = review_world();
    let change = requester(&world, first.task);
    finish_review(
        &mut world,
        &first,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 2,
            fields: Box::new([]),
            words: b"fix the unsafe edge".as_slice().into(),
        },
    );
    let repair = next_assignment(&mut world, 3);
    assert!(matches!(live_task(&world, repair.task).contract, tasks::Contract::Change { .. }));
    let row = change_row(&world, change);
    assert_eq!(row.change.repairs, 1);
    assert!(row.change.gate_failures.is_empty());
    assert_eq!(row.verdicts[0].status, temper_engine_domain_forge_change::Status::Failed);
}

// temper/docs/design/domain/forge/change/repairs.md: a failed review repair holds at its attempted count.
#[test]
fn a_failed_review_repair_names_its_task_account_and_release() {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method, start_change_owner};

    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate { agent: true, ..Gate::default() },
        None,
        StoryLimits { turn: true, batch: Some(4), landing_members: Some(4), ..StoryLimits::default() },
    );
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method(world, ChangeOwner::Untracked, false, bound);
    let mut hello = super::landing::hello_prepare(2);
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello")
    };
    worker.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    world.send(hello);
    let owner =
        start_change_owner(&mut world, 92, b"Keep both lines", tasks::TemplateBudget::AsAllowed { cap: Some(200) });
    let answer = change_tool::change(&mut world, &owner, 93, None, b"Keep both lines");
    let engine::CallAnswer::Delegated(made) = answer else { panic!("change delegated: {answer:?}") };
    let change = made[0].task;
    let producer = next_assignment(&mut world, 1);
    let branch = producer.workspace.repositories[0].push.clone().expect("branch");
    produce(&mut world, &producer, &branch);
    for _ in 0..MAX_TICKS {
        world.prepare_tick();
        if world.assigned.len() > 2 {
            break;
        }
    }
    let review = world.assigned.get(2).expect("landing member review").clone();
    reject_lost_content(&mut world, &review, b"keep both lines");
    let repair = next_assignment(&mut world, 3);
    for (reason, no_change) in
        [(b"cannot preserve both lines".as_slice(), false), (b"".as_slice(), false), (b"".as_slice(), true)]
    {
        match skein_fork::split() {
            skein_fork::Split::Parent(exit) => {
                assert_eq!(exit, skein_fork::Exit::Code(0), "repair account {reason:?}, no change {no_change}");
                continue;
            }
            skein_fork::Split::Child => {}
        }
        let result = if no_change {
            tasks::TaskResult::NoChange { raised: Box::new([]), words: reason.into() }
        } else {
            tasks::TaskResult::Failure { reason: reason.into() }
        };
        finish_review(&mut world, &repair, result);
        wait_held(&mut world, change);
        let tasks::Phase::Held { why: tasks::Hold::Procedure, source: Some(source), .. } =
            &live_task(&world, change).phase
        else {
            panic!("failed repair must hold with its account: {:?}", live_task(&world, change).phase);
        };
        let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("failure account") };
        let words = core::str::from_utf8(words).expect("hold words");
        for expected in [
            format!("its repair, task {}", repair.task),
            if reason.is_empty() {
                if no_change { "gave no account".into() } else { "Its run declared failure without a reason.".into() }
            } else {
                String::from_utf8(reason.into()).unwrap()
            },
            "release this change to ask for a fresh repair".into(),
        ] {
            assert!(words.contains(&expected), "missing {expected:?}: {words}");
        }
        assert_eq!(change_row(&world, change).change.repairs, 1);
        assert_eq!(world.merges, 0);
        let made_before = live_task(&world, change).made;
        release(&mut world, change);
        let replacement = next_assignment(&mut world, 4);
        assert_ne!(replacement.task, repair.task);
        assert_eq!(requester(&world, replacement.task), change);
        assert_eq!(live_task(&world, change).made, made_before + 1);
        skein_fork::passed();
    }
}

// temper/docs/design/domain/forge/change/questions.md, 1: answering a repair cannot consume its terminal result.
#[test]
fn a_delivered_review_repair_after_a_relayed_question_is_taken() {
    delivered_review_repair(false, false);
}

#[test]
fn a_delivered_review_repair_is_taken_after_another_writer_advances_its_branch() {
    delivered_review_repair(true, false);
}

#[test]
fn a_review_repair_waiting_on_an_answer_ends_when_another_writer_advances_its_branch() {
    delivered_review_repair(false, true);
}

fn waiting_review_repair(other_change: Option<u64>) -> (World, engine::Assignment, u64, Box<[u8]>, engine::Assignment) {
    let mut world = super::questions::plan_world_fixture(
        None,
        Gate { agent: true, ..Gate::default() },
        &StoryLimits { turn: true, batch: Some(4), landing_members: Some(4), ..StoryLimits::default() },
        false,
        None,
    );
    if let Some(task) = other_change {
        super::super::panel_before_change::seed_change_procedure(&mut world.store, task, 0, None, None);
    }
    let (mut world, requester) = super::questions::start_plan_world(world, true);
    let change = super::questions::make_change(&mut world, &requester, 93);
    let producer = super::questions::next_producer(&mut world, change);
    let branch = change_row(&world, change).branch;
    produce(&mut world, &producer, &branch);
    let review = next_assignment(&mut world, 3);
    reject_lost_content(&mut world, &review, b"keep both lines");
    let first_repair = next_assignment(&mut world, 4);
    push_append(&mut world, &first_repair, &branch, b"first repair");
    let second_review = next_assignment(&mut world, 5);
    reject_lost_content(&mut world, &second_review, b"keep the blank line too");
    let repair = next_assignment(&mut world, 6);
    world.producer_question(&repair, 101, b"May I keep both lines?");
    for _ in 0..MAX_TICKS {
        world.tick();
        if change_row(&world, change)
            .questions
            .open
            .first()
            .is_some_and(|question| question.stands == temper_engine_domain_forge_change::Stands::Asked)
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    assert!(!change_row(&world, change).questions.open.is_empty(), "repair question must go up");
    let event =
        world.protocol.answer(CHANNEL, repair.task, repair.attempt, 0, tasks::End::Parked, engine::Parts::none());
    world.send(event);
    (world, requester, change, branch, repair)
}

pub(crate) fn preparing_review_repair(other_change: Option<u64>) -> (World, u64) {
    use temper_engine_domain_forge_change::{Cause, State};
    let (mut world, _, change, branch, _) = waiting_review_repair(other_change);
    world.advance_ticks(MAX_TICKS);
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"another-file", b"another writer", 2)
        .expect("another writer advances the idle repair's branch");
    wait_held(&mut world, change);
    assert!(matches!(live_task(&world, change).phase, tasks::Phase::Held { why: tasks::Hold::Drift, .. }));
    let held = change_row(&world, change).change.state;
    assert!(
        matches!(&held, State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::BranchMoved, .. }, was } if matches!(was.as_ref(), State::WaitingProducer { .. })),
        "{held:?}"
    );
    world.signed_in = None;
    world.sign_in();
    // Keep the change's own update in flight while the rest of the release settles.
    world.hold_write_answers = Some(temper_engine_domain_world::forge_routes::HoldWrite::Update);
    release(&mut world, change);
    for _ in 0..MAX_TICKS {
        world.tick();
        let row = change_row(&world, change);
        if matches!(row.change.state, State::Preparing { .. })
            && row.pending.is_some_and(|entry| world.root.forge().inspection_entry(entry).is_some())
            && world.events.is_empty()
            && world.store.idle()
            && world.root.quiescent()
        {
            return (world, change);
        }
    }
    panic!("review repair reaches its own preparing write");
}

fn delivered_review_repair(moved: bool, idle: bool) {
    use forge_top::writes::{Operation, Sender, WriteState};
    let (mut world, requester, change, branch, repair) = waiting_review_repair(None);
    if idle {
        world.advance_ticks(MAX_TICKS);
        let head = fake::advance(
            &mut world.fake,
            &world.fake_env,
            b"org/repo",
            &branch,
            b"another-file",
            b"another writer",
            2,
        )
        .expect("another writer advances the idle repair's branch");
        world.advance_ticks(MAX_TICKS);
        let row = change_row(&world, change);
        assert_ne!(row.delegate.clone().map(|(task, _)| task), Some(repair.task), "stale repair must end: {row:?}");
        assert!(!matches!(
            row.change.state,
            temper_engine_domain_forge_change::State::Held {
                hold: temper_engine_domain_forge_change::Hold {
                    cause: temper_engine_domain_forge_change::Cause::Failed,
                    ..
                },
                ..
            }
        ));
        assert!(row.change.last_head == Some(translate::commit(head)) || row.drift.is_some());
        return;
    }
    super::questions::answer(&mut world, &requester, change, 102);
    let resumed = next_assignment(&mut world, 7);
    assert_eq!(resumed.task, repair.task);
    push_append(&mut world, &resumed, &branch, b"both lines");
    let repaired = world.fake.branch(b"org/repo", &branch).expect("repaired branch");
    let head = if moved {
        let outside = fake::advance(
            &mut world.fake,
            &world.fake_env,
            b"org/repo",
            &branch,
            b"another-file",
            b"another writer",
            2,
        )
        .expect("another writer advances the delivered branch");
        wait_held(&mut world, change);
        assert!(matches!(live_task(&world, change).phase, tasks::Phase::Held { why: tasks::Hold::Drift, .. }));
        let held = change_row(&world, change).change;
        assert_eq!(held.repairs, 2, "the outside move spends no further repair");
        assert!(matches!(
            held.state,
            temper_engine_domain_forge_change::State::Held {
                hold: temper_engine_domain_forge_change::Hold {
                    cause: temper_engine_domain_forge_change::Cause::BranchMoved,
                    ..
                },
                ..
            }
        ));
        let sender = Sender::Attempt { task: resumed.task, attempt: resumed.attempt };
        assert!(world.store.rows.values().any(|record| matches!(record,
            Record::Forge { row } if matches!(row.as_ref(), forge_top::Stored::Writes(writes)
                if writes.entries.iter().any(|entry| entry.sender == sender && entry.state == WriteState::Confirmed
                    && matches!(entry.operation, Operation::Push { after, .. } if after == translate::commit(repaired))))
        )), "the outside tip contains the confirmed repair");
        world.signed_in = None;
        world.sign_in();
        release(&mut world, change);
        outside
    } else {
        repaired
    };
    let head = translate::commit(head);
    for _ in 0..MAX_TICKS {
        world.tick();
        if world.assigned.len() > 8 {
            break;
        }
    }
    let row = change_row(&world, change);
    assert_eq!(row.change.last_head, Some(head), "delivered repair must advance the change: {row:?}");
    let fresh = world.assigned.get(8).expect("successful repair must be reviewed");
    assert_review_head(&world, fresh, head);
    if moved {
        assert_eq!(row.change.repairs, 2, "releasing branch drift keeps the repairs already taken");
    } else {
        assert_eq!(row.change.repairs, 2, "taking a delivery spends no further repair");
    }
    assert!(row.questions.open.is_empty());
    assert!(!matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }));
}

// domain/forge/change/drift.md, 1: the procedure retains the precise hold while its review waits.
#[test]
fn an_external_close_holds_the_change_during_review() {
    use temper_engine_domain_forge_change::{Cause, State};
    const OUTSIDE_AUTHOR: u64 = 2; // The forge world's other collaborator.
    const REVIEW_GATE: u64 = 1; // review_world's configured agent gate.
    let (mut world, reviewer, head) = review_world();
    let change = requester(&world, reviewer.task);
    let pull = change_row(&world, change).pull.expect("reviewed pull");
    world.external(OUTSIDE_AUTHOR, raw::Op::Write(raw::Write::Close { number: pull }));
    // A keep may have backed off to poll_max; allow its close read and the
    // procedure's fresh-read chain one queue window to finish.
    let until = world
        .env
        .now
        .saturating_add(world.env.limits.forge.client.poll_max)
        .saturating_add(world.env.limits.forge.queue_window);
    while world.env.now < until {
        world.tick();
    }
    let row = change_row(&world, change);
    let State::Held { was, hold } = &row.change.state else { panic!("held change") };
    assert_eq!(**was, State::Gating { head, asked: Box::new([REVIEW_GATE]) });
    assert_eq!(hold.cause, Cause::PullClosed);
    assert!(matches!(live_task(&world, change).phase, tasks::Phase::Held { why: tasks::Hold::Drift, .. }));
    assert_eq!(
        row.delegate,
        Some((reviewer.task, temper_engine_domain_forge_change::Delegate::Gate { number: REVIEW_GATE, head }))
    );
    assert_eq!(world.merges, 0);
}

fn wait_held(world: &mut World, task: u64) {
    for _ in 0..MAX_TICKS {
        world.tick();
        if matches!(live_task(world, task).phase, tasks::Phase::Held { .. }) && world.store.pending.is_empty() {
            return;
        }
    }
    panic!("change did not hold: {:?}", change_row(world, task));
}

const AFTER_REVIEW_HOLD: usize = 5; // Coordinator, producer and three review attempts.

fn held_review() -> (World, u64, [u8; 32]) {
    held_review_in(review_fixture())
}

fn held_review_in(world: World) -> (World, u64, [u8; 32]) {
    use temper_engine_domain_forge_change::{Cause, GateFailure, State};
    const LAST_FAILURE: &[u8] = b"still cannot read";
    // temper/docs/design/domain/forge/change/gates.md, 1: the third failure holds, with no verdict.
    let (mut world, first, head) = review_in(world);
    let change = requester(&world, first.task);
    for (index, reason) in
        [b"cannot read the pull".as_slice(), b"cannot judge the diff", LAST_FAILURE].into_iter().enumerate()
    {
        let review = if index == 0 { first.clone() } else { next_assignment(&mut world, index + 2) };
        assert_eq!(requester(&world, review.task), change);
        assert_review_head(&world, &review, head);
        let failures = u32::try_from(index).expect("review count");
        let expected = [GateFailure { number: 1, count: failures }];
        let row = change_row(&world, change);
        assert_eq!(row.change.gate_failures.as_ref(), if failures == 0 { &[][..] } else { &expected[..] });
        finish_review(&mut world, &review, tasks::TaskResult::Failure { reason: reason.into() });
    }
    wait_held(&mut world, change);
    let row = change_row(&world, change);
    let State::Held { was, hold } = &row.change.state else { panic!("review hold") };
    assert!(matches!(was.as_ref(), State::Gating { head: held_head, .. } if *held_head == head));
    assert_eq!(hold.cause, Cause::Failed);
    assert!(hold.words.windows(LAST_FAILURE.len()).any(|part| part == LAST_FAILURE));
    assert_eq!(row.change.gate_failures.as_ref(), &[GateFailure { number: 1, count: 3 }]);
    assert_eq!(row.change.repairs, 0);
    assert!(row.verdicts.is_empty());
    assert_eq!(world.merges, 0);
    assert_eq!(world.assigned.len(), AFTER_REVIEW_HOLD, "no fourth review or repair");
    let live = live_task(&world, change);
    let tasks::Phase::Held { why: tasks::Hold::EffectFailed, source: Some(source), .. } = &live.phase else {
        panic!("the change task has the failed review hold")
    };
    assert!(matches!(source.as_ref(), tasks::HoldSource::Account { words, .. } if words == &hold.words));
    (world, change, head)
}

fn release(world: &mut World, task: u64) {
    release_held(world, task, false);
}

fn release_act(world: &World, task: u64) -> engine::Event {
    let revision = live_task(world, task).revisions.hold;
    let mut key = [95; 16];
    key[15] = u8::try_from(revision).expect("small hold revision");
    engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Release { task, revision, again: None },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(950 + revision)),
                    sign_in: world.signed_in.expect("owner signed in"),
                    key,
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    })
}

fn release_held(world: &mut World, task: u64, judgement: bool) {
    use temper_engine_domain_forge_change::State;
    let revision = live_task(world, task).revisions.hold;
    world.send(release_act(world, task));
    // Inspect the decision before either row is durable or any forge read answers.
    let writes = world
        .store
        .pending
        .iter()
        .find_map(|(_, writes)| {
            writes
                .iter()
                .any(|write| {
                    matches!(write,
                        engine::Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))))
                            if row.number == task && !matches!(row.phase, tasks::Phase::Held { .. })
                    )
                })
                .then_some(writes)
        })
        .unwrap_or_else(|| {
            panic!(
                "release commit: task {task}, hold {revision}, phase {:?}, change {:?}, pending {:?}",
                live_task(world, task).phase,
                change_row(world, task).change.state,
                world.store.pending
            )
        });
    assert!(
        writes.iter().any(|write| matches!(write,
            engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(),
                forge_top::Stored::ChangeHot(row) if row.task == task
                    && matches!(row.change.state, State::Held { .. }) == judgement
                    && row.change.gate_failures.is_empty()
                    && row.change.released.is_some())
        )),
        "the same commit admits the change's release, retaining judgement inputs until the fresh read"
    );
}

fn held_producer() -> (World, u64, engine::Assignment, Box<[u8]>) {
    use temper_engine_domain_forge_change::{Cause, Hold, State};
    const FAILURE: &[u8] = b"cannot finish the files";
    let (mut world, _, producer, branch) = change_world(false, 1000, None);
    let task = requester(&world, producer.task);
    finish_review(&mut world, &producer, tasks::TaskResult::Failure { reason: FAILURE.into() });
    wait_held(&mut world, task);
    let live = live_task(&world, task);
    assert_eq!(
        change_row(&world, task).change.state,
        State::Held {
            was: Box::new(State::Producing { requested: true }),
            hold: Hold {
                cause: Cause::Failed,
                since: live.held_since.expect("task's hold decision time"),
                words: FAILURE.into(),
                judged: None,
            }
        }
    );
    assert_eq!(change_row(&world, task).change.last_head, None);
    assert_eq!(live.made, 2, "change itself and first producer");
    (world, task, producer, branch)
}

#[test]
fn a_released_change_makes_a_fresh_producer_and_its_requester_hears_it_land() {
    let (mut world, task, first, branch) = held_producer();
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(ended)))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(first.task))))
    else {
        panic!("failed producer ended")
    };
    let spec = ended.spec.clone();
    let parent = requester(&world, task);
    release(&mut world, task);
    let fresh = next_assignment(&mut world, 2);
    assert_ne!(fresh.task, first.task);
    assert_eq!(requester(&world, fresh.task), task);
    assert_eq!(fresh.charter, first.charter);
    assert_eq!(live_task(&world, fresh.task).spec, spec, "same producing brief");
    assert_eq!(live_task(&world, task).made, 3, "fresh producer is one more task");
    assert_eq!(world.assigned.len(), 3, "one fresh producer");
    produce(&mut world, &fresh, &branch);
    assert_lands(&mut world, task);
    for _ in 0..MAX_TICKS {
        world.tick();
        if live_task(&world, parent).inbox.iter().any(|word| {
            word.from == tasks::Party::Task(task)
                && matches!(word.kind, tasks::MessageKind::Result(tasks::ResultKind::Change { .. }))
        }) {
            return;
        }
    }
    panic!("requester did not hear its released change land");
}

#[test]
fn a_released_failed_producer_needs_another_task_and_a_second_release_holds_again() {
    let (mut world, task, _, _) = held_producer();
    change_authority(&mut world, task, Some(1), None, None);
    release(&mut world, task);
    wait_held(&mut world, task);
    assert_authority_hold(
        &world,
        task,
        temper_engine_domain_forge_change::AuthorityLack::Tasks,
        b"its 1 tasks are made",
        false,
    );
    assert_eq!(live_task(&world, task).made, 2);
    assert_eq!(world.assigned.len(), 2, "no replacement attempted");
    release(&mut world, task);
    wait_held(&mut world, task);
    assert_authority_hold(
        &world,
        task,
        temper_engine_domain_forge_change::AuthorityLack::Tasks,
        b"its 1 tasks are made; released without more tasks",
        true,
    );
    assert_eq!(live_task(&world, task).made, 2);
    assert_eq!(world.assigned.len(), 2);
}

fn approve(world: &mut World, reviewer: &engine::Assignment) {
    finish_review(
        world,
        reviewer,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 1,
            fields: Box::new([]),
            words: b"approved".as_slice().into(),
        },
    );
}

fn assert_lands(world: &mut World, task: u64) {
    for _ in 0..MAX_TICKS {
        world.tick();
        if matches!(change_row(world, task).change.state, temper_engine_domain_forge_change::State::Landed { .. }) {
            assert_eq!(world.merges, 1);
            return;
        }
    }
    panic!("released change did not land: {:?}", change_row(world, task));
}

#[test]
fn a_released_change_asks_its_review_afresh() {
    let (mut world, change, head) = held_review();
    release(&mut world, change);
    let fresh = next_assignment(&mut world, AFTER_REVIEW_HOLD);
    assert_review_head(&world, &fresh, head);
    assert!(change_row(&world, change).change.gate_failures.is_empty());
    approve(&mut world, &fresh);
    assert_lands(&mut world, change);
}

#[test]
fn a_released_change_counts_its_review_tries_anew() {
    let (mut world, change, head) = held_review();
    release(&mut world, change);
    let fresh = next_assignment(&mut world, AFTER_REVIEW_HOLD);
    assert_review_head(&world, &fresh, head);
    finish_review(&mut world, &fresh, tasks::TaskResult::Failure { reason: b"cannot read again".as_slice().into() });
    let retry = next_assignment(&mut world, AFTER_REVIEW_HOLD + 1);
    assert_review_head(&world, &retry, head);
    assert_eq!(
        change_row(&world, change).change.gate_failures.as_ref(),
        &[temper_engine_domain_forge_change::GateFailure { number: 1, count: 1 }]
    );
    assert!(!matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }));
    approve(&mut world, &retry);
    assert_lands(&mut world, change);
}

fn cancel_and_assert_panel_ended(world: &mut World, task: u64) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Cancel {
                    task,
                    reason: b"cancel held change".as_slice().into(),
                    grace: None,
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(951)),
                    sign_in: world.signed_in.expect("owner signed in"),
                    key: [96; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    for _ in 0..MAX_TICKS {
        world.tick();
        if world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)))) {
            assert_eq!(change_row(world, task).change.state, temper_engine_domain_forge_change::State::Ended);
            world.send(engine::Event::Party(engine::PartyInput::Watch {
                watcher: Token::new(952),
                sign_in: world.signed_in.expect("owner signed in"),
                subject: jig_domain_core::documents::Watched::Application {
                    scope: people::ApplicationScope::Project(1),
                    connector: 0,
                    subject: Token::new(task),
                },
                window: jig_domain_core::documents::Window { rows: 0, after: None },
            }));
            for _ in 0..MAX_TICKS {
                world.tick();
                if let Some((_, panel)) = world.panels.iter().find(|(watcher, _)| *watcher == Token::new(952)) {
                    assert_eq!(panel.step, forge_top::PanelStep::Ended);
                    assert_eq!(panel.hold, None);
                    assert_eq!(panel.runs, None);
                    assert_eq!(world.merges, 0);
                    return;
                }
            }
            panic!("ended change's retained panel was not delivered");
        }
    }
    panic!("cancel did not end the held task");
}

#[test]
fn a_cancelled_held_change_ends_its_panel() {
    let (mut world, change, _) = held_review();
    cancel_and_assert_panel_ended(&mut world, change);
}

/// Restore the held snapshot for each cause, then exercise the person's real release/cancel route.
fn held_for(why: temper_engine_domain_forge_change::Cause) -> (World, u64, [u8; 32]) {
    use temper_engine_domain_forge_change::{Cause, GateKind, GateReport, State, Status};
    let (mut world, task, head) = held_review();
    let mut row = change_row(&world, task).clone();
    row.change.state = State::Held {
        was: Box::new(State::Gating { head, asked: Box::new([]) }),
        hold: temper_engine_domain_forge_change::Hold::new(why, skein_lib::Wall::EPOCH),
    };
    row.change.gate_failures = Box::new([]);
    match why {
        Cause::Repairs => {
            row.change.repairs = world.env.limits.forge.change_policy.repairs;
            row.verdicts = Box::new([GateReport { revision: 0, number: 1, head, status: Status::Failed }]);
        }
        Cause::Rejected => {
            row.change.gates[0].kind = GateKind::Person;
            row.verdicts = Box::new([GateReport { revision: 0, number: 1, head, status: Status::Failed }]);
        }
        Cause::BranchMoved => row.drift = Some(Cause::BranchMoved),
        _ => panic!("not a held fixture for {why:?}"),
    }
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Restore {
        record: forge_top::Stored::Change(Box::new(row)),
    })));
    let restored = world.root.forge().change(task).expect("the held snapshot");
    assert!(matches!(&restored.change.state, State::Held { was, hold }
        if hold.cause == why && matches!(was.as_ref(), State::Gating { head: held_head, .. } if *held_head == head)));
    (world, task, head)
}

#[test]
fn releasing_idle_gating_reaches_its_verdict_without_forge_news() {
    let (mut world, task, head) = gating_release_world();
    release(&mut world, task);
    assert_released_ready(&mut world, task, head);
    world.close();
}

#[test]
fn releasing_due_gating_reaches_its_verdict_without_forge_news() {
    let (mut world, task, head) = gating_release_world();
    let old = hold_gating_read(&mut world, task);
    let bound = skein_lib::Wall::from_nanos(
        world.env.wall.as_nanos().saturating_add(world.env.limits.forge.change_policy.stall.as_nanos()),
    );
    // Take the party's release before allowing Jig to offer a later activation.
    world.immediate.push_back(release_act(&world, task));
    world.flush();
    assert_eq!(
        world.root.forge().inspection_change_read_bound(task),
        Some(bound),
        "the release decision already started the replacement gather"
    );
    assert_released_ready(&mut world, task, head);
    world.out.push(old);
    world.collect();
    world.close();
}

fn gating_release_world() -> (World, u64, [u8; 32]) {
    use temper_engine_domain_forge_change::{Cause, GateReport, State, Status};
    let (mut world, task, head) = held_review_in(review_fixture().with_landing_held(true));
    let mut row = change_row(&world, task);
    let State::Held { was, hold } = &row.change.state else { panic!("held at gating") };
    assert!(matches!(was.as_ref(), State::Gating { head: pinned, .. } if *pinned == head));
    assert_eq!(hold.cause, Cause::Failed);
    // The gate has approved this exact head. Model a hold due to a fault
    // outside the change, leaving its branch, base and pull untouched.
    let [gate] = row.change.gates.as_ref() else { panic!("the review gate") };
    row.verdicts =
        Box::new([GateReport { revision: row.spec_revision, number: gate.number, head, status: Status::Passed }]);
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Restore {
        record: forge_top::Stored::Change(Box::new(row)),
    })));
    (world, task, head)
}

fn hold_gating_read(world: &mut World, task: u64) -> engine::Request {
    use temper_engine_domain_forge_change::{EffectResult, Heard, Status};
    const OFFERED_ENTRY: u64 = 9000; // Gating has no write to take this candidate.
    world.held_reads = Some(Vec::new());
    world.hold_read_for = Some(task);
    world.send(engine::Event::Forge(Box::new(forge_top::Event::StepChange {
        task,
        entry: OFFERED_ENTRY,
        heard: Heard {
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: Status::Unknown,
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            effect: EffectResult::None,
            released: false,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: false,
        kept: false,
        merge_job: false,
        pending: Box::new([]),
    })));
    for _ in 0..MAX_TICKS {
        if let Some(read) = world.held_reads.as_mut().and_then(Vec::pop) {
            world.held_reads = None;
            world.hold_read_for = None;
            return read;
        }
        world.tick();
    }
    panic!("the due step has not asked its first read");
}

fn assert_released_ready(world: &mut World, task: u64, head: [u8; 32]) {
    use temper_engine_domain_forge_change::State;
    for _ in 0..MAX_TICKS {
        world.tick();
        if matches!(change_row(world, task).change.state,
            State::Ready { head: ready, .. } | State::Queued { head: ready, .. } if ready == head)
        {
            return;
        }
    }
    panic!("release did not reach its verdict at the same head: {:?}", change_row(world, task).change);
}

#[test]
fn a_released_change_counts_its_repairs_anew() {
    let (mut world, task, _) = held_for(temper_engine_domain_forge_change::Cause::Repairs);
    release(&mut world, task);
    let repair = next_assignment(&mut world, AFTER_REVIEW_HOLD);
    assert!(matches!(live_task(&world, repair.task).contract, tasks::Contract::Change { .. }));
    assert_eq!(change_row(&world, task).change.repairs, 1);
    assert!(!matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }));
}

#[test]
fn a_released_change_with_a_declined_approval_is_held_again() {
    use temper_engine_domain_forge_change::{Cause, State};
    let (mut world, task, head) = held_for(Cause::Rejected);
    world.advance_ticks(MAX_TICKS);
    assert!(matches!(change_row(&world, task).change.state, State::Held { .. }), "forge reads cannot end a rejection");
    let revision = live_task(&world, task).revisions.hold;
    release_held(&mut world, task, true);
    world.advance_ticks(MAX_TICKS);
    assert!(matches!(
        change_row(&world, task).change.state,
        State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::Rejected, .. }, .. }
    ));
    let State::Held { hold, .. } = change_row(&world, task).change.state else { panic!("rejection re-held") };
    let hex = forge_top::commit_text(&head);
    assert_eq!(hold.words.as_ref(), [b"not measured again: its rejection at ".as_slice(), &hex[..12], b" stands; it goes on once the person answers their gate again.\n\na person rejected its required gate; resolve the rejection before releasing; change was gating"].concat());
    assert!(matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }));
    assert!(live_task(&world, task).revisions.hold > revision, "a fresh task hold matches the unchanged verdict");
    assert_eq!(world.assigned.len(), AFTER_REVIEW_HOLD, "a declined approval is not asked again at the same head");
}

#[test]
fn releasing_the_same_rejection_twice_keeps_its_account() {
    use temper_engine_domain_forge_change::{Cause, State};
    let (mut world, task, head) = held_for(Cause::Rejected);
    world.advance_ticks(MAX_TICKS);
    let hex = forge_top::commit_text(&head);
    let expected = [
        b"not measured again: its rejection at ".as_slice(),
        &hex[..12],
        b" stands; it goes on once the person answers their gate again.\n\n",
        b"a person rejected its required gate; resolve the rejection before releasing; change was gating",
    ]
    .concat();
    let assigned = world.assigned.len();
    for release in 1..=2 {
        world.signed_in = None;
        world.sign_in();
        let revision = live_task(&world, task).revisions.hold;
        release_held(&mut world, task, true);
        world.advance_ticks(MAX_TICKS);
        let State::Held { hold, .. } = change_row(&world, task).change.state else { panic!("rejection re-held") };
        assert_eq!(hold.cause, Cause::Rejected);
        assert_eq!(hold.words.as_ref(), expected, "saved hold after release {release}");
        let task = live_task(&world, task);
        assert!(task.revisions.hold > revision);
        let tasks::Phase::Held { source: Some(source), .. } = &task.phase else { panic!("task re-held") };
        let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("rejection account") };
        assert_eq!(words.as_ref(), expected, "task account after release {release}");
        assert_eq!(world.assigned.len(), assigned);
    }
    world.close();
}

#[test]
fn a_released_change_checks_its_moved_branch_afresh() {
    let (mut world, task, old) = held_for(temper_engine_domain_forge_change::Cause::BranchMoved);
    let branch = change_row(&world, task).branch.clone();
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, FILE, b"a person's new diff", 2)
        .expect("person moved the held branch");
    let head = translate::commit(head);
    assert_ne!(head, old);
    release(&mut world, task);
    let fresh = next_assignment(&mut world, AFTER_REVIEW_HOLD);
    assert_review_head(&world, &fresh, head);
    assert_eq!(change_row(&world, task).change.last_head, Some(head));
    assert_eq!(change_row(&world, task).drift, None);
    approve(&mut world, &fresh);
    assert_lands(&mut world, task);
}

#[test]
fn a_cancelled_change_held_for_repairs_ends_its_panel() {
    let (mut world, task, _) = held_for(temper_engine_domain_forge_change::Cause::Repairs);
    cancel_and_assert_panel_ended(&mut world, task);
}

#[test]
fn a_cancelled_change_with_a_declined_approval_ends_its_panel() {
    let (mut world, task, _) = held_for(temper_engine_domain_forge_change::Cause::Rejected);
    cancel_and_assert_panel_ended(&mut world, task);
}

#[test]
fn a_cancelled_change_with_a_moved_branch_ends_its_panel() {
    let (mut world, task, _) = held_for(temper_engine_domain_forge_change::Cause::BranchMoved);
    cancel_and_assert_panel_ended(&mut world, task);
}

fn observed_move(world: &World, task: u64, head: [u8; 32]) -> bool {
    world.store.rows.values().any(|record| {
        matches!(record,
        Record::Forge { row } if matches!(row.as_ref(), forge_top::Stored::Hold(hold)
            if hold.task == task && matches!(&hold.drift,
                Some(forge_top::Drift { change: forge_top::DriftChange::Branch { observed: Some(observed), .. }, .. })
                    if *observed == head)))
    })
}

#[test]
fn a_released_moved_change_is_not_held_again_while_its_fresh_read_is_slow() {
    const SLOW_READ_TICKS: u32 = 600;
    let (mut world, task, _) = held_for(temper_engine_domain_forge_change::Cause::BranchMoved);
    let branch = change_row(&world, task).branch.clone();
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, FILE, b"new diff", 2)
        .expect("person moved the branch");
    let head = translate::commit(head);
    for _ in 0..SLOW_READ_TICKS {
        world.tick();
        if observed_move(&world, task, head) {
            break;
        }
    }
    assert!(observed_move(&world, task, head), "the branch's drift is observed before release");
    world.slow_branch = Some(branch);
    world.slow_branch_latency = Duration::from_secs(5);
    release(&mut world, task);
    for _ in 0..SLOW_READ_TICKS {
        world.tick();
        if let Some(fresh) = world.assigned.get(AFTER_REVIEW_HOLD) {
            assert_review_head(&world, fresh, head);
            assert!(!matches!(live_task(&world, task).phase, tasks::Phase::Held { .. }));
            return;
        }
    }
    panic!("the released change was held again: {:?}", live_task(&world, task).phase);
}

fn past_tasks() -> (World, u64, [u8; 32]) {
    let (mut world, task, head) = held_review();
    let original = live_task(&world, task);
    assert_eq!(original.made, 5, "change, producer and three review attempts");
    assert_eq!(original.authority.delegation.tasks, 6);
    release(&mut world, task);
    // Release clears review tries, not lifetime tasks. The last two tasks
    // can run; while still below the review retry limit, the next is refused.
    for (offset, reason) in [b"review unavailable".as_slice(), b"review still unavailable"].into_iter().enumerate() {
        let review = next_assignment(&mut world, AFTER_REVIEW_HOLD + offset);
        assert_review_head(&world, &review, head);
        finish_review(&mut world, &review, tasks::TaskResult::Failure { reason: reason.into() });
    }
    wait_held(&mut world, task);
    assert_eq!(live_task(&world, task).made, 7, "change and all six delegates");
    assert_eq!(
        change_row(&world, task).change.gate_failures.as_ref(),
        &[temper_engine_domain_forge_change::GateFailure { number: 1, count: 2 }]
    );
    (world, task, head)
}

fn assert_authority_hold(
    world: &World,
    task: u64,
    lack: temper_engine_domain_forge_change::AuthorityLack,
    words: &[u8],
    released: bool,
) {
    use temper_engine_domain_forge_change::{Cause, State};
    let row = change_row(world, task);
    let State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::Authority(cause), .. }, .. } =
        row.change.state
    else {
        panic!("{:?}", row.change.state)
    };
    assert_eq!(cause.lack, lack);
    assert_eq!(cause.released, released);
    let expected = if lack == temper_engine_domain_forge_change::AuthorityLack::Spend {
        tasks::Hold::Budget
    } else {
        tasks::Hold::Procedure
    };
    assert!(
        matches!(live_task(world, task).phase, tasks::Phase::Held { why, .. } if why == expected),
        "never left due"
    );
    let way = format!("; cancel: task cancel {task} REASON");
    let parent = requester(world, task);
    assert!(
        live_task(world, parent).inbox.iter().any(|word| word.from == tasks::Party::Task(task)
            && word.words.windows(words.len()).any(|part| part == words)
            && word.words.windows(way.len()).any(|part| part == way.as_bytes())),
        "requester heard the precise cause and actionable recovery"
    );
    let live = live_task(world, task);
    assert_eq!(cause.recovery.task, task);
    assert_eq!(cause.recovery.spec, live.revisions.spec);
    assert_eq!(cause.recovery.hold, live.revisions.hold);
    let needed = u64::from(live.made);
    assert_eq!(cause.recovery.tasks, needed);
    let printed = temper_engine_domain_forge_change::authority_words(cause);
    assert!(printed.ends_with(b"; or ask afresh; bare release holds again"));
    if lack == temper_engine_domain_forge_change::AuthorityLack::Tasks {
        let amendment = format!("task amend {task} --rev {} --tasks {} REASON; then ", live.revisions.spec, needed + 2);
        assert!(printed.windows(amendment.len()).any(|part| part == amendment.as_bytes()));
        let release = format!("task release {task} --hold {}", live.revisions.hold);
        assert!(printed.windows(release.len()).any(|part| part == release.as_bytes()));
    }
}

#[test]
fn a_change_past_its_tasks_holds_naming_them() {
    let (world, task, _) = past_tasks();
    assert_authority_hold(
        &world,
        task,
        temper_engine_domain_forge_change::AuthorityLack::Tasks,
        b"its 6 tasks are made",
        false,
    );
    assert_eq!(world.assigned.len(), 7, "chat and exactly six delegates");
}

#[test]
fn a_bare_release_of_a_change_past_its_tasks_holds_it_again() {
    let (mut world, task, _) = past_tasks();
    assert_authority_hold(
        &world,
        task,
        temper_engine_domain_forge_change::AuthorityLack::Tasks,
        b"its 6 tasks are made",
        false,
    );
    release(&mut world, task);
    world.advance_ticks(MAX_TICKS);
    assert_authority_hold(
        &world,
        task,
        temper_engine_domain_forge_change::AuthorityLack::Tasks,
        b"released without more tasks",
        true,
    );
    assert_eq!(world.assigned.len(), 7, "no delegate attempted");
}

fn change_authority(world: &mut World, task: u64, tasks: Option<u32>, depth: Option<u32>, spend: Option<u64>) {
    let row = live_task(world, task);
    let mut authority = row.authority.clone();
    if let Some(tasks) = tasks {
        authority.delegation.tasks = tasks;
    }
    if let Some(depth) = depth {
        authority.delegation.depth = depth;
    }
    if let Some(spend) = spend {
        authority.budget.spend = spend;
    }
    amend_change_authority(world, task, authority);
}

fn amend_change_authority(world: &mut World, task: u64, authority: tasks::Authority) {
    let revision = live_task(world, task).revisions.spec;
    // Its existing funder has the unspent allowance; the person's pool is fully
    // allotted to that requester in this small world.
    let parent = world.assigned[0].clone();
    let event = world.protocol.call(
        CHANNEL,
        parent.task,
        parent.attempt,
        97,
        engine::Call {
            completion: 97,
            position: 1,
            tool: engine::Tool::Amend {
                keep_parameters: false,
                target: task,
                revision,
                amendment: temper_engine_domain_world::fixtures::task_amendment(
                    None,
                    Some(authority),
                    b"more authority for the change's next step",
                ),
            },
        },
    );
    world.send(event);
    for _ in 0..MAX_TICKS {
        world.tick();
        if live_task(world, task).revisions.spec > revision && world.store.pending.is_empty() {
            return;
        }
    }
    panic!("amendment committed: {:?}", world.answers);
}

// review_world has consumed the producer and review; the chat is also assigned.
const PRODUCER_AND_REVIEW: u32 = 2;
const BEFORE_REPAIR: usize = 3;

fn rejected_review_with_tasks(tasks: u32) -> (World, u64) {
    let world = World::configured_policy(true, true, false, 1000, Gate { agent: true, ..Gate::default() }, None);
    let (mut world, _, producer, branch) = change_world_in(world, Change::default());
    let change = requester(&world, producer.task);
    // Set the repair's authority before asking its review: an amendment during
    // that review would ask a new one instead (gates.md, 1, Valid at a spec revision).
    change_authority(&mut world, change, Some(tasks), None, None);
    produce(&mut world, &producer, &branch);
    let reviewer = next_assignment(&mut world, 2);
    finish_review(
        &mut world,
        &reviewer,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 2,
            fields: Box::new([]),
            words: b"repair the diff".as_slice().into(),
        },
    );
    (world, change)
}

#[test]
fn one_task_left_admits_the_reviews_repair() {
    use temper_engine_domain_forge_change::{Repair, State};
    const WITH_REPAIR: u32 = PRODUCER_AND_REVIEW + 1;
    let (mut world, change) = rejected_review_with_tasks(WITH_REPAIR);
    let repair = next_assignment(&mut world, BEFORE_REPAIR);
    assert_eq!(requester(&world, repair.task), change, "jig admitted the change's repair");
    assert!(matches!(live_task(&world, repair.task).contract, tasks::Contract::Change { .. }));
    assert_eq!(change_row(&world, change).change.state, State::Repairing { requested: true, why: Repair::Gate(1) });
    let row = live_task(&world, change);
    assert_eq!(row.authority.delegation.tasks, WITH_REPAIR);
    assert_eq!(row.made, WITH_REPAIR + 1, "made counts the change itself; its final task was admitted");
    assert!(!matches!(row.phase, tasks::Phase::Held { .. }));
}

#[test]
fn no_tasks_left_holds_before_the_reviews_repair() {
    let (mut world, change) = rejected_review_with_tasks(PRODUCER_AND_REVIEW);
    wait_held(&mut world, change);
    assert_authority_hold(
        &world,
        change,
        temper_engine_domain_forge_change::AuthorityLack::Tasks,
        b"its 2 tasks are made",
        false,
    );
    assert_eq!(live_task(&world, change).made, PRODUCER_AND_REVIEW + 1);
    assert_eq!(world.assigned.len(), BEFORE_REPAIR, "no repair was attempted");
    assert_eq!(change_row(&world, change).change.repairs, 0);
}

#[test]
fn a_release_with_more_tasks_lets_it_go_on() {
    let (mut world, task, head) = past_tasks();
    assert_authority_hold(
        &world,
        task,
        temper_engine_domain_forge_change::AuthorityLack::Tasks,
        b"its 6 tasks are made",
        false,
    );
    change_authority(&mut world, task, Some(8), None, None);
    release(&mut world, task);
    let fresh = next_assignment(&mut world, 7);
    assert_review_head(&world, &fresh, head);
    approve(&mut world, &fresh);
    assert_lands(&mut world, task);
}

#[test]
fn a_change_past_its_depth_holds_naming_it() {
    let (mut world, task, _) = held_review();
    change_authority(&mut world, task, None, Some(0), None);
    release(&mut world, task);
    world.advance_ticks(MAX_TICKS);
    assert_authority_hold(
        &world,
        task,
        temper_engine_domain_forge_change::AuthorityLack::Depth,
        b"its depth is used",
        false,
    );
}

#[test]
fn a_change_below_a_runs_reserve_holds_naming_it() {
    let (mut world, task, _) = held_review_in(review_fixture().with_budgets_on());
    let spent = live_task(&world, task).numbers.spent + live_task(&world, task).numbers.spent_below;
    change_authority(&mut world, task, None, None, Some(spent + 1));
    release(&mut world, task);
    world.advance_ticks(MAX_TICKS);
    assert_authority_hold(
        &world,
        task,
        temper_engine_domain_forge_change::AuthorityLack::Spend,
        b"its spend is below a run's reserve",
        false,
    );
}

#[test]
fn a_producers_result_is_a_push_while_gating_and_only_the_change_reports_a_landing() {
    let (mut world, _, producer, branch) = change_world_with_gate(false, 1000, None, true);
    let change = requester(&world, producer.task);
    assert!(matches!(live_task(&world, producer.task).contract, tasks::Contract::Change { kind: 2, .. }));
    produce(&mut world, &producer, &branch);
    let reviewer = next_assignment(&mut world, 2);
    assert!(matches!(change_row(&world, change).change.state, temper_engine_domain_forge_change::State::Gating { .. }));
    assert_eq!(world.merges, 0);
    let push = ended_result(&world, producer.task).clone();
    assert!(matches!(&push, tasks::TaskResult::Change { kind: 2, words, .. }
        if words.as_ref() == b"pushed" && !words.windows(6).any(|word| word.eq_ignore_ascii_case(b"landed"))));
    approve(&mut world, &reviewer);
    assert_lands(&mut world, change);
    world.advance_ticks(MAX_TICKS);
    assert_eq!(ended_result(&world, producer.task), &push);
    assert!(matches!(ended_result(&world, change), tasks::TaskResult::Change { kind: 1, words, .. }
        if words.split(|byte| *byte == b'\n').next().is_some_and(|line| line.len() == 32 && line.iter().all(u8::is_ascii_hexdigit))));
}

fn ended_result(world: &World, task: u64) -> &tasks::TaskResult {
    let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)));
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) = world.store.rows.get(&key)
    else {
        panic!("ended task {task}")
    };
    let tasks::Phase::Ended(tasks::Ending::Done(result)) = &row.phase else { panic!("successful task") };
    result
}

#[test]
#[expect(clippy::too_many_lines, reason = "the funding story spans cancellation, repair, fresh review and landing")]
fn a_review_at_a_head_whose_ci_fails_is_cancelled_and_the_repair_is_funded() {
    use temper_engine_domain_forge_change::{State, Status};
    let world = World::configured_policy(true, true, false, 1000, Gate { agent: true, ..Gate::default() }, None);
    let (mut world, _, producer, branch) =
        temper_engine_domain_world::forge_routes::change_world_funded(world, Change::default(), 10);
    world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() }));
    let first_head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, FILE, CONTENT, 1)
        .expect("producer pushed H1");
    let event = world.protocol.answer(
        CHANNEL,
        producer.task,
        producer.attempt,
        3,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    let first_review = next_assignment(&mut world, 2);
    let change = requester(&world, first_review.task);
    assert_eq!(world.fake.branch(b"org/repo", &branch), Some(first_head));
    assert_review_head(&world, &first_review, translate::commit(first_head));
    assert_eq!(live_task(&world, change).numbers, tasks::Numbers { budget: 10, spent: 0, spent_below: 3, reserved: 7 });
    assert_eq!(live_task(&world, first_review.task).numbers.budget, 7);
    world.external(
        1,
        raw::Op::Write(raw::Write::Status {
            commit: first_head,
            context: b"build".as_slice().into(),
            state: raw::Check::Failed,
            description: Box::new([]),
            link: Box::new([]),
        }),
    );
    for _ in 0..MAX_TICKS {
        world.tick();
        if change_row(&world, change).change.state == (State::CancellingGates { head: translate::commit(first_head) }) {
            break;
        }
    }
    let row = change_row(&world, change);
    assert_eq!(row.change.state, State::CancellingGates { head: translate::commit(first_head) });
    assert_eq!(row.change.repairs, 0);
    assert_eq!(world.assigned.len(), 3, "no repair while the review holds its funds");
    let tasks::Phase::Closing(closing) = &live_task(&world, first_review.task).phase else {
        panic!("review was not cancelled: {:?}", live_task(&world, first_review.task).phase);
    };
    let tasks::Ending::Cancelled { reason, .. } = &closing.ending else { panic!("cancelled review") };
    let mut digits = String::new();
    for byte in &translate::commit(first_head)[..20] {
        write!(&mut digits, "{byte:02x}").expect("head digits");
    }
    assert_eq!(reason.as_ref(), format!("CI failed at head {digits}").as_bytes());
    // The worker drains only now. Even a racing approval is discarded on this failed head.
    let event = world.protocol.answer(
        CHANNEL,
        first_review.task,
        first_review.attempt,
        0,
        tasks::End::Finished {
            result: tasks::TaskResult::Verdict {
                raised: Box::new([]),
                code: 1,
                fields: Box::new([]),
                words: b"approved".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    let repair = next_assignment(&mut world, 3);
    assert!(matches!(live_task(&world, repair.task).contract, tasks::Contract::Change { .. }));
    assert_eq!(live_task(&world, repair.task).numbers.budget, 7, "cancelled reservation funds the repair");
    let row = change_row(&world, change);
    assert_eq!(row.change.repairs, 1);
    assert!(row.verdicts.is_empty());
    assert!(row.change.gate_failures.is_empty(), "cancellation uses no failed-review retry");
    assert_eq!(live_task(&world, change).made, 4, "producer, cancelled review and repair each count as made");
    let second_head = world.run_push_edit(&repair, &branch, FILE, b"repaired", 1);
    assert_ne!(second_head, first_head);
    let event = world.protocol.answer(
        CHANNEL,
        repair.task,
        repair.attempt,
        0,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"repaired".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    let second_review = next_assignment(&mut world, 4);
    assert_review_head(&world, &second_review, translate::commit(second_head));
    assert_ne!(first_review.task, second_review.task);
    let event = world.protocol.answer(
        CHANNEL,
        second_review.task,
        second_review.attempt,
        0,
        tasks::End::Finished {
            result: tasks::TaskResult::Verdict {
                raised: Box::new([]),
                code: 1,
                fields: Box::new([]),
                words: b"approved".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    for _ in 0..MAX_TICKS {
        world.tick();
        if world.merges == 1 {
            break;
        }
    }
    assert_eq!(world.merges, 1, "H2 lands after its fresh review");
    let row = change_row(&world, change);
    assert_eq!(row.change.repairs, 1);
    assert!(row.change.gate_failures.is_empty());
    assert!(
        row.verdicts
            .iter()
            .all(|report| report.head == translate::commit(second_head) && report.status == Status::Passed)
    );
}

/// Stop after the producer releases its reservation, before the review is delegated.
fn before_review(budgets_on: bool) -> (World, u64) {
    let mut documents = jig_protocol_config_fixtures::small().core.documents;
    // The task read includes the change's grants and its amendment offers.
    documents.grants = 16;
    let world =
        World::configured_policy(true, true, false, 1000, Gate { agent: true, ..Gate::default() }, Some(documents));
    let world = if budgets_on { world.with_budgets_on() } else { world };
    let (mut world, _, producer, branch) = change_world_in(world, Change::default());
    let change = requester(&world, producer.task);
    produce(&mut world, &producer, &branch);
    let producer_key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(producer.task)));
    for _ in 0..MAX_TICKS {
        world.tick();
        if !world.store.rows.contains_key(&producer_key) && live_task(&world, change).numbers.reserved == 0 {
            assert_eq!(world.assigned.len(), 2, "no review before this cut");
            return (world, change);
        }
    }
    panic!("producer did not settle its reservation");
}

fn read_change_task(world: &mut World, change: u64) -> Box<jig_domain_core::documents::Task> {
    use jig_domain_core::{
        documents::Document,
        reads::{Answer, Read},
    };
    let Some(Answer::Document(document)) = super::paths::read(world, Read::Task { task: change }) else {
        panic!("change task read");
    };
    let Document::Task(task) = *document else { panic!("task document") };
    task
}

#[test]
fn a_review_without_spend_holds_for_budget_before_delegating() {
    let (mut world, change) = before_review(true);
    let numbers = live_task(&world, change).numbers;
    change_authority(&mut world, change, None, None, Some(numbers.spent + numbers.spent_below + 1));
    wait_held(&mut world, change);
    assert_authority_hold(
        &world,
        change,
        temper_engine_domain_forge_change::AuthorityLack::Spend,
        b"its spend is below a run's reserve",
        false,
    );
    assert!(change_row(&world, change).pull.is_some(), "the pull opens before review admission");
    assert_eq!(world.assigned.len(), 2, "no unfunded reviewer is made");
    let task = read_change_task(&mut world, change);
    assert_eq!(task.hold.as_ref().map(|hold| hold.reason), Some(tasks::Hold::Budget));
    let words = task.hold.as_ref().expect("budget hold").words.as_ref().expect("spend account").bytes.as_ref();
    for expected in [b"spend".as_slice(), b"task cancel", b"ask afresh", b"bare release holds again"] {
        assert!(words.windows(expected.len()).any(|part| part == expected));
    }
    assert_eq!(world.merges, 0);
}

#[test]
fn a_review_without_charter_authority_holds_naming_the_missing_executor() {
    let (mut world, change) = before_review(false);
    let mut authority = live_task(&world, change).authority.clone();
    authority.delegation.kinds = Box::new([tasks::AuthorityExecutor::Charter(2)]);
    amend_change_authority(&mut world, change, authority);
    wait_held(&mut world, change);
    assert!(change_row(&world, change).pull.is_some());
    assert_eq!(world.assigned.len(), 2, "no reviewer without charter authority");
    let task = read_change_task(&mut world, change);
    let hold = task.hold.expect("refused batch holds the procedure");
    assert_eq!(hold.reason, tasks::Hold::Procedure);
    let words = hold.words.expect("hold carries its connector account");
    let words = std::str::from_utf8(&words.bytes).expect("hold words");
    assert!(words.contains("charter 4 is outside this task's own delegation"), "{words}");
    assert_eq!(world.merges, 0);
}

fn concurrent_change(world: &mut World, key: u8, words: &[u8]) -> u64 {
    let chat = temper_engine_domain_world::forge_routes::start_change_owner(
        world,
        key,
        &[b'x'; 128],
        tasks::TemplateBudget::AsAllowed { cap: Some(100) },
    );
    let answer = super::change_tool::change(world, &chat, u64::from(key) + 100, None, words);
    let engine::CallAnswer::Delegated(made) = answer else { panic!("chat {key} change delegated: {answer:?}") };
    let task = made[0].task;
    let end = world.protocol.answer(CHANNEL, chat.task, chat.attempt, 5, tasks::End::Parked, engine::Parts::none());
    world.send(end);
    task
}

pub(super) fn producer_for(world: &mut World, change: u64) -> engine::Assignment {
    for _ in 0..MAX_TICKS {
        world.tick();
        for run in &world.assigned {
            if let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
                world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(run.task))))
                && row.requester == tasks::Party::Task(change)
                && change_row(world, change).delegate.is_some_and(|(child, _)| child == run.task)
            {
                return run.clone();
            }
        }
    }
    panic!("change {change} has no producer: {:?}; answers {:?}", live_task(world, change), world.answers);
}

pub(crate) fn pending_large_with_alpha_and_beta(tasks: u32) -> (World, u64, u64, u64) {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method};
    let mut documents = jig_protocol_config_fixtures::small().core.documents;
    documents.grants = 32;
    documents.text_bytes = 512;
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate { agent: true, ..Gate::default() },
        Some(documents),
        StoryLimits { slots: Some(8), tasks: Some(tasks), forge_charter: Some(2), ..StoryLimits::default() },
    );
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method(world, ChangeOwner::Untracked, false, bound);
    world.send(protocol::hello_slots(CHANNEL, 8, Box::new([])));
    let large = concurrent_change(&mut world, 101, b"Large change remains pending");
    let large_producer = producer_for(&mut world, large);
    let large_branch = change_row(&world, large).branch.clone();
    produce(&mut world, &large_producer, &large_branch);
    for _ in 0..MAX_TICKS {
        world.tick();
        if change_row(&world, large)
            .delegate
            .is_some_and(|(_, kind)| matches!(kind, temper_engine_domain_forge_change::Delegate::Gate { .. }))
        {
            break;
        }
    }
    assert!(change_row(&world, large).pull.is_some(), "large change is pending review on its pull");
    let alpha = concurrent_change(&mut world, 102, b"Add independent alpha note");
    let beta = concurrent_change(&mut world, 103, b"Add independent beta note");
    (world, large, alpha, beta)
}

#[test]
fn independent_alpha_and_beta_start_while_a_large_change_is_pending() {
    let (mut world, _, alpha, beta) = pending_large_with_alpha_and_beta(12);
    let alpha_producer = producer_for(&mut world, alpha);
    let beta_producer = producer_for(&mut world, beta);
    assert_ne!(alpha_producer.task, beta_producer.task);
    let branch = change_row(&world, alpha).branch.clone();
    produce(&mut world, &alpha_producer, &branch);
    for _ in 0..MAX_TICKS {
        world.tick();
        if change_row(&world, alpha)
            .delegate
            .is_some_and(|(_, kind)| matches!(kind, temper_engine_domain_forge_change::Delegate::Gate { .. }))
        {
            break;
        }
        if matches!(live_task(&world, alpha).phase, tasks::Phase::Held { .. }) {
            break;
        }
    }
    let task = read_change_task(&mut world, alpha);
    assert!(task.hold.is_none(), "alpha hold: {:?}", task.hold);
    assert!(
        change_row(&world, alpha)
            .delegate
            .is_some_and(|(_, kind)| matches!(kind, temper_engine_domain_forge_change::Delegate::Gate { .. })),
        "alpha reaches review while large and beta remain pending: {:?}",
        change_row(&world, alpha)
    );
}

#[test]
fn beta_at_an_eight_task_limit_waits_for_room_then_starts_its_producer() {
    let (mut world, large, alpha, beta) = pending_large_with_alpha_and_beta(8);
    let _producer = producer_for(&mut world, alpha);
    world.advance_ticks(80);
    let problem = std::iter::from_fn(|| world.root.pop_fact())
        .find_map(|fact| match fact {
            engine::Fact::StepRefused { task, problem, .. } if task == beta => Some(problem),
            _ => None,
        })
        .expect("beta's refused producer admission reaches the root");
    assert_eq!(problem.why, tasks::Refusal::Live);
    let row = live_task(&world, beta);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(row.room_wait().map(|wait| wait.room), Some(tasks::LiveRoom::Deployment));
    assert!(row.delegates.is_empty());
    assert_eq!(row.numbers.spent + row.numbers.spent_below + row.numbers.reserved, 0);
    assert!(row.authority.budget.spend > 0, "beta has untouched spend authority");
    assert!(row.authority.delegation.tasks > 0);
    // Ending the large change's reviewer frees live capacity without starting another alpha child.
    let review = producer_for(&mut world, large);
    finish_review(
        &mut world,
        &review,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 1,
            fields: Box::new([]),
            words: b"approved".as_slice().into(),
        },
    );
    let producer = producer_for(&mut world, beta);
    assert_eq!(live_task(&world, producer.task).requester, tasks::Party::Task(beta));
    let row = live_task(&world, beta);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(row.room_wait(), None);
    assert_eq!(row.delegates.as_ref(), &[producer.task]);
}

#[test]
fn a_vetoed_open_holds_as_its_procedure_naming_the_effect_and_decision() {
    let mut documents = jig_protocol_config_fixtures::small().core.documents;
    documents.grants = 16;
    documents.text_bytes = 512;
    let world =
        World::configured_policy(true, true, false, 1000, Gate { agent: true, ..Gate::default() }, Some(documents));
    let (mut world, _, producer, branch) = change_world_in(world, Change::default());
    let change = requester(&world, producer.task);
    let mut authority = live_task(&world, change).authority.clone();
    authority.grants = authority.grants.into_iter().filter(|grant| grant.kind != 3).collect();
    amend_change_authority(&mut world, change, authority);
    produce(&mut world, &producer, &branch);
    wait_held(&mut world, change);
    let task = read_change_task(&mut world, change);
    let hold = task.hold.expect("veto holds");
    assert_eq!(hold.reason, tasks::Hold::Procedure);
    let words = hold.words.expect("hold carries its connector account").bytes;
    for expected in [b"open pull request".as_slice(), b"grant", b"task release"] {
        assert!(words.windows(expected.len()).any(|word| word == expected), "account: {words:?}");
    }
    assert_eq!(world.merges, 0);
}

#[test]
fn a_failed_open_keeps_its_effect_and_forge_refusal_after_outbox_retirement() {
    let mut documents = jig_protocol_config_fixtures::small().core.documents;
    documents.grants = 16;
    documents.text_bytes = 512;
    let world =
        World::configured_policy(true, true, false, 1000, Gate { agent: true, ..Gate::default() }, Some(documents));
    let (mut world, _, producer, branch) = change_world_in(world, Change::default());
    let change = requester(&world, producer.task);
    world.fail_open_writes = true;
    produce(&mut world, &producer, &branch);
    wait_held(&mut world, change);
    let task = read_change_task(&mut world, change);
    let hold = task.hold.expect("permanent write failure holds");
    assert_eq!(hold.reason, tasks::Hold::EffectFailed, "hold {hold:?}; change {:?}", change_row(&world, change));
    let words = hold.words.expect("retained effect account").bytes;
    for expected in [b"open pull request".as_slice(), b"forge refused permission", b"org/repo"] {
        assert!(words.windows(expected.len()).any(|part| part == expected), "{words:?}");
    }
    assert!(change_row(&world, change).effect_account.is_some());
    assert!(!world.store.rows.values().any(|record| matches!(record,
        Record::Forge {row, ..} if matches!(row.as_ref(), forge_top::Stored::Entry {entry, ..} if entry.task == change))));
}

#[test]
fn a_gate_repairs_with_its_whole_remarks_before_its_named_pull() {
    let small = temper_limits_fixtures::small();
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate { agent: true, ..Gate::default() },
        None,
        StoryLimits { brief: Some(small.root.brief), result_bytes: Some(512), ..StoryLimits::default() },
    );
    let (mut world, _, producer, branch) = change_world_in(world, Change::default());
    let head = produce(&mut world, &producer, &branch);
    let reviewer = next_assignment(&mut world, 2);
    let remarks = "Please cite the pull request and repair the unsafe edge. ".repeat(7);
    assert!(remarks.len() > 128 && remarks.len() <= 512);
    finish_review(
        &mut world,
        &reviewer,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 2,
            fields: Box::default(),
            words: remarks.as_bytes().into(),
        },
    );
    let repair = next_assignment(&mut world, 3);
    let pull_at = repair
        .sections
        .iter()
        .position(|part| part.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Pull))
        .expect("pull section");
    let reviews_at = repair
        .sections
        .iter()
        .position(|part| part.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Reviews))
        .expect("remarks section");
    assert!(reviews_at < pull_at);
    let engine::BriefBody::Text(pull) = &repair.sections[pull_at].body else { panic!("readable pull") };
    let row = change_row(&world, requester(&world, repair.task));
    let identity = format!(
        "Pull request: #{}\nBranch: {}\nBase: main\nHead: {}\n",
        row.pull.expect("pull number"),
        core::str::from_utf8(&branch).expect("branch"),
        core::str::from_utf8(&engine::commit_text(&head)).expect("forge head")
    );
    assert!(pull.starts_with(identity.as_bytes()));
    assert!(pull.windows(CONTENT.len()).any(|part| part == CONTENT));
    let engine::BriefBody::Text(words) = &repair.sections[reviews_at].body else { panic!("readable remarks") };
    assert!(words.windows(remarks.len()).any(|part| part == remarks.as_bytes()), "whole gate remarks: {words:?}");
    let rendered = temper_engine_smith::charter(&repair);
    assert_eq!(rendered.brief.sections[pull_at].text.as_ref(), pull.as_ref());
    assert_eq!(rendered.brief.sections[reviews_at].text.as_ref(), words.as_ref());
}

#[path = "reviews/retier.rs"]
mod retier;

#[test]
fn lost_read_diagnostics_change_no_reviewer_grant_or_answer() {
    let (mut world, reviewer, head) = repository_scoped_reviewer();
    restore_sibling_repository(&mut world);
    // The limit here is for denied reads, not facts reported while loading the way.
    while world.root.pop_fact().is_some() {}
    assert_eq!(world.root.facts_lost(), 0);
    for number in 0..=engine::FACTS {
        let answer = read_answer(
            &mut world,
            &reviewer,
            number + 20,
            skein_forge::api::Repository { repository: 3, ..forge_world::REPO },
            Read::File { head, path: b"ci.yml".as_slice().into(), max_bytes: 1024 },
        );
        assert!(matches!(answer, engine::CallAnswer::ToolDenied { .. }));
    }
    assert_eq!(world.root.facts_lost(), 1);
    assert!(matches!(
        read(
            &mut world,
            &reviewer,
            100,
            forge_world::REPO,
            Read::PullFiles { number: 1, head, page: 1, skip: 0, sides: true }
        ),
        Ok(Answer::PullFiles { .. })
    ));
    assert_eq!(
        std::iter::from_fn(|| world.root.pop_fact()).count(),
        usize::try_from(engine::FACTS).expect("fact capacity fits usize")
    );
}

const THIRD_APPEND: &[u8] = b"README\n\nTier walk: third.\n";
const BOTH_APPENDS: &[u8] = b"README\n\nBREAK the slow check\nTier walk: third.\n";

// The engine domain world is lowest: it assembles the briefs and admits each delegate.
#[test]
fn a_third_append_preserves_base_content_after_conflict_and_review_repairs() {
    let (mut world, change, branch) = third_append_conflict();
    let resolver = next_assignment(&mut world, 3);
    assert_preserving_assignment(&world, &resolver, b"What landed in the base");
    resolve_append(&mut world, &resolver, &branch, THIRD_APPEND);
    let review = next_assignment(&mut world, 4);
    reject_lost_content(&mut world, &review, b"Restore BREAK the slow check");
    let repair = next_assignment(&mut world, 5);
    assert_preserving_assignment(&world, &repair, b"Restore BREAK the slow check");
    push_append(&mut world, &repair, &branch, b"README\nBREAK the slow check\nTier walk: third.\n");
    let review = next_assignment(&mut world, 6);
    reject_lost_content(&mut world, &review, b"Restore the existing blank line after README");
    wait_held(&mut world, change);
    assert_authority_hold(
        &world,
        change,
        temper_engine_domain_forge_change::AuthorityLack::Tasks,
        b"its 6 tasks are made",
        false,
    );
    assert_eq!(world.assigned.len(), 7);
    let made = live_task(&world, change).made;
    change_authority(&mut world, change, Some(9), None, Some(60));
    release(&mut world, change);
    let revised_review = next_assignment(&mut world, 7);
    reject_lost_content(&mut world, &revised_review, b"Restore the existing blank line after README");
    let repair = next_assignment(&mut world, 8);
    assert_preserving_assignment(&world, &repair, b"Restore the existing blank line after README");
    push_append(&mut world, &repair, &branch, BOTH_APPENDS);
    let review = next_assignment(&mut world, 9);
    assert_eq!(live_task(&world, change).made, made + 3, "release preserves counts and re-asks the amended review");
    approve(&mut world, &review);
    assert_lands(&mut world, change);
    let head = world.fake.branch(b"org/repo", b"main").expect("landed main");
    assert_eq!(
        world.external(1, raw::Op::Read(raw::Read::File { commit: head, path: FILE.into() })),
        raw::Answer::File(BOTH_APPENDS.into())
    );
}

fn third_append_conflict() -> (World, u64, Box<[u8]>) {
    let (mut world, _, producer, branch) = change_world_with_gate(false, 1000, None, true);
    let base = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", FILE, b"README\n\n", 1)
        .expect("original blank line");
    let head = world.worker_commit(base, FILE, THIRD_APPEND);
    world.run_push(&producer, &branch, head, 1);
    super::delegates::fixtures::answer_producer(&mut world, &producer);
    let review = next_assignment(&mut world, 2);
    let change = requester(&world, review.task);
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", FILE, b"README\n\nBREAK the slow check\n", 1)
        .expect("earlier landing");
    approve(&mut world, &review);
    (world, change, branch)
}

fn assert_preserving_assignment(world: &World, run: &engine::Assignment, context: &[u8]) {
    let words = &live_task(world, run.task).spec.words;
    let expected = if words.starts_with(b"Resolve the merge conflict.") {
        [
            b"including both independent appended lines and existing blank lines".as_slice(),
            b"Read the commit that deleted a file before you restore anything",
            b"and why. The worker commits and pushes the resolved merge.",
        ]
    } else {
        [
            b"Preserve the requested change".as_slice(),
            b"independent appended lines and existing blank lines",
            b"do not remove content to make a check pass",
        ]
    };
    for expected in expected {
        let words = core::str::from_utf8(words).expect("task words").to_ascii_lowercase();
        let expected = core::str::from_utf8(expected).expect("expected words").to_ascii_lowercase();
        assert!(words.contains(&expected), "{words}");
    }
    assert!(
        run.sections.iter().any(|section| matches!(&section.body,
        engine::BriefBody::Text(words) if words.windows(context.len()).any(|part| part == context))),
        "assignment carries change or review context: {:?}",
        run.sections
    );
}

fn reject_lost_content(world: &mut World, run: &engine::Assignment, words: &[u8]) {
    finish_review(
        world,
        run,
        tasks::TaskResult::Verdict { raised: Box::new([]), code: 2, fields: Box::new([]), words: words.into() },
    );
}

fn push_append(world: &mut World, run: &engine::Assignment, branch: &[u8], content: &[u8]) {
    world.run_push_edit(run, branch, FILE, content, 1);
    super::delegates::fixtures::answer_producer(world, run);
}

fn resolve_append(world: &mut World, run: &engine::Assignment, branch: &[u8], content: &[u8]) {
    let old = world.fake.branch(b"org/repo", branch).expect("branch head");
    let base = world.fake.branch(b"org/repo", b"main").expect("base head");
    let files = world.files_with(base, &[(FILE, content)]);
    let merge = fake::merge_commit(&mut world.fake, &world.fake_env.limits, old, base, files, b"Resolve conflict")
        .expect("scripted resolution");
    world.run_push(run, branch, merge, 1);
    super::delegates::fixtures::answer_producer(world, run);
}
