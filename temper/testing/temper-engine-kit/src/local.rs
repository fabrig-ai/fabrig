//! An owned, managed or fake Forgejo's start at domain level: its handover file, its restart from the records it
//! kept, and the first repository a person asks at its set up (`temper_engine_domain_world::forge_setup`), without
//! HTTP. The forge is kept as a record of its own and starts as the setup coordinator decides.
use crate::{D, Record, SetUpAnswer};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

/// The number of the forge these words keep: a deployment's own forge is 1.
pub const LOCAL: u16 = 2;

impl D {
    /// An owned forge of a box is kept, with `handover` the admin's token its preparation left in the handover
    /// file, or no file; the forge starts: the number it has. A forge kept so asks a person's set up, which the
    /// box offers while it is not set up.
    pub fn owned_box_forge(&mut self, handover: Option<&str>) -> u16 {
        self.world.under_the_box();
        self.world.handover_file(LOCAL, handover.map(str::as_bytes));
        self.keep_local(forge_top::Mode::Owned, true)
    }

    /// A managed forge kept before, whose records hold no admin token, is started again: the number it has.
    pub fn managed_forge_restarted(&mut self) -> u16 {
        self.keep_local(forge_top::Mode::Managed, false)
    }

    /// A fake forge is kept, with its seeded repositories, one for each name, numbered from 1 and owned by the admin
    /// whose token its handover file holds: the number it has.
    pub fn fake_forge(&mut self, repositories: &[&str]) -> u16 {
        let admin = self.forgejo_user("fake-admin", true);
        let token = self.forgejo_token(admin, "handover");
        for (at, name) in repositories.iter().enumerate() {
            let id = u32::try_from(at + 1).expect("a few repositories");
            self.world.forgejo_seeded(admin, name.as_bytes(), id);
        }
        self.world.seeded_repositories(LOCAL, repositories.len() as u64);
        self.world.handover_file(LOCAL, Some(token.as_bytes()));
        self.keep_local(forge_top::Mode::Fake, false)
    }

    /// A person asks the owned forge's set up, with a first repository `org`/`repository`, which the playground's
    /// main or the sample's hello and test fill beside the starter: the answer they see. The box's preparation leaves
    /// a fresh admin's token in the handover file first.
    pub fn set_up_first(
        &mut self,
        forge: u16,
        org: &str,
        repository: &str,
        playground: bool,
        sample: bool,
    ) -> SetUpAnswer {
        let admin = self.forgejo_user("box-admin", true);
        let token = self.forgejo_token(admin, "handover");
        self.world.handover_file(forge, Some(token.as_bytes()));
        let first = forge_top::SetUpFirst::Empty {
            org: org.as_bytes().into(),
            repository: repository.as_bytes().into(),
            playground,
            sample,
        };
        let ask = forge_top::Ask::SetUp { forge: forge_top::Making::Kept(forge), first };
        match self.apply(engine::Application::Forge(ask), None) {
            engine::ApplicationAnswer::SetUp(answer) => answer,
            answer => panic!("a set up's answer: {answer:?}"),
        }
    }

    /// The forge's handover file cannot be read: the kernel refuses it with `errno`. Told before the forge is kept.
    pub fn handover_unreadable(&mut self, forge: u16, errno: i32) {
        self.world.handover_unreadable(forge, errno);
    }

    /// The forge's handover file cannot be removed: the kernel refuses it with `errno`. Told before the forge is
    /// kept.
    pub fn handover_removal_fails(&mut self, forge: u16, errno: i32) {
        self.world.handover_removal_fails(forge, errno);
    }

    /// Whether the forge's handover file is still there.
    #[must_use]
    pub fn handover_present(&self, forge: u16) -> bool {
        self.world.handover_present(forge)
    }

    /// The deployment restarts over its store and its forge, as its process does: what the forges kept is read
    /// again, and the forges start again.
    pub fn restart(&mut self) {
        self.world.restart_same();
        crate::hello(&mut self.world, self.spend);
        self.run_until_quiet();
    }

    /// The forge `LOCAL` is kept as a record of its own, and the deployment restarts to find it.
    fn keep_local(&mut self, mode: forge_top::Mode, asked: bool) -> u16 {
        assert!(self.world.root.forge_record(LOCAL).is_none(), "one local forge for a story");
        self.world.start_locally(LOCAL);
        let record = forge_top::ForgeRecord {
            link_client: None,
            number: LOCAL,
            kind: forge_top::Kind::Forgejo,
            mode,
            state: forge_top::ForgeState::Kept,
            place: forge_top::Place {
                api: forge_top::Address { host: b"forge.example".as_slice().into(), port: 443, tls: None },
                git: Box::new([]),
                web: None,
            },
            read_only: false,
            bot: forge_top::Bot {
                login: forge_top::BOT_LOGIN.into(),
                name: b"temper".as_slice().into(),
                email: forge_top::BOT_EMAIL.into(),
            },
            asked,
            first: None,
            git_program: None,
            person: None,
        };
        let row = Box::new(forge_top::Stored::Forge(record));
        self.world.store.seed(Box::new([Record::Forge { row }]), Box::new([]));
        self.restart();
        LOCAL
    }
}
