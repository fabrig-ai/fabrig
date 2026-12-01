//! A world's library is its own (skein/docs/design/testing/layout.md, 1): no package
//! depends on a package under skein/tests/, and no #[path] leaves its package.
//! Exclusions name ignored functions of their tree (skein/docs/design/testing/sweeps.md, 5).
//! One tracked-source walk feeds every source rule (tools/crates/design.md, 3).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::Value;
use syn::visit::Visit;

use crate::{exclusion_scenarios, normalized, rust_paths, snapshot::Snapshot};

struct Dependency {
    name: String,
    directory: PathBuf,
    dev: bool,
}

/// Workspace package and path-dependency data for the world rules.
pub struct Package {
    name: String,
    pub directory: PathBuf,
    dependencies: Vec<Dependency>,
}

/// Read package and path dependency directories from Cargo metadata.
#[must_use]
pub fn packages(metadata: &str) -> Vec<Package> {
    let metadata: Value = serde_json::from_str(metadata).expect("cargo metadata is JSON");
    let root = Path::new(metadata["workspace_root"].as_str().expect("metadata workspace_root"));
    metadata["packages"]
        .as_array()
        .expect("metadata packages")
        .iter()
        .map(|package| Package {
            name: package["name"].as_str().expect("package name").to_owned(),
            directory: normalized(
                Path::new(package["manifest_path"].as_str().expect("manifest path"))
                    .parent()
                    .expect("manifest directory")
                    .strip_prefix(root)
                    .expect("workspace package"),
            ),
            dependencies: package["dependencies"]
                .as_array()
                .expect("package dependencies")
                .iter()
                .filter_map(|dependency| {
                    let path = Path::new(dependency["path"].as_str()?);
                    Some(Dependency {
                        name: dependency["name"].as_str().expect("dependency name").to_owned(),
                        directory: normalized(path.strip_prefix(root).unwrap_or(path)),
                        dev: dependency["kind"].as_str() == Some("dev"),
                    })
                })
                .collect(),
        })
        .collect()
}

/// Report dependencies on Skein world packages from outside the world.
#[must_use]
pub fn world_edges(packages: &[Package]) -> Vec<String> {
    let mut failures = Vec::new();
    for package in packages {
        for dependency in &package.dependencies {
            if dependency.directory.starts_with("skein/tests")
                && !(dependency.dev && dependency.directory == package.directory)
            {
                failures.push(format!("{} -> {}: {}", package.name, dependency.name, dependency.directory.display()));
            }
        }
    }
    failures.sort();
    failures.dedup();
    failures
}

#[derive(Default)]
struct SeamPaths(bool);

impl<'ast> Visit<'ast> for SeamPaths {
    fn visit_path(&mut self, path: &'ast syn::Path) {
        let mut segments = path.segments.iter();
        self.0 |= segments.next().is_some_and(|segment| segment.ident == "skein_forge_connection")
            && segments.next().is_some_and(|segment| segment.ident == "seam");
        syn::visit::visit_path(self, path);
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.0 |= seam_use(&item.tree, "");
    }
}

fn seam_use(tree: &syn::UseTree, prefix: &str) -> bool {
    match tree {
        syn::UseTree::Path(path) => {
            let prefix = format!("{prefix}{}::", path.ident);
            prefix == "skein_forge_connection::seam::" || seam_use(&path.tree, &prefix)
        }
        syn::UseTree::Name(name) => format!("{prefix}{}", name.ident) == "skein_forge_connection::seam",
        syn::UseTree::Rename(rename) => format!("{prefix}{}", rename.ident) == "skein_forge_connection::seam",
        syn::UseTree::Group(group) => group.items.iter().any(|item| seam_use(item, prefix)),
        syn::UseTree::Glob(_) => false,
    }
}

#[derive(Default)]
struct Paths(Vec<String>);

impl<'ast> Visit<'ast> for Paths {
    fn visit_attribute(&mut self, attribute: &'ast syn::Attribute) {
        if attribute.path().is_ident("path") {
            let value = &attribute.meta.require_name_value().expect("path attribute has a value").value;
            if let syn::Expr::Lit(value) = value
                && let syn::Lit::Str(path) = &value.lit
            {
                self.0.push(path.value());
            } else {
                panic!("path attribute has a string value");
            }
        }
    }
}

#[derive(Default)]
struct Ignored(BTreeSet<String>);

impl Ignored {
    fn function(&mut self, attributes: &[syn::Attribute], name: &syn::Ident) {
        if attributes.iter().any(|attribute| attribute.path().is_ident("ignore")) {
            self.0.insert(name.to_string().trim_start_matches("r#").to_owned());
        }
    }
}

impl<'ast> Visit<'ast> for Ignored {
    fn visit_item_fn(&mut self, function: &'ast syn::ItemFn) {
        self.function(&function.attrs, &function.sig.ident);
        syn::visit::visit_item_fn(self, function);
    }

    fn visit_impl_item_fn(&mut self, function: &'ast syn::ImplItemFn) {
        self.function(&function.attrs, &function.sig.ident);
        syn::visit::visit_impl_item_fn(self, function);
    }

    fn visit_trait_item_fn(&mut self, function: &'ast syn::TraitItemFn) {
        self.function(&function.attrs, &function.sig.ident);
        syn::visit::visit_trait_item_fn(self, function);
    }
}

/// Whether `source` may hold an attribute named `name`: `#`, an optional `!`, `[`
/// and the name, with any whitespace between, as the parser reads one. A comment
/// or a string that spells one only costs a parse.
fn may_hold_attribute(source: &str, name: &str) -> bool {
    source.match_indices('#').any(|(at, _)| {
        let rest = source.get(at + 1..).unwrap_or_default().trim_start();
        let rest = rest.strip_prefix('!').map_or(rest, str::trim_start);
        rest.strip_prefix('[')
            .and_then(|inner| inner.trim_start().strip_prefix(name))
            .is_some_and(|after| !after.starts_with(|next: char| next == '_' || next.is_alphanumeric()))
    })
}

fn source_tree(path: &Path) -> Option<&'static str> {
    ["skein", "smith", "jig", "temper", "hearth"].into_iter().find(|tree| path.starts_with(tree))
}

struct Scenario {
    file: PathBuf,
    line: usize,
    tree: &'static str,
    name: String,
}

/// Source findings and read and parse counts from one walk.
#[derive(Default)]
pub struct Walk {
    pub failures: Vec<String>,
    pub read: usize,
    pub parsed: usize,
    ignored: BTreeSet<(&'static str, String)>,
}

impl Walk {
    fn source(
        &mut self,
        root: &Path,
        path: &Path,
        source: &str,
        manifests: &BTreeSet<PathBuf>,
        exclusions: Option<&BTreeMap<&str, BTreeSet<&str>>>,
    ) {
        let seam = !path.starts_with("skein/crates/skein-forge-connection")
            && !path.starts_with("skein/tests/forge/machine")
            && source.contains("skein_forge_connection")
            && (exclusions.is_none() || source.contains("seam"));
        let paths = path.starts_with("skein") && may_hold_attribute(source, "path");
        let tree = source_tree(path).filter(|tree| {
            exclusions
                .is_none_or(|names| names.get(tree).is_some_and(|names| names.iter().any(|name| source.contains(name))))
                && may_hold_attribute(source, "ignore")
        });
        if !seam && !paths && tree.is_none() {
            return;
        }
        let parsed = syn::parse_file(source).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
        self.parsed += 1;
        if let Some(tree) = tree {
            let mut ignored = Ignored::default();
            ignored.visit_file(&parsed);
            self.ignored.extend(ignored.0.into_iter().map(|name| (tree, name)));
        }
        if seam {
            let mut seam = SeamPaths::default();
            seam.visit_file(&parsed);
            if seam.0 {
                self.failures.push(format!("{}: seam is private to skein-forge-machine-world", path.display()));
            }
        }
        if paths {
            let mut paths = Paths::default();
            paths.visit_file(&parsed);
            let absolute = root.join(path);
            let parent = absolute.parent().expect("source directory");
            let package = parent
                .ancestors()
                .find(|directory| manifests.contains(&directory.join("Cargo.toml")))
                .expect("Rust source has a package");
            for target in paths.0 {
                let resolved = normalized(&parent.join(&target));
                if !resolved.starts_with(package) {
                    self.failures.push(format!(
                        "{}: #[path = {target:?}] leaves {}",
                        path.display(),
                        package.strip_prefix(root).expect("package under root").display(),
                    ));
                }
            }
        }
    }
}

/// Check seam paths, package-local module paths and ignored exclusions in one source walk.
#[must_use]
pub fn walk(snapshot: &Snapshot) -> Walk {
    try_walk(snapshot).unwrap_or_else(|error| panic!("{error}"))
}

/// Check the world rules in one walk, returning read errors instead of panicking on them.
///
/// # Errors
/// Returns the path and error if a tracked Rust file cannot be read as UTF-8.
pub fn try_walk(snapshot: &Snapshot) -> Result<Walk, String> {
    scan(snapshot, true)
}

/// The fixture's reference walk, without the seam and exclusion-name prefilters.
#[must_use]
pub fn walk_unfiltered(snapshot: &Snapshot) -> Walk {
    scan(snapshot, false).unwrap_or_else(|error| panic!("{error}"))
}

fn scan(snapshot: &Snapshot, filtered: bool) -> Result<Walk, String> {
    let root = snapshot.root();
    let manifests = snapshot
        .paths()
        .iter()
        .map(Path::new)
        .filter(|path| path.file_name().is_some_and(|name| name == "Cargo.toml"))
        .map(|path| root.join(path))
        .collect();
    let mut sources = Vec::new();
    let mut scenarios = Vec::new();
    for path in rust_paths(snapshot) {
        let file = Path::new(path);
        let source = snapshot.text(file).map_err(|why| format!("{path}: {why}"))?;
        if let Some(tree) = source_tree(file)
            && !file.starts_with("skein/testing/skein-world")
            && !file.starts_with("skein/tests/world")
        {
            scenarios.extend(exclusion_scenarios(source).into_iter().map(|(name, line)| Scenario {
                file: file.to_owned(),
                line,
                tree,
                name,
            }));
        }
        sources.push((file, source));
    }
    let mut exclusions = BTreeMap::<_, BTreeSet<_>>::new();
    for scenario in &scenarios {
        exclusions.entry(scenario.tree).or_default().insert(scenario.name.as_str());
    }
    let mut walk = Walk { read: sources.len(), ..Walk::default() };
    for (file, source) in sources {
        walk.source(root, file, source, &manifests, filtered.then_some(&exclusions));
    }
    for scenario in scenarios {
        if !walk.ignored.contains(&(scenario.tree, scenario.name.clone())) {
            walk.failures.push(format!(
                "{}:{}: exclusion names {}, no #[ignore]d function of {}",
                scenario.file.display(),
                scenario.line,
                scenario.name,
                scenario.tree,
            ));
        }
    }
    walk.failures.sort();
    Ok(walk)
}
