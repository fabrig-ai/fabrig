//! Host calls cross the engine's attempt, authority and recall fences.
use super::guides::{ATTEMPT, CHANNEL, claimed_in, place_claim};
use super::{projection_settled, resume_fixture as fixture};
use crate::{
    Call, CallAnswer, CallInput, Delivery, Domain, Event, HostDelivery, IncomingCall, Limits, Request, StoreInput,
    StoreRequest, Tool, WorkerInput, WorkerRequest,
};
use jig_domain_core as core;
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Env, List, Queue, Token, Wall};

const COMPLETION: u32 = 1;
const CALL: &[u8] = b"one typed call";
pub(super) const PROJECT: u32 = 1;
const OTHER_PROJECT: u32 = 2;
const NOTE: u64 = 9;
const EXPECTED_REVISION: u32 = 3;

pub(super) fn arrival(task: u64, attempt: u64, tool: &[u8], decoded: Tool) -> Event {
    Event::Worker(WorkerInput::Call {
        channel: CHANNEL,
        call: Box::new(IncomingCall {
            start_contract: false,
            run: Token::new(task),
            attempt: Token::new(attempt),
            name: CALL.into(),
            tool: tool.into(),
            input: Box::new([]),
            writes: false,
            deadline: Duration::from_secs(30),
            decoded: CallInput::Tool(Call { completion: COMPLETION, position: 0, tool: decoded }),
        }),
    })
}

pub(crate) fn next(root: &mut Domain, env: &Env<Limits>) -> Request {
    let mut out = Queue::uncapped();
    for _ in 0_u32..16 {
        if !root.work.is_empty() {
            crate::try_step(root, env, Event::Resume).unwrap();
        }
        crate::release(root, env, &mut out);
        while let Some(request) = out.pop() {
            if let Request::ToChild(resume) = request {
                crate::try_step(root, env, Event::Released(resume)).unwrap();
            } else if let Request::Store(StoreRequest::Commit { number, .. }) = request {
                crate::try_step(root, env, Event::Store(StoreInput::Committed { number, fill: 0 })).unwrap();
            } else {
                assert!(out.is_empty(), "the call produces one output at a time: {out:?}");
                return request;
            }
        }
    }
    panic!("the call's next output is due")
}

fn see() -> Tool {
    Tool::See { line: b"settings".as_slice().into(), from: 0, page: None }
}

#[test]
fn a_stale_staged_call_has_no_host_reply() {
    let (mut root, env, task) = claimed_in(jig_domain_link::Phase::Active);
    core::test_access::core_mut(&mut root.engine).counters = core::Counters::new(root.deployment());
    crate::try_step(&mut root, &env, arrival(task, ATTEMPT - 1, b"see", see())).unwrap();
    let mut out = Queue::uncapped();
    crate::release(&mut root, &env, &mut out);
    crate::release(&mut root, &env, &mut out);
    assert!(out.is_empty(), "no reply to an unowned attempt: {out:?}");
    assert!(root.host_calls.renders_empty());
}

#[test]
fn a_staged_retry_replays_only_the_settled_bytes() {
    let (mut root, env, task) = claimed_in(jig_domain_link::Phase::Active);
    let key = core::CallKey { task, attempt: ATTEMPT, completion: COMPLETION, position: 0 };
    let state = core::test_access::core_mut(&mut root.engine);
    state.calls.seed_decision(key, core::CallPart::Unavailable);
    state.calls.seed_settled(
        key,
        core::SettledCall {
            serial: 1,
            tool: b"see".as_slice().into(),
            answer: core::SettledAnswer::Host { error: false, body: b"first answer".as_slice().into() },
        },
    );
    crate::try_step(&mut root, &env, arrival(task, ATTEMPT, b"see", Tool::Unavailable)).unwrap();
    assert_eq!(
        next(&mut root, &env),
        Request::Worker(WorkerRequest::Deliver(Delivery::Host(Box::new(HostDelivery::Answer {
            channel: CHANNEL,
            task,
            attempt: ATTEMPT,
            name: CALL.into(),
            call: core::SettledCall {
                serial: 1,
                tool: b"see".as_slice().into(),
                answer: core::SettledAnswer::Host { error: false, body: b"first answer".as_slice().into() },
            },
        }))))
    );
    assert!(root.host_calls.renders_empty());
}

/// The default charter and authority can be narrowed independently in this fixture.
pub(super) fn claim_with_tools(remove: u64, tracked: Option<u32>) -> (Domain, Env<Limits>, u64) {
    claim_with_records(remove, tracked, &[])
}

fn claim_with_records(remove: u64, tracked: Option<u32>, records: &[crate::Record]) -> (Domain, Env<Limits>, u64) {
    claim(remove, tracked, records, 0)
}

/// A claim whose role may write notes of its own goal.
pub(super) fn claim_with_goal_notes() -> (Domain, Env<Limits>, u64) {
    claim(0, Some(PROJECT), &[], jig_domain_authority::Scopes::GOAL.0)
}

fn claim(remove: u64, tracked: Option<u32>, records: &[crate::Record], notes: u8) -> (Domain, Env<Limits>, u64) {
    claim_offering(remove, 0, tracked, records, notes)
}

/// A claim offered the families it keeps, less `remove`, and `add` besides.
pub(super) fn claim_offering(
    remove: u64,
    add: u64,
    tracked: Option<u32>,
    records: &[crate::Record],
    notes: u8,
) -> (Domain, Env<Limits>, u64) {
    let mut config = fixture::config(7);
    let families = config.core.settings.tools;
    let offered = ((families.ask.0 | families.note.0 | families.recall.0 | families.settings) & !remove) | add;
    config.core.defaults.rules.ceiling.tools.0 |= offered;
    config.core.seed_projects[0].policy.policy.ceiling.tools.0 |= offered;
    config.core.defaults.rules.ceiling.notes.0 |= notes;
    config.core.seed_projects[0].policy.policy.ceiling.notes.0 |= notes;
    let mut limits = fixture::limits();
    // A document call holds its index pages' and entry's slots until each is reclaimed.
    if notes != 0 {
        limits.loads.loads = limits.loads.loads.saturating_add(2);
    }
    let (mut root, env) = fixture::root_with_records(config, &limits, records);
    fixture::settle_runtime(&mut root, &env);
    let mut authority = super::held_assignment().run.authority;
    authority.tools = tasks::Tools(offered);
    authority.notes.0 |= notes;
    let task = projection_settled::make_task_with_budget(
        &mut root,
        &env,
        tracked,
        tasks::Executor::Agent { charter: 1 },
        tasks::Party::Deployment { project: PROJECT },
        authority,
        1,
    );
    place_claim(jig_domain_link::Phase::Active, (root, env, task))
}

fn rendered_answer(root: &mut Domain, env: &Env<Limits>) -> CallAnswer {
    let Request::Worker(WorkerRequest::Deliver(Delivery::Host(host))) = next(root, env) else {
        panic!("no host render delivery")
    };
    let HostDelivery::Render { answer, .. } = *host else { panic!("no typed call response: {host:?}") };
    answer
}

#[test]
fn an_ungranted_tool_is_denied_by_the_engine() {
    let (mut root, env, task) = claim_with_tools(core::ToolFamilies::JIG.ask.0, None);
    crate::try_step(&mut root, &env, arrival(task, ATTEMPT, b"see", see())).unwrap();
    let CallAnswer::ToolDenied { answer, .. } = rendered_answer(&mut root, &env) else { panic!("tool denial") };
    assert_eq!(answer, jig_domain_authority::Answer::Refuse);
}

fn refused_document(missing: u64, family: crate::NoteFamily, verdict: jig_domain_authority::Answer) {
    let (mut root, env, task) = claim_with_tools(missing, Some(1));
    let action = crate::DocumentAction::Write;
    let tool = Tool::Document { action, body: b"# Own goal\n\nWords.".as_slice().into() };
    crate::try_step(&mut root, &env, arrival(task, ATTEMPT, b"document", tool)).unwrap();
    let CallAnswer::Document(answer) = rendered_answer(&mut root, &env) else { panic!("document refusal") };
    let crate::DocumentOutcome::Refused(crate::DocumentRefusal::Denied { family: refused, answer: why, .. }) =
        answer.outcome
    else {
        panic!("typed denial for the document's family")
    };
    assert_eq!((refused, why), (family, verdict));
}

#[test]
fn a_document_retains_its_recall_refusal_family() {
    refused_document(
        core::ToolFamilies::JIG.recall.0,
        crate::NoteFamily::Recall,
        jig_domain_authority::Answer::Propose,
    );
}

#[test]
fn a_document_retains_its_note_refusal_family() {
    refused_document(core::ToolFamilies::JIG.note.0, crate::NoteFamily::Note, jig_domain_authority::Answer::Refuse);
}

fn note(scope: notes::Scope, revision: u32) -> crate::Record {
    crate::Record::Core(core::Record::Notes(notes::Record::Entry(notes::Entry {
        name: NOTE,
        scope,
        revision,
        changed: Wall::EPOCH,
        description: b"A settings change".as_slice().into(),
        body: b"must not go to settings decode".as_slice().into(),
        author: notes::Author::Task { task: 1, attempt: ATTEMPT },
        references: List::with_capacity(0),
    })))
}

fn refused_note(rows: Box<[crate::Record]>, expected: &[u8]) {
    let (mut root, env, task) = claim_with_tools(0, None);
    let tool = Tool::ProposeSettingsNote {
        note: NOTE,
        revision: EXPECTED_REVISION,
        against: 1,
        reason: b"why".as_slice().into(),
    };
    crate::try_step(&mut root, &env, arrival(task, ATTEMPT, b"propose_settings", tool)).unwrap();
    let Request::Store(StoreRequest::Load { owner, .. }) = next(&mut root, &env) else { panic!("note load") };
    crate::try_step(&mut root, &env, Event::Store(StoreInput::Loaded { owner, rows, next: None })).unwrap();
    assert_eq!(
        next(&mut root, &env),
        Request::Worker(WorkerRequest::Deliver(Delivery::Host(Box::new(HostDelivery::Answer {
            channel: CHANNEL,
            task,
            attempt: ATTEMPT,
            name: CALL.into(),
            call: core::SettledCall {
                serial: 0,
                tool: b"propose_settings".as_slice().into(),
                answer: core::SettledAnswer::Host { error: true, body: expected.into() },
            },
        }))))
    );
}

#[test]
fn a_missing_settings_note_keeps_its_empty_load_reply() {
    refused_note(Box::new([]), b"settings note missing or exceeds load bounds");
}

#[test]
fn a_settings_note_out_of_scope_stays_inaccessible() {
    refused_note(
        Box::new([note(notes::Scope::Project { project: OTHER_PROJECT }, EXPECTED_REVISION)]),
        b"settings note inaccessible",
    );
}

#[test]
fn a_settings_note_read_at_a_newer_revision_refuses() {
    refused_note(
        Box::new([note(notes::Scope::Project { project: PROJECT }, EXPECTED_REVISION + 1)]),
        b"settings note revision moved; recall and submit its revision",
    );
}

#[test]
fn a_note_write_to_another_project_is_refused() {
    use jig_domain_authority::{Finding, Source};
    use jig_domain_contract::ops::Op;
    let (mut root, env, task) = claim_with_tools(0, None);
    let entry = notes::New {
        name: 0,
        scope: notes::Scope::Project { project: OTHER_PROJECT },
        description: b"A note".as_slice().into(),
        body: b"Words".as_slice().into(),
        author: notes::Author::Task { task: 0, attempt: 0 },
        references: List::with_capacity(0),
    };
    let mut event = arrival(task, ATTEMPT, b"note", Tool::Unavailable);
    let Event::Worker(WorkerInput::Call { call, .. }) = &mut event else { unreachable!("call fixture") };
    call.decoded = CallInput::Jig {
        from: 0,
        decoded: core::engine::host::Decoded::Act {
            completion: COMPLETION,
            position: 0,
            carrying: None,
            op: Box::new(Op::Note { entry, recalled: None, headline: None, records: Box::new([]) }),
        },
    };
    crate::try_step(&mut root, &env, event).unwrap();
    assert_eq!(
        rendered_answer(&mut root, &env),
        CallAnswer::ToolDenied {
            answer: jig_domain_authority::Answer::Refuse,
            findings: Box::new([Finding::Scope { source: Source::Task }]),
        }
    );
}

/// The startup fixture has finished restoring; deliver its proof notice at the root's port.
pub(crate) fn restored_proof(root: &mut Domain, env: &Env<Limits>, task: u64, run: crate::link::Run) {
    use core::engine::{Peer, host::Assemble};
    let crate::link::Run { attempt, project, requester, executor, contract, channel: _ } = run;
    let mut requests = Queue::with_capacity(1);
    requests.push(core::Request::Now(Peer::Hosting(Assemble::ProofRestored {
        task,
        attempt,
        project,
        requester,
        executor,
        contract,
        tools: fixture::charter().policy.tools,
    })));
    let mut decision = crate::Decision::decide(&mut root.journal, &env.limits.journal);
    super::route_requests_for_test(root, env, &mut decision, requests);
    super::accept_test_decision(root, &env.limits.journal, decision, false);
}

#[test]
fn a_restored_change_attempt_names_its_pushed_resource() {
    use temper_engine_domain_forge as forge;
    const TASK: u64 = 8;
    const CONNECTOR: u16 = 0; // the step fixture declares connector zero
    const REPOSITORY: u32 = 42;
    const CHANGE: u16 = 15;
    let (mut root, env) = fixture::root();
    restored_proof(
        &mut root,
        &env,
        TASK,
        crate::link::Run {
            channel: None,
            attempt: ATTEMPT,
            project: PROJECT,
            requester: tasks::Party::Person(1),
            executor: tasks::Executor::Agent { charter: 1 },
            contract: tasks::Contract::Change { connector: CONNECTOR, kind: CHANGE, words: 30, choices: Box::new([]) },
        },
    );
    let hold = forge::Hold {
        task: TASK,
        name: forge::Name {
            forge: 1,
            repository: REPOSITORY,
            what: forge::What::Branch(Box::new([b"change".as_slice().into()])),
        },
        writer: Some(forge::Writer::Run { task: TASK, attempt: ATTEMPT }),
        beside: None,
        caught_up: None,
        start_head: None,
        dot_goal: forge::DotGoal::Unrecorded,
        design_writers: Box::new([]),
        drift: None,
    };
    root.forge.restore_begin(env.wall);
    forge::step(
        &mut root.forge,
        &crate::translate::environment_forge(&env),
        forge::Event::Restore { record: forge::Stored::Hold(hold) },
        &mut Queue::uncapped(),
    );
    let mut parts = crate::Parts::none();
    parts.pushed = Box::new([forge::Pushed { tag: forge::tag(1, REPOSITORY), commit: [1; 32], checked: true }]);
    assert_eq!(root.change_resource(TASK, ATTEMPT, &parts), Some((CONNECTOR, CHANGE, u64::from(REPOSITORY))));
}

#[test]
fn a_restored_requester_is_you_in_the_settings_inventory() {
    const OWNER: u64 = 1;
    use jig_domain_people as people;
    let (mut root, env, task) = claim_with_records(
        0,
        None,
        &[
            crate::Record::Core(core::Record::People(people::Stored::Person {
                number: OWNER,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 0, subject: b"owner".as_slice().into() },
                    login: b"owner".as_slice().into(),
                    name: b"Owner".as_slice().into(),
                },
            })),
            crate::Record::Core(core::Record::People(people::Stored::Roles {
                project: PROJECT,
                holdings: Box::new([people::Holding { person: OWNER, role: people::Role::Owner }]),
            })),
        ],
    );
    restored_proof(
        &mut root,
        &env,
        task,
        crate::link::Run {
            channel: None,
            attempt: ATTEMPT,
            project: PROJECT,
            requester: tasks::Party::Person(OWNER),
            executor: tasks::Executor::Agent { charter: 1 },
            contract: tasks::Contract::Report { words: 30 },
        },
    );
    let mut event = arrival(task, ATTEMPT, b"settings", Tool::Unavailable);
    let Event::Worker(WorkerInput::Call { call, .. }) = &mut event else { unreachable!("call fixture") };
    call.decoded = CallInput::Jig {
        from: 0,
        decoded: core::engine::host::Decoded::Read {
            completion: COMPLETION,
            position: 0,
            standing: core::reads::Standing::Itself,
            read: core::reads::Read::Settings,
        },
    };
    crate::try_step(&mut root, &env, event).unwrap();
    let Request::Worker(WorkerRequest::Deliver(Delivery::Host(host))) = next(&mut root, &env) else {
        panic!("settings delivery")
    };
    let HostDelivery::Settings { people, .. } = *host else { panic!("settings inventory") };
    let [owner] = people.as_ref() else { panic!("the only member is the owner: {people:?}") };
    assert_eq!((owner.person, owner.you), (OWNER, true));
}
