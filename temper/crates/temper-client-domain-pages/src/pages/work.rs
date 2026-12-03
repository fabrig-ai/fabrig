//! Work places each item by its own facts (temper/docs/design/client/pages/work.md, 1).

use crate::pages::{Budget, Root, attention};

/// Stream, then one batch, whatever the project's size (client/pages/work.md, 1, Its budget).
pub const BUDGET: Budget = Budget { waves: 2, requests: 2 };
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::contract as c;
use skein_lib::{Duration, List, Map, Set, Wall};
use temper_client_protocol_wire::v1 as w;

/// The lists and drawn milestones read for Work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub known: Known,
    pub drafts_only: bool,
    pub milestones: List<Milestone>,
    pub goals: List<Goal>,
    pub changes: List<Change>,
    pub attending: List<Attending>,
    pub chats: List<Chat>,
    pub landed: List<LandedDraft>,
    pub landed_default: List<Landing>,
    pub part_attention: List<(u64, w::Attention)>,
    pub needs: List<attention::Need>,
}

/// Which lists have answered, including refused and failed answers (client/pages/work.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each list answers independently")]
pub struct Known {
    pub goals: bool,
    pub needs: bool,
    pub milestones: bool,
    pub chats: bool,
    pub changes: bool,
    pub drafts: bool,
}
impl Known {
    #[must_use]
    pub const fn in_flight(self) -> bool {
        self.goals && self.needs && self.milestones && self.chats && self.changes
    }
    #[must_use]
    pub const fn drafts(self) -> bool {
        self.chats && self.drafts
    }
    #[must_use]
    pub const fn all(self) -> bool {
        self.in_flight() && self.drafts
    }
}
#[expect(clippy::derivable_impls, reason = "the strict subset forbids deriving Default")]
impl Default for Known {
    fn default() -> Self {
        Self { goals: false, needs: false, milestones: false, chats: false, changes: false, drafts: false }
    }
}

/// A landed draft's identity, card and listing facts (client/pages/work.md, 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandedDraft {
    pub forge: u16,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub path: Box<[u8]>,
    pub at: Wall,
    pub title: Box<[u8]>,
    pub listed: bool,
}
impl LandedDraft {
    #[must_use]
    pub fn row(row: &temper_client_protocol_wire::v1::LandedDraft) -> Self {
        Self {
            forge: row.forge,
            owner: row.owner.clone(),
            name: row.name.clone(),
            path: row.path.clone(),
            at: Wall::from_nanos(row.at),
            title: row.title.clone(),
            listed: row.ready && row.goal.is_none(),
        }
    }
}

/// A goal, live or ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Goal {
    pub task: u64,
    pub live: bool,
    pub milestone: Option<u64>,
    /// End time from the project's ended goals group, not a milestone's nested lines.
    pub ended_at: Option<Wall>,
}

/// A drawn milestone, live or recently ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Milestone {
    pub task: u64,
    pub live: bool,
    pub ended_at: Option<Wall>,
}

/// A change on its way or landed, and where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub task: u64,
    pub at: Where,
    pub belongs: Belongs,
    pub signed: Option<Box<[u8]>>,
}

/// A held or repairing change, whether or not its queue also holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attending {
    pub task: u64,
    pub belongs: Belongs,
    pub attention: w::Attention,
}

/// A change's place in its queue or its landing time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Queued { place: u32 },
    Landed { at: Wall, default_branch: bool },
}

/// The goal or chat a change belongs to, else nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Belongs {
    Goal(u64),
    Chat(u64),
    Nothing,
}

/// A person's chat, with its last activity and whether it has a draft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chat {
    pub task: u64,
    pub activity: Wall,
    pub draft: bool,
}

/// The live milestone, goal, change, chat or draft a card opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Milestone(u64),
    Goal(u64),
    Change(u64),
    Chat(u64),
    Draft(u64),
    Landed(u32),
}

/// A card's changes by queue place then newest landing, or a milestone's live goal lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub item: Item,
    pub changes: List<Row>,
    pub goals: List<GoalLine>,
    pub attention: Option<attention::Attention>,
}

/// A live goal placed on a milestone, with only its changes on their way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalLine {
    pub task: u64,
    pub changes: List<Row>,
}

/// A card's change and the words kept by its landed row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub task: u64,
    pub signed: Option<Box<[u8]>>,
}

/// A default-branch landing and its task's provenance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing {
    pub task: u64,
    pub commit: [u8; 32],
    pub at: Wall,
    pub belongs: Belongs,
    pub signed: Option<Box<[u8]>>,
    pub milestone: Option<LandedMilestone>,
}

/// The lineage name on a goal landing and whether it completes its milestone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandedMilestone {
    pub task: u64,
    pub name: Box<[u8]>,
    /// Set only on its completing change; placement keeps the completion within the week.
    pub completed: Option<Wall>,
}

/// A week's goal or independent change at its newest default-branch landing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landed {
    pub item: Item,
    pub change: u64,
    pub commit: [u8; 32],
    pub at: Wall,
    pub signed: Option<Box<[u8]>>,
    pub milestone: Option<LandedMilestone>,
}

/// Work's In flight, Drafts and Landed this week sections and its filters' counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub known: bool,
    pub drafts_known: bool,
    pub in_flight: List<Card>,
    pub drafts: List<Card>,
    pub landed: List<Landed>,
    pub goal_branches: u32,
    pub filters: Filters,
}

/// What each of Work's filters holds; a filter is drawn while its count is more than zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filters {
    pub drafts: u32,
    pub goals: u32,
    pub changes: u32,
    pub chats: u32,
}

impl Default for Facts {
    fn default() -> Self {
        Self {
            known: Known::default(),
            drafts_only: false,
            milestones: List::uncapped(),
            goals: List::uncapped(),
            changes: List::uncapped(),
            attending: List::uncapped(),
            chats: List::uncapped(),
            landed: List::uncapped(),
            landed_default: List::uncapped(),
            part_attention: List::uncapped(),
            needs: List::uncapped(),
        }
    }
}

impl Default for Work {
    fn default() -> Self {
        Self {
            known: false,
            drafts_known: false,
            in_flight: List::uncapped(),
            drafts: List::uncapped(),
            landed: List::uncapped(),
            goal_branches: 0,
            filters: Filters::default(),
        }
    }
}

#[expect(clippy::derivable_impls, reason = "the strict subset forbids deriving Default")]
impl Default for Filters {
    fn default() -> Self {
        Self { drafts: 0, goals: 0, changes: 0, chats: 0 }
    }
}

const LANDED_THIS_WEEK: Duration = Duration::from_secs(604_800);

#[derive(Debug)]
struct DraftCard {
    activity: Wall,
    task: u64,
    card: Card,
}

/// Place each item by its own facts, never by the project's settings or its way.
#[must_use]
pub fn place(facts: &Facts, wall: Wall) -> Work {
    let mut work = placements(facts, wall);
    work.known = facts.known.all();
    work.drafts_known = facts.known.drafts() && (facts.drafts_only || facts.known.in_flight());
    if !facts.known.in_flight() {
        work.in_flight.clear();
    }
    if !work.drafts_known {
        work.drafts.clear();
    }
    if !work.known {
        work.landed.clear();
        work.goal_branches = 0;
        work.filters = Filters::default();
    }
    work
}

/// The places of the rows read so far. Home's Progress can use them before a whole
/// Work section has answered, and does not read Work's Drafts.
#[expect(clippy::too_many_lines, reason = "one placement over the rows held for Work")]
pub(super) fn placements(facts: &Facts, wall: Wall) -> Work {
    let changes = ordered_changes(&facts.changes);
    let mut work = Work::default();
    work.filters.changes = changes.len();
    let mut drafts = List::uncapped();
    milestone_cards(facts, &changes, &mut work.in_flight);
    let mut goals = Set::with_capacity(facts.goals.len());
    let mut live_goals = Set::with_capacity(facts.goals.len());
    for goal in &facts.goals {
        if !goals.insert(goal.task).expect("one key per goal row") {
            continue;
        }
        if goal.live {
            live_goals.insert(goal.task).expect("no more live goals than goal rows");
            if on_milestone(facts, goal) {
                continue;
            }
            let card = Card {
                item: Item::Goal(goal.task),
                changes: belonging(&changes, Belongs::Goal(goal.task)),
                goals: List::with_capacity(0),
                attention: None,
            };
            insert_in_flight(facts, &mut work.in_flight, card);
        }
    }
    work.filters.goals = goals.len();
    let mut chats = Set::with_capacity(facts.chats.len());
    for chat in &facts.chats {
        if !chats.insert(chat.task).expect("one key per chat row") {
            continue;
        }
        let held = belonging(&changes, Belongs::Chat(chat.task));
        if !held.is_empty() {
            work.filters.chats = work.filters.chats.saturating_add(1);
        }
        if has_queued(&changes, Belongs::Chat(chat.task)) {
            let card =
                Card { item: Item::Chat(chat.task), changes: held, goals: List::with_capacity(0), attention: None };
            insert_in_flight(facts, &mut work.in_flight, card);
        }
        if chat.draft {
            let card = Card {
                item: Item::Draft(chat.task),
                changes: List::with_capacity(0),
                goals: List::with_capacity(0),
                attention: None,
            };
            insert_draft(facts, &mut drafts, DraftCard { activity: chat.activity, task: chat.task, card });
        }
    }
    let mut landed = Set::with_capacity(facts.landed.len());
    for (index, draft) in facts.landed.iter().enumerate() {
        let key = (draft.forge, draft.owner.clone(), draft.name.clone(), draft.path.clone());
        if !landed.insert(key).expect("one key per landed draft row") {
            continue;
        }
        if draft.listed {
            let index = u32::try_from(index).expect("landed facts fit");
            let card = Card {
                item: Item::Landed(index),
                changes: List::with_capacity(0),
                goals: List::with_capacity(0),
                attention: None,
            };
            insert_draft(facts, &mut drafts, DraftCard { activity: draft.at, task: 0, card });
        }
    }
    let week_start = Wall::from_nanos(wall.as_nanos().saturating_sub(LANDED_THIS_WEEK.as_nanos()));
    let mut queued = Set::with_capacity(changes.len());
    for change in &changes {
        match change.at {
            Where::Queued { .. } => {
                let held = match change.belongs {
                    Belongs::Goal(task) => live_goals.contains(&task),
                    Belongs::Chat(task) => chats.contains(&task),
                    Belongs::Nothing => false,
                };
                queued.insert(change.task).expect("one key per queued change");
                if !held {
                    change_card(facts, &mut work.in_flight, change.task);
                }
            }
            Where::Landed { at: _, default_branch: _ } => {}
        }
    }
    let mut attending = Set::with_capacity(facts.attending.len());
    for row in &facts.attending {
        let grouped = match row.belongs {
            Belongs::Goal(task) => goals.contains(&task),
            Belongs::Chat(task) => chats.contains(&task),
            Belongs::Nothing => false,
        };
        if !grouped && !queued.contains(&row.task) && attending.insert(row.task).expect("one key per attending row") {
            change_card(facts, &mut work.in_flight, row.task);
        }
    }
    work.goal_branches = goal_branches(&facts.changes, week_start, wall);
    work.landed = landed_this_week(&facts.landed_default, week_start, wall);
    work.filters.drafts = drafts.len();
    for draft in drafts.into_boxed() {
        work.drafts.push(draft.card).expect("one card per draft");
    }
    work
}

fn milestone_cards(facts: &Facts, changes: &List<Change>, in_flight: &mut List<Card>) {
    let mut milestones = Set::with_capacity(facts.milestones.len());
    for milestone in &facts.milestones {
        if !milestones.insert(milestone.task).expect("one key per milestone") || !milestone.live {
            continue;
        }
        let mut lines = Map::uncapped();
        let mut seen = Set::with_capacity(facts.goals.len());
        for goal in &facts.goals {
            if !seen.insert(goal.task).expect("one key per goal") || goal.milestone != Some(milestone.task) {
                continue;
            }
            if goal.live {
                let mut held = List::uncapped();
                for change in changes {
                    if change.belongs == Belongs::Goal(goal.task) {
                        match change.at {
                            Where::Queued { .. } => {
                                held.push(Row { task: change.task, signed: change.signed.clone() })
                                    .expect("queued changes fit");
                            }
                            Where::Landed { .. } => {}
                        }
                    }
                }
                lines.insert(goal.task, GoalLine { task: goal.task, changes: held }).expect("one line per live goal");
            }
        }
        let mut goals = List::uncapped();
        for (_, line) in &lines {
            goals.push(line.clone()).expect("one line per live goal");
        }
        let card =
            Card { item: Item::Milestone(milestone.task), changes: List::with_capacity(0), goals, attention: None };
        insert_in_flight(facts, in_flight, card);
    }
}

fn on_milestone(facts: &Facts, goal: &Goal) -> bool {
    for milestone in &facts.milestones {
        if Some(milestone.task) == goal.milestone {
            return milestone.live;
        }
    }
    false
}

fn goal_branches(changes: &List<Change>, start: Wall, wall: Wall) -> u32 {
    let mut tasks = Set::with_capacity(changes.len());
    for change in changes {
        match change.at {
            Where::Landed { at, default_branch: false } if at >= start && at <= wall => match change.belongs {
                Belongs::Goal(_) => {
                    tasks.insert(change.task).expect("one key per goal-branch task");
                }
                Belongs::Chat(_) | Belongs::Nothing => {}
            },
            Where::Landed { .. } | Where::Queued { .. } => {}
        }
    }
    tasks.len()
}

fn landed_this_week(rows: &List<Landing>, start: Wall, wall: Wall) -> List<Landed> {
    let mut recent = Map::with_capacity(rows.len());
    for row in rows {
        if row.at >= start && row.at <= wall {
            recent.insert((Reverse(row.at), row.task), row.clone()).expect("one key per landing");
        }
    }
    let mut tasks = Set::with_capacity(rows.len());
    let mut goals = Set::with_capacity(rows.len());
    let mut landed = List::with_capacity(rows.len());
    for (_, row) in &recent {
        if !tasks.insert(row.task).expect("one key per landing task") {
            continue;
        }
        let item = match row.belongs {
            Belongs::Goal(goal) => {
                if !goals.insert(goal).expect("no more goals than landings") {
                    continue;
                }
                Item::Goal(goal)
            }
            Belongs::Chat(_) | Belongs::Nothing => Item::Change(row.task),
        };
        landed
            .push(Landed {
                item,
                change: row.task,
                commit: row.commit,
                at: row.at,
                signed: row.signed.clone(),
                milestone: recent_milestone(row.milestone.as_ref(), start, wall),
            })
            .expect("no more rows than landings");
    }
    landed
}

fn recent_milestone(milestone: Option<&LandedMilestone>, start: Wall, wall: Wall) -> Option<LandedMilestone> {
    let mut milestone = milestone?.clone();
    if let Some(at) = milestone.completed
        && (at < start || at > wall)
    {
        milestone.completed = None;
    }
    Some(milestone)
}

fn newer(left: Wall, left_task: u64, right: Wall, right_task: u64) -> bool {
    left > right || (left == right && left_task < right_task)
}

fn change_card(facts: &Facts, cards: &mut List<Card>, task: u64) {
    let card = Card {
        item: Item::Change(task),
        changes: List::with_capacity(0),
        goals: List::with_capacity(0),
        attention: None,
    };
    insert_in_flight(facts, cards, card);
}

fn insert_in_flight(facts: &Facts, cards: &mut List<Card>, mut card: Card) {
    card.attention = attention::join(&card, facts);
    let order = flight_order(&card);
    let mut placed = false;
    for next in cards.iter_mut() {
        if placed || order < flight_order(next) {
            core::mem::swap(next, &mut card);
            placed = true;
        }
    }
    cards.push(card).expect("one card per live item");
}

fn flight_order(card: &Card) -> ((u8, bool, Wall), Reverse<u64>) {
    let task = match card.item {
        Item::Milestone(task) | Item::Goal(task) | Item::Change(task) | Item::Chat(task) => task,
        Item::Draft(_) | Item::Landed(_) => unreachable!("drafts have their own order"),
    };
    // The deployment numbers tasks in the order it makes them.
    (attention::order(card.attention.as_ref()), Reverse(task))
}

fn insert_draft(facts: &Facts, cards: &mut List<DraftCard>, mut draft: DraftCard) {
    for next in cards.iter_mut() {
        if draft_before(facts, &draft, next) {
            core::mem::swap(next, &mut draft);
        }
    }
    cards.push(draft).expect("one card per draft");
}

fn draft_before(facts: &Facts, left: &DraftCard, right: &DraftCard) -> bool {
    if left.activity != right.activity {
        return left.activity > right.activity;
    }
    match (landed_card(facts, left.card.item), landed_card(facts, right.card.item)) {
        (Some(left), Some(right)) => {
            (left.forge, &left.owner, &left.name, &left.path) < (right.forge, &right.owner, &right.name, &right.path)
        }
        (Some(_), None) => false,
        (None, Some(_)) => true,
        (None, None) => left.task < right.task,
    }
}
fn landed_card(facts: &Facts, item: Item) -> Option<&LandedDraft> {
    match item {
        Item::Landed(index) => facts.landed.get(index),
        Item::Milestone(_) | Item::Goal(_) | Item::Change(_) | Item::Chat(_) | Item::Draft(_) => None,
    }
}
fn ordered_changes(changes: &List<Change>) -> List<Change> {
    let mut seen = Set::with_capacity(changes.len());
    let mut ordered = List::with_capacity(changes.len());
    for change in changes {
        if !seen.insert(change.task).expect("one key per change row") {
            continue;
        }
        let mut change = change.clone();
        for next in ordered.iter_mut() {
            if change_before(&change, next) {
                core::mem::swap(next, &mut change);
            }
        }
        ordered.push(change).expect("one change per input row");
    }
    ordered
}

fn change_before(left: &Change, right: &Change) -> bool {
    match left.at {
        Where::Queued { place: left_place } => match right.at {
            Where::Queued { place: right_place } => {
                left_place < right_place || (left_place == right_place && left.task < right.task)
            }
            Where::Landed { at: _, default_branch: _ } => true,
        },
        Where::Landed { at: left_at, default_branch: _ } => match right.at {
            Where::Queued { .. } => false,
            Where::Landed { at: right_at, default_branch: _ } => newer(left_at, left.task, right_at, right.task),
        },
    }
}

fn belonging(changes: &List<Change>, owner: Belongs) -> List<Row> {
    let mut held = List::with_capacity(changes.len());
    for change in changes {
        if change.belongs == owner {
            held.push(Row { task: change.task, signed: change.signed.clone() })
                .expect("no more owned changes than changes");
        }
    }
    held
}

fn has_queued(changes: &List<Change>, owner: Belongs) -> bool {
    for change in changes {
        if change.belongs == owner {
            match change.at {
                Where::Queued { .. } => return true,
                Where::Landed { at: _, default_branch: _ } => {}
            }
        }
    }
    false
}

/// Kind 7's read Hidden switches override Work's filters (client/pages/README.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overrides {
    pub goals: bool,
    pub changes: bool,
}
#[expect(clippy::derivable_impls, reason = "the strict subset forbids deriving Default")]
impl Default for Overrides {
    fn default() -> Self {
        Self { goals: false, changes: false }
    }
}

/// The nonempty filters that no override hides; the view also keeps the current one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "one switch per filter")]
pub struct Shown {
    pub drafts: bool,
    pub goals: bool,
    pub changes: bool,
    pub chats: bool,
}

/// A filter is drawn while it holds something and no override hides it.
#[must_use]
pub fn shown(filters: &Filters, overrides: Overrides) -> Shown {
    Shown {
        drafts: filters.drafts > 0,
        goals: filters.goals > 0 && !overrides.goals,
        changes: filters.changes > 0 && !overrides.changes,
        chats: filters.chats > 0,
    }
}

/// Neither switch hides a filter until Kind 7 is read.
#[must_use]
pub fn overrides(root: &dyn Root, project: u32) -> Overrides {
    match root.forge().ways(project) {
        Some(ways) => Overrides { goals: !ways.goals, changes: !ways.changes },
        None => Overrides::default(),
    }
}

/// Name a landing's signers, reader first, from the names on its row.
#[must_use]
pub fn signed(reader: u64, signers: &[w::ChangesSigned]) -> Option<Box<[u8]>> {
    use super::signing::{count, join};
    let mut names: List<Box<[u8]>> = List::uncapped();
    for signer in signers {
        if signer.party == reader {
            names.push(b"you".as_slice().into()).expect("one name for the reader");
            break;
        }
    }
    let mut others = 0_u32;
    for signer in signers {
        if signer.party == reader {
            continue;
        }
        match &signer.name {
            Some(name) => names.push(name.clone()).expect("one name per signer"),
            None => others = others.saturating_add(1),
        }
    }
    if others > 0 {
        names
            .push(join(&[&count(others), if others == 1 { b" other" } else { b" others" }]))
            .expect("one item for unlisted parties");
    }
    if names.is_empty() {
        return None;
    }
    let mut words = Box::from(b"signed by ".as_slice());
    for (index, name) in names.iter().enumerate() {
        let separator: &[u8] = if index == 0 {
            b""
        } else if index.checked_add(1).expect("name index fits") == usize::try_from(names.len()).expect("names fit") {
            b" and "
        } else {
            b", "
        };
        words = join(&[&words, separator, name]);
    }
    Some(words)
}

/// Gather the four lists only once each has answered (client/pages/README.md, Work).
#[must_use]
#[expect(clippy::too_many_lines, reason = "Work joins its four lists and each landing's signers in one facts read")]
pub fn facts(root: &dyn Root, project: u32) -> Option<Facts> {
    use super::changes::State;
    let goals = root.pages().goals()?;
    let milestones = root.pages().milestones()?;
    let changes = root.pages().changes()?;
    let chats = root.pages().chats()?;
    let drafts = root.pages().drafts();
    if root.pages().project() != Some(project) || changes.project != project {
        return None;
    }
    let changes_refused = changes.too_large(root.client()).is_some();
    let panel = match changes.state() {
        State::Shown(panel) if !changes_refused => Some(panel),
        State::Loading | State::Shown(_) | State::Ended => None,
    };
    let mut facts = Facts {
        known: Known {
            goals: goals.known(root.client()),
            needs: goals.needs_known(),
            milestones: milestones.known(root.client()),
            chats: chats.known(root.client()),
            changes: match changes.state() {
                State::Loading => changes_refused,
                State::Shown(_) | State::Ended => true,
            },
            drafts: match drafts {
                Some(drafts) => match drafts.state() {
                    super::drafts::State::Loading => drafts.too_large(root.client()).is_some(),
                    super::drafts::State::Shown(_) | super::drafts::State::Ended => true,
                },
                None => false,
            },
        },
        needs: attention::needs(root, project),
        drafts_only: root.pages().address() == &(crate::Address::Work { project, filter: crate::WorkFilter::Drafts }),
        ..Facts::default()
    };
    let reader = root.pages().me(root.client())?.party.number;
    if let Some(drafts) = drafts
        && drafts.too_large(root.client()).is_none()
        && let super::drafts::State::Shown(panel) = drafts.state()
    {
        for row in &panel.drafts {
            facts.landed.push(LandedDraft::row(row)).expect("one fact per landed draft");
        }
    }
    if let Some(live) = goals.live(root.client()) {
        for line in &live.rows {
            gather_goal(&mut facts, milestones, goals, line, !super::chats::ended(&line.chip), None);
        }
    }
    for line in goals.ended() {
        gather_goal(&mut facts, milestones, goals, line, false, line.ended_at);
    }
    for milestone in milestones.drawn() {
        if let Some(part) = &milestone.attention {
            facts.part_attention.push((milestone.task, part.clone())).expect("one part per milestone");
        }
        for line in milestones.lines() {
            if line.chip.task == milestone.task {
                facts
                    .milestones
                    .push(Milestone {
                        task: milestone.task,
                        live: !super::chats::ended(&line.chip),
                        ended_at: line.ended_at,
                    })
                    .expect("one fact per drawn milestone");
            }
        }
        for line in &milestone.goals {
            gather_goal(&mut facts, milestones, goals, line, !super::chats::ended(&line.chip), None);
        }
    }
    if let Some(panel) = panel {
        for queue in &panel.queues {
            if let Some(flight) = &queue.in_flight {
                facts
                    .changes
                    .push(Change {
                        signed: None,
                        task: flight.member,
                        at: Where::Queued { place: 1 },
                        belongs: belongs(root, flight.member),
                    })
                    .expect("one fact per train member");
            }
            for (index, row) in queue.changes.iter().enumerate() {
                facts
                    .changes
                    .push(Change {
                        task: row.task,
                        signed: None,
                        at: Where::Queued {
                            place: u32::try_from(index)
                                .expect("wire queue fits")
                                .checked_add(1)
                                .expect("wire queue fits")
                                .checked_add(u32::from(queue.in_flight.is_some()))
                                .expect("wire queue fits"),
                        },
                        belongs: belongs(root, row.task),
                    })
                    .expect("one fact per change row");
            }
        }
        for row in &panel.attending {
            facts
                .attending
                .push(Attending { task: row.task, belongs: belongs(root, row.task), attention: row.attention.clone() })
                .expect("one fact per attending change");
        }
        for row in &panel.landed {
            facts
                .changes
                .push(Change {
                    task: row.task,
                    at: Where::Landed { at: Wall::from_nanos(row.at), default_branch: row.default_branch },
                    belongs: belongs(root, row.task),
                    signed: signed(reader, row.signed.as_slice()),
                })
                .expect("one fact per change row");
        }
        for row in &panel.landed_default {
            facts
                .landed_default
                .push(Landing {
                    task: row.task,
                    commit: row.commit,
                    at: Wall::from_nanos(row.at),
                    belongs: origins(row.goal.as_ref(), row.chat.as_ref()),
                    signed: signed(reader, row.signed.as_slice()),
                    milestone: landed_milestone(root, row),
                })
                .expect("one fact per default-branch landing");
        }
    }
    if let Some(live) = chats.live(root.client()) {
        for line in &live.rows {
            gather_chat(&mut facts, chats, line);
        }
    }
    if let Some(page) = &chats.page {
        for line in &page.live {
            gather_chat(&mut facts, chats, line);
        }
        match &page.ended {
            jig_client::contract::EndedGroup::Rows { rows, .. } => {
                for line in rows {
                    gather_chat(&mut facts, chats, line);
                }
            }
            jig_client::contract::EndedGroup::None => {}
        }
    }
    Some(facts)
}

fn gather_goal(
    facts: &mut Facts,
    milestones: &super::milestones::Milestones,
    goals: &super::goals::Goals,
    row: &c::TaskLine,
    live: bool,
    ended_at: Option<Wall>,
) {
    let task = row.chip.task;
    let next = Goal { task, live, milestone: milestones.of(row, goals), ended_at };
    for goal in facts.goals.iter_mut() {
        if goal.task == row.chip.task {
            if !goal.live && live {
                *goal = next;
            } else if !goal.live && ended_at.is_some() {
                goal.ended_at = ended_at;
            }
            return;
        }
    }
    if let Some(part) = goals.attention(task) {
        facts.part_attention.push((task, part.clone())).expect("one part per goal");
    }
    facts.goals.push(next).expect("one fact per goal");
}

fn landed_milestone(root: &dyn Root, row: &w::ChangesLanded) -> Option<LandedMilestone> {
    row.goal.as_ref()?;
    let from = row.milestone.as_ref()?;
    let mut completed = None;
    if let Some(milestone) = root.pages().milestones()?.milestone(from.task)
        && let Some(totals) = &milestone.totals
        && let Some(ended) = &totals.ended
        && let Some(landing) = &totals.last_landing
        && let Some(line) = milestone_line(root, milestone.task)
    {
        let complete = super::milestones::state(line, milestone.goals.as_slice(), Some(totals), false)
            == super::milestones::State::Complete
            && landing.change == row.task;
        if complete {
            completed = Some(Wall::from_nanos(*ended));
        }
    }
    Some(LandedMilestone { task: from.task, name: from.title.clone(), completed })
}

#[expect(clippy::manual_find, reason = "step code uses no closures")]
fn milestone_line(root: &dyn Root, task: u64) -> Option<&c::TaskLine> {
    for line in root.pages().milestones()?.lines() {
        if line.chip.task == task {
            return Some(line);
        }
    }
    None
}

fn gather_chat(facts: &mut Facts, chats: &super::chats::Chats, line: &jig_client::contract::TaskLine) {
    for chat in &facts.chats {
        if chat.task == line.chip.task {
            return;
        }
    }
    if let Some(part) = chats.attention(line.chip.task) {
        facts.part_attention.push((line.chip.task, part.clone())).expect("one part per chat");
    }
    facts
        .chats
        .push(Chat {
            task: line.chip.task,
            activity: line.last_activity,
            draft: chats.documents.contains_key(&line.chip.task),
        })
        .expect("one fact per chat row");
}

fn origins(goal: Option<&w::ChangeFrom>, chat: Option<&w::ChangeFrom>) -> Belongs {
    if let Some(goal) = goal {
        return Belongs::Goal(goal.task);
    }
    match chat {
        Some(chat) => Belongs::Chat(chat.task),
        None => Belongs::Nothing,
    }
}

fn belongs(root: &dyn Root, task: u64) -> Belongs {
    use super::changes::From;
    let Some(page) = root.pages().changes() else { return Belongs::Nothing };
    if let Some(goal) = page.goal(task) {
        return Belongs::Goal(goal);
    }
    match page.from(task) {
        Some(From::Chat(task)) => Belongs::Chat(task),
        Some(From::Goal(_)) | None => Belongs::Nothing,
    }
}
