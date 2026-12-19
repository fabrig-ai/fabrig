//! Codec sweeps over constants.

#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

mod largest_memory;
mod stored_layouts;
