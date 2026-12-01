//! Generated codecs name widths, not schema counts (temper's draft/archive/codec-shape.md, 6.1).

use std::path::Path;

use syn::visit::Visit;

use crate::{may_have_counted_arrays, rust_paths, snapshot::Snapshot};

#[derive(Default)]
struct CountedArrays(usize);

impl<'ast> Visit<'ast> for CountedArrays {
    fn visit_type_array(&mut self, array: &'ast syn::TypeArray) {
        let fixed_bytes = if let syn::Type::Path(element) = array.elem.as_ref() {
            element.qself.is_none() && element.path.is_ident("u8")
        } else {
            false
        };
        if !fixed_bytes {
            self.0 += 1;
        }
        syn::visit::visit_type_array(self, array);
    }
}

/// Count schema-sized arrays after the lexical prefilter.
#[must_use]
pub fn counted_arrays(source: &str) -> usize {
    if !source.contains('[') || !source.contains(';') || !may_have_counted_arrays(source) {
        return 0;
    }
    let source = syn::parse_file(source).expect("codec source is valid Rust");
    parsed_counted_arrays(&source)
}

/// Count schema-sized arrays in a parsed file, without a prefilter.
#[must_use]
pub fn parsed_counted_arrays(source: &syn::File) -> usize {
    let mut arrays = CountedArrays::default();
    arrays.visit_file(source);
    arrays.0
}

/// Report schema-sized array types in tracked codecs of the given repository.
#[must_use]
pub fn findings(snapshot: &Snapshot) -> Vec<String> {
    try_findings(snapshot).unwrap_or_else(|error| panic!("{error}"))
}

/// Report schema-sized array types, returning read errors instead of panicking on them.
///
/// # Errors
/// Returns the path and error if a tracked codec cannot be read as UTF-8.
pub fn try_findings(snapshot: &Snapshot) -> Result<Vec<String>, String> {
    let mut failures = Vec::new();
    for path in rust_paths(snapshot) {
        if path.contains("/src/generated/") || path.starts_with("skein/tests/codec/src/") {
            let source = snapshot.text(Path::new(path)).map_err(|why| format!("{path}: {why}"))?;
            let count = counted_arrays(source);
            if count != 0 {
                failures
                    .push(format!("{path}: {count} array types count schema items; only [u8; N] widths are permitted"));
            }
        }
    }
    Ok(failures)
}
