//! One bounded core, person and pair of protocol sides for every story.
use crate::Protocol;
use jig_client_kit::{Settings, Test, World};
use jig_protocol_engine_clients::{Limits, Served};
use skein_lib::{Duration, List, Secret, Time, Wall};
use smith_transcript::Record;
pub const PROJECT: u32 = 1;
pub const WIRE_TASK: u64 = 8;
pub const SEED: u64 = 8510;
pub const FIRST_OWNER: u64 = 1;
pub const HOST: &str = "127.0.0.1:8080";
#[must_use]
pub fn wall(now: Time) -> Wall {
    Wall::from_nanos(1_000_000_000_000 + now.as_nanos())
}
#[must_use]
pub fn address() -> skein_io::Addr {
    skein_io::Addr::Ip("127.0.0.1:8080".parse().expect("loopback"))
}
#[must_use]
pub fn owner_limits() -> jig_test_domain::Limits {
    let mut limits = jig_test_profile::limits();
    // Client keeps closing watches until their engine terminals arrive.
    limits.engine.views.watchers = jig_client_kit::test::limits().client.domain.watches;
    // Two clients may place distinct overlapping holds on the same task.
    limits.engine.tasks.placed_holds = 2;
    limits.engine.tasks.project_placed_holds = 2;
    limits.engine.tasks.party_placed_holds = 2;
    limits.engine.documents.rows = 2;
    limits.engine.documents.lines = 2;
    limits.engine.documents.chips = 2;
    limits.engine.documents.text_bytes = 32;
    limits
}
#[must_use]
pub fn journal(mut limits: jig_test_domain::Limits) -> jig_test_domain::Limits {
    let room = limits.engine.routes;
    let connectors = jig_test_connector::OUTPUTS_BOUND.checked_mul(2).expect("two connector routes");
    limits.journal.writes = room.checked_add(connectors).expect("whole writes");
    limits
}
#[must_use]
pub fn peers() -> jig_core_kit::peers::Peers {
    jig_core_kit::peers::Peers::new(
        vec![jig_fake_workers::Worker::new(1, 1, vec![Box::new([jig_fake_workers::Script::Wait])])],
        Vec::new(),
    )
}
#[must_use]
pub fn identity(party: u64) -> jig_domain_people::Identity {
    jig_domain_people::Identity {
        key: jig_domain_people::IdentityKey {
            provider: 0,
            subject: party.checked_add(6).expect("fixture subject fits").to_be_bytes().into(),
        },
        login: b"login".as_slice().into(),
        name: b"Person".as_slice().into(),
    }
}
#[must_use]
pub fn settings(rows: u32) -> jig_protocol_engine_clients::Settings {
    jig_protocol_engine_clients::Settings {
        private: jig_protocol_engine_clients::Private::none(),
        provider: None,
        addresses: Box::new([]),
        link: Some(identity(FIRST_OWNER)),
        first_link: jig_protocol_engine_clients::FirstLink::Drawn,
        link_secret: None,
        local_secret: None,
        approval: false,
        deployment_provider: 2,
        heartbeat: Duration::from_millis(50),
        rows,
        served: jig_client_kit::test::list([
            Served {
                family: None,
                version: jig_client_protocol_wire::VERSION,
                layout: jig_client_protocol_wire::LAYOUT,
            },
            Served { family: Some(1), version: 2, layout: jig_client_test_protocol_wire::LAYOUT },
        ]),
        providers: jig_client_kit::test::list([0]),
        seed: Secret::new(Box::new([7; 32])),
        stream: 31,
        models: models(),
        key_bytes: 7934,
        redirect_bytes: 4096,
        moved_bytes: 70000,
        public: skein_lib::List::with_capacity(0),
        public_bounds: jig_client_protocol_wire::PublicIndexBounds {
            goals: 0,
            ended: 0,
            lines: 0,
            depth: 0,
            projects: 0,
        },
    }
}
/// The core world's configured models as the client side names them.
#[must_use]
pub fn models() -> Box<[jig_protocol_engine_clients::Model]> {
    let model = jig_test_profile::scripted_model();
    Box::new([jig_protocol_engine_clients::Model {
        new_until: None,
        number: 1,
        source: jig_domain_core::settings::ModelSource::Stock,
        estimated: false,
        effort: model.default_effort().map(skein_lib::bytes::copy_of),
        shown: None,
        picker: true,
        name: model.name,
        provider: None,
        window: model.window,
        output: model.output,
        efforts: model.efforts,
        prices: jig_protocol_engine_clients::Prices {
            input: model.input_price,
            cached: model.cached_price,
            cache_write: model.cache_write_price,
            output: model.output_price,
            unit: model.price_unit,
        },
        description: Some(Box::from(b"For scripted work".as_slice())),
        speeds: Box::default(),
        speed: None,
    }])
}
// Match this world's HTTP intake and the small profile's component bound.
pub const MESSAGE_BYTES: u32 = 131_328;
#[must_use]
pub fn engine_limits() -> Limits {
    Limits {
        public: jig_protocol_engine_clients::PublicLimits::OFF,
        streams: 4,
        watches_per_stream: 8,
        queued_bytes: 65536,
        identity_bytes: 32,
        families: 2,
        providers: 1,
        mints: 4,
        provider_codes: 16,
        provider_tokens: 64,
        exchanges: 8,
        exchanges_per_client: 4,
        reads_per_client: 32,
        openings_per_client: 31,
        message_bytes: MESSAGE_BYTES,
        wire: jig_client_protocol_wire::CEILINGS,
        link_span: Duration::from_secs(300),
        sign_in_lifetime: Duration::from_secs(86_400),
        sign_ins: 8,
    }
}
#[must_use]
pub fn connections_limits() -> jig_client_shell_native::Limits {
    jig_client_shell_native::Limits {
        exchanges: 8,
        body_bytes: MESSAGE_BYTES,
        deadline: Duration::from_secs(1),
        tls: jig_client_shell_native::TlsLimits { read: 4096, send: 4096, records: 131_072 },
        http: skein_http::client::Limits { head: 4096, headers: 16, request: 4096, read: 1024, send: 1024 },
    }
}
#[must_use]
pub fn link_limits() -> jig_client_protocol_link::Limits {
    jig_client_protocol_link::Limits::new(domain_limits(), 8).expect("bounded link")
}
#[must_use]
pub fn sign_in_then(
    mut steps: Vec<skein_fake_person::Step<jig_client_test_domain::Address>>,
) -> Vec<skein_fake_person::Step<jig_client_test_domain::Address>> {
    use skein_fake_person::{Find, Step};
    let find = Find::named(skein_ui::Role::Button, b"Sign in with Test");
    let mut before = vec![Step::See { find: find.clone(), within: Duration::from_secs(1) }, Step::Press { find }];
    before.append(&mut steps);
    before
}
#[must_use]
pub fn world(seed: u64) -> World<Test, Protocol> {
    World::new(Settings { seed, ..Settings::default() }, Protocol::unseeded(seed))
}

#[must_use]
pub fn family_world(seed: u64) -> World<Test, Protocol> {
    let mut world = self::world(seed);
    let configuration = jig_test_profile::config(seed);
    let resource = configuration.first.resources.first().expect("configured first object").path.clone();
    world.front().adopt_family_resource(resource);
    world
}

#[must_use]
pub fn domain_limits() -> jig_client_domain::Limits {
    jig_client_domain::Limits {
        owners: &[jig_client_domain::Spoken {
            family: 1,
            version: jig_client_test_protocol_wire::VERSION,
            layout: jig_client_test_protocol_wire::LAYOUT,
        }],
        handles: 8,
        ..jig_client_kit::stories::shared::a_roles::limits().client.domain
    }
}

pub const OWNER_SUBJECT: [u8; 8] = 7_u64.to_be_bytes();
pub const START_KEY: [u8; 16] = [63; 16];
#[must_use]
pub fn starter() -> jig_fake_parties::Party {
    use jig_fake_parties::{Act, Ask, Party, Role};
    Party::new(
        u32::try_from(FIRST_OWNER).expect("scripted party identifier fits"),
        Role::Owner,
        1_000_000,
        Box::new([
            Act::SignIn { provider: 0, subject: OWNER_SUBJECT.as_slice().into() },
            Act::Request { key: START_KEY, ask: Ask::Chat { words: b"hello".as_slice().into() } },
        ]),
    )
}
mod create;
pub use create::{batch_config, create_tasks, proposed_tasks};
mod queries;
pub use queries::{
    FIRST_QUERY_TASK, SECOND_QUERY_TASK, person_batch_config, person_tasks, query_limits, task_lines, task_query,
    tracked_amendment, tracked_rows, tracked_tasks,
};

#[must_use]
pub fn printed(secret: &skein_lib::Secret) -> Box<[u8]> {
    const PREFIX: &[u8] = b"http://127.0.0.1:8080/jig/v1/sign-in/link?secret=";
    let encoded = skein_lib::base64::encoded_len(
        skein_lib::base64::Alphabet::Url,
        u32::try_from(secret.expose().len()).expect("short secret"),
    )
    .expect("encoded secret");
    let mut bytes = skein_lib::Writer::new(PREFIX.len() + skein_lib::length::usize_of(encoded));
    bytes.put(PREFIX).expect("prefix fits");
    skein_lib::base64::encode(skein_lib::base64::Alphabet::Url, secret.expose(), &mut bytes).expect("secret fits");
    bytes.finish()
}

#[must_use]
pub fn server_limits() -> jig_test_service::server::Limits {
    let mut limits = jig_test_service::limits::small(&jig_protocol_config_fixtures::small()).server;
    limits.connections = 16;
    limits.http = server_http();
    limits
}
#[must_use]
pub fn server() -> jig_test_service::server::Server {
    server_with(&server_limits())
}
/// The same server using limits already admitted by the caller.
#[must_use]
pub fn server_with(limits: &jig_test_service::server::Limits) -> jig_test_service::server::Server {
    jig_test_service::server::Server::new(address(), limits)
}

#[must_use]
pub fn http_limits() -> jig_protocol_engine_clients_http::Limits {
    jig_protocol_engine_clients_http::Limits {
        public_calls: 0,
        calls: 16,
        streams: 4,
        body: MESSAGE_BYTES,
        read: 1024,
        send: 1024,
        event: 87416,
    }
}
#[must_use]
pub fn mount() -> jig_protocol_engine_clients_http::Mount {
    let mut mount = jig_protocol_engine_clients_http::Mount::new(
        jig_protocol_engine_clients_http::Settings {
            max_age: 5,
            prefix: Box::from(b"/jig".as_slice()),
            page: None,
            public: None,
        },
        &http_limits(),
    );
    let mut hosts = skein_lib::List::with_capacity(1);
    hosts.push(Box::from(HOST.as_bytes())).expect("one host");
    let env = skein_lib::Env { now: Time::ZERO, wall: Wall::EPOCH, limits: http_limits() };
    mount.down(&env, jig_protocol_engine_clients_http::Event::Listening { hosts });
    mount
}
#[must_use]
pub fn server_http() -> skein_http::server::Limits {
    skein_http::server::Limits {
        head: 4096,
        headers: 32,
        body: u64::from(MESSAGE_BYTES),
        read: 1024,
        response: 65536,
        send: 1024,
    }
}

#[must_use]
pub fn turn_bytes() -> Box<[u8]> {
    jig_client_test_records::full_turn()
}
// The short call ID leaves eight bytes for the task's asks carrier,
// within the single-row read budget.
// One source call in addition to the fixture's text block.
// Blocks are numbered from one; the call follows the text.
pub const TURN_CALL_NUMBER: u64 = 2;
pub const TURN_CALL_ID: &[u8] = b"src";
pub const TURN_TOOL: &[u8] = b"read";
pub const TURN_INPUT: &[u8] = b"{ \"path\": \"a\" }";
// The source text and call fields together fit the ordinary 32-byte text budget.
pub const TURN_TEXT: &[u8] = b"abc";
// The single row includes the tagged authority model selector and task owner facts;
// its added-dependency and hold-bound headers add 32 inline bytes.
// Ending authority adds eight bytes to its aligned task owner.
// The owner's run proof lists its outstanding read fences, 48 bytes.
// A job spec's pointer adds eight bytes to the task owner.
// The started-from dependency slice adds 16 bytes to the task owner.
// The durable live-room condition adds 16 bytes to the task owner.
// Direct delegates' endings occupy 16 aligned bytes in the task owner.
// The retry notice's optional reason occupies 16 inline bytes.
// The task's later choice and two reason sets occupy 32 inline bytes.
// The task's closer and optional session each occupy 32 bytes in the task owner.
// The optional talk occupies another 32 bytes in the task owner.
// The question wake watermark occupies eight bytes in the task owner.
// Unrecorded words and their wake watermark occupy 24 inline bytes.
// The task owner's open attempt and optional summary join occupy 64 inline bytes.
// Its loaded row carriers include the saved main endpoint.
// The task owner's open suspension, accumulated gap and restarted mark occupy 48 inline bytes.
// The worker proof adds eight bytes to each of Row's two record slots and its charged record carrier.
// The task owner includes its work stamp, charter binding and news wait.
// The task owner's connector holdings slice occupies 16 inline bytes.
// This allowance holds the turn with its task owner, but not the joined activity row.
// The callable fixture charges 3,035 bytes alone and 3,275 bytes joined.
pub const TURN_OVERLAP_BYTES: u64 = 3_220;
#[must_use]
pub fn turn_overlap_limits() -> jig_test_domain::Limits {
    let mut limits = owner_limits();
    limits.engine.load_bytes = TURN_OVERLAP_BYTES;
    limits
}
#[must_use]
pub fn callable_turn() -> Box<[u8]> {
    use smith_transcript::v8 as s;
    let mut blocks = List::with_capacity(2);
    blocks.push(s::Block::Text(s::Text { text: TURN_TEXT.into(), replay: None })).expect("source text block");
    blocks
        .push(s::Block::Call(s::Call {
            id: TURN_CALL_ID.into(),
            name: TURN_TOOL.into(),
            input: TURN_INPUT.into(),
            replay: None,
        }))
        .expect("source call block");
    turn_with_blocks(blocks)
}
fn turn_with_blocks(blocks: List<smith_transcript::v8::Block>) -> Box<[u8]> {
    use smith_transcript::v8 as s;
    let mut turn = smith_transcript::decode_archived(&s::CEILINGS, &turn_bytes()).expect("v7 fixture");
    let mut message = turn.messages.get(0).expect("person message").clone();
    message.blocks = blocks;
    turn.messages = List::with_capacity(1);
    turn.messages.push(message).expect("one message");
    let turn = turn;
    let mut writer = skein_lib::Writer::new(skein_lib::length::usize_of(
        turn.measure(&smith_transcript::CEILINGS).expect("bounded transcript"),
    ));
    turn.write(&smith_transcript::CEILINGS, &mut writer).expect("v7 encoding");
    writer.finish()
}

// Eight KiB fits the committed marker and its owner; an extra byte cannot fit whole.
pub const TURN_PAGE_BYTES: u32 = 8192;
pub const LARGE_TURN_TEXT_BYTES: u32 = TURN_PAGE_BYTES + 1;
// The re-encoded fixture's metadata and field framing measure 134 bytes.
const TURN_FRAMING_BYTES: u64 = 134;
pub const LARGE_TURN_BYTES: u64 = LARGE_TURN_TEXT_BYTES as u64 + TURN_FRAMING_BYTES;
#[must_use]
pub fn turn_page_limits() -> jig_test_domain::Limits {
    let mut limits = owner_limits();
    limits.engine.load_bytes = u64::from(TURN_PAGE_BYTES);
    limits
}
#[must_use]
pub fn large_turn() -> Box<[u8]> {
    use smith_transcript::v8 as s;
    let mut blocks = List::with_capacity(1);
    blocks
        .push(s::Block::Text(s::Text {
            text: vec![b'x'; skein_lib::length::usize_of(LARGE_TURN_TEXT_BYTES)].into_boxed_slice(),
            replay: None,
        }))
        .expect("one block");
    turn_with_blocks(blocks)
}

/// Public reading's figures, used only by the public HTTP story
/// (jig/docs/design/protocol/client/public-reads.md).
#[must_use]
pub fn public_service_limits() -> jig_test_service::limits::Limits {
    let mut limits = jig_test_service::limits::small(&jig_protocol_config_fixtures::small());
    limits.root.engine.public = jig_domain_core::PublicIndexLimits { goals: 1, ended: 1, lines: 1, depth: 1 };
    limits.clients.public = jig_protocol_engine_clients::PublicLimits {
        reads: 2,
        rate: 8,
        rate_burst: 8,
        bytes: 65536,
        bytes_burst: 65536,
        answer_bytes: 16384,
        max_age: 5,
    };
    limits.clients_http.public_calls = 2;
    limits
}
