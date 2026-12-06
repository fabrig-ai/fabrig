//! The pages and forge share jig's receiving and request bounds.
use crate::forge;
use temper_client_protocol_wire::v1 as w;
use temper_client_protocol_wire::v1::Record;

/// The wire holds 32 delegation kinds; the stock engine admits 64.
pub const AUTHORITY_ENTRIES: u32 = jig_client_protocol_wire::CEILINGS.delegation_kinds;

/// What a view draws of one document (temper/docs/design/client/view.md, 4).
pub const DRAW_DOCUMENT_BYTES: u64 = 1_048_576;

/// One file held or read by a chat (temper/docs/design/client/pages/chat/files.md, 2 and 4).
pub const CHAT_FILE_BYTES: u32 = 1_048_576;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub forge: forge::Limits,
    pub client: jig_client::Limits,
    /// Watches the TUI's launchpad keeps open beside the page that stands
    /// (`temper/docs/design/client/tui/pages/launchpad.md`, 2, *Their room*).
    /// Zero in a shell that keeps none.
    pub launchpad: u32,
    /// The uses one account row names before it says how many more. jig's
    /// `AccountCounts` bounds what the client receives; what a row draws is temper's.
    pub row_uses: u32,
    /// A conversation's window narrower than the draw bound (client/pages/chat/conversation.md, 2).
    /// `None` everywhere but the browser tier's bundle.
    pub window_bytes: Option<u64>,
    /// How far a chat's opening reads earlier. `Weight` everywhere but the TUI's host.
    pub opening: Opening,
}
/// Where a chat's opening reads stop (client/pages/chat/conversation.md, 2, *Opening history*).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    /// At a screen and a half held, or a bound below: a shell that reads earlier as the head nears.
    Weight,
    /// One page at the tail; the shell asks for earlier pages as it measures the body
    /// (client/tui/pages/chat.md, 1, *Reading back*).
    Tail,
}
impl Limits {
    /// The draw budget needs no more room than the client receives.
    #[must_use]
    pub fn draw_document_bytes(&self) -> u64 {
        DRAW_DOCUMENT_BYTES.min(self.client.domain.document_bytes)
    }

    /// Parts in one text, including its unsplit remainder (client/pages/chat/conversation.md, 3).
    #[must_use]
    pub const fn view_parts() -> u32 {
        16
    }
    /// Unique views retained by a chat (client/pages/chat/conversation.md, 3).
    #[must_use]
    pub const fn chat_views() -> u32 {
        32
    }
}
/// Refuses unusable client limits, unrepresentable page counts and forge wire bounds.
#[must_use]
pub fn valid(limits: &Limits) -> bool {
    if !jig_client::valid(&limits.client) || limits.forge.field_bytes < 7 {
        return false;
    }
    if let Some(window) = limits.window_bytes
        && (window < u64::from(limits.client.domain.long_text) || window > limits.draw_document_bytes())
    {
        return false;
    }
    let Some(wire) = forge::wire_limits(&limits.forge) else { return false };
    let Some(lines) = limits.client.domain.rows.checked_mul(4) else { return false };
    let Ok(document) = u32::try_from(limits.client.domain.document_bytes) else { return false };
    lines.checked_add(1).is_some()
        && limits.client.domain.rows.checked_mul(3).is_some()
        && document.checked_add(1).is_some()
        && w::Answer::decoded_bound(&wire).is_some()
        && w::ChangePanel::decoded_bound(&wire).is_some()
        && w::Page::decoded_bound(&wire).is_some()
        && w::Forges::decoded_bound(&wire).is_some()
}
