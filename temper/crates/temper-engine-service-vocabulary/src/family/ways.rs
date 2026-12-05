//! Paths, watched ways and read views (temper/docs/design/client/forge/records.md;
//! temper/docs/design/client/forge/served.md).
use super::{Context, maps};
use alloc::boxed::Box;
use skein_codec::Reason;
use skein_lib::{List, usize_of};
use temper_client_protocol_wire::v1 as w;
use temper_client_protocol_wire::v1::Record;
use temper_engine_domain::ways;

/// Encode the project's ways, refusing a document beyond any wire bound.
#[must_use]
pub fn ways_panel(document: ways::WaysDocument, limits: &w::Limits) -> Option<Box<[u8]>> {
    let panel = maps::ways_panel_to_record(&document).ok()?;
    drop(document);
    panel.encode(limits).ok()
}

pub(super) fn view_answer(view: &ways::View, limits: &w::Limits) -> Option<Box<[u8]>> {
    let view = view_to_record(view, &Context::Sending(limits)).ok()?;
    let answer = w::ViewAnswer { view };
    answer.encode(limits).ok()
}

pub(crate) fn file_revision_to_record(value: &temper_engine_domain_forge::ChecksRevision) -> w::FileRevision {
    w::FileRevision { number: value.number, commit: temper_engine_domain_forge::commit_text(&value.commit) }
}

pub(crate) fn file_refusal_to_record(value: &temper_engine_domain_forge::DotTemperRefusal) -> w::FileRefusal {
    let commit = match &value.commit {
        Some(commit) => Some(temper_engine_domain_forge::commit_text(commit)),
        None => None,
    };
    w::FileRefusal { commit, words: skein_lib::bytes::utf8_replaced(&value.words) }
}

// A recipe has no client capability until clients read a work's path.
pub(crate) fn opens_to_record(opens: &ways::Opens) -> w::Opens {
    match opens {
        ways::Opens::Nothing | ways::Opens::Recipe(_) => w::Opens::Nothing,
        ways::Opens::Charter(charter) => w::Opens::Charter(w::OpensCharter { charter: *charter }),
        ways::Opens::Rule { kind, scope, number } => {
            w::Opens::Rule(w::OpensRule { kind: *kind, scope: *scope, number: *number })
        }
        ways::Opens::Gate { number, charter } => w::Opens::Gate(w::OpensGate { number: *number, charter: *charter }),
        ways::Opens::Tier(name) => w::Opens::Tier(w::OpensTier { name: name.clone() }),
        ways::Opens::Queue => w::Opens::Queue,
        ways::Opens::Turn => w::Opens::Turn,
    }
}

fn view_to_record(view: &ways::View, context: &Context<'_>) -> Result<w::View, w::Problem> {
    Ok(match view {
        ways::View::Way(way) => w::View::Way(w::WayView {
            name: way.name.clone(),
            line: way.line.clone(),
            path: maps::branch_path_to_record(&way.path)?,
            current: way.current,
        }),
        ways::View::Path(path) => w::View::Path(maps::branch_path_to_record(path)?),
        ways::View::Proposal { before, after } => w::View::Proposal(w::ProposalView {
            before: maps::branch_path_to_record(before)?,
            after: maps::branch_path_to_record(after)?,
        }),
        ways::View::Charter { charter, card } => {
            w::View::Charter(w::CharterView { charter: *charter, card: maps::card_to_record(card)? })
        }
        ways::View::Rule { kind, number, card } => {
            w::View::Rule(w::RuleView { kind: *kind, number: *number, card: maps::card_to_record(card)? })
        }
        ways::View::Roles(roles) => w::View::Roles(roles_view_to_record(roles, context)?),
        ways::View::NotDrawn(words) => w::View::NotDrawn(w::NotDrawn { words: words.clone() }),
    })
}

// The domain keeps each charter and its card as a pair, not a record.
fn roles_view_to_record(values: &[(u32, ways::Card)], context: &Context<'_>) -> Result<w::RolesView, w::Problem> {
    let capacity = context.limits().roles_view_roles;
    if values.len() > usize_of(capacity) {
        return Err(w::paths::ROLES_VIEW_ROLES.problem(Reason::Bound));
    }
    let mut roles = List::with_capacity(capacity);
    for (charter, value) in values {
        let card = maps::card_to_record(value)?;
        roles.push(w::CharterView { charter: *charter, card }).expect("checked roles count");
    }
    Ok(w::RolesView { roles })
}
