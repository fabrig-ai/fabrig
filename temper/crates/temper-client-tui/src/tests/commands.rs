//! The TUI's offered commands (temper/docs/design/client/tui/pages/README.md, 2).
use super::fixtures as f;
use jig_client::contract as c;
use skein_lib::List;
use temper_client_domain::{self as d, Address, Domain, Event, Place, pages::terminal::Command};

fn text(bytes: &[u8]) -> c::Text {
    c::Text::new(bytes.into(), 32).unwrap()
}
pub(super) fn model() -> c::MeModel {
    c::MeModel {
        new_until: None,
        number: 1,
        source: c::ModelSource::Stock,
        estimated: false,
        name: text(b"model"),
        provider: None,
        window: 8192,
        output: 1024,
        efforts: List::from_boxed(Box::new([text(b"high")])),
        effort: Some(text(b"high")),
        prices: c::ModelPrices { input: 0, cached: 0, cache_write: None, output: 0, unit: 1 },
        description: None,
        shown: None,
        accounts: List::from_boxed(Box::new([1])),
        picker: true,
        speeds: List::with_capacity(0),
        speed: None,
    }
}
fn speed(name: &[u8]) -> c::SettingSpeed {
    c::SettingSpeed {
        name: text(name),
        also: List::with_capacity(0),
        input_price: 0,
        cached_price: 0,
        cache_write_price: None,
        output_price: 0,
    }
}
fn template(number: u32) -> c::Template {
    c::Template {
        cadence: None,
        name: None,
        number,
        shown: c::DocumentText::complete(text(b"Chat")),
        executor: c::TemplateExecutor::Charter(1),
        contract: c::TaskContractDocument::Report { words: 32 },
        shallower: 1,
        budget: c::TemplateBudget::AsAllowed { cap: None },
        deadline: c::TemplateDeadline::None,
        tracked: None,
        flags: c::TaskFlags {
            ended_by: c::EndedBy::Result,
            conversation: true,
            listed: false,
            retention: c::Retention::Kept,
        },
        label: 7,
        grace: None,
        llm: None,
        resources: List::with_capacity(0),
    }
}
pub(super) fn launchpad_with_speeds() -> Domain {
    root_with(true, true, false, false, false, true, Speeds::Changeable)
}

/// The chosen model's speeds, and whether the chat's choice can change.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Speeds {
    None,
    Changeable,
    /// Declared, on a chat whose task offers no amendment.
    Fixed,
}
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "a row supplies the project, picker, chat, delegate and draft facts"
)]
fn root(project: bool, picker: bool, chat: bool, delegate: bool, draft: bool, efforts: bool) -> Domain {
    root_with(project, picker, chat, delegate, draft, efforts, Speeds::None)
}
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "a row supplies the project, picker, chat, delegate and draft facts"
)]
#[expect(
    clippy::too_many_lines,
    reason = "one fixture supplies the chat owner and its draft through their public events"
)]
fn root_with(
    project: bool,
    picker: bool,
    chat: bool,
    delegate: bool,
    draft: bool,
    efforts: bool,
    speeds: Speeds,
) -> Domain {
    let mut me = f::me(if project { &[b"Demo"] } else { &[] });
    if let Some(project) = me.projects.get_mut(0) {
        project.templates = List::from_boxed(Box::new([template(1), template(5)]));
        if picker {
            project.defaults = super::foot::model_defaults();
            let mut model = model();
            if !efforts {
                model.efforts.clear();
                model.effort = None;
            }
            if speeds != Speeds::None {
                model.speeds = List::from_boxed(Box::new([speed(b"fast"), speed(b"ultrafast")]));
            }
            project.models = List::from_boxed(Box::new([model]));
        }
    }
    if project && !picker {
        // The browser offers connecting this provider; the TUI needs a model to choose.
        me.providers = List::from_boxed(Box::new([c::ProviderOffer {
            provider: 1,
            name: c::DocumentText::complete(text(b"Provider")),
            key_bytes: 256,
            sign_in: false,
            key: true,
            programs: List::with_capacity(0),
            programs_cut: false,
            none: false,
            signed_in_plan: false,
            manage_usage: None,
        }]));
    }
    let (mut root, _) = f::live(Some(me));
    let address = if chat {
        Address::Chat { task: 9 }
    } else if project {
        Address::Home { project: 1 }
    } else {
        Address::Inbox { filter: d::address::Filter::ALL }
    };
    let mut out = f::event(&mut root, Event::Went { place: Place::Address(address) });
    if chat {
        let mut task_watch = None;
        for _ in 0..out.len() {
            if let Some(d::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Open {
                                watch,
                                subject: jig_client::Watchable::Jig(c::Subject::Task { task: 9 }),
                                ..
                            },
                    },
            }) = out.pop()
            {
                task_watch = Some(watch);
            }
        }
        let link = jig_client_protocol_link::Limits::new(f::limits().client.domain, 8).unwrap();
        let mut task =
            jig_client_protocol_link::translate::documents::task(jig_client_test_records::task_record(), &link)
                .unwrap();
        task.chip.task = 9;
        task.project = 1;
        task.label = 7;
        task.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: None, kind: None };
        task.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
        task.chip.phase = c::Phase::Active;
        task.flags.conversation = true;
        task.result = None;
        task.requester = c::Requester::Person(73);
        task.delegates = List::with_capacity(1);
        if delegate {
            let mut chip = task.chip.clone();
            chip.task = 10;
            task.delegates.push(c::LiveDelegate { chip, takeover_budget: 0 }).unwrap();
        }
        let stop = c::Offered { act: c::ActKind::Stop, admission: c::Admission::Allowed, effect: None };
        let cancel = c::Offered { act: c::ActKind::Cancel, admission: c::Admission::Allowed, effect: None };
        task.acts = if speeds == Speeds::Fixed {
            List::from_boxed(Box::new([stop, cancel]))
        } else {
            let amend = c::Offered { act: c::ActKind::Amend, admission: c::Admission::Allowed, effect: None };
            List::from_boxed(Box::new([amend, stop, cancel]))
        };
        task.llm = Some(c::LlmChoice {
            account: Some(1),
            main: Some(c::ModelEffort { model: text(b"model"), effort: Some(text(b"high")), speed: None }),
            subagents: Some(List::with_capacity(0)),
            later: None,
        });
        let mut out = f::client(
            &mut root,
            jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: task_watch.expect("chat watch"),
                    event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task))),
                },
            },
        );
        if draft {
            for _ in 0..out.len() {
                if let Some(d::Request::Unlinked {
                    request:
                        jig_client::UnlinkedRequest::Down {
                            down:
                                jig_client::Down::Read {
                                    read,
                                    what: jig_client::Readable::Jig(c::Read::Notes { scope, .. }),
                                },
                        },
                }) = out.pop()
                {
                    let rows = List::from_boxed(Box::new([c::Note {
                        number: 1,
                        revision: c::Revision { value: 1 },
                        scope,
                        description: c::DocumentText::complete(text(b"Draft")),
                        body: c::DocumentText::complete(text(b"Write this up")),
                        writer: c::NoteAuthor::Task { task: 9, attempt: 1 },
                        tasks: List::with_capacity(0),
                        changed: None,
                        acts: List::with_capacity(0),
                        cut: false,
                    }]));
                    f::client(
                        &mut root,
                        jig_client::Event::Up {
                            up: jig_client::Up::ReadDone {
                                read,
                                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(Box::new(
                                    c::NotePage { rows, before: None, after: None, cut: false },
                                )))),
                            },
                        },
                    );
                }
            }
        }
    }
    root
}

#[test]
fn the_tui_offers_its_commands() {
    use Command::{Close, Draft, Effort, Exit, Help, Model, New, Pause, StartOver};
    let words = f::words();
    let mut failures = List::with_capacity(9);
    for (name, project, picker, chat, delegate, draft, efforts, want) in [
        ("launchpad picker", true, true, false, false, false, true, &[Model, Effort, New, Help, Exit][..]),
        ("launchpad no efforts", true, true, false, false, false, false, &[Model, New, Help, Exit][..]),
        ("launchpad no picker", true, false, false, false, false, true, &[New, Help, Exit][..]),
        ("no project", false, false, false, false, false, true, &[Help, Exit][..]),
        (
            "chat write-up refused",
            true,
            true,
            true,
            false,
            false,
            true,
            &[Model, Effort, Pause, Close, New, Help, Exit][..],
        ),
        ("chat", true, true, true, false, false, true, &[Model, Effort, Pause, Close, New, Help, Exit][..]),
        ("chat delegate", true, true, true, true, false, true, &[Model, Effort, Pause, New, Help, Exit][..]),
        (
            "chat draft",
            true,
            true,
            true,
            false,
            true,
            true,
            &[Model, Effort, Pause, Close, StartOver, New, Help, Exit][..],
        ),
        ("chat draft delegate", true, true, true, true, true, true, &[Model, Effort, Pause, New, Help, Exit][..]),
    ] {
        let mut root = root(project, picker, chat, delegate, draft, efforts);
        if name == "chat write-up refused" {
            f::event(
                &mut root,
                Event::Act {
                    action: d::Action::Pages(d::pages::Act::Terminal(d::pages::terminal::Act::Run { command: Draft })),
                },
            );
            assert!(!root.pages().chat().unwrap().writing, "Message is not offered");
        }
        let task = if let Some(chat) = root.pages().chat() { chat.task(root.client()) } else { None };
        if chat {
            assert!(temper_client_view_parts::shared::offered(&root, task, Close), "{name}");
        }
        if draft {
            assert!(root.pages().chat().unwrap().draft.is_some());
            assert!(temper_client_view_parts::shared::offered(&root, task, Draft));
            assert!(temper_client_view_parts::shared::offered(&root, task, Command::Font));
        }
        let found = crate::offered(&root, &words);
        if found.as_ref() != want {
            failures.push((name, found)).unwrap();
        }
    }
    own_commands(&words);
    project_offers();
    front_commands(&words);
    assert!(failures.is_empty(), "command rows: {failures:?}");
}

#[test]
fn speed_is_offered_after_effort_while_the_chosen_model_has_speeds() {
    use Command::{Close, Effort, Exit, Help, Model, New, Pause, Speed};
    let words = f::words();
    for (name, chat, speeds, want) in [
        ("launchpad speeds", false, Speeds::Changeable, &[Model, Effort, Speed, New, Help, Exit][..]),
        ("launchpad no speeds", false, Speeds::None, &[Model, Effort, New, Help, Exit][..]),
        ("chat speeds", true, Speeds::Changeable, &[Model, Effort, Speed, Pause, Close, New, Help, Exit][..]),
        ("chat no speeds", true, Speeds::None, &[Model, Effort, Pause, Close, New, Help, Exit][..]),
        ("chat fixed", true, Speeds::Fixed, &[Pause, Close, New, Help, Exit][..]),
    ] {
        let mut root = root_with(true, true, chat, false, false, true, speeds);
        assert_eq!(crate::offered(&root, &words).as_ref(), want, "{name}");
        f::event(
            &mut root,
            Event::Act {
                action: d::Action::Pages(d::pages::Act::Terminal(d::pages::terminal::Act::Run { command: Help })),
            },
        );
        let notes = crate::view::foot::read_notes(&root, &crate::Tui::new(f::ADDRESS), &words);
        let mut help = None;
        for line in &notes.lines {
            if line.starts_with(b"/speed ") {
                help = Some(line.as_ref());
            }
        }
        let offered = want.contains(&Speed);
        assert_eq!(help.is_some(), offered, "{name}: help lists /speed where it is offered");
        if let Some(line) = help {
            assert!(line.ends_with(b" Change the speed"), "{name}: {line:?}");
        }
    }
    let talk = super::chat::talk_root("open");
    assert!(!crate::offered(&talk, &words).contains(&Speed), "a talk offers none of a chat's own");
}

fn open_model_list(root: &mut Domain) -> crate::view::foot::Foot {
    f::event(
        root,
        Event::Act {
            action: d::Action::Pages(d::pages::Act::Terminal(d::pages::terminal::Act::Run { command: Command::Model })),
        },
    );
    crate::view::foot::read(root, &crate::Tui::new(f::ADDRESS), &f::words(), f::NOW)
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test reads the terminal's complete option list")]
fn slash_model_lists_only_the_account_after_a_run() {
    use temper_client_view_kit::choice::chat_picker_fixture;
    for (ran, expected) in [
        (false, &[b"Opus 5.5 (current)".as_slice(), b"Haiku 5.5", b"Opus 5.5", b"Haiku 5.5", b"GPT-6.1 Sol"][..]),
        (true, &[b"Opus 5.5 (current)".as_slice(), b"Haiku 5.5"][..]),
    ] {
        let (mut root, _) = chat_picker_fixture(ran);
        let list = open_model_list(&mut root).list.unwrap();
        let names = list.items.iter().map(|item| item.name.as_ref()).collect::<Box<[_]>>();
        assert_eq!(
            (list.head.as_deref(), names.as_ref()),
            (Some(b"Model. A change applies from the next turn.".as_slice()), expected)
        );
    }
}

fn parked_state(root: &Domain) -> Box<[u8]> {
    let task = root.pages().chat().unwrap().task(root.client()).unwrap();
    let me = root.pages().me(root.client()).unwrap();
    temper_client_view_parts::common::chats::status_words(
        &task.chip,
        (&task.waits_on, None, task.run_wait.as_ref()),
        (task.project, task.requester),
        Some(&task.wake),
        me,
        f::words().view(),
    )
    .1
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test locates a bound option and counts its outgoing sends")]
fn a_parked_chats_model_and_effort_only_amend_its_choice() {
    use jig_client::{Answered, Ask, Down, UnlinkedRequest, Up};
    use temper_client_view_kit::choice::{PICKER_ACCOUNT, PICKER_CHAT, chat_picker_fixture, delivered};
    let (mut root, watch) = chat_picker_fixture(true);
    let mut task = root.pages().chat().unwrap().task(root.client()).unwrap().clone();
    let before = parked_state(&root);
    let list = open_model_list(&mut root).list.unwrap();
    let item = list.items.iter().find(|item| item.name.as_ref() == b"Haiku 5.5").unwrap();
    let crate::Event::Act { act } = item.event.clone() else { panic!("a model option binds a page act") };
    let mut out = f::event(&mut root, Event::Act { action: d::Action::Pages(act) });
    let efforts = crate::view::foot::read(&root, &crate::Tui::new(f::ADDRESS), &f::words(), f::NOW).list.unwrap();
    let low = efforts.items.iter().find(|item| item.name.as_ref() == b"low").unwrap();
    let crate::Event::Act { act } = low.event.clone() else { panic!("an effort option binds a page act") };
    let mut effort = f::event(&mut root, Event::Act { action: d::Action::Pages(act) });
    while let Some(request) = effort.pop() {
        out.push(request);
    }
    let mut stored = f::client(&mut root, jig_client::Event::Stored);
    while let Some(request) = stored.pop() {
        out.push(request);
    }
    let mut sends = skein_lib::Queue::uncapped();
    while let Some(request) = out.pop() {
        if let d::Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Send { attempt, request, .. } } } =
            request
        {
            sends.push((attempt, request));
        }
    }
    let sends = sends.into_boxed();
    let [(attempt, Ask::Jig(ask))] = sends.as_ref() else { panic!("one jig ask: {sends:?}") };
    let mut choice = task.llm.take().unwrap();
    choice.main.as_mut().unwrap().model = text(b"claude-haiku-5-5");
    choice.main.as_mut().unwrap().effort = Some(text(b"low"));
    choice.account = Some(PICKER_ACCOUNT);
    assert_eq!(
        ask.as_ref(),
        &c::Ask::Amend {
            project: task.project,
            task: PICKER_CHAT,
            revision: Some(task.spec_revision),
            change: Box::new(c::Amendment {
                cadence: None,
                llm: Some(choice.clone()),
                name: None,
                addressed: None,
                spec: None,
                wake: None,
                dependencies: None,
                authority: None,
                instructions: None,
                tracked: None,
            }),
            reason: text(b"Change next run"),
        }
    );
    let pending = parked_state(&root);
    f::event(
        &mut root,
        Event::Act { action: d::Action::Pages(d::pages::Act::Terminal(d::pages::terminal::Act::Dismiss)) },
    );
    assert_eq!(super::foot::quiet_left(&root).as_ref(), "● Live · Shop · Claude Haiku 5.5 · low · Personal".as_bytes());
    f::client(
        &mut root,
        jig_client::Event::Up {
            up: Up::Answer {
                attempt: *attempt,
                envelope: skein_lib::RequestEnvelope::Final,
                why: None,
                answer: Some(Answered::Jig(c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::Amended {
                    task: PICKER_CHAT,
                })))),
            },
        },
    );
    task.llm = Some(choice);
    delivered(&mut root, watch, c::Delivery::Task(Box::new(task)));
    let after = parked_state(&root);
    assert_eq!([before.as_ref(), pending.as_ref(), after.as_ref()], [b"waiting on your words".as_slice(); 3]);
}

fn front_commands(words: &crate::words::Words) {
    let all_front = ["/ask", "/new", "/web", "/sign-in", "/theme", "/help", "/log", "/quit"];
    let all_other = ["/ask", "/new", "/web", "/theme", "/help", "/quit"];
    for (name, front, prefix, active, expected) in [
        ("in front", true, "/", None, all_front.as_slice()),
        ("log prefix", true, "/l", Some("/log"), all_front.as_slice()),
        ("q prefix", false, "/q", Some("/quit"), all_other.as_slice()),
        ("qu prefix", false, "/qu", Some("/quit"), all_other.as_slice()),
        ("old browser command", true, "/open", None, &[][..]),
        ("sign in out of front", false, "/sign-in", None, &[][..]),
        ("exit prefix", false, "/ex", None, &[][..]),
        ("exi prefix", false, "/exi", None, &[][..]),
        ("exit alias", false, "/exit", None, &[][..]),
        ("out of front", false, "/", None, all_other.as_slice()),
        ("log out of front", false, "/l", None, &[][..]),
    ] {
        let mut root = root(true, false, false, false, false, false);
        f::event(
            &mut root,
            Event::Act { action: d::Action::Pages(d::pages::Act::ChatWords { words: prefix.as_bytes().into() }) },
        );
        let mut tui = crate::Tui::new(f::ADDRESS);
        if front {
            tui.step(crate::Told::Front {
                set_up: false,
                box_log: Box::default(),
                site: b"fabrig.ai".as_slice().into(),
            });
            tui.step(crate::Told::Stage { stage: crate::BoxStage::Running, at: f::NOW });
            tui.step(super::front::printed_link());
        }
        let part = crate::view::foot::read(&root, &tui, words, f::NOW);
        let items = match &part.list {
            Some(list) => list.items.as_ref(),
            None => &[][..],
        };
        assert_eq!(items.len(), expected.len(), "{name}");
        for (item, expected) in items.iter().zip(expected) {
            assert_eq!(item.name.as_ref(), expected.as_bytes(), "{name}");
            assert_eq!(item.disabled, active.is_some() && active != Some(*expected), "{name}: {expected}");
            if *expected == "/log" {
                assert_eq!(item.words.as_ref(), b"The box's recent log");
                assert_eq!(item.event, crate::Event::Log);
            }
            if *expected == "/quit" {
                assert_eq!(
                    item.words.as_ref(),
                    if front { b"Close temper and stop the box".as_slice() } else { b"Close temper".as_slice() }
                );
            }
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test compares the rendered command rows in order")]
fn a_prefix_keeps_all_offered_command_rows() {
    use skein_ui::{Role, State};
    let mut root = super::launchpad::home_read(Some(true), &[], false, None);
    let tui = crate::Tui::new(f::ADDRESS);
    let [whole, narrowed] = [b"/".as_slice(), b"/w"].map(|prefix| {
        f::event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::ChatWords { words: prefix.into() }) });
        let mut view = f::view();
        f::build(&mut view, &tui, &root);
        view
    });
    let mut before = whole.tree().nodes().iter().filter(|node| node.role == Role::MenuItem);
    let mut open = false;
    for node in narrowed.tree().nodes().iter().filter(|node| node.role == Role::MenuItem) {
        assert_eq!(node.name, before.next().expect("command in the whole list").name);
        let matches = node.name.as_deref() == Some(b"/web");
        open |= matches;
        assert_eq!(node.states.as_slice().contains(&State::Disabled), !matches, "{:?}", node.name);
        assert_eq!(node.styles.as_slice(), [if matches { crate::look::COMMAND } else { crate::look::FAINT }]);
    }
    assert!(open, "only /web matches");
    assert!(before.next().is_none(), "every offered command keeps its row");
}

fn project_offers() {
    use crate::{Own, Tui};
    const HELLO: u32 = 1;
    const TASK: u64 = 9;
    let tui = Tui::new(f::ADDRESS);
    for (names, address, offered) in [
        (&[b"Hello".as_slice(), b"Demo"][..], Address::Home { project: HELLO }, true),
        (&[b"Hello".as_slice()][..], Address::Home { project: HELLO }, false),
        (&[b"Hello".as_slice(), b"Demo"][..], Address::Chat { task: TASK }, false),
        (&[b"Hello".as_slice(), b"Demo"][..], Address::Talk { project: HELLO, task: TASK }, false),
        (&[][..], Address::Inbox { filter: d::address::Filter::ALL }, false),
    ] {
        let (mut root, _) = f::live(Some(f::me(names)));
        f::event(&mut root, Event::Went { place: Place::Address(address.clone()) });
        assert_eq!(crate::offered_own(&root, &tui).contains(&Own::Project), offered, "{address:?} {names:?}");
    }
}

#[expect(clippy::disallowed_methods, reason = "command rows inspect help names, padding and key order")]
#[expect(clippy::too_many_lines, reason = "one table checks commands, their availability, bindings and help")]
fn own_commands(words: &crate::words::Words) {
    use crate::{Own, Told, Tui};
    for (name, brief, needs, prefix, chat, project, front, expected) in [
        (
            "brief and need",
            true,
            true,
            "/",
            false,
            true,
            false,
            &["/ask", "/model", "/effort", "/new", "/web", "/theme", "/help", "/quit"][..],
        ),
        (
            "neither",
            false,
            false,
            "/",
            false,
            true,
            false,
            &["/ask", "/new", "/project", "/web", "/theme", "/help", "/quit"][..],
        ),
        ("c prefix", true, true, "/c", false, true, false, &[][..]),
        ("p prefix with two projects", true, false, "/p", false, true, false, &["/project"][..]),
        ("b prefix", true, true, "/b", false, true, false, &[][..]),
        ("no brief yet", false, true, "/b", false, true, false, &[][..]),
        ("n prefix", true, false, "/n", false, true, false, &["/new"][..]),
        ("no needs command", true, false, "/nee", false, true, false, &[][..]),
        (
            "chat",
            false,
            true,
            "/",
            true,
            true,
            false,
            &["/pause", "/close", "/new", "/web", "/rename", "/theme", "/help", "/quit"][..],
        ),
        ("no project", false, false, "/", false, false, false, &["/theme", "/help", "/quit"][..]),
        (
            "welcome",
            false,
            false,
            "/",
            false,
            false,
            true,
            &["/sign-in", "/web", "/theme", "/help", "/log", "/quit"][..],
        ),
        (
            "front",
            true,
            true,
            "/",
            false,
            true,
            true,
            &["/ask", "/new", "/project", "/web", "/sign-in", "/theme", "/help", "/log", "/quit"][..],
        ),
    ] {
        let mut root = if name == "brief and need" {
            super::foot::walk_root(true)
        } else if !project {
            root(false, false, false, false, false, false)
        } else if chat {
            root(true, false, true, false, false, false)
        } else {
            super::launchpad::home_read(Some(brief), &[], needs, None)
        };
        let action = if chat {
            d::pages::Act::MessageWords { words: prefix.as_bytes().into() }
        } else {
            d::pages::Act::ChatWords { words: prefix.as_bytes().into() }
        };
        f::event(&mut root, Event::Act { action: d::Action::Pages(action) });
        let mut tui = Tui::new(f::ADDRESS);
        if front {
            tui.step(Told::Front { set_up: false, box_log: Box::default(), site: b"fabrig.ai".as_slice().into() });
            tui.step(Told::Stage { stage: crate::BoxStage::Running, at: f::NOW });
            tui.step(super::front::printed_link());
        }
        if !project {
            tui.step(Told::CommandWords { value: prefix.as_bytes().into() });
        }
        let part = crate::view::foot::read(&root, &tui, words, f::NOW);
        let items = match &part.list {
            Some(list) => list.items.as_ref(),
            None => &[],
        };
        assert_eq!(items.iter().filter(|item| !item.disabled).count(), expected.len(), "{name}: {items:?}");
        assert_eq!(part.list.is_none(), expected.is_empty(), "{name}");
        for (item, expected) in items.iter().filter(|item| !item.disabled).zip(expected) {
            assert_eq!(item.name.as_ref(), expected.as_bytes(), "{name}");
            for (own, description) in [
                (Own::Ask, "Ask temper"),
                (Own::Project, "Open another project"),
                (Own::Web, "Open this on the web"),
                (Own::Rename, "Rename this chat"),
                (Own::SignIn, "Sign in to temper in your browser"),
                (Own::Theme, "Auto, light or dark"),
            ] {
                if own.name() == expected.as_bytes() {
                    assert_eq!(item.event, crate::Event::Own { command: own }, "{name}");
                    assert_eq!(item.words.as_ref(), description.as_bytes(), "{name}");
                }
            }
        }
        f::event(
            &mut root,
            Event::Act {
                action: d::Action::Pages(d::pages::Act::Terminal(d::pages::terminal::Act::Run {
                    command: Command::Help,
                })),
            },
        );
        let notes = crate::view::foot::read_notes(&root, &tui, words);
        let mut names = List::with_capacity(16);
        for line in &notes.lines {
            if line.starts_with(b"/") {
                names.push(line.split(|b| *b == b' ').next().unwrap()).unwrap();
            }
        }
        // Help and the standing list keep every offered command, in the same order.
        if part.list.is_some() {
            assert_eq!(usize::try_from(names.len()).unwrap(), items.len(), "help {name}");
            for (found, item) in names.iter().zip(items) {
                assert_eq!(*found, item.name.as_ref(), "help {name}");
            }
        }
        assert!(!notes.lines.iter().any(|line| line.as_ref() == b"n walks what needs you"), "help {name}");
        if name == "brief and need" {
            for line in [b"/ask     Ask temper".as_slice(), b"/web     Open this on the web"] {
                assert!(notes.lines.iter().any(|found| found.as_ref() == line), "help padding and words: {line:?}");
            }
            assert!(notes.lines.iter().any(|line| line.as_ref() == b"? shows the keys"));
        }
    }
    let mut root = root(true, true, false, false, false, true);
    f::event(
        &mut root,
        Event::Act { action: d::Action::Pages(d::pages::Act::ChatWords { words: b"/".as_slice().into() }) },
    );
    let part = crate::view::foot::read(&root, &Tui::new(f::ADDRESS), words, f::NOW);
    let list = part.list.unwrap();
    let expected = ["/ask", "/model", "/effort", "/new", "/web", "/theme", "/help", "/quit"];
    for (item, expected) in list.items.iter().zip(expected) {
        assert_eq!(item.name.as_ref(), expected.as_bytes());
    }
    assert_eq!(list.items.len(), expected.len());
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test locates command and help rows by name")]
fn rename_follows_open_only_on_a_renamable_chat() {
    use super::foot::{TaskState, root_state};
    use crate::{Own, Tui, view::foot};
    let words = f::words();
    let tui = Tui::new(f::ADDRESS);
    for (state, offered) in [(Some(TaskState::Idle), true), (Some(TaskState::Ended), false), (None, false)] {
        let mut root = match state {
            Some(state) => root_state(true, true, true, false, false, state),
            None => super::chat::talk_root("open"),
        };
        f::event(
            &mut root,
            Event::Act { action: d::Action::Pages(d::pages::Act::MessageWords { words: b"/".as_slice().into() }) },
        );
        let part = foot::read(&root, &tui, &words, f::NOW);
        let items = part.list.expect("commands under slash").items;
        let open = items.iter().position(|item| item.name.as_ref() == b"/web").expect("open is offered");
        let following = items.get(open.checked_add(1).unwrap()..).unwrap();
        if offered {
            assert_eq!(following[0].name.as_ref(), b"/rename");
            assert_eq!(following[0].words.as_ref(), b"Rename this chat");
            assert_eq!(following[0].event, crate::Event::Own { command: Own::Rename });
            assert_eq!(following[1].name.as_ref(), b"/theme");
        } else {
            assert!(!items.iter().any(|item| item.name.as_ref() == b"/rename"));
        }
        f::event(
            &mut root,
            Event::Act {
                action: d::Action::Pages(d::pages::Act::Terminal(d::pages::terminal::Act::Run {
                    command: Command::Help,
                })),
            },
        );
        assert_eq!(
            foot::read_notes(&root, &tui, &words).lines.iter().any(|line| line.starts_with(b"/rename")),
            offered
        );
    }
}

#[test]
fn commands_before_landing_match_their_help() {
    use crate::{BoxStage, Local, Own, Told, Tui};
    let words = f::words();
    for (name, front, set_up, stage) in [
        ("downloading", true, false, BoxStage::Fetching { done: 1, total: None }),
        ("running welcome", true, false, BoxStage::Running),
        ("starting", true, true, BoxStage::Starting),
        ("connecting", false, false, BoxStage::Finding),
        ("project without me", false, false, BoxStage::Finding),
    ] {
        let mut root = match name {
            "running welcome" => f::live(None).0,
            "project without me" => {
                let mut home = root(true, true, false, false, false, true);
                f::client(&mut home, jig_client::Event::Unwatch { handle: d::pages::me_handle() });
                assert!(home.pages().project().is_some(), "the project survives an unread me");
                home
            }
            _ => f::signed_out(),
        };
        let mut tui = Tui::new(f::ADDRESS);
        if front {
            tui.step(Told::Front { set_up, box_log: Box::default(), site: Box::default() });
            tui.step(Told::Stage { stage, at: f::NOW });
        }
        tui.step(Told::Local { local: Local::Signing });
        assert!(crate::landing(&root), "{name}");
        assert!(!crate::sign_in_drawn(&root, &tui), "{name}");
        assert_eq!(crate::offered(&root, &words).as_ref(), &[Command::Help, Command::Exit], "{name}");
        assert_eq!(crate::offered_own(&root, &tui).as_ref(), &[Own::Theme], "{name}");
        check_startup_commands(&mut root, &mut tui, &words, name, front);
    }
}

fn check_startup_commands(
    root: &mut Domain,
    tui: &mut crate::Tui,
    words: &crate::words::Words,
    name: &str,
    front: bool,
) {
    use crate::view::foot;
    let theme = (b"/theme".as_slice(), b"Auto, light or dark".as_slice());
    let help = (b"/help".as_slice(), b"Commands and keys".as_slice());
    let log = (b"/log".as_slice(), b"The box's recent log".as_slice());
    let quit = (b"/quit".as_slice(), if front { b"Close temper and stop the box".as_slice() } else { b"Close temper" });
    let all_front = [theme, help, log, quit];
    let all_other = [theme, help, quit];
    let all = if front { all_front.as_slice() } else { all_other.as_slice() };
    for (prefix, active, expected) in [
        (b"/".as_slice(), None, all),
        (b"/l", Some(log.0), if front { all } else { &[] }),
        (b"/q", Some(quit.0), all),
        (b"/w", None, &[]),
        (b"/n", None, &[]),
        (b"/e", None, &[]),
        (b"/exit", None, &[]),
        (b"/x", None, &[]),
        (b"/theme x", None, &[]),
    ] {
        if root.pages().chats().is_some() {
            f::event(root, Event::Act { action: d::Action::Pages(d::pages::Act::ChatWords { words: prefix.into() }) });
        } else {
            tui.step(crate::Told::CommandWords { value: prefix.into() });
        }
        let part = foot::read(root, tui, words, f::NOW);
        if expected.is_empty() {
            assert!(part.list.is_none(), "{name}: {prefix:?}");
        } else {
            let items = part.list.expect("command list").items;
            assert_eq!(items.len(), expected.len(), "{name}: {prefix:?}");
            for (item, (command, description)) in items.iter().zip(expected) {
                assert_eq!(item.name.as_ref(), *command, "{name}: {prefix:?}");
                assert_eq!(item.words.as_ref(), *description, "{name}: {prefix:?}");
                assert_eq!(item.disabled, active.is_some() && active != Some(*command), "{name}: {prefix:?}");
            }
        }
    }
    f::event(
        root,
        Event::Act {
            action: d::Action::Pages(d::pages::Act::Terminal(d::pages::terminal::Act::Run { command: Command::Help })),
        },
    );
    let notes = foot::read_notes(root, tui, words);
    let mut lines = notes.lines.iter();
    for (command, description) in all {
        let line = lines.next().expect("help command line");
        assert_eq!(line.get(..command.len()), Some(*command), "{name}");
        let padding = 8_usize.checked_sub(command.len()).expect("the longest command is six bytes");
        assert_eq!(line.get(command.len()..8), b"    ".get(..padding), "{name}: padding");
        assert_eq!(line.get(8..), Some(*description), "{name}");
    }
    for key in [
        Some(b"Enter sends".as_slice()),
        Some(b"Tab completes a command"),
        root.pages().project().is_some().then_some(b"? shows the keys"),
        root.pages().project().is_some().then_some(b"5 opens Config, your preferences"),
        Some(b"PgUp and PgDn read back"),
        Some(b"Esc closes a list"),
        Some(if front { b"Ctrl+C closes temper and stops the box" } else { b"Ctrl+C closes temper" }),
    ]
    .into_iter()
    .flatten()
    {
        assert_eq!(lines.next().expect("help key line").as_ref(), key, "{name}");
    }
    assert_eq!(lines.next(), None, "{name}");
}

#[test]
fn theme_is_own_on_every_screen() {
    for (name, project, chat, signed_out, front) in [
        ("project", true, false, false, false),
        ("chat", true, true, false, false),
        ("no project", false, false, false, false),
        ("signed out", false, false, true, false),
        ("welcome signing in", false, false, true, true),
        ("welcome signed in", false, false, false, true),
    ] {
        let mut root = if signed_out { f::signed_out() } else { root(project, false, chat, false, false, false) };
        let words = f::words();
        let mut tui = crate::Tui::new(f::ADDRESS);
        if front {
            tui.step(crate::Told::Front {
                set_up: false,
                box_log: Box::default(),
                site: b"fabrig.ai".as_slice().into(),
            });
            tui.step(crate::Told::Local { local: crate::Local::Signing });
        }
        tui.step(crate::Told::CommandWords { value: b"/".as_slice().into() });
        assert!(!crate::offered(&root, &words).contains(&Command::Theme), "{name}");
        assert!(crate::offered_own(&root, &tui).contains(&crate::Own::Theme), "{name}");
        if crate::sign_in_drawn(&root, &tui) {
            assert!(crate::view::foot::read(&root, &tui, &words, f::NOW).list.is_none(), "{name}");
            continue;
        }
        let action = if root.pages().chat().is_some() {
            d::pages::Act::MessageWords { words: b"/".as_slice().into() }
        } else {
            d::pages::Act::ChatWords { words: b"/".as_slice().into() }
        };
        f::event(&mut root, Event::Act { action: d::Action::Pages(action) });
        let Some(list) = crate::view::foot::read(&root, &tui, &words, f::NOW).list else {
            panic!("{name}: command list missing");
        };
        let items = list.items;
        let mut theme = None;
        for (index, item) in items.iter().enumerate() {
            if item.name.as_ref() == b"/theme" {
                theme = Some(index);
            }
        }
        let index = theme.expect("theme offered");
        assert_eq!(items[index].words.as_ref(), b"Auto, light or dark", "{name}");
        assert_eq!(items[index].event, crate::Event::Own { command: crate::Own::Theme }, "{name}");
        assert_eq!(items[index + 1].name.as_ref(), b"/help", "{name}");
        if index > 0 {
            assert_eq!(items[index - 1].name.as_ref(), if chat { b"/rename".as_slice() } else { b"/web" }, "{name}");
        }
    }
}

#[test]
fn each_offered_command_has_its_place_in_the_list_and_help() {
    let (mut home, row) = super::launchpad::command_home();
    let (mut ordinary, _) = super::launchpad::command_home();
    let mut chat = root_with(true, true, true, false, true, true, Speeds::Changeable);
    let mut talk = super::chat::talk_root("open");
    for (root, front, row, expected) in [
        (
            &mut home,
            true,
            Some(row),
            &[
                "/talk", "/ask", "/model", "/effort", "/speed", "/new", "/project", "/web", "/rename", "/close",
                "/sign-in", "/theme", "/help", "/log", "/quit",
            ][..],
        ),
        (
            &mut chat,
            true,
            None,
            &[
                "/model",
                "/effort",
                "/speed",
                "/pause",
                "/close",
                "/start-over",
                "/new",
                "/web",
                "/rename",
                "/sign-in",
                "/theme",
                "/help",
                "/quit",
            ][..],
        ),
        (&mut talk, false, None, &["/new", "/web", "/theme", "/help", "/quit"][..]),
    ] {
        let mut tui = crate::Tui::new(f::ADDRESS);
        if front {
            tui.step(crate::Told::Front { set_up: false, box_log: Box::default(), site: Box::default() });
            tui.step(crate::Told::Stage { stage: crate::BoxStage::Running, at: f::NOW });
            tui.step(super::front::printed_link());
        }
        tui.step(crate::Told::Picked { row, in_list: false });
        assert_list_and_help_order(root, &tui, expected);
    }
    let mut tui = crate::Tui::new(f::ADDRESS);
    tui.step(crate::Told::Picked { row: Some(row), in_list: false });
    assert_list_and_help_order(
        &mut ordinary,
        &tui,
        &[
            "/talk", "/ask", "/model", "/effort", "/speed", "/new", "/project", "/web", "/rename", "/close", "/theme",
            "/help", "/quit",
        ],
    );
}

#[expect(clippy::disallowed_methods, reason = "the fixture extracts the full order of the list and help rows")]
pub(super) fn assert_list_and_help_order(root: &mut Domain, tui: &crate::Tui, expected: &[&str]) {
    use d::pages::{Act, terminal};
    let words = f::words();
    let slash = b"/".as_slice().into();
    let act = if root.pages().chat().is_some() {
        Act::MessageWords { words: slash }
    } else {
        Act::ChatWords { words: slash }
    };
    f::event(root, Event::Act { action: d::Action::Pages(act) });
    let list = crate::view::foot::read(root, tui, &words, f::NOW).list.expect("slash opens the list");
    assert_eq!(list.items.len(), expected.len(), "{:?}", list.items);
    for (item, expected) in list.items.iter().zip(expected) {
        assert_eq!(item.name.as_ref(), expected.as_bytes());
        if *expected == "/new" {
            assert_eq!(item.words.as_ref(), b"Start a new chat");
        }
    }
    f::event(
        root,
        Event::Act { action: d::Action::Pages(Act::Terminal(terminal::Act::Run { command: Command::Help })) },
    );
    let notes = crate::view::foot::read_notes(root, tui, &words);
    let mut names = notes.lines.iter().filter(|line| line.starts_with(b"/"));
    for expected in expected {
        let line = names.next().expect("command in help");
        assert_eq!(line.split(|b| *b == b' ').next(), Some(expected.as_bytes()));
    }
    assert!(names.next().is_none());
}
