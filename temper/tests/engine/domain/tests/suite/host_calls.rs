//! Host calls the world answers across its parts: a finding tool's named replies across restart, and a
//! change's ungranted producer.
use jig_domain_core::test_access;
use jig_domain_link::EndpointBound;
use jig_domain_tasks as tasks;
use skein_lib::Token;
use temper_engine_domain as engine;
use temper_engine_domain_world::direct::Driver;

#[test]
fn a_named_blame_move_and_repair_refusal_keep_their_replies_across_restart() {
    use super::findings as fixture;
    use temper_engine_domain_forge::{self as forge, settings::AreaOwner};
    let mut bounds = fixture::limits();
    bounds.call_records = 16;
    let (mut driver, run) = fixture::driver_with_limits(&bounds);
    fixture::settings(&mut driver, None, Some(AreaOwner::Task(run.task)));
    decoded_task_call(
        &mut driver,
        &run,
        30,
        b"finding",
        br#"{"act":"file","kind":"red","severity":"high","title":"boot flake","body":"reproduce"}"#,
    );
    let mut finding = fixture::row(&driver, 1).clone();
    finding.signature = Some(forge::FindingSignature {
        repository: skein_forge::api::Repository { forge: 1, repository: 2 },
        source: b"browser".as_slice().into(),
        ids: Box::new([b"test a::t x".as_slice().into()]),
        first: Box::default(),
        many: false,
    });
    finding.blame =
        Some(forge::FindingBlame { strength: forge::BlameStrength::Unblamed, landings: Box::new([]), moved: None });
    finding.state = forge::FindingState::Dropped;
    driver.store.seed(
        Box::new([engine::Record::Forge { row: Box::new(forge::Stored::Finding(finding.clone())) }]),
        Box::new([]),
    );
    fixture::restart(&mut driver, &run);
    let input = br#"{"act":"blame","number":1,"why":"no landing"}"#;
    driver.protocol.defer_render = true;
    let before = driver.transactions.len();
    let first = decoded_task_call(&mut driver, &run, 31, b"finding", input);
    let writes = driver.transactions[before..].iter().find(|writes| writes.iter().any(|write| matches!(write, engine::Write::Save(engine::Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Finding(_))))).expect("blame decision");
    assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(engine::Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Call { answer: forge::CallPayload::Finding(_), .. }))), "move and reply share a decision");
    finding.blame = Some(forge::FindingBlame {
        strength: forge::BlameStrength::Moved,
        landings: Box::new([]),
        moved: Some(forge::BlameMove { by: forge::Filer::Task(run.task), why: b"no landing".as_slice().into() }),
    });
    assert_eq!(fixture::row(&driver, 1), &finding);
    assert_eq!(temper_engine_smith::answer(&first).text(), b"Moved finding 1/1's blame to no landing.");
    driver.protocol.defer_render = false;
    driver.protocol.pending_renders.clear();
    fixture::restart(&mut driver, &run);
    let before = driver.transactions.len();
    assert_eq!(decoded_task_call(&mut driver, &run, 31, b"finding", input), first);
    assert!(!driver.transactions[before..].iter().flatten().any(|write| matches!(write, engine::Write::Save(engine::Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Finding(_)))), "replay does not move blame again");
    assert_eq!(fixture::row(&driver, 1), &finding);
    for (call, input, more, landing) in [
        (32, br#"{"act":"repair","numbers":[1,5],"words":"fix"}"#.as_slice(), [5].as_slice().into(), None),
        (33, br#"{"act":"blame","number":1,"commit":"abababababababababababababababababababababababababababababababab","why":"evidence"}"#.as_slice(), Box::default(), Some([0xab; 32])),
    ] {
        driver.protocol.defer_render = true;
        let first = decoded_task_call(&mut driver, &run, call, b"finding", input);
        let engine::CallAnswer::Finding(answer) = &first else { panic!("finding reply") };
        let engine::FindingToolAnswer::Write(reply) = answer.as_ref() else { panic!("write reply") };
        assert!(reply.result.is_err());
        assert_eq!(reply.more, more);
        assert_eq!(reply.landing, landing);
        if call == 32 {
            assert_eq!(temper_engine_smith::answer(&first).text(), b"repairs are off in project 1");
        }
        driver.protocol.defer_render = false;
        driver.protocol.pending_renders.clear();
        fixture::restart(&mut driver, &run);
        assert_eq!(decoded_task_call(&mut driver, &run, call, b"finding", input), first);
        assert_eq!(fixture::row(&driver, 1), &finding);
    }
}

#[test]
fn a_standing_run_files_reads_hands_on_and_triages_named_findings_once() {
    use super::findings as fixture;
    use temper_engine_domain_forge::{self as forge, settings::AreaOwner};
    let mut bounds = fixture::limits();
    bounds.call_records = 16;
    let (mut driver, run) = fixture::goal_driver_with_limits(&bounds);
    assert_eq!(test_access::core(driver.root.test_engine()).tasks.task(run.task).unwrap().label, 3);
    fixture::settings(&mut driver, Some(fixture::area(AreaOwner::Party(1))), Some(AreaOwner::Task(run.task)));
    let file = br#"{"act":"file","kind":"red","severity":"high","title":"boot flake","body":"reproduce"}"#;
    driver.protocol.defer_render = true;
    let before = driver.transactions.len();
    let first = decoded_task_call(&mut driver, &run, 31, b"finding", file);
    assert_eq!(fixture::row(&driver, 1).filer, forge::Filer::Task(run.task));
    let writes = driver.transactions[before..].iter().find(|writes| writes.iter().any(|write| matches!(write, engine::Write::Save(engine::Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Finding(_))))).expect("finding decision");
    assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(engine::Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Call { answer: forge::CallPayload::Finding(_), .. }))), "answer shares the finding's decision");
    assert!(
        writes.iter().any(|write| matches!(
            write,
            engine::Write::Save(engine::Record::Core(jig_domain_core::Record::Core(
                jig_domain_core::CoreRecord::Call(_)
            )))
        )),
        "core named call shares the decision"
    );
    driver.protocol.defer_render = false;
    driver.protocol.pending_renders.clear();
    fixture::restart(&mut driver, &run);
    let replay = decoded_task_call(&mut driver, &run, 31, b"finding", file);
    assert_eq!(replay, first, "unsettled answer survives restart under its name");
    let second = decoded_task_call(&mut driver, &run, 32, b"finding", file);
    assert!(
        matches!(second, engine::CallAnswer::Finding(ref answer) if matches!(answer.as_ref(), engine::FindingToolAnswer::Write(forge::FindingReply { number: 2, .. })))
    );
    let applied = driver.store.applied;
    let listed = decoded_task_call(&mut driver, &run, 33, b"finding", br#"{"act":"list","mine":true}"#);
    assert_eq!(driver.store.applied, applied, "list is a read");
    let engine::CallAnswer::Finding(list) = listed else { panic!("finding list") };
    let engine::FindingToolAnswer::List(list) = *list else { panic!("list snapshot") };
    assert_eq!(list.rows.iter().map(|row| row.number).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(list.rows[0].holder, forge::Holder::Task(run.task));
    decoded_task_call(
        &mut driver,
        &run,
        34,
        b"finding",
        br#"{"act":"hand","number":1,"area":"tests","why":"test scope"}"#,
    );
    assert_eq!(fixture::row(&driver, 1).area.as_deref(), Some(b"tests".as_slice()));
    assert_eq!(fixture::row(&driver, 1).hander, Some(forge::Filer::Task(run.task)));
    let denied =
        decoded_task_call(&mut driver, &run, 35, b"finding", br#"{"act":"drop","number":1,"reason":"not mine"}"#);
    assert!(temper_engine_smith::answer(&denied).error(), "a task cannot triage the party's finding");
    decoded_task_call(&mut driver, &run, 36, b"finding", br#"{"act":"backlog","number":2}"#);
    assert_eq!(fixture::row(&driver, 2).state, forge::FindingState::Backlog);
    decoded_task_call(&mut driver, &run, 37, b"finding", br#"{"act":"drop","number":2,"reason":"duplicate"}"#);
    assert_eq!(fixture::row(&driver, 2).reason.as_deref(), Some(b"duplicate".as_slice()));
    let applied = driver.store.applied;
    let shown = decoded_task_call(&mut driver, &run, 38, b"finding", br#"{"act":"show","number":2}"#);
    assert_eq!(driver.store.applied, applied, "show is a read");
    assert!(String::from_utf8_lossy(temper_engine_smith::answer(&shown).text()).contains("reason: duplicate"));
    let settled = driver.store.rows.clone();
    assert_eq!(decoded_task_call(&mut driver, &run, 31, b"finding", file), first);
    assert_eq!(driver.store.rows, settled, "settled replay files no second finding");
    decoded_task_call(&mut driver, &run, 39, b"finding", file);
    let goal = fixture::start_goal(&mut driver, 80, b"fix finding");
    let input = format!(r#"{{"act":"route","number":3,"goal":{goal}}}"#);
    decoded_task_call(&mut driver, &run, 40, b"finding", input.as_bytes());
    assert_eq!(fixture::row(&driver, 3).goal, Some(goal));
    assert_eq!(fixture::row(&driver, 3).state, forge::FindingState::Routed);
}

fn decoded_task_call(
    driver: &mut Driver,
    run: &engine::Assignment,
    call: u64,
    tool: &[u8],
    input: &[u8],
) -> engine::CallAnswer {
    let input = smith_domain_run::HostInput::attested(input.into()).expect("bounded task read");
    let temper_engine_smith::Decoded::Call(body) = temper_engine_smith::call(
        smith_domain_run::CallName {
            activation: run.attempt,
            completion: 1,
            position: u32::try_from(call).expect("call"),
        },
        tool,
        &input,
    )
    .expect("coordinator can decode its task tool") else {
        panic!("engine task call")
    };
    driver.call(Token::new(7), run.task, run.attempt, call, body);
    if driver.protocol.defer_render {
        driver.pump();
    } else {
        driver.settle();
    }
    driver
        .answered(call)
        .unwrap_or_else(|| panic!("task call {call} not answered: {:?}", driver.delivered.last()))
        .clone()
}

// A legacy `change` call may select a producer only within the way run's authority.
#[test]
fn a_change_cannot_name_an_ungranted_producer() {
    let (mut world, goal) = producer_refusal_world();
    for (number, input) in [
        (71, br#"{"words":"design the next cut","producer":7}"#.as_slice()),
        (72, br#"{"words":"close out the plan","producer":7}"#.as_slice()),
        (73, br#"{"changes":[{"words":"code","producer":2},{"words":"design","producer":7}]}"#.as_slice()),
    ] {
        let tasks = world.store.header().tasks;
        let text = producer_refusal(&mut world, &goal, number, input);
        assert_eq!(text, "Refused: executor");
        assert_eq!(world.store.header().tasks, tasks, "the refusal creates no member, even before the denied one");
        let before = world.store.applied;
        let replay = producer_refusal(&mut world, &goal, number, input);
        assert_eq!(replay, text, "settled refusal replays its words");
        assert_eq!(world.store.applied, before, "replay makes no decision");
    }
    world.close();
}

fn producer_refusal_world() -> (temper_engine_domain_world::forge_routes::World, engine::Assignment) {
    let mut defaults = reference_person_defaults();
    let mut designer = defaults.charters.iter().find(|row| row.number == 2).expect("implementer").clone();
    designer.number = 7;
    designer.name = Some(b"plan-designer".as_slice().into());
    defaults.charters = [defaults.charters.as_ref(), &[designer]].concat().into();
    let (mut world, goal) = reference_work(&mut defaults, b"goal", None);
    assert_ne!(goal.run.authority.tools.0 & jig_domain_core::ToolFamilies::JIG.control.0, 0);
    let granted = &goal.run.authority.delegation.kinds;
    assert!(granted.contains(&tasks::AuthorityExecutor::Charter(2)));
    assert!(!granted.contains(&tasks::AuthorityExecutor::Charter(7)));
    world.protocol.defer_render = true;
    (world, goal)
}

fn producer_refusal(
    world: &mut temper_engine_domain_world::forge_routes::World,
    goal: &engine::Assignment,
    number: u64,
    input: &[u8],
) -> String {
    let call = person_tool(goal, u32::try_from(number).expect("call"), b"change", input);
    settled_host_refusal(world, goal, number, b"change", call)
}

type PersonWorld = temper_engine_domain_world::forge_routes::World;

// Delivered rules and retained
// evidence stay in producer reports; scripted choices do not prove model compliance.
pub(super) fn scripted_task_read(
    world: &mut PersonWorld,
    run: &engine::Assignment,
    number: u32,
    task: u64,
    result: bool,
) -> String {
    let input = if result { format!(r#"{{"task":{task},"field":"result"}}"#) } else { format!(r#"{{"task":{task}}}"#) };
    let call = person_tool(run, number, b"read_task", input.as_bytes());
    let answer = world.scripted_call(run, u64::from(number), call.tool);
    let rendered = temper_engine_smith::answer_bounded(&answer, 4096);
    String::from_utf8(rendered.text().to_vec()).expect("rendered task read")
}

fn reference_person_settings() -> Vec<jig_domain_core::settings::Item> {
    use jig_client::contract as c;
    let limits = temper_client_tools::limits::tools();
    let mut file: serde_json::Value =
        serde_json::from_slice(temper_docs::reference::SETTINGS.as_bytes()).expect("reference settings");
    let entries = file["items"].as_array_mut().expect("items");
    entries.retain(|item| item["setting"]["kind"] != "landing-rule" && item["setting"]["kind"] != "template-goal");
    for item in entries {
        if item["setting"]["kind"] == "template" {
            item["set"]["llm"] = serde_json::Value::Null;
            item["set"]["contract"]["report"]["words"] =
                temper_engine_domain_world::forge_routes::box_limits().tasks.result_bytes.into();
        }
    }
    let items =
        temper_client_tools::jig::settings_file::decode(&serde_json::to_vec(&file).expect("settings JSON"), &limits)
            .expect("reference settings decode");
    let ask = c::Ask::ChangeSettings(c::ChangeSettings { against: 1, items, running: c::Running::Stays });
    let jig_client_protocol_wire::Ask::ChangeSettings(change) =
        jig_client_protocol_link::translate::asks::ask(&ask, &limits.settings).expect("settings wire")
    else {
        panic!("settings change")
    };
    jig_protocol_engine_clients::translate::settings::items(change.items.as_ref().into(), &[], &limits.settings)
        .expect("reference core settings")
        .into_vec()
}

fn reference_person_defaults() -> jig_domain_core::settings::Defaults {
    use jig_domain_core::settings::{Edit, Value};
    let model = crate::stock::box_model();
    let llm = jig_protocol_config::Llm {
        endpoints: Box::new([]),
        providers: Box::new([]),
        models: (Box::new([model.clone()]))
            .into_iter()
            .enumerate()
            .map(|(at, model)| jig_domain_core::settings::CatalogueModel {
                first_read: None,
                number: u32::try_from(at).expect("bounded fixture models") + 1,
                model,
                shown: None,
                description: None,
                picker: true,
                withdrawn: false,
                source: jig_domain_core::settings::ModelSource::Stock,
                estimated: false,
            })
            .collect(),
    };
    let mut defaults = temper_engine_service_stock::stock::with_models(llm.models.clone(), 10_660);
    let mut charters = defaults.charters.to_vec();
    for item in reference_person_settings() {
        match item.edit {
            Edit::Set(Value::Overlay(overlay)) => {
                let stock = defaults
                    .charters
                    .iter()
                    .find(|charter| item.setting == jig_domain_core::settings::Setting::Charter(charter.number))
                    .expect("stock charter");
                let mut charter = jig_domain_core::settings::overlaid(stock, &overlay);
                // Scripted turns use the fake worker's model and no checkout document reads.
                charter.policy.model = model.clone();
                charter.spend = defaults.charters[0].spend;
                if charter.policy.waiting == skein_lib::Duration::ZERO {
                    charter.policy.waiting = defaults.charters[0].policy.waiting;
                }
                charter.documents = Box::new([]);
                charters.retain(|old| old.number != charter.number);
                charters.push(charter);
            }
            Edit::Set(Value::Template(template)) => {
                let mut templates = defaults.templates.to_vec();
                templates.retain(|old| old.number != template.number);
                templates.push(*template);
                defaults.templates = templates.into();
            }
            other => panic!("reference task settings: {other:?}"),
        }
    }
    defaults.charters = charters.into();
    reference_person_authority(&mut defaults.rules.ceiling);
    let policy = defaults.policies.get_mut(&1).expect("policy 1");
    reference_person_authority(&mut policy.policy.ceiling);
    reference_person_authority(&mut policy.policy.roles[0].authority);
    for role in &mut policy.policy.roles {
        reference_executor_authority(&mut role.authority);
    }
    defaults
}

fn reference_person_authority(authority: &mut jig_domain_authority::Authority) {
    use jig_domain_authority::Executor;
    let recipe = temper_docs::reference::README
        .split_once("cat > reference-authority.json <<'JSON'\n")
        .expect("recipe")
        .1
        .split_once("\nJSON")
        .expect("recipe end")
        .0;
    let required: serde_json::Value = serde_json::from_str(recipe).expect("authority recipe");
    for bit in required["tools"].as_array().expect("tools") {
        authority.tools.0 |= bit.as_u64().expect("tool bit");
    }
    for bit in required["notes"].as_array().expect("notes") {
        authority.notes.0 |= u8::try_from(bit.as_u64().expect("note bit")).expect("scope");
    }
    let mut kinds = authority.delegation.kinds.to_vec();
    for kind in required["kinds"].as_array().expect("kinds") {
        let (name, number) = kind.as_object().expect("executor").iter().next().expect("executor name");
        let number = u32::try_from(number.as_u64().expect("number")).expect("executor number");
        let executor = match name.as_str() {
            "charter" => Executor::Charter(number),
            "job" => Executor::Job(number),
            "procedure" => Executor::Procedure(number),
            "role" => Executor::Role(number),
            other => panic!("recipe executor {other}"),
        };
        if !kinds.contains(&executor) {
            kinds.push(executor);
        }
    }
    authority.delegation.kinds = kinds.into();
    reference_executor_authority(authority);
    assert!(authority.delegation.kinds.contains(&Executor::Role(0)), "recipe permits asking the person");
}

fn reference_executor_authority(authority: &mut jig_domain_authority::Authority) {
    use jig_domain_authority::Executor;
    // Keep the executors these stories and their change procedures start.
    authority.delegation.kinds = authority
        .delegation
        .kinds
        .iter()
        .copied()
        .filter(|kind| {
            matches!(
                kind,
                Executor::Charter(2 | 4 | 5) | Executor::Procedure(2..=4 | 6) | Executor::Job(3) | Executor::Role(0)
            )
        })
        .collect();
}

const PERSON_WAY: &[u8] = br"
headline = 'Person choice'
start = 'goal'
[tasks.goal]
executor = { agent = 'goal' }
tracked = true
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
[tasks.build]
executor = { agent = 'implementer' }
contract = 'change'
";

fn reference_work(
    defaults: &mut jig_domain_core::settings::Defaults,
    way: &[u8],
    existing: Option<jig_domain_core::ConfiguredPolicy>,
) -> (PersonWorld, engine::Assignment) {
    use temper_engine_domain_world::{forge_routes::Until, protocol, starting};
    let goal_shape = defaults.templates.iter_mut().find(|row| row.number == 2).expect("goal shape");
    goal_shape.contract = tasks::Contract::Report { words: 384 };
    // The stock goal's full policy and parts under the reference overlays.
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    limits.journal.run_bytes = 65_536;
    let world = PersonWorld::configured_stock_limits(defaults, &crate::stock::box_model(), &limits);
    let mut world = if way == b"goal" { starting::adopted(world) } else { person_choice_method(world) };
    if let Some(policy) = existing {
        reference_existing_policy(&mut world, policy);
    }
    let mut event = protocol::hello_slots(Token::new(7), 2, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("hello")
    };
    hello.bounds = jig_test_profile::fixtures::bounds();
    hello.bounds.time = skein_lib::Duration::from_secs(28_800);
    let model = crate::stock::box_model();
    hello.bounds.endpoints =
        Box::new([EndpointBound { endpoint: model.endpoint, window: model.window, output: model.output }]);
    world.send(event);
    let mut work = starting::call(Some(way));
    work.words =
        if way == b"goal" { b"Coordinate the change".as_slice() } else { b"Coordinate a person-only choice" }.into();
    work.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: None });
    work.values.deadline = Some(engine::ways::WorkDeadline::At(skein_lib::Wall::from_nanos(1_000_000_000_000_000)));
    let (task, _, _) = starting::started(starting::start(&mut world, 201, work), way);
    world.until(Until::Assigned);
    let goal = world.assigned.last().expect("coordinator assigned").clone();
    assert_eq!(goal.task, task);
    assert_eq!(goal.charter, 5);
    (world, goal.assignment)
}

fn person_choice_method(mut world: PersonWorld) -> PersonWorld {
    use temper_engine_domain_world::starting;
    world.fake_env.limits.limits.files = world.fake_env.limits.limits.files.max(4);
    world.fake_env.limits.limits.content_bytes = world.fake_env.limits.limits.content_bytes.max(512);
    starting::method_world(
        world,
        &[
            (b".temper/ways.toml", b"offer = ['person-choice']\n"),
            (b".temper/ways/person-choice.toml", PERSON_WAY),
            (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nAsk the person when only they can decide.\n"),
            (
                b".temper/charters/implementer.md",
                b"+++\nsettings = 'implementer'\n+++\nImplement the person's choice.\n",
            ),
        ],
    )
}

fn reference_existing_policy(world: &mut PersonWorld, policy: jig_domain_core::ConfiguredPolicy) {
    use jig_domain_core::settings as s;
    let against = world.root.settings_revision();
    world.send(engine::Event::Party({
        let change = Box::new(s::Change {
            against,
            running: s::Running::Stays,
            items: Box::new([s::Item {
                setting: s::Setting::ProjectPolicy { project: 1 },
                edit: s::Edit::Set(s::Value::Policy(Box::new(policy))),
            }]),
        });
        engine::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: skein_lib::ReplyTo::new(Token::new(300)),
                    sign_in: world.signed_in.expect("owner"),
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
    world.until(temper_engine_domain_world::forge_routes::Until::Ready);
    assert!(
        world.web_replies.iter().any(|reply| matches!(
            reply,
            jig_domain_people::Reply::Outcome(jig_domain_people::Outcome::SettingsChanged { revision })
                if *revision == against + 1
        )),
        "existing project updated: {:?}",
        world.web_replies
    );
}

fn person_tool(run: &engine::Assignment, number: u32, tool: &[u8], input: &[u8]) -> engine::Call {
    let input = smith_domain_run::HostInput::attested(input.into()).expect("bounded host input");
    let temper_engine_smith::Decoded::Call(call) = temper_engine_smith::call(
        smith_domain_run::CallName { activation: run.attempt, completion: 1, position: number },
        tool,
        &input,
    )
    .expect("decoded host call") else {
        panic!("engine call")
    };
    call
}

fn settled_host_refusal(
    world: &mut PersonWorld,
    run: &engine::Assignment,
    number: u64,
    tool: &[u8],
    call: engine::Call,
) -> String {
    let before = world.call_errors.len();
    let event = world.protocol.call(Token::new(7), run.task, run.attempt, number, call);
    world.send(event);
    for _ in 0..200 {
        world.tick();
        if !world.protocol.pending_renders.is_empty() || world.call_errors.len() > before {
            break;
        }
    }
    if let Some((to, _)) = world.protocol.pending_renders.pop() {
        let answer = &world.protocol.answers.last().expect("refusal").1;
        let (body, error) =
            temper_engine_smith::answer_for_tool(answer, tool, 4096, temper_engine_smith::ForgeReadBounds::STOCK)
                .into_parts();
        assert!(error, "call is refused: {answer:?}");
        world.send(engine::Event::Worker(engine::WorkerInput::RenderedHostCall {
            to,
            answer: jig_domain_core::SettledAnswer::Host { error, body },
        }));
        world.until(temper_engine_domain_world::forge_routes::Until::Ready);
    }
    assert_eq!(world.call_errors.len(), before + 1);
    String::from_utf8(world.call_errors.last().expect("worker feedback").text.to_vec()).expect("words")
}
