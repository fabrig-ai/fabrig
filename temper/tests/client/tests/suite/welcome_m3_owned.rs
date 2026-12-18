//! An owned Forgejo's welcome waiting on a delivery order the world cannot yet pin. The rest are carried by the
//! view's and the domain's own tests.
use jig_client_kit::harness::App;
use skein_lib::Queue;
use temper_client_domain::{Address, Choice, Step};
use temper_client_world::{
    app::{Root, Temper, View},
    fixtures,
    front::{Joint, account_acts as h},
};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;

fn draw(root: &Root) -> View {
    let (_, mut view) = Temper::new(fixtures::SEED);
    let mut patches = Queue::with_capacity(Temper::view_limits(&view).patches);
    Temper::build(&mut view, root, &mut patches);
    view
}
fn text(root: &Root) -> String {
    let view = draw(root);
    Temper::tree(&view)
        .nodes()
        .iter()
        .flat_map(|n| n.text.iter())
        .map(|r| String::from_utf8_lossy(&r.text))
        .collect::<Vec<_>>()
        .join("")
}
fn act(front: &mut Joint, root: &mut Root, role: skein_ui::Role, name: &[u8], action: skein_ui::Act) {
    let mut view = draw(root);
    let node = Temper::tree(&view)
        .nodes()
        .iter()
        .find(|n| n.role == role && n.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("missing {}", String::from_utf8_lossy(name)))
        .id;
    let event = Temper::act(&mut view, node, action).expect("offered act");
    h::event(front, root, event);
}

#[test]
#[ignore = "backlog: the Model step drops the requested target until the first box status (a delivery order)"]
fn accepted_owned_setup_keeps_its_target_on_model_before_box_status_arrives() {
    let (mut front, mut root) = h::forge_fixture(fixtures::SEED);
    h::event(
        &mut front,
        &mut root,
        Temper::went(Address::Welcome { step: Step::Forge { forge: Some(Choice::Owned) } }),
    );
    act(&mut front, &mut root, skein_ui::Role::Button, b"Run on this machine", skein_ui::Act::Press);
    let (forge, request) = front.set_ups()[0];
    // Admission precedes the box's first status: the request still supplies the target.
    front.engine.send(engine::Event::Forge(Box::new(forge::Event::SetUpAnswered {
        forge,
        request,
        answer: forge::SetUpAnswer::SettingUp,
    })));
    front.engine.settle();
    h::settle(&mut front, &mut root);
    let shown = text(&root);
    assert!(
        Temper::tree(&draw(&root)).nodes().iter().any(|n| {
            n.role == skein_ui::Role::Heading { level: 1 } && n.name.as_deref() == Some(b"Connect a model")
        }),
        "{shown}"
    );
    assert!(shown.contains("work/hello, into the new project Hello"), "{shown}");
}
