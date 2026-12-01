//! Every test binary's layer, by rule or by table (tools/tiers/layers.md, 7).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::Target;

const TREES: [&str; 5] = ["skein", "smith", "jig", "temper", "hearth"];
const NON_REPLAYING_LAYERS: [&str; 2] = ["real-loop", "end-to-end"];
const LIBRARY_KINDS: [&str; 6] = ["lib", "rlib", "cdylib", "dylib", "staticlib", "proc-macro"];
type Binaries = BTreeMap<String, (Option<String>, bool)>;

/// The gate's list of inputs and their path readers (tools/pre-pr/design.md, 3).
pub const READ_BY_TESTS: &str = ".config/gate/read-by-tests.txt";

fn binary_id(package: &str, target: &Target) -> Result<(String, bool), String> {
    if target.kinds.iter().any(|kind| LIBRARY_KINDS.contains(&kind.as_str())) {
        return Ok((package.to_owned(), true));
    }
    for (kind, prefix) in [("bin", "bin/"), ("test", ""), ("example", "example/"), ("bench", "bench/")] {
        if target.kinds.iter().any(|value| value == kind) {
            let by_rule = kind == "bin";
            return Ok((format!("{package}::{prefix}{}", target.name), by_rule));
        }
    }
    Err(format!("{package} {}: unknown test target kind {:?}", target.name, target.kinds))
}

fn binaries(metadata: &str) -> Result<Binaries, String> {
    let value: serde_json::Value = serde_json::from_str(metadata).map_err(|why| format!("metadata: {why}"))?;
    let root = value["workspace_root"].as_str().ok_or("metadata: no workspace_root string")?;
    let root = Path::new(root);
    if !root.is_absolute() {
        return Err("metadata: workspace_root is not absolute".to_owned());
    }
    let mut binaries = BTreeMap::new();
    for package in crate::packages(metadata)? {
        let relative = package.directory.strip_prefix(root).map_err(|why| format!("{}: {why}", package.name))?;
        let tree = relative.components().next().and_then(|part| part.as_os_str().to_str());
        let tree = tree.filter(|tree| TREES.contains(tree));
        for target in package.targets.iter().filter(|target| target.test) {
            let (id, by_rule) = binary_id(&package.name, target)?;
            binaries.insert(id, (tree.map(str::to_owned), by_rule || tree.is_none()));
        }
    }
    Ok(binaries)
}

/// Path reader declarations that the close cannot select as `--lib` or `--test`.
///
/// # Errors
/// Returns a diagnostic for unreadable Cargo metadata.
pub fn path_reader_findings(metadata: &str, declarations: &str) -> Result<Vec<String>, String> {
    let mut readers = BTreeSet::new();
    for package in crate::packages(metadata)? {
        for target in package.targets.iter().filter(|target| target.test) {
            match target.kinds.first().map(String::as_str) {
                Some("test") => readers.insert(format!("{}::{}", package.name, target.name)),
                Some(kind) if LIBRARY_KINDS.contains(&kind) => readers.insert(package.name.clone()),
                _ => continue,
            };
        }
    }

    let mut findings = Vec::new();
    // Match read_by_tests: universal newlines, then Python's splitlines and split.
    let declarations = declarations.replace("\r\n", "\n");
    let breaks = ['\n', '\r', '\x0b', '\x0c', '\x1c', '\x1d', '\x1e', '\u{85}', '\u{2028}', '\u{2029}'];
    for (index, line) in declarations.split(breaks).enumerate() {
        let fields = line.split_once('#').map_or(line, |(entry, _)| entry);
        let readers_on_line = fields.split(|ch: char| ch.is_whitespace() || ch == '\x1f').filter(|s| !s.is_empty());
        for binary in readers_on_line.skip(1) {
            if !readers.contains(binary) {
                findings.push(format!("{READ_BY_TESTS}:{}: {binary} names no test binary", index + 1));
            }
        }
    }
    Ok(findings)
}

fn layer_names<'a>(table: &'a toml::Table, findings: &mut Vec<String>) -> BTreeSet<&'a str> {
    let Some(values) = table.get("layers").and_then(toml::Value::as_array) else {
        findings.push("layers: expected a list of layer names".to_owned());
        return BTreeSet::new();
    };
    let mut names = BTreeSet::new();
    for value in values {
        if let Some(name) = value.as_str() {
            if !names.insert(name) {
                findings.push(format!("layers: repeated name {name}"));
            }
        } else {
            findings.push("layers: every name must be a string".to_owned());
        }
    }
    if !names.contains("step") {
        findings.push("layers: missing step".to_owned());
    }
    names
}

/// The binaries the slow tiers own by name, which a real pair names but its clause leaves out (section 9.2).
fn another_tiers(id: &str) -> bool {
    let name = id.split_once("::").map_or("", |(_, name)| name);
    ["browser_", "conformance_", "recorded_"].iter().any(|prefix| name.starts_with(prefix))
        || ["live", "live_github"].contains(&name)
}

fn package_of(id: &str) -> &str {
    id.split_once("::").map_or(id, |(package, _)| package)
}

fn real_packages(name: &str, lines: &BTreeSet<&str>, packages: &toml::Table, findings: &mut Vec<String>) {
    let Some(listed) = packages.get(name).and_then(toml::Value::as_array) else {
        findings.push(format!("tools/tiers/packages.toml: no {name} list"));
        return;
    };
    let listed: BTreeSet<&str> = listed.iter().filter_map(toml::Value::as_str).collect();
    let mut built = BTreeSet::new();
    for id in lines.iter().filter(|id| !another_tiers(id)) {
        let package = package_of(id);
        built.insert(package);
        if !listed.contains(package) {
            findings.push(format!("tools/tiers/packages.toml: {name} lacks {package}, which builds {id}"));
        }
    }
    for package in listed.difference(&built) {
        findings.push(format!("tools/tiers/packages.toml: {name} lists {package}, which builds no binary it runs"));
    }
}

/// Each pair's prerequisite binaries in the order the tier runner requires, sorted and unique by package then
/// binary (tools/tiers/design.md, 2.1), so a list the runner would refuse reddens the gate, not after landing.
fn binary_lists(packages: &toml::Table, findings: &mut Vec<String>) {
    let Some(lists) = packages.get("binaries").and_then(toml::Value::as_table) else { return };
    for (pair, list) in lists {
        let records = list.as_array().map(|list| {
            list.iter()
                .map(|record| {
                    let field = |name| record.get(name).and_then(toml::Value::as_str).unwrap_or_default();
                    (field("package"), field("bin"))
                })
                .collect::<Vec<_>>()
        });
        let Some(records) = records else {
            findings.push(format!("tools/tiers/packages.toml: [binaries] {pair} is not a list"));
            continue;
        };
        if !records.windows(2).all(|pair| pair[0] < pair[1]) {
            findings.push(format!("tools/tiers/packages.toml: [binaries] {pair} is not sorted by package then binary"));
        }
    }
}

fn named_binary_ids(profile: &toml::Value) -> BTreeSet<&str> {
    profile
        .get("default-filter")
        .and_then(toml::Value::as_str)
        .unwrap_or_default()
        .split("binary_id(")
        .skip(1)
        .filter_map(|part| part.split_once(')'))
        .filter_map(|(id, _)| id.trim().strip_prefix('=').map(str::trim))
        .filter(|id| !id.is_empty())
        .collect()
}

fn real_profiles(
    table: &toml::Table,
    profiles: Option<&toml::Table>,
    packages: &toml::Table,
    findings: &mut Vec<String>,
) {
    let mut trees: BTreeSet<&str> = TREES.into_iter().collect();
    if let Some(profiles) = profiles {
        trees.extend(profiles.keys().filter_map(|name| name.strip_prefix("real-")));
    }
    for tree in trees {
        let expected: BTreeSet<&str> = table
            .get(tree)
            .and_then(toml::Value::as_table)
            .into_iter()
            .flat_map(|lines| lines.iter())
            .filter(|(_, layer)| layer.as_str().is_some_and(|layer| NON_REPLAYING_LAYERS.contains(&layer)))
            .map(|(id, _)| id.as_str())
            .collect();
        let name = format!("real-{tree}");
        let profile = profiles.and_then(|profiles| profiles.get(&name));
        if expected.is_empty() {
            if profile.is_some() {
                findings.push(format!("{tree}: [profile.{name}] has no real-loop or end-to-end lines"));
            }
            continue;
        }
        let Some(profile) = profile else {
            findings.push(format!("{tree}: missing [profile.{name}]"));
            continue;
        };
        let named = named_binary_ids(profile);
        for id in expected.difference(&named) {
            findings.push(format!("{tree}: [profile.{name}] missing binary_id(={id})"));
        }
        for id in named.difference(&expected) {
            findings.push(format!("{tree}: [profile.{name}] names {id}, not a real-loop or end-to-end line"));
        }
        real_packages(&name, &expected, packages, findings);
    }
}

fn campaign_packages(
    name: &str,
    scope: &str,
    named: &BTreeSet<&str>,
    packages: &toml::Table,
    findings: &mut Vec<String>,
) {
    let expected: BTreeSet<&str> = named.iter().copied().map(package_of).collect();
    match packages.get(name).and_then(toml::Value::as_array) {
        None => findings.push(format!("{scope}: tools/tiers/packages.toml: no {name} list")),
        Some(listed) if listed.iter().map(toml::Value::as_str).eq(expected.iter().copied().map(Some)) => {}
        Some(_) => {
            findings.push(format!("{scope}: tools/tiers/packages.toml: {name} list must hold exactly {expected:?}"));
        }
    }
    if packages.get("binaries").and_then(|lists| lists.get(name)).and_then(toml::Value::as_array).is_none() {
        findings.push(format!("{scope}: tools/tiers/packages.toml: no [binaries] {name} list"));
    }
}

fn campaign_profiles(
    table: &toml::Table,
    layers: &BTreeSet<&str>,
    binaries: &Binaries,
    profiles: &toml::Table,
    packages: &toml::Table,
    findings: &mut Vec<String>,
) {
    for (name, profile) in profiles {
        let Some(tree) = name.strip_prefix("campaign-") else { continue };
        let scope = format!("{tree}: [profile.{name}]");
        if !TREES.contains(&tree) {
            findings.push(format!("{scope} is not a campaign of a known tree"));
            continue;
        }
        let named = named_binary_ids(profile);
        if named.is_empty() {
            findings.push(format!("{scope} names no binary_id(=…)"));
        }
        let lines = table.get(tree).and_then(toml::Value::as_table);
        for id in &named {
            let Some((_, by_rule)) = binaries.get(*id).filter(|(owner, _)| owner.as_deref() == Some(tree)) else {
                findings.push(format!("{scope} names {id}, not a test binary of {tree}"));
                continue;
            };
            if *by_rule {
                continue;
            }
            let layer = lines.and_then(|lines| lines.get(*id)).and_then(toml::Value::as_str);
            match layer.filter(|layer| layers.contains(layer)) {
                Some(layer) if NON_REPLAYING_LAYERS.contains(&layer) => {
                    findings.push(format!("{scope} names {id}, at {layer}, a layer that doesn't replay"));
                }
                Some(_) => {}
                None => findings.push(format!("{scope} names {id}, which has no layer")),
            }
        }
        campaign_packages(name, &scope, &named, packages, findings);
    }
}

/// Check binary placement, package lists and profile filters against the workspace.
///
/// # Errors
/// Returns a diagnostic if Cargo metadata, the nextest configuration or the
/// package map cannot be read. Layer table errors are returned as findings.
pub fn findings(metadata: &str, table: &str, config: &str, packages: &str) -> Result<Vec<String>, String> {
    let binaries = binaries(metadata)?;
    let table: toml::Table = match toml::from_str(table) {
        Ok(table) => table,
        Err(why) => {
            let line = why.span().map_or(1, |span| {
                1 + table.get(..span.start).expect("TOML error span is within its source").matches('\n').count()
            });
            return Ok(vec![format!("table line {line}: {}", why.message())]);
        }
    };
    let mut findings = Vec::new();
    let layers = layer_names(&table, &mut findings);
    let mut seen = BTreeSet::new();
    for (tree, value) in &table {
        if tree == "layers" {
            continue;
        }
        let Some(lines) = value.as_table() else {
            findings.push(format!("{tree}: expected a tree table; only layers and tree tables belong at the top"));
            continue;
        };
        let known_tree = TREES.contains(&tree.as_str());
        if !known_tree {
            findings.push(format!("[{tree}]: not a tree table"));
        }
        for (id, layer) in lines {
            seen.insert(id.as_str());
            let line = format!("[{tree}] {id}");
            match binaries.get(id) {
                None => findings.push(format!("{line}: no test binary in the workspace")),
                Some((_, true)) => findings.push(format!("{line}: placed by rule; remove the line")),
                Some((owner, false)) => {
                    if known_tree && owner.as_deref() != Some(tree) {
                        findings.push(format!("{line}: belongs under [{}]", owner.as_deref().expect("a tree binary")));
                    }
                }
            }
            if let Some(layer) = layer.as_str() {
                if !layers.contains(layer) {
                    findings.push(format!("{line}: unknown layer {layer}"));
                }
            } else {
                findings.push(format!("{line}: layer must be a string"));
            }
        }
    }
    for (id, (tree, by_rule)) in &binaries {
        if !by_rule && !seen.contains(id.as_str()) {
            findings.push(format!("{id}: missing line under [{}]", tree.as_deref().expect("a tree binary")));
        }
    }
    let config: toml::Table = toml::from_str(config).map_err(|why| format!("nextest configuration: {why}"))?;
    let packages: toml::Table = toml::from_str(packages).map_err(|why| format!("package map: {why}"))?;
    binary_lists(&packages, &mut findings);
    let profiles = config.get("profile").and_then(toml::Value::as_table);
    real_profiles(&table, profiles, &packages, &mut findings);
    if let Some(profiles) = profiles {
        campaign_profiles(&table, &layers, &binaries, profiles, &packages, &mut findings);
    }
    findings.sort();
    Ok(findings)
}
