//! The owner's forge account, linked, so an approval on the forge counts for a rule that asks the owner's.
use crate::{D, Way};

/// The forge the deployment's seed project is on.
const FORGE: u16 = 1;

impl D {
    /// The forge has a user named `login`, linked to the deployment's owner: returns the user, whose approval of a
    /// pull counts as the owner's. A user the forge has first as the bot is made here too.
    pub fn link_an_owner(&mut self, login: &str) -> u64 {
        let _bot = self.forgejo_user("bot", false);
        let user = self.forgejo_user(login, false);
        self.forge_web(FORGE, "https://forgejo.test");
        self.keep_link_client(FORGE, "link-client");
        let owner = self.owner();
        self.link_forge_account(owner, FORGE, user);
        user
    }
}

/// A project way whose one task is a change built by an implementer.
const COORDINATE: &[u8] = br#"headline = "Coordinate"
start = "change"
[tasks.change]
executor = "change"
producer = "build"
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n";

impl D {
    /// Commit the project's `ways.toml` `rules`, which must offer and default to `coordinate`, with that way: a
    /// change built by an implementer, and its charter. Returns the way to start changes by.
    pub fn add_rules(&mut self, rules: &[u8]) -> Way {
        self.add_way(&[
            (b".temper/ways.toml", rules),
            (b".temper/ways/coordinate.toml", COORDINATE),
            (b".temper/charters/implementer.md", BUILD),
        ]);
        Way::project("coordinate")
    }
}
