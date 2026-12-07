//! The ctl MCP stdio host (temper/docs/design/client/ctl/mcp.md, sections 2–9;
//! skein/docs/design/net/mcp.md, sections 2 and 3).
use crate::{
    arguments,
    calls::{Calls, Check, End, Number, Pin, Start, Value},
    host::Startup,
    limits,
    output::Pipes,
};
use skein_io::{
    self as io,
    kernel::{Complete, Exit, Fd, Op, ServiceSignal, Submit},
};
use skein_lib::{
    Duration, Env, Map, Queue, Time, Token, Wall, bytes,
    stream::{Delimiter, Down, Read, Up},
    usize_of,
};
use skein_mcp::{About, Answer, Bounds, CallId, Line, Out, Server, Splitter, Tool};
use skein_shell::Host;
use temper_client_tools::{jig::call::Source, limits as tools_limits, mcp, root::CallStyle};

// Calls owns bit 63; io uses its own operation numbers below this token.
const CLOSE_PARENT: Token = Token::new(1 << 62);

pub(crate) struct Stdio {
    calls: Calls,
    server: Server,
    splitter: Option<Splitter>,
    admission: mcp::Admission,
    running: Map<Number, Running>,
    directory: Box<[u8]>,
    user: u32,
    wait_most: Duration,
    parent: Parent,
    state: State,
    io: io::Io,
    env: Env<io::Limits>,
    stdin: Token,
    input: Input,
    signals: Token,
    output: Pipes,
    output_closed: bool,
    asked: Queue<io::Request>,
    events: Queue<io::Event>,
    lines: Queue<Line>,
    out: Queue<Out>,
    complete: Queue<Complete>,
    pipe_complete: Queue<Complete>,
    submit: Queue<Submit>,
    operations: u32,
}

#[derive(Debug)]
struct Running {
    call: CallId,
    place: mcp::Place,
    json: bool,
}

enum State {
    Checking(Number),
    Serving(Pin),
    Closing { status: u8, flush_until: Option<Time> },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Input {
    Paused,
    Ready,
    Demanded,
}

enum Parent {
    Open(Fd),
    Closing,
    Closed,
}

impl Stdio {
    pub(crate) fn new(
        startup: Startup,
        directory: Box<[u8]>,
        wait_most: Duration,
        version: &[u8],
    ) -> Result<Self, skein_mcp::Refused> {
        let bounds = bounds();
        let about = About {
            name: bytes::copy_of(b"temper"),
            version: bytes::copy_of(version),
            instructions: Some(bytes::copy_of(mcp::INSTRUCTIONS)),
            ttl_ms: tools_limits::MCP_TTL_MS,
        };
        let tools = mcp::tools().map(tool);
        let server = Server::new(about, Box::new(tools), bounds)?;
        let mut calls = Calls::with_call_style(tools_limits::MCP_CALLS, startup.seed, CallStyle::Mcp);
        let parent = startup.parent.expect("the MCP server has a DIRECTORY parent");
        let check =
            calls.check(Check { parent, directory: directory.clone(), user: startup.user }).expect("check slot");
        let limits = limits::native().io;
        let operations = calls.operations() + io::operations(&limits).expect("io operations") + 1;
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let mut io = io::Io::new(&limits);
        let mut submit = Queue::uncapped();
        let stdin = io.adopt_read_pipe(startup.stdin).expect("stdin slot");
        // An adopted pipe fills its intake even with no demand. Pause it
        // before io's first up pass; the first demand resumes it after the check.
        io.cancel_read(&env, stdin, &mut submit);
        let signals = io.adopt_signals(startup.signals).expect("signal slot");
        let output = Pipes::new(&mut io, startup.stdout, startup.stderr, limits.output);
        Ok(Self {
            calls,
            server,
            splitter: Some(Splitter::new(bounds.line_bytes)),
            admission: mcp::Admission::new(),
            running: Map::with_capacity(tools_limits::MCP_CALLS),
            directory,
            user: startup.user,
            wait_most,
            parent: Parent::Open(parent),
            state: State::Checking(check),
            io,
            env,
            stdin,
            input: Input::Paused,
            signals,
            output,
            output_closed: false,
            asked: Queue::uncapped(),
            events: Queue::uncapped(),
            lines: Queue::uncapped(),
            out: Queue::uncapped(),
            complete: Queue::with_capacity(operations),
            pipe_complete: Queue::uncapped(),
            submit,
            operations,
        })
    }

    fn read(&mut self, data: &[u8]) {
        let Some(splitter) = &mut self.splitter else { return };
        splitter.split(data, &mut self.lines);
        // Scan supplies at most one LF-terminated line (or one piece of it).
        while let Some(line) = self.lines.pop() {
            self.server.line(line, &mut self.out);
            self.protocol_events();
        }
    }

    fn protocol_events(&mut self) {
        while let Some(out) = self.out.pop() {
            match out {
                Out::Write(line) => self.output.push(false, line),
                Out::Call { call, tool, arguments } => self.dispatch(call, &tool, &arguments),
                Out::Cancel { call } => {
                    for (number, running) in &self.running {
                        if running.call == call {
                            self.calls.cancel(*number);
                            break;
                        }
                    }
                }
            }
        }
    }

    fn dispatch(&mut self, id: CallId, tool: &[u8], arguments: &[u8]) {
        let answer = match mcp::route(tool, arguments) {
            mcp::Route::Refused(answer) => answer,
            mcp::Route::Help(help) => match self.admission.admit(self.env.now, mcp::Class::Help) {
                Ok(place) => {
                    let answer = mcp::help_answer(&help);
                    self.admission.release(place);
                    answer
                }
                Err(why) => mcp::Answer::refused(why.line().into()),
            },
            mcp::Route::Call { call, json, asked } => match arguments::decode_call(&call, Source::Stdin) {
                Ok((call, _)) => match self.start_call(id, call, json, asked) {
                    Ok(()) => return,
                    Err(answer) => answer,
                },
                Err(value) => call_answer(value, json),
            },
        };
        self.answer(id, answer);
    }

    fn start_call(
        &mut self,
        id: CallId,
        call: temper_client_tools::jig::call::Call,
        json: bool,
        asked: mcp::Asking,
    ) -> Result<(), mcp::Answer> {
        let class = mcp::check_reach(asked, &call)?;
        let place = self.admission.admit(self.env.now, class).map_err(admission_refusal)?;
        let (State::Serving(pin), Parent::Open(parent)) = (&self.state, &self.parent) else {
            unreachable!("only a serving host receives calls");
        };
        let number = self
            .calls
            .start(Start {
                call,
                json,
                parent: *parent,
                directory: self.directory.clone(),
                user: self.user,
                pin: Some(pin.clone()),
                wait_most: Some(self.wait_most),
            })
            .expect("admission reserves a call slot");
        assert!(self.running.insert(number, Running { call: id, place, json }).expect("admitted slot").is_none());
        Ok(())
    }

    fn answer(&mut self, id: CallId, answer: mcp::Answer) {
        let mcp::Answer { mut text, structured, is_error } = answer;
        if !bytes::is_utf8(&text) {
            text = String::from_utf8_lossy(&text).into_owned().into_bytes().into_boxed_slice();
        }
        self.server.answer(id, Answer { text, structured, error: is_error }, &mut self.out);
    }

    fn ends(&mut self) {
        while let Some((number, end)) = self.calls.next_end() {
            match end {
                End::Checked(result) => {
                    assert!(matches!(self.state, State::Checking(check) if check == number));
                    match result {
                        Ok(pin) => self.state = State::Serving(pin),
                        Err(value) => {
                            self.output.push(true, value.stderr);
                            self.stop(value.status, true);
                        }
                    }
                }
                End::Answer(value) => {
                    let running = self.running.remove(&number).expect("the hosted call's MCP id and place");
                    self.admission.release(running.place);
                    self.answer(running.call, call_answer(value, running.json));
                }
                End::Cancelled => {
                    // A signal can also cancel the startup check, which has no MCP id.
                    if let Some(running) = self.running.remove(&number) {
                        self.admission.release(running.place);
                        self.answer(
                            running.call,
                            mcp::Answer { text: Box::new([]), structured: None, is_error: false },
                        );
                    }
                }
            }
        }
        self.protocol_events();
    }

    fn stop(&mut self, status: u8, flush: bool) {
        if matches!(self.state, State::Closing { .. }) {
            return;
        }
        self.server.end(&mut self.out);
        // All the protocol's remaining cancels are covered by cancel_all, as is
        // the DIRECTORY check if the signal arrived before it settled.
        self.out.clear();
        self.calls.cancel_all();
        self.splitter = None;
        self.asked.push(io::Request::Abort { entity: self.stdin });
        self.asked.push(io::Request::Abort { entity: self.signals });
        let flush_until = flush.then(|| self.env.now.saturating_add(self.env.limits.close_timeout));
        self.state = State::Closing { status, flush_until };
    }

    fn pipe_events(&mut self) {
        while let Some(event) = self.events.pop() {
            match event {
                io::Event::Shutdown { signal, .. } => self.stop(signal_status(signal), false),
                io::Event::Stream { owner, up } if owner == self.stdin => match up {
                    Up::Bytes(data) => {
                        self.input = Input::Ready;
                        self.read(&data);
                    }
                    Up::End => self.stop(0, true),
                    Up::Failed(_) => self.stop(1, false),
                    Up::Room => unreachable!("stdin is read only"),
                },
                io::Event::Stream { owner, up } => {
                    if !self.output_closed {
                        if let Some(request) = self.output.event(owner, &up) {
                            self.asked.push(request);
                        }
                        if matches!(up, Up::Failed(_) | Up::End) {
                            self.stop(1, false);
                        }
                    }
                }
                io::Event::Closed { .. } => {}
                io::Event::Failed { .. } => self.stop(1, false),
                io::Event::Resized
                | io::Event::Output { .. }
                | io::Event::Listening { .. }
                | io::Event::Accepted { .. }
                | io::Event::Connecting { .. }
                | io::Event::Connected { .. }
                | io::Event::Spawned { .. }
                | io::Event::Exited { .. }
                | io::Event::ChildUsage { .. }
                | io::Event::Usage { .. }
                | io::Event::Window { .. } => unreachable!("stdio owns only pipes and signals"),
            }
        }
    }

    fn demand_input(&mut self) {
        if !matches!(self.state, State::Serving(_)) || self.input == Input::Demanded {
            return;
        }
        if self.output.pending_stdout(&self.io) > usize_of(tools_limits::MCP_LAYER_CALLS) {
            if self.input == Input::Ready {
                self.io.cancel_read(&self.env, self.stdin, &mut self.submit);
                self.input = Input::Paused;
            }
        } else if self.input == Input::Ready || self.io.read_cancelled(self.stdin) {
            self.input = Input::Demanded;
            self.asked.push(io::Request::Stream {
                stream: self.stdin,
                down: Down::Demand { read: Read::Scan { until: Delimiter::LF, max: self.env.limits.receive }, room: 0 },
            });
        }
    }

    fn drive_pipes(&mut self) {
        if let State::Closing { status, flush_until } = self.state {
            let expired = flush_until.is_some_and(|until| self.env.now >= until);
            let abort = flush_until.is_none() || expired;
            if expired || (!self.output_closed && (abort || self.output.is_empty())) {
                self.output_closed = true;
                if abort {
                    self.state = State::Closing { status, flush_until: None };
                }
                for request in self.output.close(abort) {
                    self.asked.push(request);
                }
            }
            if self.calls.is_empty()
                && let Parent::Open(fd) = self.parent
            {
                self.parent = Parent::Closing;
                self.submit.push(Submit { op: CLOSE_PARENT, kind: Op::Close { fd } });
            }
        }
        if !self.output_closed {
            for request in self.output.requests() {
                self.asked.push(request);
            }
        }
        io::stage::down(&mut self.io, &self.env, &mut self.asked, &mut self.submit);
        self.demand_input();
        io::stage::down(&mut self.io, &self.env, &mut self.asked, &mut self.submit);
        self.io.reclaim();
    }
}

impl Host for Stdio {
    fn iterate(&mut self, now: Time, wall: Wall) {
        self.env.now = now;
        self.env.wall = wall;
        while let Some(complete) = self.complete.pop() {
            if Calls::owner(complete.op).is_some() {
                self.calls.complete(complete);
            } else if complete.op == CLOSE_PARENT {
                assert!(matches!(self.parent, Parent::Closing));
                self.parent = Parent::Closed;
            } else {
                self.pipe_complete.push(complete);
            }
        }
        io::stage::up(&mut self.io, &self.env, &mut self.pipe_complete, &mut self.events, &mut self.submit, now);
        // Read cancels and EOF before progressing calls, so a ready answer can
        // still be suppressed by a cancellation that this iteration received.
        self.pipe_events();
        self.calls.iterate(now, wall);
        while let Some(submit) = self.calls.submissions().pop() {
            self.submit.push(submit);
        }
        self.ends();
        self.drive_pipes();
    }

    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.complete
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submit
    }
    fn work_pending(&self, now: Time) -> bool {
        !self.complete.is_empty()
            || !self.pipe_complete.is_empty()
            || !self.submit.is_empty()
            || !self.asked.is_empty()
            || self.io.is_ready()
            || self.io.is_due(now)
            || self.calls.work_pending(now)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        let flush = match self.state {
            State::Closing { flush_until, .. } if !self.io.is_empty() => flush_until,
            State::Checking(_) | State::Serving(_) | State::Closing { .. } => None,
        };
        [flush, self.io.next_deadline(), self.calls.next_mechanism_deadline()].into_iter().flatten().min()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        self.calls.next_policy_deadline()
    }
    fn is_empty(&self) -> bool {
        matches!(self.parent, Parent::Closed)
            && self.output_closed
            && self.io.is_empty()
            && self.calls.is_empty()
            && self.running.is_empty()
            && self.events.is_empty()
            && self.lines.is_empty()
            && self.out.is_empty()
            && self.complete.is_empty()
            && self.pipe_complete.is_empty()
            && self.asked.is_empty()
            && self.submit.is_empty()
    }
    fn exit(&self) -> Option<Exit> {
        if let State::Closing { status, .. } = self.state
            && self.is_empty()
        {
            return Some(Exit::Code(status));
        }
        None
    }
    fn operations(&self) -> u32 {
        self.operations
    }
}

fn bounds() -> Bounds {
    Bounds {
        line_bytes: u32::try_from(tools_limits::MCP_LINE_BYTES).expect("MCP line bound"),
        answer_bytes: u32::try_from(mcp::ANSWER_BYTES).expect("MCP answer bound"),
        depth: tools_limits::MCP_DEPTH,
        name_bytes: tools_limits::MCP_NAME_BYTES,
        id_bytes: tools_limits::MCP_ID_BYTES,
        calls: tools_limits::MCP_LAYER_CALLS,
        batch: tools_limits::MCP_BATCH,
    }
}

fn tool(tool: mcp::Tool) -> Tool {
    Tool {
        name: tool.name.into(),
        description: tool.description.into(),
        input_schema: tool.input_schema,
        read_only: Some(tool.read_only),
        destructive: Some(tool.destructive),
        idempotent: None,
        open_world: None,
    }
}

fn admission_refusal(why: mcp::Refused) -> mcp::Answer {
    mcp::Answer::refused(why.line().into())
}

fn call_answer(value: Value, json: bool) -> mcp::Answer {
    mcp::answer(value.status, value.stdout, value.stderr, json, true)
}

const fn signal_status(signal: ServiceSignal) -> u8 {
    match signal {
        ServiceSignal::Interrupt => limits::INTERRUPTED,
        ServiceSignal::Terminate | ServiceSignal::Hangup => limits::TERMINATED,
    }
}
