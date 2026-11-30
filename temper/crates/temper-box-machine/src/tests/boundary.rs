//! The box reads its own manifest (temper/docs/design/draft/own-files.md, 3.7).

use skein_lib::List;

fn quoted_value(value: &str) -> Option<&str> {
    let value = value.trim_start();
    let quote = value.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let (name, _) = value.strip_prefix(quote)?.split_once(quote)?;
    Some(name)
}

fn dependency_name<'a>(key: &'a str, value: &'a str) -> &'a str {
    if let Some(fields) = value.trim().strip_prefix('{') {
        for field in fields.split(',') {
            if let Some((key, value)) = field.split_once('=')
                && key.trim().trim_matches(['"', '\'']) == "package"
            {
                return quoted_value(value).expect("the dependency's package name is quoted");
            }
        }
    }
    // Workspace dependencies use `name.workspace = true`.
    key.split('.').next().expect("dependency key").trim().trim_matches(['"', '\''])
}

// Scan the package name and the single-line dependency entries used in crate manifests.
fn scan_manifest(source: &str) -> (Option<&str>, List<&str>) {
    let mut section = "";
    let mut name = None;
    // Each line can name at most one dependency.
    let mut dependencies = List::with_capacity(u32::try_from(source.lines().count()).expect("manifest line count"));
    for line in source.lines() {
        let line = line.split('#').next().expect("manifest line").trim();
        if let Some(table) = line.strip_prefix('[')
            && let Some(table) = table.strip_suffix(']')
        {
            section = table.trim();
        } else if let Some((key, value)) = line.split_once('=') {
            if section == "package" && key.trim() == "name" {
                name = quoted_value(value);
            } else if section == "dependencies"
                || (section.starts_with("target.") && section.ends_with(".dependencies"))
            {
                dependencies.push(dependency_name(key, value)).expect("one dependency per line");
            }
        }
    }
    (name, dependencies)
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the boundary test locates its package's own manifest")]
fn the_box_depends_on_no_temper_crate_but_the_setup() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let source = std::fs::read_to_string(path).expect("read the box's manifest");
    let (name, dependencies) = scan_manifest(&source);
    assert_eq!(name, Some("temper-box-machine"), "the box's package name");
    for &name in dependencies.as_slice() {
        if name.starts_with("temper-") {
            assert_eq!(name, "temper-forge-setup", "no other temper crate");
        }
    }
}

#[test]
fn manifest_scan_names_only_normal_and_target_dependencies() {
    let source = r#"
[package]
name = "box-example"

[dependencies]
renamed = { version = "1", package = "temper-renamed" }

[target.'cfg(target_os = "linux")'.dependencies]
temper-target.workspace = true

[dev-dependencies]
temper-test.workspace = true
"#;
    let (name, dependencies) = scan_manifest(source);
    let expected: &[&str] = &["temper-renamed", "temper-target"];
    assert_eq!(
        (name, dependencies.as_slice()),
        (Some("box-example"), expected),
        "package and normal and target dependencies"
    );
}

fn allowed(path: &str) -> bool {
    let Some(path) = path.trim_start().strip_prefix("::") else {
        return false;
    };
    let path = path.trim_start();
    let (path, names): (&str, &[&str]) = if let Some(path) = path.strip_prefix("machine::") {
        (path, &["BoxKind", "group_file", "parse_group_file", "group_path", "directory", ""])
    } else {
        (
            path,
            &[
                "Steps",
                "Group",
                "Stage",
                "Kind",
                "Step",
                "steps",
                "kinds",
                "FORGE_ARGUMENT",
                "machine::BoxKind",
                "machine",
                "setup_file",
                "fetch::Fetched",
                "sign_in::Source",
                "setup_file::path",
                "setup_file::decode",
                "setup_file::chosen",
                "setup_file::encode",
                "",
            ],
        )
    };
    if let Some(group) = path.strip_prefix('{') {
        let Some(end) = group.find('}') else {
            return false;
        };
        for item in group[..end].split(',') {
            let item = item.trim();
            if !names.contains(&item) {
                return false;
            }
        }
        return true;
    }
    for name in names {
        if name.is_empty() {
            continue;
        }
        if let Some(rest) = path.strip_prefix(name) {
            let rest = rest.trim_start();
            return rest.starts_with(';')
                || rest.starts_with('(')
                || rest.starts_with('{')
                || rest.starts_with(',')
                || rest.starts_with(')')
                || rest.starts_with('>')
                || rest.starts_with("::");
        }
    }
    false
}
fn check_source(source: &str) {
    for (position, _) in source.match_indices("temper_forge_setup") {
        let after = position.checked_add("temper_forge_setup".len()).expect("source position");
        assert!(
            allowed(&source[after..]),
            "the box names only steps, kinds, group files, fetch progress and source outcomes: {}",
            source[position..].lines().next().unwrap()
        );
    }
}
#[test]
fn the_box_names_only_its_setup_contract() {
    let mut pending = List::with_capacity(128);
    pending.push(std::path::PathBuf::from("src")).expect("source directory");
    for index in 0..128 {
        let Some(directory) = pending.get(index).cloned() else {
            break;
        };
        for entry in std::fs::read_dir(directory).expect("read source directory") {
            let path = entry.expect("source entry").path();
            if path.is_dir() {
                pending.push(path).expect("bounded source directories");
            } else if path.extension() == Some(std::ffi::OsStr::new("rs"))
                && path.file_name() != Some(std::ffi::OsStr::new("boundary.rs"))
            {
                check_source(&std::fs::read_to_string(path).expect("read source file"));
            }
        }
    }
}
