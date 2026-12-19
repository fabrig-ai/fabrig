use jig_domain_tasks::{self as tasks, Contract, Event, Executor, Party, PersonAddress, Phase, TaskResult, Verdict};
use jig_tasks_world::{
    LIMITS, PERSON, PERSON_PARTY, PERSON_REPORT_LIMITS, Reply, World, person_report as report_task, task,
};

fn response(world: &mut World, event: impl FnOnce(skein_lib::ReplyTo) -> Event) -> Reply {
    let reply_to = world.to();
    world.send(event(reply_to));
    world.replies.last_key_value().expect("terminal reply").1.clone()
}

fn notified(world: &World, task: u64) -> &tasks::ActivityLine {
    world
        .records
        .values()
        .find_map(|record| match record {
            tasks::Stored::Activity(line) if line.task == task && matches!(line.line, tasks::Line::Notified { .. }) => {
                Some(line)
            }
            tasks::Stored::Activity(_)
            | tasks::Stored::Attempt(_)
            | tasks::Stored::Hold(_)
            | tasks::Stored::PersonProposal(_)
            | tasks::Stored::History(_)
            | tasks::Stored::Timeline(_)
            | tasks::Stored::Live(_)
            | tasks::Stored::Ended(_)
            | tasks::Stored::Summary(_)
            | tasks::Stored::Retention(_)
            | tasks::Stored::Work(_)
            | tasks::Stored::LiveCold { .. }
            | tasks::Stored::Stub(_)
            | tasks::Stored::Ledger(_)
            | tasks::Stored::Writer(_)
            | tasks::Stored::Result(_)
            | tasks::Stored::EndedByParty(_)
            | tasks::Stored::EndedByProject(_)
            | tasks::Stored::EndedWorkByProject(_)
            | tasks::Stored::EndedTrackedByProject(_)
            | tasks::Stored::EndedDelegate(_)
            | tasks::Stored::Delegate(_)
            | tasks::Stored::Update(_)
            | tasks::Stored::Pool(_)
            | tasks::Stored::ClosedLedger(_)
            | tasks::Stored::PlacedHold(_)
            | tasks::Stored::DecidedProposal(_) => None,
        })
        .expect("immutable outward notification")
}

const RECIPIENT: u64 = 10;
const REPORT_ROLE: u32 = 7;
const RECIPIENTS: [PersonAddress; 2] = [PersonAddress::Person(RECIPIENT), PersonAddress::Role(REPORT_ROLE)];
const REPORT_TASK: u64 = 7;
const SIBLING: u64 = 6;
// jig's people design sets the floor; this world leaves room above it.
const FLOOR: u32 = 256;
const REPORT_LIMITS: tasks::Limits = tasks::Limits { result_bytes: FLOOR * 2, ..LIMITS };
const REPORT_TOO_LARGE: u32 = REPORT_LIMITS.result_bytes + 1;
const REPORT_BELOW_FLOOR: u32 = FLOOR - 1;
const EMPTY_REPORT: u32 = 0;
const ONE_BYTE_REPORT: u32 = 1;

fn person_report(number: u64, address: PersonAddress, words: u32) -> tasks::New {
    let mut new = task(number, &[]);
    new.executor = Executor::Person(address);
    new.contract = Contract::Report { words };
    new
}

#[test]
fn a_person_report_outside_its_bounds_refuses_the_whole_batch() {
    for address in RECIPIENTS {
        for words in [EMPTY_REPORT, ONE_BYTE_REPORT, REPORT_BELOW_FLOOR, REPORT_TOO_LARGE] {
            for sibling in [None, Some(SIBLING)] {
                let mut world = World::new(225, REPORT_LIMITS);
                let before = world.records.clone();
                let mut batch: Vec<_> =
                    sibling.map(|number| person_report(number, address, FLOOR)).into_iter().collect();
                batch.push(person_report(REPORT_TASK, address, words));
                let reply_to = world.to();
                world.stage(Event::Make {
                    reads_project: false,
                    reply_to,
                    maker: None,
                    places: Box::new([]),
                    creator: PERSON_PARTY,
                    batch: batch.into_boxed_slice(),
                });
                let [tasks::Request::Refused { problem, .. }] = world.staged_requests() else {
                    panic!("a refused batch publishes no task, person inbox entry or news");
                };
                assert_eq!(problem, &tasks::Problem::new(Some(REPORT_TASK), tasks::Refusal::Contract));
                world.durable();
                world.deliver();
                assert_eq!(world.records, before, "no member of the batch is stored");
            }
        }
    }
}

#[test]
fn person_and_role_reports_at_the_bounds_are_answerable() {
    for address in RECIPIENTS {
        for words in [FLOOR, REPORT_LIMITS.result_bytes] {
            let mut world = World::new(226, REPORT_LIMITS);
            assert_eq!(
                world.make(PERSON_PARTY, vec![person_report(REPORT_TASK, address, words)]),
                Reply::Made(vec![REPORT_TASK])
            );
            if matches!(address, PersonAddress::Role(_)) {
                assert_eq!(
                    response(&mut world, |reply_to| Event::TakePerson {
                        reply_to,
                        task: REPORT_TASK,
                        person: RECIPIENT
                    }),
                    Reply::Done
                );
            }
            let result = TaskResult::Report {
                raised: Box::new([]),
                words: vec![b'x'; usize::try_from(words).expect("result bound fits usize")].into_boxed_slice(),
            };
            assert_eq!(
                response(&mut world, |reply_to| Event::AnswerPerson {
                    reply_to,
                    task: REPORT_TASK,
                    person: RECIPIENT,
                    result: result.clone(),
                }),
                Reply::Done
            );
            world.settle(REPORT_TASK);
            assert_eq!(world.results[&REPORT_TASK], tasks::Ending::Done(result));
        }
    }
}

#[test]
fn a_persons_zero_word_verdict_is_answered_by_its_code() {
    let mut world = World::new(227, LIMITS);
    let mut new = task(1, &[]);
    new.executor = Executor::Person(PersonAddress::Person(10));
    new.contract =
        Contract::Verdict { choices: Box::new([Verdict { fields: Box::new([]), code: 2, words: 0, followups: 0 }]) };
    assert_eq!(world.make(PERSON_PARTY, vec![new]), Reply::Made(vec![1]));
    let result = TaskResult::Verdict { raised: Box::new([]), fields: Box::new([]), code: 2, words: Box::new([]) };
    assert_eq!(
        response(&mut world, |reply_to| Event::AnswerPerson { reply_to, task: 1, person: 10, result: result.clone() }),
        Reply::Done
    );
    world.settle(1);
    assert_eq!(world.results[&1], tasks::Ending::Done(result));
}

#[test]
fn a_reason_past_its_choice_is_refused_and_the_task_stays_live() {
    const BOUND: u32 = 128;
    let mut world = World::new(229, REPORT_LIMITS);
    let mut new = task(1, &[]);
    new.executor = Executor::Person(PersonAddress::Person(10));
    new.contract = Contract::Verdict {
        choices: Box::new([Verdict { fields: Box::new([]), code: 1, words: BOUND, followups: 0 }]),
    };
    assert_eq!(world.make(PERSON_PARTY, vec![new]), Reply::Made(vec![1]));
    let choose = |words: u32| TaskResult::Verdict {
        raised: Box::new([]),
        fields: Box::new([]),
        code: 1,
        words: vec![b'x'; usize::try_from(words).expect("a bound fits usize")].into_boxed_slice(),
    };
    let before = world.records.clone();
    let reply = response(&mut world, |reply_to| Event::AnswerPerson {
        reply_to,
        task: 1,
        person: 10,
        result: choose(BOUND + 1),
    });
    assert!(matches!(reply, Reply::Refused(_)), "a reason past the bound is refused: {reply:?}");
    assert_eq!(world.records, before, "the refusal changes nothing");
    assert_eq!(world.record(1).phase, Phase::Active(tasks::Active::Due), "the task still waits");
    assert_eq!(
        response(&mut world, |reply_to| Event::AnswerPerson { reply_to, task: 1, person: 10, result: choose(BOUND) }),
        Reply::Done,
        "a reason of exactly the bound is taken"
    );
    world.settle(1);
    assert_eq!(world.results[&1], tasks::Ending::Done(choose(BOUND)));
}

#[test]
fn an_agents_zero_word_report_is_admitted() {
    for words in [EMPTY_REPORT, ONE_BYTE_REPORT] {
        let mut world = World::new(228, LIMITS);
        let mut new = task(REPORT_TASK, &[]);
        new.contract = Contract::Report { words };
        assert_eq!(world.make(PERSON_PARTY, vec![new]), Reply::Made(vec![REPORT_TASK]));
        assert_eq!(world.record(REPORT_TASK).contract, Contract::Report { words });
    }
}

#[test]
fn a_person_task_is_taken_handed_back_and_answered() {
    let mut world = World::new(220, LIMITS);
    let mut new = task(1, &[]);
    new.executor = Executor::Person(PersonAddress::Role(7));
    new.contract = Contract::Verdict {
        choices: Box::new([
            Verdict { fields: Box::new([]), code: 1, words: 8, followups: 0 },
            Verdict { fields: Box::new([]), code: 2, words: 8, followups: 0 },
        ]),
    };
    assert_eq!(world.make(PERSON_PARTY, vec![new]), Reply::Made(vec![1]));
    assert_eq!(world.record(1).phase, Phase::Active(tasks::Active::Due));
    assert!(!world.activations.contains(&1), "a person task does not claim a worker");

    assert_eq!(response(&mut world, |reply_to| Event::TakePerson { reply_to, task: 1, person: 10 }), Reply::Done);
    assert_eq!(world.record(1).taken_by(), Some(10));
    assert!(matches!(
        response(&mut world, |reply_to| Event::TakePerson { reply_to, task: 1, person: 11 }),
        Reply::Refused(_)
    ));
    world.restart();
    assert_eq!(world.record(1).taken_by(), Some(10));
    assert_eq!(response(&mut world, |reply_to| Event::HandBackPerson { reply_to, task: 1, person: 10 }), Reply::Done);
    assert_eq!(world.record(1).taken_by(), None);
    assert_eq!(response(&mut world, |reply_to| Event::TakePerson { reply_to, task: 1, person: 11 }), Reply::Done);
    assert!(matches!(
        response(&mut world, |reply_to| Event::AnswerPerson {
            reply_to,
            task: 1,
            person: 11,
            result: TaskResult::Verdict { raised: Box::new([]), fields: Box::new([]), code: 3, words: Box::new([]) },
        }),
        Reply::Refused(_)
    ));
    assert_eq!(
        response(&mut world, |reply_to| Event::AnswerPerson {
            reply_to,
            task: 1,
            person: 11,
            result: TaskResult::Verdict { raised: Box::new([]), fields: Box::new([]), code: 2, words: Box::new([1]) },
        }),
        Reply::Done
    );
    world.settle(1);
    assert!(matches!(world.results[&1], tasks::Ending::Done(TaskResult::Verdict { code: 2, .. })));
}

#[test]
fn a_direct_person_task_accepts_only_its_addressees_answer() {
    let mut limits = PERSON_REPORT_LIMITS;
    limits.person_stall = skein_lib::Duration::from_secs(1);
    let mut world = World::new(221, limits);
    let new = report_task(1, &[], PersonAddress::Person(RECIPIENT));
    assert_eq!(world.make(PERSON_PARTY, vec![new]), Reply::Made(vec![1]));
    world.elapse(skein_lib::Duration::from_secs(1));
    let notice =
        world.record(1).person_wait().expect("answerable wait").notice.expect("personal requester was notified");
    let tasks::Line::Notified { recipient, word } = &notified(&world, 1).line else { panic!() };
    assert_eq!(*recipient, PERSON_PARTY);
    assert_eq!(word.number, notice.message);
    assert_eq!(word.kind, tasks::MessageKind::PersonStalled { task: 1 });
    assert_eq!(notified(&world, 1).position, notice.activity);
    assert!(matches!(
        response(&mut world, |reply_to| Event::AnswerPerson {
            reply_to,
            task: 1,
            person: 11,
            result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) },
        }),
        Reply::Refused(_)
    ));
    assert_eq!(
        response(&mut world, |reply_to| Event::AnswerPerson {
            reply_to,
            task: 1,
            person: 10,
            result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) },
        }),
        Reply::Done
    );
    world.settle(1);
    assert!(matches!(world.results[&1], tasks::Ending::Done(TaskResult::Report { .. })));
    world.restart();
    assert_eq!(notified(&world, 1).at, notice.at, "a person can read the notice after the waiting entry clears");
}

#[test]
fn a_persons_wait_starts_after_dependencies_and_notifies_its_requester_once_across_restart() {
    let mut limits = PERSON_REPORT_LIMITS;
    limits.person_stall = skein_lib::Duration::from_secs(10);
    let mut world = World::new(224, limits);
    assert_eq!(world.make(PERSON_PARTY, vec![task(1, &[])]), Reply::Made(vec![1]));
    let person = report_task(2, &[3], PersonAddress::Role(REPORT_ROLE));
    assert_eq!(world.make(Party::Task(1), vec![person, task(3, &[])]), Reply::Made(vec![2, 3]));
    assert_eq!(world.record(2).person_wait(), None);
    world.elapse(skein_lib::Duration::from_secs(5));
    world.claim_fresh(3);
    world.finish(3);
    world.settle(3);
    let wait = world.record(2).person_wait().expect("person becomes answerable after its dependency");
    assert_eq!(wait.since, skein_lib::Wall::from_nanos(5_000_000_000));
    assert_eq!(wait.deadline, skein_lib::Wall::from_nanos(15_000_000_000));
    assert_eq!(wait.stall, limits.person_stall);
    assert_eq!(wait.notice, None);
    world.send(Event::PersonStallNotice { task: 2, message: Some(100), offer: None });
    assert_eq!(world.record(2).person_wait(), Some(wait), "a premature root notice cannot shorten the wait");
    world.elapse(skein_lib::Duration::from_secs(9));
    world.restart();
    assert_eq!(response(&mut world, |reply_to| Event::TakePerson { reply_to, task: 2, person: 10 }), Reply::Done);
    assert_eq!(response(&mut world, |reply_to| Event::HandBackPerson { reply_to, task: 2, person: 10 }), Reply::Done);
    assert_eq!(world.record(2).person_wait(), Some(wait), "claims do not restart the question");
    response(&mut world, |reply_to| Event::Place {
        reply_to,
        hold: tasks::PlacedHold {
            number: 91,
            project: 1,
            owner: tasks::Owner::Party { person: PERSON },
            mode: tasks::Mode::Stop,
            scope: tasks::Scope::Subtree { task: 2 },
            reason: Box::from(b"Parked".as_slice()),
            placed_at: 0,
            revision: 1,
            exempt: Box::new([]),
            lifted: false,
        },
    });
    world.elapse(skein_lib::Duration::from_secs(1));
    assert_eq!(world.record(2).person_wait(), Some(wait), "held tasks do not send a stall notice");
    world.restart();
    assert_eq!(
        response(&mut world, |reply_to| Event::Release {
            reply_to,
            by: PERSON_PARTY,
            operation: tasks::Release { task: 2, revision: None, again: None, message: None }
        }),
        Reply::Done
    );
    world.elapse(skein_lib::Duration::ZERO);
    let noticed = world.record(2).person_wait().expect("waiting facts retained");
    let notice = noticed.notice.expect("deadline issued a notice");
    assert_eq!(notice.at, wait.deadline);
    let delivered: Vec<_> = world
        .record(1)
        .inbox
        .iter()
        .filter(|word| word.kind == tasks::MessageKind::PersonStalled { task: 2 })
        .collect();
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].number, notice.message);
    let tasks::Line::Notified { recipient, word } = &notified(&world, 2).line else { panic!() };
    assert_eq!(*recipient, Party::Task(1));
    assert_eq!(word, delivered[0]);
    assert_eq!(notified(&world, 2).position, notice.activity);
    assert!(
        world.records.values().any(|record| matches!(record,
            tasks::Stored::Activity(tasks::ActivityLine { task: 1, line: tasks::Line::Heard(news), .. })
                if news.number == notice.message
        )),
        "requester activity retains the admitted news"
    );
    world.restart();
    world.elapse(skein_lib::Duration::from_secs(1));
    assert_eq!(world.record(2).person_wait(), Some(noticed));
    assert_eq!(
        world.record(1).inbox.iter().filter(|word| word.kind == tasks::MessageKind::PersonStalled { task: 2 }).count(),
        1
    );
}

const HOUR: skein_lib::Duration = skein_lib::Duration::from_secs(3600);
const HALF_HOUR: skein_lib::Duration = skein_lib::Duration::from_secs(1800);
const ADDRESSEE: PersonAddress = PersonAddress::Person(6);
const REQUESTER: PersonAddress = PersonAddress::Person(PERSON);
const POLICY_ROLE: PersonAddress = PersonAddress::Role(7);

fn a_person_delegate(seed: u64, last: Option<PersonAddress>) -> World {
    let mut world = World::new(seed, tasks::Limits { person_stall: HOUR, ..PERSON_REPORT_LIMITS });
    world.person_stall_route = [Some(REQUESTER), last];
    assert_eq!(world.make(PERSON_PARTY, vec![task(1, &[])]), Reply::Made(vec![1]));
    let child = report_task(2, &[], ADDRESSEE);
    assert_eq!(world.make(Party::Task(1), vec![child]), Reply::Made(vec![2]));
    world
}

#[test]
fn person_stalls_pass_from_the_offer_time_and_stop_at_the_last_holder() {
    for last in [Some(POLICY_ROLE), None] {
        let mut world = a_person_delegate(235, last);
        assert_eq!(world.record(2).person_wait().unwrap().offer, None);
        world.elapse(HOUR);
        let offered = world.record(2).person_wait().unwrap();
        assert_eq!(offered.offer, Some(tasks::PersonOffer { holder: REQUESTER, since: world.env.wall }));
        assert_eq!(offered.notice.unwrap().at, world.env.wall);
        assert_eq!(world.record(2).executor(), Executor::Person(ADDRESSEE));
        let onward = world.env.now.saturating_add(HOUR);
        world.elapse(HALF_HOUR);
        world.restart();
        assert_eq!(world.record(2).person_wait(), Some(offered));
        assert_eq!(world.next_deadline(), Some(onward), "restore projects the offer's own clock");
        world.elapse(HALF_HOUR);
        let final_wait = world.record(2).person_wait().unwrap();
        let last_offer =
            last.map_or(offered.offer, |holder| Some(tasks::PersonOffer { holder, since: world.env.wall }));
        assert_eq!(final_wait.offer, last_offer);
        assert_eq!(final_wait.notice, offered.notice);
        assert_eq!(world.next_deadline(), None, "a final holder arms no further stall alarm");
        world.elapse(HOUR);
        world.restart();
        assert_eq!(world.record(2).person_wait(), Some(final_wait));
        assert_eq!(world.next_deadline(), None);
        assert_eq!(
            world
                .record(1)
                .inbox
                .iter()
                .filter(|word| word.kind == tasks::MessageKind::PersonStalled { task: 2 })
                .count(),
            1
        );
    }
}

#[test]
fn readdressing_an_offered_task_restarts_its_clock_but_not_its_notice() {
    let mut world = a_person_delegate(236, Some(POLICY_ROLE));
    world.elapse(HOUR);
    let old = world.record(2).person_wait().unwrap();
    assert!(old.offer.is_some());
    world.elapse(HALF_HOUR);
    let new_address = PersonAddress::Person(7);
    assert_eq!(
        response(&mut world, |reply_to| Event::Amend {
            reads_project: false,
            reply_to,
            by: PERSON_PARTY,
            places: Box::new([]),
            operation: tasks::Amend {
                task: 2,
                funder: None,
                message: old.notice.unwrap().message + 1,
                stop_run: false,
                amendment: Box::new(tasks::Amendment {
                    wake_mark: None,
                    cadence: None,
                    name: None,
                    tracked: None,
                    addressed: Some(tasks::AddressChange { revision: 0, address: new_address }),
                    instructions: None,
                    release: None,
                    spec: None,
                    wake: None,
                    dependencies: None,
                    authority: None,
                    llm: None,
                    reason: b"ask someone else".as_slice().into(),
                }),
            },
        }),
        Reply::Done
    );
    let renewed = world.record(2).person_wait().unwrap();
    assert_eq!(world.record(2).executor(), Executor::Person(new_address));
    assert_eq!(renewed.since, world.env.wall);
    assert_eq!(renewed.offer, None);
    assert_eq!(renewed.notice, old.notice);
    world.restart();
    world.elapse(HALF_HOUR);
    assert_eq!(world.record(2).person_wait(), Some(renewed), "the previous offer no longer arms a clock");
    world.elapse(HALF_HOUR);
    let offered_again = world.record(2).person_wait().unwrap();
    assert_eq!(offered_again.offer, Some(tasks::PersonOffer { holder: REQUESTER, since: world.env.wall }));
    assert_eq!(offered_again.notice, old.notice);
    assert_eq!(
        world.record(1).inbox.iter().filter(|word| word.kind == tasks::MessageKind::PersonStalled { task: 2 }).count(),
        1
    );
}

#[test]
fn person_stall_news_and_the_result_keep_room_before_ordinary_words() {
    let mut limits = PERSON_REPORT_LIMITS;
    limits.inbox_messages = 2;
    limits.run_inbox = 2;
    limits.person_stall = skein_lib::Duration::from_secs(1);
    let mut world = World::new(225, limits);
    let mut parent = task(1, &[]);
    parent.wake.news = tasks::WakeRule::Never;
    assert_eq!(world.make(PERSON_PARTY, vec![parent]), Reply::Made(vec![1]));
    world.claim_fresh(1);
    let person = report_task(2, &[], PersonAddress::Person(RECIPIENT));
    assert_eq!(world.make(Party::Task(1), vec![person]), Reply::Made(vec![2]));
    assert_eq!(world.terminal(1, tasks::End::Parked), Reply::Acknowledged(tasks::Accepted::New));
    let got = response(&mut world, |reply_to| Event::Message {
        reply_to,
        project: 1,
        operation: tasks::Message {
            task: 1,
            word: tasks::Word {
                forced: false,
                number: 50,
                from: PERSON_PARTY,
                kind: tasks::MessageKind::Words,
                words: Box::new([1]),
                at: skein_lib::Wall::EPOCH,
                hits: 1,
                eligible: true,
                each: false,
                passed: None,
            },
        },
    });
    assert!(matches!(got, Reply::Refused(tasks::Problem { why: tasks::Refusal::Busy, .. })));
    world.elapse(skein_lib::Duration::from_secs(1));
    assert_eq!(
        world.record(1).phase,
        Phase::Active(tasks::Active::Idle),
        "stall news respects its requester's wake policy"
    );
    assert_eq!(
        response(&mut world, |reply_to| Event::AnswerPerson {
            reply_to,
            task: 2,
            person: 10,
            result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) }
        }),
        Reply::Done
    );
    world.settle(2);
    let inbox = &world.record(1).inbox;
    assert_eq!(inbox.len(), 2);
    assert!(inbox.iter().any(|word| word.kind == tasks::MessageKind::PersonStalled { task: 2 }));
    assert!(
        inbox
            .iter()
            .any(|word| word.kind == tasks::MessageKind::Result(tasks::ResultKind::Report { raised: Box::new([]) }))
    );
}

#[test]
fn an_approval_exceeding_the_tasks_result_bound_leaves_it_answerable() {
    let mut world = World::new(458, LIMITS);
    let mut new = task(1, &[]);
    new.executor = Executor::Person(PersonAddress::Person(PERSON));
    let state = vec![5; skein_lib::length::usize_of(LIMITS.result_bytes)].into_boxed_slice();
    new.contract = Contract::Approval {
        state: state.clone(),
        part: tasks::Part { connector: 1, kind: tasks::PartKind::Resource, key: tasks::PartKey::Number(1) },
    };
    assert_eq!(world.make(PERSON_PARTY, vec![new]), Reply::Made(vec![1]));
    assert!(matches!(
        response(&mut world, |reply_to| Event::AnswerPerson {
            reply_to,
            task: 1,
            person: PERSON,
            result: TaskResult::Approved { state: state.clone(), words: Some(Box::new([7])) },
        }),
        Reply::Refused(_)
    ));
    assert_eq!(world.record(1).person_answer(), None);
    assert_eq!(
        response(&mut world, |reply_to| Event::AnswerPerson {
            reply_to,
            task: 1,
            person: PERSON,
            result: TaskResult::Approved { state: state.clone(), words: None },
        }),
        Reply::Done
    );
    world.settle(1);
    assert_eq!(world.results[&1], tasks::Ending::Done(TaskResult::Approved { state, words: None }));
}

fn goal_proposal(number: u64) -> tasks::PersonProposal {
    let mut goal = task(number, &[]);
    goal.tracked = Some(1);
    goal.funder = tasks::Funder::Pool { project: 1, person: PERSON, period: 0 };
    tasks::PersonProposal {
        number,
        proposer: PERSON,
        project: 1,
        action: tasks::PersonAction::Batch(Box::new([goal])),
        reason: Box::from(b"proposed batch".as_slice()),
        state: tasks::PersonProposalState::Pending { since: skein_lib::Wall::EPOCH },
    }
}

fn reject_goal_proposal(world: &mut World, number: u64) {
    assert_eq!(
        response(world, |reply_to| Event::DecidePersonProposal {
            reply_to,
            proposer: PERSON,
            proposal: number,
            by: Party::Person(10),
            message: Some(number + 10),
            decision: tasks::ProposalDecision::Reject { reason: Box::new([1]) },
            revision: None,
        }),
        Reply::Done
    );
}

#[test]
fn a_decided_person_proposal_is_erased_and_saved_as_decided() {
    let mut world = World::new(250, LIMITS);
    assert_eq!(
        response(&mut world, |reply_to| Event::ProposePerson { reply_to, proposal: goal_proposal(1) }),
        Reply::Done
    );
    reject_goal_proposal(&mut world, 1);
    assert!(!world.records.contains_key(&tasks::Key::PersonProposal(1)));
    let Some(tasks::Stored::DecidedProposal(row)) = world.records.get(&tasks::Key::DecidedProposal(1)) else {
        panic!("the decided proposal is history")
    };
    assert!(matches!(row.state, tasks::PersonProposalState::Rejected { by: Party::Person(10), .. }));
}

#[test]
fn a_restart_restores_no_decided_person_proposal() {
    let mut world = World::new(251, LIMITS);
    assert_eq!(
        response(&mut world, |reply_to| Event::ProposePerson { reply_to, proposal: goal_proposal(1) }),
        Reply::Done
    );
    reject_goal_proposal(&mut world, 1);
    world.restart();
    assert_eq!(
        response(&mut world, |reply_to| Event::ProposePerson { reply_to, proposal: goal_proposal(2) }),
        Reply::Done
    );
    assert!(world.records.contains_key(&tasks::Key::PersonProposal(2)), "startup completed without ended rows");
    assert!(world.records.contains_key(&tasks::Key::DecidedProposal(1)), "history remains durable");
}

#[test]
fn a_live_proposal_leaves_the_open_shape_to_core() {
    const PROPOSAL: u64 = 1;
    let rows = [
        ("person", Executor::Person(PersonAddress::Person(PERSON)), true),
        ("procedure", Executor::Procedure { connector: 1, code: 1 }, true),
        ("no conversation", Executor::Agent { charter: 1 }, false),
    ];
    for (name, executor, conversation) in rows {
        let mut world = World::new(252, LIMITS);
        let mut proposal = goal_proposal(PROPOSAL);
        let tasks::PersonAction::Batch(batch) = &mut proposal.action else { panic!("batch fixture") };
        for member in batch {
            member.executor = executor;
            member.flags.ended_by = tasks::EndedBy::Requester;
            member.flags.conversation = conversation;
        }
        let records = world.records.len();
        let replies = world.replies.len();
        assert_eq!(
            response(&mut world, |reply_to| Event::ProposePerson { reply_to, proposal: proposal.clone() }),
            Reply::Done,
            "{name}"
        );
        assert_eq!(world.records.len(), records + 1, "{name}");
        assert_eq!(world.replies.len(), replies + 1, "{name}");
        assert_eq!(
            world.records.get(&tasks::Key::PersonProposal(PROPOSAL)),
            Some(&tasks::Stored::PersonProposal(Box::new(proposal))),
            "{name}"
        );
    }
}
