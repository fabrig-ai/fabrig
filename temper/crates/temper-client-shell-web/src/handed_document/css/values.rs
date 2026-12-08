//! Approved CSS properties and their value grammars. No CSS functions are in the subset.

use super::Token;

const LENGTH_UNITS: &[&str] = &["px", "em", "rem", "%", "vw", "vh", "vmin", "vmax", "ch"];
const SIZE_WORDS: &[&str] = &["auto", "min-content", "max-content", "fit-content", "none"];
const LINE_STYLES: &[&str] = &["none", "solid", "dashed", "dotted", "double"];

pub(super) fn media_length(token: Token<'_>) -> Option<String> {
    length(token, false, &["px", "em", "rem"]).then(|| render(&[token]))?
}

pub(super) fn declaration(property: &str, value: &[Token<'_>]) -> Option<String> {
    let mut tokens = value.iter().copied().filter(|t| !t.space());
    // At most eight grid tracks or four single-word font families.
    let parts: Vec<_> = tokens.by_ref().take(8).collect();
    if parts.is_empty() || tokens.next().is_some() {
        return None;
    }
    let value = parts.as_slice();
    let valid = match property {
        "font-family" => return fonts(value),
        "width" | "height" | "max-width" | "min-width" | "max-height" | "min-height" | "flex-basis" => {
            single(value, |t| length(t, false, LENGTH_UNITS) || keyword(t, SIZE_WORDS))
        }
        "margin" | "inset" => many(value, 4, |t| length(t, true, LENGTH_UNITS) || keyword(t, &["auto"])),
        "margin-top" | "margin-right" | "margin-bottom" | "margin-left" | "top" | "right" | "bottom" | "left" => {
            single(value, |t| length(t, true, LENGTH_UNITS) || keyword(t, &["auto"]))
        }
        "padding" | "border-radius" | "border-width" => many(value, 4, |t| length(t, false, LENGTH_UNITS)),
        "padding-top" | "padding-right" | "padding-bottom" | "padding-left" | "row-gap" | "column-gap" => {
            single(value, |t| length(t, false, LENGTH_UNITS))
        }
        "gap" => many(value, 2, |t| length(t, false, LENGTH_UNITS)),
        "grid-template-columns" | "grid-template-rows" => many(value, 8, |t| {
            length(t, false, LENGTH_UNITS)
                || keyword(t, SIZE_WORDS)
                || matches!(t, Token::Number(n, unit) if unit.eq_ignore_ascii_case("fr") && number(n, 0.0, 32.0))
        }),
        "flex" => flex(value),
        "flex-grow" | "flex-shrink" => single(value, |t| unitless(t, 0.0, 16.0)),
        "position" => words(value, &["static", "relative", "absolute"]),
        "display" => words(
            value,
            &[
                "none",
                "block",
                "inline",
                "inline-block",
                "flex",
                "inline-flex",
                "grid",
                "inline-grid",
                "list-item",
                "table",
            ],
        ),
        "box-sizing" => words(value, &["border-box", "content-box"]),
        "overflow" | "overflow-x" | "overflow-y" => words(value, &["visible", "hidden", "clip", "auto", "scroll"]),
        "flex-direction" => words(value, &["row", "row-reverse", "column", "column-reverse"]),
        "flex-wrap" => words(value, &["nowrap", "wrap", "wrap-reverse"]),
        "justify-content" | "align-content" | "align-items" | "align-self" | "justify-items" | "justify-self" => words(
            value,
            &[
                "normal",
                "start",
                "end",
                "center",
                "stretch",
                "flex-start",
                "flex-end",
                "space-between",
                "space-around",
                "space-evenly",
                "baseline",
            ],
        ),
        "background" | "background-color" | "color" => single(value, color),
        "border-color" => many(value, 4, color),
        "border-style" => many(value, 4, |t| keyword(t, LINE_STYLES)),
        "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => border(value),
        "border-collapse" => words(value, &["collapse", "separate"]),
        "font-size" => single(value, |t| {
            length(t, false, LENGTH_UNITS) || keyword(t, &["small", "medium", "large", "larger", "smaller"])
        }),
        "font-style" => words(value, &["normal", "italic", "oblique"]),
        "font-weight" => {
            single(value, |t| unitless(t, 1.0, 1000.0) || keyword(t, &["normal", "bold", "bolder", "lighter"]))
        }
        "line-height" => {
            single(value, |t| unitless(t, 0.0, 16.0) || length(t, false, LENGTH_UNITS) || keyword(t, &["normal"]))
        }
        "letter-spacing" => single(value, |t| length(t, true, LENGTH_UNITS) || keyword(t, &["normal"])),
        "text-align" => words(value, &["start", "end", "center", "left", "right", "justify"]),
        "text-decoration" | "text-decoration-line" => words(value, &["none", "underline", "overline", "line-through"]),
        "text-transform" => words(value, &["none", "capitalize", "uppercase", "lowercase"]),
        "white-space" => words(value, &["normal", "nowrap", "pre", "pre-wrap", "pre-line", "break-spaces"]),
        "overflow-wrap" => words(value, &["normal", "break-word", "anywhere"]),
        "object-fit" => words(value, &["fill", "contain", "cover", "none", "scale-down"]),
        "opacity" => single(value, |t| unitless(t, 0.0, 1.0)),
        _ => return None,
    };
    (valid || words(value, &["inherit", "initial", "unset"])).then(|| render(value))?
}

fn single(value: &[Token<'_>], is: impl FnOnce(Token<'_>) -> bool) -> bool {
    matches!(value, [t] if is(*t))
}

fn many(value: &[Token<'_>], most: usize, is: impl FnMut(Token<'_>) -> bool) -> bool {
    value.len() <= most && value.iter().copied().all(is)
}

fn words(value: &[Token<'_>], names: &[&str]) -> bool {
    single(value, |t| keyword(t, names))
}

fn keyword(token: Token<'_>, names: &[&str]) -> bool {
    matches!(token, Token::Ident(s) if names.iter().any(|name| s.eq_ignore_ascii_case(name)))
}

fn number(n: &str, min: f32, max: f32) -> bool {
    // The tokenizer has already checked sign and decimal syntax, with no exponent.
    n.len() <= 10 && n.parse::<f32>().is_ok_and(|val| (min..=max).contains(&val))
}

fn unitless(token: Token<'_>, min: f32, max: f32) -> bool {
    matches!(token, Token::Number(n, "") if number(n, min, max))
}

fn length(token: Token<'_>, negative: bool, units: &[&str]) -> bool {
    match token {
        Token::Number(n, "") => number(n, 0.0, 0.0),
        Token::Number(n, unit) => {
            units.iter().any(|u| unit.eq_ignore_ascii_case(u))
                && number(n, if negative { -4096.0 } else { 0.0 }, 4096.0)
        }
        Token::Space | Token::Ident(_) | Token::Hash(_) | Token::Quoted(_) | Token::Punct(_) | Token::Opaque => false,
    }
}

fn color(token: Token<'_>) -> bool {
    matches!(token, Token::Hash(hex) if matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        || keyword(
            token,
            &[
                "transparent",
                "currentcolor",
                "white",
                "black",
                "gray",
                "grey",
                "silver",
                "red",
                "maroon",
                "purple",
                "fuchsia",
                "pink",
                "green",
                "lime",
                "olive",
                "yellow",
                "orange",
                "blue",
                "navy",
                "teal",
                "aqua",
                "rebeccapurple",
            ],
        )
}

fn border(value: &[Token<'_>]) -> bool {
    let mut parts = 0;
    for &token in value {
        let part = if length(token, false, LENGTH_UNITS) {
            1
        } else if keyword(token, LINE_STYLES) {
            2
        } else if color(token) {
            4
        } else {
            return false;
        };
        if parts & part != 0 {
            return false;
        }
        parts |= part;
    }
    true
}

fn flex(value: &[Token<'_>]) -> bool {
    match value {
        [one] => unitless(*one, 0.0, 16.0) || keyword(*one, &["none", "auto"]),
        [grow, shrink] => unitless(*grow, 0.0, 16.0) && unitless(*shrink, 0.0, 16.0),
        [grow, shrink, basis] => {
            unitless(*grow, 0.0, 16.0)
                && unitless(*shrink, 0.0, 16.0)
                && (length(*basis, false, LENGTH_UNITS) || keyword(*basis, SIZE_WORDS))
        }
        _ => false,
    }
}

fn fonts(value: &[Token<'_>]) -> Option<String> {
    let mut out = String::new();
    for family in value.split(|token| token.delim(b',')) {
        if !out.is_empty() {
            out.push(',');
        }
        match family {
            [Token::Quoted(s)]
                if !s.is_empty()
                    && s.len() <= 64
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'_' | b'-')) =>
            {
                out.push('"');
                out.push_str(s);
                out.push('"');
            }
            [Token::Ident(word)] if super::identifier(word) => out.push_str(word),
            _ => return None,
        }
    }
    Some(out)
}

fn render(value: &[Token<'_>]) -> Option<String> {
    let mut out = String::new();
    for &token in value {
        if !out.is_empty() {
            out.push(' ');
        }
        match token {
            Token::Ident(word) => out.push_str(&word.to_ascii_lowercase()),
            Token::Number(n, unit) => {
                out.push_str(n);
                out.push_str(&unit.to_ascii_lowercase());
            }
            Token::Hash(hex) => {
                out.push('#');
                out.push_str(&hex.to_ascii_lowercase());
            }
            Token::Space | Token::Quoted(_) | Token::Punct(_) | Token::Opaque => return None,
        }
    }
    Some(out)
}
