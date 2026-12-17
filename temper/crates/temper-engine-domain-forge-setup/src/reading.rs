//! How a repository picker's read ends (temper/docs/design/protocol/forge/engine.md, 6): a `Reachable` page or a
//! Welcome discovery's run becomes the root's `ReachableAnswer`. These reads run on every kind of forge.
use skein_forge_setup::reachable::Reached as Row;
use skein_forge_setup::reconcile::{Outcome, Why};
use skein_lib::List;
use temper_engine_domain_forge_vocabulary::{AdoptionRefusal, ForgeRefusal, Page, ReachableAnswer, Reached};

/// Which read ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Read {
    Page,
    Welcome { installation: u64 },
}

/// What a done read answers; `bound` is `limits.forge.name_bytes`.
///
/// # Panics
/// On an outcome the read never returns.
#[must_use]
pub fn done(forge: u16, read: Read, outcome: Outcome, bound: u32) -> ReachableAnswer {
    let bound = usize::try_from(bound).expect("name bound");
    match (read, outcome) {
        (Read::Welcome { installation }, Outcome::WelcomeRepository(row)) => {
            let row = match row {
                Some(row) => match copy(row, bound) {
                    Some(row) => Some(row),
                    None => return too_large(),
                },
                None => None,
            };
            ReachableAnswer::WelcomeRepository { forge, installation, row }
        }
        (Read::Page, Outcome::Reachable { rows, more }) => {
            let mut copied = List::with_capacity(u32::try_from(rows.len()).expect("bounded page"));
            for row in rows {
                let Some(row) = copy(row, bound) else { return too_large() };
                copied.push(row).expect("bounded page");
            }
            ReachableAnswer::Page(Page { rows: copied.into_boxed(), more })
        }
        _ => unreachable!("Reachable returns a page"),
    }
}

/// What a stopped read answers.
#[must_use]
pub const fn stopped(why: Why) -> ReachableAnswer {
    let reason = match why {
        Why::Busy => return ReachableAnswer::Refused(ForgeRefusal::Busy),
        Why::Missing | Why::Refused(404) => AdoptionRefusal::NotFound,
        Why::Refused(401 | 403) | Why::NotAdmin => AdoptionRefusal::NoAccess,
        Why::Refused(_) => AdoptionRefusal::Refused,
        Why::Down => AdoptionRefusal::Unreachable,
        Why::BotIsAdmin
        | Why::Unmarked
        | Why::OtherUser
        | Why::OtherApp
        | Why::KeyForm
        | Why::Unknown
        | Why::Crowded
        | Why::Unexpected
        | Why::Taken
        | Why::Empty
        | Why::TimedOut => AdoptionRefusal::InvalidAnswer,
    };
    ReachableAnswer::ForgeRefused(reason)
}

const fn too_large() -> ReachableAnswer {
    ReachableAnswer::ForgeRefused(AdoptionRefusal::TooLarge)
}

fn copy(row: Row, bound: usize) -> Option<Reached> {
    if row.owner.len() > bound || row.name.len() > bound {
        return None;
    }
    Some(Reached { id: row.id, owner_id: row.owner_id, owner: row.owner, name: row.name, private: row.private })
}
