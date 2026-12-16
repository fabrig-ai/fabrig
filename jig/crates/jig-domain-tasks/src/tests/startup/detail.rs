//! Stored rows exercise keyed fit diagnostics (domain/engine/restart.md).
use super::*;
use crate::{RestoreBound as B, RestoreCause as C, RestoreFailure, RestoreLlmWhy as Why};
use skein_lib::length::{len_u64, usize_of};

fn empty(limits: &crate::Limits) -> Harness {
    let mut cold = Harness::new();
    cold.env.limits = *limits;
    cold.domain = Domain::new(limits, crate::tests::KEPT, 91, 1, crate::tests::charters(), crate::tests::catalogue());
    cold.stored.clear();
    assert_eq!(cold.domain.restore_failure(), None);
    cold
}

fn row() -> Stored {
    one_task().stored[&Key::Live(DUE)].clone()
}

fn live(row: &mut Stored) -> &mut crate::TaskRecord {
    let Stored::Live(row) = row else { panic!("live fixture") };
    row
}

fn bound(which: B, held: u64, limit: u64) -> C {
    C::Bound { which, held, limit }
}

fn refused(cold: &mut Harness, row: Stored, cause: C) {
    let key = row.key();
    refusal(&cold.send(Event::Restore { record: row }), Refusal::Restore);
    assert_eq!(cold.domain.restore_failure(), Some(RestoreFailure { key, cause }));
    assert!(!cold.domain.ready());
}

#[test]
fn exact_spec_bytes_fit_and_one_over_keeps_the_first_outer_key() {
    let mut exact = row();
    live(&mut exact).spec.words = vec![1; 64].into_boxed_slice();
    let mut cold = empty(&LIMITS);
    assert_eq!(cold.send(Event::Restore { record: exact.clone() }).len(), 0);
    assert_eq!(cold.domain.restore_failure(), None);
    live(&mut exact).number = 73;
    live(&mut exact).spec.words = vec![1; 65].into_boxed_slice();
    refused(&mut cold, exact, bound(B::SpecBytes, 65, 64));
    let first = cold.domain.restore_failure();
    let mut other = row();
    live(&mut other).numbers.spent = u64::MAX;
    live(&mut other).numbers.spent_below = 1;
    assert_eq!(cold.send(Event::Restore { record: other }).len(), 0);
    assert_eq!(cold.send(Event::Check).len(), 0);
    assert_eq!(cold.send(Event::Restored).len(), 0);
    assert_eq!(cold.domain.restore_failure(), first);
    assert!(!cold.domain.checked());
}

#[test]
fn nested_proposal_bytes_keep_person_proposal_key() {
    let mut member = task(71, &[]);
    member.spec.words = vec![1; 65].into_boxed_slice();
    refused(
        &mut empty(&LIMITS),
        Stored::PersonProposal(Box::new(crate::PersonProposal {
            number: 81,
            proposer: PERSON,
            project: 1,
            action: crate::PersonAction::Batch(Box::new([member])),
            reason: Box::new([]),
            state: crate::PersonProposalState::Pending { since: skein_lib::Wall::EPOCH },
        })),
        bound(B::SpecBytes, 65, 64),
    );
}

fn name(number: u64) -> Name {
    Name { connector: 1, path: Box::new([number.to_le_bytes().as_slice().into()]) }
}

#[test]
fn writer_pool_and_ledger_occupancy_preserve_incoming_keys() {
    let mut cold = empty(&LIMITS);
    let capacity = cold.domain.writers.capacity();
    for number in 1..=u64::from(capacity) {
        assert_eq!(
            cold.send(Event::Restore {
                record: Stored::Writer(WriterSlot {
                    number,
                    resource: name(number),
                    writer: Writer::Effect { entry: number },
                    lost: false,
                })
            })
            .len(),
            0
        );
    }
    refused(
        &mut cold,
        Stored::Writer(WriterSlot {
            number: 900,
            resource: name(900),
            writer: Writer::Effect { entry: 900 },
            lost: false,
        }),
        bound(B::Writers, u64::from(capacity) + 1, u64::from(capacity)),
    );

    let mut cold = empty(&LIMITS);
    let capacity = cold.domain.pools.capacity();
    for number in 1..=u64::from(capacity) {
        assert_eq!(
            cold.send(Event::Restore {
                record: Stored::Pool(crate::PoolSlots { number, pool: name(number), slots: 0 })
            })
            .len(),
            0
        );
    }
    refused(
        &mut cold,
        Stored::Pool(crate::PoolSlots { number: 901, pool: name(901), slots: 0 }),
        bound(B::Pools, u64::from(capacity) + 1, u64::from(capacity)),
    );

    let mut cold = empty(&LIMITS);
    let capacity = cold.domain.funding.capacity();
    for period in 1..=u64::from(capacity) {
        assert_eq!(cold.send(Event::Restore { record: ledger(period) }).len(), 0);
    }
    refused(&mut cold, ledger(902), bound(B::Funders, u64::from(capacity) + 1, u64::from(capacity)));
}

fn ledger(period: u64) -> Stored {
    Stored::Ledger(crate::FundingRecord {
        funder: crate::Funder::Period { project: 1, period },
        period: None,
        parent: None,
        numbers: crate::Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 },
        made: 0,
        closed: false,
    })
}

#[test]
fn writer_and_pool_nested_names_keep_row_keys() {
    let mut resource = name(1);
    resource.path = Box::new([vec![0; 65].into_boxed_slice()]);
    refused(
        &mut empty(&LIMITS),
        Stored::Writer(WriterSlot {
            number: 42,
            resource: resource.clone(),
            writer: Writer::Effect { entry: 1 },
            lost: false,
        }),
        bound(B::HoldBytes, 65, 64),
    );
    refused(
        &mut empty(&LIMITS),
        Stored::Pool(crate::PoolSlots { number: 43, pool: resource, slots: 0 }),
        bound(B::HoldBytes, 65, 64),
    );
}

#[test]
fn task_and_ledger_numbers_refuse_only_unrepresentable_sums() {
    for reserved in [false, true] {
        let mut record = ledger(17);
        let Stored::Ledger(ref mut ledger) = record else { panic!("ledger") };
        ledger.numbers.spent = u64::MAX;
        if reserved {
            ledger.numbers.reserved = 1;
        } else {
            ledger.numbers.spent_below = 1;
        }
        refused(&mut empty(&LIMITS), record, C::Accounting);
        let mut record = row();
        live(&mut record).numbers.spent = u64::MAX;
        if reserved {
            live(&mut record).numbers.reserved = 1;
        } else {
            live(&mut record).numbers.spent_below = 1;
        }
        refused(&mut empty(&LIMITS), record, C::Accounting);
    }
    let mut record = row();
    live(&mut record).numbers.budget = 0;
    live(&mut record).numbers.spent = 1;
    assert!(empty(&LIMITS).send(Event::Restore { record }).is_empty(), "no budget rule");
}

#[test]
fn eventual_posting_overflow_names_the_destination_ledger() {
    let mut source = one_task();
    let Some(Stored::Live(task)) = source.stored.get_mut(&Key::Live(DUE)) else { panic!("task") };
    task.numbers.spent = 1;
    let funder = task.funder;
    let Some(Stored::Ledger(ledger)) = source.stored.get_mut(&Key::Ledger(funder)) else { panic!("ledger") };
    ledger.numbers.budget = u64::MAX;
    ledger.numbers.reserved = 0;
    ledger.numbers.spent_below = u64::MAX;
    let mut cold = cold(&source);
    refusal(&cold.send(Event::Check), Refusal::Restore);
    assert_eq!(cold.domain.restore_failure(), Some(RestoreFailure { key: Key::Ledger(funder), cause: C::Accounting }));
    assert_eq!(cold.send(Event::Restored).len(), 0);
}

#[test]
fn project_aggregate_names_the_inspected_live_row() {
    let mut source = Harness::new();
    source.make(vec![task(10, &[]), task(20, &[])]);
    for (limits, cause) in [
        (crate::Limits { project_tasks: 1, ..LIMITS }, bound(B::ProjectTasks, 2, 1)),
        (crate::Limits { project_goals: 1, ..LIMITS }, bound(B::ProjectGoals, 2, 1)),
    ] {
        let mut cold = empty(&limits);
        for mut record in source.stored.values().filter(|row| row.key().live()).cloned() {
            if let Stored::Live(row) = &mut record {
                row.tracked = Some(1);
            }
            assert_eq!(cold.send(Event::Restore { record }).len(), 0);
        }
        refusal(&cold.send(Event::Check), Refusal::Restore);
        assert_eq!(cold.domain.restore_failure(), Some(RestoreFailure { key: Key::Live(10), cause }));
    }
}

fn hold(number: u64, owner: crate::Owner) -> Stored {
    Stored::PlacedHold(Box::new(crate::PlacedHold {
        number,
        project: 1,
        owner,
        mode: crate::Mode::Stop,
        scope: crate::Scope::Project,
        reason: Box::new([]),
        placed_at: 0,
        revision: 1,
        exempt: Box::new([]),
        lifted: false,
    }))
}

#[test]
fn placed_aggregate_names_the_inspected_hold_and_applies_party_cases() {
    for (limits, cause) in [
        (crate::Limits { project_placed_holds: 1, ..LIMITS }, bound(B::ProjectPlacedHolds, 2, 1)),
        (crate::Limits { party_placed_holds: 1, ..LIMITS }, bound(B::PartyPlacedHolds, 2, 1)),
    ] {
        let mut cold = empty(&limits);
        for number in [31, 32] {
            assert_eq!(cold.send(Event::Restore { record: hold(number, crate::Owner::Party { person: 9 }) }).len(), 0);
        }
        refusal(&cold.send(Event::Check), Refusal::Restore);
        assert_eq!(cold.domain.restore_failure(), Some(RestoreFailure { key: Key::PlacedHold(31), cause }));
    }
}

#[test]
fn configured_choice_failure_preserves_main_or_subagent_and_reason() {
    use crate::tests::effort_levels;
    const LEVELS: [&[u8]; 2] = [b"low", b"high"];
    for (chosen, why, efforts, models) in [
        (crate::ModelEffort { model: 7, effort: Some(3), speed: None }, Why::Unconfigured, vec![0], vec![0]),
        (crate::ModelEffort { model: 1, effort: None, speed: None }, Why::Charter, vec![0, 0], vec![0]),
        (crate::ModelEffort { model: 0, effort: Some(2), speed: None }, Why::Effort, vec![2], vec![0]),
        (crate::ModelEffort { model: 0, effort: None, speed: None }, Why::Effort, vec![2], vec![0]),
        (
            crate::ModelEffort {
                model: 0,
                effort: None,
                speed: Some(skein_lib::Name::from_checked(b"ultrafast").unwrap()),
            },
            Why::Speed,
            vec![0],
            vec![0],
        ),
    ] {
        for (subagent, later) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut source = one_task();
            let Some(Stored::Live(row)) = source.stored.get_mut(&Key::Live(DUE)) else { panic!("row") };
            row.agent_mut().expect("agent fixture").llm = Some(crate::LlmChoice {
                later: None,
                account: None,
                main: if subagent {
                    Some(crate::ModelEffort {
                        model: 0,
                        effort: if efforts[0] == 0 { None } else { Some(0) },
                        speed: None,
                    })
                } else {
                    Some(chosen)
                },
                subagents: if subagent { Some(Box::new([chosen])) } else { Some(Box::new([])) },
            });
            if later {
                let choice = row.agent_mut().expect("agent fixture").llm.as_mut().unwrap();
                choice.later = Some(crate::LlmLater { main: choice.main, subagents: choice.subagents.clone() });
                choice.main = Some(crate::ModelEffort {
                    model: 0,
                    effort: if efforts[0] == 0 { None } else { Some(0) },
                    speed: None,
                });
                choice.subagents = Some(Box::new([]));
            }
            let mut cold = empty(&LIMITS);
            let efforts: Box<[_]> = efforts.iter().map(|count| effort_levels(&LEVELS[..*count])).collect();
            cold.send(Event::Charters {
                newest: 1,
                charters: Box::new([crate::CharterModels {
                    resumes: false,
                    number: 1,
                    revision: 1,
                    models: Some(models.clone().into_boxed_slice()),
                    later: None,
                    extra: Box::default(),
                    efforts: models.iter().map(|&model| efforts[usize::from(model)].clone()).collect(),
                    speeds: Box::default(),
                }]),
                catalogue: crate::tests::catalogue_with(efforts),
            });
            for record in source.stored.values().filter(|row| row.key().live()) {
                assert_eq!(cold.send(Event::Restore { record: record.clone() }).len(), 0);
            }
            refusal(&cold.send(Event::Check), Refusal::Restore);
            assert_eq!(
                cold.domain.restore_failure(),
                Some(RestoreFailure { key: Key::Live(DUE), cause: C::LlmChoice { chosen, why: why.clone() } })
            );
        }
    }
}

#[test]
fn restore_checks_the_held_phases_and_names_of_a_partial_choice() {
    use crate::{CharterModels, EffortLevels, LlmChoice, ModelEffort, Models};

    const A1: u8 = 0;
    const A2: u8 = 1;
    const B1: u8 = 2;
    const B2: u8 = 3;
    const FIRST: u64 = 1 << A1;
    const BOTH: u64 = FIRST | (1 << B1);
    let subagent = ModelEffort { model: A2, effort: Some(0), speed: None };
    let denied = ModelEffort { model: B1, effort: None, speed: None };
    let efforts =
        [EffortLevels::empty(), crate::tests::effort_levels(&[b"low"]), EffortLevels::empty(), EffortLevels::empty()];
    let held = CharterModels {
        number: 1,
        resumes: false,
        revision: 1,
        models: Some(Box::new([A1, A2])),
        later: Some(Box::new([B1, B2])),
        extra: Box::new([B1, B2]),
        efforts: efforts.clone().into(),
        speeds: Box::default(),
    };
    let newest = CharterModels { revision: 2, later: None, ..held.clone() };
    for (models, chosen, fault) in [
        (FIRST, subagent, Some((denied, Why::Charter))),
        (
            BOTH,
            ModelEffort { effort: Some(1), ..subagent },
            Some((ModelEffort { effort: Some(1), ..subagent }, Why::Effort)),
        ),
        (BOTH, subagent, None),
    ] {
        let mut source = one_task();
        let stored = source.stored.get_mut(&Key::Live(DUE)).unwrap();
        let row = live(stored);
        row.authority.models = Models::Named(models | (1 << A2));
        let choice = LlmChoice { account: None, main: None, subagents: Some(Box::new([chosen])), later: None };
        row.agent_mut().unwrap().llm = Some(choice.clone());
        let mut restored = cold(&source);
        restored.send(Event::Charters {
            newest: 2,
            charters: Box::new([held.clone(), newest.clone()]),
            catalogue: crate::tests::catalogue_with(efforts.clone().into()),
        });
        let checked = restored.send(Event::Check);
        if let Some((chosen, why)) = fault {
            refusal(&checked, Refusal::Restore);
            assert_eq!(
                restored.domain.restore_failure(),
                Some(RestoreFailure { key: Key::Live(DUE), cause: C::LlmChoice { chosen, why } })
            );
        } else {
            assert_eq!(restored.domain.restore_failure(), None);
            restored.send(Event::Restored);
            assert!(restored.domain.ready());
            let row = restored.domain.task(DUE).unwrap();
            assert_eq!(row.llm(), Some(&choice));
            assert_eq!(row.effort_names(), Some(&[saved(A2, Some(0), Some(b"low"), false)][..]));
        }
    }
}

#[test]
fn a_subagent_without_effort_restores_after_the_catalogue_adds_efforts() {
    use crate::tests::effort_levels;
    const BASE: u32 = 1;
    const NEWEST: u32 = 2;
    const MAIN: u8 = 0;
    const SUBAGENT: u8 = 1;
    let mut source = one_task();
    let choice = crate::LlmChoice {
        account: None,
        main: Some(crate::ModelEffort { model: MAIN, effort: Some(0), speed: None }),
        subagents: Some(Box::new([crate::ModelEffort { model: SUBAGENT, effort: None, speed: None }])),
        later: None,
    };
    let Some(Stored::Live(row)) = source.stored.get_mut(&Key::Live(DUE)) else { panic!("live task") };
    row.agent_mut().expect("agent fixture").llm = Some(choice.clone());
    let held = crate::CharterModels {
        number: 1,
        resumes: false,
        revision: BASE,
        models: Some(Box::new([MAIN, SUBAGENT])),
        later: None,
        extra: Box::default(),
        efforts: Box::new([effort_levels(&[b"low"]), crate::EffortLevels::empty()]),
        speeds: Box::default(),
    };
    let efforts = Box::new([effort_levels(&[b"low"]), effort_levels(&[b"low", b"high"])]);
    let newest = crate::CharterModels { revision: NEWEST, efforts: efforts.clone(), ..held.clone() };
    let mut restored = cold(&source);
    restored.send(Event::Charters {
        newest: NEWEST,
        charters: Box::new([held, newest]),
        catalogue: crate::tests::catalogue_with(efforts),
    });
    let [Request::Save { record: Stored::Live(row) }] = &*restored.send(Event::Check) else {
        panic!("one bound hot save: {:?}", restored.domain.restore_failure());
    };
    assert_eq!(row.llm(), Some(&choice));
    assert_eq!(row.effort_names(), Some(&[saved(MAIN, Some(0), Some(b"low"), false)][..]));
    assert_eq!(restored.send(Event::Check), []);
    assert!(restored.domain.check_llm(1, crate::Models::All, &choice).is_err());
}

#[test]
fn a_retained_speed_restores_under_its_held_charter() {
    const CHARTER: u32 = 1;
    const HELD: u32 = 1;
    const NEWEST: u32 = 2;
    const MODEL: u8 = 0;
    let mut source = one_task();
    let speed = skein_lib::Name::from_checked(b"fast").unwrap();
    let chosen = crate::ModelEffort { model: MODEL, effort: None, speed: Some(speed) };
    let choice = crate::LlmChoice { account: None, main: Some(chosen), subagents: Some(Box::new([])), later: None };
    let Some(Stored::Live(record)) = source.stored.get_mut(&Key::Live(DUE)) else { panic!("live task") };
    record.agent_mut().expect("agent fixture").llm = Some(choice.clone());
    let held = crate::CharterModels {
        number: CHARTER,
        resumes: false,
        revision: HELD,
        models: Some(Box::new([MODEL])),
        later: None,
        extra: Box::default(),
        efforts: crate::tests::efforts(),
        speeds: Box::new([crate::DeclaredSpeed { model: MODEL, name: speed }]),
    };
    let newest = crate::CharterModels { revision: NEWEST, speeds: Box::default(), ..held.clone() };
    let mut restored = cold(&source);
    restored.send(Event::Charters {
        newest: NEWEST,
        charters: Box::new([held, newest]),
        catalogue: crate::tests::catalogue(),
    });
    let checked = restored.send(Event::Check);
    let [Request::Save { record: Stored::Live(row) }] = checked.as_slice() else { panic!("{checked:?}") };
    assert_eq!(row.llm(), Some(&choice));
    assert_eq!(row.effort_names(), Some(&[][..]));
}

#[test]
fn nonagent_records_restore_without_an_llm_choice() {
    for executor in
        [crate::Executor::Procedure { connector: 1, code: 1 }, crate::Executor::Person(crate::PersonAddress::Person(9))]
    {
        let mut source = one_task();
        let Some(Stored::Live(row)) = source.stored.get_mut(&Key::Live(DUE)) else { panic!("row") };
        row.part = crate::ExecutorPart::new(executor);
        let mut restored = cold(&source);
        assert_eq!(restored.send(Event::Check).len(), 0);
        assert!(restored.domain.checked());
        assert_eq!(restored.domain.restore_failure(), None);
    }
}

#[test]
fn successful_restore_has_no_failure_detail() {
    let source = one_task();
    let mut restored = cold(&source);
    assert_eq!(restored.send(Event::Check).len(), 0);
    restored.send(Event::Restored);
    assert!(restored.domain.ready());
    assert_eq!(restored.domain.restore_failure(), None);
}

#[test]
fn missing_charter_is_a_required_link() {
    let mut source = one_task();
    let Some(Stored::Live(row)) = source.stored.get_mut(&Key::Live(DUE)) else { panic!("row") };
    row.part = crate::ExecutorPart::new(crate::Executor::Agent { charter: 99 });
    let revision = row.settings.task;
    let mut cold = cold(&source);
    link_refused(&mut cold, Key::Live(DUE), crate::RestoreCause::Charter { charter: 99, revision });
}

#[test]
fn live_stub_proposal_and_revision_capacity_include_the_incoming_row() {
    let mut cold = empty(&LIMITS);
    for number in 1..=u64::from(LIMITS.tasks) {
        let mut record = row();
        live(&mut record).number = number;
        assert_eq!(cold.send(Event::Restore { record }).len(), 0);
    }
    let mut record = row();
    live(&mut record).number = 300;
    refused(&mut cold, record, bound(B::Tasks, 17, 16));

    let mut cold = empty(&LIMITS);
    let capacity = cold.domain.stubs.capacity();
    for number in 1..=u64::from(capacity) {
        assert_eq!(
            cold.send(Event::Restore {
                record: Stored::Stub(Stub { task: number, phase: Status::Done, result: Token::new(number) })
            })
            .len(),
            0
        );
    }
    refused(
        &mut cold,
        Stored::Stub(Stub {
            task: u64::from(capacity) + 1,
            phase: Status::Done,
            result: Token::new(u64::from(capacity) + 1),
        }),
        bound(B::Stubs, u64::from(capacity) + 1, u64::from(capacity)),
    );

    let mut cold = empty(&LIMITS);
    for number in 1..=u64::from(LIMITS.tasks) {
        assert_eq!(cold.send(Event::Restore { record: proposal(number) }).len(), 0);
    }
    refused(&mut cold, proposal(900), bound(B::PersonProposals, 17, 16));

    let mut cold = empty(&LIMITS);
    let capacity = cold.domain.holders.capacity();
    for number in 1..=u64::from(capacity) {
        let mut record = row();
        live(&mut record).number = number;
        live(&mut record).settings.task = u32::try_from(number).expect("small revision");
        assert_eq!(cold.send(Event::Restore { record }).len(), 0);
    }
    let mut record = row();
    live(&mut record).number = 901;
    // The incoming task needs two distinct revisions not yet held.
    live(&mut record).settings.task = 40;
    live(&mut record).settings.run = Some(41);
    refused(&mut cold, record, bound(B::HeldRevisions, u64::from(capacity) + 2, u64::from(capacity)));
}

fn proposal(number: u64) -> Stored {
    Stored::PersonProposal(Box::new(crate::PersonProposal {
        number,
        proposer: PERSON,
        project: 1,
        action: crate::PersonAction::Batch(Box::new([])),
        reason: Box::new([]),
        state: crate::PersonProposalState::Pending { since: skein_lib::Wall::EPOCH },
    }))
}

#[test]
fn retained_person_proposals_remap_their_models() {
    let Stored::PersonProposal(mut value) = proposal(81) else { panic!("proposal fixture") };
    let mut member = task(71, &[]);
    member.authority.models = crate::Models::Named(1);
    value.action = crate::PersonAction::Batch(Box::new([member]));
    let mut moved = [0; 64];
    moved[0] = 2;
    for mut record in [Stored::PersonProposal(value.clone()), Stored::DecidedProposal(value)] {
        let mut expected = record.clone();
        let (Stored::PersonProposal(value) | Stored::DecidedProposal(value)) = &mut expected else {
            panic!("proposal fixture")
        };
        let crate::PersonAction::Batch(batch) = &mut value.action else { panic!("batch fixture") };
        batch[0].authority.models = crate::Models::Named(2);
        record.remap_models(&moved);
        assert_eq!(record, expected);
    }
}

fn word(kind: crate::MessageKind, size: usize) -> crate::Word {
    crate::Word {
        forced: false,
        number: 1,
        from: crate::Party::Person(9),
        kind,
        words: vec![0; size].into_boxed_slice(),
        at: skein_lib::Wall::EPOCH,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }
}

// A kept procedure notice can exceed LIMITS.message_bytes (jig/docs/design/domain/tasks/inbox.md, 1).
const STORED_WORDS_BYTES: u32 = 256;

#[test]
fn stored_words_at_the_notice_bound_restore() {
    let mut record = row();
    let words = word(crate::MessageKind::Words, usize_of(STORED_WORDS_BYTES));
    live(&mut record).inbox = Box::new([words.clone()]);
    let mut cold = empty(&crate::Limits { inbox_bytes: STORED_WORDS_BYTES, ..LIMITS });
    assert_eq!(cold.send(Event::Restore { record }), [], "{:?}", cold.domain.restore_failure());
    assert_eq!(cold.domain.task(DUE).expect("restored live row").inbox.as_ref(), &[words]);
}

#[test]
fn inbox_payloads_and_separate_reserved_lanes_keep_the_live_key() {
    let words_over = usize_of(STORED_WORDS_BYTES) + 1;
    for (kind, size, cause) in [
        (
            crate::MessageKind::Words,
            words_over,
            bound(B::MessageBytes, len_u64(words_over), u64::from(STORED_WORDS_BYTES)),
        ),
        (
            crate::MessageKind::Result(crate::ResultKind::Report { raised: Box::new([]) }),
            33,
            bound(B::ResultBytes, 33, 32),
        ),
        (crate::MessageKind::Met { dependency: 9, removed: false }, 1, bound(B::ZeroBytes, 1, 0)),
        (
            crate::MessageKind::NothingAwaited,
            crate::run::NOTHING_AWAITED_WORDS.len() + 1,
            bound(
                B::ReminderBytes,
                len_u64(crate::run::NOTHING_AWAITED_WORDS.len()) + 1,
                len_u64(crate::run::NOTHING_AWAITED_WORDS.len()),
            ),
        ),
        (
            crate::MessageKind::QuestionOwed,
            crate::questions::OWED_WORDS.len() + 1,
            bound(
                B::ReminderBytes,
                len_u64(crate::questions::OWED_WORDS.len()) + 1,
                len_u64(crate::questions::OWED_WORDS.len()),
            ),
        ),
    ] {
        let mut record = row();
        live(&mut record).inbox = Box::new([word(kind, size)]);
        refused(&mut empty(&LIMITS), record, cause);
    }
    for kind in [crate::MessageKind::Amendment { revision: 1 }, crate::MessageKind::FinishRequested { revision: 1 }] {
        let mut record = row();
        live(&mut record).inbox = vec![word(kind, 0); 3].into_boxed_slice();
        refused(&mut empty(&LIMITS), record, bound(B::AmendmentSlots, 3, 2));
    }
    let mut record = row();
    live(&mut record).inbox =
        vec![word(crate::MessageKind::Met { dependency: 9, removed: false }, 0); 2].into_boxed_slice();
    refused(&mut empty(&LIMITS), record, bound(B::MetSlots, 2, 1));
    let mut record = row();
    live(&mut record).inbox = vec![word(crate::MessageKind::NothingAwaited, 0); 2].into_boxed_slice();
    refused(&mut empty(&LIMITS), record, bound(B::MetSlots, 2, 1));
    let mut record = row();
    live(&mut record).inbox = vec![word(crate::MessageKind::Words, 32); 5].into_boxed_slice();
    refused(&mut empty(&LIMITS), record, bound(B::InboxBytes, 160, 128));
    let mut record = row();
    live(&mut record).inbox = vec![word(crate::MessageKind::Words, 0); 9].into_boxed_slice();
    refused(&mut empty(&LIMITS), record, bound(B::InboxMessages, 9, 8));
}

#[test]
fn nonparty_placed_owners_do_not_acquire_the_party_bound() {
    let mut source = one_task();
    for number in [31, 32] {
        source.stored.insert(Key::PlacedHold(number), hold(number, crate::Owner::Task { task: DUE }));
    }
    let mut cold = empty(&crate::Limits { party_placed_holds: 1, ..LIMITS });
    for record in source.stored.values().filter(|row| row.key().live()) {
        assert_eq!(cold.send(Event::Restore { record: record.clone() }).len(), 0);
    }
    assert_eq!(cold.send(Event::Check).len(), 0);
    assert!(cold.domain.checked());
    assert_eq!(cold.domain.restore_failure(), None);
}

#[test]
fn retained_choices_do_not_rejudge_authority_or_duplicate_models() {
    let mut source = one_task();
    let Some(Stored::Live(row)) = source.stored.get_mut(&Key::Live(DUE)) else { panic!("row") };
    let chosen = crate::ModelEffort { model: 0, effort: None, speed: None };
    row.agent_mut().expect("agent fixture").llm = Some(crate::LlmChoice {
        later: None,
        account: None,
        main: Some(chosen),
        subagents: Some(Box::new([chosen, chosen])),
    });
    row.authority.models = crate::Models::Named(0);
    let expected = row.llm().unwrap().clone();
    let mut restored = cold(&source);
    assert_eq!(restored.send(Event::Check).len(), 1);
    assert!(restored.domain.checked());
    assert_eq!(restored.domain.restore_failure(), None);
    let row = restored.domain.task(DUE).unwrap();
    assert_eq!(row.llm(), Some(&expected));
    assert_eq!(row.authority.models, crate::Models::Named(0));
    assert_eq!(row.effort_names(), Some(&[][..]));
}

fn saved(model: u8, position: Option<u8>, name: Option<&[u8]>, held_default: bool) -> crate::SavedEffort {
    crate::SavedEffort { model, position, name: name.map(|n| skein_lib::Name::from_checked(n).unwrap()), held_default }
}

#[test]
fn a_bound_vocabulary_must_be_complete_ordered_and_fit_the_held_version() {
    const MODEL: u8 = 0;
    let low = saved(MODEL, Some(0), Some(b"low"), false);
    let high = saved(MODEL, Some(1), Some(b"high"), false);
    let wrong = saved(MODEL, Some(1), Some(b"unknown"), false);
    let extra = saved(MODEL, None, None, true);
    for (names, refused) in [
        (vec![low, high], false),
        (vec![high, low], true),
        (vec![low], true),
        (vec![low, high, high], true),
        (vec![low, high, extra], true),
        (vec![low, wrong], true),
        (vec![low, crate::SavedEffort { held_default: true, ..wrong }], false),
    ] {
        let mut source = one_task();
        let Some(Stored::Live(row)) = source.stored.get_mut(&Key::Live(DUE)) else { panic!("row") };
        let main = crate::ModelEffort { model: MODEL, effort: Some(0), speed: None };
        let agent = row.agent_mut().expect("agent fixture");
        agent.llm = Some(crate::LlmChoice {
            main: Some(main),
            subagents: Some(Box::default()),
            later: Some(crate::LlmLater {
                main: Some(crate::ModelEffort { effort: Some(1), ..main }),
                subagents: Some(Box::default()),
            }),
            account: None,
        });
        agent.effort_names = Some(names.into_boxed_slice());
        let held = super::super::effort_levels(&[b"low", b"high"]);
        let mut restored = cold(&source);
        // A bound choice checks its saved names against the held declaration, not the catalogue order.
        restored.send(Event::Charters {
            newest: 2,
            charters: Box::new([crate::CharterModels {
                number: 1,
                revision: 1,
                resumes: false,
                models: Some(Box::new([MODEL])),
                later: None,
                extra: Box::default(),
                efforts: Box::new([held]),
                speeds: Box::default(),
            }]),
            catalogue: crate::tests::catalogue(),
        });
        let checked = restored.send(Event::Check);
        if refused {
            refusal(&checked, Refusal::Restore);
            let Some(RestoreFailure { key: Key::Live(DUE), cause: C::LlmChoice { why: Why::Effort, .. } }) =
                restored.domain.restore_failure()
            else {
                panic!("saved effort refused")
            };
        } else {
            assert_eq!(checked, []);
            assert!(restored.domain.checked());
        }
    }
}

#[test]
fn an_unbound_choice_with_no_effort_can_keep_the_held_default() {
    let mut source = one_task();
    let Some(Stored::Live(row)) = source.stored.get_mut(&Key::Live(DUE)) else { panic!("row") };
    let main = crate::ModelEffort { model: 0, effort: None, speed: None };
    row.agent_mut().expect("agent fixture").llm =
        Some(crate::LlmChoice { main: Some(main), subagents: Some(Box::default()), later: None, account: None });
    let mut restored = cold(&source);
    restored.send(Event::Charters {
        newest: 2,
        charters: Box::new([crate::CharterModels {
            number: 1,
            revision: 1,
            resumes: false,
            models: Some(Box::new([0])),
            later: None,
            extra: Box::default(),
            efforts: Box::new([super::super::effort_levels(&[b"low"])]),
            speeds: Box::default(),
        }]),
        catalogue: crate::tests::catalogue(),
    });
    let [Request::Save { record: Stored::Live(row) }] = &*restored.send(Event::Check) else { panic!("one hot save") };
    assert_eq!(row.effort_names(), Some(&[saved(0, None, None, true)][..]));
    assert_eq!(restored.send(Event::Check), []);
}
