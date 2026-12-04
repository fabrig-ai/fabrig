//! A registered fixture's kept and binary texts (jig's protocol/store/layouts.md, 8).
pub const FIRST: &str =
    "family fixture-layouts 1\nversioned record Growing { n: u8 }\nversioned record Stable { ok: bool }\n";
pub const KEPT: &str =
    "family fixture-layouts 2\nversioned record Growing { n: u16 }\nversioned record Stable { ok: bool }\n";
pub const CURRENT: &str = "family fixture-layouts 2\nversioned record Growing { n: u16, added: u8 = 7 }\nversioned record Stable { ok: bool }\n";
pub const WRITTEN: &str =
    "family fixture-layouts 2\nversioned record Growing { n: u16, added: u8 }\nversioned record Stable { ok: bool }\n";
pub const WIDE: &str =
    "family fixture-layouts 2\nversioned record Growing { n: u32, added: u8 }\nversioned record Stable { ok: bool }\n";
pub const HOLDER: &str = "family fixture-holder 1\nrecord Changed { child: bytes 32 holds fixture-child Child }\nenum Value { changed: Changed, stable }\nversioned record Row { value: Value }\n";
pub const CHILD: &str = "family fixture-child 1\nversioned record Child { n: u8 }\n";
pub const CHILD_CURRENT: &str = "family fixture-child 1\nversioned record Child { n: u8, added: u8 = 7 }\n";
pub const CHILD_WRITTEN: &str = "family fixture-child 1\nversioned record Child { n: u8, added: u8 }\n";
// A payload can fill the input without expanding; each item adds eight bytes on conversion.
pub const BUFFER_KEPT: &str = "family fixture-layouts 2\nrecord Item { n: u8 }\nversioned record Growing { payload: bytes 100000, items: list 100000 Item }\n";
pub const BUFFER_CURRENT: &str = "family fixture-layouts 2\nrecord Item { n: u8, added: u64 = 7 }\nversioned record Growing { payload: bytes 100000, items: list 100000 Item }\n";
pub const WRITTEN_NUMBER: &str = "family fixture-written 1\nversioned record Retyped { n: u32, label: text 16 }\n";
pub const WRITTEN_TEXT: &str = "family fixture-written 1\nversioned record Retyped { n: text 10, label: text 16 }\n";
pub const SETTLING_KEEPING: &str = "family fixture-layouts 2\nenum Choice { kept }\nversioned record Growing { old: u16, choice: Choice, added: u8 }\nversioned record Stable { ok: bool }\n";
pub const SETTLING_CONVERTING: &str = "family fixture-layouts 2\nenum Choice { kept }\nversioned record Growing { old: u16, choice: Choice }\nversioned record Stable { ok: bool }\n";
pub const SETTLING_DROPPING: &str = "family fixture-layouts 2\nenum Choice { kept, gone }\nversioned record Growing { n was old: u16, choice: Choice, added: u8 = 7 }\nversioned record Stable { ok: bool }\n";
pub const BACK_EARLIER: &str = "family fixture-layouts 2\nenum Choice { kept }\nversioned record Growing { n: u16, choice: Choice }\nversioned record Stable { ok: bool }\n";
pub const BACK_LATER: &str = "family fixture-layouts 2\nenum Choice { kept, added }\nversioned record Growing { n: u16, choice: Choice, extra: u32 = 0, droppable hint: text 64 = \"\" }\nversioned record Stable { ok: bool }\n";
pub const BACK_NEWEST: &str = "family fixture-layouts 2\nenum Choice { kept, added }\nversioned record Growing { n: u16, choice: Choice, extra: u32 = 0, droppable hint: text 64 = \"\", tail: u8 = 0 }\nversioned record Stable { ok: bool }\n";
pub const READ_OLDER: &str = "family fixture-layouts 2\nenum Choice { kept, dropped, another }\nversioned record Growing { choice: Choice }\nversioned record Stable { n: u16 }\n";
pub const READ_BINARY: &str = "family fixture-layouts 2\nenum Choice { kept }\nversioned record Growing { choice: Choice }\nversioned record Stable { n: u8 }\n";

pub const SETTLED: &str = "family fixture-layouts 2\nenum Choice { kept }\nversioned record Growing { n was old: u16, choice: Choice, added: u8 = 7 }\nversioned record Stable { ok: bool }\n";

// The body and the turn have independent registry value types. The kept
// body has a narrower spend and no read; the kept turn has replay bytes.
pub const FRAME_BODY_KEPT: &str = "family fixture-frame 5\nversioned record TurnRecord { opens_window: bool task: u64 attempt: u64 turn: u32 spent: u32 at: u64 transcript: bytes 8388608 holds fixture-turn Turn }\n";
pub const FRAME_BODY: &str = "family fixture-frame 6\nversioned record TurnRecord { opens_window: bool task: u64 attempt: u64 turn: u32 spent: u64 read: option u64 = none at: u64 transcript: bytes 8388608 holds fixture-turn Turn }\n";
pub const FRAME_TURN_KEPT: &str = "family fixture-turn 1\nversioned record Turn { said: text 64 replay: bytes 64 }\n";
pub const FRAME_TURN: &str = "family fixture-turn 2\nversioned record Turn { said: text 64 tokens: u32 = 0 }\n";
pub const FRAME_TURN_NEXT: &str =
    "family fixture-turn 2\nversioned record Turn { said: text 64 tokens: u32 = 0 extra: u32 = 7 }\n";
pub const FRAME_TURN_RETYPED: &str = "family fixture-turn 2\nversioned record Turn { said: u64 tokens: u32 = 0 }\n";

// The output fixtures exercise only Begin, whose tag and binary shape match the store's.
pub const OUTPUT_KEPT: &str = "family fixture-output 6
record OutputBegin { label: text 256 started: u64 }
enum OutputPart { begin: OutputBegin }
versioned record OutputRecord { attempt: u64 process: u32 at: u32 part: OutputPart }
";
pub const OUTPUT_CURRENT: &str = "family fixture-output 6
record OutputBegin { label: text 256 started: u64 }
enum OutputPart { begin: OutputBegin }
versioned record OutputRecord { attempt: u64 process: u32 at: u64 part: OutputPart }
";
pub const OUTPUT_LATER: &str = "family fixture-output 6
record OutputBegin { label: text 257 started: u64 }
enum OutputPart { begin: OutputBegin }
versioned record OutputRecord { attempt: u64 process: u32 at: u64 part: OutputPart }
";

// A job spec's layout id is kept beside these unversioned values.
pub const JOB_SPEC_FIRST: &str = "family jig-test-job-spec 2\nrecord Spec { command: bytes 64 }";
pub const JOB_SPEC_DROPPABLE: &str =
    "family jig-test-job-spec 2\nrecord Spec { command: bytes 64 droppable find: bool = false asks: bool = false }";
pub const JOB_SPEC_CURRENT: &str = "family jig-test-job-spec 2\nrecord Spec { command: bytes 64 asks: bool = false }";
pub const JOB_SPEC_LATER: &str =
    "family jig-test-job-spec 2\nrecord Spec { command: bytes 64 asks: bool = false hint: bool = false }";
pub const JOB_SPEC_UNDERIVED: &str = "family jig-test-job-spec 2\nrecord Spec { command: u64 }";
pub const JOB_SPEC_ENUM: &str =
    "family jig-test-job-spec 2\nrecord Command { value: bytes 64 }\nenum Spec { command: Command }";
pub const JOB_SPEC_SECOND: &str = "family jig-test-second-spec 2\nrecord Spec { command: bytes 64 }";
