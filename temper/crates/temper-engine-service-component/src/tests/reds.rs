//! Application asks use the admitted run (temper/docs/design/domain/forge/reds.md, 5.1 and 5.4;
//! temper/docs/design/domain/forge/writes.md, 2).
use super::fixtures;
use jig_domain_core::test_access;
use jig_domain_host as host;
use skein_lib::{Queue, Token};
use temper_engine_domain as root;
use temper_engine_domain_forge as forge;
use temper_protocol_worker_wire::v1::Record;
use temper_protocol_worker_wire::{self as payload, v1};

pub(super) fn seed_reds(service: &mut crate::Service, task: u64) {
    let repository = forge::Repository {
        contexts: Box::new([]),
        landing: b"main".as_slice().into(),
        refusals: Box::default(),
        workflows: Box::new([]),
        project: 1,
        home: true,
        provider: skein_forge::api::Repository { forge: 1, repository: 41 },
        host: b"forge.example".as_slice().into(),
        owner: b"demo".as_slice().into(),
        name: b"widget".as_slice().into(),
        prefix: b"temper/".as_slice().into(),
        role: forge::Role::Owned,
        ci: false,
        checks: Box::new([]),
        kinds: forge::Kinds {
            read: true,
            push: true,
            open: true,
            land: true,
            review: true,
            status: true,
            comment: true,
            issue: true,
            branch: true,
        },
        protection: forge::Protection::Absent,
        settings: skein_forge::api::Settings {
            default_branch: b"main".as_slice().into(),
            merge: true,
            squash: true,
            rebase: false,
        },
    };
    let hold = forge::Hold {
        name: forge::Name {
            forge: 1,
            repository: 41,
            what: forge::What::Branch(Box::new([
                b"temper".as_slice().into(),
                b"1".as_slice().into(),
                b"g7".as_slice().into(),
            ])),
        },
        task,
        writer: None,
        beside: None,
        caught_up: None,
        start_head: None,
        dot_goal: forge::DotGoal::Unrecorded,
        design_writers: Box::new([]),
        drift: None,
    };
    let mut rows = skein_lib::List::with_capacity(4);
    rows.push(forge::Stored::Repository(repository)).unwrap();
    rows.push(forge::Stored::Hold(hold)).unwrap();
    // Reverse insertion distinguishes the ordered snapshot from insertion order.
    for (generation, key, head) in
        [(1, b"test a::t x".as_slice(), [2; 32].as_slice()), (2, b"lint p c f", [1; 20].as_slice())]
    {
        rows.push(forge::Stored::Red(forge::Red {
            goal: task,
            key: key.into(),
            head: head.into(),
            why: b"base failure".as_slice().into(),
            by: forge::Recorder::Task(task),
            at: 9,
            generation,
        }))
        .unwrap();
    }
    for row in rows.into_boxed() {
        service.engine.as_mut().unwrap().step(root::Event::Forge(Box::new(forge::Event::Restore { record: row })));
    }
    fixtures::settle_root(service, &mut Queue::uncapped());
}

pub(super) fn seed_check_change(service: &mut crate::Service, task: u64) {
    seed_reds(service, 77);
    let row = check_change_row(task);
    for record in [forge::Stored::Change(Box::new(row)), forge::Stored::RedNumber { last: 2 }] {
        service.engine.as_mut().unwrap().step(root::Event::Forge(Box::new(forge::Event::Restore { record })));
    }
    fixtures::settle_root(service, &mut Queue::uncapped());
}

fn check_change_row(task: u64) -> forge::ChangeRow {
    use temper_engine_domain_forge_change as change;
    forge::ChangeRow {
        direct: false,
        landing_wait: None,
        work: None,
        settling: false,
        behind_wait: None,
        room: None,
        opened_source: None,
        handed_documents: None,
        source: None,
        source_head: None,
        prepared_base: None,
        goal_base_released: false,
        goal_branch_landing: None,
        kept: None,
        copy_update: None,
        copy_landing_repair: None,
        checks: None,
        regate: None,
        ci_recheck: None,
        task_release: None,
        job: None,
        signed: Box::new([]),
        task,
        repository: skein_forge::api::Repository { forge: 1, repository: 41 },
        branch: b"temper/1/c1".as_slice().into(),
        base: b"temper/1/g7".as_slice().into(),
        title: b"Change".as_slice().into(),
        claims: Box::default(),
        reverts: Box::default(),
        body: Box::new([]),
        priority: 0,
        ci: None,
        asks: Box::new([]),
        handed: 0,
        previous: None,
        change: producing_change(task),
        pull: None,
        pending: None,
        effect: change::EffectResult::None,
        delegate: None,
        delegate_status: change::Status::Unknown,
        spec_revision: 0,
        gate_revision: 0,
        delegate_flake: false,
        delegate_no_test: false,
        delegate_head: None,
        delegate_words: None,
        verdicts: Box::new([]),
        milestone: None,
        person: None,
        goal_title: None,
        draft: None,
        goal: None,
        ending: None,
        repair_tasks: Box::new([]),
        child_recipes: Box::new([]),
        raised: forge::RaisedLines::default(),
        resolution_tasks: Box::new([]),
        result: forge::ChangeResult::empty(),
        gate_remarks: Box::new([]),
        drift: None,
        base_repair: false,
        queue_repair: None,
        queue_repairs: 0,
        way_policy: None,
        producing_charter: 2,
        review_charter: 4,
        producing_llm: None,
        review_llm: None,
        questions: change::Questions::default(),
        effect_account: None,
        producer_failure: None,
        temper_dir_fault: None,
        owner_ask: None,
        owner_signed: None,
        owner_words: None,
        direct_approvals: None,
        runner_ci: None,
        close_at: None,
        close_failures: None,
        close_refresh: None,
        report: Box::new([]),
        repairs: None,
        follows: None,
        catch_up: None,
        close: None,
        merge_result: None,
        land: None,
        history: None,
        follow_check: None,
    }
}

fn producing_change(task: u64) -> temper_engine_domain_forge_change::Change {
    use temper_engine_domain_forge_change as change;
    change::Change {
        ended_held: None,
        early: change::Early::None,
        way: change::Way::Queue,

        task,
        state: change::State::Producing { requested: false },
        gates: Box::new([]),
        clean: Box::new([]),
        gate_failures: Box::new([]),
        capped_reviews: Box::new([]),
        released_resolution: false,
        released: None,
        repairs: 0,
        resolutions: 0,
        updates: 0,
        stale: None,
        since: skein_lib::Wall::EPOCH,
        ready_since: None,
        owns_turn: false,
        last_head: None,
        last_checked: None,
        last_checked_by: None,
        clock: None,
    }
}

pub(super) fn answer(
    service: &mut crate::Service,
    run: &root::Assignment,
    bytes: &[u8],
    number: u64,
) -> host::AskAnswer {
    let engine = service.engine.as_mut().unwrap();
    let event = arriving_ask(engine, run, bytes, number);
    engine.step(event);
    settle_answer(service, run, number)
}

pub(super) fn arriving_ask(
    engine: &mut crate::Engine,
    run: &root::Assignment,
    bytes: &[u8],
    number: u64,
) -> root::Event {
    let mut inputs = Queue::uncapped();
    engine.workers.route(
        jig_protocol_engine_workers::host::Output::Up {
            channel: Token::new(7),
            parts: Box::new([]),
            up: host::LinkUp::Ask {
                run: Token::new(run.task),
                attempt: Token::new(run.attempt),
                number,
                bytes: bytes.into(),
            },
        },
        &mut inputs,
    );
    let event = inputs.pop().expect("the protocol produces one root input");
    assert!(inputs.is_empty());
    event
}

pub(super) fn settle_answer(service: &mut crate::Service, run: &root::Assignment, number: u64) -> host::AskAnswer {
    let mut delivered = Queue::uncapped();
    fixtures::settle_root(service, &mut delivered);
    let mut found = None;
    while let Some(delivery) = delivered.pop() {
        if let root::Delivery::Link {
            channel,
            down: host::LinkDown::Asked { run: task, attempt, number: answered, answer },
        } = delivery
        {
            assert_eq!((channel.raw(), task.raw(), attempt.raw(), answered), (7, run.task, run.attempt, number));
            assert!(found.replace(answer).is_none(), "one answer");
        }
    }
    found.expect("the admitted ask is answered")
}

#[test]
fn an_admitted_reds_ask_reads_the_goal_in_key_order_without_a_commit() {
    let (mut service, run) = fixtures::claimed_chat();
    seed_reds(&mut service, run.task);
    let before = service.engine.as_ref().unwrap().domain.deployment().commits;
    let host::AskAnswer::Bytes(bytes) = answer(&mut service, &run, &payload::ask(&v1::Ask::Reds), 19) else {
        panic!("snapshot")
    };
    let v1::Answer::Reds(reds) =
        v1::Answer::decode(&fixtures::wire_limits(), &mut skein_lib::Reader::new(&bytes)).unwrap()
    else {
        panic!("reds answer")
    };
    let rows = reds.reds;
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (rows.get(0).unwrap().key.as_ref(), rows.get(0).unwrap().head.as_ref()),
        (b"lint p c f".as_slice(), [1; 20].as_slice())
    );
    assert_eq!(
        (rows.get(1).unwrap().key.as_ref(), rows.get(1).unwrap().head.as_ref()),
        (b"test a::t x".as_slice(), [2; 32].as_slice())
    );
    assert_eq!(service.engine.as_ref().unwrap().domain.deployment().commits, before);
}

#[test]
fn a_run_without_a_goal_gets_empty_reds_and_malformed_asks_are_refused() {
    // The Reds tag, then a four-byte count for each empty list (reds and watch).
    const EMPTY_REDS_ANSWER: [u8; 9] = [0; 9];
    let (mut service, run) = fixtures::claimed_chat();
    let before = service.engine.as_ref().unwrap().domain.deployment().commits;
    assert_eq!(answer(&mut service, &run, &[0], 1), host::AskAnswer::Bytes(Box::new(EMPTY_REDS_ANSWER)));
    for bytes in [b"".as_slice(), &[1], &[0, 0]] {
        assert_eq!(answer(&mut service, &run, bytes, 2), host::AskAnswer::Refused, "malformed {bytes:?}");
    }
    assert_eq!(service.engine.as_ref().unwrap().domain.deployment().commits, before);
}

#[test]
fn landed_values_round_trip_between_worker_and_engine() {
    use temper_worker_domain::wire as worker;
    use temper_worker_service::translate as worker_translate;
    let head = [37; 32];
    let bytes = worker_translate::ask(worker::Ask::Landed { head });
    assert_eq!(crate::translate::ask(&bytes, &v1::CEILINGS), Some(root::wire::Ask::Landed { head }));
    let trailing = skein_lib::bytes::concat(&[&bytes, &[0]]);
    for malformed in [bytes.get(..32).unwrap(), trailing.as_ref()] {
        assert_eq!(crate::translate::ask(malformed, &v1::CEILINGS), None);
    }
    for (engine, worker) in
        [(root::wire::Answer::Landed, worker::Answer::Landed), (root::wire::Answer::Unlanded, worker::Answer::Unlanded)]
    {
        let bytes = crate::translate::answer(engine, &v1::CEILINGS).unwrap();
        assert_eq!(worker_translate::answer(&bytes, &v1::CEILINGS), Some(worker));
    }
}

#[test]
fn an_admitted_landed_ask_answers_from_the_domain_without_a_commit() {
    use temper_engine_domain_forge_change as change;
    let (mut service, run) = fixtures::claimed_chat();
    seed_reds(&mut service, 77);
    let head = [37; 32];
    let dependency = 78;
    let mut asking = check_change_row(run.task);
    asking.change.early = change::Early::Started(Box::new([change::StartedFrom { task: dependency, head }]));
    let mut upstream = check_change_row(dependency);
    upstream.change.state = change::State::Landed { merge: [38; 32], since: skein_lib::Wall::EPOCH };
    for row in [asking, upstream] {
        service
            .engine
            .as_mut()
            .unwrap()
            .step(root::Event::Forge(Box::new(forge::Event::Restore { record: forge::Stored::Change(Box::new(row)) })));
    }
    let before = service.engine.as_ref().unwrap().domain.deployment().commits;
    for (head, expected) in [(head, root::wire::Answer::Landed), ([39; 32], root::wire::Answer::Unlanded)] {
        assert_eq!(
            root::wire::answer(
                &service.engine.as_ref().unwrap().domain,
                &test_access::core(service.engine.as_ref().unwrap().domain.test_engine())
                    .tasks
                    .run_context(run.task)
                    .unwrap(),
                run.attempt,
                root::wire::Ask::Landed { head }
            ),
            expected
        );
        let bytes = payload::ask(&v1::Ask::Landed(v1::Head { head }));
        assert_eq!(
            answer(&mut service, &run, &bytes, 19),
            host::AskAnswer::Bytes(crate::translate::answer(expected, &v1::CEILINGS).unwrap())
        );
    }
    assert_eq!(service.engine.as_ref().unwrap().domain.deployment().commits, before);
}

#[test]
fn an_attempt_without_a_push_destination_is_refused_admission() {
    let (mut service, run) = fixtures::claimed_chat();
    let before = service.engine.as_ref().unwrap().domain.deployment().commits;
    let bytes = payload::ask(&v1::Ask::Admit(Box::new(v1::Admit {
        documents_parent: None,
        merge_base: None,
        finish_hook: false,
        claims: None,
        documents: None,
        offer: None,
        rewind: false,
        tag: 7,
        branch: b"change/7".as_slice().into(),
        expected: None,
        commit: [3; 32],
    })));
    let host::AskAnswer::Bytes(bytes) = answer(&mut service, &run, &bytes, 19) else { panic!("push admission answer") };
    assert_eq!(
        v1::Answer::decode(&fixtures::wire_limits(), &mut skein_lib::Reader::new(&bytes)).unwrap(),
        v1::Answer::Unadmitted(v1::Unadmitted { words: b"this attempt may not push to change/7".as_slice().into() })
    );
    assert_eq!(service.engine.as_ref().unwrap().domain.deployment().commits, before);
}

// State-only landed reads use the domain step fixture in route/forge_route/tests/reds.rs.
