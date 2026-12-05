//! Named chat deployments and provider replies shared by this world's stories.
use crate::{Script, world::Settings};
use jig_channel_kit::fixtures as channel;
use jig_client_protocol_kit::native::NativeClient;
use skein_io::kernel::Fd;
use std::sync::OnceLock;

pub(crate) mod drawn;
pub(crate) mod park;

pub const SEED: u64 = 7;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chat {
    Finite,
    Drawn,
    DelegateWait,
    OpenText,
    FiniteText,
}
pub const TEXT: &[u8] = b"hello";
pub const ANSWER: &[u8] = b"World answer";

#[must_use]
pub fn calm(seed: u64) -> Settings {
    Settings { seed, config: skein_sim::Config::calm(), chat: Chat::Finite }
}
#[must_use]
pub fn one_person_chat(words: &[u8]) -> Box<[Script]> {
    Box::new([Script::answered_chat(words, ANSWER)])
}
pub(crate) fn client(chat: Chat, root: Fd, seed: u64, script: Script) -> NativeClient {
    let mut client = NativeClient::new(client_settings(), root, 1000, seed, script);
    // The person's form still needs a conversation template. These scripts
    // exercise ordinary Finite nudges or draw against the ordinary Finite prompt.
    if matches!(chat, Chat::Finite | Chat::FiniteText | Chat::Drawn) {
        client.create_plain_result_tasks();
    }
    client.hold_for_account_sign_in();
    client
}

// Only the fixture document and wire tables are shared; each start has its own files and runtime.
pub(crate) fn prepared(chat: Chat) -> &'static jig_test_service::Prepared {
    static FINITE: OnceLock<jig_test_service::Prepared> = OnceLock::new();
    static OPEN: OnceLock<jig_test_service::Prepared> = OnceLock::new();
    static DRAWN: OnceLock<jig_test_service::Prepared> = OnceLock::new();
    static DELEGATE_WAIT: OnceLock<jig_test_service::Prepared> = OnceLock::new();
    let fixture = match chat {
        Chat::Finite | Chat::FiniteText => &FINITE,
        Chat::OpenText => &OPEN,
        Chat::Drawn => &DRAWN,
        Chat::DelegateWait => &DELEGATE_WAIT,
    };
    fixture.get_or_init(|| jig_test_service::prepare(&document(chat)).expect("prepared one-process fixture"))
}

pub(crate) fn document(chat: Chat) -> Vec<u8> {
    let engine = engine_document();
    let engine = match chat {
        Chat::OpenText => engine.replace(r#""conversation": true"#, r#""conversation": true, "ended_by": "requester""#),
        Chat::Drawn => drawn::document(&engine),
        Chat::DelegateWait => park::document(&engine),
        Chat::Finite | Chat::FiniteText => engine,
    };
    let worker = std::str::from_utf8(channel::WORKER_DOCUMENT).expect("worker JSON");
    let end = worker.find("],\"application\"").expect("worker array").checked_add(1).expect("array end");
    let worker = worker.get(1..end).expect("worker member");
    format!("{},{} }}", engine.trim_end().strip_suffix('}').expect("whole engine document"), worker)
        .replace(r#""socket": "127.0.0.1:7200""#, r#""in_process":"workers""#)
        .replace(r#""socket":"127.0.0.1:7200""#, r#""in_process":"workers""#)
        .into_bytes()
}
fn engine_document() -> String {
    String::from_utf8(channel::engine_document())
        .expect("engine JSON")
        .replace(r#""components":["accounts","workers"]"#, r#""components":["accounts","workers","clients"]"#)
        .replace(r#""credential":"app.secret""#, r#""workers":[{"root":"agent-root"}],"credential":"app.secret""#)
        .replace(r#""people.sign_ins":1"#, r#""people.sign_ins":2"#)
        // The native client's watches and reads can await history fetches together.
        .replace(r#""core.load_slots":1"#, r#""core.load_slots":4"#)
        // Keep channel's room for the deployment's roles beside its configured project.
        .replace(r#""people.projects":2"#, r#""people.projects":2,"authority.projects":1"#)
}
pub(crate) fn store_limits() -> jig_test_service::limits::Limits {
    static LIMITS: OnceLock<jig_test_service::limits::Limits> = OnceLock::new();
    *LIMITS.get_or_init(profile)
}
/// The deployment's configured model names, by which the store keeps a role's models.
pub(crate) fn store_names() -> &'static [jig_domain_core::settings::ModelName] {
    static NAMES: OnceLock<Box<[jig_domain_core::settings::ModelName]>> = OnceLock::new();
    NAMES.get_or_init(|| jig_protocol_store::codec::names(&engine().llm.models()))
}
fn profile() -> jig_test_service::limits::Limits {
    jig_test_service::limits::small(&engine().limits)
}
fn engine() -> jig_protocol_config::Engine {
    let bytes = engine_document();
    let size = u32::try_from(bytes.len()).expect("fixture document size");
    let bounds = jig_protocol_config::DocumentLimits { bytes: size, tokens: size, depth: 32 };
    let document = jig_protocol_config::document(bytes.as_bytes(), &bounds).expect("fixture document");
    let mut whole = jig_protocol_config::read::Object::new(&document, 0).expect("fixture object");
    let at = whole.member(&document, b"engine").expect("fixture engine member");
    jig_protocol_config::engine(
        &document,
        at,
        &jig_protocol_config::Directories::working(),
        jig_protocol_config::Defaults::Document,
        &jig_protocol_config::Fixed::NONE,
    )
    .expect("fixture engine")
}

pub(crate) fn files() -> jig_test_service::Files {
    let mut engine = channel::files(false);
    let mut entries = skein_lib::List::with_capacity(6);
    for entry in engine.entries.into_boxed() {
        entries.push(entry).expect("engine files");
    }
    for entry in channel::files(true).entries.into_boxed() {
        entries.push(entry).expect("worker files");
    }
    engine.entries = entries;
    engine
}
pub(crate) fn provider(chat: Chat, seed: u64) -> skein_fake_peers::llm::Peer {
    match chat {
        Chat::Drawn => return drawn::provider(seed),
        Chat::DelegateWait => return park::provider(seed),
        Chat::Finite | Chat::OpenText | Chat::FiniteText => {}
    }
    let mut script = channel::one_chat(b"Hello");
    // Keep the worker alive beyond its first committed turn for the mid-run cuts.
    script.leading_turns = 1;
    script.result = br#"{"form":"report","text":"World answer","fields":{}}"#.as_slice().into();
    let turns = if chat == Chat::Finite {
        channel::provider_turns(&script)
    } else {
        use skein_fake_llm_domain::api::{Finish, Line, Turn};
        (0..=smith_agent_process_world::limits().domain.run.nudges)
            .map(|_| Turn { lines: Box::new([Line::Text { text: TEXT.into() }]), finish: Finish::Stop, tokens: 1 })
            .collect::<Vec<_>>()
            .into_boxed_slice()
    };
    channel::provider(
        Box::new([skein_fake_llm_domain::api::Script { pace: None, cue: Box::default(), turns }]),
        skein_llm::Credential::bearer(channel::TOKEN.into()),
        skein_lib::Duration::ZERO,
        skein_fake_peers::Transport::Plaintext,
        skein_fake_llm_protocol::documents::Provider::OpenAi,
    )
}
fn client_settings() -> jig_client_shell_native::Settings {
    jig_client_shell_native::Settings {
        mapping: jig_client_protocol_http::Mapping::new(b"/jig").expect("default mapping"),
        engine: jig_client_shell_native::Engine::Plain(skein_io::Addr::Ip(
            (std::net::Ipv4Addr::LOCALHOST, 7100).into(),
        )),
        directory: b"private".as_slice().into(),
        limits: jig_client_protocol_kit::fixtures::connections_limits(),
        io: skein_io::Limits {
            sockets: 32,
            names: 1,
            refusals: 8,
            intake: 4096,
            receive: 1024,
            output: 4096,
            sends: 8,
            accepts: 4,
            backlog: 8,
            close_timeout: skein_lib::Duration::from_secs(5),
            retry: skein_lib::Duration::from_millis(1),
        },
    }
}

// Independent SHA-256 reference for deployment [7;16], task1, conversation1.
pub(crate) const RUN_ID: [u8; 16] = [245, 11, 125, 102, 96, 250, 0, 253, 157, 194, 14, 99, 169, 218, 74, 33];
pub(crate) fn agent_limits() -> smith_channel::Limits {
    channel::agent().limits.bodies
}

pub(crate) fn idle_interval() -> skein_lib::Duration {
    store_limits().root.engine.tasks.retries.run.max.saturating_add(skein_lib::Duration::from_secs(1))
}
