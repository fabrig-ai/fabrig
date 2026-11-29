//! Rules for workspace feature unification (tools/crates/design.md, 3.3).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// A set of Cargo features.
pub type Features = BTreeSet<String>;
type FeatureTable = BTreeMap<String, Features>;

/// The targets whose resolved feature unions are checked.
pub const CONTEXTS: &[&str] = &["x86_64-unknown-linux-gnu", "aarch64-apple-darwin", "wasm32-unknown-unknown"];
const PLATFORM_ENTRIES: &[(&str, &[&str])] =
    &[("rustls", &["wasm32-unknown-unknown"]), ("rustls-std", &["x86_64-unknown-linux-gnu", "aarch64-apple-darwin"])];

/// The named and default features a workspace member asks for.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Request {
    features: Features,
    defaults: bool,
}

/// A resolved package and its feature expansions.
pub struct Package {
    name: String,
    version: String,
    pub features: FeatureTable,
}

/// A member's resolved dependency and its feature request.
pub struct Entry {
    member: String,
    name: String,
    package: String,
    pub request: Request,
}

/// Resolved packages and active workspace dependency entries for a context.
pub struct Metadata {
    pub packages: BTreeMap<String, Package>,
    pub entries: Vec<Entry>,
}

/// A package and its enabled features at one occurrence in `cargo tree`.
pub struct Occurrence {
    package: String,
    features: Features,
}

fn strings(value: &Value) -> Result<Features, String> {
    value
        .as_array()
        .ok_or("expected a string array")?
        .iter()
        .map(|item| item.as_str().map(str::to_owned).ok_or_else(|| "expected a string".to_owned()))
        .collect()
}

fn field<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key].as_str().ok_or_else(|| format!("metadata: missing or invalid {key}"))
}

fn packages(metadata: &Value) -> Result<BTreeMap<String, Package>, String> {
    let mut result = BTreeMap::new();
    for package in metadata["packages"].as_array().ok_or("metadata: no packages array")? {
        let id = field(package, "id")?;
        let features = package["features"]
            .as_object()
            .ok_or_else(|| format!("{id}: no feature table"))?
            .iter()
            .map(|(name, values)| Ok((name.clone(), strings(values)?)))
            .collect::<Result<_, String>>()?;
        let package = Package {
            name: field(package, "name")?.to_owned(),
            version: field(package, "version")?.to_owned(),
            features,
        };
        if result.insert(id.to_owned(), package).is_some() {
            return Err(format!("metadata: duplicate package {id}"));
        }
    }
    Ok(result)
}

fn package<'a>(packages: &'a BTreeMap<String, Package>, id: &str) -> Result<&'a Package, String> {
    packages.get(id).ok_or_else(|| format!("metadata does not hold package {id}"))
}

fn record_entries(
    member: &Value,
    node: &Value,
    packages: &BTreeMap<String, Package>,
    members: &Features,
) -> Result<Vec<Entry>, String> {
    let mut result = Vec::new();
    let mut declared = None;
    for dependency in node["deps"].as_array().ok_or("metadata: no node deps array")? {
        let id = field(dependency, "pkg")?;
        let resolved = package(packages, id)?;
        if members.contains(id) {
            continue;
        }
        let code_name = field(dependency, "name")?;
        let kinds = dependency["dep_kinds"].as_array().ok_or("metadata: no dep_kinds array")?;
        if declared.is_none() {
            let mut index = BTreeMap::new();
            for record in member["dependencies"].as_array().ok_or("metadata: no dependencies array")? {
                let name = match record.get("rename") {
                    Some(Value::String(name)) => name.as_str(),
                    Some(Value::Null) => field(record, "name")?,
                    Some(_) | None => return Err("metadata: invalid dependency rename".to_owned()),
                };
                index
                    .entry((name.replace('-', "_"), field(record, "name")?))
                    .or_insert_with(Vec::new)
                    .push((name, record));
            }
            declared = Some(index);
        }
        let mut found = false;
        let records = declared.as_ref().expect("external dependencies index their declarations");
        for &(name, record) in records.get(&(code_name.to_owned(), resolved.name.as_str())).into_iter().flatten() {
            if !kinds
                .iter()
                .any(|kind| kind.get("kind") == record.get("kind") && kind.get("target") == record.get("target"))
            {
                continue;
            }
            result.push(Entry {
                member: field(member, "name")?.to_owned(),
                name: name.to_owned(),
                package: id.to_owned(),
                request: Request {
                    features: strings(&record["features"])?,
                    defaults: record["uses_default_features"]
                        .as_bool()
                        .ok_or("metadata: invalid uses_default_features")?,
                },
            });
            found = true;
        }
        if !found {
            return Err(format!("{}: no dependency record for {code_name} ({id})", field(member, "name")?));
        }
    }
    Ok(result)
}

/// Read `cargo metadata` for a feature-unification context.
///
/// # Errors
/// The metadata is malformed or does not describe every referenced package or entry.
pub fn metadata(text: &str) -> Result<Metadata, String> {
    let metadata: Value = serde_json::from_str(text).map_err(|why| format!("metadata: {why}"))?;
    let packages = packages(&metadata)?;
    let members = strings(&metadata["workspace_members"])?;
    let nodes = metadata["resolve"]["nodes"].as_array().ok_or("metadata: no resolve nodes")?;
    for node in nodes {
        package(&packages, field(node, "id")?)?;
        for dependency in node["deps"].as_array().ok_or("metadata: no node deps array")? {
            package(&packages, field(dependency, "pkg")?)?;
        }
    }
    let by_id: BTreeMap<_, _> = metadata["packages"]
        .as_array()
        .expect("packages were read")
        .iter()
        .map(|member| Ok((field(member, "id")?, member)))
        .collect::<Result<_, String>>()?;
    let mut by_node = BTreeMap::new();
    for node in nodes {
        by_node.entry(field(node, "id")?).or_insert(node);
    }
    let mut entries = Vec::new();
    for id in &members {
        package(&packages, id)?;
        let member = by_id.get(id.as_str()).ok_or_else(|| format!("metadata: no member {id}"))?;
        let node = by_node.get(id.as_str()).ok_or_else(|| format!("metadata: no resolve node for {id}"))?;
        entries.extend(record_entries(member, node, &packages, &members)?);
    }
    Ok(Metadata { packages, entries })
}

/// The local features covered by a request after expanding the feature table.
#[must_use]
pub fn asked(request: &Request, table: &FeatureTable) -> Features {
    let mut pending: Vec<_> = request.features.iter().cloned().collect();
    if request.defaults {
        pending.push("default".to_owned());
    }
    let mut result = Features::new();
    while let Some(feature) = pending.pop() {
        if feature.starts_with("dep:") || feature.contains("?/") {
            continue;
        }
        let feature = if let Some((dependency, _)) = feature.split_once('/') {
            if !table.contains_key(dependency) {
                continue;
            }
            dependency.to_owned()
        } else {
            feature
        };
        if !result.insert(feature.clone()) {
            continue;
        }
        if let Some(values) = table.get(&feature) {
            pending.extend(values.iter().cloned());
        }
    }
    result
}

/// Read the packages and features in `cargo tree` output for a context.
///
/// # Errors
/// The output is empty or unreadable, or a package or feature does not match the metadata.
pub fn occurrences(text: &str, metadata: &Metadata) -> Result<Vec<Occurrence>, String> {
    let mut by_name = BTreeMap::new();
    for (id, package) in &metadata.packages {
        by_name
            .entry((package.name.as_str(), package.version.as_str()))
            .and_modify(|candidate| *candidate = None)
            .or_insert(Some((id, package)));
    }
    let mut result = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        let line = line.strip_suffix(" (*)").unwrap_or(line);
        let (printed, features) = line.split_once('|').ok_or_else(|| format!("tree: unreadable line {line:?}"))?;
        let (name, version) =
            printed.split_once(" v").ok_or_else(|| format!("tree: unreadable package {printed:?}"))?;
        let version = if let Some((version, source)) = version.split_once(" (") {
            if !source.ends_with(')') || source == ")" {
                return Err(format!("tree: unreadable source {printed:?}"));
            }
            version
        } else {
            version
        };
        let Some(Some((id, package))) = by_name.get(&(name, version)) else {
            return Err(format!("tree: metadata does not hold a unique package {printed}"));
        };
        let features: Features =
            if features.is_empty() { Features::new() } else { features.split(',').map(str::to_owned).collect() };
        if !features.iter().all(|feature| package.features.contains_key(feature)) {
            return Err(format!("tree: unreadable features for {printed}: {features:?}"));
        }
        result.push(Occurrence { package: (*id).clone(), features });
    }
    if result.is_empty() {
        return Err("tree: no occurrences".to_owned());
    }
    Ok(result)
}

/// Inconsistent requests, misused platform entries and missing features in a context.
#[must_use]
pub fn findings(context: &str, metadata: &Metadata, occurrences: &[Occurrence]) -> Vec<String> {
    let mut result = BTreeSet::new();
    let mut unions: BTreeMap<&str, Features> = BTreeMap::new();
    for occurrence in occurrences {
        unions.entry(&occurrence.package).or_default().extend(occurrence.features.iter().cloned());
    }
    let mut requests: BTreeMap<&str, (&str, &Request)> = BTreeMap::new();
    let mut missing_by_request = BTreeMap::new();
    for entry in &metadata.entries {
        if let Some((member, request)) = requests.get(entry.name.as_str()) {
            if *request != &entry.request {
                result.insert(format!(
                    "{context}: entry {}: {member} and {} ask differently (features or defaults)",
                    entry.name, entry.member
                ));
            }
        } else {
            requests.insert(&entry.name, (&entry.member, &entry.request));
        }
        if PLATFORM_ENTRIES.iter().any(|(name, platforms)| *name == entry.name && !platforms.contains(&context)) {
            result.insert(format!("{context}: {} names entry {} outside its platforms", entry.member, entry.name));
        }
        let package = metadata.packages.get(&entry.package).expect("entry package was read");
        let missing = missing_by_request.entry((&entry.package, &entry.request)).or_insert_with(|| {
            let asked = asked(&entry.request, &package.features);
            unions
                .get(entry.package.as_str())
                .map_or_else(Features::new, |union| union.difference(&asked).cloned().collect())
        });
        if !missing.is_empty() {
            result.insert(format!(
                "{context}: entry {}: {} v{} does not ask for {}",
                entry.name,
                package.name,
                package.version,
                missing.iter().cloned().collect::<Vec<_>>().join(",")
            ));
        }
    }
    result.into_iter().collect()
}

/// Missing Cargo settings for workspace-wide feature unification.
#[must_use]
pub fn settings_findings(text: &str) -> Vec<String> {
    let mut table = "";
    let mut settings = BTreeSet::new();
    for line in text.lines() {
        let line = line.split('#').next().expect("a split has at least one part").trim();
        if line.starts_with('[') {
            table = line;
        } else if let Some((key, value)) = line.split_once('=')
            && key.trim() == "feature-unification"
        {
            settings.insert((table, value.trim()));
        }
    }
    [("[unstable]", "true"), ("[resolver]", "\"workspace\"")]
        .into_iter()
        .filter(|setting| !settings.contains(setting))
        .map(|(table, value)| format!(".cargo/config.toml: missing {table} feature-unification = {value}"))
        .collect()
}
