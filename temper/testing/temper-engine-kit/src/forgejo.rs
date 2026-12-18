//! A connected Forgejo at domain level: the fake forge's users and tokens, and the pasted tokens a person connects
//! or replaces them by (`temper_engine_domain_world::forge_setup`), without HTTP.
use crate::D;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

/// The API token's item code in a pasted bundle, and the git token's.
const API: u16 = 2;
const GIT: u16 = 3;

impl D {
    /// A user of the fake Forgejo: its id. Users are enabled with the first.
    pub fn forgejo_user(&mut self, login: &str, admin: bool) -> u64 {
        self.world.forgejo_user(login.as_bytes(), admin)
    }

    /// An access token of the user, called `name`: made on the fake Forgejo, its secret.
    pub fn forgejo_token(&mut self, user: u64, name: &str) -> String {
        let secret = self.world.forgejo_token(user, name.as_bytes());
        String::from_utf8(secret).expect("a token secret is text")
    }

    /// The fake Forgejo no longer knows the token.
    pub fn revoke(&mut self, token: &str) {
        self.world.forgejo_revoke(token.as_bytes());
    }

    /// A person pastes the API and git tokens to connect a new Forgejo: the forge made for them, once the deployment
    /// is quiet. Its row shows whether it connected.
    pub fn connect_forgejo(&mut self, api: &str, git: &str) -> u16 {
        let place = forge_top::Place {
            api: forge_top::Address { host: Box::from(b"api.forgejo.test".as_slice()), port: 443, tls: None },
            git: Box::from(b"forgejo.test".as_slice()),
            web: Some(Box::from(b"https://forgejo.test".as_slice())),
        };
        let forge = forge_top::Making::New(forge_top::ForgeAsk::Connected { place, git_program: None });
        let carried = self.carry_tokens(Some(api), Some(git));
        let before = self.forge_numbers();
        let ask = forge_top::Ask::Connect { forge, how: forge_top::How::ForgejoTokens };
        let answer = self.apply(engine::Application::Forge(ask), Some(carried));
        assert!(
            matches!(answer, engine::ApplicationAnswer::Connect(forge_top::ConnectAnswer::Connecting)),
            "the tokens were taken: {answer:?}"
        );
        let made: Vec<u16> = self.forge_numbers().into_iter().filter(|forge| !before.contains(forge)).collect();
        let [forge] = made.as_slice() else { panic!("one forge was made by the tokens: {made:?}") };
        *forge
    }

    /// A person replaces the forge's tokens by the ones pasted, either of them or both: the forge reconnects as the
    /// user they answer as, or keeps its connection with the reason on its row.
    pub fn replace_tokens(&mut self, forge: u16, api: Option<&str>, git: Option<&str>) {
        let carried = self.carry_tokens(api, git);
        let answer = self.apply(engine::Application::Forge(forge_top::Ask::Replace { forge }), Some(carried));
        assert!(
            matches!(answer, engine::ApplicationAnswer::Connect(forge_top::ConnectAnswer::Connecting)),
            "the replacement was taken: {answer:?}"
        );
    }

    /// The pasted bundle of the tokens, kept for a request to carry.
    fn carry_tokens(&mut self, api: Option<&str>, git: Option<&str>) -> jig_domain_core::Carried {
        let mut items = Vec::new();
        for (code, token) in [(API, api), (GIT, git)] {
            if let Some(token) = token {
                items.push((code, token.as_bytes()));
            }
        }
        let pasted = temper_protocol_records::encode_pasted(&items).expect("pasted tokens");
        let (number, digest) = self.world.setup.carry(pasted.expose());
        jig_domain_core::Carried { number, digest }
    }
}
