//! Stories compiled as data (temper/docs/design/playground.md, 5.1–5.4).
use crate::{Fakes, Links, Start, documents};
use core::net::SocketAddr;
use skein_lib::Wall;
use temper_fake::{credential, forge, llm};

/// A deployment and its scripted neighbours.
pub struct Story {
    pub name: &'static str,
    pub deployment: &'static [u8],
    kind: Kind,
}

enum Kind {
    Widget,
    Whiteboard,
}

/// The explicit Widget fixture also exports its documents for lower-tier tests.
pub struct Widget {
    story: Story,
    pub llm: &'static [u8],
    pub forge: &'static [u8],
}
impl core::ops::Deref for Widget {
    type Target = Story;
    fn deref(&self) -> &Story {
        &self.story
    }
}

/// The box's three Widget requests, paced for the browser.
pub const A: Widget = Widget {
    story: Story { name: "a", deployment: include_bytes!("../stories/a/deployment.json"), kind: Kind::Widget },
    llm: include_bytes!("../stories/a/llm.json"),
    forge: include_bytes!("../stories/a/forge.json"),
};

/// The checked Whiteboard screenplay, with the browser's own deployment.
pub const WHITEBOARD: Story = Story {
    name: "whiteboard",
    deployment: include_bytes!("../stories/whiteboard/deployment.json"),
    kind: Kind::Whiteboard,
};

mod whiteboard;
pub use whiteboard::restart_forge as restart_whiteboard_forge;
pub(crate) use whiteboard::{reseed as reseed_whiteboard_forge, screenplay as whiteboard_screenplay};

/// Story A's model catalogue.
pub const A_CATALOGUE: &[u8] = include_bytes!("../stories/a/catalogue.json");

/// The kept Whiteboard arrival. Separate from `Story` so the worker does not link it.
pub const WHITEBOARD_RECORDING: &[u8] = include_bytes!("../stories/whiteboard/arrival.log");

/// The engine domain world's laid Whiteboard (temper/docs/design/protocol/setup/playground-laying.md, 6).
/// Separate from `Story` so the worker does not link it.
pub const WHITEBOARD_LAID: &[u8] = include_bytes!("../stories/whiteboard/laid.bin");

/// The frame offers Whiteboard; Widget is an explicit fixture.
#[must_use]
pub fn all() -> &'static [Story] {
    &[WHITEBOARD]
}

/// The story a start message names, by its `name`.
#[must_use]
pub fn named(name: &[u8]) -> Option<&'static Story> {
    if name == A.name.as_bytes() { Some(&A.story) } else { all().iter().find(|story| story.name.as_bytes() == name) }
}

/// The synthetic admin credential accepted by this story's forge peer.
#[must_use]
pub fn admin_token(seed: u64) -> [u8; 40] {
    credential::credential(documents::seeds(seed).forge, credential::ADMIN_TOKEN)
}

impl Story {
    #[must_use]
    pub fn configuration(&self) -> crate::documents::Configuration {
        match self.kind {
            Kind::Widget => {
                documents::configuration::story_a(serde_json::from_slice(self.deployment).expect("story document"))
            }
            Kind::Whiteboard => whiteboard::configuration(self.deployment),
        }
    }

    /// Decode the compiled documents and build the same peers as `temper fake`.
    #[must_use]
    pub fn start(&self, seed: u64, wall: Wall) -> Start {
        self.start_at(seed, wall, documents::FORGE)
    }

    /// Start the composition at the caller's forge address (temper/docs/design/playground.md, 4).
    #[must_use]
    pub fn start_at(&self, seed: u64, wall: Wall, address: SocketAddr) -> Start {
        if let Kind::Whiteboard = self.kind {
            return whiteboard::start(self.deployment, seed, wall, address);
        }
        let seeds = documents::seeds(seed);
        let llm = llm::Document::decode(A.llm).expect("compiled story's LLM document");
        let forge = forge::Document::decode(A.forge).expect("compiled story's forge document");
        let llm = llm::peer(llm::configuration(&llm, documents::KEY, seeds.llm)).expect("story's LLM peer");
        let token = admin_token(seed);
        let (mut peer, shared) = forge::peer(&forge, &token, seeds.forge).expect("story's forge peer");
        let (_, mut table) = forge.seed(seeds.forge);
        table.base = format!("http://{address}").into_bytes().into();
        let transport = temper_fake_git::Typed::new(shared.clone(), &table);
        if address != forge.listen() {
            peer = skein_fake_peers::forge::Peer::new(
                address,
                temper_fake::limits::peer(),
                table,
                forge::git_limits(),
                shared,
                seeds.forge,
            )
            .expect("story's forge peer at the caller's address")
            .without_records();
            forge::setup(peer.setup_mut(), &token);
        }
        let mut deployment = self.configuration();
        deployment.forge = address;
        Start {
            seed,
            wall,
            deployment,
            fakes: Fakes { llm, forge: transport, peer, issuer: None },
            links: Links::Print,
        }
    }
}

#[cfg(test)]
#[path = "tests/stories.rs"]
mod tests;
