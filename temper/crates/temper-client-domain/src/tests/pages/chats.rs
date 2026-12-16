use super::{fixtures, live_lists};
use crate::ChatsFilter;
use crate::pages::{Request, chats::Chats};
use jig_client::{Event, Readable, Readout, Told, Watchable, contract::*};
use skein_lib::{List, Queue};
use temper_client_protocol_wire::{self as wire, v1 as w};
const FIRST: u64 = 1;
const OUTPUTS: u32 = 16;
const CURSOR_BYTES: u32 = 8;
const SERIAL: u64 = 13;
const PRESSES: u32 = 2;
const ASKING: u32 = 5;
// The stock chat, custom conversation and Ask temper have separate templates and charters.
const TEMPLATES: u32 = 3;
// The model tests offer one selectable alternative to the template's models.
const MODELS: u32 = 1;
// Each chat start creates one task.
const CREATED_TASKS: u32 = 1;

pub(super) struct Page {
    root: crate::Domain,
    limits: crate::Limits,
    pub(super) pages: crate::pages::Pages,
    pub(super) out: Queue<Request>,
}

impl Page {
    pub(super) fn new(me: Me, address: crate::Address) -> Self {
        Self::with_limits(me, address, &fixtures::limits())
    }

    fn with_limits(me: Me, address: crate::Address, limits: &crate::Limits) -> Self {
        let mut root = crate::unlinked(limits, fixtures::SEED);
        let watch = fixtures::start(&mut root, List::with_capacity(0));
        crate::step(
            &mut root,
            &fixtures::env(limits),
            crate::Event::Client {
                event: Event::Up {
                    up: jig_client::Up::Watched { watch, event: WatchEvent::Delivered(Delivery::Me(Box::new(me))) },
                },
            },
            &mut Queue::uncapped(),
        );
        let mut page = Self { root, limits: *limits, pages: crate::pages::Pages::new(), out: Queue::uncapped() };
        crate::pages::project_changed(&mut page.pages, page.root.client());
        page.event(crate::pages::Event::Went { address });
        while page.out.pop().is_some() {}
        page
    }

    fn event(&mut self, event: crate::pages::Event) {
        crate::pages::step(&mut self.pages, &fixtures::env(&self.limits), self.root.client(), event, &mut self.out);
    }

    pub(super) fn act(&mut self, act: crate::pages::Act) {
        self.event(crate::pages::Event::Act { act });
    }

    fn task(&mut self) -> NewTask {
        let sent = fixtures::acts::sent(&mut self.out);
        let [Ask::Create { project, tasks }] = sent.as_ref() else { panic!("one create: {sent:?}") };
        assert_eq!(*project, fixtures::PROJECT);
        let [task] = tasks.as_slice() else { panic!("one task: {tasks:?}") };
        task.clone()
    }

    pub(super) fn words(&mut self, words: &[u8]) {
        self.act(crate::pages::Act::ChatWords { words: words.into() });
    }
}

pub(super) fn asking_me() -> Me {
    let mut me = fixtures::chats::me();
    let project = me.projects.get_mut(0).expect("project");
    let stock = project.templates.get(0).expect("stock chat").clone();
    let mut asking = stock.clone();
    asking.number = ASKING;
    asking.executor = TemplateExecutor::Charter(ASKING);
    project.templates = List::with_capacity(TEMPLATES);
    let mut custom = stock.clone();
    custom.number = 7;
    custom.executor = TemplateExecutor::Charter(38);
    project.templates.push(stock).unwrap();
    project.templates.push(custom).unwrap();
    project.templates.push(asking).unwrap();
    let charters = &mut project.creating.as_mut().expect("creating").within.charters;
    *charters = List::with_capacity(TEMPLATES);
    charters.push(1).unwrap();
    charters.push(38).unwrap();
    charters.push(ASKING).unwrap();
    me
}

pub(super) fn drafting_me() -> Me {
    let mut me = fixtures::chats::me();
    let project = me.projects.get_mut(0).expect("project");
    let stock = project.templates.get(0).expect("stock chat").clone();
    let mut drafting = stock.clone();
    drafting.number = 6;
    drafting.executor = TemplateExecutor::Charter(12);
    project.templates = List::from_boxed(Box::new([stock, drafting]));
    project.creating.as_mut().expect("creating").within.charters = List::from_boxed(Box::new([1, 12]));
    me
}

#[test]
fn asking_composer_accepts_more_than_a_cue() {
    use crate::{
        Address,
        pages::{self, Act},
    };
    for (bound, hold, length) in [(300, 400, 257), (300, 400, 300), (300, 400, 301), (300, 300, 301)] {
        let mut me = asking_me();
        me.words_bytes = bound;
        let mut limits = fixtures::limits();
        limits.client.domain.long_text = hold;
        let mut page = Page::new(me.clone(), Address::Ask { project: fixtures::PROJECT });
        let mut words = skein_lib::bytes::zeroed(length);
        words.fill(b'a');
        for act in [Act::ChatWords { words: words.clone() }, Act::StartChat, Act::StartChat] {
            pages::step(
                &mut page.pages,
                &fixtures::env(&limits),
                page.root.client(),
                pages::Event::Act { act },
                &mut page.out,
            );
        }
        let chats = page.pages.chats().expect("asking chats");
        assert_eq!(chats.words.as_ref(), &words[..length.min(usize::try_from(hold).unwrap())]);
        assert_eq!(chats.beyond, u64::try_from(length.saturating_sub(usize::try_from(hold).unwrap())).unwrap());
        let sent = fixtures::acts::sent(&mut page.out);
        if length <= usize::try_from(bound).unwrap() {
            let expected =
                jig_client::shapes::chat_from(&me, fixtures::PROJECT, ASKING, Text::new(words, bound).unwrap())
                    .unwrap();
            assert_eq!(sent.as_ref(), [expected], "one complete Ask request at {length} bytes");
        } else {
            assert!(sent.is_empty(), "excess words must stay unsent");
            assert!(chats.start.is_none());
        }
    }
}

#[test]
fn ask_starts_its_template_and_opens_the_chat() {
    use crate::{Address, pages::Act};
    for (me, charter, address, words) in [
        (asking_me(), ASKING, Address::Ask { project: fixtures::PROJECT }, b"My workflow".as_slice()),
        (asking_me(), ASKING, Address::Home { project: fixtures::PROJECT }, b"My workflow"),
    ] {
        let mut page = Page::new(me, address);
        page.words(b"My workflow");
        for _ in 0..PRESSES {
            page.act(Act::StartChat);
        }
        let task = page.task();
        assert_eq!(task.executor, Executor::Agent { charter });
        assert_eq!(task.spec.words.bytes(), words);
        assert!(task.symbols.is_empty(), "asking names no repository");
        let chats = page.pages.chats().expect("asking chats");
        assert_eq!(chats.words.as_ref(), b"My workflow");
        let key = chats.start.expect("pending start");
        assert_eq!(key.asker, crate::owner::Owner::Pages.asker());
        let mut tasks = List::with_capacity(CREATED_TASKS);
        tasks.push(fixtures::acts::TASK).unwrap();
        page.event(crate::pages::Event::Told {
            told: Told::Answered {
                key,
                outcome: jig_client::Outcome::Answered(jig_client::Answered::Jig(Answer::Done(Outcome::Made {
                    what: Made::Tasks { tasks },
                }))),
            },
        });
        let address = Address::Chat { task: fixtures::acts::TASK };
        assert_eq!(page.out.pop(), Some(Request::Show { address }));
        assert!(page.out.is_empty());
        assert!(page.pages.chats().expect("chats").start.is_none());
    }
    let mut page = Page::new(fixtures::chats::me(), Address::Ask { project: fixtures::PROJECT });
    page.words(b"My workflow");
    page.act(Act::StartChat);
    assert!(fixtures::acts::sent(&mut page.out).is_empty(), "Ask has no ordinary-chat fallback");
}

fn answer_start(page: &mut Page) {
    let key = page.pages.chats().expect("chats").start.expect("pending start");
    if let Some(Request::Client(Event::Send { request: jig_client::Ask::Family { .. }, .. })) = page.out.iter().next() {
        answer_copy(page, key, made_copy());
        page.event(crate::pages::Event::Went { address: crate::Address::Chat { task: fixtures::acts::TASK } });
        return;
    }
    let mut tasks = List::with_capacity(CREATED_TASKS);
    tasks.push(fixtures::acts::TASK).unwrap();
    page.event(crate::pages::Event::Told {
        told: Told::Answered {
            key,
            outcome: jig_client::Outcome::Answered(jig_client::Answered::Jig(Answer::Done(Outcome::Made {
                what: Made::Tasks { tasks },
            }))),
        },
    });
    page.event(crate::pages::Event::Went { address: crate::Address::Chat { task: fixtures::acts::TASK } });
}

#[test]
fn a_chat_started_by_sending_opens_asking_for_its_composer() {
    use crate::{Address, pages::Act};
    for (address, act) in [
        (Address::NewChat, Some(Act::StartChat)),
        (Address::Ask { project: fixtures::PROJECT }, Some(Act::StartChat)),
        (Address::NewChat, None),
    ] {
        let mut page = Page::new(asking_me(), address.clone());
        if let Some(act) = act {
            page.words(b"Hello");
            page.act(act);
        } else {
            page.pages.suggest(&fixtures::env(&fixtures::limits()), page.root.client(), b"Hello", &mut page.out);
        }
        answer_start(&mut page);
        assert_eq!(page.pages.chat().expect("chat").composer_focus, 1, "{address:?}");
    }
}

#[test]
fn a_chat_opened_otherwise_asks_for_nothing() {
    use crate::{Address, pages::Act};
    let address = Address::Chat { task: fixtures::acts::TASK };
    let direct = Page::new(asking_me(), address.clone());
    assert_eq!(direct.pages.chat().expect("chat").composer_focus, 0);
    let mut page = Page::new(asking_me(), Address::NewChat);
    page.words(b"Hello");
    page.act(Act::StartChat);
    answer_start(&mut page);
    page.event(crate::pages::Event::Went { address: Address::Chats { filter: ChatsFilter::All } });
    page.event(crate::pages::Event::Went { address });
    assert_eq!(page.pages.chat().expect("chat").composer_focus, 0);
}

#[test]
fn a_refused_start_keeps_the_words() {
    use crate::{Address, pages::Act};
    let mut me = asking_me();
    me.projects.get_mut(0).expect("project").creating = None;
    let mut page = Page::new(me, Address::Ask { project: fixtures::PROJECT });
    page.words(b"My workflow");
    page.act(Act::StartChat);
    let chats = page.pages.chats().expect("chats");
    assert_eq!(chats.refusal, Some(jig_client::shapes::NotOffered::Creating));
    assert_eq!(chats.words.as_ref(), b"My workflow");
    assert!(chats.start.is_none());
    assert!(page.out.is_empty());

    let mut page = Page::new(asking_me(), Address::Ask { project: fixtures::PROJECT });
    page.words(b"My workflow");
    page.act(Act::StartChat);
    let key = page.pages.chats().expect("chats").start.expect("start");
    while page.out.pop().is_some() {}
    let outcome = jig_client::Outcome::Answered(jig_client::Answered::Jig(Answer::Refused {
        refusal: Refusal::NotOffered,
        at: None,
    }));
    page.event(crate::pages::Event::Told { told: Told::Answered { key, outcome: outcome.clone() } });
    let chats = page.pages.chats().expect("chats");
    assert_eq!(chats.outcome, Some(outcome));
    assert_eq!(chats.words.as_ref(), b"My workflow");
    assert!(chats.start.is_none());
    assert!(page.out.is_empty());
}

fn llm(model: &[u8]) -> LlmChoice {
    LlmChoice {
        later: None,
        account: Some(7),
        main: Some(ModelEffort { model: fixtures::acts::text(model), effort: None, speed: None }),
        subagents: Some(List::with_capacity(0)),
    }
}

#[test]
fn a_start_from_ask_keeps_its_templates_models() {
    use crate::{
        Address,
        pages::{Act, chats::Question},
    };
    let mut me = asking_me();
    let expected = llm(b"asking");
    for row in me.projects.get_mut(0).expect("project").templates.iter_mut() {
        row.llm = Some(llm(if row.number == ASKING { b"asking" } else { b"stock" }));
    }
    let mut models = List::with_capacity(MODELS);
    models
        .push(MeModel {
            new_until: None,
            number: 1,
            source: ModelSource::Stock,
            estimated: false,
            effort: None,
            shown: None,
            accounts: List::with_capacity(0),
            picker: true,
            prices: ModelPrices { input: 1, cached: 1, cache_write: None, output: 1, unit: 1000 },
            description: None,
            name: fixtures::acts::text(b"other"),
            provider: Some(17),
            window: 1024,
            output: 128,
            efforts: List::with_capacity(0),
            speeds: List::with_capacity(0),
            speed: None,
        })
        .unwrap();
    me.projects.get_mut(0).expect("project").models = models;
    for (edited, requested, valid) in [
        (false, Some(expected.clone()), true),
        (true, Some(llm(b"other")), true),
        (true, None, true),
        (true, Some(llm(b"unoffered")), false),
    ] {
        for act in [Act::StartChat, Act::AskQuestion(Question::Explain), Act::AskQuestion(Question::Configure)] {
            let mut page = Page::new(me.clone(), Address::Ask { project: fixtures::PROJECT });
            page.words(b"My workflow");
            assert_eq!(page.pages.choice.requested, Some(expected.clone()));
            if edited {
                page.pages.choice.requested = requested.clone();
            }
            assert_eq!(page.pages.choice.valid(&me), valid);
            page.act(act);
            if valid {
                assert_eq!(page.task().llm, requested);
            } else {
                assert!(fixtures::acts::sent(&mut page.out).is_empty(), "an unoffered draft sends no Create");
            }
        }
    }
}
fn sent_copy(page: &mut Page) -> (jig_client::Key, w::StartChat) {
    let Some(Request::Client(Event::Send {
        key,
        name: None,
        request: jig_client::Ask::Family { scope: Scope::Project(project), record },
    })) = page.out.pop()
    else {
        panic!("one keyed family start")
    };
    assert_eq!(project, fixtures::PROJECT);
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    let w::Request::StartChat(start) = wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request else {
        panic!("StartChat")
    };
    assert!(page.out.is_empty(), "no second start or Jig Create");
    (key, start)
}

fn made_copy() -> w::Outcome {
    w::Outcome::Started(w::Started {
        task: fixtures::acts::TASK,
        way: b"chat".as_slice().into(),
        source: b"stock".as_slice().into(),
        ignored: List::with_capacity(0),
    })
}

fn answer_copy(page: &mut Page, key: jig_client::Key, outcome: w::Outcome) {
    page.event(crate::pages::Event::Told {
        told: Told::Answered {
            key,
            outcome: jig_client::Outcome::Answered(jig_client::Answered::Family(jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::answer(&w::Answer { outcome }),
            })),
        },
    });
}

#[test]
fn new_chat_starts_one_copy_and_opens_it() {
    use crate::{Address, pages::Act};
    let mut page = Page::new(fixtures::chats::me(), Address::NewChat);
    page.words(b"Fix the README");
    for _ in 0..PRESSES {
        page.act(Act::StartChat);
    }
    let (key, start) = sent_copy(&mut page);
    assert_eq!(key.asker, crate::owner::Owner::Pages.asker());
    assert_eq!(page.pages.chats().unwrap().start, Some(key));
    assert_eq!(
        start,
        w::StartChat {
            project: fixtures::PROJECT,
            words: b"Fix the README".as_slice().into(),
            budget: Some(w::WorkBudget::AsAllowed(w::WorkBudgetAllowed { cap: None })),
            deadline: None,
            llm: None,
            after: List::with_capacity(0),
        }
    );
    answer_copy(
        &mut page,
        key,
        w::Outcome::Started(w::Started {
            task: 9,
            way: b"chat".as_slice().into(),
            source: b"stock".as_slice().into(),
            ignored: List::with_capacity(0),
        }),
    );
    let address = Address::Chat { task: 9 };
    assert_eq!(page.out.pop(), Some(Request::Replace { address: address.clone() }));
    assert!(page.out.is_empty());
    page.event(crate::pages::Event::Went { address });
    assert_eq!(page.pages.chat().unwrap().task, 9);
    assert_eq!(page.pages.chat().unwrap().mode, crate::pages::chat::document::Mode::Chat);
    assert!(!page.pages.chat().unwrap().writing);
}

#[test]
fn an_unread_catalogue_refuses_the_copy_without_losing_its_draft() {
    use crate::{Address, pages::Act};
    const DRAFT: &[u8] = b"Fix the README";
    let mut page = Page::new(fixtures::chats::me(), Address::NewChat);
    page.words(DRAFT);
    page.act(Act::StartChat);
    let (key, _) = sent_copy(&mut page);
    answer_copy(&mut page, key, w::Outcome::Unread);
    let chat = page.pages.chats().expect("composer keeps its draft");
    let Some(crate::pages::chats::CopyRefusal::Work(why)) = &chat.copy_refusal else {
        panic!("the received Unread answer is a work refusal, not a lost exchange");
    };
    assert_eq!(why.as_ref(), b"This project's .temper/ has not been read yet.");
    assert_eq!(chat.words.as_ref(), DRAFT);
    assert_eq!(chat.start, None);
    assert!(page.out.is_empty(), "the refusal keeps the same page and sends nothing");
}

#[test]
fn chat_watches_for_a_copy_without_the_launchpad() {
    let mut page = Page::new(fixtures::chats::me(), crate::Address::NewChat);
    page.event(crate::pages::Event::Went { address: crate::Address::Chat { task: 19 } });
    let mut found = 0_u32;
    for request in &page.out {
        if let Request::Client(Event::Watch { subject: Watchable::Family { record, .. }, .. }) = request
            && let Some(w::Watching { watch: w::Watch::Copy(subject) }) =
                wire::decode_watching(&record.bytes, &w::CEILINGS)
        {
            found = found.checked_add(1).unwrap();
            assert_eq!(subject, w::CopySubject { task: 19 });
        }
    }
    assert_eq!(found, 1, "one copy watch");
}

#[test]
fn chats_wait_for_me_to_name_the_party_and_template_label() {
    use jig_client::{Down, Link, UnlinkedRequest, Up};
    let mut root = crate::unlinked(&fixtures::limits(), fixtures::SEED);
    let me = fixtures::start(&mut root, List::uncapped());
    super::accounts::event(
        &mut root,
        crate::Event::Went { place: crate::Place::Address(crate::Address::Chats { filter: ChatsFilter::All }) },
    );
    let mut live = Queue::uncapped();
    crate::route::told(&mut root, &fixtures::env(&fixtures::limits()), Told::Link { link: Link::Live }, &mut live);
    let mut early = false;
    for request in &live {
        if let crate::Request::Unlinked {
            request: UnlinkedRequest::Down { down: Down::Open { subject: Watchable::Jig(Subject::Tasks { .. }), .. } },
        } = request
        {
            early = true;
        }
    }
    assert!(!early, "the query needs me");
    let mut frame = fixtures::chats::me();
    frame.projects.get_mut(0).unwrap().templates.get_mut(0).unwrap().label = 19;
    let with_me = super::accounts::event(
        &mut root,
        crate::Event::Client {
            event: Event::Up {
                up: Up::Watched { watch: me, event: WatchEvent::Delivered(Delivery::Me(Box::new(frame))) },
            },
        },
    );
    let mut found = false;
    for request in &with_me {
        if let crate::Request::Unlinked {
            request:
                UnlinkedRequest::Down { down: Down::Open { subject: Watchable::Jig(Subject::Tasks { query, .. }), .. } },
        } = request
        {
            assert_eq!(query.requester, Some(Requester::Person(fixtures::PARTY)));
            assert_eq!(query.label, Some(19));
            found = true;
        }
    }
    assert!(found, "the query leaves in me's step");
}

#[test]
fn the_chats_watch_live_lines_by_last_activity() {
    let limits = fixtures::limits();
    let me = fixtures::chats::me();
    let mut chats = Chats::new(FIRST);
    let mut out = Queue::with_capacity(OUTPUTS);
    chats.configure(Some(&me), Some(fixtures::PROJECT), &limits, &mut out);
    let query = TaskQuery {
        parts: List::from_boxed(Box::new([
            temper_client_domain_forge::parts::asks(temper_client_protocol_wire::CHAT_PART),
            temper_client_domain_forge::parts::asks(temper_client_protocol_wire::CHANGE_PART),
        ])),
        project: Some(fixtures::PROJECT),
        requester: Some(Requester::Person(fixtures::PARTY)),
        label: Some(7),
        root: None,
        parent: None,
        phase: None,
        executor: None,
        tracked: None,
        work_roots: false,
        order: QueryOrder::Activity,
    };
    assert_eq!(
        out.pop(),
        Some(Request::Client(Event::Watch {
            handle: chats.live,
            subject: Watchable::Jig(Subject::Tasks { query, window: limits.client.domain.rows })
        }))
    );
}
#[test]
fn closed_chats_are_read_a_page_at_a_time() {
    let limits = fixtures::limits();
    let mut chats = Chats::new(FIRST);
    let mut out = Queue::with_capacity(OUTPUTS);
    chats.configure(Some(&fixtures::chats::me()), Some(fixtures::PROJECT), &limits, &mut out);
    out.pop();
    let Some(Request::Client(Event::Read { handle, read: Readable::Jig(Read::Tasks { query, live, ended }) })) =
        out.pop()
    else {
        panic!("closed read")
    };
    assert_eq!(
        query.parts.as_slice(),
        &[
            temper_client_domain_forge::parts::asks(temper_client_protocol_wire::CHAT_PART),
            temper_client_domain_forge::parts::asks(temper_client_protocol_wire::CHANGE_PART),
        ]
    );
    assert_eq!(
        (handle, query.phase, query.order, live, ended),
        (chats.closed, Some(PhaseClass::Ended), QueryOrder::Ended, None, None)
    );
    let cursor = Cursor::new(Box::from(*b"next"), CURSOR_BYTES).expect("cursor");
    chats.told(
        Told::Page {
            handle,
            page: Readout::Jig(ReadResult::Value(ReadValue::Tasks(Box::new(TaskPage {
                ended_mark: 0,
                live: List::with_capacity(0),
                live_after: None,
                ended: EndedGroup::Rows { rows: List::with_capacity(0), after: Some(cursor.clone()), cut: false },
            })))),
        },
        crate::unlinked(&limits, fixtures::SEED).client(),
        &crate::Address::Chats { filter: ChatsFilter::All },
        &mut out,
    );
    chats.older(&mut out);
    assert_eq!(
        out.pop(),
        Some(Request::Client(Event::Read {
            handle,
            read: Readable::Jig(Read::Tasks { query, live: None, ended: Some(cursor) })
        }))
    );
}
#[test]
fn starting_a_chat_waits_for_the_first_words() {
    let mut page = Page::new(fixtures::chats::me(), crate::Address::NewChat);
    for words in [b"".as_slice(), b" \t\n"] {
        page.words(words);
        page.act(crate::pages::Act::StartChat);
        assert!(page.out.is_empty());
        assert!(page.pages.chats().unwrap().start.is_none());
    }
}
#[test]
fn a_started_chat_opens_its_conversation_activity() {}

#[test]
fn suggestions_keep_the_cue_bound_when_receiving_grows() {
    let mut limits = fixtures::limits();
    limits.client.domain.text = 2048;
    limits.client.domain.long_text = 2048;
    limits.client.domain.turn_text = 2048;
    let bound = usize::try_from(temper_client_protocol_wire::CUE_BYTES).unwrap();
    let me = asking_me();
    for length in [bound, bound + 1] {
        let mut words = skein_lib::bytes::zeroed(length);
        words.fill(b'a');
        let mut chats = Chats::new(FIRST);
        let mut out = Queue::with_capacity(OUTPUTS);
        let mut serial = SERIAL;
        chats.suggest(
            &limits,
            &me,
            fixtures::PROJECT,
            &words,
            &crate::pages::choice::Draft::default(),
            None,
            &mut serial,
            &mut out,
        );
        if length == bound {
            let Some(Request::Client(Event::Send { request: jig_client::Ask::Family { record, .. }, .. })) = out.pop()
            else {
                panic!("cue at its bound starts a copy")
            };
            let w::Request::StartChat(start) = wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request
            else {
                panic!("StartChat")
            };
            assert_eq!(start.words, words);
        }
        assert!(out.is_empty(), "length={length}");
    }
}

#[test]
fn chats_open_with_all_selected() {
    assert_eq!(Chats::new(FIRST).filter, ChatsFilter::All);
}

#[test]
fn new_chat_and_filter_moves_keep_the_draft_and_the_closed_page() {
    use crate::{
        ChatsFilter as Filter,
        pages::{self, Act, Event, Pages},
    };
    let limits = fixtures::limits();
    let root = crate::unlinked(&limits, fixtures::SEED);
    let mut pages = Pages::new();
    let mut out = Queue::with_capacity(OUTPUTS);
    pages::step(
        &mut pages,
        &fixtures::env(&limits),
        root.client(),
        Event::Went { address: crate::Address::NewChat },
        &mut out,
    );
    while out.pop().is_some() {}
    pages::step(
        &mut pages,
        &fixtures::env(&limits),
        root.client(),
        Event::Act { act: Act::ChatWords { words: Box::from(*b"draft") } },
        &mut out,
    );
    assert!(out.is_empty());
    let handles = {
        let chats = pages.chats().expect("chats");
        (chats.live, chats.closed)
    };
    let closed = TaskPage {
        ended_mark: 0,
        live: List::with_capacity(0),
        live_after: None,
        ended: EndedGroup::Rows { rows: List::with_capacity(0), after: None, cut: false },
    };
    pages::step(
        &mut pages,
        &fixtures::env(&limits),
        root.client(),
        Event::Told {
            told: Told::Page {
                handle: handles.1,
                page: Readout::Jig(ReadResult::Value(ReadValue::Tasks(Box::new(closed.clone())))),
            },
        },
        &mut out,
    );
    assert!(out.is_empty());
    for (address, filter) in [
        (crate::Address::Chats { filter: Filter::Live }, Filter::Live),
        (crate::Address::NewChat, Filter::Live),
        (crate::Address::Chats { filter: Filter::Closed }, Filter::Closed),
        (crate::Address::NewChat, Filter::Closed),
        (crate::Address::Chats { filter: Filter::All }, Filter::All),
        (crate::Address::NewChat, Filter::All),
    ] {
        pages::step(
            &mut pages,
            &fixtures::env(&limits),
            root.client(),
            Event::Act { act: Act::ChatFilter { filter } },
            &mut out,
        );
        assert_eq!(out.pop(), Some(Request::Show { address: crate::Address::Chats { filter } }));
        assert!(out.is_empty());
        pages::step(&mut pages, &fixtures::env(&limits), root.client(), Event::Went { address }, &mut out);
        let chats = pages.chats().expect("chats");
        assert_eq!(chats.filter, filter);
        assert_eq!(&*chats.words, b"draft");
        assert_eq!((chats.live, chats.closed), handles);
        assert_eq!(chats.page.as_ref(), Some(&closed));
        while let Some(request) = out.pop() {
            match request {
                Request::Client(jig_client::Event::Unwatch { handle }) => {
                    assert_eq!(handle, chats.goals);
                }
                other @ (Request::Push(_)
                | Request::Screen { .. }
                | Request::KeepLook { .. }
                | Request::Pick { .. }
                | Request::Save { .. }
                | Request::Client(_)
                | Request::Show { .. }
                | Request::Replace { .. }
                | Request::OpenTab { .. }) => {
                    panic!("the live and closed windows stay: {other:?}")
                }
            }
        }
    }
}

#[test]
fn chat_filters_outside_chats_are_ignored_and_reopening_resets_them() {
    use crate::{
        ChatsFilter as Filter,
        pages::{self, Act, Event, Pages},
    };
    let limits = fixtures::limits();
    let root = crate::unlinked(&limits, fixtures::SEED);
    let mut pages = Pages::new();
    let mut out = Queue::with_capacity(OUTPUTS);
    pages::step(
        &mut pages,
        &fixtures::env(&limits),
        root.client(),
        Event::Act { act: Act::ChatFilter { filter: Filter::Closed } },
        &mut out,
    );
    assert!(pages.chats().is_none());
    assert!(out.is_empty());
    for address in [
        crate::Address::Chats { filter: ChatsFilter::All },
        crate::Address::Accounts,
        crate::Address::Chats { filter: ChatsFilter::All },
    ] {
        pages::step(&mut pages, &fixtures::env(&limits), root.client(), Event::Went { address }, &mut out);
        while out.pop().is_some() {}
        if let Some(chats) = pages.chats() {
            assert_eq!(chats.filter, Filter::All);
        }
        pages::step(
            &mut pages,
            &fixtures::env(&limits),
            root.client(),
            Event::Act { act: Act::ChatFilter { filter: Filter::Live } },
            &mut out,
        );
        if pages.chats().is_some() {
            assert_eq!(out.pop(), Some(Request::Show { address: crate::Address::Chats { filter: Filter::Live } }));
        }
        assert!(out.is_empty());
    }
}

#[test]
fn live_updates_do_not_replace_an_older_closed_page() {
    let limits = fixtures::limits();
    let mut chats = Chats::new(FIRST);
    let mut out = Queue::with_capacity(OUTPUTS);
    chats.configure(Some(&fixtures::chats::me()), Some(fixtures::PROJECT), &limits, &mut out);
    while out.pop().is_some() {}
    chats.page = Some(TaskPage {
        ended_mark: 0,
        live: List::with_capacity(0),
        live_after: None,
        ended: EndedGroup::Rows {
            rows: List::with_capacity(0),
            after: Some(Cursor::new(Box::from(*b"next"), CURSOR_BYTES).expect("cursor")),
            cut: false,
        },
    });
    chats.older(&mut out);
    out.pop();
    chats.told(
        Told::Changed { handle: chats.live },
        crate::unlinked(&limits, fixtures::SEED).client(),
        &crate::Address::Chats { filter: ChatsFilter::All },
        &mut out,
    );
    assert!(out.is_empty(), "an older page stays put");
}

pub(super) fn chat_line() -> TaskLine {
    let task = fixtures::chat::task();
    let ChipPhaseFacts { details, .. } = task.chip.details.as_ref();
    let budget = details.budget.clone();
    TaskLine {
        parts: List::with_capacity(0),
        summary_only: false,
        work: 0,
        recipe: None,
        recipes: None,
        chip: task.chip,
        project: fixtures::PROJECT,
        requester: Requester::Person(fixtures::PARTY),
        tracked: None,
        label: fixtures::chat::LABEL,
        flags: TaskFlags { ended_by: EndedBy::Result, conversation: true, listed: false, retention: Retention::Kept },
        changed: skein_lib::Wall::EPOCH,
        last_activity: skein_lib::Wall::EPOCH,
        ended_at: None,
        budget,
        waits_on: WaitsOn::Nothing,
        wait: None,
        nearest: None,
        phases: PhaseCounts::ZERO,
        delegates_done: 0,
        delegates_total: 0,
        closer: false,
        ordinary_delegates: OrdinaryDelegates::ZERO,
        held_below: 0,
        conversation: None,
    }
}

fn opened_chats() -> (crate::Domain, skein_lib::Token, skein_lib::Token) {
    let (root, watch, read, _) =
        open_chat_rows(fixtures::chats::me(), crate::Address::Chats { filter: ChatsFilter::All });
    (root, watch, read)
}

fn open_chat_rows(
    frame: Me,
    address: crate::Address,
) -> (crate::Domain, skein_lib::Token, skein_lib::Token, Option<skein_lib::Token>) {
    use crate::Place;
    let limits = fixtures::limits();
    let env = fixtures::env(&limits);
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    let me = fixtures::start(&mut root, List::with_capacity(0));
    let mut out = Queue::uncapped();
    let first_load_project = if let crate::Address::Models { project } = address { Some(project) } else { None };
    if let Some(project) = first_load_project {
        crate::step(
            &mut root,
            &env,
            crate::Event::Went { place: Place::Address(crate::Address::Models { project }) },
            &mut out,
        );
    }
    crate::step(
        &mut root,
        &env,
        crate::Event::Client {
            event: Event::Up {
                up: jig_client::Up::Watched { watch: me, event: WatchEvent::Delivered(Delivery::Me(Box::new(frame))) },
            },
        },
        &mut out,
    );
    if first_load_project.is_none() {
        crate::step(&mut root, &env, crate::Event::Went { place: Place::Address(address) }, &mut out);
    }
    let mut watch = None;
    let mut read = None;
    let mut facts = None;
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Open { watch: token, subject: Watchable::Jig(Subject::Tasks { .. }), .. },
                },
        } = request
        {
            watch = Some(token);
        } else if let crate::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Read { read: token, what: Readable::Jig(Read::Tasks { .. }) },
                },
        } = request
        {
            read = Some(token);
        } else if let crate::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Open { watch, subject, .. } },
        } = request
            && Some(subject) == crate::forge::dismissed::watch(&limits.forge)
        {
            facts = Some(watch);
        }
    }
    (root, watch.expect("live watch"), read.expect("first closed page"), facts)
}

struct ClosedReads {
    root: crate::Domain,
    watch: skein_lib::Token,
    out: Queue<crate::Request>,
}
impl ClosedReads {
    fn new() -> (Self, skein_lib::Token) {
        let (root, watch, read) = opened_chats();
        (Self { root, watch, out: Queue::uncapped() }, read)
    }
    fn up(&mut self, up: jig_client::Up) {
        crate::step(
            &mut self.root,
            &fixtures::env(&fixtures::limits()),
            crate::Event::Client { event: Event::Up { up } },
            &mut self.out,
        );
    }
    fn live(&mut self, rows: &[TaskLine], ended_mark: u64) {
        self.up(jig_client::Up::Watched {
            watch: self.watch,
            event: WatchEvent::Delivered(Delivery::Tasks(Box::new(Tasks {
                live_tail: None,
                ended_mark,
                rows: List::from_boxed(rows.into()),
                more: false,
            }))),
        });
    }
    fn answer(&mut self, read: skein_lib::Token, ended_mark: u64, more: bool) {
        self.up(jig_client::Up::ReadDone {
            read,
            result: Readout::Jig(ReadResult::Value(ReadValue::Tasks(Box::new(TaskPage {
                ended_mark,
                live: List::with_capacity(0),
                live_after: None,
                ended: EndedGroup::Rows {
                    rows: List::with_capacity(0),
                    after: if more {
                        Some(Cursor::new(b"next".as_slice().into(), CURSOR_BYTES).unwrap())
                    } else {
                        None
                    },
                    cut: false,
                },
            })))),
        });
    }
    fn reads(&mut self) -> Box<[(skein_lib::Token, Option<Cursor>)]> {
        let mut reads = List::uncapped();
        while let Some(request) = self.out.pop() {
            if let crate::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: jig_client::Down::Read { read, what: Readable::Jig(Read::Tasks { query, live, ended }) },
                    },
            } = request
            {
                assert_eq!((query.phase, query.order, live), (Some(PhaseClass::Ended), QueryOrder::Ended, None));
                reads.push((read, ended)).expect("scripted closed reads fit");
            }
        }
        assert!(reads.len() <= 1, "one closed read at a time");
        reads.into_boxed()
    }
}
fn first_closed(reads: &[(skein_lib::Token, Option<Cursor>)]) -> skein_lib::Token {
    assert_eq!(reads.len(), 1, "one first closed page");
    assert_eq!(reads[0].1, None);
    reads[0].0
}

#[test]
fn closed_chats_read_again_only_when_the_mark_grows() {
    let (mut h, first) = ClosedReads::new();
    h.answer(first, 5, false);
    assert!(h.reads().is_empty(), "the opening answer needs no follow-up");
    h.live(&[chat_line()], 5);
    assert!(h.reads().is_empty(), "the first delivery keeps the opening answer");
    let mut changed = chat_line();
    changed.last_activity = skein_lib::Wall::from_nanos(1);
    h.live(core::slice::from_ref(&changed), 5);
    assert!(h.reads().is_empty(), "changed live rows do not refresh closed chats");
    h.live(core::slice::from_ref(&changed), 6);
    let refresh = first_closed(&h.reads());
    h.answer(refresh, 6, true);
    assert!(h.reads().is_empty(), "equal live rows with a grown mark needed just one read");
    crate::step(
        &mut h.root,
        &fixtures::env(&fixtures::limits()),
        crate::Event::Act { action: crate::Action::Pages(crate::pages::Act::ClosedChats) },
        &mut h.out,
    );
    let older = h.reads();
    assert_eq!(older.len(), 1);
    assert!(older[0].1.is_some(), "More closed chats keeps its cursor");
    h.answer(older[0].0, 6, false);
    h.live(&[changed], 7);
    assert!(h.reads().is_empty(), "a grown mark does not replace an older page");
}

#[test]
fn closed_chats_coalesce_marks_while_the_read_is_under_way() {
    for answered_mark in [5, 6, 7] {
        let (mut h, first) = ClosedReads::new();
        h.live(&[], 6);
        assert!(h.reads().is_empty(), "the opening read is in flight");
        h.live(&[], 5);
        assert!(h.reads().is_empty(), "keep the greatest delivery mark");
        h.answer(first, answered_mark, false);
        let reads = h.reads();
        if answered_mark < 6 {
            let refresh = first_closed(&reads);
            h.live(&[], 7);
            h.live(&[], 6);
            assert!(h.reads().is_empty(), "the follow-up is in flight");
            h.answer(refresh, 6, false);
            let next = first_closed(&h.reads());
            h.answer(next, 7, false);
            assert!(h.reads().is_empty(), "one follow-up per uncovered mark suffices");
        } else {
            assert!(reads.is_empty(), "the answer covers the delivery");
        }
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one ending refreshes the live group and the independent closed page")]
fn an_ending_chat_refreshes_the_first_closed_page_and_remains_listed() {
    use crate::{Action, pages::Act};
    let limits = fixtures::limits();
    let env = fixtures::env(&limits);
    let (mut root, watch, first_read) = opened_chats();
    let mut out = Queue::uncapped();
    crate::step(
        &mut root,
        &env,
        crate::Event::Client {
            event: Event::Up {
                up: jig_client::Up::ReadDone {
                    read: first_read,
                    result: Readout::Jig(ReadResult::Value(ReadValue::Tasks(Box::new(TaskPage {
                        ended_mark: 5,
                        live: List::with_capacity(0),
                        live_after: None,
                        ended: EndedGroup::Rows { rows: List::with_capacity(0), after: None, cut: false },
                    })))),
                },
            },
        },
        &mut out,
    );
    let mut rows = List::with_capacity(1);
    rows.push(chat_line()).expect("one live chat");
    for (rows, ended_mark) in [(rows, 5), (List::with_capacity(0), 6)] {
        crate::step(
            &mut root,
            &env,
            crate::Event::Client {
                event: Event::Up {
                    up: jig_client::Up::Watched {
                        watch,
                        event: WatchEvent::Delivered(Delivery::Tasks(Box::new(Tasks {
                            live_tail: None,
                            ended_mark,
                            rows,
                            more: false,
                        }))),
                    },
                },
            },
            &mut out,
        );
        if !root.pages().chats().expect("chats").live(root.client()).expect("live group").is_empty() {
            while out.pop().is_some() {}
        }
    }
    assert!(root.pages().chats().expect("chats").live(root.client()).expect("live group").is_empty());
    let mut refreshed = None;
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Read { read, what: Readable::Jig(Read::Tasks { query, live, ended }) },
                },
        } = request
        {
            assert_eq!(
                (query.phase, query.order, live, ended),
                (Some(PhaseClass::Ended), QueryOrder::Ended, None, None)
            );
            refreshed = Some(read);
        }
    }
    let mut ended = chat_line();
    ended.ended_at = Some(skein_lib::Wall::EPOCH);
    let mut rows = List::with_capacity(1);
    rows.push(ended).expect("ended chat");
    crate::step(
        &mut root,
        &env,
        crate::Event::Client {
            event: Event::Up {
                up: jig_client::Up::ReadDone {
                    read: refreshed.expect("ending re-reads first page"),
                    result: Readout::Jig(ReadResult::Value(ReadValue::Tasks(Box::new(TaskPage {
                        ended_mark: 6,
                        live: List::with_capacity(0),
                        live_after: None,
                        ended: EndedGroup::Rows { rows, after: None, cut: false },
                    })))),
                },
            },
        },
        &mut out,
    );
    let EndedGroup::Rows { rows, .. } = &root.pages().chats().expect("chats").page.as_ref().expect("page").ended else {
        panic!("ended rows")
    };
    assert_eq!(rows.get(0).expect("ended chat").chip.task, fixtures::chat::TASK);
    // Selection is independent of the retained page and its cursors.
    crate::step(
        &mut root,
        &env,
        crate::Event::Act { action: Action::Pages(Act::ChatFilter { filter: ChatsFilter::Closed }) },
        &mut out,
    );
    assert_eq!(
        out.pop(),
        Some(crate::Request::Show { address: crate::Address::Chats { filter: ChatsFilter::Closed }, replace: false })
    );
    assert!(out.is_empty());
}

#[test]
fn a_suggestion_replaces_new_chat_with_its_conversation() {
    let mut page = Page::new(fixtures::chats::me(), crate::Address::NewChat);
    page.pages.suggest(&fixtures::env(&fixtures::limits()), page.root.client(), b"My suggestion", &mut page.out);
    let (key, start) = sent_copy(&mut page);
    assert_eq!(start.words.as_ref(), b"My suggestion");
    assert_eq!(page.pages.chats().unwrap().start, Some(key));
    answer_copy(&mut page, key, made_copy());
    assert_eq!(page.out.pop(), Some(Request::Replace { address: crate::Address::Chat { task: fixtures::acts::TASK } }));
}

#[test]
fn settings_selects_the_newest_open_asking_chat() {
    const OTHER_PROJECT: u32 = 91;
    const NEWER: u64 = 42;
    let mut open = chat_line();
    open.chip.executor = ChipExecutor::Agent { charter: ASKING, scope: None, kind: None };
    let mut newer = open.clone();
    newer.chip.task = NEWER;
    // Activity ordering is independent of the task number's creation ordering.
    newer.last_activity = skein_lib::Wall::EPOCH;
    open.last_activity = skein_lib::Wall::from_nanos(1);
    let mut ordinary = open.clone();
    ordinary.chip.executor = ChipExecutor::Agent { charter: 1, scope: None, kind: None };
    let mut custom = open.clone();
    custom.chip.executor = ChipExecutor::Agent { charter: 38, scope: None, kind: None };
    let mut other = newer.clone();
    other.project = OTHER_PROJECT;
    let mut closed = newer.clone();
    closed.ended_at = Some(skein_lib::Wall::EPOCH);
    let mut facts_ended = newer.clone();
    facts_ended.chip.details.phase = ChipPhase::Ended;
    let mut ended_rows = [closed, facts_ended, newer.clone(), newer.clone(), newer.clone(), newer.clone()];
    for (row, phase) in ended_rows.iter_mut().skip(2).zip([Phase::Done, Phase::Ended, Phase::Failed, Phase::Cancelled])
    {
        row.chip.phase = phase;
    }
    // Six closed/ended rows plus the ordinary, other-project and two open rows.
    let mut mixed = List::with_capacity(10);
    for row in ended_rows.iter().chain([ordinary.clone(), other.clone(), newer.clone(), open.clone()].iter()) {
        mixed.push(row.clone()).expect("ten candidates");
    }
    for (me, lines, expected) in [
        (asking_me(), [].as_slice(), None),
        (asking_me(), core::slice::from_ref(&ordinary), None),
        (asking_me(), core::slice::from_ref(&custom), None),
        (asking_me(), core::slice::from_ref(&other), None),
        (asking_me(), ended_rows.as_slice(), None),
        (asking_me(), core::slice::from_ref(&open), Some(open.chip.task)),
        (asking_me(), [newer.clone(), open.clone()].as_slice(), Some(NEWER)),
        (asking_me(), [open.clone(), newer.clone()].as_slice(), Some(NEWER)),
        (asking_me(), mixed.as_slice(), Some(NEWER)),
        (fixtures::chats::me(), core::slice::from_ref(&newer), None),
    ] {
        for (from_watch, rail) in [(true, false), (false, false), (true, true)] {
            if rail && jig_client::shapes::template(&me, fixtures::PROJECT, 5).is_none() {
                continue;
            }
            let address = if rail {
                crate::Address::Models { project: fixtures::PROJECT }
            } else {
                crate::Address::Settings { project: fixtures::PROJECT }
            };
            let (mut root, watch, read, _) = open_chat_rows(me.clone(), address);
            let select = |root: &crate::Domain, project| {
                root.pages().chats().expect("Settings holds chats").open_asking(
                    root.client(),
                    root.pages().me(root.client()),
                    project,
                )
            };
            assert_eq!(select(&root, fixtures::PROJECT), None, "undelivered");
            let mut rows = List::with_capacity(u32::try_from(lines.len()).unwrap());
            for row in lines {
                rows.push(row.clone()).unwrap();
            }
            let up = if from_watch {
                jig_client::Up::Watched {
                    watch,
                    event: WatchEvent::Delivered(Delivery::Tasks(Box::new(Tasks {
                        live_tail: None,
                        ended_mark: 0,
                        rows,
                        more: false,
                    }))),
                }
            } else {
                jig_client::Up::ReadDone {
                    read,
                    result: Readout::Jig(ReadResult::Value(ReadValue::Tasks(Box::new(TaskPage {
                        ended_mark: 0,
                        live: rows,
                        live_after: None,
                        ended: EndedGroup::None,
                    })))),
                }
            };
            crate::step(
                &mut root,
                &fixtures::env(&fixtures::limits()),
                crate::Event::Client { event: Event::Up { up } },
                &mut Queue::uncapped(),
            );
            assert_eq!(select(&root, fixtures::PROJECT), expected, "watch: {from_watch}, rows: {lines:?}");
            assert_eq!(select(&root, OTHER_PROJECT), None, "query belongs to this project");
            assert_eq!(root.pages().chats().unwrap().open_asking(root.client(), None, fixtures::PROJECT), None);
            assert_eq!(Chats::new(FIRST).open_asking(root.client(), Some(&me), fixtures::PROJECT), None);
        }
    }
}

#[test]
fn questions_send_once_without_touching_the_composer() {
    use crate::{
        Address,
        pages::{Act, chats::Question},
    };
    for (question, fixed) in [
        (Question::Explain, b"Briefly, how does temper work, from my ask to main?".as_slice()),
        (
            Question::Configure,
            b"What can I configure through you, and what is set in Project-1's .temper/ files instead?".as_slice(),
        ),
    ] {
        for words in [b"".as_slice(), b"My way of working", &[b'x'; 1024]] {
            let mut me = asking_me();
            // An oversized composer must not bar this bounded first message.
            me.words_bytes = u32::try_from(fixed.len()).unwrap();
            let mut page = Page::new(me, Address::Ask { project: fixtures::PROJECT });
            page.words(words);
            let before = page.pages.chats().unwrap().words.clone();
            let beyond = page.pages.chats().unwrap().beyond;
            for _ in 0..PRESSES {
                page.act(Act::AskQuestion(question));
            }
            page.act(Act::StartChat);
            let task = page.task();
            assert_eq!(task.executor, Executor::Agent { charter: ASKING });
            assert_eq!(task.spec.words.bytes(), fixed);
            assert!(task.symbols.is_empty());
            assert!(page.out.is_empty());
            assert_eq!(page.pages.chats().unwrap().words, before);
            let key = page.pages.chats().unwrap().start.unwrap();
            page.event(crate::pages::Event::Told {
                told: Told::Answered {
                    key,
                    outcome: jig_client::Outcome::Answered(jig_client::Answered::Jig(Answer::Done(Outcome::Made {
                        what: Made::Tasks { tasks: List::from_boxed(Box::new([fixtures::acts::TASK])) },
                    }))),
                },
            });
            assert_eq!(page.out.pop(), Some(Request::Show { address: Address::Chat { task: fixtures::acts::TASK } }));
            assert!(page.out.is_empty());
            let chats = page.pages.chats().unwrap();
            assert!(chats.start.is_none());
            assert_eq!(chats.words, before);
            assert_eq!(chats.beyond, beyond);
            page.event(crate::pages::Event::Went { address: Address::Chat { task: fixtures::acts::TASK } });
            assert_eq!(page.pages.chat().unwrap().composer_focus, 1);
        }
    }
}

#[test]
fn questions_keep_start_guards_and_refusals() {
    use crate::{
        Address,
        pages::{Act, chats::Question},
    };
    for question in [Question::Explain, Question::Configure] {
        for (me, address) in [
            (fixtures::chats::me(), Address::Ask { project: fixtures::PROJECT }),
            (asking_me(), Address::NewChat),
            (asking_me(), Address::Home { project: fixtures::PROJECT }),
        ] {
            let mut page = Page::new(me, address);
            page.words(b"Keep these words");
            page.act(Act::AskQuestion(question));
            assert!(page.out.is_empty());
            assert!(page.pages.chats().unwrap().start.is_none());
            assert_eq!(page.pages.chats().unwrap().words.as_ref(), b"Keep these words");
        }
        let mut me = asking_me();
        me.projects.get_mut(0).unwrap().creating = None;
        let mut page = Page::new(me, Address::Ask { project: fixtures::PROJECT });
        page.words(b"Keep these words");
        page.act(Act::AskQuestion(question));
        assert_eq!(page.pages.chats().unwrap().refusal, Some(jig_client::shapes::NotOffered::Creating));
        assert_eq!(page.pages.chats().unwrap().words.as_ref(), b"Keep these words");
        assert!(page.out.is_empty());

        let mut page = Page::new(asking_me(), Address::Ask { project: fixtures::PROJECT });
        page.words(b"Keep these words");
        page.act(Act::AskQuestion(question));
        let key = page.pages.chats().unwrap().start.unwrap();
        page.task();
        let outcome = jig_client::Outcome::Answered(jig_client::Answered::Jig(Answer::Refused {
            refusal: Refusal::NotOffered,
            at: None,
        }));
        page.event(crate::pages::Event::Told { told: Told::Answered { key, outcome: outcome.clone() } });
        let chats = page.pages.chats().unwrap();
        assert_eq!(chats.outcome, Some(outcome));
        assert_eq!(chats.words.as_ref(), b"Keep these words");
        assert!(chats.start.is_none());
        assert!(page.out.is_empty());
        page.act(Act::StartChat);
        assert_eq!(page.task().spec.words.bytes(), b"Keep these words");
    }
}

#[test]
fn moving_between_new_chat_and_the_list_keeps_the_start() {
    let mut page = Page::new(fixtures::chats::me(), crate::Address::NewChat);
    page.words(b"Kept words");
    page.act(crate::pages::Act::StartChat);
    let key = page.pages.chats().unwrap().start;
    assert!(key.is_some());
    let handles = (page.pages.chats().unwrap().live, page.pages.chats().unwrap().closed);
    for address in [crate::Address::Chats { filter: ChatsFilter::All }, crate::Address::NewChat] {
        page.event(crate::pages::Event::Went { address });
        let chats = page.pages.chats().unwrap();
        assert_eq!(chats.words.as_ref(), b"Kept words");
        assert_eq!(chats.start, key);
        assert_eq!((chats.live, chats.closed), handles);
    }
}
#[test]
fn a_suggested_request_takes_no_draft() {
    let mut page = Page::new(fixtures::chats::me(), crate::Address::NewChat);
    page.pages.suggest(&fixtures::env(&fixtures::limits()), page.root.client(), b"Suggestion", &mut page.out);
    let (key, start) = sent_copy(&mut page);
    assert_eq!(start.words.as_ref(), b"Suggestion");
    answer_copy(&mut page, key, made_copy());
    let address = crate::Address::Chat { task: fixtures::acts::TASK };
    assert_eq!(page.out.pop(), Some(Request::Replace { address: address.clone() }));
    page.event(crate::pages::Event::Went { address });
    let chat = page.pages.chat().unwrap();
    assert_eq!(chat.mode, crate::pages::chat::document::Mode::Chat);
    assert!(!chat.writing);
    assert!(chat.draft.is_none());
}
#[test]
fn opening_and_filtering_chats_read_no_notes() {
    let mut page = Page::new(fixtures::chats::me(), crate::Address::NewChat);
    page.event(crate::pages::Event::Went { address: crate::Address::Chats { filter: ChatsFilter::All } });
    assert!(page.out.is_empty(), "the same rows carry their documents");
    page.event(crate::pages::Event::Went { address: crate::Address::Chats { filter: ChatsFilter::Live } });
    assert!(page.out.is_empty(), "filtering has no read");
}

pub(super) use temper_fixtures::client_documents::chat_part as document_part;
fn document_line(task: u64, part: RowPart) -> TaskLine {
    let mut line = chat_line();
    line.chip.task = task;
    line.parts = List::from_boxed(Box::new([part]));
    line
}
fn no_notes(out: &mut Queue<crate::Request>) {
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Read { what: Readable::Jig(Read::Notes { .. }), .. },
                },
        } = request
        {
            panic!("chat rows must not read notes");
        }
    }
}

#[test]
fn documents_arrive_in_both_row_windows_and_leave_with_their_rows() {
    let (mut h, read) = ClosedReads::new();
    h.up(jig_client::Up::ReadDone {
        read,
        result: Readout::Jig(ReadResult::Value(ReadValue::Tasks(Box::new(TaskPage {
            ended_mark: 0,
            live: List::with_capacity(0),
            live_after: None,
            ended: EndedGroup::Rows {
                rows: List::from_boxed(Box::new([
                    document_line(8, document_part(Some(b"Ended draft"))),
                    document_line(7, document_part(None)),
                ])),
                after: None,
                cut: false,
            },
        })))),
    });
    h.live(&[document_line(4, document_part(Some(b"away-mode.md")))], 0);
    let chats = h.root.pages().chats().unwrap();
    assert_eq!(chats.documents.get(&4).unwrap().bytes(), b"away-mode.md");
    assert_eq!(chats.documents.get(&8).unwrap().bytes(), b"Ended draft");
    assert!(!chats.documents.contains_key(&7));
    no_notes(&mut h.out);
    h.live(&[], 0);
    assert!(!h.root.pages().chats().unwrap().documents.contains_key(&4));
    assert!(h.root.pages().chats().unwrap().documents.contains_key(&8));
    no_notes(&mut h.out);
}

#[test]
fn unavailable_chat_parts_wait_for_the_next_delivery_without_reads() {
    for part in [
        RowPart::Unknown,
        RowPart::NotServed(NotServed { owner: Owner::Family(temper_client_protocol_wire::FORGE) }),
        RowPart::Failed(PartFailure::Unreadable),
        document_part(None),
    ] {
        let (mut h, read) = ClosedReads::new();
        h.answer(read, 0, false);
        h.live(&[document_line(4, part)], 0);
        assert!(h.root.pages().chats().unwrap().documents.is_empty());
        no_notes(&mut h.out);
        h.live(&[document_line(4, document_part(Some(b"away-mode.md")))], 0);
        assert_eq!(h.root.pages().chats().unwrap().documents.get(&4).unwrap().bytes(), b"away-mode.md");
        h.live(&[document_line(4, document_part(None))], 0);
        assert!(
            h.root.pages().chats().unwrap().documents.is_empty(),
            "a replacement with no document clears the draft"
        );
        no_notes(&mut h.out);
    }
}

#[test]
fn chat_parts_require_the_forge_version_and_a_complete_record() {
    use temper_client_domain_forge::parts;
    let part = document_part(Some(b"away-mode.md"));
    let RowPart::Value(value) = &part else { unreachable!() };
    assert_eq!(parts::chat(&document_line(4, part.clone())).unwrap().document.unwrap().as_ref(), b"away-mode.md");
    let mut trailing = List::uncapped();
    for byte in value.bytes.iter().copied() {
        trailing.push(byte).unwrap();
    }
    trailing.push(0).unwrap();
    for value in [
        jig_client::Family { family: 99, ..value.clone() },
        jig_client::Family { version: 0, ..value.clone() },
        jig_client::Family { bytes: Box::new([]), ..value.clone() },
        jig_client::Family { bytes: trailing.into_boxed(), ..value.clone() },
    ] {
        assert!(parts::chat(&document_line(4, RowPart::Value(value))).is_none());
    }
}

#[test]
fn goal_chips_cover_only_the_newest_rows_across_both_lists() {
    use jig_client::{Down, Up};
    use skein_lib::Wall;
    use temper_client_protocol_wire::{self as wire, v1 as w};
    // Two live and two ended chats compete for the fixture's two-row window.
    const CHATS: [(u64, u64, bool); 4] = [(10, 4, false), (20, 5, true), (30, 3, true), (40, 4, false)];
    let limits = fixtures::limits();
    let (mut root, watch, read, facts) =
        open_chat_rows(fixtures::chats::me(), crate::Address::Chats { filter: ChatsFilter::All });
    let mut live = List::with_capacity(2);
    let mut closed = List::with_capacity(2);
    let mut dismissed = List::with_capacity(4);
    for (chat, at, ended) in CHATS {
        let mut row = chat_line();
        row.chip.task = chat;
        row.last_activity = Wall::from_nanos(if ended { 99 } else { at });
        row.ended_at = ended.then_some(Wall::from_nanos(at));
        if ended {
            closed.push(row).unwrap();
        } else {
            live.push(row).unwrap();
        }
        dismissed
            .push(w::PersonFact::GoalFrom(w::GoalFrom { project: fixtures::PROJECT, chat, goal: chat + 100, at: 1 }))
            .unwrap();
    }
    let mut out = Queue::uncapped();
    for up in [
        Up::ReadDone {
            read,
            result: Readout::Jig(ReadResult::Value(ReadValue::Tasks(Box::new(TaskPage {
                ended_mark: 0,
                live: List::with_capacity(0),
                live_after: None,
                ended: EndedGroup::Rows { rows: closed, after: None, cut: false },
            })))),
        },
        Up::Watched {
            watch,
            event: WatchEvent::Delivered(Delivery::Tasks(Box::new(Tasks {
                live_tail: None,
                ended_mark: 0,
                rows: live,
                more: false,
            }))),
        },
        Up::FamilyDelivered {
            watch: facts.expect("person facts watch"),
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::dismissals(&w::Dismissals { dismissed }),
            },
            digest: [0; 32],
        },
    ] {
        crate::step(&mut root, &fixtures::env(&limits), crate::Event::Client { event: Event::Up { up } }, &mut out);
    }
    let mut watched = None;
    let mut count = 0_u32;
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Open { subject: Watchable::Jig(Subject::Chips { tasks }), .. },
                },
        } = request
        {
            count += 1;
            watched = Some(tasks);
        }
    }
    assert_eq!(count, 1, "one chips watch for both lists");
    assert_eq!(watched.unwrap().as_slice(), [120, 110], "newest chat, then lower-numbered tie");
}

fn long_composer() -> Page {
    let mut me = fixtures::chats::me();
    me.words_bytes = super::composer::BOUND;
    Page::with_limits(me, crate::Address::NewChat, &super::composer::limits())
}

#[test]
fn a_kilobyte_pasted_is_sent_whole() {
    let words = super::composer::words(super::composer::BOUND);
    let mut page = long_composer();
    page.words(&words);
    assert_eq!(page.pages.chats().unwrap().words, words);
    page.act(crate::pages::Act::StartChat);
    let (key, sent) = sent_copy(&mut page);
    assert_eq!(sent.words, words);
    answer_copy(&mut page, key, made_copy());
    let chats = page.pages.chats().unwrap();
    assert!(chats.words.is_empty());
    assert_eq!(chats.beyond, 0);
}

#[test]
fn a_paste_past_the_bound_stays_and_sends_nothing() {
    for &(typed, kept, beyond, excess) in super::composer::PAST {
        let mut page = long_composer();
        page.words(&super::composer::words(typed));
        let words = super::composer::words(kept);
        page.act(crate::pages::Act::StartChat);
        assert!(page.out.is_empty());
        let chats = page.pages.chats().unwrap();
        assert!(chats.start.is_none());
        assert_eq!(chats.beyond, beyond);
        assert_eq!(chats.words, words);
        assert_eq!(crate::pages::composer::over(&chats.words, chats.beyond, super::composer::BOUND), excess);
        page.words(b"short");
        assert_eq!(page.pages.chats().unwrap().beyond, 0);
        page.act(crate::pages::Act::StartChat);
        assert_eq!(sent_copy(&mut page).1.words.as_ref(), b"short");
    }
}

#[test]
fn a_lost_closed_read_answers_empty_and_keeps_the_page() {
    let (mut root, watch, _) = opened_chats();
    crate::step(
        &mut root,
        &fixtures::env(&fixtures::limits()),
        crate::Event::Client {
            event: Event::Up {
                up: jig_client::Up::Watched {
                    watch,
                    event: WatchEvent::Delivered(Delivery::Tasks(Box::new(Tasks {
                        live_tail: None,
                        ended_mark: 0,
                        rows: List::with_capacity(0),
                        more: false,
                    }))),
                },
            },
        },
        &mut Queue::uncapped(),
    );
    let closed = root.pages().chats().unwrap().closed;
    let lost = Told::Page { handle: closed, page: Readout::Jig(ReadResult::None(ReadNone::Unreachable)) };
    crate::route::told(&mut root, &fixtures::env(&fixtures::limits()), lost.clone(), &mut Queue::uncapped());
    assert!(root.pages().chats().unwrap().known(root.client()));
    let kept = TaskPage {
        ended_mark: 0,
        live: List::with_capacity(0),
        live_after: None,
        ended: EndedGroup::Rows { rows: List::from_boxed(Box::new([chat_line()])), after: None, cut: false },
    };
    crate::route::told(
        &mut root,
        &fixtures::env(&fixtures::limits()),
        Told::Page { handle: closed, page: Readout::Jig(ReadResult::Value(ReadValue::Tasks(Box::new(kept.clone())))) },
        &mut Queue::uncapped(),
    );
    crate::route::told(&mut root, &fixtures::env(&fixtures::limits()), lost, &mut Queue::uncapped());
    let chats = root.pages().chats().unwrap();
    assert!(chats.known(root.client()));
    assert_eq!(chats.page, Some(kept));
}

#[test]
fn busy_chat_parts_keep_the_document_until_a_decoded_absence() {
    let (mut h, read) = ClosedReads::new();
    h.answer(read, 0, false);
    h.live(&[document_line(4, document_part(Some(b"away-mode.md")))], 0);
    h.live(&[document_line(4, RowPart::Failed(PartFailure::Busy))], 0);
    assert_eq!(h.root.pages().chats().unwrap().documents.get(&4).unwrap().bytes(), b"away-mode.md");
    h.live(&[document_line(4, document_part(None))], 0);
    assert!(h.root.pages().chats().unwrap().documents.is_empty());
    no_notes(&mut h.out);
}

#[test]
fn a_cut_chat_list_restores_activity_order_and_uses_parts_beyond_the_head() {
    let (mut h, closed) = ClosedReads::new();
    h.answer(closed, 0, false);
    let me = fixtures::chats::me();
    let template = jig_client::shapes::template(&me, fixtures::PROJECT, jig_client::shapes::CHAT).expect("chat way");
    let query = TaskQuery {
        parts: List::from_boxed(Box::new([
            temper_client_domain_forge::parts::asks(wire::CHAT_PART),
            temper_client_domain_forge::parts::asks(wire::CHANGE_PART),
        ])),
        project: Some(fixtures::PROJECT),
        requester: Some(Requester::Person(me.party.number)),
        root: None,
        parent: None,
        label: Some(template.label),
        phase: None,
        executor: None,
        tracked: None,
        work_roots: false,
        order: QueryOrder::Activity,
    };
    let mut head = chat_line();
    head.last_activity = skein_lib::Wall::from_nanos(10);
    let mut newest = head.clone();
    newest.last_activity = skein_lib::Wall::from_nanos(20);
    newest.chip.task += 2;
    newest.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::chat_part(Some(b"at the tail"))]));
    let mut tied = newest.clone();
    tied.chip.task -= 1;
    let mut old = head.clone();
    old.chip.task += 3;
    old.last_activity = skein_lib::Wall::EPOCH;
    let head = [head];
    h.up(jig_client::Up::Watched { watch: h.watch, event: WatchEvent::Delivered(live_lists::cut(&head, 7, 0)) });
    assert!(!h.root.pages().chats().unwrap().known(h.root.client()));
    for (phase, after, continuation, rows) in [
        (PhaseClass::Working, None, Some(live_lists::cursor()), &head[..]),
        (PhaseClass::Working, Some(live_lists::cursor()), None, core::slice::from_ref(&old)),
        (PhaseClass::Waiting, None, None, core::slice::from_ref(&newest)),
        (PhaseClass::Held, None, None, core::slice::from_ref(&tied)),
        (PhaseClass::Closing, None, None, &[]),
    ] {
        let reads = live_lists::task_reads(&mut h.out);
        let read = live_lists::live_read(&reads, &query, phase, after.as_ref());
        h.up(jig_client::Up::ReadDone {
            read,
            result: Readout::Jig(ReadResult::Value(live_lists::page(rows, continuation))),
        });
    }
    assert!(live_lists::task_reads(&mut h.out).is_empty());
    let chats = h.root.pages().chats().unwrap();
    assert!(chats.known(h.root.client()));
    assert_eq!(chats.documents.get(&newest.chip.task).unwrap().bytes(), b"at the tail");
    assert_eq!(chats.live(h.root.client()).unwrap().as_slice(), &[tied, newest, head[0].clone(), old]);
}
