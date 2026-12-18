//! A goal and its survey read the designs landed on its branch, and a rest goal reads its unnamed model offers
//! (temper/docs/design/domain/agent/tools-change.md, 1; temper/docs/design/domain/forge/branches.md, 1).
//! The goal's two changes made one after the other are told by the kit's
//! `a_goal_makes_two_changes_the_second_after_the_first`.
use super::goal_branch::{self, branch_tip, forge_hold};
use super::*;

const CHANNEL: Token = Token::new(7);
const GOAL_REQUEST: u8 = 92;
const STEPS: u32 = 1000; // The forge world's bound for a full landing and hold release.
const TWO_CHANGES: usize = 2;
// Two result reservations leave room for the goal's messages in its 1024-byte inbox.
const RESULT_BYTES: u32 = 384;

fn world_for_goal(turns: u32, beyond: &[&[u8]]) -> World {
    let mut world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        StoryLimits {
            scripted_ways: true,
            goal_closer: true,
            result_bytes: Some(RESULT_BYTES),
            tools: Some(1023 | jig_domain_core::ToolFamilies::JIG.control.0),
            forge_charter: Some(2),
            tasks_batch: Some(u32::try_from(TWO_CHANGES).expect("two changes fit u32")),
            ..StoryLimits::default()
        },
    );
    world = world.with_landing_deployment(goal_landing_rules());
    if !beyond.is_empty() {
        world = world.with_extra_models(beyond);
    }
    let mut world = goal_branch::method(world);
    let mut hello = protocol::hello_slots(CHANNEL, 2, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: bounds, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello")
    };
    bounds.bounds.turns = turns;
    bounds.models = !beyond.is_empty();
    world.send(hello);
    world
}

fn goal_landing_rules() -> Box<[engine::LandingRule]> {
    let segments = [b"forge".as_slice(), b"forge.example", b"org", b"repo", b"branch"].map(Box::from);
    Box::new([
        engine::LandingRule {
            sets: Box::new([]),
            connector: 0,
            kind: 4,
            enforce: true,
            pattern: authority::Pattern {
                segments: segments.clone().into(),
                last: authority::Last::Exact(b"main".as_slice().into()),
            },
            ci: true,
            up_to_date: true,
            pull_request: true,
            gates: Box::new([]),
            approvals: Box::new([]),
        },
        engine::LandingRule {
            sets: Box::new([]),
            connector: 0,
            kind: 4,
            enforce: true,
            pattern: authority::Pattern {
                segments: segments.into(),
                last: authority::Last::Open(b"temper".as_slice().into()),
            },
            ci: false,
            up_to_date: false,
            pull_request: true,
            gates: Box::new([]),
            approvals: Box::new([]),
        },
    ])
}

fn change_row(world: &World, task: u64) -> forge_top::ChangeRow {
    world.store.change(task).expect("durable change")
}

fn ended(world: &World, task: u64) -> Option<&tasks::TaskRecord> {
    match world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)))) {
        Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) => Some(row),
        _ => None,
    }
}

const DESIGN: &[u8] = b"docs/design/formats.md";
const HOST_REPLY: u32 = 1024;
const PAGE_LINES: usize = 16;
const DESIGN_LINES: usize = 32;
const LINE_BYTES: usize = 64;

fn inspecting_goal(beyond: &[&[u8]]) -> (World, engine::Assignment, Box<[u8]>) {
    use jig_domain_core::settings as s;
    let mut world = world_for_goal(32, beyond);
    world.fake_env.limits.limits.content_bytes = 4096;
    let mut charter = walking::charter();
    charter.name = Some(b"goal".as_slice().into());
    charter.rest = !beyond.is_empty();
    charter.policy.resume = false;
    charter.policy.modify = false;
    charter.policy.shell = false;
    charter.policy.turns = 32;
    world.send(engine::Event::Party({
        let change = Box::new(s::Change {
            against: temper_engine_domain_world::kinds::revision(&world.store.rows),
            items: Box::new([s::Item {
                setting: s::Setting::Charter(1),
                edit: s::Edit::Set(s::Value::Charter(Box::new(charter))),
            }]),
            running: s::Running::Stays,
        });
        engine::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(300)),
                    sign_in: world.signed_in.expect("deployment owner"),
                    key: [30; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [30; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::new([]),
        }
    }));
    world.until(Until::Ready);
    let goal =
        goal_branch::assign_goal(&mut world, GOAL_REQUEST, goal_branch::goal_request(b"Make a small fix on my branch"));
    world.until(Until::Ready);
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into();
    (world, goal, branch)
}

fn land_design(
    world: &mut World,
    goal: &engine::Assignment,
    branch: &[u8],
    marker: &[u8],
) -> (engine::Assignment, u64) {
    super::goal_tier::read_messages(world, goal);
    let mut text = [b"x".repeat(LINE_BYTES - 1), b"\n".to_vec()].concat().repeat(DESIGN_LINES);
    text.extend_from_slice(marker);
    text.push(b'\n');
    assert!(text.len() > usize::try_from(HOST_REPLY).expect("host cap"));
    let completion = 100 + u32::try_from(world.answers.len()).expect("bounded calls");
    let answer = super::change_tool::named_read(
        world,
        goal,
        completion,
        b"change",
        br#"{"words":"Land the design","landing":"goal"}"#,
    );
    assert!(
        matches!(answer, engine::CallAnswer::Delegated(_)),
        "designer admitted: {answer:?}; numbers={:?}",
        live_task(world, goal.task).numbers
    );
    let (taken, turns) = super::goal_tier::read_messages(world, goal);
    super::park_after_turn(world, goal, taken, turns);
    let change = temper_engine_domain_world::tier_runs::produce_delegated(world, answer, branch, DESIGN, &text);
    let pull = change_row(world, change).pull.expect("design pull");
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Item(pull),
            key: None,
        },
    })));
    for _ in 0..STEPS {
        world.tick();
        if ended(world, change).is_some() {
            let head = branch_tip(world, branch);
            let file = world.fake.object(head).expect("landed head").tree.get(DESIGN).expect("landed design");
            assert!(
                file.windows(marker.len()).any(|bytes| bytes == marker),
                "change {change} should land {}",
                core::str::from_utf8(marker).expect("marker")
            );
            if let Some(run) = world.assigned.iter().find(|run| run.task == goal.task && run.attempt > goal.attempt) {
                assert!(!run.run.policy.resume);
                return (run.clone(), head);
            }
        }
    }
    panic!("designer's landed change ends");
}

fn read_turn(name: &[u8], input: &[u8]) -> skein_fake_llm_domain::api::Turn {
    smith_agent_world::fixture::calls(
        Box::new([skein_fake_llm_domain::api::Line::Call { name: name.into(), arguments: input.into() }]),
        1,
    )
}

fn design_pages() -> Vec<skein_fake_llm_domain::api::Turn> {
    (1..=DESIGN_LINES + 1)
        .step_by(PAGE_LINES)
        .map(|offset| {
            read_turn(
                b"read",
                format!(
                    r#"{{"path":"docs/design/formats.md","offset":{offset},"window":{}}}"#,
                    PAGE_LINES * LINE_BYTES,
                )
                .as_bytes(),
            )
        })
        .collect()
}

fn design_scripts(input: &[u8]) -> Box<[skein_fake_llm_domain::api::Script]> {
    use skein_fake_llm_domain::api::{Line, Script};
    let mut parent = vec![
        read_turn(b"read_forge", input),
        read_turn(b"sub_agent", br#"{"brief":"@survey-design","tools":["inspect"]}"#),
    ];
    parent.extend(design_pages());
    parent.push(read_turn(b"finish", br#"{"report":"Read the design","source":"workspace"}"#));
    let mut child = design_pages();
    child.push(smith_agent_world::fixture::says(
        Box::new([Line::Text { text: b"Survey read the design".as_slice().into() }]),
        1,
    ));
    Box::new([
        Script { pace: None, cue: b"@goal-design".as_slice().into(), turns: parent.into() },
        Script { pace: None, cue: b"@survey-design".as_slice().into(), turns: child.into() },
    ])
}

fn scripted_parent_charter(
    run: &engine::Assignment,
    cue: &[u8],
) -> (smith_agent_world::Settings, smith_domain_run::Charter) {
    let mut settings = smith_agent_world::Settings::calm(251);
    settings.limits.run.host_reply_bytes = HOST_REPLY;
    let mut charter = temper_engine_smith::charter(run);
    settings.limits.run.host_tools = u32::try_from(charter.grants.host_tools.len()).expect("host tools");
    settings.limits.run.brief_sections = u32::try_from(charter.brief.sections.len()).expect("brief sections");
    charter.llm = smith_agent_world::scripted_charter(&settings).llm;
    charter.instructions = cue.into();
    (settings, charter)
}

fn inspection_charter(run: &engine::Assignment) -> (smith_agent_world::Settings, smith_domain_run::Charter) {
    let (settings, mut charter) = scripted_parent_charter(run, b"@goal-design");
    assert!(charter.grants.tools.inspect && !charter.grants.tools.modify);
    assert!(charter.grants.deliver.is_none());
    charter.models = Box::new([]);
    (settings, charter)
}

fn read_landed_design(world: &mut World, run: &engine::Assignment, head: u64, marker: &[u8]) {
    assert!(
        matches!(&run.workspace.repositories[0].start, engine::ForgeStart::Branch(branch) if branch.ends_with(format!("/g{}", run.task).as_bytes())),
        "goal workspace: {:?}",
        run.workspace
    );
    let (settings, charter) = inspection_charter(run);
    let digits = engine::commit_text(&translate::commit(head));
    let input = format!(
        r#"{{"what":"file","commit":"{}","path":"docs/design/formats.md"}}"#,
        core::str::from_utf8(&digits).expect("hex")
    );
    let (disk, workspace) = super::saved_retry::inspect(world, run);
    assert!(
        disk.load(workspace.directories[0].root.raw(), DESIGN, u64::MAX)
            .expect("checkout design")
            .0
            .windows(marker.len())
            .any(|bytes| bytes == marker)
    );
    let mut agent = smith_agent_world::World::with_workspace_scripts_charter(
        settings,
        None,
        Some(workspace),
        disk,
        design_scripts(input.as_bytes()),
        charter,
    );
    agent.enable_parent_host_calls();
    agent.drive(20_000);
    refuse_forge_answer(world, run, &mut agent);
    agent.run(20_000);
    assert!(matches!(agent.answer(), smith_domain_run::Answer::Accepted { .. }));
    assert_design_reads(&agent, marker);
}

fn refuse_forge_answer(world: &mut World, run: &engine::Assignment, agent: &mut smith_agent_world::World) {
    let pending = agent.pending_host_calls();
    let [call] = pending.as_slice() else { panic!("goal's read_forge what=file is relayed: {:?}", agent.answer()) };
    let relay = call.relay;
    let completion = 200 + u32::try_from(world.answers.len()).expect("bounded calls");
    let answer = super::change_tool::named_read(world, run, completion, &call.tool, call.input.bytes());
    let rendered = temper_engine_smith::answer(&answer);
    assert!(!rendered.error(), "{answer:?}");
    assert!(rendered.text().len() > usize::try_from(HOST_REPLY).expect("host cap"));
    agent.return_host_reply(relay, smith_domain_run::HostReply::TooLarge).expect("bounded worker reply");
}

fn assert_design_reads(agent: &smith_agent_world::World, marker: &[u8]) {
    use skein_fake_llm_domain::api::Part;
    let last_line = format!("{:?}", [marker, b"\n"].concat());
    let mut readers = std::collections::BTreeSet::new();
    let mut refused = false;
    for query in agent.prompts() {
        for part in query.messages.iter().flat_map(|message| &message.parts) {
            if let Part::ToolOutput { output, is_error, .. } = part {
                if output.windows(last_line.len()).any(|bytes| bytes == last_line.as_bytes()) && !is_error {
                    readers.insert(query.tools.iter().any(|tool| tool.name.as_ref() == b"read_forge"));
                }
                refused |= output
                    .windows(b"host-decided answer-too-large answer-not-shown".len())
                    .any(|bytes| bytes == b"host-decided answer-too-large answer-not-shown");
            }
        }
    }
    assert!(refused, "oversized read_forge what=file is refused");
    assert_eq!(readers.len(), 2, "goal and inspect-only survey reach the final marker from g");
    assert_eq!(agent.host_submissions().len(), 1, "surveys have workspace tools alone");
    assert_eq!(agent.pushes(), []);
}

#[test]
fn a_goal_and_its_survey_read_designs_landed_on_g() {
    let (mut world, goal, branch) = inspecting_goal(&[]);
    let main = branch_tip(&mut world, b"main");
    assert_eq!(branch_tip(&mut world, &branch), main, "g starts at main");
    assert_eq!(forge_hold(&world, &branch).expect("confirmed goal hold").task, goal.task);
    let (goal, head) = land_design(&mut world, &goal, &branch, b"first-design-final-line");
    read_landed_design(&mut world, &goal, head, b"first-design-final-line");
    let (goal, head) = land_design(&mut world, &goal, &branch, b"updated-design-final-line");
    read_landed_design(&mut world, &goal, head, b"updated-design-final-line");
    assert_eq!(branch_tip(&mut world, b"main"), main, "main stays unchanged");
    assert!(!world.fake.object(main).expect("main tree").tree.contains_key(DESIGN));
    goal_branch::observe_goal_branch(&mut world, &branch);
    world.close();
}

#[test]
fn a_rest_goal_reads_its_unnamed_model_offers() {
    use skein_fake_llm_domain::api::Script;
    const BEYOND: &[&[u8]] = &[b"extra-a", b"extra-b"];
    const TOOL: &[u8] = b"read_models";
    const CUE: &[u8] = b"@goal-models";
    const READ_COMPLETION: u32 = 200;
    const AGENT_STEPS: u32 = 20_000;
    const EXPECTED: &[u8] = b"`extra-a`: per 1,000 tokens: input 1, cached 1, output 1\n`extra-b`: per 1,000 tokens: input 1, cached 1, output 1\n";
    let (mut world, goal, _) = inspecting_goal(BEYOND);
    let (settings, charter) = scripted_parent_charter(&goal, CUE);
    let (disk, workspace) = super::saved_retry::inspect(&mut world, &goal);
    let scripts = Box::new([Script {
        pace: None,
        cue: CUE.into(),
        turns: Box::new([
            read_turn(TOOL, b"{}"),
            read_turn(b"finish", br#"{"report":"Read the model offers","source":"workspace"}"#),
        ]),
    }]);
    let mut agent = smith_agent_world::World::with_workspace_scripts_charter(
        settings,
        None,
        Some(workspace),
        disk,
        scripts,
        charter,
    );
    agent.enable_parent_host_calls();
    agent.drive(AGENT_STEPS);
    let pending = agent.pending_host_calls();
    let [call] = pending.as_slice() else { panic!("one model inventory read: {:?}", agent.answer()) };
    assert_eq!(call.tool.as_ref(), TOOL);
    let answer = super::change_tool::named_read(&mut world, &goal, READ_COMPLETION, &call.tool, call.input.bytes());
    let rendered = temper_engine_smith::answer(&answer);
    assert_eq!((rendered.text(), rendered.error()), (EXPECTED, false));
    agent.return_host_reply(call.relay, smith_domain_run::HostReply::Answered(rendered)).expect("model reply fits");
    agent.run(AGENT_STEPS);
    assert!(matches!(agent.answer(), smith_domain_run::Answer::Accepted { .. }));
    world.close();
}
