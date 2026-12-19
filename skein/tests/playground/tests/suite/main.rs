//! The playground kit's world tests.

#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

mod memory;
mod replay;
mod slices;
mod tab;
mod visitor;
