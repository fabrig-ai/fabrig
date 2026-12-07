//! A closer's attempt bound over seeded endings (temper/docs/design/domain/forge/branches-closer.md, 1).
use alloc::collections::BTreeSet;
use skein_lib::Rng;
use temper_engine_domain_forge_closer::{
    Child, CloseJob, Closer, Decision, Facts, LandingCheck, ReportFields, ReportRead, Running, Step, step,
};

fn held(decision: &Decision) -> bool {
    match decision {
        Decision::Hold(_) => true,
        Decision::ReadReport
        | Decision::HoldReport
        | Decision::HoldAcceptance
        | Decision::Check
        | Decision::CheckRepair { .. }
        | Decision::Wait
        | Decision::Make(_)
        | Decision::Supersede { .. }
        | Decision::SkipClose { .. }
        | Decision::Wake { .. }
        | Decision::Report => false,
    }
}

#[test]
fn seeded_step_endings_hold_only_for_the_branch_or_the_bound() {
    let mut covered = BTreeSet::new();
    for seed in 0..8 {
        let mut rng = Rng::new(seed);
        let bound = u8::try_from(rng.below(4) + 1).expect("bound 1 through 4");
        let kind = if rng.below(2) == 0 { Step::Close } else { Step::Land };
        let mut closer = Closer::new();
        closer.closed = Some(Box::new([]));
        let mut f = Facts {
            report: ReportRead::Read(ReportFields::empty()),
            goal_branch: true,
            acceptance: None,
            landing_acceptance: None,
            land_made: false,
            close_job: CloseJob::Declared,
            catch_up: None,
            pending: false,
            landed: Box::new([]),
            landing: Some(LandingCheck::HeldBranch { head: [1; 32] }),
            child: Child::Pending,
            landing_child: Child::Pending,
            released: false,
            close_ended: 0,
            land_ended: 0,
            bound,
        };
        let mut since_release = 1;
        for count in 1..=16 {
            let change = u64::from(count);
            closer.running = Some(Running { step: kind, change });
            closer.landing = (kind == Step::Land).then_some(change);
            // Cancelled and failed endings, with no hold, another hold, or a branch hold.
            let failed = rng.below(2) == 0;
            let reason = rng.below(3);
            let branch = reason == 2;
            covered.insert((bound, failed, reason));
            f.pending = rng.below(2) == 0;
            // Seed live close observations as well as endings. Until its work ends,
            // the closer must not wake or replace either kind of idle close.
            if kind == Step::Close {
                let held = reason == 1;
                f.child = if reason == 0 { Child::Pending } else { Child::Idle { held } };
                let decision =
                    if reason == 0 || f.pending || held { Decision::Wait } else { Decision::Wake { change } };
                let live = step(&closer, &f);
                assert_eq!(live.decision, decision, "seed {seed}, live close {count}");
                assert_eq!(live.closer.running, closer.running);
            }
            f.child = Child::Ended { branch };
            f.landing_child = f.child;
            f.close_ended = if kind == Step::Close { count } else { 99 };
            f.land_ended = if kind == Step::Land { count } else { 99 };
            if kind == Step::Land {
                f.landing = None;
                let checked = step(&closer, &f);
                assert_eq!(checked.decision, Decision::Check, "seed {seed}, ending failed {failed}");
                closer = checked.closer;
                f.landing = Some(LandingCheck::HeldBranch { head: [1; 32] });
            }
            let mut s = step(&closer, &f);
            let must_hold = branch || count >= u32::from(bound);
            assert_eq!(
                held(&s.decision),
                must_hold,
                "seed {seed}, bound {bound}, ending {count}, failed {failed}, reason {reason}"
            );
            if must_hold {
                assert!(since_release <= u32::from(bound), "seed {seed}: too many changes between releases");
                assert!(held(&step(&s.closer, &f).decision));
                f.released = true;
                since_release = 0;
            } else if f.pending {
                assert_eq!(s.decision, Decision::Wait);
                assert_eq!(s.closer.retry, Some(kind));
            } else {
                assert_eq!(s.decision, Decision::Make(kind));
            }
            if must_hold || f.pending {
                f.pending = false;
                s = step(&s.closer, &f);
            }
            assert_eq!(s.decision, Decision::Make(kind), "seed {seed}");
            assert_eq!(s.closer.hold, None);
            closer = s.closer;
            f.released = false;
            since_release += 1;
            assert!(since_release <= u32::from(bound), "seed {seed}: made past its bound without a release");
        }
    }
    assert_coverage(&covered);
}

fn assert_coverage(covered: &BTreeSet<(u8, bool, u64)>) {
    for bound in 1..=4 {
        let mut seen_bound = false;
        for (seen, _, _) in covered {
            if *seen == bound {
                seen_bound = true;
                break;
            }
        }
        assert!(seen_bound, "seed set covers bound {bound}");
    }
    for failed in [false, true] {
        for reason in 0..3 {
            let mut seen_ending = false;
            for (_, seen, hold) in covered {
                if *seen == failed && *hold == reason {
                    seen_ending = true;
                    break;
                }
            }
            assert!(seen_ending);
        }
    }
}
