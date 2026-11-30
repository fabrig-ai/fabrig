#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

mod fuzzy {
    mod records;
}

mod largest_memory;
