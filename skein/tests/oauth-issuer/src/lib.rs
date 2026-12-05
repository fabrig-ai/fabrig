//! Client against the independent stateless issuer.

use skein_lib::{Secret, bytes};

pub mod fuzz;

/// The world's published RSA test key, never a secret. The second fixture
/// is RFC 9500 section 2.1 testRSA2048; the first is RFC 7515 Appendix A.2.
#[must_use]
pub fn test_key(second: bool) -> Secret {
    let der = if second {
        include_bytes!("../tests/fixtures/rfc9500-2.1-testRSA2048-public-test-key.pk8.der").as_slice()
    } else {
        include_bytes!("../tests/fixtures/rfc7515-a2-public-test-key.pk8.der").as_slice()
    };
    Secret::new(bytes::copy_of(der))
}
