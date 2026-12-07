use crate::tests::fixtures::{self as f, chat::TASK};
use crate::{
    Address,
    pages::{self, Act as PageAct, Event, Pages, Request, chat_name::Act},
};
use jig_client::{Answered, Client, Key, Outcome, Told, contract as c};
use skein_lib::Queue;

const OPENED: &[u8] = b"Original";
const EDITED: &[u8] = b"  Away mode ";

struct Rename {
    pages: Pages,
    client: Client,
}

impl Rename {
    fn open() -> Self {
        let mut f = Self { pages: Pages::new(), client: f::acts::live_client() };
        f.step(Event::Went { address: Address::Chat { task: TASK } });
        f.act(Act::Open { project: f::PROJECT, task: TASK, words: OPENED.into() });
        f
    }

    fn step(&mut self, event: Event) -> Queue<Request> {
        let mut out = Queue::uncapped();
        pages::step(&mut self.pages, &f::env(&f::limits()), &self.client, event, &mut out);
        out
    }

    fn act(&mut self, act: Act) -> Queue<Request> {
        self.step(Event::Act { act: PageAct::ChatName(act) })
    }

    fn write(&mut self, words: &[u8]) {
        self.act(Act::Words { words: words.into() });
    }

    fn save(&mut self) -> (Key, c::Ask) {
        self.write(EDITED);
        let mut out = self.act(Act::Save);
        while let Some(request) = out.pop() {
            if let Request::Client(jig_client::Event::Send { key, name: None, request: jig_client::Ask::Jig(ask) }) =
                request
            {
                return (key, *ask);
            }
        }
        panic!("a keyed amendment");
    }

    fn amended(&mut self, key: Key) -> Queue<Request> {
        let outcome = c::Outcome::Document(c::DocumentOutcome::Amended { task: TASK });
        self.step(Event::Told {
            told: Told::Answered { key, outcome: Outcome::Answered(Answered::Jig(c::Answer::Done(outcome))) },
        })
    }
}

#[test]
fn saving_a_chat_name_sends_a_trimmed_name_only_amendment() {
    let mut f = Rename::open();
    let (key, ask) = f.save();
    assert_eq!(key.asker, crate::owner::Owner::Pages.asker());
    assert_eq!(
        ask,
        c::Ask::Amend {
            project: f::PROJECT,
            task: TASK,
            revision: None,
            change: Box::new(c::Amendment {
                cadence: None,
                addressed: None,
                spec: None,
                wake: None,
                dependencies: None,
                authority: None,
                instructions: None,
                tracked: None,
                llm: None,
                name: Some(f::acts::text(b"Away mode")),
            }),
            reason: f::acts::text(b"Chat renamed"),
        }
    );
    assert!(f.pages.chat_name().unwrap().sending());
}

#[test]
fn pending_chat_renames_ignore_edits_and_more_saves() {
    let mut f = Rename::open();
    f.save();
    f.write(b"A second name");
    let out = f.act(Act::Save);
    assert_eq!(f.pages.chat_name().unwrap().words(), EDITED);
    assert!(out.is_empty());
}

#[test]
fn empty_or_unchanged_chat_names_close_without_sending() {
    for words in [b"".as_slice(), b"   ", OPENED, b"  Original "] {
        let mut f = Rename::open();
        f.write(words);
        let out = f.act(Act::Save);
        assert!(f.pages.chat_name().is_none());
        assert!(out.is_empty());
    }
}

#[test]
fn an_amended_answer_closes_the_chat_rename() {
    let mut f = Rename::open();
    let (key, _) = f.save();
    f.amended(key);
    assert!(f.pages.chat_name().is_none());
}

#[test]
fn leaving_a_chat_discards_its_rename_and_late_answer() {
    let mut f = Rename::open();
    let (key, _) = f.save();
    f.step(Event::Went { address: Address::AllHome });
    assert!(f.pages.chat_name().is_none());
    let shown = pages::shown(&f.pages);
    assert!(f.amended(key).is_empty());
    assert!(f.pages.chat_name().is_none());
    assert_eq!(pages::shown(&f.pages), shown);
}

#[test]
fn chat_rename_words_fit_on_a_character_boundary() {
    // A task name's 256-byte bound (jig/docs/design/domain/tasks/README.md, 3).
    const BOUND: usize = 256;
    const CROSSING: usize = BOUND - 1;
    let exact = [b'x'; BOUND];
    let mut crossing = skein_lib::Writer::new(BOUND + 1);
    crossing.put(&exact[..CROSSING]).unwrap();
    crossing.put("é".as_bytes()).unwrap();
    let crossing = crossing.finish();
    for (words, expected) in [(exact.as_slice(), exact.as_slice()), (&crossing, &exact[..CROSSING])] {
        let mut f = Rename::open();
        f.write(words);
        assert_eq!(f.pages.chat_name().unwrap().words(), expected);
    }
}
