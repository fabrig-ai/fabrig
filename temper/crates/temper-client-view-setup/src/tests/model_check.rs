//! Model’s line, its states and controls (temper/docs/design/client/pages/README.md).
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "tests inspect semantic trees and decoded controls"
)]
use super::fixtures::{self as f, connect_model as model};
use crate::{
    accounts::Bindings,
    look,
    pages::model_check::{self, Answer, First, State, Trial},
    words::Words,
};
use skein_ui::{Builder, Role, Tree};
use temper_client_domain::{
    self as d, Address, Step,
    pages::{accounts::Way, connect_model::Act},
};
use temper_client_protocol_wire::v1::Record;
const WAY: Way = Way::Program { provider: 17 };
fn claude(state: State) -> Trial {
    Trial {
        account: b"Claude subscription".as_slice().into(),
        account_number: None,
        who: b"Claude".as_slice().into(),
        detail: Some(b"through Claude Code, signed in".as_slice().into()),
        first: First::Subscription,
        state,
    }
}
fn bindings() -> Bindings {
    let limits = f::limits();
    Bindings::new(limits.client.domain.accounts, limits.row_uses, 1)
}
fn ready_root() -> d::Domain {
    let (mut root, watch) = f::welcome::model_with_forge(d::WayKind::Program);
    let mut doc = d::pages::accounts::document(root.client()).unwrap().clone();
    doc.usable = false;
    doc.settled = false;
    f::accounts::deliver(&mut root, watch, doc);
    let name = root.pages().account_name();
    model::sent(&mut root, Act::SignedIn { name, way: WAY });
    f::root_event(&mut root, d::Event::Went { place: d::Place::Address(Address::Welcome { step: Step::Ready }) });
    root
}
fn drawn(w: &Words, trial: &Trial) -> Tree {
    let mut b = Builder::new(&f::tree_limits());
    model_check::line(&mut b, &ready_root(), w, &mut bindings(), trial, model_check::Place::Welcome);
    b.finish()
}
pub(crate) fn position(tree: &Tree, role: Role, name: &[u8]) -> usize {
    tree.nodes()
        .iter()
        .position(|n| n.role == role && n.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("missing {role:?}: {}", String::from_utf8_lossy(name)))
}
fn styled(tree: &Tree, style: skein_ui::Style) -> bool {
    tree.nodes().iter().any(|n| n.styles.as_slice().contains(&style))
}
fn items(tree: &Tree) -> Vec<&skein_ui::Node> {
    tree.nodes().iter().filter(|n| n.role == Role::Item).collect()
}
pub(crate) fn print(tree: &Tree) -> String {
    let mut print = skein_ui_text::Print::new(&f::tree_limits()).unwrap();
    skein_ui_text::render(tree, b"temper", None, &mut print);
    String::from_utf8(print.text.as_slice().to_vec()).unwrap()
}
fn stopped(at: usize, answer: Option<Answer>) -> Trial {
    claude(State::Stopped { at, why: b"Sign-in expired. Sign in again, then try again.".as_slice().into(), answer })
}
#[test]
fn running_marks_each_step_and_only_the_browser_has_a_bar() {
    for at in 0..3 {
        for w in [f::words(), f::browser_words()] {
            let tree = drawn(&w, &claude(State::Running { at }));
            let step = ["Signed in to your subscription", "Claude Code starts on this machine", "Claude answers"][at];
            let mut name = String::from("Claude subscription · trying: ");
            name.push_str(step);
            let line = position(&tree, Role::Paragraph, name.as_bytes());
            assert!(!String::from_utf8_lossy(&f::text(&tree)).contains("one short message"));
            let disclosure = position(&tree, Role::Disclosure, b"Each step");
            assert!(line < disclosure);
            assert_eq!(styled(&tree, look::FLOW_BUSY), w.shell == crate::words::Shell::Browser);
            assert_eq!(tree.nodes().iter().any(|n| n.role == Role::Progress), w.shell == crate::words::Shell::Browser);
            assert_eq!(items(&tree).len(), 3);
            for (index, item) in items(&tree).iter().enumerate() {
                assert_eq!(item.styles.as_slice().contains(&look::FLOW_DONE), index < at);
                assert_eq!(item.states.as_slice().contains(&skein_ui::State::Current), index == at);
            }
            if w.shell == crate::words::Shell::Terminal {
                assert!(print(&tree).contains(&name));
            }
        }
    }
}
#[test]
fn usable_and_answered_are_ticked_without_each_step_and_only_answered_has_a_time() {
    for answered in [false, true] {
        for w in [f::words(), f::browser_words()] {
            let tree = drawn(&w, &claude(if answered { State::Answered { seconds: 6 } } else { State::Usable }));
            let mut name = String::from("Claude subscription · through Claude Code, signed in");
            if answered {
                name.push_str(" · answered in 6 s");
            }
            let line = position(&tree, Role::Paragraph, name.as_bytes());
            assert!(tree.nodes()[line].styles.as_slice().contains(&look::FLOW_DONE));
            assert!(!tree.nodes().iter().any(|n| n.role == Role::Disclosure || n.role == Role::Progress));
            assert_eq!(String::from_utf8_lossy(&f::text(&tree)).contains("answered in"), answered);
            if w.shell == crate::words::Shell::Terminal {
                let mut expected = String::from("✓ ");
                expected.push_str(&name);
                assert!(print(&tree).contains(&expected));
            }
        }
    }
}
#[test]
fn stopped_says_why_then_controls_then_each_step_in_both_shells() {
    for at in 0..3 {
        for w in [f::words(), f::browser_words()] {
            let tree = drawn(&w, &stopped(at, Some(Answer::SignIn { way: WAY })));
            let line = position(&tree, Role::Paragraph, "Claude subscription · Claude didn’t answer".as_bytes());
            let why = position(&tree, Role::Paragraph, b"Sign-in expired. Sign in again, then try again.");
            let retry = position(&tree, Role::Button, b"Try again");
            let sign_in = position(&tree, Role::Link, b"Sign in again");
            let disclosure = position(&tree, Role::Disclosure, b"Each step");
            assert!(line < why && why < retry && retry < sign_in && sign_in < disclosure);
            assert!(tree.nodes()[line].styles.as_slice().contains(&look::FLOW_FAILED));
            assert!(tree.nodes()[why].styles.as_slice().contains(&look::WELCOME_STATUS_WHY));
            assert!(tree.nodes()[retry].styles.as_slice().contains(&look::FLOW_SECONDARY));
            assert!(tree.nodes()[sign_in].styles.as_slice().contains(&look::FLOW_QUIET));
            assert!(styled(&tree, look::WELCOME_STATUS_ACTS));
            assert!(f::find(&tree, Role::Status, b"stopped").is_some());
            assert!(!tree.nodes().iter().any(|n| n.role == Role::Progress));
            for (index, item) in items(&tree).iter().enumerate() {
                assert_eq!(item.styles.as_slice().contains(&look::FLOW_DONE), index < at);
                assert_eq!(item.styles.as_slice().contains(&look::FLOW_FAILED), index == at);
            }
            if w.shell == crate::words::Shell::Terminal {
                assert!(print(&tree).contains("Claude subscription · Claude didn’t answer"));
            }
        }
    }
}
#[test]
fn a_plan_or_key_has_two_steps_with_the_first_already_done() {
    for (key, account, first_line) in
        [(false, "ChatGPT plan", "Signed in to your ChatGPT plan"), (true, "OpenAI API key", "Key added")]
    {
        for state in [
            State::Running { at: 1 },
            State::Answered { seconds: 6 },
            State::Stopped { at: 1, why: b"Stopped".as_slice().into(), answer: None },
            State::Limited { passed: false, why: b"Reached its usage limit.".as_slice().into() },
        ] {
            let running = match state {
                State::Running { .. } => true,
                State::Usable | State::Answered { .. } | State::Stopped { .. } | State::Limited { .. } => false,
            };
            let trial = Trial {
                first: if key { First::Key } else { First::Plan },
                account_number: None,
                account: account.as_bytes().into(),
                who: b"ChatGPT".as_slice().into(),
                detail: None,
                state,
            };
            for w in [f::words(), f::browser_words()] {
                let tree = drawn(&w, &trial);
                let text = String::from_utf8_lossy(&f::text(&tree)).into_owned();
                assert_eq!(text.contains("one short message"), key && running);
                if let State::Limited { .. } = trial.state {
                    let steps = items(&tree);
                    assert_eq!(steps.len(), 2);
                    assert!(steps[0].styles.as_slice().contains(&look::FLOW_DONE));
                    assert!(steps[1].styles.as_slice().contains(&look::FLOW_FAILED));
                }
                if !running {
                    assert!(!print(&tree).contains("one short message"));
                    continue;
                }
                let mut name = String::from(account);
                name.push_str(" · trying: ChatGPT answers");
                if key {
                    name.push_str(" · one short message");
                }
                let at = position(&tree, Role::Paragraph, name.as_bytes());
                if w.shell == crate::words::Shell::Browser {
                    let paragraph = &tree.nodes()[at..at + usize::try_from(tree.nodes()[at].size).unwrap()];
                    let details: Vec<_> =
                        paragraph.iter().filter(|n| n.styles.as_slice().contains(&look::FLOW_MUTED)).collect();
                    let expected: &[&str] = if key {
                        &["Trying: ChatGPT answers", "one short message"]
                    } else {
                        &["Trying: ChatGPT answers"]
                    };
                    assert_eq!(details.len(), expected.len());
                    for (detail, expected) in details.iter().zip(expected) {
                        assert_eq!(f::nodes_text(core::slice::from_ref(*detail)).as_ref(), expected.as_bytes());
                    }
                } else {
                    assert!(print(&tree).contains(&name));
                }
                assert_eq!(items(&tree).len(), 2);
                assert!(items(&tree)[0].styles.as_slice().contains(&look::FLOW_DONE));
                assert!(items(&tree)[1].states.as_slice().contains(&skein_ui::State::Current));
                assert!(text.contains(first_line));
                assert!(text.contains("ChatGPT answers"));
                assert!(!text.contains("Code starts"));
            }
        }
    }
}

#[test]
fn stopped_controls_retry_and_link_to_the_reason_or_all_ways() {
    let root = ready_root();
    for has_answer in [false, true] {
        let mut bindings = bindings();
        let mut b = Builder::new(&f::tree_limits());
        model_check::line(
            &mut b,
            &root,
            &f::browser_words(),
            &mut bindings,
            &stopped(1, if has_answer { Some(Answer::SignIn { way: WAY }) } else { None }),
            model_check::Place::Welcome,
        );
        let tree = b.finish();
        let controls: Vec<_> = tree.nodes().iter().filter(|n| n.role == Role::Button || n.role == Role::Link).collect();
        assert_eq!(controls.len(), 2);
        let expected = [
            d::pages::Act::ConnectModel(Act::SignedIn { name: root.pages().account_name(), way: WAY }),
            d::pages::Act::Go {
                address: Address::Welcome {
                    step: Step::Model {
                        way: if has_answer { Some(d::pages::connect_model::model_way(WAY)) } else { None },
                    },
                },
            },
        ];
        assert_eq!(
            controls[1].name.as_deref(),
            Some(if has_answer { b"Sign in again".as_slice() } else { b"All ways" })
        );
        for (node, expected) in controls.iter().zip(expected) {
            let binding = node.binding.or(node.link).unwrap();
            let Some(d::Event::Act { action }) = bindings.decode(binding.token, skein_ui::Act::Press) else {
                panic!("control acts")
            };
            assert_eq!(action, d::Action::Pages(expected));
        }
    }
}

use jig_client::contract as c;
use skein_lib::{List, Queue, Token, Writer};
use temper_client_protocol_wire::{self as wire, v1 as v};
fn event(root: &mut d::Domain, event: d::Event) -> Queue<d::Request> {
    let mut out = Queue::uncapped();
    d::step(root, &skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits: f::limits() }, event, &mut out);
    out
}
fn up(root: &mut d::Domain, up: jig_client::Up) -> Queue<d::Request> {
    event(root, d::Event::Client { event: jig_client::Event::Up { up } })
}
fn opening(out: &Queue<d::Request>, subject: jig_client::Watchable) -> Token {
    if subject == jig_client::Watchable::Jig(c::Subject::Me) {
        return Token::new(0);
    }
    out.iter()
        .find_map(|r| {
            if let d::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down { down: jig_client::Down::Open { watch, subject: found, .. } },
            } = r
            {
                (*found == subject).then_some(*watch)
            } else {
                None
            }
        })
        .expect("watch opened")
}
pub(crate) fn fed(kind: d::WayKind) -> (d::Domain, Token, Token) {
    let (offered, _) = f::welcome::model_with_forge(kind);
    let me = d::pages::accounts::current_me(offered.client()).unwrap().clone();
    let mut root = d::unlinked(&f::limits(), f::SEED);
    let mut out =
        event(&mut root, d::Event::Client { event: jig_client::Event::StartUnlinked { kept: List::with_capacity(0) } });
    let mut more = event(
        &mut root,
        d::Event::Start {
            address: Address::Welcome { step: Step::Ready },
            kept: List::with_capacity(0),
            with: Some(jig_client::With::Transport),
        },
    );
    while let Some(r) = more.pop() {
        out.push(r);
    }
    let mut more = up(&mut root, jig_client::Up::Served { served: true });
    while let Some(r) = more.pop() {
        out.push(r);
    }
    let me_watch = opening(&out, jig_client::Watchable::Jig(c::Subject::Me));
    let mut more = up(
        &mut root,
        jig_client::Up::Watched { watch: me_watch, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))) },
    );
    while let Some(r) = more.pop() {
        out.push(r);
    }
    let accounts = opening(&out, jig_client::Watchable::Jig(c::Subject::Accounts));
    let trials = opening(&out, d::forge::trials::watch(&f::limits().forge).unwrap());
    for request in &out {
        if let d::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Read { read, what: jig_client::Readable::Family { record, .. } },
                },
        } = request
            && wire::decode_reading(&record.bytes, &v::CEILINGS).unwrap().read == v::Read::Deployment
        {
            f::deliver_deployment(&mut root, *read, true, true);
        }
    }
    let forges = opening(&out, d::forge::forges::watch(&f::limits().forge).unwrap());
    let forges_doc = v::Forges {
        playground_revision: 0,
        forges: f::connect_forge::first_rows(f::connect_forge::connected(), f::connect_forge::made()),
        full: List::with_capacity(0),
        linked: false,
    };
    up(
        &mut root,
        jig_client::Up::FamilyDelivered {
            watch: forges,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::forges(&forges_doc),
            },
            digest: [0; 32],
        },
    );
    let mut doc = f::accounts::card_document(
        if kind == d::WayKind::Program { b"anthropic" } else { b"openai" },
        b"owner",
        match kind {
            d::WayKind::Program => c::AccountKind::Program,
            d::WayKind::SignIn => c::AccountKind::SignIn,
            d::WayKind::Key => c::AccountKind::Key,
        },
    );
    doc.cut = false;
    doc.accounts.get_mut(0).unwrap().cut = false;
    f::accounts::deliver(&mut root, accounts, doc);
    assert!(d::pages::accounts::document(root.client()).is_some(), "accounts delivered");
    event(&mut root, d::Event::Act { action: d::Action::Forge(d::forge::Act::TryAccount { account: 1, again: true }) });
    (root, trials, accounts)
}
pub(crate) fn row(step: v::TrialStep, state: v::TrialState) -> v::TrialRow {
    v::TrialRow { run_wait: None, account: 1, task: Some(91), took: None, step, state }
}
pub(crate) fn rows(root: &mut d::Domain, watch: Token, rows: &[v::TrialRow]) -> Queue<d::Request> {
    let doc = v::Trials { rows: List::from_boxed(rows.into()) };
    let mut writer = Writer::new(
        usize::try_from(doc.measure(&temper_client_protocol_wire::v1::CEILINGS).expect("within ceilings")).unwrap(),
    );
    doc.write(&temper_client_protocol_wire::v1::CEILINGS, &mut writer).unwrap();
    up(
        root,
        jig_client::Up::FamilyDelivered {
            watch,
            record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: writer.finish() },
            digest: [0; 32],
        },
    )
}
pub(crate) fn failed(why: v::TrialWhy) -> v::TrialState {
    v::TrialState::Failed(v::TrialFailed { why })
}
pub(crate) fn from_root(root: &d::Domain, w: &Words) -> (Tree, Bindings) {
    let mut b = Builder::new(&f::tree_limits());
    let mut bindings = bindings();
    model_check::line(
        &mut b,
        root,
        w,
        &mut bindings,
        &model_check::trial(root, w, &mut crate::words::Times::new(f::NOW)).unwrap(),
        model_check::Place::Welcome,
    );
    (b.finish(), bindings)
}
#[test]
fn trial_rows_feed_the_steps_answer_and_ask_gap_in_both_shells() {
    for (kind, email, detail) in [
        (d::WayKind::Program, None, Some("through Claude Code, signed in")),
        (d::WayKind::SignIn, None, Some("owner")),
        (d::WayKind::Key, None, Some("billed to the key’s organization")),
        (
            d::WayKind::Program,
            Some(b"alice@example.com".as_slice()),
            Some("through Claude Code, signed in · alice@example.com"),
        ),
        (d::WayKind::SignIn, Some(b"alice@example.com".as_slice()), Some("alice@example.com")),
    ] {
        let (mut root, watch, accounts) = fed(kind);
        let mut doc = d::pages::accounts::document(root.client()).unwrap().clone();
        doc.accounts.get_mut(0).unwrap().facts = f::accounts::email_facts(email);
        f::accounts::deliver(&mut root, accounts, doc);
        assert_eq!(root.forge().trial_asked(), Some(1));
        for (step, state, at) in [
            (v::TrialStep::Starts, v::TrialState::Running, 1),
            (v::TrialStep::Answers, v::TrialState::Running, if kind == d::WayKind::Program { 2 } else { 1 }),
        ] {
            for w in [f::words(), f::browser_words()] {
                let trial = model_check::trial(&root, &w, &mut crate::words::Times::new(f::NOW)).unwrap();
                let State::Running { .. } = trial.state else { panic!("ask and running never ticked") };
                rows(&mut root, watch, &[row(step.clone(), state.clone())]);
                let (tree, _) = from_root(&root, &w);
                let steps = items(&tree);
                assert_eq!(steps.len(), if kind == d::WayKind::Program { 3 } else { 2 });
                for (i, node) in steps.iter().enumerate() {
                    assert_eq!(node.states.as_slice().contains(&skein_ui::State::Current), i == at);
                    assert_eq!(node.styles.as_slice().contains(&look::FLOW_DONE), i < at);
                }
                assert!(!tree.nodes().iter().any(|n| n.name.as_deref() == Some(b"Try again")));
                if w.shell == crate::words::Shell::Terminal {
                    assert!(print(&tree).contains("trying:"));
                }
            }
        }
        rows(&mut root, watch, &[row(v::TrialStep::Answers, v::TrialState::Answered(v::TrialAnswered { seconds: 7 }))]);
        for w in [f::words(), f::browser_words()] {
            let trial = model_check::trial(&root, &w, &mut crate::words::Times::new(f::NOW)).unwrap();
            assert_eq!(trial.detail.as_deref(), detail.map(str::as_bytes));
            let (tree, _) = from_root(&root, &w);
            assert!(String::from_utf8_lossy(&f::text(&tree)).contains("answered in 7 s"));
            assert!(!tree.nodes().iter().any(|n| n.role == Role::Disclosure));
        }
    }
}

fn wait_delivery(root: &mut d::Domain, watch: Token, wait: Option<jig_client_protocol_wire::TaskRunWait>) {
    let mut parts = row(v::TrialStep::Starts, v::TrialState::Running);
    parts.run_wait = wait.map(|wait| {
        let mut writer = Writer::new(
            usize::try_from(wait.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        wait.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
        writer.finish()
    });
    rows(root, watch, &[parts]);
}
fn source(state: jig_client_protocol_wire::TaskSourceState) -> jig_client_protocol_wire::TaskWaitWhy {
    use jig_client_protocol_wire as j;
    j::TaskWaitWhy::Source(j::TaskWaitSource { state })
}
fn account_wait(why: jig_client_protocol_wire::TaskWaitWhy) -> jig_client_protocol_wire::TaskRunWait {
    use jig_client_protocol_wire as j;
    j::TaskRunWait::Account(j::TaskWaitAccount { account: Some(1), source: Some(1), why })
}
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one trial row covers lasting waits, momentary waits, clearing and timeout in both shells"
)]
fn a_running_trials_wait_stops_the_line_until_it_clears_and_waited_keeps_its_words() {
    use jig_client_protocol_wire::{self as j, TaskRunWait as R, TaskSourceState as S, TaskWaitWhy as W};
    let (mut root, watch, _) = fed(d::WayKind::Program);
    let out = rows(&mut root, watch, &[row(v::TrialStep::Starts, v::TrialState::Running)]);
    for request in &out {
        if let d::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Open { subject: jig_client::Watchable::Jig(c::Subject::Task { .. }), .. },
                },
        } = request
        {
            panic!("trial rows need no task watch");
        }
    }
    for (why, expected) in [
        (source(S::NeedsSignIn), "Needs sign-in"),
        (source(S::Limited(j::TaskSourceStateUntil { until: None })), "Limited. Tasks on it wait."),
        (source(S::Refused), "Refused"),
        (source(S::Misconfigured), "The provider refused temper's sign-in. Check the configuration's registration."),
        (
            source(S::Unloaded(j::TaskSourceStateUnloaded {
                at: j::TaskSourcePlace::File,
                why: j::TaskSourceUnread::Unreadable,
            })),
            "Cannot load File: Unreadable",
        ),
        (W::Host, "owner's login isn't signed in on a host that can run this."),
        (W::Empty, "No account can run this chat yet."),
        (W::Invalid(j::TaskWaitInvalid { why: j::AccountWhy::Uses }), "The requested account cannot serve this work"),
        (source(S::Later(j::TaskSourceStateUntil { until: None })), "Try later"),
        (source(S::Cancelled), "Cancelled"),
        (source(S::Closing), "Closing"),
    ] {
        let sign_in = why == source(S::NeedsSignIn) || why == W::Host;
        wait_delivery(&mut root, watch, Some(account_wait(why)));
        for w in [f::words(), f::browser_words()] {
            let (tree, _) = from_root(&root, &w);
            position(&tree, Role::Paragraph, expected.as_bytes());
            assert_eq!(f::find(&tree, Role::Link, b"Sign in again").is_some(), sign_in, "{expected}");
            assert_eq!(f::find(&tree, Role::Link, b"All ways").is_some(), !sign_in, "{expected}");
            assert!(!tree.nodes().iter().any(|n| n.name.as_deref() == Some(b"Try again")));
            assert!(!String::from_utf8_lossy(&f::text(&tree)).contains("temper program-login"));
        }
    }
    for wait in [
        R::Credential,
        R::Host,
        R::Worker(j::TaskWaitWorker { worker: 2, until: 63_600_000_000_000 }),
        R::Refused(j::TaskRunWaitRefused {
            value: j::TaskWaitRefused::Bounds(j::TaskWaitBounds {
                kind: j::HostKind::Worker,
                why: Some(j::AgentShortfall::Turns(j::AgentShortfallTurns { charter: 1 })),
                figures: Some(j::ShortfallFigures { required: 100_000, offered: 800 }),
            }),
        }),
        R::Refused(j::TaskRunWaitRefused {
            value: j::TaskWaitRefused::Hello(j::TaskWaitHello {
                kind: j::HostKind::Worker,
                at: 1_791_828_240_000_000_000,
                why: j::HelloRefusal::JobKinds,
                figures: None,
            }),
        }),
    ] {
        wait_delivery(&mut root, watch, Some(wait.clone()));
        for w in [f::words(), f::browser_words()] {
            let trial = model_check::trial(&root, &w, &mut crate::words::Times::new(f::NOW)).unwrap();
            let State::Stopped { why, .. } = trial.state else { panic!("lasting wait stops line") };
            let mut b = Builder::new(&f::tree_limits());
            let mut task = f::task::document();
            task.llm = None;
            task.run_wait = jig_client_protocol_link::translate::run_wait(Some(&wait));
            let now = match &wait {
                R::Refused(value) => match &value.value {
                    j::TaskWaitRefused::Hello(value) => skein_lib::Wall::from_nanos(value.at),
                    j::TaskWaitRefused::Bounds(_) | j::TaskWaitRefused::Job(_) => f::NOW,
                },
                R::Account(_) | R::Credential | R::Host | R::Worker(_) => f::NOW,
            };
            crate::choice::waiting(
                &mut b,
                &root,
                &task,
                &w,
                &mut crate::bindings::Bindings::new(32),
                &mut crate::words::Times::new(now),
            );
            assert!(skein_lib::bytes::find(&f::text(&b.finish()), &why).is_some(), "same words as a chat");
        }
    }
    for why in [source(S::Asking), W::Refreshing, source(S::Granted), source(S::Moving)] {
        wait_delivery(&mut root, watch, Some(account_wait(why)));
        for w in [f::words(), f::browser_words()] {
            let State::Running { at: 1 } =
                model_check::trial(&root, &w, &mut crate::words::Times::new(f::NOW)).unwrap().state
            else {
                panic!("a moment settles this wait")
            };
        }
    }
    wait_delivery(&mut root, watch, None);
    let State::Running { at: 1 } =
        model_check::trial(&root, &f::words(), &mut crate::words::Times::new(f::NOW)).unwrap().state
    else {
        panic!("cleared wait leaves the row running")
    };
    wait_delivery(&mut root, watch, Some(account_wait(source(S::NeedsSignIn))));
    rows(&mut root, watch, &[row(v::TrialStep::Starts, failed(v::TrialWhy::Waited))]);
    for w in [f::words(), f::browser_words()] {
        let (tree, _) = from_root(&root, &w);
        position(&tree, Role::Paragraph, b"Needs sign-in");
        position(&tree, Role::Button, b"Try again");
        position(&tree, Role::Link, b"Sign in again");
    }
}
#[test]
fn took_names_the_account_that_answered_and_the_newest_row_wins() {
    let (mut root, watch, accounts) = fed(d::WayKind::Program);
    let mut doc = d::pages::accounts::document(root.client()).unwrap().clone();
    let mut other =
        f::accounts::card_document(b"openai", b"other", c::AccountKind::SignIn).accounts.get(0).unwrap().clone();
    other.number = 2;
    doc.accounts = List::from_boxed(Box::new([doc.accounts.get(0).unwrap().clone(), other]));
    f::accounts::deliver(&mut root, accounts, doc);
    let mut took = row(v::TrialStep::Answers, failed(v::TrialWhy::Waited));
    took.took = Some(2);
    let mut older = row(v::TrialStep::Starts, v::TrialState::Running);
    older.account = 2;
    rows(&mut root, watch, &[took, older]);
    for w in [f::words(), f::browser_words()] {
        let (tree, _) = from_root(&root, &w);
        assert!(model_check::of_account(&root, &w, 1, &mut crate::words::Times::new(f::NOW)).is_none());
        assert!(model_check::of_account(&root, &w, 2, &mut crate::words::Times::new(f::NOW)).is_some());
        assert_eq!(
            crate::common::model_check::stopped(&root, &w, &mut crate::words::Times::new(f::NOW)),
            Some((Box::from("ChatGPT didn’t answer when tried".as_bytes()), 1)),
        );
        position(&tree, Role::Paragraph, "ChatGPT plan · ChatGPT didn’t answer".as_bytes());
        position(&tree, Role::Paragraph, "ChatGPT didn’t answer within a minute.".as_bytes());
        assert_eq!(items(&tree).len(), 2);
    }
}

#[test]
fn sign_in_again_follows_the_place_and_the_selected_source() {
    for kind in [d::WayKind::Program, d::WayKind::SignIn, d::WayKind::Key] {
        let (mut root, watch, accounts) = fed(kind);
        let mut doc = d::pages::accounts::document(root.client()).unwrap().clone();
        let account = doc.accounts.get_mut(0).unwrap();
        let source = account.sources.get(0).unwrap().clone();
        let mut unused = source.clone();
        unused.kind = c::AccountKind::Key;
        unused.number = 99;
        unused.usable = false;
        account.sources = List::from_boxed(Box::new([unused, source]));
        f::accounts::deliver(&mut root, accounts, doc);
        let why = v::TrialWhy::Ended(v::TrialEnded { class: v::TrialClass::Permanent });
        rows(&mut root, watch, &[row(v::TrialStep::Answers, failed(why))]);
        for w in [f::words(), f::browser_words()] {
            for welcome in [false, true] {
                let mut b = Builder::new(&f::tree_limits());
                let mut bindings = bindings();
                let trial = model_check::of_account(&root, &w, 1, &mut crate::words::Times::new(f::NOW)).unwrap();
                model_check::line(
                    &mut b,
                    &root,
                    &w,
                    &mut bindings,
                    &trial,
                    if welcome { model_check::Place::Welcome } else { model_check::Place::Row },
                );
                let tree = b.finish();
                let links: Vec<_> = tree.nodes().iter().filter(|n| n.role == Role::Link).collect();
                if kind == d::WayKind::Key && !welcome {
                    assert_eq!(links.len(), 0);
                    continue;
                }
                assert_eq!(links.len(), 1);
                let link = links[0];
                assert_eq!(
                    link.name.as_deref(),
                    Some(if kind == d::WayKind::Key { b"All ways".as_slice() } else { b"Sign in again" })
                );
                let way =
                    if kind == d::WayKind::Key { None } else { Some(d::ModelWay { source: None, provider: 17, kind }) };
                let address = if welcome {
                    Address::Welcome { step: Step::Model { way } }
                } else {
                    Address::ConnectModel { way }
                };
                let Some(d::Event::Act { action }) = bindings.decode(link.link.unwrap().token, skein_ui::Act::Press)
                else {
                    panic!("sign in acts")
                };
                assert_eq!(action, d::Action::Pages(d::pages::Act::Go { address }));
            }
        }
    }
}

#[test]
fn setup_replaces_a_refused_trial_without_losing_the_forge_step() {
    let (mut root, watch, _) = fed(d::WayKind::SignIn);
    let answer = row(v::TrialStep::Answers, v::TrialState::Answered(v::TrialAnswered { seconds: 7 }));
    let draw = |root: &d::Domain| {
        let w = f::browser_words();
        let limits = f::tree_limits();
        let mut b = Builder::new(&limits);
        crate::pages::welcome::main(
            &mut b,
            root,
            &w,
            &mut crate::bindings::Bindings::new(limits.bindings),
            &mut bindings(),
            &mut crate::forge::bindings::Bindings::new(200, 8, temper_client_view_kit::FORGE, limits.text_per_node),
            Step::Model { way: None },
            limits.text_per_node,
            &crate::forge_sign_in::Forges::new(),
        );
        b.finish()
    };
    let notice = b"This couldn't be shown: it's too large to read.";
    rows(&mut root, watch, core::slice::from_ref(&answer));
    let before = draw(&root);
    assert!(skein_lib::bytes::find(&f::text(&before), b"answered in 7 s").is_some());
    up(&mut root, temper_client_view_kit::oversized_family(watch, 16));
    let tree = draw(&root);
    position(&tree, Role::Status, notice);
    let at = position(&tree, Role::Disclosure, b"Details");
    assert_eq!(
        &*temper_client_view_kit::node_text(&tree, at.checked_add(1).unwrap()),
        b"Model: Owned.record passes its bound of 16."
    );
    let hidden = f::text(&tree);
    assert!(skein_lib::bytes::find(&hidden, b"answered in 7 s").is_none());
    assert!(skein_lib::bytes::find(&hidden, b"Forge").is_some());
    assert_eq!(root.forge().trials().len(), 1, "the held trial remains available");
    rows(&mut root, watch, &[answer]);
    let tree = draw(&root);
    assert!(f::find(&tree, Role::Status, notice).is_none());
    assert!(skein_lib::bytes::find(&f::text(&tree), b"answered in 7 s").is_some());
}
