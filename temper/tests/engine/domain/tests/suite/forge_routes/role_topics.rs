//! Named standing subscriptions through a run handoff and a spec amendment.
use super::*;
use jig_domain_contract::ops::{Act, Actor, Amending, Op};

const WORDS: &[u8] = b"Watch the source.\n\nHears: landings missing/repo main\nHears: landings org/repo main src/\n";
const PULL: forge_top::Topic = forge_top::Topic::Pull { repository: forge_world::REPO, number: 31 };
const PARTICIPATION: forge_top::Topic = forge_top::Topic::Participation { repository: forge_world::REPO, number: 31 };

fn main_topic() -> forge_top::Topic {
    forge_top::Topic::Landings { repository: forge_world::REPO, branch: b"main".as_slice().into() }
}

fn forge_topic(world: &World, task: u64, topic: forge_top::Topic) -> Option<&forge_top::Subscriber> {
    match world.store.rows.get(&Key::Forge(forge_top::Key::Subscription { task, topic })) {
        Some(Record::Forge { row }) => match row.as_ref() {
            forge_top::Stored::Subscription(row) => Some(row),
            other => panic!("subscription key with {other:?}"),
        },
        Some(other) => panic!("subscription key with {other:?}"),
        None => None,
    }
}

fn hub_contains(world: &World, task: u64, number: u64) -> bool {
    live_task(world, task).subscriptions.iter().any(|subscription| subscription.number == number)
}

fn manual(world: &mut World, role: &engine::Assignment, call: u64, topic: forge_top::Topic) -> u64 {
    let answer =
        world.scripted_call(role, call, engine::Tool::SubscribeForge { topic, own_change: None, paths: Box::new([]) });
    let engine::CallAnswer::Subscribed { subscription } = answer else { panic!("manual subscription: {answer:?}") };
    subscription
}

fn act(world: &mut World, key: u8, op: Op) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(key))),
                sign_in: world.signed_in.expect("owner session"),
                key: [key; 16],
            },
            people::ApplicationScope::Project(1),
            op,
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.until(Until::Ready);
}

fn amend(world: &mut World, task: u64, words: &[u8]) {
    act(
        world,
        95,
        Op::Amend {
            task,
            revision: spec_revision(world, task),
            change: Amending::People {
                amendment: Box::new(people::Amendment {
                    cadence: None,
                    name: None,
                    tracked: None,
                    addressed: None,
                    instructions: None,
                    spec: Some(people::Spec {
                        asks: false,
                        words: words.into(),
                        parameters: Box::new([]),
                        inputs: Box::new([]),
                    }),
                    wake: None,
                    dependencies: None,
                    authority: None,
                    llm: None,
                    reason: b"Watch pulls instead".as_slice().into(),
                }),
                release: None,
            },
        },
    );
    assert_eq!(live_task(world, task).spec.words.as_ref(), words, "task spec amended: {:?}", world.web_replies.last());
}

#[test]
fn a_standing_role_hears_only_its_named_and_manual_topics_after_amending() {
    let mut defaults = temper_engine_domain_world::starting::stock_defaults();
    // The direct calls below stand for a run that was offered subscriptions before v27.
    let subscribe = jig_domain_core::ToolFamilies::JIG.subscribe.0;
    defaults.rules.ceiling.tools.0 |= subscribe;
    let policy = &mut defaults.policies.get_mut(&1).expect("project policy").policy;
    policy.ceiling.tools.0 |= subscribe;
    for role in &mut policy.roles {
        role.authority.tools.0 |= subscribe;
    }
    let charter = defaults.charters.iter_mut().find(|row| row.number == 13).unwrap();
    charter.wake = tasks::WakePolicy::DEFAULT;
    charter.policy.tools.0 |= subscribe;
    let mut world = temper_engine_domain_world::starting::adopted(work::unadopted_with(&defaults));
    work::use_tools::worker(&mut world);
    let ask = world.standing(1, 13, 190_000, WORDS);
    let role = assigned_chat(&mut world, 92, ask);
    let task = role.task;
    let main = forge_topic(&world, task, main_topic()).expect("named subscription durable at first handoff");
    assert!(main.named);
    assert_eq!(main.paths.as_ref(), &[Box::from(b"src/".as_slice())]);
    let first = main.number;
    assert!(hub_contains(&world, task, first));
    assert_eq!(live_task(&world, task).subscriptions.len(), 1, "unadopted repository not subscribed");

    let pull = manual(&mut world, &role, 93, PULL);
    let participation = manual(&mut world, &role, 94, PARTICIPATION);
    assert!(!forge_topic(&world, task, PULL).unwrap().named);
    assert!(!forge_topic(&world, task, PARTICIPATION).unwrap().named);
    park_chat(&mut world, &role);
    world.advance_ticks(10);

    let before = world.assigned.len();
    landing_over(&mut world, b"src/file");
    // The existing agent overlap rule compares whole path segments: `src`
    // would wake on `src/file`, while `src/` keeps the landing as news.
    assert!(
        live_task(&world, task)
            .inbox
            .iter()
            .any(|word| word.kind == tasks::MessageKind::News { subscription: first, class: tasks::NewsClass::Kept })
    );
    assert_eq!(world.assigned.len(), before, "kept news does not wake the role");

    amend(&mut world, task, b"Watch pulls.\n\nHears: pull org/repo 31\n");
    if world.assigned.len() == before {
        assert!(forge_topic(&world, task, main_topic()).is_some(), "reconcile waits for the next handoff");
        act(&mut world, 96, Op::Message { task, kind: tasks::MessageKind::Words, words: b"Go on".as_slice().into() });
    }
    for _ in 0..200 {
        if world.assigned.len() > before {
            break;
        }
        world.tick();
    }
    assert_eq!(world.assigned.len(), before + 1, "next handoff follows the amendment");
    assert!(forge_topic(&world, task, main_topic()).is_none());
    assert!(!hub_contains(&world, task, first));
    let promoted = forge_topic(&world, task, PULL).expect("newly named manual subscription");
    assert_eq!((promoted.named, promoted.number), (true, pull));
    let manual = forge_topic(&world, task, PARTICIPATION).expect("unrelated manual subscription kept");
    assert_eq!((manual.named, manual.number), (false, participation));
    assert!(hub_contains(&world, task, pull) && hub_contains(&world, task, participation));
    assert_eq!(live_task(&world, task).subscriptions.len(), 2);
    world.close();
}
