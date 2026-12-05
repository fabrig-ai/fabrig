//! A visible task's kept file, one store piece at a time (temper/docs/design/domain/copies/files.md, 5.1).
use super::{Decision, Delivery, Domain, Env, Limits, emit, forge};
use crate::boundary::{Read, delivery_output};
use crate::{ForgeReadAnswer, HandedFilePiece, HandedFileResult, Range, Record};
use alloc::boxed::Box;
use jig_domain_core::reads::{Answer, Why};
use skein_lib::{Id, ReplyTo, Token, usize_of};

#[derive(Clone, Copy, Hash, Debug)]
pub(crate) struct Flight {
    pub(crate) to: Token,
    pub(crate) task: u64,
    pub(crate) number: u64,
    pub(crate) from: u32,
}

impl Flight {
    fn index(self) -> u32 {
        self.from / forge::HANDED_PIECE_BYTES
    }

    fn answer(self, result: HandedFileResult) -> Delivery {
        Delivery::ForgeRead { reply: ReplyTo::new(self.to), answer: ForgeReadAnswer::HandedFile(result) }
    }

    fn busy(self) -> Delivery {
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

pub(super) fn start(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, read: Flight) {
    let Some(row) = domain.forge.handed_file(read.task, read.number) else {
        let copy = domain.forge.copy(read.task);
        let result = if let Some(copy) = copy
            && read.number != 0
            && read.number <= copy.handed_files
        {
            HandedFileResult::Dropped
        } else {
            HandedFileResult::Unknown
        };
        emit(decision, &env.limits, read.answer(result));
        return;
    };
    if read.from > row.size {
        emit(decision, &env.limits, read.answer(HandedFileResult::Unknown));
    } else if read.from == row.size {
        emit(decision, &env.limits, read.piece(row, Box::new([])));
    } else if !domain.loads.has_room() {
        emit(decision, &env.limits, read.busy());
    } else {
        let range = Range::HandedPiece { task: read.task, number: read.number, index: read.index() };
        match domain.archive_reads.insert(Some(Read::HandedFile(read))) {
            Ok(id) => emit(decision, &env.limits, Delivery::Load { waiter: id.token(), range, after: None }),
            Err(_) => emit(decision, &env.limits, read.busy()),
        }
    }
}

fn take(domain: &mut Domain, waiter: Token) -> Option<Flight> {
    let Some(Read::HandedFile(read)) = crate::archive::take_read(domain, waiter) else { return None };
    domain.archive_reads.retire(Id::from_token(waiter));
    Some(read)
}

pub(crate) fn failed(domain: &mut Domain, waiter: Token) {
    if let Some(read) = take(domain, waiter) {
        let _sent = crate::domain::now(domain, delivery_output(read.busy()));
    }
}

pub(crate) fn loaded(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    waiter: Token,
    rows: Option<Box<[Record]>>,
) {
    let Some(read) = take(domain, waiter) else { return };
    let answer = match domain.forge.handed_file(read.task, read.number) {
        Some(record) => match piece(read, record, rows) {
            Some(bytes) => read.piece(record, bytes),
            None => read.busy(),
        },
        None => read.answer(HandedFileResult::Dropped),
    };
    emit(decision, &env.limits, answer);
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
