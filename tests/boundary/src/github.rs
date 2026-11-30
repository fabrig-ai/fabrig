//! GitHub's conformance names the facts its design relies on (tools/repository-step/design.md, 3).

use std::collections::BTreeSet;

fn fact_names(doc: &str) -> Result<BTreeSet<&str>, String> {
    let (_, section) = doc.split_once("## 13.").ok_or("GitHub design has no section 13")?;
    let (section, _) = section.split_once("## 14.").ok_or("GitHub design has no section 14")?;
    let mut names: BTreeSet<_> = section.split('`').skip(1).step_by(2).collect();
    names.remove("unchecked");
    names.retain(|name| name.contains('-') && !name.contains('/'));
    names.insert("installation-repository-removal-refusals");
    Ok(names)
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

/// Compare the section's facts with the cases in `NAMES`, once each.
///
/// # Errors
/// Returns a diagnostic if a section or array cannot be read, the sets differ,
/// or `NAMES` contains duplicates.
pub fn check_fact_names(doc: &str, source: &str) -> Result<(), String> {
    let facts = fact_names(doc)?;
    let cases = case_names(source)?;
    let mut names = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    for name in &cases {
        if !names.insert(name.as_str()) {
            duplicates.insert(name.as_str());
        }
    }
    let missing_cases: BTreeSet<_> = facts.difference(&names).collect();
    let missing_facts: BTreeSet<_> = names.difference(&facts).collect();
    if missing_cases.is_empty() && missing_facts.is_empty() && duplicates.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "facts missing from NAMES: {missing_cases:?}; names missing from section 13: {missing_facts:?}; duplicate NAMES entries: {duplicates:?}"
        ))
    }
}
