//! A run keeps its revision, a chat moves, and the owner advances the rest (temper/docs/design/client/ctl/testing.md, 4).
use jig_domain_core::settings as s;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_fake_llm_domain::api::{Finish, Line, Script, Turn};
use skein_lib::{Duration, ReplyTo, Token};
use smith_domain::Transcript;
use temper_engine_domain::{Assignment, Delivery, Event, PartyInput};
use temper_engine_domain_world::{direct::Driver, starting, store::Store, walking};
use temper_system_world::world;

const SEED: u64 = 9817;
const NEW_INSTRUCTIONS: &[u8] = b"Read the owner's newly revised instructions.";

#[test]
fn running_work_keeps_its_revision_a_chat_moves_and_an_advance_moves_the_rest() {
    let mut limits = walking::limits();
    // Adopt a home, start work and a chat, change settings, advance, and send three messages.
    limits.people.requests = 8;
    // Work and a chat, each with a pending inspection.
    limits.tasks.tasks = 4;
    limits.tasks.project_tasks = limits.tasks.tasks;
    // The named way also carries its bounded reaches in the work spec.
    limits.tasks.spec_bytes = 512;
    limits.tasks.parameters = 2;
    limits.people.inbox_tasks = limits.tasks.tasks * 2;
    // Reserve room for the work's held words and the inspection result beside each owner's message.
    limits.tasks.inbox_bytes = 512;
    limits.fleet.slots = limits.tasks.tasks;
    limits.fleet.workstreams = limits.fleet.slots;
    limits.fleet.attempts = limits.fleet.slots + 3;
    let configs = std::array::from_fn(|_| {
        let mut config = world::config(SEED);
        starting::scripted_goal_settings(&mut config, limits.tasks.result_bytes);
        config.core.defaults.rules.maximum_run_spend = 10;
        let policy = &mut config.core.seed_projects[0].policy.policy;
        for authority in [&mut config.core.defaults.rules.ceiling, &mut policy.ceiling, &mut policy.roles[0].authority]
        {
            authority.delegation.depth = limits.tasks.depth + 1;
        }
        config
    });
    let mut root = Driver::configured(Store::with_limits(&limits), configs, &limits);
    root.settle();
    root.send(world::hello(4));
    root.settle();
    root.sign_in();
    root.settle();
    let parked = park_tasks(&mut root);
    revise_charter(&mut root);
    for (assignment, _) in &parked {
        assert_eq!(root.task(assignment.task).expect("held old revision").settings.task, 1);
    }
    let [work, chat] = &parked;
    let first = wake_and_run(&mut root, work, 90, 2, 1, &work.0.run.policy.instructions);
    let _chat = wake_and_run(&mut root, chat, 91, 3, 2, &overlaid_instructions(&chat.0));
    root.send(Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(81)),
                sign_in: root.session(),
                key: [81; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MoveToNewest { revision: 1 },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    root.settle();
    assert_eq!(root.task(first.0.task).expect("owner moved task").settings.task, 2);
    assert!(root.delivered.iter().any(|delivery| matches!(
        delivery,
        Delivery::WebReply {
            reply: people::Reply::Outcome(people::Outcome::MovedToNewest { newest: 2, moved, stayed }),
            ..
        } if *moved >= 1 && moved + stayed == 3 // the first task and the two outstanding inspections
    )));
    let _advanced = wake_and_run(&mut root, &first, 92, 4, 2, &overlaid_instructions(&work.0));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one amendment crosses the director's tool, the engine and the owner's query"
)]
fn a_directors_amendment_carries_the_new_direction_to_the_owners_query() {
    use temper_engine_domain as engine;
    use temper_engine_domain_world::fixtures::{report_delegate, tool_call};
    const DIRECTION: &[u8] = b"@amended-owner Take one end-to-end path first.";
    const REASON: &[u8] = b"The person wants the end-to-end story before the old plan.";
    const QUESTION: &[u8] = b"Which path comes first?";
    const ANSWER: &[u8] = b"Go on with the amended instructions.";
    let configs = std::array::from_fn(|_| {
        let mut config = world::config(SEED);
        config.core.defaults.rules.ceiling.delegation.depth = 2;
        config.core.seed_projects[0].policy.policy.ceiling.delegation.depth = 2;
        config.core.seed_projects[0].policy.policy.roles[0].authority.delegation.depth = 2;
        config
    });
    let mut limits = walking::limits();
    limits.tasks.depth = 2;
    limits.fleet.slots = 2;
    limits.fleet.attempts = 3;
    // The director keeps the question beside the reserved result and answer notice.
    limits.tasks.inbox_bytes =
        limits.tasks.result_bytes + u32::try_from(QUESTION.len() + tasks::ANSWER_NOTICE_BYTES).unwrap();
    // Delegate, ask, and amend at the observed revision.
    limits.call_records = 3;
    let mut root = Driver::configured(Store::new(), configs, &limits);
    root.settle();
    root.send(world::hello(2));
    root.settle();
    root.sign_in();
    root.settle();
    root.send(Event::Party(PartyInput::Act {
        act: Box::new({
            let intent = root.chat_ask(1, b"Direct the owner");
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(41)),
                    sign_in: root.session(),
                    key: [41; 16],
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
    root.settle();
    let director = root.last_assignment();
    tool_call(
        &mut root,
        &director,
        90,
        engine::Tool::Delegate {
            batch: Box::new([report_delegate(b"@amended-owner Follow the old plan", Box::new([]))]),
        },
    );
    let owner = root.last_assignment();
    assert_ne!(owner.task, director.task, "delegate: {:?}", root.answered(90));
    tool_call(
        &mut root,
        &owner,
        92,
        engine::Tool::Message { target: director.task, form: engine::MessageForm::Question, words: QUESTION.into() },
    );
    let Some(engine::CallAnswer::Sent { message: question, .. }) = root.answered(92) else {
        panic!("the owner's question: {:?}", root.answered(92));
    };
    let question = *question;
    root.answer(world::CHANNEL, owner.task, owner.attempt, 0, tasks::End::Parked, engine::Parts::none());
    root.settle();
    let revision = root.task(owner.task).expect("owner").revisions.spec;
    let arguments = serde_json::to_vec(&serde_json::json!({
        "target": owner.task, "revision": revision,
        "amendment": {"instructions": String::from_utf8_lossy(DIRECTION), "reason": String::from_utf8_lossy(REASON)}
    }))
    .expect("amend arguments");
    let script = Script {
        pace: None,
        cue: b"Direct the owner".as_slice().into(),
        turns: Box::new([temper_system_world::composed::call(b"amend", &arguments)]),
    };
    let mut director_agent = world::scripted_waiting_agent_for(&director, None, script);
    director_agent.enable_parent_host_calls();
    assert!(!director_agent.drive(1000), "director yields its amendment");
    let calls = director_agent.pending_host_calls();
    let submission = calls.first().expect("amend call");
    let temper_engine_smith::Decoded::Call(body) =
        temper_engine_smith::call(submission.name, &submission.tool, &submission.input).expect("declared amend tool")
    else {
        panic!("amend reaches the engine")
    };
    let engine::Tool::Amend { amendment, .. } = &body.tool else { panic!("director amends") };
    assert_eq!(amendment.reason.as_ref(), REASON, "the director supplies the reason");
    tool_call(&mut root, &director, 91, body.tool);
    assert!(matches!(root.answered(91), Some(engine::CallAnswer::Amended { .. })), "{:?}", root.answered(91));
    root.settle();
    // The person's numbered answer releases the owner's park; the amendment stays in its inbox.
    temper_engine_domain_world::budget::ask_person(
        &mut root,
        43,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: director.task,
                words: ANSWER.into(),
                kind: jig_domain_contract::ops::MessageKind::Answer { question },
            },
        ),
    );
    let amended = root.last_assignment();
    assert_eq!(amended.task, owner.task);
    assert!(amended.attempt > owner.attempt);
    let mut agent = world::scripted_agent_for(
        &amended,
        Script {
            pace: None,
            cue: b"@amended-owner".as_slice().into(),
            turns: Box::new([temper_system_world::composed::call(
                b"finish",
                br#"{"report":"The new direction is heard."}"#,
            )]),
        },
    );
    world::run_assignment(&mut root, &amended, &mut agent);
    let query = agent.prompts().first().expect("owner query");
    assert_eq!(
        query
            .messages
            .iter()
            .flat_map(|message| &message.parts)
            .filter(|part| {
                matches!(part, skein_fake_llm_domain::api::Part::Text { text }
            if skein_lib::bytes::find(text, DIRECTION).is_some())
            })
            .count(),
        1,
        "the amendment instructions are told once in the query"
    );
}

fn park_tasks(root: &mut Driver) -> [(Assignment, Transcript); 2] {
    // A chat can delegate a report before the project has a writable home.
    let mut ask = root.chat_ask(1, b"@revision-chat");
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        ask.ops.get_mut(0)
    else {
        panic!("chat creation")
    };
    batch[0].budget = people::Budget::AsAllowed { cap: Some(250) };
    temper_engine_domain_world::budget::ask_person(root, 42, ask);
    let chat = park_with_inspection(root, root.last_assignment(), None, 143);
    // Only a way can make a non-conversation root. Use the same settings charter for both tasks.
    let files = [
        starting::REPORT_GOAL[0],
        starting::REPORT_GOAL[1],
        (
            b".temper/ways/goal.toml".as_slice(),
            br"headline = 'Goal'
start = 'goal'
[tasks.goal]
executor = { agent = 'goal' }
tracked = true
delegates = { inspection = {} }
[tasks.inspection]
executor = { agent = 'goal' }
"
            .as_slice(),
        ),
    ];
    root.adopt_way_home(40, &files, &[]);
    let mut start = starting::call(Some(b"goal"));
    start.words = b"@revision-work".as_slice().into();
    let work_task = root.start_work(41, start);
    let work = root.last_assignment();
    assert_eq!(work.task, work_task);
    [park_with_inspection(root, work, Some(b"inspection"), 142), chat]
}

fn park_with_inspection(
    root: &mut Driver,
    assignment: Assignment,
    recipe: Option<&[u8]>,
    call: u64,
) -> (Assignment, Transcript) {
    use temper_engine_domain::{CallAnswer, Tool};
    use temper_engine_domain_world::fixtures::{report_delegate, tool_call};
    assert_eq!(assignment.run.revision, 1);
    let row = root.task(assignment.task).expect("created task");
    assert_eq!(row.settings.task, 1);
    assert_eq!(row.flags.conversation, recipe.is_none());
    let mut member = report_delegate(b"An outstanding inspection", Box::new([]));
    if let Some(recipe) = recipe {
        member = root.recipe_member(assignment.task, recipe, member);
    }
    member.wake_mark = true;
    tool_call(root, &assignment, call, Tool::Delegate { batch: Box::new([member]) });
    assert!(matches!(root.answered(call), Some(CallAnswer::Delegated(_))), "inspection: {:?}", root.answered(call));
    let mut agent =
        world::scripted_waiting_agent_for(&assignment, None, waiting(&assignment.run.policy.instructions, 0));
    world::run_assignment(root, &assignment, &mut agent);
    assert!(matches!(
        root.task(assignment.task).expect("parked task").phase,
        tasks::Phase::Active(tasks::Active::Idle)
    ));
    (assignment, world::transcript(&agent))
}

fn overlaid_instructions(then: &Assignment) -> Vec<u8> {
    [&*then.run.policy.instructions, b"\n\n", NEW_INSTRUCTIONS].concat()
}

fn revise_charter(root: &mut Driver) {
    let mut overlay = s::Overlay::empty();
    overlay.instructions = NEW_INSTRUCTIONS.into();
    root.send(Event::Party({
        let change = Box::new(s::Change {
            against: 1,
            items: Box::new([s::Item {
                setting: s::Setting::Charter(1),
                edit: s::Edit::Set(s::Value::Overlay(Box::new(overlay))),
            }]),
            running: s::Running::Stays,
        });
        PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(80)),
                    sign_in: root.session(),
                    key: [80; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [80; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::default(),
        }
    }));
    root.settle();
    assert!(root.delivered.iter().any(|delivery| matches!(
        delivery,
        Delivery::WebReply { reply: people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 }), .. }
    )));
}

fn wake_and_run(
    root: &mut Driver,
    previous: &(Assignment, Transcript),
    key: u8,
    at: u64,
    revision: u32,
    instructions: &[u8],
) -> (Assignment, Transcript) {
    let (previous, transcript) = previous;
    root.say(previous.task, key);
    root.fire_at(Duration::from_secs(at));
    root.settle();
    let next = root.last_assignment();
    assert_eq!(next.task, previous.task);
    assert!(next.attempt > previous.attempt);
    let row = root.task(next.task).expect("woken task");
    assert_eq!(next.run.revision, revision, "task row: {row:?}");
    assert_eq!(next.run.policy.instructions.as_ref(), instructions);
    assert_eq!(row.settings.task, revision);
    let mut agent = world::scripted_waiting_agent_for(
        &next,
        Some(transcript.clone()),
        waiting(instructions, transcript.turns.len()),
    );
    world::run_assignment(root, &next, &mut agent);
    assert!(agent.turns().first().expect("restored turn").sequence > 1, "history is resumed");
    assert!(matches!(agent.answer(), smith_domain_run::Answer::Parked { .. }), "{:?}", agent.answer());
    assert!(
        agent.prompts().iter().any(|query| skein_lib::bytes::find(&query.system, instructions).is_some()),
        "smith sees revision {revision}'s instructions"
    );
    if revision == 1 {
        assert!(agent.prompts().iter().all(|query| skein_lib::bytes::find(&query.system, NEW_INSTRUCTIONS).is_none()));
    }
    assert_eq!(root.task(next.task).expect("parked task").settings.task, revision);
    let mut saved = world::transcript(&agent);
    let mut turns = transcript.turns.to_vec();
    turns.extend_from_slice(&saved.turns);
    saved.turns = turns.into();
    (next, saved)
}

fn waiting(cue: &[u8], preceding: usize) -> Script {
    let mut turns = Vec::new();
    // The provider counts saved assistant turns before selecting the next scripted reply.
    for _ in 0..=preceding {
        turns.push(Turn {
            lines: Box::new([Line::Call { name: b"wait".as_slice().into(), arguments: b"{}".as_slice().into() }]),
            finish: Finish::ToolCalls,
            tokens: 20,
        });
    }
    Script { pace: None, cue: cue.into(), turns: turns.into_boxed_slice() }
}
