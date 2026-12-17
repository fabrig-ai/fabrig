//! Fixed journey inputs (temper/docs/design/client/journey-walks.md, 3.2).

use skein_lib::{Secret, Wall};
use temper_fake::{backends, credential, llm, oauth};
use temper_playground::{documents, programs::Harness, stories, story::Start};

pub const SEED: u64 = 7;
pub const WALL: Wall = Wall::from_nanos(1_767_690_000_000_000_000);
pub const SERVICE: &str = "127.0.0.1:10001";
pub const FORGE: &str = "127.0.0.1:10002";
pub const ISSUER: &str = "127.0.0.1:10003";
pub const SIZE: skein_ui_screen::Size = skein_ui_screen::Size { columns: 80, rows: 24 };
pub const VERSION: &[u8] = b"0.0.0 (000000000000)";
pub const SCHEME: temper_client_tui::Scheme = temper_client_tui::Scheme::Dark;

// A chat's card is a second delegate alongside the work that asks. Its
// 4096-byte report and the watch on its end both need room in the chat's inbox.
pub(crate) const CARD_REPORT: u32 = 4096;
// The agent's tool payload must also fit the string delimiters.
pub(crate) const CARD_TOOL_PAYLOAD: u32 = CARD_REPORT + 2;
const CARD_DELEGATES: u64 = 2;
// A compound operation can address both delegates and their parent.
const CARD_OPERATIONS: u64 = 3;
// Allow the work and copy news reserves, the card and its watch, and
// the incoming question alongside them.
const CARD_INBOX: u64 = 20_480;

/// Each terminal run draws a distinct, reproducible sequence of request keys.
#[must_use]
pub fn tui_seed(before: u64) -> u64 {
    SEED.wrapping_add(1).wrapping_add(before)
}

/// Whiteboard with the hosted client origin and a forge started by the box peer.
#[must_use]
pub fn whiteboard() -> Start {
    let mut start = stories::WHITEBOARD.start_at(SEED, WALL, FORGE.parse().expect("fixed forge address"));
    start.deployment["application"]["clients"]["listener"]["socket"] = SERVICE.into();
    // Harness-only facts are stripped before the service decodes its deployment.
    start.deployment["world_settings"]["boxed_whiteboard"] = true.into();
    start
}

pub(crate) fn boxed_whiteboard(document: &documents::Configuration) -> bool {
    document["world_settings"]["boxed_whiteboard"] == true
}

/// Story A with the native walk's hosted agent, without a box's setup.
#[must_use]
pub fn story_a(seed: u64, wall: Wall) -> Start {
    let mut start = stories::A.start(seed, wall);
    hosted_agent_bounds(&mut start.deployment);
    start
}

fn hosted_agent_bounds(deployment: &mut documents::Configuration) {
    let agent = crate::harness::Clients::agent_settings();
    deployment.temper_over("checkout.message_bytes", agent.tool_payload);
    deployment.agent_bounds(&agent);
}

/// Story A's deployment as a walk's: a box's bounds, the hosted agent's, its listener, the box's
/// provider and the served mount, whose page the native host draws instead.
fn deployment(deployment: &mut documents::Configuration) {
    let stock = documents::Configuration::stock(deployment.document.clone());
    deployment.jig_over("tasks.spec_bytes", stock.jig_value("tasks.spec_bytes"));
    deployment.jig_over_all([
        ("tasks.result_bytes", u64::from(CARD_REPORT)),
        ("tasks.message_bytes", u64::from(CARD_REPORT)),
        ("tasks.delegates", CARD_DELEGATES),
        ("people.operations", CARD_OPERATIONS),
        ("tasks.inbox_bytes", CARD_INBOX),
    ]);
    deployment.temper_over("forge.client.op_bytes", CARD_REPORT);
    deployment.jig_over("people.amendment_bytes", stock.jig_value("people.amendment_bytes"));
    hosted_agent_bounds(deployment);
    deployment.document["application"]["clients"]["listener"]["socket"] = SERVICE.into();
    deployment["engine"]["clients"]["provider"] =
        serde_json::json!({"key":"provider.key", "clients":[], "addresses":[1]});
    deployment["world_settings"]["page"] =
        "<!doctype html><html><head><title>temper</title></head><body><div id=\"app\"></div></body></html>".into();
}

/// Own story A's start with a box's bounds, its listener and optional model scripts.
pub fn start(scripts: Option<&[u8]>) -> Result<Start, String> {
    let mut start = stories::A.start_at(SEED, WALL, FORGE.parse().expect("fixed forge address"));
    deployment(&mut start.deployment);
    // The owned preparation's default person, on the composition's same forge.
    start.fakes.peer.setup_mut().account(b"owner", false, b"");
    let document = llm::Document::decode_with_scripts(stories::A.llm, scripts).map_err(|why| format!("{why:?}"))?;
    let mut configuration = llm::configuration(&document, documents::KEY, documents::seeds(SEED).llm);
    // The box's issuer and first added model key use the same seed. Keep the
    // story's script seed independent, adding only this accepted synthetic bearer.
    let bearer = credential::credential(SEED, credential::added_key(0));
    configuration.added_keys = Box::new([skein_lib::Secret::new(bearer.as_slice().into())]);
    start.fakes.llm = llm::recording_peer(configuration).map_err(|why| format!("{why:?}"))?;
    let issuer = serde_json::json!({"listen":{"socket":ISSUER},"redirect_port":1455,"redirect_path":"auth/callback"});
    start.fakes.issuer = Some(
        oauth::Document::decode(&serde_json::to_vec(&issuer).expect("issuer JSON"))
            .map_err(|why| format!("{why:?}"))?,
    );
    let peers = backends::Peers {
        github: start.deployment.forge,
        forgejo: start.deployment.forge,
        oauth: ISSUER.parse().expect("issuer socket"),
        llm: document.listen(),
    };
    let providers = backends::providers(&peers).map_err(|why| format!("{why:?}"))?;
    start.deployment["world_settings"]["providers"] = serde_json::from_slice(&providers).expect("providers JSON");
    start.deployment["world_settings"]["issuer"] = ISSUER.into();
    Ok(start)
}

/// The provider's signing key: the 3072-bit RSA key `SEED` drew, kept as a
/// fixture so that no walk spends its start drawing one.
const PROVIDER_PEM: &[u8] = include_bytes!("provider.pem");

/// Only walks opt into the box's provider. The key is a synthetic world input,
/// not a host credential.
pub(crate) fn prepare(disk: &mut skein_fake_machine::Machine, document: &documents::Configuration) {
    if document["engine"]["clients"]["provider"].is_null() {
        return;
    }
    temper_playground::machine::lay_handover(disk, b"/setup/provider.key", PROVIDER_PEM);
}

/// As with the composition's other private files, startup receives the contents
/// through `Files`, not through the real filesystem.
pub(crate) fn files() -> temper_service::settings::Files {
    let files = documents::files();
    let parameters = temper_playground::programs::parameters();
    if parameters.deployment["engine"]["clients"]["provider"].is_null() {
        return files;
    }
    let mut disk = parameters.disk.borrow_mut();
    let root = disk.reopen_root(3);
    let file = disk.open(root, b"provider.key", skein_fake_machine::How::ReadNoFollow).expect("world provider key");
    let stat = disk.stat(file);
    assert_eq!(stat.mode & 0o777, 0o600, "world provider key is private");
    assert_eq!(stat.owner, 1000, "world provider key belongs to the service");
    let key = disk.read(file, 0, 4096).expect("bounded provider PEM");
    disk.close(file);
    disk.close(root);
    let mut entries = skein_lib::List::with_capacity(files.entries.len() + 1);
    for entry in files.entries.into_boxed() {
        entries.push(entry).expect("composition files counted");
    }
    entries.push((b"provider.key".as_slice().into(), Secret::new(key.into()))).expect("provider file counted");
    temper_service::settings::Files { entries }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    // Story A's deployment, read once per process; each test starts the walk's from a copy.
    fn story() -> &'static documents::Configuration {
        static STORY: OnceLock<documents::Configuration> = OnceLock::new();
        STORY.get_or_init(|| stories::A.configuration())
    }
    fn walk() -> documents::Configuration {
        let mut walk = story().clone();
        deployment(&mut walk);
        walk
    }

    #[test]
    fn only_the_walk_opts_into_the_provider_and_served_mount() {
        let walk = walk();
        assert_eq!(
            walk["engine"]["clients"]["provider"],
            serde_json::json!({"key":"provider.key", "clients":[], "addresses":[1]})
        );
        assert!(walk["world_settings"]["page"].is_string());
        let story = story();
        assert!(story["engine"]["clients"]["provider"].is_null());
        assert!(story["world_settings"]["page"].is_null());
    }

    #[test]
    fn walks_admit_draft_goals_and_chat_cards_but_story_a_keeps_its_bounds() {
        let walk = walk();
        let stock = documents::Configuration::stock(walk.document.clone());
        let walk_engine = documents::settings::configuration(&walk);
        assert_eq!(u64::from(walk_engine.limits.core.tasks.spec_bytes), stock.jig_value("tasks.spec_bytes"));
        assert_eq!(walk_engine.limits.core.tasks.result_bytes, CARD_REPORT);
        assert_eq!(u64::from(walk_engine.limits.core.tasks.delegates), CARD_DELEGATES);
        assert_eq!(
            u64::from(walk_engine.limits.core.people.amendment_bytes),
            stock.jig_value("people.amendment_bytes")
        );
        let story_engine = documents::settings::configuration(story());
        assert_eq!(story_engine.limits.core.tasks.spec_bytes, 2048);
        assert_eq!(story_engine.limits.core.people.amendment_bytes, 2048);
    }
}
