//! Current family texts are embedded only by their public owner constants
//! (skein/docs/design/data/codec/golden.md, section 1).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use syn::buffer::{Cursor, TokenBuffer};
use syn::visit::Visit;

use crate::schema_includes;

fn normalized(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => assert!(result.pop(), "schema path stays in the repository"),
            Component::CurDir => (),
            Component::Normal(_) | Component::RootDir | Component::Prefix(_) => result.push(part),
        }
    }
    result
}

// A schema may be exposed by its codec when tests cannot link its owner.
// Translation rows for the same schema add to its allowed files.
/// Map schema texts in a merge list to the source files allowed to embed them.
#[must_use]
pub fn owners(list: &str) -> BTreeMap<PathBuf, Vec<PathBuf>> {
    let mut owners = BTreeMap::<_, Vec<PathBuf>>::new();
    for line in list.lines() {
        let mut paths = line.split('#').next().expect("before comment").split_whitespace();
        let Some(module) = paths.next() else { continue };
        let codec = module.split("/src/").next().expect("codec crate");
        for schema in paths {
            // Translation rows end in maps, which are not embedded schema texts.
            if Path::new(schema).extension().is_some_and(|extension| extension == "maps") {
                continue;
            }
            let owner = schema.split("/schema/").next().expect("schema owner");
            let allowed = owners.entry(PathBuf::from(schema)).or_default();
            for file in [
                Path::new(owner).join("src/lib.rs"),
                Path::new(codec).join("src/lib.rs"),
                Path::new(owner).join("src/owner_set.rs"),
            ] {
                if !allowed.contains(&file) {
                    allowed.push(file);
                }
            }
        }
    }
    owners
}

struct Embeds<'a> {
    file: &'a Path,
    owners: &'a BTreeMap<PathBuf, Vec<PathBuf>>,
    source: &'a str,
    inputs: std::vec::IntoIter<(&'a str, usize)>,
    constant: Option<String>,
    at_root: bool,
    seen: Vec<PathBuf>,
    failures: Vec<String>,
}

impl Embeds<'_> {
    fn include(&mut self) {
        let (input, offset) = self.inputs.next().expect("token and syntax walks see the same literal include");
        let literal = syn::parse_str::<syn::LitStr>(input).expect("a string token");
        let line = self.source[..offset].bytes().filter(|byte| *byte == b'\n').count() + 1;
        let schema = normalized(&self.file.parent().expect("source parent").join(literal.value()));
        let Some(owners) = self.owners.get(&schema) else { return };
        let allowed = self.constant.as_deref().is_some_and(|name| {
            if self.file.ends_with("src/owner_set.rs") {
                name == "STORE_FAMILIES" || name == "OWNER_SET"
            } else {
                name == "SCHEMA" || name.ends_with("_SCHEMA")
            }
        });
        if allowed && owners.iter().any(|owner| owner == self.file) {
            self.seen.push(schema);
        } else {
            self.failures.push(format!(
                "{}:{line}: {} must be embedded only in its owner's public schema constant",
                self.file.display(),
                schema.display()
            ));
        }
    }

    // Visit tokens too: includes inside concat!, family! and macro_rules! are
    // not expressions in syn's tree. Comments and string contents are not tokens.
    fn tokens(&mut self, mut tokens: Cursor<'_>) {
        while !tokens.eof() {
            if let Some((name, after_name)) = tokens.ident()
                && name == "include_str"
                && let Some((punctuation, after_bang)) = after_name.punct()
                && punctuation.as_char() == '!'
                && let Some((group, _, _, after_group)) = after_bang.any_group()
            {
                if syn::parse2::<syn::LitStr>(group.token_stream()).is_ok() {
                    self.include();
                } else {
                    self.tokens(group);
                }
                tokens = after_group;
            } else if let Some((group, _, _, after_group)) = tokens.any_group() {
                self.tokens(group);
                tokens = after_group;
            } else {
                tokens = tokens.token_tree().expect("nonempty cursor").1;
            }
        }
    }
}

impl<'ast> Visit<'ast> for Embeds<'_> {
    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        let previous = self.constant.take();
        if self.at_root && matches!(item.vis, syn::Visibility::Public(_)) {
            self.constant = Some(item.ident.to_string());
        }
        syn::visit::visit_item_const(self, item);
        self.constant = previous;
    }

    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        let previous = self.at_root;
        self.at_root = false;
        syn::visit::visit_item_mod(self, item);
        self.at_root = previous;
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        let previous = self.at_root;
        self.at_root = false;
        syn::visit::visit_item_fn(self, item);
        self.at_root = previous;
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if mac.path.is_ident("include_str") && syn::parse2::<syn::LitStr>(mac.tokens.clone()).is_ok() {
            self.include();
        } else {
            let tokens = TokenBuffer::new2(mac.tokens.clone());
            self.tokens(tokens.begin());
        }
    }
}

/// Collect allowed embeds and findings from a Rust source file.
#[must_use]
pub fn inspect(file: &Path, source: &str, owners: &BTreeMap<PathBuf, Vec<PathBuf>>) -> (Vec<PathBuf>, Vec<String>) {
    let syntax = syn::parse_file(source).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
    let mut embeds = Embeds {
        file,
        owners,
        source,
        inputs: schema_includes(source).into_iter(),
        constant: None,
        at_root: true,
        seen: Vec::new(),
        failures: Vec::new(),
    };
    embeds.visit_file(&syntax);
    (embeds.seen, embeds.failures)
}
