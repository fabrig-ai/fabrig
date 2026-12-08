//! The terminal's simulated startup directory (temper/docs/design/client/journey-walks-world.md, 1.1).
use skein_fake_machine::{How, Is, Item, Machine, Opened, Refusal};
use skein_lib::bytes::concat;
use temper_client_domain::{Given, pages::chat::files::FILE_BYTES};
use temper_client_walk_lines::chat_files;

pub(super) const WORKING: &[u8] = b"/chat-files";
const DIRECTORY: &[u8] = b"chat-files";

pub(super) struct Files {
    disk: Machine,
    root: Opened,
}

impl Files {
    pub(super) fn new() -> Self {
        let mut disk = Machine::new();
        let path = concat(&[DIRECTORY, b"/", chat_files::INPUT_NAME.as_bytes()]);
        let root = disk.lay(&[Item::directory(DIRECTORY), Item::file(&path, chat_files::INPUT_BYTES)]);
        Self { disk, root }
    }

    pub(super) fn write(&mut self, name: &[u8], bytes: &[u8]) -> Result<Box<[u8]>, Box<[u8]>> {
        if name.is_empty() || name == b"." || name == b".." || name.contains(&b'/') || name.contains(&0) {
            return Err(b"download name must be one path part".as_slice().into());
        }
        let path = concat(&[WORKING, b"/", name]);
        let file = self.disk.open(self.root, &path[1..], How::CreateNoFollow { mode: 0o600 }).map_err(|why| {
            let words: &[u8] = if why == Refusal::Exists {
                b"a file with that name already exists"
            } else {
                b"could not create the file"
            };
            Box::<[u8]>::from(words)
        })?;
        let result = self.disk.write(file, 0, bytes);
        self.disk.close(file);
        result.map(|()| path).map_err(|_| b"could not write the file".as_slice().into())
    }
}

pub(super) fn read(files: &mut Option<Files>, path: &[u8]) -> Given {
    let name: Box<[u8]> = path.rsplit(|&byte| byte == b'/').next().unwrap_or_default().into();
    let Some(Files { disk, root }) = files else {
        return Given::Unread { name };
    };
    if name.is_empty() {
        return Given::Unread { name };
    }
    let relative = if path.starts_with(b"/") {
        let start = path.iter().position(|&byte| byte != b'/').expect("path ends with a name");
        path[start..].into()
    } else {
        concat(&[DIRECTORY, b"/", path])
    };
    let Ok(file) = disk.open(*root, &relative, How::Read) else {
        return Given::Unread { name };
    };
    let stat = disk.stat(file);
    let given = if stat.is != Is::File {
        Given::Unread { name }
    } else if stat.size > u64::from(FILE_BYTES) {
        Given::Past { name, size: stat.size }
    } else {
        match disk.read(file, 0, FILE_BYTES) {
            Ok(bytes) => Given::Whole { name, bytes: bytes.into() },
            Err(_) => Given::Unread { name },
        }
    };
    disk.close(file);
    given
}
