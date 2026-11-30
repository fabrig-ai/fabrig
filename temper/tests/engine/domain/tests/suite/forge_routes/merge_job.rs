//! Merge jobs precede resolutions (temper/docs/design/domain/forge/change/repairs.md).
use super::light_rules::{change_row, pushed_change_in};
use super::*;
use jig_domain_core::test_access;
use jig_domain_link::JobKind;
use temper_engine_domain_forge_change as change;

const CHANNEL: Token = Token::new(7);
const COMMAND: &[u8] = b".temper/merge";
const RESULT: &[u8] = b"{\"settled\":[\"file\"],\"left\":[]}";
pub(super) const NONE: &[u8] = br#"{"settled":[],"hook":"none"}"#;
const GOAL: &[u8] = b"temper/goal";
const STEPS: u32 = 200;
const DEFAULT_CEILING: u32 = 3_600;
const CUSTOM_CEILING: u32 = 1_800;

#[path = "merge_job/history.rs"]
mod history;
#[path = "merge_job/producer.rs"]
pub(crate) mod producer;

pub(crate) fn world(up_to_date: bool, kind: bool, authority: bool) -> World {
    world_with_spec(up_to_date, kind, authority, Some(2048))
}

fn world_with_spec(up_to_date: bool, kind: bool, authority: bool, spec_bytes: Option<u32>) -> World {
    World::configured_limits(
        true,
        true,
        true,
        1000,
        Gate::default(),
        None,
        StoryLimits { merge_kind: kind, merge_authority: authority, spec_bytes, ..StoryLimits::default() },
    )
    .with_landing_deployment(Box::new([engine::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: authority::Last::Open(Box::new([])),
        },
        ci: up_to_date,
        up_to_date,
        gates: Box::new([]),
        approvals: Box::new([]),
    }]))
}

// A fresh forge read may find a mergeable head whose merge then conflicts.
// Keep that race at the peer boundary: the write still reaches the independent fake.
fn optimistic_pull(world: &mut World) {
    for event in &mut world.events {
        if let engine::Event::Forge(event) = event
            && let forge_top::Event::Client(skein_forge_client::Event::Answered {
                result: Ok(skein_forge::api::Answer::Pull(pull)),
                ..
            }) = event.as_mut()
        {
            pull.mergeable = true;
        }
    }
}

pub(crate) fn next_job(world: &mut World, task: u64, optimistic: bool) -> host::JobAssignment {
    let deadline =
        world.env.now.saturating_add(world.env.limits.forge.client.settle).saturating_add(Duration::from_secs(20));
    while world.env.now <= deadline {
        if !world.jobs.is_empty() {
            return world.jobs.remove(0);
        }
        if optimistic {
            optimistic_pull(world);
        }
        world.tick();
    }
    let child = change_row(world, task).delegate.map(|(child, _)| child);
    let phase =
        child.and_then(|child| test_access::core(world.root.test_engine()).tasks.task(child)).map(|row| &row.phase);
    panic!(
        "merge job was not assigned: {:?}; child phase {:?}; errors {:?}",
        change_row(world, task),
        phase,
        world.call_errors
    );
}

pub(crate) fn check_job(world: &World, task: u64, job: &host::JobAssignment, head: u64, base: u64) {
    check_job_with_settings(world, task, job, head, base, DEFAULT_CEILING, true);
}

fn check_job_with_settings(
    world: &World,
    task: u64,
    job: &host::JobAssignment,
    head: u64,
    base: u64,
    ceiling: u32,
    fallback: bool,
) {
    assert_eq!(job.kind, JobKind(forge_top::MERGE_KIND));
    assert_eq!(job.deadline, Duration::from_secs(u64::from(ceiling)));
    let workspace = job.workspace.as_ref().expect("job workspace");
    assert_eq!(workspace.workstream, task, "the change owns the checkout cache");
    let workspace = world.job_workspaces.get(&job.run.raw()).expect("typed job items");
    assert_eq!(workspace.hook_timeout_max_seconds, ceiling);
    let items = &workspace.repositories;
    assert_eq!(items.len(), 1);
    let item = &items[0];
    let change = change_row(world, task);
    assert_eq!(item.provider, change.repository);
    assert_eq!(item.name.as_ref(), b"repo");
    assert_eq!(item.push.as_deref(), Some(change.branch.as_ref()));
    assert_eq!(item.start, engine::ForgeStart::Merge { branch: change.branch.clone(), base: translate::commit(base) });
    let row = live_task(world, job.run.raw());
    assert_eq!(row.requester, tasks::Party::Task(task));
    assert_eq!(row.executor, tasks::Executor::Job { kind: 3 });
    assert!(row.spec.words.is_empty() && row.spec.parameters.is_empty() && row.spec.inputs.is_empty());
    let spec = find_spec(job, fallback);
    let expected = format!(
        "{{\"version\":1,\"head\":\"{}\",\"base\":\"{}\"}}",
        core::str::from_utf8(&forge_top::commit_text(&translate::commit(head))).expect("head text"),
        core::str::from_utf8(&forge_top::commit_text(&translate::commit(base))).expect("base text")
    );
    assert_eq!(spec.request.as_ref(), expected.as_bytes());
    assert_eq!(change_row(world, task).change.resolutions, 1);
}

pub(super) fn find_spec(job: &host::JobAssignment, fallback: bool) -> temper_protocol_worker_wire::v1::JobSpec {
    use temper_protocol_worker_wire::v1::{self, Record};
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&job.spec)).expect("merge job spec");
    assert_eq!(spec.command.as_ref(), b"repo/.temper/hooks/merge");
    assert!(spec.find);
    assert_eq!(spec.fallback.as_ref(), if fallback { b"repo/.temper/merge".as_slice() } else { b"" });
    assert!(!spec.refusal);
    spec
}

pub(super) fn assert_no_hook_reads(world: &World) {
    let reads = world.forge_reads.as_ref().expect("recorded forge reads");
    assert!(
        !reads.iter().any(|(_, read)| matches!(read, skein_forge::api::Read::File { path, .. }
        if path.starts_with(b".temper/hooks"))),
        "asked for the hooks: {reads:?}"
    );
}

pub(crate) fn finish_job(world: &mut World, job: &host::JobAssignment, result: &[u8]) {
    let event = world.protocol.answer_job(
        CHANNEL,
        job.run.raw(),
        job.attempt.raw(),
        host::JobEnding::Finished { result: result.into(), work: host::Work { left: None, saved: None } },
    );
    world.send(event);
}

#[derive(Clone, Copy)]
pub(crate) enum Writer<'a> {
    Job(Token, &'a host::JobAssignment),
    Run(&'a engine::Assignment),
}

impl Writer<'_> {
    pub(super) fn push(self, world: &mut World, commit: u64) {
        match self {
            Self::Job(channel, job) => {
                let branch = world.job_workspaces[&job.run.raw()].repositories[0].push.clone().expect("job branch");
                world.job_push(channel, job, &branch, commit, 2);
            }
            Self::Run(run) => {
                let item = &run.workspace.repositories[0];
                let branch = item.push.as_ref().expect("producer branch");
                world.worker_push((CHANNEL, run.task, run.attempt), item, branch, commit, 2);
            }
        }
    }
}

pub(super) fn push_merge(world: &mut World, writer: Writer<'_>, head: u64, base: u64) -> u64 {
    push_merge_tree(
        world,
        writer,
        head,
        base,
        Box::new([raw::File { path: b"file".as_slice().into(), content: b"settled".as_slice().into() }]),
    )
}

pub(crate) fn push_merge_tree(
    world: &mut World,
    writer: Writer<'_>,
    head: u64,
    base: u64,
    tree: Box<[raw::File]>,
) -> u64 {
    let merged = fake::merge_commit(&mut world.fake, &world.fake_env.limits, head, base, tree, b"Resolve merge")
        .expect("resolved merge with both parents");
    writer.push(world, merged);
    merged
}

/// Another actor moves the branch before the resolver's assignment.
pub(super) fn outside_merge(world: &mut World, task: u64, head: u64, base: u64) -> u64 {
    let branch = change_row(world, task).branch.clone();
    let tree = Box::new([raw::File { path: b"file".as_slice().into(), content: b"settled".as_slice().into() }]);
    let merged = fake::merge_commit(&mut world.fake, &world.fake_env.limits, head, base, tree, b"Resolve merge")
        .expect("resolved merge with both parents");
    assert_eq!(
        world.external(2, raw::Op::Git(raw::Git::Push { branch, commit: merged, expected: Some(head) })),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    merged
}

fn passed_ci(world: &mut World, head: u64) {
    assert_eq!(
        world.external(
            1,
            raw::Op::Write(raw::Write::Status {
                commit: head,
                context: b"build".as_slice().into(),
                state: raw::Check::Passed,
                description: Box::new([]),
                link: Box::new([]),
            })
        ),
        raw::Answer::Done
    );
}

pub(super) fn landed(world: &mut World, task: u64, head: u64) {
    for _ in 0..STEPS {
        if matches!(change_row(world, task).change.state, change::State::Landed { .. }) {
            break;
        }
        world.tick();
    }
    assert!(
        matches!(change_row(world, task).change.state, change::State::Landed { .. }),
        "{:?}",
        change_row(world, task)
    );
    assert!(world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Merge { head: merged, .. } if *merged == translate::commit(head))));
}

/// temper/docs/design/domain/forge/change/repairs.md: a goal branch's conflict can be settled by its merge job alone.
#[test]
fn a_conflict_into_a_goal_branch_is_settled_by_the_merge_job_and_merges() {
    let configured = world(false, true, true).with_merge_job(COMMAND).with_hook_ceiling(CUSTOM_CEILING);
    let (mut world, task, head, base) = pushed_change_in(configured, true, GOAL);
    let job = next_job(&mut world, task, true);
    check_job_with_settings(&world, task, &job, head, base, CUSTOM_CEILING, true);
    assert!(
        world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Merge { .. })),
        "the forge refused the optimistic merge for its conflict"
    );
    assert_eq!(world.merges, 1, "the conflicting merge was attempted once");
    assert!(live_task(&world, task).authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(3)));
    let merged = push_merge(&mut world, Writer::Job(CHANNEL, &job), head, base);
    finish_job(&mut world, &job, RESULT);
    landed(&mut world, task, merged);
    assert_eq!(world.assigned.len(), 2, "only the chat and producer ran as agents");
    assert_eq!(change_row(&world, task).change.resolutions, 1);
    world.close();
}

/// temper/docs/design/domain/forge/change/repairs.md: a job leaving conflicts supplies the following resolution's account.
#[test]
fn a_conflict_the_merge_job_leaves_goes_to_a_resolution() {
    const LEFT: &[u8] = b"{\"left\":[\"file\"]}";
    let (mut world, task, head, base) =
        pushed_change_in(world_with_spec(false, true, true, Some(4096)).with_merge_job(COMMAND), true, GOAL);
    let job = next_job(&mut world, task, false);
    check_job(&world, task, &job, head, base);
    finish_job(&mut world, &job, LEFT);
    let resolution = super::reviews::next_assignment(&mut world, 2);
    let words = &live_task(&world, resolution.task).spec.words;
    assert_preserving_resolution(words);
    assert!(contains(
        words,
        format!(
            "\n\nThe merge job settled what the project's merge command knows and left the rest:\n{}",
            core::str::from_utf8(LEFT).expect("result text")
        )
        .as_bytes()
    ));
    assert_eq!(change_row(&world, task).change.resolutions, 1);
    assert!(words.ends_with(b"Its current spec, at revision 0:\nSmall fix"));
    assert!(change_row(&world, task).merge_result.is_none(), "making the resolution consumes the account");
    let merged = push_merge(&mut world, Writer::Run(&resolution), head, base);
    finish_resolution(&mut world, &resolution);
    landed(&mut world, task, merged);
    world.close();
}

/// temper/docs/design/domain/forge/change/repairs.md: a deleted file's record and rule reach the resolver together.
#[test]
fn a_file_deleted_on_the_base_reaches_the_resolution_with_its_deleting_commit() {
    const LEFT: &[u8] = b"{\"settled\":[],\"left\":[{\"path\":\".temper/known-reds.md\",\"kind\":\"deleted\",\"by\":\"base\",\"commit\":\"0123456789ab\"}]}";
    let (mut world, task, head, base) = pushed_change_in(world(false, true, true).with_merge_job(COMMAND), true, GOAL);
    let job = next_job(&mut world, task, false);
    check_job(&world, task, &job, head, base);
    finish_job(&mut world, &job, LEFT);
    let resolution = super::reviews::next_assignment(&mut world, 2);
    let words = &live_task(&world, resolution.task).spec.words;
    assert_preserving_resolution(words);
    let text = core::str::from_utf8(words).expect("resolution text");
    assert!(text.contains("a file deleted on the base stays deleted unless the requested change needs it"));
    assert!(text.contains("Read the commit that deleted a file before you restore anything"));
    assert!(contains(
        words,
        format!(
            "\n\nThe merge job settled what the project's merge command knows and left the rest:\n{}",
            core::str::from_utf8(LEFT).expect("result text")
        )
        .as_bytes()
    ));
    let merged = push_merge(&mut world, Writer::Run(&resolution), head, base);
    finish_resolution(&mut world, &resolution);
    landed(&mut world, task, merged);
    world.close();
}

fn assert_preserving_resolution(words: &[u8]) {
    let text = core::str::from_utf8(words).expect("resolution text");
    assert!(text.starts_with("Resolve the merge conflict."));
    for expected in [
        "Preserve the requested change",
        "unrelated content already landed on the base",
        "both independent appended lines and existing blank lines",
        "Do not remove content just to make a check pass",
        "unless its current spec or a ruling says otherwise",
        "The worker commits and pushes the resolved merge",
    ] {
        assert!(text.contains(expected), "{text}");
    }
}

pub(super) fn finish_resolution(world: &mut World, resolution: &engine::Assignment) {
    finish_resolution_words(world, resolution, b"resolved");
}

pub(crate) fn finish_resolution_words(world: &mut World, resolution: &engine::Assignment, words: &[u8]) {
    let event = world.protocol.answer(
        CHANNEL,
        resolution.task,
        resolution.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                title: tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: words.into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
}

/// temper/docs/design/domain/forge/change/repairs.md: an update's conflict tries the merge job before asking an agent.
#[test]
fn an_update_conflict_goes_to_the_merge_job_before_a_resolution() {
    let (mut world, task, head, base) =
        pushed_change_in(world(true, true, true).with_merge_job(COMMAND), true, b"main");
    passed_ci(&mut world, head);
    passed_ci(&mut world, base);
    let job = next_job(&mut world, task, false);
    check_job(&world, task, &job, head, base);
    assert!(world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Update { .. })));
    let merged = push_merge(&mut world, Writer::Job(CHANNEL, &job), head, base);
    passed_ci(&mut world, merged);
    finish_job(&mut world, &job, RESULT);
    landed(&mut world, task, merged);
    assert_eq!(change_row(&world, task).result.head, Some(translate::commit(merged)), "the new head was checked again");
    assert_eq!(world.assigned.len(), 2);
    world.close();
}

// temper/docs/design/protocol/hooks.md, 4.2.
#[test]
fn an_update_conflict_makes_a_find_merge_job_without_a_hook_read() {
    for fallback in [false, true] {
        let mut world = world(true, true, true);
        if fallback {
            world = world.with_merge_job(COMMAND);
        }
        world.forge_reads = Some(Vec::new());
        let (mut world, task, head, base) = pushed_change_in(world, true, b"main");
        passed_ci(&mut world, head);
        passed_ci(&mut world, base);
        let job = next_job(&mut world, task, false);
        check_job_with_settings(&world, task, &job, head, base, DEFAULT_CEILING, fallback);
        assert_no_hook_reads(&world);
        assert!(world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Update { .. })));
        world.close();
    }
}

#[test]
fn an_unmergeable_pull_makes_a_find_merge_job_without_a_hook_read() {
    for fallback in [false, true] {
        let mut world = world(false, true, true);
        if fallback {
            world = world.with_merge_job(COMMAND);
        }
        world.forge_reads = Some(Vec::new());
        let (mut world, task, head, base) = pushed_change_in(world, true, GOAL);
        let job = next_job(&mut world, task, false);
        check_job_with_settings(&world, task, &job, head, base, DEFAULT_CEILING, fallback);
        assert!(!world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Merge { .. })));
        // The worker found no command and pushed nothing. Its result is the resolver's account.
        finish_job(&mut world, &job, NONE);
        let resolution = next_resolution(&mut world, task);
        let row = live_task(&world, resolution.task);
        assert_eq!(row.requester, tasks::Party::Task(task));
        assert_preserving_resolution(&row.spec.words);
        assert!(contains(&row.spec.words, NONE));
        assert_eq!(change_row(&world, task).change.resolutions, 1, "one conflict, not two");
        let finished = super::goal_landing::ended(&world, job.run.raw()).expect("merge job ended");
        assert!(matches!(finished.phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
        assert_eq!(finished.tries, tasks::Tries::NONE);
        assert!(world.jobs.is_empty(), "none does not retry the merge job");
        assert_no_hook_reads(&world);
        world.close();
    }
}

/// temper/docs/design/domain/forge/change/repairs.md: a conflict with no declared merge kind goes straight to a resolution.
#[test]
fn without_a_merge_job_a_conflict_goes_to_a_resolution() {
    let (mut world, task, head, base) = pushed_change_in(world(false, false, true), true, GOAL);
    let resolution = next_resolution(&mut world, task);
    assert_eq!(world.jobs.len(), 0);
    assert_preserving_resolution(&live_task(&world, resolution.task).spec.words);
    let merged = push_merge(&mut world, Writer::Run(&resolution), head, base);
    finish_resolution(&mut world, &resolution);
    landed(&mut world, task, merged);
    world.close();
}

#[test]
fn a_resolution_that_fails_for_good_holds_and_notifies_its_requester() {
    const REASON: &[u8] = b"resolution failed: the conflicting requirements cannot both hold";
    let (mut world, task, _, _) = pushed_change_in(world(false, false, true), true, GOAL);
    let resolution = next_resolution(&mut world, task);
    let tasks::Party::Task(requester) = live_task(&world, task).requester else { panic!("change requester") };
    let requester = world.assigned.iter().find(|run| run.task == requester).expect("requester assignment").clone();
    let event =
        world.protocol.answer(CHANNEL, requester.task, requester.attempt, 1, tasks::End::Parked, engine::Parts::none());
    world.send(event);
    super::reviews::finish_review(&mut world, &resolution, tasks::TaskResult::Failure { reason: REASON.into() });
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, task).phase, tasks::Phase::Held { source: Some(_), .. })
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    assert!(
        matches!(&change_row(&world, task).change.state, change::State::Held { was, hold: change::Hold { cause: change::Cause::Failed, .. } }
        if matches!(was.as_ref(), change::State::Resolving { .. }))
    );
    let tasks::Phase::Held { why: tasks::Hold::Procedure, source: Some(source), .. } = &live_task(&world, task).phase
    else {
        panic!("failed resolution holds its change task: {:?}", live_task(&world, task).phase)
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("resolution failure account") };
    assert!(words.starts_with(format!("its resolution, task {}, failed for good: ", resolution.task).as_bytes()));
    assert!(contains(words, REASON));
    assert!(contains(words, b"release this change to read the branch and base afresh"));
    assert_eq!(live_task(&world, task).revisions.hold, 1, "the unfenced copy opens no second hold");
    assert!(live_task(&world, requester.task).inbox.iter().any(|word| word.from == tasks::Party::Task(task)
        && word.kind == tasks::MessageKind::Words
        && contains(&word.words, REASON)));
    assert!(matches!(live_task(&world, task).escalation, tasks::Escalation::Waiting { .. }));
    let resumed = super::reviews::next_assignment(&mut world, 3);
    assert_eq!(resumed.task, requester.task, "the failure wakes its requester");
    world.close();
}

pub(crate) fn next_resolution(world: &mut World, task: u64) -> engine::Assignment {
    let deadline =
        world.env.now.saturating_add(world.env.limits.forge.client.settle).saturating_add(Duration::from_secs(20));
    while world.env.now <= deadline {
        if let Some(resolution) = world.assigned.get(2) {
            return resolution.clone();
        }
        world.tick();
    }
    panic!("resolution was not assigned: {:?}", change_row(world, task));
}

/// temper/docs/design/domain/forge/change/repairs.md: the declared kind, its spec bound and the change's authority gate merge jobs.
#[test]
fn a_merge_job_needs_its_declared_kind_authority_and_spec_room() {
    for (kind, authority, command) in [(false, true, COMMAND), (true, false, COMMAND), (true, true, &[b'x'; 4096][..])]
    {
        let (mut world, task, _, _) =
            pushed_change_in(world(false, kind, authority).with_merge_job(command), true, GOAL);
        let _ = next_resolution(&mut world, task);
        assert_eq!(world.jobs.len(), 0);
        assert_eq!(
            live_task(&world, task).authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(3)),
            authority
        );
        world.close();
    }
}

/// jig/docs/design/domain/engine/executors.md, 5: transport failures exhaust retries and hold the job.
#[test]
fn a_failed_merge_job_is_held_after_its_retries() {
    let (mut world, task, head, base) = pushed_change_in(world(false, true, true).with_merge_job(COMMAND), true, GOAL);
    // A permanent failure is terminal only after the configured retry allowance.
    let mut last_job = None;
    for _ in 0..=world.env.limits.tasks.retries.permanent.retries {
        let job = next_job(&mut world, task, false);
        let event = world.protocol.answer_job(
            CHANNEL,
            job.run.raw(),
            job.attempt.raw(),
            host::JobEnding::Failed {
                failure: host::JobFailure::Undelivered(host::DeliveryOutcome::Refused),
                detail: b"merge delivery refused".as_slice().into(),
                work: host::Work { left: None, saved: None },
            },
        );
        world.send(event);
        last_job = Some(job);
    }
    let job = last_job.expect("at least the first attempt");
    for _ in 0..STEPS {
        if matches!(
            live_task(&world, job.run.raw()).phase,
            tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Permanent), .. }
        ) {
            break;
        }
        world.tick();
    }
    assert!(matches!(
        live_task(&world, job.run.raw()).phase,
        tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Permanent), .. }
    ));
    let tasks::Phase::Held { source: Some(source), .. } = &live_task(&world, job.run.raw()).phase else {
        panic!("the job's hold carries its cause");
    };
    assert_eq!(**source, tasks::HoldSource::Preparation { words: b"merge delivery refused".as_slice().into() });
    assert_eq!(change_row(&world, task).change.resolutions, 1, "no additional conflict delegate is made");
    assert_eq!(world.merges, 0);
    assert_eq!(world.assigned.len(), 2);
    let revision = live_task(&world, job.run.raw()).revisions.hold;
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Release { task: job.run.raw(), revision, again: None },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(94)),
                    sign_in: world.signed_in.expect("owner signed in"),
                    key: [94; 16],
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
    let retry = next_job(&mut world, task, false);
    let merged = push_merge(&mut world, Writer::Job(CHANNEL, &retry), head, base);
    finish_job(&mut world, &retry, RESULT);
    landed(&mut world, task, merged);
    world.close();
}

/// temper/docs/design/domain/worker/jobs.md: a retry prepares its workspace afresh after a transient failure.
#[test]
fn a_failed_merge_jobs_retry_keeps_the_changes_workspace() {
    let (mut world, task, head, base) = pushed_change_in(world(false, true, true).with_merge_job(COMMAND), true, GOAL);
    let first = next_job(&mut world, task, false);
    check_job(&world, task, &first, head, base);
    let event = world.protocol.answer_job(
        CHANNEL,
        first.run.raw(),
        first.attempt.raw(),
        host::JobEnding::Failed {
            failure: host::JobFailure::Unprepared(host::Preparation::Transient),
            detail: b"checkout temporarily unavailable".as_slice().into(),
            work: host::Work { left: None, saved: None },
        },
    );
    world.send(event);
    let retry = next_job(&mut world, task, false);
    assert_eq!(retry.run, first.run);
    assert_ne!(retry.attempt, first.attempt);
    check_job(&world, task, &retry, head, base);
    let merged = push_merge(&mut world, Writer::Job(CHANNEL, &retry), head, base);
    finish_job(&mut world, &retry, RESULT);
    landed(&mut world, task, merged);
    world.close();
}

#[test]
fn merge_job_history_pairs_the_claim_with_its_read_back_head() {
    use forge_top::history as h;
    let (mut world, task, head, base) = pushed_change_in(world(false, true, true).with_merge_job(COMMAND), true, GOAL);
    let job = next_job(&mut world, task, true);
    let merged = push_merge(&mut world, Writer::Job(CHANNEL, &job), head, base);
    finish_job(&mut world, &job, RESULT);
    landed(&mut world, task, merged);
    let events: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::HistoryEvent(event)
                    if event.change == task && matches!(event.what, h::What::Job { .. } | h::What::JobEnded { .. }) =>
                {
                    Some(event)
                }
                _ => None,
            },
            Record::Core(_) => None,
        })
        .collect();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].what, h::What::Job { job: h::Job::Merge, task: job.run.raw() });
    assert_eq!((events[0].head, events[0].base), (Some(translate::commit(head)), Some(translate::commit(base))));
    assert_eq!(events[1].what, h::What::JobEnded { job: h::Job::Merge, outcome: h::JobOutcome::Done });
    assert_eq!(events[1].head, Some(translate::commit(merged)));
    assert_eq!((events[1].operation, events[1].attempt), (job.run.raw(), u32::try_from(job.attempt.raw()).unwrap()));
    world.close();
}
