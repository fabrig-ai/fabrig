//! A visible task's kept file, one store piece at a time.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handed_piece_starts_at_the_requested_byte() {
        const TASK: u64 = 11;
        const NUMBER: u64 = 1;
        const PIECE: u32 = forge::HANDED_PIECE_BYTES;
        const INSIDE: u32 = 7;
        const FIRST: &[u8] = &[0x5c; 65_536];
        const LAST: &[u8] = b"last piece";
        let size = PIECE.saturating_add(u32::try_from(LAST.len()).expect("short last piece"));
        let file = forge::HandedFileRecord {
            task: TASK,
            number: NUMBER,
            name: b"a.bin".as_slice().into(),
            size,
            sha256: [8; 32],
            attempt: 1,
            at: 0,
            received: size,
        };
        let rows = [
            (0, 0, FIRST, FIRST),
            (INSIDE, 0, FIRST, FIRST.get(usize_of(INSIDE)..).expect("within first piece")),
            (PIECE, 1, LAST, LAST),
            (PIECE.saturating_add(INSIDE), 1, LAST, b"ece"),
        ];
        for (from, index, stored, expected) in rows {
            let read = Flight { to: Token::new(1), task: TASK, number: NUMBER, from };
            let row = forge::Stored::HandedPiece {
                task: TASK,
                number: NUMBER,
                index,
                piece: forge::ChatFilePiece { bytes: stored.into() },
            };
            let rows = Box::new([Record::Forge { row: Box::new(row) }]);
            let bytes = piece(read, &file, Some(rows)).expect("the requested piece");
            assert_eq!(bytes.as_ref(), expected, "offset {from}");
        }
    }
}
