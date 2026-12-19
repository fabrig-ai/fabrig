//! Joint client and engine stories.
#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;

mod approval;
mod check_replay;
mod faults;
mod unlinked;

mod stories {
    mod projects;
}

mod fuzzy {
    mod joint;
}
