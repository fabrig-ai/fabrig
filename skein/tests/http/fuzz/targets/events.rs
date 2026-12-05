#![no_main]

libfuzzer_sys::fuzz_target!(|input: &[u8]| skein_http_world::fuzz::events(input));
