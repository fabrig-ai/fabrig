//! Whiteboard's browser host (temper/docs/design/playground.md, 4 and 5).
use crate::{Fakes, Links, Start, documents, stories, story};
use core::net::SocketAddr;
use serde_json::{Value, json};
use skein_lib::Wall;
use std::{cell::RefCell, rc::Rc, sync::OnceLock};
use temper_fake::{
    forge, llm,
    whiteboard::{self, Screenplay},
};

const KEY_FILE: &str = "/setup/llm.key";

/// The checked screenplay, expanded once per process: it is a constant, and each start, reseed and
/// restart of a numbered forge reads it again.
pub(crate) fn screenplay() -> &'static Screenplay {
    static SCREENPLAY: OnceLock<Screenplay> = OnceLock::new();
    SCREENPLAY.get_or_init(|| whiteboard::load().expect("checked Whiteboard screenplay"))
}

pub(super) fn configuration(bytes: &[u8]) -> documents::Configuration {
    let screenplay = screenplay();
    let (deployment, _) = configure(bytes, screenplay);
    deployment
}

fn configure(bytes: &[u8], screenplay: &Screenplay) -> (documents::Configuration, llm::Document) {
    let document: Value = serde_json::from_slice(bytes).expect("Whiteboard deployment");
    let catalogue = &document["world_settings"]["llm"];
    let [provider] = catalogue["providers"].as_array().expect("browser providers").as_slice() else {
        panic!("one scripted provider");
    };
    let [endpoint] = catalogue["endpoints"].as_array().expect("browser endpoints").as_slice() else {
        panic!("one scripted endpoint");
    };
    let models: Vec<_> = catalogue["models"]
        .as_array()
        .expect("browser models")
        .iter()
        .map(|model| json!({"name":model["name"], "window":model["window"], "output":model["output"]}))
        .collect();
    let llm = json!({"listen":endpoint["address"], "key":KEY_FILE, "tls":null, "models":models,
        "asked":[], "cued":[], "otherwise":[]});
    let llm = llm::Document::decode_with_scripts(
        &serde_json::to_vec(&llm).expect("LLM host document"),
        Some(screenplay.scripts()),
    )
    .expect("checked Whiteboard LLM at the browser's endpoint");
    let provider = u32::try_from(provider["number"].as_u64().expect("scripted provider")).expect("provider number");
    let mut deployment = documents::configuration::whiteboard(document, llm.listen(), llm.longest_reply());
    deployment.demo = Some(temper_service::settings::Demo {
        provider,
        key_file: llm.key().into(),
        story: screenplay.story().clone(),
        cues: llm.asked().iter().map(|script| script.cue.clone()).collect(),
    });
    (deployment, llm)
}

pub(super) fn start(bytes: &[u8], seed: u64, wall: Wall, address: SocketAddr) -> Start {
    let screenplay = screenplay();
    let (mut deployment, llm) = configure(bytes, screenplay);
    deployment.forge = address;
    let path = story::handover_path(&deployment, screenplay.story());
    let admin_token = [b"/setup/".as_slice(), &path].concat();
    let (transport, peer) = forge_peer(&deployment, screenplay, &admin_token, seed, None);
    let seeds = documents::seeds(seed);
    // One model connection per agent, beside the engine's catalogue and Ask calls.
    let model_connections = deployment.limits.checkout.workspaces.checked_add(2).expect("Whiteboard model connections");
    let llm =
        llm::peer_with_connections(&llm, documents::KEY, seeds.llm, model_connections).expect("Whiteboard LLM peer");
    Start { seed, wall, deployment, fakes: Fakes { llm, forge: transport, peer, issuer: None }, links: Links::Print }
}

/// Serve the already laid forge at its numbered handover, after the old peer has ended.
/// Keep the same inspection handle for HTTP and Git.
#[must_use]
pub fn restart_forge(handover: &[u8]) -> skein_fake_peers::forge::Peer {
    let parameters = crate::programs::parameters();
    let screenplay = screenplay();
    forge_peer(&parameters.deployment, screenplay, handover, parameters.seed, Some(parameters.forge)).1
}

fn forge_peer(
    deployment: &documents::Configuration,
    screenplay: &Screenplay,
    admin_token: &[u8],
    seed: u64,
    transport: Option<temper_fake_git::Typed>,
) -> (temper_fake_git::Typed, skein_fake_peers::forge::Peer) {
    let address = deployment.forge;
    let forge = screenplay.forge(address, admin_token).expect("checked Whiteboard forge at the host's address");
    let wire = documents::configuration::whiteboard_forge_wire(deployment.limits.checkout.workspaces);
    let mut bounds = forge::limits().limits;
    // The 58 seed paths and the tours' changes share the tree with
    // generated goal and review files.
    bounds.files = 96;
    // Checked against the Git wire's worst-case base64 tree. Whiteboard's
    // 12 KiB tool payloads and the screenplay's files fit under this cap.
    bounds.content_bytes = 16 << 10;
    // Retain CI for the change heads, their repairs and merges into goal and landing branches.
    bounds.statuses = 128;
    bounds.calls = wire.calls;
    let forge_seed = documents::seeds(seed).forge;
    let (state, mut table) = forge.seed_with_limits(forge_seed, bounds);
    table.base = format!("http://{address}").into_bytes().into();
    let transport = transport.unwrap_or_else(|| temper_fake_git::Typed::new(Rc::new(RefCell::new(state)), &table));
    let mut peer = skein_fake_peers::forge::Peer::new(
        forge.listen(),
        temper_fake::limits::peer_with_connections(wire.connections),
        table,
        wire,
        Rc::clone(&transport.forge),
        forge_seed,
    )
    .expect("Whiteboard forge peer")
    .without_records();
    forge::setup(peer.setup_mut(), &stories::admin_token(seed));
    (transport, peer)
}

/// A new start gets the same repository seed, not the previous project's history.
pub(crate) fn reseed(parameters: &crate::programs::Parameters, forge: &mut skein_fake_peers::forge::Forge) {
    let screenplay = screenplay();
    let address = parameters.deployment.forge;
    let document = screenplay.forge(address, b"/setup/admin_token").expect("checked Whiteboard forge");
    *forge = document.seed_with_limits(documents::seeds(parameters.seed).forge, forge.config.limits).0;
}

#[cfg(test)]
#[path = "../tests/whiteboard.rs"]
mod tests;
