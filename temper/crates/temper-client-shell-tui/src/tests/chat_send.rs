//! Enter on the chat's box (temper/docs/design/client/tui/pages/chat.md, 1–2).
use super::*;
use temper_client_protocol_wire::v1 as f;

const PROJECT: u32 = 3;
const CHAT: u64 = NEWEST;
const GOAL: u64 = 10;
const OFFER: u32 = 1;
const TITLE: &[u8] = b"reds";
const WORDS: &[u8] = b"sounds good, go ahead";
const CHAT_MODEL: &[u8] = b"gpt-6.2-astra";
const TEMPLATE_MODEL: &[u8] = b"claude-opus-5-5";
const CHAT_SHOWN: &[u8] = b"GPT-6.2 Astra";
const TEMPLATE_SHOWN: &[u8] = b"Claude Opus 5.5";
const FINISHED: u64 = 1; // One completed turn at the end of the chat.
const MODEL_WINDOW: u32 = 8_000;
const USED: u64 = 400;
const REPEAT_ENTER: Duration = Duration::from_secs(21);
const ROOM: Size = Size { columns: 120, rows: 24 };

fn llm(model: &[u8], effort: &[u8]) -> w::LlmChoice {
    w::LlmChoice {
        account: None,
        main: w::ModelEffort { model: model.into(), effort: Some(effort.into()), speed: None },
        subagents: List::with_capacity(0),
        later: None,
    }
}

fn catalogue() -> w::Me {
    let models =
        [(1, CHAT_MODEL, CHAT_SHOWN), (2, TEMPLATE_MODEL, TEMPLATE_SHOWN)].map(|(number, name, shown)| w::MeModel {
            number,
            name: name.into(),
            shown: Some(shown.into()),
            window: MODEL_WINDOW,
            ..own::picker_model(List::with_capacity(0))
        });
    let default = w::MeDefault { template: jig_client::shapes::CHAT, choice: llm(TEMPLATE_MODEL, b"xhigh") };
    own::catalogue_me(&List::from_boxed(Box::new(models)), &List::from_boxed(Box::new([default])))
}

fn goal_need(parts: List<w::RowPart>) -> w::DeliveryValue {
    let proposer = w::Proposer::Task(w::ProposerTask { value: CHAT });
    let mut proposal = records::pending_proposal_record();
    proposal.project = PROJECT;
    proposal.key = w::ProposalKey { proposer: proposer.clone(), number: u64::from(OFFER) };
    proposal.reason = records::wire_text(b"Start the goal");
    let goal = w::TaskLink::Stored(w::TaskLinkStored { number: GOAL, status: None });
    proposal.action = w::ProposalAction::Release(w::ProposalActionRelease { task: goal, hold: None });
    let object = w::InboxObject::Proposal(w::InboxObjectProposal { proposer, number: u64::from(OFFER) });
    let entry = w::InboxEntry {
        project: Some(PROJECT),
        task: w::TaskLink::Stored(w::TaskLinkStored { number: CHAT, status: None }),
        object: object.clone(),
        card: Some(w::Card::Proposal(Box::new(proposal))),
        parts,
        projects: List::with_capacity(0),
        reply: None,
        activity: None,
        at: None,
        bound: None,
        unread: None,
        cursor: w::InboxCursor::Inbox(w::InboxCursorInbox { task: CHAT, object, at: None }),
    };
    let mut inbox = records::owner_inbox_record();
    inbox.party = 7;
    inbox.selection = None;
    inbox.needs = pieces(&[entry.encode(&w::CEILINGS).unwrap()]);
    inbox.updates = Box::default();
    inbox.cached_needs = 1;
    w::DeliveryValue::Inbox(inbox)
}

fn paused_copy() -> f::CopyAnswer {
    let mut copy = copy::copy(&[]);
    let offer = copy.offer.as_mut().expect("standing offer fixture");
    offer.number = OFFER;
    offer.title = b"Start the goal".as_slice().into();
    offer.way = Some(b"goal".as_slice().into());
    copy.state = f::CopyState::Paused;
    copy
}

fn finished_turn() -> w::DecodedActivityLine {
    use smith_transcript as s;
    let mut row = follow::reply_line(FINISHED, 1, "I can start the goal.");
    row.source.task = CHAT;
    let archived = row.decoded.as_mut().unwrap();
    archived.task = CHAT;
    let w::TurnBytes::Carried(carried) = &mut archived.turn else { panic!("the finished turn carries its usage") };
    let mut turn = s::decode_archived(&s::CEILINGS, &carried.bytes).unwrap();
    turn.model = CHAT_MODEL.into();
    turn.effort = Some(b"high".as_slice().into());
    turn.usage = s::Usage { input: Some(USED), output: None, cache_read: None, cache_write: None, reasoning: None };
    let mut writer = Writer::new(turn.measure(&s::CEILINGS).unwrap().try_into().unwrap());
    turn.write(&s::CEILINGS, &mut writer).unwrap();
    carried.bytes = writer.finish();
    row
}

fn renamed_copy() -> (Host, u64) {
    let (mut host, chats, project_needs, initial) = back::answered_home();
    host.report(Report::Resize(ROOM));
    let me = watch(&initial, &w::Subject::Me);
    let duties = delivery(&mut host, me, &w::DeliveryValue::Me(catalogue()));
    admit(&mut host, duties);
    let standing = watch(&initial, &inbox_subject(host.env.limits.client.domain.rows, None, false));
    for (inbox, parts) in
        [(standing, List::with_capacity(0)), (project_needs, List::from_boxed(Box::new([w::RowPart::Unknown])))]
    {
        let duties = delivery(&mut host, inbox, &goal_need(parts));
        admit(&mut host, duties);
    }
    host.frame();
    host.report(Report::Key(Key::Down));
    host.frame();
    host.report(Report::Key(Key::Char('r')));
    rename::replace_name(&mut host, TITLE);
    let exchange = rename::save(&mut host, CHAT, TITLE);
    let duties = rename::amended(&mut host, exchange, CHAT);
    admit(&mut host, duties);
    let duties = host.report(Report::Heard(jig_client::Event::Done { exchange }));
    admit(&mut host, duties);
    let duties = delivery(&mut host, chats, &w::DeliveryValue::Tasks(rename::row_tasks(TITLE, false)));
    admit(&mut host, duties);
    host.frame();
    let opened = host.report(Report::Key(Key::Enter));
    let opened = admit_watches(&mut host, opened);
    let task_watch = watch(&opened, &w::Subject::Task(w::SubjectTask { task: CHAT }));
    let copy_watch = copy::copy_watch(&opened, CHAT);
    let activity = read_exchange(&opened, "activity");
    let duties = follow::history_page(&mut host, activity, &[finished_turn()], None);
    admit(&mut host, duties);
    if activity.member.is_some() {
        let duties = host.report(Report::Heard(jig_client::Event::Done { exchange: activity.exchange }));
        admit(&mut host, duties);
    }
    let duties = copy::copy_delivery(&mut host, copy_watch, &paused_copy());
    // Admission of the attend request must not be mistaken for this Enter's save.
    let duties = stored(&mut host, duties);
    for (exchange, _, request) in copy_start::forge_writes(&duties) {
        if matches!(request, f::Request::Attend(_)) {
            let duties = copy_start::answer(&mut host, exchange, f::Outcome::Attended);
            admit(&mut host, duties);
            let duties = host.report(Report::Heard(jig_client::Event::Done { exchange }));
            admit(&mut host, duties);
        }
    }
    (host, task_watch)
}

fn task(acts: &[w::ActKind]) -> w::Task {
    let mut task = close::task_with_title(CHAT, TITLE, false, None);
    task.activity = FINISHED;
    task.llm = Some(llm(CHAT_MODEL, b"high"));
    task.acts = close::offers(acts);
    task
}

fn key(host: &mut Host, key: Key) -> Duties {
    host.frame();
    host.report(Report::Key(key))
}

#[track_caller]
fn one_message(host: &mut Host, duties: Duties, chat: u64, words: &[u8]) -> skein_lib::Token {
    let saves: Vec<_> = duties
        .asked
        .iter()
        .filter_map(|request| if let Request::Save { records } = request { Some(records.as_slice()) } else { None })
        .flatten()
        .collect();
    let [save] = saves.as_slice() else { panic!("keep one message before putting it on the link") };
    let kept = w::Kept::decode(&w::CEILINGS, &mut Reader::new(&save.bytes)).unwrap();
    let entry = w::TableEntry::decode(&w::CEILINGS, &mut Reader::new(&kept.record)).unwrap();
    assert_eq!(entry.owner, w::Owner::Jig);
    let kept = w::Ask::decode(&w::CEILINGS, &mut Reader::new(&entry.request)).unwrap();
    let w::Ask::Message(kept) = kept else { panic!("kept a message, not {kept:?}") };
    assert_eq!((kept.project, kept.task, kept.words.as_ref()), (PROJECT, chat, words));
    let duties = stored(host, duties);
    let asks = sent_ask(&duties);
    let [(exchange, w::Ask::Message(message))] = asks.as_slice() else { panic!("one message: {asks:?}") };
    assert_eq!((message.project, message.task, message.words.as_ref()), (PROJECT, chat, words));
    assert_eq!(host.words(), b"");
    *exchange
}

#[track_caller]
fn blocked(host: &mut Host, notice: &str) {
    host.frame();
    let before = host.words().to_vec();
    let caret = host.focus.caret;
    let duties = host.report(Report::Key(Key::Enter));
    no_box_writes(&duties);
    assert_eq!(sent_ask(&duties), []);
    assert_eq!(copy_start::forge_writes(&duties), []);
    assert_eq!(host.words(), before);
    let frame = text(host);
    assert_eq!(host.focus.caret, caret);
    assert!(frame.lines().last().unwrap().contains(notice), "{frame}");
}

#[test]
fn a_copy_waits_for_its_task_then_sends_once() {
    let (mut host, watched) = renamed_copy();
    draft(&mut host, WORDS);
    let before = text(&mut host);
    let rule = format!("T{CHAT} · 400 tokens (window unknown)");
    assert!(before.contains(&rule) && !before.contains("Claude Opus 5.5"), "{before}");
    blocked(&mut host, "Sending once this chat is read.");
    host.clocks(
        host.env.now.saturating_add(REPEAT_ENTER),
        Wall::from_nanos(host.env.wall.as_nanos().saturating_add(REPEAT_ENTER.as_nanos())),
    );
    blocked(&mut host, "Sending once this chat is read.");
    let arrived = tell_task(&mut host, watched, task(&[w::ActKind::Message]));
    one_message(&mut host, arrived, CHAT, WORDS);
    let after = host.report(Report::Due);
    no_box_writes(&after);
    assert_eq!(sent_ask(&after), []);
}

#[test]
fn a_renamed_copy_with_a_standing_goal_sends() {
    let (mut host, watched) = renamed_copy();
    let duties = tell_task(&mut host, watched, task(&[w::ActKind::Message]));
    admit(&mut host, duties);
    typed(&mut host, WORDS);
    let before = text(&mut host);
    let quiet = before.lines().last().unwrap();
    assert!(quiet.contains("GPT-6.2 Astra · high") && !quiet.contains("Claude Opus"), "{before}");
    assert!(quiet.contains("1 needs you"), "{before}");
    assert!(
        before.lines().any(|line| line.contains(" reds · 400 tokens (window unknown) ") && line.contains('─')),
        "{before}"
    );
    let duties = key(&mut host, Key::Enter);
    one_message(&mut host, duties, CHAT, WORDS);
}

fn open_chat(host: &mut Host, task: u64) -> u64 {
    let duties = give(host, Event::Act { act: Act::Go { address: Address::Chat { task } } });
    let duties = admit(host, duties);
    watch(&duties, &w::Subject::Task(w::SubjectTask { task }))
}

fn tell_task(host: &mut Host, watched: u64, task: w::Task) -> Duties {
    delivery(host, watched, &w::DeliveryValue::Task(Box::new(task)))
}

fn draft(host: &mut Host, words: &[u8]) {
    key(host, Key::Paste(words.into()));
    key(host, Key::Left);
}

#[test]
fn a_second_draft_waits_for_the_first_message() {
    const FIRST: &[u8] = b"First message";
    const FIRST_NUMBER: u64 = 1;
    let mut host = copy::composing_copy_host();
    draft(&mut host, FIRST);
    let sent = key(&mut host, Key::Enter);
    let exchange = one_message(&mut host, sent, copy::CHAT, FIRST);
    draft(&mut host, WORDS);
    blocked(&mut host, "Sending once the last message is sent.");
    let value = w::DocumentOutcome::Said(w::OutcomeSaid { task: copy::CHAT, message: FIRST_NUMBER });
    let outcome = w::Outcome::Document(w::OutcomeDocument { value });
    let arrived = reply(&mut host, exchange, final_bytes(&w::Final::Done(w::Done { outcome })));
    one_message(&mut host, arrived, copy::CHAT, WORDS);
}

fn file_piece(host: &mut Host) -> skein_lib::Token {
    let start = key(host, Key::Enter);
    let start = files::start(&stored(host, start));
    let arrived = files::file_sent(host, start, 0, false);
    let writes = copy_start::forge_writes(&stored(host, arrived));
    let [(exchange, _, f::Request::FilePiece(_))] = writes.as_slice() else { panic!("one file piece") };
    *exchange
}

#[test]
fn a_draft_waits_until_its_files_are_sent() {
    let mut host = files::attached();
    let piece = file_piece(&mut host);
    draft(&mut host, WORDS);
    blocked(&mut host, "Sending once the files are sent.");
    let arrived = files::file_sent(&mut host, piece, files::SIZE, true);
    one_message(&mut host, arrived, copy::CHAT, WORDS);
}

#[test]
fn a_chat_refuses_when_its_task_read_is_refused() {
    let (mut host, _, _) = signed_host(true);
    let watched = open_chat(&mut host, CHAT);
    let ended = w::StreamEvent::Ended(w::WatchEnded { watch: watched, why: w::WatchEnd::NotAllowed });
    host.report(Report::Heard(jig_client::Event::Streamed {
        message: jig_client::Streamed::Record(stream_bytes(&ended)),
    }));
    draft(&mut host, WORDS);
    blocked(&mut host, "Not sent: this chat couldn't be read.");
}

#[test]
fn a_chat_without_the_message_act_keeps_the_draft() {
    let (mut host, _, _) = signed_host(true);
    let watched = open_chat(&mut host, CHAT);
    let arrived = tell_task(&mut host, watched, task(&[]));
    admit(&mut host, arrived);
    draft(&mut host, WORDS);
    blocked(&mut host, "Not sent: this chat doesn't take messages now.");
}

#[test]
fn a_chat_that_stops_taking_files_keeps_the_draft() {
    let (mut host, watched) = files::attached_with_task();
    // The task stops taking files at its closing phase, even if Message stands.
    let mut closed = close::task_with_title(copy::CHAT, TITLE, true, None);
    closed.acts = close::offers(&[w::ActKind::Message]);
    let arrived = tell_task(&mut host, watched, closed);
    admit(&mut host, arrived);
    draft(&mut host, WORDS);
    blocked(&mut host, "Not sent: this chat doesn't take files.");
}

#[test]
fn a_chat_uses_its_task_project_without_a_selection() {
    let (mut host, _, _) = signed_host(false);
    let watched = open_chat(&mut host, CHAT);
    let arrived = tell_task(&mut host, watched, task(&[w::ActKind::Message]));
    admit(&mut host, arrived);
    assert_eq!(host.root.pages().project(), None);
    draft(&mut host, WORDS);
    let sent = key(&mut host, Key::Enter);
    one_message(&mut host, sent, CHAT, WORDS);
}

#[test]
fn a_reply_the_card_will_not_take_stays_in_the_box() {
    let mut host = waiting_host();
    draft(&mut host, b"   ");
    blocked(&mut host, "Not sent: this question doesn't take that reply.");
}

#[test]
fn editing_cancels_the_wait_for_a_task() {
    let (mut host, _, _) = signed_host(true);
    let watched = open_chat(&mut host, CHAT);
    draft(&mut host, WORDS);
    key(&mut host, Key::Enter);
    key(&mut host, Key::End);
    key(&mut host, Key::Char('!'));
    let arrived = tell_task(&mut host, watched, task(&[w::ActKind::Message]));
    no_box_writes(&arrived);
    assert_eq!(sent_ask(&arrived), []);
    assert_eq!(host.words(), b"sounds good, go ahead!");
}

#[test]
fn a_refused_upload_does_not_send_the_waiting_draft() {
    const WHY: &str = "The engine couldn't keep that file.";
    let mut host = files::attached();
    let piece = file_piece(&mut host);
    draft(&mut host, WORDS);
    key(&mut host, Key::Enter);
    let outcome = f::Outcome::FileRefused(f::FileRefused { words: WHY.as_bytes().into() });
    let arrived = copy_start::answer(&mut host, piece, outcome);
    let arrived = stored(&mut host, arrived);
    assert_eq!(sent_ask(&arrived), []);
    assert_eq!(copy_start::forge_writes(&arrived), []);
    assert_eq!(host.words(), WORDS);
    let frame = text(&mut host);
    assert!(frame.contains("a.txt · 5 bytes"), "the refused file is still attached: {frame}");
    let composer = frame.lines().position(|line| line.ends_with(str::from_utf8(WORDS).unwrap())).unwrap();
    let refusal = frame.lines().position(|line| line.contains(&format!("Not sent: a.txt — {WHY}"))).unwrap();
    assert!(refusal > composer, "{frame}");
    assert_eq!(host.state().notice(), None);
}

#[test]
fn leaving_drops_the_wait_but_keeps_the_draft() {
    let (mut host, _, _) = signed_host(true);
    open_chat(&mut host, CHAT);
    draft(&mut host, WORDS);
    key(&mut host, Key::Enter);
    key(&mut host, Key::Home);
    let left = key(&mut host, Key::Left);
    admit(&mut host, left);
    let watched = open_chat(&mut host, CHAT);
    let arrived = tell_task(&mut host, watched, task(&[w::ActKind::Message]));
    no_box_writes(&arrived);
    assert_eq!(sent_ask(&arrived), []);
    assert_eq!(host.words(), WORDS);
}
