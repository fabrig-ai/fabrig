//! A follow starts independent work at the target project's newest way revision (follows.md, 4 and 11).
use super::*;
use temper_engine_domain_forge_change::Route;
use temper_protocol_temper_dir as method;

const PORT: &[u8] = br"headline = 'Port'
start = 'port'
[tasks.port]
executor = 'change'
producer = 'write'
questions = 'none'
[tasks.write]
executor = { agent = 'port', model = 'scripted' }
contract = 'change'
";
const GOAL: &[u8] = br"headline = 'Investigate'
start = 'look'
[tasks.look]
executor = { agent = 'port' }
";
const PORT_WORDS: &[u8] = b"Port the source changes using this project's conventions.";

fn files(offers: &[u8]) -> Box<[raw::File]> {
    let charter = [b"+++\nsettings = 'implementer'\n+++\n".as_slice(), PORT_WORDS].concat();
    [
        (b".temper/ways.toml".as_slice(), offers),
        (b".temper/ways/port.toml", PORT),
        (b".temper/ways/goal.toml", GOAL),
        (b".temper/charters/port.md", charter.as_slice()),
        (b".temper/charters/chat.md", b"+++\nsettings = 'implementer'\n+++\nRead the target repository.\n"),
    ]
    .into_iter()
    .map(|(path, content)| raw::File { path: path.into(), content: content.into() })
    .collect()
}

fn project_with_ways(offers: &[u8]) -> World {
    unaccepted_follow_with_files(1000, Gate::default(), false, true, FollowTables::default(), &files(offers))
}

fn publish(world: &mut World, offers: &[u8]) {
    let name = b"org/vsr-rs";
    let parent = world.fake.branch(name, b"main").expect("target head");
    let commit = fake::commit_tree(
        &mut world.fake,
        &world.fake_env.limits,
        Some(parent),
        None,
        files(offers),
        b"Change the target's offered ways",
    )
    .expect("setting files fit");
    world.external_at(
        name,
        1,
        raw::Op::Git(raw::Git::Push { branch: b"main".as_slice().into(), commit, expected: Some(parent) }),
    );
    assert_eq!(world.fake.branch(name, b"main"), Some(commit), "home landing pushed");
    // The restart's home read observes the latest landed tip even if the watch was between polls.
    world.crash_restart(commit);
    proof::owner_session(world);
    for _ in 0..TICKS {
        world.tick();
        if let Some(revision) = world.root.project_temper_revision(2)
            && revision.commit == Some(translate::commit(commit))
        {
            return;
        }
        advance_follow_timer(world);
    }
    panic!("the target's new ways were not read: {:?}", world.root.project_temper_revision(2));
}

fn accepted(world: &mut World, key: u8, way: Option<&[u8]>, start: s::FollowStart) {
    let mut value = setting(start);
    value.way = way.map(Box::from);
    let before = revision(world);
    change_setting(world, Some(value), key);
    assert_eq!(revision(world), before + 1, "{:?}", world.web_replies);
}

fn work(world: &World, change: u64) -> &tasks::WorkRecord {
    let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Work(change)));
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Work(work)))) = world.store.rows.get(&key)
    else {
        panic!("follow change {change} must own its recipes");
    };
    work
}

#[test]
fn a_follow_roots_each_stock_change_in_the_named_or_default_way() {
    for way in [Some(b"change".as_slice()), None] {
        let mut world = unaccepted_follow(1000, Gate::default(), false, true);
        assert!(world.root.project_temper_revision(2).unwrap().files.is_empty());
        accepted(&mut world, 110, way, s::FollowStart::Owner);
        let follow = row(&world).task.unwrap();
        let after = push(&mut world, b"Port the handoff");
        let change = change(&world, after);
        let member = live_task(&world, change);
        let recipes = work(&world, change);
        assert_eq!(recipes.root, change);
        assert_eq!(recipes.recipes.name.as_ref(), b"change");
        assert_eq!(recipes.recipes.revision, 0);
        assert_eq!(recipes.start.as_ref(), b"change");
        assert_eq!(member.work, change);
        assert_eq!(member.recipe.as_deref(), Some(recipes.start.as_ref()));
        assert_eq!(member.requester, tasks::Party::Task(follow));
        assert!(live_task(&world, follow).delegates.contains(&change));
        let parameters = &member.spec.parameters;
        assert!(matches!(parameters.as_ref(), [
            tasks::Parameter::Resource { name: 1, resource, .. },
            tasks::Parameter::Bytes { name: 2, value: branch },
            tasks::Parameter::Bytes { name: 21, .. },
            tasks::Parameter::Bytes { name: 18, value: commits },
        ] if *resource == forge_top::tag(1, 4) && branch.as_ref() == b"main" && commits.as_ref() == [b"1:".as_slice(), &forge_top::commit_text(&after)].concat()));
        let tasks::Parameter::Bytes { value: text, .. } = &parameters[2] else { unreachable!() };
        assert_eq!(method::read_change(text).unwrap().questions, method::Questions::None);
        assert_eq!(questions::row(&world, change).questions.route, Route::Up);
        let after = forge_top::commit_text(&after);
        let title = [b"Follow org/vsr ".as_slice(), &after[..12], b": Port the handoff\n"].concat();
        assert!(member.spec.words.starts_with(&title));
        world.close();
    }
}

#[test]
fn a_project_follow_way_gives_its_producer_the_held_charter_and_model() {
    let mut world = project_with_ways(b"offer = ['port']\n");
    let at = world.root.project_temper_revision(2).expect("target home read").number;
    accepted(&mut world, 110, Some(b"port"), s::FollowStart::Code);
    let after = push(&mut world, b"Port this");
    let change = change(&world, after);
    assert_eq!(work(&world, change).recipes.revision, at);
    let producer = next_delegate(&mut world, change, 0);
    assert_eq!(producer.run.policy.instructions.as_ref(), PORT_WORDS);
    assert!(live_task(&world, producer.task).llm().is_some(), "the recipe selected a model by name");
    assert_eq!(producer.run.policy.model.name.as_ref(), b"scripted");
    world.close();
}

#[test]
fn a_follow_setting_refuses_unoffered_agent_landing_and_agent_default_ways() {
    let mut world = unaccepted_follow(1000, Gate::default(), true, true);
    let agent = b"follow 1: way `goal` starts with an agent; a follow's changes start a way whose start is a change";
    for (key, way, words) in [
        (
            110,
            Some(b"fast".as_slice()),
            b"follow 1: way `fast` isn't offered in project 2; it offers change, goal, milestone".as_slice(),
        ),
        (111, Some(b"goal".as_slice()), agent),
        (112, Some(b"land".as_slice()), b"follow 1: way `land` takes a diff; this start supplies no code"),
    ] {
        refused(&mut world, key, way, words);
    }
    world.close();
    let mut world = unaccepted_follow_with_files(
        1000,
        Gate::default(),
        true,
        true,
        FollowTables::default(),
        &files(b"offer = ['port', 'goal']\ndefault = 'goal'\n"),
    );
    refused(&mut world, 113, None, agent);
    world.close();
}

fn refused(world: &mut World, key: u8, way: Option<&[u8]>, words: &[u8]) {
    let before = revision(world);
    let mut value = setting(s::FollowStart::Owner);
    value.way = way.map(Box::from);
    world.web_replies.clear();
    change_setting(world, Some(value), key);
    assert_eq!(revision(world), before, "no part of the edit was kept");
    assert!(!world.store.rows.contains_key(&Key::Forge(forge_top::Key::Follow { project: 2, follow: 1 })));
    assert!(world.web_replies.iter().any(|reply| matches!(reply,
        people::Reply::Outcome(people::Outcome::Refused(people::Refused { why: people::Why::Refusal(people::Refusal::Judged { why, .. }), .. })) if why.as_ref() == words)),
        "expected {:?}, got {:?}", String::from_utf8_lossy(words), world.web_replies);
}

#[test]
fn a_home_landing_that_removes_its_way_holds_the_follow_without_making_a_change() {
    let mut world = project_with_ways(b"offer = ['port', 'goal']\n");
    accepted(&mut world, 110, Some(b"port"), s::FollowStart::Code);
    let follow = row(&world).task.unwrap();
    publish(&mut world, b"offer = ['goal']\n");
    let after = proof::landing(&mut world, b"src/a.c", b"The follow still hears the source");
    proof::heard(&mut world, after);
    let task = live_task(&world, follow);
    let tasks::Phase::Held { source: Some(source), .. } = &task.phase else {
        panic!("follow not held: {:?}", task.phase)
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("no hold account") };
    assert!(
        words
            .starts_with(b"follow 1's way: way `port` isn't offered in project 2; it offers goal; resolve this reason")
    );
    assert_eq!(row(&world).queue[0].change, None);
    assert!(task.delegates.is_empty());
    world.close();
}
