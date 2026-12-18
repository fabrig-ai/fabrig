//! What an adoption leaves in the roster: the collaborators the forge listed, seeded into the project's roles.
use crate::{ApplicationOutcome, D, Record, people};
use skein_fake_forge_domain::{self as fake, api as raw};
use temper_engine_domain_forge as forge_top;

impl D {
    /// The user of the fake Forgejo is given `permission` on its repository `full` ("owner/name"): a collaborator
    /// an adoption of it then lists.
    pub fn forgejo_collaborate(&mut self, full: &str, user: u64, permission: raw::Permission) {
        fake::grant(&mut self.world.fake, full.as_bytes(), user, permission);
    }

    /// A person adopts the repository `owner`/`name` of the managed Forgejo as the home of a new project of its own:
    /// the project's number and the answer they see.
    pub fn adopt_forgejo_project(&mut self, forge: u16, owner: &str, name: &str) -> (u32, ApplicationOutcome) {
        self.adoption(forge, b"forgejo.test", owner, name)
    }

    /// The roles the project's roster holds for people who are forge users, as pairs of the forge user's id and
    /// their role, by user. A person who is no forge user is not listed.
    #[must_use]
    pub fn forge_user_roles(&self, project: u32) -> Vec<(u64, people::Role)> {
        let mut users = std::collections::BTreeMap::new();
        let mut holdings = Vec::new();
        for row in self.world.store.rows.values() {
            match row {
                Record::Core(jig_domain_core::Record::People(people::Stored::Person { number, identity })) => {
                    if let Some((_, user)) = forge_top::key_user(&identity.key) {
                        users.insert(*number, user);
                    }
                }
                Record::Core(jig_domain_core::Record::People(people::Stored::Roles {
                    project: of,
                    holdings: held,
                })) if *of == project => {
                    holdings.extend(held.iter().copied());
                }
                _ => {}
            }
        }
        let mut roles: Vec<(u64, people::Role)> =
            holdings.iter().filter_map(|holding| Some((*users.get(&holding.person)?, holding.role))).collect();
        roles.sort_by_key(|(user, _)| *user);
        roles
    }
}
