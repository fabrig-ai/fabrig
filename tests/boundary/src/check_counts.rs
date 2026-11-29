//! Only the kits can record checks (`skein/docs/design/testing/checks.md`, 1).

use syn::visit::{self, Visit};

use crate::identifier_line;

#[derive(Default)]
struct Tests {
    declares_test: bool,
}

impl<'ast> Visit<'ast> for Tests {
    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        self.declares_test |= item.attrs.iter().any(|attribute| attribute.path().is_ident("test"));
        visit::visit_item_fn(self, item);
    }
}

/// The first line naming the check counter crate in Rust tokens.
#[must_use]
pub fn reference_line(source: &str) -> Option<usize> {
    source.contains("skein_checks").then(|| identifier_line(source, "skein_checks")).flatten()
}

/// Report an unlisted reference or a counter-using kit file that declares a test.
#[must_use]
pub fn finding(path: &str, line: usize, source: &str, listed: bool) -> Option<String> {
    if !listed {
        return Some(format!("{path}:{line}: only listed kit files may use skein_checks"));
    }
    let syntax = syn::parse_file(source).unwrap_or_else(|error| panic!("{path}: {error}"));
    let mut tests = Tests::default();
    tests.visit_file(&syntax);
    tests.declares_test.then(|| format!("{path}:{line}: a kit file that counts cannot also declare a test"))
}
