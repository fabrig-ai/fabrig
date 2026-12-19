//! Fuzzy checks of worker layout conversion.

#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

#[cfg(test)]
mod fuzzy {
    mod layouts;
}
