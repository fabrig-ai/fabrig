use skein_ui::Role;
use temper_client_domain::{self as d, Address, Place};
use temper_client_world::{
    app::Root,
    fixtures,
    front::{Joint, account_acts as accounts},
};
// The joined world supplies this address; no test visits a real issuer.
const ISSUER: &[u8] = b"https://issuer/visit";

fn view(root: &Root) -> temper_client_view::View {
    let limits = fixtures::domain_limits();
    let words = temper_client_view::words::Words::english(
        fixtures::FORGE,
        limits.client.domain.text,
        temper_client_view::words::Shell::Browser,
    )
    .expect("browser words fit");
    let bounds = fixtures::view_bounds(&limits, &words);
    let mut view = temper_client_view::View::new(&bounds, &limits, words, fixtures::FORGE);
    temper_client_view::build(
        &mut view,
        root.person(),
        fixtures::NOW,
        &mut skein_lib::Queue::with_capacity(bounds.tree.patches),
    );
    view
}
fn text(root: &Root) -> String {
    let view = view(root);
    let text: Vec<u8> =
        view.tree().nodes().iter().flat_map(|node| node.text.iter().flat_map(|run| run.text.iter().copied())).collect();
    String::from_utf8(text).expect("view text")
}
fn press(front: &mut Joint, root: &mut Root, role: Role, name: &[u8], act: skein_ui::Act) {
    let view = view(root);
    let id = view
        .tree()
        .nodes()
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name))
        .expect("flow control")
        .id;
    let event = temper_client_view::event(&view, id, act).expect("flow binding");
    accounts::event(front, root, event.into());
}
fn visited(front: &mut Joint, source: u32) {
    front.engine.send(temper_engine_domain::Event::Account(jig_domain_accounts::Event::Visited {
        source,
        address: ISSUER.into(),
    }));
}
fn visit(front: &mut Joint, root: &mut Root, source: u32) {
    visited(front, source);
    accounts::settle(front, root);
}
fn welcome_sign_in() -> (Joint, Root, u32) {
    let (mut front, mut root) = accounts::empty_plan_fixture(fixtures::SEED);
    accounts::reopen(&mut front, &mut root, Address::Welcome { step: d::Step::Model { way: None } });
    press(&mut front, &mut root, Role::Button, b"Continue with ChatGPT", skein_ui::Act::Press);
    let source = accounts::signing(&front);
    visit(&mut front, &mut root, source);
    (front, root, source)
}
fn welcome_signed_in(front: &mut Joint, root: &mut Root, source: u32, declined: bool) {
    front.engine.send(temper_engine_domain::Event::Account(jig_domain_accounts::Event::SignedIn {
        source,
        subject: b"subject".as_slice().into(),
        display: b"alice@example.com".as_slice().into(),
        declined,
        said: jig_domain_accounts::Said::default(),
    }));
    accounts::settle(front, root);
}
fn usable_sign_in_account(root: &Root, source: u32) -> u32 {
    let document = d::pages::accounts::document(root.person().client()).expect("engine account facts");
    assert!(document.usable, "the sign-in left a usable model");
    let [account] = document.accounts.as_slice() else { panic!("the sign-in made one account") };
    assert_eq!(account.provider, Some(accounts::PROVIDER));
    assert!(account.plan);
    let [sign_in] = account.sources.as_slice() else { panic!("the account has one sign-in source") };
    assert_eq!(sign_in.number, source);
    assert_eq!(sign_in.kind, jig_client::contract::AccountKind::SignIn);
    assert!(sign_in.usable, "the sign-in's source is usable");
    account.number
}
fn welcome_moves_on(front: &mut Joint, root: &mut Root, source: u32) {
    let document = d::pages::accounts::document(root.person().client()).expect("engine account facts before sign-in");
    assert!(!document.usable, "no model is usable before sign-in");
    assert!(document.accounts.iter().all(|account| account.sources.iter().all(|source| !source.usable)));
    let shown = front.shows.len();
    welcome_signed_in(front, root, source, false);
    let account = usable_sign_in_account(root, source);
    let ready = Address::Welcome { step: d::Step::Ready };
    assert_eq!(root.person().pages().address(), &ready);
    assert_eq!(&front.shows[shown..], &[(ready, true)]);
    accounts::answer_trial(front, root);
    assert!(
        view(root).tree().nodes().iter().any(|node| {
            node.role == Role::Paragraph
                && node.name.as_deref() == Some("ChatGPT plan · alice@example.com · answered in 1 s".as_bytes())
        }),
        "{}",
        text(root)
    );
    accounts::settle(front, root);
    assert_eq!(front.shows.len(), shown + 1);
    assert_eq!(front.leaves.len(), 0);
    accounts::reopen(front, root, Address::Accounts);
    assert_eq!(usable_sign_in_account(root, source), account);
}
#[test]
fn a_held_welcome_sign_in_moves_on_once_when_the_watch_makes_its_account() {
    let (mut front, mut root, source) = welcome_sign_in();
    welcome_moves_on(&mut front, &mut root, source);
}
#[test]
fn a_reloaded_welcome_sign_in_moves_on_once_when_the_watch_makes_its_account() {
    let (mut front, mut root, source) = welcome_sign_in();
    let path = d::address::print(root.person().pages().address(), None).expect("fixed page path");
    let Place::Address(address) = d::address::parse(&path) else { panic!("welcome source address") };
    accounts::reopen(&mut front, &mut root, address);
    assert_eq!(
        root.person().pages().connect_model().expect("model page").request.sign_in_state(root.person().client()),
        d::pages::accounts::SignInState::Signing { source }
    );
    welcome_moves_on(&mut front, &mut root, source);
}
#[test]
fn welcome_claude_checks_on_the_wire_from_ready_and_observes_the_host_answer() {
    use jig_client::contract::{AccountChange, Ask, AskAccountHolder};
    let (mut front, mut root) = accounts::empty_program_fixture(fixtures::SEED);
    front.deployment = (true, true);
    let address = Address::Welcome {
        step: d::Step::Model {
            way: Some(d::ModelWay { provider: accounts::PROVIDER, kind: d::WayKind::Program, source: None }),
        },
    };
    accounts::reopen(&mut front, &mut root, address.clone());
    assert!(text(&root).contains("temper program-login claude-person"), "{}", text(&root));
    let view = view(&root);
    let button = view
        .tree()
        .nodes()
        .iter()
        .find(|node| node.role == Role::Button && node.name.as_deref() == Some("I’ve signed in".as_bytes()))
        .expect("sign-in button")
        .id;
    let event = temper_client_view::event(&view, button, skein_ui::Act::Press).expect("check binding");
    let sent = accounts::event_traced(&mut front, &mut root, event.into());
    let [
        Ask::AccountChange { holder: AskAccountHolder::Own, change: AccountChange::DeclareProgram { name, .. } },
        Ask::AccountChange { holder: AskAccountHolder::Own, change: AccountChange::CheckProgram { source } },
    ] = sent.as_slice()
    else {
        panic!("declare then check on the wire: {sent:?}");
    };
    assert_eq!(name.as_ref(), b"claude-person");
    assert_eq!(
        root.person().pages().connect_model().unwrap().request.pending.as_ref().unwrap().ask,
        Ask::AccountChange { holder: AskAccountHolder::Own, change: AccountChange::CheckProgram { source: *source } }
    );
    assert_eq!(
        root.person().pages().connect_model().unwrap().check,
        d::pages::connect_model::ProgramCheck::Checking { source: *source },
        "admission isn't the host's login observation"
    );
    accounts::program_checked(&mut front, &mut root, false);
    assert_eq!(root.person().pages().address(), &Address::Welcome { step: d::Step::Ready });
    assert!(text(&root).contains("Claude Code isn’t signed in here yet."));
    assert_eq!(d::pages::welcome::model_usable(root.person()), Some(false));
}
