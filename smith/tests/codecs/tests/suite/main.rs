#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

mod support {
    pub(crate) mod fixed_values;
    pub(crate) mod replay;
    pub(crate) mod wire;
}

mod channel;
mod charter;
mod events;
mod memory;
mod transcript;

mod fuzzy {
    mod decode;
    mod events;
}

mod largest_memory;
