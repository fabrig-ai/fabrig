//! Bounded OAuth documents and durable token metadata (oauth/README.md §§2–5).
//! All clocks and bounds are injected; this crate performs no I/O and owns no
//! provider policy or domain credentials. Its server codecs serve the fake peer.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

pub use skein_oauth_codec::{SCHEMA, v3};
mod common;
mod documents;
mod json;
mod jwt;
mod keys;
mod machine;
mod pkce;
mod public_code;
mod record;
mod redirect;
pub use common::{Check, DecodeError, Failure, Limits, classify};
pub use documents::{
    OAuthError, RefreshRequest, TokenResponse, decode_error, decode_request, decode_response, encode_error,
    encode_request, encode_response,
};
pub use json::{Collector, Json};
pub use jwt::{Claims, read_claims};
pub use machine::{
    Client, ClientLimits, Event, HttpEvidence, HttpRequest, HttpResponse, Inadmissible, Method, Redirect, Registration,
    Request, WireFormat, client_valid,
};
pub use pkce::challenge;
pub use public_code::{CheckIdentity, Identity, PublicCode, SigningKeys, discovery_issuer};
pub use record::{ClaimSelector, RefreshState, SavedToken, decode_record, encode_record, rotate, secret_ref};
pub use redirect::{
    OpenId, Parameter, Profile, ProfileClaims, Sent, Terms, missing_scopes, redirect_address, validate_registration,
};

#[cfg(test)]
mod machine_tests;
#[cfg(test)]
mod tests;

/// The owner of the OAuth records.
pub const OWNER: &str = "skein";
/// The record's family, as its schema spells it.
pub const FAMILY: &str = "skein-oauth";
/// The declaration a kept record is.
pub const ROOT: &str = "SavedToken";
