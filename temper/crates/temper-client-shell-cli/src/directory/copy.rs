//! Local charter and way copies (temper/docs/design/client/ctl/ways.md, 3) and
//! skill installation (temper/docs/design/client/ctl/command-line.md, 1.1).
use super::{Directory, OWNER, Stage};
use skein_io::{file, kernel::Error};
use skein_json::writer::{Encoder, Limits as JsonLimits};
use skein_lib::Token;
use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::Path};
use temper_client_tools::jig::{FileEnd, Printed, runner::FileCopy};

const PATH_BYTES: usize = 4096; // The file layer's path bound.

pub(crate) struct Destination {
    pub(crate) anchor: Box<[u8]>,
    components: Vec<Box<[u8]>>,
}
impl Destination {
    pub(crate) fn new(into: Option<&[u8]>) -> Option<Self> {
        let path = into.unwrap_or(b".");
        if path.len() >= PATH_BYTES || path.contains(&0) {
            return None;
        }
        let absolute = path.starts_with(b"/");
        let mut anchor = if absolute { b"/".to_vec() } else { b".".to_vec() };
        let mut components = Vec::<Box<[u8]>>::new();
        for name in path.split(|byte| *byte == b'/') {
            match name {
                b"" | b"." => {}
                b".." => {
                    if components.pop().is_none() && !absolute {
                        anchor.extend_from_slice(b"/..");
                    }
                }
                name => components.push(name.into()),
            }
        }
        components.push(b".temper".as_slice().into());
        Some(Self { anchor: anchor.into_boxed_slice(), components })
    }

    pub(crate) fn target(&self, kind: Kind, name: &[u8], json: bool) -> Option<Target> {
        let mut components = self.components.clone();
        let (folder, leaf) = match kind {
            Kind::Charter | Kind::WayCharter => (Some(b"charters".as_slice()), [name, b".md"].concat()),
            Kind::Way => (Some(b"ways".as_slice()), [name, b".toml"].concat()),
            Kind::Offer => (None, b"ways.toml".to_vec()),
            Kind::Skill => unreachable!("skill destinations preserve the caller's path"),
        };
        if let Some(folder) = folder {
            components.push(folder.into());
        }
        let mut relative = Vec::new();
        for name in &components {
            relative.extend_from_slice(name);
            relative.push(b'/');
        }
        relative.extend_from_slice(&leaf);
        // Print the normalized path, not a spelling whose cancelled components may not exist.
        let mut path = if self.anchor.as_ref() == b"/" {
            b"/".to_vec()
        } else if let Some(parents) = self.anchor.strip_prefix(b"./") {
            let mut path = parents.to_vec();
            path.push(b'/');
            path
        } else {
            Vec::new()
        };
        path.extend_from_slice(&relative);
        if path.len() >= PATH_BYTES || json && !skein_lib::bytes::is_utf8(&path) {
            return None;
        }
        components.reverse();
        Some(Target {
            kind,
            components,
            leaf: leaf.into_boxed_slice(),
            relative: relative.into_boxed_slice(),
            path: path.into_boxed_slice(),
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Charter,
    WayCharter,
    Way,
    Offer,
    Skill,
}
impl Kind {
    fn command(self) -> &'static [u8] {
        match self {
            Self::Charter => b"charter copy",
            Self::WayCharter | Self::Way | Self::Offer => b"way copy",
            Self::Skill => b"skill",
        }
    }
}

pub(crate) struct Target {
    kind: Kind,
    components: Vec<Box<[u8]>>,
    leaf: Box<[u8]>,
    relative: Box<[u8]>,
    path: Box<[u8]>,
}
pub(crate) const SKILL_LEAF: &[u8] = b"SKILL.md";

impl Target {
    /// Components, from the last folder to the first, relative to the open ancestor.
    pub(crate) fn skill(path: Box<[u8]>, components: Vec<Box<[u8]>>) -> Self {
        Self { kind: Kind::Skill, components, leaf: SKILL_LEAF.into(), relative: Box::default(), path }
    }

    pub(crate) fn path(&self) -> &[u8] {
        &self.path
    }

    pub(crate) fn missing_folders(&self) -> usize {
        self.components.len()
    }

    pub(crate) fn complete_parent(&self) -> bool {
        self.components.is_empty()
    }

    pub(crate) fn conflict(&self) -> Vec<u8> {
        match self.kind {
            Kind::Charter => [
                b".temper/charters/".as_slice(),
                &self.leaf,
                b" exists; charter copy never writes over a charter's file",
            ]
            .concat(),
            Kind::WayCharter => [self.path.as_ref(), b" exists; way copy never writes over a charter's file"].concat(),
            Kind::Way => {
                [b".temper/ways/".as_slice(), &self.leaf, b" exists; way copy never writes over a way's file"].concat()
            }
            Kind::Offer => [self.path.as_ref(), b" changed during way copy; check it before retrying"].concat(),
            Kind::Skill => [self.path.as_ref(), b" changed after skill preflight; check it before retrying"].concat(),
        }
    }
    pub(crate) fn failed(&self, event: &file::Event) -> Vec<u8> {
        let mut error = super::answer_words(event);
        if matches!(self.kind, Kind::Skill) {
            if let file::Event::Failed { committed: true, .. } = event {
                error.push_str(" (renamed; durability is unknown)");
            }
            if self.components.is_empty() {
                return [self.path.as_ref(), b" could not be written: ", error.as_bytes()].concat();
            }
            let folder = Path::new(OsStr::from_bytes(&self.path))
                .ancestors()
                .nth(self.components.len())
                .expect("one ancestor for each remaining folder");
            return folder_failed(folder.as_os_str().as_bytes(), &error);
        }
        [self.path.as_ref(), b": ", self.kind.command(), b": ", error.as_bytes()].concat()
    }
}

pub(crate) fn folder_failed(folder: &[u8], error: &str) -> Vec<u8> {
    [folder, b" could not be made: ", error.as_bytes()].concat()
}

pub(crate) struct Copy {
    pub(crate) target: Target,
    pub(crate) bytes: Box<[u8]>,
    pub(crate) expected: file::Expect,
}

#[derive(Clone, Copy)]
enum Step {
    Open,
    Make,
    Reopen,
    CloseParent,
    Lock,
    Store,
    CloseLast,
}

pub(super) struct Writing {
    file: Copy,
    current: Option<Token>,
    previous: Option<Token>,
    step: Step,
    len: u64,
    json: bool,
}

pub(crate) struct Written {
    kind: Kind,
    path: Box<[u8]>,
    len: u64,
    json: bool,
}
impl Written {
    pub(crate) fn printed(self) -> Printed {
        let stdout = if self.json {
            let limits = JsonLimits { depth: 2, length: 32_768 };
            let mut measure = Encoder::measure(&limits);
            self.encode(&mut measure);
            let mut write = Encoder::write(measure.measured().expect("bounded copy output"), &limits);
            self.encode(&mut write);
            write.finish()
        } else {
            let mut line = Vec::new();
            self.line(&mut line);
            line.into_boxed_slice()
        };
        Printed { file: FileEnd::Keep, status: 0, stdout, stderr: Box::default() }
    }
    pub(crate) fn line(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.path);
        if matches!(self.kind, Kind::Skill) {
            out.push(b'\n');
        } else {
            out.extend_from_slice(format!(" ({} bytes)\n", self.len).as_bytes());
        }
    }
    pub(crate) fn encode(&self, out: &mut Encoder) {
        out.object_start();
        out.key(b"path");
        out.string(&self.path);
        out.key(b"bytes");
        out.number(skein_lib::Decimal::of(self.len).as_bytes());
        out.object_end();
    }
}

impl Directory {
    pub(crate) fn write_charter(&mut self, copy: FileCopy) {
        let Some(target) = Destination::new(copy.into.as_deref())
            .and_then(|destination| destination.target(Kind::Charter, &copy.name, copy.json))
        else {
            self.fail(b"charter copy: invalid destination path");
            return;
        };
        self.write_copy(Copy { target, bytes: copy.bytes, expected: file::Expect::Absent }, copy.json);
    }

    pub(crate) fn write_copy(&mut self, copy: Copy, json: bool) {
        if self.file_root.is_none() {
            self.fail(&[copy.target.kind.command(), b": destination has no directory root"].concat());
            return;
        }
        let len = skein_lib::len_u64(copy.bytes.len());
        let step = copy.target.next();
        self.copy = Some(Writing { file: copy, current: None, previous: None, step, len, json });
        self.stage = Stage::Copy;
    }

    pub(crate) fn check_copy(&mut self, target: &Target, max: u32) {
        if self.file_root.is_none() {
            self.fail(b"way copy: destination has no directory root");
            return;
        }
        self.link_path = Some(target.relative.clone());
        self.link_max = max;
        self.stage = Stage::CopyCheck;
    }

    pub(super) fn copy_request(&mut self) -> file::Request {
        let writing = self.copy.as_mut().expect("copy in progress");
        let root = writing.current.or(self.file_root).expect("copy directory");
        let target = &writing.file.target;
        match writing.step {
            Step::Open | Step::Reopen => file::Request::OpenDirectory {
                owner: OWNER,
                root: self.io.descriptor(root).expect("open directory"),
                name: target.components.last().expect("next directory").clone(),
                no_follow: !matches!(target.kind, Kind::Skill),
            },
            Step::Make => file::Request::MakeDirectory {
                owner: OWNER,
                root,
                path: target.components.last().expect("directory to make").clone(),
                mode: 0o777,
            },
            Step::CloseParent => {
                file::Request::Close { owner: OWNER, file: writing.previous.take().expect("previous directory") }
            }
            Step::CloseLast => {
                file::Request::Close { owner: OWNER, file: writing.current.take().expect("last directory") }
            }
            Step::Lock => file::Request::Lock { owner: OWNER, root },
            Step::Store => file::Request::Store {
                owner: OWNER,
                root,
                path: target.leaf.clone(),
                bytes: core::mem::take(&mut writing.file.bytes),
                expected: writing.file.expected,
                no_follow: true,
            },
        }
    }

    pub(super) fn copy_answer(&mut self, event: file::Event) {
        let writing = self.copy.as_mut().expect("copy answer");
        if let file::Event::Opened { file, .. } = event {
            writing.previous = writing.current.replace(file);
            writing.file.target.components.pop();
            writing.step = if writing.previous.is_some() { Step::CloseParent } else { writing.file.target.next() };
        } else if !self.closing {
            match (writing.step, event) {
                (Step::Open, file::Event::Failed { error: Error::NotFound, .. }) => writing.step = Step::Make,
                (Step::Make, file::Event::Made { .. } | file::Event::Failed { error: Error::Exists, .. }) => {
                    writing.step = Step::Reopen;
                }
                (Step::CloseParent, file::Event::Closed { .. }) => writing.step = writing.file.target.next(),
                (Step::Lock, file::Event::Locked { .. }) => writing.step = Step::Store,
                (Step::Lock, file::Event::Busy { .. }) => {
                    let words = [writing.file.target.path(), b" could not be written: Busy"].concat();
                    self.fail(&words);
                }
                (Step::Store, file::Event::Stored { .. }) if writing.current.is_some() => {
                    writing.step = Step::CloseLast;
                }
                (Step::Store, file::Event::Stored { .. }) | (Step::CloseLast, file::Event::Closed { .. }) => {
                    let writing = self.copy.take().expect("finished copy");
                    self.stage = Stage::Ready;
                    self.copy_written = Some(Written {
                        kind: writing.file.target.kind,
                        path: writing.file.target.path,
                        len: writing.len,
                        json: writing.json,
                    });
                }
                (Step::Store, file::Event::Conflict { .. }) => {
                    let words = writing.file.target.conflict();
                    self.fail(&words);
                }
                (_, event) => {
                    let words = writing.file.target.failed(&event);
                    self.fail(&words);
                }
            }
        }
    }

    pub(super) fn close_copy(&mut self) -> Option<Token> {
        let writing = self.copy.as_mut()?;
        writing.current.take().or_else(|| writing.previous.take())
    }

    pub(crate) fn writing_copy(&self) -> bool {
        self.stage == Stage::Copy
    }
}
impl Target {
    fn next(&self) -> Step {
        if !self.complete_parent() {
            Step::Open
        } else if matches!(self.kind, Kind::Skill) {
            Step::Lock
        } else {
            Step::Store
        }
    }
}
