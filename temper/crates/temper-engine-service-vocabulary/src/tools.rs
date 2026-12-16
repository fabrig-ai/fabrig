//! Stateless host tools and fenced results (protocol/llm.md, 4 and 5).
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::tasks;
use jig_domain_host as host;
use skein_lib::{ReplyTo, Token, Writer};
use smith_domain_run as run;
use temper_engine_domain as engine;
use temper_engine_smith::{Decoded, ForgeReadBounds, Problem};

mod jig;
mod result_reason;

/// Decode one worker call using the configured model and repository names.
#[must_use]
pub fn decode_configured(
    up: host::LinkUp,
    models: &[engine::Model],
    catalogue: &[core::settings::CatalogueModel],
    repositories: &[engine::RepositoryIdentity],
    limits: &engine::Limits,
    reply_bound: Option<u32>,
) -> engine::IncomingCall {
    let host::LinkUp::Call { run, attempt, contract, call: name, tool, writes, input, deadline } = up else {
        unreachable!("only calls reach the tools decoder")
    };
    let answer_bytes = limits.call_answer_bytes;
    let decoded = if skein_lib::length::len_u64(name.len()) > limits.fleet.call_name_bytes {
        // The engine answers this from the envelope; do not read the name or input.
        engine::CallInput::Answered(core::SettledAnswer::Host { error: true, body: Box::new([]) })
    } else {
        match decode(attempt, contract, (&name, &tool, &input), models, catalogue, repositories) {
            Ok(Decoded::Call(body)) => typed(body, limits, reply_bound),
            Ok(Decoded::Answered(answer)) => {
                let (body, error) = answer.into_parts();
                engine::CallInput::Answered(bounded_answer(&tool, answer_bytes, body, error))
            }
            Err(problem) => {
                let body = invalid(problem);
                engine::CallInput::Answered(bounded_answer(&tool, answer_bytes, body, true))
            }
        }
    };
    engine::IncomingCall {
        run,
        attempt,
        name,
        tool,
        input,
        writes,
        deadline,
        decoded,
        start_contract: contract >= temper_engine_smith::wire::START_VERSION,
    }
}

/// Translate a versioned tool already decoded to its typed input (also the
/// domain world's protocol stand's entrance).
#[must_use]
pub fn typed(body: engine::Call, limits: &engine::Limits, reply_bound: Option<u32>) -> engine::CallInput {
    let task_room = if let engine::Tool::ReadTask { .. } | engine::Tool::ReadModels { .. } = &body.tool {
        let room = temper_engine_domain_limits::task_read_room(limits, reply_bound);
        if let engine::Tool::ReadModels { .. } = &body.tool {
            // The core counts the tool name beside the rendered answer.
            let core_body = limits
                .call_answer_bytes
                .saturating_sub(u32::try_from(b"read_models".len()).expect("fixed tool name fits u32"));
            room.min(core_body).min(u32::try_from(run::HostAnswer::CAPACITY).expect("host answer capacity fits u32"))
        } else {
            room
        }
    } else {
        0
    };
    let body = temper_engine_domain_translate::checked_call(body, &limits.tasks, &limits.notes);
    jig::call(body, task_room)
}

fn decode(
    attempt: Token,
    contract: u16,
    (name, tool, input): (&[u8], &[u8], &[u8]),
    models: &[engine::Model],
    catalogue: &[core::settings::CatalogueModel],
    repositories: &[engine::RepositoryIdentity],
) -> Result<Decoded, Problem> {
    let Some(name) = jig_protocol_charter::call_key(name, attempt.raw()) else {
        return Err(Problem::Malformed);
    };
    if input.len() > run::HostInput::CAPACITY {
        return Err(Problem::TooLarge);
    }
    let Some(input) = run::HostInput::attested(skein_lib::bytes::copy_of(input)) else {
        return Err(Problem::Malformed);
    };
    let name = run::CallName { activation: name.activation, completion: name.completion, position: name.position };
    temper_engine_smith::call_for_contract(contract, name, tool, &input, models, catalogue, repositories)
}

/// Render one `read_ways` page for the waiting host call.
#[must_use]
pub fn render_ways(to: ReplyTo, answer: &engine::WaysAnswer, from: u32, room: u32) -> engine::Event {
    rendered(to, temper_engine_smith::ways_answer(answer, from, room))
}

/// Keep a protocol answer within the same bound as a rendered call terminal.
#[must_use]
pub fn bounded_answer(tool: &[u8], answer_bytes: u32, body: Box<[u8]>, error: bool) -> core::SettledAnswer {
    let bytes = skein_lib::length::len_u64(tool.len()).saturating_add(skein_lib::length::len_u64(body.len()));
    if tool.is_empty() || bytes > u64::from(answer_bytes) {
        core::SettledAnswer::Host { error: true, body: b"invalid call".as_slice().into() }
    } else {
        core::SettledAnswer::Host { error, body }
    }
}

/// Translate an internally authorized whole settings note into a proposal call.
#[must_use]
pub fn settings_note(
    to: ReplyTo,
    call: engine::Call,
    body: &[u8],
    models: &[core::settings::CatalogueModel],
) -> engine::Event {
    match temper_engine_smith::settings_note(call, body, models) {
        Ok(Decoded::Call(body)) => engine::Event::Worker(engine::WorkerInput::DecodedSettingsNote { to, body }),
        Ok(Decoded::Answered(answer)) => rendered(to, answer),
        Err(problem) => engine::Event::Worker(engine::WorkerInput::RenderedHostCall {
            to,
            answer: core::SettledAnswer::Host { error: true, body: invalid(problem) },
        }),
    }
}
fn invalid(problem: Problem) -> Box<[u8]> {
    let (body, member): (&[u8], Option<&[u8]>) = match problem {
        Problem::ActMember { tool, member } => {
            let mut writer = Writer::new(tool.len().saturating_add(member.len()).saturating_add(b": member ".len()).saturating_add(b" does not belong to this act".len()));
            writer.put(tool).expect("measured tool");
            writer.put(b": member ").expect("measured separator");
            writer.put(&member).expect("measured member");
            writer.put(b" does not belong to this act").expect("measured refusal");
            return writer.finish();
        }
        Problem::Malformed => (b"malformed host call", None),
        Problem::TooLarge => (b"host call too large", None),
        Problem::Missing(member) => (b"host call member missing", Some(member)),
        Problem::Needs { kind, member } => {
            let separator = b" needs ";
            let guidance = b"; read the inventory and name what it lists";
            let mut writer = Writer::new(
                kind.len()
                    .checked_add(separator.len())
                    .expect("fixed error separator")
                    .checked_add(member.len())
                    .expect("static error member")
                    .checked_add(guidance.len())
                    .expect("fixed error guidance"),
            );
            writer.put(kind).expect("static setting kind");
            writer.put(separator).expect("measured separator");
            writer.put(member).expect("static member name");
            writer.put(guidance).expect("measured guidance");
            return writer.finish();
        }
        Problem::Type(member) => (b"host call member of wrong type", Some(member)),
        Problem::Range(b"full commit identifier") => (
            b"expected a full commit identifier (40 or 64 lowercase hexadecimal digits); use the full head from the review brief",
            None,
        ),
        Problem::Range(member) => (b"host call out of range", Some(member)),
        Problem::Beside(member) => {
            (b"host call member belongs in each change, not beside changes", Some(member))
        }
        Problem::BesideStart(member) => (b"host call member belongs in each start, not beside batch", Some(member)),
        Problem::QuestionRoute => (b"questions always go up; host call member refused", Some(b"questions")),
        Problem::UnknownTool => (b"unknown tool", None),
        Problem::Unasked(_) => (b"host call answer of an unasked kind", None),
    };
    match member {
        None => body.into(),
        Some(member) => {
            let mut writer = Writer::new(
                body.len()
                    .checked_add(2)
                    .expect("fixed error separator")
                    .checked_add(member.len())
                    .expect("static error member"),
            );
            writer.put(body).expect("measured error");
            writer.put(b": ").expect("measured separator");
            writer.put(member).expect("static member name");
            writer.finish()
        }
    }
}
/// Render a typed answer as the component's bounded host-call terminal.
#[must_use]
pub fn render(
    to: ReplyTo,
    answer: &engine::CallAnswer,
    tool: &[u8],
    max_bytes: u32,
    forge: ForgeReadBounds,
) -> engine::Event {
    rendered(to, temper_engine_smith::answer_for_tool(answer, tool, max_bytes, forge))
}
/// Choose forge rendering by the decoded read, including its page and job pin.
#[must_use]
pub fn render_read(
    to: ReplyTo,
    answer: &engine::CallAnswer,
    read: &skein_forge::api::Read,
    max_bytes: u32,
    forge: ForgeReadBounds,
) -> engine::Event {
    rendered(to, temper_engine_smith::answer_for_read(answer, read, max_bytes, forge))
}
/// Render within the core body and receiving agent allowances, preserving the
/// proposing task's identity. `max_bytes` excludes the settled call's tool name.
#[must_use]
#[expect(clippy::too_many_arguments, reason = "host rendering carries the asked job beside both answer bounds")]
pub fn render_for_task(
    to: ReplyTo,
    answer: &engine::CallAnswer,
    tool: &[u8],
    max_bytes: u32,
    task: u64,
    receiving_bytes: u32,
    forge: ForgeReadBounds,
    job: Option<skein_forge::api::JobAttempt>,
) -> engine::Event {
    render_for_task_page(to, answer, tool, max_bytes, task, receiving_bytes, forge, job, None, engine::AskHow::None)
}
#[must_use]
#[expect(clippy::too_many_arguments, reason = "host rendering carries the asked job beside both answer bounds")]
pub fn render_for_task_page(
    to: ReplyTo,
    answer: &engine::CallAnswer,
    tool: &[u8],
    max_bytes: u32,
    task: u64,
    receiving_bytes: u32,
    forge: ForgeReadBounds,
    job: Option<skein_forge::api::JobAttempt>,
    page: Option<(u32, u32)>,
    ask: engine::AskHow,
) -> engine::Event {
    let max_bytes = max_bytes.min(receiving_bytes);
    if let Some((page, skip)) = page {
        return rendered(to, temper_engine_smith::answer_for_page(answer, tool, max_bytes, forge, page, skip));
    }
    if let Some(job) = job {
        return rendered(to, temper_engine_smith::answer_for_job(answer, tool, max_bytes, forge, job));
    }
    if let engine::CallAnswer::Decided { .. } = answer {
        return rendered(to, temper_engine_smith::answer_for_decided(answer, ask));
    }
    if let engine::CallAnswer::Proposed { .. } = answer {
        rendered(to, temper_engine_smith::answer_for_task(answer, tool, max_bytes, task, forge))
    } else {
        render(to, answer, tool, max_bytes, forge)
    }
}
fn rendered(to: ReplyTo, answer: smith_domain_run::HostAnswer) -> engine::Event {
    let (body, error) = answer.into_parts();
    engine::Event::Worker(engine::WorkerInput::RenderedHostCall {
        to,
        answer: core::SettledAnswer::Host { error, body },
    })
}
/// Read an answer as it arrives, including temper's view of its parts and review state.
#[must_use]
pub fn answer(domain: &engine::Domain, up: host::LinkUp, parts: engine::Parts) -> engine::Link {
    use core::engine::host::Answer;
    #[expect(clippy::wildcard_enum_match_arm, reason = "other link records are not answers")]
    let (run, attempt, answer) = match up {
        host::LinkUp::Answer { run, attempt, answer } => (run, attempt, Answer::Run(Box::new(answer))),
        host::LinkUp::JobAnswer { run, attempt, answer } => (run, attempt, Answer::Job(Box::new(answer))),
        up => return engine::Link::Up { up, parts },
    };
    let mut link = domain.decode_answer(run, attempt, answer, parts);
    if let engine::Link::Ended { ended, parts } = &mut link
        && !ended.invalid
        && let Answer::Run(answer) = &ended.answer
        && let host::Ending::Ended { outcome, .. } = &answer.ending
    {
        let change = match domain.change_resource(run.raw(), attempt.raw(), parts) {
            Some((connector, kind, resource)) => {
                Some(temper_engine_smith::ChangeResource { connector, kind, resource })
            }
            None => None,
        };
        ended.end = Some(result(outcome, change));
    }
    link
}

/// Decode a finished run's declared outcome into its task end.
#[must_use]
pub fn result(outcome: &[u8], change: Option<temper_engine_smith::ChangeResource>) -> tasks::End {
    let outcome = match smith_protocol_translate::decode_declared(outcome, &smith_charter::CEILINGS) {
        Ok(outcome) => outcome,
        Err(error) => return result_reason::decode(error),
    };
    let spent = run::Spend {
        turns: 0,
        input: None,
        output: None,
        cache_read: None,
        cache_write: None,
        reasoning: None,
        units: 0,
    };
    match temper_engine_smith::result(run::Answer::Accepted { outcome, spent, turns: 0 }, change) {
        Ok(terminal) => terminal.end,
        Err(problem) => result_reason::translate(problem),
    }
}

/// The hub carries a settled workspace delivery as host text.
#[must_use]
pub fn settled(answer: core::SettledAnswer) -> host::Relayed {
    match answer {
        core::SettledAnswer::Host { error, body } => host::Relayed::Answer { error, text: body },
        core::SettledAnswer::Delivery { outcome, evidence } => {
            let (label, error): (&[u8], bool) = match outcome {
                core::DeliveryOutcome::Delivered => (b"delivered", false),
                core::DeliveryOutcome::Nothing => (b"nothing to deliver", false),
                core::DeliveryOutcome::Stale => (b"stale delivery", true),
                core::DeliveryOutcome::Refused => (b"delivery refused", true),
                core::DeliveryOutcome::Invalid => (b"invalid delivery", true),
                core::DeliveryOutcome::Failed => (b"delivery failed", true),
            };
            let bytes = label.len().checked_add(2).expect("bounded delivery label");
            let bytes = bytes.checked_add(evidence.len()).expect("bounded delivery text");
            let mut writer = Writer::new(bytes);
            writer.put(label).expect("measured delivery label");
            writer.put(b": ").expect("measured separator");
            writer.put(&evidence).expect("measured evidence");
            let Some(answer) = run::HostAnswer::new(writer.finish(), error) else {
                return host::Relayed::Answer { error: true, text: b"delivery answer too large".as_slice().into() };
            };
            let (text, error) = answer.into_parts();
            host::Relayed::Answer { error, text }
        }
    }
}

/// Translate the typed host output to exactly the notification sent on the link.
///
/// # Errors
/// Returns an output that still needs a protocol component to act on it.
pub fn send_host(
    delivery: Box<engine::HostDelivery>,
    message_bytes: usize,
) -> Result<(Token, host::LinkDown), Box<engine::HostDelivery>> {
    match *delivery {
        engine::HostDelivery::Message { channel, run, attempt, word } => {
            Ok((channel, temper_engine_domain_translate::message(run, attempt, &word, message_bytes)))
        }
        engine::HostDelivery::Answer { channel, task, attempt, name, call } => Ok((
            channel,
            host::LinkDown::Relayed {
                run: Token::new(task),
                attempt: Token::new(attempt),
                call: name,
                answer: settled(call.answer),
            },
        )),
        engine::HostDelivery::Asked { .. }
        | engine::HostDelivery::Render { .. }
        | engine::HostDelivery::See { .. }
        | engine::HostDelivery::Ways { .. }
        | engine::HostDelivery::FileAskRefused { .. }
        | engine::HostDelivery::Settings { .. } => Err(delivery),
    }
}
