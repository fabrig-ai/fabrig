//! Decisions for the engine root's forge procedures, from typed inputs.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod approval_tasks;
pub mod catch_up;
pub mod change;
pub mod change_holds;
pub mod closer;
pub mod delegates;
pub mod effects;
pub mod flake_trials;
pub mod follow;
pub mod goal_report;
pub mod hold_words;
pub mod job_history;
pub mod landing;
pub mod limit_holds;
pub mod making;
pub mod projection;
pub mod publication;
pub mod read_checks;
pub mod recipe_terms;
pub mod registration;
pub mod relay;
pub mod role_control;
pub mod role_files;
pub mod start_work;
pub mod status;
pub mod tier;
pub mod work_members;
pub mod work_opening;
pub mod work_roots;
pub mod work_tools;
pub mod worker_link;
pub mod workspace;
pub mod workspace_claims;
pub mod written;
