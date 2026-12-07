use super::fixtures as f;
use crate::words::Word;
use crate::{Refusal, Told, Tui, View, look};
use skein_lib::List;
use skein_ui::{Role, Tree, phrases::Hole};

const WIRE_STOPS: u32 = temper_client_protocol_wire::v1::CEILINGS.branch_path_stops;
const WIRE_DOCUMENT_TEXT: u32 = jig_client_protocol_wire::CEILINGS.document_text_bytes;

// Keep the supplied page's text bound larger than the TUI's own screens.
pub(super) const LARGE_PAGE: skein_ui::Limits = skein_ui::Limits {
    nodes: 2048,
    depth: 64,
    text_per_node: 1_048_576,
    text_bytes: 24_000_000,
    drawing_bytes: 512,
    styles_per_node: 5,
    patches: 8192,
    bindings: 128,
    slots: 32,
    markdown_depth: 5,
    scene_marks: 2,
    scene_bytes: 256,
};

#[expect(clippy::arithmetic_side_effects, reason = "the fixture's known bounds fit in a u32")]
pub(super) fn front_and_copy_without_accepts(domain: &temper_client_domain::Limits) -> (u32, u32) {
    // /log and stopping each retain fifty lines, two nodes per extra line.
    let front_text = 2 * 50 * 512 + 8192 + 4096;
    let front_nodes = 192 + 2 * 50;
    let forge = temper_client_domain::forge::wire_limits(&domain.forge).unwrap();
    // The copy's close confirmation shows each live delegate's whole title and state.
    let record = u32::try_from(domain.client.domain.document_bytes).unwrap();
    let close_line = record.min(WIRE_DOCUMENT_TEXT) + 64;
    let copy_text = domain.client.domain.text.max(forge.adoption_name).max(domain.forge.field_bytes)
        + forge.adoption_landing_some
        + 64
        + forge.copy_answer_exits * (forge.chat_exit_headline + 4)
        + domain.client.domain.delegates * close_line
        + 192;
    (front_nodes + domain.client.domain.delegates + 4, front_text + copy_text)
}

#[expect(clippy::arithmetic_side_effects, reason = "the fixture's known bounds fit in a u32")]
pub(super) fn delegate_band_and_anchors(domain: &temper_client_domain::Limits) -> (u32, u32) {
    // A row's title and result are two document texts in one record. Allow
    // 192 extra bytes for the way tag, state, time, punctuation and cut marks.
    let record = u32::try_from(domain.client.domain.document_bytes).unwrap();
    let band_words = record.min(2 * WIRE_DOCUMENT_TEXT) + 192;
    // The list can draw the live delegates and one page of ended rows.
    let rows = domain.client.domain.delegates + domain.client.domain.rows;
    // The band takes 18 nodes for the frame and headings, then an item
    // and up to ten spans with text per row; the waiting row fits this too.
    let band_nodes = 18 + rows * 21;
    // One padded heading and up to a full terminal width of spaces per row.
    let columns = u32::from(u16::MAX);
    let band_text = columns + 192 + rows * (columns + band_words);
    // Each watched delegate can have a four-node start and a six-node end;
    // both lines include its full title plus the tag and other fixed words.
    let watched = temper_client_domain::pages::delegation::bound(domain);
    let anchor_words = record.min(WIRE_DOCUMENT_TEXT) + 192;
    (band_nodes + watched * (4 + 6), band_text + watched * 2 * anchor_words)
}

pub(super) fn fits(tree: &Tree, limits: &skein_ui::Limits) {
    assert_eq!(skein_ui::outline::check(tree), None);
    assert!(tree.len() <= limits.nodes);
    let mut total = 0_u32;
    let mut bindings = 0_u32;
    let mut parents = skein_lib::Stack::with_capacity(limits.depth);
    for (index, node) in tree.nodes().iter().enumerate() {
        let index = u32::try_from(index).unwrap();
        while match parents.top() {
            Some(end) => *end <= index,
            None => false,
        } {
            parents.pop();
        }
        let depth = parents.len().checked_add(1).unwrap();
        assert!(depth <= limits.depth);
        parents.push(index.checked_add(node.size).unwrap()).unwrap();
        assert!(node.text_bytes() <= limits.text_per_node);
        total = total.checked_add(node.text_bytes()).unwrap();
        bindings = bindings.checked_add(u32::from(node.binding.is_some())).unwrap();
        assert!(node.styles.len() <= limits.styles_per_node);
    }
    assert!(total <= limits.text_bytes);
    assert!(bindings <= limits.bindings);
    assert_eq!(f::count(tree, Role::Page), 1);
    assert_eq!(f::count(tree, Role::Main), 1);
    let mut top = false;
    let mut bottom = false;
    let mut feet = 0_u32;
    for node in tree.nodes() {
        top |= node.region == Some(look::TOP) || node.region == Some(look::HEADER);
        bottom |= node.region == Some(look::BOTTOM) || node.region == Some(look::LIST);
        if node.role == Role::ContentInfo || node.region == Some(look::LIST) {
            feet = feet.checked_add(1).unwrap();
        }
    }
    assert!((top || f::count(tree, Role::Log) == 1) && bottom);
    assert_eq!(feet, 1, "a quiet line or list is the foot");
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table checks all own phrases and both sources of the tree bound")]
#[expect(clippy::disallowed_macros, reason = "boundary fixtures format full notice holes and their expected phrases")]
fn the_trees_fit_their_limits() {
    // A copy pane at the full u16 width: 64 file rows, 256 KiB of diff,
    // and up to 16,384 rules with a 4 KiB path and 3 bytes per cell of fill.
    const PANE_NODES: u32 = 655_920;
    const PANE_BYTES: u32 = 3_304_428_030;
    // One row in a picker appends " (current)".
    const CURRENT_LABEL_BYTES: u32 = 10;
    let domain = f::limits();
    let bounds = crate::limits(&domain, &skein_ui::Limits::EMPTY, 512).expect("fixture limits fit");
    assert!(skein_ui::valid(&bounds));
    let chat = LARGE_PAGE;
    let (other_nodes, other_text) = front_and_copy_without_accepts(&domain);
    let (delegate_nodes, delegate_text) = delegate_band_and_anchors(&domain);
    let forge = temper_client_domain::forge::wire_limits(&domain.forge).unwrap();
    let title = 3 * forge.standing_offer_title;
    let headline = 3 * forge.chat_exit_headline.max(forge.chat_exit_name);
    // UTF-8 literals, up to 20 digits per task, and up to three bytes per wire byte.
    let landed = 31 + 20 + title + (3 * forge.standing_offer_prompt_some + 3).max(1);
    let started = 22 + 20 + headline + title + 21 + 21 + 20;
    let extra_nodes = other_nodes + delegate_nodes + 16 + PANE_NODES;
    let with_tui = skein_ui::Limits {
        nodes: chat.nodes + extra_nodes,
        text_per_node: chat.text_per_node + CURRENT_LABEL_BYTES,
        text_bytes: chat.text_bytes
            + other_text
            + delegate_text
            + 16 * landed.max(started)
            + PANE_BYTES
            + CURRENT_LABEL_BYTES,
        bindings: chat.bindings + 1, // The waiting band uses keys, not bindings.
        patches: chat.patches + extra_nodes * 4,
        ..chat
    };
    assert_eq!(crate::limits(&domain, &chat, 512), Some(with_tui));
    let words = f::words();
    assert!(bounds.text_per_node >= u32::try_from(crate::BoxLine::MOST).unwrap());
    assert!(bounds.nodes >= 610);
    assert!(bounds.bindings >= 16); // The command menu includes /waiting.
    assert_eq!((crate::limits::BOX_LOG, crate::limits::LOG_LINE, crate::limits::STEP), (50, 512, 64));
    let step = "s".repeat(64);
    let title = "t".repeat(usize::try_from(domain.client.domain.text).unwrap());
    let label = "l".repeat(32);
    let step_words = skein_lib::bytes::concat(&[b"18446744073709551615 ", label.as_bytes()]);
    let quit_one = skein_lib::bytes::concat(&[b"Stop the box? ", title.as_bytes(), b"'s running task stops with it."]);
    let restarting = skein_lib::bytes::concat(&[step.as_bytes(), b" restarting"]);
    let gave_up = skein_lib::bytes::concat(&[step.as_bytes(), b" gave up"]);
    let gave_up_note =
        skein_lib::bytes::concat(&[b"The box gave up: ", step.as_bytes(), b". /log shows why; Ctrl+C closes."]);
    let box_start = skein_lib::bytes::concat(&[b"What do you want to do in ", title.as_bytes(), b"?  / for commands"]);
    // Seven scheme bytes, 64 authority bytes, seven path bytes and twenty task digits.
    let page_address = skein_lib::bytes::concat(&[b"http://", &[b'a'; 64], b"/tasks/18446744073709551615"]);
    let open_at = skein_lib::bytes::concat(&[b"Open ", &page_address, b" in your browser."]);
    assert_eq!(crate::limits::NOTICE, skein_lib::Duration::from_secs(6));
    // A multibyte scalar crossing the hole's byte bound is left out whole.
    let bound = usize::try_from(domain.client.domain.text).unwrap();
    for (raw, cut) in [
        (
            format!("/{}", "x".repeat(bound.checked_sub(1).unwrap())),
            format!("/{}", "x".repeat(bound.checked_sub(1).unwrap())),
        ),
        (format!("/{}", "x".repeat(bound)), format!("/{}", "x".repeat(bound.checked_sub(1).unwrap()))),
        (
            format!("/{}界", "x".repeat(bound.checked_sub(2).unwrap())),
            format!("/{}", "x".repeat(bound.checked_sub(2).unwrap())),
        ),
    ] {
        let notice = crate::Notice::Unknown { words: raw.as_bytes().into() };
        assert_eq!(words.notice(&notice).as_ref(), format!("Unknown command {cut} · /help lists them").as_bytes());
    }
    let mut failures = List::with_capacity(91);
    for (word, holes, want) in [
        (Word::UnknownNotice, &[Hole::Name(title.as_bytes().into())][..], skein_lib::bytes::concat(&[b"Unknown command ", title.as_bytes(), " · /help lists them".as_bytes()]).as_ref()),
        (Word::SigningInNotice, &[][..], b"Still signing in".as_slice()),
        (Word::ClosedChatRowKeys, &[][..], "Enter opens · ? keys".as_bytes()),
        (Word::MoneyNeed, &[][..], "$".as_bytes()),
        (Word::SignOffNeed, &[][..], "✓".as_bytes()),
        (Word::WebCommand, &[][..], "Open this on the web".as_bytes()),
        (Word::NewChat, &[][..], b"New chat".as_slice()),
        (Word::NeedsTab, &[][..], b"Tab".as_slice()),
        (Word::NewChatNotice, &[][..], b"Type here to start a new chat.".as_slice()),
        (Word::Next, &[][..], "Next".as_bytes()),
        (Word::OpenOnWeb, &[][..], "Open it on the web".as_bytes()),
        (Word::WalkDone, &[][..], "Nothing else needs you.".as_bytes()),
        (Word::ThemeCommand, &[][..], b"Auto, light or dark".as_slice()),
        (Word::ThemeHead, &[][..], b"Theme. Auto follows your terminal.".as_slice()),
        (Word::ThemeAuto, &[][..], b"Auto".as_slice()),
        (Word::ThemeLight, &[][..], b"Light".as_slice()),
        (Word::ThemeDark, &[][..], b"Dark".as_slice()),
        (Word::ThemeAutoLight, &[][..], b"light, as your terminal says".as_slice()),
        (Word::ThemeAutoDark, &[][..], b"dark, as your terminal says".as_slice()),
        (Word::ThemeAutoNone, &[][..], b"dark: your terminal doesn't say".as_slice()),
        (Word::ThemeNoticeAutoLight, &[][..], b"Theme: auto, light as your terminal says.".as_slice()),
        (Word::ThemeNoticeAutoDark, &[][..], b"Theme: auto, dark as your terminal says.".as_slice()),
        (Word::ThemeNoticeAutoNone, &[][..], b"Theme: auto, dark: your terminal doesn't say.".as_slice()),
        (Word::ThemeNoticeLight, &[][..], b"Theme: light.".as_slice()),
        (Word::ThemeNoticeDark, &[][..], b"Theme: dark.".as_slice()),
        (Word::BoxStart, &[Hole::Name(title.as_bytes().into())][..], &box_start),
        (Word::OpenAt, &[Hole::Name(page_address)][..], &open_at),
        (Word::BoxPurpose, &[][..], "a whole deployment on this machine".as_bytes()),
        (Word::WelcomeOpen, &[][..], "Welcome. Set temper up in your browser: open this link on this machine.".as_bytes()),
        (Word::LinkOnce, &[][..], "It signs you in as this temper's owner, once, within 2 hours.".as_bytes()),
        (Word::InTheBrowser, &[][..], "In the browser".as_bytes()),
        (Word::Step, &[Hole::Number(u64::MAX), Hole::Name(label.as_bytes().into())][..], &step_words),
        (Word::Following, &[][..], "Setting temper up in your browser".as_bytes()),
        (Word::SignedInOwner, &[][..], "Signed in as the owner".as_bytes()),
        (Word::StepsFollowed, &[][..], "The steps are the browser's; this screen follows them.".as_bytes()),
        (Word::Fetching, &[][..], "fetching Forgejo…".as_bytes()),
        (Word::SettingUp, &[][..], "setting up Forgejo…".as_bytes()),
        (Word::ConnectingForgejo, &[][..], "connecting Forgejo…".as_bytes()),
        (Word::ConnectingGitHub, &[][..], "connecting GitHub…".as_bytes()),
        (Word::FirstRepository, &[][..], "making its first repository…".as_bytes()),
        (Word::SetUpStopped, &[][..], "stopped: the browser says why".as_bytes()),
        (Word::Playground, &[][..], "playground".as_bytes()),
        (Word::PlaygroundBanner, &[][..], "This is the playground: a scripted model and in-memory forge. Set temper up in your browser when you're ready to leave it.".as_bytes()),
        (Word::QuitOne, &[Hole::Name(title.as_bytes().into())][..], &quit_one),
        (Word::QuitMany, &[Hole::Number(u64::MAX)][..], "Stop the box? 18446744073709551615 running tasks stop with it.".as_bytes()),
        (Word::QuitNone, &[][..], "Stop the box?".as_bytes()),
        (Word::StopBox, &[][..], "Stop the box".as_bytes()),
        (Word::DontQuit, &[][..], "Don't quit".as_bytes()),
        (Word::Restarting, &[Hole::Name(step.as_bytes().into())][..], &restarting),
        (Word::GaveUp, &[Hole::Name(step.as_bytes().into())][..], &gave_up),
        (Word::GaveUpNote, &[Hole::Name(step.as_bytes().into())][..], &gave_up_note),
        (Word::LogCommand, &[][..], "The box's recent log".as_bytes()),
        (Word::LogHead, &[][..], "/log".as_bytes()),
        (Word::LogEmpty, &[][..], "Nothing yet.".as_bytes()),
        (Word::ExitFront, &[][..], "Close temper and stop the box".as_bytes()),
        (Word::KeyCloseFront, &[][..], "Ctrl+C closes temper and stops the box".as_bytes()),
        (Word::Separator, &[][..], " · ".as_bytes()),
        (Word::Between, &[][..], " / ".as_bytes()),
        (Word::NeedsYou, &[][..], "Needs you".as_bytes()),
        (Word::Question, &[][..], "?".as_bytes()),
        (Word::OtherNeed, &[][..], "•".as_bytes()),
        (
            Word::NoProject,
            &[Hole::Name(f::ADDRESS.print())][..],
            "Setting temper up makes your first project: open http://127.0.0.1:8367 in a browser.".as_bytes(),
        ),
        (Word::Needing, &[Hole::Number(0)][..], "0 need you".as_bytes()),
        (Word::Needing, &[Hole::Number(1)][..], "1 needs you".as_bytes()),
        (Word::Needing, &[Hole::Number(2)][..], "2 need you".as_bytes()),
        (Word::Needing, &[Hole::Number(u64::MAX)][..], "18446744073709551615 need you".as_bytes()),
        (Word::NeedingCut, &[Hole::Number(3)][..], "3+ need you".as_bytes()),
        (Word::AskTemper, &[][..], "Ask temper".as_bytes()),
        (Word::Message, &[][..], "Message".as_bytes()),
        (Word::Reply, &[][..], "Reply".as_bytes()),
        (Word::ChatReply, &[][..], "Reply, or ← to leave.".as_bytes()),
        (Word::Ended, &[][..], "/new starts another chat, or ← to leave.".as_bytes()),
        (Word::Commands, &[][..], "Commands".as_bytes()),
        (Word::Exit, &[][..], "Close temper".as_bytes()),
        (Word::KeyEnter, &[][..], "Enter sends".as_bytes()),
        (Word::KeyTab, &[][..], "Tab completes a command".as_bytes()),
        (Word::KeyPage, &[][..], "PgUp and PgDn read back".as_bytes()),
        (Word::KeyEsc, &[][..], "Esc closes a list".as_bytes()),
        (Word::KeyBack, &[][..], "← at the start goes back".as_bytes()),
        (Word::KeyList, &[][..], b"? shows the keys"),
        (Word::KeyStop, &[][..], "Esc stops the agent or closes a list".as_bytes()),
        (Word::KeyPane, &[][..], "Ctrl-o cycles the draft pane".as_bytes()),
        (Word::KeyCalls, &[][..], b"Ctrl-t shows or hides every call".as_slice()),
        (Word::CallsShown, &[][..], b"every call shown".as_slice()),
        (Word::CallsHide, &[][..], b"Ctrl-t hides them".as_slice()),
        (Word::CallsShow, &[][..], b"Ctrl-t shows every call".as_slice()),
        (Word::KeyClose, &[][..], "Ctrl+C closes temper".as_bytes()),
        (Word::Else, &[][..], "Tell it something else".as_bytes()),
        (Word::Dots, &[][..], "…".as_bytes()),
        (Word::Numbered, &[Hole::Number(3)][..], "3. ".as_bytes()),
    ] {
        let said = words.say(word, holes);
        if said.as_ref() != want {
            failures.push(word).unwrap();
        }
        assert!(u32::try_from(said.len()).unwrap() <= word.capacity(&domain).unwrap(), "{word:?}");
    }
    assert!(failures.is_empty(), "word rows: {failures:?}");
    let name = [b'n'; 32];
    let address = *b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:65535";
    let me = f::me(&[&name]);
    let root = f::live(Some(me)).0;
    let mut tui = Tui::new(&crate::Origin::Https {
        name: Box::from(*b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        port: 65535,
    });
    tui.step(Told::Kept { written: false });
    let mut view = View::new(&bounds, f::words());
    f::build(&mut view, &tui, &root);
    fits(view.tree(), &bounds);
    f::find(view.tree(), Role::Text, b"nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn");
    let full = f::refused(f::full());
    let approval = super::approval::asked(Some(temper_client_domain::asked::State::Asked {
        port: None,
        code: super::approval::code(),
        expires: skein_lib::Wall::from_nanos(600_000_000_000),
    }));
    for (refusal, browser) in [
        (Some(Refusal::OtherAddress { address: Box::from(address) }), false),
        (None, false),
        (Some(Refusal::OtherAddress { address: Box::from(address) }), true),
    ] {
        // Only loopback offers the link field, including a full paste and its refusal.
        let mut tui = Tui::new(f::ADDRESS);
        tui.step(Told::Link { link: jig_client::Link::Live, at: skein_lib::Wall::EPOCH });
        tui.step(Told::Link { link: jig_client::Link::SignedOut, at: skein_lib::Wall::EPOCH });
        if browser {
            tui.step(Told::Browse);
            tui.step(Told::Opened { opened: false });
        } else {
            tui.step(Told::Asked);
        }
        tui.step(Told::Typed { value: Box::new([b'x'; 512]) });
        match refusal {
            Some(refusal) => tui.step(Told::Refused { refusal }),
            None => tui.step(Told::Answered { lost: false }),
        }
        f::build(&mut view, &tui, if browser { &approval } else { &full });
        fits(view.tree(), &bounds);
        let field = f::find(view.tree(), Role::TextField, b"Link");
        assert_eq!(field.value.as_ref().unwrap().text.len(), 512);
        assert_eq!(view.tree().len(), if browser { 28 } else { 18 });
    }
    // At a name, the whole place/address and the longest refused line fit without a field.
    for state in [
        temper_client_domain::asked::State::Asked {
            port: None,
            code: super::approval::code(),
            expires: skein_lib::Wall::from_nanos(600_000_000_000),
        },
        temper_client_domain::asked::State::NotAsked(jig_client::NotAsked::Refused),
    ] {
        let origin = f::long_name_origin();
        let mut tui = Tui::new(&origin);
        tui.step(Told::Browse);
        tui.step(Told::Opened { opened: false });
        let root = super::approval::asked(Some(state));
        f::build(&mut view, &tui, &root);
        fits(view.tree(), &bounds);
        assert_eq!(f::count(view.tree(), Role::TextField), 0);
    }
    // The Status tab with its brief at its point count and byte bounds and a full tab of rows fits before the host measures the body.
    let forge = temper_client_domain::forge::wire_limits(&domain.forge).unwrap();
    let point = "b".repeat(usize::try_from(forge.status_brief_points_item).unwrap());
    let mut points = List::with_capacity(forge.status_brief_points);
    for _point in 0..forge.status_brief_points {
        points.push(point.as_bytes()).unwrap();
    }
    let root = super::launchpad::brief_with_points(points.as_slice());
    for tab in [crate::Tab::Status, crate::Tab::Needs] {
        use crate::view::{self, launchpad};
        tui.step(Told::Tab { tab });
        let mut part = launchpad::read(&root, &tui, &words, f::NOW, &mut launchpad::FirstShown::new());
        part.project = Some(name.into());
        if tab == crate::Tab::Status {
            for task in 0..domain.client.domain.rows {
                part.entries
                    .push(launchpad::Entry::Activity(launchpad::Activity {
                        row: crate::Row::Goal { task: u64::from(task) },
                        title: title.as_bytes().into(),
                        tag: Some(launchpad::Tag { words: b"milestone".as_slice().into(), paint: look::WAY_1 }),
                        at: b"Fri 18:40".as_slice().into(),
                        state: b"waiting on you".as_slice().into(),
                        delegates: b"2 of 3".as_slice().into(),
                        paint: look::CHAT_WAITING,
                        closable: false,
                        tick: None,
                    }))
                    .unwrap();
            }
        } else {
            for task in 0..domain.client.domain.rows {
                part.entries
                    .push(launchpad::Entry::Need(launchpad::NeedRow {
                        target: temper_client_view_parts::shared::NeedTarget::Object(
                            jig_client::contract::ObjectKey::Task(u64::from(task)),
                        ),
                        overdue: true,
                        asked: b"asked 2 h ago".as_slice().into(),
                        mark: temper_client_view_parts::shared::NeedMark::SignOff,
                        words: Box::new([b'w'; 512]),
                    }))
                    .unwrap();
            }
        }
        part.alert = Some(words.say(Word::NotKept, &[]));
        part.seat(0, 0, &words);
        let foot = view::foot::read(&root, &tui, &words, f::NOW);
        view::signed(
            &mut view,
            &view::Signed { body: view::Body::Launchpad(part), foot },
            &root,
            &mut skein_lib::Queue::uncapped(),
        );
        fits(view.tree(), &bounds);
    }
    // Each retained view can replace an address with two full printed paths.
    let page = temper_client_view_words::Limits::of(&domain, words.view()).unwrap();
    let chat_bounds = crate::limits(&domain, &page.tree, 512).unwrap();
    let part = chat_views();
    let mut chat_view = View::new(&chat_bounds, words);
    let foot = crate::view::foot::read(&root, &tui, &f::words(), f::NOW);
    crate::view::signed(
        &mut chat_view,
        &crate::view::Signed { body: crate::view::Body::Chat(part), foot },
        &root,
        &mut skein_lib::Queue::uncapped(),
    );
    fits(chat_view.tree(), &chat_bounds);
    let stops = temper_client_domain::Limits::chat_views() * 2 * WIRE_STOPS;
    assert_eq!(f::count(chat_view.tree(), Role::Description), usize::try_from(stops * 2).unwrap());
    assert_eq!(crate::limits(&domain, &skein_ui::Limits::EMPTY, u32::MAX), None);
    let mut huge = domain;
    huge.client.domain.text = u32::MAX;
    assert_eq!(crate::limits(&huge, &skein_ui::Limits::EMPTY, 512), None);
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "the boundary fixture builds maximum wire paths and collects the admitted views"
)]
fn chat_views() -> crate::view::chat::Chat {
    use crate::view::{
        chat::{Chat, Entry, Piece},
        foot,
        printed::Printed,
    };
    use temper_client_protocol_wire::v1 as w;
    let words = vec![b'w'; usize::try_from(temper_client_view_words::paths::WORDS).unwrap()];
    let stops: Vec<_> = (0..WIRE_STOPS).map(|_| (w::Actor::Code, w::PathStep::Check, words.as_slice())).collect();
    let path = super::printed::path(&stops);
    let pieces = (0..temper_client_domain::Limits::chat_views())
        .map(|_| {
            Piece::View(Printed::Drawn(Box::new(w::View::Proposal(w::ProposalView {
                before: path.clone(),
                after: path.clone(),
            }))))
        })
        .collect();
    Chat {
        head: None,
        wall: f::NOW,
        pane: None,
        to_end: 1,
        intro: None,
        earlier: None,
        opening: None,
        padding: 0,
        entries: f::conversation::transcript(Box::new([Entry::Viewed(pieces)])),
        recent_changes: false,
        accepted: Box::default(),
        notes: foot::Notes {
            lines: Box::default(),
            gave_up: None,
            log: None,
            stopping: None,
            link: None,
            terminal_login_too_large: None,
        },
    }
}
