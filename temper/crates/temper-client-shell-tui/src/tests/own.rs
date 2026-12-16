//! Places before their first words and empty sends (client/tui/pages/README.md, 2).
use super::*;
use temper_client_view::shared::NeedTarget;

const WEB_LINK: &[u8] = b"http://127.0.0.1:8367/sign-in?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

fn web_host(project: bool, printed: bool) -> (Host, u64) {
    let mut host = super::host();
    start_local(&mut host, true, true, None, None);
    let signing = host.report(Report::Local { link: Some(local_link("127.0.0.1:8367", LOCAL_SECRET)) });
    let duties = reply(&mut host, local_exchange(&signing), sign_in_bytes(&signed_in_answer()));
    admit(&mut host, duties);
    let mut me = launchpad_me(project);
    if project {
        let bytes = skein_codec::piece::split(&mut Reader::new(&me.projects)).unwrap().unwrap();
        let mut row = w::MeProject::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
        row.project = 1;
        row.name = records::wire_text(b"fabrig");
        me.projects = pieces(&[project_bytes(&row)]);
    }
    let hello = hello_for_me(&host, me);
    let duties =
        host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(hello) }));
    let duties = admit(&mut host, duties);
    let watch = playground::forges_watch(&duties);
    host.report(Report::Stage(BoxStage::Running));
    if printed {
        host.report(Report::Front(temper_client_tui::BoxLine::Link { url: Secret::new(WEB_LINK.into()) }));
    }
    assert_eq!(host.root.pages().project(), project.then_some(1));
    assert_eq!(host.state().last_linked(), Some(false));
    (host, watch)
}

fn web_linked(host: &mut Host, watch: u64, linked: bool) {
    use temper_client_protocol_wire::{self as wire, v1 as f};
    let record = wire::forges(&f::Forges {
        playground_revision: 0,
        forges: List::with_capacity(0),
        full: List::with_capacity(0),
        linked,
    });
    let event = w::StreamEvent::Delivery(w::Delivery { watch, document: goal::family(record), digest: [0; 32] });
    let duties = host.report(Report::Heard(jig_client::Event::Streamed {
        message: jig_client::Streamed::Record(stream_bytes(&event)),
    }));
    admit(host, duties);
    assert_eq!(host.root.forge().linked(), Some(linked), "fixture delivered forges");
    assert_eq!(host.state().last_linked(), Some(linked), "host told the state");
}

#[test]
fn web_opens_the_page_and_sign_in_opens_only_the_live_link() {
    const HOME: &[u8] = b"http://127.0.0.1:8367/fabrig";
    for sent in [false, true] {
        let (mut host, watch) = web_host(true, true);
        check_opens(&mut host, sent, "/web", Own::Web, HOME);
        check_opens(&mut host, sent, "/sign-in", Own::SignIn, WEB_LINK);

        web_linked(&mut host, watch, true);
        assert!(host.state().live_link().is_none());
        check_opens(&mut host, sent, "/web", Own::Web, HOME);
        key_words(&mut host, "/sign-in");
        assert_eq!(host.event_of(&Key::Enter), Some(Event::Send), "a spent link is not offered");
        assert!(host.report(Report::Key(Key::Enter)).open.is_none());

        let fresh = b"http://127.0.0.1:8367/sign-in?secret=BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBA".as_slice();
        host.report(Report::Front(temper_client_tui::BoxLine::Link { url: Secret::new(fresh.into()) }));
        // A repeated true document must not spend a fresh line.
        web_linked(&mut host, watch, true);
        host.composer_words(Box::default());
        check_opens(&mut host, sent, "/sign-in", Own::SignIn, fresh);
    }
}

fn check_opens(host: &mut Host, sent: bool, words: &str, command: Own, expected: &[u8]) {
    key_words(host, words);
    let page = host.root.pages().address().clone();
    let duties = if sent {
        assert_eq!(host.event_of(&Key::Enter), Some(Event::Own { command }));
        host.report(Report::Key(Key::Enter))
    } else {
        give(host, Event::Own { command })
    };
    assert_eq!(duties.open.as_deref(), Some(expected), "{words}, sent={sent}");
    assert!(duties.asked.is_empty(), "nothing reaches the root");
    assert_eq!(host.root.pages().address(), &page);
    assert_eq!(host.words(), b"");
    host.report(Report::Opened { opened: true });
}

#[test]
fn web_on_the_welcome_opens_the_root_regardless_of_the_link() {
    for (printed, spent) in [(false, false), (true, false), (true, true)] {
        let (mut host, watch) = web_host(false, printed);
        if spent {
            web_linked(&mut host, watch, true);
        }
        check_opens(&mut host, true, "/web", Own::Web, b"http://127.0.0.1:8367/");
    }
}

#[test]
fn web_opener_outcomes_choose_the_link_or_page_note() {
    for link in [false, true] {
        for opened in [false, true] {
            let (mut host, _) = web_host(true, true);
            let command = if link { Own::SignIn } else { Own::Web };
            give(&mut host, Event::Own { command });
            let before = text(&mut host);
            let duties = host.report(Report::Opened { opened });
            assert_eq!(duties.asked.len(), 0);
            assert_eq!(host.state().link_not_opened(), link && !opened);
            assert_eq!(
                host.state().not_opened(),
                if !link && !opened { Some(b"http://127.0.0.1:8367/fabrig".as_slice()) } else { None }
            );
            let after = text(&mut host);
            if opened {
                assert_eq!(after, before, "opening draws nothing");
            } else if link {
                assert!(after.contains("Open this link in a browser that reaches temper:"));
                key_words(&mut host, "a");
                assert!(host.state().link_not_opened(), "typing leaves the note standing");
                give(&mut host, Event::Command { command: Command::Help });
                assert!(!host.state().link_not_opened(), "the next send lowers it");
                give(&mut host, Event::Own { command: Own::SignIn });
                host.report(Report::Opened { opened: false });
                give(&mut host, Event::Act { act: Act::Go { address: Address::Home { project: 1 } } });
                assert!(!host.state().link_not_opened(), "the next screen lowers it");
            } else {
                assert!(after.contains("Open http://127.0.0.1:8367/fabrig in your browser."));
            }
        }
    }
}

#[test]
fn an_own_name_opens_its_empty_place() {
    for sent in [false, true] {
        let mut host = waiting_at(false);
        let object = shared_question(&host);
        let command = Own::Ask;
        key_words(&mut host, "/ask");
        host.frame();
        host.tell(Told::Picked { row: Some(Row::Need { target: NeedTarget::Object(object) }), in_list: true });
        host.tell(Told::Walk { first: NeedTarget::Object(object) });
        let address = host.root.pages().address().clone();
        if sent {
            give(&mut host, Event::Send);
        } else {
            assert_eq!(host.event_of(&Key::Enter), Some(Event::Own { command }));
            host.report(Report::Key(Key::Enter));
        }
        assert_eq!(host.state().place(), Some(ComposerPlace::Ask), "sent={sent}");
        assert_eq!(host.root.pages().address(), &address);
        assert_eq!(host.words(), b"");
        assert_eq!(host.state().picked(), None);
        assert!(host.state().walk().is_none());
        assert!(text(&mut host).contains("or ← to go back."));
        for character in "fix the README".chars() {
            empty(&host.report(Report::Key(Key::Char(character))));
        }
        assert_eq!(host.words(), b"fix the README");
    }
}

#[test]
fn an_offered_name_with_only_whitespace_opens_its_empty_place() {
    for words in ["/ask ", "/ask  \t", "/ask\u{2003}"] {
        let mut host = one_chat_host();
        typed(&mut host, words.as_bytes());
        host.frame();
        host.report(Report::Key(Key::End));
        host.report(Report::Key(Key::Left));
        let written = host.state().box_written();
        let address = host.root.pages().address().clone();
        host.frame();
        assert_eq!(host.event_of(&Key::Enter), Some(Event::Send));
        empty(&host.report(Report::Key(Key::Enter)));
        assert_eq!(host.root.pages().address(), &address, "{words:?}: no navigation");
        assert!(host.words().is_empty(), "{words:?}");
        assert!(host.state().place().is_some());
        assert!(host.state().box_written() > written, "cleared the box");
        assert_eq!(host.state().notice(), None, "no notice");
        host.frame();
        assert_eq!(host.focus.caret, 0, "caret at the empty box start");
    }
}

#[test]
fn an_unoffered_name_with_space_is_a_chats_message() {
    let mut host = reply_host();
    typed(&mut host, b"/change ");
    host.frame();
    assert_eq!(host.event_of(&Key::Enter), Some(Event::Send));
    let duties = host.report(Report::Key(Key::Enter));
    let duties = stored(&mut host, duties);
    let asks = sent_ask(&duties);
    let [(_, w::Ask::Message(message))] = asks.as_slice() else { panic!("chat message: {asks:?}") };
    assert_eq!(message.words.as_ref(), b"/change ");
    assert_eq!(host.words(), b"");
}

#[test]
fn ask_restores_its_own_words_until_the_start_succeeds() {
    let (mut host, _, _) = signed_host(true);
    let ask = Event::Own { command: Own::Ask };
    typed(&mut host, b"draft words");
    no_box_writes(&give(&mut host, ask.clone()));
    assert_eq!(host.words(), b"");
    typed(&mut host, b"q");
    no_box_writes(&give(&mut host, Event::Back));
    assert_eq!(host.words(), b"draft words");
    no_box_writes(&give(&mut host, ask.clone()));
    assert_eq!(host.words(), b"q");

    for refused in [true, false] {
        host.frame();
        assert_eq!(host.event_of(&Key::Enter), Some(Event::Send));
        let duties = host.report(Report::Key(Key::Enter));
        let mut duties = admit(&mut host, duties);
        if sent_ask(&duties).is_empty() {
            let due = root::next_deadline(&host.root).expect("start retry");
            host.clocks(due, host.env.wall);
            duties.asked.extend(host.report(Report::Due).asked);
        }
        let asks = sent_ask(&duties);
        let [(exchange, w::Ask::Create(_))] = asks.as_slice() else { panic!("one Ask temper start: {asks:?}") };
        if refused {
            let answer = w::Final::Refused(w::Refused { refusal: w::Refusal::NotOffered, at: None });
            let duties = reply(&mut host, *exchange, final_bytes(&answer));
            admit(&mut host, duties);
            assert_eq!(host.state().place(), Some(ComposerPlace::Ask));
            assert_eq!(host.words(), b"q", "refused words stay in Ask");
        } else {
            let duties = reply(&mut host, *exchange, created_bytes(NEWEST));
            admit(&mut host, duties);
        }
    }
    assert_eq!(host.state().place(), None);
    assert_eq!(host.root.pages().address(), &Address::Chat { task: NEWEST });
    no_box_writes(&give(&mut host, Event::Command { command: Command::New }));
    assert_eq!(host.words(), b"");
    no_box_writes(&give(&mut host, Event::Back));
    assert_eq!(host.words(), b"draft words");
    no_box_writes(&give(&mut host, ask));
    assert_eq!(host.words(), b"", "a successful start empties Ask");
}

#[test]
fn first_words_start_the_places_chat_and_a_refusal_can_be_sent_again() {
    for (command, from, label, expected) in [(Own::Ask, Address::Home { project: 3 }, 7, b"fix the README".as_slice())]
    {
        let mut host = one_chat_host();
        give(&mut host, Event::Own { command });
        for character in "fix the README".chars() {
            host.frame();
            empty(&host.report(Report::Key(Key::Char(character))));
        }
        assert!(text(&mut host).contains("fix the README"));
        for refused in [true, false] {
            host.frame();
            assert_eq!(host.event_of(&Key::Enter), Some(Event::Send));
            let duties = host.report(Report::Key(Key::Enter));
            assert_eq!(host.root.pages().address(), &from);
            assert_eq!(host.state().place(), Some(ComposerPlace::Ask));
            assert_eq!(host.words(), b"fix the README");
            let mut duties = admit(&mut host, duties);
            for _ in 0..3 {
                if !sent_ask(&duties).is_empty() {
                    break;
                }
                let due = root::next_deadline(&host.root).expect("start retry");
                host.clocks(due, host.env.wall);
                let more = host.report(Report::Due);
                duties.asked.extend(admit(&mut host, more).asked);
            }
            let asks = sent_ask(&duties);
            let [(exchange, w::Ask::Create(create))] = asks.as_slice() else {
                panic!("{command:?}, refused={refused}: {asks:?}")
            };
            let bytes = skein_codec::piece::split(&mut Reader::new(create.tasks.as_ref())).unwrap().unwrap();
            let task = w::NewTask::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
            assert_eq!((task.label, task.spec.words.as_ref()), (label, expected));
            if refused {
                let answer = w::Final::Refused(w::Refused { refusal: w::Refusal::NotOffered, at: None });
                let duties = reply(&mut host, *exchange, final_bytes(&answer));
                admit(&mut host, duties);
                assert_eq!(host.state().place(), Some(ComposerPlace::Ask));
                assert_eq!(host.words(), b"fix the README");
                let refusal = temper_client_view::shared::refusal(&host.root, host.view.words().view()).unwrap();
                assert!(text(&mut host).contains(core::str::from_utf8(&refusal).unwrap()));
            } else {
                reply(&mut host, *exchange, created_bytes(NEWEST));
                assert_eq!(host.root.pages().address(), &Address::Chat { task: NEWEST });
                assert_eq!(host.state().place(), None);
                assert!(!text(&mut host).contains("or ← to go back."));
            }
        }
    }
}

#[test]
fn left_goes_back_from_a_place_and_escape_only_closes_its_list() {
    {
        let mut host = one_chat_host();
        let address = host.root.pages().address().clone();
        give(&mut host, Event::Own { command: Own::Ask });
        for words in [b"".as_slice(), b" \t\xe2\x80\x83"] {
            typed(&mut host, words);
            empty(&give(&mut host, Event::Send));
            assert_eq!(host.state().place(), Some(ComposerPlace::Ask));
            assert_eq!(host.root.pages().address(), &address);
        }
        typed(&mut host, b"words");
        host.frame();
        assert_eq!(host.event_of(&Key::Escape), None);
        empty(&host.report(Report::Key(Key::Escape)));
        assert_eq!(host.words(), b"words");
        typed(&mut host, b"/");
        host.frame();
        assert_eq!(host.event_of(&Key::Escape), Some(Event::Dismiss));
        host.report(Report::Key(Key::Escape));
        assert_eq!(host.state().place(), Some(ComposerPlace::Ask));
        host.frame();
        assert_eq!(host.event_of(&Key::Escape), None);
        empty(&host.report(Report::Key(Key::Escape)));
        assert_eq!(host.state().place(), Some(ComposerPlace::Ask));
        assert_eq!(host.event_of(&Key::Left), Some(Event::Back));
        empty(&host.report(Report::Key(Key::Left)));
        assert_eq!(host.state().place(), None);
        assert_eq!(host.root.pages().address(), &address);
        assert!(host.state().notice().is_none());
    }
    let mut host = one_chat_host();
    key_words(&mut host, "/ask");
    host.report(Report::Key(Key::Enter));
    host.frame();
    assert_eq!(host.state().place(), Some(ComposerPlace::Ask));
    assert_eq!(host.event_of(&Key::Escape), None);
    assert_eq!(host.event_of(&Key::Left), Some(Event::Back));
    // A start's intermediate NewChat, as left by a refused start.
    host.start_at(Address::NewChat);
    host.report(Report::Due);
    host.frame();
    assert_eq!(host.event_of(&Key::Left), Some(Event::Back));
    host.report(Report::Key(Key::Left));
    assert_eq!(host.root.pages().address(), &Address::Home { project: 3 });
    assert_eq!(host.state().place(), None);
}

#[test]
fn commands_keep_the_place_but_navigation_and_sign_out_end_it() {
    let mut host = picker_host();
    give(&mut host, Event::Own { command: Own::Ask });
    typed(&mut host, b"/model");
    give(&mut host, Event::Send);
    assert_eq!(host.root.pages().listing(), Some(root::pages::terminal::Listing::Model));
    host.frame();
    assert_eq!(
        host.event_of(&Key::Enter),
        Some(Event::Act { act: Act::Terminal(root::pages::terminal::Act::ChooseModel { index: 0, account: None }) })
    );
    host.report(Report::Key(Key::Enter));
    host.frame();
    host.report(Report::Key(Key::Enter));
    assert_eq!(host.state().place(), Some(ComposerPlace::Ask));
    assert!(host.root.pages().listing().is_none());
    typed(&mut host, b"/new");
    give(&mut host, Event::Send);
    assert_eq!(host.state().place(), Some(ComposerPlace::NewChat));
    give(&mut host, Event::Own { command: Own::Ask });
    give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: NEWEST } } });
    assert_eq!(host.state().place(), None);
    give(&mut host, Event::Own { command: Own::Ask });
    host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::SignedOut }));
    assert_eq!(host.state().place(), None);
}

#[test]
fn a_places_empty_box_has_no_launchpad_or_pane_keys() {
    let mut host = waiting_at(false);
    give(&mut host, Event::Own { command: Own::Ask });
    for key in [Key::Up, Key::Down, Key::Control(b'o')] {
        host.frame();
        assert_eq!(host.event_of(&key), None, "{key:?}");
        empty(&host.report(Report::Key(key)));
        assert_eq!(host.state().picked(), None);
    }
    key_words(&mut host, "n");
    assert_eq!(host.words(), b"n");
    assert!(host.state().walk().is_none());
    assert!(!text(&mut host).contains("needs you · Tab"));
    assert!(!text(&mut host).contains("Ctrl-o"));
}

fn pickers_with_current_values() -> Host {
    let mut plain = picker_model(List::with_capacity(0));
    plain.number = 2;
    plain.name = b"plain".as_slice().into();
    plain.efforts = List::with_capacity(0);
    plain.effort = None;
    let models = List::from_boxed(Box::new([plain, picker_model(List::from_boxed(Box::new([picker_speed(b"fast")])))]));
    let defaults = List::from_boxed(Box::new([w::MeDefault {
        template: jig_client::shapes::CHAT,
        choice: w::LlmChoice {
            account: None,
            main: Some(w::ModelEffort {
                model: b"model".as_slice().into(),
                effort: Some(b"high".as_slice().into()),
                speed: Some(b"fast".as_slice().into()),
            }),
            subagents: Some(List::with_capacity(0)),
            later: None,
        },
    }]));
    picker_host_with_catalogue(&models, &defaults)
}

fn active_option(host: &Host) -> &[u8] {
    let active = host.focus.active.expect("menu has an active option");
    host.tree().find(active).unwrap().name.as_deref().unwrap()
}

#[test]
fn pickers_start_at_current_and_keep_it_marked() {
    let mut host = pickers_with_current_values();
    for (command, current, other) in [
        ("/model", "model (current)", "plain"),
        ("/effort", "high (current)", "low"),
        ("/speed", "fast (current)", "standard"),
    ] {
        key_words(&mut host, command);
        empty(&host.report(Report::Key(Key::Enter)));
        host.frame();
        assert_eq!(active_option(&host), current.as_bytes(), "{command}");
        empty(&host.report(Report::Key(Key::Up)));
        let frame = text(&mut host);
        assert_eq!(active_option(&host), other.as_bytes(), "{command}");
        assert!(frame.contains(current), "{command}: {frame}");
        empty(&host.report(Report::Key(Key::Escape)));
    }
}

fn current_model_taken() -> Host {
    let mut host = pickers_with_current_values();
    key_words(&mut host, "/model");
    for key in [Key::Enter, Key::Enter] {
        host.frame();
        empty(&host.report(Report::Key(key)));
    }
    host.frame();
    host
}

#[test]
fn pressing_the_current_model_opens_the_current_effort() {
    let host = current_model_taken();
    assert_eq!(host.root.pages().listing(), Some(terminal::Listing::Effort));
    assert_eq!(active_option(&host), b"high (current)");
}

#[test]
fn tab_does_not_copy_an_effort_into_the_box() {
    let mut host = current_model_taken();
    empty(&host.report(Report::Key(Key::Tab)));
    assert_eq!(host.words(), b"");
    assert_eq!(host.root.pages().listing(), Some(terminal::Listing::Effort));
}

#[test]
fn a_model_without_efforts_returns_to_the_box() {
    let mut host = pickers_with_current_values();
    key_words(&mut host, "/model");
    for key in [Key::Enter, Key::Up, Key::Enter] {
        host.frame();
        empty(&host.report(Report::Key(key)));
    }
    assert_eq!(host.root.pages().listing(), None);
    let me = host.root.pages().me(host.root.client()).unwrap();
    let choice = host.root.pages().choice().chosen(me).unwrap();
    assert_eq!(choice.main.as_ref().unwrap().model.bytes(), b"plain");
    assert!(choice.main.as_ref().unwrap().effort.is_none());
}

pub(super) fn picker_speed(name: &[u8]) -> w::SettingSpeed {
    w::SettingSpeed {
        name: name.into(),
        also: List::with_capacity(0),
        input_price: 1,
        cached_price: 1,
        cache_write_price: None,
        output_price: 1,
    }
}

pub(super) fn picker_host() -> Host {
    picker_host_with_speeds(List::with_capacity(0))
}

pub(super) fn picker_host_with_speeds(speeds: List<w::SettingSpeed>) -> Host {
    picker_host_with_catalogue(&List::from_boxed(Box::new([picker_model(speeds)])), &List::with_capacity(0))
}

pub(super) fn picker_model(speeds: List<w::SettingSpeed>) -> w::MeModel {
    w::MeModel {
        new_until: None,
        number: 1,
        source: w::ModelSource::Stock,
        estimated: false,
        name: b"model".as_slice().into(),
        provider: None,
        window: 8192,
        output: 1024,
        efforts: List::from_boxed(Box::new([b"low".as_slice().into(), b"high".as_slice().into()])),
        effort: Some(b"low".as_slice().into()),
        prices: w::MePrices { input: 1, cached: 1, cache_write: None, output: 1, unit: 1 },
        description: None,
        shown: None,
        accounts: List::from_boxed(Box::new([1])),
        picker: true,
        speeds,
        speed: None,
    }
}

pub(super) fn picker_host_with_catalogue(models: &List<w::MeModel>, defaults: &List<w::MeDefault>) -> Host {
    let (mut host, watch, _) = signed_host(true);
    let me = catalogue_me(models, defaults);
    let duties = delivery(&mut host, watch, &w::DeliveryValue::Me(me));
    admit(&mut host, duties);
    host
}

pub(super) fn catalogue_me(models: &List<w::MeModel>, defaults: &List<w::MeDefault>) -> w::Me {
    let mut me = launchpad_me(true);
    let mut projects = Vec::new();
    let mut reader = Reader::new(&me.projects);
    while let Some(bytes) = skein_codec::piece::split(&mut reader).unwrap() {
        let mut project = w::MeProject::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
        project.models = models.clone();
        project.defaults = defaults.clone();
        projects.push(project_bytes(&project));
    }
    me.projects = pieces(&projects);
    me
}

#[test]
fn new_opens_a_blank_composer_from_each_launchpad_state() {
    for (from, words) in [
        ("Chats", "/new"),
        ("Needs you with row picked", "/new "),
        ("Ask", "/new\u{2003}"),
        ("walk with reply aside", "/new"),
        ("New chat", "/new"),
    ] {
        let mut host = waiting_at(false);
        let object = shared_question(&host);
        if from == "Ask" {
            typed(&mut host, b"home draft");
            give(&mut host, Event::Own { command: Own::Ask });
        }
        if from == "New chat" {
            give(&mut host, Event::Command { command: Command::New });
            typed(&mut host, b"abandoned draft");
            give(&mut host, Event::Back);
        }
        if from == "Needs you with row picked" || from == "walk with reply aside" {
            give(&mut host, Event::Tab { tab: Tab::Needs });
            give(&mut host, Event::Picked { row: Some(Row::Need { target: NeedTarget::Object(object) }) });
        }
        if from == "walk with reply aside" {
            give(&mut host, Event::WalkFrom { target: NeedTarget::Object(object) });
            give(&mut host, Event::Aside { object });
        }
        typed(&mut host, words.as_bytes());
        host.frame();
        if from == "Needs you with row picked" {
            assert_eq!(host.state().picked(), Some((Row::Need { target: NeedTarget::Object(object) }, false)));
        }
        if from == "walk with reply aside" {
            assert!(host.state().walk().is_some());
            // A standing walk's list owns Enter.
            empty(&give(&mut host, Event::Send));
        } else {
            empty(&host.report(Report::Key(Key::Enter)));
        }
        assert_eq!(host.root.pages().address(), &Address::Home { project: 3 }, "{from}");
        assert_new_chat_screen(&mut host);
        assert!(host.state().walk().is_none(), "{from}");
        assert!(host.state().aside().is_none(), "{from}");
        assert_eq!(host.event_of(&Key::Left), Some(Event::Back));
        host.report(Report::Key(Key::Left));
        assert_eq!(host.state().place(), None);
        if from == "Ask" {
            assert_eq!(host.words(), b"home draft");
        }
    }
}

fn assert_new_chat_screen(host: &mut Host) {
    assert_eq!(host.state().place(), Some(ComposerPlace::NewChat));
    assert_eq!(host.words(), b"");
    assert_eq!(host.root.pages().listing(), None);
    assert_eq!(host.state().picked(), None);
    assert!(host.state().notice().is_none());
    assert!(host.frame().cursor().is_some());
    assert_eq!(host.view.tab(), None, "no launchpad tabs");
    let screen = text(host);
    assert!(screen.contains(" / New chat"), "{screen}");
    assert!(screen.contains("❯ Type a message, or ← to go back."), "{screen}");
}

#[test]
fn new_completes_from_a_prefix_on_the_launchpad() {
    let mut host = one_chat_host();
    key_words(&mut host, "/n");
    assert!(has_option(&host, b"/new"));
    empty(&host.report(Report::Key(Key::Tab)));
    assert_eq!(host.words(), b"/new");
    host.frame();
    assert_eq!(host.event_of(&Key::Enter), Some(Event::Command { command: Command::New }));
    empty(&host.report(Report::Key(Key::Enter)));
    assert_new_chat_screen(&mut host);
}

#[test]
fn removed_commands_are_unknown_on_the_launchpad_chat_and_talk() {
    use temper_client_tui::Notice;
    for (chat, talk) in [(false, false), (true, false), (false, true)] {
        let mut host = if talk { talk::talk_host(true, false) } else { home_host(false) };
        if chat {
            person_chat(&mut host);
        }
        let address = host.root.pages().address().clone();
        let notes = host.root.pages().notes().len();
        for command in ["/brief", "/needs", "/chats", "/tell"] {
            typed(&mut host, command.as_bytes());
            host.frame();
            assert_eq!(host.event_of(&Key::Enter), Some(Event::Send), "{address:?}: {command}");
            empty(&host.report(Report::Key(Key::Enter)));
            assert_eq!(host.root.pages().address(), &address);
            assert_eq!(host.root.pages().listing(), None);
            assert_eq!(host.root.pages().notes().len(), notes);
            assert!(host.root.pages().tell().is_none());
            assert!(host.state().walk().is_none());
            assert_eq!(host.state().place(), None);
            assert_eq!(host.words(), b"");
            assert_eq!(host.state().notice(), Some(&Notice::Unknown { words: command.as_bytes().into() }));
            let notice = format!("Unknown command {command} · /help lists them");
            assert!(text(&mut host).lines().any(|line| line.contains("● Live") && line.contains(&notice)));
        }
    }
}

#[test]
fn new_in_a_conversation_opens_a_blank_composer() {
    for talk in [false, true] {
        let mut host = if talk { talk::talk_host(true, false) } else { home_host(false) };
        if !talk {
            person_chat(&mut host);
        }
        key_words(&mut host, "/new");
        assert_eq!(host.event_of(&Key::Enter), Some(Event::Command { command: Command::New }));
        host.report(Report::Key(Key::Enter));
        assert_eq!(host.root.pages().address(), &Address::Home { project: 3 });
        assert_new_chat_screen(&mut host);
    }
}
