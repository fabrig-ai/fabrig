//! A limited plan's waiting task goes on once its key is moved first: the one point that needs the page, the
//! engine and its waiting task joined (the rest of the accounts page's rows are `temper-client-domain`'s and
//! `temper-client-view`'s, the engine's choice of source is jig's).
use jig_client::contract as c;
use skein_ui::{Act, Role};
use temper_client_domain::{self as d, Address, Place};
use temper_client_world::{
    app::Root,
    fixtures,
    front::{Joint, account_acts as accounts},
};
fn view(root: &Root) -> temper_client_view::View {
    let limits = fixtures::domain_limits();
    let words = fixtures::phrasebooks(&limits);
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
fn go(front: &mut Joint, root: &mut Root, address: Address) {
    accounts::event(front, root, d::Event::Went { place: Place::Address(address) }.into());
}
fn press(front: &mut Joint, root: &mut Root, role: Role, name: &[u8], act: Act) {
    let view = view(root);
    let node =
        view.tree().nodes().iter().find(|n| n.role == role && n.name.as_deref() == Some(name)).expect("row control").id;
    let event = temper_client_view::event(&view, node, act).expect("row act");
    accounts::event(front, root, event.into());
}
fn add_key(front: &mut Joint, root: &mut Root) -> u32 {
    press(front, root, Role::Button, b"Add an API key", Act::Press);
    press(
        front,
        root,
        Role::TextField,
        b"Key (pasted once)",
        Act::Input { value: b"test-private-key".as_slice().into() },
    );
    press(front, root, Role::Button, b"Add key", Act::Press);
    let source = accounts::kept(front);
    accounts::settle(front, root);
    source
}
#[test]
fn a_limited_accounts_task_waits_until_its_key_is_moved_first() {
    let (mut front, mut root, plan) = accounts::signed_in_plan(fixtures::SEED);
    let key = add_key(&mut front, &mut root);
    front.engine.hello(skein_lib::Token::new(7));
    front.engine.settle();
    front
        .engine
        .send(temper_engine_domain::Event::Account(jig_domain_accounts::Event::Limited { account: plan, reset: None }));
    accounts::settle(&mut front, &mut root);
    let account = d::pages::accounts::document(root.person().client())
        .expect("account story fixture")
        .accounts
        .get(0)
        .expect("account story fixture")
        .number;
    let waiting = accounts::account_chat(&mut front, account);
    accounts::settle(&mut front, &mut root);
    go(&mut front, &mut root, Address::Chat { task: waiting });
    let task = root.person().pages().chat().expect("created chat").task(root.person().client()).expect("task document");
    assert!(
        matches!(task.run_wait, Some(c::TaskRunWait::Account { account: Some(number), source: Some(source), .. }) if number == account && source == plan),
        "{:?}",
        task.run_wait
    );
    go(&mut front, &mut root, Address::Accounts);
    press(&mut front, &mut root, Role::Button, b"Use the API key first", Act::Press);
    let doc = d::pages::accounts::document(root.person().client()).expect("account story fixture");
    let row = doc.accounts.get(0).expect("account story fixture");
    assert_eq!(row.sources.get(0).expect("account story fixture").number, key);
    assert_eq!(row.sources.get(1).expect("account story fixture").number, plan);
    go(&mut front, &mut root, Address::Chat { task: waiting });
    let task = root
        .person()
        .pages()
        .chat()
        .expect("account story fixture")
        .task(root.person().client())
        .expect("account story fixture");
    assert!(task.run_wait.is_none(), "{:?}", task.run_wait);
}
