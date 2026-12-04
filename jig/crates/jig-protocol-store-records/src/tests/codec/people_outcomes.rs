//! Permanent people answers preserve their request and refusal facts (protocol/store/records.md, 1).
use super::{fixtures, people_round_trip};
use fixtures::people_outcomes as values;
use jig_domain_contract::ops::Op;
use jig_domain_people as domain;
use skein_lib::Wall;

#[test]
fn refusal_positions_keep_the_people_v17_bytes() {
    use domain::{ApplicationScope::Project, DeploymentIntent, Outcome, PartyIntent, Refusal, Stored};

    // people-v17 row headers, asks and outcome tags, independent of the domain's refusal shape.
    const ANSWER: &[u8] =
        b"\x00\x11\x06\x00\x00\x00\x00\x00\x00\x00\x02\x07\x07\x07\x07\x07\x07\x07\x07\x07\x07\x07\x07\x07\x07\x07\x07";
    const REMOVE: &[u8] = b"\x20\x00\x00\x00\x01\x00\x00\x00\x00\x00";
    const COMPOUND: &[u8] = b"\x02\x00\x00\x00\x01\x00\x00\x00\x02\x05\x00\x00\x00\x00\x00\x00\x00\x05\x00\x00\x00\x00\x05\x00\x00\x00\x00\x00\x00\x00\x06\x00\x00\x00\x00\x00\x00\x00\x00";
    const ACTED: &[u8] =
        b"\x00\x11\x08\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\x05\x00\x00\x00\x01\x00";
    const AT: &[u8] = b"\x00\x00\x00\x00\x00\x00\x00\x13";
    let limits = super::people_limits();
    let compound = PartyIntent {
        scope: Project(1),
        compound: true,
        ops: skein_lib::List::from_boxed(Box::new([
            Op::Stop { task: 5, reason: Box::new([]) },
            Op::Stop { task: 6, reason: Box::new([]) },
        ])),
    };
    for (intent, ask_bytes, outcome, refusal_bytes) in [
        (
            PartyIntent::one(Project(1), Op::RemoveProject { grace: None }),
            REMOVE,
            Outcome::refused(Refusal::Unknown),
            b"\x1c\x0a".as_slice(),
        ),
        (compound, COMPOUND, Outcome::refused_at(Some(1), Refusal::Unknown), b"\x03\x00\x00\x00\x01\x0a".as_slice()),
    ] {
        let answer = Stored::Answer {
            key: domain::RequestKey { person: 2, key: [7; 16] },
            intent: Box::new(intent),
            models: Box::new([]),
            outcome: outcome.clone(),
            at: Wall::from_nanos(19),
        };
        let acted = Stored::Acted {
            key: domain::ActKey { connector: u16::MAX, key: [255; 16] },
            act: Box::new(DeploymentIntent { scope: Project(1), op: Op::RemoveProject { grace: None } }),
            outcome,
            at: Wall::from_nanos(19),
        };
        for (prefix, ask, row) in [(ANSWER, ask_bytes, answer), (ACTED, b"".as_slice(), acted)] {
            let bytes = skein_lib::bytes::concat(&[prefix, ask, refusal_bytes, AT]);
            assert_eq!(crate::codec::people::encode(&row, &limits, &[]), Ok(bytes.clone()));
            assert_eq!(crate::codec::people::decode(&bytes, &limits, &[]), Ok(row));
        }
    }
}

#[test]
fn a_roster_refusal_keeps_its_party_in_the_people_store() {
    use domain::{ApplicationScope::Project, Holding, Outcome, PartyIntent, Refusal, Role, Stored};

    const PARTY: u64 = 0x0123_4567_89ab_cdef;
    let refusal = Refusal::NotAPerson { party: PARTY };
    let bytes = b"\x24\x01\x23\x45\x67\x89\xab\xcd\xef";
    assert_eq!(crate::codec::people::refusal_bytes(&refusal).unwrap().as_ref(), bytes);
    assert_eq!(crate::codec::people::read_refusal(bytes), Ok(refusal.clone()));
    people_round_trip(Stored::Answer {
        key: domain::RequestKey { person: 2, key: [7; 16] },
        intent: Box::new(PartyIntent::one(
            Project(5),
            Op::SetRoles { holdings: Box::new([Holding { person: PARTY, role: Role::Owner }]) },
        )),
        models: Box::new([]),
        outcome: Outcome::refused(refusal),
        at: Wall::from_nanos(19),
    });
}

#[test]
fn retained_account_digests_require_thirty_two_bytes() {
    use crate::people_v17 as wire;
    use wire::Record;

    let limits = super::people_limits();
    for (change, path) in [
        (
            wire::AccountChange::AddKey(wire::AccountChangeAddKey {
                provider: 3,
                join: None,
                digest: Box::new([7; 31]),
            }),
            wire::paths::ACCOUNT_CHANGE_ADD_KEY_DIGEST,
        ),
        (
            wire::AccountChange::ReplaceKey(wire::AccountChangeReplaceKey { source: 2, digest: Box::new([7; 31]) }),
            wire::paths::ACCOUNT_CHANGE_REPLACE_KEY_DIGEST,
        ),
        (
            wire::AccountChange::MoveIn(wire::AccountChangeMoveIn { digest: Box::new([7; 31]) }),
            wire::paths::ACCOUNT_CHANGE_MOVE_IN_DIGEST,
        ),
        (
            wire::AccountChange::FinishSignIn(wire::AccountChangeFinishSignIn { source: 2, digest: Box::new([7; 31]) }),
            wire::paths::ACCOUNT_CHANGE_FINISH_SIGN_IN_DIGEST,
        ),
    ] {
        let ask = wire::Ask::AccountChange(wire::AskAccountChange { holder: wire::AccountHolder::Own, change });
        let bytes = ask.encode(&limits).expect("short digests fit the record's byte ceiling");
        let ask = wire::Ask::decode(&limits, &mut skein_lib::Reader::new(&bytes)).expect("bounded record");
        assert_eq!(
            crate::codec::people::decode_ask(ask, &limits),
            Err(wire::Problem { path, reason: skein_codec::Reason::Bound })
        );
    }
}

#[test]
fn retained_program_declarations_check_source_name_spelling() {
    use crate::people_v17 as wire;
    use wire::Record;

    let limits = super::people_limits();
    let ask = wire::Ask::AccountChange(wire::AskAccountChange {
        holder: wire::AccountHolder::Own,
        change: wire::AccountChange::DeclareProgram(wire::AccountChangeDeclareProgram {
            provider: 3,
            join: None,
            name: Box::from(b"not valid".as_slice()),
        }),
    });
    let bytes = ask.encode(&limits).expect("spelling is not a wire bound");
    let ask = wire::Ask::decode(&limits, &mut skein_lib::Reader::new(&bytes)).expect("bounded record");
    assert_eq!(
        crate::codec::people::decode_ask(ask, &limits),
        Err(wire::Problem {
            path: wire::paths::ACCOUNT_CHANGE_DECLARE_PROGRAM_NAME,
            reason: skein_codec::Reason::Malformed
        }),
    );
}

#[test]
fn account_move_asks_read_back_with_their_numbers_and_digest() {
    for change in [
        domain::AccountChange::ReadLists { provider: u32::MAX },
        domain::AccountChange::MoveOut { account: 3 },
        domain::AccountChange::Written { number: 7 },
        domain::AccountChange::MoveIn { digest: [0xa5; 32] },
        domain::AccountChange::FinishSignIn { source: 5, digest: [0xa5; 32] },
    ] {
        super::ask_round_trip(jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Own,
            Op::AccountChange { holder: domain::AccountHolder::Own, change },
        ));
    }
}

#[test]
fn account_move_answers_read_back_without_a_record() {
    for outcome in [
        domain::Outcome::AccountReading { count: 0 },
        domain::Outcome::AccountReading { count: u32::MAX },
        domain::Outcome::AccountMovingOut { account: 3, number: 7, source: 5 },
        domain::Outcome::AccountChanged,
        domain::Outcome::AccountMovedIn { account: 3, renewed: false },
        domain::Outcome::AccountMovedIn { account: 3, renewed: true },
    ] {
        people_round_trip(values::answered(outcome));
    }
}

#[test]
fn every_account_move_refusal_reads_back() {
    for why in [
        domain::AccountMoveWhy::NotSignedIn,
        domain::AccountMoveWhy::NotOurs,
        domain::AccountMoveWhy::Held,
        domain::AccountMoveWhy::Cancelled,
        domain::AccountMoveWhy::Moving,
    ] {
        people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::AccountMove { why })));
    }
}
fn each_again_reads_back() {
    for value in values::again_values() {
        people_round_trip(values::answered(domain::Outcome::Again(value)));
    }
}
fn each_failure_class_reads_back() {
    for value in values::failure_class_values() {
        people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Moved {
            now: domain::Moved::Hold { revision: 3, reason: domain::HoldReason::Failures { class: value } },
        })));
    }
}
fn each_hold_reason_reads_back() {
    for value in values::hold_reason_values() {
        people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Moved {
            now: domain::Moved::Hold { revision: 3, reason: value },
        })));
    }
}
fn each_moved_reads_back() {
    for value in values::moved_values() {
        people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Moved { now: value })));
    }
}
fn each_party_reads_back() {
    for value in values::party_values() {
        people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Ended {
            how: domain::Ending::Cancelled { by: value, at: Wall::from_nanos(19) },
        })));
    }
}
fn each_ending_reads_back() {
    for value in values::ending_values() {
        people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Ended { how: value })));
    }
}
fn each_lack_reads_back() {
    for holder in [domain::CeilingHolder::Rules, domain::CeilingHolder::Policy, domain::CeilingHolder::Role(0)] {
        for (dimension, value, asked) in [
            (domain::CeilingDimension::PeriodSpend, Some(1000), Some(1001)),
            (domain::CeilingDimension::Spend, Some(500), Some(501)),
            (domain::CeilingDimension::Tools, None, None),
            (domain::CeilingDimension::Tasks, Some(3), Some(4)),
            (domain::CeilingDimension::Depth, Some(2), Some(3)),
            (domain::CeilingDimension::Executors, None, None),
            (domain::CeilingDimension::Grants, None, None),
            (domain::CeilingDimension::Deadline, Some(10), None),
            (domain::CeilingDimension::Notes, None, None),
        ] {
            people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Authority {
                lacking: domain::Lack::Ceiling { holder, dimension, value, asked },
                proposable: None,
            })));
        }
    }
    for value in values::lack_values() {
        people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Authority {
            lacking: value,
            proposable: Some(domain::Accepter::Role(0)),
        })));
    }
}
fn each_limit_kind_reads_back() {
    for value in values::limit_kind_values() {
        people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Limit { which: value })));
    }
}
fn each_refusal_reads_back() {
    for value in values::refusal_values() {
        people_round_trip(values::answered(domain::Outcome::refused(value)));
    }
}
fn each_proposal_choice_reads_back() {
    for value in values::proposal_choice_values() {
        people_round_trip(values::answered(domain::Outcome::ProposalDecided {
            proposer: domain::Proposer::Task(2),
            proposal: 3,
            by: 5,
            at: Wall::from_nanos(19),
            choice: value,
            repeated: false,
        }));
    }
}
fn each_escalation_choice_reads_back() {
    for value in values::escalation_choice_values() {
        people_round_trip(values::answered(domain::Outcome::EscalationDecided {
            task: 2,
            revision: 3,
            by: 5,
            at: Wall::from_nanos(19),
            choice: value,
        }));
    }
}
fn an_answered_key_reads_back_with_its_ask_and_outcome() {
    for value in values::outcome_values() {
        people_round_trip(values::answered(value));
    }
}
fn a_refusal_lacking_a_budget_reads_back() {
    people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Authority {
        lacking: domain::Lack::Budget { needs: 17, left: 11 },
        proposable: Some(domain::Accepter::Role(0)),
    })));
}
fn a_role_refusal_without_a_role_reads_back() {
    people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Role { held: None })));
}
fn an_authority_refusal_without_proposability_reads_back() {
    people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Authority {
        lacking: domain::Lack::Funding,
        proposable: None,
    })));
}
fn an_authority_refusal_prevents_a_proposal_reads_back() {
    people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Authority {
        lacking: domain::Lack::Funding,
        proposable: Some(domain::Accepter::Nobody),
    })));
}

#[test]
fn people_outcomes_read_back_as_written() {
    table([
        ("each_again_reads_back", each_again_reads_back),
        ("each_failure_class_reads_back", each_failure_class_reads_back),
        ("each_hold_reason_reads_back", each_hold_reason_reads_back),
        ("each_moved_reads_back", each_moved_reads_back),
        ("each_party_reads_back", each_party_reads_back),
        ("each_ending_reads_back", each_ending_reads_back),
        ("each_lack_reads_back", each_lack_reads_back),
        ("each_limit_kind_reads_back", each_limit_kind_reads_back),
        ("each_refusal_reads_back", each_refusal_reads_back),
        ("each_proposal_choice_reads_back", each_proposal_choice_reads_back),
        ("each_escalation_choice_reads_back", each_escalation_choice_reads_back),
        ("an_answered_key_reads_back_with_its_ask_and_outcome", an_answered_key_reads_back_with_its_ask_and_outcome),
        ("a_refusal_lacking_a_budget_reads_back", a_refusal_lacking_a_budget_reads_back),
        ("a_role_refusal_without_a_role_reads_back", a_role_refusal_without_a_role_reads_back),
        (
            "an_authority_refusal_without_proposability_reads_back",
            an_authority_refusal_without_proposability_reads_back,
        ),
        ("an_authority_refusal_prevents_a_proposal_reads_back", an_authority_refusal_prevents_a_proposal_reads_back),
    ]);
}

type Case = (&'static str, fn());

fn table<const N: usize>(cases: [Case; N]) {
    skein_rows::check(cases, |case| case());
}

#[test]
fn an_account_sign_in_address_reads_back_at_its_bounds() {
    for length in [0, 1, domain::ADDRESS] {
        let address = skein_lib::bytes::zeroed(skein_lib::length::usize_of(length));
        people_round_trip(values::answered(domain::Outcome::AccountSignInStarted { source: 2, address }));
    }
}

#[test]
fn an_account_sign_in_address_over_its_bound_is_an_encode_error() {
    let address = skein_lib::bytes::zeroed(skein_lib::length::usize_of(domain::ADDRESS) + 1);
    let row = values::answered(domain::Outcome::AccountSignInStarted { source: 2, address });
    let result = crate::codec::people::encode(&row, &super::people_limits(), &fixtures::configured_model_names(&[]));
    assert_eq!(
        result,
        Err(crate::people_v17::Problem {
            path: crate::people_v17::paths::OUTCOME_ACCOUNT_SIGN_IN_STARTED_ADDRESS,
            reason: skein_codec::Reason::Bound,
        })
    );
}

#[test]
fn settings_asks_outcomes_and_all_faults_round_trip_under_people_13() {
    assert_eq!(jig_protocol_store_people::people_v17::VERSION, 17);
    super::ask_round_trip(jig_domain_people::PartyIntent::one(
        jig_domain_people::ApplicationScope::Deployment,
        Op::ChangeSettings { against: 7, digest: [0xa5; 32], projects: Box::default() },
    ));
    people_round_trip(values::answered(domain::Outcome::SettingsChanged { revision: 8 }));
    for why in [
        domain::Refusal::Stale { newest: 8 },
        domain::Refusal::Full { revision: 8, tasks: Box::new([1, 9]), more: 3 },
        domain::Refusal::NotWellFormed { at: 0, why: domain::Malformed::SettingsUnchanged },
    ] {
        people_round_trip(values::answered(domain::Outcome::refused(why)));
    }
    for setting in [
        domain::Setting::Charter(1),
        domain::Setting::Template(2),
        domain::Setting::Policy(3),
        domain::Setting::Rules,
        domain::Setting::Worker(4),
    ] {
        for fault in [
            domain::SettingFault::Linked,
            domain::SettingFault::Shape,
            domain::SettingFault::Count,
            domain::SettingFault::Reference,
            domain::SettingFault::Rules,
            domain::SettingFault::Budget,
            domain::SettingFault::Grace,
            domain::SettingFault::Owner,
            domain::SettingFault::Judged,
            domain::SettingFault::Range,
            domain::SettingFault::Name,
        ] {
            people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::NotWellFormed {
                at: 0,
                why: domain::Malformed::Settings { setting, fault, detail: None },
            })));
        }
    }
}

#[test]
fn move_to_newest_asks_and_outcomes_round_trip_under_people_13() {
    super::ask_round_trip(jig_domain_people::PartyIntent::one(
        jig_domain_people::ApplicationScope::Deployment,
        Op::MoveToNewest { revision: 7 },
    ));
    people_round_trip(values::answered(domain::Outcome::MovedToNewest { newest: 9, moved: 3, stayed: 1 }));
}

#[test]
fn the_stored_budget_switch_act_and_answer_keep_both_values() {
    use jig_domain_contract::settings::Budgets;
    for budgets in [Budgets::On, Budgets::Off] {
        super::ask_round_trip(jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Deployment,
            Op::SetBudgets { budgets },
        ));
        people_round_trip(values::answered(domain::Outcome::BudgetsSet { budgets }));
    }
}

#[test]
fn placed_hold_requests_answers_and_owner_facts_round_trip_in_people_13() {
    for with_tasks in [false, true] {
        super::ask_round_trip(jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Own,
            Op::Lift { hold: 31, revision: 2, with_tasks },
        ));
    }
    people_round_trip(values::answered(domain::Outcome::Lifted { hold: 31, released: 2 }));
    for owner in [domain::HoldOwner::Party { person: 9 }, domain::HoldOwner::Task { task: 7 }] {
        people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Authority {
            proposable: None,
            lacking: domain::Lack::HoldOwner { hold: 31, owner },
        })));
    }
    people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::Moved {
        now: domain::Moved::PlacedHold { revision: 2 },
    })));
}

#[test]
fn document_refusal_details_read_back() {
    for member in [
        domain::SettingMember::Documents,
        domain::SettingMember::NameSegments,
        domain::SettingMember::NameSegmentBytes,
        domain::SettingMember::Path,
        domain::SettingMember::Heading,
        domain::SettingMember::Connector,
        domain::SettingMember::StoredPolicy,
    ] {
        for rule in [domain::SettingRule::Maximum, domain::SettingRule::Minimum, domain::SettingRule::Registered] {
            people_round_trip(values::answered(domain::Outcome::refused(domain::Refusal::NotWellFormed {
                at: 2,
                why: domain::Malformed::Settings {
                    setting: domain::Setting::Charter(5),
                    fault: domain::SettingFault::Shape,
                    detail: Some(domain::SettingDetail {
                        member,
                        document: 3,
                        segment: 4,
                        rule,
                        supplied: 7,
                        bound: 6,
                    }),
                },
            })));
        }
    }
}
