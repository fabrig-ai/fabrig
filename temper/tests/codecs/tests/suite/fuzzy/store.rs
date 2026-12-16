//! Arbitrary and mutated durable rows and keys (protocol/store.md, section 6).
use super::super::values;
use skein_lib::Rng;
use temper_engine_domain_forge_vocabulary as forge;
use temper_protocol_store::{Bounds, keys, records};

use crate::fixture;
use crate::protection;
use fixture::LIMITS;

fn record(bytes: &[u8], bounds: &Bounds) {
    if let Ok(row) = records::decode(bytes, bounds) {
        let encoded = records::encode(&row);
        if encoded.as_ref() != bytes {
            // An empty stored landing reads as the default branch (protocol/store.md, 2).
            let forge::Stored::Repository(repository) = &row else { panic!("durable row: {row:?}") };
            assert_eq!(repository.landing, repository.settings.default_branch);
            let mut before_fill = repository.clone();
            before_fill.landing = Box::new([]);
            assert_eq!(records::encode(&forge::Stored::Repository(before_fill)).as_ref(), bytes, "only landing filled");
        }
        let decoded = records::decode(&encoded, bounds).expect("a reencoded row decodes");
        assert_eq!(decoded, row, "durable value");
        assert_eq!(records::encode(&decoded), encoded, "durable bytes reach a fixed point");
        let key = forge::stored_key(&row);
        let encoded = keys::encode(&key, u32::MAX).expect("a decoded row's key fits");
        assert_eq!(keys::decode(&encoded, &LIMITS), Some(key));
        assert_eq!(records::row(&encoded, bytes, bounds), Ok(row));
    }
}
fn key(bytes: &[u8]) {
    if let Some(key) = keys::decode(bytes, &LIMITS) {
        assert_eq!(keys::encode(&key, u32::MAX).expect("decoded key fits").as_ref(), bytes, "durable key");
    }
}
fn fixed_value(bytes: &[u8], bounds: &Bounds) {
    record(bytes, bounds);
    // Value's fixed-rule values hold each family; prepend Row's version to reach its decoder.
    let mut versioned =
        u16::try_from(temper_protocol_store::STORE_VERSION).expect("store version").to_be_bytes().to_vec();
    versioned.extend_from_slice(bytes);
    record(&versioned, bounds);
}
/// A drawn row, its key, and one mutation of each.
fn row_and_key(
    mutations: &mut temper_codecs_world::MutationBatch,
    row: &forge::Stored,
    rng: &mut Rng,
    bounds: &Bounds,
) {
    let bytes = records::encode(row);
    assert_eq!(records::decode(&bytes, bounds), Ok(row.clone()), "drawn row");
    record(&bytes, bounds);
    mutations.judge(temper_codecs_world::mutated(rng, &bytes), |bytes| record(&bytes, bounds));
    let bytes = keys::encode(&forge::stored_key(row), u32::MAX).expect("drawn key");
    key(&bytes);
    mutations.judge(temper_codecs_world::mutated(rng, &bytes), |bytes| key(&bytes));
}
fn making_row(rng: &mut Rng) -> forge::Stored {
    forge::Stored::Making(forge::RepositoryMaking {
        key: forge::MakingKey {
            forge: u16::try_from(rng.below(65_536)).expect("u16"),
            org: temper_codecs_world::drawn(rng, LIMITS.name_bytes).into_boxed_slice(),
            name: temper_codecs_world::drawn(rng, LIMITS.name_bytes).into_boxed_slice(),
        },
        from: forge::MakeFrom::Copy { address: temper_codecs_world::drawn(rng, 512).into_boxed_slice() },
        into: Some(forge::MakeInto { project: 1, home: true, host: Box::from(b"forge.invalid".as_slice()) }),
        asked: skein_lib::Wall::from_nanos(rng.next_u64()),
        copying: rng.below(2) == 0,
        state: forge::MakingState::Failed(forge::MakingFailed {
            step: forge::MakeStep::Repository,
            reason: forge::MakeFailure::Refused { status: 409 },
            words: temper_codecs_world::drawn(rng, 256).into_boxed_slice(),
        }),
    })
}
fn person_fact(rng: &mut Rng) -> forge::PersonFact {
    let kind = rng.below(4);
    let project = u32::try_from(rng.below(4_294_967_296)).expect("u32");
    if kind == 0 {
        let subject = if rng.below(2) == 0 {
            temper_protocol_reaches::Subject::Set(u8::try_from(rng.below(256)).expect("u8"))
        } else {
            temper_protocol_reaches::Subject::Kind(
                temper_protocol_reaches::Kind::ALL[usize::try_from(
                    rng.below(u64::try_from(temper_protocol_reaches::Kind::ALL.len()).expect("kind count")),
                )
                .expect("kind index")],
            )
        };
        forge::PersonFact::KeepAsking { project, subject, at: rng.next_u64() }
    } else if kind == 1 {
        forge::PersonFact::ToBegin { project }
    } else if kind == 2 {
        forge::PersonFact::GoalFrom { project, chat: rng.next_u64(), goal: rng.next_u64(), at: rng.next_u64() }
    } else {
        forge::PersonFact::Ways { project }
    }
}
#[test]
#[expect(clippy::too_many_lines, reason = "one seed sweeps the durable families and their keys")]
fn store_decoders_never_panic_and_reencode_the_same() {
    let bounds = temper_protocol_store::bounds(&LIMITS, LIMITS.client.op_bytes).expect("fixture limits fit");
    let mut rng = Rng::new(0x7e3d_0405);
    let fixed_values = values::store();
    let mut mutations = temper_codecs_world::MutationBatch::default();
    for _ in 0..2_000 {
        let address = format!("member{}@example.com", rng.next_u64()).into_bytes().into_boxed_slice();
        let binding =
            forge::Stored::Binding { address, subject: temper_codecs_world::drawn(&mut rng, 255).into_boxed_slice() };
        row_and_key(&mut mutations, &binding, &mut rng, &bounds);
        let device = forge::Stored::Device(forge::Device {
            party: rng.next_u64(),
            number: u32::try_from(rng.below(4_294_967_296)).expect("u32"),
            endpoint: vec![b'e'; usize::try_from(rng.below(1024)).unwrap() + 1].into_boxed_slice(),
            p256dh: [4; 65],
            auth: [7; 16],
            label: vec![b'l'; usize::try_from(rng.below(60)).unwrap() + 1].into_boxed_slice(),
            at: skein_lib::Wall::from_nanos(rng.next_u64()),
        });
        row_and_key(&mut mutations, &device, &mut rng, &bounds);
        finding_rows(&mut mutations, &mut rng, &bounds);
        let making = making_row(&mut rng);
        row_and_key(&mut mutations, &making, &mut rng, &bounds);
        let dismissed = forge::Stored::Dismissed { party: rng.next_u64(), what: person_fact(&mut rng) };
        row_and_key(&mut mutations, &dismissed, &mut rng, &bounds);
        record(&temper_codecs_world::drawn(&mut rng, 512), &bounds);
        key(&temper_codecs_world::drawn(&mut rng, 512));
        forge_rows(&mut mutations, &mut rng, &bounds);
        let writer = forge::Stored::Writer(skein_forge_client::Writer {
            forge: u16::try_from(rng.below(65_536)).expect("u16"),
            author: rng.next_u64().max(1),
        });
        row_and_key(&mut mutations, &writer, &mut rng, &bounds);
    }
    for owner in [
        forge::settings::AreaOwner::Task(u64::MAX),
        forge::settings::AreaOwner::Party(u64::MAX),
        forge::settings::AreaOwner::Role(u32::MAX),
        forge::settings::AreaOwner::Charter(u32::MAX),
        forge::settings::AreaOwner::CharterNamed(b"triager".as_slice().into()),
    ] {
        use forge::settings as s;
        for (kind, value) in [
            (
                14,
                s::Value::ProjectAreas(s::ProjectAreas {
                    areas: Box::new([s::Area {
                        name: b"tests".as_slice().into(),
                        words: b"C tests".as_slice().into(),
                        owner: owner.clone(),
                    }]),
                }),
            ),
            (15, s::Value::ProjectTriager(s::ProjectTriager { owner })),
        ] {
            row_and_key(
                &mut mutations,
                &forge::Stored::Setting(s::SettingRow {
                    key: s::SettingKey { kind, scope: 1, number: 1, slot: s::SettingSlot::Change },
                    edit: s::Edit::Set(s::SizedValue { value, size: 1 }),
                }),
                &mut rng,
                &bounds,
            );
        }
    }
    for _ in 0..128 {
        let flags = u8::try_from(rng.below(16)).expect("four flags");
        let bypass = match rng.below(3) {
            0 => skein_forge::api::Bypass::Never,
            1 => skein_forge::api::Bypass::PullsOnly,
            _ => skein_forge::api::Bypass::Always,
        };
        for row in protection::rows(protection::rule(flags, bypass)) {
            let bytes = records::encode(&row);
            assert_eq!(records::decode(&bytes, &bounds), Ok(row), "all protection facts survive");
            record(&bytes, &bounds);
            for _ in 0..8 {
                mutations.judge(temper_codecs_world::mutated(&mut rng, &bytes), |bytes| record(&bytes, &bounds));
            }
        }
    }
    // Every merge way is a fuzz seed, with both queue flags.
    for queued in [false, true] {
        for how in [
            skein_forge::api::MergeHow::Style,
            skein_forge::api::MergeHow::FastForwardOnly,
            skein_forge::api::MergeHow::Recorded { commit: [u8::try_from(rng.below(256)).expect("byte"); 32] },
        ] {
            let row = forge::Stored::Entry {
                entry: skein_forge_client::Entry {
                    number: 1,
                    task: 2,
                    repository: skein_forge::api::Repository { forge: 1, repository: 3 },
                    effect: skein_forge_client::Effect {
                        write: skein_forge::api::Write::Merge { number: 4, head: [5; 32], how },
                        condition: skein_forge_client::Condition::None,
                    },
                    start: None,
                    attempt: None,
                    failures: 0,
                    queued,
                },
                held: false,
            };
            row_and_key(&mut mutations, &row, &mut rng, &bounds);
            let bytes = records::encode(&row);
            for _ in 0..8 {
                mutations.judge(temper_codecs_world::mutated(&mut rng, &bytes), |bytes| record(&bytes, &bounds));
            }
        }
    }
    for answer in [
        forge::CallPayload::Effect {
            entry: 1,
            deadline: skein_lib::Wall::EPOCH,
            outcome: Some(skein_forge_client::Outcome::Queued),
        },
        forge::CallPayload::Read(Box::new(Ok(skein_forge::api::Answer::Queued))),
        forge::CallPayload::Decided { took: None, reach: None, feedback: None },
        forge::CallPayload::Decided {
            took: Some(Box::from(b"Small".as_slice())),
            reach: Some(temper_protocol_reaches::Reach {
                kind: temper_protocol_reaches::Kind::Wording,
                class: temper_protocol_reaches::Class::Decide,
                reason: temper_protocol_reaches::Reason::Kind,
                under: 0,
                sets: 0,
                matched: 0,
                dial: temper_protocol_reaches::Dial::AsSet,
                words: None,
            }),
            feedback: None,
        },
        forge::CallPayload::Read(Box::new(Err(skein_forge::api::Error::NotInstalled))),
    ] {
        let row =
            forge::Stored::Call { key: forge::NamedCall { task: 1, attempt: 2, completion: 3, position: 4 }, answer };
        let bytes = records::encode(&row);
        record(&bytes, &bounds);
        for _ in 0..8 {
            mutations.judge(temper_codecs_world::mutated(&mut rng, &bytes), |bytes| record(&bytes, &bounds));
        }
    }
    let row = forge::Stored::Application {
        token: 1,
        until: skein_lib::Wall::EPOCH,
        outcome: forge::ApplicationOutcome::ForgeRefused(forge::AdoptionRefusal::NotInstalled),
    };
    let bytes = records::encode(&row);
    record(&bytes, &bounds);
    for _ in 0..8 {
        mutations.judge(temper_codecs_world::mutated(&mut rng, &bytes), |bytes| record(&bytes, &bounds));
    }
    for value in fixed_values {
        let bytes = &value.bytes;
        fixed_value(bytes, &bounds);
        for _ in 0..8 {
            mutations.judge(temper_codecs_world::mutated(&mut rng, bytes), |bytes| fixed_value(&bytes, &bounds));
        }
    }
    for on in [false, true] {
        use forge::settings as s;
        let row = forge::Stored::Setting(s::SettingRow {
            key: s::SettingKey { kind: 23, scope: 1, number: 1, slot: s::SettingSlot::Change },
            edit: s::Edit::Set(s::SizedValue { value: s::Value::StatusAgent(s::StatusAgent { on }), size: 1 }),
        });
        row_and_key(&mut mutations, &row, &mut rng, &bounds);
    }
    mutations.finish();
}

fn forge_rows(mutations: &mut temper_codecs_world::MutationBatch, rng: &mut Rng, bounds: &Bounds) {
    status_rows(mutations, rng, bounds);
    dial_and_decided_rows(mutations, rng, bounds);
    draft_row(mutations, rng, bounds);
    setting_row(mutations, rng, bounds);
    let number = u16::try_from(rng.below(65_536)).expect("u16");
    let kind = if rng.below(2) == 0 { forge::Kind::Forgejo } else { forge::Kind::GitHub };
    let mode = match rng.below(4) {
        0 => forge::Mode::Connected,
        1 => forge::Mode::Managed,
        2 => forge::Mode::Owned,
        _ => forge::Mode::Fake,
    };
    let state = if rng.below(2) == 0 {
        forge::ForgeState::Kept
    } else {
        forge::ForgeState::Ended { secrets_erased: rng.below(2) == 0, box_removed: rng.below(2) == 0 }
    };
    let place = forge::Place {
        api: forge::Address {
            host: drawn_field(rng),
            port: u16::try_from(rng.below(65_536)).expect("u16"),
            tls: optional_field(rng),
        },
        git: drawn_field(rng),
        web: optional_field(rng),
    };
    let bot = forge::Bot { login: drawn_field(rng), name: drawn_field(rng), email: drawn_field(rng) };
    let first = match rng.below(4) {
        0 => None,
        1 => Some(forge::FirstIntent::Nothing),
        2 => Some(forge::FirstIntent::Copies { addresses: Box::new([drawn_field(rng), drawn_field(rng)]) }),
        _ => Some(forge::FirstIntent::Empty(forge::EmptyIntent {
            playground: rng.below(2) == 0,
            sample: false,
            org: drawn_field(rng),
            repository: drawn_field(rng),
            label: drawn_field(rng),
        })),
    };
    let row = forge::Stored::Forge(forge::ForgeRecord {
        person: if rng.below(2) == 0 {
            None
        } else {
            Some(forge::Link { user: rng.next_u64().max(1), person: rng.next_u64().max(1) })
        },
        git_program: if rng.below(2) == 0 { None } else { Some(drawn_field(rng)) },
        link_client: match rng.below(3) {
            0 => None,
            1 => Some(b"client-7".as_slice().into()),
            _ => Some(Box::new([b'!'; 255])),
        },
        number,
        kind,
        mode,
        state,
        place,
        read_only: rng.below(2) == 0,
        bot,
        asked: rng.below(2) == 0,
        first,
    });
    row_and_key(mutations, &row, rng, bounds);
    row_and_key(mutations, &forge::Stored::ForgeNumber { last: number }, rng, bounds);
    let state = match rng.below(5) {
        0 => forge::PlaygroundState::Starting,
        1 => forge::PlaygroundState::Running,
        2 => forge::PlaygroundState::Resetting(forge::ResetStep::Project),
        3 => forge::PlaygroundState::Resetting(forge::ResetStep::Forge),
        _ => forge::PlaygroundState::Resetting(forge::ResetStep::Account),
    };
    let row = forge::Stored::Playground(forge::Playground {
        state,
        forge: number,
        project: optional_number(rng),
        account: optional_number(rng),
    });
    row_and_key(mutations, &row, rng, bounds);
    tier_rows(mutations, rng, bounds);
    let link = forge::PersonLink {
        forge: number,
        person: rng.next_u64().max(1),
        user: rng.next_u64().max(1),
        at: rng.next_u64(),
    };
    row_and_key(mutations, &forge::Stored::PersonLink(link), rng, bounds);
}

#[expect(clippy::too_many_lines, reason = "one drawn tier row covers its policy, flight and independent hold")]
fn tier_rows(mutations: &mut temper_codecs_world::MutationBatch, rng: &mut Rng, bounds: &Bounds) {
    use temper_engine_domain_forge_tiers as p;
    let repository = skein_forge::api::Repository {
        forge: u16::try_from(rng.below(65_536)).expect("u16"),
        repository: u32::try_from(rng.below(4_294_967_296)).expect("u32"),
    };
    let failures = drawn_failures(rng);
    let blame = match rng.below(3) {
        0 => p::Blame::Cleared,
        1 => p::Blame::Owns(failures.clone()),
        _ => p::Blame::Suspect(failures.clone()),
    };
    let tests = Box::new([Box::from(b"a".as_slice()), Box::from(b"z".as_slice())]);
    let waiting: Box<[p::Group]> = match &failures {
        p::Failures::Tests(failing) if failing.len() == 2 && rng.below(2) == 0 => {
            Box::from([p::Group { low: 1, high: 1, tests: Box::new([1]) }])
        }
        p::Failures::Tests(_) | p::Failures::Many => Box::new([]),
    };
    let part = match rng.below(3) {
        0 => p::Part::Whole,
        1 => p::Part::Rerun { failed: tests.clone() },
        _ => p::Part::Probe {
            landing: 0,
            low: 0,
            high: 0,
            waiting,
            tests: if rng.below(2) == 0 { p::Selection::All } else { p::Selection::Tests(tests.clone()) },
            finding: p::Finding {
                failing: failures.clone(),
                flakes: tests,
                blamed: Box::new([blame.clone(), p::Blame::Cleared]),
            },
        },
    };
    let run = if rng.below(2) == 0 {
        None
    } else {
        Some(p::Run {
            checks: None,
            number: rng.next_u64(),
            tip: [3; 32],
            key: [4; 32],
            faults: u32::try_from(rng.below(4_294_967_296)).expect("u32"),
            landings: Box::new([
                p::Landing { commit: [1; 32], key: [2; 32] },
                p::Landing { commit: [3; 32], key: [4; 32] },
            ]),
            part,
        })
    };
    let mut tier = forge::TierRow {
        whole_run: None,
        whole: None,
        job_reading: None,
        job_observations: Box::new([]),
        many: None,
        posting: None,
        hold: None,
        waiting: Box::new([]),
        unkept: 0,
        observations: temper_codecs_world::drawn(rng, 512).into_boxed_slice(),
        requested: false,
        cancelled: false,
        purpose: None,
        pending: Box::new([]),
        baseline: None,
        branch: forge::TierBranch::Absent,
        probe: None,
        flight: None,
        held: None,
        result: None,
        received: false,
        goals: Box::new([forge::TierGoal {
            goal: 7,
            branch: Box::from(b"temper/1/g7".as_slice()),
            tip: Some([11; 32]),
            ran: Some([12; 32]),
            failing: failures.clone(),
            started: Some(skein_lib::Time::from_nanos(rng.next_u64())),
        }]),
        goal: Some(7),
        started: Some(skein_lib::Time::from_nanos(rng.next_u64())),
        repository,
        tier: Box::from(b"tier".as_slice()),
        task: if rng.below(2) == 0 { None } else { Some(rng.next_u64()) },
        record: p::Record {
            sequence: rng.next_u64(),
            last_run: Some(rng.next_u64()),
            judged: if rng.below(2) == 0 { None } else { Some(p::Judged { tip: [5; 32], key: [6; 32] }) },
            failing: failures.clone(),
            flakes: Box::new([p::Flake { test: Box::from(b"flake".as_slice()), count: 2 }]),
            run,
        },
    };
    let mut waiting = Vec::new();
    for _ in 0..rng.below(9) {
        let many = rng.below(2) == 0;
        waiting.push(forge::VerdictFiling {
            project: u32::try_from(rng.below(4_294_967_296)).expect("u32"),
            kind: forge::FindingKind::Red,
            severity: forge::Severity::High,
            title: b"Waiting red".as_slice().into(),
            body: temper_codecs_world::drawn(rng, 4096).into_boxed_slice(),
            signature: forge::FindingSignature {
                repository,
                source: b"tier".as_slice().into(),
                ids: if many { Box::new([]) } else { Box::new([b"test failing".as_slice().into()]) },
                first: temper_codecs_world::drawn(rng, 512).into_boxed_slice(),
                many,
            },
            blame: Some(forge::FindingBlame {
                moved: None,
                strength: match rng.below(3) {
                    0 => forge::BlameStrength::Owned,
                    1 => forge::BlameStrength::Suspected,
                    _ => forge::BlameStrength::Unblamed,
                },
                landings: Box::new([forge::BlamedLanding {
                    members: Box::new([]),
                    commit: [8; 32],
                    goals: Box::new([forge::BlamedGoal {
                        goal: rng.next_u64(),
                        milestone: Some(rng.next_u64()),
                        person: Some(rng.next_u64()),
                    }]),
                }]),
            }),
            follow: if rng.below(2) == 0 { None } else { Some(u32::try_from(rng.below(4_294_967_296)).expect("u32")) },
        });
    }
    tier.waiting = waiting.into_boxed_slice();
    tier.unkept = u32::try_from(rng.below(4_294_967_296)).expect("u32");
    if rng.below(2) == 0 {
        tier.hold = Some(forge::TierHold {
            party: rng.next_u64(),
            at: skein_lib::Wall::from_nanos(rng.next_u64()),
            reason: temper_codecs_world::drawn(rng, 1024).into_boxed_slice(),
        });
    }
    let row = forge::Stored::Tier(tier);
    row_and_key(mutations, &row, rng, bounds);
    verification_row(mutations, rng, bounds, repository, blame);
    let row = forge::Stored::Receipt {
        key: forge::ReceiptKey {
            project: 5,
            repository,
            check: forge::Check::Tier(Box::from(b"tier".as_slice())),
            key: [9; 32],
        },
        receipt: forge::Receipt {
            report: forge::ReceiptReport::Unset,
            base: None,
            jobs: Box::new([]),
            logs: Box::new([]),
            failures: if rng.below(2) == 0 { None } else { Some(failures) },
            passed: false,
            run: forge::ReceiptRun { id: rng.next_u64(), number: rng.next_u64(), url: Box::new([]) },
            candidate: [10; 32],
            ended: skein_lib::Wall::EPOCH,
        },
    };
    row_and_key(mutations, &row, rng, bounds);
}
fn drawn_failures(rng: &mut Rng) -> temper_engine_domain_forge_tiers::Failures {
    use temper_engine_domain_forge_tiers::Failures;
    match rng.below(3) {
        0 => Failures::Many,
        1 => Failures::Tests(Box::new([])),
        _ => Failures::Tests(Box::new([Box::from(b"a".as_slice()), Box::from(b"z".as_slice())])),
    }
}

fn drawn_field(rng: &mut Rng) -> Box<[u8]> {
    temper_codecs_world::drawn(rng, 64.min(LIMITS.name_bytes)).into_boxed_slice()
}

fn optional_field(rng: &mut Rng) -> Option<Box<[u8]>> {
    if rng.below(2) == 0 { None } else { Some(drawn_field(rng)) }
}

fn optional_number(rng: &mut Rng) -> Option<u32> {
    if rng.below(2) == 0 { None } else { Some(u32::try_from(rng.below(4_294_967_296)).expect("u32")) }
}

fn setting_row(mutations: &mut temper_codecs_world::MutationBatch, rng: &mut Rng, bounds: &Bounds) {
    use forge::settings as s;
    let slot = match rng.below(3) {
        0 => s::SettingSlot::Default,
        1 => s::SettingSlot::Change,
        _ => s::SettingSlot::Proposal(rng.next_u64()),
    };
    let last = if rng.below(2) == 0 {
        forge::GateLast::Exact(drawn_field(rng))
    } else {
        forge::GateLast::Open(drawn_field(rng))
    };
    let value = if rng.below(2) == 0 {
        s::Value::Charter(u32::try_from(rng.below(4_294_967_296)).expect("u32"))
    } else {
        let mut sets = skein_lib::List::with_capacity(6);
        for _ in 0..rng.below(7) {
            sets.push(u8::try_from(rng.below(256)).expect("u8 draw")).expect("bounded sets");
        }
        s::Value::Rule(s::LandingRule {
            sets: sets.into_boxed(),
            pattern: forge::GatePattern { segments: Box::new([drawn_field(rng)]), last },
            enforce: rng.below(2) == 0,
            ci: rng.below(2) == 0,
            up_to_date: rng.below(2) == 0,
            pull_request: rng.below(2) == 0,
            gates: Box::new([s::RuleGate { number: 1, blocking: true, freshness: forge::JudgeFreshness::Exact }]),
            approvals: Box::new([s::RuleApproval { role: 1, people: 2, freshness: forge::JudgeFreshness::Clean }]),
        })
    };
    let edit = match rng.below(3) {
        0 => s::Edit::Set(s::SizedValue { value, size: u32::try_from(rng.below(4_294_967_296)).expect("u32") }),
        1 => s::Edit::Remove,
        _ => s::Edit::Reset,
    };
    let row = forge::Stored::Setting(s::SettingRow {
        key: s::SettingKey { kind: u32::try_from(rng.below(3) + 1).expect("kind"), scope: 0, number: 1, slot },
        edit,
    });
    row_and_key(mutations, &row, rng, bounds);
}

fn verification_row(
    mutations: &mut temper_codecs_world::MutationBatch,
    rng: &mut Rng,
    bounds: &Bounds,
    repository: skein_forge::api::Repository,
    blame: temper_engine_domain_forge_tiers::Blame,
) {
    let row = forge::Stored::Verification(forge::Verification {
        repository,
        commit: [7; 32],
        changes: Box::new([rng.next_u64(), rng.next_u64()]),
        tiers: Box::new([forge::TierVerification {
            tier: Box::from(b"tier".as_slice()),
            verdict: if rng.below(2) == 0 { None } else { Some(forge::TierVerdict { run: rng.next_u64(), blame }) },
            repaired: if rng.below(2) == 0 {
                None
            } else {
                Some(temper_engine_domain_forge_vocabulary::TierRepair { run: 2, tip: [8; 32], by: Some([9; 32]) })
            },
        }]),
    });
    row_and_key(mutations, &row, rng, bounds);
    let row = forge::Stored::LandingLog(forge::LandingLog {
        attempts: Box::new([]),
        recent_main: None,
        repository,
        landings: Box::new([forge::LoggedLanding {
            checks: None,
            tiers: Box::new([]),
            commit: [7; 32],
            branch: temper_codecs_world::drawn(rng, LIMITS.name_bytes).into_boxed_slice(),
            at: skein_lib::Wall::from_nanos(rng.next_u64()),
            changes: Box::new([forge::LoggedChange {
                work: None,
                fixes: (0..rng.below(9)).map(|_| u32::try_from(rng.below(4_294_967_296)).expect("u32 draw")).collect(),
                goal: None,
                milestone: None,
                person: if rng.below(2) == 0 { None } else { Some(rng.next_u64()) },
                goal_title: optional_goal_words(rng),
                draft: optional_goal_words(rng),
                signed: Box::new([]),
                task: rng.next_u64(),
                pull: if rng.below(2) == 0 { None } else { Some(rng.next_u64()) },
                title: temper_codecs_world::drawn(rng, 256).into_boxed_slice(),
            }]),
        }]),
    });
    row_and_key(mutations, &row, rng, bounds);
    let row = forge::Stored::ChangeCold(Box::new(forge::ChangeCold {
        direct: false,
        landing_wait: None,
        work: None,
        person: if rng.below(2) == 0 { None } else { Some(rng.next_u64()) },
        goal_title: optional_goal_words(rng),
        draft: optional_goal_words(rng),
        task: rng.next_u64(),
        repository,
        branch: b"change".as_slice().into(),
        base: b"main".as_slice().into(),
        goal: Some(rng.next_u64()),
        milestone: None,
        opened_source: None,
        handed_documents: None,
        source: None,
        base_repair: false,
        way_policy: way_policy(rng),
        producing_charter: 1,
        review_charter: 2,
        producing_llm: None,
        review_llm: None,
        repairs: None,
        catch_up: None,
        close: None,
        title: b"change".as_slice().into(),
        claims: Box::default(),
        reverts: Box::default(),
        body: Box::new([]),
        follows: None,
        report: Box::new([]),
    }));
    row_and_key(mutations, &row, rng, bounds);
}

fn way_policy(rng: &mut Rng) -> Option<Box<forge::change_way::ChangeWay>> {
    use forge::change_way::{ChangeWay, WayCharter, WayGate, WayRequirements};
    use jig_domain_tasks::{LlmChoice, ModelEffort};

    let variant = rng.below(8);
    if variant > 1 {
        return None;
    }
    let llm = if variant == 0 {
        None
    } else {
        Some(LlmChoice {
            account: None,
            main: Some(ModelEffort { model: 0, effort: Some(1), speed: None }),
            subagents: Some(Box::new([ModelEffort { model: 1, effort: None, speed: None }])),
            later: None,
        })
    };
    Some(Box::new(ChangeWay {
        producer: None,
        producer_recipe: None,
        producer_doing: None,
        landing: WayRequirements { ci: false, up_to_date: false, approvals: Box::new([]) },
        gates: Box::new([WayGate {
            name: b"review".as_slice().into(),
            defaults: false,
            charter: WayCharter::Deployment(2),
            path_only: false,
            llm,
            blocking: variant == 0,
            freshness: temper_engine_domain_forge_change::Freshness::Exact,
            lens: None,
            max_verdicts: None,
            doing: None,
        }]),
        rules: Box::new([]),
        way: None,
        priority: None,
        share: None,
    }))
}

fn optional_goal_words(rng: &mut Rng) -> Option<Box<[u8]>> {
    if rng.below(2) == 0 { None } else { Some(temper_codecs_world::drawn(rng, 256).into_boxed_slice()) }
}

fn status_length(rng: &mut Rng, least: u64, most: usize, full: bool) -> u64 {
    let most = u64::try_from(most).expect("status bound fits u64");
    if full { most } else { rng.between(least, most) }
}

fn status_bytes(rng: &mut Rng, most: usize, full: bool) -> Box<[u8]> {
    (0..status_length(rng, 1, most, full)).map(|_| u8::try_from(rng.below(256)).expect("byte")).collect()
}

fn status_rows(mutations: &mut temper_codecs_world::MutationBatch, rng: &mut Rng, bounds: &Bounds) {
    use skein_lib::Wall;
    let project = u32::try_from(rng.below(4_294_967_296)).expect("u32");
    let brief = if rng.below(2) == 0 {
        None
    } else {
        let full = rng.below(2) == 0;
        let count = status_length(rng, 1, forge::BRIEF_POINTS, full);
        let points = (0..count).map(|_| status_bytes(rng, forge::BRIEF_POINT_BOUND, full)).collect();
        let tones = (0..count).map(|_| forge::PointTone::None).collect();
        let purposes = (0..status_length(rng, 0, forge::PURPOSES, full))
            .map(|_| forge::Purpose {
                name: status_bytes(rng, forge::PURPOSE_NAME_BYTES, full),
                pieces: (0..status_length(rng, 0, forge::PURPOSE_PIECES, full)).map(|_| rng.next_u64()).collect(),
            })
            .collect();
        Some(forge::Brief {
            points,
            tones,
            purposes,
            at: Wall::from_nanos(rng.next_u64()),
            landed: rng.next_u64(),
            main: rng.next_u64(),
            findings: if rng.below(2) == 0 { None } else { Some([u8::try_from(rng.below(256)).expect("byte"); 32]) },
        })
    };
    let running = if rng.below(2) == 0 {
        None
    } else {
        Some(forge::StatusRunning {
            task: if rng.below(2) == 0 { None } else { Some(rng.next_u64()) },
            landed: rng.next_u64(),
            main: rng.next_u64(),
            since: Wall::from_nanos(rng.next_u64()),
            findings: if rng.below(2) == 0 { None } else { Some([u8::try_from(rng.below(256)).expect("byte"); 32]) },
        })
    };
    let full = rng.below(2) == 0;
    let walls = status_length(rng, 0, forge::RECENT_MAIN, full);
    let first = rng.below(u64::MAX - walls);
    let recent_main = (first..first + walls).map(Wall::from_nanos).collect();
    let facts = forge::Stored::ProjectFacts(forge::ProjectFacts {
        project,
        landed: rng.next_u64(),
        main: rng.next_u64(),
        last_landed: Wall::from_nanos(rng.next_u64()),
        last_main: Wall::from_nanos(rng.next_u64()),
        recent_main,
    });
    row_and_key(mutations, &facts, rng, bounds);
    let person = forge::Stored::PersonBrief(forge::PersonBrief {
        party: rng.next_u64(),
        project,
        brief,
        running,
        unpaid: if rng.below(2) == 0 { None } else { Some(Wall::from_nanos(rng.next_u64())) },
    });
    row_and_key(mutations, &person, rng, bounds);
    let read = if rng.below(2) == 0 { None } else { Some(Wall::from_nanos(rng.next_u64())) };
    let looked = forge::Stored::Looked(forge::Looked {
        party: rng.next_u64(),
        project,
        previous: if rng.below(2) == 0 { None } else { Some(Wall::from_nanos(rng.next_u64())) },
        latest: Wall::from_nanos(rng.next_u64()),
        seen: rng.next_u64(),
        seen_main: rng.next_u64(),
        next_seen: rng.next_u64(),
        next_seen_main: rng.next_u64(),
        read,
        read_main: if read.is_some() { rng.next_u64() } else { 0 },
        brief_deferred: match rng.below(3) {
            0 => None,
            1 => Some(false),
            _ => Some(true),
        },
    });
    row_and_key(mutations, &looked, rng, bounds);
}

fn dial_and_decided_rows(mutations: &mut temper_codecs_world::MutationBatch, rng: &mut Rng, bounds: &Bounds) {
    use skein_lib::Wall;
    let project = u32::try_from(rng.below(4_294_967_296)).expect("u32");
    let row = forge::Stored::Dial(forge::Dial { party: rng.next_u64(), project, position: draw_dial(rng) });
    row_and_key(mutations, &row, rng, bounds);
    let count = rng.below(5) + 2;
    let mut options = Vec::new();
    for _ in 0..count {
        options.push(temper_codecs_world::drawn(rng, 120).into_boxed_slice());
    }
    let row = forge::Stored::Decided(forge::Decided {
        goal: None,
        project,
        number: u32::try_from(rng.below(4_294_967_296)).expect("u32"),
        party: rng.next_u64(),
        task: rng.next_u64(),
        at: Wall::from_nanos(rng.next_u64()),
        question: temper_codecs_world::drawn(rng, 400).into_boxed_slice(),
        options: options.into_boxed_slice(),
        took: Some(u8::try_from(rng.below(count)).expect("option index")),
        why: temper_codecs_world::drawn(rng, 400).into_boxed_slice(),
        overturned: rng.below(2) == 0,
        reach: temper_protocol_reaches::Reach {
            kind: *temper_protocol_reaches::Kind::ALL
                .get(
                    usize::try_from(
                        rng.below(u64::try_from(temper_protocol_reaches::Kind::ALL.len()).expect("kind count")),
                    )
                    .expect("kind index fits"),
                )
                .expect("drawn kind exists"),
            class: temper_protocol_reaches::Class::Decide,
            reason: if rng.below(2) == 0 {
                temper_protocol_reaches::Reason::Kind
            } else {
                temper_protocol_reaches::Reason::Always
            },
            under: u8::try_from(rng.below(21)).expect("item number fits"),
            sets: u8::try_from(rng.below(64)).expect("six bits"),
            matched: u8::try_from(rng.below(64)).expect("six bits"),
            dial: draw_dial(rng),
            words: None,
        },
        answered: None,
    });
    row_and_key(mutations, &row, rng, bounds);
    if let forge::Stored::Decided(mut row) = row {
        row.took = None;
        row.options = Box::new([]);
        row.why = Box::new([]);
        row.overturned = false;
        row.reach.class = temper_protocol_reaches::Class::MustAsk;
        row.reach.dial = draw_dial(rng);
        row.reach.reason = temper_protocol_reaches::Reason::Set {
            number: u8::try_from(rng.below(6) + 1).expect("set number fits"),
            name: None,
        };
        row.reach.sets = u8::try_from(rng.below(64)).expect("six bits");
        row.reach.matched = u8::try_from(rng.below(64)).expect("six bits");
        row.reach.under = u8::try_from(rng.below(21)).expect("item number fits");
        row_and_key(mutations, &forge::Stored::Decided(row), rng, bounds);
    }
}

fn draw_dial(rng: &mut Rng) -> temper_protocol_reaches::Dial {
    use temper_protocol_reaches::Dial;
    [Dial::HandsOn, Dial::AsSet, Dial::HandsOff]
        .get(usize::try_from(rng.below(3)).expect("small draw"))
        .copied()
        .expect("dial draw")
}

#[expect(clippy::too_many_lines, reason = "the fixture draws one bounded finding and its linked record variants")]
fn finding_rows(mutations: &mut temper_codecs_world::MutationBatch, rng: &mut Rng, bounds: &Bounds) {
    let hand = rng.below(2) == 0;
    let many = rng.below(2) == 0;
    let blame = if rng.below(4) == 0 {
        None
    } else {
        let mut landings = Vec::new();
        for _ in 0..rng.below(4) {
            let mut goals = Vec::new();
            for _ in 0..rng.below(4) {
                goals.push(forge::BlamedGoal {
                    goal: rng.next_u64(),
                    milestone: if rng.below(2) == 0 { None } else { Some(rng.next_u64()) },
                    person: if rng.below(2) == 0 { None } else { Some(rng.next_u64()) },
                });
            }
            landings.push(forge::BlamedLanding {
                members: Box::new([]),
                commit: std::array::from_fn(|_| u8::try_from(rng.below(256)).expect("byte")),
                goals: goals.into_boxed_slice(),
            });
        }
        Some(forge::FindingBlame {
            moved: None,
            strength: match rng.below(3) {
                0 => forge::BlameStrength::Owned,
                1 => forge::BlameStrength::Suspected,
                _ => forge::BlameStrength::Unblamed,
            },
            landings: landings.into_boxed_slice(),
        })
    };
    let mut finding = forge::Finding {
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
        project: u32::try_from(rng.below(4_294_967_296)).expect("drawn field fits"),
        number: u32::try_from(rng.below(4_294_967_295) + 1).expect("drawn field fits"),
        kind: match rng.below(5) {
            0 => forge::FindingKind::Qa,
            1 => forge::FindingKind::Flake,
            2 => forge::FindingKind::Red,
            3 => forge::FindingKind::Review,
            _ => forge::FindingKind::Feedback,
        },
        severity: match rng.below(3) {
            0 => forge::Severity::Low,
            1 => forge::Severity::Medium,
            _ => forge::Severity::High,
        },
        state: match rng.below(4) {
            0 => forge::FindingState::New,
            1 => forge::FindingState::Routed,
            2 => forge::FindingState::Backlog,
            _ => forge::FindingState::Dropped,
        },
        area: if rng.below(2) == 0 { Some(b"tests".as_slice().into()) } else { None },
        title: b"drawn finding".as_slice().into(),
        body: vec![b'b'; usize::try_from(rng.below(4097)).expect("drawn field fits")].into(),
        filer: if rng.below(2) == 0 { forge::Filer::Task(rng.next_u64()) } else { forge::Filer::Party(rng.next_u64()) },
        at: skein_lib::Wall::from_nanos(rng.next_u64()),
        why: if hand { Some(b"scope".as_slice().into()) } else { None },
        hander: if hand { Some(forge::Filer::Task(rng.next_u64())) } else { None },
        goal: if rng.below(2) == 0 { Some(rng.next_u64()) } else { None },
        reason: if rng.below(2) == 0 { Some(b"not needed".as_slice().into()) } else { None },
        signature: if rng.below(2) == 0 {
            None
        } else {
            Some(forge::FindingSignature {
                repository: skein_forge::api::Repository {
                    forge: u16::try_from(rng.below(65_536)).expect("u16"),
                    repository: u32::try_from(rng.below(4_294_967_296)).expect("u32"),
                },
                source: b"focused".as_slice().into(),
                ids: if many { Box::new([]) } else { Box::new([b"test crate::bin example".as_slice().into()]) },
                first: b"failure".as_slice().into(),
                many,
            })
        },
        seen: if rng.below(2) == 0 { None } else { Some(u32::try_from(rng.below(100) + 1).expect("count")) },
        blame,
        repair: None,
        cleared: if rng.below(2) == 0 {
            None
        } else {
            Some(forge::FindingCleared { run: rng.next_u64(), at: skein_lib::Wall::from_nanos(rng.next_u64()) })
        },
        escalation: None,
        holding: None,
    };
    if finding.state == forge::FindingState::New && finding.cleared.is_none() && rng.below(2) == 0 {
        finding.escalation = Some(rng.next_u64().max(1));
    }
    let row = forge::Stored::Finding(finding);
    row_and_key(mutations, &row, rng, bounds);
    let row = forge::Stored::Subscription(forge::Subscriber {
        named: false,
        task: rng.next_u64(),
        number: rng.next_u64(),
        topic: forge::Topic::Findings { project: u32::try_from(rng.below(4_294_967_296)).expect("drawn field fits") },
        own_change: None,
        goal_tasks: None,
        paths: Box::default(),
    });
    row_and_key(mutations, &row, rng, bounds);
}

fn draft_row(mutations: &mut temper_codecs_world::MutationBatch, rng: &mut Rng, bounds: &Bounds) {
    let row = forge::Stored::LandedDraft(forge::LandedDraft {
        repository: skein_forge::api::Repository {
            forge: u16::try_from(rng.below(65_536)).expect("u16"),
            repository: u32::try_from(rng.below(4_294_967_296)).expect("u32"),
        },
        path: format!("docs/{}.md", rng.next_u64()).into_bytes().into(),
        project: u32::try_from(rng.below(4_294_967_296)).expect("u32"),
        branch: temper_codecs_world::drawn(rng, 1024).into(),
        commit: std::array::from_fn(|_| u8::try_from(rng.below(256)).expect("one byte")),
        title: temper_codecs_world::drawn(rng, 200).into(),
        writer: rng.next_u64(),
        at: skein_lib::Wall::from_nanos(rng.next_u64()),
        chat: if rng.below(2) == 0 { None } else { Some(rng.next_u64()) },
        goal: if rng.below(2) == 0 { None } else { Some(rng.next_u64()) },
        ready: rng.below(2) == 0,
    });
    row_and_key(mutations, &row, rng, bounds);
}
