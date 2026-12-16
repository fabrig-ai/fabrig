//! Delivery ancestry through git's sequence and the shared fake's object graph.
use skein_lib::Token;
use temper_fake_checkout::git::{self as local, Remote};
use temper_worker_checkout_world::{
    LIMITS,
    hosted::{self, Scenario},
    translate,
};
use temper_worker_domain_checkout::git;
use temper_worker_protocol_git::{
    invocation::{Command, SnapshotCheck},
    sequence::{self, Next},
};

fn deliver(scenario: &mut Scenario, unchecked: bool, saved: Option<u64>) -> git::Done {
    let mut op = git::Op::Commit {
        always: saved.is_some(),
        at: git::Place { workspace: Token::new(1), repository: b"specimen".as_slice().into(), git: None },
        parent: translate::commit(saved.unwrap_or(scenario.base)),
        merging: None,
        title: if unchecked {
            b"Unchecked: work in progress, saved before a question".as_slice().into()
        } else {
            b"Delivery".as_slice().into()
        },
        body: Box::default(),
        identity: 1,
        snapshot: Some(git::Snapshot { remote: scenario.remote.clone().into(), account: None, pushed: None }),
        staged: false,
    };
    let mut next = sequence::first(&op);
    let mut check_merge = None;
    for _ in 0..20 {
        next = match next {
            Next::Run(mut command) => {
                if command == Command::Add
                    && let Some(parents) = check_merge.take()
                {
                    command = Command::SnapshotCheck(SnapshotCheck::Stage { parents });
                }
                let answer = hosted::apply(scenario, &command);
                sequence::after(&op, &command, answer.exit, &answer.stdout, &answer.stderr, 0, &LIMITS)
            }
            Next::Snapshot { parent, merging, check } => {
                check_merge = check;
                let git::Op::Commit { parent: target, merging: second, always, .. } = &mut op else { unreachable!() };
                if *target != parent {
                    *always = false;
                }
                *target = parent;
                *second = merging;
                Next::Run(if merging.is_some() { Command::Unmerged } else { Command::Add })
            }
            Next::End(done) => {
                let git = local::directory(&scenario.checkout, &scenario.at);
                scenario.checkout.remove(&[git.as_slice(), b"/temper-scan"].concat());
                return done;
            }
            Next::ReadDocuments
            | Next::BaseMake
            | Next::BaseCopy { .. }
            | Next::CopyBase
            | Next::CopyViewAside
            | Next::BaseAlternates { .. }
            | Next::BasePlace
            | Next::BaseDiscard
            | Next::BaseRetire
            | Next::Probed { .. }
            | Next::WriteDocuments { .. }
            | Next::Results { .. }
            | Next::Reds { .. }
            | Next::Look { .. }
            | Next::ChatFiles
            | Next::Keep
            | Next::Make
            | Next::Store
            | Next::InstallStore { .. }
            | Next::View { .. }
            | Next::RemakeView { .. }
            | Next::InitView { .. }
            | Next::Alternates { .. }
            | Next::Scan { .. }
            | Next::WriteMergeHead { .. } => {
                panic!("these resolutions are staged")
            }
        };
    }
    panic!("delivery settles within its sequence");
}

#[test]
fn a_staged_merge_delivers_both_parents_and_a_committed_merge_keeps_its_id() {
    for unchecked in [false, true] {
        for committed in [false, true] {
            let mut scenario = hosted::scenario();
            let base = scenario.base;
            let topic = scenario.topic;
            let outcome = hosted::apply(&mut scenario, &Command::Merge { theirs: translate::commit(topic) });
            assert_eq!(outcome.exit, 0);
            hosted::apply(&mut scenario, &Command::Add);
            let existing = if committed {
                Some(
                    local::commit_merging(
                        &mut scenario.transport,
                        &mut scenario.checkout,
                        &scenario.at,
                        base,
                        topic,
                        b"Producer's merge",
                    )
                    .expect("staged merge"),
                )
            } else {
                None
            };
            let git::Done::Committed { commit } = deliver(&mut scenario, unchecked, None) else {
                panic!("delivered merge")
            };
            let delivered = translate::fake(commit);
            assert_eq!(scenario.transport.parent(delivered), Some(base));
            assert_eq!(scenario.transport.merge_parent(delivered), Some(topic));
            if let Some(existing) = existing {
                assert_eq!(delivered, existing);
                assert_eq!(scenario.transport.message(delivered), b"Producer's merge");
            }
            assert_eq!(scenario.checkout.content(&[scenario.at.as_slice(), b"/.git/MERGE_HEAD"].concat()), None);
        }
    }
}

#[test]
fn a_producers_local_commit_is_kept_when_its_tree_is_delivered() {
    for unchecked in [false, true] {
        for after_save in [false, true] {
            let mut scenario = hosted::scenario();
            let place = git::Place { workspace: Token::new(1), repository: b"specimen".as_slice().into(), git: None };
            let at = translate::path(&place);
            for (path, content) in scenario.checkout.tree(&scenario.at) {
                scenario.checkout.write(&[at.as_slice(), b"/", &path].concat(), &content);
            }
            scenario.at = at;
            let saved = if after_save {
                scenario.checkout.write(&[scenario.at.as_slice(), b"/saved"].concat(), b"work in progress");
                Some(
                    local::commit(
                        &mut scenario.transport,
                        &mut scenario.checkout,
                        &scenario.at,
                        scenario.base,
                        b"Unchecked: work in progress, saved before a question",
                    )
                    .expect("local parent")
                    .expect("saved work"),
                )
            } else {
                None
            };
            scenario.checkout.write(&[scenario.at.as_slice(), b"/new"].concat(), b"checked work");
            let existing = local::commit(
                &mut scenario.transport,
                &mut scenario.checkout,
                &scenario.at,
                saved.unwrap_or(scenario.base),
                b"Producer's commit",
            )
            .expect("local parent")
            .expect("new file");
            assert_eq!(
                deliver(&mut scenario, unchecked, saved),
                git::Done::Committed { commit: translate::commit(existing) }
            );
            assert_eq!(scenario.transport.message(existing), b"Producer's commit");
            let op = git::Op::Commit {
                always: saved.is_some(),
                at: git::Place { workspace: Token::new(1), repository: b"specimen".as_slice().into(), git: None },
                parent: translate::commit(saved.unwrap_or(scenario.base)),
                merging: None,
                title: b"Delivery".as_slice().into(),
                body: Box::default(),
                identity: 1,
                snapshot: Some(git::Snapshot { remote: scenario.remote.clone().into(), account: None, pushed: None }),
                staged: false,
            };
            assert_eq!(
                translate::perform(&mut scenario.transport, &mut scenario.checkout, op),
                git::Done::Committed { commit: translate::commit(existing) }
            );
        }
    }
}

#[test]
fn an_unpushed_second_parent_refuses_a_staged_or_committed_merge() {
    for unchecked in [false, true] {
        for committed in [false, true] {
            let mut scenario = hosted::scenario();
            scenario.checkout.write(&[scenario.at.as_slice(), b"/local"].concat(), b"local only");
            let second = local::commit(
                &mut scenario.transport,
                &mut scenario.checkout,
                &scenario.at,
                scenario.base,
                b"Unpushed",
            )
            .expect("local parent")
            .expect("new file");
            let base = scenario.base;
            hosted::apply(&mut scenario, &Command::CheckOut { commit: translate::commit(base) });
            hosted::apply(&mut scenario, &Command::Merge { theirs: translate::commit(second) });
            hosted::apply(&mut scenario, &Command::Add);
            let head = if committed {
                local::commit_merging(
                    &mut scenario.transport,
                    &mut scenario.checkout,
                    &scenario.at,
                    base,
                    second,
                    b"Local merge",
                )
                .expect("staged merge")
            } else {
                base
            };
            assert_eq!(
                deliver(&mut scenario, unchecked, None),
                git::Done::ParentUnreachable {
                    head: translate::commit(head),
                    merging: (!committed).then_some(translate::commit(second)),
                    parent: translate::commit(second),
                }
            );
        }
    }
}

#[test]
fn a_design_delivery_fast_forwards_g() {
    temper_worker_checkout_world::merges::design_fast_forward();
}

#[test]
fn a_design_delivery_merges_gs_moved_tip_before_pushing() {
    temper_worker_checkout_world::merges::design_clean_move();
}

#[test]
fn a_design_delivery_leaves_a_conflict_to_settle_and_deliver_again() {
    temper_worker_checkout_world::merges::design_conflicting_move();
}

#[test]
fn a_design_delivery_refuses_non_markdown_additions_and_deletions() {
    temper_worker_checkout_world::merges::design_markdown_only();
}

#[test]
fn a_design_delivery_pushes_a_goal_plan_up_to_its_bounds() {
    temper_worker_checkout_world::merges::design_takes_goal_plans();
}

#[test]
fn a_design_delivery_refuses_a_goal_plan_symlink() {
    temper_worker_checkout_world::merges::design_refuses_a_goal_link();
}

#[test]
fn a_design_delivery_refuses_the_first_out_of_bounds_goal_plan_entry() {
    temper_worker_checkout_world::merges::design_refuses_out_of_bounds_goal_entries();
}

#[test]
fn a_design_delivery_takes_untouched_and_delete_only_goal_plans() {
    temper_worker_checkout_world::merges::design_takes_untouched_and_delete_only_goal_plans();
}

#[test]
fn an_ordinary_delivery_can_push_an_out_of_bounds_goal_plan() {
    temper_worker_checkout_world::merges::ordinary_delivery_does_not_bound_goal_plans();
}

#[test]
fn a_design_delivery_checks_the_merged_goal_plan_and_leaves_the_run_going() {
    temper_worker_checkout_world::merges::design_checks_the_merged_goal_plan();
}

#[test]
fn a_design_delivery_retries_a_leased_push_up_to_three_times() {
    temper_worker_checkout_world::merges::design_moving_again(2);
}

#[test]
fn a_design_delivery_refuses_a_goal_that_keeps_moving_without_ending_stale() {
    temper_worker_checkout_world::merges::design_moving_again(3);
}

#[test]
fn a_design_repository_refuses_unchecked_save_but_keeps_saved_work() {
    temper_worker_checkout_world::merges::design_no_unchecked_save();
}

#[test]
fn a_changed_tree_lists_the_deleted_non_markdown_name_even_when_renamed_to_markdown() {
    let mut scenario = hosted::scenario();
    let tree = scenario.transport.tree(scenario.base);
    let (deleted, content) = tree.iter().next().expect("base has files");
    scenario.checkout.remove(&[scenario.at.as_slice(), b"/", deleted].concat());
    scenario.checkout.write(&[scenario.at.as_slice(), b"/renamed.md"].concat(), content);
    let git::Done::Committed { commit } = deliver(&mut scenario, false, None) else { panic!("checked tree committed") };
    let command = Command::DiffPaths { before: translate::commit(scenario.base), after: commit };
    let answer = hosted::apply(&mut scenario, &command);
    assert_eq!(answer.exit, 0);
    let expected = [b"D\0".as_slice(), deleted.as_slice(), b"\0A\0renamed.md\0"].concat();
    assert_eq!(answer.stdout, expected, "no rename detection: deletion is listed in git order");
}

#[test]
fn a_squashed_dependency_catches_up_delivery_without_pushing() {
    temper_worker_checkout_world::merges::dependency_caught_up(false);
}

#[test]
fn a_squashed_dependency_catches_up_and_records_an_unchecked_save() {
    temper_worker_checkout_world::merges::dependency_caught_up(true);
}

#[test]
fn a_save_covers_an_already_contained_dependency_without_merging() {
    temper_worker_checkout_world::merges::dependency_tip_already_contained_save();
}

#[test]
fn delivery_of_an_already_contained_dependency_waits_for_rechecks() {
    temper_worker_checkout_world::merges::dependency_tip_already_contained_delivery();
}

#[test]
fn a_save_past_its_deadline_ends_refused_without_starting_another_step() {
    temper_worker_checkout_world::merges::save_runs_past_deadline();
}

#[test]
fn a_second_unreachable_parent_is_refused_without_another_catch_up() {
    temper_worker_checkout_world::merges::dependency_catches_up_only_once();
}

#[test]
fn a_landed_dependency_that_kept_ancestry_needs_no_question() {
    temper_worker_checkout_world::merges::dependency_kept_ancestry();
}

#[test]
fn a_dependency_catch_up_leaves_conflicts_to_settle_before_delivery_or_save() {
    temper_worker_checkout_world::merges::dependency_catch_up_conflict();
}

#[test]
fn an_unlanded_dependency_refuses_without_committing_or_moving_the_pin() {
    temper_worker_checkout_world::merges::dependency_not_landed();
}

#[test]
fn an_unreachable_non_starting_parent_refuses_without_a_question() {
    temper_worker_checkout_world::merges::non_starting_parent_refused();
}

#[test]
fn a_dependency_wait_aborts_releases_or_cuts_without_io_and_drops_late_answers() {
    temper_worker_checkout_world::merges::dependency_wait_interrupted();
}

#[test]
fn an_in_progress_starting_head_catches_up_with_both_work_parents_kept() {
    temper_worker_checkout_world::merges::dependency_in_progress();
}

#[test]
fn a_design_delivery_asks_again_after_losing_its_first_lease() {
    temper_worker_checkout_world::merges::design_admits_each_leased_attempt();
}

#[test]
fn a_prepare_stops_at_the_first_unadmitted_prefix() {
    temper_worker_checkout_world::merges::a_refused_prefix_keeps_the_prefix_before_it();
}

#[test]
fn a_checked_delivery_sends_claims_and_reverts_above_the_landing_pins_merge_base() {
    temper_worker_checkout_world::merges::claims::checked_delivery();
}

#[test]
fn saves_and_job_pushes_do_not_send_claims() {
    temper_worker_checkout_world::merges::claims::other_pushes();
}

#[test]
fn too_many_distinct_claim_lines_or_reverts_refuse_before_a_push() {
    temper_worker_checkout_world::merges::claims::refused_bounds();
}
