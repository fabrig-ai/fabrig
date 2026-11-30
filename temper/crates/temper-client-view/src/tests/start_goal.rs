//! The sheet reached through the domain's acts (client/pages/goal.md, 3).
use super::fixtures as f;

use crate::{frame::Bindings, look, words::Words};

use jig_client::contract as c;

use skein_lib::{Env, List, Queue, Time};

use skein_ui::{Builder, Role, Tree};

use temper_client_domain::{Action, Address, Domain, Event, pages::Act};

const PATH: &[u8] = b"docs/design/draft/away-mode.md";

const CHAT: u64 = 4;

const FIRST: u32 = 2;

const SECOND: u32 = 4;

const CUSTOM: u32 = 9;

const TEXT: u32 = 256;

struct Sheet {
    root: Domain,
    limits: temper_client_domain::Limits,
}

impl Sheet {
    fn new() -> Self {
        let mut limits = f::domain_limits();
        limits.client.domain.text = TEXT;
        limits.client.domain.long_text = TEXT;
        limits.client.domain.turn_text = TEXT;
        let (mut root, watch, _) = f::root_at(Address::Home { project: f::PROJECT }, &limits);
        let source = f::playground_root(Address::Home { project: f::PROJECT }, f::PROJECT, false);
        let mut me = source.pages().me(source.client()).unwrap().clone();
        let member = me.projects.get_mut(0).unwrap();
        let stock = super::goals::template(FIRST, b"goal", true);
        member.templates = List::with_capacity(4);
        for (number, name, shown, tracked) in [
            (SECOND, Some(b"draft-goal".as_slice().into()), b"goal landed whole".as_slice(), true),
            (7, None, b"chat", false),
            (FIRST, Some(b"goal".as_slice().into()), b"goal", true),
            (CUSTOM, None, b"Custom way", true),
        ] {
            let mut template = stock.clone();
            template.number = number;
            template.name = name;
            template.shown = c::DocumentText::complete(c::Text::new(shown.into(), TEXT).unwrap());
            template.tracked = if tracked { Some(1) } else { None };
            member.templates.push(template).unwrap();
        }
        f::deliver_me(&mut root, watch, me);
        Self { root, limits }
    }
    fn act(&mut self, act: Act) {
        temper_client_domain::step(
            &mut self.root,
            &Env { now: Time::ZERO, wall: f::NOW, limits: self.limits },
            Event::Act { action: Action::Pages(act) },
            &mut Queue::uncapped(),
        );
    }
    fn open() -> Self {
        let mut sheet = Self::new();
        sheet.act(Act::OpenStart { draft: Some(PATH.into()), chat: Some(CHAT) });
        sheet
    }
    fn tree(&self, words: &Words) -> (Tree, Bindings) {
        let mut b = Builder::new(&f::tree_limits());
        let mut bindings = Bindings::new(f::tree_limits().bindings);
        if let Some(start) = self.root.pages().start() {
            crate::pages::start_goal::sheet(&mut b, &self.root, start, words, &mut bindings);
        }
        (b.finish(), bindings)
    }
}

fn node<'a>(tree: &'a Tree, role: Role, name: &[u8]) -> &'a skein_ui::Node {
    for node in tree.nodes() {
        if node.role == role && node.name.as_deref() == Some(name) {
            return node;
        }
    }
    panic!("named node: {role:?} {name:?}")
}

#[test]
fn a_draft_names_the_sheet_and_its_name() {
    let sheet = Sheet::open();
    for words in [f::words(), f::browser_words()] {
        let (tree, bindings) = sheet.tree(&words);
        let title = b"Start a goal from away-mode.md";
        let dialog = node(&tree, Role::Dialog, title);
        assert!(dialog.styles.as_slice().contains(&look::SHEET));
        node(&tree, Role::Heading { level: 2 }, title);
        let name = node(&tree, Role::TextField, b"Name");
        assert_eq!(name.value.as_ref().unwrap().text.as_ref(), b"away-mode");
        assert!(name.styles.as_slice().contains(&look::GOAL_TEXT));
        assert_eq!(
            bindings.decode(name.binding.unwrap().token, skein_ui::Act::Input { value: b"A name".as_slice().into() }),
            Some(Action::Pages(Act::StartName { words: b"A name".as_slice().into() }))
        );
        assert!(
            skein_lib::bytes::find(
                &f::text(&tree),
                b"The goal takes the draft as it is now. Later edits reach it through Amend."
            )
            .is_some()
        );
        assert!(f::find(&tree, Role::TextField, b"Draft").is_none());
        let mut view = f::view();
        let full = f::build(&mut view, &sheet.root);
        let mut main_end = None;
        let mut dialog_index = None;
        for (index, node) in full.nodes().iter().enumerate() {
            if node.role == Role::Main {
                main_end = Some(index + usize::try_from(node.size).unwrap());
            }
            if node.role == Role::Dialog {
                dialog_index = Some(index);
            }
        }
        assert!(dialog_index.unwrap() >= main_end.unwrap());
    }
}

#[test]
fn a_landed_draft_draws_request_then_name() {
    let mut sheet = Sheet::new();
    f::root_event(
        &mut sheet.root,
        Event::Went {
            place: temper_client_domain::Place::Address(Address::Work {
                project: f::PROJECT,
                filter: temper_client_domain::WorkFilter::Drafts,
            }),
        },
    );
    sheet.act(Act::OpenLanded {
        draft: temper_client_domain::pages::work::LandedDraft {
            forge: f::FORGE,
            owner: b"acme".as_slice().into(),
            name: b"shop".as_slice().into(),
            path: PATH.into(),
            at: f::NOW,
            title: b"Away mode".as_slice().into(),
            listed: true,
        },
        start: false,
    });
    let mut view = f::view();
    let tree = f::build(&mut view, &sheet.root);
    let dialog = node(tree, Role::Dialog, b"Start a goal from away-mode.md");
    let mut index = None;
    for (at, entry) in tree.nodes().iter().enumerate() {
        if entry.id == dialog.id {
            index = Some(at);
            break;
        }
    }
    let index = index.unwrap();
    let end = index.checked_add(usize::try_from(dialog.size).unwrap()).unwrap();
    let mut fields = List::uncapped();
    for node in tree.nodes().get(index..end).unwrap() {
        if node.role.is_text_field() {
            fields.push((node.role, node.name.as_deref().unwrap())).unwrap();
        }
    }
    assert_eq!(fields.as_slice(), [(Role::TextArea, b"Request".as_slice()), (Role::TextField, b"Name")]);
}

#[test]
fn one_option_per_way_in_order() {
    let sheet = Sheet::open();
    let (tree, bindings) = sheet.tree(&f::browser_words());
    let group = node(&tree, Role::ChoiceGroup, b"How it runs");
    assert!(group.styles.as_slice().contains(&look::SHEET_FIELDSET));
    let mut choices = List::uncapped();
    let mut names = List::uncapped();
    for node in tree.nodes() {
        if node.role == Role::Choice
            && let Some(Action::Pages(Act::StartWay { .. })) =
                bindings.decode(node.binding.unwrap().token, skein_ui::Act::Toggle)
        {
            choices.push(node).unwrap();
            names.push(node.name.as_deref().unwrap()).unwrap();
        }
    }
    assert_eq!(names.as_slice(), [b"Task by task".as_slice(), b"Plan, tasks, land whole", b"Custom way"]);
    for (choice, number) in choices.iter().zip([FIRST, SECOND, CUSTOM]) {
        assert_eq!(
            bindings.decode(choice.binding.unwrap().token, skein_ui::Act::Toggle),
            Some(Action::Pages(Act::StartWay { template: number }))
        );
    }
    let mut view = f::view();
    f::build(&mut view, &sheet.root);
    let choice = node(view.tree(), Role::Choice, b"Plan, tasks, land whole").id;
    assert_eq!(
        crate::act(&mut view, choice, skein_ui::Act::Toggle),
        Some(Action::Pages(Act::StartWay { template: SECOND }))
    );
}
