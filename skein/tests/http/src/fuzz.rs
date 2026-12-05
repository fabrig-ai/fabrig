//! Coverage-guided checks of the HTTP machine worlds (skein/docs/design/draft/fuzz-targets.md, 4).

use skein_lib::Rng;

use crate::{client_world, server_world, sse_world};

fn split(input: &[u8]) -> (u64, &[u8]) {
    let mut seed = [0; 8];
    let (prefix, stream) = input.split_at(input.len().min(seed.len()));
    seed[..prefix.len()].copy_from_slice(prefix);
    (u64::from_le_bytes(seed), stream)
}

/// The server reads a client's request stream.
pub fn server(input: &[u8]) {
    let (seed, stream) = split(input);
    let mut rng = Rng::new(seed);
    let plans: [_; 4] = std::array::from_fn(|_| server_world::plan(&mut rng));
    let limits = server_world::limits(&mut rng);
    let settings = server_world::Settings::chaotic(&mut rng, limits, stream.len());
    let _ = server_world::check(stream, &plans, &settings, seed);
}

/// The client reads a server's response stream in place of the drawn responses.
pub fn client(input: &[u8]) {
    let (seed, stream) = split(input);
    let mut rng = Rng::new(seed);
    let count = usize::try_from(rng.between(1, 4)).expect("one to four calls");
    let (exchanges, _) = client_world::scenario(&mut rng, count);
    let limits = client_world::limits(&mut rng);
    let settings = client_world::Settings::chaotic(&mut rng, limits, stream.len());
    let _ = client_world::check(&exchanges, stream, &settings, seed);
}

/// The event reader reads a server-sent event stream.
pub fn events(input: &[u8]) {
    let (seed, stream) = split(input);
    let mut rng = Rng::new(seed);
    let limits = sse_world::limits(&mut rng);
    let settings = sse_world::Settings::chaotic(&mut rng, limits, stream.len());
    let _ = sse_world::check(stream, &settings, seed);
}
