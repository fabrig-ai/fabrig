//! A call's two output streams (temper/docs/design/client/ctl/mcp.md, 5).
use skein_io::{self as io, kernel::Fd};
use skein_lib::{
    Token,
    stream::{Down, Read, Up},
};
use std::collections::VecDeque;

pub(crate) fn error_line(why: &[u8]) -> Box<[u8]> {
    [b"temper ctl: ", why, b"\n"].concat().into_boxed_slice()
}

pub(crate) enum Output {
    Pipes(Pipes),
    Bytes([Vec<u8>; 2]),
}
impl Output {
    pub(crate) fn pipes(io: &mut io::Io, stdout: Fd, stderr: Fd, room: u32) -> Self {
        Self::Pipes(Pipes::new(io, stdout, stderr, room))
    }
    pub(crate) fn bytes() -> Self {
        Self::Bytes(Default::default())
    }
    pub(crate) fn push(&mut self, stderr: bool, bytes: Box<[u8]>) {
        match self {
            Self::Pipes(pipes) => pipes.push(stderr, bytes),
            Self::Bytes(streams) => streams[usize::from(stderr)].extend_from_slice(&bytes),
        }
    }
    pub(crate) fn event(&mut self, owner: Token, up: &Up) -> Option<io::Request> {
        match self {
            Self::Pipes(pipes) => pipes.event(owner, up),
            Self::Bytes(_) => None,
        }
    }
    pub(crate) fn requests(&mut self) -> Vec<io::Request> {
        match self {
            Self::Pipes(pipes) => pipes.requests(),
            Self::Bytes(_) => Vec::new(),
        }
    }
    pub(crate) fn close(&mut self, abort: bool) -> Vec<io::Request> {
        match self {
            Self::Pipes(pipes) => pipes.close(abort),
            Self::Bytes(streams) => {
                if abort {
                    *streams = Default::default();
                }
                Vec::new()
            }
        }
    }
    pub(crate) fn drained(&self) -> bool {
        match self {
            Self::Pipes(pipes) => pipes.is_empty(),
            Self::Bytes(_) => true,
        }
    }
    pub(crate) fn take(&mut self) -> [Box<[u8]>; 2] {
        let Self::Bytes(streams) = self else { unreachable!("only a hosted call returns bytes") };
        core::mem::take(streams).map(Vec::into_boxed_slice)
    }
}

pub(crate) struct Pipes {
    streams: [Token; 2],
    pending: [VecDeque<Box<[u8]>>; 2],
    sent: [usize; 2],
    waiting: [bool; 2],
    room: u32,
}
impl Pipes {
    pub(crate) fn new(io: &mut io::Io, stdout: Fd, stderr: Fd, room: u32) -> Self {
        Self {
            streams: [
                io.adopt_write_pipe(stdout, None).expect("stdout slot"),
                io.adopt_write_pipe(stderr, None).expect("stderr slot"),
            ],
            pending: Default::default(),
            sent: [0; 2],
            waiting: [false; 2],
            room,
        }
    }
    pub(crate) fn push(&mut self, stderr: bool, bytes: Box<[u8]>) {
        if !bytes.is_empty() {
            let index = usize::from(stderr);
            assert!(self.pending[index].len() < 64, "bounded output lines");
            self.pending[index].push_back(bytes);
        }
    }
    pub(crate) fn event(&mut self, owner: Token, up: &Up) -> Option<io::Request> {
        let index = self.streams.iter().position(|stream| *stream == owner)?;
        match up {
            Up::Room => {
                let bytes = self.pending[index].front().expect("output demand has bytes");
                let start = self.sent[index];
                let end = start.saturating_add(usize::try_from(self.room).expect("u32 fits")).min(bytes.len());
                let chunk = bytes[start..end].into();
                if end == bytes.len() {
                    let _finished = self.pending[index].pop_front();
                    self.sent[index] = 0;
                } else {
                    self.sent[index] = end;
                }
                self.waiting[index] = false;
                Some(io::Request::Stream { stream: owner, down: Down::Send(chunk) })
            }
            Up::Failed(_) | Up::End => {
                self.pending[index].clear();
                self.sent[index] = 0;
                self.waiting[index] = false;
                None
            }
            Up::Bytes(_) => unreachable!("output pipes never read"),
        }
    }
    pub(crate) fn requests(&mut self) -> Vec<io::Request> {
        let mut requests = Vec::new();
        for index in 0..self.streams.len() {
            if !self.pending[index].is_empty() && !self.waiting[index] {
                self.waiting[index] = true;
                requests.push(io::Request::Stream {
                    stream: self.streams[index],
                    down: Down::Demand { read: Read::Nothing, room: self.room },
                });
            }
        }
        requests
    }
    pub(crate) fn close(&mut self, abort: bool) -> Vec<io::Request> {
        self.pending.iter_mut().for_each(VecDeque::clear);
        self.waiting = [false; 2];
        self.streams
            .iter()
            .map(
                |entity| {
                    if abort { io::Request::Abort { entity: *entity } } else { io::Request::Close { entity: *entity } }
                },
            )
            .collect()
    }
    pub(crate) fn pending_stdout(&self, io: &io::Io) -> usize {
        // A final chunk already moved to io still counts as a line. An
        // earlier chunk belongs to the line still at the head of pending.
        self.pending[0].len() + usize::from(self.sent[0] == 0 && io.pending_pipe_output(self.streams[0]) > 0)
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.pending.iter().all(VecDeque::is_empty) && self.waiting == [false; 2]
    }
}
