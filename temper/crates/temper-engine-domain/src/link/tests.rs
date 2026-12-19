use super::*;
use jig_domain_core::test_access;
use skein_lib::Queue;
use temper_engine_domain_translate::review;

#[test]
fn review_failures_leave_cancellation_and_account_waits_to_the_core() {
    for failure in [
        host::RunFailure::Cancelled,
        host::RunFailure::Stale,
        host::RunFailure::Limited { account: 1, reset: None },
        host::RunFailure::Refused { account: 1 },
    ] {
        assert_eq!(review::failed_end(&failure, None), None);
    }
    for failure in [host::RunFailure::Model, host::RunFailure::Policy, host::RunFailure::Budget] {
        assert!(review::failed_end(&failure, None).is_some());
    }
}

#[test]
fn current_review_outages_keep_the_infrastructure_end() {
    use host::{ModelEvidence as E, ModelFailureKind as K};
    for model in [
        Some(review_model(K::Unavailable, E::Unsent)),
        Some(review_model(K::Overloaded, E::Unsent)),
        Some(review_model(K::Invalid, E::Unsent)),
        Some(review_model(K::Unavailable, E::Response)),
        None,
    ] {
        let (domain, _, task) = review_root();
        let outage = match &model {
            Some(model) => model.outage(),
            None => false,
        };
        assert!(current_review(&domain, task, 1));
        let ending = host::Ending::Failed {
            failure: host::Failure::Run(host::RunFailure::Model),
            model,
            detail: Box::new([]),
            work: host::Work { left: None, saved: None },
        };
        let ended = decode(&domain, task, 1, ending, Parts::none());
        assert_eq!(
            ended.end,
            if outage { None } else { Some(review_end(b"Review model call failed before giving a verdict")) }
        );
    }
}

fn review_end(reason: &[u8]) -> tasks::End {
    tasks::End::Finished { result: tasks::TaskResult::Failure { reason: reason.into() }, cancel_delegates: false }
}

fn decode(domain: &Domain, task: u64, attempt: u64, ending: host::Ending, parts: Parts) -> Box<port::Ended> {
    let answer = port::Answer::Run(Box::new(host::RunAnswer {
        bound: None,
        cut: Box::new([]),
        read: None,
        refused: Box::new([]),
        turns: 0,
        spent: 0,
        ending,
    }));
    let Link::Ended { ended, .. } = domain.decode_answer(Token::new(task), Token::new(attempt), answer, parts) else {
        panic!("decoded answer at the root entrance")
    };
    ended
}

#[test]
fn a_failed_review_has_a_decoded_end_only_for_the_current_gate() {
    let (domain, _, task) = review_root();
    for (failure, reason) in [
        (host::RunFailure::Model, b"Review model call failed before giving a verdict".as_slice()),
        (host::RunFailure::Policy, b"Review ended without a verdict".as_slice()),
        (host::RunFailure::Budget, b"Review exhausted its run budget without a verdict".as_slice()),
        (
            host::RunFailure::Exceeded(host::Exceeded { bound: host::Bound::Output, value: 1 }),
            b"Review exceeded a model call bound without a verdict".as_slice(),
        ),
    ] {
        let ending = host::Ending::Failed {
            failure: host::Failure::Run(failure),
            model: None,
            detail: Box::new([]),
            work: host::Work { left: None, saved: None },
        };
        assert_eq!(decode(&domain, task, 1, ending.clone(), Parts::none()).end, Some(review_end(reason)));
        assert_eq!(decode(&domain, task, 2, ending.clone(), Parts::none()).end, None);
        assert_eq!(decode(&domain, 999, 1, ending, Parts::none()).end, None);
    }
}

#[test]
fn a_restored_review_attempt_decodes_its_failed_verdict() {
    let (domain, _, task) = review_root();
    let ending = host::Ending::Failed {
        failure: host::Failure::Run(host::RunFailure::Policy),
        model: None,
        detail: Box::new([]),
        work: host::Work { left: None, saved: None },
    };
    assert_eq!(
        decode(&domain, task, 1, ending, Parts::none()).end,
        Some(review_end(b"Review ended without a verdict"))
    );
}

fn review_model(kind: host::ModelFailureKind, evidence: host::ModelEvidence) -> host::ModelFailure {
    host::ModelFailure {
        endpoint: b"anthropic".as_slice().into(),
        model: b"claude-opus-5-5".as_slice().into(),
        kind,
        evidence,
        status: Some(403),
        refusal: None,
    }
}

// A busy job offer needs the same items on the next host.
#[test]
fn every_offer_of_a_job_attempt_carries_its_items_until_it_answers() {
    let (mut domain, env, task) = review_root();
    let job = port::Job {
        task,
        attempt: 1,
        workstream: task,
        kind: jig_domain_link::JobKind(4),
        spec: b"spec".as_slice().into(),
        deadline: skein_lib::Duration::from_secs(600),
        result: 64,
        grants: Box::new([]),
        workspace: Some(b"items".as_slice().into()),
    };
    let items = crate::ForgeWorkspace { hook_timeout_max_seconds: 1_800, ..crate::ForgeWorkspace::default() };
    let kept = crate::boundary::JobWorkspace { attempt: 1, workspace: items.clone(), offered: false };
    domain.job_workspaces.insert(task, kept).unwrap();
    assert!(!domain.job_workspaces_offered(), "a job not yet offered is unfinished work");
    for channel in [Token::new(1), Token::new(2)] {
        let crate::Delivery::AssignedJob { channel: offered, workspace, .. } =
            delivery(&mut domain, &env, port::Channel(channel), port::Down::AssignJob(Box::new(job.clone())))
        else {
            panic!("job offer")
        };
        assert_eq!((offered, workspace.as_ref()), (channel, Some(&items)), "each offer carries the items");
    }
    assert!(domain.job_workspaces_offered(), "an offered job awaits its worker's answer");
    let answer = port::Answer::Job(Box::new(host::JobEnding::Finished {
        result: b"{}".as_slice().into(),
        work: host::Work { left: None, saved: None },
    }));
    let link = domain.decode_answer(Token::new(task), Token::new(1), answer, Parts::none());
    let core::Event::Host(_, port::In::Ended(ended)) = receive(&mut domain, Token::new(2), link) else {
        panic!("job answer")
    };
    let (_, part) = ended.part.expect("the job's part waits for acceptance");
    assert!(domain.job_workspaces.get(&task).is_some(), "items persist until Left");
    assert!(left(&mut domain, &env, task, 1, part).is_none());
    assert!(domain.answer_parts.is_empty());
    assert!(domain.job_workspaces.get(&task).is_none(), "the answered attempt's items go");
}

fn review_root() -> (Domain, skein_lib::Env<crate::Limits>, u64) {
    use crate::tests::{live_task, resume_fixture};
    let (source, env, task) = live_task(None, tasks::Executor::Agent { charter: 1 });
    let mut child = test_access::core(&source.engine).tasks.task(task).unwrap().clone();
    let mut parent = child.clone();
    parent.number = 7;
    child.requester = tasks::Party::Task(7);
    child.depth = 1;
    let (mut domain, _) = resume_fixture::root_with_records(
        resume_fixture::config(7),
        &env.limits,
        &[
            crate::Record::Core(core::Record::Tasks(tasks::Stored::Ledger(
                *test_access::core(&source.engine).tasks.funding(child.funder).unwrap(),
            ))),
            crate::Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(parent)))),
            crate::Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(child)))),
        ],
    );
    // A restoration notice mirrors an engine proof; it does not place one.
    crate::tests::place_core_run_proof(&mut domain, task, None, 1, Token::new(7));
    crate::tests::host_ports::restored_proof(
        &mut domain,
        &env,
        task,
        Run {
            channel: None,
            attempt: 1,
            project: 1,
            requester: tasks::Party::Task(7),
            executor: tasks::Executor::Agent { charter: 1 },
            contract: tasks::Contract::Report { words: 30 },
        },
    );
    domain.forge.restore_begin(env.wall);
    temper_engine_domain_forge::step(
        &mut domain.forge,
        &crate::translate::environment_forge(&env),
        temper_engine_domain_forge::Event::Restore {
            record: temper_engine_domain_forge::Stored::Change(Box::new(review_change(task))),
        },
        &mut Queue::uncapped(),
    );
    (domain, env, task)
}

fn review_change(task: u64) -> temper_engine_domain_forge::ChangeRow {
    use temper_engine_domain_forge_change as change;
    let mut row = crate::tests::change_row::change_row(Some(7));
    row.change.state = change::State::Gating { head: [7; 32], asked: Box::new([1]) };
    row.change.gates = Box::new([change::Gate {
        number: 1,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Clean,
        eager: true,
    }]);
    row.change.last_head = Some([7; 32]);
    row.delegate = Some((task, change::Delegate::Gate { number: 1, head: [7; 32] }));
    row.producing_charter = 1;
    row.review_charter = 1;
    row
}

fn live(
    domain: &mut Domain,
    env: &skein_lib::Env<crate::Limits>,
    task: u64,
    kind: host::LiveKind,
    offset: u64,
    bytes: &[u8],
) {
    let input = receive(
        domain,
        Token::new(7),
        Link::Up {
            up: host::LinkUp::Piece {
                run: Token::new(task),
                attempt: Token::new(1),
                piece: host::Piece { turn: 3, retry: 2, kind, offset, bytes: bytes.into() },
            },
            parts: Parts::none(),
        },
    );
    let _out = crate::engine::step(&mut domain.engine, env, input);
}

#[test]
fn text_pieces_reach_the_core_with_their_identity_and_offsets() {
    let (mut domain, env, task) = review_root();
    for offset in [0, u32::MAX - 5] {
        live(&mut domain, &env, task, host::LiveKind::Text, u64::from(offset), b"words");
        let kept = jig_domain_views::writing(&test_access::core(&domain.engine).views, Token::new(task), 20).unwrap();
        assert_eq!(kept.turn, jig_domain_views::TurnName { attempt: 1, turn: 3, retry: 2 });
        assert_eq!((kept.from, kept.to), (offset, offset + 5));
        assert_eq!(kept.text.as_ref(), b"words");
        assert_eq!(kept.call, None);
    }
    assert_eq!(domain.pieces_dropped(), 0);
}

#[test]
fn input_pieces_reach_the_core_with_their_provider_identity_and_offsets() {
    let (mut domain, env, task) = review_root();
    for offset in [0, u32::MAX - 2] {
        live(
            &mut domain,
            &env,
            task,
            host::LiveKind::Input { call: b"call".as_slice().into(), tool: b"tool".as_slice().into() },
            u64::from(offset),
            b"{}",
        );
        let kept = jig_domain_views::writing(&test_access::core(&domain.engine).views, Token::new(task), 20).unwrap();
        assert_eq!(kept.turn, jig_domain_views::TurnName { attempt: 1, turn: 3, retry: 2 });
        let input = kept.writing.unwrap();
        assert_eq!((input.from, input.through), (offset, offset + 2));
        assert_eq!(
            (input.id.as_ref(), input.tool.as_ref(), input.input.as_ref()),
            (b"call".as_slice(), b"tool".as_slice(), b"{}".as_slice())
        );
    }
    assert_eq!(domain.pieces_dropped(), 0);
}

#[test]
fn unkept_piece_kinds_and_offsets_are_dropped_and_counted() {
    let (mut domain, env, task) = review_root();
    for (index, (kind, offset)) in [
        (host::LiveKind::Reasoning, 0),
        (
            host::LiveKind::Input { call: b"call".as_slice().into(), tool: b"tool".as_slice().into() },
            u64::from(u32::MAX) + 1,
        ),
        (host::LiveKind::Text, u64::from(u32::MAX) + 1),
    ]
    .into_iter()
    .enumerate()
    {
        live(&mut domain, &env, task, kind, offset, b"words");
        assert_eq!(jig_domain_views::position(&test_access::core(&domain.engine).views, Token::new(task)), None);
        assert_eq!(domain.pieces_dropped(), u64::try_from(index + 1).expect("three cases"));
    }
}

#[test]
fn an_answer_with_oversized_parts_skips_the_result_decoder() {
    let (domain, _, task) = review_root();
    let saved = domain.limits.tasks.saved_resources.saturating_add(1);
    let pushed = domain.limits.forge.resources_per_task.saturating_add(1);
    let tags = |count: u32| {
        let mut tags = skein_lib::List::with_capacity(count);
        for _ in 0..count {
            tags.push(forge::tag(1, 1)).unwrap();
        }
        tags.into_boxed()
    };
    let mut heads = skein_lib::List::with_capacity(pushed);
    for tag in 0..pushed {
        heads.push(forge::Pushed { tag: u64::from(tag), commit: [7; 32], checked: true }).unwrap();
    }
    let heads = heads.into_boxed();
    for (name, parts) in [
        ("saved tags", Parts { saved: Some(tags(saved)), ..Parts::none() }),
        ("pushed heads", Parts { pushed: heads, ..Parts::none() }),
    ] {
        let ending = host::Ending::Ended {
            outcome: b"opaque outcome".as_slice().into(),
            work: host::Work { left: None, saved: None },
        };
        let ended = decode(&domain, task, 1, ending, parts);
        assert!(ended.invalid, "{name}");
        assert!(ended.end.is_none(), "{name}: oversized parts leave no end for the result codec");
        assert!(ended.saved.is_none(), "{name}");
    }
}

#[test]
fn a_saved_tag_reaches_the_task_as_the_forge_and_repository_it_names() {
    let (domain, _, task) = review_root();
    let ending = host::Ending::Parked { work: host::Work { left: None, saved: Some(Token::new(11)) } };
    let parts = Parts { saved: Some(Box::new([forge::tag(1, 3)])), ..Parts::none() };
    let ended = decode(&domain, task, 1, ending, parts);
    assert!(!ended.invalid);
    assert_eq!(
        ended.saved.as_deref(),
        Some(
            [jig_domain_tasks::SavedResource {
                connector: 0,
                path: Box::new([Box::from(1_u16.to_be_bytes()), Box::from(3_u32.to_be_bytes())])
            }]
            .as_slice()
        )
    );
}

#[test]
fn a_forgotten_answer_discards_its_part_without_diagnostics_or_evidence() {
    let (mut domain, env, task) = review_root();
    let ending = host::Ending::Failed {
        failure: host::Failure::Run(host::RunFailure::Policy),
        model: None,
        detail: b"discarded detail".as_slice().into(),
        work: host::Work { left: None, saved: None },
    };
    let answer = port::Answer::Run(Box::new(host::RunAnswer {
        bound: None,
        cut: Box::new([]),
        read: None,
        refused: Box::new([]),
        turns: 0,
        spent: 0,
        ending,
    }));
    let parts = Parts { preparation: Some(crate::Preparation::Refused { tag: forge::tag(1, 1) }), ..Parts::none() };
    let link = domain.decode_answer(Token::new(task), Token::new(2), answer, parts);
    crate::try_step(
        &mut domain,
        &env,
        crate::Event::Worker(crate::WorkerInput::Link { channel: Token::new(999), link }),
    )
    .unwrap();
    assert!(domain.answer_parts.is_empty());
    assert!(domain.run_diagnostics.failed.is_empty());
    assert!(domain.forge_left.is_empty());
    assert!(domain.facts.is_empty());
}

#[test]
fn left_applies_the_answer_diagnostic_and_preparation_once() {
    for preparation in [
        Some(crate::Preparation::Refused { tag: forge::tag(1, 1) }),
        Some(crate::Preparation::Missing { tag: 3, missing: crate::Missing::Branch }),
        None,
    ] {
        left_applies(preparation);
    }
}

/// An answer's preparation is one fact of its attempt; an answer without one makes none.
fn left_applies(preparation: Option<crate::Preparation>) {
    use jig_domain_contract::{Ask, resources};
    let (mut domain, env, task) = review_root();
    let attempt = 1;
    let failure = host::Failure::Run(host::RunFailure::Policy);
    let detail = b"review detail".as_slice();
    let answer = port::Answer::Run(Box::new(host::RunAnswer {
        bound: None,
        cut: Box::new([]),
        read: None,
        refused: Box::new([]),
        turns: 0,
        spent: 0,
        ending: host::Ending::Failed {
            failure,
            detail: detail.into(),
            model: None,
            work: host::Work { left: None, saved: None },
        },
    }));
    let link =
        domain.decode_answer(Token::new(task), Token::new(attempt), answer, Parts { preparation, ..Parts::none() });
    let core::Event::Host(_, port::In::Ended(ended)) = receive(&mut domain, Token::new(7), link) else {
        panic!("decoded answer")
    };
    let (connector, part) = ended.part.expect("staged answer part");
    assert!(domain.run_diagnostics.failed.is_empty());
    assert!(domain.facts.is_empty());
    let mut outputs = Queue::uncapped();
    outputs.push(core::Request::Ask(connector, Ask::Resources(resources::Ask::Left { task, attempt, part })));
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::route_engine_requests(&mut domain, &env, &mut decision, outputs);
    assert!(domain.answer_parts.is_empty());
    let row = domain.run_diagnostics.failed.pop().expect("one diagnostic");
    assert_eq!((row.task, row.attempt, row.failure, row.detail.as_ref()), (task, attempt, failure, detail));
    assert!(domain.run_diagnostics.failed.is_empty());
    match preparation {
        Some(preparation) => {
            let Some(crate::Fact::PreparationFailed { task: named, attempt: at, preparation: found }) =
                domain.facts.pop()
            else {
                panic!("preparation evidence")
            };
            assert_eq!((named, at, found), (task, attempt, preparation));
        }
        None => assert!(domain.facts.pop().is_none(), "no preparation, no fact"),
    }
    assert!(domain.facts.is_empty());
}

#[test]
fn an_unhanded_file_report_reaches_copy_answered() {
    use crate::tests::guides::{ATTEMPT, CHANNEL, claimed_in};
    let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
    let row = forge::CopyRecord::new(task, forge::tag(1, 1), [5; 32]);
    domain.forge.restore_begin(env.wall);
    forge::step(
        &mut domain.forge,
        &crate::translate::environment_forge(&env),
        forge::Event::Restore { record: forge::Stored::Copy(Box::new(row)) },
        &mut Queue::uncapped(),
    );
    let work = forge::CopyWork {
        unhanded: Box::new([forge::Unhanded {
            name: b"shot.png".as_slice().into(),
            why: forge::Unhand::Refused { words: b"past this turn".as_slice().into() },
        }]),
        unhanded_more: 3,
        ..forge::CopyWork::default()
    };
    // The Saved decoder hands link these Parts, even if it reported no repository saves.
    let answer = port::Answer::Run(Box::new(host::RunAnswer {
        bound: None,
        cut: Box::new([]),
        read: None,
        refused: Box::new([]),
        turns: 0,
        spent: 0,
        ending: host::Ending::Parked { work: host::Work { left: None, saved: Some(Token::new(11)) } },
    }));
    let link = domain.decode_answer(
        Token::new(task),
        Token::new(ATTEMPT),
        answer,
        Parts { copy: Some(Box::new(work.clone())), ..Parts::none() },
    );
    let core::Event::Host(_, port::In::Ended(ended)) = receive(&mut domain, CHANNEL, link) else {
        panic!("the answer carries an ending")
    };
    let (_, part) = ended.part.expect("staged answer part");
    assert!(left(&mut domain, &env, task, ATTEMPT, part).is_none());
    let (named, attempt, reported) = loop {
        let next = domain.work.pop().expect("the copy's answer reaches the forge");
        if let Work::Forge(forge::Event::CopyAnswered { task, attempt, work }) = next {
            break (task, attempt, work);
        }
    };
    assert_eq!((named, attempt, *reported), (task, ATTEMPT, work));
}
