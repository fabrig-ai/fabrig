//! Attending and closing a chat in its own copy (client/tui/pages/copy.md, 8 and 9).
use super::*;
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as f, Record as ForgeRecord},
};

const WORK: [(u64, &[u8]); 2] = [(16, b"Retry a short io_uring read once"), (17, b"Read barriers")];
const HEAD: &str = "Close this chat? Its work goes on, and what it asks comes to you.";

fn held(work: bool) -> f::CopyAnswer {
    let mut started = List::with_capacity(2);
    if work {
        for (number, title) in WORK {
            started
                .push(f::CopyStarted {
                    offer: u32::try_from(number).unwrap(),
                    way: b"exit".as_slice().into(),
                    task: number,
                    state: b"in review".as_slice().into(),
                    milestone: (number == 17).then_some(f::CopyWorkMilestone { goals: 3, landed: 0 }),
                    reds: List::with_capacity(0),
                    questions: List::with_capacity(0),
                    answered: 0,
                    cut: false,
                    title: title.into(),
                })
                .unwrap();
        }
    }
    f::CopyAnswer {
        branch: b"temper/9/chat".as_slice().into(),
        head: [0; 32],
        base: [0; 32],
        saved: None,
        conflicts: List::with_capacity(0),
        offer: None,
        change: None,
        asks: List::with_capacity(0),
        state: f::CopyState::Pairing,
        exits: List::with_capacity(0),
        offers: List::with_capacity(0),
        started,
        attended: false,
        repair_holding: None,
        sent_files: skein_lib::List::with_capacity(0),
        handed_files: skein_lib::List::with_capacity(0),
    }
}

fn opened_copy(work: bool) -> (Host, u64) {
    let (mut host, _, _) = signed_host(true);
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } });
    let duties = admit(&mut host, duties);
    assert_eq!(attends(&duties), []);
    let task_watch = watch(&duties, &w::Subject::Task(w::SubjectTask { task: CHAT }));
    let copy_watch = all_openings(&duties)
        .into_iter()
        .find_map(|open| {
            if open.subject.owner != w::Owner::Family(w::Family { number: wire::FORGE }) {
                return None;
            }
            let envelope = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).unwrap();
            let wanted = f::Watch::Copy(f::CopySubject { task: CHAT });
            (wire::decode_watching(&envelope.record, &f::CEILINGS).unwrap().watch == wanted).then_some(open.watch)
        })
        .expect("copy watch");
    let mut task = task(b"Away mode", false);
    if work {
        let delegates = WORK.map(|(number, title)| {
            let delegate = w::LiveDelegate { chip: chat_chip(number, title), takeover_budget: 1 };
            let mut writer = Writer::new(usize::try_from(delegate.measure(&w::CEILINGS).unwrap()).unwrap());
            delegate.write(&w::CEILINGS, &mut writer).unwrap();
            writer.finish()
        });
        task.delegates = pieces(&delegates);
    }
    let duties = delivery(&mut host, task_watch, &w::DeliveryValue::Task(Box::new(task)));
    assert_eq!(attends(&admit(&mut host, duties)), [], "the copy watch is still unanswered");
    (host, copy_watch)
}

fn supply_copy(host: &mut Host, watch: u64, copy: Option<f::CopyAnswer>) -> Duties {
    let bytes = copy.map_or_else(Box::default, |copy| copy.encode(&f::CEILINGS).unwrap());
    let event = w::StreamEvent::Delivery(w::Delivery { watch, document: goal::family(bytes), digest: [0; 32] });
    let duties = host.report(Report::Heard(jig_client::Event::Streamed {
        message: jig_client::Streamed::Record(stream_bytes(&event)),
    }));
    admit(host, duties)
}

fn attends(duties: &Duties) -> Vec<(skein_lib::Token, f::Attend)> {
    duties
        .asked
        .iter()
        .filter_map(|request| {
            let Request::Exchange { exchange, message: Message::Request(bytes), .. } = request else { return None };
            let keyed = w::Keyed::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap();
            if keyed.owner != w::Owner::Family(w::Family { number: wire::FORGE }) {
                return None;
            }
            let envelope = w::FamilyRequest::decode(&w::CEILINGS, &mut Reader::new(&keyed.request)).unwrap();
            let f::Request::Attend(attend) = wire::decode_requesting(&envelope.record, &f::CEILINGS).unwrap().request
            else {
                return None;
            };
            assert_eq!(envelope.scope, w::Scope::Own);
            assert_eq!(keyed.version, wire::CLIENT_VERSION);
            Some((*exchange, attend))
        })
        .collect()
}

#[track_caller]
fn one_attend(host: &mut Host, duties: &Duties, leave: bool) {
    let requests = attends(duties);
    let [(exchange, attend)] = requests.as_slice() else { panic!("one Attend with leave={leave}: {requests:?}") };
    assert_eq!(*attend, f::Attend { chat: CHAT, leave });
    let duties = copy_start::answer(host, *exchange, f::Outcome::Attended);
    stored(host, duties);
}

#[test]
fn a_copy_renews_until_left_for_the_launchpad() {
    for key in [Key::Left, Key::Enter] {
        let (mut host, watch) = opened_copy(false);
        let duties = supply_copy(&mut host, watch, Some(held(false)));
        one_attend(&mut host, &duties, false);
        let deadline = host.env.now.saturating_add(Duration::from_secs(30));
        assert_eq!(host.deadline(), skein_lib::earliest(root::next_deadline(&host.root), Some(deadline)));
        let early = Time::from_nanos(deadline.as_nanos() - 1);
        host.clocks(early, host.env.wall);
        assert_eq!(attends(&host.report(Report::Due)), []);
        host.clocks(deadline, host.env.wall);
        assert_eq!(attends(&host.report(Report::Resize(Size { columns: 120, rows: 24 }))), []);
        let duties = host.report(Report::Due);
        let duties = stored(&mut host, duties);
        one_attend(&mut host, &duties, false);
        assert_eq!(attends(&host.report(Report::Due)), [], "one renewal at this deadline");
        if key == Key::Enter {
            key_words(&mut host, "/new");
        }
        host.frame();
        let duties = host.report(Report::Key(key.clone()));
        let duties = stored(&mut host, duties);
        one_attend(&mut host, &duties, true);
        assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
        host.clocks(deadline.saturating_add(Duration::from_secs(30)), host.env.wall);
        assert_eq!(attends(&host.report(Report::Due)), []);
    }
}

#[test]
fn an_immediate_quit_stops_renewing_but_cannot_send_a_leave() {
    let (mut host, watch) = opened_copy(false);
    let duties = supply_copy(&mut host, watch, Some(held(false)));
    one_attend(&mut host, &duties, false);
    key_words(&mut host, "/quit");
    host.frame();
    let duties = host.report(Report::Key(Key::Enter));
    assert!(duties.close);
    assert_eq!(attends(&duties), [], "immediate native close cannot drain a new request");
    assert!(host.attending.is_none());
    assert_eq!(host.deadline(), None);
    host.clocks(host.env.now.saturating_add(Duration::from_secs(30)), host.env.wall);
    assert_eq!(attends(&host.report(Report::Due)), []);
}

#[test]
fn a_front_stop_leaves_while_its_link_is_still_open() {
    let (mut host, watch) = opened_copy(false);
    host.tell(temper_client_tui::Told::Front {
        set_up: false,
        box_log: Box::default(),
        site: b"fabrig.ai".as_slice().into(),
    });
    host.report(Report::Stage(temper_client_tui::BoxStage::Running));
    let duties = supply_copy(&mut host, watch, Some(held(false)));
    one_attend(&mut host, &duties, false);
    let duties = host.report(Report::Key(Key::Control(b'c')));
    assert_eq!(duties.stop, Some(crate::host::Stop::First));
    assert!(!duties.close);
    let duties = stored(&mut host, duties);
    one_attend(&mut host, &duties, true);
    host.clocks(host.env.now.saturating_add(Duration::from_secs(30)), host.env.wall);
    assert_eq!(attends(&host.report(Report::Due)), []);
}

fn close_list(host: &mut Host) -> Duties {
    key_words(host, "/close");
    host.frame();
    host.report(Report::Key(Key::Enter))
}

#[test]
fn copy_close_lists_what_moves_and_keep_does_not_close() {
    let (mut host, watch) = opened_copy(true);
    let duties = supply_copy(&mut host, watch, Some(held(true)));
    one_attend(&mut host, &duties, false);
    assert_eq!(sent_ask(&close_list(&mut host)), []);
    let frame = text(&mut host);
    let rows = [
        HEAD,
        "  Retry a short io_uring read once · in review",
        "  Read barriers · a milestone · 0 of 3 goals in",
        "❯ 1. Close it",
        "  2. Keep it open",
    ];
    assert!(
        frame.lines().map(str::trim_end).collect::<Vec<_>>().windows(rows.len()).any(|lines| lines == rows),
        "{frame}"
    );

    host.clocks(host.env.now.saturating_add(Duration::from_secs(30)), host.env.wall);
    let duties = host.report(Report::Due);
    let duties = stored(&mut host, duties);
    one_attend(&mut host, &duties, false);
    assert!(text(&mut host).contains(HEAD), "renewal does not dismiss the confirmation");
    host.report(Report::Key(Key::Down));
    assert_eq!(sent_ask(&host.report(Report::Key(Key::Enter))), []);
    assert_eq!(host.root.pages().address(), &Address::Chat { task: CHAT });
    assert!(!text(&mut host).contains(HEAD));

    close_list(&mut host);
    host.frame();
    let duties = host.report(Report::Key(Key::Enter));
    let asks = sent_ask(&stored(&mut host, duties));
    let [(exchange, w::Ask::Compound(compound))] = asks.as_slice() else { panic!("one compound close: {asks:?}") };
    assert_eq!(compound.project, PROJECT);
    let mut reader = Reader::new(&compound.operations);
    let mut moves = Vec::new();
    let mut cancels = Vec::new();
    while let Some(bytes) = skein_codec::piece::split(&mut reader).unwrap() {
        match w::Operation::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap() {
            w::Operation::MoveTask(operation) => moves.push(operation.task),
            w::Operation::Cancel(cancel) => cancels.push(cancel.task),
            other @ (w::Operation::Message(_)
            | w::Operation::Amend(_)
            | w::Operation::Release(_)
            | w::Operation::Stop(_)) => panic!("move or cancel: {other:?}"),
        }
    }
    assert_eq!(moves, [16, 17]);
    assert_eq!(cancels, [CHAT]);
    done(&mut host, *exchange);
    assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
    assert!(text(&mut host).contains("Closed T12 · Away mode"));
}

#[test]
fn close_is_unchanged_without_copy_work() {
    let (mut host, watch) = opened_copy(false);
    let duties = supply_copy(&mut host, watch, Some(held(false)));
    one_attend(&mut host, &duties, false);
    close_list(&mut host);
    let frame = text(&mut host);
    assert!(frame.contains("Close this chat? It stays in Chats."), "{frame}");
    assert!(!frame.contains(HEAD));

    let (mut host, watch) = opened_copy(true);
    assert_eq!(attends(&supply_copy(&mut host, watch, None)), []);
    host.clocks(host.env.now.saturating_add(Duration::from_secs(30)), host.env.wall);
    assert_eq!(attends(&host.report(Report::Due)), []);
    close_list(&mut host);
    let frame = text(&mut host);
    assert!(!frame.contains("Close this chat?"), "{frame}");
    assert!(!temper_client_tui::offered(&host.root, host.view.words()).contains(&Command::Close));
}
