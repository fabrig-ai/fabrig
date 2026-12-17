//! The box's stopped service lays its fake forge before letting the store commit
//! (temper/docs/design/protocol/setup/playground-laying.md, 5.2 and 5.3).
use jig_protocol_config::Path;
use skein_fake_forge_domain::{Config, Domain};
use skein_lib::{Env, Time};
use skein_shell::Clock;
use std::{os::unix::ffi::OsStrExt, path};
use temper_engine_domain_forge::playground_story::Story;
use temper_fake::demo::Playground;
use temper_forge_setup::{
    machine::{BoxKind, FakeMachine},
    setup::{Fake, Repository},
    setup_file::SetupFile,
};
use temper_forge_setup_shell::setup_file;
use temper_service::{Laid, Lay, LayRefusal};

pub(super) fn answer(directories: &crate::Directories, lay: Lay, timed: bool) -> Result<Laid, LayRefusal> {
    if timed {
        mark("lay offered");
    }
    let start = timed.then(now);
    let directories = temper_service_shell::jig_directories(directories);
    let forge = lay.site.forge;
    let Ok(SetupFile::Fake(setup)) = setup_file::read(&directories, forge, BoxKind::Fake) else {
        return Err(refusal(b"setup", b"could not read the playground's place"));
    };
    let setup_path = setup_file::path(&directories, forge, BoxKind::Fake);
    let place = setup_path.parent().expect("setup has a forge directory");
    // The setup file holds the machine's place, not its repository. The
    // served executable's story supplies that identity on the lay request.
    let site = &lay.site;
    let playground = if (site.owner.as_ref(), site.name.as_ref(), site.landing.as_ref()) == Story::widget().repository()
    {
        Playground::Widget
    } else {
        Playground::Whiteboard
    };
    let (mut domain, limits) = seed(place, setup, playground)?;
    time(start, "place and forge seed", None);

    let env = Env { now: Time::ZERO, wall: lay.now, limits };
    let rows = match playground {
        Playground::Whiteboard if timed => lay_timed(&mut domain, &env, lay)?,
        // The process's one expanded screenplay, which the seed above read too.
        Playground::Whiteboard => {
            let screenplay = crate::scripted::whiteboard()?;
            temper_fake::laid::playground_from(screenplay, &mut domain, &env, &lay.deployment, *lay.site, lay.now)?
        }
        Playground::Widget => temper_fake::laid::playground(&mut domain, &env, &lay.deployment, *lay.site, lay.now)?,
    };
    save(place, &domain, rows, timed)
}

fn save(place: &path::Path, domain: &Domain, rows: Laid, timed: bool) -> Result<Laid, LayRefusal> {
    let start = timed.then(now);
    let image = domain.image().map_err(|_| refusal(b"forge-image", b"could not take the laid forge image"))?;
    time(start, "image encoding", Some(image.len()));
    let start = timed.then(now);
    write_image(place, &image)?;
    time(start, "image write and sync", None);
    if timed {
        mark("image ready");
    }
    Ok(rows)
}

fn seed(place: &path::Path, setup: FakeMachine, playground: Playground) -> Result<(Domain, Config), LayRefusal> {
    // The document takes the name only. Preparation will create the credential
    // later, in the fake forge's own group.
    let admin = place.join("admin_token");
    let admin = admin.as_os_str().as_bytes();
    let document = match playground {
        Playground::Whiteboard => crate::scripted::whiteboard()?.forge(setup.listen, admin)?,
        Playground::Widget => {
            let story = Story::widget();
            let fake = Fake {
                listen: setup.listen,
                git: setup.git,
                owner: story.owner,
                repositories: Box::new([Repository { name: story.name, landing: story.landing }]),
            };
            temper_fake::forge::Document::fake_paced(&fake, admin, temper_fake::demo::WIDGET_FORGE_PACE)?
        }
    };
    Ok(document.seed_domain(crate::fake::FORGE_SEED.parse().expect("the box's fake seed is decimal")))
}

fn write_image(place: &path::Path, image: &[u8]) -> Result<(), LayRefusal> {
    temper_shell::directories::make_private(place, skein_shell::effective_user())
        .map_err(|_| refusal(b"forge-image", b"could not prepare its private directory"))?;
    super::write_whole(&place.join("forge-image"), &place.join("forge-image.new"), image)
        .map_err(|_| refusal(b"forge-image", b"could not write, sync or replace the laid forge image"))
}

fn refusal(member: &[u8], words: &'static [u8]) -> LayRefusal {
    LayRefusal { path: Path::root().member(member), words }
}

fn lay_timed(domain: &mut Domain, env: &Env<Config>, lay: Lay) -> Result<Laid, LayRefusal> {
    use temper_fake::laid::{Layer, Playground};
    let mut work = Playground::new(lay.deployment, *lay.site, lay.now);
    while let Some(layer) = work.layer() {
        let start = now();
        let answer = work.advance(domain, env)?;
        let name = match layer {
            Layer::Expansion => "expansion",
            Layer::Numbering => "numbering",
            Layer::Forge => "forge",
            Layer::Conversations => "conversations",
            Layer::Rows => "rows",
        };
        time(Some(start), name, None);
        if let Some(answer) = answer {
            return Ok(answer);
        }
    }
    unreachable!("the rows finish the laying")
}

pub(super) fn mark(label: &str) {
    eprintln!("playground timing: {label} at {} ns", now().as_nanos());
}

fn now() -> Time {
    Clock::new().now().now
}

fn time(start: Option<Time>, layer: &str, bytes: Option<usize>) {
    if let Some(start) = start {
        let elapsed = now().saturating_since(start).as_nanos() / 1_000;
        if let Some(bytes) = bytes {
            eprintln!("playground timing: {layer}: {elapsed} us ({bytes} bytes)");
        } else {
            eprintln!("playground timing: {layer}: {elapsed} us");
        }
    }
}

#[cfg(test)]
mod tests;
