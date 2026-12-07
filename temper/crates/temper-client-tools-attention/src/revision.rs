//! File revisions in settings and finding views (temper/docs/design/domain/areas.md, 7).
use temper_client_protocol_wire::v1 as w;

#[must_use]
pub fn short_commit(commit: &[u8]) -> &[u8] {
    commit.get(..commit.len().min(12)).expect("bounded commit prefix")
}

pub fn revision_json(revision: &w::FileRevision, out: &mut skein_json::writer::Encoder) {
    out.key(b"number");
    out.unsigned(revision.number);
    out.key(b"commit");
    out.string(&revision.commit);
}
