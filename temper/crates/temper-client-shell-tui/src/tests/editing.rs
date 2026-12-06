use super::*;

fn edit(host: &mut Host, key: Key) {
    host.frame();
    empty(&host.report(Report::Key(key)));
}

#[test]
fn undo_restores_each_edit_and_its_caret_without_changing_yank() {
    let mut host = left_off_host();
    typed(&mut host, "aλb".as_bytes());
    edit(&mut host, Key::End);
    edit(&mut host, Key::Left);
    assert_eq!(host.focus.caret, 3);
    edit(&mut host, Key::Control(b'w'));
    assert_eq!(host.words(), b"b");
    edit(&mut host, Key::Char('x'));
    edit(&mut host, Key::End);

    host.frame();
    assert_eq!(host.event_of(&Key::ControlUnderscore), Some(Event::Typed { value: b"b".as_slice().into() }));
    assert_eq!(host.words(), b"xb");
    assert_eq!(host.focus.caret, 2);
    edit(&mut host, Key::ControlUnderscore);
    assert_eq!(host.words(), b"b");
    assert_eq!(host.focus.caret, 0);
    edit(&mut host, Key::ControlUnderscore);
    assert_eq!(host.words(), "aλb".as_bytes());
    assert_eq!(host.focus.caret, 3);

    edit(&mut host, Key::Home);
    assert_eq!(host.event_of(&Key::ControlUnderscore), None);
    edit(&mut host, Key::ControlUnderscore);
    assert_eq!(host.words(), "aλb".as_bytes());
    assert_eq!(host.focus.caret, 0);
    edit(&mut host, Key::Control(b'y'));
    assert_eq!(host.words(), "aλaλb".as_bytes());
}

#[test]
fn undo_does_not_leave_the_list_or_edit_its_draft() {
    let mut host = left_off_host();
    edit(&mut host, Key::Char('x'));
    edit(&mut host, Key::Down);
    assert_eq!(host.state().picked(), Some((Row::Chat { task: NEWEST }, true)));
    assert_eq!(host.event_of(&Key::ControlUnderscore), None);
    edit(&mut host, Key::ControlUnderscore);
    assert_eq!(host.state().picked(), Some((Row::Chat { task: NEWEST }, true)));
    assert_eq!(host.words(), b"x");

    edit(&mut host, Key::Escape);
    edit(&mut host, Key::ControlUnderscore);
    assert_eq!(host.words(), b"");
}

#[test]
fn shell_edits_still_act_at_the_end_of_the_box_after_leaving_the_list() {
    let mut host = left_off_host();
    for (key, value) in [
        (Key::AltBackspace, Some(b"fix the ".as_slice())),
        (Key::Alt('d'), None),
        (Key::Control(b'w'), Some(b"fix the ")),
        (Key::Control(b'k'), None),
        (Key::Control(b'u'), Some(b"")),
        (Key::Control(b'd'), None),
        (Key::Control(b'y'), Some(b"fix the bug again")),
    ] {
        if key == Key::Control(b'y') {
            typed(&mut host, b" again");
            host.frame();
            empty(&host.report(Report::Key(Key::Home)));
            empty(&host.report(Report::Key(Key::Control(b'k'))));
            assert_eq!(host.words(), b"");
        }
        typed(&mut host, b"fix the bug");
        host.frame();
        empty(&host.report(Report::Key(Key::Home)));
        empty(&host.report(Report::Key(Key::Down)));
        assert_eq!(host.state().picked(), Some((Row::Chat { task: NEWEST }, true)));
        host.frame();
        empty(&host.report(Report::Key(Key::Escape)));
        host.frame();
        let event = value.map(|value| Event::Typed { value: value.into() });
        assert_eq!(host.event_of(&key), event, "{key:?}");
        assert_eq!(host.words(), b"fix the bug");
        empty(&host.report(Report::Key(key.clone())));
        assert_eq!(host.state().picked(), None, "{key:?}");
        assert_eq!(host.words(), value.unwrap_or(b"fix the bug"), "{key:?}");
        assert!(host.frame().cursor().is_some(), "{key:?}");
    }
}

#[test]
fn shell_caret_moves_neither_leave_the_list_nor_go_back_from_a_draft() {
    const DRAFT: &[u8] = b"fix the bug";
    let mut host = left_off_host();
    host.frame();
    assert_eq!(host.event_of(&Key::Control(b'b')), None);
    empty(&host.report(Report::Key(Key::Control(b'b'))));
    assert_eq!(host.view.picked(), None);
    typed(&mut host, DRAFT);
    host.frame();
    empty(&host.report(Report::Key(Key::Down)));
    for key in [
        Key::Control(b'b'),
        Key::Control(b'f'),
        Key::Alt('b'),
        Key::Alt('f'),
        Key::ControlLeft,
        Key::ControlRight,
        Key::AltLeft,
        Key::AltRight,
    ] {
        host.frame();
        assert_eq!(host.event_of(&key), None, "{key:?}");
        empty(&host.report(Report::Key(key.clone())));
        assert_eq!(host.state().picked(), Some((Row::Chat { task: NEWEST }, true)), "{key:?}");
        assert_eq!(host.words(), DRAFT, "{key:?}");
    }

    host.report(Report::Key(Key::Enter));
    typed(&mut host, DRAFT);
    host.frame();
    assert_eq!(host.root.pages().address(), &Address::Chat { task: NEWEST });
    empty(&host.report(Report::Key(Key::Home)));
    assert_eq!(host.event_of(&Key::Control(b'b')), None);
    empty(&host.report(Report::Key(Key::Control(b'b'))));
    assert_eq!(host.root.pages().address(), &Address::Chat { task: NEWEST });
    assert!(host.event_of(&Key::Left).is_some());
    host.report(Report::Key(Key::Left));
    assert_eq!(host.root.pages().address(), &Address::Home { project: 3 });
}

#[test]
fn shell_yank_uses_the_hosts_last_deletion_but_event_of_does_not_change_it() {
    let mut host = left_off_host();
    let kill = Key::Control(b'k');
    let yank = Key::Control(b'y');
    typed(&mut host, b"cut");
    host.frame();
    empty(&host.report(Report::Key(Key::Home)));
    empty(&host.report(Report::Key(kill)));
    assert_eq!(host.words(), b"");
    empty(&host.report(Report::Key(yank.clone())));
    assert_eq!(host.words(), b"cut");

    typed(&mut host, b"keep");
    host.frame();
    empty(&host.report(Report::Key(Key::End)));
    assert_eq!(host.event_of(&Key::Control(b'u')), Some(Event::Typed { value: Box::default() }));
    assert_eq!(host.words(), b"keep");
    assert_eq!(host.event_of(&yank), Some(Event::Typed { value: b"keepcut".as_slice().into() }));
    empty(&host.report(Report::Key(yank)));
    assert_eq!(host.words(), b"keepcut");
}
