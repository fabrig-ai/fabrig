//! Host records used by the lifecycle scripts. Callback tokens are encoded
//! as opaque names; names are opaque bytes.
use jig_domain_host::FromAgent;
use jig_domain_host::LinkDown;
use jig_domain_host::{Ask, Assignment, Event, Finish, RunAssignment};
use jig_domain_link::Bounds;
use skein_lib::{Duration, Reader, Token};
/// The account named by the grant renewal story.
pub const ANALYST: u32 = 3;

#[must_use]
pub fn assign(assignment: RunAssignment) -> Event {
    assign_with(assignment, Box::new([]))
}
#[must_use]
pub fn assign_with(assignment: RunAssignment, messages: Box<[jig_domain_host::StartMessage]>) -> Event {
    Event::Down(LinkDown::Assign {
        assignment: Assignment {
            parts: Box::new([]),
            tell_parts: false,
            messages,
            assignment,
            turns: Box::new([]),
            answered: Box::new([]),
        },
    })
}

pub(crate) fn model_refusal(run: Token, attempt: Token, call: Box<[u8]>) -> Event {
    Event::Down(LinkDown::ModelGiven {
        run,
        attempt,
        call,
        answer: jig_domain_host::ModelAnswer::Refused(b"the scripted engine does not offer models".as_slice().into()),
    })
}

#[must_use]
pub fn inbound(run: Token, attempt: Token, name: Token, words: Box<[u8]>) -> Event {
    Event::Down(LinkDown::Message { run, attempt, name, sender: Box::new([]), words, finish_requested: false })
}
#[must_use]
pub fn called(owner: Token, call: Token, ask: Ask) -> Event {
    Event::Agent(FromAgent::Called { owner, call: Box::from(call.raw().to_be_bytes()), ask })
}
#[must_use]
pub fn withdrawn(owner: Token, call: Token) -> Event {
    Event::Agent(FromAgent::Withdrawn { owner, call: Box::from(call.raw().to_be_bytes()) })
}
#[must_use]
pub fn finished(owner: Token, finish: Finish) -> Event {
    Event::Agent(FromAgent::Finished {
        stopped: jig_domain_link::RunStop::empty(),
        read: None,
        owner,
        turns: 0,
        spent: 0,
        finish,
    })
}
#[must_use]
pub fn deliver(title: Box<[u8]>) -> Ask {
    Ask::Deliver { title, body: Box::new([]), context: None }
}
#[must_use]
pub fn relay(input: Box<[u8]>) -> Ask {
    Ask::Relay { tool: Box::new([]), writes: false, input, deadline: Duration::from_secs(1) }
}
#[must_use]
pub fn callback(name: &[u8]) -> Token {
    Token::new(Reader::new(name).u64().expect("encoded callback"))
}

#[must_use]
pub fn bounds() -> Bounds {
    Bounds {
        program_endpoints: Box::new([]),
        endpoints: Box::new([]),
        turns: 8,
        spend: 100,
        time: Duration::from_secs(60),
        waiting: Duration::from_secs(10),
        checks: Duration::from_secs(5),
        message_bytes: 64,
        inbox: 4,
        unacknowledged: 2,
        reply_bytes: None,
    }
}
#[must_use]
pub fn opened() -> Event {
    Event::Opened {
        application: Box::new([]),
        jobs: Box::default(),
        stop_bound: Duration::from_secs(2),
        workstreams: Box::new([3]),
        bounds: bounds(),
    }
}

/// A full start inbox with each message at the byte bound.
#[must_use]
pub fn messages(limits: &jig_domain_host::Limits) -> Box<[jig_domain_host::StartMessage]> {
    let len = usize::try_from(limits.event_bytes).expect("test bound fits");
    (0..limits.inbox)
        .map(|name| jig_domain_host::StartMessage {
            name: Token::new(u64::from(name)),
            sender: Box::new([]),
            words: vec![0; len].into_boxed_slice(),
            finish_requested: false,
        })
        .collect()
}
