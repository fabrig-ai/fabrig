//! Closing a chat through the shipped host (temper/docs/design/client/tui/pages/chat.md, 1; launchpad.md, 7).
use super::*;
use temper_client_tui::Notice;
use temper_client_view::shared::NeedTarget;

#[path = "close/copy.rs"]
mod copy;

const CHAT: u64 = 12;
const PROJECT: u32 = 3;
const NAMED: u64 = 4;
const NAME: &[u8] = b"Away mode";
const NAMED_NOTICE: &str = "Closed T4 · Away mode";

pub(super) fn task(title: &[u8], ended: bool) -> w::Task {
    task_facts(title, ended, None)
}

fn task_facts(title: &[u8], ended: bool, hold: Option<w::ChipHold>) -> w::Task {
    task_with_title(CHAT, title, ended, hold)
}

pub(super) fn task_with_title(number: u64, title: &[u8], ended: bool, hold: Option<w::ChipHold>) -> w::Task {
    let chip = if ended {
        records::owner_chip_record(w::ChipPhase::Ended, w::Phase::Ended)
    } else if let Some(hold) = &hold {
        records::owner_chip_record(
            w::ChipPhase::Held(w::ChipPhaseHeld { reason: hold.reason.clone(), revision: hold.revision }),
            w::Phase::Held,
        )
    } else {
        chat_chip(number, title)
    };
    let mut reader = Reader::new(chip.rows.as_ref());
    let mut rows = Vec::new();
    while let Some(bytes) = skein_codec::piece::split(&mut reader).unwrap() {
        let mut fact = w::Fact::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
        if let w::Fact::Chip(row) = fact {
            let mut row = row;
            let mut fields = row.value;
            fields.task = number;
            fields.title = records::wire_text(title);
            fields.executor = w::ChipExecutor::Agent(w::ChipExecutorAgent { charter: 5, scope: None, kind: None });
            if ended {
                fields.phase = w::Phase::Ended;
            }
            row.value = fields;
            fact = w::Fact::Chip(row);
        } else if let w::Fact::ChipDetails(row) = fact {
            let mut row = row;
            let mut fields = row.value;
            fields.live_delegates = 0;
            fields.hold = hold.clone();
            if ended {
                fields.ended_at = Some(0);
            }
            row.value = fields;
            fact = w::Fact::ChipDetails(row);
        }
        rows.push(fact);
    }
    let mut task = records::task_record();
    task.project = PROJECT;
    task.chip = records::chip_from_rows(&rows);
    task.activity = 0;
    task.result = None;
    task.delegates = Box::default();
    task.waits_on = w::WaitsOn::News;
    task.hold = hold;
    task.acts = offers(&[w::ActKind::Cancel, w::ActKind::Message]);
    task
}

pub(super) fn offers(acts: &[w::ActKind]) -> Box<[u8]> {
    let mut offers = Vec::new();
    for act in acts {
        let offer = w::Offered { act: act.clone(), admission: w::Admission::Allowed, effect: None };
        let mut writer = Writer::new(
            usize::try_from(offer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        offer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
        offers.push(writer.finish());
    }
    pieces(&offers)
}

fn key_chat(ended: bool) -> (Host, u64) {
    let (mut host, _, _) = signed_host(true);
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } });
    let duties = admit_watches(&mut host, duties);
    let watched = watch(&duties, &w::Subject::Task(w::SubjectTask { task: CHAT }));
    let duties = delivery(&mut host, watched, &w::DeliveryValue::Task(Box::new(task(b"Chat", ended))));
    admit(&mut host, duties);
    (host, watched)
}

fn left_goes_home(host: &mut Host, words: &str) {
    host.frame();
    if !words.is_empty() {
        host.report(Report::Key(Key::Paste(words.as_bytes().into())));
        host.report(Report::Key(Key::Left));
        assert_eq!(host.focus.caret, 1);
        assert_eq!(host.event_of(&Key::Left), None);
        host.report(Report::Key(Key::Left));
        assert_eq!(host.focus.caret, 0);
        assert_eq!(host.words(), b"hi");
        host.report(Report::Key(Key::End));
        host.report(Report::Key(Key::Home));
    }
    assert_eq!(host.event_of(&Key::Left), Some(Event::Back));
    host.report(Report::Key(Key::Left));
    assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
}

#[test]
fn control_t_toggles_calls_without_editing_the_box_or_its_list() {
    let (mut host, _) = key_chat(false);
    let mut decoder = skein_ui_screen_terminal::Decoder::new(1);
    let mut keys = skein_lib::Queue::with_capacity(1);
    decoder.read(b"\x14", &mut keys);
    let key = keys.pop().expect("the terminal's Ctrl-t");
    host.report(Report::Resize(Size { columns: 120, rows: 24 }));
    assert!(!host.state().calls_shown());
    for shown in [true, false] {
        host.frame();
        typed(&mut host, b"/");
        host.frame();
        host.report(Report::Key(Key::Home));
        assert_eq!(host.focus.caret, 0);
        assert_eq!(host.event_of(&key), Some(Event::Calls));
        empty(&host.report(Report::Key(key.clone())));
        assert_eq!(host.state().calls_shown(), shown);
        assert_eq!(host.words(), b"/");
        host.frame();
        assert_eq!(host.focus.caret, 0);
        assert_eq!(host.event_of(&Key::Escape), Some(Event::Dismiss));
        host.report(Report::Key(Key::Escape));
        assert_eq!(text(&mut host).contains("every call shown · Ctrl-t hides them"), shown);
    }
}

#[test]
fn calls_shown_survives_the_launchpad_and_applies_to_the_next_chat() {
    let (mut host, _) = key_chat(false);
    let key = Key::Control(b't');
    empty(&host.report(Report::Key(key.clone())));
    assert!(host.state().calls_shown());
    give(&mut host, Event::Command { command: Command::New });
    assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
    assert!(!text(&mut host).contains("every call shown"));
    let revision = host.state().revision();
    assert_eq!(host.event_of(&key), None);
    empty(&host.report(Report::Key(key.clone())));
    assert!(host.state().calls_shown());
    assert_eq!(host.state().revision(), revision);

    let address = Address::Chat { task: 13 };
    give(&mut host, Event::Act { act: Act::Go { address: address.clone() } });
    assert_eq!(host.root.pages().address(), &address);
    assert!(host.state().calls_shown());
    assert!(text(&mut host).contains("every call shown · Ctrl-t hides them"));
    assert_eq!(host.event_of(&key), Some(Event::Calls));
}

#[test]
fn left_leaves_an_empty_chat() {
    let (mut host, _) = key_chat(false);
    host.frame();
    host.report(Report::Key(Key::Char('h')));
    typed(&mut host, b"");
    assert_eq!(host.words(), b"");
    assert_eq!(host.focus.caret, 1, "the box can clear before the stored caret moves");
    left_goes_home(&mut host, "");
}

#[test]
fn left_leaves_a_chat_after_home() {
    left_goes_home(&mut key_chat(false).0, "hi");
}

pub(super) fn design_chat() -> Host {
    let mut host = reply_host_with_draft(Some(draft_note(b"# Draft".as_slice().into())));
    give(&mut host, Event::ReplyAside { turn: REPLY_TURN });
    assert!(temper_client_tui::pane_key(&host.view).is_some());
    host
}

#[test]
fn left_leaves_an_empty_design_session() {
    left_goes_home(&mut design_chat(), "");
}

#[test]
fn left_leaves_a_design_session_after_home() {
    left_goes_home(&mut design_chat(), "hi");
}

pub(super) fn ended_chat() -> Host {
    let (mut host, _) = key_chat(true);
    let shown = text(&mut host);
    assert!(shown.contains("/new starts another chat"), "{shown}");
    host
}

#[test]
fn left_leaves_an_empty_ended_chat() {
    left_goes_home(&mut ended_chat(), "");
}

#[test]
fn left_leaves_an_ended_chat_after_home() {
    left_goes_home(&mut ended_chat(), "hi");
}

#[test]
fn left_does_not_leave_a_chat_while_its_model_list_stands() {
    let (mut host, _) = key_chat(false);
    give(&mut host, Event::Command { command: Command::Model });
    assert!(text(&mut host).contains("Model. A change applies from the next turn."));
    assert_eq!(host.event_of(&Key::Left), None);
    empty(&host.report(Report::Key(Key::Left)));
    assert_eq!(host.root.pages().address(), &Address::Chat { task: CHAT });
    assert_eq!(host.event_of(&Key::Escape), Some(Event::Dismiss));
    host.report(Report::Key(Key::Escape));
    assert!(host.root.pages().listing().is_none());
}

#[test]
fn escape_pauses_a_chat_with_an_empty_box() {
    escape_pause("");
}

#[test]
fn escape_pauses_a_chat_without_clearing_its_box() {
    escape_pause("hi");
}

fn escape_pause(words: &str) {
    let (mut host, watched) = key_chat(false);
    host.frame();
    assert_eq!(host.event_of(&Key::Escape), None, "stop is not offered yet");
    empty(&host.report(Report::Key(Key::Escape)));
    let mut running = task(b"Chat", false);
    running.acts = offers(&[w::ActKind::Stop]);
    delivery(&mut host, watched, &w::DeliveryValue::Task(Box::new(running)));
    host.report(Report::Key(Key::Char('/')));
    assert_eq!(host.event_of(&Key::Escape), Some(Event::Dismiss));
    empty(&host.report(Report::Key(Key::Escape)));
    assert_eq!(host.words(), b"");
    host.frame();
    if !words.is_empty() {
        host.report(Report::Key(Key::Paste(words.as_bytes().into())));
        host.frame();
    }
    let before = host.focus.caret;
    assert_eq!(host.event_of(&Key::Escape), Some(Event::Command { command: Command::Pause }));
    let duties = host.report(Report::Key(Key::Escape));
    let duties = stored(&mut host, duties);
    let asks = sent_ask(&duties);
    assert!(matches!(&asks[..], [(_, w::Ask::Stop(stop))] if (stop.project, stop.task) == (PROJECT, CHAT)), "{asks:?}");
    assert_eq!(host.root.pages().address(), &Address::Chat { task: CHAT });
    assert_eq!(host.words(), words.as_bytes());
    assert_eq!(host.focus.caret, before);
    let mut hold = records::hold_record();
    hold.reason = w::HoldCategory::Stopped;
    hold.placed = Some(w::PlacedLine {
        number: 1,
        owner: w::HoldOwner::Party(w::HoldOwnerParty { person: 7 }),
        mode: w::HoldMode::Stop,
        scope: w::HoldScope::Subtree(w::HoldScopeSubtree { task: CHAT }),
        reason: b"Paused".as_slice().into(),
        placed_at: 0,
        revision: hold.revision,
        lifted: false,
        may_lift: true,
    });
    let mut paused = task_facts(b"Chat", false, Some(hold));
    paused.acts = offers(&[w::ActKind::Release]);
    delivery(&mut host, watched, &w::DeliveryValue::Task(Box::new(paused)));
    let frame = text(&mut host);
    assert!(frame.contains("paused · a message resumes it"), "{frame}");
    assert_eq!(host.event_of(&Key::Escape), None);
}

pub(super) fn opened(title: &[u8]) -> (Host, u64) {
    opened_task(CHAT, task(title, false))
}

fn opened_task(number: u64, task: w::Task) -> (Host, u64) {
    let (mut host, me_watch, _) = signed_host(true);
    let mut me = launchpad_me(true);
    me.retention = Duration::from_secs(1);
    let mut reader = Reader::new(&me.projects);
    let mut projects = Vec::new();
    while let Some(bytes) = skein_codec::piece::split(&mut reader).unwrap() {
        let mut project = w::MeProject::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
        if project.project == PROJECT {
            project.name = records::wire_text(b"Hello");
        }
        projects.push(project_bytes(&project));
    }
    me.projects = pieces(&projects);
    let duties = delivery(&mut host, me_watch, &w::DeliveryValue::Me(me));
    admit(&mut host, duties);
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: number } } });
    let duties = admit_watches(&mut host, duties);
    let watched = watch(&duties, &w::Subject::Task(w::SubjectTask { task: number }));
    let activity = read_exchange(&duties, "activity");
    let duties = delivery(&mut host, watched, &w::DeliveryValue::Task(Box::new(task)));
    admit(&mut host, duties);
    follow::read_activity(&mut host, activity, &[]);
    (host, watched)
}

#[test]
fn chat_and_launchpad_restore_their_own_unsent_words() {
    const WORDS: &[u8] = b"half a thought";
    let (mut host, _, _) = signed_host(true);
    let new = Event::Command { command: Command::New };
    let go = Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } };
    let duties = give(&mut host, go.clone());
    admit(&mut host, duties);
    no_box_writes(&give(&mut host, Event::Typed { value: WORDS.into() }));
    host.focus.caret = 1;
    let duties = give(&mut host, new.clone());
    no_box_writes(&duties);
    admit(&mut host, duties);
    assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
    assert_eq!(host.words(), b"");
    no_box_writes(&give(&mut host, Event::Back));
    no_box_writes(&give(&mut host, Event::Typed { value: b"draft words".as_slice().into() }));

    let duties = give(&mut host, go.clone());
    no_box_writes(&duties);
    let duties = admit(&mut host, duties);
    let watched = watch(&duties, &w::Subject::Task(w::SubjectTask { task: CHAT }));
    let duties = delivery(&mut host, watched, &w::DeliveryValue::Task(Box::new(task(b"Chat", false))));
    admit(&mut host, duties);
    assert_eq!(host.words(), WORDS);
    host.frame();
    assert_eq!(host.focus.caret, u32::try_from(WORDS.len()).unwrap());

    assert_eq!(host.event_of(&Key::Enter), Some(Event::Send));
    let duties = host.report(Report::Key(Key::Enter));
    let mut duties = admit(&mut host, duties);
    if sent_ask(&duties).is_empty() {
        let due = root::next_deadline(&host.root).expect("message retry");
        host.clocks(due, host.env.wall);
        duties.asked.extend(host.report(Report::Due).asked);
    }
    let asks = sent_ask(&duties);
    let [(_, w::Ask::Message(message))] = asks.as_slice() else { panic!("one chat message: {asks:?}") };
    assert_eq!(message.words.as_ref(), WORDS);
    assert_eq!(host.words(), b"");
    let duties = give(&mut host, new);
    no_box_writes(&duties);
    admit(&mut host, duties);
    assert_eq!(host.words(), b"");
    no_box_writes(&give(&mut host, Event::Back));
    assert_eq!(host.words(), b"draft words");
    no_box_writes(&give(&mut host, go));
    assert_eq!(host.words(), b"", "sent words do not come back");
}

fn close(host: &mut Host) -> skein_lib::Token {
    close_at(host, CHAT)
}

fn close_at(host: &mut Host, task: u64) -> skein_lib::Token {
    typed(host, b"/close");
    give(host, Event::Send);
    assert!(text(host).contains("Keep it open"));
    assert_eq!(host.event_of(&Key::Enter), Some(Event::Act { act: Act::Confirm }));
    let duties = host.report(Report::Key(Key::Enter));
    let mut duties = stored(host, duties);
    if !sent_ask(&duties).iter().any(|(_, ask)| matches!(ask, w::Ask::Compound(_))) {
        host.clocks(host.env.now.saturating_add(host.env.limits.client.domain.requests.first), host.env.wall);
        duties.asked.extend(host.report(Report::Due).asked);
    }
    let asks = sent_ask(&duties);
    let (exchange, ask) = asks.iter().find(|(_, ask)| matches!(ask, w::Ask::Compound(_))).unwrap_or_else(|| {
        panic!(
            "close sent: asks={asks:?}, confirmation={:?}, pending={:?}, link={:?}",
            host.root.pages().confirmation(),
            host.root.pages().chat().unwrap().pending,
            host.root.client().link().state
        )
    });
    let w::Ask::Compound(compound) = ask else { unreachable!() };
    assert_eq!(compound.project, PROJECT);
    assert_eq!(host.root.pages().address(), &Address::Chat { task });
    assert!(host.state().notice().is_none());
    *exchange
}

fn done(host: &mut Host, exchange: skein_lib::Token) {
    let outcome =
        w::DocumentOutcome::Compound(w::OutcomeCompound { project: PROJECT, operations: 1, first_message: 0 });
    let outcome = w::Outcome::Document(w::OutcomeDocument { value: outcome });
    reply(host, exchange, final_bytes(&w::Final::Done(w::Done { outcome })));
}

#[test]
fn a_done_close_goes_home_with_the_chats_notice_for_six_seconds() {
    for (title, notice) in [(b"Away mode".as_slice(), "Closed T12 · Away mode"), (b"", "Closed T12")] {
        let (mut host, _) = opened(title);
        let exchange = close(&mut host);
        let closing = host.state().closing().unwrap();
        assert_eq!((closing.task, closing.project), (CHAT, PROJECT));
        assert_eq!(closing.title.as_deref(), (!title.is_empty()).then_some(title));
        let focus = host.state().focus();
        done(&mut host, exchange);
        assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
        assert_eq!(host.state().focus(), focus + 1, "Went also reaches the TUI");
        assert!(host.state().closing().is_none());
        assert!(host.state().closed_chat(CHAT));
        assert_eq!(
            host.state().notice(),
            Some(&Notice::Closed { task: CHAT, title: (!title.is_empty()).then(|| title.into()) })
        );
        let printed = text(&mut host);
        assert!(printed.contains(notice), "{printed}");
        assert_eq!(printed.matches(notice).count(), 1);
        let end = host.env.now.saturating_add(temper_client_tui::limits::NOTICE);
        assert_eq!(host.notice_end, Some(end));
        host.clocks(Time::from_nanos(end.as_nanos() - 1), host.env.wall);
        host.report(Report::Due);
        assert!(host.state().notice().is_some());
        host.clocks(end, host.env.wall);
        host.report(Report::Due);
        assert!(host.state().notice().is_none());
    }
}

#[test]
fn closing_the_chat_shows_its_title_in_the_notice() {
    let (mut host, _) = opened_task(NAMED, task_with_title(NAMED, NAME, false, None));
    let exchange = close_at(&mut host, NAMED);
    done(&mut host, exchange);
    let printed = text(&mut host);
    assert!(printed.contains(NAMED_NOTICE), "{printed}");
}

#[test]
fn an_unsuccessful_close_stays_and_a_later_close_can_go_home() {
    for lost in [false, true] {
        let (mut host, _) = opened(b"Away mode");
        let exchange = close(&mut host);
        if lost {
            let duties = host.report(Report::Heard(jig_client::Event::Lost { exchange }));
            stored(&mut host, duties);
            host.clocks(host.env.now.saturating_add(Duration::from_secs(2)), host.env.wall);
            let duties = host.report(Report::Due);
            stored(&mut host, duties);
        } else {
            let answer = w::Final::Refused(w::Refused { refusal: w::Refusal::NotOffered, at: None });
            let duties = reply(&mut host, exchange, final_bytes(&answer));
            stored(&mut host, duties);
        }
        assert_eq!(host.root.pages().address(), &Address::Chat { task: CHAT });
        assert!(host.state().closing().is_none(), "answered close forgotten, lost={lost}");
        assert!(host.state().notice().is_none());
        assert!(!host.state().closed_chat(CHAT));
        if lost {
            assert_eq!(host.root.pages().confirmation().unwrap().failed, Some(jig_client::Outcome::Unknown));
        }
        let exchange = close(&mut host);
        done(&mut host, exchange);
        assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
    }
}

#[test]
fn leaving_before_the_answer_does_not_move_or_notice() {
    for new in [false, true] {
        let (mut host, _) = opened(b"Away mode");
        let exchange = close(&mut host);
        assert!(host.state().closing().is_some());
        if new {
            typed(&mut host, b"/new");
            give(&mut host, Event::Send);
        } else {
            give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: 8 } } });
        }
        let address = host.root.pages().address().clone();
        let focus = host.state().focus();
        assert!(host.state().closing().is_none());
        done(&mut host, exchange);
        assert_eq!(host.root.pages().address(), &address);
        assert_eq!(host.state().focus(), focus);
        assert!(host.state().notice().is_none());
        assert!(!host.state().closed_chat(CHAT));
    }
}

#[test]
fn cancelling_starting_over_and_an_external_end_are_not_a_confirmed_close() {
    let (mut host, _) = opened(b"Away mode");
    typed(&mut host, b"/close");
    give(&mut host, Event::Send);
    give(&mut host, Event::Act { act: Act::Cancel });
    assert_eq!(host.root.pages().address(), &Address::Chat { task: CHAT });
    assert!(host.state().closing().is_none());
    assert!(host.state().notice().is_none());
    give(&mut host, Event::Act { act: Act::StartOver });
    assert!(host.root.pages().chat().unwrap().restarting);
    let duties = give(&mut host, Event::Act { act: Act::Confirm });
    let exchange = sent_ask(&duties).iter().find(|(_, ask)| matches!(ask, w::Ask::Compound(_))).unwrap().0;
    assert!(host.state().closing().is_none());
    done(&mut host, exchange);
    assert!(host.state().notice().is_none());
    assert!(!host.state().closed_chat(CHAT));
    let (mut host, task_watch) = opened(b"Away mode");
    // A task document ending without a confirmation leaves the chat to read.
    let duties = delivery(&mut host, task_watch, &w::DeliveryValue::Task(Box::new(task(b"Away mode", true))));
    admit(&mut host, duties);
    assert_eq!(host.root.pages().address(), &Address::Chat { task: CHAT });
    assert!(host.state().closing().is_none());
    assert!(host.state().notice().is_none());
    let frame = text(&mut host);
    assert!(
        frame.contains("/new starts another chat"),
        "{frame}; phase={:?}",
        host.root.pages().chat().unwrap().task(host.root.client()).unwrap().chip.details.phase
    );
    typed(&mut host, b"More words");
    give(&mut host, Event::Send);
    assert!(text(&mut host).contains("This chat is closed. /new starts another."));
}

const NEWEST_TITLE: &[u8] = b"Newest";
const OLDER_TITLE: &[u8] = b"Older";
const FIRST_CHAT: Row = Row::Chat { task: NEWEST };
const SECOND_CHAT: Row = Row::Chat { task: OLDER };
const HALF_WRITTEN: &[u8] = b"half written";

pub(super) fn launchpad_close_host(delegates: u32) -> Host {
    let chip = chat_chip_with_delegates(NEWEST, NEWEST_TITLE, w::RunStage::Idle, Some(delegates));
    launchpad_close_host_with_first(chip)
}

fn launchpad_close_host_with_first(first: w::Chip) -> Host {
    const RAIL_PARTS: u32 = 2; // The project's Chats rail requests two row parts.
    let mut rows = Vec::new();
    let older = chat_chip_with_delegates(OLDER, OLDER_TITLE, w::RunStage::Idle, Some(0));
    for (chip, activity) in [(first, 2), (older, 1)] {
        let mut row = records::task_line_record_with_chip(chip);
        row.project = PROJECT;
        row.last_activity = activity;
        rows.push(row.encode(&w::CEILINGS).expect("chat row fits"));
    }
    let tasks = w::Tasks { live_tail: None, ended_mark: 0, rows: pieces(&rows), more: false };
    launchpad_with_rows(&tasks_with_parts(&tasks, RAIL_PARTS))
}

pub(super) fn pick_row(host: &mut Host, row: Row) {
    give(host, Event::Picked { row: Some(row) });
    host.frame();
}

fn row_close_prompt(host: &mut Host, task: u64) {
    let printed = text(host);
    assert!(printed.contains("Close this chat? It stays in Chats."), "{printed}");
    let choices: Vec<_> = host
        .tree()
        .nodes()
        .iter()
        .filter(|node| node.role == skein_ui::Role::MenuItem)
        .filter_map(|node| node.name.as_deref())
        .collect();
    assert_eq!(choices, [b"Close".as_slice(), b"Keep it open"]);
    assert_eq!(host.event_of(&Key::Enter), Some(Event::Act { act: Act::Confirm }));
    assert_eq!(host.view.picked().map(|(row, _)| row), Some(Row::Chat { task }));
    assert!(host.tree().nodes().iter().any(|node| node.styles.as_slice().contains(&temper_client_tui::look::PICKED)));
}

fn send_row_close(host: &mut Host) -> (skein_lib::Token, w::Ask) {
    let duties = host.report(Report::Key(Key::Enter));
    let mut duties = stored(host, duties);
    if sent_ask(&duties).is_empty() {
        let due = host.env.now.saturating_add(host.env.limits.client.domain.requests.first);
        host.clocks(due, host.env.wall);
        duties.asked.extend(host.report(Report::Due).asked);
    }
    let mut asks = sent_ask(&duties);
    assert_eq!(asks.len(), 1, "one close sent: {asks:?}");
    asks.pop().expect("the close")
}

fn close_from_row(host: &mut Host, row: Row) -> skein_lib::Token {
    pick_row(host, row);
    host.report(Report::Key(Key::Delete));
    host.frame();
    send_row_close(host).0
}

#[test]
fn slash_close_asks_before_closing_the_picked_chat() {
    for (words, press) in [("/cl", true), ("/close", false)] {
        let mut host = launchpad_close_host(0);
        pick_row(&mut host, FIRST_CHAT);
        key_words(&mut host, words);
        let duties = if press { host.report(Report::Key(Key::Enter)) } else { give(&mut host, Event::Send) };
        assert_eq!(sent_ask(&duties), []);
        row_close_prompt(&mut host, NEWEST);
        assert_eq!(host.words(), b"");
    }
}

#[test]
fn delete_asks_then_enter_sends_only_the_picked_close() {
    for key in [Key::Char('d'), Key::Delete, Key::Backspace] {
        close_with_key(key);
    }
}

fn close_with_key(key: Key) {
    let mut host = launchpad_close_host(0);
    typed(&mut host, HALF_WRITTEN);
    pick_row(&mut host, FIRST_CHAT);
    assert_eq!(host.event_of(&key), Some(Event::Own { command: Own::Close }));
    let duties = host.report(Report::Key(key));
    assert_eq!(sent_ask(&duties), []);
    row_close_prompt(&mut host, NEWEST);
    let (exchange, ask) = send_row_close(&mut host);
    let w::Ask::Compound(close) = ask else { panic!("expected a chat close: {ask:?}") };
    assert_eq!(close.project, PROJECT);
    let mut operations = Reader::new(&close.operations);
    let bytes = skein_codec::piece::split(&mut operations).expect("piece").expect("one operation");
    let operation = w::Operation::decode(&w::CEILINGS, &mut Reader::new(&bytes)).expect("the operation");
    assert_eq!(
        operation,
        w::Operation::Cancel(w::Cancel {
            project: PROJECT,
            task: NEWEST,
            reason: b"Chat closed".as_slice().into(),
            grace: None, // The chat template in launchpad_me.
        })
    );
    assert!(skein_codec::piece::split(&mut operations).expect("compound ends at a piece boundary").is_none());
    done(&mut host, exchange);
    assert_eq!(host.view.picked(), Some((SECOND_CHAT, true)));
    assert_eq!(host.words(), HALF_WRITTEN);
}

#[test]
fn closing_a_launchpad_row_shows_the_chats_title() {
    let chip = task_with_title(NAMED, NAME, false, None).chip;
    let mut host = launchpad_close_host_with_first(chip);
    let exchange = close_from_row(&mut host, Row::Chat { task: NAMED });
    done(&mut host, exchange);
    let printed = text(&mut host);
    assert!(printed.contains(NAMED_NOTICE), "{printed}");
}

#[test]
fn a_done_row_close_hides_it_and_picks_the_next_row() {
    for (row, next, removed, notice) in [
        (FIRST_CHAT, SECOND_CHAT, "Newest  ", "Closed T9 · Newest"),
        (SECOND_CHAT, FIRST_CHAT, "Older  ", "Closed T8 · Older"),
    ] {
        let mut host = launchpad_close_host(0);
        let exchange = close_from_row(&mut host, row);
        done(&mut host, exchange);
        let printed = text(&mut host);
        assert!(printed.contains(notice), "{printed}");
        assert!(!printed.contains(removed), "{printed}");
        assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
        assert_eq!(host.view.picked(), Some((next, true)));
        assert!(host.frame().cursor().is_none());
    }
}

#[test]
fn a_refused_row_close_keeps_its_pick_and_says_why() {
    let mut host = launchpad_close_host(0);
    let exchange = close_from_row(&mut host, FIRST_CHAT);
    let refused = w::Final::Refused(w::Refused { refusal: w::Refusal::NotOffered, at: None });
    reply(&mut host, exchange, final_bytes(&refused));
    assert_eq!(host.view.picked(), Some((FIRST_CHAT, true)));
    assert!(text(&mut host).contains("This act is not offered"));
    assert!(!host.state().closed_chat(NEWEST));
}

#[test]
fn keeping_a_row_open_sends_nothing_and_restores_focus() {
    for (keys, in_list) in [
        ([Key::Delete, Key::Escape].as_slice(), true),
        ([Key::Delete, Key::Down, Key::Enter].as_slice(), true),
        ([Key::Paste(b"/close".as_slice().into()), Key::Enter, Key::Escape].as_slice(), false),
    ] {
        let mut host = launchpad_close_host(0);
        pick_row(&mut host, SECOND_CHAT);
        for key in keys {
            let duties = host.report(Report::Key(key.clone()));
            no_box_writes(&duties);
            assert_eq!(sent_ask(&duties), []);
            host.frame();
        }
        assert!(host.root.pages().confirmation().is_none());
        assert_eq!(host.view.picked(), Some((SECOND_CHAT, in_list)));
        assert_eq!(host.frame().cursor().is_none(), in_list);
        if !in_list {
            assert_eq!(host.words(), b"");
            // Without the slash words, the box's entry keys do not use the retained pick.
            for key in [Key::Escape, Key::Control(b'g'), Key::Left] {
                assert_eq!(host.event_of(&key), Some(Event::Picked { row: Some(FIRST_CHAT) }));
            }
        }
    }
}

fn ignores_deletion(host: &mut Host, row: Row) {
    typed(host, HALF_WRITTEN);
    pick_row(host, row);
    for key in [Key::Delete, Key::Backspace] {
        assert_eq!(host.event_of(&key), None);
        empty(&host.report(Report::Key(key)));
        assert_eq!(host.view.picked(), Some((row, true)));
        assert!(host.root.pages().confirmation().is_none());
        assert!(host.state().notice().is_none());
        assert_eq!(host.words(), HALF_WRITTEN);
        assert!(host.frame().cursor().is_none());
    }
}

#[test]
fn delete_and_backspace_do_nothing_on_non_chat_rows() {
    ignores_deletion(&mut milestone_host(), Row::Goal { task: NEWEST });
    let mut need = waiting_at(false);
    let object = shared_question(&need);
    give(&mut need, Event::Tab { tab: Tab::Needs });
    ignores_deletion(&mut need, Row::Need { target: NeedTarget::Object(object) });
    let mut team = talk::roles_host();
    give(&mut team, Event::Tab { tab: Tab::Team });
    ignores_deletion(&mut team, Row::Role { project: PROJECT, task: 7 });
}

#[test]
fn only_d_notices_on_a_chat_with_work() {
    const LIVE_DELEGATE: u32 = 1;
    let mut host = launchpad_close_host(LIVE_DELEGATE);
    ignores_deletion(&mut host, FIRST_CHAT);
    empty(&host.report(Report::Key(Key::Char('d'))));
    assert_eq!(host.state().notice(), Some(&temper_client_tui::Notice::Keys));
    assert!(host.root.pages().confirmation().is_none());
    assert_eq!(host.view.picked(), Some((FIRST_CHAT, true)));
    assert_eq!(host.words(), HALF_WRITTEN);
}

#[test]
fn a_lost_row_close_keeps_its_pick_and_says_why() {
    const COLUMNS: u16 = 120; // Room for the notice beside the model.
    const PAST_RETENTION: Duration = Duration::from_secs(1001); // launchpad_me retains answers for 1000 seconds.
    let mut host = launchpad_close_host(0);
    let exchange = close_from_row(&mut host, FIRST_CHAT);
    let duties = host.report(Report::Heard(jig_client::Event::Lost { exchange }));
    stored(&mut host, duties);
    host.clocks(
        host.env.now.saturating_add(PAST_RETENTION),
        Wall::from_nanos(host.env.wall.as_nanos().saturating_add(PAST_RETENTION.as_nanos())),
    );
    let duties = host.report(Report::Due);
    stored(&mut host, duties);
    assert_eq!(host.view.picked(), Some((FIRST_CHAT, true)));
    host.report(Report::Resize(Size { columns: COLUMNS, rows: 24 }));
    let printed = text(&mut host);
    assert!(printed.contains("The engine no longer knows this request."), "{printed}\n{:?}", host.state().notice());
    assert!(!host.state().closed_chat(NEWEST));
}

#[test]
fn leaving_before_a_row_close_answer_does_not_move_or_notice() {
    let enter = Event::Act { act: Act::Go { address: Address::Chat { task: OLDER } } };
    for (leave, expected_pick) in [
        ([enter].as_slice(), None),
        ([Event::Own { command: Own::Ask }, Event::Back].as_slice(), Some((FIRST_CHAT, true))),
    ] {
        let mut host = launchpad_close_host(0);
        let exchange = close_from_row(&mut host, FIRST_CHAT);
        for event in leave {
            give(&mut host, event.clone());
        }
        let address = host.root.pages().address().clone();
        let focus = host.state().focus();
        let picked = host.view.picked();
        assert_eq!(picked, expected_pick);
        done(&mut host, exchange);
        assert!(host.state().notice().is_none());
        assert!(!host.state().closed_chat(NEWEST));
        assert_eq!(host.root.pages().address(), &address);
        assert_eq!(host.state().focus(), focus);
        assert_eq!(host.view.picked(), picked);
    }
}
