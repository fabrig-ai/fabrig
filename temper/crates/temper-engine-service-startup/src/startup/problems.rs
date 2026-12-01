//! Engine startup problems around the core's vocabulary (protocol/services.md, 3).
use super::{AGENT_WORDS, admission};
use alloc::boxed::Box;
use skein_lib::{Decimal, Writer};
use temper_service_core::startup::problems::{put, render_past, render_path, render_problem};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EngineWhat {
    Room(temper_engine_domain::room::Refusal),
    FigureEndpoints { count: u32 },
    FleetGrace { offered: skein_lib::Duration, derived: skein_lib::Duration },
    Stock(crate::stock::Floor),
    EngineAlone,
    UnbuiltWorker,
    Loopback,
    OldAgentCommand,
    NoWebhooks,
    TierChanges { count: u32, bound: u32, ceiling: u32 },
    TierFailingTests { count: u32, bound: u32 },
    LandingPending { count: u32, bound: u32, kept: u32, ceiling: u32 },
    LandingComments { count: u32, bound: u32, ceiling: u32 },
    TestIdBytes { bytes: u32, bound: u32 },
    StorePage { transcript: u32, frame: u32, page: u32, ceiling: u32 },
    StoreMap(jig_protocol_store::sizes::SizeRefusal),
    StoreLiveGoals { count: u64, bound: u32 },
    StoreTask { needs: u32, has: u32, batch_bytes: u32 },
    Agent,
    Admission { why: jig_domain_core::fleet::AgentShortfall, offered: u64, required: u64 },
    Adapter,
    Redirect(super::Listener),
    NoHub,
    Credentials,
    Escalation,
    Provider,
    BoxSignIn,
    Handover,
    MissingNull,
    LandingStored,
    ProjectLandingStored,
    CharterStored,
}
pub type What = temper_service_core::startup::problems::What<EngineWhat>;
pub type Problem = temper_service_core::startup::problems::Problem<What>;
pub type Problems = temper_service_core::startup::problems::Problems<What>;
fn words(what: EngineWhat) -> &'static [u8] {
    match what {
        EngineWhat::EngineAlone => b"an engine alone takes no local worker, one plaintext loopback listener and workers with distinct digest paths",
        EngineWhat::UnbuiltWorker => b"this build serves an engine alone",
        EngineWhat::Loopback => b"must be a socket address on loopback",
        EngineWhat::OldAgentCommand => b"\"agent\" is now \"internal\", \"agent\": write [\"internal\", \"agent\", PATH], PATH agent.configuration's",
        EngineWhat::NoWebhooks => b"needs application.webhooks",
        EngineWhat::Agent => AGENT_WORDS,
        EngineWhat::Adapter => b"program adapter not declared in the agent's programs",
        EngineWhat::Redirect(_) => b"fixed port conflicts with ",
        EngineWhat::NoHub => b"the root has no hub, so the fleet must place every run on a worker",
        EngineWhat::Credentials => b"must be from 1 to accounts.credentials, in engine.limits and in the worker's limits",
        EngineWhat::Escalation => b"an owner's project must name an escalation role from 0 to 3",
        EngineWhat::Provider => b"the deployment's provider must not be 0, the forge's sign-in provider",
        EngineWhat::BoxSignIn => b"a box's sign-in takes application.sign_in null",
        EngineWhat::Handover => b"admin_token must be exactly 40 lowercase hexadecimal digits",
        EngineWhat::MissingNull => b"missing: null for none",
        EngineWhat::LandingStored => b"landing rules live in the store; read them with temper ctl settings show landing-rule",
        EngineWhat::ProjectLandingStored => b"landing rules live in the store; read them with temper ctl settings show landing-rule --project",
        EngineWhat::CharterStored => b"the forge's charters live in the store; read them with temper ctl settings show forge-charter 1",
EngineWhat::FigureEndpoints { .. } | EngineWhat::FleetGrace { .. } | EngineWhat::Room(_) | EngineWhat::Stock(_) | EngineWhat::TierChanges { .. } | EngineWhat::TierFailingTests { .. } | EngineWhat::LandingPending { .. } | EngineWhat::LandingComments { .. } | EngineWhat::TestIdBytes { .. } | EngineWhat::StorePage { .. } | EngineWhat::StoreMap(_) | EngineWhat::StoreLiveGoals { .. } | EngineWhat::StoreTask { .. } | EngineWhat::Admission { .. } => b"",
 }
}
fn redirect_listener(listener: super::Listener, writer: &mut Writer, length: &mut usize, measuring: bool) {
    let name = match listener {
        super::Listener::Demo => b"the box's scripted model".as_slice(),
        super::Listener::Clients => b"application.clients.listener".as_slice(),
        super::Listener::Webhooks => b"application.webhooks.listener".as_slice(),
    };
    put(writer, length, measuring, name);
}
fn store_page(frame: u32, ceiling: u32, writer: &mut Writer, length: &mut usize, measuring: bool) {
    put(writer, length, measuring, b"its turn's transcript frame, ");
    put(writer, length, measuring, Decimal::of(u64::from(frame)).as_bytes());
    put(writer, length, measuring, b" bytes, needs a store page past the profile's ceiling of ");
    put(writer, length, measuring, Decimal::of(u64::from(ceiling)).as_bytes());
    put(writer, length, measuring, b" bytes");
}

fn store_map(why: jig_protocol_store::sizes::SizeRefusal, writer: &mut Writer, length: &mut usize, measuring: bool) {
    use jig_protocol_store::sizes::SizeRefusal;
    if why == SizeRefusal::Ceiling {
        put(writer, length, measuring, b"the store's map sizing is past its codec or arithmetic bounds");
        return;
    }
    let (name, needs, has, unit): (&[u8], u64, u64, &[u8]) = match why {
        SizeRefusal::Key { needs, has } => (b"key", u64::from(needs), u64::from(has), b"bytes"),
        SizeRefusal::Value { needs, has } => (b"value", u64::from(needs), u64::from(has), b"bytes"),
        SizeRefusal::Ops { needs, has } => (b"commit", u64::from(needs), u64::from(has), b"operations"),
        SizeRefusal::Commit { needs, has } => (b"commit", u64::from(needs), u64::from(has), b"bytes"),
        SizeRefusal::Page { needs, has } => (b"page", u64::from(needs), u64::from(has), b"bytes"),
        SizeRefusal::Queue { needs, has } => (b"queue", u64::from(needs), u64::from(has), b"commits"),
        SizeRefusal::QueuedBytes { needs, has } => (b"queue", needs, has, b"bytes"),
        SizeRefusal::Whole { needs, has } => (b"whole-file read", u64::from(needs), u64::from(has), b"bytes"),
        SizeRefusal::Ceiling => unreachable!("arithmetic diagnostic above"),
    };
    put(writer, length, measuring, b"the store's map ");
    put(writer, length, measuring, name);
    put(writer, length, measuring, b", ");
    put(writer, length, measuring, Decimal::of(needs).as_bytes());
    put(writer, length, measuring, b" ");
    put(writer, length, measuring, unit);
    put(writer, length, measuring, b", past its bound of ");
    put(writer, length, measuring, Decimal::of(has).as_bytes());
    put(writer, length, measuring, b" ");
    put(writer, length, measuring, unit);
}
fn store_task(needs: u32, has: u32, batch_bytes: u32, writer: &mut Writer, length: &mut usize, measuring: bool) {
    store_map(jig_protocol_store::sizes::SizeRefusal::Value { needs, has }, writer, length, measuring);
    put(writer, length, measuring, b"; binding record tasks-v9.TaskRecord with tasks.batch_bytes ");
    put(writer, length, measuring, Decimal::of(u64::from(batch_bytes)).as_bytes());
    put(writer, length, measuring, b"; fixed profile ceiling engine.limits.store.value; reduce tasks.batch_bytes, tasks.inbox_messages or the task record's spec/message/result/authority capacities; this ceiling has no scalar override");
}

fn stock(floor: crate::stock::Floor, writer: &mut Writer, length: &mut usize, measuring: bool) {
    use jig_domain_core::settings::Setting;
    put(writer, length, measuring, floor.limit);
    put(writer, length, measuring, b" is ");
    put(writer, length, measuring, Decimal::of(floor.configured).as_bytes());
    let (offered, unit): (bool, &[u8]) = match floor.limit {
        b"tasks.charters" => (true, b" charters"),
        b"core.templates" => (true, b" templates"),
        b"authority.projects" if floor.needed == 1 => (true, b" policy"),
        b"authority.projects" => (true, b" policies"),
        b"core.settings.alternatives" => (false, b" alternatives"),
        b"core.settings.permissions" => (false, b" permissions"),
        b"authority.grants" => (false, b" grants"),
        b"authority.executors" => (false, b" executors"),
        b"authority.segments" => (false, b" segments"),
        b"authority.roles" => (false, b" roles"),
        b"tasks.grace_ms" => (false, b" ms of grace"),
        _ => (false, b" bytes"),
    };
    let unit = if floor.needed == 1 { unit.strip_suffix(b"s").unwrap_or(unit) } else { unit };
    if offered {
        put(writer, length, measuring, b"; the stock offers ");
    } else {
        put(writer, length, measuring, b"; the stock's ");
        let (kind, number): (&[u8], Option<u32>) = match floor.setting {
            Setting::ProjectPolicy { project } => (b"project-policy ", Some(project)),
            Setting::Charter(number) => (b"charter ", Some(number)),
            Setting::Template(number) => (b"template ", Some(number)),
            Setting::Policy(number) => (b"policy ", Some(number)),
            Setting::Model(number) => (b"Model ", Some(number)),
            Setting::Limits => (b"limits", None),
            Setting::Worker(number) => (b"Worker ", Some(number)),
            Setting::Provider(number) => (b"Provider ", Some(number)),
            Setting::Rules => (b"rules", None),
            Setting::Application { kind, scope, number } => {
                put(writer, length, measuring, b"application kind ");
                put(writer, length, measuring, Decimal::of(u64::from(kind)).as_bytes());
                put(writer, length, measuring, b", ");
                put(writer, length, measuring, Decimal::of(u64::from(scope)).as_bytes());
                put(writer, length, measuring, b", ");
                (b"", Some(number))
            }
        };
        put(writer, length, measuring, kind);
        if let Some(number) = number {
            put(writer, length, measuring, Decimal::of(u64::from(number)).as_bytes());
            put(writer, length, measuring, b" needs ");
        } else {
            put(writer, length, measuring, b" need ");
        }
    }
    put(writer, length, measuring, Decimal::of(floor.needed).as_bytes());
    put(writer, length, measuring, unit);
    put(writer, length, measuring, b"; raise it in engine.limits.overrides");
}
fn past_bound(value: u32, bound: u32, writer: &mut Writer, length: &mut usize, measuring: bool) {
    put(writer, length, measuring, Decimal::of(u64::from(value)).as_bytes());
    put(writer, length, measuring, b", past its bound of ");
    put(writer, length, measuring, Decimal::of(u64::from(bound)).as_bytes());
}
#[expect(clippy::too_many_lines, reason = "one exhaustive rendering of engine startup refusals")]
fn render(problems: &Problems, writer: &mut Writer, measuring: bool) -> usize {
    let mut length = 0_usize;
    for problem in &problems.problems {
        let what = match problem.what {
            What::Half(what) => what,
            What::Jig(_)
            | What::Standalone
            | What::WorkerAlone
            | What::Absolute
            | What::Profile
            | What::Override(_)
            | What::Against { .. }
            | What::Checkout { .. }
            | What::Past { .. }
            | What::Short { .. }
            | What::Within { .. }
            | What::CallInput { .. } => {
                length = length.checked_add(render_problem(problem, writer, measuring)).expect("bounded diagnostics");
                continue;
            }
        };
        render_path(&problem.path, writer, &mut length, measuring);
        put(writer, &mut length, measuring, b": ");
        if let Some(file) = &problem.file {
            put(writer, &mut length, measuring, file);
            put(writer, &mut length, measuring, b": ");
        }
        put(writer, &mut length, measuring, words(what));
        match what {
            EngineWhat::FigureEndpoints { count } => {
                put(writer, &mut length, measuring, Decimal::of(u64::from(count)).as_bytes());
                put(writer, &mut length, measuring, b" endpoints, at most 64, the workers' figures carry no more");
            }
            EngineWhat::FleetGrace { offered, derived } => {
                put(writer, &mut length, measuring, Decimal::of(offered.as_millis()).as_bytes());
                put(writer, &mut length, measuring, b" ms; requires at least the derived fleet grace of ");
                put(writer, &mut length, measuring, Decimal::of(derived.as_millis()).as_bytes());
                put(writer, &mut length, measuring, b" ms");
            }
            EngineWhat::Room(short) => put(writer, &mut length, measuring, &short.words()),
            EngineWhat::Stock(floor) => stock(floor, writer, &mut length, measuring),
            EngineWhat::StoreLiveGoals { count, bound } => {
                put(writer, &mut length, measuring, Decimal::of(count).as_bytes());
                put(writer, &mut length, measuring, b", past its bound of ");
                put(writer, &mut length, measuring, Decimal::of(u64::from(bound)).as_bytes());
                put(writer, &mut length, measuring, b", the most live goals the store is sized for");
            }
            EngineWhat::TierChanges { count, bound, ceiling } => {
                past_bound(count, bound, writer, &mut length, measuring);
                put(
                    writer,
                    &mut length,
                    measuring,
                    b", the most the store's tier rows hold (2 * forge.changes + 1 within ",
                );
                put(writer, &mut length, measuring, Decimal::of(u64::from(ceiling)).as_bytes());
                put(writer, &mut length, measuring, b")");
            }
            EngineWhat::TierFailingTests { count, bound } => {
                past_bound(count, bound, writer, &mut length, measuring);
                put(
                    writer,
                    &mut length,
                    measuring,
                    b", the most a finding's signature holds of a tier's failing tests",
                );
            }
            EngineWhat::LandingPending { count, bound, kept, ceiling } => {
                put(writer, &mut length, measuring, Decimal::of(u64::from(count)).as_bytes());
                put(writer, &mut length, measuring, b", past its bound of ");
                put(writer, &mut length, measuring, Decimal::of(u64::from(bound)).as_bytes());
                put(
                    writer,
                    &mut length,
                    measuring,
                    b", the most the store's landing log holds beside forge.landings_kept ",
                );
                put(writer, &mut length, measuring, Decimal::of(u64::from(kept)).as_bytes());
                put(writer, &mut length, measuring, b" (within ");
                put(writer, &mut length, measuring, Decimal::of(u64::from(ceiling)).as_bytes());
                put(writer, &mut length, measuring, b")");
            }
            EngineWhat::LandingComments { count, bound, ceiling } => {
                put(writer, &mut length, measuring, Decimal::of(u64::from(count)).as_bytes());
                put(writer, &mut length, measuring, b", past its bound of ");
                put(writer, &mut length, measuring, Decimal::of(u64::from(bound)).as_bytes());
                put(writer, &mut length, measuring, b", the most the store's tier comments hold ((forge.landings_kept + forge.landings_pending) * forge.landing_members + forge.changes within ");
                put(writer, &mut length, measuring, Decimal::of(u64::from(ceiling)).as_bytes());
                put(writer, &mut length, measuring, b")");
            }
            EngineWhat::TestIdBytes { bytes, bound } => {
                past_bound(bytes, bound, writer, &mut length, measuring);
                put(writer, &mut length, measuring, b", the most a finding's signature holds of a test's id");
            }
            EngineWhat::StorePage { frame, ceiling, .. } => {
                store_page(frame, ceiling, writer, &mut length, measuring);
            }
            EngineWhat::StoreMap(why) => store_map(why, writer, &mut length, measuring),
            EngineWhat::StoreTask { needs, has, batch_bytes } => {
                store_task(needs, has, batch_bytes, writer, &mut length, measuring);
            }
            EngineWhat::Admission { why, offered, required } => {
                admission(why, offered, required, writer, &mut length, measuring);
            }
            EngineWhat::Redirect(listener) => redirect_listener(listener, writer, &mut length, measuring),
            EngineWhat::EngineAlone
            | EngineWhat::UnbuiltWorker
            | EngineWhat::Loopback
            | EngineWhat::OldAgentCommand
            | EngineWhat::NoWebhooks
            | EngineWhat::Agent
            | EngineWhat::Adapter
            | EngineWhat::NoHub
            | EngineWhat::Credentials
            | EngineWhat::Escalation
            | EngineWhat::Provider
            | EngineWhat::BoxSignIn
            | EngineWhat::Handover
            | EngineWhat::MissingNull
            | EngineWhat::LandingStored
            | EngineWhat::ProjectLandingStored
            | EngineWhat::CharterStored => {}
        }
        put(writer, &mut length, measuring, b"\n");
    }
    render_past(problems.past, writer, &mut length, measuring);
    length
}
#[must_use]
pub fn lines(problems: &Problems) -> Box<[u8]> {
    let length = render(problems, &mut Writer::new(0), true);
    let mut writer = Writer::new(length);
    assert_eq!(render(problems, &mut writer, false), length, "diagnostic passes measure identically");
    let text = writer.finish();
    limit_hint(&text)
}
fn named_limit_line(line: &[u8]) -> bool {
    use skein_lib::bytes;
    bytes::find(line, b" (setting limits):").is_some()
        || bytes::find(line, b" (setting temper-limits):").is_some()
        || bytes::find(line, b" (the stock):").is_some()
}
fn limit_hint(text: &[u8]) -> Box<[u8]> {
    const HINT: &[u8] = b"; put limits-held in the data directory to start at the stock";
    let mut extra = 0_usize;
    let mut begin = 0;
    for end in 0..text.len() {
        if text.get(end) == Some(&b'\n') {
            let line = text.get(begin..end).expect("line span");
            if named_limit_line(line) {
                extra = extra.saturating_add(HINT.len());
            }
            begin = end.checked_add(1).expect("line end");
        }
    }
    if extra == 0 {
        return Box::from(text);
    }
    let mut writer = Writer::new(text.len().saturating_add(extra));
    begin = 0;
    for end in 0..text.len() {
        if text.get(end) == Some(&b'\n') {
            let line = text.get(begin..end).expect("line span");
            writer.put(line).expect("measured lines");
            if named_limit_line(line) {
                writer.put(HINT).expect("measured hints");
            }
            writer.put(b"\n").expect("measured newline");
            begin = end.checked_add(1).expect("line end");
        }
    }
    writer.finish()
}
