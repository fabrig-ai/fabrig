use super::*;
use skein_lib::Queue;

#[test]
fn review_failures_leave_cancellation_and_account_waits_to_the_core() {
    for failure in [
        host::RunFailure::Cancelled,
        host::RunFailure::Stale,
        host::RunFailure::Limited { account: 1, reset: None },
        host::RunFailure::Refused { account: 1 },
    ] {
        assert_eq!(review_failure(&failure), None);
    }
    for failure in [host::RunFailure::Model, host::RunFailure::Policy, host::RunFailure::Budget] {
        assert!(review_failure(&failure).is_some());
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
        let (mut domain, _env, task) = review_root();
        let outage = match &model {
            Some(model) => model.outage(),
            None => false,
        };
        let expected = if outage {
            tasks::End::FailedWithReason {
                class: tasks::Class::Infrastructure,
                reason: model.as_ref().unwrap().words(),
            }
        } else {
            tasks::End::Finished {
                result: tasks::TaskResult::Failure {
                    reason: b"Review model call failed before giving a verdict".as_slice().into(),
                },
                cancel_delegates: false,
            }
        };
        let end = Some(match &model {
            Some(model) => tasks::End::FailedWithReason {
                class: if model.outage() { tasks::Class::Infrastructure } else { tasks::Class::Run },
                reason: model.words(),
            },
            None => tasks::End::Failed(tasks::Class::Run),
        });
        let receipt = domain.fresh_part();
        let payload = Token::new(20);
        domain.answer_parts.insert(receipt, Parts::none()).unwrap();
        assert!(current_review(&domain, task));
        assert!(domain.engine.core().current_proof(task, 1));
        now(
            &mut domain,
            port::Channel(Token::new(7)),
            port::Down::Answer {
                payload,
                run: Token::new(task),
                attempt: Token::new(1),
                receipt: Some(receipt),
                end,
                ending: port::Ending::Run(Box::new(host::Ending::Failed {
                    failure: host::Failure::Run(host::RunFailure::Model),
                    model,
                    detail: Box::new([]),
                    work: host::Work { left: None, saved: None },
                })),
            },
        );
        let Some(Work::Engine(In::Host(_, port::In::Answer { end, payload: echoed, .. }), None)) = domain.work.pop()
        else {
            panic!("core answer")
        };
        assert_eq!(echoed, payload);
        assert_eq!(end, expected);
    }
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

// A busy job offer needs the same items on the next host
// (jig's `domain/engine/executors.md`, 5).
#[test]
fn every_offer_of_a_job_attempt_carries_its_items_until_it_answers() {
    let (mut domain, _env, task) = review_root();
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
            delivery(&mut domain, port::Channel(channel), port::Down::AssignJob(Box::new(job.clone())))
        else {
            panic!("job offer")
        };
        assert_eq!((offered, workspace.as_ref()), (channel, Some(&items)), "each offer carries the items");
    }
    assert!(domain.job_workspaces_offered(), "an offered job awaits its worker's answer");
    let ending = port::Ending::Job(Box::new(host::JobEnding::Finished {
        result: b"{}".as_slice().into(),
        work: host::Work { left: None, saved: None },
    }));
    now(
        &mut domain,
        port::Channel(Token::new(2)),
        port::Down::Answer {
            payload: Token::new(24),
            run: Token::new(task),
            attempt: Token::new(1),
            ending,
            end: Some(tasks::End::Parked),
            receipt: None,
        },
    );
    assert!(domain.job_workspaces.get(&task).is_none(), "the answered attempt's items go");
}

fn review_root() -> (Domain, skein_lib::Env<crate::Limits>, u64) {
    use crate::tests::{live_task, resume_fixture};
    let (source, env, task) = live_task(None, tasks::Executor::Agent { charter: 1 });
    let mut child = source.engine.core().tasks.task(task).unwrap().clone();
    let mut parent = child.clone();
    parent.number = 7;
    child.requester = tasks::Party::Task(7);
    child.depth = 1;
    let (mut domain, _) = resume_fixture::root_with_records(
        resume_fixture::config(7),
        &env.limits,
        &[
            crate::Record::Core(core::Record::Tasks(tasks::Stored::Ledger(
                *source.engine.core().tasks.funding(child.funder).unwrap(),
            ))),
            crate::Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(parent)))),
            crate::Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(child)))),
        ],
    );
    domain
        .engine
        .core_mut()
        .proofs
        .insert(
            task,
            core::RunProof {
                kept_part: 0,
                worker: None,
                task,
                attempt: 1,
                conversation: 1,
                endpoint: None,
                credentials: Box::new([]),
                accounts: Box::new([]),
                placement: Some(Token::new(7)),
                account_failure: None,
                account_terminal: false,
                window: None,
                crossed: false,
                host: jig_domain_fleet::HostKind::Worker,
                offered: None,
                outstanding: Box::new([]),
                turn: None,
                terminal: None,
            },
        )
        .unwrap();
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
        let kept = jig_domain_views::writing(&domain.engine.core().views, Token::new(task), 20).unwrap();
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
        let kept = jig_domain_views::writing(&domain.engine.core().views, Token::new(task), 20).unwrap();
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
        assert_eq!(jig_domain_views::position(&domain.engine.core().views, Token::new(task)), None);
        assert_eq!(domain.pieces_dropped(), u64::try_from(index + 1).expect("three cases"));
    }
}

#[test]
fn an_answer_with_oversized_parts_skips_the_result_decoder() {
    let (mut domain, _, task) = review_root();
    let ending = host::Ending::Ended {
        outcome: b"opaque outcome".as_slice().into(),
        work: host::Work { left: None, saved: None },
    };
    let run = Token::new(task);
    let attempt = Token::new(1);
    let channel = port::Channel(Token::new(7));
    let parts = Parts {
        saved: Some({
            let count = domain.limits.tasks.saved_resources.saturating_add(1);
            let mut tags = skein_lib::List::with_capacity(count);
            for _ in 0..count {
                tags.push(forge::tag(1, 1)).unwrap();
            }
            tags.into_boxed()
        }),
        ..Parts::none()
    };
    let input = receive(
        &mut domain,
        channel.0,
        Link::Up {
            up: host::LinkUp::Answer {
                run,
                attempt,
                answer: host::RunAnswer {
                    read: None,
                    refused: Box::new([]),
                    turns: 0,
                    spent: 0,
                    ending: ending.clone(),
                },
            },
            parts,
        },
    );
    let In::Host(echo, port::In::Receipted { receipt, invalid: true, .. }) = input else {
        panic!("bad application parts change the fleet classification")
    };
    assert_eq!(echo, channel);
    let payload = Token::new(24);
    now(
        &mut domain,
        channel,
        port::Down::Answer {
            payload,
            run,
            attempt,
            ending: port::Ending::Run(Box::new(ending)),
            end: None,
            receipt: Some(receipt),
        },
    );
    let Some(Work::Engine(
        In::Host(
            echo,
            port::In::Answer {
                payload: echoed,
                end: tasks::End::Failed(tasks::Class::Invalid),
                saved: None,
                invalid_saved: false,
            },
        ),
        None,
    )) = domain.work.pop()
    else {
        panic!("reject invalid parts before reading the outcome")
    };
    assert_eq!((echo, echoed), (channel, payload));
    assert!(domain.answer_parts.is_empty());
    assert!(domain.result_reads.is_empty());
}
