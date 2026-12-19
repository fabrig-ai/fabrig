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

#[test]
fn a_pieces_link_names_the_chat_it_came_from_only_in_the_browser() {
    const TITLE: &[u8] = b"Plant the first tree";
    let root = f::root_in_project(Some(f::PROJECT));
    for (browser, chat, hint) in [
        (
            true,
            Some(b"Hand over the checked change".as_slice()),
            Some("Plant the first tree · from your chat “Hand over the checked change”"),
        ),
        (
            true,
            Some(b"Hand over\nthe checked change".as_slice()),
            Some("Plant the first tree · from your chat “Hand over”"),
        ),
        (true, None, Some("Plant the first tree")),
        (false, Some(b"Hand over the checked change".as_slice()), None),
        (false, None, None),
    ] {
        let piece = Piece {
            task: 7,
            way: b"change".as_slice().into(),
            place: 1,
            title: TITLE.into(),
            source_chat: match chat {
                Some(chat) => Some(Box::from(chat)),
                None => None,
            },
            state: WorkState::Moving,
            doing: None,
            word: None,
            reds_owed: 0,
            is_change: true,
            has_direct_tasks: false,
            progress: None,
        };
        let words = if browser { f::browser_words() } else { f::words() };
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
        let mut link = None;
        for node in tree.nodes() {
            if node.role == Role::Link && node.styles.as_slice().contains(&look::FLIGHT_LINK) {
                assert!(link.replace(node).is_none(), "one piece link");
            }
        }
        let link = link.expect("the piece's link");
        assert_eq!(link.name.as_deref(), Some(crate::shared::row_title(TITLE).as_ref()), "{browser} {chat:?}");
        let hint = match hint {
            Some(hint) => Some(hint.as_bytes()),
            None => None,
        };
        assert_eq!(link.hint.as_deref(), hint, "{browser} {chat:?}");
    }
}
