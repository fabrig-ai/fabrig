//! Scan source names, comments and literals for the kit vocabulary.

use crate::Files;
use std::{collections::BTreeSet, path::Path};

const CLIENT_SCHEMA: &str = "crates/jig-client-protocol-wire/schema/client-v45.schema";
const PUBLIC_SCHEMA: &str = "crates/jig-client-protocol-wire/schema/public-v2.schema";

const BANNED_WORDS: [&str; 2] = [concat!("leg", "acy"), concat!("hist", "orical")];

fn identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 128
}

const SCHEMA_DIRECTORIES: [&str; 8] = [
    "crates/jig-protocol-store-core/schema",
    "crates/jig-protocol-store-families/schema",
    "crates/jig-protocol-store-people/schema",
    "crates/jig-protocol-store-settings/schema",
    "crates/jig-protocol-store-tasks/schema",
    "crates/jig-client-view-codec/schema",
    "crates/jig-client-protocol-wire/schema",
    "crates/jig-protocol-engine-clients-codec/schema",
];

pub(crate) struct SchemaNames<'a> {
    retained: BTreeSet<(&'a str, &'a str)>,
    client: Option<&'a str>,
    public: Option<&'a str>,
}

fn first_line<'a>(files: &Files<'a>, path: &Path) -> Option<&'a str> {
    let bytes = files.bytes(path).ok()?;
    let line = bytes.split_inclusive(|&byte| byte == b'\n').next()?;
    std::str::from_utf8(line).ok()?.lines().next()
}

impl<'a> SchemaNames<'a> {
    pub(crate) fn new(files: &Files<'a>, kit: &Path) -> Self {
        let retained = files
            .under(kit)
            .filter_map(|path| {
                let relative = path.strip_prefix(kit).ok()?;
                let parent = relative.parent()?.to_str()?;
                if !SCHEMA_DIRECTORIES.contains(&parent) {
                    return None;
                }
                let stem = relative.file_name()?.to_str()?.strip_suffix(".schema")?;
                let name = stem.rsplit_once("-v")?;
                files.is_file(path).then_some(name)
            })
            .collect();
        // Client layouts can have a different path suffix from the frozen family version.
        let client =
            first_line(files, &kit.join(CLIENT_SCHEMA)).and_then(|line| line.strip_prefix("family jig-client-wire "));
        let public =
            first_line(files, &kit.join(PUBLIC_SCHEMA)).and_then(|line| line.strip_prefix("family jig-public-wire "));
        Self { retained, client, public }
    }

    fn codec_module(&self, name: &str) -> bool {
        let Some((family, version)) = name.rsplit_once("_v") else { return false };
        match family {
            "client" => self.client == Some(version),
            "public" => self.public == Some(version),
            _ => self.retained.contains(&(family, version)),
        }
    }
}

fn forbidden_name(name: &str, codec: bool) -> bool {
    let stem = name.trim_end_matches(|ch: char| ch.is_ascii_digit());
    if !codec && stem.len() < name.len() && (stem.ends_with('V') || stem.ends_with("_v")) {
        return true;
    }
    let bytes = name.as_bytes();
    let mut start = 0;
    for end in 0..=bytes.len() {
        let boundary = end == bytes.len()
            || bytes[end] == b'_'
            || (end > start
                && bytes[end].is_ascii_uppercase()
                && (bytes[end - 1].is_ascii_lowercase() || bytes.get(end + 1).is_some_and(u8::is_ascii_lowercase)))
            || (end > start && bytes[end].is_ascii_digit());
        if boundary {
            let part = &name[start..end];
            if ["typed", "untyped"].iter().chain(BANNED_WORDS.iter()).any(|word| part.eq_ignore_ascii_case(word)) {
                return true;
            }
            start = if bytes.get(end) == Some(&b'_') { end + 1 } else { end };
        }
    }
    false
}

fn quoted_end(source: &[u8], quote: usize) -> usize {
    let mut end = quote + 1;
    while end < source.len() {
        match source[end] {
            b'\\' => end += 2,
            b'"' => return end + 1,
            _ => end += 1,
        }
    }
    source.len()
}

fn literal_end(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut quote = start;
    if bytes[quote] == b'b' || bytes[quote] == b'c' {
        quote += 1;
    }
    if bytes.get(quote) == Some(&b'r') {
        let mut body = quote + 1;
        while bytes.get(body) == Some(&b'#') {
            body += 1;
        }
        if bytes.get(body) != Some(&b'"') {
            return None;
        }
        let hashes = body - quote - 1;
        for (offset, _) in source[body + 1..].match_indices('"') {
            let end = body + 2 + offset;
            if bytes.get(end..end + hashes).is_some_and(|tail| tail.iter().all(|byte| *byte == b'#')) {
                return Some(end + hashes);
            }
        }
        return Some(bytes.len());
    }
    match bytes.get(quote) {
        Some(b'"') => Some(quoted_end(bytes, quote)),
        Some(b'\'') => {
            let mut end = quote + 1;
            let ch = source.get(end..)?.chars().next()?;
            end += ch.len_utf8();
            if ch == '\\' {
                if bytes.get(end) == Some(&b'u') {
                    end = source[end..].find('}').map(|offset| end + offset + 1)?;
                } else if bytes.get(end) == Some(&b'x') {
                    end += 3;
                } else {
                    end += 1;
                }
            }
            (bytes.get(end) == Some(&b'\'')).then_some(end + 1)
        }
        _ => None,
    }
}

fn comment_end(source: &[u8], start: usize) -> usize {
    if source[start + 1] == b'/' {
        return source[start..].iter().position(|byte| *byte == b'\n').map_or(source.len(), |end| start + end);
    }
    let mut depth = 1;
    let mut end = start + 2;
    while end < source.len() && depth != 0 {
        match source.get(end..end + 2) {
            Some(b"/*") => {
                depth += 1;
                end += 2;
            }
            Some(b"*/") => {
                depth -= 1;
                end += 2;
            }
            _ => end += 1,
        }
    }
    end
}

// This is a naming guard; the compiler also checks aliases and receiver types.
pub(crate) fn engine_core_read(source: &str) -> Option<usize> {
    if !source.contains("core") {
        return None;
    }
    let bytes = source.as_bytes();
    let mut at = 0;
    let mut tokens = [(0, ""); 4];
    while at < bytes.len() {
        let start = at;
        let token = if bytes[at].is_ascii_whitespace() {
            at += 1;
            continue;
        } else if matches!(bytes.get(at..at + 2), Some(b"//" | b"/*")) {
            at = comment_end(bytes, at);
            continue;
        } else if let Some(end) = literal_end(source, at) {
            at = end;
            ""
        } else if identifier_byte(bytes[at]) {
            if bytes.get(at..at + 2) == Some(b"r#") {
                at += 2;
            }
            let word = at;
            while bytes.get(at).copied().is_some_and(identifier_byte) {
                at += 1;
            }
            &source[word..at]
        } else {
            at += 1;
            &source[start..at]
        };
        tokens.rotate_left(1);
        tokens[3] = (start, token);
        if matches!(tokens.map(|(_, token)| token), ["Engine", ":", ":", "core"] | [".", "core", "(", ")"]) {
            return Some(source[..tokens[0].0].bytes().filter(|byte| *byte == b'\n').count() + 1);
        }
    }
    None
}

// Foreign boundary fields are allowed only at their declared construction site.
fn foreign_fields(path: &Path, source: &str) -> Vec<usize> {
    if !path.ends_with("testing/jig-test-worker/src/tests/fixtures.rs")
        && !path.ends_with("testing/jig-channel-kit/src/restarts.rs")
    {
        return Vec::new();
    }
    let bytes = source.as_bytes();
    let mut fields = Vec::new();
    let mut index = 0;
    let mut depth = 0_usize;
    let mut directories = Vec::new();
    while index < bytes.len() {
        if let Some(end) = literal_end(source, index) {
            index = end;
            continue;
        }
        if matches!(bytes.get(index..index + 2), Some(b"//" | b"/*")) {
            index = comment_end(bytes, index);
            continue;
        }
        let named = if path.ends_with("testing/jig-channel-kit/src/restarts.rs") {
            "smith_host_domain::Directory"
        } else {
            "smith::Directory"
        };
        if source[index..].starts_with(named)
            && !index
                .checked_sub(1)
                .and_then(|before| bytes.get(before))
                .is_some_and(|byte| identifier_byte(*byte) || *byte == b':')
        {
            let mut brace = index + named.len();
            while bytes.get(brace).is_some_and(u8::is_ascii_whitespace) {
                brace += 1;
            }
            if bytes.get(brace) == Some(&b'{') {
                directories.push(depth + 1);
                index = brace;
            }
        }
        match bytes[index] {
            b'{' => depth += 1,
            b'}' => {
                if directories.last() == Some(&depth) {
                    directories.pop();
                }
                depth = depth.saturating_sub(1);
            }
            _ => {
                let field = [0x67, 0x69, 0x74];
                if directories.last() == Some(&depth)
                    && bytes.get(index..index + field.len()) == Some(&field)
                    && !index
                        .checked_sub(1)
                        .and_then(|previous| bytes.get(previous))
                        .is_some_and(|byte| identifier_byte(*byte))
                {
                    let mut colon = index + field.len();
                    while bytes.get(colon).is_some_and(u8::is_ascii_whitespace) {
                        colon += 1;
                    }
                    if bytes.get(colon) == Some(&b':') {
                        fields.push(index);
                    }
                }
            }
        }
        index += source[index..].chars().next().expect("source character").len_utf8();
    }
    fields
}

// Only the boundary harness's public entry point and its fixture import use the step's name.
fn boundary_entry_point(path: &Path, source: &str, at: usize, word: &str) -> bool {
    if word != concat!("repo", "sitory") || !path.ends_with("tests/boundary/src/lib.rs") {
        return false;
    }
    let before = source[..at].rsplit('\n').next();
    let after = source[at + word.len()..].split('\n').next();
    matches!((before, after), (Some("pub mod "), Some(";")) | (Some("use "), Some(" as tree;")))
}

fn vocabulary_matches(path: &Path, source: &str, words: &[String]) -> Vec<String> {
    let lower = source.to_ascii_lowercase();
    let bytes = source.as_bytes();
    let mut matches = Vec::new();
    let foreign = foreign_fields(path, source);
    for (word_index, word) in words.iter().enumerate() {
        for (at, _) in lower.match_indices(word.as_str()) {
            if (word.as_bytes() == [0x67, 0x69, 0x74] && foreign.contains(&at))
                || boundary_entry_point(path, source, at, word)
            {
                continue;
            }
            if !at.checked_sub(1).and_then(|before| bytes.get(before)).is_some_and(u8::is_ascii_alphanumeric)
                && !bytes
                    .get(at + word.len())
                    .is_some_and(|after| after.is_ascii_alphanumeric() && !after.is_ascii_uppercase())
            {
                matches.push((at, word_index));
            }
        }
    }
    matches.sort_unstable();
    let mut line = 1;
    let mut previous = 0;
    matches
        .into_iter()
        .map(|(at, word)| {
            line += source[previous..at].matches('\n').count();
            previous = at;
            format!("{}:{line}: {}", path.display(), words[word])
        })
        .collect()
}

#[cfg(test)]
fn breaches(path: &Path, source: &str) -> Vec<String> {
    scan(path, source, &[], Scan::Names)
}

#[derive(Clone, Copy)]
pub(crate) enum Scan<'a> {
    Vocabulary,
    #[cfg(test)]
    Names,
    KitNames(&'a SchemaNames<'a>),
}

// Vocabulary searches and the source walk share source locations.
pub(crate) fn scan(path: &Path, source: &str, words: &[String], mode: Scan<'_>) -> Vec<String> {
    let mut failures = vocabulary_matches(path, source, words);
    if matches!(mode, Scan::Vocabulary) {
        return failures;
    }
    let bytes = source.as_bytes();
    let mut index = 0;
    let mut line = 1;
    while index < bytes.len() {
        let start = index;
        let literal =
            if matches!(bytes[index], b'b' | b'c' | b'r' | b'"' | b'\'') { literal_end(source, index) } else { None };
        let mut text_kind = None;
        if let Some(end) = literal {
            index = end;
            text_kind = Some("string");
        } else if matches!(bytes.get(index..index + 2), Some(b"//" | b"/*")) {
            index = comment_end(bytes, index);
            text_kind = Some("comment");
        } else if identifier_byte(bytes[index]) && !bytes[index].is_ascii_digit() {
            while bytes.get(index).is_some_and(|byte| identifier_byte(*byte)) {
                index += 1;
            }
            let name = &source[start..index];
            let foreign_ip =
                ["core::net::IpAddr::", "core::net::SocketAddr::", "core::net::"].iter().any(|qualifier| {
                    let name_matches = if *qualifier == "core::net::" {
                        matches!(name, "SocketAddrV4" | "SocketAddrV6")
                    } else {
                        matches!(name, "V4" | "V6")
                    };
                    name_matches
                        && source[..start].strip_suffix(qualifier).is_some_and(|prefix| {
                            prefix
                                .chars()
                                .next_back()
                                .is_none_or(|ch| !(ch.is_alphanumeric() || ch == '_' || ch == ':'))
                        })
                });
            // The approval contract fixes the parser's input bound's name.
            let approval_input_bound = name == "CODE_TYPED_BYTES"
                && (path.ends_with("crates/jig-client-protocol-wire/src/approval.rs")
                    || path.ends_with("crates/jig-client-protocol-wire/src/lib.rs"));
            // ApprovalKind's code-entry kind is fixed by protocol/client/sign-in.md.
            let approval_kind = (name == "Typed"
                && source[..start].strip_suffix("ApprovalKind::").is_some_and(|prefix| {
                    prefix.chars().next_back().is_none_or(|ch| !(ch.is_alphanumeric() || ch == '_'))
                }))
                || (name == "typed"
                    && path.ends_with(CLIENT_SCHEMA)
                    && source[..start].ends_with("enum ApprovalKind { listener, returned, ")
                    && source[index..].starts_with(" }"));
            if !foreign_ip
                && !approval_kind
                && !approval_input_bound
                && forbidden_name(name, false)
                && (!matches!(mode, Scan::KitNames(schemas) if schemas.codec_module(name))
                    || forbidden_name(name, true))
            {
                failures.push(format!("{}:{line}: identifier {name}", path.display()));
            }
        } else {
            index += source[index..].chars().next().expect("source character").len_utf8();
            while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
                index += 1;
            }
        }
        if let Some(kind) = text_kind {
            let lower = source[start..index].to_ascii_lowercase();
            for banned in BANNED_WORDS {
                for (offset, _) in lower.match_indices(banned) {
                    let at = start + offset;
                    if !at
                        .checked_sub(1)
                        .and_then(|before| bytes.get(before))
                        .is_some_and(|byte| identifier_byte(*byte))
                        && !bytes.get(at + banned.len()).is_some_and(|byte| identifier_byte(*byte))
                    {
                        let text_line = line + source[start..at].matches('\n').count();
                        let word = &source[at..at + banned.len()];
                        failures.push(format!("{}:{text_line}: {kind} {word}", path.display()));
                    }
                }
            }
        }
        line += source[start..index].matches('\n').count();
    }
    failures
}

#[test]
fn standard_network_address_names_keep_their_foreign_qualification() {
    let path = Path::new("fixture/addresses.rs");
    for name in ["core::net::SocketAddr::V4", "core::net::SocketAddrV6"] {
        assert!(breaches(path, name).is_empty(), "standard address {name}");
        assert_eq!(breaches(path, &format!("other_{name}")).len(), 1, "not a standard qualifier");
    }
}

#[test]
fn approval_input_bound_keeps_its_contract_name_only_in_the_wire_module() {
    let cases = [
        ("crates/jig-client-protocol-wire/src/approval.rs", "CODE_TYPED_BYTES", false),
        ("crates/jig-client-protocol-wire/src/lib.rs", "CODE_TYPED_BYTES", false),
        ("crates/jig-client-protocol-wire/src/other.rs", "CODE_TYPED_BYTES", true),
        ("crates/other/src/approval.rs", "CODE_TYPED_BYTES", true),
        ("crates/other/src/lib.rs", "CODE_TYPED_BYTES", true),
        ("crates/jig-client-protocol-wire/src/approval.rs", "OTHER_TYPED_BYTES", true),
        ("crates/jig-client-protocol-wire/src/lib.rs", "CODE_UNTYPED_BYTES", true),
    ];
    for (site, name, rejected) in cases {
        let path = Path::new(site);
        let source = format!("use crate::{name};");
        let expected = if rejected { vec![format!("{}:1: identifier {name}", path.display())] } else { Vec::new() };
        assert_eq!(breaches(path, &source), expected, "{site}: {name}");
    }
}

#[test]
fn approval_kind_keeps_only_its_contract_member_name() {
    let schema = CLIENT_SCHEMA;
    let declaration = "enum ApprovalKind { listener, returned, typed }";
    for (site, source, rejected) in [
        ("fixture/source.rs", "ApprovalKind::Typed", false),
        ("fixture/source.rs", "OtherApprovalKind::Typed", true),
        ("fixture/source.rs", "Other::Typed", true),
        (schema, declaration, false),
        ("fixture/other.schema", declaration, true),
        (schema, "enum Other { typed }", true),
    ] {
        let failures = breaches(Path::new(site), source);
        assert_eq!(!failures.is_empty(), rejected, "{site}: {source}: {failures:?}");
    }
}

#[test]
fn only_the_foreign_directory_field_is_allowed_at_its_named_site() {
    let field = ["g", "it"].concat();
    let site = Path::new("testing/jig-test-worker/src/tests/fixtures.rs");
    let other = Path::new("testing/other/src/fixtures.rs");
    let literal = format!("fn setup() {{ let directory = smith::Directory {{ {field}: false }}; }}");
    let cases = [
        ("foreign field", site, literal.clone(), 0),
        (
            "restart mount",
            Path::new("testing/jig-channel-kit/src/restarts.rs"),
            format!("let directory = smith_host_domain::Directory {{ {field}: false }};"),
            0,
        ),
        (
            "other restart record",
            Path::new("testing/jig-channel-kit/src/restarts.rs"),
            format!("let directory = other::Directory {{ {field}: false }};"),
            1,
        ),
        ("elsewhere in named file", site, format!("{literal} fn {field}() {{}}"), 1),
        ("other file", other, literal, 1),
        ("other record", site, format!("let directory = other::Directory {{ {field}: false }};"), 1),
        ("other qualifier", site, format!("let directory = other_smith::Directory {{ {field}: false }};"), 1),
        (
            "nested record",
            site,
            format!("let directory = smith::Directory {{ nested: Other {{ {field}: false }} }};"),
            1,
        ),
        ("quoted prefix", site, format!("let text = \"smith::Directory {{ {field}: false }}\";"), 1),
    ];
    for (case, path, source, count) in cases {
        let actual = vocabulary_matches(path, &source, core::slice::from_ref(&field));
        let expected = vec![format!("{}:1: {field}", path.display()); count];
        assert_eq!(actual, expected, "{case}");
    }
}
