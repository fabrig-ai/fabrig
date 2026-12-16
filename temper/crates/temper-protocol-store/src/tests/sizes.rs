use super::fixtures;
use crate::{Undecodable, application, keys, records};
use skein_codec::Record;
use temper_engine_domain_forge_vocabulary as forge;

// Writes holds up to 32 entries, each with an optional 33-byte DeliveryFacts payload and its tag.
// Writes dominates Row at the fixture limits; the row adds its two-byte version and one-byte variant tag.
const APPLICATION_ROW_BYTES: u32 = 18_168_699;
const WRITES_BYTES: u64 = 18_168_696;

// Both TierRow bounds include 2,101 bytes for the optional whole execution, 55,629 for
// the optional job reading (each with its tag), and 8,196 for job observations (length + 8,192 bytes).
// At the fixture limits, each waiting filing can blame landings with up to 64 members apiece.
// The whole-run number takes a one-byte option tag and an eight-byte run id.
const FIXTURE_TIER_ROW_BYTES: u64 = 6_298_456;
const CEILING_TIER_ROW_BYTES: u64 = 1_911_427_192;

#[test]
fn the_application_sizes_are_the_largest_key_and_row() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).expect("fixture bounds");
    let limits = bounds.limits();
    assert_eq!(crate::v25::Writes::encoded_bound(limits), Some(WRITES_BYTES));
    // The counters add 16 bytes and 64 sent-file entries add up to 12,292 bytes with their list length.
    // The optional turn snapshot adds 1 tag + 4 length + 16 * 8 file numbers = 133 bytes.
    // CopyChange.wake takes a one-byte option tag and an eight-byte wall. CopyOffer.wake takes
    // one byte on the current offer and on each of the 16 kept exit offers.
    assert_eq!(crate::v25::CopyRecord::encoded_bound(limits), Some(15_387_909));
    assert_eq!(crate::v25::MilestoneStart::encoded_bound(limits), Some(78_989));
    assert_eq!(crate::v25::DotTemperRevision::encoded_bound(limits), Some(4_204_147));
    assert_eq!(crate::v25::RepositoryRevision::encoded_bound(limits), Some(4_199_277));
    assert_eq!(crate::v25::TierRow::encoded_bound(limits), Some(FIXTURE_TIER_ROW_BYTES));
    assert_eq!(
        application(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes),
        Some(jig_protocol_store::sizes::Application {
            version: crate::STORE_VERSION,
            key: 525,
            value: APPLICATION_ROW_BYTES
        })
    );
}
#[test]
fn the_change_bound_follows_the_tier_landings_ceilings() {
    let ceilings = crate::v25::CEILINGS;
    let least = ceilings
        .tier_row_pending
        .min(ceilings.tier_run_landings)
        .min(ceilings.tier_finding_blamed)
        .min(ceilings.tier_probe_waiting)
        .min(ceilings.tier_posting_landings);
    let bound = crate::forge_changes_bound().expect("tier rows hold a landing");
    assert_eq!(crate::tier_landings_ceiling(), least);
    assert_eq!(
        [
            ceilings.tier_row_pending,
            ceilings.tier_run_landings,
            ceilings.tier_finding_blamed,
            ceilings.tier_probe_waiting,
            ceilings.tier_posting_landings
        ],
        [1537; 5]
    );
    assert_eq!(bound, 768);
    assert_eq!(crate::test_id_ceiling(), 1024);
    assert_eq!(
        [ceilings.failing_test_test_id, ceilings.tier_flake_test, ceilings.receipt_test_key],
        [1024, 1024, 4096]
    );
    assert_eq!(bound, (least - 1) / 2);
    assert_eq!(crate::v25::TierRow::encoded_bound(&ceilings), Some(CEILING_TIER_ROW_BYTES));
    let mut forge = fixtures::LIMITS;
    forge.changes = bound;
    let limits = records::limits(&forge).unwrap();
    assert_eq!(limits.tier_row_pending, 2 * bound + 1);
    assert_eq!(limits.tier_run_landings, 2 * bound + 1);
    assert_eq!(limits.tier_finding_blamed, 2 * bound + 1);
    assert_eq!(limits.tier_probe_waiting, 2 * bound + 1);
    assert_eq!(limits.tier_posting_landings, 2 * bound + 1);
    crate::v25::check_limits(&limits).expect("the boundary fits all five ceilings");
    forge.changes = bound + 1;
    assert!(crate::v25::check_limits(&records::limits(&forge).unwrap()).is_err());
}

#[test]
fn limits_past_a_ceiling_have_no_sizes() {
    for (name, field, value) in [("name", 0_u8, 4097_u32), ("answer", 1, 1_048_577)] {
        let mut limits = fixtures::LIMITS;
        match field {
            0 => limits.name_bytes = value,
            1 => limits.client.answer_bytes = value,
            _ => panic!("table field"),
        }
        assert_eq!(application(&limits, limits.client.op_bytes), None, "{name}");
    }
}
#[test]
fn a_row_whose_key_disagrees_with_its_record_is_undecodable() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).expect("fixture limits fit");
    let row = forge::Stored::Landed { commit: [1; 32], task: 2 };
    let value = records::encode(&row);
    for (name, other) in [
        ("right key", forge::Key::Landed([1; 32])),
        ("wrong commit", forge::Key::Landed([9; 32])),
        ("wrong family", forge::Key::Change(2)),
    ] {
        let key = keys::encode(&other, u32::MAX).expect("a fixed key fits");
        if name == "right key" {
            assert_eq!(records::row(&key, &value, &bounds), Ok(row.clone()));
        } else {
            assert_eq!(records::row(&key, &value, &bounds), Err(Undecodable::Malformed), "{name}");
        }
    }
    assert_eq!(records::row(&[], &value, &bounds), Err(Undecodable::Malformed), "malformed key");
    let key = keys::encode(&forge::Key::Landed([1; 32]), u32::MAX).expect("a fixed key fits");
    assert_eq!(records::row(&key, &[], &bounds), Err(Undecodable::Malformed), "malformed value");
}
#[test]
fn the_store_version_is_twenty_five() {
    assert_eq!(crate::STORE_VERSION, 25);
}

#[test]
fn plan_text_uses_the_body_bound_without_changing_the_format() {
    // Eight items grow from 256 bytes of text each to 512 bytes each.
    const EXTRA_PLAN_BYTES: u64 = 2048;
    // Decode peak 5,888 bytes, measured 2026-10-29; plus a quarter, rounded up to two significant digits.
    const ISSUE_ROW_BEFORE_HEAP_CEILING: u64 = 7_400;
    // Decode peak 7,936 bytes, measured 2026-10-29; plus a quarter, rounded up to two significant digits.
    const ISSUE_ROW_AFTER_HEAP_CEILING: u64 = 10_000;
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).expect("fixture bounds");
    let after = *bounds.limits();
    let before = crate::v25::Limits { plan_item_text: fixtures::LIMITS.issue_policy.comment_bytes, ..after };
    let old_view = crate::v25::GoalView::encoded_bound(&before).expect("old view size");
    let new_view = crate::v25::GoalView::encoded_bound(&after).expect("new view size");
    assert_eq!(new_view - old_view, EXTRA_PLAN_BYTES);
    // The schema's fixed framing plus the measured view.
    assert_eq!(old_view, 5238);
    assert_eq!(new_view, 7286);
    assert_eq!(crate::v25::IssueRow::encoded_bound(&before), Some(5657));
    assert_eq!(crate::v25::IssueRow::encoded_bound(&after), Some(7705));
    assert_eq!(crate::v25::IssueRow::decoded_bound(&before), Some(5888));
    assert_eq!(crate::v25::IssueRow::decoded_bound(&after), Some(7936));
    for (name, limits, ceiling) in
        [("before", before, ISSUE_ROW_BEFORE_HEAP_CEILING), ("after", after, ISSUE_ROW_AFTER_HEAP_CEILING)]
    {
        let row = full_issue_row(&limits);
        let encoded = row.encode(&limits).expect("measured room");
        assert_eq!(Some(skein_lib::len_u64(encoded.len())), crate::v25::IssueRow::encoded_bound(&limits));
        let meter = skein_world::domain::heap::Meter::new();
        meter.start();
        let decoded =
            crate::v25::IssueRow::decode(&limits, &mut skein_lib::Reader::new(&encoded)).expect("full issue row");
        let peak = meter.end().peak();
        assert!(peak <= ceiling, "{name}: {peak} bytes exceeds {ceiling}");
        assert_eq!(decoded, row);
    }
    assert_eq!(crate::v25::Row::encoded_bound(&before), Some(u64::from(APPLICATION_ROW_BYTES)));
    assert_eq!(crate::v25::Row::encoded_bound(&after), Some(u64::from(APPLICATION_ROW_BYTES)));
}

fn full_issue_row(limits: &crate::v25::Limits) -> crate::v25::IssueRow {
    use crate::v25 as w;
    use skein_lib::{List, bytes};
    let key = w::MilestoneKey::Lifecycle(w::Lifecycle { task: u64::MAX, position: u64::MAX });
    let mut projected = List::with_capacity(limits.projected_milestones);
    for _ in 0..limits.projected_milestones {
        projected.push(key.clone()).expect("milestone room");
    }
    let state = w::Projected {
        opened: true,
        digest: Some([u8::MAX; 32]),
        last_body: Some(u64::MAX),
        body_revision: u64::MAX,
        milestones: projected,
        closed: true,
    };
    let mut plan = List::with_capacity(limits.goal_view_plan);
    for _ in 0..limits.goal_view_plan {
        plan.push(w::PlanItem {
            text: bytes::zeroed(usize::try_from(limits.plan_item_text).expect("u32 length")),
            phase: w::Phase::Done,
        })
        .expect("plan room");
    }
    let mut milestones = List::with_capacity(limits.goal_view_milestones);
    for _ in 0..limits.goal_view_milestones {
        milestones
            .push(w::Milestone {
                key: key.clone(),
                text: bytes::zeroed(usize::try_from(limits.milestone_text).expect("u32 length")),
            })
            .expect("milestone room");
    }
    let desired = w::GoalView {
        phase: w::Phase::Done,
        goal: u64::MAX,
        repository: u64::MAX,
        title: bytes::zeroed(usize::try_from(limits.goal_view_title).expect("u32 length")),
        goal_text: bytes::zeroed(usize::try_from(limits.goal_view_goal_text).expect("u32 length")),
        plan,
        milestones,
        finished: Some(bytes::zeroed(usize::try_from(limits.goal_view_finished_some).expect("u32 length"))),
    };
    w::IssueRow {
        goal: u64::MAX,
        repository: w::Repository { forge: u16::MAX, repository: u32::MAX },
        state: state.clone(),
        number: Some(u64::MAX),
        pending: Some(u64::MAX),
        before: Some(state),
        failed: true,
        desired: Some(desired),
    }
}

#[test]
fn largest_forge_record_fits_the_application_ceiling() {
    use crate::v25 as w;
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).expect("fixture bounds");
    let limits = bounds.limits();
    let bytes = |length| skein_lib::bytes::zeroed(usize::try_from(length).expect("field length"));
    let row = forge::Stored::Forge(forge::ForgeRecord {
        person: Some(forge::Link { user: u64::MAX, person: u64::MAX }),
        git_program: Some(bytes(limits.forge_git_program_some)),
        link_client: Some(Box::new([b'~'; 255])),
        number: u16::MAX,
        kind: forge::Kind::GitHub,
        mode: forge::Mode::Fake,
        state: forge::ForgeState::Ended { secrets_erased: true, box_removed: true },
        place: forge::Place {
            api: forge::Address {
                host: bytes(limits.address_host),
                port: u16::MAX,
                tls: Some(bytes(limits.address_tls_some)),
            },
            git: bytes(limits.place_git),
            web: Some(bytes(limits.place_web_some)),
        },
        read_only: true,
        bot: forge::Bot {
            login: bytes(limits.bot_login),
            name: bytes(limits.bot_name),
            email: bytes(limits.bot_email),
        },
        asked: true,
        first: Some(forge::FirstIntent::Copies {
            addresses: super::records::full_copy_addresses(
                limits.copy_intent_addresses,
                limits.copy_intent_addresses_item,
            ),
        }),
    });
    let encoded = records::encode(&row);
    let forge_bound = w::Forge::encoded_bound(limits).expect("forge bound");
    assert_eq!(skein_lib::len_u64(encoded.len()), forge_bound + 3);
    assert!(forge_bound + 3 <= w::Row::encoded_bound(limits).expect("application bound"));
    assert_eq!(records::decode(&encoded, &bounds), Ok(row.clone()));
    let mut payload = 0_u64;
    for length in [
        limits.address_host,
        limits.address_tls_some,
        limits.forge_git_program_some,
        limits.forge_link_client_some,
        limits.place_git,
        limits.place_web_some,
        limits.bot_login,
        limits.bot_name,
        limits.bot_email,
    ] {
        payload += u64::from(length);
    }
    // The copy list owns one Box slot and the address's bytes per entry.
    payload += u64::from(limits.copy_intent_addresses)
        * (u64::try_from(size_of::<Box<[u8]>>()).unwrap() + u64::from(limits.copy_intent_addresses_item));
    assert_eq!(forge::stored_bytes(&row), Some(payload));
}

#[test]
fn a_full_finding_reaches_its_bound_without_growing_the_application_row() {
    let holding = forge::FindingHolding {
        holder: Some(u64::MAX),
        generation: u64::MAX,
        since: skein_lib::Wall::EPOCH,
        state: forge::HoldingState::Deferred {
            until: forge::findings::DeferUntil::At { at: skein_lib::Wall::from_nanos(u64::MAX) },
            words: Box::new([b'w'; 200]),
        },
        due: None,
        raised: false,
        heard: Some(forge::findings::FindingHeard { attempt: u32::MAX, at: skein_lib::Wall::EPOCH }),
    };
    let row = forge::Stored::Finding(forge::Finding {
        escalation: Some(u64::MAX),
        holding: Some(holding),
        ..super::finding_proof::with_full_proof(fixtures::finding())
    });
    let meter = skein_world::domain::heap::Meter::new();
    meter.start();
    let cloned = row.clone();
    let held = meter.end().held();
    assert_eq!(
        forge::stored_bytes(&cloned),
        Some(held),
        "blame, move words, repair ids, deferral words and proof payloads are owned bytes"
    );
    let encoded = records::encode(&row);
    let limits = records::limits(&fixtures::LIMITS).unwrap();
    let bound = crate::v25::Finding::encoded_bound(&limits).unwrap();
    // The full deferred state has no due instant (one u64 smaller than the wire bound).
    assert_eq!(encoded.len() + 8, usize::try_from(bound).unwrap() + 3, "Row version and Value tag frame the finding");
    assert!(bound < u64::from(APPLICATION_ROW_BYTES));
    let full = crate::v25::Row::decode(&limits, &mut skein_lib::Reader::new(&encoded)).unwrap();
    let crate::v25::Value::Finding(finding) = full.value else { panic!("finding value") };
    let mut parts = finding;
    parts.body = Box::new([b'b'; 4097]);
    parts.encode(&crate::v25::CEILINGS).unwrap_err();
}
