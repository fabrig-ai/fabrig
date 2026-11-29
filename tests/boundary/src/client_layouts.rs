//! Client versions are frozen (jig/docs/design/protocol/client/versions.md, 1).

use std::{collections::BTreeMap, fmt};

use skein_codec::schema;

/// A version change between two texts of the same client family.
#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    family: String,
    base: u16,
    current: u16,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} version {} moved to {}: client versions are frozen", self.family, self.base, self.current)
    }
}

/// Report a moved version, if the family existed at the base.
#[must_use]
pub fn versions(base_text: Option<&str>, current_text: &str) -> Option<Finding> {
    let base = schema::parse(base_text?.as_bytes()).expect("valid base family");
    let current = schema::parse(current_text.as_bytes()).expect("valid current family");
    assert_eq!(base.spelled(base.family()), current.spelled(current.family()), "compare the same family");
    (base.version() != current.version()).then(|| Finding {
        family: String::from_utf8(current.spelled(current.family()).to_vec()).expect("family name is UTF-8"),
        base: base.version(),
        current: current.version(),
    })
}

fn header(text: &str) -> Option<&str> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty() && !line.starts_with('#'))?;
    let mut words = line.split_whitespace();
    (words.next()? == "family").then(|| words.next()).flatten()
}

/// Collect a family's header and fragments in generator order.
#[must_use]
pub fn family_text(files: &BTreeMap<String, String>, family: &str) -> Option<String> {
    let mut roots = files.iter().filter(|(_, text)| header(text) == Some(family));
    let (name, text) = roots.next()?;
    assert!(roots.next().is_none(), "more than one header for {family}");
    let mut text = text.clone();
    // The client generator concatenates the header file then its part1 fragment
    // (jig/tests/codec-families.rs), without inserting a separator.
    let prefix = format!("{}-part", name.strip_suffix(".schema").expect("schema extension"));
    for (_, fragment) in files.iter().filter(|(name, _)| name.starts_with(&prefix)) {
        text.push_str(fragment);
    }
    Some(text)
}
