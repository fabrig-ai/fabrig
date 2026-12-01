//! Rules for declared environment names (skein/docs/foundation/cli.md, 5 and 9).

use std::collections::BTreeSet;

use aho_corasick::{AhoCorasick, MatchKind};

pub const TREES: &[(&str, &str)] =
    &[("skein", "SKEIN"), ("smith", "SMITH"), ("jig", "JIG"), ("temper", "TEMPER"), ("hearth", "HEARTH")];

/// Only the heading and the first set line after it belong to the parser.
///
/// # Errors
/// A declared name has no set line or names an unknown set.
pub fn document_entries(text: &str) -> Result<Vec<(&str, &str)>, String> {
    let mut entries = Vec::new();
    let mut pending = None;
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("### `").and_then(|name| name.strip_suffix('`')) {
            if let Some(name) = pending {
                return Err(format!("{name}: no set line"));
            }
            pending = Some(name);
        } else if let Some(set) = line.strip_prefix("- **Set:** ")
            && let Some(name) = pending.take()
        {
            if !["public", "internal", "test"].contains(&set) {
                return Err(format!("{name}: unknown set {set:?}"));
            }
            entries.push((name, set));
        }
    }
    if let Some(name) = pending {
        return Err(format!("{name}: no set line"));
    }
    Ok(entries)
}

/// The owner of a token with a tree prefix and a valid suffix.
#[must_use]
pub fn named_tree<'a>(name: &str, trees: &[(&'a str, &str)]) -> Option<&'a str> {
    trees.iter().find_map(|(tree, prefix)| {
        let suffix = name.strip_prefix(prefix)?.strip_prefix('_')?;
        (!suffix.is_empty()
            && suffix.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_'))
        .then_some(*tree)
    })
}

/// Whether a token names a Rust owner-set constant, not an environment variable.
#[must_use]
pub fn owner_set(word: &str) -> bool {
    ["SKEIN_SET", "SMITH_SET", "JIG_STORE_SET", "JIG_SET"].contains(&word)
}

fn named_set(name: &str) -> &str {
    let suffix = name.split_once('_').map_or("", |(_, suffix)| suffix);
    if suffix.starts_with("INTERNAL_") {
        "internal"
    } else if suffix.starts_with("TEST_") {
        "test"
    } else {
        "public"
    }
}

struct Declaration {
    tree: String,
    name: String,
    set: String,
}

fn word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// One automaton over tree prefixes and declared words, reused across files.
pub struct Matcher<'a> {
    candidates: AhoCorasick,
    trees: &'a [(&'a str, &'a str)],
    declared: BTreeSet<String>,
}

impl<'a> Matcher<'a> {
    /// A declaration that isn't an ASCII word cannot be used as one.
    #[must_use]
    pub fn new(trees: &'a [(&'a str, &'a str)], declared: BTreeSet<String>) -> Self {
        let prefixes = trees.iter().map(|(_, prefix)| format!("{prefix}_"));
        let patterns = prefixes.chain(declared.iter().cloned());
        // An infix that ends first must not hide a declaration starting the word.
        let candidates = AhoCorasick::builder()
            .match_kind(MatchKind::LeftmostFirst)
            .build(patterns.filter(|pattern| !pattern.is_empty() && pattern.bytes().all(word_byte)))
            .expect("the CLI names matcher builds");
        Self { candidates, trees, declared }
    }
}

/// Declarations and the tokens read from source files.
#[derive(Default)]
pub struct Names {
    declarations: Vec<Declaration>,
    pub tokens: BTreeSet<String>,
    pub used: BTreeSet<String>,
}

impl Names {
    /// Record the names declared by this tree's environment document.
    ///
    /// # Errors
    /// A declaration has no set line or names an unknown set.
    pub fn document(&mut self, tree: &str, text: &str) -> Result<(), String> {
        for (name, set) in document_entries(text)? {
            self.declarations.push(Declaration { tree: tree.to_owned(), name: name.to_owned(), set: set.to_owned() });
        }
        Ok(())
    }

    /// The names recorded by [`Self::document`].
    #[must_use]
    pub fn declared(&self) -> BTreeSet<String> {
        self.declarations.iter().map(|entry| entry.name.clone()).collect()
    }

    /// Collect tokens and uses from a source file in one pass.
    pub fn file(&mut self, text: &str, matcher: &Matcher<'_>) {
        let bytes = text.as_bytes();
        // Patterns contain only word bytes. A match cannot cross into the next
        // word, and the first match at a word's start is enough to check it whole.
        for hit in matcher.candidates.find_iter(bytes) {
            let start = hit.start();
            if start > 0 && word_byte(bytes[start - 1]) {
                continue;
            }
            let end = hit.end() + bytes[hit.end()..].iter().take_while(|&&byte| word_byte(byte)).count();
            let word = &text[start..end];
            let token = named_tree(word, matcher.trees).is_some() && !owner_set(word);
            if token && !self.tokens.contains(word) {
                self.tokens.insert(word.to_owned());
            }
            if (token || matcher.declared.contains(word)) && !self.used.contains(word) {
                self.used.insert(word.to_owned());
            }
        }
    }

    /// Undeclared, misdeclared and unused names.
    #[must_use]
    pub fn findings(&self, trees: &[(&str, &str)]) -> Vec<String> {
        let mut findings = BTreeSet::new();
        let declared: BTreeSet<&str> = self.declarations.iter().map(|entry| entry.name.as_str()).collect();
        for token in &self.tokens {
            if !declared.contains(token.as_str()) {
                findings.insert(token.clone());
            }
        }
        for entry in &self.declarations {
            if let Some(tree) = named_tree(&entry.name, trees) {
                if tree != entry.tree {
                    findings.insert(format!("{}: declared under {}, named {tree}", entry.name, entry.tree));
                }
                let set = named_set(&entry.name);
                if set != entry.set {
                    findings.insert(format!("{}: declared {}, named {set}", entry.name, entry.set));
                }
            }
            if !self.used.contains(&entry.name) {
                findings.insert(format!("{}: declared, never read or set", entry.name));
            }
        }
        findings.into_iter().collect()
    }
}
