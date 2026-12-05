//! Context adoption across projects, through the root and durable store.
use super::*;

fn adopt_source_and_target(world: &mut World) {
    adopt_pair(world, b"source", b"target");
}
pub(super) fn adopt_pair(world: &mut World, source: &[u8], target: &[u8]) {
    adopt_pair_configured(world, source, target, 1000, false, false, true);
}
pub(super) fn adopt_pair_passing(world: &mut World, source: &[u8], target: &[u8], passes: u32) {
    adopt_pair_configured(world, source, target, passes, true, false, true);
}
pub(super) fn adopt_pair_cued(world: &mut World) {
    adopt_pair_configured(world, b"vsr", b"vsr-rs", 1000, true, true, true);
}
pub(super) fn adopt_pair_without_context(world: &mut World) {
    adopt_pair_configured(world, b"vsr", b"vsr-rs", 1000, true, true, false);
}
fn adopt_pair_configured(
    world: &mut World,
    source: &[u8],
    target: &[u8],
    passes: u32,
    following: bool,
    cued: bool,
    context: bool,
) {
    let workflows: Box<[_]> = if following { Box::new([follow_workflow(cued)]) } else { Box::new([]) };
    adopt_pair_workflows(world, source, target, passes, &workflows, context, [&[], &[]]);
}

fn follow_workflow(cued: bool) -> raw::Workflow {
    raw::Workflow {
        requirements: Box::new([]),
        file: b"test.yml".as_slice().into(),
        jobs: Box::new([b"test".as_slice().into()]),
        latency_min: Duration::ZERO,
        latency_max: Duration::ZERO,
        silent: 0,
        passes: 1000,
        fails: Box::new([]),
        flaky: Box::new([]),
        select: None,
        cue: cued.then(|| raw::Cue::Tests { path: b"failures".as_slice().into() }),
        report: Some(raw::Report {
            artifact: b"results".as_slice().into(),
            format: raw::ReportFormat::Lines,
            deflate: false,
        }),
    }
}

/// The exact-head follow check passes; only the target's after-landing tier reads the failure cue.
pub(super) fn adopt_pair_with_red_tier(world: &mut World) {
    let mut fuzz = follow_workflow(true);
    fuzz.file = b"fuzz.yml".as_slice().into();
    fuzz.latency_min = Duration::from_secs(90);
    fuzz.latency_max = fuzz.latency_min;
    adopt_pair_workflows(world, b"vsr", b"vsr-rs", 1000, &[follow_workflow(false), fuzz], true, [&[], &[]]);
}

pub(super) fn adopt_follow_with_files(world: &mut World, passes: u32, target_files: &[raw::File]) {
    adopt_pair_workflows(world, b"vsr", b"vsr-rs", passes, &[follow_workflow(false)], true, [&[], target_files]);
}

pub(super) fn adopt_opening_pair(world: &mut World, passes: u32) {
    let files: Vec<_> = temper_engine_domain_world::starting::REPORT_GOAL
        .iter()
        .map(|(path, words)| raw::File {
            path: (*path).into(),
            content: if *path == b".temper/charters/goal.md" {
                b"+++\nsettings = 'implementer'\n+++\nComplete the task within its authority.\n".as_slice().into()
            } else {
                (*words).into()
            },
        })
        .collect();
    adopt_pair_workflows(world, b"vsr", b"vsr-rs", passes, &[follow_workflow(true)], true, [&files, &[]]);
}

fn adopt_pair_workflows(
    world: &mut World,
    source: &[u8],
    target: &[u8],
    passes: u32,
    workflows: &[raw::Workflow],
    context: bool,
    files: [&[raw::File]; 2],
) {
    let following = !workflows.is_empty();
    for ((id, name), tree) in [(3, source), (4, target)].into_iter().zip(files) {
        let full = [b"org/".as_slice(), name].concat();
        let name = full.as_slice();
        fake::repository(
            &mut world.fake,
            &world.fake_env.limits,
            raw::Setup {
                id,
                name: name.into(),
                default: b"main".as_slice().into(),
                tree: tree.into(),
                labels: Box::new([]),
                workflows: Box::from(workflows),
                protection: None,
                hooked: following,
                checks: raw::Checks {
                    sequence: None,
                    head_pace: Box::new([]),
                    cues: Box::new([]),
                    contexts: if following { Box::new([b"ci".as_slice().into()]) } else { Box::new([]) },
                    latency_min: Duration::ZERO,
                    latency_max: Duration::ZERO,
                    silent: 0,
                    passes,
                    reruns: 0,
                    cue: None,
                },
            },
        );
        fake::grant(&mut world.fake, name, 1, raw::Permission::Admin);
    }
    for (index, (project, name, role)) in [
        (1, source, forge_top::Role::Owned),
        (2, target, forge_top::Role::Owned),
        (2, source, forge_top::Role::Context),
    ]
    .into_iter()
    .enumerate()
    {
        if role == forge_top::Role::Context && !context {
            continue;
        }
        let reply = world.adopted.len();
        for retry in 0..4 {
            let key = u8::try_from(94 + index + 3 * retry).expect("bounded adoption keys");
            let mut adoption = temper_engine_domain_world::fixtures::adoption(1);
            adoption.project = project;
            adoption.name = name.into();
            adoption.role = role;
            adoption.home = role != forge_top::Role::Context;
            let before = world.adopted.len();
            world.send(engine::Event::Party(engine::PartyInput::Application {
                scope: people::ApplicationScope::Project(project),
                reply_to: ReplyTo::new(Token::new(u64::from(key))),
                sign_in: world.signed_in.expect("owner session"),
                key: [key; 16],
                digest: [key; 32],
                carried: None,
                request: engine::Application::Forge(forge_top::Ask::Adopt(adoption)),
            }));
            for _ in 0..200 {
                world.tick();
                if world.adopted.len() > before {
                    break;
                }
            }
            if files[0].is_empty()
                || !matches!(
                    world.adopted.last(),
                    Some(forge_top::ApplicationOutcome::ForgeRefused(forge_top::AdoptionRefusal::InFlight))
                )
            {
                break;
            }
            world.until(Until::ForgeReplies);
        }
        assert!(
            matches!(
                world.adopted.get(reply..).and_then(|replies| replies.last()),
                Some(forge_top::ApplicationOutcome::Adopted(_))
            ),
            "{:?}",
            world.adopted
        );
        if !files[0].is_empty() && role == forge_top::Role::Owned {
            // The tiny opening world must finish each home read before the next adoption.
            for _ in 0..200 {
                if world.root.project_temper_revision(project).is_some_and(|row| row.number > 0) {
                    break;
                }
                world.tick();
            }
            assert!(world.root.project_temper_revision(project).is_some_and(|row| row.number > 0));
        }
        // Each adoption begins with the forge available for the next lookup.
        world.until(Until::ForgeReplies);
    }
}

#[test]
fn another_projects_writer_is_a_read_only_checkout_and_its_landings_are_heard() {
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits { second_project: true, ..StoryLimits::default() },
    );
    world.fake = fake::Domain::new(&world.fake_env.limits, 71);
    world.sign_in();
    adopt_source_and_target(&mut world);
    world.restart_same();
    world.sign_in();
    world.send(engine::Event::Party(engine::PartyInput::Period { project: 2, period: 1, budget: 500, next: None }));
    world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
    let ask = world.chat(1, b"Work on source");
    let writer = assigned_chat(&mut world, 98, ask);
    assert_eq!(writer.workspace.repositories.len(), 1);
    let source = &writer.workspace.repositories[0];
    assert_eq!(source.name.as_ref(), b"source");
    assert!(source.push.is_some() && source.save.is_some(), "the writer's runs stay writable");
    let ask = world.chat(2, b"Read source beside target");
    let reader = assigned_chat(&mut world, 99, ask);
    assert_eq!(reader.workspace.repositories.len(), 2);
    let context = reader.workspace.repositories.iter().find(|r| r.name.as_ref() == b"source").unwrap();
    assert!(context.push.is_none() && context.save.is_none() && context.landing.is_none() && !context.delivers);
    assert_eq!(context.start, engine::ForgeStart::Base(b"main".as_slice().into()));
    let home = reader.workspace.repositories.iter().find(|r| r.name.as_ref() == b"target").unwrap();
    assert!(home.push.is_some() && home.save.is_some());
    let provider = context.provider;
    let event = world.protocol.call(
        Token::new(7),
        reader.task,
        reader.attempt,
        100,
        engine::Call {
            completion: 1,
            position: 1,
            tool: engine::Tool::SubscribeForge {
                topic: forge_top::Topic::Landings { repository: provider, branch: b"main".as_slice().into() },
                own_change: None,
                paths: Box::new([]),
            },
        },
    );
    world.send(event);
    world.until(Until::Subscribed);
    world.advance_ticks(10);
    let before = news_count(&world, reader.task);
    assert!(fake::advance(&mut world.fake, &world.fake_env, b"org/source", b"main", b"file", b"changed", 1).is_ok());
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: provider,
            change: skein_forge::api::Change::Branch(b"main".as_slice().into()),
            key: None,
        },
    })));
    await_new_forge_news(&mut world, reader.task, before);
    world.close();
}
