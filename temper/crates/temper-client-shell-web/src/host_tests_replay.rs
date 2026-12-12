//! Replay holds the mount while the new sign-in uses the welcome's ordinary offer (temper/docs/design/playground.md, 6).
use super::*;
use temper_client_protocol_wire::{self as wire, v1 as f};

fn delivery(host: &mut Host, watch: u64, document: w::Owned) -> Duties {
    let event = w::StreamEvent::Delivery(w::Delivery { watch, document, digest: [0; 32] });
    host.report(Report::Heard(Heard::Piece { bytes: stream_bytes(&event) }))
}

#[test]
fn a_replay_waits_for_sign_in_and_the_welcome_offer_then_chooses_once() {
    for replay in [false, true] {
        let mut host = if replay {
            replacement_host()
        } else {
            Host::new(limits::client_for(true), 11, Time::ZERO, Wall::EPOCH, 0, view::sign_in::Ways::NONE)
        };
        let secret = Box::from([5_u8; 32].as_slice());
        if replay {
            host.start_playground_replay(b"/welcome", Vec::new(), secret);
        } else {
            host.start(b"/welcome", Vec::new(), Some(secret));
        }
        let duties = host.report(Report::Start);
        let exchange = duties
            .asked
            .iter()
            .find_map(|asked| {
                if let Asked::Exchange { id, call, .. } = asked
                    && call.path.as_ref() == b"/jig/v1/sign-in/link"
                {
                    Some(*id)
                } else {
                    None
                }
            })
            .expect("the new printed link is spent");
        assert!(!host.playground_start_pending());
        assert_eq!(host.playground_restart_held(), replay, "starting sign-in does not release the mount");
        assert_eq!(duties.show, None);

        let party = playground_me(&host.env.limits.client.domain).party.number;
        let body = w::SignInAnswer::SignedIn(w::SignedIn { token: None, party, expires: 3600 })
            .encode(&w::CEILINGS)
            .expect("signed in answer");
        let duties = host.report(Report::Heard(Heard::Answered { exchange, status: 200, body, headers: Vec::new() }));
        assert!(!host.playground_start_pending());
        assert!(duties.asked.iter().any(|asked| matches!(asked, Asked::OpenStream { .. })));
        host.report(Report::Heard(Heard::StreamOpened));
        let bytes = playground_hello(&host.env.limits.client.domain);
        let mut duties = Duties::default();
        for bytes in bytes.chunks(usize::try_from(limits::PIECE).expect("stream piece bound")) {
            duties.asked.extend(host.report(Report::Heard(Heard::Piece { bytes: bytes.into() })).asked);
        }
        assert_eq!(host.root.client().link().state, jig_client::Link::Live);
        assert!(!host.playground_start_pending(), "sign-in alone is not the welcome offer");
        assert_eq!(host.playground_restart_held(), replay);
        assert_eq!(duties.show, None);

        let (accounts, forges) = admit_welcome(&mut host, duties);
        let mut blank = jig_client_test_records::accounts_record(None);
        blank.usable = false;
        let body = w::DeliveryValue::Accounts(blank).encode(&w::CEILINGS).expect("accounts delivery");
        delivery(&mut host, accounts, owned(body));
        assert!(!host.playground_start_pending(), "the forges watch has not answered");
        let empty = w::Owned {
            owner: w::Owner::Family(w::Family { number: wire::FORGE }),
            version: wire::CLIENT_VERSION,
            record: wire::forges(&f::Forges {
                forges: List::with_capacity(0),
                full: List::with_capacity(0),
                linked: false,
                playground_revision: 0,
            }),
        };
        let duties = delivery(&mut host, forges, empty.clone());
        assert_eq!(host.playground_start_pending(), replay);
        assert_eq!(duties.writes, u32::from(replay), "one kept request, only when replaying");
        assert!(
            host.playground_entry == PlaygroundEntry::Welcome,
            "the one-shot choice is spent, not a policy to retry"
        );
        assert_eq!(duties.show, None, "choosing the playground keeps the welcome address");
        let repeated = delivery(&mut host, forges, empty);
        assert_eq!(repeated.writes, 0, "a repeated delivery does not choose again");
        if replay {
            assert!(host.playground_restart_held(), "a kept start is still not Home");
            assert_eq!(host.root.pages().address(), &Address::Welcome { step: root::Step::Welcome });
            build(&mut host);
            let old = node(&host, Role::Button, "Starting over…".as_bytes());
            assert!(!host.playground_start_over(old), "the held binding cannot restart the new worker");
            assert_eq!(host.report(Report::Act { node: old, act: Act::Press }).writes, 0);
        } else {
            build(&mut host);
            let choose = node(&host, Role::Button, b"Try the playground");
            assert!(!host.playground_start_over(choose));
        }
    }
}

fn replacement_host() -> Host {
    let (mut old, _) = opened_playground_chats();
    build(&mut old);
    let restart = node(&old, Role::Button, b"Start over");
    assert!(old.playground_start_over(restart));
    let old_path = old.path.clone().expect("mounted old page");
    let mut next = old.replace_playground(23, Time::ZERO, Wall::EPOCH, 0);
    assert!(next.playground_restart_held(), "the old mount waits even before the printed link");
    assert!(next.root.pages().project().is_none());
    assert!(!next.playground_start_over(restart), "a stale press can't start a second worker");
    assert_eq!(next.report(Report::Act { node: restart, act: Act::Press }).writes, 0);
    next.fail_playground_replacement();
    assert!(next.playground_restart_held());
    assert!(next.root.playground_restart_failed());
    build(&mut next);
    let retry = node(&next, Role::Button, b"Try again");
    assert!(next.playground_start_over(retry), "only the worker failure returns to its owner");
    let mut retry = next.replace_playground(29, Time::ZERO, Wall::EPOCH, 0);
    assert!(retry.playground_restart_held());
    assert!(!retry.root.playground_restart_failed());
    assert_eq!(retry.report(Report::Place { path: Box::from(&b"/welcome"[..]) }).show, Some((old_path, true)));
    retry
}

fn admit_welcome(host: &mut Host, duties: Duties) -> (u64, u64) {
    let mut pending = duties.asked;
    let mut accounts = None;
    let mut forges = None;
    while let Some(asked) = pending.pop() {
        let Asked::Exchange { id: exchange, call, .. } = asked else { continue };
        assert_eq!(call.path.as_ref(), b"/jig/v1/batch");
        let batch = w::Batch::decode(&w::CEILINGS, &mut Reader::new(&call.body)).expect("welcome batch");
        host.report(Report::Heard(Heard::Begun { exchange, status: 200 }));
        for (place, member) in batch.members.into_boxed().into_iter().enumerate() {
            let reply = match member {
                w::Member::Open(open) => {
                    if open.subject.owner == w::Owner::Family(w::Family { number: wire::FORGE }) {
                        let envelope = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record))
                            .expect("family watch envelope");
                        let watching = f::Watching::decode(&f::CEILINGS, &mut Reader::new(&envelope.record))
                            .expect("forge watch subject");
                        if watching.watch == f::Watch::Forges {
                            assert!(forges.replace(open.watch).is_none());
                        }
                    } else if let w::Subject::Accounts =
                        w::Subject::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).expect("watch subject")
                    {
                        assert!(accounts.replace(open.watch).is_none());
                    }
                    w::OpenAnswer::Admitted.encode(&w::CEILINGS)
                }
                w::Member::Read(read) => {
                    let answer = read_welcome(read);
                    answer.encode(&w::CEILINGS)
                }
                w::Member::Close(_) => panic!("a fresh welcome only opens watches"),
            }
            .expect("welcome batch member");
            pending.extend(host.report(Report::Heard(batch_part(exchange, place, reply))).asked);
        }
        pending.extend(host.report(Report::Heard(Heard::Done { exchange })).asked);
    }
    (accounts.expect("accounts watch"), forges.expect("forges watch"))
}

fn read_welcome(read: w::Owned) -> w::ReadAnswer {
    if read.owner == w::Owner::Family(w::Family { number: wire::FORGE }) {
        let drive = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&read.record)).expect("family scope");
        let reading = f::Reading::decode(&f::CEILINGS, &mut Reader::new(&drive.record)).expect("forge read");
        if reading.read == f::Read::Deployment {
            let answer = f::DeploymentAnswer { welcome: true, owned: false, program_login: None, push: None };
            return w::ReadAnswer::Value(w::Owned { record: wire::deployment_answer(&answer), ..read });
        }
    }
    w::ReadAnswer::None(w::ReadAnswerNone { value: w::ReadNone::Unknown })
}

fn mount_playground(host: &mut Host) -> Page<'static> {
    // The transport fixture consumes its initial patches while checking the
    // first loads. Mount a fresh view at the same ordinary domain facts.
    let (bounds, words) = limits::checked(&host.env.limits).unwrap();
    host.view = view::View::new(&bounds, &host.env.limits, words, wire::FORGE);
    let mut page = super::super::page(&bounds.tree, Primary::Control);
    host.draw(&mut page, &mut Vec::new());
    page
}

#[test]
fn the_playground_fold_button_has_an_accessible_label_without_visible_text() {
    let (mut host, _) = opened_playground_chats();
    let html = mount_playground(&mut host).html();
    let (attributes, content) = html
        .split("<button ")
        .filter_map(|button| button.split_once('>'))
        .find(|(attributes, _)| attributes.contains("class=\"temper-playground-fold\""))
        .expect("the fold button");
    assert!(attributes.contains("aria-label=\"Fold the playground into the corner\""), "{attributes}");
    assert!(content.starts_with("</button>"), "the icon needs no text inside the button");
}

#[test]
fn the_phone_bar_opens_its_own_dialog_and_the_guide_over_it() {
    use skein_ui_web::page::Event as Ui;
    let (mut host, _) = opened_playground_chats();
    let mut page = mount_playground(&mut host);
    let guide_name = b"This is the playground";
    let guide = node(&host, Role::Dialog, guide_name);
    let bar = node(&host, Role::Button, b"Open playground panel");
    let click = |node| Ui::Click { node, modifier: false };
    let turn = |host: &mut Host, page: &mut Page<'_>, event| {
        let mut ops = Vec::new();
        let (node, act) = page.act(event, &mut ops).expect("ordinary dialog and button events are bound");
        assert_eq!(host.report(Report::Act { node, act }).writes, 0);
        host.draw(page, &mut ops);
    };
    assert!(page.html().contains("closedby=\"any\""));
    turn(&mut host, &mut page, Ui::Cancel { dialog: guide });
    assert!(!page.html().contains("temper-playground-guide"));
    turn(&mut host, &mut page, click(bar));
    let sheet = node(&host, Role::Dialog, b"Playground");
    let html = page.html();
    assert!(html.contains("<aside") && html.contains("temper-playground-panel"));
    let (_, sheet_html) = html.split_once("temper-playground-sheet").unwrap();
    for class in ["temper-playground-panel-head", "temper-playground-panel-body", "temper-playground-panel-foot"] {
        assert!(sheet_html.contains(class));
    }
    let dialog = host.tree().find(sheet).unwrap();
    let at = host.tree().nodes().iter().position(|node| node.id == sheet).unwrap();
    let end = at + usize::try_from(dialog.size).unwrap();
    let head = host.tree().nodes()[at..end]
        .iter()
        .find(|node| {
            node.role == Role::Button
                && node.name.as_deref() == Some(b"Playground: scripted model, in-memory forge. About the playground")
        })
        .unwrap()
        .id;
    turn(&mut host, &mut page, click(head));
    let guide = node(&host, Role::Dialog, guide_name);
    let html = page.html();
    assert!(html.find("temper-playground-sheet").unwrap() < html.find("temper-playground-guide").unwrap());
    turn(&mut host, &mut page, Ui::Cancel { dialog: guide });
    assert!(page.html().contains("temper-playground-sheet"));
    let close = node(&host, Role::Button, b"Close playground panel");
    turn(&mut host, &mut page, click(close));
    assert!(!page.html().contains("temper-playground-sheet"));
    turn(&mut host, &mut page, click(bar));
    let sheet = node(&host, Role::Dialog, b"Playground");
    turn(&mut host, &mut page, Ui::Cancel { dialog: sheet });
    assert!(!page.html().contains("temper-playground-sheet"));
}

#[test]
fn worker_replacement_keeps_the_last_main_mounted_but_inert() {
    use skein_ui_web::page::Event as Ui;
    let (mut host, watch) = opened_playground_chats();
    let chat = NEXT_CHATS[0];
    host.report(chats_delivery(watch, chat));
    let mut page = mount_playground(&mut host);
    let mut ops = Vec::new();
    let main = host.tree().nodes().iter().find(|node| node.role == Role::Main).unwrap().id;
    let before = page.html();
    assert!(before.contains(chat.1) && before.contains("temper-playground-guide"));
    let mut host = host.replace_playground(23, Time::ZERO, Wall::EPOCH, 0);
    assert!(host.root.pages().project().is_none());
    host.draw(&mut page, &mut ops);
    let after = page.html();
    assert!(after.contains(chat.1) && after.contains("temper-playground-restarting"));
    assert!(!after.contains("temper-playground-guide") && !after.contains("No project yet"));
    assert!(host.tree().find(main).unwrap().states.as_slice().contains(&skein_ui::State::Inert));
    assert!(after.contains("inert=\"\""));
    let busy = node(&host, Role::Button, "Starting over…".as_bytes());
    assert!(page.act(Ui::Click { node: busy, modifier: false }, &mut ops).is_none());
    assert!(page.act(Ui::Enter { node: busy, shift: false, composing: false }, &mut ops).is_none());
    assert!(!host.playground_start_over(busy));
    let setup = node(&host, Role::Button, b"Exit playground");
    assert!(page.act(Ui::Click { node: setup, modifier: false }, &mut ops).is_none());
}
