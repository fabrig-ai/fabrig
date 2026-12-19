//! A standing role's refusal of raw work names the ways its grant gives.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with strings"
)]
use super::*;
use temper_engine_step_kit::goal_hold;

const REFUSED: &str = "delegate: task 1 would be work, which starts in a way; acme offers change, goal, milestone";

fn role(words: &[u8]) -> tasks::RunContext {
    let mut caller = goal_hold::holder(Box::new([]));
    caller.ended_by = tasks::EndedBy::Standing;
    caller.spec.words = words.into();
    caller
}

#[test]
fn a_standing_roles_refusal_names_the_ways_its_grant_gives_or_why_it_gives_none() {
    // (what, the role's live words, what its refusal adds)
    let cases = [
        (
            "a grant of two ways",
            b"Watch the project\n\nWays: change, milestone\n".as_slice(),
            "; a standing role starts work with start; granted ways: change, milestone",
        ),
        (
            "a grant of one way",
            b"Watch the project\n\nWays: land\n",
            "; a standing role starts work with start; granted ways: land",
        ),
        (
            "words with no grant",
            b"Watch the project",
            "; a standing role starts work with start; no grant; use the project's default way",
        ),
        (
            "a grant that does not read",
            b"Watch the project\n\nMay set: nonsense\n",
            "; a standing role starts work with start; the grant does not read: line 3: `May set:` needs a `Ways:` line",
        ),
    ];
    for (what, words, added) in cases {
        let refused = role_refusal(&role(words), REFUSED.as_bytes());
        assert_eq!(String::from_utf8_lossy(&refused), format!("{REFUSED}{added}"), "{what}");
    }
}
