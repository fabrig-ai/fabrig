use jig_domain_tasks::{
    self as tasks, Active, AuthorityExecutor, Contract, Domain, End, Event, Funder, Grant, Hold, Last, Limits,
    Parameter, Party, Pattern, Request, Stored, TaskResult, Verdict,
};
use jig_tasks_world::{LIMITS, PERSON, PERSON_PARTY, task};
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
use skein_world::domain::heap::Meter;

struct Measured {
    d: Domain,
    env: Env<Limits>,
    out: Queue<Request>,
    serial: u64,
    refused: bool,
}

impl Measured {
    fn new(limits: &Limits) -> Measured {
        let limits = *limits;
        let out = Queue::uncapped();
        let d = jig_tasks_world::domain(&limits, 1);
        Measured { d, env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, out, serial: 0, refused: false }
    }

    fn to(&mut self) -> ReplyTo {
        self.serial += 1;
        ReplyTo::new(Token::new(self.serial))
    }

    fn event(&mut self, event: Event) {
        tasks::step(&mut self.d, &self.env, event, &mut self.out);
        let _history = self.d.capacity_refusals();
        self.refused = false;
        while let Some(request) = self.out.pop() {
            self.refused |= matches!(request, Request::Refused { .. });
            drop(request);
        }

        self.d.reclaim();
    }

    fn bootstrap(&mut self) {
        self.event(Event::Check);
        self.event(Event::Restored);
        for period in [0, 7] {
            let reply_to = self.to();
            self.event(Event::OpenPeriod { reply_to, project: 1, period, budget: 100_000 });
        }
        let reply_to = self.to();
        self.event(Event::CarvePool { reply_to, project: 1, person: PERSON, period: 7, budget: 100_000 });
    }

    fn fire(&mut self) {
        self.env.now = self.env.now.saturating_add(skein_lib::Duration::from_secs(1));
        self.env.wall = Wall::from_nanos(self.env.now.as_nanos());
        tasks::fire(&mut self.d, &self.env, &mut self.out);
        while let Some(request) = self.out.pop() {
            drop(request);
        }

        self.d.reclaim();
    }

    fn claim(&mut self, number: u64) {
        let reply_to = self.to();
        self.event(Event::Prepare { reply_to, task: number });
        let reply_to = self.to();
        self.event(Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            offered: jig_domain_tasks::Reasons::ALL,
            reasons: jig_domain_tasks::Reasons::FIRST,
            account: None,
            reply_to,
            task: number,
            attempt: number,
            resumed: false,
            budget: 100,
            writes: Box::new([]),
        });
        self.event(Event::Started { task: number, attempt: number });
    }
}

#[test]
fn saturated_payloads_graph_backoff_held_closing_retirement_and_restore_fit() {
    measure_saturated_payloads_graph_backoff_held_closing_retirement_and_restore_fit();
}

#[expect(clippy::too_many_lines, reason = "one allocation family fills task payloads and every graph phase")]
fn measure_saturated_payloads_graph_backoff_held_closing_retirement_and_restore_fit() {
    let scenario_meter = Meter::new();
    scenario_meter.start();
    for l in [
        Limits {
            tasks: 4,
            tree_tasks: 4,
            depth: 2,
            delegates: 3,
            batch: 4,
            dependencies: 3,
            inputs: 4,
            parameters: 4,
            ..LIMITS
        },
        Limits {
            tasks: 1,
            tree_tasks: 1,
            depth: 0,
            delegates: 0,
            batch: 1,
            dependencies: 0,
            inputs: 1,
            parameters: 1,
            facts: 0,
            ..LIMITS
        },
    ] {
        let mut m = Measured::new(&l);
        m.bootstrap();
        let batch = (1..=u64::from(l.tasks))
            .map(|number| {
                let mut new = filled(&l, number);
                new.funder = Funder::Pool { project: 1, person: PERSON, period: 7 };
                new
            })
            .collect::<Vec<_>>();
        let reply_to = m.to();
        m.event(Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to,
            creator: Party::Person(1),
            batch: batch.into_boxed_slice(),
        });
        assert!(!m.refused);
        for _ in 0..=l.room_refusals {
            let reply_to = m.to();
            m.event(Event::Make {
                reads_project: false,
                maker: None,
                places: Box::new([]),
                reply_to,
                creator: Party::Person(1),
                batch: Box::new([filled(&l, 100)]),
            });
            assert!(m.refused);
        }
        assert_eq!(m.d.capacity_refusals().len(), l.room_refusals);
        assert_eq!(m.d.capacity_refusals_lost(), 1);
        for number in 1..=u64::from(l.tasks) {
            m.claim(number);
            let reply_to = m.to();
            m.event(Event::Activation {
                reads_project: false,
                saved: None,
                reply_to,
                task: number,
                attempt: number,
                end: End::Refused,
                cause: tasks::Cause::Unpriced,
                stopped: jig_domain_tasks::RunStop::empty(),
            });
            m.fire();
            let reply_to = m.to();
            m.event(Event::Prepare { reply_to, task: number });
            let reply_to = m.to();
            m.event(Event::Claim {
                sources: None,
                fresh: None,
                session_end: None,
                offered: jig_domain_tasks::Reasons::ALL,
                reasons: jig_domain_tasks::Reasons::FIRST,
                account: None,
                reply_to,
                task: number,
                attempt: number + 10,
                resumed: false,
                budget: 100,
                writes: Box::new([]),
            });
            let reply_to = m.to();
            m.event(Event::Turn {
                refused: Box::new([]),
                reply_to,
                task: number,
                attempt: number + 10,
                turn: 1,
                read: None,
                offered: None,
                outstanding: Box::new([]),
                holding_offers: Box::new([]),
                cumulative: 7,
            });
            for turn in 2..=l.inbox_messages {
                let reply_to = m.to();
                m.event(Event::Turn {
                    refused: Box::new([]),
                    reply_to,
                    task: number,
                    attempt: number + 10,
                    turn,
                    read: None,
                    offered: None,
                    outstanding: Box::new([]),
                    holding_offers: Box::new([]),
                    cumulative: 7,
                });
                assert!(!m.refused);
            }
            assert_eq!(m.d.task(number).expect("live task").replies().len(), l.inbox_messages as usize);
            let reply_to = m.to();
            m.event(Event::Activation {
                reads_project: false,
                saved: None,
                reply_to,
                task: number,
                attempt: number + 10,
                end: End::Finished {
                    result: TaskResult::Verdict {
                        raised: Box::new([]),
                        fields: Box::new([]),
                        code: 0,
                        words: vec![1; l.result_bytes as usize].into_boxed_slice(),
                    },
                    cancel_delegates: false,
                },
                cause: tasks::Cause::Priced { cumulative: 10 },
                stopped: jig_domain_tasks::RunStop::empty(),
            });
            let mut remaining = l.hold_bytes as usize;
            let mut path = Vec::new();
            for segment in 0..l.hold_segments {
                let length = if segment + 1 == l.hold_segments { remaining } else { remaining / 2 };
                path.push(vec![1; length].into_boxed_slice());
                remaining -= length;
            }
            m.event(Event::HoldFrom {
                task: number,
                why: Hold::Drift,
                source: Box::new(tasks::HoldSource::Resource(tasks::Name {
                    connector: 1,
                    path: path.into_boxed_slice(),
                })),
            });
            assert!(matches!(
                &m.d.task(number).expect("live held task").phase,
                tasks::Phase::Held { source: Some(_), .. }
            ));
            m.event(Event::HoldTask { task: number, why: Hold::Effects });
            m.event(Event::EffectsSettled { task: number });
            m.event(Event::Settled { task: number });
        }
    }
    let peak = scenario_meter.end().peak();
    eprintln!("saturated_payloads_graph_backoff_held_closing_retirement_and_restore_fit heap_peak_bytes={peak}");
}

#[test]
fn full_delegate_tree_dependency_edges_and_cold_restored_claims_fit() {
    measure_full_delegate_tree_dependency_edges_and_cold_restored_claims_fit();
}

fn measure_full_delegate_tree_dependency_edges_and_cold_restored_claims_fit() {
    const RESTORED_TASK: u64 = 10;
    let scenario_meter = Meter::new();
    scenario_meter.start();
    let l = Limits { tasks: 4, tree_tasks: 4, delegates: 3, batch: 3, dependencies: 3, inputs: 0, ..LIMITS };
    let mut source = jig_tasks_world::World::new(2, l);
    source.make(Party::Person(1), vec![task(1, &[])]);
    source.claim_task(1);
    source.make(Party::Task(1), vec![task(2, &[]), task(3, &[2]), task(4, &[2, 3])]);
    source.claim_task(2);
    let mut m = Measured::new(&l);
    for row in source.records.values().filter(|row| row.key().live()) {
        m.event(Event::Restore { record: row.clone() });
    }
    m.event(Event::Check);
    assert!(m.d.checked());
    assert_eq!(m.d.restore_failure(), None);
    m.event(Event::Restored);
    let reply_to = m.to();
    m.event(Event::Activation {
        reads_project: false,
        saved: None,
        reply_to,
        task: 1,
        attempt: 1,
        end: End::Finished {
            result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) },
            cancel_delegates: true,
        },
        cause: tasks::Cause::Unpriced,
        stopped: jig_domain_tasks::RunStop::empty(),
    });
    let reply_to = m.to();
    m.event(Event::Activation {
        reads_project: false,
        reply_to,
        task: 2,
        attempt: 2,
        end: End::Parked,
        saved: None,
        cause: tasks::Cause::Unpriced,
        stopped: jig_domain_tasks::RunStop::empty(),
    });
    for task in [3, 4, 2, 1] {
        m.event(Event::EffectsSettled { task });
        m.event(Event::Settled { task });
    }
    assert!(!tasks::valid(&Limits { tasks: u32::MAX, ..l }, jig_domain_tasks::Kept { revisions: 4, versions: 8 }));
    let mut w = jig_tasks_world::World::new(3, l);
    w.make(Party::Person(1), vec![task(10, &[])]);
    w.finish_task(RESTORED_TASK);
    assert!(
        matches!(w.records.get(&tasks::Key::Ended(10)),Some(Stored::Ended(record)) if record.phase!=tasks::Phase::Active(Active::Due))
    );
    let peak = scenario_meter.end().peak();
    eprintln!("full_delegate_tree_dependency_edges_and_cold_restored_claims_fit heap_peak_bytes={peak}");
}

fn filled(limits: &Limits, number: u64) -> jig_domain_tasks::New {
    let limits = *limits;
    let mut new = task(number, &[]);
    new.spec.words = vec![1; skein_lib::length::usize_of(limits.spec_bytes)].into_boxed_slice();
    new.spec.parameters = vec![Parameter::Number { name: 1, value: 1 }; skein_lib::length::usize_of(limits.parameters)]
        .into_boxed_slice();

    new.contract = Contract::Verdict {
        choices: (0..limits.contract_choices)
            .map(|code| Verdict { code, words: limits.result_bytes, followups: 0, fields: Box::new([]) })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    };
    new.authority.grants = (0..limits.authority_grants)
        .map(|kind| Grant {
            connector: 0,
            kind: u16::try_from(kind).expect("small bound"),
            pattern: Pattern {
                segments: (0..limits.authority_segments)
                    .map(|_| Box::new([]) as Box<[u8]>)
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
                last: Last::Exact(if kind == 0 {
                    vec![1; skein_lib::length::usize_of(limits.authority_bytes)].into_boxed_slice()
                } else {
                    Box::new([])
                }),
            },
        })
        .collect::<Vec<_>>()
        .into_boxed_slice();
    new.authority.delegation.kinds =
        vec![AuthorityExecutor::Charter(1); skein_lib::length::usize_of(limits.executor_kinds)].into_boxed_slice();
    new
}

#[test]
fn saturated_finite_sources_and_oversized_refusals_fit_without_input_copies() {
    let l = Limits { tasks: 1, funders: 3, ..LIMITS };
    let mut m = Measured::new(&l);
    m.bootstrap();
    let reply_to = m.to();
    let mut new = task(1, &[]);
    new.funder = Funder::Pool { project: 1, person: PERSON, period: 7 };
    m.event(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to,
        creator: Party::Person(1),
        batch: Box::new([new]),
    });
    let reply_to = m.to();
    m.event(Event::OpenPeriod { reply_to, project: 1, period: 8, budget: 100 });
    let reply_to = m.to();
    m.event(Event::OpenPeriod { reply_to, project: 1, period: 9, budget: 100 });
    assert!(m.refused);
    m.claim(1);
    let reply_to = m.to();
    m.event(Event::Activation {
        reads_project: false,
        saved: None,
        reply_to,
        task: 1,
        attempt: 1,
        end: End::Finished {
            result: TaskResult::Report { raised: Box::new([]), words: vec![1; 1024].into_boxed_slice() },
            cancel_delegates: false,
        },
        cause: tasks::Cause::Priced { cumulative: 5 },
        stopped: jig_domain_tasks::RunStop::empty(),
    });
    assert!(m.refused);
    let reply_to = m.to();
    m.event(Event::Turn {
        refused: Box::new([]),
        reply_to,
        task: 1,
        attempt: 1,
        turn: 1,
        read: Some(1),
        offered: None,
        outstanding: Box::new([]),
        holding_offers: Box::new([]),
        cumulative: 5,
    });
    assert!(m.refused);
}

#[test]
fn borrowed_stored_bytes_matches_allocator_for_every_retained_row() {
    let mut world = jig_tasks_world::World::new(80, LIMITS);
    world.make(Party::Person(1), vec![task(1, &[])]);
    let mut record = world.record(1).clone();
    let new = filled(&LIMITS, 1);
    record.grace = Some(tasks::Grace {
        by: Party::Person(1),
        until: Wall::from_nanos(5),
        reason: b"finish".as_slice().into(),
        message: 1,
    });
    record.agent_mut().expect("agent task").refused = Box::new([1, 2]);
    record.questions = Box::new([tasks::QuestionCredit {
        number: 3,
        answerer: Party::Task(4),
        asked: Party::Task(4),
        line: 1,
        offer: None,
        passed: None,
    }]);
    record.spec = new.spec;
    record.spec.parameters = Box::new([
        Parameter::Bytes { name: 1, value: vec![1; 4096].into_boxed_slice() },
        Parameter::Number { name: 2, value: 5 },
        Parameter::Resource { name: 3, connector: 1, resource: 2 },
    ]);
    record.authority = new.authority;
    record.authority.grants[0].pattern.segments = Box::new([Box::new([1_u8, 2]) as Box<[u8]>, Box::new([3])]);
    record.authority.grants[1].pattern.last = Last::Open(Box::new([4, 5]));
    record.contract = new.contract;
    record.dependencies = Box::new([1, 2, 3]);
    record.waiting_on = Box::new([2, 3]);
    record.delegates = Box::new([4, 5]);
    record.agent_mut().expect("agent task").result_followups = Box::new([6, 7]);
    let ending = tasks::Ending::Cancelled {
        by: tasks::Party::Person(1),
        at: skein_lib::Wall::from_nanos(0),
        reason: Box::new([1, 2]),
        result: Some(TaskResult::Report { raised: Box::new([]), words: Box::new([3, 4, 5]) }),
    };
    record.phase = tasks::Phase::Held {
        was: tasks::Was::Closing(tasks::Closing { stage: tasks::Stage::Delegates, ending: ending.clone() }),
        why: Hold::Drift,
        source: Some(Box::new(tasks::HoldSource::Resource(tasks::Name {
            connector: 1,
            path: Box::new([Box::new([8, 9]), Box::new([10])]),
        }))),
    };
    record.escalation = tasks::Escalation::Rejected {
        revision: 1,
        by: tasks::EscalationDecider::Person(1),
        reason: Box::new([6, 7, 8, 9]),
    };
    let mut rows = world.records.values().cloned().collect::<Vec<_>>();
    rows.push(Stored::Live(Box::new(record.clone())));
    let mut preparation = record.clone();
    preparation.run_mut().expect("hosted fixture").retry_notice =
        Some(tasks::RetryNotice::Refused { count: 1, reason: Some(b"brief: no slot is free".as_slice().into()) });
    preparation.phase = tasks::Phase::Held {
        was: tasks::Was::Active(tasks::Active::Due),
        why: Hold::Failures(tasks::Class::Permanent),
        source: Some(Box::new(tasks::HoldSource::Preparation {
            words: b"brief: section cannot fit".as_slice().into(),
        })),
    };
    rows.push(Stored::Live(Box::new(preparation)));
    record.phase = tasks::Phase::Ended(ending);
    record.work = record.number;
    record.recipe = Some(b"start".as_slice().into());
    record.kept_recipes = Some(Box::new(tasks::WorkRecipes {
        name: b"review".as_slice().into(),
        source: Box::new([255, 0]),
        revision: 3,
        shown: "Révision".as_bytes().into(),
    }));
    rows.push(Stored::Summary(Box::new(tasks::TaskSummary::of(&record))));
    rows.push(Stored::Ended(Box::new(record)));
    for row in rows {
        let meter = Meter::new();
        let cloned = row.clone();
        let actual = meter.held();
        assert_eq!(tasks::stored_bytes(&cloned), Some(actual));
        assert_eq!(meter.held(), actual, "borrowed row measurement allocates nothing");
    }
}

#[test]
fn the_complete_maximum_recurring_batch_and_retained_ids_fit_the_owner_bound() {
    measure_the_complete_maximum_recurring_batch_and_retained_ids_fit_the_owner_bound();
}

fn measure_the_complete_maximum_recurring_batch_and_retained_ids_fit_the_owner_bound() {
    let scenario_meter = Meter::new();
    scenario_meter.start();
    let limits = Limits { tasks: 5, project_tasks: 5, tree_tasks: 5, depth: 2, delegates: 4, batch: 4, ..LIMITS };
    let mut measured = Measured::new(&limits);
    measured.event(Event::Check);
    measured.event(Event::Restored);
    let reply_to = measured.to();
    measured.event(Event::OpenPeriod { reply_to, project: 1, period: 7, budget: 100_000 });
    let mut template = Vec::new();
    for number in 1..=u64::from(limits.batch) {
        let mut member = task(number, &[]);
        member.numbers.budget = 10;
        member.authority.budget.spend = 10;
        template.push(member);
    }
    let mut master = task(1, &[]);
    master.executor = tasks::Executor::Procedure { connector: 1, code: 1 };
    master.numbers = tasks::Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 };
    master.funder = Funder::Period { project: 1, period: 7 };
    master.recurring = Some(Box::new(tasks::RecurringTemplate {
        key: 1,
        batch: template.into_boxed_slice(),
        overlap: tasks::RecurringOverlap::Skip,
    }));
    let reply_to = measured.to();
    measured.event(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to,
        creator: Party::Deployment { project: 1 },
        batch: Box::new([master]),
    });
    assert!(!measured.refused);
    measured.event(Event::TickRecurring { task: 1, period: 7 });
    measured.event(Event::RecurringBatch { task: 1, period: 7, numbers: Box::new([2, 3, 4, 5]) });
    assert_eq!(
        measured
            .d
            .task(1)
            .expect("recurring master live")
            .recurring()
            .expect("recurring template retained")
            .last_batch
            .as_ref(),
        [2, 3, 4, 5]
    );
    for number in 2..=5 {
        let reply_to = measured.to();
        measured.event(Event::Cancel {
            reply_to,
            by: Party::Task(1),
            operation: tasks::Cancel { task: number, reason: Box::new([]), grace: None, message: None },
        });
        measured.event(Event::EffectsSettled { task: number });
        measured.event(Event::Settled { task: number });
    }
    assert!(measured.d.task(1).expect("recurring master live").delegates.is_empty());
    assert_eq!(
        measured
            .d
            .task(1)
            .expect("recurring master live")
            .recurring()
            .expect("recurring template retained")
            .last_batch
            .as_ref(),
        [2, 3, 4, 5]
    );
    let peak = scenario_meter.end().peak();
    eprintln!("the_complete_maximum_recurring_batch_and_retained_ids_fit_the_owner_bound heap_peak_bytes={peak}");
}

#[test]
fn saturated_approval_states_parts_and_results_fit_the_owner_bound() {
    let l = LIMITS;
    let mut m = Measured::new(&l);
    m.bootstrap();
    let mut path = skein_lib::List::with_capacity(l.hold_segments);
    for _ in 0..l.hold_segments {
        path.push(vec![7; skein_lib::length::usize_of(l.hold_bytes / l.hold_segments)].into_boxed_slice())
            .expect("bounded path");
    }
    let batch = (1..=u64::from(l.tasks))
        .map(|number| {
            let mut new = filled(&l, number);
            new.executor = tasks::Executor::Person(tasks::PersonAddress::Person(PERSON));
            new.funder = Funder::Pool { project: 1, person: PERSON, period: 7 };
            new.contract = Contract::Approval {
                state: vec![5; skein_lib::length::usize_of(l.result_bytes)].into_boxed_slice(),
                part: tasks::Part {
                    connector: 1,
                    kind: tasks::PartKind::Resource,
                    key: tasks::PartKey::Path(path.clone()),
                },
            };
            new
        })
        .collect::<Vec<_>>();
    let reply_to = m.to();
    m.event(Event::Make {
        reads_project: false,
        maker: None,
        reply_to,
        creator: PERSON_PARTY,
        batch: batch[..skein_lib::length::usize_of(l.batch)].to_vec().into_boxed_slice(),
        places: Box::new([]),
    });
    assert!(!m.refused);
    for number in 1..=u64::from(l.batch) {
        let reply_to = m.to();
        m.event(Event::AnswerPerson {
            reply_to,
            task: number,
            person: PERSON,
            result: TaskResult::Approved {
                state: vec![5; skein_lib::length::usize_of(l.result_bytes)].into_boxed_slice(),
                words: Some(Box::new([])),
            },
        });
        assert!(!m.refused);
        m.event(Event::EffectsSettled { task: number });
        m.event(Event::Settled { task: number });
    }
    let approval = Contract::Approval {
        state: vec![5; skein_lib::length::usize_of(l.result_bytes + 1)].into_boxed_slice(),
        part: tasks::Part { connector: 1, kind: tasks::PartKind::Resource, key: tasks::PartKey::Number(1) },
    };
    assert!(!tasks::valid_contract(&l, &approval), "oversized whole state cannot be admitted");
}

#[test]
fn saturated_verdict_machine_field_arrays_fit_their_declared_owner_bound() {
    check_verdict_arrays(&LIMITS);
}

#[test]
fn verdict_field_arrays_fit_with_result_bytes_above_the_schema_ceiling() {
    check_verdict_arrays(&Limits {
        tasks: 1,
        project_tasks: 1,
        tree_tasks: 1,
        batch: 1,
        contract_choices: 1,
        result_bytes: 2048,
        ..LIMITS
    });
}

fn check_verdict_arrays(l: &Limits) {
    let mut measured = Measured::new(l);
    measured.bootstrap();
    let count = tasks::VERDICT_FIELDS.min(l.result_bytes);
    let rules: Box<[tasks::FieldRule]> = (0..count)
        .map(|name| tasks::FieldRule {
            name: if count <= 256 {
                Box::new([u8::try_from(name).expect("one-byte field name")])
            } else {
                Box::new(u16::try_from(name).expect("schema field count fits u16").to_be_bytes())
            },
            max: 0,
        })
        .collect();
    let fields: Box<[tasks::ResultField]> =
        rules.iter().map(|rule| tasks::ResultField { name: rule.name.clone(), value: Box::new([]) }).collect();
    let choices: Box<[tasks::Verdict]> = (0..l.contract_choices)
        .map(|code| tasks::Verdict { code, words: 0, followups: 0, fields: rules.clone() })
        .collect();
    let batch: Box<[tasks::New]> = (1..=u64::from(l.batch))
        .map(|number| {
            let mut new = filled(l, number);
            new.executor = tasks::Executor::Person(tasks::PersonAddress::Person(PERSON));
            new.funder = Funder::Pool { project: 1, person: PERSON, period: 7 };
            new.contract = Contract::Verdict { choices: choices.clone() };
            new
        })
        .collect();
    let reply_to = measured.to();
    measured.event(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to,
        creator: PERSON_PARTY,
        batch,
    });
    assert!(!measured.refused);
    for task in 1..=u64::from(l.batch) {
        let reply_to = measured.to();
        measured.event(Event::AnswerPerson {
            reply_to,
            task,
            person: PERSON,
            result: TaskResult::Verdict { raised: Box::new([]), code: 0, words: Box::new([]), fields: fields.clone() },
        });
        assert!(!measured.refused);
        measured.event(Event::EffectsSettled { task });
        measured.event(Event::Settled { task });
    }
}

#[test]
fn a_wide_back_walk_with_ancestors_and_dependents_fits_its_priced_scratch() {
    const ROOT: u64 = 1;
    const MIDDLE: u64 = 2;
    const SOURCE: u64 = 3;
    const FIRST_LEAF: u64 = 10;
    const PROPOSED: u64 = 18;
    const WIDTH: u64 = 8;
    let limits =
        Limits { tasks: 24, tree_tasks: 24, project_tasks: 24, inbox_messages: 16, inbox_bytes: 512, ..LIMITS };
    let mut measured = Measured::new(&limits);
    measured.bootstrap();
    let reply_to = measured.to();
    measured.event(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to,
        creator: PERSON_PARTY,
        batch: Box::new([pool_task(ROOT, &[])]),
    });
    let batch = (MIDDLE..FIRST_LEAF).map(|number| pool_task(number, &[])).collect();
    let reply_to = measured.to();
    measured.event(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to,
        creator: Party::Task(ROOT),
        batch,
    });
    for sibling in SOURCE..FIRST_LEAF {
        let reply_to = measured.to();
        measured.event(Event::Introduce { reply_to, by: ROOT, left: MIDDLE, right: sibling });
    }
    let dependencies: Vec<_> = (SOURCE..FIRST_LEAF).collect();
    let batch = (FIRST_LEAF..FIRST_LEAF + WIDTH).map(|number| pool_task(number, &dependencies)).collect();
    let reply_to = measured.to();
    measured.event(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to,
        creator: Party::Task(MIDDLE),
        batch,
    });
    let reply_to = measured.to();
    measured.event(Event::Introduce { reply_to, by: MIDDLE, left: SOURCE, right: FIRST_LEAF });
    let reply_to = measured.to();
    measured.event(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to,
        creator: Party::Task(SOURCE),
        batch: Box::new([pool_task(PROPOSED, &[FIRST_LEAF])]),
    });
    assert!(measured.refused, "the creator's eight waiting dependents close the proposed circle");
    let width = usize::try_from(WIDTH).expect("small tree width");
    assert_eq!(measured.d.task(ROOT).expect("root").delegates.len(), width);
    assert_eq!(measured.d.task(MIDDLE).expect("middle").delegates.len(), width);
}

#[test]
fn retained_root_holds_and_new_live_holds_fit_the_index_together() {
    const ROOT: u64 = 1;
    const LIVE_CHILD: u64 = 5;
    const LIVE_TASKS: u32 = 3;
    let limits = Limits { tasks: LIVE_TASKS, holdings: 1, tree_tasks: 6, ..LIMITS };
    let mut world = jig_tasks_world::World::new(321, limits);
    let kind = tasks::ResourceKind { kind: 1, hold: tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits } };
    world.configure_holds(1, vec![kind]);
    world.make(PERSON_PARTY, vec![task(ROOT, &[])]);
    for child in 2..=LIVE_CHILD {
        let holding = tasks::Holding::Write {
            resource: tasks::Name {
                connector: 1,
                path: Box::new([Box::new([u8::try_from(child).expect("small task identity")])]),
            },
            kind: 1,
            idle_bound: None,
        };
        let mut new = task(child, &[]);
        new.holdings = Box::new([holding.clone()]);
        world.make(Party::Task(ROOT), vec![new]);
        if child == LIVE_CHILD {
            break;
        }
        world.claim_task(child);
        world.terminal(
            child,
            End::Finished { result: TaskResult::Failure { reason: Box::new([1]) }, cancel_delegates: false },
        );
        world.settle_effects(child);
        world.send(Event::Retained { task: child, root: ROOT, holding });
        world.release(child);
    }
    let mut measured = Measured::new(&limits);
    measured.event(Event::Kinds { connector: 1, kinds: Box::new([kind]) });
    for row in world.records.values().filter(|row| row.key().live()) {
        measured.event(Event::Restore { record: row.clone() });
    }
    measured.event(Event::Check);
    measured.event(Event::Restored);
    assert_eq!(measured.d.task(ROOT).expect("retaining root").holdings.len(), LIVE_TASKS as usize);
    assert!(measured.d.task(LIVE_CHILD).expect("new child").holds_taken);
}

fn pool_task(number: u64, dependencies: &[u64]) -> tasks::New {
    let mut new = task(number, dependencies);
    new.funder = Funder::Pool { project: 1, person: PERSON, period: 7 };
    new
}

#[test]
fn saturated_placed_records_reasons_and_exemptions_fit_and_measure_exactly() {
    measure_saturated_placed_records_reasons_and_exemptions_fit_and_measure_exactly();
}

fn measure_saturated_placed_records_reasons_and_exemptions_fit_and_measure_exactly() {
    let scenario_meter = Meter::new();
    scenario_meter.start();
    let limits =
        Limits { tasks: 4, placed_holds: 4, project_placed_holds: 4, party_placed_holds: 4, exemptions: 3, ..LIMITS };
    let mut source = jig_tasks_world::World::new(322, limits);
    source.make(Party::Person(1), vec![task(1, &[])]);
    source.make(Party::Task(1), vec![task(2, &[]), task(3, &[]), task(4, &[])]);
    for number in 100..104 {
        let reply_to = source.to();
        source.send(Event::Place {
            reply_to,
            hold: tasks::PlacedHold {
                number,
                project: 1,
                owner: tasks::Owner::Party { person: 1 },
                mode: tasks::Mode::Stop,
                scope: tasks::Scope::Subtree { task: 1 },
                reason: vec![1; limits.message_bytes as usize].into_boxed_slice(),
                placed_at: 0,
                revision: 1,
                exempt: Box::new([]),
                lifted: false,
            },
        });
    }
    for task in 2..=4 {
        for _ in 100..104 {
            let reply_to = source.to();
            source.send(Event::Release {
                reply_to,
                by: Party::Person(1),
                operation: tasks::Release { task, revision: None, again: None, message: None },
            });
        }
    }
    let mut measured = Measured::new(&limits);
    for row in source.records.values().filter(|row| row.key().live()) {
        measured.event(Event::Restore { record: row.clone() });
        if let Stored::PlacedHold(hold) = row {
            assert_eq!(hold.exempt.len(), limits.exemptions as usize);
            let meter = Meter::new();
            let cloned = row.clone();
            assert_eq!(tasks::stored_bytes(&cloned), Some(meter.held()));
        }
    }
    measured.event(Event::Check);
    measured.event(Event::Restored);
    let revision = measured.d.placed_hold(100).expect("restored hold").revision;
    let reply_to = measured.to();
    measured.event(Event::Lift { reply_to, by: Party::Person(1), hold: 100, revision, with_tasks: true });
    assert!(!measured.refused);
    let peak = scenario_meter.end().peak();
    eprintln!("saturated_placed_records_reasons_and_exemptions_fit_and_measure_exactly heap_peak_bytes={peak}");
}
