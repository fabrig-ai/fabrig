//! A copy chat's first line, quiet line and offers (temper/docs/design/client/tui/pages/copy.md, 3–7).
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the fixture matches watch and request events; assertions compare and assemble terminal rows"
)]
use super::fixtures::{self as f, conversation as c};
use crate::{Event, Told, Tui, look};
use jig_client::{Answered, Down, Family, FullTable, Retry, TableFull, UnlinkedRequest, Up, contract as j};
use skein_lib::{Env, List, Queue, RequestEnvelope, Time, Token, Wall};
use skein_ui::Role;
use skein_ui_screen::{Focus, Frame, Size};
use temper_client_domain::{
    self as d, Domain,
    pages::{Act, chat::ACCEPTS},
};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

mod changes;

const LAND: &[u8] = b"Land";
const WRITE: &[u8] = b"Retry a short io_uring write once";
const READ: &[u8] = b"Retry a short io_uring read once";
const PROMPT: &[u8] = b"Land this? It lands after CI, once up to date.";
const ONE: &str = "An offer · Enter accepts it";
const TWO: &str = "Two offers · Enter accepts the one picked";
const WORK: u64 = 16;

struct CopyChat {
    root: Domain,
    watch: Token,
    tui: Tui,
    limits: d::Limits,
    changes: Option<c::CopyFixture>,
}

fn family(bytes: Box<[u8]>) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}

impl CopyChat {
    fn new(input: &c::Input) -> Self {
        let mut limits = c::chat_limits();
        // These cases retain the outcomes of a series of accepts on the page.
        limits.client.domain.requests.requests = 20;
        limits.client.domain.requests.bytes = limits.client.domain.ask_bytes.saturating_mul(20);
        let (mut root, watches) = c::root_watching(input, &limits);
        c::chat_event_under(
            &mut root,
            d::Event::Client {
                event: jig_client::Event::Up { up: Up::FamilyServed { family: wire::FORGE, served: true } },
            },
            &limits,
        );
        c::chat_event_under(
            &mut root,
            d::Event::Client {
                event: jig_client::Event::Up {
                    up: Up::Watched {
                        watch: Token::new(0),
                        event: j::WatchEvent::Delivered(j::Delivery::Me(Box::new(f::me(&[b"cowsql"])))),
                    },
                },
            },
            &limits,
        );
        c::chat_event_under(&mut root, d::Event::Launchpad, &limits);
        let watch = watches.copy.expect("opened the chat's copy watch");
        Self { root, watch, tui: Tui::new(f::ADDRESS), limits, changes: None }
    }

    fn up(&mut self, up: Up) {
        c::chat_event_under(&mut self.root, d::Event::Client { event: jig_client::Event::Up { up } }, &self.limits);
    }

    fn deliver(&mut self, copy: &w::CopyAnswer) {
        self.up(Up::FamilyDelivered {
            watch: self.watch,
            record: family(copy.encode(&w::CEILINGS).unwrap()),
            digest: [0; 32],
        });
    }

    fn act(&mut self, act: Act) -> Queue<d::Request> {
        c::chat_event_under(&mut self.root, d::Event::Act { action: d::Action::Pages(act) }, &self.limits)
    }

    fn accept(&mut self, offer: u32) -> Token {
        let out = self.act(Act::AcceptOffer { offer });
        self.sent(out, offer)
    }

    fn sent(&self, out: Queue<d::Request>, offer: u32) -> Token {
        out.into_boxed()
            .into_iter()
            .find_map(|request| {
                if let d::Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Send { attempt, .. } } } =
                    request
                {
                    return Some(attempt);
                }
                None
            })
            .unwrap_or_else(|| {
                panic!(
                    "sent accept for offer {offer} ({} accepts kept)",
                    self.root.pages().chat().unwrap().accepts().len()
                )
            })
    }

    fn reply(&mut self, attempt: Token, outcome: w::Outcome) {
        self.up(Up::Answer {
            attempt,
            envelope: RequestEnvelope::Final,
            why: None,
            answer: Some(Answered::Family(family(wire::answer(&w::Answer { outcome })))),
        });
    }

    fn frame(&mut self, columns: u16) -> Frame {
        self.frame_at(&mut super::chat::view(), columns, f::NOW)
    }

    fn frame_at(&mut self, view: &mut crate::View, columns: u16, wall: Wall) -> Frame {
        self.tui.step(Told::Size { columns });
        crate::sync_offers(&mut self.tui, &self.root);
        crate::build(view, &self.tui, &self.root, wall, &mut Queue::uncapped());
        let size = Size { columns, rows: 35 };
        let mut frame = Frame::new(size);
        skein_ui_screen::render(
            view.tree(),
            &crate::theme(crate::Scheme::Dark, None),
            size,
            &mut Focus::default(),
            &mut frame,
        );
        frame
    }
}

fn offer(number: u32, title: &[u8], way: Option<&[u8]>, prompt: Option<&[u8]>) -> w::StandingOffer {
    w::StandingOffer {
        number,
        title: title.into(),
        commit: [1; 32],
        saves_after: 0,
        prompt: prompt.map(Into::into),
        way: way.map(Into::into),
        documents: None,
        goals: List::with_capacity(0),
    }
}

fn exit(name: &[u8], headline: &[u8], kind: w::ExitKind) -> w::ChatExit {
    w::ChatExit { name: name.into(), headline: headline.into(), kind, line: None, takes: List::with_capacity(0) }
}

fn copy() -> w::CopyAnswer {
    w::CopyAnswer {
        branch: b"copy".as_slice().into(),
        head: [1; 32],
        base: [0; 32],
        saved: None,
        conflicts: List::with_capacity(0),
        offer: Some(offer(2, WRITE, Some(b"land-it"), Some(PROMPT))),
        change: None,
        asks: List::with_capacity(0),
        state: w::CopyState::Pairing,
        exits: List::from_boxed(Box::new([
            exit(b"handoff", b"Hand it over", w::ExitKind::Delegate),
            exit(b"land-it", LAND, w::ExitKind::Landing),
            exit(b"ship-it", b"Ship it", w::ExitKind::Landing),
            exit(b"milestone", b"Milestone", w::ExitKind::Delegate),
        ])),
        offers: List::with_capacity(0),
        started: List::with_capacity(0),
        attended: false,
        repair_holding: None,
        sent_files: List::with_capacity(0),
        handed_files: List::with_capacity(0),
    }
}

fn shown(frame: &Frame) -> String {
    String::from_utf8(frame.text().into_vec()).unwrap()
}

fn in_order(printed: &str, lines: &[&str]) {
    let mut remaining = printed;
    for line in lines {
        let Some((_, after)) = remaining.split_once(line) else { panic!("missing {line:?} in order in {printed}") };
        remaining = after;
    }
}

#[test]
fn offers_draw_in_one_numbered_list() {
    let mut h = CopyChat::new(&c::Input::empty());
    let mut copy = copy();
    h.deliver(&copy);
    let frame = h.frame(100);
    let printed = shown(&frame);
    in_order(
        &printed,
        &[
            ONE,
            "❯ 1. Land · Retry a short io_uring write once",
            "opens its change\n     Land this? It lands after CI, once up to date.\n",
            "  2. Tell it something else",
        ],
    );
    let row = u16::try_from(printed.lines().position(|row| row.ends_with("opens its change")).unwrap()).unwrap();
    let dim = crate::theme(crate::Scheme::Dark, None)
        .styles
        .iter()
        .find(|style| style.style == look::BYLINE)
        .unwrap()
        .paint
        .fore;
    assert_eq!(frame.row(row).unwrap()[84].glyph, 'o');
    assert_eq!(frame.row(row).unwrap()[84].paint.fore, dim);
    assert_eq!(frame.row(row + 1).unwrap()[5].paint.fore, dim);

    let narrow = shown(&h.frame(36));
    assert!(!narrow.contains("opens its change"));
    in_order(&narrow, &["     Land this? It lands after CI,\n     once up to date.", "2. Tell it something else"]);

    for (way, title, side) in [
        (
            b"handoff".as_slice(),
            "Hand it over · Retry a short io_uring read once",
            Some("starts it as this chat's work"),
        ),
        (b"gone", "Retry a short io_uring read once", None),
        (b"ship-it", "Ship it · Retry a short io_uring read once", Some("opens its change")),
    ] {
        copy.offers = List::from_boxed(Box::new([offer(3, READ, Some(way), None)]));
        h.deliver(&copy);
        let printed = shown(&h.frame(100));
        in_order(&printed, &[TWO, &format!("❯ 1. {title}"), "2. Land", "3. Tell it something else"]);
        let first = printed.lines().find(|line| line.contains("❯ 1.")).unwrap();
        if let Some(side) = side {
            assert!(first.ends_with(side), "{first}");
        } else {
            assert!(first.trim_end().ends_with(title), "{first}");
        }
    }
}

#[test]
fn offers_yield_to_a_question_or_typed_words() {
    let copy = copy();
    let mut question = CopyChat::new(&c::Input { question: true, ..c::Input::empty() });
    question.deliver(&copy);
    let printed = shown(&question.frame(100));
    in_order(&printed, &["Which separator?", "❯ 1. Comma"]);
    assert!(!printed.contains(ONE));
    let mut typed = CopyChat::new(&c::Input::empty());
    typed.deliver(&copy);
    typed.act(Act::MessageWords { words: b"Keep looking".as_slice().into() });
    let printed = shown(&typed.frame(100));
    assert!(printed.contains("Keep looking"));
    assert!(!printed.contains(ONE));
}

#[test]
fn accepted_offers_follow_entries_and_precede_the_waiting_row() {
    let mut task = c::task();
    let mut chip = task.chip.clone();
    chip.task = WORK;
    chip.title = j::DocumentText::complete(c::text(READ));
    task.delegates = List::from_boxed(Box::new([j::LiveDelegate { chip, takeover_budget: 0 }]));
    task.chip.details.details.live_delegates = task.delegates.len();
    let mut h = CopyChat::new(&c::Input {
        task: Some(Box::new(task)),
        rows: Box::new([c::words(j::Requester::Person(73), b"Try both changes")]),
        ..c::Input::empty()
    });
    let mut copy = copy();
    let mut expected = Vec::new();
    for (prompt, tail) in [
        (PROMPT, ", lands after CI, once up to date."),
        (b"It lands after CI.", ", lands after CI."),
        (b"Land this? CI must pass.", "."),
    ] {
        copy.offer = Some(offer(2, WRITE, Some(b"land-it"), Some(prompt)));
        h.deliver(&copy);
        let pending = h.accept(2);
        let printed = shown(&h.frame(120));
        assert_eq!(printed.matches("● You accepted it:").count(), expected.len());
        h.reply(pending, w::Outcome::OfferLanding(w::OfferLanding { task: 15 }));
        expected.push(format!("● You accepted it: change T15, Retry a short io_uring write once{tail}"));
    }
    for (after, tail) in [(None, "."), (Some(15), " once change T15 lands.")] {
        copy.offers = List::from_boxed(Box::new([offer(3, READ, Some(b"handoff"), None)]));
        h.deliver(&copy);
        let pending = h.accept(3);
        h.reply(
            pending,
            w::Outcome::OfferStarted(w::OfferStarted { task: WORK, after, goals: List::with_capacity(0) }),
        );
        expected.push(format!(
            "● You accepted Hand it over: T16, Retry a short io_uring read once, is this chat's work{tail}"
        ));
    }
    let printed = shown(&h.frame(120));
    let mut lines = vec!["Try both changes"];
    lines.extend(expected.iter().map(String::as_str));
    lines.extend(["◷ Waiting on an approval: Retry a short io_uring read once · Running · 0 s", "\n────"]);
    in_order(&printed, &lines);
    assert!(
        !printed
            .lines()
            .any(|line| line.trim_start().starts_with('✦') && line.contains("Retry a short io_uring read once")),
        "{printed}"
    );
}

#[test]
fn a_full_accept_history_fits_the_tree_limits() {
    let mut h = CopyChat::new(&c::Input::empty());
    let forge = d::forge::wire_limits(&h.limits.forge).unwrap();
    let title = "t".repeat(usize::try_from(forge.standing_offer_title).unwrap());
    let headline = "h".repeat(usize::try_from(forge.chat_exit_headline).unwrap());
    let mut standing = copy();
    standing.offer = Some(offer(2, title.as_bytes(), Some(b"handoff"), None));
    standing.exits = List::from_boxed(Box::new([exit(b"handoff", headline.as_bytes(), w::ExitKind::Delegate)]));
    h.deliver(&standing);
    for _ in 0..ACCEPTS {
        let pending = h.accept(2);
        h.reply(
            pending,
            w::Outcome::OfferStarted(w::OfferStarted {
                task: u64::MAX,
                after: Some(u64::MAX),
                goals: List::with_capacity(0),
            }),
        );
    }
    // Draw the saved accepts, not the standing offer used to give them their words.
    let mut current = copy();
    current.offer = None;
    h.deliver(&current);
    crate::sync_offers(&mut h.tui, &h.root);

    let page = super::limits::LARGE_PAGE;
    let bounds = crate::limits(&h.limits, &page, 512).unwrap();
    let mut view = crate::View::new(&bounds, f::words());
    crate::build(&mut view, &h.tui, &h.root, f::NOW, &mut Queue::uncapped());
    let tree = view.tree();
    super::limits::fits(tree, &bounds);
    let mut nodes = 0;
    let mut bytes = 0;
    let expected = format!(
        "● You accepted {}: T{}, {}, is this chat's work once change T{} lands.",
        headline,
        u64::MAX,
        title,
        u64::MAX,
    );
    for node in tree.nodes() {
        if node.role == Role::Paragraph && f::text(tree, node).as_ref() == expected.as_bytes() {
            nodes += 1;
            bytes += node.text_bytes();
        }
    }
    assert_eq!(nodes, ACCEPTS);
    // The lines must fit their own allowance, not spare room in the page fixture.
    let (other_nodes, other_text) = super::limits::front_and_copy_without_accepts(&h.limits);
    let (delegate_nodes, delegate_text) = super::limits::delegate_band_and_anchors(&h.limits);
    assert!(bounds.nodes >= page.nodes + other_nodes + delegate_nodes + nodes);
    assert!(bounds.text_bytes >= page.text_bytes + other_text + delegate_text + bytes);
}

#[test]
fn the_accept_note_follows_the_wait_until_answered() {
    const COLUMNS: u16 = 120;
    const OFFER: u32 = 2;
    const CHANGE: u64 = 15;
    const JUST_BEFORE_FIRST_SECOND: Wall = Wall::from_nanos(f::NOW.as_nanos() + 999_000_000);
    const FIRST_SECOND: Wall = Wall::from_nanos(f::NOW.as_nanos() + 1_000_000_000);
    const TWELVE_SECONDS: Wall = Wall::from_nanos(f::NOW.as_nanos() + 12_000_000_000);
    const THIRTEEN_SECONDS: Wall = Wall::from_nanos(f::NOW.as_nanos() + 13_000_000_000);
    let mut h = CopyChat::new(&c::Input::empty());
    let mut copy = copy();
    h.deliver(&copy);
    let attempt = h.accept(OFFER);
    let mut view = super::chat::view();
    let printed = shown(&h.frame_at(&mut view, COLUMNS, f::NOW));
    in_order(&printed, &["Accepting offer 1…\n", ONE]);
    assert!(view.tree().nodes().iter().any(|node| {
        node.styles.as_slice() == [look::NOTE] && f::text(view.tree(), node).as_ref() == "Accepting offer 1…".as_bytes()
    }));
    assert_eq!(view.tick(), Some(FIRST_SECOND));

    h.up(Up::Answer {
        attempt,
        envelope: RequestEnvelope::Again,
        why: Some(Retry::TableFull(TableFull { table: FullTable::SignInExchanges, figure: 2 })),
        answer: None,
    });
    let printed = shown(&h.frame_at(&mut view, COLUMNS, JUST_BEFORE_FIRST_SECOND));
    in_order(&printed, &["Accepting offer 1… the server is busy, trying again\n", ONE]);
    assert_eq!(view.tick(), Some(FIRST_SECOND));
    let printed = shown(&h.frame_at(&mut view, COLUMNS, TWELVE_SECONDS));
    in_order(&printed, &["Accepting offer 1… the server is busy, trying again · 12 s\n", ONE]);
    assert_eq!(view.tick(), Some(THIRTEEN_SECONDS));

    assert!(h.act(Act::AcceptOffer { offer: OFFER }).is_empty());
    let again = "Already accepting offer 1… the server is busy, trying again · 12 s\n";
    let printed = shown(&h.frame_at(&mut view, COLUMNS, TWELVE_SECONDS));
    in_order(&printed, &[again, ONE]);
    copy.offer = None;
    h.deliver(&copy);
    let printed = shown(&h.frame_at(&mut view, COLUMNS, TWELVE_SECONDS));
    assert!(printed.contains(again) && !printed.contains(ONE), "{printed}");
    let tree = view.tree();
    let composer = tree.nodes().iter().position(|node| node.role == Role::TextArea).expect("the box");
    let note = tree
        .nodes()
        .iter()
        .position(|node| {
            node.styles.as_slice() == [look::NOTE] && f::text(tree, node).as_ref() == again.trim_end().as_bytes()
        })
        .expect("the note without a list");
    assert!(composer < note, "the note goes under the box without a list");

    let now = h.root.client().next_deadline().expect("client retries the accept");
    let mut out = Queue::uncapped();
    d::fire(&mut h.root, &Env { now, wall: TWELVE_SECONDS, limits: h.limits }, &mut out);
    let attempt = h.sent(out, OFFER);
    h.reply(attempt, w::Outcome::OfferLanding(w::OfferLanding { task: CHANGE }));
    let printed = shown(&h.frame_at(&mut view, COLUMNS, TWELVE_SECONDS));
    assert!(!printed.contains("Accepting offer") && !printed.contains("Already accepting"), "{printed}");
    assert_eq!(view.tick(), None);
    assert!(printed.contains("You accepted it: change T15, Retry a short io_uring write once"), "{printed}");
}

#[test]
fn copy_refusals_show_before_the_list_head_or_alone() {
    const CHANGE: u64 = 812;
    let mut h = CopyChat::new(&c::Input::empty());
    let mut copy = copy();
    copy.offer = Some(offer(3, READ, Some(b"milestone"), None));
    for (reason, words) in [
        (w::LandRefusal::NoCopy, "Not accepted: this chat holds no copy."),
        (w::LandRefusal::Ended, "Not accepted: this chat has ended."),
        (
            w::LandRefusal::NotRequester(w::OfferRequester { person: 73 }),
            "Not accepted: only the person who started this chat accepts its offers.",
        ),
        (w::LandRefusal::NoOffer, "Not accepted: this chat made no such offer."),
        (w::LandRefusal::Superseded(w::SupersededOffer { newest: 4 }), "Not accepted: a newer offer replaced it."),
        (w::LandRefusal::Retired, "Not accepted: the copy moved on since it was offered."),
        (w::LandRefusal::Landing(w::OfferWork { task: CHANGE }), "Already accepted: change T812 is landing."),
        (w::LandRefusal::Landed, "Not accepted: it has landed."),
        (w::LandRefusal::NotLanded, "Not accepted: its change ended without landing."),
        (w::LandRefusal::Busy(w::CopyBusy { change: 15 }), "Not accepted: this chat's change T15 is still landing."),
        (w::LandRefusal::HeadMoved(w::CopyBusy { change: 15 }), "Not accepted: change T15 moved since it was offered."),
        (
            w::LandRefusal::WayNotExit(w::WayNotExit {
                way: b"milestone".as_slice().into(),
                exits: List::with_capacity(0),
                again: None,
            }),
            "Not accepted: cowsql no longer offers Milestone.",
        ),
        (recipe_changed(None), "Not accepted: cowsql's Milestone changed since it was offered."),
        (w::LandRefusal::DelegateNotAccepted, "Not accepted: this temper doesn't accept Milestone's offers yet."),
        (w::LandRefusal::Started(w::OfferWork { task: WORK }), "Not accepted: it already started T16."),
        (
            w::LandRefusal::Words(w::OfferRefusalWords { words: b"That check is still red.".as_slice().into() }),
            "Not accepted: That check is still red.",
        ),
    ] {
        h.deliver(&copy);
        let attempt = h.accept(3);
        h.reply(attempt, refused(3, reason));
        let printed = shown(&h.frame(120));
        let mut lines = printed.lines().map(str::trim_start);
        assert!(lines.any(|line| line == words), "missing {words:?} in {printed}");
        assert!(lines.any(|line| line.contains(ONE)), "missing {ONE:?} after {words:?} in {printed}");
    }
    let attempt = h.accept(3);
    copy.offer = None;
    h.deliver(&copy);
    let refusal = jig_client_protocol_wire::Refusal::Recipe(jig_client_protocol_wire::RefusalRecipe {
        words: b"No account can run that recipe.".as_slice().into(),
    });
    h.reply(
        attempt,
        w::Outcome::CoreRefused(w::CoreRefused {
            refusal: refusal.encode(&jig_client_protocol_wire::CEILINGS).unwrap(),
        }),
    );
    let printed = shown(&h.frame(120));
    assert!(printed.contains("No account can run that recipe."), "{printed}");
    assert!(!printed.contains(ONE));
    copy.offer = Some(offer(3, READ, Some(b"milestone"), None));
    h.deliver(&copy);
    let attempt = h.accept(3);
    h.up(Up::Answer { attempt, envelope: RequestEnvelope::Lost, why: None, answer: None });
    d::fire(
        &mut h.root,
        &Env { now: Time::from_nanos(f::me(&[b"cowsql"]).retention.as_nanos()), wall: f::NOW, limits: h.limits },
        &mut Queue::uncapped(),
    );
    in_order(&shown(&h.frame(120)), &["Not accepted: no answer came.", ONE]);
}

fn refused(number: u32, reason: w::LandRefusal) -> w::Outcome {
    w::Outcome::LandRefused(w::LandRefused { task: c::TASK, offer: number, reason })
}

fn recipe_changed(again: Option<u32>) -> w::LandRefusal {
    w::LandRefusal::RecipeChanged(w::RecipeChanged {
        way: b"milestone".as_slice().into(),
        offered_revision: 10,
        current_revision: 11,
        again,
    })
}

#[test]
fn down_recalls_a_chats_offers_set_aside() {
    let mut h = CopyChat::new(&c::Input::empty());
    let mut copy = copy();
    copy.offer = Some(offer(3, READ, Some(b"milestone"), None));
    h.deliver(&copy);
    let mut view = f::view();
    f::build(&mut view, &h.tui, &h.root);
    let Some(Event::OffersAside { chat, through, refusal }) = crate::escape(&view) else { panic!("the list stands") };
    h.tui.step(Told::OffersAside { chat, through, refusal });
    f::build(&mut view, &h.tui, &h.root);
    assert_eq!(crate::arrow(&view, crate::Arrow::Down), Some(Event::ShowOffers { chat: c::TASK }));
}

#[test]
fn a_reoffered_choice_brings_back_a_list_set_aside() {
    let mut h = CopyChat::new(&c::Input::empty());
    let mut copy = copy();
    copy.offer = Some(offer(3, READ, Some(b"milestone"), None));
    h.deliver(&copy);
    let attempt = h.accept(3);
    // The replacement watch arrives before the refusal. Setting it aside
    // now means its number alone cannot bring it back.
    copy.offer = Some(offer(4, READ, Some(b"milestone"), None));
    h.deliver(&copy);
    h.tui.step(Told::OffersAside { chat: c::TASK, through: 4, refusal: None });
    assert!(!shown(&h.frame(120)).contains(ONE));
    h.reply(attempt, refused(3, recipe_changed(Some(4))));
    in_order(
        &shown(&h.frame(120)),
        &["Not accepted: cowsql's Milestone changed since it was offered. Here it is again, as it is now.", ONE],
    );
    let mut view = f::view();
    f::build(&mut view, &h.tui, &h.root);
    let Some(Event::OffersAside { chat, through, refusal }) = crate::escape(&view) else { panic!("the list stands") };
    assert_eq!(refusal, Some(1));
    h.tui.step(Told::OffersAside { chat, through, refusal });
    assert!(!shown(&h.frame(120)).contains("Not accepted:"));
    h.tui.step(Told::ShowOffers { chat });
    let shown = shown(&h.frame(120));
    assert!(shown.contains(ONE));
    assert!(!shown.contains("Not accepted:"));
}

const LAND_HEADLINE: &str = "Land";
const HOME: Option<(&[u8], Option<&[u8]>)> = Some((b"cowsql", Some(b"main")));

fn held(exits: &[&str], change: bool) -> c::CopyRead {
    c::CopyRead::Held(held_answer(exits, change))
}

pub(super) fn held_answer(exits: &[&str], change: bool) -> Box<w::CopyAnswer> {
    let mut base = [0; 32];
    for (at, byte) in [0x3f, 0x9c, 0x2a, 0x15].into_iter().enumerate() {
        *base.get_mut(at).unwrap() = byte;
    }
    let mut headlines = List::with_capacity(u32::try_from(exits.len()).unwrap());
    for headline in exits {
        headlines
            .push(w::ChatExit {
                name: b"exit".as_slice().into(),
                kind: w::ExitKind::Landing,
                headline: headline.as_bytes().into(),
                line: None,
                takes: List::with_capacity(0),
            })
            .unwrap();
    }
    Box::new(w::CopyAnswer {
        branch: b"temper/9/chat".as_slice().into(),
        head: [0; 32],
        base,
        saved: None,
        conflicts: List::with_capacity(0),
        offer: None,
        change: change.then_some(w::CopyChange {
            task: 15,
            state: b"landing".as_slice().into(),
            applying_repair: None,
        }),
        asks: List::with_capacity(0),
        state: w::CopyState::Pairing,
        exits: headlines,
        offers: List::with_capacity(0),
        started: List::with_capacity(0),
        attended: false,
        repair_holding: None,
        sent_files: List::with_capacity(0),
        handed_files: List::with_capacity(0),
    })
}

fn drawn(copy: c::CopyFixture) -> crate::View {
    let root = c::root(&c::Input { copy: Some(copy), ..c::Input::empty() });
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: 80 });
    let mut view = f::view();
    f::build(&mut view, &tui, &root);
    view
}

#[test]
fn a_copy_introduces_its_repository_base_and_exits_before_the_request() {
    const ONE: &str = "A chat with its own copy of cowsql, from main at 3f9c2a1. When it's ready: Land";
    for (read, home, expected) in [
        (held(&[LAND_HEADLINE], false), HOME, Some(ONE)),
        (
            held(&[LAND_HEADLINE, "Hand it over", "Start a milestone"], false),
            HOME,
            Some(
                "A chat with its own copy of cowsql, from main at 3f9c2a1. When it's ready: Land · Hand it over · Start a milestone",
            ),
        ),
        (held(&[], false), HOME, Some("A chat with its own copy of cowsql, from main at 3f9c2a1.")),
        (held(&[], false), None, Some("A chat with its own copy of hello, at 3f9c2a1.")),
        (held(&[], false), Some((b"hello", None)), Some("A chat with its own copy of hello, at 3f9c2a1.")),
        (c::CopyRead::Waiting, HOME, None),
        (c::CopyRead::None, HOME, None),
    ] {
        let view = drawn(c::CopyFixture::new(read, home));
        let tree = view.tree();
        let expected_log = if let Some(expected) = expected {
            let intro = f::find(tree, Role::Paragraph, expected.as_bytes());
            assert_eq!(intro.styles.as_slice(), &[look::HINT]);
            skein_lib::bytes::concat(&[expected.as_bytes(), c::REQUEST])
        } else {
            Box::from(c::REQUEST)
        };
        f::find(tree, Role::Log, &expected_log);
        if expected == Some(ONE) {
            let size = Size { columns: 80, rows: 24 };
            let mut frame = Frame::new(size);
            skein_ui_screen::render(
                tree,
                &crate::theme(crate::Scheme::Dark, None),
                size,
                &mut Focus::default(),
                &mut frame,
            );
            let drawn = frame.text();
            assert!(
                skein_lib::bytes::find(
                    &drawn,
                    b"A chat with its own copy of cowsql, from main at 3f9c2a1. When it's ready: Land\n\n"
                )
                .is_some(),
                "{}",
                String::from_utf8_lossy(&drawn)
            );
        }
    }
}

#[test]
fn a_copy_changes_quiet_line_begins_with_its_task_and_state() {
    for change in [false, true] {
        let view = drawn(c::CopyFixture::new(held(&[], change), HOME));
        let tree = view.tree();
        let right = f::text(tree, f::bottom_halves(tree).1);
        assert_eq!(right.starts_with("T15 · landing".as_bytes()), change);
    }
}

#[test]
fn the_quiet_line_shows_an_applying_repair_without_a_local_accept() {
    let mut h = CopyChat::new(&c::Input::empty());
    let mut copy = copy();
    copy.offer = None;
    copy.offers = List::with_capacity(0);
    copy.change = Some(w::CopyChange { task: 15, state: b"landing".as_slice().into(), applying_repair: Some(2) });
    h.deliver(&copy);
    let printed = shown(&h.frame(120));
    assert!(printed.contains("Repair offer 2 accepted — applying repair"), "{printed}");
    assert!(!printed.contains("Enter accepts"));
}

#[test]
fn a_copy_change_precedes_its_offer_hint() {
    const COLUMNS: u16 = 120; // Room for the model and both quiet-line parts.
    let mut h = CopyChat::new(&c::Input::empty());
    let mut copy = copy();
    copy.change = Some(w::CopyChange { task: 15, state: b"landing".as_slice().into(), applying_repair: None });
    h.deliver(&copy);
    h.tui.step(Told::OffersAside { chat: c::TASK, through: copy.offer.as_ref().unwrap().number, refusal: None });
    let printed = shown(&h.frame(COLUMNS));
    assert!(printed.contains("T15 · landing · an offer stands · ↓ shows it"), "{printed}");
}
