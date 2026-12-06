//! A visible task's kept file, one store piece at a time (temper/docs/design/domain/copies/files.md, 5.1).
use alloc::boxed::Box;
use jig_domain_core::reads::{Answer, Why};
use skein_lib::{ReplyTo, Token, usize_of};
use temper_engine_domain_boundary::{Delivery, ForgeReadAnswer, HandedFilePiece, HandedFileResult};
use temper_engine_domain_forge as forge;
use temper_engine_domain_store::{Range, Record};

#[derive(Clone, Copy, Hash, Debug)]
pub struct Flight {
    pub to: Token,
    pub task: u64,
    pub number: u64,
    pub from: u32,
}

impl Flight {
    fn index(self) -> u32 {
        self.from / forge::HANDED_PIECE_BYTES
    }

    fn answer(self, result: HandedFileResult) -> Delivery {
        Delivery::ForgeRead { reply: ReplyTo::new(self.to), answer: ForgeReadAnswer::HandedFile(result) }
    }

    #[must_use]
    pub fn busy(self) -> Delivery {
        Delivery::Read { reply: ReplyTo::new(self.to), answer: Answer::None(Why::Busy) }
    }

    fn piece(self, row: &forge::HandedFileRecord, bytes: Box<[u8]>) -> Delivery {
        self.answer(HandedFileResult::Piece(HandedFilePiece {
            name: row.name.clone(),
            size: row.size,
            sha256: row.sha256,
            from: self.from,
            bytes,
        }))
    }
}

#[derive(Debug)]
pub enum Start {
    Ready(Delivery),
    Load(Range),
}

#[must_use]
pub fn start(forge: &forge::Domain, read: Flight) -> Start {
    let Some(row) = forge.handed_file(read.task, read.number) else {
        let copy = forge.copy(read.task);
        let result = if let Some(copy) = copy
            && read.number != 0
            && read.number <= copy.handed_files
        {
            HandedFileResult::Dropped
        } else {
            HandedFileResult::Unknown
        };
        return Start::Ready(read.answer(result));
    };
    match read.from.cmp(&row.size) {
        core::cmp::Ordering::Greater => Start::Ready(read.answer(HandedFileResult::Unknown)),
        core::cmp::Ordering::Equal => Start::Ready(read.piece(row, Box::new([]))),
        core::cmp::Ordering::Less => {
            Start::Load(Range::HandedPiece { task: read.task, number: read.number, index: read.index() })
        }
    }
}

#[must_use]
pub fn loaded(forge: &forge::Domain, read: Flight, rows: Option<Box<[Record]>>) -> Delivery {
    match forge.handed_file(read.task, read.number) {
        Some(record) => match piece(read, record, rows) {
            Some(bytes) => read.piece(record, bytes),
            None => read.busy(),
        },
        None => read.answer(HandedFileResult::Dropped),
    }
}

fn piece(read: Flight, record: &forge::HandedFileRecord, rows: Option<Box<[Record]>>) -> Option<Box<[u8]>> {
    let rows = rows?;
    if rows.len() != 1 {
        return None;
    }
    let Record::Forge { row } = rows.into_iter().next()? else { return None };
    let forge::Stored::HandedPiece { piece, task, number, index } = *row else { return None };
    let start = index.checked_mul(forge::HANDED_PIECE_BYTES)?;
    let length = record.size.checked_sub(start)?.min(forge::HANDED_PIECE_BYTES);
    if task != read.task || number != read.number || index != read.index() || piece.bytes.len() != usize_of(length) {
        return None;
    }
    let offset = usize_of(read.from.checked_sub(start)?);
    if offset == 0 { Some(piece.bytes) } else { Some(piece.bytes.get(offset..)?.into()) }
}
