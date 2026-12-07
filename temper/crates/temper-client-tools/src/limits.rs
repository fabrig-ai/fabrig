//! The tools' preset and host bounds (client/ctl/bounds.md, 1).
pub use crate::jig::call::{KEY_BYTES, MOVED_BYTES};
use skein_lib::{Duration, RequestLimits};
use temper_client_domain_forge as client;
pub const ROWS: u32 = 32;
pub const TEXT: u32 = 81_920;
/// The client's text and turn text; jig's wire caps these at 65,536 (`task_text_words`).
/// `task text` joins the engine's chunks (client/ctl/bounds.md, 1).
pub const CLIENT_TEXT: u32 = 32_768;
/// Whole document bodies and goal words (client/view.md, 4).
pub const LONG_TEXT: u32 = 131_072;
/// jig's portable login-directory name and configured adapter-name bounds.
pub use crate::jig::call::{PROGRAM_ADAPTER, PROGRAM_NAME};
pub const PART: u32 = 65_536;
/// A result keeps 1 MiB of source at six JSON bytes per source byte
/// (`\u00XX` in skein's encoder), plus 1 KiB for its framing.
pub const RESULT_BYTES: u64 = 6_292_480;

const KEPT_REQUESTS: u64 = 16;
const REQUEST_BYTES: u64 = 16_777_216;
// A jig ask reserves this much, so the table holds KEPT_REQUESTS asks.
const ASK_BYTES: u64 = REQUEST_BYTES / KEPT_REQUESTS;

// MCP startup and admission (temper/docs/design/client/ctl/mcp.md, 2 and 9).
pub const MCP_WAIT_DEFAULT: Duration = Duration::from_secs(240);
pub const MCP_WAIT_MOST: Duration = Duration::from_secs(1500);
pub const MCP_TTL_MS: u32 = 3_600_000;
pub const MCP_LAYER_CALLS: u32 = 8;
pub const MCP_BATCH: u32 = 4;
pub const MCP_NAME_BYTES: u32 = 256;
pub const MCP_ID_BYTES: u32 = 256;
pub const MCP_LINE_BYTES: u64 = ASK_BYTES + 4096; // Room for the JSON-RPC envelope.
// JSON-RPC's request and params objects, and a legacy batch's array.
pub const MCP_DEPTH: u32 = crate::jig::json::CALL_DEPTH.saturating_add(3);
pub const MCP_CALLS: u32 = 4;
pub const MCP_WAITS: u32 = 2;
pub const MCP_ACTS: u32 = 2;
pub const MCP_STARTS: u32 = 4;
/// One kept outcome per restored request, with room for its line ending,
/// plus a dropped-record notice. A parked request's line is smaller.
pub(crate) const MCP_KEPT_BYTES: u64 = (RESULT_BYTES + 1) * KEPT_REQUESTS + 256;
/// An answer holds the text block (up to six bytes per source byte), the
/// structured record if asked for, and room for the envelope and notices.
/// The JSON case is the larger of the text and JSON cases.
pub const MCP_ANSWER_BYTES: u64 = (RESULT_BYTES + MCP_KEPT_BYTES) * 6 + RESULT_BYTES + 4096;

pub const DEADLINE: Duration = Duration::from_secs(30);
/// The checkpoint act replaces the ordinary deadline (protocol/checkpoints.md, 3).
pub const CHECKPOINT_WAIT: Duration = Duration::from_secs(600);
pub const LOCK: Duration = Duration::from_secs(60);
pub const LOCK_TRY: Duration = Duration::from_millis(100);
pub const WAIT: Duration = Duration::from_secs(300);
pub const WAIT_MOST: Duration = Duration::from_secs(3600);
/// The tools' client preset, with their windows and retry spans (client/ctl/bounds.md, 1).
#[must_use]
pub fn client() -> client::Limits {
    let requests = RequestLimits {
        requests: u32::try_from(KEPT_REQUESTS).expect("bounded kept records"),
        bytes: REQUEST_BYTES,           // Whole request-table payload bytes.
        out: 32,                        // Table outputs per iteration.
        first: Duration::from_secs(1),  // First request retry span.
        most: Duration::from_secs(2),   // Longest request retry span.
        margin: Duration::from_secs(1), // Retention's safety margin.
    };
    let client = jig_client::Limits {
        domain: jig_client::DomainLimits {
            accounts: jig_client::AccountCounts { accounts: 16, sources: 8, sign_ins: 4 },
            owners: &[jig_client::Spoken {
                family: temper_client_protocol_wire::FORGE,
                version: temper_client_protocol_wire::CLIENT_VERSION,
                layout: temper_client_protocol_wire::CLIENT_LAYOUT,
            }],
            requests,
            ask_bytes: ASK_BYTES,
            handles: 50, // The terminal's room.
            watches: 48, // The terminal's room.
            turn_bytes: 1_048_576,
            backoff: jig_client::Backoff { first: Duration::from_secs(1), most: Duration::from_secs(2) },
            authority: client::limits::AUTHORITY_ENTRIES,
            heartbeat: Duration::from_secs(30),
            reads: 32, // Sixteen inbox cards, seven decisions and nine other Home/session reads.
            parts: 16,
            delegates: 80, // Live delegates in a chat's close.
            document_bytes: u64::from(jig_client_protocol_wire::CEILINGS.owned_record),
            records: 16,
            kept: 16,
            projects: 9, // Covers Small and Standard deployment membership capacity.
            text: CLIENT_TEXT,
            long_text: LONG_TEXT,
            turn_text: CLIENT_TEXT,
            rows: ROWS, // Entries in a document's short lists and result windows.
            fields: 16,
            segments: 9,
        },
        exchanges: 8,
    };

    client::Limits {
        forge: client::forge::Limits { field_bytes: 256, checks: 8 },
        client,
        // An account's row names eight uses.
        launchpad: 17,
        row_uses: 8,
        window_bytes: None,
        opening: client::limits::Opening::Weight,
        kept: client::limits::KeptChats::NONE,
    }
}
/// Bounds consumed by the generic tools.
#[must_use]
pub fn tools() -> crate::jig::Limits {
    let preset = client().client;
    let client = preset.domain;
    let mut settings =
        *jig_client_protocol_link::Limits::new(client, preset.exchanges).expect("checked host client limits").wire();
    // The settings form's executor bound is independent of the client's grant capacity.
    settings.delegation_kinds = settings_form::Limits::standard().settings.delegation_kinds;
    crate::jig::Limits {
        rows: client.rows,
        settings,
        program_login: b"temper program-login --config CONFIG --data DATA --cache CACHE",
        application: b"temper",
        ask_bytes: client.ask_bytes,
        result_bytes: RESULT_BYTES,
        text: TEXT,
        words: client.text,
        part: PART,
        wait: WAIT,
        wait_most: WAIT_MOST,
    }
}

#[must_use]
pub fn form() -> settings_form::Limits {
    crate::jig::form_limits(&tools())
}

/// Cut a checked call's wait after decoding, without changing its usage bounds
/// (temper/docs/design/client/ctl/mcp.md, 7).
pub fn cut_wait(call: &mut crate::jig::call::Call, most: Duration) {
    use crate::jig::call::{Value, Values, waiting};
    let row = crate::table::TOOLS.get(usize::from(call.tool)).expect("checked tool");
    let default = if waiting(row, call) {
        WAIT
    } else if crate::checkpoint::owns(call) {
        CHECKPOINT_WAIT
    } else {
        return;
    };
    let specs = row.forms.get(usize::from(call.form)).expect("checked form");
    for (spec, slot) in specs.iter().zip(call.values.iter_mut()) {
        if spec.name == b"timeout" {
            let span = if let Some(Values::One(Value::Duration(span))) = slot { *span } else { default };
            *slot = Some(Values::One(Value::Duration(span.min(most))));
            return;
        }
    }
    unreachable!("wait takes a timeout");
}

/// This act's wait replaces an ordinary call deadline (protocol/checkpoints.md, 3).
#[must_use]
pub fn call_deadline(call: &crate::jig::call::Call) -> Duration {
    if crate::checkpoint::owns(call) { crate::checkpoint::wait(call) } else { DEADLINE }
}
