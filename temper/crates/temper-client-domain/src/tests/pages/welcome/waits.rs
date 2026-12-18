//! The welcome's four facts (the playground, the accounts, the forges and `me`): it decides only with all four in,
//! in whatever order, and a fact that will never come counts as empty (client/pages/welcome.md, 1).
use super::*;
use crate::Choice;
use jig_client::Handle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fact {
    Playground,
    Accounts,
    Forges,
    Me,
}
const FACTS: [Fact; 4] = [Fact::Playground, Fact::Accounts, Fact::Forges, Fact::Me];

/// A session at the welcome, its deployment answered, with the four facts still to come.
struct Session {
    root: Domain,
    owner: bool,
    me: Token,
    /// The playground's read, asked once the link is live: that is, after `me`.
    read: Option<Handle>,
    accounts: Option<Token>,
    forges: Option<Token>,
}
impl Session {
    fn new() -> Self {
        Self::of(true)
    }
    fn of(owner: bool) -> Self {
        let mut root = crate::unlinked(&f::limits(), f::SEED);
        let me = f::start(&mut root, List::with_capacity(0));
        go(&mut root, Step::Welcome);
        crate::tests::deployment::answer(&mut root, true, true);
        Self { root, owner, me, read: None, accounts: None, forges: None }
    }
    /// The fact's whole answer, or None while the watch it answers is not open: `me`'s frame opens the other two.
    fn arrive(&mut self, fact: Fact) -> Option<Queue<Request>> {
        Some(match fact {
            Fact::Me => {
                let mut out = deliver(&mut self.root, self.me, c::Delivery::Me(me_frame(self.owner)));
                self.accounts = Some(f::accounts_watch(&out));
                while let Some(request) = out.pop() {
                    if let Request::Unlinked {
                        request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
                    } = request
                        && subject == forge::forges::watch(&f::limits().forge).unwrap()
                    {
                        self.forges = Some(watch);
                    }
                }
                out
            }
            Fact::Accounts => account(&mut self.root, self.accounts?, 18, true),
            Fact::Forges => rows(&mut self.root, self.forges?, 3),
            Fact::Playground => self.page(Readout::Family { family: wire::FORGE, record: None })?,
        })
    }
    /// The playground's read answered; the first answer asks it, as the forge's side does when the link is live.
    fn page(&mut self, page: Readout) -> Option<Queue<Request>> {
        self.me_arrived()?;
        let handle = match self.read {
            Some(handle) => handle,
            None => {
                let mut asked = Queue::with_capacity(1);
                for link in [Link::Offline, Link::Live] {
                    let told = Told::Link { link };
                    let limits = f::limits().forge;
                    forge::playground::told(&mut self.root.forge, &told, skein_lib::Time::ZERO, limits, &mut asked);
                }
                let Some(forge::Request::Client { asked: jig_client::Event::Read { handle, .. } }) = asked.pop() else {
                    panic!("playground read")
                };
                self.read = Some(handle);
                handle
            }
        };
        let mut out = Queue::uncapped();
        crate::route::told(&mut self.root, &f::env(&f::limits()), Told::Page { handle, page }, &mut out);
        // The shell fires after what it hears; the welcome's move waits there for a page read.
        crate::fire(&mut self.root, &f::env(&f::limits()), &mut out);
        Some(out)
    }
    fn me_arrived(&self) -> Option<()> {
        match self.accounts {
            Some(_) => Some(()),
            None => None,
        }
    }
    /// The fact's terminal reply instead of its answer.
    fn end(&mut self, fact: Fact, end: Terminal) -> Option<Queue<Request>> {
        let watch = match fact {
            Fact::Me => self.me,
            Fact::Accounts => self.accounts?,
            Fact::Forges => self.forges?,
            Fact::Playground => {
                return self.page(match end {
                    Terminal::Watch(_) => Readout::NotServed { family: Some(wire::FORGE) },
                    Terminal::Failed => {
                        Readout::Family { family: wire::FORGE, record: Some(Box::from(*b"not a record")) }
                    }
                    Terminal::Limit => Readout::Limit,
                });
            }
        };
        let Terminal::Watch(end) = end else { return None };
        Some(up(&mut self.root, Up::WatchEnded { watch, end }))
    }
}
#[derive(Clone, Copy, Debug)]
enum Terminal {
    Watch(c::WatchEnd),
    Failed,
    Limit,
}

/// Every order of the four facts, each once.
fn orders() -> Queue<[Fact; 4]> {
    let mut all = Queue::uncapped();
    for a in FACTS {
        for b in FACTS {
            for c in FACTS {
                for d in FACTS {
                    if a != b && a != c && a != d && b != c && b != d && c != d {
                        all.push([a, b, c, d]);
                    }
                }
            }
        }
    }
    all
}

#[test]
fn landing_waits_for_every_fact_in_each_order() {
    let mut reached: u32 = 0;
    let mut tried: u32 = 0;
    let mut all = orders();
    while let Some(order) = all.pop() {
        tried += 1;
        let mut session = Session::new();
        let mut landed = None;
        let mut delivered: u32 = 0;
        for fact in order {
            let Some(out) = session.arrive(fact) else {
                // The link goes live with `me`, and the accounts and the forges open with it: nothing arrives before it.
                assert!(session.me_arrived().is_none(), "{order:?}");
                break;
            };
            delivered += 1;
            if delivered < 4 {
                assert_eq!(shown(out), None, "{order:?} moved early at {fact:?}");
                assert_eq!(pages::welcome::decision(&session.root), None, "{order:?} at {fact:?}");
                assert!(!decided(&session.root), "{order:?} at {fact:?}");
            } else {
                landed = Some(out);
            }
        }
        if delivered == 4 {
            reached += 1;
            assert_eq!(pages::welcome::decision(&session.root), Some(FirstRun::Whole), "{order:?}");
            assert_eq!(shown(landed.unwrap()), Some((Address::Chats { filter: ChatsFilter::All }, true)), "{order:?}");
            assert!(decided(&session.root), "{order:?}");
        }
    }
    assert_eq!(tried, 24);
    assert_eq!(reached, 6, "the orders that put `me` first: the link, the accounts and the forges wait for it");
}

const WATCHES: [Terminal; 4] = [
    Terminal::Watch(c::WatchEnd::NotAllowed),
    Terminal::Watch(c::WatchEnd::NotServed),
    Terminal::Watch(c::WatchEnd::SubjectEnded),
    Terminal::Watch(c::WatchEnd::Unknown),
];
const PLAYGROUND: [Terminal; 3] = [Terminal::Failed, Terminal::Limit, Terminal::Watch(c::WatchEnd::NotServed)];

fn terminals(fact: Fact) -> &'static [Terminal] {
    match fact {
        Fact::Playground => &PLAYGROUND,
        Fact::Accounts | Fact::Forges | Fact::Me => &WATCHES,
    }
}
fn settled(session: &Session, out: Queue<Request>, expected: FirstRun, what: &dyn core::fmt::Debug) {
    assert_eq!(pages::welcome::decision(&session.root), Some(expected), "{what:?}");
    assert!(decided(&session.root), "{what:?}");
    let moved_to = match expected {
        FirstRun::Empty => None,
        FirstRun::Whole => Some(Address::Chats { filter: ChatsFilter::All }),
        FirstRun::Unfinished { step } => Some(Address::Welcome { step }),
    };
    let moved = match moved_to {
        Some(address) => Some((address, true)),
        None => None,
    };
    assert_eq!(shown(out), moved, "{what:?}");
}

#[test]
fn terminal_missing_facts_stop_waiting_without_inventing_setup() {
    // Each of the accounts and the forges lost alone, the rest in: the lost one counts as nothing.
    for (lost, expected) in [
        (Fact::Accounts, FirstRun::Unfinished { step: Step::Model { way: None } }),
        (Fact::Forges, FirstRun::Unfinished { step: Step::Forge { forge: None } }),
    ] {
        for end in terminals(lost).iter().copied() {
            let mut session = Session::new();
            session.arrive(Fact::Me).unwrap();
            for fact in FACTS {
                if fact == lost || fact == Fact::Me {
                    continue;
                }
                assert_eq!(
                    shown(session.arrive(fact).unwrap()),
                    None,
                    "{lost:?} {end:?}: the others alone decide nothing"
                );
                assert_eq!(pages::welcome::decision(&session.root), None, "{lost:?} {end:?}");
            }
            let out = session.end(lost, end).unwrap();
            settled(&session, out, expected, &(lost, end));
        }
    }
    // Both lost, with the playground's confirmed absence: an empty store, whose page stays to offer the set up.
    for forges in terminals(Fact::Forges).iter().copied() {
        for accounts in terminals(Fact::Accounts).iter().copied() {
            let what = (forges, accounts);
            let mut session = Session::new();
            session.arrive(Fact::Me).unwrap();
            assert_eq!(shown(session.end(Fact::Forges, forges).unwrap()), None, "{what:?}");
            assert_eq!(shown(session.end(Fact::Accounts, accounts).unwrap()), None, "{what:?}");
            assert!(!decided(&session.root), "{what:?}: the playground's read is still out");
            let out = session.arrive(Fact::Playground).unwrap();
            settled(&session, out, FirstRun::Empty, &what);
        }
    }
}

#[test]
#[ignore = "backlog: a refused, failed or not served playground read keeps the welcome waiting while it retries \
            (forge::playground::failed_read; pinned by a_failed_first_playground_read_retries_without_confirming_absence)"]
fn a_playground_read_that_will_not_answer_stops_the_welcome_waiting() {
    for end in terminals(Fact::Playground).iter().copied() {
        let mut session = Session::new();
        session.arrive(Fact::Me).unwrap();
        for fact in [Fact::Accounts, Fact::Forges] {
            session.arrive(fact).unwrap();
        }
        let out = session.end(Fact::Playground, end).unwrap();
        settled(&session, out, FirstRun::Whole, &end);
    }
}

#[test]
fn a_me_that_ends_before_it_answers_keeps_the_page_waiting_and_moves_nothing() {
    for end in terminals(Fact::Me).iter().copied() {
        let mut session = Session::new();
        assert_eq!(shown(session.end(Fact::Me, end).unwrap()), None, "{end:?}");
        assert_eq!(pages::welcome::decision(&session.root), None, "{end:?}");
        assert!(!decided(&session.root), "{end:?}");
    }
}

#[test]
fn non_deployment_owner_with_account_ignores_forge_requirement() {
    // The forges are not a member's to set up: their read is refused, and the usable account alone decides.
    for (usable, expected) in [(true, FirstRun::Whole), (false, FirstRun::Empty)] {
        let mut session = Session::of(false);
        session.arrive(Fact::Me).unwrap();
        let accounts = session.accounts.unwrap();
        account(&mut session.root, accounts, 18, usable);
        session.end(Fact::Forges, Terminal::Watch(c::WatchEnd::NotAllowed)).unwrap();
        let out = session.arrive(Fact::Playground).unwrap();
        settled(&session, out, expected, &usable);
    }
}

/// The attempt of the one family request in `out`.
fn attempt(mut out: Queue<Request>) -> Token {
    let mut found = None;
    while let Some(request) = out.pop() {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Send { attempt, .. } } } =
            request
        {
            assert!(found.is_none(), "one request");
            found = Some(attempt);
        }
    }
    found.expect("a request")
}

#[test]
#[ignore = "backlog: the target of an accepted owned set up is held by no one until the box's first status row \
            (the forge side keeps the request's first repository nowhere; welcome_first reads rows alone)"]
fn accepted_owned_setup_keeps_its_target_on_model_before_box_status_arrives() {
    let mut session = Session::new();
    session.arrive(Fact::Me).unwrap();
    go(&mut session.root, Step::Forge { forge: Some(Choice::Owned) });
    let sent = f::form_act(&mut session.root, forge::Act::Forges(forge::forges::Act::RunOwned));
    let admitted = crate::tests::connect::reply(&mut session.root, attempt(sent), w::Outcome::SettingUp);
    assert_eq!(
        shown(admitted),
        Some((Address::Welcome { step: Step::Model { way: None } }, false)),
        "admission opens Model"
    );
    // No row of the box's has arrived: the request still names the target.
    let first = session.root.pages().welcome_first().expect("the request's target");
    assert_eq!((first.owner.as_ref(), first.name.as_ref()), (b"work".as_slice(), b"hello".as_slice()));
}
