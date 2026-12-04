use super::fixtures as f;
use jig_client::{Ask, Family, Watchable, contract as c};
use skein_lib::List;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_fixtures::tool_documents::OTHER_PROJECT;

const SHOW: &[&str] = &["dial", "show"];
const SHOW_VSR: &[&str] = &["dial", "show", "--project", "vsr"];
const KEY: &str = "vsr-dial";
const ONE_REQUEST: usize = 1;

fn signed_in() -> f::Harness {
    let mut root = f::started(List::with_capacity(f::EMPTY));
    let mut me = f::me(f::PARTY);
    let mut vsr = me.projects.get(0).expect("fixture project").clone();
    vsr.name = f::document_text(b"vsr");
    let cowsql = c::MeProject { project: OTHER_PROJECT, name: f::document_text(b"cowsql"), ..vsr.clone() };
    // Deliberately not in the dial document's key order.
    me.projects = List::from_boxed(Box::new([cowsql, vsr]));
    root.deliver(c::Delivery::Me(Box::new(me)));
    root
}

fn set(root: &mut f::Harness, project: &str, position: &str) -> u32 {
    root.submit(&["dial", "set", "--project", project, position, "--key", KEY])
}

fn family(bytes: Box<[u8]>) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}

fn shown(words: &[&str]) -> crate::jig::Printed {
    let mut root = signed_in();
    let call = root.submit(words);
    let subject = Watchable::Family {
        scope: c::Scope::Own,
        window: c::Window { rows: 0, after: None },
        record: family(wire::watching(&w::Watching { watch: w::Watch::Dial })),
    };
    let rows = List::from_boxed(Box::new([w::DialRow { project: OTHER_PROJECT, position: w::ReachDial::HandsOff }]));
    root.deliver_family(call, &subject, family(wire::dials(&w::Dials { rows })));
    root.answer(call).expect("dial show printed")
}

#[test]
fn dial_set_sends_one_keyed_request_and_prints_on_answer() {
    for (words, position, output) in [
        ("hands-off", w::ReachDial::HandsOff, b"dial: vsr hands-off\n".as_slice()),
        ("hands-on", w::ReachDial::HandsOn, b"dial: vsr hands-on\n".as_slice()),
        ("as-set", w::ReachDial::AsSet, b"dial: vsr as-set\n".as_slice()),
    ] {
        let mut root = signed_in();
        let call = set(&mut root, "vsr", words);
        assert_eq!(root.sends.len(), ONE_REQUEST);
        assert_eq!(root.sent_name(call), Some(f::named(KEY)));
        let Ask::Family { scope, record } = root.adoption_bytes(call) else { panic!("expected a forge request") };
        assert_eq!(*scope, c::Scope::Project(f::PROJECT));
        assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
        assert_eq!(
            wire::decode_requesting(&record.bytes, &w::CEILINGS).expect("valid forge request").request,
            w::Request::SetDial(w::SetDial { project: f::PROJECT, position })
        );
        assert!(root.answer(call).is_none());
        // Changed and already set both answer Dial, without fields.
        root.adoption_answer(call, w::Outcome::Dial);
        let answer = root.answer(call).expect("dial set printed");
        assert_eq!(answer.status, 0);
        assert_eq!(answer.stdout.as_ref(), output);
        assert_eq!(root.sends.len(), ONE_REQUEST);
    }
}

#[test]
fn dial_set_refuses_an_invalid_position_before_sending() {
    let mut root = f::started(List::with_capacity(f::EMPTY));
    let call = set(&mut root, "vsr", "sideways");
    let answer = root.answer(call).expect("invalid position refused even before me arrives");
    assert_eq!(answer.status, 2);
    assert_eq!(answer.stderr.as_ref(), b"sideways is no dial position: write hands-on, as-set or hands-off\n");
    assert!(root.nothing_sent());
}

#[test]
fn dial_tools_refuse_projects_not_listed_by_me() {
    let mut root = signed_in();
    for words in [
        &["dial", "set", "--project", "missing", "hands-off", "--key", KEY][..],
        &["dial", "set", "--project", "999", "hands-off", "--key", KEY],
        &["dial", "show", "--project", "missing"],
        &["dial", "show", "--project", "999"],
    ] {
        let call = root.submit(words);
        let answer = root.answer(call).expect("unknown project refused before asking the forge");
        assert_eq!(answer.status, 2);
        assert_eq!(answer.stderr.as_ref(), b"unknown project\n");
        assert!(root.nothing_sent());
    }
}

#[test]
fn dial_set_reports_when_the_forge_dials_are_full() {
    let mut root = signed_in();
    let call = set(&mut root, "vsr", "hands-off");
    root.adoption_answer(call, f::forge_refused(w::ForgeReason::TooLarge));
    let answer = root.answer(call).expect("forge refusal printed");
    assert_eq!(answer.status, 2);
    assert_eq!(answer.stderr.as_ref(), b"dial set: your dials are full\n");
}

#[test]
fn dial_set_reports_an_unknown_answer_like_other_keyed_acts() {
    let mut root = signed_in();
    let call = set(&mut root, "vsr", "hands-off");
    root.adoption_answer(call, w::Outcome::Unknown);
    let answer = root.answer(call).expect("unknown outcome printed");
    assert_eq!(answer.status, 1);
    assert_eq!(answer.stderr.as_ref(), b"unknown past retention\n");
}

#[test]
fn dial_show_lists_me_order_and_defaults_missing_rows() {
    let answer = shown(SHOW);
    assert_eq!(answer.status, 0);
    assert_eq!(answer.stdout.as_ref(), b"cowsql hands-off\nvsr as-set\n");
}

#[test]
fn dial_show_can_select_one_project() {
    let answer = shown(SHOW_VSR);
    assert_eq!(answer.status, 0);
    assert_eq!(answer.stdout.as_ref(), b"vsr as-set\n");
}

#[test]
fn dial_show_json_names_the_project_number_and_position() {
    let answer = shown(f::extended(SHOW_VSR, f::JSON_FLAG).as_slice());
    assert_eq!(answer.status, 0);
    assert_eq!(answer.stdout.as_ref(), br#"{"dials":[{"project":"vsr","number":1,"position":"as-set"}]}"#);
}
