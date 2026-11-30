//! Fuzzy checks of worker layout conversion (jig/docs/design/protocol/channel/layouts.md, 8).

#[global_allocator]
static HEAP: skein_heap::Counting = skein_heap::Counting;

#[cfg(test)]
mod fuzzy {
    mod layouts;
}
