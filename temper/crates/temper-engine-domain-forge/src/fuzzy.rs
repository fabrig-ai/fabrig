//! Seeded approval selection invariants (temper/docs/design/domain/forge/change/gates.md, 2).
use crate::{ChangeEvidence, Criterion, JudgeFreshness as Freshness, Reviewer, SIGN_OFFS, judge, tests};
use alloc::collections::BTreeSet;
use skein_forge::api::Verdict;
use skein_lib::{List, Rng, Wall};
mod repository_revision;
mod temper_revision;
mod walk;

#[test]
fn decided_brief_positions_match_the_judgment() {
    use skein_lib::{Decimal, bytes};
    use temper_protocol_reaches::{Ask, Class, Classes, Dial, Item, Kind, Subject, judge};
    for seed in 0..64 {
        let mut rng = Rng::new(seed);
        let items = [Kind::Wording, Kind::Tests, Kind::Implementation, Kind::Departure, Kind::Findings].map(|kind| {
            let words = if rng.chance(500) { "a change to café".as_bytes() } else { b"" };
            let class = [Class::Decide, Class::Ask, Class::MustAsk][usize::try_from(rng.below(3)).unwrap()];
            Item { subject: Subject::Kind(kind), words: words.into(), class, act: None }
        });
        let classes = Classes { items: Box::new(items), sets: Box::default() };
        let lines = crate::brief_decided::lines(&classes);
        let mut rendered = match &lines {
            Some(text) => text.get(bytes::line_end(text).unwrap().saturating_add(1)..).unwrap(),
            None => b"",
        };
        for (index, item) in classes.items.iter().enumerate() {
            if item.words.is_empty() {
                continue;
            }
            let Subject::Kind(kind) = item.subject else { unreachable!("generated kind") };
            let under = u8::try_from(index + 1).unwrap();
            let prefix = bytes::concat(&[b"- ", Decimal::of(u64::from(under)).as_bytes(), b", ", kind.name(), b": "]);
            assert!(rendered.starts_with(&prefix));
            let end = bytes::line_end(rendered).expect("one complete line per worded item");
            let line = rendered.get(..end).unwrap();
            assert!(line.starts_with(&bytes::concat(&[&prefix, &item.words, b"; "])));
            rendered = rendered.get(end.saturating_add(1)..).unwrap();
            let reach = judge(&classes, &Ask { kind, paths: &[], under, dial: Dial::AsSet, always: false });
            assert_eq!(reach.class, item.class);
            assert_eq!(reach.under, under);
        }
        assert_eq!(rendered, b"");
    }
}

#[test]
fn forge_read_waiters_keep_their_turn_under_interleaving() {
    const SEEDS: u64 = 64;
    for seed in 0..SEEDS {
        tests::read_line::check_interleaving(seed);
    }
}

#[test]
fn branch_head_records_respect_capacity_and_refuse_only_new_names() {
    use crate::{BranchHead, Hold, Name, Request, Stored, What, domain::heads, writes::Writes};
    use skein_lib::Queue;
    for seed in 0..256 {
        let mut rng = Rng::new(seed);
        let mut env = tests::env();
        env.limits.client.resources = u32::try_from(rng.between(1, 8)).unwrap();
        env.limits.holds = env.limits.client.resources;
        let mut d = tests::domain_with_limits(&env.limits);
        d.repositories.insert(tests::adopted().provider, Box::new(tests::adopted())).unwrap();
        for _ in 0..rng.between(32, 128) {
            let number = rng.below(12);
            let name = Name {
                forge: 1,
                repository: 2,
                what: What::Branch(Box::new([skein_lib::Decimal::of(number).as_bytes().into()])),
            };
            let head = BranchHead {
                name: name.clone(),
                commit: [u8::try_from(rng.below(256)).unwrap(); 32],
                owned: rng.chance(500),
            };
            let fits = d.heads.contains_key(&name) || d.heads.len() < d.heads.capacity();
            let needed = u64::from(d.heads.len()).saturating_add(1);
            let seeds_write_record = head.owned && !d.writes.contains_key(&name);
            let mut out = Queue::uncapped();
            assert_eq!(heads::record(&mut d, &env, head.clone(), Some(7), &mut out), fits, "seed {seed}");
            assert!(d.heads.len() <= env.limits.client.resources, "seed {seed}");
            if fits {
                d.holds
                    .insert(
                        name.clone(),
                        Hold {
                            name: name.clone(),
                            task: 7,
                            writer: None,
                            drift: None,
                            beside: None,
                            caught_up: None,
                            start_head: None,
                            dot_goal: crate::DotGoal::Unrecorded,
                            design_writers: Box::new([]),
                        },
                    )
                    .unwrap();
                assert_eq!(d.heads.get(&name), Some(&head), "seed {seed}");
                if seeds_write_record {
                    assert_eq!(
                        out.pop(),
                        Some(Request::Save {
                            read_afresh: None,
                            release: None,
                            record: Stored::Writes(Writes {
                                name: name.clone(),
                                head: Some(head.commit),
                                next: 1,
                                entries: Box::new([]),
                            }),
                        }),
                        "seed {seed}"
                    );
                }
                assert!(out.is_empty(), "seed {seed}");
            } else {
                assert_eq!(out.len(), 1, "seed {seed}");
                assert_eq!(
                    out.pop(),
                    Some(Request::HeadRefused {
                        task: Some(7),
                        resource: name.clone(),
                        configured: u64::from(env.limits.client.resources),
                        needed,
                    }),
                    "seed {seed}"
                );
                assert!(!d.heads.contains_key(&name), "seed {seed}");
            }
        }
    }
}

#[test]
fn sign_offs_are_a_bounded_ordered_union_and_times_do_not_change_verdicts() {
    let repository = tests::adopted();
    let head = [1; 32];
    let clean = [[2; 32], [3; 32]];
    let evidence = ChangeEvidence {
        behind: None,
        readback_owed: false,
        nearest_write: None,
        touched: crate::Touched::UNKNOWN,
        temper_dir: crate::TemperDirEvidence::UNCOVERED,
        prior: tests::fixtures::opening_row().change,
        head: Some(head),
        base_tip: [4; 32],
        contains_base: temper_engine_domain_forge_change::Status::Passed,
        ci: temper_engine_domain_forge_change::Status::Passed,
        gates: Box::new([]),
        size: None,
        reviews: Box::new([]),
        reviews_complete: true,
    };
    for seed in 0..256 {
        let mut rng = Rng::new(seed);
        let mut approvals = List::with_capacity(8);
        for _ in 0..rng.below(8) {
            approvals
                .push((
                    u32::try_from(rng.between(1, 4)).unwrap(),
                    if rng.chance(500) { Freshness::Exact } else { Freshness::Clean },
                ))
                .unwrap();
        }
        let mut reviewers = List::with_capacity(80);
        let mut retimed = List::with_capacity(80);
        for _ in 0..rng.between(8, 80) {
            let review = Reviewer {
                person: rng.between(1, 24),
                role: u32::try_from(rng.between(1, 4)).unwrap(),
                head: [u8::try_from(rng.between(1, 5)).unwrap(); 32],
                verdict: match rng.below(5) {
                    0 => Verdict::Comment,
                    1 => Verdict::RequestChanges,
                    2..=4 => Verdict::Approve,
                    _ => unreachable!("bounded random verdict"),
                },
                at: Wall::from_nanos(rng.below(16)),
            };
            reviewers.push(review).unwrap();
            retimed.push(Reviewer { at: Wall::from_nanos(rng.next_u64()), ..review }).unwrap();
        }
        let reviewers = reviewers.into_boxed();
        let retimed = retimed.into_boxed();
        let approvals = approvals.into_boxed();
        let mut criteria = List::uncapped();
        let mut counted = BTreeSet::new();
        for (role, freshness) in &approvals {
            criteria
                .push(Criterion::Approval {
                    key: crate::ApprovalKey { scope: 0, rule: 1, role: *role },
                    people: 1,
                    freshness: *freshness,
                })
                .unwrap();
            let (people, _) = judge::approval_count(*role, *freshness, head, &clean, &reviewers);
            for review in people {
                counted.insert(review.person);
            }
            for people in [0, 1, 2, 8] {
                let criterion = Criterion::Approval {
                    key: crate::ApprovalKey { scope: 0, rule: 1, role: *role },
                    people,
                    freshness: *freshness,
                };
                assert_eq!(
                    judge::judge(criterion, &repository, head, &clean, &evidence, (&reviewers, None), (&[], 0)),
                    judge::judge(criterion, &repository, head, &clean, &evidence, (&retimed, None), (&[], 0)),
                    "seed {seed}: timestamps cannot change approval verdicts"
                );
            }
        }
        let signed = judge::sign_offs(criteria.as_slice(), head, &clean, (&reviewers, None));
        assert_eq!(signed.len(), counted.len().min(SIGN_OFFS), "seed {seed}");
        let mut seen = BTreeSet::new();
        let mut previous = None;
        for sign in signed {
            assert!(counted.contains(&sign.person), "seed {seed}: counted subset");
            assert!(seen.insert(sign.person), "seed {seed}: distinct people");
            let key = (sign.at, sign.person);
            if let Some(previous) = previous {
                assert!(previous < key, "seed {seed}: ordered");
            }
            previous = Some(key);
            let mut found = false;
            for review in &reviewers {
                found |= review.person == sign.person
                    && review.head == sign.head
                    && review.at == sign.at
                    && review.verdict == Verdict::Approve;
            }
            assert!(found, "seed {seed}: retained review");
        }
    }
}

#[test]
fn branch_heads_free_exactly_the_unneeded_subset() {
    use crate::{BranchHead, Hold, Key, Request, Subscriber, Topic, domain::heads};
    use skein_lib::Queue;
    for seed in 0..256 {
        let mut rng = Rng::new(seed);
        let env = tests::env();
        let mut d = tests::domain();
        d.repositories.insert(tests::adopted().provider, Box::new(tests::adopted())).unwrap();
        let mut needed = BTreeSet::new();
        let mut freed = BTreeSet::new();
        for number in 0..rng.between(1, u64::from(env.limits.client.resources)) {
            let branch: Box<[u8]> = format!("branch-{number}").as_bytes().into();
            let name = crate::tiers::name(tests::adopted().provider, &branch);
            let tip = [u8::try_from(rng.below(256)).unwrap(); 32];
            d.heads
                .insert(name.clone(), BranchHead { name: name.clone(), commit: tip, owned: rng.chance(500) })
                .unwrap();
            let reason = rng.below(6);
            if reason == 0 {
                freed.insert(name.clone());
                // Ended changes must not keep either branch alive.
                let mut row = tests::fixtures::opening_row();
                row.task = number;
                row.change.task = number;
                row.branch = branch.clone();
                row.base = branch;
                row.change.state = temper_engine_domain_forge_change::State::Ended;
                d.changes.insert(number, row).unwrap();
            } else {
                needed.insert(name.clone());
                match reason {
                    1 => {
                        d.holds
                            .insert(
                                name.clone(),
                                Hold {
                                    name,
                                    task: number,
                                    writer: None,
                                    drift: None,
                                    beside: None,
                                    caught_up: None,
                                    start_head: None,
                                    dot_goal: crate::DotGoal::Unrecorded,
                                    design_writers: Box::new([]),
                                },
                            )
                            .unwrap();
                    }
                    2 => {
                        d.names.insert(number, Box::new([name])).unwrap();
                    }
                    3 | 4 => {
                        let mut row = tests::fixtures::opening_row();
                        row.task = number;
                        row.change.task = number;
                        if reason == 3 {
                            row.branch = branch;
                        } else {
                            row.base = branch;
                        }
                        d.changes.insert(number, row).unwrap();
                    }
                    5 => {
                        let row = Subscriber {
                            named: false,
                            task: number,
                            number,
                            topic: Topic::Landings { repository: tests::adopted().provider, branch },
                            own_change: None,
                            goal_tasks: None,
                            paths: Box::new([]),
                        };
                        d.subscriptions.insert((number, row.topic.clone()), row).unwrap();
                    }
                    _ => unreachable!("six reasons"),
                }
            }
        }
        let mut out = Queue::uncapped();
        heads::free(&mut d, &env, &mut out);
        let mut retained = BTreeSet::new();
        for (name, _) in &d.heads {
            retained.insert(name.clone());
        }
        assert_eq!(retained, needed, "seed {seed}");
        assert_eq!(usize::try_from(out.len()).unwrap(), freed.len(), "one erase per freed head, seed {seed}");
        for request in &out {
            let Request::Erase { key: Key::BranchHead(name) } = request else {
                panic!("only head erasures, seed {seed}")
            };
            assert!(freed.remove(name), "erase once, seed {seed}");
        }
        assert!(freed.is_empty(), "all erasures, seed {seed}");
    }
}

/// A small independent live-record oracle (domain/forge/reds.md, 8).
#[test]
#[expect(clippy::too_many_lines, reason = "one seeded oracle compares writes, ends, releases and every live goal read")]
fn goal_reds_remain_bounded_unique_ordered_and_live_under_random_writes_and_releases() {
    use crate::{Event, Limits, Red, RedRecorded, RedRefusal, ReleaseEnding, Request, Stored};
    use skein_lib::{Map, Queue, Set};
    for seed in 0..128 {
        let mut rng = Rng::new(seed);
        let mut env = tests::env();
        env.limits = Limits { branch_reds: 2, ..env.limits };
        let mut d = tests::active_domain_with_limits(&env.limits);
        tests::outputs(&mut d, Event::Restore { record: Stored::Repository(tests::adopted()) });
        let mut live = Set::with_capacity(3);
        let mut model: Map<(u64, Box<[u8]>), Red> = Map::with_capacity(6);
        let mut proofs: Map<(u64, Box<[u8]>), u64> = Map::with_capacity(6);
        let mut last = 0_u64;
        for goal in 7..10 {
            tests::reds::take(&mut d, &env.limits, goal);
            live.insert(goal).unwrap();
        }
        for _ in 0_u32..128 {
            let goal = rng.between(7, 9);
            let key = skein_lib::Decimal::of(rng.below(4)).as_bytes().into();
            let address = (goal, key);
            let mut out = Queue::uncapped();
            match rng.below(7) {
                0 | 1 => {
                    let mut held = 0_u32;
                    for ((owner, _), _) in &model {
                        if *owner == goal {
                            held += 1;
                        }
                    }
                    let replaced = model.get(&address).cloned();
                    let mut call = tests::reds::call(goal, &address.1);
                    call.at = rng.next_u64();
                    call.head = Box::new([u8::try_from(rng.below(256)).unwrap(); 32]);
                    let result = d.record_red(&env.limits, call.clone(), &mut out);
                    if !live.contains(&goal) {
                        assert_eq!(result, Err(RedRefusal::NoGoal), "seed {seed}");
                        assert!(out.is_empty());
                    } else if replaced.is_none() && held == 2 {
                        assert_eq!(result, Err(RedRefusal::Full { bound: 2 }), "seed {seed}");
                        assert!(out.is_empty());
                    } else {
                        last += 1;
                        assert_eq!(result, Ok(RedRecorded { generation: last, replaced }), "seed {seed}");
                        let row = Red {
                            goal,
                            key: call.key,
                            head: call.head,
                            why: call.why,
                            by: call.by,
                            at: call.at,
                            generation: last,
                        };
                        model.insert(address, row.clone()).unwrap();
                        assert_eq!(
                            out.pop(),
                            Some(Request::Save { record: Stored::Red(row), release: None, read_afresh: None })
                        );
                        assert_eq!(
                            out.pop(),
                            Some(Request::Save {
                                record: Stored::RedNumber { last },
                                release: None,
                                read_afresh: None
                            })
                        );
                        assert!(out.is_empty());
                    }
                }
                2 => {
                    let expected = if live.contains(&goal) {
                        model.remove(&address).ok_or(RedRefusal::NoSuch)
                    } else {
                        Err(RedRefusal::NoGoal)
                    };
                    assert_eq!(d.end_red(goal, &address.1, &mut out), expected, "seed {seed}");
                }
                3 => {
                    if live.remove(&goal) {
                        tests::outputs(
                            &mut d,
                            Event::Release {
                                task: goal,
                                root: goal,
                                ending: ReleaseEnding::Cancelled,
                                reason: None,
                                entry: 22,
                            },
                        );
                        for key in 0..4 {
                            model.remove(&(goal, skein_lib::Decimal::of(key).as_bytes().into()));
                        }
                    } else {
                        tests::reds::take(&mut d, &env.limits, goal);
                        live.insert(goal).unwrap();
                    }
                }
                4 => {
                    let change = goal + 100;
                    let mut passed = List::with_capacity(4);
                    let mut failed = List::with_capacity(4);
                    for key in 0..4 {
                        let key: Box<[u8]> = skein_lib::Decimal::of(key).as_bytes().into();
                        let observed = rng.below(4);
                        if observed == 1 || observed == 3 {
                            passed.push(key.clone()).unwrap();
                        }
                        if observed == 2 || observed == 3 {
                            failed.push(key.clone()).unwrap();
                        }
                        if !model.contains_key(&(goal, key.clone())) || observed == 2 || observed == 3 {
                            proofs.remove(&(change, key));
                        }
                    }
                    for key in &passed {
                        if model.contains_key(&(goal, key.clone())) && !failed.as_slice().contains(key) {
                            proofs.insert((change, key.clone()), last).unwrap();
                        }
                    }
                    d.observe_reds(change, goal, passed.as_slice(), failed.as_slice(), &mut out);
                }
                act @ (5 | 6) => {
                    let change = goal + 100;
                    if act == 5 {
                        let mut row = tests::fixtures::opening_row();
                        row.task = change;
                        row.base = format!("temper/7/g{goal}").into_bytes().into();
                        crate::domain::reds::landed(&mut d, &env.limits, &row, &mut out);
                    } else {
                        crate::domain::reds::erase_passes(&mut d, change, &mut out);
                    }
                    for key in 0..4 {
                        let key: Box<[u8]> = skein_lib::Decimal::of(key).as_bytes().into();
                        if let Some(pass) = proofs.remove(&(change, key.clone()))
                            && let Some(red) = model.get(&(goal, key.clone()))
                            && act == 5
                            && red.generation <= pass
                        {
                            model.remove(&(goal, key));
                        }
                    }
                }
                _ => unreachable!("seven acts"),
            }
            for goal in 7..10 {
                let mut previous: Option<&[u8]> = None;
                let mut count = 0_u32;
                for (_, row) in d.reds(goal) {
                    assert!(live.contains(&goal), "seed {seed}: released goal");
                    assert_eq!(row.goal, goal, "seed {seed}: goal-local read");
                    if let Some(previous) = previous {
                        assert!(previous < row.key.as_ref(), "seed {seed}: unique ordered keys");
                    }
                    previous = Some(&row.key);
                    assert_eq!(Some(row), model.get(&(goal, row.key.clone())), "seed {seed}");
                    assert!(row.generation <= last);
                    count += 1;
                }
                let mut expected = 0_u32;
                for ((owner, _), _) in &model {
                    if *owner == goal {
                        expected += 1;
                    }
                }
                assert_eq!(count, expected, "seed {seed}: complete read");
                assert!(count <= 2, "seed {seed}: per-goal bound");
                let change = goal + 100;
                let mut count = 0_u32;
                let mut previous: Option<&[u8]> = None;
                for (_, pass) in d.red_passes(change) {
                    assert_eq!(
                        Some(&pass.generation),
                        proofs.get(&(change, pass.key.clone())),
                        "seed {seed}: latest pass"
                    );
                    if let Some(previous) = previous {
                        assert!(previous < pass.key.as_ref(), "seed {seed}: unique pass keys");
                    }
                    previous = Some(&pass.key);
                    count += 1;
                }
                let mut expected = 0_u32;
                for ((owner, _), _) in &proofs {
                    if *owner == change {
                        expected += 1;
                    }
                }
                assert_eq!(count, expected, "seed {seed}: complete proofs");
                assert!(count <= 2, "seed {seed}: per-change bound");
            }
        }
    }
}

#[test]
fn judged_runs_keep_red_ids_unique_and_uncleared_findings_unevictable() {
    for seed in 0..16 {
        assert_eq!(
            tests::tiers::filing::runs::random_runs(seed),
            tests::tiers::filing::runs::random_runs(seed),
            "seed {seed}"
        );
    }
}

#[test]
fn red_repairs_replay_with_unique_ids_bounded_attempts_and_judged_ends() {
    use crate::ReleaseEnding;
    use tests::tiers::filing::runs::repairs::{Move, random_repairs};
    let mut seen = List::uncapped();
    for seed in 0..16 {
        let first = random_repairs(seed);
        assert_eq!(first, random_repairs(seed), "seed {seed}");
        for (action, _) in first {
            if let Some(action) = action
                && !seen.as_slice().contains(&action)
            {
                seen.push(action).expect("coverage of seeded moves");
            }
        }
    }
    for action in [
        Move::Run { many: false },
        Move::Run { many: true },
        Move::Repair,
        Move::AnsweredRepair,
        Move::Escalate,
        Move::Answer { repair: true },
        Move::Answer { repair: false },
        Move::CancelQuestion,
        Move::HandOff,
        Move::SaveHolder,
        Move::Route,
        Move::Backlog,
        Move::Drop,
        Move::Blame { landing: true },
        Move::Blame { landing: false },
        Move::Land,
        Move::Hold,
        Move::Release { judging: true },
        Move::Restart,
    ] {
        assert!(seen.as_slice().contains(&action), "seeds did not exercise {action:?}");
    }
    for ending in [ReleaseEnding::Done, ReleaseEnding::Failed, ReleaseEnding::Cancelled] {
        for landed in [true, false] {
            assert!(
                seen.as_slice().contains(&Move::End { ending, landed }),
                "missing ending {ending:?}, landed {landed}"
            );
        }
    }
}

#[test]
fn way_rules_never_weaken_a_floor_wait_or_refusal() {
    use crate::{
        JudgeVerdict, Touched,
        change_way::{WayCharter, WayGate, WayPathRule, way_gate_number},
    };
    use temper_engine_domain_forge_change::{Freshness as GateFreshness, GateReport, Status};
    use tests::standing::{fixture, keep, rule, way};
    let (mut d, mut facts) = fixture();
    let head = facts.head.unwrap();
    let task = tests::fixtures::CHANGE;
    facts.gates = Box::new([facts.gates[0], GateReport { number: way_gate_number(0), ..facts.gates[0] }]);
    for seed in 0..96 {
        let mut rng = Rng::new(seed);
        let mut base = rule();
        base.ci = rng.chance(500);
        base.up_to_date = rng.chance(500);
        base.gates =
            Box::new([crate::settings::RuleGate { number: 1, blocking: rng.chance(500), freshness: Freshness::Exact }]);
        if rng.chance(500) {
            base.approvals = Box::new([way::owner()]);
        }
        keep(&mut d, 0, 1, base);
        let statuses = [Status::Passed, Status::Unknown, Status::Pending, Status::Failed];
        facts.ci = statuses[usize::try_from(rng.below(4)).unwrap()];
        facts.contains_base = statuses[usize::try_from(rng.below(4)).unwrap()];
        facts.gates[0].status = statuses[usize::try_from(rng.below(4)).unwrap()];
        facts.gates[1].status = statuses[usize::try_from(rng.below(4)).unwrap()];
        facts.reviews_complete = rng.chance(800);
        facts.touched = if rng.chance(500) {
            Touched::UNKNOWN
        } else {
            Touched { sets: 0, way_rules: u8::from(rng.chance(500)), whole: true }
        };
        let reviewer = Reviewer {
            at: Wall::EPOCH,
            person: 7,
            role: 0,
            head,
            verdict: if rng.chance(500) { Verdict::Approve } else { Verdict::RequestChanges },
        };
        let known = [reviewer];
        let reviews = if rng.chance(500) { known.as_slice() } else { &[] };
        let mut policy = way::policy();
        policy.landing.ci = rng.chance(500);
        policy.landing.up_to_date = rng.chance(500);
        policy.landing.approvals = Box::new([way::owner()]);
        policy.rules = Box::new([WayPathRule {
            patterns: Box::new([b"docs/**".as_slice().into()]),
            landing: policy.landing.clone(),
            gates: Box::new([b"lens".as_slice().into()]),
            unless_only: rng.chance(500),
        }]);
        policy.gates = Box::new([WayGate {
            name: b"lens".as_slice().into(),
            defaults: true,
            path_only: rng.chance(500),
            charter: WayCharter::Project(b"lens".as_slice().into()),
            llm: None,
            blocking: rng.chance(500),
            freshness: if rng.chance(500) { GateFreshness::Exact } else { GateFreshness::Clean },
            lens: if rng.chance(500) { Some(b"data safety".as_slice().into()) } else { None },
            max_verdicts: None,
            doing: None,
        }]);
        if facts.touched.whole {
            let path = if facts.touched.way_rules == 1 { b"docs/a.md".as_slice() } else { b"src/lib.rs" };
            facts.touched.way_rules = 0;
            policy.touch(&[path.into()], &mut facts.touched);
        }
        for requirement in [5, 6] {
            d.changes.get_mut(&task).unwrap().way_policy = None;
            let floor = d.judge_landing(5, requirement, 0, task, head, &facts, (reviews, None)).unwrap();
            d.changes.get_mut(&task).unwrap().way_policy = Some(Box::new(policy.clone()));
            let with_way = d.judge_landing(5, requirement, 0, task, head, &facts, (reviews, None)).unwrap();
            match floor {
                JudgeVerdict::Met => {}
                JudgeVerdict::Wait => assert_ne!(with_way, JudgeVerdict::Met, "seed {seed}, requirement {requirement}"),
                JudgeVerdict::Refuse => {
                    assert_eq!(with_way, JudgeVerdict::Refuse, "seed {seed}, requirement {requirement}");
                }
            }
        }
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one seeded record of interleaved copy acts and their invariants")]
fn copy_repair_interleaving_keeps_one_offer_pinned_to_its_start() {
    use crate::domain::copy_repair::{accept, validate};
    use crate::{
        CopyChange, CopyDue, CopyOffer, CopyOfferState, CopyRecord, CopyRepair, Event, FinishHook, HandedOffer,
        LandRefusal,
    };
    use skein_lib::Queue;
    use temper_engine_domain_forge_change as c;
    use temper_protocol_worker_wire::v1::{self as wire, Record as _};
    use tests::fixtures::{CHANGE, HEAD, adopted_domain, opening_row};

    const WAY: &[u8] = b"land";
    const HOLDER: u64 = 8;
    const CHILD: u64 = 93;
    let env = tests::env();
    for seed in 0..32 {
        let mut rng = Rng::new(seed);
        let mut d = adopted_domain();
        let mut row = opening_row();
        let mut policy = tests::standing::way::policy();
        policy.way = Some(WAY.into());
        row.way_policy = Some(Box::new(policy));
        row.opened_source =
            Some(crate::ChangeSource { branch: b"temper/7/o8".as_slice().into(), at: Some(HEAD), finish: None });
        row.change = c::hold_copy(row.change, HOLDER, HEAD, c::Repair::Ci, b"Checks failed", env.wall).change;
        let tag = crate::tag(row.repository.forge, row.repository.repository);
        let mut copy = CopyRecord::new(HOLDER, tag, HEAD);
        copy.change =
            Some(CopyChange { wake: None, task: CHANGE, offer: 1, commit: Some(HEAD), landed: false, onto: None });
        copy.due = Some(CopyDue::Repair { change: CHANGE, head: HEAD });
        d.copies.insert(HOLDER, copy).unwrap();
        d.changes.insert(CHANGE, row).unwrap();
        let mut head = HEAD;
        let mut selected = None;
        let mut leased = None;
        for step in 2_u32..64 {
            let row = d.change(CHANGE).unwrap();
            let mut out = Queue::uncapped();
            match rng.below(6) {
                0 | 1 if leased.is_none() => {
                    let (why, words): (_, &[u8]) = if rng.chance(500) {
                        (c::Repair::Ci, b"Checks failed")
                    } else {
                        (c::Repair::Review { head }, b"Review requested changes")
                    };
                    let refusal = c::hold_copy(row.change.clone(), HOLDER, head, why, words, env.wall);
                    assert_eq!(refusal.decision, c::Decision::Hold(c::Cause::Copy { holder: HOLDER }));
                    d.changes.get_mut(&CHANGE).unwrap().change = refusal.change;
                }
                2 => {
                    tests::outputs(
                        &mut d,
                        Event::ReleaseChange {
                            task: CHANGE,
                            release: Some(crate::TaskRelease {
                                revision: u64::from(step),
                                at: env.wall,
                                measure: false,
                            }),
                        },
                    );
                }
                3 => {
                    let from = if rng.chance(750) { head } else { [0; 32] };
                    let next = [u8::try_from(step + 64).unwrap(); 32];
                    let offer = CopyOffer {
                        wake: false,
                        landing: None,
                        kept_at: Wall::EPOCH,
                        goals: Box::default(),
                        documents: None,
                        number: step,
                        commit: next,
                        base: HEAD,
                        finish: FinishHook::None,
                        title: Box::new([]),
                        body: Box::new([]),
                        state: CopyOfferState::Standing,
                        repairs: Some(CopyRepair { change: CHANGE, head: from }),
                        way: Some(WAY.into()),
                        revision: 0,
                        recipe: Box::new([]),
                        spend: None,
                        prompt: Box::new([]),
                        hook: None,
                        recipe_digest: None,
                    };
                    d.copies.get_mut(&HOLDER).unwrap().offer = Some(offer.clone());
                    selected = Some((from, HandedOffer { holder: HOLDER, repository: tag, offer }));
                }
                4 => {
                    if let Some((from, offer)) = &selected {
                        let mut in_repair = false;
                        if let c::State::WaitingCopy { .. } = &row.change.state {
                            in_repair = true;
                        }
                        if let c::State::Held { hold, .. } = &row.change.state {
                            in_repair = hold.cause == (c::Cause::Copy { holder: HOLDER });
                        }
                        match validate(&d, offer, CHANGE) {
                            Ok(update) => {
                                assert!(in_repair && leased.is_none() && *from == head, "seed {seed} step {step}");
                                assert_eq!(update.head, head);
                                leased = Some((update.head, update.commit));
                                accept(&mut d, &env, CHANGE, update, &mut out);
                                d.changes.get_mut(&CHANGE).unwrap().delegate = Some((CHILD, c::Delegate::Finish));
                            }
                            Err(why) => assert_eq!(
                                why,
                                if in_repair && *from == head && leased.is_some() {
                                    LandRefusal::Busy { change: CHANGE }
                                } else {
                                    LandRefusal::HeadMoved { change: CHANGE }
                                }
                            ),
                        }
                    }
                }
                5 => {
                    if let Some((from, commit)) = leased.take() {
                        assert_eq!(from, head);
                        let result = wire::FinishAnswer::Passed(wire::Pushed { commit: Some(commit) })
                            .encode(&wire::CEILINGS)
                            .unwrap();
                        tests::outputs(
                            &mut d,
                            Event::DelegateResult {
                                task: CHANGE,
                                child: CHILD,
                                ended_at: None,
                                status: c::Status::Passed,
                                review_verdict: false,
                                no_change: false,
                                flake: false,
                                no_test: false,
                                failed: false,
                                lost: false,
                                cancelled: false,
                                words: result,
                            },
                        );
                        head = commit;
                    }
                }
                _ => {}
            }
            let row = d.change(CHANGE).unwrap();
            assert_eq!(row.change.last_head, Some(head), "seed {seed} step {step}");
            let pin = match &row.copy_update {
                Some(update) => Some((update.head, update.commit)),
                None => None,
            };
            assert_eq!(pin, leased);
            assert_eq!(row.change.repairs, 0);
        }
    }
}
