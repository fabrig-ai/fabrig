//! Integration tests collected in one suite.

#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

mod meter;
mod refused;
mod runtime;
mod span;

mod fuzzy {
    mod drawn;
}
