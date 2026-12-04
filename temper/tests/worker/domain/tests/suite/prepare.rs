//! Prepare stories (temper/docs/design/domain/worker/jobs.md).
use temper_worker_domain::checkout::HookKind::{Merge, PreMerge};
use temper_worker_domain_world::whole::prepare::{
    Case, Effect, HookCase, HookCombine, MergeHook, PreHook, run, run_hooks,
};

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
const BRANCH_SETTLEMENT: HookCase = HookCase {
    layout: Case::BranchConflict,
    ask: true,
    also_conflicts_with_member: false,
    merge: MergeHook::Settle,
    pre: PreHook::Absent,
    combine: HookCombine::Merge,
    delay: 0,
    retry: false,
    effects: [Effect::Clean, Effect::Settled, Effect::Clean],
    checks: &[PreMerge, Merge],
    runs: &[Merge],
};

#[test]
fn a_merge_hook_keeps_the_conflicting_member_in_the_stack() {
    let report = run_hooks(9, BRANCH_SETTLEMENT).expect("settled stack");
    assert_eq!(report.pushes, 3);
}

#[test]
fn a_left_member_keeps_its_classification_and_earlier_prefix() {
    for (layout, also_conflicts_with_member) in [(Case::BranchConflict, true), (Case::MemberConflict, false)] {
        let report = run_hooks(
            9,
            HookCase {
                layout,
                also_conflicts_with_member,
                merge: MergeHook::Left,
                effects: [Effect::Clean, Effect::Left("left"), Effect::Clean],
                ..BRANCH_SETTLEMENT
            },
        )
        .expect("later member stacks on the same prefix");
        assert_eq!(report.pushes, 2);
    }
}

#[test]
fn an_unsettled_hook_leaves_a_reason_without_failing_prepare() {
    for (merge, reason, runs) in [
        (MergeHook::Absent, "none", &[][..]),
        (MergeHook::NoExecute, "failed", &[]),
        (MergeHook::BadConfig, "failed", &[]),
        (MergeHook::Unmerged, "failed", &[Merge]),
        (MergeHook::Marked, "failed", &[Merge]),
        (MergeHook::OtherExit, "failed", &[Merge]),
        (MergeHook::Time, "time", &[Merge]),
    ] {
        let report = run_hooks(
            9,
            HookCase {
                merge,
                runs,
                effects: [Effect::Clean, Effect::Left(reason), Effect::Clean],
                ..BRANCH_SETTLEMENT
            },
        )
        .expect("only the conflicting member was skipped");
        assert_eq!(report.pushes, 2);
    }
}

#[test]
fn settled_conflicts_keep_the_kind_of_the_original_merge() {
    for (layout, also_conflicts_with_member, effects) in [
        (Case::MemberConflict, false, BRANCH_SETTLEMENT.effects),
        (Case::BranchConflict, true, BRANCH_SETTLEMENT.effects),
        (Case::FirstConflict, false, [Effect::Settled, Effect::Clean, Effect::Clean]),
    ] {
        let report = run_hooks(10, HookCase { layout, also_conflicts_with_member, effects, ..BRANCH_SETTLEMENT })
            .expect("settlement uses the conflict that classified the member");
        assert_eq!(report.pushes, 3);
    }
}

#[test]
fn a_settled_member_keeps_its_squash_rules_and_message() {
    for combine in [HookCombine::SquashWithTrailers, HookCombine::SquashBringsUpstream] {
        let report = run_hooks(10, HookCase { combine, ..BRANCH_SETTLEMENT }).expect("the member's way");
        assert_eq!(report.pushes, 3);
    }
}

#[test]
fn pre_merge_trees_can_settle_without_a_merge_hook() {
    let report =
        run_hooks(11, HookCase { pre: PreHook::Trees, checks: &[PreMerge], runs: &[PreMerge], ..BRANCH_SETTLEMENT })
            .expect("supplied trees settle the reverse merge");
    assert_eq!(report.pushes, 3);
}

#[test]
fn pre_merge_giving_nothing_still_allows_the_merge_hook() {
    let report = run_hooks(11, HookCase { pre: PreHook::Nothing, runs: &[PreMerge, Merge], ..BRANCH_SETTLEMENT })
        .expect("fall back to the merge hook");
    assert_eq!(report.pushes, 3);
}

#[test]
fn prepare_uses_the_attempt_clock_and_stops_hooks_after_deadline() {
    // 600 s attempt, 10 s hook and 60 s × (3 remaining members + 1) margin.
    const ONE_SECOND_MORE: u64 = 349;
    const ONE_SECOND_LESS: u64 = 351;
    for (delay, effects, checks, runs, pushes) in [
        (
            ONE_SECOND_MORE,
            [Effect::Settled; 3],
            &[PreMerge, Merge, PreMerge, Merge, PreMerge, Merge][..],
            &[Merge; 3][..],
            3,
        ),
        (ONE_SECOND_LESS, [Effect::Left("deadline"); 3], &[PreMerge, Merge][..], &[][..], 0),
    ] {
        let report =
            run_hooks(12, HookCase { layout: Case::AllConflict, delay, effects, checks, runs, ..BRANCH_SETTLEMENT })
                .expect("later conflicts have no hooks once the margin cannot fit");
        assert_eq!(report.pushes, pushes);
    }
}

#[test]
fn an_old_prepare_request_does_not_run_installed_hooks() {
    let report = run_hooks(
        12,
        HookCase {
            ask: false,
            pre: PreHook::Nothing,
            checks: &[],
            runs: &[],
            effects: [Effect::Clean, Effect::Left(""), Effect::Clean],
            ..BRANCH_SETTLEMENT
        },
    )
    .expect("old conflict JSON has no left field");
    assert_eq!(report.pushes, 2);
}

#[test]
fn a_retry_reuses_a_previously_delivered_settled_prefix() {
    let report = run_hooks(16, HookCase { retry: true, ..BRANCH_SETTLEMENT }).expect("reuse by tree and ancestry");
    assert_eq!(report.pushes, 6);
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

#[test]
fn a_prepares_hooks_are_labelled_with_the_conflicting_member() {
    use jig_domain_link::OutputPart;
    let report = run_hooks(11, HookCase { pre: PreHook::Nothing, runs: &[PreMerge, Merge], ..BRANCH_SETTLEMENT })
        .expect("the second member's hooks run");
    let labels: Vec<_> = report
        .output
        .iter()
        .filter_map(|record| {
            if let OutputPart::Begin(begin) = &record.part {
                Some((record.process, begin.label.as_ref()))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        labels,
        [
            (1, b"hook `.temper/hooks/pre-merge`, member 2".as_slice()),
            (2, b"hook `.temper/hooks/merge`, member 2".as_slice()),
        ]
    );
}
