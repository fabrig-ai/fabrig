#![expect(clippy::disallowed_methods, reason = "view assertions inspect semantic trees and rendered UTF-8")]
use super::fixtures as f;
use jig_client::contract as c;
use skein_ui::Role;
use temper_client_domain::Address;
use temper_client_domain::ChatsFilter;

#[test]
fn running_playground_keeps_context_and_suggestions_without_setup_status() {
    let root = f::playground_root(Address::NewChat, f::PROJECT, true);
    let view = f::page_view(&root);
    let nodes = view.tree().nodes();
    let at = |role, name: &[u8]| {
        nodes.iter().position(|node| node.role == role && node.name.as_deref() == Some(name)).expect("start part")
    };
    let context = nodes
        .iter()
        .enumerate()
        .position(|(index, node)| {
            node.role == Role::Paragraph && f::node_text(view.tree(), index).as_ref() == b"acme/shop"
        })
        .expect("context");
    let meta = nodes
        .iter()
        .position(|node| node.styles.as_slice().contains(&crate::look::META_LINE) && node.role == Role::Paragraph)
        .expect("meta line");
    let suggestions = at(Role::List, b"Suggested requests");
    assert!(context < meta && meta < suggestions);
    assert!(!nodes.iter().any(|node| node.styles.as_slice().contains(&crate::look::STARTER)));
    assert_eq!(nodes[suggestions].styles.as_slice(), [crate::look::STARTERS]);
    assert!(f::find(view.tree(), Role::Heading { level: 1 }, b"New chat").is_some());
    assert!(f::find(view.tree(), Role::TextArea, b"What do you want done?").is_some());
}

#[test]
fn other_chats_keep_their_page_and_no_suggestions() {
    for (row, project, model, playground) in
        [("other project", f::SECOND_PROJECT, true, true), ("no answer", f::PROJECT, true, false)]
    {
        let root = if playground {
            f::playground_root(Address::Chats { filter: ChatsFilter::All }, project, model)
        } else {
            f::chats_root()
        };
        let view = f::page_view(&root);
        assert!(f::find(view.tree(), Role::Heading { level: 1 }, b"Talk to an agent.").is_some(), "{row}");
        assert!(f::find(view.tree(), Role::Status, b"Ready").is_none(), "{row}");
        assert!(f::find(view.tree(), Role::List, b"Suggested requests").is_none(), "{row}");
        for (at, node) in view.tree().nodes().iter().enumerate() {
            if node.styles.as_slice().contains(&crate::look::CONTEXT) {
                let end = at + usize::try_from(node.size).unwrap();
                assert!(
                    view.tree().nodes()[at..end].iter().any(|child| {
                        child.role == Role::Paragraph && child.name.as_deref() == Some(b"No repository yet")
                    }),
                    "{row}: only the repository context is drawn"
                );
            }
        }
    }
}

#[test]
fn the_context_names_the_deployment_owner_then_the_project_owner_then_the_person() {
    let template = f::playground_root(Address::Chat { task: 1 }, f::PROJECT, true);
    for (row, deployment, role, named, expected, project) in [
        (
            "deployment owner",
            Some(c::HeldRole::Owner),
            c::HeldRole::Owner,
            true,
            "Signed in as the deployment’s owner".as_bytes(),
            "Shop · acme/shop on Playground forge",
        ),
        (
            "project owner",
            None,
            c::HeldRole::Owner,
            true,
            "Signed in as the project’s owner".as_bytes(),
            "Shop · acme/shop on Playground forge",
        ),
        (
            "another role",
            Some(c::HeldRole::Policy { role: 1 }),
            c::HeldRole::Policy { role: 1 },
            true,
            b"Signed in as Pat",
            "Shop · acme/shop on Playground forge",
        ),
        (
            "project fallback",
            None,
            c::HeldRole::Policy { role: 1 },
            false,
            b"Signed in as Pat",
            "Project 1 · acme/shop on Playground forge",
        ),
    ] {
        let mut me = template.pages().me(template.client()).unwrap().clone();
        me.deployment_role = deployment;
        me.projects.get_mut(0).unwrap().role = role;
        if !named {
            me.projects.get_mut(0).unwrap().name = jig_client::contract::DocumentText::complete(
                c::Text::new(b"Project 1".as_slice().into(), 64).expect("project's label by number"),
            );
        }
        let root = f::playground_frame_root(Address::Chat { task: 1 }, f::PROJECT, true, None, Some(me));
        let view = f::page_view(&root);
        assert!(f::find(view.tree(), Role::Paragraph, expected).is_some(), "{row}");
        let mut found = false;
        for (index, node) in view.tree().nodes().iter().enumerate() {
            if node.role == Role::Paragraph && f::node_text(view.tree(), index).as_ref() == project.as_bytes() {
                found = true;
            }
        }
        assert!(found, "{row}");
    }
}

#[test]
fn a_chats_context_is_first_in_the_thread_only_in_the_playground_project() {
    for (row, project, model, playground, shown) in [
        ("playground", f::PROJECT, true, true, true),
        ("forge alone", f::PROJECT, false, true, true),
        ("other project", f::SECOND_PROJECT, true, true, false),
        ("no answer", f::PROJECT, true, false, false),
    ] {
        let root = if playground {
            f::playground_root(Address::Chat { task: 1 }, project, model)
        } else {
            f::chat::chat_root()
        };
        let view = f::page_view(&root);
        let mut chatbar = None;
        let mut context = None;
        for (index, node) in view.tree().nodes().iter().enumerate() {
            if node.styles.as_slice().contains(&crate::look::THREAD_INNER) {
                chatbar = Some(index);
            }
            if node.styles.as_slice().contains(&crate::look::CONTEXT) {
                context = Some(index);
            }
        }
        assert_eq!(context.is_some(), shown, "{row}");
        if shown {
            let chatbar = chatbar.unwrap();
            assert_eq!(context.unwrap(), chatbar + 1, "{row}");
        }
    }
}

#[test]
fn the_context_repository_has_its_own_node_and_style() {
    // Each page has exactly one playground repository in its context.
    const REPOSITORIES: u32 = 1;
    for address in [Address::NewChat, Address::Chat { task: f::chat::TASK }] {
        let root = f::playground_root(address, f::PROJECT, true);
        let view = f::page_view(&root);
        let mut repositories = skein_lib::List::with_capacity(REPOSITORIES);
        for (index, node) in view.tree().nodes().iter().enumerate() {
            if node.styles.as_slice().contains(&crate::look::REPOSITORY) {
                repositories.push(f::node_text(view.tree(), index)).expect("one repository");
                assert_eq!(node.role, Role::Text);
            }
        }
        assert_eq!(repositories.as_slice(), [Box::from(b"acme/shop".as_slice())]);
        assert_eq!(crate::look::NAMES.styles[usize::from(crate::look::REPOSITORY.token)], b"temper-repository");
    }
}

#[test]
fn the_suggestions_follow_the_meta_line_in_the_starter() {
    let root = f::playground_root(Address::NewChat, f::PROJECT, true);
    let view = f::page_view(&root);
    let nodes = view.tree().nodes();
    let at = nodes.iter().position(|node| node.styles.as_slice().contains(&crate::look::STARTERS)).unwrap();
    assert_eq!(nodes[at].role, Role::List);
    assert_eq!(nodes[at].name.as_deref(), Some(b"Suggested requests".as_slice()));
    assert!(f::find(view.tree(), Role::Region, b"What shall we change?").is_none());
}

#[test]
fn starting_waits_and_each_failure_explains_why_with_try_again() {
    use temper_client_protocol_wire::v1 as w;
    for (why, expected) in [
        (
            w::StartFailure::Group(w::GroupFailed { why: b"fetch failed".as_slice().into() }),
            "The playground did not start: its fakes did not start (fetch failed).",
        ),
        (w::StartFailure::Account, "The playground did not start: the scripted model's account was refused."),
        (w::StartFailure::Adoption, "The playground did not start: acme/shop was not adopted."),
        (w::StartFailure::NotConnected, "The playground did not start: Playground forge did not connect."),
        (
            w::StartFailure::Prelude(w::PreludeFailed { act: b"copy".as_slice().into() }),
            "The playground did not start: the prelude act copy was refused.",
        ),
        (w::StartFailure::History, "The playground did not start: its history did not finish."),
    ] {
        let mut root = start_root();
        let attempt = f::playground_start_attempt(&mut root);
        let view = f::page_view(&root);
        assert!(f::find(view.tree(), Role::Status, b"Starting").is_some());
        let read = f::playground_start_answer(&mut root, attempt, w::Outcome::StartFailed(w::StartFailed { why }))
            .expect("failure rereads the playground");
        f::deliver_playground(&mut root, read, w::PlaygroundState::Starting, f::FORGE, None);
        let mut view = f::page_view(&root);
        assert!(f::find(view.tree(), Role::Status, b"Not started").is_some());
        assert!(f::find(view.tree(), Role::Alert, expected.as_bytes()).is_some(), "{expected}");
        let again = f::find(view.tree(), Role::Button, b"Try again").unwrap();
        assert_eq!(
            crate::act(&mut view, again, skein_ui::Act::Press),
            Some(temper_client_domain::Action::Pages(temper_client_domain::pages::Act::RetryPlayground))
        );
        f::root_event(
            &mut root,
            temper_client_domain::Event::Went { place: temper_client_domain::Place::Address(Address::NewChat) },
        );
        let mut view = f::page_view(&root);
        let field =
            f::find(view.tree(), Role::TextArea, b"What do you want done?").expect("editable draft after failure");
        assert_eq!(crate::act(&mut view, field, skein_ui::Act::Submit), None);
        assert!(crate::act(&mut view, field, skein_ui::Act::Input { value: Box::from(*b"kept draft") }).is_some());
    }
}
#[test]
fn a_full_group_failure_keeps_each_utf8_replacement_as_the_forge_failure_does() {
    use temper_client_protocol_wire::v1 as w;
    let mut root = start_root();
    let attempt = f::playground_start_attempt(&mut root);
    let why = w::StartFailure::Group(w::GroupFailed { why: Box::from([255_u8; 256]) });
    let read = f::playground_start_answer(&mut root, attempt, w::Outcome::StartFailed(w::StartFailed { why }))
        .expect("failure rereads the playground");
    f::deliver_playground(&mut root, read, w::PlaygroundState::Starting, f::FORGE, None);
    let domain = f::domain_limits();
    let words = f::words();
    let limits = crate::Limits::of(&domain, &words).unwrap();
    let mut view = crate::View::new(&limits, &domain, words, f::FORGE);
    crate::build(&mut view, &root, f::NOW, &mut skein_lib::Queue::with_capacity(limits.tree.patches));
    let alert = view.tree().nodes().iter().find(|node| node.role == Role::Alert).unwrap();
    assert_eq!(core::str::from_utf8(alert.name.as_deref().unwrap()).unwrap().matches('�').count(), 256);
}

#[test]
fn enter_and_send_wait_for_the_playground_start_answer() {
    use temper_client_domain::{Action, pages::Act};
    use temper_client_protocol_wire::v1 as w;

    let mut root = start_root();
    let attempt = f::playground_start_attempt(&mut root);
    f::root_event(
        &mut root,
        temper_client_domain::Event::Went { place: temper_client_domain::Place::Address(Address::NewChat) },
    );
    assert_eq!(f::type_into(&mut root, b"What do you want done?", b"Add CSV export").as_ref(), b"Add CSV export");
    assert!(root.forge().playground_starting());
    let mut view = f::page_view(&root);
    let button = f::find(view.tree(), Role::Button, b"Send").expect("start button");
    let field = f::find(view.tree(), Role::TextArea, b"What do you want done?").expect("editable composer");
    assert_eq!(crate::act(&mut view, button, skein_ui::Act::Press), None);
    assert_eq!(crate::act(&mut view, field, skein_ui::Act::Submit), None, "Enter waits as the button does");

    let read = f::playground_start_answer(&mut root, attempt, w::Outcome::Running).expect("fresh playground read");
    f::deliver_playground(&mut root, read, w::PlaygroundState::Running, f::FORGE, Some(f::PROJECT));
    assert_eq!(root.pages().chats().expect("kept draft").words.as_ref(), b"Add CSV export");
    let mut view = f::page_view(&root);
    let button = f::find(view.tree(), Role::Button, b"Send").expect("ready start button");
    let field = f::find(view.tree(), Role::TextArea, b"What do you want done?").expect("kept draft");
    assert_eq!(crate::act(&mut view, button, skein_ui::Act::Press), Some(Action::Pages(Act::StartChat)));
    let action = crate::act(&mut view, field, skein_ui::Act::Submit).expect("ready Enter");
    assert_eq!(action, Action::Pages(Act::StartChat));
}

fn start_root() -> temper_client_domain::Domain {
    let address = Address::NewChat;
    let template = f::playground_root(address.clone(), f::PROJECT, true);
    let (mut root, me, _, _, accounts, _) = f::root_at_with_forges(
        address,
        &f::domain_limits(),
        b"Shop",
        None,
        None,
        Some(skein_lib::List::with_capacity(0)),
    );
    f::root_event(
        &mut root,
        temper_client_domain::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: me,
                    event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(
                        template.pages().me(template.client()).unwrap().clone(),
                    ))),
                },
            },
        },
    );
    f::welcome_account(&mut root, accounts.unwrap());
    root
}

#[test]
fn tour_suggestions_render_and_bind_in_playground_read_order() {
    use skein_lib::List;
    use temper_client_domain::{Action, pages::Act};
    use temper_client_protocol_wire::{self as wire, v1 as w};

    const FIRST: &[u8] = b"Write a release note";
    const SECOND: &[u8] = b"Add an export";
    let mut root = start_root();
    let attempt = f::playground_start_attempt(&mut root);
    let read = f::playground_start_answer(&mut root, attempt, w::Outcome::Running).expect("playground read");
    let tour = |request: &[u8]| w::PlaygroundTour {
        name: request.into(),
        title: request.into(),
        length: b"About a minute".as_slice().into(),
        request: request.into(),
        steps: List::from_boxed(Box::new([w::TourStep {
            title: b"Request".as_slice().into(),
            words: b"Send the request.".as_slice().into(),
            points_at: None,
            when: w::TourWhen::Request,
        }])),
        started: false,
        reached: None,
    };
    let record = w::PlaygroundAnswer {
        tours: List::from_boxed(Box::new([tour(FIRST), tour(SECOND)])),
        state: w::PlaygroundState::Running,
        project: Some(f::PROJECT),
        forge: f::FORGE,
        provider: 17,
        owner: b"acme".as_slice().into(),
        name: b"shop".as_slice().into(),
        cues: List::from_boxed(Box::new([f::PLAYGROUND_CUE.into()])),
    };
    f::playground_record(&mut root, read, Some(wire::playground_answer(&record)));
    let mut view = f::page_view(&root);
    let mut buttons = List::with_capacity(w::CEILINGS.playground_answer_tours);
    let nodes = view.tree().nodes();
    let list = nodes.iter().position(|node| node.name.as_deref() == Some(b"Suggested requests")).unwrap();
    let end = list + usize::try_from(nodes[list].size).unwrap();
    for node in &nodes[list..end] {
        if node.role == Role::Button {
            buttons.push(node.name.as_deref().unwrap()).unwrap();
        }
    }
    assert_eq!(buttons.as_slice(), [FIRST, SECOND]);
    for (cue, words) in [(0, FIRST), (1, SECOND)] {
        let button = f::find(view.tree(), Role::Button, words).unwrap();
        assert_eq!(crate::act(&mut view, button, skein_ui::Act::Press), Some(Action::Pages(Act::Suggest { cue })));
    }
}

#[test]
fn a_starting_row_without_a_project_keeps_its_pane_and_cues_disabled() {
    use temper_client_protocol_wire::v1 as w;
    let mut root = start_root();
    let attempt = f::playground_start_attempt(&mut root);
    let read = f::playground_start_answer(&mut root, attempt, w::Outcome::Running).expect("playground read");
    f::deliver_playground(&mut root, read, w::PlaygroundState::Starting, f::FORGE, None);
    let mut view = f::page_view(&root);
    assert!(f::find(view.tree(), Role::List, b"Suggested requests").is_some());
    assert!(f::find(view.tree(), Role::Status, b"Starting").is_some());
    let cue = f::find(view.tree(), Role::Button, f::PLAYGROUND_CUE).unwrap();
    assert_eq!(crate::act(&mut view, cue, skein_ui::Act::Press), None);
}
