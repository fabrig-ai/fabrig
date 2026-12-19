//! A connected Forgejo's Check, driven with events and hand-built facts.
use alloc::boxed::Box;
use skein_forge_setup::host::Plan;
use skein_forge_setup::plan::{Failure, Outcome, Stage, Why};
use skein_lib::{Duration, Map, Queue, Time, Token};
use temper_engine_domain_forge_setup::forgejo::pasted_tokens;
use temper_engine_domain_forge_setup::runs::Kind;
use temper_engine_domain_forge_setup::setup::{Event, Facts, Forge, Limits, Request, Setup};
use temper_engine_domain_forge_vocabulary as vocabulary;
use temper_engine_domain_forge_vocabulary::{ConnectAnswer, ForgeRefusal};
use temper_protocol_records::{Item, encode_pasted};

pub(super) const FORGE: u16 = 3;
const NOW: Time = Time::ZERO;
pub(super) const BOT: &str = "temper-bot";

pub(super) fn bytes(text: &str) -> Box<[u8]> {
    Box::from(text.as_bytes())
}

pub(super) fn setup() -> Setup {
    Setup::new(&Limits {
        runs: 4,
        states: 4,
        forges: 4,
        installations: 8,
        life: Duration::from_secs(60),
        name_bytes: 64,
        tag: 1 << 62,
        listener: bytes("http://listener/"),
    })
}

/// A served, reachable Forgejo whose records name a bot.
pub(super) fn forge(bot: &str) -> Forge {
    Forge {
        github: false,
        bot: Some(bytes(bot)),
        ended: false,
        served: true,
        unreachable: false,
        waiting: false,
        connected: true,
        accepted: Box::new([]),
        holds_app: false,
        mark: false,
        local: None,
        making: None,
    }
}

pub(super) fn facts(forge: Forge) -> Facts {
    let mut table = Map::with_capacity(4);
    table.insert(FORGE, forge).expect("room for the forge");
    Facts { open: true, advancing: true, figure: 4, forges: table }
}

pub(super) fn step(setup: &mut Setup, facts: &Facts, event: Event) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    setup.step(NOW, facts, event, &mut out);
    out.into_boxed()
}

fn tokens(setup: &mut Setup, facts: &Facts, request: u64, items: &[Item]) -> Box<[Request]> {
    let items = Ok(Box::from(items));
    step(setup, facts, Event::Tokens { forge: FORGE, request: Token::new(request), items })
}

/// What each request is, in short: the tests assert its order, then read what they care about.
pub(super) fn names(out: &[Request]) -> Box<[&'static str]> {
    let mut names = Queue::with_capacity(8);
    for request in out {
        names.push(name(request));
    }
    names.into_boxed()
}

#[expect(clippy::wildcard_enum_match_arm, reason = "the coordinator answers with a few of the root's many events")]
fn name(request: &Request) -> &'static str {
    match request {
        Request::Run { .. } => "run",
        Request::Admit { .. } => "admit",
        Request::Keep { .. } => "keep",
        Request::KeepPasted { .. } => "keep pasted",
        Request::ConnectLocal { .. } => "connect local",
        Request::Note(_) => "note",
        Request::Forge(event) => match event.as_ref() {
            vocabulary::Event::ConnectAnswered { answer: ConnectAnswer::Connecting, .. } => "connecting",
            vocabulary::Event::ConnectAnswered { answer: ConnectAnswer::Refused(_), .. } => "connect refused",
            vocabulary::Event::ConnectEnded { connected: true, .. } => "connected",
            vocabulary::Event::ConnectEnded { connected: false, .. } => "connect ended",
            vocabulary::Event::BotLogin { .. } => "bot login",
            vocabulary::Event::FirstMade { .. } => "first made",
            vocabulary::Event::FirstFailed { .. } => "first failed",
            _ => "other",
        },
        _ => "other",
    }
}

/// The run an out starts, with its plan.
fn started(out: &[Request]) -> Token {
    for request in out {
        if let Request::Run { run, plan: Plan::Check { forge: FORGE } } = request {
            return *run;
        }
    }
    panic!("no Check started: {out:?}");
}

fn identity(login: &str) -> Outcome {
    Outcome::Identity { id: 7, login: bytes(login) }
}

/// The one item an out keeps, and the keep to answer.
fn keeping(out: &[Request]) -> (u64, Item) {
    match out {
        [Request::KeepPasted { keep, forge: FORGE, item, .. }] => (*keep, *item),
        [Request::Keep { keep, forge: FORGE, item: Item::Origin, .. }] => (*keep, Item::Origin),
        other => panic!("not one keep: {other:?}"),
    }
}

pub(super) fn kept(setup: &mut Setup, facts: &Facts, keep: u64) -> Box<[Request]> {
    step(setup, facts, Event::Kept { keep })
}

/// How the caller's connect ended: connected, and the words it gave.
pub(super) fn connect_ended(out: &[Request]) -> (bool, Option<Box<[u8]>>) {
    for request in out {
        if let Request::Forge(event) = request
            && let vocabulary::Event::ConnectEnded { connected, why, .. } = event.as_ref()
        {
            return (*connected, why.clone());
        }
    }
    panic!("no connect ended: {out:?}");
}

#[test]
fn a_paste_keeps_api_git_secret_and_origin_one_per_kept_then_the_bot_login() {
    let (mut setup, facts) = (setup(), facts(forge(BOT)));
    // The items come in any order; they are kept as Api, Git, Secret.
    let out = tokens(&mut setup, &facts, 91, &[Item::WebhookSecret, Item::GitToken, Item::ApiToken]);
    assert_eq!(names(&out).as_ref(), ["connecting", "run"]);
    let run = started(&out);
    assert_eq!(setup.runs().get(&run).expect("the run lives").kind, Kind::Check);
    assert!(setup.owns(run));
    let out = step(&mut setup, &facts, Event::Done { run, outcome: identity("renamed") });
    let mut order = Queue::with_capacity(4);
    let mut out = out;
    loop {
        let (keep, item) = keeping(&out);
        order.push(item);
        assert!(setup.runs().contains_key(&run), "the run waits on each keep");
        out = kept(&mut setup, &facts, keep);
        if item == Item::Origin {
            break;
        }
    }
    assert_eq!(order.into_boxed().as_ref(), [Item::ApiToken, Item::GitToken, Item::WebhookSecret, Item::Origin]);
    assert_eq!(names(&out).as_ref(), ["bot login", "connected"]);
    let Some(Request::Forge(login)) = out.first() else { panic!("the bot's login first: {out:?}") };
    let vocabulary::Event::BotLogin { forge: FORGE, login } = login.as_ref() else {
        panic!("the bot's login: {out:?}")
    };
    assert_eq!(login.as_ref(), b"renamed");
    assert_eq!(connect_ended(&out), (true, None));
    assert!(setup.runs().is_empty() && !setup.owns(run));
}

#[test]
fn a_git_only_replacement_keeps_only_git() {
    let (mut setup, facts) = (setup(), facts(forge(BOT)));
    let out = tokens(&mut setup, &facts, 91, &[Item::GitToken]);
    let run = started(&out);
    let out = step(&mut setup, &facts, Event::Done { run, outcome: identity(BOT) });
    let (keep, item) = keeping(&out);
    assert_eq!(item, Item::GitToken);
    let (keep, item) = keeping(&kept(&mut setup, &facts, keep));
    assert_eq!(item, Item::Origin);
    let out = kept(&mut setup, &facts, keep);
    assert_eq!(connect_ended(&out), (true, None));
}

#[test]
fn an_ended_forge_at_a_kept_stops_the_run_and_keeps_nothing_more() {
    let (mut setup, facts) = (setup(), facts(forge(BOT)));
    let out = tokens(&mut setup, &facts, 91, &[Item::ApiToken, Item::GitToken]);
    let run = started(&out);
    let out = step(&mut setup, &facts, Event::Done { run, outcome: identity(BOT) });
    let (keep, item) = keeping(&out);
    assert_eq!(item, Item::ApiToken);
    let mut gone = forge(BOT);
    gone.ended = true;
    let out = kept(&mut setup, &self::facts(gone), keep);
    assert_eq!(names(&out).as_ref(), ["note", "connect ended"]);
    let (connected, why) = connect_ended(&out);
    assert!(!connected);
    assert_eq!(why.as_deref(), Some(b"forge ended".as_slice()));
    assert!(setup.runs().is_empty());
}

#[test]
fn a_busy_forge_is_refused_before_a_run() {
    let (mut setup, facts) = (setup(), facts(forge(BOT)));
    let first = tokens(&mut setup, &facts, 91, &[Item::ApiToken, Item::GitToken]);
    let run = started(&first);
    let out = tokens(&mut setup, &facts, 92, &[Item::ApiToken, Item::GitToken]);
    assert_eq!(names(&out).as_ref(), ["connect refused"]);
    let [Request::Forge(event)] = out.as_ref() else { panic!("one refusal: {out:?}") };
    let vocabulary::Event::ConnectAnswered { answer: ConnectAnswer::Refused(ForgeRefusal::Busy), .. } = event.as_ref()
    else {
        panic!("the forge is busy: {out:?}")
    };
    assert_eq!(setup.runs().len(), 1);
    assert!(setup.runs().contains_key(&run));
}

#[test]
fn a_refused_paste_ends_with_its_words() {
    let (mut setup, facts) = (setup(), facts(forge(BOT)));
    let reason = b"the pasted values are not a Forgejo's tokens".as_slice();
    let items = Err(reason);
    let out = step(&mut setup, &facts, Event::Tokens { forge: FORGE, request: Token::new(91), items });
    assert_eq!(names(&out).as_ref(), ["connecting", "note", "connect ended"]);
    assert_eq!(connect_ended(&out), (false, Some(Box::from(reason))));
    assert!(setup.runs().is_empty() && setup.callers() == 0);
}

fn stopped_with(subject: &str, why: Why) -> Box<[u8]> {
    let (mut setup, facts) = (setup(), facts(forge(BOT)));
    let run = started(&tokens(&mut setup, &facts, 91, &[Item::ApiToken, Item::GitToken]));
    let failure = Failure { forge: FORGE, step: Stage::Bot, subject: bytes(subject), why };
    let out = step(&mut setup, &facts, Event::Stop { run, failure });
    let (connected, words) = connect_ended(&out);
    assert!(!connected && setup.runs().is_empty());
    words.expect("a stop has its words")
}

#[test]
fn check_stops_with_the_connected_forgejos_words() {
    let words = stopped_with("api", Why::OtherUser);
    assert_eq!(
        words.as_ref(),
        b"the tokens answer as another user than temper-bot, this forge's: connect that user as a new forge"
    );
    assert_eq!(
        stopped_with("git", Why::OtherUser).as_ref(),
        b"the git token answers as another user than the API token"
    );
    assert_eq!(
        stopped_with("api", Why::BotIsAdmin).as_ref(),
        b"the API token is a site admin's: give the tokens of a user that is not one"
    );
    assert_eq!(stopped_with("api", Why::Refused(401)).as_ref(), b"Forgejo refused the API token");
    assert_eq!(stopped_with("git", Why::Refused(403)).as_ref(), b"Forgejo refused the git token");
    assert!(stopped_with("api", Why::Down).starts_with(b"setup "), "any other stop has the general words");
}

#[test]
fn the_bots_login_is_cut_to_fit_256_bytes() {
    let long = "x".repeat(300);
    let (mut setup, facts) = (setup(), facts(forge(&long)));
    let run = started(&tokens(&mut setup, &facts, 91, &[Item::ApiToken, Item::GitToken]));
    let failure = Failure { forge: FORGE, step: Stage::Bot, subject: bytes("api"), why: Why::OtherUser };
    let (_, words) = connect_ended(&step(&mut setup, &facts, Event::Stop { run, failure }));
    let words = words.expect("words");
    assert_eq!(words.len(), 256);
    assert!(words.starts_with(b"the tokens answer as another user than xxx"));
    assert!(words.ends_with(b", this forge's: connect that user as a new forge"));
}

#[test]
fn a_check_with_no_bot_login_stops_with_the_general_words() {
    let mut bare = forge(BOT);
    bare.bot = None;
    let (mut setup, facts) = (setup(), facts(bare));
    let run = started(&tokens(&mut setup, &facts, 91, &[Item::ApiToken, Item::GitToken]));
    let failure = Failure { forge: FORGE, step: Stage::Bot, subject: bytes("api"), why: Why::OtherUser };
    let (_, words) = connect_ended(&step(&mut setup, &facts, Event::Stop { run, failure }));
    assert!(words.expect("words").starts_with(b"setup "));
}

fn bundle(items: &[(u16, &[u8])]) -> Box<[u8]> {
    Box::from(encode_pasted(items).expect("a bundle").expose())
}

#[test]
fn pasted_tokens_accepts_both_tokens_or_one_when_replacing() {
    let both = bundle(&[(2, b"api"), (3, b"git"), (5, b"secret")]);
    assert_eq!(pasted_tokens(&both, false).expect("both tokens").len(), 3);
    assert_eq!(pasted_tokens(&both, true).expect("both tokens").len(), 3);
    let api = bundle(&[(2, b"api")]);
    let git = bundle(&[(3, b"git"), (5, b"secret")]);
    for (one, count) in [(&api, 1), (&git, 2)] {
        assert!(pasted_tokens(one, false).is_err(), "a connect needs both");
        assert_eq!(pasted_tokens(one, true).expect("one token replaces").len(), count);
    }
}

#[test]
fn pasted_tokens_refuses_what_is_no_forgejos_tokens() {
    let invalid = b"the pasted values are not a Forgejo's tokens".as_slice();
    // An admin's token, or only the webhook secret, is no token bundle.
    for items in [bundle(&[(1, b"admin")]), bundle(&[(2, b"api"), (3, b"git"), (1, b"admin")]), bundle(&[(5, b"s")])] {
        assert_eq!(pasted_tokens(&items, false).expect_err("refused"), invalid);
        assert_eq!(pasted_tokens(&items, true).expect_err("refused"), invalid);
    }
    // An empty value: item 2 with no bytes.
    let empty = [0, 1, 0, 0, 0, 2, 1, 0, 0, 0, 0, 2, 0, 0, 0, 1, 98];
    assert_eq!(pasted_tokens(&empty, true).expect_err("refused"), invalid);
    // Another version of the bundle.
    let other = [0, 2, 0, 0, 0, 2, 1, 0, 0, 0, 1, 97, 2, 0, 0, 0, 2, 98, 99];
    assert_eq!(
        pasted_tokens(&other, false).expect_err("refused"),
        b"pasted with another version of temper: paste it again"
    );
}

#[test]
fn a_replacement_answering_as_another_user_keeps_nothing_and_ends_with_the_forges_words() {
    let (mut setup, facts) = (setup(), facts(forge(BOT)));
    let run = started(&tokens(&mut setup, &facts, 91, &[Item::ApiToken, Item::GitToken]));
    let failure = Failure { forge: FORGE, step: Stage::Bot, subject: bytes("api"), why: Why::OtherUser };
    let out = step(&mut setup, &facts, Event::Stop { run, failure });
    // Neither token is kept and the forge is not connected afresh: its connection stays as it was.
    assert_eq!(names(&out).as_ref(), ["note", "connect ended"]);
    let (connected, words) = connect_ended(&out);
    assert!(!connected);
    assert_eq!(
        words.as_deref(),
        Some(
            b"the tokens answer as another user than temper-bot, this forge's: connect that user as a new forge"
                .as_slice()
        )
    );
    assert!(setup.runs().is_empty());
}
