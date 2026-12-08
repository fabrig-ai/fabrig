//! The segments in order (temper/docs/design/domain/forge/change/branch-path.md).
use super::{Actor, Card, Gathered, Inputs, NESTED_STOPS, Offer, Opens, STOPS, Start, Step, Stop};
use super::{
    approvals,
    cards::{agent_card, append, card, fact, model_fact, number, stop},
    rules,
    scopes::Coverage,
    way::{self, Branch, BranchKind, Landing, Plan, WayStart},
};
use alloc::boxed::Box;
use skein_lib::{List, bytes};
use temper_engine_domain_forge_change::Way;
use temper_engine_domain_forge_vocabulary::{Follows, settings::Held};
use temper_protocol_temper_dir::CatchUp;

const GOAL_BRANCH: &[u8] = b"temper/0/g0";

const CODER: &[u8] = b"the coding agent";
const LANDS_LINE: &[u8] = b"Only the commit that passed its checks lands.";
const PLAN_LINE: &[u8] = b"It designs the goal and splits it into changes.";
const BUILD_LINE: &[u8] = b"It writes the change on its own branch.";
const BUILDS_LINE: &[u8] = b"Each change gets its own agent.";
const REPAIR: &[u8] = "an agent · fixes what failed".as_bytes();
const GATE_REPAIR_LINE: &[u8] = b"If a gate fails, an agent fixes it, then the gates run again.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Checks {
    None,
    Ci,
    Gates,
}

/// `A, B and C`: the parts joined by ", ", the last by " and "; none for no part.
fn joined(parts: &[&[u8]]) -> Option<Box<[u8]>> {
    let (last, preceding) = parts.split_last()?;
    let mut words = List::uncapped();
    let mut separator = b"".as_slice();
    for part in preceding {
        words.push(separator).expect("card words fit memory");
        words.push(*part).expect("card words fit memory");
        separator = b", ";
    }
    if !preceding.is_empty() {
        words.push(b" and ").expect("card words fit memory");
    }
    words.push(*last).expect("card words fit memory");
    Some(bytes::concat(words.as_slice()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Segment {
    Goal,
    WayHeld(usize),
    Base,
}

impl Segment {
    fn branch(self, inputs: &Inputs) -> &[u8] {
        match self {
            // Held templates use the goal-branch resource, even for a gathering.
            Self::Goal | Self::WayHeld(_) => GOAL_BRANCH,
            Self::Base => &inputs.branch,
        }
    }

    fn branch_words(self, inputs: &Inputs) -> &[u8] {
        match self.kind(inputs) {
            Some(BranchKind::Goal) => b"the goal's branch",
            Some(BranchKind::Milestone) => b"the milestone's branch",
            None => self.branch(inputs),
        }
    }

    fn by(self, inputs: &Inputs) -> Way {
        match self {
            Self::Goal | Self::WayHeld(_) => Way::Queue,
            Self::Base => inputs.by,
        }
    }

    fn held(self, inputs: &Inputs) -> Option<&Branch> {
        match self {
            Self::WayHeld(index) => match &inputs.start {
                Start::Way(start) => start.held.get(index),
                Start::Chat | Start::Goal { .. } => None,
            },
            Self::Base | Self::Goal => None,
        }
    }

    fn kind(self, inputs: &Inputs) -> Option<BranchKind> {
        match self {
            Self::Goal => Some(BranchKind::Goal),
            Self::WayHeld(_) => Some(self.held(inputs).expect("drawn held segment").kind),
            Self::Base => None,
        }
    }

    fn landings(self, inputs: &Inputs) -> &[Landing] {
        match self {
            Self::Goal => &[],
            Self::WayHeld(_) => &self.held(inputs).expect("drawn held segment").landings,
            Self::Base => match &inputs.start {
                Start::Chat | Start::Goal { .. } => &[],
                Start::Way(start) => &start.base,
            },
        }
    }

    fn incoming_branch(self, inputs: &Inputs) -> Option<BranchKind> {
        for landing in self.landings(inputs) {
            if let Some(kind) = landing.branch {
                return Some(kind);
            }
        }
        None
    }

    fn producer(self, inputs: &Inputs, who: &[u8], line: &[u8]) -> (Opens, Card) {
        let landings = self.landings(inputs);
        for landing in landings {
            if let Some(charter) = &landing.change.producer {
                return (
                    landing.opens(),
                    way::agent_card(inputs, charter, landing.change.producer_llm.as_ref(), who, line),
                );
            }
        }
        let opens = match landings.first() {
            Some(landing) => landing.opens(),
            None => Opens::Charter(inputs.producer),
        };
        (opens, agent_card(inputs, inputs.producer, who, CODER, line))
    }
}

struct Drawing {
    stops: List<Stop>,
    repaired: bool,
    draw: bool,
    offered: bool,
    stop_limit: usize, // room set aside for bars yet to be drawn
    count: usize,
}

impl Drawing {
    fn push(&mut self, stop: Stop) {
        self.count = self.count.saturating_add(1);
        self.keep(stop);
    }

    fn keep(&mut self, stop: Stop) {
        if self.draw && self.stops.as_slice().len() < self.stop_limit {
            self.stops.push(stop).expect("stops before reserved bars");
        }
    }

    fn agent(&mut self, inputs: &Inputs, charter: u32, step: Step, words: &[u8], who: &[u8], line: &[u8]) {
        let card = agent_card(inputs, charter, who, words, line);
        let needed = step == Step::Repair || step == Step::Resolve;
        let mut drawn = stop(Actor::Agent, step, words, Opens::Charter(charter), card);
        drawn.needed = needed;
        self.push(drawn);
    }

    fn repair(&mut self, inputs: &Inputs, segment: Segment, checks: Checks, review: bool) -> bool {
        if self.repaired {
            return false;
        }
        let (who, line): (&[u8], &[u8]) = match checks {
            Checks::Ci => (REPAIR, b"If CI or the review fails, an agent fixes it, then they run again.".as_slice()),
            Checks::Gates => (REPAIR, GATE_REPAIR_LINE),
            Checks::None => (
                "an agent · fixes what the review found".as_bytes(),
                b"If the review asks for more, an agent makes it, then the review runs again.",
            ),
        };
        let line =
            if checks == Checks::Ci && !review { b"If CI fails, an agent fixes it, then CI runs again." } else { line };
        let (opens, card) = segment.producer(inputs, who, line);
        let mut drawn = stop(Actor::Agent, Step::Repair, b"repair", opens, card);
        drawn.needed = true;
        drawn.over = repair_over(checks != Checks::None, review).into();
        self.push(drawn);
        self.repaired = true;
        true
    }

    fn ci(&mut self, inputs: &Inputs, opens: Opens, coverage: &Coverage) {
        let mut workflows = List::uncapped();
        if let Some(repository) = &inputs.repository {
            for workflow in &repository.workflows {
                if bytes::is_utf8(workflow) {
                    workflows.push(workflow.as_ref()).expect("repository workflows fit memory");
                }
            }
        }
        let facts = if let Some(workflows) = joined(workflows.as_slice()) {
            Box::from([fact(b"Workflows", &workflows)])
        } else {
            Box::from([])
        };
        let card = card(
            "code · holds the change until CI passes".as_bytes(),
            b"CI",
            facts,
            b"CI runs the repository's checks on the change.",
        );
        let words = if self.offered { b"CI".as_slice() } else { b"check" };
        let mut drawn = stop(Actor::Code, Step::Check, words, opens, card);
        drawn.over = coverage.over(inputs);
        self.push(drawn);
    }

    fn turn_code(&mut self, step: Step, words: &[u8], who: &[u8], line: &[u8]) {
        let card = card(who, b"the turn", Box::default(), line);
        self.push(stop(Actor::Code, step, words, Opens::Turn, card));
    }

    fn resolve(&mut self, inputs: &Inputs, segment: Segment) {
        let branch = segment.branch_words(inputs);
        let line = bytes::concat(&[
            b"If the change clashes with ",
            branch,
            b", an agent fixes it, then the checks run again.",
        ]);
        let (opens, card) = segment.producer(inputs, "an agent · fixes a conflict".as_bytes(), &line);
        let mut drawn = stop(Actor::Agent, Step::Resolve, b"resolve", opens, card);
        drawn.needed = true;
        self.push(drawn);
    }

    /// Draw a segment and return the index before its catch-up or, without one, its bar.
    fn segment(&mut self, inputs: &Inputs, segment: Segment) -> usize {
        let branch = segment.branch(inputs);
        let held_branch = segment != Segment::Base;
        let landings = segment.landings(inputs);
        let held = rules::covering(inputs, branch);
        let mut requires = rules::requirements(inputs, held.as_slice(), landings);
        if segment.by(inputs) == Way::Turn || !has_ci(inputs) {
            requires.ci = None;
        }
        if let Some(opens) = &requires.ci {
            self.ci(inputs, opens.clone(), &requires.coverage);
        }
        let reviews = rules::share_reviews(inputs, held.as_slice(), landings);
        let mut checks = if requires.ci.is_some() { Checks::Ci } else { Checks::None };
        let mut review = false;
        for gate in reviews.floor.as_slice() {
            let (charter, step, words, card) = if gate.check {
                if checks == Checks::None {
                    checks = Checks::Gates;
                }
                let who = bytes::concat(&["an agent · runs the repository's check ".as_bytes(), &number(gate.number)]);
                let line = b"It runs the repository's check before the change can land.";
                (inputs.producer, Step::Check, b"check".as_slice(), segment.producer(inputs, &who, line).1)
            } else {
                review = true;
                let charter = inputs.reviewer;
                let (who, line) = review_words(gate.blocking);
                (charter, Step::Review, b"review".as_slice(), agent_card(inputs, charter, who, b"the reviewer", line))
            };
            let mut drawn = stop(Actor::Agent, step, words, Opens::Gate { number: gate.number, charter }, card);
            drawn.over = gate.coverage.over(inputs);
            self.push(drawn);
        }
        review |= self.way_gates(inputs, landings, &reviews);
        if (checks != Checks::None || review)
            && self.repair(inputs, segment, checks, review)
            && let Some(opens) = requires.ci
        {
            self.ci(inputs, opens, &requires.coverage);
        }
        self.approvals(inputs, held.as_slice(), landings);
        let close_charter = match inputs.start {
            Start::Goal { charter, close_out, .. } => {
                if !held_branch && close_out {
                    Some(charter)
                } else {
                    None
                }
            }
            Start::Chat | Start::Way(_) => None,
        };
        let preceding =
            if close_charter.is_some() { Some(core::mem::replace(&mut self.stops, List::uncapped())) } else { None };
        self.land(inputs, segment, requires.conflict, review);
        if let Some(mut preceding) = preceding {
            // Keep the landing and its close-out before the final bar even when earlier stops fill the path.
            let room = self.stop_limit.saturating_sub(self.stops.as_slice().len()).saturating_sub(1);
            let keep = preceding.as_slice().len().min(room);
            preceding.truncate(u32::try_from(keep).expect("path stop bound fits u32"));
            let landing = core::mem::replace(&mut self.stops, preceding);
            for stop in landing.into_boxed() {
                self.keep(stop);
            }
        }
        if let Some(charter) = close_charter {
            let card = agent_card(
                inputs,
                charter,
                "an agent · brings the goal's records up to date".as_bytes(),
                b"the coordinator",
                b"After landing, it updates what the goal leaves behind.",
            );
            self.push(stop(Actor::Agent, Step::CloseOut, b"close-out", Opens::Charter(charter), card));
        }
        self.tiers(inputs, segment);
        let end = self.stops.as_slice().len();
        if let Some(kind) = segment.kind(inputs) {
            let held = segment.held(inputs);
            let (base, automatic) = match held {
                Some(held) => (held.base, held.catch_up == CatchUp::AfterEachLanding),
                None => (None, false),
            };
            self.catch_up(inputs, kind, base, automatic);
        }
        end
    }

    /// Draw the way's start and return the index of its plan, if drawn.
    fn way_start(&mut self, inputs: &Inputs, start: &WayStart, offer: Option<Offer<'_>>) -> Option<usize> {
        if let Some(offer) = offer {
            self.push(talk());
            if start.handed {
                self.push(chat_makes(offer));
                if offer.delivery_hook {
                    self.push(delivery_check());
                }
                self.push(accept());
                return None;
            }
        }
        let mut target = Segment::Base;
        for (index, branch) in start.held.iter().enumerate() {
            for landing in &branch.landings {
                if landing.branch.is_none() {
                    target = Segment::WayHeld(index);
                    break;
                }
            }
            if target != Segment::Base {
                break;
            }
        }
        if let Some(plan) = start.plan() {
            if offer.is_none() {
                self.push(draft());
            }
            let first = self.stops.as_slice().len();
            self.push(plan_stop(
                inputs,
                plan,
                Step::Plan,
                b"plan",
                "an agent · cuts the draft into changes".as_bytes(),
                PLAN_LINE,
            ));
            if target != Segment::Base || start.base.len() > 1 {
                let (opens, card) =
                    target.producer(inputs, "agents · make the goal's changes, in parallel".as_bytes(), BUILDS_LINE);
                let offered_words;
                let words = if self.offered
                    && let Some(name) = producer_name(target, inputs)
                {
                    offered_words = bytes::concat(&[name, " ×n".as_bytes()]);
                    offered_words.as_ref()
                } else {
                    "produce ×n".as_bytes()
                };
                self.push(stop(Actor::Agent, Step::ProduceMany, words, opens, card));
            }
            (first < self.stops.as_slice().len()).then_some(first)
        } else {
            if offer.is_none() {
                self.push(ask());
            }
            let (opens, card) = target.producer(inputs, "an agent · makes the change".as_bytes(), BUILD_LINE);
            let words = if self.offered { producer_name(target, inputs).unwrap_or(b"produce") } else { b"produce" };
            self.push(stop(Actor::Agent, Step::Produce, words, opens, card));
            None
        }
    }

    fn way_gates(&mut self, inputs: &Inputs, landings: &[Landing], reviews: &rules::Reviews) -> bool {
        let mut review = false;
        for landing in landings {
            let capped = if reviews.implicit_review { landing.capped_alias() } else { None };
            for (index, gate) in landing.change.gates.iter().enumerate() {
                if reviews.uncapped_alias && gate.max_verdicts.is_none() && landing.shared_gate == Some(index) {
                    continue;
                }
                review = true;
                let (who, line) = review_words(!gate.advisory);
                let card = if capped == Some(index) {
                    agent_card(inputs, inputs.reviewer, who, b"the reviewer", line)
                } else {
                    way::agent_card(inputs, &gate.charter, gate.llm.as_ref(), who, line)
                };
                let mut drawn = stop(Actor::Agent, Step::Review, b"review", Opens::Recipe(gate.name.clone()), card);
                if gate.path_only {
                    drawn.over = b"by path".as_slice().into();
                }
                self.push(drawn);
            }
        }
        review
    }

    fn land(&mut self, inputs: &Inputs, segment: Segment, conflict: Option<Opens>, review: bool) {
        match segment.by(inputs) {
            Way::Queue => self.queue(inputs, segment, conflict),
            Way::Turn => self.turn(inputs, segment, review),
        }
    }

    fn queue(&mut self, inputs: &Inputs, segment: Segment, conflict: Option<Opens>) {
        let kind = segment.kind(inputs);
        let incoming = segment.incoming_branch(inputs);
        let branch = segment.branch_words(inputs);
        if let Some(opens) = conflict {
            let who = bytes::concat(&["code · finds a clash with ".as_bytes(), branch]);
            let line = bytes::concat(&[
                b"When ",
                branch,
                b" has moved, it is merged into the change; a clash goes to resolve.",
            ]);
            let card = card(&who, b"the queue", Box::default(), &line);
            let mut drawn = stop(Actor::Code, Step::Conflict, b"conflict", opens, card);
            drawn.needed = true;
            self.push(drawn);
            self.resolve(inputs, segment);
        }
        let (who, line): (Box<[u8]>, &[u8]) = match kind {
            Some(BranchKind::Milestone) => (
                "code · lands into the milestone's branch".as_bytes().into(),
                b"Checked work joins the milestone's branch.".as_slice(),
            ),
            Some(BranchKind::Goal) if incoming.is_some() => {
                ("code · lands into the goal's branch".as_bytes().into(), b"Checked work joins the goal's branch.")
            }
            Some(BranchKind::Goal) => (
                "code · lands each change into the goal's branch".as_bytes().into(),
                b"Each checked change joins the goal's branch.",
            ),
            None if incoming == Some(BranchKind::Milestone) => {
                (bytes::concat(&["code · lands the milestone on ".as_bytes(), branch]), LANDS_LINE)
            }
            None if is_goal(&inputs.start) => {
                (bytes::concat(&["code · lands the goal on ".as_bytes(), branch]), LANDS_LINE)
            }
            None => ("code · lands the change".as_bytes().into(), LANDS_LINE),
        };
        let card = card(&who, b"the queue", Box::default(), line);
        let mut drawn = stop(Actor::Code, Step::Merge, b"merge", Opens::Queue, card);
        drawn.over = match kind {
            Some(BranchKind::Milestone) => b"into milestone".as_slice().into(),
            Some(BranchKind::Goal) => b"into goal".as_slice().into(),
            None => Box::default(),
        };
        self.push(drawn);
    }

    fn turn(&mut self, inputs: &Inputs, segment: Segment, review: bool) {
        let branch = segment.branch_words(inputs);
        self.turn_code(
            Step::Prepare,
            b"prepare",
            &bytes::concat(&["code · rebases the change onto ".as_bytes(), branch]),
            &bytes::concat(&[b"So it is tested on the latest ", branch, b"."]),
        );
        self.resolve(inputs, segment);
        if let Some(repository) = &inputs.repository
            && !repository.gates.is_empty()
        {
            let mut names = List::uncapped();
            for name in &repository.gates {
                if !names.is_empty() {
                    append(&mut names, b", ");
                }
                append(&mut names, name);
            }
            let card = card(
                "code · runs the test gates".as_bytes(),
                b"the turn",
                Box::new([fact(b"Gates", names.as_slice())]),
                b"The gates test the change before it lands.",
            );
            self.push(stop(Actor::Code, Step::Prove, b"prove", Opens::Turn, card));
            self.repair(inputs, segment, Checks::Gates, review);
        }
        self.turn_code(Step::Turn, b"turn", "code · lands the change".as_bytes(), LANDS_LINE);
    }

    fn catch_up(&mut self, inputs: &Inputs, kind: BranchKind, base: Option<BranchKind>, automatic: bool) {
        let branch = match base {
            Some(BranchKind::Goal) => b"the parent goal's branch".as_slice(),
            Some(BranchKind::Milestone) => b"the milestone's branch".as_slice(),
            None => &inputs.branch,
        };
        let target = match kind {
            BranchKind::Goal => b"the goal's".as_slice(),
            BranchKind::Milestone => b"the milestone's".as_slice(),
        };
        let who = bytes::concat(&["code · brings ".as_bytes(), branch, b" into ", target, b" branch"]);
        let line = bytes::concat(&[
            b"It keeps ",
            target,
            b" branch up to date as ",
            branch,
            b" moves; a conflict goes to resolve.",
        ]);
        let card = card(&who, b"the merge job", Box::default(), &line);
        let mut drawn = stop(Actor::Code, Step::CatchUp, b"catch up", Opens::Nothing, card);
        drawn.needed = !automatic;
        self.push(drawn);
    }

    fn approvals(&mut self, inputs: &Inputs, held: &[Held], landings: &[Landing]) {
        for approval in &approvals::collect(inputs, held, false, landings) {
            let words = approvals::approval_words(&approval.role, approval.count, !approval.coverage.all);
            let card = approvals::approval_card(approval);
            let mut drawn = stop(Actor::Person, Step::Approve, &words, approval.opens.clone(), card);
            drawn.over = approval.coverage.over(inputs);
            self.push(drawn);
        }
    }

    fn tiers(&mut self, inputs: &Inputs, segment: Segment) {
        let branch = segment.branch(inputs);
        let kind = segment.kind(inputs);
        if let Some(repository) = &inputs.repository {
            for tier in &repository.tiers {
                if !follows(&tier.follows, branch, kind.is_some()) {
                    continue;
                }
                let (step, words, who, line): (Step, &[u8], &str, Box<[u8]>) = match kind {
                    Some(BranchKind::Goal) => (
                        Step::Check,
                        b"check",
                        "code · checks the goal's branch",
                        b"The tier checks work on the goal's branch.".as_slice().into(),
                    ),
                    Some(BranchKind::Milestone) => (
                        Step::Check,
                        b"check",
                        "code · checks the milestone's branch",
                        b"The tier checks work on the milestone's branch.".as_slice().into(),
                    ),
                    None => (
                        Step::Verify,
                        b"verify",
                        "code · checks what landed",
                        bytes::concat(&[b"The tier runs on ", branch, b" after each landing."]),
                    ),
                };
                let checks = if tier.description.is_empty() { &tier.name } else { &tier.description };
                let card = card(who.as_bytes(), &tier.name, Box::new([fact(b"Checks", checks)]), &line);
                self.push(stop(Actor::Code, step, words, Opens::Tier(tier.name.clone()), card));
                if kind.is_some() && !self.repaired {
                    match inputs.start {
                        Start::Goal { charter, .. } => {
                            let card = agent_card(inputs, charter, REPAIR, b"the coordinator", GATE_REPAIR_LINE);
                            let mut drawn = stop(Actor::Agent, Step::Repair, b"repair", Opens::Charter(charter), card);
                            drawn.needed = true;
                            drawn.over = b"tests".as_slice().into();
                            self.push(drawn);
                            self.repaired = true;
                        }
                        Start::Way(_) => {
                            if let Some(held) = segment.held(inputs)
                                && let Some(plan) = &held.plan
                            {
                                let mut repair =
                                    plan_stop(inputs, plan, Step::Repair, b"repair", REPAIR, GATE_REPAIR_LINE);
                                repair.needed = true;
                                repair.over = b"tests".as_slice().into();
                                self.push(repair);
                                self.repaired = true;
                            }
                        }
                        Start::Chat => {}
                    }
                }
            }
        }
    }
}

fn follows(follows: &Follows, branch: &[u8], goal: bool) -> bool {
    match follows {
        Follows::Landing => !goal,
        Follows::Branch(name) => name.as_ref() == branch,
        Follows::Goals => goal,
    }
}

fn repair_over(tests: bool, review: bool) -> &'static [u8] {
    match (tests, review) {
        (true, true) => b"tests, review",
        (true, false) => b"tests",
        (false, true) => b"review",
        (false, false) => b"",
    }
}

fn has_ci(inputs: &Inputs) -> bool {
    match &inputs.repository {
        Some(repository) => repository.ci,
        None => false,
    }
}

fn is_goal(start: &Start) -> bool {
    match start {
        Start::Chat => false,
        Start::Goal { .. } => true,
        Start::Way(start) => start.plan().is_some(),
    }
}

fn review_words(blocking: bool) -> (&'static [u8], &'static [u8]) {
    if blocking {
        ("an agent · holds the change until it approves".as_bytes(), b"It reads the change before it can land.")
    } else {
        ("an agent · advises on the change".as_bytes(), b"It reads the change and gives advice without holding it.")
    }
}

fn plan_stop(inputs: &Inputs, plan: &Plan, step: Step, words: &[u8], who: &[u8], line: &[u8]) -> Stop {
    let card = way::agent_card(inputs, &plan.charter, plan.models.as_ref(), who, line);
    stop(Actor::Agent, step, words, Opens::Recipe(plan.name.clone()), card)
}

fn bar(branch: &[u8], kind: Option<BranchKind>) -> Stop {
    let (words, who, line): (&[u8], &str, &[u8]) = match kind {
        Some(BranchKind::Goal) => (
            b"goal branch".as_slice(),
            "a branch · holds the goal's changes",
            b"They land on main together, as one.".as_slice(),
        ),
        Some(BranchKind::Milestone) => {
            (b"milestone branch".as_slice(), "a branch · holds the milestone's work", b"It lands together, as one.")
        }
        None => (branch, "a branch · where the change lands", b"The finished work lands here."),
    };
    stop(Actor::Bar, Step::Branch, words, Opens::Nothing, card(who.as_bytes(), words, Box::default(), line))
}

fn ask() -> Stop {
    let card =
        card("a person · asks for the change".as_bytes(), b"you", Box::default(), b"You say what you want changed.");
    stop(Actor::Person, Step::Ask, b"you ask", Opens::Nothing, card)
}

fn draft() -> Stop {
    let card = card(
        "a person · writes the draft with an agent".as_bytes(),
        b"you",
        Box::default(),
        b"You work out what to build before starting the goal.",
    );
    stop(Actor::Person, Step::Draft, b"draft", Opens::Nothing, card)
}

fn producer_name(segment: Segment, inputs: &Inputs) -> Option<&[u8]> {
    for landing in segment.landings(inputs) {
        if let Some(producer) = &landing.producer {
            return Some(producer);
        }
    }
    None
}

fn talk() -> Stop {
    let card = card(
        "a person · works it out with the agent".as_bytes(),
        b"you",
        Box::default(),
        b"You and the agent work out what to do.",
    );
    stop(Actor::Person, Step::Ask, b"you talk", Opens::Nothing, card)
}

fn chat_makes(offer: Offer<'_>) -> Stop {
    let who = "an agent · makes the change with you".as_bytes();
    let line = b"The agent makes the change in its own copy.";
    let (opens, card) = if let Some(recipe) = offer.project_chat
        && let Some(chat) = way::project_chat_card(recipe, offer.chat, who, line)
    {
        chat
    } else if let Some(chat) = offer.chat {
        (Opens::Charter(chat.charter), card(who, b"the chat", Box::new([model_fact(chat)]), line))
    } else {
        (Opens::Nothing, card(who, b"the chat", Box::default(), line))
    };
    stop(Actor::Agent, Step::Produce, b"it makes", opens, card)
}

fn delivery_check() -> Stop {
    let card = card(
        "code · runs the delivery check".as_bytes(),
        b"the delivery check",
        Box::default(),
        b"It runs when the agent offers the change.",
    );
    stop(Actor::Code, Step::Check, b"check", Opens::Nothing, card)
}

fn accept() -> Stop {
    let card = card(
        "a person · decides whether it lands".as_bytes(),
        b"you",
        Box::default(),
        b"Nothing lands until you accept it.",
    );
    stop(Actor::Person, Step::Approve, b"you accept", Opens::Nothing, card)
}

pub(super) struct Drawn {
    pub(super) stops: Box<[Stop]>,
    pub(super) count: usize,
    pub(super) gathered: Option<Gathered>,
}

pub(super) fn stops(inputs: &Inputs, draw: bool, offer: Option<Offer<'_>>) -> Drawn {
    let nested = match &inputs.start {
        Start::Way(start) => start.held.len() > 1,
        Start::Chat | Start::Goal { .. } => false,
    };
    let bound = if nested { NESTED_STOPS } else { STOPS };
    let mut drawing = Drawing {
        stops: List::uncapped(),
        repaired: false,
        draw,
        offered: offer.is_some(),
        stop_limit: bound.saturating_sub(1),
        count: 0,
    };
    let repeat = match inputs.start {
        Start::Chat => {
            drawing.push(ask());
            drawing.agent(
                inputs,
                inputs.producer,
                Step::Produce,
                b"produce",
                "an agent · makes the change".as_bytes(),
                BUILD_LINE,
            );
            None
        }
        Start::Goal { charter, design, .. } => {
            drawing.push(draft());
            if design {
                let card = agent_card(
                    inputs,
                    charter,
                    "an agent · designs the goal, then cuts it into changes".as_bytes(),
                    b"the coordinator",
                    b"It lands the design first, then the changes build on it.",
                );
                drawing.push(stop(Actor::Agent, Step::Design, b"design", Opens::Charter(charter), card));
            } else {
                drawing.agent(
                    inputs,
                    charter,
                    Step::Plan,
                    b"plan",
                    "an agent · cuts the draft into changes".as_bytes(),
                    PLAN_LINE,
                );
            }
            drawing.agent(
                inputs,
                inputs.producer,
                Step::ProduceMany,
                "produce ×n".as_bytes(),
                "agents · make the goal's changes, in parallel".as_bytes(),
                BUILDS_LINE,
            );
            drawing.segment(inputs, Segment::Goal);
            drawing.push(bar(&inputs.branch, Some(BranchKind::Goal)));
            None
        }
        Start::Way(ref start) => {
            // A nested path keeps its branch boundaries even when the stops fill the path.
            let held = start.held.len().min(bound.saturating_sub(1));
            if nested {
                drawing.stop_limit = drawing.stop_limit.saturating_sub(held);
            }
            let first = drawing.way_start(inputs, start, offer);
            let mut end = None;
            for (index, branch) in start.held.iter().enumerate() {
                let before_catch_up = drawing.segment(inputs, Segment::WayHeld(index));
                if branch.kind == BranchKind::Milestone && branch.base.is_none() {
                    end = Some(before_catch_up);
                }
                if nested && index < held {
                    drawing.stop_limit = drawing.stop_limit.saturating_add(1);
                }
                drawing.push(bar(&inputs.branch, Some(branch.kind)));
            }
            if let (Some(recipe), Some(first)) = (&start.gathered, first) { Some((recipe, first, end)) } else { None }
        }
    };
    drawing.segment(inputs, Segment::Base);
    let gathered = if let Some((recipe, first, end)) = repeat {
        let end = end.unwrap_or(drawing.stops.as_slice().len());
        Some(Gathered {
            first: u32::try_from(first).expect("path stop bound fits u32"),
            end: u32::try_from(end).expect("path stop bound fits u32"),
            recipe: recipe.clone(),
        })
    } else {
        None
    };
    drawing.stop_limit = bound;
    drawing.push(bar(&inputs.branch, None));
    Drawn { stops: drawing.stops.into_boxed(), count: drawing.count, gathered }
}
