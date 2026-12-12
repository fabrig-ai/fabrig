use super::*;
use crate::tests::fixtures as f;
use skein_lib::Wall;

#[test]
fn a_bad_byte_in_a_way_word_draws_as_a_question_mark() {
    // The wire rejects bad UTF-8. Exercise the display boundary with a built value.
    let root = f::root_in_project(Some(f::PROJECT));
    let piece = Piece {
        task: 1,
        way: b"translate".as_slice().into(),
        place: 1,
        title: b"Translate a chapter".as_slice().into(),
        source_chat: None,
        state: WorkState::Moving,
        doing: None,
        word: Some(b"translat\xffng".as_slice().into()),
        reds_owed: 0,
        is_change: false,
        has_direct_tasks: false,
        progress: None,
    };
    for words in [f::browser_words(), f::words()] {
        let limits = f::tree_limits();
        let mut b = Builder::new(&limits);
        let mut bindings = Bindings::new(limits.bindings);
        let mut times = Times::new(Wall::EPOCH);
        let mut rows =
            Rows { root: &root, words: &words, bindings: &mut bindings, times: &mut times, project: f::PROJECT };
        b.open(Role::Page);
        rows.live_line(&mut b, &piece, false);
        b.close();
        let tree = b.finish();
        let mut found = false;
        for node in tree.nodes() {
            for run in &node.text {
                found |= run.text.as_ref() == b"translat?ng";
            }
        }
        assert!(found, "the row shows the way word with its bad byte replaced");
    }
}
