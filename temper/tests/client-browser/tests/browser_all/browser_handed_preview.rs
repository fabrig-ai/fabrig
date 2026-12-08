//! Open, paint and reauthorize numbered snapshots (temper/docs/design/client/web/handed-preview.md, 3).
use skein_fake_person::{Find, Step as PersonStep};
use skein_fake_person_browser::{Outcome, Step, harness::TabSeen};
use skein_ui::Role;
use temper_client_browser_world::{FIRST_CHAT_ADDRESS, WITHIN, handed_previews as cards};

mod paint;
use paint::{Walk, frame, without_card};

const PATHS: [&[u8]; 2] = [b"/chats/1/files/1/preview", b"/chats/1/files/2/preview"];
const WIDE: u32 = 640;
const NARROW: u32 = 320;
const HEIGHT: u32 = 600;
const FRAME: &[u8] = b"body:not(:has(header,nav,footer,textarea)) #app > iframe:only-child[sandbox=\"\"]";

#[test]
fn handed_html_previews_open_immutable_snapshots_and_read_afresh_on_return() {
    let (tier, service, watch) = cards::tier();
    let _model = tier.scripted_model();
    let mut owner = tier.ctl_face(tier.ctl_chat(cards::FIRST, &[cards::SECOND]));
    let mut walk = Walk::default();
    let mut start = temper_client_browser_world::page_opens();
    start.extend([chat(), see(link(1))]);
    walk.steps(start);

    open_row(&mut walk, 0);
    show(&mut walk, 0, WIDE);
    walk.steps([keep(FRAME, b"srcdoc", b"first-document")]);
    show(&mut walk, 0, NARROW);
    walk.steps([Step::Person(PersonStep::Reload)]);
    show(&mut walk, 0, NARROW);
    walk.steps([Step::Address(PATHS[0].into()), Step::CloseTab, Step::Address(FIRST_CHAT_ADDRESS.into())]);

    open_row(&mut walk, 1);
    show(&mut walk, 1, WIDE);
    walk.steps([keep(FRAME, b"srcdoc", b"second-document"), Step::CloseTab, Step::Address(FIRST_CHAT_ADDRESS.into())]);

    // Independently open the older address in the person's first tab. Leave it
    // in history while the worker's next two turns displace it in the stock store.
    walk.steps([direct(PATHS[0])]);
    show(&mut walk, 0, WIDE);
    walk.steps([chat(), see(link(0))]);
    let mut more = tier.ctl_messages(1, 1, &cards::OVERFLOW);
    more.extend([
        see(Find::text(b"card-note-7.txt")),
        Step::Back,
        Step::Address(PATHS[0].into()),
        see(Find::paragraph_text(b"This file is no longer kept.")),
        Step::Title(b"temper".as_slice().into()),
        keep(b"body:not(:has(iframe)) #app", b"id", b"dropped-without-frame"),
    ]);
    walk.steps(more);
    walk.paint(without_card(WIDE, HEIGHT));
    walk.steps([direct(PATHS[1])]);
    show(&mut walk, 1, WIDE);

    // File 2 is still kept. Revoke this browser's session while it is away,
    // then return to the same entry. The unauthenticated page GET still succeeds.
    walk.steps([
        chat(),
        see(link(0)),
        press(Find::exactly_named(Role::Button, b"Owner")),
        see(Find::exactly_named(Role::MenuItem, b"Sign out")),
        press(Find::exactly_named(Role::MenuItem, b"Sign out")),
        see(tier.states().signed_out),
        Step::Request {
            method: skein_http::Method::Get,
            path: PATHS[1].into(),
            host: service.to_string().into_bytes().into(),
            headers: vec![],
            body: Box::default(),
            status: 200,
            within: WITHIN,
        },
        Step::Back,
        Step::Address(PATHS[1].into()),
        see(Find::exactly_named(Role::Heading { level: 1 }, b"Signed out")),
        Step::Title(b"temper".as_slice().into()),
        keep(b"body:not(:has(iframe)) #app", b"id", b"denied-without-frame"),
    ]);
    walk.paint(without_card(WIDE, HEIGHT));

    let mut harness = temper_client_browser_world::harness(tier.held_widget_setup())
        .without_local_request(watch, cards::SENTINEL.as_bytes().into());
    assert_eq!(harness.run(&mut [&mut owner, &mut walk]), Outcome::Done);
    for (name, label) in [("first-document", cards::LABELS[0]), ("second-document", cards::LABELS[1])] {
        let document = &harness.kept().iter().find(|row| row.name.as_ref() == name.as_bytes()).expect(name).value;
        let document = std::str::from_utf8(document).expect("UTF-8 srcdoc");
        assert!(document.contains(label) && document.contains("Sample destination"));
        for inactive in ["<script", "<form", "<button", "href=", "action=", cards::SENTINEL] {
            assert!(!document.contains(inactive), "{name}: {inactive} must not reach the child document");
        }
    }
}

fn open_row(walk: &mut Walk, version: usize) {
    let path = PATHS[version];
    let link = link(u32::try_from(version).expect("one of the two links"));
    walk.steps([
        // Both files exist before either click, so a link selected by name
        // rather than by number would be caught on at least one of the clicks.
        Step::Tabs { tabs: Box::new([]), within: WITHIN },
        press(link),
        Step::Tabs {
            tabs: Box::new([TabSeen {
                title: Some(cards::NAME.as_bytes().into()),
                address: Some(path.into()),
                opener: Some(false),
            }]),
            within: WITHIN,
        },
        Step::Address(FIRST_CHAT_ADDRESS.into()),
        Step::AdoptTab(path.into()),
        Step::Address(path.into()),
    ]);
}

fn show(walk: &mut Walk, version: usize, width: u32) {
    walk.steps([Step::Viewport { width, height: HEIGHT }]);
    walk.paint(frame(version, width, HEIGHT));
    walk.steps([Step::Title(cards::NAME.as_bytes().into())]);
}

fn link(n: u32) -> Find {
    Find::exactly_named(Role::Link, b"Open preview").nth(n)
}

fn chat() -> Step {
    Step::Person(PersonStep::Go { address: temper_client_browser_world::page_address(FIRST_CHAT_ADDRESS) })
}

fn direct(path: &[u8]) -> Step {
    Step::Person(PersonStep::Go { address: path.into() })
}

fn see(find: Find) -> Step {
    Step::Person(PersonStep::See { find, within: WITHIN })
}

fn press(find: Find) -> Step {
    Step::Person(PersonStep::Press { find })
}

fn keep(selector: &[u8], attribute: &[u8], name: &[u8]) -> Step {
    Step::Keep { selector: selector.into(), attribute: Some(attribute.into()), name: name.into() }
}
