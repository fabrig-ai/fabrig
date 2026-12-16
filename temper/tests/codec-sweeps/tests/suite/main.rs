//! Codec sweeps over constants (temper/docs/design/testing/README.md, 5).

#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

mod largest_memory;
mod stored_layouts;
