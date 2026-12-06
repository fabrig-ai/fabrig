//! The shell's fake destination directory and a handed file from the engine.
use super::{Done, Error, Fd, Frame, OpenHow, w};
use forge::Record as _;
use temper_client_protocol_wire::v1 as forge;

pub const CONTENTS: &[u8] = b"\x00\xff\n";
const SHA: [u8; 32] = [
    0x71, 0x24, 0x50, 0xd3, 0xc4, 0xa7, 0x9e, 0xea, 0x95, 0x09, 0xe7, 0x5d, 0xc1, 0xda, 0xcd, 0xef, 0xf5, 0x80, 0x34,
    0xdf, 0x53, 0x85, 0x36, 0xcf, 0xae, 0x2d, 0xa8, 0x82, 0xbd, 0x8a, 0x0c, 0x50,
];
pub const DESTINATION: &[u8] = b"received.bin";
const NAME: &[u8] = b"handed.bin";
const STDOUT_BYTES: usize = 8_201; // Longer than the native output room (8192).
pub const STDOUT_CONTENTS: &[u8] = &[0xa5; STDOUT_BYTES];
const COMMAND: &[&[u8]] = &[b"task", b"file", b"41", b"1", b"--out", DESTINATION];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Free,
    Exists,
    Raced,
}

pub struct Download {
    target: Target,
    contents: &'static [u8],
    sha: [u8; 32],
    pub renamed: Option<Box<[u8]>>,
    pub removed: Option<Box<[u8]>>,
}

pub fn frame(target: Target) -> Frame {
    let mut frame = Frame::act(COMMAND);
    frame.download = Some(Download { target, contents: CONTENTS, sha: SHA, renamed: None, removed: None });
    frame
}

pub fn stdout_frame() -> Frame {
    let mut frame = Frame::act(&COMMAND[..4]);
    frame.download = Some(Download {
        target: Target::Free,
        contents: STDOUT_CONTENTS,
        sha: skein_lib::sha256::digest(STDOUT_CONTENTS),
        renamed: None,
        removed: None,
    });
    frame
}

impl Frame {
    pub(super) fn publish_file(
        &mut self,
        from: &[u8],
        from_dir: Fd,
        to: &[u8],
        to_dir: Fd,
        no_replace: bool,
    ) -> Result<Done, Error> {
        self.download_rename(from, from_dir, to, to_dir, no_replace)?;
        self.charter_rename(from, to_dir, to, no_replace)?;
        self.rename_file(from, to)
    }
    pub(super) fn remove_download_temp(&mut self, name: &[u8]) -> Done {
        self.download.as_mut().expect("download fixture").removed = Some(name.into());
        Done::Nothing
    }

    pub(super) fn open_download(&mut self, path: &[u8], how: OpenHow) -> Option<Result<Done, Error>> {
        let download = self.download.as_ref()?;
        if path != DESTINATION {
            return None;
        }
        assert_eq!(how, OpenHow::ReadNoFollow, "the target itself is never opened for writing");
        Some(if download.target == Target::Exists { Ok(Done::Fd(super::LINK_FILE)) } else { Err(Error::NotFound) })
    }

    fn download_rename(
        &mut self,
        from: &[u8],
        from_dir: Fd,
        to: &[u8],
        to_dir: Fd,
        no_replace: bool,
    ) -> Result<(), Error> {
        let Some(download) = &mut self.download else { return Ok(()) };
        if to != DESTINATION {
            return Ok(());
        }
        assert!(no_replace && from != to && from_dir == to_dir, "publish a sibling temporary without replacing");
        download.renamed = Some(from.into());
        if download.target == Target::Raced { Err(Error::Exists) } else { Ok(()) }
    }

    pub(super) fn serve_download(&mut self, fd: Fd, read: w::Owned, file: &forge::HandedFileRead) {
        let download = self.download.as_ref().expect("scripted handed file");
        assert_eq!(*file, forge::HandedFileRead { task: 41, number: 1, from: 0 });
        let answer = forge::HandedFileAnswer {
            result: forge::HandedFileResult::Piece(forge::HandedFilePiece {
                name: NAME.into(),
                size: u32::try_from(download.contents.len()).expect("fixture file size"),
                sha256: download.sha,
                from: 0,
                bytes: download.contents.into(),
            }),
        };
        let record = answer.encode(&forge::CEILINGS).expect("file fits the wire");
        self.reply(fd, &encode!(w::ReadAnswer::Value(w::Owned { record, ..read })));
    }
}
