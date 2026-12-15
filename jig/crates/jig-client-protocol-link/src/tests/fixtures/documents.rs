use super::*;
use skein_lib::{List, Wall};
pub fn text(value: &[u8]) -> c::Text {
    c::Text::new(Box::from(value), 32).unwrap()
}
pub fn document_text(value: &[u8]) -> c::DocumentText {
    c::DocumentText { bytes: text(value), cut: false }
}

pub fn chip() -> c::Chip {
    c::Chip {
        task: 7,
        title: document_text(b""),
        executor: c::ChipExecutor::Agent { charter: 7, scope: None, kind: None },
        phase: c::Phase::Waiting,
        details: Box::new(c::ChipPhaseFacts {
            phase: c::ChipPhase::Waiting { dependencies: List::with_capacity(0), more: false, holds: false },
            details: Box::new(chip_details()),
        }),
    }
}
pub fn chip_record() -> w::Chip {
    jig_client_test_records::chip_record()
}

pub fn chip_pieces(count: u32) -> Box<[u8]> {
    jig_client_test_records::chip_pieces(count)
}
pub fn frame_record() -> w::Me {
    jig_client_test_records::frame_record()
}
pub fn frame() -> c::Me {
    c::Me {
        charters: List::with_capacity(0),
        providers: List::with_capacity(0),
        providers_cut: false,
        key_bytes: 256,
        redirect_bytes: 4096,
        words_bytes: 8192,
        sign_in_expires: Wall::from_nanos(86_400_000_000_000),
        budgets: c::Budgets::On,
        party: c::MeParty {
            number: 7,
            kind: c::PartyKind::Person,
            login: c::DocumentText { bytes: text(b""), cut: false },
            name: c::DocumentText { bytes: text(b""), cut: false },
        },
        projects: List::with_capacity(0),
        needs: c::Needs { questions: 7, proposals: 7, escalations: 7, person_tasks: 7, words: 0 },
        needs_total: 7,
        updates: c::Count { value: 7, limited: false },
        results_seen: 7,
        cut: false,
        retention: Duration::from_nanos(19),
        deployment_role: None,
    }
}
pub fn task_record() -> w::Task {
    jig_client_test_records::task_record()
}
pub fn task() -> c::Task {
    c::Task {
        work: 0,
        recipe: None,
        recipes: None,
        tasks_left: 5,
        concluded: None,
        talk: None,
        session: None,
        dependency_facts: List::with_capacity(0),
        unread: List::with_capacity(0),
        kept_account: None,
        charter_gave: None,
        run_wait: None,
        settings: Some(c::TaskSettings { task: 1, run: None, newest: 1 }),
        llm: None,
        label: 0,
        flags: c::TaskFlags {
            ended_by: c::EndedBy::Result,
            conversation: false,
            listed: false,
            retention: c::Retention::Kept,
        },
        last_activity: Wall::EPOCH,
        made: Wall::from_nanos(7),
        waits_on: c::WaitsOn::Nothing,
        wait: None,
        nearest: None,
        waits: List::with_capacity(0),
        wait_count: 0,
        received: List::with_capacity(0),
        received_count: 0,
        output: None,
        chip: chip(),
        goal: None,
        priority: None,
        lineage_chips: List::with_capacity(0),
        inputs: List::with_capacity(0),
        project: 7,
        requester: c::Requester::Task(7),
        lineage: List::with_capacity(0),
        spec: c::SpecificationDocument {
            specification: c::DocumentSpecification {
                asks: false,
                words: c::DocumentText { bytes: text(b""), cut: false },
                parameters: List::with_capacity(0),
                inputs: List::with_capacity(0),
            },
            cut: false,
        },
        spec_revision: c::Revision { value: 7 },
        person_revision: None,
        taken_by: None,
        instructions: None,
        wake: c::WakePolicy {
            words: c::WakeRule::Never,
            notices: c::WakeRule::Never,
            news: c::WakeRule::Never,
            results: c::ResultsWake::Never,
            questions: false,
            answers: false,
            timers: false,
        },
        subscriptions: c::Subscriptions { entries: List::with_capacity(0) },
        result_contract: c::TaskContractDocument::Approval {
            state: Box::from([]),
            part: c::Part { connector: 7, kind: c::PartKind::Resource, key: c::PartKey::Path(List::with_capacity(0)) },
        },
        dependencies: List::with_capacity(0),
        references: List::with_capacity(0),
        cut: false,
        resources: List::with_capacity(0),
        budget: c::Budget {
            numbers: c::Numbers { budget: 7, spent: 7, spent_below: 7, reserved: 7 },
            left: 7,
            funder: c::Funder::Task(7),
            deadline: None,
        },
        authority: c::AuthorityDocument {
            authority: c::Authority {
                models: Some(c::AuthorityModels::All),
                tools: 7,
                grants: List::with_capacity(0),
                delegation: c::Delegation { kinds: List::with_capacity(0), tasks: 7, depth: 7 },
                spend: 7,
                deadline: None,
                notes: 7,
                note_resources: List::with_capacity(0),
            },
            cut: false,
        },
        hold: None,
        proposals: List::with_capacity(0),
        activity: 7,
        changed: Wall::from_nanos(7),
        acts: List::with_capacity(0),
        result: None,
        delegates: List::with_capacity(0),
        context: None,
    }
}
pub fn run_state_record() -> w::RunState {
    let mut record = jig_client_test_records::run_state_record();
    record.attempt = Some(31);
    record.background = List::with_capacity(2);
    record.background.push(w::Background { description: Some(Box::from(b"Build".as_slice())), began: 13 }).unwrap();
    record.background.push(w::Background { description: None, began: 17 }).unwrap();
    record
}
pub fn run_state() -> c::RunState {
    let mut background = List::with_capacity(2);
    background
        .push(c::Background { description: Some(Box::from(b"Build".as_slice())), began: Wall::from_nanos(13) })
        .unwrap();
    background.push(c::Background { description: None, began: Wall::from_nanos(17) }).unwrap();
    c::RunState { task: 7, attempt: Some(31), committed_turn: 7, writing: None, call: None, background }
}
pub fn run_text_record() -> w::RunText {
    jig_client_test_records::run_text_record()
}
pub fn run_text() -> c::RunText {
    c::RunText {
        writing: None,
        attempt: 7,
        began: None,
        turn: c::ProvisionalTurnName { attempt: 7, number: 7, retry: 7 },
        from: 7,
        through: 7,
        text: text(b""),
        cut: false,
        call: None,
    }
}
pub fn current_call_record() -> w::CurrentCall {
    jig_client_test_records::current_call_record()
}
pub fn current_call() -> c::CurrentCall {
    c::CurrentCall {
        identity: c::CallIdentity { owner: Token::new(7), sequence: 7, retry: 7, id: text(b"") },
        tool: text(b""),
        input: text(b""),
        cut: false,
        began: None,
    }
}
pub fn tasks_record() -> w::Tasks {
    jig_client_test_records::tasks_record()
}
pub fn tasks() -> c::Tasks {
    c::Tasks { live_tail: None, ended_mark: 0, rows: List::with_capacity(0), more: false }
}
pub fn task_with_lineage(count: u32) -> w::Task {
    let mut parts = task_record();
    parts.lineage_chips = chip_pieces(count);
    parts
}
pub fn text_record() -> w::RunText {
    w::RunText {
        writing: None,
        attempt: 41,
        began: Some(u64::MAX),
        turn: w::ProvisionalTurnName { attempt: 41, number: 7, retry: 3 },
        from: 5,
        through: 11,
        text: Box::from(b"offset".as_slice()),
        cut: true,
        call: None,
    }
}
pub fn run_text_expected() -> c::RunText {
    c::RunText {
        writing: None,
        attempt: 41,
        began: Some(Wall::from_nanos(u64::MAX)),
        turn: c::ProvisionalTurnName { attempt: 41, number: 7, retry: 3 },
        from: 5,
        through: 11,
        text: text(b"offset"),
        cut: true,
        call: None,
    }
}
pub fn task_with_piece(bytes: &[u8]) -> w::Task {
    let mut parts = task_record();
    parts.lineage_chips = Box::from(bytes);
    parts
}
pub fn limits_for_document(bytes: u64) -> Limits {
    let mut client = *limits().client();
    client.document_bytes = bytes;
    Limits::new(client, 4).unwrap()
}

pub fn task_at_row_bound() -> w::Task {
    task_with_lineage(2)
}
pub fn task_with_two_chips() -> c::Task {
    let mut value = task();
    value.lineage_chips = List::with_capacity(2);
    value.lineage_chips.push(chip()).unwrap();
    value.lineage_chips.push(chip()).unwrap();
    value
}
// One byte past the fixture client's 32-byte text knob.
pub const RUN_TEXT_PAST_TEXT_KNOB: &[u8] = &[b'x'; 33];

pub fn run_text_past_text_knob() -> w::RunText {
    let mut parts = text_record();
    parts.text = Box::from(RUN_TEXT_PAST_TEXT_KNOB);
    parts
}

pub fn raw_live_call() -> w::LiveCall {
    let identity = w::CallIdentity { owner: 17, sequence: 2, retry: 3, id: Box::from(b"provider".as_slice()) };
    let value = w::CurrentCall {
        identity,
        tool: Box::from(b"read".as_slice()),
        input: Box::from(b"x".as_slice()),
        cut: true,
        began: Some(0),
    };
    w::LiveCall::Raw(w::LiveCallRaw { value })
}
pub fn raw_live_call_expected() -> c::LiveCall {
    c::LiveCall::Raw(c::CurrentCall {
        identity: c::CallIdentity { owner: Token::new(17), sequence: 2, retry: 3, id: text(b"provider") },
        tool: text(b"read"),
        input: text(b"x"),
        cut: true,
        began: Some(Wall::from_nanos(0)),
    })
}
pub fn decoded_live_call() -> w::LiveCall {
    let value = w::Call {
        number: 11,
        tool: Box::from(b"read".as_slice()),
        input: Box::from(b"x".as_slice()),
        outcome: Some(Box::from(b"yes".as_slice())),
        failed: false,
        objects: List::with_capacity(0),
        parts: Box::from([]),
    };
    w::LiveCall::Decoded(w::LiveCallDecoded { value })
}
pub fn decoded_live_call_expected() -> c::LiveCall {
    c::LiveCall::Decoded(c::Call {
        number: 11,
        tool: text(b"read"),
        input: text(b"x"),
        outcome: Some(text(b"yes")),
        failed: false,
        answer: None,
        objects: List::with_capacity(0),
        parts: List::with_capacity(0),
    })
}

pub fn task_with_resource_path(count: u32) -> w::Task {
    let mut parts = task_record();
    let w::TaskContractDocument::Approval(approval) = parts.result_contract else { panic!("approval fixture") };
    let mut approval = approval;
    let mut part = approval.part;
    let mut path = List::with_capacity(count);
    for _ in 0..count {
        path.push(Box::from(b"segment".as_slice())).unwrap();
    }
    part.key = w::PartKey::Path(w::PartKeyPath { value: path });
    approval.part = part;
    parts.result_contract = w::TaskContractDocument::Approval(approval);
    parts
}

pub fn task_with_authority_grants(count: u32) -> (w::Task, c::Task) {
    let mut expected = task();
    expected.authority.authority.grants = List::with_capacity(count);
    for _ in 0..count {
        expected
            .authority
            .authority
            .grants
            .push(c::Grant {
                connector: u16::MAX,
                kind: u16::MAX,
                pattern: c::Pattern { segments: List::with_capacity(0), last: c::PatternEnd::Open(Box::new([])) },
            })
            .unwrap();
    }
    let mut parts = task_record();
    parts.authority = w::AuthorityDocument {
        cut: false,
        authority: translate::asks::wire_owner_authority(&expected.authority.authority, &w::CEILINGS).unwrap(),
    };
    (parts, expected)
}
