//! Production setup, cuts and the next start on the same store.
use super::{
    HarnessProcess, Links, Machine, Maps, Proc, STATE, STORE, SignalHost, State, Story, Upgrade, ctl, cuts, fixtures,
    forge_peer, golden, image, judge::Judge, machine, mutations, programs, referee, stories, world,
};
use std::{cell::RefCell, path::Path, rc::Rc};
/// The service stops settled, then starts with the production registry and job sets.
pub fn settled() {
    run(None, false);
}
/// Kill the service with its sent write still in flight.
pub fn unsettled() {
    run(None, true);
}

/// A fixed completed operation during the copy-to-wires interval.
pub fn power_loss(point: usize) {
    let calibration = calibrate_power_loss();
    run(Some((&calibration, Selection::Fixed(point))), false);
}
/// A seed draws one service submission across the whole upgrade start.
pub fn drawn_power_loss(seed: u64) {
    calibrate_power_loss().drawn_power_loss(seed);
}
enum Selection {
    Fixed(usize),
    Drawn(u64),
}

/// The fault-free upgrade is the same setup for every cut seed. Keep only the
/// measured submission bounds and the pre-upgrade forge ledger, not the world.
pub struct Calibration {
    points: [u32; 4],
    ledger_before: Vec<skein_fake_forge_domain::Observation>,
}

impl Calibration {
    pub fn drawn_power_loss(&self, seed: u64) {
        run(Some((self, Selection::Drawn(seed))), false);
    }
}

#[must_use]
pub fn calibrate_power_loss() -> Calibration {
    let World { disk, configuration, transport, store, ledger } = prepare(false);
    let ledger_before = mutations(&ledger.borrow());
    let _disk = phase(disk, &configuration, &transport, &store, &ledger, true, None);
    assert_eq!(mutations(&ledger.borrow()), ledger_before, "calibration makes no forge mutation");
    let points = STATE.with(|s| s.borrow().points.fixed());
    assert!(points.windows(2).all(|pair| pair[0] <= pair[1]), "copy, seal, switch, wires in order: {points:?}");
    close_observer();
    Calibration { points, ledger_before }
}

pub(super) struct World {
    pub disk: skein_fake_machine::Machine,
    pub configuration: temper_playground::documents::Configuration,
    pub transport: temper_fake_git_hosted::Typed,
    pub store: Rc<RefCell<referee::Store>>,
    pub ledger: Rc<RefCell<Vec<skein_fake_forge_domain::Observation>>>,
}

fn setup() {
    stories::set(Story::PlaygroundA);
    stories::setup_settings(world::Phase::Story);
}

fn story() -> World {
    let start = temper_playground::stories::A.start(fixtures::SEED, skein_sim::Config::calm().wall);
    super::scenario::publish_ways(&start.fakes.forge, start.wall);
    let mut configuration = golden::configuration(&start.deployment);
    // The lost-write recovery and settling fit this story's sixty-second bound.
    configuration.temper_over("forge.client.lifetime_ms", 10_000);
    let mut disk = machine::fresh();
    temper_playground::story::prepare(&mut disk, &start.deployment, start.seed);
    let store = Rc::new(RefCell::new(referee::Store::new()));
    let ledger = Rc::new(RefCell::new(Vec::new()));
    let disk = phase(disk, &configuration, &start.fakes.forge, &store, &ledger, false, None);
    World { disk, configuration, transport: start.fakes.forge, store, ledger }
}

/// Make the current build's settled image, or compare it byte for byte.
pub fn settled_image(directory: &Path, scratch: &Path) {
    STATE.with(|s| *s.borrow_mut() = State { capture_image: true, ..State::default() });
    setup();
    let stopped = story();
    assert!(stopped.store.borrow().pending.is_empty(), "settled stop has no pending commit");
    let stop = image::Stop::read(stopped);
    image::write(scratch, stop);
    if temper_test_env::value(&temper_test_env::UPGRADE_IMAGE).as_deref() == Some(std::ffi::OsStr::new("1")) {
        image::replace(scratch, directory);
    } else if let Err(why) = image::compare(scratch, directory) {
        panic!(
            "{why}; rewrite with TEMPER_TEST_UPGRADE_IMAGE=1 and upgrade::the_settled_image_matches_the_story alone"
        );
    }
    close_observer();
}

fn close_observer() {
    world::lower_store(None);
    STORE.with(|s| *s.borrow_mut() = None);
    STATE.with(|s| *s.borrow_mut() = State::default());
}

fn prepare(kill: bool) -> World {
    STATE.with(|s| *s.borrow_mut() = State { end_after_kill: kill, ..State::default() });
    setup();
    let (mut world, before) = if kill {
        let mut world = story();
        let maps = Maps::read(&mut world.disk);
        (world, maps)
    } else {
        image::load(&image::directory())
    };
    if kill {
        assert!(STATE.with(|s| s.borrow().killed), "the service was killed, not drained");
    } else {
        assert!(world.store.borrow().pending.is_empty(), "settled stop has no pending commit");
    }
    STATE.with(|s| s.borrow_mut().end_after_kill = false);
    let before_files = image::generation(&mut world.disk, before.active);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.before = Some(before);
        s.before_files = before_files;
        s.upgrade = true;
        s.points = cuts::Points::default();
    });
    world.store.borrow_mut().recovering();
    world
}

fn run(selection: Option<(&Calibration, Selection)>, kill: bool) {
    let World { disk, configuration, transport, store, ledger } = prepare(kill);
    let (cut, ledger_before) = if let Some((calibration, selection)) = selection {
        let points = calibration.points;
        let before = match selection {
            Selection::Fixed(index) => points[index],
            Selection::Drawn(seed) => {
                let mut draw = skein_lib::Rng::new(seed);
                points[0] + u32::try_from(draw.below(u64::from(points[3] - points[0] + 1))).expect("bounded cut")
            }
        };
        eprintln!("upgrade power cut before service submission {before}");
        STATE.with(|s| s.borrow_mut().seal_cut = matches!(selection, Selection::Fixed(1)));
        (Some((before, skein_world::Cut::PowerLoss)), calibration.ledger_before.clone())
    } else {
        (None, mutations(&ledger.borrow()))
    };
    let _disk = phase(disk, &configuration, &transport, &store, &ledger, true, cut);
    if cut.is_some() {
        assert_eq!(STATE.with(|s| s.borrow().epoch), 2, "power loss restarted the service");
    }
    STATE.with(|s| {
        let s = s.borrow();
        if s.seal_cut {
            let expected: Vec<_> = [1, 2]
                .into_iter()
                .flat_map(|epoch| crate::upgrade::JOBS.map(|name| (epoch, Box::from(name))))
                .collect();
            assert_eq!(s.ran, expected, "the next start runs every job again and switches");
        }
    });
    assert!(STATE.with(|s| s.borrow().checked), "history checked before the root acts");
    assert_eq!(
        mutations(&ledger.borrow()),
        ledger_before,
        "no forge mutation is repeated while recovering or continuing"
    );
    assert_eq!(ledger.borrow().iter().filter(|o| matches!(o, skein_fake_forge_domain::Observation::Opened {title,..} if title.as_ref() == b"Upgrade once")).count(), 1, "uncertain write made once across starts");
    close_observer();
}

#[expect(clippy::too_many_lines, reason = "one phase binds the fixture owner sets and restores the stopped peer")]
fn phase(
    disk: skein_fake_machine::Machine,
    configuration: &temper_playground::documents::Configuration,
    transport: &temper_fake_git_hosted::Typed,
    store: &Rc<RefCell<referee::Store>>,
    ledger: &Rc<RefCell<Vec<skein_fake_forge_domain::Observation>>>,
    upgrade: bool,
    cut: Option<(u32, skein_world::Cut)>,
) -> skein_fake_machine::Machine {
    world::lower_store(Some(store.clone()));
    STORE.with(|s| *s.borrow_mut() = Some(store.clone()));
    let mut disk = disk;
    machine::lay_handover(&mut disk, b"client/private/address", format!("http://{}\n", fixtures::CLIENTS).as_bytes());
    let client = (!upgrade).then(|| disk.reopen_root(2));

    let machine = Machine::new(disk);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.disk = Some(machine.0.clone());
        s.epoch = 0;
        s.upgrade_started = None;
        s.transport = Some(transport.clone());
    });
    let document = configuration;
    let params = programs::Parameters {
        deployment: configuration.clone().into(),
        seed: fixtures::SEED,
        links: Links::Keep,
        forge: transport.clone(),
        route: temper_playground::story::route(document),
        disk: machine.0.clone(),
    };
    let mut config = skein_sim::Config::calm();
    if upgrade {
        config.wall = STATE.with(|s| s.borrow().stopped_wall.expect("wall at stop"));
    }
    let sets = if upgrade { super::CURRENT_SETS } else { super::first_sets() };
    let mut outcome = world::with_owner_sets(sets, || {
        programs::with(params, || {
            let mut world = skein_world::World::new_controlled(
                fixtures::SEED,
                config,
                skein_world::Memory::Unchecked,
                |controls| Judge::new(controls, store.clone(), transport.clone(), upgrade, ledger.clone()),
            )
            .with_machine(machine);
            for (program, roots) in programs::programs::<Upgrade>() {
                world.host_roots(program, roots);
            }
            world.host_roots(
                ctl::program(|spawn, inherited| {
                    Proc::Other(HarnessProcess::Ctl(Box::new(ctl::host(spawn, inherited))))
                }),
                ctl::roots,
            );
            world.spawn_restartable(programs::service_roots(), |inherited| {
                if STATE.with(|s| s.borrow().end_after_kill && s.borrow().epoch > 0) {
                    STATE.with(|s| s.borrow_mut().killed = true);
                    let mut closer = ctl::Caller::scripted_restartable(inherited);
                    closer.closed = true;
                    Proc::Other(HarnessProcess::Calls(Box::new(closer)))
                } else {
                    programs::service::<Upgrade>(inherited)
                }
            });
            world.spawn_restartable(
                vec![skein_world::StartupRoot {
                    name: b"private".as_slice().into(),
                    path: b"client".as_slice().into(),
                }],
                |inherited| Proc::Other(HarnessProcess::Calls(Box::new(ctl::Caller::scripted_restartable(inherited)))),
            );
            if !upgrade {
                world.spawn_root(skein_sim::Handle::new(client.expect("first client").raw()), |root| {
                    Proc::Other(HarnessProcess::Client(Box::new(SignalHost::new(
                        golden::person(root, golden::CodingWay::Recovery),
                        None,
                    ))))
                });
            }
            world.spawn_restartable(vec![], programs::llm::<Upgrade>);
            world.spawn_restartable(vec![], |inherited| {
                let transport = STATE.with(|s| s.borrow().transport.as_ref().expect("forge").clone());
                let mut peer = forge_peer(&transport);
                if STATE.with(|s| s.borrow().upgrade)
                    && let Some(bytes) = STATE.with(|s| s.borrow_mut().forge_image.take())
                {
                    peer.restore(&bytes).expect("settled forge image restored before its first pass");
                }
                programs::fake_forge(peer, inherited)
            });
            if let Some((before, kind)) = cut {
                world.cut(0, before, kind);
            }
            world.run()
        })
    });
    for proc in &mut outcome.procs {
        if !upgrade && let Proc::Forge(peer) = proc {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.tokens = peer.setup_mut().issued().iter().map(|t| (t.secret.clone(), t.user)).collect();
                if s.capture_image {
                    s.forge_image = Some(peer.image().expect("settled forge has no pending domain call"));
                }
                s.users = [b"temper".as_slice(), b"owner"]
                    .into_iter()
                    .filter_map(|login| peer.setup_mut().find(login).map(|a| (a.id, a.login.clone())))
                    .collect();
            });
        }
    }
    if let Proc::Service(service) = &outcome.procs[0] {
        assert!(service.service.is_empty(), "settled service stop");
    } else {
        assert!(STATE.with(|s| s.borrow().killed));
    }
    std::mem::replace(&mut outcome.machine.0.borrow_mut(), machine::fresh())
}
