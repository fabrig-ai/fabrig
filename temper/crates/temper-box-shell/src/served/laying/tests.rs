use super::*;
use jig_domain_core_vocabulary::{numbers::Counters, settings::Budgets};
use skein_lib::Wall;
use std::{fs, net::SocketAddr, os::unix::fs::PermissionsExt};
use temper_engine_domain_settings::playground::laying;

const REPOSITORY: &[u8] = b"playground/whiteboard";
const LISTEN: SocketAddr = SocketAddr::V4(std::net::SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, 4567));

fn machine() -> FakeMachine {
    FakeMachine {
        listen: LISTEN,
        remote: b"http://127.0.0.1:4567".as_slice().into(),
        git: b"/fixture/demo/bin/git".as_slice().into(),
    }
}

#[test]
fn widget_laying_seeds_the_repository_its_serve_asks_for() {
    let (domain, _) = seed(path::Path::new("/fixture"), machine(), Playground::Widget).expect("Widget seed");
    let widget = domain.metadata(b"playground/widget").expect("Widget's repository must be in the seed");
    assert_eq!(widget.default_branch.as_ref(), b"main");
    assert!(domain.metadata(REPOSITORY).is_err(), "Widget must not lay the Whiteboard forge");
}

fn laid(place: &path::Path) -> (Domain, Config, Laid) {
    let (mut domain, limits) = seed(place, machine(), Playground::Whiteboard).expect("stock fake's domain");
    let screenplay = temper_fake::whiteboard::load().expect("Whiteboard");
    let main = domain.branch(REPOSITORY, b"main");
    let deployment = Counters::bootstrap([1; 16], Budgets::Off).deployment();
    let numbers = laying::number(screenplay.arrival(), &deployment);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    temper_fake::laid::forge(&mut domain, &env, REPOSITORY, screenplay.arrival(), &numbers).expect("laid forge");
    assert_ne!(domain.branch(REPOSITORY, b"main"), main, "the image must hold more than the fresh seed");
    let rows = Laid { rows: Box::new([]), deployment: numbers.deployments().1 };
    (domain, env.limits, rows)
}

#[test]
fn serve_keeps_a_private_image_that_restores_the_laid_forge() {
    let scratch = skein_scratch::Scratch::new("playground-laying");
    let place = scratch.path().join("playground-17");
    let (domain, limits, laid) = laid(&place);
    let kept = save(&place, &domain, laid, false).expect("host offers its rows after publishing the image");
    let image = place.join("forge-image");
    assert_eq!(fs::metadata(&place).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(fs::metadata(&image).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(!place.join("forge-image.new").exists());
    // Restore with the setup document the supervised fake uses at start.
    let restored = Domain::from_image(&limits, &fs::read(&image).expect("domain-only bytes")).expect("restore");
    assert!(restored.branches(REPOSITORY).iter().eq(domain.branches(REPOSITORY).iter()));
    assert!(restored.has(REPOSITORY).iter().eq(domain.has(REPOSITORY).iter()));
    let read = skein_fake_forge_domain::api::Read::Item { number: 1, after: 0, since: None };
    assert_eq!(restored.inspect(&limits, REPOSITORY, &read), domain.inspect(&limits, REPOSITORY, &read));
    assert!(kept.deployment.tasks > 0);
    assert!(!place.join("admin_token").exists(), "laying does not prepare the fake's credential");
}

#[test]
fn serve_refuses_its_laying_when_the_image_cannot_be_replaced() {
    let scratch = skein_scratch::Scratch::new("playground-image-refusal");
    let place = scratch.path().join("playground-23");
    let image = place.join("forge-image");
    temper_shell::directories::make_private(&place, skein_shell::effective_user()).expect("private place");
    fs::create_dir(&image).expect("a directory at the image's final name prevents rename");
    let (domain, _, laid) = laid(&place);
    let why = save(&place, &domain, laid, false).expect_err("no rows when rename fails");
    assert_eq!(why, refusal(b"forge-image", b"could not write, sync or replace the laid forge image"));
    assert!(image.is_dir(), "the failed write has not changed the destination");
    assert!(!place.join("forge-image.new").exists(), "the temporary file is gone");
}
