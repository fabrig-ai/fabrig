//! Keys as acts and focus moves (skein/docs/design/ui/keys.md, 2).
use crate::Key;
use alloc::boxed::Box;
use skein_lib::{List, bytes, usize_of};
use skein_ui::{Act, EntryKind, Limits, Modifier, Node, NodeId, Role, Shortcut, State, Tree};
use skein_ui_screen::{Focus, options};

#[derive(PartialEq, Eq, Debug)]
pub enum Command {
    Act { node: NodeId, act: Act },
    Moved,
    Close,
    Nothing,
}

// The binding contract requires Clone; Act owns bytes and has no Clone impl.
// Keep that implementation here without changing skein-ui's public surface.
impl Clone for Command {
    fn clone(&self) -> Self {
        match self {
            Self::Act { node, act } => {
                let act = match act {
                    Act::Press => Act::Press,
                    Act::Input { value } => Act::Input { value: bytes::copy_of(value) },
                    Act::Submit => Act::Submit,
                    Act::Toggle => Act::Toggle,
                    Act::Drawing { data } => Act::Drawing { data: bytes::copy_of(data) },
                    Act::Near { edge } => Act::Near { edge: *edge },
                };
                Self::Act { node: *node, act }
            }
            Self::Moved => Self::Moved,
            Self::Close => Self::Close,
            Self::Nothing => Self::Nothing,
        }
    }
}

/// The key an editing alias stands for in the current focus.
#[must_use]
pub fn alias(key: &Key, tree: &Tree, focus: &Focus) -> Option<Key> {
    let alias = match key {
        Key::Control(b'p') => return Some(Key::Up),
        Key::Control(b'n') => return Some(Key::Down),
        Key::Control(b'v') => return Some(Key::PageDown),
        Key::Alt('v') => return Some(Key::PageUp),
        Key::ControlAlt(b'v') => return Some(Key::AltPageDown),
        Key::Control(b'a') => Key::Home,
        Key::Control(b'e') => Key::End,
        Key::Control(b'b') => Key::Left,
        Key::Control(b'f') => Key::Right,
        Key::Control(b'd') => Key::Delete,
        Key::Alt('b') | Key::AltLeft => Key::ControlLeft,
        Key::Alt('f') | Key::AltRight => Key::ControlRight,
        Key::Char(_)
        | Key::Paste(_)
        | Key::PasteTooLong
        | Key::ControlUnderscore
        | Key::Enter
        | Key::Tab
        | Key::BackTab
        | Key::Backspace
        | Key::AltBackspace
        | Key::Delete
        | Key::Up
        | Key::Down
        | Key::Left
        | Key::Right
        | Key::ControlLeft
        | Key::ControlRight
        | Key::Home
        | Key::End
        | Key::PageUp
        | Key::PageDown
        | Key::AltPageUp
        | Key::AltPageDown
        | Key::Escape
        | Key::Control(_)
        | Key::ControlAlt(_)
        | Key::Alt(_) => return None,
    };
    focused_field(tree, focus.node)?;
    Some(alias)
}

fn focused_field(tree: &Tree, id: Option<NodeId>) -> Option<&Node> {
    let node = tree.find(id?)?;
    node.role.is_text_field().then_some(node)
}

#[must_use]
pub fn command(key: &Key, tree: &Tree, focus: &mut Focus, deleted: &mut Box<[u8]>, limits: &Limits) -> Command {
    if *key == Key::PasteTooLong || *key == Key::ControlUnderscore {
        return Command::Nothing;
    }
    let aliased = alias(key, tree, focus);
    let key = aliased.as_ref().unwrap_or(key);
    if *key == Key::AltPageUp || *key == Key::AltPageDown {
        if focus.side_rows == 0 {
            return Command::Nothing;
        }
        return page(&mut focus.side_scroll, focus.side_rows, *key == Key::AltPageDown);
    }
    let node = match focus.node {
        Some(id) => tree.find(id),
        None => None,
    };
    if let Some(command) = option_command(key, tree, focus, limits) {
        return command;
    }
    match key {
        Key::Control(b'c') => Command::Close,
        Key::Tab | Key::Down => move_focus(tree, focus, true),
        Key::BackTab | Key::Up => move_focus(tree, focus, false),
        Key::PageUp => {
            let followed = focus.follow;
            focus.follow = false;
            let moved = page(&mut focus.scroll, focus.rows, false);
            if followed { Command::Moved } else { moved }
        }
        Key::PageDown => page(&mut focus.scroll, focus.rows, true),
        Key::Escape => escape(tree, focus.node),
        Key::Control(letter) => control(*letter, tree, focus, deleted, limits),
        Key::Alt(letter) => {
            if *letter == 'd'
                && let Some(node) = focused_field(tree, focus.node)
            {
                delete(tree, node, focus, Delete::WordAfter, Some(deleted), limits)
            } else {
                shortcut(tree, *letter, Modifier::Alt)
            }
        }
        Key::Enter => {
            let Some(node) = node else { return Command::Nothing };
            let act = if node.role.is_text_field() {
                Act::Submit
            } else if node.role.is_toggle() {
                Act::Toggle
            } else {
                Act::Press
            };
            act_on(tree, node, act)
        }
        Key::Char(ch) => {
            if let Some(node) = node {
                if node.role.is_text_field() {
                    let mut buffer = [0; 4];
                    return insert(tree, node, focus, ch.encode_utf8(&mut buffer).as_bytes(), limits);
                }
                if *ch == ' ' {
                    let act = if node.role.is_toggle() { Act::Toggle } else { Act::Press };
                    return act_on(tree, node, act);
                }
            }
            shortcut(tree, *ch, Modifier::Plain)
        }
        Key::Paste(text) => {
            let Some(node) = node else { return Command::Nothing };
            paste(tree, node, focus, text, limits)
        }
        Key::Backspace | Key::Delete => {
            let Some(node) = node else { return Command::Nothing };
            let kind = if *key == Key::Backspace { Delete::Before } else { Delete::After };
            delete(tree, node, focus, kind, None, limits)
        }
        Key::AltBackspace => {
            let Some(node) = node else { return Command::Nothing };
            delete(tree, node, focus, Delete::WordBefore, Some(deleted), limits)
        }
        Key::Left | Key::Right | Key::Home | Key::End | Key::ControlLeft | Key::ControlRight => {
            let Some(node) = node else { return Command::Nothing };
            caret(key, tree, node, focus)
        }
        Key::AltLeft
        | Key::AltRight
        | Key::AltPageUp
        | Key::AltPageDown
        | Key::PasteTooLong
        | Key::ControlUnderscore
        | Key::ControlAlt(_) => Command::Nothing,
    }
}

fn control(letter: u8, tree: &Tree, focus: &mut Focus, deleted: &mut Box<[u8]>, limits: &Limits) -> Command {
    if let Some(node) = focused_field(tree, focus.node) {
        let kind = match letter {
            b'w' => Delete::ShellWordBefore,
            b'k' => Delete::ToLineEnd,
            b'u' => Delete::FromLineStart,
            b'y' => return paste(tree, node, focus, deleted, limits),
            _ => return shortcut(tree, char::from(letter), Modifier::Primary),
        };
        delete(tree, node, focus, kind, Some(deleted), limits)
    } else {
        shortcut(tree, char::from(letter), Modifier::Primary)
    }
}

fn option_command(key: &Key, tree: &Tree, focus: &mut Focus, limits: &Limits) -> Option<Command> {
    let menu = options::menu(tree, focus.node);
    focus.active = match menu {
        Some(menu) => options::active(tree, menu.id, focus.active),
        None => None,
    };
    let active = tree.find(focus.active?)?;
    let menu = menu?;
    match key {
        Key::Down => Some(move_active(tree, menu, focus, true)),
        Key::Up => Some(move_active(tree, menu, focus, false)),
        Key::Enter => Some(act_on(tree, active, Act::Press)),
        Key::Tab => {
            let field = tree.find(focus.node?)?;
            let name = active.name.as_deref()?;
            if !name.starts_with(value(field)) {
                return None;
            }
            let other = usize_of(field.text_bytes()).saturating_sub(value(field).len());
            if name.len().saturating_add(other) > usize_of(limits.text_per_node) {
                return Some(Command::Nothing);
            }
            focus.caret = u32::try_from(name.len()).expect("item name fits node text bound");
            Some(Command::Act { node: field.id, act: Act::Input { value: bytes::copy_of(name) } })
        }
        Key::Char(_)
        | Key::Control(_)
        | Key::ControlAlt(_)
        | Key::Alt(_)
        | Key::Paste(_)
        | Key::PasteTooLong
        | Key::ControlUnderscore
        | Key::BackTab
        | Key::Backspace
        | Key::AltBackspace
        | Key::Delete
        | Key::Left
        | Key::Right
        | Key::ControlLeft
        | Key::ControlRight
        | Key::AltLeft
        | Key::AltRight
        | Key::Home
        | Key::End
        | Key::PageUp
        | Key::PageDown
        | Key::AltPageUp
        | Key::AltPageDown
        | Key::Escape => None,
    }
}

fn move_active(tree: &Tree, menu: &Node, focus: &mut Focus, forward: bool) -> Command {
    let mut left = 0;
    let mut first = None;
    let mut last = None;
    let mut before = None;
    let mut after = None;
    let mut seen = false;
    for node in tree.nodes() {
        if node.id == menu.id {
            left = menu.size.saturating_sub(1);
            continue;
        }
        if left == 0 {
            continue;
        }
        left = left.saturating_sub(1);
        if node.role != Role::MenuItem || tree.disabled(node.id) {
            continue;
        }
        if first.is_none() {
            first = Some(node.id);
        }
        last = Some(node.id);
        if Some(node.id) == focus.active {
            seen = true;
            if !forward && before.is_some() {
                break;
            }
        } else if !seen {
            before = Some(node.id);
        } else if forward {
            after = Some(node.id);
            break;
        }
    }
    let next = if forward { after.or(first) } else { before.or(last) };
    if let Some(next) = next
        && Some(next) != focus.active
    {
        focus.active = Some(next);
        Command::Moved
    } else {
        Command::Nothing
    }
}

fn available(tree: &Tree, node: &Node) -> bool {
    tree.bound(node.id).is_some() && !tree.disabled(node.id)
}
fn actionable(node: &Node) -> bool {
    node.role.is_text_field() || node.role.is_toggle() || skein_ui::takes(node.role, false, &Act::Press)
}
fn act_on(tree: &Tree, node: &Node, act: Act) -> Command {
    if available(tree, node)
        && skein_ui::takes(node.role, node.states.as_slice().contains(&State::SubmitsOnEnter), &act)
    {
        Command::Act { node: node.id, act }
    } else {
        Command::Nothing
    }
}
fn move_focus(tree: &Tree, focus: &mut Focus, forward: bool) -> Command {
    let mut first = None;
    let mut last = None;
    let mut before = None;
    let mut after = None;
    let mut seen = false;
    for node in tree.nodes() {
        if actionable(node) && available(tree, node) {
            if first.is_none() {
                first = Some(node);
            }
            last = Some(node);
            if seen && after.is_none() {
                after = Some(node);
            }
            if Some(node.id) == focus.node {
                seen = true;
            } else if !seen {
                before = Some(node);
            }
        }
    }
    let next = if forward {
        after.or(first)
    } else if seen {
        before.or(last)
    } else {
        last
    };
    let Some(next) = next else { return Command::Nothing };
    let caret = u32::try_from(value(next).len()).expect("node value fits u32");
    if focus.node == Some(next.id) && focus.caret == caret {
        return Command::Nothing;
    }
    focus.active = None;
    focus.node = Some(next.id);
    focus.caret = caret;
    Command::Moved
}
fn page(scroll: &mut u32, rows: u16, down: bool) -> Command {
    let page = u32::from(rows.saturating_sub(1).max(1));
    let to = if down { scroll.saturating_add(page) } else { scroll.saturating_sub(page) };
    if *scroll == to {
        return Command::Nothing;
    }
    *scroll = to;
    Command::Moved
}
fn shortcut(tree: &Tree, ch: char, modifier: Modifier) -> Command {
    let Ok(key) = u8::try_from(ch) else { return Command::Nothing };
    if !(key.is_ascii_lowercase() || key.is_ascii_digit() || key == b'\\' && modifier == Modifier::Primary) {
        return Command::Nothing;
    }
    for node in tree.nodes() {
        if node.shortcut == Some(Shortcut { key, modifier }) && available(tree, node) {
            let command = act_on(tree, node, Act::Press);
            if command != Command::Nothing {
                return command;
            }
        }
    }
    Command::Nothing
}
fn escape(tree: &Tree, focused: Option<NodeId>) -> Command {
    let mut dialog = None;
    let mut form = None;
    let mut at = None;
    for (index, node) in tree.nodes().iter().enumerate() {
        if Some(node.id) == focused {
            at = Some(index);
        }
    }
    for (index, node) in tree.nodes().iter().enumerate() {
        if node.role == Role::Dialog {
            dialog = Some((index, node));
        }
        if node.role == Role::Form
            && let Some(at) = at
        {
            let end = index.saturating_add(usize_of(node.size));
            if index <= at && at < end {
                form = Some((index, node));
            }
        }
    }
    if let Some((start, root)) = dialog.or(form) {
        let end = start.saturating_add(usize_of(root.size));
        for node in tree.nodes().get(start..end).expect("subtree is inside tree") {
            if node.shortcut == Some(Shortcut::ESCAPE) && available(tree, node) {
                let command = act_on(tree, node, Act::Press);
                if command != Command::Nothing {
                    return command;
                }
            }
        }
    }
    Command::Nothing
}
fn value(node: &Node) -> &[u8] {
    match &node.value {
        Some(value) => &value.text,
        None => b"",
    }
}
// Invalid bytes are individual separators, not continuations of a word.
#[expect(clippy::disallowed_methods, reason = "the key reader recognizes valid Unicode letters in tree bytes")]
fn character(text: &[u8], at: usize) -> Option<char> {
    let byte = *text.get(at)?;
    let width = match byte {
        0..=0x7f => return Some(char::from(byte)),
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        0x80..=0xc1 | 0xf5..=0xff => return None,
    };
    core::str::from_utf8(text.get(at..at.saturating_add(width))?).ok()?.chars().next()
}
fn offset(node: &Node, caret: u32) -> usize {
    let text = value(node);
    let at = usize_of(caret).min(text.len());
    if let Some(byte) = text.get(at)
        && byte & 0xc0 == 0x80
    {
        for start in at.saturating_sub(3)..at {
            if let Some(ch) = character(text, start)
                && start.saturating_add(ch.len_utf8()) > at
            {
                return start;
            }
        }
    }
    at
}
fn previous(text: &[u8], at: usize) -> (usize, Option<char>) {
    for start in (at.saturating_sub(4)..at).rev() {
        if let Some(ch) = character(text, start)
            && start.saturating_add(ch.len_utf8()) == at
        {
            return (start, Some(ch));
        }
    }
    (at.saturating_sub(1), None)
}
fn following(text: &[u8], at: usize) -> usize {
    let width = match character(text, at) {
        Some(ch) => ch.len_utf8(),
        None => 1,
    };
    at.saturating_add(width).min(text.len())
}
fn word_before(node: &Node, at: usize) -> usize {
    if node.entry == Some(EntryKind::Secret) {
        return 0;
    }
    let text = value(node);
    let mut start = at;
    let mut found = false;
    for _ in 0..at {
        if start == 0 {
            break;
        }
        let (before, character) = previous(text, start);
        if let Some(ch) = character
            && ch.is_alphanumeric()
        {
            found = true;
        } else if found {
            break;
        }
        start = before;
    }
    start
}
fn word_after(node: &Node, at: usize) -> usize {
    let text = value(node);
    if node.entry == Some(EntryKind::Secret) {
        return text.len();
    }
    let mut end = at;
    let mut found = false;
    for _ in at..text.len() {
        if end == text.len() {
            break;
        }
        let width = if let Some(ch) = character(text, end) {
            if ch.is_alphanumeric() {
                found = true;
            } else if found {
                break;
            }
            ch.len_utf8()
        } else if found {
            break;
        } else {
            1
        };
        end = end.saturating_add(width);
    }
    end
}
fn caret(key: &Key, tree: &Tree, node: &Node, focus: &mut Focus) -> Command {
    if !node.role.is_text_field() || !available(tree, node) {
        return Command::Nothing;
    }
    let text = value(node);
    let at = offset(node, focus.caret);
    let to = match key {
        Key::Left => previous(text, at).0,
        Key::Right => following(text, at),
        Key::ControlLeft => word_before(node, at),
        Key::ControlRight => word_after(node, at),
        Key::Home => 0,
        Key::End => text.len(),
        Key::Char(_)
        | Key::Paste(_)
        | Key::PasteTooLong
        | Key::ControlUnderscore
        | Key::Enter
        | Key::Tab
        | Key::BackTab
        | Key::Backspace
        | Key::AltBackspace
        | Key::Delete
        | Key::AltLeft
        | Key::AltRight
        | Key::Up
        | Key::Down
        | Key::PageUp
        | Key::PageDown
        | Key::AltPageUp
        | Key::AltPageDown
        | Key::Escape
        | Key::Control(_)
        | Key::ControlAlt(_)
        | Key::Alt(_) => return Command::Nothing,
    };
    let to = u32::try_from(to).expect("value length fits u32");
    if to == focus.caret {
        return Command::Nothing;
    }
    focus.caret = to;
    Command::Moved
}
#[derive(Clone, Copy)]
enum Delete {
    Before,
    After,
    WordBefore,
    WordAfter,
    ShellWordBefore,
    ToLineEnd,
    FromLineStart,
}
fn delete(
    tree: &Tree,
    node: &Node,
    focus: &mut Focus,
    kind: Delete,
    deleted: Option<&mut Box<[u8]>>,
    limits: &Limits,
) -> Command {
    if !node.role.is_text_field() || !available(tree, node) {
        return Command::Nothing;
    }
    let old = value(node);
    let at = offset(node, focus.caret);
    let (start, end) = match kind {
        Delete::Before => (previous(old, at).0, at),
        Delete::After => (at, following(old, at)),
        Delete::WordBefore => (word_before(node, at), at),
        Delete::WordAfter => (at, word_after(node, at)),
        Delete::ShellWordBefore => (shell_word_before(node, at), at),
        Delete::ToLineEnd => (at, line_end(node, at)),
        Delete::FromLineStart => (line_start(node, at), at),
    };
    let command = replace(node, focus, (start, end), b"", limits);
    if let Some(deleted) = deleted {
        match &command {
            Command::Act { .. } => *deleted = bytes::copy_of(old.get(start..end).expect("deletion lies inside value")),
            Command::Nothing | Command::Moved | Command::Close => {}
        }
    }
    command
}
fn shell_word_before(node: &Node, at: usize) -> usize {
    if node.entry == Some(EntryKind::Secret) {
        return 0;
    }
    let mut start = at;
    let mut found = false;
    for byte in value(node).get(..at).expect("caret is in value").iter().rev() {
        if *byte == b' ' || *byte == b'\t' || *byte == b'\n' {
            if found {
                break;
            }
        } else {
            found = true;
        }
        start = start.saturating_sub(1);
    }
    start
}
fn line_start(node: &Node, at: usize) -> usize {
    if node.role == Role::TextField {
        return 0;
    }
    let mut start = at;
    for byte in value(node).get(..at).expect("caret is in value").iter().rev() {
        if *byte == b'\n' {
            break;
        }
        start = start.saturating_sub(1);
    }
    start
}
fn line_end(node: &Node, at: usize) -> usize {
    let text = value(node);
    if node.role == Role::TextField {
        return text.len();
    }
    let tail = text.get(at..).expect("caret is in value");
    match bytes::find(tail, b"\n") {
        Some(0) => at.saturating_add(1),
        Some(before) => at.saturating_add(before),
        None => text.len(),
    }
}
fn paste(tree: &Tree, node: &Node, focus: &mut Focus, text: &[u8], limits: &Limits) -> Command {
    if node.role == Role::TextField && !text.is_empty() {
        insert(tree, node, focus, &field_paste(text), limits)
    } else {
        insert(tree, node, focus, text, limits)
    }
}
fn insert(tree: &Tree, node: &Node, focus: &mut Focus, text: &[u8], limits: &Limits) -> Command {
    if !node.role.is_text_field() || !available(tree, node) {
        return Command::Nothing;
    }
    let at = offset(node, focus.caret);
    replace(node, focus, (at, at), text, limits)
}
fn replace(node: &Node, focus: &mut Focus, (start, end): (usize, usize), text: &[u8], limits: &Limits) -> Command {
    let old = value(node);
    if start == end && text.is_empty() {
        return Command::Nothing;
    }
    let length = old.len().saturating_sub(end.saturating_sub(start)).saturating_add(text.len());
    let other = usize_of(node.text_bytes()).saturating_sub(old.len());
    if length.saturating_add(other) > usize_of(limits.text_per_node) {
        return Command::Nothing;
    }
    let mut new = List::with_capacity(u32::try_from(length).expect("input fits node limit"));
    for part in [old.get(..start).expect("caret is in value"), text, old.get(end..).expect("caret is in value")] {
        for byte in part {
            new.push(*byte).expect("input fits computed length");
        }
    }
    focus.caret = u32::try_from(start.saturating_add(text.len())).expect("caret fits input");
    Command::Act { node: node.id, act: Act::Input { value: new.into_boxed() } }
}
fn field_paste(text: &[u8]) -> Box<[u8]> {
    let mut out = List::with_capacity(u32::try_from(text.len()).expect("paste length fits u32"));
    let mut cr = false;
    let mut kept = 0;
    for byte in text {
        if *byte == b'\n' && cr {
            cr = false;
            continue;
        }
        cr = *byte == b'\r';
        let newline = *byte == b'\r' || *byte == b'\n';
        out.push(if newline { b' ' } else { *byte }).expect("normalized paste does not grow");
        if !newline {
            kept = out.len();
        }
    }
    out.truncate(kept);
    out.into_boxed()
}
