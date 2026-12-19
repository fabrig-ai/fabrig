//! Host calls cross the engine's attempt, authority and recall fences.
use super::guides::{ATTEMPT, CHANNEL, claimed_in, place_claim};
use super::{projection_settled, resume_fixture as fixture};
use crate::{
    Call, CallAnswer, CallInput, Delivery, Domain, Event, HostDelivery, IncomingCall, Limits, Request, StoreInput,
    StoreRequest, Tool, WorkerInput, WorkerRequest,
};
use jig_domain_core::{self as core, settings as s};
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Env, List, Queue, ReplyTo, Token, Wall};

const COMPLETION: u32 = 1;
const CALL: &[u8] = b"one typed call";
pub(super) const PROJECT: u32 = 1;
const OTHER_PROJECT: u32 = 2;
const NOTE: u64 = 9;
const EXPECTED_REVISION: u32 = 3;
const NOTE_BODY: &[u8] = b"{\"items\":[]}";

pub(super) fn arrival(task: u64, attempt: u64, tool: &[u8], decoded: Tool) -> Event {
    named_arrival(
        task,
        attempt,
        CALL,
        tool,
        CallInput::Tool(Call { completion: COMPLETION, position: 0, tool: decoded }),
    )
}

fn named_arrival(task: u64, attempt: u64, name: &[u8], tool: &[u8], decoded: CallInput) -> Event {
    Event::Worker(WorkerInput::Call {
        channel: CHANNEL,
        call: Box::new(IncomingCall {
            start_contract: false,
            run: Token::new(task),
            attempt: Token::new(attempt),
            name: name.into(),
            tool: tool.into(),
            input: Box::new([]),
            writes: false,
            deadline: Duration::from_secs(30),
            decoded,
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

/// The call's outputs once it is stepped and released: what the worker is told and whether anything commits.
fn outputs_of(root: &mut Domain, env: &Env<Limits>, event: Event) -> Queue<Request> {
    crate::try_step(root, env, event).unwrap();
    let mut out = Queue::uncapped();
    let mut all = Queue::uncapped();
    for _ in 0_u32..4 {
        if !root.work.is_empty() {
            crate::try_step(root, env, Event::Resume).unwrap();
        }
        crate::release(root, env, &mut out);
        while let Some(request) = out.pop() {
            if let Request::Store(StoreRequest::Commit { number, .. }) = &request {
                crate::try_step(root, env, Event::Store(StoreInput::Committed { number: *number, fill: 0 })).unwrap();
            }
            all.push(request);
        }
    }
    all
}

/// The answers the worker is given under `name`, and whether any commit came with them.
fn answered_under(outputs: &Queue<Request>, name: &[u8]) -> (Option<core::SettledAnswer>, u32, bool) {
    let (mut answer, mut relays, mut commit) = (None, 0_u32, false);
    for request in outputs {
        if let Request::Worker(WorkerRequest::Deliver(Delivery::Host(host))) = request
            && let HostDelivery::Answer { name: named, call, .. } = host.as_ref()
            && named.as_ref() == name
        {
            answer = Some(call.answer.clone());
            relays = relays.saturating_add(1);
        } else if let Request::Worker(WorkerRequest::Deliver(Delivery::Link {
            down: jig_domain_host::LinkDown::Relayed { call, .. },
            ..
        })) = request
            && call.as_ref() == name
        {
            relays = relays.saturating_add(1);
        } else if let Request::Store(StoreRequest::Commit { .. }) = request {
            commit = true;
        }
    }
    (answer, relays, commit)
}

#[test]
fn a_call_answered_at_decode_is_relayed_with_no_commit_and_leaves_no_record() {
    for (error, text) in [(true, b"unknown tool".as_slice()), (false, b"answer made at decode")] {
        let (mut root, env, task) = claimed_in(jig_domain_link::Phase::Active);
        outputs_of(&mut root, &env, Event::Resume);
        let answer = core::SettledAnswer::Host { error, body: text.into() };
        let event = named_arrival(task, ATTEMPT, b"undecodable", b"unknown", CallInput::Answered(answer.clone()));
        let outputs = outputs_of(&mut root, &env, event);
        let (given, relays, commit) = answered_under(&outputs, b"undecodable");
        assert_eq!((given, relays), (Some(answer), 1), "error {error}: relayed once, as given");
        assert!(!commit, "error {error}: nothing commits: {outputs:?}");
        let state = core::test_access::core(&root.engine);
        assert!(state.calls.decisions().is_empty(), "error {error}: the call leaves no retained decision");
        // A corrected call under a new name is decided on its own, once.
        let corrected = named_arrival(
            task,
            ATTEMPT,
            b"corrected",
            b"engine",
            CallInput::Tool(Call { completion: COMPLETION, position: 1, tool: Tool::Unavailable }),
        );
        let outputs = outputs_of(&mut root, &env, corrected);
        let (_, relays, _) = answered_under(&outputs, b"corrected");
        assert_eq!(relays, 1, "error {error}: the corrected call is relayed once: {outputs:?}");
    }
}

/// A call's reply bound is its worker's, else the local agent's, and a task read's room follows it
/// within the call answer and the journal's room, or the documents' window where none is named.
#[test]
fn a_task_reads_room_follows_its_workers_reply_bound_then_the_local_agents() {
    const WINDOW: u32 = 512;
    const REPLY: u32 = 2048;
    const SMALL: u32 = 1024;
    const ANSWER: u32 = 16_384;
    // (case, the local agent's bound, the one the worker names, the call's bound, the task read's room)
    for (case, local, worker, bound, room) in [
        ("no bound named: the documents' window", None, None, None, WINDOW),
        ("the local agent's where the worker names none", Some(REPLY), None, Some(REPLY), REPLY),
        ("the worker's past the documents' window", None, Some(REPLY), Some(REPLY), REPLY),
        ("the worker's smaller one over the local agent's", Some(REPLY), Some(SMALL), Some(SMALL), SMALL),
        ("the worker's larger one over the local agent's", Some(SMALL), Some(REPLY), Some(REPLY), REPLY),
        ("a bound past the call answer is cut to it", None, Some(65_536), Some(65_536), ANSWER),
    ] {
        let (mut root, _env, _task) = claimed_in(jig_domain_link::Phase::Active);
        root.limits.documents.text_bytes = WINDOW;
        root.limits.call_answer_bytes = ANSWER;
        root.limits.journal.transcript_bytes = 262_144;
        root.limits.host_reply_bytes = local;
        if worker.is_some() {
            let admitted = crate::link::Worker { position: 0, reply_bound: worker };
            assert!(root.worker_admissions.insert(CHANNEL, admitted).unwrap().is_none(), "{case}");
        }
        assert_eq!(root.attempt_reply_bound(CHANNEL), bound, "{case}");
        assert_eq!(crate::limits::task_read_room(&root.limits, bound), room, "{case}");
    }
    // The journal's room, less the answer's carrier, holds a bound the call answer would allow.
    let (mut root, _env, _task) = claimed_in(jig_domain_link::Phase::Active);
    root.limits.call_answer_bytes = 65_536;
    root.limits.journal.transcript_bytes = 32_768;
    let held = crate::limits::task_read_room(&root.limits, Some(65_536));
    assert!(held < 32_768 && held > 16_384, "the journal bound holds a worker's large bound: {held}");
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

#[test]
fn a_decided_note_proposal_replays_its_settled_answer_without_reading_the_note_again() {
    let (mut root, env, task) = claimed_in(jig_domain_link::Phase::Active);
    let key = core::CallKey { task, attempt: ATTEMPT, completion: COMPLETION, position: 0 };
    let settled = core::SettledCall {
        serial: 1,
        tool: b"propose_settings".as_slice().into(),
        answer: core::SettledAnswer::Host { error: false, body: b"proposed as t1/1".as_slice().into() },
    };
    let state = core::test_access::core_mut(&mut root.engine);
    state.calls.seed_decision(key, core::CallPart::Unavailable);
    state.calls.seed_settled(key, settled.clone());
    // The note it named has since moved on: the retry names the same key, and the note is not loaded.
    let tool = Tool::ProposeSettingsNote {
        note: NOTE,
        revision: EXPECTED_REVISION,
        against: 1,
        reason: b"why".as_slice().into(),
    };
    crate::try_step(&mut root, &env, arrival(task, ATTEMPT, b"propose_settings", tool)).unwrap();
    assert_eq!(
        next(&mut root, &env),
        Request::Worker(WorkerRequest::Deliver(Delivery::Host(Box::new(HostDelivery::Answer {
            channel: CHANNEL,
            task,
            attempt: ATTEMPT,
            name: CALL.into(),
            call: settled,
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
        body: NOTE_BODY.into(),
        author: notes::Author::Task { task: 1, attempt: ATTEMPT },
        references: List::with_capacity(0),
    })))
}

/// What a settings note source leads to, given the rows its load finds: the engine's words, or the note's body for
/// the decoder.
#[derive(Debug, PartialEq)]
enum NoteSource {
    Refused(Box<[u8]>),
    Decoded,
}

fn note_source(rows: Box<[crate::Record]>) -> NoteSource {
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
    let output = next(&mut root, &env);
    if let Request::Worker(WorkerRequest::Host(host)) = output {
        let crate::HostRequest::SettingsNote { body, .. } = *host;
        assert_eq!(body.as_ref(), NOTE_BODY);
        return NoteSource::Decoded;
    }
    let Request::Worker(WorkerRequest::Deliver(Delivery::Host(host))) = output else {
        panic!("a settings note's source leads nowhere: {output:?}")
    };
    let HostDelivery::Answer { channel, task: to, attempt, name, call } = *host else { panic!("{host:?}") };
    assert_eq!((channel, to, attempt, name.as_ref()), (CHANNEL, task, ATTEMPT, CALL));
    assert_eq!((call.serial, call.tool.as_ref()), (0, b"propose_settings".as_slice()));
    let core::SettledAnswer::Host { error: true, body } = call.answer else { panic!("a refusal: {call:?}") };
    NoteSource::Refused(body)
}

#[test]
fn settings_note_sources_refuse_moved_missing_and_private_notes_and_hand_a_readable_one_to_the_decoder() {
    let at = |scope, revision| -> Box<[crate::Record]> { Box::new([note(scope, revision)]) };
    let project = || notes::Scope::Project { project: PROJECT };
    for (case, rows, expected) in [
        (
            "missing keeps its empty load reply",
            Box::<[crate::Record]>::default(),
            NoteSource::Refused(b"settings note missing or exceeds load bounds".as_slice().into()),
        ),
        (
            "private to another project",
            at(notes::Scope::Project { project: OTHER_PROJECT }, EXPECTED_REVISION),
            NoteSource::Refused(b"settings note inaccessible".as_slice().into()),
        ),
        (
            "moved to a newer revision",
            at(project(), EXPECTED_REVISION + 1),
            NoteSource::Refused(b"settings note revision moved; recall and submit its revision".as_slice().into()),
        ),
        ("readable at the named revision", at(project(), EXPECTED_REVISION), NoteSource::Decoded),
    ] {
        assert_eq!(note_source(rows), expected, "{case}");
    }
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
    restored_proof_offering(root, env, task, run, fixture::charter().policy.tools);
}

/// As `restored_proof`, for a charter that offers `tools`.
fn restored_proof_offering(
    root: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    run: crate::link::Run,
    tools: tasks::Tools,
) {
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
        tools,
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

/// The root's answer to the arrived call, and whether it committed a record of the call along the way.
fn answered_recording(root: &mut Domain, env: &Env<Limits>, arrived: Event) -> (CallAnswer, bool) {
    let mut recorded = false;
    let mut answer = None;
    crate::try_step(root, env, arrived).unwrap();
    let mut out = Queue::uncapped();
    for _ in 0_u32..16 {
        if !root.work.is_empty() {
            crate::try_step(root, env, Event::Resume).unwrap();
        }
        crate::release(root, env, &mut out);
        while let Some(request) = out.pop() {
            if let Request::ToChild(resume) = request {
                crate::try_step(root, env, Event::Released(resume)).unwrap();
            } else if let Request::Store(StoreRequest::Commit { number, writes }) = request {
                for write in &writes {
                    if let crate::Write::Save(crate::Record::Core(core::Record::Core(core::CoreRecord::Call(_)))) =
                        write
                    {
                        recorded = true;
                    }
                }
                crate::try_step(root, env, Event::Store(StoreInput::Committed { number, fill: 0 })).unwrap();
            } else if let Request::Worker(WorkerRequest::Deliver(Delivery::Host(host))) = request {
                let HostDelivery::Render { answer: rendered, .. } = *host else { panic!("typed call response") };
                answer = Some(rendered);
            }
        }
    }
    (answer.expect("the call's answer"), recorded)
}

#[test]
fn a_run_without_the_settings_family_is_denied_both_settings_tools_and_a_denied_read_keeps_no_call_record() {
    use jig_domain_core::settings::{Edit, Item, Setting};
    // A denied read saves nothing but the deployment's counters; a denied proposal keeps its denial under its key.
    let calls = [
        ("settings", Tool::Settings { read: core::SettingsRead::Inventory, from: 0 }, false),
        (
            "propose_settings",
            Tool::ProposeSettings {
                more: false,
                against: 1,
                items: Box::new([Item { setting: Setting::Charter(1), edit: Edit::Reset }]),
                reason: b"restore".as_slice().into(),
                kinds: Box::new([]),
            },
            true,
        ),
    ];
    for (name, tool, kept) in calls {
        let (mut root, env, task) = claim_with_tools(core::ToolFamilies::JIG.settings, None);
        let (answer, recorded) = answered_recording(&mut root, &env, arrival(task, ATTEMPT, name.as_bytes(), tool));
        let CallAnswer::ToolDenied { answer, .. } = answer else { panic!("tool denial") };
        assert_eq!(answer, jig_domain_authority::Answer::Refuse, "{name}");
        assert_eq!(recorded, kept, "{name}");
    }
}

const PARTS_REPLY: u64 = 100;

/// A run's proposal calls, each answered at its own flight; `asking` is whether its charter offers only the
/// asking tools.
struct Parts {
    root: Domain,
    env: Env<Limits>,
    completion: u32,
    tools: core::tasks::Tools,
}

/// How a proposal call went on: its parts answered, or its whole set went to be judged.
#[derive(Debug, PartialEq)]
enum Step {
    Answered(crate::PartsAnswer),
    Judged(Box<[s::Setting]>),
}

impl Parts {
    fn run(asking: bool) -> Self {
        let (root, env) = fixture::root();
        let families = core::ToolFamilies::JIG;
        let tools = core::tasks::Tools(if asking { families.ask.0 | families.settings } else { families.settings });
        Self { root, env, completion: 0, tools }
    }

    fn call(&mut self, against: u32, items: &[s::Item], more: bool) -> Step {
        self.call_with(against, items, Box::default(), more)
    }

    fn call_with(&mut self, against: u32, items: &[s::Item], kinds: Box<[crate::KindValue]>, more: bool) -> Step {
        use crate::route::host_route::{Flight, FlightRender};
        self.completion = self.completion.checked_add(1).unwrap();
        let key = crate::CallKey { task: 1, attempt: 1, completion: self.completion, position: 0 };
        let right = Token::new(PARTS_REPLY.checked_add(u64::from(self.completion)).unwrap());
        let to = ReplyTo::new(right);
        let flight =
            Flight::new(key, b"call".as_slice().into(), b"propose_settings".as_slice().into(), FlightRender::Plain);
        self.root.host_calls.begin_render(right, flight).unwrap();
        let tool =
            Tool::ProposeSettings { against, items: items.into(), reason: b"why".as_slice().into(), kinds, more };
        let caller = crate::route::settings_parts::Caller {
            tools: self.tools,
            roster: jig_domain_contract::settings::Roster { scope: 1, members: Box::default() },
        };
        let mut decision = crate::Decision::decide(&mut self.root.journal, &self.env.limits.journal);
        let call = Call { completion: self.completion, position: 0, tool };
        crate::route::relay_payload(&mut self.root, &self.env, &mut decision, to, key, call, Some(&caller), None);
        crate::tests::accept_test_decision(&mut self.root, &self.env.limits.journal, decision, false);
        drop(self.root.host_calls.take_render(&right));
        if let Some(crate::Work::JudgedAct { input, .. }) = self.root.work.pop() {
            let core::Event::Hosting(core::engine::host::Hosting::Act {
                carrying: Some(core::Carrying::Proposed(proposed)),
                ..
            }) = *input
            else {
                panic!("the whole proposal is a settings act")
            };
            let mut settings = List::uncapped();
            for item in &proposed.items {
                settings.push(item.setting).unwrap();
            }
            return Step::Judged(settings.into_boxed());
        }
        let Request::Worker(WorkerRequest::Deliver(Delivery::Host(host))) = next(&mut self.root, &self.env) else {
            panic!("the call answered neither its parts nor a proposal")
        };
        let HostDelivery::Render { answer: CallAnswer::Parts(parts), .. } = *host else {
            panic!("its parts answer: {host:?}")
        };
        Step::Answered(*parts)
    }
}

fn removal(number: u32) -> s::Item {
    s::Item { setting: s::Setting::Charter(number), edit: s::Edit::Removed }
}

#[test]
fn an_asking_runs_settings_parts_are_held_in_order_and_joined_by_the_proposing_call() {
    use crate::PartsAnswer::{Held, Holding, PastBound, Revision};
    let (first, second, own) = (removal(17), removal(2), removal(4));
    let holding = |count, total, against, dropped| Step::Answered(Holding { count, total, against, dropped });
    let held = |item: &s::Item| Step::Answered(Held { setting: item.setting });
    let mut run = Parts::run(true);
    assert_eq!(run.call(1, ::core::slice::from_ref(&first), true), holding(1, 1, 1, None));
    assert_eq!(run.call(1, ::core::slice::from_ref(&first), true), held(&first), "a setting is held once");
    assert_eq!(
        run.call(1, ::core::slice::from_ref(&first), false),
        held(&first),
        "a whole call names none already held"
    );
    assert_eq!(run.call(1, ::core::slice::from_ref(&second), true), holding(1, 2, 1, None));
    assert_eq!(
        run.call(1, ::core::slice::from_ref(&own), false),
        Step::Judged(Box::new([first.setting, second.setting, own.setting])),
        "the held parts come first, in order, then the call's own"
    );
    assert_eq!(
        run.call(1, ::core::slice::from_ref(&first), true),
        holding(1, 1, 1, None),
        "a proposing call consumes them"
    );
    // Parts held for another revision are dropped by a part against the newest, and refuse a whole call.
    let mut run = Parts::run(true);
    assert_eq!(run.call(1, ::core::slice::from_ref(&first), true), holding(1, 1, 1, None));
    assert_eq!(run.call(2, ::core::slice::from_ref(&second), true), holding(1, 1, 2, Some((1, 1))));
    assert_eq!(
        run.call(1, ::core::slice::from_ref(&own), false),
        Step::Answered(Revision { held: 1, against: 2, named: 1 })
    );
    assert_eq!(
        run.call(2, ::core::slice::from_ref(&own), false),
        Step::Judged(Box::new([own.setting])),
        "the refusal consumed them"
    );
    let mut run = Parts::run(true);
    let most = s::capacity(&crate::limits::core_limits(&run.root.limits)).unwrap().checked_mul(2).unwrap();
    let most = most.checked_add(1).unwrap();
    let would = most.checked_add(1).unwrap();
    let mut past = List::uncapped();
    for number in 1..=would {
        past.push(removal(number)).unwrap();
    }
    assert_eq!(run.call(1, past.as_slice(), true), Step::Answered(PastBound { most, would }));
}

#[test]
fn an_asking_runs_parts_refuse_a_restart_a_retired_kind_and_an_unoffered_part() {
    use crate::PartsAnswer::{Holding, NotOffered, Restarted, Retired};
    use temper_engine_domain_forge::settings;
    let (first, own) = (removal(17), removal(4));
    let (task, attempt) = (1, 1);
    // A restored run may have lost parts: its first whole call is refused once, and a part is not.
    let mut run = Parts::run(true);
    assert!(run.root.settings_restarted.insert((task, attempt)).unwrap());
    assert_eq!(run.call(1, ::core::slice::from_ref(&own), false), Step::Answered(Restarted));
    assert_eq!(
        run.call(1, ::core::slice::from_ref(&own), false),
        Step::Judged(Box::new([own.setting])),
        "the guard is spent"
    );
    let mut run = Parts::run(true);
    assert!(run.root.settings_restarted.insert((task, attempt)).unwrap());
    assert_eq!(
        run.call(1, ::core::slice::from_ref(&first), true),
        Step::Answered(Holding { count: 1, total: 1, against: 1, dropped: None })
    );
    // A restored asking run is guarded, and so is no other; a proof dropped takes its guard with it.
    let restore = |run: &mut Parts, tools| {
        let proof = crate::link::Run {
            channel: None,
            attempt: 1,
            project: PROJECT,
            requester: tasks::Party::Person(1),
            executor: tasks::Executor::Agent { charter: 1 },
            contract: tasks::Contract::Report { words: 32 },
        };
        restored_proof_offering(&mut run.root, &run.env, 1, proof, tools);
    };
    let families = core::ToolFamilies::JIG;
    let mut run = Parts::run(true);
    restore(&mut run, tasks::Tools(families.ask.0 | families.settings));
    assert_eq!(run.call(1, ::core::slice::from_ref(&own), false), Step::Answered(Restarted));
    let mut run = Parts::run(true);
    restore(&mut run, tasks::Tools(families.ask.0 | families.note.0));
    assert_eq!(
        run.call(1, ::core::slice::from_ref(&own), false),
        Step::Judged(Box::new([own.setting])),
        "a charter with more tools"
    );
    // Only an asking charter may give its set in parts; any other gives it whole.
    let mut run = Parts::run(false);
    assert_eq!(run.call(1, ::core::slice::from_ref(&first), true), Step::Answered(NotOffered));
    assert_eq!(run.call(1, ::core::slice::from_ref(&first), false), Step::Judged(Box::new([first.setting])));
    // A retired kind is refused when the whole set is proposed, never while parts are held; removing one is fine.
    let set = |kind| -> Box<[crate::KindValue]> {
        let value = settings::SizedValue { value: settings::Value::Ways, size: 0 };
        Box::new([crate::KindValue { kind, scope: 1, number: 1, value }])
    };
    let mut retired = false;
    for kind in 1_u32..=22 {
        let Some(why) = settings::retired_refusal(kind) else { continue };
        retired = true;
        let mut run = Parts::run(true);
        assert_eq!(
            run.call_with(1, ::core::slice::from_ref(&own), set(kind), false),
            Step::Answered(Retired { why: why.words() })
        );
        let mut run = Parts::run(true);
        assert_eq!(
            run.call_with(1, ::core::slice::from_ref(&first), set(kind), true),
            Step::Answered(Holding { count: 1, total: 1, against: 1, dropped: None }),
            "kind {kind} is held, unjudged"
        );
        assert_eq!(
            run.call(1, ::core::slice::from_ref(&own), false),
            Step::Answered(Retired { why: why.words() }),
            "the held kind is judged with the whole"
        );
    }
    assert!(retired, "some kinds are retired");
    let mut run = Parts::run(true);
    assert_eq!(
        run.call_with(1, ::core::slice::from_ref(&own), Box::default(), false),
        Step::Judged(Box::new([own.setting]))
    );
}
