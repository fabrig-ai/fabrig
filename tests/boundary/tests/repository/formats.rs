//! Released format fixtures keep their paths and bytes
//! (temper/docs/design/protocol/configuration/file-formats.md, 7).

use std::{fs, io, path::Path};

use fabrig_boundary::formats::{FORMATS, Files, check, git, history_base};
use skein_scratch::paths;

fn landed(root: &Path, base: &str) -> Files {
    let mut args = vec!["ls-tree", "-r", "--name-only", "-z", base, "--"];
    args.extend(FORMATS);
    let listed = git(root, &args).expect("list landed fixtures");
    listed
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| {
            let path = std::str::from_utf8(path).expect("Git path is UTF-8");
            let bytes = git(root, &["show", &format!("{base}:{path}")]).expect("read landed fixture bytes");
            (path.to_owned(), bytes)
        })
        .collect()
}

fn read_fixture(root: &Path, name: &str) -> io::Result<Option<Vec<u8>>> {
    let mut path = root.to_path_buf();
    let mut parts = Path::new(name).components().peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        let kind = match path.symlink_metadata() {
            Ok(metadata) => metadata.file_type(),
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(why) => return Err(why),
        };
        if parts.peek().is_some() {
            if !kind.is_dir() {
                return Ok(None);
            }
        } else if kind.is_file() {
            return fs::read(path).map(Some);
        } else if kind.is_symlink() {
            // Git stores the link's target path as its bytes, not the file it points to.
            return fs::read_link(path).map(|target| Some(target.as_os_str().as_encoded_bytes().to_vec()));
        }
    }
    Ok(None)
}

fn current(root: &Path, base: &Files) -> Files {
    // Only landed paths need reading; additions are unrestricted by this check.
    base.keys()
        .filter_map(|path| {
            read_fixture(root, path)
                .unwrap_or_else(|why| panic!("{path}: read current fixture: {why}"))
                .map(|bytes| (path.clone(), bytes))
        })
        .collect()
}

#[test]
fn released_format_fixtures_are_frozen() {
    let root = paths::workspace();
    let base = history_base(&root, true, "format fixture");
    let landed = landed(&root, &base);
    let failures = check(&landed, &current(&root, &landed));
    assert!(failures.is_empty(), "base {base}:\n{}", failures.join("\n"));
}
