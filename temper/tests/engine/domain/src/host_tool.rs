//! Scripted host calls through the root and smith's decoder and renderer
//! (temper/docs/design/testing/checks.md, 4).
use crate::direct::Driver;
use jig_domain_core as core;
use skein_lib::{Duration, ReplyTo, Token};
use temper_engine_domain::{self as engine, Delivery, Event};

enum HostReply {
    Render { to: ReplyTo, answer: smith_domain_run::HostAnswer },
    Sent { body: Box<[u8]>, error: bool },
}

const STEPS: usize = 200; // The direct world's settlement step budget.

/// Send a scripted model's host call and return the answer relayed to its run.
pub fn host_tool(
    driver: &mut Driver,
    run: &engine::Assignment,
    completion: u32,
    tool: &[u8],
    input: &[u8],
) -> (Box<[u8]>, bool) {
    let delivered = driver.delivered.len();
    driver.protocol.defer_render = true;
    let (name, event) = request(&driver.root, run, completion, tool, input, temper_engine_smith::wire::VERSION);
    driver.send(event);
    let (to, answer) = match render(driver, delivered, &name, tool, run.task) {
        HostReply::Render { to, answer } => (to, answer),
        HostReply::Sent { body, error } => return (body, error),
    };
    let (body, error) = answer.into_parts();
    driver.send(Event::Worker(engine::WorkerInput::RenderedHostCall {
        to,
        answer: core::SettledAnswer::Host { error, body },
    }));
    for _ in 0..STEPS {
        driver.advance(true);
        if let Some(reply) = relayed(driver, &name, delivered) {
            return reply;
        }
    }
    panic!("host tool answer reached the run");
}

/// Send a host tool through the world that also drives a fake forge.
pub fn forge_host_tool(
    world: &mut crate::forge_routes::World,
    run: &engine::Assignment,
    completion: u32,
    tool: &[u8],
    input: &[u8],
) -> (Box<[u8]>, bool) {
    forge_host_tool_for_contract(world, run, completion, tool, input, temper_engine_smith::wire::VERSION)
}

/// Send a host tool as declared in a kept contract.
pub fn forge_host_tool_for_contract(
    world: &mut crate::forge_routes::World,
    run: &engine::Assignment,
    completion: u32,
    tool: &[u8],
    input: &[u8],
    version: u16,
) -> (Box<[u8]>, bool) {
    let (name, event) = request(&world.root, run, completion, tool, input, version);
    let was_rendering = std::mem::replace(&mut world.protocol.host_calls, true);
    let before = world.protocol.host_replies.len();
    world.send(event);
    for _ in 0..STEPS {
        world.tick();
        if let Some((returned, error, text)) = world.protocol.host_replies.get(before) {
            assert_eq!(returned, &name, "answer to the named host call");
            world.protocol.host_calls = was_rendering;
            return (text.clone(), *error);
        }
    }
    panic!("host tool answer reached the run");
}

fn request(
    root: &engine::Domain,
    run: &engine::Assignment,
    completion: u32,
    tool: &[u8],
    input: &[u8],
    version: u16,
) -> (Box<[u8]>, Event) {
    let mut name = skein_lib::Writer::new(16);
    name.put(&run.attempt.to_be_bytes()).expect("activation");
    name.put(&completion.to_be_bytes()).expect("completion");
    name.put(&0_u32.to_be_bytes()).expect("position");
    let name = name.finish();
    let decoded = decode(root, run, completion, tool, input, version);
    let decoded = match decoded {
        temper_engine_smith::Decoded::Call(body) => engine::CallInput::Tool(body),
        temper_engine_smith::Decoded::Answered(answer) => {
            let (body, error) = answer.into_parts();
            engine::CallInput::Answered(core::SettledAnswer::Host { error, body })
        }
    };
    let event = Event::Worker(engine::WorkerInput::Call {
        channel: Token::new(7),
        call: Box::new(engine::IncomingCall {
            start_contract: false,
            run: Token::new(run.task),
            attempt: Token::new(run.attempt),
            name: name.clone(),
            tool: tool.into(),
            input: input.into(),
            writes: tool != b"settings" && !tool.starts_with(b"read_"),
            deadline: Duration::from_secs(10),
            decoded,
        }),
    });
    (name, event)
}

fn render(driver: &mut Driver, delivered: usize, name: &[u8], tool: &[u8], task: u64) -> HostReply {
    for _ in 0..STEPS {
        driver.advance(true);
        if let Some((body, error)) = relayed(driver, name, delivered) {
            return HostReply::Sent { body, error };
        }
        if !driver.protocol.pending_renders.is_empty()
            || driver.delivered.iter().any(|delivery| {
                matches!(delivery,
                    Delivery::Host(value) if direct_read(value)
                )
            })
        {
            break;
        }
    }
    if let Some((to, answer)) = read_delivery(driver) {
        HostReply::Render { to, answer }
    } else {
        let (to, rendered_name) = driver.protocol.pending_renders.pop().expect("host answer to render");
        assert_eq!(rendered_name.as_ref(), name);
        let (_, answer) = driver.protocol.answers.last().expect("typed answer");
        let maximum = driver.env.limits.call_answer_bytes.saturating_sub(u32::try_from(tool.len()).expect("tool name"));
        let answer = if let Some(ask) = driver.protocol.asks.get(&rendered_name) {
            temper_engine_smith::answer_for_decided(answer, *ask)
        } else if let Some((page, skip)) = driver.protocol.read_pages.get(&rendered_name) {
            temper_engine_smith::answer_for_page(
                answer,
                tool,
                maximum,
                temper_engine_smith::ForgeReadBounds::STOCK,
                *page,
                *skip,
            )
        } else {
            match driver.protocol.read_jobs.get(&rendered_name) {
                Some(job) => temper_engine_smith::answer_for_job(
                    answer,
                    tool,
                    maximum,
                    temper_engine_smith::ForgeReadBounds::STOCK,
                    *job,
                ),
                None => temper_engine_smith::answer_for_task(
                    answer,
                    tool,
                    maximum,
                    task,
                    temper_engine_smith::ForgeReadBounds::STOCK,
                ),
            }
        };
        HostReply::Render { to, answer }
    }
}

fn relayed(driver: &Driver, name: &[u8], delivered: usize) -> Option<(Box<[u8]>, bool)> {
    driver.delivered[delivered..].iter().rev().find_map(|delivery| {
        if let Delivery::Link {
            down:
                jig_domain_host::LinkDown::Relayed {
                    call, answer: jig_domain_host::Relayed::Answer { text, error }, ..
                },
            ..
        } = delivery
            && call.as_ref() == name
        {
            Some((text.clone(), *error))
        } else {
            None
        }
    })
}

fn decode(
    root: &engine::Domain,
    run: &engine::Assignment,
    completion: u32,
    tool: &[u8],
    bytes: &[u8],
    version: u16,
) -> temper_engine_smith::Decoded {
    let input = smith_domain_run::HostInput::attested(bytes.into()).expect("host input");
    temper_engine_smith::call_for_contract(
        version,
        smith_domain_run::CallName { activation: run.attempt, completion, position: 0 },
        tool,
        &input,
        root.models(),
        &root.catalogue(),
        &root.repository_identities(run.task, run.attempt),
    )
    .expect("valid host call")
}

fn direct_read(delivery: &engine::HostDelivery) -> bool {
    matches!(
        delivery,
        engine::HostDelivery::Settings { .. } | engine::HostDelivery::See { .. } | engine::HostDelivery::Ways { .. }
    )
}

fn read_delivery(driver: &mut Driver) -> Option<(ReplyTo, smith_domain_run::HostAnswer)> {
    let mut read_delivery = None;
    for (index, delivery) in driver.delivered.iter().enumerate() {
        if let Delivery::Host(delivery) = delivery
            && direct_read(delivery)
        {
            read_delivery = Some(index);
            break;
        }
    }
    if let Some(index) = read_delivery {
        let Delivery::Host(delivery) = driver.delivered.remove(index) else { panic!("direct read delivery") };
        if let engine::HostDelivery::Ways { to, from, room, answer } = *delivery {
            return Some((to, temper_engine_smith::ways_answer(&answer, from, room)));
        }
        if let engine::HostDelivery::See { to, line, from, page, answer } = *delivery {
            return Some((
                to,
                temper_engine_smith::see_answer(
                    &line,
                    from,
                    page.as_ref(),
                    &answer,
                    &driver.root.catalogue(),
                    driver.env.limits.call_answer_bytes.saturating_sub(3),
                    temper_engine_smith::ForgeReadBounds::STOCK,
                ),
            ));
        }
        let engine::HostDelivery::Settings {
            to,
            answer,
            repositories,
            people,
            forge_people,
            offer,
            application,
            from,
            requested,
        } = *delivery
        else {
            panic!("settings read")
        };
        Some((
            to,
            temper_engine_smith::settings_repository_answer(
                &answer,
                from,
                requested,
                &driver.root.catalogue(),
                application.as_ref(),
                &repositories,
                &people,
                &forge_people,
                &offer,
                driver.env.limits.call_answer_bytes.saturating_sub(8),
            ),
        ))
    } else {
        None
    }
}
