//! A person's Forgejo OAuth exchange (temper/docs/design/domain/forge/adoption-person.md, 4).
mod browser;
pub(super) use browser::claims;
mod returning;
use super::{Clients, fetch, google};
use alloc::boxed::Box;
use skein_lib::{CryptoRng, Duration, Env, List, Map, Queue, Secret, Time, Token, Wall, bytes, earliest};
use skein_oauth as oauth;
use temper_engine_domain as root;
use temper_engine_domain_forge::{self as forge, LinkEvidence, LinkStart};

const STREAM: u64 = 0x7065_7273_6f6e;
pub(super) const FETCH: u64 = 1_u64 << 57;
const SYMBOLS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const CODE_BYTES: usize = 10;
const URL_BYTES: u32 = 2048;

struct Start {
    forge: u16,
    person: u64,
    host: Box<[u8]>,
    endpoint: Option<fetch::Endpoint>,
    authorization: oauth::PublicCode,
    deadline: Time,
}

struct Code {
    forge: u16,
    person: u64,
    user: u64,
    login: Box<[u8]>,
    value: [u8; CODE_BYTES],
    deadline: Time,
}

pub(super) struct Links {
    starts: Map<Token, Start>,
    codes: Map<Token, Code>,
    returns: Map<Token, returning::Return>,
    rng: CryptoRng,
    life: Duration,
    oauth: oauth::ClientLimits,
    fetch: fetch::Limits,
    next: u64,
}

pub(crate) struct Begin {
    pub(crate) forge: u16,
    pub(crate) person: u64,
    pub(crate) client: Box<[u8]>,
    pub(crate) place: forge::Place,
    pub(crate) endpoint: Option<fetch::Endpoint>,
}

impl Links {
    pub(super) fn new(limits: &crate::limits::Limits, seeds: &crate::settings::Seeds) -> Self {
        let life = limits.setup.state_life;
        let bounds = crate::limits::SignIn {
            deadline: life,
            url_bytes: URL_BYTES,
            body_bytes: limits.forge_component.body_bytes,
            ..limits.sign_in
        };
        Self {
            starts: Map::with_capacity(limits.setup.states),
            codes: Map::with_capacity(limits.setup.states),
            returns: Map::with_capacity(limits.setup.states),
            rng: CryptoRng::new(&seeds.crypto, seeds.seed ^ STREAM).expect("validated cryptographic seed"),
            life,
            oauth: google::limits::client(bounds),
            fetch: google::limits::fetch(bounds),
            next: 1,
        }
    }

    fn name(&mut self) -> Token {
        let token = self.next;
        assert!(token < FETCH, "bounded link handles");
        self.next = token.checked_add(1).expect("link handle");
        Token::new(crate::tokens::SERVER | FETCH | token)
    }

    fn start(&mut self, now: Time, redirect: Box<[u8]>, begin: Begin) -> LinkStart {
        let Some(web) = begin.place.web else { return LinkStart::NoWeb };
        self.expire(now);
        if self.starts.len() == self.starts.capacity() {
            return LinkStart::Busy;
        }
        let Some((_, host, _, _)) = crate::startup::sign_in_url(&web) else { return LinkStart::NoWeb };
        if web.contains(&b'?') || web.len() > skein_lib::usize_of(URL_BYTES) {
            return LinkStart::NoWeb;
        }
        let Some(api) = api_origin(&begin.place.api) else { return LinkStart::Busy };
        let registration = oauth::Registration {
            authorization_url: browser::join(&[web.strip_suffix(b"/").unwrap_or(&web), b"/login/oauth/authorize"]),
            token_endpoint: browser::join(&[&api, returning::TOKEN]),
            redirect_uri: redirect,
            client_id: begin.client,
            scope: bytes::copy_of(b"openid profile"),
            wire: oauth::WireFormat::Form,
            client_secret: None,
            pkce_for_confidential: false,
            metadata_claim: None,
            terms: None,
        };
        let state = Secret::new(google::random(&mut self.rng));
        let verifier = Secret::new(google::random(&mut self.rng));
        let nonce = Secret::new(google::random(&mut self.rng));
        let Ok((authorization, address)) = oauth::PublicCode::start(registration, state, verifier, nonce, &self.oauth)
        else {
            return LinkStart::Busy;
        };
        let token = self.name();
        assert!(
            self.starts
                .insert(
                    token,
                    Start {
                        forge: begin.forge,
                        person: begin.person,
                        host: bytes::copy_of(host),
                        endpoint: begin.endpoint,
                        authorization,
                        deadline: now.saturating_add(self.life),
                    }
                )
                .is_ok(),
            "start admitted"
        );
        LinkStart::Address(address)
    }

    fn finish(&mut self, now: Time, forge: u16, person: u64, code: &Secret) -> LinkEvidence {
        self.expire(now);
        let Some(value) = normalized(code.expose()) else { return LinkEvidence::Unknown };
        let mut found = None;
        for (token, held) in &self.codes {
            if held.forge == forge && held.person == person && skein_lib::sha256::equal(&value, &held.value) {
                found = Some(*token);
            }
        }
        match found {
            Some(token) => {
                let held = self.codes.remove(&token).expect("matched code");
                LinkEvidence::User { person: held.person, user: held.user, login: held.login }
            }
            None => LinkEvidence::Unknown,
        }
    }

    fn expire(&mut self, now: Time) {
        self.discard(now, None);
    }

    fn discard(&mut self, now: Time, forge: Option<u16>) {
        let mut expired = List::uncapped();
        for (token, start) in &self.starts {
            if start.deadline <= now || forge == Some(start.forge) {
                expired.push(*token).expect("bounded starts");
            }
        }
        for token in expired.into_boxed() {
            self.starts.remove(&token);
        }
        let mut expired = List::uncapped();
        for (token, code) in &self.codes {
            if code.deadline <= now || forge == Some(code.forge) {
                expired.push(*token).expect("bounded codes");
            }
        }
        for token in expired.into_boxed() {
            self.codes.remove(&token);
        }
    }

    pub(super) fn deadline(&self) -> Option<Time> {
        let mut deadline = None;
        for (_, start) in &self.starts {
            deadline = earliest(deadline, Some(start.deadline));
        }
        for (_, code) in &self.codes {
            deadline = earliest(deadline, Some(code.deadline));
        }
        for (_, active) in &self.returns {
            if active.call.is_some() {
                deadline = earliest(deadline, Some(active.web.deadline));
            }
        }
        deadline
    }

    pub(super) fn pending(&self) -> bool {
        for (_, active) in &self.returns {
            if active.web.has_work() || active.web.closed() || (active.call.is_none() && !active.web.closing()) {
                return true;
            }
        }
        false
    }

    pub(super) fn closed(&self) -> bool {
        self.returns.is_empty()
    }

    pub(super) fn up(
        &mut self,
        owner: Token,
        now: Time,
        wall: Wall,
        event: skein_io::Event,
        io: &mut Queue<skein_io::Request>,
    ) {
        if let Some(active) = self.returns.get_mut(&owner) {
            active.web.up(&Env { now, wall, limits: self.fetch }, event, io);
        }
    }
}

impl Clients {
    pub(crate) fn link_forget(&mut self, forge: u16) {
        self.person_links.discard(self.env.now, Some(forge));
        let mut returns = List::with_capacity(self.person_links.returns.len());
        for (token, active) in &self.person_links.returns {
            if active.forge == forge {
                returns.push(*token).expect("admitted link returns");
            }
        }
        for token in returns.into_boxed() {
            let active = self.person_links.returns.get_mut(&token).expect("admitted link return");
            if let Some(call) = active.call.take() {
                let page = browser::unknown(forge, &active.host);
                self.server.release(call);
                self.forge_page(call, 200, &page);
            }
        }
        self.pending = true;
    }

    pub(crate) fn link_start(&mut self, request: Token, begin: Begin, events: &mut Queue<root::Event>) {
        let forge = begin.forge;
        let answer = if begin.place.web.is_none() {
            LinkStart::NoWeb
        } else if self.stopping.is_some() {
            LinkStart::Busy
        } else if let Some(origin) = self.link_origin() {
            let redirect = browser::join(&[&origin, &browser::path(forge)]);
            self.person_links.start(self.env.now, redirect, begin)
        } else {
            LinkStart::Busy
        };
        events.push(root::Event::Forge(Box::new(forge::Event::LinkStarted { forge, request, answer })));
    }

    pub(crate) fn link_finish(
        &mut self,
        forge: u16,
        person: u64,
        request: Token,
        code: Box<[u8]>,
        events: &mut Queue<root::Event>,
    ) {
        let answer = if self.stopping.is_some() {
            LinkEvidence::Unknown
        } else {
            self.person_links.finish(self.env.now, forge, person, &Secret::new(code))
        };
        events.push(root::Event::Forge(Box::new(forge::Event::LinkFinished { forge, request, answer })));
    }
}

/// The same authority used for the forge's API calls, not the browser's web address.
pub(crate) fn api_origin(api: &forge::Address) -> Option<Box<[u8]>> {
    let name = api.tls.as_deref().unwrap_or(&api.host);
    let (scheme, default) = if api.tls.is_some() { (b"https://".as_slice(), 443) } else { (b"http://".as_slice(), 80) };
    let mut host = bytes::copy_of(name);
    if name.contains(&b':') && !name.starts_with(b"[") {
        host = browser::join(&[b"[", name, b"]"]);
    }
    let url = if api.port == default {
        browser::join(&[scheme, &host])
    } else {
        browser::join(&[scheme, &host, b":", skein_lib::Decimal::of(u64::from(api.port)).as_bytes()])
    };
    let (origin, _, _, _) = crate::startup::sign_in_url(&url)?;
    if origin == url.as_ref() { Some(url) } else { None }
}

fn normalized(value: &[u8]) -> Option<[u8; CODE_BYTES]> {
    let [start, end] = match value.len() {
        CODE_BYTES => [value.get(..5)?, value.get(5..)?],
        11 if value.get(5) == Some(&b'-') => [value.get(..5)?, value.get(6..)?],
        _ => return None,
    };
    let mut code = [0_u8; CODE_BYTES];
    for (out, byte) in code.iter_mut().zip(start.iter().chain(end)) {
        *out = byte.to_ascii_uppercase();
        if !SYMBOLS.contains(out) {
            return None;
        }
    }
    Some(code)
}
