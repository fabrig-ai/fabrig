use crate::{Command, Key, alias};
use skein_lib::{Queue, Token, bytes};
use skein_ui::{Act, Binding, Builder, EntryKind, Limits, Modifier, NodeId, Owner, Role, Shortcut, State, Tree};
use skein_ui_screen::Focus;

fn command(key: &Key, tree: &Tree, focus: &mut Focus, limits: &Limits) -> Command {
    crate::command(key, tree, focus, &mut Box::default(), limits)
}

// Room for the nested forms, disabled select and nine interactive roles below.
const LIMITS: Limits =
    Limits { nodes: 32, depth: 8, text_per_node: 64, text_bytes: 512, bindings: 24, patches: 192, ..Limits::EMPTY };
fn binding() -> Binding {
    Binding { owner: Owner { number: 1 }, token: Token::new(1) }
}
fn shown(builder: Builder) -> Tree {
    let mut tree = builder.finish();
    let mut patches = Queue::with_capacity(LIMITS.patches);
    skein_ui::diff(&Tree::new(LIMITS.nodes), &mut tree, &LIMITS, &mut 1, &mut patches);
    tree
}
fn control(b: &mut Builder, role: Role, submit: bool, disabled: bool) {
    b.open(role);
    b.name(b"N");
    b.bind(binding());
    if role.is_text_field() {
        b.value("aéz".as_bytes(), 0);
        if submit {
            b.state(State::SubmitsOnEnter);
        }
    }
    if disabled {
        b.state(State::Disabled);
    }
    b.close();
}
fn single(role: Role, submit: bool, disabled: bool) -> Tree {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    control(&mut b, role, submit, disabled);
    b.close();
    shown(b)
}
fn focus(tree: &Tree, at: u32) -> Focus {
    Focus { node: Some(tree.get(at).expect("fixture node").id), caret: 3, scroll: 12, honoured: 7, ..Focus::default() }
}
fn input(value: &[u8], node: NodeId) -> Command {
    Command::Act { node, act: Act::Input { value: bytes::copy_of(value) } }
}
#[test]
fn enter_and_space_take_only_the_focused_roles_act() {
    for (role, enter, space) in [
        (Role::Button, Act::Press, Act::Press),
        (Role::Link, Act::Press, Act::Press),
        (Role::Tab, Act::Press, Act::Press),
        (Role::MenuItem, Act::Press, Act::Press),
        (Role::Option, Act::Press, Act::Press),
        (Role::Check, Act::Toggle, Act::Toggle),
        (Role::Choice, Act::Toggle, Act::Toggle),
        (Role::TextField, Act::Submit, Act::Input { value: bytes::copy_of("aé z".as_bytes()) }),
        (Role::TextArea, Act::Submit, Act::Input { value: bytes::copy_of("aé z".as_bytes()) }),
    ] {
        let tree = single(role, true, false);
        let node = tree.get(1).expect("control").id;
        for (key, act) in [(Key::Enter, enter), (Key::Char(' '), space)] {
            assert_eq!(
                command(&key, &tree, &mut focus(&tree, 1), &LIMITS),
                Command::Act { node, act },
                "{role:?}, {key:?}"
            );
        }
    }
    for role in [Role::TextField, Role::TextArea] {
        let tree = single(role, false, false);
        assert_eq!(command(&Key::Enter, &tree, &mut focus(&tree, 1), &LIMITS), Command::Nothing);
    }
}
#[test]
fn fields_edit_whole_values_and_move_by_characters() {
    for role in [Role::TextField, Role::TextArea] {
        let tree = single(role, false, false);
        let node = tree.get(1).expect("field").id;
        for (key, at, expected, caret) in [
            (Key::Char('🙂'), 3, input("aé🙂z".as_bytes(), node), 7),
            (Key::Paste(bytes::copy_of("🙂".as_bytes())), 3, input("aé🙂z".as_bytes(), node), 7),
            (Key::Backspace, 3, input(b"az", node), 1),
            (Key::Delete, 1, input(b"az", node), 1),
            (Key::Left, 3, Command::Moved, 1),
            (Key::Right, 1, Command::Moved, 3),
            (Key::Home, 3, Command::Moved, 0),
            (Key::End, 0, Command::Moved, 4),
            (Key::Backspace, 0, Command::Nothing, 0),
            (Key::Delete, 4, Command::Nothing, 4),
            (Key::Left, 0, Command::Nothing, 0),
            (Key::Right, 4, Command::Nothing, 4),
            (Key::Home, 0, Command::Nothing, 0),
            (Key::End, 4, Command::Nothing, 4),
        ] {
            let mut focus = focus(&tree, 1);
            focus.caret = at;
            assert_eq!(command(&key, &tree, &mut focus, &LIMITS), expected, "{role:?}, {key:?}, caret {at}");
            assert_eq!(focus.caret, caret, "{role:?}, {key:?}");
        }
    }
}
#[test]
fn field_pastes_flatten_breaks_and_drop_trailing_breaks() {
    for (role, text, expected) in [
        (Role::TextField, b"x\r\ny\nz\r\n\n".as_slice(), Some("aéx y zz".as_bytes())),
        (Role::TextField, b"\r\n", None),
        (Role::TextField, b"x \n", Some("aéx z".as_bytes())),
        (Role::TextArea, b"x\r\ny\n", Some("aéx\r\ny\nz".as_bytes())),
    ] {
        let tree = single(role, false, false);
        let mut focus = focus(&tree, 1);
        let node = focus.node.expect("field focus");
        let wanted = match expected {
            Some(value) => input(value, node),
            None => Command::Nothing,
        };
        assert_eq!(
            command(&Key::Paste(bytes::copy_of(text)), &tree, &mut focus, &LIMITS),
            wanted,
            "{role:?}, {text:?}"
        );
    }
}
#[test]
fn a_refused_paste_leaves_the_editor_unchanged() {
    const FIELD: u32 = 1; // The fixture's only child.
    const LAST_DELETION: &[u8] = b"held";
    for (role, focused) in [(Role::TextField, true), (Role::TextArea, true), (Role::TextField, false)] {
        let tree = single(role, false, false);
        let mut focus = focus(&tree, FIELD);
        if !focused {
            focus.node = None;
        }
        let before = focus;
        let mut deleted = bytes::copy_of(LAST_DELETION);
        let key = Key::PasteTooLong;
        assert_eq!(crate::command(&key, &tree, &mut focus, &mut deleted, &LIMITS), Command::Nothing);
        assert_eq!(focus, before);
        assert_eq!(deleted.as_ref(), LAST_DELETION);
        assert_eq!(alias(&key, &tree, &focus), None);
    }
}
#[test]
fn inputs_at_the_nodes_text_bound_hold_and_past_it_do_nothing() {
    let tree = single(Role::TextField, false, false);
    let node = tree.get(1).expect("field").id;
    // Name N is one byte; aéz four; inserting q takes the node to six.
    for (bound, expected, caret) in [(6, input("aéqz".as_bytes(), node), 4), (5, Command::Nothing, 3)] {
        let mut focus = focus(&tree, 1);
        let limits = Limits { text_per_node: bound, ..LIMITS };
        assert_eq!(command(&Key::Char('q'), &tree, &mut focus, &limits), expected);
        assert_eq!(focus.caret, caret);
    }
}
fn focus_tree() -> Tree {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    control(&mut b, Role::Button, false, false);
    control(&mut b, Role::Button, false, true);
    b.open(Role::Button);
    b.name(b"unbound");
    b.close();
    b.open(Role::Select);
    b.state(State::Disabled);
    control(&mut b, Role::Option, false, false);
    b.close();
    control(&mut b, Role::TextField, false, false);
    control(&mut b, Role::Link, false, false);
    control(&mut b, Role::TextArea, false, false);
    control(&mut b, Role::Choice, false, false);
    control(&mut b, Role::Check, false, false);
    control(&mut b, Role::Option, false, false);
    control(&mut b, Role::Tab, false, false);
    control(&mut b, Role::MenuItem, false, false);
    b.close();
    shown(b)
}
#[test]
fn focus_walks_enabled_bound_controls_and_wraps_both_ends() {
    let tree = focus_tree();
    for (key, order) in [
        (Key::Tab, &[1, 6, 7, 8, 9, 10, 11, 12, 13, 1][..]),
        (Key::Down, &[1, 6, 7, 8, 9, 10, 11, 12, 13, 1]),
        (Key::BackTab, &[13, 12, 11, 10, 9, 8, 7, 6, 1, 13]),
        (Key::Up, &[13, 12, 11, 10, 9, 8, 7, 6, 1, 13]),
    ] {
        let mut focus = Focus::default();
        for index in order {
            assert_eq!(command(&key, &tree, &mut focus, &LIMITS), Command::Moved, "{key:?}, index {index}");
            assert_eq!(focus.node, Some(tree.get(*index).expect("ordered fixture control").id));
            let expected_caret = if *index == 6 || *index == 8 { 4 } else { 0 };
            assert_eq!(focus.caret, expected_caret);
        }
    }
}
#[test]
fn pages_scroll_and_control_c_closes_on_every_focus() {
    let tree = focus_tree();
    for (rows, key, start, following, end, follow, wanted) in [
        (0, Key::PageUp, 12, true, 11, false, Command::Moved),
        (0, Key::PageDown, 12, true, 13, true, Command::Moved),
        (1, Key::PageUp, 12, true, 11, false, Command::Moved),
        (1, Key::PageDown, 12, true, 13, true, Command::Moved),
        (10, Key::PageUp, 12, true, 3, false, Command::Moved),
        (10, Key::PageDown, 12, true, 21, true, Command::Moved),
        (10, Key::PageUp, 0, true, 0, false, Command::Moved),
        (10, Key::PageUp, 12, false, 3, false, Command::Moved),
        (10, Key::PageDown, 12, false, 21, false, Command::Moved),
        (10, Key::PageUp, 4, false, 0, false, Command::Moved),
        (10, Key::PageUp, 0, false, 0, false, Command::Nothing),
        (10, Key::PageDown, u32::MAX, false, u32::MAX, false, Command::Nothing),
        (10, Key::Control(b'c'), 12, false, 12, false, Command::Close),
        (10, Key::Control(b'c'), 0, false, 0, false, Command::Close),
    ] {
        let alias = if key == Key::PageUp {
            Some(Key::Alt('v'))
        } else if key == Key::PageDown {
            Some(Key::Control(b'v'))
        } else {
            None
        };
        for key in core::iter::once(key).chain(alias) {
            for index in 0..=tree.len() {
                let mut initial = Focus { scroll: start, rows, follow: following, ..Focus::default() };
                if let Some(node) = tree.get(index) {
                    initial.node = Some(node.id);
                }
                let mut focus = initial;
                let got = command(&key, &tree, &mut focus, &LIMITS);
                assert_eq!(
                    (&got, focus),
                    (&wanted, Focus { scroll: end, follow, ..initial }),
                    "{key:?}, rows {rows}, start {start}, following {following}"
                );
            }
        }
    }
}
fn shortcuts() -> Tree {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    for modifier in [Modifier::Plain, Modifier::Primary, Modifier::Alt] {
        for disabled in [true, false, false] {
            b.open(Role::Button);
            b.bind(binding());
            b.shortcut(Shortcut { key: b'x', modifier });
            if disabled {
                b.state(State::Disabled);
            }
            b.close();
        }
    }
    for role in [Role::TextField, Role::TextArea] {
        control(&mut b, role, false, false);
    }
    b.close();
    shown(b)
}
#[test]
fn shortcuts_choose_first_enabled_and_plain_never_presses_in_fields() {
    let tree = shortcuts();
    for (key, index) in [(Key::Char('x'), 2), (Key::Control(b'x'), 5), (Key::Alt('x'), 8)] {
        for focused in [None, Some(1), Some(10), Some(11)] {
            let mut focus = match focused {
                Some(at) => focus(&tree, at),
                None => Focus::default(),
            };
            let expected = if key == Key::Char('x') && (focused == Some(10) || focused == Some(11)) {
                input("aéxz".as_bytes(), focus.node.expect("field"))
            } else {
                Command::Act { node: tree.get(index).expect("shortcut target").id, act: Act::Press }
            };
            assert_eq!(command(&key, &tree, &mut focus, &LIMITS), expected, "{key:?}, {focused:?}");
        }
    }
    for key in [Key::Char('X'), Key::Char('!'), Key::Char('é'), Key::Control(b'z'), Key::Alt('X')] {
        assert_eq!(command(&key, &tree, &mut Focus::default(), &LIMITS), Command::Nothing, "{key:?}");
    }
}
#[test]
fn page_aliases_move_the_body_instead_of_pressing_shortcuts() {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    for modifier in [Modifier::Primary, Modifier::Alt] {
        b.open(Role::Button);
        b.bind(binding());
        b.shortcut(Shortcut { key: b'v', modifier });
        b.close();
    }
    b.close();
    let tree = shown(b);
    for (key, scroll) in [(Key::Alt('v'), 3), (Key::Control(b'v'), 21)] {
        let mut focus = Focus { scroll: 12, rows: 10, ..Focus::default() };
        assert_eq!(command(&key, &tree, &mut focus, &LIMITS), Command::Moved, "{key:?}");
        assert_eq!(focus.scroll, scroll);
    }
}

#[test]
fn other_window_pages_leave_the_body_and_focus_alone() {
    let tree = single(Role::TextField, true, false);
    for node in [None, focus(&tree, 1).node] {
        let initial = Focus { node, caret: 3, scroll: 12, rows: 24, follow: true, ..Focus::default() };
        assert_eq!(alias(&Key::ControlAlt(b'v'), &tree, &initial), Some(Key::AltPageDown));
        for (key, rows, from, to) in [
            (Key::AltPageDown, 10, 0, 9),
            (Key::ControlAlt(b'v'), 10, 0, 9),
            (Key::AltPageUp, 10, 12, 3),
            (Key::AltPageUp, 10, 3, 0),
            (Key::AltPageUp, 10, 0, 0),
            (Key::AltPageDown, 10, u32::MAX, u32::MAX),
            (Key::AltPageDown, 1, 0, 1),
            (Key::AltPageUp, 1, 1, 0),
            (Key::AltPageDown, 0, 0, 0),
            (Key::ControlAlt(b'v'), 0, 0, 0),
            (Key::AltPageUp, 0, 9, 9),
            (Key::ControlAlt(b'c'), 10, 0, 0),
        ] {
            let mut focus = Focus { side_rows: rows, side_scroll: from, ..initial };
            let wanted = if to == from { Command::Nothing } else { Command::Moved };
            assert_eq!(command(&key, &tree, &mut focus, &LIMITS), wanted, "{key:?}, rows {rows}, from {from}");
            assert_eq!(
                focus,
                Focus { side_rows: rows, side_scroll: to, ..initial },
                "{key:?}, rows {rows}, from {from}"
            );
        }
    }
}

const EMACS_VALUE: &[u8] = b"abc";
const EMACS_END: u32 = 3; // The fixture value is three ASCII bytes.

fn emacs_shortcuts() -> Tree {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    for (key, name) in [(b'p', b"p"), (b'n', b"n"), (b'a', b"a"), (b'e', b"e")] {
        b.open(Role::Button);
        b.name(name);
        b.bind(binding());
        b.shortcut(Shortcut { key, modifier: Modifier::Primary });
        b.close();
    }
    for (role, name) in [(Role::TextField, b"Field".as_slice()), (Role::TextArea, b"Area")] {
        b.open(role);
        b.name(name);
        b.value(EMACS_VALUE, 0);
        b.bind(binding());
        b.close();
    }
    b.close();
    shown(b)
}

#[test]
fn control_a_and_e_move_the_caret_instead_of_pressing() {
    let tree = emacs_shortcuts();
    for name in [b"Field".as_slice(), b"Area"] {
        let node = Some(named(&tree, name));
        for (letter, start, end) in [(b'a', EMACS_END, 0), (b'e', 0, EMACS_END)] {
            let mut focus = Focus { node, caret: start, ..Focus::default() };
            let got = command(&Key::Control(letter), &tree, &mut focus, &LIMITS);
            assert_eq!((got, focus), (Command::Moved, Focus { node, caret: end, ..Focus::default() }));
        }
    }
}

#[test]
fn control_a_and_e_remain_shortcuts_outside_text_fields() {
    let tree = emacs_shortcuts();
    for (letter, target) in [(b'a', b"a"), (b'e', b"e")] {
        let wanted = Command::Act { node: named(&tree, target), act: Act::Press };
        for node in [None, Some(named(&tree, b"n"))] {
            let mut focus = Focus { node, ..Focus::default() };
            assert_eq!(command(&Key::Control(letter), &tree, &mut focus, &LIMITS), wanted);
        }
    }
}

#[test]
fn control_p_and_n_move_focus_instead_of_pressing() {
    let tree = emacs_shortcuts();
    let start = Some(named(&tree, b"a"));
    for (letter, target) in [(b'p', b"n"), (b'n', b"e")] {
        let mut focus = Focus { node: start, ..Focus::default() };
        let got = command(&Key::Control(letter), &tree, &mut focus, &LIMITS);
        assert_eq!((got, focus.node), (Command::Moved, Some(named(&tree, target))));
    }
}

#[test]
fn alias_gives_navigation_keys_for_the_current_focus() {
    let tree = emacs_shortcuts();
    for (key, in_text, elsewhere) in [
        (Key::Control(b'p'), Some(Key::Up), Some(Key::Up)),
        (Key::Control(b'n'), Some(Key::Down), Some(Key::Down)),
        (Key::Control(b'v'), Some(Key::PageDown), Some(Key::PageDown)),
        (Key::Alt('v'), Some(Key::PageUp), Some(Key::PageUp)),
        (Key::Control(b'a'), Some(Key::Home), None),
        (Key::Control(b'e'), Some(Key::End), None),
        (Key::Control(b'c'), None, None),
        (Key::Control(b'x'), None, None),
        (Key::Char('p'), None, None),
        (Key::Alt('n'), None, None),
        (Key::Up, None, None),
    ] {
        for (node, wanted) in [
            (Some(named(&tree, b"Field")), &in_text),
            (Some(named(&tree, b"Area")), &in_text),
            (Some(named(&tree, b"a")), &elsewhere),
            (None, &elsewhere),
        ] {
            let focus = Focus { node, ..Focus::default() };
            assert_eq!(&alias(&key, &tree, &focus), wanted, "{key:?}, focus {node:?}");
        }
    }
}

fn cancel(b: &mut Builder, disabled: bool) {
    b.open(Role::Button);
    b.bind(binding());
    b.shortcut(Shortcut::ESCAPE);
    if disabled {
        b.state(State::Disabled);
    }
    b.close();
}
fn scopes(dialog: bool, inner_cancel: bool) -> Tree {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    b.open(Role::Form);
    cancel(&mut b, false);
    b.open(Role::Form);
    control(&mut b, Role::TextField, false, false);
    if inner_cancel {
        cancel(&mut b, false);
    }
    b.close();
    b.close();
    if dialog {
        b.open(Role::Dialog);
        cancel(&mut b, true);
        cancel(&mut b, false);
        b.close();
    }
    b.close();
    shown(b)
}
#[test]
fn escape_uses_dialog_then_innermost_form_without_falling_back() {
    for (dialog, inner, focused, target) in [
        (false, true, Some(4), Some(5)),
        (false, false, Some(4), None),
        (false, true, Some(2), Some(2)),
        (false, true, Some(0), None),
        (true, true, Some(4), Some(8)),
        (true, true, None, Some(8)),
    ] {
        let tree = scopes(dialog, inner);
        let mut focus = match focused {
            Some(at) => focus(&tree, at),
            None => Focus::default(),
        };
        let expected = match target {
            Some(at) => Command::Act { node: tree.get(at).expect("cancel button").id, act: Act::Press },
            None => Command::Nothing,
        };
        assert_eq!(
            command(&Key::Escape, &tree, &mut focus, &LIMITS),
            expected,
            "dialog {dialog}, inner {inner}, focus {focused:?}"
        );
    }
}
#[test]
fn disabled_and_noninteractive_focus_never_emit_acts() {
    for role in [Role::Button, Role::TextField, Role::TextArea, Role::Check, Role::Choice, Role::Option] {
        let tree = single(role, true, true);
        for key in [
            Key::Enter,
            Key::Char(' '),
            Key::Char('x'),
            Key::Paste(bytes::copy_of(b"x")),
            Key::Backspace,
            Key::Delete,
            Key::Left,
            Key::Right,
            Key::Home,
            Key::End,
        ] {
            assert_eq!(command(&key, &tree, &mut focus(&tree, 1), &LIMITS), Command::Nothing, "{role:?}, {key:?}");
        }
    }
    let tree = focus_tree();
    for at in [0, 3, 5] {
        for key in [
            Key::Enter,
            Key::Char(' '),
            Key::Paste(bytes::copy_of(b"x")),
            Key::Backspace,
            Key::Delete,
            Key::Left,
            Key::Right,
            Key::Home,
            Key::End,
        ] {
            assert_eq!(command(&key, &tree, &mut focus(&tree, at), &LIMITS), Command::Nothing, "{at}, {key:?}");
        }
    }
    let empty = Tree::new(0);
    for key in [
        Key::Tab,
        Key::BackTab,
        Key::Enter,
        Key::Char(' '),
        Key::Paste(bytes::copy_of(b"x")),
        Key::Backspace,
        Key::Left,
        Key::Escape,
    ] {
        assert_eq!(command(&key, &empty, &mut Focus::default(), &LIMITS), Command::Nothing, "{key:?}");
    }
}

fn options(role: Role, text: &[u8], disabled: bool) -> Tree {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    b.open(Role::Form);
    b.open(role);
    b.name(b"Field");
    b.value(text, 0);
    b.bind(binding());
    b.state(State::SubmitsOnEnter);
    b.close();
    b.open(Role::Menu);
    b.state(State::Options);
    for (name, disabled) in [(b"/model".as_slice(), disabled), (b"/new", true), (b"/help", disabled)] {
        b.open(Role::MenuItem);
        b.name(name);
        b.bind(binding());
        if disabled {
            b.state(State::Disabled);
        }
        b.close();
    }
    b.close();
    cancel(&mut b, false);
    b.close();
    b.close();
    shown(b)
}

#[test]
fn control_p_and_n_wrap_through_enabled_options() {
    let tree = options(Role::TextField, b"/", false);
    let node = Some(named(&tree, b"Field"));
    let first = named(&tree, b"/model");
    let last = named(&tree, b"/help");
    for (letter, start, end) in [(b'p', last, first), (b'n', first, last)] {
        let mut focus = Focus { node, active: Some(start), ..Focus::default() };
        let key = Key::Control(letter);
        assert_eq!(command(&key, &tree, &mut focus, &LIMITS), Command::Moved);
        assert_eq!((focus.node, focus.active), (node, Some(end)));
        assert_eq!(command(&key, &tree, &mut focus, &LIMITS), Command::Moved);
        assert_eq!((focus.node, focus.active), (node, Some(start)));
        assert_eq!(command(&Key::Enter, &tree, &mut focus, &LIMITS), Command::Act { node: start, act: Act::Press });
    }
}

#[test]
fn arrows_leave_a_single_option_active() {
    let tree = options_scopes();
    let field = named(&tree, b"Nearest");
    let item = named(&tree, b"Nearest item");
    for key in [Key::Up, Key::Down] {
        let mut focus = Focus { node: Some(field), active: Some(item), ..Focus::default() };
        assert_eq!(command(&key, &tree, &mut focus, &LIMITS), Command::Nothing);
        assert_eq!((focus.node, focus.active), (Some(field), Some(item)));
    }
}

#[test]
#[expect(clippy::disallowed_types, reason = "the diagnostic reports every options key row")]
#[expect(clippy::disallowed_macros, reason = "failed options rows share one diagnostic")]
#[expect(clippy::use_debug, reason = "failed rows report the key, command and focus")]
fn fields_options_move_press_complete_and_keep_escape() {
    use core::fmt::Write;
    let mut failures = String::new();
    for role in [Role::TextField, Role::TextArea] {
        let tree = options(role, b"/", false);
        let field = tree.get(2).expect("field").id;
        let first = tree.get(4).expect("first item").id;
        let last = tree.get(6).expect("last item").id;
        let cancel = tree.get(7).expect("cancel").id;
        for (key, active, wanted, next, caret) in [
            (Key::Down, first, Command::Moved, last, 1),
            (Key::Down, last, Command::Moved, first, 1),
            (Key::Up, last, Command::Moved, first, 1),
            (Key::Up, first, Command::Moved, last, 1),
            (Key::Enter, last, Command::Act { node: last, act: Act::Press }, last, 1),
            (Key::Tab, last, input(b"/help", field), last, 5),
            (Key::Escape, last, Command::Act { node: cancel, act: Act::Press }, last, 1),
        ] {
            let mut focus = Focus { node: Some(field), caret: 1, active: Some(active), ..Focus::default() };
            let got = command(&key, &tree, &mut focus, &LIMITS);
            if got != wanted || (focus.node, focus.active, focus.caret) != (Some(field), Some(next), caret) {
                writeln!(failures, "{role:?} {key:?} active {active:?}: {got:?} {focus:?}").expect("diagnostic");
            }
        }
        // Field's five name bytes plus /help's five bytes take ten bytes.
        for (bound, wanted, caret) in [(10, input(b"/help", field), 5), (9, Command::Nothing, 1)] {
            let mut focus = Focus { node: Some(field), caret: 1, active: Some(last), ..Focus::default() };
            let limits = Limits { text_per_node: bound, ..LIMITS };
            let got = command(&Key::Tab, &tree, &mut focus, &limits);
            if got != wanted || focus.caret != caret || focus.node != Some(field) {
                writeln!(failures, "{role:?} completion bound {bound}: {got:?} {focus:?}").expect("diagnostic");
            }
        }
        let tree = options(role, b"different", false);
        let mut focus = Focus {
            node: Some(tree.get(2).expect("field").id),
            active: Some(tree.get(6).expect("item").id),
            ..Focus::default()
        };
        if command(&Key::Tab, &tree, &mut focus, &LIMITS) != Command::Moved
            || focus.node != Some(tree.get(4).expect("first item").id)
            || focus.active.is_some()
        {
            writeln!(failures, "{role:?} unmatched Tab: {focus:?}").expect("diagnostic");
        }
        let tree = options(role, b"/", true);
        let field = tree.get(2).expect("field").id;
        let cancel = tree.get(7).expect("cancel").id;
        for (key, wanted, next) in [
            (Key::Down, Command::Moved, cancel),
            (Key::Up, Command::Moved, cancel),
            (Key::Tab, Command::Moved, cancel),
            (Key::Enter, Command::Act { node: field, act: Act::Submit }, field),
            (Key::Escape, Command::Act { node: cancel, act: Act::Press }, field),
        ] {
            let mut focus = Focus { node: Some(field), ..Focus::default() };
            let got = command(&key, &tree, &mut focus, &LIMITS);
            if got != wanted || focus.node != Some(next) || focus.active.is_some() {
                writeln!(failures, "{role:?} all disabled {key:?}: {got:?} {focus:?}").expect("diagnostic");
            }
        }
    }
    let tree = options_scopes();
    for (field, target) in
        [(b"Outer".as_slice(), b"Outer item".as_slice()), (b"Inner", b"Inner item"), (b"Nearest", b"Nearest item")]
    {
        let field = named(&tree, field);
        let target = named(&tree, target);
        let mut focus = Focus { node: Some(field), ..Focus::default() };
        let got = command(&Key::Enter, &tree, &mut focus, &LIMITS);
        if got != (Command::Act { node: target, act: Act::Press }) || focus.node != Some(field) {
            writeln!(failures, "scoped field {field:?}: {got:?} {focus:?}").expect("diagnostic");
        }
    }
    assert!(failures.is_empty(), "{failures}");
}

fn named(tree: &Tree, name: &[u8]) -> NodeId {
    for node in tree.nodes() {
        if node.name.as_deref() == Some(name) {
            return node.id;
        }
    }
    unreachable!("named fixture node exists")
}

fn options_scopes() -> Tree {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    b.open(Role::Form);
    scoped_field(&mut b, b"Outer");
    b.open(Role::Form);
    scoped_field(&mut b, b"Inner");
    scoped_menu(&mut b, b"Inner item");
    b.close();
    // The closed inner form's field does not belong to this menu.
    scoped_menu(&mut b, b"Outer item");
    scoped_field(&mut b, b"Nearest");
    scoped_menu(&mut b, b"Nearest item");
    b.close();
    b.close();
    shown(b)
}
fn scoped_field(b: &mut Builder, name: &[u8]) {
    b.open(Role::TextField);
    b.name(name);
    b.bind(binding());
    b.close();
}
fn scoped_menu(b: &mut Builder, name: &[u8]) {
    b.open(Role::Menu);
    b.state(State::Options);
    b.open(Role::MenuItem);
    b.name(name);
    b.bind(binding());
    b.close();
    b.close();
}

fn editing_field(builder: &mut Builder, role: Role, text: &[u8], secret: bool) {
    builder.open(role);
    builder.bind(binding());
    builder.value(text, 0);
    if secret {
        builder.entry(EntryKind::Secret);
    }
    builder.close();
}

fn editing_tree(role: Role, text: &[u8], secret: bool) -> Tree {
    let mut builder = Builder::new(&LIMITS);
    builder.open(Role::Page);
    editing_field(&mut builder, role, text, secret);
    builder.close();
    shown(builder)
}

#[test]
fn shell_edits_at_the_edges_and_inside_each_line() {
    // Caret, adjacent characters, adjacent word edges, shell word's start,
    // and current line's edges (Ctrl-K includes the break when at it).
    let field = [(0, (0, 1), (0, 3), 0, (0, 11)), (5, (4, 6), (4, 7), 4, (0, 11)), (11, (10, 11), (8, 11), 8, (0, 11))];
    let area = [
        (0, (0, 1), (0, 3), 0, (0, 3)),
        (1, (0, 2), (0, 3), 0, (0, 3)),
        (3, (2, 4), (0, 7), 0, (0, 4)),
        (4, (3, 5), (0, 7), 0, (4, 7)),
        (5, (4, 6), (4, 7), 4, (4, 7)),
        (7, (6, 8), (4, 11), 4, (4, 8)),
        (8, (7, 9), (4, 11), 4, (8, 11)),
        (9, (8, 10), (8, 11), 8, (8, 11)),
        (11, (10, 11), (8, 11), 8, (8, 11)),
    ];
    for (role, text, rows) in [
        (Role::TextField, b"foo bar baz".as_slice(), field.as_slice()),
        (Role::TextArea, b"one\ntwo\nsix", area.as_slice()),
    ] {
        let tree = editing_tree(role, text, false);
        let node = tree.get(1).expect("field").id;
        for &(at, (left, right), (before, after), shell, (line_start, line_end)) in rows {
            for (key, to) in [
                (Key::Control(b'b'), left),
                (Key::Control(b'f'), right),
                (Key::ControlLeft, before),
                (Key::AltLeft, before),
                (Key::Alt('b'), before),
                (Key::ControlRight, after),
                (Key::AltRight, after),
                (Key::Alt('f'), after),
            ] {
                let expected = if at == to { Command::Nothing } else { Command::Moved };
                edit_case(&tree, &key, at, (expected, to, b"held"));
            }
            for (key, start, end, keep) in [
                (Key::AltBackspace, before, at, true),
                (Key::Alt('d'), at, after, true),
                (Key::Control(b'w'), shell, at, true),
                (Key::Control(b'k'), at, line_end, true),
                (Key::Control(b'u'), line_start, at, true),
                (Key::Control(b'd'), at, right, false),
            ] {
                let (expected, deleted) = if start == end {
                    (Command::Nothing, b"held".as_slice())
                } else {
                    let value = bytes::concat(&[&text[..start], &text[end..]]);
                    (input(&value, node), if keep { &text[start..end] } else { b"held" })
                };
                edit_case(&tree, &key, at, (expected, start, deleted));
            }
            let new = bytes::concat(&[&text[..at], b"held", &text[at..]]);
            edit_case(&tree, &Key::Control(b'y'), at, (input(&new, node), at + 4, b"held"));
        }
    }
}

fn edit_case(tree: &Tree, key: &Key, at: usize, (expected, to, cut): (Command, usize, &[u8])) {
    let mut focus = focus(tree, 1);
    focus.caret = u32::try_from(at).expect("short fixture");
    let mut deleted = bytes::copy_of(b"held");
    assert_eq!(crate::command(key, tree, &mut focus, &mut deleted, &LIMITS), expected, "{key:?} at {at}");
    assert_eq!(focus.caret, u32::try_from(to).expect("short fixture"), "{key:?} at {at}");
    assert_eq!(deleted.as_ref(), cut, "{key:?} at {at}");
}

#[test]
fn shell_words_follow_unicode_and_keep_secret_word_edges_hidden() {
    for (text, at, left, right) in [
        (b"foo, bar".as_slice(), 0, 0, 3),
        (b"foo, bar", 3, 0, 8),
        (b"foo, bar", 5, 0, 8),
        (b"foo, bar", 8, 5, 8),
        ("naïve café".as_bytes(), 1, 0, 6),
        ("naïve café".as_bytes(), 5, 0, 6),
        ("naïve café".as_bytes(), 10, 7, 12),
        (b"one\x80two", 3, 0, 7),
        (b"one\x80two", 7, 4, 7),
        (b"  ?! ", 3, 0, 5),
    ] {
        let tree = editing_tree(Role::TextField, text, false);
        for (key, to) in [(Key::ControlLeft, left), (Key::ControlRight, right)] {
            let expected = if to == at { Command::Nothing } else { Command::Moved };
            edit_case(&tree, &key, at, (expected, to, b"held"));
        }
    }
    let tree = editing_tree(Role::TextField, b"foo bar baz", false);
    let node = tree.get(1).expect("field").id;
    edit_case(&tree, &Key::Control(b'w'), 7, (input(b"foo  baz", node), 4, b"bar"));
    edit_case(&tree, &Key::Alt('d'), 3, (input(b"foo baz", node), 3, b" bar"));
    let tree = editing_tree(Role::TextField, b"ok /a-b\t ", false);
    let node = tree.get(1).expect("field").id;
    edit_case(&tree, &Key::Control(b'w'), 9, (input(b"ok ", node), 3, b"/a-b\t "));
    let tree = editing_tree(Role::TextField, b"foo bar baz", true);
    let node = tree.get(1).expect("secret field").id;
    edit_case(&tree, &Key::ControlLeft, 5, (Command::Moved, 0, b"held"));
    edit_case(&tree, &Key::ControlRight, 5, (Command::Moved, 11, b"held"));
    edit_case(&tree, &Key::Control(b'w'), 5, (input(b"ar baz", node), 0, b"foo b"));
}

struct Editor {
    text: Box<[u8]>,
    role: Role,
    caret: u32,
    deleted: Box<[u8]>,
}

impl Editor {
    fn new(role: Role, text: &[u8], caret: u32) -> Self {
        Self { text: bytes::copy_of(text), role, caret, deleted: Box::default() }
    }

    fn key(&mut self, key: Key, limits: &Limits, expected: &[u8], at: u32, deleted: &[u8]) {
        let tree = editing_tree(self.role, &self.text, false);
        let mut focus = focus(&tree, 1);
        focus.caret = self.caret;
        let command = crate::command(&key, &tree, &mut focus, &mut self.deleted, limits);
        if expected == self.text.as_ref() {
            assert_eq!(command, if at == self.caret { Command::Nothing } else { Command::Moved }, "{key:?}");
        } else {
            assert_eq!(command, input(expected, focus.node.expect("field")), "{key:?}");
            self.text = bytes::copy_of(expected);
        }
        assert_eq!(focus.caret, at, "{key:?}");
        assert_eq!(self.deleted.as_ref(), deleted, "{key:?}");
        self.caret = focus.caret;
    }
}

#[test]
fn shell_yank_repeats_only_the_last_successful_kill() {
    for (key, value, at, cut, end) in [
        (Key::AltBackspace, b"foo ar baz".as_slice(), 4, b"b".as_slice(), 5),
        (Key::Alt('d'), b"foo b baz", 5, b"ar", 7),
        (Key::Control(b'w'), b"foo ar baz", 4, b"b", 5),
        (Key::Control(b'k'), b"foo b", 5, b"ar baz", 11),
        (Key::Control(b'u'), b"ar baz", 0, b"foo b", 5),
    ] {
        let mut editor = Editor::new(Role::TextField, b"foo bar baz", 5);
        editor.key(Key::Control(b'y'), &LIMITS, b"foo bar baz", 5, b"");
        editor.key(key, &LIMITS, value, at, cut);
        editor.key(Key::Control(b'y'), &LIMITS, b"foo bar baz", end, cut);
    }
    for key in [Key::Backspace, Key::Delete, Key::Control(b'd')] {
        let mut editor = Editor::new(Role::TextField, b"foo bar", 3);
        editor.key(Key::Control(b'k'), &LIMITS, b"foo", 3, b" bar");
        editor.key(Key::Char('x'), &LIMITS, b"foox", 4, b" bar");
        if key != Key::Backspace {
            editor.key(Key::Left, &LIMITS, b"foox", 3, b" bar");
        }
        editor.key(key, &LIMITS, b"foo", 3, b" bar");
        editor.key(Key::Control(b'y'), &LIMITS, b"foo bar", 7, b" bar");
    }
    let mut editor = Editor::new(Role::TextField, b"foo bar", 3);
    editor.key(Key::Control(b'k'), &LIMITS, b"foo", 3, b" bar");
    editor.key(Key::Control(b'u'), &LIMITS, b"", 0, b"foo");
    editor.key(Key::Control(b'y'), &LIMITS, b"foo", 3, b"foo");
    editor.key(Key::Control(b'y'), &LIMITS, b"foofoo", 6, b"foo");
    editor.key(Key::Control(b'y'), &Limits { text_per_node: 8, ..LIMITS }, b"foofoo", 6, b"foo");

    let mut editor = Editor::new(Role::TextArea, b"one\ntwo", 1);
    editor.key(Key::Control(b'k'), &LIMITS, b"o\ntwo", 1, b"ne");
    editor.key(Key::Control(b'k'), &LIMITS, b"otwo", 1, b"\n");
    editor.key(Key::Control(b'y'), &LIMITS, b"o\ntwo", 2, b"\n");
    let mut editor = Editor::new(Role::TextArea, b"one\ntwo", 6);
    editor.key(Key::Control(b'u'), &LIMITS, b"one\no", 4, b"tw");
    editor.key(Key::Control(b'u'), &LIMITS, b"one\no", 4, b"tw");
    editor.key(Key::Control(b'y'), &LIMITS, b"one\ntwo", 6, b"tw");

    let mut editor = Editor::new(Role::TextArea, b"first\n  ", 8);
    editor.key(Key::Control(b'w'), &LIMITS, b"", 0, b"first\n  ");
    editor.role = Role::TextField;
    editor.key(Key::Control(b'y'), &LIMITS, b"first   ", 8, b"first\n  ");
}

#[test]
fn shell_aliases_and_edits_take_precedence_only_in_a_field() {
    let letters = [
        (Key::Control(b'a'), Some(Key::Home), b'a', Modifier::Primary),
        (Key::Control(b'e'), Some(Key::End), b'e', Modifier::Primary),
        (Key::Control(b'b'), Some(Key::Left), b'b', Modifier::Primary),
        (Key::Control(b'f'), Some(Key::Right), b'f', Modifier::Primary),
        (Key::Control(b'd'), Some(Key::Delete), b'd', Modifier::Primary),
        (Key::Control(b'w'), None, b'w', Modifier::Primary),
        (Key::Control(b'k'), None, b'k', Modifier::Primary),
        (Key::Control(b'u'), None, b'u', Modifier::Primary),
        (Key::Control(b'y'), None, b'y', Modifier::Primary),
        (Key::Alt('b'), Some(Key::ControlLeft), b'b', Modifier::Alt),
        (Key::Alt('f'), Some(Key::ControlRight), b'f', Modifier::Alt),
        (Key::Alt('d'), None, b'd', Modifier::Alt),
    ];
    for role in [Role::TextField, Role::TextArea] {
        for (key, aliased, letter, modifier) in &letters {
            let mut builder = Builder::new(&LIMITS);
            builder.open(Role::Page);
            editing_field(&mut builder, role, b"foo bar baz", false);
            builder.open(Role::Button);
            builder.bind(binding());
            builder.shortcut(Shortcut { key: *letter, modifier: *modifier });
            builder.close();
            builder.close();
            let tree = shown(builder);
            let button = tree.get(2).expect("shortcut's button").id;
            let mut field = focus(&tree, 1);
            assert_eq!(&alias(key, &tree, &field), aliased, "{key:?}, {role:?}");
            let got = command(key, &tree, &mut field, &LIMITS);
            if let Some(key) = aliased {
                assert_eq!(got, command(key, &tree, &mut focus(&tree, 1), &LIMITS), "{key:?}, {role:?}");
            }
            let press = Command::Act { node: button, act: Act::Press };
            assert_ne!(got, press, "{key:?}, {role:?}");
            for mut outside in [Focus::default(), focus(&tree, 2)] {
                assert_eq!(alias(key, &tree, &outside), None, "{key:?}");
                assert_eq!(command(key, &tree, &mut outside, &LIMITS), press, "{key:?}");
            }
        }
    }
    let mut builder = Builder::new(&LIMITS);
    builder.open(Role::Page);
    editing_field(&mut builder, Role::TextField, b"foo bar", false);
    control(&mut builder, Role::Button, false, false);
    builder.close();
    let tree = shown(builder);
    for (key, aliased) in [
        (Key::AltBackspace, None),
        (Key::ControlLeft, None),
        (Key::ControlRight, None),
        (Key::AltLeft, Some(Key::ControlLeft)),
        (Key::AltRight, Some(Key::ControlRight)),
    ] {
        assert_eq!(alias(&key, &tree, &focus(&tree, 1)), aliased);
        for mut outside in [Focus::default(), focus(&tree, 2)] {
            assert_eq!(alias(&key, &tree, &outside), None);
            assert_eq!(command(&key, &tree, &mut outside, &LIMITS), Command::Nothing);
        }
    }
    for focus in [Focus::default(), focus(&tree, 1), focus(&tree, 2)] {
        assert_eq!(alias(&Key::Control(b'p'), &tree, &focus), Some(Key::Up));
        assert_eq!(alias(&Key::Control(b'n'), &tree, &focus), Some(Key::Down));
    }
}
