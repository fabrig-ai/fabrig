#![no_main]

libfuzzer_sys::fuzz_target!(|input: &[u8]| skein_oauth_issuer_world::fuzz::authorize(input));
