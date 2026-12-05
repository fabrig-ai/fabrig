//! Coverage-guided checks of the issuer (skein/docs/design/draft/fuzz-targets.md, 5).

use std::sync::LazyLock;

use skein_lib::{List, Secret, bytes};
use skein_oauth_issuer::{Client, Issuer, Limits, Refusal, Settings};

const CLIENT: &[u8] = b"client";
const PUBLIC: &[u8] = b"public";
const REDIRECT: &[u8] = b"https://app.example.com/callback";
const PUBLIC_REDIRECT: &[u8] = b"https://public.example.com/callback?fixed=1";
const CHALLENGE: &[u8; 43] = b"E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
const CODE: &[u8] = b"code";

// The issuer step tests' limits.
const LIMITS: Limits = Limits {
    clients: 2,
    uri_bytes: 256,
    client_bytes: 64,
    request_bytes: 2048,
    state_bytes: 64,
    token_bytes: 64,
    claim_bytes: 64,
};

static ISSUER: LazyLock<Issuer> = LazyLock::new(|| fixture(b"secret"));
static OTHER_ISSUER: LazyLock<Issuer> = LazyLock::new(|| fixture(b"another-secret"));

fn fixture(secret: &[u8]) -> Issuer {
    let mut clients = List::with_capacity(LIMITS.clients);
    clients
        .push(Client {
            id: bytes::copy_of(CLIENT),
            secret: Some(Secret::new(bytes::copy_of(secret))),
            redirect_uri: bytes::copy_of(REDIRECT),
        })
        .expect("confidential client slot");
    clients
        .push(Client { id: bytes::copy_of(PUBLIC), secret: None, redirect_uri: bytes::copy_of(PUBLIC_REDIRECT) })
        .expect("public client slot");
    Issuer::new(
        Settings {
            issuer: bytes::copy_of(b"https://issuer.example"),
            authorization_endpoint: bytes::copy_of(b"https://issuer.example/authorize"),
            token_endpoint: bytes::copy_of(b"https://issuer.example/token"),
            userinfo_endpoint: bytes::copy_of(b"https://issuer.example/userinfo"),
            jwks_uri: bytes::copy_of(b"https://issuer.example/keys"),
            clients,
            key: crate::test_key(false),
        },
        LIMITS,
    )
    .expect("fixture issuer")
}

fn registered_redirect(client: &[u8]) -> Option<&'static [u8]> {
    match client {
        CLIENT => Some(REDIRECT),
        PUBLIC => Some(PUBLIC_REDIRECT),
        _ => None,
    }
}

fn within(value: &[u8], limit: u32) -> bool {
    value.len() <= usize::try_from(limit).expect("fixture limit fits usize")
}

fn present(value: &[u8]) -> Option<&[u8]> {
    (!value.is_empty()).then_some(value)
}

struct Replay<'a> {
    target: &'static str,
    input: &'a [u8],
}

impl Replay<'_> {
    fn fail(&self, rule: &str) -> ! {
        panic!("{rule}; replay: skein_oauth_issuer_world::fuzz::{}(b\"{}\")", self.target, self.input.escape_ascii());
    }

    fn check(&self, holds: bool, rule: &str) {
        if !holds {
            self.fail(rule);
        }
    }

    fn field(&self, form: &[u8], name: &[u8]) -> Option<Vec<u8>> {
        let mut found = None;
        for piece in form.split(|&byte| byte == b'&') {
            let mut pair = piece.splitn(2, |&byte| byte == b'=');
            let key = pair.next().unwrap_or_default();
            let value = pair.next().unwrap_or_default();
            let key = decode(key).unwrap_or_else(|| self.fail("malformed form key"));
            if key == name {
                self.check(found.is_none(), "duplicate form field");
                found = Some(decode(value).unwrap_or_else(|| self.fail("malformed form value")));
            }
        }
        found
    }

    fn location_query<'a>(&self, location: &'a [u8], uri: &[u8]) -> &'a [u8] {
        let separator = if uri.contains(&b'?') { b'&' } else { b'?' };
        location
            .strip_prefix(uri)
            .and_then(|tail| tail.strip_prefix(&[separator]))
            .unwrap_or_else(|| self.fail("location must append to the named client's registered redirect"))
    }
}

fn decode(mut value: &[u8]) -> Option<Vec<u8>> {
    let mut decoded = Vec::with_capacity(value.len());
    while let Some((&byte, rest)) = value.split_first() {
        value = rest;
        let byte = match byte {
            b'+' => b' ',
            b'%' => {
                let (&high, rest) = value.split_first()?;
                let (&low, rest) = rest.split_first()?;
                value = rest;
                let high = char::from(high).to_digit(16)?;
                let low = char::from(low).to_digit(16)?;
                u8::try_from(high * 16 + low).ok()?
            }
            byte => byte,
        };
        decoded.push(byte);
    }
    Some(decoded)
}

fn encode_value(query: &mut Vec<u8>, value: &[u8]) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &byte in value {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            query.push(byte);
        } else {
            query.extend([b'%', HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 0x0F)]]);
        }
    }
}

/// Check the client's redirect binding, bounded fields and deterministic answer.
pub fn authorize(input: &[u8]) {
    let replay = Replay { target: "authorize", input };
    let answer = ISSUER.authorize(input);
    replay.check(answer == ISSUER.authorize(input), "authorization answer must replay exactly");
    match answer {
        Ok(auth) => {
            replay.check(
                registered_redirect(&auth.client) == Some(auth.redirect_uri.as_ref()),
                "authorization must name a registered client and its redirect URI",
            );
            // Authorization's array type fixes the length at 43.
            replay.check(
                auth.challenge.iter().all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
                "challenge must be base64url",
            );
            replay.check(
                within(auth.state.as_deref().unwrap_or_default(), LIMITS.state_bytes)
                    && within(auth.nonce.as_deref().unwrap_or_default(), LIMITS.state_bytes),
                "state and nonce must be within their bound",
            );
        }
        Err(Refusal::Back { location }) => {
            let id = replay.field(input, b"client_id");
            let uri = id
                .as_deref()
                .and_then(registered_redirect)
                .unwrap_or_else(|| replay.fail("a refusal sent back must name a registered client"));
            let _query = replay.location_query(&location, uri);
        }
        Err(Refusal::Malformed | Refusal::UnknownClient | Refusal::UnknownRedirect) => {}
    }
}

/// Check that changing only the confidential client's secret affects only its authentication.
pub fn token(input: &[u8]) {
    let replay = Replay { target: "token", input };
    let mut parts = input.splitn(3, |&byte| byte == b'\n');
    let auth = present(parts.next().unwrap_or_default());
    let content_type = present(parts.next().unwrap_or_default());
    let body = parts.next().unwrap_or_default();
    let accepted = |issuer: &Issuer| {
        let request = issuer.token_request(auth, content_type, body).ok()?;
        replay.check(registered_redirect(&request.client).is_some(), "token request must name a registered client");
        replay.check(within(request.code.expose(), LIMITS.token_bytes), "code must be within its bound");
        Some(request.client)
    };
    let first = accepted(&ISSUER);
    let second = accepted(&OTHER_ISSUER);
    if first.is_some() && second.is_some() {
        replay.check(
            first.as_deref() == Some(PUBLIC) && second.as_deref() == Some(PUBLIC),
            "both issuers accepted a confidential client's request with one secret",
        );
    } else {
        replay.check(
            first.as_deref() != Some(PUBLIC) && second.as_deref() != Some(PUBLIC),
            "the two issuers must agree on a public client's request",
        );
    }
}

/// Check the bounds and the exact spelling of any accepted bearer token.
pub fn bearer(input: &[u8]) {
    let replay = Replay { target: "bearer", input };
    if let Some(token) = ISSUER.bearer(Some(input)) {
        let token = token.expose();
        replay
            .check(!token.is_empty() && within(token, LIMITS.token_bytes), "bearer token must be nonempty and bounded");
        let (scheme, value) = input.split_at_checked(b"Bearer ".len()).unwrap_or_default();
        replay.check(scheme.eq_ignore_ascii_case(b"Bearer ") && value == token, "header must be Bearer plus the token");
    }
}

/// Check state and nonce round trips and the two levels of request bounds.
pub fn state(input: &[u8]) {
    let replay = Replay { target: "state", input };
    let (&n, values) = input.split_first().unwrap_or((&0, b""));
    let (state, nonce) = values.split_at(usize::from(n).min(values.len()));
    let mut query = Vec::new();
    for (name, value) in [
        (b"client_id=".as_slice(), CLIENT),
        (b"redirect_uri=", REDIRECT),
        (b"response_type=", b"code"),
        (b"scope=", b"openid"),
        (b"code_challenge_method=", b"S256"),
        (b"code_challenge=", CHALLENGE),
        (b"state=", state),
        (b"nonce=", nonce),
    ] {
        if !query.is_empty() {
            query.push(b'&');
        }
        query.extend_from_slice(name);
        encode_value(&mut query, value);
    }

    let answer = ISSUER.authorize(&query);
    if !within(&query, LIMITS.request_bytes) {
        replay.check(answer == Err(Refusal::Malformed), "oversized query must be malformed");
        return;
    }
    let state_fits = within(state, LIMITS.state_bytes);
    let (location, field, value, echoed) = if state_fits && within(nonce, LIMITS.state_bytes) {
        let auth = answer.unwrap_or_else(|_| replay.fail("bounded state and nonce must authorize"));
        replay.check(auth.state.as_deref() == present(state), "authorization must preserve state");
        replay.check(auth.nonce.as_deref() == present(nonce), "authorization must preserve nonce");
        let code = Secret::new(bytes::copy_of(CODE));
        let location = ISSUER.redirect(&auth, &code).unwrap_or_else(|_| replay.fail("authorization must redirect"));
        (location, b"code".as_slice(), CODE, present(state))
    } else {
        let Err(Refusal::Back { location }) = answer else {
            replay.fail("oversized state or nonce must be refused at the registered redirect");
        };
        (location, b"error".as_slice(), b"invalid_request".as_slice(), if state_fits { present(state) } else { None })
    };
    let query = replay.location_query(&location, REDIRECT);
    replay.check(replay.field(query, field).as_deref() == Some(value), "location must carry the code or refusal");
    replay.check(replay.field(query, b"state").as_deref() == echoed, "location must echo only bounded nonempty state");
}
