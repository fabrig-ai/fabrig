use super::{bytes, commit};
use crate::bases::{Copies, Operation, Place};
use crate::git::Op;
use skein_lib::Token;

#[test]
fn only_look_checkout_and_contents_reach_the_forge() {
    let at = Place { base: Token::new(1), git: None };
    let head = commit(1);
    let remote = bytes(b"repo");
    let identity = 3;
    let account = None;
    for (operation, reaches_forge) in [
        (Operation::Look { remote: remote.clone(), head, identity, account }, true),
        (Operation::Copy { by: Copies::Clone }, false),
        (Operation::Make { remote: remote.clone() }, false),
        (Operation::CheckOut { head, identity, account }, true),
        (Operation::Contents { head, identity, account }, true),
        (Operation::Check { head }, false),
        (Operation::Pack { store: true }, false),
        (Operation::Place { remote, head, when: 1 }, false),
        (Operation::Discard, false),
        (Operation::Retire, false),
    ] {
        let op = Op::Base { at: at.clone(), operation: Box::new(operation) };
        assert_eq!(op.is_remote(), reaches_forge, "{op:?}");
    }
}
