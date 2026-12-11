//! Returning to the launchpad (temper/docs/design/client/tui/pages/launchpad.md, 7)
//! and paging a conversation (temper/docs/design/client/tui/pages/chat.md, 1, Reading back).
use super::*;
use temper_client_protocol_wire::{self as wire, v1 as f};

const HOME_WORDS: &[u8] = b"home draft";
const CHAT_WORDS: &[u8] = b"chat draft";
const PROJECT: u32 = 3;
const HOME: Address = Address::Home { project: PROJECT };
const DESIGN: u64 = 7; // The session in close::design_chat.
const RENAMED: &[u8] = b"Renamed while away";
const NEED: &[u8] = b"A question to answer";

fn go(task: u64) -> Event {
    Event::Act { act: Act::Go { address: Address::Chat { task } } }
}

pub(super) fn left(host: &mut Host) -> Duties {
    host.frame();
    host.report(Report::Key(Key::Home));
    assert_eq!(host.event_of(&Key::Left), Some(Event::Back));
    host.report(Report::Key(Key::Left))
}

fn live_chats(host: &mut Host, watched: u64, tasks: &w::Tasks) {
    let duties = delivery(host, watched, &w::DeliveryValue::Tasks(tasks_with_parts(tasks, 2)));
    admit(host, duties);
}

pub(super) fn family_watch(duties: &Duties, subject: &jig_client::Watchable) -> u64 {
    maybe_family_watch(duties, subject).expect("the launchpad opened this family watch")
}

pub(super) fn maybe_family_watch(duties: &Duties, subject: &jig_client::Watchable) -> Option<u64> {
    let jig_client::Watchable::Family { record, .. } = subject else { panic!("a family watch") };
    all_openings(duties).into_iter().find_map(|open| {
        if open.subject.owner == w::Owner::Jig {
            return None;
        }
        let envelope = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).unwrap();
        (envelope.record == record.bytes).then_some(open.watch)
    })
}

pub(super) fn family(host: &mut Host, watch: u64, record: Box<[u8]>) {
    let event = w::StreamEvent::Delivery(w::Delivery {
        watch,
        document: w::Owned {
            owner: w::Owner::Family(w::Family { number: wire::FORGE }),
            version: wire::CLIENT_VERSION,
            record,
        },
        digest: [0; 32],
    });
    let duties = host.report(Report::Heard(jig_client::Event::Streamed {
        message: jig_client::Streamed::Record(stream_bytes(&event)),
    }));
    admit(host, duties);
}

pub(super) fn empty_tasks() -> w::Tasks {
    w::Tasks { live_tail: None, ended_mark: 0, rows: Box::default(), more: false }
}

pub(super) fn answered_home() -> (Host, u64, u64, Duties) {
    let (host, reads, duties) = home_except(None);
    (host, reads.chats, reads.needs, duties)
}

pub(super) struct HomeWatches {
    chats: u64,
    needs: u64,
    roles: u64,
}

impl HomeWatches {
    pub(super) fn watch(&self, part: root::pages::launchpad::Part) -> u64 {
        use root::pages::launchpad::Part;
        match part {
            Part::Chats => self.chats,
            Part::Needs => self.needs,
            Part::Team => self.roles,
        }
    }
}

pub(super) fn home_except(held: Option<root::pages::launchpad::Part>) -> (Host, HomeWatches, Duties) {
    use root::pages::launchpad::Part;
    let tasks = (held != Some(Part::Chats)).then(|| home_tasks(false));
    let (mut host, live, duties) = observe_home(tasks.as_ref(), true, held != Some(Part::Needs));
    let limits = host.env.limits.forge;
    let window = host.root.pages().inbox().unwrap().window;
    let openings = all_openings(&duties);
    let needs = openings
        .iter()
        .rev()
        .find(|open| {
            open.subject.owner == w::Owner::Jig
                && matches!(
                    w::Subject::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).unwrap(),
                    w::Subject::Inbox(inbox) if inbox.window == window && inbox.project == Some(PROJECT)
                        && inbox.parts.as_slice() == [w::PartAsk {
                            owner: w::Family { number: wire::FORGE },
                            version: wire::CLIENT_VERSION,
                            kind: wire::NEED_PART,
                        }],
                )
        })
        .expect("project needs watch")
        .watch;
    let roles = openings
        .iter()
        .find(|open| {
            open.subject.owner == w::Owner::Jig
                && matches!(
                    w::Subject::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).unwrap(),
                    w::Subject::Tasks(tasks) if tasks.query.project == Some(PROJECT) && tasks.query.label == Some(3),
                )
        })
        .expect("standing roles")
        .watch;
    if held != Some(Part::Team) {
        let arrived = delivery(&mut host, roles, &w::DeliveryValue::Tasks(empty_tasks()));
        admit(&mut host, arrived);
    }
    let settings = w::SettingsDocument {
        newest: 0,
        settings: List::uncapped(),
        held: List::uncapped(),
        pending: List::uncapped(),
    };
    let arrived = delivery(&mut host, watch(&duties, &w::Subject::Settings), &w::DeliveryValue::Settings(settings));
    admit(&mut host, arrived);
    let approvals = f::Approvals {
        rows: List::with_capacity(0),
        more: 0,
        follows: List::with_capacity(0),
        stock: List::with_capacity(0),
        role_files: List::with_capacity(0),
    };
    family(
        &mut host,
        family_watch(&duties, &root::forge::approvals::watch(&limits).unwrap()),
        wire::approvals(&approvals),
    );
    let findings = f::Findings {
        reds_owed: 0,
        project: PROJECT,
        rows: List::with_capacity(0),
        areas: List::with_capacity(0),
        triager: None,
        holder: f::Holder::Party(f::HolderParty { number: 7 }),
        cut: false,
        areas_from: None,
        roles_from: None,
    };
    family(
        &mut host,
        family_watch(&duties, &root::forge::findings::watch(PROJECT, &limits).unwrap()),
        wire::findings(&findings),
    );
    (host, HomeWatches { chats: live, needs, roles }, duties)
}

fn older(host: &mut Host) -> Duties {
    typed(host, HOME_WORDS);
    host.frame();
    host.report(Report::Key(Key::Up));
    host.frame();
    host.report(Report::Key(Key::Enter))
}

fn picked(host: &mut Host, task: u64, title: &str, words: &[u8]) {
    assert_eq!(host.view.picked(), Some((Row::Chat { task }, true)));
    assert_eq!(host.words(), words);
    let field = host.tree().find(host.view.box_node().expect("composer")).expect("box node");
    assert!(field.styles.as_slice().contains(&temper_client_tui::look::HINT));
    assert!(host.frame().cursor().is_none());
    assert!(text(host).lines().any(|line| line.starts_with(&format!(" ❯ {title}"))));
    assert_eq!(host.event_of(&Key::Enter), Some(go(task)));
    assert_eq!(host.event_of(&Key::Char('x')), None, "the list still holds the focus");
}

fn closed(message: &Message) -> Option<u64> {
    let Message::Unwatch(bytes) = message else { return None };
    Some(w::WatchClose::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap().watch)
}

pub(super) fn closes(duties: &Duties) -> Vec<u64> {
    let mut closed_watches = Vec::new();
    for request in &duties.asked {
        let Request::Exchange { message, .. } = request else { continue };
        if let Message::Batch(bytes) = message {
            closed_watches.extend(batch_members(bytes).iter().filter_map(|(_, message)| closed(message)));
        } else {
            closed_watches.extend(closed(message));
        }
    }
    closed_watches
}

fn count_watches(held: &mut std::collections::BTreeSet<u64>, duties: &Duties) {
    held.extend(all_openings(duties).iter().map(|open| open.watch));
    for watch in closes(duties) {
        held.remove(&watch);
    }
}

fn idle_chat(host: &mut Host, duties: &Duties) -> Duties {
    let watched = watch(duties, &w::Subject::Task(w::SubjectTask { task: OLDER }));
    let mut task = records::task_record();
    task.project = PROJECT;
    task.chip = chat_chip(OLDER, b"Older");
    task.waits_on = w::WaitsOn::News;
    task.delegates = Box::default();
    task.result = None;
    let arrived = delivery(host, watched, &w::DeliveryValue::Task(Box::new(task)));
    admit(host, arrived)
}

#[test]
fn ctrl_b_from_an_empty_chat_returns_to_its_row() {
    let (mut host, _, _, _) = answered_home();
    let opened = older(&mut host);
    admit(&mut host, opened);
    host.frame();
    assert_eq!(host.event_of(&Key::Control(b'b')), Some(Event::Back));
    host.report(Report::Key(Key::Control(b'b')));
    assert_eq!(host.root.pages().address(), &HOME);
    picked(&mut host, OLDER, "Older  ", HOME_WORDS);
}

#[test]
fn repeated_ctrl_b_stops_at_the_start_of_a_draft() {
    const WORDS: &[u8] = b"fix the";
    const END: u32 = 7; // ASCII columns in WORDS.
    let mut host = left_off_host();
    give(&mut host, go(NEWEST));
    typed(&mut host, WORDS);
    host.frame();
    empty(&host.report(Report::Key(Key::End)));
    for from in (0..=END).rev() {
        empty(&host.report(Report::Key(Key::Control(b'b'))));
        assert_eq!(host.root.pages().address(), &Address::Chat { task: NEWEST });
        assert_eq!(host.words(), WORDS);
        assert_eq!(host.focus.caret, from.saturating_sub(1));
    }
}

#[test]
fn back_picks_the_older_chat_and_enter_reopens_it_with_its_words() {
    let (mut host, _, _, opening) = answered_home();
    assert!(root::pages::launchpad::answered(&host.root, PROJECT));
    let leaving = older(&mut host);
    let mut leaving = admit(&mut host, leaving);
    leaving.asked.extend(idle_chat(&mut host, &leaving).asked);
    typed(&mut host, CHAT_WORDS);
    let returned = left(&mut host);
    assert_eq!(host.root.pages().address(), &HOME);
    let page = text(&mut host);
    assert!(page.contains("Chats 2") && page.contains("Tab switches"), "{page}");
    assert!(!page.contains("Reading"), "{page}");
    picked(&mut host, OLDER, "Older  ", HOME_WORDS);
    let kept: Vec<_> = all_openings(&opening).iter().map(|open| open.watch).collect();
    let mut engine_watches = std::collections::BTreeSet::from([0]); // The hello admits Me.
    count_watches(&mut engine_watches, &opening);
    let launchpad = engine_watches.clone();
    count_watches(&mut engine_watches, &leaving);
    assert_eq!(
        (launchpad.len(), engine_watches.len()),
        (14, 18),
        "launchpad without lone-delegate reads, then the idle chat's task, copy, ended delegates and project ways"
    );
    let ended = watch(
        &leaving,
        &w::Subject::Tasks(w::SubjectTasks {
            query: w::TaskQuery {
                project: Some(PROJECT),
                requester: Some(w::Requester::Task(w::RequesterTask { value: OLDER })),
                root: None,
                parent: None,
                label: None,
                phase: Some(w::PhaseClass::Ended),
                executor: None,
                tracked: None,
                order: w::QueryOrder::Ended,
                parts: List::with_capacity(0),
                work_roots: false,
            },
            window: host.env.limits.client.domain.rows,
        }),
    );
    let ways = family_watch(&leaving, &root::pages::project_ways::watch(PROJECT, &host.env.limits.forge).unwrap());
    assert!(engine_watches.contains(&ended) && engine_watches.contains(&ways));
    for duties in [&leaving, &returned] {
        assert!(closes(duties).iter().all(|watch| !kept.contains(watch)), "a kept watch closed");
    }
    assert_eq!(all_openings(&returned), []);
    count_watches(&mut engine_watches, &returned);
    assert_eq!(engine_watches, launchpad, "all four chat watches close on Back");
    host.report(Report::Key(Key::Enter));
    assert_eq!(host.root.pages().address(), &Address::Chat { task: OLDER });
    assert_eq!(host.words(), CHAT_WORDS);
    assert!(host.frame().cursor().is_some());
}

fn changed_rows() -> w::Tasks {
    let mut rows = Vec::new();
    for (task, title, activity, ended_at) in [(NEWEST, RENAMED, 2, None), (OLDER, b"Older".as_slice(), 1, Some(2))] {
        let mut row = records::task_line_record();
        row.chip = chat_chip(task, title);
        row.project = PROJECT;
        row.last_activity = activity;
        row.ended_at = ended_at;
        row.parts = List::with_capacity(0);
        let mut writer = Writer::new(row.measure(&w::CEILINGS).unwrap().try_into().unwrap());
        row.write(&w::CEILINGS, &mut writer).unwrap();
        rows.push(writer.finish());
    }
    w::Tasks { rows: pieces(&rows), ..empty_tasks() }
}

pub(super) fn project_inbox(present: bool) -> w::Inbox {
    let mut inbox = records::owner_inbox_record();
    inbox.needs = Box::default();
    inbox.updates = Box::default();
    inbox.cached_needs = u32::from(present);
    if present {
        let mut question = records::read_wire_question();
        question.words = records::wire_text(NEED);
        let entry = w::InboxEntry {
            parts: List::from_boxed(Box::new([w::RowPart::Unknown])),
            card: Some(w::Card::Question(Box::new(question))),
            projects: List::with_capacity(0),
            reply: None,
            task: records::stored_link_record(),
            project: Some(PROJECT),
            object: w::InboxObject::Question(w::InboxObjectQuestion { message: DESIGN }),
            activity: None,
            at: None,
            bound: None,
            unread: None,
            cursor: records::live_inbox_cursor_record(),
        };
        let mut writer = Writer::new(entry.measure(&w::CEILINGS).unwrap().try_into().unwrap());
        entry.write(&w::CEILINGS, &mut writer).unwrap();
        inbox.needs = pieces(&[writer.finish()]);
    }
    inbox
}

fn needs(host: &mut Host, watch: u64, present: bool) {
    let arrived = delivery(host, watch, &w::DeliveryValue::Inbox(project_inbox(present)));
    admit(host, arrived);
}

#[test]
fn return_draws_renames_closures_and_answers_notified_while_away() {
    let (mut host, chats, inbox, _) = answered_home();
    needs(&mut host, inbox, true);
    let before = text(&mut host);
    assert!(before.contains("Older  "), "{before}");
    give(&mut host, Event::Tab { tab: Tab::Needs });
    assert!(text(&mut host).contains(std::str::from_utf8(NEED).unwrap()));
    give(&mut host, Event::Tab { tab: Tab::Chats });
    let opened = older(&mut host);
    admit(&mut host, opened);
    live_chats(&mut host, chats, &changed_rows());
    needs(&mut host, inbox, false);
    let returned = left(&mut host);
    let page = text(&mut host);
    assert!(page.contains("Renamed while away  "), "{page}");
    assert!(!page.contains("Older  ") && !page.contains(std::str::from_utf8(NEED).unwrap()), "{page}");
    assert_eq!(host.view.picked(), None, "the chat's wanted row ended while away");
    give(&mut host, Event::Tab { tab: Tab::Needs });
    assert!(!text(&mut host).contains(std::str::from_utf8(NEED).unwrap()));
    assert!(host.frame().cursor().is_some());
    assert_eq!(all_openings(&returned), []);
}

#[test]
fn leaving_a_talk_restores_its_role_row_and_list_focus() {
    let mut host = talk::roles_host();
    host.frame();
    give(&mut host, Event::Tab { tab: Tab::Team });
    host.report(Report::Key(Key::Up));
    let Some((row @ Row::Role { .. }, true)) = host.view.picked() else { panic!("the role row") };
    host.report(Report::Key(Key::Enter));
    give(&mut host, Event::Leave);
    assert_eq!(host.root.pages().address(), &HOME);
    assert_eq!(host.view.tab(), Some(Tab::Team));
    assert_eq!(host.view.picked(), Some((row, true)));
    assert!(host.frame().cursor().is_none());
}

#[test]
fn back_from_new_keeps_the_box_and_ctrl_n_and_ctrl_p_go_round() {
    let (mut host, _, _, _) = answered_home();
    let duties = older(&mut host);
    admit(&mut host, duties);
    host.frame();
    host.report(Report::Key(Key::Paste(b"/new".as_slice().into())));
    host.frame();
    host.report(Report::Key(Key::Enter));
    assert_eq!(host.root.pages().address(), &HOME);
    assert_eq!(host.view.picked(), None, "/new does not want a row");
    assert!(host.frame().cursor().is_some());
    assert_eq!(host.view.tab(), None);
    left(&mut host);
    assert_eq!(host.view.picked(), None, "Left from New chat does not want a row");
    for (key, row) in [
        (Key::Control(b'n'), Some(Row::Chat { task: NEWEST })),
        (Key::Control(b'p'), None),
        (Key::Control(b'p'), Some(Row::Chat { task: OLDER })),
        (Key::Control(b'n'), None),
    ] {
        assert_eq!(host.event_of(&key), Some(Event::Picked { row }));
        host.report(Report::Key(key));
        assert_eq!(host.view.picked(), row.map(|row| (row, true)));
        assert_eq!(host.words(), HOME_WORDS);
        assert_eq!(host.frame().cursor().is_none(), row.is_some());
    }
}

#[test]
fn a_place_not_yet_started_keeps_the_box_side_pick() {
    let (mut host, _, _, _) = answered_home();
    host.frame();
    host.report(Report::Key(Key::Down));
    typed(&mut host, b"/ask");
    give(&mut host, Event::Send);
    host.frame();
    assert_eq!(host.event_of(&Key::Control(b'b')), None);
    empty(&host.report(Report::Key(Key::Control(b'b'))));
    assert_eq!(host.state().place(), Some(ComposerPlace::Ask));
    left(&mut host);
    assert_eq!(host.view.picked(), Some((Row::Chat { task: NEWEST }, false)));
    assert!(host.frame().cursor().is_some());
}

#[test]
fn switching_projects_starts_without_the_old_pick() {
    const OTHER_PROJECT: u32 = 5; // Second project in launchpad_me.
    let (mut host, live, inbox, _) = answered_home();
    host.frame();
    host.report(Report::Key(Key::Up));
    host.report(Report::Key(Key::Char('c')));
    give(&mut host, Event::Tab { tab: Tab::Status });
    assert!(host.state().closed_chats_shown());
    typed(&mut host, b"/project Project");
    let switched = give(&mut host, Event::Send);
    let switched = admit(&mut host, switched);
    assert_eq!(host.root.pages().address(), &Address::Home { project: OTHER_PROJECT });
    assert_eq!(host.view.picked(), None);
    assert_eq!(host.state().tab(), Tab::Chats);
    assert!(!host.state().closed_chats_shown());
    assert!(host.frame().cursor().is_some());
    for watch in [live, inbox] {
        assert!(closes(&switched).contains(&watch), "old project watch {watch}");
    }
}

fn design_rows() -> w::Tasks {
    let mut row = records::task_line_record();
    row.chip = reply_chip(DESIGN, b"Choices");
    row.project = PROJECT;
    row.last_activity = 1;
    row.ended_at = None;
    row.parts = List::with_capacity(0);
    let mut writer = Writer::new(row.measure(&w::CEILINGS).unwrap().try_into().unwrap());
    row.write(&w::CEILINGS, &mut writer).unwrap();
    w::Tasks { rows: pieces(&[writer.finish()]), ..empty_tasks() }
}

#[test]
fn back_picks_the_design_session_and_typing_resumes_the_launchpad_box() {
    let (mut host, watched, _) = observed_home(&empty_tasks(), true);
    let duties = give(&mut host, go(DESIGN));
    admit(&mut host, duties);
    live_chats(&mut host, watched, &design_rows());
    left(&mut host);
    assert!(text(&mut host).contains("Reading Project…"));
    assert_eq!(host.view.picked(), None);
    finish_launchpad_wait(&mut host);
    picked(&mut host, DESIGN, "Choices  ", b"");
    host.report(Report::Key(Key::Escape));
    host.frame();
    host.report(Report::Key(Key::Char('x')));
    assert_eq!(host.view.picked(), None);
    assert_eq!(host.words(), b"x");
    assert!(host.frame().cursor().is_some());
}

#[test]
fn a_key_before_the_chats_frame_keeps_focus_in_the_box() {
    let (mut host, watched, _) = observed_home(&empty_tasks(), true);
    let duties = give(&mut host, go(DESIGN));
    admit(&mut host, duties);
    left(&mut host);
    // Even a key with no event cancels the want.
    assert_eq!(host.event_of(&Key::Home), None);
    host.report(Report::Key(Key::Home));
    live_chats(&mut host, watched, &design_rows());
    finish_launchpad_wait(&mut host);
    assert!(text(&mut host).contains("Choices  "));
    assert_eq!(host.view.picked(), None);
    assert!(host.frame().cursor().is_some());
}

#[test]
fn returning_without_a_chat_row_does_not_pick_on_later_updates() {
    let (mut host, chats, _, _) = answered_home();
    live_chats(&mut host, chats, &empty_tasks());
    let duties = give(&mut host, go(OLDER));
    admit(&mut host, duties);
    left(&mut host);
    assert_eq!(host.view.picked(), None);
    assert!(host.frame().cursor().is_some());
    live_chats(&mut host, chats, &home_tasks(false));
    assert_eq!(host.view.picked(), None);
    assert!(host.frame().cursor().is_some());
}

const CHATS: u64 = 14;
const FIRST: u64 = 20;

fn many_chats() -> Host {
    let mut rows = Vec::new();
    for index in 0..CHATS {
        let title = format!("Chat {:02}", index + 1);
        let mut row = records::task_line_record_with_chip(chat_chip(FIRST + index, title.as_bytes()));
        row.project = PROJECT;
        row.last_activity = CHATS - index;
        row.ended_at = None;
        rows.push(row.encode(&w::CEILINGS).unwrap());
    }
    let tasks = tasks_with_parts(&w::Tasks { rows: pieces(&rows), ..empty_tasks() }, 2);
    launchpad_with_rows(&tasks)
}

#[test]
fn page_keys_move_by_the_seated_window_and_stop_at_either_end() {
    const VISIBLE: u64 = 6; // 18 rows, less the ten launchpad bands, the Open head (or top hint), and the bottom hint.
    let mut pages = many_chats();
    let mut aliases = many_chats();
    for host in [&mut pages, &mut aliases] {
        host.report(Report::Resize(Size { columns: 80, rows: 18 }));
        host.frame();
        host.report(Report::Key(Key::Down));
        host.frame();
    }
    for (page, alias, task) in [
        (Key::PageDown, Key::Control(b'v'), FIRST + VISIBLE),
        (Key::PageUp, Key::Alt('v'), FIRST),
        (Key::End, Key::End, FIRST + CHATS - 1),
        (Key::PageDown, Key::Control(b'v'), FIRST + CHATS - 1),
        (Key::PageUp, Key::Alt('v'), FIRST + CHATS - 1 - VISIBLE),
        (Key::Home, Key::Home, FIRST),
        (Key::PageUp, Key::Alt('v'), FIRST),
    ] {
        let row = Row::Chat { task };
        let event = pages.event_of(&page);
        assert_eq!(event, Some(Event::Picked { row: Some(row) }), "{page:?}");
        assert_eq!(aliases.event_of(&alias), event, "recording {alias:?}");
        empty(&pages.report(Report::Key(page)));
        empty(&aliases.report(Report::Key(alias)));
        let frame = pages.frame();
        assert!(frame.cursor().is_none());
        assert_eq!(aliases.frame().print(), frame.print());
        assert_eq!(pages.view.picked(), Some((row, true)));
        assert_eq!(aliases.view.picked(), pages.view.picked());
        assert_eq!(aliases.view.window_first(), pages.view.window_first());
    }
}

#[test]
fn paging_a_chat_pins_the_prompt_of_the_turn_being_read() {
    const REQUEST: &str = "What landed overnight?\nRemember the report.";
    const PROMPT: &str = "What changed about exports?";
    const FIRST: &str = "❯ What landed overnight?";
    const SECOND: &str = "❯ What changed about exports?";
    let mut host = follow::two_turn_chat(REQUEST, PROMPT);
    let end = text(&mut host);
    assert_eq!(end.lines().next(), Some(SECOND), "following the end:\n{end}");
    let end_scroll = host.focus.scroll;
    assert!(host.focus.follow);

    for (key, top, at_start) in [
        (Key::PageUp, SECOND, false),
        (Key::PageUp, FIRST, false),
        (Key::PageUp, FIRST, true),
        (Key::PageDown, FIRST, false),
        (Key::PageDown, SECOND, false),
        (Key::PageDown, SECOND, false),
    ] {
        empty(&host.report(Report::Key(key.clone())));
        let frame = text(&mut host);
        assert_eq!(frame.lines().next(), Some(top), "{key:?}:\n{frame}");
        assert_eq!(host.focus.scroll == 0, at_start, "{key:?}:\n{frame}");
        assert_eq!(frame.lines().nth(1) == Some("  Remember the report."), at_start, "{key:?}:\n{frame}");
    }
    assert_eq!(host.focus.scroll, end_scroll);
    assert!(host.focus.follow);
}

#[test]
fn a_chat_window_moves_one_row_and_is_kept_on_return() {
    const VISIBLE: u64 = 12; // 24 rows, less the ten launchpad bands, the Open head, and the bottom hint.
    let mut host = many_chats();
    host.report(Report::Resize(Size { columns: 80, rows: 24 }));
    let first = text(&mut host);
    assert!(first.lines().any(|line| line.trim() == "Open"), "{first}");
    assert!(first.contains("↓ 2 more  ·  c shows closed"), "{first}");
    assert!(first.contains("Chat 12") && !first.contains("Chat 13"), "{first}");
    host.report(Report::Key(Key::Up));
    let last = text(&mut host);
    assert!(last.contains("↑ 2 more") && last.contains("❯ Chat 14"), "{last}");
    host.report(Report::Key(Key::Escape));
    host.frame();
    host.report(Report::Key(Key::Down));
    for _ in 0..VISIBLE - 1 {
        host.report(Report::Key(Key::Down));
        host.frame();
        assert_eq!(host.view.window_first(), Some(0));
    }
    host.report(Report::Key(Key::Down));
    let scrolled = text(&mut host);
    assert!(scrolled.contains("↑ 1 more") && scrolled.contains("❯ Chat 13"), "{scrolled}");
    assert!(!scrolled.lines().any(|line| line.trim() == "Open"), "{scrolled}");
    assert!(!scrolled.contains("Chat 01"), "{scrolled}");
    assert!(scrolled.contains("↓ 1 more  ·  c shows closed"), "{scrolled}");
    assert_eq!(host.event_of(&Key::Char('c')), Some(Event::ClosedChats { shown: true }));
    host.report(Report::Key(Key::Char('c')));
    let shown = text(&mut host);
    assert!(shown.contains("↑ 1 more") && shown.contains("❯ Chat 13"), "{shown}");
    assert!(shown.contains("↓ 1 more  ·  c hides them"), "{shown}");
    let opening = host.report(Report::Key(Key::Enter));
    assert_eq!(host.root.pages().address(), &Address::Chat { task: FIRST + VISIBLE });
    admit(&mut host, opening);
    give(&mut host, Event::Act { act: Act::Go { address: HOME } });
    let returned = text(&mut host);
    assert!(returned.contains("↑ 1 more") && returned.contains("❯ Chat 13"), "{returned}");
    assert!(returned.contains("c hides them"), "{returned}");
    assert_eq!(host.view.tab(), Some(Tab::Chats));
}
