//! Core stories over the in-memory store (jig/docs/design/domain/testing.md, 4 and 9).
#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;

use jig_core_world::test_support::run_helpers;

fn finite_caller(seed: u64) -> jig_core_world::world::World {
    use jig_core_world::world::{Setup, World, fixture};
    use jig_domain_contract::ops::{Batch, Op};
    use jig_test_profile::fixtures::{Creating, create_chat};

    let setup = Setup { seed, ..Setup::default() };
    let (configuration, _) = fixture(seed, setup.requirement);
    let creating = Creating::new(&configuration.core, setup.limits.engine.tasks.tree_tasks);
    let mut initial = create_chat(&creating, 1, 0, b"make an effect".as_slice().into());
    let Some(Op::Create { batch: Batch::People(batch) }) = initial.ops.get_mut(0) else {
        unreachable!("the caller fixture creates a party batch")
    };
    let [caller] = batch.as_mut() else { unreachable!("the caller fixture creates one task") };
    // These stories check the commits after an ordinary Finite run parks.
    caller.flags.conversation = false;
    World::new(Setup { configuration: Some(configuration), initial: Some(initial), ..setup })
}
#[path = "../settings/support.rs"]
mod settings_support;

use jig_core_world::test_support::faults as fault_support;
use jig_core_world::test_support::first as first_support;
use jig_core_world::test_support::person as person_support;
use jig_core_world::test_support::switch_step as switch_support;

mod activity;
mod admission;
#[path = "../support/admission.rs"]
mod admission_support;
#[path = "../support/amendment_funding.rs"]
mod amendment_funding;
mod application_delegates;
mod application_documents;
mod application_settings;
use jig_core_world::test_support::bundle;
mod charters;
mod client_peer;
mod client_peer_routes;
mod completion_retry;
mod credentials;
mod deadline_spans;
mod decision_reads;
mod deletion;
mod deployment_acts;
mod effect_fences;
mod effects;
mod ended_indexes;
mod ended_watches;
mod escalation_job;
mod faults;
mod fields;
mod first_start;
mod forgetting;
mod funding;
mod held_questions;
mod held_routes;
mod host_tools;
mod inspection;
mod instructions;
mod jobs;
mod joint_clock;
mod lists;
mod memory;
mod model_act;
mod models;
mod named_people;
mod open_problems;
mod operations;
mod oracle;
mod orders;
mod output;
mod parking;
mod parties;
mod passed_messages;
mod passed_words;
mod peers;
mod per_wake;
mod person_reads;
mod person_task;
mod placed_holds;
mod procedure_steps;
mod procedure_waits;
mod project_waits;
mod projections;
mod projects;
mod proposal_routes;
mod provider_accounts_open;
mod provider_funding_open;
mod read_filters;
mod readable_waits;
mod reads;
mod record_words;
mod refusals;
mod restart;
mod restore_pages;
mod retention;
mod route_orders;
mod row_parts;
mod run_acts;
mod run_positions;
mod runs;
mod sessions;
mod settings;
mod settings_limits;
mod settings_project_policy;
mod settings_proposal_edges;
mod settings_proposals;
mod settings_reads;
mod settings_restore;
mod shared_reads;
mod simulation;
mod standing_now;
mod start_connectors;
mod start_inbox;
mod start_links;
mod start_settings;
mod stopping;
mod store;
mod store_checks;
mod store_peer;
mod stories;
mod summaries;
mod switch_step;
mod task_queries;
mod templates;
mod topics;
mod wait_bounds;

mod fuzzy {
    mod amendment_funding;
    mod decision_reads;
    mod deletion;
    mod faults;
    mod passed_messages;
    mod passed_words;
    mod project_charters;
    mod reads;
    mod resource_reports;
    mod retention;
    mod row_parts;
    mod sessions;
    mod settings;
    mod stories;
    mod watches;
    mod words;
    mod workload;
}

#[path = "../support/reads.rs"]
mod read_support;

mod public;

mod party_runs;

mod party_reads;

mod party_brief;

mod withheld;
mod worker_resume;

use jig_core_world::test_support::store_peer as store_peer_support;

mod worker_pause;

// Party documents use project membership; these stories test the narrower
// visibility of the decision itself (requester or the selected fallback role).
fn visible_escalation(
    domain: &jig_test_domain::Domain,
    person: u64,
    task: u64,
) -> Option<Box<jig_domain_tasks::EscalationContext>> {
    let core = domain.core();
    let context = core.tasks.escalation(task)?;
    let role = core.people.role(person, context.project);
    core.escalation_visible(&context, person, role).then_some(context)
}
