//! The CSS reader separates statements only outside strings, comments and balanced groups.

use super::super::html::white;

const MAX_GROUPS: usize = 12;

#[derive(Clone, Copy)]
pub(super) enum Token<'a> {
    Space,
    Ident(&'a str),
    Number(&'a str, &'a str),
    Hash(&'a str),
    Quoted(&'a str),
    Punct(u8),
    Opaque,
}

impl Token<'_> {
    pub(super) fn delim(self, byte: u8) -> bool {
        matches!(self, Self::Punct(b) if b == byte)
    }

    pub(super) fn space(self) -> bool {
        matches!(self, Self::Space)
    }
}

pub(super) fn lex(mut input: &str, room: usize) -> Option<Vec<Token<'_>>> {
    let mut tokens = Vec::new();
    while let Some(&first) = input.as_bytes().first() {
        if let Some(comment) = input.strip_prefix("/*") {
            let (_, rest) = comment.split_once("*/")?;
            input = rest;
            continue;
        }
        if tokens.len() == room {
            return None;
        }
        let (token, rest) = if white(first) {
            let len = input.bytes().take_while(|b| white(*b)).count();
            (Token::Space, &input[len..])
        } else if let Some(size) = number_size(input.as_bytes()) {
            let (number, after) = input.split_at(size);
            let size = if identifier_start(after.as_bytes()) {
                after.bytes().take_while(|b| name_part(*b)).count()
            } else {
                usize::from(after.starts_with('%'))
            };
            let (unit, rest) = after.split_at(size);
            (Token::Number(number, unit), rest)
        } else if identifier_start(input.as_bytes()) {
            let (name, rest) = input.split_at(input.bytes().take_while(|b| name_part(*b)).count());
            (Token::Ident(name), rest)
        } else {
            other(input, first)?
        };
        tokens.push(token);
        input = rest;
    }
    Some(tokens)
}

fn other(input: &str, first: u8) -> Option<(Token<'_>, &str)> {
    Some(match first {
        b'\'' | b'"' => quoted(&input[1..], first)?,
        b'\\' => (Token::Opaque, escape(&input[1..], false)?),
        b'#' => {
            let after = &input[1..];
            let size = after.bytes().take_while(|b| name_part(*b)).count();
            let (name, rest) = after.split_at(size);
            if name.is_empty() { (Token::Punct(b'#'), rest) } else { (Token::Hash(name), rest) }
        }
        b if b.is_ascii() => (Token::Punct(b), &input[1..]),
        _ => (Token::Opaque, input.get(input.chars().next()?.len_utf8()..)?),
    })
}

fn identifier_start(input: &[u8]) -> bool {
    fn name_start(b: u8) -> bool {
        b.is_ascii_alphabetic() || b == b'_'
    }
    matches!(input, [b'-', b, ..] if name_start(*b) || *b == b'-') || input.first().is_some_and(|b| name_start(*b))
}

fn name_part(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')
}

fn number_size(input: &[u8]) -> Option<usize> {
    let sign = usize::from(matches!(input.first(), Some(b'+' | b'-')));
    let mut size = sign + input.get(sign..)?.iter().take_while(|b| b.is_ascii_digit()).count();
    if let [b'.', digit, ..] = input.get(size..)?
        && digit.is_ascii_digit()
    {
        size += 1 + input.get(size + 1..)?.iter().take_while(|b| b.is_ascii_digit()).count();
    }
    (size > sign).then_some(size)
}

fn quoted(mut tail: &str, quote: u8) -> Option<(Token<'_>, &str)> {
    let input = tail;
    loop {
        let at = tail.bytes().position(|b| b == quote || matches!(b, b'\\' | b'\n' | b'\r' | 0x0c))?;
        let (before, rest) = tail.split_at(at);
        match *rest.as_bytes().first()? {
            b'\\' => tail = escape(&rest[1..], true)?,
            b if b == quote => {
                return Some((Token::Quoted(&input[..input.len() - tail.len() + before.len()]), &rest[1..]));
            }
            _ => return None,
        }
    }
}

fn escape(input: &str, in_string: bool) -> Option<&str> {
    let digits = input.bytes().take(6).take_while(u8::is_ascii_hexdigit).count();
    let rest = &input[digits..];
    if digits > 0 {
        // A hex escape eats one CSS whitespace character (CRLF is one).
        Some(
            rest.strip_prefix("\r\n")
                .or_else(|| rest.as_bytes().first().filter(|b| white(**b)).map(|_| &rest[1..]))
                .unwrap_or(rest),
        )
    } else if let Some(rest) = rest.strip_prefix("\r\n") {
        in_string.then_some(rest)
    } else {
        let ch = rest.chars().next()?;
        (in_string || !matches!(ch, '\r' | '\n' | '\u{c}')).then(|| &rest[ch.len_utf8()..])
    }
}

pub(super) fn trim<'a, 's>(mut tokens: &'a [Token<'s>]) -> &'a [Token<'s>] {
    while let [Token::Space, rest @ ..] = tokens {
        tokens = rest;
    }
    while let [rest @ .., Token::Space] = tokens {
        tokens = rest;
    }
    tokens
}

pub(super) struct Cursor<'a, 's> {
    rest: &'a [Token<'s>],
}

impl<'a, 's> Cursor<'a, 's> {
    pub(super) fn new(tokens: &'a [Token<'s>]) -> Self {
        Self { rest: tokens }
    }

    /// Includes balanced groups verbatim in the *input token slice*, not in emitted CSS.
    pub(super) fn take_until(&mut self, stops: &[u8]) -> Option<(&'a [Token<'s>], Option<u8>)> {
        let mut close = [0; MAX_GROUPS];
        let mut depth = 0;
        for (i, token) in self.rest.iter().enumerate() {
            if let Token::Punct(b) = *token {
                if depth == 0 && stops.contains(&b) {
                    let (result, tail) = self.rest.split_at(i);
                    self.rest = &tail[1..];
                    return Some((result, Some(b)));
                }
                match b {
                    b'(' | b'[' | b'{' => {
                        *close.get_mut(depth)? = match b {
                            b'(' => b')',
                            b'[' => b']',
                            _ => b'}',
                        };
                        depth += 1;
                    }
                    b')' | b']' | b'}' => {
                        depth = depth.checked_sub(1)?;
                        if close[depth] != b {
                            return None;
                        }
                    }
                    _ => (),
                }
            }
        }
        (depth == 0).then(|| (std::mem::take(&mut self.rest), None))
    }
}
