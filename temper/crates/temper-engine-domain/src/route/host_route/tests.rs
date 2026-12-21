use super::*;
use crate::tests::guides::{ATTEMPT, CHANNEL, claimed_in};
use jig_domain_authority::{Answer, Executor, ExecutorFinding, Source};
use jig_domain_core::{self as core, CallPart, test_access};
use jig_domain_fleet as fleet;
use skein_lib::Queue;

#[test]
fn a_staged_read_refusal_names_the_call_before_rendering() {
    let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
    let key = CallKey { task, attempt: ATTEMPT, completion: 1, position: 0 };
    let staged = Staged {
        start_contract: false,
        task,
        attempt: ATTEMPT,
        name: b"one read".as_slice().into(),
        tool: b"read_forge".as_slice().into(),
        body: Call {
            completion: key.completion,
            position: key.position,
            tool: crate::Tool::ReadForge {
                repository: skein_forge::api::Repository { forge: 1, repository: 1 },
                read: skein_forge::api::Read::Settings,
            },
        },
        reply_bound: None,
        first_read_check: 0,
    };
    let finding = jig_domain_authority::Finding::Grant { source: Source::Task };
    let refusal = host::AdmissionRefusal {
        check_position: 0,
        refused: ops::Refused {
            at: None,
            why: ops::Why::Denied { answer: Answer::Refuse, findings: Box::new([finding]) },
        },
        detail: host::AdmissionDetail::Read,
    };
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    admission_refused(&mut domain, &env, &mut decision, ReplyTo::new(Token::new(1)), key, staged, refusal);
    assert_eq!(
        domain.facts.pop(),
        Some(crate::Fact::ReadRefused {
            task,
            attempt: ATTEMPT,
            tool: b"read_forge".as_slice().into(),
            layer: "authority",
            reason: "connector read denied",
            findings: Box::new([finding]),
            error: None,
            job: None,
        }),
    );
}

#[test]
fn a_delegate_with_no_follow_queue_answers_without_creating_a_task() {
    use jig_domain_core::tasks;
    const FOLLOWS: &[u8] = b"3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa,bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const REFUSAL: &[u8] = b"follows: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: the follow has no queue";
    let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
    let key = CallKey { task, attempt: ATTEMPT, completion: 1, position: 0 };
    let right = Token::new(1);
    let context = test_access::core(&domain.engine).tasks.run_context(task).expect("claimed task");
    let mut flight = Flight::new(
        key,
        b"port".as_slice().into(),
        b"delegate".as_slice().into(),
        FlightRender::PersonRoles(Box::new([])),
    );
    flight.project = Some(context.project);
    domain.host_calls.begin_render(right, flight).expect("delegate flight");
    let member = crate::Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        deadline: tasks::Deadline::Named,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: jig_domain_core::people::Budget::Named,
        executor: tasks::Executor::Procedure { connector: domain.config.forge_connector, code: 1 },
        spec: tasks::Spec {
            parameters: Box::new([tasks::Parameter::Bytes { name: 18, value: FOLLOWS.into() }]),
            ..context.spec.clone()
        },
        contract: tasks::Contract::Change {
            connector: domain.config.forge_connector,
            kind: 1,
            words: env.limits.tasks.result_bytes,
            choices: Box::new([]),
        },
        authority: context.authority.clone(),
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: None,
    };
    crate::route::delegate_call(&mut domain, &env, ReplyTo::new(right), key, Box::new([member]));
    let Some(Work::Engine(core::Event::Hosting(Hosting::Answered { to, answer: Some(call) }))) = domain.work.pop()
    else {
        panic!("the refused delegation answers its caller");
    };
    assert_eq!(to.into_token(), right);
    assert_eq!(call.answer, SettledAnswer::Host { error: true, body: REFUSAL.into() });
    assert!(domain.work.is_empty(), "the refused delegation does not reach task creation");
}

#[test]
fn a_batch_records_one_questions_notice_if_any_member_asked() {
    const NOTICE: &[u8] = b"Ignored questions: questions always go up.";
    let limits = crate::tests::resume_fixture::limits();
    let domain = Domain::new(crate::tests::resume_fixture::config(7), &limits).expect("bounded domain");
    let call = crate::ChangeCall::words(b"Fix the example".as_slice().into(), None);
    let marked = crate::ChangeCall { questions_ignored: true, ..call.clone() };
    for (batch, expected) in [
        ([&call, &call], None),
        ([&marked, &call], Some(NOTICE)),
        ([&call, &marked], Some(NOTICE)),
        ([&marked, &marked], Some(NOTICE)),
    ] {
        let FlightRender::Change(choice) = change_choice(&domain, 1, &batch) else {
            panic!("a batch of changes has change reply context")
        };
        match (choice.ignored.as_ref(), expected) {
            ([], None) => {}
            ([notice], Some(expected)) => assert_eq!(notice.as_ref(), expected),
            (notices, expected) => panic!("expected {expected:?}; got {notices:?}"),
        }
    }
}

#[test]
fn a_change_refusal_keeps_the_named_producer_words() {
    const PRODUCER: u32 = 12;
    const NAME: &[u8] = b"one change";
    const TOOL: &[u8] = b"change";
    let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
    let key = CallKey { task, attempt: ATTEMPT, completion: 1, position: 0 };
    let run = Token::new(task);
    let attempt = Token::new(ATTEMPT);
    let state = test_access::core_mut(&mut domain.engine);
    let right = fleet::admit_call(&mut state.fleet, &env.limits.fleet, CHANNEL, (run, attempt), NAME, true, true)
        .expect("a pending change call")
        .into_token();
    let part = CallPart::DelegationDenied { answer: Answer::Refuse, findings: Box::new([]) };
    state.calls.seed_decision(key, part.clone());
    let context = ChangeChoice { named: None, project: 1, producers: Box::new([PRODUCER]), ignored: Box::new([]) };
    let flight = Flight::new(key, NAME.into(), TOOL.into(), FlightRender::Change(Box::new(context)));
    domain.host_calls.begin_render(right, flight).unwrap();
    let mut requests = Queue::with_capacity(1);
    requests.push(core::Request::Held(Peer::Hosting(host::Assemble::Answer {
        to: ReplyTo::new(right),
        key,
        part,
        executors: Box::new([ExecutorFinding {
            member: 0,
            executor: Executor::Charter(PRODUCER),
            source: Source::Task,
        }]),
    })));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::tests::route_requests_for_test(&mut domain, &env, &mut decision, requests);
    crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, false);
    let _render = crate::tests::host_ports::next(&mut domain, &env);
    let rendered = crate::WorkerInput::RenderedHostCall {
        to: ReplyTo::new(right),
        answer: SettledAnswer::Host { error: true, body: b"denied".as_slice().into() },
    };
    crate::try_step(&mut domain, &env, crate::Event::Worker(rendered)).unwrap();
    assert_eq!(
        crate::tests::host_ports::next(&mut domain, &env),
        Request::Worker(crate::WorkerRequest::Deliver(Delivery::Host(Box::new(HostDelivery::Answer {
            channel: CHANNEL,
            task,
            attempt: ATTEMPT,
            name: NAME.into(),
            call: SettledCall {
                serial: 1,
                tool: TOOL.into(),
                answer: SettledAnswer::Host {
                    error: true,
                    body: b"Change member 1: producer charter 12; denied".as_slice().into(),
                },
            },
        }))))
    );
}

#[test]
fn an_amendment_names_the_fields_it_sets_and_the_tracking_it_carries() {
    use jig_domain_core::tasks;
    type Amend = fn(&mut tasks::Amendment, &tasks::LlmChoice, &tasks::Spec);
    let empty = || tasks::Amendment {
        wake_mark: None,
        cadence: None,
        name: None,
        tracked: None,
        addressed: None,
        instructions: None,
        release: None,
        spec: None,
        wake: None,
        dependencies: None,
        authority: None,
        llm: None,
        reason: Box::new([]),
    };
    let llm = tasks::LlmChoice {
        account: None,
        main: Some(tasks::ModelEffort { model: 0, effort: None, speed: None }),
        subagents: Some(Box::new([])),
        later: None,
    };
    let spec = tasks::Spec {
        job: None,
        asks: false,
        words: b"new words".as_slice().into(),
        parameters: Box::new([]),
        inputs: Box::new([]),
    };
    let rows: [(Amend, u8); 5] = [
        (|_, _, _| {}, 0),
        (|amendment, llm, _| amendment.llm = Some(llm.clone()), crate::Changed::LLM),
        (|amendment, _, spec| amendment.spec = Some(spec.clone()), crate::Changed::SPEC),
        (|amendment, _, _| amendment.instructions = Some(b"go".as_slice().into()), crate::Changed::INSTRUCTIONS),
        (|amendment, _, _| amendment.dependencies = Some(Box::new([])), crate::Changed::DEPENDENCIES),
    ];
    for (set, fields) in rows {
        let mut amendment = empty();
        set(&mut amendment, &llm, &spec);
        assert_eq!(crate::Changed::amendment(&amendment), crate::Changed { tracked: None, fields });
    }
    // Several fields at once name each, and an amendment's tracking rides beside them.
    let mut amendment = empty();
    amendment.llm = Some(llm);
    amendment.spec = Some(spec);
    amendment.tracked = Some(tasks::Tracking::Tracked { priority: 1 });
    assert_eq!(
        crate::Changed::amendment(&amendment),
        crate::Changed { tracked: amendment.tracked, fields: crate::Changed::LLM | crate::Changed::SPEC }
    );
}

#[test]
fn a_rendered_read_answers_its_call_without_replacing_a_settled_mutation_answer() {
    const NAME: &[u8] = b"one call";
    const MUTATION: &[u8] = b"mutation answer";
    const READ: &[u8] = b"read answer";
    let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
    let key = CallKey { task, attempt: ATTEMPT, completion: 1, position: 0 };
    let state = test_access::core_mut(&mut domain.engine);
    let right = fleet::admit_call(
        &mut state.fleet,
        &env.limits.fleet,
        CHANNEL,
        (Token::new(task), Token::new(ATTEMPT)),
        NAME,
        false,
        true,
    )
    .expect("a pending read call")
    .into_token();
    state.calls.seed_decision(key, CallPart::Unavailable);
    let settled = SettledCall {
        serial: 1,
        tool: b"delegate".as_slice().into(),
        answer: SettledAnswer::Host { error: false, body: MUTATION.into() },
    };
    state.calls.seed_settled(key, settled.clone());
    let mut flight = Flight::new(key, NAME.into(), b"read_task".as_slice().into(), FlightRender::RunRead);
    flight.kept = Some(Box::new(calls::KeptAnswer { bytes: Some(0), executors: Box::new([]) }));
    domain.host_calls.begin_render(right, flight).unwrap();
    let rendered = crate::WorkerInput::RenderedHostCall {
        to: ReplyTo::new(right),
        answer: SettledAnswer::Host { error: false, body: READ.into() },
    };
    let before = test_access::core(&domain.engine).call_record(key);
    crate::try_step(&mut domain, &env, crate::Event::Worker(rendered)).unwrap();
    let Request::Worker(crate::WorkerRequest::Deliver(Delivery::Host(delivery))) =
        crate::tests::host_ports::next(&mut domain, &env)
    else {
        panic!("the read's answer reaches the worker")
    };
    let HostDelivery::Answer { name, call, .. } = *delivery else { panic!("an answer: {delivery:?}") };
    assert_eq!(name.as_ref(), NAME);
    assert_eq!(call.answer, SettledAnswer::Host { error: false, body: READ.into() }, "the read is answered");
    assert_eq!(test_access::core(&domain.engine).call_record(key), before, "the mutation's retained answer stays");
    let Some(record) = before else { panic!("the mutation's call record") };
    assert_eq!(record.settled, Some(settled));
}

#[test]
fn a_denied_branch_file_read_renders_the_phase_that_was_denied() {
    use skein_forge::api::Read;
    // The branch phase is the first read check; the file phase the next. Neither forge read has been made.
    for (check_position, tool, read) in [
        (0, b"read_branch".as_slice(), Some(Read::Branch { branch: b"other".as_slice().into() })),
        (1, b"read_file", None),
    ] {
        let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
        let key = CallKey { task, attempt: ATTEMPT, completion: 1, position: 1 };
        let staged = Staged {
            start_contract: false,
            task,
            attempt: ATTEMPT,
            name: b"one read".as_slice().into(),
            tool: b"read_forge".as_slice().into(),
            body: Call {
                completion: key.completion,
                position: key.position,
                tool: crate::Tool::ReadBranchFile {
                    repository: None,
                    branch: b"other".as_slice().into(),
                    path: b"file".as_slice().into(),
                    max_bytes: 0,
                },
            },
            reply_bound: None,
            first_read_check: 0,
        };
        let finding = jig_domain_authority::Finding::Grant { source: Source::Task };
        let refusal = host::AdmissionRefusal {
            check_position,
            refused: ops::Refused {
                at: None,
                why: ops::Why::Denied { answer: Answer::Refuse, findings: Box::new([finding]) },
            },
            detail: host::AdmissionDetail::Read,
        };
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        admission_refused(&mut domain, &env, &mut decision, ReplyTo::new(Token::new(1)), key, staged, refusal);
        let flight = domain.host_calls.render(&Token::new(1)).expect("the denied call's flight");
        assert_eq!(flight.tool.as_ref(), tool, "check {check_position}");
        let read = match read {
            Some(read) => Some(Box::new(read)),
            None => None,
        };
        assert_eq!(flight.render.read(), read, "check {check_position}");
    }
}
