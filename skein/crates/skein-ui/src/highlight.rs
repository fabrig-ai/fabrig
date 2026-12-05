//! Language tokens and a line lexer for fenced code (skein/docs/design/ui/highlight.md, 1 and 2).

use crate::{Style, flow};

mod keywords;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    Rust,
    Python,
    JavaScript,
    TypeScript,
    Go,
    C,
    Cpp,
    Java,
    Shell,
    Json,
    Toml,
    Yaml,
    Diff,
}

const FIRST_TOKEN: u16 = 5;
const LANGUAGES: [Language; 13] = [
    Language::Rust,
    Language::Python,
    Language::JavaScript,
    Language::TypeScript,
    Language::Go,
    Language::C,
    Language::Cpp,
    Language::Java,
    Language::Shell,
    Language::Json,
    Language::Toml,
    Language::Yaml,
    Language::Diff,
];

impl Language {
    /// Read the first word of the info string, past the opening backticks.
    #[must_use]
    pub fn of_info(info: &[u8]) -> Option<Language> {
        const MAX_WORD: usize = 16;
        let mut word = [0; MAX_WORD];
        let mut len = 0_usize;
        for &byte in info {
            if len == 0 && space(byte) {
                continue;
            }
            if space(byte) || byte == b',' {
                break;
            }
            *word.get_mut(len)? = byte.to_ascii_lowercase();
            len = len.checked_add(1)?;
        }
        match word.get(..len)? {
            b"rust" | b"rs" => Some(Self::Rust),
            b"python" | b"py" | b"python3" => Some(Self::Python),
            b"javascript" | b"js" | b"jsx" | b"mjs" | b"cjs" => Some(Self::JavaScript),
            b"typescript" | b"ts" | b"tsx" => Some(Self::TypeScript),
            b"go" | b"golang" => Some(Self::Go),
            b"c" | b"h" => Some(Self::C),
            b"cpp" | b"c++" | b"cc" | b"cxx" | b"hpp" => Some(Self::Cpp),
            b"java" => Some(Self::Java),
            b"sh" | b"bash" | b"zsh" | b"shell" => Some(Self::Shell),
            b"json" | b"jsonc" => Some(Self::Json),
            b"toml" => Some(Self::Toml),
            b"yaml" | b"yml" => Some(Self::Yaml),
            b"diff" | b"patch" => Some(Self::Diff),
            _ => None,
        }
    }

    /// The code block's token under skein-ui's own owner.
    #[must_use]
    pub const fn style(self) -> Style {
        let token = match self {
            Self::Rust => FIRST_TOKEN,
            Self::Python => 6,
            Self::JavaScript => 7,
            Self::TypeScript => 8,
            Self::Go => 9,
            Self::C => 10,
            Self::Cpp => 11,
            Self::Java => 12,
            Self::Shell => 13,
            Self::Json => 14,
            Self::Toml => 15,
            Self::Yaml => 16,
            Self::Diff => 17,
        };
        Style { owner: flow::OWNER, token }
    }

    /// The language a code node's token names, if any.
    #[must_use]
    pub fn of_style(style: Style) -> Option<Language> {
        if style.owner != flow::OWNER {
            return None;
        }
        let index = style.token.checked_sub(FIRST_TOKEN)?;
        LANGUAGES.get(usize::from(index)).copied()
    }

    const fn comments(self) -> Comments {
        match self {
            Self::Rust | Self::JavaScript | Self::TypeScript | Self::Go | Self::C | Self::Cpp | Self::Java => {
                Comments::SlashAndBlock
            }
            Self::Json => Comments::Slash,
            Self::Python | Self::Shell | Self::Toml | Self::Yaml => Comments::Hash,
            Self::Diff => Comments::None,
        }
    }

    const fn takes_backticks(self) -> bool {
        match self {
            Self::JavaScript | Self::TypeScript | Self::Go | Self::Shell => true,
            Self::Rust
            | Self::Python
            | Self::C
            | Self::Cpp
            | Self::Java
            | Self::Json
            | Self::Toml
            | Self::Yaml
            | Self::Diff => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    Keyword,
    String,
    Comment,
    Added,
    Removed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub end: usize,
    pub class: Option<Class>,
}

#[derive(Debug)]
pub struct Lexer {
    language: Language,
    block_comment: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comments {
    SlashAndBlock,
    Slash,
    Hash,
    None,
}

impl Lexer {
    #[must_use]
    pub const fn new(language: Language) -> Lexer {
        Lexer { language, block_comment: false }
    }

    /// Class the span at `at`, the first byte of this line or the previous span's end.
    /// Call only for `at < line.len()`. Give lines without their newlines, in block order.
    /// Only an open block comment carries into the next line.
    #[must_use]
    pub fn span(&mut self, line: &[u8], at: usize) -> Span {
        let tail = line.get(at..).expect("span starts in this line");
        let first = *tail.first().expect("there is a byte at the start of the span");
        if self.language == Language::Diff {
            return Span { end: line.len(), class: diff_class(line) };
        }
        let previous = match at.checked_sub(1) {
            Some(before) => *line.get(before).expect("preceding byte is in this line"),
            None => b' ',
        };
        let span = self.take(tail, first, previous);
        Span { end: at.checked_add(span.end).expect("span ends in this line"), class: span.class }
    }

    // Scan a token or a run of ordinary bytes; each end is relative to the tail.
    fn take(&mut self, tail: &[u8], first: u8, previous: u8) -> Span {
        if self.block_comment {
            return self.block(tail, 0);
        }
        let comments = self.language.comments();
        match comments {
            Comments::SlashAndBlock | Comments::Slash => {
                if tail.starts_with(b"//") {
                    return Span { end: tail.len(), class: Some(Class::Comment) };
                }
                if comments == Comments::SlashAndBlock && tail.starts_with(b"/*") {
                    return self.block(tail, 2);
                }
            }
            Comments::Hash => {
                if first == b'#' && space(previous) {
                    return Span { end: tail.len(), class: Some(Class::Comment) };
                }
            }
            Comments::None => {}
        }
        if first == b'\'' && self.language == Language::Rust {
            return match rust_character_end(tail) {
                Some(end) => Span { end, class: Some(Class::String) },
                // The word of a lifetime or label is not a keyword, even in `'static`.
                None => Span { end: word_end(tail), class: None },
            };
        }
        if first == b'"' || first == b'\'' || (first == b'`' && self.language.takes_backticks()) {
            return Span { end: string_end(tail, first), class: Some(Class::String) };
        }
        if word_byte(first) {
            let end = word_end(tail);
            let word = tail.get(..end).expect("word ends in the line");
            let class = if keywords::contains(self.language, word) { Some(Class::Keyword) } else { None };
            return Span { end, class };
        }
        Span { end: plain_end(tail), class: None }
    }

    fn block(&mut self, tail: &[u8], from: usize) -> Span {
        let end = skein_lib::bytes::find_from(tail, b"*/", from);
        self.block_comment = end.is_none();
        let end = match end {
            Some(close) => past(close, 2),
            None => tail.len(),
        };
        Span { end, class: Some(Class::Comment) }
    }
}

fn diff_class(line: &[u8]) -> Option<Class> {
    if line.starts_with(b"+") && !line.starts_with(b"+++ ") {
        Some(Class::Added)
    } else if line.starts_with(b"-") && !line.starts_with(b"--- ") {
        Some(Class::Removed)
    } else {
        None
    }
}

const fn space(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

const fn word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn past(at: usize, bytes: usize) -> usize {
    at.checked_add(bytes).expect("the consumed bytes fit in the line")
}

fn word_end(tail: &[u8]) -> usize {
    for (at, &byte) in tail.iter().enumerate().skip(1) {
        if !word_byte(byte) {
            return at;
        }
    }
    tail.len()
}

fn plain_end(tail: &[u8]) -> usize {
    // Every possible token opener is ASCII, so this run never splits a UTF-8 character.
    for (at, &byte) in tail.iter().enumerate().skip(1) {
        match byte {
            b'"' | b'\'' | b'`' | b'/' | b'#' => return at,
            _ => {
                if word_byte(byte) {
                    return at;
                }
            }
        }
    }
    tail.len()
}

fn string_end(tail: &[u8], quote: u8) -> usize {
    let mut escaped = false;
    for (at, &byte) in tail.iter().enumerate().skip(1) {
        if escaped {
            escaped = false;
        } else if byte == b'\\' {
            escaped = true;
        } else if byte == quote {
            return past(at, 1);
        }
    }
    tail.len()
}

#[expect(clippy::disallowed_methods, reason = "a Rust character literal needs exactly one UTF-8 scalar")]
fn rust_character_end(tail: &[u8]) -> Option<usize> {
    let body = tail.get(1..)?;
    let width = match *body.first()? {
        b'\\' => escape_width(body)?,
        b'\'' => return None,
        0..=0x7f => 1,
        first => {
            let width = match first {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => return None,
            };
            core::str::from_utf8(body.get(..width)?).ok()?;
            width
        }
    };
    if body.get(width) == Some(&b'\'') { width.checked_add(2) } else { None }
}

fn escape_width(body: &[u8]) -> Option<usize> {
    match *body.get(1)? {
        b'\'' | b'"' | b'\\' | b'n' | b'r' | b't' | b'0' => Some(2),
        b'x' if body.get(2)?.is_ascii_hexdigit() && body.get(3)?.is_ascii_hexdigit() => Some(4),
        b'u' if body.get(2) == Some(&b'{') => {
            let mut digits = 0_u8;
            for (at, &byte) in body.iter().enumerate().skip(3) {
                if byte.is_ascii_hexdigit() && digits < 6 {
                    digits = digits.checked_add(1)?;
                } else if byte == b'}' && digits > 0 {
                    return at.checked_add(1);
                } else if byte != b'_' || digits == 0 {
                    return None;
                }
            }
            None
        }
        _ => None,
    }
}
