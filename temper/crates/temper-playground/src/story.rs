//! A world's inputs and calm start (temper/docs/design/playground.md, 4).
use crate::{
    documents, fakes,
    machine::{self, Machine},
    programs::{self, Harness, Process},
};
use skein_lib::{Time, Wall};
use skein_playground::{
    slices::{Reach, Slices},
    visitor::Visitor,
};
use skein_sim_world::{Bare, Inherited, Meter, Stream, World};

/// Inputs read as a deployment, with one seed and a supplied wall clock.
pub struct Start {
    pub seed: u64,
    pub wall: Wall,
    pub deployment: documents::Configuration,
    pub fakes: Fakes,
    pub links: Links,
}
impl Start {
    /// Keep a screenplay start pending through arrival in this same worker composition.
    #[must_use]
    pub fn waiting_for_arrival(mut self) -> Self {
        self.deployment.demo.as_mut().expect("a selected screenplay").wait_for_arrival = true;
        self
    }
}
/// Built neighbours; the HTTP peer and git transport share one forge.
pub struct Fakes {
    pub llm: skein_fake_peers::llm::Peer,
    pub forge: temper_fake_git::Typed,
    pub peer: skein_fake_peers::forge::Peer,
    /// Only a walk opts into the box's auto-grant sign-in issuer.
    pub issuer: Option<temper_fake::oauth::Document>,
}
impl Fakes {
    /// Build the composition's default Forgejo peer beside its git transport.
    #[must_use]
    pub fn new(llm: skein_fake_peers::llm::Peer, forge: temper_fake_git::Typed, seed: u64) -> Self {
        let peer = fakes::forge_peer(&forge, seed);
        Self { llm, forge, peer, issuer: None }
    }
}
/// Who consumes the service's sign-in links.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Links {
    Keep,
    Print,
}

/// Lay a story's fake disk before its first start: the machine's
/// files, then every handover its deployment names
/// (temper/docs/design/playground.md, 4).
pub fn prepare(disk: &mut skein_fake_machine::Machine, deployment: &documents::Configuration, seed: u64) {
    prepare_disk(disk, deployment, seed, true);
}

fn prepare_disk(
    disk: &mut skein_fake_machine::Machine,
    deployment: &documents::Configuration,
    seed: u64,
    standing_forge: bool,
) {
    machine::setup(disk);
    let document = deployment;
    if let Some(setup) = document["setup"].as_array() {
        for entry in setup {
            if let Some(directory) = entry["directory"].as_str() {
                machine::lay_handover(disk, format!("{directory}/admin_token").as_bytes(), fakes::ADMIN_TOKEN);
            }
        }
    }
    if standing_forge && document["world_settings"]["playground"] == true {
        use temper_engine_domain_forge::playground_story::Story;
        let widget;
        let story = if let Some(demo) = &deployment.demo {
            &demo.story
        } else {
            widget = Story::widget();
            &widget
        };
        let path = handover_path(deployment, story);
        machine::lay_handover(disk, &path, &crate::stories::admin_token(seed));
    }
}

/// The connector will make the playground's forge after the last setup entry.
pub(crate) fn handover_path(
    deployment: &documents::Configuration,
    story: &temper_engine_domain_forge::playground_story::Story,
) -> Box<[u8]> {
    use temper_forge_setup::{
        machine::BoxKind,
        place::{File, Place},
    };
    let directories = jig_protocol_config::Directories::working();
    let last = deployment["setup"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["forge"].as_u64())
        .max()
        .unwrap_or(0);
    let number = u16::try_from(last + 1).expect("playground forge number");
    let setup =
        temper_forge_setup::setup_file::chosen(BoxKind::Fake, deployment.forge.port(), b"ada", false, &directories)
            .expect("world fake setup");
    let entry = setup.entry(number, &directories, Some(story.repository())).expect("fake setup entry");
    Place { directory: entry.directory, user: Box::new([]) }.path(File::AdminToken)
}

/// Make a harness-free world. The service is process zero.
#[must_use]
pub fn world(start: Start) -> World<Process<()>, Machine> {
    world_metered(start, Bare)
}

/// Make a harness-free world with a meter installed before admitting any process.
#[must_use]
pub fn world_metered<N: Meter>(start: Start, meter: N) -> World<Process<()>, Machine, N> {
    world_with::<(), N>(start, meter)
}

/// Make the composition with the caller's harness, preserving process order.
#[must_use]
pub fn world_with<H: Harness, N: Meter>(start: Start, meter: N) -> World<Process<H>, Machine, N> {
    compose::<H, N>(start, meter, true)
}

/// The hosted box, not the composition, starts the numbered fake and lays its handover.
#[must_use]
pub fn world_with_box_forge<H: Harness, N: Meter>(start: Start, meter: N) -> World<Process<H>, Machine, N> {
    compose::<H, N>(start, meter, false)
}

fn compose<H: Harness, N: Meter>(start: Start, meter: N, standing_forge: bool) -> World<Process<H>, Machine, N> {
    let Start { seed, wall, deployment, fakes, links } = start;
    let mut disk = machine::fresh();
    prepare_disk(&mut disk, &deployment, seed, standing_forge);
    H::prepare(&mut disk, &deployment, seed);
    let document = deployment.clone();
    let machine = Machine::new(disk);
    let disk = machine.0.clone();
    let mut config = skein_sim::Config::calm();
    config.wall = wall;
    config.trace = skein_sim::Trace::Off;
    let mut world = World::new(seed, config).with_machine(machine).with_meter(meter);
    for (program, roots) in programs::programs_for::<H>(&document) {
        world.host_roots(program, roots);
    }
    let parameters = programs::Parameters {
        deployment: deployment.into(),
        seed,
        links,
        forge: fakes.forge,
        route: route(&document),
        disk,
        output: (links == Links::Print).then(|| world.printer(b"temper serve", Stream::Output)),
        lay_attempted: std::rc::Rc::default(),
        standing_forge,
    };
    let service =
        programs::with(parameters, || world.spawn_restartable(programs::service_roots(), programs::service::<H>));
    world.restart_on_exit(service, crate::service::LAID_EXIT);
    world.spawn_signals(|signal| {
        programs::llm_peer(fakes.llm, &Inherited { signal, pipes: vec![], roots: vec![], appends: vec![] })
    });
    if standing_forge {
        world.spawn_signals(|signal| {
            programs::fake_forge(fakes.peer, &Inherited { signal, pipes: vec![], roots: vec![], appends: vec![] })
        });
    }
    let at = world.spawn(|| Process::Visitor(Box::new(Visitor::new(&documents::visitor(&document)))));
    assert_eq!(at, if standing_forge { VISITOR } else { VISITOR - 1 });
    if let Some(document) = fakes.issuer {
        world.spawn_signals(|signal| {
            Process::Issuer(Box::new(crate::machine::SignalHost::new(
                programs::Issuer::new(&document, seed),
                Some(signal),
            )))
        });
    }
    world
}

/// The playground's git reaches the live peer that issues its bot's credential.
#[must_use]
pub fn route(document: &documents::Configuration) -> Option<skein_fake_forge_http::git::Limits> {
    document
        .git_route
        .or_else(|| (document["world_settings"]["playground"] == true).then(|| temper_fake::forge::git_limits().git()))
}

/// The visitor follows the service and its two fake peers.
pub const VISITOR: usize = 3;

/// Reach the composition's visitor between steps.
#[must_use]
pub fn reach<H: Harness>() -> Reach<Process<H>> {
    Reach {
        at: VISITOR,
        enter: |process, input| {
            let Process::Visitor(visitor) = process else { unreachable!("Reach names the visitor") };
            visitor.enter(input);
        },
        take: |process, reports| {
            let Process::Visitor(visitor) = process else { unreachable!("Reach names the visitor") };
            visitor.take(reports);
        },
    }
}

/// Step with this world's factory parameters installed.
/// The scope ends before returning to the caller or another world's loop.
pub fn step<H: Harness, N: Meter>(world: &mut World<Process<H>, Machine, N>) -> skein_sim_world::Step {
    programs::with(parameters(world), || world.step())
}

/// The world's factory parameters, read by its hosted programs while it steps.
#[must_use]
pub fn parameters<H: Harness, N: Meter>(world: &World<Process<H>, Machine, N>) -> programs::Parameters {
    world
        .processes()
        .iter()
        .find_map(
            |process| {
                if let Process::Service(service) = process { Some(service.parameters.clone()) } else { None }
            },
        )
        .expect("a composition has its service")
}

/// A slice's budget in steps (skein/docs/design/playground.md, 3).
pub const SLICE_STEPS: u32 = 256;

/// A story's world in skein's slices, its visitor reached, at 1× from `browser`.
#[must_use]
pub fn slices(start: Start, budget: u32, browser: Time) -> Slices<Process<()>, Machine> {
    slices_with::<()>(start, budget, browser)
}

/// The caller's harness on the composition's slices, with the same visitor and pace.
#[must_use]
pub fn slices_with<H: Harness>(start: Start, budget: u32, browser: Time) -> Slices<Process<H>, Machine> {
    Slices::new(world_with::<H, Bare>(start, Bare), reach(), budget, browser)
}

/// Make slices from a worker start message; an unknown story has no world.
#[must_use]
pub fn start_slices(start: &skein_ui_web::bridge::Start, browser: Time) -> Option<Slices<Process<()>, Machine>> {
    let story = crate::stories::named(&start.story)?;
    Some(slices(story.start(start.seed, start.start), SLICE_STEPS, browser))
}

#[cfg(test)]
#[path = "tests/world.rs"]
mod tests;
