#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;

mod client;
mod deadline_spans;
mod me;
mod native;
mod open_problems;
mod orders;
mod output_follow;
mod party_notes;
mod protocol;
mod referee;
mod renewal;
mod settings;
mod shared;
mod turn_read;
mod watch_digest;
mod watch_resume;

mod fuzzy {
    mod client;
    mod protocol;
    mod public_path;
    mod turn_read;
    mod watch_state;
}

mod public;

mod invalid_end;

mod words;
