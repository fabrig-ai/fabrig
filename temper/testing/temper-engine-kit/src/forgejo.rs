//! A connected Forgejo at domain level: the fake forge's users and tokens, and the pasted tokens a person connects
//! or replaces them by (`temper_engine_domain_world::forge_setup`), without HTTP.
use crate::{ApplicationOutcome, D, ForgeRefusal};
use skein_fake_forge_domain::api as raw;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

/// The admin token's item code in a pasted bundle.
const ADMIN: u16 = 1;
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

    /// An organization of the fake Forgejo, owned by the user `owner`: its id.
    pub fn forgejo_org(&mut self, name: &str, owner: u64) -> u64 {
        self.world.forgejo_org(name.as_bytes(), owner)
    }

    /// A repository `name` of the user `owner`, who holds its admin grant: its forge id.
    pub fn forgejo_repository(&mut self, owner: u64, name: &str) -> u64 {
        self.world.forgejo_repository(owner, name.as_bytes())
    }

    /// The user that owns the organization `name` of the fake Forgejo.
    #[must_use]
    pub fn forgejo_org_owner(&self, name: &str) -> Option<u64> {
        self.world.forgejo_org_owner(name.as_bytes())
    }

    /// Whether the fake Forgejo has the repository `full` ("owner/name").
    #[must_use]
    pub fn forgejo_has(&self, full: &str) -> bool {
        self.world.forgejo_has(full.as_bytes())
    }

    /// The paths of the files on main of the fake Forgejo's repository `full`, in order.
    #[must_use]
    pub fn forgejo_files(&self, full: &str) -> Vec<String> {
        let mut paths: Vec<String> = self
            .world
            .forgejo_files(full.as_bytes())
            .iter()
            .map(|path| String::from_utf8_lossy(path).into_owned())
            .collect();
        paths.sort();
        paths
    }

    /// The paths of the files on main of the fake Forgejo's repository `full`, in the order its commits added them
    /// (those of one commit by name).
    #[must_use]
    pub fn forgejo_added(&self, full: &str) -> Vec<String> {
        self.world
            .forgejo_added(full.as_bytes())
            .iter()
            .map(|path| String::from_utf8_lossy(path).into_owned())
            .collect()
    }

    /// The content of the file on main of the fake Forgejo's repository `full`.
    #[must_use]
    pub fn forgejo_file(&self, full: &str, path: &str) -> Option<Vec<u8>> {
        self.world.forgejo_file(full.as_bytes(), path.as_bytes())
    }

    /// What the user `login` holds on the fake Forgejo's repository `full`.
    #[must_use]
    pub fn forgejo_grant(&self, full: &str, login: &str) -> raw::Permission {
        self.world.forgejo_grant(full.as_bytes(), login.as_bytes())
    }

    /// The urls of the hooks on the fake Forgejo's repository `full`.
    #[must_use]
    pub fn forgejo_hooks(&self, full: &str) -> Vec<String> {
        self.world.forgejo_hooks(full.as_bytes()).iter().map(|url| String::from_utf8_lossy(url).into_owned()).collect()
    }

    /// The url the managed forge's hooks call: its listener's.
    #[must_use]
    pub fn forgejo_listener(&self, forge: u16) -> String {
        String::from_utf8_lossy(&self.world.forgejo_listener(forge)).into_owned()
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

    /// A person pastes an admin's token to connect a new managed Forgejo, perhaps with a first repository
    /// (org, repository, runner label): the forge made for them, once the deployment is quiet. Its row shows whether
    /// it connected.
    pub fn connect_managed(&mut self, admin_token: &str, first: Option<(&str, &str, &str)>) -> u16 {
        let (answer, made) = self.ask_managed(admin_token, first);
        assert!(matches!(answer, forge_top::ConnectAnswer::Connecting), "the token was taken: {answer:?}");
        let [forge] = made.as_slice() else { panic!("one forge was made by the token: {made:?}") };
        *forge
    }

    /// The same, for a connect the root refuses at once: why. No forge is made.
    pub fn connect_managed_refused(&mut self, admin_token: &str, first: Option<(&str, &str, &str)>) -> ForgeRefusal {
        let (answer, made) = self.ask_managed(admin_token, first);
        let forge_top::ConnectAnswer::Refused(why) = answer else { panic!("the token was refused: {answer:?}") };
        assert!(made.is_empty(), "a refused connect makes no forge: {made:?}");
        why
    }

    fn ask_managed(
        &mut self,
        admin_token: &str,
        first: Option<(&str, &str, &str)>,
    ) -> (forge_top::ConnectAnswer, Vec<u16>) {
        let place = forge_top::Place {
            api: forge_top::Address { host: Box::from(b"api.forgejo.test".as_slice()), port: 443, tls: None },
            git: Box::from(b"forgejo.test".as_slice()),
            web: Some(Box::from(b"https://forgejo.test".as_slice())),
        };
        let forge = forge_top::Making::New(forge_top::ForgeAsk::Managed { place, git_program: None });
        let first = first.map(|(org, repository, label)| forge_top::FirstAsk {
            org: org.as_bytes().into(),
            repository: repository.as_bytes().into(),
            label: label.as_bytes().into(),
        });
        let pasted =
            temper_protocol_records::encode_pasted(&[(ADMIN, admin_token.as_bytes())]).expect("a pasted token");
        let (number, digest) = self.world.setup.carry(pasted.expose());
        let carried = jig_domain_core::Carried { number, digest };
        let before = self.forge_numbers();
        let ask = forge_top::Ask::Connect { forge, how: forge_top::How::ForgejoAdmin { first } };
        let answer = self.apply(engine::Application::Forge(ask), Some(carried));
        let engine::ApplicationAnswer::Connect(answer) = answer else { panic!("a connect's answer: {answer:?}") };
        let made = self.forge_numbers().into_iter().filter(|forge| !before.contains(forge)).collect();
        (answer, made)
    }

    /// A person adopts the repository `owner`/`name` of the managed Forgejo as the home of a new project of its own:
    /// the answer they see, once the deployment is quiet.
    pub fn adopt_forgejo(&mut self, forge: u16, owner: &str, name: &str) -> ApplicationOutcome {
        self.adoption(forge, b"forgejo.test", owner, name).1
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
