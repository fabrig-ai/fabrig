//! Native-client limits for HTTP and TLS (temper/docs/design/client/tui/README.md, 4).
#![deny(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::unwrap_used,
    clippy::panic,
    clippy::wildcard_enum_match_arm
)]
use skein_lib::{Duration, RequestLimits};
use skein_tls::client as tls;
use temper_client_domain as client;
use temper_client_view::{
    Limits as View,
    words::{Shell, Words},
};
/// Concurrent HTTP exchanges, beside the event stream.
pub const EXCHANGES: u32 = 8;
/// Each exchange's deadline, including a quiet engine.
pub const DEADLINE: Duration = Duration::from_secs(30);
/// Field text and a person's conversation words (client/view.md, 4).
pub const CONVERSATION_TEXT: u32 = 512;
/// Whole document bodies, goal words and committed or live turns (client/view.md, 4).
pub const LONG_TEXT: u32 = 131_072;
/// Root, native transport and io bounds.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub client: client::Limits,
    pub connections: jig_client_shell_native::Limits,
    pub io: skein_io::Limits,
}
#[must_use]
#[expect(clippy::arithmetic_side_effects, reason = "the request count is the nonzero constant declared here")]
pub fn native() -> Limits {
    Limits {
        client: {
            let requests = RequestLimits {
                requests: 16,                   // Durable keyed requests.
                bytes: 16_777_216,              // Whole request-table payload bytes.
                out: 32,                        // Table outputs per iteration.
                first: Duration::from_secs(1),  // First request retry span.
                most: Duration::from_secs(30),  // Longest request retry span.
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
                    // A jig ask reserves this much, so the table holds `requests` asks.
                    ask_bytes: requests.bytes / u64::from(requests.requests),
                    handles: 50, // The browser's 33 plus the launchpad's 17.
                    watches: 48, // The browser's 31 plus the launchpad's 17.
                    turn_bytes: 1_048_576,
                    backoff: jig_client::Backoff { first: Duration::from_secs(1), most: Duration::from_secs(30) },
                    authority: client::limits::AUTHORITY_ENTRIES,
                    heartbeat: Duration::from_secs(30),
                    reads: 32, // Sixteen inbox cards, seven decisions and nine other Home/session reads.
                    parts: 16,
                    delegates: 80, // Live delegates in a chat's close.
                    document_bytes: u64::from(jig_client_protocol_wire::CEILINGS.owned_record),
                    records: 16,
                    kept: 16,
                    projects: 9, // Covers Small and Standard deployment membership capacity.
                    text: CONVERSATION_TEXT,
                    long_text: LONG_TEXT,
                    turn_text: LONG_TEXT,
                    rows: 16, // Entries in a document's short lists.
                    fields: 16,
                    segments: 9,
                },
                exchanges: EXCHANGES,
            };

            client::Limits {
                forge: client::forge::Limits { field_bytes: 256, checks: 8 },
                client,
                // An account's row names eight uses.
                launchpad: 17,
                row_uses: 8,
                window_bytes: None,
                opening: client::limits::Opening::Weight,
                kept: client::KeptChats {
                    bytes: 10_485_760,   // Total weight of kept windows.
                    windows: 64,         // Kept windows.
                    leaving: 262_144,    // Weight of one window kept on leaving.
                    ahead: 5,            // Open chats read ahead.
                    ahead_bytes: 32_768, // Weight of one window read ahead.
                    ahead_pages: 4,      // Pages read ahead per chat.
                    catch_up: 2,         // Catch-up pages before the tail replaces the window.
                },
            }
        },
        connections: jig_client_shell_native::Limits {
            exchanges: EXCHANGES,
            deadline: DEADLINE,
            body_bytes: 33_554_432, // Whole small store and HTTP response bodies.
            tls: jig_client_shell_native::TlsLimits { read: 4096, send: 4096, records: 131_072 },
            http: skein_http::client::Limits {
                head: 4096,    // Incoming HTTP head bytes.
                headers: 16,   // Incoming HTTP fields.
                request: 4096, // Outgoing HTTP head bytes.
                read: 1024,    // Stream body chunk bytes.
                send: 1024,    // Outgoing body chunk bytes.
            },
        },
        io: skein_io::Limits {
            sockets: 16,                           // Stream and exchange sockets, with close overlap.
            names: 1,                              // No in-process listener, one spare name.
            refusals: 16,                          // Deferred io admission refusals.
            intake: tls::LARGEST_READ,             // One TLS record body.
            receive: 4096,                         // One receive's bytes.
            output: 8192,                          // Per-socket queued bytes.
            sends: 8,                              // Queued sends per socket.
            accepts: 1,                            // io's minimum, this client never listens.
            backlog: 1,                            // Unused listener backlog.
            close_timeout: Duration::from_secs(5), // Graceful close bound.
            retry: Duration::from_millis(10),      // Kernel resource retry delay.
        },
    }
}
/// Checked words and the view bounds used at construction and accounting.
#[must_use]
pub fn view(limits: &Limits) -> Option<(View, Words)> {
    load_view(limits, Shell::Terminal)
}

/// The view bounds for words already loaded for this connector, text bound and shell.
#[must_use]
pub fn view_for(limits: &Limits, surface: Shell, words: &Words) -> Option<View> {
    if !words.loaded_for(temper_client_protocol_wire::FORGE, limits.client.client.domain.text, surface) {
        return None;
    }
    View::of(&limits.client, words)
}

fn load_view(limits: &Limits, surface: Shell) -> Option<(View, Words)> {
    let words = Words::english(temper_client_protocol_wire::FORGE, limits.client.client.domain.text, surface).ok()?;
    let view = view_for(limits, surface, &words)?;
    Some((view, words))
}
/// Refuses unusable client/view limits, overflowing transport counts and incompatible io bounds.
#[must_use]
pub fn valid(limits: &Limits) -> bool {
    checked(limits).is_some()
}
/// Keep the checked view and words when the native bounds are usable.
#[must_use]
pub fn checked(limits: &Limits) -> Option<(View, Words)> {
    checked_for_view(limits, Shell::Terminal)
}
pub(crate) fn checked_for_view(limits: &Limits, surface: Shell) -> Option<(View, Words)> {
    if !transport_valid(limits) {
        return None;
    }
    load_view(limits, surface)
}
fn transport_valid(limits: &Limits) -> bool {
    if limits.connections.exchanges != EXCHANGES
        || limits.io.intake < limits.connections.http.head.max(limits.connections.http.read)
        || limits.io.output < limits.connections.http.request.max(limits.connections.http.send)
        || limits.io.intake < tls::LARGEST_READ
        || limits.io.output < tls::largest_room(&limits.connections.tls)
    {
        return false;
    }
    let Some(heard) = limits.connections.http.read.checked_mul(3) else { return false };
    let Some(record) = limits.connections.body_bytes.checked_add(512) else { return false };
    client::valid(&limits.client)
        && jig_client_protocol_http::valid(&jig_client_protocol_http::Limits {
            record,
            chunk: limits.connections.http.read,
        })
        && heard.checked_add(8).is_some()
        && limits.io.sockets.checked_mul(64).is_some()
        && skein_io::valid(&limits.io)
}
/// The terminal's own fixed bounds, independent of configuration.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Terminal {
    pub line: u32,
    pub read: u32,
    pub interval: skein_lib::Duration,
    pub lines: u32,
    pub first: skein_lib::Duration,
    pub most: skein_lib::Duration,
}
#[must_use]
pub const fn terminal() -> Terminal {
    Terminal {
        line: 4096,
        read: 4096,
        interval: skein_lib::Duration::from_secs(1),
        lines: 32,
        first: skein_lib::Duration::from_millis(250),
        most: skein_lib::Duration::from_secs(8),
    }
}
