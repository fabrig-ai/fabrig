use super::*;

#[path = "tests/whiteboard.rs"]
mod whiteboard;

const WITHIN: Duration = Duration::from_secs(60);

fn press(page: &mut Page, role: Role, name: &str) {
    let node = page.wait(&Find::exactly_named(role, name.as_bytes()), Some(&Act::Press), WITHIN).expect(name);
    page.act(node, Act::Press).expect("press");
}

#[test]
fn an_owned_forges_repository_opens_through_tempers_sign_in() {
    let mut page = Page::start(facts::start(None).expect("walk facts"), b"forge sign-in").expect("page");
    press(&mut page, Role::Link, "Set up temper");
    press(&mut page, Role::Link, "Run on this machine");
    press(&mut page, Role::Button, "Run on this machine");
    press(&mut page, Role::Button, "Continue with ChatGPT");
    press(&mut page, Role::Button, "Create your project");
    page.wait(&Find::text(b"work/hello is in hello"), None, WITHIN).expect("project created");
    page.reload(b"/hello", WITHIN).expect("reload project");
    let served = String::from_utf8_lossy(&page.served);
    assert!(
        served.contains("<meta name=\"temper-forge-sign-in\" content=\"1 forgejo http://127.0.0.1:10002 owned\">"),
        "{served}"
    );
    page.wait(&Find::text("work/hello ↗".as_bytes()), None, WITHIN)
        .unwrap_or_else(|why| panic!("repository link: {why:?}\n{}", page.html()));
    let html = page.html();
    let href = "href=\"http://127.0.0.1:10002/user/oauth2/temper?redirect_to=%2Fwork%2Fhello\"";
    assert!(
        html.split("<a ").skip(1).any(|anchor| anchor.split_once('>').is_some_and(|(head, _)| head.contains(href))),
        "{html}"
    );
}

fn quiet_page() -> Page {
    use skein_lib::Wall;
    use temper_playground::stories::A;
    let mut page = Page::start(facts::story_a(facts::SEED, Wall::EPOCH), A.name.as_bytes()).expect("page");
    let end = page.now().saturating_add(WITHIN);
    page.wait(&Find::exactly_named(Role::Button, b"Try the playground"), Some(&Act::Press), WITHIN)
        .expect("signed-in welcome");
    page.until(end, |page| Ok((!page.pending_input && !page.world().busy()).then_some(())))
        .expect("initial watch settles");
    page
}

#[test]
fn a_stream_burst_can_spend_more_than_128_credits() {
    let mut page = quiet_page();
    let at = page.now();
    let mut remaining = TURNS_AT_ONE_INSTANT + 1;
    let before = page.log();
    page.until(at.saturating_add(WITHIN), |page| {
        if remaining == 0 {
            return Ok((!page.pending_input).then_some(()));
        }
        // A nonempty SSE comment from the transport has no client action, but
        // the page owes it one read credit before the next piece can arrive.
        page.inbox.raise(Report::Fetch(fetch::Report::StreamPiece { bytes: b":\n\n".as_slice().into() }));
        page.pending_input = true;
        remaining -= 1;
        Ok(None)
    })
    .expect("the finite stream burst is progress, not a stall");
    let credits = |text: &[u8]| {
        skein_ui_web::log::read(text)
            .expect("session log")
            .entries
            .iter()
            .filter(|entry| entry.stamp.instant == at && matches!(entry.input, bridge::Input::ReadOn))
            .count()
    };
    assert_eq!(credits(&page.log()) - credits(&before), skein_lib::usize_of(TURNS_AT_ONE_INSTANT + 1));
    assert_eq!(page.now(), at);
}

#[test]
fn a_same_instant_loop_refuses_after_128_stalled_turns() {
    let mut page = quiet_page();
    let at = page.now();
    let mut stalled = 0;
    let answer = page.until(at.saturating_add(WITHIN), |page| {
        page.inbox.raise(Report::Due);
        page.pending_input = true;
        stalled += 1;
        Ok::<Option<()>, _>(None)
    });
    assert_eq!(answer, Err(Failed::Turns));
    assert_eq!(stalled, TURNS_AT_ONE_INSTANT);
    assert_eq!(page.now(), at);
}
