#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

mod cards;
mod memory;
mod placed;
mod profiles;
mod questions;
mod runs;
mod secrets;
mod values;

mod fuzzy {
    mod decode;
}

mod largest_memory;
