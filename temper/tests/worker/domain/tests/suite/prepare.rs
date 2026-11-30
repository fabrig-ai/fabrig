//! Prepare stories (temper/docs/design/domain/worker/jobs.md).
use temper_worker_domain_world::whole::prepare::{Case, run};

#[test]
fn a_prepare_merge_pushes_the_base_then_head_with_its_message() {
    for case in [Case::Merge, Case::ContainedMerge] {
        assert_eq!(run(1, case).expect("world checks").pushes, 1);
    }
}
#[test]
fn a_prepare_squash_has_the_merged_tree_one_parent_and_commits_even_when_empty() {
    for case in [Case::Squash, Case::EmptySquash] {
        assert_eq!(run(2, case).expect("world checks").pushes, 1);
    }
}
#[test]
fn a_prepare_squash_of_a_head_that_merged_its_base_keeps_the_heads_tree() {
    assert_eq!(run(24, Case::KeptMergeSquash).expect("world checks").pushes, 1);
}
#[test]
fn a_flagged_prepare_squash_keeps_the_heads_trailers() {
    assert_eq!(run(17, Case::HeadTrailers).expect("world checks").pushes, 1);
}
#[test]
fn an_absent_head_message_leaves_the_squash_message_unchanged() {
    assert_eq!(run(18, Case::NoHeadMessage).expect("world checks").pushes, 1);
}
#[test]
fn a_non_boolean_head_trailers_field_is_refused() {
    assert_eq!(run(19, Case::MalformedHeadTrailers).expect("world checks").pushes, 0);
}
#[test]
fn a_squash_that_brings_upstream_commits_is_merged_and_one_that_does_not_is_squashed() {
    for case in [Case::Upstream, Case::NoContribution] {
        assert_eq!(run(3, case).expect("world checks").pushes, 1);
    }
}
#[test]
fn either_prepare_way_reports_its_conflict_without_a_push() {
    for case in [Case::ConflictMerge, Case::ConflictSquash] {
        assert_eq!(run(4, case).expect("world checks").pushes, 0);
    }
}
#[test]
fn an_existing_landing_branch_fails_prepare_undelivered() {
    let _report = run(5, Case::Existing).expect("world checks");
}
#[test]
fn three_members_merge_onto_the_rolling_prefix_and_create_each_branch() {
    assert_eq!(run(6, Case::StackMerge).expect("world checks").pushes, 3);
}
#[test]
fn a_squash_stack_has_each_merge_tree_one_parent_and_its_trailers() {
    assert_eq!(
        run(7, Case::StackSquash).expect("world checks").tree,
        run(7, Case::StackMerge).expect("world checks").tree
    );
}
#[test]
fn a_merge_stack_squashes_only_the_member_that_asks_for_it() {
    assert_eq!(run(20, Case::MergeWithMemberSquash).expect("world checks").pushes, 3);
}

#[test]
fn a_squash_stack_merges_the_member_that_asks_for_it() {
    assert_eq!(run(21, Case::SquashWithMemberMerge).expect("world checks").pushes, 3);
}

#[test]
fn a_members_own_squash_still_merges_when_it_brings_upstream_commits() {
    assert_eq!(run(22, Case::MemberSquashBringsUpstream).expect("world checks").pushes, 1);
}

#[test]
fn an_unknown_member_combine_is_refused() {
    assert_eq!(run(23, Case::InvalidMemberCombine).expect("world checks").pushes, 0);
}

#[test]
fn a_kept_prefix_starts_the_stack_but_brings_still_compares_with_main() {
    assert_eq!(run(8, Case::KeptPrefix).expect("world checks").pushes, 3);
    assert_eq!(run(8, Case::KeptUpstream).expect("world checks").pushes, 3);
}
#[test]
fn a_branch_conflict_is_skipped_with_the_base_merges_files() {
    assert_eq!(run(9, Case::BranchConflict).expect("world checks").pushes, 2);
}
#[test]
fn a_conflict_with_an_earlier_member_is_told_apart() {
    assert_eq!(run(10, Case::MemberConflict).expect("world checks").pushes, 2);
}
#[test]
fn the_first_conflict_on_main_needs_no_second_merge() {
    assert_eq!(run(11, Case::FirstConflict).expect("world checks").pushes, 2);
}
#[test]
fn all_conflicting_members_report_conflicts_and_push_nothing() {
    assert_eq!(run(12, Case::AllConflict).expect("world checks").pushes, 0);
}
#[test]
fn an_existing_second_prefix_stops_delivery_without_undoing_the_first() {
    assert_eq!(run(13, Case::ExistingPrefix).expect("world checks").pushes, 2);
}
#[test]
fn prefix_names_counts_and_access_must_match_the_ordered_members() {
    for case in
        [Case::WrongPrefix, Case::FewerPrefixes, Case::MorePrefixes, Case::MissingPrefix, Case::MultipleWritable]
    {
        assert_eq!(run(14, case).expect("world checks").pushes, 0);
    }
}

#[test]
fn a_repeated_prepare_delivers_on_its_own_round_branch() {
    for case in [Case::Replay, Case::ReplaySquash] {
        assert_eq!(run(15, case).expect("world checks").pushes, 2);
    }
}

#[test]
fn a_repeated_prepare_preserves_the_delivered_stack_and_each_parent() {
    for case in [Case::ReplayStackMerge, Case::ReplayStackSquash] {
        assert_eq!(run(16, case).expect("world checks").pushes, 6);
    }
}
