//! A deployment's one charter and the directory tree the terminal can write to.
use super::*;
use skein_lib::{List, Reader};
use std::{collections::BTreeSet, ffi::OsStr, os::unix::ffi::OsStrExt, path::Path};

use crate::{
    directory::copy::SKILL_LEAF,
    start::skill::{self, InspectError, Policy},
};
use skein_io::file::Expect;

pub const NUMBER: u32 = 2;
pub const NAME: &[u8] = b"implementer";
pub const LEAF: &[u8] = b"implementer.md";
const REVISION: u32 = 13;
fn key(number: u32) -> w::Setting {
    w::Setting::Charter(w::SettingNumber { number })
}
const UNCHANGED: &[u8] = b"Keep my own words.\n";

pub struct Part {
    pub on: u32,
    pub words: &'static [u8],
}
#[derive(Clone)]
pub struct Charter {
    pub name: Option<&'static [u8]>,
    pub instructions: &'static [u8],
    pub parts: &'static [Part],
    pub overlay: Option<Overlay>,
}
#[derive(Clone)]
pub struct Overlay {
    pub instructions: &'static [u8],
    pub parts: &'static [Part],
}
pub struct Case {
    charters: Vec<Charter>,
    directories: BTreeSet<Vec<u8>>,
    pub tree: BTreeMap<Vec<u8>, Vec<u8>>,
    pub published: Vec<Vec<u8>>,
    opens: BTreeMap<Fd, Vec<u8>>,
    pub placed_in: Option<Vec<u8>>,
    pub destination_opened: bool,
    pub asked: Vec<w::Read>,
    pub target: Option<Target>,
    pub linked_directory: Option<&'static [u8]>,
    pub startup_link: Option<(&'static [u8], &'static [u8])>,
    pub skill_link: Option<&'static [u8]>,
    pub fail_skill_rename: bool,
    pub fail_skill_directory_sync: bool,
}
#[derive(Clone, Copy)]
pub enum Target {
    File,
    Link,
    Raced,
}
impl Case {
    pub fn new(charter: Charter) -> Self {
        let mut case = Self::destination();
        case.charters.push(charter);
        case.opens.insert(FILE_PARENT, Vec::new());
        case
    }

    pub fn destination() -> Self {
        Self {
            charters: Vec::new(),
            directories: BTreeSet::from([Vec::new()]),
            tree: BTreeMap::new(),
            published: Vec::new(),
            opens: BTreeMap::new(),
            placed_in: None,
            destination_opened: false,
            asked: Vec::new(),
            target: None,
            linked_directory: None,
            startup_link: None,
            skill_link: None,
            fail_skill_rename: false,
            fail_skill_directory_sync: false,
        }
    }

    pub fn seed_directory(&mut self, path: &[u8]) {
        for folder in Path::new(OsStr::from_bytes(path)).ancestors() {
            self.directories.insert(folder.as_os_str().as_bytes().into());
        }
    }

    pub(crate) fn open_startup(&mut self, path: &Path) -> Result<Fd, Error> {
        const FIRST_STARTUP_FD: i32 = 60;
        let given = path.as_os_str().as_bytes();
        let resolved = if let Some((link, target)) = self.startup_link
            && let Some(suffix) = given.strip_prefix(link)
            && (suffix.is_empty() || suffix.starts_with(b"/"))
        {
            [target, suffix].concat()
        } else if given == b"." {
            Vec::new()
        } else {
            given.to_vec()
        };
        if self.tree.contains_key(&resolved) {
            return Err(Error::NotADirectory);
        }
        if !self.directories.contains(&resolved) {
            return Err(Error::NotFound);
        }
        let fd = Fd::new(FIRST_STARTUP_FD + i32::try_from(self.opens.len()).expect("fixture prefix count"));
        self.opens.insert(fd, resolved);
        Ok(fd)
    }

    pub(super) fn close_startup(&mut self, fd: Fd) {
        self.opens.remove(&fd).expect("owned startup descriptor");
    }

    pub(super) fn skill_before(&self, parent: Fd, policy: Policy<'_>) -> Result<Expect, InspectError> {
        let path = child(self.opens.get(&parent).expect("preflight opened the skill folder"), SKILL_LEAF);
        if self.skill_link == Some(path.as_slice()) {
            return Err(InspectError::NonRegular(Error::TooManyLinks));
        }
        if self.directories.contains(&path) {
            return Err(InspectError::NonRegular(Error::IsADirectory));
        }
        self.tree.get(&path).map_or(Ok(Expect::Absent), |bytes| {
            skill::inspect_contents(&mut bytes.as_slice(), skein_lib::len_u64(bytes.len()), policy)
        })
    }

    pub(super) fn skill_directory(&self, fd: Fd) -> Option<&[u8]> {
        self.opens.get(&fd).map(Vec::as_slice).filter(|path| path.rsplit(|c| *c == b'/').next() == Some(b"temper"))
    }

    pub fn with_charter(mut self, charter: Charter) -> Self {
        self.charters.push(charter);
        self
    }

    pub fn seed_file(&mut self, path: &[u8], bytes: &[u8]) {
        self.tree.insert(path.into(), bytes.into());
        for (index, byte) in path.iter().enumerate() {
            if *byte == b'/' {
                self.directories.insert(path[..index].into());
            }
        }
    }

    pub fn directories(&self) -> &BTreeSet<Vec<u8>> {
        &self.directories
    }

    fn reply(&self, read: &w::Read) -> w::ReadAnswer {
        let value = if read == &w::Read::Settings {
            w::ReadValue::Settings(self.inventory())
        } else {
            let w::Read::Setting(read) = read else { panic!("charter copy sent a different read: {read:?}") };
            assert_eq!((read.revision, &read.proposal), (REVISION, &None));
            let found = self.charters.iter().enumerate().find(|(index, _)| read.setting == key(number(*index)));
            let Some((index, charter)) = found else {
                return w::ReadAnswer::None(w::ReadAnswerNone { value: w::ReadNone::Unknown });
            };
            w::ReadValue::Setting(document(charter, number(index)))
        };
        w::ReadAnswer::Value(w::Owned { owner: w::Owner::Jig, version: w::VERSION, record: encode!(value) })
    }

    fn inventory(&self) -> w::SettingsDocument {
        let mut settings = List::uncapped();
        for (index, charter) in self.charters.iter().enumerate() {
            settings
                .push(w::SettingLine {
                    setting: key(number(index)),
                    shown: None,
                    follows: if charter.overlay.is_some() {
                        w::SettingFollows::Overlay
                    } else {
                        w::SettingFollows::Change
                    },
                    last: Some(REVISION),
                    application: None,
                    name: charter.name.map(Box::from),
                })
                .expect("charter in inventory");
        }
        w::SettingsDocument {
            newest: REVISION,
            settings,
            held: List::with_capacity(0),
            pending: List::with_capacity(0),
        }
    }
}

fn number(index: usize) -> u32 {
    NUMBER + u32::try_from(index).expect("fixture charter number")
}

fn document(charter: &Charter, number: u32) -> w::SettingDocument {
    w::SettingDocument {
        project: None,
        setting: key(number),
        revision: REVISION,
        value: Some(w::SettingValue::Charter(Box::new(charter_record(charter, number)))),
        application: None,
        proposed: None,
        overlay: charter.overlay.as_ref().map(overlay_record),
    }
}

impl Frame {
    pub(super) fn read_charter_setting(&mut self, fd: Fd, record: &[u8]) {
        let read = w::Read::decode(&w::CEILINGS, &mut Reader::new(record)).expect("setting read");
        let charter = self.charter.as_mut().expect("charter fixture");
        let answer = charter.reply(&read);
        charter.asked.push(read);
        self.reply(fd, &encode!(answer));
    }

    pub(super) fn open_charter(&mut self, root: Fd, path: &[u8], how: OpenHow) -> Option<Result<Done, Error>> {
        let charter = self.charter.as_mut()?;
        let base = charter.opens.get(&root)?;
        charter.destination_opened = true;
        if path == LEAF && charter.target.is_some() {
            assert_eq!(how, OpenHow::ReadNoFollow);
            return Some(match charter.target {
                Some(Target::File) => {
                    let fd = Fd::new(self.next_socket);
                    self.next_socket += 1;
                    self.files.insert(fd, UNCHANGED.to_vec());
                    Ok(Done::Fd(fd))
                }
                Some(Target::Link) => Err(Error::TooManyLinks),
                Some(Target::Raced) | None => Err(Error::NotFound),
            });
        }
        if matches!(how, OpenHow::Directory | OpenHow::DirectoryNoFollow) {
            let path = if path == b"." {
                base.clone()
            } else {
                if !charter.charters.is_empty() {
                    assert_eq!(how, OpenHow::DirectoryNoFollow);
                }
                child(base, path)
            };
            if charter.linked_directory == Some(path.as_slice()) {
                return Some(Err(Error::TooManyLinks));
            }
            if !charter.directories.contains(&path) {
                return Some(Err(Error::NotFound));
            }
            let fd = Fd::new(self.next_socket);
            self.next_socket += 1;
            charter.opens.insert(fd, path);
            return Some(Ok(Done::Fd(fd)));
        }
        if how == OpenHow::ReadNoFollow {
            let full = child(base, path);
            if charter.skill_link == Some(full.as_slice()) {
                return Some(Err(Error::TooManyLinks));
            }
            let Some(bytes) = charter.tree.get(&full) else { return Some(Err(Error::NotFound)) };
            let fd = Fd::new(self.next_socket);
            self.next_socket += 1;
            self.files.insert(fd, bytes.clone());
            return Some(Ok(Done::Fd(fd)));
        }
        None // The store's temporary file is handled by the main file fake.
    }

    pub(super) fn make_charter_directory(&mut self, dir: Fd, name: &[u8]) -> Result<Done, Error> {
        let charter = self.charter.as_mut().expect("only charter copy makes directories in this fixture");
        let base = charter.opens.get(&dir).expect("open destination parent");
        if charter.directories.insert(child(base, name)) { Ok(Done::Nothing) } else { Err(Error::Exists) }
    }

    pub(super) fn charter_rename(&mut self, from: &[u8], dir: Fd, name: &[u8], no_replace: bool) -> Result<(), Error> {
        if let Some(charter) = &mut self.charter
            && let Some(path) = charter.opens.get(&dir)
        {
            let full = child(path, name);
            let exists = charter.tree.contains_key(&full);
            if no_replace && (exists || name == LEAF && charter.target.is_some()) {
                return Err(Error::Exists);
            }
            if name == SKILL_LEAF {
                assert_ne!(from, name, "publish the skill from a temporary file");
                assert_eq!(self.locked.and_then(|fd| charter.skill_directory(fd)), Some(path.as_slice()));
                if charter.fail_skill_rename {
                    return Err(Error::Permission);
                }
                if charter.directories.contains(&full) {
                    return Err(Error::IsADirectory);
                }
                if no_replace && charter.skill_link == Some(full.as_slice()) {
                    return Err(Error::Exists);
                }
            } else if name != b"ways.toml" {
                assert!(no_replace, "publish a way or charter without replacing a name");
            }
            charter.placed_in = Some(path.clone());
            let fd = self.names.get(from).expect("temporary name");
            charter.tree.insert(full.clone(), self.files.get(fd).expect("temporary contents").clone());
            charter.published.push(full);
        }
        Ok(())
    }
}

fn child(base: &[u8], name: &[u8]) -> Vec<u8> {
    if base.is_empty() || base.ends_with(b"/") { [base, name].concat() } else { [base, b"/", name].concat() }
}
fn parts(values: &[Part]) -> List<w::CharterPart> {
    let mut parts = List::with_capacity(u32::try_from(values.len()).expect("part count"));
    for part in values {
        parts.push(w::CharterPart { on: part.on, instructions: part.words.into() }).expect("part room");
    }
    parts
}
fn charter_record(charter: &Charter, number: u32) -> w::Charter {
    let mut parts = parts(charter.parts);
    if let Some(overlay) = &charter.overlay {
        // The fixture supplies composed instructions and the base's parts.
        let mut joined = List::uncapped();
        for part in parts.into_boxed() {
            joined.push(part).expect("base part");
        }
        for part in overlay.parts {
            joined.push(w::CharterPart { on: part.on, instructions: part.words.into() }).expect("overlay part");
        }
        parts = joined;
    }
    w::Charter {
        subagents: None,
        later: None,
        rest: false,
        number,
        instructions: charter.instructions.into(),
        waiting: Duration::from_secs(1),
        resume: false,
        turns: 10,
        time: Duration::from_secs(1),
        reserve_turns: 0,
        reserve_time: Duration::ZERO,
        model: model(),
        alternatives: List::with_capacity(0),
        inspect: false,
        modify: false,
        shell: false,
        agents: false,
        call_timeout: Duration::from_secs(1),
        tools: 0,
        hosts: w::SettingHosts::Both,
        spend: 100,
        wake: w::WakePolicy {
            words: w::WakeRule::Immediate,
            notices: w::WakeRule::Immediate,
            news: w::WakeRule::Immediate,
            results: w::ResultsWake::LastOrFailure,
            questions: false,
            answers: false,
            timers: false,
        },
        documents: List::with_capacity(0),
        parts,
        name: charter.name.map(Box::from),
    }
}
fn model() -> w::SettingModel {
    w::SettingModel {
        provider: 1,
        dialect: 1,
        endpoint: 1,
        program: None,
        name: b"model".as_slice().into(),
        window: 1024,
        output: 64,
        input_price: 0,
        cached_price: 0,
        cache_write_price: None,
        output_price: 0,
        price_unit: 1,
        efforts: List::with_capacity(0),
        effort: None,
        speeds: List::with_capacity(0),
        speed: None,
    }
}
fn overlay_record(overlay: &Overlay) -> w::Overlay {
    w::Overlay {
        subagents: None,
        later: None,
        rest: None,
        model: None,
        alternatives: None,
        inspect: None,
        modify: None,
        shell: None,
        agents: None,
        tools: None,
        hosts: None,
        waiting: None,
        resume: None,
        turns: None,
        time: None,
        reserve_turns: None,
        reserve_time: None,
        call_timeout: None,
        spend: None,
        documents: None,
        instructions: overlay.instructions.into(),
        parts: parts(overlay.parts),
    }
}
