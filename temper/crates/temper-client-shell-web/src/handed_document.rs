//! The handed reader's static projection (temper/docs/design/client/web/handed-preview.md, 2).
//! This accepts a balanced subset of HTML, not a browser's error-recovering tree builder.
//! Nothing but the grammar below creates output tags. CSS and images have their own grammars.

mod css;
mod html;
mod raster;
#[cfg(test)]
mod tests;

use temper_client_domain::pages::chat::files::FILE_BYTES;

const MAX_INPUT: usize = FILE_BYTES as usize;
const DOCUMENT_BYTES: usize = 2 * MAX_INPUT;
const MAX_NODES: usize = 8192; // Includes discarded markup and text runs.
const MAX_DEPTH: usize = 48;
const HEAD: &str = concat!(
    "<!doctype html><html><head><meta charset=\"utf-8\">",
    "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'none'; ",
    "style-src 'unsafe-inline'; img-src data:; connect-src 'none'; form-action 'none'; ",
    "base-uri 'none'; object-src 'none'; frame-src 'none'\">",
    "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
);
const BODY: &str = "</head><body";
const END: &str = "</body></html>";

/// The verified file still has no authority. Only this generated document is suitable for srcdoc.
pub(crate) fn prepare(bytes: &[u8]) -> Option<Box<str>> {
    project(bytes, DOCUMENT_BYTES)
}

fn project(bytes: &[u8], output_bound: usize) -> Option<Box<str>> {
    if bytes.len() > MAX_INPUT || bytes.contains(&0) {
        return None;
    }
    let input = str::from_utf8(bytes).ok()?;
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut document = Document {
        head: String::new(),
        body_attributes: String::new(),
        body: String::new(),
        space: Space(output_bound.checked_sub(HEAD.len() + BODY.len() + 1 + END.len())?),
        css: css::Budget::default(),
        raster: raster::Budget::default(),
        stack: Vec::new(),
        nodes: 0,
        root: Root::Implicit,
        place: Place::Start,
    };
    document.take(input)?;
    let mut out = String::with_capacity(
        HEAD.len()
            + BODY.len()
            + 1
            + END.len()
            + document.head.len()
            + document.body_attributes.len()
            + document.body.len(),
    );
    out.push_str(HEAD);
    out.push_str(&document.head);
    out.push_str(BODY);
    out.push_str(&document.body_attributes);
    out.push('>');
    out.push_str(&document.body);
    out.push_str(END);
    Some(out.into_boxed_str())
}

struct Space(usize);

impl Space {
    fn put(&mut self, out: &mut String, text: &str) -> Option<()> {
        self.0 = self.0.checked_sub(text.len())?;
        out.push_str(text);
        Some(())
    }

    fn escape(&mut self, out: &mut String, mut text: &str) -> Option<()> {
        while let Some(at) = text.find(['&', '<', '>', '"', '\'']) {
            let (plain, rest) = text.split_at(at);
            self.put(out, plain)?;
            let (first, rest) = rest.split_at(1);
            self.put(
                out,
                match first {
                    "&" => "&amp;",
                    "<" => "&lt;",
                    ">" => "&gt;",
                    "\"" => "&quot;",
                    "'" => "&#39;",
                    _ => return None,
                },
            )?;
            text = rest;
        }
        self.put(out, text)
    }

    fn attribute(&mut self, out: &mut String, name: &str, value: &str) -> Option<()> {
        self.put(out, " ")?;
        self.put(out, name)?;
        self.put(out, "=\"")?;
        self.escape(out, value)?;
        self.put(out, "\"")
    }
}

// The same restricted identifier grammar is used for id/class values and selectors.
fn identifier(s: &str) -> bool {
    s.len() <= 64
        && s.as_bytes().first().is_some_and(|b| {
            b.is_ascii_alphabetic()
                || *b == b'_'
                || (*b == b'-'
                    && s.as_bytes().get(1).is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'_' | b'-')))
        })
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn ordinary(name: &str) -> bool {
    matches!(
        name,
        "a" | "abbr"
            | "address"
            | "article"
            | "aside"
            | "b"
            | "bdi"
            | "bdo"
            | "blockquote"
            | "br"
            | "caption"
            | "cite"
            | "code"
            | "col"
            | "colgroup"
            | "dd"
            | "del"
            | "dfn"
            | "div"
            | "dl"
            | "dt"
            | "em"
            | "figcaption"
            | "figure"
            | "footer"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "i"
            | "img"
            | "kbd"
            | "li"
            | "main"
            | "mark"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "q"
            | "s"
            | "samp"
            | "section"
            | "small"
            | "span"
            | "strong"
            | "sub"
            | "sup"
            | "table"
            | "tbody"
            | "td"
            | "tfoot"
            | "th"
            | "thead"
            | "tr"
            | "u"
            | "ul"
            | "var"
            | "wbr"
    )
}

// Omission is different from refusal: a separated unsupported item has no output.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
enum Projection<T> {
    Keep(T),
    Omit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Root {
    Implicit,
    Open,
    Closed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Start,
    Declared,
    Head,
    AfterHead,
    Body,
    End,
}

struct Frame {
    name: String,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Root,
    Head,
    Body,
    Keep,
    Drop,
}

struct Document {
    head: String,
    body_attributes: String,
    body: String,
    space: Space,
    css: css::Budget,
    raster: raster::Budget,
    stack: Vec<Frame>,
    nodes: usize,
    root: Root,
    place: Place,
}

impl Document {
    fn take(&mut self, mut input: &str) -> Option<()> {
        while !input.is_empty() {
            self.node()?;
            if let Some(after) = input.strip_prefix('<') {
                input = self.markup(after)?;
            } else {
                let (text, rest) = input.split_at(input.find('<').unwrap_or(input.len()));
                input = rest;
                if !self.hidden() {
                    self.text(text)?;
                }
            }
        }
        self.stack.is_empty().then_some(())
    }

    fn text(&mut self, text: &str) -> Option<()> {
        let white = text.bytes().all(html::white);
        if self.place == Place::Head {
            return white.then_some(());
        }
        if !white {
            self.body_content()?;
        } else if self.root == Root::Closed || self.place == Place::End {
            return Some(());
        }
        self.space.escape(&mut self.body, &html::references(text))
    }

    fn node(&mut self) -> Option<()> {
        self.nodes += 1;
        (self.nodes <= MAX_NODES).then_some(())
    }

    fn markup<'a>(&mut self, input: &'a str) -> Option<&'a str> {
        if let Some(rest) = input.strip_prefix("!--") {
            return html::comment(rest);
        }
        if input.starts_with('!') {
            if self.place != Place::Start || self.root != Root::Implicit {
                return None;
            }
            self.place = Place::Declared;
            return html::doctype(input);
        }
        if let Some(rest) = input.strip_prefix('/') {
            let (name, rest) = html::end(rest)?;
            let frame = self.stack.pop()?;
            if !name.eq_ignore_ascii_case(&frame.name) {
                return None;
            }
            match frame.kind {
                Kind::Root => self.root = Root::Closed,
                Kind::Head => self.place = Place::AfterHead,
                Kind::Body => self.place = Place::End,
                Kind::Keep => {
                    let out = &mut self.body;
                    self.space.put(out, "</")?;
                    self.space.put(out, &frame.name)?;
                    self.space.put(out, ">")?;
                }
                Kind::Drop => (),
            }
            return Some(rest);
        }
        let (tag, rest) = html::start(input)?;
        if self.stack.len() >= MAX_DEPTH {
            return None;
        }
        if matches!(tag.name.as_str(), "html" | "head" | "body") {
            self.wrapper(tag)?;
            return Some(rest);
        }
        if matches!(tag.name.as_str(), "plaintext" | "noscript") {
            // Their input grammar depends on parser state. Do not guess its boundaries.
            return None;
        }
        if html::raw(&tag.name) {
            if tag.self_closed {
                return None;
            }
            let (data, rest) = html::raw_body(rest, &tag.name)?;
            self.node()?; // Count its closing token even though raw data is never HTML.
            if self.place != Place::Head && !self.hidden() {
                self.body_content()?;
            }
            if !self.hidden()
                && tag.name == "style"
                && tag.attr("media").is_none()
                && tag.attr("type").is_none_or(|t| t.eq_ignore_ascii_case("text/css"))
            {
                let rules = self.css.stylesheet(data)?;
                if !rules.is_empty() {
                    self.space.put(&mut self.head, "<style>")?;
                    self.space.put(&mut self.head, &rules)?;
                    self.space.put(&mut self.head, "</style>")?;
                }
            }
            return Some(rest);
        }
        if self.place != Place::Head && !self.hidden() {
            self.body_content()?;
        }
        let void = html::void(&tag.name);
        if tag.self_closed && !void {
            return None;
        }
        let keep = self.place != Place::Head && !self.hidden() && ordinary(&tag.name);
        if keep {
            self.element(&tag)?;
        }
        if !void {
            self.stack.push(Frame { name: tag.name, kind: if keep { Kind::Keep } else { Kind::Drop } });
        }
        Some(rest)
    }

    fn hidden(&self) -> bool {
        self.stack.last().is_some_and(|frame| frame.kind == Kind::Drop)
    }

    fn body_content(&mut self) -> Option<()> {
        // If a wrapper has been closed, nothing may start a second body or root.
        if self.root == Root::Closed || self.place == Place::End {
            return None;
        }
        self.place = Place::Body;
        Some(())
    }

    fn wrapper(&mut self, tag: html::Tag<'_>) -> Option<()> {
        if tag.self_closed {
            return None;
        }
        let implicit_root = self.stack.is_empty() && self.root == Root::Implicit;
        let at_root = implicit_root || self.stack.last().is_some_and(|frame| frame.kind == Kind::Root);
        let at_start = matches!(self.place, Place::Start | Place::Declared);
        let kind = match tag.name.as_str() {
            "html" if implicit_root && at_start => {
                self.root = Root::Open;
                Kind::Root
            }
            "head" if at_root && at_start => {
                self.place = Place::Head;
                Kind::Head
            }
            "body" if at_root && (at_start || self.place == Place::AfterHead) => {
                self.place = Place::Body;
                attributes(&tag, &mut self.css, &mut self.space, &mut self.body_attributes)?;
                Kind::Body
            }
            _ => return None,
        };
        self.stack.push(Frame { name: tag.name, kind });
        Some(())
    }

    fn element(&mut self, tag: &html::Tag<'_>) -> Option<()> {
        let image = if tag.name == "img" {
            let Some(source) = tag.attr("src") else {
                return Some(());
            };
            let Projection::Keep(image) = self.raster.image(&html::references(source))? else {
                return Some(());
            };
            Some(image)
        } else {
            None
        };
        let out = &mut self.body;
        self.space.put(out, "<")?;
        self.space.put(out, &tag.name)?;
        attributes(tag, &mut self.css, &mut self.space, out)?;
        if let Some(image) = image {
            self.space.attribute(out, "src", &image)?;
            if let Some(alt) = tag.attr("alt") {
                self.space.attribute(out, "alt", &html::references(alt))?;
            }
            for name in ["width", "height"] {
                if let Some(size) =
                    tag.attr(name).filter(|s| !s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit()))
                {
                    self.space.attribute(out, name, size)?;
                }
            }
        }
        self.space.put(out, ">")
    }
}

fn attributes(tag: &html::Tag<'_>, css: &mut css::Budget, space: &mut Space, out: &mut String) -> Option<()> {
    if let Some(value) = tag.attr("id") {
        let value = html::references(value);
        if identifier(&value) {
            space.attribute(out, "id", &value)?;
        }
    }
    if let Some(value) = tag.attr("class") {
        let value = html::references(value);
        let mut classes = value.split([' ', '\t', '\n', '\r', '\u{c}']).filter(|s| identifier(s));
        if let Some(first) = classes.next() {
            // Identifiers use only ASCII letters, digits, underscores and hyphens.
            space.put(out, " class=\"")?;
            space.put(out, first)?;
            for class in classes {
                space.put(out, " ")?;
                space.put(out, class)?;
            }
            space.put(out, "\"")?;
        }
    }
    if let Some(value) = tag.attr("title") {
        space.attribute(out, "title", &html::references(value))?;
    }
    if let Some(value) = tag.attr("dir").filter(|s| matches!(*s, "ltr" | "rtl" | "auto")) {
        space.attribute(out, "dir", value)?;
    }
    if let Some(value) = tag.attr("style") {
        let declarations = css.inline(&html::references(value))?;
        if !declarations.is_empty() {
            space.attribute(out, "style", &declarations)?;
        }
    }
    Some(())
}
