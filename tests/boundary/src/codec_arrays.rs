//! Generated codecs name widths, not schema counts (temper's draft/archive/codec-shape.md, 6.1).

use std::{fs, path::Path, process::Command};

use syn::visit::Visit;

use crate::may_have_counted_arrays;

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
    if !may_have_counted_arrays(source) {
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
pub fn findings(root: &Path) -> Vec<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z", "--", "*.rs"])
        .output()
        .expect("list tracked codecs");
    assert!(output.status.success(), "git ls-files: {}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    let mut failures = Vec::new();
    for raw in output.stdout.split(|byte| *byte == 0).filter(|path| !path.is_empty()) {
        let path = std::str::from_utf8(raw).expect("tracked path is UTF-8");
        if path.contains("/src/generated/") || path.starts_with("skein/tests/codec/src/") {
            let source = fs::read_to_string(root.join(path)).unwrap_or_else(|why| panic!("{path}: {why}"));
            let count = counted_arrays(&source);
            if count != 0 {
                failures
                    .push(format!("{path}: {count} array types count schema items; only [u8; N] widths are permitted"));
            }
        }
    }
    failures
}
