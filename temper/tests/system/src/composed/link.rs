//! The protocol layers between the engine root and the worker root, as the
//! composed world plays them (testing-strategy.md, 4). jig's link records
//! cross as they are, both roots speaking the hub's vocabulary; what differs
//! is translated here by small total functions: an assignment, which the
//! engine gives typed and the hub takes with smith's charter encoded and
//! temper's workspace items beside it; an answer's parts, which the worker
//! gives in its own detail and the engine takes typed;
//! and the engine's hand-outs of host calls and
//! results, decoded and rendered with smith's codecs and temper's charter
//! translation.

use jig_domain_core as core;
use jig_domain_host as host;
use skein_lib::{Reader, Token};
use smith_channel::Record;
use smith_domain_run as run;
use temper_engine_domain as engine;
use temper_engine_domain_world::observed_run::ObservedRun;
use temper_engine_service_vocabulary::{assignment::Encoding, settings, translate};
use temper_protocol_worker_wire::v1;
use temper_worker_domain::wire;
use temper_worker_domain_world::protocol as worker_protocol;
use temper_worker_service::worker_route::translate as worker_translate;

pub const GIT_BASE: &[u8] = b"http://forge.test";

fn encoding(limits: &v1::Limits) -> Encoding {
    Encoding {
        limits: *limits,
        endpoints: worker_protocol::endpoints_with_dialect(3),
        context_routes: temper_engine_service_vocabulary::assignment::ContextRoutes::configured(&[]),
    }
}

/// The hub's assignment beside the service's workspace and per-repository saves.
#[must_use]
pub fn assignment(run: ObservedRun, forge: settings::Forge, charter_bytes: u64) -> (host::Assignment, wire::Workspace) {
    let forges = forges(forge);
    let ObservedRun { mut assignment, fitted } = run;
    // This fake link uses a fixed deployment for run names, independent of the world's store.
    assignment.identity = jig_protocol_charter::run_identity(&[0; 16], assignment.task, assignment.conversation);
    let event = temper_engine_service_vocabulary::assignment::down(
        (assignment, fitted),
        &forges,
        &encoding(&v1::CEILINGS),
        engine::AssignmentLimits {
            charter_bytes,
            message_bytes: usize::MAX,
            reply_bytes: 1_048_576,
            forge_rows: temper_engine_smith::ForgeReadBounds::STOCK.rows,
            forge_answer_bytes: temper_engine_smith::ForgeReadBounds::STOCK.answer_bytes,
        },
        &temper_engine_service_vocabulary::values::Values::new(0, 0),
        Token::new(7),
        skein_lib::Time::ZERO,
    )
    .expect("production assignment fits");
    let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::Assign { assignment: hub }, parts, .. } =
        event
    else {
        panic!("assignment down")
    };
    let assigned =
        temper_worker_service::worker_route::items(&hub, &parts, &v1::CEILINGS).expect("workspace parts decode");
    (hub, assigned)
}

/// A model hand-out uses the same endpoint bindings as an assignment.
pub(super) fn model_given(given: core::engine::host::GivenModel) -> host::LinkDown {
    temper_engine_service_vocabulary::assignment::model_given(given, &encoding(&v1::CEILINGS))
}

/// A job crosses the same production translation and receiving bounds as a worker link.
pub fn job(
    job: host::JobAssignment,
    workspace: Option<&engine::ForgeWorkspace>,
    limits: &v1::Limits,
) -> temper_worker_domain::Event {
    let event = temper_engine_service_vocabulary::assignment::job_down(
        job,
        workspace,
        &forges(default_forge()),
        &encoding(limits),
        &temper_engine_service_vocabulary::values::Values::new(0, 0),
        Token::new(7),
        skein_lib::Time::ZERO,
    )
    .expect("production job assignment fits");
    let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::AssignJob { job }, parts, .. } = event else {
        panic!("job assignment down")
    };
    let items = temper_worker_service::worker_route::job_items(&job, &parts, limits);
    let spec = temper_worker_service::worker_route::job_spec(job.kind, &job.spec, limits);
    temper_worker_domain::Event::AssignJob { job, items, spec }
}

/// A merge or close assignment names the hook the worker discovers by kind.
pub(super) fn hook_job(
    assignment: host::JobAssignment,
    workspace: Option<&engine::ForgeWorkspace>,
    limits: &v1::Limits,
    command: &[u8],
) -> temper_worker_domain::Event {
    let event = job(assignment, workspace, limits);
    let temper_worker_domain::Event::AssignJob { spec: Ok(spec), items: Ok(items), .. } = &event else {
        panic!("hook job decodes")
    };
    assert_eq!(spec.command.as_ref(), command);
    assert_eq!(items.hook_timeout_max_seconds, 3_600);
    event
}

/// The worker's parts through the service's channel records, without bytes.
#[must_use]
pub fn parts(work: &wire::Work, preparation: Option<wire::Preparation>) -> engine::Parts {
    let (left, saved) = worker_translate::work(work);
    let preparation = preparation.as_ref().and_then(worker_translate::preparation);
    translate::parts(Some(left), saved, preparation)
}

/// A relayed call decoded into the engine's tool vocabulary: smith's call
/// name by smith's channel codec, its input by temper's charter translation.
#[must_use]
pub fn decode(name: &[u8], tool: &[u8], bytes: &[u8]) -> engine::Call {
    let mut reader = Reader::new(name);
    let name = smith_channel::CallName::decode(&smith_channel::CEILINGS, &mut reader).expect("smith's call name");
    assert!(reader.is_empty(), "one whole call name");
    let name = run::CallName { activation: name.activation, completion: name.completion, position: name.position };
    let input = run::HostInput::attested(bytes.into()).expect("bounded host input");
    let temper_engine_smith::Decoded::Call(body) = temper_engine_smith::call(name, tool, &input)
        .unwrap_or_else(|error| panic!("tool {tool:?}: {error:?}, input {bytes:?}"))
    else {
        panic!("script tool answered at decode")
    };
    body
}

/// A decided call's answer rendered as smith takes it.
#[must_use]
#[expect(clippy::too_many_arguments, reason = "the world forwards the root's render-only HOW beside read context")]
pub fn render(
    answer: &engine::CallAnswer,
    tool: &[u8],
    maximum: u32,
    task: u64,
    receiving: u32,
    read: Option<&skein_forge::api::Read>,
    job: Option<skein_forge::api::JobAttempt>,
    page: Option<(u32, u32)>,
    ask: engine::AskHow,
) -> core::SettledAnswer {
    let maximum = maximum.saturating_sub(u32::try_from(tool.len()).expect("tool length"));
    let event = if let Some(read) = read {
        temper_engine_service_vocabulary::tools::render_read(
            skein_lib::ReplyTo::new(Token::new(1)),
            answer,
            read,
            maximum.min(receiving),
            temper_engine_smith::ForgeReadBounds::STOCK,
        )
    } else {
        temper_engine_service_vocabulary::tools::render_for_task_page(
            skein_lib::ReplyTo::new(Token::new(1)),
            answer,
            tool,
            maximum,
            task,
            receiving,
            temper_engine_smith::ForgeReadBounds::STOCK,
            job,
            page,
            ask,
        )
    };
    let engine::Event::Worker(engine::WorkerInput::RenderedHostCall { answer, .. }) = event else {
        panic!("rendered host call")
    };
    answer
}

fn forges(forge: settings::Forge) -> temper_engine_service_vocabulary::forges::Forges {
    let mut table = temper_engine_service_vocabulary::forges::Forges::with_capacity(1);
    assert!(table.insert(forge));
    table
}

pub(super) fn default_forge() -> settings::Forge {
    settings::Forge {
        log_origins: None,
        mode: temper_engine_domain_forge::Mode::Connected,
        number: temper_engine_forge_world::REPO.forge,
        kind: settings::Kind::Forgejo,
        api: jig_protocol_config::Address::Host { name: b"forge.test".as_slice().into(), port: 80 },
        transport: settings::Transport::Plaintext,
        git: GIT_BASE.into(),
        git_program: None,
        web: None,
        app_read_only: false,
        user: 1,
        identity: 1,
    }
}
