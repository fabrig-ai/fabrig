//! Starting a launchpad chat (client/tui/pages/copy.md, 1).
use super::*;
use temper_client_protocol_wire::{self as wire, v1 as f};

const WORDS: &[u8] = b"Add a CSV export";
const PROJECT: u32 = 3;
const FIRST_ACCOUNT: u32 = 1;
const PICKED_ACCOUNT: u32 = 3;

pub(super) fn forge_writes(duties: &Duties) -> Vec<(skein_lib::Token, w::Scope, f::Request)> {
    let mut writes = Vec::new();
    let owner = w::Owner::Family(w::Family { number: wire::FORGE });
    for request in &duties.asked {
        let Request::Exchange { exchange, message: Message::Request(bytes), .. } = request else { continue };
        let keyed = w::Keyed::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap();
        if keyed.owner != owner {
            continue;
        }
        let envelope = w::FamilyRequest::decode(&w::CEILINGS, &mut Reader::new(&keyed.request)).unwrap();
        let request = wire::decode_requesting(&envelope.record, &f::CEILINGS).unwrap();
        assert_eq!(keyed.version, wire::CLIENT_VERSION);
        writes.push((*exchange, envelope.scope, request.request));
    }
    writes
}

#[track_caller]
pub(super) fn one_start(duties: &Duties) -> (skein_lib::Token, f::StartChat) {
    let mut starts = Vec::new();
    for (exchange, scope, request) in forge_writes(duties) {
        if let f::Request::StartChat(work) = request {
            assert_eq!(scope, w::Scope::Project(w::ScopeProject { value: PROJECT }));
            starts.push((exchange, work));
        }
    }
    assert!(sent_ask(duties).iter().all(|(_, ask)| !matches!(ask, w::Ask::Create(_))), "no Jig task start");
    assert_eq!(starts.len(), 1, "one StartChat");
    starts.pop().unwrap()
}

pub(super) fn answer(host: &mut Host, exchange: skein_lib::Token, outcome: f::Outcome) -> Duties {
    let document = w::Owned {
        owner: w::Owner::Family(w::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        record: wire::answer(&f::Answer { outcome }),
    };
    reply(host, exchange, keyed_bytes(document))
}

pub(super) fn started() -> f::Outcome {
    f::Outcome::Started(f::Started {
        task: NEWEST,
        way: b"chat".as_slice().into(),
        source: b"stock".as_slice().into(),
        ignored: List::with_capacity(0),
    })
}

fn send(host: &mut Host) -> Duties {
    typed(host, WORDS);
    host.frame();
    let duties = host.report(Report::Key(Key::Enter));
    stored(host, duties)
}

fn previewed_host() -> Host {
    let catalogue = [
        (jig_client::shapes::CHAT, b"gpt-6.2-sol".as_slice(), b"GPT-6.2 Sol".as_slice()),
        (temper_client_domain::pages::chats::ASKING_TEMPLATE, b"claude-opus-5-5", b"Claude Opus 5.5"),
    ];
    let models = catalogue.map(|(number, name, shown)| w::MeModel {
        number,
        name: name.into(),
        shown: Some(shown.into()),
        ..own::picker_model(List::with_capacity(0))
    });
    let defaults = catalogue.map(|(template, name, _)| w::MeDefault {
        template,
        choice: w::LlmChoice {
            account: None,
            main: Some(w::ModelEffort { model: name.into(), effort: Some(b"high".as_slice().into()), speed: None }),
            subagents: Some(List::with_capacity(0)),
            later: None,
        },
    });
    own::picker_host_with_catalogue(&List::from_boxed(Box::new(models)), &List::from_boxed(Box::new(defaults)))
}

#[test]
fn plain_launchpad_words_start_one_chat_in_a_copy() {
    let mut host = previewed_host();
    let before = text(&mut host);
    let duties = send(&mut host);
    let (_, work) = one_start(&duties);
    assert_eq!(
        (work.project, work.words.as_ref(), work.budget, work.llm),
        (
            PROJECT,
            WORDS,
            Some(f::WorkBudget::AsAllowed(f::WorkBudgetAllowed { cap: None })),
            Some(f::WorkLlm {
                model: Some(b"gpt-6.2-sol".as_slice().into()),
                effort: Some(b"high".as_slice().into()),
                speed: None,
                account: Some(FIRST_ACCOUNT),
            }),
        )
    );
    assert!(before.contains("● Live · Project · GPT-6.2 Sol · high"), "{before}");
    empty(&host.report(Report::Key(Key::Enter)));
}

#[test]
fn undo_stops_when_a_copy_start_takes_the_draft() {
    let mut host = previewed_host();
    host.frame();
    empty(&host.report(Report::Key(Key::Paste(WORDS.into()))));
    host.frame();
    assert_eq!(host.event_of(&Key::ControlUnderscore), Some(Event::Typed { value: Box::default() }));

    let duties = host.report(Report::Key(Key::Enter));
    let duties = stored(&mut host, duties);
    assert_eq!(one_start(&duties).1.words.as_ref(), WORDS);
    assert_eq!(host.words(), WORDS, "the launchpad still displays the submitted draft");
    host.frame();
    assert_eq!(host.event_of(&Key::ControlUnderscore), None);
    empty(&host.report(Report::Key(Key::ControlUnderscore)));
    assert_eq!(host.words(), WORDS);
}

#[test]
fn a_copy_start_takes_the_launchpads_picked_model_and_effort() {
    let mut model = own::picker_model(List::with_capacity(0));
    model.accounts = List::from_boxed(Box::new([FIRST_ACCOUNT, PICKED_ACCOUNT]));
    let mut host = own::picker_host_with_catalogue(&List::from_boxed(Box::new([model])), &List::with_capacity(0));
    key_words(&mut host, "/model");
    host.report(Report::Key(Key::Enter));
    host.frame();
    host.report(Report::Key(Key::Down));
    host.report(Report::Key(Key::Enter));
    host.frame();
    host.report(Report::Key(Key::Down));
    host.report(Report::Key(Key::Enter));
    let duties = send(&mut host);
    assert_eq!(
        one_start(&duties).1.llm,
        Some(f::WorkLlm {
            model: Some(b"model".as_slice().into()),
            effort: Some(b"high".as_slice().into()),
            speed: None,
            account: Some(PICKED_ACCOUNT),
        })
    );
}

fn refusal() -> f::Outcome {
    let why = w::Refusal::NotOffered;
    let mut bytes = Writer::new(usize::try_from(why.measure(&w::CEILINGS).unwrap()).unwrap());
    why.write(&w::CEILINGS, &mut bytes).unwrap();
    f::Outcome::CoreRefused(f::CoreRefused { refusal: bytes.finish() })
}

#[test]
fn copy_start_refusals_keep_the_launchpad_and_its_words() {
    const WORK: &str = "A copy needs an adopted home.";
    for (outcome, words) in [
        (f::Outcome::WorkRefused(f::WorkRefused { words: WORK.as_bytes().into() }), WORK),
        (refusal(), "This act is not offered"),
    ] {
        let (mut host, _, _) = signed_host(true);
        let duties = send(&mut host);
        let (exchange, _) = one_start(&duties);
        answer(&mut host, exchange, outcome);
        let frame = text(&mut host);
        let rows: Vec<_> = frame.lines().collect();
        let composer = rows.iter().position(|row| row.as_bytes().ends_with(WORDS)).unwrap();
        let refused = rows.iter().position(|row| row.contains(words));
        assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
        assert_eq!(host.words(), WORDS);
        assert!(refused.is_some_and(|row| row > composer), "{frame}");
    }
}

#[test]
fn new_starts_a_copy_on_the_first_message_and_stays_on_refusal() {
    const WHY: &str = "A copy needs an adopted home.";
    let mut host = previewed_host();
    let new = Event::Command { command: Command::New };
    empty(&give(&mut host, new));
    for words in [b"".as_slice(), b" \t\xe2\x80\x83"] {
        typed(&mut host, words);
        empty(&give(&mut host, Event::Send));
        assert_eq!(host.state().place(), Some(ComposerPlace::NewChat));
    }

    let (failed, work) = one_start(&send(&mut host));
    assert_eq!((work.project, work.words.as_ref()), (PROJECT, WORDS));
    let refused = answer(&mut host, failed, f::Outcome::WorkRefused(f::WorkRefused { words: WHY.as_bytes().into() }));
    stored(&mut host, refused);
    assert_eq!(host.state().place(), Some(ComposerPlace::NewChat));
    assert_eq!(host.words(), WORDS);
    assert!(text(&mut host).contains(WHY));

    let duties = host.report(Report::Key(Key::Enter));
    let (sent, retry) = one_start(&stored(&mut host, duties));
    assert_eq!(retry, work);
    answer(&mut host, sent, started());
    assert_eq!(host.root.pages().address(), &Address::Chat { task: NEWEST });
    assert_eq!(host.state().place(), None);
    assert_eq!(host.words(), b"");
}

#[test]
fn leaving_or_resetting_new_does_not_follow_the_previous_start() {
    let new = Event::Command { command: Command::New };
    for (from, go, place) in [
        (None, new.clone(), Some(ComposerPlace::NewChat)),
        (Some(ComposerPlace::NewChat), new.clone(), Some(ComposerPlace::NewChat)),
        (Some(ComposerPlace::NewChat), Event::Back, None),
    ] {
        let mut host = previewed_host();
        if from.is_some() {
            empty(&give(&mut host, new.clone()));
        }
        let (old, _) = one_start(&send(&mut host));
        empty(&give(&mut host, go));
        assert_eq!(host.state().place(), place);
        assert_eq!(host.words(), b"");
        let late = answer(&mut host, old, started());
        stored(&mut host, late);
        assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
        assert_eq!(host.state().place(), place);
        assert_eq!(one_start(&send(&mut host)).1.words.as_ref(), WORDS);
    }
}
