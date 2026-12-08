//! A CSS subset for static presentation. Tokens are never forwarded as an unparsed rule or value.

#[cfg(test)]
mod tests;
mod tokens;
mod values;

use super::{Projection, identifier, ordinary};
use tokens::{Cursor, Token, trim};

const MAX_BYTES: usize = 128 * 1024;
const MAX_TOKENS: usize = 32_768;
const MAX_RULES: usize = 512;
const MAX_SELECTORS: usize = 1024;
const MAX_SELECTOR_PARTS: usize = 24;
const MAX_DECLARATIONS: usize = 4096;

#[derive(Default)]
pub(super) struct Budget {
    bytes: usize,
    tokens: usize,
    rules: usize,
    selectors: usize,
    declarations: usize,
}

fn count(total: &mut usize, amount: usize, limit: usize) -> Option<()> {
    *total += amount;
    (*total <= limit).then_some(())
}

impl Budget {
    fn tokens<'a>(&mut self, input: &'a str) -> Option<Vec<Token<'a>>> {
        count(&mut self.bytes, input.len(), MAX_BYTES)?;
        let parsed = tokens::lex(input, MAX_TOKENS - self.tokens)?;
        self.tokens += parsed.len();
        Some(parsed)
    }

    pub(super) fn stylesheet(&mut self, input: &str) -> Option<String> {
        let tokens = self.tokens(input)?;
        self.rules(&tokens, true)
    }

    pub(super) fn inline(&mut self, input: &str) -> Option<String> {
        let tokens = self.tokens(input)?;
        self.declarations(&tokens)
    }

    fn rules(&mut self, tokens: &[Token<'_>], allow_media: bool) -> Option<String> {
        let mut cursor = Cursor::new(tokens);
        let mut out = String::new();
        loop {
            let (prelude, end) = cursor.take_until(b";{")?;
            let prelude = trim(prelude);
            match end {
                None if prelude.is_empty() => return Some(out),
                Some(b';') if prelude.is_empty() => (),
                Some(b';') if at_rule(prelude) => count(&mut self.rules, 1, MAX_RULES)?,
                Some(b'{') if !prelude.is_empty() => {
                    count(&mut self.rules, 1, MAX_RULES)?;
                    let (body, Some(b'}')) = cursor.take_until(b"}")? else {
                        return None;
                    };
                    if at_rule(prelude) {
                        if allow_media && let Some(condition) = media(prelude) {
                            let rules = self.rules(body, false)?;
                            if !rules.is_empty() {
                                out.push_str(&condition);
                                out.push('{');
                                out.push_str(&rules);
                                out.push('}');
                            }
                        }
                    } else {
                        let selectors = self.selectors(prelude)?;
                        let decls = self.declarations(body)?;
                        if let Projection::Keep(selectors) = selectors
                            && !decls.is_empty()
                        {
                            out.push_str(&selectors);
                            out.push('{');
                            out.push_str(&decls);
                            out.push('}');
                        }
                    }
                }
                _ => return None,
            }
        }
    }

    fn selectors(&mut self, tokens: &[Token<'_>]) -> Option<Projection<String>> {
        let mut out = String::new();
        let mut supported = true;
        for item in tokens.split(|t| t.delim(b',')) {
            count(&mut self.selectors, 1, MAX_SELECTORS)?;
            let item = trim(item);
            if item.len() > MAX_SELECTOR_PARTS {
                return None;
            }
            if let Some(one) = selector(item) {
                if !out.is_empty() {
                    out.push(',');
                }
                out.push_str(&one);
            } else {
                supported = false;
            }
        }
        Some(if supported { Projection::Keep(out) } else { Projection::Omit })
    }

    fn declarations(&mut self, tokens: &[Token<'_>]) -> Option<String> {
        let mut cursor = Cursor::new(tokens);
        let mut out = String::new();
        loop {
            let (decl, end) = cursor.take_until(b";")?;
            let decl = trim(decl);
            if !decl.is_empty() {
                count(&mut self.declarations, 1, MAX_DECLARATIONS)?;
                if let [Token::Ident(name), rest @ ..] = decl {
                    let name = name.to_ascii_lowercase();
                    if let [Token::Punct(b':'), value @ ..] = trim(rest)
                        && let Some(safe) = values::declaration(&name, value)
                    {
                        out.push_str(&name);
                        out.push(':');
                        out.push_str(&safe);
                        out.push(';');
                    }
                }
            }
            if end.is_none() {
                return Some(out);
            }
        }
    }
}

fn at_rule(tokens: &[Token<'_>]) -> bool {
    matches!(tokens.first(), Some(Token::Punct(b'@')))
}

fn media(tokens: &[Token<'_>]) -> Option<String> {
    let mut parts = tokens.iter().copied().filter(|t| !t.space());
    let [
        Token::Punct(b'@'),
        Token::Ident(media),
        Token::Punct(b'('),
        Token::Ident(feature),
        Token::Punct(b':'),
        length,
        Token::Punct(b')'),
    ] = [parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?]
    else {
        return None;
    };
    if !media.eq_ignore_ascii_case("media") || !matches!(tokens.get(1), Some(Token::Ident(_))) || parts.next().is_some()
    {
        return None;
    }
    let feature = feature.to_ascii_lowercase();
    if !matches!(feature.as_str(), "min-width" | "max-width") {
        return None;
    }
    let length = values::media_length(length)?;
    Some(format!("@media ({feature}:{length})"))
}

fn selector(mut tokens: &[Token<'_>]) -> Option<String> {
    let mut out = String::new();
    loop {
        let before = out.len();
        if let [Token::Ident(tag), rest @ ..] = tokens {
            let tag = tag.to_ascii_lowercase();
            if !ordinary(&tag) && !matches!(tag.as_str(), "html" | "body") {
                return None;
            }
            out.push_str(&tag);
            tokens = rest;
        } else if let [Token::Punct(b'*'), rest @ ..] = tokens {
            out.push('*');
            tokens = rest;
        }
        loop {
            match tokens {
                [Token::Punct(b'.'), Token::Ident(class), rest @ ..] if identifier(class) => {
                    out.push('.');
                    out.push_str(class);
                    tokens = rest;
                }
                [Token::Hash(id), rest @ ..] if identifier(id) => {
                    out.push('#');
                    out.push_str(id);
                    tokens = rest;
                }
                _ => break,
            }
        }
        if out.len() == before {
            return None;
        }
        if tokens.is_empty() {
            return Some(out);
        }
        let tail = trim(tokens);
        if let [Token::Punct(b'>'), rest @ ..] = tail {
            out.push('>');
            tokens = trim(rest);
        } else if tokens.first().is_some_and(|t| t.space()) {
            out.push(' ');
            tokens = tail;
        } else {
            return None;
        }
    }
}
