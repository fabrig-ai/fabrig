#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;
mod drift;
pub(crate) mod fixtures;
mod limits;
mod reds;
mod worker;
mod worker_admission;
mod worker_alone;
mod worker_git;
#[path = "tests/worker_job_answers.rs"]
mod worker_job_answers;
mod worker_orders;
mod worker_parts;
mod worker_reach;
mod worker_slots;

mod checks;
mod derived;
mod root_checks;
mod startup;
mod startup_calls;
mod worker_declaration;

mod environment;
pub(crate) mod figures;
