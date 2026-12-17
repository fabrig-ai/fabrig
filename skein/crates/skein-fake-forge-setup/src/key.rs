//! The fake App keys: public, one per App, in the form of a DER SEQUENCE made only of visible
//! ASCII, so the same bytes fit `AppKey` and are what a person pastes.
use alloc::boxed::Box;
use skein_lib::{
    Decimal, Secret, Writer,
    base64::{self, Alphabet},
    bytes,
};

const PREFIX: &[u8] = b"fake-github-app-key-for-tests-only-";

/// App `app`'s key: `0x30`, a length of 0x20 or more, the prefix and the App's decimal id.
pub(crate) fn der(app: u64) -> Secret {
    let id = Decimal::of(app);
    let length = PREFIX.len().checked_add(id.as_bytes().len()).expect("a short key");
    let length = u8::try_from(length).expect("a key under 128 bytes");
    Secret::new(bytes::concat(&[&[0x30, length], PREFIX, id.as_bytes()]))
}

/// The App `text` is the key of, within whitespace around it.
pub(crate) fn app_of(text: &[u8]) -> Option<u64> {
    let mut text = text;
    while let Some((first, rest)) = text.split_first() {
        if !first.is_ascii_whitespace() {
            break;
        }
        text = rest;
    }
    while let Some((last, rest)) = text.split_last() {
        if !last.is_ascii_whitespace() {
            break;
        }
        text = rest;
    }
    let digits = text.get(2..)?.strip_prefix(PREFIX)?;
    let id = bytes::decimal(digits)?;
    if der(id).expose() == text { Some(id) } else { None }
}

/// The key as an `RSA PRIVATE KEY` PEM block, as a conversion hands it out.
pub(crate) fn pem(app: u64) -> Secret {
    const BEGIN: &[u8] = b"-----BEGIN RSA PRIVATE KEY-----\n";
    const END: &[u8] = b"\n-----END RSA PRIVATE KEY-----\n";
    wrap(der(app).expose(), BEGIN, END)
}

/// A key a person pasted, as the PEM the plan reads; any other text stays as it is.
pub(crate) fn pasted(text: Secret) -> Secret {
    match app_of(text.expose()) {
        Some(app) => pem(app),
        None => text,
    }
}

fn wrap(der: &[u8], begin: &[u8], end: &[u8]) -> Secret {
    let size = base64::encoded_len(Alphabet::Standard, u32::try_from(der.len()).expect("a short key"))
        .expect("a short encoding");
    let mut text = Writer::new(usize::try_from(size).expect("a short encoding"));
    base64::encode(Alphabet::Standard, der, &mut text).expect("room for the encoding");
    let text: Box<[u8]> = text.finish();
    Secret::new(bytes::concat(&[begin, &text, end]))
}
