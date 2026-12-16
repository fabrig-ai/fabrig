//! Read conversion from dev's kept text (temper/docs/design/protocol/floor.md, 6).
#![expect(clippy::disallowed_macros, reason = "ordinary Rust deployed-layout fixtures")]
use super::fixtures;
use crate::{keys, records};
use jig_protocol_store::JobRow;
use skein_codec::{
    layout::{Mode, Plan, Workspace},
    schema::{self, Schema, Shape},
    value::Value,
};
use skein_lib::{Buffer, Wall};
use temper_engine_domain_forge_vocabulary as d;

pub(super) const DEV: &str = include_str!("fixtures/dev-store-v25.schema");
pub(super) const DEV_050B8FE3D20E: &str = include_str!("fixtures/dev-050b8fe3d20e-store-v25.schema");

/// Encode with the binary's codec, then drop only what dev's text does not hold.
pub(super) struct Dev {
    binary: Schema,
    old: Schema,
    work: Workspace,
    out: Buffer,
}
impl Dev {
    pub(super) fn new() -> Self {
        Self::with_layout(DEV)
    }
    pub(super) fn with_layout(old: &str) -> Self {
        Self {
            binary: schema::parse(fixtures::layouts::BINARY.as_bytes()).unwrap(),
            old: schema::parse(old.as_bytes()).unwrap(),
            work: Workspace::new(),
            out: Buffer::with_capacity(1_048_576),
        }
    }
    pub(super) fn row(&mut self, stored: &d::Stored, variant: &str) -> JobRow {
        self.row_in(Mode::Read, stored, variant)
    }
    pub(super) fn row_in(&mut self, mode: Mode, stored: &d::Stored, variant: &str) -> JobRow {
        let old_root = self.old.root(b"Row", Some(variant.as_bytes())).unwrap();
        let binary_root = self.binary.root(b"Row", Some(variant.as_bytes())).unwrap();
        let plan = Plan::between(mode, &self.binary, binary_root, &[], &self.old, old_root, &[])
            .expect("the binary writes dev's layout directly");
        assert!(self.work.fit(&plan));
        plan.convert(&records::encode(stored), &mut self.out, &mut self.work).unwrap();
        let value: Box<[u8]> = self.out.as_slice().into();
        let mut generic = Value::with_room(100_000);
        let node = generic.decode(&self.old, old_root.decl, value.clone()).expect("bytes are a Row at dev's root");
        let Shape::Record { first, count: 1, .. } = self.old.declaration(old_root.decl).shape else {
            panic!("Row holds the value enumeration")
        };
        let enumeration = generic.field(node, first).unwrap();
        assert_eq!(Some(generic.tag(enumeration).unwrap()), old_root.variant, "dev's Row has the requested variant");
        JobRow { key: keys::encode(&d::stored_key(stored), u32::MAX).unwrap(), value }
    }
    pub(super) fn read(&mut self, row: &JobRow, variant: &str) -> d::Stored {
        let old_root = self.old.root(b"Row", Some(variant.as_bytes())).unwrap();
        let binary_root = self.binary.root(b"Row", Some(variant.as_bytes())).unwrap();
        let plan = Plan::derive(&self.old, old_root, &[], &self.binary, binary_root, &[])
            .expect("the registry derives dev's layout to the binary's");
        assert!(self.work.fit(&plan));
        plan.convert(&row.value, &mut self.out, &mut self.work).unwrap();
        let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
        records::decode(self.out.as_slice(), &bounds).unwrap()
    }
}

#[test]
fn a_deployed_repository_has_no_train_refusals() {
    let mut dev = Dev::new();
    let repository = fixtures::adopted(d::Protection::Absent);
    let old = dev.row(&repository, "repository");
    let d::Stored::Repository(restored) = dev.read(&old, "repository") else { panic!("repository") };
    assert!(restored.refusals.is_empty());
    assert_eq!(d::Stored::Repository(restored), repository);
}

#[test]
fn dev_project_landing_drops_commands_and_check_timeout() {
    use d::settings::{SettingSlot, Value};

    const SIZE: u32 = 123;
    let expected = setting(4, 5, SettingSlot::Default, Value::Landing, SIZE);
    // Encode the Row at DEV's layout, including fields the current encoder cannot write.
    let fields: &[&[u8]] = &[
        &[0, 25, 25], // version 25, Value.setting
        &4_u32.to_be_bytes(),
        &5_u32.to_be_bytes(),
        &1_u32.to_be_bytes(),
        &[0, 0, 13], // default slot, set edit, SettingValue.project_landing
        &[1],        // turn
        &7_u16.to_be_bytes(),
        &[1, 0], // squash main, merge other
        b"\x01\x00\x00\x00\x0d.temper/merge",
        b"\x01\x00\x00\x00\x0d.temper/close",
        &[5], // landing attempts
        &[1], // check_timeout_ms present
        &900_000_u64.to_be_bytes(),
        &[3], // gate retries
        &120_000_u64.to_be_bytes(),
        &[4], // tier retries
        &3_600_000_u64.to_be_bytes(),
        &SIZE.to_be_bytes(),
    ];
    let mut value = Buffer::with_capacity(128);
    for field in fields {
        value.put(field).unwrap();
    }
    let row =
        JobRow { key: keys::encode(&d::stored_key(&expected), u32::MAX).unwrap(), value: value.as_slice().into() };
    assert_eq!(Dev::new().read(&row, "setting"), expected);
}

pub(super) fn landing_log() -> (d::Stored, d::Stored) {
    let log = d::LandingLog {
        attempts: Box::new([]),
        recent_main: None,
        repository: fixtures::REPO,
        landings: Box::new([d::LoggedLanding {
            checks: None,
            commit: [7; 32],
            branch: b"main".as_slice().into(),
            at: Wall::from_nanos(123),
            changes: Box::new([d::LoggedChange {
                work: None,
                fixes: Box::new([7, 12]),
                signed: Box::new([d::SignOff { person: 7, head: [8; 32], at: Wall::from_nanos(122) }]),
                task: 51,
                pull: Some(101),
                title: b"member".as_slice().into(),
                goal: Some(42),
                milestone: Some(40),
                person: Some(7),
                goal_title: Some(b"Goal".as_slice().into()),
                draft: Some(b"temper/docs/design/draft/after-landing-repairs.md".as_slice().into()),
            }]),
            tiers: Box::new([
                d::LoggedTier {
                    tier: b"focused".as_slice().into(),
                    verdict: d::LoggedVerdict::Red {
                        run: 7,
                        whole: None,
                        failing: Some(1),
                        tests: Box::new([b"suite::a".as_slice().into()]),
                        many: None,
                    },
                },
                d::LoggedTier {
                    tier: b"fuzzy".as_slice().into(),
                    verdict: d::LoggedVerdict::Cleared { run: 6, whole: None },
                },
            ]),
        }]),
    };
    let mut expected = log.clone();
    for landing in &mut expected.landings {
        landing.tiers = Box::new([]);
        for member in &mut landing.changes {
            member.fixes = Box::new([]);
            member.goal = None;
            member.milestone = None;
            member.person = None;
            member.goal_title = None;
            member.draft = None;
        }
    }
    (d::Stored::LandingLog(log), d::Stored::LandingLog(expected))
}

pub(super) fn change_cold() -> (d::Stored, d::Stored) {
    let (mut cold, _) = fixtures::change_row(temper_engine_domain_forge_change::State::Ended).split();
    cold.goal = Some(42);
    cold.milestone = Some(40);
    cold.person = Some(7);
    cold.goal_title = Some(b"Goal".as_slice().into());
    cold.draft = Some(b"temper/docs/design/draft/after-landing-repairs.md".as_slice().into());
    let mut expected = cold.clone();
    expected.person = None;
    expected.goal_title = None;
    expected.draft = None;
    (d::Stored::ChangeCold(Box::new(cold)), d::Stored::ChangeCold(Box::new(expected)))
}

pub(super) fn finding() -> (d::Stored, d::Stored) {
    let finding = d::Finding {
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
        escalation: None,
        holding: None,
        project: 1,
        number: 7,
        kind: d::FindingKind::Red,
        severity: d::Severity::High,
        area: Some(b"store".as_slice().into()),
        state: d::FindingState::Routed,
        title: b"A red finding".as_slice().into(),
        body: b"The failing test's report".as_slice().into(),
        filer: d::Filer::Task(51),
        at: Wall::from_nanos(123),
        why: Some(b"Assigned".as_slice().into()),
        hander: Some(d::Filer::Party(7)),
        goal: Some(42),
        reason: Some(b"A repair is running".as_slice().into()),
        signature: Some(d::FindingSignature {
            repository: fixtures::REPO,
            source: b"focused".as_slice().into(),
            ids: Box::new([b"suite::a".as_slice().into()]),
            first: b"suite::a".as_slice().into(),
            many: true,
        }),
        seen: Some(2),
        blame: Some(d::FindingBlame {
            strength: d::BlameStrength::Owned,
            landings: Box::new([d::BlamedLanding {
                members: Box::new([]),
                commit: [7; 32],
                goals: Box::new([d::BlamedGoal { goal: 42, milestone: Some(40), person: Some(7) }]),
            }]),
            moved: None,
        }),
        cleared: Some(d::FindingCleared { run: 8, at: Wall::from_nanos(124) }),
        repair: None,
    };
    let mut expected = finding.clone();
    expected.blame = None;
    expected.cleared = None;
    expected.signature.as_mut().unwrap().many = false;
    (d::Stored::Finding(finding), d::Stored::Finding(expected))
}

pub(super) fn tier() -> (d::Stored, d::Stored) {
    let mut tier = fixtures::tier_row();
    let (d::Stored::Finding(finding), _) = finding() else { panic!("finding fixture") };
    tier.waiting = Box::new([d::VerdictFiling {
        project: finding.project,
        kind: finding.kind,
        severity: finding.severity,
        title: finding.title,
        body: finding.body,
        signature: d::FindingSignature { many: false, ..finding.signature.unwrap() },
        blame: finding.blame,
        follow: Some(7),
    }]);
    tier.unkept = 12;
    let mut expected = tier.clone();
    expected.waiting = Box::new([]);
    expected.unkept = 0;
    (d::Stored::Tier(tier), d::Stored::Tier(expected))
}

fn converts(variant: &str, (stored, expected): (d::Stored, d::Stored)) {
    let mut dev = Dev::new();
    let row = dev.row(&stored, variant);
    assert_eq!(dev.read(&row, variant), expected, "{variant} defaults additions and preserves every other field");
}
#[test]
fn dev_dismissals_read_unchanged_by_the_derived_plan() {
    let mut dev = Dev::new();
    let old = dev.old.root(b"Row", Some(b"dismissed")).unwrap();
    let current = dev.binary.root(b"Row", Some(b"dismissed")).unwrap();
    assert_ne!(dev.old.layout(old, &[]).unwrap().digest(), dev.binary.layout(current, &[]).unwrap().digest());
    let kept = jig_protocol_store::JobLayout {
        root: "Row".into(),
        variant: Some("dismissed".into()),
        text: DEV.as_bytes().into(),
        held: Box::new([]),
        mode: Mode::Read,
    };
    let sets = jig_protocol_store::OwnerSets { sets: &[crate::OWNER_SET] };
    assert_eq!(
        jig_protocol_store::HeldLayouts::new(&sets).judge("temper-store", 29, &kept),
        Ok(jig_protocol_store::HeldLayout::Planned)
    );
    for what in [
        d::PersonFact::ToBegin { project: 3 },
        d::PersonFact::GoalFrom { project: 3, chat: 7, goal: 9, at: 11 },
        d::PersonFact::KeepAsking { project: 3, subject: temper_protocol_reaches::Subject::Set(2), at: 13 },
    ] {
        let expected = d::Stored::Dismissed { party: 5, what };
        let row = dev.row(&expected, "dismissed");
        assert_eq!(dev.read(&row, "dismissed"), expected);
    }
}

#[test]
fn dev_landing_members_default_goal_facts_fixes_and_tiers() {
    converts("landing_log", landing_log());
}
#[test]
fn dev_cold_changes_default_person_goal_title_and_draft() {
    converts("change_cold", change_cold());
}
#[test]
fn a_copy_wait_keeps_its_reason_and_defaults_for_dev() {
    use temper_engine_domain_forge_change::{Repair, State};

    const HOLDER: u64 = 8;
    const GATE: u64 = 7;
    const HEAD: [u8; 32] = [7; 32];
    let (_, mut hot) =
        fixtures::change_row(State::WaitingCopy { holder: HOLDER, head: HEAD, why: Repair::Gate(GATE) }).split();
    let stored = d::Stored::ChangeHot(Box::new(hot.clone()));
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(records::decode(&records::encode(&stored), &bounds).unwrap(), stored);
    let mut dev = Dev::with_layout(DEV_050B8FE3D20E);
    let row = dev.row(&stored, "change_hot");
    hot.change.state = State::WaitingCopy { holder: HOLDER, head: HEAD, why: Repair::Ci };
    assert_eq!(dev.read(&row, "change_hot"), d::Stored::ChangeHot(Box::new(hot)));
}

#[test]
fn a_change_hot_round_trips_its_cohort_mark_and_defaults_it_for_dev() {
    let (_, mut hot) =
        fixtures::change_row(temper_engine_domain_forge_change::State::Gating { head: [7; 32], asked: Box::new([]) })
            .split();
    hot.settling = true;
    let stored = d::Stored::ChangeHot(Box::new(hot.clone()));
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(records::decode(&records::encode(&stored), &bounds).unwrap(), stored);
    hot.settling = false;
    converts("change_hot", (stored, d::Stored::ChangeHot(Box::new(hot))));
}

#[test]
fn a_change_hot_keeps_its_read_behind_wait_and_defaults_it_for_dev() {
    let (_, mut hot) =
        fixtures::change_row(temper_engine_domain_forge_change::State::Checking { head: [7; 32] }).split();
    hot.behind_wait = Some(d::BehindWait {
        since: Wall::from_nanos(1_000_000_000),
        until: Wall::from_nanos(21_000_000_000),
        evidence: d::ReadBehind { read: d::BehindRead::Branch, expected: Some([7; 32]), found: Some([6; 32]) },
    });
    let stored = d::Stored::ChangeHot(Box::new(hot.clone()));
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(records::decode(&records::encode(&stored), &bounds).unwrap(), stored);
    hot.behind_wait = None;
    converts("change_hot", (stored, d::Stored::ChangeHot(Box::new(hot))));
}

#[test]
fn a_copy_keeps_its_turn_start_and_defaults_it_for_an_older_layout() {
    let repository = d::tag(fixtures::REPO.forge, fixtures::REPO.repository);
    let mut copy = d::CopyRecord::new(8, repository, [1; 32]);
    copy.copy_head = [3; 32];
    copy.turn_from = Some([2; 32]);
    let stored = d::Stored::Copy(Box::new(copy.clone()));
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(records::decode(&records::encode(&stored), &bounds).unwrap(), stored);
    // DEV predates the copy family. Derive the previous copy layout without the new member.
    let previous = fixtures::layouts::BINARY.replace(" turn_from: option fixed 32 = none", "");
    let mut before = Dev::with_layout(&previous);
    let row = before.row(&stored, "copy");
    copy.turn_from = None;
    assert_eq!(before.read(&row, "copy"), d::Stored::Copy(Box::new(copy)));
}

#[test]
fn a_pending_offer_write_keeps_its_number_and_defaults_to_none_in_the_previous_layout() {
    use d::writes::{Operation, Sender, WriteState, Writes, Written};
    let mut row = Writes {
        name: fixtures::named_branch(),
        head: Some([1; 32]),
        next: 2,
        entries: Box::new([Written {
            delivery: None,
            order: 1,
            operation: Operation::Push { before: Some([1; 32]), after: [2; 32] },
            sender: Sender::Attempt { task: 7, attempt: 9 },
            state: WriteState::Admitted,
            copy: Some(Box::new(d::CopyWrite::Offer {
                base: [1; 32],
                facts: d::OfferFacts {
                    wake: true,
                    title: b"Checked title".as_slice().into(),
                    body: b"Checked body".as_slice().into(),
                    finish: d::FinishHook::Same,
                    way: None,
                    hook: None,
                },
                repairs: None,
                exit: None,
                number: Some(5),
            })),
        }]),
    };
    let stored = d::Stored::Writes(row.clone());
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    assert_eq!(records::decode(&records::encode(&stored), &bounds).unwrap(), stored);
    let previous = fixtures::layouts::BINARY
        .replace("exit: option OfferExit = none number: option u32 = none", "exit: option OfferExit = none")
        .replace(" wake: bool = false", "");
    let mut before = Dev::with_layout(&previous);
    let old = before.row(&stored, "writes");
    let Some(d::CopyWrite::Offer { number, facts, .. }) = row.entries.first_mut().unwrap().copy.as_deref_mut() else {
        panic!("the pending offer");
    };
    *number = None;
    facts.wake = false;
    assert_eq!(before.read(&old, "writes"), d::Stored::Writes(row));
}

#[test]
fn dev_findings_default_blame_clearing_and_many() {
    converts("finding", finding());
}
#[test]
fn dev_tiers_default_waiting_and_unkept() {
    converts("tier", tier());
}

fn setting(kind: u32, scope: u32, slot: d::settings::SettingSlot, value: d::settings::Value, size: u32) -> d::Stored {
    use d::settings::{Edit, SettingKey, SettingRow, SizedValue};

    d::Stored::Setting(SettingRow {
        key: SettingKey { kind, scope, number: 1, slot },
        edit: Edit::Set(SizedValue { size, value }),
    })
}

fn with_payload(dev: &mut Dev, stored: &d::Stored, defaults: &[u8], payload: &[u8]) -> JobRow {
    use skein_lib::bytes::concat;

    let d::Stored::Setting(row) = stored else { panic!("a setting row") };
    let d::settings::Edit::Set(value) = &row.edit else { panic!("a set edit") };
    let size = value.size.to_be_bytes();
    let mut old = dev.row_in(Mode::Keep, stored, "setting");
    // The size follows the payload of the selected SettingValue variant.
    let before_payload = old.value.len().checked_sub(defaults.len().checked_add(size.len()).unwrap()).unwrap();
    let (prefix, tail) = old.value.split_at_checked(before_payload).unwrap();
    assert_eq!(tail, concat(&[defaults, &size]).as_ref());
    old.value = concat(&[prefix, payload, &size]);
    old
}

#[test]
fn dev_project_ways_and_words_read_as_empty_settings() {
    use d::settings::{SettingSlot, Value};

    let mut dev = Dev::new();
    for (kind, value, defaults, old_value) in [
        (7, Value::Ways, b"\x00\x00\x00\x00\x00\x00\x00".as_slice(), b"\x01\x01\x01\x00\x00\x00\x2a".as_slice()),
        (
            10,
            Value::ProjectWords,
            b"\x00\x00\x00\x00\x00\x00\x00\x00".as_slice(),
            b"\x00\x00\x00\x04Head\x00\x00\x00\x04Lede".as_slice(),
        ),
    ] {
        let size = u32::try_from(old_value.len()).unwrap();
        let stored = setting(kind, 5, SettingSlot::Change, value, size);
        let old = with_payload(&mut dev, &stored, defaults, old_value);
        assert_eq!(dev.read(&old, "setting"), stored);
    }
}

#[test]
fn running_dev_project_settings_read_empty_but_keep_the_rule() {
    let mut dev = Dev::with_layout(DEV_050B8FE3D20E);
    for (row, expected) in running_dev_settings(&mut dev) {
        assert_eq!(dev.read(&row, "setting"), expected);
    }
}

pub(super) fn running_dev_settings(dev: &mut Dev) -> Box<[(JobRow, d::Stored)]> {
    use d::settings::{SettingSlot, Value};

    const PROJECT: u32 = 5;
    const RETIRED_ROUTE_PROJECT: u32 = 6;
    const HELD_RULE_BYTES: u32 = 123;
    let defaults = landing_payload(false, &[]);
    let landing = landing_payload(true, &[]);
    let gates = gates_payload();
    // Two slots, each with a rule, landing, gates and two questions rows.
    let mut rows = skein_lib::List::with_capacity(10);
    for slot in [SettingSlot::Change, SettingSlot::Default] {
        let mut rule = super::settings::rule();
        rule.sets = Box::new([6, 1]);
        let scope = if slot == SettingSlot::Default { 0 } else { PROJECT };
        // Include the complete LandingRule at both the former stock and project scopes.
        let stored = setting(2, scope, slot, Value::Rule(rule), HELD_RULE_BYTES);
        rows.push((dev.row_in(Mode::Keep, &stored, "setting"), stored)).unwrap();
        for (kind, scope, value, defaults, payload) in [
            (4, PROJECT, Value::Landing, defaults.as_ref(), landing.as_ref()),
            (5, PROJECT, Value::Gates, [0; 4].as_slice(), gates.as_ref()),
            (6, PROJECT, Value::Questions, [0].as_slice(), [2].as_slice()), // up
            (6, RETIRED_ROUTE_PROJECT, Value::Questions, [0].as_slice(), [1].as_slice()), // retired
        ] {
            let size = u32::try_from(payload.len()).unwrap();
            let stored = setting(kind, scope, slot, value, size);
            let row = with_payload(dev, &stored, defaults, payload);
            rows.push((row, stored)).unwrap();
        }
    }
    rows.into_boxed()
}

fn landing_payload(deployed: bool, repair_goal: &[u8]) -> Box<[u8]> {
    use skein_lib::bytes::concat;

    // The deployed field order. Only the policy differs from stock.
    let (by, batch, wait, repairs, flakes, sign_off) = if deployed {
        (1, 4_u16, 1, concat(&[&[1, 2, 2], &86_400_000_u64.to_be_bytes(), repair_goal]), &[1, 0][..], 0)
    } else {
        (0, 1_u16, 0, Box::from([0].as_slice()), &[0][..], 1)
    };
    concat(&[
        &[by],
        &batch.to_be_bytes(),
        &[0, 1, 3, 2], // merge main, squash other, 3 landing attempts, 2 gate retries
        &3_600_000_u64.to_be_bytes(),
        &[2], // tier retries
        &7_200_000_u64.to_be_bytes(),
        &[wait],
        &repairs,
        flakes,
        &3_600_u32.to_be_bytes(),
        &[sign_off],
        &259_200_u32.to_be_bytes(),
        &16_u16.to_be_bytes(),
    ])
}

fn gates_payload() -> Box<[u8]> {
    use crate::v25 as w;
    use skein_codec::Record as _;
    use skein_lib::{List, bytes::concat};

    fn piece(bytes: &[u8]) -> Box<[u8]> {
        concat(&[&u32::try_from(bytes.len()).unwrap().to_be_bytes(), bytes])
    }

    let gate = w::SettingsGate {
        name: Box::from(b"focused".as_slice()),
        workflow: Box::from(b"test.yml".as_slice()),
        ignored: List::from_boxed(Box::new([Box::from(b"docs".as_slice())])),
        blocking: true,
        base: false,
        report: None,
    };
    let tier = w::SettingsTier {
        name: Box::from(b"nightly".as_slice()),
        workflow: Box::from(b"nightly.yml".as_slice()),
        ignored: List::with_capacity(0),
        artifact: Box::from(b"results".as_slice()),
        format: w::SettingsReportFormat::Junit,
        follows: w::SettingsFollows::Landing,
        span_ms: 3_600_000,
        description: Box::from(b"Nightly checks".as_slice()),
    };
    let repository = w::RepositoryGates {
        forge: fixtures::REPO.forge,
        repository: fixtures::REPO.repository,
        gates: piece(&gate.encode(&w::CEILINGS).unwrap()),
        tiers: piece(&tier.encode(&w::CEILINGS).unwrap()),
    };
    // The outer bytes field holds one length-framed repository.
    piece(&piece(&repository.encode(&w::CEILINGS).unwrap()))
}

#[test]
fn kind_four_reads_an_earlier_repair_goal_by_skipping_it() {
    use d::settings::{SettingSlot, Value};

    let previous = DEV_050B8FE3D20E.replace(
        "record RepairSettings { goals: u8 attempts: u8 deadline_ms: u64 }",
        concat!(
            "record NamedModel { model: bytes 4096 effort: option bytes 32 speed: option bytes 32 = none }\n",
            "record NamedLater { main: NamedModel subagents: list 64 NamedModel }\n",
            "record NamedLlm { account: option u32 main: NamedModel subagents: list 64 NamedModel later: option NamedLater }\n",
            "record RepairGoalSettings { charter: u32 llm: option NamedLlm priority: u32 budget: u64 }\n",
            "record RepairSettings { goals: u8 attempts: u8 deadline_ms: u64 goal: RepairGoalSettings }",
        ),
    );
    // Charter, no LLM, priority and budget.
    let goal =
        skein_lib::bytes::concat(&[&5_u32.to_be_bytes(), &[0], &42_u32.to_be_bytes(), &100_000_u64.to_be_bytes()]);
    let payload = landing_payload(true, &goal);
    let stored = setting(4, 5, SettingSlot::Change, Value::Landing, u32::try_from(payload.len()).unwrap());
    let mut dev = Dev::with_layout(&previous);
    let row = with_payload(&mut dev, &stored, &landing_payload(false, &[]), &payload);
    assert_eq!(dev.read(&row, "setting"), stored);
}

#[test]
fn a_deployed_home_revision_defaults_file_roles_to_empty() {
    let mut dev = Dev::with_layout(DEV_050B8FE3D20E);
    let mut row = d::DotTemperRevision {
        project: 7,
        number: 2,
        home: fixtures::REPO,
        commit: Some([1; 32]),
        method: true,
        delivery_hook: false,
        files: Box::new([]),
        observed: 9,
        refused: None,
        roles: Box::new([d::DotTemperRole { name: b"triager".as_slice().into(), task: 4, file: [3; 32] }]),
    };
    let old = dev.row(&d::Stored::DotTemperRevision(row.clone()), "dot_temper_revision");
    row.roles = Box::new([]);
    assert_eq!(dev.read(&old, "dot_temper_revision"), d::Stored::DotTemperRevision(row));
}
