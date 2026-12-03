//! A chat with a draft and optional goal history (client/tui/pages/design-session.md, 1).
use super::*;
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as f};

pub(super) fn host(linked: bool) -> Host {
    let mut host = super::host();
    let first = start(&mut host, Some(Secret::new(Box::new([7; 40]))));
    let hello = hello_for_me(&host, me());
    let mut duties =
        host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(hello) }));
    duties.asked.extend(first.asked);
    settle(&mut host, duties, linked);
    duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: 9 } } });
    settle(&mut host, duties, linked);
    for _ in 0..host.env.limits.client.domain.watches {
        let chat = host.root.pages().chat().unwrap();
        if chat.draft.is_some()
            && matches!(root::pages::home::repository(&host.root, 3), root::pages::home::Repository::In { .. })
            && (!linked || chat.goal_from(&host.root).is_some())
        {
            break;
        }
        let due = root::next_deadline(&host.root).expect("fixture reads retry");
        host.clocks(due, Wall::EPOCH);
        let duties = host.report(Report::Due);
        settle(&mut host, duties, linked);
    }
    assert!(host.root.pages().chat().unwrap().draft.is_some());
    assert_eq!(host.root.pages().chat().unwrap().goal_from(&host.root), linked.then_some((25, 1)));
    host
}

fn settle(host: &mut Host, duties: Duties, linked: bool) {
    let mut pending = std::collections::VecDeque::from(duties.asked);
    while let Some(request) = pending.pop_front() {
        if let Request::Exchange { exchange, message: Message::Batch(bytes), .. } = &request {
            for (member, message) in batch_members(bytes) {
                one(host, ReplySlot { exchange: *exchange, member: Some(member) }, &message, &mut pending, linked);
            }
            pending.extend(host.report(Report::Heard(jig_client::Event::Done { exchange: *exchange })).asked);
        } else if let Request::Exchange { exchange, message, .. } = &request {
            one(host, ReplySlot { exchange: *exchange, member: None }, message, &mut pending, linked);
        } else {
            for report in background_reply(&request) {
                pending.extend(host.report(report).asked);
            }
        }
    }
}
fn clone_message(message: &Message) -> Message {
    match message {
        Message::Read(bytes) => Message::Read(bytes.clone()),
        Message::Watch(bytes) => Message::Watch(bytes.clone()),
        Message::Unwatch(bytes) => Message::Unwatch(bytes.clone()),
        other @ (Message::Batch(_)
        | Message::LinkAsk(_)
        | Message::Authorize(_)
        | Message::ApprovalAsk(_)
        | Message::ApprovalRead(_)
        | Message::ApprovalDecide(_)
        | Message::SignInApproval(_)
        | Message::Request(_)
        | Message::StreamGone(_)
        | Message::SignInLink(_)
        | Message::SignInService
        | Message::SignOut) => panic!("fixture message {other:?}"),
    }
}
fn one(
    host: &mut Host,
    slot: ReplySlot,
    message: &Message,
    pending: &mut std::collections::VecDeque<Request>,
    linked: bool,
) {
    if let Message::Read(bytes) = message {
        let owned = w::Owned::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap();
        if owned.owner == w::Owner::Jig {
            let read = w::Read::decode(&w::CEILINGS, &mut Reader::new(owned.record.as_ref())).unwrap();
            if let w::Read::Notes(notes) = read {
                pending.extend(read_reply(host, slot, &document(notes.scope.clone())).asked);
                return;
            }
        } else {
            let envelope = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(owned.record.as_ref())).unwrap();
            if let f::Read::Setting(setting) =
                &wire::decode_reading(envelope.record.as_ref(), &f::CEILINGS).unwrap().read
                && setting.kind == 7
            {
                let value = f::ProjectWays { drafts: true, goals: true, changes: false, way: 4 };
                let mut writer = Writer::new(
                    usize::try_from(
                        value.measure(&temper_client_protocol_wire::v1::CEILINGS).expect("within ceilings"),
                    )
                    .unwrap(),
                );
                value.write(&temper_client_protocol_wire::v1::CEILINGS, &mut writer).unwrap();
                let record = wire::setting_answer(&f::SettingAnswer {
                    areas_from: None,
                    combine_from: None,
                    files: skein_lib::List::with_capacity(0),
                    revision: None,
                    value: Some(writer.finish()),
                });
                let answer = w::ReadAnswer::Value(family(record));
                let mut writer = Writer::new(
                    usize::try_from(answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                        .unwrap(),
                );
                answer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
                pending.extend(reply_slot(host, slot, writer.finish()).asked);
                return;
            }
        }
    }
    let single = Request::Exchange { exchange: slot.exchange, credential: None, message: clone_message(message) };
    if let Some(Report::Heard(jig_client::Event::Reply { message, .. })) = background_single(&single) {
        pending.extend(host.report(slot.report(message)).asked);
    }
    if let Message::Watch(bytes) = message {
        let open = w::Open::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap();
        if open.subject.owner == w::Owner::Jig {
            let subject = w::Subject::decode(&w::CEILINGS, &mut Reader::new(open.subject.record.as_ref())).unwrap();
            if subject == w::Subject::Me {
                pending.extend(delivery(host, open.watch, &w::DeliveryValue::Me(me())).asked);
            } else if let w::Subject::Task(task) = subject
                && task.task == 9
            {
                let mut task = records::task_record();
                task.project = 3;
                task.chip = reply_chip(9, b"Plan");
                task.activity = 0;
                task.result = None;
                task.delegates = Box::default();
                pending.extend(delivery(host, open.watch, &w::DeliveryValue::Task(Box::new(task))).asked);
            }
        } else {
            let envelope =
                w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(open.subject.record.as_ref())).unwrap();
            let watch = wire::decode_watching(envelope.record.as_ref(), &f::CEILINGS).unwrap();

            let bytes = if watch.watch == f::Watch::Forges {
                Some(forges(f::Mode::Owned))
            } else if watch.watch == f::Watch::Dismissed {
                Some(dismissed(linked))
            } else {
                None
            };
            if let Some(bytes) = bytes {
                let event = w::StreamEvent::Delivery(w::Delivery {
                    watch: open.watch,
                    document: family(bytes),
                    digest: [0; 32],
                });
                pending.extend(
                    host.report(Report::Heard(jig_client::Event::Streamed {
                        message: jig_client::Streamed::Record(stream_bytes(&event)),
                    }))
                    .asked,
                );
            }
        }
    }
}

pub(super) fn family(record: Box<[u8]>) -> w::Owned {
    w::Owned { owner: w::Owner::Family(w::Family { number: wire::FORGE }), version: wire::CLIENT_VERSION, record }
}
fn me() -> w::Me {
    let mut me = launchpad_me(true);
    let mut reader = Reader::new(&me.projects);
    let project = skein_codec::piece::split(&mut reader).unwrap().unwrap();
    let mut project = w::MeProject::decode(&w::CEILINGS, &mut Reader::new(&project)).unwrap();
    let mut reader = Reader::new(&project.templates);
    let template = skein_codec::piece::split(&mut reader).unwrap().unwrap();
    let template = w::Template::decode(&w::CEILINGS, &mut Reader::new(&template)).unwrap();
    let mut templates = vec![];
    for (number, name, shown) in
        [(2, b"goal".as_slice(), b"goal".as_slice()), (4, b"draft-goal".as_slice(), b"goal landed whole".as_slice())]
    {
        let mut way = template.clone();
        way.number = number;
        way.name = Some(name.into());
        way.shown = records::wire_text(shown);
        way.tracked = Some(10);
        let mut writer = Writer::new(
            usize::try_from(way.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        way.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
        templates.push(writer.finish());
    }
    project.templates = [project.templates.as_ref(), pieces(&templates).as_ref()].concat().into();
    me.projects = pieces(&[project_bytes(&project)]);
    me
}
fn document(scope: w::NoteScope) -> w::ReadValue {
    let note = w::Note {
        number: 1,
        revision: w::Revision { value: 1 },
        scope,
        description: records::wire_text(b"Plan"),
        body: records::wire_text(b"# Plan\n\nWords\n"),
        writer: w::NoteAuthor::Party(w::NoteAuthorParty { party: 7 }),
        tasks: List::with_capacity(0),
        changed: None,
        acts: Box::default(),
        cut: false,
    };
    let mut writer = Writer::new(
        usize::try_from(note.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    note.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    w::ReadValue::Notes(w::NotePage { rows: pieces(&[writer.finish()]), before: None, after: None, cut: false })
}
pub(super) fn forges(mode: f::Mode) -> Box<[u8]> {
    let row = f::ForgeRow {
        catching_up: None,
        number: 2,
        host: b"git.example".as_slice().into(),
        kind: f::Kind::Forgejo,
        mode,
        connection: f::Connection::Connected(f::Connected { id: 1, login: b"temper".as_slice().into() }),
        offer: f::Offer::NotOffered,
        first: None,
        starts_with: f::StartsWith::Repository,
        installations: List::with_capacity(0),
        ended: None,
        app: None,
        web: None,
        repositories: List::from_boxed(Box::new([f::Adoption {
            owner: b"work".as_slice().into(),
            name: b"shop".as_slice().into(),
            project: 3,
            landing: Some(b"main".as_slice().into()),
        }])),
        owned: None,
        admin: false,
        ended_stop: None,
        read_only: false,
        makings: List::with_capacity(0),
    };
    wire::forges(&f::Forges { forges: List::from_boxed(Box::new([row])), full: List::with_capacity(0), linked: false })
}
fn dismissed(linked: bool) -> Box<[u8]> {
    let mut dismissed = List::with_capacity(wire::DISMISSED);
    if linked {
        dismissed.push(f::PersonFact::GoalFrom(f::GoalFrom { project: 3, chat: 9, goal: 25, at: 1 })).unwrap();
    }
    wire::dismissals(&f::Dismissals { dismissed })
}

#[test]
fn a_retired_goal_command_is_unknown_on_a_chat() {
    let mut host = host(false);
    typed(&mut host, b"/goal");
    host.frame();
    let duties = host.report(Report::Key(Key::Enter));
    assert_eq!(sent_ask(&duties), []);
    assert_eq!(host.words(), []);
    assert_eq!(host.root.pages().address(), &Address::Chat { task: 9 });
    assert_eq!(host.state().notice(), Some(&temper_client_tui::Notice::Unknown { words: b"/goal".as_slice().into() }));
    assert!(text(&mut host).contains("Unknown command /goal · /help lists them"));
}
