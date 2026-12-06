use super::{PIECE, destination, family, prefix};
use crate::{
    jig::{
        self, FileEnd, Printed,
        call::number,
        runner::{Called, Out},
    },
    root::Limits,
};
use alloc::boxed::Box;
use jig_client::{Client, Event, Handle, Readable, Readout, contract as c};
use skein_lib::{Decimal, List, Map, Queue, Writer, bytes, sha256};
use temper_client_domain_forge::owner::Owner;
use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

#[derive(Debug)]
pub(super) struct Download {
    called: Called,
    task: u64,
    number: u64,
    part: u32,
    from: u32,
    file: Option<File>,
    explaining_absence: bool,
}

#[derive(Debug)]
struct File {
    name: Box<[u8]>,
    size: u32,
    sha256: [u8; 32],
    pieces: List<Box<[u8]>>,
}

pub(super) fn start(active: &mut Map<u32, Download>, called: Called, out: &mut Queue<Out>) {
    let task = number(&called.call, 0).expect("checked task");
    let number = number(&called.call, 1).expect("checked file number");
    let id = called.call_number;
    let pending = Download { called, task, number, part: 0, from: 0, file: None, explaining_absence: false };
    pending.read(out);
    let _prior = active.insert(id, pending).expect("reserved download");
}

impl Download {
    fn handle(&self) -> Handle {
        Handle {
            asker: Owner::Forge.asker(),
            number: (u64::from(self.called.call_number) << 32_u32) | u64::from(self.part),
        }
    }
    fn read(&self, out: &mut Queue<Out>) {
        let read = if self.explaining_absence {
            Readable::Jig(c::Read::Task { task: self.task })
        } else {
            let read = w::Read::HandedFile(w::HandedFileRead { task: self.task, number: self.number, from: self.from });
            Readable::Family {
                scope: c::Scope::Deployment,
                window: c::Window { rows: 1, after: None },
                record: family(wire::reading(&w::Reading { read })),
            }
        };
        out.push(Out::Client { event: Event::Read { handle: self.handle(), read } });
    }
    fn add(&mut self, piece: w::HandedFilePiece) -> Result<bool, &'static [u8]> {
        const MALFORMED: &[u8] = b"malformed handed file piece";
        let len = u32::try_from(piece.bytes.len()).expect("bounded wire piece");
        let left = piece.size.checked_sub(self.from).ok_or(MALFORMED)?;
        if piece.from != self.from || len != left.min(PIECE) {
            return Err(MALFORMED);
        }
        if let Some(file) = &self.file
            && (file.name != piece.name || file.size != piece.size || file.sha256 != piece.sha256)
        {
            return Err(MALFORMED);
        }
        let file = self.file.get_or_insert(File {
            name: piece.name,
            size: piece.size,
            sha256: piece.sha256,
            pieces: List::with_capacity(piece.size.div_ceil(PIECE).max(1)),
        });
        file.pieces.push(piece.bytes).expect("each piece advances, except an empty file");
        self.from = self.from.checked_add(len).expect("piece fits in the file");
        Ok(self.from == file.size)
    }
    fn complete(&mut self) -> Printed {
        let file = self.file.take().expect("whole file");
        let mut hash = sha256::Sha256::new();
        for piece in &file.pieces {
            hash.update(piece);
        }
        if hash.finish() != file.sha256 {
            return self.refuse(b"handed file ", b"'s bytes don't match its SHA-256");
        }
        let mut joined = Writer::new(skein_lib::usize_of(file.size));
        for piece in &file.pieces {
            joined.put(piece).expect("checked file size");
        }
        let bytes = joined.finish();
        if let Some(path) = destination(&self.called.call) {
            let size = Decimal::of(u64::from(file.size));
            let stdout = bytes::concat(&[b"wrote ", path, b": ", &file.name, b", ", size.as_bytes(), b" bytes\n"]);
            Printed { file: FileEnd::Download { path: path.into(), bytes }, status: 0, stdout, stderr: Box::default() }
        } else {
            Printed { file: FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::default() }
        }
    }
    fn refuse(&self, before: &[u8], after: &[u8]) -> Printed {
        let number = Decimal::of(self.number);
        jig::render::failure(&bytes::concat(&[before, number.as_bytes(), after]), self.called.json, 2)
    }
}

pub(super) fn page(
    active: &mut Map<u32, Download>,
    client: &Client,
    limits: &Limits,
    handle: Handle,
    page: &Readout,
    out: &mut Queue<Out>,
) {
    let id = prefix(handle.number);
    let Some(pending) = active.get(&id) else { return };
    if pending.handle() != handle {
        return;
    }
    let mut pending = active.remove(&id).expect("active download");
    if pending.explaining_absence {
        let printed = match page {
            Readout::Jig(c::ReadResult::Value(_)) => {
                jig::render::failure(b"handed file read unavailable", pending.called.json, 1)
            }
            Readout::Jig(c::ReadResult::None(_))
            | Readout::Limit
            | Readout::Family { .. }
            | Readout::NotServed { .. } => {
                jig::render::read(page, client, handle, pending.called.json, &limits.tools, &crate::root::Parts)
            }
        };
        out.push(Out::Printed { number: pending.called.number, printed });
        return;
    }
    let task = Decimal::of(pending.task);
    let printed = match page {
        Readout::Family { family: wire::FORGE, record: Some(record) } => match decode(record) {
            Some(w::HandedFileResult::Piece(piece)) => match pending.add(piece) {
                Ok(true) => pending.complete(),
                Ok(false) => {
                    pending.part =
                        pending.part.checked_add(1).expect("every nonfinal piece advances within a u32 file");
                    pending.read(out);
                    let _prior = active.insert(id, pending).expect("reserved download");
                    return;
                }
                Err(why) => jig::render::failure(why, pending.called.json, 1),
            },
            Some(w::HandedFileResult::Dropped) => {
                let ending = bytes::concat(&[b" of task ", task.as_bytes(), b" is no longer kept"]);
                pending.refuse(b"handed file ", &ending)
            }
            Some(w::HandedFileResult::Unknown) => {
                let beginning = bytes::concat(&[b"task ", task.as_bytes(), b" handed no file "]);
                pending.refuse(&beginning, b"")
            }
            None => jig::render::failure(b"malformed handed file answer", pending.called.json, 1),
        },
        Readout::Family { family: wire::FORGE, record: None } => {
            // Family reads hide the reason for an absent document. The task read
            // preserves it, so a hidden task refuses as task show does.
            pending.file = None;
            pending.explaining_absence = true;
            pending.part = pending.part.checked_add(1).expect("bounded file pieces and one explanation");
            pending.read(out);
            let _prior = active.insert(id, pending).expect("reserved download");
            return;
        }
        other @ (Readout::Limit | Readout::Jig(_) | Readout::Family { .. } | Readout::NotServed { .. }) => {
            jig::render::read(other, client, handle, pending.called.json, &limits.tools, &crate::root::Parts)
        }
    };
    out.push(Out::Printed { number: pending.called.number, printed });
}

fn decode(record: &[u8]) -> Option<w::HandedFileResult> {
    let mut reader = skein_lib::Reader::new(record);
    let answer = w::HandedFileAnswer::decode(&w::CEILINGS, &mut reader).ok()?;
    reader.is_empty().then_some(answer.result)
}
