//! File input over the scripted CDP pipe (skein/docs/design/testing/browser-operations.md, 1).

use skein_browser::Limits;
use skein_browser::boundary::{Event, Refusal, Request, Trouble, Upload};
use skein_browser::wire::decode::{Document, Value};
use skein_browser_world::world::{Fault, World};
use skein_lib::{List, Token, base64};

mod hosted;

const PAGE: Token = Token::new(3);
const OP: Token = Token::new(4);
const CALL: &[u8] = b"Runtime.callFunctionOn";
const RESOLVE: &[u8] = b"DOM.resolveNode";
const CHOOSER: &str = r#"{"method":"Page.fileChooserOpened","sessionId":"s1","params":{"backendNodeId":42,"mode":"selectMultiple","frameId":"f1"}}"#;
const FILE: &[u8] = b"hello";
const NAME: &[u8] = b"a.txt";
const MIME: &[u8] = b"text/plain";

fn file(bytes: Box<[u8]>) -> List<Upload> {
    List::from_boxed(Box::new([Upload { name: NAME.into(), kind: MIME.into(), bytes }]))
}

fn open(limits: Limits) -> World {
    let mut world = World::with_limits(limits);
    world.start();
    world.open();
    world.sent.clear();
    world
}

fn commands(world: &World) -> Vec<Document> {
    world
        .sent
        .iter()
        .map(|bytes| {
            Document::parse(bytes.strip_suffix(b"\0").expect("frame"), world.env.limits.command).expect("command")
        })
        .collect()
}

fn params<'a>(command: &'a Document, method: &[u8]) -> Value<'a> {
    let root = command.root();
    assert_eq!(text(root, b"method").as_ref(), method);
    assert_eq!(text(root, b"sessionId").as_ref(), b"s1");
    root.get(b"params").expect("params")
}

fn text(value: Value<'_>, key: &[u8]) -> Box<[u8]> {
    value.get(key).and_then(Value::text).expect("text field")
}

fn number(value: Value<'_>, key: &[u8]) -> i64 {
    value.get(key).and_then(Value::i64).expect("number field")
}

fn done(world: &mut World, op: Token) {
    assert!(matches!(world.above.pop(), Some(Event::Done { op: got }) if got == op));
    assert!(world.above.is_empty());
}

fn check_file(call: Value<'_>, bytes: &[u8]) {
    let source = text(call, b"functionDeclaration");
    assert!(!source.windows(NAME.len()).any(|part| part == NAME), "the name is data, not code");
    assert_eq!(text(call, b"objectId").as_ref(), b"scope-7");
    let arguments = call.get(b"arguments").and_then(Value::array).expect("arguments");
    let mut files =
        arguments.into_iter().next().and_then(|arg| arg.get(b"value")).and_then(Value::array).expect("files argument");
    let file = files.next().expect("one file");
    assert!(files.next().is_none());
    assert_eq!(text(file, b"name").as_ref(), NAME);
    assert_eq!(text(file, b"kind").as_ref(), MIME);
    assert_eq!(base64::decode(base64::Alphabet::Standard, &text(file, b"bytes"), 128).expect("base64").as_ref(), bytes);
}

fn uses(source: &[u8], code: &[u8]) {
    assert!(source.windows(code.len()).any(|part| part == code), "missing {}", String::from_utf8_lossy(code));
}

#[test]
fn a_chooser_takes_armed_files_once_or_cancels_with_an_empty_list() {
    let mut world = open(Limits::default());
    let cancel = Token::new(5);
    for (op, files) in [(OP, file(FILE.into())), (cancel, List::with_capacity(0))] {
        world.ask(Request::Choose { page: PAGE, op, files });
        done(&mut world, op);
        assert!(world.sent.is_empty(), "arming does not touch the DOM");
        world.notify(CHOOSER.into());
        assert!(world.above.is_empty(), "an answered chooser has no second terminal");
        let sent = commands(&world);
        let [resolve, call, release] = sent.as_slice() else { panic!("resolve, call and release") };
        assert_eq!(number(params(resolve, RESOLVE), b"backendNodeId"), 42);
        let call = params(call, CALL);
        let source = text(call, b"functionDeclaration");
        if op == OP {
            check_file(call, FILE);
            let assign = b"this.files = transfer.files;";
            let input = b"new Event('input'";
            let change = b"new Event('change'";
            let offsets = [assign.as_slice(), input, change]
                .map(|code| source.windows(code.len()).position(|part| part == code).expect("chooser steps"));
            assert!(offsets.windows(2).all(|pair| pair[0] < pair[1]));
        } else {
            let files = call
                .get(b"arguments")
                .and_then(Value::array)
                .and_then(|mut args| args.next())
                .and_then(|arg| arg.get(b"value"))
                .and_then(Value::array)
                .expect("files argument");
            assert_eq!(files.count(), 0);
            uses(&source, b"if (files.length === 0)");
            uses(&source, b"new Event('cancel'");
        }
        assert_eq!(text(params(release, b"Runtime.releaseObject"), b"objectId").as_ref(), b"scope-7");
        world.sent.clear();
        world.notify(CHOOSER.into());
        let Some(Event::Trouble { page, trouble: Trouble::FileChooser, text, .. }) = world.above.pop() else {
            panic!("an unarmed chooser is trouble")
        };
        assert_eq!(page, PAGE);
        uses(&text, b"opened without files armed");
        assert!(world.sent.is_empty() && world.above.is_empty());
    }
}

#[test]
fn a_drop_scrolls_hit_tests_and_dispatches_at_the_centre() {
    let mut world = open(Limits::default());
    world.metrics = r#"{"cssVisualViewport":{"pageX":10,"pageY":200}}"#.into();
    world.fault(CALL, Fault::Delay);
    world.ask(Request::Drop { page: PAGE, op: OP, node: 7, files: file(FILE.into()) });
    assert!(world.above.is_empty(), "no Done before dispatch finishes");
    let sent = commands(&world);
    let [scroll, quads, metrics, hit, resolve, call] = sent.as_slice() else { panic!("drop geometry then dispatch") };
    assert_eq!(number(params(scroll, b"DOM.scrollIntoViewIfNeeded"), b"backendNodeId"), 7);
    assert_eq!(number(params(quads, b"DOM.getContentQuads"), b"backendNodeId"), 7);
    params(metrics, b"Page.getLayoutMetrics");
    params(hit, b"DOM.getNodeForLocation");
    assert_eq!(number(params(resolve, RESOLVE), b"backendNodeId"), 7);
    let call = params(call, CALL);
    check_file(call, FILE);
    uses(&text(call, b"functionDeclaration"), b"['dragenter', 'dragover', 'drop']");
    uses(&text(call, b"functionDeclaration"), b"dataTransfer: transfer");
    let args: Vec<_> = call.get(b"arguments").and_then(Value::array).expect("arguments").collect();
    let [_, x, y] = args.as_slice() else { panic!("files and viewport point") };
    assert_eq!((number(*x, b"value"), number(*y, b"value")), (60, 25));
    assert_eq!(world.hit_points, [(70, 225)], "hit test in document coordinates");
    world.release_delayed();
    done(&mut world, OP);
}

#[test]
fn a_hidden_or_covered_drop_does_not_dispatch() {
    for why in [Refusal::Hidden, Refusal::Covered] {
        let mut world = open(Limits::default());
        world.hidden = why == Refusal::Hidden;
        world.covered = why == Refusal::Covered;
        world.ask(Request::Drop { page: PAGE, op: OP, node: 7, files: file(FILE.into()) });
        let Some(Event::Refused { op, why: got, .. }) = world.above.pop() else { panic!("drop refused {why:?}") };
        assert_eq!((op, got), (OP, why));
        assert!(world.above.is_empty());
        for command in commands(&world) {
            let method = text(command.root(), b"method");
            assert_ne!(method.as_ref(), CALL);
            assert_ne!(method.as_ref(), RESOLVE);
            assert_ne!(method.as_ref(), b"Input.dispatchMouseEvent");
        }
    }
}

#[test]
fn a_paste_focuses_then_dispatches_one_clipboard_event_with_only_files() {
    let mut world = open(Limits::default());
    let bytes = b"\0\xff\r\n";
    world.fault(CALL, Fault::Delay);
    world.ask(Request::Paste { page: PAGE, op: OP, node: 7, files: file(bytes.as_slice().into()) });
    assert!(world.above.is_empty(), "no Done before dispatch finishes");
    let sent = commands(&world);
    let [focus, resolve, call] = sent.as_slice() else { panic!("focus, resolve, then paste") };
    assert_eq!(number(params(focus, b"DOM.focus"), b"backendNodeId"), 7);
    assert_eq!(number(params(resolve, RESOLVE), b"backendNodeId"), 7);
    let call = params(call, CALL);
    check_file(call, bytes);
    assert_eq!(call.get(b"arguments").and_then(Value::array).expect("arguments").count(), 1);
    let source = text(call, b"functionDeclaration");
    uses(&source, b"activeElement");
    uses(&source, b"new ClipboardEvent('paste'");
    uses(&source, b"clipboardData: transfer");
    world.release_delayed();
    done(&mut world, OP);
}

#[test]
fn a_file_command_must_fit_the_message_and_command_bounds() {
    // These bytes and their base64 alone fit either bound; the enclosing command does not.
    const BOUND: u32 = 1200;
    const BYTES: usize = 840;
    let defaults = Limits::default();
    for limits in [Limits { message: BOUND, ..defaults }, Limits { command: BOUND, ..defaults }] {
        let mut world = open(limits);
        world.ask(Request::Choose { page: PAGE, op: OP, files: file(vec![0; BYTES].into_boxed_slice()) });
        assert!(matches!(world.above.pop(), Some(Event::Refused { op: OP, why: Refusal::Limit, .. })));
        assert!(world.sent.is_empty() && world.above.is_empty());
        world.notify(CHOOSER.into());
        assert!(matches!(world.above.pop(), Some(Event::Trouble { page: PAGE, trouble: Trouble::FileChooser, .. })));
    }
}
