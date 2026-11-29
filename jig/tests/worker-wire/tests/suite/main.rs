#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

mod drift;

mod fuzzy {
    mod layouts;
    mod records;
}

mod largest_memory;
