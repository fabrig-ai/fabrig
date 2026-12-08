//! The browser playground's frame and dialogs (temper/docs/design/client/pages/welcome.md, 2).
use crate::{
    bindings,
    forge::bindings::{Bindings, Meaning},
    look,
    words::{Shell, Times, Word, Words},
};
use alloc::boxed::Box;
use skein_lib::usize_of;
use skein_ui::{Binding, Builder, Node, Role, Run, Shortcut, State, Style, Tree, phrases::Hole};
use temper_client_domain::{Address, Domain, PlaygroundAct, forge::PlaygroundTour};

mod timeline;

#[derive(Debug)]
pub(crate) struct Display {
    scope: Option<Scope>,
    pub(crate) sheet: bool,
    pub(crate) folded: bool,
    pub(crate) offer_setup: bool,
}

#[derive(Debug)]
struct Scope {
    party: u64,
    project: u32,
    address: Address,
    owner: Box<[u8]>,
    name: Box<[u8]>,
}

impl Display {
    pub(crate) const fn new() -> Self {
        Self { scope: None, sheet: false, folded: false, offer_setup: true }
    }

    pub(crate) fn scope(&mut self, root: &Domain, rail: Option<u32>, words: &Words) -> Option<(u32, bool)> {
        if let Some((party, project)) = scoped(root, rail, words) {
            let address = root.pages().address();
            let previous =
                if let Some(old) = &self.scope { old.party == party && old.project == project } else { false };
            let same_page = if let Some(old) = &self.scope { old.address == *address } else { false };
            if !previous || !same_page {
                self.sheet = false;
                let playground = root.forge().playground().expect("scope has a playground");
                self.scope = Some(Scope {
                    party,
                    project,
                    address: address.clone(),
                    owner: playground.owner.clone(),
                    name: playground.name.clone(),
                });
            }
            if root.forge().leaving() {
                self.sheet = false;
            }
            Some((project, previous))
        } else {
            self.sheet = false;
            self.scope = None;
            None
        }
    }

    // The party can be temporarily unknown while the replacement signs in.
    fn held_scope(&mut self, root: &Domain) -> Option<&Scope> {
        self.sheet = false;
        if let Some(party) = root.client().link().party
            && let Some(old) = &self.scope
            && old.party != party
        {
            self.scope = None;
        }
        self.scope.as_ref()
    }
}

fn scoped(root: &Domain, rail: Option<u32>, w: &Words) -> Option<(u64, u32)> {
    if w.shell != Shell::Browser || root.client().link().state != jig_client::Link::Live {
        return None;
    }
    let project = rail?;
    let address = root.pages().address();
    if let Address::AllHome = address {
        return None;
    }
    if let Some(explicit) = address.project()
        && explicit != project
    {
        return None;
    }
    let playground = root.forge().playground()?;
    if playground.project != Some(project) || !(root.forge().playground_running() || root.forge().leaving()) {
        return None;
    }
    let me = root.pages().me(root.client())?;
    for row in &me.projects {
        if row.project == project {
            return Some((me.party.number, project));
        }
    }
    None
}

pub(crate) struct Frame<'a> {
    pub(crate) root: &'a Domain,
    pub(crate) words: &'a Words,
    pub(crate) forge: &'a mut Bindings,
    pub(crate) pages: &'a mut bindings::Bindings,
    pub(crate) times: &'a mut Times,
    pub(crate) project: u32,
    pub(crate) offer_setup: bool,
}

impl Frame<'_> {
    pub(crate) fn draw(&mut self, b: &mut Builder, previous: Option<&Tree>, sheet: bool, folded: bool) {
        panel_open(b, self.words);
        if self.root.forge().leaving() {
            if let Some(tree) = previous
                && let Some(panel) = part(children(tree.nodes()), look::PLAYGROUND_PANEL)
            {
                retain_panel_content(b, panel);
            } else {
                panel_top(b, self.words, None, None);
            }
            foot(b, self.words, self.forge, Foot::Leaving, self.offer_setup);
            b.close();
            return;
        }
        let at = match self.root.playground_panel_tour() {
            Some(tour) => timeline::At::of(tour),
            None => None,
        };
        if folded {
            b.style(look::PLAYGROUND_FOLDED);
        }
        self.panel(b, at.as_ref(), true);
        b.close();
        self.bar(b, at.as_ref(), Bar::Phone { sheet });
        if folded {
            self.bar(b, at.as_ref(), Bar::Folded);
        }
        if sheet {
            b.open(Role::Dialog);
            b.name(&self.words.say(Word::Playground, &[]));
            b.style(look::PLAYGROUND_SHEET);
            dismiss(b, self.words, Word::PlaygroundClosePanel, self.pages.playground_sheet(false));
            self.panel(b, at.as_ref(), false);
            b.close();
        }
        if self.root.playground_guide_open() {
            self.guide(b);
        }
    }

    fn panel(&mut self, b: &mut Builder, at: Option<&timeline::At<'_>>, can_fold: bool) {
        let guide = self.forge.insert(Meaning::Playground(PlaygroundAct::OpenGuide));
        let fold = if can_fold { Some(self.pages.playground_fold(true)) } else { None };
        panel_top(b, self.words, Some(guide), fold);
        b.open(Role::Slot);
        b.style(look::PLAYGROUND_PANEL_BODY);
        if let Some(at) = at {
            self.timeline(b, at);
        }
        b.close();
        foot(b, self.words, self.forge, Foot::Panel, self.offer_setup);
    }

    fn bar(&mut self, b: &mut Builder, tour: Option<&timeline::At<'_>>, bar: Bar) {
        let w = self.words;
        b.open(Role::Complementary);
        b.name(&w.say(Word::Playground, &[]));
        b.style(look::PLAYGROUND_COMPACT);
        if bar == Bar::Folded {
            b.style(look::PLAYGROUND_DESKTOP);
        }
        b.open(Role::Button);
        b.style(look::PLAYGROUND_BAR);
        match bar {
            Bar::Phone { sheet } => {
                b.bind(self.pages.playground_sheet(true));
                b.state(if sheet { State::Expanded } else { State::Collapsed });
            }
            Bar::Folded => {
                b.bind(self.pages.playground_fold(false));
                b.state(State::Collapsed);
            }
        }
        if let Some(at) = tour {
            let count = at.count(w);
            let step = at.title();
            b.style(timeline::tint(at.tour));
            b.name(&w.say(
                if bar == Bar::Folded { Word::PlaygroundUnfoldTour } else { Word::PlaygroundPanelForTour },
                &[Hole::Name(at.tour.title.clone()), Hole::Name(count.clone()), Hole::Name(step.into())],
            ));
            icon(b, look::PLAYGROUND_TOUR_ICON);
            card_text(b, look::PLAYGROUND_CARD_TITLE, &at.tour.title);
            card_text(b, look::PLAYGROUND_TOUR_COUNT, &count);
            if bar == Bar::Folded {
                self.compact_step(b, at);
            } else {
                card_text(b, look::PLAYGROUND_STEP, step);
            }
        } else {
            b.name(&w.say(if bar == Bar::Folded { Word::PlaygroundUnfold } else { Word::PlaygroundOpenPanel }, &[]));
            head_words(b, w);
        }
        b.close();
        b.close();
    }

    fn compact_step(&mut self, b: &mut Builder, at: &timeline::At<'_>) {
        b.open(Role::Text);
        b.style(look::PLAYGROUND_STEP);
        if let Some(mini) = at.mini() {
            b.open(Role::Text);
            b.style(look::PLAYGROUND_MINI);
            b.style(mini);
            b.close();
        }
        b.text(Run::Plain, at.title());
        if let Some(since) = at.since() {
            b.open(Role::Time);
            b.style(look::PLAYGROUND_ELAPSED);
            b.text(Run::Plain, &timeline::elapsed(self.times, self.words, since));
            b.close();
        }
        b.close();
    }

    fn guide(&mut self, b: &mut Builder) {
        let w = self.words;
        let playground = self.root.forge().playground().expect("the guide has a playground");
        let title = w.say(Word::PlaygroundGuide, &[]);
        b.open(Role::Dialog);
        b.name(&title);
        b.style(look::PLAYGROUND_GUIDE);
        dismiss(b, w, Word::PlaygroundCloseGuide, self.forge.insert(Meaning::Playground(PlaygroundAct::CloseGuide)));
        b.open(Role::Slot);
        b.style(look::PLAYGROUND_HEAD);
        icon(b, look::PLAYGROUND_MARK);
        crate::cards::text(b, Role::Heading { level: 2 }, &title);
        crate::cards::text(b, Role::Paragraph, &w.say(Word::PlaygroundIntro, &[]));
        b.close();
        if !playground.tours.is_empty() {
            b.open(Role::Paragraph);
            b.style(look::PLAYGROUND_LABEL);
            w.text(b, Word::PlaygroundTakeATour, &[]);
            b.close();
            b.open(Role::List);
            b.name(&w.say(Word::PlaygroundTours, &[]));
            b.style(look::PLAYGROUND_TOURS);
            for tour in &playground.tours {
                self.tour_card(b, tour, look::PLAYGROUND_CARD_ICON);
            }
            b.close();
        }
        if self.root.playground_tour_failed() {
            crate::cards::text(b, Role::Status, &w.say(Word::PlaygroundTourRefused, &[]));
        }
        terminal(b, w);
        foot(b, w, self.forge, Foot::Guide, self.offer_setup);
        b.close();
    }

    fn tour_card(&mut self, b: &mut Builder, tour: &PlaygroundTour, art: Style) {
        b.open(Role::Item);
        if taken(tour) {
            b.open(Role::Slot);
            b.style(look::PLAYGROUND_CARD_STARTED);
        } else {
            b.open(Role::Button);
            b.name(&self.words.say(Word::PlaygroundStart, &[Hole::Name(tour.title.clone())]));
            if self.root.playground_can_select_tour() {
                b.bind(self.forge.insert(Meaning::Playground(PlaygroundAct::SelectTour { name: tour.name.clone() })));
            } else {
                b.state(State::Disabled);
            }
        }
        b.style(if tour.name.as_ref() == b"milestone" {
            look::PLAYGROUND_CARD_MILESTONE
        } else {
            look::PLAYGROUND_CARD_PAIR
        });
        icon(b, art);
        card_text(b, look::PLAYGROUND_CARD_TITLE, &tour.title);
        card_text(b, look::PLAYGROUND_CARD_LENGTH, &tour.length);
        b.close();
        b.close();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bar {
    Phone { sheet: bool },
    Folded,
}

fn taken(tour: &PlaygroundTour) -> bool {
    tour.started || tour.reached.is_some() || tour.chat.is_some()
}

fn dismiss(b: &mut Builder, w: &Words, word: Word, binding: Binding) {
    b.state(State::FoldsAway);
    b.open(Role::Button);
    b.name(&w.say(word, &[]));
    b.bind(binding);
    b.reassign_shortcut(Shortcut::ESCAPE);
    b.style(look::PLAYGROUND_CLOSE);
    b.close();
}

fn panel_open(b: &mut Builder, w: &Words) {
    b.open(Role::Complementary);
    b.name(&w.say(Word::Playground, &[]));
    b.style(look::PLAYGROUND_PANEL);
}

fn panel_top(b: &mut Builder, w: &Words, guide: Option<Binding>, fold: Option<Binding>) {
    b.open(Role::Slot);
    b.style(look::PLAYGROUND_PANEL_TOP);
    head(b, w, guide);
    if let Some(binding) = fold {
        b.open(Role::Button);
        b.style(look::PLAYGROUND_FOLD);
        b.name(&w.say(Word::PlaygroundFold, &[]));
        b.state(State::Expanded);
        b.bind(binding);
        b.close();
    }
    b.close();
}

fn head(b: &mut Builder, w: &Words, binding: Option<Binding>) {
    b.open(Role::Button);
    b.name(&w.say(Word::PlaygroundHeadName, &[]));
    b.style(look::PLAYGROUND_PANEL_HEAD);
    if let Some(binding) = binding {
        b.bind(binding);
    } else {
        b.state(State::Disabled);
    }
    head_words(b, w);
    b.close();
}

fn head_words(b: &mut Builder, w: &Words) {
    icon(b, look::PLAYGROUND_PANEL_MARK);
    card_text(b, look::PLAYGROUND_PANEL_NAME, &w.say(Word::Playground, &[]));
    card_text(b, look::PLAYGROUND_PANEL_WHAT, &w.say(Word::PlaygroundBackends, &[]));
}

fn icon(b: &mut Builder, style: Style) {
    b.open(Role::Text);
    b.style(style);
    b.close();
}

fn card_text(b: &mut Builder, style: Style, words: &[u8]) {
    b.open(Role::Text);
    b.style(style);
    b.run(Run::Plain, words);
    b.close();
}

fn terminal(b: &mut Builder, w: &Words) {
    let said = w.saying(Word::PlaygroundTerminal, &[Hole::Reference { number: 0, name: w.say(Word::Brand, &[]) }]);
    let [command] = said.references.as_ref() else { unreachable!("terminal line names one command") };
    let start = usize_of(command.start);
    let end = usize_of(command.end);
    b.open(Role::Paragraph);
    b.name(&said.text);
    b.style(look::PLAYGROUND_TERMINAL);
    b.open(Role::Text);
    b.run(Run::Plain, said.text.get(..start).expect("words before the command"));
    b.run(Run::Code, said.text.get(start..end).expect("command in the line"));
    b.run(Run::Plain, said.text.get(end..).expect("words after the command"));
    b.close();
    b.close();
}

#[derive(Clone, Copy)]
enum Foot<'a> {
    Guide,
    Panel,
    Leaving,
    Restarting,
    Failed(&'a [u8]),
}

fn foot(b: &mut Builder, w: &Words, bindings: &mut Bindings, mode: Foot<'_>, offer_setup: bool) {
    b.open(Role::Slot);
    let in_guide = match mode {
        Foot::Guide => true,
        Foot::Panel | Foot::Leaving | Foot::Restarting | Foot::Failed(_) => false,
    };
    b.style(if in_guide { look::PLAYGROUND_FOOT } else { look::PLAYGROUND_PANEL_FOOT });
    match mode {
        Foot::Leaving => {
            crate::cards::text(b, Role::Status, &w.say(Word::PlaygroundLeaving, &[]));
            b.close();
            return;
        }
        Foot::Restarting => crate::cards::text(b, Role::Status, &w.say(Word::PlaygroundFresh, &[])),
        Foot::Failed(why) => crate::cards::text(b, Role::Alert, why),
        Foot::Guide | Foot::Panel => {}
    }
    if !in_guide {
        b.open(Role::Slot);
        b.style(look::PLAYGROUND_PANEL_ACTS);
    }
    b.open(Role::Button);
    b.style(look::PLAYGROUND_QUIET);
    let restart = match mode {
        Foot::Restarting => {
            b.state(State::Disabled);
            b.state(State::Busy);
            b.style(look::PLAYGROUND_BUSY);
            Word::PlaygroundStartingOver
        }
        Foot::Failed(_) => Word::PlaygroundTryAgain,
        Foot::Guide | Foot::Panel => Word::PlaygroundStartOver,
        Foot::Leaving => unreachable!("leave has only status"),
    };
    b.name(&w.say(restart, &[]));
    if let Foot::Guide | Foot::Panel | Foot::Failed(_) = mode {
        b.bind(bindings.insert(Meaning::Playground(PlaygroundAct::StartOver)));
    }
    b.close();
    if offer_setup {
        b.open(Role::Button);
        b.name(&w.say(Word::BannerSetUp, &[]));
        if let Foot::Guide | Foot::Panel = mode {
            b.bind(bindings.insert(Meaning::EndPlayground));
        } else {
            b.state(State::Disabled);
        }
        b.close();
    }
    if !in_guide {
        b.close();
    }
    b.close();
}

/// The renderer's last page, not another read of the ended project's membership.
#[expect(clippy::manual_map, reason = "the subset matches the old display scope without closures")]
pub(crate) fn held(
    b: &mut Builder,
    old: &Tree,
    display: &mut Display,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
) {
    let scope = display.held_scope(root);
    let old = if scope.is_some() { children(old.nodes()) } else { &[] };
    let mut rest = old;
    while let Some(node) = rest.first() {
        let (subtree, tail) = rest.split_at_checked(usize_of(node.size)).expect("complete subtree");
        if node.role != Role::Dialog && !styled(node, look::PLAYGROUND_PANEL) && !styled(node, look::PLAYGROUND_COMPACT)
        {
            b.hold_subtree(subtree);
        }
        rest = tail;
    }
    panel_open(b, w);
    b.style(look::PLAYGROUND_RESTARTING);
    if let Some(panel) = part(old, look::PLAYGROUND_PANEL) {
        retain_panel_content(b, panel);
    } else {
        panel_top(b, w, None, None);
    }
    if let Some(why) = root.playground_restart_failure() {
        let repository = if let Some(playground) = root.forge().playground() {
            Some((playground.owner.as_ref(), playground.name.as_ref()))
        } else if let Some(scope) = scope {
            Some((scope.owner.as_ref(), scope.name.as_ref()))
        } else {
            None
        };
        let words = crate::pages::welcome::playground_failure(w, why, repository);
        foot(b, w, bindings, Foot::Failed(&words), display.offer_setup);
    } else {
        foot(b, w, bindings, Foot::Restarting, display.offer_setup);
    }
    b.close();
}

fn retain_panel_content(b: &mut Builder, panel: &[Node]) {
    if let Some(top) = part(children(panel), look::PLAYGROUND_PANEL_TOP) {
        b.open(Role::Slot);
        b.style(look::PLAYGROUND_PANEL_TOP);
        if let Some(head) = part(children(top), look::PLAYGROUND_PANEL_HEAD) {
            b.hold_subtree(head);
        }
        b.close();
    } else if let Some(head) = part(children(panel), look::PLAYGROUND_PANEL_HEAD) {
        b.hold_subtree(head);
    }
    if let Some(body) = part(children(panel), look::PLAYGROUND_PANEL_BODY) {
        b.hold_subtree(body);
    }
}

fn styled(node: &Node, style: Style) -> bool {
    node.styles.as_slice().contains(&style)
}

fn children(nodes: &[Node]) -> &[Node] {
    if let Some((_, children)) = nodes.split_first() { children } else { &[] }
}

fn part(mut nodes: &[Node], style: Style) -> Option<&[Node]> {
    while let Some(node) = nodes.first() {
        let (subtree, rest) = nodes.split_at_checked(usize_of(node.size)).expect("complete subtree");
        if styled(node, style) {
            return Some(subtree);
        }
        nodes = rest;
    }
    None
}
