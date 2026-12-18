//! A person's Forgejo link in the domain world, without HTTP.
//!
//! The world plays what the routing does around `LinkStart` and `LinkFinish` (`clients/person_link.rs` in
//! `temper-engine-service-component`), cut down: a start answers the forge's authorize address, a person's
//! authorization on the forge is a call on the world that mints a code bound to that person and a user of the fake
//! forge, and a finish trades an unspent code for that user, once.
use crate::forge_routes::World;
use std::collections::BTreeMap;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

/// What a code was minted for.
struct Code {
    person: u64,
    user: u64,
    spent: bool,
}

/// The codes the forge has given, by their text, and the starts it has answered.
#[derive(Default)]
pub struct Links {
    codes: BTreeMap<Box<[u8]>, Code>,
    starts: u64,
}

impl World {
    /// The person authorizes temper on the forge as `user`, a user of the fake forge: the code the forge gives them.
    pub fn authorize(&mut self, person: u64, forge: u16, user: u64) -> Box<[u8]> {
        assert!(self.fake.user(user).is_some(), "user {user} of the fake forge");
        let code: Box<[u8]> = format!("code-{forge}-{}", self.links.codes.len() + 1).into_bytes().into();
        self.links.codes.insert(code.clone(), Code { person, user, spent: false });
        code
    }

    /// The root asks for the forge's authorize address: the place's browser address, as the routing builds it.
    pub(crate) fn link_start(
        &mut self,
        forge: u16,
        request: skein_lib::Token,
        client: &[u8],
        place: &forge_top::Place,
    ) {
        self.links.starts += 1;
        let answer = match &place.web {
            Some(web) => forge_top::LinkStart::Address(
                format!(
                    "{}/login/oauth/authorize?client_id={}&state=start-{}",
                    String::from_utf8_lossy(web),
                    String::from_utf8_lossy(client),
                    self.links.starts
                )
                .into_bytes()
                .into(),
            ),
            None => forge_top::LinkStart::NoWeb,
        };
        let event = forge_top::Event::LinkStarted { forge, request, answer };
        self.events.push_back(engine::Event::Forge(Box::new(event)));
    }

    /// The root trades a code for the user it was minted for: the fake forge's user, once, for the person it was
    /// given to.
    pub(crate) fn link_finish(&mut self, forge: u16, request: skein_lib::Token, person: u64, code: &[u8]) {
        let answer = match self.links.codes.get_mut(code) {
            Some(held) if held.person == person && !held.spent => match self.fake.user(held.user) {
                Some(user) => {
                    held.spent = true;
                    forge_top::LinkEvidence::User { person, user: user.id, login: user.login.clone() }
                }
                None => forge_top::LinkEvidence::Unknown,
            },
            _ => forge_top::LinkEvidence::Unknown,
        };
        let event = forge_top::Event::LinkFinished { forge, request, answer };
        self.events.push_back(engine::Event::Forge(Box::new(event)));
    }
}
