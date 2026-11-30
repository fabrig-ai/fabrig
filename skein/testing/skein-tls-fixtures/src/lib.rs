//! Test certificates and keys made by `fixtures/make.sh` (skein/docs/design/net/tls.md, 5).
//! Trust these certificates only in tests; the fixtures are public.

#![no_std]
#![expect(clippy::disallowed_macros, reason = "this crate exports its own fixtures as embedded bytes")]

/// The root the client trusts.
pub const ROOT: &[u8] = include_bytes!("../fixtures/root.der");

/// The intermediate the root signed, which signed the server's certificates.
pub const INTERMEDIATE: &[u8] = include_bytes!("../fixtures/intermediate.der");

/// The server's certificate, for skein.test and 127.0.0.1.
pub const LEAF: &[u8] = include_bytes!("../fixtures/leaf.der");

/// The server's 40 KB certificate for big.skein.test and 1,500 more names.
pub const BIG: &[u8] = include_bytes!("../fixtures/big.der");

/// A certificate for skein.test that a root no one trusts signed.
pub const OTHER: &[u8] = include_bytes!("../fixtures/other.der");

/// A certificate for skein.test that signed itself.
pub const SELF: &[u8] = include_bytes!("../fixtures/self.der");

/// A CA's certificate for skein.test, which the root signed.
pub const CA: &[u8] = include_bytes!("../fixtures/ca.der");

/// A certificate for skein.test, for client authentication only.
pub const CLIENT: &[u8] = include_bytes!("../fixtures/client.der");

/// The test server's PKCS#8 private key.
pub const KEY: &[u8] = include_bytes!("../fixtures/leaf.key");

/// A 1024-bit PKCS#1 RSA key, too small for RS256 signing.
pub const RSA_1024: &[u8] = include_bytes!("../fixtures/rsa-1024.der");

/// A 2050-bit PKCS#1 RSA key within the byte bound but too large for RS256 signing.
pub const RSA_2050: &[u8] = include_bytes!("../fixtures/rsa-2050.der");

/// A 3072-bit PKCS#1 RSA key, too large for RS256 signing.
pub const RSA_3072: &[u8] = include_bytes!("../fixtures/rsa-3072.der");
