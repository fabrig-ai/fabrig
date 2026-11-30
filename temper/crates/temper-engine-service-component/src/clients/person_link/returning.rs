//! The three pinned API calls; one socket at a time per browser return.
use super::{CODE_BYTES, Code, Links, SYMBOLS, Start, browser, fetch};
use alloc::boxed::Box;
use skein_io::{Addr, Request};
use skein_lib::{Env, List, Queue, Secret, Time, Token, bytes};
use skein_oauth as oauth;

const DISCOVERY: &[u8] = b"/.well-known/openid-configuration";
const KEYS: &[u8] = b"/login/oauth/keys";
pub(super) const TOKEN: &[u8] = b"/login/oauth/access_token";

pub(super) struct Return {
    pub(super) forge: u16,
    person: u64,
    pub(super) host: Box<[u8]>,
    endpoint: fetch::Endpoint,
    phase: Option<Phase>,
    pub(super) call: Option<Token>,
    pub(super) web: fetch::Web,
}

enum Phase {
    Discovery { identity: oauth::CheckIdentity, post: oauth::HttpRequest },
    Keys { identity: oauth::CheckIdentity, post: oauth::HttpRequest, issuer: Box<[u8]> },
    Token { identity: oauth::CheckIdentity, issuer: Box<[u8]>, keys: oauth::SigningKeys },
}

impl Links {
    // A matched start is spent, including when no API slot or endpoint is ready.
    pub(super) fn returned(
        &mut self,
        call: Token,
        start: Start,
        code: Secret,
        io: &mut Queue<Request>,
    ) -> Result<(), &'static [u8]> {
        if self.returns.len() == self.returns.capacity() {
            return Err(b"Too many exchanges are in progress.");
        }
        let Some(endpoint) = start.endpoint else { return Err(b"The forge's API isn't reachable.") };
        let (identity, post) = start
            .authorization
            .exchange(&code, start.deadline, &self.oauth)
            .or(Err(b"The authorization code could not be read.".as_slice()))?;
        let request = get(&endpoint, DISCOVERY, start.deadline);
        let Some(web) = fetch::Web::new(request, &endpoint, &self.fetch) else {
            return Err(b"The forge's API isn't reachable.");
        };
        let token = self.name();
        io.push(Request::Connect { owner: token, addr: Addr::Ip(endpoint.address) });
        assert!(
            self.returns
                .insert(
                    token,
                    Return {
                        forge: start.forge,
                        person: start.person,
                        host: start.host,
                        endpoint,
                        phase: Some(Phase::Discovery { identity, post }),
                        call: Some(call),
                        web,
                    }
                )
                .is_ok(),
            "return admitted"
        );
        Ok(())
    }

    pub(in crate::clients) fn abandon(&mut self, call: Token) {
        let mut found = None;
        for (token, active) in &self.returns {
            if active.call == Some(call) {
                found = Some(*token);
                break;
            }
        }
        if let Some(token) = found {
            self.returns.get_mut(&token).expect("matched return").call = None;
        }
    }

    pub(super) fn advance(
        &mut self,
        env: &Env<fetch::Limits>,
        stopping: bool,
        io: &mut Queue<Request>,
        replies: &mut Queue<(Token, Box<[u8]>)>,
    ) {
        if stopping {
            if !self.starts.is_empty() {
                self.starts = skein_lib::Map::with_capacity(self.starts.capacity());
            }
            if !self.codes.is_empty() {
                self.codes = skein_lib::Map::with_capacity(self.codes.capacity());
            }
        } else {
            self.expire(env.now);
        }
        if self.returns.is_empty() {
            return;
        }
        let mut tokens = List::with_capacity(self.returns.len());
        for (token, _) in &self.returns {
            tokens.push(*token).expect("admitted returns");
        }
        for token in tokens.into_boxed() {
            let mut active = self.returns.remove(&token).expect("live return");
            if (stopping || env.now >= active.web.deadline)
                && let Some(call) = active.call.take()
            {
                let page = if stopping {
                    browser::failure(active.forge, &active.host, b"temper is stopping.")
                } else {
                    browser::unknown(active.forge, &active.host)
                };
                replies.push((call, page));
            }
            if active.call.is_none() {
                active.phase = None;
                active.web.close(env, true, io);
            } else if !active.web.closing() {
                active.web.progress(env, io);
                if active.web.answer.is_some() || active.web.failure.is_some() {
                    active.web.close(env, false, io);
                }
            }
            active.web.close_progress(env, io);
            if !active.web.closed() {
                self.keep(token, active);
            } else if let Some(call) = active.call {
                self.read(active, call, env, io, replies);
            }
        }
    }

    fn read(
        &mut self,
        mut active: Return,
        call: Token,
        env: &Env<fetch::Limits>,
        io: &mut Queue<Request>,
        replies: &mut Queue<(Token, Box<[u8]>)>,
    ) {
        let phase = active.phase.take().expect("a live call has an exchange phase");
        let next = match active.web.answer.take() {
            Some(answer) if answer.evidence == oauth::HttpEvidence::Response && (200..300).contains(&answer.status) => {
                phase.read(&active, &answer.body, env.wall, &self.oauth)
            }
            Some(_) | None => Err(phase.failure()),
        };
        let failure = match next {
            Ok(Next::Request { phase, request }) => match fetch::Web::new(request, &active.endpoint, &self.fetch) {
                Some(web) => {
                    let token = self.name();
                    io.push(Request::Connect { owner: token, addr: Addr::Ip(active.endpoint.address) });
                    active.phase = Some(phase);
                    active.web = web;
                    self.keep(token, active);
                    return;
                }
                None => b"The forge's API isn't reachable.".as_slice(),
            },
            Ok(Next::User { user, login }) => {
                if let Some(page) = self.code(env.now, &active, user, login) {
                    replies.push((call, page));
                    return;
                }
                b"temper couldn't hold a finishing code just now.".as_slice()
            }
            Err(failure) => failure,
        };
        replies.push((call, browser::failure(active.forge, &active.host, failure)));
    }

    fn keep(&mut self, token: Token, active: Return) {
        assert!(self.returns.insert(token, active).is_ok(), "return owns a slot");
    }

    fn code(&mut self, now: Time, active: &Return, user: u64, login: Box<[u8]>) -> Option<Box<[u8]>> {
        if self.codes.len() == self.codes.capacity() {
            return None;
        }
        let mut value = [0_u8; CODE_BYTES];
        self.rng.fill(&mut value);
        for byte in &mut value {
            *byte = *SYMBOLS.get(usize::from(*byte & 31)).expect("one of 32 symbols");
        }
        for (_, held) in &self.codes {
            if skein_lib::sha256::equal(&value, &held.value) {
                return None;
            }
        }
        let page = browser::success(active.forge, &active.host, &login, &value, self.life);
        let token = self.name();
        assert!(
            self.codes
                .insert(
                    token,
                    Code {
                        forge: active.forge,
                        person: active.person,
                        user,
                        login,
                        value,
                        deadline: now.saturating_add(self.life),
                    }
                )
                .is_ok(),
            "finishing code admitted"
        );
        Some(page)
    }
}

fn get(endpoint: &fetch::Endpoint, path: &[u8], deadline: Time) -> oauth::HttpRequest {
    oauth::HttpRequest {
        id: 0,
        method: oauth::Method::Get,
        endpoint: browser::join(&[&endpoint.origin, path]),
        content_type: b"",
        body: Box::new([]),
        deadline,
    }
}

enum Next {
    Request { phase: Phase, request: oauth::HttpRequest },
    User { user: u64, login: Box<[u8]> },
}

impl Phase {
    fn failure(&self) -> &'static [u8] {
        match self {
            Self::Discovery { .. } => b"The forge's discovery document couldn't be read.",
            Self::Keys { .. } => b"The forge's signing keys couldn't be read.",
            Self::Token { .. } => {
                b"The forge refused the authorization code or its token endpoint couldn't be reached."
            }
        }
    }

    fn read(
        self,
        active: &Return,
        body: &[u8],
        wall: skein_lib::Wall,
        limits: &oauth::ClientLimits,
    ) -> Result<Next, &'static [u8]> {
        let why = self.failure();
        match self {
            Self::Discovery { identity, post } => {
                let issuer = oauth::discovery_issuer(body, limits).or(Err(why))?;
                Ok(Next::Request {
                    phase: Self::Keys { identity, post, issuer },
                    request: get(&active.endpoint, KEYS, active.web.deadline),
                })
            }
            Self::Keys { identity, post, issuer } => {
                let keys = oauth::SigningKeys::read(body, limits).or(Err(why))?;
                Ok(Next::Request { phase: Self::Token { identity, issuer, keys }, request: post })
            }
            Self::Token { identity, issuer, keys } => {
                let claims = match identity.verify(body, &issuer, &keys, wall, limits) {
                    Ok(claims) => claims,
                    Err(check) => return Err(token_failure(check)),
                };
                let user =
                    bytes::decimal(&claims.subject).ok_or(b"The ID token didn't name a numeric user.".as_slice())?;
                Ok(Next::User { user, login: claims.preferred_username })
            }
        }
    }
}

const fn token_failure(check: oauth::Check) -> &'static [u8] {
    match check {
        oauth::Check::Keys | oauth::Check::Signature => b"The ID token's RS256 signature couldn't be verified.",
        oauth::Check::Issuer => b"The ID token didn't name the expected issuer.",
        oauth::Check::Audience => b"The ID token didn't name this client as its audience.",
        oauth::Check::Expiry => b"The ID token expired or didn't give its expiry.",
        oauth::Check::Nonce => b"The ID token didn't match the start's nonce.",
        oauth::Check::Missing => b"The forge didn't send an ID token with a user and login.",
    }
}
