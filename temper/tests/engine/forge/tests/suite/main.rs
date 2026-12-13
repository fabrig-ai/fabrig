#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;

mod blame;
mod blame_open;
mod brief;
mod catching_up_outbox;
mod change_history;
mod change_reads;
mod changes;
mod check_record_open;
mod copy_branch;
mod delivered;
mod exclusions;
mod follow_check;
mod follows;
mod goal_branch_restart;
mod goal_siblings;
mod green;
mod history_world;
mod hooks;
mod inspect;
mod lagging;
mod landing;
mod landing_batches;
mod landing_cancelled;
mod landing_history;
mod landing_judgement;
mod landing_leaving;
mod landing_merge_readback;
mod landing_proofs;
mod landing_red_four;
mod landing_reports;
mod landing_rounds;
mod landing_search_tests;
mod ledger;
mod member_message;
mod memory;
mod open;
mod opened;
mod protection;
mod public;
mod queue_turn_ci;
mod readiness;
mod replay;
mod restarts;
mod rules_by_path;
mod runner_wait;
mod settle;
mod simulation;
mod store_check;
mod taking;
mod tiers;
mod train_drills;
mod trains;
mod update_lost;
mod waits;
mod workflow_flights;
mod writer;

mod acts;

mod fuzzy {
    mod acts;
    mod bounds;
    mod branch_patterns;
    mod busy;
    mod ci;
    mod copies;
    mod gate_keys;
    mod goal_siblings;
    mod goal_start;
    mod history;
    mod lagging;
    pub(super) mod landing_batches;
    mod landing_shares;
    mod member_message;
    mod opened;
    mod person_links;
    mod pull_cutoff;
    mod queue_history;
    mod refusing;
    mod restarts;
    mod rules_by_path;
    mod simulation;
    mod stale;
    mod temper_dir;
    mod write_records;

    #[test]
    fn a_follow_outlasts_sign_off_and_keeps_watching_after_skip() {
        super::waits::a_follow_outlasts_sign_off_and_keeps_watching_after_skip();
    }

    #[test]
    fn tier_runner_bound_leaves_no_overdue_report() {
        let test = skein_world::this_test!("tier_runner_bound_leaves_no_overdue_report");
        skein_world::sweep::cases(test, 1..=4, super::waits::tier_runner_bound).expect("tier runner wait cases");
    }
}

mod refusing;

mod kept_change;

mod history;
mod history_sweep;
