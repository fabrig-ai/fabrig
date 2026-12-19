//! Files a person sends to a chat, as the chat's page shows them, and what the chat's agent finds in its workspace:
//! the line that wakes it, the files it may read, and the tell that they reached it.
use crate::palette::HOME;
use crate::{CHANNEL, D};
use jig_domain_tasks as tasks;
use skein_lib::{List, sha256};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_world::starting;
use temper_protocol_worker_wire::v1 as wire;

/// The most a piece of a sent file holds: the files are cut at it.
pub const FILE_PIECE: usize = 65_536;

/// What the engine answers a start or a piece of a sent file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Sending {
    /// The file's number, the bytes it holds so far, and whether it is whole and waiting for its agent.
    Sent { number: u64, received: u32, whole: bool },
    /// The words that refuse it.
    Refused(String),
}

/// Where a sent file stands, as the chat's page shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileState {
    /// Still arriving, with the bytes held so far.
    Incoming(u32),
    /// Whole, waiting for the agent's next turn.
    Waiting,
    /// Reached the workspace of this run.
    Sent(u64),
}

/// One sent file as the chat's page lists it, newest first.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChatFile {
    pub number: u64,
    pub name: String,
    pub size: u32,
    pub state: FileState,
}

/// What a chat's run found of its files when it was told to receive them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Receipt {
    /// The run that received them.
    pub run: u64,
    /// The holding words its run heard.
    pub told: Vec<String>,
    /// The directory its workspace puts the files in.
    pub directory: String,
    /// The directory it puts files to hand its person in, and what it may put there: bytes each, files, bytes.
    pub to_hand: (String, u32, u32, u32),
    /// The files it read, by name, and their bytes.
    pub files: Vec<(String, Vec<u8>)>,
}

impl D {
    /// The person starts sending `name` to the chat: its size and digest, no bytes yet.
    pub fn start_sending(&mut self, chat: u64, name: &str, bytes: &[u8]) -> Sending {
        let size = u32::try_from(bytes.len()).expect("a file the story sends is small");
        let start =
            forge_top::SendFile { task: chat, name: name.as_bytes().into(), size, sha256: sha256::digest(bytes) };
        self.sending(forge_top::Ask::SendFile(start))
    }

    /// The person sends the bytes of file `number` from `offset`, up to a piece.
    pub fn send_piece(&mut self, chat: u64, number: u64, offset: usize, bytes: &[u8]) -> Sending {
        let offset = u32::try_from(offset).expect("a file the story sends is small");
        self.sending(forge_top::Ask::FilePiece(forge_top::FilePiece {
            task: chat,
            number,
            offset,
            bytes: bytes.into(),
        }))
    }

    /// The person sends the whole file, a piece at a time: its number. The deployment is not run on.
    pub fn send_file(&mut self, chat: u64, name: &str, bytes: &[u8]) -> u64 {
        let Sending::Sent { number, .. } = self.start_sending(chat, name, bytes) else {
            panic!("{name} was refused at its start")
        };
        for (index, piece) in bytes.chunks(FILE_PIECE).enumerate() {
            let sent = self.send_piece(chat, number, index * FILE_PIECE, piece);
            assert!(matches!(sent, Sending::Sent { .. }), "{name}'s piece {index} was refused: {sent:?}");
        }
        number
    }

    fn sending(&mut self, ask: forge_top::Ask) -> Sending {
        let key = self.next_key();
        let answer = starting::application(&mut self.world, key, u64::from(key), engine::Application::Forge(ask));
        match answer {
            engine::ApplicationAnswer::File(forge_top::FileAnswer::Sent { number, received, admitted, .. }) => {
                Sending::Sent { number, received, whole: admitted }
            }
            engine::ApplicationAnswer::File(forge_top::FileAnswer::Refused(words)) => {
                Sending::Refused(String::from_utf8_lossy(&words).into_owned())
            }
            other => panic!("a sent file's answer: {other:?}"),
        }
    }

    /// The files sent to the chat, as its page lists them: the newest first.
    pub fn chat_files(&mut self, chat: u64) -> Vec<ChatFile> {
        let project = self.projects.get(&chat).copied().unwrap_or(HOME);
        let Some(view) = self.world.party_copy(project, chat) else { return Vec::new() };
        view.sent_files
            .iter()
            .map(|line| ChatFile {
                number: line.number,
                name: String::from_utf8_lossy(&line.name).into_owned(),
                size: line.size,
                state: match line.state {
                    forge_top::SentFileState::Incoming { received } => FileState::Incoming(received),
                    forge_top::SentFileState::Waiting => FileState::Waiting,
                    forge_top::SentFileState::Sent { run } => FileState::Sent(run),
                },
            })
            .collect()
    }

    /// What the chat's runs found of the files they were told to receive (`Act::Receive`), in the order they ran.
    #[must_use]
    pub fn files_received(&self, chat: u64) -> Vec<Receipt> {
        self.received.iter().filter(|(task, _)| *task == chat).map(|(_, receipt)| receipt.clone()).collect()
    }

    /// The run reads every file its workspace lists, a piece at a time, and tells it received them.
    pub(crate) fn receive_files(&mut self, run: &engine::Assignment) {
        let item = run.workspace.files.clone().expect("a chat's workspace lists its files");
        let told = run
            .messages
            .iter()
            .filter(|word| word.kind == tasks::MessageKind::Holding)
            .map(|word| String::from_utf8_lossy(&word.words).into_owned())
            .collect();
        let at = (CHANNEL, run.task, run.attempt);
        let mut files = Vec::new();
        for file in &item.waiting {
            let mut bytes = Vec::new();
            while bytes.len() < usize::try_from(file.size).expect("a file the story sends is small") {
                let offset = u32::try_from(bytes.len()).expect("a file the story sends is small");
                let asked = wire::Ask::WaitingPiece(wire::WaitingPiece { number: file.number, offset });
                let Some(wire::Answer::Piece(piece)) = self.world.ask_worker(at, &asked) else {
                    panic!("file {} has no piece at {offset}", file.number)
                };
                bytes.extend_from_slice(&piece.bytes);
            }
            files.push((String::from_utf8_lossy(&file.name).into_owned(), bytes));
        }
        let numbers: Box<[u64]> = item.waiting.iter().map(|file| file.number).collect();
        let tell = wire::Ask::Received(wire::Received { numbers: List::from_boxed(numbers) });
        assert_eq!(self.world.ask_worker(at, &tell), Some(wire::Answer::Kept), "the tell of received files");
        let receipt = Receipt {
            run: run.attempt,
            told,
            directory: String::from_utf8_lossy(&item.received).into_owned(),
            to_hand: (
                String::from_utf8_lossy(&item.to_hand).into_owned(),
                item.hand.file_bytes,
                item.hand.files,
                item.hand.bytes,
            ),
            files,
        };
        self.received.push((run.task, receipt));
        self.world.scripted_read_inbox(run);
        self.finish(run, tasks::TaskResult::Report { raised: Box::new([]), words: b"Got them".as_slice().into() });
    }
}
