//! A chat's file transfer protocol (temper/docs/design/client/forge/files.md, 1 to 3).
use super::family;
use alloc::boxed::Box;
use jig_client::{Family, Outcome, Readable, contract as c};
use skein_lib::{Queue, Reader, Writer, sha256, usize_of};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

/// The wire's byte bound on one piece.
pub const PIECE: u32 = 65_536;

/// The engine's words for a file name that does not keep its rule.
pub const NAME_RULE: &[u8] =
    b"a file's name is 1 to 128 bytes of UTF-8, with no '/' or control character, not starting with '.'";

/// Whether a file name keeps the engine's rule.
#[must_use]
#[expect(clippy::disallowed_methods, reason = "file names arrive as bytes; the engine's name rule checks UTF-8 here")]
pub fn named(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > 128 || name.starts_with(b".") || name.contains(&b'/') {
        return false;
    }
    let Ok(text) = core::str::from_utf8(name) else { return false };
    for c in text.chars() {
        if c.is_control() {
            return false;
        }
    }
    true
}

/// The end of a piece, clamped to the file's size.
#[must_use]
pub fn piece_end(offset: u32, size: u32) -> u32 {
    offset.saturating_add(PIECE).min(size)
}

/// One step of sending a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Start,
    /// A piece starting where the engine's bytes end.
    Piece {
        number: u64,
        offset: u32,
    },
}

/// What an answer says about this step.
#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    /// A fitting acknowledgement for the whole file.
    Admitted { number: u64 },
    /// A fitting acknowledgement; send this piece next.
    Next(Step),
    /// The engine's refusal words, unchanged.
    Refused { words: Box<[u8]> },
    /// The forge no longer has the request's answer.
    Unknown,
    /// A file acknowledgement that does not fit the step.
    Unexpected,
    /// The caller reads the jig outcome itself.
    Other,
}

impl Step {
    /// The request for this step, from a file of at most `u32::MAX` bytes.
    #[must_use]
    pub fn request(self, task: u64, name: &[u8], bytes: &[u8], sha256: [u8; 32]) -> w::Request {
        let size = u32::try_from(bytes.len()).expect("the file fits a u32");
        match self {
            Self::Start => w::Request::SendFile(w::SendFile { task, name: name.into(), size, sha256 }),
            Self::Piece { number, offset } => {
                let piece =
                    bytes.get(usize_of(offset)..usize_of(self.reaches(size))).expect("the next piece fits the file");
                w::Request::FilePiece(w::FilePiece { task, number, offset, bytes: piece.into() })
            }
        }
    }

    /// Bytes held by the engine once this step is answered.
    #[must_use]
    pub fn reaches(self, size: u32) -> u32 {
        match self {
            Self::Start => 0,
            Self::Piece { number: _, offset } => piece_end(offset, size),
        }
    }

    /// Read the answer against this step, leaving other outcomes to the caller.
    #[must_use]
    pub fn reply(self, task: u64, size: u32, outcome: &Outcome, limits: &w::Limits) -> Reply {
        let Some(answer) = family::outcome_with_limits(outcome, limits) else { return Reply::Other };
        if let w::Outcome::FileSent(ack) = answer {
            self.ack(task, size, &ack)
        } else if let w::Outcome::FileRefused(why) = answer {
            Reply::Refused { words: why.words }
        } else if let w::Outcome::Unknown = answer {
            Reply::Unknown
        } else {
            Reply::Other
        }
    }

    fn ack(self, task: u64, size: u32, ack: &w::FileSent) -> Reply {
        if ack.task != task
            || ack.number == 0
            || ack.received != self.reaches(size)
            || ack.admitted != (ack.received == size)
        {
            return Reply::Unexpected;
        }
        if let Self::Piece { number, .. } = self
            && ack.number != number
        {
            return Reply::Unexpected;
        }
        if ack.admitted {
            Reply::Admitted { number: ack.number }
        } else {
            Reply::Next(Self::Piece { number: ack.number, offset: ack.received })
        }
    }
}

/// One file being read in order. Only pieces already taken occupy byte storage.
#[derive(Debug)]
pub struct Download {
    task: u64,
    number: u64,
    bound: Option<u32>,
    file: Option<File>,
    from: u32,
    pieces: Queue<Box<[u8]>>,
}

#[derive(Debug)]
struct File {
    name: Box<[u8]>,
    size: u32,
    sha256: [u8; 32],
}

/// A download continues only on `More`; on any other result its caller drops it.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    /// A fitting piece; read again from `taken()`.
    More,
    /// The whole file, with its digest checked.
    Whole { name: Box<[u8]>, bytes: Box<[u8]> },
    /// The first piece's size is past the caller's bound.
    Past,
    /// The handed file is no longer kept.
    Dropped,
    /// No file is known by this number.
    Unknown,
    /// The answer could not be decoded in full.
    Malformed,
    /// The piece disagrees with the file or the expected offset or length.
    Disagrees,
    /// The bytes do not match the file's digest.
    Sha256,
}

impl Download {
    /// The first piece supplies the file's name, size and digest.
    #[must_use]
    pub fn numbered(task: u64, number: u64, bound: Option<u32>) -> Self {
        let pieces = Queue::with_capacity(bound.unwrap_or(u32::MAX).div_ceil(PIECE));
        Self { task, number, bound, file: None, from: 0, pieces }
    }

    /// The copy's line supplies the file's identity; refuse it past the bound.
    #[must_use]
    pub fn listed(task: u64, line: &w::HandedFileLine, bound: Option<u32>) -> Option<Self> {
        if past(line.size, bound) {
            return None;
        }
        let mut download = Self::numbered(task, line.number, bound);
        download.file = Some(File { name: line.name.clone(), size: line.size, sha256: line.sha256 });
        Some(download)
    }

    /// The read for the piece starting where the bytes taken end.
    #[must_use]
    pub fn read(&self) -> Readable {
        let read = w::Read::HandedFile(w::HandedFileRead { task: self.task, number: self.number, from: self.taken() });
        Readable::Family {
            scope: c::Scope::Deployment,
            window: c::Window { rows: 1, after: None },
            record: Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::reading(&w::Reading { read }),
            },
        }
    }

    #[must_use]
    pub const fn taken(&self) -> u32 {
        self.from
    }

    /// Decode an answer and take its piece if it fits.
    #[must_use]
    pub fn take(&mut self, record: &[u8], limits: &w::Limits) -> Taken {
        let mut reader = Reader::new(record);
        let Ok(answer) = w::HandedFileAnswer::decode(limits, &mut reader) else { return Taken::Malformed };
        if !reader.is_empty() {
            return Taken::Malformed;
        }
        match answer.result {
            w::HandedFileResult::Piece(piece) => self.piece(piece),
            w::HandedFileResult::Dropped => Taken::Dropped,
            w::HandedFileResult::Unknown => Taken::Unknown,
        }
    }

    fn piece(&mut self, piece: w::HandedFilePiece) -> Taken {
        if let Some(file) = &self.file {
            if piece.name != file.name || piece.size != file.size || piece.sha256 != file.sha256 {
                return Taken::Disagrees;
            }
        } else if past(piece.size, self.bound) {
            return Taken::Past;
        }
        let end = piece_end(self.from, piece.size);
        let Some(len) = end.checked_sub(self.from) else { return Taken::Disagrees };
        if piece.from != self.from || piece.bytes.len() != usize_of(len) {
            return Taken::Disagrees;
        }
        if self.file.is_none() {
            self.file = Some(File { name: piece.name, size: piece.size, sha256: piece.sha256 });
        }
        self.from = end;
        if end == piece.size {
            self.whole(piece.bytes)
        } else {
            self.pieces.push(piece.bytes);
            Taken::More
        }
    }

    fn whole(&mut self, last: Box<[u8]>) -> Taken {
        let file = self.file.take().expect("a whole file has an identity");
        let mut hash = sha256::Sha256::new();
        for piece in &self.pieces {
            hash.update(piece);
        }
        hash.update(&last);
        if hash.finish() != file.sha256 {
            return Taken::Sha256;
        }
        if self.pieces.is_empty() {
            return Taken::Whole { name: file.name, bytes: last };
        }
        let mut bytes = Writer::new(usize_of(file.size));
        for _ in 0..self.pieces.len() {
            let piece = self.pieces.pop().expect("one piece for each queued item");
            bytes.put(&piece).expect("taken bytes fit their file");
        }
        bytes.put(&last).expect("the last piece fits its file");
        Taken::Whole { name: file.name, bytes: bytes.finish() }
    }
}

fn past(size: u32, bound: Option<u32>) -> bool {
    if let Some(bound) = bound { size > bound } else { false }
}
