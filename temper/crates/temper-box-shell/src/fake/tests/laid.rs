//! The fake's laid start on the simulated kernel and a scratch setup tree
//! (temper/docs/design/protocol/setup/playground.md, 6).
use crate::{
    SEED, arguments,
    disk::{Tree, directories},
    forge::grant,
    wire::Running,
};
use jig_domain_core_vocabulary::{numbers::Counters, settings::Budgets};
use skein_fake_forge_domain::{Config, Domain};
use skein_forge::forgejo::id::{self, ObjectFormat, ObjectId};
use skein_lib::{Duration, Env, Time, Wall};
use skein_shell::Clock;
use std::{net::SocketAddr, path::Path};
use temper_box_shell::fake::{Kind, Source};
use temper_engine_domain_settings::playground::laying::{self, Forged, Numbers};
use temper_fake::{
    forge, laid,
    whiteboard::{self, Screenplay},
};

const REPOSITORY: &str = "playground/whiteboard";
const API: &str = "/api/v1/repos/playground/whiteboard";
const ADMIN: &str = "/fixture/playground-1/admin_token";
const IMAGE: &str = "/fixture/playground-1/forge-image";
const FORGE: u16 = 1;
const CURSOR: &[u8] = b"cursor";
const LANDED: &[u8] = b"backoff"; // The last landing in the screenplay's arrival.
const CURSOR_LEFT: Duration = Duration::from_secs(151); // Cursor's pending lint in the Whiteboard arrival.
const FIRST_PASS: Time = Time::from_nanos(Duration::from_secs(6_000).as_nanos());
const LAID_AT: Time = Time::from_nanos(Duration::from_secs(3_600).as_nanos());
const WALL: Wall = Wall::from_nanos(Duration::from_secs(3_600).as_nanos());

struct Arrival {
    screenplay: Screenplay,
    document: forge::Document,
    numbers: Numbers,
}
impl Arrival {
    fn new(address: SocketAddr) -> Self {
        let screenplay = whiteboard::load().expect("Whiteboard screenplay");
        let document = screenplay.forge(address, ADMIN.as_bytes()).expect("forge document");
        let deployment = Counters::bootstrap([1; 16], Budgets::Off).deployment();
        let numbers = laying::number(screenplay.arrival(), &deployment);
        Self { screenplay, document, numbers }
    }

    fn lay(&self) -> (Domain, Config, Forged) {
        let (mut domain, limits) = self.document.seed_domain(SEED);
        let env = Env { now: LAID_AT, wall: WALL, limits };
        let forged = laid::forge(&mut domain, &env, REPOSITORY.as_bytes(), self.screenplay.arrival(), &self.numbers)
            .expect("lay Whiteboard forge");
        (domain, env.limits, forged)
    }
}

fn sha(bytes: [u8; 32]) -> String {
    String::from_utf8(id::write(&ObjectId { format: ObjectFormat::Sha1, bytes }).into_vec()).expect("hex SHA")
}

#[test]
fn laid_forge_serves_changes_and_rearms_pending_checks() {
    let address = SocketAddr::from(([127, 0, 0, 1], 3007));
    let arrival = Arrival::new(address);
    let (domain, _, forged) = arrival.lay();
    let image = domain.image().expect("domain-only image");
    let mut tree = Tree::new();
    tree.setup_at(address);
    let token = temper_fake::credential::credential(42, temper_fake::credential::ADMIN_TOKEN);
    let auth = format!("token {}", std::str::from_utf8(&token).expect("hex token"));
    tree.seed(Path::new(ADMIN), &token);
    tree.seed(Path::new(IMAGE), &image);
    let mut args = arguments(Kind::Forge, Source::Setup { directories: directories(), forge: FORGE });
    args.observations = None;
    let mut fake = Running::start_at(args, &mut tree, FIRST_PASS);
    let admin = fake.request("GET", "/api/v1/user", &auth, b"");
    admin.status(200);
    assert_eq!(admin.json()["login"], "temper-admin");
    grant(&mut fake, REPOSITORY, &auth);

    let landed = forged.changes.iter().find(|row| row.name.as_ref() == LANDED).expect("landed Whiteboard change");
    let cursor = forged.changes.iter().find(|row| row.name.as_ref() == CURSOR).expect("checking Whiteboard change");
    let cursor_branch = arrival.numbers.branch(CURSOR).expect("checking branch");
    let cursor_branch = std::str::from_utf8(cursor_branch).expect("numbered branch name");
    let cursor_head = sha(cursor.head);
    for (branch, head) in [("main", sha(landed.merge.expect("landed merge"))), (cursor_branch, cursor_head.clone())] {
        let target = format!("{API}/branches/{}", branch.replace('/', "%2F"));
        let tip = fake.request("GET", &target, &auth, b"");
        tip.status(200);
        assert_eq!(tip.json()["commit"]["id"], head, "{branch}");
    }
    let pull = fake.request("GET", &format!("{API}/pulls/{}", cursor.pull), &auth, b"");
    pull.status(200);
    let pull = pull.json();
    assert_eq!(pull["state"], "open");
    assert_eq!(pull["head"]["sha"], cursor_head);

    let deadline = FIRST_PASS.saturating_add(CURSOR_LEFT);
    let status_path = format!("{API}/commits/{cursor_head}/status");
    for (at, lint) in [(Time::from_nanos(deadline.as_nanos() - 1), "pending"), (deadline, "success")] {
        fake.advance_to(at);
        let reply = fake.request("GET", &status_path, &auth, b"");
        reply.status(200);
        let reply = reply.json();
        let statuses = reply["statuses"].as_array().expect("CI contexts");
        assert_eq!(statuses.len(), 3); // Whiteboard's lint, unit, and e2e sequence.
        for (context, expected) in [("lint", lint), ("unit", "pending"), ("e2e", "pending")] {
            let status = statuses.iter().find(|row| row["context"] == context).expect("named check");
            assert_eq!(status["status"], expected, "{context} at {at:?}");
        }
    }
    fake.stop(&mut tree);
    assert_eq!(tree.bytes(Path::new(IMAGE)), image.as_ref(), "the forge never writes the laid image");
}

#[test]
#[ignore = "wall timing diagnostic"]
fn laid_forge_image_timing() {
    let arrival = Arrival::new(SocketAddr::from(([127, 0, 0, 1], 0)));
    let clock = Clock::new();
    let start = clock.now().now;
    let (domain, config, _forged) = arrival.lay();
    let image = domain.image().expect("image Whiteboard");
    let encoded = clock.now().now;
    let _restored = Domain::from_image(&config, &image).expect("restore Whiteboard");
    let restored = clock.now().now;
    eprintln!(
        "Whiteboard forge image: {} bytes, seed+lay+image {:.3} ms, restore {:.3} ms",
        image.len(),
        millis(encoded.saturating_since(start)),
        millis(restored.saturating_since(encoded)),
    );
}

fn millis(span: Duration) -> f64 {
    std::time::Duration::from_nanos(span.as_nanos()).as_secs_f64() * 1_000.0
}
