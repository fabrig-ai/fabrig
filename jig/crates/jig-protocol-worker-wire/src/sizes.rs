//! Channel bounds from the owners' numbers (protocol/channel/liveness.md, 1, and protocol/channel/README.md, 10).
use crate::Record;
use crate::{Kind, v22};

/// Bounds supplied by the domains and the application's protocol layer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sizes {
    /// Whole program sources per worker, independent of run slots.
    pub program_sources: u32,
    /// Bytes in one live piece (protocol/channel/owners.md, 1.4, and protocol/channel/README.md, 10).
    pub piece: u32,
    pub charter: u32,
    /// The whole resumed window, including each turn's four-byte length.
    pub transcript: u32,
    pub turn: u32,
    /// Bytes in one process output chunk (protocol/channel/output.md, 2).
    pub output_chunk: u32,
    /// Retained output room per job (protocol/channel/output.md, 4).
    pub output_room: u32,
    pub message: u32,
    pub sender: u32,
    pub call_name: u32,
    pub tool_name: u32,
    pub call_input: u32,
    /// Encoded bytes of one charter LLM record.
    pub model_record: u32,
    /// UTF-8 bytes of a model hand-out's refusal.
    pub model_refusal: u32,
    pub answer: u32,
    pub result: u32,
    pub detail: u32,
    pub grant: u32,
    pub name: u32,
    pub secret: u32,
    pub items: u32,
    pub left: u32,
    pub saved: u32,
    pub evidence: u32,
    pub application_ask: u32,
    pub application_answer: u32,
    pub resource: u32,
    pub slots: u32,
    pub calls: u32,
    pub turns: u32,
    pub inbox: u32,
    pub answered: u32,
    pub models: u32,
    pub workstreams: u32,
    pub accounts: u32,
    pub credentials: u32,
    /// Bytes reserved for facts, including their frame headers.
    pub facts: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cap {
    pub bytes: u32,
    pub frames: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WorkerCap {
    pub cap: Cap,
    pub facts: u32,
}

/// Map field and count bounds without inspecting any payload or sum.
#[must_use]
pub fn limits(sizes: &Sizes) -> Option<v22::Limits> {
    if sizes.output_chunk == 0 {
        return None;
    }
    let limits = v22::Limits {
        ask_bytes: sizes.application_ask,
        ask_bytes_bytes: sizes.application_answer,
        model_failure_endpoint: v22::CEILINGS.model_failure_endpoint,
        model_failure_model: v22::CEILINGS.model_failure_model,
        model_failure_refusal_some: v22::CEILINGS.model_failure_refusal_some,
        mismatch_wire: v22::CEILINGS.mismatch_wire,
        list_row_name: v22::CEILINGS.list_row_name,
        list_row_shown_some: v22::CEILINGS.list_row_shown_some,
        list_row_efforts: v22::CEILINGS.list_row_efforts,
        list_row_efforts_item: v22::CEILINGS.list_row_efforts_item,
        listed_rows_rows: v22::CEILINGS.listed_rows_rows,
        input_call_id: v22::CEILINGS.input_call_id,
        input_call_tool: v22::CEILINGS.input_call_tool,
        piece_bytes: sizes.piece,
        program_source_name: 32,
        sources_sources: sizes.program_sources,
        check_name: 32,
        sign_out_name: 32,
        source_failed_detail: sizes.detail,
        usage_label: 32,
        usage_window_label: 32,
        usage_windows_windows: 8,
        read_usage_source: 32,
        login_otherwise_method: 32,
        login_name: 32,
        login_email_some: 255,
        logins_logins: sizes.program_sources,
        signed_out_name: 32,
        wire_name: v22::CEILINGS.wire_name,
        wire_text: v22::CEILINGS.wire_text,
        credential_wires: v22::CEILINGS.credential_wires,
        credential_name: sizes.name,
        credential_secret: sizes.secret,
        bounds_program_endpoints: v22::CEILINGS.bounds_program_endpoints,
        bounds_endpoints: sizes.models,
        hello_jobs: sizes.models,
        job_spec: sizes.charter,
        job_grants: sizes.accounts.checked_add(sizes.credentials)?,
        job_invalid_start_why: sizes.detail,
        job_finished_result: sizes.result,
        job_failed_detail: sizes.detail,
        hello_workstreams: sizes.workstreams,
        hello_hosting: sizes.slots,
        hello_application: v22::CEILINGS.hello_application,
        turn_refused: sizes.inbox,
        turn_body: sizes.turn,
        part_body: sizes.turn,
        output_chunk_bytes: sizes.output_chunk,
        output_chunk_runs: sizes.output_chunk.min(v22::CEILINGS.output_chunk_runs),
        kept_part_body: sizes.turn,
        assignment_parts: sizes.transcript,
        call_name: sizes.call_name,
        model_name: sizes.call_name,
        model_model: v22::CEILINGS.model_model,
        model_given_name: sizes.call_name,
        model_llm_llm: sizes.model_record,
        model_words_words: sizes.model_refusal,
        call_tool: sizes.tool_name,
        call_input: sizes.call_input,
        work_left_some: sizes.left,
        work_saved_some: sizes.saved,
        ended_outcome: sizes.result,
        resource_resource_some: sizes.resource,
        failed_detail: sizes.detail,
        invalid_start_why: sizes.detail,
        // A provider's code and reason are smith's text, within the detail's bound.
        account_refused_code: sizes.detail.min(v22::CEILINGS.account_refused_code),
        account_refused_reason: sizes.detail.min(v22::CEILINGS.account_refused_reason),
        answer_refused: sizes.inbox,
        message_sender: sizes.sender,
        message_words: sizes.message,
        workspace_items: sizes.items,
        host_answer_body: sizes.answer,
        delivery_answer_evidence: sizes.evidence,
        answered_call_name: sizes.call_name,
        answered_call_tool: sizes.tool_name,
        credential_value_bytes: sizes.grant,
        application_value_secret: sizes.grant,
        program_value_name: v22::CEILINGS.program_source_name,
        assignment_charter: sizes.charter,
        assignment_transcript: sizes.transcript,
        assignment_answered: sizes.answered,
        assignment_messages: sizes.inbox,
        assignment_grants: sizes.accounts.checked_add(sizes.credentials)?,
        inbound_sender: sizes.sender,
        inbound_words: sizes.message,
        relay_text_text: sizes.answer,
        relayed_name: sizes.call_name,
        ..v22::CEILINGS
    };
    v22::check_limits(&limits).ok()?;
    Some(limits)
}

#[must_use]
pub fn largest_body(sizes: &Sizes, kind: Kind) -> Option<u32> {
    body(&limits(sizes)?, kind)
}

/// The smallest resumed start's frame, its header included (jig/docs/design/protocol/channel/README.md, 10).
#[must_use]
pub fn smallest_resumed(calls: u32, name: u32, tool: u32, answer: u32) -> Option<u32> {
    let call = 14_u64
        .checked_add(u64::from(name))?
        .checked_add(u64::from(tool))?
        .checked_add(u64::from(crate::fit::cut_length(answer)))?;
    let bytes = 8_u64.checked_add(61)?.checked_add(u64::from(calls).checked_mul(call)?)?;
    u32::try_from(bytes).ok()
}

/// The optional guide report uses the same shape as an application ask answer,
/// not its configured byte limit (protocol/channel/records.md, 1).
#[must_use]
pub fn guides(limits: &v22::Limits) -> v22::Limits {
    v22::Limits { ask_bytes_bytes: 65_536, ..*limits }
}

pub(crate) fn body(limits: &v22::Limits, kind: Kind) -> Option<u32> {
    let bytes = match kind {
        Kind::Ask => v22::Ask::encoded_bound(limits),
        Kind::Asked => v22::Asked::encoded_bound(limits),
        Kind::Pause => v22::Pause::encoded_bound(limits),
        Kind::Paused => v22::Paused::encoded_bound(limits),
        Kind::Figures => v22::Figures::encoded_bound(&v22::CEILINGS),
        Kind::Restarting => v22::Restarting::encoded_bound(limits),
        Kind::Draining => v22::Draining::encoded_bound(limits),
        Kind::Hello => v22::Hello::encoded_bound(limits),
        Kind::Part => v22::Part::encoded_bound(limits),
        Kind::Guides => v22::Guides::encoded_bound(&guides(limits)),
        Kind::PartKept => v22::PartKept::encoded_bound(limits),
        Kind::PartBusy => v22::PartBusy::encoded_bound(limits),
        Kind::Output => v22::Output::encoded_bound(limits),
        Kind::OutputKept => v22::OutputKept::encoded_bound(limits),
        Kind::OutputBusy => v22::OutputBusy::encoded_bound(limits),
        Kind::Turn => v22::Turn::encoded_bound(limits),
        Kind::Call => v22::Call::encoded_bound(limits),
        Kind::Model => v22::Model::encoded_bound(limits),
        Kind::ModelGiven => v22::ModelGiven::encoded_bound(limits),
        Kind::Answer => v22::Answer::encoded_bound(limits),
        Kind::Fact => v22::Fact::encoded_bound(limits),
        Kind::Unauthorized => v22::Unauthorized::encoded_bound(limits),
        Kind::Limited => v22::Limited::encoded_bound(limits),
        Kind::AccountRefused => v22::AccountRefused::encoded_bound(limits),
        Kind::Assignment => v22::Assignment::encoded_bound(limits),
        Kind::Message => v22::Inbound::encoded_bound(limits),
        Kind::Relayed => v22::Relayed::encoded_bound(limits),
        Kind::TurnKept => v22::TurnKept::encoded_bound(limits),
        Kind::TurnBusy => v22::TurnBusy::encoded_bound(limits),
        Kind::Acknowledge => v22::Acknowledge::encoded_bound(limits),
        Kind::Cancel => v22::Cancel::encoded_bound(limits),
        Kind::Sources => v22::Sources::encoded_bound(limits),
        Kind::Usage => v22::Usage::encoded_bound(limits),
        Kind::UsageRead => v22::UsageRead::encoded_bound(limits),
        Kind::ReadUsage => v22::ReadUsage::encoded_bound(limits),
        Kind::ReadList => v22::ReadList::encoded_bound(limits),
        Kind::ListRead => v22::ListRead::encoded_bound(limits),
        Kind::Check => v22::Check::encoded_bound(limits),
        Kind::SignOut => v22::SignOut::encoded_bound(limits),
        Kind::Logins => v22::Logins::encoded_bound(limits),
        Kind::SignedOut => v22::SignedOut::encoded_bound(limits),
        Kind::Job => v22::Job::encoded_bound(limits),
        Kind::JobAnswer => v22::JobAnswer::encoded_bound(limits),
        Kind::Grant => v22::Granted::encoded_bound(limits),
    }?;
    u32::try_from(bytes).ok()
}

fn frame(limits: &v22::Limits, kind: Kind) -> Option<u32> {
    body(limits, kind)?.checked_add(8)
}

// protocol/channel/output.md, 4: a frame per 64 bytes of room, and one extra
// for a record taken past the room. The hub charges at least this much.
fn output_frames(room: u32) -> Option<u32> {
    (room / 64).checked_add(1)
}

#[must_use]
pub fn engine_cap(sizes: &Sizes, room: u32) -> Option<Cap> {
    let limits = limits(sizes)?;
    let grants = sizes.accounts.checked_add(sizes.credentials)?;
    let mut bytes = frame(&limits, Kind::Assignment)?.min(room);
    bytes = bytes.checked_add(sizes.inbox.checked_mul(frame(&limits, Kind::Message)?)?)?;
    let relay = frame(&limits, Kind::Relayed)?.max(frame(&limits, Kind::ModelGiven)?);
    bytes = bytes.checked_add(sizes.calls.checked_mul(relay)?)?;
    bytes = bytes.checked_add(2_u32.checked_mul(frame(&limits, Kind::Asked)?)?)?;
    bytes = bytes.checked_add(sizes.turns.checked_mul(frame(&limits, Kind::TurnKept)?)?)?;
    // A kept or busy answer for each part, as for the turns.
    let part = frame(&limits, Kind::PartKept)?.max(frame(&limits, Kind::PartBusy)?);
    bytes = bytes.checked_add(sizes.turns.checked_mul(part)?)?;
    let output_frames = output_frames(sizes.output_room)?;
    let output_notice = frame(&limits, Kind::OutputKept)?.max(frame(&limits, Kind::OutputBusy)?);
    bytes = bytes.checked_add(output_frames.checked_mul(output_notice)?)?;
    bytes = bytes.checked_add(frame(&limits, Kind::Acknowledge)?)?;
    bytes = bytes.checked_add(frame(&limits, Kind::Cancel)?)?;
    bytes = bytes.checked_add(grants.checked_mul(frame(&limits, Kind::Grant)?)?)?;
    let frames =
        5_u32.checked_add(sizes.inbox)?.checked_add(sizes.calls)?.checked_add(sizes.turns)?.checked_add(sizes.turns)?;
    let frames = frames.checked_add(grants)?.checked_add(output_frames)?.checked_mul(sizes.slots)?;
    let sources = frame(&limits, Kind::Sources)?;
    // One host-wide list request and usage request fit alongside run traffic and source commands.
    let commands =
        sizes.program_sources.checked_mul(frame(&limits, Kind::Check)?.checked_add(frame(&limits, Kind::SignOut)?)?)?;
    Some(Cap {
        bytes: bytes
            .checked_mul(sizes.slots)?
            .checked_add(sources)?
            .checked_add(commands)?
            .checked_add(frame(&limits, Kind::ReadList)?)?
            .checked_add(frame(&limits, Kind::ReadUsage)?)?
            .checked_add(frame(&limits, Kind::Figures)?)?
            // The channel admits its declared largest frame even when the
            // stream's smaller room makes the component fit it before sending.
            .max(frame(&limits, Kind::Assignment)?),
        frames: frames.checked_add(4)?.checked_add(sizes.program_sources.checked_mul(2)?)?,
    })
}

#[must_use]
pub fn worker_cap(sizes: &Sizes) -> Option<WorkerCap> {
    let limits = limits(sizes)?;
    let mut run = sizes.turns.checked_mul(frame(&limits, Kind::Turn)?)?;
    run = run.checked_add(frame(&limits, Kind::Answer)?)?;
    let call = frame(&limits, Kind::Call)?.max(frame(&limits, Kind::Model)?);
    run = run.checked_add(sizes.calls.checked_mul(call)?)?;
    run = run.checked_add(2_u32.checked_mul(frame(&limits, Kind::Ask)?)?)?;
    run = run.checked_add(sizes.output_room)?.checked_add(frame(&limits, Kind::Output)?)?;
    let notices = frame(&limits, Kind::Unauthorized)?
        .checked_add(frame(&limits, Kind::Limited)?)?
        .checked_add(frame(&limits, Kind::Usage)?)?
        .checked_add(frame(&limits, Kind::AccountRefused)?)?;
    let mut bytes = frame(&limits, Kind::Hello)?.checked_add(sizes.slots.checked_mul(run)?)?;
    bytes = bytes.checked_add(sizes.accounts.checked_mul(notices)?)?;
    bytes = bytes.checked_add(frame(&limits, Kind::Draining)?)?;
    // LongDone is the shortest fact: task + attempt + value tag + header.
    let fact_frames = sizes.facts / 25;
    let run_frames =
        sizes.turns.checked_add(3)?.checked_add(sizes.calls)?.checked_add(output_frames(sizes.output_room)?)?;
    let mut frames = 2_u32.checked_add(sizes.slots.checked_mul(run_frames)?)?;
    frames = frames.checked_add(sizes.accounts.checked_mul(4)?)?.checked_add(fact_frames)?;
    bytes = bytes
        .checked_add(frame(&limits, Kind::Logins)?)?
        .checked_add(sizes.program_sources.checked_mul(frame(&limits, Kind::SignedOut)?)?)?;
    // List and usage answers are host-wide and best effort, independent of run slots.
    frames = frames.checked_add(3)?.checked_add(sizes.program_sources)?;
    Some(WorkerCap {
        cap: Cap {
            bytes: bytes
                .checked_add(frame(&limits, Kind::ListRead)?)?
                .checked_add(frame(&limits, Kind::UsageRead)?)?
                .checked_add(sizes.facts)?,
            frames,
        },
        facts: sizes.facts,
    })
}
