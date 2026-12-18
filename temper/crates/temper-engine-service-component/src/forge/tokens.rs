//! Runtime bot identities and GitHub git tokens (temper/docs/design/protocol/forge/engine.md, 1).
use crate::{engine::Engine, settings};
use skein_forge_connection::Account;
use skein_lib::{Duration, Secret, Wall};
use temper_engine_domain as root;
pub use temper_engine_service_vocabulary::forge::tokens::*;

pub(crate) fn identity(engine: &mut Engine, forge: u16, token: Secret) {
    let Some(state) = engine.values.tokens.forges.get(&forge) else { return };
    let identity = settings::Identity {
        number: state.number,
        forge,
        token,
        login: state.login.clone(),
        author: state.author.clone(),
    };
    let value = crate::translate::identity(&identity, &engine.workers.encoding.limits).expect("kept identity bounds");
    let generation = engine.values.identities.put(identity.number, value);
    engine.events.push(root::Event::Credential {
        number: identity.number,
        generation,
        valid: Duration::from_nanos(u64::MAX),
    });
}
pub(crate) fn token(
    engine: &mut Engine,
    forge: u16,
    installation: u64,
    account: Account,
    token: Secret,
    expires: Wall,
) {
    crate::setup::lifecycle::installation_account(engine, forge, installation, &account);
    let entry = Entry { account: account.id, login: account.login, token, expires };
    if engine.values.tokens.token(forge, installation, entry) {
        announce(engine, forge);
    }
}
pub(crate) fn removed(engine: &mut Engine, forge: u16, installation: u64) {
    if engine.values.tokens.removed(forge, installation) {
        announce(engine, forge);
    }
}
pub(crate) fn accepted(engine: &mut Engine, forge: u16, accepted: &[u64]) {
    if engine.values.tokens.accepted(forge, accepted) {
        announce(engine, forge);
    }
}
pub(crate) fn connected(engine: &mut Engine, forge: u16) {
    if engine.values.tokens.connected(forge) {
        announce(engine, forge);
    }
}
fn announce(engine: &mut Engine, forge: u16) {
    let state = engine.values.tokens.forges.get_mut(&forge).expect("kept GitHub forge");
    let limits = &engine.workers.encoding.limits;
    let fold = state.announce();
    let valid = fold.valid(engine.env.wall);
    let rows = engine.forge_records.rows.forge(forge).expect("connected App records");
    let slug = rows.get(temper_protocol_records::Item::AppSlug).expect("connected slug");
    let id = skein_forge_setup::item::user(rows.get(temper_protocol_records::Item::User).expect("connected User"))
        .expect("valid User")
        .get();
    let value = crate::translate::github_identity(fold.entries, &state.login, &state.author, slug, id, limits)
        .expect("startup checks identity bounds");
    let number = state.number;
    let generation = engine.values.identities.put(number, value);
    engine.events.push(root::Event::Credential { number, generation, valid });
}
