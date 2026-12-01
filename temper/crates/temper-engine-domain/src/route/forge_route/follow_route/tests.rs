//! Formatting the standing role's words notice (domain/forge/follows.md, 4).
use temper_engine_domain_procedures::follow::end_words;

#[test]
fn a_role_end_message_cuts_only_the_reason() {
    const FOLLOW: u32 = 1;
    const CHANGE: u64 = 20;
    const AFTER: [u8; 32] = [0xab; 32];
    const EXPECTED: &[u8] = "Follow 1's change 20 ended without landing: revise é…\n\nStart it again or skip it with your follow tool: landing abababababababababababababababababababababababababababababababab.".as_bytes();
    // One more byte than the expected line leaves half of the next character.
    const MESSAGE_BYTES: usize = EXPECTED.len() + 1;
    let words = end_words(FOLLOW, CHANGE, "revise ééé before trying again".as_bytes(), &AFTER, MESSAGE_BYTES);
    assert_eq!(words.as_ref(), EXPECTED);
}
