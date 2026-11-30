//! lib's step tests (runtime/lib.md, 10; testing-strategy.md, 2.1): each container
//! driven through its operations, at and past its capacity, and each value
//! type through its edges, one module per area of runtime/lib.md.

#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

mod base64;
mod buffer;
mod bytes;
mod containers;
mod crypto_rng;
mod diff;
mod digest;
mod env;
mod fixed;
mod handles;
mod held;
mod journal;
mod length;
mod requests;
mod sha1;
mod sha256;
mod streams;
mod time;

/// The random cases a comparison with a naive function runs here. The
/// fuzzy suite runs the same comparisons from the same seeds, over many
/// more, in tests/lib (testing-strategy.md, 8).
const ROUNDS: u32 = 300;
