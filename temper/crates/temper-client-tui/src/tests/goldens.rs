//! The TUI's screens and paints (temper/docs/design/client/tui/pages/README.md and temper/docs/design/client/tui/theme.md;
//! temper/docs/design/client/tui/pages/chat.md, 1, Reading back; skein/docs/design/ui/screen.md, sections 4 and 5).
//!
//! Frames pin the view trees and theme contracts; `SKEIN_CODEGEN_WRITE=1` rewrites them.

use super::fixtures as f;
use crate::{Refusal, Scheme, Told, Tui, theme};
use skein_lib::{List, Wall};
use skein_ui_screen::{Focus, Frame, Size, render};

// The two review sizes of the TUI's first screen.
const FULL: Size = Size { columns: 80, rows: 24 };

#[test]
#[expect(clippy::too_many_lines, reason = "the sign-in frames share their inputs and generation/check loop")]
#[expect(clippy::disallowed_macros, reason = "the golden test embeds its fixed inputs and formats readable mismatches")]
fn the_tuis_screens_are_their_goldens() {
    let signed_out = f::signed_out();
    let mut signing_in = Tui::new(f::ADDRESS);
    signing_in.step(Told::Typed { value: Box::from(*b"http://127.0.0.1:9000/ji") });
    signing_in.step(Told::Refused { refusal: Refusal::OtherAddress { address: Box::from(*b"127.0.0.1:9000") } });

    let approval = super::approval::asked(Some(temper_client_domain::asked::State::Asked {
        port: None,
        code: super::approval::code(),
        expires: Wall::from_nanos(600_000_000_000),
    }));
    let one_click = super::approval::asked(Some(temper_client_domain::asked::State::Asked {
        code: super::approval::code(),
        expires: Wall::from_nanos(600_000_000_000),
        port: Some(43210),
    }));
    let mut opened = Tui::new(f::ADDRESS);
    opened.step(Told::Browse);
    opened.step(Told::Opened { opened: true });
    let mut no_browser = Tui::new(f::ADDRESS);
    no_browser.step(Told::Browse);
    no_browser.step(Told::Opened { opened: false });

    let mut name_tab = Tui::new(&f::name_origin());
    name_tab.step(Told::Browse);
    name_tab.step(Told::Opened { opened: true });
    let mut name_no_tab = Tui::new(&f::name_origin());
    name_no_tab.step(Told::Browse);
    name_no_tab.step(Told::Opened { opened: false });
    let mut expired = super::approval::asked(Some(temper_client_domain::asked::State::Asked {
        port: None,
        code: super::approval::code(),
        expires: Wall::from_nanos(600_000_000_000),
    }));
    super::approval::outcome(&mut expired, Some(jig_client::NotSignedIn::Approval(jig_client::Taking::Expired)));
    let name_retry = Tui::new(&f::name_origin());

    let refused = super::refused::root();
    let mut refused_tui = Tui::new(f::ADDRESS);
    refused_tui.header(false, super::refused::VERSION.into());
    let rows = [
        (
            "sign-in-one-click-tab-80x24-dark",
            &one_click,
            &name_tab,
            Scheme::Dark,
            FULL,
            include_bytes!("golden/sign-in-one-click-tab-80x24-dark.txt").as_slice(),
        ),
        (
            "sign-in-one-click-tab-80x24-light",
            &one_click,
            &name_tab,
            Scheme::Light,
            FULL,
            include_bytes!("golden/sign-in-one-click-tab-80x24-light.txt").as_slice(),
        ),
        (
            "sign-in-one-click-no-tab-80x24-dark",
            &one_click,
            &name_no_tab,
            Scheme::Dark,
            FULL,
            include_bytes!("golden/sign-in-one-click-no-tab-80x24-dark.txt").as_slice(),
        ),
        (
            "sign-in-one-click-no-tab-80x24-light",
            &one_click,
            &name_no_tab,
            Scheme::Light,
            FULL,
            include_bytes!("golden/sign-in-one-click-no-tab-80x24-light.txt").as_slice(),
        ),
        (
            "sign-in-name-tab-80x24-dark",
            &approval,
            &name_tab,
            Scheme::Dark,
            FULL,
            include_bytes!("golden/sign-in-name-tab-80x24-dark.txt").as_slice(),
        ),
        (
            "sign-in-name-tab-80x24-light",
            &approval,
            &name_tab,
            Scheme::Light,
            FULL,
            include_bytes!("golden/sign-in-name-tab-80x24-light.txt").as_slice(),
        ),
        (
            "sign-in-name-no-tab-80x24-dark",
            &approval,
            &name_no_tab,
            Scheme::Dark,
            FULL,
            include_bytes!("golden/sign-in-name-no-tab-80x24-dark.txt").as_slice(),
        ),
        (
            "sign-in-name-no-tab-80x24-light",
            &approval,
            &name_no_tab,
            Scheme::Light,
            FULL,
            include_bytes!("golden/sign-in-name-no-tab-80x24-light.txt").as_slice(),
        ),
        (
            "sign-in-name-ask-again-80x24-dark",
            &expired,
            &name_retry,
            Scheme::Dark,
            FULL,
            include_bytes!("golden/sign-in-name-ask-again-80x24-dark.txt").as_slice(),
        ),
        (
            "sign-in-name-ask-again-80x24-light",
            &expired,
            &name_retry,
            Scheme::Light,
            FULL,
            include_bytes!("golden/sign-in-name-ask-again-80x24-light.txt").as_slice(),
        ),
        (
            "refused-80x24-dark",
            &refused,
            &refused_tui,
            Scheme::Dark,
            FULL,
            include_bytes!("golden/refused-80x24-dark.txt").as_slice(),
        ),
        (
            "refused-80x24-light",
            &refused,
            &refused_tui,
            Scheme::Light,
            FULL,
            include_bytes!("golden/refused-80x24-light.txt").as_slice(),
        ),
        (
            "approval-80x24-dark",
            &approval,
            &opened,
            Scheme::Dark,
            FULL,
            include_bytes!("golden/approval-80x24-dark.txt").as_slice(),
        ),
        (
            "approval-80x24-light",
            &approval,
            &opened,
            Scheme::Light,
            FULL,
            include_bytes!("golden/approval-80x24-light.txt").as_slice(),
        ),
        (
            "approval-no-browser-80x24-dark",
            &approval,
            &no_browser,
            Scheme::Dark,
            FULL,
            include_bytes!("golden/approval-no-browser-80x24-dark.txt").as_slice(),
        ),
        (
            "sign-in-80x24-dark",
            &signed_out,
            &signing_in,
            Scheme::Dark,
            FULL,
            include_bytes!("golden/sign-in-80x24-dark.txt").as_slice(),
        ),
    ];
    let count = u32::try_from(rows.len()).unwrap();
    let mut views = List::with_capacity(count);
    for (_, root, tui, _, _, _) in &rows {
        let mut view = f::view();
        f::build(&mut view, tui, root);
        views.push(view).unwrap();
    }
    let mut checks = List::with_capacity(count);
    for ((name, _, _, scheme, size, want), view) in rows.iter().zip(views.iter()) {
        checks
            .push(Golden {
                name,
                tree: view.tree(),
                scheme: *scheme,
                background: Some(theme::palette(*scheme)[0].1),
                size: *size,
                focus: Focus::default(),
                want,
            })
            .unwrap();
    }
    check(checks.as_slice());
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the chat frames' goldens are fixed test inputs")]
fn chat_prompts_pin_above_the_conversation() {
    const SIZE: Size = Size { columns: 100, rows: 24 };
    const FIRST_ANSWER_ROW: u32 = 6; // Inside the first answer's paragraphs.
    // The request and its gap, sixteen paragraphs with gaps, then the gap before the prompt.
    const PROMPT_ROW: u32 = 34;
    let (folded, half) = super::chat::prompt_pin_views(SIZE.columns);
    let follow = Focus { follow: true, ..Focus::default() };
    // A window already reading back has honoured its log's end request.
    let read_back = Focus { scroll: FIRST_ANSWER_ROW, ended: u64::MAX, ..Focus::default() };
    let in_view = Focus { scroll: PROMPT_ROW, ..read_back };
    let cases = [
        (
            "chat-pin-end-100x24-dark",
            &folded,
            Scheme::Dark,
            true,
            follow,
            include_bytes!("golden/chat-pin-end-100x24-dark.txt").as_slice(),
        ),
        (
            "chat-pin-back-100x24-dark",
            &folded,
            Scheme::Dark,
            true,
            read_back,
            include_bytes!("golden/chat-pin-back-100x24-dark.txt").as_slice(),
        ),
        (
            "chat-pin-in-view-100x24-dark",
            &folded,
            Scheme::Dark,
            true,
            in_view,
            include_bytes!("golden/chat-pin-in-view-100x24-dark.txt").as_slice(),
        ),
        (
            "chat-pin-half-100x24-dark",
            &half,
            Scheme::Dark,
            true,
            follow,
            include_bytes!("golden/chat-pin-half-100x24-dark.txt").as_slice(),
        ),
        (
            "chat-pin-end-100x24-light",
            &folded,
            Scheme::Light,
            true,
            follow,
            include_bytes!("golden/chat-pin-end-100x24-light.txt").as_slice(),
        ),
        (
            "chat-pin-end-100x24-dark-neutral-band",
            &folded,
            Scheme::Dark,
            false,
            follow,
            include_bytes!("golden/chat-pin-end-100x24-dark-neutral-band.txt").as_slice(),
        ),
    ];
    check(&cases.map(|(name, view, scheme, answered, focus, want)| Golden {
        name,
        tree: view.tree(),
        scheme,
        size: SIZE,
        background: answered.then_some(theme::palette(scheme)[0].1),
        focus,
        want,
    }));
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the way reply's frame is a fixed test input")]
fn a_way_in_a_chat_reply_is_its_golden() {
    use super::{fixtures::conversation as chat, printed};
    use jig_client::contract::Block;
    use skein_lib::Queue;
    use temper_client_domain::pages::chat::Shown;

    let root = chat::root(&chat::Input {
        rows: Box::new([chat::turn(&[Block::Text(chat::text(printed::WAY_REPLY))])]),
        shown: Some(Shown::Drawn(Box::new(printed::way(printed::checked_stops(), false)))),
        view_address: printed::WAY_ADDRESS,
        ..chat::Input::empty()
    });
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: FULL.columns });
    let mut view = super::chat::view();
    crate::build(&mut view, &tui, &root, f::NOW, &mut Queue::uncapped());
    check(&[Golden {
        name: "chat-view-way-80x24-dark",
        tree: view.tree(),
        scheme: Scheme::Dark,
        background: Some(theme::palette(Scheme::Dark)[0].1),
        size: FULL,
        focus: Focus::default(),
        want: include_bytes!("golden/chat-view-way-80x24-dark.txt"),
    }]);
}

#[derive(Debug)]
pub(crate) struct Golden<'a> {
    pub name: &'a str,
    pub tree: &'a skein_ui::Tree,
    pub scheme: Scheme,
    pub size: Size,
    pub background: Option<skein_ui_screen::Rgb>,
    pub focus: Focus,
    pub want: &'a [u8],
}

#[expect(clippy::disallowed_macros, reason = "golden diagnostics format readable mismatches")]
#[expect(clippy::disallowed_types, reason = "test diagnostics collect every mismatching frame as text")]
#[expect(clippy::disallowed_methods, reason = "test diagnostics join the mismatching frames into one failure")]
pub(crate) fn check(rows: &[Golden<'_>]) {
    let mut mismatches = Vec::new();
    for Golden { name, tree, scheme, background, size, focus, want } in rows {
        let mut focus = *focus;
        let mut frame = Frame::new(*size);
        render(tree, &theme(*scheme, *background), *size, &mut focus, &mut frame);
        let printed = frame.print();
        if temper_test_env::rewrite() {
            let path = skein_scratch::paths::tree()
                .join("crates/temper-client-tui/src/tests/golden")
                .join(format!("{name}.txt"));
            std::fs::write(path, &printed).expect("write the TUI golden");
            continue;
        }
        if printed.as_ref() != *want {
            mismatches.push(format!(
                "{name}\nexpected:\n{}\nrendered:\n{}",
                String::from_utf8_lossy(want),
                String::from_utf8_lossy(&printed),
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
