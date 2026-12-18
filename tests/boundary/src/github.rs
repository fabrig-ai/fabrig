//! GitHub's conformance names the facts its design relies on (tools/repository-step/design.md, 3).

use std::collections::BTreeSet;

/// The names of the fact list: one per line, past blank lines and `#` comments.
fn fact_names(list: &str) -> Result<Vec<&str>, String> {
    list.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|name| {
            if name.contains(char::is_whitespace) {
                Err(format!("fact list: a line holds more than one name: {name:?}"))
            } else {
                Ok(name)
            }
        })
        .collect()
}

/// The names as a set, and those named more than once.
fn duplicates<'a>(names: impl IntoIterator<Item = &'a str>) -> (BTreeSet<&'a str>, BTreeSet<&'a str>) {
    let mut seen = BTreeSet::new();
    let mut twice = BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            twice.insert(name);
        }
    }
    (seen, twice)
}

fn case_names(source: &str) -> Result<Vec<String>, String> {
    let source = syn::parse_file(source).map_err(|why| format!("cannot parse cases.rs: {why}"))?;
    let names = source.items.iter().find_map(|item| {
        if let syn::Item::Const(item) = item
            && item.ident == "NAMES"
        {
            return Some(item.expr.as_ref());
        }
        None
    });
    let Some(syn::Expr::Reference(names)) = names else {
        return Err("cases.rs: expected a NAMES constant borrowing an array".into());
    };
    let syn::Expr::Array(array) = names.expr.as_ref() else {
        return Err("cases.rs: expected a NAMES constant borrowing an array".into());
    };
    array
        .elems
        .iter()
        .map(|expr| {
            if let syn::Expr::Lit(literal) = expr
                && let syn::Lit::Str(name) = &literal.lit
            {
                return Ok(name.value());
            }
            Err("cases.rs: NAMES must contain only string literals".into())
        })
        .collect()
}

/// Compare the fact list's names with the cases in `NAMES`, once each.
///
/// # Errors
/// Returns a diagnostic if the list or the array cannot be read, the sets
/// differ, or either names an entry twice.
pub fn check_fact_names(list: &str, source: &str) -> Result<(), String> {
    let (facts, duplicate_facts) = duplicates(fact_names(list)?);
    let cases = case_names(source)?;
    let (names, duplicate_cases) = duplicates(cases.iter().map(String::as_str));
    let missing_cases: BTreeSet<_> = facts.difference(&names).collect();
    let missing_facts: BTreeSet<_> = names.difference(&facts).collect();
    if missing_cases.is_empty() && missing_facts.is_empty() && duplicate_cases.is_empty() && duplicate_facts.is_empty()
    {
        Ok(())
    } else {
        Err(format!(
            "facts missing from NAMES: {missing_cases:?}; names missing from the fact list: {missing_facts:?}; duplicate NAMES entries: {duplicate_cases:?}; duplicate fact list entries: {duplicate_facts:?}"
        ))
    }
}
