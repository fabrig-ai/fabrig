use skein_lib::{Queue, Rng, Token};
use skein_ui::{Act, Binding, Builder, Limits, Owner, Role, Tree};
use skein_ui_screen::Focus;
use skein_ui_screen_terminal::{Command, Key, command};

const LIMITS: Limits =
    Limits { nodes: 2, depth: 2, text_per_node: 96, text_bytes: 96, bindings: 1, patches: 16, ..Limits::EMPTY };
const KEYS: &[Key] = &[
    Key::ControlLeft,
    Key::ControlRight,
    Key::AltLeft,
    Key::AltRight,
    Key::Control(b'b'),
    Key::Control(b'f'),
    Key::Alt('b'),
    Key::Alt('f'),
    Key::Backspace,
    Key::Delete,
    Key::Control(b'd'),
    Key::AltBackspace,
    Key::Alt('d'),
    Key::Control(b'w'),
    Key::Control(b'k'),
    Key::Control(b'u'),
    Key::Control(b'y'),
    Key::AltPageUp,
    Key::AltPageDown,
    Key::ControlAlt(b'v'),
];

#[test]
fn shell_edits_match_character_model() {
    for seed in [2, 13, 27, 109] {
        let mut rng = Rng::new(seed);
        for role in [Role::TextField, Role::TextArea] {
            let chars: &[char] = if role == Role::TextField {
                &['a', '5', 'é', '.', '-', ' ', '\t']
            } else {
                &['a', '5', 'é', '.', '-', ' ', '\t', '\n']
            };
            let mut model = Model { text: (0..20).map(|_| draw(chars, &mut rng)).collect(), at: 0, cut: Vec::new() };
            model.at = usize::try_from(rng.below(21)).expect("caret fits sample");
            let mut editor = Editor { text: model.text(), focus: Focus::default(), cut: Box::default() };
            editor.focus.caret = model.byte_offset();
            for turn in 0..48 {
                let key = if rng.below(4) == 0 { Key::Char(draw(chars, &mut rng)) } else { draw(KEYS, &mut rng) };
                let before = editor.text.clone();
                let at = model.at;
                let killed = model.step(&key, role);
                let case = format!("seed {seed}, {role:?}, turn {turn}, {key:?}, caret {at}, value {before:?}");
                editor.check(role, &key, &model, &case);
                if killed {
                    let mut probe = model.clone();
                    let yank = Key::Control(b'y');
                    probe.step(&yank, role);
                    let mut copy = editor.clone();
                    copy.check(role, &yank, &probe, &case);
                    assert_eq!(copy.text, before, "yank must undo the deletion: {case}");
                }
            }
        }
    }
}

fn draw<T: Clone>(values: &[T], rng: &mut Rng) -> T {
    let bound = u64::try_from(values.len()).expect("small alphabet");
    values[usize::try_from(rng.below(bound)).expect("index in alphabet")].clone()
}

#[derive(Clone)]
struct Editor {
    text: String,
    focus: Focus,
    cut: Box<[u8]>,
}
impl Editor {
    fn check(&mut self, role: Role, key: &Key, model: &Model, case: &str) {
        let mut builder = Builder::new(&LIMITS);
        builder.open(Role::Page);
        builder.open(role);
        builder.bind(Binding { owner: Owner { number: 1 }, token: Token::new(1) });
        builder.value(self.text.as_bytes(), 0);
        builder.close();
        builder.close();
        let mut tree = builder.finish();
        skein_ui::diff(&Tree::new(LIMITS.nodes), &mut tree, &LIMITS, &mut 1, &mut Queue::with_capacity(LIMITS.patches));
        let node = tree.get(1).expect("field").id;
        self.focus.node = Some(node);
        let was = self.focus.caret;
        let expected = model.text();
        let caret = model.byte_offset();
        let command = command(key, &tree, &mut self.focus, &mut self.cut, &LIMITS);
        if expected == self.text {
            assert_eq!(command, if was == caret { Command::Nothing } else { Command::Moved }, "{case}");
        } else {
            let Command::Act { node: target, act: Act::Input { value } } = command else {
                panic!("expected Input, got {command:?}: {case}");
            };
            assert_eq!(target, node, "{case}");
            self.text = String::from_utf8(value.into_vec()).expect("input stays UTF-8");
            assert_eq!(self.text, expected, "{case}");
        }
        assert_eq!(self.focus.caret, caret, "{case}");
        assert!(self.text.is_char_boundary(usize::try_from(self.focus.caret).expect("caret fits")), "{case}");
        assert_eq!(self.cut.as_ref(), model.cut.iter().collect::<String>().as_bytes(), "{case}");
    }
}

#[derive(Clone)]
struct Model {
    text: Vec<char>,
    at: usize,
    cut: Vec<char>,
}
impl Model {
    fn text(&self) -> String {
        self.text.iter().collect()
    }
    fn byte_offset(&self) -> u32 {
        u32::try_from(self.text[..self.at].iter().map(|ch| ch.len_utf8()).sum::<usize>()).expect("short model")
    }
    fn step(&mut self, key: &Key, role: Role) -> bool {
        let at = self.at;
        let end = self.text.len();
        match key {
            Key::Control(b'b') => self.at = at.saturating_sub(1),
            Key::Control(b'f') => self.at = (at + 1).min(end),
            Key::ControlLeft | Key::AltLeft | Key::Alt('b') => self.at = self.word_before(),
            Key::ControlRight | Key::AltRight | Key::Alt('f') => self.at = self.word_after(),
            Key::Backspace if at > 0 => {
                self.at -= 1;
                self.text.remove(self.at);
            }
            Key::Delete | Key::Control(b'd') if at < end => {
                self.text.remove(at);
            }
            Key::Backspace
            | Key::Delete
            | Key::Control(b'd')
            // No side region is laid in the editor.
            | Key::AltPageUp
            | Key::AltPageDown
            | Key::ControlAlt(b'v') => {}
            Key::AltBackspace => return self.kill(self.word_before(), at),
            Key::Alt('d') => return self.kill(at, self.word_after()),
            Key::Control(b'w') => {
                let blank = |ch: &char| matches!(ch, ' ' | '\t' | '\n');
                let prefix = &self.text[..at];
                let start = prefix
                    .iter()
                    .rposition(|ch| !blank(ch))
                    .map_or(0, |last| prefix[..last].iter().rposition(blank).map_or(0, |before| before + 1));
                return self.kill(start, at);
            }
            Key::Control(b'k') => {
                let to = if role == Role::TextArea {
                    self.text[at..].iter().position(|ch| *ch == '\n').map_or(end, |offset| at + offset.max(1))
                } else {
                    end
                };
                return self.kill(at, to);
            }
            Key::Control(b'u') => {
                let start = if role == Role::TextArea {
                    self.text[..at].iter().rposition(|ch| *ch == '\n').map_or(0, |newline| newline + 1)
                } else {
                    0
                };
                return self.kill(start, at);
            }
            Key::Control(b'y') => {
                if self.text().len() + self.cut.iter().map(|ch| ch.len_utf8()).sum::<usize>()
                    <= usize::try_from(LIMITS.text_per_node).expect("limit fits")
                {
                    self.text.splice(at..at, self.cut.iter().copied());
                    self.at += self.cut.len();
                }
            }
            Key::Char(ch) => {
                if self.text().len() + ch.len_utf8() <= usize::try_from(LIMITS.text_per_node).expect("limit fits") {
                    self.text.insert(at, *ch);
                    self.at += 1;
                }
            }
            _ => unreachable!("undrawn key {key:?}"),
        }
        false
    }
    fn word_before(&self) -> usize {
        let prefix = &self.text[..self.at];
        prefix.iter().rposition(|ch| ch.is_alphanumeric()).map_or(0, |last| {
            prefix[..last].iter().rposition(|ch| !ch.is_alphanumeric()).map_or(0, |before| before + 1)
        })
    }
    fn word_after(&self) -> usize {
        let tail = &self.text[self.at..];
        let end = self.text.len();
        tail.iter().position(|ch| ch.is_alphanumeric()).map_or(end, |start| {
            tail[start..].iter().position(|ch| !ch.is_alphanumeric()).map_or(end, |after| self.at + start + after)
        })
    }
    fn kill(&mut self, start: usize, end: usize) -> bool {
        if start == end {
            return false;
        }
        self.cut = self.text.drain(start..end).collect();
        self.at = start;
        true
    }
}
