//! Shared view fixtures staged for the kit (temper/docs/design/client/view-crates.md, 4.2–4.3).

#![expect(
    clippy::unwrap_used,
    clippy::manual_map,
    clippy::needless_pass_by_value,
    clippy::single_match_else,
    reason = "the shared test fixtures retain their setup and semantic inspection unchanged"
)]
#![cfg_attr(
    not(test),
    expect(clippy::wildcard_imports, reason = "the shared test fixtures retain their imports unchanged")
)]
use skein_lib::{Duration, List, RequestLimits, Wall};
use temper_client_domain::{Limits, forge};
use temper_client_view_words::{look, paths, words};
pub use temper_fixtures::first_run;

pub mod accounts;
pub mod cards;
pub mod chat;
pub mod chat_helpers;
pub mod chats;
pub mod choice;
pub mod confirm;
pub mod connect_forge;
pub mod connect_model;
pub mod delegation;
pub mod document;
pub mod engine;
pub mod goal;
pub mod goals;
pub mod groups;
pub mod home;
pub mod inbox;
pub mod limits_helpers;
pub mod milestones;
pub mod needs;
pub mod panel;
pub mod playground;
pub mod public_records;
pub mod rail;
pub mod readers;
pub mod roots;
pub mod task;
pub mod task_helpers;
pub mod team;
pub mod team_sessions;
pub mod terminal;
pub mod welcome;
pub use readers::*;
pub use roots::*;

pub const NOW: Wall = Wall::EPOCH;
pub const FORGE: u16 = temper_client_protocol_wire::number(temper_client_protocol_wire::Owner::Forge);
pub const PROJECT: u32 = 1;
pub const SECOND_PROJECT: u32 = 2;
pub const SEED: u64 = 11;

/// The line-title rule at 99 characters and at its unchanged 80-character bound.
#[must_use]
pub fn row_titles() -> [(&'static [u8], &'static [u8]); 2] {
    [
        (
            b"abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd",
            "abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd abcd…".as_bytes(),
        ),
        (
            b"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            b"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
        ),
    ]
}
#[expect(clippy::arithmetic_side_effects, reason = "the request count is the nonzero constant declared here")]
#[must_use]
pub fn limits() -> Limits {
    {
        let requests = RequestLimits {
            requests: 4,
            bytes: 262_144,
            out: 16,
            first: Duration::from_millis(10),
            most: Duration::from_millis(80),
            margin: Duration::from_secs(1),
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
                ask_bytes: requests.bytes / u64::from(requests.requests),
                // The page handles, project-needs, session settings and Home decisions watches, trials and a running trial task.
                handles: 21, // Four findings subjects and one live-goals menu.
                watches: 23, // Four findings subjects and one live-goals menu.
                turn_bytes: 65536,
                backoff: jig_client::Backoff { first: Duration::from_millis(10), most: Duration::from_millis(80) },
                authority: 12,
                heartbeat: Duration::from_millis(100),
                reads: 8,
                parts: 8,
                delegates: 2,
                document_bytes: 65536,
                records: 2,
                kept: 4,
                projects: 2,
                text: 32,
                long_text: 32,
                turn_text: 32,
                rows: 2,
                fields: 4,
                segments: 9,
            },
            exchanges: 8,
        };

        Limits {
            forge: forge::Limits { field_bytes: 256, checks: 8 },
            client,
            launchpad: 0,
            row_uses: 8,
            window_bytes: None,
            opening: temper_client_domain::limits::Opening::Weight,
            kept: temper_client_domain::limits::KeptChats::NONE,
        }
    }
}
#[must_use]
pub fn words() -> crate::words::Words {
    english(crate::words::Shell::Terminal)
}
#[must_use]
pub fn browser_words() -> crate::words::Words {
    english(crate::words::Shell::Browser)
}
/// The forge's English at the kit's text bound, a copy of the book this process loaded once.
#[must_use]
pub fn english(shell: crate::words::Shell) -> crate::words::Words {
    english_at(64, shell)
}
/// The forge's English at a text bound: loaded once per process for each bound and shell, as the view kit's
/// tests need few of them, and copied for each caller, since a view owns its phrasebook
/// (temper/docs/design/client/view.md, 1).
#[must_use]
pub fn english_at(text: u32, shell: crate::words::Shell) -> crate::words::Words {
    static LOADED: std::sync::Mutex<Vec<(u32, crate::words::Shell, crate::words::Words)>> =
        std::sync::Mutex::new(Vec::new());
    let mut loaded = LOADED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, _, words)) = loaded.iter().find(|(bound, kept, _)| *bound == text && *kept == shell) {
        return words.clone();
    }
    let words = crate::words::Words::english(FORGE, text, shell).expect("forge English fits");
    loaded.push((text, shell, words.clone()));
    words
}

#[must_use]
pub fn tree_limits() -> skein_ui::Limits {
    skein_ui::Limits {
        // The largest goal plan and its frame, including Changes' link and text,
        // and five nodes for the rail menu wrapper, menu and three items.
        // The default draft entry adds a goal link and its text.
        // Seven decided rows each add their Allowed sentence; Work and Deployment add their frame nodes.
        nodes: 224,
        depth: 32,
        text_per_node: 512,
        text_bytes: 98304,
        drawing_bytes: crate::paths::DATA,
        scene_marks: crate::paths::MARKS,
        scene_bytes: crate::paths::SCENE_BYTES,
        styles_per_node: 5,
        patches: 960,
        bindings: 128,
        slots: 32,
        markdown_depth: 3,
    }
}
#[must_use]
pub fn domain_limits() -> Limits {
    limits()
}
/// The link's limits for the kit's records, built once per process.
#[must_use]
pub fn link_limits() -> &'static jig_client_protocol_link::Limits {
    static LINK: std::sync::OnceLock<jig_client_protocol_link::Limits> = std::sync::OnceLock::new();
    LINK.get_or_init(|| {
        let limits = limits();
        jig_client_protocol_link::Limits::new(limits.client.domain, limits.client.exchanges).expect("link limits")
    })
}
#[must_use]
pub fn path(segments: &[&[u8]]) -> List<Box<[u8]>> {
    let mut path = List::with_capacity(u32::try_from(segments.len()).expect("fixture segments fit"));
    for segment in segments {
        path.push(skein_lib::bytes::copy_of(segment)).expect("fixture path fits");
    }
    path
}
