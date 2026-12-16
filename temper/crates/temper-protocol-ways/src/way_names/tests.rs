//! Each reference row is written in the reader's own syntax at its documented place.
#![expect(clippy::disallowed_macros, reason = "step fixtures compose TOML and print faults as ordinary Rust")]
#![expect(clippy::disallowed_types, reason = "step fixtures compose TOML and print faults as ordinary Rust")]

use super::{For, GrantLine, Name, Place, Row};
use crate::{Fault, read_grant, read_way, read_ways_toml};
use alloc::boxed::Box;
use alloc::collections::BTreeSet;

const WAY: &str = "!headline = 'Example'\n!start = 'first'\n";
const RECIPE: &str = "headline = 'Example'\nstart = 'first'\n[tasks.first]\n";
const AGENT: &str = "headline = 'Example'\nstart = 'first'\n[tasks.first.executor]\n";
const OFFER: &str = "!offer = ['example']\n";
const PERSON: &str = "[tasks.second]\nexecutor = 'person'\n";
const PRODUCER: &str = "[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
const LIMITS: &str = "budget = 1.25\ndeadline = 60\n";
const AGENT_MEMBERS: &str = "holds = []\nconversation = false\ndelegates = {}\nwakes = ['news']\n";
const AGENT_BRANCH: &str =
    "headline = 'Example'\nstart = 'first'\n[tasks.first]\nexecutor = { agent = 'guide' }\nholds = ['branch']\n";
const GATHERING_BRANCH: &str = "headline = 'Example'\nstart = 'first'\n[tasks.first]\nexecutor = 'gathering'\nholds = ['branch']\ngathers = 'second'\n";
const BRANCH_MEMBERS: &[&str] = &[
    "lands = 'whole'\ninto = 'base'\ngates = []\nlanding = {}\nshare = { combine = 'merge' }\ncatch_up = 'after-each-landing'\n",
];
const WORD: &str = "doing = 'working'\n";
const TRACKING: &str = "!tracked = true\npriority = 1\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Table,
    Agent,
    Person,
    Change,
    Gathering,
    Gate,
}

impl Shape {
    fn applies(self, for_: For) -> bool {
        match for_ {
            For::ThisTable => true,
            For::EveryRecipe => self != Self::Table,
            For::Agent => self == Self::Agent || self == Self::Gate,
            For::AgentOrGathering => self == Self::Agent || self == Self::Gate || self == Self::Gathering,
            For::AgentOrPerson => self == Self::Agent || self == Self::Person || self == Self::Gate,
            For::Tracked => {
                self == Self::Agent || self == Self::Person || self == Self::Gate || self == Self::Gathering
            }
            For::PersonVerdict => self == Self::Person,
            For::Gathering => self == Self::Gathering,
            For::Gate => self == Self::Gate,
        }
    }
}

struct Sample {
    shape: Shape,
    before: &'static str,
    members: &'static [&'static str],
    after: &'static str,
}

const fn sample(before: &'static str, members: &'static [&'static str], after: &'static str) -> Sample {
    Sample { shape: Shape::Table, before, members, after }
}

const fn recipe(shape: Shape, members: &'static [&'static str], after: &'static str) -> Sample {
    Sample { shape, before: RECIPE, members, after }
}

impl Sample {
    fn writing(&self, key: Option<&str>) -> (String, usize) {
        let mut body = String::from(self.before);
        let mut line = None;
        for part in self.members {
            for field in part.lines() {
                // A leading `!` marks a prerequisite for the tested member.
                let mut required = false;
                let field = if let Some(field) = field.strip_prefix('!') {
                    required = true;
                    field
                } else {
                    field
                };
                let (name, value) = field.split_once(" = ").expect("one field per sample line");
                if key == Some(name) {
                    // Write the tested name from the reference row, not from the fixture.
                    let key = key.expect("the reference names this field");
                    assert!(line.is_none(), "duplicate sample for {key}");
                    line = Some(body.lines().count().saturating_add(1));
                    body.push_str(key);
                    body.push_str(" = ");
                    body.push_str(value);
                    body.push('\n');
                } else if required {
                    body.push_str(field);
                    body.push('\n');
                }
            }
        }
        let line = match key {
            Some(key) => {
                let Some(line) = line else { panic!("no sample for {key} after {}", self.before) };
                line
            }
            None => {
                let line = body.lines().count().saturating_add(1);
                body.push_str("unlisted = true\n");
                line
            }
        };
        body.push_str(self.after);
        (body, line)
    }
}

#[expect(clippy::too_many_lines, reason = "one data-only fixture table covers every schema place")]
fn samples(place: Place) -> &'static [Sample] {
    match place {
        Place::Way => {
            const {
                &[sample(
                    "",
                    &[
                        WAY,
                        "format = 1\nline = 'One line'\n!tasks = { first = { executor = 'person' } }\nreaches = {}\ntakes = []\n",
                    ],
                    "",
                )]
            }
        }
        Place::Takes => &[],
        Place::Recipe => {
            const {
                &[
                    recipe(
                        Shape::Agent,
                        &[
                            "!executor = { agent = 'guide' }\ncontract = 'report'\n",
                            LIMITS,
                            AGENT_MEMBERS,
                            TRACKING,
                            WORD,
                        ],
                        "",
                    ),
                    recipe(
                        Shape::Person,
                        &["!executor = 'person'\ncontract = 'verdict'\nlabels = ['fine']\n", LIMITS, TRACKING, WORD],
                        "",
                    ),
                    recipe(
                        Shape::Change,
                        &["!executor = 'change'\n", LIMITS],
                        "producer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n",
                    ),
                    recipe(
                        Shape::Gathering,
                        &["!executor = 'gathering'\n!gathers = 'second'\nholds = []\npriority = 1\n", LIMITS],
                        PERSON,
                    ),
                    Sample {
                        shape: Shape::Gate,
                        before: "headline = 'Example'\nstart = 'fix'\n[tasks.fix]\nexecutor = 'change'\nproducer = 'build'\ngates = ['first']\n[tasks.first]\n",
                        members: &[
                            "!executor = { agent = 'reviewer' }\n!contract = 'verdict'\nlens = 'Tests'\nadvisory = true\nfreshness = 'exact'\nmax_verdicts = 1\n",
                            LIMITS,
                            AGENT_MEMBERS,
                            TRACKING,
                            WORD,
                        ],
                        after: PRODUCER,
                    },
                ]
            }
        }
        Place::Change => {
            const {
                &[sample(
                    "headline = 'Example'\nstart = 'lead'\n[tasks.lead]\nexecutor = { agent = 'guide' }\nholds = ['branch']\ndelegates = { first = {} }\n[tasks.first]\nexecutor = 'change'\n",
                    &[
                        "into = 'parent'\n!producer = 'build'\ngates = []\nlanding = {}\npriority = 0\nshare = { alone = true }\n",
                    ],
                    PRODUCER,
                )]
            }
        }
        Place::Branch => {
            const {
                &[
                    sample(AGENT_BRANCH, BRANCH_MEMBERS, ""),
                    sample(
                        GATHERING_BRANCH,
                        BRANCH_MEMBERS,
                        "[tasks.second]\nexecutor = { agent = 'guide' }\nholds = ['branch']\ninto = 'parent'\n",
                    ),
                ]
            }
        }
        Place::Share => {
            const {
                &[sample(
                    "headline = 'Example'\nstart = 'first'\n[tasks.first]\nexecutor = { agent = 'guide' }\nholds = ['branch']\n[tasks.first.share]\n",
                    &["alone = true\nwith = ['example']\nat_most = 4\ncombine = 'squash'\n"],
                    "",
                )]
            }
        }
        Place::Delegation => {
            const {
                &[sample(
                    "headline = 'Example'\nstart = 'first'\n[tasks.first]\nexecutor = { agent = 'guide' }\n[tasks.first.delegates.second]\n",
                    &["at_most = 1\n"],
                    PERSON,
                )]
            }
        }
        Place::Agent => {
            const {
                &[sample(
                    AGENT,
                    &[
                        "!agent = 'guide'\nsettings = 'reviewer'\nmodel = 'catalogue-model'\neffort = 'high'\nspeed = 'standard'\nsub_agents = [{ model = 'helper' }]\nlater = {}\n",
                    ],
                    "",
                )]
            }
        }
        Place::ChangeRole => {
            const {
                &[
                    sample(
                        "headline = 'Example'\nstart = 'fix'\n[tasks.fix]\nexecutor = 'change'\nproducer = 'build'\n[tasks.build]\ncontract = 'change'\n[tasks.build.executor]\nagent = 'implementer'\n",
                        &["model = 'catalogue-model'\neffort = 'high'\nspeed = 'standard'\nsub_agents = []\n"],
                        "",
                    ),
                    sample(
                        "headline = 'Example'\nstart = 'fix'\n[tasks.fix]\nexecutor = 'change'\nproducer = 'build'\ngates = ['first']\n[tasks.first]\ncontract = 'verdict'\n[tasks.first.executor]\nagent = 'reviewer'\n",
                        &["model = 'catalogue-model'\neffort = 'high'\nspeed = 'standard'\nsub_agents = []\n"],
                        PRODUCER,
                    ),
                ]
            }
        }
        Place::Composition => {
            const {
                &[sample(
                    "headline = 'Example'\nstart = 'first'\n[tasks.first.executor.agent]\n",
                    &["!instructions = ['guide']\nparts = [{ on = ['first'], file = 'guide' }]\n"],
                    "",
                )]
            }
        }
        Place::Part => {
            const {
                &[sample(
                    "headline = 'Example'\nstart = 'first'\n[tasks.first.executor.agent]\ninstructions = ['guide']\n[[tasks.first.executor.agent.parts]]\n",
                    &["!on = ['first']\n!file = 'guide'\n"],
                    "",
                )]
            }
        }
        Place::Later => {
            const {
                &[sample(
                    "headline = 'Example'\nstart = 'first'\n[tasks.first.executor]\nagent = 'guide'\n[tasks.first.executor.later]\n",
                    &[
                        "model = 'catalogue-model'\neffort = 'high'\nspeed = 'standard'\nsub_agents = [{ model = 'helper' }]\n",
                    ],
                    "",
                )]
            }
        }
        Place::SubAgent => {
            const {
                &[
                    sample(
                        "headline = 'Example'\nstart = 'first'\n[tasks.first.executor]\nagent = 'guide'\n[[tasks.first.executor.sub_agents]]\n",
                        &["!model = 'helper'\neffort = 'high'\nspeed = 'standard'\n"],
                        "",
                    ),
                    sample(
                        "headline = 'Example'\nstart = 'first'\n[tasks.first.executor]\nagent = 'guide'\n[[tasks.first.executor.later.sub_agents]]\n",
                        &["!model = 'helper'\neffort = 'high'\nspeed = 'standard'\n"],
                        "",
                    ),
                ]
            }
        }
        Place::Landing => {
            const {
                &[sample(
                    "headline = 'Example'\nstart = 'first'\n[tasks.first]\nexecutor = { agent = 'guide' }\nholds = ['branch']\n[tasks.first.landing]\n",
                    &["ci = true\nup_to_date = true\napprovals = [{ role = 'owner', people = 1 }]\n"],
                    "",
                )]
            }
        }
        Place::Approval => {
            const {
                &[sample(
                    "headline = 'Example'\nstart = 'first'\n[tasks.first]\nexecutor = { agent = 'guide' }\nholds = ['branch']\n[[tasks.first.landing.approvals]]\n",
                    &["!role = 'owner'\n!people = 1\nfreshness = 'exact'\n"],
                    "",
                )]
            }
        }
        Place::Reaches => {
            const {
                &[sample(
                    "headline = 'Example'\nstart = 'first'\n[reaches]\n",
                    &[
                        "wording = 'ask'\nretry = 'ask'\nimplementation = 'ask'\ntests = 'ask'\ndependency = 'ask'\ndeparture = 'ask'\nfindings = 'ask'\nnarrow = []\n",
                    ],
                    "[tasks.first]\nexecutor = 'person'\n",
                )]
            }
        }
        Place::Narrow => {
            const {
                &[sample(
                    "headline = 'Example'\nstart = 'first'\n[[reaches.narrow]]\n",
                    &["!kind = 'wording'\n!words = 'Copy edits'\n!class = 'decide'\n"],
                    "[tasks.first]\nexecutor = 'person'\n",
                )]
            }
        }
        Place::Offer => {
            const {
                &[sample(
                    "",
                    &[
                        OFFER,
                        "format = 1\ndefault = 'example'\ndefaults = {}\ntasks = {}\nchat = { executor = { agent = 'chat' }, holds = ['copy'], conversation = true }\n",
                    ],
                    "",
                )]
            }
        }
        Place::Chat => {
            const {
                &[sample(
                    "offer = ['example']\n[chat]\n",
                    &[
                        "!executor = { agent = 'guide' }\n!holds = ['copy']\n!conversation = true\ncontract = 'report'\nwakes = ['words']\n",
                        LIMITS,
                    ],
                    "",
                )]
            }
        }
        Place::Defaults => {
            const {
                &[sample(
                    "offer = ['example']\n[defaults]\n",
                    &["landing = {}\ngates = {}\nreaches = {}\nsets = []\nrules = []\ncombine = {}\n"],
                    "",
                )]
            }
        }
        Place::Combine => {
            const { &[sample("offer = ['example']\n[defaults.combine]\n", &["main = 'merge'\nother = 'squash'\n"], "")] }
        }
        Place::LandingTarget => {
            const {
                &[sample(
                    "offer = ['example']\n[defaults.landing]\n",
                    &["base = { ci = true }\nheld = { ci = false }\n"],
                    "",
                )]
            }
        }
        Place::GateTarget => {
            const { &[sample("offer = ['example']\n[defaults.gates]\n", &["base = []\nheld = []\n"], "")] }
        }
        Place::Set => {
            const {
                &[sample(
                    "offer = ['example']\n[[defaults.sets]]\n",
                    &["!name = 'docs'\n!patterns = ['docs/**']\nreaches = 'must-ask'\n"],
                    "",
                )]
            }
        }
        Place::Rule => {
            const {
                &[sample(
                    "offer = ['example']\n[[defaults.sets]]\nname = 'docs'\npatterns = ['docs/**']\n[[defaults.rules]]\n",
                    &[
                        "!sets = ['docs']\nunless_only = true\n!ci = true\nup_to_date = true\napprovals = []\ngates = []\n",
                    ],
                    "",
                )]
            }
        }
        Place::DefaultGate => {
            const {
                &[sample(
                    "offer = ['example']\n[tasks.review]\n",
                    &[
                        "!executor = { agent = 'reviewer' }\n!contract = 'verdict'\nlens = 'Tests'\nadvisory = true\nfreshness = 'exact'\n",
                        WORD,
                    ],
                    "",
                )]
            }
        }
        Place::GrantLine | Place::GrantValue => const { &[] },
    }
}

fn toml(place: Place, body: &str) -> Result<(), Box<[Fault]>> {
    match place {
        Place::Way
        | Place::Takes
        | Place::Recipe
        | Place::Change
        | Place::Branch
        | Place::Share
        | Place::Delegation
        | Place::Agent
        | Place::ChangeRole
        | Place::Composition
        | Place::Part
        | Place::Later
        | Place::SubAgent
        | Place::Landing
        | Place::Approval
        | Place::Reaches
        | Place::Narrow => {
            read_way(b"example", body.as_bytes())?;
        }
        Place::Offer
        | Place::Defaults
        | Place::Combine
        | Place::LandingTarget
        | Place::GateTarget
        | Place::Set
        | Place::Rule
        | Place::DefaultGate
        | Place::Chat => {
            read_ways_toml(body.as_bytes())?;
        }
        Place::GrantLine | Place::GrantValue => unreachable!("grants are written as lines, not TOML"),
    }
    Ok(())
}

#[test]
fn every_way_file_row_reads_in_its_place() {
    for &place in Place::ALL {
        let mut names = BTreeSet::new();
        for row in place.rows() {
            let name = str::from_utf8(row.name.bytes()).expect("reference names are UTF-8");
            assert!(names.insert(name), "{place:?} lists {name} twice");
            assert!(row.applies.note().len() + row.line.len() <= 160, "{place:?} {name}: description too long");
            if let Place::Takes = place {
                let start = if name == "diff" {
                    "executor = 'change'\nproducer = 'handed'\ninto = 'base'\n"
                } else {
                    "executor = { agent = 'implementer' }\nholds = ['branch']\n"
                };
                let body = format!("headline = 'Exit'\nstart = 'first'\ntakes = ['{name}']\n[tasks.first]\n{start}");
                let way = read_way(b"example", body.as_bytes()).expect("each documented offer input reads");
                let [take] = way.takes.as_ref() else { panic!("expected just {name}") };
                assert_eq!(take.name(), name.as_bytes());
                continue;
            }
            let mut exercised = false;
            for sample in samples(place) {
                if sample.shape.applies(row.applies) {
                    let (body, _) = sample.writing(Some(name));
                    if let Err(faults) = toml(place, &body) {
                        panic!("{place:?} {name} in:\n{body}\n{faults:?}");
                    }
                    exercised = true;
                }
            }
            match row.name {
                Name::GrantLine(_) | Name::GrantValue(_) => grant_row(row, name),
                Name::Key(_) | Name::Kind(_) => assert!(exercised, "no example of {place:?} {name}"),
            }
            if let Name::Kind(kind) = row.name {
                let (before, after) = (
                    "headline = 'Example'\nstart = 'first'\n[[reaches.narrow]]\n",
                    "[tasks.first]\nexecutor = 'person'\n",
                );
                let body = format!("{before}kind = '{name}'\nwords = 'A case'\nclass = 'ask'\n{after}");
                let way = read_way(b"example", body.as_bytes()).expect("each movable kind also reads in a narrow item");
                let classes = way.reaches.expect("a written reaches table");
                assert_eq!(
                    classes.items.last().expect("a narrow item").subject,
                    temper_protocol_reaches::Subject::Kind(kind)
                );
            }
        }
    }
}

fn grant_row(row: &Row, name: &str) {
    let check = |text: &str| read_grant(text.as_bytes()).expect("a known grant line or value").expect("a grant");
    match row.name {
        Name::GrantLine(GrantLine::Ways) => {
            assert_eq!(check(&format!("Prose\n{name} example\n")).ways.first().expect("one way").as_ref(), b"example");
        }
        Name::GrantLine(GrantLine::Set) => {
            assert_eq!(check(&format!("{name} llm\nWays: example\n")).gives(crate::GrantValue::Llm), Some(false));
        }
        Name::GrantLine(GrantLine::Tighten) => {
            assert_eq!(check(&format!("Ways: example\n{name} ci\n")).gives(crate::GrantValue::Ci), Some(true));
        }
        Name::GrantValue(value) => {
            assert_eq!(check(&format!("Ways: example\nMay set: {name}\n")).gives(value), Some(false));
            if value.can_tighten() {
                assert_eq!(check(&format!("Ways: example\nMay tighten: {name}\n")).gives(value), Some(true));
            }
        }
        Name::Key(_) | Name::Kind(_) => unreachable!("this row is not part of a grant"),
    }
}

#[test]
fn an_unlisted_way_file_name_keeps_its_fault_and_line() {
    for &place in Place::ALL {
        for sample in samples(place) {
            let (body, line) = sample.writing(None);
            let faults = toml(place, &body).expect_err("an unlisted name is refused");
            let key = "unlisted";
            let why = format!("unknown key `{key}`");
            assert_eq!(faults.len(), 1, "{place:?} in:\n{body}\n{faults:?}");
            let fault = faults.first().expect("the unknown-key fault");
            assert_eq!(fault.line, u32::try_from(line).expect("sample line"), "{place:?} {body}");
            assert_eq!(fault.why.as_ref(), why.as_bytes(), "{place:?} {body}");
        }
    }
    for label in ["May set:", "May tighten:"] {
        let text = format!("Ways: example\n{label} unlisted\n");
        let faults = read_grant(text.as_bytes()).expect_err("an unlisted grant value is refused");
        let why = format!("`{label}` names unknown value `unlisted`");
        assert_eq!(
            faults.as_ref(),
            [Fault { path: Box::default(), line: 2, why: why.into_bytes().into_boxed_slice() }]
        );
    }
    assert_eq!(read_grant(b"An unlisted line: prose\n").expect("unlisted lines are prose"), None);
}
