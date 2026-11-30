//! Hosted public authorization with fixed endpoints and a caller-admitted return
//! (skein/docs/design/oauth/README.md, 1, 2.2).
use crate::{Check, ClientLimits, Failure, Json, Registration, WireFormat, common, jwt, keys, pkce, redirect};
use alloc::boxed::Box;
use skein_lib::{Duration, Secret, Wall, bytes, usize_of};

/// A public S256 authorization whose discovery is read at a trusted endpoint
/// chosen by its caller. No URLs from the discovery response are followed.
#[derive(Debug)]
pub struct PublicCode {
    registration: Registration,
    state: Secret,
    verifier: Secret,
    nonce: Secret,
}

/// The checks that remain after constructing the public client's POST.
#[derive(Debug)]
pub struct CheckIdentity {
    client: Box<[u8]>,
    nonce: Secret,
}

#[derive(Debug)]
pub struct Identity {
    pub subject: Box<[u8]>,
    pub preferred_username: Box<[u8]>,
}

impl PublicCode {
    /// Prepare a fixed, public form exchange. The caller holds its deadline and
    /// consumes the continuation only on the exact redirect and matching state.
    pub fn start(
        registration: Registration,
        state: Secret,
        verifier: Secret,
        nonce: Secret,
        limits: &ClientLimits,
    ) -> Result<(Self, Box<[u8]>), Failure> {
        if registration.client_secret.is_some() || registration.terms.is_some() || registration.wire != WireFormat::Form
        {
            return Err(Failure::Malformed);
        }
        redirect::validate_registration(&registration, limits, true)?;
        if !(16..=usize_of(limits.state_bytes)).contains(&state.len())
            || !(16..=usize_of(limits.nonce_bytes)).contains(&nonce.len())
        {
            return Err(Failure::Limit);
        }
        let challenge = pkce::challenge(verifier.expose()).or(Err(Failure::Malformed))?;
        let fields = [
            Some((b"client_id".as_slice(), registration.client_id.as_ref())),
            Some((b"redirect_uri".as_slice(), registration.redirect_uri.as_ref())),
            Some((b"response_type".as_slice(), b"code".as_slice())),
            Some((b"scope".as_slice(), registration.scope.as_ref())),
            Some((b"state".as_slice(), state.expose())),
            Some((b"code_challenge".as_slice(), challenge.as_ref())),
            Some((b"code_challenge_method".as_slice(), b"S256".as_slice())),
            Some((b"nonce".as_slice(), nonce.expose())),
        ];
        let address = redirect::authorization_address(&registration.authorization_url, &fields, limits.url_bytes)?;
        Ok((Self { registration, state, verifier, nonce }, address))
    }

    #[must_use]
    pub fn admits(&self, redirect_uri: &[u8], state: &[u8]) -> bool {
        self.registration.redirect_uri.as_ref() == redirect_uri && skein_lib::sha256::equal(self.state.expose(), state)
    }

    /// Construct the one token POST, without a client secret. The response's
    /// only usable output is a checked identity, not an OAuth token record.
    pub fn exchange(
        self,
        code: &Secret,
        deadline: skein_lib::Time,
        limits: &ClientLimits,
    ) -> Result<(CheckIdentity, crate::HttpRequest), Failure> {
        common::bounded(code.expose(), limits.code_bytes).or(Err(Failure::Limit))?;
        let Self { registration, verifier, nonce, state: _ } = self;
        let fields = [
            Some((b"grant_type".as_slice(), b"authorization_code".as_slice())),
            Some((b"client_id".as_slice(), registration.client_id.as_ref())),
            Some((b"code".as_slice(), code.expose())),
            Some((b"redirect_uri".as_slice(), registration.redirect_uri.as_ref())),
            Some((b"code_verifier".as_slice(), verifier.expose())),
        ];
        let body = redirect::form_fields(&fields, limits.request_bytes)?;
        Ok((
            CheckIdentity { client: registration.client_id, nonce },
            crate::HttpRequest {
                id: 0,
                method: crate::Method::Post,
                endpoint: registration.token_endpoint,
                content_type: b"application/x-www-form-urlencoded",
                body,
                deadline,
            },
        ))
    }
}

/// Parse the issuer name read from the pinned discovery endpoint. The name is
/// an exact comparison value, not a URL to fetch.
pub fn discovery_issuer(document: &[u8], limits: &ClientLimits) -> Result<Box<[u8]>, Check> {
    common::bounded(document, limits.metadata_bytes).or(Err(Check::Issuer))?;
    let document = Json::from_bytes(document, &limits.document).or(Err(Check::Issuer))?;
    let issuer = jwt::claim_text(document.as_tokens(), b"issuer").or(Err(Check::Issuer))?;
    common::bounded(issuer, limits.uri_bytes).or(Err(Check::Issuer))?;
    Ok(bytes::copy_of(issuer))
}

/// Bounded signing keys from the caller's pinned JWKS endpoint.
#[expect(missing_debug_implementations, reason = "opaque implementation of the key set")]
pub struct SigningKeys(Box<[keys::Key]>);
impl SigningKeys {
    pub fn read(document: &[u8], limits: &ClientLimits) -> Result<Self, Check> {
        Ok(Self(keys::fitting_keys(document, limits)?))
    }
}

impl CheckIdentity {
    pub fn verify(
        self,
        response: &[u8],
        issuer: &[u8],
        keys: &SigningKeys,
        wall: Wall,
        limits: &ClientLimits,
    ) -> Result<Identity, Check> {
        let response = Json::from_bytes(response, &limits.document).or(Err(Check::Missing))?;
        let token = jwt::claim_text(response.as_tokens(), b"id_token").or(Err(Check::Missing))?;
        common::bounded(token, limits.document.id_token_bytes).or(Err(Check::Missing))?;
        let expected = jwt::Expected { issuer, client_id: &self.client, nonce: self.nonce.expose() };
        let payload = jwt::signed_payload(token, &keys.0, &limits.document)?;
        let value = Json::from_bytes(&payload, &limits.document).or(Err(Check::Issuer))?;
        let tokens = value.as_tokens();
        let subject = jwt::checked_subject(tokens, &expected, wall, Duration::ZERO, &limits.document)?;
        let username = jwt::claim_text(tokens, b"preferred_username").or(Err(Check::Missing))?;
        common::bounded(username, limits.document.subject_bytes).or(Err(Check::Missing))?;
        Ok(Identity { subject: bytes::copy_of(subject), preferred_username: bytes::copy_of(username) })
    }
}
