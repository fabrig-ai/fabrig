#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

mod limits;
mod memory;

mod fuzzy {
    mod date;
    mod highlight;
    mod phrases;
}
