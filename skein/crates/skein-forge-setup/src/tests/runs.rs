//! The plans apart from their transport (skein/docs/design/forge/setup/README.md, 4.3): each send goes up as a
//! value and its decoded reply comes back, with no socket and no HTTP.
use super::{fixtures, host};
use crate::{
    call::{Auth, Call},
    host::{Answer, Event, Limits, Need, Out, Outgoing, Plan, Request, Runs},
    item::Item,
    reconcile::{Failure, Reply, Stage, Why},
};
use skein_forge::forgejo::request::Request as Forgejo;
use skein_lib::{Env, Queue, Time, Token, Wall};

struct Plans {
    runs: Runs,
    env: Env<Limits>,
    up: Queue<Out>,
}
impl Plans {
    fn new() -> Self {
        let limits = host::limits();
        Self {
            runs: Runs::new(&limits, host::settings(&[1]), host::crypto()).expect("host fixtures"),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            up: Queue::uncapped(),
        }
    }
    fn down(&mut self, request: Request) {
        self.runs.down(&self.env, request, &mut self.up);
    }
    fn reply(&mut self, reply: Option<Reply>) {
        self.runs.reply(&self.env, Token::new(1), reply, &mut self.up);
    }
    /// A reconcile whose admin token is read, so that its first send is out.
    fn sending() -> Self {
        let mut plans = Self::new();
        plans.down(Request::Run { run: Token::new(1), plan: Plan::Reconcile { forge: 1, adopted: Box::new([]) } });
        assert_eq!(
            plans.up.pop(),
            Some(Out::Event(Event::Need { run: Token::new(1), need: Need::Read(Item::AdminToken) }))
        );
        plans.down(Request::Answer {
            run: Token::new(1),
            answer: Answer::Read(Some(fixtures::secret(fixtures::ADMIN))),
        });
        plans
    }
}
/// Takes the run's send, whatever it asks.
fn sent(plans: &mut Plans) {
    match plans.up.pop() {
        Some(Out::Send { run, .. }) => assert_eq!(run, Token::new(1)),
        other => panic!("a send, not {other:?}"),
    }
}
fn admin_stop(why: Why) -> Out {
    Out::Event(Event::Stop {
        run: Token::new(1),
        failure: Failure { forge: 1, step: Stage::Admin, subject: b"kit-admin".as_slice().into(), why },
    })
}

#[test]
fn a_send_goes_up_as_a_value_and_its_decoded_reply_steps_the_plan() {
    let mut plans = Plans::sending();
    let send = Outgoing {
        call: Call::Forgejo(Forgejo::User),
        auth: Auth::Token(fixtures::secret(fixtures::ADMIN)),
        welcome: false,
        retry: true,
    };
    assert_eq!(plans.up.pop(), Some(Out::Send { run: Token::new(1), forge: 1, send }));
    assert!(plans.up.is_empty(), "the run waits for its reply");
    plans.reply(Some(Reply::Status(401)));
    assert_eq!(plans.up.pop(), Some(admin_stop(Why::Refused(401))));
    assert!(plans.up.is_empty());
}
#[test]
fn a_send_the_transport_cannot_make_stops_the_run_unexpected() {
    let mut plans = Plans::sending();
    sent(&mut plans);
    plans.reply(None);
    assert_eq!(plans.up.pop(), Some(admin_stop(Why::Unexpected)));
}
#[test]
fn a_forges_words_are_said_before_the_stop_they_lead_to() {
    let mut plans = Plans::sending();
    sent(&mut plans);
    plans.runs.said(Token::new(1), b"no such user".as_slice().into(), &mut plans.up);
    plans.reply(Some(Reply::Status(422)));
    assert_eq!(
        plans.up.pop(),
        Some(Out::Event(Event::Said { run: Token::new(1), words: b"no such user".as_slice().into() }))
    );
    assert_eq!(plans.up.pop(), Some(admin_stop(Why::Refused(422))));
}
#[test]
fn a_run_past_its_deadline_cancels_its_send_and_ignores_a_late_reply() {
    let mut plans = Plans::sending();
    sent(&mut plans);
    plans.env.now = plans.runs.next_deadline().expect("the run's deadline");
    plans.runs.fire(&plans.env, &mut plans.up);
    assert_eq!(plans.up.pop(), Some(Out::Cancel { run: Token::new(1) }));
    assert_eq!(plans.up.pop(), Some(admin_stop(Why::Down)));
    plans.reply(Some(Reply::Empty));
    assert!(plans.up.is_empty(), "a reply for an ended run is ignored");
}
#[test]
fn closing_cancels_each_send_out_and_says_closed_at_once() {
    let mut plans = Plans::sending();
    sent(&mut plans);
    plans.down(Request::Close);
    assert_eq!(plans.up.pop(), Some(Out::Cancel { run: Token::new(1) }));
    assert_eq!(plans.up.pop(), Some(Out::Event(Event::Closed)));
    assert!(plans.up.is_empty());
}
