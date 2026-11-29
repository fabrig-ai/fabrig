//! The browser tier's static host (temper/docs/design/client/web/testing.md, 3;
//! temper/docs/design/playground.md, 7), with its table and front
//! (temper/docs/design/testing/tools.md, 3 and 4).
use skein_shell::{Argument, Command, Front, Reach, Set, Table};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
    process::ExitCode,
};

const SERVE: Command = Command {
    reach: Reach::Words(&[]),
    set: Set::Internal,
    forms: &["OUT"],
    line: "Serve the playground's bundle as static files with its headers.",
    arguments: &[Argument { shown: "OUT", line: "The built playground's output directory." }],
    settings: &[],
    switches: &[],
    variables: &[],
    notes: "",
};

/// The static host's command line (temper/docs/design/testing/tools.md, 4).
pub const TABLE: Table = Table {
    binary: "temper-playground-serve",
    line: "the browser tier's static host for the playground's bundle.",
    version: "",
    commit: "",
    commands: &[SERVE],
    settings: &[],
    variables: &[],
    more: "Read temper/docs/design/playground.md, section 7.",
};

const HEAD_BYTES: usize = 8192;
const HEAD_END: &[u8] = b"\r\n\r\n";

fn read_head<'a>(reader: &mut impl Read, head: &'a mut [u8; HEAD_BYTES]) -> io::Result<Option<&'a [u8]>> {
    let mut filled: usize = 0;
    while filled < head.len() {
        let read = reader.read(&mut head[filled..])?;
        if read == 0 {
            return Ok(None);
        }
        // Only these starts could use the new bytes, including a terminator split across reads.
        let from = filled.saturating_sub(HEAD_END.len() - 1);
        filled += read;
        if let Some(at) = head[from..filled].windows(HEAD_END.len()).position(|bytes| bytes == HEAD_END) {
            return Ok(Some(&head[..from + at + HEAD_END.len()]));
        }
    }
    // At the bound the host interprets only the head prefix, without another read.
    Ok(Some(head))
}

/// Read the bundle's `path-prefix*: Header-Name: value` lines and return a field lookup.
/// A longer matching prefix overrides a field from a shorter one.
pub fn headers(text: &str) -> impl Fn(&str) -> BTreeMap<String, String> + use<> {
    let mut headers: Vec<(String, String, String)> = Vec::new();
    for line in text.lines() {
        let (path, field) = line.split_once(": ").expect("header path");
        let (name, value) = field.split_once(": ").expect("header value");
        assert!(!name.contains(['\r', '\n']) && !value.contains(['\r', '\n']));
        headers.push((path.strip_suffix('*').expect("header wildcard").into(), name.into(), value.into()));
    }
    headers.sort_by_key(|(prefix, _, _)| prefix.len());
    move |path| {
        let mut fields = BTreeMap::new();
        for (prefix, name, value) in &headers {
            if path.starts_with(prefix) {
                fields.insert(name.clone(), value.clone());
            }
        }
        fields
    }
}

struct Host<F> {
    root: PathBuf,
    fields_for: F,
}

fn open_host(root: &Path) -> io::Result<Host<impl Fn(&str) -> BTreeMap<String, String> + use<>>> {
    let root = root.canonicalize()?;
    let fields_for = headers(&fs::read_to_string(root.join("headers"))?);
    Ok(Host { root, fields_for })
}

impl<F: Fn(&str) -> BTreeMap<String, String>> Host<F> {
    fn file(&self, path: &str) -> io::Result<PathBuf> {
        // Bundle names are literal file names; refuse escaped separators and traversal too.
        if !path.starts_with('/')
            || path.contains(['%', '\\', '\0'])
            || Path::new(path).components().any(|part| matches!(part, Component::ParentDir))
        {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        let relative = path.strip_prefix("/bundle/").unwrap_or("index.html");
        let file = self.root.join(relative).canonicalize()?;
        if !file.starts_with(&self.root) || !file.is_file() {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(file)
    }

    fn serve(&self, stream: &mut TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(std::time::Duration::from_secs(1)))?;
        let mut buffer = [0; HEAD_BYTES];
        let Some(head) = read_head(stream, &mut buffer)? else { return Ok(()) };
        let text = String::from_utf8_lossy(head);
        let mut words = text.split_whitespace();
        let method = words.next().unwrap_or("");
        let path = words.next().unwrap_or("/").split('?').next().expect("path");
        let mut fields = (self.fields_for)(path);
        let (status, body, content_type) = if matches!(method, "GET" | "HEAD") {
            match self.file(path) {
                Ok(file) => {
                    let body = fs::read(&file)?;
                    ("200 OK", body, mime(&file))
                }
                Err(why) => {
                    let status = if why.kind() == io::ErrorKind::NotFound { "404 Not Found" } else { "403 Forbidden" };
                    (status, Vec::new(), "text/plain")
                }
            }
        } else {
            fields.insert("Allow".into(), "GET, HEAD".into());
            ("405 Method Not Allowed", Vec::new(), "text/plain")
        };
        write!(
            stream,
            "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\nContent-Type: {content_type}\r\n",
            body.len()
        )?;
        for (name, value) in fields {
            write!(stream, "{name}: {value}\r\n")?;
        }
        stream.write_all(b"\r\n")?;
        if method != "HEAD" {
            stream.write_all(&body)?;
        }
        Ok(())
    }
}

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        Some("webmanifest") => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

/// Capture the arguments once and answer through the table before opening a host.
pub fn main(version: &'static str, commit: &'static str) -> ExitCode {
    #[expect(
        clippy::disallowed_methods,
        reason = "the binary's capture: temper-playground-serve's arguments, once (skein/docs/foundation/cli.md, 6)"
    )]
    let arguments = skein_shell::arguments();
    match (Table { version, commit, ..TABLE }).front(&arguments) {
        Front::Print(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Front::Refuse(text) => {
            eprint!("{text}");
            ExitCode::from(2)
        }
        Front::Run { command, rest } => {
            let root = match rest {
                [] => return refuse(command, "OUT is not given"),
                [root] => root,
                [_, _, ..] => return refuse(command, "expected one OUT"),
            };
            if root.starts_with(b"-") {
                return refuse(command, &format!("no flag {}", String::from_utf8_lossy(root)));
            }
            match serve(Path::new(std::ffi::OsStr::from_bytes(root))) {
                Ok(()) => ExitCode::SUCCESS,
                Err(why) => {
                    eprintln!("temper-playground-serve: {why}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

fn refuse(command: &Command, why: &str) -> ExitCode {
    eprint!("{}", TABLE.refusal(command, why));
    ExitCode::from(2)
}

fn serve(root: &Path) -> io::Result<()> {
    let host = open_host(root)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    println!("http://{}/", listener.local_addr()?);
    io::stdout().flush()?;
    for stream in listener.incoming() {
        if let Err(why) = host.serve(&mut stream?) {
            eprintln!("temper-playground-serve: {why}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{HEAD_BYTES, TABLE, open_host, read_head};
    use std::{fs, io::Read, os::unix::fs::symlink};

    #[test]
    fn the_reference_documents_match_the_table() {
        let write = temper_test_env::rewrite();
        let directory = skein_scratch::paths::tree().join("docs/design/cli");
        for (name, rendered) in [
            ("temper-playground-serve-args.md", TABLE.arguments_document()),
            ("temper-playground-serve-env.md", TABLE.environment_document(&[&TABLE])),
        ] {
            let path = directory.join(name);
            if write {
                fs::create_dir_all(&directory).expect("reference directory");
                fs::write(&path, &rendered).expect("write table reference");
            } else {
                assert_eq!(
                    fs::read_to_string(&path).expect("table reference"),
                    rendered,
                    "{name}; regenerate with SKEIN_CODEGEN_WRITE=1 and this test"
                );
            }
        }
    }

    #[test]
    fn the_head_ends_at_a_terminator_split_across_reads() {
        let mut reads = b"GET / HTTP/1.1\r\n\r".as_slice().chain(b"\nbody".as_slice());
        let mut buffer = [0; HEAD_BYTES];
        assert_eq!(read_head(&mut reads, &mut buffer).expect("head read"), Some(b"GET / HTTP/1.1\r\n\r\n".as_slice()));
    }

    #[test]
    fn a_byte_past_the_head_bound_is_not_read() {
        let mut bytes = [b'a'; HEAD_BYTES + 1];
        for (byte, end) in bytes[HEAD_BYTES - 3..].iter_mut().zip(*b"\r\n\r\n") {
            *byte = end;
        }
        let mut reads = bytes.as_slice();
        let mut buffer = [0; HEAD_BYTES];
        assert_eq!(read_head(&mut reads, &mut buffer).expect("bounded head read"), Some(&bytes[..HEAD_BYTES]));
        assert_eq!(reads, b"\n");
    }

    const FILES_CACHE: &[u8] = b"public, max-age=31536000, immutable";
    const PAGE_CACHE: &[u8] = b"no-cache";

    fn bundle() -> skein_scratch::Scratch {
        let scratch = skein_scratch::Scratch::new("playground-host");
        fs::create_dir_all(scratch.path().join("out/digest")).expect("digest directory");
        fs::write(scratch.path().join("out/index.html"), b"page").expect("page");
        fs::write(scratch.path().join("out/digest/boot.js"), b"script").expect("script");
        let headers = include_str!("../tests/fixtures/headers").replace("{bundle}", "/bundle/digest");
        fs::write(scratch.path().join("out/headers"), headers).expect("headers");
        scratch
    }

    #[test]
    fn digest_files_and_page_routes_apply_the_headers_file() {
        let scratch = bundle();
        let root = scratch.path().join("out");
        let host = open_host(&root).expect("host");
        for (path, file, cache) in [
            ("/bundle/digest/boot.js", "digest/boot.js", FILES_CACHE),
            ("/", "index.html", PAGE_CACHE),
            ("/chats/1", "index.html", PAGE_CACHE),
        ] {
            assert_eq!(host.file(path).expect("mapped file"), root.join(file).canonicalize().expect("file"));
            let fields = (host.fields_for)(path);
            assert_eq!(fields["Cache-Control"].as_bytes(), cache);
            assert!(fields["Content-Security-Policy"].contains("worker-src 'self'"));
            for (name, value) in [
                ("X-Content-Type-Options", "nosniff"),
                ("Cross-Origin-Opener-Policy", "same-origin"),
                ("Cross-Origin-Resource-Policy", "same-origin"),
                ("Referrer-Policy", "no-referrer"),
            ] {
                assert_eq!(fields[name], value);
            }
        }
    }

    #[test]
    fn paths_and_symlinks_outside_the_output_are_refused() {
        let scratch = bundle();
        fs::write(scratch.path().join("outside"), b"outside").expect("outside file");
        symlink(scratch.path().join("outside"), scratch.path().join("out/digest/escape")).expect("symlink");
        let host = open_host(&scratch.path().join("out")).expect("host");
        for path in ["/bundle/../outside", "/../outside", "/bundle/%2e%2e/outside", "/bundle/digest/escape"] {
            assert_eq!(host.file(path).expect_err("outside refused").kind(), std::io::ErrorKind::PermissionDenied);
        }
    }
}
