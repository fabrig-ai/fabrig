//! Installation state kept on the wall clock (testing/fakes/github.md, 1.7).
use super::{Grant, Installation, Installations, Issued, Kind, LOGIN_BYTES, Reach, Scope, TOKEN_BYTES};
use crate::image::{
    Refusal,
    codec::{Encoder, count, data, flag, num, small},
};
use crate::{Limits, app::App};
use skein_lib::{List, Reader, Rng, Secret, Wall, usize_of};
impl Installations {
    pub(crate) fn encode_image(&self, out: &mut Encoder) {
        out.num(self.rng.state());
        out.num(self.next);
        out.num(self.minted);
        out.num(self.now.as_nanos());
        out.num(u64::from(self.rows.len()));
        for row in self.rows.iter().flatten() {
            out.num(row.id);
            out.num(row.account);
            out.bytes(&row.login);
            out.flag(row.kind == Kind::Organization);
            match &row.reach {
                Reach::All => out.flag(false),
                Reach::Listed(ids) => {
                    out.flag(true);
                    out.num(u64::from(ids.len()));
                    for id in ids {
                        out.num(u64::from(*id));
                    }
                }
            }
            out.flag(row.suspended);
            out.num(row.created.as_nanos());
            out.strings(row.withheld.as_slice());
        }
        out.num(u64::from(self.tokens.len()));
        for token in self.tokens.iter().flatten() {
            out.bytes(token.secret.expose());
            out.num(token.grant.installation);
            out.tag(match token.grant.scope {
                Scope::Full => 0,
                Scope::Contents => 1,
                Scope::Workflows => 2,
            });
            out.num(token.expires.as_nanos());
            out.num(token.mint);
        }
    }
    pub(crate) fn decode_image(
        &self,
        input: &mut Reader<'_>,
        limits: &Limits,
        app: &App,
        has_withheld: bool,
    ) -> Result<Self, Refusal> {
        let rng = Rng::new(num(input, "installation rng")?);
        let next = num(input, "next installation")?;
        let minted = num(input, "mint count")?;
        let now = Wall::from_nanos(num(input, "installation clock")?);
        let mut restored = Self::with_life(&limits.installations, 0, self.life);
        restored.rng = rng;
        restored.next = next;
        restored.minted = minted;
        restored.now = now;
        if next == 0 {
            return Err(Refusal::Malformed("next installation"));
        }
        let length = count(input, limits.installations.installations, "installations")?;
        let mut prior = 0;
        for _ in 0..length {
            let id = num(input, "installation id")?;
            if id <= prior || id >= next {
                return Err(Refusal::Malformed("installation id"));
            }
            prior = id;
            let account = num(input, "installation account")?;
            let login = data(input, LOGIN_BYTES, "installation login")?;
            if login.is_empty() {
                return Err(Refusal::Malformed("installation login"));
            }
            let kind = if flag(input, "installation kind")? { Kind::Organization } else { Kind::User };
            let reach = if flag(input, "installation reach")? {
                let length = count(input, limits.installations.listed, "installation reach")?;
                let mut ids = List::with_capacity(length);
                for _ in 0..length {
                    ids.push(small(input, "reach repository")?).expect("admitted reach");
                }
                Reach::Listed(ids)
            } else {
                Reach::All
            };
            let suspended = flag(input, "installation suspension")?;
            let created = Wall::from_nanos(num(input, "installation created")?);
            let mut row = Installation {
                id,
                account,
                login,
                kind,
                reach,
                suspended,
                created,
                withheld: List::with_capacity(limits.github.inner),
            };
            if has_withheld {
                let names = count(input, limits.github.inner, "withheld permissions")?;
                for _ in 0..names {
                    let name = data(input, usize_of(limits.github.string_bytes), "withheld permission")?;
                    if app.access(&name).is_none() || !row.holds(&name) {
                        return Err(Refusal::Malformed("withheld permission"));
                    }
                    row.withheld.push(name).expect("admitted permission count");
                }
            }
            restored.rows.push(Some(row)).expect("admitted installations");
        }
        let length = count(input, limits.installations.tokens, "installation tokens")?;
        let mut prior = 0;
        for _ in 0..length {
            let secret = Secret::new(data(input, TOKEN_BYTES, "installation token")?);
            let installation = num(input, "token installation")?;
            if restored.get(installation).is_none() {
                return Err(Refusal::Malformed("token installation"));
            }
            let scope = match input.u8() {
                Some(0) => Scope::Full,
                Some(1) => Scope::Contents,
                Some(2) if has_withheld => Scope::Workflows,
                Some(_) | None => return Err(Refusal::Malformed("token scope")),
            };
            let expires = Wall::from_nanos(num(input, "token expiry")?);
            let mint = num(input, "token mint")?;
            if mint <= prior || mint > minted || secret.len() != TOKEN_BYTES {
                return Err(Refusal::Malformed("token mint"));
            }
            prior = mint;
            restored
                .tokens
                .push(Some(Issued { secret, grant: Grant { installation, scope }, expires, mint }))
                .expect("admitted tokens");
        }
        Ok(restored)
    }
}
