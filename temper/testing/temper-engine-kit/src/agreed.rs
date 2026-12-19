//! A goal agreed with the run that starts it: it asks its plan first, and does nothing more until the answer.
//! The project way whose coordinator starts one, the call that starts it, and the answer its requester gives.
use crate::D;
use temper_engine_domain as engine;
use temper_engine_domain::Tool;

const WAYS: &[u8] = b"offer = ['coordinate']\n";
const COORDINATE_WAY: &[u8] = br"headline = 'Coordinate'
start = 'owner'
[tasks.owner]
executor = { agent = 'owner' }
wakes = ['words', 'results', 'questions']
delegates = { goal = {}, change = {} }
[tasks.goal]
executor = { agent = 'goal' }
tracked = true
wakes = ['results', 'questions']
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
[tasks.build]
executor = { agent = 'build' }
contract = 'change'
";

/// The way of the project whose coordinator delegates goals and changes.
pub const COORDINATE: crate::Way = crate::Way::project("coordinate");

impl D {
    /// Add the project's way `COORDINATE`: a coordinator, its goals and their changes. The coordinator acts as a
    /// chat does, and its changes are built as an implementer builds.
    pub fn add_coordinate_way(&mut self) {
        self.add_way(&[
            (b".temper/ways.toml", WAYS),
            (b".temper/charters/owner.md", b"+++\nsettings = 'chat'\n+++\nCoordinate the person's work.\n"),
            (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nAsk the requester the plan and wait.\n"),
            (b".temper/charters/build.md", b"+++\nsettings = 'implementer'\n+++\nBuild the requested change.\n"),
            (b".temper/ways/coordinate.toml", COORDINATE_WAY),
        ]);
        self.script_as("owner", "chat");
        self.script_as("build", "implementer");
    }

    /// The tool call by which a run starts a goal in these words that asks its plan of that run before it changes anything.
    #[must_use]
    pub fn agreed_goal_call(&self, words: &str) -> Tool {
        Tool::Goal {
            words: words.as_bytes().into(),
            work: engine::RoleWork::default(),
            recipe: None,
            advisor: false,
            agree: true,
        }
    }

    /// Set which files the goal will ask its changes to make when it next runs.
    pub fn goals_make(&mut self, goal: u64, files: &[(&str, &str)]) {
        let files = files.iter().map(|(path, bytes)| (path.as_bytes().into(), bytes.as_bytes().into())).collect();
        self.files.insert(goal, files);
    }

    /// The tool call by which a run answers the question `question` that `asker` put to it.
    #[must_use]
    pub fn answer_call(&self, asker: u64, question: u64, words: &str) -> Tool {
        Tool::Message { target: asker, form: engine::MessageForm::Answer { question }, words: words.as_bytes().into() }
    }
}
