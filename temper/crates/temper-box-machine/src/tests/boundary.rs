//! The box reads its own manifest (temper/docs/design/draft/own-files.md, 3.7).

use skein_lib::List;

fn check_dependencies(manifest: &toml::Table) {
    if let Some(dependencies) = manifest.get("dependencies")
        && let Some(dependencies) = dependencies.as_table()
    {
        for (key, dependency) in dependencies {
            let name = if let Some(package) = dependency.get("package") {
                package.as_str().expect("the dependency's package name is a string")
            } else {
                key
            };
            if name.starts_with("temper-") {
                assert_eq!(name, "temper-forge-setup", "no other temper crate");
            }
        }
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the boundary test locates its package's own manifest")]
fn the_box_depends_on_no_temper_crate_but_the_setup() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let source = std::fs::read_to_string(path).expect("read the box's manifest");
    let manifest: toml::Table = toml::from_str(&source).expect("parse the box's manifest");
    let package = manifest.get("package").expect("the box's manifest has a package table");
    let name = package.get("name").expect("the box's manifest has a package name");
    assert_eq!(name.as_str(), Some("temper-box-machine"), "the box's package name");

    check_dependencies(&manifest);
    if let Some(targets) = manifest.get("target")
        && let Some(targets) = targets.as_table()
    {
        for target in targets.values() {
            if let Some(target) = target.as_table() {
                check_dependencies(target);
            }
        }
    }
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
