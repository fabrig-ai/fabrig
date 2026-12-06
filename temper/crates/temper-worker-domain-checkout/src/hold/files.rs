//! The tail of prepare and the file exchange at the end of a run.
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Queue, Token, bytes, sha256, usize_of};

use crate::{
    files::{
        Answer, Ask, Done, Entry, FilesItem, HandBounds, Operation, PIECE_BYTES, Place, Report, UNHANDED_FILES, Unhand,
        Unhanded, WaitingFile, report_name, valid_name,
    },
    git,
};

use super::Holding;

#[derive(Debug)]
pub(super) struct Held {
    item: FilesItem,
    prepared: bool,
    receive: Receive,
    at: u32,
    numbers: List<u64>,
}

#[derive(Debug)]
enum Receive {
    MakeReceived,
    MakeHand,
    Piece(Incoming),
    Write { file: Incoming, end: u32 },
    Rename { name: Box<[u8]> },
    Remove { after: After },
    Tell,
}

#[derive(Debug)]
struct Incoming {
    name: Box<[u8]>,
    offset: u32,
    digest: sha256::Sha256,
}

#[derive(Debug)]
enum After {
    Skip,
    Fail(Box<[u8]>),
    Abort,
}

pub(super) enum Fetch {
    Io(git::Op),
    Ask(Ask),
    Prepared,
    Failed(Box<[u8]>),
    Aborted,
}

impl Held {
    pub fn new(item: FilesItem) -> Self {
        let count = u32::try_from(item.waiting.len()).expect("checked files item");
        Self { item, prepared: false, receive: Receive::MakeReceived, at: 0, numbers: List::with_capacity(count) }
    }

    pub const fn prepared(&self) -> bool {
        self.prepared
    }

    pub fn make(&self, disk: Token) -> git::Op {
        file_op(disk, &self.item.received, Operation::Make)
    }

    pub fn waiting(&self) -> bool {
        match self.receive {
            Receive::Piece(_) | Receive::Tell => true,
            Receive::MakeReceived
            | Receive::MakeHand
            | Receive::Write { .. }
            | Receive::Rename { .. }
            | Receive::Remove { .. } => false,
        }
    }

    pub fn done(&mut self, disk: Token, hold: Token, done: git::Done, abort: bool) -> Fetch {
        let old = core::mem::replace(&mut self.receive, Receive::MakeReceived);
        let succeeded = done == git::Done::Succeeded;
        match old {
            Receive::MakeReceived if succeeded && !abort => {
                self.receive = Receive::MakeHand;
                Fetch::Io(file_op(disk, &self.item.to_hand, Operation::Make))
            }
            Receive::MakeHand if succeeded && !abort => self.next(hold),
            Receive::Write { file, end } => self.written(disk, file, end, succeeded, abort),
            Receive::Rename { name } if !succeeded => {
                let after = if abort {
                    After::Abort
                } else {
                    After::Fail(b"could not install a received file".as_slice().into())
                };
                self.discard(disk, name, after)
            }
            Receive::Rename { .. } if !abort => {
                let number = self.file().number;
                self.numbers.push(number).expect("one number per waiting file");
                self.skip(hold)
            }
            Receive::Remove { after } => match after {
                After::Abort | After::Skip | After::Fail(_) if abort => Fetch::Aborted,
                After::Abort => Fetch::Aborted,
                After::Fail(words) => Fetch::Failed(words),
                After::Skip if succeeded => self.skip(hold),
                After::Skip => Fetch::Failed(b"could not remove a partial received file".as_slice().into()),
            },
            Receive::MakeReceived | Receive::MakeHand | Receive::Rename { .. } => {
                if abort {
                    Fetch::Aborted
                } else {
                    Fetch::Failed(b"could not make the chat's file directories".as_slice().into())
                }
            }
            Receive::Piece(_) | Receive::Tell => unreachable!("prepare is waiting for the engine"),
        }
    }

    pub fn answer(&mut self, disk: Token, hold: Token, answer: Answer) -> Fetch {
        let old = core::mem::replace(&mut self.receive, Receive::MakeReceived);
        match old {
            Receive::Tell => match answer {
                Answer::Kept => {
                    self.prepared = true;
                    Fetch::Prepared
                }
                Answer::Unadmitted { words } => Fetch::Failed(words),
                Answer::Piece { .. } | Answer::NotWaiting | Answer::Handed | Answer::Unanswered => {
                    Fetch::Failed(b"the engine did not keep the received tell".as_slice().into())
                }
            },
            Receive::Piece(file) => match answer {
                Answer::Piece { bytes } => self.piece(disk, file, bytes),
                Answer::NotWaiting => {
                    if file.offset == 0 {
                        self.skip(hold)
                    } else {
                        self.discard(disk, file.name, After::Skip)
                    }
                }
                Answer::Unadmitted { words } => self.failed_file(disk, file, words),
                Answer::Kept | Answer::Handed | Answer::Unanswered => {
                    self.failed_file(disk, file, b"the engine did not answer a waiting piece".as_slice().into())
                }
            },
            Receive::MakeReceived
            | Receive::MakeHand
            | Receive::Write { .. }
            | Receive::Rename { .. }
            | Receive::Remove { .. } => {
                unreachable!("only a waiting ask is answered")
            }
        }
    }

    pub fn abort_wait(&mut self, disk: Token) -> Fetch {
        let old = core::mem::replace(&mut self.receive, Receive::MakeReceived);
        if let Receive::Piece(file) = old
            && file.offset > 0
        {
            return self.discard(disk, file.name, After::Abort);
        }
        Fetch::Aborted
    }

    fn next(&mut self, hold: Token) -> Fetch {
        let Some(file) = self.item.waiting.get(usize_of(self.at)) else {
            self.receive = Receive::Tell;
            return Fetch::Ask(Ask::Received {
                numbers: core::mem::replace(&mut self.numbers, List::uncapped()).into_boxed(),
            });
        };
        let number = file.number;
        let name = bytes::concat(&[
            b".waiting-",
            Decimal::of(hold.raw()).as_bytes(),
            b"-",
            Decimal::of(u64::from(self.at)).as_bytes(),
        ]);
        self.ask_piece(name, number, 0, sha256::Sha256::new())
    }

    fn ask_piece(&mut self, name: Box<[u8]>, number: u64, offset: u32, digest: sha256::Sha256) -> Fetch {
        self.receive = Receive::Piece(Incoming { name, offset, digest });
        Fetch::Ask(Ask::WaitingPiece { number, offset })
    }

    fn file(&self) -> &WaitingFile {
        self.item.waiting.get(usize_of(self.at)).expect("the waiting file in progress")
    }

    fn skip(&mut self, hold: Token) -> Fetch {
        self.at = self.at.checked_add(1).expect("bounded waiting files");
        self.next(hold)
    }

    fn piece(&mut self, disk: Token, mut file: Incoming, bytes: Box<[u8]>) -> Fetch {
        let remaining = self.file().size.checked_sub(file.offset).expect("pieces inside the file");
        let expected = remaining.min(PIECE_BYTES);
        if bytes.len() != usize_of(expected) {
            return self.failed_file(disk, file, b"a received piece is the wrong size".as_slice().into());
        }
        file.digest.update(&bytes);
        let end = file.offset.checked_add(expected).expect("inside the file's size");
        let operation = Operation::Write { name: file.name.clone(), offset: file.offset, bytes };
        self.receive = Receive::Write { file, end };
        Fetch::Io(file_op(disk, &self.item.received, operation))
    }

    fn written(&mut self, disk: Token, file: Incoming, end: u32, succeeded: bool, abort: bool) -> Fetch {
        if !succeeded || abort {
            let after =
                if abort { After::Abort } else { After::Fail(b"could not write a received piece".as_slice().into()) };
            // A failed exclusive create/write cleans up its own new file. Only a
            // successful first piece or a later write can leave a file we own.
            return if succeeded || file.offset > 0 {
                self.discard(disk, file.name, after)
            } else if let After::Fail(words) = after {
                Fetch::Failed(words)
            } else {
                Fetch::Aborted
            };
        }
        let waiting = self.file();
        if end < waiting.size {
            return self.ask_piece(file.name, waiting.number, end, file.digest);
        }
        if file.digest.finish() != waiting.sha256 {
            return self.discard(
                disk,
                file.name,
                After::Fail(b"the received file doesn't match its SHA-256".as_slice().into()),
            );
        }
        let op = Operation::Rename { from: file.name.clone(), to: waiting.name.clone() };
        self.receive = Receive::Rename { name: file.name };
        Fetch::Io(file_op(disk, &self.item.received, op))
    }

    fn failed_file(&mut self, disk: Token, file: Incoming, words: Box<[u8]>) -> Fetch {
        if file.offset == 0 { Fetch::Failed(words) } else { self.discard(disk, file.name, After::Fail(words)) }
    }

    fn discard(&mut self, disk: Token, name: Box<[u8]>, after: After) -> Fetch {
        self.receive = Receive::Remove { after };
        Fetch::Io(file_op(disk, &self.item.received, Operation::Remove { name }))
    }
}

#[derive(Debug)]
pub(super) struct Handing {
    at: Place,
    bounds: HandBounds,
    phase: HandStep,
    entries: Queue<Entry>,
    files: u32,
    bytes: u32,
    unhanded: List<Unhanded>,
    more: u32,
}

#[derive(Debug)]
enum HandStep {
    List,
    Read { name: Box<[u8]> },
    Send(Sending),
    Remove { name: Box<[u8]> },
}

#[derive(Debug)]
struct Sending {
    name: Box<[u8]>,
    bytes: Box<[u8]>,
    sha256: [u8; 32],
    offset: u32,
    end: u32,
}

pub(super) enum Hand {
    Io(git::Op),
    Ask(Ask),
    Finished(Report),
}

impl Handing {
    pub fn start(holding: &Holding) -> (Self, Hand) {
        let files = holding.files.as_deref().expect("assigned file directories");
        let at = Place { workspace: holding.disk, directory: files.item.to_hand.clone() };
        let op = git::Op::ChatFiles { at: at.clone(), operation: Box::new(Operation::List) };
        (
            Self {
                at,
                bounds: files.item.hand,
                phase: HandStep::List,
                entries: Queue::uncapped(),
                files: 0,
                bytes: 0,
                unhanded: List::with_capacity(UNHANDED_FILES),
                more: 0,
            },
            Hand::Io(op),
        )
    }

    pub fn waiting(&self) -> bool {
        match self.phase {
            HandStep::Send(_) => true,
            HandStep::List | HandStep::Read { .. } | HandStep::Remove { .. } => false,
        }
    }

    pub fn done(&mut self, done: git::Done, abort: bool) -> Hand {
        let old = core::mem::replace(&mut self.phase, HandStep::List);
        match old {
            HandStep::List => {
                if let git::Done::ChatFiles(Done::Listed(entries)) = done {
                    for entry in entries {
                        self.entries.push(entry);
                    }
                }
            }
            HandStep::Read { name } if abort => self.stayed(&name, Unhand::Unanswered),
            HandStep::Read { name } => {
                if let git::Done::ChatFiles(done) = done {
                    match done {
                        Done::Read(bytes) => return self.read(name, bytes),
                        Done::NotRegular => self.stayed(&name, Unhand::NotRegular),
                        Done::TooLarge => self.stayed(&name, Unhand::TooLarge),
                        Done::PastTurn => self.stayed(&name, Unhand::PastTurn),
                        Done::Listed(_) => unreachable!("read cannot list a directory"),
                    }
                } else {
                    self.stayed(&name, Unhand::Unreadable);
                }
            }
            HandStep::Remove { name } => {
                if done != git::Done::Succeeded {
                    self.stayed(&name, Unhand::Unreadable);
                }
            }
            HandStep::Send(_) => unreachable!("a hand is waiting for the engine"),
        }
        if abort { self.unanswered() } else { self.next() }
    }

    fn read(&mut self, name: Box<[u8]>, bytes: Box<[u8]>) -> Hand {
        let size = u32::try_from(bytes.len()).expect("read within the file bound");
        if size > self.bounds.file_bytes {
            self.stayed(&name, Unhand::TooLarge);
        } else if self.files == self.bounds.files || size > self.left() {
            self.stayed(&name, Unhand::PastTurn);
        } else {
            let sha256 = sha256::digest(&bytes);
            return self.send(Sending { name, bytes, sha256, offset: 0, end: 0 });
        }
        self.next()
    }

    pub fn answer(&mut self, answer: Answer) -> Hand {
        let HandStep::Send(mut file) = core::mem::replace(&mut self.phase, HandStep::List) else {
            unreachable!("an answer is for a hand in flight");
        };
        let last = usize_of(file.end) == file.bytes.len();
        match answer {
            Answer::Kept if !last => {
                file.offset = file.end;
                self.send(file)
            }
            Answer::Handed if last => {
                self.files = self.files.checked_add(1).expect("within turn's file bound");
                self.bytes = self.bytes.checked_add(file.end).expect("within turn's byte bound");
                let op = self.op(Operation::Remove { name: file.name.clone() });
                self.phase = HandStep::Remove { name: file.name };
                op
            }
            Answer::Unadmitted { words } => {
                self.stayed(&file.name, Unhand::Refused { words });
                self.next()
            }
            Answer::Kept | Answer::Handed | Answer::Unanswered | Answer::NotWaiting | Answer::Piece { .. } => {
                self.stayed(&file.name, Unhand::Unanswered);
                self.unanswered()
            }
        }
    }

    fn left(&self) -> u32 {
        self.bounds.bytes.checked_sub(self.bytes).expect("within turn's byte bound")
    }

    fn next(&mut self) -> Hand {
        while let Some(entry) = self.entries.pop() {
            let name = entry.name;
            if !entry.regular {
                self.stayed(&name, Unhand::NotRegular);
            } else if !valid_name(&name) {
                self.stayed(&name, Unhand::Name);
            } else {
                let turn_bytes = if self.files < self.bounds.files { Some(self.left()) } else { None };
                let op =
                    self.op(Operation::Read { name: name.clone(), file_bytes: self.bounds.file_bytes, turn_bytes });
                self.phase = HandStep::Read { name };
                return op;
            }
        }
        self.finished()
    }

    fn op(&self, operation: Operation) -> Hand {
        Hand::Io(git::Op::ChatFiles { at: self.at.clone(), operation: Box::new(operation) })
    }

    fn send(&mut self, mut file: Sending) -> Hand {
        let size = u32::try_from(file.bytes.len()).expect("a file fits its checked size");
        file.end = file.offset.saturating_add(PIECE_BYTES).min(size);
        let piece = file.bytes.get(usize_of(file.offset)..usize_of(file.end)).expect("the piece lies inside the file");
        let ask =
            Ask::Hand { name: file.name.clone(), size, sha256: file.sha256, offset: file.offset, bytes: piece.into() };
        self.phase = HandStep::Send(file);
        Hand::Ask(ask)
    }

    fn unanswered(&mut self) -> Hand {
        while let Some(entry) = self.entries.pop() {
            self.stayed(&entry.name, Unhand::Unanswered);
        }
        self.finished()
    }

    fn stayed(&mut self, name: &[u8], why: Unhand) {
        if self.unhanded.len() < UNHANDED_FILES {
            self.unhanded.push(Unhanded { name: report_name(name), why }).expect("room for a reported entry");
        } else {
            self.more = self.more.saturating_add(1);
        }
    }

    fn finished(&mut self) -> Hand {
        let unhanded = core::mem::replace(&mut self.unhanded, List::with_capacity(0)).into_boxed();
        Hand::Finished(Report { unhanded, more: self.more })
    }
}

fn file_op(workspace: Token, directory: &[u8], operation: Operation) -> git::Op {
    git::Op::ChatFiles { at: Place { workspace, directory: directory.into() }, operation: Box::new(operation) }
}
