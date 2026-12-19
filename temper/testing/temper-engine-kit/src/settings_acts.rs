//! An owner's change of the deployment's settings, as the settings page offers it, and the newest revision.
use crate::{D, TICKS};
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::settings::{self as core_settings, Item};
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::forge_routes::Until;
use temper_engine_domain_world::kinds;

impl D {
    /// The newest revision of the deployment's settings.
    pub fn settings_revision(&self) -> u32 {
        kinds::revision(&self.world.store.rows)
    }

    /// The owner changes the settings by `items` against the newest revision, as the settings page does: the
    /// revision it made, or where the change is refused, the refusal's words, which leave the revision as it was.
    pub fn change_settings(&mut self, items: Vec<Item>) -> Result<u32, String> {
        let against = self.settings_revision();
        let key = self.next_key();
        let items: Box<[Item]> = items.into();
        let kinds = kinds::decoded(&items);
        let change = Box::new(core_settings::Change { against, items, running: core_settings::Running::Stays });
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        let before = self.world.web_replies.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in, key: [key; 16] },
                ApplicationScope::Deployment,
                Op::ChangeSettings {
                    against,
                    digest: [key; 32],
                    projects: core_settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds,
        }));
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::SettingsChanged { revision })) => {
                    let revision = *revision;
                    self.world.until(Until::Ready);
                    self.run_until_quiet();
                    return Ok(revision);
                }
                Some(people::Reply::Outcome(people::Outcome::Refused(why))) => return Err(format!("{why:?}")),
                Some(people::Reply::Refused(why)) => return Err(format!("{why:?}")),
                Some(reply) => panic!("the change of the settings got {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("the change of the settings got no outcome");
    }
}
