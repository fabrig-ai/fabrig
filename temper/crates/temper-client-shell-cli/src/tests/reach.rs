use super::fixtures::{self, Frame};
use crate::{
    arguments::{self, Class},
    limits,
};
use skein_io::kernel::Exit;
use temper_client_tools::{
    jig::{
        call::{Call, Parsed},
        json,
        table::{Keyed, Kind, Reach, Tool},
    },
    table::TOOLS,
};
use temper_fixtures::tool_calls::{EVERY_TOOL, LINK_CLIENT_CALL, LINK_FORGE_CALL};

fn example(words: &[&str]) -> Call {
    let words: Vec<_> = words.iter().map(|word| word.as_bytes()).collect();
    let Parsed::Call { call, .. } = arguments::parse(&words).expect("fixture argv") else { panic!("a tool call") };
    call
}

#[test]
fn each_rows_reach_sets_its_calls_lock() {
    let mut seen = vec![false; TOOLS.len()];
    for words in EVERY_TOOL {
        let call = example(words);
        let at = usize::from(call.tool);
        seen[at] = true;
        let lock = match TOOLS[at].reach {
            Reach::Read => false,
            Reach::Act => true,
            Reach::Shell { lock } => lock,
        };
        assert_eq!(arguments::class(&call).locks(), lock, "{words:?}");
    }
    for (row, seen) in TOOLS.iter().zip(seen) {
        assert!(seen, "no example for {row:?}");
    }
    let classes: &[(&[&str], Class)] = &[
        (LINK_CLIENT_CALL, Class::Act),
        (LINK_FORGE_CALL, Class::Act),
        (&["worker", "pause", "w1"], Class::Read),
        (&["sign-in", "link-file"], Class::SignIn),
    ];
    for (words, class) in classes {
        assert_eq!(arguments::class(&example(words)), *class, "{words:?}");
    }
}

#[test]
fn each_rows_reach_agrees_with_its_arguments_and_key() {
    const SHELL: &[&[u8]] = &[
        b"sign-in",
        b"sign-out",
        b"link",
        b"charter copy",
        b"way copy",
        b"task file",
        b"task message",
        b"account export",
        b"account connect",
        b"forge connect",
        b"forge install",
        b"forge link-client",
        b"forge link",
        b"party make",
        b"party reissue",
        b"chat attend",
        b"worker pause",
        b"worker drain",
        b"worker resume",
    ];
    for name in SHELL {
        let mut found = false;
        for row in TOOLS {
            if row.name == *name {
                assert_shell(row);
                found = true;
            }
        }
        assert!(found, "missing shell row {name:?}");
    }
    for row in TOOLS {
        if row.name == b"help" || row.name == b"pending" {
            assert_eq!(row.reach, Reach::Read);
        }
        for form in row.forms {
            for argument in *form {
                if argument.kind == Kind::File {
                    assert_shell(row);
                }
            }
        }
        match row.keyed {
            Keyed::Never => assert_ne!(row.reach, Reach::Act, "{row:?}"),
            Keyed::Optional | Keyed::Required => {
                assert!(row.reach == Reach::Act || row.reach == (Reach::Shell { lock: true }), "{row:?}");
            }
        }
    }
}

fn assert_shell(row: &Tool) {
    let Reach::Shell { .. } = row.reach else { panic!("expected a shell row: {row:?}") };
}

#[test]
fn read_examples_send_only_reads_and_watches_and_leave_files_alone() {
    const WAIT: &[&str] = &["me", "--until", "changed", "--timeout", "1s"];
    let mut seen: Vec<_> = TOOLS.iter().map(|row| vec![false; row.forms.len()]).collect();
    for words in EVERY_TOOL.iter().copied().chain([WAIT]) {
        let call = example(words);
        let at = usize::from(call.tool);
        let row = TOOLS[at];
        if row.reach != Reach::Read {
            continue;
        }
        seen[at][usize::from(call.form)] = true;
        let mut f = Frame::act_words_with(&[b"--call", b"-"], fixtures::kept_chat());
        f.call_input = json::write_call(TOOLS, &call).expect("fixture JSON").into_vec().into();
        f.refuse_reads = true;
        f.sign_in_then_deliver_me();
        if words == WAIT {
            assert_eq!(f.exit(), None, "{words:?} waits with the link live");
            f.advance_past(skein_lib::Duration::from_secs(1));
            assert_eq!(f.exit(), Some(Exit::Code(3)), "{words:?} times out");
        } else if f.exit().is_none() {
            f.advance_past(limits::DEADLINE);
        }
        assert!(f.exit().is_some(), "{words:?} did not end");
        if matches!(row.name, b"help" | b"pending") {
            assert_eq!(f.exit(), Some(Exit::Code(0)), "{words:?}: {:?}", f.stderr());
            assert_ne!(f.stdout(), b"", "{words:?}");
            assert_eq!(f.requests(), 0, "{words:?}");
        } else {
            assert!(f.routes().iter().any(|route| route.starts_with(b"/jig/v1/stream")), "{words:?}: {:?}", f.stderr());
        }
        assert!(
            f.routes().iter().all(|route| matches!(
                route.split(|byte| *byte == b'?').next().expect("route"),
                b"/jig/v1/stream" | b"/jig/v1/read" | b"/jig/v1/watch" | b"/jig/v1/unwatch" | b"/jig/v1/batch"
            )),
            "{words:?}: {:?}",
            f.routes()
        );
        assert_eq!(f.file_mutations, 0, "{words:?}");
        assert_eq!(f.locks, 0, "{words:?}");
    }
    for (row, forms) in TOOLS.iter().zip(seen) {
        if row.reach == Reach::Read {
            assert!(forms.iter().all(|used| *used), "missing read form: {row:?}, {forms:?}");
        }
    }
}

#[test]
fn forge_link_calls_wait_on_a_busy_directory_without_sending() {
    for words in [LINK_CLIENT_CALL, LINK_FORGE_CALL] {
        let mut f = Frame::read(words);
        f.lock_busy();
        assert_eq!(f.locks, 1, "{words:?}");
        assert_eq!(f.requests(), 0, "{words:?}");
        assert_eq!(f.exit(), None, "{words:?}");
        f.advance_past(limits::LOCK_TRY);
        assert_eq!(f.locks, 2, "{words:?} retried");
        assert_eq!(f.requests(), 0, "{words:?}");
        assert_eq!(f.exit(), None, "{words:?}");
        f.advance_past(skein_lib::Duration::from_nanos(limits::LOCK.as_nanos() - limits::LOCK_TRY.as_nanos() - 1));
        assert_eq!(f.exit(), None, "{words:?} stays busy until the deadline");
        f.advance_past(super::DEADLINE_TICK);
        assert_eq!(f.requests(), 0, "{words:?}");
        assert_eq!(f.stderr(), b"temper ctl: DIRECTORY is busy with another call\n", "{words:?}");
        assert_eq!(f.exit(), Some(Exit::Code(1)), "{words:?}");
    }
}

#[test]
fn forge_link_calls_take_the_lock_before_sending_and_print_the_answer() {
    use jig_client_protocol_wire as w;
    use temper_client_protocol_wire::{self as wire, v1 as f};
    const CLEAR: &[&str] = &["forge", "link-client", "3"];
    const FINISH: &[&str] = &["forge", "link", "3", "AAAAA-AAAAA"];
    const ADDRESS: &[u8] = b"https://forge.example/login/oauth/authorize?state=fixture";
    let cases: &[(&[&str], f::Outcome, &[u8])] = &[
        (LINK_CLIENT_CALL, f::Outcome::LinkClientKept, b"link client kept on forge 3; its redirect address: PUBLIC/forges/3/link\nPUBLIC is temper's public address, or its listener address if no public address is configured.\n"),
        (CLEAR, f::Outcome::LinkClientKept, b"cleared\n"),
        (LINK_FORGE_CALL, f::Outcome::Link(f::Link { address: ADDRESS.into() }), b"Open this address in a browser signed in to forge.example as yourself:\nhttps://forge.example/login/oauth/authorize?state=fixture\nforge link 3 CODE\n"),
        (FINISH, f::Outcome::Linked(f::Linked { forge: 3, user: 7, login: b"ada".as_slice().into(), host: b"forge.example".as_slice().into(), was: None, from: None }), b"linked: ada (user 7) on forge.example\n"),
    ];
    for (words, outcome, text) in cases {
        let mut f = Frame::read(words);
        f.act_retry = Some(w::KeyedAnswer::FinalAnswer(w::Owned {
            owner: w::Owner::Family(w::Family { number: wire::FORGE }),
            version: wire::CLIENT_VERSION,
            record: wire::answer(&f::Answer { outcome: outcome.clone() }),
        }));
        f.sign_in_then_deliver_me();
        assert_eq!(f.first_request_locked, Some(true), "{words:?}");
        assert_eq!(f.locks, 1, "{words:?}");
        assert!(f.opened(b"store"), "{words:?}");
        assert_eq!(f.act_attempts.len(), 1, "{words:?}");
        assert_eq!(f.exit(), Some(Exit::Code(0)), "{words:?}: {:?}", f.stderr());
        assert_eq!(f.stderr(), b"", "{words:?}");
        assert_eq!(f.stdout(), *text, "{words:?}");
    }
}
