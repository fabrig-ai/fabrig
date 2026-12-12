//! Parts and row additions (client/forge/parts.md, 3; records.md, A project's changes; domain/trial.md, 6).
use super::{fixtures, v1};
use crate::v1::Record;
use alloc::boxed::Box;
use skein_lib::{List, Reader, Writer};

const HEADLINE_BYTES: u32 = 512;
const HOLD_CATEGORY_BYTES: u32 = 256;
const PANEL_AUTHORITY_BYTES: u32 = 512;
const PROVENANCE_TITLE_BYTES: u32 = 256; // ChangeFrom.title in client-wire-v1.schema.
// The longest emitted cause is the released task-count authority hold. Its
// fixed words (212 bytes) carry seven numbers of at most 20 digits each
// (temper-engine-domain-forge-change's authority_words).
const ROW_AUTHORITY_BYTES: u32 = 352;

fn authority_hold(reason_bytes: u32) -> v1::AttentionForgeHeld {
    v1::AttentionForgeHeld {
        since: u64::MAX,
        hold: v1::Hold::Authority(v1::AuthorityHold { reason: bytes(reason_bytes) }),
    }
}

fn held() -> v1::AttentionHeld {
    v1::AttentionHeld { task: 23, since: 31, hold: bytes(HOLD_CATEGORY_BYTES) }
}

fn bytes(count: u32) -> Box<[u8]> {
    let mut bytes = List::with_capacity(count);
    for _ in 0..count {
        bytes.push(b'x').expect("counted room");
    }
    bytes.into_boxed()
}

fn bound(path: v1::Path) -> v1::Problem {
    v1::Problem { path, reason: skein_codec::Reason::Bound }
}

#[test]
fn goal_part_keeps_a_report_at_its_headline_bound() {
    let limits = fixtures::limits();
    let report = v1::GoalReport { headline: bytes(HEADLINE_BYTES), at: 37 };
    let part = v1::GoalPart {
        report: Some(report),
        milestone: Some(12),
        own_branch: true,
        attention: Some(v1::Attention::ForgeHeld(authority_hold(ROW_AUTHORITY_BYTES))),
        closing: v1::GoalClosing::Landing,
        reds_owed: 0,
        live_tasks: None,
    };
    let mut writer =
        Writer::new(usize::try_from(part.measure(&v1::CEILINGS).expect("within ceilings")).expect("size fits"));
    part.write(&v1::CEILINGS, &mut writer).expect("encode goal");
    let encoded = writer.finish();
    assert!(encoded.len() <= usize::try_from(crate::GOAL_PART_BYTES).expect("goal kind bound"));
    let mut reader = Reader::new(&encoded);
    assert_eq!(v1::GoalPart::decode(&limits, &mut reader).expect("decode goal"), part);
    assert!(reader.is_empty());
    assert_eq!(
        (v1::GoalReport { headline: bytes(HEADLINE_BYTES + 1), at: 37 })
            .encode(&limits)
            .expect_err("headline past bound"),
        bound(v1::paths::GOAL_REPORT_HEADLINE)
    );
}

#[test]
fn goal_part_round_trips_its_branch_and_closing_facts() {
    for own_branch in [false, true] {
        for closing in
            [v1::GoalClosing::None, v1::GoalClosing::Closing, v1::GoalClosing::Landing, v1::GoalClosing::Resolving]
        {
            let part = v1::GoalPart {
                report: None,
                milestone: None,
                own_branch,
                attention: None,
                closing,
                reds_owed: 0,
                live_tasks: None,
            };
            let bytes = part.encode(&v1::CEILINGS).expect("encode goal part");
            assert_eq!(crate::decode_goal_part(&bytes, &v1::CEILINGS), Some(part));
        }
    }
}

#[test]
fn goal_part_defaults_each_earlier_layout() {
    let limits = &v1::CEILINGS;
    let part = v1::GoalPart {
        report: Some(v1::GoalReport { headline: Box::from(b"Build it".as_slice()), at: 37 }),
        milestone: Some(12),
        own_branch: true,
        attention: Some(v1::Attention::ForgeHeld(authority_hold(ROW_AUTHORITY_BYTES))),
        closing: v1::GoalClosing::None,
        reds_owed: 0,
        live_tasks: None,
    };
    let bytes = part.encode(limits).expect("encode goal part");
    let (before_reds, _) = bytes.split_last_chunk::<5>().expect("red count and absent live count");
    let before_closing = without_last_byte(before_reds, 0);
    assert_eq!(crate::decode_goal_part(before_closing, limits), Some(part.clone()));
    assert!(crate::decode_goal_part(&before_closing[..before_closing.len() - 1], limits).is_none());

    let part = v1::GoalPart { attention: None, ..part };
    let bytes = part.encode(limits).expect("encode goal without attention");
    let (before_reds, _) = bytes.split_last_chunk::<5>().expect("red count and absent live count");
    let before_closing = without_last_byte(before_reds, 0);
    let before_attention = without_last_byte(before_closing, 0);
    assert_eq!(crate::decode_goal_part(before_attention, limits), Some(part.clone()));
    let before_branch = without_last_byte(before_attention, 1);
    assert_eq!(crate::decode_goal_part(before_branch, limits), Some(v1::GoalPart { own_branch: false, ..part }));
    assert!(crate::decode_goal_part(&before_branch[..before_branch.len() - 1], limits).is_none());
    for (prefix, tail) in [(before_branch, 2), (before_closing, 4), (before_reds, 0), (bytes.as_ref(), 0)] {
        let mut writer = Writer::new(prefix.len() + 1);
        writer.put(prefix).expect("part prefix");
        writer.put(&[tail]).expect("part tail");
        assert!(crate::decode_goal_part(&writer.finish(), limits).is_none());
    }
}

#[test]
fn previous_goal_parts_default_the_count_but_keep_red_attention() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::Buffer;

    const OWED: u32 = 2; // The fixture owes two distinct findings.
    let current = schema::parse(crate::CLIENT_SCHEMA.as_bytes()).expect("current GoalPart layout");
    let prior_text = crate::CLIENT_SCHEMA
        .replacen(
            "enum GoalClosing { none, closing, landing, resolving }",
            "enum GoalClosing { none, closing, landing }",
            1,
        )
        .replacen(
            "closing: GoalClosing = none reds_owed: u32 = 0 live_tasks: option u32 = none }",
            "closing: GoalClosing = none }",
            1,
        );
    let prior = schema::parse(prior_text.as_bytes()).expect("GoalPart without the count");
    let current_root = current.root(b"GoalPart", None).unwrap();
    let prior_root = prior.root(b"GoalPart", None).unwrap();
    let down = Plan::between(Mode::Read, &current, current_root, &[], &prior, prior_root, &[]).unwrap();
    let up = Plan::between(Mode::Read, &prior, prior_root, &[], &current, current_root, &[]).unwrap();
    let mut work = Workspace::new();
    let mut old = Buffer::with_capacity(crate::GOAL_PART_BYTES);
    let mut lifted = Buffer::with_capacity(crate::GOAL_PART_BYTES);
    let limits = &v1::CEILINGS;
    for (attention, legacy_owed) in [(None, 0), (Some(v1::Attention::Reds(v1::AttentionReds { owed: OWED })), OWED)] {
        let part = v1::GoalPart {
            report: None,
            milestone: None,
            own_branch: true,
            attention,
            closing: v1::GoalClosing::Landing,
            reds_owed: OWED,
            live_tasks: None,
        };
        let encoded = part.encode(limits).unwrap();
        assert!(work.fit(&down));
        down.convert(&encoded, &mut old, &mut work).expect("derive old bytes from schema");
        assert!(work.fit(&up));
        up.convert(old.as_slice(), &mut lifted, &mut work).expect("old layout adds the default");
        let expected = v1::GoalPart { reds_owed: 0, ..part };
        assert_eq!(v1::GoalPart::decode(limits, &mut Reader::new(lifted.as_slice())).unwrap(), expected);
        let decoded = crate::decode_goal_part(old.as_slice(), limits).expect("opaque part default");
        assert_eq!(decoded, expected);
        assert_eq!(decoded.reds_owed(), legacy_owed);
        let resolving = v1::GoalPart { closing: v1::GoalClosing::Resolving, ..expected };
        let encoded = resolving.encode(limits).unwrap();
        assert!(work.fit(&down));
        assert!(down.convert(&encoded, &mut old, &mut work).is_err(), "the prior enum cannot say resolving");
    }
}

#[test]
fn chat_part_keeps_a_document_at_its_bound() {
    let limits = fixtures::limits();
    let part = v1::ChatPart { document: Some(bytes(512)) };
    let mut writer =
        Writer::new(usize::try_from(part.measure(&v1::CEILINGS).expect("within ceilings")).expect("size fits"));
    part.write(&v1::CEILINGS, &mut writer).expect("encode chat");
    let encoded = writer.finish();
    let mut reader = Reader::new(&encoded);
    assert_eq!(v1::ChatPart::decode(&limits, &mut reader).expect("decode chat"), part);
    assert!(reader.is_empty());
    assert_eq!(
        (v1::ChatPart { document: Some(bytes(513)) }).encode(&limits).expect_err("document past bound"),
        bound(v1::paths::CHAT_PART_DOCUMENT)
    );
}

fn milestone(goals: List<v1::MilestoneGoal>) -> v1::MilestonePart {
    let totals = v1::MilestoneTotals {
        task: 12,
        done: 1,
        failed: 2,
        closed: 3,
        live: 16,
        ended: None,
        last_landing: None,
        spent: 700,
        reds: 3,
    };
    v1::MilestonePart {
        whole: Some(29),
        totals,
        goals,
        more: 6,
        attention: None,
        live_goals: None,
        waiting_goals: None,
    }
}

#[test]
fn milestone_part_keeps_sixteen_goals_at_their_byte_bounds() {
    let limits = fixtures::limits();
    let goal = v1::MilestoneGoal { line: bytes(16384), headline: Some(bytes(512)) };
    let mut goals = List::with_capacity(16);
    for _ in 0_u32..16 {
        goals.push(goal.clone()).expect("sixteen slots");
    }
    let mut part = milestone(goals);
    part.attention = Some(v1::Attention::ForgeHeld(authority_hold(PANEL_AUTHORITY_BYTES)));
    part.live_goals = Some(v1::MilestoneLiveGoals::Landing);
    let answer = v1::MilestoneAnswer { result: v1::MilestoneResult::Totals(part.totals.clone()) };
    assert_eq!(crate::decode_milestone_answer(&crate::milestone_answer(&answer), &limits), Some(answer));
    let mut writer = Writer::new(usize::try_from(part.measure(&limits).expect("bounded part")).expect("size fits"));
    part.write(&limits, &mut writer).expect("encode milestone");
    let encoded = writer.finish();
    let mut reader = Reader::new(&encoded);
    assert_eq!(v1::MilestonePart::decode(&limits, &mut reader).expect("decode milestone"), part);
    assert!(reader.is_empty());
    let mut goals = List::with_capacity(17);
    for _ in 0_u32..17 {
        goals.push(goal.clone()).expect("seventeen slots");
    }
    assert_eq!(
        (milestone(goals)).encode(&limits).expect_err("seventeen goals"),
        bound(v1::paths::MILESTONE_PART_GOALS)
    );
    assert_eq!(
        (v1::MilestoneGoal { line: bytes(16385), headline: None }).encode(&limits).expect_err("line past bound"),
        bound(v1::paths::MILESTONE_GOAL_LINE)
    );
    assert_eq!(
        (v1::MilestoneGoal { line: bytes(1), headline: Some(bytes(513)) })
            .encode(&limits)
            .expect_err("headline past bound"),
        bound(v1::paths::MILESTONE_GOAL_HEADLINE)
    );
}

#[test]
fn older_milestone_parts_default_only_at_field_boundaries() {
    let limits = &v1::CEILINGS;
    let empty = milestone(List::with_capacity(0));
    let held = v1::MilestonePart {
        attention: Some(v1::Attention::ForgeHeld(authority_hold(PANEL_AUTHORITY_BYTES))),
        ..empty.clone()
    };
    let landing = v1::MilestonePart { live_goals: Some(v1::MilestoneLiveGoals::Landing), ..held.clone() };
    let empty_bytes = empty.encode(limits).expect("milestone part");
    let held_bytes = held.encode(limits).expect("milestone with attention");
    let landing_bytes = landing.encode(limits).expect("milestone with a live figure");
    for (bytes, expected) in [
        (without_last_byte(without_last_byte(without_last_byte(&empty_bytes, 0), 0), 0), Some(empty)),
        (without_last_byte(without_last_byte(&held_bytes, 0), 0), Some(held)),
        (without_last_byte(without_last_byte(&landing_bytes, 0), 0), None),
    ] {
        assert_eq!(crate::decode_milestone_part(bytes, limits), expected);
    }
}

fn without_last_byte(bytes: &[u8], expected: u8) -> &[u8] {
    let (marker, prior) = bytes.split_last().expect("encoded marker");
    assert_eq!(*marker, expected);
    prior
}

#[test]
fn change_parts_round_trip_each_attention_variant() {
    let limits = &v1::CEILINGS;
    for attention in [
        v1::Attention::Held(held()),
        v1::Attention::ForgeHeld(authority_hold(PANEL_AUTHORITY_BYTES)),
        v1::Attention::Failed(v1::AttentionFailed { at: Some(31) }),
        v1::Attention::Repairing(v1::AttentionRepairing { why: v1::Reason::Ci }),
        v1::Attention::Reds(v1::AttentionReds { owed: 2 }),
    ] {
        let part = v1::ChangePart {
            attention: Some(attention),
            goal_branch_landing: None,
            recipe: None,
            step: None,
            doing: None,
        };
        let bytes = part.encode(limits).expect("encode change part");
        assert!(bytes.len() <= usize::try_from(crate::CHANGE_PART_BYTES).expect("change kind bound"));
        assert_eq!(v1::ChangePart::decode(limits, &mut Reader::new(&bytes)), Ok(part));
    }
}

#[test]
fn trial_row_keeps_run_wait_at_its_bound() {
    let limits = fixtures::limits();
    let parts = v1::TrialRow {
        account: 1,
        task: Some(3),
        took: None,
        step: v1::TrialStep::Answers,
        state: v1::TrialState::Running,
        run_wait: Some(bytes(1024)),
    };
    let row = parts.clone();
    let mut writer =
        Writer::new(usize::try_from(row.measure(&v1::CEILINGS).expect("within ceilings")).expect("size fits"));
    row.write(&v1::CEILINGS, &mut writer).expect("encode trial");
    let encoded = writer.finish();
    let mut reader = Reader::new(&encoded);
    assert_eq!(v1::TrialRow::decode(&limits, &mut reader).expect("decode trial"), row);
    assert!(reader.is_empty());
    assert_eq!(
        (v1::TrialRow { run_wait: Some(bytes(1025)), ..parts }).encode(&limits).expect_err("run wait past bound"),
        bound(v1::paths::TRIAL_ROW_RUN_WAIT)
    );
}

#[test]
fn need_part_keeps_four_nodes_three_titles_and_a_card_at_their_bounds() {
    use v1::NeedNodeKind::{Build, Change, Chat, Goal};
    const CHAT: u64 = 40;
    const MILESTONE: u64 = 41;
    const GOAL: u64 = 42;
    const CHANGE: u64 = 43;
    const BUILD: u64 = 44;
    let from = |task| Some(v1::ChangeFrom { task, title: bytes(PROVENANCE_TITLE_BYTES) });
    let path = List::from_boxed(Box::new([
        v1::NeedNode { task: BUILD, kind: Build },
        v1::NeedNode { task: CHANGE, kind: Change },
        v1::NeedNode { task: GOAL, kind: Goal },
        v1::NeedNode { task: CHAT, kind: Chat },
    ]));
    let max = u64::MAX;
    let reach = v1::Reach {
        kind: v1::ReachKind::Dependency,
        class: v1::ReachClass::MustAsk,
        reason: v1::ReachReason::Set(v1::ReachSet { number: u8::MAX, name: bytes(32) }),
        under: u8::MAX,
        sets: u8::MAX,
        matched: u8::MAX,
        dial: v1::ReachDial::HandsOff,
        words: bytes(120),
    };
    let mut part = v1::NeedPart {
        requester: from(CHANGE),
        milestone: from(MILESTONE),
        goal: from(GOAL),
        path,
        card: Some(v1::NeedCard { asker: max, question: max, reach }),
    };
    let limits = &v1::CEILINGS;
    let encoded = part.encode(limits).expect("four nodes and three titles at the schema bound");
    assert!(encoded.len() <= usize::try_from(crate::NEED_PART_BYTES).expect("need kind bound"));
    assert_eq!(crate::decode_need_part(&encoded, limits).as_ref(), Some(&part));

    let mut five = List::with_capacity(part.path.len() + 1);
    for node in &part.path {
        five.push(node.clone()).expect("path node");
    }
    five.push(v1::NeedNode { task: MILESTONE, kind: v1::NeedNodeKind::Milestone }).expect("fifth node");
    part.path = five;
    assert_eq!(part.encode(limits).expect_err("five nodes"), bound(v1::paths::NEED_PART_PATH));
}

#[test]
fn a_need_part_without_the_path_field_defaults_to_empty() {
    let limits = &v1::CEILINGS;
    let part = v1::NeedPart {
        requester: Some(v1::ChangeFrom { task: 3, title: Box::from(b"Build it".as_slice()) }),
        milestone: None,
        goal: None,
        path: List::with_capacity(0),
        card: None,
    };
    let encoded = part.encode(limits).expect("need part");
    let before_card = without_last_byte(&encoded, 0);
    let legacy = before_card.strip_suffix(&0_u32.to_be_bytes()).expect("empty path count");
    assert!(crate::decode_need_part(without_last_byte(before_card, 0), limits).is_none());
    assert_eq!(crate::decode_need_part(legacy, limits), Some(part));
}

#[test]
fn landed_rows_keep_provenance_and_signer_names_at_their_bounds() {
    let limits = fixtures::limits();
    let from = v1::ChangeFrom { task: 41, title: bytes(256) };
    let sign_parts = v1::ChangesSigned { party: 7, head: [1; 32], at: 5, name: Some(bytes(256)) };
    let sign = sign_parts.clone();
    let mut signed = List::with_capacity(1);
    signed.push(sign).expect("one sign-off");
    let row = v1::ChangesLanded {
        work: None,
        task: 6,
        title: bytes(256),
        at: 11,
        commit: [2; 32],
        default_branch: true,
        signed,
        goal: Some(from.clone()),
        chat: Some(from.clone()),
        milestone: Some(from),
    };
    let mut writer =
        Writer::new(usize::try_from(row.measure(&v1::CEILINGS).expect("within ceilings")).expect("size fits"));
    row.write(&v1::CEILINGS, &mut writer).expect("encode landed");
    let encoded = writer.finish();
    let mut reader = Reader::new(&encoded);
    assert_eq!(v1::ChangesLanded::decode(&limits, &mut reader).expect("decode landed"), row);
    assert!(reader.is_empty());
    assert_eq!(
        (v1::ChangeFrom { task: 41, title: bytes(257) }).encode(&limits).expect_err("provenance title past bound"),
        bound(v1::paths::CHANGE_FROM_TITLE)
    );
    assert_eq!(
        (v1::ChangesSigned { name: Some(bytes(257)), ..sign_parts })
            .encode(&limits)
            .expect_err("signer name past bound"),
        bound(v1::paths::CHANGES_SIGNED_NAME)
    );
}

#[test]
fn attention_layouts_keep_old_tags_and_refuse_unknown_repairs() {
    use skein_codec::{
        layout::{Misconverted, Mode, Plan, Refused, Workspace},
        schema,
    };
    use skein_lib::Buffer;
    use v1::Attention as A;

    const CLOSE: &str = ", close_repairing: boxed AttentionClose";
    const HOLDS: &str = ", held_repairing: AttentionHeld, forge_held_repairing: AttentionForgeHeld";
    const CLOSE_TAG: u8 = 5;
    const HELD_REPAIRING_TAG: u8 = 6;
    const FORGE_HELD_REPAIRING_TAG: u8 = 7;
    let source = crate::CLIENT_SCHEMA;
    let before_holds = source.replace(HOLDS, "");
    let before_close = before_holds.replace(CLOSE, "");
    let current = schema::parse(source.as_bytes()).expect("current Attention layout");
    let new = current.root(b"Attention", None).unwrap();
    assert_eq!(crate::CLIENT_VERSION, 47);
    let cases = [
        (0, A::Held(held()), "held"),
        (1, A::ForgeHeld(authority_hold(PANEL_AUTHORITY_BYTES)), "forge_held"),
        (2, A::Failed(v1::AttentionFailed { at: Some(31) }), "failed"),
        (3, A::Repairing(v1::AttentionRepairing { why: v1::Reason::Ci }), "repairing"),
        (4, A::Reds(v1::AttentionReds { owed: 2 }), "reds"),
        (CLOSE_TAG, A::CloseRepairing(Box::new(v1::AttentionClose { refusal: None })), "close_repairing"),
        (
            CLOSE_TAG,
            A::CloseRepairing(Box::new(v1::AttentionClose {
                refusal: Some(v1::CloseFailures { names: List::with_capacity(0), more: 0 }),
            })),
            "close_repairing",
        ),
        (HELD_REPAIRING_TAG, A::HeldRepairing(held()), "held_repairing"),
        (
            FORGE_HELD_REPAIRING_TAG,
            A::ForgeHeldRepairing(authority_hold(PANEL_AUTHORITY_BYTES)),
            "forge_held_repairing",
        ),
    ];
    let mut work = Workspace::new();
    let mut converted = Buffer::with_capacity(crate::GOAL_PART_BYTES);
    for (schema, first_absent) in [(before_close, CLOSE_TAG), (before_holds, HELD_REPAIRING_TAG)] {
        let prior = schema::parse(schema.as_bytes()).expect("previous Attention layout");
        let old = prior.root(b"Attention", None).unwrap();
        let up = Plan::between(Mode::Read, &prior, old, &[], &current, new, &[]).expect("keep prior variants");
        let down = Plan::between(Mode::Read, &current, new, &[], &prior, old, &[]).expect("downgrade per value");
        for (tag, fact, name) in &cases {
            let encoded = fact.encode(&v1::CEILINGS).expect("known tag");
            assert_eq!(encoded.first(), Some(tag));
            assert_eq!(A::decode(&v1::CEILINGS, &mut Reader::new(&encoded)).as_ref(), Ok(fact));
            if *tag < first_absent {
                for plan in [&down, &up] {
                    assert!(work.fit(plan));
                    plan.convert(&encoded, &mut converted, &mut work).expect("old tags unchanged in both directions");
                    assert_eq!(converted.as_slice(), encoded.as_ref());
                }
            } else {
                assert!(work.fit(&down));
                let Err(Misconverted::Refused(index)) = down.convert(&encoded, &mut converted, &mut work) else {
                    panic!("the older target cannot represent {name}");
                };
                assert_eq!(down.refusal(index), Some((Refused::Variant, "Attention", *name)));
            }
        }
    }
}

#[test]
fn repairing_holds_round_trip_within_the_row_part_bounds() {
    let limits = &v1::CEILINGS;
    for attention in
        [v1::Attention::HeldRepairing(held()), v1::Attention::ForgeHeldRepairing(authority_hold(ROW_AUTHORITY_BYTES))]
    {
        let goal = v1::GoalPart {
            report: Some(v1::GoalReport { headline: bytes(HEADLINE_BYTES), at: 37 }),
            milestone: Some(12),
            own_branch: true,
            attention: Some(attention.clone()),
            closing: v1::GoalClosing::Closing,
            reds_owed: 0,
            live_tasks: None,
        };
        let encoded = goal.encode(limits).expect("bounded goal part");
        assert!(encoded.len() <= usize::try_from(crate::GOAL_PART_BYTES).unwrap());
        assert_eq!(crate::decode_goal_part(&encoded, limits), Some(goal));

        let mut milestone = milestone(List::from_boxed(Box::new([v1::MilestoneGoal {
            line: bytes(16384),
            headline: Some(bytes(HEADLINE_BYTES)),
        }])));
        milestone.attention = Some(attention.clone());
        let encoded = milestone.encode(limits).expect("bounded milestone part");
        assert!(encoded.len() <= usize::try_from(crate::MILESTONE_PART_BYTES).unwrap());
        assert_eq!(crate::decode_milestone_part(&encoded, limits), Some(milestone));

        let change = v1::ChangePart {
            attention: Some(attention),
            goal_branch_landing: Some(v1::GoalBranchLanding { goal: 12, at: 37 }),
            recipe: Some(bytes(32)),
            step: Some(v1::ChangeStep::Repairing),
            doing: None,
        };
        let encoded = change.encode(limits).expect("bounded change part");
        assert!(encoded.len() <= usize::try_from(crate::CHANGE_PART_BYTES).unwrap());
        let mut reader = Reader::new(&encoded);
        assert_eq!(v1::ChangePart::decode(limits, &mut reader), Ok(change));
        assert!(reader.is_empty());
    }
}

#[test]
fn the_largest_fitted_refusal_and_goal_headline_share_a_part() {
    // One-byte names separated by ", " give the largest wire overhead per
    // byte of the fitted 256-byte line. 70 names fill the whole line.
    const NAMES: u32 = 70; // (256 - 48 + 2) / 3
    let mut names = List::with_capacity(NAMES);
    for _ in 0..NAMES {
        names.push(bytes(1)).unwrap();
    }
    let part = v1::GoalPart {
        report: Some(v1::GoalReport { headline: bytes(HEADLINE_BYTES), at: 37 }),
        milestone: Some(12),
        own_branch: true,
        attention: Some(v1::Attention::CloseRepairing(Box::new(v1::AttentionClose {
            refusal: Some(v1::CloseFailures { names, more: 0 }),
        }))),
        closing: v1::GoalClosing::Closing,
        reds_owed: 0,
        live_tasks: None,
    };
    let encoded = part.encode(&v1::CEILINGS).expect("bounded goal part");
    assert!(encoded.len() <= usize::try_from(crate::GOAL_PART_BYTES).unwrap());
    assert_eq!(crate::decode_goal_part(&encoded, &fixtures::limits()), Some(part));
}

#[test]
fn work_facts_round_trip_and_default_at_the_old_layout() {
    const OPTIONAL_U32_BYTES: usize = 5; // Option tag and count.
    let limits = &v1::CEILINGS;
    let goal = v1::GoalPart {
        report: None,
        milestone: None,
        own_branch: true,
        attention: None,
        closing: v1::GoalClosing::None,
        reds_owed: 0,
        live_tasks: Some(5),
    };
    let bytes = goal.encode(limits).unwrap();
    let (old, _) = bytes.split_last_chunk::<OPTIONAL_U32_BYTES>().unwrap();
    assert_eq!(crate::decode_goal_part(&bytes, limits), Some(goal.clone()));
    assert_eq!(crate::decode_goal_part(old, limits), Some(v1::GoalPart { live_tasks: None, ..goal }));
    assert!(crate::decode_goal_part(without_last_byte(&bytes, 5), limits).is_none());

    let part = v1::MilestonePart { waiting_goals: Some(2), ..milestone(List::uncapped()) };
    let bytes = part.encode(limits).unwrap();
    let (old, _) = bytes.split_last_chunk::<OPTIONAL_U32_BYTES>().unwrap();
    assert_eq!(crate::decode_milestone_part(&bytes, limits), Some(part.clone()));
    assert_eq!(crate::decode_milestone_part(old, limits), Some(v1::MilestonePart { waiting_goals: None, ..part }));
    assert!(crate::decode_milestone_part(without_last_byte(&bytes, 2), limits).is_none());
}

const WORD: &[u8] = b"implementing";
const BOUND_WORD: &[u8; 14] = b"r\xc3\xa9visant tout";

fn change_part(step: Option<v1::ChangeStep>, doing: Option<Box<[u8]>>) -> v1::ChangePart {
    v1::ChangePart { attention: None, goal_branch_landing: None, recipe: None, step, doing }
}

#[test]
fn a_doing_word_round_trips_with_each_step() {
    use v1::ChangeStep::{Building, Repairing, Resolving, Reviewing};

    let limits = &v1::CEILINGS;
    for step in [Building, Repairing, Resolving, Reviewing] {
        let part = change_part(Some(step), Some(WORD.into()));
        let bytes = part.encode(limits).expect("encode change part");
        assert_eq!(crate::decode_change_part(&bytes, limits), Some(part));
    }
}

#[test]
fn a_full_change_part_fits_the_row_budget() {
    let limits = &v1::CEILINGS;
    // A fitted close refusal (see the goal part test above) is smaller
    // than an authority reason at its wire ceiling.
    let part = v1::ChangePart {
        attention: Some(v1::Attention::ForgeHeld(authority_hold(limits.authority_hold_reason))),
        goal_branch_landing: Some(v1::GoalBranchLanding { goal: u64::MAX, at: u64::MAX }),
        recipe: Some(bytes(limits.change_part_recipe_some)),
        step: Some(v1::ChangeStep::Building),
        doing: Some(BOUND_WORD.as_slice().into()),
    };
    assert!(part.measure(limits).expect("measure full change part") <= crate::CHANGE_PART_BYTES);
}

#[test]
fn a_doing_word_one_byte_over_the_bound_is_refused() {
    const TOO_LONG: &[u8; BOUND_WORD.len() + 1] = b"implementations";
    let limits = &v1::CEILINGS;
    let part = change_part(None, Some(TOO_LONG.as_slice().into()));
    assert_eq!(part.encode(limits), Err(bound(v1::paths::CHANGE_PART_DOING)));
}

#[test]
fn each_earlier_change_part_defaults_only_its_missing_fields() {
    const GOAL: u64 = 7;
    const LANDED_AT: u64 = 31;
    const LANDING_BYTES: usize = 1 + 8 + 8; // Option tag, goal number and wall.
    const RECIPE: &[u8] = b"r";
    const RECIPE_BYTES: usize = 1 + 4 + RECIPE.len(); // Option tag, byte count and text.
    const STEP_BYTES: usize = 1 + 1; // Option tag and step tag.

    let limits = &v1::CEILINGS;
    let oldest = v1::ChangePart { attention: Some(v1::Attention::Held(held())), ..change_part(None, None) };
    let with_clock = v1::ChangePart {
        goal_branch_landing: Some(v1::GoalBranchLanding { goal: GOAL, at: LANDED_AT }),
        ..oldest.clone()
    };
    let with_recipe = v1::ChangePart { recipe: Some(RECIPE.into()), ..with_clock.clone() };
    let with_step = v1::ChangePart { step: Some(v1::ChangeStep::Building), ..with_recipe.clone() };
    let encoded = with_step.encode(limits).expect("encode change part");
    let before_doing = without_last_byte(&encoded, 0);
    let (before_step, _) = before_doing.split_last_chunk::<STEP_BYTES>().unwrap();
    let (before_recipe, _) = before_step.split_last_chunk::<RECIPE_BYTES>().unwrap();
    let (before_clock, _) = before_recipe.split_last_chunk::<LANDING_BYTES>().unwrap();
    for (prior, expected) in
        [(before_doing, with_step), (before_step, with_recipe), (before_recipe, with_clock), (before_clock, oldest)]
    {
        assert_eq!(crate::decode_change_part(prior, limits), Some(expected));
    }
}

#[test]
fn a_cut_inside_change_part_text_is_refused() {
    const OPTION_TAG: usize = 1;
    const TEXT_COUNT: usize = 4;
    const TEXT_HEAD: usize = OPTION_TAG + TEXT_COUNT;
    // A one-byte text can be completed by padding alone. It must still
    // be refused when the payload is absent.
    const RECIPE: &[u8] = b"r";
    const SHORT_WORD: &[u8] = b"a";
    const SHORT_TEXT_BYTES: usize = TEXT_HEAD + SHORT_WORD.len();
    const AFTER_RECIPE: usize = 2; // The absent step and doing tags.

    let limits = &v1::CEILINGS;
    let no_text = change_part(None, None);
    let word = change_part(None, Some(SHORT_WORD.into())).encode(limits).expect("encode word");
    let recipe = v1::ChangePart { recipe: Some(RECIPE.into()), ..no_text }.encode(limits).expect("encode recipe");
    let (recipe, _) = recipe.split_last_chunk::<AFTER_RECIPE>().unwrap();
    for encoded in [word.as_ref(), recipe] {
        for omitted in 1..SHORT_TEXT_BYTES {
            let end = encoded.len().checked_sub(omitted).unwrap();
            assert!(crate::decode_change_part(encoded.get(..end).unwrap(), limits).is_none());
        }
    }
}

#[test]
fn a_cut_inside_the_landing_clock_is_refused() {
    const LANDING: v1::GoalBranchLanding = v1::GoalBranchLanding { goal: 7, at: 31 };
    const AFTER_LANDING: usize = 3; // The absent recipe, step and doing tags.
    let limits = &v1::CEILINGS;
    let bytes = v1::ChangePart { goal_branch_landing: Some(LANDING), ..change_part(None, None) }
        .encode(limits)
        .expect("encode change part");
    let (clock, _) = bytes.split_last_chunk::<AFTER_LANDING>().unwrap();
    assert!(crate::decode_change_part(without_last_byte(clock, 31), limits).is_none());
}

#[test]
fn change_part_steps_round_trip_and_refuse_malformed_tails() {
    use v1::ChangeStep::{Building, Repairing, Resolving, Reviewing};

    let limits = &v1::CEILINGS;
    for (tag, step) in [(0, Building), (1, Repairing), (2, Resolving), (3, Reviewing)] {
        let part = change_part(Some(step), None);
        let bytes = part.encode(limits).unwrap();
        let missing_step_tag = without_last_byte(without_last_byte(&bytes, 0), tag);
        assert_eq!(crate::decode_change_part(&bytes, limits), Some(part));
        assert!(crate::decode_change_part(missing_step_tag, limits).is_none());
        let unknown_tag = skein_lib::bytes::concat(&[missing_step_tag, &[4]]);
        assert!(crate::decode_change_part(&unknown_tag, limits).is_none());
        let trailing_byte = skein_lib::bytes::concat(&[&bytes, &[0]]);
        assert!(crate::decode_change_part(&trailing_byte, limits).is_none());
    }
}
