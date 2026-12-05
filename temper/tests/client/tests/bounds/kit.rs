//! Shipped presets and engine profiles for the bounds checks (temper/docs/design/client/testing.md, 5).
use jig_client_protocol_link::Limits as Link;
use jig_protocol_config as config;
use temper_client_domain::Limits as Preset;
use temper_engine_service_vocabulary::limits as own;
use temper_service::{startup, stock::Given};
use temper_service_core::derived;

pub(super) fn terminal() -> Preset {
    temper_client_shell_terminal::limits::native().client
}

pub(super) fn web(small_window: bool) -> Preset {
    temper_client_shell_web::limits::client_for(small_window)
}

pub(super) fn shells() -> [(&'static str, Preset); 4] {
    [
        ("terminal", terminal()),
        ("web", web(false)),
        ("web small window", web(true)),
        ("tools", temper_client_tools::limits::client()),
    ]
}

pub(super) fn link(preset: &Preset) -> Link {
    Link::new(preset.client.domain, preset.client.exchanges).expect("shipped client limits")
}

pub(super) fn links() -> [(&'static str, Link); 4] {
    shells().map(|(name, preset)| (name, link(&preset)))
}

fn read_init(boxed: bool) -> (config::Engine, startup::application::Members) {
    let bytes = temper_config_shell::init_document(boxed);
    let document = config::document(&bytes, &config::DocumentLimits { bytes: 1_048_576, tokens: 65_536, depth: 32 })
        .expect("init document");
    let directories = config::Directories::working();
    let engine =
        startup::engine_with(&document, document.member(0, b"engine").expect("engine"), &directories, &Given::Stock)
            .expect("init engine");
    let mut problems = startup::Problems::empty();
    let own = startup::application::parse(
        &document,
        document.member(0, b"application").expect("application"),
        &engine,
        &directories,
        &mut problems,
    )
    .unwrap_or_else(|| panic!("init application: {problems:?}"));
    (engine, own)
}

pub(super) fn init_engine(boxed: bool) -> config::Engine {
    read_init(boxed).0
}

pub(super) fn jig_stock() -> config::Limits {
    config::stock()
}

pub(super) fn derived_stock() -> config::Limits {
    let mut stock = derived::stock();
    derived::engine(&mut stock, derived::STOCK).expect("temper stock derives");
    stock
}

pub(super) struct Profile {
    pub name: &'static str,
    pub jig: config::Limits,
    pub core: jig_domain_core::Limits,
    pub own: own::Limits,
    pub demo_owner: u32,
    pub demo_name: u32,
}

impl Profile {
    fn new(
        name: &'static str,
        mut jig: config::Limits,
        own: &own::Limits,
        demo: Option<&temper_service::settings::Demo>,
    ) -> Self {
        let root =
            temper_engine_service_startup::startup::engine_limits(&mut jig, own, None).expect("startup root limits");
        let core = temper_engine_domain::core_limits(&root);
        let (demo_owner, demo_name) = demo.map_or((0, 0), |demo| {
            (
                u32::try_from(demo.story.owner.len()).expect("demo owner"),
                u32::try_from(demo.story.name.len()).expect("demo name"),
            )
        });
        Self { name, jig, core, own: *own, demo_owner, demo_name }
    }
}

pub(super) fn profiles() -> Box<[Profile]> {
    let stock = own::stock();
    let (mut jig, own) =
        own::base(stock.live_goals, stock.tool_payload, derived::STOCK).expect("stock base at startup");
    jig.core.fleet.grace = startup::worker_fleet_grace(&jig);
    let (boxed, box_app) = read_init(true);
    let (bare, bare_app) = read_init(false);
    vec![
        Profile::new("stock", jig, &own, None),
        Profile::new("init box", boxed.limits, &box_app.limits, box_app.demo.as_ref()),
        Profile::new("init bare", bare.limits, &bare_app.limits, bare_app.demo.as_ref()),
    ]
    .into_boxed_slice()
}

pub(super) fn task_document() -> jig_domain_core::documents::Task {
    use jig_core_kit::stories::instructions;
    const SEED: u64 = 181;
    const READ: u64 = 70_001;
    let mut engine = instructions::world(SEED);
    let task = engine.assigned.as_ref().expect("assigned task").task;
    let mut task = instructions::task_document(&mut engine, task, READ);
    task.llm = None; // There is no model catalogue in these read round trips.
    task
}
