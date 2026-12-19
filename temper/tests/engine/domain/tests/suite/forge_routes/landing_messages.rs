//! The root delegates the producer's member messages, with their trailers only on squashes.
use super::super::goal_landing::{ended, row, start_goal_child};
use super::*;
use skein_forge::api::Read;
use temper_protocol_worker_wire::v1::Record as WorkerRecord;

const TITLE: &[u8] = b"Add the squash trailers";
const WORDS: &[u8] = b"Squashes each change.\n\nMore text.";
const HEAD_MESSAGE: &[u8] = b"Keep the look request\n\nLook-request: usage-model-week\nLook-landed: usage-model-week";

struct Delegated {
    world: World,
    request: serde_json::Value,
    change: u64,
}

fn delegate(words: &[u8], head_message: &[u8]) -> Delegated {
    use super::super::goal_branch;
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits { turn: true, ..StoryLimits::default() }),
    );
    let mut world = goal_branch::method(world);
    world.send(hello_prepare(2));
    let goal = goal_branch::assign_goal(&mut world, 92, goal_branch::goal_request(goal_branch::DEFAULT_WORDS));
    let branch = format!("temper/{}/g{}", goal.task, goal.task);
    world.until(Until::Ready);
    let (change, producer) =
        start_goal_child(&mut world, &goal, branch.as_bytes(), 93, TITLE, b"feature", head_message);
    assert_eq!(row(&world, change).base.as_ref(), branch.as_bytes());
    assert_eq!(world.root.forge().landing_way(1), temper_engine_domain_forge_change::Way::Turn);
    world.send(hello_prepare(2));
    world.manual_prepare_jobs();
    let branch = producer.workspace.repositories[0].push.clone().expect("producer's push branch");
    let head = world.fake.branch(b"org/repo", &branch).expect("delivered head");
    let base = world.fake.branch(b"org/repo", &row(&world, change).base).expect("train base");
    let head = translate::commit(head);
    let base = translate::commit(base);
    world.forge_reads = Some(Vec::new());
    let answer = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: tasks::ChangeTitle::new(TITLE.into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: words.into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(answer);
    let request = await_prepare(&mut world);
    let reads = world.forge_reads.take().expect("recorded reads");
    let prefix = request["members"][0]["prefix"].as_str().expect("prepare branch");
    assert_one_containment_page(&reads, prefix.as_bytes(), base, head);
    assert_eq!(
        request["members"][0]["head"],
        String::from_utf8(engine::commit_text(&head).into_vec()).expect("head text")
    );
    Delegated { world, request, change }
}

fn await_prepare(world: &mut World) -> serde_json::Value {
    for _ in 0..600 {
        world.tick();
        if !world.jobs.is_empty() {
            break;
        }
    }
    assert_eq!(world.jobs.len(), 1, "one delegated prepare: {:?}", landing_rows(world));
    let job = &world.jobs[0];
    assert_eq!(job.kind, jig_domain_link::JobKind(1));
    let spec = temper_protocol_worker_wire::v1::JobSpec::decode(
        &temper_protocol_worker_wire::v1::CEILINGS,
        &mut skein_lib::Reader::new(&job.spec),
    )
    .expect("delegated prepare spec");
    assert_eq!(spec.command.as_ref(), b"");
    serde_json::from_slice(&spec.request).expect("prepare request JSON")
}

fn assert_one_containment_page(reads: &[(Token, Read)], prefix: &[u8], base: api::Commit, head: api::Commit) {
    // The containment read follows the round's check for an existing prefix.
    let page = |read: &Read| match read {
        Read::Commits { before, after, page } if *before == base && *after == head => Some(*page),
        _ => None,
    };
    let mut gathers = 0;
    for (index, (_, read)) in reads.iter().enumerate() {
        if !matches!(read, Read::Branch { branch } if branch.as_ref() == prefix) {
            continue;
        }
        let pages = reads[index + 1..].iter().map_while(|(_, read)| page(read)).collect::<Vec<_>>();
        if !pages.is_empty() {
            assert_eq!(pages, [1], "one containment read in each gather");
            gathers += 1;
        }
    }
    assert!(gathers > 0, "the round gathered containment: {reads:?}");
    assert!(!reads.iter().any(|(_, read)| page(read).is_some_and(|page| page > 1)));
}

#[test]
fn an_earlier_workers_squash_of_a_flagged_member_still_lands() {
    const COMBINED: &[u8] = br#"{"combined":[{"member":1,"by":"squash"}]}"#;
    let Delegated { mut world, request, change } = delegate(WORDS, HEAD_MESSAGE);
    let member = &request["members"][0];
    assert_eq!(member["head_trailers"], true);
    let prefix = member["prefix"].as_str().expect("prepare branch").as_bytes();
    let base = row(&world, change).base.clone();
    let base_tip = world.fake.branch(b"org/repo", &base).expect("train base");

    // The scripted worker uses the request's squash verbatim and ignores the flag.
    let result = world.push_prepare();
    let tip = world.fake.branch(b"org/repo", prefix).expect("the earlier worker pushed a prefix");
    let squash = world.fake.object(tip).expect("pushed squash");
    assert_eq!(squash.parent, Some(base_tip));
    assert_eq!(squash.merge_parent, None);
    assert_eq!(squash.message.as_ref(), member["squash"].as_str().expect("squash message").as_bytes());
    let job = world.jobs.remove(0);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&result).expect("prepare result"),
        serde_json::from_slice::<serde_json::Value>(COMBINED).expect("combined member")
    );
    super::super::catch_up::finish_job(&mut world, &job, COMBINED);
    for _ in 0..600 {
        if ended(&world, change).is_some() {
            break;
        }
        world.tick();
    }
    assert!(matches!(
        ended(&world, change).expect("change ends").phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Change { .. }))
    ));
    let landing =
        landing_rows(&world).into_iter().find(|row| row.landing.members[0].change == change).expect("landing");
    assert_eq!(landing.landing.members[0].landed, Some(translate::commit(tip)));
    assert_eq!(landing.landing.round.combined, Some(forge_top::LandingCombine::Squash));
    assert_eq!(world.fake.branch(b"org/repo", &base), Some(tip));
    world.close();
}
