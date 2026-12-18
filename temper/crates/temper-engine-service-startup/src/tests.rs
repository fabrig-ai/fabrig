#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;
mod accounts;
mod agent_kind_marks;
mod ask_bound;
mod figures;
mod first_model;
pub(crate) mod fixtures;
mod forge_sign_in;
mod reference_landing;
mod sign_in_configuration;
mod start_shapes;
mod stock;

mod reds;

mod fixed;
mod limit_settings;
mod limit_take;
mod providers;
mod relations;
