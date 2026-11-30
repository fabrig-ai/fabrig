//! A detached copy's replay (temper/docs/design/protocol/git-operations.md, 1.16).
use super::{Answer, ancestors, id, meta, object, working, write_index};
use crate::Transport;
use skein_fake_checkout::{
    Checkout,
    git::{self, Tree},
};

pub(crate) const ORIGINAL_HEAD: &[u8] = b"temper-replay-head";

fn saved_head(checkout: &Checkout, at: &[u8], name: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(checkout.content(&meta(checkout, at, name))?.try_into().ok()?))
}

fn no_replay() -> Answer {
    Answer { exit: 128, stdout: Vec::new(), stderr: b"fatal: No rebase in progress?\n".to_vec() }
}

pub(super) fn quit(checkout: &mut Checkout, at: &[u8]) -> Answer {
    let state = meta(checkout, at, ORIGINAL_HEAD);
    if !checkout.exists(&state) {
        return no_replay();
    }
    checkout.remove(&state);
    Answer::success(Vec::new())
}

pub(super) fn abort(checkout: &mut Checkout, at: &[u8], transport: &impl Transport) -> Answer {
    let Some(original) = saved_head(checkout, at, ORIGINAL_HEAD) else { return no_replay() };
    if git::check_out(transport, checkout, at, original).is_err() {
        return Answer::local_failure();
    }
    write_index(checkout, at, working(checkout, at));
    checkout.remove(&meta(checkout, at, ORIGINAL_HEAD));
    Answer::success(Vec::new())
}

pub(super) fn head(checkout: &Checkout, at: &[u8]) -> Answer {
    match saved_head(checkout, at, b"temper-head") {
        Some(head) => Answer::success([id(head).as_slice(), b"\n"].concat()),
        None => Answer { exit: 128, stdout: Vec::new(), stderr: b"fatal: Needed a single revision\n".to_vec() },
    }
}

pub(super) fn start(
    checkout: &mut Checkout,
    at: &[u8],
    transport: &mut impl Transport,
    from: u64,
    onto: u64,
) -> Answer {
    let Some(original) = saved_head(checkout, at, b"temper-head") else { return Answer::local_failure() };
    let state = meta(checkout, at, ORIGINAL_HEAD);
    if checkout.exists(&state)
        || checkout.exists(&meta(checkout, at, b"temper-conflicts"))
        || checkout.exists(&meta(checkout, at, b"MERGE_HEAD"))
        || [from, onto, original].into_iter().any(|commit| !git::object_present(checkout, at, commit))
    {
        return Answer::local_failure();
    }

    let included = ancestors(transport, original);
    let excluded = ancestors(transport, from);
    let mut current = onto;
    let mut tree = transport.tree(onto);
    // Counts increase topologically. Walk the whole range, but pick only nonmerges.
    for &pick in included.difference(&excluded) {
        if transport.merge_parent(pick).is_some() {
            continue;
        }
        let base = transport.parent(pick).map_or_else(Tree::new, |parent| transport.tree(parent));
        let (applied, merged) = git::apply_changes(&base, &tree, &transport.tree(pick));
        if !merged.conflicts.is_empty() {
            checkout.write(&state, &original.to_le_bytes());
            checkout.write(&meta(checkout, at, b"temper-head"), &current.to_le_bytes());
            checkout.replace_tree(at, &applied);
            git::write_conflicts(checkout, at, &merged);
            write_index(checkout, at, tree);
            return Answer { exit: 1, stdout: Vec::new(), stderr: Vec::new() };
        }
        let message = transport.message(pick);
        current = transport.commit_tree(current, None, applied.clone(), &message);
        checkout.write(&object(checkout, at, current), b"");
        tree = applied;
    }

    checkout.write(&meta(checkout, at, b"temper-head"), &current.to_le_bytes());
    checkout.replace_tree(at, &tree);
    write_index(checkout, at, tree);
    Answer::success(Vec::new())
}
