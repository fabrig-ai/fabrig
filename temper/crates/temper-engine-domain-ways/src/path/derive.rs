//! The segments in order (temper/docs/design/domain/forge/change/branch-path.md).
use super::{Actor, Card, Gathered, Inputs, NESTED_STOPS, Offer, Opens, STOPS, Start, Step, Stop};
use super::{
    approvals,
    cards::{agent_card, append, card, coordinator_card, fact, number, role_card, stop, text},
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
const LANDS_LINE: &[u8] = b"Code lands only the commit that passed its checks.";
const REPAIR: &[u8] = "an agent · repairs what a check or a review found, then goes back through them".as_bytes();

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

    fn producer(self, inputs: &Inputs, who: &[u8]) -> (Opens, Card) {
        let landings = self.landings(inputs);
        for landing in landings {
            if let Some(charter) = &landing.change.producer {
                return (
                    landing.opens(),
                    way::agent_card(inputs, charter, landing.change.producer_llm.as_ref(), None, who),
                );
            }
        }
        let opens = match landings.first() {
            Some(landing) => landing.opens(),
            None => Opens::Charter(inputs.producer),
        };
        (opens, agent_card(inputs, inputs.producer, who, CODER))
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

    fn agent(&mut self, inputs: &Inputs, charter: u32, step: Step, words: &[u8], who: &[u8], name: &[u8]) {
        let card = agent_card(inputs, charter, who, name);
        let needed = step == Step::Repair || step == Step::Resolve;
        let mut drawn = stop(Actor::Agent, step, words, Opens::Charter(charter), card);
        drawn.needed = needed;
        self.push(drawn);
    }

    fn repair(&mut self, inputs: &Inputs, segment: Segment, tests: bool, review: bool) -> bool {
        if self.repaired {
            return false;
        }
        let (opens, card) = segment.producer(inputs, REPAIR);
        let mut drawn = stop(Actor::Agent, Step::Repair, b"repair", opens, card);
        drawn.needed = true;
        drawn.over = repair_over(tests, review).into();
        self.push(drawn);
        self.repaired = true;
        true
    }

    fn ci(&mut self, inputs: &Inputs, opens: Opens, coverage: &Coverage) {
        let mut workflows = List::uncapped();
        let mut contexts = List::uncapped();
        if let Some(repository) = &inputs.repository {
            for workflow in &repository.workflows {
                if bytes::is_utf8(workflow) {
                    workflows.push(workflow.as_ref()).expect("repository workflows fit memory");
                }
            }
            for context in &repository.contexts {
                if bytes::is_utf8(context) {
                    contexts.push(context.as_ref()).expect("required checks fit memory");
                }
            }
        }
        let checks = match joined(contexts.as_slice()) {
            Some(contexts) => bytes::concat(&[b"the CI workflows' checks ", &contexts, b", at the change's head"]),
            None => b"every check the repository's CI workflows report, at the change's head".as_slice().into(),
        };
        let mut facts = List::uncapped();
        if let Some(workflows) = joined(workflows.as_slice()) {
            facts.push(fact(b"Workflows", &workflows)).expect("two CI facts at most");
        }
        facts.push(fact(b"Checks", &checks)).expect("two CI facts at most");
        let card = card(
            "code · holds a change until CI passes".as_bytes(),
            b"CI",
            facts.into_boxed(),
            b"CI runs the repository's checks at the change's head.",
        );
        let words = if self.offered { b"CI".as_slice() } else { b"check" };
        let mut drawn = stop(Actor::Code, Step::Check, words, opens, card);
        drawn.over = coverage.over(inputs);
        self.push(drawn);
    }

    fn turn_code(&mut self, step: Step, words: &[u8], who: &[u8], does: &[u8], line: &[u8]) {
        let card = card(who, b"the turn", Box::new([fact(b"Does", does)]), line);
        self.push(stop(Actor::Code, step, words, Opens::Turn, card));
    }

    fn resolve(&mut self, inputs: &Inputs, segment: Segment) {
        let (opens, card) = segment.producer(
            inputs,
            "an agent · settles a conflict with its branch, then goes back through the checks".as_bytes(),
        );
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
        let mut gates = rules::gates(inputs, held.as_slice());
        let floor_review = rules::share_reviews(&mut gates, landings);
        let mut tests = requires.ci.is_some();
        let mut review = false;
        for gate in gates.as_slice() {
            tests |= gate.check;
            review |= !gate.check;
            let (charter, step, words, who, name) = if gate.check {
                let who = bytes::concat(&["an agent · runs the repository's check ".as_bytes(), &number(gate.number)]);
                (inputs.producer, Step::Check, b"check".as_slice(), who, CODER)
            } else {
                (
                    inputs.reviewer,
                    Step::Review,
                    b"review".as_slice(),
                    review_who(gate.blocking).into(),
                    b"the reviewer".as_slice(),
                )
            };
            let card =
                if gate.check { segment.producer(inputs, &who).1 } else { agent_card(inputs, charter, &who, name) };
            let mut drawn = stop(Actor::Agent, step, words, Opens::Gate { number: gate.number, charter }, card);
            drawn.over = gate.coverage.over(inputs);
            self.push(drawn);
        }
        review |= self.way_gates(inputs, landings, floor_review);
        if (tests || review)
            && self.repair(inputs, segment, tests, review)
            && let Some(opens) = requires.ci
        {
            self.ci(inputs, opens, &requires.coverage);
        }
        self.approvals(inputs, held.as_slice(), landings);
        let mut checked = tests;
        if held_branch && let Some(repository) = &inputs.repository {
            for tier in &repository.tiers {
                checked |= follows(&tier.follows, branch, held_branch);
            }
        }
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
        self.land(inputs, segment, requires.conflict, checked, review);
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
            let lands = bytes::concat(&[b"as one change into ", branch, b", by ", branch, b"'s rules"]);
            let card = coordinator_card(
                inputs,
                charter,
                "an agent · after the landing, brings what the goal leaves up to date".as_bytes(),
                fact(b"Lands", &lands),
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
            self.push(talk(offer.delegate));
            if start.handed {
                self.push(chat_makes(inputs, offer));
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
            ));
            if target != Segment::Base || start.base.len() > 1 {
                let (opens, card) = target.producer(inputs, "agents · make the goal's changes, in parallel".as_bytes());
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
            let (opens, card) = target.producer(inputs, "an agent · makes the change".as_bytes());
            let words = if self.offered { producer_name(target, inputs).unwrap_or(b"produce") } else { b"produce" };
            self.push(stop(Actor::Agent, Step::Produce, words, opens, card));
            None
        }
    }

    fn way_gates(&mut self, inputs: &Inputs, landings: &[Landing], floor_review: bool) -> bool {
        let mut review = false;
        for landing in landings {
            let shared = if floor_review { landing.shared_gate } else { None };
            for (index, gate) in landing.change.gates.iter().enumerate() {
                if shared == Some(index) {
                    continue;
                }
                review = true;
                let card = way::agent_card(
                    inputs,
                    &gate.charter,
                    gate.llm.as_ref(),
                    gate.lens.as_deref(),
                    review_who(!gate.advisory),
                );
                let mut drawn = stop(Actor::Agent, Step::Review, b"review", Opens::Recipe(gate.name.clone()), card);
                if gate.path_only {
                    drawn.over = b"by path".as_slice().into();
                }
                self.push(drawn);
            }
        }
        review
    }

    fn land(&mut self, inputs: &Inputs, segment: Segment, conflict: Option<Opens>, tests: bool, review: bool) {
        match segment.by(inputs) {
            Way::Queue => self.queue(inputs, segment, conflict, tests),
            Way::Turn => self.turn(inputs, segment, review),
        }
    }

    fn queue(&mut self, inputs: &Inputs, segment: Segment, conflict: Option<Opens>, tests: bool) {
        let branch = segment.branch(inputs);
        let kind = segment.kind(inputs);
        let incoming = segment.incoming_branch(inputs);
        let branch = if kind == Some(BranchKind::Milestone) { b"the milestone's branch".as_slice() } else { branch };
        if let Some(opens) = conflict {
            let change = match incoming {
                Some(BranchKind::Milestone) => b"the milestone's branch".as_slice(),
                Some(BranchKind::Goal) if kind == Some(BranchKind::Goal) => b"the child goal's branch".as_slice(),
                Some(BranchKind::Goal) => b"the goal's branch".as_slice(),
                None if kind.is_none() && is_goal(&inputs.start) => b"the goal's branch".as_slice(),
                None => b"the change".as_slice(),
            };
            let who = bytes::concat(&["code · ".as_bytes(), branch, b" has moved in a way that clashes with ", change]);
            let when = bytes::concat(&[
                change,
                b" reaches the front of the queue: ",
                branch,
                b" is merged into it, never by an agent",
            ]);
            let clean = if tests { b"it is checked again and lands".as_slice() } else { b"it lands".as_slice() };
            let card = card(
                &who,
                b"the queue",
                Box::new([
                    fact(b"When", &when),
                    fact(b"Merged cleanly", clean),
                    fact(b"A clash", b"it leaves the queue and goes to resolve"),
                ]),
                b"The queue detects conflicts when it brings work up to date.",
            );
            let mut drawn = stop(Actor::Code, Step::Conflict, b"conflict", opens, card);
            drawn.needed = true;
            self.push(drawn);
            self.resolve(inputs, segment);
        }
        let (who, line): (Box<[u8]>, &[u8]) = match kind {
            Some(BranchKind::Milestone) => (
                "code · lands into the milestone's branch".as_bytes().into(),
                b"The queue lands the checked work in the milestone's branch.".as_slice(),
            ),
            Some(BranchKind::Goal) if incoming.is_some() => (
                "code · lands into the goal's branch".as_bytes().into(),
                b"The queue lands the checked work in the goal's branch.",
            ),
            Some(BranchKind::Goal) => (
                "code · lands each change into the goal's branch".as_bytes().into(),
                b"The queue lands each checked change in the goal's branch.",
            ),
            None if incoming == Some(BranchKind::Milestone) => (
                bytes::concat(&["code · lands the milestone on ".as_bytes(), branch]),
                b"The queue lands the checked milestone as a whole.",
            ),
            None if is_goal(&inputs.start) => (
                bytes::concat(&["code · lands the goal on ".as_bytes(), branch]),
                b"The queue lands the checked goal as a whole.",
            ),
            None => ("code · lands the change".as_bytes().into(), LANDS_LINE),
        };
        let card =
            card(&who, b"the queue", Box::new([fact(b"Does", b"merges exactly the commit its checks saw")]), line);
        let mut drawn = stop(Actor::Code, Step::Merge, b"merge", Opens::Queue, card);
        drawn.over = match kind {
            Some(BranchKind::Milestone) => b"into milestone".as_slice().into(),
            Some(BranchKind::Goal) => b"into goal".as_slice().into(),
            None => Box::default(),
        };
        self.push(drawn);
    }

    fn turn(&mut self, inputs: &Inputs, segment: Segment, review: bool) {
        self.turn_code(
            Step::Prepare,
            b"prepare",
            "code · puts the change on its branch's tip".as_bytes(),
            b"rebases the change onto its branch's tip",
            b"Code prepares a candidate on the latest branch tip.",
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
                "code · runs the test gates at the candidate".as_bytes(),
                b"the turn",
                Box::new([fact(b"Gates", names.as_slice())]),
                b"The test gates check the candidate before it lands.",
            );
            self.push(stop(Actor::Code, Step::Prove, b"prove", Opens::Turn, card));
            self.repair(inputs, segment, true, review);
        }
        self.turn_code(
            Step::Turn,
            b"turn",
            "code · lands the change".as_bytes(),
            b"moves the branch to exactly the proved candidate",
            LANDS_LINE,
        );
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
        let who = bytes::concat(&["code · takes ".as_bytes(), branch, b" into ", target, b" branch"]);
        let does = bytes::concat(&[
            b"merges ",
            branch,
            b"'s tip into a branch made at ",
            target,
            b" tip, landing as a change into it",
        ]);
        let when = if automatic {
            bytes::concat(&[b"after each landing into ", branch])
        } else {
            let open_work = match kind {
                BranchKind::Goal => b"the goal's open work".as_slice(),
                BranchKind::Milestone => b"the milestone's open work".as_slice(),
            };
            bytes::concat(&[b"the coordinator's call, as ", branch, b"'s landings touch ", open_work])
        };
        let card = card(
            &who,
            b"the merge job",
            Box::new([fact(b"Does", &does), fact(b"When", &when), fact(b"A conflict", b"goes to resolve")]),
            b"The merge job brings the held branch up to date with its base.",
        );
        let mut drawn = stop(Actor::Code, Step::CatchUp, b"catch up", Opens::Nothing, card);
        drawn.needed = !automatic;
        self.push(drawn);
    }

    fn approvals(&mut self, inputs: &Inputs, held: &[Held], landings: &[Landing]) {
        for approval in &approvals::collect(inputs, held, false, landings) {
            let words = approvals::approval_words(&approval.role, approval.count, !approval.coverage.all);
            let card = approvals::approval_card(inputs, held, landings, approval);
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
                let (step, words, who, when, line): (Step, &[u8], &str, &[u8], &[u8]) = match kind {
                    Some(BranchKind::Goal) => (
                        Step::Check,
                        b"check".as_slice(),
                        "code · checks the goal's branch",
                        b" on the goal's branch".as_slice(),
                        b"The tier checks work on the goal's branch.".as_slice(),
                    ),
                    Some(BranchKind::Milestone) => (
                        Step::Check,
                        b"check".as_slice(),
                        "code · checks the milestone's branch",
                        b" on the milestone's branch".as_slice(),
                        b"The tier checks work on the milestone's branch.",
                    ),
                    None => (
                        Step::Verify,
                        b"verify".as_slice(),
                        "code · checks what landed",
                        b" after each landing".as_slice(),
                        b"The tier verifies the work after it lands.",
                    ),
                };
                let runs = bytes::concat(&[b"the tier ", &text(&tier.name, super::VALUE), when]);
                let mut facts = List::uncapped();
                facts.push(fact(b"Runs", &runs)).expect("tier runs");
                if !tier.description.is_empty() {
                    facts.push(fact(b"Checks", &tier.description)).expect("tier description");
                }
                let card = card(who.as_bytes(), &tier.name, facts.into_boxed(), line);
                self.push(stop(Actor::Code, step, words, Opens::Tier(tier.name.clone()), card));
                if kind.is_some() && !self.repaired {
                    match inputs.start {
                        Start::Goal { charter, .. } => {
                            let card = agent_card(
                                inputs,
                                charter,
                                "an agent · repairs a red on the goal's branch".as_bytes(),
                                b"the coordinator",
                            );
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
                                let mut repair = plan_stop(
                                    inputs,
                                    plan,
                                    Step::Repair,
                                    b"repair",
                                    "an agent · repairs a red on the goal's branch".as_bytes(),
                                );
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

fn review_who(blocking: bool) -> &'static [u8] {
    if blocking {
        "an agent · holds a change until it approves".as_bytes()
    } else {
        "an agent · advises; holds nothing".as_bytes()
    }
}

fn plan_stop(inputs: &Inputs, plan: &Plan, step: Step, words: &[u8], who: &[u8]) -> Stop {
    let card = way::agent_card(inputs, &plan.charter, plan.models.as_ref(), None, who);
    stop(Actor::Agent, step, words, Opens::Recipe(plan.name.clone()), card)
}

fn bar(branch: &[u8], kind: Option<BranchKind>) -> Stop {
    let (words, who, line): (&[u8], &str, &[u8]) = match kind {
        Some(BranchKind::Goal) => (
            b"goal branch".as_slice(),
            "a branch · holds the goal's changes until it lands whole",
            b"The branch collects the goal's changes so they can land together.".as_slice(),
        ),
        Some(BranchKind::Milestone) => (
            b"milestone branch".as_slice(),
            "a branch · holds the milestone's landings until it lands whole",
            b"The branch collects the milestone's work so it can land together.",
        ),
        None => (branch, "a branch · where the change lands", b"The branch receives the finished work."),
    };
    stop(Actor::Bar, Step::Branch, words, Opens::Nothing, card(who.as_bytes(), words, Box::default(), line))
}

fn ask() -> Stop {
    let card = card(
        "a person · asks for the change".as_bytes(),
        b"you",
        Box::new([fact(b"Starts", b"a chat")]),
        b"You say what you want changed.",
    );
    stop(Actor::Person, Step::Ask, b"you ask", Opens::Nothing, card)
}

fn draft() -> Stop {
    let card = card(
        "a person · writes the draft with an agent".as_bytes(),
        b"you",
        Box::new([fact(b"Starts", b"a goal for a draft")]),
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

fn talk(delegate: bool) -> Stop {
    let facts: Box<[_]> =
        if delegate { Box::from([fact(b"Starts", b"when you accept the chat's offer")]) } else { Box::from([]) };
    let card = card(
        "a person · works it out with the chat".as_bytes(),
        b"you",
        facts,
        b"You and the chat work out what to do.",
    );
    stop(Actor::Person, Step::Ask, b"you talk", Opens::Nothing, card)
}

fn chat_makes(inputs: &Inputs, offer: Offer<'_>) -> Stop {
    let who = "an agent · makes the change with you".as_bytes();
    let (opens, mut card) = if let Some(recipe) = offer.project_chat
        && let Some(chat) = way::project_chat_card(inputs, recipe, who)
    {
        if let Some(base) = offer.chat { (Opens::Charter(base.charter), chat.1) } else { chat }
    } else if let Some(chat) = offer.chat {
        (Opens::Charter(chat.charter), role_card(chat, who, b"the chat"))
    } else {
        (Opens::Nothing, card(who, b"the chat", Box::default(), crate::AGENT_LINE))
    };
    card.line = Some(b"The chat makes the change in its copy, with you.".as_slice().into());
    stop(Actor::Agent, Step::Produce, b"it makes", opens, card)
}

fn delivery_check() -> Stop {
    let card = card(
        "code · runs the delivery check as the chat offers".as_bytes(),
        b"the delivery check",
        Box::default(),
        b"The delivery check runs before you accept the change.",
    );
    stop(Actor::Code, Step::Check, b"check", Opens::Nothing, card)
}

fn accept() -> Stop {
    let card = card("a person · decides whether it lands".as_bytes(), b"you", Box::default(), approvals::SIGN_OFF_LINE);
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
                CODER,
            );
            None
        }
        Start::Goal { charter, design, .. } => {
            drawing.push(draft());
            if design {
                let card = coordinator_card(
                    inputs,
                    charter,
                    "an agent · designs the goal, then cuts it into changes".as_bytes(),
                    fact(
                        b"Its order",
                        b"the design is delivered first, as a change into the goal's branch; the changes start from it and merge after it",
                    ),
                );
                drawing.push(stop(Actor::Agent, Step::Design, b"design", Opens::Charter(charter), card));
            } else {
                drawing.agent(
                    inputs,
                    charter,
                    Step::Plan,
                    b"plan",
                    "an agent · cuts the draft into changes".as_bytes(),
                    b"the coordinator",
                );
            }
            drawing.agent(
                inputs,
                inputs.producer,
                Step::ProduceMany,
                "produce ×n".as_bytes(),
                "agents · make the goal's changes, in parallel".as_bytes(),
                CODER,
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
