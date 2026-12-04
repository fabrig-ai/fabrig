//! The protocol layer's hand-outs and the hub's link (domain/hosts/hub.md, 8).
use alloc::boxed::Box;
use jig_domain_host as host;
use jig_domain_link::SourceName;
use skein_lib::Token;
use smith_host_domain as smith;

#[derive(PartialEq, Eq, Debug)]
pub enum Event {
    Source(Box<host::Event>),
    Link(host::LinkDown),
    Ready,
    Lost,
    GracePassed,
    Resend { run: Token, attempt: Token, turn: u32 },
    ResendOutput { run: Token, attempt: Token, output: u32 },
    ResendPart { run: Token, attempt: Token, part: u32 },
    RelayCancelled { run: Token, attempt: Token, call: Box<[u8]> },
    Process(Box<smith::process::Event>),
    Live { agent: Token, piece: host::Piece },
    Decoded { agent: Token, start: Result<Box<smith::Start>, host::Undecoded> },
    Encoded { owner: Token, encoded: Encoded },
    Activity { owner: Token, activity: Option<host::AgentActivity> },
    Drain,
    Shutdown,
    Timer,
    Checks,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    Asked {
        run: Token,
        attempt: Token,
        number: u64,
        answer: host::AskAnswer,
    },
    ReadUsage {
        read: u64,
        source: SourceName,
    },
    ReadList {
        read: u64,
        endpoint: u32,
        grant: jig_domain_link::Grant,
    },
    CancelRead {
        read: u64,
    },
    Source {
        owner: Token,
        name: SourceName,
        operation: host::sources::Operation,
        deadline: skein_lib::Time,
    },
    SourceFault,
    Hello(jig_domain_link::Hello),
    Link(host::LinkUp),
    CancelRelay {
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
    },
    Stop,
    Process(Box<smith::process::Request>),
    /// The complete hub start also carries the metadata the routing must put
    /// beside its decoded charter, transcript and call names in Smith's start.
    Decode {
        agent: Token,
        run: Token,
        start: Box<host::Start>,
    },
    Encode {
        owner: Token,
        value: Encodable,
    },
    Fact {
        owner: Token,
        body: Box<[u8]>,
    },
}

#[derive(PartialEq, Eq, Debug)]
pub enum Encodable {
    Turn(smith::Turn),
    Part(smith::channel::ToldPart),
    CallName(smith::CallName),
    Result(smith::RunResult),
}

#[derive(PartialEq, Eq, Debug)]
pub enum Encoded {
    Turn(host::Turn),
    Part(jig_domain_link::Part),
    CallName(Box<[u8]>),
    Result(Box<[u8]>),
    Undecodable,
}
