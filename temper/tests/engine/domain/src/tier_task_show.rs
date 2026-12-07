//! Drive ctl in the engine world with real task and family reads.
use crate::forge_routes::World;
use crate::forge_routes::{Gate, StoryLimits};
use crate::tier_runs as tiers;
use jig_client::{self as client, contract as c};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_domain_core::{documents::Document, reads};
use jig_protocol_engine_clients::translate::{objects, owner};
use skein_lib::{Env, List, Queue, ReplyTo, Token, Wall, Writer};
use temper_client_tools::{jig::call::Parsed, root};
use temper_engine_domain as engine;

/// Keep the baseline's projection at 128 bytes without changing other tier stories.
#[must_use]
pub fn world() -> World {
    let mut documents = jig_protocol_config_fixtures::small().core.documents;
    documents.text_bytes = 128;
    let options = StoryLimits {
        scripted_ways: true,
        forge_charter: Some(2),
        tier: Some(tiers::Tier::default()),
        tasks: Some(12),
        spec_bytes: Some(4096),
        ..StoryLimits::default()
    };
    let mut world = World::configured_limits(true, true, false, 1000, Gate::default(), Some(documents), options);
    // The slow tier, not a review gate, judges this change.
    let way = b"headline = 'Change'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\ngates = []\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
    for (path, words) in [
        (b".temper/ways.toml".as_slice(), b"offer = ['change']\n".as_slice()),
        (b".temper/ways/change.toml", way),
        (
            b".temper/charters/implementer.md",
            b"+++\nsettings = 'implementer'\n+++\nComplete the task within its authority.\n",
        ),
    ] {
        skein_fake_forge_domain::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", path, words, 7)
            .expect("publish a way file");
    }
    world.adopt();
    world
}

/// Start a change in the standing role's granted way, keeping the role as requester.
pub fn start_change(world: &mut World, words: &[u8]) -> (u64, engine::CallAnswer) {
    use jig_domain_contract::ops::{Act, Actor, Batch, Op};
    use jig_domain_people as people;
    let worker = Token::new(7);
    let mut hello = crate::protocol::hello_slots(worker, 2, Box::new([]));
    if let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut hello
    {
        hello.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    }
    world.send(hello);
    let role = world.chat(1, b"Triage this project.\n\nWays: change\n");
    let Some(Op::Create { batch: Batch::People(mut batch) }) = role.ops.into_boxed().into_iter().next() else {
        panic!("one scripted agent")
    };
    batch[0].flags = people::Flags { ended_by: people::EndedBy::Standing, listed: true, ..people::Flags::PLAIN };
    batch[0].label = 3;
    batch[0].budget = people::Budget::Named;
    batch[0].authority.spend = 400;
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(92)),
                sign_in: world.signed_in.expect("owner"),
                key: [92; 16],
            },
            role.scope,
            Op::Create { batch: Batch::People(batch) },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    tiers::until(world, tiers::LANDING_TICKS, "standing role assigned", |world| !world.assigned.is_empty());
    let role = world.assigned[0].clone();
    tiers::until(world, tiers::RUN_TICKS, "baseline judged", |world| tiers::tier(world).record.sequence == 1);
    let call = engine::ChangeCall::words(words.into(), None);
    let answer = world.scripted_call(
        &role,
        93,
        engine::Tool::Start {
            batch: Box::new([engine::StartCall { wake_mark: false, call, advisor: None, agree: None }]),
        },
    );
    assert!(matches!(answer, engine::CallAnswer::Delegated(_)), "change start: {answer:?} {:?}", world.call_errors);
    (role.task, answer)
}

/// Read a tier task through ctl and require its complete execution words in asked.
pub fn assert_words(world: &mut World, task: u64, expected: &str) {
    world.signed_in = None;
    world.sign_in();
    let printed = show(world, task);
    assert_eq!(printed.status, 0);
    let text = std::str::from_utf8(&printed.stdout).expect("ctl text");
    assert!(text.contains(&format!("asked: {expected}")), "missing full execution identity: {text}");
}

/// Submit ordinary task show through the tools root and real task document read.
pub fn show(world: &mut World, task: u64) -> temper_client_tools::jig::Printed {
    show_format(world, task, false, false)
}

/// Read the same bounded task document as JSON through the tools root.
pub fn show_json(world: &mut World, task: u64) -> temper_client_tools::jig::Printed {
    show_format(world, task, true, false)
}

/// Read the forge panel and its task through ctl's change command.
pub fn show_change(world: &mut World, task: u64) -> temper_client_tools::jig::Printed {
    show_format(world, task, false, true)
}

/// Read the project's first waits page through ctl.
pub fn show_project_waits(world: &mut World, project: u32) -> temper_client_tools::jig::Printed {
    print(world, &[b"waits", b"--project", project.to_string().as_bytes()], false)
}

fn show_format(world: &mut World, task: u64, json_output: bool, change: bool) -> temper_client_tools::jig::Printed {
    print(world, &[if change { b"change" } else { b"task" }, b"show", task.to_string().as_bytes()], json_output)
}

/// Print a read-only ctl invocation against the world as its selected party.
pub fn print(world: &mut World, argv: &[&[u8]], json_output: bool) -> temper_client_tools::jig::Printed {
    call(world, argv, json_output, |_, _, _| panic!("a read-only call cannot send an act"))
}

/// Bridge ctl's sent ask to the story's engine entrance, alongside the real reads.
pub fn call(
    world: &mut World,
    argv: &[&[u8]],
    json_output: bool,
    mut act: impl FnMut(&mut World, &c::Ask, skein_lib::RequestKey) -> c::Answer,
) -> temper_client_tools::jig::Printed {
    let env = Env {
        limits: root::Limits::new(temper_client_tools::limits::client(), temper_client_tools::limits::tools()),
        now: world.env.now,
        wall: world.env.wall,
    };
    let mut root = root::Root::unlinked(&env.limits, crate::tier_runs::SEED).expect("ctl limits");
    let mut out = Queue::uncapped();
    for event in [
        client::Event::StartUnlinked { kept: List::with_capacity(0) },
        client::Event::SignIn { with: client::With::Transport },
        client::Event::Up { up: client::Up::Served { served: true } },
    ] {
        root::step(&mut root, &env, root::Event::Client { event }, &mut out);
    }
    let c::ReadResult::Value(c::ReadValue::Me(me)) = answer(world, reads::Read::Frame) else { panic!("me") };
    root::step(
        &mut root,
        &env,
        root::Event::Client {
            event: client::Event::Up {
                up: client::Up::Watched {
                    watch: skein_lib::Token::new(0),
                    event: c::WatchEvent::Delivered(c::Delivery::Me(me)),
                },
            },
        },
        &mut out,
    );
    let Parsed::Call { call, json } = temper_client_tools::table::parse(argv).expect("ctl arguments") else {
        panic!("call")
    };
    root::step(
        &mut root,
        &env,
        root::Event::Call { number: 1, call, json: json_output || json, value: None },
        &mut out,
    );
    // Each supplemental chunk consumes at least one source byte within ctl's text bound.
    for _ in 0..env.limits.tools.text {
        let request = out.pop().expect("ctl requests until printed");
        if let root::Request::Printed { printed, .. } = request {
            return printed;
        }
        let event = match request {
            root::Request::Unlinked {
                request:
                    client::UnlinkedRequest::Down {
                        down: client::Down::Send { attempt, key, request: client::Ask::Jig(ask), value: None },
                    },
            } => client::Event::Up {
                up: client::Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    answer: Some(client::Answered::Jig(act(world, &ask, key))),
                    why: None,
                },
            },
            request => {
                let Some(event) = response(world, request) else { continue };
                event
            }
        };
        root::step(&mut root, &env, root::Event::Client { event }, &mut out);
    }
    panic!("ctl call did not finish: {argv:?}");
}

fn source_read(what: &c::Read) -> reads::Read {
    match what {
        c::Read::Task { task } => reads::Read::Task { task: *task },
        c::Read::Question { task, message } => reads::Read::Question { task: *task, message: *message },
        c::Read::TaskText { task, field: c::TaskTextField::Specification, from } => {
            reads::Read::TaskText { task: *task, field: reads::TaskTextField::Specification, from: *from }
        }
        c::Read::Settings
        | c::Read::Setting(_)
        | c::Read::Revision(_)
        | c::Read::Revisions(_)
        | c::Read::Tasks { .. }
        | c::Read::Waits { .. }
        | c::Read::Processes { .. }
        | c::Read::Output { .. }
        | c::Read::Me
        | c::Read::Turn { .. }
        | c::Read::TaskText { .. }
        | c::Read::Proposal { .. }
        | c::Read::Escalation { .. }
        | c::Read::Words { .. }
        | c::Read::PersonTask { .. }
        | c::Read::Result { .. }
        | c::Read::Ended { .. }
        | c::Read::History { .. }
        | c::Read::Timeline { .. }
        | c::Read::Activity { .. }
        | c::Read::ActivityBeside { .. }
        | c::Read::Inbox { .. }
        | c::Read::Spend { .. }
        | c::Read::Project { .. }
        | c::Read::Notes { .. }
        | c::Read::Deployment => panic!("unexpected supplemental read: {what:?}"),
    }
}

fn answer(world: &mut World, read: reads::Read) -> c::ReadResult {
    let answer = world.party_read(read);
    if answer == reads::Answer::None(reads::Why::Unknown) {
        return c::ReadResult::None(c::ReadNone::Unknown);
    }
    if let reads::Answer::TaskText(page) = answer {
        return c::ReadResult::Value(c::ReadValue::TaskText(Box::new(c::TaskText {
            task: page.task,
            field: c::TaskTextField::Specification,
            from: page.from,
            total: page.total,
            next: page.next,
            text: c::Text::new(page.bytes, world.env.limits.documents.text_bytes).expect("bounded chunk"),
        })));
    }
    let models: Box<[_]> = world
        .root
        .models()
        .iter()
        .map(|model| jig_protocol_engine_clients::Model {
            new_until: None,
            number: 1,
            source: jig_domain_core::settings::ModelSource::Stock,
            estimated: false,
            effort: model.default_effort().map(skein_lib::bytes::copy_of),
            shown: None,
            picker: true,
            name: model.name.clone(),
            provider: None,
            window: model.window,
            output: model.output,
            efforts: model.efforts.clone(),
            description: None,
            prices: jig_protocol_engine_clients::Prices {
                input: model.input_price,
                cached: model.cached_price,
                cache_write: model.cache_write_price,
                output: model.output_price,
                unit: model.price_unit,
            },
            speeds: Box::default(),
            speed: None,
        })
        .collect();
    let wire = if let reads::Answer::Document(document) = &answer
        && let Document::Frame(frame) = document.as_ref()
    {
        owner::frame(frame, Wall::from_nanos(u64::MAX), &models, &w::CEILINGS).map(w::ReadValue::Me)
    } else {
        objects::document(&answer, &models, &jig_protocol_engine_clients::Private::none(), &w::CEILINGS)
    }
    .unwrap_or_else(|problem| panic!("engine projection: {problem:?}, {answer:?}"));
    let mut bytes = Writer::new(
        usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("document fits"),
    );
    wire.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("measured document");
    c::ReadResult::Value(client_value(world, &bytes.finish()))
}

fn client_value(world: &World, bytes: &[u8]) -> c::ReadValue {
    let mut preset = temper_client_tools::limits::client().client;
    preset.domain.text = preset.domain.text.min(world.env.limits.documents.text_bytes);
    let limits = jig_client_protocol_link::Limits::new(preset.domain, preset.exchanges).expect("client limits");
    jig_client_protocol_link::translate::reads::value(bytes, &limits).expect("client translation")
}

// Let the engine client component convert queries and their pages and cursors.
fn query_answer(world: &mut World, read: &c::Read) -> c::ReadResult {
    use jig_protocol_engine_clients as engine;
    use skein_lib::{Reader, Secret, Token};

    let env = Env { now: world.env.now, wall: world.env.wall, limits: jig_engine_clients_kit::fixtures::limits() };
    let mut out = Queue::uncapped();
    let mut component = engine::Component::new(jig_engine_clients_kit::fixtures::settings(), &env, &mut out)
        .expect("engine client component");
    out.clear();
    let limits = &env.limits.wire;
    let record = jig_client_protocol_link::translate::reads::read(read).encode(limits).expect("wire read");
    let owned = w::Owned { owner: w::Owner::Jig, version: w::VERSION, record };
    let sign_in = world.signed_in.expect("owner session");
    let credential = [sign_in.to_be_bytes().as_slice(), &[7; 32]].concat();
    let exchange = Token::new(1);
    component.down(
        &env,
        engine::Event::Transport(engine::FromTransport::Exchange {
            exchange,
            credential: Some(Secret::new(credential.clone().into_boxed_slice())),
            via: engine::Via::Listener,
            source: None,
            browser: false,
            message: engine::Message::Read(owned.encode(limits).expect("owned read")),
        }),
        &mut out,
    );
    let Some(engine::Request::Secrets(engine::SecretsRequest::Get { owner })) = out.pop() else {
        panic!("query credential lookup")
    };
    assert_eq!(owner, engine::SecretOwner::SignIn(sign_in));
    component.down(
        &env,
        engine::Event::Secrets(engine::SecretsAnswer::Got {
            owner,
            value: Some(engine::Kept {
                digest: Secret::new(Box::new(skein_lib::sha256::digest(&credential))),
                expires: Wall::from_nanos(u64::MAX),
            }),
        }),
        &mut out,
    );
    assert!(component.up(&env, &mut out));
    let Some(engine::Request::Party(request)) = out.pop() else { panic!("engine query read") };
    let jig_domain_core::engine::party::In::Read { reader: reads::Reader::Party { reply, sign_in: reader }, read } =
        *request
    else {
        panic!("party read")
    };
    assert_eq!(reader, sign_in);
    assert!(matches!(
        read,
        reads::Read::Waits { .. }
            | reads::Read::Tasks { .. }
            | reads::Read::Processes { .. }
            | reads::Read::Output { .. }
    ));
    let answer = world.party_read(read);
    component.down(&env, engine::Event::Read { reply, answer }, &mut out);
    assert!(component.up(&env, &mut out));
    let Some(engine::Request::Transport(engine::ToTransport::Reply {
        exchange: answered,
        reply: engine::Reply::Record(bytes),
    })) = out.pop()
    else {
        panic!("engine query reply: {out:?}")
    };
    assert_eq!(answered, exchange);
    match w::ReadAnswer::decode(limits, &mut Reader::new(&bytes)).expect("wire answer") {
        w::ReadAnswer::Value(answer) => c::ReadResult::Value(client_value(world, &answer.record)),
        w::ReadAnswer::None(answer) => {
            c::ReadResult::None(jig_client_protocol_link::translate::reads::none(&answer.value))
        }
        w::ReadAnswer::NotServed(answer) => panic!("query not served: {answer:?}"),
    }
}

fn response(world: &mut World, request: root::Request) -> Option<client::Event> {
    Some(match request {
        root::Request::Unlinked {
            request:
                client::UnlinkedRequest::Down {
                    down: client::Down::Open { watch, subject: client::Watchable::Family { record, .. }, .. },
                },
        } => panel(world, watch, &record),
        root::Request::Unlinked {
            request:
                client::UnlinkedRequest::Down { down: client::Down::Read { read, what: client::Readable::Jig(what) } },
        } => {
            let result = match &what {
                c::Read::Waits { .. } | c::Read::Tasks { .. } | c::Read::Processes { .. } | c::Read::Output { .. } => {
                    query_answer(world, &what)
                }
                _ => answer(world, source_read(&what)),
            };
            client::Event::Up { up: client::Up::ReadDone { read, result: client::Readout::Jig(result) } }
        }

        root::Request::Unlinked {
            request:
                client::UnlinkedRequest::Down {
                    down: client::Down::Read { read, what: client::Readable::Family { scope, record, .. } },
                },
        } => client::Event::Up { up: client::Up::ReadDone { read, result: forge_details(world, scope, &record) } },

        root::Request::Client { .. }
        | root::Request::Unlinked { .. }
        | root::Request::Ready
        | root::Request::Record { .. }
        | root::Request::Kept { .. }
        | root::Request::WaitingForWays { .. }
        | root::Request::Progress { .. }
        | root::Request::Printed { .. }
        | root::Request::Fact { .. } => return None,
    })
}

fn forge_details(world: &mut World, scope: c::Scope, record: &client::Family) -> client::Readout {
    use temper_client_protocol_wire::{self as wire, v1 as w};
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    let c::Scope::Project(project) = scope else { panic!("task details project") };
    let reading = wire::decode_reading(&record.bytes, &w::CEILINGS).expect("task details read");
    let answer = match reading.read {
        w::Read::Copy(details) => temper_engine_domain::ForgeReadAnswer::Copy(world.party_copy(project, details.task)),
        w::Read::TaskDetails(details) => world.party_task_details(project, details.task),
        w::Read::Finding(details) => {
            let before = world.finding_reads.len();
            world.send(temper_engine_domain::Event::Party(temper_engine_domain::PartyInput::ForgeRead {
                reply: ReplyTo::new(skein_lib::Token::new(0x4e34)),
                sign_in: world.signed_in.expect("reader session"),
                scope: jig_domain_core::people::ApplicationScope::Project(project),
                query: temper_engine_domain::ForgeRead::Finding { project: details.project, number: details.number },
            }));
            world.oracle_settle();
            assert_eq!(world.finding_reads.len(), before + 1, "one finding read");
            temper_engine_domain::ForgeReadAnswer::Finding(world.finding_reads.pop().expect("finding read"))
        }
        read => panic!("unexpected forge details read: {read:?}"),
    };
    client::Readout::Family {
        family: wire::FORGE,
        record: temper_engine_service_vocabulary::family::forge_read(answer, b"", &w::CEILINGS),
    }
}

/// Exercise ctl's wire decoding and both renderers with the retained hold account.
pub fn assert_hold_words(world: &mut World, task: u64, expected: &str) {
    for (json, change) in [(false, false), (true, false), (false, true), (true, true)] {
        let printed = show_format(world, task, json, change);
        let registered = world
            .store
            .rows
            .contains_key(&temper_engine_domain::Key::Forge(temper_engine_domain_forge::Key::ChangeHot(task)));
        assert_eq!(printed.status, if change && !registered { 2 } else { 0 });
        let bytes = [printed.stdout.as_ref(), printed.stderr.as_ref()].concat();
        let text = std::str::from_utf8(&bytes).expect("ctl output");
        assert!(text.contains(expected), "incomplete hold account: {text}");
    }
}

fn panel(world: &mut World, watch: skein_lib::Token, record: &client::Family) -> client::Event {
    use temper_client_protocol_wire as wire;
    let watching = wire::decode_watching(&record.bytes, &wire::v1::CEILINGS).expect("change watch");
    let wire::v1::Watch::Change(subject) = watching.watch else { panic!("change") };
    if !world
        .store
        .rows
        .contains_key(&temper_engine_domain::Key::Forge(temper_engine_domain_forge::Key::ChangeHot(subject.task)))
    {
        return client::Event::Up { up: client::Up::WatchEnded { watch, end: c::WatchEnd::Unknown } };
    }
    let engine_watch = skein_lib::Token::new(world.env.now.as_nanos());
    world.send(temper_engine_domain::Event::Party(temper_engine_domain::PartyInput::Watch {
        watcher: engine_watch,
        sign_in: world.signed_in.expect("owner"),
        subject: jig_domain_core::documents::Watched::Application {
            scope: jig_domain_people::ApplicationScope::Project(1),
            connector: world.forge_connector(),
            subject: skein_lib::Token::new(subject.task),
        },
        window: jig_domain_core::documents::Window { rows: 0, after: None },
    }));
    for _ in 0..40 {
        world.tick();
        if let Some(index) = world.panels.iter().position(|(token, _)| *token == engine_watch) {
            let panel = world.panels.remove(index).1;
            let bytes = temper_engine_service_vocabulary::family::panel(
                panel,
                &temper_engine_service_vocabulary::forges::Forges::with_capacity(0),
                &wire::v1::CEILINGS,
            )
            .expect("panel fits");
            world.send(temper_engine_domain::Event::Party(temper_engine_domain::PartyInput::Unwatch {
                watcher: engine_watch,
            }));
            return client::Event::Up {
                up: client::Up::FamilyDelivered {
                    watch,
                    record: client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
                    digest: [0; 32],
                },
            };
        }
    }
    panic!("change panel not delivered");
}
